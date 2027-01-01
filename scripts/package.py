"""Build and verify a desktop archive on its native OS. Python is a build tool only."""
import json
import os
from pathlib import Path
import platform
import plistlib
import shutil
import subprocess
import tarfile
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / "target" / "desktop"
DIST = ROOT / "target" / "dist"
MAC_TARGETS = ("aarch64-apple-darwin", "x86_64-apple-darwin")
MAC_MIN = "12.0"


def run(*args, **kwargs):
    subprocess.run(args, cwd=ROOT, check=True, **kwargs)


def build(system):
    env = os.environ.copy()
    args = ["cargo", "build", "--locked", "--release", "--features", "packaged",
            "--target-dir", TARGET, "--bin", "nyxos-rust", "--example", "nyx_local"]
    if system == "Darwin":
        env["MACOSX_DEPLOYMENT_TARGET"] = MAC_MIN
        for triple in MAC_TARGETS:
            args.extend(["--target", triple])
    elif system == "Windows":
        env.setdefault("CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS", "-C target-feature=+crt-static")
    run(*args, env=env)


def mac_icon(path, scratch):
    icons = scratch / "NyxOS.iconset"
    icons.mkdir()
    for size in (16, 32, 128, 256, 512):
        for scale in (1, 2):
            px = str(size * scale)
            suffix = "@2x" if scale == 2 else ""
            name = f"icon_{size}x{size}{suffix}.png"
            run("sips", "-z", px, px, "assets/nyxos-app-icon.png", "--out", icons / name,
                stdout=subprocess.DEVNULL)
    run("iconutil", "-c", "icns", icons, "-o", path)


def mac_app(folder, scratch):
    app = folder / "NyxOS.app"
    contents = app / "Contents"
    for name in ("MacOS", "Helpers", "Resources"):
        (contents / name).mkdir(parents=True)
    exe = contents / "MacOS" / "NyxOS"
    helper = contents / "Helpers" / "nyx_local"
    for src, dest in (("nyxos-rust", exe), ("examples/nyx_local", helper)):
        inputs = [TARGET / triple / "release" / src for triple in MAC_TARGETS]
        run("lipo", "-create", *inputs, "-output", dest)
        run("lipo", dest, "-verify_arch", "arm64", "x86_64")
        dest.chmod(0o755)

    metadata = subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"], cwd=ROOT)
    version = json.loads(metadata)["packages"][0]["version"]
    info = {
        "CFBundleIdentifier": "io.nyxos.rust", "CFBundleName": "NyxOS",
        "CFBundleDisplayName": "NyxOS", "CFBundleExecutable": "NyxOS",
        "CFBundlePackageType": "APPL", "CFBundleIconFile": "NyxOS.icns",
        "CFBundleShortVersionString": version, "CFBundleVersion": version,
        "NSHighResolutionCapable": True, "LSMinimumSystemVersion": MAC_MIN,
    }
    (contents / "Info.plist").write_bytes(plistlib.dumps(info))
    mac_icon(contents / "Resources" / "NyxOS.icns", scratch)
    run("plutil", "-lint", contents / "Info.plist")
    # Ad-hoc signatures for local tests. Public distribution needs Developer ID.
    run("codesign", "--force", "--sign", "-", helper)
    run("codesign", "--force", "--sign", "-", app)
    run("codesign", "--verify", "--strict", "--deep", app)
    return exe


def stage(system, folder, scratch, release):
    folder.mkdir()
    for filename in ("LICENSE", "assets/DejaVu-LICENSE", "assets/Geist-OFL.txt", "docs/START.md"):
        shutil.copy2(ROOT / filename, folder)
    if system == "Darwin":
        return mac_app(folder, scratch)
    suffix = ".exe" if system == "Windows" else ""
    exe = folder / ("nyxos-rust" + suffix)
    (folder / "examples").mkdir()
    for filename in (exe.name, "examples/nyx_local" + suffix):
        shutil.copy2(release / filename, folder / filename)
    if system == "Linux":
        shutil.copy2(ROOT / "io.nyxos.rust.desktop", folder)
        shutil.copy2(ROOT / "assets/nyxos.png", folder)
    return exe


def smoke(exe, scratch):
    profile = scratch / "test profile"
    env = dict(os.environ, NYX_DATA_DIR=str(profile), NYX_PRIVATE_AGENTS_DIR=str(scratch / "empty"))
    # Reopen the same profile to exercise locking and atomic replacement.
    metrics = profile / "metrics.json"
    for _ in range(2):
        run(exe, "--metrics", env=env, timeout=30)
        rows = json.loads(metrics.read_bytes())
        if rows != []:
            raise RuntimeError("Expected an empty metrics export in the temporary profile")
        # The next run must replace this, not leave the old file in place.
        metrics.write_text("[0]")


def archive(system, folder, scratch):
    if system == "Linux":
        package = scratch / "NyxOS-linux-x64.tar.gz"
        with tarfile.open(package, "w:gz") as tar:
            tar.add(folder, arcname=folder.name)
    else:
        if system == "Darwin":
            package = scratch / "NyxOS-macos-universal.zip"
            run("ditto", "-c", "-k", "--sequesterRsrc", "--keepParent", folder, package)
        else:
            package = scratch / "NyxOS-windows-x64.zip"
            with zipfile.ZipFile(package, "w", zipfile.ZIP_DEFLATED) as out:
                for path in sorted(folder.rglob("*")):
                    if path.is_file():
                        out.write(path, path.relative_to(scratch))
        with zipfile.ZipFile(package) as check:
            if check.testzip() is not None:
                raise RuntimeError("Corrupt desktop archive")
    DIST.mkdir(parents=True, exist_ok=True)
    dest = DIST / package.name
    package.replace(dest)
    print(dest)


def main():
    system = platform.system()
    if system not in ("Linux", "Windows", "Darwin"):
        raise SystemExit("Build on Linux, Windows or macOS.")
    if system != "Darwin" and platform.machine().lower() not in ("amd64", "x86_64"):
        raise SystemExit("Use an x86-64 host for this package.")
    build(system)
    with tempfile.TemporaryDirectory(dir=TARGET) as temp:
        scratch = Path(temp)
        folder = scratch / "NyxOS"
        exe = stage(system, folder, scratch, TARGET / "release")
        smoke(exe, scratch)
        archive(system, folder, scratch)


if __name__ == "__main__":
    main()
