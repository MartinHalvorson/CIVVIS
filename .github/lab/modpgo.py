"""Lab only: does a record of played turns make the Workshop planner's Lua quicker, rare code left where it is?

    modpgo.py record OUT            native + today's module: the questions and answers of every recording
    modpgo.py variant NAME IN OUT   count, play the training half, compile again, translate, measure in Lua
"""
import json, os, re, shutil, struct, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path.cwd()
sys.path[:0] = [str(ROOT / "tools")]
import civ6_embedded_orders as worker
import engine_profile
import workshop_planner as wp
from civ6_control import rivals, solo

TRAIN = ("live_mirror_events", "live_mirror_midgame_events", "live_mirror_rise_and_fall_events", "live_mirror_rival_events")
GUIDED = ["-inline-savings-multiplier=1", "-inline-savings-profitable-multiplier=1"]
VARIANTS = {
    "s": ("s", []),
    "two": ("2", GUIDED),
    "calls": ("2", [*GUIDED, "-inline-call-penalty=75", "-inline-threshold=100"]),
}
HOOK = engine_profile.HOOK


def build(out: Path, level: str, flags: list[str], target: Path, bootstrap: bool = False) -> None:
    cargo = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")).resolve()
    target.mkdir(parents=True, exist_ok=True)
    words = ["-C", "target-feature=-multivalue,-reference-types", "-C", f"link-arg=-zstack-size={worker.STACK}",
             f"--remap-path-prefix={ROOT}=/civvis", f"--remap-path-prefix={cargo}=/cargo", *flags]
    env = dict(os.environ, CARGO_PROFILE_RELEASE_OPT_LEVEL=level, CARGO_PROFILE_RELEASE_LTO="fat",
               CARGO_PROFILE_RELEASE_CODEGEN_UNITS="1", CARGO_PROFILE_RELEASE_PANIC="abort",
               CARGO_PROFILE_RELEASE_STRIP="symbols", CARGO_ENCODED_RUSTFLAGS="\x1f".join(words))
    if bootstrap:
        env["RUSTC_BOOTSTRAP"] = ",".join(["___", worker.BINARY, *engine_profile.crates(ROOT)])
    subprocess.run(["cargo", "rustc", "--locked", "--release", "--bin", worker.BINARY, "--features", "embedded-orders",
                    "--target", worker.TARGET, "--target-dir", str(target), "--", "-Cstrip=none"], cwd=ROOT, env=env, check=True)
    built = target / worker.TARGET / "release" / (worker.BINARY + ".wasm")
    if bootstrap:
        shutil.copy(built, out)
    else:
        worker.snapshot(built, out)


def unquote(data: bytes) -> bytes:
    return re.sub(rb"~([~rz])", lambda m: {b"~": b"~", b"r": b"\r", b"z": b"\x1a"}[m[1]], data)


def turns(path: Path):
    data, at = path.read_bytes(), 0
    while at < len(data):
        end = data.index(b"\n", at)
        tag, n, k = data[at:end].decode().split(" ")
        n, k, at = int(n), int(k), end + 1
        if tag == "reset":
            yield tag, n, b"", b""
            continue
        yield tag, 0, data[at:at + n], data[at + n:at + n + k]
        at += n + k


PLAY = r"""
const fs=require("fs"); const [,wasm,input,out]=process.argv;
const e=new WebAssembly.Instance(new WebAssembly.Module(fs.readFileSync(wasm))).exports;
e.init();
const at=[0,1,2,3,4,5].map(i=>e.civvis_counts(i)>>>0);
new Uint8Array(e.memory.buffer,at[0],at[1]-at[0]).fill(0);   // what the build host runs is no part of a turn
const data=fs.readFileSync(input); let p=0, asked=0;
while(p<data.length){ const n=data.readUInt32LE(p); p+=4; if(!n){e.reset();continue;}
  const start=e.input(n); new Uint8Array(e.memory.buffer,start,n).set(data.subarray(p,p+n)); p+=n; e.decide(n); asked++; }
const m=Buffer.from(e.memory.buffer);
fs.writeFileSync(out,Buffer.concat([Buffer.from(JSON.stringify(at)+"\n"),m.subarray(at[0],at[1]),m.subarray(at[2],at[3]),m.subarray(at[4],at[5])]));
console.error("asked",asked);
"""

MEASURE = worker.LUA_IO + r"""
function include(name) dofile(name..".lua") end
local start=os.clock()
include("CivvisPlanner")
print("load",os.clock()-start,collectgarbage("count"))
local AI
while true do
  local head=io.read("*l"); if not head then break end
  local tag,n,k=head:match("^(%S+) (%d+) (%d+)$")
  if tag=="reset" then AI=CivvisPlanner.new(tonumber(n)); collectgarbage("collect")
  else
    local request,expected=readBytes(tonumber(n)),readBytes(tonumber(k))
    local count=0
    debug.sethook(function() count=count+1 end,"",1000)
    local c=os.clock(); local reply=AI:decide(request); c=os.clock()-c
    debug.sethook()
    print(tag,count,c,reply==expected and "same" or "DIFFERS")
  end
end
print("end",0,collectgarbage("count"))
"""


def measure(wasm: Path, source: Path, out: Path, name: str) -> None:
    with worker.Instance(wasm) as instance:
        roster = instance.roster()
    with tempfile.TemporaryDirectory() as tmp:
        directory = Path(tmp)
        pages, receipt = wp._translate(wasm, directory, roster)
        size = sum(len(p.encode()) for p in pages.values())
        report = {"name": name, "wasm": wasm.stat().st_size, "lua": size, "pages": len(pages),
                  "helpers": receipt["search_helpers"], "turns": {}}

        def one(stream):
            with stream.open("rb") as f:
                r = subprocess.run([worker.lua_command(), "-e", MEASURE], cwd=directory, stdin=f, stdout=subprocess.PIPE, check=True)
            return stream.stem, [l.split("\t") for l in r.stdout.decode().splitlines()]
        with ThreadPoolExecutor(3) as pool:
            for stem, rows in pool.map(one, sorted((source / "measure").glob("*.bin"))):
                report["turns"][stem] = rows
        shutil.make_archive(str(out / f"pages-{name}"), "zip", directory)
    (out / f"{name}.json").write_text(json.dumps(report))
    for stem, rows in report["turns"].items():
        asked = [r for r in rows if len(r) == 4]
        print(f"{name} {stem}: {sum(int(r[1]) for r in asked) / 1e6:.3f} G Lua instructions, {sum(float(r[2]) for r in asked):.2f} s, "
              f"{sum(r[3] != 'same' for r in asked)} of {len(asked)} differ", flush=True)
    print(f"{name}: module {report['wasm']:,} Lua {size:,} in {len(pages)} pages; helpers {len(report['helpers'])} {report['helpers']}", flush=True)


def record(out: Path) -> None:
    (out / "measure").mkdir(parents=True); (out / "train").mkdir()
    native = dict(os.environ, CARGO_PROFILE_RELEASE_OPT_LEVEL="0", CARGO_PROFILE_RELEASE_LTO="off", CARGO_PROFILE_RELEASE_CODEGEN_UNITS="128")
    with ThreadPoolExecutor(2) as pool:
        a = pool.submit(build, out / "base.wasm", "s", [], ROOT / "target/base")
        b = pool.submit(subprocess.run, ["cargo", "build", "--locked", "--release", "--bin", worker.BINARY, "--target-dir", str(worker.CARGO_DIR)],
                        cwd=ROOT, env=native, check=True)
        a.result(); b.result()
    with worker.Instance(out / "base.wasm") as instance:
        roster = instance.roster()
    lanes = solo.planner_lanes()
    names = wp.plans(roster, (rivals.SOURCE / "CivvisSetup.sql").read_text(encoding="utf-8"), lanes)
    profiles = names + sorted(set(lanes.values()))
    groups = [profiles[i::4] for i in range(4)]
    shown = {g[0] for g in groups}
    print("measured plans", sorted(shown), flush=True)

    def play(i):
        with wp._LuaCases(out / "base.wasm") as cases:
            for events in wp.EVENTS:
                with (out / f"all-{i}-{events.stem}.bin").open("wb") as stream:
                    cases.record(events, groups[i], stream)
    with ThreadPoolExecutor(4) as pool:
        list(pool.map(play, range(4)))
    for events in wp.EVENTS:
        with (out / "measure" / f"{events.stem}.bin").open("wb") as kept:
            for i in range(4):
                reset = None
                for tag, seat, asked, reply in turns(out / f"all-{i}-{events.stem}.bin"):
                    if tag == "reset":
                        reset = f"reset {seat} 0\n".encode()
                    elif tag.rsplit("/", 3)[0] in shown:
                        kept.write((reset or b"") + f"{tag} {len(asked)} {len(reply)}\n".encode() + asked + reply)
                        reset = None
    for i in range(4):
        with (out / "train" / f"{i}.bin").open("wb") as f:
            for stem in TRAIN:
                for tag, _, asked, _ in turns(out / f"all-{i}-{stem}.bin"):
                    asked = unquote(asked)
                    f.write(struct.pack("<I", len(asked)) + asked)
    for p in out.glob("all-*.bin"):
        p.unlink()
    measure(out / "base.wasm", out, out, "base")


def variant(name: str, source: Path, out: Path) -> None:
    out.mkdir(parents=True, exist_ok=True)
    level, extra = VARIANTS[name]
    llvm = [f"-Cllvm-args={w}" for w in extra]
    site = ROOT / "src/bin/civvis_orders/embedded.rs"
    before = site.read_bytes()
    counting = out / "counting.wasm"
    try:
        site.write_bytes(before + HOOK.encode())
        build(counting, level, [*engine_profile.COUNTING, *llvm], ROOT / "target/count", bootstrap=True)
    finally:
        site.write_bytes(before)
    plays = [(out / f"{i}.counts", subprocess.Popen(["node", "-e", PLAY, str(counting), str(source / "train" / f"{i}.bin"), str(out / f"{i}.counts")]))
             for i in range(4)]
    assert not any([p.wait() for _, p in plays]), "a training replay failed"
    games = [engine_profile.read_counts(p.read_bytes()) for p, _ in plays]
    text = out / "profile.proftext"
    text.write_text(engine_profile.as_text(games))
    data = out / "orders.profdata"
    subprocess.run([engine_profile.profdata_tool(), "merge", "-o", str(data), str(text)], check=True)
    ran = {k for g in games for k, c in g.items() if any(c)}
    print(f"{name}: {len(ran)} of {len(set().union(*games))} functions ran, record {data.stat().st_size:,} bytes", flush=True)
    for p in [counting, text, *(p for p, _ in plays)]:
        p.unlink()
    wasm = out / f"{name}.wasm"
    build(wasm, level, [f"-Cprofile-use={data.resolve()}", "-Cllvm-args=-disable-vp=true", *llvm], ROOT / "target/use")
    measure(wasm, source, out, name)


def plain(name: str, source: Path, out: Path) -> None:
    """The planner of the tree as it stands, built as it ships, asked what the base was asked."""
    out.mkdir(parents=True, exist_ok=True)
    build(out / f"{name}.wasm", "s", [], ROOT / "target/base")
    measure(out / f"{name}.wasm", source, out, name)


if __name__ == "__main__":
    if sys.argv[1] == "record":
        record(Path(sys.argv[2]).absolute())
    elif sys.argv[1] == "plain":
        plain(sys.argv[2], Path(sys.argv[3]).absolute(), Path(sys.argv[4]).absolute())
    else:
        variant(sys.argv[2], Path(sys.argv[3]).absolute(), Path(sys.argv[4]).absolute())
