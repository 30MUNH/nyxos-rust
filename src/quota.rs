use crate::{engine::Engine, model::*};
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::sync::LazyLock;

pub fn structured(error: &Value) -> Option<Limit> {
    for key in [
        "codexErrorInfo",
        "code",
        "type",
        "status",
        "status_code",
        "error",
        "subtype",
    ] {
        let field = &error[key];
        if matches!(
            field.as_str(),
            Some(
                "usageLimitExceeded"
                    | "usage_limit_reached"
                    | "insufficient_quota"
                    | "quota_exceeded"
                    | "billing_error"
            )
        ) || field.get("usageLimitExceeded").is_some()
        {
            return Some(Limit::Usage);
        }
        if field == 429
            || matches!(
                field.as_str(),
                Some(
                    "429"
                        | "rate_limit_error"
                        | "rate_limit_exceeded"
                        | "rate_limit"
                        | "rateLimitExceeded"
                )
            )
        {
            return Some(Limit::Rate);
        }
    }
    None
}

pub fn refusal(turn: &Turn, status: &Status, error: &str) -> Option<Limit> {
    if status == &Status::Stopped {
        return None;
    }
    if let Some(limit) = &turn.limit {
        return Some(limit.clone());
    }
    let mut answer = turn.answer().trim();
    if status == &Status::Failed {
        let line = error
            .trim()
            .trim_start_matches("Codex: ")
            .trim_start_matches("Codex exec: ")
            .trim_start_matches("Claude: ");
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("you've hit your usage limit")
            || lower.starts_with("usage limit reached")
            || lower.starts_with("you've hit your limit")
        {
            return Some(Limit::Usage);
        }
        if lower.starts_with("rate limit exceeded") || lower.starts_with("429 too many requests") {
            return Some(Limit::Rate);
        }
        if line.starts_with("Key gói ") {
            answer = line
        }
    } else if turn.usage.is_some_and(|u| u.input != 0)
        || turn
            .entries
            .iter()
            .any(|e| !matches!(e.kind.as_str(), "assistant" | "info"))
        || turn
            .entries
            .iter()
            .filter(|e| e.kind == "assistant")
            .count()
            != 1
    {
        return None;
    }
    if !answer.starts_with("Key gói 1B ") || answer.len() > 1024 {
        return None;
    }
    static FULL: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
        r"^Key gói 1B đã mở đủ (\d+)/(\d+) phiên đang hoạt động(?: \(tự nhả sau \d+ phút không chat\))?\.\s*Phiên mới tạm chưa chạy được(?:[.!]?|\s*[—–-]\s*vui lòng dùng tiếp[^\n]*)$"
    ).unwrap()
    });
    let matched = FULL.captures(answer)?;
    let used = matched[1].parse().ok()?;
    let capacity = matched[2].parse().ok()?;
    (used == capacity && capacity > 0).then_some(Limit::Slots { used, capacity })
}

impl Engine {
    pub fn pause_queue(&mut self, id: u64, pause: bool) -> Result<()> {
        let i = self
            .index(id)
            .context(t!("The session is missing", "Thiếu phiên"))?;
        let session = &mut self.sessions[i];
        ensure!(
            pause || session.blocked().is_none(),
            t!(
                "Deal with the blocked turn first",
                "Xử lý lượt bị chặn trước"
            )
        );
        let old = session.paused;
        session.paused = pause;
        if let Err(e) = self.store.save(session) {
            session.paused = old;
            return Err(e);
        }
        if !pause {
            self.pump(i)
        }
        Ok(())
    }
    // The previous attempt remains in the transcript and usage totals.
    pub fn resolve_limit(&mut self, id: u64, retry: bool) -> Result<()> {
        let i = self
            .index(id)
            .context(t!("The session is missing", "Thiếu phiên"))?;
        if retry {
            self.validate_connection(&self.sessions[i].role)?;
        }
        let session = &mut self.sessions[i];
        let n = session.blocked().context(t!(
            "The session has already been handled",
            "Phiên đã được xử lý"
        ))?;
        ensure!(
            session.active().is_none(),
            t!("The session is busy", "Phiên đang bận")
        );
        self.store.cwd(&session.cwd)?;
        if retry {
            let prev = &session.turns[n];
            let mut new = Turn::new(prev.text.clone(), prev.files.clone(), &session.role);
            new.required_test = prev.required_test.clone();
            new.retry_of = Some(n);
            new.workflow = prev.workflow.clone();
            session.turns.insert(n + 1, new);
        }
        session.turns[n].acknowledged = true;
        let old = session.paused;
        session.paused = !retry && session.queued() > 0;
        if let Err(e) = self.store.save(session) {
            if retry {
                session.turns.remove(n + 1);
            }
            session.turns[n].acknowledged = false;
            session.paused = old;
            return Err(e);
        }
        self.pump(i);
        Ok(())
    }
}
