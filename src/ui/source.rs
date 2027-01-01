use super::*;
use egui_extras::syntax_highlighting::{CodeTheme, highlight};

#[derive(Default)]
pub(super) struct Document {
    pub text: String,
    starts: Vec<usize>,
    pub markdown: bool,
    pub diff: bool,
    changes: Vec<std::ops::Range<usize>>,
    pub line: usize,
    anchor: usize,
    jump: bool,
    search: String,
    goto: String,
    focus: Option<Key>,
    message: Option<&'static str>,
}
impl Document {
    pub fn new(text: String, markdown: bool, diff: bool, patch: &str) -> Self {
        let mut starts = vec![0];
        starts.extend(
            text.match_indices('\n')
                .map(|(n, _)| n + 1)
                .filter(|&i| i < text.len()),
        );
        Self {
            text,
            starts,
            markdown,
            diff,
            changes: added_lines(patch),
            ..Default::default()
        }
    }
    fn row(&self, index: usize) -> &str {
        let end = self
            .starts
            .get(index + 1)
            .copied()
            .unwrap_or(self.text.len());
        self.text[self.starts[index]..end].trim_end_matches(['\r', '\n'])
    }
    pub fn go(&mut self, n: usize, extend: bool) {
        self.line = n.clamp(1, self.starts.len());
        if !extend || self.anchor == 0 {
            self.anchor = self.line;
        }
        self.jump = true;
    }
    pub fn focus(&mut self, key: Key) {
        self.focus = Some(key);
    }
    fn range(&self) -> (usize, usize) {
        (
            self.line.min(self.anchor).max(1),
            self.line.max(self.anchor).max(1),
        )
    }
    fn find(&mut self, back: bool) -> bool {
        let len = self.starts.len();
        let query = self.search.to_lowercase();
        if query.is_empty() {
            return false;
        }
        for i in 1..=len {
            let step = if back { len - i } else { i };
            let index = (self.line.max(1) - 1 + step) % len;
            if self.row(index).to_lowercase().contains(&query) {
                self.go(index + 1, false);
                return true;
            }
        }
        false
    }
    fn selection(&self, name: &str) -> Option<String> {
        let (a, b) = self.range();
        let end = self.starts.get(b).copied().unwrap_or(self.text.len());
        let selected = &self.text[self.starts[a - 1]..end];
        if selected.len() > 64000 {
            return None;
        }
        let language = if self.diff {
            "diff"
        } else {
            name.rsplit_once('.').map_or("", |x| x.1)
        };
        Some(format!(
            "\n{name}:{a}-{b}\n\x60\x60\x60{language}\n{}\n\x60\x60\x60\n",
            selected.trim_end_matches('\n')
        ))
    }
    pub fn ui(&mut self, ui: &mut egui::Ui, name: &str) -> Option<String> {
        let mut add = None;

        ui.horizontal_wrapped(|ui| {
            let find = ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text(t!("Find · Ctrl+F", "Tìm · Ctrl+F"))
                    .desired_width(112.),
            );
            if self.focus == Some(Key::F) {
                find.request_focus();
            }
            let enter = find.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if enter || ui.small_button(t!("Next", "Tiếp")).clicked() {
                self.message = (!self.find(ui.input(|i| i.modifiers.shift)))
                    .then_some(t!("Not found", "Không tìm thấy"));
                if enter {
                    find.request_focus();
                }
            }
            let go = ui.add(
                egui::TextEdit::singleline(&mut self.goto)
                    .hint_text(t!("Line · Ctrl+G", "Dòng · Ctrl+G"))
                    .desired_width(94.),
            );
            if self.focus == Some(Key::G) {
                go.request_focus();
            }
            if (go.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                || ui.small_button(t!("Go", "Đi")).clicked()
            {
                if let Ok(n) = self.goto.parse() {
                    self.go(n, false);
                    self.message =
                        (self.line != n).then_some(t!("Outside the file", "Ngoài phạm vi tệp"));
                } else {
                    self.message = Some(t!("Enter a line number", "Nhập số dòng"));
                }
            }
            self.focus = None;
            let (lo, hi) = self.range();
            if ui
                .button(tf!("Add {lo}–{hi} to chat", "Thêm {lo}–{hi} vào chat"))
                .on_hover_text(t!(
                    "Click a line number, then Shift + click the last line to select a range",
                    "Bấm số dòng rồi Shift + bấm dòng cuối để chọn đoạn"
                ))
                .clicked()
            {
                add = self.selection(name);
                self.message = add.is_none().then_some(t!("Up to 64 KB", "Tối đa 64 KB"));
            }
            if let Some(message) = self.message {
                ui.colored_label(GOLD, message);
            }
        });
        let row_height = 20.;
        let theme = CodeTheme::dark(13.);
        let language = name.rsplit_once('.').map_or("txt", |(_, ext)| ext);
        let query = self.search.to_lowercase();
        let id = ui.scope_id().with((name, self.diff));
        let mut scroll = egui::ScrollArea::both()
            .id_salt(id)
            .auto_shrink([false, false]);
        if self.jump {
            let stride = row_height + 2.;
            scroll = scroll.vertical_scroll_offset(
                ((self.line.max(1) - 1) as f32 * stride - ui.available_height() * 0.35).max(0.),
            );
            self.jump = false;
        }
        let mut pick = None;
        let (lo, hi) = self.range();
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 2.;
            scroll.show_rows(ui, row_height, self.starts.len(), |ui, rows| {
                for index in rows {
                    let text = self.row(index);
                    let n = index + 1;
                    let selected = (lo..=hi).contains(&n);
                    let found = !query.is_empty() && text.to_lowercase().contains(&query);
                    let changed = self
                        .changes
                        .get(self.changes.partition_point(|r| r.end <= n))
                        .is_some_and(|r| r.contains(&n));
                    let tint = if selected {
                        ACCENT
                    } else if found {
                        GOLD
                    } else if changed {
                        GREEN
                    } else {
                        MUTED
                    };
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), row_height),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            let line = ui.add_sized(
                                [56., row_height],
                                egui::Button::new(
                                    RichText::new(n.to_string()).monospace().color(tint),
                                )
                                .frame(false)
                                .selected(selected),
                            );
                            if line.clicked() {
                                pick = Some((n, ui.input(|i| i.modifiers.shift)));
                            }
                            if selected || changed || found {
                                ui.painter().rect_filled(
                                    egui::Rect::from_min_size(
                                        ui.cursor().min,
                                        egui::vec2(ui.available_width(), row_height),
                                    ),
                                    2.,
                                    tint.gamma_multiply(0.12),
                                );
                            }
                            let text = context::truncate(text, 4096);
                            let label = if self.diff {
                                let color = match text.as_bytes().first() {
                                    Some(b'-') => RED,
                                    Some(b'+') => GREEN,
                                    Some(b'@') => ACCENT,
                                    _ => SECONDARY,
                                };
                                egui::Label::new(
                                    RichText::new(text).monospace().color(color).size(13.),
                                )
                            } else {
                                egui::Label::new(highlight(
                                    ui.ctx(),
                                    ui.style(),
                                    &theme,
                                    &text,
                                    language,
                                ))
                            };
                            ui.add(label.extend().selectable(true));
                        },
                    );
                }
            });
        });
        if let Some((n, extend)) = pick {
            self.go(n, extend);
            self.jump = false;
        }
        add
    }
}

fn added_lines(diff: &str) -> Vec<std::ops::Range<usize>> {
    let mut changes = Vec::new();
    let mut line = None;
    for row in diff.lines() {
        if row.starts_with("@@ ") {
            line = row
                .split_whitespace()
                .nth(2)
                .and_then(|s| s.strip_prefix('+'))
                .and_then(|s| s.split(',').next()?.parse::<usize>().ok());
        } else if let Some(n) = line {
            if row.starts_with('+') {
                changes.push(n..n.saturating_add(1));
            }
            if row.starts_with(['+', ' ']) {
                line = n.checked_add(1);
            }
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn line_search_and_selection() {
        let mut doc = Document::new(
            "alpha\nĐúng\nlast\n".into(),
            false,
            false,
            "@@ -1 +1,2 @@\n alpha\n+Đúng",
        );
        doc.go(1, false);
        doc.search = "đúng".into();
        assert!(doc.find(false));
        assert_eq!(doc.line, 2);
        assert_eq!(doc.changes[0], 2..3);
        doc.go(3, true);
        let quote = doc.selection("src/a.rs").unwrap();
        assert!(quote.contains("Đúng\nlast"));
        assert!(!quote.contains("alpha"));
    }
}
