use super::*;
use discovery::{PROVIDERS, Stats};
use egui::{Align, Frame, Layout, ScrollArea, Ui, vec2};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::TryRecvError,
};

fn title(ui: &mut Ui, heading: &str, detail: &str) {
    ui.label(egui::RichText::new(heading).font(bold(24.)));
    ui.colored_label(SECONDARY, detail);
    ui.add_space(14.);
}

fn card(border: Color32) -> Frame {
    Frame::NONE
        .fill(PANEL)
        .stroke(egui::Stroke::new(1_f32, border))
        .corner_radius(12.)
        .inner_margin(16)
}

/// A full-width choice. The whole row is the target and takes keyboard focus.
fn option(
    ui: &mut Ui,
    icon: Icon,
    name: &str,
    detail: &str,
    recommended: bool,
    trailing: Icon,
) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 62.), egui::Sense::hover());
    let response = icons::clickable(ui, rect, ui.scope_id().with(("setup-option", name)), name);
    let fill = if response.is_pointer_button_down_on() {
        SELECTED
    } else if response.hovered() || response.has_focus() {
        HOVER
    } else {
        FIELD
    };
    let border = if recommended || response.has_focus() {
        ACCENT
    } else {
        fill
    };
    ui.painter().rect(
        rect,
        12.,
        fill,
        egui::Stroke::new(1_f32, border),
        egui::StrokeKind::Inside,
    );
    icon.paint(ui, rect.left_center() + vec2(26., 0.), 20., ACCENT);
    icon_text(ui, rect, name, detail);
    trailing.paint(ui, rect.right_center() - vec2(24., 0.), 16., MUTED);
    response.clicked()
}

fn icon_text(ui: &Ui, rect: egui::Rect, name: &str, detail: &str) {
    let line = |top: f32, height: f32| {
        egui::Rect::from_min_max(
            rect.min + vec2(52., top),
            egui::pos2(rect.right() - 48., rect.top() + top + height),
        )
    };
    icons::text_line(ui, line(10., 20.), name, bold(15.), TEXT);
    icons::text_line(
        ui,
        line(32., 18.),
        detail,
        egui::FontId::proportional(13.),
        SECONDARY,
    );
}

struct Row {
    draft: Role,
    selected: bool,
    hits: usize,
}

fn essential(name: &str) -> bool {
    // The built-in review flow needs both read-only specialists.
    matches!(
        name,
        DIRECT | "lead" | "deputy-lead" | "cross-reviewer" | "playtest-qa"
    )
}

fn change_provider(
    role: &mut Role,
    provider: Provider,
    cfg: &Settings,
    draft: Option<&ApiProvider>,
) {
    role.engine = provider;
    role.read_only =
        cfg.review_only(provider) || cfg.roles.iter().any(|r| r.name == role.name && r.read_only);
    role.model = if PROVIDERS.contains(&provider) {
        String::new()
    } else {
        connection_models(cfg, draft, provider)
            .first()
            .cloned()
            .unwrap_or_default()
    };
    role.effort.clear();
    role.auto_model = false;
}

fn connection_models<'a>(
    cfg: &'a Settings,
    draft: Option<&'a ApiProvider>,
    provider: Provider,
) -> &'a [String] {
    if let Some(api) = draft.filter(|api| Provider::Api(api.id) == provider) {
        &api.models
    } else {
        cfg.models_for(provider)
    }
}

struct Scan {
    cancel: Arc<AtomicBool>,
    result: Receiver<Result<[Stats; 2]>>,
}
impl Drop for Scan {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

pub(super) struct Setup {
    first: bool,
    api_form: api_form::ApiForm,
    draft_api: Option<ApiProvider>,
    adding_api: bool,
    scan_open: bool,
    installed: [bool; 2],
    sources: [bool; 2],
    scan: Option<Scan>,
    stats: Option<[Stats; 2]>,
    rows: Vec<Row>,
    error: String,
}

impl Setup {
    pub(super) fn new(first: bool) -> Self {
        Self {
            first,
            api_form: Default::default(),
            draft_api: None,
            adding_api: false,
            scan_open: false,
            installed: discovery::installed(),
            sources: [true; 2],
            scan: None,
            stats: None,
            rows: vec![],
            error: String::new(),
        }
    }

    fn prepare(&mut self, cfg: &Settings, stats: Option<[Stats; 2]>) {
        let empty = [Stats::default(), Stats::default()];
        let usage = stats.as_ref().unwrap_or(&empty);
        let matched = usage.iter().any(|s| !s.roles.is_empty());
        let builtins = roster();
        self.rows.clear();
        for role in &cfg.roles {
            if role.private || !builtins.iter().any(|r| r.name == role.name) {
                continue;
            }
            let hits = usage
                .each_ref()
                .map(|s| s.roles.get(role.name.as_str()).map_or(0, |r| r.count));
            let count = hits.iter().sum::<usize>();
            let preferred = (0..2)
                .max_by_key(|&i| {
                    (
                        self.installed[i],
                        hits[i],
                        usage[i].total.count,
                        role.engine == PROVIDERS[i],
                    )
                })
                .unwrap();
            let mut draft = role.clone();
            if let Some(api) = &self.draft_api {
                change_provider(&mut draft, Provider::Api(api.id), cfg, Some(api));
            } else if self.first
                || (stats.is_some() && count > 0 && draft.engine != PROVIDERS[preferred])
            {
                change_provider(&mut draft, PROVIDERS[preferred], cfg, None);
            }
            let selected = if self.first {
                !matched || count > 0 || essential(&role.name)
            } else {
                // An existing profile must opt into each replacement.
                false
            };
            self.rows.push(Row {
                draft,
                selected,
                hits: count,
            });
        }
        if matched {
            self.rows.sort_by_key(|row| {
                (
                    row.draft.name != DIRECT,
                    std::cmp::Reverse(row.hits),
                    !essential(&row.draft.name),
                )
            });
        }
        self.stats = stats;
        self.error.clear();
    }

    fn candidate(&self, cfg: &Settings) -> Result<Settings> {
        let mut next = cfg.clone();
        next.setup_pending = false;
        if let Some(api) = &self.draft_api
            && self
                .rows
                .iter()
                .any(|r| (self.first || r.selected) && r.draft.engine == Provider::Api(api.id))
        {
            api.validate()?;
            anyhow::ensure!(
                !cfg.apis.iter().any(|a| a.id == api.id)
                    && !cfg.connectors.iter().any(|c| c.id == api.id),
                t!(
                    "That connection ID is already in use",
                    "ID kết nối đã được dùng"
                )
            );
            next.apis.push(api.clone());
        }
        for row in &self.rows {
            let role = &row.draft;
            if !self.first && !row.selected {
                continue;
            }
            anyhow::ensure!(
                role.valid() && !role.model.starts_with('-'),
                tf!(
                    "The model ID is not valid · {}",
                    "ID model chưa hợp lệ · {}",
                    role.name
                )
            );
            anyhow::ensure!(
                next.providers().any(|p| p == role.engine),
                tf!(
                    "The connection is turned off · {}",
                    "Kết nối đang tắt · {}",
                    role.engine.label()
                )
            );
            let index = next
                .roles
                .iter()
                .position(|r| !r.private && r.name == role.name)
                .context(t!(
                    "The team has changed, please open setup again",
                    "Đội đã thay đổi, hãy mở lại thiết lập"
                ))?;
            let current = &mut next.roles[index];
            current.engine = role.engine;
            current.read_only = role.read_only;
            current.model.clone_from(&role.model);
            current.effort.clone_from(&role.effort);
            current.auto_model = role.auto_model && role.model.is_empty();
            if self.first && !row.selected && !essential(&role.name) {
                next.disabled.push(next.roles.remove(index));
            }
        }
        Ok(next)
    }

    fn poll(&mut self, cfg: &Settings) {
        let Some(worker) = &self.scan else { return };
        match worker.result.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(Ok(result)) => self.prepare(cfg, Some(result)),
            _ => {
                self.error = t!(
                    "The scan was interrupted. Try again or set up manually.",
                    "Quét bị gián đoạn. Thử lại hoặc tự thiết lập."
                )
                .into()
            }
        }
        self.scan = None;
    }

    /// Returns true when the user picks the built-in team.
    fn start(&mut self, ui: &mut Ui, cfg: &Settings) -> bool {
        let compact = ui.ctx().content_rect().height() < 700.;
        ui.add_space(if compact { 4. } else { 28. });
        if self.adding_api {
            if ui.button(t!("Back", "Quay lại")).clicked() {
                self.adding_api = false;
                return false;
            }
            ui.add_space(12.);
            title(
                ui,
                t!("Use another model", "Dùng model khác"),
                t!(
                    "Connect a chat server, then choose a model.",
                    "Kết nối một máy chủ chat, rồi chọn model."
                ),
            );
            if let Some(api) = self
                .api_form
                .show(ui, cfg, t!("Use this model", "Dùng model này"))
            {
                self.draft_api = Some(api);
                self.prepare(cfg, None);
            }
            return false;
        }

        if !compact {
            icons::logo(ui, 44.);
            ui.add_space(10.);
        }
        title(
            ui,
            t!("Set up your AI team", "Thiết lập đội AI"),
            t!(
                "Choose how to start. You can change this later in AI team.",
                "Chọn một cách để bắt đầu. Bạn có thể đổi lại trong Đội ngũ AI."
            ),
        );

        // One primary action, chosen from what this machine can run right now.
        let ready = self.installed.contains(&true);
        let mut default_team = false;
        card(if ready { PURPLE } else { LINE }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                for (i, provider) in PROVIDERS.iter().enumerate() {
                    let (icon, color, state) = if self.installed[i] {
                        (Icon::Check, GREEN, t!("CLI found", "Đã tìm thấy CLI"))
                    } else {
                        (Icon::Close, GOLD, t!("CLI not found", "Chưa tìm thấy CLI"))
                    };
                    let (rect, _) = ui.allocate_exact_size(vec2(16., 20.), egui::Sense::hover());
                    icon.paint(ui, rect.center(), 15., color);
                    ui.strong(provider.label());
                    ui.colored_label(color, state);
                    ui.add_space(14.);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .button(t!("Check again", "Kiểm tra lại"))
                        .on_hover_text(t!("Look again after installing a CLI", "Tìm lại sau khi cài CLI"))
                        .clicked()
                    {
                        self.installed = discovery::installed();
                    }
                });
            });
            ui.add_space(6.);
            if self.first {
                ui.colored_label(
                    SECONDARY,
                    if ready {
                        t!("Creates every role with your CLI's default model. Start working right away.", "Tạo đủ vai trò với model mặc định của CLI. Vào làm việc ngay.")
                    } else {
                        t!("Install Codex CLI or Claude Code and check again, or use another model below.", "Cài Codex CLI hoặc Claude Code rồi kiểm tra lại, hoặc dùng model khác bên dưới.")
                    },
                );
                ui.add_space(8.);
                let label = t!("Use the default team", "Dùng đội mặc định");
                let button = if ready {
                    primary(label)
                } else {
                    egui::Button::new(label)
                };
                default_team = ui.add_sized([200., 38.], button).clicked();
            }
        });
        ui.add_space(if compact { 10. } else { 18. });
        ui.colored_label(
            MUTED,
            if self.first {
                t!("Other ways", "Cách khác")
            } else {
                t!("Choose how to update", "Chọn cách cập nhật")
            },
        );
        ui.add_space(2.);

        if option(
            ui,
            Icon::Chat,
            t!("Use another model", "Dùng model khác"),
            t!(
                "Ollama, LM Studio, Gemini, OpenRouter or any OpenAI-compatible server",
                "Ollama, LM Studio, Gemini, OpenRouter hoặc máy chủ tương thích OpenAI"
            ),
            !ready && self.first,
            Icon::Right,
        ) {
            self.scan = None;
            self.error.clear();
            self.adding_api = true;
        }
        if option(
            ui,
            Icon::Search,
            t!("Scan and see suggestions", "Quét và xem gợi ý"),
            t!(
                "Suggests roles from the Codex and Claude sessions on this machine",
                "Đề xuất vai trò từ các phiên Codex và Claude trên máy này"
            ),
            false,
            if self.scan_open { Icon::Up } else { Icon::Down },
        ) {
            self.scan_open = !self.scan_open;
        }
        if self.scan_open || self.scan.is_some() {
            self.scan_ui(ui);
        }
        if option(
            ui,
            Icon::Settings,
            t!("Set up manually", "Tự thiết lập"),
            t!(
                "Choose the AI, model and effort for each role",
                "Chọn AI, model và Effort cho từng vai trò"
            ),
            false,
            Icon::Right,
        ) {
            self.scan = None;
            self.prepare(cfg, None);
        }
        ui.add_space(12.);
        default_team
    }

    fn scan_ui(&mut self, ui: &mut Ui) {
        card(LINE).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.colored_label(SECONDARY, t!("NyxOS reads the messages you sent and the model IDs in recent JSONL files. Everything stays on this machine, with no AI calls and no imported conversations.", "NyxOS đọc tin nhắn bạn đã gửi và ID model trong các tệp JSONL gần đây. Chỉ phân tích trên máy, không gọi AI hay nhập hội thoại."));
            ui.add_space(6.);
            for (i, provider) in PROVIDERS.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.add_enabled(self.scan.is_none(), egui::Checkbox::new(&mut self.sources[i], provider.label()));
                    ui.small(if i == 0 { "CODEX_HOME / sessions" } else { "CLAUDE_CONFIG_DIR / projects" });
                });
            }
            ui.add_space(6.);
            ui.horizontal_wrapped(|ui| {
                if self.scan.is_some() {
                    ui.spinner();
                    ui.label(t!("Analyzing…", "Đang phân tích…"));
                    if ui.button(t!("Stop scan", "Dừng quét")).clicked() { self.scan = None; }
                } else if ui.add_enabled(self.sources.contains(&true), egui::Button::new(t!("Start scan", "Bắt đầu quét"))).clicked() {
                    let sources = self.sources;
                    let cancel = Arc::new(AtomicBool::new(false));
                    let token = cancel.clone();
                    self.error.clear();
                    self.scan = Some(Scan {
                        cancel,
                        result: background(ui.ctx(), move || Ok(discovery::scan(sources, &token))),
                    });
                }
                ui.small(t!("Up to 48 files and 16 MiB per source.", "Tối đa 48 tệp và 16 MiB mỗi nguồn."));
            });
            if !self.error.is_empty() {
                ui.colored_label(RED, &self.error);
            }
        });
    }

    fn review(&mut self, ui: &mut Ui, cfg: &Settings) {
        let draft = self.draft_api.as_ref();
        let providers: Vec<_> = cfg
            .providers()
            .chain(draft.map(|api| Provider::Api(api.id)))
            .collect();
        ui.label(
            egui::RichText::new(if self.stats.is_some() {
                t!("Suggested AI team", "Đội AI đề xuất")
            } else {
                t!("Set up your AI team manually", "Tự thiết lập đội AI")
            })
            .font(bold(20.)),
        );
        let unmatched = self
            .stats
            .as_ref()
            .is_some_and(|stats| stats.iter().all(|s| s.roles.is_empty()));
        if unmatched {
            ui.colored_label(
                GOLD,
                t!(
                    "There is not enough data to suggest roles. You can choose them yourself.",
                    "Chưa đủ dữ liệu để gợi ý chuyên môn. Bạn có thể chọn thủ công."
                ),
            );
        }
        ui.colored_label(
            SECONDARY,
            if self.first {
                t!("Clear the agents you don't need yet. You can turn them back on in the Agent library. Leave the model empty to use the CLI default.", "Bỏ chọn agent bạn chưa cần, có thể bật lại trong Kho agent. Để trống model để dùng mặc định của CLI.")
            } else {
                t!("Only the rows you select are updated for new sessions. Leave the model empty to use the CLI default.", "Chỉ các dòng bạn chọn được cập nhật cho phiên mới. Để trống model để dùng mặc định của CLI.")
            },
        );
        if let Some(api) = draft {
            ui.colored_label(ACCENT, format!("{} · {}", api.id.as_str(), api.base_url));
        }
        if let Some(stats) = &self.stats {
            ui.horizontal_wrapped(|ui| {
                for (i, s) in stats.iter().enumerate().filter(|(i, _)| self.sources[*i]) {
                    let limit = if s.limited {
                        t!(" · limited", " · đã giới hạn")
                    } else {
                        ""
                    };
                    ui.colored_label(
                        ACCENT,
                        tf!(
                            "{} · {} sessions · skipped {}{limit}   ",
                            "{} · {} phiên · bỏ qua {}{limit}   ",
                            PROVIDERS[i].label(),
                            s.total.count,
                            s.skipped
                        ),
                    )
                    .on_hover_text(t!(
                        "Each session counts once per role.",
                        "Mỗi phiên chỉ tính một lần cho từng chuyên môn."
                    ));
                }
            });
        }
        ui.add_space(6.);

        ui.horizontal_wrapped(|ui| {
            if ui
                .button(t!(
                    "Use the Direct configuration for selected rows",
                    "Dùng cấu hình Trực tiếp cho các dòng đã chọn"
                ))
                .on_hover_text(t!(
                    "Copies the AI, model and effort from the first row",
                    "Chép AI, model và Effort của dòng đầu tiên"
                ))
                .clicked()
            {
                let direct = self.rows[0].draft.clone();
                for row in self.rows.iter_mut().skip(1).filter(|r| r.selected) {
                    change_provider(&mut row.draft, direct.engine, cfg, draft);
                    row.draft.model.clone_from(&direct.model);
                    row.draft.effort.clone_from(&direct.effort);
                }
            }
            if !self.first && ui.button(t!("Clear all", "Bỏ chọn tất cả")).clicked() {
                for row in &mut self.rows {
                    row.selected = false
                }
            }
        });
        ui.add_space(8.);
        // The other columns need about 610 points. Give the rest to the model ID.
        let field = (ui.available_width() - 610.).clamp(184., 340.);
        ScrollArea::both().auto_shrink([false; 2]).show(ui, |ui| {
            egui::Grid::new("setup-table")
                .striped(true)
                .spacing([12., 9.])
                .min_row_height(29.)
                .show(ui, |ui| {
                    for name in [
                        "Agent",
                        t!("Suggested", "Gợi ý"),
                        "AI",
                        t!("Model ID", "ID model"),
                        "Effort",
                        t!("Used before", "Từng dùng"),
                    ] {
                        ui.colored_label(MUTED, name);
                    }
                    ui.end_row();
                    for (i, row) in self.rows.iter_mut().enumerate() {
                        let role = &mut row.draft;
                        let label = if role.name == DIRECT {
                            t!("Direct", "Trực tiếp")
                        } else {
                            &role.name
                        };
                        let required = self.first && essential(&role.name);
                        ui.add_enabled(!required, egui::Checkbox::new(&mut row.selected, label))
                            .on_hover_text(&role.instructions);
                        if row.hits > 0 {
                            ui.colored_label(GREEN, tf!("{} sessions", "{} phiên", row.hits));
                        } else if essential(&role.name) {
                            ui.small(t!("Core", "Cơ bản")).on_hover_text(t!(
                                "Needed for coordination and code review",
                                "Cần cho điều phối và duyệt mã"
                            ));
                        } else {
                            ui.small("—");
                        }
                        ui.push_id(("setup-provider", i), |ui| {
                            egui::ComboBox::from_id_salt("provider")
                                .width(88.)
                                .selected_text(role.engine.label())
                                .show_ui(ui, |ui| {
                                    for &p in &providers {
                                        if ui
                                            .selectable_label(p == role.engine, p.label())
                                            .clicked()
                                            && role.engine != p
                                        {
                                            change_provider(role, p, cfg, draft);
                                        }
                                    }
                                });
                        });
                        ui.push_id(("setup-model", i), |ui| {
                            ui.horizontal(|ui| {
                                let models = connection_models(cfg, draft, role.engine);
                                let list = !PROVIDERS.contains(&role.engine) && !models.is_empty();
                                if list {
                                    egui::ComboBox::from_id_salt("list")
                                        .width(46.)
                                        .selected_text("ID")
                                        .show_ui(ui, |ui| {
                                            for id in models {
                                                if ui
                                                    .selectable_label(role.model == *id, id)
                                                    .clicked()
                                                {
                                                    role.model.clone_from(id);
                                                    role.auto_model = false;
                                                }
                                            }
                                        });
                                }
                                let hint = if role.engine.is_api() {
                                    t!("Chat model ID", "ID model chat")
                                } else {
                                    t!("Default", "Mặc định")
                                };
                                if ui
                                    .add(
                                        egui::TextEdit::singleline(&mut role.model)
                                            // The grid starts each column at its header width.
                                            .min_size(vec2(
                                                if list { field - 54. } else { field },
                                                0.,
                                            ))
                                            .hint_text(hint),
                                    )
                                    .changed()
                                {
                                    role.auto_model = false;
                                }
                            });
                        });
                        ui.push_id(("effort", i), |ui| dialogs::effort(ui, role));
                        let model = self.stats.as_ref().and_then(|stats| {
                            let index = PROVIDERS.iter().position(|&p| p == role.engine)?;
                            let s = &stats[index];
                            if matches!(role.name.as_str(), DIRECT | "lead" | "deputy-lead") {
                                s.total.model()
                            } else {
                                s.roles.get(role.name.as_str())?.model()
                            }
                        });
                        if let Some(id) = model {
                            if ui
                                .add_sized([120., 26.], egui::Button::new(id).truncate())
                                .on_hover_text(id)
                                .clicked()
                            {
                                role.model = id.into();
                                role.auto_model = false;
                            }
                        } else {
                            ui.small("—");
                        }
                        ui.end_row();
                    }
                });
        });
    }
}

impl Desktop {
    pub(super) fn setup_ui(&mut self, root: &mut egui::Ui) {
        let ctx = &root.ctx().clone();
        let Some(mut setup) = self.setup.take() else {
            return;
        };
        setup.poll(&self.engine.settings);
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F11)) {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!window::fullscreen(ctx)));
        }
        let mut close = false;
        let mut back = false;
        let mut apply = false;
        let review = !setup.rows.is_empty();
        egui::Panel::top("setup-title")
            .frame(
                Frame::NONE
                    .fill(PANEL)
                    .inner_margin(egui::Margin::symmetric(12, 10)),
            )
            .exact_size(window::HEIGHT)
            .show(root, |ui| {
                window::title_bar(ui);
                ui.horizontal_centered(|ui| {
                    window::controls(ui);
                    ui.strong("NyxOS");
                    ui.colored_label(MUTED, t!("Set up team", "Thiết lập đội"));
                    if !review {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if language(ui, &mut self.engine.settings) {
                                self.engine.save_config();
                            }
                        });
                    }
                });
            });
        if review || !setup.first {
            egui::Panel::bottom("setup-footer")
                .frame(Frame::NONE.fill(PANEL).inner_margin(14))
                .show(root, |ui| {
                    if review && !setup.error.is_empty() {
                        ui.colored_label(RED, &setup.error);
                    }
                    if review
                        && setup.rows.iter().any(|r| {
                            r.selected
                                && PROVIDERS
                                    .iter()
                                    .position(|&p| p == r.draft.engine)
                                    .is_some_and(|i| !setup.installed[i])
                        })
                    {
                        ui.colored_label(
                            GOLD,
                            t!("A CLI was not found. Install it and sign in before assigning work.", "Có CLI chưa tìm thấy. Cài và đăng nhập trước khi giao việc."),
                        );
                    }
                    ui.horizontal(|ui| {
                        if review {
                            back = ui.button(t!("Back", "Quay lại")).clicked();
                        }
                        if !setup.first {
                            close = ui.button(t!("Cancel", "Hủy")).clicked();
                        }
                        if review {
                            let n = setup.rows.iter().filter(|r| r.selected).count();
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                apply = ui
                                    .add_enabled(n > 0, primary(t!("Apply to new sessions", "Áp dụng cho phiên mới")))
                                    .clicked();
                                ui.colored_label(MUTED, tf!("{n} agents selected", "Đã chọn {n} agent"));
                            });
                        }
                    });
                });
        }
        let width = if review { 970. } else { 660. };
        egui::CentralPanel::default()
            .frame(
                Frame::NONE
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(18, 16)),
            )
            .show(root, |ui| {
                let mut area = ui.max_rect();
                if area.width() > width {
                    area = egui::Rect::from_center_size(
                        area.center(),
                        egui::vec2(width, area.height()),
                    );
                }
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(area)
                        .layout(Layout::top_down(Align::Min)),
                    |ui| {
                        if review {
                            setup.review(ui, &self.engine.settings);
                        } else {
                            ScrollArea::vertical().show(ui, |ui| {
                                apply |= setup.start(ui, &self.engine.settings);
                            });
                        }
                    },
                );
            });
        window::resize_handles(ctx);
        if back {
            setup.rows.clear();
            setup.draft_api = None;
            setup.stats = None;
            setup.error.clear();
        }
        if apply {
            if !review {
                setup.prepare(&self.engine.settings, None);
            }
            match setup.candidate(&self.engine.settings).and_then(|cfg| {
                self.engine.store.save_settings(&cfg)?;
                Ok(cfg)
            }) {
                Ok(cfg) => {
                    self.role = cfg.roles[0].clone();
                    self.engine.settings = cfg;
                    self.note(t!(
                        "Team saved for new sessions",
                        "Đã lưu đội cho các phiên mới"
                    ));
                    close = true;
                }
                Err(e) => setup.error = e.to_string(),
            }
        }
        if close || back || apply || (!review && !setup.rows.is_empty()) {
            ctx.request_repaint();
        }
        if !close {
            self.setup = Some(setup);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_only_first_launch_and_mixed_team() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = store::Store::open(dir.path().to_path_buf())?;
        let cfg = store.settings()?;
        let mut setup = Setup::new(true);
        setup.installed = [false, false];
        let id = ConnectorId::try_from("local-ai".to_owned()).unwrap();
        setup.draft_api = Some(ApiProvider {
            id,
            base_url: "http://127.0.0.1:11434/v1".into(),
            key_env: String::new(),
            models: vec!["org/model:latest".into(), "other:7b".into()],
            enabled: true,
        });
        setup.prepare(&cfg, None);
        assert!(cfg.apis.is_empty());
        let next = setup.candidate(&cfg)?;
        assert!(!dir.path().join("settings.json").exists());
        assert!(next.roles.iter().all(|r| {
            r.engine == Provider::Api(id)
                && r.read_only
                && r.effort.is_empty()
                && r.model == "org/model:latest"
                && !r.auto_model
                && r.valid()
        }));
        store.save_settings(&next)?;
        let saved = store.settings()?;
        assert_eq!(saved.apis, next.apis);
        assert_eq!(saved.roles, next.roles);
        assert!(!saved.setup_pending);

        let mut repeat = Setup::new(false);
        repeat.prepare(&saved, None);
        repeat.rows[1].selected = true;
        change_provider(&mut repeat.rows[1].draft, Provider::Claude, &saved, None);
        let mixed = repeat.candidate(&saved)?;
        assert_eq!(mixed.roles[0], next.roles[0]);
        assert_eq!(mixed.roles[1].engine, Provider::Claude);
        assert!(mixed.roles[1].model.is_empty());
        assert_eq!(mixed.apis.len(), 1);
        Ok(())
    }

    #[test]
    fn recommendations_are_a_draft_and_keep_review_flow_usable() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = store::Store::open(dir.path().to_path_buf())?;
        let cfg = store.settings()?;
        assert!(cfg.setup_pending);
        let mut setup = Setup::new(true);
        setup.installed = [true, true];
        let mut claude = Stats::default();
        claude.total.count = 2;
        claude.roles.entry("ui-designer").or_default().count = 2;
        setup.prepare(&cfg, Some([Stats::default(), claude]));
        assert!(!dir.path().join("settings.json").exists());
        assert_eq!(cfg.roles[0].engine, Provider::Codex);
        let next = setup.candidate(&cfg)?;
        assert_eq!(next.roles[0].name, DIRECT);
        assert_eq!(next.roles.len(), 6);
        assert!(
            next.roles
                .iter()
                .all(|r| r.engine == Provider::Claude && r.model.is_empty() && r.effort.is_empty())
        );
        assert!(next.roles.iter().any(|r| r.name == "ui-designer"));
        assert_eq!(next.disabled.len() + next.roles.len(), cfg.roles.len());
        crate::flows::Flow::default().validate(&next.roles)?;
        store.save_settings(&next)?;
        let saved = store.settings()?;
        assert!(!saved.setup_pending);
        assert_eq!(saved.roles, next.roles);
        Ok(())
    }

    #[test]
    fn manual_and_repeat_setup_preserve_unselected_roles_and_local_profiles() -> Result<()> {
        let mut cfg = Settings::default();
        cfg.roles[1].model = "old-model".into();
        let mut extra = cfg.roles[2].clone();
        extra.name = "custom-role".into();
        cfg.roles.push(extra.clone());
        extra.name = "private-fixture".into();
        extra.private = true;
        cfg.roles.push(extra);
        let mut setup = Setup::new(false);
        setup.prepare(&cfg, None);
        assert_eq!(setup.rows.len(), roster().len());
        assert_eq!(setup.candidate(&cfg)?.roles, cfg.roles);
        setup.rows[0].selected = true;
        setup.rows[0].draft.model = "--invalid".into();
        assert!(setup.candidate(&cfg).is_err());
        setup.rows[0].draft.model = "custom".into();
        let next = setup.candidate(&cfg)?;
        assert_eq!(next.roles[0].model, "custom");
        assert_eq!(&next.roles[1..], &cfg.roles[1..]);
        assert!(!serde_json::to_string(&next)?.contains("private-fixture"));
        let mut fresh = Setup::new(true);
        fresh.installed = [false, true];
        fresh.prepare(&Settings::default(), None);
        assert!(
            fresh
                .rows
                .iter()
                .all(|r| r.selected && r.draft.engine == Provider::Claude)
        );
        Ok(())
    }
}
