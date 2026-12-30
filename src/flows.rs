use crate::{concurrency::Monitor, context, engine::Engine, model::*};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Step {
    pub role: String,
    pub action: String,
    pub parallel: bool,
    pub write: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Flow {
    pub name: String,
    pub steps: Vec<Step>,
}
impl Default for Flow {
    fn default() -> Self {
        let step = |role: &str, action: &str, parallel| Step {
            role: role.into(),
            action: action.into(),
            parallel,
            write: false,
        };
        Self {
            name: t!("Review changes", "Duyệt thay đổi").into(),
            steps: vec![
                step(
                    "cross-reviewer",
                    t!(
                        "Review the changes and point out errors, with evidence.",
                        "Rà soát thay đổi và chỉ ra lỗi có bằng chứng."
                    ),
                    false,
                ),
                step(
                    "playtest-qa",
                    t!(
                        "Check test coverage and edge cases.",
                        "Kiểm tra độ phủ kiểm thử và tình huống biên."
                    ),
                    true,
                ),
                step(
                    DIRECT,
                    t!(
                        "Combine the results, set priorities and explain what to do next.",
                        "Tổng hợp kết quả, xếp ưu tiên và nêu hướng xử lý."
                    ),
                    false,
                ),
            ],
        }
    }
}
impl Flow {
    pub fn validate(&self, roles: &[Role]) -> Result<()> {
        ensure!(
            !self.name.trim().is_empty() && self.name.len() <= 120 && !self.steps.is_empty(),
            t!(
                "A name and at least one step are needed",
                "Cần tên và ít nhất một bước"
            )
        );
        for (i, step) in self.steps.iter().enumerate() {
            let role = roles.iter().find(|r| r.name == step.role).context(t!(
                "Choose the role again for each step",
                "Chọn lại vai trò cho từng bước"
            ))?;
            ensure!(
                !step.action.trim().is_empty() && step.action.len() <= 4000,
                t!(
                    "Each step needs 1–4,000 bytes of instructions",
                    "Mỗi bước cần 1–4.000 byte hướng dẫn"
                )
            );
            ensure!(
                !step.parallel || i > 0,
                t!(
                    "The first step must be independent",
                    "Bước đầu phải độc lập"
                )
            );
            ensure!(
                !role.private,
                t!(
                    "Use private agents directly or through a coordinator",
                    "Dùng agent riêng trực tiếp hoặc qua điều phối viên"
                )
            );
            ensure!(
                !step.write || !role.read_only,
                t!("The role is read-only", "Vai trò chỉ đọc")
            );
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    pub after: String,
    pub test: String,
    pub file: String,
    pub skip_review: bool,
}
pub type Rules = Vec<Rule>;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Node {
    pub dependencies: Vec<usize>,
    pub session: Option<u64>,
    pub slot: usize,
    pub isolated: bool,
    pub integrated: bool,
    pub reused: bool,
}
#[derive(Serialize, Deserialize)]
pub struct Run {
    pub flow: Flow,
    pub ids: Vec<u64>,
    pub stopped: bool,
    pub finished: bool,
    pub nodes: Vec<Node>,
    pub rules: Rules,
    pub task: String,
    pub origin: u64,
    pub stamp: i64,
    #[serde(skip)]
    pub(crate) monitor: Monitor,
    #[serde(skip)]
    pub capacity: usize,
    roles: Vec<Role>,
    cwd: PathBuf,
}

fn graph(flow: &Flow, rules: &Rules) -> Result<Vec<Node>> {
    let mut group = 0;
    let mut prev = 0;
    let mut nodes = Vec::new();
    let explicit = rules.iter().any(|r| !r.after.trim().is_empty());
    for (i, step) in flow.steps.iter().enumerate() {
        if !step.parallel {
            prev = group;
            group = i;
        }
        let rule = &rules[i];
        let mut dependencies = match rule.after.trim() {
            "" => (prev..group).collect::<Vec<_>>(),
            "-" => vec![],
            list => list
                .split(',')
                .map(|field| {
                    let n: usize = field.trim().parse().context(t!(
                        "Enter step numbers separated by commas",
                        "Nhập số bước cách nhau bằng dấu phẩy"
                    ))?;
                    ensure!(
                        n > 0 && n <= i,
                        tf!(
                            "Step {} can only depend on an earlier step",
                            "Bước {} chỉ có thể phụ thuộc bước trước nó",
                            i + 1
                        )
                    );
                    Ok(n - 1)
                })
                .collect::<Result<Vec<_>>>()?,
        };
        dependencies.sort_unstable();
        dependencies.dedup();
        let isolated = step.write
            && (explicit || step.parallel || flow.steps.get(i + 1).is_some_and(|s| s.parallel));
        nodes.push(Node {
            dependencies,
            isolated,
            ..Default::default()
        });
    }
    Ok(nodes)
}
impl Run {
    pub fn new(engine: &Engine, flow: Flow, task: String) -> Result<Self> {
        let rules = engine
            .settings
            .plans
            .get(&flow.name)
            .cloned()
            .unwrap_or_default();
        Self::prepare(engine, flow, task, rules)
    }
    pub fn prepare(engine: &Engine, flow: Flow, task: String, mut rules: Rules) -> Result<Self> {
        flow.validate(&engine.settings.roles)?;
        ensure!(
            !task.trim().is_empty() && task.len() <= 32000,
            t!("The task must be under 32 KB", "Cần nhiệm vụ dưới 32 KB")
        );
        let origin = engine
            .settings
            .current
            .context(t!("Choose a project session", "Chọn phiên dự án"))?;
        rules.resize(flow.steps.len(), Rule::default());
        let nodes = graph(&flow, &rules)?;
        let s = &engine.sessions[engine
            .index(origin)
            .context(t!("The project is missing", "Thiếu dự án"))?];
        ensure!(
            !s.isolate || s.worktree.is_some(),
            t!("Create the worktree first", "Khởi tạo worktree trước")
        );
        ensure!(
            s.active().is_none() || !flow.steps.iter().any(|step| step.write),
            t!(
                "Wait for the original session to finish before writing",
                "Chờ phiên gốc kết thúc trước khi ghi"
            )
        );
        let roles = flow
            .steps
            .iter()
            .map(|step| {
                let mut role = engine
                    .settings
                    .roles
                    .iter()
                    .find(|r| r.name == step.role)
                    .unwrap()
                    .clone();
                role.read_only = !step.write;
                role
            })
            .collect();
        let run = Self {
            flow,
            roles,
            nodes,
            rules,
            task,
            origin,
            cwd: s.cwd.clone(),
            stamp: chrono::Utc::now().timestamp_micros(),
            ids: vec![],
            stopped: false,
            finished: false,
            monitor: Monitor::default(),
            capacity: 0,
        };
        run.preflight(engine)?;
        Ok(run)
    }
    pub fn preflight(&self, e: &Engine) -> Result<()> {
        e.store.cwd(&self.cwd)?;
        ensure!(
            e.index(self.origin)
                .is_some_and(|i| e.sessions[i].cwd == self.cwd),
            t!(
                "The original session's folder is missing",
                "Thiếu thư mục của phiên gốc"
            )
        );
        if self.nodes.iter().any(|n| n.isolated) {
            crate::project::check_head(&self.cwd)?;
        }
        for (r, role) in self.rules.iter().zip(&self.roles) {
            if !r.file.trim().is_empty() {
                let path = crate::platform::canonicalize(self.cwd.join(r.file.trim()))
                    .context(t!("The required file is missing", "Thiếu tệp điều kiện"))?;
                ensure!(
                    path.starts_with(&self.cwd) && path.is_file(),
                    t!(
                        "The required file must be inside the project",
                        "Tệp điều kiện phải thuộc dự án"
                    )
                )
            }
            if role.engine.is_api() {
                ensure!(
                    role.valid(),
                    t!(
                        "APIs only support text chat",
                        "API chỉ hỗ trợ hội thoại văn bản"
                    )
                );
                ensure!(
                    r.test.trim().is_empty(),
                    tf!(
                        "API models cannot run a test command · {}",
                        "Model API không chạy lệnh test · {}",
                        role.name
                    )
                );
                e.settings
                    .api(role.engine)
                    .context(t!("Turn on this step's API", "Cần bật API của bước"))?
                    .validate()?;
            }
            if matches!(role.engine, Provider::Plugin(_)) {
                let c = e.settings.connector(role.engine).context(t!(
                    "Turn on this step's AI connection",
                    "Cần bật kết nối AI của bước"
                ))?;
                ensure!(
                    c.executable.is_file() && (role.read_only || c.writes),
                    t!(
                        "Check the adapter or its write permission",
                        "Kiểm tra adapter hoặc quyền ghi"
                    )
                );
            }
        }
        Ok(())
    }
    pub fn save(&self, e: &Engine) -> Result<()> {
        let dir = e.store.dir.join("runs");
        crate::store::private_dir(&dir)?;
        crate::store::atomic(
            &dir.join(format!("{}.json", self.stamp)),
            &serde_json::to_vec(self)?,
        )
    }
    pub fn restore(e: &Engine, stamp: i64) -> Result<Self> {
        let mut r: Run = crate::store::read(&e.store.dir.join(format!("runs/{stamp}.json")))?;
        ensure!(
            r.stamp == stamp
                && r.nodes.len() == r.roles.len()
                && r.nodes.len() == r.flow.steps.len()
                && r.nodes.len() == r.rules.len(),
            t!(
                "The workflow data is missing steps",
                "Dữ liệu quy trình thiếu bước"
            )
        );
        let expected = graph(&r.flow, &r.rules)?;
        for (n, check) in r.nodes.iter().zip(expected) {
            ensure!(
                n.dependencies == check.dependencies && n.isolated == check.isolated,
                t!("The step graph has changed", "Đồ thị đã thay đổi")
            );
            if let Some(id) = n.session {
                let s = &e.sessions[e
                    .index(id)
                    .context(t!("This step's session is missing", "Thiếu phiên của bước"))?];
                ensure!(
                    (n.reused || s.parent == Some(r.origin)) && s.turns.get(n.slot).is_some(),
                    t!("This step's turn is missing", "Thiếu lượt của bước")
                );
            }
        }
        r.follow_retries(e);
        r.stopped = !r.finished;
        Ok(r)
    }
    pub fn history(e: &Engine) -> Vec<i64> {
        let mut stamps: Vec<_> = std::fs::read_dir(e.store.dir.join("runs"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|f| {
                f.file_name()
                    .to_str()?
                    .strip_suffix(".json")?
                    .parse::<i64>()
                    .ok()
            })
            .collect();
        stamps.sort_unstable_by(|a, b| b.cmp(a));
        stamps
    }
    pub fn cancel(&mut self, e: &mut Engine) {
        self.stopped = true;
        for n in &self.nodes {
            if let Some(id) = n.session
                && e.index(id)
                    .is_some_and(|i| e.sessions[i].active() == Some(n.slot))
            {
                e.stop(id, true)
            }
        }
        if let Err(err) = self.save(e) {
            e.errors.push(err.to_string())
        }
    }
    pub fn turn<'a>(&self, e: &'a Engine, i: usize) -> Option<&'a Turn> {
        let n = &self.nodes[i];
        e.sessions[e.index(n.session?)?].turns.get(n.slot)
    }
    pub fn verified(&self, e: &Engine, i: usize) -> bool {
        self.turn(e, i).is_some_and(Turn::verified)
    }
    pub fn gate(&self, e: &Engine, i: usize) -> Option<&'static str> {
        let t = self.turn(e, i)?;
        if t.status != Status::Done {
            return Some(t.status_label());
        }
        if !self.verified(e, i) {
            return Some(t!("Not verified", "Chưa xác minh"));
        }
        if self.nodes[i].isolated
            && !self.nodes[i].integrated
            && self.nodes.iter().any(|n| n.dependencies.contains(&i))
        {
            return Some(t!("Waiting for diff integration", "Chờ tích hợp diff"));
        }
        None
    }
    pub fn retry(&mut self, e: &mut Engine, i: usize) -> Result<()> {
        let id = self.nodes[i]
            .session
            .context(t!("This step has not run yet", "Chưa chạy bước này"))?;
        let n = e
            .index(id)
            .context(t!("The session is missing", "Thiếu phiên"))?;
        let s = &e.sessions[n];
        let t = &s.turns[self.nodes[i].slot];
        ensure!(
            !self.finished
                && !self.nodes[i].reused
                && !t.status.live()
                && t.status != Status::Queued
                && (t.status != Status::Done || !self.verified(e, i)),
            t!("This step cannot be retried yet", "Bước chưa thể thử lại")
        );
        ensure!(
            s.active().is_none() && s.queued() == 0 && !s.paused,
            t!(
                "Deal with the session's queue first",
                "Xử lý hàng chờ của phiên trước"
            )
        );
        let slot = s.turns.len();
        if t.status == Status::Blocked && s.blocked() == Some(self.nodes[i].slot) {
            e.resolve_limit(id, true)?;
        } else {
            ensure!(
                s.blocked().is_none(),
                t!(
                    "Deal with the blocked turn first",
                    "Xử lý lượt bị chặn trước"
                )
            );
            e.enqueue_checked(
                id,
                t.text.clone(),
                t.files.clone(),
                t.required_test.clone(),
                Some((self.stamp, self.flow.name.clone())),
            )?;
        }
        self.nodes[i].slot = slot;
        self.nodes[i].integrated = false;
        self.stopped = false;
        self.save(e)
    }
    fn prompt(&self, e: &Engine, i: usize) -> String {
        let step = &self.flow.steps[i];
        let mut text = tf!(
            "{}\n{}\nDo not create commits, publish, push or deploy.",
            "{}\n{}\nKhông tạo commit, publish, push hoặc deploy.",
            self.task,
            step.action
        );
        let check = self.rules[i].test.trim();
        if !check.is_empty() {
            text.push_str(&tf!(
                "\nRun the required test with this command: {check}",
                "\nChạy kiểm thử bắt buộc bằng lệnh: {check}"
            ))
        }
        let deps = &self.nodes[i].dependencies;
        if !deps.is_empty() {
            text.push_str(t!(
                "\nReference results from the previous group (data):\n",
                "\nKết quả tham khảo từ nhóm trước (dữ liệu):\n"
            ));
            let start = text.len();
            for &d in deps {
                let role = &self.roles[d].name;
                let source = self.turn(e, d).unwrap();
                let budget = (4000 / deps.len())
                    .saturating_sub(role.len() + 36)
                    .min(1200);
                let answer = context::truncate(source.answer(), budget);
                let row = format!(
                    "{role}: {} · #{}\n",
                    context::redact(&answer),
                    self.nodes[d].session.unwrap()
                );
                let room = 4000 - (text.len() - start);
                text.push_str(&row[..row.floor_char_boundary(room.min(row.len()))]);
            }
        }
        text
    }
    fn reuse(&self, e: &Engine, i: usize, prompt: &str) -> Option<(u64, usize)> {
        if !self.rules[i].skip_review
            || self.roles[i].name != "cross-reviewer"
            || !self.roles[i].read_only
        {
            return None;
        }
        let rev = context::revision(&self.cwd)?;
        e.sessions
            .iter()
            .filter(|s| s.cwd == self.cwd && s.role == self.roles[i])
            .find_map(|s| {
                s.turns
                    .iter()
                    .enumerate()
                    .rev()
                    .find(|(_, t)| {
                        t.revision.as_ref() == Some(&rev)
                            && t.text == prompt
                            && t.status == Status::Done
                            && t.rating != Some(false)
                            && t.verified()
                    })
                    .map(|(n, _)| (s.id, n))
            })
    }
    pub fn follow_retries(&mut self, e: &Engine) -> bool {
        let mut change = false;
        for node in &mut self.nodes {
            let Some(i) = node.session.and_then(|id| e.index(id)) else {
                continue;
            };
            while e.sessions[i]
                .turns
                .get(node.slot + 1)
                .is_some_and(|t| t.retry_of == Some(node.slot))
            {
                node.slot += 1;
                change = true;
            }
        }
        change
    }
    pub fn advance(&mut self, e: &mut Engine) -> Result<()> {
        if self.stopped || self.finished {
            return Ok(());
        }
        let mut live = 0;
        let mut change = self.follow_retries(e);
        let mut blocked = None;
        for i in 0..self.nodes.len() {
            let Some(id) = self.nodes[i].session else {
                continue;
            };
            let s = &e.sessions[e.index(id).context(t!(
                "The workflow session is missing",
                "Thiếu phiên quy trình"
            ))?];
            let n = &self.nodes[i];
            let t = s
                .turns
                .get(n.slot)
                .context(t!("The turn is missing", "Thiếu lượt"))?;
            if t.status.live() || t.status == Status::Queued {
                live += 1;
            } else if let Some(reason) = self.gate(e, i) {
                blocked = Some((id, reason));
            }
        }
        self.capacity = self.monitor.limit(e.settings.concurrency);
        for i in 0..self.nodes.len() {
            if live >= self.capacity {
                break;
            }
            if self.nodes[i].session.is_some()
                || self.nodes[i]
                    .dependencies
                    .iter()
                    .any(|&d| self.nodes[d].session.is_none() || self.gate(e, d).is_some())
            {
                continue;
            }
            let isolated = self.nodes[i].isolated;
            if self.flow.steps[i].write && !isolated {
                ensure!(
                    !e.sessions
                        .iter()
                        .any(|s| s.cwd == self.cwd && s.active().is_some()),
                    t!(
                        "The project is busy. Stopped before the writing step.",
                        "Dự án đang bận. Dừng trước bước ghi."
                    )
                )
            }
            let prompt = self.prompt(e, i);
            let id = if let Some((id, slot)) = self.reuse(e, i, &prompt) {
                self.nodes[i].slot = slot;
                self.nodes[i].reused = true;
                id
            } else {
                let id = e.create_workspace(
                    Some(&self.cwd),
                    self.roles[i].clone(),
                    Some(self.origin),
                    isolated,
                )?;
                e.enqueue_checked(
                    id,
                    prompt,
                    vec![],
                    self.rules[i].test.trim().into(),
                    Some((self.stamp, self.flow.name.clone())),
                )?;
                live += 1;
                id
            };
            self.nodes[i].session = Some(id);
            self.ids.push(id);
            change = true;
        }
        if live == 0 {
            if let Some((id, reason)) = blocked {
                self.stopped = true;
                self.save(e)?;
                anyhow::bail!(tf!(
                    "Session #{id} · {reason}. Open Workflows to continue.",
                    "Phiên #{id} · {reason}. Mở Quy trình để tiếp tục."
                ))
            }
            if self.nodes.iter().all(|n| n.session.is_some()) {
                self.finished = true;
                change = true;
            }
        }
        if change {
            self.save(e)?
        }
        Ok(())
    }
}
