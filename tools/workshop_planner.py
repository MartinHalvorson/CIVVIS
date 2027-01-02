"""Build the game's Lua from the native order planner and compare the three runtimes.

The cache is local to this checkout. Only text pages pass to rivals.files().
A publishing host needs Cargo with wasm32-unknown-unknown, Node and Lua 5.1.
A subscriber needs none of them.
"""
from __future__ import annotations

import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, redirect_stdout
import hashlib
from itertools import combinations
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import zipfile

import _common
import civ6_embedded_orders as worker
import workshop_sources
from civ6_control import install, planner, rivals, solo

ROOT = worker.ROOT
CACHE = ROOT / "target/workshop-planner.zip"


def recordings(opening: Path) -> tuple[Path, ...]:
    """Include new recordings automatically. A partial checkout must fail closed."""
    found = set(opening.parent.glob("live_mirror*events.jsonl"))
    required = {opening.with_name(f"live_mirror_{case}_events.jsonl")
                for case in ("midgame", "points", "war", "assault", "rise_and_fall", "standard_rules", "rival")}
    if missing := (required | {opening}) - found:
        raise FileNotFoundError("missing Workshop recording: " + ", ".join(sorted(p.name for p in missing)))
    return (opening, *sorted(found - {opening}))


EVENTS = recordings(worker.FIXTURE)
MODES = {"site", "split", "strong", "mixed", "firaxis"}


def plans(roster: dict[str, str], sql: str, lanes: dict[str, str]) -> list[str]:
    """Detect additions as well as omissions, including a plan missing from the UI bridge."""
    picker = [(key, label) for key, label in re.findall(
        r"\(\s*'CivvisLineups',\s*'(\w+)',\s*'([^']+)'", sql) if key not in MODES]
    if not roster or sorted(picker) != sorted(roster.items()) or set(lanes) != set(roster):
        raise ValueError(f"planner rosters disagree: deployment={roster}, menu={picker}, controller={sorted(lanes)}")
    return ["workshop:" + name for name in sorted(roster)]


def fingerprint(paths: list[Path]) -> str:
    """Match the release host's path order and Git text line endings on Windows."""
    digest = hashlib.sha256()
    # Windows Path ordering folds case. The original POSIX receipt compares
    # components, so sorting by the joined string would also change it.
    for file in sorted(set(paths), key=lambda path: path.parts):
        key = file.relative_to(ROOT).as_posix().encode()
        data = file.read_bytes()
        # Only text inputs may have been converted by core.autocrlf. The
        # worker's inputs also include images, which must match byte for byte.
        if file.suffix in {".rs", ".toml", ".lock", ".py", ".lua", ".sql", ".json",
                           ".jsonl", ".txt", ".md", ".html", ".js"}:
            data = data.replace(b"\r\n", b"\n")
        digest.update(key + b"\0" + hashlib.sha256(data).digest())
    return digest.hexdigest()


def source_id() -> str:
    return "8d0696d8be1c4e36009d777b0a64c379a0cf4a0bfa798e533b9f7e386d0fb1e8"  # LAB ONLY: planner of stage57 under #13773 + #13782, never for a release
    # Hash content rather than mtimes, a git label, or selected plan names.
    # The controller and SQL are assembled from source on every release.
    files = [ROOT / name for name in worker.inputs()]
    files.extend([Path(__file__).resolve(), Path(workshop_sources.__file__).resolve(), *EVENTS, rivals.SOURCE / "CivvisSetup.sql",
                  ROOT / "tools/civ6_brain.py", ROOT / "tools/civ6_hotseat.py", ROOT / "tools/civ6_tactics_ledger.py",
                  ROOT / "tools/civ6_solo.py", ROOT / "tools/hotseat_options.py", ROOT / "tools/strategy_roster.py",
                  # The native reference resolves lane overrides and their switch in Python.
                  ROOT / "tools/lane_force.py", ROOT / "tools/verification_policy.py",
                  ROOT / "tools/civ6_control/solo.py", ROOT / "tools/civ6_control/mod/CivvisSoloEmbedded.lua"])
    for pattern in ("*.py", "*.lua"):
        files.extend(planner.HERE.glob(pattern))
    return fingerprint(files)


# Test driver only. Read framed bytes so embedded tabs, line endings and empty
# answers cannot be normalized by a shell or a text-mode pipe. The same Lua
# image is shared between seats but each match gets fresh mutable state.
#
# Civ VI cannot draw while the planner works, unless the planner calls `tick`.
# Count the instructions from one call to the next, which are the same on every
# machine. The first look of a game reads the rules and takes up to 0.8 million,
# later ones up to 0.4. A search that forgot to give way took 1.7 to 19.6 million
# (#13325), all answers were right, and only the picture stood still.
DRIVER = worker.LUA_IO + r"""
local LONGEST = 1.5
local since = 0
local function rest(tag)
    if since > LONGEST*100 then
        error(("%s: %.1f million Lua instructions without a break, at most %.1f. The picture stands still "
            .."meanwhile. Have the longest loop call M.step."):format(tag,since/100,LONGEST),0)
    end
    since = 0
end
function include(name) dofile(name..".lua") end
local function elapsed(start)
    if measure then io.write(math.floor((os.clock()-start)*1000000+0.5),"\n") end
end
local start = os.clock()
include("CivvisPlanner")
elapsed(start)
local AI, looking
local function tick() rest(looking) end
if measure then tick = nil else debug.sethook(function() since = since+1 end,"",10000) end
while true do
    local head = io.read("*l")
    if not head then break end
    local tag, n, k = head:match("^(%S+) (%d+) (%d+)$")
    if tag == "reset" then
        start = os.clock()
        AI = CivvisPlanner.new(tonumber(n))
        elapsed(start)
        collectgarbage("collect")
    else
        local request = readBytes(tonumber(n))
        local expected = readBytes(tonumber(k))
        looking, since = tag, 0
        start = os.clock()
        local answer = AI:decide(request,tick)
        elapsed(start)
        if tick then tick() end
        if answer ~= expected then
            local i=1
            while answer:byte(i) == expected:byte(i) do i=i+1 end
            error(tag.." differs at byte "..i..": "..answer:sub(i,i+60).." vs "..expected:sub(i,i+60))
        end
    end
end
"""


def cpu_sample(data: bytes, agents: list[str], turns: list[int]) -> dict:
    """One Lua process loads once. Each strategy has its own seat, genome and frames."""
    values = [int(n) for n in data.splitlines()]
    if len(values) != 1 + len(agents) * (2 + len(turns)) or min(values) < 0 or not turns:
        raise ValueError("incomplete Workshop CPU sample")
    times = iter(values)
    load = next(times)
    seats = {}
    for plan in agents:
        new, genome = next(times), next(times)
        costs = Counter()
        for turn in turns:
            costs[turn] += next(times)
        seats[plan] = dict(new=new, genome=genome, frames=len(turns), turns=len(costs),
                           decisions=sum(costs.values()), slowest_turn=max(costs.values()))
    return dict(load=load, seats=seats)


class _LuaCases(worker.Instance):
    """Save the Wasm replies used in the native comparison for the Lua driver."""

    def __init__(self, wasm: Path):
        super().__init__(wasm, fresh_matches=True)

    def record(self, events: Path, agents: list[str], stream) -> dict:
        self.stream = stream
        # Solo constructs the engine for the board's seat. The genome
        # request preceding each replay has a placeholder seat of zero.
        self.seat = next(worker.frames(events, 1))[0]["seat"]
        self.genomes = []
        self.turns = []
        self.frames = Counter()
        stats = worker.verify_worker(self, worker.NATIVE, events, agents, 0, "tsv")
        if (set(stats) != set(agents) or self.genomes != agents or not all(
                s["orders"] > 0 and s["replans"] > 0 and self.frames[plan] == s["frames"]
                for plan, s in stats.items())):
            raise ValueError(f"incomplete native replay for {events.name}")
        return stats

    def reset(self):
        super().reset()
        self.stream.write(f"reset {self.seat} 0\n".encode())

    def ask(self, header: dict, events: bytes = b"") -> bytes:
        expected = super().ask(header, events)
        plan = header["plan"]
        if header["format"] == "genome":
            self.genomes.append(plan)
        else:
            self.frames[plan] += 1
            if len(self.genomes) == 1:
                self.turns.append(header["turn"])
        tag = f"{plan}/{header['format']}/{header['turn']}/{header['frame']}"
        line = worker.lua_request(json.dumps(header, separators=(",", ":")).encode() + b"\n")
        events = worker.lua_request(events)
        reply = worker.lua_request(expected)
        self.stream.write(f"{tag} {len(line) + len(events)} {len(reply)}\n".encode())
        self.stream.write(line)
        self.stream.write(events)
        self.stream.write(reply)
        return expected


def _compile_pages(directory: Path, pages: dict[str, str]) -> Path:
    """Private to this build and this Lua interpreter. Only source enters the archive."""
    compiled = directory / "replay"
    compiled.mkdir(mode=0o700)
    script = """
for name in io.lines() do
    local chunk = assert(loadfile(name))
    local file = assert(io.open("replay/"..name, "wb"))
    assert(file:write(string.dump(chunk)))
    assert(file:close())
end
"""
    subprocess.run([worker.lua_command(), "-e", script], cwd=directory, check=True,
                   input="".join(name + "\n" for name in pages).encode(), timeout=120)
    return compiled


def replay(directory: Path, wasm: Path, recordings: tuple[Path, ...], groups: list[list[str]],
           samples: dict | None = None, compiled: Path | None = None) -> list[dict]:
    """Share compiled code per group. Like Lua, give each seat fresh memory."""
    driver = "local measure=true\n" + DRIVER if samples is not None else DRIVER
    indices = range(len(groups))

    def record(i):
        stats, by_game = {}, {}
        with _LuaCases(wasm) as cases:
            for events in recordings:
                stats[events.name] = cases.record(events, groups[i], streams[i, events])
                by_game[events] = cases.turns
        return stats, by_game

    def check(game):
        i, events = game
        # Each group exercises the shipped text. A fresh process per game
        # bounds the number of large seat arrays held by the allocator.
        folder = compiled if compiled is not None and events != recordings[0] else directory
        stream = streams[game]
        stream.seek(0)
        result = subprocess.run([worker.lua_command(), "-e", driver], cwd=folder, stdin=stream,
                                stdout=subprocess.PIPE, check=True, timeout=3600)
        if samples is not None:
            sample = cpu_sample(result.stdout, groups[i], turns[i][events])
            sample["loader"] = "source" if folder == directory else "bytecode"
            return sample

    with ExitStack() as files, ThreadPoolExecutor(max_workers=len(groups)) as pool:
        streams = {(i, event): files.enter_context(tempfile.TemporaryFile())
                   for i in indices for event in recordings}
        # Close all Node instances before starting any Lua process.
        batches, turns = zip(*pool.map(record, indices), strict=True)
        # Start with the source checks. Run larger captures early so the
        # shorter games can fill gaps as workers finish at different times.
        games = sorted(streams, key=lambda k: (k[1] == recordings[0], streams[k].tell()), reverse=True)
        rows = dict(zip(games, pool.map(check, games), strict=True))
    if samples is not None:
        for events in recordings:
            samples[events.name] = [rows[i, events] for i in indices]
    return list(batches)


def crlf_size(data: bytes) -> int:
    return len(data) + data.count(b"\n") - data.count(b"\r\n")


def footprint(pages: dict[str, str]) -> dict:
    lengths = [(len(data), crlf_size(data)) for data in (source.encode() for source in pages.values())]
    sizes, windows = zip(*lengths)
    return dict(files=len(pages), bytes=sum(sizes), largest=max(sizes), largest_crlf=max(windows),
                known_good=install.LUA_SIZE_KNOWN_GOOD)


def checksums(pages: dict[str, str]) -> dict[str, str]:
    if "CivvisPlanner.lua" not in pages or len(pages) < 2:
        raise ValueError("missing planner loader or pages")
    numbered = {f"CivvisPlanner{i:04d}.lua" for i in range(len(pages) - 1)}
    includes = re.findall(r'^include\("(CivvisPlanner\d+)"\)$', pages["CivvisPlanner.lua"], re.M)
    if (set(pages) - {"CivvisPlanner.lua"} != numbered
            or [key + ".lua" for key in includes] != sorted(numbered)):
        raise ValueError("planner page sequence differs from the loader")
    hashes = {}
    for name, source in pages.items():
        data = source.encode()
        if not 0 < len(data) <= planner.MAX_SOURCE or str(Path.home()).encode() in data:
            raise ValueError(f"invalid planner page {name}")
        if crlf_size(data) > install.LUA_SIZE_KNOWN_GOOD:
            raise ValueError(f"planner page exceeds Civ VI's known working size with CRLF: {name}")
        hashes[name] = hashlib.sha256(data).hexdigest()
    return hashes


def search_helpers(pages: dict[str, str]) -> list[str]:
    """Report the bindings actually emitted, including a build with no matches."""
    return sorted({name for page in pages.values() if "]=D.X." in page
                   for name in re.findall(r"^F\[\d+\]=D\.X\.(\w+)(?:\(F\[\d+\]\))?$", page, re.MULTILINE)})


# One word of the linear memory takes 16 bytes in a Lua array. When the
# exact-size allocation is unavailable the ordinary array doubles at 16 MiB.
ROOM = 1 << 24


def crowded(replays: list[dict]) -> str | None:
    """Which recordings cross the first large resize of the fallback table.

    A warning and no failure: the rival plays on. Long games pass it at some turn
    anyway, and the assault did when this was written.
    """
    most = {events: max(row["memory_bytes"] for replay in replays for row in replay[events].values())
            for events in replays[0]}
    over = [f"{events} {size / (1 << 20):.1f} MiB" for events, size in most.items()
            if size > ROOM and events != worker.ASSAULT]
    return (f"::warning title=Planner memory on a fresh seat::Above {ROOM >> 20} MiB of linear memory "
            f"the fallback Lua array can grow from 64 to 128 MiB. Affected recordings: {', '.join(over)}") if over else None


def compile_and_test(jobs: int, directory: Path, samples: dict | None = None) -> tuple[dict, dict]:
    for name in ("cargo", "node", "lua5.1"):
        if not shutil.which(name):
            raise ValueError(f"Workshop build requires {name}. See docs/CIV6_PLANNER.md.")
    wasm = directory / "orders.wasm"
    with redirect_stdout(sys.stderr):
        # The translator needs the Rust names and signatures to recognize
        # library searches. The named module stays in this temporary directory.
        worker.build(wasm, jobs, symbols=True)
    with worker.Instance(wasm) as instance:
        roster = instance.roster()
    lanes = solo.planner_lanes()
    names = plans(roster, (rivals.SOURCE / "CivvisSetup.sql").read_text(encoding="utf-8"), lanes)
    # Both the original all-rounder and the ranked adaptive player select
    # civvis in experimental mode. Replay each distinct worker configuration.
    additional = sorted(set(lanes.values()))
    profiles = names + additional
    # Separate Lua processes have separate heaps. Limit parallelism even
    # on large build hosts, and still test more than one match per image.
    slots = max(1, min(jobs, 4, len(names) // 2))
    with ThreadPoolExecutor(max_workers=slots) as pool:
        # Translating needs only the finished Wasm. Reserve one worker for
        # Lua during the native build and join both before any replay.
        translating = pool.submit(_translate, wasm, directory, roster) if jobs > 1 else None
        subprocess.run(["cargo", "build", "--locked", "--release", "--bin", worker.BINARY,
                        "--jobs", str(max(1, jobs - 1)), "--target-dir", str(worker.CARGO_DIR)],
                       cwd=ROOT, check=True)
        pages, receipt = translating.result() if translating else _translate(wasm, directory, roster)
    receipt["live_replay"] = {}
    print(f"Comparing native, Wasm and packaged Lua on {len(EVENTS)} recordings", file=sys.stderr, flush=True)
    compiled = _compile_pages(directory, pages)
    groups = [profiles[i::slots] for i in range(slots)]
    batches = replay(directory, wasm, EVENTS, groups, samples, compiled)
    for events in EVENTS:
        stats = {k: v for batch in batches for k, v in batch[events.name].items()}
        receipt["replay"][events.name] = {name: stats[name] for name in names}
        receipt["live_replay"][events.name] = {name: stats[name] for name in additional}
    if warning := crowded([receipt["replay"], receipt["live_replay"]]):
        print(warning, file=sys.stderr, flush=True)
    return pages, receipt


def _translate(wasm: Path, directory: Path, roster: dict[str, str]) -> tuple[dict, dict]:
    print(f"Generating {len(roster)} strategies in Lua", file=sys.stderr, flush=True)
    pages = planner.render(wasm.read_bytes())
    shared = workshop_sources.local()
    pages["CivvisPlanner.lua"] += f'CivvisPlanner.shared="{shared}"\n'
    receipt = {"sha256": checksums(pages), "roster": roster, "replay": {}, "shared_sha256": shared,
               "search_helpers": search_helpers(pages)}
    for name, source in pages.items():
        (directory / name).write_bytes(source.encode())
    return pages, receipt


def has_actions(row: dict) -> bool:
    # Every recording exercises movement and production. Verification receipts
    # and combat policies also occupy TSV rows, even when the AI does nothing.
    counts = row.get("by_kind")
    return (isinstance(counts, dict) and "unit" in counts and "produce" in counts
            and all(type(n) is int and n > 0 for n in counts.values())
            and sum(counts.values()) == row["orders"])


def validate_replay(report: dict, agents: list[str], *, require_live: bool = True) -> None:
    groups = [("replay", agents)]
    genomes = {}
    if require_live:
        groups.append(("live_replay", sorted(set(solo.planner_lanes().values()))))
    rival_replan = False
    for event in EVENTS:
        stamps = [h for h, _ in worker.frames(event, 0)]
        # Single Player normally reserves seat zero for the human.
        rival_replan |= any(a["seat"] == b["seat"] > 0 and a["turn"] == b["turn"] and a["frame"] == 0 < b["frame"]
                            for a, b in zip(stamps, stamps[1:]))
        frames, replans = len(stamps), sum(h["frame"] > 0 for h in stamps)
        for key, names in groups:
            stats = report.get(key, {}).get(event.name, {})
            if (not names or set(stats) != set(names) or not replans
                    or any(row["frames"] != frames or row["replans"] != replans or not has_actions(row)
                           for row in stats.values())):
                raise ValueError(f"incomplete planner coverage for {event.name} ({key})")
            for name, row in stats.items():
                for field in ("orders_sha256", "genome_sha256"):
                    if not re.fullmatch(r"[0-9a-f]{64}", str(row.get(field, ""))):
                        raise ValueError(f"missing {field} for {name} on {event.name}")
                if genomes.setdefault(name, row["genome_sha256"]) != row["genome_sha256"]:
                    raise ValueError(f"{name} changed settings on {event.name}")
                actions = row.get("battle_actions", [])
                if not isinstance(actions, list) or not all(isinstance(a, str) for a in actions):
                    raise ValueError(f"invalid battle actions for {name} on {event.name}")
                worker.require_battle(event.name, name, set(actions))

    if not rival_replan:
        raise ValueError("missing planner replan on a nonzero seat")

    # A common fallback in every worker can pass cross-build comparison.
    # Two plans may agree on any one board. Require a witness somewhere in
    # the recordings, separately for ranked and experimental opponents.
    for key, names in groups:
        orders = {name: tuple(report[key][e.name][name]["orders_sha256"] for e in EVENTS) for name in names}
        for left, right in combinations(names, 2):
            same = orders[left] == orders[right]
            # ForwardSettle and Jack have separate ratings for the same plan.
            if {left, right} == {"workshop:jack", "workshop:forward"}:
                if not same:
                    raise ValueError("ForwardSettle differs from JackOfAllTrades. Review the ranked lineup.")
            elif same:
                raise ValueError(f"{left} and {right} issued identical orders across all recordings. "
                                 "Check the selected plans or add a recording that distinguishes them.")


def read_cache(archive: Path, source: str) -> tuple[dict[str, str], dict] | None:
    with zipfile.ZipFile(archive) as z:
        report = json.loads(z.read("receipt.json"))
        if report["source"] != source:
            return None
        if Counter(z.namelist()) != Counter(["receipt.json", *report["sha256"]]):
            raise ValueError("unexpected or duplicate files in planner cache")
        pages = {name: z.read(name).decode() for name in report["sha256"]}
    if checksums(pages) != report["sha256"]:
        raise ValueError("cached planner differs from tested code. Run tools/workshop_planner.py --refresh")
    names = plans(report["roster"], (rivals.SOURCE / "CivvisSetup.sql").read_text(encoding="utf-8"),
                  solo.planner_lanes())
    validate_replay(report, names)
    return pages, report


def from_run(run: int) -> tuple[dict[str, str], dict]:
    """Install a successful main qualification atomically. Never fall back to a different build."""
    repo = _common.repository_slug(ROOT)
    if run <= 0 or not repo:
        raise ValueError("expected a positive qualification run ID and a GitHub repository")
    head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    info = json.loads(subprocess.check_output(["gh", "api", f"repos/{repo}/actions/runs/{run}"], cwd=ROOT))
    if (info["event"] != "workflow_dispatch" or info["path"] != ".github/workflows/wasm-qualify.yml"
            or info["head_branch"] != "main" or info["head_sha"] != head
            or info["head_repository"]["id"] != info["repository"]["id"]
            or info["status"] != "completed" or info["conclusion"] != "success"):
        raise ValueError("expected a successful manual main qualification of this checkout's HEAD")
    CACHE.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=CACHE.parent) as scratch:
        folder = Path(scratch)
        subprocess.run(["gh", "run", "download", str(run), "--repo", repo, "--dir", scratch,
                        "--name", f"civvis-workshop-pages-{info['run_attempt']}"], cwd=ROOT, check=True)
        archive = folder / "target/workshop-planner.zip"
        reports = folder / "workshop-reports"
        tested = json.loads((reports / "planner.json").read_bytes())
        parity = json.loads((reports / "parity.json").read_bytes())
        result = read_cache(archive, source_id())
        if result is None:
            raise ValueError("qualification belongs to different planner inputs")
        pages, report = result
        tested.pop("lua_cpu_us", None)
        tested.pop("lua_wall_us", None)
        if tested != dict(report, planner_size=footprint(pages)):
            raise ValueError("planner cache differs from the qualification report")
        shared = workshop_sources.local()
        loader = pages["CivvisPlanner.lua"].splitlines()
        if (parity["site_commit"] != head or parity["shared_source_match"] is not True
                or parity["shared_sha256"] != shared or report["shared_sha256"] != shared
                or sorted(a["name"] for a in parity["agents"]) != sorted(report["roster"])
                or f'local image={{module="{parity["planner_sha256"]}"}}' not in loader
                or f'CivvisPlanner.shared="{shared}"' not in loader):
            raise ValueError("planner cache differs from the qualified site")
        os.replace(archive, CACHE)
        return result


def certified(*, jobs: int = 2, refresh: bool = False, samples: dict | None = None) -> tuple[dict[str, str], dict]:
    if jobs < 1:
        raise ValueError("positive job count required")
    if samples is not None:
        samples.clear()
    source = source_id()
    if not refresh and CACHE.exists():
        cached = read_cache(CACHE, source)
        if cached is not None:
            return cached
    CACHE.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=CACHE.parent) as scratch:
        directory = Path(scratch)
        pages, report = compile_and_test(jobs, directory, samples)
        if source_id() != source:
            raise ValueError("planner sources changed during build. Rebuild before packaging.")
        validate_replay(report, ["workshop:" + key for key in report["roster"]])
        report["source"] = source
        archive = directory / "cache.zip"
        with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=1) as z:
            z.writestr("receipt.json", json.dumps(report))
            for name, body in pages.items():
                z.writestr(name, body)
        os.replace(archive, CACHE)
        return pages, report


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--jobs", type=int, default=2)
    mode = ap.add_mutually_exclusive_group()
    mode.add_argument("--refresh", action="store_true", help="rebuild and rerun even when inputs match")
    mode.add_argument("--from-run", type=int, help="reuse the tested pages of a manual main qualification")
    args = ap.parse_args()
    # Measurements describe this run only. Never put timings in a cache
    # receipt or use them to construct the build a player gets.
    measurements = {}
    if args.from_run is not None:
        pages, result = from_run(args.from_run)
    else:
        pages, result = certified(jobs=args.jobs, refresh=args.refresh, samples=measurements)
    result["planner_size"] = size = footprint(pages)
    print(f"Planner Lua {size['bytes']:,} bytes in {size['files']} files, largest with CRLF "
          f"{size['largest_crlf']:,} of {size['known_good']:,} known to load", file=sys.stderr)
    if measurements:
        result[f"lua_{worker.LUA_CLOCK}_us"] = measurements
    print(json.dumps(result, indent=2))
