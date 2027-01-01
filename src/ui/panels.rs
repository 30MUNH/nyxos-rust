use super::*;
use crate::{
    mobile::Mobile,
    terminal::{SHELL, Terminal, agents, forge},
};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tool {
    Logs,
    Diff,
    Preview,
    Shell,
}
impl Tool {
    fn title(self) -> &'static str {
        match self {
            Self::Logs => t!("Log", "Nhật ký"),
            Self::Diff => "Diff",
            Self::Preview => t!("File", "Tệp"),
            Self::Shell => "Terminal",
        }
    }
}
#[derive(Default)]
pub(super) struct Panels {
    pub tool: Option<Tool>,
    shells: HashMap<u64, Terminal>,
    pub keys: Vec<egui::Event>,
    agents: Option<Vec<(&'static str, String)>>,
    remote: String,
    slots: [Option<u64>; 4],
    count: usize,
    mobile: Option<Mobile>,
    last: Option<Instant>,
    result: String,
    source: Option<u64>,
    request: Option<Receiver<Result<String>>>,
}

fn trace(ui: &mut egui::Ui, engine: &Engine, id: u64) {
    let Some(i) = engine.index(id) else { return };
    let s = &engine.sessions[i];
    egui::ScrollArea::vertical()
        .id_salt(("live", id))
        .stick_to_bottom(true)
        .show(ui, |ui| {
            if let Some(t) = s
                .active()
                .and_then(|n| s.turns.get(n))
                .or_else(|| s.turns.last())
            {
                ui.small(context::truncate(&t.text, 290));
                for item in &t.entries[t.entries.len().saturating_sub(80)..] {
                    let color = match item.kind.as_str() {
                        "error" => RED,
                        "assistant" => TEXT,
                        "tool" => ACCENT,
                        _ => SECONDARY,
                    };
                    ui.colored_label(
                        color,
                        RichText::new(context::truncate(&item.text, 1600))
                            .monospace()
                            .size(12.5),
                    );
                }
            } else {
                ui.weak(t!("No turns yet", "Chưa có lượt"));
            }
            if let Some((_, text)) = engine.live.get(&id) {
                ui.label(context::truncate(text, 2400));
            }
        });
}
impl Desktop {
    pub(super) fn panel_tick(&mut self, ctx: &egui::Context) {
        if let Some(m) = &self.panels.mobile {
            if self
                .panels
                .last
                .is_none_or(|last| last.elapsed() >= Duration::from_secs(2))
            {
                m.update(&self.engine.sessions);
                self.panels.last = Some(Instant::now());
            }
            ctx.request_repaint_after(Duration::from_secs(2));
        }
        for shell in self.panels.shells.values_mut() {
            shell.drain();
        }
        if self.panels.tool != Some(Tool::Shell) {
            self.panels.keys.clear();
        }
    }
    pub(super) fn tool_picker(&mut self, ui: &mut egui::Ui) {
        ui.menu_button(t!("Layout", "Bố cục"), |ui| {
            for tool in [Tool::Logs, Tool::Diff, Tool::Preview, Tool::Shell] {
                if ui
                    .selectable_label(
                        self.panels.tool == Some(tool) && self.view == View::Expanded,
                        format!("Chat + {}", tool.title()),
                    )
                    .clicked()
                {
                    self.panels.tool = Some(tool);
                    self.view = View::Expanded;
                    self.pane = Pane::Chat;
                    self.side = false;
                    ui.close();
                }
            }
            if ui
                .button(t!("Grid of 2–4 agents", "Lưới 2–4 agent"))
                .clicked()
            {
                self.desk.page = Some(Page::Grid);
                ui.close();
            }
            if ui.button(t!("Needs attention", "Cần xử lý")).clicked() {
                self.desk.page = Some(Page::Activity);
                ui.close();
            }
        });
    }
    pub(super) fn tool_panel(&mut self, root: &mut egui::Ui) {
        let ctx = &root.ctx().clone();
        let Some(tool) = self.panels.tool else { return };
        if self.view != View::Expanded || self.pane != Pane::Chat {
            self.panels.tool = None;
            return;
        }
        let width = root.available_rect_before_wrap().width();
        if width < 790. {
            if self.side {
                self.side = false;
                ctx.request_repaint();
            } else {
                self.panels.tool = None;
                self.note(t!(
                    "Widen the window or zoom out to split the panel.",
                    "Mở rộng cửa sổ hoặc giảm mức thu phóng để chia bảng."
                ));
            }
            return;
        }
        egui::Panel::right("work-panel")
            .size_range(370. ..=width - MIN_CHAT)
            .default_size((width * 0.48).min(690.))
            .frame(egui::Frame::NONE.fill(PANEL).inner_margin(12))
            .show(root, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(tool.title());
                    if let Some(id) = self.engine.settings.current {
                        ui.small(format!("#{id}"));
                    }
                    if ui.button(t!("Close panel", "Đóng bảng")).clicked() {
                        self.panels.tool = None;
                    }
                });
                ui.separator();
                ui.push_id(tool.title(), |ui| match tool {
                    Tool::Diff => self.review_ui(ui),
                    Tool::Preview => self.files_ui(ui),
                    Tool::Logs => {
                        if let Some(id) = self.engine.settings.current {
                            trace(ui, &self.engine, id)
                        }
                    }
                    Tool::Shell => self.terminal_ui(ui),
                });
            });
    }
    pub(super) fn grid_ui(&mut self, ui: &mut egui::Ui) {
        let mut rows = self.engine.sessions.iter().collect::<Vec<_>>();
        rows.sort_by_key(|s| {
            (
                s.active().is_none(),
                !s.attention(),
                std::cmp::Reverse(s.updated),
            )
        });
        let p = &mut self.panels;
        if p.count == 0 {
            p.count = 2;
            for (slot, s) in p.slots.iter_mut().zip(&rows) {
                *slot = Some(s.id);
            }
        }
        ui.horizontal(|ui| {
            for n in 2..=4 {
                ui.selectable_value(&mut p.count, n, tf!("{n} sessions", "{n} phiên"));
            }
        });
        ui.add_space(8.);
        let mut open = None;
        let height = (ui.available_height() / p.count.div_ceil(2) as f32 - 12.).max(120.);
        for row in 0..p.count.div_ceil(2) {
            ui.columns(2, |columns| {
                for (col, ui) in columns.iter_mut().enumerate() {
                    let n = row * 2 + col;
                    if n >= p.count {
                        continue;
                    }
                    ui.push_id(n, |ui| {
                        ui.set_max_height(height);
                        egui::Frame::NONE
                            .fill(PANEL)
                            .corner_radius(8.)
                            .inner_margin(10)
                            .show(ui, |ui| {
                                ui.set_min_height(height - 22.);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt("slot")
                                        .selected_text(p.slots[n].map_or(
                                            t!("Choose session", "Chọn phiên").into(),
                                            |id| format!("#{id}"),
                                        ))
                                        .show_ui(ui, |ui| {
                                            for s in &rows {
                                                ui.selectable_value(
                                                    &mut p.slots[n],
                                                    Some(s.id),
                                                    format!(
                                                        "#{} · {} · {}",
                                                        s.id,
                                                        s.role.name,
                                                        context::truncate(s.display(), 32)
                                                    ),
                                                );
                                            }
                                        });
                                    if let Some(id) = p.slots[n]
                                        && let Some(i) = self.engine.index(id)
                                    {
                                        let s = &self.engine.sessions[i];
                                        ui.colored_label(
                                            status_color(s.status()),
                                            format!(
                                                "{} · {}",
                                                s.role.name,
                                                s.status_label(t!("New", "Mới"))
                                            ),
                                        );
                                        if ui.button(t!("Open", "Mở")).clicked() {
                                            open = Some(id)
                                        }
                                    }
                                });
                                if let Some(id) = p.slots[n] {
                                    trace(ui, &self.engine, id)
                                }
                            });
                    });
                }
            });
            ui.add_space(6.);
        }
        if let Some(id) = open {
            self.select(id)
        }
    }
    fn terminal_ui(&mut self, ui: &mut egui::Ui) {
        let Some(i) = self.engine.selected() else {
            ui.label(t!(
                "Choose a session before opening a terminal.",
                "Chọn phiên trước khi mở terminal."
            ));
            return;
        };
        let session = &self.engine.sessions[i];
        let id = session.id;
        let p = &mut self.panels;
        if let Some(shell) = p.shells.get_mut(&id) {
            let exited = shell.drain();
            let mut close = false;
            let mut error = None;
            ui.horizontal_wrapped(|ui| {
                ui.label(if shell.target.is_empty() {
                    SHELL
                } else {
                    &shell.target
                });
                if ui.button("Ctrl+C").clicked() {
                    error = shell.send(vec![3]).err();
                }
                if ui.button(t!("Clear screen", "Xóa màn hình")).clicked() {
                    error = shell.send(vec![12]).err();
                }
                close = ui.button(t!("End", "Kết thúc")).clicked();
                if exited {
                    ui.colored_label(GOLD, t!("Exited", "Đã thoát"));
                }
            });
            ui.small(t!(
                "Click the terminal to type. Ctrl+Shift+C copies the selected text.",
                "Bấm vào terminal để gõ. Ctrl+Shift+C sao chép phần đã chọn."
            ));
            let keys = std::mem::take(&mut p.keys);
            let shown = shell::show(ui, shell, if exited { vec![] } else { keys });
            error = error.or(shown.err());
            if close {
                p.shells.remove(&id);
            }
            if let Some(e) = error {
                self.error(e)
            }
        } else {
            ui.label(session.cwd.display().to_string());
            ui.small(t!("The shell runs with your user permissions. End it before closing the panel if you want its processes to stop.", "Shell chạy bằng quyền người dùng. Kết thúc shell trước khi đóng bảng nếu muốn dừng tiến trình."));
            let mut local = ui.button(tf!("Open {SHELL}", "Mở {SHELL}")).clicked();
            let mut agent = None;
            let found = p.agents.get_or_insert_with(agents);
            if !found.is_empty() {
                ui.add_space(8.);
                ui.label(t!(
                    "Or start an agent CLI found on this machine:",
                    "Hoặc mở CLI agent có trên máy này:"
                ));
                ui.horizontal_wrapped(|ui| {
                    for (label, command) in found.iter() {
                        if ui.button(*label).on_hover_text(command).clicked() {
                            agent = Some(command.clone());
                            local = true;
                        }
                    }
                });
            }
            ui.separator();
            ui.add(
                egui::TextEdit::singleline(&mut p.remote)
                    .hint_text(t!("user@host or SSH alias", "user@host hoặc bí danh SSH")),
            );
            let remote = ui
                .add_enabled(
                    !p.remote.is_empty(),
                    egui::Button::new(t!("Connect with SSH", "Kết nối SSH")),
                )
                .clicked();
            if local || remote {
                match Terminal::start(&session.cwd, if local { "" } else { &p.remote }, ui.ctx()) {
                    Ok(shell) => {
                        if let Some(command) = agent {
                            let _ = shell.send(format!("{command}\r").into_bytes());
                        }
                        p.agents = None;
                        p.shells.insert(id, shell);
                        shell::focus(ui);
                    }
                    Err(e) => self.error(e),
                }
            }
        }
    }
    pub(super) fn services_ui(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            let p = &mut self.panels;
            ui.heading(t!("Terminal and SSH", "Terminal và SSH"));
            ui.horizontal_wrapped(|ui| {
                if ui.button(t!("Open beside chat", "Mở bên cạnh chat")).clicked() {
                    self.desk.page = None;
                    self.view = View::Expanded;
                    self.pane = Pane::Chat;
                    p.tool = Some(Tool::Shell);
                    self.side = false;
                }
                let mut close = None;
                for id in p.shells.keys() {
                    if ui.button(tf!("End #{id}", "Kết thúc #{id}")).clicked() {
                        close = Some(*id);
                    }
                }
                if let Some(id) = close {
                    p.shells.remove(&id);
                }
            });
            ui.separator();
            ui.heading(t!("Follow on your phone", "Theo dõi trên điện thoại"));
            if let Some(mobile) = &p.mobile {
                let port = mobile.port;
                ui.small(
                    t!("Create an SSH tunnel from your phone to this machine, then open the address below.", "Tạo đường hầm SSH từ điện thoại tới máy này, sau đó mở địa chỉ bên dưới."),
                );
                ui.monospace(format!("ssh -N -L {port}:127.0.0.1:{port} user@host"));
                ui.monospace(&mobile.url);
                if ui.button(t!("Stop sharing", "Tắt chia sẻ")).clicked() {
                    p.mobile = None;
                }
            } else if ui.button(t!("Turn on status view on localhost", "Bật xem trạng thái trên localhost")).clicked() {
                match Mobile::start() {
                    Ok(m) => {
                        m.update(&self.engine.sessions);
                        p.mobile = Some(m);
                    }
                    Err(e) => self.engine.errors.push(e.to_string()),
                }
            }
            ui.separator();
            ui.heading(t!("Git and CI/CD", "Git và CI/CD"));
            ui.small(t!("Reads the latest 15 items through gh or glab in the selected session's folder.", "Đọc 15 mục gần nhất qua gh hoặc glab trong thư mục phiên đã chọn."));
            if let Some(i) = self.engine.selected() {
                let s = &self.engine.sessions[i];
                if let Some(rx) = &p.request
                    && let Ok(result) = rx.try_recv()
                {
                    p.result = result.unwrap_or_else(|e| e.to_string());
                    p.request = None;
                }
                ui.horizontal_wrapped(|ui| {
                    for label in ["GitHub PR", "Actions", "GitLab MR", "Pipelines"] {
                        if ui
                            .add_enabled(p.request.is_none(), egui::Button::new(label))
                            .clicked()
                        {
                            let cwd = s.cwd.clone();
                            p.source = Some(s.id);
                            p.result = tf!("Reading {label}…", "Đang đọc {label}…");
                            p.request = Some(background(ui.ctx(), move || forge(&cwd, label)));
                        }
                    }
                });
                if p.source == Some(s.id) {
                    ui.monospace(&p.result);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_runs_a_typed_command() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let ctx = egui::Context::default();
        let mut engine = Engine::open(temp.path().join("data"), std::path::PathBuf::new())?;
        let id = engine.create(None, crate::model::roster().remove(0), None)?;
        let mut desktop = Desktop::with_engine(&ctx, engine, None)?;
        desktop.select(id);
        desktop.panels.tool = Some(Tool::Shell);
        let frame = |desktop: &mut Desktop, events| -> Vec<(String, egui::Pos2)> {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1150., 720.),
                )),
                events,
                ..Default::default()
            };
            shell::capture(&ctx, &mut input, &mut desktop.panels.keys);
            let output = test_frame(&ctx, input, |ui| {
                desktop.tool_panel(ui);
                egui::CentralPanel::default().show(ui, |ui| desktop.conversation(ui));
            });
            let text = |shape: egui::epaint::ClippedShape| match shape.shape {
                egui::Shape::Text(t) => {
                    Some((t.galley.text().into(), t.visual_bounding_rect().center()))
                }
                _ => None,
            };
            output.shapes.into_iter().filter_map(text).collect()
        };
        let click = |desktop: &mut Desktop, label: &str| {
            frame(desktop, vec![]);
            let shown = frame(desktop, vec![]);
            let pos = shown.iter().find(|(t, _)| t == label);
            let pos = pos.unwrap_or_else(|| panic!("{label} not in {shown:?}")).1;
            for pressed in [true, false] {
                let button = egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                };
                frame(desktop, vec![egui::Event::PointerMoved(pos), button]);
            }
        };
        click(&mut desktop, &tf!("Open {SHELL}", "Mở {SHELL}"));
        frame(&mut desktop, vec![]);
        frame(&mut desktop, vec![egui::Event::Text("echo typed".into())]);
        let enter = egui::Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        };
        frame(&mut desktop, vec![enter]);
        let now = Instant::now();
        let shown = |desktop: &mut Desktop| desktop.panels.shells.get_mut(&id).unwrap().text();
        while !shown(&mut desktop).contains("\ntyped") {
            assert!(now.elapsed() < Duration::from_secs(20), "no output");
            std::thread::sleep(Duration::from_millis(20));
            frame(&mut desktop, vec![]);
        }
        Ok(())
    }
}
