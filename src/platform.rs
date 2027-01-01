#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
#[cfg(windows)]
use std::os::windows::{
    fs::{MetadataExt, OpenOptionsExt},
    process::CommandExt,
};
use std::{
    env,
    fs::{File, OpenOptions},
    io,
    path::{Path, PathBuf},
    process::Command,
};
#[cfg(windows)]
use windows_sys::Win32::{
    Storage::FileSystem::{FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT},
    System::Threading::CREATE_NO_WINDOW,
};

// Keep paths usable by Git and CLI tools that do not accept verbatim Windows paths.
#[cfg(windows)]
pub(crate) use dunce::canonicalize;
#[cfg(unix)]
pub(crate) use std::fs::canonicalize;

pub fn data_dir() -> PathBuf {
    let home = env::home_dir().unwrap_or_default();
    #[cfg(windows)]
    return env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .unwrap_or_else(|| home.join("AppData/Local"))
        .join("NyxOS");
    #[cfg(target_os = "macos")]
    return home.join("Library/Application Support/NyxOS");
    #[cfg(not(any(windows, target_os = "macos")))]
    env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .unwrap_or_else(|| home.join(".local/share"))
        .join("nyxos-rust")
}

pub fn is_link(path: &Path) -> bool {
    #[cfg(unix)]
    return path.is_symlink();
    #[cfg(windows)]
    return path
        .symlink_metadata()
        .is_ok_and(|meta| meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0);
}

pub fn open_file(path: &Path, lock: bool) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(!lock).write(lock).create(lock).truncate(false);
    #[cfg(unix)]
    options
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    #[cfg(windows)]
    options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    let file = options.open(path)?;
    let metadata = file.metadata()?;
    #[cfg(windows)]
    if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(io::Error::other(t!(
            "Redirecting links are not opened",
            "Không mở liên kết chuyển hướng"
        )));
    }
    if !metadata.is_file() {
        return Err(io::Error::other(t!(
            "Choose a regular file",
            "Cần chọn tệp thông thường"
        )));
    }
    Ok(file)
}

pub fn executable(path: &Path) -> bool {
    #[cfg(unix)]
    return path
        .metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
    #[cfg(windows)]
    return path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
        && path.is_file();
}

fn search_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<_> = env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter(|dir| dir.is_absolute())
        .collect();
    if let Some(home) = env::home_dir() {
        dirs.extend([home.join(".local/bin"), home.join(".cargo/bin")]);
    }
    // Finder launches apps without the user's interactive shell initialization.
    #[cfg(target_os = "macos")]
    dirs.extend([
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
    ]);
    dirs
}

pub fn tool(name: &str) -> PathBuf {
    let file = format!("{name}{}", env::consts::EXE_SUFFIX);
    search_dirs()
        .into_iter()
        .map(|dir| dir.join(&file))
        .find(|p| executable(p))
        .unwrap_or_else(|| file.into())
}

/// The full path of an installed command, including npm wrappers.
pub fn script(name: &str) -> Option<PathBuf> {
    // PowerShell blocks `.ps1` wrappers by default, so name the `.cmd` one.
    let names = if cfg!(windows) {
        vec![format!("{name}.exe"), format!("{name}.cmd")]
    } else {
        vec![name.to_owned()]
    };
    let dirs = search_dirs();
    names
        .iter()
        .find_map(|file| dirs.iter().map(|dir| dir.join(file)).find(|p| p.is_file()))
}

pub fn command(name: &str) -> Command {
    let mut cmd = Command::new(tool(name));
    configure(&mut cmd);
    cmd
}

/// Editors such as VS Code put only a `.cmd` launcher on PATH on Windows.
pub fn editor(name: &str) -> Command {
    let mut cmd = Command::new(script(name).unwrap_or_else(|| tool(name)));
    configure(&mut cmd);
    cmd
}

pub fn configure(_cmd: &mut Command) {
    #[cfg(windows)]
    _cmd.creation_flags(CREATE_NO_WINDOW);
    #[cfg(target_os = "macos")]
    if let Ok(path) = env::join_paths(search_dirs()) {
        _cmd.env("PATH", path);
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn cmd_launchers_receive_paths_with_spaces() {
        let temp = tempfile::tempdir().unwrap();
        let launcher = temp.path().join("my editor.cmd");
        std::fs::write(&launcher, "@echo off\r\necho %*\r\n").unwrap();
        let out = editor(launcher.with_extension("").to_str().unwrap())
            .args(["--goto", r"C:\dự án\a & b.rs:3"])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains(r#"a & b.rs:3""#), "{text}");
    }
}
