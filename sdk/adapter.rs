//! NYX JSONL v1. A provider reads one Turn and emits one event per line.
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, Write},
    path::PathBuf,
};

#[derive(Deserialize, Serialize)]
pub struct Turn {
    pub version: u32,
    #[serde(rename = "type")]
    pub kind: String,
    pub provider: String,
    pub thread: Option<String>,
    pub model: String,
    pub effort: String,
    pub permission: String,
    pub instructions: String,
    pub prompt: String,
    pub images: Vec<PathBuf>,
}

pub fn request() -> Result<Turn> {
    let turn: Turn = serde_json::from_reader(io::stdin().lock())?;
    ensure!(
        turn.version == 1 && turn.kind == "turn",
        "Unsupported request"
    );
    Ok(turn)
}

#[derive(Serialize, Deserialize)]
pub struct Tokens {
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub output_tokens: u64,
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Event<'a> {
    Ready {
        thread: &'a str,
        model: &'a str,
    },
    Delta {
        text: &'a str,
    },
    Log {
        id: &'a str,
        text: &'a str,
    },
    Check {
        command: &'a str,
        exit: i32,
    },
    Diff {
        text: &'a str,
    },
    Done {
        text: &'a str,
        usage: Option<Tokens>,
    },
    Error {
        code: &'a str,
        message: &'a str,
    },
}
impl Event<'_> {
    /// Attach the provider's USD charge for this turn to the terminal event.
    pub fn send_with_cost(&self, cost_usd: f64) -> Result<()> {
        ensure!(
            matches!(self, Self::Done { .. } | Self::Error { .. }),
            "Expected done or error"
        );
        ensure!(cost_usd.is_finite() && cost_usd >= 0., "Invalid cost");
        let mut row = serde_json::to_value(self)?;
        row["cost_usd"] = cost_usd.into();
        write_event(&row)
    }

    pub fn send(&self) -> Result<()> {
        write_event(self)
    }
}

fn write_event(event: &impl Serialize) -> Result<()> {
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, event)?;
    writeln!(out)?;
    out.flush()?;
    Ok(())
}
