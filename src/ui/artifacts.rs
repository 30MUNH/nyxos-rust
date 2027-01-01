use super::*;
use anyhow::ensure;
use std::{
    io::{Cursor, Read},
    path::Path,
};
enum Preview {
    Text(String, bool),
    Picture(egui::ColorImage),
}

fn local(root: &Path, name: &str) -> Result<PathBuf> {
    let path = crate::platform::canonicalize(root.join(name))?;
    ensure!(
        path.starts_with(root) && path.is_file(),
        t!(
            "Choose a file in the session folder",
            "Chọn tệp trong thư mục phiên"
        )
    );
    Ok(path)
}
fn read(root: &Path, name: &str, page: u32) -> Result<Preview> {
    let path = local(root, name)?;
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let size = path.metadata()?.len();
    ensure!(
        size <= 20 * 1024 * 1024,
        t!("Files can be up to 20 MiB", "Giới hạn tệp 20 MiB")
    );
    let bytes = match ext.as_str() {
        "pdf" => {
            let n = page.to_string();
            let output = crate::process::output(
                crate::platform::command("pdftoppm")
                    .args([
                        "-singlefile",
                        "-f",
                        &n,
                        "-l",
                        &n,
                        "-scale-to",
                        "1400",
                        "-png",
                    ])
                    .arg(path),
                8,
            )?;
            ensure!(
                output.status.success() && !output.stdout.is_empty(),
                tf!(
                    "Page {n} could not be read · pdftoppm is needed",
                    "Không đọc được trang {n} · cần pdftoppm"
                )
            );
            output.stdout
        }
        "png" | "jpg" | "jpeg" | "webp" => std::fs::read(&path)?,
        _ => {
            let mut buf = Vec::new();
            std::fs::File::open(&path)?
                .take(2 * 1024 * 1024)
                .read_to_end(&mut buf)?;
            ensure!(
                !buf.contains(&0),
                t!(
                    "This binary format is not supported",
                    "Định dạng nhị phân chưa được hỗ trợ"
                )
            );
            let mut text = context::redact(&String::from_utf8_lossy(&buf));
            if size > buf.len() as u64 {
                text.push_str(t!(
                    "\n… Only the first 2 MiB are shown",
                    "\n… Chỉ hiển thị 2 MiB đầu"
                ));
            }
            return Ok(Preview::Text(
                text,
                matches!(ext.as_str(), "md" | "markdown"),
            ));
        }
    };
    let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(64 << 20);
    reader.limits(limits);
    let mut img = reader.decode()?;
    if img.width().max(img.height()) > 1600 {
        img = img.thumbnail(1600, 1600);
    }
    let rgba = img.into_rgba8();
    Ok(Preview::Picture(egui::ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        &rgba,
    )))
}

use super::{
    links::{Action, Target},
    source::Document,
};
use std::path::Path as FsPath;

pub(super) fn snippet(root: &FsPath, target: &Target) -> Result<String> {
    let path = local(root, &target.file)?;
    let mut buf = Vec::new();
    std::fs::File::open(path)?
        .take(128 * 1024)
        .read_to_end(&mut buf)?;
    ensure!(!buf.contains(&0), t!("Binary file", "Tệp nhị phân"));
    let code = context::redact(&String::from_utf8_lossy(&buf));
    let first = target.line.saturating_sub(3);
    let lines = code
        .lines()
        .enumerate()
        .skip(first)
        .take(5)
        .map(|(i, s)| format!("{}   {}", i + 1, context::truncate(s, 110)))
        .collect::<Vec<_>>();
    ensure!(
        !lines.is_empty(),
        t!("Outside the preview limit", "Ngoài giới hạn xem trước")
    );
    Ok(lines.join("\n"))
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Mode {
    #[default]
    Code,
    Preview,
    Diff,
}

enum Content {
    Source(Document),
    Image(egui::ColorImage),
}
fn content(root: &FsPath, name: &str, page: u32, diff: bool) -> Result<Content> {
    let path = local(root, name)?;
    let relative = path.strip_prefix(root)?;
    if diff {
        let patch = crate::project::file_diff(root, relative)?;
        let text = if patch.is_empty() {
            t!(
                "No changes compared with HEAD",
                "Không có thay đổi so với HEAD"
            )
            .into()
        } else {
            patch
        };
        return Ok(Content::Source(Document::new(text, false, true, "")));
    }
    match read(root, name, page)? {
        Preview::Picture(image) => Ok(Content::Image(image)),
        Preview::Text(text, markdown) => {
            let patch = crate::project::file_diff(root, relative).unwrap_or_default();
            Ok(Content::Source(Document::new(
                text, markdown, false, &patch,
            )))
        }
    }
}

#[derive(Default)]
pub(super) struct Files {
    pub root: PathBuf,
    listing: Option<Receiver<Result<Vec<String>>>>,
    scanned: bool,
    loading: Option<Receiver<Result<Content>>>,
    names: Vec<String>,
    query: String,
    matches: Vec<usize>,
    tabs: Vec<Target>,
    current: usize,
    picker: bool,
    focus: Option<Key>,
    mode: Mode,
    issue: String,
    source: Option<Document>,
    picture: Option<egui::TextureHandle>,
    page: u32,
}
impl Files {
    fn reset_root(&mut self, root: &FsPath) {
        if self.root != root {
            *self = Self {
                root: root.into(),
                picker: true,
                ..Default::default()
            };
        }
    }
    fn scan(&mut self, ctx: &egui::Context) {
        self.scanned = true;
        let dir = self.root.clone();
        self.listing = Some(background(ctx, move || {
            let mut files = context::mentions(&dir);
            files.sort_unstable();
            files.dedup();
            Ok(files)
        }));
    }
    fn filter(&mut self) {
        let query = self.query.to_lowercase();
        self.matches = self
            .names
            .iter()
            .enumerate()
            .filter(|(_, name)| query.is_empty() || name.to_lowercase().contains(&query))
            .map(|(i, _)| i)
            .collect();
    }
    fn load(&mut self, ctx: &egui::Context) {
        self.issue.clear();
        self.picture = None;
        self.source = None;
        self.loading = None;
        let Some(tab) = self.tabs.get(self.current) else {
            self.picker = true;
            return;
        };
        let (root, name, page, diff) = (
            self.root.clone(),
            tab.file.clone(),
            self.page,
            self.mode == Mode::Diff,
        );
        self.loading = Some(background(ctx, move || content(&root, &name, page, diff)));
    }
    fn open(&mut self, ctx: &egui::Context, target: Target) {
        if let Some(index) = self.tabs.iter().position(|t| t.file == target.file) {
            self.current = index;
            self.tabs[index] = target;
        } else {
            if self.tabs.len() >= 12 {
                self.tabs.remove(0);
            }
            self.current = self.tabs.len();
            self.tabs.push(target);
        }
        self.page = 1;
        self.mode = Mode::Code;
        self.picker = false;
        self.focus = None;
        self.load(ctx);
    }
    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.listing
            && let Ok(result) = rx.try_recv()
        {
            self.listing = None;
            match result {
                Ok(names) => {
                    self.names = names;
                    self.filter();
                }
                Err(err) => self.issue = err.to_string(),
            }
        }
        if let Some(rx) = &self.loading
            && let Ok(result) = rx.try_recv()
        {
            self.loading = None;
            match result {
                Ok(Content::Image(image)) => {
                    self.picture =
                        Some(ctx.load_texture("artifact", image, egui::TextureOptions::LINEAR));
                    self.mode = Mode::Preview;
                }
                Ok(Content::Source(mut doc)) => {
                    let line = if doc.diff {
                        1
                    } else {
                        self.tabs[self.current].line
                    };
                    doc.go(line, false);
                    if line > 1 && doc.line != line {
                        self.issue = t!(
                            "That line is outside the loaded part of the file",
                            "Dòng nằm ngoài phần nội dung đã tải"
                        )
                        .into();
                    }

                    self.source = Some(doc);
                }
                Err(e) => self.issue = e.to_string(),
            }
        }
    }
    fn picker(&mut self, ui: &mut egui::Ui) {
        if !self.scanned {
            self.scan(ui.ctx());
        }
        let mut pick = None;
        ui.horizontal_wrapped(|ui| {
            let edit = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .desired_width(188.)
                    .hint_text(t!("Find a file · Ctrl+P", "Tìm tệp · Ctrl+P")),
            );
            if self.focus == Some(Key::P) {
                edit.request_focus();
                self.focus = None;
            }
            if edit.changed() {
                self.filter();
            }
            if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                pick = self.matches.first().copied();
            }
            if ui
                .add_enabled(
                    self.listing.is_none(),
                    egui::Button::new(t!("Rescan", "Quét lại")),
                )
                .clicked()
            {
                self.scan(ui.ctx());
            }
            if self.listing.is_some() {
                ui.spinner();
            } else {
                ui.small(tf!("{} files", "{} tệp", self.matches.len()));
            }
        });
        let height = if self.tabs.is_empty() {
            ui.available_height().max(100.)
        } else {
            172.
        };
        egui::ScrollArea::vertical()
            .max_height(height)
            .id_salt("file-list")
            .show_rows(ui, 24., self.matches.len(), |ui, rows| {
                for i in rows {
                    let index = self.matches[i];
                    let name = &self.names[index];
                    if ui
                        .add_sized(
                            [ui.available_width(), 24.],
                            egui::Button::new(name).frame(false).truncate(),
                        )
                        .on_hover_text(name)
                        .clicked()
                    {
                        pick = Some(index);
                    }
                }
            });
        if let Some(index) = pick {
            self.open(
                ui.ctx(),
                Target {
                    file: self.names[index].clone(),
                    line: 1,
                },
            );
            let name = self.names[index].to_lowercase();
            if name.ends_with(".md") || name.ends_with(".markdown") {
                self.mode = Mode::Preview;
            }
        }
    }
    fn bar(&mut self, ui: &mut egui::Ui) {
        let mut close = None;
        let mut switch = None;
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(self.picker, t!("Files · Ctrl+P", "Tệp · Ctrl+P"))
                .clicked()
            {
                self.picker = !self.picker;
                self.focus = Some(Key::P);
            }
            for (i, tab) in self.tabs.iter().enumerate() {
                ui.push_id(i, |ui| {
                    let name = tab.file.rsplit(['/', '\\']).next().unwrap_or(&tab.file);
                    if ui
                        .selectable_label(i == self.current, context::truncate(name, 32))
                        .on_hover_text(&tab.file)
                        .clicked()
                    {
                        switch = Some(i);
                    }
                    if ui
                        .small_button("×")
                        .on_hover_text(t!("Close file", "Đóng tệp"))
                        .clicked()
                    {
                        close = Some(i);
                    }
                });
            }
        });
        if let Some(i) = close {
            self.tabs.remove(i);
            if i < self.current {
                self.current -= 1;
            } else if i == self.current {
                self.current = i.min(self.tabs.len().saturating_sub(1));
                self.mode = Mode::Code;
                self.page = 1;
                self.load(ui.ctx());
            }
        }
        if let Some(i) = switch {
            self.open(ui.ctx(), self.tabs[i].clone());
        }
        if self.picker {
            self.picker(ui);
        }
    }
}

impl Desktop {
    fn show_files(&mut self, ctx: &egui::Context) {
        self.focus = false;
        self.side = false;
        self.view = View::Expanded;
        self.pane = Pane::Chat;
        if ctx.content_rect().width() < 790. {
            self.desk.page = Some(Page::Files);
            self.panels.tool = None;
        } else {
            self.desk.page = None;
            self.panels.tool = Some(panels::Tool::Preview);
        }
        ctx.request_repaint();
    }
    pub(super) fn file_shortcuts(&mut self, ctx: &egui::Context) {
        if self.editor.is_some() || self.new || self.settings || self.picker.is_some() || self.team
        {
            return;
        }
        let Some(i) = self.engine.selected() else {
            return;
        };
        if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::P)) {
            self.files.reset_root(&self.engine.sessions[i].cwd);
            self.files.picker = true;
            self.files.focus = Some(Key::P);
            self.show_files(ctx);
        } else if self.desk.page == Some(Page::Files)
            || (self.desk.page.is_none() && self.panels.tool == Some(panels::Tool::Preview))
        {
            for key in [Key::F, Key::G] {
                if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, key)) {
                    self.files.focus = Some(key);
                    self.files.picker = false;
                    if self.files.mode == Mode::Preview {
                        self.files.mode = Mode::Code;
                    }
                    self.focus = false;
                }
            }
        }
    }
    pub(super) fn file_action(&mut self, ctx: &egui::Context, action: Action) {
        let Some(i) = self.engine.selected() else {
            return;
        };
        let root = &self.engine.sessions[i].cwd;
        let target = match &action {
            Action::Open(t) | Action::Editor(t) | Action::Copy(t, _) => t,
        };
        let path = match local(root, &target.file) {
            Ok(path) => path,
            Err(_) => {
                self.note(t!(
                    "The file was not found in the session folder",
                    "Không tìm thấy tệp trong thư mục phiên"
                ));
                return;
            }
        };
        let relative = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .to_string();
        match action {
            Action::Open(mut target) => {
                target.file = relative;
                self.files.reset_root(root);
                self.files.open(ctx, target);
                self.show_files(ctx);
            }
            Action::Copy(_, absolute) => ctx.copy_text(if absolute {
                path.display().to_string()
            } else {
                relative
            }),
            Action::Editor(t) => {
                let editor = self.engine.settings.code_editor.trim();
                let editor = if editor.is_empty() { "code" } else { editor };
                let exe = FsPath::new(editor);
                let mut command = if exe.is_absolute() || exe.extension().is_some() {
                    let mut cmd = std::process::Command::new(exe);
                    crate::platform::configure(&mut cmd);
                    cmd
                } else {
                    crate::platform::command(editor)
                };
                let name = exe.file_stem().and_then(|s| s.to_str()).unwrap_or(editor);
                if matches!(
                    name,
                    "code" | "codium" | "cursor" | "code-insiders" | "windsurf"
                ) {
                    command.args(["--reuse-window", "--goto"]).arg(format!(
                        "{}:{}",
                        path.display(),
                        t.line
                    ));
                } else if name == "zed" {
                    command.arg(format!("{}:{}", path.display(), t.line));
                } else {
                    command.arg(path);
                }
                match command.spawn() {
                    Ok(mut child) => {
                        std::thread::spawn(move || {
                            let _ = child.wait();
                        });
                    }
                    Err(e) => self.error(e.into()),
                }
            }
        }
    }

    pub(super) fn files_ui(&mut self, ui: &mut egui::Ui) {
        let Some(i) = self.engine.selected() else {
            ui.label(t!(
                "Choose a session to browse its files.",
                "Chọn phiên để duyệt tệp."
            ));
            return;
        };
        let session = &self.engine.sessions[i];
        let f = &mut self.files;
        f.reset_root(&session.cwd);
        f.poll(ui.ctx());
        f.bar(ui);
        if !f.issue.is_empty() {
            ui.colored_label(GOLD, &f.issue);
        }
        let Some(target) = f.tabs.get(f.current).cloned() else {
            return;
        };
        let mut reload = false;
        let mut editor = false;
        let mut save = false;
        let mut add = None;
        ui.separator();
        ui.add(egui::Label::new(RichText::new(&target.file).color(SECONDARY)).truncate())
            .on_hover_text(&target.file);
        ui.horizontal_wrapped(|ui| {
            if f.picture.is_none() {
                for (mode, name) in [
                    (Mode::Code, t!("Code", "Mã")),
                    (Mode::Diff, "Diff"),
                    (Mode::Preview, t!("Preview", "Xem trước")),
                ] {
                    if mode == Mode::Preview && !f.source.as_ref().is_some_and(|d| d.markdown) {
                        continue;
                    }
                    if ui.selectable_label(f.mode == mode, name).clicked() {
                        reload = (f.mode == Mode::Diff) != (mode == Mode::Diff);
                        f.mode = mode;
                    }
                }
            }
            reload |= ui.button(t!("Reload", "Tải lại")).clicked();
            editor = ui.button(t!("Open IDE", "Mở IDE")).clicked();
            ui.menu_button("IDE…", |ui| {
                ui.label(t!(
                    "Command or application path",
                    "Lệnh hoặc đường dẫn ứng dụng"
                ));
                ui.add(
                    egui::TextEdit::singleline(&mut self.engine.settings.code_editor)
                        .hint_text("code, cursor, codium, zed"),
                );
                if ui.button(t!("Save", "Lưu")).clicked() {
                    save = true;
                    ui.close();
                }
            });
            if target.file.to_lowercase().ends_with(".pdf") {
                ui.label(t!("Page", "Trang"));
                reload |= ui
                    .add(egui::DragValue::new(&mut f.page).range(1..=9999))
                    .changed();
            }
        });
        if reload {
            f.load(ui.ctx());
        }
        if f.loading.is_some() {
            ui.spinner();
        }
        if let Some(doc) = &mut f.source {
            if f.mode == Mode::Preview && doc.markdown {
                egui::ScrollArea::vertical()
                    .id_salt("markdown")
                    .show(ui, |ui| messages::rich_text(ui, &doc.text));
            } else {
                if let Some(key) = f.focus.take() {
                    doc.focus(key);
                }
                add = doc.ui(ui, &target.file);
                if !doc.diff {
                    f.tabs[f.current].line = doc.line;
                }
            }
        }
        if let Some(image) = &f.picture {
            egui::ScrollArea::vertical()
                .id_salt("image")
                .show(ui, |ui| {
                    ui.add(
                        egui::Image::new(image)
                            .max_width(ui.available_width())
                            .shrink_to_fit(),
                    );
                });
        }
        if let Some(text) = add {
            let draft = self.drafts.entry(session.id).or_default();
            if draft.text.len() + text.len() > 400000 {
                self.note(t!("The draft is over 400 KB", "Bản nháp vượt 400 KB"));
                return;
            }
            draft.text.push_str(&text);
            self.recovery.dirty = Some(Instant::now());
            self.desk.page = None;
            self.view = View::Expanded;
            self.pane = Pane::Chat;
            self.focus = true;
            self.note(t!(
                "Selection added to your draft",
                "Đã thêm đoạn chọn vào bản nháp"
            ));
            ui.ctx().request_repaint();
        }
        if save {
            self.engine.save_config();
        }
        if editor {
            self.file_action(ui.ctx(), Action::Editor(target));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn previews_are_local_bounded_and_passive() -> Result<()> {
        let root = tempfile::tempdir()?;
        let dir = crate::platform::canonicalize(root.path())?.join("work");
        std::fs::create_dir(&dir)?;
        std::fs::write(root.path().join("external"), "private")?;
        #[cfg(unix)]
        std::os::unix::fs::symlink("../external", dir.join("outside"))?;
        assert!(read(&dir, "outside", 1).is_err());
        assert!(read(&dir, "../external", 1).is_err());
        std::fs::write(dir.join("demo.html"), "<script>example()</script>")?;
        assert!(matches!(
            read(&dir, "demo.html", 1)?,
            Preview::Text(_, false)
        ));
        std::fs::write(dir.join("report.md"), "# Summary\npassword=hidden_value")?;
        assert!(
            matches!(read(&dir,"report.md",1)?,Preview::Text(value,true) if !value.contains("hidden_value"))
        );
        std::fs::write(
            dir.join("logo.png"),
            include_bytes!("../../assets/nyxos.png"),
        )?;
        assert!(matches!(read(&dir, "logo.png", 1)?, Preview::Picture(_)));
        Ok(())
    }
}

#[cfg(test)]
mod interactions {
    use super::*;

    #[test]
    fn split_view_opens_files_and_inserts_only_into_the_draft() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let ctx = egui::Context::default();
        let mut engine = Engine::open(temp.path().join("data"), PathBuf::from("unused"))?;
        let id = engine.create(None, roster()[0].clone(), None)?;
        engine.select(id);
        let dir = engine.sessions[0].cwd.clone();
        std::fs::write(
            dir.join("demo.rs"),
            "fn first() {}\nfn second() {}\nfn last() {}\n",
        )?;
        std::fs::write(dir.join("other.md"), "# Example")?;
        let mut desktop = Desktop::with_engine(&ctx, engine, None)?;
        let frame = |desktop: &mut Desktop, events| {
            test_frame(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1150., 720.),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    desktop.file_shortcuts(ui.ctx());
                    desktop.tool_panel(ui);
                    egui::CentralPanel::default().show(ui, |ui| desktop.conversation(ui));
                },
            )
        };
        let shortcut = |key| {
            vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::CTRL,
            }]
        };
        frame(&mut desktop, shortcut(Key::P));
        assert_eq!(desktop.files.root, dir);
        assert!(desktop.files.picker);
        desktop.file_action(&ctx, Action::Open(Target::parse("other.md")));
        desktop.file_action(&ctx, Action::Open(Target::parse("demo.rs:2")));
        assert_eq!(desktop.files.tabs.len(), 2);
        let deadline = Instant::now() + std::time::Duration::from_secs(5);
        while desktop.files.loading.is_some() && Instant::now() < deadline {
            desktop.files.poll(&ctx);
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
        assert_eq!(desktop.files.source.as_ref().unwrap().line, 2);
        frame(&mut desktop, shortcut(Key::F));
        assert!(ctx.egui_wants_keyboard_input());
        frame(&mut desktop, shortcut(Key::G));
        assert!(ctx.egui_wants_keyboard_input());
        let result = frame(&mut desktop, vec![]);
        let pos = result
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t)
                    if t.galley.text() == t!("Add 2–2 to chat", "Thêm 2–2 vào chat") =>
                {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .expect("add selection button");
        for pressed in [true, false] {
            frame(
                &mut desktop,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
            );
        }
        let draft = &desktop.drafts[&id].text;
        assert!(draft.contains("fn second()"), "{draft:?}");
        assert!(!draft.contains("fn first()"));
        assert!(desktop.engine.sessions[0].turns.is_empty());
        desktop.usage_tick();
        let _ = test_frame(&ctx, egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| desktop.usage_ui(ui));
        });
        Ok(())
    }
}
