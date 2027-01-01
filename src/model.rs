use crate::metrics::Usage;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    #[default]
    Codex,
    Claude,
    Api(ConnectorId),
    Plugin(ConnectorId),
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(try_from = "String", into = "String")]
pub struct ConnectorId([u8; 32]);
impl TryFrom<String> for ConnectorId {
    type Error = &'static str;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.is_empty()
            || value.len() > 32
            || !value
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"_-".contains(&c))
            || matches!(value.as_str(), "codex" | "claude" | "lead" | "deputy-lead")
        {
            return Err(t!(
                "The ID needs 1–32 characters from a–z, 0–9, _ or - and must not be a system name",
                "ID cần 1–32 ký tự a–z, 0–9, _ hoặc - và khác tên hệ thống"
            ));
        }
        let mut bytes = [0; 32];
        bytes[..value.len()].copy_from_slice(value.as_bytes());
        Ok(Self(bytes))
    }
}
impl From<ConnectorId> for String {
    fn from(id: ConnectorId) -> Self {
        id.as_str().into()
    }
}
impl ConnectorId {
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0)
            .unwrap()
            .trim_end_matches(char::from(0))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Connector {
    pub id: ConnectorId,
    pub executable: PathBuf,
    pub models: Vec<String>,
    pub enabled: bool,
    pub writes: bool,
    /// Start arguments of an Agent Client Protocol CLI. `None` is a NYX JSONL adapter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp: Option<Vec<String>>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ApiProvider {
    pub id: ConnectorId,
    pub base_url: String,
    pub key_env: String,
    pub models: Vec<String>,
    pub enabled: bool,
}

pub fn api_model_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 200
        && !id.starts_with('-')
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_./:@+".contains(&c))
}

impl Provider {
    pub const BUILTINS: [Self; 2] = [Self::Codex, Self::Claude];

    pub fn is_api(self) -> bool {
        matches!(self, Self::Api(_))
    }

    pub fn label(&self) -> &str {
        match self {
            Self::Codex => "Codex",
            Self::Claude => "Claude",
            Self::Api(id) => id.as_str(),
            Self::Plugin(id) => id.as_str(),
        }
    }
}
pub const DIRECT: &str = "codex";
/// Default text saved in a profile, as [English, Vietnamese].
pub const ROOMS: [[&str; 2]; 8] = [
    ["Management", "Điều hành"],
    ["DevOps & Security", "DevOps & Bảo mật"],
    ["Releases & Reports", "Phát hành & Báo cáo"],
    ["Game 3D", "Game 3D"],
    ["QA & Review", "QA & Review"],
    ["Research", "Nghiên cứu"],
    ["UI UX Design", "Thiết kế UI UX"],
    ["Backend Development", "Phát triển Backend"],
];
pub const CATEGORIES: [[&str; 2]; 6] = [
    ["Architecture", "Kiến trúc"],
    ["Conventions", "Quy ước"],
    ["Decisions", "Quyết định"],
    ["Environment", "Môi trường"],
    ["Experience", "Kinh nghiệm"],
    ["Preferences", "Tuỳ chọn"],
];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Role {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub private: bool,
    #[serde(default)]
    pub engine: Provider,
    #[serde(default)]
    pub auto_model: bool,
    pub name: String,
    pub room: usize,
    pub instructions: String,
    pub model: String,
    pub effort: String,
    pub read_only: bool,
    pub seat: usize,
}
impl Role {
    pub fn is_direct(&self) -> bool {
        matches!(self.name.as_str(), DIRECT | "claude")
            || self
                .name
                .strip_prefix("ai-")
                .is_some_and(|id| id.eq_ignore_ascii_case(self.engine.label()))
    }

    pub fn display_name(&self) -> &str {
        if self.is_direct() {
            self.engine.label()
        } else {
            &self.name
        }
    }

    pub fn valid(&self) -> bool {
        !self.name.is_empty()
            && self.name.len() <= 64
            && self
                .name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
            && self.room < ROOMS.len()
            && self.instructions.len() <= 32000
            && if self.engine.is_api() {
                self.read_only && self.effort.is_empty() && api_model_id(&self.model)
            } else {
                self.model.len() <= 128
                    && self.model.bytes().all(|c| {
                        c.is_ascii_alphanumeric()
                            || b"-_.".contains(&c)
                            || matches!(self.engine, Provider::Plugin(_)) && b":/".contains(&c)
                    })
            }
            && [
                "", "none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra",
            ]
            .contains(&self.effort.as_str())
    }
}

pub const ROSTER: [(&str, usize, [&str; 2], bool); 15] = [
    (DIRECT, 0, ["", ""], false),
    (
        "lead",
        0,
        [
            "Coordinate the team. Do simple work yourself. Split independent work by specialty and give each task to one agent. Check the results and state clearly what is still unverified.",
            "Điều phối đội. Giải quyết trực tiếp việc đơn giản. Chia việc độc lập theo chuyên môn, giao mỗi đầu việc cho một người. Kiểm tra kết quả và báo cáo rõ phần chưa xác minh.",
        ],
        false,
    ),
    (
        "deputy-lead",
        0,
        [
            "Coordinate testing, gather evidence and spot duplicate work.",
            "Điều phối kiểm thử và tổng hợp bằng chứng, phát hiện việc trùng lặp.",
        ],
        false,
    ),
    (
        "secops-guard",
        1,
        [
            "Review security settings, least privilege and compliance. Read-only.",
            "Rà soát cấu hình phòng vệ, quyền tối thiểu và tuân thủ. Chỉ đọc.",
        ],
        true,
    ),
    (
        "gitops-engineer",
        1,
        [
            "Manage GitOps configuration and manifests for each environment. Check diffs carefully.",
            "Quản lý cấu hình GitOps và manifest theo môi trường. Kiểm tra diff cẩn thận.",
        ],
        false,
    ),
    (
        "pipeline-doctor",
        1,
        [
            "Diagnose CI, build and cache failures. Verify changes with suitable checks.",
            "Chẩn đoán lỗi CI, build và cache. Xác minh thay đổi bằng kiểm tra phù hợp.",
        ],
        false,
    ),
    (
        "release-scribe",
        2,
        [
            "Summarize changes, release status and test evidence.",
            "Tổng hợp thay đổi, trạng thái phát hành và bằng chứng kiểm thử.",
        ],
        false,
    ),
    (
        "world-builder",
        3,
        [
            "Build 3D scenes, architecture and materials with WebGL. Keep the model separate from state.",
            "Xây dựng cảnh 3D, kiến trúc và vật liệu với WebGL. Tách mô hình khỏi trạng thái.",
        ],
        false,
    ),
    (
        "game-mechanic",
        3,
        [
            "Develop gameplay, simulation and precise movement.",
            "Phát triển gameplay, mô phỏng và chuyển động chính xác.",
        ],
        false,
    ),
    (
        "pixel-artist",
        3,
        [
            "Design game graphics, animation, sprites and layouts.",
            "Thiết kế đồ họa, animation, sprite và bố cục trò chơi.",
        ],
        false,
    ),
    (
        "playtest-qa",
        4,
        [
            "Check gameplay and performance. Record how to reproduce problems and the actual results.",
            "Kiểm tra luồng chơi và hiệu năng. Ghi cách tái hiện và kết quả thực tế.",
        ],
        true,
    ),
    (
        "cross-reviewer",
        4,
        [
            "Review changes independently. Read-only. Report issues by severity with file, line, impact and evidence.",
            "Đánh giá độc lập các thay đổi. Chỉ đọc. Báo lỗi theo mức độ với file, dòng, tác động và bằng chứng.",
        ],
        true,
    ),
    (
        "web-researcher",
        5,
        [
            "Research, compare sources and state the limits of the evidence.",
            "Nghiên cứu, đối chiếu nguồn và nêu giới hạn bằng chứng.",
        ],
        true,
    ),
    (
        "ui-designer",
        6,
        [
            "Design and build interfaces, interactions and accessibility.",
            "Thiết kế và triển khai giao diện, tương tác và khả năng tiếp cận.",
        ],
        false,
    ),
    (
        "backend-dev",
        7,
        [
            "Develop the backend, and check APIs and data consistency.",
            "Phát triển backend, kiểm tra API và tính nhất quán dữ liệu.",
        ],
        false,
    ),
];

pub fn roster() -> Vec<Role> {
    let mut seats = [0; 8];
    ROSTER
        .into_iter()
        .map(|(name, room, description, read_only)| {
            let seat = seats[room];
            if name != DIRECT {
                seats[room] += 1;
            }
            Role {
                private: false,
                engine: Provider::Codex,
                auto_model: false,
                name: name.into(),
                room,
                seat,
                instructions: description[usize::from(crate::lang::vi())].into(),
                read_only,
                model: String::new(),
                effort: "xhigh".into(),
            }
        })
        .collect()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub enum Lighting {
    #[default]
    Auto,
    Day,
    Night,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Note {
    pub project: PathBuf,
    pub category: String,
    pub text: String,
    pub source: u64,
    pub updated: i64,
    pub include: bool,
}
impl Settings {
    pub fn providers(&self) -> impl Iterator<Item = Provider> + '_ {
        Provider::BUILTINS
            .into_iter()
            .chain(
                self.apis
                    .iter()
                    .filter(|a| a.enabled)
                    .map(|a| Provider::Api(a.id)),
            )
            .chain(
                self.connectors
                    .iter()
                    .filter(|c| c.enabled)
                    .map(|c| Provider::Plugin(c.id)),
            )
    }

    pub fn api(&self, provider: Provider) -> Option<&ApiProvider> {
        self.apis
            .iter()
            .find(|a| a.enabled && Provider::Api(a.id) == provider)
    }
    pub fn models_for(&self, provider: Provider) -> &[String] {
        match provider {
            Provider::Codex => &self.model_list,
            Provider::Claude => &self.claude_models,
            Provider::Api(_) => self.api(provider).map_or(&[], |a| &a.models),
            Provider::Plugin(_) => self.connector(provider).map_or(&[], |c| &c.models),
        }
    }

    pub fn review_only(&self, provider: Provider) -> bool {
        provider.is_api() || self.connector(provider).is_some_and(|c| !c.writes)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn free_seat(&self, room: usize) -> Option<usize> {
        let mut taken = [false; 64];
        let members = self
            .roles
            .iter()
            .filter(|r| r.name != DIRECT && r.room == room);
        for (index, member) in members.enumerate() {
            if index + 1 >= taken.len() {
                return None;
            }
            // Legacy workspaces can have duplicate or sparse seat numbers.
            if let Some(slot) = taken.get_mut(member.seat) {
                *slot = true;
            }
        }
        taken.iter().position(|used| !used)
    }

    pub fn connector(&self, provider: Provider) -> Option<&Connector> {
        self.connectors
            .iter()
            .find(|c| c.enabled && Provider::Plugin(c.id) == provider)
    }
    pub fn project_context(&self, project: &std::path::Path) -> String {
        let mut result = String::new();
        for note in self
            .notes
            .iter()
            .rev()
            .filter(|m| m.project == project && m.include)
        {
            let row = format!("[{}] {}\n", note.category, note.text);
            if result.len() + row.len() <= 2048 {
                result.push_str(&row);
            }
        }
        result
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: crate::lang::Lang,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub setup_pending: bool,
    pub spending: crate::metrics::Spending,
    pub code_editor: String,
    pub connectors: Vec<Connector>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub apis: Vec<ApiProvider>,
    #[cfg(not(target_arch = "wasm32"))]
    pub plans: std::collections::BTreeMap<String, crate::flows::Rules>,
    #[cfg(not(target_arch = "wasm32"))]
    pub flows: Vec<crate::flows::Flow>,
    #[cfg(not(target_arch = "wasm32"))]
    pub concurrency: crate::concurrency::Concurrency,
    pub notes: Vec<Note>,
    pub imported_roster: bool,
    #[serde(serialize_with = "public_roles")]
    pub roles: Vec<Role>,
    #[serde(serialize_with = "public_roles")]
    pub disabled: Vec<Role>,
    pub lighting: Lighting,
    pub notifications: bool,
    pub memory: bool,
    pub reduced_motion: bool,
    pub model_list: Vec<String>,
    pub claude_models: Vec<String>,
    pub claude_aliases: std::collections::BTreeMap<String, String>,
    pub rooms: [String; 8],
    pub vip: Vec<usize>,
    pub current: Option<u64>,
}
fn public_roles<S: serde::Serializer>(roles: &[Role], serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(roles.iter().filter(|r| !r.private))
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            flows: vec![],
            setup_pending: false,
            spending: Default::default(),
            code_editor: String::new(),
            #[cfg(not(target_arch = "wasm32"))]
            plans: Default::default(),
            connectors: vec![],
            apis: vec![],
            #[cfg(not(target_arch = "wasm32"))]
            concurrency: Default::default(),
            notes: vec![],
            imported_roster: false,
            roles: roster(),
            disabled: vec![],
            lighting: Lighting::Auto,
            notifications: true,
            memory: false,
            reduced_motion: false,
            model_list: vec![],
            claude_models: vec![],
            claude_aliases: Default::default(),
            rooms: ROOMS.map(|name| name[0].into()),
            vip: vec![1],
            current: None,
        }
    }
}

// Ephemeral tool activity, never persisted in the conversation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    General,
    Thinking,
    Editing,
    Testing,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Status {
    Queued,
    Blocked,
    Sleeping,
    Feedback,
    Running,
    Waiting,
    Done,
    Failed,
    Stopped,
}
impl Status {
    pub fn live(&self) -> bool {
        matches!(self, Self::Running | Self::Waiting)
    }
    pub fn label(&self) -> &'static str {
        match self {
            Self::Sleeping => t!("Sleeping", "Đang ngủ"),
            Self::Feedback => t!("Needs fixes", "Cần sửa"),
            Self::Blocked => t!("Needs attention", "Cần xử lý"),
            Self::Queued => t!("Queued", "Đang xếp hàng"),
            Self::Running => t!("Working", "Đang làm"),
            Self::Waiting => t!("Needs approval", "Chờ duyệt"),
            Self::Done => t!("Done", "Hoàn tất"),
            Self::Failed => t!("Error", "Lỗi"),
            Self::Stopped => t!("Stopped", "Đã dừng"),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Attachment {
    pub name: String,
    pub digest: String,
    pub image: bool,
    pub size: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub kind: String,
    pub text: String,
    pub ms: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AccessIssue {
    Login,
    MissingKey,
    InvalidKey,
    ExpiredKey,
    Unauthorized,
    Forbidden,
    Permission,
}
impl AccessIssue {
    pub fn label(self) -> &'static str {
        match self {
            Self::Login => t!("Sign-in needed", "Cần đăng nhập lại"),
            Self::MissingKey => t!("API key missing", "Thiếu khóa API"),
            Self::InvalidKey => t!("API key not valid", "Khóa API không hợp lệ"),
            Self::ExpiredKey => t!("API key expired", "Khóa API đã hết hạn"),
            Self::Unauthorized => t!(
                "HTTP 401 · Authentication failed",
                "HTTP 401 · Xác thực thất bại"
            ),
            Self::Forbidden => t!("HTTP 403 · Access denied", "HTTP 403 · Truy cập bị từ chối"),
            Self::Permission => t!("No access permission", "Thiếu quyền truy cập"),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Limit {
    Access(AccessIssue),
    Slots { used: u32, capacity: u32 },
    Usage,
    Rate,
}
impl Limit {
    pub fn reason(&self) -> String {
        match self {
            Self::Slots { used, capacity } => tf!(
                "{used}/{capacity} sessions open",
                "Đã mở {used}/{capacity} phiên"
            ),
            Self::Rate => t!("Rate limit", "Giới hạn tốc độ").into(),
            Self::Usage => t!("Usage limit reached", "Hết hạn mức sử dụng").into(),
            Self::Access(issue) => issue.label().into(),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Turn {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<Limit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reset_at: Option<i64>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub checks: std::collections::BTreeMap<String, bool>,
    #[serde(default)]
    pub required_test: String,
    #[serde(default)]
    pub retry_of: Option<usize>,
    #[serde(default)]
    pub interrupted: bool,
    #[serde(default)]
    pub acknowledged: bool,
    #[serde(default)]
    pub rating: Option<bool>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub diff: String,
    #[serde(default)]
    pub turn_id: Option<String>,
    #[serde(default)]
    pub revision: Option<String>,
    pub text: String,
    pub files: Vec<Attachment>,
    pub status: Status,
    pub at: i64,
    pub elapsed: u64,
    #[serde(default)]
    pub queue_ms: Option<u64>,
    #[serde(default)]
    pub delivery_ms: Option<u64>,
    pub first: Option<u64>,
    pub ready: Option<u64>,
    pub usage: Option<Usage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<crate::metrics::Cost>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cumulative_usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_percent: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow: Option<(i64, String)>,
    pub entries: Vec<Entry>,
    pub transport: String,
    pub model: String,
    pub effort: String,
}
impl Turn {
    pub fn new(text: String, files: Vec<Attachment>, role: &Role) -> Self {
        Self {
            limit: None,
            reset_at: None,
            checks: Default::default(),
            required_test: String::new(),
            retry_of: None,
            interrupted: false,
            acknowledged: false,
            rating: None,
            diff: String::new(),
            turn_id: None,
            revision: None,
            text,
            files,
            status: Status::Queued,
            at: chrono::Utc::now().timestamp_millis(),
            elapsed: 0,
            queue_ms: None,
            delivery_ms: None,
            first: None,
            ready: None,
            usage: None,
            cost: None,
            cumulative_usd: None,
            context_percent: None,
            workflow: None,
            entries: Vec::new(),
            transport: String::new(),
            model: role.model.clone(),
            effort: role.effort.clone(),
        }
    }
    pub fn access_issue(&self) -> Option<AccessIssue> {
        match self.limit {
            Some(Limit::Access(issue)) if self.status == Status::Blocked && !self.acknowledged => {
                Some(issue)
            }
            _ => None,
        }
    }

    pub fn status_label(&self) -> &'static str {
        if self.status == Status::Blocked {
            if self.acknowledged {
                return t!("Handled", "Đã xử lý");
            }
            return self
                .access_issue()
                .map_or(t!("Waiting for limit", "Chờ hạn mức"), AccessIssue::label);
        }
        self.status.label()
    }
    pub fn end_to_end_ms(&self) -> Option<u64> {
        self.queue_ms?
            .checked_add(self.elapsed)?
            .checked_add(self.delivery_ms?)
    }
    pub fn verified(&self) -> bool {
        self.required_test.is_empty() || self.checks.get(&self.required_test) == Some(&true)
    }
    pub fn answer(&self) -> &str {
        self.entries
            .iter()
            .rev()
            .find(|e| e.kind == "assistant" || e.kind == "error")
            .map(|e| e.text.as_str())
            .unwrap_or("")
    }
    pub fn log(&mut self, id: String, kind: &str, text: String, ms: u64) {
        if !id.is_empty()
            && let Some(entry) = self.entries.iter_mut().rev().find(|x| x.id == id)
        {
            entry.text = text;
            entry.kind = kind.into();
            return;
        }
        self.entries.push(Entry {
            id,
            kind: kind.into(),
            text,
            ms,
        });
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub id: String,
    pub engine: Provider,
    pub path: PathBuf,
    pub digest: String,
    pub original_cwd: PathBuf,
    pub scratch: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Worktree {
    pub source: PathBuf,
    pub base: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Fork {
    pub source: u64,
    pub thread: Option<String>,
    pub last: Option<String>,
    pub count: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Session {
    #[serde(default)]
    pub paused: bool,
    #[serde(default)]
    pub fork: Option<Fork>,
    #[serde(default)]
    pub isolate: bool,
    #[serde(default)]
    pub worktree: Option<Worktree>,
    #[serde(default)]
    pub snapshot: Option<Snapshot>,
    pub id: u64,
    pub title: String,
    pub pinned: bool,
    pub cwd: PathBuf,
    pub role: Role,
    pub thread: Option<String>,
    pub total: Option<Usage>,
    pub turns: Vec<Turn>,
    pub parent: Option<u64>,
    pub updated: i64,
}
impl Session {
    pub fn new(id: u64, cwd: PathBuf, role: Role) -> Self {
        Self {
            id,
            paused: false,
            fork: None,
            isolate: false,
            worktree: None,
            snapshot: None,
            title: String::new(),
            pinned: false,
            cwd,
            role,
            thread: None,
            total: None,
            turns: vec![],
            parent: None,
            updated: chrono::Utc::now().timestamp_millis(),
        }
    }
    pub fn project(&self) -> &std::path::Path {
        self.worktree.as_ref().map_or(&self.cwd, |w| &w.source)
    }
    pub fn active(&self) -> Option<usize> {
        self.turns.iter().position(|t| t.status.live())
    }
    pub fn queued(&self) -> usize {
        self.turns
            .iter()
            .filter(|t| t.status == Status::Queued)
            .count()
    }
    pub fn blocked(&self) -> Option<usize> {
        self.turns
            .iter()
            .rposition(|t| t.status == Status::Blocked && !t.acknowledged)
    }
    pub fn attention(&self) -> bool {
        self.paused
            || self.blocked().is_some()
            || self.status() == Some(&Status::Waiting)
            || self.turns.last().is_some_and(|t| {
                !t.acknowledged
                    && (t.status == Status::Failed
                        || t.interrupted
                        || t.rating == Some(false)
                        || (t.status == Status::Done && !t.verified()))
            })
    }
    pub fn status(&self) -> Option<&Status> {
        self.active()
            .or_else(|| self.blocked())
            .map(|i| &self.turns[i].status)
            .or_else(|| {
                self.turns.last().map(|t| {
                    if t.status == Status::Blocked && t.acknowledged {
                        &Status::Stopped
                    } else {
                        &t.status
                    }
                })
            })
    }
    pub fn status_label(&self, empty: &'static str) -> &'static str {
        match self.status() {
            Some(Status::Blocked) => self
                .blocked()
                .map_or(t!("Needs attention", "Cần xử lý"), |n| {
                    self.turns[n].status_label()
                }),
            Some(state) => state.label(),
            None => empty,
        }
    }
    pub fn display(&self) -> &str {
        if self.title.is_empty() {
            t!("New session", "Phiên mới")
        } else {
            &self.title
        }
    }
}
