use super::*;
use std::collections::BTreeMap;
pub(super) fn folded(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| {
            for (set, r) in [
                ("àáảãạâầấẩẫậăằắẳẵặ", 'a'),
                ("èéẻẽẹêềếểễệ", 'e'),
                ("ìíỉĩị", 'i'),
                ("òóỏõọôồốổỗộơờớởỡợ", 'o'),
                ("ùúủũụưừứửữự", 'u'),
                ("ỳýỷỹỵ", 'y'),
                ("đ", 'd'),
            ] {
                if set.contains(c) {
                    return r;
                }
            }
            c
        })
        .collect()
}
use chrono::{DateTime, Local, NaiveDate};
use egui::{Align2, FontId, Rect, vec2};

pub(super) fn navigation(
    ui: &mut egui::Ui,
    icon: Icon,
    name: &str,
    key: &str,
    selected: bool,
) -> bool {
    let (id, rect) = ui.allocate_space(vec2(ui.available_width(), 37.));
    let response = icons::clickable(ui, rect, id, name);
    let highlight = response.hovered() || response.has_focus();
    let color = if selected {
        ACCENT
    } else if highlight {
        TEXT
    } else {
        SECONDARY
    };
    let p = ui.painter();
    if selected || highlight {
        p.rect_filled(rect, 9., if selected { SELECTED } else { HOVER });
    }
    icon.paint(ui, rect.left_center() + vec2(19., 0.), 18., color);
    p.text(
        rect.left_center() + vec2(39., 0.),
        Align2::LEFT_CENTER,
        name,
        bold(14.),
        color,
    );
    p.text(
        rect.right_center() - vec2(10., 0.),
        Align2::RIGHT_CENTER,
        key,
        FontId::proportional(12.),
        MUTED,
    );
    response.clicked()
}
fn group_title(s: &Session, today: NaiveDate) -> &'static str {
    if s.pinned {
        return t!("Pinned", "Đã ghim");
    }
    let Some(date) = DateTime::from_timestamp_millis(s.updated) else {
        return t!("Earlier", "Trước đó");
    };
    match (today - date.with_timezone(&Local).date_naive()).num_days() {
        ..=0 => t!("Today", "Hôm nay"),
        1 => t!("Yesterday", "Hôm qua"),
        2..=6 => t!("Last 7 days", "7 ngày qua"),
        7..=29 => t!("Last 30 days", "30 ngày qua"),
        _ => t!("Earlier", "Trước đó"),
    }
}
impl Desktop {
    pub(super) fn sidebar(&mut self, root: &mut egui::Ui) {
        let ctx = &root.ctx().clone();
        let max_width = if self.view == View::Split {
            (ctx.content_rect().width() - MIN_SPLIT).min(345.)
        } else {
            345.
        };
        egui::Panel::left("sessions")
            .default_size(278.)
            .size_range(MIN_SIDEBAR..=max_width)
            .frame(egui::Frame::NONE.fill(PANEL).inner_margin(12))
            .show(root, |ui| {
                ui.spacing_mut().item_spacing.y = 3.;
                window::title_bar(ui);
                ui.horizontal(|ui| {
                    window::controls(ui);
                    ui.add_space(5.);
                    icons::logo(ui, 24.);
                    ui.add(
                        egui::Label::new(RichText::new("NyxOS").font(bold(17.)).color(TEXT))
                            .selectable(false),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if Icon::Panel
                            .button(
                                ui,
                                t!("Close sidebar  ·  Ctrl+B", "Thu thanh bên  ·  Ctrl+B"),
                                false,
                            )
                            .clicked()
                        {
                            self.side = false;
                        }
                    });
                });
                ui.add_space(10.);
                if navigation(
                    ui,
                    Icon::Compose,
                    t!("New session", "Phiên mới"),
                    "Ctrl+Shift+O",
                    false,
                ) {
                    self.begin(DIRECT)
                }
                self.search_bar(ui);
                ui.add_space(7.);
                if navigation(
                    ui,
                    Icon::Office,
                    t!("Office", "Văn phòng"),
                    "",
                    self.view == View::Office,
                ) {
                    self.view = View::Office;
                }
                if navigation(
                    ui,
                    Icon::Activity,
                    t!("Activity", "Hoạt động"),
                    "",
                    self.view != View::Office && self.pane == Pane::Trace,
                ) {
                    self.open_pane(Pane::Trace);
                }
                if navigation(ui, Icon::Labels, t!("Manage", "Điều hành"), "Ctrl+J", false) {
                    self.desk.page = Some(Page::Board);
                }
                ui.add_space(8.);
                ui.horizontal(|ui| {
                    ui.add_space(3.);
                    ui.label(
                        RichText::new(if self.by_project {
                            t!("By project", "Theo dự án")
                        } else {
                            t!("Sessions", "Các phiên")
                        })
                        .font(bold(13.))
                        .color(MUTED),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 0.;
                        let label = if self.by_project {
                            t!("View by time", "Xem theo thời gian")
                        } else {
                            t!("Group by project", "Nhóm theo dự án")
                        };
                        let toggle = if self.by_project {
                            Icon::Clock
                        } else {
                            Icon::Folder
                        };
                        if toggle.button(ui, label, self.by_project).clicked() {
                            self.by_project = !self.by_project;
                        }
                        let filter = Icon::Filter.button(
                            ui,
                            t!("Filter by provider", "Lọc theo nhà cung cấp"),
                            self.provider.is_some(),
                        );
                        egui::Popup::from_toggle_button_response(&filter)
                            .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
                            .layout(egui::Layout::top_down_justified(egui::Align::Min))
                            .show(|ui| {
                                ui.vertical(|ui| {
                                    ui.set_min_width(120.);
                                    ui.selectable_value(
                                        &mut self.provider,
                                        None,
                                        t!("All", "Tất cả"),
                                    );
                                    for provider in Provider::BUILTINS {
                                        ui.selectable_value(
                                            &mut self.provider,
                                            Some(provider),
                                            provider.label(),
                                        );
                                    }
                                    for api in &self.engine.settings.apis {
                                        ui.selectable_value(
                                            &mut self.provider,
                                            Some(Provider::Api(api.id)),
                                            api.id.as_str(),
                                        );
                                    }
                                    for c in &self.engine.settings.connectors {
                                        ui.selectable_value(
                                            &mut self.provider,
                                            Some(Provider::Plugin(c.id)),
                                            c.id.as_str(),
                                        );
                                    }
                                });
                            });
                        if let Some(p) = self.provider {
                            ui.label(RichText::new(p.label()).size(12.).color(ACCENT));
                        }
                    });
                });
                let query = folded(self.search.trim());
                let mut rows: Vec<usize> = self
                    .engine
                    .sessions
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| self.provider.is_none_or(|p| p == s.role.engine))
                    .filter(|(_, s)| {
                        query.is_empty()
                            || folded(&format!(
                                "{} {} {}",
                                s.display(),
                                s.cwd.display(),
                                s.role.display_name()
                            ))
                            .contains(&query)
                    })
                    .map(|(i, _)| i)
                    .collect();
                rows.sort_by_key(|&i| {
                    let s = &self.engine.sessions[i];
                    std::cmp::Reverse((s.pinned, s.updated, s.id))
                });
                if ui.memory(|m| m.had_focus_last_frame(egui::Id::unique("search")))
                    && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter))
                    && let Some(&first) = rows.first()
                {
                    self.select(self.engine.sessions[first].id);
                }
                egui::ScrollArea::vertical()
                    .id_salt((
                        "session-list",
                        self.by_project,
                        self.provider.as_ref().map(Provider::label),
                        &query,
                    ))
                    .auto_shrink([false, false])
                    .max_height((ui.available_height() - 93.).max(80.))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 1.;
                        if rows.is_empty() {
                            ui.add_space(9.);
                            ui.colored_label(
                                MUTED,
                                if self.engine.sessions.is_empty() {
                                    t!(
                                        "New sessions will appear here.",
                                        "Các phiên mới sẽ xuất hiện ở đây."
                                    )
                                } else {
                                    t!("No matching sessions.", "Không tìm thấy phiên phù hợp.")
                                },
                            );
                            if (!query.is_empty() || self.provider.is_some())
                                && ui.link(t!("Clear filters", "Xóa bộ lọc")).clicked()
                            {
                                self.provider = None;
                                self.search.clear();
                            }
                        } else if self.by_project {
                            self.project_groups(ui, rows);
                        } else {
                            let today = Local::now().date_naive();
                            let mut last = "";
                            for i in rows {
                                let title = group_title(&self.engine.sessions[i], today);
                                if last != title {
                                    ui.add_space(7.);
                                    ui.horizontal(|ui| {
                                        ui.add_space(3.);
                                        if title == t!("Pinned", "Đã ghim") {
                                            let (r, _) = ui.allocate_exact_size(
                                                vec2(13., 16.),
                                                egui::Sense::hover(),
                                            );
                                            Icon::Pin.paint(ui, r.center(), 14., MUTED);
                                        }
                                        ui.label(RichText::new(title).size(12.5).color(MUTED));
                                    });
                                    last = title;
                                }
                                self.session_row(ui, i);
                            }
                        }
                    });
                ui.separator();
                if navigation(
                    ui,
                    Icon::Team,
                    t!("AI team", "Đội ngũ AI"),
                    &self
                        .engine
                        .settings
                        .roles
                        .iter()
                        .filter(|r| r.name != DIRECT)
                        .count()
                        .to_string(),
                    false,
                ) {
                    self.team = true
                }
                ui.horizontal(|ui| {
                    if Icon::Settings
                        .button(ui, t!("Settings", "Cài đặt"), false)
                        .clicked()
                    {
                        self.settings = true;
                    }
                    if ui
                        .add(egui::Button::new(t!("Settings", "Cài đặt")).frame(false))
                        .clicked()
                    {
                        self.settings = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if Icon::Chart
                            .button(
                                ui,
                                t!("Metrics", "Đo lường"),
                                self.view != View::Office && self.pane == Pane::Stats,
                            )
                            .clicked()
                        {
                            self.open_pane(Pane::Stats);
                        }
                    });
                });
            });
    }

    fn search_bar(&mut self, ui: &mut egui::Ui) {
        let focused = ui.memory(|m| m.has_focus(egui::Id::unique("search")));
        egui::Frame::NONE
            .fill(BG)
            .stroke(egui::Stroke::new(1f32, if focused { ACCENT } else { LINE }))
            .inner_margin(egui::Margin::symmetric(9, 3))
            .corner_radius(10.)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(17., 32.), egui::Sense::hover());
                    Icon::Search.paint(ui, rect.center(), 17., MUTED);
                    let empty = self.search.is_empty();
                    let w = ui.available_width() - if empty { 54. } else { 50. };
                    if self.search_focus {
                        ui.memory_mut(|m| m.request_focus(egui::Id::unique("search")));
                        self.search_focus = false;
                    }
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .id(egui::Id::unique("search"))
                            .desired_width(w + 8.)
                            .font(egui::TextStyle::Button)
                            .hint_text(
                                RichText::new(t!("Find a session…", "Tìm phiên…"))
                                    .text_style(egui::TextStyle::Button),
                            )
                            .align(egui::Align2::LEFT_CENTER)
                            .min_size(vec2(0., 32.))
                            .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(4, 2))),
                    );

                    if empty {
                        ui.label(RichText::new("Ctrl+K").size(12.).color(MUTED));
                    } else if Icon::Close
                        .button(ui, t!("Clear search", "Xóa tìm kiếm"), false)
                        .clicked()
                    {
                        self.search.clear();
                        edit.request_focus();
                    }
                });
            });
    }
    fn project_groups(&mut self, ui: &mut egui::Ui, rows: Vec<usize>) {
        let mut groups: BTreeMap<PathBuf, Vec<usize>> = BTreeMap::new();
        let mut order = Vec::new();
        for index in rows {
            let path = &self.engine.sessions[index].cwd;
            let dir = if compact(path) == t!("No folder", "Không thư mục") {
                PathBuf::new()
            } else {
                path.clone()
            };
            let indices = groups.entry(dir.clone()).or_default();
            if indices.is_empty() {
                order.push(dir);
            }
            indices.push(index);
        }
        for dir in order {
            let title = if dir.as_os_str().is_empty() {
                t!("No folder", "Không thư mục").to_owned()
            } else {
                compact(&dir)
            };
            let indices = &groups[&dir];
            let max_chars = ((ui.available_width() - 68.) / 8.) as usize;
            egui::CollapsingHeader::new(
                RichText::new(format!(
                    "{}  ·  {}",
                    context::truncate(&title, max_chars),
                    indices.len()
                ))
                .font(bold(13.))
                .color(ACCENT),
            )
            .id_salt((&dir, self.search.is_empty()))
            .default_open(true)
            .show(ui, |ui| {
                if ui
                    .small_button(t!("+  New session here", "+  Phiên tại đây"))
                    .clicked()
                {
                    self.begin(DIRECT);
                    self.path = dir.display().to_string();
                }
                for &i in indices {
                    self.session_row(ui, i);
                }
            })
            .header_response
            .on_hover_text(dir.display().to_string());
        }
    }
    fn session_row(&mut self, ui: &mut egui::Ui, i: usize) {
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), 35.));
        if !ui.is_rect_visible(rect) {
            return;
        }
        let session = &self.engine.sessions[i];
        let id = session.id;
        let title = session.display();
        let selected = self.engine.settings.current == Some(id);
        let button = Rect::from_min_max(rect.right_top() - vec2(32., 0.), rect.max);
        let main = Rect::from_min_max(rect.min, button.left_bottom());
        let row = icons::clickable(ui, main, ui.make_persistent_id(("row", id)), title);
        let more = icons::clickable(
            ui,
            button,
            ui.make_persistent_id(("more", id)),
            t!("Session options", "Tùy chọn phiên"),
        );
        let menu = ui.make_persistent_id(("options", id));
        if row.secondary_clicked() || more.clicked() {
            egui::Popup::toggle_id(ui.ctx(), menu);
        }
        let over = row.hovered()
            || row.has_focus()
            || more.hovered()
            || more.has_focus()
            || egui::Popup::is_id_open(ui.ctx(), menu);
        if selected || over {
            ui.painter()
                .rect_filled(rect, 8., if selected { SELECTED } else { HOVER });
        }
        let tint = if selected { TEXT } else { SECONDARY };
        let mut text = main.shrink2(vec2(11., 0.));
        text.max.x = if over || selected {
            button.left() - 2.
        } else {
            rect.right() - 10.
        };
        if matches!(
            session.status(),
            Some(
                Status::Running
                    | Status::Waiting
                    | Status::Failed
                    | Status::Blocked
                    | Status::Queued
            )
        ) {
            ui.painter().circle_filled(
                text.left_center() + vec2(4., 0.),
                3.5,
                status_color(session.status()),
            );
            text.min.x += 15.;
        } else if self.by_project && session.pinned {
            Icon::Pin.paint(ui, text.left_center() + vec2(6., 0.), 14., ACCENT);
            text.min.x += 18.;
        }
        icons::text_line(
            ui,
            text,
            title,
            if selected {
                bold(14.)
            } else {
                FontId::proportional(14.)
            },
            tint,
        );
        if over || selected {
            Icon::More.paint(
                ui,
                button.center(),
                18.,
                if more.hovered() { TEXT } else { MUTED },
            );
        }
        let clicked = row
            .on_hover_text(format!(
                "{}\n{} · {} · {}\n{}",
                title,
                session.role.engine.label(),
                dialogs::role_label(&session.role),
                session.status_label(t!("Ready", "Sẵn sàng")),
                session.cwd.display()
            ))
            .clicked();
        egui::Popup::from_response(&more)
            .id(menu)
            .open_memory(None)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
            .layout(egui::Layout::top_down_justified(egui::Align::Min))
            .show(|ui| {
                ui.set_min_width(124.);
                let s = &mut self.engine.sessions[i];
                if ui.button(t!("Rename      F2", "Đổi tên      F2")).clicked() {
                    self.rename = Some(Rename::new(i, s));
                }
                if ui
                    .button(if s.pinned {
                        t!("Unpin", "Bỏ ghim")
                    } else {
                        t!("Pin session", "Ghim phiên")
                    })
                    .clicked()
                {
                    s.pinned = !s.pinned;
                    self.engine.save(i);
                }
            });
        if clicked {
            self.select(id);
        }
    }
}
