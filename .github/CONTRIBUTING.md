# Contributing to NyxOS Rust

You can write in English or Vietnamese. Open an [issue](https://github.com/30MUNH/nyxos-rust/issues) to report a bug or describe a need. If a bug could expose data or exceed permissions, use the [private security channel](SECURITY.md).

## Getting started

You need Git, a system linker and stable Rust with rustfmt and Clippy. The desktop app needs OpenGL 3.3. [Setup guide](../SETUP.md)

To try the first-run flow, point `NYX_DATA_DIR` at a separate empty folder. Choose **Tự thiết lập** (Set up manually) to work with sample data. Use a test account and folder when you need to send real requests.

| Component | Location |
| --- | --- |
| Interface, setup and agent suggestions | [src/ui](../src/ui) |
| 3D office shared by desktop and WebGL | [src/office](../src/office) |
| Sessions, coordination and data | [engine.rs](../src/engine.rs) · [flows.rs](../src/flows.rs) · [store.rs](../src/store.rs) |
| CLIs and adapters | [protocol.rs](../src/protocol.rs) · [SDK](../sdk/adapter.rs) · [example](../examples/nyx_local.rs) |

## Pull requests

1. Branch from `main` and keep to one change. Link an issue if there is one.
2. Describe how to reproduce the problem and the behavior you want. For interface changes, attach before and after screenshots with sample data. For performance changes, give the test conditions and results.
3. Run the relevant checks below, and state the results and anything you did not test. Review the diff to remove chat history, personal paths, keys and internal configuration.

## Build and test

Run these from the project root.

```bash
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
rustup target add wasm32-unknown-unknown
cargo check --locked --lib --target wasm32-unknown-unknown
cargo build --locked --release --bin nyxos-rust --example nyx_local
```

`tests/roadmap.rs` only covers Unix, so it runs no tests on Windows.

Tests use temporary folders, sample history and simulated CLI processes. Add `--offline` once Cargo has cached the dependencies.

To compare with a CLI directly, use [scripts/bench.py](../docs/BENCHMARKS.md#reproduce). For a quick measurement with a real Codex, `./target/release/nyxos-rust --probe` sends two requests and prints JSON. `--models` lists the Codex models.

## Desktop packages

Run [scripts/package.py](../scripts/package.py) with Python 3.9 or later on the operating system you are building for.

| Build machine | Command |
| --- | --- |
| Windows x64, Rust MSVC | `py -3 scripts/package.py` |
| macOS with Xcode Command Line Tools | `rustup target add aarch64-apple-darwin x86_64-apple-darwin`, then `python3 scripts/package.py` |
| Linux x64 | `python3 scripts/package.py` |

The package in `target/dist/` contains only the binary, sample adapter, guide, licenses and required assets. The script runs `--metrics` twice on a temporary profile to check that it can be created and reopened. On macOS it also checks both architectures with `lipo` and verifies the ad-hoc signature. A public macOS release needs Developer ID signing and notarization before Gatekeeper can verify the developer. [Apple documentation](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution)

On GitHub, choose **Actions → Desktop packages → Run workflow**, then download the files from **Artifacts** when the jobs finish. Test packages are kept for 14 days. Pushing a `v*` tag also creates a draft release with `SHA256SUMS`, so it can be checked before publishing. [Workflow configuration](workflows/desktop.yml)

Before a release, test on a real machine: open the window, enter the 3D office, create a session in a path containing spaces, try the terminal, send a request through a signed-in CLI, stop it and reopen the session.

## WebGL

To build the WebGL viewer, install the `wasm32-unknown-unknown` target and the `wasm-bindgen-cli` version that matches `wasm-bindgen` in `Cargo.lock`.

```bash
cargo build --release --locked --lib --target wasm32-unknown-unknown
wasm-bindgen --target web --out-dir target/web target/wasm32-unknown-unknown/release/nyxos_rust.wasm
cp office.html target/web/index.html
install -Dm644 assets/nyxos.png target/web/assets/nyxos.png
```
