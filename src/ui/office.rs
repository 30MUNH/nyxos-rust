use super::*;
use crate::office::{Target, Work};
use egui::{Rect, vec2};
use std::time::Duration;

fn short(text: &str, limit: usize) -> String {
    let sample = context::truncate(text, limit * 4);
    let clean = context::redact(&sample);
    let line = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some((i, _)) = line.char_indices().nth(limit) {
        format!("{}…", &line[..i])
    } else {
        line
    }
}
fn turn(s: &Session) -> Option<&Turn> {
    s.active()
        .or_else(|| s.blocked())
        .and_then(|i| s.turns.get(i))
        .or_else(|| s.turns.last())
}

impl Desktop {
    fn activities(&self, ctx: &egui::Context) -> Vec<Activity> {
        let mut activities = Vec::new();
        let mut idle = std::collections::BTreeMap::new();
        let current = self.engine.settings.current;
        for s in &self.engine.sessions {
            if self.office.current_only && current != Some(s.id) {
                continue;
            }
            let name = if matches!(s.role.name.as_str(), DIRECT | "claude")
                || (s.role.name.starts_with("ai-")
                    && !self
                        .engine
                        .settings
                        .roles
                        .iter()
                        .any(|r| r.name == s.role.name))
            {
                "lead"
            } else {
                s.role.name.as_str()
            };
            if let Some(timer) = self.engine.timers.get(&s.id) {
                let t = turn(s);
                activities.push(Activity {
                    session: s.id,
                    parent: self.engine.delegating_parent(s.id),
                    name: name.to_owned(),
                    status: s.status().cloned().unwrap_or(Status::Running),
                    elapsed: timer.elapsed().as_secs_f32(),
                    work: self
                        .engine
                        .work
                        .get(&s.id)
                        .copied()
                        .unwrap_or(Work::General),
                    task: t.map_or_else(String::new, |t| short(&t.text, 26)),
                });
            } else if !s.turns.is_empty() || Some(s.id) == current {
                let slot = idle.entry(name).or_insert(s);
                let rank = |s: &Session| (s.attention(), Some(s.id) == current, s.updated);
                if rank(s) > rank(slot) {
                    *slot = s
                }
            }
        }
        let now = chrono::Utc::now().timestamp_millis();
        for (name, s) in idle {
            if activities.iter().any(|a| a.name == name) && !s.attention() && Some(s.id) != current
            {
                continue;
            }
            let t = turn(s);
            let recent_ms = now.saturating_sub(s.updated);
            let status = if s.blocked().is_some() {
                Status::Blocked
            } else if t.is_some_and(|t| {
                t.rating == Some(false) || (t.status == Status::Done && !t.verified())
            }) {
                Status::Feedback
            } else if s.paused || s.status() == Some(&Status::Queued) {
                Status::Queued
            } else if s.attention() {
                Status::Failed
            } else if t.is_some_and(|t| t.status == Status::Done && !t.acknowledged)
                && (0..8000).contains(&recent_ms)
            {
                ctx.request_repaint_after(Duration::from_millis((8000 - recent_ms) as u64));
                Status::Done
            } else {
                Status::Sleeping
            };
            let task = if let Some(issue) = t.and_then(Turn::access_issue) {
                issue.label().to_owned()
            } else if matches!(
                status,
                Status::Blocked | Status::Failed | Status::Feedback | Status::Queued
            ) {
                t.map_or_else(String::new, |t| short(&t.text, 26))
            } else {
                String::new()
            };
            activities.push(Activity {
                session: s.id,
                parent: None,
                name: name.to_owned(),
                status,
                elapsed: 0.,
                work: Work::General,
                task,
            });
        }
        activities
    }

    pub(super) fn office_ui(&mut self, ui: &mut egui::Ui, bottom: f32) {
        let ctx = ui.ctx().clone();
        let activities = self.activities(&ctx);
        if self.office.auto_follow {
            let job = activities
                .iter()
                .filter(|a| a.status.live())
                .min_by_key(|a| {
                    (
                        Some(a.session) != self.engine.settings.current,
                        a.elapsed as u64,
                    )
                });
            if job.map(|a| a.session) != self.last_active {
                self.last_active = job.map(|a| a.session);
                self.office.following = job.map(|a| Target {
                    name: a.name.clone(),
                    session: Some(a.session),
                });
                if job.is_none() {
                    self.office.reset();
                    self.office.auto_follow = true;
                }
            }
        }
        if let Some(pick) = self
            .office
            .view(ui, &self.engine.settings, &activities, bottom)
        {
            if pick.menu {
                self.agent_menu = Some((
                    pick,
                    ctx.pointer_hover_pos().unwrap_or(ui.max_rect().center()),
                ));
            } else if let Some(id) = pick.session
                && self.engine.settings.current != Some(id)
            {
                self.engine.select(id);
                self.trace_name = None;
                self.filter.clear();
                self.pane = Pane::Chat;
            }
        }
        if let (Some(key), Some(area)) = (self.office.selected.clone(), self.office.card) {
            let activity = activities.iter().find(|a| Some(a.session) == key.session);
            self.agent_card(&ctx, &key, area, activity);
        }
    }

    fn agent_card(
        &mut self,
        ctx: &egui::Context,
        key: &Target,
        area: Rect,
        job: Option<&Activity>,
    ) {
        let session = key
            .session
            .and_then(|id| self.engine.index(id))
            .map(|i| &self.engine.sessions[i]);
        let Some(role) = session.map(|s| &s.role).or_else(|| {
            self.engine
                .settings
                .roles
                .iter()
                .find(|r| r.name == key.name)
        }) else {
            return;
        };
        let t = session.and_then(turn);
        let model = t
            .map(|t| &t.model)
            .filter(|m| !m.is_empty())
            .unwrap_or(&role.model);
        let effort = t
            .map(|t| &t.effort)
            .filter(|m| !m.is_empty())
            .unwrap_or(&role.effort);
        let model = if model.is_empty() {
            role.engine.label()
        } else {
            model
        };
        let model = if effort.is_empty() {
            model.to_owned()
        } else {
            format!("{model} · {effort}")
        };
        let live = job.is_some_and(|a| a.status.live());
        let mut close = false;
        let mut chat = false;
        let mut trace = false;
        let mut stop = false;
        let mut approve = false;
        egui::Area::new(egui::Id::unique(("office-agent", &key.name, key.session)))
            .fixed_pos(area.min)
            .movable(false)
            .fade_in(false)
            .default_size(area.size())
            .show(ctx, |ui| {
                ui.set_min_size(area.size());
                let rect = Rect::from_min_size(ui.min_rect().min, area.size());
                ui.painter().rect(
                    rect,
                    13.,
                    PANEL,
                    egui::Stroke::new(1f32, LINE),
                    egui::StrokeKind::Inside,
                );
                let at = |x, y| rect.min + vec2(x, y);
                let row = |y| Rect::from_min_size(at(14., y), vec2(rect.width() - 28., 19.));
                let close_rect =
                    Rect::from_min_size(rect.right_top() + vec2(-36., 4.), vec2(32., 32.));
                let button = icons::clickable(
                    ui,
                    close_rect,
                    ui.scope_id().with("close"),
                    t!("Close agent details", "Đóng thông tin agent"),
                );
                close = button.clicked();
                Icon::Close.paint(
                    ui,
                    close_rect.center(),
                    15.,
                    if button.hovered() { TEXT } else { MUTED },
                );
                let mut title = row(10.);
                if role.private {
                    Icon::Lock.paint(ui, at(22., 19.), 16., ACCENT);
                    title.min.x += 20.;
                }
                title.max.x -= 28.;
                let label = job.map_or(t!("Idle", "Rảnh"), Activity::label);
                let heading = format!("{}  ·  {label}", key.name);
                icons::text_line(
                    ui,
                    title,
                    &heading,
                    bold(14.),
                    status_color(job.map(|a| &a.status)),
                );
                let small = egui::FontId::proportional(12.5);
                icons::text_line(ui, row(32.), &model, small.clone(), SECONDARY);
                if let Some(t) = t {
                    icons::text_line(ui, row(56.), &short(&t.text, 96), bold(13.), TEXT);
                    let stream = key.session.and_then(|id| self.engine.live.get(&id));
                    let recent = t
                        .entries
                        .iter()
                        .rev()
                        .filter(|e| {
                            !e.text.is_empty()
                                && !matches!(e.kind.as_str(), "thinking" | "reasoning")
                        })
                        .map(|e| (e.text.as_str(), e.kind == "error"));
                    let mut logs = stream
                        .into_iter()
                        .map(|(_, s)| (s.as_str(), false))
                        .chain(recent)
                        .take(2);
                    let last = logs.next();
                    for (i, (text, error)) in [logs.next(), last].into_iter().flatten().enumerate()
                    {
                        let line = short(text.lines().next().unwrap_or_default(), 90);
                        icons::text_line(
                            ui,
                            row(77. + 17. * i as f32),
                            &line,
                            small.clone(),
                            if error { RED } else { SECONDARY },
                        );
                    }
                    let secs = job
                        .filter(|_| live)
                        .map_or(t.elapsed / 1000, |a| a.elapsed as u64);
                    let mut usage = format!("{:02}:{:02}", secs / 60, secs % 60);
                    if let Some(u) = t.usage {
                        usage.push_str(&tf!("  ·  {} net tokens", "  ·  {} token ròng", u.net()))
                    }
                    if let Some(id) = key.session {
                        usage.push_str(&format!("  ·  #{id}"));
                    }
                    icons::text_line(ui, row(110.), &usage, small, MUTED);
                } else if session.is_some() {
                    icons::text_line(
                        ui,
                        row(59.),
                        t!("New session", "Phiên mới"),
                        small,
                        SECONDARY,
                    );
                }
                let actions = Rect::from_min_size(
                    rect.left_bottom() + vec2(10., -38.),
                    vec2(rect.width() - 20., 30.),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(actions), |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.;
                        ui.spacing_mut().button_padding.x = 8.;
                        if session.is_some() {
                            chat = ui.add(primary(t!("Open chat", "Mở chat"))).clicked();
                            trace = ui.button(t!("Log", "Nhật ký")).clicked();
                            if job.is_some_and(|a| a.status == Status::Waiting) {
                                approve = ui
                                    .button(RichText::new(t!("Review", "Duyệt")).color(GOLD))
                                    .on_hover_text(t!("View approval request", "Xem yêu cầu duyệt"))
                                    .clicked();
                            }
                            if live {
                                stop = ui
                                    .button(RichText::new(t!("Stop", "Dừng")).color(RED))
                                    .on_hover_text(t!(
                                        "Stop the running turn",
                                        "Dừng lượt đang chạy"
                                    ))
                                    .clicked();
                            }
                        } else {
                            chat = ui
                                .add(primary(t!("Assign new work", "Giao việc mới")))
                                .clicked();
                        }
                    });
                });
            });
        if close || chat || trace {
            self.office.selected = None;
            self.office.card = None;
        }
        if let Some(id) = key.session {
            if trace || chat {
                self.select(id);
                if trace {
                    self.open_pane(Pane::Trace);
                }
            }
            if stop {
                self.engine.stop(id, false);
            }
            if approve {
                self.approval_open = true;
            }
        } else if chat {
            self.begin(&key.name)
        }
    }
}
