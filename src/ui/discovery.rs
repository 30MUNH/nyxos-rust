//! One-shot, local recommendations. Only aggregate counts and model IDs leave the worker.
use super::sessions::folded;
use crate::{history::user_noise, model::Provider, process};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    io::Read,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

pub(super) const PROVIDERS: [Provider; 2] = Provider::BUILTINS;
const FILE_LIMIT: usize = 1024 * 1024;
const SOURCE_LIMIT: usize = 16 * FILE_LIMIT;
const TOPICS: &[(&str, &[&str])] = &[
    (
        "backend-dev",
        &[
            "api",
            "backend",
            "database",
            "sql",
            "postgres",
            "mongodb",
            "co so du lieu",
        ],
    ),
    (
        "ui-designer",
        &[
            "ui",
            "ux",
            "frontend",
            "css",
            "figma",
            "giao dien",
            "responsive",
        ],
    ),
    (
        "gitops-engineer",
        &["gitops", "kubernetes", "helm", "argocd", "k8s", "manifest"],
    ),
    (
        "pipeline-doctor",
        &[
            "pipeline",
            "ci cd",
            "gitlab ci",
            "github actions",
            "build error",
            "loi build",
        ],
    ),
    (
        "secops-guard",
        &["bao mat", "security", "phan quyen", "appsec", "gitleaks"],
    ),
    (
        "release-scribe",
        &["release", "changelog", "phat hanh", "bao cao", "report"],
    ),
    (
        "world-builder",
        &["3d", "three js", "webgl", "shader", "mesh"],
    ),
    (
        "game-mechanic",
        &["gameplay", "game", "tro choi", "vat ly", "physics"],
    ),
    (
        "pixel-artist",
        &["sprite", "pixel art", "animation", "hoat anh", "texture"],
    ),
    (
        "playtest-qa",
        &[
            "test",
            "tests",
            "testing",
            "kiem thu",
            "benchmark",
            "playwright",
            "qa",
        ],
    ),
    (
        "cross-reviewer",
        &["review", "ra soat", "pull request", "merge request"],
    ),
    (
        "web-researcher",
        &[
            "research",
            "nghien cuu",
            "tim hieu",
            "tra cuu",
            "so sanh",
            "compare",
        ],
    ),
];

pub(super) fn installed() -> [bool; 2] {
    use crate::platform::executable;
    [process::codex(), process::claude()].map(|bin| {
        if bin.components().count() > 1 {
            return executable(&bin);
        }
        env::split_paths(&env::var_os("PATH").unwrap_or_default())
            .any(|dir| dir.is_absolute() && executable(&dir.join(&bin)))
    })
}

#[derive(Default)]
pub(super) struct Tally {
    pub count: usize,
    models: BTreeMap<String, usize>,
}
impl Tally {
    fn add(&mut self, model: Option<&str>) {
        self.count += 1;
        if let Some(id) = model {
            *self.models.entry(id.to_owned()).or_default() += 1;
        }
    }
    pub fn model(&self) -> Option<&str> {
        self.models
            .iter()
            .max_by_key(|(_, n)| *n)
            .map(|(id, _)| id.as_str())
    }
}

#[derive(Default)]
pub(super) struct Stats {
    pub total: Tally,
    pub roles: BTreeMap<&'static str, Tally>,
    pub skipped: usize,
    pub limited: bool,
}

#[derive(Default)]
struct Signals {
    cwd: Option<PathBuf>,
    model: Option<String>,
    user: bool,
    topics: BTreeSet<&'static str>,
}

impl Signals {
    fn text(&mut self, text: &str) {
        if text.trim().is_empty() || user_noise(text) || text.trim_start().starts_with('<') {
            return;
        }
        self.user = true;
        let mut words = String::from(" ");
        for word in folded(&text.chars().take(4096).collect::<String>())
            .split(|c: char| !c.is_alphanumeric())
            .filter(|s| !s.is_empty())
        {
            words.push_str(word);
            words.push(' ');
        }
        for &(name, keywords) in TOPICS {
            if !self.topics.contains(name)
                && keywords.iter().any(|k| words.contains(&format!(" {k} ")))
            {
                self.topics.insert(name);
            }
        }
    }
    fn content(&mut self, body: &Value) {
        if let Some(text) = body.as_str() {
            self.text(text);
        } else if let Some(blocks) = body.as_array() {
            for block in blocks {
                if matches!(block["type"].as_str(), Some("input_text" | "text"))
                    && let Some(text) = block["text"].as_str()
                {
                    self.text(text);
                }
            }
        }
    }
    fn remember_model(&mut self, value: &Value, prefix: &str) {
        if let Some(id) = value.as_str()
            && id.starts_with(prefix)
            && id.len() <= 80
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        {
            self.model = Some(id.to_owned());
        }
    }
    fn observe(&mut self, provider: Provider, row: &Value) -> bool {
        if row["isMeta"] == true || row["isSidechain"] == true {
            return true;
        }
        let payload = &row["payload"];
        let message = &row["message"];
        match (provider, row["type"].as_str()) {
            (Provider::Codex, Some("session_meta" | "turn_context")) => {
                if payload["source"].get("subagent").is_some() || payload["source"] == "subagent" {
                    return false;
                }
                if let Some(cwd) = payload["cwd"].as_str() {
                    self.cwd = Some(cwd.into());
                }
                self.remember_model(&payload["model"], "gpt-");
            }
            (Provider::Codex, Some("response_item"))
                if payload["type"] == "message" && payload["role"] == "user" =>
            {
                self.content(&payload["content"])
            }
            (Provider::Codex, Some("event_msg")) if payload["type"] == "user_message" => {
                self.content(&payload["message"])
            }
            (Provider::Claude, Some("user")) if message["role"] != "assistant" => {
                if let Some(cwd) = row["cwd"].as_str() {
                    self.cwd = Some(cwd.into());
                }
                self.content(&message["content"]);
            }
            (Provider::Claude, Some("assistant")) => {
                self.remember_model(&message["model"], "claude-")
            }
            _ => {}
        }
        true
    }
}

fn record(data: &[u8], provider: Provider, stats: &mut Stats, cancel: &AtomicBool) -> bool {
    let mut signals = Signals::default();
    for line in data.split(|b| *b == b'\n') {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        if let Ok(row) = serde_json::from_slice(line)
            && !signals.observe(provider, &row)
        {
            return false;
        }
    }
    if !signals.user
        || !signals
            .cwd
            .is_some_and(|dir| dir.is_absolute() && dir.is_dir())
    {
        return false;
    }
    stats.total.add(signals.model.as_deref());
    for role in signals.topics {
        stats
            .roles
            .entry(role)
            .or_default()
            .add(signals.model.as_deref());
    }
    true
}

fn scan_dir(root: &Path, provider: Provider, cancel: &AtomicBool) -> Stats {
    let mut stats = Stats::default();
    if !root.is_absolute() || root.ancestors().any(crate::platform::is_link) {
        stats.skipped = 1;
        return stats;
    }
    let depth = if provider == Provider::Claude { 1 } else { 3 };
    let mut folders = vec![(root.to_owned(), depth)];
    let mut files = Vec::new();
    let mut remaining = 4096;
    'walk: while let Some((folder, depth)) = folders.pop() {
        let Ok(entries) = fs::read_dir(folder) else {
            stats.skipped += 1;
            continue;
        };
        for entry in entries {
            if cancel.load(Ordering::Relaxed) || remaining == 0 {
                stats.limited = true;
                break 'walk;
            }
            remaining -= 1;
            let Ok(entry) = entry else { continue };
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            #[cfg(windows)]
            if kind.is_dir() && crate::platform::is_link(&path) {
                continue;
            }
            if kind.is_dir() && depth > 0 && entry.file_name() != "subagents" {
                folders.push((path, depth - 1));
            } else if kind.is_file()
                && path.extension().is_some_and(|ext| ext == "jsonl")
                && !entry.file_name().to_string_lossy().starts_with("agent-")
                && let Ok(modified) = entry.metadata().and_then(|m| m.modified())
            {
                files.push((modified, path));
            }
        }
    }
    files.sort_unstable();
    stats.limited |= files.len() > 48;
    let mut budget = SOURCE_LIMIT;
    let mut data = Vec::new();
    for (_, path) in files.into_iter().rev().take(48) {
        if budget == 0 || cancel.load(Ordering::Relaxed) {
            stats.limited = true;
            break;
        }
        let limit = FILE_LIMIT.min(budget);
        data.clear();
        let read = crate::platform::open_file(&path, false).and_then(|file| {
            let meta = file.metadata()?;
            stats.limited |= meta.len() > limit as u64;
            file.take(limit as u64).read_to_end(&mut data)
        });
        budget -= data.len();
        if read.is_err() || !record(&data, provider, &mut stats, cancel) {
            stats.skipped += 1;
        }
    }
    stats
}

pub(super) fn scan(sources: [bool; 2], cancel: &AtomicBool) -> [Stats; 2] {
    let roots = [
        ("CODEX_HOME", ".codex", "sessions"),
        ("CLAUDE_CONFIG_DIR", ".claude", "projects"),
    ];
    std::array::from_fn(|i| {
        if !sources[i] || cancel.load(Ordering::Relaxed) {
            return Stats::default();
        }
        let (key, fallback, sub) = roots[i];
        let base = env::var_os(key)
            .map(PathBuf::from)
            .unwrap_or_else(|| env::home_dir().unwrap_or_default().join(fallback));
        scan_dir(&base.join(sub), PROVIDERS[i], cancel)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn codex_counts_each_session_once_skips_subagents_and_unavailable_projects()
    -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = &crate::platform::canonicalize(dir.path())?;
        let meta = json!({"type":"session_meta","payload":{"cwd":root}});
        let user = json!({"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Sửa GIAO DIỆN và API"}]}});
        let context = json!({"type":"turn_context","payload":{"model":"gpt-demo"}});
        let fallback =
            json!({"type":"event_msg","payload":{"type":"user_message","message":"API"}});
        fs::write(
            root.join("main.jsonl"),
            format!("{meta}\nbad\n{user}\n{context}\n{fallback}"),
        )?;
        let child = json!({"type":"session_meta","payload":{"cwd":root,"source":{"subagent":{}}}});
        fs::write(root.join("child.jsonl"), format!("{child}\n{user}"))?;
        let gone = json!({"type":"session_meta","payload":{"cwd":root.join("gone")}});
        fs::write(root.join("missing.jsonl"), format!("{gone}\n{fallback}"))?;
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("main.jsonl"), root.join("alias.jsonl"))?;
        let stats = scan_dir(root, Provider::Codex, &AtomicBool::new(false));
        assert_eq!(stats.total.count, 1);
        assert_eq!(stats.roles["backend-dev"].count, 1);
        assert_eq!(stats.roles["ui-designer"].model(), Some("gpt-demo"));
        assert_eq!(stats.skipped, 2);
        assert_eq!(
            scan_dir(root, Provider::Codex, &AtomicBool::new(true))
                .total
                .count,
            0
        );
        Ok(())
    }

    #[test]
    fn claude_ignores_tools_instructions_and_assistant_text() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let line = |body: Value| json!({"type":"user","cwd":dir.path(),"message":{"role":"user","content":body}});
        let prompt = line(json!("# AGENTS.md instructions\nsecurity"));
        let text =
            line(json!([{"type":"text","text":"kiểm thử"},{"type":"tool_result","content":"api"}]));
        let answer = json!({"type":"assistant","message":{"content":"UI","model":"--bad"}});
        let side = json!({"isSidechain":true,"type":"user","message":{"content":"Game"}});
        fs::write(
            dir.path().join("one.jsonl"),
            format!("{prompt}\n{text}\n{answer}\n{side}"),
        )?;
        let s = scan_dir(
            &crate::platform::canonicalize(dir.path())?,
            Provider::Claude,
            &AtomicBool::new(false),
        );
        assert_eq!(s.total.count, 1);
        assert_eq!(s.roles.len(), 1);
        assert_eq!(s.roles["playtest-qa"].model(), None);
        Ok(())
    }
}
