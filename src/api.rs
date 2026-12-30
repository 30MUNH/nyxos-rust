//! OpenAI-compatible text endpoints. Credentials are resolved only on request.
use crate::{
    model::{AccessIssue, ApiProvider, Provider, Status, Turn, api_model_id},
    platform,
    process::Process,
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use url::{Host, Url};

impl ApiProvider {
    pub fn validate(&self) -> Result<()> {
        self.endpoint().map(|_| ())
    }

    fn endpoint(&self) -> Result<(Url, bool)> {
        ensure!(
            self.base_url.starts_with("https://") || self.base_url.starts_with("http://"),
            t!(
                "Enter a URL starting with https:// or http://",
                "Nhập URL bắt đầu bằng https:// hoặc http://"
            )
        );
        let url = Url::parse(&self.base_url)
            .context(t!("The API URL is not valid", "URL API chưa hợp lệ"))?;
        let local = match url.host() {
            Some(Host::Domain("localhost")) => true,
            Some(Host::Ipv4(ip)) => ip.is_loopback(),
            Some(Host::Ipv6(ip)) => ip.is_loopback(),
            _ => false,
        };
        ensure!(
            url.scheme() == "https" || (url.scheme() == "http" && local),
            t!(
                "Remote servers need HTTPS. HTTP only works for localhost.",
                "Máy chủ từ xa cần HTTPS. HTTP chỉ dùng cho localhost."
            )
        );
        ensure!(
            url.host().is_some()
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none()
                && !self.base_url.contains(['\\', '@'])
                && !self.base_url.chars().any(char::is_whitespace)
                && self.base_url.len() <= 1024,
            t!(
                "Enter only the API's base URL, for example http://127.0.0.1:11434/v1",
                "Chỉ nhập URL gốc của API, ví dụ http://127.0.0.1:11434/v1"
            )
        );
        let name = self.key_env.as_str();
        ensure!(
            name.is_empty()
                || (name.len() <= 96
                    && name.ends_with("_API_KEY")
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')),
            t!(
                "Enter an environment variable name ending in _API_KEY. Keep the key itself outside NyxOS.",
                "Nhập tên biến môi trường kết thúc bằng _API_KEY. Khóa thật được đặt bên ngoài NyxOS."
            )
        );
        ensure!(
            self.models.len() <= 512 && self.models.iter().all(|s| api_model_id(s)),
            t!(
                "Check the model IDs (512 models at most)",
                "Kiểm tra ID model (tối đa 512 model)"
            )
        );
        Ok((url, local))
    }

    fn request(&self, suffix: &str, body: Option<Value>) -> Result<Process> {
        let (mut url, local) = self.endpoint()?;
        url.set_path(&format!("{}/{suffix}", url.path().trim_end_matches('/')));
        let mut cmd = platform::command("curl");
        cmd.args([
            "-q",
            "--silent",
            "--globoff",
            "--proto",
            "=http,https",
            "--connect-timeout",
            "5",
            "--max-time",
            if body.is_some() { "300" } else { "12" },
            "--max-filesize",
            "4194304",
            "--write-out",
            "\n%{http_code}",
            "--url",
            url.as_str(),
            "--config",
            "-",
        ]);
        if local {
            cmd.args(["--noproxy", "*"]);
        }
        // Keep both the bearer token and the prompt out of process arguments.
        let mut config = String::from("header = \"Accept: application/json\"\n");
        if !self.key_env.is_empty() {
            let key = std::env::var(&self.key_env)
                .ok()
                .filter(|s| !s.is_empty())
                .ok_or(AccessIssue::MissingKey)?;
            ensure!(
                key.len() <= 8192 && key.bytes().all(|b| b.is_ascii_graphic()),
                AccessIssue::InvalidKey
            );
            cmd.env_remove(&self.key_env);
            config.push_str(&format!(
                "header = {}\n",
                serde_json::to_string(&format!("Authorization: Bearer {key}"))?
            ));
        }
        if let Some(data) = body {
            config.push_str("header = \"Content-Type: application/json\"\n");
            config.push_str(&format!(
                "data-binary = {}\n",
                serde_json::to_string(&data.to_string())?
            ));
        }
        Process::http(&mut cmd, config)
    }

    pub fn is_openrouter(&self) -> bool {
        self.base_url.trim_end_matches('/') == "https://openrouter.ai/api/v1"
    }
    pub fn key_usage(&self) -> Result<crate::meter::Snapshot> {
        ensure!(
            self.is_openrouter() && !self.key_env.is_empty(),
            t!("An OpenRouter key is needed", "Cần key OpenRouter")
        );
        let body = self.get("key")?;
        crate::meter::Snapshot::openrouter(&body)
            .context(t!("No key data yet", "Chưa có số liệu key"))
    }
    fn get(&self, suffix: &str) -> Result<Value> {
        self.fetch(suffix)
            .map_err(|error| crate::access::explain(error, Provider::Api(self.id), &self.key_env))
    }
    fn fetch(&self, suffix: &str) -> Result<Value> {
        ensure!(
            self.enabled,
            t!("The API connection is turned off", "Kết nối API đang tắt")
        );
        let mut process = self.request(suffix, None)?;
        let started = Instant::now();
        let response = loop {
            ensure!(
                started.elapsed() < Duration::from_secs(15),
                t!("The API request timed out", "Hết thời gian truy vấn API")
            );
            if let Some(response) = process.read(100)? {
                break response;
            }
        };
        process.check_exit()?;
        Ok(response_body(&response)?.clone())
    }
    pub fn discover(&self) -> Result<Vec<String>> {
        let body = self.get("models")?;
        let mut models: Vec<_> = body["data"]
            .as_array()
            .context(t!(
                "The server did not return a model list. Enter an ID yourself.",
                "Máy chủ thiếu danh sách model. Hãy nhập ID thủ công."
            ))?
            .iter()
            .filter_map(|v| v["id"].as_str())
            .filter(|id| api_model_id(id))
            .map(str::to_owned)
            .collect();
        models.sort();
        models.dedup();
        models.truncate(512);
        ensure!(
            !models.is_empty(),
            t!(
                "No models found. Enter an ID yourself.",
                "Chưa có model. Hãy nhập ID thủ công."
            )
        );
        Ok(models)
    }
}

pub fn response_body(response: &Value) -> Result<&Value> {
    let status = response["status"]
        .as_u64()
        .context(t!("HTTP status is missing", "Thiếu HTTP status"))?;
    match status {
        200..=299 => {
            let body = &response["body"];
            crate::access::check(&body["error"])?;
            ensure!(
                body.is_object() && body["error"].is_null(),
                t!(
                    "The API returned an error or invalid data",
                    "API trả về lỗi hoặc dữ liệu không hợp lệ"
                )
            );
            Ok(body)
        }
        401 | 403 => {
            if let Some(issue) = crate::access::issue(&response["body"]["error"])
                && issue.key_problem()
            {
                bail!(issue);
            }
            if status == 401 {
                bail!(AccessIssue::Unauthorized);
            }
            bail!(AccessIssue::Forbidden);
        }
        429 => bail!(t!(
            "HTTP 429 · The server is limiting requests",
            "HTTP 429 · Máy chủ giới hạn yêu cầu"
        )),
        400..=499 => {
            crate::access::check(&response["body"]["error"])?;
            bail!(tf!(
                "HTTP {status} · Check the base URL and model",
                "HTTP {status} · Kiểm tra URL gốc và model"
            ))
        }
        500..=599 => bail!(tf!(
            "HTTP {status} · The AI server has a problem, try again later",
            "HTTP {status} · Máy chủ AI đang gặp lỗi, hãy thử lại sau"
        )),
        _ => bail!(tf!(
            "HTTP {status} · Check the base URL and model",
            "HTTP {status} · Kiểm tra URL gốc và model"
        )),
    }
}

pub(crate) struct Chat {
    pub provider: ApiProvider,
    history: Vec<Value>,
}

impl Chat {
    pub fn new(provider: ApiProvider, turns: &[Turn]) -> Self {
        let mut history = Vec::new();
        let mut remaining = 32000;
        for turn in turns
            .iter()
            .rev()
            .filter(|t| t.status == Status::Done)
            .take(4)
        {
            let answer = turn.answer();
            let bytes = turn.text.len() + answer.len();
            if bytes > remaining {
                break;
            }
            if !answer.is_empty() {
                remaining -= bytes;
                history.push(json!({"role":"assistant","content":answer}));
                history.push(json!({"role":"user","content":turn.text}));
            }
        }
        history.reverse();
        Self { provider, history }
    }

    pub fn send(&self, model: &str, instructions: &str, prompt: &str) -> Result<Process> {
        ensure!(
            api_model_id(model),
            t!("Choose an API model", "Chọn model API")
        );
        let mut messages = Vec::new();
        if !instructions.is_empty() {
            messages.push(json!({"role":"system","content":instructions}));
        }
        messages.extend_from_slice(&self.history);
        messages.push(json!({"role":"user","content":prompt}));
        self.provider.request(
            "chat/completions",
            Some(json!({"model":model,"stream":false,"messages":messages})),
        )
    }
}
