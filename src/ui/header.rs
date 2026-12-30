use super::*;
use chrono::Local;
use egui::{Align, Align2, Layout, Rect, Sense, Stroke, StrokeKind, WidgetInfo, WidgetType, vec2};

impl Desktop {
    pub(super) fn header(&mut self, ctx: &egui::Context) {
        let show_controls = ctx.available_rect().left() == ctx.screen_rect().left();
        egui::TopBottomPanel::top("workspace")
            .frame(
                egui::Frame::NONE
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(
                        if show_controls { 12 } else { 16 },
                        10,
                    )),
            )
            .exact_height(window::HEIGHT)
            .show(ctx, |ui| {
                window::title_bar(ui);
                ui.style_mut().interaction.selectable_labels = false;
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.;
                    if show_controls {
                        window::controls(ui);
                        ui.add_space(5.);
                        let hint = if self.view == View::Split
                            && ctx.screen_rect().width() < MIN_SPLIT + MIN_SIDEBAR
                        {
                            t!(
                                "Open sidebar and leave split view  ·  Ctrl+B",
                                "Mở thanh bên và thoát chia đôi  ·  Ctrl+B"
                            )
                        } else {
                            t!("Open sidebar  ·  Ctrl+B", "Mở thanh bên  ·  Ctrl+B")
                        };
                        if Icon::Panel.button(ui, hint, false).clicked() {
                            self.show_sidebar(ctx);
                        }
                        if Icon::Compose
                            .button(
                                ui,
                                t!("New session  ·  Ctrl+Shift+O", "Phiên mới  ·  Ctrl+Shift+O"),
                                false,
                            )
                            .clicked()
                        {
                            self.begin(DIRECT);
                        }
                        if ui.available_width() > 540.
                            && Icon::Labels
                                .button(ui, t!("Manage  ·  Ctrl+J", "Điều hành  ·  Ctrl+J"), false)
                                .clicked()
                        {
                            self.desk.page = Some(Page::Board);
                        }
                        ui.add_space(6.);
                    }
                    let width = ui.available_width();
                    let wide = width >= 740.;
                    // At high UI zoom reserve the right edge for the explicit close action.
                    if width >= 345. || (self.view == View::Office && width >= 160.) {
                        self.view_switch(ui, wide);
                        ui.add_space(10.);
                    }
                    if self.view == View::Office && ui.available_width() >= 565. {
                        self.status_summary(ui);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        self.header_actions(ui, wide);
                    });
                });
            });
    }

    fn header_actions(&mut self, ui: &mut egui::Ui, wide: bool) {
        if self.view != View::Office {
            let label = if self.pane == Pane::Chat {
                t!("Close chat", "Đóng chat")
            } else {
                t!("Close panel", "Đóng bảng")
            };
            if close_button(ui, label, wide && self.open_logs.is_empty()) {
                self.view = View::Office;
                return;
            }
            ui.add_space(5.);
        }
        if ui.available_width() >= 32. {
            self.approvals_button(ui);
        }
        if ui.available_width() > 98. {
            self.tool_picker(ui);
        }
        let count = self
            .engine
            .sessions
            .iter()
            .filter(|s| s.attention())
            .count();
        if count > 0
            && ui.available_width() > 85.
            && ui
                .button(RichText::new(tf!("Handle {count}", "Xử lý {count}")).color(GOLD))
                .clicked()
        {
            self.desk.page = Some(Page::Activity);
        }
        if ui.available_width() > 104. {
            self.usage_button(ui);
        }
        if ui.available_width() > 168.
            && Icon::Pin
                .button(
                    ui,
                    t!("Mini window · Ctrl+Shift+M", "Cửa sổ Mini · Ctrl+Shift+M"),
                    false,
                )
                .clicked()
        {
            self.toggle_mini(ui.ctx());
        }
        if self.view == View::Office {
            self.office_session(ui);
        } else if ui.available_width() >= 32. {
            if self.pane == Pane::Chat {
                if Icon::Activity
                    .button(ui, t!("Session activity", "Hoạt động của phiên"), false)
                    .clicked()
                {
                    self.open_pane(Pane::Trace);
                }
                self.session_title(ui);
            } else if Icon::Chat
                .button(ui, t!("Back to chat", "Trở lại chat"), false)
                .clicked()
            {
                self.open_pane(Pane::Chat);
            }
        }
    }

    fn view_switch(&mut self, ui: &mut egui::Ui, wide: bool) {
        let pane = if self.view == View::Office {
            Pane::Chat
        } else {
            self.pane
        };
        let (icon, label, split_hint, expand_hint) = match pane {
            Pane::Chat => (
                Icon::Chat,
                "Chat",
                t!(
                    "Show the office and chat side by side",
                    "Xem văn phòng và chat cạnh nhau"
                ),
                t!("Show only chat", "Chỉ hiện chat"),
            ),
            Pane::Trace => (
                Icon::Activity,
                t!("Activity", "Hoạt động"),
                t!(
                    "Show activity beside the office",
                    "Xem hoạt động cạnh văn phòng"
                ),
                t!("Show only activity", "Chỉ hiện hoạt động"),
            ),
            Pane::Stats => (
                Icon::Chart,
                t!("Metrics", "Đo lường"),
                t!(
                    "Show metrics beside the office",
                    "Xem số liệu cạnh văn phòng"
                ),
                t!("Show only metrics", "Chỉ hiện số liệu"),
            ),
        };
        let tabs = [
            (
                View::Office,
                Icon::Office,
                t!("Office", "Văn phòng"),
                t!("Show only the office", "Chỉ hiện văn phòng"),
            ),
            (
                View::Split,
                Icon::Split,
                t!("Split", "Chia đôi"),
                split_hint,
            ),
            (View::Expanded, icon, label, expand_hint),
        ];
        let compact = ui.available_width() < 450.;
        egui::Frame::NONE
            .fill(PANEL)
            .corner_radius(10.)
            .inner_margin(2)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 1.;
                for (view, icon, label, hint) in tabs {
                    let enabled =
                        view != View::Split || ui.ctx().screen_rect().width() >= MIN_SPLIT;
                    if compact && !enabled {
                        continue;
                    }
                    let selected = self.view == view;
                    let response = ui
                        .add_enabled_ui(enabled, |ui| view_tab(ui, icon, label, selected, wide))
                        .inner;
                    if response
                        .on_hover_text(hint)
                        .on_disabled_hover_text(t!(
                            "Widen the window or zoom out to split",
                            "Mở rộng cửa sổ hoặc giảm thu phóng để chia đôi"
                        ))
                        .clicked()
                        && !selected
                    {
                        if self.view == View::Office {
                            self.open_pane(Pane::Chat);
                        }
                        self.view = view;
                    }
                }
            });
    }

    pub(super) fn approvals_button(&mut self, ui: &mut egui::Ui) {
        let waiting = self.engine.pending.len();
        let bell = Icon::Bell.button(
            ui,
            &tf!(
                "{waiting} requests need approval",
                "{waiting} yêu cầu chờ duyệt"
            ),
            self.approval_open && waiting > 0,
        );
        if waiting > 0 {
            ui.painter()
                .circle_filled(bell.rect.right_top() + vec2(-7., 6.), 4., GOLD);
        }
        if bell.clicked() {
            if waiting == 0 {
                self.note(t!("No requests need approval", "Chưa có yêu cầu chờ duyệt"));
            } else {
                self.approval_open = !self.approval_open;
            }
        }
    }

    fn session_title(&mut self, ui: &mut egui::Ui) {
        let width = ui.available_width();
        if width < 90. {
            return;
        }
        let (id, mut rect) = ui.allocate_space(vec2(width, 34.));
        // Leave a draggable strip beside long titles.
        rect.max.x -= if width < 180. { 32. } else { 56. };
        let current = self.engine.selected();
        let title = current
            .map(|i| self.engine.sessions[i].display())
            .unwrap_or(t!("New session", "Phiên mới"));
        let font = bold(if width < 180. { 14. } else { 16. });
        let title_rect = icons::text_line(ui, rect, title, font, TEXT);
        if let Some(i) = current
            && icons::clickable(ui, title_rect, id, title)
                .on_hover_text(tf!("{title}\nRename  ·  F2", "{title}\nĐổi tên  ·  F2"))
                .clicked()
        {
            self.rename = Some(Rename::new(i, &self.engine.sessions[i]));
        }
    }

    fn office_session(&mut self, ui: &mut egui::Ui) {
        if ui.available_width() < 130. {
            return;
        }
        if let Some(i) = self.engine.selected() {
            let title = self.engine.sessions[i].display();
            let width = (ui.available_width() - 56.).min(220.);
            let (id, rect) = ui.allocate_space(vec2(width, 32.));
            let response = icons::clickable(ui, rect, id, title);
            icons::text_line(
                ui,
                rect,
                title,
                bold(13.5),
                if response.hovered() {
                    ACCENT
                } else {
                    SECONDARY
                },
            );
            if response.on_hover_text(title).clicked() {
                self.open_pane(Pane::Chat);
            }
        } else {
            ui.add_space(10.);
            ui.label(
                RichText::new(Local::now().format("%H:%M").to_string())
                    .size(14.)
                    .color(MUTED),
            );
        }
    }
}

fn view_tab(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    selected: bool,
    wide: bool,
) -> egui::Response {
    let icon_width = if wide { 24. } else { 0. };
    let padding = if wide { 12. } else { 8. };
    let text = ui
        .painter()
        .layout_no_wrap(label.into(), bold(13.5), Color32::PLACEHOLDER);
    let width = text.size().x.ceil() + padding * 2. + icon_width;
    let (rect, response) = ui.allocate_exact_size(vec2(width, 32.), Sense::click());
    response.widget_info(|| {
        WidgetInfo::selected(
            WidgetType::SelectableLabel,
            ui.is_enabled(),
            selected,
            label,
        )
    });
    let color = if selected {
        ui.painter().rect_filled(rect, 8., SELECTED);
        ACCENT
    } else if response.hovered() {
        ui.painter().rect_filled(rect, 8., HOVER);
        TEXT
    } else {
        SECONDARY
    };
    if response.has_focus() {
        ui.painter()
            .rect_stroke(rect, 8., Stroke::new(1f32, ACCENT), StrokeKind::Inside);
    }
    let start = rect.left_center() + vec2(padding, 0.);
    if wide {
        icon.paint(ui, start + vec2(8., 0.), 17., color);
    }
    ui.painter()
        .galley(start + vec2(icon_width, -text.size().y / 2.), text, color);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn close_button(ui: &mut egui::Ui, label: &str, wide: bool) -> bool {
    let show_key = wide && !window::fullscreen(ui.ctx());
    let width = if show_key { 154. } else { 114. };
    let (id, rect) = ui.allocate_space(vec2(width, 34.));
    let response = icons::clickable(ui, rect, id, label);
    let painter = ui.painter();
    painter.rect_filled(rect, 9., if response.hovered() { HOVER } else { FIELD });
    if response.has_focus() {
        painter.rect_stroke(rect, 9., Stroke::new(1f32, ACCENT), StrokeKind::Inside);
    }
    let start = rect.left_center();
    Icon::Close.paint(ui, start + vec2(17., 0.), 19., TEXT);
    painter.text(
        start + vec2(32., 0.),
        Align2::LEFT_CENTER,
        label,
        bold(13.5),
        TEXT,
    );
    if show_key {
        let key = Rect::from_center_size(rect.right_center() - vec2(24., 0.), vec2(32., 20.));
        painter.rect_filled(key, 5., BG);
        painter.text(
            key.center(),
            Align2::CENTER_CENTER,
            "Esc",
            egui::FontId::proportional(12.),
            SECONDARY,
        );
    }
    response
        .on_hover_text(t!(
            "Back to the office, keeping this session's draft",
            "Về văn phòng và giữ bản nháp của phiên"
        ))
        .clicked()
}
