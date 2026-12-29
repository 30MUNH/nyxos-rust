use crate::model::Session;
use serde::{Deserialize, Serialize};
use serde_json::Value;
#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct Usage {
    pub input: u64,
    pub cached: u64,
    pub output: u64,
}
impl Usage {
    pub fn parse(v: &Value) -> Option<Self> {
        let read = |camel: &str, snake: &str| v.get(camel).or_else(|| v.get(snake));
        let u = Self {
            input: read("inputTokens", "input_tokens")?.as_u64()?,
            cached: read("cachedInputTokens", "cached_input_tokens")
                .map_or(Some(0), Value::as_u64)?,
            output: read("outputTokens", "output_tokens")?.as_u64()?,
        };
        (u.input >= u.cached && u.input.checked_add(u.output).is_some()).then_some(u)
    }
    pub fn net(self) -> u64 {
        self.input
            .saturating_sub(self.cached)
            .saturating_add(self.output)
    }
    pub fn diff(self, b: Self) -> Option<Self> {
        let d = Self {
            input: self.input.checked_sub(b.input)?,
            cached: self.cached.checked_sub(b.cached)?,
            output: self.output.checked_sub(b.output)?,
        };
        (d.input >= d.cached).then_some(d)
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Cost {
    pub usd: f64,
    pub estimated: bool,
}
impl Cost {
    pub fn parse(v: &Value, estimated: bool) -> Option<Self> {
        let usd = v.as_f64().or_else(|| v.as_str()?.parse().ok())?;
        (usd.is_finite() && usd >= 0.).then_some(Self { usd, estimated })
    }
}

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Spending {
    pub daily: f64,
    pub monthly: f64,
    pub prices: std::collections::BTreeMap<String, [f64; 3]>,
}
impl Spending {
    pub fn estimate(&self, provider: &str, t: &crate::model::Turn) -> Option<Cost> {
        let u = t.usage?;
        let [input, cache, output] = *self.prices.get(&format!("{provider}/{}", t.model))?;
        let usd = (u.input.checked_sub(u.cached)? as f64 * input
            + u.cached as f64 * cache
            + u.output as f64 * output)
            / 1e6;
        (usd.is_finite() && usd >= 0.).then_some(Cost {
            usd,
            estimated: true,
        })
    }
}

pub struct Counter {
    pub total: Option<Usage>,
    pub baseline: Option<Usage>,
    pub current: Option<Usage>,
}
impl Counter {
    pub fn new(previous: Option<Usage>, resuming: bool) -> Self {
        Self {
            baseline: if resuming {
                previous
            } else {
                Some(Usage::default())
            },
            total: None,
            current: None,
        }
    }
    pub fn update(&mut self, v: &Value) {
        let Some(total) = Usage::parse(v.get("total").unwrap_or(v)) else {
            return;
        };
        if self.total.is_some_and(|prev| total.diff(prev).is_none()) {
            return;
        }
        self.total = Some(total);
        if self.baseline.is_none() {
            self.baseline = Usage::parse(&v["last"]).and_then(|x| total.diff(x));
        }
        self.current = self.baseline.and_then(|b| total.diff(b));
    }
}

// Export durations and counters only. No project path, command, transcript or thread ID.
pub fn rows(sessions: &[Session]) -> Vec<Value> {
    let mut rows = Vec::new();
    for session in sessions.iter().filter(|s| !s.role.private) {
        for (i, t) in session.turns.iter().enumerate() {
            if t.status.live() || t.status == crate::model::Status::Queued {
                continue;
            }
            rows.push(serde_json::json!({
                "session":session.id, "turn":i+1, "role":session.role.name,
                "model":t.model, "effort":t.effort, "transport":t.transport,
                "status":t.status, "accepted":t.rating, "interrupted":t.interrupted,
                "queue_ms":t.queue_ms, "delivery_ms":t.delivery_ms, "ready_ms":t.ready,
                "first_text_ms":t.first, "elapsed_ms":t.elapsed, "end_to_end_ms":t.end_to_end_ms(),
                "usage":t.usage,"cost":t.cost,"workflow_run":t.workflow.as_ref().map(|w|w.0), "context_percent":t.context_percent,
                "net_tokens":t.usage.map(Usage::net)
            }));
        }
    }
    rows
}
