# Benchmarks

NyxOS compared with calling the same CLI directly, using the same model and effort. The raw rows are in [benchmarks/](benchmarks) and the script is [scripts/bench.py](../scripts/bench.py). Tables show the median, with the minimum and maximum in brackets.

**Host:** Windows 11 x64 (build 26300), 20 logical CPUs, 16 GB RAM, RTX 3050 Ti Laptop. **Date:** 2026-12-30.

## Summary

- On first turns and command turns, NyxOS and the CLI took about the same time. The differences are within network and model variation.
- Codex follow-ups were about 1.9 seconds faster through NyxOS. It keeps `codex app-server` running between turns, while `codex exec` starts again each time.
- Those same follow-ups used far more uncached tokens: a median of 10,927 compared with 48.
- NyxOS did not make Claude Code faster. Follow-ups were about 0.4 seconds slower in the paired median.
- NyxOS's own processing adds about 51 ms per turn.

## Real CLIs

There were 8 rounds and 96 turns, and every answer was correct. `read` reads a file containing a random code. `follow-up` asks for that code again in the same session. `command` runs `git hash-object` and returns its exact output.

### Codex CLI 0.171.0 · `gpt-6.1-sol` · effort `low`

| Task | Direct (ms) | NyxOS (ms) | Paired difference (ms) | Net tokens, direct | Net tokens, NyxOS |
| --- | --- | --- | --- | --- | --- |
| read | 10,704 (9,876–12,883) | 10,291 (9,122–11,613) | −450 (−3,241 to 809) | 13,513 | 7,174 |
| follow-up | 4,815 (4,156–5,927) | 2,874 (2,262–4,826) | −1,862 (−2,520 to 428) | 48 | 10,927 |
| command | 9,639 (8,584–12,379) | 9,580 (8,229–11,100) | −326 (−3,309 to 1,452) | 10,037 | 7,214 |

### Claude Code 2.1.197 · `claude-sonnet-5` · effort `low`

| Task | Direct (ms) | NyxOS (ms) | Paired difference (ms) | Net tokens, direct | Net tokens, NyxOS |
| --- | --- | --- | --- | --- | --- |
| read | 5,285 (4,709–6,172) | 5,193 (4,848–6,318) | −18 (−1,164 to 1,169) | 29,922 | 29,992 |
| follow-up | 3,698 (3,423–3,950) | 3,956 (3,542–4,977) | +371 (−169 to 1,554) | 10,212 | 10,245 |
| command | 6,245 (5,698–9,160) | 6,140 (5,633–7,778) | −97 (−3,154 to 873) | 29,997 | 29,979 |

### Memory and CPU for a read and a follow-up

| CLI | Peak memory, direct (MiB) | Peak memory, NyxOS (MiB) | CPU, direct (ms) | CPU, NyxOS (ms) |
| --- | --- | --- | --- | --- |
| Codex | 587 | 611 | 9,625 | 7,109 |
| Claude Code | 788 | 778 | 8,508 | 8,399 |

Memory is the summed RSS of the whole process tree, so shared libraries are counted more than once. The NyxOS side runs the engine without a window. When you use the app, add the window's memory from the desktop table below.

## Engine overhead

A sample adapter answers immediately, with no network or model. There are 200 pairs. Each NyxOS turn creates a session, starts the adapter, handles its events and saves the history.

| | p50 (ms) | p95 (ms) |
| --- | --- | --- |
| Adapter directly | 6.9 | 7.7 |
| Through NyxOS | 58.3 | 62.1 |
| Added | 51.4 | 54.8 |

## Desktop app

| Measurement | Result |
| --- | --- |
| Start, draw the 3D office, save an image and exit (10 runs) | 444 ms (403–866, first run slowest) |
| Idle on the setup screen, 20 seconds | 0.0% of one CPU core · 64 MiB RSS |
| Idle in Chat, 12 seconds ¹ | 0.0% · 70 MiB |
| Idle in the 3D office with no agent running, 12 seconds ¹ | 0.0% · 83 MiB |
| Executable | 13.0 MB |
| Windows `.zip` ¹ | 5.9 MB |

¹ Measured by hand, outside the script. Windows records CPU time in steps of about 16 ms, so 0.0% means below what could be measured, not zero.

## Method and limits

- Both sides use the same CLI executable and user configuration, including installed plugins. Each run gets a new project folder. The side that runs first alternates.
- Direct time starts when `codex exec` or `claude -p` launches. NyxOS time starts when a message is sent in an app that is already open. The CLIs' interactive terminal apps also keep a process running, and they were not compared.
- Net tokens are input minus cached input, plus output. This depends on the provider's cache and varies widely between runs. Do not estimate cost from a single run.
- Codex and Claude were measured at the same time on one machine, so they may have slightly affected each other's CPU results.
- Eight rounds only reveal large differences. The tasks are short and say nothing about long coding work or answer quality.
- Only one Windows machine was measured. This script has not produced Linux or macOS results yet.

## Reproduce

You need Python 3.10 or later, `psutil`, Git and a CLI that is signed in. The last two commands use your provider quota.

```bash
pip install psutil
cargo build --release --locked --bin nyxos-rust --example bench
python scripts/bench.py overhead --out overhead.json
python scripts/bench.py app --out app.json
python scripts/bench.py codex --cli /path/to/codex --model MODEL --trials 8 --out codex.json
python scripts/bench.py claude --cli /path/to/claude --model MODEL --trials 8 --out claude.json
```

The results contain no machine name, account, path or answer text.
