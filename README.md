<h1 align="center">
  <img src="assets/nyxos.png" alt="" width="64" height="64" valign="middle">
  NyxOS Rust
</h1>

<p align="center">
  Watch your coding agents in a 3D office, chat with them and review their changes in one desktop app.
</p>

<p align="center">
  <a href="https://github.com/30MUNH/nyxos-rust/actions/workflows/ci.yml"><img src="https://github.com/30MUNH/nyxos-rust/actions/workflows/ci.yml/badge.svg" alt="CI status"></a>
</p>

<p align="center">
  <a href="SETUP.md"><strong>Setup and models</strong></a> ·
  <a href="docs/USAGE.md">User guide</a> ·
  <a href="docs/BENCHMARKS.md">Benchmarks</a> ·
  <a href="LICENSE">MIT</a>
</p>

![The NyxOS office with a backend agent working and a list of sample sessions](docs/images/office.png)

NyxOS works with Codex CLI, Claude Code, agents that speak the Agent Client Protocol (Gemini, Copilot, Cursor, OpenCode and others), OpenAI-compatible chat servers and your own adapters. It is written in Rust with egui and OpenGL. The interface is in **English** (default) and **Vietnamese**. Change it at the top of the first-run screen or in **Settings**.

## Install the desktop build

| Platform | Test package | Open |
| --- | --- | --- |
| Windows x64 | `NyxOS-windows-x64.zip` | `nyxos-rust.exe` |
| macOS, Intel and Apple Silicon | `NyxOS-macos-universal.zip` | `NyxOS.app` |
| Linux x64 | `NyxOS-linux-x64.tar.gz` | `./nyxos-rust` |

Look for packages under [Releases](https://github.com/30MUNH/nyxos-rust/releases), or build one on the target system. Each package includes a guide, a sample adapter and the licenses. The macOS build has an ad-hoc signature, so Gatekeeper may block it. [Open the app and connect an AI](docs/START.md) · [Build a package](.github/CONTRIBUTING.md#desktop-packages)

## Run from source

You need OpenGL 3.3, Git, a C linker and stable Rust with edition 2024 support. API connections also need `curl`. CLI connections need a CLI that is already signed in.

```bash
git clone https://github.com/30MUNH/nyxos-rust.git
cd nyxos-rust
cargo run --release --locked --bin nyxos-rust
```

On first launch, click **Use the default team** if you have Codex CLI or Claude Code. For an API, choose **Use another model**. Then press **Ctrl+Shift+O**, pick a project folder and choose **Direct** to chat with one model, or **lead** to coordinate several agents through Codex or Claude Code. [Full setup](SETUP.md)

## Benchmarks: NyxOS and the CLI on its own

Each task ran 8 times per side on Windows 11 with the same CLI, model and effort. All 96 turns returned the correct answer. Values are medians. The difference is the median of the paired runs, so it can differ from subtracting the two columns.

### Time per turn

| CLI | Task | CLI directly | Through NyxOS | Paired difference |
| --- | --- | ---: | ---: | ---: |
| Codex | First turn, read a file | 10.70 s | 10.29 s | −0.45 s |
| Codex | Follow-up | 4.81 s | **2.87 s** | **−1.86 s** |
| Codex | Run a command | 9.64 s | 9.58 s | −0.33 s |
| Claude Code | First turn, read a file | 5.29 s | 5.19 s | −0.02 s |
| Claude Code | Follow-up | **3.70 s** | 3.96 s | **+0.37 s** |
| Claude Code | Run a command | 6.25 s | 6.14 s | −0.10 s |

### Tokens, memory and CPU

| CLI | Measurement | CLI directly | Through NyxOS |
| --- | --- | ---: | ---: |
| Codex | Net tokens, first turn | 13,513 | 7,174 |
| Codex | Net tokens, follow-up | **48** | 10,927 |
| Codex | Peak memory, process tree | 587 MiB | 611 MiB |
| Codex | CPU time, two turns | 9.6 s | 7.1 s |
| Claude Code | Net tokens, first turn | 29,922 | 29,992 |
| Claude Code | Net tokens, follow-up | 10,212 | 10,245 |
| Claude Code | Peak memory, process tree | 788 MiB | 778 MiB |
| Claude Code | CPU time, two turns | 8.5 s | 8.4 s |

Net tokens are input minus cached input, plus output. The NyxOS side ran without its window. The window's own memory is in the next table.

### The app itself

| Measurement | Result |
| --- | ---: |
| Time NyxOS adds per turn, p50 / p95 | 51 ms / 55 ms |
| Start, draw the 3D office and exit | 444 ms |
| Memory when idle | 64–83 MiB |
| CPU when idle | Below what Windows can measure |
| Windows executable / zip | 13.0 MB / 5.9 MB |

- **Codex follow-ups are faster** because NyxOS keeps `codex app-server` running, while `codex exec` starts again each time. They also used far more uncached tokens in this test.
- **Claude Code follow-ups are slightly slower** through NyxOS.
- **The other differences are within normal variation** from the network and the model.

This was one Windows machine and three short tasks. The comparison used `codex exec` and `claude -p`, not the interactive terminal apps. [Method, ranges, limits and raw data](docs/BENCHMARKS.md)

## Choose your tools

| Tool | Setup |
| --- | --- |
| Codex CLI | Use the CLI default, load the model list or enter an ID. |
| Claude Code | Use the CLI default or enter a model ID your account supports. |
| Gemini, Copilot, Cursor, OpenCode, Grok, Qwen Code, Goose and 16 more | Install the CLI and sign in, then click **Add** under **Ctrl+J → AI connections**. [List and limits](docs/USAGE.md#agent-client-protocol) |
| Ollama and LM Studio | Start the server, choose **Use another model**, then **Get model list**. |
| Gemini, OpenRouter and other OpenAI-compatible APIs | Pick a template or enter the base URL, the name of the environment variable holding the key, and a chat model ID. [API guide](SETUP.md#use-another-model) |
| Your own AI program | Add it as an ACP agent or an adapter under **Ctrl+J → AI connections**. [Protocol and Rust example](docs/USAGE.md#connect-more-ai) |

Each role can use a different provider. API models only receive and return text. Reading a project, running tools and editing files need a CLI or an adapter that supports them. Work you send uses your own provider account and limits.

## Work with agents

| Goal | How |
| --- | --- |
| See what an agent is doing | Click its bubble in the office to open the steps and log. |
| Keep chat beside the office | Click **Split** and drag the divider. [Screenshot](docs/images/split.png) |
| Ship with proof | In the diff panel, **Commit and pull request** runs your test on the reviewed code, commits only that diff and adds the result to the pull request. [How it works](docs/USAGE.md#commit-and-pull-request) |
| Run any other agent CLI | **Layout → Chat + Terminal** opens a full terminal and lists the agent CLIs it finds, out of 46 it knows. |
| Read and quote code | Click a path in chat or press **Ctrl+P**, then select lines and add them to your draft. [Code viewer](docs/USAGE.md#read-code-beside-the-chat) |
| Track AI usage | **Ctrl+J → Limits and costs** shows quota, credit, budgets and cost per successful turn. [Where the numbers come from](docs/USAGE.md#limits-and-costs) |
| Run work in parallel | **Ctrl+J → Workflows** sets dependencies and keeps changes in Git worktrees for review. [Create a workflow](docs/USAGE.md#multi-agent-workflows) |
| Continue after an interruption | **Ctrl+J → Recovery** lets you check drafts and files before sending again. |

## Status

Version 0.1.2 is experimental and developed mainly on Linux. [Platform support and known issues](docs/START.md#platform-support-and-known-issues) · [Changelog](CHANGELOG.md)

## Contributing

Report bugs and suggest ideas under [Issues](https://github.com/30MUNH/nyxos-rust/issues). Report security problems privately. [Contributing and tests](.github/CONTRIBUTING.md) · [Security policy](.github/SECURITY.md)

## License

NyxOS Rust is released under the [MIT License](LICENSE), including the source, the docs and the [NyxOS logo](assets/nyxos.png). The bundled fonts have their own terms: [Geist](assets/Geist-OFL.txt) and [DejaVu Sans](assets/DejaVu-LICENSE).
