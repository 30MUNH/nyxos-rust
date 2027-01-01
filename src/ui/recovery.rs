use super::*;
use std::time::Duration;

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct State {
    pub drafts: HashMap<u64, Draft>,
    pub view: View,
}
#[derive(Default)]
pub(super) struct Recovery {
    pub dirty: Option<Instant>,
    pub view: Option<View>,
    pub damaged: bool,
    pending: Vec<(u64, Status)>,
    due: Option<Instant>,
    notice: Option<Receiver<Result<()>>>,
}
fn access_notice(engine: &Engine, id: u64, status: &Status) -> Option<String> {
    if *status != Status::Blocked {
        return None;
    }
    let session = &engine.sessions[engine.index(id)?];
    let issue = session.turns[session.blocked()?].access_issue()?;
    Some(tf!(
        "#{id} · {} · {} · Queue paused",
        "#{id} · {} · {} · Hàng chờ tạm dừng",
        session.role.engine.label(),
        issue.label()
    ))
}

impl Desktop {
    pub(super) fn access_toast(&mut self, ctx: &egui::Context) {
        if !self.engine.alerts.is_empty()
            && ctx.input(|i| i.focused)
            && let Some(message) = self
                .engine
                .alerts
                .iter()
                .find_map(|(id, status)| access_notice(&self.engine, *id, status))
        {
            self.note(tf!(
                "{message} · Ctrl+J → Needs attention",
                "{message} · Ctrl+J → Cần xử lý"
            ));
        }
    }
    pub(super) fn persist(&mut self) {
        if self.recovery.damaged {
            return;
        }
        let drafts = self
            .drafts
            .iter()
            .filter(|(_, d)| !d.text.is_empty() || !d.files.is_empty())
            .filter(|(id, _)| {
                !self
                    .engine
                    .index(**id)
                    .is_some_and(|i| self.engine.sessions[i].role.private)
            })
            .collect::<HashMap<_, _>>();
        let result = (|| -> Result<()> {
            let data = serde_json::to_vec(&serde_json::json!({"drafts":drafts,"view":self.view}))?;
            store::atomic(&self.engine.store.dir.join("workspace.json"), &data)
        })();
        self.recovery.dirty = None;
        if let Err(e) = result {
            self.error(e);
        }
    }
    pub(super) fn sync_workspace(&mut self, ctx: &egui::Context) {
        if self.recovery.view != Some(self.view) {
            self.recovery.view = Some(self.view);
            self.recovery.dirty = Some(Instant::now());
        }
        if let Some(changed) = self.recovery.dirty {
            let wait = Duration::from_millis(650).saturating_sub(changed.elapsed());
            if wait.is_zero() {
                self.persist();
            } else {
                ctx.request_repaint_after(wait);
            }
        }
        if let Some(rx) = &self.recovery.notice
            && let Ok(result) = rx.try_recv()
        {
            self.recovery.notice = None;
            if let Err(e) = result {
                self.note(e.to_string());
            }
        }
        let state = &mut self.recovery;
        if ctx.input(|i| i.focused) || !self.engine.settings.notifications {
            state.pending.clear();
            state.due = None;
            self.engine.alerts.clear();
        } else if !self.engine.alerts.is_empty() {
            state.pending.append(&mut self.engine.alerts);
            state
                .pending
                .sort_by_key(|(_, status)| *status != Status::Blocked);
            state
                .due
                .get_or_insert_with(|| Instant::now() + Duration::from_millis(300));
        }
        if let Some(due) = state.due {
            if due > Instant::now() {
                ctx.request_repaint_after(due.saturating_duration_since(Instant::now()));
            } else if state.notice.is_none() {
                let body = state
                    .pending
                    .iter()
                    .take(5)
                    .map(|(id, status)| {
                        access_notice(&self.engine, *id, status)
                            .unwrap_or_else(|| format!("#{id} · {}", status.label()))
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                let count = state.pending.len();
                state.pending.clear();
                state.due = None;
                #[cfg(windows)]
                {
                    ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(
                        egui::UserAttentionType::Informational,
                    ));
                    self.note(tf!("{count} updates · {body}", "{count} cập nhật · {body}"));
                }
                #[cfg(unix)]
                {
                    state.notice = Some(background(ctx, move || {
                        let title = tf!("NyxOS · {count} updates", "NyxOS · {count} cập nhật");
                        #[cfg(target_os = "macos")]
                        let mut cmd = {
                            let mut cmd = std::process::Command::new("/usr/bin/osascript");
                            cmd.args([
                                "-e",
                                "on run argv",
                                "-e",
                                "display notification (item 2 of argv) with title (item 1 of argv)",
                                "-e",
                                "end run",
                                "--",
                            ]);
                            cmd
                        };
                        #[cfg(not(target_os = "macos"))]
                        let mut cmd = {
                            let mut cmd = crate::platform::command("notify-send");
                            cmd.args(["-a", "NyxOS", "-t", "6000"]);
                            cmd
                        };
                        let out = crate::process::output(cmd.arg(title).arg(body), 6)?;
                        anyhow::ensure!(
                            out.status.success(),
                            t!(
                                "The desktop notification could not be sent",
                                "Không gửi được thông báo desktop"
                            )
                        );
                        Ok(())
                    }));
                }
            }
        }
    }
    pub(super) fn recovery_ui(&mut self, ui: &mut egui::Ui) {
        let mut resume = None;
        let mut dismiss = None;
        let mut open = None;
        ui.label(t!(
            "Check the log and changed files before sending an interrupted request again.",
            "Kiểm tra nhật ký và tệp đã thay đổi trước khi gửi lại lệnh bị gián đoạn."
        ));
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            let mut empty = true;
            for (i, s) in self.engine.sessions.iter().enumerate() {
                if self
                    .drafts
                    .get(&s.id)
                    .is_some_and(|d| !d.text.is_empty() || !d.files.is_empty())
                {
                    empty = false;
                    if ui
                        .button(tf!(
                            "#{} · Open draft   {}",
                            "#{} · Mở nháp   {}",
                            s.id,
                            context::truncate(s.display(), 68)
                        ))
                        .clicked()
                    {
                        open = Some((s.id, Pane::Chat));
                    }
                }
                for (n, t) in s.turns.iter().enumerate().filter(|(_, t)| t.interrupted) {
                    empty = false;
                    ui.push_id((i, n), |ui| {
                        ui.label(
                            RichText::new(tf!(
                                "#{} · {}   ·   Turn {}   ·   {}s",
                                "#{} · {}   ·   Lượt {}   ·   {}s",
                                s.id,
                                s.role.name,
                                n + 1,
                                t.elapsed / 1000
                            ))
                            .color(GOLD),
                        );
                        ui.label(context::truncate(&t.text, 280));
                        ui.horizontal_wrapped(|ui| {
                            if ui.button(t!("View log", "Xem nhật ký")).clicked() {
                                open = Some((s.id, Pane::Trace));
                            }
                            if ui.button(t!("Open session", "Mở phiên")).clicked() {
                                open = Some((s.id, Pane::Chat));
                            }
                            let free = self
                                .drafts
                                .get(&s.id)
                                .is_none_or(|d| d.text.is_empty() && d.files.is_empty());
                            if ui
                                .add_enabled(
                                    free,
                                    egui::Button::new(t!("Copy to draft", "Chép về nháp")),
                                )
                                .on_disabled_hover_text(t!(
                                    "This session already has a draft",
                                    "Phiên đã có nháp"
                                ))
                                .clicked()
                            {
                                resume = Some((i, n));
                            }
                            if ui.button(t!("Mark as handled", "Đã xử lý")).clicked() {
                                dismiss = Some((i, n));
                            }
                        });
                        ui.separator();
                    });
                }
            }
            if empty {
                ui.colored_label(
                    MUTED,
                    t!(
                        "No drafts or interrupted turns.",
                        "Chưa có nháp hoặc lượt bị gián đoạn."
                    ),
                );
            }
        });
        if let Some((i, n)) = resume {
            let s = &self.engine.sessions[i];
            let t = &s.turns[n];
            self.drafts.insert(
                s.id,
                Draft {
                    text: t.text.clone(),
                    files: t.files.clone(),
                },
            );
            self.recovery.dirty = Some(Instant::now());
            open = Some((s.id, Pane::Chat));
        }
        if let Some((i, n)) = dismiss {
            self.engine.sessions[i].turns[n].interrupted = false;
            self.engine.save(i);
        }
        if let Some((id, pane)) = open {
            self.engine.select(id);
            self.open_pane(pane);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_explains_access_failure_and_silence_without_exposing_prompt() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let ctx = egui::Context::default();
        let mut engine = Engine::open(temp.path().join("data"), PathBuf::from("unused"))?;
        let role = roster().remove(0);
        let id = engine.create(None, role.clone(), None)?;
        engine.select(id);
        let mut turn = Turn::new("private prompt".into(), vec![], &role);
        turn.status = Status::Blocked;
        turn.limit = Some(Limit::Access(AccessIssue::Login));
        engine.sessions[0].turns.push(turn);
        engine.alerts.push((id, Status::Blocked));
        let mut desktop = Desktop::with_engine(&ctx, engine, None)?;
        desktop.select(id);
        let render = |desktop: &mut Desktop| {
            let output = test_frame(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(448., 580.),
                    )),
                    focused: true,
                    ..Default::default()
                },
                |ui| {
                    desktop.access_toast(ui.ctx());
                    egui::CentralPanel::default().show(ui, |ui| desktop.conversation(ui));
                },
            );
            output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(t) => Some(t.galley.text()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        let _ = render(&mut desktop);
        let text = render(&mut desktop);
        for label in [
            t!("Codex · Sign-in needed", "Codex · Cần đăng nhập lại"),
            t!("Queue paused", "Hàng chờ tạm dừng"),
            "codex login",
            t!("Retry", "Thử lại"),
            t!("Skip turn", "Bỏ lượt"),
            t!("AI connections", "Kết nối AI"),
        ] {
            assert!(text.contains(label), "{label} not in {text}");
        }
        assert!(
            !text.contains(t!("Resets", "Giờ đặt lại"))
                && !text.contains(t!("Waiting for limit", "Chờ hạn mức"))
        );
        let notice = access_notice(&desktop.engine, id, &Status::Blocked).unwrap();
        assert!(
            notice.contains("Codex") && notice.contains(t!("Sign-in needed", "Cần đăng nhập lại"))
        );
        assert!(!notice.contains("private prompt"));
        assert!(desktop.notice.as_ref().unwrap().0.contains(&notice));
        desktop.engine.alerts.clear();
        desktop.view = View::Office;
        let office = test_frame(&ctx, egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| desktop.composer_ui(ui));
        });
        assert!(office.shapes.iter().any(
            |shape| matches!(&shape.shape, egui::Shape::Text(t) if t.galley.text() == t!("Open session", "Mở phiên"))
        ));
        desktop.select(id);
        let turn = &mut desktop.engine.sessions[0].turns[0];
        turn.status = Status::Running;
        turn.limit = None;
        desktop
            .engine
            .timers
            .insert(id, Instant::now() - Duration::from_secs(40));
        assert!(render(&mut desktop).contains(t!("has not sent an update", "chưa gửi cập nhật")));
        desktop.engine.sessions[0].turns[0].elapsed = 39000;
        assert!(!render(&mut desktop).contains(t!("has not sent an update", "chưa gửi cập nhật")));
        desktop.engine.sessions[0].turns[0].elapsed = 0;
        desktop.engine.sessions[0].turns[0].status = Status::Waiting;
        assert!(!render(&mut desktop).contains(t!("has not sent an update", "chưa gửi cập nhật")));
        Ok(())
    }
}
