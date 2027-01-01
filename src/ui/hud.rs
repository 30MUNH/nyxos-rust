use super::*;
use chrono::{Local, Timelike};
use egui::{Align2, Rect, vec2};

impl Desktop {
    pub(super) fn agent_menu_ui(&mut self, ctx: &egui::Context) {
        let Some((pick, pos)) = self.agent_menu.take() else {
            return;
        };
        let mut close = false;
        let name = &pick.name;
        let id = pick.session.or_else(|| {
            self.engine
                .sessions
                .iter()
                .filter(|s| s.role.name == *name)
                .max_by_key(|s| s.updated)
                .map(|s| s.id)
        });
        let popup = egui::Area::new(egui::Id::unique("agent-actions"))
            .fixed_pos(pos)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style())
                    .inner_margin(12)
                    .show(ui, |ui| {
                        ui.set_min_width(182.);
                        ui.label(RichText::new(name).font(bold(15.)).color(ACCENT));
                        ui.separator();
                        if ui.button(t!("Assign new work", "Giao việc mới")).clicked() {
                            self.begin(name);
                            close = true;
                        }
                        if let Some(id) = id {
                            if ui
                                .button(tf!("Open session #{id}", "Mở phiên #{id}"))
                                .clicked()
                            {
                                self.select(id);
                                close = true;
                            }
                            if ui.button(t!("Execution log", "Nhật ký thực thi")).clicked() {
                                self.engine.select(id);
                                self.open_pane(Pane::Trace);
                                close = true;
                            }
                            if self.engine.pending.iter().any(|p| p.session == id)
                                && ui
                                    .button(t!("View approval request", "Xem yêu cầu duyệt"))
                                    .clicked()
                            {
                                self.approval_open = true;
                                close = true;
                            }
                        }
                        if ui
                            .button(t!("Follow in the office", "Theo dõi trong phòng"))
                            .clicked()
                        {
                            self.office.following = Some(crate::office::Target {
                                name: name.clone(),
                                session: pick.session,
                            });
                            self.office.auto_follow = false;
                            close = true;
                        }
                        if let Some(role) =
                            self.engine.settings.roles.iter().find(|r| r.name == *name)
                            && !role.private
                            && ui.button(t!("Configure agent", "Cấu hình agent")).clicked()
                        {
                            self.editor = Some(Editor {
                                role: role.clone(),
                                session: None,
                                new: false,
                            });
                            close = true;
                        }
                    });
            });
        if !close && !popup.response.clicked_elsewhere() {
            self.agent_menu = Some((pick, pos));
        }
    }
    pub(super) fn status_summary(&mut self, ui: &mut egui::Ui) {
        let today = Local::now().date_naive();
        let done = self
            .engine
            .sessions
            .iter()
            .flat_map(|s| &s.turns)
            .filter(|t| {
                t.status == Status::Done
                    && chrono::DateTime::from_timestamp_millis(t.at)
                        .is_some_and(|at| at.with_timezone(&Local).date_naive() == today)
            })
            .count();
        let running = self
            .engine
            .sessions
            .iter()
            .filter(|s| s.status() == Some(&Status::Running))
            .count();
        for (n, label, color) in [
            (running, t!("working", "đang làm"), ACCENT),
            (
                self.engine.pending.len(),
                t!("need approval", "chờ duyệt"),
                GOLD,
            ),
            (done, t!("done today", "xong hôm nay"), GREEN),
        ] {
            let (rect, _) = ui.allocate_exact_size(vec2(9., 15.), egui::Sense::hover());
            ui.painter().circle_filled(rect.center(), 3., color);
            ui.label(
                RichText::new(format!("{n} {label}"))
                    .size(13.)
                    .color(SECONDARY),
            );
            ui.add_space(10.);
        }
    }

    pub(super) fn controls(&mut self, ctx: &egui::Context, rect: Rect) -> Rect {
        egui::Area::new(egui::Id::unique("camera-controls"))
            .pivot(Align2::RIGHT_TOP)
            .fixed_pos(rect.right_top() + vec2(-14., 14.))
            .movable(false)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(24, 24, 32, 240))
                    .inner_margin(4)
                    .corner_radius(12.)
                    .stroke(egui::Stroke::new(1f32, LINE))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.;
                            if Icon::Left.button(ui, t!("Previous room", "Phòng trước"), false).clicked() {
                                self.office.step(true)
                            }
                            if Icon::Home
                                .button(ui, t!("Overview  ·  Home or 0", "Toàn cảnh  ·  Home hoặc 0"), false)
                                .clicked()
                            {
                                self.office.reset()
                            }
                            if Icon::Right.button(ui, t!("Next room", "Phòng sau"), false).clicked() {
                                self.office.step(false)
                            }
                            ui.separator();
                            if Icon::Target
                                .button(ui, t!("Follow working agents automatically · Space to view the selected agent", "Tự theo dõi agent đang làm việc · Space để xem agent đã chọn"), self.office.auto_follow)
                                .clicked()
                            {
                                self.office.auto_follow = !self.office.auto_follow;
                                self.office.following = None;
                                self.office.selected = None;
                                self.last_active = None;
                            }
                            if Icon::Filter
                                .button(
                                    ui,
                                    t!("Follow only the selected session", "Chỉ theo dõi phiên đang chọn"),
                                    self.office.current_only,
                                )
                                .clicked()
                            {
                                self.office.current_only = !self.office.current_only;
                                self.office.selected=None;
                                self.office.following=None;
                                self.last_active=None;
                            }
                            if Icon::Labels
                                .button(
                                    ui,
                                    t!("Room and agent labels · Double-click for a closer view · Right-click to assign work", "Nhãn phòng và agent · Nhấp đúp để xem gần · Chuột phải để giao việc"),
                                    self.office.labels,
                                )
                                .clicked()
                            {
                                self.office.labels = !self.office.labels;
                            }
                            ui.separator();
                            let light = &mut self.engine.settings.lighting;
                            let (icon, label) = match light {
                                Lighting::Auto if (6..18).contains(&Local::now().hour()) => {
                                    (Icon::Sun, t!("Automatic · Day", "Tự động · Ban ngày"))
                                }
                                Lighting::Auto => (Icon::Moon, t!("Automatic · Night", "Tự động · Ban đêm")),
                                Lighting::Day => (Icon::Sun, t!("Day", "Ban ngày")),
                                Lighting::Night => (Icon::Moon, t!("Night", "Ban đêm")),
                            };
                            if icon
                                .button(ui, &tf!("Change lighting · {label}", "Đổi ánh sáng · {label}"), false)
                                .clicked()
                            {
                                *light = match *light {
                                    Lighting::Auto => Lighting::Day,
                                    Lighting::Day => Lighting::Night,
                                    Lighting::Night => Lighting::Auto,
                                };
                                self.engine.save_config();
                            }
                        });
                    });
            })
            .response
            .rect
    }
}
