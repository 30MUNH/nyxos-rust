use super::*;

pub(super) fn role_label(role: &Role) -> &str {
    if role.is_direct() {
        t!("Direct", "Trực tiếp")
    } else {
        &role.name
    }
}

pub(super) fn effort(ui: &mut egui::Ui, role: &mut Role) {
    if role.engine.is_api() {
        ui.small(t!("Set by model", "Theo model"));
        return;
    }
    let claude = role.engine == Provider::Claude;
    egui::ComboBox::from_id_salt("effort")
        .width(96.)
        .selected_text(if role.effort.is_empty() {
            t!("Default", "Mặc định")
        } else {
            &role.effort
        })
        .show_ui(ui, |ui| {
            for e in [
                "", "minimal", "low", "medium", "high", "xhigh", "max", "ultra",
            ] {
                if claude && matches!(e, "minimal" | "ultra") {
                    continue;
                }
                ui.selectable_value(
                    &mut role.effort,
                    e.into(),
                    if e.is_empty() {
                        t!("Default", "Mặc định")
                    } else {
                        e
                    },
                );
            }
        });
}
fn model(ui: &mut egui::Ui, role: &mut Role, cfg: &Settings) -> bool {
    let mut refresh = false;
    let models = cfg.models_for(role.engine);
    ui.horizontal(|ui| {
        ui.label("Model");
        egui::ComboBox::from_id_salt("model")
            .width(166.)
            .selected_text(if role.model.is_empty() {
                t!("Default", "Mặc định")
            } else {
                role.model.as_str()
            })
            .show_ui(ui, |ui| {
                if !role.engine.is_api() {
                    ui.selectable_value(
                        &mut role.model,
                        String::new(),
                        t!("CLI default", "Mặc định CLI"),
                    );
                }
                for name in models {
                    ui.selectable_value(&mut role.model, name.clone(), name);
                }
            });
        if role.engine == Provider::Codex {
            refresh = ui
                .button("↻")
                .on_hover_text(t!("Get models from Codex", "Lấy model từ Codex"))
                .clicked();
        }
        ui.add(
            egui::TextEdit::singleline(&mut role.model)
                .desired_width(138.)
                .hint_text(t!("Model ID", "ID model")),
        );
    });
    ui.horizontal_wrapped(|ui| {
        ui.label("Effort");
        effort(ui, role);
        if role.engine.is_api() {
            role.read_only = true;
            ui.label(t!(
                "Text · Read-only · No tools",
                "Văn bản · Chỉ đọc · Không chạy công cụ"
            ));
        } else if role.name == "cross-reviewer" || cfg.review_only(role.engine) {
            role.read_only = true;
            ui.label(t!("Read-only", "Chỉ đọc"));
        } else {
            ui.checkbox(&mut role.read_only, t!("Read-only", "Chỉ đọc"));
        }
    });
    role.auto_model = !role.engine.is_api() && role.model.is_empty();
    refresh
}
fn provider(ui: &mut egui::Ui, role: &mut Role, cfg: &Settings, session: bool) {
    ui.horizontal_wrapped(|ui| {
        ui.label("AI");
        if role.engine.is_api() && cfg.api(role.engine).is_none() {
            ui.colored_label(
                GOLD,
                tf!("{} is turned off", "{} đang tắt", role.engine.label()),
            );
        }
        let direct = session && role.is_direct();
        for p in cfg.providers() {
            if ui
                .selectable_value(&mut role.engine, p, p.label())
                .on_hover_text(if cfg.review_only(p) {
                    t!(
                        "Chat and review · read-only",
                        "Hội thoại và rà soát · chỉ đọc"
                    )
                } else {
                    t!("Follows the agent's permissions", "Theo quyền của agent")
                })
                .changed()
            {
                role.model = if matches!(p, Provider::Api(_) | Provider::Plugin(_)) {
                    cfg.models_for(p).first().cloned().unwrap_or_default()
                } else {
                    String::new()
                };
                role.auto_model = !p.is_api();
                role.effort.clear();
                if direct {
                    role.name = if p.is_api() || matches!(p, Provider::Plugin(_)) {
                        format!("ai-{}", p.label().to_lowercase())
                    } else {
                        p.label().to_lowercase()
                    }
                }
            }
        }
    });
}
impl Desktop {
    pub(super) fn pick(&mut self, attachment: bool) {
        let default = std::env::home_dir().unwrap_or_default();
        let current = self
            .engine
            .selected()
            .map(|i| self.engine.sessions[i].cwd.clone());
        let directory = if !attachment && !self.path.is_empty() {
            PathBuf::from(&self.path)
        } else if attachment {
            current.unwrap_or(default)
        } else {
            default
        };
        self.picker = Some(Picker {
            directory,
            attachment,
            filter: String::new(),
        });
    }
    fn picker(&mut self, ctx: &egui::Context) {
        let Some(p) = &mut self.picker else { return };
        let mut open = true;
        let mut chosen = None;
        egui::Window::new(if p.attachment {
            t!("Attach", "Đính kèm")
        } else {
            t!("Choose project", "Chọn dự án")
        })
        .default_width(540.)
        .collapsible(false)
        .open(&mut open)
        .constrain_to(self.area)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("↑").clicked() {
                    p.directory.pop();
                    p.filter.clear();
                }
                ui.add(egui::Label::new(p.directory.display().to_string()).wrap());
            });
            ui.add(
                egui::TextEdit::singleline(&mut p.filter)
                    .hint_text(t!("Filter by name…", "Lọc theo tên…"))
                    .desired_width(f32::INFINITY),
            );
            let Ok(contents) = p.directory.read_dir() else {
                ui.colored_label(
                    RED,
                    t!("The folder could not be read", "Không thể đọc thư mục"),
                );
                return;
            };
            let mut entries: Vec<_> = contents
                .flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().to_string();
                    let ty = e.file_type().ok()?;
                    if name.starts_with('.') && !p.filter.starts_with('.')
                        || !name.to_lowercase().contains(&p.filter.to_lowercase())
                    {
                        return None;
                    }
                    if ty.is_dir() || p.attachment && ty.is_file() {
                        Some((!ty.is_dir(), name, e.path()))
                    } else {
                        None
                    }
                })
                .collect();
            entries.sort();
            egui::ScrollArea::vertical()
                .max_height(345.)
                .show(ui, |ui| {
                    for (file, name, path) in entries {
                        let label = if file { name } else { format!("▸  {name}/") };
                        if ui.selectable_label(false, label).clicked() {
                            if file {
                                chosen = Some(path)
                            } else {
                                p.directory = path;
                                p.filter.clear();
                            }
                        }
                    }
                });
            if !p.attachment
                && ui
                    .add(primary(t!("Use this folder", "Dùng thư mục này")))
                    .clicked()
            {
                chosen = Some(p.directory.clone())
            }
        });
        if let Some(path) = chosen {
            if p.attachment {
                self.attach(path)
            } else {
                self.path = path.display().to_string();
            }
            open = false;
        }
        if !open {
            self.picker = None;
        }
    }
    fn new_session(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut create = false;
        egui::Window::new(t!("New session", "Phiên mới"))
            .id(egui::Id::unique("session-new"))
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .resizable(false)
            .default_width(486.)
            .open(&mut open)
            .collapsible(false)
            .constrain_to(self.area)
.show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 11.;
                ui.label(
                    RichText::new(t!("Working folder", "Thư mục làm việc"))
                        .font(bold(14.))
                        .color(SECONDARY),
                );
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.path)
                            .hint_text(t!("Leave empty to create a separate folder", "Trống để tạo thư mục riêng"))
                            .desired_width(320.),
                    );
                    if ui.button(t!("Choose…", "Chọn…")).clicked() {
                        self.pick(false);
                    }
                    if Icon::Close.button(ui, t!("Clear folder", "Bỏ chọn thư mục"), false).clicked() {
                        self.path.clear();
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("Agent");
                    egui::ComboBox::from_id_salt("new-agent")
                        .width(230.)
                        .selected_text(role_label(&self.role))
                        .show_ui(ui, |ui| {
                            for r in &self.engine.settings.roles {
                                if ui
                                    .selectable_label(
                                        self.role.name == r.name,
                                        format!("{}  ·  {}{}", role_label(r), r.engine.label(),if r.private {t!(" · Private", " · Riêng")} else {""}),
                                    )
                                    .clicked()
                                {
                                    self.role = r.clone();
                                }
                            }
                        });
                });
                if self.role.private {
                    self.isolated=false;
                    ui.horizontal_wrapped(|ui|{
                        icons::private_badge(ui);
                        ui.label(tf!("Read-only · {} · {}", "Chỉ đọc · {} · {}",self.role.model,self.role.effort));
                    });
                } else {
                provider(ui, &mut self.role, &self.engine.settings, true);
                if self.role.engine.is_api() {
                    self.isolated = false;
                } else {
                    ui.horizontal_wrapped(|ui|{
                        ui.checkbox(&mut self.isolated,t!("Separate worktree from HEAD", "Worktree riêng từ HEAD")).on_hover_text(t!("Created when you send the first message. Uncommitted edits stay in the original folder.", "Tạo khi gửi tin đầu tiên. Các chỉnh sửa chưa commit ở thư mục gốc được giữ tại chỗ."));
                    });
                }
                if model(ui, &mut self.role, &self.engine.settings) {
                    self.refresh();
                }
                }
                if !self.role.instructions.is_empty() {
                    egui::ScrollArea::vertical().max_height(78.).show(ui, |ui| {
                        ui.label(
                            RichText::new(context::truncate(&self.role.instructions, 380))
                                .size(13.5)
                                .color(MUTED),
                        );
                    });
                }
                ui.separator();
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), 32.),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        create = ui
                            .add_enabled(
                                self.role.valid() && self.picker.is_none() && self.engine.settings.providers().any(|p| p == self.role.engine),
                                primary(t!("Create session", "Tạo phiên")),
                            )
                            .clicked();
                        if ui.button(t!("Cancel", "Hủy")).clicked() {
                            self.new = false;
                        }
                    },
                );
            });
        if !open {
            self.new = false;
        }
        if create && let Err(e) = self.create() {
            self.error(e)
        }
    }
    fn team_dialog(&mut self, ctx: &egui::Context) {
        let mut open = true;
        egui::Window::new(t!("NyxOS team", "Đội NyxOS"))
            .default_width(775.)
            .default_pos(egui::pos2(
                (ctx.content_rect().width() - 775.).max(0.) * 0.5,
                65.,
            ))
            .open(&mut open)
            .constrain_to(self.area)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.add(primary(t!("+ Add agent", "+ Thêm agent"))).clicked() {
                        let mut role = self.engine.settings.roles[0].clone();
                        role.name.clear();
                        role.read_only = true;
                        role.room = 7;
                        self.editor = Some(Editor {
                            role,
                            session: None,
                            new: true,
                        });
                    }
                    if ui.button(t!("Set up team", "Thiết lập đội")).clicked() {
                        self.setup = Some(setup::Setup::new(false));
                        self.team = false;
                    }
                    if ui.button(t!("Refresh models", "Làm mới model")).clicked() {
                        self.refresh()
                    }
                    if self.models.is_some() {
                        ui.small(t!("Loading models…", "Đang tải model…"));
                    }
                });
                let mut start = None;
                egui::ScrollArea::vertical()
                    .max_height(480.)
                    .show(ui, |ui| {
                        for role in &self.engine.settings.roles {
                            ui.push_id(&role.name, |ui| {
                                ui.separator();
                                ui.horizontal(|ui| {
                                    if ui
                                        .add_sized([155., 28.], egui::Button::new(role_label(role)))
                                        .on_hover_text(&role.instructions)
                                        .clicked()
                                    {
                                        start = Some(role.name.clone());
                                    }
                                    ui.colored_label(ACCENT, role.engine.label());
                                    ui.label(if role.name == DIRECT {
                                        t!("Default", "Mặc định")
                                    } else {
                                        &self.engine.settings.rooms[role.room]
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if role.private {
                                                icons::private_badge(ui);
                                            } else if ui.button(t!("Edit", "Sửa")).clicked() {
                                                self.editor = Some(Editor {
                                                    role: role.clone(),
                                                    new: false,
                                                    session: None,
                                                });
                                            }
                                            let rights = if role.read_only {
                                                t!("Read", "Đọc")
                                            } else {
                                                "Workspace"
                                            };
                                            let mode = if role.model.is_empty() {
                                                t!("Auto", "Tự động")
                                            } else {
                                                &role.model
                                            };
                                            ui.small(format!(
                                                "{mode}  {}  ·  {rights}",
                                                role.effort
                                            ));
                                        },
                                    );
                                });
                            });
                        }
                    });
                if let Some(name) = start {
                    self.begin(&name);
                    self.team = false;
                }
            });
        if !open {
            self.team = false;
        }
    }
    fn edit(&mut self, ctx: &egui::Context) {
        let Some(mut ed) = self.editor.take() else {
            return;
        };
        let mut open = true;
        if ed.role.private {
            return;
        }
        let mut saved = false;
        egui::Window::new(t!("Configure agent", "Cấu hình agent"))
            .id(egui::Id::unique("role-edit"))
            .open(&mut open)
            .default_width(470.)
            .constrain_to(self.area)
            .show(ctx, |ui| {
                if ed.new {
                    ui.add(
                        egui::TextEdit::singleline(&mut ed.role.name)
                            .hint_text(t!("Agent name", "Tên agent")),
                    );
                } else {
                    ui.heading(role_label(&ed.role));
                }
                if ed.session.is_none() {
                    provider(ui, &mut ed.role, &self.engine.settings, false)
                } else {
                    ui.label(ed.role.engine.label());
                }
                if model(ui, &mut ed.role, &self.engine.settings) {
                    self.refresh()
                }
                if ed.role.name != DIRECT && ed.session.is_none() {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.import_path)
                                .hint_text(t!(
                                    "Path to a .md role file",
                                    "Đường dẫn tệp vai trò .md"
                                ))
                                .desired_width(300.),
                        );
                        if ui.button(t!("Read instructions", "Đọc chỉ dẫn")).clicked() {
                            let file = PathBuf::from(self.import_path.trim());
                            match context::role_instructions(&file) {
                                Ok(text) => {
                                    ed.role.instructions = text;
                                    if ed.new && ed.role.name.is_empty() {
                                        ed.role.name = file
                                            .file_stem()
                                            .unwrap_or_default()
                                            .to_string_lossy()
                                            .to_string();
                                    }
                                    self.import_path.clear();
                                }
                                Err(e) => self.error(e),
                            }
                        }
                    });
                    egui::ComboBox::from_label(t!("Room", "Phòng"))
                        .selected_text(&self.engine.settings.rooms[ed.role.room])
                        .show_ui(ui, |ui| {
                            for (i, name) in self.engine.settings.rooms.iter().enumerate() {
                                ui.selectable_value(&mut ed.role.room, i, name);
                            }
                        });
                    ui.label(t!("Instructions", "Chỉ dẫn"));
                    ui.add(
                        egui::TextEdit::multiline(&mut ed.role.instructions)
                            .desired_width(f32::INFINITY)
                            .desired_rows(7),
                    );
                }
                let save = ui
                    .add_enabled(
                        ed.role.valid()
                            && self
                                .engine
                                .settings
                                .providers()
                                .any(|p| p == ed.role.engine),
                        primary(if ed.session.is_some() {
                            t!("Apply to session", "Áp dụng cho phiên")
                        } else {
                            t!("Save for new sessions", "Lưu cho phiên mới")
                        }),
                    )
                    .clicked();
                if save {
                    let result = if ed.new {
                        self.engine.add_role(ed.role.clone())
                    } else if let Some(i) = ed.session {
                        self.engine.configure(i, ed.role.clone())
                    } else {
                        self.engine.update_role(ed.role.clone())
                    };
                    match result {
                        Ok(()) => saved = true,
                        Err(e) => self.error(e),
                    }
                }
            });
        if open && !saved {
            self.editor = Some(ed);
        }
    }
    fn approvals(&mut self, ctx: &egui::Context) {
        if self.engine.pending.is_empty() || !self.approval_open {
            return;
        }
        enum Decision {
            Allow,
            Direct,
            Deny,
        }
        let mut decision = None;
        egui::Window::new(tf!("Needs approval ({})", "Chờ duyệt ({})", self.engine.pending.len()))
            .id(egui::Id::unique("approval"))
            .default_width(490.)
            .anchor(egui::Align2::RIGHT_TOP, [-14., 57.])
            .collapsible(false)
            .constrain_to(self.area)
.show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(ctx.content_rect().height() * 0.62)
                    .show(ui, |ui| {
                        for (n, p) in self.engine.pending.iter_mut().enumerate() {
                            ui.push_id((p.session, p.request.id.to_string()), |ui| {
                                if let Some(s) =
                                    self.engine.sessions.iter().find(|s| s.id == p.session)
                                {
                                    ui.colored_label(
                                        GOLD,
                                        format!("#{} · {} · {}", s.id, s.role.name, s.display()),
                                    );
                                    ui.small(s.cwd.display().to_string());
                                }
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&p.request.detail).monospace().size(12.),
                                    )
                                    .wrap()
                                    .selectable(true),
                                );
                                let delegate = p.request.is_delegation();
                                let personal = delegate
                                    && self.engine.settings.roles.iter().any(|role| {
                                        role.private
                                            && p.request.params["arguments"]["role"] == role.name
                                    });
                                if personal {
                                    p.isolate = false;
                                    ui.horizontal(|ui| {
                                        icons::private_badge(ui);
                                        ui.label(t!("Returns a summary only", "Chỉ trả tóm tắt"));
                                    });
                                } else if delegate {
                                    ui.checkbox(
                                        &mut p.isolate,
                                        t!("Run in a separate Git worktree from HEAD", "Chạy trong Git worktree riêng từ HEAD"),
                                    );
                                }
                                if p.request.method == "item/tool/requestUserInput" {
                                    ui.add(
                                        egui::TextEdit::multiline(&mut p.answer)
                                            .hint_text(t!("One answer per line", "Một câu trả lời mỗi dòng")),
                                    );
                                }
                                ui.horizontal_wrapped(|ui| {
                                    let label = if delegate {
                                        t!("Delegate", "Giao việc")
                                    } else {
                                        t!("Allow once", "Cho phép một lần")
                                    };
                                    if ui.add(primary(label)).clicked() {
                                        decision = Some((n, Decision::Allow));
                                    }
                                    if delegate
                                        && ui
                                            .add_enabled(!p.isolate, egui::Button::new(t!("Handle it yourself", "Tự xử lý")))
                                            .on_disabled_hover_text(
                                                t!("Clear the separate worktree to work in the main session", "Bỏ chọn worktree riêng để làm trong phiên chính"),
                                            )
                                            .on_hover_text(
                                                t!("Ask the main session to do this in the current folder", "Yêu cầu phiên chính tự làm trong thư mục hiện tại"),
                                            )
                                            .clicked()
                                    {
                                        decision = Some((n, Decision::Direct));
                                    }
                                    if ui.button(t!("Reject", "Từ chối")).clicked() {
                                        decision = Some((n, Decision::Deny));
                                    }
                                    ui.weak(tf!("{} s left", "Còn {} s",
                                        600u64.saturating_sub(p.since.elapsed().as_secs())
                                    ));
                                });
                                ui.separator();
                            });
                        }
                    });
            });
        if let Some((n, action)) = decision {
            let result = match action {
                Decision::Allow => self.engine.decide(n, true),
                Decision::Direct => self.engine.handle_directly(n),
                Decision::Deny => self.engine.decide(n, false),
            };
            if let Err(e) = result {
                self.error(e)
            }
        }
    }
    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        if self.settings {
            let mut open = true;
            egui::Window::new(t!("Settings", "Cài đặt"))
                .open(&mut open)
                .constrain_to(self.area)
.show(ctx, |ui| {
                    if ui.horizontal(|ui| language(ui, &mut self.engine.settings)).inner {
                        self.engine.save_config();
                    }
                    let cfg = &mut self.engine.settings;
                    ui.horizontal(|ui|{
                        ui.selectable_value(&mut cfg.lighting,Lighting::Auto,t!("Real time", "Giờ thật"));
                        ui.selectable_value(&mut cfg.lighting,Lighting::Day,t!("Day", "Ban ngày"));
                        ui.selectable_value(&mut cfg.lighting,Lighting::Night,t!("Night", "Ban đêm"));
                    });
                    ui.checkbox(&mut cfg.reduced_motion, t!("Reduce motion", "Giảm chuyển động"));
                    ui.checkbox(&mut cfg.notifications,t!("Desktop notifications when the window is in the background", "Thông báo desktop khi cửa sổ ở nền"));
                    ui.checkbox(&mut self.office.labels,t!("Room and agent names", "Tên phòng và agent"));
                    ui.small(t!("Left-drag to rotate, right-drag or Shift + drag to move. Scroll to zoom, double-click a room to go closer.", "Kéo trái để xoay, kéo phải hoặc Shift + kéo để di chuyển. Cuộn để zoom, nhấp đúp vào phòng để phóng gần."));
                    ui.small(t!("WASD · Move     Q/E · Rotate     1–9 · Rooms     Home · Overview", "WASD · Di chuyển     Q/E · Xoay     1–9 · Phòng     Home · Toàn cảnh"));
                    ui.checkbox(&mut cfg.memory, t!("Add project experience when sending", "Nhắc kinh nghiệm dự án khi gửi"));
                    ui.small(t!("Only counts turns and error groups by role over 30 days.", "Chỉ tổng hợp số lượt và nhóm lỗi theo vai trò trong 30 ngày."));
                    ui.separator();
                    ui.label(t!("Rooms · up to two VIP", "Phòng làm việc · tối đa hai VIP"));
                    for (index, name) in cfg.rooms.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(name).char_limit(28));
                            if !matches!(index, 0 | 6 | 7) {
                                let vip = cfg.vip.contains(&index);
                                if ui
                                    .add_enabled(
                                        vip || cfg.vip.len() < 2,
                                        egui::Button::new("VIP").selected(vip),
                                    )
                                    .clicked()
                                {
                                    if vip {
                                        cfg.vip.retain(|n| *n != index)
                                    } else {
                                        cfg.vip.push(index)
                                    }
                                }
                            }
                        });
                    }
                    if ui.add(primary(t!("Save", "Lưu"))).clicked() {
                        self.engine.save_config();
                        self.settings = false;
                    }
                });
            if !open {
                self.settings = false;
            }
        }
        if self.team {
            self.team_dialog(ctx)
        }
        if self.new {
            self.new_session(ctx)
        }
        self.edit(ctx);
        self.picker(ctx);
        if let Some(mut rename) = self.rename.take() {
            use egui::text::{CCursor, CCursorRange};
            let mut open = true;
            let mut save = false;
            let mut cancel = false;
            egui::Window::new(t!("Rename session", "Đổi tên phiên"))
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .default_width(380.)
                .resizable(false)
                .collapsible(false)
                .open(&mut open)
                .constrain_to(self.area)
                .show(ctx, |ui| {
                    let mut edit = egui::TextEdit::singleline(&mut rename.title)
                        .id_salt(("rename", rename.index))
                        .desired_width(f32::INFINITY)
                        .margin(egui::Margin::symmetric(10, 8))
                        .hint_text(t!("Session name", "Tên phiên"))
                        .char_limit(90)
                        .show(ui);
                    if rename.focus {
                        edit.response.request_focus();
                        let selected = CCursorRange::two(
                            CCursor::new(0),
                            CCursor::new(rename.title.chars().count()),
                        );
                        edit.state.cursor.set_char_range(Some(selected));
                        edit.state.store(ctx, edit.response.id);
                        rename.focus = false;
                    }
                    let valid = !rename.title.trim().is_empty();
                    save = valid
                        && edit.response.lost_focus()
                        && ui.input(|i| i.key_pressed(Key::Enter));
                    ui.add_space(6.);
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), 32.),
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            save |= ui.add_enabled(valid, primary(t!("Save", "Lưu"))).clicked();
                            cancel = ui.button(t!("Cancel", "Hủy")).clicked();
                        },
                    );
                });
            if save {
                self.engine.sessions[rename.index].title = rename.title.trim().into();
                self.engine.save(rename.index)
            } else if open && !cancel {
                self.rename = Some(rename);
            }
        }
        self.approvals(ctx);
        if let Some(e) = self.engine.errors.first() {
            let mut open = true;
            egui::Window::new(t!("Notice", "Thông báo"))
                .open(&mut open)
                .collapsible(false)
                .constrain_to(self.area)
                .show(ctx, |ui| {
                    ui.colored_label(RED, e);
                });
            if !open {
                self.engine.errors.remove(0);
            }
        }
        if self
            .notice
            .as_ref()
            .is_some_and(|(_, start)| start.elapsed().as_secs() >= 4)
        {
            self.notice = None;
        }
        if let Some((text, _)) = &self.notice {
            egui::Area::new(egui::Id::unique("notice"))
                .anchor(egui::Align2::CENTER_TOP, [0., 60.])
                .constrain_to(self.area)
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.label(text);
                    });
                });
        }
    }
}
