use super::*;
use std::time::Duration;
#[cfg(not(any(windows, target_os = "macos")))]
use std::{collections::HashSet, fs};

#[derive(Default)]
pub(super) struct Hub {
    api_form: api_form::ApiForm,
    refreshing: Option<api_form::Refresh>,
    key_edit: Option<(ConnectorId, String)>,
    name: String,
    path: String,
    models: String,
    writes: bool,
    /// Start arguments when the program speaks ACP.
    acp: Option<String>,
    /// Agent CLIs on this machine. Looked up once each time the page needs them.
    found: Option<Vec<(&'static str, Connector)>>,
    samples: HashMap<u32, String>,
    sampling: Option<Receiver<Result<HashMap<u32, String>>>>,
    last: Option<Instant>,
}

#[cfg(any(windows, target_os = "macos"))]
fn samples(pids: Vec<u32>, app: u32) -> HashMap<u32, String> {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
    let ids: Vec<_> = pids.into_iter().chain([app]).map(Pid::from_u32).collect();
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&ids),
        true,
        ProcessRefreshKind::nothing().with_cpu().with_memory(),
    );
    ids.into_iter()
        .filter_map(|pid| {
            let process = system.process(pid)?;
            let scope = if pid.as_u32() == app {
                "NyxOS".to_string()
            } else {
                format!("PID {pid}")
            };
            let seconds = process.accumulated_cpu_time() as f64 / 1000.;
            let rss = process.memory() as f64 / 1048576.;
            Some((
                pid.as_u32(),
                format!("{scope} · CPU {seconds:.1} s · RSS {rss:.1} MiB"),
            ))
        })
        .collect()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn samples(pids: Vec<u32>, app: u32) -> HashMap<u32, String> {
    pids.into_iter()
        .chain([app])
        .filter_map(|pid| Some((pid, resources(pid, pid != app)?)))
        .collect()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn process_usage(pid: u32) -> Option<(u64, u64)> {
    let data = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let fields = data
        .rsplit_once(") ")?
        .1
        .split_whitespace()
        .collect::<Vec<_>>();
    let get = |n: usize| fields.get(n)?.parse::<u64>().ok();
    Some((get(11)? + get(12)?, get(21)?))
}

// Only walk tasks of the selected CLI processes. A worker thread can spawn
// children which are absent from the main thread's children file.
#[cfg(not(any(windows, target_os = "macos")))]
fn resources(pid: u32, descendants: bool) -> Option<String> {
    let mut seen = HashSet::new();
    let mut pending = vec![pid];
    let (mut ticks, mut pages) = (0, 0);
    let mut partial = false;
    while let Some(current) = pending.pop() {
        if seen.len() >= 256 {
            partial = true;
            break;
        }
        if !seen.insert(current) {
            continue;
        }
        let Some((time, rss)) = process_usage(current) else {
            seen.remove(&current);
            continue;
        };
        ticks += time;
        pages += rss;
        if !descendants {
            break;
        }
        let Ok(tasks) = fs::read_dir(format!("/proc/{current}/task")) else {
            partial = true;
            continue;
        };
        for task in tasks.flatten() {
            let Ok(children) = fs::read_to_string(task.path().join("children")) else {
                partial = true;
                continue;
            };
            pending.extend(
                children
                    .split_whitespace()
                    .filter_map(|s| s.parse::<u32>().ok()),
            );
        }
    }
    if seen.is_empty() {
        return None;
    }
    let seconds = ticks as f64 / unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as f64;
    let rss = pages as f64 * unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as f64 / 1048576.;
    let scope = if descendants {
        tf!(
            "PID {pid} · {} processes",
            "PID {pid} · {} tiến trình",
            seen.len()
        )
    } else {
        "NyxOS".into()
    };
    let suffix = if partial {
        t!(" · partial", " · một phần")
    } else {
        ""
    };
    Some(format!(
        "{scope} · CPU {seconds:.1} s · RSS {rss:.1} MiB{suffix}"
    ))
}

impl Desktop {
    pub(super) fn queue_bar(&mut self, ui: &mut egui::Ui, id: u64) {
        let Some(i) = self.engine.index(id) else {
            return;
        };
        let s = &self.engine.sessions[i];
        let mut action = None;
        let mut old = None;
        let mut toggle = false;
        let paused = s.paused;
        let blocked = s.blocked().map(|n| &s.turns[n]);
        let access = blocked.and_then(Turn::access_issue);
        if let Some(issue) = access {
            let provider = s.role.engine;
            let key_env = self
                .engine
                .settings
                .api(provider)
                .map_or("", |api| api.key_env.as_str());
            ui.colored_label(
                GOLD,
                tf!(
                    "{} · {} · Queue paused",
                    "{} · {} · Tạm dừng hàng chờ",
                    provider.label(),
                    issue.label()
                ),
            );
            ui.label(issue.guidance(provider, key_env));
        } else if let Some(seconds) = self.engine.quiet_seconds(s) {
            ui.colored_label(
                GOLD,
                tf!("{} has not sent an update for {seconds} seconds. You can keep waiting or click Stop.", "{} chưa gửi cập nhật trong {seconds} giây. Bạn có thể chờ tiếp hoặc bấm Dừng.",
                    s.role.engine.label()
                ),
            );
        }
        ui.horizontal_wrapped(|ui| {
            if let Some(turn) = blocked {
                if access.is_none() {
                    let reason = turn.limit.as_ref().map_or(
                        t!("Service limit", "Giới hạn dịch vụ").into(),
                        Limit::reason,
                    );
                    let reset = turn
                        .reset_at
                        .and_then(|ts| chrono::DateTime::from_timestamp(ts, 0))
                        .map_or_else(
                            || t!("Reset time unknown", "Giờ đặt lại chưa rõ").into(),
                            |date| {
                                date.with_timezone(&chrono::Local)
                                    .format(t!("Resets %d %b %H:%M", "Đặt lại %d/%m %H:%M"))
                                    .to_string()
                            },
                        );
                    ui.colored_label(GOLD, format!("{reason} · {reset}"));
                }
                if ui.add(primary(t!("Retry", "Thử lại"))).clicked() {
                    action = Some(true)
                }
                if ui
                    .button(t!("Skip turn", "Bỏ lượt"))
                    .on_hover_text(t!(
                        "Keep the next messages paused",
                        "Giữ các tin tiếp theo ở trạng thái tạm dừng"
                    ))
                    .clicked()
                {
                    action = Some(false)
                }
                if access.is_some() {
                    if ui.button(t!("AI connections", "Kết nối AI")).clicked() {
                        self.desk.page = Some(Page::Connections);
                    }
                    if s.queued() > 0 {
                        ui.small(tf!("{} messages waiting", "{} tin đang chờ", s.queued()));
                    }
                    return;
                }
                let mut choices = self
                    .engine
                    .sessions
                    .iter()
                    .filter(|other| {
                        other.id != s.id
                            && other.project() == s.project()
                            && other.role.engine == s.role.engine
                            && other.active().is_none()
                            && other.blocked().is_none()
                            && !other.paused
                            && (other.thread.is_some() || other.snapshot.is_some())
                            && other.cwd.is_dir()
                    })
                    .collect::<Vec<_>>();
                choices.sort_by_key(|s| std::cmp::Reverse(s.updated));
                if !choices.is_empty() {
                    ui.menu_button(
                        t!("Sessions in this project", "Phiên cùng dự án"),
                        |ui| {
                            for other in choices.iter().take(15) {
                                if ui
                                    .button(format!(
                                        "#{} · {}",
                                        other.id,
                                        context::truncate(other.display(), 64)
                                    ))
                                    .clicked()
                                {
                                    old = Some(other.id);
                                    ui.close_menu();
                                }
                            }
                        },
                    );
                }
            } else if ui
                .button(if paused {
                    t!("Resume queue", "Tiếp tục hàng chờ")
                } else {
                    t!("Pause queue", "Tạm dừng hàng chờ")
                })
                .clicked()
            {
                toggle = true;
            }
        });
        if toggle && let Err(e) = self.engine.pause_queue(id, !paused) {
            self.error(e)
        }
        if let Some(retry) = action
            && let Err(e) = self.engine.resolve_limit(id, retry)
        {
            self.error(e)
        }
        if let Some(other) = old {
            self.select(other)
        }
    }

    pub(super) fn activity_ui(&mut self, ui: &mut egui::Ui) {
        let mut rows = self
            .engine
            .sessions
            .iter()
            .filter(|s| s.thread.is_some() || s.snapshot.is_some() || !s.turns.is_empty())
            .map(|s| {
                (
                    !s.attention(),
                    s.active().is_none(),
                    std::cmp::Reverse(s.updated),
                    s.id,
                )
            })
            .collect::<Vec<_>>();
        rows.sort_unstable();
        let mut open = None;
        let mut sleep = None;
        ui.horizontal_wrapped(|ui| {
            ui.heading(tf!(
                "{} need attention",
                "{} cần xử lý",
                rows.iter().filter(|r| !r.0).count()
            ));
            if ui.button(t!("Workflows", "Quy trình")).clicked() {
                self.desk.page = Some(Page::Flows)
            }
            if ui.button(t!("AI connections", "Kết nối AI")).clicked() {
                self.desk.page = Some(Page::Connections)
            }
        });
        if let Some(rx) = &self.hub.sampling {
            match rx.try_recv() {
                Ok(result) => {
                    self.hub.samples = result.unwrap_or_default();
                    self.hub.sampling = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.hub.sampling = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        let app = std::process::id();
        if self.hub.sampling.is_none()
            && self
                .hub
                .last
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(2))
        {
            self.hub.last = Some(Instant::now());
            let pids: Vec<_> = self.engine.pids.values().copied().collect();
            self.hub.sampling = Some(background(ui.ctx(), move || Ok(samples(pids, app))));
        }
        if let Some(usage) = self.hub.samples.get(&app) {
            ui.small(usage).on_hover_text(if cfg!(any(windows,target_os="macos")) { t!("CPU and RAM of each main process. CPU is total seconds used.", "CPU và RAM của từng tiến trình chính. CPU tính bằng giây tích lũy.") } else { t!("Each session includes its running child processes. CPU is total seconds used. Total RSS may count shared memory more than once.", "Mỗi phiên tính cả tiến trình con đang sống. CPU tính bằng giây tích lũy. Tổng RSS có thể đếm trùng vùng nhớ dùng chung.") });
        }
        ui.small(t!(
            "Sleep frees local memory. The provider manages your slots on its service.",
            "Ngủ giải phóng bộ nhớ cục bộ. Chỗ trên dịch vụ do nhà cung cấp quản lý."
        ));
        if !self.engine.pids.is_empty() {
            ui.ctx().request_repaint_after(Duration::from_secs(2))
        }
        ui.add_space(8.);
        let mut providers = self.engine.settings.providers().collect::<Vec<_>>();
        for s in &self.engine.sessions {
            if !providers.contains(&s.role.engine) {
                providers.push(s.role.engine)
            }
        }
        ui.horizontal_wrapped(|ui| {
            for p in providers {
                let sessions = self.engine.sessions.iter().filter(|s| s.role.engine == p);
                let active = sessions.clone().filter(|s| s.active().is_some()).count();
                let limited = sessions.filter(|s| s.blocked().is_some()).count();
                ui.colored_label(
                    if limited > 0 { GOLD } else { SECONDARY },
                    tf!(
                        "{}   {active} running · {limited} waiting   ",
                        "{}   {active} chạy · {limited} chờ xử lý   ",
                        p.label()
                    ),
                );
            }
        });
        egui::ScrollArea::vertical().show(ui, |ui| {
            let mut idle = false;
            for (normal, inactive, _, id) in rows {
                if normal && inactive && !idle {
                    idle = true;
                    ui.add_space(12.);
                    ui.heading(t!("Other sessions", "Các phiên khác"));
                }
                let Some(i) = self.engine.index(id) else {
                    continue;
                };
                ui.push_id(id, |ui| {
                    let s = &self.engine.sessions[i];
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .button(format!(
                                "#{id}  ·  {}  ·  {}",
                                s.role.engine.label(),
                                context::truncate(s.display(), 56)
                            ))
                            .clicked()
                        {
                            open = Some(id)
                        }
                        ui.colored_label(
                            status_color(s.status()),
                            s.status_label(t!("History", "Lịch sử")),
                        );
                        if s.status() == Some(&Status::Waiting)
                            && ui.add(primary(t!("Review", "Duyệt"))).clicked()
                        {
                            open = Some(id);
                            self.approval_open = true;
                        }
                        if s.paused {
                            ui.colored_label(GOLD, t!("Paused", "Đang tạm dừng"));
                        }
                        if s.queued() > 0 {
                            ui.small(tf!("{} requests waiting", "{} lệnh chờ", s.queued()));
                        }
                        if let Some(pid) = self.engine.pids.get(&id) {
                            if let Some(v) = self.hub.samples.get(pid) {
                                ui.small(v);
                            }
                            if inactive && ui.button(t!("Sleep", "Ngủ")).clicked() {
                                sleep = Some(id)
                            }
                        }
                    });
                    if !normal
                        && let Some(t) = s
                            .blocked()
                            .and_then(|n| s.turns.get(n))
                            .or_else(|| s.turns.last())
                    {
                        if t.status == Status::Done && !t.verified() {
                            ui.colored_label(
                                GOLD,
                                tf!("Not verified · {}", "Chưa xác minh · {}", t.required_test),
                            );
                        }
                        if t.access_issue().is_none() {
                            ui.small(context::truncate(t.answer(), 200));
                        }
                    }
                    if !normal || !inactive || s.queued() > 0 {
                        self.queue_bar(ui, id)
                    }
                });
            }
        });
        if let Some(id) = open {
            self.select(id)
        }
        if let Some(id) = sleep {
            self.engine.hibernate(id)
        }
    }
    pub(super) fn connections_ui(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| self.connection_form(ui));
    }
    fn connection_form(&mut self, ui: &mut egui::Ui) {
        ui.heading(t!("Providers", "Nhà cung cấp"));
        let mut open = None;
        for session in &self.engine.sessions {
            if let Some(n) = session.blocked()
                && let Some(issue) = session.turns[n].access_issue()
            {
                let provider = session.role.engine;
                let key = self
                    .engine
                    .settings
                    .api(provider)
                    .map_or("", |a| a.key_env.as_str());
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .link(tf!("Open session #{}", "Mở phiên #{}", session.id))
                        .clicked()
                    {
                        open = Some(session.id);
                    }
                    ui.colored_label(GOLD, issue.message(provider, key));
                });
            }
        }
        if let Some(id) = open {
            self.select(id);
        }
        ui.label("Codex   ·   Claude Code");
        ui.small(t!("Uses the CLI sign-in on this machine. Choose the AI when creating a session or editing a role.", "Dùng cấu hình đăng nhập CLI trên máy. Chọn AI khi tạo phiên hoặc chỉnh vai trò."));
        ui.add_space(12.);
        ui.heading(t!("Agents on this machine", "Agent có trên máy này"));
        ui.small(t!("These CLIs speak the Agent Client Protocol. Add one to use it in chats, the 3D office and workflows, with approvals in NyxOS. It uses its own sign-in and runs with your account's permissions.", "Các CLI này hỗ trợ Agent Client Protocol. Thêm vào để dùng trong chat, văn phòng 3D và quy trình, duyệt thao tác ngay trong NyxOS. Agent dùng đăng nhập riêng và chạy với quyền tài khoản máy."));
        let found = self
            .hub
            .found
            .get_or_insert_with(crate::terminal::chat_agents);
        let mut add = None;
        ui.horizontal_wrapped(|ui| {
            for (label, c) in found.iter() {
                let cfg = &self.engine.settings;
                if cfg.connectors.iter().any(|old| old.id == c.id)
                    || cfg.apis.iter().any(|api| api.id == c.id)
                {
                    ui.weak(tf!("{label} added", "Đã thêm {label}"));
                } else if ui
                    .button(tf!("Add {label}", "Thêm {label}"))
                    .on_hover_text(c.executable.display().to_string())
                    .clicked()
                {
                    add = Some((*label, c.clone()));
                }
            }
            if found.is_empty() {
                ui.weak(t!(
                    "No other agent was found.",
                    "Không tìm thấy agent nào khác."
                ));
            }
        });
        if ui.button(t!("Look again", "Tìm lại")).clicked() {
            self.hub.found = None;
        }
        if let Some((label, c)) = add {
            let mut cfg = self.engine.settings.clone();
            cfg.connectors.push(c);
            match self.engine.store.save_settings(&cfg) {
                Ok(()) => {
                    self.engine.settings = cfg;
                    self.note(tf!(
                        "{label} added. Choose it in New session.",
                        "Đã thêm {label}. Chọn trong Phiên mới."
                    ));
                }
                Err(e) => self.error(e),
            }
        }
        ui.add_space(12.);
        ui.heading(t!("Models through an API", "Model qua API"));
        let mut changed = false;
        if let Some(task) = self.hub.refreshing.as_ref()
            && let Some(result) = task.finish(&mut self.engine.settings)
        {
            self.hub.refreshing = None;
            match result {
                Ok(count) => {
                    changed = true;
                    self.note(tf!(
                        "Loaded {count} models. Choose one when creating a session.",
                        "Đã tải {count} model. Chọn model khi tạo phiên."
                    ));
                }
                Err(e) => self.error(e),
            }
        }
        let mut save_key = None;
        for api in &mut self.engine.settings.apis {
            ui.horizontal_wrapped(|ui| {
                changed |= ui.checkbox(&mut api.enabled, api.id.as_str()).changed();
                ui.small(&api.base_url);
                if self.hub.refreshing.as_ref().is_some_and(|r| r.id == api.id) {
                    ui.spinner();
                } else if ui
                    .add_enabled(
                        api.enabled && self.hub.refreshing.is_none(),
                        egui::Button::new(t!("Reload models", "Tải lại model")),
                    )
                    .clicked()
                {
                    self.hub.refreshing = Some(api_form::Refresh::start(ui.ctx(), api.clone()));
                }
                if ui
                    .button(t!("Edit key variable", "Sửa biến khóa"))
                    .clicked()
                {
                    self.hub.key_edit = Some((api.id, api.key_env.clone()));
                }
                if let Some(model) = api.models.first() {
                    ui.label(model);
                }
            });
            if let Some((id, name)) = &mut self.hub.key_edit
                && *id == api.id
            {
                ui.small(tf!("Enter only the variable name. When you send a request, NyxOS sends the key to {}.", "Chỉ nhập tên biến. Khi gửi yêu cầu, NyxOS gửi khóa đến {}.",
                    api.base_url
                ));
                let mut cancel = false;
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(name)
                            .hint_text("NYX_API_KEY")
                            .char_limit(96),
                    );
                    if ui
                        .button(t!("Save variable name", "Lưu tên biến"))
                        .clicked()
                    {
                        save_key = Some((*id, name.trim().to_owned()));
                    }
                    cancel = ui.button(t!("Cancel", "Hủy")).clicked();
                });
                if cancel {
                    self.hub.key_edit = None;
                }
            }
        }
        if let Some((id, name)) = save_key {
            match self.update_key_env(id, name) {
                Ok(()) => {
                    self.hub.key_edit = None;
                    self.note(t!("Variable name saved. Open the session and choose Retry once the key is ready.", "Đã lưu tên biến. Mở phiên và chọn Thử lại khi khóa đã sẵn sàng."));
                }
                Err(e) => self.error(e),
            }
        }
        if let Some(api) = self.hub.api_form.show(
            ui,
            &self.engine.settings,
            t!("Add API connection", "Thêm kết nối API"),
        ) {
            let mut cfg = self.engine.settings.clone();
            cfg.apis.push(api);
            match self.engine.store.save_settings(&cfg) {
                Ok(()) => {
                    self.engine.settings = cfg;
                    self.hub.api_form = Default::default();
                    self.note(t!(
                        "API added. Choose a model in New session or Configure agent.",
                        "Đã thêm API. Chọn model trong Phiên mới hoặc Cấu hình agent."
                    ));
                }
                Err(e) => self.error(e),
            }
        }
        ui.add_space(12.);
        for c in &mut self.engine.settings.connectors {
            ui.push_id(c.id.as_str(), |ui| {
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    changed |= ui.checkbox(&mut c.enabled, c.id.as_str()).changed();
                    changed |= ui
                        .checkbox(
                            &mut c.writes,
                            t!("Allow writing roles", "Cho phép vai trò ghi"),
                        )
                        .changed();
                    if !c.executable.is_file() {
                        ui.colored_label(RED, t!("Adapter not found", "Không tìm thấy adapter"));
                    }
                });
                let args = c.acp.as_deref().unwrap_or_default().join(" ");
                ui.monospace(format!("{} {args}", c.executable.display()));
                ui.small(c.models.join(" · "));
            });
        }
        if changed {
            self.engine.save_config()
        }
        ui.add_space(20.);
        ui.heading(t!("Add another program", "Thêm chương trình khác"));
        ui.small(t!(
            "Choose a trusted program that supports the Agent Client Protocol or NYX JSONL v1.",
            "Chọn chương trình tin cậy hỗ trợ Agent Client Protocol hoặc NYX JSONL v1."
        ));
        ui.small(t!("The adapter runs with your account's permissions and enforces read limits itself. Use its CLI to sign in.", "Adapter chạy với quyền tài khoản máy và tự thực thi giới hạn đọc. Dùng CLI để đăng nhập."));
        if let Some(example) = std::env::current_exe()
            .ok()
            .and_then(|exe| {
                #[cfg(target_os = "macos")]
                if let Some(contents) = exe
                    .parent()
                    .and_then(|p| p.parent())
                    .filter(|p| p.ends_with("Contents"))
                {
                    return Some(contents.join("Helpers/nyx_local"));
                }
                exe.parent().map(|p| {
                    p.join(format!(
                        "examples/nyx_local{}",
                        std::env::consts::EXE_SUFFIX
                    ))
                })
            })
            .filter(|path| path.is_file())
            && ui
                .button(t!(
                    "Fill in local server template",
                    "Điền mẫu máy chủ cục bộ"
                ))
                .on_hover_text(t!(
                    "Text chat · 127.0.0.1:11434/v1/chat/completions",
                    "Chat văn bản · 127.0.0.1:11434/v1/chat/completions"
                ))
                .clicked()
        {
            self.hub.name = "local-ai".into();
            self.hub.path = example.display().to_string();
            self.hub.writes = false;
        }
        let local = std::path::Path::new(self.hub.path.trim())
            .file_stem()
            .is_some_and(|s| s == "nyx_local");
        let hint = if local {
            t!(
                "A model available on the server",
                "Model có sẵn trên máy chủ"
            )
        } else {
            t!(
                "Optional, separated by commas",
                "Tùy chọn, cách nhau bằng dấu phẩy"
            )
        };
        for (label, field, hint) in [
            (
                "ID",
                &mut self.hub.name,
                t!("For example  local-ai", "Ví dụ  local-ai"),
            ),
            (
                t!("Executable", "Tệp thực thi"),
                &mut self.hub.path,
                t!("/path/to/adapter", "/đường/dẫn/adapter"),
            ),
            ("Model", &mut self.hub.models, hint),
        ] {
            ui.label(label);
            ui.add(
                egui::TextEdit::singleline(field)
                    .hint_text(hint)
                    .desired_width(480.),
            );
        }
        let mut acp = self.hub.acp.is_some();
        if ui
            .checkbox(
                &mut acp,
                t!(
                    "Uses the Agent Client Protocol",
                    "Dùng Agent Client Protocol"
                ),
            )
            .changed()
        {
            self.hub.acp = acp.then(|| "acp".into());
        }
        if let Some(args) = &mut self.hub.acp {
            ui.label(t!("Start arguments", "Tham số khởi động"));
            ui.add(
                egui::TextEdit::singleline(args)
                    .hint_text("acp")
                    .desired_width(480.),
            );
        }
        ui.checkbox(
            &mut self.hub.writes,
            t!("Allow writing roles", "Cho phép vai trò ghi"),
        );
        if ui
            .add(primary(t!("Add and turn on", "Thêm và bật")))
            .clicked()
        {
            match self.register() {
                Ok(()) => self.note(t!(
                    "AI added. Choose the provider in New session.",
                    "Đã thêm AI. Chọn nhà cung cấp trong Phiên mới."
                )),
                Err(e) => self.error(e),
            }
        }
    }
    fn update_key_env(&mut self, id: ConnectorId, name: String) -> Result<()> {
        let mut settings = self.engine.settings.clone();
        let api = settings
            .apis
            .iter_mut()
            .find(|api| api.id == id)
            .context(t!("The API connection is missing", "Thiếu kết nối API"))?;
        api.key_env = name;
        api.validate()?;
        self.engine.store.save_settings(&settings)?;
        self.engine.settings = settings;
        self.engine.meters.remove(id.as_str());
        self.engine.meters_changed = true;
        Ok(())
    }

    fn register(&mut self) -> Result<()> {
        let id: ConnectorId = self
            .hub
            .name
            .trim()
            .to_string()
            .try_into()
            .map_err(anyhow::Error::msg)?;
        let executable = PathBuf::from(self.hub.path.trim());
        anyhow::ensure!(
            executable.is_absolute()
                && (crate::platform::executable(&executable)
                    // npm installs commands as `.cmd` files on Windows.
                    || cfg!(windows)
                        && self.hub.acp.is_some()
                        && executable.extension().is_some_and(|e| e.eq_ignore_ascii_case("cmd"))
                        && executable.is_file()),
            t!(
                "Choose the absolute path of an executable file",
                "Chọn đường dẫn tuyệt đối đến tệp có quyền thực thi"
            )
        );
        let mut cfg = self.engine.settings.clone();
        anyhow::ensure!(
            !cfg.connectors.iter().any(|c| c.id == id) && !cfg.apis.iter().any(|a| a.id == id),
            t!("That ID is already in the list", "ID đã có trong danh sách")
        );
        let models: Vec<String> = self
            .hub
            .models
            .split(',')
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .map(String::from)
            .collect();
        if executable.file_stem().is_some_and(|s| s == "nyx_local") {
            anyhow::ensure!(
                !models.is_empty(),
                t!(
                    "Enter a model available on the local server",
                    "Điền model có sẵn trên máy chủ cục bộ"
                )
            );
            anyhow::ensure!(
                !self.hub.writes,
                t!(
                    "The local server template is read-only",
                    "Mẫu máy chủ cục bộ chỉ hỗ trợ đọc"
                )
            );
        }
        cfg.connectors.push(Connector {
            id,
            models,
            executable,
            enabled: true,
            writes: self.hub.writes,
            acp: match &self.hub.acp {
                Some(args) => Some(shell_words::split(args)?),
                None => None,
            },
        });
        self.engine.store.save_settings(&cfg)?;
        self.engine.settings = cfg;
        self.hub = Default::default();
        Ok(())
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::resources;
    use std::process::{Command, Stdio};

    #[test]
    fn cli_sample_includes_its_live_child() {
        let mut child = Command::new("cat").stdin(Stdio::piped()).spawn().unwrap();
        let pid = std::process::id();
        let tree = resources(pid, true).unwrap();
        let app = resources(pid, false).unwrap();
        child.wait().unwrap();
        assert!(
            tree.contains(t!("processes", "tiến trình"))
                && !tree.contains(t!("· 1 processes", "· 1 tiến trình"))
        );
        assert!(app.starts_with("NyxOS · CPU") && !app.contains(t!("processes", "tiến trình")));
    }
}

#[cfg(test)]
mod key_tests {
    use super::*;

    #[test]
    fn correction_persists_only_a_valid_variable_name() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let open = || Engine::open(temp.path().join("data"), PathBuf::from("unused"));
        let mut engine = open()?;
        let id = ConnectorId::try_from("local-api".to_owned()).unwrap();
        engine.settings.apis.push(ApiProvider {
            id,
            enabled: true,
            key_env: String::new(),
            base_url: "http://127.0.0.1:8000/v1".into(),
            models: vec!["chat".into()],
        });
        let mut desktop = Desktop::with_engine(&egui::Context::default(), engine, None)?;
        assert!(desktop.update_key_env(id, "not-a-variable".into()).is_err());
        assert_eq!(desktop.engine.settings.apis[0].key_env, "");
        desktop.update_key_env(id, "LOCAL_API_KEY".into())?;
        drop(desktop);
        assert_eq!(open()?.settings.apis[0].key_env, "LOCAL_API_KEY");
        Ok(())
    }
}
