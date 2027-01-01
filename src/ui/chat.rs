use super::*;
use egui::{Align, Layout, vec2};

fn ms(n: Option<u64>) -> String {
    n.map_or("—".into(), |v| format!("{:.2} s", v as f64 / 1000.))
}

impl Desktop {
    pub(super) fn conversation(&mut self, ui: &mut egui::Ui) {
        let width = (ui.available_width() - 40.).min(756.);
        if self.pane != Pane::Stats {
            egui::Panel::bottom("input-bar")
                .frame(
                    egui::Frame::NONE
                        .fill(BG)
                        .inner_margin(egui::Margin::symmetric(0, 16)),
                )
                .min_size(0.)
                .resizable(false)
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.allocate_ui_with_layout(
                            vec2(width, 0.),
                            Layout::top_down(Align::Min),
                            |ui| self.composer_ui(ui),
                        );
                    });
                });
        }
        let height = ui.available_height();
        ui.vertical_centered(|ui| {
            ui.allocate_ui_with_layout(vec2(width, height), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                ui.add_space(9.);
                self.log(ui);
            });
        });
    }
    fn log(&mut self, ui: &mut egui::Ui) {
        if self.pane == Pane::Stats {
            self.stats(ui);
            return;
        }
        if self.pane == Pane::Trace {
            if let Some(name) = self.trace_name.clone() {
                ui.horizontal(|ui| {
                    ui.colored_label(ACCENT, &name);
                    if ui.button(t!("Message", "Nhắn")).clicked() {
                        self.begin(&name)
                    }
                    if ui.small_button(t!("All", "Tất cả")).clicked() {
                        self.trace_name = None
                    }
                });
                if self.trace_name.is_some()
                    && self
                        .engine
                        .selected()
                        .is_none_or(|i| self.engine.sessions[i].role.name != name)
                {
                    ui.weak(t!("No agent activity yet.", "Agent chưa có hoạt động."));
                    return;
                }
            }
            let mut action = None;
            for s in self.engine.sessions.iter().filter(|s| s.active().is_some()) {
                ui.horizontal(|ui| {
                    if ui
                        .small_button(format!("{} · #{}", s.role.display_name(), s.id))
                        .clicked()
                    {
                        action = Some((s.id, false));
                    }
                    ui.colored_label(status_color(s.status()), s.status().unwrap().label());
                    if Icon::Stop
                        .button(ui, t!("Stop all", "Dừng tất cả"), false)
                        .clicked()
                    {
                        action = Some((s.id, true));
                    }
                });
            }
            if let Some((id, stop)) = action {
                if stop {
                    self.engine.stop(id, true)
                } else {
                    self.select(id)
                }
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text(t!("Filter activity", "Lọc hoạt động"))
                    .desired_width(f32::INFINITY),
            );
        }

        let Some(i) = self.engine.selected() else {
            self.empty_chat(ui);
            return;
        };
        let s = &self.engine.sessions[i];
        let id = s.id;
        let parent = s.parent;
        if s.paused || s.blocked().is_some() || s.queued() > 0 || s.active().is_some() {
            self.queue_bar(ui, id);
        }
        if let Some(parent) = parent
            && ui
                .link(t!("↑ Delegating session", "↑ Phiên giao việc"))
                .clicked()
        {
            self.select(parent);
            return;
        }
        let s = &self.engine.sessions[i];

        if self.pane == Pane::Trace {
            ui.add(
                egui::Label::new(RichText::new(s.display()).font(bold(15.)).color(SECONDARY))
                    .truncate(),
            );
        }
        if s.fork.is_none() && s.snapshot.is_none() && s.turns.is_empty() && self.pane == Pane::Chat
        {
            self.empty_chat(ui);
            return;
        }
        links::bind(ui.ctx(), &s.cwd);
        let mut retry = None;
        let mut compare = None;
        let mut cancel = None;
        let jump_to = ui.make_persistent_id("jump");
        let scroll = jump_scroll(ui, jump_to, egui::ScrollArea::vertical())
            .id_salt((self.pane as u8, id))
            .stick_to_bottom(true)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(10.);
                self.history.show(
                    ui,
                    s,
                    &self.engine.store.dir,
                    self.pane == Pane::Trace,
                    &self.filter,
                );
                if let Some(f) = &s.fork
                    && let Some(src) = self.engine.index(f.source)
                {
                    let source = &self.engine.sessions[src];
                    ui.collapsing(
                        tf!("Context from #{} · {} turns", "Ngữ cảnh từ #{} · {} lượt", f.source, f.count),
                        |ui| {
                            for t in source.turns.iter().take(f.count) {
                                messages::user(ui, &t.text, &t.files);
                                messages::assistant(ui, &source.role, t.answer());
                            }
                        },
                    );
                    ui.separator();
                }
                for (n, t) in s.turns.iter().enumerate() {
                    ui.push_id(n, |ui| {
                        messages::user(ui, &t.text, &t.files);
                        if t.status == Status::Done && !t.verified() {
                            ui.colored_label(GOLD, tf!("Not verified · {}", "Chưa xác minh · {}", t.required_test));
                        }
                        if t.status != Status::Done || t.revision.is_some() {
                            ui.horizontal_wrapped(|ui| {
                                if t.revision.is_some()
                                    && ui.small_button(t!("Compare Git", "Đối chiếu Git")).clicked()
                                {
                                    compare = t.revision.clone();
                                }
                                ui.colored_label(status_color(Some(&t.status)), t.status_label());
                                if matches!(t.status, Status::Failed | Status::Stopped)
                                    && ui.small_button(t!("Send again", "Gửi lại")).clicked()
                                {
                                    retry = Some(n);
                                }
                                if t.status == Status::Queued && ui.small_button(t!("Cancel", "Hủy")).clicked()
                                {
                                    cancel = Some(n);
                                }
                            });
                        }
                        for (j, e) in t.entries.iter().enumerate() {
                            if self.pane == Pane::Trace
                                && !self.filter.is_empty()
                                && !sessions::folded(&e.text)
                                    .contains(&sessions::folded(&self.filter))
                            {
                                continue;
                            }
                            match e.kind.as_str() {
                                "steer" => {
                                    messages::user(ui, &tf!("Adjustment · {}", "Điều chỉnh · {}", e.text), &[])
                                }
                                "assistant" => messages::assistant(ui, &s.role, &e.text),
                                "tool" | "running" | "error"
                                    if self.pane == Pane::Chat
                                        && (e.kind != "error" || !e.id.is_empty()) =>
                                {
                                    ui.push_id(("step", j), |ui| {
                                        links::operation(ui, e, &t.status)
                                    });
                                }
                                "error" => {
                                    ui.colored_label(RED, &e.text);
                                }
                                _ if self.pane == Pane::Chat && !t.status.live() => {}
                                "commentary" | "info" => {
                                    ui.label(RichText::new(&e.text).size(14.).color(MUTED));
                                }
                                _ if self.pane == Pane::Chat => {}
                                _ => {
                                    let title = context::truncate(
                                        e.text.lines().next().unwrap_or(t!("Tools", "Công cụ")),
                                        60,
                                    );
                                    let color = match e.kind.as_str() {
                                        "running" => GOLD,
                                        _ => GREEN,
                                    };
                                    egui::CollapsingHeader::new(
                                        RichText::new(format!("{}  {}", ms(Some(e.ms)), title))
                                            .size(12.)
                                            .color(color),
                                    )
                                    .id_salt(j)
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&e.text).monospace().size(12.),
                                            )
                                            .wrap()
                                            .selectable(true),
                                        );
                                    });
                                }
                            }
                        }
                        if t.status.live() && let Some((_, text)) = self.engine.live.get(&id) {
                            messages::rich_text(ui, text);
                        }
                        if t.status != Status::Queued {
                            let mut details = Vec::new();
                            if self.pane == Pane::Trace {
                                details.push(format!("{} · {}", t.model, ms(Some(t.elapsed))));
                            }
                            if let Some(u) = t.usage {
                                details.push(tf!("{} net tokens", "{} token ròng",u.net()));
                            }
                            if let Some(percent) = t.context_percent {
                                details.push(tf!("Context {percent:.1}%", "Ngữ cảnh {percent:.1}%"));
                            }
                            if let Some(cost) = usage::cost_for(s,t,&self.engine.settings.spending) {
                                let source = if cost.estimated {t!("Estimated", "Ước tính")} else {t!("Reported", "Đã báo")};
                                details.push(format!("{source} ${:.4}",cost.usd));
                            }
                            if !details.is_empty() {
                                ui.small(RichText::new(details.join("   ·   ")).color(MUTED))
                                    .on_hover_text(t!("Numbers for this turn. Context is how much of the model's window is used. See Usage for your account limits.", "Số liệu của lượt này. Ngữ cảnh là phần cửa sổ model đã dùng. Xem hạn mức tài khoản trong Usage."));
                            }
                        }
                    });
                }
            });

        if scroll.state.clamped_offset().y + scroll.inner_rect.height() + 64.
            < scroll.content_size.y
        {
            let rect = egui::Rect::from_center_size(
                scroll.inner_rect.center_bottom() - vec2(0., 22.),
                vec2(34., 34.),
            );
            let jump = icons::clickable(
                ui,
                rect,
                ui.make_persistent_id("latest"),
                t!("Go to latest message", "Về tin mới nhất"),
            );
            ui.painter().circle_filled(
                rect.center(),
                17.,
                if jump.hovered() { HOVER } else { LINE },
            );
            Icon::ArrowDown.paint(ui, rect.center(), 18., TEXT);
            if jump
                .on_hover_text(t!("Go to latest message", "Về tin mới nhất"))
                .clicked()
            {
                let bottom = (scroll.content_size.y - scroll.inner_rect.height()).max(0.);
                ui.data_mut(|d| d.insert_temp(jump_to, bottom));
                ui.ctx().request_repaint();
            }
        }
        if let Some(action) = links::take(ui.ctx()) {
            self.file_action(ui.ctx(), action);
        }
        if let Some(n) = cancel {
            self.engine.sessions[i].turns[n].status = Status::Stopped;
            self.engine.save(i)
        }
        if let Some(n) = retry {
            let t = &self.engine.sessions[i].turns[n];
            if let Err(e) = self.engine.enqueue(id, t.text.clone(), t.files.clone()) {
                self.error(e);
            }
        }
        if let Some(expected) = compare {
            let path = &self.engine.sessions[i].cwd;
            self.note(match context::revision(path) {
                Some(now) if expected == now => {
                    t!(
                        "Git matches the reviewed state. Earlier findings still apply.",
                        "Git trùng mốc review. Các phát hiện cũ vẫn còn hiệu lực."
                    )
                }
                Some(_) => t!(
                    "The source has changed since this review.",
                    "Mã nguồn đã đổi kể từ lượt review này."
                ),
                None => t!(
                    "Git data is missing or some files are untracked.",
                    "Thiếu dữ liệu Git hoặc có tệp chưa theo dõi."
                ),
            });
        }
    }
    fn empty_chat(&mut self, ui: &mut egui::Ui) {
        ui.add_space((ui.available_height() * 0.4 - 40.).max(8.));
        ui.vertical_centered(|ui| {
            icons::logo(ui, 42.);
            ui.add_space(5.);
            if self.pane == Pane::Trace {
                ui.label(
                    RichText::new(t!(
                        "Choose a session to see its activity",
                        "Chọn phiên để xem hoạt động"
                    ))
                    .font(bold(18.)),
                );
            } else if let Some(i) = self.engine.selected() {
                let s = &self.engine.sessions[i];
                ui.label(
                    RichText::new(tf!(
                        "Start with {}",
                        "Bắt đầu với {}",
                        s.role.display_name()
                    ))
                    .font(bold(19.)),
                );
                ui.label(RichText::new(compact(&s.cwd)).color(MUTED));
            } else {
                ui.label(
                    RichText::new(t!(
                        "What would you like to do today?",
                        "Bạn muốn làm gì hôm nay?"
                    ))
                    .font(bold(21.)),
                );
            }
            if ui
                .button(t!("Find a session    Ctrl+K", "Tìm phiên    Ctrl+K"))
                .clicked()
            {
                self.show_sidebar(ui.ctx());
                self.search_focus = true;
            }
        });
    }
    fn stats(&mut self, ui: &mut egui::Ui) {
        if ui
            .button(t!("Export metrics.json", "Xuất metrics.json"))
            .clicked()
        {
            match self.engine.export() {
                Ok(file) => self.note(file.display().to_string()),
                Err(e) => self.error(e),
            }
        }
        let mut turns: Vec<_> = self
            .engine
            .sessions
            .iter()
            .flat_map(|s| {
                s.turns
                    .iter()
                    .filter(|t| t.status == Status::Done)
                    .map(move |t| (s, t))
            })
            .collect();
        turns.sort_by_key(|(_, t)| std::cmp::Reverse(t.at));
        let median = |mut data: Vec<u64>| {
            data.sort_unstable();
            let n = data.len();
            if n == 0 {
                None
            } else {
                Some(data[n / 2].midpoint(data[(n - 1) / 2]))
            }
        };
        let tokens: Vec<_> = turns
            .iter()
            .filter_map(|(_, t)| t.usage.map(|u| u.net()))
            .collect();
        ui.label(tf!(
            "{} finished turns · {} with token data",
            "{} lượt hoàn tất · {} có dữ liệu token",
            turns.len(),
            tokens.len()
        ));
        ui.label(tf!(
            "Median time to first text  {}",
            "Trung vị đến chữ đầu  {}",
            ms(median(turns.iter().filter_map(|(_, t)| t.first).collect()))
        ));
        ui.label(tf!(
            "Median time to finish  {}",
            "Trung vị hoàn tất  {}",
            ms(median(turns.iter().map(|(_, t)| t.elapsed).collect()))
        ));
        ui.label(tf!(
            "Total after cache  {} tokens",
            "Tổng sau cache  {} token",
            tokens.iter().sum::<u64>()
        ));
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (s, t) in turns {
                ui.separator();
                ui.colored_label(
                    ACCENT,
                    format!(
                        "#{}   {}   {}   {}",
                        s.id,
                        s.role.display_name(),
                        t.model,
                        t.effort
                    ),
                );
                ui.small(tf!(
                    "{} · ready {} · first text {} · total {}",
                    "{} · sẵn sàng {} · chữ đầu {} · tổng {}",
                    t.transport,
                    ms(t.ready),
                    ms(t.first),
                    ms(Some(t.elapsed))
                ));
                if let Some(u) = t.usage {
                    ui.small(tf!(
                        "In {} · cache {} · out {} · net {}",
                        "Vào {} · cache {} · ra {} · ròng {}",
                        u.input,
                        u.cached,
                        u.output,
                        u.net()
                    ));
                }
            }
        });
    }
}
