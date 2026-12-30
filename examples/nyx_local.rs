//! Optional read-only text adapter for a local chat-completions endpoint.
use anyhow::{Context, Result, ensure};
use nyxos_rust::{
    adapter::{self, Event, Tokens},
    store,
};
use serde_json::{Value, json};
use std::{
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

fn run() -> Result<()> {
    let input = adapter::request()?;
    ensure!(
        input.permission == "read-only" && input.images.is_empty(),
        "This adapter only supports read-only text chat"
    );
    ensure!(
        !input.model.is_empty(),
        "Choose a model for the local server"
    );
    let port = std::env::var("NYX_LOCAL_PORT")
        .unwrap_or_else(|_| "11434".into())
        .parse::<u16>()?;
    let home = std::env::home_dir().context("The home folder is missing")?;
    ensure!(home.is_absolute(), "HOME must be an absolute path");
    ensure!(
        input
            .provider
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
            && !input.provider.is_empty(),
        "The provider ID is wrong"
    );
    let state = std::env::var_os("NYX_LOCAL_STATE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            #[cfg(any(windows, target_os = "macos"))]
            return store::default_dir().join("adapter");
            #[cfg(not(any(windows, target_os = "macos")))]
            home.join(".local/share/nyxos/adapter")
        });
    ensure!(
        state.is_absolute(),
        "NYX_LOCAL_STATE must be an absolute path"
    );
    let folder = state.join(input.provider);
    store::private_dir(&folder)?;
    let id = input.thread.unwrap_or_else(|| {
        format!(
            "{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_micros()
        )
    });
    ensure!(
        id.bytes().all(|c| c.is_ascii_digit() || c == b'-') && !id.is_empty(),
        "Sai ID"
    );
    let path = folder.join(format!("{id}.json"));
    let mut history: Vec<Value> = if path.exists() {
        serde_json::from_slice(&std::fs::read(&path)?)?
    } else {
        vec![]
    };
    ensure!(
        history.len().is_multiple_of(2),
        "The history is missing a turn"
    );
    let mut messages = vec![];
    if !input.instructions.is_empty() {
        messages.push(json!({"role":"system","content":input.instructions}));
    }
    history.push(json!({"role":"user","content":input.prompt}));
    messages.extend_from_slice(&history);
    Event::Ready {
        thread: &id,
        model: &input.model,
    }
    .send()?;
    let mut child = Command::new("curl")
        .args([
            "-q",
            "--silent",
            "--noproxy",
            "*",
            "--connect-timeout",
            "5",
            "--max-time",
            "300",
            "--max-filesize",
            "4194304",
            "--write-out",
            "\n%{http_code}",
            "-H",
            "Content-Type: application/json",
            "--data-binary",
            "@-",
        ])
        .arg(format!("http://127.0.0.1:{port}/v1/chat/completions"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let body = json!({"model":input.model,"messages":messages,"stream":false});
    child
        .stdin
        .take()
        .context("stdin")?
        .write_all(body.to_string().as_bytes())?;
    let out = child.wait_with_output()?;
    ensure!(out.status.success(), "Check curl and server port {port}");
    let response = std::str::from_utf8(&out.stdout)?;
    let (body, status) = response
        .rsplit_once('\n')
        .context("HTTP status is missing")?;
    let status = status.parse::<u16>()?;
    if matches!(status, 401 | 403) {
        return Event::Error {
            code: &status.to_string(),
            message: "The server denied access",
        }
        .send();
    }
    if status == 429 {
        return Event::Error {
            code: "429",
            message: "The local server is limiting requests",
        }
        .send();
    }
    let data: Value = serde_json::from_str(body)?;
    if let Some(error) = data.get("error").filter(|v| !v.is_null()) {
        let code = error
            .get("code")
            .map(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| v.to_string())
            })
            .unwrap_or_else(|| status.to_string());
        return Event::Error {
            code: &code,
            message: error["message"]
                .as_str()
                .unwrap_or("The server reported an error"),
        }
        .send();
    }
    ensure!(
        (200..300).contains(&status),
        "The server returned HTTP {status}"
    );
    let text = data["choices"][0]["message"]["content"]
        .as_str()
        .filter(|t| !t.trim().is_empty())
        .context("The answer is missing")?;
    let usage = &data["usage"];
    let tokens = usage["prompt_tokens"]
        .as_u64()
        .zip(usage["completion_tokens"].as_u64())
        .map(|(input_tokens, output_tokens)| Tokens {
            input_tokens,
            output_tokens,
            cached_input_tokens: usage["prompt_tokens_details"]["cached_tokens"]
                .as_u64()
                .unwrap_or_default(),
        });
    history.push(json!({"role":"assistant","content":text}));
    while history.len() > 8 || serde_json::to_vec(&history)?.len() > 32000 {
        if history.is_empty() {
            break;
        }
        history.drain(..2);
    }
    store::atomic(&path, &serde_json::to_vec(&history)?)?;
    Event::Done {
        text,
        usage: tokens,
    }
    .send()
}

fn main() -> Result<()> {
    if let Err(error) = run() {
        Event::Error {
            code: "local_error",
            message: &error.to_string(),
        }
        .send()?;
    }
    Ok(())
}
