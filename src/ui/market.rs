use super::*;
use anyhow::ensure;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Default)]
pub(super) struct Market {
    path: String,
    search: String,
    package: Option<Package>,
}
#[derive(Serialize, Deserialize)]
struct Package {
    version: u32,
    agent: Role,
}
fn load(path: &Path) -> Result<Package> {
    if path.extension().is_some_and(|e| e == "md") {
        let mut agent = roster().remove(0);
        agent.read_only = true;
        agent.instructions = context::role_instructions(path)?;
        agent.name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        return Ok(Package { version: 1, agent });
    }
    ensure!(
        path.metadata()?.len() <= 256 * 1024,
        t!("The JSON package is over 256 KiB", "Gói JSON vượt 256 KiB")
    );
    let package: Package = store::read(path)?;
    ensure!(
        package.version == 1
            && !package.agent.private
            && package.agent.valid()
            && !package.agent.instructions.trim().is_empty(),
        t!("The role package is not valid", "Gói vai trò không hợp lệ")
    );
    Ok(package)
}
fn export(dir: &Path, agent: Role) -> Result<PathBuf> {
    ensure!(
        !agent.private,
        t!(
            "Private profiles can only be used on this machine",
            "Hồ sơ riêng chỉ dùng trên máy này"
        )
    );
    let folder = dir.join("market");
    store::private_dir(&folder)?;
    let file = folder.join(format!(
        "{}-{}.json",
        agent.name,
        chrono::Utc::now().timestamp_millis()
    ));
    store::atomic(
        &file,
        &serde_json::to_vec_pretty(&Package { version: 1, agent })?,
    )?;
    Ok(file)
}

impl Desktop {
    pub(super) fn market_ui(&mut self, ui: &mut egui::Ui) {
        let mut error = None;
        let mut notice = None;
        let mut install = None;
        let mut disable = None;
        let mut forget = None;
        let mut launch = None;
        let mut editor = None;
        let state = &mut self.market;
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut state.search)
                    .desired_width(190.)
                    .hint_text(t!(
                        "Find an agent or instructions",
                        "Tìm agent hoặc chỉ dẫn"
                    )),
            );
            if ui
                .add(primary(t!("+ Create agent", "+ Tạo agent")))
                .clicked()
            {
                let mut role = self.engine.settings.roles[0].clone();
                role.name.clear();
                role.read_only = true;
                editor = Some(Editor {
                    role,
                    session: None,
                    new: true,
                });
            }
            if ui.button(t!("Package folder", "Thư mục gói")).clicked() {
                let path = self.engine.store.dir.join("market");
                match store::private_dir(&path) {
                    Ok(()) => review::open_code(&path),
                    Err(e) => error = Some(e),
                }
            }
        });
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut state.path)
                    .desired_width((ui.available_width() - 134.).max(80.))
                    .hint_text(t!(
                        "Path to a local JSON package or SKILL.md",
                        "Đường dẫn gói JSON hoặc SKILL.md nội bộ"
                    )),
            );
            if ui.button(t!("Preview", "Xem trước")).clicked() {
                state.package = None;
                match load(Path::new(state.path.trim())) {
                    Ok(p) => state.package = Some(p),
                    Err(e) => error = Some(e),
                }
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            let mut dismiss = false;
            if let Some(package) = &state.package {
                let r = &package.agent;
                ui.label(
                    RichText::new(format!(
                        "{}   ·   {}   ·   {}",
                        r.name,
                        r.engine.label(),
                        rights(r)
                    ))
                    .color(GOLD),
                );
                ui.label(&r.instructions);
                ui.horizontal(|ui| {
                    if ui
                        .add(primary(t!("Configure and install", "Cấu hình và cài")))
                        .clicked()
                    {
                        editor = Some(Editor {
                            role: r.clone(),
                            session: None,
                            new: true,
                        });
                    }
                    if ui.button(t!("Skip", "Bỏ qua")).clicked() {
                        dismiss = true;
                    }
                });
                ui.separator();
            }
            if dismiss {
                state.package = None;
            }
            let search = sessions::folded(&state.search);
            for (n, r) in self.engine.settings.roles.iter().enumerate() {
                if n == 0 || !matches(r, &search) {
                    continue;
                }
                ui.push_id(n, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&r.name).font(bold(15.)).color(ACCENT));
                        ui.small(format!(
                            "{}  ·  {}  ·  {}",
                            self.engine.settings.rooms[r.room],
                            r.engine.label(),
                            rights(r)
                        ));
                        if ui.button(t!("Assign work", "Giao việc")).clicked() {
                            launch = Some(r.name.clone());
                        }
                        if r.private {
                            icons::private_badge(ui);
                            return;
                        }
                        if ui.button(t!("Edit", "Sửa")).clicked() {
                            editor = Some(Editor {
                                role: r.clone(),
                                session: None,
                                new: false,
                            });
                        }
                        if ui.button(t!("Duplicate", "Nhân bản")).clicked() {
                            let mut role = r.clone();
                            role.name.push_str("-copy");
                            editor = Some(Editor {
                                role,
                                session: None,
                                new: true,
                            });
                        }
                        if ui.button(t!("Export package", "Xuất gói")).clicked() {
                            match export(&self.engine.store.dir, r.clone()) {
                                Ok(path) => {
                                    state.path = path.display().to_string();
                                    ui.ctx().copy_text(state.path.clone());
                                    notice = Some(t!(
                                        "Package path copied",
                                        "Đã sao chép đường dẫn gói"
                                    ));
                                }
                                Err(e) => error = Some(e),
                            }
                        }
                        if !matches!(r.name.as_str(), "lead" | "deputy-lead")
                            && ui.button(t!("Turn off", "Tắt")).clicked()
                        {
                            disable = Some(n);
                        }
                    });
                    if r.private {
                        ui.small(tf!(
                            "{} · {} · Managed in your private profile",
                            "{} · {} · Quản lý trong hồ sơ cá nhân",
                            r.model,
                            r.effort
                        ));
                        ui.separator();
                        return;
                    }
                    ui.add(
                        egui::Label::new(
                            RichText::new(context::truncate(&r.instructions, 150))
                                .size(13.)
                                .color(SECONDARY),
                        )
                        .truncate(),
                    )
                    .on_hover_text(&r.instructions);
                    ui.separator();
                });
            }
            for (n, r) in self.engine.settings.disabled.iter().enumerate() {
                if !matches(r, &search) {
                    continue;
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label(tf!("{}  ·  Off", "{}  ·  Đã tắt", r.name));
                    if ui.button(t!("Turn back on", "Bật lại")).clicked() {
                        install = Some((r.clone(), Some(n)));
                    }
                    if ui
                        .button(t!("Remove and save package", "Gỡ và lưu gói"))
                        .clicked()
                    {
                        forget = Some(n);
                    }
                });
            }
            for r in roster().into_iter().skip(1) {
                if !matches(&r, &search)
                    || self
                        .engine
                        .settings
                        .roles
                        .iter()
                        .chain(&self.engine.settings.disabled)
                        .any(|a| a.name == r.name)
                {
                    continue;
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label(tf!(
                        "{}   ·   Built-in template",
                        "{}   ·   Mẫu tích hợp",
                        r.name
                    ));
                    if ui.button(t!("Install", "Cài đặt")).clicked() {
                        install = Some((r.clone(), None));
                    }
                });
            }
        });
        if let Some(ed) = editor {
            state.package = None;
            self.editor = Some(ed);
        }
        if let Some(n) = disable {
            let mut cfg = self.engine.settings.clone();
            cfg.disabled.push(cfg.roles.remove(n));
            match self.engine.store.save_settings(&cfg) {
                Ok(()) => self.engine.settings = cfg,
                Err(e) => error = Some(e),
            }
        }
        if let Some(n) = forget {
            let mut cfg = self.engine.settings.clone();
            let role = cfg.disabled.remove(n);
            match export(&self.engine.store.dir, role).and_then(|file| {
                self.engine.store.save_settings(&cfg)?;
                Ok(file)
            }) {
                Ok(file) => {
                    self.engine.settings = cfg;
                    state.path = file.display().to_string();
                }
                Err(e) => error = Some(e),
            }
        }
        if let Some((role, n)) = install {
            let old = self.engine.settings.clone();
            if let Some(n) = n {
                self.engine.settings.disabled.remove(n);
            }
            if let Err(e) = self.engine.add_role(role) {
                self.engine.settings = old;
                error = Some(e);
            }
        }
        if let Some(name) = launch {
            self.begin(&name);
        }
        if let Some(e) = error {
            self.error(e);
        }
        if let Some(msg) = notice {
            self.note(msg);
        }
    }
}
fn rights(role: &Role) -> &str {
    if role.read_only {
        t!("Read-only", "Chỉ đọc")
    } else {
        t!("Can edit", "Có quyền sửa")
    }
}
fn matches(role: &Role, q: &str) -> bool {
    q.is_empty()
        || role.name.to_lowercase().contains(q)
        || sessions::folded(&role.instructions).contains(q)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn export_preserves_role_and_blocks_invalid_import() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let role = roster().remove(3);
        let path = export(dir.path(), role.clone())?;
        let restored = load(&path)?.agent;
        assert_eq!(restored.name, role.name);
        assert_eq!(restored.instructions, role.instructions);
        assert_eq!(restored.read_only, role.read_only);
        let mut local = role.clone();
        local.private = true;
        assert!(export(dir.path(), local).is_err());
        let mut invalid = role;
        invalid.room = ROOMS.len();
        std::fs::write(
            &path,
            serde_json::to_vec(&Package {
                version: 1,
                agent: invalid,
            })?,
        )?;
        assert!(load(&path).is_err());
        Ok(())
    }
}
