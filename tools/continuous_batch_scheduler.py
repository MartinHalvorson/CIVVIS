#!/usr/bin/env python3
"""Run and publish fail-closed completed-game gene-screen rotations.

This is deliberately stricter than a shell loop around ``gene_screen``.  A
six-major all-seats game writes six ``kind: game`` JSONL records, so a physical
line count is not a game count.  The scheduler only crosses its rotation
boundary after :mod:`continuous_screen_status` has proved every seat group is
complete and after the frozen analyzer says the same thing.

One durable state file owns the sequence.  It reserves a seed range *before*
starting a segment, persists the next seed before invoking the binary, and
never reuses the unused tail of an interrupted segment.  It also refuses to
start the next batch until the completed batch has been published through a
fresh isolated CIVVIS task and its green squash PR.  That is intentionally
slower than an optimistic loop: a table that was not safely published must not
be represented by a silently advancing tournament.

The game command has one profile flag, the victories each game closes
(``--victory-mask``; the documented cycle unless told otherwise).  Otherwise it
only sets the standard screen's game count, target count, fresh seed, output
path, and worker cap (floor 85% of logical cores, or ``--cpu-share`` percent of
them).  Each batch pins a detached clean ``origin/main``
source worktree and its release binary; the next batch refreshes that source
only after the previous table publication has merged.

While games run, ``status.json`` and the durable completed counts refresh
every ten seconds. A transient incomplete row is recorded in
``progress-error.json`` without interrupting the game writer. Publication
checks save complete stdout/stderr under the batch's ``logs/`` directory and
checkpoint successful checks against HEAD, base, diff, and report content;
an unchanged retry resumes at the failed check.
Use ``run --stop-after-publish`` for a bounded tournament that publishes its
own result and exits after the merge, including after a service restart.

``run --overlap-publication`` is the one opt-in exception to waiting for the
merge. At the boundary the complete batch moves, with its rows, into a state
directory of its own (``publishing/<batch>/``), before its analysis. The
scheduler's own ``run --stop-after-publish`` analyses and publishes it there in
the background (``publish``, for a batch a deadline already froze), one at a
time and in order, and the next batch starts at once on ``origin/main`` as it
stands before that merge, from a binary a background ``prebuild`` built
before the boundary (``next-source.json``). Its games therefore play the
deployment genome of one update earlier. Nothing is silent: ``status`` lists every batch handed off and
its stage, and a publication that stops short of its merge is retried (it is
idempotent) every ``PUBLICATION_RETRY_SECONDS``. Measured why on 2026-12-10:
a 10,000-game batch took 5.5 h of play on mbp-m4-max-128-1, and its boundary
(about 9 min of analysis, at least 40 min of CI and merge, then the next pinned
build) left every core idle for over an hour. A failed CI run made that gap
unbounded: #6809 was blocked from 2026-12-07.

A machine shared with other work sets ``--machine-cpu-ceiling``: the
scheduler then measures the whole host's CPU every two seconds and gives its
own games what is left under the ceiling.  A segment played by several
one-thread worker processes runs that many WHOLE workers and stops the rest;
a segment that is one process is paused (SIGSTOP/SIGCONT in half-second
slices) for part of each window.  ``--beside NAME=PERCENT`` names work the
games stand further back for while it runs, and ``--beside-script
PATH=PERCENT`` does the same for a script, running or still waiting its turn.
It only ever signals the group it launched or re-adopted, and always resumes
it on release, restart or SIGTERM.
``--progress-minutes`` prints one progress line (this batch and all batches
served by the state directory) to the service log at that cadence.
"""
from __future__ import annotations

import argparse
import collections
import copy
import ctypes
import datetime as dt
import fcntl
import hashlib
import json
import math
import os
import re
import secrets
import shutil
import signal
import subprocess
import sys
import threading
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Iterable

import self_play_hold
from _common import sha256_file
from civ6_env import pid_alive as process_is_alive
from continuous_screen_status import (IncrementalSummary, LedgerError, STANDARD_TABLE, summarize,
                                      table_of, validate_analysis)


ROOT = Path(__file__).resolve().parent.parent
# The script a child of the daemon runs: a handed-off publication's
# ``run --stop-after-publish``/``publish`` and the ``prebuild``. This file,
# unless a wrapper that imports this module and patches it (a host's own
# publication step, say) sets its own path here, so that its children are
# patched the same way. Without it they ran this file unpatched: on
# mbp-m4-max-128-1 (2026-12-11) a wrapper that publishes under an evidence
# floor could not use --overlap-publication, whose children would have
# published under the stock rule, so every boundary there idled through the
# analysis, the publication's CI and the next pinned build.
CHILD_ENTRYPOINT = Path(__file__).resolve()
SCHEMA = "continuous_batch_scheduler/v1"
CONTINUOUS_BATCH_TIMING_SCHEMA = "continuous_batch_timing/v1"
CONTINUOUS_BATCH_DEADLINE_SCHEMA = "continuous_batch_deadline/v1"

# ``tools/genes.py write`` deliberately updates the ranking table, its
# supporting evidence, and the generated default-selection mirror. Keep this
# one explicit list shared by the ownership claim, changed-path guard, and
# staging command: a new generated artifact must be reviewed here instead of
# being silently swept into a publication.
PUBLICATION_GENERATED_FILES = (
    "docs/gene_ledger.json",
    "GENE_HEURISTIC_RANKING.md",
    "docs/GENE_RANKING_EVIDENCE.md",
    "src/ai/advanced/genes.rs",
    # ⚠ Added 2026-08-26 after #2584 made `genes.py write` record the compute
    # bill in the same command that moves the genome. The guard below is
    # fail-closed, so from that merge until this one EVERY continuous batch
    # publication on EVERY machine refused with "publishing a report would
    # change an unexpected path: tools/genome_cost_floor.json". That is the
    # guard working; what failed is that this tuple is maintained by hand in
    # one file while the writer lives in another.
    # `the_guard_knows_every_path_genes_py_write_records` now derives the
    # expected set from the writers' own path constants instead.
    "tools/genome_cost_floor.json",
)
# Not written by ``genes.py write`` but by the publication itself, so kept out
# of the tuple above (which must equal exactly what that writer records):
# ``tools/gene_fires.py --prune-proven`` deletes the fire waivers the new
# report proves. ⚠ 2026-10-25: the 0cea report was the first screen with rows
# for 223 waived genes; every scheduler check passed, and CI's ratchet then
# failed the publication on "223 waivers have outlived their reason".
PUBLICATION_PRUNED_FILES = ("tools/gene_fire_waivers.json",)
# What the batch's seats said they were doing, turn by turn, which the site's
# Civ AI Interpretability page draws (``refresh_plans``). The rows are only on
# the machine that played them, so nobody else can refresh it: from 2026-11-21
# to 2026-12-22 the page told of one build's 1,044 games while 150 later
# batches were published.
PUBLICATION_PLANS_FILE = "data/interpretability/self_play_plans.json"
# Everything a publication may change besides its report.
PUBLICATION_WRITTEN_FILES = (
    *PUBLICATION_GENERATED_FILES, *PUBLICATION_PRUNED_FILES, PUBLICATION_PLANS_FILE)
STANDARD_PLAYERS = 6
DEFAULT_GOAL_GAMES = 5_000
DEFAULT_POLL_SECONDS = 300.0
INITIAL_CHECK_TIMEOUT_SECONDS = 20 * 60.0
DEADLINE_TERMINATION_GRACE_SECONDS = 30.0
ACTIVE_SEGMENT_POLL_SECONDS = 5.0
# An operator's ``cut`` request is a file beside the state, adopted by the
# running daemon within this many seconds.  It never needs the daemon's lock.
CUT_REQUEST_SCHEMA = "continuous_batch_cut_request/v1"
CUT_REQUEST_NAME = "cut-request.json"
CUT_REQUEST_POLL_SECONDS = 1.0
DEADLINE_REQUESTED_VIA_CUT = "cut_request"
# ``--overlap-publication``: where a handed-off batch's own state directory
# lives under the state root, how often the running daemon looks at the head
# of the publication queue, and how long a publication that stopped short of
# its merge waits before it is tried again.
PUBLISHING_DIRECTORY = "publishing"
PUBLICATION_POLL_SECONDS = 60.0
PUBLICATION_RETRY_SECONDS = 1800.0
# How long a publication's ``civvis_collab.py ship`` waits for its required
# checks. ship's own default, 20 min, is sized for an ordinary PR's gate; a
# publication regenerates genes.rs, so its cargo-test is the whole suite.
# Measured 2026-12-11 over the last twelve publication PRs (#5708..#6924):
# cargo-test ran 19-28 min of CI time (median 22.5), past 20 min in ten of
# twelve, before any queueing. ship arms auto-merge only once the checks
# pass, so a timed-out ship left a green PR unmerged and ended the daemon
# (exit 2): dead until someone restarted it on a host without launchd, and
# PUBLICATION_RETRY_SECONDS late under --overlap-publication.
PUBLICATION_SHIP_TIMEOUT_SECONDS = 5400.0
#: Times in a row a publication is redone because another one merged first,
#: before the queue's ordinary retry delay applies again.
PUBLICATION_REGENERATIONS = 5
# ``--overlap-publication`` also builds the next batch's source before the
# boundary, since its successor is pinned before the merge anyway: one
# background ``prebuild`` a batch, started once the live segment's own pace
# puts the boundary within ``PREBUILD_LEAD_SECONDS``, at a lower priority
# than the games. Measured why on 2026-12-10: fetching and building the
# pinned binary (instrumented build, three serial training games, guided
# build) kept every game worker waiting about 20-25 minutes a boundary.
#
# "Lower priority" is darwin-background on macOS, not a nice value. A niced
# build still takes the performance cores from the games: on
# mbp-m4-max-128-1 (2026-12-11, 14 workers) builds at nice 19 held the
# tourney at 1,470 games an hour against its 2,050 for half an hour, about
# 290 games. The same PGO build in darwin-background beside the same 14
# workers cost nothing measurable (2,072 an hour) and took longer: 45
# minutes in all against 16 at an idle boundary (instrumented build 20.5
# against 8, training games 6 against 1.7, guided build 19 against 6.3),
# inside the lead. A boundary that finds it still building lifts it back out of
# the background, since nothing is left for it to yield to.
PREBUILD_LEAD_SECONDS = 3600.0
# That hour is a floor. Darwin-background gets only the CPU nobody else wants,
# and on a machine other sessions keep busy that can be very little: on
# mbp-m5-pro-64 (2026-12-22, batch 20261222T091925Z-4c1b) the instrumented
# build and its training games took 57 minutes instead of 27, and every game
# worker then waited 14 minutes for the guided build. So each boundary writes
# down the lead the next one should have. A wait adds three times itself,
# because the build a boundary lifts runs about three times as fast as it did
# in the background (the timings above). A build that stood ready gives half
# the time beyond ``PREBUILD_READY_MARGIN_SECONDS`` back, since a source built
# earlier misses the merges after it.
PREBUILD_LEAD_NAME = "prebuild-lead.json"
PREBUILD_LEAD_MAX_SECONDS = 3 * 3600.0
PREBUILD_LIFTED_SPEEDUP = 3.0
# A prebuild still running this close to its boundary leaves the background
# while the games play on. Lifted, a whole build takes about 16 minutes on an
# idle machine, and most of it is one compiler thread; the rest of the time is
# for a machine the games keep busy. One core for those minutes costs the games
# far less than all of them standing still at the boundary: on mbp-m5-pro-64
# four of five boundaries of 2026-12-22 waited 12 to 16 minutes, about 9% of
# the time between them.
PREBUILD_LIFT_SECONDS = 1500.0
PREBUILD_LIFT_POLL_SECONDS = 30.0
PREBUILD_READY_MARGIN_SECONDS = 900.0
# A prebuild that ended with nothing ready is started again after this long:
# ``main`` may compile by now. On mbp-m5-pro-64 (2026-12-26, batch
# 20261226T210754Z-1aeb) it met a ``main`` that did not. The repair merged half
# an hour before the boundary, nothing tried again, and every game worker
# waited for the whole build.
PREBUILD_RETRY_SECONDS = 600.0
# Off macOS, where there is no darwin-background, the prebuild is niced.
PREBUILD_NICENESS = 10
# A serial daemon (no --overlap-publication) pins the next batch only after
# its publication merges, and with the games stopped it used to wait through
# the publication's CI and then build: on mbp-m4-max-128-1 (2026-12-11,
# 10,000-game batch 20261211T091304Z-0ffc) 21.8 minutes of CI, then 13.9 of
# build, every worker idle throughout. While the publication waits on CI the
# daemon now builds the publication's own head in the foreground (nothing
# else is running), and at the boundary it adopts that build for the merged
# main whenever nothing gene_screen is built from changed in between: the two
# trees then compile to the same program, and only the commit it reports
# differs, which the segment is told (``CIVVIS_COMMIT``). Over the 48 hours
# before 2026-12-11T16:00Z, 42 of 61 merges to main touched a build input,
# and a random 25-minute window held none of them about 3 times in 4.
BUILD_INPUT_FILES = ("Cargo.toml", "Cargo.lock", "build.rs")
BUILD_INPUT_PREFIXES = ("src/", "crates/", "data/", ".cargo/", "rust-toolchain")
_INCLUDE_ANY = re.compile(r"include_(?:str|bytes)!\s*\(")
_INCLUDE_RELATIVE = re.compile(r'include_(?:str|bytes)!\s*\(\s*"([^"]+)"\s*\)')
_INCLUDE_FROM_MANIFEST = re.compile(
    r'include_(?:str|bytes)!\s*\(\s*concat!\s*\(\s*env!\s*\(\s*"CARGO_MANIFEST_DIR"\s*\)'
    r'\s*,\s*"/?([^"]+)"\s*\)\s*\)')
PREBUILD_LOCK_NAME = "prebuild.lock"
PREBUILT_SOURCE_NAME = "next-source.json"
#: Minimum age before an unreferenced detached source worktree under
#: ``sources/<commit>`` is removed. Protects a newly prewarmed source staged
#: before the next cut while reclaiming obsolete sources after rotation.
SOURCE_PRUNE_MIN_AGE_SECONDS = 6 * 3600.0
#: How many newest confirmed-published batches keep raw ``rows-*.jsonl`` and
#: ``parts/`` files for rolling-window tools before older published raw rows
#: are pruned (frozen analysis JSON, logs, and state files are always kept).
PUBLISHED_BATCH_ROWS_RETAIN = 3
#: State subdirectories that may hold handed-off publication roots (the stock
#: ``publishing/`` queue and pipelined host wrappers' ``publications/``).
PUBLICATION_ROOT_DIRECTORIES = (PUBLISHING_DIRECTORY, "publications")
#: Raw per-batch artifacts safe to prune once a batch is confirmed published.
PUBLISHED_BATCH_PRUNABLE_NAMES = ("parts", "rows-continuous.jsonl", "rows-deadline-cutoff.jsonl")
PREBUILT_SOURCE_SCHEMA = "continuous_batch_prebuilt_source/v1"
# A prebuilt source older than this is built again rather than adopted.
PREBUILT_MAX_AGE_SECONDS = 6 * 3600.0
# At the boundary a prebuild still running is waited for, up to this long,
# rather than building the same commit twice side by side.
PREBUILD_WAIT_SECONDS = 3600.0
PREBUILD_WAIT_POLL_SECONDS = 10.0
# The rate and ETA a running daemon reports are its pace over the last
# ``PACE_WINDOW_SECONDS``, once it has watched at least ``PACE_MIN_SPAN_SECONDS``
# of play. The segment's average (still reported) answers a different question:
# on 2026-12-11 a 3,333-game segment held back by its governor for an hour, while
# another run's games finished, averaged 225 games/hour and named a boundary
# twelve hours late; it was playing at about 1,800 games/hour by then.
PACE_WINDOW_SECONDS = 1800.0
PACE_MIN_SPAN_SECONDS = 300.0
# ``status`` shows the daemon's recent pace only from a ``status.json`` this new.
PACE_REPORT_MAX_AGE_SECONDS = 120.0
# Sharing the machine. The governor re-plans once per window and applies its
# duty inside short periods, so a sampler of any cadence sees the average.
DEFAULT_WORKER_PERCENT = 85
GOVERNOR_WINDOW_SECONDS = 2.0
GOVERNOR_PERIOD_SECONDS = 0.5
# A duty this close to either end is applied as fully running / fully paused.
GOVERNOR_DUTY_SNAP = 0.02
# Recovery is halved per window; a cut is applied at once. The ceiling is the
# promise, so overshoot is corrected immediately and headroom is re-taken
# gradually.
GOVERNOR_RECOVERY = 0.5
# Whole workers. A segment of several one-thread ``gene_screen`` processes is
# governed by HOW MANY of them run. Measured 2026-11-22 on mbp-m5-max-128,
# nine workers sliced together at a 0.05-0.7 duty: 350 ms of CPU a game turn
# (429 games), where the same binary spends 243 ms with eighteen workers
# running flat out and about 200 ms alone. A sliced worker restarts on a cold
# cache and a slowed core twice a second; a whole worker does not.
GAME_WORKER_NAME = "gene_screen"
#: The victories each game of a batch closes: a third with every lane open, a
#: third with no Diplomatic, a third with neither Diplomatic nor Religious,
#: which are the kinds of game the live Lv 8 testing plays (`GENE_SCREEN.md`,
#: "An explicit cycle"). It used to be the launching host's to remember, and
#: three launches forgot it (`20261211T171649Z-2658`, `20261217T014407Z-8d25`
#: and `20261222T074707Z-8626`, the last caught at 1,233 games: 1,049 of the
#: first 1,153 had ended in a Diplomatic victory), so it is the default here.
VICTORY_MASK = "cycle:none,diplomatic,diplomatic+religious"
#: ``--victory-mask`` for a batch whose every game keeps all six lanes open.
ALL_LANES_OPEN = "none"
# The tables a batch's games are dealt between: the ten-seat free-for-all of
# CPL practice and the six-seat standard screen (operator, 2026-12-29: "lets
# actually run a mix of games. we can start with 70% cpl tournament settings
# and 30% of games under the existing rules").
TABLE_MIX = "cpl:70,standard:30"
STANDARD_ONLY = "none"
TABLE_SEATS = {"cpl": 10, STANDARD_TABLE: 6}
# In a source whose `gene_screen` can deal a mix. One pinned before it cannot,
# and refuses the flag.
TABLE_MIX_SOURCE = "src/bin/gene_screen/tables.rs"
# One more worker starts only when a whole core is free under the ceiling, and
# one stops only when the games are this far over it: a band of 1.5 cores, so
# a host near its ceiling does not start and stop a worker every window.
WORKER_OVERSHOOT_CORES = 0.5
# Stopped workers take turns with running ones, most CPU out and least CPU
# in, so every worker's window of seeds ends at about the same time and no
# game waits out a long quiet stretch of the host.
WORKER_ROTATE_SECONDS = 120.0
WORKER_ROTATE_GAP_SECONDS = 60.0
# Fed workers. A worker is only added while the running ones each get about a
# core, and workers queued more than one deep are stopped. ⚠ Measured
# 2026-11-23 on mbp-m5-max-128, the service a launchd `Standard` job at Nice
# 15: one to six running workers received 1.2, 2.1, 4.1, 5.0 and 5.4 cores,
# and FOURTEEN received 4.7. The host read 55% busy with cores idle, so a
# governor that counts only CPU kept adding workers; they did not run, they
# queued, and the one-minute load went from 13 to 25-40 beside a live game.
# How many cores a scheduling class is given is the host's business. Whether
# our workers are getting them is ours to read.
WORKER_FED_SLACK_CORES = 0.5
WORKER_QUEUE_CORES = 1.5
# Minimum running share of a slice window before idle cores can lower the
# slice demand floor to the OS/QoS-fed rate.
GOVERNOR_QOS_MIN_DUTY = 0.25
# The load ceiling. A host's one-minute load average counts every runnable
# thread, running or queued, and on a shared host it is the number other work
# is steered by: mbp-m5-max-128's heavy-job queue admits a job only under 14,
# and a live game's rival turns have hung at 16. CPU says nothing about it:
# that host read 45-58% busy while seven workers on five cores' worth of
# class held the load at 17-23 and a queued build waited five minutes
# (2026-11-23). No worker is added within LOAD_BAND of the ceiling, and one
# is stopped a window at or over it. The average answers over a minute, so
# the governor steers on where it is heading: the load now, plus the workers
# running now, less the workers it ran on average while that load built up.
LOAD_BAND = 1.0
LOAD_MEMORY_SECONDS = 60.0
# Room can be retaken against the busiest the rest of the host has been over
# this long instead of its last window; 0 reads the window just ended.
# ⚠ OFF, after an hour at 30 seconds on mbp-m5-max-128 (2026-11-23). A live
# Civilization VI game bursts on every turn, so the peak of any half minute
# is the burst: under a 60% ceiling the rest of the host peaked at 9-10.6 of
# 10.8 allowed cores and the games were left 0-1 workers on a host that
# averaged 40% busy. The load it was meant to tame came from queued workers
# (WORKER_FED_SLACK_CORES), not from workers started into a lull.
GOVERNOR_PEAK_SECONDS = 0.0
# A ceiling asked for by named work holds this long after the work was last
# seen. ⚠ 2026-11-23 01:00Z, mbp-m5-max-128: Civilization VI quits and starts
# again between two games. In the twenty seconds it was gone the governor
# took the host from its 70% ceiling toward 80%, a worker every two seconds,
# and the next game booted into a one-minute load of 40 on eighteen cores
# (its rival turns have hung at 16).
DEFAULT_BESIDE_LINGER_SECONDS = 300.0
#: Reserved self-play benchmark hour hold file shared with `tools/self_play_hour.py`
#: and `tools/ops/civvis-game-supervisor.sh`. While an active, unexpired hold
#: owned by a live PID is present (and Civilization VI is no longer running),
#: the governor raises its CPU ceiling to `DEFAULT_RESERVED_CPU_CEILING_PERCENT`
#: (or `--reserved-cpu-ceiling`) and lifts its base load ceiling so the reserved
#: benchmark hour captures full tournament throughput, then drops cleanly back
#: to the normal background ceiling as soon as the hold expires or clears.
DEFAULT_RESERVED_CPU_CEILING_PERCENT = 95.0
RESERVED_CIV6_PROCESSES = ("Civ6_Exe_Child", "Civ6_Exe")
# macOS darwin-background: where `taskpolicy -b` (and a host guard that parks
# batch work that way) puts a process. A worker there is barely scheduled.
BACKGROUND_PRIORITY = 4
DEFAULT_PROGRESS_MINUTES = 5.0
# How often the governor re-reads the power source (one ``pmset`` per read).
POWER_POLL_SECONDS = 10.0


class SchedulerError(RuntimeError):
    """The scheduler cannot prove it is safe to advance."""


class CommandFailed(SchedulerError):
    """A child exited unsuccessfully, with its exit status preserved."""

    def __init__(self, message: str, returncode: int):
        super().__init__(message)
        self.returncode = returncode


@dataclass(frozen=True)
class SegmentResult:
    """How one owned ``gene_screen`` process ended."""

    returncode: int
    stopped_at_deadline: bool
    stopped_at: str | None = None


def utc_now() -> str:
    return dt.datetime.now(dt.timezone.utc).replace(microsecond=0).isoformat().replace(
        "+00:00", "Z")


def utc_timestamp(value: dt.datetime) -> str:
    """Render one explicit instant canonically, never as an implicit local time."""
    if value.tzinfo is None:
        raise SchedulerError("deadline must name its timezone")
    return value.astimezone(dt.timezone.utc).replace(microsecond=0).isoformat().replace(
        "+00:00", "Z")


def batch_id() -> str:
    stamp = dt.datetime.now(dt.timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    return f"{stamp}-{secrets.token_hex(2)}"


def positive_int(value: Any, *, name: str) -> int:
    if isinstance(value, bool) or not isinstance(value, int) or value < 1:
        raise SchedulerError(f"{name} must be a positive integer")
    return value


def checked_relative(value: Any, *, name: str) -> str:
    if not isinstance(value, str) or not value or Path(value).is_absolute():
        raise SchedulerError(f"{name} must be a non-empty relative path")
    if any(part == ".." for part in Path(value).parts):
        raise SchedulerError(f"{name} may not escape the state directory")
    return value


def state_path(root: Path, relative: str) -> Path:
    checked_relative(relative, name="state path")
    candidate = (root / relative).resolve()
    resolved_root = root.resolve()
    if candidate != resolved_root and resolved_root not in candidate.parents:
        raise SchedulerError(f"state path escapes {resolved_root}: {relative}")
    return candidate


def atomic_json(path: Path, value: dict[str, Any], *, text: str | None = None) -> None:
    """Durably replace a state snapshot; never leave a half-written JSON file."""
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_name(f".{path.name}.{os.getpid()}.tmp")
    if text is None:
        text = json.dumps(value, indent=2, sort_keys=True) + "\n"
    temporary.write_text(text, encoding="utf-8")
    os.replace(temporary, path)


def report_text(report: dict[str, Any]) -> str:
    """The report as JSON with one line a top-level key and one a list row.

    Indentation was a third of every committed batch report (8.9 MB, 1,292
    genes), and the repository keeps each one. A row a line still diffs.
    """
    def line(value: Any) -> str:
        return json.dumps(value, separators=(",", ":"), sort_keys=True)

    def entry(value: Any) -> str:
        if isinstance(value, list) and value:
            return "[\n" + ",\n".join(line(row) for row in value) + "\n]"
        return line(value)

    return "{\n" + ",\n".join(
        f"{json.dumps(key)}:{entry(report[key])}" for key in sorted(report)) + "\n}\n"


#: What the analyzer writes for one reading of a gene: the seats' difference
#: with the gene and without, its error, and three things the report has twice.
READING = frozenset({"diff", "se", "z", "n_on", "n_off"})


def said_once(report: dict[str, Any]) -> dict[str, Any]:
    """The report with each gene's readings written as `{diff, se}`.

    ★ A THIRD OF A REPORT WAS SAID TWICE. A gene has about sixty
    readings (`unit_ledger`, `edge_ledger`, `science_pace` and four more), and
    each carried `n_on` and `n_off`, which are the gene's own, `z`, which is
    `diff / se`, and seventeen digits of all of them: 181,680 readings of three
    reports read on 2026-12-24, without an exception. A batch ends every 50
    minutes, so 1.1 GB of the tree was these reports, and the CI jobs that read
    them took 45 s to check out where the others take 13.

    What a reader could not work out again stays: a count that is not the
    gene's, a `z` that is not the quotient. `diff` and `se` keep six digits.
    The analysis the scheduler froze is not touched, only the published copy,
    and the gene's own columns, which the ledger is built from, are exact.
    """
    def short(value: Any, gene: dict[str, Any]) -> Any:
        if not isinstance(value, dict):
            return value
        if value.keys() != READING:
            return {key: short(held, gene) for key, held in value.items()}
        diff, se, z = value["diff"], value["se"], value["z"]
        kept = {key: held if held is None else float(f"{held:.6g}")
                for key, held in (("diff", diff), ("se", se))}
        if not (diff is not None and se and z is not None
                and math.isclose(diff / se, z, rel_tol=1e-9, abs_tol=1e-12)):
            kept["z"] = z
        for key in ("n_on", "n_off"):
            if value[key] != gene.get(key):
                kept[key] = value[key]
        return kept

    genes = report.get("genes")
    if not isinstance(genes, list):
        return report
    return {**report, "genes": [
        {key: short(value, gene) for key, value in gene.items()} if isinstance(gene, dict) else gene
        for gene in genes]}


def logical_cores() -> int:
    """Read the host's logical CPU count, with a portable conservative fallback."""
    try:
        result = subprocess.run(
            ["/usr/sbin/sysctl", "-n", "hw.logicalcpu"],
            text=True,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            check=False,
        )
        if result.returncode == 0:
            count = int(result.stdout.strip())
            if count > 0:
                return count
    except (OSError, ValueError):
        pass
    return max(1, os.cpu_count() or 1)


def workers_for_cores(cores: int, percent: int = DEFAULT_WORKER_PERCENT) -> int:
    """Use at most ``percent`` of the cores (the operator-approved 85% cap), never zero workers."""
    percent = positive_int(percent, name="worker percent")
    if percent > DEFAULT_WORKER_PERCENT:
        raise SchedulerError(f"worker percent may not exceed the {DEFAULT_WORKER_PERCENT}% cap")
    return max(1, positive_int(cores, name="logical core count") * percent // 100)


class HostCpu:
    """Cumulative busy and total CPU ticks for the whole host.

    macOS reads ``HOST_CPU_LOAD_INFO`` through ``host_statistics`` (the
    counters ``top`` uses); Linux reads the first line of ``/proc/stat``.
    ``ticks`` returns ``None`` where neither exists, and the governor then
    leaves the games alone rather than guessing.
    """

    HOST_CPU_LOAD_INFO = 3
    HOST_CPU_LOAD_INFO_COUNT = 4  # user, system, idle, nice

    def __init__(self) -> None:
        self._libc: Any = None
        self._host = 0
        if sys.platform == "darwin":
            try:
                libc = ctypes.CDLL("/usr/lib/libSystem.dylib")
                libc.mach_host_self.restype = ctypes.c_uint
                libc.host_statistics.argtypes = [
                    ctypes.c_uint, ctypes.c_int, ctypes.POINTER(ctypes.c_uint),
                    ctypes.POINTER(ctypes.c_uint)]
                libc.host_statistics.restype = ctypes.c_int
                # One send right for the life of the process; asking per
                # sample would leak a port reference every two seconds.
                self._host = libc.mach_host_self()
                self._libc = libc
            except (OSError, AttributeError):
                self._libc = None

    def ticks(self) -> tuple[int, ...] | None:
        """Raw counters whose differences :func:`busy_fraction` turns into a load."""
        if self._libc is not None:
            info = (ctypes.c_uint * self.HOST_CPU_LOAD_INFO_COUNT)()
            count = ctypes.c_uint(self.HOST_CPU_LOAD_INFO_COUNT)
            if self._libc.host_statistics(
                    self._host, self.HOST_CPU_LOAD_INFO, info, ctypes.byref(count)) != 0:
                return None
            user, system, idle, nice = (int(value) for value in info)
            return (user + system + nice, idle)
        try:
            fields = Path("/proc/stat").read_text(encoding="ascii").splitlines()[0].split()
        except (OSError, IndexError):
            return None
        if not fields or fields[0] != "cpu":
            return None
        values = [int(value) for value in fields[1:]]
        idle = values[3] + (values[4] if len(values) > 4 else 0)  # idle + iowait
        return (sum(values[:8]) - idle, idle)


def busy_fraction(before: tuple[int, ...], after: tuple[int, ...]) -> float | None:
    """Busy share of the host between two :class:`HostCpu` samples.

    The Mach counters are 32-bit and wrap (about a month at 18 cores), so each
    difference is taken modulo 2**32.
    """
    busy, idle = ((new - old) % 2**32 for old, new in zip(before, after))
    total = busy + idle
    return None if total <= 0 else busy / total


def parse_cpu_time(text: str) -> float:
    """Seconds from ``ps -o time``: macOS ``MMM:SS.cc``, Linux ``[DD-]HH:MM:SS``."""
    days = 0
    if "-" in text:
        day_text, text = text.split("-", 1)
        days = int(day_text)
    seconds = 0.0
    for part in text.split(":"):
        seconds = seconds * 60 + float(part)
    return days * 86_400 + seconds


def power_draining_battery() -> bool | None:
    """True while the host's battery is paying for the games, None when unknown.

    That is: drawing from the battery, or plugged in but still discharging (an
    adapter that cannot keep up with the load). Read from ``pmset -g ps`` on
    macOS; elsewhere the answer is unknown and never pauses anything.
    """
    try:
        result = subprocess.run(["pmset", "-g", "ps"], text=True, stdout=subprocess.PIPE,
                                stderr=subprocess.DEVNULL, check=False, timeout=5)
    except (OSError, subprocess.TimeoutExpired):
        return None
    if result.returncode != 0:
        return None
    return battery_is_draining(result.stdout)


def battery_is_draining(pmset_ps: str) -> bool | None:
    """Parse ``pmset -g ps``; see :func:`power_draining_battery`."""
    source = re.search(r"Now drawing from '([^']+)'", pmset_ps)
    if source is None:
        return None
    if source.group(1) == "Battery Power":
        return True
    return bool(re.search(r";\s*discharging;", pmset_ps))


@dataclass(frozen=True)
class ProcessRow:
    """One line of the host's process table, as the governor reads it."""

    pid: int
    group: int
    priority: int
    stopped: bool
    cpu_seconds: float
    name: str


def parse_process_table(text: str) -> list[ProcessRow]:
    """Rows of ``ps -A -o pid=,pgid=,pri=,stat=,time=,comm=``.

    ``comm`` is last because on macOS it is the executable's whole path, which
    may hold spaces; a row is named by that path's last component.
    """
    rows = []
    for line in text.splitlines():
        parts = line.split(None, 5)
        if len(parts) != 6:
            continue
        try:
            rows.append(ProcessRow(
                pid=int(parts[0]), group=int(parts[1]), priority=int(parts[2]),
                stopped="T" in parts[3], cpu_seconds=parse_cpu_time(parts[4]),
                name=parts[5].strip().rsplit("/", 1)[-1]))
        except ValueError:
            continue
    return rows


def process_table() -> list[ProcessRow] | None:
    """Every process on the host, or None when ``ps`` cannot say."""
    try:
        result = subprocess.run(
            ["ps", "-A", "-o", "pid=,pgid=,pri=,stat=,time=,comm="], text=True,
            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, check=False)
    except OSError:
        return None
    if result.returncode != 0:
        return None
    return parse_process_table(result.stdout)


def command_lines() -> list[str] | None:
    """The command line of every process on the host, or None when ``ps`` cannot say."""
    try:
        result = subprocess.run(["ps", "-A", "-o", "args="], text=True, stdout=subprocess.PIPE,
                                stderr=subprocess.DEVNULL, check=False)
    except OSError:
        return None
    return result.stdout.splitlines() if result.returncode == 0 else None


def scripts_running(lines: Iterable[str], scripts: Iterable[str]) -> set[str]:
    """Which of ``scripts`` some process is running: the path is a whole word of its command line.

    A whole word, so the scheduler's own ``--beside-script PATH=PERCENT`` is
    never mistaken for the script running.
    """
    wanted = set(scripts)
    found: set[str] = set()
    for line in lines:
        found |= wanted.intersection(line.split())
    return found


def lift_from_background(pid: int) -> None:
    """Take one of our own workers out of darwin-background (macOS only)."""
    if sys.platform != "darwin":
        return
    try:
        subprocess.run(["/usr/sbin/taskpolicy", "-B", "-p", str(pid)], check=False,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=5)
    except (OSError, subprocess.TimeoutExpired):
        pass


def split_beside(value: str, option: str) -> tuple[str, float, float | None]:
    """``NAME=PERCENT`` or ``NAME=PERCENT/LOAD`` as (name, CPU percent, load ceiling or None)."""
    name, mark, limits = value.rpartition("=")
    percent, slash, load = limits.partition("/")
    try:
        return name if mark else "", float(percent), float(load) if slash else None
    except ValueError:
        return "", 0.0, None


def parse_beside(values: Iterable[str], *, option: str = "--beside") -> dict[str, float]:
    """``NAME=PERCENT[/LOAD]`` options as a name-to-percent map."""
    beside: dict[str, float] = {}
    for value in values:
        name, percent, _load = split_beside(value, option)
        if not name:
            raise SchedulerError(f"{option} takes NAME=PERCENT or NAME=PERCENT/LOAD, not {value!r}")
        beside[name] = percent
    return beside


def parse_beside_loads(values: Iterable[str], *, option: str = "--beside") -> dict[str, float]:
    """The load ceilings of the ``NAME=PERCENT/LOAD`` options that carry one."""
    loads: dict[str, float] = {}
    for value in values:
        name, _percent, load = split_beside(value, option)
        if name and load is not None:
            if load <= 0:
                raise SchedulerError(f"{option}: a load ceiling must be positive, not {value!r}")
            loads[name] = load
    return loads


def load_limited(target: int, *, running: int, projected: float, ceiling: float) -> int:
    """A worker count after the load ceiling has had its say.

    ``projected`` is where the one-minute load is heading with ``running``
    workers held (see :data:`LOAD_BAND`). At or over the ceiling one worker
    stops; within the band none is added; under it the count stands.
    """
    if projected >= ceiling:
        return min(target, max(0, running - 1))
    if projected >= ceiling - LOAD_BAND:
        return min(target, running)
    return target


def governed_workers(*, ceiling: float, cores: int, busy: float, group_cores: float,
                     running: int, total: int, rest_peak: float | None = None,
                     background_cores: float = 0.0) -> int:
    """How many whole one-thread workers may run in the next window.

    The rest of the machine is ``busy * cores - group_cores``, as in
    :func:`governed_duty`; the games may have the cores left under the
    ceiling, one worker a core. A cut is applied at once and to the whole
    overshoot, because the ceiling is the promise. Room is retaken one worker
    a window, and only when a whole core is free: a worker started into half
    a core would be the next one stopped.

    ``rest_peak`` is the most the rest of the machine used in any recent
    window (:data:`GOVERNOR_PEAK_SECONDS`). A cut reads the window just
    ended; room is measured against the peak, so the games do not move into
    a lull between two bursts of somebody else's work.

    ``running`` workers that received fewer cores than there are of them are
    not fed: none is added, and those queued more than one deep are stopped
    (:data:`WORKER_FED_SLACK_CORES`).

    ``background_cores`` is what other processes in the darwin-background band
    burned (:func:`background_cores_between`). It is not rest: every thread
    there yields to the workers, so it only ever had cores nobody else wanted.
    """
    rest = max(0.0, busy * cores - group_cores - background_cores)
    allowed = ceiling * cores - rest
    room = ceiling * cores - max(rest, rest_peak or 0.0)
    fed = group_cores >= running - WORKER_FED_SLACK_CORES
    if allowed < running - WORKER_OVERSHOOT_CORES:
        target = math.ceil(allowed - WORKER_OVERSHOOT_CORES)
    elif room >= running + 1 and fed:
        target = running + 1
    else:
        target = running
    if running - group_cores >= WORKER_QUEUE_CORES:
        # Queued, not running: keep one worker waiting for the next free
        # core and stop the rest. See WORKER_FED_SLACK_CORES.
        target = min(target, max(1, math.ceil(group_cores + WORKER_FED_SLACK_CORES)))
    return max(0, min(total, target))


def group_cores_between(before: dict[int, float] | None, after: dict[int, float] | None,
                        window: float) -> float:
    """Cores our process group burned over ``window`` seconds, counted per PID.

    ``before`` and ``after`` map pid to cumulative CPU seconds for processes in
    the games' group at each probe. Subtracting the raw sums of all live group
    processes collapses to zero whenever a worker finishes its chunk and exits,
    taking its hundreds of lifetime CPU seconds out of the sum; the governor
    then misclassifies the remaining running workers as foreign host load and
    slashes concurrency from a full pool down to 1-3 workers until it climbs
    back one worker per window. Counting per PID keeps every surviving worker's
    CPU delta and every newly spawned child's CPU time intact.
    """
    if before is None or after is None or window <= 0:
        return 0.0
    burned = sum(max(0.0, seconds - before.get(pid, 0.0))
                 for pid, seconds in after.items())
    return burned / window


def background_cores_between(before: dict[int, float] | None, after: dict[int, float] | None,
                             window: float) -> float:
    """Cores the darwin-background band burned over ``window`` seconds.

    ``before`` and ``after`` map pid to CPU seconds for the processes outside
    the games' group that sat in the band at each probe. Only a process in the
    band at both counts, and only for what it burned between them: one that
    just entered the band (or just started) would otherwise bring its whole
    lifetime with it.

    Why (2026-11-26, mbp-m5-max-128): macOS's media analysis of the recorded
    game clips ran at 1.4-1.6 cores in the background band for hours. The
    governor read it as other work and held the games at 0 of 13 workers
    beside the live game (36 games an hour for a day), although every one of
    those threads would have yielded to a worker.
    """
    if not before or not after or window <= 0:
        return 0.0
    burned = sum(max(0.0, seconds - before[pid]) for pid, seconds in after.items()
                 if pid in before)
    return burned / window


def governed_duty(*, ceiling: float, cores: int, busy: float, group_cores: float,
                  applied_duty: float, demand_cores: float | None,
                  previous_duty: float,
                  demand_floor: float = 0.0) -> tuple[float, float | None]:
    """Next running fraction for the games, and the refreshed demand estimate.

    ``busy`` is the host's busy fraction over the window just ended,
    ``group_cores`` the cores the group actually used in it, and
    ``applied_duty`` the fraction of the window it was running. The rest of
    the machine is ``busy * cores - group_cores``; the games may have what is
    left under the ceiling, as a share of what they burn when running.

    ``demand_floor`` is what the games COULD burn — their worker count. The
    measured demand alone collapses exactly when it matters: at low priority
    on a host that other work saturates, a resumed worker is barely scheduled
    (measured 0.46 cores for nine workers on 2026-09-30), so a duty sized from
    it lets the games take every core the moment the other work pauses.

    When the group ran for at least :data:`GOVERNOR_QOS_MIN_DUTY` of the window
    and burned at least :data:`WORKER_QUEUE_CORES` fewer cores than an
    unclamped pool would have taken across the cores ``rest`` left free, the OS
    scheduling class (for example macOS ``Standard`` at ``Nice=15`` feeding
    ~5.2 cores to a 14-thread ``gene_screen`` while 10+ cores stand idle) is
    capping the group rather than competing host load; the floor then drops to
    that fed rate plus :data:`WORKER_FED_SLACK_CORES` (never below one core) so
    the governor does not slice an already QoS-clamped process in half.

    The worker count is also a ceiling, plus one core for the process's own
    threads: each worker is one CPU-bound thread, so a reading far above the
    workers is a mis-timed window, never demand. Uncapped, one such reading
    latched: the duty fell under 0.1, below which demand is never re-measured,
    and on mbp-m5-max-128 seven workers sat at a 0.02-0.08 duty for six days
    (2026-10-09..15, demand 144.6 cores on an 18-core host) while the host
    stood 23% busy.
    """
    rest = max(0.0, busy * cores - group_cores)
    floor = demand_floor
    if applied_duty >= 0.1 and group_cores > 0:
        demand_cores = group_cores / applied_duty
        if applied_duty >= GOVERNOR_QOS_MIN_DUTY:
            playable = min(demand_floor, float(cores))
            if playable * (cores - rest) / cores - demand_cores >= WORKER_QUEUE_CORES:
                floor = max(1.0, demand_cores + WORKER_FED_SLACK_CORES)
    if demand_floor > 0:
        demand_cores = min(demand_floor + 1.0, max(floor, demand_cores or 0.0))
    allowed = ceiling * cores - rest
    if demand_cores is None or demand_cores <= 0:
        target = 1.0 if allowed > 0 else 0.0
    else:
        target = allowed / demand_cores
    target = min(1.0, max(0.0, target))
    duty = target if target < previous_duty else previous_duty + GOVERNOR_RECOVERY * (
        target - previous_duty)
    if duty <= GOVERNOR_DUTY_SNAP:
        duty = 0.0
    elif duty >= 1.0 - GOVERNOR_DUTY_SNAP:
        duty = 1.0
    return duty, demand_cores


class CpuGovernor:
    """Hold the whole host under a CPU ceiling by pausing the owned games.

    A background thread re-plans every ``GOVERNOR_WINDOW_SECONDS``.

    **Whole workers.** When the group holds two or more one-thread
    ``gene_screen`` processes, :func:`governed_workers` says how many run and
    the others are stopped outright: a running worker keeps its core, its
    cache and its clock speed for the whole window. Which ones run turns over
    slowly by CPU time (:data:`WORKER_ROTATE_SECONDS`). A stopped worker's
    game waits in wall-clock time only, which is why the rows carry a game's
    CPU seconds beside its wall seconds.

    **Slices.** A group that is one process (the stock segment, one
    ``gene_screen`` with many threads) cannot be governed by a count, so
    :func:`governed_duty` gives a running fraction, applied as SIGCONT/SIGSTOP
    inside ``GOVERNOR_PERIOD_SECONDS`` slices. Every game in flight pauses
    together.

    Neither way can favour one genome over another: what is paused is chosen
    by the host's load and a worker's CPU time, never by what it is playing.
    ``release`` always leaves the group running.

    ``beside`` maps executable names (exact, as ``pgrep -x``) to the ceiling
    in force while a process of that name runs; the lowest one that applies
    wins, and none can raise the ceiling. ``beside_scripts`` does the same
    for a script path that is a whole word of some process's command line,
    which is how work that is still WAITING is seen: a job queued behind a
    load gate burns no CPU, so no reading of the host's load would ever make
    room for it.
    """

    def __init__(self, ceiling_percent: float, *, cores: int, workers: int = 0,
                 host: HostCpu | None = None, group_cpu=None, send=None,
                 pause_on_battery: bool = False, battery=power_draining_battery,
                 processes=None, send_one=None, lift=lift_from_background,
                 beside: dict[str, float] | None = None,
                 beside_scripts: dict[str, float] | None = None, commands=None,
                 linger_seconds: float = DEFAULT_BESIDE_LINGER_SECONDS,
                 load_ceiling: float | None = None,
                 beside_loads: dict[str, float] | None = None,
                 beside_script_loads: dict[str, float] | None = None,
                 loadavg=None,
                 reserved_hold_file: Path | None = None,
                 reserved_ceiling_percent: float | None = None,
                 reserved_load_ceiling: float | None = None,
                 reserved_hold_probe=None) -> None:
        if not 0 < ceiling_percent <= 100:
            raise SchedulerError("--machine-cpu-ceiling must be a percentage in (0, 100]")
        self.ceiling = ceiling_percent / 100.0
        if load_ceiling is not None and load_ceiling <= 0:
            raise SchedulerError("--machine-load-ceiling must be positive")
        if reserved_ceiling_percent is not None and not 0 < reserved_ceiling_percent <= 100:
            raise SchedulerError("--reserved-cpu-ceiling must be a percentage in (0, 100]")
        if reserved_load_ceiling is not None and reserved_load_ceiling <= 0:
            raise SchedulerError("--reserved-load-ceiling must be positive")
        # One-minute load averages the whole-worker plan holds the host under:
        # always, and while named work or a named script is up.
        self.load_ceiling = load_ceiling
        self.reserved_hold_file = (
            Path(reserved_hold_file).expanduser() if reserved_hold_file is not None else None)
        self.reserved_hold_probe = reserved_hold_probe
        if self.reserved_hold_file is not None or self.reserved_hold_probe is not None:
            elevated = (reserved_ceiling_percent if reserved_ceiling_percent is not None
                        else DEFAULT_RESERVED_CPU_CEILING_PERCENT)
            self.reserved_ceiling: float | None = max(self.ceiling, elevated / 100.0)
        else:
            self.reserved_ceiling = None
        self.reserved_load_ceiling: float | None = (
            max(self.load_ceiling, reserved_load_ceiling)
            if reserved_load_ceiling is not None and self.load_ceiling is not None
            else reserved_load_ceiling)
        self.reserved_active = False
        self._reserved_logged = False
        self.beside_loads = dict(beside_loads or {})
        self.beside_script_loads = dict(beside_script_loads or {})
        self.loadavg = loadavg or os.getloadavg
        self.beside: dict[str, float] = {}
        self.beside_scripts: dict[str, float] = {}
        for given, kept, option in ((beside, self.beside, "--beside"),
                                    (beside_scripts, self.beside_scripts, "--beside-script")):
            for name, percent in (given or {}).items():
                if not name or not 0 < percent <= 100:
                    raise SchedulerError(
                        f"{option} takes NAME=PERCENT with a percentage in (0, 100]")
                kept[name] = min(self.ceiling, percent / 100.0)
        self.commands = commands if commands is not None else command_lines
        if linger_seconds < 0:
            raise SchedulerError("--beside-linger must not be negative")
        self.linger = linger_seconds
        # Named work and when it was last seen up:
        # name -> (monotonic time, CPU ceiling, load ceiling or None).
        self.last_seen: dict[str, tuple[float, float, float | None]] = {}
        self.cores = positive_int(cores, name="logical core count")
        # Each game worker is one CPU-bound thread: the most the group can burn.
        self.workers = workers
        # A background tournament must not spend a laptop's battery: on
        # 2026-09-30 mbp-m5-max-128 drained 82% -> 1% in an hour on battery
        # under the host's whole load and hibernated for two hours, taking a
        # live Civilization VI game down with it.
        self.pause_on_battery = pause_on_battery
        self.battery = battery
        self.on_battery = False
        self.power_read_at = -POWER_POLL_SECONDS
        self.host = host or HostCpu()
        # One `ps` a window answers everything: the group's CPU seconds, its
        # worker processes and whether foreground work is up. A caller that
        # supplies only ``group_cpu`` (the slice tests) reads no table.
        self.processes = processes if processes is not None else (
            process_table if group_cpu is None else None)
        self.group_cpu = group_cpu
        self.send = send or os.killpg
        self.send_one = send_one or os.kill
        self.lift = lift
        # Workers this governor holds stopped, and when it last rotated them.
        self.held: set[int] = set()
        self.rotated_at = 0.0
        # Named work found up at the last probe, with the ceiling each asks for,
        # and the lowest load ceiling any of it asks for.
        self.standing_back: dict[str, float] = {}
        self.standing_load: float | None = None
        # Only macOS has the band; elsewhere no priority means "parked".
        self.background_priority = BACKGROUND_PRIORITY if sys.platform == "darwin" else None
        # pid -> CPU seconds of the band outside the games, at the last probe.
        self.background_cpu: dict[int, float] | None = None
        # pid -> CPU seconds of processes in our group, at the last probe.
        self.group_cpu_by_pid: dict[int, float] | None = None
        # Re-entrant: the SIGTERM handler releases from the main thread, which
        # may be interrupted while it already holds the lock.
        self.lock = threading.RLock()
        self.group: int | None = None
        self.thread: threading.Thread | None = None
        self.stop = threading.Event()
        self.duty = 1.0
        self.demand: float | None = None
        self.last: dict[str, Any] = {}

    def govern(self, group: int) -> None:
        """Start (or keep) governing ``group``; a different group replaces the old one."""
        with self.lock:
            if self.group == group and self.thread is not None and self.thread.is_alive():
                return
        self.release()
        self._signal(group, signal.SIGCONT)  # never inherit a pause from a dead scheduler
        with self.lock:
            self.group = group
            self.stop = threading.Event()
            self.duty, self.demand = 1.0, None
            self.thread = threading.Thread(
                target=self._run, args=(group, self.stop), name="cpu-governor", daemon=True)
            self.thread.start()

    def release(self) -> None:
        """Stop governing and leave the group running."""
        with self.lock:
            thread, group, stop = self.thread, self.group, self.stop
            self.thread, self.group = None, None
        stop.set()
        if thread is not None and thread is not threading.current_thread():
            thread.join(timeout=5.0)
        if group is not None:
            self._signal(group, signal.SIGCONT)

    def snapshot(self) -> dict[str, Any]:
        with self.lock:
            return dict(self.last)

    def _signal(self, group: int, which: int) -> bool:
        try:
            self.send(group, which)
            return True
        except (ProcessLookupError, PermissionError):
            return False

    def _signal_one(self, pid: int, which: int) -> bool:
        try:
            self.send_one(pid, which)
            return True
        except (ProcessLookupError, PermissionError):
            return False

    def _run(self, group: int, stop: threading.Event) -> None:
        try:
            self._serve(group, stop)
        finally:
            self.held.clear()
            self._signal(group, signal.SIGCONT)

    def _check_reserved_hold(self) -> dict[str, Any] | None:
        """Read the active reserved self-play hold if reserved boost is enabled."""
        if self.reserved_ceiling is None:
            return None
        if self.reserved_hold_probe is not None:
            return self.reserved_hold_probe()
        if self.reserved_hold_file is None:
            return None
        return self_play_hold.active_hold(self.reserved_hold_file)

    def _probe(self, group: int) -> tuple[tuple[int, ...] | None, float | None,
                                          list[ProcessRow], str | None]:
        """Host ticks, the group's CPU seconds, its workers, foreground work that is up."""
        reserved_hold = self._check_reserved_hold()
        reserved_now = reserved_hold is not None
        if reserved_now != self._reserved_logged:
            self._reserved_logged = reserved_now
            if reserved_now and self.reserved_ceiling is not None:
                load_note = (f", load under {self.reserved_load_ceiling:g}"
                             if self.reserved_load_ceiling is not None
                             else (", load cap lifted" if self.load_ceiling is not None else ""))
                print(f"{utc_now()} cpu governor: reserved self-play hour active "
                      f"(pid {reserved_hold.get('pid')}); raising ceiling "
                      f"{self.ceiling * 100:g}% -> {self.reserved_ceiling * 100:g}%{load_note}",
                      flush=True)
            else:
                load_note = (f", load under {self.load_ceiling:g}"
                             if self.load_ceiling is not None else "")
                print(f"{utc_now()} cpu governor: reserved self-play hour ended; "
                      f"restoring ceiling {self.ceiling * 100:g}%{load_note}",
                      flush=True)
        self.reserved_active = reserved_now
        table = self.processes() if self.processes is not None else None
        workers: list[ProcessRow] = []
        foreground = None
        cpu: float | None = None
        if table is not None:
            ours = [row for row in table if row.group == group]
            workers = [row for row in ours if row.name == GAME_WORKER_NAME]
            if self.background_priority is not None:
                self.background_cpu = {
                    row.pid: row.cpu_seconds for row in table
                    if row.group != group and not row.stopped
                    and row.priority <= self.background_priority}
            if ours:
                cpu = sum(row.cpu_seconds for row in ours)
                self.group_cpu_by_pid = {row.pid: row.cpu_seconds for row in ours}
            else:
                self.group_cpu_by_pid = None
            now = time.monotonic()
            active_beside = {row.name for row in table} & set(self.beside)
            for name in active_beside:
                self.last_seen[name] = (now, self.beside[name], self.beside_loads.get(name))
            if self.beside_scripts:
                for path in scripts_running(self.commands() or (), self.beside_scripts):
                    self.last_seen[path.rsplit("/", 1)[-1]] = (
                        now, self.beside_scripts[path], self.beside_script_loads.get(path))
            # Work seen a moment ago still holds its ceilings: see
            # DEFAULT_BESIDE_LINGER_SECONDS. During a reserved self-play hour,
            # the verification supervisor holds new Civ VI launches, so once
            # Civ VI has exited we drop its stale linger immediately instead of
            # idling for five minutes before the reserved ceiling takes effect.
            self.last_seen = {
                name: seen for name, seen in self.last_seen.items()
                if now - seen[0] <= self.linger
                and not (reserved_now and name in RESERVED_CIV6_PROCESSES
                         and name not in active_beside)
            }
            up = {name: ceiling for name, (_seen, ceiling, _load) in self.last_seen.items()}
            # The lowest ceiling that applies; the name breaks a tie the same way each time.
            foreground = min(up, key=lambda name: (up[name], name), default=None)
            self.standing_back = up
            self.standing_load = min(
                (load for _seen, _ceiling, load in self.last_seen.values() if load is not None),
                default=None)
        if self.group_cpu is not None:
            cpu = self.group_cpu(group)
            self.group_cpu_by_pid = None
        return self.host.ticks(), cpu, workers, foreground

    def _load(self) -> float | None:
        """The host's one-minute load average, or None where it cannot be read."""
        try:
            return float(self.loadavg()[0])
        except (OSError, AttributeError, IndexError, TypeError, ValueError):
            return None

    def _read_power(self, started: float) -> None:
        if not self.pause_on_battery or started - self.power_read_at < POWER_POLL_SECONDS:
            return
        self.power_read_at = started
        draining = bool(self.battery())
        if draining != self.on_battery:
            print(f"{utc_now()} cpu governor: "
                  + ("host is spending its battery; games paused" if draining
                     else "host is on mains power again; games resume"),
                  flush=True)
        self.on_battery = draining

    def _apply_workers(self, workers: list[ProcessRow], target: int, now: float) -> int:
        """Stop and resume whole workers until ``target`` of them run; return how many do.

        Out first: a worker something else put in the background band (it is
        barely scheduled there, and a stopped worker frees its whole core),
        then the worker with the most CPU time. In first: one that is not in
        the background band, then the least CPU time; a worker in the band is
        lifted out of it as it resumes, since there is now room for it.

        A worker this governor stopped that the process table shows running
        was resumed by something else, and it is stopped again before
        anything is counted: the count is of what runs, not of what was
        signalled. On 2026-11-24 a benchmark stopped three running workers
        for its own four minutes and resumed them as it left; in between the
        governor had cut its target to nought and held all three, so they
        ran outside its count for fifty-two minutes beside the live game.
        """
        self.held &= {row.pid for row in workers}
        for row in workers:
            if row.pid in self.held and not row.stopped:
                self._signal_one(row.pid, signal.SIGSTOP)
        background = set() if self.background_priority is None else {
            row.pid for row in workers if row.priority <= self.background_priority}

        def stop_one(row: ProcessRow) -> None:
            if self._signal_one(row.pid, signal.SIGSTOP):
                self.held.add(row.pid)

        def resume_one(row: ProcessRow) -> None:
            if row.pid in background:
                self.lift(row.pid)
            self._signal_one(row.pid, signal.SIGCONT)
            self.held.discard(row.pid)

        # A parked worker is not a running one, whatever the count says.
        for row in workers:
            if row.pid in background and row.pid not in self.held:
                stop_one(row)
        running = sorted((row for row in workers if row.pid not in self.held),
                         key=lambda row: -row.cpu_seconds)
        stopped = sorted((row for row in workers if row.pid in self.held),
                         key=lambda row: (row.pid in background, row.cpu_seconds))
        changed = False
        while len(running) > target:
            stop_one(running.pop(0))
            changed = True
        while len(running) < target and stopped:
            row = stopped.pop(0)
            resume_one(row)
            running.append(row)
            changed = True
        if changed:
            self.rotated_at = now
        elif running and stopped and now - self.rotated_at >= WORKER_ROTATE_SECONDS:
            self.rotated_at = now
            ahead, behind = running[0], stopped[0]
            if ahead.cpu_seconds - behind.cpu_seconds >= WORKER_ROTATE_GAP_SECONDS:
                stop_one(ahead)
                resume_one(behind)
        # A stop that could not be delivered leaves that worker running.
        return sum(1 for row in workers if row.pid not in self.held)

    def _serve(self, group: int, stop: threading.Event) -> None:
        self.group_cpu_by_pid = None
        host_before: tuple[int, ...] | None = None
        cpu_before: float | None = None
        workers: list[ProcessRow] = []
        foreground: str | None = None
        worker_target: int | None = None
        was_whole = False
        # (monotonic time, cores the rest of the host used) for recent windows.
        rest_seen: collections.deque[tuple[float, float]] = collections.deque()
        # (monotonic time, workers that ran) while the present load built up.
        ran_seen: collections.deque[tuple[float, int]] = collections.deque()
        while not stop.is_set():
            if host_before is None or cpu_before is None:
                host_before, cpu_before, workers, foreground = self._probe(group)
            if host_before is None or cpu_before is None:
                # No measurement means no pausing: the games run as launched.
                self.held.clear()
                if not self._signal(group, signal.SIGCONT):
                    return
                stop.wait(GOVERNOR_WINDOW_SECONDS)
                continue
            started = time.monotonic()
            running = 0.0
            duty = self.duty
            # The ceilings that applied at the probe that opened this window.
            reserved_now = self.reserved_active
            base_ceiling = (self.reserved_ceiling
                            if reserved_now and self.reserved_ceiling is not None
                            else self.ceiling)
            base_load_ceiling = (self.reserved_load_ceiling if reserved_now else self.load_ceiling)
            ceilings_now = dict(self.standing_back)
            load_ceiling = min(
                (limit for limit in (base_load_ceiling, self.standing_load) if limit is not None),
                default=None)
            self._read_power(started)
            if self.on_battery:
                duty = 0.0
            whole = len(workers) >= 2
            ran = 0
            if whole:
                # Whole workers: the plan is a count, held for the whole window.
                if not was_whole:
                    # ⚠ The slice plan ends a window with the WHOLE GROUP stopped,
                    # and the group is more than workers: the segment's launcher
                    # starts the other workers and merges every finished game.
                    # 2026-11-22, mbp-m5-max-128, the first segment under whole
                    # workers: sliced while it had one worker, the launcher was
                    # left stopped when the second arrived, and twelve of
                    # fourteen workers were never started.
                    self.held.clear()
                    if not self._signal(group, signal.SIGCONT):
                        return
                if worker_target is None:
                    # From nothing, one worker a window: a governor that takes
                    # over a running segment (a daemon restart) must not let
                    # every worker run until its first reading, and a segment
                    # that has just grown to two workers loses nothing by it.
                    worker_target = 0
                ran = self._apply_workers(
                    workers, 0 if self.on_battery else min(worker_target, len(workers)), started)
                stop.wait(GOVERNOR_WINDOW_SECONDS)
            else:
                if self.held:
                    # The group stopped being several workers (one is left):
                    # nothing may stay stopped under the slice plan's SIGCONT.
                    self.held.clear()
                    worker_target = None
                while not stop.is_set():
                    elapsed = time.monotonic() - started
                    if elapsed >= GOVERNOR_WINDOW_SECONDS:
                        break
                    period = min(GOVERNOR_PERIOD_SECONDS, GOVERNOR_WINDOW_SECONDS - elapsed)
                    run_for = period * duty
                    if run_for > 0:
                        if not self._signal(group, signal.SIGCONT):
                            return
                        resumed = time.monotonic()
                        stop.wait(run_for)
                        # Count the run the group really got: on a saturated host
                        # this thread wakes late, so the group runs past run_for.
                        running += time.monotonic() - resumed
                    if period - run_for > 0 and not stop.is_set():
                        if not self._signal(group, signal.SIGSTOP):
                            return
                        stop.wait(period - run_for)
            if stop.is_set():
                return
            was_whole = whole
            window = time.monotonic() - started
            # The window's closing sample opens the next one: two probes per
            # window would double the ``ps`` cost for no information.
            background_before = self.background_cpu
            group_before = self.group_cpu_by_pid
            host_after, cpu_after, workers_after, foreground_after = self._probe(group)
            busy = (busy_fraction(host_before, host_after)
                    if host_after is not None else None)
            host_before, cpu_before_window, cpu_before = host_after, cpu_before, cpu_after
            total = len(workers)
            workers, foreground_now, foreground = workers_after, foreground, foreground_after
            if busy is None or cpu_after is None or window <= 0:
                continue
            if group_before is not None and self.group_cpu_by_pid is not None:
                group_cores = group_cores_between(group_before, self.group_cpu_by_pid, window)
            else:
                group_cores = max(0.0, cpu_after - cpu_before_window) / window
            background = min(max(0.0, busy * self.cores - group_cores),
                             background_cores_between(background_before,
                                                      self.background_cpu, window))
            closed = time.monotonic()
            rest_seen.append((closed, max(0.0, busy * self.cores - group_cores - background)))
            while rest_seen and closed - rest_seen[0][0] > GOVERNOR_PEAK_SECONDS:
                rest_seen.popleft()
            rest_peak = max(rest for _at, rest in rest_seen)
            # The ceiling in force while foreground work was up during the window.
            ceiling = ceilings_now.get(foreground_now, base_ceiling)
            reading: dict[str, Any] = {
                "observed_at": utc_now(),
                "ceiling_percent": round(ceiling * 100, 1),
                "host_busy_percent": round(busy * 100, 1),
                "games_cores": round(group_cores, 2),
                "background_cores": round(background, 2),
                "on_battery": self.on_battery,
            }
            if reserved_now:
                reading["reserved_self_play"] = True
            if foreground_now is not None:
                reading["foreground"] = foreground_now
            if whole:
                worker_target = governed_workers(
                    ceiling=ceiling, cores=self.cores, busy=busy, group_cores=group_cores,
                    running=ran, total=len(workers), rest_peak=rest_peak,
                    background_cores=background)
                ran_seen.append((closed, ran))
                while ran_seen and closed - ran_seen[0][0] > LOAD_MEMORY_SECONDS:
                    ran_seen.popleft()
                load = self._load() if load_ceiling is not None else None
                if load is not None and load_ceiling is not None:
                    projected = load + ran - sum(count for _at, count in ran_seen) / len(ran_seen)
                    worker_target = load_limited(
                        worker_target, running=ran, projected=projected, ceiling=load_ceiling)
                    reading.update({"load": round(load, 2), "load_projected": round(projected, 2),
                                    "load_ceiling": load_ceiling})
                if self.on_battery:
                    worker_target = 0
                applied = ran / total if total else 0.0
                new_duty = worker_target / len(workers) if workers else 0.0
                demand = float(total)
                reading.update({"mode": "workers", "workers": total, "workers_running": ran,
                                "workers_next": worker_target,
                                "rest_peak_cores": round(rest_peak, 2)})
            else:
                worker_target = None
                applied = min(1.0, running / window)
                new_duty, demand = governed_duty(
                    ceiling=ceiling, cores=self.cores, busy=busy, group_cores=group_cores,
                    applied_duty=applied, demand_cores=self.demand, previous_duty=duty,
                    demand_floor=float(self.workers))
                if self.on_battery:
                    new_duty = 0.0
                reading["mode"] = "slices"
            reading.update({
                "games_demand_cores": None if demand is None else round(demand, 2),
                "applied_duty": round(applied, 3),
                "next_duty": round(new_duty, 3),
            })
            with self.lock:
                # The slice plan keeps its own duty and demand across a spell
                # of whole workers, so it restarts from where it stood.
                if not whole:
                    self.duty, self.demand = new_duty, demand
                self.last = reading


class PaceMeter:
    """A running daemon's recent games-per-hour, from its own 10-second checkpoints."""

    def __init__(self, clock: Any = time.time) -> None:
        self.clock = clock
        self.batch: str | None = None
        self.samples: collections.deque[tuple[float, int]] = collections.deque()

    def note(self, batch: str, games: int) -> None:
        now = self.clock()
        if batch != self.batch:
            self.batch, self.samples = batch, collections.deque()
        self.samples.append((now, games))
        while len(self.samples) > 2 and now - self.samples[1][0] >= PACE_WINDOW_SECONDS:
            self.samples.popleft()

    def games_per_hour(self, batch: str) -> float | None:
        if batch != self.batch or len(self.samples) < 2:
            return None
        (first_at, first_games), (last_at, last_games) = self.samples[0], self.samples[-1]
        span = last_at - first_at
        if span < PACE_MIN_SPAN_SECONDS or last_games <= first_games:
            return None
        return (last_games - first_games) * 3600.0 / span


_PACE = PaceMeter()


def pace_key(batch: dict[str, Any]) -> str | None:
    """The live segment a recent pace is measured over; None while none plays.

    A batch's first segment starts only after its boundary work (analysis,
    publication, the pinned build) and a restarted daemon's segment after a
    gap: nothing plays in either, and a window keyed on the batch alone counted
    that time as pace. Measured 2026-12-11 on mbp-m4-max-128-1: a batch whose
    pinned build took 15 min read 816/h ten minutes into its segment and
    1,121/h at 32 min, with a boundary ETA of 10:14Z, while it was playing
    2,072/h (ETA about 09:07Z). A governor holding the live segment back still
    counts: that is a pace the batch really has.
    """
    if batch.get("phase") != "running":
        return None
    live = active_reservation(batch)
    if live is None or live.get("launch_state") != "running":
        return None
    return f"{batch['id']}@{live.get('seed_first')}"


class ProgressLog:
    """One human-readable progress line per interval for the service log."""

    def __init__(self, minutes: float) -> None:
        if minutes <= 0:
            raise SchedulerError("--progress-minutes must be positive")
        self.interval = minutes * 60.0
        self.next_at = 0.0

    def line(self, state: dict[str, Any], report: dict[str, Any],
             governor: dict[str, Any] | None = None, *, now: float | None = None) -> str | None:
        now = time.monotonic() if now is None else now
        if now < self.next_at:
            return None
        self.next_at = now + self.interval
        games, seats = int(report["complete_games"]), int(report["complete_seats"])
        earlier_games = sum(int(item.get("complete_games") or 0) for item in state["history"])
        earlier_seats = sum(int(item.get("complete_seats") or 0) for item in state["history"])
        goal = int(report["goal_completed_games"])
        parts = [
            f"{utc_now()} progress batch={report['batch']} phase={report['phase']}",
            f"games={games:,}/{goal:,} seats={seats:,}/{expected_seats(goal, report.get('table_mix')):,}",
            f"all_batches games={earlier_games + games:,} seats={earlier_seats + seats:,}",
        ]
        if report.get("recent_games_per_hour") is not None:
            parts.append(f"rate={report['recent_games_per_hour']:,}/h eta={report['recent_eta_at']}")
        elif report.get("games_per_hour") is not None:
            parts.append(f"rate={report['games_per_hour']:,}/h eta={report['eta_at']}")
        if governor:
            parts.append(
                f"host_cpu={governor['host_busy_percent']}% games_cores={governor['games_cores']} "
                f"background_cores={governor.get('background_cores', 0.0)} "
                f"duty={governor['applied_duty']}")
            if governor.get("workers") is not None:
                parts.append(f"workers={governor['workers_running']}/{governor['workers']}")
            if governor.get("foreground"):
                parts.append(f"ceiling={governor['ceiling_percent']}%({governor['foreground']})")
            elif governor.get("reserved_self_play"):
                parts.append(f"ceiling={governor['ceiling_percent']}%(reserved)")
            if governor.get("load_ceiling") is not None:
                parts.append(f"load={governor['load']}/{governor['load_ceiling']:g}")
            if governor.get("on_battery"):
                parts.append("PAUSED_ON_BATTERY")
        return " ".join(parts)


def new_batch(seed_floor: int, goal_games: int, *, ident: str | None = None) -> dict[str, Any]:
    """Make an unstarted batch whose only progress currency is completed games."""
    positive_int(seed_floor, name="seed floor")
    positive_int(goal_games, name="goal games")
    ident = ident or batch_id()
    if not re.fullmatch(r"[0-9A-Za-z-]+", ident):
        raise SchedulerError(f"unsafe batch id {ident!r}")
    directory = f"batches/{ident}"
    return {
        "id": ident,
        "directory": directory,
        "rows": f"{directory}/rows-continuous.jsonl",
        "analysis": f"{directory}/analysis.json",
        "goal_completed_games": goal_games,
        "phase": "running",
        "complete_games": 0,
        "complete_seats": 0,
        "wins": 0,
        "reservations": [],
        "source": None,
        "publication": {"stage": "not_started"},
        "created_at": utc_now(),
    }


def new_state(seed_floor: int, goal_games: int = DEFAULT_GOAL_GAMES, *,
              deadline_at: dt.datetime | None = None,
              next_goal_games: int | None = None) -> dict[str, Any]:
    """Initial state. ``next_seed`` moves before a game process is launched."""
    positive_int(seed_floor, name="seed floor")
    positive_int(goal_games, name="goal games")
    if deadline_at is None and next_goal_games is not None:
        raise SchedulerError("a successor goal needs a deadline")
    if deadline_at is not None and next_goal_games is None:
        raise SchedulerError("a deadline needs an explicit successor goal")
    current = new_batch(seed_floor, goal_games)
    if deadline_at is not None:
        current["deadline"] = {
            "schema": CONTINUOUS_BATCH_DEADLINE_SCHEMA,
            "deadline_at": utc_timestamp(deadline_at),
            "next_goal_completed_games": positive_int(
                next_goal_games, name="successor goal games"),
        }
    return {
        "schema": SCHEMA,
        "goal_completed_games": goal_games,
        "next_seed": seed_floor,
        "current": current,
        "history": [],
    }


def validate_state(state: dict[str, Any]) -> None:
    if state.get("schema") != SCHEMA:
        raise SchedulerError(
            f"state schema is {state.get('schema')!r}; expected {SCHEMA!r}. "
            "Refuse to guess across formats.")
    goal = positive_int(state.get("goal_completed_games"), name="state goal_completed_games")
    positive_int(state.get("next_seed"), name="state next_seed")
    current = state.get("current")
    if not isinstance(current, dict):
        raise SchedulerError("state has no current batch")
    if positive_int(current.get("goal_completed_games"), name="current goal") != goal:
        raise SchedulerError("state and current batch disagree on the completed-game goal")
    checked_relative(current.get("directory"), name="current directory")
    checked_relative(current.get("rows"), name="current rows")
    checked_relative(current.get("analysis"), name="current analysis")
    if current.get("phase") not in {"running", "frozen", "publishing", "published", "blocked"}:
        raise SchedulerError(f"unknown batch phase {current.get('phase')!r}")
    deadline = current.get("deadline")
    if deadline is not None:
        if not isinstance(deadline, dict):
            raise SchedulerError("batch deadline must be an object")
        if deadline.get("schema") != CONTINUOUS_BATCH_DEADLINE_SCHEMA:
            raise SchedulerError(
                f"batch deadline schema is {deadline.get('schema')!r}; expected "
                f"{CONTINUOUS_BATCH_DEADLINE_SCHEMA!r}")
        parse_utc_timestamp(deadline.get("deadline_at"), name="batch deadline")
        positive_int(deadline.get("next_goal_completed_games"), name="deadline successor goal")
        if deadline.get("cutoff_at") is not None:
            cutoff_at = parse_utc_timestamp(deadline["cutoff_at"], name="deadline cutoff")
            if cutoff_at < parse_utc_timestamp(deadline["deadline_at"], name="batch deadline"):
                raise SchedulerError("deadline cutoff precedes its requested deadline")
            original_goal = positive_int(
                deadline.get("original_goal_completed_games"), name="deadline original goal")
            actual_goal = positive_int(
                deadline.get("actual_completed_games"), name="deadline actual games")
            if actual_goal > original_goal:
                raise SchedulerError("deadline actual games exceed its original goal")
            if goal != actual_goal:
                raise SchedulerError("deadline cutoff and state goal disagree")
            raw_rows = checked_relative(deadline.get("raw_rows"), name="deadline raw rows")
            frozen_rows = checked_relative(deadline.get("frozen_rows"), name="deadline frozen rows")
            if current.get("rows") != frozen_rows or current.get("raw_rows") != raw_rows:
                raise SchedulerError("deadline cutoff row paths disagree with the current batch")
            raw_hash = deadline.get("raw_rows_sha256")
            if not isinstance(raw_hash, str) or not re.fullmatch(r"[0-9a-f]{64}", raw_hash):
                raise SchedulerError("deadline raw row hash is not a SHA-256 digest")
            dropped = deadline.get("dropped_trailing_records")
            if isinstance(dropped, bool) or not isinstance(dropped, int) or dropped < 0:
                raise SchedulerError("deadline dropped trailing record count is invalid")
        elif current.get("phase") != "running":
            raise SchedulerError("an uncut deadline batch cannot leave the running phase")
    reservations = current.get("reservations")
    if not isinstance(reservations, list):
        raise SchedulerError("current reservations must be a list")
    previous_last = 0
    for index, reservation in enumerate(reservations):
        if not isinstance(reservation, dict):
            raise SchedulerError(f"reservation {index} is not an object")
        first = positive_int(reservation.get("seed_first"), name=f"reservation {index} seed_first")
        last = positive_int(reservation.get("seed_last"), name=f"reservation {index} seed_last")
        games = positive_int(reservation.get("target_games"), name=f"reservation {index} target_games")
        if last - first + 1 != games:
            raise SchedulerError(f"reservation {index} seed window does not equal its target games")
        launch_state = reservation.get("launch_state")
        if launch_state is not None and launch_state not in {"reserved", "running", "finished"}:
            raise SchedulerError(f"reservation {index} has an unknown launch state")
        if reservation.get("returncode") is None and launch_state == "finished":
            raise SchedulerError(f"reservation {index} is finished but has no exit record")
        if reservation.get("returncode") is not None and launch_state in {"reserved", "running"}:
            raise SchedulerError(f"reservation {index} has both an exit record and a live launch state")
        if index and first <= previous_last:
            raise SchedulerError("state reservations overlap or are out of order")
        previous_last = last
    if reservations and state["next_seed"] <= previous_last:
        raise SchedulerError("state next_seed reuses a reserved seed")
    if not isinstance(state.get("history"), list):
        raise SchedulerError("state history must be a list")


def load_state(path: Path, *, seed_floor: int | None, goal_games: int,
               deadline_at: dt.datetime | None = None,
               next_goal_games: int | None = None) -> dict[str, Any]:
    if path.exists():
        try:
            state = json.loads(path.read_text(encoding="utf-8"))
        except json.JSONDecodeError as error:
            raise SchedulerError(f"state {path} is invalid JSON: {error}") from error
        if not isinstance(state, dict):
            raise SchedulerError(f"state {path} is not an object")
        validate_state(state)
        if state["goal_completed_games"] != goal_games:
            deadline = state["current"].get("deadline")
            consumed_deadline = (
                isinstance(deadline, dict)
                and deadline.get("original_goal_completed_games") == goal_games
                and deadline.get("next_goal_completed_games") == next_goal_games
                and deadline.get("cutoff_at") is not None
            )
            successor_rotation = (
                next_goal_games is not None
                and state.get("history")
                and state["goal_completed_games"] == next_goal_games
                and deadline is None
            )
            # A ``cut`` deadline was never a command-line contract: the daemon
            # wrote it itself, its successor goal is the original goal, so the
            # unchanged service arguments must keep loading the frozen state.
            cut_deadline = (
                isinstance(deadline, dict)
                and deadline.get("requested_via") == DEADLINE_REQUESTED_VIA_CUT
                and deadline.get("original_goal_completed_games") == goal_games
                and deadline.get("cutoff_at") is not None
            )
            if not consumed_deadline and not successor_rotation and not cut_deadline:
                raise SchedulerError(
                    f"state has a {state['goal_completed_games']:,}-game boundary, not "
                    f"the requested {goal_games:,}. Start a distinct state directory instead.")
        return state
    if seed_floor is None:
        raise SchedulerError(
            f"no state exists at {path}; pass --seed-floor once so its first range is explicit")
    return new_state(seed_floor, goal_games, deadline_at=deadline_at,
                     next_goal_games=next_goal_games)


def batch_directory(state_root: Path, batch: dict[str, Any]) -> Path:
    return state_path(state_root, batch["directory"])


def rows_path(state_root: Path, batch: dict[str, Any]) -> Path:
    return state_path(state_root, batch["rows"])


def analysis_path(state_root: Path, batch: dict[str, Any]) -> Path:
    return state_path(state_root, batch["analysis"])


def empty_status() -> dict[str, Any]:
    return {
        "complete_games": 0,
        "complete_seats": 0,
        "wins": 0,
        "records": 0,
        "reserved_seed_windows": [],
        "partial": True,
    }


def expected_seats(games: int, table_mix: str | None) -> int:
    """The seats of ``games`` games: exact for standard ones, the mix's share else."""
    if not table_mix or table_mix == STANDARD_ONLY:
        return games * STANDARD_PLAYERS
    weights = dict(entry.split(":") for entry in table_mix.split(","))
    seats = sum(int(weight) * TABLE_SEATS[table] for table, weight in weights.items())
    return round(games * seats / sum(map(int, weights.values())))


def table_mix(value: str) -> str:
    """A ``--table-mix`` value ``gene_screen`` will take.

    Checked at launch: a batch keeps the mix it begins with, so one the engine
    refuses would hold the batch at its first segment for good.
    """
    if value == STANDARD_ONLY:
        return value
    found = re.fullmatch(r"cpl:([1-9]\d{0,2})(?:,standard:([1-9]\d{0,2}))?", value)
    if found is None:
        raise argparse.ArgumentTypeError(
            f"{value!r} is not a mix such as {TABLE_MIX}, nor '{STANDARD_ONLY}'")
    cpl, standard = int(found[1]), int(found[2] or 0)
    masks = VICTORY_MASK.count(",") + 1
    if standard and math.gcd((cpl + standard) // math.gcd(cpl, standard), masks) > 1:
        raise argparse.ArgumentTypeError(
            f"{value} repeats in step with the {masks} victory masks, so its standard games "
            "would not meet all of them")
    return value


def known_windows(batch: dict[str, Any]) -> set[tuple[int, int, int]]:
    return {
        (reservation["seed_first"], reservation["seed_last"], reservation["target_games"])
        for reservation in batch["reservations"]
    }


# The last validated summary per rows file, keyed by the file's identity and
# size at the moment it was read. ⚠ Measured 2026-10-25 on mbp-m5-max-128:
# the live segment's progress checkpoint re-parsed the whole ledger every
# 10 s — 233 MB / 18,861 records at 3,143 games, 3.3 CPU-seconds a parse —
# so the daemon held roughly a third of a core at normal priority, more than
# the throttled games themselves, and the cost grew with every game.
# ⚠ Once per change was not enough once the games ran unthrottled: at 29
# games a minute (mbp-m4-max-128-1, 2026-12-10) the file changes between any
# two checkpoints, and one read of a 10,000-game batch's 874 MB took 15.7 s of
# CPU and 4.1 GB. So a change is read incrementally too: `_READERS` keeps one
# reader per rows file, which reads only the bytes appended since its last
# read and keeps six fields of each seat row.
_SUMMARY_CACHE: dict[Path, tuple[tuple[int, int, int, int], dict[str, Any]]] = {}
_READERS: dict[Path, IncrementalSummary] = {}


def ledger_signature(rows: Path) -> tuple[int, int, int, int]:
    stat = rows.stat()
    return (stat.st_dev, stat.st_ino, stat.st_size, stat.st_mtime_ns)


def summarize_once_per_change(rows: Path) -> dict[str, Any]:
    """``summarize`` again only after the rows file has changed.

    The writer only appends, so an unchanged identity, size and mtime means
    unchanged bytes. The signature is taken before the read: a write that
    lands mid-read leaves the cached key older than the file, and the next
    call reads again. A ledger the reader refuses is never cached. A change
    is read by the file's :class:`IncrementalSummary`, whose answer is
    ``summarize``'s for the same bytes.
    """
    signature = ledger_signature(rows)
    cached = _SUMMARY_CACHE.get(rows)
    if cached is not None and cached[0] == signature:
        return copy.deepcopy(cached[1])
    reader = _READERS.get(rows)
    if reader is None:
        reader = _READERS[rows] = IncrementalSummary(rows)
    status = reader.summarize()
    _SUMMARY_CACHE[rows] = (signature, copy.deepcopy(status))
    return status


def refresh_status(state_root: Path, state: dict[str, Any]) -> dict[str, Any]:
    """Read rows through the one validated reader and bind them to state reservations."""
    batch = state["current"]
    rows = rows_path(state_root, batch)
    if not rows.exists():
        status = empty_status()
    else:
        try:
            status = summarize_once_per_change(rows)
        except LedgerError as error:
            raise SchedulerError(f"rows {rows} are not safe to count: {error}") from error
    # The reader has checked each window's seats against its own tables.
    declared = {
        (item["seed_first"], item["seed_last"], item["target_games"])
        for item in status["reserved_seed_windows"]
    }
    unknown = declared - known_windows(batch)
    if unknown:
        raise SchedulerError(
            "rows contain a header outside this scheduler state: "
            + ", ".join(f"{first}..{last}" for first, last, _ in sorted(unknown)))
    if any(item["players"] != STANDARD_PLAYERS for item in status["reserved_seed_windows"]):
        raise SchedulerError(
            f"rows are not the six-major standard screen (expected {STANDARD_PLAYERS} seats/game)")
    mix = batch.get("table_mix", STANDARD_ONLY)
    if any(item.get("table_mix", STANDARD_ONLY) != mix for item in status["reserved_seed_windows"]) \
            and "table_mix" in batch:
        raise SchedulerError(f"rows were not dealt this batch's tables ({mix})")
    games = int(status["complete_games"])
    seats = int(status["complete_seats"])
    if mix == STANDARD_ONLY and seats != games * STANDARD_PLAYERS:
        raise SchedulerError("validated status does not conserve six seats per completed game")
    if int(status["wins"]) != games:
        raise SchedulerError("validated status does not conserve exactly one win per game")
    goal = int(batch["goal_completed_games"])
    if games > goal:
        raise SchedulerError(
            f"rows contain {games:,} completed games, beyond this batch's hard {goal:,}-game boundary")
    batch["complete_games"] = games
    batch["complete_seats"] = seats
    batch["wins"] = int(status["wins"])
    batch["last_status"] = status
    return status


def reserve_segment(state: dict[str, Any], status: dict[str, Any]) -> dict[str, Any]:
    """Reserve all remaining games before spawning them; do not reuse interrupted seeds."""
    batch = state["current"]
    games = int(status["complete_games"])
    goal = int(batch["goal_completed_games"])
    remaining = goal - games
    if remaining < 1:
        raise SchedulerError("cannot reserve a segment after the completed-game boundary")
    first = int(state["next_seed"])
    last = first + remaining - 1
    reservation = {
        "seed_first": first,
        "seed_last": last,
        "target_games": remaining,
        "target_seats": expected_seats(remaining, batch.get("table_mix")),
        "reserved_at": utc_now(),
        "launch_state": "reserved",
        "returncode": None,
    }
    batch["reservations"].append(reservation)
    # Persist this before launching. A crash now wastes seeds, never repeats them.
    state["next_seed"] = last + 1
    return reservation


def run_checked(command: Iterable[str], *, cwd: Path, description: str,
                env: dict[str, str] | None = None,
                log_path: Path | None = None) -> subprocess.CompletedProcess[str]:
    if log_path is not None:
        print(f"{utc_now()} {description}: started; log={log_path}", flush=True)
    result = subprocess.run(
        list(command), cwd=cwd, text=True, capture_output=True, check=False,
        env=None if env is None else {**os.environ, **env},
    )
    if log_path is not None:
        log_path.parent.mkdir(parents=True, exist_ok=True)
        log_path.write_text(
            f"{description}\nexit={result.returncode}\n\nstdout:\n{result.stdout}"
            f"\nstderr:\n{result.stderr}", encoding="utf-8")
    if result.returncode != 0:
        # Cargo puts the failing test and assertion on stdout, but its generic
        # "test failed" footer on stderr. Preserve both, even when both exist.
        detail = f"stdout:\n{result.stdout[-2000:]}\nstderr:\n{result.stderr[-2000:]}"
        location = f"; full log: {log_path}" if log_path is not None else ""
        raise CommandFailed(f"{description} failed ({result.returncode}){location}: {detail}",
                            result.returncode)
    if log_path is not None:
        print(f"{utc_now()} {description}: passed", flush=True)
    return result


def git_output(repo: Path, *args: str) -> str:
    return run_checked(["git", "-C", str(repo), *args], cwd=repo, description="git command").stdout.strip()


# The pinned gene_screen is built with a profile of its own games (profile-
# guided optimisation): an instrumented build plays a few games, and the
# release build is laid out by what they ran. The games are the same; only
# the machine code differs. Measured 2026-11-26 on mbp-m5-max-128 (the
# `civvis` binary, trained on seeds 1-3, played on seeds 7-9, 120 turns):
# identical games, 14% fewer instructions, 4.4-5.5% fewer cycles.
PGO_TRAINING_GAMES = 3
# From this seed the 70:30 mix deals two CPL games and a standard one.
PGO_TRAINING_SEED = 26_081_905

# A panic ends the pinned binary at once instead of unwinding. A panicking
# game ends its segment either way (the work pool re-raises it), and without
# landing pads the compiler lays the rest out tighter.
# Measured 2026-12-22 on mbp-m5-pro-64, both arms profile-guided, 15 pairs of
# 3 games: identical games, 1.8% fewer cycles, 2.9% fewer instructions.
PINNED_BUILD_ENV = {"CARGO_PROFILE_RELEASE_PANIC": "abort"}


def llvm_profdata() -> Path | None:
    """The toolchain's own `llvm-profdata` (rustup's `llvm-tools`), or None."""
    try:
        sysroot = subprocess.run(["rustc", "--print", "sysroot"], text=True, capture_output=True,
                                 check=True, timeout=60).stdout.strip()
        host = next(line.split(":", 1)[1].strip() for line in subprocess.run(
            ["rustc", "-vV"], text=True, capture_output=True, check=True, timeout=60).stdout.splitlines()
            if line.startswith("host:"))
    except (OSError, subprocess.SubprocessError, StopIteration):
        return None
    tool = Path(sysroot) / "lib" / "rustlib" / host / "bin" / "llvm-profdata"
    return tool if tool.is_file() else None


def prune_pinned_build_intermediates(source_dir: Path) -> int:
    """Remove intermediate Cargo/PGO build files after ``gene_screen`` is built.

    A detached batch source is immutable and never rebuilt; keeping only the
    release binary (and ``target/pgo/merged.profdata``, when produced) shrinks
    each pinned source's ``target/`` from ~550 MB to ~25 MB. Returns how many
    entries were removed.
    """
    release = source_dir / "target" / "release"
    if not (release / "gene_screen").is_file():
        return 0
    removed = 0
    for path in (
        release / "deps",
        release / "incremental",
        release / "build",
        release / ".fingerprint",
        release / "examples",
        release / "gene_screen.d",
        release / "gene_screen.dSYM",
        source_dir / "target" / "pgo" / "instrumented",
        source_dir / "target" / "pgo" / "raw",
        source_dir / "target" / "pgo" / "training.jsonl",
    ):
        if path.is_symlink():
            continue
        if path.is_dir():
            shutil.rmtree(path, ignore_errors=True)
            removed += 1
        elif path.is_file():
            try:
                path.unlink()
                removed += 1
            except OSError:
                pass
    return removed


def build_gene_screen(source_dir: Path, build_jobs: int | None = None,
                      profdata: Path | None = None) -> str:
    """Build `target/release/gene_screen` in `source_dir`; say how it was built.

    With `llvm-profdata` at hand the build is profile-guided (``"pgo"``);
    without it, or when any step of that fails, it is the plain release build
    it always was (``"plain"``), so a batch never waits on the optimisation.
    """
    build = [
        "cargo",
        "build",
        "--release",
        "--locked",
        "--features",
        "developer-tools",
        "--bin",
        "gene_screen",
        # The one build per batch shares the machine on the games' budget.
        *(["--jobs", str(build_jobs)] if build_jobs is not None else []),
    ]
    tool = profdata if profdata is not None else llvm_profdata()
    if tool is None:
        # Said out loud because nothing else says it: the batch runs either
        # way, and a 10,000-game batch on mbp-m4-max-128-1 (2026-12-10) was
        # built plain on a toolchain without the component, with no line
        # anywhere to show it.
        print(f"{utc_now()} no llvm-profdata in this toolchain, so gene_screen is built "
              "without a profile (3-5% more cycles a game, measured 2026-11-24); "
              "`rustup component add llvm-tools` gives the next batch its profile", flush=True)
    if tool is not None:
        work = source_dir / "target" / "pgo"
        raw, instrumented, merged = work / "raw", work / "instrumented", work / "merged.profdata"
        try:
            shutil.rmtree(work, ignore_errors=True)
            run_checked(build, cwd=source_dir, description="build instrumented gene_screen",
                        env={**PINNED_BUILD_ENV, "RUSTFLAGS": f"-Cprofile-generate={raw}",
                             "CARGO_TARGET_DIR": str(instrumented)})
            run_checked([str(instrumented / "release" / "gene_screen"), "--games", str(PGO_TRAINING_GAMES),
                         "--start-seed", str(PGO_TRAINING_SEED), "--jobs", "1", "--quiet",
                         "--victory-mask", VICTORY_MASK,
                         *(["--table-mix", TABLE_MIX]
                           if (source_dir / TABLE_MIX_SOURCE).is_file() else []),
                         "--out", str(work / "training.jsonl")],
                        cwd=source_dir, description="play gene_screen's training games")
            run_checked([str(tool), "merge", "-o", str(merged), str(raw)], cwd=source_dir,
                        description="merge gene_screen's profile")
            run_checked(build, cwd=source_dir, description="build pinned gene_screen",
                        env={**PINNED_BUILD_ENV, "RUSTFLAGS": f"-Cprofile-use={merged}"})
            prune_pinned_build_intermediates(source_dir)
            return "pgo"
        except (SchedulerError, OSError) as error:
            print(f"{utc_now()} profile-guided build failed, building without a profile: {error}",
                  flush=True)
        finally:
            # The instrumented build is several gigabytes and is not needed again.
            shutil.rmtree(instrumented, ignore_errors=True)
    run_checked(build, cwd=source_dir, description="build pinned gene_screen", env=PINNED_BUILD_ENV)
    prune_pinned_build_intermediates(source_dir)
    return "plain"


def checkout_detached_source(repo: Path, source_dir: Path, commit: str) -> None:
    """Create a detached source worktree, sharing unchanged large files copy-on-write.

    Each plain worktree writes ~1.5 GB of unchanged evidence under ``docs/``.
    Reusing :func:`civvis_collab.populate_worktree` clones unchanged large files
    copy-on-write on APFS/reflink filesystems and falls back to Git's normal
    checkout everywhere else.
    """
    source_dir.parent.mkdir(parents=True, exist_ok=True)
    try:
        import civvis_collab
    except ImportError:
        civvis_collab = None
    if civvis_collab is not None and hasattr(civvis_collab, "populate_worktree"):
        run_checked(
            ["git", "-C", str(repo), "worktree", "add", "--no-checkout", "--detach",
             str(source_dir), commit],
            cwd=repo,
            description="create detached batch source",
        )
        if not source_dir.is_dir():
            return
        try:
            civvis_collab.populate_worktree(repo, source_dir)
            return
        except Exception:
            run_checked(
                ["git", "-C", str(source_dir), "reset", "--hard", "-q", commit],
                cwd=source_dir,
                description="checkout detached batch source",
            )
            return
    run_checked(
        ["git", "-C", str(repo), "worktree", "add", "--detach", str(source_dir), commit],
        cwd=repo,
        description="create detached batch source",
    )


def prepare_source(state_root: Path, repo: Path, *, build_jobs: int | None = None,
                   commit: str | None = None) -> dict[str, str]:
    """Pin a clean detached worktree of ``origin/main`` as it is now and build it.

    With ``commit``, that commit instead (a serial publication's own head).
    """
    if commit is None:
        run_checked(["git", "-C", str(repo), "fetch", "origin", "main"], cwd=repo,
                    description="fetch origin/main")
        commit = git_output(repo, "rev-parse", "origin/main")
    else:
        commit = git_output(repo, "rev-parse", "--verify", f"{commit}^{{commit}}")
    source_dir = state_root / "sources" / commit
    if source_dir.exists():
        if not (source_dir / ".git").exists():
            raise SchedulerError(f"source path exists but is not a Git worktree: {source_dir}")
        actual = git_output(source_dir, "rev-parse", "HEAD")
        if actual != commit:
            raise SchedulerError(f"source worktree {source_dir} is {actual}, expected {commit}")
    else:
        checkout_detached_source(repo, source_dir, commit)
    if git_output(source_dir, "status", "--porcelain"):
        raise SchedulerError(f"detached batch source is dirty: {source_dir}")
    built = build_gene_screen(source_dir, build_jobs)
    binary = source_dir / "target" / "release" / "gene_screen"
    if not binary.is_file():
        raise SchedulerError(f"release build did not produce {binary}")
    return {
        "commit": commit,
        "worktree": str(source_dir),
        "binary": str(binary),
        "binary_sha256": sha256_file(binary),
        "build": built,
    }


def ensure_source(state_root: Path, state: dict[str, Any], repo: Path, *,
                  build_jobs: int | None = None, prebuilt: bool = False,
                  speculative: bool = False) -> dict[str, str]:
    """Pin one clean detached source and binary for the *current* batch only.

    With ``prebuilt`` (``--overlap-publication``) a source a background
    ``prebuild`` finished for this boundary is adopted instead of building
    one now. A serial run pins ``origin/main`` as the boundary finds it; with
    ``speculative`` it adopts the build its publication made while waiting on
    CI, moved onto that main, when nothing it is built from changed.
    """
    batch = state["current"]
    source = batch.get("source")
    required = ("commit", "worktree", "binary", "binary_sha256")
    if isinstance(source, dict):
        if not all(isinstance(source.get(key), str) and source[key] for key in required):
            raise SchedulerError("stored batch source is incomplete")
        binary = Path(source["binary"])
        if not binary.is_file() or sha256_file(binary) != source["binary_sha256"]:
            raise SchedulerError(
                "the pinned batch binary is missing or changed; do not silently rebuild a live batch")
        return {key: str(source[key]) for key in required}
    if prebuilt:
        pinned = adopt_prebuilt_source(state_root)
    elif speculative:
        pinned = adopt_prebuilt_source(state_root, onto_main_of=repo)
    else:
        pinned = None
    if pinned is None:
        pinned = prepare_source(state_root, repo, build_jobs=build_jobs)
    batch["source"] = pinned
    return {key: str(pinned[key]) for key in required}


def enter_background() -> bool:
    """Put this process, and every process it starts from now on, in darwin-background.

    macOS only; False where it is not available or did not take.
    """
    if sys.platform != "darwin":
        return False
    try:
        result = subprocess.run(["/usr/sbin/taskpolicy", "-b", "-p", str(os.getpid())],
                                check=False, stdout=subprocess.DEVNULL,
                                stderr=subprocess.DEVNULL, timeout=5)
    except (OSError, subprocess.TimeoutExpired):
        return False
    return result.returncode == 0


def lift_prebuild_from_background(lock_path: Path) -> int:
    """Lift every process of the running prebuild out of darwin-background.

    The prebuild writes its pid into its lock; it leads its own process group
    (``Prebuilder`` starts it in a new session), so the group is every cargo
    and rustc it started. A lifted process's later children start lifted;
    the ones already running are lifted one by one, so this is called on
    every poll of the wait. Returns how many processes it lifted.
    """
    if sys.platform != "darwin":
        return 0
    holder = prebuild_lock_holder(lock_path)
    if holder is None:
        return 0
    leader = holder[0]
    try:
        listed = subprocess.run(["/bin/ps", "-o", "command=", "-p", str(leader)],
                                capture_output=True, text=True, check=False, timeout=5).stdout
        # A pid the lock names may have been reused since; lift only a prebuild.
        if "prebuild" not in listed:
            return 0
        members = subprocess.run(["/usr/bin/pgrep", "-g", str(leader)], capture_output=True,
                                 text=True, check=False, timeout=5).stdout.split()
    except (OSError, ValueError, subprocess.TimeoutExpired):
        return 0
    for member in members:
        lift_from_background(int(member))
    return len(members)


def compiled_in_files(repo: Path, commit: str) -> set[str] | None:
    """Every file a ``src/`` file at ``commit`` compiles in, by its path in the tree.

    Read from the commit itself (``git grep``, ``git show``), so it needs no
    checkout. None when any ``include_str!``/``include_bytes!`` takes a form
    this cannot resolve; the caller then treats the build as changed.
    """
    listed = subprocess.run(["git", "-C", str(repo), "grep", "-l", "--full-name", "-E",
                             r"include_(str|bytes)!", commit, "--", "src"],
                            capture_output=True, text=True, check=False)
    if listed.returncode not in (0, 1):
        return None
    found: set[str] = set()
    for line in listed.stdout.splitlines():
        path = line.split(":", 1)[1]
        shown = subprocess.run(["git", "-C", str(repo), "show", f"{commit}:{path}"],
                               capture_output=True, text=True, check=False)
        if shown.returncode != 0:
            return None
        text = shown.stdout
        relative = _INCLUDE_RELATIVE.findall(text)
        manifest = _INCLUDE_FROM_MANIFEST.findall(text)
        if len(relative) + len(manifest) != len(_INCLUDE_ANY.findall(text)):
            return None
        for name in relative:
            resolved = os.path.normpath(os.path.join(os.path.dirname(path), name))
            if resolved.startswith(".."):
                return None
            found.add(resolved)
        found.update(os.path.normpath(name) for name in manifest)
    return found


def same_build_inputs(repo: Path, first: str, second: str) -> bool:
    """Whether ``first`` and ``second`` compile ``gene_screen`` from the same files.

    Conservative: a change under the source, data or toolchain paths, to the
    manifest, lockfile or build script, or to any file the source compiles in
    counts as a different build, and so does anything this cannot read.
    """
    if first == second:
        return True
    diff = subprocess.run(["git", "-C", str(repo), "diff", "--name-only", first, second],
                          capture_output=True, text=True, check=False)
    if diff.returncode != 0:
        return False
    changed = [path for path in diff.stdout.splitlines() if path]
    if any(path in BUILD_INPUT_FILES or path.startswith(BUILD_INPUT_PREFIXES) for path in changed):
        return False
    included = compiled_in_files(repo, first)
    return included is not None and not included.intersection(changed)


def prebuild_lock_holder(lock_path: Path) -> tuple[int, str | None] | None:
    """The pid a prebuild wrote into its lock, and the commit it was asked to build."""
    try:
        words = lock_path.read_text(encoding="utf-8").split()
        return int(words[0]), (words[1] if len(words) > 1 else None)
    except (OSError, ValueError, IndexError):
        return None


def stop_prebuild(lock_path: Path) -> bool:
    """End the running prebuild's process group, when its lock names a prebuild."""
    holder = prebuild_lock_holder(lock_path)
    if holder is None:
        return False
    leader = holder[0]
    try:
        listed = subprocess.run(["/bin/ps", "-o", "command=", "-p", str(leader)],
                                capture_output=True, text=True, check=False, timeout=5).stdout
        # A pid the lock names may have been reused since; stop only a prebuild.
        if "prebuild" not in listed:
            return False
        os.killpg(leader, signal.SIGTERM)
    except (OSError, subprocess.TimeoutExpired):
        return False
    return True


def lock_is_held(lock_path: Path) -> bool:
    """True when another process holds this exclusive ``flock``."""
    if not lock_path.exists():
        return False
    with lock_path.open("a+") as lock:
        try:
            fcntl.flock(lock.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            return True
        fcntl.flock(lock.fileno(), fcntl.LOCK_UN)
    return False


def prebuilt_source_age_seconds(record: dict[str, Any]) -> float:
    prepared = parse_utc_timestamp(record.get("prepared_at"), name="prebuilt source time")
    return (dt.datetime.now(dt.timezone.utc) - prepared).total_seconds()


def adopt_prebuilt_source(state_root: Path, *, wait_seconds: float | None = None,
                          onto_main_of: Path | None = None) -> dict[str, Any] | None:
    """Take the source a background prebuild finished, once, or say why not.

    The record is consumed whatever happens: a source that fails a check is
    never offered again, and the batch builds its own as it always did.

    With ``onto_main_of`` (a serial boundary, after its publication merged)
    the source must become ``origin/main`` as fetched now: one built from a
    commit with the same build inputs (``same_build_inputs``) is checked out
    at that main and adopted; any other is not, and a prebuild still running
    for such a commit is stopped rather than waited for.
    """
    lock_path = state_root / PREBUILD_LOCK_NAME
    wait_seconds = PREBUILD_WAIT_SECONDS if wait_seconds is None else wait_seconds
    main = None
    if onto_main_of is not None:
        run_checked(["git", "-C", str(onto_main_of), "fetch", "origin", "main"], cwd=onto_main_of,
                    description="fetch origin/main")
        main = git_output(onto_main_of, "rev-parse", "origin/main")
        holder = prebuild_lock_holder(lock_path) if lock_is_held(lock_path) else None
        if holder is not None and holder[1] is not None \
                and not same_build_inputs(onto_main_of, holder[1], main):
            stopped = stop_prebuild(lock_path)
            print(f"{utc_now()} main changed what gene_screen is built from since "
                  f"{holder[1][:12]}; {'stopped its prebuild and ' if stopped else ''}"
                  "building the source here", flush=True)
            (state_root / PREBUILT_SOURCE_NAME).unlink(missing_ok=True)
            return None
    waited = 0.0
    if lock_is_held(lock_path):
        print(f"{utc_now()} waiting for the running prebuild of the next source", flush=True)
        began = time.monotonic()
        give_up_at = began + wait_seconds
        lifted = False
        while lock_is_held(lock_path):
            # The games are over: nothing is left for it to yield to.
            if lift_prebuild_from_background(lock_path) and not lifted:
                lifted = True
                print(f"{utc_now()} lifted the prebuild out of the background", flush=True)
            if time.monotonic() >= give_up_at:
                print(f"{utc_now()} the prebuild ran past {wait_seconds / 60:g} minutes; "
                      "building the source here", flush=True)
                if onto_main_of is None:
                    learn_prebuild_lead(state_root, waited=wait_seconds, ready_for=0.0)
                return None
            time.sleep(PREBUILD_WAIT_POLL_SECONDS)
        waited = time.monotonic() - began
    path = state_root / PREBUILT_SOURCE_NAME
    if not path.exists():
        return None
    try:
        record = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        record, problem = None, f"unreadable: {error}"
    path.unlink()
    try:
        if record is None:
            raise SchedulerError(problem)
        if not isinstance(record, dict) or record.get("schema") != PREBUILT_SOURCE_SCHEMA:
            raise SchedulerError("not a prebuilt-source record")
        age = prebuilt_source_age_seconds(record)
        if age > PREBUILT_MAX_AGE_SECONDS:
            raise SchedulerError(f"prepared {age / 3600:.1f} h ago")
        binary = Path(str(record.get("binary", "")))
        if not binary.is_file() or sha256_file(binary) != record.get("binary_sha256"):
            raise SchedulerError("its binary is missing or changed")
        worktree = Path(str(record.get("worktree", "")))
        if git_output(worktree, "rev-parse", "HEAD") != record.get("commit"):
            raise SchedulerError(f"{worktree} is no longer at {record.get('commit')}")
        if git_output(worktree, "status", "--porcelain"):
            raise SchedulerError(f"{worktree} is dirty")
        built_from = str(record["commit"])
        if main is not None and main != built_from:
            if not same_build_inputs(onto_main_of, built_from, main):
                raise SchedulerError(
                    f"main changed what gene_screen is built from since {built_from[:12]}")
            run_checked(["git", "-C", str(worktree), "checkout", "--quiet", "--detach", main],
                        cwd=worktree, description="move the prebuilt source onto main")
            if git_output(worktree, "rev-parse", "HEAD") != main \
                    or git_output(worktree, "status", "--porcelain") \
                    or sha256_file(binary) != record.get("binary_sha256"):
                raise SchedulerError(f"{worktree} did not move cleanly onto {main[:12]}")
            record["commit"] = main
    except SchedulerError as error:
        print(f"{utc_now()} not adopting the prebuilt source ({error}); building the source here",
              flush=True)
        return None
    source = {key: str(record[key]) for key in
              ("commit", "worktree", "binary", "binary_sha256", "build", "prepared_at")}
    moved = "" if main is None or main == built_from else f", built from {built_from[:12]}"
    print(f"{utc_now()} adopted prebuilt source {source['commit']} ({source['build']} build, "
          f"prepared {age / 60:.0f} min before this boundary{moved})", flush=True)
    # A serial boundary's build starts with its publication, not on a lead.
    if onto_main_of is None:
        learn_prebuild_lead(state_root, waited=waited, ready_for=0.0 if waited else age)
    return source


def run_prebuild(state_root: Path, repo: Path, *, build_jobs: int | None = None,
                 commit: str | None = None, foreground: bool = False) -> int:
    """Build the next batch's source now and record it for adoption.

    By default ``origin/main`` as it is now, at low priority beside the games
    (``--overlap-publication``). A serial boundary's publication asks for its
    own head (``commit``) in the ``foreground``: its games are stopped.
    """
    state_root.mkdir(parents=True, exist_ok=True)
    with (state_root / PREBUILD_LOCK_NAME).open("a+") as lock:
        try:
            fcntl.flock(lock.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            print(f"{utc_now()} a prebuild already holds {state_root / PREBUILD_LOCK_NAME}", flush=True)
            return 0
        lock.seek(0)
        lock.truncate()
        lock.write(f"{os.getpid()}\n" + (f"{commit}\n" if commit else ""))
        lock.flush()
        if not foreground and not enter_background():
            try:
                os.nice(PREBUILD_NICENESS)
            except OSError:
                pass
        print(f"{utc_now()} prebuild: fetching and building the next source"
              + (f" from {commit[:12]}" if commit else ""), flush=True)
        source = prepare_source(state_root, repo, build_jobs=build_jobs, commit=commit)
        atomic_json(state_root / PREBUILT_SOURCE_NAME, {
            "schema": PREBUILT_SOURCE_SCHEMA, "prepared_at": utc_now(), **source})
        print(f"{utc_now()} prebuild: {source['commit']} ready ({source['build']} build)", flush=True)
    return 0


def spawn_detached(command: list[str], log: Path, cwd: Path) -> None:
    """Start ``command`` in its own session, appending its output to ``log``."""
    log.parent.mkdir(parents=True, exist_ok=True)
    with log.open("ab") as output:
        subprocess.Popen(command, cwd=cwd, stdout=output, stderr=subprocess.STDOUT,
                         start_new_session=True)


def start_speculative_prebuild(state_root: Path, repo: Path, publication_worktree: Path, *,
                               build_jobs: int | None = None, spawn: Any = None) -> bool:
    """Build a serial publication's head while it waits on CI; see ``BUILD_INPUT_FILES``."""
    if lock_is_held(state_root / PREBUILD_LOCK_NAME):
        return False
    head = git_output(publication_worktree, "rev-parse", "HEAD")
    command = [sys.executable, str(CHILD_ENTRYPOINT), "prebuild",
               "--state-dir", str(state_root), "--repo", str(repo),
               "--commit", head, "--foreground",
               *(["--jobs", str(build_jobs)] if build_jobs is not None else [])]
    (spawn or spawn_detached)(command, state_root / "logs" / "prebuild.log", repo)
    print(f"{utc_now()} prebuild_started from the publication head {head[:12]} "
          "while it waits on CI", flush=True)
    return True


def boundary_eta_seconds(batch: dict[str, Any], *, complete: int | None = None) -> float | None:
    """Seconds to the boundary at the live segment's own pace, once it has one."""
    live = active_reservation(batch) if batch["phase"] == "running" else None
    if live is None or live.get("launch_state") != "running" \
            or not isinstance(live.get("complete_games_at_start"), int):
        return None
    games = int(batch.get("complete_games") or 0) if complete is None else complete
    started = parse_utc_timestamp(live.get("started_at"), name="live segment start")
    elapsed = (dt.datetime.now(dt.timezone.utc) - started).total_seconds()
    played = games - int(live["complete_games_at_start"])
    if elapsed < 60 or played <= 0:
        return None
    return (int(batch["goal_completed_games"]) - games) * elapsed / played


def learned_prebuild_lead(state_root: Path, floor: float = PREBUILD_LEAD_SECONDS) -> float:
    """The lead the last boundary asked for, or the floor when it left none."""
    try:
        lead = json.loads((state_root / PREBUILD_LEAD_NAME).read_text(encoding="utf-8"))["lead_seconds"]
    except (OSError, ValueError, KeyError, TypeError):
        return floor
    if isinstance(lead, bool) or not isinstance(lead, (int, float)):
        return floor
    return min(max(float(lead), floor), PREBUILD_LEAD_MAX_SECONDS)


def learn_prebuild_lead(state_root: Path, *, waited: float, ready_for: float) -> float:
    """Write the next boundary's lead from how this one found its prebuild.

    ``waited`` is how long the games stood still for it, and ``ready_for`` how
    long it had stood finished; at most one of them is more than zero.
    """
    before = learned_prebuild_lead(state_root)
    spare = max(0.0, ready_for - PREBUILD_READY_MARGIN_SECONDS)
    lead = before + PREBUILD_LIFTED_SPEEDUP * waited - spare / 2
    lead = min(max(lead, PREBUILD_LEAD_SECONDS), PREBUILD_LEAD_MAX_SECONDS)
    if lead != before:
        atomic_json(state_root / PREBUILD_LEAD_NAME, {
            "lead_seconds": round(lead, 1), "waited_seconds": round(waited, 1),
            "ready_for_seconds": round(ready_for, 1), "observed_at": utc_now()})
        print(f"{utc_now()} the next prebuild starts {lead / 60:.0f} min before its boundary "
              f"(was {before / 60:.0f})", flush=True)
    return lead


class Prebuilder:
    """Start a background ``prebuild`` for a batch, once its boundary is near.

    One that ends with nothing ready is tried again (``PREBUILD_RETRY_SECONDS``).
    One still running within ``PREBUILD_LIFT_SECONDS`` of the boundary is lifted
    out of the background, so that the games do not stop to wait for it.
    """

    def __init__(self, *, repo: Path, build_jobs: int | None, spawn: Any = None,
                 lead_seconds: float = PREBUILD_LEAD_SECONDS) -> None:
        self.repo = repo
        self.build_jobs = build_jobs
        self.spawn = spawn or self._spawn
        self.lead_seconds = lead_seconds
        self.started_for: str | None = None
        self.retry_due = 0.0
        self.lifted_for: str | None = None
        self.lift_due = 0.0

    def _spawn(self, command: list[str], log: Path) -> None:
        log.parent.mkdir(parents=True, exist_ok=True)
        with log.open("ab") as output:
            subprocess.Popen(command, cwd=self.repo, stdout=output,
                             stderr=subprocess.STDOUT, start_new_session=True)

    def lift_when_late(self, state_root: Path, batch_id: str, eta: float | None) -> None:
        """Lift a prebuild the boundary would otherwise find unfinished."""
        if eta is None or eta > PREBUILD_LIFT_SECONDS or time.monotonic() < self.lift_due:
            return
        self.lift_due = time.monotonic() + PREBUILD_LIFT_POLL_SECONDS
        lock_path = state_root / PREBUILD_LOCK_NAME
        if not lock_is_held(lock_path) or not lift_prebuild_from_background(lock_path):
            return
        # Lifted again on later polls, for a compiler that started in between.
        if self.lifted_for != batch_id:
            self.lifted_for = batch_id
            print(f"{utc_now()} lifted the prebuild out of the background "
                  f"(boundary in about {eta / 60:.0f} min)", flush=True)

    def poll(self, state_root: Path, state: dict[str, Any]) -> str | None:
        batch = state["current"]
        key = pace_key(batch)
        recent = _PACE.games_per_hour(key) if key is not None else None
        eta = ((int(batch["goal_completed_games"]) - int(batch.get("complete_games") or 0))
               * 3600.0 / recent if recent is not None else boundary_eta_seconds(batch))
        self.lift_when_late(state_root, batch["id"], eta)
        again = self.started_for == batch["id"]
        if again and time.monotonic() < self.retry_due:
            return None
        if eta is None or eta > learned_prebuild_lead(state_root, self.lead_seconds):
            return None
        if lock_is_held(state_root / PREBUILD_LOCK_NAME):
            return None
        ready = state_root / PREBUILT_SOURCE_NAME
        if ready.exists():
            try:
                fresh = prebuilt_source_age_seconds(
                    json.loads(ready.read_text(encoding="utf-8"))) < PREBUILT_MAX_AGE_SECONDS
            except (OSError, ValueError, SchedulerError):
                fresh = False
            if fresh:
                return None
        command = [sys.executable, str(CHILD_ENTRYPOINT), "prebuild",
                   "--state-dir", str(state_root), "--repo", str(self.repo),
                   *(["--jobs", str(self.build_jobs)] if self.build_jobs is not None else [])]
        self.spawn(command, state_root / "logs" / "prebuild.log")
        self.started_for = batch["id"]
        self.retry_due = time.monotonic() + PREBUILD_RETRY_SECONDS
        line = (f"{utc_now()} prebuild_started {'again ' if again else ''}for the batch after {batch['id']} "
                f"(boundary in about {eta / 60:.0f} min)")
        print(line, flush=True)
        return line


def terminate_owned_process(process: subprocess.Popen[bytes]) -> int:
    """Stop one scheduler-owned process tree, escalating only after a grace period.

    ``gene_screen`` writes one game as a short ordered group of rows.  The
    deadline path snapshots only fully written groups afterwards, so this
    signal never turns a half-written group into a counted game.  A separate
    session makes the PID a process-group leader, which lets the scheduler
    stop ``caffeinate`` and its child together without touching its own
    launchd process group.
    """
    if process.poll() is not None:
        return int(process.returncode)
    try:
        if os.name == "posix":
            # A governed group may be paused; a stopped process cannot act on
            # SIGTERM, so resume it first.
            os.killpg(process.pid, signal.SIGCONT)
            os.killpg(process.pid, signal.SIGTERM)
        else:
            process.terminate()
    except ProcessLookupError:
        pass
    try:
        return process.wait(timeout=DEADLINE_TERMINATION_GRACE_SECONDS)
    except subprocess.TimeoutExpired:
        try:
            if os.name == "posix":
                os.killpg(process.pid, signal.SIGKILL)
            else:
                process.kill()
        except ProcessLookupError:
            pass
        return process.wait()


def active_reservation(batch: dict[str, Any]) -> dict[str, Any] | None:
    """Return the one pre-reserved child which did not report an exit yet."""
    active = [item for item in batch.get("reservations", [])
              if isinstance(item, dict) and item.get("returncode") is None]
    if len(active) > 1:
        raise SchedulerError("more than one scheduler reservation is marked live")
    return active[0] if active else None


def boot_time_from_proc_stat(text: str) -> dt.datetime | None:
    """Linux ``/proc/stat``: the ``btime <epoch seconds>`` line."""
    match = re.search(r"^btime\s+(\d+)\s*$", text, re.MULTILINE)
    if match is None:
        return None
    return dt.datetime.fromtimestamp(int(match.group(1)), tz=dt.timezone.utc)


class _Timeval(ctypes.Structure):
    _fields_ = [("tv_sec", ctypes.c_long), ("tv_usec", ctypes.c_int32)]


def darwin_boot_time() -> dt.datetime | None:
    """macOS ``kern.boottime`` through ``sysctlbyname``: no child process, so
    the daemon's own status checkpoint can ask it."""
    libc = ctypes.CDLL("/usr/lib/libSystem.dylib", use_errno=True)
    value = _Timeval()
    size = ctypes.c_size_t(ctypes.sizeof(value))
    if libc.sysctlbyname(b"kern.boottime", ctypes.byref(value), ctypes.byref(size), None,
                         ctypes.c_size_t(0)) != 0 or value.tv_sec <= 0:
        return None
    return dt.datetime.fromtimestamp(value.tv_sec, tz=dt.timezone.utc)


def host_boot_time() -> dt.datetime | None:
    """When this host last booted, to the second; None when it cannot be read."""
    try:
        if sys.platform == "darwin":
            return darwin_boot_time()
        if sys.platform.startswith("linux"):
            return boot_time_from_proc_stat(Path("/proc/stat").read_text(encoding="utf-8"))
    except (OSError, ValueError, OverflowError):
        return None
    return None


# How long after a segment's recorded start its process may have started
# (the record is written after the fork, truncated to the second) and still be
# the same process. A stranger takes a pid only after our process died, which
# a whole wrap of the pid space never fits inside.
PROCESS_START_TOLERANCE_SECONDS = 60.0
# sizeof(struct kinfo_proc) on 64-bit macOS; p_starttime is its first field.
_KINFO_PROC_SIZE = 648


def darwin_process_start_time(pid: int) -> dt.datetime | None:
    """A live process's start time through ``sysctl(KERN_PROC_PID)``."""
    libc = ctypes.CDLL("/usr/lib/libSystem.dylib", use_errno=True)
    mib = (ctypes.c_int * 4)(1, 14, 1, pid)  # CTL_KERN, KERN_PROC, KERN_PROC_PID
    buffer = (ctypes.c_ubyte * _KINFO_PROC_SIZE)()
    size = ctypes.c_size_t(_KINFO_PROC_SIZE)
    if libc.sysctl(mib, 4, buffer, ctypes.byref(size), None, ctypes.c_size_t(0)) != 0 \
            or size.value < ctypes.sizeof(_Timeval):
        return None
    started = _Timeval.from_buffer(buffer)
    if started.tv_sec <= 0:
        return None
    return dt.datetime.fromtimestamp(started.tv_sec + started.tv_usec / 1e6, tz=dt.timezone.utc)


def start_time_from_proc_pid_stat(text: str, *, boot: dt.datetime,
                                  ticks_per_second: int) -> dt.datetime | None:
    """Linux ``/proc/<pid>/stat``: field 22 is the start in clock ticks since boot.

    The command name (field 2) is parenthesised and may hold spaces or
    parentheses itself, so the fields are counted after its last ``)``.
    """
    fields = text[text.rfind(")") + 1:].split()
    # fields[0] is field 3 (state), so field 22 is fields[19].
    if len(fields) < 20 or not fields[19].isdigit() or ticks_per_second <= 0:
        return None
    return boot + dt.timedelta(seconds=int(fields[19]) / ticks_per_second)


def process_start_time(pid: int) -> dt.datetime | None:
    """When the process now holding ``pid`` started; None when unknown."""
    try:
        if sys.platform == "darwin":
            return darwin_process_start_time(pid)
        if sys.platform.startswith("linux"):
            boot = host_boot_time()
            if boot is None:
                return None
            return start_time_from_proc_pid_stat(
                Path(f"/proc/{pid}/stat").read_text(encoding="utf-8"),
                boot=boot, ticks_per_second=os.sysconf("SC_CLK_TCK"))
    except (OSError, ValueError, OverflowError):
        return None
    return None


def recorded_process_is_alive(reservation: dict[str, Any]) -> bool:
    """Whether the process a reservation recorded is still that process.

    A pid is only a number the kernel hands out again. Taking a stranger that
    holds it for our game leaves a restarted daemon waiting on it for ever,
    its governor stopping and continuing the stranger's process group (and a
    due deadline terminating it). So the process must have started when the
    segment did. Observed 2026-12-11 on mbp-m4-max-128-1: the host rebooted
    under a finished 3,333-game batch and pids were past 5,000 within the
    hour, where the 10,000-game batch's segment had been pid 5131; and without
    a reboot the pid space wrapped (99,998 -> 1,741) in under four hours of
    builds and test suites. A segment started before the host's last boot is
    dead outright; when neither time can be read, the kernel's answer stands.
    """
    pid = positive_int(reservation.get("pid"), name="live reservation pid")
    started = reservation.get("started_at")
    started_at = None
    if isinstance(started, str) and started:
        try:
            started_at = parse_utc_timestamp(started, name="live segment start")
        except SchedulerError:
            started_at = None
    if started_at is not None:
        boot = host_boot_time()
        # started_at is truncated to the second: within the boot's own
        # second it is not provably older, so ask the kernel.
        if boot is not None and started_at < boot.replace(microsecond=0):
            return False
    if not process_is_alive(pid):
        return False
    if started_at is None:
        return True
    begun = process_start_time(pid)
    return begun is None or begun <= started_at + dt.timedelta(
        seconds=PROCESS_START_TOLERANCE_SECONDS)


def terminate_recorded_process(reservation: dict[str, Any]) -> str:
    """Stop a child left behind by an interrupted scheduler process."""
    pid = positive_int(reservation.get("pid"), name="live reservation pid")
    group = positive_int(reservation.get("process_group", pid), name="live reservation process group")
    if recorded_process_is_alive(reservation):
        try:
            if os.name == "posix":
                os.killpg(group, signal.SIGCONT)
                os.killpg(group, signal.SIGTERM)
            else:
                os.kill(pid, signal.SIGTERM)
        except ProcessLookupError:
            pass
        deadline = time.monotonic() + DEADLINE_TERMINATION_GRACE_SECONDS
        while process_is_alive(pid) and time.monotonic() < deadline:
            time.sleep(0.2)
        if process_is_alive(pid):
            try:
                if os.name == "posix":
                    os.killpg(group, signal.SIGKILL)
                else:
                    os.kill(pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
    return utc_now()


def settle_victory_mask(rows: Path, batch: dict[str, Any], requested: str) -> str:
    """The victories this batch's games close, settled by its first segment.

    One batch is one header, so a daemon restarted with another ``requested``
    mask finishes the batch as it began. A batch from before the mask was
    recorded says it in the header of the rows it already holds.
    """
    if "victory_mask" not in batch:
        batch["victory_mask"] = requested
        if rows.is_file():
            with rows.open(encoding="utf-8") as lines:
                first = lines.readline()
            if first.strip():
                batch["victory_mask"] = json.loads(first).get("victory_mask") or ALL_LANES_OPEN
    return str(batch["victory_mask"])


def settle_table_mix(rows: Path, batch: dict[str, Any], requested: str) -> str:
    """The tables this batch's games are dealt between, settled as its mask is.

    A batch begun before the mix, and one whose pinned source cannot deal it,
    plays standard games to its end.
    """
    if "table_mix" not in batch:
        source = batch.get("source") or {}
        begun = rows.is_file() and rows.stat().st_size > 0
        if begun:
            with rows.open(encoding="utf-8") as lines:
                batch["table_mix"] = json.loads(lines.readline()).get("table_mix") or STANDARD_ONLY
        elif (Path(str(source.get("worktree", ""))) / TABLE_MIX_SOURCE).is_file():
            batch["table_mix"] = requested
        else:
            batch["table_mix"] = STANDARD_ONLY
    return str(batch["table_mix"])


def run_segment(state_root: Path, state_pathname: Path, state: dict[str, Any],
                batch: dict[str, Any], reservation: dict[str, Any], *, jobs: int,
                deadline_at: dt.datetime | None = None,
                governor: CpuGovernor | None = None,
                progress: ProgressLog | None = None,
                publications: PublicationQueue | None = None,
                prebuilder: Prebuilder | None = None,
                victory_mask: str = VICTORY_MASK,
                table_mix: str = TABLE_MIX) -> SegmentResult:
    """Run one reservation, stopping at a durable absolute deadline when set."""
    source = batch.get("source")
    if not isinstance(source, dict):
        raise SchedulerError("cannot run a segment without a pinned source")
    binary = Path(str(source.get("binary", "")))
    if not binary.is_file():
        raise SchedulerError(f"pinned binary is missing: {binary}")
    rows = rows_path(state_root, batch)
    directory = batch_directory(state_root, batch)
    logs = directory / "logs"
    logs.mkdir(parents=True, exist_ok=True)
    log = logs / f"segment-{reservation['seed_first']}.log"
    command = [
        str(binary),
        "--games", str(reservation["target_games"]),
        "--target-games", str(reservation["target_games"]),
        "--start-seed", str(reservation["seed_first"]),
        "--jobs", str(jobs),
        "--out", str(rows),
        "--append",
    ]
    mask = settle_victory_mask(rows, batch, victory_mask)
    if mask != ALL_LANES_OPEN:
        command += ["--victory-mask", mask]
    mix = settle_table_mix(rows, batch, table_mix)
    if mix != STANDARD_ONLY:
        command += ["--table-mix", mix]
    caffeinate = Path("/usr/bin/caffeinate")
    if caffeinate.is_file():
        command = [str(caffeinate), "-dims", *command]
    with log.open("ab") as output:
        # The pinned commit is the launcher's word on what the games ran
        # (gene_screen's `CIVVIS_COMMIT`): an adopted build's tree can be newer
        # than its binary, and its own guess from the tree would refuse it.
        process = subprocess.Popen(
            command, cwd=Path(str(source["worktree"])), stdout=output,
            stderr=subprocess.STDOUT, start_new_session=True,
            env={**os.environ, "CIVVIS_COMMIT": str(source["commit"])})
        reservation.update({
            "pid": process.pid,
            "process_group": process.pid,
            "started_at": utc_now(),
            "launch_state": "running",
            "complete_games_at_start": int(batch.get("complete_games") or 0),
        })
        atomic_json(state_pathname, state)
        print(f"{utc_now()} segment_started seed_first={reservation['seed_first']} "
              f"target_games={reservation['target_games']} pid={process.pid}", flush=True)
        stopped_at_deadline = False
        stopped_at: str | None = None
        next_progress_at = time.monotonic()
        if governor is not None:
            governor.govern(process.pid)
        try:
            while True:
                adopted = adopt_cut_request(state_root, state_pathname, state)
                if adopted is not None:
                    deadline_at = adopted
                wait_seconds = CUT_REQUEST_POLL_SECONDS
                if deadline_at is not None:
                    seconds_left = (deadline_at - dt.datetime.now(dt.timezone.utc)).total_seconds()
                    if seconds_left <= 0:
                        stopped_at_deadline = True
                        stopped_at = utc_now()
                        if governor is not None:
                            governor.release()
                        returncode = terminate_owned_process(process)
                        break
                    wait_seconds = min(seconds_left, CUT_REQUEST_POLL_SECONDS)
                try:
                    returncode = process.wait(timeout=wait_seconds)
                    break
                except subprocess.TimeoutExpired:
                    if time.monotonic() >= next_progress_at:
                        checkpoint_progress(state_root, state_pathname, state,
                                            governor=governor, progress=progress)
                        # A batch handed off earlier publishes while this one plays,
                        # and the next one's source is built before it is needed.
                        poll_publications(state_root, state_pathname, state, publications)
                        poll_prebuilder(state_root, state, prebuilder)
                        next_progress_at = time.monotonic() + 10.0
                    continue
        except KeyboardInterrupt:
            if governor is not None:
                governor.release()
            reservation["returncode"] = terminate_owned_process(process)
            reservation["finished_at"] = utc_now()
            reservation["launch_state"] = "finished"
            atomic_json(state_pathname, state)
            raise
        finally:
            if governor is not None:
                governor.release()
    reservation["returncode"] = returncode
    reservation["finished_at"] = utc_now()
    reservation["launch_state"] = "finished"
    if stopped_at_deadline:
        reservation["deadline_stopped_at"] = stopped_at
    return SegmentResult(
        returncode=returncode,
        stopped_at_deadline=stopped_at_deadline,
        stopped_at=stopped_at,
    )


def checkpoint_progress(state_root: Path, state_pathname: Path, state: dict[str, Any], *,
                        governor: CpuGovernor | None = None,
                        progress: ProgressLog | None = None) -> None:
    """Persist validated live counts without interrupting a writer mid-record."""
    try:
        report = status_report(state_root, state)
    except (LedgerError, SchedulerError) as error:
        # A sampled six-seat group can be incomplete while the worker writes.
        # Keep the last validated counts, expose the sampling failure, and
        # let the next poll retry. Terminal validation remains strict.
        atomic_json(state_root / "progress-error.json", {
            "observed_at": utc_now(), "error": str(error)})
        return
    report["updated_at"] = utc_now()
    batch = state["current"]
    key = pace_key(batch)
    recent = None
    if key is not None:
        _PACE.note(key, int(report["complete_games"]))
        recent = _PACE.games_per_hour(key)
    if recent is not None:
        report["recent_games_per_hour"] = round(recent, 1)
        eta = dt.datetime.now(dt.timezone.utc) + dt.timedelta(
            seconds=int(report["remaining_games"]) * 3600.0 / recent)
        report["recent_eta_at"] = utc_timestamp(eta.replace(microsecond=0))
    snapshot = governor.snapshot() if governor is not None else None
    if snapshot:
        report["governor"] = snapshot
    atomic_json(state_pathname, state)
    atomic_json(state_root / "status.json", report)
    if progress is not None:
        line = progress.line(state, report, snapshot)
        if line is not None:
            print(line, flush=True)
    atomic_json(state_root / "progress-error.json", {"observed_at": utc_now(), "error": None})


def parse_utc_timestamp(value: Any, *, name: str) -> dt.datetime:
    """Read one scheduler timestamp without accepting a local-time guess."""
    if not isinstance(value, str) or not value:
        raise SchedulerError(f"{name} must be a non-empty UTC timestamp")
    try:
        parsed = dt.datetime.fromisoformat(value.replace("Z", "+00:00"))
    except ValueError as error:
        raise SchedulerError(f"{name} is not an ISO-8601 timestamp: {value!r}") from error
    if parsed.tzinfo is None:
        raise SchedulerError(f"{name} must name its timezone: {value!r}")
    return parsed.astimezone(dt.timezone.utc)


def batch_deadline(batch: dict[str, Any]) -> dt.datetime | None:
    """Return the one unconsumed deadline attached to a batch, if any."""
    deadline = batch.get("deadline")
    if deadline is None:
        return None
    if not isinstance(deadline, dict):
        raise SchedulerError("batch deadline must be an object")
    if deadline.get("cutoff_at") is not None:
        return None
    return parse_utc_timestamp(deadline.get("deadline_at"), name="batch deadline")


def verify_deadline_invocation(state: dict[str, Any], *, deadline_at: dt.datetime | None,
                               next_goal_games: int | None) -> None:
    """Bind a running service to the deadline it originally persisted.

    A launchd restart must not quietly lose the stop time, and a consumed
    deadline must not be attached to successor 3,000-game rotations again.
    """
    deadline = state["current"].get("deadline")
    if deadline_at is None:
        if isinstance(deadline, dict) and deadline.get("cutoff_at") is None:
            if deadline.get("requested_via") == DEADLINE_REQUESTED_VIA_CUT:
                # The daemon persisted this one itself from a cut request; a
                # restart re-reads it from state, so nothing can be lost.
                return
            raise SchedulerError("this running state has a deadline; pass its --deadline-at again")
        return
    if next_goal_games is None:
        raise SchedulerError("--deadline-at requires --next-goal-games")
    if deadline is None:
        # The requested deadline was already consumed and rotation deliberately
        # created an ordinary successor batch.  Keep the stable launchd
        # arguments harmless rather than re-attaching a deadline forever.
        if state.get("history"):
            return
        raise SchedulerError("state exists without the requested deadline")
    if not isinstance(deadline, dict):
        raise SchedulerError("batch deadline must be an object")
    if deadline.get("cutoff_at") is not None:
        return
    if deadline.get("deadline_at") != utc_timestamp(deadline_at):
        raise SchedulerError("stored batch deadline differs from --deadline-at")
    if deadline.get("next_goal_completed_games") != next_goal_games:
        raise SchedulerError("stored deadline successor goal differs from --next-goal-games")


def relative_to_state_root(state_root: Path, path: Path) -> str:
    """Store only checked state-relative paths in the durable scheduler file."""
    try:
        return str(path.resolve().relative_to(state_root.resolve()))
    except ValueError as error:
        raise SchedulerError(f"path {path} escapes state root {state_root}") from error


def has_nonblank_after(lines: list[bytes], index: int) -> bool:
    return any(line.strip() for line in lines[index + 1:])


def snapshot_complete_prefix(raw_rows: Path, target: Path) -> tuple[dict[str, Any], int]:
    """Freeze only whole terminal game groups from an interrupted raw ledger.

    The generator appends one ordered group at a time, a game's every seat.  A hard
    deadline can catch its final write halfway through a JSON line or halfway
    through that group.  Preserve the raw ledger untouched and make a stable
    analysis input containing every prior whole group; any malformed or
    short *trailing* group is deliberately excluded.  Corruption anywhere
    else is an error, never an invitation to silently repair history.
    """
    try:
        lines = raw_rows.read_bytes().splitlines(keepends=True)
    except OSError as error:
        raise SchedulerError(f"cannot read deadline rows {raw_rows}: {error}") from error
    kept: list[bytes] = []
    pending: list[bytes] = []
    # The seats of each table the last header declares, and of the pending game.
    seats: dict[str, int] | None = None
    players: int | None = None
    pending_key: tuple[int, int] | None = None
    saw_header = False
    total_records = 0
    stopped = False
    for index, line in enumerate(lines):
        if not line.strip():
            continue
        total_records += 1
        if stopped:
            raise SchedulerError("nonblank ledger data appears after a truncated trailing record")
        # A row writer emits a newline with every committed record.  Treat an
        # unterminated tail as incomplete even if its JSON happened to parse.
        if not line.endswith(b"\n"):
            if has_nonblank_after(lines, index):
                raise SchedulerError("unterminated row is not the terminal ledger record")
            stopped = True
            continue
        try:
            decoded = line.decode("utf-8")
            record = json.loads(decoded)
        except (UnicodeDecodeError, json.JSONDecodeError) as error:
            if has_nonblank_after(lines, index):
                raise SchedulerError(f"malformed nonterminal ledger record: {error}") from error
            stopped = True
            continue
        if not isinstance(record, dict):
            raise SchedulerError("ledger record is not an object")
        kind = record.get("kind")
        if kind == "header":
            if pending:
                if players is None or len(pending) != players:
                    raise SchedulerError("a header interrupts an unfinished game group")
                kept.extend(pending)
                pending = []
                pending_key = None
            try:
                seats = {table: positive_int(terms.get("players"), name="deadline header players")
                         for table, terms in (record.get("tables")
                                              or {STANDARD_TABLE: record}).items()}
            except SchedulerError as error:
                raise SchedulerError("deadline header has no valid player count") from error
            kept.append(line)
            saw_header = True
            continue
        if kind != "game":
            raise SchedulerError(f"ledger record has unexpected kind {kind!r}")
        if seats is None:
            raise SchedulerError("game row appears before its header")
        seed = record.get("seed")
        arm = record.get("arm", 0)
        if isinstance(seed, bool) or not isinstance(seed, int) or isinstance(arm, bool) or not isinstance(arm, int):
            raise SchedulerError("game row has no integer seed/arm key")
        key = (seed, arm)
        if pending_key is not None and key != pending_key:
            if len(pending) != players:
                raise SchedulerError("an incomplete game group is followed by another game")
            kept.extend(pending)
            pending = []
            pending_key = None
        if pending_key is None:
            pending_key = key
            players = seats.get(table_of(record))
            if players is None:
                raise SchedulerError(f"game row at a table its header does not declare: "
                                     f"{table_of(record)}")
        pending.append(line)
        if len(pending) > players:
            raise SchedulerError("a game group has more rows than its declared player count")
    if pending and len(pending) == players:
        kept.extend(pending)
    if not saw_header:
        raise SchedulerError("deadline ledger contains no header")
    kept_records = sum(1 for line in kept if line.strip())
    dropped_records = total_records - kept_records
    temporary = target.with_name(f".{target.name}.{os.getpid()}.tmp")
    target.parent.mkdir(parents=True, exist_ok=True)
    try:
        temporary.write_bytes(b"".join(kept))
        status = summarize(temporary)
        os.replace(temporary, target)
    except (OSError, LedgerError) as error:
        try:
            temporary.unlink(missing_ok=True)
        except OSError:
            pass
        raise SchedulerError(f"deadline ledger cannot be safely frozen: {error}") from error
    return status, dropped_records


def cut_request_path(state_root: Path) -> Path:
    return state_root / CUT_REQUEST_NAME


def check_cut_target(batch: dict[str, Any]) -> None:
    """Check both when the operator selects the batch and when the daemon adopts the cut."""
    if batch["phase"] != "running":
        raise SchedulerError(
            f"batch {batch['id']} is {batch['phase']!r}, not running; only a running batch can be cut")
    if batch_deadline(batch) is not None:
        raise SchedulerError("this batch already has a pending deadline")
    # A sealed prefix remains in the running phase until hand-off. Overwriting
    # its deadline here would lose the raw ledger checksum and successor goal.
    if batch.get("deadline") is not None:
        raise SchedulerError("this batch already has a sealed cutoff")


def write_cut_request(state_root: Path, *, deadline_at: dt.datetime,
                      note: str | None = None, batch_id: str | None = None) -> Path:
    """Ask the running scheduler to stop at ``deadline_at`` and freeze what it has.

    The request is a file beside the state, so it never needs the daemon's
    exclusive lock, a restart, or a hand-edited state file.  The daemon adopts
    it within a second into the same ``continuous_batch_deadline/v1`` block a
    ``--deadline-at`` launch persists, so the snapshot, validation and audit
    trail are the tool's.  The successor rotation keeps the original goal.
    """
    path = cut_request_path(state_root)
    if path.exists():
        raise SchedulerError(
            f"a cut request is already pending at {path}; the scheduler has not adopted it "
            "(is it running?)")
    request: dict[str, Any] = {
        "schema": CUT_REQUEST_SCHEMA,
        "batch_id": batch_id if batch_id is not None else read_state(state_root)["current"]["id"],
        "deadline_at": utc_timestamp(deadline_at),
        "requested_at": utc_now(),
    }
    if note:
        request["note"] = note
    atomic_json(path, request)
    return path


def adopt_cut_request(state_root: Path, state_pathname: Path,
                      state: dict[str, Any]) -> dt.datetime | None:
    """Install a pending cut request as the running batch's deadline.

    Returns the adopted deadline, or ``None`` when nothing is pending.  A
    request that cannot apply is kept beside the state under a ``.rejected``
    name with its reason: the daemon never dies over an operator file, and the
    operator can read why nothing happened.
    """
    path = cut_request_path(state_root)
    if not path.exists():
        return None
    batch = state["current"]
    raw = path.read_text(encoding="utf-8")
    try:
        try:
            request = json.loads(raw)
        except json.JSONDecodeError as error:
            raise SchedulerError(f"cut request is not JSON: {error}") from error
        if not isinstance(request, dict) or request.get("schema") != CUT_REQUEST_SCHEMA:
            raise SchedulerError(f"cut request schema must be {CUT_REQUEST_SCHEMA!r}")
        deadline_at = parse_utc_timestamp(request.get("deadline_at"), name="cut request deadline")
        # The request file lives outside the batch directory. Rotation can
        # win the race with adoption. Older v1 writers omitted the ID.
        if "batch_id" in request and request["batch_id"] != batch["id"]:
            raise SchedulerError(
                f"cut targets batch {request['batch_id']!r}, current batch is {batch['id']!r}")
        check_cut_target(batch)
    except SchedulerError as error:
        rejected = path.with_name(
            f"cut-request.rejected-{utc_now().replace(':', '')}-{secrets.token_hex(2)}.json")
        atomic_json(rejected, {"rejected": str(error), "request": raw})
        path.unlink()
        print(f"{utc_now()} cut_request_rejected {error}", flush=True)
        return None
    batch["deadline"] = {
        "schema": CONTINUOUS_BATCH_DEADLINE_SCHEMA,
        "deadline_at": utc_timestamp(deadline_at),
        "next_goal_completed_games": positive_int(
            batch.get("goal_completed_games"), name="cut successor goal"),
        "requested_via": DEADLINE_REQUESTED_VIA_CUT,
        "requested_at": request.get("requested_at"),
    }
    if request.get("note"):
        batch["deadline"]["note"] = str(request["note"])
    # Durable first: once the state names the deadline a restart honours it.
    atomic_json(state_pathname, state)
    adopted = batch_directory(state_root, batch) / CUT_REQUEST_NAME
    adopted.parent.mkdir(parents=True, exist_ok=True)
    path.replace(adopted)
    print(f"{utc_now()} cut_request_adopted deadline_at={batch['deadline']['deadline_at']}",
          flush=True)
    return deadline_at


def read_state(state_root: Path) -> dict[str, Any]:
    """Read an existing state file without the daemon's lock or goal reconciliation."""
    path = state_root / "scheduler-state.json"
    if not path.exists():
        raise SchedulerError(f"no scheduler state at {path}")
    try:
        state = json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as error:
        raise SchedulerError(f"state {path} is invalid JSON: {error}") from error
    if not isinstance(state, dict):
        raise SchedulerError(f"state {path} is not an object")
    validate_state(state)
    return state


def scheduler_is_running(state_root: Path) -> bool:
    """True when another process holds this state directory's exclusive lock."""
    return lock_is_held(state_root / "scheduler.lock")


def seal_deadline_cutoff(state_root: Path, state_pathname: Path, state: dict[str, Any], *,
                         stopped_at: str | None = None, analyze: bool = True) -> None:
    """Turn a passed deadline into one auditable, validated partial screen.

    The raw header retains the intentionally enormous reservation.  The
    frozen snapshot therefore remains explicitly partial in its analyzer
    artefact, while its scheduler boundary and table sample size are the
    actual validated games/seats played by the requested deadline. Passing
    ``analyze=False`` leaves the sealed rows ready to hand off for analysis.
    """
    batch = state["current"]
    deadline = batch.get("deadline")
    if not isinstance(deadline, dict):
        raise SchedulerError("cannot seal a batch without a deadline")
    if deadline.get("cutoff_at") is None:
        raw_relative = checked_relative(batch.get("rows"), name="raw deadline rows")
        raw_rows = state_path(state_root, raw_relative)
        frozen_rows = batch_directory(state_root, batch) / "rows-deadline-cutoff.jsonl"
        status, dropped_records = snapshot_complete_prefix(raw_rows, frozen_rows)
        complete_games = positive_int(status.get("complete_games"), name="deadline completed games")
        original_goal = positive_int(batch.get("goal_completed_games"), name="deadline original goal")
        if complete_games > original_goal:
            raise SchedulerError("deadline snapshot exceeds its original completed-game goal")
        frozen_relative = relative_to_state_root(state_root, frozen_rows)
        batch["raw_rows"] = raw_relative
        batch["rows"] = frozen_relative
        batch["goal_completed_games"] = complete_games
        state["goal_completed_games"] = complete_games
        deadline.update({
            "cutoff_at": stopped_at or utc_now(),
            "original_goal_completed_games": original_goal,
            "actual_completed_games": complete_games,
            "raw_rows": raw_relative,
            "raw_rows_sha256": sha256_file(raw_rows),
            "frozen_rows": frozen_relative,
            "dropped_trailing_records": dropped_records,
        })
        # The process stopped at this instant.  Do not let analysis or publication
        # retry time make the rate look slower than the tournament itself.
        batch.setdefault("completed_at", deadline["cutoff_at"])
        refresh_status(state_root, state)
        atomic_json(state_pathname, state)
    elif refresh_status(state_root, state)["complete_games"] != batch["goal_completed_games"]:
        raise SchedulerError("previous deadline cutoff no longer matches its frozen boundary")
    if analyze:
        freeze_analysis(state_root, state, state_pathname=state_pathname)
        atomic_json(state_pathname, state)


def deadline_reporting_metadata(batch: dict[str, Any]) -> dict[str, Any] | None:
    """Return the immutable audit trail for a deadline-finalized report."""
    deadline = batch.get("deadline")
    if not isinstance(deadline, dict) or deadline.get("cutoff_at") is None:
        return None
    return {
        "schema": CONTINUOUS_BATCH_DEADLINE_SCHEMA,
        "deadline_at": deadline["deadline_at"],
        "cutoff_at": deadline["cutoff_at"],
        "original_goal_completed_games": deadline["original_goal_completed_games"],
        "actual_completed_games": deadline["actual_completed_games"],
        "raw_rows": deadline["raw_rows"],
        "raw_rows_sha256": deadline["raw_rows_sha256"],
        "frozen_rows": deadline["frozen_rows"],
        "dropped_trailing_records": deadline["dropped_trailing_records"],
    }


def continuous_batch_timing(batch: dict[str, Any]) -> dict[str, Any] | None:
    """Return the immutable whole-batch wall-clock measure when it is known.

    A pre-timing scheduler state may already be frozen when this code lands.
    Keep that historical publication viable, but never invent a rate: reports
    without both ends of the interval simply retain ``games/min=not recorded``.
    New batches always receive ``completed_at`` before their analyzer runs.
    """
    started_at = batch.get("created_at")
    completed_at = batch.get("completed_at") or batch.get("frozen_at")
    if started_at is None or completed_at is None:
        return None
    started = parse_utc_timestamp(started_at, name="batch created_at")
    completed = parse_utc_timestamp(completed_at, name="batch completed_at")
    elapsed_seconds = int((completed - started).total_seconds())
    if elapsed_seconds < 1:
        raise SchedulerError("batch timing must span at least one wall-clock second")
    return {
        "schema": CONTINUOUS_BATCH_TIMING_SCHEMA,
        "started_at": str(started_at),
        "completed_at": str(completed_at),
        "elapsed_seconds": elapsed_seconds,
        "completed_games": positive_int(batch.get("complete_games"), name="completed games"),
    }


def write_reporting_artifact(source: Path, target: Path, batch: dict[str, Any]) -> None:
    """Copy a frozen analysis and add scheduler-owned batch timing provenance.

    The analyzer output remains immutable under the run state.  The report copy
    is where the publication pipeline records the scheduler interval that the
    analyzer cannot know: one batch can contain several non-overlapping
    resumed segments, while its rate is deliberately the whole batch's games
    divided by its whole wall-clock duration.
    """
    try:
        analysis = json.loads(source.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        raise SchedulerError(f"cannot read frozen analysis {source}: {error}") from error
    if analysis.get("kind") != "gene_screen_analysis":
        raise SchedulerError(f"frozen analysis {source} is not a gene-screen analysis")
    games = positive_int(analysis.get("games"), name="frozen analysis games")
    expected_games = positive_int(batch.get("complete_games"), name="completed games")
    if games != expected_games:
        raise SchedulerError(
            f"frozen analysis says {games:,} games but batch says {expected_games:,}")
    timing = continuous_batch_timing(batch)
    if timing is not None:
        analysis["continuous_batch_timing"] = timing
    deadline = deadline_reporting_metadata(batch)
    if deadline is not None:
        analysis["continuous_batch_deadline"] = deadline
    atomic_json(target, analysis, text=report_text(said_once(analysis)))


def freeze_analysis(state_root: Path, state: dict[str, Any], *,
                    state_pathname: Path | None = None) -> None:
    """Freeze only the exact validated completed-game boundary into an artifact."""
    batch = state["current"]
    status = refresh_status(state_root, state)
    if status["complete_games"] != batch["goal_completed_games"]:
        raise SchedulerError("cannot freeze a batch before exactly its completed-game boundary")
    source = batch.get("source")
    if not isinstance(source, dict):
        raise SchedulerError("cannot analyze without a pinned batch source")
    # Capture the boundary before analysis starts.  A failed analyzer retry
    # must not make a completed tournament look slower just because its
    # reporting work took longer. Persist it immediately when a durable state
    # path is available so an interruption cannot lose the real endpoint.
    if batch.get("completed_at") is None:
        batch["completed_at"] = utc_now()
        if state_pathname is not None:
            atomic_json(state_pathname, state)
    binary = Path(str(source.get("binary", "")))
    rows = rows_path(state_root, batch)
    analysis = analysis_path(state_root, batch)
    analysis.parent.mkdir(parents=True, exist_ok=True)
    run_checked(
        [str(binary), "--analyze", str(rows), "--json", str(analysis)],
        cwd=Path(str(source["worktree"])),
        description="freeze gene-screen analysis",
    )
    try:
        validate_analysis(status, analysis)
    except LedgerError as error:
        raise SchedulerError(f"frozen analysis disagrees with validated rows: {error}") from error
    batch["phase"] = "frozen"
    batch["frozen_at"] = utc_now()


def reporting_filename(batch: dict[str, Any]) -> str:
    seats = positive_int(batch.get("complete_seats"), name="complete seats")
    return f"{dt.datetime.now(dt.timezone.utc):%Y-%m-%d}-standard-continuous-{seats}-total-seats-{batch['id']}.json"


def parse_start_output(output: str) -> tuple[Path, int]:
    worktree = re.search(r"^worktree:\s+(.+)$", output, flags=re.MULTILINE)
    pull = re.search(r"^draft PR:\s+.+/(\d+)\s*$", output, flags=re.MULTILINE)
    if not worktree or not pull:
        raise SchedulerError(f"could not parse task launcher output:\n{output[-2000:]}")
    return Path(worktree.group(1).strip()), int(pull.group(1))


def computer_name() -> str:
    """This machine's fleet ID, for a publication's `Computer:` line.

    Not the device's own name and not its host name: a Mac is named after
    whoever set it up, and this line is copied into a public commit on `main`
    (`docs/MACHINES.md`). The ID is the one `civvis_collab.py start` records.
    """
    for where in (Path(__file__).resolve().parent, Path.cwd()):
        try:
            result = subprocess.run(["git", "-C", str(where), "config", "--get", "civvis.machine"],
                                    text=True, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                                    check=False)
        except OSError:
            continue
        if result.returncode == 0 and result.stdout.strip():
            return result.stdout.strip()
    # No ID on record: a digest of the host name is this machine's own and says
    # nothing about whose it is.
    return "host-" + hashlib.sha256(os.uname().nodename.encode("utf-8")).hexdigest()[:10]


def check_quiet(worktree: Path, number: int, *, timeout_seconds: float = INITIAL_CHECK_TIMEOUT_SECONDS) -> None:
    """Do not edit a PR body or push its head while any of its checks are live."""
    deadline = time.monotonic() + timeout_seconds
    while True:
        result = run_checked(
            ["gh", "pr", "view", str(number), "--json", "statusCheckRollup"],
            cwd=worktree,
            description=f"read initial PR #{number} checks",
        )
        try:
            rollup = json.loads(result.stdout).get("statusCheckRollup") or []
        except json.JSONDecodeError as error:
            raise SchedulerError(f"could not decode PR #{number} checks: {error}") from error
        active = [str(item.get("name", "unnamed")) for item in rollup
                  if str(item.get("status", "")).upper() not in {"COMPLETED", ""}]
        if not active:
            return
        if time.monotonic() >= deadline:
            raise SchedulerError(
                f"initial PR #{number} checks are still in flight: {', '.join(active)}")
        time.sleep(10.0)


def reporting_write_command(report: str) -> list[str]:
    """Publish a batch and reselect defaults from the latest three reports.

    A completed reporting batch is evidence for the operator's recorded
    completed-seat-weighted selection rule.  The generator owns the strict
    threshold and family resolution, so the scheduler must ask it to reselect
    rather than carrying a stale genome from the publication task's base. The
    evidence floor then holds that selection to the flips the newest reports
    resolve: alone it moves about 140 defaults a batch, most of them on noise.
    """
    return [
        sys.executable, "tools/genes.py", "write",
        "--reselect-deployment-defaults", "--evidence-floor",
        "--reporting-batch", report,
    ]


def selection_note(worktree: Path) -> str | None:
    """The default-genome change a publication made, as its ledger records it."""
    try:
        rules = json.loads((worktree / "docs/gene_ledger.json").read_text(encoding="utf-8"))["rules"]
        now, before = set(rules["deployment_genome"]), set(rules["prior_deployment_genome"])
    except (OSError, ValueError, KeyError, TypeError):
        return None
    return (f"**Default genome {len(before)} -> {len(now)}** (+{len(now - before)}/-{len(before - now)}). "
            + str(rules.get("retained_selection_note") or "")).strip()


def rust_tests_note(batch: dict[str, Any]) -> str:
    """What the checklist says after the Rust suite: who ran it, and what it needed."""
    publication = batch.get("publication") or {}
    if publication.get("rust_tests_at_the_gate"):
        return " — left to the gate, which runs it on the merged tree before this can merge"
    retried = publication.get("validation_retried") or []
    if not retried:
        return ""
    return (" — passed only on an isolated retry under host load: "
            + ", ".join(f"`{name}`" for name in retried))


def with_colliding_prs(coordinated: str, worktree: Path, number: int) -> str:
    """`coordinated` and every other open pull request whose diff writes a file
    a publication regenerates.

    The claim step names the ones that *claim* such a file. #8346 rewrote four
    of them without claiming any, so the policy check refused #8451 and the
    publication stood still with every other check green. A publication writes
    these files whole, so the older pull request regenerates them when it takes
    main, whichever lands first. A lookup that fails leaves the names as they
    are: the policy check still has the last word.
    """
    try:
        found = json.loads(run_checked(
            ["gh", "pr", "list", "--state", "open", "--limit", "500", "--json", "number,files"],
            cwd=worktree, description="list the open pull requests a publication collides with",
        ).stdout)
    except (SchedulerError, json.JSONDecodeError):
        return coordinated
    generated = set(PUBLICATION_WRITTEN_FILES)
    named = re.findall(r"#(\d+)", coordinated)
    added = sorted(
        pull["number"] for pull in found
        if pull["number"] != number and str(pull["number"]) not in named
        and any(file["path"] in generated for file in pull.get("files") or ()))
    return ", ".join([f"#{pull}" for pull in [*named, *added]]) or coordinated


def write_publication_body(publication: dict[str, Any], batch: dict[str, Any], report: str,
                           worktree: Path, number: int, *, machine: str, agent: str) -> None:
    check_quiet(worktree, number)
    body = publication_body(batch, report, machine=machine, agent=agent,
                            coordinated=str(publication.get("coordinated") or "none"),
                            computer=str(publication["computer"]),
                            selection=selection_note(worktree))
    run_checked(["gh", "pr", "edit", str(number), "--body", body], cwd=worktree,
                description="write publication PR body")
    # A pull_request.edited workflow is allowed to start; wait through it
    # before the code push so we never cancel a check we just caused.
    check_quiet(worktree, number)


def publication_body(batch: dict[str, Any], report: str, *, machine: str, agent: str,
                     coordinated: str, computer: str, selection: str | None = None) -> str:
    source = batch["source"]
    return "\n".join((
        "## Ownership claim",
        "",
        f"- Machine ID: `{machine}`",
        f"- Computer: `{computer}`",
        f"- Agent/session ID: `{agent}`",
        f"- Task: publish validated {batch['complete_games']:,}-completed-game continuous batch `{batch['id']}`",
        "- Claimed paths: `" + report + "`, "
        + ", ".join(f"`{path}`" for path in PUBLICATION_WRITTEN_FILES)
        + ", `tools/test_genes.py`",
        f"- Coordinated with: {coordinated or 'none'}",
        "- Related issue/request: operator-directed automatic completed-game rotation",
        "",
        "## What changed",
        "",
        f"- Publishes exactly **{batch['complete_games']:,} validated completed games / "
        f"{batch['complete_seats']:,} seats / {batch['wins']:,} wins** from the frozen "
        f"continuous batch `{batch['id']}`.",
        "- The table rotation derives its batch header sample size from the immutable analyzer "
        "artifact; raw JSONL records are never treated as games.",
        f"- The games were pinned to clean source `{source['commit']}` / binary "
        f"`{source['binary_sha256']}`. This publication changes no game mechanics; it updates "
        "the generated table evidence and reselects the default genome under the recorded "
        "completed-seat-weighted latest-three-batch policy, held to the evidence floor "
        "(`tools/evidence_floor.py`).",
        "",
        *((selection, "") if selection else ()),
        "overwrite-guard: allow this report deliberately regenerates the complete ranking snapshot from "
        "a frozen batch, replacing its current table, ledger, and evidence rows.",
        "",
        "## Validation",
        "",
        "- [x] Batch boundary reached only after `continuous_screen_status.py` validated "
        "complete seat groups and one winner per game",
        "- [x] Frozen analyzer cross-checked the same completed games and seats",
        "- [x] `python3 tools/genes.py check`",
        "- [x] `python3 tools/test_genes.py`",
        "- [x] `cargo test --profile ci --locked`" + rust_tests_note(batch),
        "- [x] `git diff --check origin/main...`",
        "- [x] No game-mechanic source change; the reporting batch mechanically reselects defaults "
        "under the recorded policy, so a soak is not applicable",
        "- [x] No unrelated runtime artifacts",
        "",
        "## Notes for integration",
        "",
        "Squash merge only. Delete the branch after merge.",
        "",
    ))


def merged_publication_details(worktree: Path, number: int) -> dict[str, str] | None:
    """Return durable merge metadata only when GitHub confirms this PR merged.

    A human or a separate integration worker can merge a publication between
    the scheduler's ``push`` and ``ship`` transitions.  Looking up that state
    makes the final transition idempotent instead of treating an already
    successful publication as an error that stalls the next batch.
    """
    # ``civvis_collab ship`` removes a merged task worktree.  GitHub remains
    # the durable authority for that terminal state, so fall back to this
    # scheduler's management checkout when the retained task directory is no
    # longer available.
    query_cwd = worktree if worktree.is_dir() else ROOT
    result = run_checked(
        ["gh", "pr", "view", str(number), "--json", "state,mergedAt,mergeCommit"],
        cwd=query_cwd,
        description=f"read publication PR #{number} merge state",
    )
    try:
        payload = json.loads(result.stdout)
    except json.JSONDecodeError as error:
        raise SchedulerError(f"could not decode publication PR #{number} merge state: {error}") from error
    if payload.get("state") != "MERGED":
        return None
    details = {"merged_at": str(payload.get("mergedAt") or utc_now())}
    merge_commit = payload.get("mergeCommit")
    if isinstance(merge_commit, dict) and isinstance(merge_commit.get("oid"), str):
        details["merge_commit"] = merge_commit["oid"]
    return details


def mark_published_if_already_merged(batch: dict[str, Any], publication: dict[str, Any], *, worktree: Path,
                                     number: int) -> bool:
    """Persist an externally completed merge and return whether one was found."""
    details = merged_publication_details(worktree, number)
    if details is None:
        return False
    publication.update({"stage": "merged", **details})
    batch["phase"] = "published"
    return True


def publication_validation_fingerprint(worktree: Path, report: str) -> str:
    """Invalidate saved successes whenever source, generated data, or HEAD changes.

    ⚠ Not ``origin/main``: the checks test HEAD plus the working diff, which a
    fetch elsewhere never touches, yet every worktree shares that ref. On
    2026-10-25 a sibling session's fetch landed while this host's hour-long
    parked ``cargo test`` ran, so the mutation check refused the passing
    regressions ("publication files changed during validation") and launchd
    restarted the daemon into the same race. ``ship`` merges a moved main,
    and CI tests the merged tree.
    """
    head = git_output(worktree, "rev-parse", "HEAD")
    diff = git_output(worktree, "diff", "--binary", "HEAD", "--")
    # A newly created report is untracked and therefore absent from git diff.
    report_hash = sha256_file(worktree / report)
    return hashlib.sha256(f"{head}\n{diff}\n{report_hash}".encode()).hexdigest()


#: A rust-tests run with more failures than this is broken, not flaky.
RUST_TEST_RETRY_LIMIT = 3

FAILED_TEST = re.compile(r"^test (\S+) \.\.\. FAILED$", re.MULTILINE)


def run_rust_tests(worktree: Path, *, description: str, log_path: Path) -> list[str]:
    """The full suite, then each failing test once more on its own.

    ⚠ This host's publication gate runs parked: the daemon is nice 15 and
    ``civvis-cpu-headroom`` moves its test binaries to darwin-background while
    the live Civ VI seat plays. Wall-clock assertions then miss —
    ``server::tests::an_arriving_page_is_not_held_up_by_another_viewers_paint``
    (250 ms bound) failed the 2026-10-25 publication with 5,908 passing, then
    passed 3/3 alone. A failure that passes alone is reported, not fatal; CI
    still runs the whole suite on the merged tree. ``--no-fail-fast`` because
    cargo otherwise stops at the first failing target, hiding the rest.
    Returns the names that needed the retry.
    """
    command = ["cargo", "test", "--profile", "ci", "--locked", "--no-fail-fast"]
    print(f"{utc_now()} {description}: started; log={log_path}", flush=True)
    result = subprocess.run(command, cwd=worktree, text=True, capture_output=True,
                            check=False)
    sections = [f"{description}\nexit={result.returncode}\n\nstdout:\n{result.stdout}"
                f"\nstderr:\n{result.stderr}"]
    log_path.parent.mkdir(parents=True, exist_ok=True)
    log_path.write_text(sections[0], encoding="utf-8")
    if result.returncode == 0:
        print(f"{utc_now()} {description}: passed", flush=True)
        return []
    failed = sorted(set(FAILED_TEST.findall(result.stdout)))
    detail = f"stdout:\n{result.stdout[-2000:]}\nstderr:\n{result.stderr[-2000:]}"
    if not failed or len(failed) > RUST_TEST_RETRY_LIMIT:
        raise SchedulerError(f"{description} failed ({result.returncode}); full log: "
                             f"{log_path}: {detail}")
    for name in failed:
        retry = subprocess.run(
            [*command, name, "--", "--exact", "--test-threads=1"], cwd=worktree, text=True,
            capture_output=True, check=False)
        sections.append(f"isolated retry: {name}\nexit={retry.returncode}\n\nstdout:\n"
                        f"{retry.stdout}\nstderr:\n{retry.stderr}")
        log_path.write_text("\n\n".join(sections), encoding="utf-8")
        if retry.returncode != 0 or not re.search(r"test result: ok\. [1-9]", retry.stdout):
            raise SchedulerError(f"{description} failed ({result.returncode}) and {name} failed "
                                 f"again on its own; full log: {log_path}: {detail}")
    print(f"{utc_now()} {description}: passed; passed only on an isolated retry: "
          + ", ".join(failed), flush=True)
    return failed


def file_snapshots(root: Path, paths: Iterable[str]) -> dict[str, tuple[bytes, int, int]]:
    """Bytes and (atime, mtime) of each path that exists, keyed by path."""
    snapshots: dict[str, tuple[bytes, int, int]] = {}
    for relative in paths:
        path = root / relative
        if path.is_file():
            stat = path.stat()
            snapshots[relative] = (path.read_bytes(), stat.st_atime_ns, stat.st_mtime_ns)
    return snapshots


def restore_unchanged_mtimes(root: Path, snapshots: dict[str, tuple[bytes, int, int]]) -> None:
    """Put back the times of every snapshotted file whose bytes did not change."""
    for relative, (content, atime, mtime) in snapshots.items():
        path = root / relative
        if path.is_file() and path.read_bytes() == content:
            os.utime(path, ns=(atime, mtime))


def validate_publication(state_root: Path, state_pathname: Path, state: dict[str, Any],
                         worktree: Path, report: str, *, games_stopped: bool = False) -> None:
    """Run the publication's checks. The Rust suite is one of them only where the
    games are stopped until the publication merges, on every core.

    Beside running games (an ``--overlap-publication`` child, a
    ``--stop-after-publish`` run) the gate alone runs it: it does so on the
    merged tree of every publication and must pass before the merge. Running it
    here first took 18 to 22 minutes and 1,728 CPU seconds a publication on
    mbp-m5-pro-64 and failed for 2 of 42 (2026-12-27), and those minutes decide
    whether the next batch's build still finds the new defaults on main.
    A failure in the gate is retried on the latest main as one here is
    (`regenerate_on_main`)."""
    publication = state["current"]["publication"]
    fingerprint = publication_validation_fingerprint(worktree, report)
    saved = publication.setdefault("validation", {})
    publication["rust_tests_at_the_gate"] = not games_stopped
    checks = (
        ("ranking", [sys.executable, "tools/genes.py", "check"], "verify generated ranking"),
        ("ranking-tests", [sys.executable, "tools/test_genes.py"], "run generated-ranking regressions"),
        *([("rust-tests", None, "test publication source")] if games_stopped else []),
        ("diff", ["git", "diff", "--check", "HEAD", "--"], "check publication diff"),
    )
    for name, command, description in checks:
        if saved.get(name) == fingerprint:
            print(f"{utc_now()} {description}: reusing unchanged successful validation", flush=True)
            continue
        log_path = batch_directory(state_root, state["current"]) / "logs" / f"{name}.log"
        if command is None:
            try:
                publication["validation_retried"] = run_rust_tests(
                    worktree, description=description, log_path=log_path)
            except SchedulerError:
                publication["rust_tests_failed"] = True
                atomic_json(state_pathname, state)
                raise
        else:
            run_checked(command, cwd=worktree, description=description, log_path=log_path)
        if publication_validation_fingerprint(worktree, report) != fingerprint:
            raise SchedulerError("publication files changed during validation; retry against the new content")
        saved[name] = fingerprint
        atomic_json(state_pathname, state)


def write_publication_tables(worktree: Path, report: str, batch: dict[str, Any]) -> None:
    """Rotate the report into the generated tables of this worktree."""
    publication = batch["publication"]
    write = reporting_write_command(report)
    first = subprocess.run(write, cwd=worktree, text=True, capture_output=True, check=False)
    if first.returncode != 0:
        reason = (
            f"The immutable {batch['id']} continuous result was built from clean "
            f"{batch['source']['commit']}; it remains latest-three evidence for the "
            "completed-seat-weighted deployment policy, but that historic build cannot "
            "be re-verified locally."
        )
        run_checked(
            [*write, "--reporting-unverified-build", reason], cwd=worktree,
            description="record historical reporting-build exception",
        )
        publication["build_exception"] = reason
    run_checked([sys.executable, "tools/gene_fires.py", "--prune-proven"], cwd=worktree,
                description="delete the fire waivers the report proves")


def refresh_plans(worktree: Path, batches: Path) -> None:
    """Count the plans of the batch under ``batches`` for the site's page.

    A page's figures never hold up a publication: whatever goes wrong here, or
    a count the page's own tests refuse, leaves main's file and one log line.
    The page's script keeps a newer batch's plans when an older one lands
    second.
    """
    path = worktree / PUBLICATION_PLANS_FILE
    held = path.read_bytes() if path.is_file() else None
    try:
        run_checked([sys.executable, "beta/interpretability_page.py", "--self-play", str(batches),
                     PUBLICATION_PLANS_FILE], cwd=worktree, description="count the batch's plans")
        run_checked([sys.executable, "beta/interpretability_page_test.py", "ThePlans"], cwd=worktree,
                    description="check the batch's plans")
    except (SchedulerError, OSError) as error:
        if held is None:
            path.unlink(missing_ok=True)
        else:
            path.write_bytes(held)
        print(f"{utc_now()} the batch's plans were not refreshed: {error}", flush=True)


def retry_on_latest_main(worktree: Path, publication: dict[str, Any]) -> None:
    """Take the latest main into a publication whose Rust tests failed.

    A batch that switches a gene can break a test that took the old default
    genome for granted. The fix lands on main, and until 2026-12-23 every
    retry tested the main the task was claimed on, so none could pass. The
    generated files go back to that main first: the caller writes them again.
    """
    run_checked(["git", "fetch", "origin", "main"], cwd=worktree, description="fetch main")
    if run_checked(["git", "rev-list", "--count", "HEAD..FETCH_HEAD"], cwd=worktree,
                   description="compare with main").stdout.strip() == "0":
        return
    run_checked(["git", "checkout", "HEAD", "--", *PUBLICATION_WRITTEN_FILES], cwd=worktree,
                description="put back the generated files")
    run_checked(["git", "merge", "--no-edit", "-m", "Merge main into the publication",
                 "-m", f"Computer: {publication.get('computer') or computer_name()}",
                 "FETCH_HEAD"], cwd=worktree, description="merge main")
    publication.pop("rust_tests_failed")
    print(f"{utc_now()} the Rust tests failed on an older main; trying again on the latest",
          flush=True)


def tables_left_behind(worktree: Path, batch: dict[str, Any]) -> bool:
    """Whether main has changed what the publication's tables should say.

    CI derives the selection again on the publication merged with main. On
    2026-12-25 main gained a live-only gene after the tables were written, one
    count in the ledger's note was off, and every retry shipped the same
    tables. Merges main first, so the answer is the one CI will come to.
    """
    run_checked(["git", "fetch", "origin", "main"], cwd=worktree, description="fetch main")
    run_checked(["git", "merge", "--no-edit", "-m", "Merge main into the publication",
                 "-m", f"Computer: {batch['publication'].get('computer') or computer_name()}",
                 "FETCH_HEAD"], cwd=worktree, description="merge main")
    return subprocess.run([sys.executable, "tools/test_genes.py"], cwd=worktree, text=True,
                          capture_output=True, check=False).returncode != 0


def regenerate_on_main(worktree: Path, report: str, batch: dict[str, Any],
                       batches: Path | None = None) -> bool:
    """Redo a publication on the main that another publication just moved.

    Two machines publish into the same generated files, so whichever lands
    second meets a merge conflict in every one of them, and shipping again
    meets it again. Nothing in those files is written by hand: take main's and
    rotate this report into them. ``ship`` leaves that merge open; a conflict
    in any other file is a person's to resolve, and nothing here touches it.
    A main that merges cleanly can leave the tables wrong as well
    (`tables_left_behind`), and they are written again the same way.
    Returns whether there is a new commit to ship. CI runs the full Rust suite
    on the result before it can merge.
    """
    unmerged = set(run_checked(["git", "diff", "--name-only", "--diff-filter=U"], cwd=worktree,
                               description="list unmerged paths").stdout.split())
    generated = list(PUBLICATION_WRITTEN_FILES)
    if unmerged - set(generated) or not unmerged and not tables_left_behind(worktree, batch):
        return False
    main = "MERGE_HEAD" if unmerged else "FETCH_HEAD"
    run_checked(["git", "checkout", main, "--", *generated], cwd=worktree,
                description="take main's generated files")
    write_publication_tables(worktree, report, batch)
    if batches is not None:
        refresh_plans(worktree, batches)
    for description, command in (
            ("verify generated ranking", [sys.executable, "tools/genes.py", "check"]),
            ("run generated-ranking regressions", [sys.executable, "tools/test_genes.py"])):
        run_checked(command, cwd=worktree, description=description)
    run_checked(["git", "add", "--", *generated], cwd=worktree, description="stage publication")
    run_checked(["git", "commit", "-m",
                 f"{'Merge main and regenerate' if unmerged else 'Regenerate'} the publication on "
                 f"{'it' if unmerged else 'the latest main'}",
                 "-m", f"Computer: {batch['publication'].get('computer') or computer_name()}"],
                cwd=worktree, description="commit regenerated publication")
    return True


def publish_batch(state_root: Path, state_pathname: Path, state: dict[str, Any], *, repo: Path,
                  machine: str, agent: str, speculate: bool = False,
                  build_jobs: int | None = None, games_stopped: bool = False) -> None:
    """Publish a frozen batch via a fresh isolated PR before rotating again.

    Ambiguous interruptions while creating a new task deliberately block rather
    than creating a duplicate publication.  Later stages are idempotent or can
    be inspected in the retained task worktree.
    """
    batch = state["current"]
    if batch["phase"] not in {"frozen", "publishing"}:
        raise SchedulerError(f"cannot publish batch in phase {batch['phase']!r}")
    status = refresh_status(state_root, state)
    if status["complete_games"] != batch["goal_completed_games"]:
        raise SchedulerError("frozen batch no longer has exactly its completed-game boundary")
    try:
        validate_analysis(status, analysis_path(state_root, batch))
    except LedgerError as error:
        raise SchedulerError(f"cannot publish an analysis that no longer matches its rows: {error}") from error
    publication = batch.setdefault("publication", {"stage": "not_started"})
    if not isinstance(publication, dict):
        raise SchedulerError("batch publication state is malformed")
    stage = publication.get("stage", "not_started")
    if stage == "claiming":
        raise SchedulerError(
            "the scheduler was interrupted while creating a publication task; "
            "refusing to create a duplicate PR")
    if stage == "not_started":
        report_name = reporting_filename(batch)
        report = f"docs/gene_screens/{report_name}"
        publication.update({"stage": "claiming", "report": report, "started_at": utc_now()})
        batch["phase"] = "publishing"
        atomic_json(state_pathname, state)
        title = f"Publish {batch['complete_games']:,}-game continuous batch"
        command = [
            sys.executable, str(repo / "tools" / "civvis_collab.py"), "start",
            "publish-continuous-batch", "--machine", machine, "--agent", agent,
            "--path", report,
            *(item for path in PUBLICATION_WRITTEN_FILES for item in ("--path", path)),
            "--path", "tools/test_genes.py",
            "--title", title,
        ]
        try:
            result = run_checked(command, cwd=repo, description="create batch publication task")
        except CommandFailed as error:
            from civvis_collab import StartSyncError

            # A fetch racing another update of origin/ledger can fail before
            # the launcher creates anything. Let the next attempt revalidate
            # the frozen batch. Any ambiguous failure stays at "claiming".
            if error.returncode == StartSyncError.exit_code:
                batch["phase"] = "frozen"
                batch["publication"] = {"stage": "not_started"}
                atomic_json(state_pathname, state)
            raise
        worktree, number = parse_start_output(result.stdout)
        claim = run_checked(
            ["gh", "pr", "view", str(number), "--json", "body"], cwd=worktree,
            description="read publication ownership claim",
        )
        try:
            claimed_body = str(json.loads(claim.stdout).get("body") or "")
        except json.JSONDecodeError as error:
            raise SchedulerError(f"could not read publication claim: {error}") from error
        coordinated = re.search(r"^- Coordinated with:\s*(.+)$", claimed_body, re.MULTILINE)
        publication.update({
            "stage": "claimed",
            "worktree": str(worktree),
            "pr_number": number,
            "coordinated": coordinated.group(1).strip() if coordinated else "none",
        })
        atomic_json(state_pathname, state)
        stage = "claimed"

    worktree_value = publication.get("worktree")
    number_value = publication.get("pr_number")
    report_value = publication.get("report")
    if not isinstance(worktree_value, str) or not isinstance(number_value, int) or not isinstance(report_value, str):
        raise SchedulerError("publication claim is incomplete")
    worktree = Path(worktree_value)
    number = number_value
    report = report_value

    # An operator may merge the publication while this scheduler is stopped or
    # while it is retrying a prior stage. Check GitHub before requiring the
    # task worktree: a normal successful ship deletes that temporary directory.
    # Otherwise a merged ``claimed`` PR would be rejected as missing instead
    # of permitting the next batch to start.
    if mark_published_if_already_merged(batch, publication, worktree=worktree, number=number):
        atomic_json(state_pathname, state)
        return

    if not worktree.is_dir():
        raise SchedulerError(f"publication worktree is missing: {worktree}")

    if stage == "claimed":
        if publication.get("rust_tests_failed"):
            retry_on_latest_main(worktree, publication)
            atomic_json(state_pathname, state)
        target = worktree / report
        target.parent.mkdir(parents=True, exist_ok=True)
        generated = list(PUBLICATION_WRITTEN_FILES)
        # A restart at this stage writes the same bytes again; keeping their
        # mtimes spares cargo a full rebuild of the crate before the tests.
        unchanged = file_snapshots(worktree, [report, *generated])
        write_reporting_artifact(analysis_path(state_root, batch), target, batch)
        write_publication_tables(worktree, report, batch)
        refresh_plans(worktree, batch_directory(state_root, batch).parent)
        restore_unchanged_mtimes(worktree, unchanged)
        changed = set(
            run_checked(["git", "status", "--porcelain"], cwd=worktree,
                        description="inspect publication worktree").stdout.splitlines())
        changed_paths = {line[3:] for line in changed if len(line) >= 4}
        allowed = {report, *generated}
        unexpected = sorted(changed_paths - allowed)
        if unexpected:
            raise SchedulerError(
                "publishing a report would change an unexpected path: " + ", ".join(unexpected))
        validate_publication(state_root, state_pathname, state, worktree, report,
                             games_stopped=games_stopped)
        publication["stage"] = "prepared"
        atomic_json(state_pathname, state)
        stage = "prepared"

    if stage == "prepared":
        computer = computer_name()
        run_checked(
            ["git", "add", "--", report, *PUBLICATION_WRITTEN_FILES],
            cwd=worktree,
            description="stage publication",
        )
        run_checked(
            ["git", "commit", "-m", f"Publish {batch['complete_games']:,}-game continuous batch",
             "-m", f"Computer: {computer}"],
            cwd=worktree,
            description="commit publication",
        )
        publication.update({"stage": "committed", "computer": computer})
        atomic_json(state_pathname, state)
        stage = "committed"

    if stage == "committed":
        publication["coordinated"] = with_colliding_prs(
            str(publication.get("coordinated") or "none"), worktree, number)
        write_publication_body(publication, batch, report, worktree, number,
                               machine=machine, agent=agent)
        publication["stage"] = "body_written"
        atomic_json(state_pathname, state)
        stage = "body_written"

    if stage == "body_written":
        run_checked(["git", "push", "origin", "HEAD"], cwd=worktree, description="push publication")
        publication["stage"] = "pushed"
        atomic_json(state_pathname, state)
        stage = "pushed"

    if stage == "pushed":
        if mark_published_if_already_merged(
                batch, publication, worktree=worktree, number=number):
            atomic_json(state_pathname, state)
            return
        # An attempt that failed here names what opened since it wrote the body.
        known = str(publication.get("coordinated") or "none")
        named = with_colliding_prs(known, worktree, number)
        if named != known:
            publication["coordinated"] = named
            write_publication_body(publication, batch, report, worktree, number,
                                   machine=machine, agent=agent)
            atomic_json(state_pathname, state)
        if speculate:
            start_speculative_prebuild(state_root, repo, worktree, build_jobs=build_jobs)
        try:
            run_checked(publication_ship_command(), cwd=worktree,
                        description="ship publication PR")
        except SchedulerError as refused:
            # The PR may have merged in the narrow interval after the lookup.
            # Only absorb this error if GitHub now proves that exact outcome.
            if mark_published_if_already_merged(
                    batch, publication, worktree=worktree, number=number):
                atomic_json(state_pathname, state)
                return
            if not regenerate_on_main(worktree, report, batch,
                                      batch_directory(state_root, batch).parent):
                if not refused_over_newcomers(refused, named, worktree, number):
                    raise
                print(f"{utc_now()} pull requests opened beside the publication; "
                      "naming them and shipping again", flush=True)
                publish_batch(state_root, state_pathname, state, repo=repo, machine=machine,
                              agent=agent, build_jobs=build_jobs, games_stopped=games_stopped)
                return
            publication["regenerations"] = int(publication.get("regenerations") or 0) + 1
            publication["stage"] = "committed"
            atomic_json(state_pathname, state)
            print(f"{utc_now()} main moved under the publication; regenerated on it",
                  flush=True)
            if publication["regenerations"] % PUBLICATION_REGENERATIONS == 0:
                raise
            publish_batch(state_root, state_pathname, state, repo=repo, machine=machine,
                          agent=agent, build_jobs=build_jobs, games_stopped=games_stopped)
            return
        publication["stage"] = "merged"
        publication["merged_at"] = utc_now()
        batch["phase"] = "published"
        atomic_json(state_pathname, state)


def refused_over_newcomers(refused: SchedulerError, named: str, worktree: Path,
                           number: int) -> bool:
    """Whether only pull requests opened since `named` was written stopped `ship`.

    The gate runs half an hour, and the policy check refuses a publication
    that does not name a pull request opened meanwhile on the same lines. On
    2026-12-27 #10983 lost a whole gate run to #11001 and #11002 and then
    waited for its next attempt. Each pass names at least one more, so this ends.
    """
    failed = re.search(r"required checks failed: (.+)", str(refused))
    return (failed is not None and failed.group(1).strip() == "collaboration-policy"
            and with_colliding_prs(named, worktree, number) != named)


def publication_ship_command() -> list[str]:
    """ship, waiting as long as a publication's full cargo-test takes."""
    return [sys.executable, "tools/civvis_collab.py", "ship",
            "--timeout-seconds", f"{PUBLICATION_SHIP_TIMEOUT_SECONDS:g}"]


def rotate(state_pathname: Path, state: dict[str, Any]) -> None:
    """Start a new empty batch only after its predecessor's publication merged."""
    previous = state["current"]
    if previous["phase"] != "published":
        raise SchedulerError("cannot rotate before the previous batch is published")
    close_into_history(state, previous, publication=previous["publication"])
    atomic_json(state_pathname, state)


def close_into_history(state: dict[str, Any], previous: dict[str, Any], *,
                       publication: dict[str, Any]) -> None:
    """Record the current batch in history and make its successor current."""
    state["history"].append({
        "id": previous["id"],
        "complete_games": previous["complete_games"],
        "complete_seats": previous["complete_seats"],
        "wins": previous["wins"],
        "source": previous["source"],
        "publication": publication,
        "deadline": previous.get("deadline"),
        "closed_at": utc_now(),
    })
    deadline = previous.get("deadline")
    if isinstance(deadline, dict) and deadline.get("cutoff_at") is not None:
        state["goal_completed_games"] = positive_int(
            deadline.get("next_goal_completed_games"), name="deadline successor goal")
    state["current"] = new_batch(state["next_seed"], state["goal_completed_games"])


def publication_state_dir(state_root: Path, ident: str) -> Path:
    return state_path(state_root, f"{PUBLISHING_DIRECTORY}/{ident}")


def check_ready_to_hand_off(batch: dict[str, Any]) -> None:
    """A batch is handed off complete and unanalysed, or frozen and unpublished.

    A complete batch is handed off before its analysis, which then runs in the
    handed-off directory beside the next batch's games. A deadline batch
    must have its cutoff and successor goal sealed before its directory moves.
    """
    phase = batch["phase"]
    if phase == "running":
        if batch_deadline(batch) is not None:
            raise SchedulerError("a batch with an unsealed deadline cannot be handed off")
        if active_reservation(batch) is not None:
            raise SchedulerError("a batch with a live segment cannot be handed off")
        if batch.get("complete_games") != batch["goal_completed_games"]:
            raise SchedulerError("only a batch at exactly its completed-game boundary is handed off")
        return
    if phase != "frozen":
        raise SchedulerError(f"only a complete or frozen batch is handed off, not {phase!r}")
    if (batch.get("publication") or {}).get("stage", "not_started") != "not_started":
        raise SchedulerError("this batch's publication already started here; publish it in place")


def hand_off_in_progress(state_root: Path, batch: dict[str, Any]) -> bool:
    """True when a hand-off of this batch wrote its new state and was interrupted."""
    return (publication_state_dir(state_root, batch["id"]) / "scheduler-state.json").exists()


def hand_off_publication(state_root: Path, state_pathname: Path, state: dict[str, Any]) -> Path:
    """Give a finished batch a state directory of its own and start its successor now.

    The handed-off directory is an ordinary scheduler state whose current
    batch is this one, so the scheduler's own ``run --stop-after-publish``
    (a complete batch: analysis, then publication) or ``publish`` (a frozen
    one) finishes it unchanged and is its only writer. Every step can be
    repeated: a crash after the new state is written, or after the batch
    directory moved, finishes the same hand-off on the next tick. Its counts
    then come from the handed-off copy, because the rows may already have
    moved out from under this state.
    """
    batch = state["current"]
    child_root = publication_state_dir(state_root, batch["id"])
    child_file = child_root / "scheduler-state.json"
    if child_file.exists():
        handed = read_state(child_root)["current"]
        if handed["id"] != batch["id"]:
            raise SchedulerError(f"{child_root} holds batch {handed['id']}, not {batch['id']}")
    else:
        # Counted now, from the rows still in place: the copy carries them.
        refresh_status(state_root, state)
        check_ready_to_hand_off(batch)
        handed = copy.deepcopy(batch)
        # The boundary, captured before analysis as ``freeze_analysis`` does,
        # so the batch's rate never includes its reporting work.
        if handed.get("completed_at") is None:
            handed["completed_at"] = utc_now()
        child = {
            "schema": SCHEMA,
            "goal_completed_games": state["goal_completed_games"],
            "next_seed": state["next_seed"],
            "current": handed,
            "history": [],
        }
        validate_state(child)
        atomic_json(child_file, child)
    moved_from = batch_directory(state_root, batch)
    moved_to = state_path(child_root, batch["directory"])
    if moved_from.exists():
        if moved_to.exists():
            raise SchedulerError(f"both {moved_from} and {moved_to} exist; refusing to merge them")
        moved_to.parent.mkdir(parents=True, exist_ok=True)
        os.replace(moved_from, moved_to)
    if not moved_to.is_dir():
        raise SchedulerError(f"handed-off batch directory is missing: {moved_to}")
    relative = relative_to_state_root(state_root, child_root)
    close_into_history(state, handed, publication={"stage": "handed_off", "state_dir": relative})
    state.setdefault("publications", []).append({
        "batch": handed["id"],
        "state_dir": relative,
        "handed_off_at": utc_now(),
        "attempts": 0,
        "last_attempt_at": None,
    })
    atomic_json(state_pathname, state)
    print(f"{utc_now()} handed_off batch={handed['id']} ({handed['phase']}) state_dir={relative}; "
          f"the next batch starts now", flush=True)
    return child_root


def read_publication_child(state_root: Path, entry: dict[str, Any]) -> dict[str, Any]:
    """The handed-off batch as its own state directory last recorded it."""
    child_root = state_path(state_root, entry["state_dir"])
    child = read_state(child_root)
    if child["current"]["id"] != entry["batch"]:
        raise SchedulerError(f"{child_root} holds batch {child['current']['id']}, "
                             f"not the handed-off {entry['batch']}")
    return child


class PublicationQueue:
    """Publish handed-off batches in the background, one at a time, in order.

    The head of ``state["publications"]`` is the only one that may be
    publishing; the next is not started until it merged, so two publications
    never regenerate the same table at once. The daemon calls :meth:`poll`
    between ticks and while a segment plays; a poll costs a lock probe and one
    small JSON read, and does real work at most every ``PUBLICATION_POLL_SECONDS``.
    """

    def __init__(self, *, repo: Path, machine: str | None, agent: str | None, publish: bool,
                 spawn: Any = None, clock: Any = time.monotonic) -> None:
        self.repo = repo
        self.machine = machine
        self.agent = agent
        self.publish = publish
        self.spawn = spawn or self._spawn
        self.clock = clock
        self.polled_at: float | None = None

    def _spawn(self, command: list[str], log: Path) -> None:
        log.parent.mkdir(parents=True, exist_ok=True)
        with log.open("ab") as output:
            # Its own session: the publication outlives a daemon restart, and
            # the daemon's SIGTERM handling never reaches it.
            subprocess.Popen(command, cwd=self.repo, stdout=output,
                             stderr=subprocess.STDOUT, start_new_session=True)

    def poll(self, state_root: Path, state_pathname: Path, state: dict[str, Any], *,
             force: bool = False) -> str | None:
        queue = state.get("publications") or []
        if not queue:
            return None
        now = self.clock()
        if not force and self.polled_at is not None and now - self.polled_at < PUBLICATION_POLL_SECONDS:
            return None
        self.polled_at = now
        head = queue[0]
        child_root = state_path(state_root, head["state_dir"])
        child = read_publication_child(state_root, head)
        batch = child["current"]
        if batch["phase"] == "published":
            for entry in state["history"]:
                if entry["id"] == head["batch"]:
                    entry["publication"] = {**batch["publication"], "state_dir": head["state_dir"]}
            queue.pop(0)
            atomic_json(state_pathname, state)
            line = (f"{utc_now()} publication_merged batch={head['batch']} "
                    f"pr={batch['publication'].get('pr_number')}")
            print(line, flush=True)
            reclaim_retired_artifacts_best_effort(state_root, state, self.repo)
            return line
        if not self.publish or scheduler_is_running(child_root):
            return None
        if batch["phase"] not in {"running", "frozen", "publishing"}:
            # ``blocked`` waits for an operator, as it does in place; status shows it.
            return None
        last = head.get("last_attempt_at")
        if last is not None:
            waited = (dt.datetime.now(dt.timezone.utc)
                      - parse_utc_timestamp(last, name="publication attempt")).total_seconds()
            if waited < PUBLICATION_RETRY_SECONDS:
                return None
        if not self.machine or not self.agent:
            raise SchedulerError("publishing needs --machine and --publisher-agent")
        # A complete batch is analysed first; ``run --stop-after-publish``
        # freezes it and publishes it, and never starts a game: its batch is
        # already at its boundary. A frozen or retried publication has
        # no successor either. Only the parent can use a prebuilt binary.
        command = [
            sys.executable, str(CHILD_ENTRYPOINT),
            *(["run", "--stop-after-publish", "--jobs", "1"] if batch["phase"] == "running"
              else ["publish", "--no-speculative-build"]),
            "--state-dir", str(child_root), "--repo", str(self.repo),
            "--goal-games", str(child["goal_completed_games"]),
            "--machine", self.machine, "--publisher-agent", self.agent,
        ]
        self.spawn(command, child_root / "logs" / "publication.log")
        head["attempts"] = int(head.get("attempts") or 0) + 1
        head["last_attempt_at"] = utc_now()
        atomic_json(state_pathname, state)
        line = (f"{utc_now()} publication_started batch={head['batch']} "
                f"attempt={head['attempts']} phase={batch['phase']} "
                f"stage={batch['publication'].get('stage', 'not_started')}")
        print(line, flush=True)
        return line


def _add_source_names(target: set[str], source: Any) -> None:
    if not isinstance(source, dict):
        return
    commit = source.get("commit")
    if isinstance(commit, str) and commit:
        target.add(commit)
    worktree = source.get("worktree")
    if isinstance(worktree, str) and worktree:
        target.add(Path(worktree).name)


def _scan_publication_children(state_root: Path) -> dict[str, tuple[Path, dict[str, Any]]] | None:
    """Read every child scheduler state under ``publishing/`` and ``publications/``.

    Returns None (fail closed) if a hand-off ``*.partial`` directory is present
    or any child's ``scheduler-state.json`` cannot be parsed.
    """
    children: dict[str, tuple[Path, dict[str, Any]]] = {}
    for dirname in PUBLICATION_ROOT_DIRECTORIES:
        parent = state_root / dirname
        if not parent.is_dir() or parent.is_symlink():
            continue
        try:
            entries = sorted(parent.iterdir())
        except OSError:
            return None
        for entry in entries:
            if entry.is_symlink() or not entry.is_dir():
                continue
            if entry.name.endswith(".partial"):
                return None
            state_file = entry / "scheduler-state.json"
            if not state_file.is_file():
                continue
            try:
                child = json.loads(state_file.read_text(encoding="utf-8"))
                current = child.get("current")
                if not isinstance(current, dict) or not isinstance(current.get("id"), str):
                    return None
            except (OSError, ValueError, AttributeError):
                return None
            children[current["id"]] = (entry, current)
    return children


def referenced_source_names(state_root: Path, state: dict[str, Any]) -> set[str] | None:
    """Source directory names under ``sources/`` still needed by live or pending work.

    Returns None to fail closed whenever a prebuild, hand-off, or publication
    state cannot be inspected cleanly.
    """
    if lock_is_held(state_root / PREBUILD_LOCK_NAME):
        return None
    protected: set[str] = set()
    current = state.get("current")
    if isinstance(current, dict):
        _add_source_names(protected, current.get("source"))
    prebuilt = state_root / PREBUILT_SOURCE_NAME
    if prebuilt.exists():
        try:
            record = json.loads(prebuilt.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            return None
        if not isinstance(record, dict):
            return None
        _add_source_names(protected, record)
    for entry in state.get("publications") or []:
        if not isinstance(entry, dict) or not isinstance(entry.get("state_dir"), str):
            return None
        try:
            child = read_publication_child(state_root, entry)
        except (SchedulerError, OSError):
            return None
        _add_source_names(protected, child["current"].get("source"))
    children = _scan_publication_children(state_root)
    if children is None:
        return None
    for _batch_id, (_child_dir, child_current) in children.items():
        if child_current.get("phase") != "published":
            _add_source_names(protected, child_current.get("source"))
    prewarm_root = state_root / "prewarm"
    if prewarm_root.is_dir() and not prewarm_root.is_symlink():
        attempt = prewarm_root / "last-attempt.json"
        if attempt.is_file():
            try:
                data = json.loads(attempt.read_text(encoding="utf-8"))
                if isinstance(data, dict) and isinstance(data.get("commit"), str) and data["commit"]:
                    protected.add(data["commit"])
            except (OSError, ValueError):
                return None
        ready = prewarm_root / "ready"
        if ready.is_dir() and not ready.is_symlink():
            try:
                for item in ready.iterdir():
                    if item.is_dir() and not item.is_symlink():
                        protected.add(item.name)
            except OSError:
                return None
    return protected


def source_last_activity_epoch(source_dir: Path) -> float:
    """Most recent modification timestamp across key markers of a pinned source."""
    newest = 0.0
    for candidate in (
        source_dir,
        source_dir / ".git",
        source_dir / "target",
        source_dir / "target" / "release",
        source_dir / "target" / "release" / "gene_screen",
        source_dir / "target" / "curated-screen-build.json",
    ):
        try:
            newest = max(newest, candidate.lstat().st_mtime)
        except OSError:
            continue
    return newest


def path_in_command_lines(path: Path, lines: Iterable[str]) -> bool:
    """Whether any process command line references ``path`` (raw or resolved)."""
    needles = {str(path), str(path.resolve())}
    boundaries = ("", " ", "\t", "/", ":", "'", '"', ",", ";", ")", "=")
    for line in lines:
        for needle in needles:
            start = 0
            while True:
                idx = line.find(needle, start)
                if idx < 0:
                    break
                end = idx + len(needle)
                after = line[end:end + 1]
                if after in boundaries:
                    return True
                start = idx + 1
    return False


def prune_unused_sources(state_root: Path, state: dict[str, Any], repo: Path, *,
                         min_age_seconds: float = SOURCE_PRUNE_MIN_AGE_SECONDS,
                         dry_run: bool = False, now: float | None = None) -> list[Path]:
    """Safely remove clean obsolete detached ``sources/<commit>`` worktrees.

    Never touches a source referenced by the current batch, ``next-source.json``,
    any unpublished publication, a prewarm candidate, a live process, or any
    dirty/recent worktree. Fails closed if process or publication state cannot
    be inspected.
    """
    candidates: list[tuple[Path, bool]] = []
    sources_dir = state_root / "sources"
    if sources_dir.is_dir() and not sources_dir.is_symlink():
        try:
            for entry in sorted(sources_dir.iterdir()):
                if entry.is_dir() and not entry.is_symlink():
                    candidates.append((entry, False))
        except OSError:
            return []
    children = _scan_publication_children(state_root)
    if children is None:
        return []
    for _batch_id, (child_dir, child_current) in children.items():
        if child_current.get("phase") != "published":
            continue
        child_sources = child_dir / "sources"
        if child_sources.is_dir() and not child_sources.is_symlink():
            try:
                for entry in sorted(child_sources.iterdir()):
                    if entry.is_dir() and not entry.is_symlink():
                        candidates.append((entry, True))
            except OSError:
                return []
    if not candidates or not (repo / ".git").exists():
        return []
    protected = referenced_source_names(state_root, state)
    if protected is None:
        return []
    lines = command_lines()
    if lines is None:
        return []
    clock = time.time() if now is None else now
    removed: list[Path] = []
    for entry, from_published_child in candidates:
        if not from_published_child and entry.name in protected:
            continue
        if not (entry / ".git").exists():
            continue
        if min_age_seconds > 0 and clock - source_last_activity_epoch(entry) < min_age_seconds:
            continue
        if path_in_command_lines(entry, lines):
            continue
        status = subprocess.run(
            ["git", "-C", str(entry), "status", "--porcelain"],
            text=True, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, check=False,
        )
        if status.returncode != 0 or status.stdout.strip():
            continue
        if dry_run:
            removed.append(entry)
            continue
        done = subprocess.run(
            ["git", "-C", str(repo), "worktree", "remove", "--force", str(entry)],
            text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE, check=False,
        )
        if done.returncode == 0 or not entry.exists():
            removed.append(entry)
    if removed and not dry_run:
        subprocess.run(["git", "-C", str(repo), "worktree", "prune"],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=False)
    return removed


def confirmed_published_batch_ids(state_root: Path, state: dict[str, Any]) -> list[str] | None:
    """Batch IDs confirmed merged/published, oldest first, excluding active/pending ones.

    Returns None to fail closed if any handed-off publication root is partial
    or unreadable.
    """
    children = _scan_publication_children(state_root)
    if children is None:
        return None
    current_id = str((state.get("current") or {}).get("id") or "")
    active_pub_ids = {
        str(item.get("batch"))
        for item in (state.get("publications") or [])
        if isinstance(item, dict) and item.get("batch")
    }
    published: set[str] = set()
    for batch_id, (_child_dir, child_current) in children.items():
        if batch_id == current_id or batch_id in active_pub_ids:
            continue
        if child_current.get("phase") == "published":
            published.add(batch_id)
    for entry in state.get("history") or []:
        if not isinstance(entry, dict):
            continue
        batch_id = entry.get("id")
        if not isinstance(batch_id, str) or not batch_id:
            continue
        if batch_id == current_id or batch_id in active_pub_ids:
            continue
        if batch_id in children:
            # Handed-off batch: only its own child state decides whether it merged.
            continue
        publication = entry.get("publication")
        if isinstance(publication, dict) and publication.get("stage") == "merged":
            published.add(batch_id)
    return sorted(published)


def prune_published_batches(state_root: Path, state: dict[str, Any], *,
                            retain: int = PUBLISHED_BATCH_ROWS_RETAIN,
                            dry_run: bool = False) -> list[Path]:
    """Remove redundant raw ``parts/`` and ``rows-*.jsonl`` from older published batches.

    Keeps the newest ``retain`` confirmed-published batches' raw rows intact,
    and always preserves ``analysis*.json``, ``logs/``, ``scheduler-state.json``,
    and ``publish.log``. Fails closed if process or publication state cannot be
    inspected.
    """
    published_ids = confirmed_published_batch_ids(state_root, state)
    if published_ids is None:
        return []
    eligible = published_ids[:-retain] if retain > 0 else published_ids
    if not eligible:
        return []
    targets: list[tuple[Path, list[Path]]] = []
    for batch_id in eligible:
        batch_dirs = [state_root / "batches" / batch_id]
        for dirname in PUBLICATION_ROOT_DIRECTORIES:
            batch_dirs.append(state_root / dirname / batch_id / "batches" / batch_id)
        for batch_dir in batch_dirs:
            if not batch_dir.is_dir() or batch_dir.is_symlink():
                continue
            artifacts = [
                batch_dir / name
                for name in PUBLISHED_BATCH_PRUNABLE_NAMES
                if (batch_dir / name).exists() and not (batch_dir / name).is_symlink()
            ]
            if artifacts:
                targets.append((batch_dir, artifacts))
    if not targets:
        return []
    lines = command_lines()
    if lines is None:
        return []
    removed: list[Path] = []
    for batch_dir, artifacts in targets:
        if path_in_command_lines(batch_dir, lines):
            continue
        for artifact in artifacts:
            if dry_run:
                removed.append(artifact)
                continue
            try:
                if artifact.is_dir():
                    shutil.rmtree(artifact)
                else:
                    artifact.unlink()
                removed.append(artifact)
            except OSError:
                continue
    return removed


def reclaim_retired_artifacts(state_root: Path, state: dict[str, Any], repo: Path, *,
                              min_source_age_seconds: float = SOURCE_PRUNE_MIN_AGE_SECONDS,
                              retain_published_rows: int = PUBLISHED_BATCH_ROWS_RETAIN,
                              dry_run: bool = False) -> tuple[list[Path], list[Path]]:
    """Prune obsolete source worktrees and older published raw batch rows."""
    removed_sources = prune_unused_sources(
        state_root, state, repo, min_age_seconds=min_source_age_seconds, dry_run=dry_run,
    )
    removed_rows = prune_published_batches(
        state_root, state, retain=retain_published_rows, dry_run=dry_run,
    )
    if removed_sources or removed_rows:
        prefix = "dry-run prune:" if dry_run else "pruned retired artifacts:"
        print(
            f"{utc_now()} {prefix} {len(removed_sources)} unused source worktree(s), "
            f"{len(removed_rows)} published batch raw row/parts artifact(s)",
            flush=True,
        )
    return removed_sources, removed_rows


def reclaim_retired_artifacts_best_effort(state_root: Path, state: dict[str, Any], repo: Path) -> None:
    """Reclaim retired disk artifacts without ever interrupting a live rotation."""
    try:
        reclaim_retired_artifacts(state_root, state, repo)
    except (OSError, SchedulerError, subprocess.SubprocessError) as error:
        print(f"{utc_now()} retired-artifact prune skipped: {error}", flush=True)


def poll_publications(state_root: Path, state_pathname: Path, state: dict[str, Any],
                      publications: PublicationQueue | None, *, force: bool = False) -> None:
    """Service the publication queue without letting it stop the games.

    A handed-off batch that cannot be read or started is reported here and
    tried again on a later poll; the segment that is playing is never the
    thing that pays for it.
    """
    if publications is None:
        return
    try:
        publications.poll(state_root, state_pathname, state, force=force)
    except (SchedulerError, OSError) as error:
        print(f"{utc_now()} publication_poll_error {error}", flush=True)


def poll_prebuilder(state_root: Path, state: dict[str, Any],
                    prebuilder: Prebuilder | None) -> None:
    """Start the next source's background build when due; never stop the games for it."""
    if prebuilder is None:
        return
    try:
        prebuilder.poll(state_root, state)
    except (SchedulerError, OSError) as error:
        print(f"{utc_now()} prebuild_poll_error {error}", flush=True)


def tick(state_root: Path, state_pathname: Path, state: dict[str, Any], *, repo: Path,
         jobs: int, machine: str | None, agent: str | None, publish: bool,
         governor: CpuGovernor | None = None, progress: ProgressLog | None = None,
         overlap: bool = False, publications: PublicationQueue | None = None,
         prebuilder: Prebuilder | None = None, speculate: bool = False,
         games_stopped: bool = False, victory_mask: str = VICTORY_MASK,
         table_mix: str = TABLE_MIX) -> str:
    """Advance one durable boundary: a segment, freeze, publication, or rotation."""
    poll_publications(state_root, state_pathname, state, publications)
    batch = state["current"]

    def hand_off() -> str:
        hand_off_publication(state_root, state_pathname, state)
        poll_publications(state_root, state_pathname, state, publications, force=True)
        return "handed_off"

    def finish_completed() -> str:
        if overlap and batch_deadline(batch) is None:
            return hand_off()
        freeze_analysis(state_root, state, state_pathname=state_pathname)
        atomic_json(state_pathname, state)
        return "frozen"

    def finish_deadline(stopped_at: str | None = None) -> str:
        seal_deadline_cutoff(state_root, state_pathname, state,
                             stopped_at=stopped_at, analyze=not overlap)
        return hand_off() if overlap else "frozen_deadline"

    if hand_off_in_progress(state_root, batch):
        # Before anything re-counts this batch: its rows may have moved.
        return hand_off()
    if batch["phase"] == "running":
        adopt_cut_request(state_root, state_pathname, state)
    deadline = batch_deadline(batch)
    now = dt.datetime.now(dt.timezone.utc)
    live = active_reservation(batch) if batch["phase"] == "running" else None
    if live is not None:
        launch_state = live.get("launch_state")
        if launch_state == "reserved":
            # A crash between seed reservation and Popen means no child can
            # exist.  Retire the range rather than ever replaying it.
            live["returncode"] = "not_started_after_scheduler_restart"
            live["finished_at"] = utc_now()
            live["launch_state"] = "finished"
            atomic_json(state_pathname, state)
        elif launch_state != "running":
            raise SchedulerError("live reservation has no recognized launch state")
        else:
            pid = positive_int(live.get("pid"), name="live reservation pid")
            if recorded_process_is_alive(live):
                if deadline is not None and now >= deadline:
                    stopped_at = terminate_recorded_process(live)
                    live["returncode"] = "deadline_after_scheduler_restart"
                    live["finished_at"] = stopped_at
                    live["launch_state"] = "finished"
                    live["deadline_stopped_at"] = stopped_at
                    atomic_json(state_pathname, state)
                    return finish_deadline(stopped_at)
                if governor is not None:
                    # A child launched by a previous daemon is still ours to govern.
                    governor.govern(positive_int(
                        live.get("process_group", pid), name="live reservation process group"))
                # And its successor's source is still built ahead of the boundary.
                poll_prebuilder(state_root, state, prebuilder)
                return "active_segment"
            if governor is not None:
                governor.release()
            # The scheduler died after it had persisted the reservation but before
            # it could record the child exit.  The reserved seeds remain spent;
            # the next segment can only begin after them.
            live["returncode"] = "unobserved_after_scheduler_restart"
            live["finished_at"] = utc_now()
            live["launch_state"] = "finished"
            atomic_json(state_pathname, state)
    if batch["phase"] == "running" and deadline is not None and now >= deadline:
        # This also recovers the narrow interruption after the deadline
        # signal: it snapshots the raw prefix before asking the normal reader
        # to parse a possible terminal half-row.
        return finish_deadline()
    status = refresh_status(state_root, state)
    atomic_json(state_pathname, state)
    phase = batch["phase"]
    if phase == "running":
        if status["complete_games"] == batch["goal_completed_games"]:
            return finish_completed()
        if (batch.get("deadline") or {}).get("cutoff_at") is not None:
            raise SchedulerError("previous deadline cutoff no longer matches its frozen boundary")
        source = ensure_source(state_root, state, repo, build_jobs=jobs, prebuilt=overlap,
                               speculative=speculate and not overlap)
        del source
        atomic_json(state_pathname, state)
        settle_table_mix(rows_path(state_root, batch), batch, table_mix)
        reservation = reserve_segment(state, status)
        atomic_json(state_pathname, state)
        result = run_segment(
            state_root, state_pathname, state, batch, reservation, jobs=jobs,
            deadline_at=deadline, governor=governor, progress=progress,
            publications=publications, prebuilder=prebuilder, victory_mask=victory_mask,
            table_mix=table_mix)
        atomic_json(state_pathname, state)
        if result.stopped_at_deadline:
            return finish_deadline(result.stopped_at)
        latest = refresh_status(state_root, state)
        atomic_json(state_pathname, state)
        if latest["complete_games"] == batch["goal_completed_games"]:
            return finish_completed()
        if result.returncode == 0:
            raise SchedulerError(
                "gene_screen exited successfully before its pre-registered remaining games; "
                "refusing to invent a replacement segment")
        if latest["complete_games"] > status["complete_games"]:
            # One game's panic ends the whole segment (the work pool cancels
            # every worker), so a segment that played games and then died is
            # replaced at once: every replacement is paid for by at least one
            # completed game, so this cannot spin. Live: m4max 10k batch
            # 20261211T091304Z-0ffc, game 1,647, then 300 s with no games.
            return "partial_segment"
        # Not one game completed: a broken binary or host, which a tight loop
        # would only hammer. The daemon waits its --poll-seconds.
        return "failed_segment"
    if phase in {"frozen", "publishing"}:
        if overlap and phase == "frozen" \
                and batch["publication"].get("stage", "not_started") == "not_started":
            return hand_off()
        if not publish:
            return "awaiting_publication"
        if not machine or not agent:
            raise SchedulerError("publishing needs --machine and --publisher-agent")
        serial: dict[str, Any] = {}
        if speculate and not overlap:
            serial.update(speculate=True, build_jobs=jobs)
        if games_stopped and not overlap:
            serial["games_stopped"] = True
        publish_batch(state_root, state_pathname, state, repo=repo, machine=machine, agent=agent,
                      **serial)
        return "published"
    if phase == "published":
        rotate(state_pathname, state)
        reclaim_retired_artifacts_best_effort(state_root, state, repo)
        return "rotated"
    if phase == "blocked":
        raise SchedulerError("batch is blocked; inspect its retained state and logs before retrying")
    raise SchedulerError(f"unsupported batch phase {phase!r}")


def status_report(state_root: Path, state: dict[str, Any]) -> dict[str, Any]:
    """One machine-readable status: progress, rate, ETA, daemon and cut state.

    Reads rows through the validated reader only; it never persists anything,
    so it is safe while the daemon owns the state directory.
    """
    batch = state["current"]
    status = refresh_status(state_root, state)
    goal = int(batch["goal_completed_games"])
    complete = int(status["complete_games"])
    live = active_reservation(batch) if batch["phase"] == "running" else None
    running = scheduler_is_running(state_root)
    stranded = stranded_segment(live, scheduler_running=running)
    rate_per_hour: float | None = None
    eta_at: str | None = None
    eta_seconds = boundary_eta_seconds(batch, complete=complete)
    if eta_seconds is not None and live is not None and stranded is None:
        started = parse_utc_timestamp(live.get("started_at"), name="live segment start")
        elapsed = (dt.datetime.now(dt.timezone.utc) - started).total_seconds()
        played = complete - int(live["complete_games_at_start"])
        rate_per_hour = round(played * 3600.0 / elapsed, 1)
        eta = dt.datetime.now(dt.timezone.utc) + dt.timedelta(seconds=eta_seconds)
        eta_at = utc_timestamp(eta.replace(microsecond=0))
    deadline = batch.get("deadline") if isinstance(batch.get("deadline"), dict) else None
    return {
        "schema": "continuous_batch_status/v1",
        "state_dir": str(state_root),
        "batch": batch["id"],
        "phase": batch["phase"],
        "complete_games": complete,
        "complete_seats": int(status["complete_seats"]),
        "goal_completed_games": goal,
        "remaining_games": goal - complete,
        "reserved_segments": len(batch["reservations"]),
        "next_seed": state["next_seed"],
        "victory_mask": batch.get("victory_mask"),
        "table_mix": batch.get("table_mix"),
        "publication": batch["publication"].get("stage", "not_started"),
        "publication_pr": batch["publication"].get("pr_number"),
        "source_commit": (batch.get("source") or {}).get("commit"),
        "source_build": (batch.get("source") or {}).get("build"),
        "scheduler_running": running,
        "stranded_segment": stranded,
        "cut_request_pending": cut_request_path(state_root).exists(),
        "deadline_at": deadline.get("deadline_at") if deadline else None,
        "deadline_cutoff_at": deadline.get("cutoff_at") if deadline else None,
        "games_per_hour": rate_per_hour,
        "games_per_minute": round(rate_per_hour / 60.0, 2) if rate_per_hour is not None else None,
        "eta_at": eta_at,
        "publications": publication_queue_report(state_root, state),
    }


def stranded_segment(live: dict[str, Any] | None, *,
                     scheduler_running: bool) -> dict[str, Any] | None:
    """A segment recorded as playing whose games stopped, with no daemon to see it.

    The daemon itself recovers such a segment the next time it starts: it
    retires the dead process's unused seeds and reserves the remaining games
    afresh. Until someone starts it, nothing plays, nothing is published, and
    the games already played count for nothing; ``status`` must say so rather
    than show the dead segment's pace and an ETA it will never meet. Observed
    2026-12-11 on mbp-m4-max-128-1: a 10,000-game batch's process ended at
    3,894 games with its daemon already stopped, and ``status`` still printed
    1,737 games/hour and a boundary ETA.
    """
    if scheduler_running or live is None:
        return None
    # A reservation not yet launched has no pid; a finished one is not live.
    pid = live.get("pid")
    if not isinstance(pid, int) or isinstance(pid, bool) or pid <= 0 \
            or recorded_process_is_alive(live):
        return None
    return {"pid": pid, "started_at": live.get("started_at"),
            "seed_first": live.get("seed_first"), "seed_last": live.get("seed_last")}


def publication_queue_report(state_root: Path, state: dict[str, Any]) -> list[dict[str, Any]]:
    """Each handed-off batch still waiting for its merge, head first."""
    report = []
    for entry in state.get("publications") or []:
        item = {key: entry.get(key) for key in
                ("batch", "state_dir", "handed_off_at", "attempts", "last_attempt_at")}
        try:
            child = read_publication_child(state_root, entry)
            publication = child["current"].get("publication") or {}
            item.update({
                "phase": child["current"]["phase"],
                "stage": publication.get("stage", "not_started"),
                "pr_number": publication.get("pr_number"),
                "complete_games": child["current"].get("complete_games"),
                "publisher_running": scheduler_is_running(
                    state_path(state_root, entry["state_dir"])),
            })
        except SchedulerError as error:
            item["error"] = str(error)
        report.append(item)
    return report


def read_governor_snapshot(state_root: Path) -> dict[str, Any] | None:
    """The governor reading the running daemon last wrote into ``status.json``."""
    try:
        value = json.loads((state_root / "status.json").read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return None
    governor = value.get("governor") if isinstance(value, dict) else None
    return governor if isinstance(governor, dict) else None


def read_recent_pace(state_root: Path, batch: str) -> dict[str, Any]:
    """The recent pace a running daemon last wrote for this batch, if it is fresh."""
    try:
        value = json.loads((state_root / "status.json").read_text(encoding="utf-8"))
        if not isinstance(value, dict) or value.get("batch") != batch \
                or value.get("recent_games_per_hour") is None:
            return {}
        written = parse_utc_timestamp(value.get("updated_at"), name="status time")
    except (OSError, json.JSONDecodeError, SchedulerError):
        return {}
    if (dt.datetime.now(dt.timezone.utc) - written).total_seconds() > PACE_REPORT_MAX_AGE_SECONDS:
        return {}
    return {key: value.get(key) for key in ("recent_games_per_hour", "recent_eta_at")}


def print_status(state_root: Path, state: dict[str, Any], *, as_json: bool = False) -> None:
    report = status_report(state_root, state)
    governor = read_governor_snapshot(state_root) if report["scheduler_running"] else None
    if governor:
        report["governor"] = governor
    if report["scheduler_running"]:
        report.update(read_recent_pace(state_root, report["batch"]))
    report["all_batches_games"] = report["complete_games"] + sum(
        int(item.get("complete_games") or 0) for item in state["history"])
    report["all_batches_seats"] = report["complete_seats"] + sum(
        int(item.get("complete_seats") or 0) for item in state["history"])
    if as_json:
        print(json.dumps(report, indent=2, sort_keys=True))
        return
    print("continuous completed-game scheduler")
    print(f"  batch: {report['batch']} ({report['phase']})")
    print(f"  complete: {report['complete_games']:,} games / {report['complete_seats']:,} seats")
    if state["history"]:
        print(f"  all batches: {report['all_batches_games']:,} games / "
              f"{report['all_batches_seats']:,} seats")
    print(f"  boundary: {report['goal_completed_games']:,} validated completed games "
          f"({report['remaining_games']:,} remaining)")
    if report.get("recent_games_per_hour") is not None:
        average = (f"; segment average {report['games_per_hour']:,}/hour"
                   if report["games_per_hour"] is not None else "")
        print(f"  rate: {report['recent_games_per_hour']:,} games/hour over the last "
              f"{PACE_WINDOW_SECONDS / 60:g} min; boundary ETA {report['recent_eta_at']}{average}")
    elif report["games_per_hour"] is not None:
        print(f"  rate: {report['games_per_hour']:,} games/hour; boundary ETA {report['eta_at']}")
    print(f"  reserved segments: {report['reserved_segments']}; next seed: {report['next_seed']:,}")
    built = {"pgo": " (profile-guided build)",
             "plain": " (plain build: no profile, 3-5% more cycles a game)"}.get(
                 report["source_build"] or "", "")
    print(f"  source: {report['source_commit'] or 'not pinned yet'}{built if report['source_commit'] else ''}")
    if report["victory_mask"]:
        print(f"  victories closed: {report['victory_mask']}")
    if report["table_mix"]:
        print(f"  tables: {'standard' if report['table_mix'] == STANDARD_ONLY else report['table_mix']}")
    pr = f" (PR #{report['publication_pr']})" if report["publication_pr"] else ""
    print(f"  publication: {report['publication']}{pr}")
    print(f"  scheduler: {'running (lock held)' if report['scheduler_running'] else 'not running'}")
    stranded = report.get("stranded_segment")
    if stranded:
        if report["remaining_games"] <= 0:
            way_out = ("The boundary is already met: start the service again and it analyses "
                       "and publishes them.")
        else:
            way_out = ("Start the service again to resume the batch; to publish the games "
                       "played so far instead, write a `cut` first, and the service freezes "
                       "them when it starts.")
        print(f"  ⚠ stranded: the segment started {stranded['started_at']} (pid {stranded['pid']}) "
              f"is no longer playing and no scheduler holds this state, so its "
              f"{report['complete_games']:,} games wait. {way_out}")
    governor = read_governor_snapshot(state_root) if report["scheduler_running"] else None
    if governor:
        share = (f"{governor.get('workers_running')} of {governor.get('workers')} workers running"
                 if governor.get("workers") is not None
                 else f"at duty {governor.get('applied_duty')}")
        beside = f" beside {governor['foreground']}" if governor.get("foreground") else ""
        reserved_tag = " [reserved self-play]" if governor.get("reserved_self_play") else ""
        print(f"  cpu governor: host {governor.get('host_busy_percent')}% of ceiling "
              f"{governor.get('ceiling_percent')}%{beside}{reserved_tag}; games {governor.get('games_cores')} "
              f"cores, {share} ({governor.get('observed_at')})")
    for position, item in enumerate(report["publications"]):
        if "error" in item:
            print(f"  handed off: {item['batch']} unreadable: {item['error']}")
            continue
        pr = f" PR #{item['pr_number']}" if item.get("pr_number") else ""
        where = ("publishing now" if item["publisher_running"]
                 else "waiting for the batch ahead of it" if position
                 else "not started yet" if not item["attempts"]
                 else f"not running ({item['attempts']} attempts, last {item['last_attempt_at']})")
        stage = "awaiting analysis" if item["phase"] == "running" else item["stage"]
        print(f"  handed off: {item['batch']} ({item['complete_games']:,} games) "
              f"{stage}{pr}, {where} [{item['state_dir']}]")
    if report["cut_request_pending"]:
        print("  cut request: pending, not yet adopted")
    if report["deadline_at"] is not None:
        suffix = f" (cut off at {report['deadline_cutoff_at']})" if report["deadline_cutoff_at"] else ""
        print(f"  deadline: {report['deadline_at']}{suffix}")


class OutcomeLog:
    """Print a tick outcome when it changes, not on every 5-second poll.

    After a daemon restart under a live segment every tick returns
    ``active_segment`` for hours; logging each one buries the lifecycle lines
    an operator reads (``segment_started``, ``cut_request_adopted``,
    ``frozen_deadline``, ``published``).  Repeats are counted and the count is
    reported when the outcome finally changes.
    """

    def __init__(self) -> None:
        self.last: str | None = None
        self.repeats = 0

    def note(self, outcome: str) -> str | None:
        """Return the line to print for ``outcome``, or ``None`` for a silent repeat."""
        if outcome == self.last:
            self.repeats += 1
            return None
        suffix = f" (previous outcome repeated {self.repeats} more times)" if self.repeats else ""
        self.last, self.repeats = outcome, 0
        return f"{utc_now()} {outcome}{suffix}"


def machine_from_config(repo: Path) -> str | None:
    result = subprocess.run(["git", "-C", str(repo), "config", "--get", "civvis.machine"],
                            text=True, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, check=False)
    return result.stdout.strip() or None


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=("run", "status", "cut", "publish", "prebuild", "prune"),
                        nargs="?", default="run",
                        help=("run: serve rotations (the launchd service); status: read-only "
                              "progress, safe while the service runs; cut: ask the running "
                              "service to freeze at --at/--in and stop; publish: open the "
                              "table PR for a frozen batch once (used after --no-publish); "
                              "prebuild: build the next batch's source now for a running "
                              "--overlap-publication daemon to adopt (it starts this itself); "
                              "prune: remove obsolete source worktrees and older published raw rows"))
    parser.add_argument("--state-dir", type=Path, required=True,
                        help="private durable scheduler state and batch rows")
    parser.add_argument("--repo", type=Path, default=ROOT,
                        help="clean main-management checkout used only to fetch/build detached sources")
    parser.add_argument("--seed-floor", type=int,
                        help="first seed, required only while creating a new state file")
    parser.add_argument("--goal-games", type=int, default=DEFAULT_GOAL_GAMES,
                        help="validated completed-game rotation boundary (default: 5000)")
    parser.add_argument("--deadline-at", metavar="UTC",
                        help=("absolute ISO-8601 cutoff for this initial batch; its raw "
                              "partial ledger is frozen and published at the deadline"))
    parser.add_argument("--next-goal-games", type=int,
                        help=("completed-game size for all rotations after --deadline-at; "
                              "required with a deadline"))
    parser.add_argument("--jobs", type=int,
                        help="game workers; default is floor(85%% of logical cores)")
    parser.add_argument("--victory-mask", metavar="MASK", default=VICTORY_MASK,
                        help=("victories each game of a new batch closes, as gene_screen reads "
                              f"them (default: {VICTORY_MASK}); '{ALL_LANES_OPEN}' leaves every "
                              "lane open; a batch under way keeps the mask it began with"))
    parser.add_argument("--table-mix", metavar="MIX", type=table_mix, default=TABLE_MIX,
                        help=("tables a new batch's games are dealt between, as gene_screen reads "
                              f"them (default: {TABLE_MIX}); '{STANDARD_ONLY}' plays the standard "
                              "table alone; a batch under way keeps the tables it began with"))
    parser.add_argument("--cpu-share", type=int, metavar="PERCENT",
                        help="game workers as floor(PERCENT%% of logical cores), at most 85")
    parser.add_argument("--machine-cpu-ceiling", type=float, metavar="PERCENT",
                        help=("give the owned games only what keeps the whole host at or "
                              "under PERCENT busy: whole one-thread workers are stopped and "
                              "resumed, a one-process segment is paused for part of each "
                              "two-second window"))
    parser.add_argument("--machine-load-ceiling", type=float, metavar="LOAD",
                        help=("with one-thread workers: add none within 1 of this one-minute "
                              "load average and stop one a window at or over it; needs "
                              "--machine-cpu-ceiling"))
    parser.add_argument("--beside", action="append", default=[], metavar="NAME=PERCENT[/LOAD]",
                        help=("while a process with exactly this executable name runs (as "
                              "`pgrep -x`), the ceiling is PERCENT instead, and the load "
                              "ceiling LOAD when given; repeatable, the lowest that applies "
                              "wins; needs --machine-cpu-ceiling"))
    parser.add_argument("--beside-script", action="append", default=[],
                        metavar="PATH=PERCENT[/LOAD]",
                        help=("as --beside, for a script: applies while PATH is a whole word "
                              "of any process's command line, so also while the script only "
                              "waits its turn; repeatable"))
    parser.add_argument("--beside-linger", type=float, default=DEFAULT_BESIDE_LINGER_SECONDS,
                        metavar="SECONDS",
                        help=("how long a --beside or --beside-script ceiling holds after the "
                              "work was last seen (default: 300), for work that stops and "
                              "starts again, like a game between two matches"))
    parser.add_argument("--reserved-cpu-ceiling", type=float,
                        default=DEFAULT_RESERVED_CPU_CEILING_PERCENT, metavar="PERCENT",
                        help=("CPU ceiling applied while an active, unexpired "
                              "~/.civvis-self-play-reserved.json hold with a live PID is present "
                              f"(default: {DEFAULT_RESERVED_CPU_CEILING_PERCENT:g}; never lowers "
                              "--machine-cpu-ceiling)"))
    parser.add_argument("--reserved-load-ceiling", type=float, default=None, metavar="LOAD",
                        help=("optional one-minute load ceiling during a reserved self-play "
                              "window (default: base --machine-load-ceiling is lifted while "
                              "reserved); needs --machine-cpu-ceiling"))
    parser.add_argument("--reserved-hold-file", type=Path, default=None, metavar="PATH",
                        help=("path to the reserved self-play hold file "
                              "(default: $CIVVIS_SELF_PLAY_RESERVED_FILE or "
                              "~/.civvis-self-play-reserved.json)"))
    parser.add_argument("--no-reserved-boost", action="store_true",
                        help="do not raise the CPU/load ceiling during a reserved self-play hour")
    parser.add_argument("--pause-on-battery", action="store_true",
                        help=("pause the owned games while the host runs on battery or "
                              "discharges on an adapter that cannot keep up (macOS pmset); "
                              "implies the governor, at a 100%% ceiling unless one is set"))
    parser.add_argument("--progress-minutes", type=float, default=DEFAULT_PROGRESS_MINUTES,
                        help="cadence of the progress line in the service log (default: 5)")
    parser.add_argument("--publisher-agent", default="continuous-batch",
                        help="agent id for isolated table-publication tasks")
    parser.add_argument("--machine", help="fleet machine id; defaults to Git config")
    parser.add_argument("--no-publish", action="store_true",
                        help="freeze at the boundary instead of creating a publication PR")
    parser.add_argument("--stop-after-publish", action="store_true",
                        help="publish this batch automatically, then exit without starting a successor")
    parser.add_argument("--overlap-publication", action="store_true",
                        help=("run: at the boundary hand the frozen batch to publishing/<batch>/ and "
                              "publish it in the background (one at a time) while the next batch "
                              "plays on origin/main before that merge; with --no-publish it waits "
                              "there for a manual `publish --state-dir publishing/<batch>`"))
    parser.add_argument("--no-speculative-build", action="store_true",
                        help=("run without --overlap-publication: do not build the publication's "
                              "head while it waits on CI (a serial boundary then builds "
                              "origin/main after the merge, as before)"))
    parser.add_argument("--commit",
                        help="prebuild: build this commit instead of origin/main as it is now")
    parser.add_argument("--foreground", action="store_true",
                        help="prebuild: at normal priority (a serial boundary, its games stopped)")
    parser.add_argument("--once", action="store_true",
                        help="perform one durable transition instead of serving forever")
    parser.add_argument("--poll-seconds", type=float, default=DEFAULT_POLL_SECONDS,
                        help="retry delay after a segment that ended without completing a game "
                             "(one that played games is replaced at once)")
    parser.add_argument("--json", action="store_true",
                        help="status: print one JSON object instead of text")
    parser.add_argument("--at", metavar="UTC",
                        help="cut: absolute ISO-8601 instant to stop at (default: now)")
    parser.add_argument("--in", dest="in_minutes", type=float, metavar="MINUTES",
                        help="cut: stop this many minutes from now")
    parser.add_argument("--note", help="cut: free-text reason kept in the deadline record")
    parser.add_argument("--min-source-age-hours", type=float,
                        default=SOURCE_PRUNE_MIN_AGE_SECONDS / 3600.0,
                        help="prune: minimum age in hours before an unused source worktree is removed")
    parser.add_argument("--retain-published-rows", type=int,
                        default=PUBLISHED_BATCH_ROWS_RETAIN,
                        help="prune: number of newest published batches whose raw rows are retained")
    parser.add_argument("--dry-run", action="store_true",
                        help="prune: report what would be removed without deleting anything")
    args = parser.parse_args(argv)
    if args.stop_after_publish and (args.no_publish or args.command != "run"):
        parser.error("--stop-after-publish requires run with publication enabled")
    if args.overlap_publication and (args.stop_after_publish or args.command != "run"):
        parser.error("--overlap-publication is a run option and starts a successor; "
                     "it cannot be combined with --stop-after-publish")
    try:
        if args.command == "prune":
            if args.min_source_age_hours < 0:
                raise SchedulerError("--min-source-age-hours must not be negative")
            if args.retain_published_rows < 0:
                raise SchedulerError("--retain-published-rows must not be negative")
            state_root = args.state_dir.expanduser().resolve()
            repo = args.repo.expanduser().resolve()
            reclaim_retired_artifacts(
                state_root,
                read_state(state_root),
                repo,
                min_source_age_seconds=args.min_source_age_hours * 3600.0,
                retain_published_rows=args.retain_published_rows,
                dry_run=args.dry_run,
            )
            return 0
        if args.command == "prebuild":
            return run_prebuild(args.state_dir.expanduser().resolve(),
                                args.repo.expanduser().resolve(),
                                build_jobs=positive_int(args.jobs, name="--jobs")
                                if args.jobs is not None else None,
                                commit=args.commit, foreground=args.foreground)
        if args.command == "status":
            state_root = args.state_dir.expanduser().resolve()
            print_status(state_root, read_state(state_root), as_json=args.json)
            return 0
        if args.command == "cut":
            state_root = args.state_dir.expanduser().resolve()
            if args.at is not None and args.in_minutes is not None:
                raise SchedulerError("cut takes --at or --in, not both")
            if args.in_minutes is not None and args.in_minutes < 0:
                raise SchedulerError("--in must not be negative")
            deadline_at = (parse_utc_timestamp(args.at, name="--at") if args.at is not None
                           else dt.datetime.now(dt.timezone.utc).replace(microsecond=0)
                           + dt.timedelta(minutes=args.in_minutes or 0.0))
            state = read_state(state_root)
            batch = state["current"]
            check_cut_target(batch)
            path = write_cut_request(state_root, deadline_at=deadline_at, note=args.note,
                                     batch_id=batch["id"])
            running = scheduler_is_running(state_root)
            print(f"cut request written: {path}")
            print(f"  stop at: {utc_timestamp(deadline_at)}")
            print("  the running scheduler adopts it within a few seconds, stops the games at "
                  "that instant, freezes the validated prefix and exits awaiting publication."
                  if running else
                  "  WARNING: no scheduler holds this state directory; the request waits until "
                  "one starts.")
            print(f"  watch: python3 {Path(__file__).name} status --state-dir {state_root}")
            return 0
        goal = positive_int(args.goal_games, name="--goal-games")
        deadline_at = (parse_utc_timestamp(args.deadline_at, name="--deadline-at")
                       if args.deadline_at else None)
        next_goal_games = (positive_int(args.next_goal_games, name="--next-goal-games")
                           if args.next_goal_games is not None else None)
        if (deadline_at is None) != (next_goal_games is None):
            raise SchedulerError("--deadline-at and --next-goal-games must be used together")
        if args.jobs is not None and args.cpu_share is not None:
            raise SchedulerError("--jobs and --cpu-share are alternatives; pass one")
        jobs = (positive_int(args.jobs, name="--jobs") if args.jobs is not None
                else workers_for_cores(logical_cores(), args.cpu_share or DEFAULT_WORKER_PERCENT))
        if ((args.beside or args.beside_script or args.machine_load_ceiling is not None
                or args.reserved_load_ceiling is not None)
                and args.machine_cpu_ceiling is None):
            raise SchedulerError(
                "--beside, --beside-script, --machine-load-ceiling and "
                "--reserved-load-ceiling need --machine-cpu-ceiling")
        reserved_boost = (not args.no_reserved_boost
                          and args.machine_cpu_ceiling is not None)
        governor = (CpuGovernor(
            args.machine_cpu_ceiling if args.machine_cpu_ceiling is not None else 100.0,
            cores=logical_cores(), workers=jobs, pause_on_battery=args.pause_on_battery,
            beside=parse_beside(args.beside),
            beside_scripts=parse_beside(args.beside_script, option="--beside-script"),
            linger_seconds=args.beside_linger,
            load_ceiling=args.machine_load_ceiling,
            beside_loads=parse_beside_loads(args.beside),
            beside_script_loads=parse_beside_loads(args.beside_script, option="--beside-script"),
            reserved_hold_file=(self_play_hold.hold_path(args.reserved_hold_file)
                                if reserved_boost else None),
            reserved_ceiling_percent=(args.reserved_cpu_ceiling if reserved_boost else None),
            reserved_load_ceiling=(args.reserved_load_ceiling if reserved_boost else None))
            if args.machine_cpu_ceiling is not None or args.pause_on_battery else None)
        progress = ProgressLog(args.progress_minutes)
        if args.poll_seconds <= 0:
            raise SchedulerError("--poll-seconds must be positive")
        state_root = args.state_dir.expanduser().resolve()
        repo = args.repo.expanduser().resolve()
        if not (repo / ".git").exists():
            raise SchedulerError(f"--repo is not a Git worktree: {repo}")
        lock_path = state_root / "scheduler.lock"
        lock_path.parent.mkdir(parents=True, exist_ok=True)
        with lock_path.open("a+") as lock:
            try:
                fcntl.flock(lock.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError as error:
                raise SchedulerError("another scheduler process already owns this state directory") from error
            # State creation and its first seed reservation are inside the
            # lock. Two launchd restarts can therefore never both accept the
            # same fresh --seed-floor before either sees the other state file.
            state_file = state_root / "scheduler-state.json"
            state = load_state(
                state_file, seed_floor=args.seed_floor, goal_games=goal,
                deadline_at=deadline_at, next_goal_games=next_goal_games)
            if not state_file.exists():
                atomic_json(state_file, state)
            verify_deadline_invocation(
                state, deadline_at=deadline_at, next_goal_games=next_goal_games)
            machine = args.machine or machine_from_config(repo)
            publish = not args.no_publish
            once = args.once
            if args.command == "publish":
                phase = state["current"]["phase"]
                if phase not in {"frozen", "publishing"}:
                    raise SchedulerError(
                        f"batch {state['current']['id']} is {phase!r}; publish applies to a "
                        "frozen batch (cut or complete one first)")
                publish, once = True, True
            outcomes = OutcomeLog()
            # A queue left by an earlier --overlap-publication daemon is still
            # drained by one started without the flag; only the hand-off needs it.
            publications = (PublicationQueue(repo=repo, machine=machine,
                                             agent=args.publisher_agent, publish=publish)
                            if args.overlap_publication or state.get("publications") else None)
            prebuilder = (Prebuilder(repo=repo, build_jobs=jobs)
                          if args.overlap_publication else None)
            if governor is not None:
                print(f"{utc_now()} cpu governor: ceiling {governor.ceiling * 100:g}% of "
                      f"{governor.cores} logical cores; {jobs} game workers"
                      + (f"; load under {governor.load_ceiling:g}"
                         if governor.load_ceiling is not None else "")
                      + (f"; reserved {governor.reserved_ceiling * 100:g}%"
                         + (f" (load under {governor.reserved_load_ceiling:g})"
                            if governor.reserved_load_ceiling is not None else "")
                         if governor.reserved_ceiling is not None else "")
                      + "".join(
                          f"; {ceiling * 100:g}% beside {name}"
                          + (f" (load under {loads[name]:g})" if name in loads else "")
                          for loads in [{**governor.beside_loads, **governor.beside_script_loads}]
                          for name, ceiling in sorted(
                              {**governor.beside, **governor.beside_scripts}.items()))
                      + ("; paused on battery" if governor.pause_on_battery else ""), flush=True)

                def resume_and_exit(_signum: int, _frame: Any) -> None:
                    # launchd stops the daemon with SIGTERM; the games survive
                    # it by design, and must never survive it paused.
                    governor.release()
                    # Non-zero, as the default SIGTERM death was, so launchd's
                    # KeepAlive treats it the same way.
                    raise SystemExit(128 + signal.SIGTERM)

                signal.signal(signal.SIGTERM, resume_and_exit)
            while True:
                if args.stop_after_publish and state["current"]["phase"] == "published":
                    checkpoint_progress(state_root, state_file, state)
                    return 0
                outcome = tick(
                    state_root, state_file, state, repo=repo, jobs=jobs,
                    machine=machine, agent=args.publisher_agent, publish=publish,
                    governor=governor, progress=progress,
                    overlap=args.overlap_publication, publications=publications,
                    prebuilder=prebuilder, victory_mask=args.victory_mask, table_mix=args.table_mix,
                    speculate=not (args.overlap_publication or args.stop_after_publish
                                   or args.no_speculative_build),
                    games_stopped=not (args.overlap_publication or args.stop_after_publish),
                )
                if outcome != "active_segment" and governor is not None:
                    governor.release()
                checkpoint_progress(state_root, state_file, state,
                                    governor=governor, progress=progress)
                line = outcomes.note(outcome)
                if line is not None:
                    print(line, flush=True)
                if outcome == "published":
                    if args.stop_after_publish:
                        print("batch publication merged; stopping without a successor", flush=True)
                        return 0
                    print("next: restart the scheduler service (launchctl kickstart -k gui/$UID/<label>) "
                          "so it rotates onto the merge commit and starts the next batch", flush=True)
                if once or outcome in {"awaiting_publication"}:
                    return 0
                if outcome == "failed_segment":
                    time.sleep(args.poll_seconds)
                if outcome == "active_segment":
                    time.sleep(ACTIVE_SEGMENT_POLL_SECONDS)
    except SchedulerError as error:
        print(f"continuous batch scheduler: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
