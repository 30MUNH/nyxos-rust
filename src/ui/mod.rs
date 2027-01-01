mod activity;
mod agents;
mod api_form;
mod artifacts;
mod automation;
mod chat;
mod composer;
mod desk;
mod dialogs;
mod discovery;
mod header;
mod hud;
mod library;
mod links;
mod market;
mod mini;
mod office;
mod panels;
mod recovery;
mod review;
mod setup;
mod shell;
mod source;
use desk::{Desk, Page};
mod icons;
mod messages;
mod usage;
use icons::Icon;
mod sessions;
mod transcript;
mod window;
use crate::{
    context,
    engine::Engine,
    model::*,
    office::{Activity, Office},
    store,
    theme::*,
};
use anyhow::{Context, Result};
use eframe::{
    egui::{self, Color32, Key, KeyboardShortcut, Modifiers, RichText, ViewportCommand},
    glow,
};
use std::{collections::HashMap, path::PathBuf, sync::mpsc::Receiver, time::Instant};

/// Both names stay in their own language so either reader can find the switch.
fn language(ui: &mut egui::Ui, cfg: &mut Settings) -> bool {
    use crate::lang::{self, Lang};
    let mut changed = false;
    for (value, name) in [(Lang::Vietnamese, "Tiếng Việt"), (Lang::English, "English")] {
        changed |= ui
            .selectable_value(&mut cfg.language, value, name)
            .changed();
    }
    if changed {
        lang::apply(cfg);
        ui.ctx().request_repaint();
    }
    changed
}
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Draft {
    text: String,
    files: Vec<Attachment>,
}
struct Rename {
    index: usize,
    title: String,
    focus: bool,
}
impl Rename {
    fn new(index: usize, session: &Session) -> Self {
        Self {
            index,
            title: session.title.clone(),
            focus: true,
        }
    }
}
struct Editor {
    role: Role,
    session: Option<usize>,
    new: bool,
}
struct Picker {
    directory: PathBuf,
    attachment: bool,
    filter: String,
}
#[derive(PartialEq, Eq, Clone, Copy)]
enum Pane {
    Chat,
    Trace,
    Stats,
}
#[derive(PartialEq, Eq, Clone, Copy, serde::Serialize, serde::Deserialize)]
enum View {
    Office,
    Split,
    Expanded,
}

const MIN_SIDEBAR: f32 = 248.;
const MIN_OFFICE: f32 = 400.;
const MIN_CHAT: f32 = 405.;
// Leave room to adjust the divider even at the minimum window width.
const MIN_SPLIT: f32 = MIN_OFFICE + MIN_CHAT + 25.;

pub struct Desktop {
    engine: Engine,
    setup: Option<setup::Setup>,
    desk: Desk,
    hub: activity::Hub,
    panels: panels::Panels,
    market: market::Market,
    files: artifacts::Files,
    usage: usage::Monitor,
    mini: Option<mini::Restore>,
    recovery: recovery::Recovery,
    automation: automation::Automation,
    isolated: bool,
    review: review::Review,
    applying: Option<(u64, Receiver<Result<()>>)>,
    library: library::Library,
    open_logs: Vec<egui::Id>,
    agent_offset: usize,
    composer_top: Option<f32>,
    office: Office,
    agent_menu: Option<(crate::office::Pick, egui::Pos2)>,
    pane: Pane,
    side: bool,
    view: View,
    by_project: bool,
    search_focus: bool,
    settings: bool,
    team: bool,
    search: String,
    provider: Option<Provider>,
    history: transcript::History,
    last_active: Option<u64>,
    approval_open: bool,
    last_pending: usize,
    trace_name: Option<String>,
    filter: String,
    rename: Option<Rename>,
    new: bool,
    path: String,
    role: Role,
    picker: Option<Picker>,
    editor: Option<Editor>,
    import_path: String,
    drafts: HashMap<u64, Draft>,
    focus: bool,
    ime_disabled: bool,
    notice: Option<(String, Instant)>,
    models: Option<Receiver<Result<Vec<String>>>>,
    paths: Vec<String>,
    scanning: Option<Receiver<Vec<String>>>,
    scan_id: Option<u64>,
    screenshot: Option<PathBuf>,
    frames: u32,
}
fn background<T: Send + 'static>(
    ctx: &egui::Context,
    task: impl FnOnce() -> Result<T> + Send + 'static,
) -> Receiver<Result<T>> {
    let (tx, rx) = std::sync::mpsc::channel();
    let wake = ctx.clone();
    std::thread::spawn(move || {
        let _ = tx.send(task());
        wake.request_repaint();
    });
    rx
}
fn primary(text: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(text).color(Color32::WHITE).strong())
        .fill(PURPLE)
        .corner_radius(8.)
}
fn status_color(s: Option<&Status>) -> Color32 {
    match s {
        Some(Status::Waiting | Status::Blocked) => GOLD,
        Some(Status::Running) => ACCENT,
        Some(Status::Done) => GREEN,
        Some(Status::Failed) => RED,
        _ => MUTED,
    }
}
fn compact(path: &std::path::Path) -> String {
    if path.starts_with(store::default_dir().join("scratch"))
        && path.components().any(|c| c.as_os_str() == "checkout")
    {
        return "Worktree".into();
    }
    if (path.starts_with(store::default_dir().join("scratch")) && !path.ends_with("van-phong-AI"))
        || path.starts_with(store::default_dir().join("imported/scratch"))
    {
        return t!("No folder", "Không thư mục").into();
    }
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string()
}
impl Desktop {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        engine: Engine,
        screenshot: Option<PathBuf>,
    ) -> Result<Self> {
        cc.gl
            .as_deref()
            .context(t!("OpenGL 3.3 is needed", "Cần OpenGL 3.3"))?;
        Self::with_engine(&cc.egui_ctx, engine, screenshot)
    }

    fn with_engine(
        ctx: &egui::Context,
        mut engine: Engine,
        screenshot: Option<PathBuf>,
    ) -> Result<Self> {
        apply(ctx);
        engine.wake = Some(ctx.clone());
        let office = Office::unloaded();
        let role = engine.settings.roles[0].clone();
        let mut recovery = recovery::Recovery::default();
        let file = engine.store.dir.join("workspace.json");
        let mut view = View::Office;
        let mut drafts = HashMap::new();
        if file.exists() {
            match store::read::<recovery::State>(&file) {
                Ok(state) => {
                    view = state.view;
                    drafts = state.drafts;
                }
                Err(err) => {
                    recovery.damaged = true;
                    engine.errors.push(tf!(
                        "The draft could not be read · {err}. NyxOS will not overwrite this file.",
                        "Không thể đọc bản nháp · {err}. Đã ngưng ghi đè tệp này."
                    ));
                }
            }
        }
        recovery.view = Some(view);
        let interrupted = engine
            .sessions
            .iter()
            .any(|s| s.turns.iter().any(|t| t.interrupted));
        let mut automation = automation::Automation::default();
        if let Some(stamp) = crate::flows::Run::history(&engine).first() {
            match crate::flows::Run::restore(&engine, *stamp) {
                Ok(run) => automation.run = Some(run),
                Err(e) => engine.errors.push(e.to_string()),
            }
        }
        let setup = (screenshot.is_none()
            && engine.settings.setup_pending
            && engine.sessions.is_empty()
            && engine.errors.is_empty()
            && !engine.settings.imported_roster)
            .then(|| setup::Setup::new(true));
        Ok(Self {
            setup,
            desk: Desk::default(),
            hub: Default::default(),
            panels: Default::default(),
            market: Default::default(),
            files: Default::default(),
            usage: Default::default(),
            mini: None,
            recovery,
            automation,
            isolated: false,
            review: Default::default(),
            applying: None,
            library: Default::default(),
            engine,
            open_logs: vec![],
            agent_offset: 0,
            composer_top: None,
            office,
            agent_menu: None,
            pane: Pane::Chat,
            side: true,
            view,
            by_project: false,
            search_focus: false,
            settings: false,
            team: false,
            search: String::new(),
            provider: None,
            history: Default::default(),
            last_active: None,
            approval_open: false,
            last_pending: 0,
            trace_name: None,
            filter: String::new(),
            rename: None,
            new: false,
            path: String::new(),
            role,
            picker: None,
            editor: None,
            import_path: String::new(),
            drafts,
            focus: true,
            ime_disabled: false,
            notice: interrupted.then(|| {
                (
                    t!(
                        "Some turns were interrupted · Ctrl+J → Recovery",
                        "Có lượt bị gián đoạn · Ctrl+J → Khôi phục"
                    )
                    .into(),
                    Instant::now(),
                )
            }),
            models: None,
            paths: vec![],
            scanning: None,
            scan_id: None,
            screenshot,
            frames: 0,
        })
    }
    fn note(&mut self, message: impl Into<String>) {
        self.notice = Some((message.into(), Instant::now()))
    }
    fn error(&mut self, e: anyhow::Error) {
        self.engine.errors.push(if e.is::<AccessIssue>() {
            e.to_string()
        } else {
            format!("{e:#}")
        })
    }
    fn select(&mut self, id: u64) {
        self.engine.select(id);
        self.open_pane(Pane::Chat);
    }
    fn open_pane(&mut self, pane: Pane) {
        self.desk.page = None;
        if self.view == View::Office {
            self.view = View::Expanded;
        }
        self.pane = pane;
        self.trace_name = None;
        self.filter.clear();
        self.focus = pane == Pane::Chat;
    }
    fn sidebar_visible(&self, ctx: &egui::Context) -> bool {
        self.side
            && (self.view != View::Split || ctx.screen_rect().width() >= MIN_SPLIT + MIN_SIDEBAR)
    }
    fn show_sidebar(&mut self, ctx: &egui::Context) {
        self.side = true;
        if !self.sidebar_visible(ctx) {
            self.view = View::Expanded;
        }
    }
    fn draft_key(&self) -> u64 {
        self.engine.settings.current.unwrap_or(0)
    }
    fn begin(&mut self, name: &str) {
        self.role = self
            .engine
            .settings
            .roles
            .iter()
            .find(|r| r.name == name)
            .unwrap_or(&self.engine.settings.roles[0])
            .clone();
        self.path = self
            .engine
            .selected()
            .map(|i| &self.engine.sessions[i].cwd)
            .filter(|p| compact(p) != t!("No folder", "Không thư mục"))
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        if name == "claude" {
            self.role.name = "claude".into();
            self.role.engine = Provider::Claude;
            self.role.model.clear();
            self.role.effort.clear()
        }
        self.isolated = false;
        self.new = true;
    }
    fn create(&mut self) -> Result<u64> {
        let path = (!self.path.trim().is_empty()).then(|| PathBuf::from(self.path.trim()));
        let id = self.engine.create_workspace(
            path.as_deref(),
            self.role.clone(),
            None,
            self.isolated && self.new,
        )?;
        if self.draft_key() == 0
            && let Some(draft) = self.drafts.remove(&0)
        {
            self.drafts.insert(id, draft);
            self.recovery.dirty = Some(Instant::now());
        }
        self.new = false;
        self.select(id);
        Ok(id)
    }
    fn send(&mut self) -> Result<()> {
        let key = self.draft_key();
        if self
            .drafts
            .get(&key)
            .is_none_or(|d| d.text.trim().is_empty() && d.files.is_empty())
        {
            return Ok(());
        }
        let id = if self.engine.selected().is_none() {
            self.role = self.engine.settings.roles[0].clone();
            self.path.clear();
            self.create()?
        } else {
            key
        };
        let d = self
            .drafts
            .get_mut(&id)
            .context(t!("The draft is missing", "Thiếu bản nháp"))?;
        self.engine
            .enqueue(id, d.text.trim().into(), d.files.clone())?;
        if let Some(i) = self.engine.index(id)
            && let Some(n) = self.engine.sessions[i].blocked()
            && let Some(issue) = self.engine.sessions[i].turns[n].access_issue()
        {
            self.note(tf!(
                "Queued · {} · Open Needs attention to continue",
                "Đã xếp hàng · {} · Mở Cần xử lý để tiếp tục",
                issue.label()
            ));
        }
        self.drafts.remove(&id);
        self.recovery.dirty = Some(Instant::now());
        self.open_pane(Pane::Chat);
        Ok(())
    }
    fn attach(&mut self, path: PathBuf) {
        let role = self
            .engine
            .selected()
            .map_or(&self.engine.settings.roles[0], |i| {
                &self.engine.sessions[i].role
            });
        if role.private || role.engine.is_api() {
            self.note(t!(
                "This agent only accepts text",
                "Agent này chỉ nhận văn bản"
            ));
            return;
        }
        match context::attach(&self.engine.store, &path) {
            Ok(file) => {
                let key = self.draft_key();
                let d = self.drafts.entry(key).or_default();
                if d.files.iter().any(|f| f.digest == file.digest) {
                    return;
                }
                if d.files.len() >= 10
                    || d.files.iter().map(|f| f.size).sum::<u64>() + file.size > 20 * 1024 * 1024
                {
                    self.note(t!(
                        "Up to 10 files, 20 MiB in total",
                        "Tối đa 10 tệp, tổng 20 MiB"
                    ));
                } else {
                    d.files.push(file);
                    self.recovery.dirty = Some(Instant::now());
                    self.focus = true;
                }
            }
            Err(e) => self.error(e),
        }
    }
    fn refresh(&mut self) {
        if self.models.is_none() {
            self.models = Some(self.engine.refresh_models());
        }
    }
    fn screenshot(&mut self, ctx: &egui::Context) {
        let Some(file) = &self.screenshot else { return };
        self.frames += 1;
        if self.frames == 6 {
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
        }
        if let Some(image) = ctx.input(|i| {
            i.events.iter().find_map(|e| {
                if let egui::Event::Screenshot { image, .. } = e {
                    Some(image.clone())
                } else {
                    None
                }
            })
        }) {
            let bytes: Vec<_> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
            image::save_buffer(
                file,
                &bytes,
                image.width() as u32,
                image.height() as u32,
                image::ColorType::Rgba8,
            )
            .expect("PNG");
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        ctx.request_repaint();
    }
}
// A Wayland compositor can reply to each cursor-area update with Ime::Disabled.
// egui-winit sends the area again on every nonempty input, including this reply.
fn filter_ime_repeats(events: &mut Vec<egui::Event>, disabled: &mut bool) {
    events.retain(|event| match event {
        egui::Event::Ime(egui::ImeEvent::Disabled) => !std::mem::replace(disabled, true),
        egui::Event::Ime(_) | egui::Event::WindowFocused(_) => {
            *disabled = false;
            true
        }
        _ => true,
    });
}

impl eframe::App for Desktop {
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        filter_ime_repeats(&mut input.events, &mut self.ime_disabled);
        shell::capture(ctx, input, &mut self.panels.keys);
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.engine.tick();
        self.usage_tick();
        self.access_toast(ctx);
        self.panel_tick(ctx);
        self.check_patch();
        self.tick_schedule(ctx);
        if let Some(run) = &mut self.automation.run {
            if let Err(e) = run.advance(&mut self.engine) {
                run.stopped = true;
                let _ = run.save(&self.engine);
                self.error(e);
            } else if !run.stopped && !run.finished && run.capacity == 0 {
                // No worker will wake us while the entire group is waiting for RAM.
                ctx.request_repaint_after(std::time::Duration::from_secs(1));
            }
        }
        for (id, text) in self.engine.accepted.drain(..) {
            if let Some(d) = self.drafts.get_mut(&id)
                && d.text == text
            {
                d.text.clear();
                self.recovery.dirty = Some(Instant::now());
            }
        }
        if let Some(r) = self.models.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.models = None;
            match r {
                Ok(list) => {
                    self.engine.settings.model_list = list;
                    self.engine.save_config();
                    self.note(t!("Model updated", "Đã cập nhật model"));
                }
                Err(e) => self.error(e),
            }
        }
        if self.engine.pending.len() > self.last_pending {
            self.approval_open = true
        }
        self.last_pending = self.engine.pending.len();
        if self.setup.is_some() {
            if self.engine.pending.is_empty() {
                self.setup_ui(ctx);
                self.sync_workspace(ctx);
                if !self.engine.timers.is_empty() {
                    ctx.request_repaint_after(std::time::Duration::from_secs(1));
                }
                return;
            }
            self.setup = None;
            self.approval_open = true;
        }
        if ctx.input_mut(|i| {
            i.consume_shortcut(&KeyboardShortcut::new(
                Modifiers::CTRL | Modifiers::SHIFT,
                Key::M,
            ))
        }) {
            self.toggle_mini(ctx);
        }
        if self.mini.is_some() {
            self.mini_ui(ctx);
            if !self.engine.timers.is_empty() {
                ctx.request_repaint_after(std::time::Duration::from_secs(1));
            }
            return;
        }
        self.file_shortcuts(ctx);
        if self.desk.page != Some(Page::Files)
            && self.panels.tool != Some(panels::Tool::Preview)
            && !self.files.root.as_os_str().is_empty()
        {
            self.files = Default::default();
        }
        if ctx.input_mut(|i| {
            i.consume_shortcut(&KeyboardShortcut::new(
                Modifiers::CTRL | Modifiers::SHIFT,
                Key::F,
            ))
        }) {
            self.desk.page = Some(Page::Search);
            self.library.focus = true;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::K)) {
            self.desk.page = None;
            self.show_sidebar(ctx);
            self.search_focus = true;
            self.focus = false;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::J)) {
            self.desk.page = if self.desk.page.is_some() {
                None
            } else {
                Some(Page::Board)
            };
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::B)) {
            if self.sidebar_visible(ctx) {
                self.side = false;
            } else {
                self.show_sidebar(ctx);
            }
        }
        if ctx.input_mut(|i| {
            i.consume_shortcut(&KeyboardShortcut::new(
                Modifiers::CTRL | Modifiers::SHIFT,
                Key::O,
            ))
        }) {
            self.begin(DIRECT)
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F11)) {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!window::fullscreen(ctx)));
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            if ctx.memory(|m| m.any_popup_open()) {
                ctx.memory_mut(|m| m.close_popup());
            } else if self.agent_menu.is_some() {
                self.agent_menu = None;
            } else if self.picker.is_some() {
                self.picker = None;
            } else if self.editor.is_some() {
                self.editor = None;
            } else if self.new || self.settings || self.team || self.rename.is_some() {
                self.new = false;
                self.settings = false;
                self.team = false;
                self.rename = None;
            } else if self.approval_open && !self.engine.pending.is_empty() {
                self.approval_open = false;
            } else if self.desk.page.is_some() {
                self.desk.page = None;
            } else if !self.open_logs.is_empty() {
                self.open_logs.pop();
            } else if self.office.selected.is_some() && self.view != View::Expanded {
                self.office.selected = None;
                self.office.card = None;
            } else if ctx.memory(|m| m.had_focus_last_frame("search".into())) {
                self.search.clear();
                ctx.memory_mut(|m| m.surrender_focus("search".into()));
                self.focus = true;
            } else if window::fullscreen(ctx) {
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
            } else if self.panels.tool.take().is_some() {
                self.focus = true;
            } else if self.view != View::Office {
                self.view = View::Office;
            } else if self.office.following.is_some() {
                self.office.reset();
                self.office.auto_follow = false;
            } else {
                self.side = false;
            }
        }
        if self.rename.is_none()
            && ctx.input(|i| i.key_pressed(Key::F2))
            && let Some(i) = self.engine.selected()
        {
            self.rename = Some(Rename::new(i, &self.engine.sessions[i]))
        }
        for file in ctx.input(|i| i.raw.dropped_files.clone()) {
            if let Some(p) = file.path {
                self.attach(p)
            }
        }
        // Keyboard zoom can reduce the logical width below the native window minimum.
        if self.view == View::Split && ctx.screen_rect().width() < MIN_SPLIT {
            self.view = View::Expanded;
        }
        if self.desk.page.is_some() {
            self.workspace(ctx);
            self.overlays(ctx);
            return;
        }
        if self.sidebar_visible(ctx) {
            self.sidebar(ctx);
        }
        self.header(ctx);
        self.agent_strip(ctx);
        self.tool_panel(ctx);
        self.composer_top = None;
        // A layout change can free the sidebar space on the following frame.
        let split =
            self.view == View::Split && ctx.available_rect().width() >= MIN_OFFICE + MIN_CHAT;
        if split {
            egui::SidePanel::right("conversation")
                .default_width(495.)
                .width_range(MIN_CHAT..=(ctx.available_rect().width() - MIN_OFFICE))
                .frame(egui::Frame::NONE.fill(BG))
                .show(ctx, |ui| {
                    let edge = ui.max_rect().left_center();
                    let grip = egui::Rect::from_center_size(
                        edge + egui::vec2(2., 0.),
                        egui::vec2(3., 36.),
                    );
                    ui.painter().rect_filled(grip, 2., MUTED);
                    self.conversation(ui);
                });
        }
        let bounds = ctx.available_rect();
        let dashboard = self.view == View::Office || split;
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BG))
            .show(ctx, |ui| {
                if !dashboard {
                    self.conversation(ui);
                    return;
                }
                if ctx.input(|i| i.viewport().minimized == Some(true))
                    || !ui.is_rect_visible(ui.max_rect())
                {
                    return;
                }
                if let Some(gl) = frame.gl()
                    && let Err(e) = self.office.prepare(gl)
                {
                    self.view = View::Expanded;
                    self.engine.errors.push(e);
                    return;
                }
                let bottom = if split {
                    0.
                } else {
                    ctx.memory(|m| m.area_rect(egui::Id::new("composer-panel")))
                        .map_or(142., |r| r.height() + 18.)
                };
                self.office_ui(ui, bottom);
            });
        let camera = dashboard.then(|| self.controls(ctx, bounds));
        if dashboard && !split {
            self.composer(ctx, bounds);
        }
        let mut log_bounds = bounds;
        if !split && let Some(y) = self.composer_top {
            log_bounds.max.y = y;
        }
        self.agent_windows(ctx, log_bounds, camera);
        if dashboard {
            self.agent_menu_ui(ctx);
        } else {
            self.agent_menu = None;
        }
        self.overlays(ctx);
    }
    fn on_exit(&mut self, gl: Option<&glow::Context>) {
        if self.recovery.dirty.is_some() {
            self.persist();
        }
        if let Some(gl) = gl {
            self.office.destroy(gl)
        }
    }
}
impl Desktop {
    fn overlays(&mut self, ctx: &egui::Context) {
        if self.models.is_some() || self.scanning.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
        } else if !self.engine.timers.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
        if self.notice.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
        window::resize_handles(ctx);
        self.dialogs(ctx);
        self.sync_workspace(ctx);
        self.screenshot(ctx);
    }
}

#[cfg(test)]
mod input_tests {
    use super::*;
    use egui::{Event, ImeEvent};

    #[test]
    fn repeated_ime_disable_stops_but_vietnamese_composition_survives() {
        let mut disabled = false;
        let off = Event::Ime(ImeEvent::Disabled);
        let mut events = vec![off.clone(), off.clone()];
        filter_ime_repeats(&mut events, &mut disabled);
        assert_eq!(events.as_slice(), std::slice::from_ref(&off));
        filter_ime_repeats(&mut events, &mut disabled);
        assert!(events.is_empty());

        let ctx = egui::Context::default();
        let mut text = String::new();
        for mut events in [
            vec![],
            vec![off.clone(), Event::Ime(ImeEvent::Enabled)],
            vec![Event::Ime(ImeEvent::Preedit("Tie".into()))],
            vec![Event::Ime(ImeEvent::Commit("Tiếng".into())), off.clone()],
            vec![off, Event::Text(" Việt".into())],
        ] {
            filter_ime_repeats(&mut events, &mut disabled);
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.text_edit_multiline(&mut text).request_focus();
                });
            });
        }
        assert_eq!(text, "Tiếng Việt");
    }
}
