use super::*;
use crate::project;

#[derive(Default)]
pub(super) struct Review {
    session: Option<u64>,
    slot: Option<usize>,
    request: Option<Receiver<Result<String>>>,
    patch: String,
    file: usize,
    confirm: Option<bool>,
    source: bool,
    comment: String,
    selected_line: String,
    start: Option<usize>,
    range: Option<(usize, usize)>,
    batch: Vec<String>,
    issue: String,
}
impl Review {
    pub fn choose(&mut self, id: u64, slot: usize) {
        *self = Self {
            session: Some(id),
            slot: Some(slot),
            ..Default::default()
        };
    }
}
impl Desktop {
    pub(super) fn check_patch(&mut self) {
        let Some((id, rx)) = &self.applying else {
            return;
        };
        let id = *id;
        let result = match rx.try_recv() {
            Ok(res) => res,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(_) => Err(anyhow::anyhow!(t!(
                "Check the Git state before trying again.",
                "Kiểm tra trạng thái Git trước khi thử lại."
            ))),
        };
        self.applying = None;
        match result {
            Ok(()) => {
                if self.review.session == Some(id) && self.review.source {
                    self.review = Review::default();
                }
                self.note(tf!(
                    "#{id} · Git applied the changes. Reload the diff to check.",
                    "#{id} · Git đã áp dụng thay đổi. Tải lại diff để kiểm tra."
                ));
            }
            Err(e) => self.error(e.context(tf!("Session #{id}", "Phiên #{id}"))),
        }
    }
    pub(super) fn review_ui(&mut self, ui: &mut egui::Ui) {
        let Some(i) = self.engine.selected() else {
            ui.label(t!(
                "Choose a session to see its changes.",
                "Chọn phiên để xem thay đổi."
            ));
            return;
        };
        let s = &self.engine.sessions[i];
        let id = s.id;
        let r = &mut self.review;
        if r.session != Some(id) {
            *r = Review {
                session: Some(id),
                slot: s.turns.len().checked_sub(1),
                ..Default::default()
            };
        }
        let base = s
            .worktree
            .as_ref()
            .map_or("HEAD", |tree| tree.base.as_str());
        if let Some((pending, _)) = &self.applying {
            ui.small(tf!(
                "Checking and applying patch #{pending}…",
                "Đang kiểm tra và áp dụng patch #{pending}…"
            ));
        }
        if let Some(rx) = &r.request {
            if let Ok(result) = rx.try_recv() {
                r.request = None;
                match result {
                    Ok(data) => {
                        r.issue.clear();
                        r.patch = data;
                        r.file = 0;
                        r.source = true;
                    }
                    Err(err) => r.issue = err.to_string(),
                }
            } else {
                ui.small(t!("Reading Git…", "Đang đọc Git…"));
            }
        }
        ui.horizontal_wrapped(|ui| {
            if let Some(tree) = &s.worktree {
                ui.colored_label(
                    ACCENT,
                    format!("Worktree · {}", context::truncate(&tree.base, 8)),
                )
                .on_hover_text(tree.source.display().to_string());
            }
            ui.add(
                egui::Label::new(
                    RichText::new(s.cwd.display().to_string())
                        .size(13.)
                        .color(MUTED),
                )
                .truncate(),
            );
        });
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    r.request.is_none() && self.applying.is_none(),
                    egui::Button::new(t!("Load Git diff", "Tải diff Git")),
                )
                .clicked()
            {
                let dir = s.cwd.clone();
                let base = base.to_owned();
                r.confirm = None;
                r.selected_line.clear();
                r.start = None;
                r.request = Some(background(ui.ctx(), move || project::diff(&dir, &base)));
            }
            egui::ComboBox::from_id_salt("turn")
                .selected_text(if r.source {
                    t!("Current folder", "Thư mục hiện tại").to_string()
                } else {
                    tf!("Turn {}", "Lượt {}", r.slot.map_or(0, |n| n + 1))
                })
                .show_ui(ui, |ui| {
                    for (n, t) in s.turns.iter().enumerate().rev() {
                        if ui
                            .selectable_label(
                                !r.source && r.slot == Some(n),
                                format!("{}   {}", n + 1, context::truncate(&t.text, 40)),
                            )
                            .clicked()
                        {
                            r.source = false;
                            r.slot = Some(n);
                            r.confirm = None;
                            r.selected_line.clear();
                            r.start = None;
                            r.file = 0;
                        }
                    }
                });
            if ui.button(t!("Open VS Code", "Mở VS Code")).clicked() {
                open_code(&s.cwd);
            }
        });
        if !r.issue.is_empty() {
            ui.colored_label(RED, &r.issue);
        }
        let turn = r.slot.and_then(|n| s.turns.get(n));
        let raw = if r.source {
            r.patch.as_str()
        } else {
            turn.map_or("", |t| t.diff.as_str())
        };
        let files = raw
            .split_inclusive('\n')
            .scan(0usize, |start, line| {
                let offset = *start;
                *start += line.len();
                Some((offset, line))
            })
            .filter(|(_, line)| line.starts_with("diff --git "))
            .collect::<Vec<_>>();
        let mut draft = false;
        if files.is_empty() {
            ui.add_space(16.);
            ui.label(if r.source {
                t!(
                    "Git has no changes to review.",
                    "Git không có thay đổi để duyệt."
                )
            } else {
                t!(
                    "This turn has no diff. Click Load Git diff to check the folder.",
                    "Lượt này chưa có diff. Bấm Tải diff Git để kiểm tra thư mục."
                )
            });
            if let Some(t) = turn {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for e in t
                        .entries
                        .iter()
                        .filter(|e| matches!(e.kind.as_str(), "error" | "tool" | "running"))
                    {
                        ui.add(
                            egui::Label::new(RichText::new(&e.text).monospace().size(12.5)).wrap(),
                        );
                    }
                });
            }
            return;
        }
        if let Some(t) = turn {
            ui.collapsing(
                t!(
                    "This turn's commands and test results",
                    "Lệnh và kết quả kiểm tra của lượt"
                ),
                |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("review-tools")
                        .max_height(100.)
                        .show(ui, |ui| {
                            for e in t
                                .entries
                                .iter()
                                .filter(|e| matches!(e.kind.as_str(), "tool" | "running" | "error"))
                            {
                                ui.add(
                                    egui::Label::new(RichText::new(&e.text).monospace().size(12.5))
                                        .wrap(),
                                );
                            }
                        });
                },
            );
        }
        r.file = r.file.min(files.len() - 1);
        ui.horizontal_wrapped(|ui| {
            ui.label(tf!("{} files", "{} tệp", files.len()));
            egui::ComboBox::from_id_salt("file")
                .width(260.)
                .selected_text(filename(files[r.file].1))
                .show_ui(ui, |ui| {
                    for (k, (_, line)) in files.iter().enumerate() {
                        if ui
                            .selectable_value(&mut r.file, k, filename(line))
                            .clicked()
                        {
                            r.confirm = None;
                            r.selected_line.clear();
                            r.start = None;
                        }
                    }
                });
            if r.source
                && s.worktree.is_some()
                && !s.role.read_only
                && s.active().is_none()
                && r.request.is_none()
                && self.applying.is_none()
            {
                if ui
                    .button(t!("Apply to original", "Áp dụng về gốc"))
                    .clicked()
                {
                    r.confirm = Some(false);
                }
                if ui
                    .button(t!("Undo in worktree", "Hoàn tác tại worktree"))
                    .clicked()
                {
                    r.confirm = Some(true);
                }
            }
        });
        let file = &raw[files[r.file].0..files.get(r.file + 1).map_or(raw.len(), |f| f.0)];
        if let Some(reverse) = r.confirm
            && self.applying.is_none()
            && let Some(tree) = s.worktree.clone()
            && r.source
            && s.active().is_none()
            && !s.role.read_only
        {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    GOLD,
                    if reverse {
                        t!(
                            "Undo this file in the worktree?",
                            "Hoàn tác tệp này trong worktree?"
                        )
                    } else {
                        t!(
                            "Write this file's patch to the original project?",
                            "Ghi patch tệp này vào dự án gốc?"
                        )
                    },
                );
                if ui.button(t!("Confirm", "Xác nhận")).clicked() {
                    let dir = s.cwd.clone();
                    let patch = raw.to_owned();
                    let file = file.to_owned();
                    self.applying = Some((
                        id,
                        background(ui.ctx(), move || {
                            project::apply(&dir, &tree, &patch, &file, reverse)
                        }),
                    ));
                    r.confirm = None;
                }
                if ui.button(t!("Cancel", "Hủy")).clicked() {
                    r.confirm = None;
                }
            });
        }
        let text = context::redact(file);
        let lines = text.lines().collect::<Vec<_>>();
        let height = (ui.available_height() - 154.).max(70.);
        egui::Frame::NONE
            .fill(PANEL)
            .corner_radius(10.)
            .inner_margin(10)
            .show(ui, |ui| {
                egui::ScrollArea::both()
                    .id_salt((id, r.file, r.slot, r.source))
                    .max_height(height)
                    .auto_shrink([false, false])
                    .show_rows(ui, 18., lines.len(), |ui, rows| {
                        for n in rows {
                            let line = lines[n];
                            let color = match line.as_bytes().first() {
                                Some(b'+') => GREEN,
                                Some(b'-') => RED,
                                Some(b'@') => ACCENT,
                                _ => SECONDARY,
                            };
                            let selected = r.start.is_some()
                                && r.range.is_some_and(|(lo, hi)| lo <= n && n <= hi);
                            if ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(format!("{:4}   {}", n + 1, line))
                                            .background_color(if selected {
                                                HOVER
                                            } else {
                                                Color32::TRANSPARENT
                                            })
                                            .monospace()
                                            .color(color),
                                    )
                                    .extend()
                                    .sense(egui::Sense::click()),
                                )
                                .on_hover_text(t!("Comment on this line", "Góp ý dòng này"))
                                .clicked()
                            {
                                let start = if ui.input(|input| input.modifiers.shift) {
                                    r.start.unwrap_or(n).min(lines.len() - 1)
                                } else {
                                    r.start = Some(n);
                                    n
                                };
                                let (lo, hi) = (start.min(n), start.max(n));
                                r.range = Some((lo, hi));
                                let excerpt = lines[lo..=hi.min(lo + 12)].join("\n");
                                r.selected_line = tf!(
                                    "{} · diff lines {}–{} · {}",
                                    "{} · dòng diff {}–{} · {}",
                                    filename(files[r.file].1),
                                    lo + 1,
                                    hi + 1,
                                    context::truncate(&excerpt, 600)
                                );
                            }
                        }
                    });
            });
        ui.add(
            egui::Label::new(
                RichText::new(if r.selected_line.is_empty() {
                    t!(
                        "Choose a line · Shift + click to select a range",
                        "Chọn dòng · Shift + nhấp để chọn cả đoạn"
                    )
                } else {
                    &r.selected_line
                })
                .size(13.)
                .color(MUTED),
            )
            .truncate(),
        );
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut r.comment)
                    .hint_text(t!("Describe the change you want…", "Yêu cầu chỉnh sửa…"))
                    .desired_width((ui.available_width() - 192.).max(50.)),
            );
            if ui
                .add_enabled(
                    !r.comment.trim().is_empty(),
                    egui::Button::new(t!("Add", "Thêm")),
                )
                .clicked()
            {
                r.batch
                    .push(format!("{}\n{}", r.selected_line, r.comment.trim()));
                r.comment.clear();
                r.selected_line.clear();
                r.start = None;
            }
            draft = ui
                .add_enabled(
                    !r.comment.trim().is_empty() || !r.batch.is_empty(),
                    egui::Button::new(t!("Compose together", "Soạn chung")),
                )
                .clicked();
        });
        let mut remove = None;
        ui.horizontal_wrapped(|ui| {
            if !r.batch.is_empty() {
                ui.menu_button(tf!("{} comments", "{} nhận xét", r.batch.len()), |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(210.)
                        .show(ui, |ui| {
                            ui.set_max_width(380.);
                            for (n, note) in r.batch.iter().enumerate() {
                                ui.push_id(n, |ui| {
                                    ui.label(note);
                                    if ui.small_button(t!("Remove", "Bỏ")).clicked() {
                                        remove = Some(n)
                                    }
                                });
                            }
                        });
                });
                if ui
                    .add_enabled(
                        r.comment.trim().is_empty(),
                        primary(t!("Send in one turn", "Gửi một lượt")),
                    )
                    .clicked()
                {
                    match self.engine.enqueue(id, r.batch.join("\n\n"), vec![]) {
                        Ok(()) => r.batch.clear(),
                        Err(e) => r.issue = e.to_string(),
                    }
                }
            }
        });
        if let Some(n) = remove {
            r.batch.remove(n);
        }
        if draft {
            let d = self.drafts.entry(id).or_default();
            if !r.comment.trim().is_empty() {
                r.batch.push(format!("{}\n{}", r.selected_line, r.comment));
            }
            d.text.push_str(&format!("\n{}", r.batch.join("\n\n")));
            r.batch.clear();
            self.recovery.dirty = Some(Instant::now());
            r.comment.clear();
            self.select(id)
        }
    }
}
fn filename(header: &str) -> &str {
    header
        .trim()
        .rsplit_once(" b/")
        .map_or(header.trim(), |(_, path)| path)
}
pub(super) fn open_code(path: &std::path::Path) {
    let path = path.to_owned();
    std::thread::spawn(move || {
        let _ = crate::platform::command("code")
            .arg("--reuse-window")
            .arg(path)
            .status();
    });
}
