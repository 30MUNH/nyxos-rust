use crate::{context, model::Worktree};
use anyhow::{Context, Result, ensure};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const MAX_PATCH: usize = 2 * 1024 * 1024;
fn git(cwd: &Path) -> Command {
    let mut git = crate::platform::command("git");
    git.current_dir(cwd)
        .args(["-c", "core.hooksPath=/dev/null", "-c", "color.ui=false"]);
    git
}
fn field(cwd: &Path, args: &[&str]) -> Result<String> {
    let out = git(cwd).args(args).output()?;
    ensure!(
        out.status.success(),
        t!(
            "A Git folder with at least one commit is needed",
            "Cần thư mục Git đã có commit"
        )
    );
    Ok(String::from_utf8(out.stdout)?.trim_end().to_owned())
}
pub fn check_head(cwd: &Path) -> Result<()> {
    field(cwd, &["rev-parse", "--verify", "HEAD"])?;
    Ok(())
}
pub fn isolate(source: &Path, data: &Path) -> Result<(PathBuf, Worktree)> {
    let base = field(source, &["rev-parse", "--verify", "HEAD"])?;
    let prefix = field(source, &["rev-parse", "--show-prefix"])?;
    let tmp = tempfile::Builder::new()
        .prefix("nyx-")
        .tempdir_in(data.join("scratch"))?;
    let checkout = tmp.path().join("checkout");
    let result = git(source)
        .args(["worktree", "add", "--detach"])
        .arg(&checkout)
        .arg(&base)
        .output()?;
    ensure!(
        result.status.success(),
        tf!(
            "The worktree could not be created · {}",
            "Không thể tạo worktree · {}",
            context::redact(&String::from_utf8_lossy(&result.stderr))
        )
    );
    let path = checkout.join(prefix);
    if !path.is_dir() {
        let _ = git(source)
            .args(["worktree", "remove"])
            .arg(&checkout)
            .status();
        anyhow::bail!(t!(
            "The subfolder is not in HEAD yet",
            "Thư mục con chưa có trong HEAD"
        ))
    }
    let _ = tmp.keep();
    Ok((
        path,
        Worktree {
            source: source.to_owned(),
            base,
        },
    ))
}

fn bounded(command: &mut Command, allow_diff: bool) -> Result<Vec<u8>> {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut data = Vec::new();
    let read = child
        .stdout
        .take()
        .unwrap()
        .take((MAX_PATCH + 1) as u64)
        .read_to_end(&mut data);
    let status = child.wait()?;
    read?;
    ensure!(
        data.len() <= MAX_PATCH,
        t!(
            "The changes are over 2 MiB. Open them in your IDE to see more.",
            "Thay đổi vượt 2 MiB. Mở bằng IDE để xem thêm."
        )
    );
    ensure!(
        status.success() || (allow_diff && status.code() == Some(1)),
        t!(
            "The Git changes could not be read",
            "Không đọc được thay đổi Git"
        )
    );
    Ok(data)
}
pub fn file_diff(cwd: &Path, relative: &Path) -> Result<String> {
    let mut command = git(cwd);
    command
        .args([
            "--literal-pathspecs",
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--relative",
            "HEAD",
            "--",
        ])
        .arg(relative);
    let mut data = bounded(&mut command, false)?;
    if data.is_empty()
        && !bounded(
            git(cwd)
                .args([
                    "--literal-pathspecs",
                    "ls-files",
                    "--others",
                    "--exclude-standard",
                    "--",
                ])
                .arg(relative),
            false,
        )?
        .is_empty()
    {
        data = bounded(
            git(cwd)
                .args([
                    "diff",
                    "--no-index",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--",
                    "/dev/null",
                ])
                .arg(relative),
            true,
        )?;
    }
    Ok(context::redact(&String::from_utf8(data)?))
}
pub fn diff(cwd: &Path, base: &str) -> Result<String> {
    ensure!(
        base == "HEAD" || (base.len() >= 40 && base.bytes().all(|b| b.is_ascii_hexdigit())),
        t!("The Git reference is not valid", "Mốc Git không hợp lệ")
    );
    let mut patch = bounded(
        git(cwd).args([
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--relative",
            base,
            "--",
            ".",
        ]),
        false,
    )?;
    let names = bounded(
        git(cwd).args([
            "ls-files",
            "--others",
            "--exclude-standard",
            "-z",
            "--",
            ".",
        ]),
        false,
    )?;
    for (n, raw) in names
        .split(|b| *b == 0)
        .filter(|s| !s.is_empty())
        .enumerate()
    {
        ensure!(
            n < 100,
            t!(
                "Over 100 new files. Choose a smaller folder.",
                "Quá 100 tệp mới. Hãy thu hẹp thư mục."
            )
        );
        let name = std::str::from_utf8(raw)?;
        if name.split('/').any(|part| part.starts_with(".env"))
            || name.ends_with(".pem")
            || name.ends_with(".key")
        {
            continue;
        }
        let file = cwd.join(name);
        if !file.is_file() || file.is_symlink() {
            continue;
        }
        ensure!(
            file.metadata()?.len() <= MAX_PATCH as u64,
            t!(
                "A new file is too large to show in the diff",
                "Tệp mới quá lớn để xem diff"
            )
        );
        patch.extend(bounded(
            git(cwd).args([
                "diff",
                "--no-index",
                "--no-ext-diff",
                "--no-textconv",
                "--",
                "/dev/null",
                name,
            ]),
            true,
        )?);
        ensure!(
            patch.len() <= MAX_PATCH,
            t!(
                "The diff is too large to show in the app",
                "Diff quá lớn để xem trong ứng dụng"
            )
        );
    }
    Ok(String::from_utf8(patch)?)
}

// Only an explicitly reviewed worktree diff can be applied. Re-read both the
// checkout and its base before touching the target. git apply is atomic per patch.
pub fn apply(
    cwd: &Path,
    tree: &Worktree,
    reviewed: &str,
    selected: &str,
    reverse: bool,
) -> Result<()> {
    ensure!(
        cwd != tree.source && !selected.is_empty() && reviewed.contains(selected),
        t!("No change is selected", "Chưa chọn thay đổi")
    );
    ensure!(
        field(cwd, &["rev-parse", "--show-prefix"])?.is_empty()
            && field(&tree.source, &["rev-parse", "--show-prefix"])?.is_empty(),
        t!(
            "Applying directly only works in a Git root folder",
            "Áp dụng trực tiếp chỉ hỗ trợ thư mục gốc Git"
        )
    );
    ensure!(
        field(&tree.source, &["rev-parse", "HEAD"])? == tree.base
            && field(cwd, &["rev-parse", "HEAD"])? == tree.base,
        t!(
            "HEAD has changed. Review again.",
            "HEAD đã thay đổi. Hãy duyệt lại."
        )
    );
    ensure!(
        diff(cwd, &tree.base)? == reviewed,
        t!(
            "The worktree has changed. Reload it.",
            "Worktree đã thay đổi. Hãy tải lại."
        )
    );
    ensure!(
        !selected.contains("Binary files ") && context::redact(selected) == selected,
        t!(
            "Review binary files or redacted content yourself",
            "Cần duyệt thủ công tệp nhị phân hoặc nội dung đã ẩn"
        )
    );
    let target = if reverse { cwd } else { &tree.source };
    for check in [true, false] {
        let mut cmd = git(target);
        cmd.args(["apply", "--whitespace=nowarn"]);
        if reverse {
            cmd.arg("--reverse");
        }
        if check {
            cmd.arg("--check");
        }
        let mut child = cmd.stdin(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let send = child
            .stdin
            .take()
            .context("git stdin")?
            .write_all(selected.as_bytes());
        let status = child.wait()?;
        send?;
        ensure!(
            status.success(),
            t!(
                "The patch conflicts or is already applied. Check it again.",
                "Patch xung đột hoặc đã được áp dụng. Hãy kiểm tra lại."
            )
        );
    }
    Ok(())
}
