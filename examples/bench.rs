//! Headless side of scripts/bench.py. Runs turns through the desktop engine without a window.
use anyhow::{Context, Result, ensure};
use nyxos_rust::{
    adapter::{self, Event},
    engine::Engine,
    metrics,
    model::{Connector, ConnectorId, Provider, roster},
    protocol,
};
use serde_json::json;
use std::{
    env,
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const ADAPTER: &str = "NYX_BENCH_ADAPTER";

fn drain(e: &mut Engine) -> Result<()> {
    let start = Instant::now();
    while !e.timers.is_empty() {
        e.tick();
        while let Some(p) = e.pending.first() {
            // The project is a throwaway folder. Only this command may run.
            let allow = p
                .request
                .params
                .to_string()
                .contains("git hash-object marker.txt");
            e.decide(0, allow)?;
        }
        ensure!(start.elapsed().as_secs() < 180, "turn timed out");
        thread::sleep(Duration::from_millis(1));
    }
    Ok(())
}

fn turns(args: &[String]) -> Result<()> {
    let [provider, model, effort, prompts @ ..] = args else {
        anyhow::bail!("turns PROVIDER MODEL EFFORT PROMPT...")
    };
    let data = tempfile::tempdir()?;
    let mut e = Engine::open(data.path().join("nyx"), protocol::executable())?;
    let mut role = roster().remove(0);
    role.engine = match provider.as_str() {
        "codex" => Provider::Codex,
        "claude" => Provider::Claude,
        _ => anyhow::bail!("codex or claude"),
    };
    role.model = model.clone();
    role.effort = effort.clone();
    let id = e.create(Some(&env::current_dir()?), role, None)?;
    for prompt in prompts {
        let start = Instant::now();
        e.enqueue(id, prompt.clone(), vec![])?;
        drain(&mut e)?;
        let wall = start.elapsed().as_millis();
        let turn = e.sessions[0].turns.last().context("no turn")?;
        let mut row = metrics::rows(&e.sessions).pop().context("no metrics")?;
        row["wall_ms"] = json!(wall);
        row["answer"] = json!(turn.answer().trim());
        println!("{row}");
    }
    Ok(())
}

fn direct(exe: &std::path::Path, dir: &std::path::Path) -> Result<()> {
    let mut child = Command::new(exe)
        .env(ADAPTER, "1")
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let request = json!({"version":1,"type":"turn","provider":"bench","thread":null,"model":"bench/echo",
        "effort":"low","permission":"read-only","instructions":"","prompt":"ping","images":[]});
    writeln!(child.stdin.take().context("stdin")?, "{request}")?;
    let mut last = String::new();
    for line in BufReader::new(child.stdout.take().context("stdout")?).lines() {
        last = line?;
    }
    ensure!(
        child.wait()?.success() && last.contains("\"done\""),
        "adapter failed"
    );
    Ok(())
}

fn overhead(pairs: usize) -> Result<()> {
    let exe = env::current_exe()?;
    let (data, work) = (tempfile::tempdir()?, tempfile::tempdir()?);
    let mut e = Engine::open(data.path().join("nyx"), protocol::executable())?;
    let name = ConnectorId::try_from("bench".to_owned()).map_err(anyhow::Error::msg)?;
    e.settings.connectors.push(Connector {
        id: name,
        executable: exe.clone(),
        models: vec!["bench/echo".into()],
        enabled: true,
        writes: false,
        acp: None,
    });
    let mut role = roster().remove(0);
    role.engine = Provider::Plugin(name);
    role.model = "bench/echo".into();
    role.effort = "low".into();
    role.read_only = true;
    // SAFETY: no other thread has been started by this process yet.
    unsafe { env::set_var(ADAPTER, "1") };
    let mut samples = vec![];
    for n in 0..pairs + 5 {
        let mut pair = [0.; 2];
        for arm in if n % 2 == 0 { [0, 1] } else { [1, 0] } {
            let start = Instant::now();
            if arm == 0 {
                direct(&exe, work.path())?;
            } else {
                // A new session per turn keeps transcript size constant.
                let id = e.create(Some(work.path()), role.clone(), None)?;
                e.enqueue(id, "ping".into(), vec![])?;
                drain(&mut e)?;
                let s = e.sessions.iter().find(|s| s.id == id).context("session")?;
                ensure!(s.turns[0].answer() == "pong", "{}", s.turns[0].answer());
            }
            pair[arm] = start.elapsed().as_secs_f64() * 1000.;
        }
        if n >= 5 {
            samples.push(pair);
        }
    }
    println!("{}", json!(samples));
    Ok(())
}

fn main() -> Result<()> {
    if env::var_os(ADAPTER).is_some() {
        let turn = adapter::request()?;
        Event::Ready {
            thread: "bench",
            model: &turn.model,
        }
        .send()?;
        return Event::Done {
            text: "pong",
            usage: None,
        }
        .send();
    }
    let args: Vec<_> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("turns") => turns(&args[1..]),
        Some("overhead") => overhead(args.get(1).context("PAIRS")?.parse()?),
        _ => anyhow::bail!("Run scripts/bench.py"),
    }
}
