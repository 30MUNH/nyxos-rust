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

// Line-oriented PTY. User commands never enter an AI conversation.
pub struct Terminal {
    child: Child,
    #[cfg(windows)]
    _console: Box<dyn portable_pty::MasterPty + Send>,
    input: SyncSender<Vec<u8>>,
    output: Receiver<Vec<u8>>,
    parser: vt100::Parser,
    pub screen: String,
    pub line: String,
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
                    "Remove-Module PSReadLine -ErrorAction SilentlyContinue",
                ]);
                cmd
            } else {
                let mut cmd = CommandBuilder::new(crate::platform::tool("ssh"));
                cmd.args(SSH_ARGS);
                cmd.arg(target);
                cmd
            };
            cmd.cwd(cwd);
            cmd.env("TERM", "dumb");
            cmd.env("NO_COLOR", "1");
            let reader = pair.master.try_clone_reader()?;
            let mut writer = pair.master.take_writer()?;
            // Children inherit "ignore Ctrl+C", which some launchers turn on.
            // SAFETY: no handler is passed. This only resets that flag.
            unsafe { windows_sys::Win32::System::Console::SetConsoleCtrlHandler(None, 0) };
            let child = pair.slave.spawn_command(cmd)?;
            // portable-pty asks ConPTY to inherit the cursor. ConPTY then holds
            // all output until the terminal reports where its cursor is.
            writer.write_all(b"\x1b[1;1R")?;
            (child, reader, writer, pair.master)
        };
        #[cfg(unix)]
        let (child, mut reader, master) = {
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
                .env("TERM", "dumb")
                .env("NO_COLOR", "1")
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
            (command.spawn()?, reader, master)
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
            #[cfg(windows)]
            _console: console,
            input: writer,
            output,
            parser: blank(),
            screen: String::new(),
            line: String::new(),
            target: target.into(),
        })
    }
    pub fn send_line(&self) -> Result<()> {
        let enter = if cfg!(windows) { '\r' } else { '\n' };
        self.send(format!("{}{enter}", self.line).into_bytes())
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
    /// Keeps the prompt and the cursor, which ConPTY addresses by row.
    pub fn clear(&mut self) {
        let screen = self.parser.screen();
        let (row, col) = screen.cursor_position();
        let line = screen.rows(0, COLS).nth(row.into()).unwrap_or_default();
        self.parser = blank();
        let (row, col) = (row + 1, col + 1);
        self.show(format!("\x1b[{row};1H{line}\x1b[{row};{col}H").as_bytes());
    }
    fn show(&mut self, bytes: &[u8]) {
        // `cls` and `clear` also erase the history. vt100 keeps it.
        const ERASE: &[u8] = b"\x1b[3J";
        let bytes = match bytes.windows(ERASE.len()).rposition(|w| w == ERASE) {
            Some(at) => {
                self.parser = blank();
                &bytes[at + ERASE.len()..]
            }
            None => bytes,
        };
        self.parser.process(bytes);
        self.screen = text(&mut self.parser);
    }
}

fn blank() -> vt100::Parser {
    let size = |n| std::num::NonZero::new(n).expect("the terminal has a size");
    vt100::Parser::new(size(ROWS), size(COLS), HISTORY)
}

/// History and visible rows without the empty lines around them.
fn text(parser: &mut vt100::Parser) -> String {
    let screen = parser.screen_mut();
    screen.set_scrollback(usize::MAX);
    let mut left = screen.scrollback();
    let mut lines: Vec<String> = Vec::new();
    while left > 0 {
        screen.set_scrollback(left);
        let take = left.min(ROWS.into());
        lines.extend(screen.rows(0, COLS).take(take));
        left -= take;
    }
    screen.set_scrollback(0);
    lines.extend(screen.rows(0, COLS));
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
        let mut parser = blank();
        for n in 1..=100 {
            parser.process(format!("{n}\r\n").as_bytes());
        }
        let all: Vec<_> = (1..=100).map(|n| n.to_string()).collect();
        assert_eq!(text(&mut parser), all.join("\n"));

        let mut parser = blank();
        parser.process(
            b"\x1b[?25l\x1b[31ma\x1b[m\x1b[3;1HMode\x1b[41X\r\nPS>\x1b[1C\x1b]0;title\x07x",
        );
        assert_eq!(text(&mut parser), "a\n\nMode\nPS> x");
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
                if done(shell.screen.trim_end()) {
                    return;
                }
                assert!(
                    !exited && now.elapsed() < Duration::from_secs(30),
                    "{}",
                    shell.screen
                );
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
        shell.clear();
        assert_eq!(shell.screen.lines().count(), 1);
        shell.send(b"echo again\r".to_vec())?;
        wait(&mut shell, &|s| {
            s.starts_with("PS ") && s.contains("> echo again\nagain\nPS ")
        });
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
