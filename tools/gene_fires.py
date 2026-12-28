#!/usr/bin/env python3
"""A gene that cannot fire is not a null, and this is the CI ratchet that says so.

★★★★ THE SIGNATURE WAS ALREADY WRITTEN DOWN; NOTHING CHECKED FOR IT.

`docs/GENE_SCREEN.md` records it in a section of its own -- *"A Δ of exactly
zero is a gene that never fired, not a null"*. A retired host-only flag screened
**+0.0 [+0.0, +0.0]** on both axes over 204 pairs because its only code path
lived on a parallel unit planner no evaluator installed, so every pair's two
games ended identically. `treatment_flags.rs` carries the same warning from the
other direction: a repair gene whose enable is missing from
the bundle is off in BOTH arms, "the two arms play byte-identical games", and
*"three tags reached the tables before this line and burned 30 games saying
nothing"*. `competition-victory-points` is in the tables today and cannot fire
at all, because `native_competitions` ships off.

Four instruments already implement a fires-check for themselves -- `ai_eval`'s
"nothing differed" note, `battle_bench` and `doctrine_arena`'s `diverged`
counts, and `gene_census`, whose docstring states the principle: *does this gene
change anything at all -- which is far cheaper to establish than a win rate and
is a precondition for the win rate meaning anything*. What was missing is a
**gate**. Nothing stopped a tag reaching the three gene tables with no evidence
it fires, and nothing failed when a committed screen contained a zero-width row.
A gene in that state consumes screen games and returns nothing.

So: **every gene in the tables must be shown to have fired in at least one game,
or carry a waiver that says why it has not been.** `--max 0` is the CI ratchet,
in the shape `civvis_inert.py --max 0` already runs at.

WHAT COUNTS AS PROOF, and why it is read rather than asserted
-------------------------------------------------------------
The gate retains its historical acceptance of a screen JSON row with any
non-zero statistic. That rule alone does not establish activation when games
draw treatment independently: seed and seat variation can create a contrast
without a changed policy action. A matched action comparison is stronger.

`captured_native_action_pairs_v1` artifacts can instead name a hash-bound
archive and raw result members. The gate checks complete, successful queries,
a shared captured-input digest, identical observed genomes and command lines
except the named bit, and a changed proposed order. Journal text or a claimed
changed count cannot pass. This proves recorded proposal activation, not host
execution, a whole-game effect, or strength. Probes remain outside the ledger.

⚠ A gene priced by a MULTI-gene screen is proven too, but for a weaker reason:
its arms differ on other genes as well, so a non-zero contrast there is not
attributable. It is still evidence the tag reached an analysis with real
variance, and every such gene here also has non-zero variance in its own row.
The single-gene probe is what a NEW gene should bring.

WHAT A WAIVER IS FOR
--------------------
`tools/gene_fire_waivers.json`, in the shape of `tools/inert_waivers.json`: a
flat `{tag: reason}` map. Two kinds of entry live there and the reasons say
which -- a gene that predates this gate and has not been screened yet, and a
gene that genuinely cannot fire in the regime the screen plays. Unlike
`inert_waivers.json` the reason is enforced: it must be long enough to be a
reason. A waiver goes **stale** the moment its gene is proven or leaves the
tables, and a stale waiver fails the same ratchet -- so the list can only
shrink, and cannot quietly outlive what it was written for.

Usage:
    python3 tools/gene_fires.py                # report
    python3 tools/gene_fires.py --max 0        # CI ratchet
    python3 tools/gene_fires.py --json         # machine-readable
    python3 tools/gene_fires.py --prune-proven # delete waivers a screen proves
"""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import lzma
import re
import subprocess
import sys
import tarfile
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
import checkout_reports  # noqa: E402
import evidence_floor  # noqa: E402
import genes  # noqa: E402

REGISTRY = ROOT / genes.REGISTRY
SCREENS = ROOT / "docs" / "gene_screens"
WAIVERS = Path(__file__).resolve().parent / "gene_fire_waivers.json"
LEDGER = "docs/gene_ledger.json"

# Historical statistics accepted by the gate. With an independent treatment
# draw, variation here alone does not prove a changed policy action.
STATISTICS = ("win_delta_pp", "win_se_pp", "share_delta_pp", "share_se_pp",
              "adjusted_se_pp")

# Long enough to be a reason rather than a shrug. `test_ci_wiring.py` uses the
# same bar for `CANNOT_RUN_IN_CI`.
REASON_CHARACTERS = 40


#: The largest member `captured_action_pair_fired` will read of an archive.
MEMBER_LIMIT = 16 * 1024 * 1024


def archive_members(raw: bytes, names: list[str]) -> dict[str, bytes]:
    """The named members of a tar archive, from one reading of it.

    ★ EVERY ARCHIVE WAS DECOMPRESSED TWICE OR MORE, AND DECOMPRESSING THEM IS
    NEARLY ALL OF THIS TOOL'S TIME. The 241 archives committed on 2026-12-13
    are 58 MB on disk and 6.0 GB decompressed (one is 3.4 MB and 629 MB), and
    a screen wants a few small members of each. A compressed stream cannot
    be entered in the middle. `getmember` read to the end of the archive to
    list it; the first member asked for by name then lay behind that point,
    so the stream was rewound and decompressed again up to it, and again for
    any member named out of the archive's order. Profiled: 64 of the survey's
    71 seconds were in this, 45 of them inside the LZMA decoder.

    So the archive is walked once, front to back, and a member that was asked
    for is read when the walk reaches it, where no rewinding is needed. What
    is kept is what `getmember` would have returned: the last member of that
    name, since a later one in a tar file replaces an earlier one. A name
    that is missing raises `KeyError`, as `getmember` did; one whose last
    member is not a regular file, or is larger than `MEMBER_LIMIT`, raises
    `ValueError` and is never read.

    ⚠ Not `r|*`, the mode tarfile offers for exactly one pass. It passes over
    the members that are not wanted in Python, ten kilobytes at a time: 36
    CPU seconds for one 557 MB archive that this takes one second to read.
    """
    wanted = set(names)
    found: dict[str, bytes | None] = {}
    with tarfile.open(fileobj=io.BytesIO(raw), mode="r:*") as archive:
        for member in archive:
            if member.name not in wanted:
                continue
            readable = member.isfile() and member.size <= MEMBER_LIMIT
            found[member.name] = archive.extractfile(member).read() if readable else None
    members: dict[str, bytes] = {}
    for name in names:
        if name not in found:
            raise KeyError(f"filename {name!r} not found")
        content = found[name]
        if content is None:
            raise ValueError("paired-query controls do not match")
        members[name] = content
    return members


def captured_action_pair_fired(artifact: dict[str, Any]) -> bool:
    """Check recorded same-input proposals, never claim a host effect or win.

    The archive is hash-bound and read without extraction. Inspect the raw
    decider results rather than trusting a declared changed/fired boolean.
    Both observed genomes and arguments must vary only the named gene; mirror
    directory names may differ because each arm uses a disposable copy.
    """
    def require(condition):
        if not condition:
            raise ValueError("paired-query controls do not match")

    try:
        tag = artifact["tag"]
        require(isinstance(tag, str) and tag)
        spec = artifact["archive"]
        relative = Path(spec["path"])
        require(not relative.is_absolute() and ".." not in relative.parts)
        path = (ROOT / relative).resolve()
        require(path.is_relative_to(ROOT.resolve()))
        if not path.exists() and spec["path"] in checkout_reports.left_out(ROOT, *checkout_reports.EVIDENCE):
            checkout_reports.bring(ROOT, [spec["path"]])
        raw = path.read_bytes()
        require(hashlib.sha256(raw).hexdigest() == spec["sha256"])
        names = artifact["members"]
        require(isinstance(names, list) and names and len(names) == len(set(names)))
        changed = False
        for name, content in archive_members(raw, names).items():
            record = json.loads(content)
            require(record["complete"] is True and record["reads"])
            for read in record["reads"]:
                require(read["complete"] is True)
                require(re.fullmatch(r"[0-9a-f]{64}", read["sha256"]))
                require(type(read["bytes"]) is int and read["bytes"] > 0)
                arms = read["arms"]
                require(len(arms) == 2 and {a["arm"] for a in arms} == {"off", "on"})
                off, on = [next(a for a in arms if a["arm"] == arm) for arm in ("off", "on")]
                for arm in arms:
                    require(type(arm["exit"]) is int and arm["exit"] == 0)
                    require(isinstance(arm["payload"]["orders"], list))
                genomes = [dict(a["genome"]) for a in (off, on)]
                for field in ("treatments", "forced"):
                    before, after = [g.pop(field) for g in genomes]
                    require(isinstance(before, list) and isinstance(after, list))
                    require(all(isinstance(t, str) for t in before + after))
                    require(len(set(before)) == len(before) and len(set(after)) == len(after))
                    require(tag not in before and tag in after)
                    require(set(after) - {tag} == set(before))
                require(genomes[0] == genomes[1])

                def arguments(arm):
                    args = list(arm["argv"])
                    require(args and args.count("--mirror") == 1)
                    index = args.index("--mirror")
                    require(index + 1 < len(args))
                    args[index + 1] = "<same-captured-input>"
                    if arm["arm"] == "on":
                        matches = [i for i in range(len(args) - 1)
                                   if args[i:i + 2] == ["--with", tag]]
                        require(len(matches) == 1)
                        del args[matches[0]:matches[0] + 2]
                    return args

                require(arguments(off) == arguments(on))
                changed |= off["payload"]["orders"] != on["payload"]["orders"]
        return changed
    except (KeyError, TypeError, ValueError, OSError, EOFError, lzma.LZMAError,
            tarfile.TarError) as error:
        raise SystemExit(f"invalid captured action-pair evidence: {error}") from error


def gene_tables() -> dict[str, str]:
    """Every gene `gene_screen` can vary, tag -> the kind of registry row it is.

    ⚠ Discovered, never listed. This is `gene_screen::gene_table` in Python:
    every screenable row of the gene registry (`src/ai/advanced/genes.rs`). A
    gene added there reaches this gate without touching this file, which is
    the whole point -- a hand-written list here would be complete on the day
    it was written and silently shrink afterwards.
    """
    try:
        rows = genes.genes_from_text(REGISTRY.read_text(encoding="utf-8"))
    except (ValueError, IndexError) as error:
        raise SystemExit(f"{REGISTRY} yielded no registry rows; the scrape broke: {error}")
    return {row.tag: row.kind for row in rows if row.screenable}


def _screen_files() -> list[Path]:
    files = sorted(SCREENS.rglob("*.json"))
    if not files:
        raise SystemExit(
            f"{SCREENS} holds no screen JSON; the glob came up empty rather "
            "than finding a repository with no screens")
    return files


# What each screen file says, kept for the life of the process. The committed
# screens are 922 files and 465 MB of JSON (2026-12-13) and one reading of them
# took about fifteen seconds on a hosted runner; `tools/test_gene_fires.py`
# asks six times, which made it 86 seconds and the longest file in the tooling
# suite by a factor of three. Keyed by the file as it is on disk (inode, size,
# modification time), so a file that is rewritten is read again.
_READ: dict[str, tuple[tuple[int, int, int], list[tuple[bool, str]]]] = {}


def _screen_evidence(path: Path) -> list[tuple[bool, str]]:
    """What one screen file says: `(fired, tag)` for every row that says
    anything, in the file's order. `fired` False is a zero-width row."""
    stat = path.stat()
    version = (stat.st_ino, stat.st_size, stat.st_mtime_ns)
    known = _READ.get(str(path))
    if known is not None and known[0] == version:
        return known[1]
    try:
        screen = json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as broken:
        raise SystemExit(f"{path} is not readable JSON: {broken}") from broken
    found: list[tuple[bool, str]] = []
    if screen.get("kind") == "captured_native_action_pairs_v1":
        if captured_action_pair_fired(screen):
            found.append((True, screen["tag"]))
    else:
        for row in screen.get("genes", []):
            tag = row.get("tag")
            if not tag:
                continue
            present = [row[key] for key in STATISTICS if key in row]
            if not present:
                continue
            found.append((any(value for value in present), tag))
    _READ[str(path)] = (version, found)
    return found


def _likeliest_first(files: list[Path], wanted: set[str]) -> tuple[list[Path], list[Path]]:
    """The newest batch, then the probes of the genes asked for (a new gene
    brings one of its own name), then every other screen that is not a batch;
    and apart from those the older batches, from the newest back."""
    def begun(path: Path) -> str:
        found = evidence_floor.BATCH_START.search(path.name)
        return found.group(1) if found else ""

    batches = sorted((path for path in files if begun(path)), key=begun, reverse=True)
    others = sorted((path for path in files if not begun(path)), key=lambda path: path.stem not in wanted)
    return batches[:1] + others, batches[1:]


def _bring_the_rest() -> bool:
    """Check out the screens a sparse checkout left out. True when there were
    any, so that nothing is called unproven on a tree that is not all here."""
    if SCREENS != ROOT / "docs" / "gene_screens":
        return False
    missing = checkout_reports.left_out(ROOT)
    if missing:
        checkout_reports.bring(ROOT, missing)
    return bool(missing)


def firing_evidence(wanted: set[str] | None = None,
                    waived: frozenset[str] = frozenset()) -> tuple[dict[str, list[str]], list[tuple[str, str]]]:
    """(tag -> screens whose row for it is non-zero, [(screen, tag) zero-width]).

    A row missing every statistic is not evidence either way and is ignored;
    a row carrying them and reading exactly zero on all five is the never-fired
    signature and is reported.

    ★ WITH `wanted`, ONLY AS FAR AS IT TAKES. The ratchet asks whether each
    gene has fired once, and it read every screen of the repository for it: 902
    files and 1.2 GB on 2026-12-24, twice a pull request, when the newest batch
    alone proves all 830 genes. So the reading starts there and ends when every
    tag of `wanted` is proven. A tag nothing proves is only known after the
    last screen, those a sparse checkout left out included, so the verdict is
    the one a full reading gives.

    ★ A TAG OF `waived` IS ONE NOTHING PROVES, which is what its waiver says.
    Counted among `wanted`, the first two of them (#8688, #8908) sent every
    pull request back through all of it, 70 seconds a time. What can end a
    waiver is a screen that is new, so those are looked through, and only the
    ones that name the tag are read: the newest batch and every screen that is
    not a batch. An older batch was the newest once, and to publish one the
    scheduler runs `--prune-proven`, which reads them all.
    """
    fired: dict[str, list[str]] = {}
    flat: list[tuple[str, str]] = []
    done: set[Path] = set()

    def read(files: list[Path], wanted: set[str] | frozenset[str] | None = wanted) -> bool:
        for path in files:
            if wanted is not None and wanted <= fired.keys():
                return True
            done.add(path)
            name = str(path.relative_to(SCREENS))
            for moved, tag in _screen_evidence(path):
                if moved:
                    fired.setdefault(tag, []).append(name)
                else:
                    flat.append((name, tag))
        return wanted is not None and wanted <= fired.keys()

    files = _screen_files()
    if wanted is None:
        likeliest, older = files, []
    else:
        likeliest, older = _likeliest_first(files, wanted)
    if not read(likeliest + older) and _bring_the_rest():
        read(sorted(set(_screen_files()) - set(files), reverse=True))
    names = [tag.encode() for tag in waived]
    read([path for path in likeliest if names and path not in done
          and any(name in path.read_bytes() for name in names)], waived)
    return fired, flat


def waivers() -> dict[str, str]:
    if not WAIVERS.exists():
        return {}
    return json.loads(WAIVERS.read_text(encoding="utf-8"))["waivers"]


def survey(whole: bool = True) -> dict[str, Any]:
    """What the committed screens say of every gene. Without `whole` the same
    genes are unproven and the same waivers stale (`firing_evidence` says of
    which screens), read no further than that takes; `whole` is for the lists:
    every screen that proves a gene, every zero-width row. (A waiver for a tag
    that is not a gene is stale whatever the screens say, so no screen is read
    for it.)"""
    genes = gene_tables()
    waived = waivers()
    fired, flat = (firing_evidence() if whole else
                   firing_evidence(genes.keys() - waived.keys(), frozenset(genes.keys() & waived.keys())))

    unproven = sorted(tag for tag in genes if tag not in fired and tag not in waived)
    # A waiver outlives its reason two ways, and both are failures: the gene has
    # since been shown to fire, or it is not a gene any more.
    stale = sorted(
        (tag, "now proven by " + fired[tag][0] if tag in fired else "no longer a gene")
        for tag in waived if tag in fired or tag not in genes)
    thin = sorted(tag for tag, reason in waived.items()
                  if len(reason.strip()) <= REASON_CHARACTERS)
    return {
        "genes": len(genes),
        "proven": sorted(tag for tag in genes if tag in fired),
        "unproven": unproven,
        "waived": sorted(tag for tag in genes if tag in waived),
        "stale_waivers": stale,
        "reasonless_waivers": thin,
        "zero_width_rows": flat,
        "tables": genes,
        "evidence": {tag: fired[tag] for tag in genes if tag in fired},
    }


def prune_proven_waivers() -> list[str]:
    """Delete every waiver a committed screen row now proves; return the tags.

    ⚠ A batch publication is where most of them go stale at once: the
    2026-10-25 report was the first screen with rows for 223 waived genes,
    and the ratchet failed CI on "223 waivers have outlived their reason"
    after the scheduler's own checks had passed. Only the proven kind is
    deleted here; a waiver for a gene that left the tables is a different
    change's business. The file is rewritten in its own two-space layout.
    """
    found = survey()
    proven = [tag for tag, why in found["stale_waivers"] if why.startswith("now proven by")]
    if not proven:
        return []
    raw = WAIVERS.read_text(encoding="utf-8")
    data = json.loads(raw)
    data["waivers"] = {tag: reason for tag, reason in data["waivers"].items()
                       if tag not in proven}
    WAIVERS.write_text(json.dumps(data, indent=2, ensure_ascii=False)
                       + ("\n" if raw.endswith("\n") else ""), encoding="utf-8")
    return proven


def named(tags: list[str], most: int = 5) -> str:
    """The tags in a sentence, the first few of a long list."""
    return ", ".join(tags[:most]) + (f" and {len(tags) - most} more" if len(tags) > most else "")


def how_to_record(tags: list[str]) -> str:
    """The commands that make the record of each tag, ready to run."""
    makes = "\n".join(
        f"  target/ci/gene_screen --games 6 --jobs 6 --genes {tag} --start-seed 1 --out target/{tag}.jsonl\n"
        f"  target/ci/gene_screen --analyze target/{tag}.jsonl --json docs/gene_screens/fires/{tag}.json"
        for tag in tags)
    return ("make the record (ten seconds of games once this is built) and commit it:\n"
            f"  cargo build --profile ci --locked --features developer-tools --bin gene_screen\n{makes}\n"
            "A rule that these games cannot reach gets a reason in tools/gene_fire_waivers.json instead.")


def rules_without_record(repo: Path, base: str, bring: bool = False) -> list[str]:
    """The rules `HEAD` has and `base` does not, less those with a waiver and
    those a file brought since `base` shows changing a game.

    A rule that `base` does not have can only be proven by a file the branch
    brings, so those are all that is read, and only as committed: a record left
    out of the commit does not reach the gate. The exception is a rule that was
    here before and is back, whose old screens still count: the ledger or a
    probe of its name remembers it, and the whole ratchet judges it.

    Raises when it cannot tell. A record that a sparse checkout left out is one
    such case, unless `bring` lets it be fetched.
    """
    def git(*args: str) -> str:
        return subprocess.run(("git", "-C", str(repo), *args), capture_output=True,
                              text=True, encoding="utf-8", check=True).stdout

    def rules(revision: str) -> dict[str, bool]:
        return {row.tag: row.screenable
                for row in genes.genes_from_text(git("show", f"{revision}:{genes.REGISTRY}"))}

    def at_base(*paths: str) -> list[str]:
        return git("ls-tree", "-r", "--name-only", base, "--", *paths).splitlines()

    brought = git("diff", "--name-only", "--no-renames", "--diff-filter=d", base, "HEAD", "--",
                  str(genes.REGISTRY), "docs/gene_screens").splitlines()
    if str(genes.REGISTRY) not in brought:
        return []
    before = rules(base)
    lacking = {tag for tag, screenable in rules("HEAD").items() if screenable and tag not in before}
    lacking -= json.loads(git("show", "HEAD:tools/gene_fire_waivers.json"))["waivers"].keys()
    if lacking:
        ledger = git("show", f"{base}:{LEDGER}") if at_base(LEDGER) else ""
        lacking = {tag for tag in lacking if f'"{tag}"' not in ledger}
    if lacking:
        probes = at_base(*(f"docs/gene_screens/fires/{tag}.json" for tag in sorted(lacking)))
        lacking -= {Path(name).stem for name in probes}
    screens = [name for name in brought if name.endswith(".json")]
    if lacking and bring:
        checkout_reports.bring(repo, sorted(set(screens) & set(checkout_reports.left_out(repo))))
    for name in screens:
        if lacking:
            lacking -= {tag for moved, tag in _screen_evidence(repo / name) if moved}
    return sorted(lacking)


#: What `rules_without_record` raises when it cannot tell.
CANNOT_TELL = (OSError, ValueError, LookupError, AttributeError, TypeError, SystemExit,
               subprocess.SubprocessError)


def record_advice(repo: Path, trunk: str = "origin/main") -> str:
    """What this gate will say of the rules a branch adds, for the machine they
    are written on, and how to make what is missing; empty when it has nothing
    to say or cannot tell.

    ★ THE GATE'S RUST JOBS STOP AT ONCE FOR SUCH A PUSH (`added_since`, below),
    so its author learns nothing else from it. Of the 47 red runs two sessions
    had in the 2.3 hours to 2026-12-27 04:40Z, 40 were red here, hours after
    `AGENTS.md` had asked for the record first: a session at work does not read
    it again. It does read what its own push prints
    (`tools/civvis_push_guard.py`, a note).
    """
    try:
        base = subprocess.run(("git", "-C", str(repo), "merge-base", trunk, "HEAD"),
                              capture_output=True, text=True, encoding="utf-8", check=True).stdout.strip()
        lacking = rules_without_record(repo, base)
    except CANNOT_TELL:
        return ""
    if not lacking:
        return ""
    return (f"the gate will be red whatever else this push holds: no committed record shows that "
            f"{', '.join(lacking)} ever changes a game (`python3 tools/gene_fires.py --max 0`). "
            "Its Rust jobs stop there and compile and test nothing. Before the next push, "
            + how_to_record(lacking))


def added_since(repo: Path, base: str) -> int:
    """The same question at the start of the gate's Rust jobs
    (`.github/actions/rust-gate-scope`): 1 when a rule the pull request adds has
    no record and no waiver.

    ★ IT ONLY EVER STOPS WHAT THE WHOLE RATCHET REFUSES. On 2026-12-26 a push
    without the record took 15.7 of the gate's 89.1 runner-hours in six hours,
    to compile and test a change that could not merge (issue #10874). Where it
    cannot tell it lets the jobs run: `repository-ratchets` reads every screen
    and still has the verdict.
    """
    try:
        lacking = rules_without_record(repo, base, bring=True)
    except CANNOT_TELL as error:
        print(f"cannot tell here whether every new rule has its record ({type(error).__name__}: {error}); "
              "`repository-ratchets` will")
        return 0
    if not lacking:
        print("every rule this change adds has its record that it fires, or a waiver")
        return 0
    print(f"::error title=A new rule has no record that it fires::{named(lacking)}. "
          "Nothing was compiled or tested: this cannot merge without the record.")
    print(f"To put it right, {how_to_record(lacking[:5])}", file=sys.stderr)
    return 1


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--max", type=int, default=None,
                        help="fail when more than this many genes are unproven, "
                             "or any waiver has gone stale (CI runs --max 0)")
    parser.add_argument("--json", action="store_true",
                        help="write the survey as JSON instead of prose")
    parser.add_argument("--prune-proven", action="store_true",
                        help="delete the waivers a committed screen row now proves, then exit")
    parser.add_argument("--added-since", metavar="COMMIT",
                        help="judge only the rules HEAD has and COMMIT does not, by the files "
                             "brought since (the gate's Rust jobs begin with it), then exit")
    args = parser.parse_args()
    if args.added_since:
        return added_since(ROOT, args.added_since)
    if args.prune_proven:
        pruned = prune_proven_waivers()
        print(f"deleted {len(pruned)} waiver(s) a committed screen now proves"
              + (": " + ", ".join(pruned) if pruned else ""))
        return 0

    # The ratchet needs the verdicts and no list; the report wants them all.
    found = survey(whole=args.max is None or args.json)
    if args.json:
        print(json.dumps({key: value for key, value in found.items()
                          if key != "tables"}, indent=2, sort_keys=True))
    else:
        print(f"{found['genes']} genes in the tables, "
              f"{len(found['proven'])} shown to fire, "
              f"{len(found['waived'])} waived, "
              f"{len(found['unproven'])} with neither")
        for tag in found["unproven"]:
            print(f"  {tag:44} no screen row and no waiver")
        for tag, why in found["stale_waivers"]:
            print(f"  stale waiver {tag:38} {why}")
        for tag in found["reasonless_waivers"]:
            print(f"  waiver too short to be a reason: {tag}")
        if found["zero_width_rows"]:
            print(f"{len(found['zero_width_rows'])} zero-width screen rows "
                  "(a gene that never fired in that run, not a null):")
            for screen, tag in found["zero_width_rows"]:
                print(f"  {tag:44} {screen}")

    if args.max is None:
        return 0
    failed = 0
    if len(found["unproven"]) > args.max:
        # The rule by name and its commands filled in: until 2026-12-26 the
        # name stood in another part of the log.
        print(f"FAIL: {len(found['unproven'])} genes have no evidence they fire "
              f"and no waiver, which exceeds the ratchet of {args.max}: "
              f"{named(found['unproven'])}. To put it right, "
              + how_to_record(found["unproven"][:5]), file=sys.stderr)
        failed = 1
    if found["stale_waivers"]:
        print(f"FAIL: {len(found['stale_waivers'])} waivers have outlived their "
              "reason and must be deleted. `python3 tools/gene_fires.py "
              "--prune-proven` deletes the ones a committed screen now proves; "
              "one for a gene that left the tables is deleted by hand from "
              "tools/gene_fire_waivers.json.", file=sys.stderr)
        failed = 1
    if found["reasonless_waivers"]:
        print(f"FAIL: {len(found['reasonless_waivers'])} waivers give no reason "
              f"longer than {REASON_CHARACTERS} characters.", file=sys.stderr)
        failed = 1
    return failed


if __name__ == "__main__":
    raise SystemExit(main())
