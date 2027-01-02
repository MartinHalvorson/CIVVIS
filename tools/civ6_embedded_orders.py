"""Build the standalone CIVVIS decision module and replay the same frames natively.

The companion, Steam, and the game need not be running. Node initializes the
immutable rules in the build artifact and runs the verification replay. No filesystem, time, network or random imports are
available to the decision module. Run from a source checkout with the
wasm32-unknown-unknown Rust target installed.

    python3 tools/civ6_embedded_orders.py build OUT.wasm --jobs 2
    cargo build --locked --release --bin civvis_orders
    python3 tools/civ6_embedded_orders.py verify OUT.wasm
    python3 tools/civ6_embedded_orders.py verify OUT.wasm --events RUN/events.jsonl --plan workshop:jack
"""
from __future__ import annotations

import argparse
from collections import Counter
import contextlib
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
TARGET = "wasm32-unknown-unknown"
BINARY = "civvis_orders"
FIXTURE = ROOT / "tests/fixtures/differential/live_mirror_events.jsonl"
# CI can build the published site at the same time as the two decision
# workers. Keep the workers' build and replay paths together.
CARGO_DIR = ROOT / (os.environ.get("CIVVIS_WORKSHOP_CARGO_DIR") or "target")
NATIVE = CARGO_DIR / "release" / (BINARY + (".exe" if os.name == "nt" else ""))


# The rule tables the engine merges into the base game. The site comparison
# uses this same list so a rules-only change invalidates both receipts.
RULE_OVERLAYS = (
    "better-balanced-game", "cpl-practice", "modified-future-era", "rise-and-fall", "standard-rules",
)


def inputs() -> list[str]:
    """Conservative source set, relative to the checkout even before compilation.

    The standalone worker links the same library as the companion. Cargo's
    dep-info also names generated files, whose source inputs are included here.
    """
    files = {"Cargo.toml", "Cargo.lock", "build.rs", "tools/civ6_embedded_orders.py",
             "GENE_HEURISTIC_RANKING.md", "beta/rule_words.json",
             "tools/civ6_control/vocab.json", "deploy/live-force-on.txt",
             "deploy/hotseat-force-on.txt", "web/index.html"}
    for pattern in ("src/**/*.rs", "crates/**/Cargo.toml", "crates/**/*.rs", "crates/**/*.json",
                    "data/*.json", "data/*.txt", "data/evolved/best.json",
                    *(f"mods/{folder}/*.json" for folder in RULE_OVERLAYS),
                    "deploy/lane-force-on/*.txt", "web/assets/*.js", "web/assets/*.png"):
        files.update(p.relative_to(ROOT).as_posix() for p in ROOT.glob(pattern)
                     if p.is_file() and "target" not in p.relative_to(ROOT).parts)
    return sorted(files)


PAGE = 65536
# The deepest turn of the recorded games used 282 KB of this, late on a Huge
# map. The stack lies below everything else, so a deeper one stops with an
# error. Every rival has a stack of its own, and Lua takes four times its size
# for it.
STACK = 5 << 17

PRIME = r"""
const fs = require("fs");
const mod = new WebAssembly.Module(fs.readFileSync(process.argv[1]));
const e = new WebAssembly.Instance(mod).exports;
if (Object.keys(e).sort().join(" ") !== "decide init input memory output_len reset")
  throw Error("unexpected decision module exports");
e.init();
fs.writeFileSync(1,Buffer.from(e.memory.buffer));
"""


def uint(n: int, signed: bool = False) -> bytes:
    """Wasm unsigned or nonnegative signed LEB128."""
    if n < 0:
        raise ValueError("unsigned size or offset required")
    out = bytearray()
    while n >= (64 if signed else 128):
        out.append(128 | (n & 127))
        n >>= 7
    out.append(n)
    return bytes(out)


def read_uint(data: bytes, start: int) -> tuple[int, int]:
    n = 0
    for i in range(5):
        b = data[start+i]
        n |= (b & 127) << (i*7)
        if b < 128:
            return n, start+i+1
    raise ValueError("invalid WebAssembly section length")


def initial_data(memory: bytes) -> list[bytes]:
    """Encode only the populated spans of the initialized heap.

    Fresh Wasm memory and an absent word in the Lua image both read as zero.
    Each explicit zero costs four characters in the game's loading scripts.
    Skip long runs, keeping the edges word-aligned for the Lua bulk writer.
    """
    heap = memory[STACK:].rstrip(b"\0")
    segments = []

    def emit(start: int, end: int) -> None:
        if end > start:
            segments.append(b"\x00\x41" + uint(STACK + start, True) + b"\x0b"
                            + uint(end - start) + heap[start:end])

    start = 0
    for gap in re.finditer(rb"\x00{64,}", heap):
        emit(start, (gap.start() + 3) & ~3)
        start = gap.end() & ~3
    emit(start, len(heap))
    return segments


def snapshot(wasm: Path, output: Path) -> None:
    """Replace the initial heap with Rust's own initialized memory.

    The linker places the stack first. It is zeroed afresh on every instantiation.
    Keep only the static data and heap after the stack. This target has no imports,
    start function, mutable tables or passive data, and its only global is the stack
    pointer. Guard these assumptions when the compiler or flags change.
    """
    mem = subprocess.check_output(["node", "-e", PRIME, str(wasm)])
    if len(mem) % PAGE or len(mem) <= STACK:
        raise ValueError("invalid initialized memory")
    segments = initial_data(mem)
    segment_count = uint(len(segments))
    data = wasm.read_bytes()
    result = bytearray(data[:8])
    offset = 8
    seen = set()
    while offset < len(data):
        tag = data[offset]
        n, offset = read_uint(data, offset+1)
        body = data[offset:offset+n]
        offset += n
        seen.add(tag)
        if tag in (2, 8):
            raise ValueError("unexpected host dependency or start function")
        if tag == 5:  # memory
            if body[:2] != b"\x01\x00" or read_uint(body, 2)[1] != len(body):
                raise ValueError("expected a single growable memory")
            body = b"\x01\x00" + uint(len(mem) // PAGE)
        if tag == 6 and body != b"\x01\x7f\x01\x41" + uint(STACK, True) + b"\x0b":
            raise ValueError("expected the stack pointer as the only global")
        if tag == 12:  # data count
            body = segment_count
        if tag == 11:  # data
            count, pos = read_uint(body, 0)
            for _ in range(count):
                if body[pos:pos+2] != b"\x00\x41":
                    raise ValueError("expected only active data segments")
                addr, pos = read_uint(body, pos+2)
                if addr < STACK or body[pos] != 11:
                    raise ValueError("invalid static data offset")
                size, pos = read_uint(body, pos+1)
                pos += size
            if pos != len(body):
                raise ValueError("invalid data section")
            body = segment_count + b"".join(segments)
        result.extend(bytes([tag]) + uint(len(body)) + body)
    if not {5, 6, 11}.issubset(seen):
        raise ValueError("not a Rust decision module")
    output.write_bytes(result)


def build(output: Path, jobs: int, *, symbols: bool = False) -> None:
    if jobs <= 0:
        raise ValueError("positive job count required")
    # Panic sites in Cargo dependencies include source paths even with
    # stripped symbols. Keep local checkout and account names off Steam.
    cargo = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")).resolve()
    flags = ["-C", "target-feature=-multivalue,-reference-types", "-C", f"link-arg=-zstack-size={STACK}",
             f"--remap-path-prefix={ROOT}=/civvis", f"--remap-path-prefix={cargo}=/cargo"]
    # What runs in Civ VI is this module as Lua, where a call costs far more
    # than in the module itself. One unit with full LTO leaves fewer of them:
    # on 53 recorded turns the pages took 15% fewer instructions and 19% fewer
    # cycles than with 16 units and no LTO, at the same size. Thin LTO saved
    # 10%. Levels 2 and 3 with full LTO saved 9-10% and made the pages 40%
    # larger.
    env = dict(os.environ, CARGO_PROFILE_RELEASE_OPT_LEVEL="s", CARGO_PROFILE_RELEASE_LTO="fat",
               CARGO_PROFILE_RELEASE_CODEGEN_UNITS="1", CARGO_PROFILE_RELEASE_PANIC="abort",
               CARGO_PROFILE_RELEASE_STRIP="symbols",
               CARGO_ENCODED_RUSTFLAGS="\x1f".join(flags))
    subprocess.run(["cargo", "rustc", "--locked", "--release", "--bin", BINARY,
                    "--features", "embedded-orders", "--target", TARGET, "--jobs", str(jobs),
                    "--target-dir", str(CARGO_DIR),
                    "--", "-Cstrip=none" if symbols else "-Cstrip=symbols"],
                   cwd=ROOT, env=env, check=True)
    built = CARGO_DIR / TARGET / "release" / (BINARY + ".wasm")
    output = Path(output)
    output.parent.mkdir(parents=True, exist_ok=True)
    if output.resolve() == built.resolve():
        raise ValueError("use an output path outside Cargo's artifacts")
    snapshot(built, output)
    print(f"{output} ({output.stat().st_size:,} bytes)")


# Binary outer framing keeps the incremental, already encoded JSON lines intact.
# The inner request is exactly what the game passes to the four exports.
RUNNER = r"""
const fs = require("fs");
const mod = new WebAssembly.Module(fs.readFileSync(process.argv[1]));
if (WebAssembly.Module.imports(mod).length) throw Error("unexpected host imports");
// reset() clears game state but cannot shrink a Wasm memory. The release
// replay measures one rival at a time, still compiling the module only once.
const fresh = process.argv[2] === "fresh";
let e = fresh ? undefined : new WebAssembly.Instance(mod).exports;
function read(n) {
  const b = Buffer.alloc(n);
  for (let i=0; i<n;) {
    const got = fs.readSync(0,b,i,n-i,null);
    if (!got) process.exit(i ? 1 : 0);
    i+=got;
  }
  return b;
}
while (true) {
  const n=read(4).readUInt32LE();
  if (!n) {
    if (fresh) e = undefined;
    else e.reset();
    continue;
  }
  if (!e) e = new WebAssembly.Instance(mod).exports;
  const bytes=read(n);
  const start=e.input(n);
  new Uint8Array(e.memory.buffer,start,n).set(bytes);
  const ptr=e.decide(n), len=e.output_len();
  const size=Buffer.alloc(8);
  size.writeUInt32LE(len,0);
  size.writeUInt32LE(e.memory.buffer.byteLength,4);
  fs.writeFileSync(1,size);
  fs.writeFileSync(1,Buffer.from(e.memory.buffer,ptr,len));
}
"""


class Instance:
    def __init__(self, wasm: Path, *, fresh_matches: bool = False):
        self.path = wasm
        self.fresh_matches = fresh_matches
        self.memory = 0

    def __enter__(self):
        mode = "fresh" if self.fresh_matches else "reset"
        self.proc = subprocess.Popen(["node", "-e", RUNNER, str(self.path), mode],
                                     stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        return self

    def __exit__(self, *exc):
        self.proc.stdin.close()
        self.proc.stdout.close()
        if self.proc.wait(timeout=10) and not exc[0]:
            raise RuntimeError("decision module host exited abnormally")

    def reset(self):
        self.proc.stdin.write(bytes(4))
        if self.fresh_matches:
            self.memory = 0

    def start_match(self, seat: int):
        """Wasm gets the seat from decision headers. Lua needs it at construction."""
        self.reset()

    def roster(self) -> dict[str, str]:
        """Deployment strategy IDs and handles compiled into this exact worker."""
        result = json.loads(self.ask(dict(format="roster", seat=0, turn=0, plan="civvis")))
        if not isinstance(result, dict) or not result or not all(
                k and isinstance(v, str) and v for k, v in result.items()):
            raise ValueError("invalid deployment roster")
        return result

    def ask(self, header: dict, events: bytes = b"") -> bytes:
        message = json.dumps(header, separators=(",", ":")).encode() + b"\n" + events
        value = self._exchange(header, message)
        if value.startswith(b'{"error":'):
            raise ValueError(f"{header}: {json.loads(value)['error']}")
        return value

    def _exchange(self, header: dict, message: bytes) -> bytes:
        self.proc.stdin.write(len(message).to_bytes(4, "little"))
        self.proc.stdin.write(message)
        self.proc.stdin.flush()
        answer = self.proc.stdout.read(8)
        if len(answer) != 8:
            raise ValueError(f"module failed during {header}")
        size = int.from_bytes(answer[:4], "little")
        self.memory = int.from_bytes(answer[4:], "little")
        value = self.proc.stdout.read(size)
        if len(value) != size:
            raise ValueError(f"short output during {header}")
        return value


# CreateProcess treats the dot in lua5.1 as an extension. Use the same
# executable (including .exe) that the prerequisite check found.
def lua_command() -> str:
    return shutil.which("lua5.1") or "lua5.1"


# Windows Lua can open its standard streams in text mode. On the way in,
# quote CR (before LF) and Ctrl-Z (end of file). On the way out, quote LF
# before it gains a CR. Count bytes on the wire, compare the original bytes.
def lua_request(data: bytes) -> bytes:
    return data.replace(b"~", b"~~").replace(b"\r", b"~r").replace(b"\x1a", b"~z")


def lua_reply(data: bytes) -> bytes:
    return re.sub(rb"~[~n]", lambda m: b"\n" if m[0] == b"~n" else b"~", data)


# Lua 5.1 os.clock() calls the C runtime's clock(). The native Windows
# runtime counts elapsed time, including waits for input or another process.
LUA_CLOCK = "wall" if sys.platform == "win32" else "cpu"


LUA_IO = r"""
local unquote = {["~"]="~", r="\r", z="\026"}
local function readBytes(n)
    if n==0 then return "" end
    local data = assert(io.read(n))
    assert(#data == n)
    if not data:find("~",1,true) then return data end
    return (data:gsub("~(.)",unquote))
end
local function quoteReply(data)
    return (data:gsub("~","~~"):gsub("\n","~n"))
end
"""

# Use decimal headers here. Even a binary length could contain a Ctrl-Z.
# Load exactly the staged scripts, independent of the local checkout.
LUA_RUNNER = LUA_IO + r"""
function include(name) dofile(name..".lua") end
include("CivvisPlanner")
local seat
for head in io.lines() do
    local n = assert(tonumber(head))
    if n == 0 then
        seat = nil
        collectgarbage("collect")
    elseif not seat then
        -- The first positive number selects a player. Zero always means reset.
        seat = assert(CivvisPlanner.new(n - 1))
    else
        local answer = quoteReply(seat:decide(readBytes(n)))
        io.write(#answer, " ", seat.memory.size*65536, "\n", answer)
        io.flush()
    end
end
"""


class PackagedPlanner(Instance):
    def __enter__(self):
        self.actor = None
        self.proc = subprocess.Popen([lua_command(), "-e", LUA_RUNNER], cwd=self.path,
                                     stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        return self

    def reset(self):
        self.actor = None
        self.proc.stdin.write(b"0\n")

    def _select(self, seat: int):
        if type(seat) is not int or not 0 <= seat < 2**32 - 1:
            raise ValueError(f"invalid seat: {seat}")
        self.proc.stdin.write(f"{seat + 1}\n".encode())
        self.actor = seat

    def start_match(self, seat: int):
        self.reset()
        self._select(seat)

    def ask(self, header: dict, events: bytes = b"") -> bytes:
        seat = header.get("seat", 0)
        if self.actor is None:  # Direct requests need no roster or genome probe.
            self._select(seat)
        elif header.get("format") not in ("roster", "genome") and seat != self.actor:
            raise ValueError(f"wrong seat: expected {self.actor}, got {seat}")
        return super().ask(header, events)

    def _exchange(self, header: dict, message: bytes) -> bytes:
        data = lua_request(message)
        self.proc.stdin.write(f"{len(data)}\n".encode())
        self.proc.stdin.write(data)
        self.proc.stdin.flush()
        fields = self.proc.stdout.readline().split()
        if len(fields) != 2:
            raise ValueError(f"module failed during {header}")
        size, self.memory = map(int, fields)
        value = self.proc.stdout.read(size)
        if len(value) != size:
            raise ValueError(f"short output during {header}")
        return lua_reply(value)


def frames(source: Path, limit: int):
    """Pass each decision only the events published by its state line."""
    pending = bytearray()
    last = None
    terminal = False
    seat = 0
    seen = 0
    with source.open("rb") as f:
        for line in f:
            pending.extend(line)
            if b'"state"' not in line and b'"seat"' not in line:
                continue
            data = json.loads(line)
            if data.get("kind") == "seat":
                seat = data.get("local_player", 0)
            if data.get("kind") != "state":
                continue
            # TeamVictory exports the final scores at frame zero, even
            # after a replan. Like the live brain, never decide on it.
            if data.get("terminal_snapshot") is True:
                terminal = True
                continue
            if terminal:
                raise ValueError("recording restarts after a final scoreboard")
            stamp = (data["turn"], data.get("frame", 0))
            if stamp == last:
                # A retry of an already answered frame contributes observations
                # to the next call, without letting the same seat act twice.
                continue
            if last and stamp < last:
                raise ValueError("recording restarts; replay one seat and game at a time")
            last = stamp
            yield {"seat": seat, "turn": stamp[0], "frame": stamp[1]}, bytes(pending)
            pending.clear()
            seen += 1
            if seen == limit:
                break
    if not seen:
        raise ValueError("recording has no state frames")


def tsv_orders(text: bytes, header: dict) -> list[dict]:
    rows = text.decode().split("\n")
    if not rows or rows.pop() != "":
        raise ValueError("unterminated TSV")
    turn, frame, count = map(int, rows.pop(0).split("\t"))
    if (turn, frame, count) != (header["turn"], header["frame"], len(rows)):
        raise ValueError("incorrect TSV header")
    result = []
    for row in rows:
        kind, subject, verb, x, y = row.split("\t")
        result.append(dict(kind=kind, subject=int(subject) if subject else None, verb=verb or None,
                           x=int(x) if x else None, y=int(y) if y else None))
    return result


def order_counts(orders: list[dict]) -> Counter:
    """Retain separate counts for actions, policy and verification records."""
    counts = Counter()
    for row in orders:
        kind = row["kind"]
        if kind in ("unit", "produce") and (row["subject"] is None or not row["verb"]):
            raise ValueError(f"incomplete {kind} order")
        counts[kind] += 1
    return counts


WAR_OPENINGS = {f"live_mirror_{rules}_events.jsonl" for rules in ("war", "standard_rules", "rise_and_fall")}
ASSAULT = "live_mirror_assault_events.jsonl"
#: Turn 94, where a race makes a difference and nobody who knows nobody takes one up.
TOLD = "live_mirror_midgame_events.jsonl"


def battle_actions(board: dict, orders: list[dict]) -> set[str]:
    """Count only orders by this seat against targets present on this frame."""
    from civ6_tactics_ledger import hex_distance

    # These four recordings fight away from the map seam. Follow the ordered
    # approach to a firing position. The host still decides path and sight.
    cities = {c["id"]: (c["x"], c["y"]) for c in board["cities"]
              if c["ranged_strength"] > 0 and c["max_wall_damage"] > c["wall_damage"]}
    ready = {u["id"]: u for u in board["units"] if u["attacks_remaining"] > 0 and u["moves"] > 0}
    positions = {key: (u["x"], u["y"]) for key, u in ready.items()}
    hostiles = {(u["x"], u["y"]) for u in board["hostiles"]}
    last_cities = {(c["x"], c["y"]) for r in board["rivals"] if r["at_war"] and len(r["cities"]) == 1
                   for c in r["cities"]}
    actions = set()
    for row in orders:
        kind, subject, verb = row["kind"], row["subject"], row["verb"]
        target = row["x"], row["y"]
        if kind == "war" and subject == 3:
            # The recording shows player 3 switching from peace to war on the next frame.
            enemy = next((r for r in board["rivals"] if r["player"] == subject), None)
            if enemy and not enemy["at_war"] and enemy["can_declare"] and (
                    verb == "DECLARE" or any(d["allowed"] and d["statement"] == verb
                                             for d in enemy.get("war_declarations", []))):
                actions.add("declaration")
        elif kind == "city_strike" and subject in cities and target in hostiles:
            if 0 < hex_distance(cities[subject], target) <= 2:
                actions.add("city fire")
        elif kind == "unit" and subject in ready and None not in target:
            unit = ready[subject]
            if not unit.get("class") or unit["class"].startswith("PROMOTION_CLASS_AIR_"):
                continue
            distance = hex_distance(positions[subject], target)
            if verb == "MOVE_TO" and hex_distance((unit["x"], unit["y"]), target) <= unit["moves"]:
                positions[subject] = target
            elif verb == "RANGE_ATTACK" and 0 < distance <= unit["range"]:
                if target in hostiles:
                    actions.add("ranged fire")
                if target in last_cities:
                    actions.add("bombardment")
            elif (verb == "ATTACK" and distance == 1 and target in last_cities
                  and unit["combat"] > 0 and unit["range"] == 0):
                actions.add("melee assault")
    return actions


def require_battle(recording: str, plan: str, actions: set[str]) -> None:
    """Check exercise of the tactics as well as equality between implementations."""
    if recording in WAR_OPENINGS:
        required = {"city fire", "ranged fire"}
        if plan in ("workshop:siege", "domination"):
            required.add("declaration")
    elif recording == ASSAULT:
        required = {"bombardment", "melee assault"}
    else:
        return
    missing = required - actions
    if missing:
        raise ValueError(f"{plan} missed {', '.join(sorted(missing))} on {recording}")


def verify(wasm: Path, native: Path, events: Path, plans: list[str], limit: int, output: str) -> dict:
    with Instance(wasm) as instance:
        results = verify_worker(instance, native, events, plans, limit, output)
        # One plan for each recording, and over all recordings several.
        names = sorted(results)
        verify_taken_back(instance, events, names[len(events.name) % len(names)], limit)
        return results


def early_board(board: dict) -> dict:
    """What a rival might have seen of `board` before its turn: nobody can move, one unit is
    missing and another stands elsewhere, and what it learns and builds is all but done."""
    early = json.loads(json.dumps(board))
    units = early.get("units") or []
    for unit in units[1:]:
        unit["moves"] = 0
    if len(units) > 2:
        units[1]["x"], units[1]["y"] = units[2]["x"], units[2]["y"]
        del units[2]
    for what in ("research", "civic"):
        early[what + "_due"] = bool(early.get(what))
    for city in early.get("cities") or []:
        city["production_turns"] = 1
    return early


def verify_taken_back(instance: Instance, events: Path, plan: str, limit: int) -> int:
    """Every turn answered as if it had never been planned ahead, when that plan was taken
    back: also the first, as after loading a save, when it told the map with it."""
    answers, turns = {}, 0
    for early in (False, True):
        last = None
        for stamp, prefix in frames(events, limit):
            if last is None:
                instance.start_match(stamp["seat"])
            header = dict(stamp, plan=plan, format="tsv")
            *facts, board = prefix.decode("utf-8", "surrogateescape").rstrip("\n").split("\n")
            if early and stamp["turn"] != last:
                ahead = [*facts, json.dumps(early_board(json.loads(board))), ""]
                instance.ask(dict(header, ahead=True), "\n".join(ahead).encode("utf-8", "surrogateescape"))
                header["undo"], facts, turns = True, [], turns + 1
            answer = instance.ask(header, "\n".join([*facts, board, ""]).encode("utf-8", "surrogateescape"))
            at = stamp["turn"], stamp["frame"]
            if answers.setdefault(at, answer) != answer:
                raise ValueError(f"a plan taken back left something behind: {plan} at {at} of {events.name}")
            last = stamp["turn"]
    return turns


def reply_line(stamp: dict, rows: list[tuple]) -> bytes:
    """Hash the same five ordered columns the game receives, including empty frames."""
    return json.dumps([stamp, rows], sort_keys=True, separators=(",", ":")).encode() + b"\n"


def live_profiles(native: Path, run: Path, plans: list[str]) -> dict[str, list[str]]:
    import civ6_hotseat
    lanes = sorted({p for p in plans if not p.startswith("workshop:")})
    if not lanes:
        return {}
    # A Mac that plays with a list of its own could not build the item: its native
    # decider differed from the module in `ledger_withheld` before the first turn.
    table = argparse.Namespace(genome="live", environ=civ6_hotseat.PACKAGED_LISTS)
    civ6_hotseat.live_genome(table, native, run, lambda _: None)
    return {p: civ6_hotseat.seat_treatments(table.treatments, table.lane_treatments, p) for p in lanes}


def replay_table(events: Path, plan: str) -> str | None:
    """Who else of ours plays in a certified replay, as `civ6_solo.told` writes it. One
    recording tells the agents without a victory of their own, so every build proves that
    it hears the table. In the others they choose as if they knew nobody: on the opening
    turns that is Religion, the one decision that sets them apart from ProdMaxxer."""
    name = plan.removeprefix("workshop:")
    if events.name == TOLD and plan != name and name in ("jack", "forward"):
        return f"tourist,{name}:me,holy"
    return None


def verify_worker(instance: Instance, native: Path, events: Path, plans: list[str], limit: int, output: str,
                  table: str | None = None) -> dict:
    import civ6_brain
    results = {}
    battle = (not limit and events.name in WAR_OPENINGS | {ASSAULT}
              and events.resolve().parent == FIXTURE.parent)
    native = native.resolve()
    with tempfile.TemporaryDirectory() as tmp:
        run = Path(tmp)
        if not plans:
            plans = ["workshop:" + name for name in instance.roster()]
        live = live_profiles(native, run, plans)
        # The genome probe uses seat zero even for a nonzero player's board.
        seat = next(frames(events, 1))[0]["seat"]
        for plan in plans:
            instance.start_match(seat)
            tags = live.get(plan, [])
            told = table or replay_table(events, plan)
            command = civ6_brain.Decider(native, run, plan, with_=tags, explain=False, table=told).command()
            header = dict(seat=0, turn=0, frame=0, plan=plan, format="genome")
            genome = json.loads(instance.ask(header))
            genome.pop("revision", None)
            ordered = hashlib.sha256()
            requests = replans = 0
            counts = Counter()
            actions = set()
            with (run / "events.jsonl").open("wb") as f, subprocess.Popen(
                    command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as proc:
                try:
                    banner = proc.stderr.readline()
                    if not banner.startswith(b"{"):
                        raise ValueError(f"native startup failed: {banner[:140]}")
                    expected = json.loads(banner)
                    for key in (genome.keys() | expected.keys()) - {"revision"}:
                        if key not in genome or key not in expected or genome[key] != expected[key]:
                            raise ValueError(f"{plan} differs in {key}")
                    for stamp, prefix in frames(events, limit):
                        header = dict(stamp, plan=plan, format=output, **({"table": told} if told else {}))
                        f.write(prefix)
                        f.flush()
                        proc.stdin.write(f"{stamp['turn']}\n".encode())
                        proc.stdin.flush()
                        reply = json.loads(proc.stdout.readline())
                        if reply.get("turn") != stamp["turn"] or reply.get("decision", {}).get("frame") != stamp["frame"]:
                            raise ValueError(f"native did not answer {stamp}")
                        value = instance.ask(header, prefix)
                        actual = (tsv_orders(value, stamp) if output == "tsv" else json.loads(value)["orders"])
                        if actual != reply["orders"]:
                            mismatched = next((i for i, pair in enumerate(zip(reply["orders"], actual))
                                               if pair[0] != pair[1]), min(len(reply["orders"]), len(actual)))
                            raise ValueError(f"order mismatch at row {mismatched} of {header}: "
                                             f"native {reply['orders'][mismatched:mismatched + 1]}, "
                                             f"embedded {actual[mismatched:mismatched + 1]}")
                        counts.update(order_counts(actual))
                        if battle:
                            # frames() ends each prefix at this decision's state line.
                            actions.update(battle_actions(json.loads(prefix.rstrip().rsplit(b"\n", 1)[-1]), actual))
                        ordered.update(reply_line(stamp, [
                            (o["kind"], o.get("subject"), o.get("verb"), o.get("x"), o.get("y")) for o in actual
                        ]))
                        requests += 1
                        replans += int(stamp["frame"] > 0)
                finally:
                    proc.stdin.close()
                    with contextlib.suppress(ProcessLookupError):
                        if proc.poll() is None and sys.exc_info()[0]:
                            proc.terminate()
                if proc.wait(timeout=10):
                    raise ValueError(f"native failed for {plan}")
            if not counts:
                raise ValueError(f"no orders to compare for {plan}")
            results[plan] = dict(frames=requests, replans=replans, orders=sum(counts.values()),
                                 by_kind=dict(sorted(counts.items())), memory_bytes=instance.memory,
                                 orders_sha256=ordered.hexdigest(),
                                 genome_sha256=hashlib.sha256(json.dumps(genome, sort_keys=True).encode()).hexdigest())
            if battle:
                require_battle(events.name, plan, actions)
                results[plan]["battle_actions"] = sorted(actions)
    return results


def replay_packaged(content: Path, native: Path, names: list[str]) -> dict:
    """Use the same full recordings and coverage rules as the build certificate."""
    from civ6_control import solo
    from workshop_planner import EVENTS, validate_replay
    # The named-only replay command also handles earlier standalone images.
    # A package exposing the new option must exercise both routes through
    # the supplied companion binary and the exact shipped Lua pages.
    setup = content / "CivvisSetup.sql"
    live = setup.is_file() and "CIVVIS_LIVE_RULES" in setup.read_text(encoding="utf-8")
    with PackagedPlanner(content) as instance:
        if not names or sorted(names) != sorted(instance.roster()):
            raise ValueError("release replay needs every deployed strategy exactly once")
        plans = ["workshop:" + name for name in names]
        lanes = sorted(set(solo.planner_lanes().values())) if live else []
        replay, experimental = {}, {}
        for event in EVENTS:
            rows = verify_worker(instance, native, event, plans + lanes, 0, "tsv")
            if set(rows) != set(plans + lanes):
                raise ValueError(f"incomplete packaged profiles for {event.name}")
            replay[event.name] = {name: rows[name] for name in plans}
            experimental[event.name] = {name: rows[name] for name in lanes}
    validate_replay({"replay": replay, "live_replay": experimental}, plans, require_live=live)
    # The browser report describes named strategies only.
    return replay


def main(argv=None) -> None:
    ap = argparse.ArgumentParser(description=__doc__)
    sub = ap.add_subparsers(dest="command", required=True)
    compile_ = sub.add_parser("build")
    compile_.add_argument("wasm", type=Path)
    compile_.add_argument("--jobs", type=int, default=1)
    compile_.add_argument("--symbols", action="store_true", help="keep function names for profiling")
    check = sub.add_parser("verify")
    check.add_argument("wasm", type=Path)
    check.add_argument("--native", type=Path, default=NATIVE)
    check.add_argument("--events", type=Path, default=FIXTURE)
    check.add_argument("--frames", type=int, default=0)
    check.add_argument("--plan", action="append", default=[])
    check.add_argument("--format", choices=("tsv", "json"), default="tsv")
    release = sub.add_parser("replay-packaged", help="compare the supplied companion and installed Lua pages")
    release.add_argument("content", type=Path)
    release.add_argument("native", type=Path)
    release.add_argument("names", nargs="+")
    args = ap.parse_args(argv)
    if args.command == "build":
        build(args.wasm, args.jobs, symbols=args.symbols)
    elif args.command == "replay-packaged":
        print(json.dumps(replay_packaged(args.content, args.native, args.names), indent=2))
    else:
        print(json.dumps(verify(args.wasm, args.native, args.events, args.plan, args.frames, args.format), indent=2))


if __name__ == "__main__":
    main()
