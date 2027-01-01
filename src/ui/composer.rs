use super::*;
use egui::{Align, Layout, Rect, vec2};

fn file_query(text: &str) -> Option<&str> {
    let (prefix, tail) = text.rsplit_once('@')?;
    (prefix.chars().next_back().is_none_or(char::is_whitespace)
        && !tail.contains(char::is_whitespace)
        && tail.len() < 120)
        .then_some(tail)
}

// egui's consume_key also matches extra Shift or Alt modifiers.
fn plain_enter(input: &egui::InputState) -> bool {
    input.events.iter().any(|event| {
        matches!(event, egui::Event::Key {
            key: Key::Enter,
            pressed: true,
            repeat: false,
            modifiers,
            ..
        } if modifiers.is_none())
    })
}
fn action(ui: &mut egui::Ui, icon: Icon, label: &str, hint: &str, width: f32) -> bool {
    let (id, rect) = ui.allocate_space(vec2(width, 32.));
    let response = icons::clickable(ui, rect, id, hint);
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, 8., HOVER);
    }
    icon.paint(ui, rect.left_center() + vec2(14., 0.), 17., SECONDARY);
    let text = Rect::from_min_max(rect.min + vec2(29., 0.), rect.max - vec2(6., 0.));
    icons::text_line(ui, text, label, egui::FontId::proportional(13.5), SECONDARY);
    response.on_hover_text(hint).clicked()
}
fn send_button(ui: &mut egui::Ui, enabled: bool, busy: bool) -> bool {
    let label = if busy {
        t!("Queue  ·  Enter", "Xếp hàng  ·  Enter")
    } else {
        t!(
            "Send  ·  Enter     New line  ·  Shift+Enter",
            "Gửi  ·  Enter     Xuống dòng  ·  Shift+Enter"
        )
    };
    let (id, rect) = ui.allocate_space(vec2(34., 34.));
    let button = icons::clickable(ui, rect, id, label);
    let color = if !enabled {
        LINE
    } else if button.hovered() || button.has_focus() {
        TEXT
    } else {
        ACCENT
    };
    ui.painter().circle_filled(rect.center(), 17., color);
    Icon::Send.paint(ui, rect.center(), 21., if enabled { PANEL } else { MUTED });
    button.on_hover_text(label).clicked() && enabled
}
impl Desktop {
    pub(super) fn composer(&mut self, ctx: &egui::Context, bounds: Rect) {
        let width = (bounds.width() - 48.).min(710.);
        egui::Area::new(egui::Id::unique("composer-panel"))
            .pivot(egui::Align2::CENTER_BOTTOM)
            .fixed_pos(bounds.center_bottom() - vec2(0., 18.))
            .movable(false)
            .show(ctx, |ui| {
                ui.set_width(width);
                self.composer_ui(ui);
            });
    }
    pub(super) fn composer_ui(&mut self, ui: &mut egui::Ui) {
        self.composer_top = Some(ui.next_widget_position().y);
        let current = self.engine.selected();
        let id = self.draft_key();
        let busy = self.engine.timers.contains_key(&id);
        let held = current.is_some_and(|i| {
            let session = &self.engine.sessions[i];
            session.paused || session.blocked().is_some()
        });
        let mut open_session = false;
        let edit_id = egui::Id::unique(("composer", id));
        let focused = ui.memory(|m| m.has_focus(edit_id));
        let mut send = false;
        let mut attach = false;
        let mut choose = false;
        let mut edit_role = false;
        let mut stop = None;
        let mut steer = false;
        let mut replace = false;
        let sending = self.engine.steering.contains_key(&id);
        egui::Frame::NONE
            .fill(FIELD)
            .stroke(egui::Stroke::new(
                1f32,
                if focused {
                    Color32::from_rgb(139, 120, 176)
                } else {
                    LINE
                },
            ))
            .corner_radius(21.)
            .inner_margin(egui::Margin::symmetric(13, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = vec2(5., 7.);
                if let Some(i) = current {
                    let session = &self.engine.sessions[i];
                    let office = self.view == View::Office;
                    let issue = session
                        .blocked()
                        .and_then(|n| session.turns[n].access_issue());
                    if office && let Some(issue) = issue {
                        ui.horizontal_wrapped(|ui| {
                            ui.colored_label(
                                GOLD,
                                tf!("{} · {} · Queue paused", "{} · {} · Hàng chờ tạm dừng",
                                    session.role.engine.label(),
                                    issue.label()
                                ),
                            );
                            open_session = ui.link(t!("Open session", "Mở phiên")).clicked();
                        });
                    } else if busy || session.role.read_only {
                        ui.horizontal_wrapped(|ui| {
                            if session.role.engine.is_api() {
                                ui.colored_label(
                                    GOLD,
                                    tf!("{} · Text only", "{} · Chỉ văn bản", session.role.engine.label()),
                                );
                            } else if session.role.read_only {
                                ui.colored_label(GOLD, t!("Read-only", "Chỉ đọc"));
                            }
                            if busy {
                                let elapsed = self.engine.timers[&id].elapsed().as_secs();
                                let queued = session.queued();
                                ui.label(
                                    RichText::new(tf!("{elapsed} s  ·  {queued} queued", "{elapsed} s  ·  {queued} tin chờ"))
                                        .color(ACCENT)
                                        .size(13.),
                                );
                                if office && let Some(seconds) = self.engine.quiet_seconds(session)
                                {
                                    ui.colored_label(
                                        GOLD,
                                        tf!("{} has not updated for {seconds} seconds", "{} chưa cập nhật trong {seconds} giây",
                                            session.role.engine.label()
                                        ),
                                    );
                                }
                                if queued > 0 && ui.small_button(t!("Stop all", "Dừng tất cả")).clicked() {
                                    stop = Some(true);
                                }
                            }
                        });
                    }
                }
                let d = self.drafts.entry(id).or_default();
                if let Some(i) = current
                    && let Some(n) = self.engine.sessions[i].active()
                {
                    let t = &self.engine.sessions[i].turns[n];
                    let can_send = !sending && (!d.text.trim().is_empty() || !d.files.is_empty());
                    ui.horizontal_wrapped(|ui| {
                        if t.transport == "app-server" {
                            let label = if sending {
                                t!("Waiting for confirmation…", "Chờ xác nhận…")
                            } else {
                                t!("Adjust now", "Điều chỉnh ngay")
                            };
                            steer = ui
                                .add_enabled(
                                    can_send
                                        && t.turn_id.is_some()
                                        && d.files.is_empty()
                                        && t.status == Status::Running,
                                    egui::Button::new(label),
                                )
                                .on_hover_text(t!("Send text to the running Codex turn", "Gửi văn bản vào lượt Codex đang chạy"))
                                .clicked();
                        }
                        replace = ui
                            .add_enabled(
                                can_send && self.engine.sessions[i].queued() == 0,
                                egui::Button::new(t!("Stop and replace", "Dừng và thay thế")),
                            )
                            .on_hover_text(t!("Stop the current turn and send a new message when the queue is empty", "Dừng lượt hiện tại và gửi tin mới khi hàng chờ trống"))
                            .clicked();
                        ui.small(t!("Enter   Queue", "Enter   Xếp hàng"));
                    });
                }
                let mut remove = None;
                if !d.files.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        for (n, f) in d.files.iter().enumerate() {
                            if ui
                                .add(egui::Button::new(format!("{}  ×", f.name)).truncate())
                                .clicked()
                            {
                                remove = Some(n);
                            }
                        }
                    });
                }
                if let Some(n) = remove {
                    d.files.remove(n);
                    self.recovery.dirty = Some(Instant::now());
                }
                if let Some(i) = current
                    && !self.engine.sessions[i].role.engine.is_api()
                    && let Some(q) = file_query(&d.text)
                {
                    if self.scan_id != Some(id) {
                        self.scan_id = Some(id);
                        self.paths.clear();
                        let (tx, rx) = std::sync::mpsc::channel();
                        let dir = self.engine.sessions[i].cwd.clone();
                        std::thread::spawn(move || {
                            let _ = tx.send(context::mentions(&dir));
                        });
                        self.scanning = Some(rx);
                    }
                    if let Some(paths) = self.scanning.as_ref().and_then(|rx| rx.try_recv().ok()) {
                        self.paths = paths;
                        self.scanning = None;
                    }
                    let query = q.to_lowercase();
                    let mut choice = None;
                    for p in self
                        .paths
                        .iter()
                        .filter(|p| p.to_lowercase().contains(&query))
                        .take(5)
                    {
                        if ui.add(egui::Button::new(p).truncate()).clicked() {
                            choice = Some(p);
                        }
                    }
                    if let Some(p) = choice {
                        self.recovery.dirty = Some(Instant::now());
                        d.text.truncate(d.text.len() - q.len());
                        if p.contains(' ') {
                            d.text.push_str(&format!("{p:?} "));
                        } else {
                            d.text.push_str(p);
                            d.text.push(' ');
                        }
                        self.focus = true;
                    }
                }

                let role = current.map_or(&self.engine.settings.roles[0], |i| {
                    &self.engine.sessions[i].role
                });
                let hint = match current {
                    Some(_) if held => t!("New messages will join the paused queue…", "Tin mới sẽ vào hàng chờ đang tạm dừng…").into(),
                    Some(i) if self.view == View::Office => {
                        tf!("Message {}", "Nhắn vào {}", self.engine.sessions[i].display())
                    }
                    Some(_) if busy => t!("Type the next message to queue it…", "Nhập tin tiếp theo để xếp hàng…").into(),
                    Some(_) => tf!("Message {}…", "Nhắn cho {}…", role.display_name()),
                    None => tf!("Give {} some work…", "Giao việc cho {}…", role.engine.label()),
                };
                let font = egui::FontId::proportional(16.);
                let draft_height = ui
                    .painter()
                    .layout(
                        d.text.clone(),
                        font.clone(),
                        TEXT,
                        ui.available_width() - 8.,
                    )
                    .size()
                    .y;
                let edit = egui::TextEdit::multiline(&mut d.text)
                    .id(edit_id)
                    .desired_width(f32::INFINITY)
                    .font(font)
                    .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(4, 2)))
                    .desired_rows(1)
                    .hint_text(context::truncate(&hint, 64))
                    .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter));
                let response = egui::ScrollArea::vertical()
                    .id_salt(("draft", id))
                    .min_scrolled_height((draft_height + 5.).clamp(26., 132.))
                    .max_height(132.)
                    .auto_shrink([false, true])
                    .show(ui, |ui| ui.add(edit))
                    .inner;
                if response.changed() {
                    self.recovery.dirty = Some(Instant::now());
                }
                if self.focus {
                    response.request_focus();
                    self.focus = false;
                }
                send = response.has_focus() && ui.input(plain_enter);
                let ready = !d.text.trim().is_empty() || !d.files.is_empty();
                ui.horizontal(|ui| {
                    attach = !role.private
                        && !role.engine.is_api()
                        && Icon::Attach
                            .button(ui, t!("Attach files  ·  Drag and drop, or type @ to mention a file", "Đính kèm tệp  ·  Kéo thả hoặc gõ @ để nhắc tệp"), false)
                            .clicked();
                    let available = ui.available_width() - if busy { 89. } else { 48. };
                    let project_width = (available * 0.45).min(228.);
                    let (project, tip) = if let Some(i) = current {
                        let s = &self.engine.sessions[i];
                        let mut tip = tf!("Open a new session here\n{}", "Mở phiên mới tại đây\n{}", s.cwd.display());
                        if let Some(source) = &s.snapshot
                            && source.original_cwd != s.cwd
                        {
                            tip.push_str(&tf!("\nOriginal folder  ·  {}", "\nThư mục gốc  ·  {}",
                                source.original_cwd.display()
                            ));
                        }
                        (compact(&s.cwd), tip)
                    } else {
                        (t!("Choose folder", "Chọn thư mục").into(), t!("Choose a project and agent", "Chọn dự án và agent").into())
                    };
                    choose = action(ui, Icon::Folder, &project, &tip, project_width);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        send |= send_button(ui, ready, busy || held);
                        if busy && Icon::Stop.button(ui, t!("Stop current turn", "Dừng lượt hiện tại"), false).clicked()
                        {
                            stop = Some(false);
                        }
                        let model = if role.model.is_empty() {
                            role.engine.label()
                        } else {
                            &role.model
                        };
                        let name = format!("{}  {}", model, role.effort);
                        let label = name.trim();
                        let tip = tf!("Session settings  ·  {}  ·  {}  ·  {label}", "Cấu hình phiên  ·  {}  ·  {}  ·  {label}",
                            dialogs::role_label(role),
                            role.engine.label()
                        );
                        let width = ui
                            .painter()
                            .layout_no_wrap(
                                label.to_owned(),
                                egui::FontId::proportional(13.5),
                                TEXT,
                            )
                            .size()
                            .x
                            + 38.;
                        let width = width.min(ui.available_width() - 2.);
                        if role.private {
                            icons::private_badge(ui);
                            ui.small(label);
                        } else {
                            edit_role = ui
                                .add_enabled_ui(!busy, |ui| {
                                    action(ui, Icon::Down, label, &tip, width)
                                })
                                .inner;
                        }
                    });
                });
            });
        if steer {
            if let Err(e) = self.engine.steer(id, self.drafts[&id].text.clone()) {
                self.error(e)
            }
            return;
        }
        if replace {
            if let Err(e) = self.send() {
                self.error(e)
            } else {
                self.engine.stop(id, false);
            }
            return;
        }
        if open_session {
            self.select(id);
        }
        if let Some(all) = stop {
            self.engine.stop(id, all);
        }
        if choose || (edit_role && current.is_none()) {
            let name = current
                .map(|i| self.engine.sessions[i].role.name.clone())
                .unwrap_or_else(|| DIRECT.into());
            self.begin(&name)
        } else if edit_role && let Some(i) = current {
            self.editor = Some(Editor {
                role: self.engine.sessions[i].role.clone(),
                session: Some(i),
                new: false,
            });
        }
        if attach {
            self.pick(true)
        }
        if send
            && !sending
            && self.rename.is_none()
            && !self.new
            && self.picker.is_none()
            && self.editor.is_none()
            && let Err(err) = self.send()
        {
            self.error(err)
        }
    }
}
