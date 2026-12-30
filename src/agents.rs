//! Display-only log tails. Child output never becomes part of the parent's prompt.
use crate::{
    context::{redact, truncate},
    model::{Entry, Status},
};
use std::time::{Duration, Instant};

#[derive(Debug)]
pub enum Activity {
    Start {
        name: String,
        task: String,
    },
    Step {
        id: String,
        kind: String,
        text: String,
    },
    End(Status, String),
}

pub struct AgentLog {
    pub session: u64,
    pub turn: usize,
    // Empty for a delegated NyxOS session, otherwise the provider's child ID.
    pub remote: String,
    pub name: String,
    pub task: String,
    pub status: Status,
    pub started: Instant,
    pub ended: Option<Instant>,
    pub entries: Vec<Entry>,
    pub omitted: bool,
}

impl AgentLog {
    pub fn elapsed(&self) -> Duration {
        self.ended
            .unwrap_or_else(Instant::now)
            .saturating_duration_since(self.started)
    }

    pub(crate) fn step(&mut self, id: &str, kind: &str, text: &str, now: Instant) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        // Keep the command and its most recent output, including the exit code.
        let text = if text.len() > 8192 {
            let tail = text.ceil_char_boundary(text.len() - 6000);
            format!(
                "{}\n…\n{}",
                &text[..text.floor_char_boundary(2000)],
                &text[tail..]
            )
        } else {
            text.to_owned()
        };
        if !id.is_empty()
            && let Some(entry) = self.entries.iter_mut().rev().find(|e| e.id == id)
        {
            entry.kind = kind.to_owned();
            entry.text = text;
            return;
        }
        if self.entries.len() == 80 {
            self.entries.remove(0);
            self.omitted = true;
        }
        self.entries.push(Entry {
            id: id.into(),
            kind: kind.into(),
            text,
            ms: now.saturating_duration_since(self.started).as_millis() as u64,
        });
    }

    fn end(&mut self, status: Status, text: &str, now: Instant) {
        if !text.is_empty() && !self.entries.iter().any(|e| e.text == text.trim()) {
            let kind = if status == Status::Failed {
                "error"
            } else {
                "assistant"
            };
            self.step("", kind, text, now);
        }
        self.status = status;
        self.ended.get_or_insert(now);
    }
}

#[derive(Default)]
pub struct Agents {
    pub logs: Vec<AgentLog>,
}

impl Agents {
    fn find(&mut self, session: u64, turn: usize, remote: &str) -> Option<&mut AgentLog> {
        self.logs
            .iter_mut()
            .rev()
            .find(|log| log.session == session && log.turn == turn && log.remote == remote)
    }

    pub fn update(
        &mut self,
        session: u64,
        turn: usize,
        remote: &str,
        event: Activity,
        now: Instant,
    ) {
        let existing = self.find(session, turn, remote);
        match event {
            Activity::Start { name, task } => {
                if let Some(log) = existing {
                    if !name.is_empty() {
                        log.name = truncate(&redact(&name), 96);
                    }
                    if !task.is_empty() {
                        log.task = truncate(&redact(&task), 420);
                    }
                    log.status = Status::Running;
                    log.ended = None;
                    return;
                }
                let name = if name.is_empty() {
                    format!("Agent {}", truncate(remote, 8))
                } else {
                    truncate(&redact(&name), 96)
                };
                self.logs.push(AgentLog {
                    session,
                    turn,
                    remote: remote.into(),
                    name,
                    task: truncate(&redact(&task), 420),
                    status: Status::Running,
                    started: now,
                    ended: None,
                    entries: vec![],
                    omitted: false,
                });
            }
            Activity::Step { id, kind, text } => {
                if let Some(log) = existing {
                    log.step(&id, &kind, &text, now);
                }
            }
            Activity::End(status, text) => {
                if let Some(log) = existing {
                    log.end(status, &text, now);
                }
            }
        }
    }

    pub fn delegated(&mut self, session: u64, turn: usize) -> Option<&mut AgentLog> {
        self.find(session, turn, "")
    }

    pub fn finish(&mut self, session: u64, turn: usize, status: &Status, error: &str) {
        for log in &mut self.logs {
            if log.session != session || log.turn != turn || log.ended.is_some() {
                continue;
            }
            if log.remote.is_empty() {
                log.end(status.clone(), error, Instant::now());
            } else {
                log.step(
                    "",
                    "info",
                    t!(
                        "The parent session has ended. Stopped following.",
                        "Phiên cha đã kết thúc. Đã dừng theo dõi."
                    ),
                    Instant::now(),
                );
                log.end(Status::Stopped, "", Instant::now());
            }
        }
    }
}
