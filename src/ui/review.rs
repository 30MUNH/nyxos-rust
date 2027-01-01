use super::*;
use crate::project;

/// The diff and the feature branch it is on.
type Loaded = (String, Option<String>);

#[derive(Default)]
pub(super) struct Review {
    session: Option<u64>,
    slot: Option<usize>,
    request: Option<Receiver<Result<Loaded>>>,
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
    ship: Ship,
}
/// The commit and pull request form.
#[derive(Default)]
struct Ship {
    branch: String,
    title: String,
    note: String,
    test: String,
    plain_cost: bool,
    allow_secret: bool,
    proof: Option<project::Proof>,
    /// The diff in the latest commit made here.
    shipped: Option<String>,
    work: Option<Receiver<Result<Done>>>,
    done: String,
}
enum Done {
    Tested(project::Proof),
    Committed(String, String),
    Pushed(Option<String>),
}
fn branch_name(title: &str, id: u64) -> String {
    let words: String = title
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                ' '
            }
        })
        .collect();
    let mut name = words
        .split_whitespace()
        .take(6)
        .collect::<Vec<_>>()
        .join("-");
    name.truncate(40);
    let name = name.trim_matches('-');
    if name.is_empty() {
        format!("nyxos/{id}")
    } else {
        format!("nyxos/{name}-{id}")
    }
}
impl Ship {
    fn fill(&mut self, s: &Session, branch: Option<String>) {
        if self.title.is_empty() {
            self.title = context::truncate(s.display().lines().next().unwrap_or_default(), 70);
        }
        if self.test.is_empty() {
            let last = s.turns.iter().rev().find(|t| !t.required_test.is_empty());
            self.test = last.map(|t| t.required_test.clone()).unwrap_or_default();
        }
        if let Some(branch) = branch {
            self.branch = branch;
        } else if self.branch.is_empty() {
            self.branch = branch_name(&self.title, s.id);
        }
    }
    /// What a reviewer can check. Only a test NyxOS ran on this diff counts.
    fn evidence(&self, s: &Session, patch: &str) -> String {
        let mut text = String::from(t!("### Evidence\n", "### Bằng chứng\n"));
        match self.proof.as_ref().filter(|p| p.patch == patch) {
            Some(p) if p.ok => text.push_str(&tf!(
                "- [x] `{}` passed in {:.1} s. NyxOS ran it on exactly this code.",
                "- [x] `{}` đã qua trong {:.1} giây. NyxOS tự chạy trên đúng mã này.",
                p.command,
                p.seconds
            )),
            Some(p) => text.push_str(&tf!(
                "- [ ] `{}` failed on this diff.",
                "- [ ] `{}` không qua trên diff này.",
                p.command
            )),
            None => text.push_str(t!(
                "- [ ] No test was run on this diff.",
                "- [ ] Chưa chạy test nào trên diff này."
            )),
        }
        text.push_str(&tf!(
            "\n- Turns: {} ({})",
            "\n- Số lượt: {} ({})",
            s.turns.len(),
            s.role.engine.label()
        ));
        let costs: Vec<_> = s.turns.iter().filter_map(|t| t.cost.as_ref()).collect();
        if !self.plain_cost && !costs.is_empty() {
            let usd: f64 = costs.iter().map(|c| c.usd).sum();
            text.push_str(&tf!("\n- AI cost: ${usd:.2}", "\n- Chi phí AI: ${usd:.2}"));
            if costs.len() < s.turns.len() {
                text.push_str(&tf!(
                    " for {} of the turns",
                    " cho {} lượt có giá",
                    costs.len()
                ));
            }
            if costs.iter().any(|c| c.estimated) {
                text.push_str(t!(" (estimate)", " (ước tính)"));
            }
        }
        text
    }
    fn ui(&mut self, ui: &mut egui::Ui, s: &Session, patch: &str) -> Option<String> {
        let mut issue = None;
        if let Some(result) = self.work.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.work = None;
            match result {
                Ok(Done::Tested(proof)) => {
                    self.done.clear();
                    self.proof = Some(proof);
                }
                Ok(Done::Committed(hash, patch)) => {
                    self.done = tf!("Committed {hash}", "Đã commit {hash}");
                    self.shipped = Some(patch);
                }
                Ok(Done::Pushed(page)) => {
                    self.done = match page {
                        Some(url) => {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                            t!(
                                "Pushed. Finish the pull request in your browser.",
                                "Đã đẩy. Hoàn tất pull request trong trình duyệt."
                            )
                        }
                        None => t!(
                            "Pushed. Create the pull request on your Git host.",
                            "Đã đẩy. Tạo pull request trên máy chủ Git của bạn."
                        ),
                    }
                    .into();
                }
                Err(e) => issue = Some(e.to_string()),
            }
        }
        let base = s.worktree.as_ref().map_or("HEAD", |t| t.base.as_str());
        let idle = self.work.is_none() && s.active().is_none();
        let ready = idle && !patch.is_empty();
        ui.horizontal(|ui| {
            let run = ui
                .add_enabled(
                    ready && !self.test.trim().is_empty(),
                    egui::Button::new(t!("Run test", "Chạy test")),
                )
                .on_hover_text(t!(
                    "NyxOS runs this command itself, with your user permissions, for up to 10 minutes.",
                    "NyxOS tự chạy lệnh này bằng quyền người dùng của bạn, tối đa 10 phút."
                ))
                .clicked();
            ui.add_enabled(
                idle,
                egui::TextEdit::singleline(&mut self.test)
                    .hint_text(t!("Test command, for example cargo test", "Lệnh test, ví dụ cargo test"))
                    .desired_width(ui.available_width() - 12.),
            );
            if run {
                let (dir, base) = (s.cwd.clone(), base.to_owned());
                let (patch, test) = (patch.to_owned(), self.test.trim().to_owned());
                self.done = t!("Running the test…", "Đang chạy test…").into();
                self.work = Some(background(ui.ctx(), move || {
                    project::verify(&dir, &base, &patch, &test).map(Done::Tested)
                }));
            }
        });
        if let Some(p) = self.proof.as_ref().filter(|p| p.patch == patch) {
            let (tint, text) = if p.ok {
                (
                    GREEN,
                    tf!(
                        "Passed in {:.1} s on this diff",
                        "Đã qua trong {:.1} giây trên diff này",
                        p.seconds
                    ),
                )
            } else {
                (
                    RED,
                    t!("Failed on this diff", "Không qua trên diff này").into(),
                )
            };
            ui.colored_label(tint, text)
                .on_hover_text(context::truncate(&p.output, 3000));
        }
        ui.horizontal(|ui| {
            let half = (ui.available_width() - 32.) / 2.;
            ui.add_enabled(
                idle,
                egui::TextEdit::singleline(&mut self.title)
                    .hint_text(t!("Title", "Tiêu đề"))
                    .desired_width(half),
            );
            ui.add_enabled(
                idle && self.shipped.is_none(),
                egui::TextEdit::singleline(&mut self.branch)
                    .hint_text(t!("Branch", "Nhánh"))
                    .desired_width(ui.available_width() - 12.),
            );
        });
        ui.add_enabled(
            idle,
            egui::TextEdit::multiline(&mut self.note)
                .hint_text(t!(
                    "What changed and why (optional)",
                    "Thay đổi gì và vì sao (không bắt buộc)"
                ))
                .desired_rows(2)
                .desired_width(ui.available_width() - 12.),
        );
        let evidence = self.evidence(s, self.shipped.as_deref().unwrap_or(patch));
        ui.collapsing(
            t!(
                "Evidence added to the pull request",
                "Bằng chứng thêm vào pull request"
            ),
            |ui| {
                ui.label(&evidence);
                let mut cost = !self.plain_cost;
                ui.checkbox(&mut cost, t!("Include the AI cost", "Kèm chi phí AI"));
                self.plain_cost = !cost;
            },
        );
        let secret = self.shipped.is_none() && context::redact(patch) != patch;
        if secret {
            ui.colored_label(
                GOLD,
                t!(
                    "The diff contains text that looks like a password or key.",
                    "Diff có nội dung giống mật khẩu hoặc khóa."
                ),
            );
            ui.checkbox(
                &mut self.allow_secret,
                t!(
                    "I checked it. It is safe to commit.",
                    "Tôi đã kiểm tra, có thể commit."
                ),
            );
        }
        ui.horizontal_wrapped(|ui| {
            let fresh = self.shipped.as_deref() != Some(patch);
            let named = !self.title.trim().is_empty() && !self.branch.trim().is_empty();
            if ui
                .add_enabled(ready && fresh && named && (!secret || self.allow_secret), primary(t!("Commit", "Commit")))
                .on_hover_text(t!(
                    "Commits exactly this diff on the branch. Git hooks do not run.",
                    "Commit đúng diff này vào nhánh. Git hook không chạy."
                ))
                .clicked()
            {
                let (dir, base, patch) = (s.cwd.clone(), base.to_owned(), patch.to_owned());
                let branch = self.branch.trim().to_owned();
                let message = format!("{}\n\n{}", self.title.trim(), self.note.trim());
                self.work = Some(background(ui.ctx(), move || {
                    project::commit(&dir, &base, &patch, &branch, message.trim()).map(|hash| Done::Committed(hash, patch))
                }));
            }
            if ui
                .add_enabled(
                    idle && self.shipped.is_some() && named,
                    egui::Button::new(t!("Push and open pull request", "Đẩy và mở pull request")),
                )
                .on_hover_text(t!(
                    "Uploads the branch to the remote, then opens the prefilled page in your browser.",
                    "Tải nhánh lên remote, rồi mở trang đã điền sẵn trong trình duyệt."
                ))
                .clicked()
            {
                let (dir, branch) = (s.cwd.clone(), self.branch.trim().to_owned());
                let title = self.title.trim().to_owned();
                let body = format!("{}\n\n{evidence}", self.note.trim());
                self.done = t!("Pushing…", "Đang đẩy…").into();
                self.work = Some(background(ui.ctx(), move || {
                    project::publish(&dir, &branch, &title, body.trim()).map(Done::Pushed)
                }));
            }
            if self.work.is_some() {
                ui.spinner();
            }
            ui.small(&self.done);
        });
        if issue.is_some() {
            self.done.clear();
        }
        issue
    }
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
                    Ok((data, branch)) => {
                        r.issue.clear();
                        r.ship.fill(s, branch);
                        if !data.is_empty() && data != r.patch {
                            r.ship.shipped = None;
                            r.ship.done.clear();
                        }
                        r.ship.allow_secret = false;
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
                r.request = Some(background(ui.ctx(), move || {
                    Ok((project::diff(&dir, &base)?, project::feature_branch(&dir)))
                }));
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
        if r.source && (!files.is_empty() || r.ship.shipped.is_some()) {
            let shown = ui.collapsing(
                t!("Commit and pull request", "Commit và pull request"),
                |ui| r.ship.ui(ui, s, &r.patch),
            );
            if let Some(issue) = shown.body_returned.flatten() {
                r.issue = issue;
            }
        }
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
                    .desired_width((ui.available_width() - 224.).max(50.)),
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
