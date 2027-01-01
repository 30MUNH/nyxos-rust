use crate::{
    agents::{Activity, Agents},
    context,
    model::*,
    protocol::{self, Control, Event, Job, Request, Update, Worker},
    store::Store,
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
    time::Instant,
};

const DIRECT_REQUEST: &str = "The user chose to have this handled in the main session. \
    Do this work directly within your current permissions and do not delegate it again. \
    If you lack a permission, tell the user clearly.";

pub struct Pending {
    pub isolate: bool,
    pub session: u64,
    pub request: Request,
    pub answer: String,
    pub since: Instant,
}
struct ClosingWorker {
    id: u64,
    fork_source: Option<u64>,
    worker: Worker,
}
pub struct Engine {
    pub meters: std::collections::BTreeMap<String, crate::meter::Snapshot>,
    pub stats_revision: u64,
    pub(crate) meters_changed: bool,
    pub wake: Option<eframe::egui::Context>,
    pub agents: Agents,
    pub alerts: Vec<(u64, Status)>,
    checkpoint: HashMap<u64, u64>,
    pub steering: HashMap<u64, String>,
    pub accepted: Vec<(u64, String)>,
    pub sessions: Vec<Session>,
    pub settings: Settings,
    profiles: crate::private::Registry,
    pub store: Store,
    pub pending: Vec<Pending>,
    pub errors: Vec<String>,
    pub timers: HashMap<u64, Instant>,
    pub(crate) work: HashMap<u64, Work>,
    pub live: HashMap<u64, (String, String)>,
    pub pids: HashMap<u64, u32>,
    workers: HashMap<u64, Worker>,
    closing_workers: Vec<ClosingWorker>,
    delegations: HashMap<u64, (u64, Request)>,
    rx: Receiver<Update>,
    tx: Sender<Update>,
    exe: PathBuf,
    next_id: u64,
}
impl Engine {
    pub fn open(dir: PathBuf, exe: PathBuf) -> Result<Self> {
        let store = Store::open(dir)?;
        let mut settings = store.settings()?;
        crate::lang::apply(&mut settings);
        let (mut sessions, mut errors) = store.load()?;
        if errors.is_empty() {
            crate::history::import(&store, &mut settings, &mut sessions)?;
        }
        let profiles = crate::private::Registry::load(&store.dir, &mut settings, &mut errors);
        settings.current = settings
            .current
            .filter(|id| sessions.iter().any(|s| s.id == *id));
        let max_file = std::fs::read_dir(store.dir.join("sessions"))?
            .flatten()
            .filter_map(|e| e.path().file_stem()?.to_str()?.parse::<u64>().ok())
            .max()
            .unwrap_or(0);
        let next_id = max_file
            .checked_add(1)
            .context(t!("No session IDs left", "Hết ID phiên"))?;
        let (tx, rx) = mpsc::channel();
        Ok(Self {
            meters: Default::default(),
            stats_revision: 0,
            meters_changed: false,
            profiles,
            agents: Agents::default(),
            alerts: vec![],
            checkpoint: HashMap::new(),
            wake: None,
            steering: HashMap::new(),
            accepted: vec![],
            settings,
            sessions,
            store,
            errors,
            exe,
            next_id,
            tx,
            rx,
            pids: HashMap::new(),
            workers: HashMap::new(),
            closing_workers: Vec::new(),
            timers: HashMap::new(),
            work: HashMap::new(),
            live: HashMap::new(),
            pending: vec![],
            delegations: HashMap::new(),
        })
    }
    pub fn index(&self, id: u64) -> Option<usize> {
        self.sessions.iter().position(|s| s.id == id)
    }
    pub(crate) fn delegating_parent(&self, child: u64) -> Option<u64> {
        self.delegations.get(&child).map(|(parent, _)| *parent)
    }
    // No extra polling: elapsed on the active turn is the timestamp of its last event.
    pub fn quiet_seconds(&self, session: &Session) -> Option<u64> {
        let timer = self.timers.get(&session.id)?;
        let turn = &session.turns[session.active()?];
        if turn.status != Status::Running
            || self
                .delegations
                .values()
                .any(|(parent, _)| *parent == session.id)
        {
            return None;
        }
        let seconds = timer
            .elapsed()
            .saturating_sub(std::time::Duration::from_millis(turn.elapsed))
            .as_secs();
        (seconds >= 30).then_some(seconds)
    }
    pub fn selected(&self) -> Option<usize> {
        self.settings.current.and_then(|id| self.index(id))
    }
    pub fn select(&mut self, id: u64) {
        self.settings.current = Some(id);
        self.save_config();
    }
    pub fn save_config(&mut self) {
        if let Err(e) = self.store.save_settings(&self.settings) {
            self.errors.push(e.to_string())
        }
    }
    pub fn save(&mut self, i: usize) {
        if let Err(e) = self.store.save(&self.sessions[i]) {
            self.errors.push(e.to_string())
        }
    }
    pub fn create(&mut self, path: Option<&Path>, role: Role, parent: Option<u64>) -> Result<u64> {
        self.create_workspace(path, role, parent, false)
    }
    pub fn create_workspace(
        &mut self,
        path: Option<&Path>,
        role: Role,
        parent: Option<u64>,
        isolate: bool,
    ) -> Result<u64> {
        if role.engine.is_api() {
            ensure!(
                !isolate,
                t!(
                    "API chat does not use worktrees",
                    "Chat API không dùng worktree"
                )
            );
            self.settings
                .api(role.engine)
                .context(t!(
                    "Open AI connections to turn on the API",
                    "Mở Kết nối AI để bật API"
                ))?
                .validate()?;
        }
        ensure!(
            !isolate || path.is_some(),
            t!(
                "Choose a Git project to create a worktree",
                "Chọn dự án Git để tạo worktree"
            )
        );
        ensure!(
            role.valid(),
            t!(
                "The name, model or effort is not valid",
                "Tên, model hoặc effort không hợp lệ"
            )
        );
        let id = self.next_id;
        let cwd = match path {
            Some(p) => self.store.cwd(p)?,
            None => self.store.scratch(id)?,
        };
        let mut s = Session::new(id, cwd, role);
        s.parent = parent;
        s.isolate = isolate;
        self.profiles.resolve(&s, &self.store.dir)?;
        self.store.save(&s)?;
        self.next_id += 1;
        self.sessions.push(s);
        Ok(id)
    }
    pub fn branch(&mut self, i: usize, count: usize, isolate: bool) -> Result<u64> {
        let src = self
            .sessions
            .get(i)
            .context(t!("The original session is missing", "Thiếu phiên gốc"))?;
        ensure!(
            !src.role.private,
            t!(
                "Private agents do not support branching",
                "Agent riêng không hỗ trợ phân nhánh"
            )
        );
        ensure!(
            src.active().is_none() && src.queued() == 0 && count <= src.turns.len(),
            t!(
                "Wait for the original session to finish",
                "Chờ phiên gốc hoàn tất"
            )
        );
        ensure!(
            src.thread.is_some() || src.snapshot.is_some(),
            t!(
                "There is no history to branch from yet",
                "Chưa có lịch sử để phân nhánh"
            )
        );
        ensure!(
            matches!(src.role.engine, Provider::Codex | Provider::Claude),
            t!(
                "This provider does not support branching sessions yet",
                "Nhà cung cấp này chưa hỗ trợ phân nhánh phiên"
            )
        );
        let last = if src.role.engine == Provider::Codex {
            src.turns[..count].last().and_then(|t| t.turn_id.clone())
        } else {
            None
        };
        ensure!(
            count == src.turns.len() || last.is_some(),
            t!("This point has no turn ID yet", "Mốc này chưa có ID lượt")
        );
        let cwd = self
            .store
            .cwd(if isolate { src.project() } else { &src.cwd })?;
        let id = self.next_id;
        let mut s = Session::new(id, cwd, src.role.clone());
        s.title = tf!(
            "Branch #{} · {}",
            "Nhánh #{} · {}",
            src.id,
            context::truncate(src.display(), 64)
        );
        s.fork = Some(crate::model::Fork {
            source: src.id,
            thread: src.thread.clone(),
            last,
            count,
        });
        s.snapshot = src.snapshot.clone();
        s.isolate = isolate;
        self.store.save(&s)?;
        self.next_id += 1;
        self.sessions.push(s);
        Ok(id)
    }
    pub fn add_role(&mut self, mut role: Role) -> Result<()> {
        ensure!(
            !role.private && role.valid() && !role.instructions.trim().is_empty(),
            t!(
                "Check the role's name and instructions",
                "Kiểm tra tên và chỉ dẫn vai trò"
            )
        );
        ensure!(
            role.name != "claude"
                && !self
                    .settings
                    .roles
                    .iter()
                    .chain(&self.settings.disabled)
                    .any(|r| r.name == role.name),
            t!("That name already exists", "Tên đã tồn tại")
        );
        role.seat = self.settings.free_seat(role.room).context(t!(
            "This room already has 64 members",
            "Phòng đã đủ 64 thành viên"
        ))?;
        self.settings.roles.push(role);
        if let Err(e) = self.store.save_settings(&self.settings) {
            self.settings.roles.pop();
            return Err(e);
        }
        Ok(())
    }
    pub(crate) fn update_role(&mut self, mut role: Role) -> Result<()> {
        ensure!(
            role.valid() && !role.private,
            t!(
                "The role configuration is not valid",
                "Cấu hình vai trò không hợp lệ"
            )
        );
        let index = self
            .settings
            .roles
            .iter()
            .position(|r| r.name == role.name && !r.private)
            .context(t!(
                "This role is no longer in the team",
                "Vai trò không còn trong đội"
            ))?;
        let old = &self.settings.roles[index];
        role.seat = if role.room == old.room {
            old.seat
        } else {
            self.settings.free_seat(role.room).context(t!(
                "This room already has 64 members",
                "Phòng đã đủ 64 thành viên"
            ))?
        };
        let previous = std::mem::replace(&mut self.settings.roles[index], role);
        if let Err(e) = self.store.save_settings(&self.settings) {
            self.settings.roles[index] = previous;
            return Err(e);
        }
        Ok(())
    }
    pub(crate) fn validate_connection(&self, role: &Role) -> Result<()> {
        if role.engine.is_api() {
            ensure!(
                role.valid(),
                t!(
                    "Check the model and read-only mode",
                    "Kiểm tra model và chế độ chỉ đọc"
                )
            );
            self.settings
                .api(role.engine)
                .context(t!(
                    "Open AI connections to turn on the API",
                    "Mở Kết nối AI để bật API"
                ))?
                .validate()?;
        }
        if matches!(role.engine, Provider::Plugin(_)) {
            let c = self.settings.connector(role.engine).context(t!(
                "Open AI connections to turn on the adapter",
                "Mở Kết nối AI để bật adapter"
            ))?;
            ensure!(
                role.read_only || c.writes,
                t!("This connection is read-only", "Kết nối chỉ cho phép đọc")
            );
            ensure!(
                c.executable.is_absolute() && c.executable.is_file(),
                t!(
                    "A full path to the adapter is needed",
                    "Cần đường dẫn đầy đủ tới adapter"
                )
            );
        }
        Ok(())
    }

    pub fn enqueue(&mut self, id: u64, text: String, files: Vec<Attachment>) -> Result<()> {
        self.enqueue_checked(id, text, files, String::new(), None)
    }
    pub(crate) fn enqueue_checked(
        &mut self,
        id: u64,
        text: String,
        files: Vec<Attachment>,
        test: String,
        workflow: Option<(i64, String)>,
    ) -> Result<()> {
        let i = self
            .index(id)
            .context(t!("The session does not exist", "Phiên không tồn tại"))?;
        let session = &self.sessions[i];
        self.profiles.resolve(session, &self.store.dir)?;
        let text = if session.role.private {
            ensure!(
                files.is_empty() && test.is_empty() && text.len() <= 16000,
                t!(
                    "Private agents accept up to 16 KB of text",
                    "Agent riêng nhận văn bản tối đa 16 KB"
                )
            );
            crate::private::clean(&text, 16000)
        } else {
            text
        };
        self.validate_connection(&session.role)?;
        if session.role.engine.is_api() {
            ensure!(
                files.is_empty(),
                t!(
                    "API connections accept text. Paste the content into the chat box.",
                    "Kết nối API nhận văn bản. Hãy dán nội dung vào ô chat."
                )
            );
        }
        if session.thread.is_none()
            && let Some(f) = &session.fork
            && f.last.is_none()
            && f.thread.is_some()
        {
            ensure!(
                self.index(f.source)
                    .is_some_and(|n| self.sessions[n].turns.len() == f.count),
                t!(
                    "The original session has changed. Create a new branch.",
                    "Phiên gốc đã thay đổi. Hãy tạo nhánh mới."
                )
            );
        }
        let s = &mut self.sessions[i];
        ensure!(
            !text.trim().is_empty() || !files.is_empty(),
            t!(
                "Enter a message or attach a file",
                "Nhập nội dung hoặc đính kèm tệp"
            )
        );
        ensure!(
            text.len() <= 400000 && s.queued() < 10,
            t!(
                "Up to 10 queued messages, 400 KB each",
                "Tối đa 10 tin chờ và 400 KB mỗi tin"
            )
        );
        self.store.cwd(&s.cwd)?;
        let mut turn = Turn::new(text, files, &s.role);
        turn.required_test = test;
        turn.workflow = workflow;
        let old_title = s.title.clone();
        if s.title.is_empty() {
            s.title = if turn.text.trim().is_empty() {
                t!("Attachment", "Tệp đính kèm").into()
            } else {
                context::truncate(
                    &context::redact(turn.text.trim().lines().next().unwrap_or_default()),
                    90,
                )
            };
        }
        s.updated = turn.at;
        s.turns.push(turn);
        if let Err(e) = self.store.save(s) {
            s.title = old_title;
            s.turns.pop();
            return Err(e);
        }
        self.pump(i);
        Ok(())
    }
    pub(crate) fn pump(&mut self, i: usize) {
        let s = &self.sessions[i];
        if s.active().is_some() || s.paused || s.blocked().is_some() {
            return;
        }
        let Some(turn) = s.turns.iter().position(|t| t.status == Status::Queued) else {
            return;
        };
        let id = s.id;
        let t = &s.turns[turn];
        let profile = match self.profiles.resolve(s, &self.store.dir) {
            Ok(profile) => profile,
            Err(e) => {
                self.finish(i, turn, Status::Failed, e.to_string());
                return;
            }
        };
        let memory = if self.settings.memory && profile.is_none() && !s.role.engine.is_api() {
            context::observation(&self.sessions, &s.cwd, &s.role.name)
        } else {
            String::new()
        };
        let team = if s.role.engine.is_api()
            || s.parent.is_some()
            || !matches!(s.role.name.as_str(), "lead" | "deputy-lead")
        {
            vec![]
        } else {
            self.settings
                .roles
                .iter()
                .filter(|r| {
                    !matches!(r.name.as_str(), "lead" | "deputy-lead" | DIRECT)
                        && self.profiles.visible(r, &s.cwd)
                        && (!s.role.read_only || r.read_only)
                        && (!r.engine.is_api() || self.settings.api(r.engine).is_some())
                        && (!matches!(r.engine, Provider::Plugin(_))
                            || self
                                .settings
                                .connector(r.engine)
                                .is_some_and(|c| r.read_only || c.writes))
                })
                .map(|r| r.name.clone())
                .collect()
        };
        let choices = self
            .settings
            .roles
            .iter()
            .filter(|r| r.auto_model && !r.engine.is_api() && team.contains(&r.name))
            .map(|r| {
                let models = match r.engine {
                    Provider::Api(_) => vec![],
                    Provider::Claude => self.settings.claude_aliases.keys().cloned().collect(),
                    Provider::Codex => self.settings.model_list.clone(),
                    Provider::Plugin(_) => self
                        .settings
                        .connector(r.engine)
                        .map(|c| c.models.clone())
                        .unwrap_or_default(),
                };
                (r.name.clone(), models)
            })
            .collect();
        let text = match &profile {
            Some(p) => p.prompt(s, turn),
            None if s.role.engine.is_api() => t.text.clone(),
            None => memory + &self.settings.project_context(s.project()) + &t.text,
        };
        let job = Job {
            profile,
            reserved_servers: self.profiles.shared_servers(),
            connector: self.settings.connector(s.role.engine).cloned(),
            api: self
                .settings
                .api(s.role.engine)
                .cloned()
                .map(|config| crate::api::Chat::new(config, &s.turns[..turn])),
            fork: s.fork.clone(),
            delegated: s.parent.is_some(),
            isolate: s.isolate && s.worktree.is_none(),
            choices,
            cwd: s.cwd.clone(),
            data: self.store.dir.clone(),
            thread: s.thread.clone(),
            snapshot: s.snapshot.clone(),
            role: s.role.clone(),
            total: s.total,
            text,
            files: t.files.clone(),
            team,
        };
        let now = Instant::now();
        if job.delegated {
            self.agents.update(
                id,
                turn,
                "",
                Activity::Start {
                    name: s.role.name.clone(),
                    task: context::truncate(&t.text, 1024),
                },
                now,
            );
        }
        self.timers.insert(id, now);
        let active = &mut self.sessions[i].turns[turn];
        active.queue_ms = Some(
            chrono::Utc::now()
                .timestamp_millis()
                .saturating_sub(active.at)
                .max(0) as u64,
        );
        active.status = Status::Running;
        let worker = self.workers.entry(id).or_insert_with(|| {
            if job.role.engine != Provider::Claude {
                return Worker::new(id, self.tx.clone(), self.exe.clone(), self.wake.clone());
            }
            let source = match (&job.thread, &job.fork) {
                (None, Some(fork)) => fork.source,
                _ => id,
            };
            // Wait for the transcript first. When returning from a finished
            // branch, let its CLI release its memory before starting another.
            let mut closing = self.closing_workers.iter().rev();
            let previous = closing
                .clone()
                .find(|w| w.id == source)
                .or_else(|| closing.find(|w| w.fork_source == Some(source)));
            Worker::start(
                id,
                self.tx.clone(),
                self.exe.clone(),
                self.wake.clone(),
                previous.map(|w| &w.worker),
            )
        });
        if !worker.send(Control::Run(Box::new(job), turn, now)) {
            self.workers.remove(&id);
            self.finish(
                i,
                turn,
                Status::Failed,
                t!("The worker closed the connection", "Worker đã đóng kết nối").into(),
            );
        }
    }
    pub fn steer(&mut self, id: u64, text: String) -> Result<()> {
        let s = &self.sessions[self
            .index(id)
            .context(t!("Session not found", "Không tìm thấy phiên"))?];
        let n = s
            .active()
            .context(t!("The turn has ended", "Lượt đã kết thúc"))?;
        let t = &s.turns[n];
        ensure!(
            t.transport == "app-server" && t.status == Status::Running,
            t!(
                "A running Codex turn is needed",
                "Cần một lượt Codex đang chạy"
            )
        );
        ensure!(
            !text.trim().is_empty() && text.len() <= 400000 && !self.steering.contains_key(&id),
            t!(
                "Check the text or wait for confirmation",
                "Kiểm tra nội dung hoặc chờ xác nhận"
            )
        );
        let turn = t.turn_id.as_ref().context(t!(
            "Waiting for Codex to confirm the turn",
            "Đang chờ Codex xác nhận lượt"
        ))?;
        let request = serde_json::json!({"jsonrpc":"2.0","method":"turn/steer","id":format!("steer-{n}"),
            "params":{"threadId":s.thread,"expectedTurnId":turn,"input":[{"type":"text","text":text,"text_elements":[]}]}});
        ensure!(
            self.workers
                .get(&id)
                .is_some_and(|worker| worker.send(Control::Steer(n, request))),
            t!("The connection was lost", "Đã mất kết nối")
        );
        self.steering.insert(id, text);
        Ok(())
    }
    pub fn stop(&mut self, id: u64, clear: bool) {
        let Some(i) = self.index(id) else { return };
        if clear {
            for t in &mut self.sessions[i].turns {
                if t.status == Status::Queued {
                    t.status = Status::Stopped;
                }
            }
        }
        self.pending.retain(|p| p.session != id);
        if self.sessions[i].active().is_some() {
            if let Some(w) = self.workers.get(&id) {
                w.send(Control::Stop);
            }
        } else {
            self.close_worker(id);
        }
        self.stop_children(id);
        self.save(i);
    }
    pub fn hibernate(&mut self, id: u64) {
        if self
            .index(id)
            .is_some_and(|i| self.sessions[i].active().is_none())
        {
            self.close_worker(id)
        }
    }
    fn close_worker(&mut self, id: u64) {
        self.pids.remove(&id);
        if let Some(worker) = self.workers.remove(&id) {
            // A process may need time to exit. Join after shutdown, off the event path.
            worker.send(Control::Close);
            let fork_source = self
                .index(id)
                .and_then(|i| self.sessions[i].fork.as_ref())
                .map(|fork| fork.source);
            self.closing_workers.push(ClosingWorker {
                id,
                fork_source,
                worker,
            });
        }
    }
    fn stop_children(&mut self, id: u64) {
        let children: Vec<_> = self
            .delegations
            .iter()
            .filter(|(_, v)| v.0 == id)
            .map(|(k, _)| *k)
            .collect();
        for child in children {
            self.delegations.remove(&child);
            self.stop(child, true);
        }
    }
    fn finish(&mut self, i: usize, turn: usize, status: Status, error: String) {
        let s = &mut self.sessions[i];
        let id = s.id;
        let error = if s.role.private {
            crate::private::clean(&error, 500)
        } else {
            error
        };
        let status = if let Some(reason) = crate::quota::refusal(&s.turns[turn], &status, &error) {
            s.turns[turn].limit = Some(reason);
            Status::Blocked
        } else {
            status
        };
        if matches!(s.turns[turn].limit, Some(Limit::Access(_))) {
            self.meters.remove(s.role.engine.label());
            self.meters_changed = true;
        }
        self.timers.remove(&id);
        self.work.remove(&id);
        self.checkpoint.remove(&id);
        if self.wake.is_some() && status != Status::Stopped {
            self.alerts.push((id, status.clone()));
        }
        if self.steering.remove(&id).is_some() {
            self.errors.push(
                t!(
                    "The turn ended before the adjustment was confirmed. Check your draft.",
                    "Lượt kết thúc trước khi xác nhận điều chỉnh. Kiểm tra bản nháp."
                )
                .into(),
            );
        }
        self.agents.finish(id, turn, &status, &error);
        self.live.remove(&id);
        self.pending.retain(|p| p.session != id);
        let t = &mut s.turns[turn];
        if !error.is_empty() {
            t.log(String::new(), "error", error, t.elapsed)
        }
        self.stats_revision += 1;
        if t.cost.is_none() {
            t.cost = self.settings.spending.estimate(s.role.engine.label(), t);
        }
        let ok = status == Status::Done;
        t.status = status;
        s.updated = chrono::Utc::now().timestamp_millis();
        if let Some((parent, req)) = self.delegations.remove(&id) {
            let summary = tf!(
                "{} · {} · session #{id}\n{}",
                "{} · {} · phiên #{id}\n{}",
                s.role.name,
                t.status_label(),
                if s.role.private {
                    crate::private::clean(t.answer(), 1400)
                } else {
                    context::truncate(t.answer(), 4000)
                }
            );
            self.respond(parent, &req, ok, &summary);
        }
        self.stop_children(id);
        self.save(i);
        if self.sessions[i].queued() > 0
            && self.sessions[i].blocked().is_none()
            && !self.sessions[i].paused
        {
            self.pump(i);
            return;
        }
        let session = &self.sessions[i];
        let kept = &session.turns[turn].transport;
        if !ok || session.parent.is_some() || !(kept == "app-server" || kept.starts_with("acp/")) {
            self.close_worker(id);
            return;
        }
        // Keep one warm top-level Codex or ACP connection alongside all active sessions.
        let idle: Vec<_> = self
            .workers
            .keys()
            .copied()
            .filter(|other| *other != id && !self.timers.contains_key(other))
            .collect();
        for other in idle {
            self.close_worker(other);
        }
    }
    fn respond(&mut self, id: u64, r: &Request, ok: bool, answer: &str) {
        if let Some(w) = self.workers.get(&id) {
            w.send(Control::Reply(r.id.clone(), r.response(ok, answer)));
        }
        if let Some(i) = self.index(id)
            && let Some(n) = self.sessions[i].active()
        {
            let t = &mut self.sessions[i].turns[n];
            t.status = if self.pending.iter().any(|p| p.session == id) {
                Status::Waiting
            } else {
                Status::Running
            };
            let decision = if ok {
                t!("Approved", "Đã chấp thuận")
            } else if r.is_delegation() && answer == DIRECT_REQUEST {
                t!(
                    "Asked the main session to handle it",
                    "Đã yêu cầu phiên chính tự xử lý"
                )
            } else {
                t!("Rejected", "Đã từ chối")
            };
            if let Some(log) = self.agents.delegated(id, n) {
                log.status = t.status.clone();
                log.step("", "info", decision, Instant::now());
            }
            if let Some(start) = self.timers.get(&id) {
                t.elapsed = start.elapsed().as_millis() as u64;
            }
            t.log(String::new(), "info", decision.into(), t.elapsed);
        }
    }
    pub fn handle_directly(&mut self, n: usize) -> Result<()> {
        let pending = self
            .pending
            .get(n)
            .context(t!("The request has expired", "Yêu cầu đã hết hạn"))?;
        ensure!(
            pending.request.is_delegation(),
            t!(
                "This is not a delegation request",
                "Đây không phải yêu cầu giao việc"
            )
        );
        ensure!(
            !pending.isolate,
            t!(
                "Clear the separate worktree so the main session can handle it",
                "Bỏ chọn worktree riêng để phiên chính tự xử lý"
            )
        );
        let pending = self.pending.remove(n);
        self.respond(pending.session, &pending.request, false, DIRECT_REQUEST);
        Ok(())
    }
    pub fn decide(&mut self, n: usize, allow: bool) -> Result<()> {
        ensure!(
            n < self.pending.len(),
            t!("The request has expired", "Yêu cầu đã hết hạn")
        );
        let p = self.pending.remove(n);
        if !allow || p.request.method != "item/tool/call" {
            self.respond(
                p.session,
                &p.request,
                allow,
                if allow {
                    &p.answer
                } else {
                    t!("The user declined", "Người dùng từ chối")
                },
            );
            return Ok(());
        }
        let result = self.dispatch(&p);
        if let Err(e) = &result {
            self.respond(p.session, &p.request, false, &e.to_string())
        }
        result
    }
    fn dispatch(&mut self, p: &Pending) -> Result<()> {
        let req = &p.request;
        let args = &req.params["arguments"];
        let i = self.index(p.session).context(t!(
            "The delegating session was not found",
            "Không tìm thấy phiên giao việc"
        ))?;
        let slot = self.sessions[i]
            .active()
            .context(t!("The session has stopped", "Phiên đã dừng"))?;
        ensure!(
            self.sessions[i].parent.is_none(),
            t!(
                "Delegated work cannot be delegated again",
                "Không giao việc lồng nhau"
            )
        );
        match req.params["tool"].as_str() {
            Some("nyx_delegate") => {
                let mut role = self
                    .settings
                    .roles
                    .iter()
                    .find(|r| {
                        args["role"] == r.name
                            && !matches!(r.name.as_str(), DIRECT | "lead" | "deputy-lead")
                    })
                    .context(t!("The role is not valid", "Vai trò không hợp lệ"))?
                    .clone();
                ensure!(
                    !self.sessions[i].role.read_only || role.read_only,
                    t!("The session is read-only", "Phiên chỉ đọc")
                );
                if let Some(model) = args["model"].as_str().filter(|m| !m.is_empty()) {
                    ensure!(
                        role.auto_model,
                        t!("The model is fixed", "Model đã cố định")
                    );
                    role.model = match role.engine {
                        Provider::Api(_) => None,
                        Provider::Claude => self.settings.claude_aliases.get(model).cloned(),
                        Provider::Plugin(_) => self
                            .settings
                            .connector(role.engine)
                            .and_then(|c| c.models.iter().find(|m| *m == model))
                            .cloned(),
                        Provider::Codex => self
                            .settings
                            .model_list
                            .iter()
                            .find(|m| *m == model)
                            .cloned(),
                    }
                    .context(t!(
                        "That model is outside the agent's configuration",
                        "Model nằm ngoài cấu hình agent"
                    ))?;
                }
                if role.private {
                    ensure!(
                        matches!(self.sessions[i].role.name.as_str(), "lead" | "deputy-lead"),
                        t!(
                            "Only coordinators can assign private agents",
                            "Chỉ điều phối viên được giao agent riêng"
                        )
                    );
                }
                let text = args["task"]
                    .as_str()
                    .context(t!("The task is missing", "Thiếu nhiệm vụ"))?;
                let dir = self.sessions[i].cwd.clone();
                let child = self.create_workspace(Some(&dir), role, Some(p.session), p.isolate)?;
                let workflow = self.sessions[i].turns[slot].workflow.clone();
                self.enqueue_checked(child, text.to_string(), vec![], String::new(), workflow)?;
                self.delegations.insert(child, (p.session, req.clone()));
                self.sessions[i].turns[slot].status = Status::Running;
            }
            Some("nyx_propose") => {
                let role = Role {
                    name: args["name"].as_str().context(t!("Name", "Tên"))?.into(),
                    instructions: args["instructions"]
                        .as_str()
                        .context(t!("Description", "Mô tả"))?
                        .into(),
                    room: 7,
                    seat: 0,
                    read_only: true,
                    ..self.settings.roles[0].clone()
                };
                self.add_role(role)?;
                self.respond(
                    p.session,
                    req,
                    true,
                    t!(
                        "Added a read-only role for new sessions",
                        "Đã thêm vai trò chỉ đọc cho phiên mới"
                    ),
                );
            }
            _ => bail!(t!(
                "This tool is not supported",
                "Công cụ không được hỗ trợ"
            )),
        }
        Ok(())
    }
    pub fn tick(&mut self) {
        self.closing_workers.retain(|w| !w.worker.finished());
        for batch in 0..512 {
            let Ok(Update {
                session,
                turn,
                ms,
                event,
            }) = self.rx.try_recv()
            else {
                break;
            };
            if batch == 511
                && let Some(ctx) = &self.wake
            {
                ctx.request_repaint();
            }
            let Some(i) = self.index(session) else {
                continue;
            };
            let s = &mut self.sessions[i];
            if matches!(event, Event::Idle) && s.active().is_none() {
                self.pids.remove(&session);
                continue;
            }
            if s.active() != Some(turn) {
                continue;
            }
            let t = &mut s.turns[turn];
            t.elapsed = ms;
            let now = self.timers[&session] + std::time::Duration::from_millis(ms);
            match event {
                Event::Work(work) => {
                    self.work.insert(session, work);
                }
                Event::Agent(remote, event) => {
                    self.agents.update(session, turn, &remote, event, now);
                }
                Event::Worktree(dir, tree) => {
                    s.cwd = dir;
                    s.worktree = Some(tree);
                    self.save(i);
                }
                Event::Diff(diff) => t.diff = diff,
                Event::Models(mut models) => {
                    // A role stores the model, so keep only names that a role accepts.
                    let mut role = s.role.clone();
                    models.retain(|m| {
                        role.model.clone_from(m);
                        role.valid()
                    });
                    models.truncate(300);
                    let engine = s.role.engine;
                    if let Some(c) = self
                        .settings
                        .connectors
                        .iter_mut()
                        .find(|c| Provider::Plugin(c.id) == engine)
                        && c.models != models
                    {
                        c.models = models;
                        self.save_config();
                    }
                }
                Event::Bound(id) => t.turn_id = Some(id),
                Event::Steered(result) => {
                    if let Some(text) = self.steering.remove(&session) {
                        match result {
                            Ok(()) => {
                                t.log(String::new(), "steer", context::redact(&text), ms);
                                self.accepted.push((session, text));
                                self.save(i);
                            }
                            Err(error) => self.errors.push(tf!(
                                "The adjustment was not confirmed · {error}",
                                "Điều chỉnh chưa được xác nhận · {error}"
                            )),
                        }
                    }
                }
                Event::Revision(hash) => t.revision = Some(hash),
                Event::Ready {
                    thread,
                    model,
                    mode,
                } => {
                    if !s.role.private {
                        s.thread = Some(thread);
                    }
                    t.ready = Some(ms);
                    t.transport = mode;
                    if !model.is_empty() {
                        t.model = model;
                    }
                    self.save(i);
                }
                Event::Live(id, text) => {
                    t.first.get_or_insert(ms);
                    self.live.insert(session, (id, text));
                }
                Event::Item(id, kind, text) => {
                    let text = if s.role.private {
                        crate::private::clean(&text, 3000)
                    } else {
                        text
                    };
                    if matches!(kind.as_str(), "assistant" | "commentary") {
                        t.first.get_or_insert(ms);
                    }
                    if self.live.get(&session).is_some_and(|(item, _)| {
                        *item == id || (item == "stream" && kind == "assistant")
                    }) {
                        self.live.remove(&session);
                    }
                    // Claude's transcript only contains tool names. Its log stream has the
                    // running command and result, both keyed by the same tool ID.
                    if s.parent.is_some()
                        && !(s.role.engine == Provider::Claude && kind == "tool")
                        && let Some(log) = self.agents.delegated(session, turn)
                    {
                        log.step(&id, &kind, &text, now);
                    }
                    t.log(id, &kind, text, ms);
                    let stamp = self.checkpoint.entry(session).or_default();
                    if ms.saturating_sub(*stamp) >= 5000 {
                        *stamp = ms;
                        self.save(i);
                    }
                }
                Event::Check(cmd, ok) => {
                    if !t.required_test.is_empty() {
                        let expected = &t.required_test;
                        if cmd == *expected
                            || protocol::script(&cmd).is_some_and(|s| s == *expected)
                        {
                            t.checks.insert(expected.clone(), ok);
                        }
                    }
                }
                Event::Idle => {}
                Event::Process(pid) => {
                    self.pids.insert(session, pid);
                }
                Event::Limit(limit, reset) => {
                    t.limit = Some(limit);
                    t.reset_at = reset.or(t.reset_at);
                }
                Event::Meter(data) => {
                    self.meters
                        .entry(s.role.engine.label().into())
                        .or_default()
                        .merge(data);
                    self.meters_changed = true;
                }
                Event::ContextPercent(p) => t.context_percent = Some(p.clamp(0., 100.)),
                Event::Cost(mut cost, cumulative) => {
                    if cumulative {
                        let previous = s.turns[..turn].iter().rev().find_map(|t| t.cumulative_usd);
                        s.turns[turn].cumulative_usd = Some(cost.usd);
                        if let Some(prior) = previous.filter(|v| *v <= cost.usd) {
                            cost.usd -= prior;
                        } else if previous.is_none()
                            && (turn > 0 || s.fork.is_some() || s.snapshot.is_some())
                        {
                            continue;
                        }
                    }
                    s.turns[turn].cost = Some(cost);
                }
                Event::Usage(u) => t.usage = Some(u),
                Event::Request(request) => {
                    t.status = Status::Waiting;
                    if self.wake.is_some() {
                        self.alerts.push((session, Status::Waiting));
                    }
                    if let Some(log) = self.agents.delegated(session, turn) {
                        log.status = Status::Waiting;
                        log.step(
                            "",
                            "waiting",
                            t!(
                                "Waiting for you to approve a request",
                                "Chờ bạn duyệt yêu cầu"
                            ),
                            now,
                        );
                    }
                    self.pending.push(Pending {
                        isolate: false,
                        session,
                        request,
                        answer: String::new(),
                        since: Instant::now(),
                    });
                    self.save(i);
                }
                Event::End(state, total, usage, error) => {
                    t.delivery_ms = Some(now.elapsed().as_millis() as u64);
                    s.total = total;
                    t.usage = usage;
                    self.finish(i, turn, state, error);
                }
            }
        }
        while self
            .pending
            .first()
            .is_some_and(|p| p.since.elapsed().as_secs() >= 600)
        {
            let _ = self.decide(0, false);
        }
        let closed: Vec<_> = self
            .workers
            .iter()
            .filter(|(_, w)| w.finished())
            .map(|(id, _)| *id)
            .collect();
        for id in closed {
            self.workers.remove(&id);
            if let Some(i) = self.index(id)
                && let Some(t) = self.sessions[i].active()
            {
                self.finish(
                    i,
                    t,
                    Status::Failed,
                    t!("The worker stopped unexpectedly", "Worker dừng đột ngột").into(),
                );
            }
        }
    }
    pub fn configure(&mut self, i: usize, role: Role) -> Result<()> {
        let s = &mut self.sessions[i];
        ensure!(
            !s.role.private
                && !role.private
                && role.valid()
                && role.name == s.role.name
                && role.engine == s.role.engine
                && s.active().is_none(),
            t!(
                "Wait for the current turn to finish",
                "Chờ lượt hiện tại kết thúc"
            )
        );
        let id = s.id;
        s.role = role;
        self.close_worker(id);
        self.store.save(&self.sessions[i])
    }
    pub fn export(&self) -> Result<PathBuf> {
        let file = self.store.dir.join("metrics.json");
        crate::store::atomic(
            &file,
            &serde_json::to_vec_pretty(&crate::metrics::rows(&self.sessions))?,
        )?;
        Ok(file)
    }
    pub fn refresh_models(&self) -> Receiver<Result<Vec<String>>> {
        let (tx, rx) = mpsc::channel();
        let exe = self.exe.clone();
        let cwd = self.store.dir.join("scratch");
        std::thread::spawn(move || {
            let _ = tx.send(protocol::models(&exe, &cwd));
        });
        rx
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        for w in self.workers.values() {
            w.send(Control::Close);
        }
        self.save_config();
        // Reap CLI writers before the store releases its instance lock.
        self.workers.clear();
        self.closing_workers.clear();
    }
}
