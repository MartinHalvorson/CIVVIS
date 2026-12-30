#!/usr/bin/env python3
"""Play a pinned CIVVIS seat against five original Deity AIs in the Mac lab.

    python3 tools/civ6_lab_seat.py d1 --bin ../base/target/release/civvis_orders --label base
    python3 tools/civ6_lab_seat.py d1 --bin ./target/release/civvis_orders --label change

Add `--victories-off VICTORY_DIPLOMATIC` to both for the roadmap's Deity target.
Both games start on turn one. civ6_lab_series.py plays a hundred such starts.
See docs/CIV6_LAB.md. These are private experiments.
"""

from __future__ import annotations

import argparse
import gzip
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import civ6_brain as brain
import civ6_civvis_climb as climb
import civ6_lab as lab
import civ6_play as play
import civ6_switches
import lane_force
from _common import sha256_file
from civ6_control import rival_mods, watch


#: Why a sound game was given up: somebody else came first. civ6_lab_series.py plays it again.
HALTED, SEAT_NEEDED = "operator halt", "another game needs the seat"
_GENE_RE = re.compile(r"[a-z0-9]+(?:-[a-z0-9]+)*")


def name(text: str) -> str:
    if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]{0,48}", text):
        raise argparse.ArgumentTypeError("use letters, digits, underscores and hyphens, starting with a letter or digit")
    return text


def gene_tags(text: str) -> list[str]:
    tags = [part.strip() for part in text.split(",") if part.strip()]
    if not tags or any(not _GENE_RE.fullmatch(tag) for tag in tags):
        raise argparse.ArgumentTypeError("expected comma-separated lowercase gene tags")
    return list(dict.fromkeys(tags))


def rival_mod_names(text: str) -> list[str]:
    try:
        names = rival_mods.parse_opponents(text)
    except ValueError as error:
        raise argparse.ArgumentTypeError(str(error)) from error
    if not names:
        raise argparse.ArgumentTypeError("name at least one rival AI mod")
    ids = [rival_mods.REGISTRY[name].mod_id.upper() for name in names if name in rival_mods.REGISTRY]
    if len(ids) != len(set(ids)):
        raise argparse.ArgumentTypeError("choose only one release of each rival AI mod")
    return names


def opponents_match(event: dict | None, requested: list[str]) -> bool:
    """A paired game needs the host's full active list, including any unexpected Workshop opponent."""
    ids = event.get("rival_mods") if isinstance(event, dict) else None
    return (isinstance(ids, list) and len(ids) == len(requested)
            and rival_mods.names_for_ids(ids, requested) == sorted(requested))


def forced_genes(base: list[str], added: list[str], withheld: list[str]) -> list[str]:
    """The exact list sent to the worker, shared with the series' duplicate-arm check."""
    excluded = set(withheld)
    return list(dict.fromkeys([*(tag for tag in base if tag not in excluded), *added]))


def victories_off(text: str) -> list[str]:
    """Civ VI's own names. The ladder ignores a name it does not know, but a
    pinned game must not quietly play under other rules than it was asked to."""
    off = play.parse_victories_off(text)
    named = [part for part in text.split(",") if part.strip()]
    if len(off) != len(named) or len(off) == len(play.VICTORY_TYPES):
        raise argparse.ArgumentTypeError(f"choose from {', '.join(play.VICTORY_TYPES)}, and leave one on")
    return off


def stop_worker(worker: subprocess.Popen) -> None:
    """Even a worker we never woke must reap its prewarmed decider."""
    worker.stdin.close()
    try:
        worker.wait(timeout=10)
    except subprocess.TimeoutExpired:
        worker.terminate()
        try:
            worker.wait(timeout=5)
        except subprocess.TimeoutExpired:
            worker.kill()
            worker.wait()


class Boards(watch.HotseatLogDemux):
    """Send every frame of the requested turn, then stop before the next board.

    The game announces a turn before it finishes replanning. By the time
    Player_Stats.csv advances the next board can already be in the same read.
    """

    def __init__(self, targets, until: int, **options):
        super().__init__(targets, **options)
        self.until = until
        self.finished = False

    def _extract_raw(self, line: str):
        if self.finished:
            return None, None, None
        tag, raw, decoded = super()._extract_raw(line)
        if tag and self.until < 250 and ('"kind":"state"' in raw or '"kind": "state"' in raw):
            board = decoded or json.loads(raw)
            if board["turn"] > self.until:
                self.finished = True
                return None, None, None
        return tag, raw, decoded


def policy_flags() -> list[str]:
    """Play both sides of a comparison with the same checkout's live policy.

    Use the climb's flags and value parsing. Neither the verification host's
    overrides nor the operator's environment should change a lab start.
    """
    path = climb.TREE_POLICY_FILE
    mode = climb.deal_sessions_mode(None, environ={}, path=path)
    return climb.DEAL_SESSION_FLAGS[mode] + [
        s.flag for s in civ6_switches.SWITCHES if climb.policy_switch(s.policy_key, None, environ={}, path=path)
    ]


class Seat(lab.Game):
    def __init__(self, args: argparse.Namespace, binary: Path):
        game = lab.job(args.home, f"+{args.start} - UNTIL={args.until} Difficulty=DIFFICULTY_DEITY")
        out = lab.LAB / "out" / "seats" / args.start / args.label
        super().__init__(args.home, out, None, args.until, start=args.start, setup=game.setup)
        self.label = f"CIVVIS {args.label}"
        self.binary = binary
        self.db = self.out.absolute() / "orders.sqlite"
        self.next_check = 0.0
        self.played: set[int] = set()
        self.batches: set[tuple[int, int]] = set()
        self.args = play.build_parser().parse_args([
            "--tag", self.out.name, "--leader", args.leader, "--difficulty", self.setup["Difficulty"],
            "--civvis-decides", "--civvis-bin", str(binary), "--civvis-victory", args.victory,
            "--civvis-refresh-seconds", "0", "--orders-db", str(self.db), "--export-state",
            "--max-turns", "250", "--tile-export-every", "4", "--combat-frames", "0",
            "--settler-escort-cap-sync", "--announcement-seconds", "0.05", "--era-announcement-seconds", "0.05",
            *policy_flags(),
        ])
        player_profile = getattr(args, "player_profile", False)
        with_genes = list(getattr(args, "with_genes", None) or [])
        without_genes = list(getattr(args, "without_genes", None) or [])
        rivals_list = list(getattr(args, "rival_mods", None) or [])
        if overlap := sorted(set(with_genes) & set(without_genes)):
            raise ValueError(f"cannot both force and withhold {', '.join(overlap)}")
        if player_profile:
            # The person-facing lane also includes deploy/hotseat-force-on.txt.
            # Resolve it exactly as the packaged planner's native comparator does.
            from workshop_lab_match import player_tags
            base_with = player_tags(binary, args.victory)
        else:
            base_with = lane_force.live_genome([], args.victory)
        self.args.civvis_without = without_genes
        self.args.rival_mods = rivals_list
        self.args.civvis_with = forced_genes(base_with, with_genes, without_genes)
        # The menu skips the size picker. Its handler sets this explicitly
        # (Base/Assets/UI/FrontEnd/GameSetupLogic.lua:791-815).
        self.majors, self.minors = play.MAP_SIZE_DEFAULTS[self.args.map_size]
        # The victories are plain settings here, as in a lab job. The seat's own
        # reading of Game.IsVictoryEnabled then has to agree on all six.
        off = self.args.victories_off = list(getattr(args, "victories_off", None) or [])
        self.setup["GameValues"] = {"CITY_STATE_COUNT": self.minors, **dict.fromkeys(off, False)}
        self.report = dict(start=args.start, label=args.label, leader=args.leader, victory=args.victory,
                           victories_off=off, until=args.until, checkout=brain.local_revision(lab.HERE.parent), binary_sha256=sha256_file(binary),
                           forced=self.args.civvis_with, setup=self.setup, seat=None, outcome=None, turns=0, applied=0,
                           verified=0, failed=0, verified_by_kind={}, failed_by_kind={}, policy_loaded=None, valid=False)
        if with_genes:
            self.report["with_genes"] = with_genes
        if without_genes:
            self.report["without_genes"] = without_genes
        if rivals_list:
            self.report["rival_mods"] = rivals_list
        if player_profile:
            self.report["player_profile"] = True
        self.fault = None

    def prepare(self) -> None:
        super().prepare()
        if lab.BROKEN_OFF.is_set():
            return
        if self.args.rival_mods:
            mods = self.root / lab.DOCUMENTS / "Mods"
            rivals = self.args.rival_mods
            # parse_opponents permits either CIVVIS build only on its own.
            if rivals[0] in (rival_mods.OWN_NAME, rival_mods.TRIAL_NAME):
                rival_mods.sync(mods, [], own=rivals[0] == rival_mods.OWN_NAME, trial=rivals[0] == rival_mods.TRIAL_NAME)
            else:
                rival_mods.sync(mods, rivals)
            (self.root / lab.OPTIONS / "Mods.sqlite").unlink(missing_ok=True)
        if not self.report.get("player_profile"):
            return
        # A first meeting on an AI turn can park the Mac UI in the lab's
        # interface-only mode. Keep normal rendering in this home only.
        options = self.root / lab.OPTIONS / "GraphicsOptions.txt"
        if lab.set_options(options, {"UIOnlyRendering": 0}):
            raise RuntimeError("no UIOnlyRendering setting in the private lab home")
        self.report["ui_only_rendering"] = False

    def controller_config(self) -> dict:
        self.report["arms"] = play.apply_tree_mod_arms(self.args)
        self.report["shipped_mod_genes"] = play.apply_shipped_mod_genes(self.args)
        config = {**play.build_config(self.args), **self.setup, "LabSeatHandoff": True}
        self.report["policy"] = {"DealSessions": config["DealSessions"], **civ6_switches.config(self.args)}
        return config

    def event(self, tag: str, event: dict) -> None:
        # The demultiplexer keeps large state and map rows on disk. Only the
        # game's own acknowledgements count, never the worker's intentions.
        kind = event.get("kind")
        if kind == "loaded" and event.get("ctx") == "agent":
            loaded = {"DealSessions": event.get("deal_sessions"),
                      **{s.key: event.get(s.name) for s in civ6_switches.SWITCHES}}
            self.report["policy_loaded"] = loaded
            drift = [key for key, value in self.report["policy"].items()
                     if type(loaded[key]) is not type(value) or loaded[key] != value]
            if drift:
                self.fault = f"wrong policy in game: {', '.join(drift)}"
        elif kind == "seat":
            self.report["seat"] = event
            wanted = dict(local_player=0, is_human=True, players=self.majors, city_states=self.minors,
                          leader=self.args.leader, max_turns=self.args.max_turns, order_queue=True,
                          victories={v.removeprefix("VICTORY_").lower(): v not in self.args.victories_off
                                     for v in play.VICTORY_TYPES},
                          map_seed=self.setup["MapSeed"], game_seed=self.setup["GameSeed"])
            drift = [f"{key}={event.get(key)} (asked for {value})" for key, value in wanted.items()
                     if event.get(key) != value]
            if not opponents_match(event, self.args.rival_mods):
                drift.append(f"rival_mods={event.get('rival_mods')} (asked for {self.args.rival_mods})")
            if drift or play.seat_matches_requested(event, self.args) != (True, True, True):
                self.fault = "wrong seat, check seat.json" + (f": {', '.join(drift)}" if drift else "")
        elif kind == "turn":
            self.played.add(event.get("turn"))
            self.report["turns"] = len(self.played)
            if event.get("orders_source") != "civvis":
                self.fault = f"turn {event.get('turn')} used {event.get('orders_source')} orders"
        elif kind == "orders":
            if event.get("source") != "civvis":
                self.fault = f"orders from {event.get('source')} on turn {event.get('turn')}"
            self.batches.add((event.get("turn"), event.get("frame", 0)))
            self.report["applied"] += event.get("applied") or 0
        elif kind in ("order_verified", "order_failed"):
            status = kind.removeprefix("order_")
            self.report[status] += 1
            by_kind = self.report[status + "_by_kind"]
            order = event.get("order_kind") or "unknown"
            by_kind[order] = by_kind.get(order, 0) + 1
        elif play.is_terminal_result(event) and not self.report["outcome"]:
            self.report["outcome"] = event

    def verify(self, ending: str) -> None:
        if self.fault:
            raise RuntimeError(self.fault)
        outcome = self.report["outcome"]
        if not outcome and (not ending.startswith("turn ") or self.until == 250):
            raise RuntimeError(f"{ending} without a result")
        if not self.report["seat"] or not self.played or not self.report["applied"]:
            raise RuntimeError("no evidence of a CIVVIS seat playing")
        if not self.report["policy_loaded"]:
            raise RuntimeError("no policy readback from the agent")
        # A result can arrive before our turn begins. Earlier turns need
        # both a host acknowledgement and a recorded decision.
        last = outcome["turn"] - 1 if outcome else self.until
        missed = set(range(1, last + 1)) - self.played
        if missed:
            raise RuntimeError(f"no host acknowledgement on turn {min(missed)}")
        answered = set()
        with (self.out / "decisions.jsonl").open() as trace:
            for line in trace:
                reply = json.loads(line)
                if reply["binary_on_disk_sha256"] != self.report["binary_sha256"] or reply["run"] != self.args.tag:
                    raise RuntimeError("decision came from a different build or run")
                answer = reply["decision"]
                if answer["turn"] > self.until:
                    raise RuntimeError(f"decision past the cutoff on turn {answer['turn']}")
                answered.add((answer["turn"], answer["frame"]))
        # A late replan can be interrupted by a victory. On a completed
        # turn every reply, including frame zero, must reach the host.
        expected = {(t, 0) for t in range(1, last + 1)}
        expected.update((t, f) for t, f in answered if t <= last)
        if unheard := expected - self.batches:
            raise RuntimeError(f"missing host batch for {min(unheard)}")
        # A dead decider can leave an empty SQLite batch with source
        # 'civvis'. A deliberately empty answer has a trace of its own.
        missing = self.batches - answered
        if missing or self.played - {turn for turn, _ in answered}:
            raise RuntimeError(f"missing decision for {min(missing) if missing else 'a completed turn'}")
        self.report["batches"] = len(self.batches)

    def wait(self, seconds: float) -> None:
        watch.relay_for([self.bridge], seconds)
        if self.worker.poll() is not None:
            raise RuntimeError(f"decision worker exited ({self.worker.returncode}), check brain.log")
        if self.fault:
            raise RuntimeError(self.fault)
        if lab.gamelock.operator_halt_description():
            raise RuntimeError(HALTED)
        if time.monotonic() >= self.next_check:
            self.next_check = time.monotonic() + 8
            if None in lab.open_games().values() or lab.hold_seat():
                raise RuntimeError(SEAT_NEEDED)

    def result(self, turn: int) -> str | None:
        outcome = self.report["outcome"]
        if outcome:
            return f"{outcome['kind']} on turn {outcome.get('turn', turn)}"
        return None

    def turn(self) -> int:
        # Stop before the controller falls back while waiting for an answer
        # to the first board beyond the cutoff.
        return self.until + 1 if self.bridge.finished else super().turn()

    def collect(self) -> None:
        # The relay has already written this seat's events. Leave the full
        # Automation.log in the scratch home instead of reading it into RAM.
        for path in self.logs.glob("*.csv"):
            shutil.copy2(path, self.out / path.name)

    def _play(self, place) -> str:
        brain.connect(self.db).close()
        command = play.supervised_brain_command(self.args, self.out, self.db, self.binary)
        command += ["--prewarm", "--wake-stdin", "--exit-on-stdin-eof"]
        with (self.out / "brain.log").open("w") as log:
            self.worker = subprocess.Popen(command, stdin=subprocess.PIPE, bufsize=0, stdout=log,
                                           stderr=subprocess.STDOUT, start_new_session=True)
        try:
            self.bridge = Boards({self.args.tag: self.out}, self.until, log_path=self.logs / "Automation.log",
                                 on_wake=lambda _: self.worker.stdin.write(b"\n"), on_event=self.event)
            try:
                ending = super()._play(place)
                self.bridge.pump()
            finally:
                self.bridge.close()
        finally:
            stop_worker(self.worker)
        if self.worker.returncode or self.fault:
            raise RuntimeError(self.fault or "decision worker failed, check brain.log")
        return ending

    def run(self) -> None:
        genes = self.args.civvis_with
        accepted, notes = lane_force.armed(self.binary, [], self.args.civvis_without, genes)
        if accepted != genes:
            raise RuntimeError(f"the binary cannot play this checkout's genes: {' '.join(notes)}")
        self.out.mkdir(parents=True)
        report = self.out / "seat.json"
        report.write_text(json.dumps(self.report, indent=1))
        try:
            ending = self.play()
            self.report["ending"] = ending
            self.verify(ending)
            events_file = self.out / "events.jsonl"
            if events_file.is_file():
                import civ6_ladder

                marks = civ6_ladder.economy_marks(events_file)
                if marks:
                    self.report["economy_marks"] = marks
            self.report["valid"] = True
        except (Exception, KeyboardInterrupt) as error:
            self.report["error"] = str(error) or type(error).__name__
            raise
        finally:
            self.stop()
            report.write_text(json.dumps(self.report, indent=1))
            events = self.out / "events.jsonl"
            if events.exists():
                with events.open("rb") as src, gzip.open(events.with_suffix(".jsonl.gz"), "wb", compresslevel=2) as dst:
                    shutil.copyfileobj(src, dst)
                events.unlink()
        print(f"{self.out}: {self.report['applied']} applied, {self.report['verified']} verified, "
              f"{self.report['failed']} failed", flush=True)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("start", type=name, help="map name, also sets both seeds")
    ap.add_argument("--bin", required=True, type=Path, help="civvis_orders executable")
    ap.add_argument("--label", required=True, type=name, help="one result directory per build and start")
    ap.add_argument("--leader", default=play.ROMAN_LEADER)
    ap.add_argument("--victory", choices=play.VICTORY_LANES, default="civvis")
    ap.add_argument("--victories-off", type=victories_off, default=[], metavar="VICTORY_A,VICTORY_B",
                    help="victories nobody can win in this game (default: all six stay on)")
    ap.add_argument("--with", dest="with_genes", type=gene_tags, default=[], metavar="GENE_A,GENE_B",
                    help="additional treatments to force on for this arm")
    ap.add_argument("--without", dest="without_genes", type=gene_tags, default=[], metavar="GENE_A,GENE_B",
                    help="treatments to withhold for this arm")
    ap.add_argument("--rival-mods", type=rival_mod_names, default=[], metavar="MOD_A,MOD_B",
                    help="fetched rival AI mods to enable in the private lab home (e.g. rhai-5)")
    ap.add_argument("--player-profile", action="store_true",
                    help="use the player game's lane for a packaged comparison (default: live lab policy)")
    ap.add_argument("--until", type=int, default=250)
    ap.add_argument("--home", type=int, default=1)
    args = ap.parse_args(argv)
    if overlap := sorted(set(args.with_genes) & set(args.without_genes)):
        ap.error(f"cannot both force and withhold {', '.join(overlap)}")
    if sys.platform != "darwin":
        ap.error("the lab starts the macOS build of the game")
    if args.home < 1 or not 1 <= args.until <= 250:
        ap.error("choose a positive home and a turn from 1 to 250")
    if climb.LANE_VICTORIES.get(args.victory) in args.victories_off:
        ap.error(f"the {args.victory} victory is off in this game")
    if not args.bin.is_file() or not os.access(args.bin, os.X_OK):
        ap.error("--bin needs an executable file")
    lab.require_notice(Path.home() / lab.OPTIONS)
    if halt := lab.gamelock.operator_halt_description():
        ap.error(halt)
    if args.home in lab.open_games().values():
        ap.error("this home has an open game, choose another --home")
    home = lab.claim_home(args.home)
    if home is None:
        ap.error("this home belongs to another run, choose another --home")
    signal.signal(signal.SIGTERM, lab.interrupt)
    try:
        with home, tempfile.TemporaryDirectory() as folder:
            pinned = Path(folder) / "civvis_orders"
            shutil.copy2(args.bin, pinned)
            Seat(args, pinned).run()
    finally:
        lab.leave_seat()
    return 0


if __name__ == "__main__":
    sys.exit(main())
