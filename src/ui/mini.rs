use super::*;
pub(super) struct Restore {
    size: egui::Vec2,
    full: bool,
    maximized: bool,
}
impl Desktop {
    pub(super) fn toggle_mini(&mut self, ctx: &egui::Context) {
        use egui::{WindowLevel, vec2};
        if let Some(old) = self.mini.take() {
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::Normal));
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(vec2(830., 580.)));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(old.size));
            if old.maximized {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
            }
            if old.full {
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
            }
        } else {
            self.mini = Some(Restore {
                size: ctx.content_rect().size(),
                full: window::fullscreen(ctx),
                maximized: ctx.input(|i| i.viewport().maximized.unwrap_or(false)),
            });
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
            ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(vec2(348., 160.)));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(420., 224.)));
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop));
        }
    }
    pub(super) fn mini_ui(&mut self, root: &mut egui::Ui) {
        let ctx = &root.ctx().clone();
        let mut restore = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        let mut open = None;
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BG).inner_margin(12))
            .show(root, |ui| {
                window::title_bar(ui);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("NyxOS").font(bold(16.)));
                    ui.small(tf!("{} running", "{} đang chạy", self.engine.timers.len()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        restore |= ui
                            .button(t!("Expand", "Mở rộng"))
                            .on_hover_text("Esc   ·   Ctrl+Shift+M")
                            .clicked();
                        if !self.engine.pending.is_empty()
                            && ui.add(primary(t!("Review", "Duyệt"))).clicked()
                        {
                            self.approval_open = true;
                            restore = true;
                        }
                    });
                });
                ui.separator();
                let mut rows = self
                    .engine
                    .sessions
                    .iter()
                    .filter(|s| {
                        s.active().is_some()
                            || Some(s.id) == self.engine.settings.current
                            || !s.turns.is_empty()
                    })
                    .collect::<Vec<_>>();
                rows.sort_by_key(|s| {
                    (
                        !s.attention(),
                        s.status() != Some(&Status::Waiting),
                        s.active().is_none(),
                        std::cmp::Reverse(s.updated),
                    )
                });
                if rows.is_empty() {
                    ui.colored_label(MUTED, t!("No sessions running", "Chưa có phiên đang chạy"));
                }
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for s in rows.iter().take(12) {
                        ui.push_id(s.id, |ui| {
                            ui.horizontal(|ui| {
                                let state = s.status_label(t!("New", "Mới"));
                                ui.colored_label(
                                    status_color(s.status()),
                                    if s.blocked().is_some() {
                                        format!("{} · {state}", s.role.engine.label())
                                    } else {
                                        format!("{} · {state}", s.role.name)
                                    },
                                );
                                if let Some(timer) = self.engine.timers.get(&s.id) {
                                    ui.small(format!("{}s", timer.elapsed().as_secs()));
                                }
                            });
                            let line = s
                                .active()
                                .and_then(|n| s.turns[n].entries.last())
                                .map_or(s.display(), |e| &e.text);
                            if ui
                                .add(
                                    egui::Button::new(context::truncate(line, 130))
                                        .truncate()
                                        .frame(false),
                                )
                                .on_hover_text(t!("Open conversation", "Mở hội thoại"))
                                .clicked()
                            {
                                open = Some(s.id);
                            }
                            ui.separator();
                        });
                    }
                });
            });
        if let Some(id) = open {
            self.select(id);
            restore = true;
        }
        if restore {
            self.toggle_mini(ctx);
        }
        window::resize_handles(ctx);
        self.sync_workspace(ctx);
    }
}
