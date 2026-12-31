# Changelog

## Unreleased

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
