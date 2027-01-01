use anyhow::{Context, Result, ensure};
use eframe::egui;
use std::{
    io::{Read, Write},
    path::Path,
    sync::mpsc::{self, Receiver, SyncSender},
    time::Duration,
};

#[cfg(unix)]
use std::{
    fs::File,
    os::{fd::FromRawFd, unix::process::CommandExt},
    process::{Child, Command},
};
#[cfg(windows)]
type Child = Box<dyn portable_pty::Child + Send + Sync>;

#[cfg(unix)]
pub const SHELL: &str = "Bash";
#[cfg(windows)]
pub const SHELL: &str = "PowerShell";

const ROWS: u16 = 32;
const COLS: u16 = 96;
const HISTORY: usize = 1000;

const SSH_ARGS: [&str; 8] = [
    "-tt",
    "-o",
    "BatchMode=yes",
    "-o",
    "StrictHostKeyChecking=yes",
    "-o",
    "ConnectTimeout=10",
    "--",
];

/// Answers questions that programs ask the terminal.
#[derive(Default)]
struct Replies(Vec<u8>);
impl vt100::Callbacks for Replies {
    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        first: Option<u8>,
        _: Option<u8>,
        params: &[&[u16]],
        kind: char,
    ) {
        match (kind, first, params.first().and_then(|p| p.first())) {
            ('n', None, Some(5)) => self.0.extend(b"\x1b[0n"),
            // ConPTY holds all output until it knows where the cursor is.
            ('n', None, Some(6)) => {
                let (row, col) = screen.cursor_position();
                self.0
                    .extend(format!("\x1b[{};{}R", row + 1, col + 1).bytes());
            }
            ('c', None, _) => self.0.extend(b"\x1b[?6c"),
            _ => {}
        }
    }
}

// User commands never enter an AI conversation.
pub struct Terminal {
    child: Child,
    #[cfg(windows)]
    console: Box<dyn portable_pty::MasterPty + Send>,
    #[cfg(unix)]
    console: File,
    input: SyncSender<Vec<u8>>,
    output: Receiver<Vec<u8>>,
    parser: vt100::Parser<Replies>,
    size: (u16, u16),
    pub target: String,
}
impl Terminal {
    pub fn start(cwd: &Path, target: &str, ctx: &egui::Context) -> Result<Self> {
        ensure!(
            target.len() <= 253
                && !target.starts_with('-')
                && target
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"@-_.:".contains(&c)),
            t!(
                "Enter an SSH alias or user@host",
                "Nhập bí danh SSH hoặc user@host"
            )
        );
        #[cfg(windows)]
        let (child, mut reader, master, console) = {
            use portable_pty::{CommandBuilder, PtySize, native_pty_system};
            let pair = native_pty_system().openpty(PtySize {
                rows: ROWS,
                cols: COLS,
                ..Default::default()
            })?;
            let mut cmd = if target.is_empty() {
                let mut cmd = CommandBuilder::new(crate::platform::tool("powershell"));
                cmd.args([
                    "-NoLogo",
                    "-NoProfile",
                    "-NoExit",
                    "-Command",
                    "Set-PSReadLineOption -HistorySaveStyle SaveNothing -ErrorAction SilentlyContinue",
                ]);
                cmd
            } else {
                let mut cmd = CommandBuilder::new(crate::platform::tool("ssh"));
                cmd.args(SSH_ARGS);
                cmd.arg(target);
                cmd
            };
            cmd.cwd(cwd);
            cmd.env("TERM", "xterm-256color");
            cmd.env("COLORTERM", "truecolor");
            let reader = pair.master.try_clone_reader()?;
            let writer = pair.master.take_writer()?;
            // Children inherit "ignore Ctrl+C", which some launchers turn on.
            // SAFETY: no handler is passed. This only resets that flag.
            unsafe { windows_sys::Win32::System::Console::SetConsoleCtrlHandler(None, 0) };
            let child = pair.slave.spawn_command(cmd)?;
            (child, reader, writer, pair.master)
        };
        #[cfg(unix)]
        let (child, mut reader, master, console) = {
            let mut command = if target.is_empty() {
                let mut cmd = Command::new("/bin/bash");
                cmd.args(["--noprofile", "--norc", "-i"])
                    .env("HISTFILE", "/dev/null")
                    .env("PS1", r"\w $ ");
                cmd
            } else {
                let mut cmd = crate::platform::command("ssh");
                cmd.args(SSH_ARGS).arg(target);
                cmd
            };
            let mut master = -1;
            let mut slave = -1;
            let mut size = libc::winsize {
                ws_row: ROWS,
                ws_col: COLS,
                ws_xpixel: 0,
                ws_ypixel: 0,
            };
            // SAFETY: openpty initializes both descriptors on success. Each is owned exactly once.
            let (master, slave) = unsafe {
                if libc::openpty(
                    &mut master,
                    &mut slave,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    &raw mut size,
                ) != 0
                {
                    return Err(std::io::Error::last_os_error().into());
                }
                let files = (File::from_raw_fd(master), File::from_raw_fd(slave));
                for fd in [master, slave] {
                    if libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) < 0 {
                        return Err(std::io::Error::last_os_error().into());
                    }
                }
                files
            };
            let reader = master.try_clone()?;
            command
                .current_dir(cwd)
                .env("TERM", "xterm-256color")
                .env("COLORTERM", "truecolor")
                .stdin(slave.try_clone()?)
                .stdout(slave.try_clone()?)
                .stderr(slave);
            // SAFETY: only session and controlling tty syscalls between fork and exec.
            unsafe {
                command.pre_exec(|| {
                    if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
            crate::platform::configure(&mut command);
            let console = master.try_clone()?;
            (command.spawn()?, reader, master, console)
        };
        let (writer, input) = mpsc::sync_channel::<Vec<u8>>(8);
        let (sender, output) = mpsc::sync_channel(32);
        let wake = ctx.clone();
        std::thread::spawn(move || {
            let mut file = master;
            for line in input {
                if file.write_all(&line).is_err() {
                    break;
                }
            }
        });
        std::thread::spawn(move || {
            let mut bytes = [0; 4096];
            while let Ok(n) = reader.read(&mut bytes) {
                if n == 0 || sender.send(bytes[..n].to_vec()).is_err() {
                    break;
                }
                wake.request_repaint_after(Duration::from_millis(50));
            }
            wake.request_repaint();
        });
        Ok(Self {
            child,
            console,
            input: writer,
            output,
            parser: blank((ROWS, COLS)),
            size: (ROWS, COLS),
            target: target.into(),
        })
    }
    pub fn send(&self, bytes: Vec<u8>) -> Result<()> {
        ensure!(
            bytes.len() <= 4096,
            t!("Each command can be up to 4 KiB", "Mỗi lệnh tối đa 4 KiB")
        );
        self.input.try_send(bytes).context(t!(
            "The terminal is busy or closed",
            "Terminal bận hoặc đã đóng"
        ))
    }
    /// Returns true once the shell has exited.
    pub fn drain(&mut self) -> bool {
        let mut buf = Vec::new();
        for data in self.output.try_iter().take(32) {
            buf.extend(data)
        }
        if !buf.is_empty() {
            self.show(&buf);
        }
        self.child.try_wait().ok().flatten().is_some()
    }
    fn show(&mut self, bytes: &[u8]) {
        // `cls` and `clear` also erase the history. vt100 keeps it.
        const ERASE: &[u8] = b"\x1b[3J";
        self.parser.process(bytes);
        if bytes.windows(ERASE.len()).any(|w| w == ERASE) {
            self.parser.screen_mut().clear_scrollback();
        }
        let replies = std::mem::take(&mut self.parser.callbacks_mut().0);
        if !replies.is_empty() {
            let _ = self.send(replies);
        }
    }
    pub fn resize(&mut self, rows: u16, cols: u16) {
        let size = (rows.clamp(4, 200), cols.clamp(20, 400));
        if size == self.size {
            return;
        }
        #[cfg(windows)]
        let done = self
            .console
            .resize(portable_pty::PtySize {
                rows: size.0,
                cols: size.1,
                ..Default::default()
            })
            .is_ok();
        #[cfg(unix)]
        let done = {
            use std::os::fd::AsRawFd;
            let window = libc::winsize {
                ws_row: size.0,
                ws_col: size.1,
                ws_xpixel: 0,
                ws_ypixel: 0,
            };
            // SAFETY: the descriptor is open and winsize outlives the call.
            unsafe { libc::ioctl(self.console.as_raw_fd(), libc::TIOCSWINSZ as _, &window) == 0 }
        };
        if done {
            self.size = size;
            self.parser
                .screen_mut()
                .set_size(nonzero(size.0), nonzero(size.1));
        }
    }
    pub fn screen(&self) -> &vt100::Screen {
        self.parser.screen()
    }
    /// Moves through the history. Full-screen programs get arrow keys instead.
    pub fn scroll(&mut self, lines: i32) -> Result<()> {
        let screen = self.parser.screen_mut();
        if screen.alternate_screen() {
            let key: &[u8] = match (lines > 0, screen.application_cursor()) {
                (true, true) => b"\x1bOA",
                (true, false) => b"\x1b[A",
                (false, true) => b"\x1bOB",
                (false, false) => b"\x1b[B",
            };
            return self.send(key.repeat(lines.unsigned_abs().min(20) as usize));
        }
        let at = screen.scrollback().saturating_add_signed(lines as isize);
        screen.set_scrollback(at);
        Ok(())
    }
    pub fn follow(&mut self) {
        self.parser.screen_mut().set_scrollback(0);
    }
    /// History and visible rows without the empty lines around them.
    pub fn text(&mut self) -> String {
        text(self.parser.screen_mut())
    }
}

/// The bytes a terminal sends for a key. Printable text arrives separately.
pub fn encode(key: egui::Key, m: egui::Modifiers, application: bool) -> Option<Vec<u8>> {
    use egui::Key;
    let code = 1 + u8::from(m.shift) + 2 * u8::from(m.alt) + 4 * u8::from(m.ctrl);
    let letter = |c: char| match (code, application) {
        (1, true) => format!("\x1bO{c}"),
        (1, false) => format!("\x1b[{c}"),
        _ => format!("\x1b[1;{code}{c}"),
    };
    let tilde = |n: u8| match code {
        1 => format!("\x1b[{n}~"),
        _ => format!("\x1b[{n};{code}~"),
    };
    let function = |c: char| match code {
        1 => format!("\x1bO{c}"),
        _ => format!("\x1b[1;{code}{c}"),
    };
    let text = match key {
        Key::ArrowUp => letter('A'),
        Key::ArrowDown => letter('B'),
        Key::ArrowRight => letter('C'),
        Key::ArrowLeft => letter('D'),
        Key::Home => letter('H'),
        Key::End => letter('F'),
        Key::Insert => tilde(2),
        Key::Delete => tilde(3),
        Key::PageUp => tilde(5),
        Key::PageDown => tilde(6),
        Key::F1 => function('P'),
        Key::F2 => function('Q'),
        Key::F3 => function('R'),
        Key::F4 => function('S'),
        Key::F5 => tilde(15),
        Key::F6 => tilde(17),
        Key::F7 => tilde(18),
        Key::F8 => tilde(19),
        Key::F9 => tilde(20),
        Key::F10 => tilde(21),
        Key::F12 => tilde(24),
        Key::Escape => "\x1b".into(),
        // Agent CLIs read Escape + Enter as a new line in the prompt.
        Key::Enter if m.shift || m.alt => "\x1b\r".into(),
        Key::Enter => "\r".into(),
        Key::Tab if m.shift => "\x1b[Z".into(),
        Key::Tab => "\t".into(),
        Key::Backspace if m.ctrl => "\x17".into(),
        Key::Backspace if m.alt => "\x1b\x7f".into(),
        Key::Backspace => "\x7f".into(),
        Key::Space if m.ctrl => "\0".into(),
        Key::OpenBracket if m.ctrl => "\x1b".into(),
        Key::Backslash if m.ctrl => "\x1c".into(),
        Key::CloseBracket if m.ctrl => "\x1d".into(),
        // Ctrl + Alt is AltGr on many keyboards and produces text.
        _ if m.ctrl && !m.alt => match key.name().as_bytes() {
            [c @ b'A'..=b'Z'] => char::from(c & 0x1f).into(),
            _ => return None,
        },
        _ => return None,
    };
    Some(text.into_bytes())
}

/// Known agent CLIs: name, command for the terminal, and command that speaks the Agent
/// Client Protocol (empty when the CLI has none). Taken from each vendor's package and the
/// public ACP registry.
const AGENTS: [(&str, &str, &str); 46] = [
    ("Codex", "codex", ""),
    ("Claude Code", "claude", ""),
    ("Gemini", "gemini", "gemini --acp"),
    ("Copilot", "copilot", "copilot --acp"),
    ("Cursor", "cursor-agent", "cursor-agent acp"),
    ("OpenCode", "opencode", "opencode acp"),
    ("Grok", "grok", "grok agent stdio"),
    ("Qwen Code", "qwen", "qwen --acp"),
    ("Goose", "goose", "goose acp"),
    ("Kimi", "kimi", "kimi acp"),
    ("Droid", "droid", "droid exec --output-format acp"),
    ("Kilo Code", "kilo", "kilo acp"),
    ("Kiro", "kiro-cli", "kiro-cli acp"),
    ("Cline", "cline", "cline --acp"),
    ("Auggie", "auggie", "auggie --acp"),
    ("Junie", "junie", "junie --acp=true"),
    ("Devin", "devin", "devin acp"),
    ("Mistral Vibe", "vibe", "vibe-acp"),
    ("Qoder", "qodercli", "qodercli --acp"),
    ("CodeBuddy", "codebuddy", "codebuddy --acp"),
    ("Autohand", "autohand", "autohand --acp"),
    ("Hermes", "hermes", "hermes acp"),
    ("Bob", "bob", "bob acp"),
    ("Stakpak", "stakpak", "stakpak acp"),
    ("Poolside", "pool", "pool acp"),
    ("Aider", "aider", ""),
    ("Amp", "amp", ""),
    ("Crush", "crush", ""),
    ("Antigravity", "agy", ""),
    ("Pi", "pi", ""),
    ("Oh My Pi", "omp", ""),
    ("Muse", "muse", ""),
    ("MiMo Code", "mimo", ""),
    ("MiniMax Code", "mcode", ""),
    ("OpenClaude", "openclaude", ""),
    ("OpenClaw", "openclaw", ""),
    ("Codebuff", "codebuff", ""),
    ("Freebuff", "freebuff", ""),
    ("Command Code", "command-code", ""),
    ("Continue", "cn", ""),
    ("Rovo Dev", "acli rovodev run", ""),
    ("Trae", "traecli", ""),
    ("Prime Agent", "prime-agent", ""),
    ("DeepSeek Harness", "dsh-tui", ""),
    ("ZCode", "zcode", ""),
    ("Ante", "ante", ""),
];

fn split(line: &str) -> (&str, &str) {
    line.split_once(' ').unwrap_or((line, ""))
}

/// Agent CLIs on this machine that run directly in the terminal, without an adapter.
pub fn agents() -> Vec<(&'static str, String)> {
    AGENTS
        .into_iter()
        .filter_map(|(label, line, _)| {
            let (name, args) = split(line);
            let file = crate::platform::script(name)?;
            let file = file.file_name()?.to_string_lossy();
            Some((label, format!("{file} {args}").trim_end().into()))
        })
        .collect()
}

/// Agent CLIs on this machine that can join chats, teams and workflows.
pub fn chat_agents() -> Vec<(&'static str, crate::model::Connector)> {
    AGENTS
        .into_iter()
        .filter(|(_, _, line)| !line.is_empty())
        .filter_map(|(label, _, line)| {
            let (name, args) = split(line);
            Some((
                label,
                crate::model::Connector {
                    id: name.to_owned().try_into().ok()?,
                    executable: crate::platform::script(name)?,
                    models: vec![],
                    enabled: true,
                    writes: true,
                    acp: Some(args.split_whitespace().map(String::from).collect()),
                },
            ))
        })
        .collect()
}

fn nonzero(n: u16) -> std::num::NonZero<u16> {
    std::num::NonZero::new(n).expect("the terminal has a size")
}
fn blank((rows, cols): (u16, u16)) -> vt100::Parser<Replies> {
    vt100::Parser::new_with_callbacks(nonzero(rows), nonzero(cols), HISTORY, Replies::default())
}

fn text(screen: &mut vt100::Screen) -> String {
    let (rows, cols) = screen.size();
    let at = screen.scrollback();
    let mut left = screen.scrollback_len();
    let mut lines: Vec<String> = Vec::new();
    while left > 0 {
        screen.set_scrollback(left);
        let take = left.min(rows.get().into());
        lines.extend(screen.rows(0, cols.get()).take(take));
        left -= take;
    }
    screen.set_scrollback(0);
    lines.extend(screen.rows(0, cols.get()));
    screen.set_scrollback(at);
    lines.join("\n").trim_matches('\n').into()
}
impl Drop for Terminal {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            // Closing a controlling shell also hangs up its foreground process group.
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

pub fn forge(cwd: &Path, action: &str) -> Result<String> {
    let args: &[&str] = match action {
        "GitHub PR" => &["gh", "pr", "list", "--limit", "15"],
        "Actions" => &["gh", "run", "list", "--limit", "15"],
        "GitLab MR" => &["glab", "mr", "list", "--per-page", "15"],
        "Pipelines" => &["glab", "ci", "list", "--per-page", "15"],
        _ => anyhow::bail!(t!("Choose a source", "Chọn nguồn")),
    };
    let out = crate::process::output(
        crate::platform::command(args[0])
            .args(&args[1..])
            .current_dir(cwd)
            .env("NO_COLOR", "1")
            .env("GH_PROMPT_DISABLED", "1")
            .env("GIT_TERMINAL_PROMPT", "0"),
        20,
    )?;
    let view = |data: &[u8]| {
        crate::context::redact(&String::from_utf8_lossy(&data[..data.len().min(65536)]))
    };
    ensure!(
        out.status.success(),
        tf!(
            "Check {} and sign in to the CLI · {}",
            "Kiểm tra {} và đăng nhập CLI · {}",
            args[0],
            view(&out.stderr)
        )
    );
    Ok(view(&out.stdout))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_and_cursor_addressing_become_plain_text() {
        let mut parser = blank((ROWS, COLS));
        for n in 1..=100 {
            parser.process(format!("{n}\r\n").as_bytes());
        }
        let all: Vec<_> = (1..=100).map(|n| n.to_string()).collect();
        assert_eq!(text(parser.screen_mut()), all.join("\n"));

        let mut parser = blank((ROWS, COLS));
        parser.process(
            b"\x1b[?25l\x1b[31ma\x1b[m\x1b[3;1HMode\x1b[41X\r\nPS>\x1b[1C\x1b]0;title\x07x",
        );
        assert_eq!(text(parser.screen_mut()), "a\n\nMode\nPS> x");
        parser.process(b"\x1b[6n\x1b[c");
        assert_eq!(parser.callbacks().0, b"\x1b[4;6R\x1b[?6c");
    }

    #[test]
    fn keys_become_terminal_sequences() {
        use egui::{Key, Modifiers as M};
        for (key, modifiers, application, bytes) in [
            (Key::ArrowUp, M::NONE, false, "\x1b[A"),
            (Key::ArrowUp, M::NONE, true, "\x1bOA"),
            (Key::ArrowLeft, M::CTRL, true, "\x1b[1;5D"),
            (Key::Delete, M::NONE, false, "\x1b[3~"),
            (Key::C, M::CTRL, false, "\x03"),
            (Key::Enter, M::NONE, false, "\r"),
            (Key::Enter, M::SHIFT, false, "\x1b\r"),
            (Key::Tab, M::SHIFT, false, "\x1b[Z"),
        ] {
            let sent = encode(key, modifiers, application);
            assert_eq!(sent.as_deref(), Some(bytes.as_bytes()), "{key:?}");
        }
        // Typed text comes as its own event.
        assert_eq!(encode(Key::A, M::NONE, false), None);
        assert_eq!(encode(Key::Q, M::CTRL | M::ALT, false), None);
    }

    #[cfg(windows)]
    #[test]
    fn powershell_runs_commands_clears_and_stops() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut shell = Terminal::start(dir.path(), "", &egui::Context::default())?;
        let wait = |shell: &mut Terminal, done: &dyn Fn(&str) -> bool| {
            let now = std::time::Instant::now();
            loop {
                let exited = shell.drain();
                let text = shell.text();
                if done(text.trim_end()) {
                    return;
                }
                assert!(!exited && now.elapsed() < Duration::from_secs(30), "{text}");
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        wait(&mut shell, &|s| s.starts_with("PS ") && s.ends_with('>'));
        shell.send(b"echo $(111+222) 'Ti\xe1\xba\xbfng Vi\xe1\xbb\x87t'\r".to_vec())?;
        wait(&mut shell, &|s| s.contains("\n333\nTiếng Việt\nPS "));
        shell.send(b"ping -n 60 127.0.0.1\r".to_vec())?;
        wait(&mut shell, &|s| s.contains("TTL="));
        shell.send(vec![3])?;
        wait(&mut shell, &|s| s.ends_with('>'));
        shell.resize(24, 120);
        shell.send(b"[Console]::WindowWidth\r".to_vec())?;
        wait(&mut shell, &|s| s.contains("\n120\nPS "));
        shell.send(b"cls\r".to_vec())?;
        wait(&mut shell, &|s| s.lines().count() == 1 && s.ends_with('>'));
        shell.send(b"exit\r".to_vec())?;
        let now = std::time::Instant::now();
        while !shell.drain() {
            assert!(now.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    }
}
