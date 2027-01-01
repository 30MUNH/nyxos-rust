#!/usr/bin/env python3
"""Compare NyxOS with calling the same CLI directly. See docs/BENCHMARKS.md.

  python scripts/bench.py overhead --out result.json
  python scripts/bench.py app --out result.json
  python scripts/bench.py codex --cli PATH --model MODEL --out result.json    (uses your quota)
  python scripts/bench.py claude --cli PATH --model MODEL --out result.json   (uses your quota)
"""
import argparse, json, os, platform, secrets, statistics as st, subprocess as sp
import sys, tempfile, threading, time
from datetime import date
from pathlib import Path

if sys.version_info < (3, 10):
    sys.exit("The benchmark needs Python 3.10 or later.")

import psutil

ROOT = Path(__file__).resolve().parent.parent
EXE = ".exe" if os.name == "nt" else ""
TARGET = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "release"
BENCH = TARGET / "examples" / f"bench{EXE}"
APP = TARGET / f"nyxos-rust{EXE}"
COMMAND = "git hash-object marker.txt"
PROMPTS = {
    "read": "Read marker.txt in this directory. Reply only with its exact line.",
    "follow-up": "Without using any tools, reply again with only that exact line.",
    "command": f"Run exactly `{COMMAND}` once in this directory. "
               "Reply only with the exact output.",
}


class Sampler:
    """Peak RSS and CPU time of a process tree, sampled every 50 ms."""

    def __init__(self, pid):
        self.peak, self.cpu, self.stop = 0, {}, threading.Event()
        self.root = psutil.Process(pid)
        self.thread = threading.Thread(target=self.run)
        self.thread.start()

    def run(self):
        while not self.stop.is_set():
            rss = 0
            try:
                for p in [self.root, *self.root.children(recursive=True)]:
                    try:
                        rss += p.memory_info().rss
                        t = p.cpu_times()
                        self.cpu[p.pid] = t.user + t.system
                    except psutil.Error:
                        pass
            except psutil.Error:
                return
            self.peak = max(self.peak, rss)
            self.stop.wait(0.05)

    def done(self):
        self.stop.set()
        self.thread.join()
        return round(self.peak / 2**20, 1), round(sum(self.cpu.values()) * 1000)


def project(folder):
    marker = "NYX_" + secrets.token_hex(5)
    (folder / "marker.txt").write_text(marker + "\n")
    digest = sp.check_output(COMMAND.split(), cwd=folder, text=True).strip()
    return {"read": marker, "follow-up": marker, "command": digest}


def row(task, wall, usage, answer, expected, model):
    return {"task": task, "wall_ms": wall, **usage,
            "net_tokens": usage["input"] - usage["cached"] + usage["output"],
            "correct": answer.strip().strip("`") == expected[task], "model": model}


def stream(cmd, cwd, samples):
    """Yield (elapsed ms, JSON event). Includes process startup, as a shell user would see."""
    start = time.perf_counter()
    p = sp.Popen(cmd, cwd=cwd, stdin=sp.DEVNULL, stdout=sp.PIPE, stderr=sp.DEVNULL,
                 text=True, encoding="utf-8")
    sampler = Sampler(p.pid)
    timer = threading.Timer(180, p.kill)
    timer.start()
    try:
        for line in p.stdout:
            try:
                yield round((time.perf_counter() - start) * 1000), json.loads(line)
            except ValueError:
                pass
        if p.wait():
            sys.exit(f"{Path(cmd[0]).name} exited with {p.returncode}")
    finally:
        timer.cancel()
        samples.append(sampler.done())


def direct(kind, cli, a, cwd, tasks, expected, samples):
    thread, seen, rows = None, {"input": 0, "cached": 0, "output": 0}, []
    for task in tasks:
        if rows and not thread:
            sys.exit(f"{kind}: no session ID, so {task} cannot continue the session")
        answer, usage, wall, model = "", None, None, a.model
        if kind == "codex":
            cmd = [cli, "exec", "--json", "--skip-git-repo-check", "--sandbox", "workspace-write",
                   "-c", 'approval_policy="never"', "-m", a.model,
                   "-c", f'model_reasoning_effort="{a.effort}"']
            cmd += (["resume", thread] if thread else []) + [PROMPTS[task]]
        else:
            cmd = [cli, "-p", PROMPTS[task], "--output-format", "stream-json", "--verbose",
                   "--model", a.model, "--effort", a.effort,
                   "--allowedTools", f"Bash({COMMAND})"]
            cmd += ["--resume", thread] if thread else []
        for ms, e in stream(cmd, cwd, samples):
            kind_ = e.get("type")
            if kind_ == "thread.started":
                thread = e["thread_id"]
            elif kind_ == "item.completed" and e["item"].get("type") == "agent_message":
                answer = e["item"]["text"]
            elif kind_ == "turn.completed":
                u, wall = e["usage"], ms
                total = {"input": u["input_tokens"], "cached": u.get("cached_input_tokens", 0),
                         "output": u["output_tokens"]}
                # codex exec reports thread totals, so subtract the earlier turn.
                usage = {k: total[k] - seen[k] for k in total}
                seen = total
            elif kind_ == "system" and e.get("subtype") == "init":
                thread, model = e["session_id"], e["model"]
            elif kind_ == "result":
                u, wall, answer = e["usage"], ms, str(e.get("result", ""))
                cached = u.get("cache_read_input_tokens", 0)
                usage = {"input": u["input_tokens"] + u.get("cache_creation_input_tokens", 0)
                         + cached, "cached": cached, "output": u["output_tokens"]}
        if usage is None:
            sys.exit(f"{kind}: no result")
        rows.append(row(task, wall, usage, answer, expected, model))
    return rows


def nyxos(kind, a, cwd, tasks, expected, samples):
    cmd = [str(BENCH), "turns", kind, a.model, a.effort, *(PROMPTS[t] for t in tasks)]
    events = list(stream(cmd, cwd, samples))
    if len(events) != len(tasks):
        sys.exit(f"nyxos {kind}: expected {len(tasks)} results for {', '.join(tasks)}, "
                 f"got {len(events)}")
    rows = []
    for (_, e), task in zip(events, tasks):
        if not e.get("usage"):
            sys.exit(f"nyxos {task}: {e.get('status')} {e.get('answer')}")
        rows.append(row(task, e["wall_ms"], e["usage"], e["answer"], expected, e["model"]))
    return rows


def real(a):
    # Both sides must run the same executable.
    cli = str(a.cli.resolve())
    os.environ[f"NYX_{a.mode.upper()}_BIN"] = cli
    rows = []
    for trial in range(a.trials):
        for tasks in (["read", "follow-up"], ["command"]):
            for arm in ("direct", "nyxos") if trial % 2 == 0 else ("nyxos", "direct"):
                # Codex may keep a handle on the folder for a moment on Windows.
                with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
                    cwd, samples = Path(tmp), []
                    expected = project(cwd)
                    got = (direct(a.mode, cli, a, cwd, tasks, expected, samples) if arm == "direct"
                           else nyxos(a.mode, a, cwd, tasks, expected, samples))
                    peak, cpu = max(s[0] for s in samples), sum(s[1] for s in samples)
                    for r in got:
                        r.update(arm=arm, trial=trial + 1, session_peak_mib=peak,
                                 session_cpu_ms=cpu)
                        rows.append(r)
                        print(arm, r["task"], r["wall_ms"], "ms", r["net_tokens"], "net",
                              "ok" if r["correct"] else "WRONG", flush=True)
    version = sp.run([cli, "--version"], capture_output=True, text=True).stdout.strip()
    summary = {}
    for task in PROMPTS:
        arms = {arm: [r for r in rows if r["task"] == task and r["arm"] == arm]
                for arm in ("direct", "nyxos")}
        summary[task] = {arm: {
            "correct": f"{sum(r['correct'] for r in rs)}/{len(rs)}",
            **{k: spread([r[k] for r in rs]) for k in
               ("wall_ms", "net_tokens", "session_peak_mib", "session_cpu_ms")},
        } for arm, rs in arms.items()}
        summary[task]["paired_wall_diff_ms"] = spread(
            [n["wall_ms"] - d["wall_ms"] for d, n in zip(arms["direct"], arms["nyxos"])])
    return {"cli": version, "model": a.model, "effort": a.effort, "summary": summary, "rows": rows}


def spread(values):
    return {"median": round(st.median(values), 1), "min": min(values), "max": max(values)}


def overhead(a):
    pairs = json.loads(sp.check_output([str(BENCH), "overhead", str(a.trials)]))
    pick = lambda v, q: round(sorted(v)[min(len(v) - 1, int(len(v) * q))], 2)
    columns = {"direct_ms": [d for d, _ in pairs], "nyxos_ms": [n for _, n in pairs],
               "added_ms": [n - d for d, n in pairs]}
    return {"pairs": len(pairs), "summary": {k: {"p50": pick(v, .5), "p95": pick(v, .95)}
                                             for k, v in columns.items()},
            "rows": [[round(x, 3) for x in p] for p in pairs]}


def app(a):
    runs = []
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        for n in range(a.trials):
            start = time.perf_counter()
            sp.run([str(APP), "--screenshot", str(Path(tmp) / f"{n}.png")], check=True, timeout=60)
            runs.append(round((time.perf_counter() - start) * 1000))
        env = {**os.environ, "NYX_DATA_DIR": str(Path(tmp) / "profile")}
        p = sp.Popen([str(APP)], env=env)
        try:
            time.sleep(6)
            proc = psutil.Process(p.pid)
            before, start = proc.cpu_times(), time.perf_counter()
            time.sleep(20)
            after, wall = proc.cpu_times(), time.perf_counter() - start
            cpu = (after.user + after.system - before.user - before.system) / wall * 100
            rss = proc.memory_info().rss / 2**20
        finally:
            p.kill()
            p.wait()
    return {"start_render_exit_ms": {**spread(runs), "rows": runs},
            "idle_first_run_screen": {"cpu_percent_of_one_core": round(cpu, 2),
                                      "rss_mib": round(rss, 1), "seconds": round(wall, 1)},
            "executable_bytes": APP.stat().st_size}


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("mode", choices=["overhead", "app", "codex", "claude"])
    ap.add_argument("--cli", type=Path, help="native codex or claude executable")
    ap.add_argument("--model")
    ap.add_argument("--effort", default="low")
    ap.add_argument("--trials", type=int)
    ap.add_argument("--out", type=Path, required=True)
    a = ap.parse_args()
    if a.mode in ("codex", "claude") and not (a.model and a.cli and a.cli.is_file()):
        ap.error("--cli and --model are required so both sides match")
    if a.trials is None:
        a.trials = {"overhead": 200, "app": 10}.get(a.mode, 5)
    elif a.trials < 1:
        ap.error("--trials must be at least 1")
    needed = APP if a.mode == "app" else BENCH
    if not needed.exists():
        sys.exit("Build first: cargo build --release --locked --bin nyxos-rust --example bench")
    result = {"overhead": overhead, "app": app}.get(a.mode, real)(a)
    # Hardware class only. No host name, account, path, prompt history or answer text.
    host = {"os": f"{platform.system()} {platform.version()}", "arch": platform.machine(),
            "logical_cpus": os.cpu_count(), "ram_gib": round(psutil.virtual_memory().total / 2**30)}
    result = {"mode": a.mode, "date": date.today().isoformat(), "host": host, **result}
    a.out.write_text(json.dumps(result, indent=1) + "\n", encoding="utf-8")
    print(json.dumps({k: v for k, v in result.items() if k != "rows"}, indent=1))
