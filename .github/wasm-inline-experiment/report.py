#!/usr/bin/env python3
"""Compare the engine built at several inline cost scales (the experiment of wasm-inline-experiment.yml).

    python3 report.py ARMS_DIR RUNS_DIR > report.md

ARMS_DIR/scale-K/ holds each arm's civvis.wasm and functions.map. RUNS_DIR
holds `tierup-K.log` (bench.mjs under --trace-wasm-compilation-times, V8's
default tiering), and `run-MODE-K-ROUND.json` (bench.mjs's JSON line).
"""
import json
import re
import statistics
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "tools"))
import wasm_function_sizes as sizes  # noqa: E402

arms_dir, runs_dir = Path(sys.argv[1]), Path(sys.argv[2])
arms = sorted((int(p.name.split("-")[1]), p) for p in arms_dir.glob("scale-*") if (p / "civvis.wasm").exists())
COMPILED = re.compile(r"#(\d+) using (\w+), took (\d+) ms and (\d+) / (\d+) max/total bytes; bodysize (\d+)")

print("# Inline cost scale: the engine at each scale\n")
print("| scale | module bytes | brotli -q 11 | functions | largest KB | over 64 KB | over 32 KB |")
print("|---|---|---|---|---|---|---|")
summaries = {}
for scale, path in arms:
    data = (path / "civvis.wasm").read_bytes()
    names = sizes.read_map(path / "functions.map") if (path / "functions.map").exists() else {}
    s = sizes.summary(data, names, 8)
    summaries[scale] = s
    br = subprocess.run(["brotli", "-q", "11", "-c", str(path / "civvis.wasm")], capture_output=True, check=True).stdout
    print(f"| {scale} | {len(data):,} | {len(br):,} | {s['functions']:,} | {s['largest'][0]['bytes'] / 1024:.1f} | {s['over_64kb']} | {s['over_32kb']} |")

print("\n## Largest functions\n")
for scale, _ in arms:
    print(f"scale {scale}:")
    for row in summaries[scale]["largest"]:
        print(f"- {row['bytes'] / 1024:.1f} KB `{row['name'][:120]}`")
    print()

print("## Optimising compiler, default tiering (lazy, dynamic), to the bench's turn\n")
print("| scale | optimised functions | their compile ms | largest compile MB | its body KB | top 5 compiles MB | peak RSS MB | play ms |")
print("|---|---|---|---|---|---|---|---|")
for scale, _ in arms:
    log = runs_dir / f"tierup-{scale}.log"
    if not log.exists():
        continue
    turbo = []
    result = None
    for line in log.read_text(errors="replace").splitlines():
        m = COMPILED.search(line)
        if m and m.group(2).lower() == "turbofan":
            turbo.append((int(m.group(4)), int(m.group(3)), int(m.group(6)), int(m.group(1))))
        if line.startswith("{"):
            result = json.loads(line)
    turbo.sort(reverse=True)
    top = turbo[0] if turbo else (0, 0, 0, 0)
    print(f"| {scale} | {len(turbo)} | {sum(t[1] for t in turbo):,} | {top[0] / 1048576:.1f} | {top[2] / 1024:.1f} | "
          f"{', '.join(f'{t[0] / 1048576:.0f}' for t in turbo[:5])} | {result and result['max_rss_mb']} | {result and result['play_ms']} |")

print("\n## Speed, interleaved rounds on one runner (play ms to the bench's turn)\n")
modes = sorted({p.name.split("-")[1] for p in runs_dir.glob("run-*.json")})
hashes = set()
for mode in modes:
    print(f"mode `{mode}`:\n")
    print("| scale | rounds (ms) | median | vs scale 1 |")
    print("|---|---|---|---|")
    base = None
    for scale, _ in arms:
        rows = []
        for f in sorted(runs_dir.glob(f"run-{mode}-{scale}-*.json")):
            text = f.read_text().strip().splitlines()
            got = [json.loads(t) for t in text if t.startswith("{")]
            if got:
                rows.append(got[-1])
                hashes.add((got[-1]["turn"], got[-1]["hash"]))
        if not rows:
            continue
        times = [r["play_ms"] for r in rows]
        median = statistics.median(times)
        if scale == 1:
            base = median
        rel = f"{(median / base - 1) * 100:+.1f}%" if base else ""
        print(f"| {scale} | {', '.join(map(str, times))} | {median:.0f} | {rel} |")
    print()
print(f"World hashes at the bench's turn, all arms and modes: {sorted(hashes)}"
      f" ({'identical' if len(hashes) == 1 else 'DIFFERENT'})")
