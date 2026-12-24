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
    "stock-old": ["--rival-war-pace", "100", "--rival-rung", "-2", "--rival-late-science", "75", "--rival-space-floor", "62", "--rival-victory-pace", "175"],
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
    if X.get("drops"):  # arms given as the base genome less some rules
        gone = set(X["drops"][arm])
        X["arms"][arm] = {k: [t for t in v if t not in gone] if isinstance(v, list) and k != "ledger_withheld" else v for k, v in X["base_genome"].items()}
    json.dump({"genome_treatments": X["arms"][arm]}, open(genome, "w"))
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
                [x.get(k) for k in ("turn", "cities", "population", "production", "food", "science", "culture", "gold", "techs", "civics", "wonders", "districts", "tourism", "foreign", "domestic")] for x in g["trace"] if x["turn"] <= X.get("rival_until", 100)]}, separators=(",", ":")))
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
                row.update({f"{k}_t{at}": round(x.get(k) or 0, 1) for k in ("science", "culture", "production", "cities", "population", "techs", "districts")})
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


def acknowledged(text: str | None) -> str | None:
    """The reason a pull request body gives for accepting this cost, if any.

    `paired-cost: allow <reason>`, on a line of its own. A bare `allow` is not
    an acknowledgement — the number and the reason are the whole point, and a
    marker anybody can paste without thinking is a gate nobody has to answer
    to. Neither is a mention of the marker in prose, in backticks, indented or
    fenced: writing about a switch must not flip it.
    """
    found = ACKNOWLEDGEMENT.search(prose(text or ""))
    if not found:
        return None
    reason = found.group("reason").strip()
    return reason or None


def write_passed(path: Path, result: dict, budget: float) -> None:
    """The reading of a run within its budget, for `speed.yml` to keep."""
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps({
        "median_pct": round(result["median_pct"], 2), "budget_pct": budget,
        "commit": head_commit(), "run": os.environ.get("GITHUB_RUN_ID", ""),
    }) + "\n", encoding="utf-8")


def head_commit() -> str:
    done = subprocess.run(["git", "-C", str(REPO), "rev-parse", "--short", "HEAD"],
                          capture_output=True, text=True, check=False)
    return done.stdout.strip() or "unknown"


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--baseline", type=Path, required=True)
    parser.add_argument("--candidate", type=Path, required=True)
    parser.add_argument("--seeds", type=int, default=GATE_SEEDS,
                        help="first seed; games run on consecutive seeds")
    parser.add_argument("--games", type=int, default=GATE_GAMES)
    parser.add_argument("--interleaves", type=int, default=GATE_INTERLEAVES,
                        help="how many times each seed's pair is repeated. More "
                             "pairs is the answer to a loaded host, and costs "
                             "linearly.")
    parser.add_argument("--budget", type=float, default=None, metavar="PCT",
                        help="fail (exit 1) when the MEDIAN pair costs more than "
                             "PCT%% more PER COMPLETED TURN than the baseline, "
                             "whether or not the arms played the same game. "
                             "Without it the exit code keeps its old meaning: "
                             "non-zero when the reports disagree.")
    parser.add_argument("--noise-floor", type=float, default=NOISE_FLOOR_PCT,
                        metavar="PCT",
                        help="below this the verdict reads NOISE rather than a "
                             "result. A hosted runner is looser than a quiet "
                             f"desktop; the default {NOISE_FLOOR_PCT}%% is the "
                             "quiet-desktop figure.")
    parser.add_argument("--passed", type=Path, default=None, metavar="FILE",
                        help="write the reading here when the run is within its budget, and only then: "
                             "not when the cost was acknowledged or the second block cleared it")
    parser.add_argument("--acknowledge-env", default=None, metavar="VAR",
                        help="environment variable holding the pull request "
                             "body. A line reading `paired-cost: allow "
                             "<reason>` accepts a cost this run would "
                             "otherwise fail, the way `overwrite-guard: allow` "
                             "does. The reason is required.")
    parser.add_argument("--no-confirm", action="store_true",
                        help="fail on the first over-budget reading instead of "
                             "re-measuring on a disjoint block of seeds first. "
                             "One noisy sample can then block a merge.")
    parser.add_argument("--ledger", type=Path, default=LEDGER)
    parser.add_argument("--ledger-machine", default=None, metavar="NAME",
                        help="compare the baseline arm's absolute cost per turn "
                             "against this machine's newest recorded reading")
    parser.add_argument("--record-ledger", action="store_true",
                        help="append today's reading for --ledger-machine and "
                             "write the ledger. Deliberate, like "
                             "`census_report.py --write`; CI never does this.")
    parser.add_argument("--ledger-cpu", type=float, default=None,
                        help="record this CPU total instead of running games — "
                             "for transcribing a reading taken on a machine "
                             "this process is not running on, such as a CI "
                             "runner, which cannot commit its own ledger row")
    parser.add_argument("--ledger-turns", type=int, default=None,
                        help="completed turns for --ledger-cpu")
    parser.add_argument("--ledger-load", type=float, default=None,
                        help="load average that reading was taken under")
    parser.add_argument("--ledger-spread", type=float, default=None,
                        help="pair-to-pair IQR, in percentage points, of the "
                             "run being transcribed. Without it the row records "
                             "an absolute with no scatter beside it, which is "
                             "the half of the reading that says how much to "
                             "believe the other half.")
    parser.add_argument("--ledger-commit", default=None,
                        help="commit the recorded reading describes "
                             "(default: this worktree's HEAD)")
    parser.add_argument("--note", default="",
                        help="why this reading was taken; it is the part of a "
                             "ledger row a later reader actually needs")
    for name, value in DEFAULTS.items():
        parser.add_argument(f"--{name.replace('_', '-')}",
                            type=type(value), default=None if name == "turns" else value)
    parser.add_argument("--workload", choices=WORKLOADS, default="screen",
                        help="'screen' runs civvis simulate, 'site' runs civvis "
                             "site-bench (only --turns applies). 'tournament' takes "
                             "two gene_screen binaries and rotates victory settings "
                             "(250 turns by default). Only 'screen' writes the ledger.")
    return parser


def transcribe(args: argparse.Namespace, shape: dict) -> int:
    """Record a reading taken somewhere this process is not running.

    A CI runner measures the trunk's absolute cost on every pull request and
    cannot commit the row; this is how that number reaches the ledger without
    anybody hand-editing JSON. The note is required because an absolute with no
    provenance is worse than no absolute at all.
    """
    if not (args.record_ledger and args.ledger_machine and args.ledger_cpu
            and args.ledger_turns and args.note):
        raise SystemExit(
            "--ledger-cpu/--ledger-turns transcribe a reading from another "
            "machine and need --record-ledger, --ledger-machine and a --note "
            "saying where the number came from")
    ledger = load_ledger(args.ledger)
    ledger["shape"] = shape
    load = {"start": args.ledger_load or 0.0, "peak": args.ledger_load or 0.0,
            "end": args.ledger_load or 0.0}
    row = record_reading(ledger, args.ledger_machine, args.ledger_cpu,
                         args.ledger_turns, commit=args.ledger_commit or "unknown",
                         note=args.note, load=load, spread_pct=args.ledger_spread)
    write_ledger(ledger, args.ledger)
    print(f"recorded {json.dumps(row)}")
    return 0


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    if args.turns is None:
        args.turns = 250 if args.workload == "tournament" else DEFAULTS["turns"]
    opts = {name: getattr(args, name) for name in DEFAULTS}
    shape = ledger_shape(args.seeds, args.games, args.interleaves, opts)
    # After the ledger's shape is taken, so a screen reading's row is the row
    # it always was.
    opts["workload"] = args.workload
    if args.workload != "screen" and (args.record_ledger or args.ledger_cpu is not None
                                      or args.ledger_turns is not None
                                      or (args.workload == "tournament" and args.ledger_machine)):
        raise SystemExit(f"the ledger holds the screen's shape and cannot take "
                         f"a --workload {args.workload} reading")

    if args.ledger_cpu is not None or args.ledger_turns is not None:
        return transcribe(args, shape)

    for binary in (args.baseline, args.candidate):
        if not binary.is_file():
            raise SystemExit(f"not a binary: {binary}")
    if args.record_ledger and not args.ledger_machine:
        raise SystemExit("--record-ledger needs --ledger-machine: a reading "
                         "with no machine on it cannot be compared to anything")

    busy_before = civvis_processes()
    if busy_before:
        print(f"⚠ {busy_before} other CIVVIS process(es) are running. One seed "
              f"has read +26.7% from contention alone; the median pair and the "
              f"spread below are what survive that, not the absolute.",
              file=sys.stderr)

    seeds = list(range(args.seeds, args.seeds + max(1, args.games)))
    if args.baseline.resolve() == args.candidate.resolve():
        print("measuring one binary against itself: this reports the noise "
              "floor on this host, not a change")
    result = compare(args.baseline, args.candidate, seeds, opts, args.interleaves)

    busy_after = civvis_processes()
    world = (f"the site's stock opening world, {opts['turns']}t, a state "
             f"document every frame"
             if args.workload == "site" else
             f"{opts['players']}p {opts['width']}x{opts['height']} "
             f"{opts['city_states']}CS {opts['turns']}t {opts['speed']} "
             f"{opts['map']}, --jobs 1")
    if args.workload == "tournament":
        world = f"gene_screen, independent genomes, {TOURNAMENT_ROTATION}, {world}"
    print(f"seeds {seeds[0]}..{seeds[-1]} ({len(seeds)} games x "
          f"{result['interleaves']} interleave(s) = {len(result['deltas'])} "
          f"pairs), {world}")
    print(f"  load average {result['load']['start']:.2f} at start, "
          f"{result['load']['peak']:.2f} peak, {result['load']['end']:.2f} at end"
          + (f"; {busy_before}/{busy_after} other CIVVIS process(es) before/after"
             if busy_before or busy_after else ""))
    for arm in ("baseline", "candidate"):
        print(f"  {arm:<9} {result['totals'][arm]:8.2f}s user CPU / "
              f"{result['turns'][arm]:5d} turns = "
              f"{result['per_turn'][arm]:.6f} s/turn")
    print(f"  {verdict(result, args.noise_floor)}")
    print(f"  {dispersion(result, args.budget)}")
    print(f"  {secondary(result)}")
    if counted(result):
        print(f"  {counted(result)}")
    # Only where a verdict is being handed down: that is the run whose log a
    # reviewer reads, and a by-hand reading asks for the site by name.
    if args.budget is not None and args.workload == "screen":
        for line in site_advisory(args.baseline, args.candidate, args.noise_floor):
            print(f"  {line}")

    if args.ledger_machine:
        ledger = load_ledger(args.ledger)
        print("  " + ledger_line(ledger, args.ledger_machine,
                                 result["per_turn"]["baseline"], shape,
                                 result["load"], args.ledger.is_file()))
        if args.record_ledger:
            row = record_reading(
                ledger, args.ledger_machine, result["totals"]["baseline"],
                result["turns"]["baseline"],
                commit=args.ledger_commit or head_commit(),
                note=args.note, load=result["load"],
                spread_pct=result["spread_pct"])
            ledger["shape"] = shape
            write_ledger(ledger, args.ledger)
            print(f"  recorded {json.dumps(row)} → {args.ledger}")

    if args.budget is None:
        return 1 if result["mismatched"] else 0

    if not over_budget(result, args.budget):
        print(f"  within the {args.budget:+.2f}% budget, per completed turn")
        if args.passed:
            write_passed(args.passed, result, args.budget)
        return 0

    print(f"  OVER BUDGET — the median pair is {result['median_pct']:+.2f}% per "
          f"completed turn, past the {args.budget:+.2f}% this run was allowed "
          f"to spend.")
    reason = acknowledged(os.environ.get(args.acknowledge_env or "", ""))
    if reason:
        print(f"  ACKNOWLEDGED in the pull request body: {reason}\n"
              f"  The cost stands and it is now written down, which is the "
              f"whole ask. Passing.")
        return 0
    if args.no_confirm:
        return 1

    # ⚠ The confirmation is what lets this be a blocking gate at all. A budget
    # tight enough to see a real 10% regression is loose enough that a burst of
    # host load can trip it, and a required check that fails at random is worse
    # than an advisory one — the fleet learns to ignore it, which is precisely
    # the state #2289 was written to leave behind. A second pass on a DISJOINT
    # block of seeds costs nothing on the ordinary run, because the ordinary
    # run never reaches this line.
    confirm_from = seeds[-1] + 1
    print(f"  confirming on a disjoint block, seeds {confirm_from}.."
          f"{confirm_from + len(seeds) - 1}, before failing the run")
    second = compare(args.baseline, args.candidate,
                     list(range(confirm_from, confirm_from + len(seeds))), opts,
                     args.interleaves)
    print(f"  confirmation: {verdict(second, args.noise_floor)}")
    print(f"  confirmation {dispersion(second, args.budget)}")
    if over_budget(second, args.budget):
        print(f"  CONFIRMED OVER BUDGET on both blocks "
              f"({result['median_pct']:+.2f}% then {second['median_pct']:+.2f}%). "
              f"Either the cost is not intended, or it is and the number belongs "
              f"in the PR body with the reason it is worth paying.")
        return 1
    print(f"  UNCONFIRMED — the second block read {second['median_pct']:+.2f}%, "
          f"inside budget. One block over and one under is a host, not a "
          f"regression; passing. Both numbers are above and both are in this log.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
