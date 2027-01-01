use super::*;
use crate::agents::AgentLog;
use egui::{Align, Align2, FontId, Layout, Rect, Stroke, StrokeKind, vec2};
use std::time::Duration;

const GAP: f32 = 12.;
const RECENT: Duration = Duration::from_secs(45);

fn key(log: &AgentLog) -> egui::Id {
    egui::Id::unique(("agent-log", log.session, log.turn, &log.remote))
}

fn clock(secs: u64) -> String {
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

impl Desktop {
    pub(super) fn agent_strip(&mut self, root: &mut egui::Ui) {
        let ctx = &root.ctx().clone();
        let logs = &mut self.engine.agents.logs;
        // Leave an opened result in place, including when a short job finishes
        // between two frames. Hide idle UI entirely once the last result ages out.
        logs.retain(|log| {
            if let Some(ended) = log.ended
                && !self.open_logs.contains(&key(log))
            {
                let left = RECENT.saturating_sub(ended.elapsed());
                if left.is_zero() {
                    return false;
                }
                ctx.request_repaint_after(left);
            }
            true
        });
        if logs.is_empty() {
            self.agent_offset = 0;
            return;
        }
        egui::Panel::top("agent-strip")
            .exact_size(50.)
            .frame(
                egui::Frame::NONE
                    .fill(PANEL)
                    .inner_margin(egui::Margin::symmetric(16, 8)),
            )
            .show(root, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.;
                    if ui.available_width() >= 610.
                        || (logs.len() == 1 && ui.available_width() >= 400.)
                    {
                        let (rect, _) =
                            ui.allocate_exact_size(vec2(18., 24.), egui::Sense::hover());
                        Icon::Team.paint(ui, rect.center(), 18., SECONDARY);
                        ui.label(
                            RichText::new(tf!("Child agents ({})", "Agent con ({})", logs.len()))
                                .font(bold(13.))
                                .color(SECONDARY),
                        );
                        ui.add_space(4.);
                    }
                    let paged = logs.len() as f32 * 204. > ui.available_width();
                    let space = ui.available_width() - if paged { 80. } else { 0. };
                    let slots = ((space / 204.).floor() as usize).clamp(1, logs.len());
                    self.agent_offset = self.agent_offset.min(logs.len() - slots);
                    if paged
                        && ui
                            .add_enabled_ui(self.agent_offset > 0, |ui| {
                                Icon::Left.button(ui, t!("Previous agent", "Agent trước"), false)
                            })
                            .inner
                            .clicked()
                    {
                        self.agent_offset = self.agent_offset.saturating_sub(slots);
                    }
                    let width = (space / slots as f32 - 8.).clamp(108., 231.);
                    for (i, log) in logs.iter().enumerate().skip(self.agent_offset).take(slots) {
                        let id = key(log);
                        let selected = self.open_logs.contains(&id);
                        let duplicate = logs
                            .iter()
                            .any(|other| other.name == log.name && key(other) != id);
                        let label = if duplicate {
                            format!("{} · {}", i + 1, log.name)
                        } else {
                            log.name.clone()
                        };
                        if bubble(ui, log, &label, selected, width) {
                            if selected {
                                self.open_logs.retain(|&k| k != id);
                            } else {
                                self.open_logs.push(id);
                            }
                        }
                    }
                    if paged
                        && ui
                            .add_enabled_ui(self.agent_offset + slots < logs.len(), |ui| {
                                Icon::Right.button(ui, t!("Next agent", "Agent tiếp theo"), false)
                            })
                            .inner
                            .clicked()
                    {
                        self.agent_offset = (self.agent_offset + slots).min(logs.len() - slots);
                    }
                });
            });
    }

    pub(super) fn agent_windows(
        &mut self,
        ctx: &egui::Context,
        mut bounds: Rect,
        camera: Option<Rect>,
    ) {
        if self.open_logs.is_empty() {
            return;
        }
        let columns = ((bounds.width() - GAP) / 288.).floor().max(1.) as usize;
        if self.open_logs.len() > columns {
            self.open_logs.drain(..self.open_logs.len() - columns);
            ctx.request_repaint();
        }
        let count = self.open_logs.len() as f32;
        let width = ((bounds.width() - GAP) / count - GAP).min(404.);
        if let Some(rect) = camera
            && bounds.left() + (width + GAP) * count + GAP > rect.left()
        {
            bounds.min.y = rect.bottom();
        }
        let height = width.min((bounds.height() - 2. * GAP).max(184.));
        let mut action = None;
        for (n, &id) in self.open_logs.iter().enumerate() {
            let Some(log) = self.engine.agents.logs.iter().find(|log| key(log) == id) else {
                continue;
            };
            let Some(index) = self.engine.index(log.session) else {
                continue;
            };
            let session = &self.engine.sessions[index];
            let live = self
                .engine
                .live
                .get(&log.session)
                .filter(|_| log.remote.is_empty() && log.status.live())
                .map(|(_, text)| text.as_str());
            let pos = bounds.left_top() + vec2(GAP + n as f32 * (width + GAP), GAP);
            let result = egui::Area::new(id)
                .fixed_pos(pos)
                .movable(false)
                .fade_in(!self.engine.settings.reduced_motion)
                .default_size(vec2(width, height))
                .show(ctx, |ui| {
                    egui::Frame::NONE
                        .fill(BG)
                        .corner_radius(14.)
                        .stroke(Stroke::new(1f32, LINE))
                        .shadow(egui::Shadow {
                            offset: [0, 6],
                            blur: 22,
                            spread: 0,
                            color: Color32::from_black_alpha(85),
                        })
                        .inner_margin(10)
                        .show(ui, |ui| {
                            ui.set_width(width - 22.);
                            card(ui, log, session, live, height - 22.)
                        })
                        .inner
                })
                .inner;
            if let Some(result) = result {
                action = Some((id, session.id, result));
            }
        }
        if let Some((id, session, action)) = action {
            match action {
                Action::Review => self.approval_open = true,
                Action::Copied => self.note(t!("Log copied", "Đã sao chép nhật ký")),
                Action::Close | Action::Select => {
                    self.open_logs.retain(|&k| k != id);
                    if matches!(action, Action::Select) {
                        self.select(session);
                    }
                }
            }
            ctx.request_repaint();
        }
    }
}

enum Action {
    Close,
    Select,
    Review,
    Copied,
}

fn card(
    ui: &mut egui::Ui,
    log: &AgentLog,
    session: &Session,
    live: Option<&str>,
    height: f32,
) -> Option<Action> {
    let mut action = None;
    ui.spacing_mut().item_spacing = vec2(5., 5.);
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(25., 32.), egui::Sense::hover());
        Icon::Activity.paint(ui, rect.center(), 19., ACCENT);
        let (title, _) = ui.allocate_exact_size(
            vec2((ui.available_width() - 74.).max(10.), 32.),
            egui::Sense::hover(),
        );
        icons::text_line(ui, title, &log.name, bold(15.), TEXT);
        if Icon::Copy
            .button(ui, t!("Copy log", "Sao chép nhật ký"), false)
            .clicked()
        {
            let mut text = log
                .entries
                .iter()
                .map(|e| format!("{}  {}", clock(e.ms / 1000), e.text))
                .collect::<Vec<_>>()
                .join("\n");
            if let Some(stream) = live {
                text.push('\n');
                text.push_str(stream);
            }
            ui.ctx().copy_text(text);
            action = Some(Action::Copied);
        }
        if Icon::Close
            .button(ui, t!("Close log", "Đóng nhật ký"), false)
            .clicked()
        {
            action = Some(Action::Close);
        }
    });
    let task = if log.task.is_empty() {
        session.display()
    } else {
        &log.task
    };
    ui.add(egui::Label::new(RichText::new(task).size(13.).color(SECONDARY)).truncate())
        .on_hover_text(task);
    let jump = ui.make_persistent_id("jump");
    let scroll_height = (height - ui.min_rect().height() - 60.).max(42.);
    let scroll = egui::Frame::NONE
        .fill(PANEL)
        .corner_radius(9.)
        .inner_margin(9)
        .show(ui, |ui| {
            jump_scroll(ui, jump, egui::ScrollArea::vertical())
                .id_salt("steps")
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .min_scrolled_height(scroll_height)
                .max_height(scroll_height)
                .show(ui, |ui| timeline(ui, log, live))
        })
        .inner;
    let below =
        scroll.content_size.y - scroll.inner_rect.height() - scroll.state.clamped_offset().y;
    ui.horizontal(|ui| {
        let color = status_color(Some(&log.status));
        ui.add_space(2.);
        ui.label(
            RichText::new(log.status.label())
                .font(bold(12.5))
                .color(color),
        );
        if ui.available_width() > 180. {
            let provider = session.role.engine.label();
            ui.label(
                RichText::new(format!("·  {provider}"))
                    .size(12.5)
                    .color(MUTED),
            );
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let waiting = log.status == Status::Waiting;
            let label = if waiting {
                t!("View request", "Xem yêu cầu")
            } else if log.remote.is_empty() {
                t!("Open session", "Mở phiên")
            } else {
                t!("Parent session", "Phiên cha")
            };
            if ui
                .button(RichText::new(label).size(13.))
                .on_hover_text(session.display())
                .clicked()
            {
                action = Some(if waiting {
                    Action::Review
                } else {
                    Action::Select
                });
            }
            if below > 8.
                && Icon::ArrowDown
                    .button(ui, t!("Go to latest line", "Về dòng mới nhất"), false)
                    .clicked()
            {
                let bottom = scroll.content_size.y - scroll.inner_rect.height();
                ui.data_mut(|d| d.insert_temp(jump, bottom));
                ui.ctx().request_repaint();
            }
        });
    });
    action
}

fn bubble(ui: &mut egui::Ui, log: &AgentLog, name: &str, selected: bool, width: f32) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 33.), egui::Sense::hover());
    let label = format!("{} · {} · #{}", log.name, log.status.label(), log.session);
    let response = icons::clickable(ui, rect, key(log).with("toggle"), &label);
    let fill = if selected {
        SELECTED
    } else if response.hovered() {
        HOVER
    } else {
        FIELD
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 17., fill);
    if selected || response.has_focus() {
        painter.rect_stroke(rect, 17., Stroke::new(1f32, ACCENT), StrokeKind::Inside);
    }
    let color = status_color(Some(&log.status));
    let at = rect.left_center() + vec2(16., 0.);
    match log.status {
        Status::Done => Icon::Check.paint(ui, at, 16., color),
        Status::Waiting => Icon::Clock.paint(ui, at, 15., color),
        Status::Failed => Icon::Close.paint(ui, at, 17., color),
        Status::Stopped => Icon::Stop.paint(ui, at, 15., color),
        _ => {
            painter.circle_filled(at, 7., color.gamma_multiply(0.18));
            painter.circle_filled(at, 3.5, color);
        }
    }
    let status = if log.status == Status::Running {
        clock(log.elapsed().as_secs())
    } else {
        log.status.label().to_owned()
    };
    let end = rect.right_center();
    let status_rect = painter.text(
        end - vec2(27., 0.),
        Align2::RIGHT_CENTER,
        status,
        FontId::proportional(12.5),
        if log.status == Status::Running {
            SECONDARY
        } else {
            color
        },
    );
    let mut name_rect = rect;
    name_rect.min.x += 29.;
    name_rect.max.x = status_rect.left() - 7.;
    icons::text_line(ui, name_rect, name, bold(13.), TEXT);
    let arrow = if selected { Icon::Up } else { Icon::Down };
    arrow.paint(
        ui,
        end - vec2(15., 0.),
        14.,
        if selected { ACCENT } else { SECONDARY },
    );
    let action = if selected {
        t!("Close log", "Đóng nhật ký")
    } else {
        t!("Open log", "Mở nhật ký")
    };
    response
        .on_hover_text(format!("{label}\n{}\n{action}", log.task))
        .clicked()
}

fn timeline(ui: &mut egui::Ui, log: &AgentLog, live: Option<&str>) {
    ui.spacing_mut().item_spacing.y = 9.;
    ui.set_width(ui.available_width() - 5.);
    if log.omitted {
        ui.small(t!(
            "Showing the last 80 steps",
            "Đang hiển thị 80 bước gần nhất"
        ));
    }
    if log.entries.is_empty() && live.is_none() && log.status.live() {
        ui.label(
            RichText::new(t!(
                "Waiting for the first activity…",
                "Đang chờ hoạt động đầu tiên…"
            ))
            .size(13.)
            .color(MUTED),
        );
    }
    for entry in &log.entries {
        line(ui, entry.ms / 1000, &entry.kind, &entry.text);
    }
    if let Some(text) = live {
        line(ui, log.elapsed().as_secs(), "commentary", text);
    }
    if !log.status.live() {
        line(ui, log.elapsed().as_secs(), "info", log.status.label());
    }
}

fn line(ui: &mut egui::Ui, secs: u64, kind: &str, text: &str) {
    let tint = match kind {
        "error" => RED,
        "tool" => GREEN,
        "waiting" | "running" => GOLD,
        "assistant" | "commentary" => ACCENT,
        _ => MUTED,
    };
    ui.horizontal_top(|ui| {
        let (stamp, _) = ui.allocate_exact_size(vec2(57., 17.), egui::Sense::hover());
        let painter = ui.painter();
        painter.text(
            stamp.left_center(),
            Align2::LEFT_CENTER,
            clock(secs),
            FontId::monospace(11.5),
            MUTED,
        );
        let at = stamp.right_center() - vec2(7., 0.);
        match kind {
            "tool" => Icon::Check.paint(ui, at, 14., tint),
            "error" => Icon::Close.paint(ui, at, 15., tint),
            _ => {
                painter.circle_filled(at, 3., tint);
            }
        }
        let color = match kind {
            "error" | "waiting" => tint,
            "info" => MUTED,
            "tool" | "running" => SECONDARY,
            _ => TEXT,
        };
        let font = if matches!(kind, "running" | "tool" | "plan" | "error") {
            FontId::monospace(12.5)
        } else {
            FontId::proportional(13.5)
        };
        ui.add(
            egui::Label::new(RichText::new(text).font(font).color(color))
                .wrap()
                .selectable(true),
        );
    });
}
