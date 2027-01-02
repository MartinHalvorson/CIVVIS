#!/usr/bin/env python3
"""Create, validate, and monitor isolated CIVVIS agent tasks.

This tool is intentionally dependency-free so the same workflow runs on macOS,
Linux, and Windows. Git owns local isolation, GitHub draft PRs own fleet-visible
claims, and this script checks the contract at both boundaries.
"""

from __future__ import annotations

import argparse
import collections
import concurrent.futures
import datetime as dt
import email.utils
import fnmatch
import hashlib
import itertools
import json
import os
from pathlib import Path
import plistlib
import re
import secrets
import shlex
import shutil
import stat
import subprocess
import sys
import tempfile
import time
from typing import Any, Dict, FrozenSet, Iterable, List, Optional, Sequence, Set, Tuple
import urllib.error
import urllib.request

# ⚠ NO MODULE-LEVEL IMPORT FROM tools/. The scheduled freshness service runs a
# lone COPY of this file from the clone's git directory (`freshness_worker_path`),
# where no sibling module exists. A top-level `import commit_identity` (#5919)
# made every scheduled refresh die on import from about 2026-11-30, and since
# refreshing its own copy is one of the things the worker does, it could never
# repair itself. Siblings are imported inside the one function that needs them;
# `test_the_freshness_worker_runs_as_a_lone_copy` holds the line.


_GITHUB_ORIGIN_RE = re.compile(
    r"^(?:https://(?:[^@/\s]+@)?github\.com/|git@github\.com:|ssh://git@github\.com/)"
    r"(?P<slug>[A-Za-z0-9._-]+/[A-Za-z0-9._-]+?)(?:\.git)?/?$"
)


def origin_repository() -> str:
    """This repository's `owner/name` on GitHub, asked for rather than written.

    An owner is an account and an account's name is a person's, so nothing in
    the tree spells it (`tools/test_no_personal_information.py`). A workflow is
    told which repository it runs for; a clone reads its own `origin` — from
    beside this file, which also works for the lone copy the freshness service
    runs out of the clone's git directory, and then from where it was called.
    "" when neither says: every GitHub call then fails naming nothing.
    `_common.repository_slug` is the same answer for tools that can import.
    """
    told = os.environ.get("GITHUB_REPOSITORY", "").strip()
    if told:
        return told
    for where in (Path(__file__).resolve().parent, Path.cwd()):
        try:
            asked = subprocess.run(
                ("git", "-C", str(where), "config", "--get", "remote.origin.url"),
                text=True, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                check=False, timeout=15,
            )
        except (OSError, subprocess.SubprocessError):
            continue
        match = _GITHUB_ORIGIN_RE.match(asked.stdout.strip())
        if match:
            return match.group("slug")
    return ""


REPOSITORY = origin_repository()
DEFAULT_BRANCH = "main"
#: Checks `ship` will not merge without. ⚠ THERE IS NO BRANCH PROTECTION AND NO
#: RULESET ON THIS REPOSITORY — both API reads come back empty — so this tuple
#: is the only thing that makes a check binding. A gate absent from here is
#: advisory no matter how red it goes.
#:
#: `rust-quality` was absent, and it was not a theoretical gap: five commits on
#: `main` in the forty most recent runs are red on it, and #1954 merged with its
#: final `rust-quality` run FAILING while every other check was green. The
#: format-and-clippy ratchet is scoped to the lines a change touches precisely
#: so it is always satisfiable; a ratchet nobody has to pass ratchets nothing,
#: and it trains a fleet at a hundred merges a day to read red as normal.
#:
#: `paired-cost` joined on 2026-08-23. Advisory it could not do the one job it
#: exists for: `ship` waits on this tuple and merges without reading anything
#: else, so #2059 — six times slower, four PRs and four days to pay back —
#: would have merged again with a red advisory X beside it. What made it safe
#: to require is not confidence, it is three properties the check now has:
#: it always reports on a pull request that is ready (no `paths:` filter,
#: because an absent required check reads as pending here, and a draft's
#: skipped job goes by another name, because a skipped check reads as a
#: failure); its verdict is the MEDIAN of five paired blocks and it re-measures
#: on a disjoint block of seeds before failing anything, so one contended pair
#: cannot fail a merge; and an intended cost is accepted by a
#: `paired-cost: allow <reason>` line in the pull request body, the same escape
#: hatch `overwrite-guard: allow` is. A false failure is cleared by re-running
#: the job — `gh run rerun --failed <run-id>`, which `ship` already does for
#: itself on a cancelled or timed-out run.
def _eval_manifest_outputs() -> Tuple[str, ...]:
    """`eval_manifest.GENERATED_OUTPUTS`, without importing the module eagerly.

    `civvis_collab.py` is copied to machines as a standalone freshness worker,
    so a hard import would make the launcher depend on a file the worker never
    ships with. Missing, it simply resolves nothing automatically.
    """
    try:
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        from eval_manifest import GENERATED_OUTPUTS  # type: ignore[import-not-found]
    except Exception:
        return ()
    return tuple(GENERATED_OUTPUTS)


#: Kept in sorted order: `required_check_state` reports missing checks in
#: this tuple's order and `test_civvis_collab.py` compares that report
#: with `sorted(REQUIRED_CHECKS)`.
REQUIRED_CHECKS = (
    "cargo-test",
    "collaboration-policy",
    "paired-cost",
    "rust-quality",
)

#: Required checks a draft does not have: marking it ready starts them
#: (`speed.yml` says why). Until then they are absent, never skipped, and
#: `required_check_state` waits for them like for any check still to come.
STARTED_BY_READY = frozenset({"paired-cost"})

#: Generated artifacts a merge conflict may be resolved in by regenerating,
#: mapped to the command that rebuilds them (argv relative to the repo root,
#: run with this interpreter).
#:
#: A path belongs here only if all three hold: its content is a deterministic
#: function of tracked source, rebuilding it is cheap, and nothing about it is
#: measured. `docs/closed/TACTICS_BASELINE.md` looks similar and fails the third —
#: `tools/tactics_bench.py --write-baseline` runs a benchmark, so its output
#: depends on the machine that ran it and must never be regenerated to settle
#: somebody else's merge.
#:
#: The eval pair is discovered from the generator rather than spelled again
#: here, so a third artifact cannot be added to `eval_manifest.py` and quietly
#: left out of this map.
#:
#: The gene ledger's two documents joined on 2026-12-13. They were the most
#: conflicted paths in the repository: of the 42 merges of `main` that recorded
#: a conflict in the last 300 merged pull requests (40 hours), 31 named
#: `docs/GENE_RANKING_EVIDENCE.md` and 5 `GENE_HEURISTIC_RANKING.md`, because
#: every gene and every published batch rewrites both. Replayed on the 26 of
#: those merges that conflicted nowhere else, `genes.py write` over the merged
#: tree gave byte for byte what the author committed by hand on all 9 from
#: gene-adding branches, and on the 17 from the batch publisher it gave the
#: publisher's own next commit (it resolves by publishing again) on 16; the
#: 17th differs in one sentence of a recorded note, after `main` changed the
#: wording the selection rule writes. The ledger itself
#: (`docs/gene_ledger.json`) and the registry are what `write` reads, so they
#: are sources here and a conflict in either is the author's.
GENE_LEDGER_WRITE = ("tools/genes.py", "write")
REGENERATED_ON_MERGE: Dict[str, Tuple[str, ...]] = {
    **{name: ("tools/eval_manifest.py", "--write") for name in _eval_manifest_outputs()},
    "GENE_HEURISTIC_RANKING.md": GENE_LEDGER_WRITE,
    "docs/GENE_RANKING_EVIDENCE.md": GENE_LEDGER_WRITE,
}

#: The command that asks a generator whether what it owns is current, for a
#: generator whose check is not its own script with `--check`.
REGENERATION_CHECKS: Dict[Tuple[str, ...], Tuple[str, ...]] = {
    GENE_LEDGER_WRITE: ("tools/genes.py", "check"),
}

#: Every path a generator's write command may rewrite, when that is more than
#: the documents a conflict may be settled in. `genes.py write` rebuilds the
#: ledger, the verdict block inside the registry and the compute bill in the
#: same run, and a merge that brought a gene from each side leaves all of them
#: behind the merged sources: staging only the conflicted document would
#: commit a ranking the ledger beside it contradicts.
#: `test_civvis_collab.py` holds this tuple to the writers' own path constants.
REGENERATION_ALSO_WRITES: Dict[Tuple[str, ...], Tuple[str, ...]] = {
    GENE_LEDGER_WRITE: (
        "GENE_HEURISTIC_RANKING.md",
        "docs/GENE_RANKING_EVIDENCE.md",
        "docs/gene_ledger.json",
        "src/ai/advanced/genes.rs",
        "tools/genome_cost_floor.json",
    ),
}

#: Files that hold one set of names on one line, merged as the sets they are.
#:
#: `deploy/live-force-on.txt` is 736 gene names, comma-separated, sorted, on a
#: single line, so any two pull requests that each arm a gene conflict on the
#: whole file: 10 of the same 42 conflicted merges. A set has an exact
#: three-way merge and no judgement in it (`merged_name_set`), and on all 10
#: it gave byte for byte the file the author committed by hand, three of them
#: with a name removed on one side.
#:
#: A path belongs here only if every reader treats it as a set and its form is
#: one sorted line of unique names; `merged_name_set` refuses any other form.
MERGED_AS_NAME_SETS = ("deploy/live-force-on.txt",)
#: How the merge commit of a conflict `ship` settled itself says so.
SETTLED_BY_SHIP = "Settled by ship:"
NAME_IN_A_SET = re.compile(r"[a-z0-9]+(?:-[a-z0-9]+)*")

#: Jobs whose verdict reaches a merge through another check, mapped to that
#: check. They are the other compile jobs of the Rust gate: the last step of
#: `cargo-test` reads each of them and fails unless it passed
#: (`tools/ci_gate.py`), so they bind without being waited on by name. Naming
#: them in `REQUIRED_CHECKS` as well would have `ship` re-dispatch one
#: cancelled run once for every name. `tools/test_ci_gate.py` holds the
#: workflow to this list. `paired-cost-baseline` is the same arrangement in
#: `speed.yml`, held by `tools/test_speed_ab.py`.
FOLDED_CHECKS = {
    "paired-cost-baseline": "paired-cost",
    "repository-ratchets": "cargo-test",
    "rust-target-tests": "cargo-test",
    "rust-unit-tests-second": "cargo-test",
    "rust-warnings": "cargo-test",
    "scope": "cargo-test",
}

#: Jobs a required check holds a pull request to with one way out: a failure
#: that `main` itself has is not held against the change. Mapped to the check
#: that reads them, and to nothing in `FOLDED_CHECKS`: a failed job here does
#: not doom its check (`doomed_checks`), because the check may yet excuse it.
#:
#: `published-build` was advisory, on the note "Never observed red on a
#: merged pull request; promote it when there is evidence it can be". The
#: evidence, from the 334 pull requests merged between 2026-12-12 and the
#: morning of 2026-12-14: 18 merged with it red. Four had broken it
#: themselves, on the file they changed, and `main` stayed red for hours
#: each time: #7025 and #7027 (the deploy lists, counted by
#: `beta/self_play_page_test.py`; #7034 still met that sixteen hours later),
#: #7258 (the README, read by `beta/battle_page_test.py`; seven hours) and
#: #7560 (the Home page against its own test; 2 h 47 min, 24 of `main`'s
#: runs). Eleven more had only met one of those on `main`. Three failed once
#: for nothing the change did (#7049, #7181, #7429), before
#: `beta/run_tests.py` ran a failed test a second time (#7500); in the 21
#: hours and 369 pull request runs after it, 28 had the job red, 27 only
#: because `main` was, the other the pull request that made it so (#7560,
#: merged eleven minutes after its own run said so), and none for nothing.
#:
#: The way out is what makes it safe to hold: the job's verdict on the commit
#: of `main` the pull request was tested with is read from the run that tested
#: that commit (`tools/ci_gate.py`, `job_on_main`), so a day `main` is red
#: stops nobody, as the README did before #7382. Every pull request is held,
#: a change to tooling too, though the job takes three minutes where the
#: tooling lane took one: the site's tests import helpers from `tools/` and
#: read files there (`beta/battle_page_test.py` reads the hot seat window's
#: own words), so no kind of change is known to be unable to fail it.
#:
#: The comparison is of the job, not of each test in it: while `main` is red
#: for one test, a pull request that breaks another is let through.
#:
#: `control-mod` runs the tests of the mod that players have on Steam. It was
#: advice until 2026-12-27, when #11468 merged with it red for what the change
#: itself did: it stayed red on `main` for 14 minutes and on 12 runs of other
#: pull requests. Of that day's last 500 runs 279 finished the job and 18 had
#: it red, every one at a test or a comparison and none for a failed install.
HELD_UNLESS_RED_ON_MAIN = {
    "published-build": "cargo-test",
    "control-mod": "cargo-test",
}

#: Checks only some pull requests get, which hold those that do: each job that
#: starts one, mapped to the check that is its verdict. A workflow with a
#: `paths:` filter cannot be in `REQUIRED_CHECKS`, where an absent check reads
#: as one still to come. A job that calls another workflow has a check for
#: each job of it (`site-rehearsal / gate`, then `site-rehearsal / publish`),
#: and the last appears only once the first is done: so any of them says that
#: the last one is owed.
#:
#: `site-rehearsal` is the publish of civvis.ai with nothing sent. As advice
#: it would have been read by nobody: the two merges it is there for
#: (2026-12-26, no publish for an hour and a half) went in by `ship`, which
#: reads what binds. It starts within seconds of a push and `cargo-test` takes
#: minutes, so it is on the list long before `ship` could merge without it.
HELD_WHERE_STARTED = {
    "site-rehearsal": "site-rehearsal / publish",
    # The targeted planner and release PRs must pass the real native,
    # WebAssembly, packaged Lua and browser replay. Other PRs never start it,
    # and a draft gets it when it is marked ready.
    "wasm-qualify": "wasm-qualify",
    "archive-parity": "archive-parity",
}


def checks_held_to(rows: Sequence[Dict[str, Any]]) -> Tuple[str, ...]:
    """The checks this pull request has to pass: the required ones, and those
    of `HELD_WHERE_STARTED` that were started for it.

    A draft's job that waits for the pull request to be ready is skipped under
    a name that says so (`wasm-qualify waits until the pull request is ready`,
    inside the expression GitHub shows for it). The check it stands for is
    owed from then on, also in the seconds before the run that marking it
    ready starts is on the list."""
    shown = [str(row.get("name") or row.get("context") or "") for row in rows]
    names = {name.split(" / ")[0] for name in shown}
    names |= {job for job in HELD_WHERE_STARTED if any(f"{job} waits until " in name for name in shown)}
    # GitHub adds the comparison only after the platform matrix finishes.
    # A faster Rust gate must not let a packaging PR merge in that interval.
    if any(name.startswith("hotseat-bundle (") for name in names):
        names.add("archive-parity")
    return (*REQUIRED_CHECKS, *(check for job, check in HELD_WHERE_STARTED.items() if job in names))


#: Every other check a pull request gets, with the reason it is NOT required.
#: `test_civvis_collab.py` discovers the checks the workflows actually produce
#: and fails when one is in neither place — so a new gate is a deliberate
#: decision rather than an omission nobody can tell from an oversight.
ADVISORY_CHECKS = {
    "overwrite-guard":
        "Blocking-worthy, and deliberately queued behind the cancelled-check "
        "retry: it is cancelled on 15 of its 50 most recent runs (body edits "
        "and ready-for-review transitions retrigger it), and GitHub does not "
        "restart a cancelled run on its own. Requiring it before `ship` retries "
        "a cancellation would strand pull requests on a non-verdict.",
    "workshop-planner":
        "Only a manual Hot Seat draft or publication runs this job. Its "
        "success is a prerequisite for hotseat-release. Pull requests skip "
        "it and run wasm-qualify for changes to the planner boundary.",
    "hotseat-bundle":
        "The platform jobs feed archive-parity, which requires the Mac and "
        "Windows x64 builds and checks every available download. The optional "
        "ARM64 job cannot block a packaging PR by itself.",
    "hotseat-release":
        "A job of the `hotseat-bundle` workflow that only a manual run with "
        "its `release` input set can start (it puts the archives on the "
        "`hotseat` GitHub Release). On a pull request it is always skipped, "
        "so there is nothing for a PR to pass.",
    "live-decisions":
        "Counts the recorded live orders `main` moved (tools/live_decisions.py), "
        "after the merge, because a moved order is no fault. On a pull request "
        "it runs only when the check itself changes; record that run before "
        "shipping.",
    "cloudflare-usage":
        "Reads how many of the day's free Worker requests Cloudflare has "
        "counted (tools/cloudflare_usage.py). On a pull request it runs only "
        "when the tool or its workflow changes, touches no issue and is green "
        "whatever the count: a reading, with nothing in it to pass.",
    "wasm-paired-cost":
        "A manual full-game comparison of pinned qualified engine artifacts, "
        "which can intentionally include an unsuccessful experiment. Its PR "
        "self-test runs only when the comparator changes; record a passing "
        "full-game self-test before shipping those changes. A timing result "
        "alone never substitutes for source CI or exact-state parity.",
    "engine-profile":
        "Makes the record of a game the browser's engine is compiled from, "
        "once a day, and on a PR only when what makes it changes. No engine "
        "waits for one: when it fails, engines are built from the last "
        "record, or without. A PR that changes it records its passing run "
        "before shipping.",
}
# Terminal check conclusions that say nothing about the code. A run that was
# superseded by its own concurrency group, killed by the runner clock, or
# marked stale never reached a verdict. A replacement event may already be
# queued but not yet visible. Auto-merge waits for a required check to go green, so
# a check that ends in one of these and is never re-run leaves the PR open
# forever with nothing watching it. `ship` re-runs them instead of reporting a
# failure the code did not earn. `failure` is deliberately absent: that IS a
# verdict, and re-running it would just burn CI on a broken tree.
RETRYABLE_CHECK_CONCLUSIONS = frozenset({"cancelled", "timed_out", "stale"})
# How many times `ship` re-runs one required check before it stops and says so.
# A check that is cancelled twice is not being superseded; something is wrong
# with it, and quietly re-running forever would hide that.
CHECK_RERUN_LIMIT = 2
# Ready/body events can cancel a run before its replacement becomes visible.
# Give that replacement (and an explicit retry) time to appear before acting.
CHECK_REPLACEMENT_GRACE_SECONDS = 60.0
# How long `ship` waits for the production spectator to be LISTENING at all
# before deciding it is not running. Distinct from `--live-timeout-seconds`,
# which is how long a spectator that IS up may take to reach the merged
# revision. `ship` runs when a spectator may be restarting onto that revision,
# so this is a grace for it to reappear, not a single probe.
LIVE_PRESENCE_GRACE_S = 30.0
# A supervised spectator finishes its current game before rebuilding from main.
# A four-seat, 250-turn exhibition can exceed the old ten-minute allowance, so
# ``ship`` must wait through that safe handoff instead of reporting an
# unverified merge while the healthy spectator is still serving the old build.
LIVE_BUILD_HANDOFF_TIMEOUT_S = 30 * 60.0
BRANCH_RE = re.compile(
    r"^agent/(?P<machine>[a-z0-9][a-z0-9-]{0,31})/"
    r"(?P<agent>[a-z0-9][a-z0-9-]{0,31})/"
    r"(?P<task>[a-z0-9][a-z0-9-]{0,47})-"
    r"(?P<stamp>\d{8}T\d{6}Z)-(?P<nonce>[a-f0-9]{4,12})$"
)
#: Non-task branches the fleet contract itself maintains. `ledger` is the
#: append-only run ledger `civvis_push_guard.LEDGER_REF` lets every clone
#: fast-forward; the audit must not flag the branch that contract invites.
DATA_BRANCHES = frozenset({"ledger"})
ID_RE = re.compile(r"^[a-z0-9][a-z0-9-]{0,31}$")
TASK_RE = re.compile(r"^[a-z0-9][a-z0-9-]{0,47}$")
PUSH_GUARD_MARKER = "CIVVIS managed pre-push guard v1"
#: How `install_push_guard` recognises a hook it is allowed to replace.
#:
#: ⚠ It used to be `PUSH_GUARD_MARKER.encode() not in existing`, a bare
#: substring over the whole file, so any pre-push hook that merely *named* this
#: guard — "runs before the CIVVIS managed pre-push guard v1", in a comment or
#: a docstring — was silently overwritten by a refusal that exists to protect
#: exactly that file. Same shape as the waiver hole in #2341 and the same fix:
#: the marker counts when it is a line of its own, either a comment or the
#: constant assignment the versioned guard actually carries (`civvis_push_guard
#: .py:12`), which is what every managed copy old or new looks like.
PUSH_GUARD_SIGNATURE = re.compile(
    r"^(?:[#;][ \t]*|PUSH_GUARD_MARKER[ \t]*=[ \t]*[\"'])"
    + re.escape(PUSH_GUARD_MARKER)
    + r"[\"']?[ \t]*$",
    re.MULTILINE,
)
FRESHNESS_MARKER = "CIVVIS managed Git freshness service v1"
FRESHNESS_SCHEMA = 2
FRESHNESS_INTERVAL_SECONDS = 300
FRESHNESS_STALE_SECONDS = 15 * 60
FRESHNESS_LOCK_STALE_SECONDS = 30 * 60
FIELD_LABELS = {
    "machine": "Machine ID",
    "agent": "Agent/session ID",
    "task": "Task",
    "paths": "Claimed paths",
    "coordinated": "Coordinated with",
    "readme": "Owner's README request",
}
PLACEHOLDERS = {"", "todo", "tbd", "fill me", "n/a"}

# --- One idiom: writing about a marker must not be using it -----------------
#
# `tools/overwrite_guard.py` and `tools/speed_ab.py` learned this the hard way
# and spell it the same way (#2341): a policy marker is matched **anchored to a
# line**, and fenced code blocks are blanked before the search, because
# documenting a gate means showing its markers and showing one is not using it.
# The gates in this file read the same pull request bodies and had the same
# defect in a worse form — `parse_claims` matched an ownership line anywhere,
# at any indentation, and let the *last* one win, so a body that quoted the
# template replaced the claim the required check then validated.
#
# `FENCE` and `prose` are kept byte-identical to the copies in those two
# modules; `OneIdiomTests` in `tools/test_civvis_collab.py` fails if they drift.
# The duplication is forced, not sloppy: `overwrite-guard.yml` copies its tool
# alone to `/tmp` so a branch cannot audition its own judge, which means that
# copy cannot import anything from this repository.
FENCE = re.compile(r"^ {0,3}(```+|~~~+)")


def prose(body: str) -> str:
    """The body with fenced code blocks blanked out, line numbering preserved.

    An unterminated fence swallows the rest of the body. For a *waiver* that
    fails towards fewer waivers, which is safe. Here it is the same direction:
    every marker this module looks for either grants something (a claim, a
    coordination number) or is required to be present (a ticked checkbox), and
    losing one to a runaway fence produces a refusal, never a silent pass.
    """
    kept: List[str] = []
    fence: Optional[str] = None
    for line in body.splitlines():
        mark = FENCE.match(line)
        if fence is None:
            if mark:
                fence = mark.group(1)[:3]
                kept.append("")
            else:
                kept.append(line)
            continue
        if mark and mark.group(1).startswith(fence):
            fence = None
        kept.append("")
    return "\n".join(kept)


# --- R3: an effect size must carry its evidence into the record -------------
#
# Every headline number in this repository is the point estimate of the run that
# promoted it, so every one is conditioned on having passed a gate and is biased
# upward. They replicate in direction and fail downward in size: +207 -> +86,
# +92 -> +61, and `strategic_deep`'s +45 -> -8, which #482 *excluded* rather
# than merely failed to reproduce. See `docs/EVAL_INTEGRITY.md` §4.
#
# The instance that motivates a mechanical check is the last one. The +45 lived
# in `docs/GENOME.md` as a bare promoted figure; the refutation reached a PR body
# and never reached the document, so the discovery estimate stayed in the record
# and the replication did not. A bare number in a document outlives the run that
# produced it, and nothing here could tell the two apart.
#
# The rule is therefore about *evidence adjacency*, not about the number: an Elo
# figure added to a document must sit near something that says where it came
# from. That admits well-sourced prose — including a refutation citing the number
# it refutes, which necessarily carries a CI, a map count or a PR reference — and
# rejects the bare promoted claim, which by construction carries none.
EVIDENCE_DOC_RE = re.compile(r"^(docs/.*\.md|README\.md)$")
EFFECT_SIZE_RE = re.compile(
    r"""(?ix)
    (?: elo[-\s]?equivalent \s* [+−-]? \d+     # "Elo-equivalent +207"
      | [+−-] \d{2,4} \s* elo                  # "+45 Elo"
      | \b elo \s* (?:of|at) \s* [+−-]? \d+    # "Elo of +61"
    )
    """
)
#: Evidence that *states itself*: a seed, an interval, an evidence base, a
#: p-value. These are what a measurement looks like written down, so they may
#: sit anywhere in the surrounding paragraph.
#:
#: ⚠ `\bCI\b` used to be one of these on its own, meaning "confidence
#: interval". In this repository `CI` overwhelmingly means *continuous
#: integration*, so any sentence mentioning the gate that runs on every pull
#: request waived the evidence gate for a bare figure beside it. It now has to
#: be followed by the interval it claims to be — `CI [+51, +147]`, `CI of +51`.
#: Measured before tightening: across all 158 documents `\bCI\b` is the sole
#: evidence for **zero** effect sizes, so the loose form was carrying nothing
#: except the escape.
EVIDENCE_RE = re.compile(
    r"""(?ix)
    (?: \b seeds? \b
      | 95\s*% | ±                                  # an interval
      | \b CI \b (?:\s*(?:of|at|is|was|[:=]))? \s*   # ...and CI, only when it
        [\[\(]? \s* [+−-]? \d                       #    carries one
      | \b\d+\s*(?:maps|pairs|games)\b              # the evidence base
      | discovery\s+estimate | confirmed\s+on | disjoint
      | p\s*[=<>]                                   # a reported p-value
    )
    """
)

#: Evidence *by reference*: the pull request or issue the number was measured
#: in. This is the repository's real convention — "measured +20 Elo causally
#: (#1469)", "**−41 Elo** — removed (#1504)" — and it is worth keeping, but it
#: is also the weakest thing on the list, because `#\d{2,}` matches any issue
#: reference at all. A citation is provenance only when it is *attached to the
#: figure*, so it gets its own, much narrower window.
CITATION_RE = re.compile(r"(?ix) (?: \b PR \s* \#?\d+ | \#\d{2,} )")

#: How much added prose around a figure counts as "beside it". Wide enough to
#: reach the sentence that sources the number, narrow enough that an unrelated
#: measurement elsewhere in the same hunk cannot launder a bare claim.
EVIDENCE_WINDOW_CHARS = 320

#: The same distance for a bare citation, where "beside it" has to mean beside
#: it. Measured over every effect size in `docs/` and `README.md`: at 320 the
#: four cases whose nearest `#N` is in a *different sentence* about a
#: *different* measurement all passed; at 120 those are reported and every one
#: of the eleven honest "(#1504)"-style citations still passes.
CITATION_WINDOW_CHARS = 120


def unevidenced_effect_sizes(added: Dict[str, Sequence[str]]) -> List[str]:
    """Added doc prose that states an effect size without saying where it came from.

    Matched against the added lines *joined*, not line by line. These documents
    are wrapped at 80 columns, so the real instance this exists to catch —
    ``strategic_deep`` at +45 / Elo in `docs/GENOME.md` — puts the figure at the
    end of one line and the unit at the start of the next, and a per-line scan
    sees neither.
    """
    problems: List[str] = []
    for path in sorted(added):
        if not EVIDENCE_DOC_RE.match(path):
            continue
        joined = " ".join(line.strip() for line in added[path])
        for match in EFFECT_SIZE_RE.finditer(joined):
            start = max(0, match.start() - EVIDENCE_WINDOW_CHARS)
            window = joined[start : match.end() + EVIDENCE_WINDOW_CHARS]
            if EVIDENCE_RE.search(window):
                continue
            cited = joined[
                max(0, match.start() - CITATION_WINDOW_CHARS)
                : match.end() + CITATION_WINDOW_CHARS
            ]
            if CITATION_RE.search(cited):
                continue
            quoted = joined[max(0, match.start() - 40) : match.end() + 40].strip()
            problems.append(
                f"{path} adds an effect size with no evidence beside it: "
                f"...{quoted}... A promoted number is selected on having passed a "
                "gate, so it is biased upward and is not quotable alone "
                "(docs/EVAL_INTEGRITY.md §4). Cite the seed, the interval, the map "
                "count or the PR it was measured in, or mark it a DISCOVERY ESTIMATE."
            )
    return problems


class CommandError(RuntimeError):
    exit_code = 2


class StartSyncError(CommandError):
    """Only `start` refusing sync before creating any worktree, branch or PR."""

    exit_code = 75  # EX_TEMPFAIL, also on hosts without os.EX_TEMPFAIL


#: What `run` answers with when the command was given a bound and did not
#: finish inside it: `timeout(1)`'s exit code, and words `WIRE_FAILURE` reads.
NO_ANSWER_EXIT = 124


def run(
    args: Sequence[str],
    *,
    cwd: Optional[Path] = None,
    check: bool = True,
    capture: bool = True,
    timeout: Optional[float] = None,
    env: Optional[Dict[str, str]] = None,
) -> subprocess.CompletedProcess[str]:
    try:
        result = subprocess.run(
            list(args),
            cwd=str(cwd) if cwd else None,
            env=env,
            text=True,
            stdout=subprocess.PIPE if capture else None,
            stderr=subprocess.PIPE if capture else None,
            check=False,
            timeout=timeout,
        )
    except subprocess.TimeoutExpired:
        # Stopped by `subprocess.run` before it raised. A command that did
        # not finish is a failed command like any other, with its own words.
        result = subprocess.CompletedProcess(
            list(args), NO_ANSWER_EXIT, stdout="",
            stderr=f"no answer in {timeout:.0f} s; stopped",
        )
    except FileNotFoundError as missing:
        # A program this machine does not have is an answer, not a crash: said
        # in one line like every other failed command, so that callers that
        # tolerate a failure (`check=False` does not cover this one) and the
        # person reading both get the name of what is missing.
        if cwd is not None and not Path(cwd).is_dir():
            raise CommandError(f"{' '.join(args)} failed: no directory {cwd}") from missing
        raise CommandError(
            f"{' '.join(args)} failed: `{args[0]}` is not installed, or not on this shell's PATH"
        ) from missing
    if check and result.returncode:
        rendered = " ".join(args)
        detail = (result.stderr or result.stdout or "").strip()
        raise CommandError(f"{rendered} failed ({result.returncode}): {detail}")
    return result


def git(repo: Path, *args: str, check: bool = True) -> str:
    return run(("git", "-C", str(repo), *args), check=check).stdout.strip()


def repo_root(path: Optional[Path] = None) -> Path:
    start = path or Path.cwd()
    result = run(("git", "-C", str(start), "rev-parse", "--show-toplevel"))
    return Path(result.stdout.strip()).resolve()


def clean_token(value: str) -> str:
    return value.strip().strip("`").strip()


#: The ownership block's heading, which `format_claim_body` writes and every
#: pull request body in the fleet carries as its *first* heading (checked
#: against all 23 bodies open or merged on 2026-08-23: 23 of 23, with all five
#: fields inside the section).
OWNERSHIP_HEADING = re.compile(r"^#{1,6}[ \t]*Ownership claim[ \t]*$",
                               re.MULTILINE | re.IGNORECASE)
ANY_HEADING = re.compile(r"^#{1,6}[ \t]", re.MULTILINE)

#: One ownership line, spelled the way `overwrite_guard.WAIVER` and
#: `speed_ab.ACKNOWLEDGEMENT` spell their markers: anchored to the start of a
#: line, case-insensitive, a list bullet permitted because this *is* a bulleted
#: list. Arbitrary indentation is deliberately **not** permitted — four leading
#: spaces is a Markdown code block, and showing an ownership block is not
#: making one.
CLAIM_LINE = re.compile(
    r"^(?:[-*+][ \t]+)(?P<label>[^:\n]+):[ \t]*(?P<value>.*)$",
    re.MULTILINE | re.IGNORECASE,
)


def ownership_section(body: str) -> Tuple[str, bool]:
    """The `## Ownership claim` section of a body, and whether it was found.

    Scoping the parse to the section is what makes the claim unforgeable by
    text placed elsewhere. When the heading is absent the whole (unfenced) body
    is scanned, as before, so a hand-written body still works — but the caller
    is told, and says so, because "just leave the heading out" must not become
    the next quiet way around this.
    """
    text = prose(body)
    found = OWNERSHIP_HEADING.search(text)
    if not found:
        return text, False
    rest = text[found.end():]
    nxt = ANY_HEADING.search(rest)
    return (rest[: nxt.start()] if nxt else rest), True


def scan_claims(body: str) -> Tuple[Dict[str, str], List[str], bool]:
    """Ownership claims, the labels a later line tried to change, and framing.

    Returns ``(claims, shadowed, has_heading)``.

    ⚠ **First occurrence wins.** It used to be the last: `parse_claims`
    assigned on every match, so a pull request that quoted the template, showed
    an example block, or explained the protocol silently *replaced* the
    `Machine ID`, `Claimed paths` and `Coordinated with` that this file's own
    required check then validated. Both directions were live. A quoted
    `- Claimed paths: `src/**`` widened the claim until "changed path is not
    claimed" could not fire at all; a quoted foreign `- Machine ID:` failed an
    honest pull request against its own branch name.

    ``shadowed`` carries the labels a later line would have overwritten, so the
    refusal-by-quotation becomes a visible notice instead of a changed verdict.
    """
    claims: Dict[str, str] = {}
    shadowed: List[str] = []
    wanted = {label.lower(): key for key, label in FIELD_LABELS.items()}
    section, has_heading = ownership_section(body)
    for match in CLAIM_LINE.finditer(section):
        key = wanted.get(match.group("label").strip().lower())
        if not key:
            continue
        value = clean_token(match.group("value"))
        if key not in claims:
            claims[key] = value
        elif value != claims[key]:
            shadowed.append(FIELD_LABELS[key])
    return claims, shadowed, has_heading


def parse_claims(body: str) -> Dict[str, str]:
    return scan_claims(body)[0]


VALIDATION_HEADING = re.compile(r"^#{1,6}[ \t]*Validation[ \t]*$",
                                re.MULTILINE | re.IGNORECASE)
#: A checklist item. Indentation is allowed here, unlike an ownership line: a
#: nested checkbox is still a checkbox, and this pattern is used to *require*
#: items, so being generous about what counts cannot manufacture a pass — it
#: can only fail to notice one, and the fenced-block blanking is what stops a
#: quoted template from counting.
CHECKLIST_ITEM = re.compile(r"^[ \t]*[-*+][ \t]*\[(?P<state>[ xX])\]", re.MULTILINE)


def required_validation_items() -> int:
    """How many checklist items the template asks for. Discovered, not listed.

    AGENTS.md: "Discover, never list." The template in `format_claim_body` is
    the specification of what validation a task owes, so the count comes from
    it. Adding or removing an item there moves this gate with it.
    """
    template = format_claim_body(
        machine="m", agent="a", task="t", paths=["p"], coordinated=()
    )
    return len(CHECKLIST_ITEM.findall(prose(template)))


def validation_errors(body: str) -> List[str]:
    """Why a ready pull request's validation record is not one.

    ⚠ The gate used to be `re.search(r"^\\s*- \\[ \\]", body)` and nothing else,
    which asked only "are any boxes unticked?". **A body with no Validation
    section at all therefore passed both `check-pr` and `ship`** — a gate that
    checks only unticked boxes rewards deleting the boxes. The section and its
    items are now required, so removing them is the loud failure that ticking
    them dishonestly at least has to be written down for.

    What is deliberately *not* required is the item **text**. Nine of the
    fourteen pull requests merged on 2026-08-23 reworded template items while
    validating honestly ("`cargo test --profile ci --locked` — not run locally,
    and it cannot be affected: ..."), so matching text would refuse the
    fleet's real, correct practice. The count is what says the record exists.
    """
    text = prose(body)
    errors: List[str] = []
    heading = VALIDATION_HEADING.search(text)
    required = required_validation_items()
    if not heading:
        return [
            "ready PRs must carry a '## Validation' section listing every check "
            f"that was run; this body has none. The template writes {required} "
            "items — omitting them is not the same as passing them"
        ]
    rest = text[heading.end():]
    nxt = ANY_HEADING.search(rest)
    section = rest[: nxt.start()] if nxt else rest
    items = CHECKLIST_ITEM.findall(section)
    if len(items) < required:
        errors.append(
            f"the Validation section lists {len(items)} checklist item(s); the "
            f"template asks for {required}. Restore the missing item(s) and "
            "record the result, or say why one does not apply — do not delete it"
        )
    if any(state == " " for state in CHECKLIST_ITEM.findall(text)):
        errors.append(
            "ready PRs must complete every validation checkbox; run each listed "
            "check, then change its '- [ ]' to '- [x]' in this PR body"
        )
    return errors


MACHINE_REGISTRY = Path("docs/MACHINES.md")

#: Machine IDs the fleet used until 2026-12-11 that were built from a person's
#: name, each with the canonical ID of the same box ("" where the old ID fitted
#: more than one). A branch name is public and permanent, so the names
#: themselves are not written here or in the registry: an ID is recognised by
#: the first 16 hex digits of its SHA-256. `start` swaps a retired ID for its
#: canonical one, so a machine whose Git config or habit still says the old
#: name starts its next branch under the new one without anybody editing it.
RETIRED_MACHINE_IDS: Dict[str, str] = {
    "24598d75aec58659": "mbp-m5-max-128",
    "87f5319bf9258687": "mbp-m5-max-128",
    "a21a374a711221a1": "mbp-m5-max-128",
    "54fe37a4149faa37": "mbp-m5-max-128",
    "4d868d0f286a1ad7": "mbp-m4-max-128-1",
    "5764d4f0c4bade11": "mbp-m4-max-128-1",
    "f85ee87a55f42e75": "mbp-m4-max-128-1",
    "6148353970d0f626": "mbp-m5-pro-64",
    "f6803d96eeecb5d0": "mbp-m5-pro-64",
    "232184b2b1c52172": "m4-air",
    "c37ac8d9f8c9534a": "win-desktop",
    "76ee36dd17388977": "threadripper-9985",
    "6d1fd5100de944fa": "",
    "7d14d178e67efcb6": "",
    "6833fc952caf8727": "",
    "12841baab23eff49": "",
}


def retired_machine(machine: str) -> Optional[str]:
    """The canonical ID a retired one stands for, "" if it fitted several
    machines, None if `machine` was never retired."""
    return RETIRED_MACHINE_IDS.get(hashlib.sha256(machine.encode("utf-8")).hexdigest()[:16])


#: A branch stamped from here on may not carry a retired ID. `start` has
#: swapped a retired ID for its canonical one since 2026-12-11, so a branch
#: that still carries one was started by a launcher older than that: a
#: checkout nobody has updated, on a machine that will go on putting a
#: person's name into a public branch name with every task. `check-pr` runs
#: from `main`, which makes it the one place such a checkout can be told
#: (2026-12-13: a laptop's did exactly this, two days after the retirement).
#: Branches stamped earlier keep passing: they were started before every
#: checkout could have had the swap.
RETIRED_MACHINE_CUTOFF = "20261213T000000Z"


def retired_machine_error(branch: str) -> Optional[str]:
    """Why `branch` may not be merged, when it was started after the cutoff
    under a retired machine ID; None otherwise. The ID is not repeated: this
    is printed into a public log."""
    match = BRANCH_RE.fullmatch(branch)
    if not match or match.group("stamp") < RETIRED_MACHINE_CUTOFF:
        return None
    canonical = retired_machine(match.group("machine"))
    if canonical is None:
        return None
    use = f"'{canonical}'" if canonical else "this computer's ID from docs/MACHINES.md"
    return (
        "this branch was started under a machine ID that was retired on "
        "2026-12-11 because it was built from a person's name, and a branch "
        "name is public. The launcher that started it is out of date: update "
        "the checkout tasks are started from (git pull --ff-only origin main), "
        f"start the task again (the launcher then uses {use}), bring the "
        "commits over with git cherry-pick, and close this pull request. "
        "Do not rename this branch."
    )


def public_identifier(value: str) -> str:
    """`value` as a branch name may spell it.

    A branch name is public and permanent, and so is the pull request that
    records it. Swapping the retired machine IDs was not enough: a session
    that is named after the account it runs in passes an agent ID with a
    person's name in it, and 3 of the 51 pull requests opened in the first
    five hours after 2026-12-11 were recorded under one. The name is written
    with the stand-in `tools/impersonal.py` gives evidence, which is as long
    as what it replaces. An ID that names nobody is returned as it is.
    """
    import impersonal  # here, not at the top: only `start` names a branch

    return impersonal.rewritten(value.encode("utf-8")).decode("utf-8", "replace")


def machine_registry(path: Path = MACHINE_REGISTRY) -> Optional[Set[str]]:
    """Every machine ID `docs/MACHINES.md` knows, canonical or alias.

    The registry exists because one physical laptop introduced itself under
    four different branch IDs, which made the 2026-08-05 overwrite forensics
    needlessly hard. The parse is deliberately permissive — any backticked
    token that would be a valid branch machine ID counts, whether it sits in
    the canonical table, an alias column, or the unresolved list — because
    the registry is a ratchet toward stable names, not a gate. Returns None
    when the file is absent so callers can stay silent rather than nag every
    checkout that predates it.
    """
    try:
        text = path.read_text(encoding="utf-8")
    except OSError:
        return None
    return {
        token
        for token in re.findall(r"`([a-z0-9][a-z0-9-]{0,31})`", text)
        if ID_RE.fullmatch(token)
    }


def split_paths(raw: str) -> List[str]:
    return [clean_token(item) for item in raw.split(",") if clean_token(item)]


def split_coordination(raw: str) -> Set[int]:
    return {int(value) for value in re.findall(r"#(\d+)", raw)}


def valid_claim_pattern(pattern: str) -> bool:
    if not pattern or pattern in {"*", "**", ".", "./"}:
        return False
    if pattern.startswith(("/", "\\")):
        return False
    parts = pattern.replace("\\", "/").split("/")
    return ".." not in parts and all(parts)


def path_is_claimed(path: str, patterns: Iterable[str]) -> bool:
    normalized = path.replace("\\", "/")
    return any(fnmatch.fnmatchcase(normalized, pattern) for pattern in patterns)


def unclaimed_paths(files: Iterable[str], claims: Dict[str, str]) -> List[str]:
    """The changed files that no pattern of an ownership block covers.

    None at all for a block without patterns: that is a field left empty, which
    the check says in its own words.
    """
    patterns = split_paths(claims.get("paths", ""))
    return [name for name in files if patterns and not path_is_claimed(name, patterns)]


def claim_refusal(repo: Path, branch: str, tip: str,
                  trunk: str = f"origin/{DEFAULT_BRANCH}") -> str:
    """Why the check will refuse a push of `tip` to `branch` over its claimed
    paths, and what puts it right; empty when it will not, or cannot be told.

    ★ THE ONE THING THE REQUIRED CHECK REFUSES ON A DRAFT THAT AN AUTHOR MEETS
    EVERY DAY, and it was found out on a runner: 34 of the 50 newest commits
    whose `collaboration-policy` had failed by 2026-12-30 had a file nobody had
    claimed. Each cost a red check, a mail to the operator and a second run.
    `ship` asks the same thing (`ship_policy_errors`), but only at the end.

    The pre-push hook asks here (`tools/civvis_push_guard.py`) and refuses,
    where layout and a rule's record are only notes: unfinished work may go to
    its draft with those, and a draft is never let through with this one. The
    description is read from GitHub, so a claim made a moment ago counts.
    Nothing is asked when the push changes no file, which is every `start`,
    and nothing is refused when GitHub does not answer: the check still will.
    """
    def changed() -> List[str]:
        names = git(repo, "-c", "core.quotePath=false", "diff", "--name-only", "-M",
                    f"{trunk}...{tip}")
        return [name for name in names.splitlines() if name]

    files = changed()
    if not files:
        return ""
    pr = open_pull_request(repo, branch)
    if pr is None:
        return ""
    claims = parse_claims(str(pr.get("body") or ""))
    if not unclaimed_paths(files, claims):
        return ""
    # A `main` merged from anywhere but `origin` leaves this clone's copy of
    # it behind, and then the files of others look like this task's.
    run(("git", "-C", str(repo), "fetch", "--quiet", "origin", DEFAULT_BRANCH),
        check=False, timeout=CLAIM_READ_SECONDS)
    names = unclaimed_paths(changed(), claims)
    if not names:
        return ""
    shown = ", ".join(names[:12]) + (f" and {len(names) - 12} more" if len(names) > 12 else "")
    return (
        f"PR #{pr['number']} does not claim {shown}, and collaboration-policy refuses that "
        "on a draft too. Revert what is not part of this task. Claim the rest, then push again: "
        f"python3 tools/civvis_collab.py claim {' '.join(shlex.quote(name) for name in names[:12])}"
    )


#: The longest a push waits for GitHub to say what its pull request claims.
#: It answers in about half a second. After this the push goes on unasked.
CLAIM_READ_SECONDS = 15.0


def open_pull_request(repo: Path, branch: str) -> Optional[Dict[str, Any]]:
    """The number and description of this branch's one open pull request, for
    the pre-push hook; None when GitHub names none, several or nothing."""
    answer = run(
        ("gh", "pr", "list", "--repo", REPOSITORY, "--head", branch, "--state", "open",
         "--json", "number,body,isCrossRepository"),
        cwd=repo, check=False, timeout=CLAIM_READ_SECONDS,
    )
    if answer.returncode:
        return None
    rows = [row for row in json.loads(answer.stdout or "[]") if not row.get("isCrossRepository")]
    return rows[0] if len(rows) == 1 else None


def with_claimed_paths(body: str, paths: Sequence[str]) -> str:
    """`body` with `paths` added to the claim it makes, and nothing else of it
    changed. A path that a pattern already covers is not added again."""
    claims, _, has_heading = scan_claims(body)
    invalid = [path for path in paths if not valid_claim_pattern(path)]
    if invalid:
        raise CommandError("invalid claimed path patterns: " + ", ".join(invalid))
    held = split_paths(claims.get("paths", ""))
    if claims.get("paths", "").strip().lower() in PLACEHOLDERS | {"none"}:
        held = []
    wanted = list(held)
    for path in paths:
        if path not in wanted and not path_is_claimed(path, wanted):
            wanted.append(path)
    if wanted == held:
        return body
    # `prose` keeps the numbering, so a line found there is that line here.
    lines, readable = body.splitlines(), prose(body).splitlines()
    start = 0
    if has_heading:
        start = next(at for at, line in enumerate(readable) if OWNERSHIP_HEADING.fullmatch(line))
    label = FIELD_LABELS["paths"]
    for at in range(start, len(readable)):
        match = CLAIM_LINE.fullmatch(readable[at])
        if match and match.group("label").strip().lower() == label.lower():
            head = lines[at][: match.start("value")].rstrip()
            lines[at] = f"{head} " + ", ".join(f"`{path}`" for path in wanted)
            return "\n".join(lines) + ("\n" if body.endswith("\n") else "")
    raise CommandError(f"this pull request's description has no '- {label}:' line to add to")


def this_tasks_description(root: Path, command: str) -> Tuple[int, str]:
    """The number and description of this worktree's own open pull request."""
    branch = git(root, "symbolic-ref", "--quiet", "--short", "HEAD", check=False)
    if not BRANCH_RE.fullmatch(branch):
        raise CommandError(f"{command} must run from this task's conforming agent branch")
    pr = gh_json(("pr", "view", branch, "--repo", REPOSITORY, "--json", "number,body,state"),
                 cwd=root)
    if pr.get("state") != "OPEN":
        raise CommandError(f"PR #{pr.get('number')} is not open")
    return int(pr["number"]), str(pr.get("body") or "")


def claim_command(args: argparse.Namespace) -> int:
    """Add paths to what this task's pull request claims."""
    root = repo_root()
    number, body = this_tasks_description(root, "claim")
    claimed = with_claimed_paths(body, args.paths)
    if claimed == body:
        print(f"PR #{number} claims that already")
        return 0
    run(("gh", "pr", "edit", str(number), "--repo", REPOSITORY, "--body", claimed), cwd=root)
    print(f"PR #{number} now claims: {parse_claims(claimed)['paths']}")
    return 0


def with_replaced_work(body: str, names: Sequence[str]) -> str:
    """`body` saying `Supersedes: #N` for the work in `names` it does not name
    yet, above its `## Validation` or at its end, and nothing else changed."""
    wanted = []
    for name in names:
        match = REPLACED_WORK.fullmatch(name)
        if not match:
            raise CommandError(f"'{name}' is neither a pull request's number nor a commit")
        told = f"#{match.group('number')}" if match.group("number") else match.group("commit")
        # As `overwrite_guard.acknowledged` reads it: a number ends where it ends.
        if not re.search(re.escape(told) + r"\b", body) and told not in wanted:
            wanted.append(told)
    if not wanted:
        return body
    said = f"Supersedes: {', '.join(wanted)}"
    lines = body.splitlines()
    for at, line in enumerate(prose(body).splitlines()):
        if line.strip().lower() == "## validation":
            return "\n".join([*lines[:at], said, "", *lines[at:]]) + ("\n" if body.endswith("\n") else "")
    return f"{body.rstrip()}\n\n{said}\n".lstrip("\n")


#: What `supersedes` takes: a pull request, or a commit for work that had none.
REPLACED_WORK = re.compile(r"#?(?P<number>\d{1,6})|(?P<commit>[0-9a-f]{7,40})")


def supersedes_command(args: argparse.Namespace) -> int:
    """Say in this task's pull request whose recent work it replaces."""
    root = repo_root()
    number, body = this_tasks_description(root, "supersedes")
    told = with_replaced_work(body, args.work)
    if told == body:
        print(f"PR #{number} says that already")
        return 0
    run(("gh", "pr", "edit", str(number), "--repo", REPOSITORY, "--body", told), cwd=root)
    print(f"PR #{number} now says that it replaces {', '.join(args.work)}")
    return 0


def claim_patterns_overlap(left: str, right: str) -> bool:
    if left == right:
        return True
    left_prefix = left[:-3] if left.endswith("/**") else None
    right_prefix = right[:-3] if right.endswith("/**") else None
    if left_prefix and (right == left_prefix or right.startswith(left_prefix + "/")):
        return True
    if right_prefix and (left == right_prefix or left.startswith(right_prefix + "/")):
        return True
    return fnmatch.fnmatchcase(left, right) or fnmatch.fnmatchcase(right, left)


def claims_overlap(left: Iterable[str], right: Iterable[str]) -> bool:
    return any(claim_patterns_overlap(a, b) for a in left for b in right)


HUNK_RE = re.compile(r"^@@ -(?P<start>\d+)(?:,(?P<count>\d+))? \+")
# Git needs three lines of unchanged context to merge two edits cleanly, so two
# hunks that stop within this many lines of each other are treated as touching.
MERGE_CONTEXT_LINES = 3


def patch_base_ranges(patch: str) -> List[Tuple[int, int]]:
    """Return inclusive base-side line ranges touched by a unified diff.

    Only the pre-image (``-``) side matters: two branches conflict when they
    rewrite the same original lines. A pure insertion has count 0; it is
    recorded as a zero-width range at the insertion point so that two branches
    inserting at the same seam still register as touching.
    """
    ranges: List[Tuple[int, int]] = []
    for line in (patch or "").splitlines():
        match = HUNK_RE.match(line)
        if not match:
            continue
        start = int(match.group("start"))
        count = int(match.group("count") or 1)
        if count == 0:
            ranges.append((start, start))
        else:
            ranges.append((start, start + count - 1))
    return ranges


#: The file that pins the fingerprint of the shipped rules data, and what the
#: pinned value looks like on a line of its own.
#:
#: ★ EVERY CHANGE TO `data/` MOVES THAT ONE LINE, SO EVERY TWO OF THEM COLLIDED.
#: The fingerprint binds a rated game to the rules it was played under, and a
#: change to the data has to re-pin it and say above the assertion what moved.
#: Two open pull requests that both change the data therefore rewrite the same
#: line by construction, and the policy check refused the second for it: five
#: runs on four branches in the day to 2026-12-13, each answered by adding the
#: other's number to `Coordinated with:` and learning nothing. It is the story
#: of `SOURCE_CONTRACT_PIN` below over again, for data instead of source.
#:
#: The collision carries no decision. What each side adds is its own entry
#: and a value that `tools/rules_fingerprint.py` computes from the merged data
#: in a tenth of a second, and `ship` settles the merge itself
#: (`settled_rules_pin`). So a hunk that does nothing but re-pin is left out
#: of the ranges two pull requests are compared on. Anything else in the file,
#: and any re-pin that also rewrites an older entry, is compared as before.
RULES_PIN_FILE = "crates/civvis-rules/src/rules/tests.rs"
RULES_PIN_ASSERTED = "Rules::shipped().source_fingerprint(),"
RULES_PIN_VALUE = re.compile(r'"fnv1a64:[0-9a-f]{16}"')


def is_rules_pin_hunk(body: Sequence[str]) -> bool:
    """Whether one hunk of a patch only re-pins the rules fingerprint.

    It replaces the pinned value, adds comment lines (the entry that says
    what moved the data) and touches nothing else; and it is the pinned
    assertion it does that to, which the unchanged lines around it show.
    """
    removed = [line[1:].strip() for line in body if line.startswith("-")]
    added = [line[1:].strip() for line in body if line.startswith("+")]
    values = [line for line in added if RULES_PIN_VALUE.fullmatch(line)]
    return (
        len(removed) == 1
        and RULES_PIN_VALUE.fullmatch(removed[0]) is not None
        and len(values) == 1
        and all(line.startswith("//") for line in added if line not in values)
        and any(line[1:].strip() == RULES_PIN_ASSERTED for line in body if line.startswith(" "))
    )


def without_rules_pin_hunks(patch: str) -> str:
    """A patch of `RULES_PIN_FILE` less the hunks that only re-pin."""
    kept: List[str] = []
    hunk: List[str] = []

    def close() -> None:
        if hunk and not is_rules_pin_hunk(hunk[1:]):
            kept.extend(hunk)
        hunk.clear()

    for line in (patch or "").splitlines():
        if HUNK_RE.match(line):
            close()
            hunk.append(line)
        elif hunk:
            hunk.append(line)
        else:
            kept.append(line)
    close()
    return "\n".join(kept) if len(kept) != len((patch or "").splitlines()) else (patch or "")


#: A range that holds no line, which `ranges_touch` passes over. It is what a
#: patch that only re-pins is compared on: a list of no ranges at all already
#: means "could not be read" to `file_edits_collide`, and collides with
#: everything.
NO_LINES = (0, -1)


def file_base_ranges(path: str, patch: str) -> List[Tuple[int, int]]:
    """The base-side ranges of one file's patch that another's can collide with."""
    if path != RULES_PIN_FILE:
        return patch_base_ranges(patch)
    rest = without_rules_pin_hunks(patch)
    if rest == (patch or ""):
        return patch_base_ranges(patch)
    return patch_base_ranges(rest) or [NO_LINES]


def ranges_touch(
    left: Sequence[Tuple[int, int]],
    right: Sequence[Tuple[int, int]],
    *,
    context: int = MERGE_CONTEXT_LINES,
) -> bool:
    """Return whether any two line ranges overlap or sit within ``context``.

    A range that holds no line (`NO_LINES`) touches nothing.
    """
    for left_start, left_end in left:
        for right_start, right_end in right:
            if left_end < left_start or right_end < right_start:
                continue
            if left_start - context <= right_end and right_start - context <= left_end:
                return True
    return False


def file_edits_collide(
    mine: Optional[Sequence[Tuple[int, int]]],
    theirs: Optional[Sequence[Tuple[int, int]]],
) -> bool:
    """Return whether two PRs' edits to one file can actually conflict.

    ``None`` means the ranges could not be determined (binary file, or a diff
    GitHub truncated). Those fall back to whole-file collision so the policy
    stays conservative exactly where it cannot see detail.
    """
    if mine is None or theirs is None:
        return True
    if not mine or not theirs:
        return True
    return ranges_touch(mine, theirs)


def colliding_paths(
    mine: Dict[str, Optional[List[Tuple[int, int]]]],
    theirs: Dict[str, Optional[List[Tuple[int, int]]]],
) -> List[str]:
    """Return the shared paths whose edits actually touch the same lines."""
    return sorted(
        path
        for path in set(mine) & set(theirs)
        if file_edits_collide(mine[path], theirs[path])
    )


#: The anchor pin, exempted from collision reporting when a PR edits nothing
#: else in its file.
#:
#: ⚠ THIS EXEMPTION IS A WORKAROUND FOR A PROBLEM THAT NO LONGER EXISTS, KEPT
#: NARROW ON PURPOSE. It was built for `ADVANCED_V1_SOURCE_CONTRACT_FNV`, a
#: hash over every byte of `src/ai.rs` and `src/ai/advanced.rs`: any two PRs
#: touching either file collided on that one line by construction, every merge
#: invalidated the value on every other open PR, and the resulting "coordinate
#: with #N" bookkeeping never converged because the colliding set changed on
#: every merge. On 2026-08-03, 18 of the 41 commits that reached `main` touched
#: it; over the thirty days to 2026-08-17, 248 of ~1,669.
#:
#: #1841 removed the cause. `ANCHOR_BEHAVIOUR_FNV` pins what `advanced_v1`
#: DOES — its decision stream over five profiles — so an ordinary change to
#: either AI file moves nothing, and this line is expected to change only when
#: the Elo protocol does. The exemption stays because that rare edit still
#: collides for the same meaningless reason, and because a gate that has to be
#: re-added under pressure is a gate that is not there. It should now almost
#: never fire; if it starts firing often again, something has reintroduced a
#: pin that moves on every edit.
SOURCE_CONTRACT_PIN = "ANCHOR_BEHAVIOUR_FNV"
SOURCE_CONTRACT_FILE = "src/main.rs"


def is_pin_only_edit(added: Sequence[str]) -> bool:
    """True when every added line is the contract pin or its doc paragraph."""
    meaningful = [line for line in added if line.strip()]
    if not meaningful:
        return False
    saw_pin = False
    for line in meaningful:
        stripped = line.strip()
        if SOURCE_CONTRACT_PIN in stripped:
            saw_pin = True
            continue
        if stripped.startswith("///") or stripped.startswith("#[cfg(test)]"):
            continue
        return False
    return saw_pin


def drop_pin_only_collisions(
    collisions: Sequence[str],
    added_lines: Optional[Dict[str, Sequence[str]]],
) -> List[str]:
    """Remove the source-contract pin from a collision list. See SOURCE_CONTRACT_PIN."""
    if not added_lines:
        return list(collisions)
    return [
        path
        for path in collisions
        if not (
            path == SOURCE_CONTRACT_FILE
            and is_pin_only_edit(added_lines.get(path) or [])
        )
    ]


def drop_rebuilt_by_ship(collisions: Sequence[str]) -> List[str]:
    """Remove the documents `ship` rebuilds by itself from a collision list.

    A document in `REGENERATED_ON_MERGE` is written by a tool from sources in
    the tree. When two pull requests change its same lines, the one that
    merges second meets a conflict there, and `settle_merge_conflict` settles
    it by running the tool on the merged sources: no author decides anything.
    The same-lines refusal still asked for a note in the other pull request
    and its number in this body first. On 2026-12-26 one ship of a new rule
    left that note on four pull requests in a minute, each saying "Nothing to
    do by hand: `ship` regenerates it", because every change that adds a rule
    adds a row to the same short table of `docs/GENE_RANKING_EVIDENCE.md`.

    Only those documents. What a generator reads (`docs/gene_ledger.json`,
    the registry) is a source, a conflict there is the author's, and it is
    compared as before; so is a set of names (`MERGED_AS_NAME_SETS`), where
    two changes to which rules are armed are worth each other's notice. And a
    pull request that collides in such a document and in a source besides is
    still refused, for the source.
    """
    return [path for path in collisions if path not in REGENERATED_ON_MERGE]


def as_range_map(
    files: Iterable[str],
    ranges: Optional[Dict[str, Optional[List[Tuple[int, int]]]]],
) -> Dict[str, Optional[List[Tuple[int, int]]]]:
    """Pair every changed path with its line ranges, or ``None`` when unknown."""
    known = ranges or {}
    return {path: known.get(path) for path in files}


#: Branches started before this are not asked (`description_names_error`): their
#: descriptions were written before the rule and have been gone over once.
DESCRIPTION_NAMES_CUTOFF = "20261213T000000Z"


def description_names_error(branch: str, title: str, body: str) -> Optional[str]:
    """What to tell a pull request whose title or description names a person,
    a computer called after one, a personal mailbox, an address that carries
    the owner's name or a home directory: the same things the check on
    tracked files refuses (`tools/test_no_personal_information.py`).

    A description is as public as a file, and what it said stays readable in
    its edit history, which nobody but the account's owner can remove. On
    2026-12-13 a description written by hand carried a `Computer` line with
    the computer's own name, which is built from its owner's; the check on
    the branch (`retired_machine_error`) had nothing to say, because the
    branch was started correctly.

    The answer says WHERE (the title, or a line by its number and its label)
    and what kind of thing, never the words themselves: this lands in a
    public log.
    """
    match = BRANCH_RE.fullmatch(branch)
    if not match or match.group("stamp") < DESCRIPTION_NAMES_CUTOFF:
        return None
    import test_no_personal_information as rules  # here: only the check on a pull request asks

    def kinds(text: str) -> Set[str]:
        return {kind for _, kind in rules.findings(text.encode("utf-8", "replace"))}

    places: List[str] = []
    found: Set[str] = set(kinds(title))
    if found:
        places.append("the title")
    for number, line in enumerate(body.splitlines(), 1):
        here = kinds(line)
        if not here:
            continue
        found |= here
        label = line.split(":", 1)[0].lstrip("-* ").strip() if ":" in line else ""
        told = f" (`{label}`)" if label and len(label) <= 40 and not kinds(label) else ""
        places.append(f"description line {number}{told}")
    if not places:
        return None
    shown = ", ".join(places[:6]) + (f" and {len(places) - 6} more" if len(places) > 6 else "")
    return (
        f"this pull request names somebody in {shown}: {', '.join(sorted(found))}. A description is public, and what it "
        "said stays readable in its edit history. Edit it (the check then runs again by itself): where a computer is meant "
        f"write its machine ID from docs/MACHINES.md (this branch's is `{match.group('machine')}`), where a person is meant "
        "write `the operator`, write `~` for a home directory, and `#123` for a pull request or an issue instead of its address."
    )


def validate_pr(
    pr: Dict[str, Any],
    *,
    files: Sequence[str],
    commit_subjects: Sequence[str],
    other_files: Optional[Dict[int, Set[str]]] = None,
    ranges: Optional[Dict[str, Optional[List[Tuple[int, int]]]]] = None,
    other_ranges: Optional[Dict[int, Dict[str, Optional[List[Tuple[int, int]]]]]] = None,
    other_coordination: Optional[Dict[int, Set[int]]] = None,
    advisories: Optional[List[str]] = None,
    added_lines: Optional[Dict[str, Sequence[str]]] = None,
) -> List[str]:
    number = int(pr.get("number", 0))
    branch = str(pr.get("headRefName") or pr.get("head", {}).get("ref") or "")
    body = str(pr.get("body") or "")
    draft = bool(pr.get("isDraft", pr.get("draft", False)))
    errors: List[str] = []

    branch_match = BRANCH_RE.fullmatch(branch)
    if not branch_match:
        errors.append(
            "head branch must match "
            "agent/<machine>/<agent>/<task>-<YYYYMMDDTHHMMSSZ>-<nonce>; "
            "do not rename this branch, start a new task with: "
            "python3 tools/civvis_collab.py start <task-slug> --path <path>"
        )
    retired = retired_machine_error(branch)
    if retired:
        errors.append(retired)
    else:
        named = description_names_error(branch, str(pr.get("title") or ""), body)
        if named:
            errors.append(named)

    claims, shadowed, has_ownership_heading = scan_claims(body)
    notes = advisories if advisories is not None else []
    if not has_ownership_heading:
        notes.append(
            "this body has no '## Ownership claim' heading, so the whole body "
            "was scanned for the claim. Add the heading: it is what stops an "
            "example block elsewhere in the body from being read as the claim"
        )
    for label in shadowed:
        notes.append(
            f"a later line also says '{label}:' with a different value and was "
            "ignored — the first one in the ownership block is the claim. If "
            "the later line is the real one, move it into the block"
        )
    for key, label in FIELD_LABELS.items():
        value = claims.get(key, "").strip().lower()
        if key == "readme":
            # The launcher's generic "operator request" covers no README edits.
            if "README.md" in files and (
                not has_ownership_heading or value in PLACEHOLDERS | {"none", "operator request"}
            ):
                errors.append(
                    "Leave the root README.md unchanged unless the owner explicitly requested "
                    "this edit. Record the specific request under '## Ownership claim' on a "
                    f"'- {label}:' line."
                )
        elif value in PLACEHOLDERS:
            errors.append(f"PR body field '{label}' must be filled")

    if branch_match:
        if claims.get("machine") != branch_match.group("machine"):
            errors.append("Machine ID must match the branch machine component")
        if claims.get("agent") != branch_match.group("agent"):
            errors.append("Agent/session ID must match the branch agent component")

    patterns = split_paths(claims.get("paths", ""))
    invalid = [pattern for pattern in patterns if not valid_claim_pattern(pattern)]
    if invalid:
        errors.append("invalid claimed path patterns: " + ", ".join(invalid))
    for changed in unclaimed_paths(files, claims):
        errors.append(
            f"changed path is not claimed: {changed}; either revert it or add "
            f"`{changed}` to the 'Claimed paths:' line of this PR body"
        )

    for subject in commit_subjects:
        if subject.lower().startswith("autosync:"):
            errors.append(f"mutating autosync commit is forbidden: {subject}")

    errors.extend(unevidenced_effect_sizes(added_lines or {}))
    notes.extend(missing_live_game_citation(files, body, added_lines or {}))

    coordinated = split_coordination(claims.get("coordinated", ""))
    mine = as_range_map(files, ranges)
    for other_number in sorted({*(other_files or {}), *(other_ranges or {})}):
        if other_ranges and other_number in other_ranges:
            theirs = other_ranges[other_number]
        else:
            theirs = {path: None for path in (other_files or {}).get(other_number, ())}
        shared = sorted(set(mine) & set(theirs))
        if not shared:
            continue
        on_the_same_lines = drop_pin_only_collisions(
            colliding_paths(mine, theirs), added_lines
        )
        collisions = drop_rebuilt_by_ship(on_the_same_lines)
        if not collisions and on_the_same_lines:
            # See `drop_rebuilt_by_ship`: there is nothing for two authors to
            # agree on in a document neither of them writes.
            notes.append(
                f"PR #{other_number} edits the same lines of "
                f"{', '.join(on_the_same_lines[:5])}, which `ship` rebuilds from "
                "the merged sources for whichever merges second, no action needed"
            )
            continue
        if not collisions:
            # Same file, disjoint regions. Git merges this cleanly, so it is
            # information for the author, never a gate.
            notes.append(
                f"PR #{other_number} edits the same file(s) in different places, "
                f"no action needed: {', '.join(shared[:5])}"
            )
            continue
        preview = ", ".join(collisions[:5])
        detail = (
            f"edits collide with PR #{other_number} on the same lines of {preview}"
        )
        if other_number in coordinated:
            # ⚠ This `continue` is the escape that makes the overlap error
            # optional: one number on one line, no reason and no agreement from
            # the other side, silences a refusal that exists to stop two
            # writers rewriting the same lines. It stays a pass, because the
            # agreement AGENTS.md asks for is made *in the older PR* — often as
            # a comment — and requiring the other body to name this PR would
            # refuse honest work: on 2026-08-23, ready #2337 collided with open
            # #2326 on `docs/ROADMAP.md` and `tools/conflict_hotspots.py`, said
            # `Coordinated with: #2326`, and #2326's body said `none`.
            #
            # What it no longer is, is silent. An unreciprocated claim is now
            # recorded on the run, so "I said we coordinated" leaves a trace
            # somebody can check rather than looking exactly like agreement.
            if number not in (other_coordination or {}).get(other_number, set()):
                notes.append(
                    f"{detail} — silenced by 'Coordinated with: #{other_number}' "
                    f"in this body alone; PR #{other_number} does not name PR "
                    f"#{number} back. Coordination is agreed in the older PR, so "
                    "make sure that agreement exists there"
                )
            continue
        # A newly started task records its existing neighbours automatically.
        # Its older neighbour cannot have known that future PR number when it
        # first became ready, so accept that explicit reverse declaration too.
        # This keeps a harmless CI re-run or main refresh from blocking the
        # older PR solely because its body predates the newer task.
        if number in (other_coordination or {}).get(other_number, set()):
            notes.append(
                f"{detail} — PR #{other_number} already declares coordination "
                f"with PR #{number}"
            )
            continue
        if draft:
            notes.append(
                f"{detail} — resolve before marking ready, or add '#{other_number}' "
                "to 'Coordinated with:' in this PR body"
            )
        else:
            errors.append(
                f"{detail}; coordinate in the older PR, then add '#{other_number}' "
                "to the 'Coordinated with:' line of this PR body"
            )

    if not draft:
        errors.extend(validation_errors(body))

    return errors


def compare_status_is_current(status: str) -> bool:
    """Return whether a PR head contains the current base branch tip."""
    return status in {"ahead", "identical"}


# How many commits behind main a ready PR may be before staleness stops being
# advice and becomes a refusal. At this repository's velocity 150 commits is
# under a day; at any velocity, 150 unseen changes is 150 chances for the
# merge to be a combination no CI run has tested.
STALE_BASE_LIMIT = 150


def base_staleness(status: str, behind_by: int) -> Optional[Tuple[str, str]]:
    """Classify how far a ready PR trails its base: None, advisory, or error.

    An honest account of what enforces freshness here, because a previous
    comment got it wrong and the wrongness propagated into design decisions:
    branch protection runs with `strict=false` — deliberately, since at
    hundreds of merges a day requiring every branch to contain the current
    tip would re-queue every open PR after every merge — so GitHub refuses
    nothing on staleness, and the real mitigations are `ship` re-merging main
    before ready and this check. Mild staleness therefore stays an advisory:
    main moves again during CI and a red X the author cannot durably clear
    teaches people to ignore red. Severe staleness is different. A branch
    hundreds of commits behind merges as a tree nobody's CI has seen, which
    is one of the doors the 2026-08-05 cross-machine overwrites walked
    through. The refusal is durably fixable, unlike strict mode: one
    `git merge origin/main` resets the distance to zero, and main advancing
    during CI cannot re-cross a STALE_BASE_LIMIT-commit threshold.
    """
    if compare_status_is_current(status):
        return None
    if behind_by >= STALE_BASE_LIMIT:
        return (
            "error",
            f"this branch is {behind_by} commits behind main — far past the "
            f"{STALE_BASE_LIMIT}-commit limit at which a merge becomes a "
            "combination no CI run has tested. Run: git fetch origin main && "
            "git merge origin/main, resolve, revalidate, push",
        )
    return (
        "advisory",
        f"main advanced while this PR was open ({behind_by} commits). "
        "Nothing enforces freshness below the "
        f"{STALE_BASE_LIMIT}-commit limit — merging main before ship is on "
        "the author. Run: git fetch origin main && git merge origin/main",
    )


def comparison_or_reason(fetch) -> Tuple[Optional[Dict[str, Any]], str]:
    """Run one compare request. ``(comparison, "")`` or ``(None, why not)``.

    ⚠⚠⚠ AN ADVISORY THAT CANNOT RUN MUST NOT BLOCK A MERGE, AND FOR ONE
    AFTERNOON THIS ONE BLOCKED EVERY MERGE IN THE REPOSITORY.
    `/repos/.../compare/A...B` began returning 404 for this repository on
    2026-08-17 — for a PR head one commit ahead of `main`, and for two
    adjacent commits *on* `main`, while `/commits/<sha>` resolved both SHAs
    fine. Whatever the cause, it is not something a branch can fix. The call
    was unguarded in all three of its call sites, so the exception escaped
    `check_pr_action`, `collaboration-policy` exited 1, and a required check
    nobody could turn green stopped the fleet.

    The staleness check this feeds is deliberately advisory below
    `STALE_BASE_LIMIT` (see `base_staleness`), which makes the failure mode
    doubly wrong: an *unmeasurable* distance was reported as a *violation*,
    and the one distance that is a real refusal — 150+ commits behind — is
    precisely the one this function cannot confirm when it returns `None`.
    So the callers degrade to the advisory, never to the error: "could not
    measure" is not "measured as bad", and the remedy is the same one
    ordinary staleness asks for.

    A body without ``status`` is treated as no answer for the same reason —
    ``base_staleness("")`` would silently read as "not current" and invent a
    verdict out of a malformed response.
    """
    try:
        comparison = fetch()
    except CommandError as exc:
        return None, str(exc)
    if not isinstance(comparison, dict) or not comparison.get("status"):
        return None, "GitHub returned a comparison with no status"
    return comparison, ""


UNMEASURED_BASE_ADVISORY = (
    "could not measure how far this branch trails main ({reason}). Treating "
    "it as ordinary staleness rather than a violation: a check that cannot "
    "run must not block a merge. Merging main before ship is on the author — "
    "run: git fetch origin main && git merge origin/main"
)


def github_json(path: str, token: str) -> Any:
    url = f"https://api.github.com{path}"
    request = urllib.request.Request(
        url,
        headers={
            "Accept": "application/vnd.github+json",
            "Authorization": f"Bearer {token}",
            "User-Agent": "civvis-collaboration-policy",
            "X-GitHub-Api-Version": "2022-11-28",
        },
    )
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            return json.load(response)
    except urllib.error.HTTPError as exc:
        detail = exc.read().decode("utf-8", "replace")
        raise CommandError(f"GitHub API {path} failed ({exc.code}): {detail}") from exc


#: The most pages of a hundred rows `github_pages` reads of one list. The
#: files of a pull request stop at 3,000 on GitHub's side, which is thirty.
GITHUB_PAGES = 30


def github_pages(path: str, token: str) -> List[Any]:
    """Every row of a list GitHub returns a page at a time.

    ★ ONE PAGE WAS READ, AND A LIST LONGER THAN ONE PAGE WAS CUT THERE WITHOUT
    A WORD. The files of a pull request and the open pull requests were each
    asked for with `per_page=100` and nothing after it. So the 101st file a
    pull request changed was never held to its claim, and the 101st open pull
    request was never compared with this one. Neither has happened yet (the
    largest of the last 300 merged pull requests changed fewer than a hundred
    files; 64 were open when this was written), which is the only reason the
    ownership check has been complete.
    """
    joiner = "&" if "?" in path else "?"
    rows: List[Any] = []
    for page in range(1, GITHUB_PAGES + 1):
        batch = github_json(f"{path}{joiner}per_page=100&page={page}", token) or []
        rows.extend(batch)
        if len(batch) < 100:
            break
    return rows


def pr_file_rows(repository: str, number: int, token: str) -> List[Dict[str, Any]]:
    """What GitHub says of every file the PR changes: its name and its patch."""
    return github_pages(f"/repos/{repository}/pulls/{number}/files", token)


def pr_files(repository: str, number: int, token: str) -> List[str]:
    return [str(row["filename"]) for row in pr_file_rows(repository, number, token)]


def file_ranges_of(
    rows: Iterable[Dict[str, Any]]
) -> Dict[str, Optional[List[Tuple[int, int]]]]:
    """Map every changed path to the base-side line ranges its patch rewrites.

    A path maps to ``None`` when GitHub does not return a patch (binary content
    or a diff too large to inline); callers must treat that as whole-file.
    """
    ranges: Dict[str, Optional[List[Tuple[int, int]]]] = {}
    for row in rows:
        patch = row.get("patch")
        name = str(row["filename"])
        ranges[name] = file_base_ranges(name, str(patch)) if patch else None
    return ranges


def pr_file_ranges(
    repository: str, number: int, token: str
) -> Dict[str, Optional[List[Tuple[int, int]]]]:
    """`file_ranges_of` the files the PR changes."""
    return file_ranges_of(pr_file_rows(repository, number, token))


#: How many requests are in flight at once while the policy check reads what
#: the other open pull requests change.
OTHER_PR_REQUESTS_AT_ONCE = 8


def other_pr_file_rows(
    repository: str, numbers: Sequence[int], token: str
) -> Dict[int, List[Dict[str, Any]]]:
    """`pr_file_rows` of each of these pull requests, asked for side by side.

    ★ THIS WAS MOST OF THE POLICY CHECK'S OWN TIME. To find the pull requests
    that share a path with this one, the check read the files of every open
    pull request, one request after another: 64 of them on 2026-12-13, about
    a third of a second each, and then a second identical request for each
    one that did share a path, to read the same answer's patches. That step
    took a median 24 seconds over 25 runs, on a check every `ship` waits for
    (the whole job was 112).

    Every answer is still read; they are only not waited for in turn, and a
    pull request's one answer now serves for both its names and its patches.
    A request that fails raises here as it did in the loop, and the check
    fails with GitHub's own words.
    """
    with concurrent.futures.ThreadPoolExecutor(
        max_workers=OTHER_PR_REQUESTS_AT_ONCE
    ) as pool:
        rows = pool.map(lambda number: pr_file_rows(repository, number, token), numbers)
        return dict(zip(numbers, rows))


#: The paths every open pull request changes, a hundred pull requests at a
#: time. One of these costs one point of the token's GraphQL allowance.
OPEN_PR_PATHS_QUERY = """
query($owner: String!, $name: String!, $after: String) {
  repository(owner: $owner, name: $name) {
    pullRequests(states: OPEN, first: 100, after: $after) {
      totalCount
      pageInfo { hasNextPage endCursor }
      nodes {
        number isCrossRepository isDraft title body
        files(first: 100) { totalCount nodes { path } }
      }
    }
  }
}
"""


def github_graphql(query: str, variables: Dict[str, Any], token: str) -> Any:
    """The `data` of one GraphQL answer. An answer that reports an error, or
    that never came, raises `CommandError`."""
    request = urllib.request.Request(
        "https://api.github.com/graphql",
        data=json.dumps({"query": query, "variables": variables}).encode("utf-8"),
        headers={
            "Authorization": f"Bearer {token}",
            "Content-Type": "application/json",
            "User-Agent": "civvis-collaboration-policy",
        },
    )
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            answer = json.load(response)
    except (OSError, ValueError) as exc:
        raise CommandError(f"GitHub GraphQL failed: {exc}") from exc
    if not isinstance(answer, dict) or answer.get("errors") or not answer.get("data"):
        raise CommandError(f"GitHub GraphQL failed: {str(answer)[:300]}")
    return answer["data"]


def open_pr_index(
    repository: str, token: str
) -> Tuple[Optional[List[Dict[str, Any]]], Dict[int, Set[str]]]:
    """The open list and each complete set of paths from the same pages.

    The ownership check needs the title and draft state for experiments,
    the repository relationship for forks, and the body for coordination.
    Asking REST for that list as well cost two requests per check with 163
    open pull requests. Use it only if the GraphQL list is incomplete.
    A missing or truncated set of paths still means reading that PR in full.
    """
    owner, name = repository.split("/", 1)
    entries: Dict[int, Dict[str, Any]] = {}
    paths: Dict[int, Set[str]] = {}
    complete = True
    after = total = None
    for _ in range(GITHUB_PAGES):
        data = github_graphql(
            OPEN_PR_PATHS_QUERY, {"owner": owner, "name": name, "after": after}, token
        )
        try:
            page = data["repository"]["pullRequests"]
            count = page.get("totalCount")
            if type(count) is not int or (total is not None and total != count):
                complete = False
            total = count
            for node in page["nodes"]:
                number = node["number"]
                if type(number) is not int or number <= 0:
                    raise CommandError("GitHub GraphQL gave an invalid pull request number")
                if number in entries:
                    complete = False
                    paths.pop(number, None)
                    continue
                entries[number] = node
                if (type(node.get("isCrossRepository")) is not bool or type(node.get("isDraft")) is not bool
                        or not isinstance(node.get("title"), str) or not isinstance(node.get("body"), str)):
                    complete = False
                files = node.get("files")
                if (files and type(files.get("totalCount")) is int
                        and isinstance(files.get("nodes"), list) and files["totalCount"] == len(files["nodes"])):
                    names = {row["path"] for row in files["nodes"]}
                    if len(names) == len(files["nodes"]) and all(isinstance(p, str) and p for p in names):
                        paths[number] = names
            info = page["pageInfo"]
            if info["hasNextPage"] is False:
                return (list(entries.values()) if complete and len(entries) == total else None), paths
            if info["hasNextPage"] is not True or not info.get("endCursor") or info["endCursor"] == after:
                break
            after = info["endCursor"]
        except (AttributeError, KeyError, TypeError) as exc:
            raise CommandError(f"GitHub GraphQL gave an unreadable answer: {exc!r}") from exc
    return None, paths


def patch_added_lines(patch: str) -> List[str]:
    """The added-side content of a unified diff, without the '+' marker.

    `+++ b/path` is a header, not an addition; it is the only '+'-prefixed line
    that must not be treated as content.
    """
    return [
        line[1:]
        for line in patch.splitlines()
        if line.startswith("+") and not line.startswith("+++")
    ]


def added_lines_of(rows: Iterable[Dict[str, Any]]) -> Dict[str, List[str]]:
    """Map every changed path to the lines this PR adds to it.

    A path with no inlined patch (binary, or a diff too large) maps to an empty
    list: the effect-size gate can only judge text it can see, and silently
    passing an unreadable diff is the correct failure direction for a lint.
    """
    added: Dict[str, List[str]] = {}
    for row in rows:
        patch = row.get("patch")
        added[str(row["filename"])] = patch_added_lines(str(patch)) if patch else []
    return added


def commit_subjects_of(commits: Iterable[Dict[str, Any]]) -> List[str]:
    return [str(row["commit"]["message"]).splitlines()[0] for row in commits]


EMPTY_CLAIM_QUERY = """
query($owner: String!, $name: String!, $number: Int!) {
  repository(owner: $owner, name: $name) {
    pullRequest(number: $number) {
      headRefOid isDraft changedFiles
      commits(first: 1) {
        totalCount
        nodes {
          commit {
            oid message
            author { name email user { login id: databaseId } }
            committer { name email user { login id: databaseId } }
          }
        }
      }
    }
  }
}
"""


def empty_claim_commit(
    repository: str, current: Dict[str, Any], token: str
) -> Optional[Dict[str, Any]]:
    """Read a single empty draft commit and its credits in one request.

    The first commit from `start` changes no files. Both REST reads still
    use the installation's quota, even for an empty file list. Only take
    this path when the event and the live pull request agree on that head,
    its size and its empty diff. Otherwise use the ordinary paged reads.
    """
    head = (current.get("head") or {}).get("sha")
    if not (head and current.get("draft") is True and current.get("commits") == 1
            and current.get("changed_files") == 0):
        return None
    owner, name = repository.split("/", 1)
    try:
        data = github_graphql(
            EMPTY_CLAIM_QUERY,
            {"owner": owner, "name": name, "number": current["number"]},
            token,
        )
        pull = data["repository"]["pullRequest"]
        if (pull["headRefOid"] != head or pull["isDraft"] is not True
                or pull["changedFiles"] != 0 or pull["commits"]["totalCount"] != 1):
            return None
        (node,) = pull["commits"]["nodes"]
        commit = node["commit"]
        if commit["oid"] != head or not commit["message"]:
            return None
        # Match pr_commits. Keep both the raw address and the account it
        # resolves to. A null user is an uncredited address, still checked.
        row = {"sha": head, "commit": commit}
        for role in ("author", "committer"):
            person = commit[role]
            if not person["email"] or not person["name"]:
                return None
            if person["user"] is not None and not person["user"]["login"]:
                return None
            row[role] = person["user"]
        return row
    except (CommandError, KeyError, TypeError, ValueError):
        return None


def compared_pr_commits(
    current: Dict[str, Any], comparison: Optional[Dict[str, Any]]
) -> Optional[List[Dict[str, Any]]]:
    """Reuse a complete comparison of the event's base and head for credit checks.

    A ready PR already asks for this comparison to measure staleness. Its
    commits are the same REST records as the separate, rate-limited read
    that failed on #10974. Fall back to the paged list on any uncertainty.
    """
    count = current.get("commits")
    if not comparison or comparison.get("status") not in ("ahead", "diverged"):
        return None
    if type(count) is not int or not 1 <= count < 250:
        return None
    try:
        rows = comparison["commits"]
        if (comparison["base_commit"]["sha"] != current["base"]["sha"]
                or comparison["total_commits"] != count or comparison["ahead_by"] != count
                or not isinstance(rows, list) or len(rows) != count
                or rows[-1]["sha"] != current["head"]["sha"]
                or len({row["sha"] for row in rows}) != count):
            return None
        for row in rows:
            if not row["sha"] or not row["commit"]["message"]:
                return None
            for role in ("author", "committer"):
                person = row["commit"][role]
                if not person["name"] or not person["email"]:
                    return None
                # Keep an unlinked account. identity_errors must see it.
                if row[role] is not None and not row[role]["login"]:
                    return None
        return rows
    except (KeyError, TypeError):
        return None


def compared_pr_files(
    current: Dict[str, Any], comparison: Dict[str, Any]
) -> Optional[List[Dict[str, Any]]]:
    """Reuse patches only for a checked commit list based directly on the event's base."""
    # GitHub's first comparison page stops at 300 files. Require a complete
    # text diff for every path, with totals matching the pull request event.
    count = current.get("changed_files")
    if (type(count) is not int or not 1 <= count < 300
            or comparison.get("status") != "ahead" or comparison.get("behind_by") != 0):
        return None
    try:
        rows = comparison["files"]
        if (comparison["merge_base_commit"]["sha"] != current["base"]["sha"]
                or not isinstance(rows, list) or len(rows) != count
                or len({row["filename"] for row in rows}) != count):
            return None
        if type(current["additions"]) is not int or type(current["deletions"]) is not int:
            return None
        added = removed = 0
        for row in rows:
            patch = row["patch"]
            if (not isinstance(row["filename"], str) or not row["filename"]
                    or row["status"] not in ("added", "modified", "removed")
                    or not isinstance(patch, str) or not patch.startswith("@@ ")):
                return None
            plus, minus = patch.count("\n+"), patch.count("\n-")
            if (any(type(row[k]) is not int for k in ("additions", "deletions", "changes"))
                    or plus != row["additions"] or minus != row["deletions"]
                    or plus + minus != row["changes"] or plus + minus == 0):
                return None
            added += plus
            removed += minus
        if added != current["additions"] or removed != current["deletions"]:
            return None
        return rows
    except (KeyError, TypeError):
        return None


def pr_commits(repository: str, number: int, token: str) -> List[Dict[str, Any]]:
    """Every commit GitHub lists for the PR (the endpoint stops at 250)."""
    rows: List[Dict[str, Any]] = []
    for page in range(1, 4):
        batch = github_json(
            f"/repos/{repository}/pulls/{number}/commits?per_page=100&page={page}",
            token,
        )
        rows.extend(batch or [])
        if len(batch or []) < 100:
            break
    return rows


# A PR that models or drives a live-game interaction quotes what it is
# modelled on (AGENTS.md, "A claim is not a check"). Two things make a PR one
# of those: a path under the control mod, or added lines in `src/game.rs`
# that touch the deal, diplomacy, barbarian or religion code. Two things count
# as a citation: a shipped script path or line under the app bundle, or a
# gameplay-database table. This is a notice on every run and a block on none:
# the rule is new, the detector is a heuristic, and a false refusal on a
# fidelity PR would cost more than a missed reminder.
LIVE_GAME_PATH_PREFIX = "tools/civ6_control/mod/"
LIVE_GAME_CODE = re.compile(
    r"(?<![a-z])(deal|diplom|barbarian|religio|pressure|condemn|heresy|inquisit|missionar|apostle)",
    re.IGNORECASE,
)
LIVE_GAME_CITATION = re.compile(
    r"Civ6\.app|\.lua:\d+|GameplayDB\.|DebugGameplay\.sqlite|(?:Base|DLC)/[A-Za-z0-9_./-]+\.(?:lua|xml)",
)
LIVE_GAME_CITATION_NOTICE = (
    "this PR {why} and its body quotes no shipped source: cite the script "
    "line (`Base/Assets/UI/File.lua:123`) or the gameplay-database table "
    "(`GameplayDB.Table`) the change is modelled on. `python3 "
    "tools/civ6_scripts.py grep <regex>` finds it on a machine with the game. "
    "A notice, not a block — see AGENTS.md, \"A claim is not a check\"."
)


def models_a_live_game_interaction(
    files: Sequence[str], added_lines: Dict[str, Sequence[str]]
) -> Optional[str]:
    """Why this PR is one that should quote its source, or None."""
    mod = [path for path in files if path.startswith(LIVE_GAME_PATH_PREFIX)]
    if mod:
        return f"touches the control mod ({mod[0]})"
    for line in added_lines.get("src/game.rs", ()):
        if LIVE_GAME_CODE.search(line):
            return "adds to the deal/diplomacy/barbarian/religion code in src/game.rs"
    return None


def missing_live_game_citation(
    files: Sequence[str], body: str, added_lines: Dict[str, Sequence[str]]
) -> List[str]:
    why = models_a_live_game_interaction(files, added_lines)
    if why is None or LIVE_GAME_CITATION.search(body):
        return []
    return [LIVE_GAME_CITATION_NOTICE.format(why=why)]


#: What is said of a pull request from a copy of the repository that is not
#: ours, where one of ours would be checked or shipped.
FROM_OUTSIDE = (
    "this pull request comes from outside the project, which takes no code from outside now "
    "(CONTRIBUTING.md). It is the owner's to decide: no agent ships it, runs it or copies from it "
    "(AGENTS.md, \"What comes from outside\")"
)


def from_outside(pr: Dict[str, Any]) -> bool:
    """Whether a pull request's branch is in somebody else's copy of the
    repository, by either of GitHub's two ways to say so.

    The two ends are compared with each other and not with `REPOSITORY`, so
    that a renamed repository does not make strangers of us all. A copy that
    was deleted since reads as no repository at all, and is still not ours.
    """
    if "isCrossRepository" in pr:
        return bool(pr["isCrossRepository"])
    head, base = pr.get("head") or {}, pr.get("base") or {}
    if "repo" not in head or not base.get("repo"):
        return False
    return (head["repo"] or {}).get("full_name") != base["repo"].get("full_name")


#: How the title of a pull request that is only an experiment begins
#: (`docs/VERSION_CONTROL.md`, "An experiment on a runner"; the gate measures
#: such a draft's cost by the same word, `.github/workflows/speed.yml`).
EXPERIMENT_TITLE = "Experiment"


def experiment_draft(pr: Dict[str, Any]) -> bool:
    """Whether a pull request is a draft titled as an experiment: made to
    measure something, and never merged.

    Both must hold. Marked ready it can merge, and without the title it is
    ordinary work that is not finished yet. The word stands alone: a change to
    the site's Experiments page is titled `Experiments page: ...` and merges.
    """
    draft = pr.get("draft", pr.get("isDraft", False))
    title = str(pr.get("title") or "")
    return bool(draft) and re.match(rf"{EXPERIMENT_TITLE}(?![A-Za-z])", title) is not None


#: What two pull requests are compared on: for each other one that shares a
#: path with this one, the lines it rewrites, and the numbers it coordinates with.
OtherEdits = Tuple[Dict[int, Dict[str, Optional[List[Tuple[int, int]]]]], Dict[int, Set[int]]]


def edits_of_other_prs(
    repository: str, number: int, files: Sequence[str], token: str,
    *, draft_notices: Optional[List[str]] = None,
) -> OtherEdits:
    """The open pull requests of ours that share a path with `number`'s `files`.

    One from outside is not waited for: anybody can open one, and it would
    refuse every change to the lines it names for as long as it stays open.

    Nor is a draft titled as an experiment (`experiment_draft`). It is never
    merged, so no change of ours will have to merge with its lines, and it
    stays open for hours over hundreds of files. None of the 56 opened from
    2026-12-23 to 12-26 merged. On 12-26 two of them (#10498 over 357 files,
    #10531 over 450) were named by at least 42 refused ships in ten hours,
    each answered with a note on a pull request nobody will merge and a
    second ship. When such a pull request is itself checked, it is compared
    with every other one as before.
    """
    # A claim commit changes no paths, so the intersection below is empty
    # for every other PR. Save both the open list and its GraphQL query.
    if not files:
        return {}, {}
    try:
        listing, paths = open_pr_index(repository, token)
    except CommandError as exc:
        if draft_notices is not None:
            draft_notices.append(f"could not ask which open pull requests change the same files ({exc}). "
                                 "The check asks again when this one is marked ready")
            return {}, {}
        print(f"collaboration policy: reading every open pull request in turn ({exc})")
        listing, paths = None, {}
    if draft_notices is not None:
        crowd = crowd_around_a_draft(number, files, paths)
        if crowd:
            draft_notices.append(crowd)
            return {}, {}
    if listing is None or not any(pr["number"] == number for pr in listing):
        listing = github_pages(f"/repos/{repository}/pulls?state=open", token)
    mine = set(files)
    others = [
        other for other in listing
        if int(other["number"]) != number
        and not from_outside(other)
        and not experiment_draft(other)
        and (int(other["number"]) not in paths or paths[int(other["number"])] & mine)
    ]
    other_rows = other_pr_file_rows(repository, [int(other["number"]) for other in others], token)
    # Only PRs that share at least one path can collide, so those alone are
    # compared line by line.
    other_ranges: Dict[int, Dict[str, Optional[List[Tuple[int, int]]]]] = {}
    other_coordination: Dict[int, Set[int]] = {}
    for other in others:
        other_number = int(other["number"])
        rows = other_rows.get(other_number, [])
        if {str(row["filename"]) for row in rows} & mine:
            other_ranges[other_number] = file_ranges_of(rows)
            other_claims = parse_claims(str(other.get("body") or ""))
            other_coordination[other_number] = split_coordination(
                other_claims.get("coordinated", "")
            )
    return other_ranges, other_coordination


#: The most neighbours a draft is compared with line by line. The median pull
#: request shares a file with one other, and is told of the same lines early.
DRAFT_NEIGHBOURS_READ = 5


def crowd_around_a_draft(number: int, files: Sequence[str], paths: Dict[int, Set[str]]) -> Optional[str]:
    """The notice a draft gets in place of a comparison with every open pull
    request that changes one of its files, or None when they are few enough
    to compare. It costs a GraphQL point or two and no REST request.

    ★ A DRAFT PAID FOR AN ANSWER THAT COULD NOT REFUSE IT. Whose lines it
    shares is a notice while a pull request is a draft (`validate_pr`), and
    finding out takes one request for each neighbour. On 2026-12-27, 95 of 150
    open pull requests, nearly all of them drafts, each added a rule to the
    same four files, so a check of any of them read about 98 others. From 05Z
    to 06Z that was at least 2,688 requests. The repository's hourly allowance
    ran out before the end of that hour and of the two before it, and this
    required check then went red on 56 runs with nothing wrong.

    The lines are compared when the pull request is marked ready, which
    starts this check again, and `ship` asks before that (`what_github_knows`).
    """
    mine = set(files)
    others = sorted((other for other, theirs in paths.items() if other != number and theirs & mine), reverse=True)
    if len(others) <= DRAFT_NEIGHBOURS_READ:
        return None
    named = ", ".join(f"#{other}" for other in others[:5])
    return (f"{len(others)} open pull requests change a file this draft changes: {named} and {len(others) - 5} more. "
            "Whether they are the same lines is compared when it is marked ready, and `ship` asks before that")


def check_pr_action(event_path: Path, token: str, repository: str) -> int:
    # A sibling in tools/, which is sys.path[0] whenever this script runs from
    # the repository. Not at module level: see the note below the imports.
    import commit_identity

    event = json.loads(event_path.read_text(encoding="utf-8"))
    if "pull_request" not in event:
        print("collaboration policy: non-PR event, nothing to validate")
        return 0

    current = dict(event["pull_request"])
    if from_outside(current):
        print(f"::error::{FROM_OUTSIDE}")
        return 1
    current["headRefName"] = current.get("head", {}).get("ref", "")
    current["isDraft"] = current.get("draft", False)
    number = int(current["number"])
    # Two reads of the same pages spent the installation's API allowance
    # even on draft claims. Keep each answer for this check only, so both
    # consumers of a patch or a commit see exactly the same rows.
    claim = empty_claim_commit(repository, current, token)
    base_sha = str(current.get("base", {}).get("sha") or "")
    head_sha = str(current.get("head", {}).get("sha") or "")
    compare = not current["isDraft"] and bool(base_sha and head_sha)
    comparison, unmeasured = None, ""
    if compare:
        comparison, unmeasured = comparison_or_reason(
            lambda: github_json(
                f"/repos/{repository}/compare/{base_sha}...{head_sha}", token
            )
        )
    commits = [claim] if claim else compared_pr_commits(current, comparison)
    rows = [] if claim else None
    if not claim and commits is not None and comparison:
        rows = compared_pr_files(current, comparison)
    if rows is None:
        rows = pr_file_rows(repository, number, token)
    ranges = file_ranges_of(rows)
    files = sorted(ranges)
    if commits is None:
        commits = pr_commits(repository, number, token)
    advisories: List[str] = []
    other_ranges, other_coordination = edits_of_other_prs(
        repository, number, files, token, draft_notices=advisories if current["isDraft"] else None
    )
    errors = validate_pr(
        current,
        files=files,
        commit_subjects=commit_subjects_of(commits),
        ranges=ranges,
        other_ranges=other_ranges,
        other_coordination=other_coordination,
        advisories=advisories,
        added_lines=added_lines_of(rows),
    )
    # Who GitHub would credit: checked on drafts too, because a draft's
    # commits are already public and its body is the squash message.
    errors.extend(
        commit_identity.identity_errors(
            commits,
            str(current.get("body") or ""),
            expected_commits=current.get("commits"),
        )
    )
    if compare:
        if comparison is None:
            advisories.append(
                UNMEASURED_BASE_ADVISORY.format(reason=unmeasured))
        else:
            verdict = base_staleness(
                str(comparison.get("status") or ""),
                int(comparison.get("behind_by") or 0),
            )
            if verdict is not None:
                kind, message = verdict
                (errors if kind == "error" else advisories).append(message)
    branch_match = BRANCH_RE.fullmatch(str(current["headRefName"]))
    registry = machine_registry()
    if branch_match and registry is not None:
        machine = branch_match.group("machine")
        # A retired ID is known, and is not repeated into a public log.
        if machine not in registry and retired_machine(machine) is None:
            advisories.append(
                f"machine ID '{machine}' is not in docs/MACHINES.md. If this "
                "is a new computer, add it to the canonical table; if it is "
                "an existing one under a new name, add the name as an alias. "
                "One physical machine, one ID — that is what makes ownership "
                "traceable across the fleet."
            )
    for advisory in advisories:
        print(f"::notice::{advisory}")
    if errors:
        for error in errors:
            print(f"::error::{error}")
        print(f"collaboration policy: {len(errors)} violation(s)")
        return 1
    print(
        f"collaboration policy: PR #{number} owns {len(files)} changed path(s) "
        "on a valid single-writer branch"
    )
    return 0


#: ★ A READ FROM GITHUB THAT FAILED ON THE WIRE IS ASKED AGAIN.
#:
#: `ship` reads the pull request every few seconds for as long as its gate
#: runs, a quarter of an hour or more, and every one of those reads used to be
#: a way to die: one that failed for any reason raised, and the command
#: exited. On 2026-12-14 a `ship` here died of
#: `Post "https://api.github.com/graphql": read tcp …: read: connection reset
#: by peer` with every required check already green, and the pull request sat
#: unmerged until somebody looked; half an hour later a `start` died of the
#: same words from its one `gh pr list`, after `gh` had waited nine minutes
#: for an answer. Nothing was wrong with either task.
#:
#: These are the words of a request that did not get an answer, as `gh` (Go's
#: network library), GitHub's front end and `run`'s own bound say them. A
#: request that was *answered* is not here, whatever the answer: no such pull
#: request, not found, not permitted, and a rate limit, which asking again at
#: once only makes worse.
#:
#: Read from the command's standard error and nothing else: its output is the
#: text of pull requests, and a description that quotes one of these lines
#: (this change's own does) must not be taken for a failure.
WIRE_FAILURE = re.compile(
    r"connection reset by peer|connection refused|connection timed out|"
    r"broken pipe|i/o timeout|TLS handshake timeout|"
    r"no such host|temporary failure in name resolution|"
    r"network is unreachable|no route to host|"
    r"unexpected EOF|\bEOF\s*$|"
    r"error connecting to|context deadline exceeded|"
    r"http2: |stream error|GOAWAY|"
    r"\bHTTP 5\d\d\b|bad gateway|service unavailable|gateway time-?out|"
    r"something went wrong while executing your query|"
    r"no answer in \d+ s",
    re.IGNORECASE | re.MULTILINE,
)

#: How long to wait before each further try of a read that failed on the
#: wire: five more tries over about two minutes, which outlasts a dropped
#: connection, a restarted router and a front end that is being redeployed.
#: Longer than that is an outage, and the command says so and stops.
READ_RETRY_SECONDS = (2, 5, 15, 30, 60)

#: The longest one read may take. `gh` sets no bound of its own (the nine
#: minutes above). The slowest read here pages through a pull request's files,
#: a hundred to a request, and finishes in seconds.
READ_SECONDS = 180.0


def failed_on_the_wire(result: "subprocess.CompletedProcess[str]") -> bool:
    """Whether a failed `gh` read never got an answer (`WIRE_FAILURE`)."""
    return bool(result.returncode) and bool(WIRE_FAILURE.search(result.stderr or ""))


def require_sign_in(root: Path) -> None:
    """Stop unless `gh` is signed in to GitHub.

    `gh auth status` asks GitHub's REST side, and calls every refusal "the
    token in keyring is invalid", the hour's 5,000 REST requests being used up
    too. On 2026-12-24 a `ship` ended on that with a good token, a finished
    pull request and 4,291 of the hour's GraphQL requests left, the ones it
    waits and merges with. `rate_limit` costs no request: it answers a good
    token however many are left, and refuses a bad one.
    """
    status = run(("gh", "auth", "status"), cwd=root, check=False)
    if not status.returncode:
        return
    if run(("gh", "api", "rate_limit"), cwd=root, check=False).returncode:
        detail = (status.stderr or status.stdout or "").strip()
        raise CommandError(f"gh auth status failed ({status.returncode}): {detail}")
    print("GitHub refused `gh auth status`, but the sign-in is good: this hour's REST "
          "requests are probably used up. Going on.", flush=True)


def github_now(root: Path) -> dt.datetime:
    """What time it is at GitHub, or here if it does not say.

    For a time that is held against one of GitHub's. On 2026-12-31 the clock
    of one Mac was 16 to 25 seconds fast: `ship` took the run its own ready
    transition had started for one from before it, and waited for another that
    was never to come, five times in one night. `rate_limit` costs no request.
    """
    answer = run(("gh", "api", "--include", "rate_limit"), cwd=root, check=False)
    said = re.search(r"^date: *(.+?)\s*$", answer.stdout or "", re.IGNORECASE | re.MULTILINE)
    try:
        return email.utils.parsedate_to_datetime(said[1] if said else "")
    except (TypeError, ValueError, IndexError):
        return dt.datetime.now(dt.timezone.utc)


def gh_json(args: Sequence[str], *, cwd: Optional[Path] = None) -> Any:
    """What one **read** from GitHub answers, parsed.

    Reads only: a read that failed on the wire is asked again
    (`WIRE_FAILURE`), and a request that changes something must not be sent
    twice by a helper that cannot know whether the first one arrived.
    """
    command = ("gh", *args)
    for wait in (*READ_RETRY_SECONDS, None):
        result = run(command, cwd=cwd, check=False, timeout=READ_SECONDS)
        if not result.returncode:
            return json.loads(result.stdout or "null")
        if wait is None or not failed_on_the_wire(result):
            break
        said = (result.stderr or "").strip().splitlines()[-1][:200]
        print(
            f"GitHub did not answer `gh {' '.join(args[:2])}` ({said}); "
            f"asking again in {wait} s",
            file=sys.stderr,
            flush=True,
        )
        time.sleep(wait)
    detail = (result.stderr or result.stdout or "").strip()
    raise CommandError(f"{' '.join(command)} failed ({result.returncode}): {detail}")


#: Rows to ask `gh ... list` for. It stops at 30 or 50 unless it is told a
#: number, and says nothing of the rest: with 70 workflows registered, `audit`
#: reported that `tests.yml` was not active.
LIST_LIMIT = "1000"


def open_prs(fields: str, *, cwd: Path) -> List[Dict[str, Any]]:
    """Every open pull request, with these comma-separated fields."""
    return list(gh_json(
        ("pr", "list", "--repo", REPOSITORY, "--state", "open",
         "--limit", LIST_LIMIT, "--json", fields), cwd=cwd,
    ))


def gh_pr_file_ranges(
    number: int, *, cwd: Optional[Path] = None
) -> Dict[str, Optional[List[Tuple[int, int]]]]:
    """``pr_file_ranges`` over the GitHub CLI, for commands that run locally."""
    rows = gh_json(
        (
            "api",
            "--paginate",
            f"/repos/{REPOSITORY}/pulls/{number}/files?per_page=100",
        ),
        cwd=cwd,
    )
    ranges: Dict[str, Optional[List[Tuple[int, int]]]] = {}
    for row in rows or []:
        patch = row.get("patch")
        name = str(row["filename"])
        ranges[name] = file_base_ranges(name, str(patch)) if patch else None
    return ranges


def required_check_state(
    rows: Sequence[Dict[str, Any]],
    *,
    required: Optional[Iterable[str]] = None,
    minimum_started: Optional[Dict[str, str]] = None,
) -> Tuple[str, List[str]]:
    """Summarize the newest check run for every required workflow
    (`checks_held_to`, unless the caller names them).

    GitHub can retain several runs with the same name on one PR head after a
    body edit or draft/ready transition. Only the newest eligible run is the
    current gate. ``minimum_started`` lets ``ship`` wait for the policy run
    caused by its own ready-for-review transition instead of accepting an
    older green draft check in the few seconds before the new run appears.
    """
    missing_or_pending: List[str] = []
    failed: List[str] = []
    retryable: List[str] = []
    thresholds = minimum_started or {}
    for name in checks_held_to(rows) if required is None else required:
        candidates = [
            row
            for row in rows
            if str(row.get("name") or row.get("context") or "") == name
            and str(row.get("startedAt") or row.get("started_at") or "")
            >= thresholds.get(name, "")
        ]
        if not candidates:
            missing_or_pending.append(name)
            continue
        latest = max(
            candidates,
            key=lambda row: str(
                row.get("startedAt")
                or row.get("started_at")
                or row.get("completedAt")
                or row.get("completed_at")
                or ""
            ),
        )
        status = str(latest.get("status") or "").lower()
        conclusion = str(
            latest.get("conclusion") or latest.get("state") or ""
        ).lower()
        if status and status != "completed":
            missing_or_pending.append(name)
        elif conclusion in RETRYABLE_CHECK_CONCLUSIONS:
            retryable.append(name)
        elif conclusion not in {"success", "successful"}:
            failed.append(name)
    # A real failure outranks a cancellation: report the verdict the tree
    # earned rather than the infrastructure noise beside it. A cancellation
    # outranks a pending sibling so the re-run is dispatched now instead of
    # after everything else finishes.
    if failed:
        return "failed", failed
    if retryable:
        return "retryable", retryable
    if missing_or_pending:
        return "pending", missing_or_pending
    return "success", []


#: The longest `ship` watches one pull request, whatever GitHub says of it. A
#: check can read "queued" for ever: on 2026-12-23 the API still listed a run
#: queued since 2026-07-24.
SHIP_WATCH_LIMIT_SECONDS = 6 * 3600.0


#: `ship` looks again after a tenth of the time it has already waited for the
#: same checks, from `--poll-seconds` (10) up to this. It looked every ten
#: seconds whatever it waited for, two reads a look: about 720 an hour of the
#: 5,000 GitHub allows the account the computers here share, so seven waiting
#: `ship`s would spend them all. On 2026-12-23 at 08:11Z they were spent, and
#: `ship`, then waiting for a runner, stopped with that as its last word. A
#: wait of 45 minutes takes 64 looks now and took 270; its end is seen a
#: minute late at most.
SHIP_SLOWEST_LOOK_SECONDS = 60.0


def next_look(poll_seconds: float, waited: float) -> float:
    """How long to leave the checks `ship` has waited `waited` seconds for."""
    return max(0.1, poll_seconds, min(SHIP_SLOWEST_LOOK_SECONDS, waited / 10))


#: GitHub's words for a request it refused because the hour's are used up.
#: `gh_json` does not ask again (`WIRE_FAILURE` says why); `ship` has hours to
#: spend and does, this long after each refusal.
LIMIT_REACHED = re.compile(
    r"rate limit (?:already )?exceeded|exceeded a secondary rate limit", re.IGNORECASE)
LIMIT_WAIT_SECONDS = 300.0


def checks_at_work(rows: Sequence[Dict[str, Any]]) -> bool:
    """Whether GitHub still has a check of this head queued or running.

    `ship` spends `--timeout-seconds` only while the answer is no. The budget
    was twenty minutes of anything, and a wait for a runner used it up: in the
    hour from 2026-12-23T06Z, with 140 runs queued, 10 of the 17 pull requests
    `cargo-test` passed took longer than that (median 25 minutes, 38 at most).
    `ship` arms auto-merge once the checks pass, so each was left green, open
    and unwatched.
    """
    return any(str(row.get("status") or "completed").lower() != "completed"
               for row in rows)


def doomed_checks(rows: Sequence[Dict[str, Any]]) -> List[str]:
    """Required checks that can no longer pass, each with the job that says so.

    ★ `ship` USED TO WAIT OUT A VERDICT THAT WAS ALREADY IN. A required check
    of the gate reads the other jobs of its run as its last step and fails
    unless each passed (`FOLDED_CHECKS`, `tools/ci_gate.py`). So from the
    moment one of those jobs fails, the required check is certain to fail;
    but it says so only when its own work is done, and `ship` printed
    "waiting on: cargo-test" until then. Of the 11 pull-request runs the gate
    failed between its split on 2026-12-13 and this note, 4 had such a job
    fail first, 3.9, 7.4, 11.2 and 11.6 minutes before `cargo-test` reported
    it: integration tests, the ratchets (which take a minute), a compiler
    warning.

    Only a verdict counts. The job must be the newest of its name, belong to
    the same workflow run as the newest run of the check that reads it, and
    have concluded `failure`: a cancelled or timed-out job is not a verdict
    (`RETRYABLE_CHECK_CONCLUSIONS`), and a job of an older run says nothing
    about this one. A check that has already concluded is left to
    `required_check_state`, which reports what it said.
    """
    def name_of(row: Dict[str, Any]) -> str:
        return str(row.get("name") or row.get("context") or "")

    def started(row: Dict[str, Any]) -> str:
        return str(row.get("startedAt") or row.get("started_at") or "")

    newest: Dict[str, Dict[str, Any]] = {}
    for row in rows:
        name = name_of(row)
        if name not in newest or started(row) > started(newest[name]):
            newest[name] = row
    doomed: List[str] = []
    for job, check in sorted(FOLDED_CHECKS.items()):
        failed, reader = newest.get(job), newest.get(check)
        if failed is None or reader is None:
            continue
        if str(reader.get("status") or "").lower() == "completed":
            continue
        run_id = check_run_id(failed)
        if run_id is None or run_id != check_run_id(reader):
            continue
        if (str(failed.get("status") or "").lower() == "completed"
                and str(failed.get("conclusion") or "").lower() == "failure"):
            doomed.append(
                f"{check} (the {job} job of its run has failed, and {check} "
                "fails with it when its own work is done)"
            )
    return doomed


def failed_jobs(rows: Sequence[Dict[str, Any]]) -> List[Dict[str, str]]:
    """The jobs behind a pull request's checks that have failed, the causes
    before the checks that only report them.

    Newest row of each name only, and only a verdict: a cancelled or
    timed-out job has no reason to read (`RETRYABLE_CHECK_CONCLUSIONS`), and
    a status from outside Actions has no log. A job a required check reads
    (`FOLDED_CHECKS`) comes before that check, whose own log says only that
    the job failed.
    """
    newest: Dict[str, Dict[str, Any]] = {}
    for row in rows:
        name = str(row.get("name") or row.get("context") or "")
        started = str(row.get("startedAt") or row.get("started_at") or "")
        held = newest.get(name)
        if held is None or started > str(held.get("startedAt") or held.get("started_at") or ""):
            newest[name] = row
    found: List[Dict[str, str]] = []
    for name, row in newest.items():
        url = str(row.get("detailsUrl") or row.get("details_url") or "")
        job = re.search(r"/actions/runs/\d+/job/(\d+)", url)
        if job is None or str(row.get("conclusion") or "").lower() != "failure":
            continue
        found.append({"name": name, "job": job.group(1), "url": url})
    reads = set(FOLDED_CHECKS.values())
    return sorted(found, key=lambda job: (job["name"] in reads, job["name"]))


def failed_jobs_of_run(run_id: str) -> List[Dict[str, str]]:
    """The failed jobs of one Actions run, for a run that is no pull
    request's: `main`'s own."""
    status, listed = gh_api_optional(f"repos/{REPOSITORY}/actions/runs/{run_id}/jobs?per_page=100")
    if status:
        raise CommandError(f"GitHub would not list the jobs of run {run_id}")
    reads = set(FOLDED_CHECKS.values())
    found = [
        {"name": str(job.get("name")), "job": str(job.get("id")), "url": str(job.get("html_url") or "")}
        for job in (listed or {}).get("jobs") or []
        if job.get("conclusion") == "failure"
    ]
    return sorted(found, key=lambda job: (job["name"] in reads, job["name"]))


def job_log(job: str) -> Optional[str]:
    """One job's log as GitHub serves it, or None when it cannot be had.

    Read as bytes and decoded leniently: a test that prints a stray byte
    must not be the reason its own failure cannot be read.
    """
    result = subprocess.run(
        ["gh", "api", f"repos/{REPOSITORY}/actions/jobs/{job}/logs"],
        stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, check=False,
    )
    if result.returncode:
        return None
    return result.stdout.decode("utf-8", errors="replace")


def why_failed(jobs: Sequence[Dict[str, str]]) -> List[str]:
    """What each failed job said, ready to print.

    ★ "required checks failed: cargo-test" SENT EVERYBODY TO THE LOG. The
    log of a failed `cargo-test` is a median 1.1 MB and 5,560 lines, and the
    failure in it is a handful: `tools/ci_failure_digest.py` has the
    measurement and does the reading. This fetches each failed job's log and
    the name of the step that failed, and prints the handful.
    """
    import ci_failure_digest  # here: only a red gate needs it

    lines: List[str] = []
    for job in jobs:
        status, detail = gh_api_optional(f"repos/{REPOSITORY}/actions/jobs/{job['job']}")
        steps = [
            str(step.get("name")) for step in ((detail or {}).get("steps") or [] if not status else [])
            if step.get("conclusion") == "failure"
        ]
        where = f', at "{steps[0]}"' if steps else ""
        advisory = (
            " (advisory: it holds nothing back)" if job["name"] in ADVISORY_CHECKS
            else " (it holds a pull request unless main's own run fails it too)"
            if job["name"] in HELD_UNLESS_RED_ON_MAIN else "")
        log = job_log(job["job"])
        if log is None:
            lines.append(f"why {job['name']} failed{where}{advisory}: its log could not be read ({job['url']})")
            continue
        lines.append(f"why {job['name']} failed{where}{advisory} ({job['url']}):")
        said = ci_failure_digest.digest(log)
        lines.extend("  " + line for line in said or ["its log names no failure"])
    return lines


def explain_failed_checks(rows: Sequence[Dict[str, Any]]) -> None:
    """Print why the gate failed, for `ship` on its way to saying that it did.

    Only what binds: the required checks and the jobs they read. Nothing
    here may hide the verdict it explains, so a reason that cannot be read
    is one line and the verdict follows.
    """
    binding = set(REQUIRED_CHECKS) | set(FOLDED_CHECKS) | set(HELD_UNLESS_RED_ON_MAIN)
    try:
        lines = why_failed([job for job in failed_jobs(rows) if job["name"] in binding])
    except Exception as error:  # the verdict stands whether or not it can be explained
        lines = [f"note: the reason could not be read ({error}); `python3 tools/civvis_collab.py why` tries again"]
    for line in lines:
        print(line)


def why_command(args: argparse.Namespace) -> int:
    """`why`: which tests failed in a pull request's checks, or in one run."""
    if args.run:
        run_id = re.search(r"/runs/(\d+)", str(args.run)) or re.fullmatch(r"(\d+)", str(args.run).strip())
        if run_id is None:
            raise CommandError(f"not a run id or a run's address: {args.run}")
        subject, jobs, rows = f"run {run_id.group(1)}", failed_jobs_of_run(run_id.group(1)), None
    else:
        if args.pr:
            pr = dict(gh_json(("pr", "view", str(args.pr), "--repo", REPOSITORY,
                               "--json", "number,statusCheckRollup")))
        else:
            pr = current_pr(repo_root())
        rows = pr.get("statusCheckRollup") or []
        subject, jobs = f"PR #{pr['number']}", failed_jobs(rows)
    if not jobs:
        waiting = sum(1 for row in rows or [] if str(row.get("status") or "").lower() != "completed")
        print(f"no check of {subject} has failed" + (f" ({waiting} still at work)" if waiting else ""))
        return 0
    for line in why_failed(jobs):
        print(line)
    return 0


def check_run_id(row: Dict[str, Any]) -> Optional[str]:
    """The Actions run id behind a check rollup row, if it has one.

    The rollup carries the job URL, not the run id, and the run is what can be
    re-dispatched: `.../actions/runs/<run>/job/<job>`. Status contexts from
    outside Actions have no such URL and return ``None``.
    """
    match = re.search(
        r"/actions/runs/(\d+)", str(row.get("detailsUrl") or row.get("details_url") or "")
    )
    return match.group(1) if match else None


def rerun_required_check(
    rows: Sequence[Dict[str, Any]], name: str, *, required: Iterable[str] = REQUIRED_CHECKS
) -> bool:
    """Re-dispatch the newest run behind required check ``name``.

    Returns whether a re-run was actually requested, so the caller can report
    an un-retryable check rather than silently looping on it.

    Only the jobs of that run without a verdict start again, where GitHub
    allows it: the gate's other seven had passed when `cargo-test` alone was
    cancelled on 2026-12-23, and starting them all again is half an hour of
    runners for nothing.
    """
    if name not in tuple(required):
        return False
    candidates = [
        row
        for row in rows
        if str(row.get("name") or row.get("context") or "") == name and check_run_id(row)
    ]
    if not candidates:
        return False
    latest = max(
        candidates,
        key=lambda row: str(row.get("startedAt") or row.get("started_at") or ""),
    )
    run_id = check_run_id(latest)
    return any(
        gh_api_write(
            "POST",
            f"repos/{REPOSITORY}/actions/runs/{run_id}/{again}",
            {},
            check=False,
        )
        is not None
        for again in ("rerun-failed-jobs", "rerun")
    )


def run_at_work(rows: Sequence[Dict[str, Any]], name: str) -> bool:
    """Whether the newest run behind check ``name`` has a job still to finish.

    GitHub starts nothing of a run again before all of it has ended, so a
    check cancelled beside jobs still at work can only be waited for. At
    2026-12-23T08:17Z `cargo-test` reached its 45 minutes while two jobs it
    reads had only just been given a runner, and `ship` gave up a minute
    later, refused the re-run it asked for.
    """
    runs = [
        (str(row.get("startedAt") or row.get("started_at") or ""), run_id)
        for row in rows
        if str(row.get("name") or row.get("context") or "") == name
        and (run_id := check_run_id(row))
    ]
    return bool(runs) and any(
        check_run_id(row) == max(runs)[1]
        and str(row.get("status") or "completed").lower() != "completed"
        for row in rows
    )


def ship_pr_errors(pr: Dict[str, Any], branch: str) -> List[str]:
    """Return reasons a task PR is not yet an honest finished feature."""
    errors: List[str] = []
    if str(pr.get("state") or "").upper() != "OPEN":
        errors.append("the current branch PR is not open")
    if str(pr.get("headRefName") or "") != branch:
        errors.append("the current branch does not own the discovered PR")
    if from_outside(pr):
        errors.append(FROM_OUTSIDE)
    body = str(pr.get("body") or "")
    # Same gate as the required check, from the same function: `ship` used to
    # spell it separately and inherited the same hole — no Validation section
    # meant nothing to complete, so an unvalidated body shipped.
    errors.extend(validation_errors(body))
    summary = re.search(
        r"^## What changed\s*(.*?)(?=^## |\Z)",
        prose(body),
        re.MULTILINE | re.DOTALL,
    )
    summary_text = summary.group(1).strip() if summary else ""
    if not summary_text or "implementation is in progress" in summary_text.lower():
        errors.append("replace the draft 'What changed' text with the finished summary")
    return errors


def branch_file_rows(repo: Path) -> List[Dict[str, Any]]:
    """What this branch changes, as GitHub lists a pull request's files: a
    name, and the patch from its first `@@` (none for a binary file)."""
    # We discard the index lines. Let Git print the full object names there
    # instead of searching the object store for unique abbreviations.
    text = git(repo, "-c", "core.quotepath=off", "-c", "diff.noprefix=false",
               "-c", "diff.mnemonicPrefix=false", "diff", "-M", "--no-color", "--no-ext-diff",
               "--full-index", "--unified=3", "origin/main...HEAD")
    rows: List[Dict[str, Any]] = []
    # A line inside a hunk always has a prefix, even if its contents look
    # like a file header. Slice each patch once, including all later hunks.
    for section in ("\n" + text).split("\ndiff --git a/")[1:]:
        header = section.split("\n", 1)[0]
        start = section.find("\n@@ ")
        rows.append({"filename": header.rsplit(" b/", 1)[-1],
                     "patch": section[start + 1:] if start >= 0 else None})
    return rows


def what_github_knows(repo: Path, pr: Dict[str, Any]) -> Dict[str, Any]:
    """The rest of what `validate_pr` compares: this branch's lines, and those
    of the other open pull requests that share a file with it.

    ★ THE ONE QUESTION `ship` LEFT TO THE CHECK WAS THE ONE THAT STOPPED THE
    MOST. In the 48 hours to 2026-12-24 12:55Z the ownership check refused a
    pull request already marked ready 60 times, and 57 of those were only
    this: "edits collide with PR #N on the same lines", on 51 pull requests.
    The answer is one number in the description, and from the red check to the
    next green one took 23 minutes on average and 8 at the median, because
    `ship` had exited and its author was elsewhere. Asked here it takes three
    or four seconds and some ten requests, with the author at hand.

    A file whose patch GitHub does not give (too large) is compared whole by
    the check, so it is here. When GitHub cannot be asked this is empty, and
    the check is what says it.
    """
    try:
        token = (run(("gh", "auth", "token"), cwd=repo, check=False).stdout or "").strip()
        rows = branch_file_rows(repo)
        if not token or not rows:
            return {}
        number = int(pr["number"])
        ranges = file_ranges_of(rows)
        for row in pr_file_rows(REPOSITORY, number, token):
            if not row.get("patch") and str(row["filename"]) in ranges:
                ranges[str(row["filename"])] = None
        other_ranges, other_coordination = edits_of_other_prs(
            REPOSITORY, number, sorted(ranges), token)
    except Exception as exc:  # noqa: BLE001 - asking must never be what stops a ship
        print(f"note: could not ask whose lines this task shares ({exc}); the check will",
              file=sys.stderr)
        return {}
    return {
        "ranges": ranges,
        "other_ranges": other_ranges,
        "other_coordination": other_coordination,
        "added_lines": {str(row["filename"]): patch_added_lines(row["patch"] or "") for row in rows},
    }


def ship_policy_errors(repo: Path, pr: Dict[str, Any]) -> List[str]:
    """What the required check would refuse about this pull request as a
    finished one, as far as this worktree can know it.

    ★ THE REQUIRED CHECK'S OWN QUESTIONS, ASKED BEFORE THE PULL REQUEST IS
    MARKED READY AND NOT A MINUTE AND A HALF AFTER. `ship` asked two things of
    a description (every box ticked, a summary written) and left the rest to
    `collaboration-policy`: a description that names somebody, a changed path
    nobody claimed, an ownership field left as its placeholder, a machine or
    agent that is not the branch's. Each of those was then a red required
    check on a pull request already marked ready, a `ship` that had exited on
    it, a log to read, and the whole thing started again. On 2026-12-14 that
    was #7500: one link in its description spelled the repository's owner,
    the check said so 80 s after the push, and `ship` was gone.

    It is the same function the check calls (`validate_pr`), so the two cannot
    come to disagree, with what is in this worktree for what the check reads
    from GitHub: the paths this branch changes since it left `main`, and its
    commits' subjects. Asked as a pull request that is ready, because that is
    what `ship` is about to make it.

    That includes the other open pull requests' lines (`what_github_knows`).
    Who GitHub would credit for the commits is left to the check.
    """
    files = git(repo, "diff", "--name-only", "-M", "origin/main...HEAD").splitlines()
    subjects = git(repo, "log", "--format=%s", "origin/main..HEAD").splitlines()
    return validate_pr(
        {**pr, "isDraft": False},
        files=[name for name in files if name],
        commit_subjects=[subject for subject in subjects if subject],
        **what_github_knows(repo, pr),
    )


#: `tools/overwrite_guard.py`'s exit code for a pull request that deletes
#: recent work without saying so. Any other code that is not zero is the guard
#: unable to judge, which is its check's to report and not a refusal here.
OVERWRITE_REFUSED = 1

#: One refusal as the guard prints it for the check's log.
OVERWRITE_SAID = re.compile(r"^::error title=overwrite-guard::(.+)$", re.MULTILINE)

#: The longest `ship` waits for the guard. It answers in a tenth of a second
#: on a whole clone; a clone that has to fetch what it blames takes longer.
OVERWRITE_SECONDS = 120.0


def ship_overwrite_errors(repo: Path, pr: Dict[str, Any]) -> List[str]:
    """What the `overwrite-guard` check would refuse about this branch.

    ★ THE OTHER REQUIRED CHECK THAT ONLY READS WHAT IS ALREADY HERE. The guard
    refuses a pull request that deletes 25 lines another pull request merged
    in the last week unless the description says `Supersedes: #N`. It needs
    the branch, `main` and the description, all of which this worktree has,
    and it answers in a tenth of a second; `ship` used to mark the pull
    request ready and let the check say it half a minute later, by which time
    `ship` was waiting on a pull request that could not merge. From
    2026-12-13 00:00 UTC to 2026-12-14 05:00, 13 branches met that check red.
    """
    said, note = overwrite_verdict(repo, str(pr.get("body") or ""), "HEAD", OVERWRITE_SECONDS)
    if note:
        print(note, file=sys.stderr, flush=True)
    return [f"the overwrite guard refuses this: {line}" for line in said]


def overwrite_verdict(repo: Path, description: str, tip: str,
                      seconds: float) -> Tuple[List[str], str]:
    """What `main`'s overwrite guard refuses of `tip` under this description,
    and a note when it could not judge.

    `main`'s copy of the guard is what runs, as in the check's workflow: an
    old branch may carry an older guard, and no branch chooses its own judge.
    It is read with `git show` and run from a directory of its own, with the
    description in a file beside it.

    A guard that cannot be read or cannot judge is no refusal here. Its check
    still runs, and a `ship` that stopped because the asking failed would be
    worse than one that did not ask.
    """
    source = run(
        ("git", "-C", str(repo), "show", f"origin/{DEFAULT_BRANCH}:tools/overwrite_guard.py"),
        check=False,
    )
    if source.returncode or not (source.stdout or "").strip():
        return [], ""
    with tempfile.TemporaryDirectory(prefix="civvis-ship-guard-") as raw:
        tool = Path(raw) / "overwrite_guard.py"
        tool.write_text(source.stdout, encoding="utf-8")
        described = Path(raw) / "description.txt"
        described.write_text(description, encoding="utf-8")
        verdict = run(
            (sys.executable, str(tool), "--base", f"origin/{DEFAULT_BRANCH}",
             "--head", tip, "--body-file", str(described)),
            cwd=repo, check=False, timeout=seconds,
        )
    if verdict.returncode != OVERWRITE_REFUSED:
        return [], (f"the overwrite guard could not be asked here (exit {verdict.returncode}); "
                    "its check on the pull request will say") if verdict.returncode else ""
    said = [line.strip() for line in OVERWRITE_SAID.findall(verdict.stdout or "")]
    return said or ["deletes recent work from another pull request without saying so "
                    "(run `python3 tools/overwrite_guard.py --body-file <description>` to see which)"], ""


#: The longest a push waits for the guard, each of the two times it may ask.
OVERWRITE_PUSH_SECONDS = 20.0

#: Whose work a refusal of the guard names: `deletes 39 recent lines from #10534 (...`.
OVERWRITE_NAMES = re.compile(r"^deletes \d+ recent lines from (#\d+|[0-9a-f]{7,40}) ")


def overwrite_refusal(repo: Path, branch: str, tip: str) -> str:
    """Why the `overwrite-guard` check will refuse a push of `tip` to `branch`,
    and what puts it right; empty when it will not, or cannot be told.

    `ship` has asked since 2026-12-14, but the check runs on every push to a
    draft: from 2026-12-29 05:00 UTC to 2026-12-30 09:34 it was red 25 times,
    and each was a mail to the operator over a line the author could write.

    The guard is asked first as if the description said nothing. It reads only
    what is here, and most pushes delete no recent work, so most ask GitHub
    nothing. The description is read only for a push it would refuse.
    """
    if not overwrite_verdict(repo, "", tip, OVERWRITE_PUSH_SECONDS)[0]:
        return ""
    pr = open_pull_request(repo, branch)
    if pr is None:
        return ""
    # As in `claim_refusal`: with an old copy of `main`, what others deleted
    # looks like this task's.
    run(("git", "-C", str(repo), "fetch", "--quiet", "origin", DEFAULT_BRANCH),
        check=False, timeout=CLAIM_READ_SECONDS)
    said, _ = overwrite_verdict(repo, str(pr.get("body") or ""), tip, OVERWRITE_PUSH_SECONDS)
    if not said:
        return ""
    names = [match.group(1).lstrip("#") for match in map(OVERWRITE_NAMES.match, said) if match]
    return (
        f"PR #{pr['number']} {'; it '.join(line.split('. If replacing')[0] for line in said)}. "
        "overwrite-guard refuses that on a draft too. If it is not meant, put those lines back. "
        "If this work replaces them, say so, then push again: "
        f"python3 tools/civvis_collab.py supersedes {' '.join(names) or '<number>'}"
    )


def ship_errors(repo: Path, pr: Dict[str, Any], branch: str) -> List[str]:
    """Every reason `ship` will not take this pull request further, each once."""
    errors = ship_pr_errors(pr, branch)
    for error in (*ship_policy_errors(repo, pr), *ship_overwrite_errors(repo, pr)):
        if error not in errors:
            errors.append(error)
    return errors


def layout_errors(repo: Path) -> List[str]:
    """What the gate would refuse in the layout of this task's Rust, asked of
    the gate's own tool before anything is sent (`rust_quality.layout_advice`)."""
    try:
        import rust_quality  # a sibling in tools/; see the note below the imports
    except ImportError:
        return []
    advice = rust_quality.layout_advice(repo)
    return [advice] if advice else []


def ref_contains(repo: Path, ancestor: str, descendant: str = "HEAD") -> bool:
    return run(
        ("git", "-C", str(repo), "merge-base", "--is-ancestor", ancestor, descendant),
        check=False,
    ).returncode == 0


def current_pr(repo: Path) -> Dict[str, Any]:
    branch = git(repo, "symbolic-ref", "--quiet", "--short", "HEAD")
    return dict(
        gh_json(
            (
                "pr",
                "view",
                branch,
                "--repo",
                REPOSITORY,
                "--json",
                "number,url,state,isDraft,body,headRefName,headRefOid,baseRefOid,"
                "mergeCommit,mergeStateStatus,mergedAt,statusCheckRollup,title,"
                "autoMergeRequest,isCrossRepository",
            ),
            cwd=repo,
        )
    )


REGISTRY_PATH = "src/ai/advanced/genes.rs"
REGISTRY_TURN_IDLE_SECONDS = 45 * 60
REGISTRY_TURN_POLL_SECONDS = 60


def writes_registry(pr: Dict[str, Any]) -> bool:
    return any(row.get("path") == REGISTRY_PATH for row in pr.get("files") or [])


def recent_ready_predecessor(
    pr: Dict[str, Any], other: Dict[str, Any], now: dt.datetime
) -> bool:
    if (int(other["number"]) >= int(pr["number"]) or other.get("isDraft")
            or str(other.get("state") or "").upper() != "OPEN"):
        return False
    try:
        updated = dt.datetime.fromisoformat(other["updatedAt"].replace("Z", "+00:00"))
        return (updated.tzinfo is not None
                and (now - updated).total_seconds() <= REGISTRY_TURN_IDLE_SECONDS)
    except (KeyError, TypeError, ValueError):
        return False


#: The one request that says when a pull request was last marked ready for
#: review. `gh pr list` and `gh pr view` do not carry it.
READY_SINCE_QUERY = (
    "query($owner:String!,$name:String!,$number:Int!){"
    "repository(owner:$owner,name:$name){pullRequest(number:$number){"
    "timelineItems(itemTypes:[READY_FOR_REVIEW_EVENT],last:1){"
    "nodes{... on ReadyForReviewEvent{createdAt}}}}}}"
)


def ready_since(number: int, *, cwd: Optional[Path] = None) -> Optional[str]:
    """When pull request `number` was last marked ready, or ``None``.

    ``None`` is every case in which that is not known: the request failed,
    the pull request was opened ready and so has no such event, or GitHub has
    not yet published the event for a transition made a moment ago. The
    caller then falls back to the rule that needs no time (`ready_first`).
    """
    owner, _, name = REPOSITORY.partition("/")
    try:
        answer = gh_json(
            ("api", "graphql", "-f", "query=" + READY_SINCE_QUERY,
             "-f", "owner=" + owner, "-f", "name=" + name, "-F", f"number={number}"),
            cwd=cwd,
        )
        nodes = answer["data"]["repository"]["pullRequest"]["timelineItems"]["nodes"]
        return str(nodes[-1]["createdAt"]) if nodes else None
    except (CommandError, KeyError, IndexError, TypeError, ValueError):
        return None


def ready_first(pr: Dict[str, Any], other: Dict[str, Any]) -> bool:
    """Whether `other` was marked ready no later than `pr`, as far as is known.

    ★ A LOWER NUMBER IS NOT AN EARLIER TURN. A pull request gets its number
    when its task starts, as a draft, and may be marked ready hours later.
    Read as a queue by number, a gene pull request that had been ready and
    green since 15:10 on 2026-12-13 (#7378) stood aside for five older
    numbers that were marked ready at 15:07, 15:10, 15:29, 15:34 and 16:04,
    each of which then ran its own gate, and merged at 16:33: 83 minutes for
    one that asked for nothing. Over the 114 gene pull requests merged from
    2026-12-06 to 12-14, nine waited that way, about 190 minutes between them.

    The turn was built so that a pull request which is ready cannot be passed
    again and again by ones that came later (`older_registry_turn`). An older
    number that was marked ready afterwards is one that came later.

    Both times must be known for the answer to be no. With either missing
    (`ready_since`) the number alone decides, as it did before. Two marked
    ready in the same second go by number too.

    The number is still required, and that is what lets this rule and the
    one before it run side by side: a `ship` from before this change waits
    for every older number, this one waits for an older number that was
    also ready first, so no two pull requests can each be waiting for the
    other. (Ordering by the time alone would be the fairer queue, and with an
    older `ship` in the fleet two of them could wait for each other until the
    45 minutes ran out.)
    """
    mine, theirs = pr.get("readySince"), other.get("readySince")
    return not (mine and theirs) or str(theirs) <= str(mine)


def older_registry_turn(
    pr: Dict[str, Any], candidates: Sequence[Dict[str, Any]], *, now: dt.datetime
) -> Optional[int]:
    """Oldest recently active registry writer that was ready first, gate not failed.

    Missing/pending checks include the short interval after a push. Failed or
    cancelled heads must recover before taking a turn; stale/abandoned ready
    PRs cannot reserve the registry indefinitely. This is a shipping courtesy,
    not a replacement for any required check or explicit overlap agreement.
    """
    if not writes_registry(pr):
        return None
    waiting = []
    for other in candidates:
        number = int(other["number"])
        if not recent_ready_predecessor(pr, other, now) or not writes_registry(other):
            continue
        if not ready_first(pr, other):
            continue
        state, _ = required_check_state(other.get("statusCheckRollup") or [])
        if state in {"pending", "success"}:
            waiting.append(number)
    return min(waiting) if waiting else None


def registry_turn_blocker(
    repo: Path, pr: Dict[str, Any], cache: Dict[str, Any]
) -> Optional[int]:
    own_heads = cache.setdefault("own_heads", {})
    head = pr["headRefOid"]
    if head not in own_heads:
        own_heads[head] = bool(git(repo, "diff", "--name-only", "origin/main...HEAD",
                                   "--", REGISTRY_PATH))
    if not own_heads[head]:
        return None
    if time.monotonic() >= cache.get("expires", 0.0):
        rows = open_prs("number,state,isDraft,updatedAt,headRefOid", cwd=repo)
        candidates = []
        registry_heads = cache.setdefault("registry_heads", {})
        now = dt.datetime.now(dt.timezone.utc)
        for other in rows:
            if not recent_ready_predecessor(pr, other, now):
                continue
            other_head = other["headRefOid"]
            if other_head in registry_heads and not registry_heads[other_head]:
                continue
            fields = "statusCheckRollup" if other_head in registry_heads else "files,statusCheckRollup"
            details = gh_json(("pr", "view", str(other["number"]), "--repo", REPOSITORY,
                               "--json", fields), cwd=repo)
            if other_head not in registry_heads:
                registry_heads[other_head] = writes_registry(details)
            if registry_heads[other_head]:
                # Asked again only when the pull request has changed: going
                # back to draft and ready again moves the time, and moves
                # `updatedAt` with it.
                seen = (int(other["number"]), str(other.get("updatedAt") or ""))
                readied = cache.setdefault("readied", {})
                if seen not in readied:
                    readied[seen] = ready_since(seen[0], cwd=repo)
                candidates.append(dict(other, files=[{"path": REGISTRY_PATH}],
                                       statusCheckRollup=details.get("statusCheckRollup") or [],
                                       readySince=readied[seen]))
        if candidates and not cache.get("own_ready"):
            # Not kept while unknown: `ship` marked this pull request ready a
            # moment ago, and GitHub publishes the event a little later.
            cache["own_ready"] = ready_since(int(pr["number"]), cwd=repo)
        cache["candidates"] = candidates
        cache["expires"] = time.monotonic() + REGISTRY_TURN_POLL_SECONDS
    own = dict(pr, files=[{"path": REGISTRY_PATH}], readySince=cache.get("own_ready"))
    now = dt.datetime.now(dt.timezone.utc)
    blocker = older_registry_turn(own, cache["candidates"], now=now)
    if blocker is None:
        # Said once for each, and only where the answer is new: by number
        # alone this `ship` would be waiting for it.
        by_number = older_registry_turn(dict(own, readySince=None), cache["candidates"],
                                        now=now)
        said = cache.setdefault("passed", set())
        if by_number is not None and by_number not in said:
            said.add(by_number)
            print(f"not waiting for registry PR #{by_number}: it has the older number "
                  f"but was marked ready after this one (which was ready at "
                  f"{own['readySince']})")
    return blocker


def pr_merge_sha(pr: Dict[str, Any]) -> str:
    """The squash commit of a PR GitHub has already auto-merged, if any."""
    if str(pr.get("state") or "").upper() != "MERGED":
        return ""
    commit = pr.get("mergeCommit") or {}
    if isinstance(commit, dict):
        return str(commit.get("oid") or "")
    return str(commit)


def wait_for_pr_head(
    repo: Path,
    branch: str,
    local_head: str,
    *,
    deadline: float,
    poll_seconds: float,
) -> Dict[str, Any]:
    """Wait through GitHub's brief branch-ref to PR-view consistency gap."""
    while True:
        pr = current_pr(repo)
        if str(pr.get("headRefOid") or "") == local_head:
            return pr
        # Armed auto-merge can close the PR between the push and this read.
        # A closed PR's head is immutable and its branch may already be
        # deleted, so waiting for it to observe a later local ref can only
        # time out after a successful shipment.
        if pr_merge_sha(pr):
            return pr
        remote_head = remote_heads(repo).get(branch, "")
        if remote_head != local_head:
            raise CommandError(
                "the PR head changed outside this task's one-writer worktree"
            )
        if time.monotonic() >= deadline:
            raise CommandError("timed out waiting for GitHub to observe the pushed PR head")
        time.sleep(max(0.1, poll_seconds))


def settleable_conflicts(repo: Path) -> List[str]:
    """The conflicted paths this tool is allowed to settle itself.

    Empty when nothing is conflicted, and empty when *anything* conflicted is
    not a generated document, a set of names or the file that pins the rules
    fingerprint: a partial automatic resolution is worse than none, because
    it hands the author a half-merged tree that looks resolved.
    """
    unmerged = [
        line.strip()
        for line in git(repo, "diff", "--name-only", "--diff-filter=U").splitlines()
        if line.strip()
    ]
    if any(
        name not in REGENERATED_ON_MERGE
        and name not in MERGED_AS_NAME_SETS
        and name != RULES_PIN_FILE
        for name in unmerged
    ):
        return []
    return sorted(unmerged)


def merged_name_set(base: str, ours: str, theirs: str) -> Optional[str]:
    """The three-way merge of a one-line set of names, or None.

    A name is in the result when both sides have it, or when one side added
    it; a name either side removed is gone. That is the whole of a three-way
    merge of a set, and it is exact: no order of events gives another answer.

    None when any of the three texts is not the form this merge understands
    (one line, comma-separated, sorted, each name once, a newline at the end).
    A file that has grown comments or a second line is no longer something
    this function knows how to write back, and the conflict is the author's.
    """
    def names(text: str) -> Optional[Set[str]]:
        if not text.endswith("\n"):
            return None
        found = text[:-1].split(",")
        if found != sorted(set(found)):
            return None
        # A second line, a space or a comment is not a name, so this is also
        # what holds the text to one line.
        if not all(NAME_IN_A_SET.fullmatch(name) for name in found):
            return None
        return set(found)

    was, mine, yours = names(base), names(ours), names(theirs)
    if was is None or mine is None or yours is None:
        return None
    merged = (mine & yours) | (mine - was) | (yours - was)
    if not merged:
        return None
    return ",".join(sorted(merged)) + "\n"


def name_set_merges(repo: Path, conflicted: Sequence[str]) -> Optional[Dict[str, str]]:
    """Each conflicted set of names with its merged text, or None if any of
    them cannot be merged as a set: a form `merged_name_set` refuses, which
    includes the empty text a side that deleted the file shows as."""
    merges: Dict[str, str] = {}
    for name in conflicted:
        # The index holds the three versions of a conflicted path: the common
        # ancestor, this branch's, main's. Not `git()`: it strips the newline
        # the form is checked for.
        sides = [
            run(("git", "-C", str(repo), "show", f":{stage}:{name}"), check=False).stdout
            for stage in ("1", "2", "3")
        ]
        merged = merged_name_set(*sides)
        if merged is None:
            return None
        merges[name] = merged
    return merges


#: What stands in for the entries and for the pinned value while the rest of
#: `RULES_PIN_FILE` is merged. Neither is a line a Rust file can hold.
RULES_PIN_ENTRIES_HERE = "<<the entries above the rules fingerprint>>"
RULES_PIN_VALUE_HERE = "<<the rules fingerprint>>"


def rules_pin_parts(text: str) -> Optional[Tuple[List[str], int, int, int]]:
    """The lines of a version of `RULES_PIN_FILE`, with where the entries
    above the pinned assertion start and end and which line is the value.

    None when the text is not shaped as the file is: one assertion on
    `Rules::shipped().source_fingerprint()`, opened by `assert_eq!(` on the
    line before it and holding the value on the line after, under a run of
    comment lines.
    """
    lines = text.split("\n")
    asserted = [index for index, line in enumerate(lines) if line.strip() == RULES_PIN_ASSERTED]
    if len(asserted) != 1:
        return None
    at = asserted[0]
    if (
        at < 1
        or at + 1 >= len(lines)
        or lines[at - 1].strip() != "assert_eq!("
        or not RULES_PIN_VALUE.fullmatch(lines[at + 1].strip())
    ):
        return None
    start = at - 1
    while start > 0 and lines[start - 1].strip().startswith("//"):
        start -= 1
    return lines, start, at - 1, at + 1


def three_way_merge(base: str, ours: str, theirs: str, *, keep_both: bool = False) -> Optional[str]:
    """Git's merge of two texts over their common ancestor, or None if they
    conflict (or Git could not be asked).

    With `keep_both`, lines the two sides put at the same place do not
    conflict: both are kept, `ours` first.
    """
    with tempfile.TemporaryDirectory(prefix="civvis-merge-") as directory:
        names = []
        for name, text in (("ours", ours), ("base", base), ("theirs", theirs)):
            path = Path(directory) / name
            path.write_text(text, encoding="utf-8")
            names.append(str(path))
        try:
            merged = run(
                ("git", "merge-file", "-p", *(("--union",) if keep_both else ()), *names),
                check=False,
            )
        except CommandError:
            return None
    return merged.stdout if merged.returncode == 0 else None


def only_adds_lines(before: Sequence[str], after: Sequence[str]) -> bool:
    """Whether `after` is `before` with lines put in and none changed or taken out."""
    rest = iter(after)
    return all(line in rest for line in before)


def merged_rules_pin_file(base: str, ours: str, theirs: str) -> Optional[str]:
    """`RULES_PIN_FILE` with both sides' entries, the value left to be pinned.

    ★ TWO CHANGES TO THE RULES DATA ALWAYS CONFLICT HERE, AND THE ANSWER IS
    ALWAYS THE SAME. Each adds its entry under the last one and replaces the
    value, so Git sees two edits of the same lines. Whoever merged second
    resolved it by hand: keep both entries, then build the unit tests to
    learn the value for the two changes together. Neither step is a decision.

    It is settled only when it is exactly that. Each side's entries must be
    the ancestor's with lines added and none changed or removed: a side that
    rewrote an older entry is saying something about the history, and that is
    the author's to merge. (Added, not appended: an entry merged by hand has
    sometimes landed above the last one.) With the entries and the value set
    aside, the rest of the file must merge without a conflict of its own.
    Where both added at the same place, `main`'s entry comes first, since it
    landed first.
    """
    parts = [rules_pin_parts(text) for text in (base, ours, theirs)]
    if any(part is None for part in parts):
        return None
    entries = [lines[start:end] for lines, start, end, _ in parts]  # type: ignore[misc]
    if not only_adds_lines(entries[0], entries[1]) or not only_adds_lines(entries[0], entries[2]):
        return None
    # One line of text each, so that Git merges them as lines; `main`'s side
    # is given as the current one, which is the side `keep_both` puts first.
    together = three_way_merge(
        *("".join(line + "\n" for line in block) for block in (entries[0], entries[2], entries[1])),
        keep_both=True,
    )
    if together is None:
        return None

    def rest(part: Tuple[List[str], int, int, int]) -> str:
        lines, start, end, value = part
        return "\n".join(
            [*lines[:start], RULES_PIN_ENTRIES_HERE, *lines[end:value],
             RULES_PIN_VALUE.sub(RULES_PIN_VALUE_HERE, lines[value]), *lines[value + 1:]]
        )

    merged = three_way_merge(*(rest(part) for part in parts))  # type: ignore[arg-type]
    if (
        merged is None
        or merged.count(RULES_PIN_ENTRIES_HERE) != 1
        or merged.count(RULES_PIN_VALUE_HERE) != 1
    ):
        return None
    return merged.replace(RULES_PIN_ENTRIES_HERE, together.rstrip("\n"))


def settled_rules_pin(repo: Path) -> Optional[Tuple[str, str]]:
    """The settled text of a conflicted `RULES_PIN_FILE` and the value it
    pins, or None when the conflict is not one this tool may settle.

    The value is computed from the merged tree (`tools/rules_fingerprint.py`):
    `settleable_conflicts` has already established that no data file and
    nothing else the fingerprint reads is itself in conflict.
    """
    import rules_fingerprint

    sides = [
        run(("git", "-C", str(repo), "show", f":{stage}:{RULES_PIN_FILE}"), check=False).stdout
        for stage in ("1", "2", "3")
    ]
    merged = merged_rules_pin_file(*sides)
    if merged is None:
        return None
    try:
        value, _ = rules_fingerprint.fingerprint(repo)
    except rules_fingerprint.Unreadable:
        return None
    return merged.replace(RULES_PIN_VALUE_HERE, f'"{value}"'), value


def resolve_by_regenerating(repo: Path, conflicted: List[str]) -> None:
    """Rebuild the generated artifacts from the merged sources and stage them.

    ★★★★★ THE ONLY HOT CONFLICT CLASS THAT NEEDS NO JUDGEMENT. On 2026-08-19,
    35 of the 138 commits main took in a day touched `docs/eval_manifest.json`
    and 32 touched `docs/EVAL_STATUS.md` — the fourth and fifth most-edited
    paths in the repository, behind only `advanced.rs`, its tests and
    `elo.rs`. Both are pure functions of tracked source, both are appended to
    by every agent registering an evaluator arm, and every conflict in them
    has exactly one correct resolution: run the generator again. One pull
    request hit the same conflict on four consecutive ship attempts and
    resolved it four identical times by hand.

    ⚠ This is sound *because the source merged cleanly*. `settleable_conflicts`
    returns nothing unless every conflicted path is generated or a set of
    names (which is merged exactly before this runs), so the tree this
    regenerates from is the real merge of both branches' sources. Regenerating
    over a conflicted source file would silently publish one side's arms.

    ⚠ And it regenerates rather than choosing a side. The write is run, then
    the generator's own check, so a resolution that does not match what the
    merged source implies fails loudly instead of being committed.

    ⚠ A generator may rewrite more than the document that conflicted
    (`REGENERATION_ALSO_WRITES`). All of it is staged, and anything else the
    run changed stops the merge: a path nobody listed is not something to
    sweep into somebody's pull request.
    """
    commands = []
    for name in conflicted:
        command = REGENERATED_ON_MERGE[name]
        if command not in commands:
            commands.append(command)
    written = set(conflicted)
    for command in commands:
        written.update(REGENERATION_ALSO_WRITES.get(command, ()))
        check = REGENERATION_CHECKS.get(command, (command[0], "--check"))
        for argv in (command, check):
            # The generator reporting success is not the same as every
            # artifact it owns being current; so it is asked, after it wrote.
            done = run((sys.executable, str(repo / argv[0]), *argv[1:]), cwd=repo, check=False)
            if done.returncode:
                said = (done.stderr or done.stdout or "").strip().splitlines()
                raise CommandError(
                    f"`python3 {' '.join(argv)}` could not settle the conflict in "
                    + ", ".join(conflicted)
                    + f" ({said[-1] if said else 'no output'}); the merge is open in "
                    "this task worktree: finish it by hand, revalidate it, and run "
                    "ship again"
                )
    git(repo, "add", "--", *sorted(written))
    stray = [line for line in git(repo, "diff", "--name-only").splitlines() if line.strip()]
    if stray:
        raise CommandError(
            "regenerating " + ", ".join(conflicted) + " also changed "
            + ", ".join(stray) + ", which the generator is not known to write "
            "(`REGENERATION_ALSO_WRITES`); the merge is open in this task worktree"
        )
    still = [line for line in git(repo, "diff", "--name-only", "--diff-filter=U").splitlines() if line.strip()]
    if still:
        raise CommandError(
            "regenerating the generated documents left conflicts behind: " + ", ".join(still)
        )


def settle_merge_conflict(repo: Path, detail: str) -> None:
    """Finish a conflicted merge, or hand it back to the author.

    A conflict confined to generated documents, sets of names and the rules
    fingerprint is arithmetic, not a decision: merge the sets, keep both
    entries above the fingerprint and pin it again, rebuild the documents from
    the merged source, and commit. Anything else raises, with git's own
    message, exactly as it did before. See `resolve_by_regenerating`,
    `merged_name_set` and `merged_rules_pin_file`.
    """
    conflicted = settleable_conflicts(repo)
    sets = [name for name in conflicted if name in MERGED_AS_NAME_SETS]
    generated = [name for name in conflicted if name in REGENERATED_ON_MERGE]
    # Worked out before anything is written, so a set or a pin that cannot be
    # settled hands back the tree git left, not one this tool has half settled.
    merges = name_set_merges(repo, sets) if conflicted else None
    pin = settled_rules_pin(repo) if merges is not None and RULES_PIN_FILE in conflicted else None
    if merges is None or (RULES_PIN_FILE in conflicted and pin is None):
        raise CommandError(
            "latest main did not merge cleanly; resolve this task worktree, "
            f"revalidate it, and run ship again: {detail or 'merge conflict'}"
        )
    did: List[str] = []
    if pin:
        text, value = pin
        print(
            f"main advanced into a conflict on the rules fingerprint; keeping both entries "
            f"in {RULES_PIN_FILE} and pinning {value}"
        )
        (repo / RULES_PIN_FILE).write_text(text, encoding="utf-8")
        git(repo, "add", "--", RULES_PIN_FILE)
        did.append(f"kept both entries in {RULES_PIN_FILE} and pinned {value}")
    if merges:
        print(
            "main advanced into a conflict in a set of names; merging "
            + ", ".join(sets) + " as a set"
        )
        for name, text in merges.items():
            (repo / name).write_text(text, encoding="utf-8")
        git(repo, "add", "--", *sets)
        did.append("merged " + ", ".join(sets) + " as a set")
    if generated:
        print(
            "main advanced into a generated-document conflict; regenerating "
            + ", ".join(generated)
        )
        resolve_by_regenerating(repo, generated)
        did.append("regenerated " + ", ".join(generated))
    # The merge commit says a tool settled it, so a reader of the branch (and
    # a count of how often this runs) need not guess from the timing.
    message = repo / git(repo, "rev-parse", "--git-path", "MERGE_MSG")
    with message.open("a", encoding="utf-8") as out:
        out.write(f"\n{SETTLED_BY_SHIP} {'; '.join(did)}\n")
    git(repo, "commit", "--no-edit")


#: The check whose run `ship` may keep: the gate's one required name, which
#: reads every other job of its run before it concludes.
GATE_RUN_CHECK = "cargo-test"

#: The title of the notice in which that run names the `main` it was merged
#: with (`tools/ci_merged_base.py --notice`), and the job of the run that
#: pins it.
TESTED_MAIN_NOTICE = "tested-main"
TESTED_MAIN_JOB = "scope"

#: How many commits `main` may have taken since a head's gate run began for
#: `ship` to keep that run rather than merge `main` and start another. See
#: `keepable_gate` for where fifty comes from.
GATE_KEEP_LIMIT = 50


def gate_tested_main(
    rollup: Sequence[Dict[str, Any]], gate: Dict[str, Any]
) -> Optional[str]:
    """The `main` a gate run says it was merged with, or ``None``.

    Read from the run and not worked out from the clock. A pull request is
    tested as GitHub's merge of its head into `main`, and which `main` that
    was is recorded nowhere in the pull request or the run that an API
    returns; a job is the one place that knows, so one pins a notice to
    itself and this reads the notice back.

    The job that pins it is `scope`, not the gate's own. GitHub attaches a
    job's notices to its check run when the job ends, and `scope` ends within
    seconds of the run starting, so a gate that is still running can be read
    too. Every job of a workflow run checks out the same commit, so ``gate``
    is matched to its `scope` by the run in both addresses
    (`.../actions/runs/<run>/job/<job>`); a job's number is its check run's.

    Anything short of exactly one well-formed answer is ``None``: no
    address, no `scope` job in that run, a request that failed, a run from
    before the notice existed, two notices. ``None`` sends `ship` down the
    path it always took.
    """
    def address(row: Dict[str, Any]) -> str:
        return str(row.get("detailsUrl") or row.get("details_url") or "")

    run_id = check_run_id(gate)
    if not run_id:
        return None
    jobs = {
        match.group(1)
        for row in rollup
        if str(row.get("name") or "") == TESTED_MAIN_JOB
        and check_run_id(row) == run_id
        and (match := re.search(r"/job/(\d+)", address(row)))
    }
    if len(jobs) != 1:
        return None
    (job,) = jobs
    result = run(
        ("gh", "api",
         f"repos/{REPOSITORY}/check-runs/{job}/annotations?per_page=100"),
        check=False,
    )
    if result.returncode:
        return None
    try:
        notices = json.loads(result.stdout or "null")
    except ValueError:
        return None
    if not isinstance(notices, list):
        return None
    named = [
        str(notice.get("message") or "").strip()
        for notice in notices
        if isinstance(notice, dict) and notice.get("title") == TESTED_MAIN_NOTICE
    ]
    if len(named) != 1 or not re.fullmatch(r"[0-9a-f]{40}", named[0]):
        return None
    return named[0]


#: How long before a run began `main_before_run` reads `main`. The merge a run
#: tests is made as the run is: of 33 runs of 2026-12-24, 32 had tested the
#: newest `main` there was at that second and one the commit before it, which
#: was a second old.
RUN_MERGE_MARGIN = dt.timedelta(minutes=2)


def main_before_run(
    repo: Path, rollup: Sequence[Dict[str, Any]], gate: Dict[str, Any]
) -> Optional[str]:
    """A `main` no newer than the one a waiting gate run will test, or ``None``.

    ★ A LONG QUEUE MADE ITSELF LONGER. A run names the `main` it tests in its
    first job, and that job waits for a runner like any other: a median five
    minutes on the afternoon of 2026-12-24. Until it had run, `ship` took the
    run for one that cannot say, merged `main` and pushed, which cancelled the
    run and put a whole new one at the end of the queue. In the eight hours to
    18:35Z that day a merge of `main` cancelled 41 gate runs, 32 of them before
    that job was done; 24 of the 41 had no file in common with what `main` had
    taken since, 1 to 8 commits.

    So for a run whose first job is not done, the clock answers: `main` as it
    stood `RUN_MERGE_MARGIN` before the run began. An older `main` than the one
    tested can only make `keepable_gate` count more commits and more files, so
    it errs towards a new run. A run whose job is done and did not say is still
    one that cannot say.
    """
    run_id = check_run_id(gate)
    if not run_id:
        return None
    first = [row for row in rollup if str(row.get("name") or "") == TESTED_MAIN_JOB
             and check_run_id(row) == run_id]
    if not first or any(str(row.get("status") or "").upper() in {"", "COMPLETED"} for row in first):
        return None
    result = run(("gh", "api", f"repos/{REPOSITORY}/actions/runs/{run_id}", "--jq", ".created_at"),
                 check=False)
    try:
        began = dt.datetime.fromisoformat((result.stdout or "").strip().replace("Z", "+00:00"))
    except ValueError:
        return None
    if result.returncode or began.tzinfo is None:
        return None
    return git(repo, "rev-list", "-1", "--first-parent",
               f"--before={(began - RUN_MERGE_MARGIN).isoformat()}", "origin/main", check=False) or None


def keepable_gate(repo: Path, pr: Dict[str, Any], local_head: str) -> Optional[str]:
    """Why `ship` may keep the gate run this head already has, or ``None``.

    ★ `ship` USED TO PAY FOR THE GATE TWICE. Its first act was to merge `main`
    and push, and a push starts the gate from nothing, whatever the head
    before it had already passed. Of 60 pull requests shipped up to
    2026-12-13, 42 had a gate run on the head they arrived with. 35 were
    green, and from that merge of `main` to the squash they waited a median
    25.9 minutes for a second verdict on nearly the same tree (most of them
    under the gate of that week, 24.6 minutes; it is about twelve now); 6
    were still running, and the push cancelled them; one had failed.

    What the second run bought is a tree tested against a newer `main`. It is
    never the newest: `main` moves while the gate runs, and nothing waits for
    it (`base_staleness` explains why `strict` is off). Between `ship`'s merge
    and the squash, `main` took a median 3 commits over those 60 ships, 5 at
    the third quartile, 7 at the ninth decile and 10 at most. That is the
    distance this repository already merges at, and in the 700 pushes to
    `main` from 2026-12-04 to 12-13 the Rust gate failed on `main` once, on
    an apt mirror. No pair of changes that each passed alone failed together.

    So a run is kept when the tree it tested is no further from `main` than
    that, and by a narrower rule than the gate itself applies:

    - everything local is pushed, and GitHub sees no conflict;
    - the head's newest gate run is green or still running, and no other
      required check has failed on this head or is missing from it;
    - the run says which `main` it tested (`gate_tested_main`), or is still
      waiting to (`main_before_run`), that commit is on `main`, and `main` has
      taken at most `GATE_KEEP_LIMIT` commits since;
    - none of those commits touches a file this task changes. The gate has
      no such rule; it is here because two changes to one file are where a
      combination nobody tested is likeliest to matter.

    Replayed over the 60 ships with the run's start taken five minutes early
    and a limit of six commits, 13 qualify (10 green, 3 running). A kept green
    run turns the wait for the gate, about twelve minutes on the Rust lane,
    into the wait for the policy check, about two.

    ★ THE LIMIT WAS SIX, AND SIX WAS A GUESS: the ninth decile of the
    distance above, as far as this repository was already known to merge at
    and no further. What a longer distance costs did not have to be guessed,
    because until this rule every `ship` re-tested. From 2026-12-05 to 12-13
    the gate ran 200 times on nothing but a merge of `main` into a head it
    had already passed, and by the second rule above they divide like this:

        `main` had changed          runs   commits of `main`   failed for what
                                           they added          the merge joined
        none of the task's files      95        1,676                0
        one of the task's files      105        3,230                3

    (Seventeen more ended red on the advisory page tests alone, which hold
    nothing back and were failing on `main` itself; two were cancelled.) The
    three were a web asset that a Rust test pins, the gene ranking's
    generated documents, and the anchor's pinned play after another rules
    change. Each was a combination nobody had tested, and each was in a file
    both sides had changed, so the file rule is the one doing the work.

    With no file in common nothing failed at any distance: 46 runs within six
    commits, 38 from seven to fifty, 11 from 51 to 150. The limit is fifty
    because past it there are eleven runs, too few to say; within it there
    are 84, over 856 commits of `main`. In the last 36 hours of that period,
    36 runs were of a head seven to fifty commits behind with no file in
    common: the ones a limit of six still sends back through the gate.

    A kept run costs nothing in what is checked afterwards: the squash still
    runs the whole gate on `main`, and `collaboration-policy` and
    `overwrite-guard` still run again when the pull request is marked ready.
    `ship --merge-main` takes the old path regardless.
    """
    if str(pr.get("headRefOid") or "") != local_head:
        return None
    if str(pr.get("mergeStateStatus") or "").upper() == "DIRTY":
        return None
    rollup = pr.get("statusCheckRollup") or []

    def started(row: Dict[str, Any]) -> str:
        return str(row.get("startedAt") or row.get("started_at") or "")

    # The policy check is left out: marking ready starts it again, and `ship`
    # waits for that run whatever the draft's said. A draft without a check
    # that begins when it is ready lacks nothing yet.
    present = {str(row.get("name") or row.get("context") or "") for row in rollup}
    begins = STARTED_BY_READY - present if pr.get("isDraft") else frozenset()
    others = [name for name in REQUIRED_CHECKS
              if name != "collaboration-policy" and name not in begins]
    if any(name not in present for name in others):
        # A check with no run on this head never gets one unless something
        # is pushed, and `ship` would wait for it until it timed out.
        return None
    state, _ = required_check_state(rollup, required=others)
    if state not in {"success", "pending"}:
        return None
    runs = [row for row in rollup if str(row.get("name") or "") == GATE_RUN_CHECK]
    if not runs:
        return None
    newest = max(runs, key=started)
    tested = gate_tested_main(rollup, newest) or main_before_run(repo, rollup, newest)
    if not tested or not ref_contains(repo, tested, "origin/main"):
        return None
    try:
        taken = int(git(repo, "rev-list", "--count", f"{tested}..origin/main"))
        behind = int(git(repo, "rev-list", "--count", "HEAD..origin/main"))
    except (CommandError, ValueError):
        return None
    if taken > GATE_KEEP_LIMIT or behind >= STALE_BASE_LIMIT:
        return None
    if taken:
        try:
            theirs = set(git(repo, "diff", "--no-renames", "--name-only",
                             tested, "origin/main").splitlines())
            ours = set(git(repo, "diff", "--no-renames", "--name-only",
                           "origin/main...HEAD").splitlines())
        except CommandError:
            return None
        if not ours or not theirs or theirs & ours:
            return None
    verdict = "passed" if state == "success" else "is running"
    if not taken:
        return f"its gate {verdict} against the main that is still current"
    return (
        f"its gate {verdict} against main {taken} commit"
        f"{'' if taken == 1 else 's'} ago, none of which touches this task's files"
    )


def shared_rust_type(repo: Path, rollup: Sequence[Dict[str, Any]]) -> Optional[str]:
    """Look for separate changes to a Rust definition and a use of that type.

    #10743 added a Tile field while #10740 added an exhaustive pattern for
    Tile in the same file. Git merged them cleanly and main stopped building.
    Look for that combination in either order, once the gate has finished.
    This is a hint to retest, limited to named types in diff hunk headings
    and explicit uses on changed lines. The compiler decides the result.
    """
    def paths(span: str) -> Set[str]:
        return set(git(repo, "diff", "--no-renames", "--name-only", "--diff-filter=M",
                       span, "--", "*.rs").splitlines())

    ours = paths("origin/main...HEAD")
    if not ours:
        return None
    shared = ours & paths("HEAD...origin/main")
    if not shared:
        return None

    def edits(span: str, path: str) -> Tuple[Set[str], Set[str]]:
        patch = git(repo, "diff", "--no-renames", "--no-color", "--no-ext-diff",
                    "--no-textconv", "-U0", span, "--", f":(literal){path}")
        types = set(re.findall(
            r"^@@ .* @@ (?:pub(?:\([^)]+\))? )?(?:struct|enum)\s+(\w+)", patch, re.M))
        lines = "\n".join(line[1:] for line in patch.splitlines()
                          if line.startswith(("+", "-")) and not line[1:].lstrip().startswith("//"))
        return types, set(re.findall(r"\b([A-Z]\w*)\s*(?:\{|::)", lines))

    # Only ask GitHub for the tested revision when both touched the same
    # source. Without a notice use the branch point as a conservative bound.
    runs = [row for row in rollup if row.get("name") == GATE_RUN_CHECK]
    newest = max(runs, key=lambda r: str(r.get("startedAt") or r.get("started_at") or ""),
                 default=None)
    tested = gate_tested_main(rollup, newest) if newest else None
    span = "HEAD...origin/main"
    if tested and ref_contains(repo, tested, "origin/main"):
        span = f"{tested}..origin/main"
    for path in sorted(shared):
        definitions, uses = edits("origin/main...HEAD", path)
        main_definitions, main_uses = edits(span, path)
        overlap = (definitions & main_uses) | (main_definitions & uses)
        if overlap:
            return f"{min(overlap)} in {path}"
    return None


def failed_on_older_main(repo: Path, pr: Dict[str, Any]) -> bool:
    """Whether a required check failed on this head and `main` has moved since.

    A ready pull request is resumed on the head it has, and a check that has
    failed there stays failed: a re-run tests the merge commit it first tested.
    So when the fault was `main`'s and `main` has mended it, shipping again only
    read the old failure. Publication #8682 did that from 07:50Z to 10:49Z on
    2026-12-23, over a test that #8773 had to fix, with two finished batches
    waiting behind it. With nothing new on `main` the failure stands.
    """
    if ref_contains(repo, "origin/main"):
        return False
    return required_check_state(pr.get("statusCheckRollup") or [])[0] == "failed"


def merge_current_main(repo: Path) -> bool:
    """Integrate a newly advanced main, and leave compiling it to the gate.

    Once this ran the whole `cargo test` here, and from 2026-08 to 2026-12 a
    `cargo check` of the merged result, for the names and types a clean merge
    can still break. ★ THE GATE READS THE SAME TREE FOR THE SAME THING AT ONCE:
    `rust-warnings` has its answer about two minutes after the push, nothing
    merges without it, and `ship` stops on it by name. Here the check was a
    build from nothing in nearly every task worktree: 33 to 123 s in the eight
    ships timed on the fleet's fastest machine, longer on its laptops, and
    half a gigabyte of `target/` each. It was there to save a failure its gate
    run, and none of the thirty or so ships whose output was still on that
    machine had been stopped by it. In the 24 hours to 2026-12-24 12:40Z five
    gate runs, on four branches, had a tree that did not compile: it had
    stopped none of those either.
    """
    fetch_main(repo)
    if ref_contains(repo, "origin/main"):
        return False
    print("main advanced; merging it")
    merged = run(
        ("git", "-C", str(repo), "merge", "--no-edit", "origin/main"),
        check=False,
    )
    if merged.returncode:
        settle_merge_conflict(repo, (merged.stderr or merged.stdout or "").strip())
    git(repo, "diff", "--check", "origin/main...")
    return True


def local_deploy_root(repo: Path) -> Optional[Path]:
    common = common_git_dir(repo)
    root = common.parent
    return root if (root / "target" / "spectator" / "build.json").is_file() else None


def live_status_commit(url: str, timeout: float = 5.0) -> str:
    try:
        with urllib.request.urlopen(url, timeout=timeout) as response:
            payload = json.load(response)
    except (OSError, ValueError, urllib.error.URLError):
        return ""
    return str(payload.get("commit") or "") if isinstance(payload, dict) else ""


def live_status_answers(url: str, timeout: float = 5.0) -> bool:
    """Whether anything is LISTENING at ``url`` — a different question from what
    revision it reports.

    ``live_status_commit`` returns ``""`` for a refused connection and for a
    server that answered without a commit, and the wait loop could not tell
    those apart. They are opposite situations: a server that is up and stale is
    still building and waiting is exactly right, while a port with nothing
    behind it will never answer however long anyone waits.

    An HTTP error status still counts as answering — something is there.
    ``HTTPError`` is a subclass of both ``URLError`` and ``OSError``, so it has
    to be caught first or a live server returning 503 reads as absent.
    """
    try:
        with urllib.request.urlopen(url, timeout=timeout):
            return True
    except urllib.error.HTTPError:
        return True
    except (OSError, urllib.error.URLError):
        return False


def deployed_commit_covers(repo: Path, deployed: str, merged_sha: str) -> bool:
    if not deployed:
        return False
    if merged_sha.startswith(deployed) or deployed.startswith(merged_sha):
        return True
    resolved = git(repo, "rev-parse", "--verify", deployed, check=False)
    return bool(resolved) and ref_contains(repo, merged_sha, resolved)


def wait_for_local_live_build(
    repo: Path,
    merged_sha: str,
    *,
    url: str,
    timeout_seconds: float,
    poll_seconds: float,
) -> bool:
    if local_deploy_root(repo) is None or timeout_seconds <= 0:
        print("no local production spectator detected; merge is complete")
        return False
    # ⚠⚠ THE GUARD ABOVE READS A DIRECTORY, NOT A SERVER. `local_deploy_root`
    # only says this clone is a production host, so on a host where the
    # exhibition is deliberately stopped -- all CIVVIS automation was disabled
    # at operator request on 2026-07-31 and the keeper LaunchAgent is not loaded
    # -- every merge polled a port with nothing behind it for the full
    # `--live-timeout-seconds`, ten minutes by default, and then printed a
    # warning about a service that was switched off on purpose. A warning that
    # fires on every merge is one nobody reads.
    #
    # Nothing listening and answering-but-stale are opposite situations: the
    # second is a spectator still building, which is what the timeout is FOR.
    # So probe reachability first, and only there give up early.
    #
    # ⚠ Not on a single probe. `ship` runs at exactly the moment a spectator may
    # be restarting onto the new revision, so a refused connection in that
    # instant is expected. Give it a short grace to appear before concluding it
    # is not running at all -- ten minutes becomes half a minute, not zero.
    grace = min(LIVE_PRESENCE_GRACE_S, timeout_seconds)
    present_by = time.monotonic() + grace
    while not live_status_answers(url):
        if time.monotonic() >= present_by:
            print(
                f"nothing is listening at {url} after {grace:.0f}s; the "
                "production spectator is not running, so there is no live "
                "revision to confirm. Merge is complete."
            )
            return False
        time.sleep(max(0.1, min(poll_seconds, 2.0)))
    print(f"waiting for the production spectator at {url} to run {merged_sha[:7]}")
    deadline = time.monotonic() + timeout_seconds
    while time.monotonic() < deadline:
        deployed = live_status_commit(url)
        if deployed_commit_covers(repo, deployed, merged_sha):
            print(f"production spectator is live on {deployed}")
            return True
        time.sleep(max(0.1, poll_seconds))
        fetch_main(repo)
    print(
        "production spectator did not confirm the merged revision before the "
        "live-build timeout"
    )
    return False


def _target_in_use(target: Path) -> bool:
    """True if any live process references `target` (fails closed if ps fails)."""
    resolved = str(target.resolve())
    ps_bin = "/bin/ps" if os.path.exists("/bin/ps") else (shutil.which("ps") or "ps")
    try:
        ps = subprocess.run([ps_bin, "-axo", "command="], capture_output=True, text=True, timeout=10)
    except (OSError, subprocess.SubprocessError):
        return True
    if ps.returncode != 0 or not ps.stdout:
        return True
    if resolved in ps.stdout or str(target) in ps.stdout:
        return True
    lsof_bin = "/usr/sbin/lsof" if os.path.exists("/usr/sbin/lsof") else shutil.which("lsof")
    if lsof_bin:
        try:
            lsof = subprocess.run([lsof_bin, "-n", "-P", "-d", "cwd,txt", "-Fn"],
                                  capture_output=True, text=True, timeout=10)
        except (OSError, subprocess.SubprocessError):
            return True
        if not lsof.stdout:
            return True
        for line in lsof.stdout.splitlines():
            if not line.startswith("n/"):
                continue
            opened = os.path.realpath(line[1:])
            if opened == resolved or opened.startswith(resolved + "/"):
                return True
    return False


def prune_merged_worktree_target(repo: Path) -> bool:
    """Delete `target/` in a clean, merged linked task worktree to reclaim build cache.

    Leaves the worktree directory itself in place so the caller's shell cwd
    remains valid, and never touches the primary clone, the managed main
    worktree, a dirty worktree, or a cache referenced by a live process.
    """
    target = repo / "target"
    if not target.is_dir() or target.is_symlink():
        return False
    # Linked worktrees have a `.git` file; the primary clone has a `.git` dir.
    if not (repo / ".git").is_file():
        return False
    try:
        if repo.resolve() == main_worktree(repo).resolve():
            return False
    except CommandError:
        return False
    if git(repo, "status", "--porcelain", check=False):
        return False
    if _target_in_use(target):
        return False
    shutil.rmtree(target, ignore_errors=True)
    if not target.exists():
        print(f"pruned merged worktree build cache: {target}")
        return True
    return False


def finish_ship(
    repo: Path,
    *,
    number: int,
    branch: str,
    merged_sha: str,
    live_url: str,
    live_timeout_seconds: float,
    poll_seconds: float,
) -> int:
    """Clean up and verify a PR merged manually or by armed auto-merge."""
    if not merged_sha:
        raise CommandError(f"merged PR #{number} did not report its merge commit")
    print(f"PR #{number} squash-merged as {merged_sha[:7]}")
    deletion = run(
        ("git", "-C", str(repo), "push", "origin", "--delete", branch),
        check=False,
    )
    if deletion.returncode:
        print("remote branch was already deleted or could not be deleted")
    fetch_main(repo)
    try:
        prune_merged_worktree_target(repo)
    except (CommandError, OSError):
        pass
    wait_for_local_live_build(
        repo,
        merged_sha,
        url=live_url,
        timeout_seconds=live_timeout_seconds,
        poll_seconds=poll_seconds,
    )
    # Merged is not published. When the publish is failing, the change that
    # just merged will not be on civvis.ai until it is repaired, and the
    # session most likely to go and look for it there is this one.
    for line in site_not_publishing():
        print(line)
    return 0


_MERGE_AUTHOR_EMAIL: Optional[str] = None


def merge_author_email() -> str:
    """The address a squash merge made from here is authored with.

    GitHub authors a squash merge with the merging account's *primary* address
    unless it is told another, and until 2026-12-11 that put a personal mailbox
    on every commit `main` gained (6,800 of them). The account's own noreply
    address, `<number>+<login>@users.noreply.github.com`, credits the same
    account and says nothing else. "" when GitHub cannot be asked who is
    signed in; the merge then goes ahead as it always did. Asked through
    GraphQL, as the merge is, which has an hourly limit of its own.
    """
    global _MERGE_AUTHOR_EMAIL
    if _MERGE_AUTHOR_EMAIL is None:
        asked = subprocess.run(
            ("gh", "api", "graphql", "-f", "query={viewer{databaseId login}}", "--jq",
             '.data.viewer | "\\(.databaseId)+\\(.login)@users.noreply.github.com"'),
            text=True, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, check=False,
        )
        answer = asked.stdout.strip() if asked.returncode == 0 else ""
        _MERGE_AUTHOR_EMAIL = (
            answer if re.fullmatch(r"[0-9]+\+[A-Za-z0-9-]+@users\.noreply\.github\.com", answer) else ""
        )
    return _MERGE_AUTHOR_EMAIL


def squash_message(pr: Dict[str, Any]) -> Optional[Tuple[str, str]]:
    """The title and body `main` records for this pull request, or None when
    the caller never read them (GitHub then writes its default).

    They are what GitHub writes by default, the title with the number and the
    description, and they are passed for what the default adds. To a squash it
    appends a `Co-authored-by` trailer for every commit author who is not the
    merging account: the name and address a clone commits under, copied onto
    `main`. 19 of the 41 commits merged in the six hours after 2026-12-11
    carried one that named somebody. A message that is passed is recorded as
    it is. Both parts go through `public_identifier`, because a description
    written before the IDs were neutral still quotes them.
    """
    title = str(pr.get("title") or "").strip()
    if not title or not pr.get("number"):
        return None
    body = str(pr.get("body") or "").replace("\r\n", "\n").strip()
    return public_identifier(f"{title} (#{int(pr['number'])})"), public_identifier(body)


def squash_merge_with_author(number: int, local_head: str,
                             message: Optional[Tuple[str, str]] = None) -> Optional[Dict[str, Any]]:
    """Squash-merge through GraphQL, the one merge call that takes the author's
    address (REST's `PUT .../merge` has no field for it). The reply is shaped as
    REST's, so the caller reads either. None when the address is unknown or
    GitHub refuses the call, and the caller falls back to REST."""
    email = merge_author_email()
    if not email:
        return None
    node = subprocess.run(
        ("gh", "pr", "view", str(number), "--repo", REPOSITORY, "--json", "id", "--jq", ".id"),
        text=True, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, check=False,
    )
    if node.returncode or not node.stdout.strip():
        return None
    worded = ("", "", ())
    if message:
        worded = (", $headline: String!, $body: String!",
                  ", commitHeadline: $headline, commitBody: $body",
                  ("-f", f"headline={message[0]}", "-f", f"body={message[1]}"))
    query = (
        f"mutation($id: ID!, $oid: GitObjectID!, $email: String!{worded[0]}) {{ "
        "mergePullRequest(input: {pullRequestId: $id, expectedHeadOid: $oid, "
        f"mergeMethod: SQUASH, authorEmail: $email{worded[1]}}}) "
        "{ pullRequest { merged mergeCommit { oid } } } }"
    )
    merged = subprocess.run(
        ("gh", "api", "graphql", "-f", f"query={query}", "-f", f"id={node.stdout.strip()}",
         "-f", f"oid={local_head}", "-f", f"email={email}", *worded[2]),
        text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE, check=False,
    )
    if merged.returncode:
        return None
    try:
        pull = json.loads(merged.stdout)["data"]["mergePullRequest"]["pullRequest"]
    except (ValueError, KeyError, TypeError):
        return None
    return {"merged": bool(pull.get("merged")), "sha": (pull.get("mergeCommit") or {}).get("oid") or ""}


def merge_pr_or_observe_auto_merge(
    repo: Path, *, number: int, local_head: str,
    message: Optional[Tuple[str, str]] = None,
) -> Optional[str]:
    """Squash-merge a green PR, accepting auto-merge that wins the same race.

    Auto-merge is armed after the local required checks finish. GitHub can
    land the PR between our successful-check poll and this
    explicit merge request.  A 405 in that interval is either a successful
    shipment or a brief propagation gap; re-read the PR, then let the caller
    poll again rather than reporting a false failure.
    """
    merge_result = (squash_merge_with_author(number, local_head, message) if message
                    else squash_merge_with_author(number, local_head))
    if not (isinstance(merge_result, dict) and merge_result.get("merged")):
        # Either the address could not be had, or GitHub refused: the plain
        # merge is what tells a real rejection from one that auto-merge won.
        request: Dict[str, Any] = {"merge_method": "squash", "sha": local_head}
        if message:
            request.update(commit_title=message[0], commit_message=message[1])
        merge_result = gh_api_write(
            "PUT",
            f"repos/{REPOSITORY}/pulls/{number}/merge",
            request,
            check=False,
        )
    if isinstance(merge_result, dict) and merge_result.get("merged"):
        merged_sha = str(merge_result.get("sha") or "")
        if merged_sha:
            return merged_sha

    # The API's non-success response is ambiguous: an actual rejection and an
    # auto-merge that completed a moment earlier both return here.  The PR is
    # authoritative for which happened.
    merged_sha = pr_merge_sha(current_pr(repo))
    if merged_sha:
        return merged_sha

    if merge_result is None:
        return None

    message = (
        str(merge_result.get("message") or "unknown reason")
        if isinstance(merge_result, dict)
        else "the merge request did not complete"
    )
    raise CommandError("GitHub refused the green squash merge: " + message)


class Landed(Exception):
    """The pull request `ship` watches is merged, by `ship` or by GitHub."""

    def __init__(self, number: int, merged_sha: str) -> None:
        super().__init__(f"PR #{number} is merged as {merged_sha[:7]}")
        self.number = number
        self.merged_sha = merged_sha


class Shipment:
    """One finished pull request on its way to `main`.

    `carry` is the whole of it. It goes round two steps until the pull request
    is merged, or a `CommandError` says why it will not be:

    * `offer_head` sees that GitHub has a head to test, with `main` merged in
      unless the head it already has is worth keeping;
    * `watch` looks at that head until its checks have passed and it is merged,
      or until `main` has to be merged here once more.

    Auto-merge may be armed, so GitHub can merge the pull request between any
    two requests. `see` is therefore the one way in for what GitHub says of it.
    """

    def __init__(self, root: Path, branch: str, args: argparse.Namespace) -> None:
        self.root = root
        self.branch = branch
        self.poll_seconds: float = args.poll_seconds
        self.merge_main = bool(getattr(args, "merge_main", False))
        self.pr: Dict[str, Any] = {}
        self.local_head = ""
        # `--timeout-seconds` is spent only while no check is at work
        # (`checks_at_work`), and never past the second of these.
        self.budget = max(1.0, args.timeout_seconds)
        self.deadline = time.monotonic() + self.budget
        self.last_deadline = time.monotonic() + max(self.budget, SHIP_WATCH_LIMIT_SECONDS)
        # The earliest start a check's run may have to count for this head.
        self.ready_thresholds: Dict[str, str] = {}
        self.auto_merge_armed = False
        self.registry_turns: Dict[str, Any] = {}
        # Checks without a verdict: since when, and how often run again.
        self.retryable_since: Dict[Tuple[str, str], float] = {}
        self.rerun_attempts: Dict[str, int] = collections.Counter()
        self.waiting_on: List[str] = []
        self.waiting_since = time.monotonic()

    # --- What GitHub says -------------------------------------------------

    def ask(self) -> Dict[str, Any]:
        """The pull request now, or once GitHub answers requests again."""
        while True:
            try:
                return current_pr(self.root)
            except CommandError as error:
                if (not LIMIT_REACHED.search(str(error))
                        or time.monotonic() + LIMIT_WAIT_SECONDS >= self.last_deadline):
                    raise
            print("GitHub's hourly limit of requests is used up; asking again in "
                  f"{LIMIT_WAIT_SECONDS / 60:.0f} minutes", flush=True)
            time.sleep(LIMIT_WAIT_SECONDS)
            # Time in which nothing could be seen is not time the checks took.
            self.deadline = min(self.last_deadline, self.deadline + LIMIT_WAIT_SECONDS)

    def see(self, pr: Dict[str, Any]) -> None:
        """Go by `pr` from here on, or end here if it says it is merged."""
        self.pr = pr
        merged_sha = pr_merge_sha(pr)
        if merged_sha:
            raise Landed(int(pr["number"]), merged_sha)

    def look(self) -> None:
        self.see(self.ask())

    def look_at_own_head(self) -> None:
        """Look, and stop unless the head there is the one this task pushed."""
        self.look()
        if str(self.pr.get("state") or "").upper() != "OPEN":
            raise CommandError("the PR closed before ship completed")
        if str(self.pr.get("headRefOid") or "") != self.local_head:
            raise CommandError("the PR head changed outside this task's one-writer worktree")

    def check_state(self) -> Tuple[str, List[str]]:
        return required_check_state(
            self.pr.get("statusCheckRollup") or [], minimum_started=self.ready_thresholds)

    def rest(self, names: List[str]) -> None:
        """Leave the checks being waited for alone until the next look."""
        if names != self.waiting_on:
            self.waiting_on, self.waiting_since = names, time.monotonic()
        # Never so long that the budget runs out between two looks.
        time.sleep(min(next_look(self.poll_seconds, time.monotonic() - self.waiting_since),
                       max(0.1, self.poll_seconds, self.budget / 2)))

    # --- From the worktree to a merge -------------------------------------

    def carry(self) -> Landed:
        """Bring the pull request to `main`, and say what it became there."""
        first = True
        try:
            while True:
                self.offer_head(first)
                self.watch()
                first = False
                self.ready_thresholds.clear()
        except Landed as landed:
            return landed

    def offer_head(self, first: bool) -> None:
        """See that GitHub tests this worktree's head, and may merge it."""
        if time.monotonic() >= self.deadline:
            raise CommandError("timed out waiting for the task to reach main")
        # Auto-merge may have fired after the preceding poll. Detect that
        # before comparing commit ancestry: a squash commit deliberately does
        # not contain the task branch's commits, so ancestry cannot identify
        # this successful terminal state.
        self.look()
        self.local_head = git(self.root, "rev-parse", "HEAD")
        # Keep a head once. A conflict, a very old base or an untested
        # Rust type change brings us back here to take in main.
        if not (first and not self.merge_main and self.keeps_head()):
            merged_main = merge_current_main(self.root)
            if merged_main and git(self.root, "status", "--porcelain"):
                raise CommandError("main integration left unexpected worktree changes")
            git(self.root, "diff", "--check", "origin/main...")
            git(self.root, "push", "origin", f"HEAD:{self.branch}")
            self.local_head = git(self.root, "rev-parse", "HEAD")
        self.see(wait_for_pr_head(
            self.root,
            self.branch,
            self.local_head,
            deadline=self.deadline,
            poll_seconds=self.poll_seconds,
        ))
        errors = ship_errors(self.root, self.pr, self.branch)
        if errors:
            raise CommandError("; ".join(errors))
        if self.pr.get("isDraft"):
            self.mark_ready()

    def keeps_head(self) -> bool:
        """Whether the head GitHub has is to be tested as it stands.

        A fresh invocation after a network failure must rejoin the ready
        head's gate, just as `watch` stays with it when main advances: merging
        here cancels that head's CI and starts its full gate again. The same,
        and for the same reason, for a head (a draft's, usually) whose gate
        run is still worth having: see `keepable_gate`.
        """
        number = self.pr["number"]
        if (self.pr.get("isDraft") is False
                and str(self.pr.get("headRefOid") or "") == self.local_head):
            if not failed_on_older_main(self.root, self.pr):
                print(f"resuming ready PR #{number} on its existing head")
                return True
            print(f"a required check failed on PR #{number}'s head and main has "
                  "moved since: taking main in for a new run")
        kept = keepable_gate(self.root, self.pr, self.local_head)
        if kept:
            print(f"keeping the gate run PR #{number}'s head already has: {kept}")
        return bool(kept)

    def mark_ready(self) -> None:
        # Permit a small skew among GitHub's own clocks while still excluding
        # earlier draft policy runs from the ready-for-review gate.
        threshold = github_now(self.root) - dt.timedelta(seconds=5)
        self.ready_thresholds["collaboration-policy"] = threshold.isoformat().replace(
            "+00:00", "Z"
        )
        run(
            ("gh", "pr", "ready", str(self.pr["number"]), "--repo", REPOSITORY),
            cwd=self.root,
        )
        print(f"PR #{self.pr['number']} is ready; waiting for required checks")

    def watch(self) -> None:
        """Look at the head until it is merged (`Landed`). Returns when only a
        merge of `main` in this worktree can take it further."""
        while True:
            if time.monotonic() >= self.deadline:
                self.stop_watching()
            self.look_at_own_head()
            fetch_main(self.root)
            # Auto-merge can fire during the fetch itself. Re-read the PR
            # before trying to update a branch GitHub may just have deleted.
            self.look_at_own_head()
            registry_blocker = self.older_registry_turn()
            if not registry_blocker and not ref_contains(self.root, "origin/main"):
                # `main` advancing while the gate runs is the NORMAL state of a
                # busy trunk, not a problem this loop must fix. Refreshing the
                # head here — server-side or locally — pushes a new commit,
                # which trips `cancel-in-progress` and restarts the ~7-minute
                # gate from zero; while `main` takes a merge every few minutes
                # the PR can then never converge. On 2026-08-06, 58 of 133
                # cargo-test runs (44%) were cancelled exactly this way.
                # Doing nothing is safe by design: branch protection runs with
                # `strict: false` (see `base_staleness`), armed auto-merge
                # lands a green run even when the head trails the trunk, and
                # the gate on `main` tests the actual squash result. Only two
                # cases need a fresh head while checks are still running:
                if str(self.pr.get("mergeStateStatus") or "").upper() == "DIRTY":
                    # A textual conflict. GitHub can neither auto-merge nor
                    # update-branch this; only a real merge in the worktree
                    # resolves it, which is what `offer_head` does.
                    print("main advanced into a conflict; merging locally")
                    return
                behind = int(
                    git(self.root, "rev-list", "--count", "HEAD..origin/main") or "0"
                )
                if behind >= STALE_BASE_LIMIT:
                    if not self.updated_by_github(behind):
                        return
                    time.sleep(self.poll_seconds)
                    continue
            if self.act_on_checks(registry_blocker):
                return

    def stop_watching(self) -> None:
        """Say what the checks have come to now that the time is up.

        An observation timeout is not evidence that a replacement run is
        absent. Re-read the verdict, but do not dispatch a retry merely
        because this observer's budget expired.
        """
        self.look()
        state, names = self.check_state()
        if state == "retryable":
            raise CommandError(
                "timed out while "
                + ", ".join(names)
                + " awaited a replacement or retry; resume watching "
                f"PR #{self.pr['number']} on this head"
            )
        if state == "failed":
            self.refuse(names)
        raise CommandError(
            "timed out waiting for required checks ("
            + (", ".join(names) or "none outstanding")
            + ")"
            + (
                "; auto-merge is armed and merges this PR when they pass"
                if self.auto_merge_armed
                else "; auto-merge is NOT armed, so this PR needs a look"
            )
        )

    def older_registry_turn(self) -> Optional[int]:
        """The registry pull request this one has to wait for, if there is one."""
        blocker = registry_turn_blocker(self.root, self.pr, self.registry_turns)
        if blocker and self.pr.get("autoMergeRequest"):
            # Disable only the merge request, never the head or its CI.
            # Otherwise a previously armed request could bypass this turn.
            disabled = run(
                ("gh", "pr", "merge", str(self.pr["number"]), "--repo", REPOSITORY,
                 "--disable-auto"), cwd=self.root, check=False
            )
            if disabled.returncode:
                self.see(current_pr(self.root))
                raise CommandError("could not suspend auto-merge for the older registry turn")
            self.auto_merge_armed = False
        return blocker

    def updated_by_github(self, behind: int) -> bool:
        """Have GitHub merge `main` into a head too far behind it.

        Past the same limit that makes `base_staleness` a refusal: a merge
        from here would be a tree no CI run has even approximated. Refresh
        through GitHub so the reset gate runs on the exact merge result.
        """
        print(
            f"branch is {behind} commits behind main; "
            "updating the PR branch through GitHub"
        )
        updated = gh_api_write(
            "PUT",
            f"repos/{REPOSITORY}/pulls/{self.pr['number']}/update-branch",
            {},
            check=False,
        )
        if updated is None:
            print("GitHub could not update the branch; merging locally")
            return False
        git(self.root, "fetch", "origin", self.branch)
        git(self.root, "merge", "--ff-only", f"origin/{self.branch}")
        self.local_head = git(self.root, "rev-parse", "HEAD")
        self.ready_thresholds.clear()
        return True

    # --- What the checks have come to ---------------------------------------

    def act_on_checks(self, registry_blocker: Optional[int]) -> Optional[str]:
        """Merge, wait or stop. Return a reason if a new head is needed."""
        rollup = self.pr.get("statusCheckRollup") or []
        state, names = self.check_state()
        if state == "failed":
            self.refuse(names)
        # A job the gate reads has failed while the gate is still at
        # work: the verdict is in, eleven minutes before it is announced.
        doomed = doomed_checks(rollup)
        if doomed:
            self.refuse(doomed)
        if state == "retryable":
            self.recover(names)
            self.rest(names)
            return
        self.retryable_since.clear()
        if (state == "success" and not registry_blocker
                and not self.auto_merge_armed and not self.pr.get("autoMergeRequest")):
            overlap = shared_rust_type(self.root, rollup)
            if overlap:
                if checks_at_work(rollup):
                    self.deadline = min(self.last_deadline, time.monotonic() + self.budget)
                    self.rest(["checks before retesting " + overlap])
                    return None
                print(f"untested change to the definition and use of {overlap},"
                      " merging main to test them together")
                return overlap
        if state == "success":
            if registry_blocker:
                print(f"waiting for older ready registry PR #{registry_blocker}")
            else:
                self.merge()
            time.sleep(max(0.1, self.poll_seconds))
            return
        if checks_at_work(rollup):
            self.deadline = min(self.last_deadline, time.monotonic() + self.budget)
        print("waiting on: " + ", ".join(names))
        self.rest(names)

    def refuse(self, names: List[str]) -> None:
        explain_failed_checks(self.pr.get("statusCheckRollup") or [])
        raise CommandError("required checks failed: " + ", ".join(names))

    def recover(self, names: List[str]) -> None:
        """Get a verdict out of checks that ended without one."""
        rollup = self.pr.get("statusCheckRollup") or []
        now = time.monotonic()
        self.retryable_since = {
            key: since for key, since in self.retryable_since.items()
            if key[0] == self.local_head and key[1] in names
        }
        stuck: List[str] = []
        for name in names:
            key = (self.local_head, name)
            since = self.retryable_since.setdefault(key, now)
            if run_at_work(rollup, name):
                self.retryable_since[key] = now
                self.deadline = min(self.last_deadline, now + self.budget)
                print(f"required check {name} was cancelled; its run has jobs "
                      "still at work, and it is re-run when they end")
            elif now - since < CHECK_REPLACEMENT_GRACE_SECONDS:
                print(f"waiting for a replacement of required check {name}")
            elif self.rerun_attempts[name] >= CHECK_RERUN_LIMIT:
                stuck.append(f"{name} (re-run {self.rerun_attempts[name]}x already)")
            elif rerun_required_check(rollup, name):
                self.rerun_attempts[name] += 1
                self.retryable_since[key] = now
                print(
                    f"required check {name} has no visible replacement "
                    f"after the grace period; re-running "
                    f"({self.rerun_attempts[name]}/{CHECK_RERUN_LIMIT})"
                )
            else:
                stuck.append(f"{name} (re-dispatch unavailable)")
        if stuck:
            raise CommandError(
                "required checks cannot reach a verdict: "
                + ", ".join(stuck)
                + " — automatic recovery could not produce a verdict"
            )

    def merge(self) -> None:
        """Merge the green head. Returns when GitHub has yet to say it is."""
        if not self.auto_merge_armed:
            self.arm_auto_merge()
        number = int(self.pr["number"])
        merged_sha = merge_pr_or_observe_auto_merge(
            self.root, number=number, local_head=self.local_head,
            message=squash_message(self.pr),
        )
        if merged_sha:
            raise Landed(number, merged_sha)
        print("GitHub is still publishing the auto-merge result; rechecking")

    def arm_auto_merge(self) -> None:
        # The squash commit is authored with the account's
        # noreply address, not its primary one (`merge_author_email`).
        arm = ["gh", "pr", "merge", str(self.pr["number"]),
               "--repo", REPOSITORY, "--squash", "--auto", "--delete-branch"]
        # The message auto-merge will write, if it wins the race
        # (`squash_message`): its default names the commit authors.
        worded = squash_message(self.pr)
        if worded and worded[1]:
            arm += ["--subject", worded[0], "--body", worded[1]]
        author_email = merge_author_email()
        armed = run(
            arm + (["--author-email", author_email] if author_email else []),
            cwd=self.root,
            check=False,
        )
        if armed.returncode and author_email:
            # An account that will not take the address is still
            # allowed to merge; say so once, where it is read.
            print("note: GitHub would not author the merge with the noreply "
                  "address; arming without it (turn on 'Keep my email "
                  "addresses private' in the account's email settings)")
            armed = run(arm, cwd=self.root, check=False)
        if armed.returncode == 0:
            self.auto_merge_armed = True
            print(f"auto-merge armed on PR #{self.pr['number']}")


def ship_task(args: argparse.Namespace) -> int:
    """Push a finished task, wait for green CI, squash-merge, and verify live."""
    root = repo_root()
    if not shutil.which("gh"):
        raise CommandError("GitHub CLI 'gh' is required to ship a task")
    require_sign_in(root)
    branch = git(root, "symbolic-ref", "--quiet", "--short", "HEAD", check=False)
    if not BRANCH_RE.fullmatch(branch):
        raise CommandError("ship must run from this task's conforming agent branch")
    if git(root, "status", "--porcelain"):
        raise CommandError("commit the finished feature and leave the worktree clean first")

    install_push_guard(root)
    fetch_main(root)
    mend_cut_history(root)
    if run(
        ("git", "-C", str(root), "diff", "--quiet", "origin/main...HEAD"),
        check=False,
    ).returncode == 0:
        raise CommandError("the task has no file changes relative to main")

    shipment = Shipment(root, branch, args)
    pr = shipment.ask()
    errors = [*ship_errors(root, pr, branch), *layout_errors(root)]
    if errors:
        raise CommandError("; ".join(errors))
    landed = shipment.carry()
    return finish_ship(
        root,
        number=landed.number,
        branch=branch,
        merged_sha=landed.merged_sha,
        live_url=args.live_url,
        live_timeout_seconds=args.live_timeout_seconds,
        poll_seconds=args.poll_seconds,
    )


def existing_pr_claims(repo: Path) -> List[Dict[str, Any]]:
    return open_prs("number,body,headRefName,title,isDraft,isCrossRepository", cwd=repo)


def parse_remote_heads(raw: str) -> Dict[str, str]:
    heads: Dict[str, str] = {}
    prefix = "refs/heads/"
    for line in raw.splitlines():
        sha, separator, ref = line.partition("\t")
        if separator and ref.startswith(prefix):
            heads[ref[len(prefix) :]] = sha
    return heads


def remote_heads(repo: Path) -> Dict[str, str]:
    return parse_remote_heads(git(repo, "ls-remote", "--heads", "origin"))


def commit_is_pr_backed(rows: Sequence[Dict[str, Any]], sha: str) -> Optional[int]:
    for row in rows:
        if row.get("merged_at") and row.get("merge_commit_sha") == sha:
            return int(row["number"])
    return None


def associated_pr_number(sha: str) -> Optional[int]:
    rows = gh_json(("api", f"repos/{REPOSITORY}/commits/{sha}/pulls"))
    return commit_is_pr_backed(rows or [], sha)


def required_check_gate_errors(
    check_runs: Sequence[Dict[str, Any]],
    merged_at: str,
    required: Iterable[str] = REQUIRED_CHECKS,
) -> List[str]:
    """Report required checks that were not successful before a PR merged."""
    merge_time = dt.datetime.fromisoformat(merged_at.replace("Z", "+00:00"))
    errors: List[str] = []
    for name in required:
        eligible: List[Dict[str, Any]] = []
        for row in check_runs:
            if row.get("name") != name:
                continue
            started_at = str(row.get("started_at") or "")
            if not started_at:
                continue
            started = dt.datetime.fromisoformat(started_at.replace("Z", "+00:00"))
            if started <= merge_time:
                eligible.append(row)
        if not eligible:
            errors.append(f"required check {name} had not started before merge")
            continue
        latest = max(eligible, key=lambda row: str(row.get("started_at") or ""))
        completed_at = str(latest.get("completed_at") or "")
        completed = (
            dt.datetime.fromisoformat(completed_at.replace("Z", "+00:00"))
            if completed_at
            else None
        )
        if latest.get("conclusion") != "success" or not completed or completed > merge_time:
            errors.append(f"required check {name} was not green before merge")
    return errors


def merged_pr_gate_errors(number: int, base_sha: str = "") -> List[str]:
    view = gh_json(
        (
            "pr",
            "view",
            str(number),
            "--repo",
            REPOSITORY,
            "--json",
            "headRefOid,mergedAt",
        )
    )
    head_sha = str(view.get("headRefOid") or "")
    merged_at = str(view.get("mergedAt") or "")
    if not head_sha or not merged_at:
        return ["merged PR metadata is incomplete"]
    errors: List[str] = []
    if base_sha:
        comparison, unmeasured = comparison_or_reason(
            lambda: gh_json(
                (
                    "api",
                    f"repos/{REPOSITORY}/compare/{base_sha}...{head_sha}",
                )
            )
        )
        if comparison is None:
            # A post-merge audit finding, not a gate, and phrased as what is
            # actually known: the distance is UNKNOWN, not over the limit. See
            # `comparison_or_reason`.
            errors.append(
                f"could not measure how far PR #{number} trailed main at "
                f"merge ({unmeasured}); staleness unverified")
        else:
            # Merging a few commits behind main is the designed outcome, not a
            # violation: `strict: false` admits it, `ship` deliberately stops
            # refreshing the head while the gate runs (every refresh cancelled
            # the in-flight run — 44% of all runs on 2026-08-06), and the push
            # to `main` has the gate test the actual squash result. The
            # hard line is the same one `base_staleness` draws pre-merge: past
            # STALE_BASE_LIMIT the merged tree is a combination no CI run has
            # even approximated.
            behind_by = int(comparison.get("behind_by") or 0)
            if (
                not compare_status_is_current(str(comparison.get("status") or ""))
                and behind_by >= STALE_BASE_LIMIT
            ):
                errors.append(
                    f"PR head was {behind_by} commits behind main at merge, past "
                    f"the {STALE_BASE_LIMIT}-commit staleness limit"
                )
    payload = gh_json(
        (
            "api",
            f"repos/{REPOSITORY}/commits/{head_sha}/check-runs?per_page=100",
        )
    )
    errors.extend(
        required_check_gate_errors(payload.get("check_runs") or [], merged_at)
    )
    return errors


def format_claim_body(
    *,
    machine: str,
    agent: str,
    task: str,
    paths: Sequence[str],
    coordinated: Sequence[int],
) -> str:
    coordination = ", ".join(f"#{number}" for number in coordinated) or "none"
    claimed = ", ".join(f"`{path}`" for path in paths)
    return f"""## Ownership claim

- Machine ID: `{machine}`
- Agent/session ID: `{agent}`
- Task: {task.replace('-', ' ')}
- Claimed paths: {claimed}
- Coordinated with: {coordination}
- Related issue/request: operator request

## What changed

Draft claim; implementation is in progress.

## Validation

- [ ] Branch started from current `origin/main`
- [ ] Ownership/overlap is coordinated above
- [ ] Latest `origin/main` merged, or left to `ship` (which merges it or keeps a fresh gate run)
- [ ] `git diff --check origin/main...`
- [ ] `python3 tools/harness_share.py --changed`, or why it has nothing to test (the gate runs every test)
- [ ] Relevant focused tests
- [ ] Soak run for engine changes, or reason it is not applicable
- [ ] No unrelated formatting, generated output, or runtime artifacts

## Notes for integration

Squash merge only. Delete the branch after merge.
"""


def validate_identifier(label: str, value: str, pattern: re.Pattern[str]) -> None:
    if not pattern.fullmatch(value):
        raise CommandError(
            f"{label} '{value}' must be lowercase letters, numbers, and hyphens "
            f"and fit the fleet naming limit"
        )


def main_is_here(repo: Path) -> bool:
    """Whether `origin/main` is where GitHub has `main` now.

    ⚠ ONE QUESTION FOR GITHUB EITHER WAY, BUT NOT THE SAME WORK HERE. On
    2026-12-28 a fetch that had nothing to bring took 2 s of processor on
    the fleet's fastest machine, whose one object store held 16,500 packs, and
    this took 0.06. Nine ships were waiting there, each fetching every ten
    seconds or so, while `main` moved once in five minutes.
    """
    there = git(repo, "ls-remote", "origin", f"refs/heads/{DEFAULT_BRANCH}", check=False)
    here = git(repo, "rev-parse", "--verify", "--quiet",
               f"refs/remotes/origin/{DEFAULT_BRANCH}", check=False)
    return bool(here) and there.split()[:1] == [here]


def fetch_main(repo: Path) -> None:
    if main_is_here(repo):
        return
    # As patient as a read from GitHub (`READ_RETRY_SECONDS`), for the same
    # reason: `ship` fetches `main` on every turn of its wait, and three tries
    # inside three seconds did not outlast a connection that dropped.
    last_error: Optional[Exception] = None
    for delay in (0, *READ_RETRY_SECONDS[:4]):
        if delay:
            time.sleep(delay)
        try:
            git(repo, "fetch", "--prune", "origin", DEFAULT_BRANCH)
            return
        except CommandError as exc:
            last_error = exc
    assert last_error is not None
    raise last_error


#: The longest one walk of `main`'s history may take before the mending gives
#: up for this time. On 9,102 commits (2026-12-24) the commits alone take 0.2
#: seconds in any clone. Every tree and file takes 0.7 in a whole clone, and
#: this limit in one that fetches files when it needs them (`blob:none`).
MEND_SECONDS = 120.0


def mend_cut_history(repo: Path) -> int:
    """Make `main`'s whole history visible again in a clone that still holds
    it; the number of cuts removed.

    ★ ONE FETCH WITH `--depth` OF A COMMIT ALREADY ON `main` CUTS THE WHOLE
    CLONE'S HISTORY THERE, WITHOUT A WORD. Git writes the commit into the
    clone's `shallow` file and from then on treats it as having no parents,
    for every worktree that shares the clone: `git log`, `blame` and
    `merge-base` stop at it. Nothing is deleted and nothing says so. On
    2026-12-14 the clone the engineers of one computer share showed 86 of
    `main`'s 7,627 commits, cut at eight commits over a day and a half (the
    gate's workflows fetch source revisions that way, rightly, in a clone
    made for one run; done in a clone people work in it is this). Blame gave
    every older line to the newest cut, so the overwrite guard run there
    refused 41 of the last 150 merged pull requests, and a branch started
    before the cut has no merge base with `main` at all.

    Mended only when it costs nothing and cannot be wrong:

    - an entry of the `shallow` file is one of `main`'s own commits, asked of
      the commits alone. The fetch of the `ledger` branch leaves an entry in
      a clone that reads it, so most calls end here;
    - the walk of `origin/main` with the `shallow` file ignored
      (`GIT_SHALLOW_FILE` names an empty one) finds every commit, tree and
      file on disk. A clone that is shallow because somebody made it so has
      objects missing, and is left exactly as it is;
    - only the entries that lie on `main`'s own history are removed. An entry
      for another branch's tip (a pull request fetched one commit deep) stays;
    - the file is replaced the way Git replaces it: written as `shallow.lock`,
      which must not exist, and renamed over. If Git holds that lock now, the
      mending waits for the next `start` or `ship`.

    Nothing is fetched. `git fetch --unshallow` would mend it too, by
    downloading the history that is already there.
    """
    named = git(repo, "rev-parse", "--git-path", "shallow", check=False)
    if not named:
        return 0
    shallow = Path(named) if Path(named).is_absolute() else Path(repo) / named
    try:
        cuts = shallow.read_text(encoding="utf-8").split()
    except OSError:
        return 0
    if not cuts:
        return 0
    main = f"origin/{DEFAULT_BRANCH}"
    with tempfile.TemporaryDirectory(prefix="civvis-mend-") as raw:
        nothing = Path(raw) / "shallow"
        nothing.write_text("", encoding="utf-8")

        def walk(*options: str) -> Optional[List[str]]:
            try:
                done = subprocess.run(
                    ["git", "-C", str(repo), "rev-list", *options, main],
                    env={**os.environ, "GIT_SHALLOW_FILE": str(nothing)},
                    capture_output=True, text=True, check=False, timeout=MEND_SECONDS,
                )
            except (OSError, subprocess.TimeoutExpired):
                return None
            return None if done.returncode else done.stdout.split("\n")

        on_main = {commit for commit in walk() or () if commit}
        if not on_main.intersection(cuts):
            return 0
        seen = walk("--objects", "--missing=print")
    if seen is None or any(line.startswith("?") for line in seen):
        return 0  # Shallow on purpose: the history is not here to show.
    lock = shallow.with_name("shallow.lock")
    try:
        held = os.open(lock, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o644)
    except OSError:
        return 0
    try:
        try:
            now = shallow.read_text(encoding="utf-8").split()
        except OSError:
            now = []
        kept = [cut for cut in now if cut not in on_main]
        removed = len(now) - len(kept)
        if not removed:
            os.close(held)
            held = -1
            os.unlink(lock)
            return 0
        if kept:
            os.write(held, ("\n".join(kept) + "\n").encode("utf-8"))
            os.fsync(held)
            os.close(held)
            held = -1
            os.replace(lock, shallow)
        else:
            # No entry left is a clone that is not shallow, which has no file.
            os.close(held)
            held = -1
            os.unlink(shallow)
            os.unlink(lock)
    finally:
        if held >= 0:
            os.close(held)
            try:
                os.unlink(lock)
            except OSError:
                pass
    print(
        f"this clone's history of {DEFAULT_BRANCH} was cut at {removed} "
        f"commit{'s' if removed != 1 else ''} (a fetch with --depth of a commit already on "
        f"{DEFAULT_BRANCH} does that to every worktree of a clone); all of it was still on "
        f"disk, and it is whole again: {len(on_main):,} commits. "
        f"Do not fetch with --depth in a clone you work in."
    )
    return removed


def common_git_dir(repo: Path) -> Path:
    raw = Path(git(repo, "rev-parse", "--git-common-dir"))
    return raw.resolve() if raw.is_absolute() else (repo / raw).resolve()


def push_guard_paths(repo: Path) -> Tuple[Path, Path]:
    source = repo / "tools" / "civvis_push_guard.py"
    target = common_git_dir(repo) / "hooks" / "pre-push"
    return source, target


def is_managed_push_guard(data: bytes) -> bool:
    """Whether an existing pre-push hook is a copy of this repository's guard.

    Naming the guard is not being it. See `PUSH_GUARD_SIGNATURE`.
    """
    return bool(PUSH_GUARD_SIGNATURE.search(data.decode("utf-8", errors="replace")))


def push_guard_source(repo: Path) -> Tuple[bytes, str]:
    """The guard every installer puts in place: origin/main's, else this checkout's.

    ⚠ Installing from whichever checkout ran the command let an old checkout
    put an old guard back over a newer one. On 2026-12-03 #6259's commit
    identity check was replaced within minutes by a session that ran `start`
    from a checkout predating it. `origin/main` is what this clone last
    fetched (the scheduled refresh does so every five minutes), so every
    installer on the machine agrees on one guard, and it is the newest. A
    clone with no `origin/main` (a fresh test repository) uses its own file.
    """
    spec = f"origin/{DEFAULT_BRANCH}:tools/civvis_push_guard.py"
    shown = subprocess.run(
        ("git", "-C", str(repo), "show", spec),
        capture_output=True,
        check=False,
    )
    if shown.returncode == 0 and is_managed_push_guard(shown.stdout):
        return shown.stdout, spec
    source, _ = push_guard_paths(repo)
    if not source.is_file():
        raise CommandError(f"versioned push guard is missing: {source}")
    return source.read_bytes(), str(source)


def install_push_guard(repo: Path) -> Path:
    _, target = push_guard_paths(repo)
    source_bytes, _ = push_guard_source(repo)
    if target.is_symlink():
        raise CommandError(f"refusing to replace symlinked pre-push hook: {target}")
    if target.exists():
        existing = target.read_bytes()
        if existing != source_bytes and not is_managed_push_guard(existing):
            raise CommandError(
                f"refusing to overwrite unmanaged pre-push hook: {target}; "
                "preserve and resolve that hook explicitly before retrying"
            )
    target.parent.mkdir(parents=True, exist_ok=True)
    temporary = target.with_name(
        f".{target.name}.civvis-{os.getpid()}-{secrets.token_hex(4)}"
    )
    try:
        with temporary.open("xb") as handle:
            handle.write(source_bytes)
            handle.flush()
            os.fsync(handle.fileno())
        if os.name != "nt":
            temporary.chmod(
                temporary.stat().st_mode
                | stat.S_IXUSR
                | stat.S_IXGRP
                | stat.S_IXOTH
            )
        os.replace(temporary, target)
    finally:
        temporary.unlink(missing_ok=True)
    return target


def push_guard_error(repo: Path) -> Optional[str]:
    _, target = push_guard_paths(repo)
    try:
        source_bytes, _ = push_guard_source(repo)
    except CommandError as error:
        return str(error)
    if target.is_symlink():
        return f"local pre-push guard must not be a symlink: {target}"
    if not target.is_file():
        return (
            "local pre-push guard is not installed; run "
            "python3 tools/civvis_collab.py install-hooks"
        )
    if target.read_bytes() != source_bytes:
        return (
            "local pre-push guard is outdated or unmanaged; run "
            "python3 tools/civvis_collab.py install-hooks"
        )
    if os.name != "nt" and not os.access(target, os.X_OK):
        return f"local pre-push guard is not executable: {target}"
    return None


def install_hooks_command(args: argparse.Namespace) -> int:
    del args
    target = install_push_guard(repo_root())
    print(f"installed CIVVIS pre-push guard: {target}")
    return 0


#: A personal mailbox (`civvis_push_guard.PERSONAL_MAILBOX_RE`, which tells a
#: clone that still pushes commits made under one).
PERSONAL_MAILBOX_RE = re.compile(
    r"@(?:gmail|googlemail|icloud|yahoo|outlook|hotmail|live|proton|protonmail)\.(?:com|me)$",
    re.IGNORECASE,
)


def names_somebody(text: str) -> bool:
    """Does the check on tracked files (`tools/test_no_personal_information.py`)
    refuse `text`?"""
    import test_no_personal_information as rules  # here: only `start` asks

    return any(True for _ in rules.findings(text.encode("utf-8")))


def impersonal_identity(root: Path) -> Optional[str]:
    """Make a clone whose commits would name somebody commit as the fleet
    account, and return the address it commits as now; None when nothing
    changed.

    A commit's name and addresses are public for good once pushed. A personal
    mailbox names its owner. So does the noreply address of an account that is
    named after a person (`<id>+<login>@users.noreply.github.com`), which is
    what this used to put in the mailbox's place, and so does the name beside
    it. The setting is the clone's own (every worktree of it shares it); the
    machine's global identity is left alone, as is a clone that already
    commits under a name and an address the check accepts.
    """
    import commit_identity

    name = git(root, "config", "--get", "user.name", check=False)
    email = git(root, "config", "--get", "user.email", check=False)
    if not (email and PERSONAL_MAILBOX_RE.search(email)) and not names_somebody(f"{name} <{email}>"):
        return None
    fleet = commit_identity.FLEET_IDENTITY
    git(root, "config", "user.name", fleet["GIT_AUTHOR_NAME"])
    git(root, "config", "user.email", fleet["GIT_AUTHOR_EMAIL"])
    return fleet["GIT_AUTHOR_EMAIL"]


def configure_clone(root: Path) -> None:
    for key, value in (
        ("fetch.prune", "true"),
        ("pull.ff", "only"),
        ("push.default", "simple"),
        ("merge.conflictStyle", "zdiff3"),
        ("rerere.enabled", "true"),
        ("rerere.autoupdate", "false"),
    ):
        git(root, "config", key, value)


def bootstrap_command(args: argparse.Namespace) -> int:
    del args
    root = repo_root()
    configure_clone(root)
    hook = install_push_guard(root)
    report = refresh_repository(root, wait_seconds=30.0)
    failure = (
        report.get("fetch_error")
        or report.get("main_update_error")
        or report.get("skipped")
    )
    if failure:
        raise CommandError(str(failure))
    services = install_managed_services(root)
    print(f"installed CIVVIS pre-push guard: {hook}")
    for name, absent, paths in services:
        for path in paths:
            print(f"installed CIVVIS {name}: {path}")
        if not paths and absent:
            print(f"{name}: {absent}")
    print_refresh_report(report)
    return 0


def dirty_main_note(dirty: Dict[str, Any]) -> str:
    """What `start` says when the management worktree could not be updated.

    Until 2026-12-24 it stopped there. One computer's `main` had held twelve
    uncommitted files since 2026-12-14, so every agent on it was refused, and
    they started tasks with private copies of this file instead, one of them
    three fixes behind. The files are still nobody's to discard."""
    return (
        f"note: {dirty['files']} uncommitted file(s) in the main checkout, "
        f"{dirty['path']}, so it is not being updated. This task starts from the "
        "fetched origin/main all the same; those files are left as they are, and so "
        "are this computer's background services, which run out of that checkout. "
        "The files are on this disk only until somebody runs "
        "`python3 tools/civvis_worktree_audit.py --rescue` or commits them to a branch."
    )


def start_task(args: argparse.Namespace) -> int:
    root = repo_root()
    if not shutil.which("gh"):
        raise CommandError("GitHub CLI 'gh' is required to publish the draft claim")
    require_sign_in(root)

    configured_machine = git(root, "config", "--get", "civvis.machine", check=False)
    machine = args.machine or configured_machine
    agent = args.agent or os.environ.get("CIVVIS_AGENT_ID", "")
    if not machine:
        raise CommandError("pass --machine once or set: git config civvis.machine <stable-id>")
    canonical = retired_machine(machine)
    if canonical == "":
        raise CommandError(
            "that machine ID is retired (it was built from a person's name, and a "
            "branch name is public) and it fitted more than one computer: pass "
            "--machine with this computer's canonical ID from docs/MACHINES.md"
        )
    if canonical:
        print(f"note: that machine ID is retired; this computer is '{canonical}' "
              "(docs/MACHINES.md), and its branches are named so from here on")
        machine = canonical
    if not agent:
        raise CommandError("pass --agent or set CIVVIS_AGENT_ID")
    validate_identifier("machine", machine, ID_RE)
    validate_identifier("agent", agent, ID_RE)
    validate_identifier("task", args.task, TASK_RE)
    for label, value in (("agent", agent), ("task", args.task)):
        if public_identifier(value) != value:
            print(f"note: the {label} ID spelled somebody's name, and a branch name is "
                  f"public: it is written '{public_identifier(value)}' from here on")
    agent, args.task = public_identifier(agent), public_identifier(args.task)
    validate_identifier("agent", agent, ID_RE)
    validate_identifier("task", args.task, TASK_RE)

    paths = [path.replace("\\", "/") for path in args.path]
    if not paths or any(not valid_claim_pattern(path) for path in paths):
        raise CommandError("provide one or more safe repo-relative --path claims")
    coordinated = sorted(set(args.coordinate))

    claims = existing_pr_claims(root)
    # The empty claim commit has no diff for the push guard to inspect.
    if REGISTRY_PATH in paths:
        from civvis_push_guard import experiment_pause

        if pause := experiment_pause(machine, agent, claims):
            raise CommandError(pause)

    conflicts: List[Tuple[int, List[str]]] = []
    for pr in claims:
        other = split_paths(parse_claims(str(pr.get("body") or "")).get("paths", ""))
        if other and claims_overlap(paths, other):
            conflicts.append((int(pr["number"]), other))
    undeclared = [(number, claim) for number, claim in conflicts if number not in coordinated]
    if undeclared:
        # Claim overlap is normal on hotspot files such as web/index.html and
        # src/game.rs. Record the neighbours automatically instead of refusing
        # to start; CI gates on real line-level collisions, not on shared files.
        for number, claim in undeclared:
            print(
                f"note: PR #{number} already claims {', '.join(claim)}; "
                "recording it under 'Coordinated with'"
            )
        coordinated = sorted({*coordinated, *(number for number, _ in undeclared)})

    stamp = dt.datetime.now(dt.timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    nonce = secrets.token_hex(2)
    branch = f"agent/{machine}/{agent}/{args.task}-{stamp}-{nonce}"
    parent = Path(args.parent).expanduser().resolve() if args.parent else root.parent
    worktree = parent / f"civvis-{args.task}-{nonce}"
    if worktree.exists():
        raise CommandError(f"worktree path already exists: {worktree}")

    if args.dry_run:
        print(json.dumps({"branch": branch, "worktree": str(worktree), "paths": paths}, indent=2))
        return 0

    if machine != configured_machine:
        git(root, "config", "civvis.machine", machine)
    configure_clone(root)
    if impersonal_identity(root):
        print("note: this clone was committing under a name or an address that names "
              "somebody, which is public for good once pushed; it now commits as the "
              "fleet account (this clone only; the machine's own identity is untouched)")
    install_push_guard(root)
    # The task needs a fresh origin/main and the usual safeguards on main.
    # Only a refresh somebody asked for needs to inspect every agent's files.
    report = refresh_repository(root, wait_seconds=30.0, check_other_changes=False)
    dirty_main = report.get("main_dirty")
    failure = (
        report.get("fetch_error")
        or (None if dirty_main else report.get("main_update_error"))
        or report.get("skipped")
    )
    if failure:
        raise StartSyncError(
            "cannot start from a synchronized origin/main: " + str(failure)
        )
    if dirty_main:
        print(dirty_main_note(dirty_main))
    mend_cut_history(root)
    # Every managed service, not the two that existed when this line was
    # written: a host bootstrapped before a service was added never got it, and
    # the ladder keeper was missing from a Civilization VI seat for that reason.
    # Repairs are quiet — this runs on every task, and a launcher that reports
    # three green services on every start is a launcher nobody reads.
    # Not past a dirty main: services run out of that checkout, and it is stale.
    if not dirty_main:
        install_managed_services(root)
    shared = None
    if args.plain:
        git(root, "worktree", "add", "-b", branch, str(worktree), "origin/main")
    else:
        git(root, "worktree", "add", "--no-checkout", "-b", branch, str(worktree), "origin/main")
        shared = populate_worktree(root, worktree)
    git(worktree, "commit", "--allow-empty", "-m", f"claim: {args.task.replace('-', ' ')}")
    git(worktree, "push", "-u", "origin", branch)

    body = format_claim_body(
        machine=machine,
        agent=agent,
        task=args.task,
        paths=paths,
        coordinated=coordinated,
    )
    title = args.title or args.task.replace("-", " ").capitalize()
    result = run(
        (
            "gh",
            "pr",
            "create",
            "--repo",
            REPOSITORY,
            "--draft",
            "--base",
            DEFAULT_BRANCH,
            "--head",
            branch,
            "--title",
            title,
            "--body",
            body,
        ),
        cwd=worktree,
    )
    print(f"worktree: {worktree}")
    print(f"branch:   {branch}")
    print(f"draft PR: {result.stdout.strip()}")
    if shared:
        print(shared)
    for line in (*red_on_main(), *site_not_publishing(), *site_published_without(),
                 *site_near_budget(), *disk_low_space(root)):
        print(line)
    return 0


#: A tracked file at least this big is shared with the clone's own copy
#: instead of being written again. The 2,346 files of 16 KB or more are 98%
#: of the checkout's bytes; the 4,000 smaller ones are left to git.
SHARE_AT_LEAST_BYTES = 16 * 1024

#: Linux's "make this file a clone of that one" request (`FICLONE`).
LINUX_CLONE_REQUEST = 0x40049409


def clone_file(source: str, destination: str) -> bool:
    """Make `destination`, which must not exist, a copy-on-write clone of
    `source`: the same bytes, no disk until one of the two is changed. False
    where the system or the filesystem has no such thing, with nothing left
    behind."""
    if sys.platform == "darwin":
        import ctypes

        libc = ctypes.CDLL(None, use_errno=True)
        return libc.clonefile(os.fsencode(source), os.fsencode(destination), 0) == 0
    if sys.platform.startswith("linux"):
        import fcntl

        try:
            with open(source, "rb") as original, open(destination, "xb") as clone:
                try:
                    fcntl.ioctl(clone.fileno(), LINUX_CLONE_REQUEST, original.fileno())
                    os.chmod(destination, stat.S_IMODE(os.fstat(original.fileno()).st_mode))
                    return True
                except OSError:
                    os.unlink(destination)
        except OSError:
            pass
    return False


def share_unchanged_files(root: Path, worktree: Path) -> Tuple[int, int]:
    """Clone into an empty worktree each big file that this clone's own
    checkout has unchanged. Returns how many files and how many bytes.

    A file is taken only when the new worktree's commit and this clone's
    index hold the same blob in the same mode for it, git sees no change to
    it here, and it is a regular file of `SHARE_AT_LEAST_BYTES` or more.
    Each is given the present time, as a file git had just written would
    have: a clone otherwise keeps this checkout's time, and a build tool
    that compares times would take a new worktree's sources for old ones.

    Nothing here reads a blob, and the sizes are the files' own: in a clone
    that fetches blobs when they are asked for, asking git for 6,000 sizes
    would fetch them one at a time. What is taken is checked afterwards by
    git itself (`populate_worktree`), so this only has to be right nearly
    always.
    """
    def listing(repo: Path, *args: str) -> List[str]:
        return [row for row in run(("git", "-C", str(repo), *args)).stdout.split("\0") if row]

    wanted: Dict[str, Tuple[str, str]] = {}
    for row in listing(worktree, "ls-tree", "-r", "-z", "HEAD"):
        meta, path = row.split("\t", 1)
        mode, kind, blob = meta.split()
        if kind == "blob":
            wanted[path] = (mode, blob)
    here: Dict[str, Tuple[str, str]] = {}
    for row in listing(root, "ls-files", "-s", "-z"):
        meta, path = row.split("\t", 1)
        mode, blob, stage = meta.split()
        if stage == "0":
            here[path] = (mode, blob)
    changed = set(listing(root, "diff-files", "--name-only", "-z"))

    files = size = refused = 0
    for path, entry in wanted.items():
        source = root / path
        if here.get(path) != entry or path in changed or source.is_symlink() or not source.is_file():
            continue
        if source.stat().st_size < SHARE_AT_LEAST_BYTES:
            continue
        destination = worktree / path
        destination.parent.mkdir(parents=True, exist_ok=True)
        if not clone_file(str(source), str(destination)):
            refused += 1
            if refused == 3 and not files:
                break  # this filesystem makes no clones; git writes them all
            continue
        os.utime(destination, None)
        files += 1
        size += destination.stat().st_size
    return files, size


def populate_worktree(root: Path, worktree: Path) -> Optional[str]:
    """Check out a worktree made with `--no-checkout`, sharing with this
    clone every big file the two have in common. Returns the line to print,
    or None when nothing could be shared.

    ★ EVERY TASK WROTE THE SAME GIGABYTE AGAIN. A checkout is 1.2 GB, of
    which 1.04 GB is the evidence under `docs/eval` and `docs/gene_screens`
    that almost no task changes. Each task worktree got its own copy: on the
    fleet's 228 GB laptop, 33 worktrees held 32 GB of those two folders
    alone, with 17 GB free (2026-12-13). On a filesystem that can clone a
    file, the new worktree's copy can be the clone's own bytes until one of
    them changes. Measured there on one commit: 1,209 MB and 4.6 s for git's
    checkout, 36 MB and 6.3 s this way (5.4 s of it git reading the shared
    files back to check them), with the two trees identical.

    The clones go in first; then git is given the commit's index, told to
    look at what is there (`update-index --refresh`, which hashes each
    shared file against the blob it should be), and asked to make the
    worktree the commit (`reset --hard`), which writes what is missing or
    differs and leaves alone what it has just found right. So the result is
    git's own checkout whatever was shared, and when nothing can be shared
    (another filesystem, another system) those three commands are simply the
    checkout.
    """
    files = size = 0
    try:
        files, size = share_unchanged_files(root, worktree)
    except (OSError, ValueError, CommandError):
        pass  # whatever got as far as the worktree, git puts right below
    git(worktree, "read-tree", "HEAD")
    run(("git", "-C", str(worktree), "update-index", "-q", "--refresh"), check=False)
    git(worktree, "reset", "--hard", "-q")
    if not files:
        return None
    return (
        f"disk:     {size / 2 ** 20:,.0f} MB in {files:,} unchanged files shared with this clone "
        "(copy-on-write: no disk until one changes)"
    )


#: The workflows whose runs on a push to `main` say whether `main` itself is
#: sound.
MAIN_WORKFLOWS = ("tests.yml",)


#: How many of `main`'s finished runs are read past those that a later merge's
#: took the place of, which are finished too and say nothing.
MAIN_RUNS_READ = 50


def run_jobs_or_none(run_id: Any) -> Optional[List[Dict[str, Any]]]:
    """The jobs of one workflow run, or None when GitHub did not say."""
    status, listed = gh_api_optional(f"repos/{REPOSITORY}/actions/runs/{run_id}/jobs?per_page=100")
    jobs = [] if status else (listed or {}).get("jobs") or []
    return jobs or None


def red_on_main() -> List[str]:
    """One line for each of `main`'s workflows whose newest verdict is a
    failure, with the merges it is about.

    ★ A FAULT THAT ONLY `main` HAS NEEDS SOMEBODY TO BE TOLD. The README is
    edited on `main` directly, and the checks that read it hold a pull request
    to it only when the pull request changes it
    (`tools/test_third_party_notices.py`, `beta/battle_page_test.py`): one
    such edit used to fail the required check of every open pull request
    (48 failures on about 30 branches on 2026-12-13), which stopped the fleet
    and was also the only way anybody learned of it. Now `main`'s own run
    goes red and pull requests pass, so the start of a task says so instead.

    ★ THE NEWEST VERDICT IS THE WHOLE ANSWER. `main` runs its gate once at a
    time, so most of its runs are cancelled before they start: a later merge
    took their place, and they are passed over here. A green run vouches for
    all of `main`, though it may have left the Rust suite out: it does that
    only when Rust has the tree of the last green run
    (`tools/ci_last_green_main.py`). And a red run is about every merge since
    that one, so the line names both ends.

    Empty when all is well and empty when GitHub could not be asked: this is
    a word at the start of a task, never a reason to refuse one.
    """
    lines: List[str] = []
    for workflow in MAIN_WORKFLOWS:
        status, listed = gh_api_optional(
            f"repos/{REPOSITORY}/actions/workflows/{workflow}/runs"
            f"?branch={DEFAULT_BRANCH}&event=push&status=completed&per_page={MAIN_RUNS_READ}"
        )
        said = [] if status else [
            run_ for run_ in (listed or {}).get("workflow_runs") or []
            if run_.get("conclusion") in ("success", "failure")]
        if not said or said[0]["conclusion"] == "success":
            continue
        newest = said[0]
        failed = []
        for job in run_jobs_or_none(newest.get("id")) or []:
            if job.get("conclusion") != "failure":
                continue
            steps = [step.get("name") for step in job.get("steps") or []
                     if step.get("conclusion") == "failure"]
            failed.append(f"{job.get('name')} at \"{steps[0]}\"" if steps else str(job.get("name")))
        head = str(newest.get("head_sha") or "")[:9]
        green = next((str(run_.get("head_sha") or "")[:9] for run_ in said if run_["conclusion"] == "success"), "")
        lines.append(
            f"note: {DEFAULT_BRANCH} is red: "
            + (", ".join(failed) or workflow)
            + f" failed on {head} ({newest.get('html_url')}). "
            + (f"The last commit that passed is {green}: `git log --oneline {green}..{head}` lists the merges it can be. "
               if green else "")
            + f"`python3 tools/civvis_collab.py why --run {newest.get('id')}` says what failed. "
            "If no open pull request repairs it, that repair is worth a task of its own."
        )
    return lines


#: The workflow that puts `main` on civvis.ai/test every half hour, and how
#: many of its runs in a row have to fail before the start of a task says so.
#: Three is over an hour of it: one failed run is often a runner, and two can
#: be the same fault already repaired, with the repair's own run still to come.
PUBLISH_WORKFLOW = "to-test-auto-30.yml"
PUBLISH_FAILURES_TO_SAY = 2

#: How many of its finished runs are read: twenty hours of them.
PUBLISH_RUNS_READ = 40


def publish_failed_at(run_id: Any) -> str:
    """The step a failed publish stopped at, as its workflow names it, or ""."""
    try:
        status, listed = gh_api_optional(f"repos/{REPOSITORY}/actions/runs/{run_id}/jobs?per_page=50")
        for job in ([] if status else (listed or {}).get("jobs") or []):
            if job.get("conclusion") != "failure":
                continue
            for step in job.get("steps") or []:
                if step.get("conclusion") == "failure" and str(step.get("name") or "").strip():
                    return " ".join(str(step["name"]).split())
    except Exception:  # the line is said without it
        pass
    return ""


def site_not_publishing(now: Optional[dt.datetime] = None) -> List[str]:
    """One line when civvis.ai's publish is failing, and none otherwise.

    ★ A SITE THAT STOPS PUBLISHING FAILS NOBODY'S PULL REQUEST. The publish
    runs on a schedule, against `main`, and its red run is on no page anybody
    is waiting for. On 2026-12-14 every one of them failed from 09:24Z (the
    bundle had outgrown its budget, `beta/publish.sh`): 19 in a row over
    twelve hours, while about a hundred pull requests merged and none of
    them reached civvis.ai/test or the front page. It was found by a session
    that happened to look at the site. A task starts many times an hour
    across the fleet, so this is where it is said.

    The runs that count are the finished ones that tried: a cancelled run
    says nothing (the next tick took its place). The newest of them all
    having failed is the fault; one success among them is the end of it.

    ★ FROM THE FIRST FAILED RUN, AND WITH THE STEP IT FAILED AT. This waited
    for three failures, which is an hour and a half of a half-hourly publish.
    On 2026-12-15 a script error on `main` failed the publish's check of the
    page from 09:20Z (#7780, mended by #7791 at 10:00Z): for those forty
    minutes this said nothing, two sessions that happened to be watching the
    run found it, and the change's own author was never told. Of the four
    times the publish failed from 2026-12-07 to 2026-12-15, three were faults
    that stood until somebody repaired them (3, 20 and 2 runs) and one was a
    single run the next one followed green. So one failed run is said as what
    it is, a run that failed and where, with the fact that the next may pass;
    `PUBLISH_FAILURES_TO_SAY` in a row are said as a site that is not
    publishing. Both name the step, because "Check the test lane plays" sends
    its reader to the page's scripts and "Build the test lane" to the bundle,
    and both give the command that prints the rest.

    Empty when all is well and empty when GitHub could not be asked, as
    `red_on_main` is: a word at the start of a task, never a reason to
    refuse one. The step is asked for only when there is a failure to say.
    """
    try:
        status, listed = gh_api_optional(
            f"repos/{REPOSITORY}/actions/workflows/{PUBLISH_WORKFLOW}/runs"
            f"?status=completed&per_page={PUBLISH_RUNS_READ}"
        )
        runs = [] if status else (listed or {}).get("workflow_runs") or []
        tried = [run for run in runs if run.get("conclusion") in ("success", "failure")]
        failed = list(itertools.takewhile(lambda run: run.get("conclusion") == "failure", tried))
        if not failed:
            return []
        began = dt.datetime.fromisoformat(str(failed[-1]["created_at"]).replace("Z", "+00:00"))
        minutes = int(((now or dt.datetime.now(dt.timezone.utc)) - began).total_seconds() // 60)
        span = f"{minutes // 60} h {minutes % 60} min" if minutes >= 60 else f"{minutes} min"
        newest = failed[0]["id"]
        step = publish_failed_at(newest)
        why = f"`python3 tools/civvis_collab.py why --run {newest}` says what failed."
        name = PUBLISH_WORKFLOW.removesuffix(".yml")
        at = f' at "{step}"' if step else ""
        if len(failed) < PUBLISH_FAILURES_TO_SAY:
            return [
                f"note: civvis.ai's newest publish failed{at} "
                f"(run {newest} of {name}, begun {began:%Y-%m-%d %H:%MZ}, {span} ago), so nothing "
                "merged since the publish before it is on the site yet. One failed run can be "
                f"followed by a green one; {PUBLISH_FAILURES_TO_SAY} in a row are said here as a site "
                f"that is not publishing. {why}"
            ]
        # With no success in what was read, it began before the oldest run seen.
        every = "all" if len(failed) < len(tried) else "at least"
        return [
            f"note: civvis.ai is not publishing: {every} {len(failed)} runs of "
            f"{name} since {began:%Y-%m-%d %H:%MZ} failed "
            f"({span}){', the newest' + at if at else ''}, so nothing merged since then "
            f"is on the site. {why} "
            "If no pull request repairs it (open, or merged within the hour: the runs "
            "that began before a repair still fail), that repair is worth a task of its own."
        ]
    except Exception:  # whatever GitHub answered, a task still starts
        return []


#: The publish's job that makes the site, how many of its finished runs are
#: opened to find the newest one in which that job ran (one that had nothing to
#: deploy leaves it out), and how the warnings begin that GitHub writes there
#: about its own machinery.
PUBLISH_JOB = "publish"
PUBLISH_RUNS_OPENED = 3
GITHUBS_OWN_WARNING = "Node.js "


def site_published_without() -> List[str]:
    """A line for each warning of civvis.ai's newest publish.

    A step of the publish that may be left out says so with a warning and the
    run stays green, which is right for the site and tells nobody. From
    2026-12-24 to the 25th, 21 publishes of 22 left out the engine's branch
    hints, 5% of its speed, because a tool had a fault (#9868). Each run
    said it, in words, on a page nobody opens.

    Empty when there was none, and when GitHub could not be asked.
    """
    try:
        status, listed = gh_api_optional(
            f"repos/{REPOSITORY}/actions/workflows/{PUBLISH_WORKFLOW}/runs"
            f"?status=success&per_page={PUBLISH_RUNS_OPENED}"
        )
        for run in [] if status else (listed or {}).get("workflow_runs") or []:
            status, jobs = gh_api_optional(f"repos/{REPOSITORY}/actions/runs/{run['id']}/jobs?per_page=50")
            made = [job for job in ([] if status else (jobs or {}).get("jobs") or [])
                    if job.get("name") == PUBLISH_JOB and job.get("conclusion") == "success"]
            if not made:
                continue
            status, notes = gh_api_optional(f"repos/{REPOSITORY}/check-runs/{made[0]['id']}/annotations")
            said = [" ".join(str(note.get("message") or "").split()) for note in ([] if status else notes or [])
                    if note.get("annotation_level") == "warning"]
            return [f"note: civvis.ai's newest publish (run {run['id']}) went out with a warning: {words}"
                    for words in dict.fromkeys(said) if words and not words.startswith(GITHUBS_OWN_WARNING)]
    except Exception:  # whatever GitHub answered, a task still starts
        pass
    return []


#: The stamp every published lane carries (`beta/publish.sh` writes it), the
#: script whose budget the next publish is held to, and the share of that
#: budget from which the start of a task says so. It is the share the script
#: itself warns from, on a run nobody reads.
SITE_BUILD_STAMP = "https://civvis.ai/test/build.json"
BUNDLE_BUDGET_SCRIPT = "beta/publish.sh"
BUNDLE_SHARE_TO_SAY = 97

#: The stamp of the lane the front page serves: the same site as it was some
#: hours of `main` earlier. The two stamps together are how fast the bundle
#: is growing, with nothing else asked. Said when that pace reaches the budget
#: within this many days; and no pace is read from less than this many hours
#: of `main` between the lanes (a promotion has just made them one site, and
#: one large change in an hour is not a pace).
SITE_STABLE_STAMP = "https://civvis.ai/build.json"
BUDGET_DAYS_TO_SAY = 7
PACE_HOURS_TO_READ = 3
#: And only from this share of the budget up. The engine is compiled from a
#: record of games that is made anew every day, and the same code is a megabyte
#: larger or smaller by it: between two lanes six hours apart that reads as four
#: megabytes a day. On 2026-12-24 and 25 this line gave the site two and three
#: days, at 66% and 70% of the budget, while the days themselves grew it 0.8 MB.
PACE_SHARE_TO_SAY = 80


def bundle_budget(root: Optional[Path] = None) -> Optional[int]:
    """The bytes `beta/publish.sh` holds a lane's bundle to, as this tree's
    copy of the script has it: the budget the next publish of it applies."""
    try:
        script = ((root or Path(__file__).resolve().parent.parent) / BUNDLE_BUDGET_SCRIPT).read_text(encoding="utf-8")
    except OSError:
        return None
    found = re.findall(r"^budget=\$\{BUNDLE_BUDGET_BYTES:-(\d+)\}$", script, re.M)
    return int(found[0]) if len(found) == 1 else None


def read_site_stamp(url: str = SITE_BUILD_STAMP, timeout: float = 4.0) -> Dict[str, Any]:
    """The build stamp of a published lane, the one civvis.ai/test serves
    unless another is asked for: one small file."""
    request = urllib.request.Request(url, headers={"User-Agent": "civvis-collab", "Accept": "application/json"})
    with urllib.request.urlopen(request, timeout=timeout) as response:
        stamp = json.load(response)
    return stamp if isinstance(stamp, dict) else {}


def stamp_time(stamp: Any) -> Optional[dt.datetime]:
    """When the commit a lane was built from was made, as its stamp says it,
    or None for a stamp that does not say when in a way that can be placed."""
    try:
        when = dt.datetime.fromisoformat(str(stamp["commit_time"]).replace("Z", "+00:00"))
        # Placed in UTC: the date said from it is UTC's, and a time UTC
        # cannot hold (the first or last hours of the calendar) is none.
        return when.astimezone(dt.timezone.utc) if when.tzinfo is not None else None
    except (KeyError, OverflowError, TypeError, ValueError):
        return None


def bundle_pace(stamp: Any, stable: Any) -> Optional[Dict[str, Any]]:
    """How much the bundle grew between the two published lanes, and over how
    much of `main`: `bytes`, `seconds`, `engine` (the engine's part of it, or
    None), `since` (the earlier lane's commit) and `until` (when the later
    lane's commit was made). None when the two stamps do not measure a pace:
    a size or a time missing or not one, under `PACE_HOURS_TO_READ` hours
    between them, or a bundle that did not grow."""
    if not isinstance(stamp, dict) or not isinstance(stable, dict):
        return None

    def a_size(value: Any) -> bool:
        # A file of no bytes, or fewer, is a stamp written wrong: growth
        # from it would be the whole bundle in a few hours.
        return type(value) is int and value > 0

    sizes = (stable.get("bundle_bytes"), stamp.get("bundle_bytes"))
    times = (stamp_time(stable), stamp_time(stamp))
    if not all(a_size(value) for value in sizes) or None in times:
        return None
    seconds = (times[1] - times[0]).total_seconds()
    grown = sizes[1] - sizes[0]
    if seconds < PACE_HOURS_TO_READ * 3600 or grown <= 0:
        return None
    engines = (stable.get("wasm_bytes"), stamp.get("wasm_bytes"))
    engine = engines[1] - engines[0] if all(a_size(value) for value in engines) else None
    return {"bytes": grown, "seconds": seconds, "engine": engine,
            "since": str(stable.get("short") or "")[:12], "until": times[1]}


def site_near_budget(stamp: Optional[Dict[str, Any]] = None, budget: Optional[int] = None,
                     stable: Optional[Dict[str, Any]] = None, now: Optional[dt.datetime] = None) -> List[str]:
    """A line when the published site is close to a size it cannot pass.

    ★ THE PULL REQUEST THAT CROSSES THE BUDGET MERGES GREEN. No check of a
    pull request builds the bundle: the publish does, afterwards, on a
    schedule, and refuses a bundle over its budget from then on
    (`site_not_publishing` is what that looks like an hour later). The
    script warns from 97%, on that same run nobody reads. The number is on
    the site all along, in the stamp each lane carries, so the start of a
    task reads it.

    One size is read: the bundle against `beta/publish.sh`'s budget, which
    is ours to move or to make room under (`beta/README.md`, "Weight").

    ★ CLOSE IS A MATTER OF PACE. 97% was chosen when the engine grew about
    160 KB a day, and was five days of notice. On 2026-12-15 it grew 1.7 MB
    in a day (a run of speed-ups, each keeping the path it sped up beside
    the new one), and 97% of the budget of that day was fourteen hours of
    notice: said on the morning of a freeze, to whoever starts a task that
    morning. The site says its own pace. Its two lanes are the same site
    some hours of `main` apart, and each stamp has its bundle's size and
    when its commit was made, so the growth between them over the time
    between them is the pace of those hours. When that pace reaches the
    budget within `BUDGET_DAYS_TO_SAY` days, the line says the pace, how
    much of it is the engine, and about when. It is the pace of a few hours
    and is said as that: a quiet night after it and the line is gone, which
    is the right answer to "is it still growing like that". Under
    `PACE_SHARE_TO_SAY` of the budget no pace is said: one new record of games
    for the compiler looks like days of growth, and there is room for it.

    With no pace to read (a promotion has just made the lanes one site, the
    front page's stamp could not be read, the bundle shrank) the share alone
    decides, as before.

    The engine was read too, against the 25 MiB a single file may be on
    Cloudflare Pages, until 2026-12-15. It is no longer held to that: the
    site serves the engine from its compressed copies and the file itself is
    left out of the upload (`beta/upload_tree.py`), so a line here that the
    engine "has to shrink" would send a task after a limit that is not one.
    The publish itself fails, by name, on any file it would have to upload
    that Pages will not take.

    Empty when the bundle is not close, and empty when the site or the script
    could not be read: a word at the start of a task, never a reason to
    refuse one.
    """
    try:
        if stamp is None:
            stamp = read_site_stamp()
            if stable is None:
                try:
                    stable = read_site_stamp(SITE_STABLE_STAMP)
                except Exception:  # no pace: the share alone decides
                    stable = None
        budget = bundle_budget() if budget is None else budget
        at = str(stamp.get("short") or "")[:12] or "the published commit"

        def close(size: Any, limit: Optional[int], percent: int = BUNDLE_SHARE_TO_SAY) -> bool:
            return (type(size) is int and type(limit) is int and limit > 0
                    and size * 100 >= limit * percent)

        def share(size: int, limit: int) -> str:
            # Rounded down: 99.96% is not yet "100.0%".
            return f"{size * 1000 // limit / 10:.1f}%"

        lines = []
        bundle = stamp.get("bundle_bytes")
        pace = bundle_pace(stamp, stable)
        if pace and close(bundle, budget, PACE_SHARE_TO_SAY) and bundle < budget:
            # Bytes a second, and the moment the budget is reached at it,
            # counted from the commit the newer lane was built from. Counted
            # in seconds first: a slow pace puts that moment past the last
            # year a date can hold, and then the share alone decides.
            rate = pace["bytes"] / pace["seconds"]
            to_go = (budget - bundle) / rate
            now = now or dt.datetime.now(dt.timezone.utc)
            if now.tzinfo is None:
                now = now.replace(tzinfo=dt.timezone.utc)
            # How long ago the newer lane's commit was made. A pace is of its
            # hours: from a site that has stood still for a week, or a stamp
            # dated in some other year, it says nothing of now.
            age = (now - pace["until"]).total_seconds()
            ahead = to_go - age
            if -86400 <= age <= BUDGET_DAYS_TO_SAY * 86400 and ahead <= BUDGET_DAYS_TO_SAY * 86400:
                reached = pace["until"] + dt.timedelta(seconds=to_go)
                minutes = int(pace["seconds"] // 60)
                engine = pace["engine"]
                a_day = rate * 86400
                pace_said = (f"{a_day / 1e6:.1f} MB" if a_day >= 100_000
                             else f"{a_day / 1e3:.0f} KB" if a_day >= 1000 else f"{a_day:.0f} bytes")
                day = f"{reached.astimezone(dt.timezone.utc):%Y-%m-%d}"
                forecast = (f"At that pace it passed the budget around {day}: what has merged since may "
                            "already be over it." if ahead <= 0
                            else f"At that pace it passes the budget around {day}, "
                            + ("within the hour." if ahead < 3600
                               else f"in about {ahead / 3600:.0f} h." if ahead < 48 * 3600
                               else f"in about {ahead / 86400:.0f} days."))
                return [
                    f"note: civvis.ai's bundle is at {share(bundle, budget)} of its budget "
                    f"({bundle:,} of {budget:,} bytes at {at}) and grew {pace['bytes']:,} bytes in the "
                    f"{minutes // 60} h {minutes % 60} min of {DEFAULT_BRANCH} between its two lanes"
                    + (f" (since {pace['since']})" if pace["since"] else "")
                    # An engine that grew more than the bundle did (other
                    # files shrank) is not a part of that growth.
                    + (f", {engine:,} of them the engine"
                       if type(engine) is int and 0 < engine <= pace["bytes"] else "")
                    + f": about {pace_said} a day. {forecast} "
                    "The publish refuses a bundle over its budget, and nothing merged after that reaches the site. "
                    "`beta/README.md`, \"Weight\", says what the budget counts and where weight was found before."]
        if close(bundle, budget):
            left = budget - bundle
            lines.append(
                f"note: civvis.ai's bundle is at {share(bundle, budget)} of its budget "
                f"({bundle:,} of {budget:,} bytes at {at}), "
                + (f"{left:,} bytes under it" if left >= 0 else f"{-left:,} bytes over it")
                + ". The publish refuses a bundle over its budget, and nothing merged after that reaches the site. "
                "`beta/README.md`, \"Weight\", says what the budget counts and where weight was found before.")
        return lines
    except Exception:  # whatever the site answered, a task still starts
        return []


#: Free-space floor below which `start` prints an advisory low-disk note.
LOW_DISK_NOTICE_BYTES = 50 * 1024 ** 3


def disk_low_space(path: Optional[Path] = None, *,
                   threshold_bytes: int = LOW_DISK_NOTICE_BYTES) -> List[str]:
    """One advisory line when the volume holding the clone is low on free space.

    Advisory only: never blocks starting a task, and returns [] if disk usage
    cannot be read.
    """
    try:
        free = shutil.disk_usage(path or Path.home()).free
    except OSError:
        return []
    if free >= threshold_bytes:
        return []
    free_gib = free / (1024 ** 3)
    floor_gib = threshold_bytes / (1024 ** 3)
    return [
        f"note: low disk space: {free_gib:.1f} GiB free on this volume (< {floor_gib:.0f} GiB). "
        "Run `python3 tools/ops/civvis_cache_prune.py --dry-run` or "
        "`python3 tools/civvis_collab.py maintain --dry-run` to inspect reclaimable caches and Git pack bloat."
    ]


def parse_worktrees(raw: str) -> List[Dict[str, str]]:
    rows: List[Dict[str, str]] = []
    current: Dict[str, str] = {}
    for line in raw.splitlines() + [""]:
        if not line:
            if current:
                rows.append(current)
                current = {}
            continue
        key, _, value = line.partition(" ")
        current[key] = value
    return rows


def freshness_dir(repo: Path) -> Path:
    return common_git_dir(repo) / "civvis-freshness"


def freshness_key(repo: Path) -> str:
    value = str(common_git_dir(repo)).encode("utf-8")
    return hashlib.sha256(value).hexdigest()[:12]


def freshness_state_path(repo: Path) -> Path:
    return freshness_dir(repo) / "state.json"


def freshness_worker_path(repo: Path) -> Path:
    return freshness_dir(repo) / "civvis_collab.py"


def atomic_write(path: Path, data: bytes, *, executable: bool = False) -> None:
    if path.is_symlink():
        raise CommandError(f"refusing to replace symlink: {path}")
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_name(
        f".{path.name}.civvis-{os.getpid()}-{secrets.token_hex(4)}"
    )
    try:
        with temporary.open("xb") as handle:
            handle.write(data)
            handle.flush()
            os.fsync(handle.fileno())
        if executable and os.name != "nt":
            temporary.chmod(
                temporary.stat().st_mode
                | stat.S_IXUSR
                | stat.S_IXGRP
                | stat.S_IXOTH
            )
        os.replace(temporary, path)
    finally:
        temporary.unlink(missing_ok=True)


def lock_holder_is_gone(path: Path) -> bool:
    """True when the lock names a process that is no longer running.

    The lock has always recorded its holder's PID and never read it back, so a
    worker that died holding it kept every `start` on the machine waiting out
    `FRESHNESS_LOCK_STALE_SECONDS`. Checking the PID turns that half hour into
    one syscall.

    Deliberately conservative — every uncertain answer is *False*, i.e. "assume
    the holder is alive and keep waiting", so the age-based expiry stays the
    backstop and this can only ever release a lock it is sure about:

    - an unreadable or malformed lock: another process is mid-write, since the
      file is created `O_EXCL` and written immediately after;
    - a PID from a different boot that has since been recycled onto a live
      process: indistinguishable from the real holder, and the age check
      already covers it;
    - `PermissionError` from `kill(pid, 0)`: the PID exists but belongs to
      another user, so something is running.
    """
    try:
        holder = json.loads(path.read_text(encoding="utf-8"))
        pid = int(holder["pid"])
    except (OSError, ValueError, KeyError, TypeError):
        return False
    if pid <= 0:
        return False
    if os.name == "nt":
        return windows_process_is_gone(pid)
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return True
    except (PermissionError, OSError):
        return False
    return False


def windows_process_is_gone(pid: int) -> bool:
    """`os.kill(pid, 0)` sends a console Ctrl-C on Windows and raises nothing for
    a PID that is gone, so the system is asked for the process itself.

    Kept here and not taken from `civ6_env.pid_alive`: the scheduled worker runs
    a copy of this file alone.
    """
    if pid > 0xFFFFFFFF:  # ctypes would truncate it to another PID.
        return False
    import ctypes
    from ctypes import wintypes

    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel32.OpenProcess.restype = wintypes.HANDLE
    kernel32.OpenProcess.argtypes = (wintypes.DWORD, wintypes.BOOL, wintypes.DWORD)
    kernel32.WaitForSingleObject.restype = wintypes.DWORD
    kernel32.WaitForSingleObject.argtypes = (wintypes.HANDLE, wintypes.DWORD)
    kernel32.CloseHandle.argtypes = (wintypes.HANDLE,)
    handle = kernel32.OpenProcess(0x100000, False, pid)  # SYNCHRONIZE
    if not handle:
        # ERROR_INVALID_PARAMETER alone says there is no such process.
        return ctypes.get_last_error() == 87
    try:
        return kernel32.WaitForSingleObject(handle, 0) == 0  # signaled: it has ended
    finally:
        kernel32.CloseHandle(handle)


class FreshnessLock:
    """A tiny cross-platform exclusion lock for overlapping timer runs."""

    def __init__(self, repo: Path, *, wait_seconds: float = 0.0):
        self.path = freshness_dir(repo) / "refresh.lock"
        self.acquired = False
        self.deadline = time.monotonic() + max(0.0, wait_seconds)

    def __enter__(self) -> bool:
        self.path.parent.mkdir(parents=True, exist_ok=True)
        while True:
            try:
                descriptor = os.open(
                    self.path,
                    os.O_CREAT | os.O_EXCL | os.O_WRONLY,
                    0o600,
                )
            except FileExistsError:
                try:
                    age = time.time() - self.path.stat().st_mtime
                except FileNotFoundError:
                    continue
                if age > FRESHNESS_LOCK_STALE_SECONDS or lock_holder_is_gone(
                    self.path
                ):
                    self.path.unlink(missing_ok=True)
                    continue
                if time.monotonic() >= self.deadline:
                    return False
                time.sleep(0.1)
                continue
            with os.fdopen(descriptor, "w", encoding="utf-8") as handle:
                json.dump({"pid": os.getpid(), "started_at": utc_now()}, handle)
            self.acquired = True
            return True

    def __exit__(self, exc_type: Any, exc: Any, traceback: Any) -> None:
        del exc_type, exc, traceback
        if self.acquired:
            self.path.unlink(missing_ok=True)


def utc_now() -> str:
    return dt.datetime.now(dt.timezone.utc).isoformat()


def read_freshness_state(repo: Path) -> Optional[Dict[str, Any]]:
    try:
        value = json.loads(freshness_state_path(repo).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    return value if isinstance(value, dict) else None


def write_freshness_state(repo: Path, state: Dict[str, Any]) -> None:
    encoded = (json.dumps(state, indent=2, sort_keys=True) + "\n").encode("utf-8")
    atomic_write(freshness_state_path(repo), encoded)


def main_worktree(repo: Path) -> Path:
    rows = parse_worktrees(git(repo, "worktree", "list", "--porcelain"))
    for row in rows:
        if row.get("branch") == f"refs/heads/{DEFAULT_BRANCH}":
            path = Path(row.get("worktree", "")).resolve()
            if path.is_dir():
                return path
    raise CommandError(
        "this clone needs a stable main management worktree before its "
        "freshness service can be installed"
    )


class DirtyMainError(CommandError):
    """The management worktree holds uncommitted files, so it is not updated.

    The one failure of that update a new task can start past: the task is made
    from the fetched `origin/main`, and nothing reads the management worktree's
    commit or writes to its files."""

    def __init__(self, path: Path, files: int) -> None:
        super().__init__(
            f"refusing to force-update dirty main management worktree: {path}"
        )
        self.path = path
        self.files = files


#: How long the main checkout must have lain still before what a killed Git left
#: in it is cleared. A commit whose editor is open holds its lock for a while too.
INTERRUPTED_UPDATE_SECONDS = 24 * 3600


def clear_dead_index_lock(worktree: Path) -> bool:
    """Remove the index lock a killed Git left behind, a day old and open nowhere.

    Every later update stops at it. On 2026-12-24 one was left in a computer's main
    checkout, which then stood still for eight days."""
    lock = Path(git(worktree, "rev-parse", "--path-format=absolute", "--git-path", "index.lock", check=False))
    try:
        info = lock.lstat()
        if (not lock.is_absolute() or not stat.S_ISREG(info.st_mode)
                or time.time() - info.st_mtime < INTERRUPTED_UPDATE_SECONDS or not pack_is_closed(lock)):
            return False
        lock.unlink()
    except OSError:
        return False
    return True


def park_interrupted_update(path: Path, origin_main: str) -> Optional[str]:
    """Save the files of a half-finished update to a ref, and name it.

    None when anything uncommitted could be somebody's work: a version main never
    had, something staged, a file touched within the day, or deletions alone.

    An update that is killed has written part of the newer files and not moved the
    commit, so the checkout looks dirty and is never updated again. Of the 1,006
    files found that way on 2027-01-01, one was not a version main had had."""
    status = run(("git", "-C", str(path), "status", "--porcelain=v1", "-z", "--no-renames",
                  "--untracked-files=all")).stdout
    rows = [(row[:2], row[3:]) for row in status.split("\0") if row]
    present = [name for state, name in rows if state != " D"]
    if not present or any(state not in {" M", " D", "??"} or "\n" in name for state, name in rows):
        return None
    try:
        infos = [(path / name).lstat() for name in present]
    except OSError:
        return None
    newest = max(max(info.st_mtime, info.st_ctime) for info in infos)
    if time.time() - newest < INTERRUPTED_UPDATE_SECONDS or not all(stat.S_ISREG(i.st_mode) for i in infos):
        return None
    hashed = subprocess.run(["git", "-C", str(path), "hash-object", "--stdin-paths"], cwd=str(path),
                            input="\n".join(present) + "\n", text=True, capture_output=True)
    versions = hashed.stdout.split()
    if hashed.returncode or len(versions) != len(present):
        return None
    missing = set(zip(present, versions))
    for line in git(path, "-c", "core.quotePath=false", "log", "--first-parent", "-m", "--raw", "--no-renames",
                    "--no-abbrev", "--format=", origin_main).splitlines():
        fields, _, name = line.partition("\t")
        missing.discard((name, fields.split()[3]))
    if missing:
        return None
    stamp = dt.datetime.now(dt.timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
    ref = f"refs/civvis/recovery/main/{stamp}-{secrets.token_hex(2)}-interrupted"
    try:
        git(path, "add", "--all")
        saved = git(path, "commit-tree", git(path, "write-tree"), "-p", "HEAD",
                    "-m", "The main checkout as an interrupted update left it")
        git(path, "update-ref", ref, saved)
    except CommandError:
        # Unstaged again, or the next round would take it for somebody's work.
        git(path, "reset", "--quiet", check=False)
        raise
    return ref


def force_update_main_worktree(repo: Path, origin_main: str) -> Dict[str, str]:
    """Align the clean management worktree to the exact fetched main revision.

    Task worktrees are never candidates for this update. A dirty management
    worktree is preserved verbatim and reported as an error, unless all that is in
    it is an earlier update that was stopped half-way. If a clean local
    main has commits that are not ancestors of GitHub main, keep an immutable
    recovery ref before resetting it so the scheduled repair loses no history.
    """
    path = main_worktree(repo)
    clear_dead_index_lock(path)
    dirty = git(
        path,
        "status",
        "--porcelain=v1",
        "--untracked-files=all",
    )
    parked = park_interrupted_update(path, origin_main) if dirty else None
    if dirty and not parked:
        raise DirtyMainError(path, len(dirty.splitlines()))

    before = git(path, "rev-parse", "HEAD")
    result = {
        "path": str(path),
        "before": before,
        "after": origin_main,
        "mode": "current",
    }
    if parked:
        result["recovery_ref"] = parked
        git(path, "reset", "--hard", before)
    if before == origin_main:
        return result

    ancestry = run(
        ("git", "-C", str(path), "merge-base", "--is-ancestor", before, origin_main),
        check=False,
    )
    if ancestry.returncode == 0:
        git(path, "merge", "--ff-only", origin_main)
        result["mode"] = "fast-forward"
    elif ancestry.returncode == 1:
        stamp = dt.datetime.now(dt.timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
        recovery_ref = (
            f"refs/civvis/recovery/main/{stamp}-{secrets.token_hex(2)}-{before[:12]}"
        )
        git(path, "update-ref", recovery_ref, before)
        git(path, "reset", "--hard", origin_main)
        result["mode"] = "forced"
        result["recovery_ref"] = recovery_ref
    else:
        raise CommandError(
            f"cannot determine whether local main {before[:12]} precedes "
            f"origin/main {origin_main[:12]}"
        )

    actual = git(path, "rev-parse", "HEAD")
    if actual != origin_main:
        raise CommandError(
            f"main update stopped at {actual[:12]}, expected {origin_main[:12]}"
        )
    if git(path, "status", "--porcelain=v1", "--untracked-files=all"):
        raise CommandError(f"main update left unexpected worktree changes: {path}")
    return result


#: Scan separate worktrees in parallel. Keep the status processes from
#: each starting another pool of workers to read one index.
STATUS_AT_ONCE = 6


def worktree_distances(repo: Path, origin_main: str, heads: Iterable[str]) -> Dict[str, Tuple[int, int]]:
    """Count distances from the listed commits, including detached worktrees.

    Ask Git about one ref at the pinned main commit, with one field per
    distinct worktree tip. This also keeps a branch that moves after the
    listing from changing the counts for the head we report. The fields
    describe main relative to each tip, so reverse each pair.
    """
    tips = sorted(set(heads))
    distances: Dict[str, Tuple[int, int]] = {}
    # Bound the size of the single --format argument even on a busy clone.
    batch_size = 256
    for start in range(0, len(tips), batch_size):
        batch = tips[start:start + batch_size]
        fields = " ".join(f"%(ahead-behind:{tip})" for tip in batch)
        words = git(repo, "for-each-ref", "--count=1", f"--points-at={origin_main}",
                    f"--format=%(objectname) {fields}", f"refs/remotes/origin/{DEFAULT_BRANCH}",
                    f"refs/heads/{DEFAULT_BRANCH}", check=False).split()
        # Older Git, a moved ref, or an incomplete answer leaves this batch
        # to the exact rev-list check below.
        if (len(words) != 1 + len(batch) * 2 or words[0] != origin_main
                or not all(n.isdigit() for n in words[1:])):
            continue
        # The lengths agree, checked above. `zip(strict=True)` is Python 3.10's
        # and the five-minute job may run on a Mac's own Python, which is 3.9.
        for tip, behind, ahead in zip(batch, words[1::2], words[2::2]):
            distances[tip] = (int(ahead), int(behind))
    return distances


def worktree_freshness(repo: Path, origin_main: str, *, check_other_changes: bool = True) -> List[Dict[str, Any]]:
    """Every worktree's commit and distance from `origin_main`. On task start,
    check for local changes only on main and in the calling worktree. An
    unexamined tree has no `dirty` field. Never copy an older verdict.

    ★ ONE QUESTION FOR ALL OF THEM, NOT THREE FOR EACH. This asked git for the
    commit, the status and the distance of every worktree in turn: 97 of them
    took 57 of the 99 seconds of a `start` on 2026-12-24, every start and
    every five-minute refresh, and all of it with the refresh's lock held, so
    the next `start` on that computer waited too. The listing has the commits
    already and one walk has every listed tip's distance. Only the status has to
    be asked for one by one, and those do not wait for each other.
    """
    registrations = parse_worktrees(git(repo, "worktree", "list", "--porcelain"))
    heads = (r["HEAD"] for r in registrations if r.get("HEAD") and "prunable" not in r)
    distances = worktree_distances(repo, origin_main, heads)

    def read(registration: Dict[str, str]) -> Dict[str, Any]:
        path_text = registration.get("worktree", "")
        ref = registration.get("branch", "")
        row: Dict[str, Any] = {"path": path_text, "branch": ref.removeprefix("refs/heads/") or "detached"}
        path = Path(path_text)
        if "prunable" in registration or not path.exists():
            row["prunable"] = True
            return row
        row["head"] = registration.get("HEAD") or git(path, "rev-parse", "HEAD")
        if check_other_changes or path == repo or ref == f"refs/heads/{DEFAULT_BRANCH}":
            # A background refresh must not take the index lock from a
            # writer in another worktree, even to record a changed mtime.
            row["dirty"] = bool(git(
                path, "--no-optional-locks", "-c", "core.preloadIndex=false",
                "-c", "index.threads=1", "status", "--porcelain", check=False,
            ))
        if row["head"] in distances:
            row["ahead"], row["behind"] = distances[row["head"]]
        else:
            ahead, behind = git(path, "rev-list", "--left-right", "--count", f"{row['head']}...{origin_main}").split()
            row["ahead"], row["behind"] = int(ahead), int(behind)
        return row

    with concurrent.futures.ThreadPoolExecutor(max_workers=STATUS_AT_ONCE) as pool:
        return list(pool.map(read, registrations))


def refresh_managed_worker(repo: Path) -> None:
    target = freshness_worker_path(repo)
    if not target.exists():
        return
    source = run(
        (
            "git",
            "-C",
            str(repo),
            "show",
            f"origin/{DEFAULT_BRANCH}:tools/civvis_collab.py",
        )
    ).stdout.encode("utf-8")
    if FRESHNESS_MARKER.encode("utf-8") not in source:
        # During this feature's own rollout the installed worker is newer than
        # main. Keep it until the protected trunk contains the managed version;
        # after merge, every subsequent fetch can update the worker atomically.
        return
    if target.read_bytes() != source:
        atomic_write(target, source, executable=True)


def partial_clone_fetch_options(repo: Path) -> Tuple[str, ...]:
    """Limit delta searches on large local artifacts during a blobless refresh."""
    if git(repo, "config", "--type=bool", "--get", "remote.origin.promisor", check=False) != "true":
        return ()
    if git(repo, "config", "--get", "remote.origin.partialclonefilter", check=False) != "blob:none":
        return ()
    # A promisor fetch may repack large tournament files that are already
    # here. Only override the default for this fetch. Respect settings from
    # every scope and leave the command alone if the lookup itself failed.
    configured = run(("git", "-C", str(repo), "config", "--get", "core.bigFileThreshold"), check=False)
    if configured.returncode != 1:
        return ()
    return ("-c", "core.bigFileThreshold=1m")


#: The run ledger's branch, and what its own remote is called after the remote
#: it copies (`tools/civ6_ladder.py`, `LEDGER_PROMISOR_SUFFIX`: a test holds the
#: two spellings together).
LEDGER_BRANCH = "ledger"
LEDGER_REMOTE_SUFFIX = "-ledger"
# Add a negative refspec to Git's configured fetch. The main fetch must
# exclude the ledger even if its filtered fetch failed or the branch moved
# between the two requests. Keep single-branch clones single-branch.
EXCLUDE_LEDGER = f"^refs/heads/{LEDGER_BRANCH}"
SYNC_FETCH_OPTIONS = ("-c", f"remote.origin.fetch={EXCLUDE_LEDGER}",
                      "-c", "http.lowSpeedLimit=1000", "-c", "http.lowSpeedTime=60")
#: A run's log on the ledger: the one kind of file that stays behind.
LEDGER_LOG_SUFFIX = "events.jsonl.gz"
#: The most small files `fetch_ledger_without_logs` brings in one go. A clone
#: that lacks more than this gets just the results table. Its thousands of
#: summaries are read on demand.
LEDGER_TOP_UP_LIMIT = 500


def fetch_ledger_without_logs(root: Path, remote: str = "origin", *, timeout: Optional[float] = None) -> bool:
    """Bring the run ledger's branch up to date without its run logs.
    True when the branch came.

    `git fetch origin` takes every branch, the ledger with them, and the
    ledger's run logs are 34 GB. While the branch only grows that costs a
    clone one run's log per run. It stops being true the day the logs are
    written again (2026-12-13: the logs from before 2026-12-12 each carried
    one line naming a home directory, and the branch was replaced by the same
    runs with that line rewritten): a clone that holds the old logs is then
    sent every rewritten one, all 34 GB, by the first fetch of everything it
    runs, and on a slow line that fetch never ends.

    So the ledger comes first, through its own remote (the same URL, no
    refspec of its own, `skipFetchAll`) and with `--filter=blob:none`: the
    commits and the listings, a few megabytes. Other fetches explicitly
    exclude this branch even when this request fails. What the clone holds stays,
    and a log it lacks is read on demand through that remote. A clone that
    never fetched the ledger is spared the 34 GB the same way.

    Keep the results table available for offline status reads, even on
    a first refresh. Top up missing summaries only in small batches.

    A failure is the caller's to ignore: a remote with no ledger (a fork, a
    test) is left with no ledger remote, exactly as it was.
    """
    name = f"{remote}{LEDGER_REMOTE_SUFFIX}"
    made = False
    if not git(root, "config", "--get", f"remote.{name}.url", check=False):
        url = git(root, "config", "--get", f"remote.{remote}.url", check=False)
        if not url:
            return False
        git(root, "config", f"remote.{name}.url", url)
        git(root, "config", f"remote.{name}.skipFetchAll", "true")
        made = True
    tracking = f"refs/remotes/{remote}/{LEDGER_BRANCH}"
    try:
        came = subprocess.run(
            ("git", "-C", str(root), "-c", "gc.auto=0", "-c", "http.lowSpeedLimit=1000",
             "-c", "http.lowSpeedTime=60", "fetch", "--quiet", "--no-tags", "--filter=blob:none",
             name, f"+refs/heads/{LEDGER_BRANCH}:{tracking}"),
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=timeout, check=False,
            env={**os.environ, "GIT_TERMINAL_PROMPT": "0"}).returncode == 0
    except (OSError, subprocess.SubprocessError):
        came = False
    if not came and made and not git(root, "rev-parse", "--verify", "--quiet", tracking, check=False):
        run(("git", "-C", str(root), "config", "--remove-section", f"remote.{name}"), check=False)
    if came:
        try:
            lacking = ledger_small_files_missing(root, tracking)
            if len(lacking) > LEDGER_TOP_UP_LIMIT:
                table = git(root, "rev-parse", "--verify", "--quiet", f"{tracking}:results.jsonl", check=False)
                lacking = [table] if table in lacking else []
            if lacking:
                # One request for all of them, the way git asks for what a partial clone lacks.
                subprocess.run(
                    ("git", "-C", str(root), "-c", "gc.auto=0", "-c", "fetch.negotiationAlgorithm=noop",
                     "-c", "http.lowSpeedLimit=1000", "-c", "http.lowSpeedTime=60", "fetch",
                     "--quiet", name, "--no-tags", "--no-write-fetch-head", "--recurse-submodules=no",
                     "--filter=blob:none", "--stdin"),
                    input="\n".join(lacking) + "\n", text=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                    timeout=timeout, check=False, env={**os.environ, "GIT_TERMINAL_PROMPT": "0"})
        except (OSError, subprocess.SubprocessError):
            pass
    return came


def ledger_small_files_missing(root: Path, tracking: str) -> List[str]:
    """The files at the ledger's tip that are not run logs and that this
    clone does not hold, asked without fetching any of them."""
    offline = {**os.environ, "GIT_NO_LAZY_FETCH": "1"}
    listing = subprocess.run(("git", "-C", str(root), "ls-tree", "-r", tracking), text=True, check=False,
                             stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=offline)
    if listing.returncode != 0:
        return []
    wanted = []
    for line in listing.stdout.splitlines():
        meta, _, path = line.partition("\t")
        fields = meta.split()
        if len(fields) == 3 and fields[1] == "blob" and not path.endswith(LEDGER_LOG_SUFFIX):
            wanted.append(fields[2])
    wanted = sorted(set(wanted))
    if not wanted:
        return []
    # One listing of everything the clone holds, and the difference taken
    # here. Asked name by name (`cat-file --batch-check` of the wanted ones),
    # git looks through the pack directory again after every name it does
    # not find, and a clone that fetches every five minutes with `gc.auto=0`
    # holds many packs: on one of 1,829 packs and 2,333 summaries never
    # fetched (2026-12-22) that was 4 ms a miss, 9.5 s of every
    # `live_status.py` run and every refresh. The listing took 0.5 s there
    # for 307,629 objects and gave the same 2,333 names.
    held = subprocess.run(("git", "-C", str(root), "cat-file", "--batch-all-objects", "--unordered",
                           "--batch-check=%(objectname)"), text=True, check=False,
                          stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=offline)
    if held.returncode != 0:
        # Nothing is called missing on the word of a listing that failed.
        return []
    have = set(held.stdout.split())
    return [name for name in wanted if name not in have]


def exclude_ledger_from_default_fetch(root: Path) -> None:
    """Protect older jobs that still run a plain git fetch in this clone.

    Only extend the standard wildcard mapping, once the separate ledger
    remote has actually delivered its branch. Leave custom refspecs alone.
    """
    key = "remote.origin.fetch"
    if git(root, "config", "--get-all", key, check=False) == "+refs/heads/*:refs/remotes/origin/*":
        git(root, "config", "--local", "--add", key, EXCLUDE_LEDGER)


# Interrupted index-pack processes can leave tens of GiB per attempt. A
# stalled transfer may also be old, so age alone never authorizes removal.
PACK_GRACE_SECONDS = 3600
SYNC_RESERVE_BYTES = 2 * 1024 ** 3
#: Foreground Git maintenance thresholds. CIVVIS runs git with `gc.auto=0` to
#: avoid background auto-gc fork crashes on macOS, and every refresh sets it in
#: the clone (`switch_off_automatic_maintenance`), so packs and loose objects
#: accumulate unless compacted explicitly in the foreground under FreshnessLock.
MAINTAIN_PACK_THRESHOLD = 500
MAINTAIN_LOOSE_THRESHOLD = 20_000
#: Fast O(1) trigger on `objects/00` (80 * 256 ~= 20,480 loose objects) so
#: healthy scheduled refreshes do not spawn `git count-objects`.
MAINTAIN_LOOSE_FANOUT_TRIGGER = 80
MAINTAIN_INTERVAL_SECONDS = 7 * 24 * 3600
MAINTAIN_HEADROOM_BYTES = 10 * 1024 ** 3
#: New packs that make a scheduled refresh rewrite the combined index.
INDEX_AFTER_NEW_PACKS = 50
INDEX_LOCK_GRACE_SECONDS = 3600


#: What keeps git from compacting a clone by itself, after any fetch or commit.
NO_AUTOMATIC_MAINTENANCE = (("maintenance.auto", "false"), ("gc.auto", "0"))


def switch_off_automatic_maintenance(common: Path) -> List[str]:
    """Leave compaction to `maintain`, which one process does at a time and
    only with room for it. Returns the settings this call made.

    Git's own has neither guard, and every worktree shares the clone it works
    on. On 2026-12-24 one Mac had three `git repack` start within two seconds,
    each writing its own copy of a 1.5 GB store. The disk was full from 13:43
    to 14:14 and again at 14:19, and each run that failed left its pack behind.
    A value somebody already chose for the clone stays.
    """
    made: List[str] = []
    for key, value in NO_AUTOMATIC_MAINTENANCE:
        config = ("git", "--git-dir", str(common), "config", "--local")
        try:
            if run((*config, "--get", key), check=False).stdout.strip():
                continue
            run((*config, key, value))
        except CommandError:
            continue  # a full disk or another writer: the next refresh asks again
        made.append(key)
    return made


def index_packs(common: Path) -> Dict[str, Any]:
    """Keep one index over every pack, so git does not open each of them.

    A blobless clone gains a pack for each blob it reads late, and the repack
    runs once a week. On 2026-12-23 one Mac went from 826 packs to 10,933 in 22
    hours, and `git status` took minutes in every worktree. With the combined
    index it took 0.13 s. This adds one file and removes no pack.
    """
    directory = common / "objects" / "pack"
    index, lock = directory / "multi-pack-index", directory / "multi-pack-index.lock"
    try:
        covered = index.stat().st_mtime if index.is_file() else 0.0
        new = sum(1 for entry in os.scandir(directory)
                  if entry.name.endswith(".idx") and entry.stat().st_mtime > covered)
        if new < INDEX_AFTER_NEW_PACKS:
            return {}
        if lock.exists() and time.time() - lock.stat().st_mtime > INDEX_LOCK_GRACE_SECONDS:
            lock.unlink()
    except OSError as error:
        return {"error": str(error)}
    report: Dict[str, Any] = {"new_packs": new}
    # A pack that lands while git lists the folder can abort the write. The
    # second try has the files in cache and is over in about a second.
    for _ in range(2):
        try:
            run(("git", "--git-dir", str(common), "multi-pack-index", "write", "--no-progress"))
        except CommandError as error:
            report["error"] = str(error)
            if "File exists" in str(error):
                break  # another writer holds the lock
            lock.unlink(missing_ok=True)  # the aborted write left its own
        else:
            report.pop("error", None)
            break
    return report


#: How old the commit graph may be before a scheduled refresh adds to it.
GRAPH_AFTER_SECONDS = 3600


def index_commits(common: Path) -> Dict[str, Any]:
    """Keep git's commit graph current, so a walk of the history reads one file
    and not every commit out of its pack.

    Git writes the graph when it collects garbage, and `gc.auto` is off here
    (`MAINTAIN_PACK_THRESHOLD`), so it stayed as somebody last left it. On
    2026-12-24 one Mac's was 27 days old: counting how far twelve worktrees
    were from `main` took 11.0 s, and 1.3 s after the graph was written (17 s,
    once). Every `log`, `merge-base`, `status -sb` and push on the computer
    reads the same history. A later write adds a layer for the commits since,
    in about a second.

    Nothing is downloaded for it. Every now and then a write merges the older
    layers, and git looks up each commit they name. Those of a branch that was
    squash merged and deleted here are pruned by then. The ledger's remote
    makes any clone a partial one, which fetches what it lacks, so git fetched
    them one by one, each with its whole history: 1.9 GB a commit, 84 GB in 11
    minutes on 2026-12-27. Offline, git leaves out what is gone. It cannot when
    a commit is still here and its parent is not: then the graph is written
    anew from what the branches reach, which takes no older layer in.
    """
    info = common / "objects" / "info"
    chain = info / "commit-graphs" / "commit-graph-chain"
    lock = info / "commit-graphs" / "commit-graph-chain.lock"
    try:
        written = max((path.stat().st_mtime for path in (chain, info / "commit-graph") if path.is_file()), default=0.0)
        if time.time() - written < GRAPH_AFTER_SECONDS:
            return {}
        if lock.exists() and time.time() - lock.stat().st_mtime > INDEX_LOCK_GRACE_SECONDS:
            lock.unlink()
    except OSError as error:
        return {"error": str(error)}
    report: Dict[str, Any] = {}
    for layers in ("--split", "--split=replace"):
        try:
            run(("git", "--git-dir", str(common), "commit-graph", "write", "--reachable", layers, "--no-progress"),
                env={**os.environ, "GIT_NO_LAZY_FETCH": "1"})
        except CommandError as error:
            report["error"] = str(error)
            if "File exists" in str(error):
                return report  # another writer holds the lock
            try:
                lock.unlink(missing_ok=True)  # the aborted write left its own
            except OSError:
                return report
        else:
            report.pop("error", None)
            break
    if report:
        return report
    try:
        if chain.is_file():
            # Nothing new to add leaves the file alone: ask again in an hour.
            os.utime(chain, None)
    except OSError:
        pass
    return {"written": True}


def maintenance_state_path(repo: Path) -> Path:
    return freshness_dir(repo) / "maintenance.json"


def read_maintenance_state(repo: Path) -> Dict[str, Any]:
    path = maintenance_state_path(repo)
    if not path.is_file():
        return {}
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
        return data if isinstance(data, dict) else {}
    except (OSError, ValueError):
        return {}


def git_object_stats(repo: Path) -> Dict[str, int]:
    """Parse `git count-objects -v` into counts and byte sizes."""
    raw = git(repo, "count-objects", "-v")
    values: Dict[str, int] = {}
    for line in raw.splitlines():
        key, _, rest = line.partition(":")
        if not rest:
            continue
        try:
            values[key.strip()] = int(rest.strip())
        except ValueError:
            continue
    return {
        "packs": values.get("packs", 0),
        "loose": values.get("count", 0),
        "size_pack_bytes": values.get("size-pack", 0) * 1024,
        "size_loose_bytes": values.get("size", 0) * 1024,
    }


def needs_pack_maintenance_quick(common: Path) -> bool:
    """Cheap filesystem check for pack/loose accumulation without spawning git."""
    pack_dir = common / "objects" / "pack"
    if pack_dir.is_dir():
        try:
            packs = sum(1 for e in os.scandir(pack_dir) if e.name.endswith(".pack"))
            if packs >= MAINTAIN_PACK_THRESHOLD:
                return True
        except OSError:
            pass
    fanout = common / "objects" / "00"
    if fanout.is_dir():
        try:
            if sum(1 for _ in os.scandir(fanout)) >= MAINTAIN_LOOSE_FANOUT_TRIGGER:
                return True
        except OSError:
            pass
    return False


def civ6_is_running() -> bool:
    """Whether Civilization VI is open on this Mac."""
    if sys.platform != "darwin" or not shutil.which("pgrep"):
        return False
    return not run(("pgrep", "-x", "Civ6_Exe_Child"), check=False).returncode


def _run_maintenance_locked(
    root: Path,
    common: Path,
    *,
    force: bool = False,
    dry_run: bool = False,
) -> Dict[str, Any]:
    """Run safe foreground repack/prune/rerere-gc while caller holds FreshnessLock."""
    before = git_object_stats(root)
    free_before = shutil.disk_usage(common).free
    over_threshold = (
        before["packs"] >= MAINTAIN_PACK_THRESHOLD
        or before["loose"] >= MAINTAIN_LOOSE_THRESHOLD
    )
    report: Dict[str, Any] = {
        "attempted_at": utc_now(),
        "before": before,
        "free_before_bytes": free_before,
        "needed": over_threshold,
        "ran": False,
        "dry_run": dry_run,
    }
    if not force:
        if not over_threshold:
            report["skipped"] = "pack and loose object counts are below maintenance thresholds"
            return report
        previous = read_maintenance_state(root)
        last_at = previous.get("completed_at")
        if isinstance(last_at, str) and last_at:
            try:
                elapsed = (
                    dt.datetime.now(dt.timezone.utc)
                    - dt.datetime.fromisoformat(last_at.replace("Z", "+00:00"))
                ).total_seconds()
                if elapsed < MAINTAIN_INTERVAL_SECONDS:
                    report["skipped"] = "maintenance ran within the cooldown window"
                    return report
            except ValueError:
                pass
    required_free = before["size_pack_bytes"] + MAINTAIN_HEADROOM_BYTES
    if not force and free_before < required_free:
        report["skipped"] = (
            f"insufficient free disk space for safe repack "
            f"({free_before // (1024 ** 3)} GiB free < {required_free // (1024 ** 3)} GiB needed)"
        )
        return report
    if dry_run:
        return report

    # Beside a game that is being played or filmed this is the heaviest thing a
    # timer starts: four threads held up a game's build on 2026-12-31. One thread
    # at the lowest priority cost the film no picture.
    gentle = ("nice", "-n", "19") if shutil.which("nice") else ()
    run((
        *gentle, "git", "-C", str(root),
        "-c", "core.bigFileThreshold=1m",
        "-c", f"pack.threads={1 if civ6_is_running() else 4}",
        "-c", "pack.windowMemory=1g",
        # `-a -d` alone drops a packed object the moment no branch or reflog
        # names it. On 2026-12-31 it took three commits that were eight days
        # old. A cruft pack holds such objects for the two weeks `prune` gives
        # the loose ones.
        "repack", "-a", "-d", "--cruft", "--cruft-expiration=2.weeks.ago",
    ))
    git(root, "prune", "--expire=2.weeks.ago")
    git(root, "rerere", "gc", check=False)

    after = git_object_stats(root)
    free_after = shutil.disk_usage(common).free
    report.update({
        "ran": True,
        "completed_at": utc_now(),
        "after": after,
        "free_after_bytes": free_after,
        "reclaimed_bytes": max(
            0,
            (before["size_pack_bytes"] + before["size_loose_bytes"])
            - (after["size_pack_bytes"] + after["size_loose_bytes"]),
        ),
    })
    try:
        atomic_write(
            maintenance_state_path(root),
            (json.dumps(report, indent=2, sort_keys=True) + "\n").encode("utf-8"),
        )
    except OSError:
        pass
    return report


def maintain_repository(
    repo: Path,
    *,
    force: bool = False,
    dry_run: bool = False,
    wait_seconds: float = 30.0,
) -> Dict[str, Any]:
    """Safely compact packs, prune expired loose objects, and gc rerere cache."""
    root = repo_root(repo)
    common = common_git_dir(root)
    reclaimed_tmp = clean_stale_packs(common) if not dry_run else 0
    with FreshnessLock(root, wait_seconds=wait_seconds) as acquired:
        if not acquired:
            return {
                "attempted_at": utc_now(),
                "ran": False,
                "skipped": "another refresh or maintenance operation holds the lock",
                "reclaimed_pack_bytes": reclaimed_tmp,
            }
        report = _run_maintenance_locked(root, common, force=force, dry_run=dry_run)
        report["reclaimed_pack_bytes"] = reclaimed_tmp
        return report


def maintain_command(args: argparse.Namespace) -> int:
    root = repo_root(Path(args.repo).expanduser()) if args.repo else repo_root()
    report = maintain_repository(
        root,
        force=bool(args.force),
        dry_run=bool(args.dry_run),
        wait_seconds=30.0,
    )
    if args.json:
        print(json.dumps(report, indent=2, sort_keys=True))
        return 0
    before = report.get("before") or {}
    if report.get("skipped"):
        print(
            f"maintenance skipped: {report['skipped']} "
            f"(packs={before.get('packs', '?')}, loose={before.get('loose', '?')})"
        )
        return 0
    if report.get("dry_run"):
        print(
            f"maintenance dry-run: needed={report.get('needed')} "
            f"(packs={before.get('packs', 0)}, loose={before.get('loose', 0)}, "
            f"pack_gib={before.get('size_pack_bytes', 0) / (1024 ** 3):.2f})"
        )
        return 0
    after = report.get("after") or {}
    print(
        f"maintenance complete: packs {before.get('packs', 0)} -> {after.get('packs', 0)}, "
        f"loose {before.get('loose', 0)} -> {after.get('loose', 0)}, "
        f"reclaimed {report.get('reclaimed_bytes', 0) / (1024 ** 3):.2f} GiB"
    )
    return 0


def pack_is_closed(path: Path) -> bool:
    """Require positive evidence that no process is using this temporary file."""
    if os.name == "nt":
        import ctypes
        from ctypes import wintypes
        create = ctypes.windll.kernel32.CreateFileW
        create.argtypes = (wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD, ctypes.c_void_p,
                           wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE)
        create.restype = wintypes.HANDLE
        # GENERIC_READ, no sharing, OPEN_EXISTING. Even a reader prevents this.
        handle = create(str(path), 0x80000000, 0, None, 3, 0, None)
        if handle == wintypes.HANDLE(-1).value:
            return False
        return bool(ctypes.windll.kernel32.CloseHandle(wintypes.HANDLE(handle)))
    lsof = shutil.which("lsof") or "/usr/sbin/lsof"
    try:
        check = subprocess.run([lsof, "-Fn", "--", str(path)], capture_output=True, timeout=5)
    except (OSError, subprocess.SubprocessError):
        return False
    return check.returncode == 1 and not check.stdout and not check.stderr


def clean_stale_packs(common: Path) -> int:
    """Reclaim closed Git download fragments, including those from old workers."""
    directory = common / "objects" / "pack"
    try:
        if directory.resolve() != directory:
            return 0
        candidates = list(directory.glob("tmp_pack_*"))
    except OSError:
        return 0
    cutoff = time.time() - PACK_GRACE_SECONDS
    reclaimed = 0
    for path in candidates:
        if not re.fullmatch(r"tmp_pack_[A-Za-z0-9]{6}", path.name):
            continue
        try:
            before = path.lstat()
            if (not stat.S_ISREG(before.st_mode) or before.st_nlink != 1
                    or before.st_mtime > cutoff
                    or (hasattr(os, "getuid") and before.st_uid != os.getuid())):
                continue
            if not pack_is_closed(path):
                continue
            with path.open("rb") as stream:
                if stream.read(8) not in (b"PACK\0\0\0\2", b"PACK\0\0\0\3"):
                    continue
            after = path.lstat()
            if (not os.path.samestat(before, after) or before.st_size != after.st_size
                    or before.st_mtime_ns != after.st_mtime_ns
                    or before.st_ctime_ns != after.st_ctime_ns or after.st_nlink != 1):
                continue
            path.unlink()
            reclaimed += before.st_size
        except OSError:
            # A concurrent rename, an unreadable file or a sharing violation.
            continue
    return reclaimed


def refresh_repository(repo: Path, *, wait_seconds: float = 0.0,
                       scheduled: bool = False, check_other_changes: bool = True) -> Dict[str, Any]:
    root = repo_root(repo)
    # A full drive can prevent creation of refresh.lock itself. Recover before
    # asking for a new file, and even when the server is unreachable.
    common = common_git_dir(root)
    reclaimed = clean_stale_packs(common)
    switch_off_automatic_maintenance(common)
    if scheduled and shutil.disk_usage(common).free < SYNC_RESERVE_BYTES:
        return {"fetch_error": "less than 2 GiB free after cleanup; scheduled fetch deferred",
                "reclaimed_pack_bytes": reclaimed, "attempted_at": utc_now()}
    indexed = index_packs(common) if scheduled else {}
    graphed = index_commits(common) if scheduled else {}
    with FreshnessLock(root, wait_seconds=wait_seconds) as acquired:
        if not acquired:
            previous = read_freshness_state(root) or {}
            return {**previous, "skipped": "another refresh is already running"}

        report: Dict[str, Any] = {
            "schema": FRESHNESS_SCHEMA,
            "machine": git(root, "config", "--get", "civvis.machine", check=False),
            "attempted_at": utc_now(),
            "reclaimed_pack_bytes": reclaimed,
        }
        if indexed:
            report["pack_index"] = indexed
        if graphed:
            report["commit_graph"] = graphed
        try:
            if fetch_ledger_without_logs(root):
                exclude_ledger_from_default_fetch(root)
            git(root, *partial_clone_fetch_options(root), *SYNC_FETCH_OPTIONS, "fetch", "--prune", "origin")
            origin_main = git(root, "rev-parse", f"origin/{DEFAULT_BRANCH}")
            report["fetched_at"] = utc_now()
            report["origin_main"] = origin_main
        except CommandError as error:
            report["fetch_error"] = str(error)
        else:
            try:
                report["main_update"] = force_update_main_worktree(root, origin_main)
            except DirtyMainError as error:
                report["main_update_error"] = str(error)
                report["main_dirty"] = {"path": str(error.path), "files": error.files}
            except CommandError as error:
                report["main_update_error"] = str(error)
            report["worktrees"] = worktree_freshness(root, origin_main, check_other_changes=check_other_changes)
            refresh_managed_worker(root)
            # The guard heals here too, so a checkout that predates it cannot
            # leave an older guard installed for longer than one interval, and
            # a machine nobody starts a task on still gets the new one.
            try:
                install_push_guard(root)
            except CommandError as error:
                report["push_guard_error"] = str(error)
            # Heal the periodic ledger publisher on Civ VI seats too, so hosts
            # running games that nobody starts a collab task on still pick up
            # the scheduled catch-up automatically after origin/main updates.
            disabled = disabled_services() if scheduled else frozenset()
            if (scheduled and LEDGER_PUBLISH_LABEL not in disabled
                    and ledger_publisher_source(root).is_file()):
                try:
                    install_ledger_publish_service(root)
                except CommandError as error:
                    report["ledger_publish_service_error"] = str(error)
            # And the memory guard, which a task may have installed from a
            # worktree that is gone (see `service_source`).
            if (scheduled and sys.platform == "darwin" and MEMGUARD_LABEL not in disabled
                    and memguard_source(root).is_file()):
                try:
                    install_memory_guard(root)
                except CommandError as error:
                    report["memory_guard_error"] = str(error)
            if (scheduled and sys.platform == "darwin" and CACHE_PRUNE_LABEL not in disabled
                    and cache_prune_source(root).is_file()):
                try:
                    install_cache_prune_service(root)
                except CommandError as error:
                    report["cache_prune_service_error"] = str(error)
            if scheduled and needs_pack_maintenance_quick(common):
                try:
                    report["maintenance"] = _run_maintenance_locked(root, common)
                except (CommandError, OSError) as error:
                    report["maintenance_error"] = str(error)
        write_freshness_state(root, report)
        return report


def print_refresh_report(report: Dict[str, Any]) -> None:
    if report.get("reclaimed_pack_bytes"):
        print(f"removed {report['reclaimed_pack_bytes']:,} bytes of abandoned Git downloads")
    if report.get("skipped"):
        print(f"freshness: {report['skipped']}")
        return
    if report.get("fetch_error"):
        print(f"freshness ERROR: {report['fetch_error']}", file=sys.stderr)
        return
    print(
        f"origin/{DEFAULT_BRANCH} fetched at {report.get('fetched_at', '?')} "
        f"({str(report.get('origin_main', ''))[:12]})"
    )
    update = report.get("main_update") or {}
    if update:
        detail = (
            f"main {update.get('mode', '?')}: "
            f"{str(update.get('before', ''))[:12]} -> "
            f"{str(update.get('after', ''))[:12]} ({update.get('path', '')})"
        )
        if update.get("recovery_ref"):
            detail += f"; recovery {update['recovery_ref']}"
        print(detail)
    if report.get("main_update_error"):
        print(f"main sync ERROR: {report['main_update_error']}", file=sys.stderr)
    if report.get("push_guard_error"):
        print(f"push guard ERROR: {report['push_guard_error']}", file=sys.stderr)
    if report.get("ledger_publish_service_error"):
        print(f"ledger publish service ERROR: {report['ledger_publish_service_error']}",
              file=sys.stderr)
    for row in report.get("worktrees", []):
        if row.get("prunable"):
            detail = "prunable"
        else:
            files = "files not checked"
            if "dirty" in row:
                files = "dirty" if row["dirty"] else "clean"
            detail = f"ahead {row.get('ahead', 0)}, behind {row.get('behind', 0)}, {files}"
        print(f"  {row.get('branch', 'detached')}: {detail} ({row.get('path', '')})")


def refresh_command(args: argparse.Namespace) -> int:
    root = repo_root(Path(args.repo).expanduser()) if args.repo else repo_root()
    report = refresh_repository(
        root,
        wait_seconds=0.0 if args.scheduled else 30.0,
        scheduled=bool(args.scheduled),
        # Nobody reads what the timer finds in other worktrees' files: `doctor`
        # takes only their distances from it. On a 4 GB laptop with Civ VI open,
        # 26 of these scans ran for over ten minutes and a round took three
        # times as long.
        check_other_changes=not args.scheduled,
    )
    if args.json:
        print(json.dumps(report, indent=2, sort_keys=True))
    elif (
        not args.scheduled
        or report.get("reclaimed_pack_bytes")
        or report.get("fetch_error")
        or report.get("main_update_error")
    ):
        print_refresh_report(report)
    return 1 if report.get("fetch_error") or report.get("main_update_error") else 0


def service_python() -> str:
    """The interpreter a background service starts with.

    `sys.executable` is the name this command was started by, and a service keeps
    it for weeks. On 2026-12-30 a session had put a `python3` link in its own folder
    under /tmp, and the memory guard, the cache pruner, the ladder watchdog, the
    ledger publisher and the freshness refresh of that Mac were all rewritten to
    start through it: they would have died with the folder. A link, or a virtual
    environment, in a temporary folder is followed to the first name outside one.
    Any other name is kept, for a package manager's link outlives its versions.
    """
    temporary = {os.path.realpath(folder) for folder in
                 (tempfile.gettempdir(), "/tmp", "/var/tmp", "/var/folders")}

    def passing(name: str) -> bool:
        folder = os.path.realpath(os.path.dirname(name))
        return any(folder == root or folder.startswith(root + os.sep) for root in temporary)

    name = sys.executable
    for _ in range(16):
        if not passing(name):
            return name
        if not os.path.islink(name):
            break
        name = os.path.join(os.path.dirname(name), os.readlink(name))
    return sys.executable


def install_managed_freshness_worker(repo: Path) -> Path:
    source = Path(__file__).resolve().read_bytes()
    if FRESHNESS_MARKER.encode("utf-8") not in source:
        raise CommandError("refusing to install an unmarked freshness worker")
    target = freshness_worker_path(repo)
    if target.exists() and FRESHNESS_MARKER.encode("utf-8") not in target.read_bytes():
        raise CommandError(f"refusing to replace unmanaged freshness worker: {target}")
    atomic_write(target, source, executable=True)
    return target


def freshness_service_label(repo: Path) -> str:
    return f"com.civvis.freshness.{freshness_key(repo)}"


def macos_freshness_plist_path(repo: Path) -> Path:
    return (
        Path.home()
        / "Library"
        / "LaunchAgents"
        / f"{freshness_service_label(repo)}.plist"
    )


def macos_freshness_command(repo: Path, worker: Path) -> List[str]:
    """The launchd invocation, wrapped so the agent cleans up after its clone.

    ⚠⚠ PER-CLONE AGENTS OUTLIVE THEIR CLONES. `freshness_key` hashes the git
    directory path, so every clone `bootstrap` touches installs its own
    `com.civvis.freshness.<hash>` agent — including session scratch clones that
    are deleted days later. Nothing ever deleted the agent: measured on
    `mbp-m5-max-128` on 2026-09-01, six of the host's ten freshness agents
    pointed at directories that no longer exist, each failing every five
    minutes forever. launchd cannot express "unload yourself when a path
    disappears", so the job itself checks: when its worker script or its
    target worktree is gone, it deletes its own plist and boots itself out
    instead of attempting the refresh.

    The order inside the guard matters. The plist is removed FIRST, because
    `bootout` kills this very process and nothing after it would run; a
    `bootout` that then fails (or does not exist, off macOS) still leaves the
    definition gone, so the job is dead at the next login either way.

    The refresh's log lands in the same `service.log` as before, via a shell
    redirection rather than launchd's StandardOutPath — see
    `macos_freshness_plist` for why the plist must not name it.
    """
    label = freshness_service_label(repo)
    refresh = shlex.join(
        [
            service_python(),
            str(worker),
            "refresh",
            "--scheduled",
            "--repo",
            str(main_worktree(repo)),
        ]
    )
    guard = (
        f"if [ ! -e {shlex.quote(str(worker))} ] || "
        f"[ ! -d {shlex.quote(str(main_worktree(repo)))} ]; then "
        f"/bin/rm -f -- {shlex.quote(str(macos_freshness_plist_path(repo)))}; "
        f'exec /bin/launchctl bootout "gui/$(id -u)/{label}"; '
        f"fi; "
        f"exec {refresh} >> {shlex.quote(str(freshness_dir(repo) / 'service.log'))} 2>&1"
    )
    return ["/bin/sh", "-c", guard]


def macos_freshness_plist(repo: Path, worker: Path) -> bytes:
    # ⚠ Nothing in this plist may name a path inside the clone. launchd
    # resolves WorkingDirectory and StandardOut/ErrorPath BEFORE spawning, so a
    # job that carried them could never run once the clone was deleted — which
    # is exactly the moment the self-cleanup in `macos_freshness_command` has
    # to run. The refresh does not need a cwd (`--repo` is absolute) and the
    # log is applied by the shell only on the branch where the clone exists.
    payload = {
        "EnvironmentVariables": {"CIVVIS_FRESHNESS_MARKER": FRESHNESS_MARKER},
        "Label": freshness_service_label(repo),
        # ★★★★ NOT `Background`. On an Apple-silicon host that background
        # band is a near-pause, not a yield: 12 `yes` burners under
        # `taskpolicy -b` got 0.46 of one core with the host 39% idle
        # (mbp-m5-max-128, 2026-10-04). Under a live game plus batch load the
        # refresh's per-worktree `git` calls sat runnable at priority 4 for
        # 12+ minutes over 89 worktrees, longer than StartInterval, so launchd
        # started the next run straight after and the refresh lock was held
        # almost continuously -- every `start` on the host failed with
        # "another refresh is already running". `Standard` ran a launchd agent
        # at priority 20 there and still starved at load ~100; `Interactive`
        # schedules like an app. The refresh is a few git reads per worktree,
        # so the cost of not being background is negligible.
        "ProcessType": "Interactive",
        "ProgramArguments": macos_freshness_command(repo, worker),
        "RunAtLoad": True,
        "StartInterval": FRESHNESS_INTERVAL_SECONDS,
        "ThrottleInterval": 60,
    }
    return plistlib.dumps(payload, sort_keys=True)


def systemd_quote(value: str) -> str:
    return '"' + value.replace("\\", "\\\\").replace('"', '\\"').replace("%", "%%") + '"'


def systemd_freshness_units(repo: Path, worker: Path) -> Tuple[bytes, bytes]:
    command = " ".join(
        systemd_quote(value)
        for value in (
            service_python(),
            str(worker),
            "refresh",
            "--scheduled",
            "--repo",
            str(main_worktree(repo)),
        )
    )
    service = f"""# {FRESHNESS_MARKER}
[Unit]
Description=Refresh CIVVIS Git remote state

[Service]
Type=oneshot
WorkingDirectory={systemd_quote(str(main_worktree(repo)))}
ExecStart={command}
""".encode("utf-8")
    timer = f"""# {FRESHNESS_MARKER}
[Unit]
Description=Keep CIVVIS Git remote state fresh

[Timer]
OnBootSec=60
OnUnitActiveSec={FRESHNESS_INTERVAL_SECONDS}
Persistent=true

[Install]
WantedBy=timers.target
""".encode("utf-8")
    return service, timer


def write_managed_service(path: Path, data: bytes) -> bool:
    existing = path.read_bytes() if path.exists() else b""
    marker_encodings = ("utf-8", "utf-16-le", "utf-16-be")
    if existing and not any(
        FRESHNESS_MARKER.encode(encoding) in existing for encoding in marker_encodings
    ):
        raise CommandError(f"refusing to replace unmanaged scheduler definition: {path}")
    if existing == data:
        return False
    atomic_write(path, data)
    return True


def vbscript_string(value: str) -> str:
    return '"' + value.replace('"', '""') + '"'


def windows_freshness_launcher_data(repo: Path, worker: Path) -> bytes:
    command = subprocess.list2cmdline(
        (
            service_python(),
            str(worker),
            "refresh",
            "--scheduled",
            "--repo",
            str(main_worktree(repo)),
        )
    )
    script = f"""' {FRESHNESS_MARKER}
Option Explicit

Dim shell
Dim command
Dim exitCode

Set shell = CreateObject("WScript.Shell")
command = {vbscript_string(command)}
exitCode = shell.Run(command, 0, True)
WScript.Quit exitCode
"""
    return script.encode("utf-16")


def windows_freshness_task_command(launcher: Path) -> str:
    wscript = shutil.which("wscript.exe")
    if not wscript:
        raise CommandError(
            "cannot install a windowless Windows freshness task: wscript.exe is missing"
        )
    return subprocess.list2cmdline((wscript, "//B", str(launcher)))


#: The memory guard's launchd label and thresholds.
#:
#: ⚠⚠⚠ macOS ENFORCES NO MEMORY CEILING, AND THIS FLEET HAS PROVED IT. On
#: 2026-08-10 two `civvis` benchmark processes reached a **206 GB and a 205 GB
#: physical footprint each on a 128 GB machine**, and the kernel answered with a
#: system-wide jetsam that terminated **14,818 processes**. Neither `ulimit -v`
#: nor `ulimit -d` is honoured on macOS, so nothing in the operating system was
#: ever going to stop it.
#:
#: The guard written that day lived in `~/.local/bin` on the one laptop that had
#: been hurt, installed by hand, tracked by nothing. Every other machine in the
#: fleet ran the same benchmarks with no ceiling at all. It ships here now for
#: the same reason the push guard and the freshness service do: a protection
#: that exists on one disk protects one disk.
#:
#: 32 GB hard on a 128 GB host is roughly a quarter of RAM — far above any
#: legitimate run measured here, far below the point where the kernel starts
#: killing things that were not asked. `--soft-gb` only matters once the system
#: is already short, and the guard reads PHYSICAL FOOTPRINT rather than RSS
#: because at the moment of that jetsam the offenders held 20 GB resident with
#: 186 GB parked in the compressor: an RSS limit would never have fired.
MEMGUARD_LABEL = "com.civvis.memguard"
MEMGUARD_HARD_GB = "32"
MEMGUARD_SOFT_GB = "16"
MEMGUARD_PRESSURE_PCT = "12"


def service_source(repo: Path, *parts: str) -> Path:
    """The program of a managed service, in the tree that outlives the task.

    `start` repairs the services from wherever it is run, which is often a task
    worktree, and `ship` and the hourly prune delete those. The program is the
    clone's `main` worktree's, and the caller's own only where there is none.

    Every installer has to ask here. The ledger publisher and the cache pruner
    each had this rule to themselves; the memory guard and the ladder watchdog
    did not have it. By 2026-12-25 one computer's guard had been installed from
    19 worktrees that were then deleted, and its log held 6,392 starts, one
    every ten seconds, that found no program: 18 hours without a guard.
    """
    try:
        source = main_worktree(repo).joinpath(*parts)
        if source.is_file():
            return source
    except CommandError:
        pass
    return repo_root(repo).joinpath(*parts)


def memguard_source(repo: Path) -> Path:
    return service_source(repo, "tools", "ops", "memguard.py")


def macos_memguard_plist(guard: Path) -> bytes:
    """launchd job for the memory guard. Every ten seconds, low-priority I/O."""
    logs = Path.home() / "Library" / "Logs" / "memguard-agent.log"
    arguments = "".join(
        f"\n\t\t<string>{value}</string>"
        for value in (
            service_python(),
            str(guard),
            "--hard-gb",
            MEMGUARD_HARD_GB,
            "--soft-gb",
            MEMGUARD_SOFT_GB,
            "--pressure-pct",
            MEMGUARD_PRESSURE_PCT,
        )
    )
    return (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" '
        '"http://www.apple.com/DTDs/PropertyList-1.0.dtd">\n'
        '<plist version="1.0">\n<dict>\n'
        f"\t<key>Label</key>\n\t<string>{MEMGUARD_LABEL}</string>\n"
        f"\t<key>ProgramArguments</key>\n\t<array>{arguments}\n\t</array>\n"
        "\t<key>EnvironmentVariables</key>\n\t<dict>\n"
        f"\t\t<key>HOME</key>\n\t\t<string>{Path.home()}</string>\n"
        "\t\t<key>PATH</key>\n\t\t<string>/usr/bin:/bin:/usr/sbin:/sbin</string>\n"
        "\t</dict>\n"
        "\t<key>StartInterval</key>\n\t<integer>10</integer>\n"
        "\t<key>RunAtLoad</key>\n\t<true/>\n"
        "\t<key>LowPriorityIO</key>\n\t<true/>\n"
        f"\t<key>StandardOutPath</key>\n\t<string>{logs}</string>\n"
        f"\t<key>StandardErrorPath</key>\n\t<string>{logs}</string>\n"
        f"{MANAGED_KEY}"
        "</dict>\n</plist>\n"
    ).encode("utf-8")


# ⚠⚠ EVERY MANAGED PLIST MUST CARRY THIS KEY. `write_managed_service` refuses to
# overwrite a definition that does not contain FRESHNESS_MARKER, and it makes
# that check BEFORE the "identical, nothing to do" check — so a managed plist
# written without the marker can be created once and then never updated. The
# memory guard shipped that way on 2026-08-17 (#1867): the first `bootstrap`
# installed it and every later `bootstrap` raised "refusing to replace unmanaged
# scheduler definition" the moment the content had to change, e.g. because the
# tree moved or a threshold was tuned. Emit this in the plist body, not a
# comment, so the marker survives plist round-tripping.
MANAGED_KEY = (f"\t<key>CivvisManagedBy</key>\n\t<string>{FRESHNESS_MARKER}"
               "</string>\n")

SPECTATOR_LABEL = "com.civvis.spectator"

LADDER_LABEL = "com.civvis.ladder"
LADDER_WATCHDOG_LABEL = "com.civvis.ladder-watchdog"
LADDER_STALE_HOURS = "3"
LADDER_WATCHDOG_INTERVAL_SECONDS = 600

#: Periodic catch-up publisher for finished Civ VI runs whose initial ledger
#: push failed (network glitch, fetch lock, host sleep, or lane switch). Runs
#: `civ6_ladder.py publish-pending --all-lanes` every 15 minutes; fast-paths
#: locally with zero network traffic when every logged run is already on the
#: ledger branch.
LEDGER_PUBLISH_LABEL = "com.civvis.ledger-publish"
LEDGER_PUBLISH_INTERVAL_SECONDS = 900
LEDGER_PUBLISH_LIMIT = 25
WINDOWS_LEDGER_PUBLISH_TASK = "CIVVIS Ledger Publish"
SYSTEMD_LEDGER_PUBLISH_UNIT = "civvis-ledger-publish"

#: Scheduled build-cache & export-doc retention LaunchAgent on macOS hosts.
CACHE_PRUNE_LABEL = "com.civvis.cache-prune"
CACHE_PRUNE_INTERVAL_SECONDS = 7200


def ladder_supervisor_source(repo: Path) -> Path:
    return service_source(repo, "tools", "ops", "civvis-game-supervisor.sh")


def ladder_watchdog_source(repo: Path) -> Path:
    return service_source(repo, "tools", "ops", "ladder_watchdog.py")


#: The operator's own launch wrapper, if this host has one. Only its EXISTENCE
#: is a decision here; its contents are the operator's.
LADDER_OPERATOR_WRAPPER = Path.home() / "civvis-verification-launch.command"


def ephemeral_service_source(path: Path) -> bool:
    """Whether a service program lives somewhere that is deleted out from under it.

    ⚠⚠ A LaunchAgent's program path has to outlive the job that installed it,
    and on 2026-08-28 one did not. `com.civvis.ladder-watchdog` was rewritten by
    a bootstrap run from `~/.civvis-gene-batch-joined-20260828/repo` — a batch
    scheduler's working clone, made that morning and rotated per batch — so the
    keeper for the live Civ 6 ladder was pointed at a directory whose whole
    purpose is to be replaced. The same class of failure took the exhibition
    down on 2026-08-18, when `civvis_worktree_audit.py --reap` deleted the
    worktree `civvis-spectator-runner.sh` exec'd its supervisor from, and its
    own restart loop could not recover either.

    Every one of these roots is a `.civvis-*` state directory in $HOME that some
    other job creates, rotates and deletes. A tracked checkout is not. A clone in
    a temporary folder goes the same way, at the latest with the next restart.
    """
    path = Path(path)
    if any(part.startswith(".civvis-") for part in path.parts):
        return True
    # macOS spells its temporary folder /var and /private/var.
    if {Path.home(), Path.home().resolve()} & set(path.parents):
        return False
    return any(Path(root) in path.parents for root in (
        tempfile.gettempdir(), "/tmp", "/private/tmp", "/var/folders", "/private/var/folders"))


def installed_program_is_durable(path: Path, program: str) -> bool:
    """Whether the LaunchAgent at `path` already runs `program` from a tree that
    will last.

    Read as text rather than parsed: an unreadable or absent file answers "no",
    so the caller installs one.
    """
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return False
    return any(
        candidate.endswith(program)
        and not ephemeral_service_source(Path(candidate))
        for candidate in re.findall(r"<string>([^<]*)</string>", text)
    )


def installed_keeper_is_durable(path: Path) -> bool:
    """Whether a ladder keeper is already installed from a tree that will last."""
    return installed_program_is_durable(path, "ladder_watchdog.py")


def host_plays_civ6(runs: Optional[Path] = None) -> bool:
    """Whether this host is a Civilization VI seat, on evidence rather than hope.

    The supervisor drives a real Civ 6 install through the macOS GUI: it needs
    the game, Steam, and Accessibility permission. Installing a game-playing
    launchd job on a fleet machine that has none of that would be a job that can
    only fail, so the gate is a runs directory this host has actually written.
    """
    runs = runs if runs is not None else Path.home() / "civvis-civ6-runs"
    return runs.is_dir()


def macos_ladder_watchdog_plist(
        watchdog: Path, wrapper_path: Optional[Path] = None) -> bytes:
    """The ladder keeper: one interval job, its own process, its own clock.

    ⚠⚠⚠ THERE IS DELIBERATELY NO `KeepAlive` JOB RUNNING THE SUPERVISOR. #1888
    shipped one and it cannot work on macOS: installing the control mod writes
    inside `Civ6.app`, that permission is attributed to the responsible process,
    and a LaunchAgent's children inherit launchd's empty grant set — so every
    attempt died at "cannot install .../DLC/CivvisControl" having played no
    turns, while launchd faithfully restarted a loop that could never play.
    `install.py`'s Finder fallback does not rescue it either, because driving
    Finder is an Apple Event and launchd has no Automation grant.

    So the keeper starts the loop through Terminal instead, which does hold the
    grant, and this job exists to run the keeper on an interval. It covers both
    failure modes — a loop that is gone, and a loop that is alive but finishing
    no games — because they are the same question asked in two directions. What
    matters is that it runs in its own process, so it outlives what it watches.
    """
    logs = Path.home() / "Library" / "Logs" / "civvis-ladder-watchdog.log"
    # ⚠ The keeper restarts the loop through Terminal, and with no `--supervisor`
    # it restarts the STOCK launcher — which is how a recovery on 2026-08-19
    # silently replaced the operator's configured chain (difficulty, victory
    # lane, mirror bounds, attempts per cycle) with the tree's defaults for the
    # rest of the night. Hand it the operator's own wrapper where the host has
    # one, so a recovered loop is the same loop.
    wrapper = () if wrapper_path is None else ("--supervisor", str(wrapper_path))
    arguments = "".join(
        f"\n\t\t<string>{value}</string>"
        for value in (service_python(), str(watchdog),
                      "--stale-hours", LADDER_STALE_HOURS, *wrapper)
    )
    return (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" '
        '"http://www.apple.com/DTDs/PropertyList-1.0.dtd">\n'
        '<plist version="1.0">\n<dict>\n'
        f"\t<key>Label</key>\n\t<string>{LADDER_WATCHDOG_LABEL}</string>\n"
        f"\t<key>ProgramArguments</key>\n\t<array>{arguments}\n\t</array>\n"
        "\t<key>EnvironmentVariables</key>\n\t<dict>\n"
        f"\t\t<key>HOME</key>\n\t\t<string>{Path.home()}</string>\n"
        "\t\t<key>PATH</key>\n\t\t<string>/usr/bin:/bin:/usr/sbin:/sbin</string>\n"
        "\t</dict>\n"
        "\t<key>StartInterval</key>\n\t<integer>"
        f"{LADDER_WATCHDOG_INTERVAL_SECONDS}</integer>\n"
        "\t<key>RunAtLoad</key>\n\t<true/>\n"
        "\t<key>LowPriorityIO</key>\n\t<true/>\n"
        f"\t<key>StandardOutPath</key>\n\t<string>{logs}</string>\n"
        f"\t<key>StandardErrorPath</key>\n\t<string>{logs}</string>\n"
        f"{MANAGED_KEY}"
        "</dict>\n</plist>\n"
    ).encode("utf-8")


def managed_job_is_loaded(label: str) -> bool:
    domain = f"gui/{os.getuid()}"
    return not run(("launchctl", "print", f"{domain}/{label}"),
                   check=False).returncode


def load_managed_job(label: str, path: Path, attempts: int = 10) -> None:
    """Write-then-(re)load a managed LaunchAgent, and confirm it is there.

    ⚠⚠ `launchctl bootout` IS ASYNCHRONOUS, AND `bootstrap` RIGHT BEHIND IT
    FAILS. The service is still tearing down when the next command arrives, so
    the bootstrap is refused — and because every call here passes `check=False`,
    nothing said a word. The plist was written, the job was gone, and the only
    symptom was a service that had simply stopped existing.

    Measured on this host 2026-08-18: `bootstrap` reported "installed CIVVIS
    spectator service" while `launchctl print` could not find the job at all.
    Running the identical `bootstrap` by hand a moment later loaded it first
    try, which is the signature of a race rather than a bad plist.

    So: wait for the bootout to actually take effect, retry the bootstrap while
    launchd is still busy, and RAISE if the job is not there at the end. A
    service reported as installed and absent is the failure mode this whole
    registry exists to prevent.
    """
    domain = f"gui/{os.getuid()}"
    if managed_job_is_loaded(label):
        run(("launchctl", "bootout", f"{domain}/{label}"), check=False)
        for _ in range(attempts):
            if not managed_job_is_loaded(label):
                break
            time.sleep(0.5)

    for attempt in range(attempts):
        run(("launchctl", "bootstrap", domain, str(path)), check=False)
        if managed_job_is_loaded(label):
            break
        time.sleep(0.5)
    else:
        raise CommandError(
            f"launchd would not load {label} from {path}. The plist is written "
            f"but the service is absent, which is the one outcome this must "
            f"never report as success; try `launchctl bootstrap {domain} {path}`"
        )
    run(("launchctl", "kickstart", f"{domain}/{label}"), check=False)


def retire_ladder_keepalive_job() -> bool:
    """Remove the KeepAlive supervisor job #1888 installed. True if one was there.

    Leaving it would be worse than never having shipped it. It restarts a loop
    that cannot install the control mod from launchd's grant set, so it plays no
    turns, burns a full head build every minute of ThrottleInterval, and holds
    the supervisor lock the keeper needs to start a loop that WOULD work.
    """
    path = Path.home() / "Library" / "LaunchAgents" / f"{LADDER_LABEL}.plist"
    domain = f"gui/{os.getuid()}"
    loaded = not run(("launchctl", "print", f"{domain}/{LADDER_LABEL}"),
                     check=False).returncode
    if loaded:
        run(("launchctl", "bootout", f"{domain}/{LADDER_LABEL}"), check=False)
    if path.exists():
        path.unlink()
        return True
    return loaded


def install_ladder_supervisor(repo: Path) -> List[Path]:
    """Install the ladder keeper. Empty where it does not apply.

    One interval job, covering both ways the loop stops producing attempts.
    There is no second job running the supervisor directly — see
    `macos_ladder_watchdog_plist` for why a LaunchAgent cannot play Civ 6.
    """
    if sys.platform != "darwin" or not host_plays_civ6():
        return []
    supervisor = ladder_supervisor_source(repo)
    watchdog = ladder_watchdog_source(repo)
    for source in (supervisor, watchdog):
        if not source.is_file():
            raise CommandError(f"versioned ladder service is missing: {source}")
    retire_ladder_keepalive_job()

    agents = Path.home() / "Library" / "LaunchAgents"
    path = agents / f"{LADDER_WATCHDOG_LABEL}.plist"
    # ⚠⚠ A bootstrap from a scheduler's working clone must not repoint the live
    # keeper at that clone. See `ephemeral_service_source`: on 2026-08-28 one
    # did, and the keeper for the real Civ 6 ladder was left naming a directory
    # that gets rotated per batch. An install from an ephemeral tree is still
    # better than no keeper at all, so it only stands down when a durable one is
    # already installed.
    if ephemeral_service_source(watchdog) and installed_keeper_is_durable(path):
        return [path]
    wrapper = (LADDER_OPERATOR_WRAPPER
               if LADDER_OPERATOR_WRAPPER.is_file() else None)
    changed = write_managed_service(
        path, macos_ladder_watchdog_plist(watchdog, wrapper))
    domain = f"gui/{os.getuid()}"
    loaded = not run(("launchctl", "print", f"{domain}/{LADDER_WATCHDOG_LABEL}"),
                     check=False).returncode
    if changed or not loaded:
        load_managed_job(LADDER_WATCHDOG_LABEL, path)
    return [path]


def ledger_publisher_source(repo: Path) -> Path:
    return service_source(repo, "tools", "civ6_ladder.py")


def installed_ledger_publisher_is_durable(path: Path) -> bool:
    """Whether an installed ledger publisher already names a durable tree."""
    return installed_program_is_durable(path, "civ6_ladder.py")


def ledger_publish_command(ladder: Path) -> List[str]:
    return [
        service_python(),
        str(ladder),
        "publish-pending",
        "--all-lanes",
        "--limit",
        str(LEDGER_PUBLISH_LIMIT),
    ]


def macos_ledger_publish_plist(ladder: Path) -> bytes:
    """launchd job that drains unpublished Civ VI runs to `origin/ledger`."""
    logs = Path.home() / "Library" / "Logs" / "civvis-ledger-publish.log"
    payload = {
        "CivvisManagedBy": FRESHNESS_MARKER,
        "EnvironmentVariables": {
            "GIT_TERMINAL_PROMPT": "0",
            "HOME": str(Path.home()),
            "PATH": "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin",
        },
        "Label": LEDGER_PUBLISH_LABEL,
        "LowPriorityIO": True,
        "ProgramArguments": ledger_publish_command(ladder),
        "RunAtLoad": True,
        "StandardErrorPath": str(logs),
        "StandardOutPath": str(logs),
        "StartInterval": LEDGER_PUBLISH_INTERVAL_SECONDS,
    }
    return plistlib.dumps(payload, sort_keys=True)


def windows_ledger_publish_launcher_data(ladder: Path) -> bytes:
    command = subprocess.list2cmdline(ledger_publish_command(ladder))
    script = f"""' {FRESHNESS_MARKER}
Option Explicit

Dim shell
Dim command
Dim exitCode

Set shell = CreateObject("WScript.Shell")
command = {vbscript_string(command)}
exitCode = shell.Run(command, 0, True)
WScript.Quit exitCode
"""
    return script.encode("utf-16")


def systemd_ledger_publish_units(ladder: Path) -> Tuple[bytes, bytes]:
    command = " ".join(systemd_quote(value) for value in ledger_publish_command(ladder))
    service = f"""# {FRESHNESS_MARKER}
[Unit]
Description=Publish pending CIVVIS Civ VI runs to the ledger branch

[Service]
Type=oneshot
WorkingDirectory={systemd_quote(str(ladder.parent.parent))}
Environment="GIT_TERMINAL_PROMPT=0"
ExecStart={command}
""".encode("utf-8")
    timer = f"""# {FRESHNESS_MARKER}
[Unit]
Description=Periodically publish pending CIVVIS Civ VI runs to the ledger branch

[Timer]
OnBootSec=120
OnUnitActiveSec={LEDGER_PUBLISH_INTERVAL_SECONDS}
Persistent=true

[Install]
WantedBy=timers.target
""".encode("utf-8")
    return service, timer


def install_ledger_publish_service(repo: Path) -> List[Path]:
    """Install or repair the periodic ledger catch-up publisher on Civ VI
    seats across macOS, Windows, and Linux. Empty where this host has never
    written `~/civvis-civ6-runs`."""
    if not host_plays_civ6():
        return []
    ladder = ledger_publisher_source(repo)
    if not ladder.is_file():
        raise CommandError(f"versioned ledger publisher is missing: {ladder}")
    if sys.platform == "darwin":
        path = Path.home() / "Library" / "LaunchAgents" / f"{LEDGER_PUBLISH_LABEL}.plist"
        if ephemeral_service_source(ladder) and installed_ledger_publisher_is_durable(path):
            return [path]
        changed = write_managed_service(path, macos_ledger_publish_plist(ladder))
        if changed or not managed_job_is_loaded(LEDGER_PUBLISH_LABEL):
            load_managed_job(LEDGER_PUBLISH_LABEL, path)
        return [path]
    if os.name == "nt":
        owner = ladder.parent.parent
        launcher = freshness_dir(owner) / "ledger-publish-hidden.vbs"
        if ephemeral_service_source(ladder) and launcher.is_file():
            return [launcher]
        changed = write_managed_service(
            launcher,
            windows_ledger_publish_launcher_data(ladder),
        )
        exists = not run(
            ("schtasks", "/Query", "/TN", WINDOWS_LEDGER_PUBLISH_TASK),
            check=False,
        ).returncode
        if changed or not exists:
            run(
                (
                    "schtasks",
                    "/Create",
                    "/SC",
                    "MINUTE",
                    "/MO",
                    str(max(1, LEDGER_PUBLISH_INTERVAL_SECONDS // 60)),
                    "/TN",
                    WINDOWS_LEDGER_PUBLISH_TASK,
                    "/TR",
                    windows_freshness_task_command(launcher),
                    "/F",
                ),
                cwd=owner,
            )
        return [launcher]
    if shutil.which("systemctl"):
        directory = Path.home() / ".config" / "systemd" / "user"
        service = directory / f"{SYSTEMD_LEDGER_PUBLISH_UNIT}.service"
        timer = directory / f"{SYSTEMD_LEDGER_PUBLISH_UNIT}.timer"
        if ephemeral_service_source(ladder) and service.is_file():
            return [service, timer]
        service_data, timer_data = systemd_ledger_publish_units(ladder)
        changed = write_managed_service(service, service_data)
        changed = write_managed_service(timer, timer_data) or changed
        enabled = not run(
            ("systemctl", "--user", "is-enabled", timer.name), check=False
        ).returncode
        if changed:
            run(("systemctl", "--user", "daemon-reload"))
        if changed or not enabled:
            run(("systemctl", "--user", "enable", "--now", timer.name))
        return [service, timer]
    return []


def spectator_runner_source(repo: Path) -> Path:
    return repo_root(repo) / "tools" / "ops" / "civvis-spectator-runner.sh"


def host_serves_the_exhibition(source: Optional[Path] = None) -> bool:
    """Whether this host holds the spectator's canonical source worktree.

    `docs/SPECTATOR_DEPLOY.md` has the operator create it explicitly, so its
    presence is the host saying "I serve the exhibition". Installing the job
    without it would give the machine a service that can only log a missing
    prerequisite forever.
    """
    source = source if source is not None else Path.home() / "civvis-spectator-src"
    return (source / "tools" / "spectator_supervisor.py").is_file()


def macos_spectator_plist(runner: Path, repo: Path) -> bytes:
    """launchd job for the exhibition supervisor: keep it alive.

    ⚠ UNLIKE THE LADDER, THIS ONE CAN RUN DIRECTLY UNDER launchd. The ladder's
    supervisor has to be started through Terminal because installing the
    Civilization VI control mod writes inside `Civ6.app` and macOS attributes
    that permission to the responsible process. The exhibition drives no GUI —
    `--no-open`, build, serve HTTP, play headless games — so it needs no such
    grant, and it is already running under launchd today.

    `KeepAlive` is the point. On 2026-08-18 the supervisor exited and the
    exhibition stayed down until somebody looked; its own restart loop could not
    help, because the worktree it execs its supervisor from had been deleted.
    `ThrottleInterval` bounds the other direction: a runner that refuses for a
    missing prerequisite (exit 78) retries once a minute instead of spinning.
    """
    logs = Path.home() / "Library" / "Logs" / "civvis-spectator.log"
    arguments = "".join(
        f"\n\t\t<string>{value}</string>" for value in ("/bin/zsh", str(runner))
    )
    return (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" '
        '"http://www.apple.com/DTDs/PropertyList-1.0.dtd">\n'
        '<plist version="1.0">\n<dict>\n'
        f"\t<key>Label</key>\n\t<string>{SPECTATOR_LABEL}</string>\n"
        f"\t<key>ProgramArguments</key>\n\t<array>{arguments}\n\t</array>\n"
        f"\t<key>WorkingDirectory</key>\n\t<string>{repo_root(repo)}</string>\n"
        "\t<key>EnvironmentVariables</key>\n\t<dict>\n"
        f"\t\t<key>HOME</key>\n\t\t<string>{Path.home()}</string>\n"
        f"\t\t<key>CIVVIS_DEPLOY_ROOT</key>\n\t\t<string>{repo_root(repo)}</string>\n"
        "\t\t<key>PATH</key>\n\t\t<string>"
        f"{Path.home() / '.cargo' / 'bin'}:/usr/local/bin:/opt/homebrew/bin"
        ":/usr/bin:/bin:/usr/sbin:/sbin</string>\n"
        "\t</dict>\n"
        "\t<key>KeepAlive</key>\n\t<true/>\n"
        "\t<key>RunAtLoad</key>\n\t<true/>\n"
        "\t<key>ThrottleInterval</key>\n\t<integer>60</integer>\n"
        f"\t<key>StandardOutPath</key>\n\t<string>{logs}</string>\n"
        f"\t<key>StandardErrorPath</key>\n\t<string>{logs}</string>\n"
        f"{MANAGED_KEY}"
        "</dict>\n</plist>\n"
    ).encode("utf-8")


def spectator_deployment_root(repo: Path, installed: Path) -> Path:
    """Keep a durable installed owner; callers must not move its runtime cache.

    Task launchers run from different checkouts of the same clone. Using their
    cwd rewrites the job and restarts an in-flight build on every switch. Only
    the primary checkout, main management tree and configured detached trees
    are retained; task branches and rotating batch clones are repaired.
    """
    try:
        payload = plistlib.loads(installed.read_bytes())
        environment = payload.get("EnvironmentVariables", {}) if isinstance(payload, dict) else {}
        raw = environment.get("CIVVIS_DEPLOY_ROOT") if isinstance(environment, dict) else None
        if isinstance(raw, str) and Path(raw).is_absolute():
            candidate = Path(raw).resolve()
            if not ephemeral_service_source(candidate) and repo_root(candidate) == candidate:
                durable = (candidate == common_git_dir(candidate).parent
                           or git(candidate, "rev-parse", "--abbrev-ref", "HEAD") == "HEAD"
                           or candidate == main_worktree(candidate))
                if durable and spectator_runner_source(candidate).is_file():
                    return candidate
    except (OSError, ValueError, plistlib.InvalidFileException, CommandError):
        pass
    return main_worktree(repo)


def install_spectator_service(repo: Path) -> Optional[Path]:
    """Keep the exhibition supervisor alive. `None` where it does not apply."""
    if sys.platform != "darwin" or not host_serves_the_exhibition():
        return None
    path = Path.home() / "Library" / "LaunchAgents" / f"{SPECTATOR_LABEL}.plist"
    owner = spectator_deployment_root(repo, path)
    runner = spectator_runner_source(owner)
    if not runner.is_file():
        raise CommandError(f"versioned spectator runner is missing: {runner}")
    changed = write_managed_service(path, macos_spectator_plist(runner, owner))
    domain = f"gui/{os.getuid()}"
    loaded = not run(("launchctl", "print", f"{domain}/{SPECTATOR_LABEL}"),
                     check=False).returncode
    if changed or not loaded:
        load_managed_job(SPECTATOR_LABEL, path)
    return path


def install_memory_guard(repo: Path) -> Optional[Path]:
    """Install the memory guard as a launchd job. `None` where it does not apply.

    macOS only, deliberately: the guard reads `vm_stat` and `ps` footprints,
    which are Darwin-specific, and the incident it exists to prevent is a
    Darwin jetsam. On other platforms this returns `None` rather than
    pretending — a guard reported as installed when it is not is worse than an
    honest absence.
    """
    guard = memguard_source(repo)
    if not guard.is_file():
        raise CommandError(f"versioned memory guard is missing: {guard}")
    if sys.platform != "darwin":
        return None
    path = Path.home() / "Library" / "LaunchAgents" / f"{MEMGUARD_LABEL}.plist"
    if ephemeral_service_source(guard) and installed_program_is_durable(path, "memguard.py"):
        return path
    domain = f"gui/{os.getuid()}"
    changed = write_managed_service(path, macos_memguard_plist(guard))
    loaded = not run(
        ("launchctl", "print", f"{domain}/{MEMGUARD_LABEL}"), check=False
    ).returncode
    if changed or not loaded:
        load_managed_job(MEMGUARD_LABEL, path)
    return path


#: Every managed background service, with the sentence to print when a host
#: does not get one. `bootstrap` installs them; `start` REPAIRS them, which is
#: the half that was missing.
#:
#: ⚠⚠ A SERVICE ADDED AFTER A MACHINE WAS BOOTSTRAPPED NEVER REACHED IT.
#: `bootstrap` is documented as a once-per-clone step and behaves like one, so
#: for a year the repair path on every task installed exactly the two
#: safeguards that existed when it was written — the push guard and the
#: freshness service. The memory guard and the ladder keeper were added later
#: and were bootstrap-only. Measured on `mbp-m5-pro-64` 2026-08-18: a host that
#: `host_plays_civ6()` calls a Civilization VI seat, with the freshness services
#: loaded and `com.civvis.ladder-watchdog` **absent** — so the keeper built on
#: 2026-08-17 to end a 14.3-hour silent outage was not running on the machine it
#: was built for. AGENTS.md said "the task launcher repairs both safeguards",
#: and "both" was the whole bug.
#:
#: ⚠ DISCOVERED, NOT LISTED. `test_civvis_collab.py` finds every installer that
#: writes into `~/Library/LaunchAgents` and fails if it is missing here, because
#: a hand-written list of things to repair is complete on the day it is written
#: and silently shrinks afterwards.
def cache_prune_source(repo: Path) -> Path:
    return service_source(repo, "tools", "ops", "civvis_cache_prune.py")


def installed_cache_prune_is_durable(path: Path) -> bool:
    """Whether an installed cache-prune LaunchAgent already names a durable tree."""
    return installed_program_is_durable(path, "civvis_cache_prune.py")


def macos_cache_prune_plist(pruner: Path) -> bytes:
    """launchd job that runs `tools/ops/civvis_cache_prune.py` every 2 hours."""
    logs = Path.home() / "Library" / "Logs" / "civvis-cache-prune.log"
    arguments = "".join(
        f"\n\t\t<string>{value}</string>"
        for value in (service_python(), str(pruner))
    )
    return (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" '
        '"http://www.apple.com/DTDs/PropertyList-1.0.dtd">\n'
        '<plist version="1.0">\n<dict>\n'
        f"\t<key>Label</key>\n\t<string>{CACHE_PRUNE_LABEL}</string>\n"
        f"\t<key>ProgramArguments</key>\n\t<array>{arguments}\n\t</array>\n"
        "\t<key>EnvironmentVariables</key>\n\t<dict>\n"
        f"\t\t<key>HOME</key>\n\t\t<string>{Path.home()}</string>\n"
        "\t\t<key>PATH</key>\n\t\t<string>/usr/bin:/bin:/usr/sbin:/sbin</string>\n"
        "\t</dict>\n"
        f"\t<key>StartInterval</key>\n\t<integer>{CACHE_PRUNE_INTERVAL_SECONDS}</integer>\n"
        "\t<key>RunAtLoad</key>\n\t<true/>\n"
        "\t<key>LowPriorityIO</key>\n\t<true/>\n"
        "\t<key>ProcessType</key>\n\t<string>Background</string>\n"
        f"\t<key>StandardOutPath</key>\n\t<string>{logs}</string>\n"
        f"\t<key>StandardErrorPath</key>\n\t<string>{logs}</string>\n"
        f"{MANAGED_KEY}"
        "</dict>\n</plist>\n"
    ).encode("utf-8")


def retire_legacy_cache_prune_jobs() -> List[Path]:
    """Unload and remove pre-tracked host-local `com.*.civvis-cache-prune.plist` jobs."""
    agents = Path.home() / "Library" / "LaunchAgents"
    if not agents.is_dir():
        return []
    retired: List[Path] = []
    domain = f"gui/{os.getuid()}"
    for path in sorted(agents.glob("com.*.civvis-cache-prune.plist")):
        if path.name == f"{CACHE_PRUNE_LABEL}.plist" or path.is_symlink() or not path.is_file():
            continue
        try:
            text = path.read_text(encoding="utf-8", errors="replace")
        except OSError:
            continue
        if "civvis_cache_prune.py" not in text:
            continue
        label_match = re.search(r"<key>Label</key>\s*<string>([^<]+)</string>", text)
        label = label_match.group(1) if label_match else path.stem
        run(("launchctl", "bootout", f"{domain}/{label}"), check=False)
        try:
            path.unlink()
            retired.append(path)
        except OSError:
            pass
    return retired


def install_cache_prune_service(repo: Path) -> Optional[Path]:
    """Install the scheduled build-cache pruner on macOS. `None` on other platforms."""
    if sys.platform != "darwin":
        return None
    pruner = cache_prune_source(repo)
    if not pruner.is_file():
        raise CommandError(f"versioned cache pruner is missing: {pruner}")
    retire_legacy_cache_prune_jobs()
    path = Path.home() / "Library" / "LaunchAgents" / f"{CACHE_PRUNE_LABEL}.plist"
    if ephemeral_service_source(pruner) and installed_cache_prune_is_durable(path):
        return path
    changed = write_managed_service(path, macos_cache_prune_plist(pruner))
    domain = f"gui/{os.getuid()}"
    loaded = not run(("launchctl", "print", f"{domain}/{CACHE_PRUNE_LABEL}"), check=False).returncode
    if changed or not loaded:
        load_managed_job(CACHE_PRUNE_LABEL, path)
    return path


MANAGED_SERVICES: Tuple[Tuple[str, str, str], ...] = (
    ("freshness service", "install_freshness_service", ""),
    ("memory guard", "install_memory_guard",
     "macOS only, not installed on this platform"),
    ("cache prune service", "install_cache_prune_service",
     "macOS only, not installed on this platform"),
    ("ladder service", "install_ladder_supervisor",
     "this host is not a Civilization VI seat, not installed"),
    ("ledger publish service", "install_ledger_publish_service",
     "this host is not a Civilization VI seat, not installed"),
    ("spectator service", "install_spectator_service",
     "this host does not hold the exhibition's source worktree, not installed"),
)


def managed_service_label(function: str, repo: Path) -> str:
    """The launchd label of the job a `MANAGED_SERVICES` installer keeps."""
    return {
        "install_freshness_service": lambda: freshness_service_label(repo_root(repo)),
        "install_memory_guard": lambda: MEMGUARD_LABEL,
        "install_cache_prune_service": lambda: CACHE_PRUNE_LABEL,
        "install_ladder_supervisor": lambda: LADDER_WATCHDOG_LABEL,
        "install_ledger_publish_service": lambda: LEDGER_PUBLISH_LABEL,
        "install_spectator_service": lambda: SPECTATOR_LABEL,
    }[function]()


def disabled_services() -> FrozenSet[str]:
    """Labels this Mac's user has switched off (`launchctl disable`).

    launchd refuses to load one, so repairing it can only rewrite its plist and
    then fail the task: on 2026-12-24 `start` pointed two services that had been
    switched off at a scratch clone and stopped on "launchd would not load".
    Empty off macOS, and when launchd does not answer."""
    if sys.platform != "darwin":
        return frozenset()
    try:
        answer = run(("launchctl", "print-disabled", f"gui/{os.getuid()}"))
    except CommandError:
        return frozenset()
    return frozenset(re.findall(r'^\s*"([^"\n]+)" => (?:disabled|true)\s*$', answer.stdout or "", re.M))


def install_managed_services(repo: Path) -> List[Tuple[str, str, List[Path]]]:
    """Install or repair every managed service. Idempotent, and cheap when green.

    Each installer already returns without touching launchd when its plist is
    unchanged and its job is loaded, which is what makes this safe to run on
    every `start` — the freshness service has been called that way all along.
    One the user has switched off is left exactly as it is.
    """
    results: List[Tuple[str, str, List[Path]]] = []
    disabled = disabled_services()
    for name, function, absent in MANAGED_SERVICES:
        if disabled and managed_service_label(function, repo) in disabled:
            results.append((name, "switched off in launchd on this computer, left as it is", []))
            continue
        produced = globals()[function](repo)
        if produced is None:
            paths: List[Path] = []
        elif isinstance(produced, Path):
            paths = [produced]
        else:
            paths = list(produced)
        results.append((name, absent, paths))
    return results


def install_freshness_service(repo: Path) -> List[Path]:
    root = repo_root(repo)
    worker = install_managed_freshness_worker(root)
    key = freshness_key(root)
    if sys.platform == "darwin":
        label = freshness_service_label(root)
        path = macos_freshness_plist_path(root)
        domain = f"gui/{os.getuid()}"
        changed = write_managed_service(path, macos_freshness_plist(root, worker))
        loaded = not run(
            ("launchctl", "print", f"{domain}/{label}"), check=False
        ).returncode
        if loaded and not changed:
            return [path]
        if loaded:
            run(("launchctl", "bootout", f"{domain}/{label}"))
        run(("launchctl", "bootstrap", domain, str(path)))
        run(("launchctl", "kickstart", f"{domain}/{label}"))
        return [path]
    if os.name == "nt":
        name = f"CIVVIS Git Freshness {key}"
        launcher = freshness_dir(root) / "run-hidden.vbs"
        write_managed_service(
            launcher,
            windows_freshness_launcher_data(root, worker),
        )
        command = windows_freshness_task_command(launcher)
        run(
            (
                "schtasks",
                "/Create",
                "/SC",
                "MINUTE",
                "/MO",
                str(max(1, FRESHNESS_INTERVAL_SECONDS // 60)),
                "/TN",
                name,
                "/TR",
                command,
                "/F",
            ),
            cwd=main_worktree(root),
        )
        return [worker, launcher]
    if shutil.which("systemctl"):
        directory = Path.home() / ".config" / "systemd" / "user"
        service = directory / f"civvis-freshness-{key}.service"
        timer = directory / f"civvis-freshness-{key}.timer"
        service_data, timer_data = systemd_freshness_units(root, worker)
        changed = write_managed_service(service, service_data)
        changed = write_managed_service(timer, timer_data) or changed
        enabled = not run(
            ("systemctl", "--user", "is-enabled", timer.name), check=False
        ).returncode
        if changed:
            run(("systemctl", "--user", "daemon-reload"))
        if changed or not enabled:
            run(("systemctl", "--user", "enable", "--now", timer.name))
        return [service, timer]
    raise CommandError("no supported per-user scheduler is available on this computer")


def freshness_service_error(repo: Path) -> Optional[str]:
    root = repo_root(repo)
    worker = freshness_worker_path(root)
    if not worker.is_file() or FRESHNESS_MARKER.encode("utf-8") not in worker.read_bytes():
        return (
            "managed Git freshness worker is missing; run "
            "python3 tools/civvis_collab.py bootstrap"
        )
    key = freshness_key(root)
    if sys.platform == "darwin":
        label = freshness_service_label(root)
        path = macos_freshness_plist_path(root)
        if not path.is_file() or FRESHNESS_MARKER.encode("utf-8") not in path.read_bytes():
            return "managed Git freshness LaunchAgent is missing or stale; run bootstrap"
        try:
            payload = plistlib.loads(path.read_bytes())
        except (TypeError, ValueError):
            return "managed Git freshness LaunchAgent is unreadable; run bootstrap"
        # The expected invocation comes from the one function that writes it,
        # so this check and the plist cannot drift apart — a plist from before
        # the self-cleanup guard existed reads as outdated and bootstrap
        # rewrites it.
        if (
            list(payload.get("ProgramArguments") or [])
            != macos_freshness_command(root, worker)
            or payload.get("StartInterval") != FRESHNESS_INTERVAL_SECONDS
        ):
            return "managed Git freshness LaunchAgent is outdated; run bootstrap"
        domain = f"gui/{os.getuid()}/{label}"
        if run(("launchctl", "print", domain), check=False).returncode:
            return "managed Git freshness LaunchAgent is not loaded; run bootstrap"
        return None
    if os.name == "nt":
        name = f"CIVVIS Git Freshness {key}"
        if run(("schtasks", "/Query", "/TN", name), check=False).returncode:
            return "managed Git freshness scheduled task is missing; run bootstrap"
        return None
    if shutil.which("systemctl"):
        directory = Path.home() / ".config" / "systemd" / "user"
        timer = f"civvis-freshness-{key}.timer"
        service_path = directory / f"civvis-freshness-{key}.service"
        timer_path = directory / timer
        try:
            service_text = service_path.read_text(encoding="utf-8")
            timer_text = timer_path.read_text(encoding="utf-8")
        except OSError:
            return "managed Git freshness systemd units are missing; run bootstrap"
        if (
            FRESHNESS_MARKER not in service_text
            or str(worker) not in service_text
            or '"refresh" "--scheduled" "--repo"' not in service_text
            or FRESHNESS_MARKER not in timer_text
            or f"OnUnitActiveSec={FRESHNESS_INTERVAL_SECONDS}" not in timer_text
        ):
            return "managed Git freshness systemd units are outdated; run bootstrap"
        if run(("systemctl", "--user", "is-enabled", timer), check=False).returncode:
            return "managed Git freshness timer is not enabled; run bootstrap"
        return None
    return "no supported per-user scheduler is available for Git freshness"


def freshness_state_error(repo: Path, remote_main: str = "") -> Optional[str]:
    state = read_freshness_state(repo)
    if not state:
        return "Git freshness heartbeat is missing; run python3 tools/civvis_collab.py bootstrap"
    if state.get("schema") != FRESHNESS_SCHEMA:
        return "Git freshness heartbeat schema is outdated; run bootstrap"
    configured_machine = git(repo, "config", "--get", "civvis.machine", check=False)
    if configured_machine and state.get("machine") != configured_machine:
        return "Git freshness heartbeat belongs to a different machine identity"
    if state.get("fetch_error"):
        return "last Git freshness fetch failed: " + str(state["fetch_error"])
    if state.get("main_update_error"):
        return "last automatic main update failed: " + str(state["main_update_error"])
    try:
        observed = dt.datetime.fromisoformat(str(state.get("fetched_at", "")))
        if observed.tzinfo is None:
            raise ValueError
        age = (dt.datetime.now(dt.timezone.utc) - observed).total_seconds()
    except (TypeError, ValueError):
        return "Git freshness heartbeat timestamp is invalid; run bootstrap"
    if age > FRESHNESS_STALE_SECONDS:
        return f"Git freshness heartbeat is stale ({int(age)} seconds old)"
    if remote_main and state.get("origin_main") != remote_main:
        return "this computer has not fetched the current GitHub main revision"
    return None


def gh_api_optional(path: str) -> Tuple[int, Any]:
    result = run(("gh", "api", path), check=False)
    if result.returncode:
        return result.returncode, None
    return 0, json.loads(result.stdout)


def gh_api_write(
    method: str, path: str, payload: Dict[str, Any], *, check: bool = True
) -> Any:
    """Call a writing GitHub endpoint.

    With ``check=False`` a rejected call returns ``None`` instead of raising, so
    a caller can fall back to a different strategy.
    """
    result = subprocess.run(
        ("gh", "api", "--method", method, path, "--input", "-"),
        input=json.dumps(payload),
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        check=False,
    )
    if result.returncode and not check:
        return None
    if result.returncode:
        detail = "\n".join(
            value.strip() for value in (result.stdout, result.stderr) if value.strip()
        )
        raise CommandError(
            f"GitHub {method} {path} failed ({result.returncode}): {detail}"
        )
    return json.loads(result.stdout or "null")


def personal_repository_protection_payload() -> Dict[str, Any]:
    """Return branch protection accepted for a user-owned GitHub repository."""
    return {
        "required_status_checks": {
            # Not strict. Requiring every branch to be rebased onto the newest
            # main serialises the whole fleet: with N open PRs and one merge per
            # CI round, every other branch is invalidated the moment one lands,
            # and the queue spends its time re-running green checks. The checks
            # themselves still gate; only the up-to-date requirement is dropped.
            "strict": False,
            "contexts": ["cargo-test", "collaboration-policy"],
        },
        # Admins are not held to the required checks, so an outage outside the
        # repository can never hard-block main. On 2026-07-25 GitHub-hosted
        # Actions stopped starting jobs at all (a billing failure), every run
        # died in three seconds with zero steps, and with enforce_admins on there
        # was no way to land verified work. Self-hosted runners fixed the cause;
        # this keeps the next such outage from being unrecoverable.
        "enforce_admins": False,
        "required_pull_request_reviews": {
            "dismiss_stale_reviews": False,
            "require_code_owner_reviews": False,
            "required_approving_review_count": 0,
            "require_last_push_approval": False,
        },
        "restrictions": None,
        "required_conversation_resolution": True,
        "required_linear_history": True,
        "allow_force_pushes": False,
        "allow_deletions": False,
        "block_creations": False,
        "lock_branch": False,
    }


def enforce_github_command(args: argparse.Namespace) -> int:
    root = repo_root()
    permission = gh_json(("api", f"repos/{REPOSITORY}", "--jq", ".permissions.admin"), cwd=root)
    if permission is not True:
        raise CommandError(
            "the active GitHub account is not a repository administrator; "
            "authenticate the repository owner's account, then rerun"
        )

    gh_api_write(
        "PATCH",
        f"repos/{REPOSITORY}",
        {
            "allow_squash_merge": True,
            "allow_merge_commit": False,
            "allow_rebase_merge": False,
            "allow_auto_merge": True,
            "delete_branch_on_merge": True,
            "squash_merge_commit_title": "PR_TITLE",
            "squash_merge_commit_message": "PR_BODY",
        },
    )
    gh_api_write(
        "PUT",
        f"repos/{REPOSITORY}/branches/{DEFAULT_BRANCH}/protection",
        personal_repository_protection_payload(),
    )
    print("GitHub enforcement applied: PR-only current green main, squash-only, no force/delete")
    return audit_command(argparse.Namespace(json=False))


class Audit:
    """The repository held to its own rules, and this computer with it.

    GitHub's settings, the open pull requests and their branches, then the
    worktrees, the push guard and the synchronization service here. Each check
    adds what it found to `errors`, `warnings` or `ok`, and none stops the ones
    after it."""

    REQUIRED_CHECKS = {"cargo-test", "collaboration-policy"}
    REQUIRED_WORKFLOWS = {
        ".github/workflows/tests.yml",
        ".github/workflows/collaboration-policy.yml",
    }

    def __init__(self, root: Path):
        self.root = root
        self.errors: List[str] = []
        self.warnings: List[str] = []
        self.ok: List[str] = []
        #: GitHub's `main`, or "" when it could not be asked.
        self.main_sha = ""

    def run(self) -> Dict[str, List[str]]:
        if shutil.which("gh"):
            self.check_github()
        else:
            self.errors.append(
                "GitHub CLI is unavailable; remote enforcement cannot be audited"
            )
        self.check_worktrees()
        self.settle(
            push_guard_error(self.root),
            "shared local pre-push guard is installed and current",
        )
        self.settle(
            freshness_service_error(self.root),
            "automatic Git main synchronization service is installed and enabled",
        )
        if self.settle(
            freshness_state_error(self.root, self.main_sha),
            "this computer synchronized its management checkout to GitHub main recently",
        ):
            self.check_worktrees_are_current()
        self.check_old_autosync()
        return {"errors": self.errors, "warnings": self.warnings, "ok": self.ok}

    def settle(self, error: Optional[str], ok: str) -> bool:
        """Note the error if there is one, else that all is well."""
        if error:
            self.errors.append(error)
        else:
            self.ok.append(ok)
        return not error

    # ------------------------------------------------------------- GitHub
    def check_github(self) -> None:
        repo = gh_json(("api", f"repos/{REPOSITORY}"), cwd=self.root)
        heads = remote_heads(self.root)
        self.main_sha = heads.get(DEFAULT_BRANCH, "")
        self.settle(
            "repository permits non-squash merge methods"
            if repo.get("allow_merge_commit") or repo.get("allow_rebase_merge")
            else None,
            "squash is the only enabled merge method",
        )
        self.settle(
            None
            if repo.get("delete_branch_on_merge")
            else "merged branches are not deleted automatically",
            "merged branches are deleted automatically",
        )
        self.check_protection(
            is_admin=bool((repo.get("permissions") or {}).get("admin"))
        )
        self.check_workflows()
        prs = existing_pr_claims(self.root)
        self.check_pull_requests([int(pr["number"]) for pr in prs])
        self.check_branches(
            heads, claimed={str(pr.get("headRefName") or "") for pr in prs}
        )

    def check_protection(self, *, is_admin: bool) -> None:
        _, rulesets = gh_api_optional(f"repos/{REPOSITORY}/rulesets")
        active = [row for row in (rulesets or []) if row.get("enforcement") == "active"]
        refused, protection = gh_api_optional(
            f"repos/{REPOSITORY}/branches/{DEFAULT_BRANCH}/protection"
        )
        if not active and refused and not is_admin:
            self.warnings.append(
                "non-admin GitHub account cannot inspect main branch protection; "
                "rerun the audit with owner credentials for authoritative verification"
            )
        else:
            self.settle(
                "no active GitHub ruleset or branch protection protects main"
                if not active and refused
                else None,
                "GitHub protects main",
            )
        if protection:
            self.check_protection_rules(protection)

    def check_protection_rules(self, protection: Dict[str, Any]) -> None:
        def enabled(rule: str) -> bool:
            return bool((protection.get(rule) or {}).get("enabled"))

        status_checks = protection.get("required_status_checks") or {}
        self.settle(
            None
            if self.REQUIRED_CHECKS <= set(status_checks.get("contexts") or [])
            else "main does not require both cargo-test and collaboration-policy",
            "main requires cargo-test and collaboration-policy checks",
        )
        # `strict` and `enforce_admins` are deliberately off; see
        # personal_repository_protection_payload(). Requiring up-to-date heads
        # serialises the queue behind one merge per CI round, and holding
        # admins to the checks left main unmergeable for hours on 2026-07-25
        # when Actions could not start a single job. Flag the old settings as
        # warnings so the audit agrees with what enforce-github writes.
        if status_checks.get("strict"):
            self.warnings.append(
                "main requires up-to-date PR heads; this serialises the merge queue"
            )
        if enabled("enforce_admins"):
            self.warnings.append(
                "main holds admins to the required checks; a CI outage can hard-block main"
            )
        if not enabled("required_conversation_resolution"):
            self.errors.append("main does not require conversation resolution")
        if enabled("allow_force_pushes"):
            self.errors.append("main permits force pushes")
        if enabled("allow_deletions"):
            self.errors.append("main permits deletion")

    def check_workflows(self) -> None:
        rows = gh_json(
            ("workflow", "list", "--repo", REPOSITORY,
             "--limit", LIST_LIMIT, "--json", "name,path,state"),
            cwd=self.root,
        )
        active = {row["path"] for row in (rows or []) if row.get("state") == "active"}
        missing = sorted(self.REQUIRED_WORKFLOWS - active)
        self.settle(
            "required workflows are not active: " + ", ".join(missing) if missing else None,
            "test and collaboration-policy workflows are active",
        )

    def check_pull_requests(self, numbers: Sequence[int]) -> None:
        views = {
            number: gh_json(
                (
                    "pr",
                    "view",
                    str(number),
                    "--repo",
                    REPOSITORY,
                    "--json",
                    "files,commits,isDraft,body,headRefName,headRefOid,number",
                ),
                cwd=self.root,
            )
            for number in numbers
        }
        # `gh pr view` reports paths without patches, which would force the
        # whole-file fallback and report collisions CI does not. Fetch the same
        # hunk ranges check-pr uses so the audit and the gate always agree.
        ranges = {number: gh_pr_file_ranges(number, cwd=self.root) for number in views}
        coordination = {
            number: split_coordination(
                parse_claims(str(view.get("body") or "")).get("coordinated", "")
            )
            for number, view in views.items()
        }
        faults = 0
        for number, view in views.items():
            others = {
                other: paths
                for other, paths in ranges.items()
                if other != number and set(paths) & set(ranges[number])
            }
            violations = validate_pr(
                view,
                files=sorted({row["path"] for row in view.get("files", [])}),
                commit_subjects=[row["messageHeadline"] for row in view.get("commits", [])],
                ranges=ranges[number],
                other_ranges=others,
                other_coordination={other: coordination[other] for other in others},
            )
            faults += len(violations)
            self.errors.extend(f"PR #{number}: {violation}" for violation in violations)
            if not view.get("isDraft"):
                self.check_freshness(number, str(view.get("headRefOid") or ""))
        if views and not faults:
            self.ok.append(f"all {len(numbers)} open PR claim(s) satisfy policy")

    def check_freshness(self, number: int, head_sha: str) -> None:
        """Warn of a ready PR that trails main, or that cannot be measured."""
        if not self.main_sha or not head_sha:
            return
        comparison, unmeasured = comparison_or_reason(
            lambda: gh_json(
                ("api", f"repos/{REPOSITORY}/compare/{self.main_sha}...{head_sha}"),
                cwd=self.root,
            )
        )
        if comparison is None:
            # ⚠ THIS IS THE CALL THAT KILLED THE WHOLE AUDIT. One PR GitHub
            # would not compare raised out of the loop and `audit` printed no
            # findings at all — not the other PRs' violations, not the branch
            # checks after them, nothing. A report that reports nothing when
            # one row is awkward is worse than the row.
            self.warnings.append(
                f"PR #{number}: could not compare against main "
                f"({unmeasured}); freshness unverified"
            )
        elif not compare_status_is_current(str(comparison.get("status") or "")):
            # Transient, and enforced by GitHub at merge time. See the note in
            # check_pr_action.
            self.warnings.append(
                f"PR #{number}: behind current main; GitHub will "
                "require an update before it can merge"
            )

    def check_branches(self, heads: Iterable[str], *, claimed: Set[str]) -> None:
        for branch in sorted(heads):
            if branch == DEFAULT_BRANCH or branch in DATA_BRANCHES:
                continue
            if not BRANCH_RE.fullmatch(branch):
                self.errors.append(f"nonconforming remote development branch: {branch}")
            elif branch not in claimed:
                self.errors.append(f"remote task branch has no open PR claim: {branch}")

    # ------------------------------------------------------- this computer
    def check_worktrees(self) -> None:
        rows = parse_worktrees(git(self.root, "worktree", "list", "--porcelain"))
        for row in rows:
            path = Path(row.get("worktree", ""))
            branch = row.get("branch", "").removeprefix("refs/heads/")
            if "prunable" in row:
                self.warnings.append(
                    f"prunable worktree registration: {row.get('worktree', '')}"
                )
                continue
            status = git(path, "status", "--porcelain", check=False) if path.exists() else ""
            if branch == DEFAULT_BRANCH and status:
                self.errors.append(f"main worktree is dirty: {path}")
            elif branch and branch != DEFAULT_BRANCH and not BRANCH_RE.fullmatch(branch):
                label = "dirty" if status else "clean"
                self.warnings.append(
                    f"legacy/nonconforming {label} worktree branch {branch}: {path}"
                )
        self.ok.append(f"inspected {len(rows)} local worktree registration(s)")

    def check_worktrees_are_current(self) -> None:
        """What the last synchronization said of each worktree's distance."""
        for row in (read_freshness_state(self.root) or {}).get("worktrees", []):
            behind = int(row.get("behind", 0))
            if not behind:
                continue
            found = self.errors if row.get("branch") == DEFAULT_BRANCH else self.warnings
            found.append(
                f"local worktree {row.get('branch', 'detached')} is "
                f"{behind} commit(s) behind main: {row.get('path', '')}"
            )

    def check_old_autosync(self) -> None:
        """The jobs that rewrote checkouts before the managed service did."""
        if sys.platform == "darwin":
            agents = Path.home() / "Library" / "LaunchAgents"
            active = sorted(agents.glob("*civvis*autosync*.plist")) if agents.exists() else []
            self.settle(
                "unmanaged mutating CIVVIS launch agents remain installed: "
                + ", ".join(map(str, active))
                if active
                else None,
                "no unmanaged mutating CIVVIS launch agent is installed",
            )
        elif os.name == "nt" and shutil.which("schtasks"):
            result = run(("schtasks", "/Query", "/TN", "CIVVIS Git Autosync"), check=False)
            if result.returncode == 0:
                self.errors.append(
                    "unmanaged mutating CIVVIS scheduled task remains installed"
                )
        elif shutil.which("systemctl"):
            result = run(
                ("systemctl", "--user", "is-enabled", "civvis-autosync.timer"), check=False
            )
            if result.returncode == 0:
                self.errors.append(
                    "unmanaged mutating CIVVIS systemd timer remains enabled"
                )


def audit_repo(root: Path) -> Dict[str, List[str]]:
    return Audit(root).run()


def print_findings(findings: Dict[str, List[str]], *, as_json: bool = False) -> None:
    if as_json:
        print(json.dumps(findings, indent=2, sort_keys=True))
        return
    labels = {"errors": "ERROR", "warnings": "WARNING", "ok": "OK"}
    for level in ("errors", "warnings", "ok"):
        for message in findings[level]:
            print(f"{labels[level]:7} {message}")
    print(
        f"SUMMARY errors={len(findings['errors'])} "
        f"warnings={len(findings['warnings'])} ok={len(findings['ok'])}"
    )


def audit_command(args: argparse.Namespace) -> int:
    findings = audit_repo(repo_root())
    print_findings(findings, as_json=args.json)
    return 1 if findings["errors"] else 0


def monitor_command(args: argparse.Namespace) -> int:
    root = repo_root()
    duration = max(1, args.duration_minutes) * 60
    interval = max(60, args.interval_seconds)
    deadline = time.monotonic() + duration
    log_path = Path(args.log).expanduser().resolve()
    log_path.parent.mkdir(parents=True, exist_ok=True)
    rounds = 0
    ever_failed = False
    previous_heads = remote_heads(root)
    while True:
        rounds += 1
        observed = dt.datetime.now(dt.timezone.utc).isoformat()
        findings = audit_repo(root)
        current_heads = remote_heads(root)
        main_before = previous_heads.get(DEFAULT_BRANCH)
        main_after = current_heads.get(DEFAULT_BRANCH)
        if main_before and main_after and main_before != main_after:
            git(root, "fetch", "--prune", "origin", DEFAULT_BRANCH)
            ancestry = run(
                (
                    "git",
                    "-C",
                    str(root),
                    "merge-base",
                    "--is-ancestor",
                    main_before,
                    main_after,
                ),
                check=False,
            )
            if ancestry.returncode:
                findings["errors"].append(
                    f"main was rewritten or force-pushed: {main_before[:7]} -> {main_after[:7]}"
                )
                commits = [main_after]
            else:
                commits = git(
                    root, "rev-list", "--reverse", f"{main_before}..{main_after}"
                ).splitlines()
            for sha in commits:
                pr_number = associated_pr_number(sha)
                if pr_number is None:
                    subject = git(root, "show", "-s", "--format=%s", sha)
                    findings["errors"].append(
                        f"direct main commit detected: {sha[:7]} {subject}"
                    )
                else:
                    findings["ok"].append(
                        f"main commit {sha[:7]} is backed by merged PR #{pr_number}"
                    )
                    parent_sha = git(root, "rev-parse", f"{sha}^")
                    gate_errors = merged_pr_gate_errors(pr_number, parent_sha)
                    for error in gate_errors:
                        findings["errors"].append(
                            f"PR #{pr_number} merged without a green gate: {error}"
                        )
                    if not gate_errors:
                        findings["ok"].append(
                            f"PR #{pr_number} had both required checks green before merge"
                        )
        for branch, sha in current_heads.items():
            if (
                branch == DEFAULT_BRANCH
                or branch in DATA_BRANCHES
                or previous_heads.get(branch) == sha
            ):
                continue
            if not BRANCH_RE.fullmatch(branch):
                findings["errors"].append(
                    f"new or updated nonconforming remote branch: {branch} at {sha[:7]}"
                )
        previous_heads = current_heads
        ever_failed = ever_failed or bool(findings["errors"])
        record = {"observed_at": observed, "round": rounds, **findings}
        with log_path.open("a", encoding="utf-8") as handle:
            handle.write(json.dumps(record, sort_keys=True) + "\n")
        print(
            f"MONITOR {observed} round={rounds} errors={len(findings['errors'])} "
            f"warnings={len(findings['warnings'])}",
            flush=True,
        )
        if time.monotonic() >= deadline:
            break
        next_audit = min(deadline, time.monotonic() + interval)
        while time.monotonic() < next_audit:
            remaining = next_audit - time.monotonic()
            time.sleep(min(60, max(0, remaining)))
            if time.monotonic() < next_audit:
                print("MONITOR heartbeat: waiting for next fleet audit", flush=True)
    print(f"MONITOR complete rounds={rounds} log={log_path}")
    return 1 if ever_failed else 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)

    bootstrap = sub.add_parser(
        "bootstrap",
        help="install clone guards and automatic main synchronization",
    )
    bootstrap.set_defaults(func=bootstrap_command)

    refresh = sub.add_parser(
        "refresh",
        help="force-update the main checkout and report task-worktree freshness",
    )
    refresh.add_argument("--json", action="store_true")
    refresh.add_argument("--scheduled", action="store_true", help=argparse.SUPPRESS)
    refresh.add_argument("--repo", default="", help=argparse.SUPPRESS)
    refresh.set_defaults(func=refresh_command)

    maintain = sub.add_parser(
        "maintain",
        help="compact Git packs, prune expired loose objects, and gc rerere cache in the foreground",
    )
    maintain.add_argument("--force", action="store_true",
                          help="run maintenance even when pack/loose counts are below threshold")
    maintain.add_argument("--dry-run", action="store_true",
                          help="inspect pack/loose object counts and eligibility without modifying Git")
    maintain.add_argument("--json", action="store_true")
    maintain.add_argument("--repo", default="", help=argparse.SUPPRESS)
    maintain.set_defaults(func=maintain_command)

    start = sub.add_parser("start", help="create a task worktree, branch, and draft PR claim")
    start.add_argument("task", help="lowercase hyphenated task slug")
    start.add_argument("--machine", help="stable fleet-unique machine ID")
    start.add_argument("--agent", help="active agent/session ID")
    start.add_argument("--path", action="append", required=True, help="claimed path or glob")
    start.add_argument("--coordinate", type=int, action="append", default=[], help="coordinated PR number")
    start.add_argument("--title", help="draft PR title")
    start.add_argument("--parent", help="directory in which to create the worktree")
    start.add_argument(
        "--plain", action="store_true",
        help="check the worktree out as git does, sharing no files with this clone",
    )
    start.add_argument("--dry-run", action="store_true")
    start.set_defaults(func=start_task)

    ship = sub.add_parser(
        "ship",
        help="push a finished task, wait for green CI, merge it, and verify live",
    )
    ship.add_argument(
        "--timeout-seconds", type=float, default=1200.0,
        help="give up after this long with no check of the head queued or "
             "running on GitHub (default %(default)g)")
    ship.add_argument("--poll-seconds", type=float, default=10.0)
    ship.add_argument(
        "--live-timeout-seconds",
        type=float,
        default=LIVE_BUILD_HANDOFF_TIMEOUT_S,
    )
    ship.add_argument(
        "--live-url",
        default=os.environ.get(
            "CIVVIS_LIVE_STATUS_URL", "http://127.0.0.1:8766/status"
        ),
    )
    ship.add_argument(
        "--merge-main",
        action="store_true",
        help="merge main and start a new gate run even when the pushed head "
             "already has one worth keeping",
    )
    ship.set_defaults(func=ship_task)

    check_pr = sub.add_parser("check-pr", help="validate the current GitHub pull request event")
    check_pr.add_argument("--event", default=os.environ.get("GITHUB_EVENT_PATH", ""))
    check_pr.add_argument("--repository", default=os.environ.get("GITHUB_REPOSITORY", REPOSITORY))
    check_pr.add_argument("--token", default=os.environ.get("GITHUB_TOKEN", ""))

    audit = sub.add_parser("audit", help="audit local and GitHub fleet enforcement")
    audit.add_argument("--json", action="store_true")
    audit.set_defaults(func=audit_command)

    enforce = sub.add_parser("enforce-github", help="apply repository and main protection settings")
    enforce.set_defaults(func=enforce_github_command)

    install_hooks = sub.add_parser(
        "install-hooks", help="install the shared local pre-push guard for this clone"
    )
    install_hooks.set_defaults(func=install_hooks_command)

    claim = sub.add_parser(
        "claim", help="add paths to what this task's pull request claims"
    )
    claim.add_argument("paths", nargs="+", metavar="PATH", help="path or glob to claim")
    claim.set_defaults(func=claim_command)

    supersedes = sub.add_parser(
        "supersedes", help="say in this task's pull request whose recent work it replaces"
    )
    supersedes.add_argument("work", nargs="+", metavar="NUMBER",
                            help="the pull request replaced, or a commit that had none")
    supersedes.set_defaults(func=supersedes_command)

    why = sub.add_parser(
        "why", help="say which tests failed in this task's red checks, and what each said"
    )
    why.add_argument("--pr", type=int, help="another pull request's number")
    why.add_argument("--run", help="an Actions run's id or address, for a run on main")
    why.set_defaults(func=why_command)

    monitor = sub.add_parser("monitor", help="run recurring fleet audits")
    monitor.add_argument("--duration-minutes", type=int, default=180)
    monitor.add_argument("--interval-seconds", type=int, default=300)
    monitor.add_argument(
        "--log",
        default=str(Path.home() / ".local/state/civvis-collab/monitor.jsonl"),
    )
    monitor.set_defaults(func=monitor_command)
    return parser


def main(argv: Optional[Sequence[str]] = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    if args.command == "check-pr":
        if not args.event:
            parser.error("check-pr requires --event or GITHUB_EVENT_PATH")
        if not args.token:
            parser.error("check-pr requires --token or GITHUB_TOKEN")
        return check_pr_action(Path(args.event), args.token, args.repository)
    try:
        return int(args.func(args))
    except CommandError as exc:
        print(f"ERROR: {exc}", file=sys.stderr)
        return exc.exit_code


if __name__ == "__main__":
    raise SystemExit(main())
