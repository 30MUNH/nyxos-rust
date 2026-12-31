use crate::{
    agents::Activity,
    context::{self, redact, truncate},
    metrics::{Counter, Usage},
    model::{AccessIssue, Attachment, Limit, Provider, Role, Snapshot, Status, Work},
    process::{self, Process},
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

mod acp;
mod api_chat;
mod claude;
mod plugin;
#[derive(Debug)]
struct Limited;
impl std::fmt::Display for Limited {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(t!(
            "The service is limiting requests",
            "Dịch vụ giới hạn yêu cầu"
        ))
    }
}
impl std::error::Error for Limited {}
mod progress;

pub struct Job {
    pub(crate) profile: Option<crate::private::Profile>,
    pub(crate) reserved_servers: Vec<String>,
    pub connector: Option<crate::model::Connector>,
    pub(crate) api: Option<crate::api::Chat>,
    pub fork: Option<crate::model::Fork>,
    pub delegated: bool,
    pub isolate: bool,
    pub snapshot: Option<Snapshot>,
    pub cwd: PathBuf,
    pub data: PathBuf,
    pub thread: Option<String>,
    pub role: Role,
    pub total: Option<Usage>,
    pub text: String,
    pub files: Vec<Attachment>,
    pub team: Vec<String>,
    pub choices: std::collections::BTreeMap<String, Vec<String>>,
}
impl Job {
    fn restrict_mcp(&self, args: &mut Vec<String>) {
        for name in &self.reserved_servers {
            args.extend(["-c".into(), format!("mcp_servers.{name}.enabled=false")]);
        }
    }
    fn leader(&self) -> bool {
        matches!(self.role.name.as_str(), "lead" | "deputy-lead") && !self.team.is_empty()
    }
    fn instructions(&self) -> String {
        let mut text = self.role.instructions.clone();
        if let Some(s) = &self.snapshot
            && s.original_cwd != self.cwd
        {
            text.push_str(&tf!("\nNyxOS: The current working folder is {:?}. Only work inside this folder and use relative paths. Ignore any earlier working folder paths in the history.", "\nNyxOS: Thư mục làm việc hiện tại là {:?}. Chỉ thao tác trong thư mục này, dùng đường dẫn tương đối. Bỏ qua đường dẫn thư mục làm việc trước đó trong lịch sử.",self.cwd));
        }
        if self.leader() {
            text.push_str(
                t!("\nNyxOS: Handle short work yourself, such as reading a file, looking something up or running one test. Only delegate when the user asks, or when specialist skills, an independent check or parallel work would help. Only use nyx_delegate, wait for the user's approval and receive the result. Delegate each task once and ask for a short result with evidence. Use nyx_propose when a role is missing. Do not run other CLIs yourself.", "\nNyxOS: Tự xử lý việc ngắn như đọc tệp, tra cứu, chạy một bài test. \
                 Chỉ giao khi người dùng yêu cầu hoặc cần chuyên môn, kiểm tra độc lập hay chia việc song song có lợi. \
                 Chỉ dùng nyx_delegate, chờ người dùng duyệt và nhận kết quả. \
                 Giao mỗi việc một lần, yêu cầu kết quả ngắn kèm bằng chứng. \
                 Dùng nyx_propose khi thiếu vai trò. Không tự gọi CLI khác."),
            );
            if !self.choices.is_empty() {
                text.push_str(&tf!("\nWhen delegating to the following agents, choose a suitable model for each task with the model parameter: {:?}. Other agents keep their fixed model.", "\nKhi giao việc cho các agent sau, chọn model phù hợp từng nhiệm vụ qua tham số model: {:?}. Các agent khác giữ model cố định.",self.choices))
            }
        }
        text
    }
    fn sandbox(&self) -> &'static str {
        if self.role.read_only {
            "read-only"
        } else {
            "workspace-write"
        }
    }
}
#[derive(Debug, Clone)]
pub struct Request {
    pub id: Value,
    pub method: String,
    pub params: Value,
    pub detail: String,
}
impl Request {
    pub fn is_delegation(&self) -> bool {
        self.method == "item/tool/call" && self.params["tool"] == "nyx_delegate"
    }
    pub fn response(&self, ok: bool, answer: &str) -> Value {
        let p = &self.params;
        if let Some(request_id) = p.get("claudeRequest") {
            let result = if self.method == "item/tool/call" {
                json!({"mcp_response":{"jsonrpc":"2.0","id":self.id,"result":{"content":[{"type":"text","text":answer}],"isError":!ok}}})
            } else if ok {
                json!({"behavior":"allow","updatedInput":p["input"]})
            } else {
                json!({"behavior":"deny","message":answer})
            };
            return claude::response(request_id, result);
        }
        match self.method.as_str() {
            "session/request_permission" => acp::decision(p, ok),
            "execCommandApproval" | "applyPatchApproval" => {
                json!({"decision":if ok{"approved"}else{"denied"}})
            }
            "item/permissions/requestApproval" => {
                json!({"permissions":if ok{p["permissions"].clone()}else{json!({})},"scope":"turn"})
            }
            "item/tool/requestUserInput" => {
                let mut answers = json!({});
                if ok && let Some(questions) = p["questions"].as_array() {
                    for (q, line) in questions.iter().zip(answer.lines()) {
                        if let Some(id) = q["id"].as_str() {
                            answers[id] = json!({"answers":[line]})
                        }
                    }
                }
                json!({"answers":answers})
            }
            "item/tool/call" => {
                json!({"success":ok,"contentItems":[{"type":"inputText","text":answer}]})
            }
            _ => json!({"decision":if ok{"accept"}else{"decline"}}),
        }
    }
}
#[derive(Debug)]
pub enum Event {
    Work(Work),
    Bound(String),
    Worktree(PathBuf, crate::model::Worktree),
    Diff(String),
    /// Models that the agent offers, starting with its default.
    Models(Vec<String>),
    Steered(Result<(), String>),
    Agent(String, Activity),
    Revision(String),
    Ready {
        thread: String,
        model: String,
        mode: String,
    },
    Item(String, String, String),
    Live(String, String),
    Request(Request),
    Check(String, bool),
    Process(u32),
    Idle,
    Limit(crate::model::Limit, Option<i64>),
    Usage(Usage),
    Meter(crate::meter::Snapshot),
    ContextPercent(f64),
    Cost(crate::metrics::Cost, bool),
    End(Status, Option<Usage>, Option<Usage>, String),
}
pub struct Update {
    pub session: u64,
    pub turn: usize,
    pub ms: u64,
    pub event: Event,
}
pub enum Control {
    Steer(usize, Value),
    Run(Box<Job>, usize, Instant),
    Reply(Value, Value),
    Stop,
    Close,
}
pub struct Worker {
    lifetime: Arc<Mutex<()>>,
    tx: Sender<Control>,
    join: Option<thread::JoinHandle<()>>,
}
impl Worker {
    pub fn finished(&self) -> bool {
        self.join.as_ref().is_none_or(|j| j.is_finished())
    }
    pub fn new(
        id: u64,
        events: Sender<Update>,
        exe: PathBuf,
        wake: Option<eframe::egui::Context>,
    ) -> Self {
        Self::start(id, events, exe, wake, None)
    }
    pub(crate) fn start(
        id: u64,
        events: Sender<Update>,
        exe: PathBuf,
        wake: Option<eframe::egui::Context>,
        previous: Option<&Worker>,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let lifetime = Arc::new(Mutex::new(()));
        let running = lifetime.clone();
        let previous = previous.map(|worker| worker.lifetime.clone());
        let join = thread::spawn(move || {
            // The previous worker has already reported End and received Close.
            // Wait for its transcript on this thread, never on the UI thread.
            let _running = running.lock().unwrap();
            if let Some(previous) = previous {
                drop(previous.lock().unwrap_or_else(|e| e.into_inner()));
            }
            let mut worker = Runtime {
                id,
                events,
                wake,
                exe,
                rx,
                turn: 0,
                start: Instant::now(),
                app: None,
                completed_claude: None,
                closing: false,
            };
            worker.run();
        });
        Self {
            lifetime,
            tx,
            join: Some(join),
        }
    }
    pub fn send(&self, c: Control) -> bool {
        self.tx.send(c).is_ok()
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.tx.send(Control::Close);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

fn as_text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_owned()
}
fn call(id: u64, method: &str, params: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
}
fn reply(id: Value, result: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"result":result})
}
pub(crate) fn init() -> Value {
    call(
        1,
        "initialize",
        json!({"clientInfo":{"name":"nyxos_rust","title":"NyxOS Rust","version":env!("CARGO_PKG_VERSION")},"capabilities":{"experimentalApi":true}}),
    )
}
pub(crate) fn initialized() -> Value {
    json!({"jsonrpc":"2.0","method":"initialized","params":{}})
}
fn dynamic_tools(team: &[String]) -> Value {
    json!([
        {"type":"function","name":"nyx_delegate","description":t!("Delegate work to a NyxOS agent, wait and receive the result.", "Giao việc cho một nhân viên NyxOS, chờ và nhận kết quả."),"inputSchema":{"type":"object","properties":{"role":{"type":"string","enum":team},"task":{"type":"string"},"model":{"type":"string","description":t!("Optional model for an agent in automatic mode", "Model tùy chọn của agent ở chế độ tự động")}},"required":["role","task"],"additionalProperties":false}},
        {"type":"function","name":"nyx_propose","description":t!("Propose a new role for the user to approve.", "Đề xuất vai trò mới cho người dùng xét duyệt."),"inputSchema":{"type":"object","properties":{"name":{"type":"string"},"instructions":{"type":"string"}},"required":["name","instructions"],"additionalProperties":false}}
    ])
}
fn thread_request(job: &Job) -> Value {
    let mut policy = json!({"cwd":job.cwd,"approvalPolicy":if job.role.read_only{"never"}else{"on-request"},
        "approvalsReviewer":"user","sandbox":job.sandbox(),"config":{"sandbox_workspace_write.network_access":false}});
    if !job.role.model.is_empty() {
        policy["model"] = json!(job.role.model)
    }
    if !job.role.effort.is_empty() {
        policy["config"]["model_reasoning_effort"] = json!(job.role.effort)
    }
    let instructions = job.instructions();
    if !instructions.is_empty() {
        policy["config"]["web_search"] = json!("disabled");
        policy["developerInstructions"] = json!(instructions)
    }
    if let Some(tid) = &job.thread {
        policy["threadId"] = json!(tid);
        policy["excludeTurns"] = json!(true);
        call(2, "thread/resume", policy)
    } else if let Some(fork) = &job.fork
        && let Some(id) = &fork.thread
    {
        policy["threadId"] = json!(id);
        policy["excludeTurns"] = json!(true);
        policy["deferGoalContinuation"] = json!(true);
        if let Some(last) = &fork.last {
            policy["lastTurnId"] = json!(last);
        }
        call(2, "thread/fork", policy)
    } else if let Some(snapshot) = &job.snapshot {
        policy["threadId"] = json!(snapshot.id);
        // Paginated Codex threads are indexed by ID. The CLI rejects relocated paths.
        policy["excludeTurns"] = json!(true);
        policy["deferGoalContinuation"] = json!(true);
        call(2, "thread/fork", policy)
    } else {
        if job.leader() {
            policy["dynamicTools"] = dynamic_tools(&job.team);
        }
        call(2, "thread/start", policy)
    }
}
fn result(m: &Value) -> Result<&Value> {
    if let Some(e) = m.get("error") {
        crate::access::check(e)?;
        bail!("{}", redact(&as_text(&e["message"])))
    }
    m.get("result")
        .context(t!("Codex did not return a result", "Codex thiếu kết quả"))
}
pub fn models(exe: &Path, cwd: &Path) -> Result<Vec<String>> {
    model_list(exe, cwd).map_err(|e| crate::access::explain(e, Provider::Codex, ""))
}
fn model_list(exe: &Path, cwd: &Path) -> Result<Vec<String>> {
    let mut child = Process::new(exe, &["app-server".into()], cwd)?;
    child.send(&init())?;
    let start = Instant::now();
    let mut list = vec![];
    let mut id = 1;
    loop {
        ensure!(
            start.elapsed() < Duration::from_secs(15),
            t!("Getting the models timed out", "Hết giờ lấy model")
        );
        let Some(m) = child.read(80)? else { continue };
        if m["id"].as_u64() != Some(id) || m.get("method").is_some() {
            continue;
        }
        let response = result(&m)?;
        if id == 1 {
            child.send(&initialized())?
        } else {
            for row in response["data"]
                .as_array()
                .context(t!("The model list is missing", "Thiếu danh sách model"))?
            {
                if row["hidden"] == true {
                    continue;
                }
                if let Some(name) = row["model"].as_str().or(row["id"].as_str()) {
                    list.push(name.to_string());
                }
            }
            if response["nextCursor"].as_str().is_none_or(str::is_empty) {
                break;
            }
        }
        id += 1;
        ensure!(
            id < 100,
            t!("Too many pages of models", "Quá nhiều trang model")
        );
        child.send(&call(
            id,
            "model/list",
            json!({"limit":100,"cursor":response["nextCursor"],"includeHidden":false}),
        ))?;
    }
    list.sort();
    list.dedup();
    Ok(list)
}
// Codex reports the shell's argv as one POSIX-quoted string, on Windows too:
// "C:\\...\\powershell.exe" -Command 'cargo test'
pub(crate) fn script(command: &str) -> Option<String> {
    let mut argv = shell_words::split(command).ok()?;
    let script = argv.pop()?;
    let (shell, flags) = argv.split_first()?;
    let shell = shell.rsplit(['/', '\\']).next()?.to_ascii_lowercase();
    let flags: Vec<_> = flags.iter().map(|f| f.to_ascii_lowercase()).collect();
    let flags: Vec<_> = flags.iter().map(String::as_str).collect();
    matches!(
        (shell.trim_end_matches(".exe"), &flags[..]),
        ("bash" | "sh" | "zsh", ["-c" | "-lc"])
            | (
                "powershell" | "pwsh",
                ["-command"] | ["-noprofile", "-command"]
            )
            | ("cmd", ["/c"])
    )
    .then_some(script)
}
// Only classify explicit tool events, never the user prompt or assistant prose.
fn command_work(command: &str) -> Work {
    let inner = script(command);
    let command = inner.as_deref().unwrap_or(command);
    if command.contains(['|', ';', '&', '\n']) {
        return Work::General;
    }
    if command
        .split_ascii_whitespace()
        .take(3)
        .eq(["cargo", "nextest", "run"])
    {
        return Work::Testing;
    }
    let mut words = command.split_ascii_whitespace();
    match (words.next(), words.next()) {
        (Some("pytest" | "jest" | "vitest" | "ctest"), _)
        | (
            Some("cargo" | "go" | "npm" | "pnpm" | "yarn" | "bun" | "dotnet" | "deno"),
            Some("test"),
        ) => Work::Testing,
        _ => Work::General,
    }
}
// A completed tool may omit its command, and multiple tools can overlap.
// Keep only active identifiers and their visual state for this turn.
#[derive(Default)]
struct WorkTracker(Vec<(String, Work)>);
impl WorkTracker {
    fn update(&mut self, id: &str, work: Work) -> Option<Work> {
        if id.is_empty() {
            return None;
        }
        let previous = self.current();
        self.0.retain(|(key, _)| key != id);
        if work != Work::General {
            self.0.push((id.to_owned(), work));
        }
        let current = self.current();
        (current != previous).then_some(current)
    }
    fn current(&self) -> Work {
        self.0.last().map_or(Work::General, |(_, work)| *work)
    }
}
struct Runtime {
    wake: Option<eframe::egui::Context>,
    id: u64,
    turn: usize,
    start: Instant,
    rx: Receiver<Control>,
    events: Sender<Update>,
    exe: PathBuf,
    app: Option<(Process, String, String)>,
    completed_claude: Option<Process>,
    closing: bool,
}
impl Runtime {
    fn emit(&self, event: Event) {
        let urgent = matches!(
            event,
            Event::End(..) | Event::Request(_) | Event::Steered(_) | Event::Bound(_)
        );
        let _ = self.events.send(Update {
            session: self.id,
            turn: self.turn,
            ms: self.start.elapsed().as_millis() as u64,
            event,
        });
        if let Some(ctx) = &self.wake {
            ctx.request_repaint_after(Duration::from_millis(if urgent { 0 } else { 65 }));
        }
    }
    fn run(&mut self) {
        while !self.closing {
            match self.rx.recv_timeout(Duration::from_secs(180)) {
                Ok(Control::Run(mut job, turn, start)) => {
                    self.turn = turn;
                    self.start = start;
                    let mut counter = Counter::new(
                        job.total,
                        job.thread.is_some() || job.snapshot.is_some() || job.fork.is_some(),
                    );
                    let mut before = None;
                    let result = (|| {
                        if job.isolate {
                            let (dir, tree) = crate::project::isolate(&job.cwd, &job.data)?;
                            job.cwd = dir.clone();
                            self.emit(Event::Worktree(dir, tree));
                        }
                        if job.role.name == "cross-reviewer"
                            && job.role.read_only
                            && !job.role.engine.is_api()
                        {
                            before = context::revision(&job.cwd);
                        }
                        self.execute(&job, &mut counter)
                    })();
                    let (state, error) = match result {
                        Ok(state) => (state, String::new()),
                        Err(e) => {
                            self.app = None;
                            let message = if let Some(&issue) = e.downcast_ref::<AccessIssue>() {
                                self.emit(Event::Limit(Limit::Access(issue), None));
                                let key_env = job
                                    .api
                                    .as_ref()
                                    .map_or("", |api| api.provider.key_env.as_str());
                                issue.message(job.role.engine, key_env)
                            } else {
                                redact(&format!("{e:#}"))
                            };
                            (Status::Failed, message)
                        }
                    };
                    if job.delegated {
                        self.app = None;
                    }
                    if state != Status::Done {
                        self.app = None;
                    } else if let Some(hash) = before
                        && context::revision(&job.cwd).as_ref() == Some(&hash)
                    {
                        self.emit(Event::Revision(hash));
                    }
                    self.emit(Event::End(state, counter.total, counter.current, error));
                    // Queued turns on this worker resume only after the CLI exits.
                    if let Some(child) = self.completed_claude.take() {
                        child.finish();
                    }
                }
                Ok(Control::Close) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {
                    self.app = None;
                    self.emit(Event::Idle);
                }
                _ => {}
            }
        }
    }
    fn cancelled(&mut self, child: &mut Process) -> Result<bool> {
        loop {
            match self.rx.try_recv() {
                Ok(Control::Steer(n, request)) => {
                    if n == self.turn
                        && let Err(err) = child.send(&request)
                    {
                        self.emit(Event::Steered(Err(err.to_string())));
                    }
                }
                Ok(Control::Reply(_, res)) if res["type"] == "control_response" => {
                    child.send(&res)?
                }
                Ok(Control::Reply(id, res)) => child.send(&reply(id, res))?,
                Ok(Control::Stop) => return Ok(true),
                Ok(Control::Close) | Err(mpsc::TryRecvError::Disconnected) => {
                    self.closing = true;
                    return Ok(true);
                }
                Err(mpsc::TryRecvError::Empty) => return Ok(false),
                Ok(Control::Run(..)) => {
                    bail!(t!("A turn is already running", "Đã có lượt đang chạy"))
                }
            }
        }
    }
    fn command_result(&self, item: &Value) {
        if matches!(
            item["type"].as_str(),
            Some("commandExecution" | "command_execution")
        ) && let Some(code) = item["exitCode"].as_i64().or(item["exit_code"].as_i64())
            && let Some(command) = item["command"].as_str()
        {
            let ok = code == 0 && !matches!(item["status"].as_str(), Some("failed" | "declined"));
            self.emit(Event::Check(redact(command), ok));
        }
    }
    fn limit(&self, error: &Value) -> bool {
        if let Some(v) = crate::quota::structured(error) {
            let reset = error
                .get("resetsAt")
                .or_else(|| error.get("reset_at"))
                .and_then(Value::as_i64)
                .and_then(|t| {
                    if t > 10_000_000_000 {
                        chrono::DateTime::from_timestamp_millis(t)
                    } else {
                        chrono::DateTime::from_timestamp(t, 0)
                    }
                })
                .map(|d| d.timestamp());
            self.emit(Event::Limit(v, reset));
            return true;
        }
        false
    }
    fn handshake(&mut self, p: &mut Process, id: u64) -> Result<Option<Value>> {
        let start = Instant::now();
        loop {
            if self.cancelled(p)? {
                return Ok(None);
            }
            ensure!(
                start.elapsed() < Duration::from_secs(12),
                t!(
                    "Codex took too long to start",
                    "Codex khởi tạo quá thời gian"
                )
            );
            let Some(m) = p.read(30)? else { continue };
            if m.get("method").is_none() && m["id"] == id {
                if self.limit(&m["error"]) {
                    bail!(Limited)
                }
                return Ok(Some(result(&m)?.clone()));
            }
            if m.get("method").is_some() && m.get("id").is_some() {
                reject(p, &m)?;
            }
        }
    }
    fn execute(&mut self, job: &Job, counter: &mut Counter) -> Result<Status> {
        if job.role.private {
            ensure!(
                job.profile.is_some()
                    && job.role.read_only
                    && job.files.is_empty()
                    && job.thread.is_none(),
                t!(
                    "The private configuration is missing",
                    "Thiếu cấu hình riêng"
                )
            );
            return self.exec(job, counter, &job.text, &[]);
        }
        let (text, images) = context::message(&job.data, &job.text, &job.files)?;
        ensure!(
            job.role.valid(),
            t!("The role is not valid", "Vai trò không hợp lệ")
        );
        if let Some(source) = &job.snapshot {
            ensure!(
                source.engine == job.role.engine,
                t!("The session's provider is wrong", "Sai nhà cung cấp phiên")
            );
            if job.thread.is_none() {
                source.verify(&job.data)?;
            }
        }
        if job.role.engine.is_api() {
            return self.api_chat(job, counter, &text, &images);
        }
        if matches!(job.role.engine, Provider::Plugin(_)) {
            return self.plugin(job, counter, &text, &images);
        }
        if job.role.engine == Provider::Claude {
            return self.claude(job, counter, &text, &images);
        }
        if self
            .app
            .as_mut()
            .is_some_and(|(p, tid, _)| p.exited() || job.thread.as_ref() != Some(tid))
        {
            self.app = None
        }
        let (mut child, thread, model) = if let Some(app) = self.app.take() {
            app
        } else {
            let mut args = vec!["app-server".into()];
            job.restrict_mcp(&mut args);
            let mut p = Process::new(&self.exe, &args, &job.cwd)?;
            p.send(&init())?;
            match self.handshake(&mut p, 1) {
                Ok(None) => return Ok(Status::Stopped),
                Ok(Some(_)) => {}
                Err(e) => {
                    drop(p);
                    if e.is::<Limited>()
                        || e.is::<AccessIssue>()
                        || job.leader()
                        || job.snapshot.is_some()
                        || job.fork.is_some()
                    {
                        return Err(e);
                    }
                    self.emit(Event::Item(
                        String::new(),
                        "info".into(),
                        tf!(
                            "The app-server is not ready ({e}). Switching to read-only exec.",
                            "App-server chưa sẵn sàng ({e}). Chuyển sang exec chỉ đọc."
                        ),
                    ));
                    return self.exec(job, counter, &text, &images);
                }
            }
            p.send(&initialized())?;
            p.send(&thread_request(job))?;
            let Some(r) = self.handshake(&mut p, 2)? else {
                return Ok(Status::Stopped);
            };
            let tid = as_text(&r["thread"]["id"]);
            ensure!(
                !tid.is_empty()
                    && job.thread.as_ref().is_none_or(|t| t == &tid)
                    && job
                        .fork
                        .as_ref()
                        .and_then(|f| f.thread.as_ref())
                        .is_none_or(|id| *id != tid)
                    && job.snapshot.as_ref().is_none_or(|s| s.id != tid),
                t!("The Codex session ID is wrong", "Sai ID phiên Codex")
            );
            (p, tid, as_text(&r["model"]))
        };
        self.emit(Event::Ready {
            thread: thread.clone(),
            model: model.clone(),
            mode: "app-server".into(),
        });
        let mut input: Vec<_> = images
            .iter()
            .map(|p| json!({"type":"localImage","path":p}))
            .collect();
        input.push(json!({"type":"text","text":text,"text_elements":[]}));
        let mut params = json!({"threadId":thread,"input":input});
        if !job.role.effort.is_empty() {
            params["effort"] = json!(job.role.effort)
        }
        if !job.role.model.is_empty() {
            params["model"] = json!(job.role.model)
        }
        let call_id = 3 + self.turn as u64;
        child.send(&call(call_id, "turn/start", params))?;
        let mut turn = String::new();
        let steer_id = format!("steer-{}", self.turn);
        let mut live: HashMap<String, String> = HashMap::new();
        let mut changes = HashMap::new();
        let mut jobs = WorkTracker::default();
        let mut progress = progress::Progress::default();
        let mut last = Instant::now();
        self.emit(Event::Process(child.pid()));
        let mut last_error = String::new();
        loop {
            if self.cancelled(&mut child)? {
                if !turn.is_empty() {
                    let _ = child.send(&call(
                        call_id + 1,
                        "turn/interrupt",
                        json!({"threadId":thread,"turnId":turn}),
                    ));
                }
                return Ok(Status::Stopped);
            }
            ensure!(
                !turn.is_empty() || self.start.elapsed() < Duration::from_secs(60),
                t!(
                    "The turn was not confirmed. Check the history before trying again.",
                    "Chưa nhận xác nhận lượt. Kiểm tra lịch sử trước khi thử lại."
                )
            );
            progress.poll(self, &mut child);
            let Some(mut m) = child.read(30)? else {
                continue;
            };
            let mut payload = m.get_mut("params").map(Value::take).unwrap_or_default();
            let method = m["method"].as_str().unwrap_or("");
            if method.is_empty() {
                progress.page(self, &m);
                if m["id"] == call_id {
                    self.limit(&m["error"]);
                    turn = as_text(&result(&m)?["turn"]["id"]);
                    if !turn.is_empty() {
                        self.emit(Event::Bound(turn.clone()));
                    }
                } else if m["id"] == steer_id {
                    let ack = result(&m)
                        .map_err(|e| crate::access::explain(e, Provider::Codex, ""))
                        .and_then(|v| {
                            ensure!(
                                v["turnId"] == turn,
                                t!("The adjusted turn is wrong", "Sai lượt điều chỉnh")
                            );
                            Ok(())
                        });
                    self.emit(Event::Steered(ack.map_err(|e| e.to_string())));
                }
                continue;
            }
            let p = &mut payload;
            if m.get("id").is_none() && p["threadId"].as_str().is_some_and(|id| id != thread) {
                progress.notification(self, &thread, job.delegated, method, p);
                continue;
            }
            if p["threadId"].as_str().is_some_and(|id| id != thread)
                || !turn.is_empty() && p["turnId"].as_str().is_some_and(|id| id != turn)
            {
                if m.get("id").is_some() {
                    reject(&mut child, &m)?;
                }
                continue;
            }
            if m.get("id").is_some() {
                let allowed = match method {
                    "item/tool/call" => {
                        job.leader()
                            && matches!(p["tool"].as_str(), Some("nyx_delegate" | "nyx_propose"))
                    }
                    "item/tool/requestUserInput" => true,
                    "item/commandExecution/requestApproval"
                    | "item/fileChange/requestApproval"
                    | "item/permissions/requestApproval"
                    | "applyPatchApproval"
                    | "execCommandApproval" => !job.role.read_only,
                    _ => false,
                };
                if !allowed {
                    reject(&mut child, &m)?;
                    continue;
                }
                let detail = request_detail(method, p, changes.get(&as_text(&p["itemId"])));
                self.emit(Event::Request(Request {
                    id: m["id"].clone(),
                    method: method.into(),
                    params: p.clone(),
                    detail,
                }));
                continue;
            }
            progress.notification(self, &thread, job.delegated, method, p);
            match method {
                "account/rateLimits/updated" => {
                    if let Some(data) = crate::meter::Snapshot::codex(p) {
                        self.emit(Event::Meter(data));
                    }
                }
                "turn/started" if turn.is_empty() => {
                    turn = as_text(&p["turn"]["id"]);
                    if !turn.is_empty() {
                        self.emit(Event::Bound(turn.clone()));
                    }
                }
                "thread/tokenUsage/updated" if !turn.is_empty() && p["turnId"] == turn => {
                    let usage = &p["tokenUsage"];
                    if let (Some(used), Some(cap)) = (
                        usage["last"]["totalTokens"].as_f64(),
                        usage["modelContextWindow"].as_f64().filter(|n| *n > 0.),
                    ) {
                        self.emit(Event::ContextPercent(used / cap * 100.));
                    }
                    counter.update(usage);
                    if let Some(u) = counter.current {
                        self.emit(Event::Usage(u))
                    }
                }
                "turn/diff/updated" => {
                    if let Some(diff) = p["diff"].as_str() {
                        self.emit(Event::Diff(truncate(&redact(diff), 256 * 1024)));
                    }
                }
                "item/agentMessage/delta" => {
                    let id = as_text(&p["itemId"]);
                    let buffer = live.entry(id.clone()).or_default();
                    let first = buffer.is_empty();
                    if let Some(chunk) = p["delta"].as_str() {
                        buffer.push_str(chunk)
                    }
                    if first || last.elapsed() > Duration::from_millis(45) {
                        self.emit(Event::Live(id, redact(buffer)));
                        last = Instant::now();
                    }
                }
                "item/started" | "item/completed" => {
                    let item = &p["item"];
                    let id = as_text(&item["id"]);
                    if item["type"] == "fileChange" {
                        changes.insert(id.clone(), item["changes"].clone());
                    }
                    let done = method == "item/completed";
                    let work = match item["type"].as_str() {
                        Some("reasoning") => Work::Thinking,
                        Some("fileChange" | "file_change") => Work::Editing,
                        Some("commandExecution" | "command_execution") => {
                            command_work(item["command"].as_str().unwrap_or_default())
                        }
                        _ => Work::General,
                    };
                    if let Some(state) = jobs.update(&id, if done { Work::General } else { work }) {
                        self.emit(Event::Work(state));
                    }
                    if done {
                        self.command_result(item);
                        live.remove(&id);
                    }
                    if let Some((kind, text)) = describe(item, done) {
                        self.emit(Event::Item(id, kind.into(), text));
                    }
                }
                "error" if p["willRetry"] != true => {
                    crate::access::check(&p["error"])?;
                    self.limit(&p["error"]);
                    last_error = as_text(&p["error"]["message"]);
                }
                "turn/completed" if !turn.is_empty() && p["turn"]["id"] == turn => {
                    for (id, text) in live {
                        self.emit(Event::Item(id, "assistant".into(), redact(&text)))
                    }
                    if !matches!(
                        p["turn"]["status"].as_str(),
                        Some("completed" | "cancelled" | "interrupted")
                    ) {
                        crate::access::check(&p["turn"]["error"])?;
                    }
                    self.limit(&p["turn"]["error"]);
                    match p["turn"]["status"].as_str() {
                        Some("completed") => {
                            self.app = Some((child, thread, model));
                            return Ok(Status::Done);
                        }
                        Some("interrupted" | "cancelled") => return Ok(Status::Stopped),
                        _ => bail!(
                            "Codex: {}",
                            p["turn"]["error"]["message"]
                                .as_str()
                                .unwrap_or(&last_error)
                        ),
                    }
                }
                _ => {}
            }
        }
    }

    fn exec(
        &mut self,
        job: &Job,
        counter: &mut Counter,
        text: &str,
        images: &[PathBuf],
    ) -> Result<Status> {
        let mut args = vec![
            "exec".into(),
            "--json".into(),
            "--skip-git-repo-check".into(),
            "--sandbox".into(),
            "read-only".into(),
            "-c".into(),
            "approval_policy=\"never\"".into(),
            "-c".into(),
            "web_search=\"disabled\"".into(),
        ];
        if !job.role.model.is_empty() {
            args.extend(["-m".into(), job.role.model.clone()]);
        }
        if !job.role.effort.is_empty() {
            args.extend([
                "-c".into(),
                format!("model_reasoning_effort={:?}", job.role.effort),
            ]);
        }
        let instructions = job.instructions();
        if !instructions.is_empty() {
            args.extend([
                "-c".into(),
                format!(
                    "developer_instructions={}",
                    serde_json::to_string(&instructions)?
                ),
            ]);
        }
        for p in images {
            args.extend(["--image".into(), p.display().to_string()]);
        }
        if let Some(tid) = &job.thread {
            args.extend(["resume".into(), tid.clone()]);
        }
        // Keep repository instructions and project MCP overrides out of private jobs.
        let temp = if let Some(profile) = &job.profile {
            profile.arguments(&mut args)?;
            Some(tempfile::tempdir()?)
        } else {
            job.restrict_mcp(&mut args);
            None
        };
        args.push("-".into());
        let cwd = temp.as_ref().map_or(job.cwd.as_path(), |d| d.path());
        let mut child = Process::new(&self.exe, &args, cwd)?;
        self.emit(Event::Process(child.pid()));
        child.prompt(text)?;
        let mut progress = progress::Progress::default();
        let mut started = false;
        loop {
            if self.cancelled(&mut child)? {
                return Ok(Status::Stopped);
            }
            ensure!(
                started || self.start.elapsed() < Duration::from_secs(90),
                t!(
                    "Codex exec did not respond after 90 seconds. Check your connection and run codex login status.",
                    "Codex exec chưa phản hồi sau 90 giây. Kiểm tra kết nối và chạy codex login status."
                )
            );
            let Some(m) = child.read(40)? else { continue };
            started = true;
            match m["type"].as_str() {
                Some("thread.started") => self.emit(Event::Ready {
                    thread: as_text(&m["thread_id"]),
                    model: job.role.model.clone(),
                    mode: "exec".into(),
                }),
                Some("item.completed" | "item.started") => {
                    let item = &m["item"];
                    if let Some(profile) = &job.profile {
                        match item["type"].as_str() {
                            Some("mcp_tool_call" | "mcpToolCall") => ensure!(
                                profile.accepts(&as_text(&item["server"]), &as_text(&item["tool"])),
                                t!(
                                    "This MCP is outside the private profile",
                                    "MCP ngoài hồ sơ riêng"
                                )
                            ),
                            Some("agent_message" | "agentMessage") => {}
                            Some("command_execution" | "file_change" | "web_search") => {
                                bail!(t!(
                                    "This action is outside the profile's read permission",
                                    "Thao tác ngoài quyền đọc của hồ sơ"
                                ))
                            }
                            _ => continue,
                        }
                    } else {
                        progress.root_item(self, item);
                    }
                    if m["type"] == "item.completed" {
                        self.command_result(item)
                    }
                    if let Some((kind, text)) = describe(item, m["type"] == "item.completed") {
                        self.emit(Event::Item(as_text(&item["id"]), kind.into(), text))
                    }
                }
                Some("turn.completed") => {
                    counter.update(&m["usage"]);
                    return Ok(Status::Done);
                }
                Some("turn.failed" | "error") => {
                    crate::access::check(&m)?;
                    self.limit(&m["error"]);
                    self.limit(&m);
                    bail!(
                        "Codex exec: {}",
                        m["error"]["message"]
                            .as_str()
                            .or(m["message"].as_str())
                            .unwrap_or(t!("Error", "Lỗi"))
                    )
                }
                _ => {}
            }
        }
    }
}
fn reject(p: &mut Process, m: &Value) -> Result<()> {
    let req = Request {
        id: m["id"].clone(),
        method: as_text(&m["method"]),
        params: Value::Null,
        detail: String::new(),
    };
    p.send(&reply(
        req.id.clone(),
        req.response(false, t!("The request was rejected", "Yêu cầu bị từ chối")),
    ))
}
fn request_detail(method: &str, p: &Value, changes: Option<&Value>) -> String {
    let mut details = p.clone();
    if let Some(files) = changes {
        details["changes"] = files.clone();
    }
    for key in ["threadId", "turnId", "itemId", "callId"] {
        details.as_object_mut().map(|obj| obj.remove(key));
    }
    format!(
        "{method}\n{}",
        redact(&serde_json::to_string_pretty(&details).unwrap_or_default())
    )
}
fn describe(item: &Value, done: bool) -> Option<(&'static str, String)> {
    let exit = item["exitCode"].as_i64().or(item["exit_code"].as_i64());
    let failed = matches!(item["status"].as_str(), Some("declined" | "failed"))
        || exit.is_some_and(|x| x != 0);
    let kind = if failed {
        "error"
    } else if done {
        "tool"
    } else {
        "running"
    };
    let text = match item["type"].as_str()? {
        "agentMessage" | "agent_message" if done => {
            return Some((
                if item["phase"] == "commentary" {
                    "commentary"
                } else {
                    "assistant"
                },
                redact(&as_text(&item["text"])),
            ));
        }
        "commandExecution" | "command_execution" => {
            let output = item["aggregatedOutput"]
                .as_str()
                .or(item["aggregated_output"].as_str())
                .unwrap_or("")
                .trim_end();
            let mut text = format!("$ {}", as_text(&item["command"]));
            if !output.is_empty() {
                text.push('\n');
                text.push_str(output);
            }
            if let Some(code) = exit {
                text.push_str(&format!("\nexit {code}"));
            }
            text
        }
        "fileChange" | "file_change" => {
            let mut text = String::from(t!("File changes", "Thay đổi tệp"));
            for change in item["changes"].as_array().into_iter().flatten() {
                let path = change["path"].as_str().unwrap_or_default();
                let kind = change["kind"]["type"].as_str().unwrap_or("edit");
                let diff = change["diff"].as_str().unwrap_or_default();
                text.push_str(&format!("\n{kind} · {path}\n{diff}"));
                if text.len() > 16000 {
                    break;
                }
            }
            text
        }
        "mcpToolCall" | "mcp_tool_call" => {
            format!("{} · {}", as_text(&item["server"]), as_text(&item["tool"]))
        }
        "dynamicToolCall" => format!("NyxOS · {}", as_text(&item["tool"])),
        "webSearch" | "web_search" => tf!("Search · {}", "Tìm kiếm · {}", as_text(&item["query"])),
        "plan" => as_text(&item["text"]),
        "collabAgentToolCall" => {
            format!("{} · {}", as_text(&item["tool"]), as_text(&item["status"]))
        }
        _ => return None,
    };
    Some((kind, truncate(&redact(&text), 16000)))
}
pub fn executable() -> PathBuf {
    process::codex()
}

#[cfg(test)]
mod work_tests {
    use super::*;
    #[test]
    fn script_reads_the_command_inside_each_shell() {
        // PowerShell strings as Codex CLI 0.171.0 sent them on Windows.
        let ps = r#""C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe" -Command "#;
        for (arg, expected) in [
            ("'cargo test --lib'", "cargo test --lib"),
            (r#""python -c 'print(1)'""#, "python -c 'print(1)'"),
            (r#"'python -c "print(2)"'"#, r#"python -c "print(2)""#),
            (r#""t --a 'a b' --b \"c d\"""#, r#"t --a 'a b' --b "c d""#),
        ] {
            for shell in [
                ps,
                "pwsh -NoProfile -Command ",
                "/bin/bash -lc ",
                "cmd.exe /c ",
            ] {
                assert_eq!(script(&format!("{shell}{arg}")).as_deref(), Some(expected));
            }
        }
        assert_eq!(command_work(&format!("{ps}'cargo test'")), Work::Testing);
        for other in [
            "cargo test",
            "echo -Command 'cargo test'",
            "powershell -File 'cargo test'",
            "bash -lc 'echo skip' 'cargo test'",
            "bash -lc 'cargo test",
        ] {
            assert_eq!(script(other), None, "{other}");
        }
    }
    #[test]
    fn phase_requires_a_real_tool_and_tracks_overlapping_completions() {
        assert_eq!(command_work("echo cargo test"), Work::General);
        assert_eq!(
            command_work("/bin/bash -lc 'cargo test --lib'"),
            Work::Testing
        );
        assert_eq!(command_work("cargo test --lib"), Work::Testing);
        assert_eq!(command_work("cargo nextest list"), Work::General);
        let mut tracker = WorkTracker::default();
        assert_eq!(tracker.update("a", Work::Testing), Some(Work::Testing));
        assert_eq!(tracker.update("b", Work::Editing), Some(Work::Editing));
        assert_eq!(tracker.update("c", Work::Testing), Some(Work::Testing));
        assert_eq!(tracker.update("a", Work::General), None);
        assert_eq!(tracker.update("c", Work::General), Some(Work::Editing));
        assert_eq!(tracker.update("b", Work::General), Some(Work::General));
    }
}
