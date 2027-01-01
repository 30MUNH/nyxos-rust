use crate::{
    context::redact,
    model::{DIRECT, Provider, ROOMS, Role, Session, Settings, Snapshot},
    store::{Store, read},
};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::File,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Source {
    id: String,
    path: PathBuf,
    engine: Provider,
    digest: String,
    title: String,
    pinned: bool,
    cwd: PathBuf,
    original_cwd: PathBuf,
    updated_at: f64,
    missing: bool,
    scratch: bool,
    last_agent: Option<String>,
    model: Option<String>,
    effort: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Agent {
    name: String,
    engine: Provider,
    instructions: String,
    sandbox_effective: String,
    model_policy: String,
    model: Option<String>,
    effort: Option<String>,
}
#[derive(Deserialize)]
struct Roster {
    agents: Vec<Agent>,
}
#[derive(Deserialize)]
struct Room {
    id: String,
    name: String,
    tier: Option<String>,
}
#[derive(Deserialize)]
struct Seat {
    slot: usize,
}
#[derive(Deserialize)]
struct Member {
    name: String,
    room: String,
    seat: Option<Seat>,
}
#[derive(Deserialize)]
struct Office {
    rooms: Vec<Room>,
    team: Vec<Member>,
}

#[derive(Deserialize)]
struct Catalog {
    models: Vec<Model>,
}
#[derive(Deserialize)]
struct Model {
    id: String,
    #[serde(default)]
    aliases: Vec<String>,
}

fn models(dir: &Path, cfg: &mut Settings) -> Result<()> {
    for engine in [Provider::Codex, Provider::Claude] {
        let file = dir.join(format!(
            "settings/models-{}.json",
            engine.label().to_lowercase()
        ));
        if !file.exists() {
            continue;
        }
        let list = match engine {
            Provider::Plugin(_) | Provider::Api(_) => continue,
            Provider::Codex => &mut cfg.model_list,
            Provider::Claude => &mut cfg.claude_models,
        };
        if !list.is_empty() {
            continue;
        }
        let catalog: Catalog = read(&file)?;
        for model in catalog.models {
            if engine == Provider::Claude {
                for alias in model
                    .aliases
                    .into_iter()
                    .filter(|s| matches!(s.as_str(), "opus" | "haiku" | "sonnet" | "fable"))
                {
                    cfg.claude_aliases.insert(alias, model.id.clone());
                }
            }
            list.push(model.id);
        }
    }
    Ok(())
}
fn configure(dir: &Path, cfg: &mut Settings) -> Result<()> {
    let roster: Roster = read(&dir.join("roster.json"))?;
    let office: Office = read(&dir.join("office.json"))?;
    ensure!(
        office.rooms.len() == ROOMS.len(),
        t!(
            "The number of rooms does not match",
            "Số phòng không phù hợp"
        )
    );
    cfg.vip.clear();
    for (i, room) in office.rooms.iter().enumerate() {
        cfg.rooms[i] = room.name.trim_start_matches("PHÒNG ").to_string();
        if room.tier.as_deref() == Some("vip") {
            cfg.vip.push(i)
        }
    }
    for a in roster.agents {
        let member = office
            .team
            .iter()
            .find(|m| m.name == a.name)
            .context(t!("The seat is missing", "Thiếu chỗ ngồi"))?;
        let room = office
            .rooms
            .iter()
            .position(|r| r.id == member.room)
            .context(t!("The room is missing", "Thiếu phòng"))?;
        ensure!(
            matches!(
                a.sandbox_effective.as_str(),
                "read-only" | "workspace-write"
            ),
            t!("The permission is not valid", "Quyền không hợp lệ")
        );
        let role = Role {
            private: false,
            name: a.name,
            engine: a.engine,
            room,
            seat: member.seat.as_ref().map_or(0, |s| s.slot),
            instructions: a.instructions,
            read_only: a.sandbox_effective == "read-only",
            auto_model: a.model_policy == "auto",
            model: a.model.unwrap_or_default(),
            effort: a.effort.unwrap_or_default(),
        };
        ensure!(
            role.name != DIRECT && role.valid(),
            tf!(
                "The role is not valid: {}",
                "Vai trò không hợp lệ: {}",
                role.name
            )
        );
        if let Some(old) = cfg.roles.iter_mut().find(|r| r.name == role.name) {
            *old = role
        } else {
            cfg.roles.push(role)
        }
    }
    cfg.imported_roster = true;
    cfg.setup_pending = false;
    Ok(())
}

pub(crate) fn import(store: &Store, cfg: &mut Settings, sessions: &mut Vec<Session>) -> Result<()> {
    let dir = store.dir.join("imported");
    if !dir.join("index.json").exists() {
        return Ok(());
    }
    models(&dir, cfg)?;
    if !cfg.imported_roster {
        configure(&dir, cfg)?;
        store.save_settings(cfg)?;
    }
    let index: Vec<Source> = read(&dir.join("index.json"))?;
    let home = std::env::home_dir()
        .context(t!("The home folder is missing", "Thiếu thư mục người dùng"))?;
    let mut known: HashSet<_> = sessions
        .iter()
        .filter_map(|s| s.snapshot.as_ref().map(|b| b.id.clone()))
        .collect();
    let mut id = sessions.iter().map(|s| s.id).max().unwrap_or(0);
    for row in index {
        if row.missing || !known.insert(row.id.clone()) || !row.cwd.is_dir() {
            continue;
        }
        id += 1;
        let cwd = if row.original_cwd == home.join("van-phong-AI") {
            store.cwd(&store.dir.join("scratch/van-phong-AI"))?
        } else if row.original_cwd == home {
            store.scratch(id)?
        } else {
            store.cwd(&row.cwd)?
        };
        let mut role = cfg
            .roles
            .iter()
            .find(|r| Some(&r.name) == row.last_agent.as_ref() && r.engine == row.engine)
            .unwrap_or(&cfg.roles[0])
            .clone();
        if role.engine != row.engine {
            role.model.clear();
            role.effort.clear();
            role.engine = row.engine;
        }
        if role.name == DIRECT && row.engine == Provider::Claude {
            role.name = "claude".into();
            role.effort.clear();
        }
        if let Some(model) = row.model {
            role.model = model
        }
        if let Some(effort) = row.effort {
            role.effort = effort
        }
        role.auto_model = role.model.is_empty();
        ensure!(
            role.valid(),
            t!(
                "The session configuration is not valid",
                "Cấu hình phiên không hợp lệ"
            )
        );
        let mut s = Session::new(id, cwd, role);
        s.title = redact(&row.title);
        s.pinned = row.pinned;
        s.updated = row.updated_at as i64;
        s.snapshot = Some(Snapshot {
            id: row.id,
            engine: row.engine,
            path: row.path,
            digest: row.digest,
            original_cwd: row.original_cwd,
            scratch: row.scratch,
        });
        store.save(&s)?;
        sessions.push(s);
    }
    sessions.sort_by_key(|s| std::cmp::Reverse(s.updated));
    Ok(())
}

impl Snapshot {
    pub fn file(&self, data: &Path) -> Result<PathBuf> {
        // Windows may pass a short name such as RUNNER~1. Compare full names.
        let data = crate::platform::canonicalize(data)?;
        let dir = data
            .join("imported")
            .join(self.engine.label().to_lowercase());
        let file = crate::platform::canonicalize(data.join("imported").join(&self.path))?;
        ensure!(
            file.starts_with(dir)
                && file.is_file()
                && file.extension().is_some_and(|s| s == "jsonl"),
            t!(
                "The conversation path is not valid",
                "Đường dẫn hội thoại không hợp lệ"
            )
        );
        Ok(file)
    }
    pub fn verify(&self, data: &Path) -> Result<PathBuf> {
        let file = self.file(data)?;
        let mut sha = Sha256::new();
        std::io::copy(&mut File::open(&file)?, &mut sha)?;
        ensure!(
            format!("{:x}", sha.finalize()) == self.digest,
            t!(
                "The conversation copy has changed",
                "Bản sao hội thoại đã thay đổi"
            )
        );
        Ok(file)
    }
}

#[derive(Debug)]
pub struct Message {
    pub kind: &'static str,
    pub text: String,
}
pub(crate) fn user_noise(text: &str) -> bool {
    let lower = text
        .trim_start()
        .chars()
        .take(50)
        .collect::<String>()
        .to_lowercase();
    [
        "# agents.md instructions",
        "<environment_context",
        "<user_instructions",
        "<permissions",
        "<user_shell_command",
        "<turn_aborted",
        "<subagent_notification",
        "<collaboration_mode",
        "<apps_instructions",
        "<skills_instructions",
        "<plugins_instructions",
        "<personality_spec",
        "<instructions",
        "<system-reminder",
        "<task-notification",
        "<local-command-caveat",
    ]
    .iter()
    .any(|p| lower.starts_with(p))
}
fn push(messages: &mut Vec<Message>, kind: &'static str, text: &str) {
    if !text.trim().is_empty() && (kind != "user" || !user_noise(text)) {
        messages.push(Message {
            kind,
            text: redact(text),
        })
    }
}
fn content(messages: &mut Vec<Message>, role: &str, body: &Value) {
    let kind = match role {
        "user" => "user",
        "assistant" => "assistant",
        _ => return,
    };
    if let Some(text) = body.as_str() {
        push(messages, kind, text)
    }
    if let Some(items) = body.as_array() {
        for item in items {
            let get = |k: &str| item[k].as_str().unwrap_or("");
            match get("type") {
                "text" | "input_text" | "output_text" => push(messages, kind, get("text")),
                "image" | "input_image" => push(
                    messages,
                    kind,
                    t!("[Attached image]", "[Hình ảnh đính kèm]"),
                ),
                "tool_use" => push(messages, "tool", get("name")),
                _ => {}
            }
        }
    }
}

// Stream large rollouts on a background thread. Only visible chat and tool names enter the UI.
pub fn load(path: &Path, engine: Provider) -> Result<Vec<Message>> {
    load_cancellable(path, engine, &AtomicBool::new(false))
}

pub(crate) fn load_cancellable(
    path: &Path,
    engine: Provider,
    cancel: &AtomicBool,
) -> Result<Vec<Message>> {
    let mut messages = vec![];
    let mut has_chat = false;
    let mut fallback = vec![];
    let mut line = String::new();
    let mut reader = BufReader::new(File::open(path)?);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(Vec::new());
        }
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        let Ok(row) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if row["isMeta"] == true || row["isSidechain"] == true {
            continue;
        }
        let ty = row["type"].as_str().unwrap_or("");
        let p = &row["payload"];
        match engine {
            Provider::Claude => content(&mut messages, ty, &row["message"]["content"]),
            Provider::Codex if ty == "response_item" => match p["type"].as_str() {
                Some("message") => {
                    let before = messages.len();
                    content(
                        &mut messages,
                        p["role"].as_str().unwrap_or(""),
                        &p["content"],
                    );
                    // Codex often records each message twice. Only keep event_msg
                    // as a fallback for rollouts without visible response items.
                    if !has_chat && messages[before..].iter().any(|m| m.kind != "tool") {
                        has_chat = true;
                        fallback = Vec::new();
                    }
                }
                Some("function_call" | "custom_tool_call") => {
                    push(&mut messages, "tool", p["name"].as_str().unwrap_or(""))
                }
                _ => {}
            },
            Provider::Codex if !has_chat && ty == "event_msg" => match p["type"].as_str() {
                Some("user_message") => content(&mut fallback, "user", &p["message"]),
                Some("agent_message") => content(&mut fallback, "assistant", &p["message"]),
                _ => {}
            },
            _ => {}
        }
    }
    if !messages.iter().any(|m| m.kind != "tool") {
        return Ok(fallback);
    }
    Ok(messages)
}
