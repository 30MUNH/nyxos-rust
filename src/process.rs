use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{ChildStdin, Command, Output, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

use crate::{model::AccessIssue, platform};
#[cfg(windows)]
use command_group::{CommandGroup, GroupChild as Child};
#[cfg(unix)]
use std::{os::unix::process::CommandExt, process::Child};

pub fn codex() -> PathBuf {
    if let Some(path) = std::env::var_os("NYX_CODEX_BIN") {
        return path.into();
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    if let Some(home) = std::env::home_dir() {
        let vendor = home.join(".local/lib/node_modules/@openai/codex/node_modules/@openai/codex-linux-x64/vendor/x86_64-unknown-linux-musl");
        for location in ["bin/codex", "codex/codex"] {
            let exe = vendor.join(location);
            if platform::executable(&exe) {
                return exe;
            }
        }
    }
    let bin = platform::tool("codex");
    #[cfg(windows)]
    if !bin.is_absolute() {
        for dir in npm_roots() {
            let package = dir.join("node_modules/@openai/codex");
            for arch in ["x64", "arm64"] {
                let target = if arch == "x64" { "x86_64" } else { "aarch64" };
                let nested = package.join(format!("node_modules/@openai/codex-win32-{arch}"));
                for root in [&nested, &package] {
                    let vendor = root.join(format!("vendor/{target}-pc-windows-msvc"));
                    for path in ["bin/codex.exe", "codex/codex.exe"] {
                        let exe = vendor.join(path);
                        if platform::executable(&exe) {
                            return exe;
                        }
                    }
                }
            }
        }
    }
    bin
}

pub fn claude() -> PathBuf {
    if let Some(path) = std::env::var_os("NYX_CLAUDE_BIN") {
        return path.into();
    }
    if let Some(home) = std::env::home_dir() {
        let bin = home.join(format!(".local/bin/claude{}", std::env::consts::EXE_SUFFIX));
        if platform::executable(&bin) {
            return bin;
        }
    }
    let bin = platform::tool("claude");
    // npm puts only a .cmd launcher on PATH. Use the native executable behind it.
    #[cfg(windows)]
    if !bin.is_absolute() {
        for dir in npm_roots() {
            let exe = dir.join("node_modules/@anthropic-ai/claude-code/bin/claude.exe");
            if platform::executable(&exe) {
                return exe;
            }
        }
    }
    bin
}

#[cfg(windows)]
fn npm_roots() -> Vec<PathBuf> {
    let npm = std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("npm"));
    let path = std::env::var_os("PATH").unwrap_or_default();
    npm.into_iter()
        .chain(std::env::split_paths(&path))
        .filter(|p| p.is_absolute())
        .collect()
}

fn spawn(cmd: &mut Command) -> std::io::Result<Child> {
    platform::configure(cmd);
    #[cfg(unix)]
    return cmd.process_group(0).spawn();
    #[cfg(windows)]
    return cmd
        .group()
        .creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW)
        .kill_on_drop(true)
        .spawn();
}

fn pipes(child: &mut Child) -> &mut std::process::Child {
    #[cfg(unix)]
    return child;
    #[cfg(windows)]
    return child.inner();
}

fn terminate(child: &mut Child) {
    #[cfg(unix)]
    // SAFETY: spawn puts the child at the head of its own process group.
    unsafe {
        libc::kill(-(child.id() as i32), libc::SIGKILL);
    }
    #[cfg(windows)]
    let _ = child.kill();
    let _ = pipes(child).wait();
}

// Drain both pipes concurrently so a full stderr cannot block a PDF or forge command.
pub fn output(cmd: &mut Command, seconds: u64) -> Result<Output> {
    fn collect(
        stream: impl std::io::Read + Send + 'static,
        limit: u64,
    ) -> Receiver<std::io::Result<Vec<u8>>> {
        use std::io::Read;
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let mut reader = stream.take(limit);
            let result = reader.read_to_end(&mut bytes).map(|_| bytes);
            let _ = std::io::copy(&mut reader.into_inner(), &mut std::io::sink());
            let _ = tx.send(result);
        });
        rx
    }
    let mut child = spawn(
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped()),
    )?;
    let stdout = collect(pipes(&mut child).stdout.take().unwrap(), 16 << 20);
    let stderr = collect(pipes(&mut child).stderr.take().unwrap(), 65536);
    let deadline = Instant::now() + Duration::from_secs(seconds);
    let status = loop {
        if let Some(status) = pipes(&mut child).try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            terminate(&mut child);
            bail!(tf!(
                "The command timed out after {seconds} seconds",
                "Lệnh quá hạn sau {seconds} giây"
            ));
        }
        thread::sleep(Duration::from_millis(25));
    };
    let remaining = || deadline.saturating_duration_since(Instant::now());
    Ok(Output {
        status,
        stdout: stdout.recv_timeout(remaining())??,
        stderr: stderr.recv_timeout(remaining())??,
    })
}

pub struct Process {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: Receiver<Result<Value>>,
    diagnostic: Option<Receiver<AccessIssue>>,
}

// Forward only the classification. A CLI may stop to wait for a login prompt.
// Keep ambiguous HTTP diagnostics until EOF so that token refresh can succeed.
fn cli_diagnostic(stderr: std::process::ChildStderr) -> Receiver<AccessIssue> {
    use std::io::Read;
    let (tx, rx) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let mut reader = BufReader::new(stderr);
        let mut line = Vec::new();
        let mut pending = None;
        loop {
            line.clear();
            let Ok(n) = reader.by_ref().take(4096).read_until(b'\n', &mut line) else {
                break;
            };
            if n == 0 {
                break;
            }
            let text = String::from_utf8_lossy(&line);
            if let Some(issue) = crate::access::diagnostic(&text) {
                let prompt = text.to_ascii_lowercase();
                if issue.key_problem()
                    || prompt.contains("please run")
                    || prompt.contains("please log")
                    || prompt.contains("please sign in")
                    || prompt.trim_start().starts_with("not logged in")
                {
                    let _ = tx.send(issue);
                    let _ = std::io::copy(&mut reader, &mut std::io::sink());
                    return;
                }
                pending = Some(issue);
            }
        }
        if let Some(issue) = pending {
            let _ = tx.send(issue);
        }
    });
    rx
}
impl Process {
    pub fn new(exe: &Path, args: &[String], cwd: &Path) -> Result<Self> {
        let mut child = spawn(
            Command::new(exe)
                .args(args)
                .current_dir(cwd)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped()),
        )
        .context(t!(
            "The CLI could not be started",
            "Không khởi động được CLI"
        ))?;
        let diagnostic = cli_diagnostic(
            pipes(&mut child)
                .stderr
                .take()
                .context(t!("stderr is missing", "Thiếu stderr"))?,
        );
        let stdin = pipes(&mut child).stdin.take();
        let reader = BufReader::new(
            pipes(&mut child)
                .stdout
                .take()
                .context(t!("stdout is missing", "Thiếu stdout"))?,
        );
        let (tx, rx) = mpsc::sync_channel(256);
        thread::spawn(move || {
            for line in reader.lines() {
                let Ok(line) = line else { break };
                if line.trim().is_empty() {
                    continue;
                }
                let row = serde_json::from_str(&line).map_err(|_| {
                    crate::access::diagnostic(&line).map_or_else(
                        || {
                            anyhow::anyhow!(t!(
                                "The CLI response is not JSON",
                                "Phản hồi CLI không phải JSON"
                            ))
                        },
                        anyhow::Error::new,
                    )
                });
                if tx.send(row).is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            stdin,
            stdout: rx,
            diagnostic: Some(diagnostic),
        })
    }
    /// An HTTP response may contain multiple JSON lines. Read the body and
    /// curl's final status together, independently of the JSONL CLI reader.
    pub fn http(command: &mut Command, config: String) -> Result<Self> {
        use std::io::Read;
        let mut child = spawn(
            command
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null()),
        )
        .context(t!(
            "curl is needed for API connections",
            "Cần curl để kết nối API"
        ))?;
        let stdin = pipes(&mut child).stdin.take();
        let stdout = pipes(&mut child)
            .stdout
            .take()
            .context(t!("stdout is missing", "Thiếu stdout"))?;
        let (tx, rx) = mpsc::sync_channel(1);
        thread::spawn(move || {
            let read = || -> Result<Value> {
                let mut buf = Vec::new();
                stdout.take(4_194_310).read_to_end(&mut buf)?;
                let end = buf.iter().rposition(|b| *b == b'\n').context(t!(
                    "The API connection was interrupted",
                    "Kết nối API bị gián đoạn"
                ))?;
                let status = std::str::from_utf8(&buf[end + 1..])?
                    .parse::<u16>()
                    .context(t!(
                        "The API response is too large or not valid",
                        "Phản hồi API quá lớn hoặc không hợp lệ"
                    ))?;
                anyhow::ensure!(
                    status > 0,
                    t!(
                        "Check the API address, TLS and network connection",
                        "Kiểm tra địa chỉ API, TLS và kết nối mạng"
                    )
                );
                let payload = serde_json::from_slice::<Value>(&buf[..end]).unwrap_or_default();
                Ok(serde_json::json!({"status":status, "body":payload}))
            };
            let _ = tx.send(read());
        });
        let mut proc = Self {
            child,
            stdin,
            stdout: rx,
            diagnostic: None,
        };
        proc.prompt_async(config)?;
        Ok(proc)
    }
    pub fn pid(&self) -> u32 {
        self.child.id()
    }
    pub fn check_exit(&mut self) -> Result<()> {
        // Most adapters exit just after flushing the final line. Wait for EOF
        // before falling back to bounded polling for a process that closed stdout early.
        let start = Instant::now();
        let deadline = Duration::from_secs(2);
        match self.stdout.recv_timeout(deadline) {
            Err(mpsc::RecvTimeoutError::Disconnected) => {}
            Err(mpsc::RecvTimeoutError::Timeout) => bail!(t!(
                "The adapter did not close stdout",
                "Adapter chưa đóng stdout"
            )),
            Ok(_) => bail!(t!(
                "The adapter sent data after its final event",
                "Adapter gửi dữ liệu sau sự kiện cuối"
            )),
        }
        let mut delay = Duration::from_micros(100);
        while start.elapsed() < deadline && !self.exited() {
            thread::sleep(delay);
            delay = (delay * 2).min(Duration::from_millis(15));
        }
        let status = self.child.try_wait()?.context(t!(
            "The adapter did not exit after its final result",
            "Adapter chưa thoát sau kết quả cuối"
        ))?;
        anyhow::ensure!(
            status.success(),
            tf!(
                "The adapter exited with code {status}",
                "Adapter thoát với mã {status}"
            )
        );
        Ok(())
    }
    fn transport_error(&self, fallback: anyhow::Error) -> anyhow::Error {
        if let Some(rx) = &self.diagnostic
            && let Ok(issue) = rx.recv_timeout(Duration::from_millis(100))
        {
            return issue.into();
        }
        fallback
    }
    pub fn send(&mut self, v: &Value) -> Result<()> {
        let stream = self.stdin.as_mut().context(t!(
            "The CLI has closed the connection",
            "CLI đã đóng kết nối"
        ))?;
        let mut write = || -> Result<()> {
            serde_json::to_writer(&mut *stream, v)?;
            stream.write_all(b"\n")?;
            stream.flush()?;
            Ok(())
        };
        write().map_err(|e| self.transport_error(e))
    }
    pub fn prompt_async(&mut self, text: String) -> Result<()> {
        let mut stdin = self
            .stdin
            .take()
            .context(t!("stdin is missing", "Thiếu stdin"))?;
        thread::spawn(move || {
            let _ = stdin.write_all(text.as_bytes());
        });
        Ok(())
    }
    pub fn prompt(&mut self, text: &str) -> Result<()> {
        let mut stdin = self
            .stdin
            .take()
            .context(t!("The request could not be sent", "Không thể gửi lệnh"))?;
        stdin
            .write_all(text.as_bytes())
            .map_err(|e| self.transport_error(e.into()))
    }
    pub fn read(&self, ms: u64) -> Result<Option<Value>> {
        match self.stdout.recv_timeout(Duration::from_millis(ms)) {
            Ok(v) => v.map(Some),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let Some(rx) = &self.diagnostic
                    && let Ok(issue) = rx.try_recv()
                {
                    return Err(issue.into());
                }
                Ok(None)
            }
            Err(_) => Err(self.transport_error(anyhow::anyhow!(t!(
                "The CLI disconnected. Check that you are signed in and online.",
                "CLI đã ngắt kết nối. Kiểm tra trạng thái đăng nhập và kết nối mạng."
            )))),
        }
    }
    pub fn exited(&mut self) -> bool {
        self.child.try_wait().ok().flatten().is_some()
    }
    fn wait_for_exit(&mut self, timeout: Duration) {
        let start = Instant::now();
        while start.elapsed() < timeout && !self.exited() {
            thread::sleep(Duration::from_millis(15));
        }
    }
    // A successful stream-json result can precede Claude's transcript flush.
    // Let EOF finish the session. Drop still bounds teardown if the CLI stalls.
    pub fn finish(mut self) {
        self.stdin.take();
        self.wait_for_exit(Duration::from_millis(1250));
    }
    #[cfg(unix)]
    fn signal(&self, sig: i32) {
        // Each worker is the leader of its own process group.
        unsafe {
            libc::kill(-(self.child.id() as i32), sig);
        }
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        self.stdin.take();
        if self.exited() {
            return;
        }
        #[cfg(unix)]
        self.signal(libc::SIGTERM);
        self.wait_for_exit(Duration::from_millis(350));
        if !self.exited() {
            terminate(&mut self.child);
        }
    }
}
