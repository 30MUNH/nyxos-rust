use super::*;
use egui::text::{ByteIndex, LayoutJob};
use regex::Regex;
use std::{
    path::Path,
    sync::{Arc, LazyLock, OnceLock},
};

#[derive(Clone, Debug, PartialEq, Hash)]
pub(super) struct Target {
    pub file: String,
    pub line: usize,
}
impl Target {
    pub fn parse(path: &str) -> Self {
        static SUFFIX: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?i)(?::|#L)(\d+)(?::\d+|-(?:L)?\d+)?$").unwrap());
        let path = path.trim().trim_matches(['\x60', '"', '\'']);
        let Some(captures) = SUFFIX.captures(path) else {
            return Self {
                file: path.into(),
                line: 1,
            };
        };
        Self {
            file: path[..captures.get(0).unwrap().start()].into(),
            line: captures[1].parse::<usize>().unwrap_or(1).max(1),
        }
    }
}
#[derive(Clone)]
pub(super) enum Action {
    Open(Target),
    Editor(Target),
    Copy(Target, bool),
}
const ACTION: &str = "nyx-file-action";
const ROOT: &str = "nyx-chat-root";

pub(super) fn bind(ctx: &egui::Context, cwd: &Path) {
    ctx.data_mut(|data| data.insert_temp(egui::Id::unique(ROOT), Arc::new(cwd.to_path_buf())));
}
pub(super) fn take(ctx: &egui::Context) -> Option<Action> {
    ctx.data_mut(|data| {
        data.remove::<Arc<PathBuf>>(egui::Id::unique(ROOT));
        let action = data.get_temp::<Action>(egui::Id::unique(ACTION));
        data.remove::<Action>(egui::Id::unique(ACTION));
        action
    })
}
fn open(ctx: &egui::Context, action: Action) {
    ctx.data_mut(|data| data.insert_temp(egui::Id::unique(ACTION), action));
    ctx.request_repaint();
}
fn hover(ui: &mut egui::Ui, target: &Target) {
    let Some(root) = ui.data(|data| data.get_temp::<Arc<PathBuf>>(egui::Id::unique(ROOT))) else {
        return;
    };
    let key = egui::Id::unique(("source-hover", &root, &target.file, target.line));
    type Cache = (egui::Id, Instant, Arc<OnceLock<String>>);
    let (result, start) = ui.data_mut(|data| {
        let id = egui::Id::unique("last-source-hover");
        if let Some((cached, at, value)) = data.get_temp::<Cache>(id)
            && cached == key
            && at.elapsed().as_secs() < 15
        {
            return (value, false);
        }
        let value = Arc::new(OnceLock::<String>::new());
        data.insert_temp(id, (key, Instant::now(), value.clone()));
        (value, true)
    });
    ui.strong(tf!(
        "{} · line {}",
        "{} · dòng {}",
        target.file,
        target.line
    ));
    if let Some(text) = result.get() {
        ui.monospace(text);
    } else {
        ui.small(t!("Loading…", "Đang tải…"));
        if start {
            let target = target.clone();
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let snippet = artifacts::snippet(&root, &target).unwrap_or_else(|_| {
                    t!(
                        "Only text files in the project can be previewed",
                        "Chỉ xem tệp văn bản trong dự án"
                    )
                    .into()
                });
                let _ = result.set(snippet);
                ctx.request_repaint();
            });
        }
    }
}
fn interact(response: egui::Response, target: &Target) {
    if response.clicked() {
        open(&response.ctx, Action::Open(target.clone()));
    }
    response.context_menu(|ui| {
        for (label, action) in [
            (
                t!("Open beside chat", "Mở cạnh chat"),
                Action::Open(target.clone()),
            ),
            (
                t!("Open in IDE", "Mở bằng IDE"),
                Action::Editor(target.clone()),
            ),
            (
                t!("Copy relative path", "Chép đường dẫn tương đối"),
                Action::Copy(target.clone(), false),
            ),
            (
                t!("Copy absolute path", "Chép đường dẫn tuyệt đối"),
                Action::Copy(target.clone(), true),
            ),
        ] {
            if ui.button(label).clicked() {
                open(ui.ctx(), action);
                ui.close();
            }
        }
    });
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_ui(|ui| hover(ui, target));
}
pub(super) fn link(ui: &mut egui::Ui, target: &Target) {
    interact(ui.link(format!("{}:{}", target.file, target.line)), target);
}

fn paths(text: &str) -> impl Iterator<Item = regex::Match<'_>> {
    static FILE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)(?:[a-z]:[\\/]|\.{0,2}[\\/])?(?:[\w.@+-]+[\\/])*(?:(?:Dockerfile|Makefile|Justfile|CMakeLists\.txt)|[\w@+-][\w.@+-]*\.(?:rs|toml|tsx?|jsx?|mjs|cjs|svelte|vue|go|rb|php|pyi?|java|kt|kts|cs|html?|css|scss|less|jsonl?|yml|yaml|sh|bash|zsh|c|h|hh|cc|cpp|hpp|swift|dart|lua|sql|mdx?|txt|log|ini|xml|gradle|lock|glsl|wgsl|proto|conf|cfg|csv|png|webp|jpe?g|pdf|markdown|ex|exs|zig|scala|r|csproj|sln|ipynb|graphql|tf|properties|bat|ps1))\b(?:(?::|#L)\d+(?::\d+|-(?:L)?\d+)?)?").unwrap()
    });
    FILE.find_iter(text).filter(move |m| {
        let prefix = &text[..m.start()];
        !prefix.ends_with(':') && !prefix.ends_with(":/") && !prefix.ends_with("://")
    })
}

pub(super) type Span = (std::ops::Range<usize>, Target);

// Keep only the spans used by the current transcript. Streaming text gets a new key.
#[derive(Default)]
struct PathFinder;
type PathCache = egui::cache::FrameCache<Arc<[Span]>, PathFinder>;

impl egui::cache::ComputerMut<(&str, &[Span]), Arc<[Span]>> for PathFinder {
    fn compute(&mut self, (text, explicit): (&str, &[Span])) -> Arc<[Span]> {
        let mut hits = explicit.to_vec();
        if hits.len() < 64 && (text.contains(['.', '/', '\\']) || text.contains("file")) {
            for hit in paths(text).take(64 - hits.len()) {
                if !explicit
                    .iter()
                    .any(|(r, _)| r.start < hit.end() && hit.start() < r.end)
                {
                    hits.push((hit.range(), Target::parse(hit.as_str())));
                }
            }
        }
        hits.sort_by_key(|(r, _)| r.start);
        hits.into()
    }
}

pub(super) fn paragraph(ui: &mut egui::Ui, mut job: LayoutJob, spans: Vec<Span>) {
    let hits = ui.memory_mut(|m| {
        if m.data
            .get_temp::<Arc<PathBuf>>(egui::Id::unique(ROOT))
            .is_none()
        {
            return Arc::default();
        }
        m.caches
            .cache::<PathCache>()
            .get((job.text.as_str(), spans.as_slice()))
            .clone()
    });
    if hits.is_empty() {
        ui.add(egui::Label::new(job).wrap().selectable(true));
        return;
    }
    let sections = std::mem::take(&mut job.sections);
    for mut s in sections {
        for (hit, _) in hits.iter() {
            let (start, end) = (ByteIndex(hit.start), ByteIndex(hit.end));
            if end <= s.byte_range.start || start >= s.byte_range.end {
                continue;
            }
            if start > s.byte_range.start {
                let mut prefix = s.clone();
                prefix.byte_range.end = start;
                job.sections.push(prefix);
            }
            let mut part = s.clone();
            part.byte_range = start.max(s.byte_range.start)..end.min(s.byte_range.end);
            part.format.color = ACCENT;
            part.format.underline = egui::Stroke::new(1_f32, ACCENT);
            s.byte_range.start = part.byte_range.end;
            job.sections.push(part);
        }
        if !s.byte_range.is_empty() {
            job.sections.push(s);
        }
    }
    job.wrap.max_width = ui.available_width();
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let response = ui.add(
        egui::Label::new(galley.clone())
            .selectable(true)
            .sense(egui::Sense::click()),
    );
    if !ui.is_rect_visible(response.rect) {
        return;
    }
    let id = response.id.with("target");
    if let Some(pos) = response.hover_pos() {
        let cursor = galley.cursor_from_pos(pos - response.rect.min);
        let text = galley.text();
        let index = text
            .char_indices()
            .nth(cursor.index.0)
            .map_or(text.len(), |(i, _)| i);
        if let Some((_, target)) = hits
            .iter()
            .find(|(range, _)| range.start <= index && index <= range.end)
        {
            if response.secondary_clicked() {
                ui.data_mut(|d| d.insert_temp(id, target.clone()));
            }
            interact(response, target);
            return;
        }
    }
    if response.context_menu_opened()
        && let Some(target) = ui.data(|d| d.get_temp::<Target>(id))
    {
        interact(response, &target);
    }
}

pub(super) fn operation(ui: &mut egui::Ui, entry: &Entry, status: &Status) {
    let first = entry.text.lines().next().unwrap_or_default();
    let cmd = first.strip_prefix("$ ").unwrap_or(first);
    let program = cmd.split_whitespace().next().unwrap_or_default();
    let action = match program {
        "Read" | "cat" | "head" | "tail" | "less" | "sed" | "bat" => "Read",
        "Edit" | "Write" | "File" | "Thay" | "apply_patch" => "Edit",
        "Search" | "rg" | "grep" | "find" | "Glob" | "Grep" | "Tìm" => "Search",
        _ if cmd.contains(" -lc 'rg ") => "Search",
        _ if cmd.contains(" -lc 'cat ") || cmd.contains(" -lc 'sed ") => "Read",
        _ => "Run",
    };
    let progress = match entry.kind.as_str() {
        "running" if status.live() => (t!("Running", "Đang chạy"), GOLD),
        "running" => (t!("Stopped", "Đã dừng"), MUTED),
        "error" => (t!("Error", "Lỗi"), RED),
        _ => (t!("Done", "Xong"), GREEN),
    };
    let title = cmd
        .strip_prefix(action)
        .unwrap_or(cmd)
        .trim_matches([' ', '·']);
    let title = if matches!(first, "File changes" | "Thay đổi tệp") {
        entry.text.lines().nth(1).unwrap_or(title)
    } else {
        title
    };
    let limit = (ui.available_width() / 8.).clamp(18., 92.) as usize;
    let label = match action {
        "Read" => t!("Read", "Đọc"),
        "Edit" => t!("Edit", "Sửa"),
        "Search" => t!("Search", "Tìm"),
        _ => t!("Run", "Chạy"),
    };
    let text = format!(
        "{label}  ·  {}   {}",
        context::truncate(title, limit),
        progress.0
    );
    egui::CollapsingHeader::new(RichText::new(text).color(progress.1).size(13.))
        .id_salt(("operation", &entry.id, entry.ms))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let mut seen = std::collections::BTreeSet::new();
                for path in paths(&entry.text).take(12) {
                    if seen.insert(path.as_str()) {
                        link(ui, &Target::parse(path.as_str()));
                    }
                }
            });
            let lines: Vec<_> = entry.text.lines().collect();
            egui::ScrollArea::both()
                .max_height(240.)
                .id_salt("step-body")
                .show_rows(
                    ui,
                    ui.text_style_height(&egui::TextStyle::Monospace),
                    lines.len(),
                    |ui, rows| {
                        for line in lines[rows].iter().copied() {
                            let color = match line.as_bytes().first() {
                                Some(b'+') => GREEN,
                                Some(b'-') => RED,
                                _ => SECONDARY,
                            };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(line).color(color).monospace().size(12.),
                                )
                                .extend()
                                .selectable(true),
                            );
                        }
                    },
                );
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_accept_local_line_references() {
        let text = r"Đọc src/app.rs:80:2, C:\Code\lib.py#L3, ./docs/a.md, Makefile và https://example.org/test.rs";
        let hits = paths(text)
            .map(|m| Target::parse(m.as_str()))
            .collect::<Vec<_>>();
        assert_eq!(hits.len(), 4, "{hits:?}");
        assert_eq!(hits[0].file, "src/app.rs");
        assert_eq!(hits[0].line, 80);
        assert_eq!(hits[1].file, r"C:\Code\lib.py");
        assert_eq!(hits[1].line, 3);
    }

    #[test]
    fn clicked_markdown_and_plain_paths_keep_their_line() {
        for (message, file, line) in [
            ("src/demo.rs:42", "src/demo.rs", 42),
            ("[Mở tệp](<src/my file.rs#L3>)", "src/my file.rs", 3),
        ] {
            let ctx = egui::Context::default();
            apply(&ctx);
            let render = |events| {
                test_frame(
                    &ctx,
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        bind(ui.ctx(), Path::new("."));
                        egui::CentralPanel::default()
                            .show(ui, |ui| messages::rich_text(ui, message));
                    },
                )
            };
            let result = render(vec![]);
            let pos = result
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some(t.visual_bounding_rect().center()),
                    _ => None,
                })
                .unwrap();
            let click = |pressed, button| {
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button,
                        pressed,
                        modifiers: Default::default(),
                    },
                ]
            };
            render(click(true, egui::PointerButton::Primary));
            render(click(false, egui::PointerButton::Primary));
            let Some(Action::Open(target)) = take(&ctx) else {
                panic!("Link did not open: {message}")
            };
            assert_eq!(
                target,
                Target {
                    file: file.into(),
                    line
                }
            );
            render(click(true, egui::PointerButton::Secondary));
            render(click(false, egui::PointerButton::Secondary));
            let result = render(vec![]);
            assert!(result.shapes.iter().any(
                |s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()==t!("Open in IDE", "Mở bằng IDE"))
            ));
        }
    }
}
