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
                rows: 32,
                cols: 96,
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
            let writer = pair.master.take_writer()?;
            let child = pair.slave.spawn_command(cmd)?;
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
                ws_row: 32,
                ws_col: 96,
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
            self.screen
                .push_str(&String::from_utf8_lossy(&buf).replace('\r', ""));
            if self.screen.len() > 65536 {
                let start = self.screen.ceil_char_boundary(self.screen.len() - 65536);
                self.screen.drain(..start);
            }
        }
        self.child.try_wait().ok().flatten().is_some()
    }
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
