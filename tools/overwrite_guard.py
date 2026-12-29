#!/usr/bin/env python3
"""Refuse a PR that silently deletes freshly merged work.

On 2026-08-05 the operator asked what had been overwriting what across the
fleet. Blaming every line deleted on `main` over the preceding week answered
it: sequential rewrites of the same hot regions — machines redesigning the
map-lens panel and the volcano tiles hours apart (#1109 → #1138 → #1191 →
#1199, #1153 → #1185 → #1226), and wide purges sweeping along fresh unrelated
lines (#969, #1194, #1155). Every one of those PRs merged green: nothing in CI
asked "who wrote the lines you are deleting, and how recently?" The damage was
only visible afterwards, in `Restore ...` commits (#1124, #1146).

This check asks that question before the merge. It blames every line the PR
deletes, at the PR's merge base. Deleting *old* lines is ordinary maintenance
and passes silently. Deleting lines that landed on `main` within the last
KEEP_DAYS is either deliberate supersession — in which case saying so costs
one line of the PR body — or exactly the accident this repository kept having.

A deletion of young work is acknowledged by naming its source anywhere in the
PR body: the victim PR's `#number` (a `Supersedes: #N` or `Coordinated with:
#N` line both qualify) or the victim commit's short sha. An acknowledged
deletion always passes; the check never judges whether replacing the work is
wise, only whether it is stated.

A genuinely bulk rewrite waives the whole check with a line of its own:

    overwrite-guard: allow <why this rewrite replaces the work it deletes>

⚠ That line is matched **anchored to the start of a line, and the reason is
mandatory**. It used to be neither: `WAIVER in body`, a bare substring, meant
any pull request whose body merely *mentioned* the marker switched the gate off
— prose about the guard, a quotation of this docstring, an indented block
showing the shape. #2328 found it on itself while writing `speed_ab.py`'s
`paired-cost: allow <reason>` hatch as an analogy to this one: its body
discussed the marker, and the guard printed "waived" where the author expected
victims. Nothing had in fact been waived silently — every pull request merged
that day was checked — but the hole was open from #1262 until now.

The two halves are one idea. Line-anchoring means writing *about* a switch
cannot flip it. A mandatory reason means the hatch costs a sentence, and that
sentence is exactly what #2059 never had to write. `speed_ab.py` spells its
hatch the same way on purpose, so the fleet learns one idiom rather than two.

Thresholds, tuned on the week that motivated this: a victim is reported when
the PR deletes >= 25 of its young lines, or when the PR deletes >= 50 young
lines across all victims combined (that aggregate is what caught #1155, which
shaved 7-14 lines from each of four fresh PRs). Adjacent-hunk churn of a few
lines never trips it. `AI_PLAYER_ELO_RANKINGS.md` is exempt: league refreshes
replace that whole snapshot several times a day by design.

The blame reads no further back than it judges: it stops at the first commit
more than a day older than the week, and in a clone without file contents (the
workflow's) the versions inside that span are fetched in one request before it
starts. Without both, one deleted old line in a much-changed file cost a
request to the server for every version the file ever had — up to 23 minutes
of a check every merge waits for. `young_victims` has the measurement.

    ./tools/overwrite_guard.py --base <base-ref> --head <sha> [--body-file F]

`--base` is a *ref*, not one end of a two-dot range: the tool takes
`merge-base(base, head)` itself. A local `--base origin/main` therefore judges
the branch's own deletions instead of every line `main` has gained since the
branch was cut — run two-dot, this told #2328's author their pull request was
"deleting 2036 lines from #2335", a pull request it had never touched. The
workflow already passes the merge base, and the merge base of a merge base and
the head is itself, so CI is unchanged.

Exit 0 = clean or acknowledged. Exit 1 = unacknowledged young deletions, with
one `::error` line per victim naming the exact acknowledgment to add. Exit 2 =
the base is not an ancestor of the head, so there is no honest verdict to give
and the tool says so rather than blaming the trunk's own commits on the branch.
"""

from __future__ import annotations

import argparse
import collections
import os
import re
import subprocess
import sys
import time
from pathlib import Path


KEEP_DAYS = 7
#: How far past the week the blame still reads, in seconds. Nothing older is
#: judged; the day is slack for a commit dated a little before its parent.
BLAME_SLACK = 86400
PER_VICTIM = 25
AGGREGATE = 50
MAX_RANGES_PER_FILE = 400
SNAPSHOT_PATHS = {"AI_PLAYER_ELO_RANKINGS.md"}

#: The escape hatch, spelled the way `tools/speed_ab.py` spells `paired-cost:
#: allow <reason>`: anchored to a line, case-insensitive, reason mandatory.
#: An optional list bullet is allowed because the ownership block this line
#: normally joins is a bulleted list. Arbitrary indentation is NOT allowed —
#: four leading spaces is a Markdown code block, and showing the marker is not
#: using it. (`speed_ab.py`'s copy permits leading whitespace; that is the one
#: deliberate difference between the two, and the reason is the indented-block
#: fixture in `test_overwrite_guard.py`.)
WAIVER_MARKER = "overwrite-guard: allow"
WAIVER = re.compile(
    r"^(?:[-*+][ \t]+)?overwrite-guard:[ \t]*allow\b[ \t]*(?P<reason>.*)$",
    re.MULTILINE | re.IGNORECASE,
)

#: Fenced code blocks, blanked before the waiver is looked for. Documenting
#: this guard means showing the waiver line, and the clearest way to show it is
#: a fence — including in the pull request that adds this very check.
FENCE = re.compile(r"^ {0,3}(```+|~~~+)")


def git(*args: str) -> str:
    # Deliberately NOT `tools/_common.git`: `.github/workflows/overwrite-guard.yml`
    # judges every PR with MAIN's copy of this file, exported alone into /tmp
    # (`git show origin/main:tools/overwrite_guard.py > /tmp/overwrite_guard.py`),
    # so a sibling import cannot resolve there. #2642 made it `_common.git` and
    # every PR in the fleet failed the required check with
    # `ModuleNotFoundError: No module named '_common'`. This file must stay
    # self-contained; `test_the_guard_runs_standalone_from_a_temp_dir` pins it.
    return subprocess.run(
        ["git", *args], capture_output=True, text=True, encoding="utf-8",
        errors="replace", check=False,
    ).stdout


def git_ok(*args: str) -> bool:
    """Whether a git query answers yes — for the plumbing that exits 0 or 1."""
    return subprocess.run(
        ["git", *args], capture_output=True, text=True, check=False,
    ).returncode == 0


def prose(body: str) -> str:
    """The body with fenced code blocks blanked out, line numbering preserved.

    An unterminated fence swallows the rest of the body, which fails towards
    *fewer* waivers — the safe direction for a gate whose whole defect was
    waiving too easily.
    """
    kept: list[str] = []
    fence: str | None = None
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


def waiver_reason(body: str) -> str | None:
    """The reason the body gives for waiving the whole check, or None.

    A bare `overwrite-guard: allow` is not a waiver. The marker is the part a
    reader greps for; the sentence after it is the part that makes the waiver a
    decision somebody can be answerable for rather than four words pasted in.
    """
    found = WAIVER.search(prose(body))
    if not found:
        return None
    return found.group("reason").strip() or None


def waiver_note(body: str) -> str | None:
    """Why a body that carries the marker did not waive the check.

    Silence is how the substring hole survived: the old matcher said nothing
    about the marker unless it had already waived. A body that mentions it and
    does not waive now hears which of the two reasons applies, so nobody has to
    discover the rule by watching a gate behave unexpectedly.
    """
    if WAIVER_MARKER.lower() not in body.lower():
        return None
    if WAIVER.search(prose(body)):
        return (f"the '{WAIVER_MARKER}' line carries no reason and so does not "
                f"waive; write '{WAIVER_MARKER} <why>'")
    return (f"the body mentions '{WAIVER_MARKER}' but not as a line of its own, "
            f"so it does not waive: indented, fenced, quoted or mid-sentence "
            f"text is discussion of the hatch, not a use of it")


def merge_base(base: str, head: str) -> str:
    """The fork point of `head` from `base` — what the branch itself changed.

    A two-dot `git diff origin/main HEAD` charges the branch with every line
    `main` has gained since the branch was cut. On this trunk that is not a
    corner case but the normal state after an hour: run that way, this tool
    told #2328 it was "deleting 2036 lines from #2335", a pull request it had
    never touched. A gate that cries wolf locally is a gate people stop running
    locally, and not running it locally is how the waiver hole lasted.

    `overwrite-guard.yml` already passes `merge-base(base.sha, head.sha)`, and
    the merge base of that commit and the head is itself, so CI is unaffected.
    """
    found = git("merge-base", base, head).strip()
    if re.fullmatch(r"[0-9a-f]{40}", found):
        return found
    print(f"warning: no merge base for '{base}' and '{head}'; falling back to "
          f"'{base}' exactly as given", file=sys.stderr)
    return base


def deleted_ranges(base: str, head: str) -> dict[str, list[tuple[int, int]]]:
    """Old-side line ranges the PR deletes, per file, renames followed.

    Rename detection stays ON: with it off, a renamed file reads as a total
    deletion of young lines and a plain workflow rename (482215ef5) would be
    the loudest overwrite of the week.
    """
    out = git("diff", "-U0", "-M", "--no-color", base, head)
    ranges: dict[str, list[tuple[int, int]]] = collections.defaultdict(list)
    current = None
    for line in out.splitlines():
        if line.startswith("--- "):
            name = line[4:]
            current = None if name == "/dev/null" else name[2:] if name.startswith("a/") else name
        elif line.startswith("@@ ") and current:
            m = re.match(r"@@ -(\d+)(?:,(\d+))? \+", line)
            if not m:
                continue
            start = int(m.group(1))
            count = int(m.group(2)) if m.group(2) is not None else 1
            if count > 0:
                ranges[current].append((start, start + count - 1))
    return ranges


def promisor_remotes() -> list[str]:
    """The remotes a clone without file contents fetches them from, if any."""
    # git has written `remote.<name>.promisor` since 2.24 and
    # `extensions.partialclone` before it; a whole clone has neither. A clone
    # may have several, and git asks each in turn, so this does too.
    names = []
    for row in git("config", "--get-regexp", r"^remote\..*\.promisor$").splitlines():
        m = re.match(r"^remote\.(.+)\.promisor\s+true$", row.strip(), re.IGNORECASE)
        if m:
            names.append(m.group(1))
    older = git("config", "--get", "extensions.partialclone").strip()
    if older and older not in names:
        names.append(older)
    return names


def missing_here(names: set[str]) -> list[str]:
    """Which of these objects the clone does not hold, without fetching any."""
    # Without the variable (git 2.45 on), asking is itself a fetch of each.
    out = subprocess.run(
        ["git", "cat-file", "--batch-check=%(objectname)"],
        input="".join(f"{name}\n" for name in sorted(names)),
        env={**os.environ, "GIT_NO_LAZY_FETCH": "1"},
        capture_output=True, text=True, encoding="utf-8", errors="replace",
        check=False,
    ).stdout
    return [row.split()[0] for row in out.splitlines() if row.endswith(" missing")]


def fetch_the_versions_blame_will_read(base: str, paths: list[str], oldest: int) -> int:
    """In a clone without file contents, fetch a blame's worth in one request.

    The workflow's clone has every commit and no file contents
    (`filter: blob:none`), and `git blame` then asks the server for each
    version of a file as it reaches it, one request a version: 110 versions
    of `src/ai/advanced.rs` in a week were 63 of the 74 seconds the bounded
    blame took on #7421, and 2 seconds once they came together. The versions
    are known before the blame starts: every commit since `oldest` that
    changed the file names the content before and after it, and reading that
    takes only the commits and trees the clone already has. Whichever of
    those are missing are asked for together. Returns how many were.

    This only saves time. If it fails, or misses a version (a file renamed
    inside the week is followed by the blame and not by this), or the clone
    is a whole one, the blame reads what it needs as it always did.
    """
    remotes = promisor_remotes()
    if not remotes or not paths:
        return 0
    wanted: set[str] = set()
    for row in git("ls-tree", "-r", base, "--", *paths).splitlines():
        m = re.match(r"^\d+ blob ([0-9a-f]{40,64})\t", row)
        if m:
            wanted.add(m.group(1))
    log = git("log", f"--max-age={oldest}", "--format=", "--raw", "--no-abbrev",
              "--no-renames", base, "--", *paths)
    for row in log.splitlines():
        m = re.match(r"^:\d+ \d+ ([0-9a-f]{40,64}) ([0-9a-f]{40,64}) ", row)
        if m:
            wanted.update(name for name in m.groups() if name.strip("0"))
    missing = missing_here(wanted) if wanted else []
    asked = len(missing)
    for remote in remotes:
        if not missing:
            break
        # What git runs for one missing object, given all of them.
        subprocess.run(
            ["git", "-c", "fetch.negotiationAlgorithm=noop", "fetch", remote,
             "--no-tags", "--no-write-fetch-head", "--recurse-submodules=no",
             "--filter=blob:none", "--stdin"],
            # fetch --stdin reads LF-delimited refspecs. Windows text pipes
            # add a CR that git takes for part of each object name.
            input="".join(f"{name}\n" for name in missing).encode("ascii"),
            capture_output=True,
            check=False,
        )
        missing = missing_here(set(missing))
    return asked - len(missing)


def edge_of_history() -> frozenset[str]:
    """The commits at which this clone's history is cut: a shallow clone's.

    ★ A LINE BLAMED ON ONE OF THESE WAS WRITTEN BY IT OR BY ANYTHING BEFORE
    IT, AND NOBODY HERE CAN TELL WHICH. Blame gives a line to the last commit
    it can see, so in a clone cut at a commit from this week every older line
    of every file reads as written this week, by that commit. On 2026-12-14 a
    clone engineers share had been cut at a commit of the day before (a
    fetch with `--depth` of a commit already on `main` does that to a whole
    clone, without a word): the guard, run there on the last 150 merged pull
    requests, refused 41 of them for "deleting" hundreds of recent lines of
    that one commit, which had written none of them. With the cut removed it
    took all 150.

    The check's own clone is never shallow (`fetch-depth: 0`), so this is
    empty there and nothing about the check changes. It is for the guard run
    where engineers run it, which `civvis_collab.py ship` now does before it
    marks a pull request ready.
    """
    path = git("rev-parse", "--git-path", "shallow").strip()
    if not path:
        return frozenset()
    try:
        return frozenset(Path(path).read_text(encoding="utf-8").split())
    except OSError:
        return frozenset()


def young_victims(base: str, head: str, now: float) -> dict[str, int]:
    """Deleted-young-line counts keyed by the commit that wrote those lines.

    ★ The blame stops where the judgement does. Only lines written in the
    last `KEEP_DAYS` count, and a blame with no limit walks each deleted
    line back to the commit that wrote it, however old: for a file changed
    1,778 times that is up to 1,778 versions to read to learn that a line
    is "older than a week". In the workflow's clone each version is a request
    to the server, and that was the whole of the check's slow runs: 30 of
    350 took over a minute on 2026-12-13, up to 23 minutes, on a check
    every merge waits for. `--max-age` ends the walk at the first commit
    older than the limit, which takes the blame for whatever is left; it is
    older than the cutoff, so those lines are not counted, as they were not
    before. Lines written since are blamed on exactly the commits they
    always were.
    """
    victims: collections.Counter[str] = collections.Counter()
    edge = edge_of_history()
    unknown = 0
    cutoff = now - KEEP_DAYS * 86400
    oldest = int(cutoff) - BLAME_SLACK
    deleted = {path: ranges for path, ranges in deleted_ranges(base, head).items()
               if path not in SNAPSHOT_PATHS}
    try:
        fetch_the_versions_blame_will_read(base, sorted(deleted), oldest)
    except Exception as error:  # noqa: BLE001 — see below
        # Every pull request waits for this verdict and the fetch only makes
        # it sooner, so nothing that goes wrong in it may cost the verdict.
        print(f"note: the versions were not fetched together ({error}); "
              f"the blame fetches them as it goes", file=sys.stderr)
    for path, ranges in deleted.items():
        args = ["blame", "--line-porcelain", f"--max-age={oldest}", base]
        for start, end in ranges[:MAX_RANGES_PER_FILE]:
            args += ["-L", f"{start},{end}"]
        args += ["--", path]
        blame = git(*args)
        if not blame:
            continue  # binary, unreadable, or path absent at base
        origin = None
        for row in blame.splitlines():
            m = re.match(r"^([0-9a-f]{40}) \d+ \d+", row)
            if m:
                origin = m.group(1)
            elif row.startswith("committer-time ") and origin:
                if int(row.split()[1]) >= cutoff:
                    if origin in edge:
                        unknown += 1
                    else:
                        victims[origin] += 1
    if unknown:
        print(
            f"note: {unknown} deleted lines end where this clone's history is cut "
            f"(a shallow clone): how old they are cannot be known here, and they are "
            f"not counted. The check on the pull request reads the whole history.",
            file=sys.stderr,
        )
    return dict(victims)


def acknowledged(body: str, sha: str, subject: str) -> bool:
    """A victim is acknowledged by its PR number or its commit sha prefix.

    Deliberately matched anywhere in the body, unlike the waiver: naming the
    work you are replacing is a positive act, and `Supersedes:`, `Coordinated
    with:` and a sentence of prose are all honest ways to do it. The number
    does need a boundary, though — without one, victim #1 counted any mention
    of #1109 as its own acknowledgement.
    """
    if sha[:7] in body:
        return True
    m = re.search(r"\(#(\d+)\)\s*$", subject)
    return bool(m) and bool(re.search(rf"#{m.group(1)}\b", body))


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base", default="origin/main",
                        help="base ref; the tool takes merge-base(base, head), "
                             "so a moving branch tip is safe here")
    parser.add_argument("--head", default="HEAD", help="PR head sha")
    parser.add_argument("--body-file", help="file holding the PR body")
    parser.add_argument("--now", type=float, default=None,
                        help="override the clock (tests)")
    args = parser.parse_args(argv)

    body = ""
    if args.body_file and os.path.exists(args.body_file):
        with open(args.body_file, encoding="utf-8", errors="replace") as handle:
            body = handle.read()
    reason = waiver_reason(body)
    if reason:
        print(f"waived: '{WAIVER_MARKER}' — {reason}")
        return 0
    note = waiver_note(body)
    if note:
        print(f"note: {note}", file=sys.stderr)

    # Say which commit the verdict is against, every run, and then check that
    # it is one this tool can honestly judge from. #2328's docstring already
    # read `--base <merge-base>` and was correct, and its author still passed
    # `origin/main` and was told they were deleting 2036 lines from #2335. A
    # usage line that was already right did not prevent the mistake; deriving
    # the merge base does, and refusing a base the head does not descend from
    # is what turns that from a claim into a check.
    base = merge_base(args.base, args.head)
    print(f"base: {args.base} → {base[:9]}"
          + ("" if base == args.base else " (merge base)"))
    if not git_ok("merge-base", "--is-ancestor", base, args.head):
        print(
            f"::error title=overwrite-guard::'{args.base}' resolved to {base[:9]}, "
            f"which is not an ancestor of {args.head}. Every line the two "
            f"histories do not share would be blamed on this branch, so there "
            f"is no verdict to give. Pass a base the head descends from.",
        )
        return 2
    victims = young_victims(base, args.head, args.now or time.time())
    if not victims:
        print("no young deletions; nothing to acknowledge")
        return 0

    unacknowledged = []
    for sha, count in sorted(victims.items(), key=lambda kv: -kv[1]):
        subject = git("log", "-1", "--format=%s", sha).strip()
        if acknowledged(body, sha, subject):
            print(f"    ok   -{count:<5} {sha[:9]} {subject[:70]} (acknowledged)")
        else:
            unacknowledged.append((sha, count, subject))

    flagged = [v for v in unacknowledged if v[1] >= PER_VICTIM]
    total = sum(count for _, count, _ in unacknowledged)
    if not flagged and total < AGGREGATE:
        for sha, count, subject in unacknowledged:
            print(f"    ok   -{count:<5} {sha[:9]} {subject[:70]} (below threshold)")
        return 0

    reportable = flagged or unacknowledged
    print(
        f"\nThis PR deletes {total} lines merged to main within the last "
        f"{KEEP_DAYS} days without saying so.",
        file=sys.stderr,
    )
    for sha, count, subject in reportable:
        m = re.search(r"\(#(\d+)\)\s*$", subject)
        name = f"#{m.group(1)}" if m else sha[:9]
        print(
            f"::error title=overwrite-guard::deletes {count} recent lines from "
            f"{name} ({subject[:80]}). If replacing that work is intended, add "
            f"'Supersedes: {name}' to the PR body; otherwise rebuild on top of it.",
        )
    return 1


if __name__ == "__main__":
    # A Windows pipe may not encode the arrow or a commit subject. An
    # encoding error exits with 1, which ship reads as an overwrite refusal.
    sys.stdout.reconfigure(errors="backslashreplace")
    sys.exit(main())
