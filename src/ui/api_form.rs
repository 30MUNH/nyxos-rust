use super::*;
use std::sync::mpsc::TryRecvError;

fn presets() -> [(&'static str, &'static str, &'static str, &'static str); 5] {
    [
        ("Ollama", "ollama", "http://127.0.0.1:11434/v1", ""),
        ("LM Studio", "lm-studio", "http://127.0.0.1:1234/v1", ""),
        (
            "Gemini",
            "gemini",
            "https://generativelanguage.googleapis.com/v1beta/openai",
            "GEMINI_API_KEY",
        ),
        (
            "OpenRouter",
            "openrouter",
            "https://openrouter.ai/api/v1",
            "OPENROUTER_API_KEY",
        ),
        (t!("Custom", "Tùy chỉnh"), "", "", ""),
    ]
}

pub(super) struct Refresh {
    pub id: ConnectorId,
    receiver: Receiver<Result<Vec<String>>>,
}

impl Refresh {
    pub fn start(ctx: &egui::Context, api: ApiProvider) -> Self {
        Self {
            id: api.id,
            receiver: background(ctx, move || api.discover()),
        }
    }

    pub fn finish(&self, cfg: &mut Settings) -> Option<Result<usize>> {
        match self.receiver.try_recv() {
            Err(TryRecvError::Empty) => None,
            Err(_) => Some(Err(anyhow::anyhow!(t!(
                "Loading the models was interrupted",
                "Gián đoạn khi tải model"
            )))),
            Ok(result) => Some(result.and_then(|mut models| {
                let api = cfg
                    .apis
                    .iter_mut()
                    .find(|a| a.id == self.id && a.enabled)
                    .context(t!(
                        "The API connection is turned off",
                        "Kết nối API đang tắt"
                    ))?;
                let count = models.len();
                // Refreshing the catalog must preserve the user's default, including manual IDs.
                if let Some(default) = api.models.first() {
                    models.retain(|id| id != default);
                    models.insert(0, default.clone());
                    models.truncate(512);
                }
                api.models = models;
                Ok(count)
            })),
        }
    }
}

#[derive(Default)]
pub(super) struct ApiForm {
    name: String,
    url: String,
    key_env: String,
    model: String,
    models: Vec<String>,
    listing: Option<Receiver<Result<Vec<String>>>>,
    error: String,
}

impl ApiForm {
    fn provider(&self, cfg: &Settings, with_model: bool) -> Result<ApiProvider> {
        let id = ConnectorId::try_from(self.name.trim().to_owned()).map_err(anyhow::Error::msg)?;
        anyhow::ensure!(
            !cfg.apis.iter().any(|a| a.id == id) && !cfg.connectors.iter().any(|c| c.id == id),
            t!(
                "That connection ID is already in use. Choose another name.",
                "ID kết nối đã được dùng. Hãy chọn tên khác."
            )
        );
        let mut models = vec![];
        if with_model {
            let model = self.model.trim();
            anyhow::ensure!(
                api_model_id(model),
                t!(
                    "Choose or enter a valid chat model ID",
                    "Chọn hoặc nhập ID model chat hợp lệ"
                )
            );
            models.push(model.to_owned());
            models.extend(
                self.models
                    .iter()
                    .filter(|s| *s != model)
                    .take(511)
                    .cloned(),
            );
        }
        let api = ApiProvider {
            id,
            base_url: self.url.trim().trim_end_matches('/').to_owned(),
            key_env: self.key_env.trim().to_owned(),
            models,
            enabled: true,
        };
        api.validate()?;
        Ok(api)
    }

    fn poll(&mut self) {
        let Some(rx) = &self.listing else { return };
        match rx.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(_) => {
                self.error = t!(
                    "Loading the models was interrupted",
                    "Đã gián đoạn khi tải model"
                )
                .into()
            }
            Ok(Err(err)) => self.error = err.to_string(),
            Ok(Ok(models)) => {
                if models.len() == 1 && self.model.is_empty() {
                    self.model.clone_from(&models[0]);
                }
                self.models = models;
            }
        }
        self.listing = None;
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        cfg: &Settings,
        action: &str,
    ) -> Option<ApiProvider> {
        self.poll();
        ui.small(t!("OpenAI-compatible API · Text chat. The server receives the instructions, your message and up to 4 earlier turns from the session.", "API tương thích OpenAI · Chat văn bản. Máy chủ nhận chỉ dẫn, tin nhắn và tối đa 4 lượt trước của phiên."));
        ui.horizontal_wrapped(|ui| {
            for (label, name, url, key_env) in presets() {
                let selected = self.url == url
                    || (url.is_empty() && !presets().iter().any(|entry| self.url == entry.2));
                if ui.selectable_label(selected, label).clicked() && !selected {
                    *self = Self {
                        name: name.into(),
                        url: url.into(),
                        key_env: key_env.into(),
                        ..Self::default()
                    };
                }
            }
        });
        let mut changed = false;
        for (label, field, hint) in [
            (
                t!("Connection ID", "ID kết nối"),
                &mut self.name,
                t!("For example  my-ai", "Ví dụ  my-ai"),
            ),
            (
                t!("Base URL", "URL gốc"),
                &mut self.url,
                "https://example.com/v1",
            ),
            (
                t!(
                    "Environment variable holding the key",
                    "Tên biến môi trường chứa khóa"
                ),
                &mut self.key_env,
                t!(
                    "NYX_API_KEY, or empty if the server allows it",
                    "NYX_API_KEY hoặc để trống nếu máy chủ cho phép"
                ),
            ),
        ] {
            ui.label(label);
            changed |= ui
                .add(
                    egui::TextEdit::singleline(field)
                        .hint_text(hint)
                        .desired_width(480.),
                )
                .changed();
        }
        if changed {
            self.listing = None;
            self.models.clear();
            self.error.clear();
        }
        ui.small(t!("Keep the key outside NyxOS. When getting the list, the key is sent to the URL you entered.", "Đặt khóa bên ngoài NyxOS. Khi lấy danh sách, khóa sẽ được gửi đến URL đã chọn."));
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    self.listing.is_none(),
                    egui::Button::new(t!("Get model list", "Lấy danh sách model")),
                )
                .clicked()
            {
                self.error.clear();
                match self.provider(cfg, false) {
                    Ok(api) => self.listing = Some(background(ui.ctx(), move || api.discover())),
                    Err(e) => self.error = e.to_string(),
                }
            }
            if self.listing.is_some() {
                ui.spinner();
            } else if !self.models.is_empty() {
                egui::ComboBox::from_id_salt("api-models")
                    .width(194.)
                    .selected_text(tf!(
                        "Choose from {} models",
                        "Chọn từ {} model",
                        self.models.len()
                    ))
                    .show_ui(ui, |ui| {
                        for id in &self.models {
                            ui.selectable_value(&mut self.model, id.clone(), id);
                        }
                    });
            }
        });
        ui.label(t!("Chat model ID", "ID model chat"));
        ui.add(
            egui::TextEdit::singleline(&mut self.model)
                .hint_text(t!("You can also type an ID", "Có thể nhập ID trực tiếp"))
                .desired_width(480.),
        );
        if !self.error.is_empty() {
            ui.colored_label(GOLD, &self.error);
        }
        if ui.add(primary(action)).clicked() {
            match self.provider(cfg, true) {
                Ok(api) => return Some(api),
                Err(e) => self.error = e.to_string(),
            }
        }
        None
    }
}
