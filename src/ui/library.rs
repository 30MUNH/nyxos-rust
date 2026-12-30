use super::*;
use crate::history;
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

type SearchResult = (Vec<(u64, String)>, usize);
#[derive(Default)]
pub(super) struct Library {
    project: PathBuf,
    note: String,
    edit: Option<usize>,
    category: usize,
    pub focus: bool,
    query: String,
    active: String,
    local: bool,
    results: Vec<(u64, String)>,
    search: Option<Receiver<Result<SearchResult>>>,
    cancel: Arc<AtomicBool>,
    error: String,
}

impl Drop for Library {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

fn excerpt(body: &str, query: &str) -> Option<String> {
    let folded = sessions::folded(body);
    let offset = folded.find(query)?;
    let n = folded[..offset].chars().count();
    let snippet = body
        .chars()
        .skip(n.saturating_sub(45))
        .take(178)
        .collect::<String>();
    Some(context::redact(&snippet).replace(['\n', '\r'], " "))
}

fn turn_hit(t: &Turn, q: &str) -> Option<String> {
    excerpt(&t.text, q).or_else(|| t.entries.iter().rev().find_map(|e| excerpt(&e.text, q)))
}

fn history_hit(
    root: &Path,
    snapshot: &Snapshot,
    q: &str,
    cancel: &AtomicBool,
) -> Result<Option<String>> {
    use std::io::{BufRead, BufReader};
    let source = snapshot.file(root)?;
    let index = root.join("search-v1");
    let file = index.join(format!("{}.txt", snapshot.digest));
    if snapshot.digest.len() == 64 && snapshot.digest.bytes().all(|b| b.is_ascii_hexdigit()) {
        if file.is_file() && !file.is_symlink() {
            for row in BufReader::new(std::fs::File::open(&file)?).lines() {
                if cancel.load(Ordering::Relaxed) {
                    return Ok(None);
                }
                let row = row?;
                if let Some((folded, original)) = row.split_once('\t')
                    && folded.contains(q)
                {
                    return Ok(excerpt(original, q));
                }
            }
            return Ok(None);
        }
        store::private_dir(&index)?;
        use std::io::Write;
        let mut tmp = tempfile::NamedTempFile::new_in(&index)?;
        let mut output = std::io::BufWriter::new(tmp.as_file_mut());
        let mut found = None;
        for m in history::load_cancellable(&source, snapshot.engine, cancel)? {
            let line = m.text.replace(['\t', '\n', '\r'], " ");
            let normalized = sessions::folded(&line);
            if found.is_none() && normalized.contains(q) {
                found = excerpt(&line, q);
            }
            if cancel.load(Ordering::Relaxed) {
                return Ok(None);
            }
            writeln!(output, "{normalized}\t{line}")?;
        }
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        output.flush()?;
        drop(output);
        tmp.persist(&file)?;
        return Ok(found);
    }
    Ok(history::load_cancellable(&source, snapshot.engine, cancel)?
        .iter()
        .find_map(|m| excerpt(&m.text, q)))
}

impl Desktop {
    pub(super) fn memory_ui(&mut self, ui: &mut egui::Ui) {
        let Some(i) = self.engine.selected() else {
            ui.label(t!(
                "Choose a session to keep notes for its project.",
                "Chọn phiên để ghi nhớ theo dự án."
            ));
            return;
        };
        let s = &self.engine.sessions[i];
        let project = s.project().to_owned();
        let l = &mut self.library;
        if l.project != project {
            l.project = project.clone();
            l.edit = None;
            l.note.clear();
        }
        let categories = CATEGORIES.map(|c| c[usize::from(crate::lang::vi())]);
        ui.label(RichText::new(project.display().to_string()).color(SECONDARY));
        let included = self.engine.settings.project_context(&project);
        let mut save = false;
        let mut delete = None;
        let notes = &mut self.engine.settings.notes;
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("category")
                .selected_text(categories[l.category])
                .show_ui(ui, |ui| {
                    for (k, c) in categories.iter().enumerate() {
                        ui.selectable_value(&mut l.category, k, *c);
                    }
                });
            if let Some(answer) = s.turns.last().map(Turn::answer).filter(|v| !v.is_empty())
                && ui
                    .button(t!("From latest answer", "Từ trả lời gần nhất"))
                    .clicked()
            {
                l.note = context::truncate(&context::redact(answer), 1020);
            }
            ui.colored_label(
                MUTED,
                tf!(
                    "Auto-send   {} / 2048 bytes",
                    "Tự gửi   {} / 2048 byte",
                    included.len()
                ),
            );
        });
        ui.add(
            egui::TextEdit::multiline(&mut l.note)
                .desired_rows(3)
                .desired_width(f32::INFINITY)
                .hint_text(t!(
                    "Notes stay on this machine. Turn on Auto-send for each one.",
                    "Ghi chú chỉ lưu trên máy. Bật Tự gửi riêng cho từng mục."
                )),
        );
        ui.horizontal(|ui| {
            let label = if l.edit.is_some() {
                t!("Update", "Cập nhật")
            } else {
                t!("Save note", "Lưu ghi chú")
            };
            if ui
                .add_enabled(
                    !l.note.trim().is_empty() && l.note.len() <= 1800,
                    primary(label),
                )
                .clicked()
            {
                let mut note = Note {
                    project: project.clone(),
                    category: categories[l.category].into(),
                    text: context::redact(l.note.trim()),
                    source: s.id,
                    updated: chrono::Utc::now().timestamp(),
                    include: false,
                };
                if let Some(n) = l.edit.take() {
                    note.include = notes[n].include;
                    notes[n] = note;
                } else {
                    notes.push(note);
                }
                l.note.clear();
                save = true;
            }
            if ui.button(t!("Clear draft", "Xóa nháp")).clicked() {
                l.note.clear();
                l.edit = None;
            }
            if l.note.len() > 1800 {
                ui.colored_label(
                    RED,
                    t!("Up to 1,800 bytes per note", "Tối đa 1.800 byte mỗi mục"),
                );
            }
        });
        if !included.is_empty() {
            ui.collapsing(
                t!(
                    "Sent with the next request · newest notes first",
                    "Nội dung kèm lệnh tiếp theo · ưu tiên ghi chú mới"
                ),
                |ui| {
                    ui.label(&included);
                },
            );
        }
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (n, m) in notes
                .iter_mut()
                .enumerate()
                .rev()
                .filter(|(_, m)| m.project == project)
            {
                ui.push_id(n, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&m.category).font(bold(14.)).color(ACCENT));
                        let date = chrono::DateTime::from_timestamp(m.updated, 0)
                            .map(|d| d.format("%d/%m/%Y").to_string())
                            .unwrap_or_default();
                        ui.small(format!("#{} · {date}", m.source));
                        save |= ui
                            .checkbox(&mut m.include, t!("Auto-send", "Tự gửi"))
                            .changed();
                        if ui.button(t!("Edit", "Sửa")).clicked() {
                            l.edit = Some(n);
                            l.note = m.text.clone();
                            l.category = categories
                                .iter()
                                .position(|c| *c == m.category)
                                .unwrap_or(0);
                        }
                        if ui.button(t!("Delete", "Xóa")).clicked() {
                            delete = Some(n);
                        }
                    });
                    ui.label(&m.text);
                    ui.separator();
                });
            }
        });
        if let Some(n) = delete {
            notes.remove(n);
            l.edit = None;
            save = true;
        }
        if save {
            self.engine.save_config()
        }
    }

    pub(super) fn search_ui(&mut self, ui: &mut egui::Ui) {
        let l = &mut self.library;
        let mut submit = false;
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut l.query)
                    .desired_width((ui.available_width() - 230.).max(80.))
                    .hint_text(t!(
                        "Find messages, commands, errors…",
                        "Tìm tin nhắn, lệnh, lỗi…"
                    )),
            );
            if std::mem::take(&mut l.focus) {
                r.request_focus();
            }
            submit = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            ui.checkbox(&mut l.local, t!("Same project", "Cùng dự án"));
            submit |= ui.add(primary(t!("Search", "Tìm"))).clicked();
        });
        if submit && !l.query.trim().is_empty() {
            l.cancel.store(true, Ordering::Relaxed);
            l.cancel = Default::default();
            let cancel = l.cancel.clone();
            l.active = l.query.trim().to_string();
            let q = sessions::folded(&l.active);
            let cwd = self
                .engine
                .selected()
                .map(|i| self.engine.sessions[i].project());
            let root = self.engine.store.dir.clone();
            let mut sources = Vec::new();
            l.results.clear();
            l.error.clear();
            for s in &self.engine.sessions {
                if l.local && Some(s.project()) != cwd {
                    continue;
                }
                if let Some(text) = excerpt(s.display(), &q) {
                    l.results.push((s.id, text));
                    continue;
                }
                // Read completed turns from the atomic session files off the UI thread.
                // Only the active turn can have unsaved tool events.
                if let Some(n) = s.active()
                    && let Some(hit) = turn_hit(&s.turns[n], &q)
                {
                    l.results.push((s.id, hit));
                } else {
                    sources.push((s.id, !s.turns.is_empty(), s.snapshot.clone()));
                }
            }
            l.search = Some(background(ui.ctx(), move || {
                let mut hits = vec![];
                let mut skipped = 0;
                for (id, has_turns, snapshot) in sources {
                    if cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    if has_turns {
                        let path = root.join(format!("sessions/{id}.json"));
                        match store::read::<Session>(&path) {
                            Ok(s) => {
                                if let Some(hit) =
                                    s.turns.iter().rev().find_map(|t| turn_hit(t, &q))
                                {
                                    hits.push((id, hit));
                                    continue;
                                }
                            }
                            Err(_) => {
                                skipped += 1;
                                continue;
                            }
                        }
                    }
                    let Some(source) = snapshot else { continue };
                    match history_hit(&root, &source, &q, &cancel) {
                        Ok(Some(hit)) => hits.push((id, hit)),
                        Ok(None) => {}
                        Err(_) => skipped += 1,
                    }
                }
                Ok((hits, skipped))
            }));
        }
        if let Some(rx) = &l.search {
            if let Ok(result) = rx.try_recv() {
                match result {
                    Ok((more, skipped)) => {
                        l.results.extend(more);
                        if skipped > 0 {
                            l.error = tf!(
                                "Skipped {skipped} sessions that could not be read",
                                "Bỏ qua {skipped} phiên không đọc được"
                            );
                        }
                    }
                    Err(e) => l.error = e.to_string(),
                }
                l.search = None;
            } else {
                ui.horizontal(|ui| {
                    ui.colored_label(ACCENT, t!("Searching…", "Đang tìm…"));
                    ui.label(t!(
                        "Searches this machine · the first search builds a history index",
                        "Tìm trên máy · lần đầu tạo chỉ mục lịch sử"
                    ));
                    if ui.button(t!("Stop", "Dừng")).clicked() {
                        l.cancel.store(true, Ordering::Relaxed);
                    }
                });
            }
        }
        if !l.error.is_empty() {
            ui.colored_label(RED, &l.error);
        }
        if !l.active.is_empty() {
            ui.small(tf!(
                "{} sessions · {}",
                "{} phiên · {}",
                l.results.len(),
                l.active
            ));
        }
        let mut open = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (id, snippet) in &l.results {
                let Some(i) = self.engine.index(*id) else {
                    continue;
                };
                let s = &self.engine.sessions[i];
                ui.push_id(id, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("#{id} · {}", compact(&s.cwd))).color(ACCENT),
                        );
                        if ui.button("Chat").clicked() {
                            open = Some((*id, Pane::Chat));
                        }
                        if ui.button(t!("Filter activity", "Lọc hoạt động")).clicked() {
                            open = Some((*id, Pane::Trace));
                        }
                    });
                    ui.label(snippet);
                    ui.separator();
                });
            }
        });
        if let Some((id, pane)) = open {
            self.engine.select(id);
            self.open_pane(pane);
            if pane == Pane::Trace {
                self.filter = self.library.active.clone();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_index_can_be_cancelled_and_reused() -> Result<()> {
        let data = tempfile::tempdir()?;
        let root = data.path();
        let dir = root.join("imported/codex");
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("test.jsonl");
        std::fs::write(
            &path,
            r#"{"type":"event_msg","payload":{"type":"user_message","message":"Kiểm thử phiên mới"}}"#,
        )?;
        let snapshot = Snapshot {
            engine: Provider::Codex,
            id: "source".into(),
            path: "codex/test.jsonl".into(),
            digest: "a".repeat(64),
            original_cwd: root.to_owned(),
            scratch: false,
        };
        let cancel = AtomicBool::new(true);
        assert!(history_hit(root, &snapshot, "kiem thu", &cancel)?.is_none());
        assert!(
            !root
                .join(format!("search-v1/{}.txt", snapshot.digest))
                .exists()
        );
        cancel.store(false, Ordering::Relaxed);
        for _ in 0..2 {
            assert!(history_hit(root, &snapshot, "kiem thu", &cancel)?.is_some());
        }
        Ok(())
    }
}
