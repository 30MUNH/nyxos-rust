# Changelog

## Unreleased

- The benchmark rejects `--trials` below 1, stops before a follow-up when the session ID is missing, and asks for Python 3.10 or later.
- The packaging check fails if the restarted app does not replace its metrics export.

## 0.1.3

- **Open IDE** works on Windows when the editor is only on PATH as a `.cmd` launcher, as VS Code is by default.
- File suggestions in a folder outside Git leave out `node_modules` and nested hidden folders on Windows.
- **Close** from the taskbar works while the window is minimized.
- The benchmark stops if a result is missing instead of pairing timings from different trials.
- The interface uses egui and eframe 0.38. Button text and some fields are slightly larger.

## 0.1.2

- Agents that speak the Agent Client Protocol join chats, the 3D office, teams and workflows, with approvals in NyxOS. **AI connections** offers a one-click entry for each of 23 known CLIs it finds, such as Gemini, Copilot, Cursor, OpenCode, Grok, Qwen Code and Goose. You can add others by hand.
- The terminal recognizes 46 agent CLIs instead of 12.
- **Commit and pull request** in the diff panel. NyxOS can run your test itself, commit exactly the diff you reviewed on a new branch, push it and open a prefilled GitHub or GitLab page. The description says whether the test passed on that code.
- The terminal runs full-screen programs such as `vim`, with colors, history and direct typing. It also starts agent CLIs found on your machine, such as Claude Code, Codex and Copilot, without an adapter.
- Workflows recognize the required test when Codex runs it through PowerShell, and when the command contains quotes.

## 0.1.1

- The built-in terminal works on Windows. PowerShell no longer stops before its first prompt, Ctrl+C stops the running command, and `cls` or **Clear screen** clears the output.

## 0.1.0

First public version.

- A 3D office, chat, multiple agents, Git worktrees, workflows, limits and costs for Codex CLI, Claude Code, OpenAI-compatible APIs and JSONL adapters.
- A first-run setup screen whose main button follows the CLIs found on the machine.
- An interface in English (default) and Vietnamese, with a switch on the first-run screen and in Settings.
- Windows finds Claude Code when it is installed through npm.
- Reproducible benchmarks against the CLIs in `scripts/bench.py`. [Results](docs/BENCHMARKS.md)

Known Windows problems are listed in [docs/START.md](docs/START.md#platform-support-and-known-issues).
