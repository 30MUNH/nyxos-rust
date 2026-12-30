use anyhow::{Result, ensure};
use nyxos_rust::{
    engine::Engine,
    metrics,
    model::{Status, roster},
    protocol, t,
};
use std::{
    thread,
    time::{Duration, Instant},
};

// A bounded integration check using the same queue and transport as the desktop.
pub fn run() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut engine = Engine::open(dir.path().join("nyx"), protocol::executable())?;
    let mut role = roster().remove(0);
    role.read_only = true;
    role.instructions = "Do not use any tools.".into();
    let id = engine.create(None, role, None)?;
    for word in ["NYX_READY", "NYX_AGAIN"] {
        let before = Instant::now();
        engine.enqueue(
            id,
            format!("Do not use any tools. Reply only with {word}"),
            Vec::new(),
        )?;
        while !engine.timers.is_empty() {
            engine.tick();
            while !engine.pending.is_empty() {
                engine.decide(0, false)?;
            }
            ensure!(
                before.elapsed() < Duration::from_secs(90),
                t!("The turn took over 90 seconds", "Lượt quá 90 giây")
            );
            thread::sleep(Duration::from_millis(3));
        }
        let t = engine.sessions[0].turns.last().unwrap();
        let mut row = metrics::rows(&engine.sessions).pop().unwrap();
        row["wall_ms"] = serde_json::json!(before.elapsed().as_millis());
        row["correct"] = serde_json::json!(t.answer().trim() == word);
        println!("{row}");
        ensure!(t.status == Status::Done, "{}", t.answer());
        ensure!(
            t.answer().trim() == word,
            t!("The result did not match.", "Kết quả sai mẫu.")
        );
    }
    Ok(())
}
