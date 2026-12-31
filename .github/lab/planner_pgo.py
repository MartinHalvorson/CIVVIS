"""planner_pgo.py count OUT | build VARIANT PROFILE OUT: is the mod's planner cheaper built from a record of games?
Lab only: never merged. `count` compiles the planner with a counter on every branch and plays the repository's recordings;
`build` compiles it one way, translates it to Lua and counts the Lua instructions of every recorded decision."""
import hashlib, json, os, struct, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
sys.path.insert(0, "tools")
import civ6_embedded_orders as emb
import engine_profile as ep
import workshop_planner as wp

HELD = {"live_mirror_midgame_events", "live_mirror_assault_events"}
PLANS = ("workshop:jack", "workshop:siege")
EVENTS = sorted(emb.FIXTURE.parent.glob("live_mirror*events.jsonl"))
PLAY = r"""
const fs=require("fs"),[,wasm,requests,out]=process.argv;
const e=new WebAssembly.Instance(new WebAssembly.Module(fs.readFileSync(wasm))).exports;
e.init(); const all=fs.readFileSync(requests);
for(let at=0;at<all.length;){const n=all.readUInt32LE(at);at+=4;
  if(!n){e.reset();continue}
  const start=e.input(n);new Uint8Array(e.memory.buffer,start,n).set(all.subarray(at,at+n));at+=n;e.decide(n)}
const w=[0,1,2,3,4,5].map(i=>e.civvis_counts(i)>>>0),m=Buffer.from(e.memory.buffer);
fs.writeFileSync(out,Buffer.concat([Buffer.from(JSON.stringify(w)+"\n"),m.subarray(w[0],w[1]),m.subarray(w[2],w[3]),m.subarray(w[4],w[5])]));
"""
DRIVER = emb.LUA_IO + r"""
function include(name) dofile(name..".lua") end
include("CivvisPlanner")
local seat,n=nil,0
local function hook() n=n+1 end
for head in io.lines() do
    local size,turn=head:match("^(%d+) (%d+)$"); size=tonumber(size)
    if size==0 then seat=assert(CivvisPlanner.new(tonumber(turn))) else
        local request=readBytes(size)
        n=0; debug.sethook(hook,"",1000)
        local answer=seat:decide(request)
        debug.sethook()
        io.write(turn," ",n," ",#answer," ",(quoteReply(answer)),"\n")
    end
end
"""

def requests(events, plan):
    for header, rows in emb.frames(events, 0):
        yield header, json.dumps(dict(header, plan=plan, format="tsv"), separators=(",", ":")).encode() + b"\n" + rows

def compile(target, extra, level="s", env=None, stack=emb.STACK):
    cargo = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")).resolve()
    flags = ["-C", "target-feature=-multivalue,-reference-types", "-C", f"link-arg=-zstack-size={stack}",
             f"--remap-path-prefix={emb.ROOT}=/civvis", f"--remap-path-prefix={cargo}=/cargo", *extra]
    env = dict(os.environ, CARGO_PROFILE_RELEASE_OPT_LEVEL=level, CARGO_PROFILE_RELEASE_LTO="fat",
               CARGO_PROFILE_RELEASE_CODEGEN_UNITS="1", CARGO_PROFILE_RELEASE_PANIC="abort",
               CARGO_PROFILE_RELEASE_STRIP="symbols", CARGO_ENCODED_RUSTFLAGS="\x1f".join(flags), **(env or {}))
    start = time.time()
    subprocess.run(["cargo", "rustc", "--locked", "--release", "--bin", emb.BINARY, "--features", "embedded-orders",
                    "--target", emb.TARGET, "--target-dir", target, "--", "-Cstrip=none"], env=env, check=True)
    print(f"compiled in {time.time() - start:.0f} s", flush=True)
    return Path(target) / emb.TARGET / "release" / (emb.BINARY + ".wasm")

def count(out):
    out.mkdir(parents=True, exist_ok=True)
    root = next(p for p in (Path("src/bin/civvis_orders/main.rs"), Path("src/bin/civvis_orders.rs")) if p.exists())
    root.write_bytes(root.read_bytes() + ep.HOOK.encode())
    boot = {"RUSTC_BOOTSTRAP": ",".join(["___", emb.BINARY, *ep.crates(Path("."))])}
    wasm = compile("target-count", ep.COUNTING, env=boot, stack=16 << 20)
    def play(events):
        file = out / (events.stem + ".requests")
        with file.open("wb") as f:
            for plan in PLANS:
                f.write(bytes(4))
                for _, message in requests(events, plan):
                    f.write(len(message).to_bytes(4, "little") + message)
        subprocess.run(["node", "-e", PLAY, str(wasm), str(file), str(out / (events.stem + ".counts"))], check=True)
        file.unlink()
        return events.stem, ep.read_counts((out / (events.stem + ".counts")).read_bytes())
    with ThreadPoolExecutor(4) as pool:
        games = dict(pool.map(play, EVENTS))
    for name, some in (("all", games), ("part", {k: v for k, v in games.items() if k not in HELD})):
        text = out / f"{name}.proftext"
        text.write_text(ep.as_text(list(some.values())), encoding="utf-8")
        subprocess.run([ep.profdata_tool(), "merge", "-o", str(out / f"{name}.profdata"), str(text)], check=True)
        ran = {key for game in some.values() for key, c in game.items() if any(c)}
        print(name, len(some), "recordings", len(ran), "functions ran of", len(set().union(*some.values())), flush=True)
        text.unlink()
    for file in out.glob("*.counts"): file.unlink()

def build(variant, profile, out):
    out.mkdir(parents=True, exist_ok=True)
    use = [f"-Cprofile-use={profile.resolve()}"]
    ways = {"base": ([], "s"), "use": ([*use, "-Cllvm-args=-disable-vp=true"], "s"),
            "split": ([*use, *ep.GUIDED], "s"), "two": ([*use, *ep.GUIDED], "2")}
    extra, level = ways[variant]
    wasm = out / "orders.wasm"
    emb.snapshot(compile("target-" + variant, extra, level), wasm)
    with emb.Instance(wasm) as instance:
        roster = instance.roster()
    pages = out / "pages"; pages.mkdir()
    start = time.time(); text, _ = wp._translate(wasm, pages, roster)
    print(f"{variant}: module {wasm.stat().st_size:,} bytes, pages {sum(len(p) for p in text.values()):,} characters, "
          f"translated in {time.time() - start:.0f} s", flush=True)
    def play(game):
        events, plan = game
        feed = bytearray(f"0 {next(emb.frames(events, 1))[0]['seat']}\n".encode())
        for header, message in requests(events, plan):
            message = emb.lua_request(message)
            feed += f"{len(message)} {header['turn']}\n".encode() + message
        said = subprocess.run([emb.lua_command(), "-e", DRIVER], cwd=pages, input=bytes(feed), stdout=subprocess.PIPE, check=True).stdout
        rows = [line.split(b" ", 3) for line in said.split(b"\n") if line]
        return (events.stem, plan, len(rows), sum(int(r[1]) for r in rows),
                hashlib.sha256(b"\n".join(r[0] + b" " + r[3] for r in rows)).hexdigest()[:16])
    with ThreadPoolExecutor(4) as pool:
        rows = list(pool.map(play, [(e, p) for e in EVENTS for p in PLANS]))
    for stem, plan, decisions, cost, answers in rows:
        print(f"RESULT {variant} {profile.stem} {stem} {plan} decisions {decisions} thousand-instructions {cost} answers {answers}")
    print(f"TOTAL {variant} {profile.stem} {sum(r[3] for r in rows)}", flush=True)

if sys.argv[1] == "count": count(Path(sys.argv[2]))
else: build(sys.argv[2], Path(sys.argv[3]), Path(sys.argv[4]))
