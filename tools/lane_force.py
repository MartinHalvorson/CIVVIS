#!/usr/bin/env python3
"""Genes a seat plays because of its assigned victory lane (`deploy/lane-force-on/<lane>.txt`).

Every lane plays one forced list, the one the game supervisor resolves
(`tools/ops/civvis-game-supervisor.sh`, `resolve_forced_arm`: `CIVVIS_WITH`,
`CIVVIS_WITH_FILE`, the host's `~/.civvis-live-force-on`, else the tree's
`deploy/live-force-on.txt`). On 2026-11-28 a host-side cut of that list took
the campus, research and space-race genes off the Science seat, and nothing in
the repository could put them back: work done for one lane could not reach a
live game. A lane file is the repository's list for one lane. Its tags are
ADDED to the run's own `--with` list for a seat whose assigned lane
(`civ6_play.py --civvis-victory`, a hotseat agent's lane) is the file's name;
the host's list is never replaced. A second lane is a second file
(`culture.txt`), with no code change.

Readers: `civ6_play.py` (every ladder game: `civ6_civvis_climb.py` and
`civ6_capture_free_loop.py` both launch it, and it builds the decider's
command line, the mod's keys and the run summary), `civ6_hotseat.py
--genome live` (per seat), `live_status.py` (the gene section) and
`codemap.py --gene`.

The file: one tag a line, `#` to the end of a line a note, blank lines
ignored (the format of `deploy/hotseat-force-on.txt`).

At launch (`additions`, then `armed`), a lane tag is NOT added when the run
already forces it, when the run's `--without` names it (the host's
`CIVVIS_WITHOUT` or the run's own: a withhold wins), when it is the run's
screen gene (the screen's coin wins), or when the run already plays another
version of its gene family, except a declared additive pair. An explicit
screen or withhold of either arm protects the additive pair's baseline.
The decider is then asked with the whole list on
an empty board (about 30 ms): a tag it does not know or cannot force is
dropped with a ⚠ line, never a refused launch. CI holds the shipped files to
the registry first (`tools/test_lane_force.py`), so that drop is a stale
binary's.

Off on a host without a code change: `CIVVIS_LANE_FORCE=0` (also `off`,
`false`, `no`) in the environment, or the same key in the host policy file
(`~/.civvis-verification-policy`, re-read at every game, so a long-lived
supervisor need not be restarted).
"""

from __future__ import annotations

import os
import re
import subprocess
import tempfile
from pathlib import Path

#: Where the lane files are in a checkout.
LANE_FORCE_DIR = Path(__file__).resolve().parent.parent / "deploy" / "lane-force-on"
#: The host switch, in the environment or the host policy file.
SWITCH = "CIVVIS_LANE_FORCE"
OFF_VALUES = ("0", "off", "false", "no")
#: The tag `civvis_orders` names when it refuses a `--with`
#: (`unknown --with treatment "x"`, `--with treatment "x" is not a ledger-held ...`).
REFUSED_TAG = re.compile(r'--with treatment "([^"]+)"')
#: The most tags one launch drops before it adds none.
MOST_REFUSED = 40
#: What `civvis_orders` says when every `--with` it is given already plays in
#: its deployment genome (`--with treatment(s) "x" already ship in ...`).
SHIPPED = "already ship in the deployment genome"
#: Additive science Embassy extension: v2 keeps v1's Domination path and adds
#: the Science path. A host can keep its v1 arm while only Science seats opt in.
ADDITIVE_LANE_PAIRS = {"embassy-finds-the-capital-2": "embassy-finds-the-capital"}


def lane_file(lane: str, directory: Path | None = None) -> Path:
    """The lane's file, whether or not it exists."""
    return (LANE_FORCE_DIR if directory is None else directory) / f"{lane}.txt"


def lane_files(directory: Path | None = None) -> dict[str, Path]:
    """Every lane file in `directory`, by lane, in name order."""
    directory = LANE_FORCE_DIR if directory is None else directory
    if not directory.is_dir():
        return {}
    return {path.stem: path for path in sorted(directory.glob("*.txt"))}


def parse(text: str) -> list[str]:
    """The tags of a lane file: one a line (a comma also separates), `#` to
    the end of a line a note, each tag once, in file order."""
    tags: list[str] = []
    for line in text.splitlines():
        for tag in line.split("#", 1)[0].replace(",", " ").split():
            if tag not in tags:
                tags.append(tag)
    return tags


def read(lane: str, directory: Path | None = None) -> list[str]:
    """The lane's tags; none when it has no file (or it cannot be read)."""
    try:
        return parse(lane_file(lane, directory).read_text(encoding="utf-8"))
    except OSError:
        return []


def switched_off(environ=None, policy: str | None = None) -> str | None:
    """Why lane genes are off on this host, or None while they are on.
    `policy` is the host policy file's value of `SWITCH` (the caller reads
    the file); the environment wins over it."""
    environ = os.environ if environ is None else environ
    value, source = (environ.get(SWITCH) or "").strip(), "the environment"
    if not value and policy:
        value, source = policy.strip(), "the host policy file"
    if value.lower() in OFF_VALUES and value:
        return f"{SWITCH}={value} in {source}"
    return None


def family(tag: str) -> str:
    """A gene's family name: `<base>` for a version tag `<base>-<n>`, n >= 2
    (`tools/genes.py`, `families_of`), else the tag itself."""
    base, _, version = tag.rpartition("-")
    return base if base and version.isdigit() and int(version) >= 2 else tag


def additions(tags: list[str], with_: list[str], without: list[str] = (),
              screen_gene: str | None = None) -> tuple[list[str], list[str]]:
    """The lane tags a run adds on top of its own `--with` list, and one note
    for each tag it leaves out for a reason a reader should see. A tag the run
    already forces is left out without a note: it plays either way.
    `screen_gene` is the run's `--screen-gene` word, several tags with commas."""
    added: list[str] = []
    notes: list[str] = []
    forced, withheld = set(with_), set(without)
    screened = {tag for tag in (screen_gene or "").split(",") if tag}
    families = {family(tag): tag for tag in with_}
    for tag in tags:
        if tag in forced or tag in added:
            continue
        if tag in withheld:
            notes.append(f"{tag}: the run's --without names it")
            continue
        if tag in screened:
            notes.append(f"{tag}: it is this run's screen gene")
            continue
        base = ADDITIVE_LANE_PAIRS.get(tag)
        if base is not None and (base in withheld or base in screened):
            notes.append(f"{tag}: the run screens or withholds its base arm {base}")
            continue
        other = families.get(family(tag))
        beside_base = other == base and base in forced and not any(
            forced_tag != base and family(forced_tag) == base for forced_tag in forced)
        if other is not None and not beside_base:
            notes.append(f"{tag}: the run already plays {other}")
            continue
        families[family(tag)] = tag
        added.append(tag)
    return added, notes


def live_genome(defaults: list[str], lane: str = "", deploy: Path | None = None) -> list[str]:
    """Every gene a live seat of this checkout plays: `defaults` (the deployment
    genome), then `deploy/live-force-on.txt`, then what `lane` adds. The defaults
    alone leave out about a fourth of it."""
    deploy = deploy or LANE_FORCE_DIR.parent
    forced = parse((deploy / "live-force-on.txt").read_text(encoding="utf-8"))
    own = additions(read(lane, deploy / "lane-force-on"), forced)[0] if lane else []
    return list(dict.fromkeys([*defaults, *forced, *own]))


def armed(binary: Path, with_: list[str], without: list[str], adds: list[str],
          run=None) -> tuple[list[str], list[str]]:
    """`adds` less what the decider at `binary` refuses beside the run's own
    list, and a note for each one dropped.

    `civvis_orders` checks every `--with` before it plays and exits 2 on a
    name it does not know or cannot force: a decision worker started with
    such a list dies at once and the game plays without CIVVIS. So it is
    asked first, on an empty board; a refusal naming a lane tag drops that
    tag and asks again. A refusal naming anything else is the run's own
    list's (the climb's preflight answers for that), and then no lane tag is
    added, so the run fails or plays exactly as it would without this file."""
    run = run or subprocess.run
    keep, notes = list(adds), []
    for _ in range(MOST_REFUSED):
        if not keep:
            return keep, notes
        with tempfile.TemporaryDirectory(prefix="civvis-lane-probe-") as probe:
            command = [str(binary), "--mirror", probe]
            for tag in [*with_, *keep]:
                command += ["--with", tag]
            for tag in without:
                command += ["--without", tag]
            try:
                # Never the caller's stdin: the empty board is all it is given.
                done = run(command, capture_output=True, text=True, timeout=60, check=False,
                           stdin=subprocess.DEVNULL)
            except (OSError, subprocess.SubprocessError) as error:
                return [], notes + [f"the decider could not be asked ({error}); no lane gene added"]
        if done.returncode == 0:
            return keep, notes
        said = (done.stderr or "").strip()
        if SHIPPED in said:
            return [], notes + ["every listed gene already ships in this decider's deployment "
                                "genome; no lane gene added"]
        named = REFUSED_TAG.search(said)
        if not named or named[1] not in keep:
            first = (said.splitlines() or ["no reason given"])[0][:200]
            return [], notes + [f"the decider refused the run's own list ({first}); "
                                "no lane gene added"]
        notes.append(f"{named[1]}: this decider does not know it or cannot force it")
        keep.remove(named[1])
    return [], notes + [f"more than {MOST_REFUSED} lane genes refused; no lane gene added"]


def shipped(binary: Path, tags: list[str], run=None) -> tuple[list[str], list[str]]:
    """The `tags` the decider at `binary` already plays from its deployment
    genome, and a note for each that could not be asked.

    A mod-key gene (one the agent reads, `civ6_play.MOD_KEY_GENES`) is on in a
    game when the run forces it or when the ledger ships it. `civvis_orders`
    refuses a `--with` list of shipped genes only, and `additions` and `armed`
    keep a shipped tag out of a lane's additions, so a shipped mod-key gene
    is never on the run's list, and the key read from that list stayed off:
    `culture-and-religion-race-the-congress` shipped in the ledger's genome
    and all 19 live Religious and 4 Culture seats of 2026-12-11/12 cast their
    Congress ballots with `congress_racer` false. Each tag is asked alone,
    on an empty board; the refusal naming the deployment genome is the
    answer, and any other result means not shipped."""
    run = run or subprocess.run
    found: list[str] = []
    for tag in tags:
        with tempfile.TemporaryDirectory(prefix="civvis-shipped-probe-") as probe:
            try:
                # Never the caller's stdin: the empty board is all it is given.
                done = run([str(binary), "--mirror", probe, "--with", tag], capture_output=True,
                           text=True, timeout=60, check=False, stdin=subprocess.DEVNULL)
            except (OSError, subprocess.SubprocessError) as error:
                return found, [f"the decider could not be asked ({error}); "
                               "no shipped mod gene read"]
        if done.returncode != 0 and SHIPPED in (done.stderr or ""):
            found.append(tag)
    return found, []


def describe(lane: str, path: Path, listed: int, added: list[str], notes: list[str],
             already: int = 0) -> list[str]:
    """The launch log's lines: one naming the file and the count (and how many
    of its tags the run's own list already forces), then one ⚠ line for each
    tag left out."""
    lines = [f"[lane-force] {lane} lane: {len(added)} of {listed} genes from {path} "
             f"armed on top of the run's list"
             + (f" ({already} already in it)" if already else "")
             + (f": {', '.join(added)}" if added else "")]
    lines += [f"[lane-force] ⚠ {note}" for note in notes]
    return lines
