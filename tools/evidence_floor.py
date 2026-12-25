#!/usr/bin/env python3
"""Hold a reselection of the default genome to what the evidence can show.

`genes.py write --reselect-deployment-defaults --evidence-floor` runs it, and
the batch scheduler publishes with that. Seven publications of 2026-12-21 and
12-22 were held to these tests outside the repository. Replayed over them, and
with five genes set aside that were pinned there by hand, this turned on the
same genes and kept up to four fewer.

One publication keeps over `SHIPPED_SHARE` of the genome that ships today. Until
the evening of 12-22 it kept that much of the genome its batch had *played*,
which for a batch published days late held harmful genes on and could turn on
genes that nothing had resolved.

⭐ The tests read the newest `WINDOW_GAMES` games, by when they were played, not
the three batches the ranking shows. A gene's effect hardly moves: over 140
reports, two batches three days apart agree at 0.90 on its true win effect and
at 0.94 on its score share. Trained on the reports before a cut and scored on
the six after it (17 cuts), 20 reports find a third more win effect than three
do, and are right as often about what they turn on and off.
"""

from __future__ import annotations

import json
import math
import re
from collections.abc import Callable, Iterable, Iterator
from pathlib import Path

Z_BAR = 2.0
WINDOW_GAMES = 200_000
WINDOW_REPORTS = 3
CHARGE_PP_PER_PCT = 0.25
RIP_COST_PCT = 1.0
RIP_LIMIT = 2
NORTH_STAR_MASK = "diplomatic+religious"
NORTH_STAR_OFF_Z = -3.0
NORTH_STAR_LIMIT = 2
SHIPPED_SHARE = 0.9
#: How every note of this rule begins, so a reader of the ledger can tell a
#: selection it decided from one an operator retained by hand.
NOTE_HEAD = "Evidence-floor reselection"
#: A gene's effect on score share is read ten times as reliably as its effect on
#: wins, and a point of share goes with three points of win; but a gene can buy
#: science with score, so the win effect lies about 0.2 points either side of
#: what the share says, however many games are read. With that error counted the
#: share decides most while a gene is new and little once it has many games.
WIN_PER_SHARE = 3.0
SHARE_GAP_PP = 0.2
#: How far one batch's errors in the two effects move together.
ERROR_CORRELATION = 0.4
#: What the note says of the reading.
NOTE_READING = "z read from win and score share together"
#: And of the guard: a ledger without it was decided by an earlier form of this
#: rule, which this one cannot re-derive.
NOTE_FORM = (f"over {SHIPPED_SHARE:.0%} of the genome that shipped before stays on, and a gene that only the "
             "live game acts on (tools/live_only_genes.json) stays as it ships")
#: ⭐ A TARGET MIX THAT IS READ WITH THE ONE BEFORE IT. A batch dealt another mix
#: starts a fresh epoch, and every gene's evidence with it, because a gene is
#: read over the plans its seats play. ProdMaxxer's plan joined the seven others
#: on 2026-12-24 and they stay one epoch, because it moves no reading: with the
#: seats of batch 20261224T150535Z-b9f9 that happened to play it (1,092 of
#: 42,012) weighted up to the one in eight it is dealt now, the win effects of
#: 828 genes moved by 0.61 of a batch's standard error, and by 0.62 with as many
#: seats picked at random. None of the 60 genes past two standard errors changed
#: sign. A mix not named here is an epoch of its own.
SAME_EPOCH_MIXES = {
    "civvis,science,culture,religion,diplomatic,domination,score,production":
        "civvis,science,culture,religion,diplomatic,domination,score",
}
#: A batch report's name carries when the batch started.
BATCH_START = re.compile(r"-(\d{8}T\d{6}Z)-[0-9a-f]{4}\.json$")


def contract_of(profile: dict) -> tuple:
    """The player and visibility contract a profile was played under. Batches
    are read together only when these three legs agree."""
    mix = profile.get("target_mix", "")
    return (profile.get("player_contract", ""), SAME_EPOCH_MIXES.get(mix, mix),
            profile.get("native_competitions", False))


def pooled(readings: list[tuple[float, float]]) -> tuple[float, float] | None:
    """The inverse-variance mean of `(effect, standard error)` readings."""
    kept = [(effect, 1.0 / (se * se)) for effect, se in readings if se and se > 0]
    weight = sum(w for _, w in kept)
    if not weight:
        return None
    return sum(effect * w for effect, w in kept) / weight, math.sqrt(1.0 / weight)


def published_reports(folder: Path, like: dict, absent: Iterable[Path] = (),
                      bring: Callable[[], None] | None = None) -> Iterator[dict]:
    """The continuous batches in `folder` played under the contract of `like`,
    the newest played first, each read only when it is asked for.

    `absent` are the ones a sparse checkout left out, which `bring` puts there
    (`tools/checkout_reports.py`): when the turn of one comes it is brought and
    read, because a window that passed over it would be another window. The
    caller hands them in, and this imports nothing for it: the site's builders
    load this file by its path, with `tools/` on no path."""
    def contract(report: dict) -> tuple:
        return contract_of(report.get("profile") or {})

    dated = [(found.group(1), path) for path in {*folder.glob("*.json"), *absent}
             if (found := BATCH_START.search(path.name))]
    for _, path in sorted(dated, reverse=True):
        if bring is not None and not path.exists():
            bring()
        report = json.loads(path.read_text(encoding="utf-8"))
        if contract(report) == contract(like):
            yield report


def window_of(reports: Iterable[dict]) -> list[dict]:
    """The newest reports (newest first) that together hold `WINDOW_GAMES`,
    never fewer than `WINDOW_REPORTS` of them when that many exist."""
    kept, games = [], 0
    for report in reports:
        if len(kept) >= WINDOW_REPORTS and games >= WINDOW_GAMES:
            break
        kept.append(report)
        games += int(report["games"])
    return kept


def readings(window: list[dict], effect: str, error: str, mask: str | None = None
             ) -> dict[str, tuple[float, float]]:
    """Every gene's pooled reading over the window, over one mask's games."""
    found: dict[str, list[tuple[float, float]]] = {}
    for report in window:
        genes = (report["genes"] if mask is None
                 else (report.get("genes_by_mask") or {}).get(mask, {}).get("genes") or [])
        for row in genes:
            if row.get(effect) is not None and row.get(error):
                found.setdefault(row["tag"], []).append((row[effect], row[error]))
    pools = {tag: pooled(rows) for tag, rows in found.items()}
    return {tag: pool for tag, pool in pools.items() if pool is not None}


def together(win: tuple[float, float], share: tuple[float, float]) -> tuple[float, float]:
    """The win effect that the win and score-share readings show together, each
    weighted by how well it resolves one, and its standard error."""
    scaled = WIN_PER_SHARE * share[1]
    a, b = win[1] ** 2, scaled ** 2 + SHARE_GAP_PP ** 2
    both = ERROR_CORRELATION * win[1] * scaled
    weight = min(1.0, max(0.0, (a - both) / (a + b - 2.0 * both)))
    return ((1.0 - weight) * win[0] + weight * WIN_PER_SHARE * share[0],
            math.sqrt((1.0 - weight) ** 2 * a + weight ** 2 * b + 2.0 * weight * (1.0 - weight) * both))


def decide(prior: set[str], proposed: set[str], reports: Iterable[dict], families: list[list[str]],
           held_off: frozenset[str] = frozenset(), live_only: frozenset[str] = frozenset()
           ) -> tuple[set[str], dict]:
    """The genome to publish, and what each test decided.

    `prior` ships today, `proposed` is the latest-three selection, `reports`
    are the published batches, the newest played first. `live_only` are the
    genes no simulated game reads (`tools/live_only_genes.py`): whatever a
    batch says of one is chance, so no test here moves it.
    """
    proposed = (proposed - live_only | prior & live_only) - held_off
    window = window_of(reports)
    win = readings(window, "win_delta_pp", "win_se_pp")
    share = readings(window, "share_delta_pp", "share_se_pp")
    cost = readings(window, "compute_cost_pct", "compute_cost_se_pct")
    star = readings(window, "win_delta_pp", "win_se_pp", NORTH_STAR_MASK)
    charged = {tag for tag, (pct, se) in cost.items() if pct / se >= Z_BAR}

    def reading(tag: str) -> tuple[float, float]:
        effect, se = together(win[tag], share[tag]) if tag in share else win[tag]
        return effect - (CHARGE_PP_PER_PCT * cost[tag][0] if tag in charged else 0.0), se

    def z(tag: str) -> float | None:
        if tag not in win:
            return None
        effect, se = reading(tag)
        return effect / se

    def star_z(tag: str) -> float | None:
        return star[tag][0] / star[tag][1] if tag in star else None

    def clears(tag: str) -> bool:
        return z(tag) is not None and z(tag) >= Z_BAR

    family = {tag: members for members in families for tag in members}

    def outdone(tag: str) -> bool:
        """A sibling that ships also clears, and `tag` is not resolved better."""
        effect, se = reading(tag)
        return any(clears(sibling) and effect - reading(sibling)[0] < Z_BAR * math.hypot(se, reading(sibling)[1])
                   for sibling in set(family.get(tag, ())) & prior)

    arrivals, held_star = set(), set()
    for tag in proposed - prior:
        if clears(tag) and not outdone(tag):
            (held_star if (star_z(tag) or 0.0) <= -Z_BAR else arrivals).add(tag)
    leaving, kept, kept_star = set(), set(), set()
    for tag in prior - proposed:
        swapped = any(sibling in arrivals for sibling in family.get(tag, ()))
        if swapped:
            leaving.add(tag)
        elif z(tag) is not None and z(tag) <= -Z_BAR:
            (kept_star if (star_z(tag) or 0.0) >= Z_BAR else leaving).add(tag)
        else:
            kept.add(tag)
    # A family ships one version: an arrival takes the place of whichever
    # version is on, proposed to leave or not.
    for tag in arrivals:
        leaving.update((set(family.get(tag, ())) - {tag}) & prior)
    ripped = sorted((tag for tag in prior - leaving
                     if tag in charged - live_only and cost[tag][0] >= RIP_COST_PCT
                     and z(tag) is not None and z(tag) <= -Z_BAR), key=z)[:RIP_LIMIT]
    leaving.update(ripped)
    star_off = sorted((tag for tag in prior - leaving
                       if tag not in live_only
                       and (star_z(tag) or 0.0) <= NORTH_STAR_OFF_Z and not clears(tag)),
                      key=star_z)[:NORTH_STAR_LIMIT]
    leaving.update(star_off)
    genome = (prior | arrivals) - leaving

    guarded = []
    need = math.floor(SHIPPED_SHARE * len(prior)) + 1 - len(prior & genome)
    # The best reading first, and never a second version of a family that
    # already ships one.
    for tag in sorted(prior - genome - held_off, key=lambda t: (-(z(t) if z(t) is not None else -9.0), t)):
        if len(guarded) >= need:
            break
        if set(family.get(tag, ())) & genome:
            continue
        guarded.append(tag)
        genome.add(tag)
    return genome, {
        "window": window, "z": z, "charged": charged, "proposed_on": len(proposed - prior),
        "proposed_off": len(prior - proposed), "on": sorted(genome - prior),
        "off": sorted(prior - genome), "kept": sorted(kept & genome), "ripped": ripped,
        "held_star": sorted(held_star), "kept_star": sorted(kept_star), "star_off": star_off,
        "guarded": sorted(guarded),
    }


def note(why: dict) -> str:
    """What the ledger records beside the genome (`retained_selection_note`)."""
    z, window = why["z"], why["window"]

    def named(tags: list[str]) -> str:
        return ", ".join(tag if z(tag) is None else f"{tag} (z {z(tag):+.2f})" for tag in tags) or "none"

    text = (
        f"{NOTE_HEAD} (operator 2026-11-13: include beneficial genes, exclude harmful ones, "
        f"no drastic changes): the recorded +3 latest-three reselection proposed "
        f"+{why['proposed_on']}/-{why['proposed_off']}; over the newest {len(window)} reports "
        f"({sum(int(report['games']) for report in window):,} games) this publication turns on only flips with "
        f"window win z >= {Z_BAR:g} ({len(why['on'])} on; {NOTE_READING}), and turns off only flips with z <= -{Z_BAR:g} or a "
        f"family swap to a sibling at z >= {Z_BAR:g} ({len(why['off'])} off). "
        f"On: {named(why['on'])}. Off: {named(why['off'])}. "
        f"Compute charge (operator 2026-11-22): a gene whose window compute cost is resolved at z >= {Z_BAR:g} is "
        f"charged {CHARGE_PP_PER_PCT:g} pp of win per 1% of compute per seat before those tests "
        f"({len(why['charged'])} genes charged), and an incumbent costing at least {RIP_COST_PCT:g}% per seat whose "
        f"charged z is <= -{Z_BAR:g} is ripped out, at most {RIP_LIMIT} a publication ({len(why['ripped'])} this "
        f"time). North-star guard (operator 2026-12-11, the live Lv 8 kind: {NORTH_STAR_MASK} closed): "
        f"{len(why['held_star'])} ON held for reading harmful there (z <= -{Z_BAR:g}), {len(why['kept_star'])} "
        f"incumbent kept for reading helpful there (z >= {Z_BAR:g}), {len(why['star_off'])} incumbent turned off "
        f"for reading harmful there beyond doubt (z <= {NORTH_STAR_OFF_Z:g}) while not helpful over every mask "
        f"(at most {NORTH_STAR_LIMIT} a publication). No drastic change: {NOTE_FORM}.")
    if why["guarded"]:
        text += (f" That kept {len(why['guarded'])} gene(s) on this time ({', '.join(why['guarded'])}); "
                 "the next publication decides them.")
    return text
