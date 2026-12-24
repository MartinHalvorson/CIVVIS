"""Temporary stand-in on a draft branch: plays a paired experiment on the CI runner. Restored before merge."""
import base64, glob, gzip, json, os, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
X = json.load(open(os.path.join(HERE, "ci_experiment.json")))
T0 = time.time()
LAUNCH, KILL = X.get("launch_seconds", 1680), X.get("kill_seconds", 1950)
BIN = os.environ.get("EXPERIMENT_BIN", "target/ci/gene_screen")
VICTORIES = X.get("victories", "science,culture,religious,domination,score")


# Who the rivals are, as `tools/deity_gene_screen.py` seats them. A cell must
# name one: `stock` was once read as "no extra flags", which is a Deity field far
# stronger than the live one (we won 6%, not 50%).
FIELDS = {
    # The standard AI, refitted at Deity on 2026-12-23 (#8946); `stock-old` is
    # the field before it, still the one for other levels.
    "stock": ["--rival-war-pace", "100", "--rival-rung", "-2", "--rival-live-yields", "--rival-space-floor", "57", "--rival-victory-pace", "700", "--rival-lanes", "science:85,culture:5,own-choice:10"],
    # The same economy, but no rival can launch: how fast does OUR seat finish?
    "clock": ["--rival-war-pace", "100", "--rival-rung", "-2", "--rival-live-yields", "--rival-space-floor", "200", "--rival-lanes", "science:100"],
    "stock-noculture": ["--rival-war-pace", "100", "--rival-rung", "-2", "--rival-live-yields", "--rival-space-floor", "57", "--rival-victory-pace", "700", "--rival-lanes", "science:90,own-choice:10"],
    "stock-science": ["--rival-war-pace", "100", "--rival-rung", "-2", "--rival-live-yields", "--rival-space-floor", "57", "--rival-victory-pace", "700", "--rival-lanes", "science:100"],
    # stock-science whose rivals fight a Diplomatic win as the CIVVIS AI fix mod does (#9059)
    "stock-contest": ["--rival-war-pace", "100", "--rival-rung", "-2", "--rival-live-yields", "--rival-space-floor", "57", "--rival-victory-pace", "700", "--rival-lanes", "science:100", "--rival-contests-diplomacy"],
    "stock-nochoice": ["--rival-war-pace", "100", "--rival-rung", "-2", "--rival-live-yields", "--rival-space-floor", "57", "--rival-victory-pace", "700", "--rival-lanes", "science:95,culture:5"],
    "stock-98": ["--rival-war-pace", "100", "--rival-rung", "-2", "--rival-live-yields", "--rival-space-floor", "57", "--rival-victory-pace", "700", "--rival-lanes", "science:98,culture:2"],
    "stock-old": ["--rival-war-pace", "100", "--rival-rung", "-2", "--rival-late-science", "75", "--rival-space-floor", "62", "--rival-victory-pace", "175"],
    # #9354, 2026-12-24: RHAI v5.222 with its own live yields a citizen.
    "rhai-live": ["--rival-war-pace", "525", "--rival-mod", "rhai-5-live", "--rival-live-yields"],
    "rhai": ["--rival-war-pace", "1200", "--rival-mod", "rhai-5-live"],
    # Live RHAI v5: a rival built the Statue in 16 of 31 games, at a median
    # turn 124 at Emperor and above. `--rival-statue` is #8890's.
    "rhai-statue": ["--rival-war-pace", "1200", "--rival-mod", "rhai-5-live", "--rival-statue", "55:100-125"],
    "uncalibrated": ["--rival-war-pace", "1200"],
}
for name, cell in X["cells"].items():
    if cell["field"] not in FIELDS:
        sys.exit(f"cell {name}: unknown field {cell['field']!r}")
    print("FIELD", name, cell["field"], *FIELDS[cell["field"]], flush=True)


def say(*a):
    print(*a, flush=True)


def play(job):
    cell, arm, seed = job
    if time.time() - T0 > LAUNCH:
        return
    c, name = X["cells"][cell], f"/tmp/x-{cell}-{arm}-{seed}"
    here = f"/tmp/rev-{arm}" if X.get("revs") else None
    genome = name + ".genome"
    if X.get("genomes"):  # each lane's own rule lists, one per arm
        mine = X["genomes"][c["lane"]][arm]
    elif X.get("drops"):  # arms given as the base genome less some rules
        gone = set(X["drops"][arm])
        X["arms"][arm] = {k: [t for t in v if t not in gone] if isinstance(v, list) and k != "ledger_withheld" else v for k, v in X["base_genome"].items()}
        mine = X["arms"][arm]
    else:
        mine = X["arms"][arm]
    json.dump({"genome_treatments": mine}, open(genome, "w"))
    if X.get("revs") and arm not in BINS:
        return
    cmd = [BINS.get(arm, BIN), "--jobs", "1", "--rivals", "firaxis-faithful", "--handicap", "rivals", "--rival-chairs", "5",
           "--rival-host-tactics", *X.get("flags", {}).get(arm, FIELDS[c["field"]]),
           "--rival-pace", "--difficulty", c["level"], "--deployment-genome", "--target-mix", c["lane"], "--victories", c.get("victories", VICTORIES),
           "--quiet", "--trace", "--games", str(X["chunk"]), "--start-seed", str(seed), "--live-genome", genome, "--out", name + ".jsonl"]
    try:
        env = {k: v for k, v in os.environ.items() if k != "CIVVIS_SEAT_GIFT"}
        if X.get("gift", {}).get(arm):
            env["CIVVIS_SEAT_GIFT"] = X["gift"][arm]
        env.update(X.get("env", {}).get(arm, {}))
        if X.get("stop_at"):
            env["CIVVIS_STOP_AT"] = str(X["stop_at"])
        r = subprocess.run(cmd, capture_output=True, text=True, timeout=max(5, KILL - (time.time() - T0)), env=env, cwd=here)
        if r.returncode:
            say("FAILED", cell, arm, seed, (r.stdout + r.stderr)[-600:])
        for line in r.stderr.splitlines() if X.get("trace_lines") else []:
            if line.startswith(tuple(X["trace_lines"])):
                say("LINE", cell, arm, seed, line)
    except subprocess.TimeoutExpired:
        say("CUT", cell, arm, seed)
    for line in open(name + ".jsonl") if os.path.exists(name + ".jsonl") else []:
        try:
            g = json.loads(line)
        except ValueError:
            continue
        if g.get("kind") == "rival" and g.get("project_turns"):
            say("CHAIN", json.dumps({"cell": cell, "arm": arm, "seed": g.get("seed"), "civ": g.get("civ"), "win": g.get("win"), "turn": g.get("turn"), "p": g["project_turns"]}, separators=(",", ":")))
        if g.get("kind") == "rival" and (arm == "base" or X.get("rivals_every_arm")) and g.get("trace"):
            say("RIVAL", json.dumps({"cell": cell, "arm": arm, "seed": g.get("seed"), "civ": g.get("civ"), "target": g.get("rival_target") or g.get("target"), "win": g.get("win"), "victory": g.get("victory"), "marks": [
                [x.get(k) for k in ("turn", "cities", "population", "production", "food", "science", "culture", "gold", "techs", "civics", "wonders", "districts", "tourism", "foreign", "domestic")] for x in g["trace"] if x["turn"] <= X.get("rival_until", 100) and x["turn"] % X.get("rival_every", 1) == 0]}, separators=(",", ":")))
        if g.get("religion_marks") and "seed" in g:
            say("RACE", json.dumps({"cell": cell, "arm": arm, "seed": g["seed"], "kind": g.get("kind"), "civ": g.get("civ"), "lane": g.get("player_target") or g.get("rival_target") or g.get("target"), "m": g["religion_marks"], "end": g.get("turn")}, separators=(",", ":")))
        if g.get("kind") == "rival" or "seed" not in g or "trace" not in g:
            continue
        tr = g["trace"] or []
        f, m = [x.get("cities_following") or 0 for x in tr], [x.get("majors_following") or 0 for x in tr]
        row = {k: g.get(k) for k in ("seed", "win", "victory", "alive", "founded_religion", "turn", "score_share", "cities",
                                     "cities_lost", "religious_lost", "statue_civic_turn", "statue_harbor_turn", "statue_started_turn", "statue_built_turn", "statue_build_turns", "aid_requests", "rivals_on_our_faith", "techs", "civ", "faith", "capital_held", "dvp", "dvp_sources", "rival_dvp_sources")}
        row.update(cell=cell, arm=arm, following_t120=next((x.get("cities_following") or 0 for x in tr if x["turn"] >= 120), f[-1] if f else 0),
                   peak_following=max(f or [0]), end_following=f[-1] if f else 0, mean_following=round(sum(f) / max(1, len(f)), 2), peak_majors=max(m or [0]))
        for at in X.get("marks", (50, 75, 100, 125)):
            x = next((x for x in tr if x["turn"] >= at), None)
            if x:
                row.update({f"{k}_t{at}": round(x.get(k) or 0, 1) for k in ("science", "culture", "production", "cities", "population", "techs", "civics", "districts", "wonders", "tourism", "foreign")})
        if X.get("books"):
            for x in tr:
                if x["turn"] in X["books"] and x.get("books"):
                    say("BOOKS", json.dumps({"cell": cell, "arm": arm, "seed": g["seed"], "turn": x["turn"], "pop": x["population"], "cities": x["cities"], "prod": x["production"], "sci": x["science"], "food": x["food"], "gold": x["gold"], "routes": x.get("trade_routes"), "civ": g.get("civ"), "win": g.get("win"), "victory": g.get("victory"), "end": g.get("turn"), "fpt": x.get("faith"), "foll": x.get("cities_following"), "conv": x.get("majors_following"), "founded": x.get("religion"), "b": {k: round(v, 1) for k, v in x["books"].items()}}, separators=(",", ":")))
        if X.get("clock"):
            row["projects"] = g.get("project_turns") or {}
            for at in X.get("marks", ()):
                for k in ("science", "production"):
                    row[f"sum_{k}_t{at}"] = round(sum(x.get(k) or 0 for x in tr if x["turn"] <= at))
        say("ROW", json.dumps(row, separators=(",", ":")))


BINS = {}
for arm, rev in X.get("revs", {}).items():
    tree = f"/tmp/rev-{arm}"
    subprocess.run(["git", "fetch", "-q", "--depth", "1", "origin", rev], check=True)
    subprocess.run(["git", "worktree", "add", "-q", "--detach", "--no-checkout", tree, rev], check=True)
    subprocess.run(["git", "-C", tree, "sparse-checkout", "set", "--no-cone", "/*", "!/docs/eval/", "!/docs/gene_screens/", "/docs/eval/2026-11-05-same-turn-wall-handoff.native.json"], check=True)
    subprocess.run(["git", "-C", tree, "checkout", "-q", rev], check=True)
    r = subprocess.run(["cargo", "build", "--profile", "ci", "--locked", "--features", "developer-tools", "--bin", "gene_screen"], cwd=tree,
                       env=dict(os.environ, CARGO_TARGET_DIR="/tmp/rev-target"), capture_output=True, text=True)
    if r.returncode:
        say("FAILED build", arm, rev, r.stderr[-1500:])
        continue
    BINS[arm] = f"/tmp/gene_screen-{arm}"
    subprocess.run(["cp", "/tmp/rev-target/ci/gene_screen", BINS[arm]], check=True)
    say("REV", arm, rev, f"built after {time.time() - T0:.0f} s")
os.environ["RUSTFLAGS"] = "--cap-lints allow"  # as the workflow's own build, so its library is used again
if "EXPERIMENT_BIN" not in os.environ and not X.get("revs"):
    subprocess.run(["git", "checkout", "HEAD", "--", "Cargo.toml", "src/lib.rs", "src/main.rs"], check=True)
    subprocess.run(["cargo", "build", "--profile", "ci", "--locked", "--features", "developer-tools", "--bin", "gene_screen"], check=True)
say(f"built after {time.time() - T0:.0f} s")
for tag in X.get("fires", []):
    out = f"/tmp/fires-{tag}.jsonl"
    r = subprocess.run([BIN, "--genes", tag, "--games", str(X.get("fires_games", 12)), "--jobs", "4", "--target-mix", X["fires_lane"], "--victories", VICTORIES,
                        "--start-seed", str(X["fires_seed"]), "--out", out], capture_output=True, text=True)
    say("fires", tag, "exit", r.returncode, (r.stdout + r.stderr)[-300:] if r.returncode else "")
    r = subprocess.run([BIN, "--analyze", out, "--json", out + ".json"], capture_output=True, text=True)
    if os.path.exists(out + ".json"):
        b = base64.b64encode(gzip.compress(open(out + ".json", "rb").read(), 9)).decode()
        for i in range(0, len(b), 4000):
            say("FIRES", tag, i // 4000, b[i:i + 4000])
        say("FIRES-END", tag, len(b))
    else:
        say("analyze failed", (r.stdout + r.stderr)[-600:])
jobs = [(cell, arm, X["cells"][cell]["seed"] + i * X["chunk"]) for i in range(400) for cell in X["cells"]
        for arm in (list(X["arms"]) if not X.get("rotate") else X["rotate"][i % len(X["rotate"])])]
with ThreadPoolExecutor(X.get("workers", 4)) as pool:
    list(pool.map(play, jobs))
say(f"experiment over after {time.time() - T0:.0f} s")
sys.exit(X.get("exit", 0))
