#!/usr/bin/env python3
"""Play a pinned series of whole Deity games in the Mac lab, and count the wins.

    python3 tools/civ6_lab_series.py play nodiplo --games 100 --parallel 6 \\
        --victories-off VICTORY_DIPLOMATIC --victory religious \\
        --arm base=../base/target/release/civvis_orders --arm change=./target/release/civvis_orders
    python3 tools/civ6_lab_series.py play nodiplo --parallel 6     # go on with it after a stop
    python3 tools/civ6_lab_series.py read nodiplo

The first call writes the plan and copies the builds. Every later one plays that plan and
nothing else, so a series of days cannot drift. Each game is a civ6_lab_seat.py of its own.
With two arms both play every start, and `read` compares them start by start. One arm is a
baseline. See docs/CIV6_LAB.md. These are private experiments.
"""

from __future__ import annotations

import argparse
import json
import shutil
import signal
import statistics
import subprocess
import sys
import threading
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civ6_brain as brain  # noqa: E402
import civ6_civvis_climb as climb  # noqa: E402
import civ6_lab as lab  # noqa: E402
import civ6_lab_seat as seat  # noqa: E402
import civ6_play as play  # noqa: E402
import live_screen  # noqa: E402
from _common import sha256_file  # noqa: E402
from civ6_lab_wins import sign_test  # noqa: E402
from live_status import wilson  # noqa: E402

#: A game that breaks is played again. One that breaks this often stays out of the count, and is named.
TRIES = 3
#: These end a sound game, so they use up none of its tries.
STOPPED = (seat.HALTED, seat.SEAT_NEEDED, "KeyboardInterrupt", "broken off without a result")


def folder(name: str) -> Path:
    return lab.LAB / "out" / "series" / name


def arm(text: str) -> tuple[str, Path, list[str], list[str]]:
    label, equals, rest = text.partition("=")
    if not equals:
        raise argparse.ArgumentTypeError(f"{text!r} is not LABEL=FILE[:+gene,-gene]")
    path_text, sep, spec = rest.rpartition(":")
    if sep and spec[:1] in ("+", "-"):
        with_genes: list[str] = []
        without_genes: list[str] = []
        for token in (part.strip() for part in spec.split(",") if part.strip()):
            if token[:1] not in ("+", "-") or len(token) < 2:
                raise argparse.ArgumentTypeError(f"{token!r} in {text!r} must start with + or -")
            parsed = seat.gene_tags(token[1:])
            target = with_genes if token[0] == "+" else without_genes
            for tag in parsed:
                if tag not in target:
                    target.append(tag)
        if overlap := sorted(set(with_genes) & set(without_genes)):
            raise argparse.ArgumentTypeError(f"{text!r} both forces and withholds {', '.join(overlap)}")
    else:
        path_text, with_genes, without_genes = rest, [], []
    if not Path(path_text).is_file():
        raise argparse.ArgumentTypeError(f"{text!r} is not LABEL=FILE")
    return seat.name(label), Path(path_text), with_genes, without_genes


def make_plan(args: argparse.Namespace) -> dict:
    """Fix everything a game depends on, the executables included: a rebuilt target must not change an arm."""
    parsed_arms = [
        (label, binary, list(item[2]) if len(item) > 2 else [], list(item[3]) if len(item) > 3 else [])
        for item in args.arm
        for label, binary in [(item[0], item[1])]
    ]
    arms = {label: sha256_file(binary) for label, binary, _, _ in parsed_arms}
    base = seat.lane_force.live_genome([], args.victory)
    signatures = {(arms[label], frozenset(seat.forced_genes(base, w, wo)), frozenset(wo))
                  for label, _, w, wo in parsed_arms}
    if len(arms) != len(parsed_arms) or len(signatures) != len(parsed_arms):
        raise ValueError("every arm needs a label and a build of its own (or distinct +/-gene treatments)")
    root = folder(args.name)
    (root / "bin").mkdir(parents=True)
    for label, binary, _, _ in parsed_arms:
        shutil.copy2(binary, root / "bin" / label)
    plan = dict(name=args.name, games=args.games, arms=arms, leaders=args.leaders, victory=args.victory,
                victories_off=args.victories_off, checkout=brain.local_revision(lab.HERE.parent))
    arm_genes = {label: {"with": w, "without": wo} for label, _, w, wo in parsed_arms if w or wo}
    if arm_genes:
        plan["arm_genes"] = arm_genes
    rival_mods = list(getattr(args, "rival_mods", None) or [])
    if rival_mods:
        plan["rival_mods"] = rival_mods
    (root / "plan.json").write_text(json.dumps(plan, indent=1))
    return plan


def load_plan(name: str) -> dict:
    return json.loads((folder(name) / "plan.json").read_text())


def games(plan: dict) -> list[dict]:
    """Both arms of a start one after the other, so a series stopped early is still made of pairs. The arm that
    goes first changes from start to start."""
    listed = []
    for number in range(1, plan["games"] + 1):
        labels = list(plan["arms"])
        turn = (number - 1) % len(labels)
        listed.extend(dict(start=f"{plan['name']}-{number:03d}", label=label,
                           leader=plan["leaders"][(number - 1) % len(plan["leaders"])])
                      for label in labels[turn:] + labels[:turn])
    return listed


def out(game: dict) -> Path:
    return lab.LAB / "out" / "seats" / game["start"] / game["label"]


def result(plan: dict, game: dict) -> dict | None:
    """What a game proved: None before it was played, `why` when it cannot count. The seat runner has
    already compared the settings, seeds and orders with the game's own report."""
    try:
        report = json.loads((out(game) / "seat.json").read_text())
    except FileNotFoundError:
        return None
    asked = dict(start=game["start"], label=game["label"], leader=game["leader"], victory=plan["victory"],
                 victories_off=plan["victories_off"], until=250, binary_sha256=plan["arms"][game["label"]],
                 checkout=plan["checkout"])
    other = [key for key, value in asked.items() if report.get(key) != value]
    arm_cfg = (plan.get("arm_genes") or {}).get(game["label"]) or {}
    if (report.get("with_genes") or []) != (arm_cfg.get("with") or []):
        other.append("with_genes")
    if (report.get("without_genes") or []) != (arm_cfg.get("without") or []):
        other.append("without_genes")
    if (report.get("rival_mods") or []) != (plan.get("rival_mods") or []):
        other.append("rival_mods")
    if other:
        return dict(why=f"not this plan's game ({', '.join(other)})")
    end = report["outcome"]
    if not report["valid"] or not end:
        return dict(why=report.get("error") or "no result")
    if plan.get("rival_mods") and not seat.opponents_match(report.get("seat"), plan["rival_mods"]):
        return dict(why="seat did not confirm the planned rival_mods")
    won = end["kind"] == "victory" and end["won"] is True
    how = end["victory_type"].removeprefix("VICTORY_").capitalize() if end["kind"] == "victory" else "eliminated"
    row = dict(won=won, how=how, turn=end["turn"])
    marks = report.get("economy_marks") if isinstance(report.get("economy_marks"), dict) else None
    graded = live_screen.grade(won, end["turn"], marks)
    if graded is not None:
        row["grade"] = graded
    if marks is not None:
        t100 = (marks.get("100") or {}).get("production") if isinstance(marks.get("100"), dict) else None
        if isinstance(t100, (int, float)) and not isinstance(t100, bool):
            row["t100_production"] = float(t100)
    return row


def broken(game: dict) -> int:
    return len(list(out(game).parent.glob(f"{game['label']}.broken-*")))


def set_aside(game: dict, why: str) -> None:
    """Keep the attempt beside the next one, under a name that says whether it counts against the game."""
    here, kind = out(game), "stopped" if why in STOPPED else "broken"
    number = 1
    while (aside := here.with_name(f"{here.name}.{kind}-{number}")).exists():
        number += 1
    here.rename(aside)


def play_series(plan: dict, parallel: int, first: int) -> int:
    """Play what is missing. Returns how many games of the plan still have no result."""
    waiting, lock, stopped, children = games(plan), threading.Lock(), threading.Event(), {}

    def worker(home: int) -> None:
        while not stopped.is_set():
            with lock:
                game = waiting.pop(0) if waiting else None
            if game is None:
                return
            command = [sys.executable, str(lab.HERE / "civ6_lab_seat.py"), game["start"], "--label", game["label"],
                       "--bin", str(folder(plan["name"]) / "bin" / game["label"]), "--leader", game["leader"],
                       "--victory", plan["victory"], "--home", str(home)]
            if plan["victories_off"]:
                command += ["--victories-off", ",".join(plan["victories_off"])]
            arm_cfg = (plan.get("arm_genes") or {}).get(game["label"]) or {}
            if arm_cfg.get("with"):
                command += ["--with", ",".join(arm_cfg["with"])]
            if arm_cfg.get("without"):
                command += ["--without", ",".join(arm_cfg["without"])]
            if plan.get("rival_mods"):
                command += ["--rival-mods", ",".join(plan["rival_mods"])]
            while not stopped.is_set():
                if played := result(plan, game):
                    why = played.get("why")
                    if why is None or why not in STOPPED and broken(game) + 1 >= TRIES:
                        break
                    set_aside(game, why)
                # A session of its own: Ctrl-C reaches it once, from the handler below, and it stops its game.
                with lock:
                    if stopped.is_set():
                        return
                    children[home] = subprocess.Popen(command, start_new_session=True)
                children[home].wait()
                if not out(game).exists():
                    # Refused before the game (a halt, a home in use): the next one would be refused as well.
                    print(f"[{home}] stops: {game['start']} {game['label']} did not start", flush=True)
                    return

    threads = [threading.Thread(target=worker, args=(home,), daemon=True) for home in range(first, first + parallel)]
    for thread in threads:
        thread.start()
    try:
        for thread in threads:
            while thread.is_alive():
                thread.join(timeout=1)
    except KeyboardInterrupt:
        with lock:
            stopped.set()
        for child in children.values():
            if child.poll() is None:
                child.send_signal(signal.SIGTERM)
        for thread in threads:
            thread.join(timeout=60)
    return sum("why" in (result(plan, game) or {"why": "not played"}) for game in games(plan))


def report(plan: dict) -> dict:
    """Each arm's record, then the starts that both the first arm and another one finished."""
    played = {(game["start"], game["label"]): result(plan, game) for game in games(plan)}
    left_out = {f"{start} {label}": row["why"] for (start, label), row in played.items() if row and "why" in row}
    done = {key: row for key, row in played.items() if row and "why" not in row}
    arms = {}
    for label in plan["arms"]:
        rows = [row for (_, of), row in done.items() if of == label]
        wins = [row for row in rows if row["won"]]
        arms[label] = dict(games=len(rows), wins=len(wins), interval=wilson(len(wins), len(rows)),
                           won_by=Counter(row["how"] for row in wins),
                           lost_to=Counter(row["how"] for row in rows if not row["won"]),
                           won_turn=statistics.median(row["turn"] for row in wins) if wins else None)
        if grades := [row["grade"] for row in rows if "grade" in row]:
            arms[label]["mean_grade"] = statistics.mean(grades)
        if t100s := [row["t100_production"] for row in rows if "t100_production" in row]:
            arms[label]["median_t100_production"] = statistics.median(t100s)
    base, *others = plan["arms"]
    pairs = {}
    for label in others:
        both = [(done[start, base]["won"], done[start, label]["won"]) for start in sorted({key[0] for key in done})
                if (start, base) in done and (start, label) in done]
        gains, losses = both.count((False, True)), both.count((True, False))
        pairs[label] = dict(starts=len(both), gains=gains, losses=losses, p=sign_test(gains, losses))
        graded_deltas = [done[start, label]["grade"] - done[start, base]["grade"]
                         for start in sorted({key[0] for key in done})
                         if (start, base) in done and (start, label) in done
                         and "grade" in done[start, base] and "grade" in done[start, label]]
        if graded_deltas:
            pairs[label]["graded_starts"] = len(graded_deltas)
            pairs[label]["grade_delta"] = statistics.mean(graded_deltas)
    return dict(plan=plan, arms=arms, pairs=pairs, left_out=left_out, missing=len(played) - len(done) - len(left_out))


def show(found: dict) -> str:
    plan = found["plan"]
    off = ", ".join(plan["victories_off"]) or "none"
    lines = [f"{plan['name']}: {plan['games']} starts, lane {plan['victory']}, victories off: {off}",
             "arm                 games   wins   rate   95%          median win   won by / lost to"]
    if plan.get("rival_mods"):
        lines[0] += f", rivals: {', '.join(plan['rival_mods'])}"
    for label, row in found["arms"].items():
        rate = f"{row['wins'] / row['games']:6.0%}   {row['interval'][0]:.0%} to {row['interval'][1]:.0%}" if row["games"] else "     -   -"
        ways = " / ".join(", ".join(f"{how} {n}" for how, n in row[side].most_common()) or "-" for side in ("won_by", "lost_to"))
        turn = f"turn {row['won_turn']:g}" if row["wins"] else "-"
        lines.append(f"{label:18s}{row['games']:7d}{row['wins']:7d} {rate:22s}{turn:>10s}   {ways}")
        extras = [*( [f"grade {row['mean_grade']:.3f}"] if "mean_grade" in row else [] ),
                  *( [f"t100 prod {row['median_t100_production']:.0f}"] if "median_t100_production" in row else [] )]
        if extras:
            lines[-1] += f"  [{', '.join(extras)}]"
    base = next(iter(plan["arms"]))
    lines.extend(f"{label} against {base} on {row['starts']} starts both finished: won {row['gains']} that {base} lost, "
                 f"lost {row['losses']} that it won (paired p {row['p']:.3g})" for label, row in found["pairs"].items())
    for idx, (label, row) in enumerate(found["pairs"].items(), start=len(lines) - len(found["pairs"])):
        if "grade_delta" in row:
            lines[idx] = lines[idx][:-1] + f", mean grade {row['grade_delta']:+.3f} ({row['graded_starts']} graded))"
    lines.extend(f"left out: {game}: {why}" for game, why in found["left_out"].items())
    if found["missing"]:
        lines.append(f"{found['missing']} games not played yet")
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="what", required=True)
    go = sub.add_parser("play", help="start a series, or go on with one")
    go.add_argument("name", type=seat.name, help="also names the starts, and so sets their seeds")
    go.add_argument("--arm", type=arm, action="append", default=[], metavar="LABEL=FILE[:+GENE,-GENE]",
                    help="a civvis_orders build with optional gene changes. The first arm is the base")
    go.add_argument("--games", type=int, help="starts to play, each once by every arm")
    go.add_argument("--leaders", type=lambda text: text.split(","), default=[play.ROMAN_LEADER], help="dealt to the starts in turn")
    go.add_argument("--victory", choices=play.VICTORY_LANES, default="civvis")
    go.add_argument("--victories-off", type=seat.victories_off, default=[], metavar="VICTORY_A,VICTORY_B")
    go.add_argument("--rival-mods", type=seat.rival_mod_names, default=[], metavar="MOD_A,MOD_B",
                    help="fetched rival AI mods for every start in the series (e.g. rhai-5)")
    go.add_argument("--parallel", type=int, default=1)
    go.add_argument("--first", type=int, default=1, help="the number of the first home (another run takes others)")
    see = sub.add_parser("read", help="count the games that were played")
    see.add_argument("name", type=seat.name)
    see.add_argument("--json", action="store_true")
    args = ap.parse_args(argv)
    planned = (folder(args.name) / "plan.json").is_file()
    if args.what == "read":
        if not planned:
            ap.error(f"no series {args.name}")
        found = report(load_plan(args.name))
        print(json.dumps(found, indent=1) if args.json else show(found))
        return 0
    if sys.platform != "darwin":
        ap.error("the lab starts the macOS build of the game")
    if args.parallel < 1 or args.first < 1:
        ap.error("choose positive --parallel and --first")
    if planned:
        plan = load_plan(args.name)
        if args.arm or args.games:
            ap.error(f"{args.name} has a plan already: go on with it without --arm and --games, or choose another name")
        if args.rival_mods and args.rival_mods != plan.get("rival_mods", []):
            ap.error(f"{args.name} already has different rival mods. Choose another series name to change them")
        if plan["checkout"] != brain.local_revision(lab.HERE.parent):
            ap.error(f"this series belongs to checkout {plan['checkout']}, whose policy and genes its games play")
    else:
        if not args.arm or not args.games or args.games < 1:
            ap.error("a new series needs --games and an --arm for each build")
        if climb.LANE_VICTORIES.get(args.victory) in args.victories_off:
            ap.error(f"the {args.victory} victory is off in these games")
        try:
            plan = make_plan(args)
        except ValueError as error:
            ap.error(str(error))
    signal.signal(signal.SIGTERM, lab.interrupt)
    unplayed = play_series(plan, args.parallel, args.first)
    print(show(report(plan)))
    return int(bool(unplayed))


if __name__ == "__main__":
    sys.exit(main())
