"""Sample the editor test process and its language servers on macOS or Linux."""
import argparse
import json
import math
import os
from pathlib import Path
import subprocess
import tempfile
import time


def resources(root_pid):
    rows = subprocess.check_output(["ps", "-axo", "pid=,ppid=,rss="], text=True)
    children = {}
    memory = {}
    for row in rows.splitlines():
        pid, parent, kib = map(int, row.split())
        children.setdefault(parent, []).append(pid)
        memory[pid] = kib
    pending = [root_pid]
    count = total = 0
    while pending:
        pid = pending.pop()
        if pid in memory:
            count += 1
            total += memory[pid]
            pending.extend(children.get(pid, []))
    return count, total


def run(binary, size):
    env = dict(os.environ, QIWE_BENCH_PROJECT=size)
    args = [binary, "measure_typescript_workspace_editor_actions", "--ignored", "--nocapture"]
    with tempfile.TemporaryFile(mode="w+") as log:
        with subprocess.Popen(args, stdout=log, stderr=log, env=env) as proc:
            peak_count = peak_kib = 0
            deadline = time.monotonic() + 180
            while proc.poll() is None:
                if time.monotonic() > deadline:
                    proc.kill()
                    raise TimeoutError(size)
                count, kib = resources(proc.pid)
                peak_count = max(peak_count, count)
                peak_kib = max(peak_kib, kib)
                time.sleep(0.1)
            log.seek(0)
            output = log.read()
            if proc.returncode:
                raise RuntimeError(output)
            for row in output.splitlines():
                if row.startswith("QIWE_MEASUREMENTS "):
                    samples = json.loads(row.removeprefix("QIWE_MEASUREMENTS "))
                    return dict(samples, processes=[peak_count], rss_kib=[peak_kib])
            raise RuntimeError(f"The executable did not run the measurement test.\n{output}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--runs", type=int, default=20)
    parser.add_argument("--limits", type=Path,
                        help="JSON limits for each project's p95 and maximum process count")
    args = parser.parse_args()
    if args.runs < 1:
        parser.error("--runs must be positive")
    result = {"runs": args.runs, "samples": {}, "summary": {}}
    for size in ("small", "monorepo"):
        samples = {}
        for _ in range(args.runs):
            for name, values in run(args.binary.resolve(), size).items():
                # Discard the first invocation of every repeatable action in each process.
                measured = values[1:] if len(values) > 1 else values
                samples.setdefault(name, []).extend(measured)
        result["samples"][size] = samples
        summary = {}
        for name, values in samples.items():
            ordered = sorted(values)
            summary[name] = dict(n=len(ordered), p50=ordered[math.ceil(.50 * len(ordered)) - 1],
                                 p95=ordered[math.ceil(.95 * len(ordered)) - 1], maximum=ordered[-1])
        result["summary"][size] = summary
        args.output.write_text(json.dumps(result, indent=2) + "\n")
        print(size, json.dumps(summary), flush=True)
    if args.limits:
        limits = json.loads(args.limits.read_text())
        failures = []
        for size, metrics in result["summary"].items():
            for name, values in metrics.items():
                value = values["maximum" if name == "processes" else "p95"]
                limit = limits[size][name]
                if value > limit:
                    failures.append(f"{size} {name}: {value} exceeds {limit}")
        if failures:
            raise SystemExit("\n".join(failures))


if __name__ == "__main__":
    main()
