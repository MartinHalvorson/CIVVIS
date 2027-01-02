# The live ladder as a screening instrument

> **Plain-English overview:** Fast simulator self-play catches most AI bugs,
> while real Civilization VI matches prove whether a new AI rule actually plays
> stronger against Firaxis AI and mods. This document explains how CIVVIS runs
> controlled A/B tests directly inside Civ VI (see live results on
> [Tournaments](https://civvis.ai/charts/tournaments/) and
> [ELO Rankings](https://civvis.ai/charts/elo-rankings/)). Just want to play
> against CIVVIS AI yourself in Single Player? Subscribe to
> [CIVVIS AI fix on Steam](https://steamcommunity.com/sharedfiles/filedetails/?id=3859997201)
> ([setup guide](https://civvis.ai/steam-mod-civvis-ai-fix/)) — normal Civ VI
> rules (no modded units or balance changes), 100% offline inside Civ VI (not an
> LLM), proven beating Lv 8 Deity with zero AI bonuses.

The fleet plays ten to twenty real Civilization VI games a day and, until
2026-09-01, not one of them was an arm of anything: every ledger row's
`withheld` list was empty, and the 59 rows carrying a `forced` bundle carried
one to twenty-two tags at once, rotated by hand between batches against a
moving code revision — a before/after, never an A/B. Meanwhile the native
gene screen (`docs/GENE_SCREEN.md`) prices 2,414 games a night, and its
transfer to the host has been measured negative
(`docs/AI_GAPS.md`, "Internal ratings are not external strength"). The live
seat is the only instrument that answers the question the project asks, and
it had no way to hold a control.

This page is that instrument: a screen names up to four genes; every game of
the ladder is dealt an on/off arm of each from its own run tag; the ledger
records the arms; and `live_screen.py read` gives each gene's effect with the
others, and the game's setup, held equal.

## What a screen is

- **Up to four genes per screen, one arm of each per game.**
  `deploy/live-screen-slot.txt` holds the versioned default: one line of
  registry tags with commas between them. A non-empty local
  `.civvis-live-screen-gene` file in the host's home directory (or the policy
  file's `CIVVIS_SCREEN_GENE=` line) overrides it for that host. The supervisor
  reads the slot at the no-game batch boundary, in the same order as the
  force-on file, and passes `--screen-gene <tag,tag>` to
  `civ6_civvis_climb.py`. Every game counts for every gene in it, so four
  genes learn four times as much from the same games.
- **Two genes that change the same decision do not share a game.** Their
  effects could not be told apart. `deploy/live-screen-rules.txt` names the
  decisions each gene changes; two genes share a game only when both are on
  that list with no decision in common and are not versions of one gene
  (`live_screen.deal`). The earlier one in the slot is dealt; the other is
  reported idle. One gene alone needs no entry. The list switches nothing on.
- **The arm is dealt by the tag.** `civ6_civvis_climb.screen_arm` hashes
  `<stem tag>|<gene>|<difficulty>|<lane>` (BLAKE2b) and reads the parity:
  `on` or `off`. The stem tag of `civvis-<stamp>-contN` is `civvis-<stamp>`,
  so every autosave continuation of a game inherits the game's arm by
  construction. The gene is in the hash, so each gene has a coin of its own.
  Nobody chooses; the ledger can re-derive every arm from the
  tag; both arms are interleaved through the same days, rungs and builds.
- **The arm equal to the gene's live default is unarmed.** The other is the
  gene's one flag: `--civvis-without <tag>` for a gene that ships on (every
  repair and every host-only adapter the ledger does not hold off, and every
  opt-in the ledger turns on), `--civvis-with <tag>` for one that ships off
  (a repair the ledger holds off, or an opt-in it does not turn on).
  `python3 tools/genes.py arm <tag>` prints the live default and the flag.
- **The summary records it.** `screen_arms` (`{"tag": "on"}`) names every gene
  dealt, `screen_idle` every gene in the slot that was not and why, and
  `screen_gene` / `screen_arm` the first gene alone, as before there were
  several. They sit beside `forced`/`withheld` on every summary, and
  `genome_treatments` carries what the decider PLAYED (`treatments`,
  `ledger_withheld`, `forced` from its `genome` line), which `why.log` never
  brought to the ledger branch before.

## Starting and stopping a screen

    python3 tools/live_screen.py check a-gene,b-gene                # try a slot
    printf 'a-gene,b-gene' > ~/.civvis-live-screen-gene             # start
    python3 tools/live_screen.py check                              # what it deals
    rm ~/.civvis-live-screen-gene                                   # stop

No newline is needed; a trailing one is stripped as the force-on file's is,
but any OTHER whitespace drops the screen for that batch. When neither
`CIVVIS_SCREEN_GENE` nor a non-empty local `.civvis-live-screen-gene` override
is present, the supervisor, `live_screen.py`, and `live_status.py` fall back to
`deploy/live-screen-slot.txt` (`screen_source=repo:deploy/live-screen-slot.txt`).
A tag that is also
in this batch's `--with`/`--without`, that the registry does not know, or that
has no live arm (a production gene) loses its place and the others are still
dealt. Unlike the force-on file, a bad screen never refuses the batch: an
undealt screen is exactly deployment, and a typo must not stop an unattended
ladder.

**An idle slot is loud.** On 2026-12-22 the slot named a gene that a pull
request had put on the force list the night before, and every game compared
nothing until somebody read the supervisor's log. `LIVE SCREEN SLOT IDLE` with
the gene and the reason now stands in the supervisor's log, the climb's
output, the first lines of `live_status.py`, and the summary, and
`live_screen.py check` exits 1. A pull request that arms a gene of
`deploy/live-screen-rules.txt` fails `tools/test_live_screen.py`.

The screen takes effect at the next batch boundary on each machine (the
supervisor reads the file once per batch, before build and launch). Because
`~/civvis-*.sh` home copies are what several launch paths actually invoke and
`tools/civvis_sync.sh` only reports drift, a supervisor that predates this
page must be re-synced by hand before its machine deals any arm; until then
its rows are ordinary deployment rows and the report counts them as
unassigned.

## Reading a screen

    python3 tools/live_screen.py read --since 2026-12-23      # every gene dealt
    python3 tools/live_screen.py read a-gene --level deity    # one gene, one level

`read` fetches the summaries it lacks (seconds, not the logs) and fits every
gene at once with the level, map, rival AI, victory lane and closed victories
held equal, so an uneven deal of easy games is not read as an effect. The
games of the 30 days before `--since` only say what a setup is worth. It
prints the raw difference beside the balanced one, the pairs whose joint
effect is not the sum of the two, and the |z| a verdict needs, which rises
with the number of genes read together.

Each gene is read twice: on **wins**, and on a **grade** from 0 to 1 that is
0.3 of the result and 0.7 of the board at turn 150 (science, production,
population and cities against the best rival; `live_screen.grade`). A game over
before turn 150 is graded on its result. Over the 1,634 finished games from
2026-12-01 to 12-23, comparing levels and rival AIs whose strength is known
(`live_screen.py power`):

| Difference between games | Games the grade needs | Same sign as wins, clear differences |
|---|---|---|
| Level and rival AI | 2.1 times fewer (1.8 to 2.6) | 13 of 13 |
| Rival AI, Immortal and Deity only | 2.9 times fewer (2.1 to 4.2) | 8 of 8 |
| Victory lane, which acts late | none saved (0.7, 0.3 to 1.3) | 6 of 6 |

So the grade decides sooner on a gene that acts before about turn 150, and
wins decide one that acts later. When the two disagree in sign, wins decide.

Two checks on the reader. Genes that do not exist, dealt over the real games
of the ledger, read |z| over 1.96 in 2% to 5% of 600 tries at 100 or more
games, where 5% is right. And `war-learns-the-castle` (12-11 to 12-22), known
to do nothing, reads 43.5% on and 41.3% off, +0.7 points balanced (-5.9 to
+7.3). The 39% on, 41% off published first took each game's result from its
first segment: 28 games won after a reload had counted as losses.

`live_ledger.py` has the older reading, one gene at a time, with the
intermediate KPIs:

    python3 tools/live_ledger.py pull
    python3 tools/live_ledger.py screen live-move-refusal-break --since 2026-09-02
    python3 tools/live_ledger.py kpis --last 30 --gene live-move-refusal-break

These read the ledger as GAMES, not rows: `<tag>-contN` segments are
joined back to their stem, and an experiment (`diagnostic` in its summary, such
as a game with the AI's bonuses for our seat) is left out. The outcome, last turn and played genome are the
final segment's; the opening reading (`cities_at_60`) and every turn reading
come from the first segment that holds them; combat is summed; boosts
accumulate across segments and are read against the final tree. A game whose
stem never reached the ledger (a frozen run is killed before it publishes) is
reported as segment-only (`*` in `kpis`) and its opening readings are absent.

The arm of a game is its dealt arm (`screen_arms`) when the game was screened for
that gene — an unarmed run of a screened gene IS its default arm — else the
batch-wide `forced` (on) or `withheld` (off) word, else unassigned, which the
report counts and excludes.

Per KPI the report prints each arm's n and mean (or rate and count), the
on-minus-off difference with a 95 % interval (Welch t for means, a normal
interval over Wilson-scored rates), and `n/arm@80%`: the games per arm that
would detect the observed difference at 80 % power with a two-sided 5 % test
— the number that says how long to leave the screen running. The KPIs:

| KPI | read from | why it is here |
|---|---|---|
| kills per loss, losses per 100 turns | `summary.combat`, summed over segments | 461 combat deaths in 32 runs, 0.24–0.45 kills per loss on Emperor |
| cities at t60 | `summary.cities_at_60` | every King win came from the 4–6 band; Emperor runs sit at 2–4 |
| science ratio at t100 and t150, tech ratio at t150 | the first `state` frame of the turn: `science`/`techs` against the best rival | the t100 deficit (40–61 %) sets the space race |
| techs boosted share, civics inspired share | `summary.boosts` when the run carries it, else ever-boosted ∩ researched over the frames | 13–40 % of techs and 0–26 % of civics boosted live |
| satellite, moon, mars launch turn | the first frame the project is on `science_projects` (its order, when never completed) | the Emperor rival clock is t216 |
| abandoned at t150, reached t200, won | `summary.abandoned`, `last_turn`, `outcome` | the outcome the screen exists to move |

Low-variance KPIs converge in tens of games; the win rate needs hundreds.
Read the intermediate KPIs first, and read `n/arm@80%` before believing a
difference.

## The first three screens

1. `live-move-refusal-break` — the `did_not_move` loop: 5,873 refused
   `MOVE_TO`s across 32 runs, and the evacuation moves of dying units among
   them. Ships on (host-only); the off arm is `--civvis-without`.
2. `wounded-out-of-reach` — the recovery step reads barbarian and remembered
   raider reach. Ships off (opt-in); the on arm is `--civvis-with`.
3. `chase-every-boost` — Eureka and Inspiration hunting. Ships off (opt-in);
   the on arm is `--civvis-with`.

## Gotchas, each measured once

- **Games stop for hours without a sound.** From 2026-12-13 to 12-23 the live
  Mac went without a game for 110 hours in outages of over an hour, against
  4.6 hours in all shorter gaps together. The operator's halts were 24.5 of
  them, the computer being off or hung about 43, and a **locked screen 42**:
  the games were turned on while it was locked, and every attempt waited.
  `civvis-games on` and `status` now say so, the ladder keeper names the lock
  and stops restarting a supervisor that only waits for it, and
  `live_status.py` opens with the hours since the last game ended. Unlock the
  Mac after a halt; nothing here may do it.
- `tools/ops/civvis-verified-head-launcher.sh` UNSETS `CIVVIS_WITH`,
  `CIVVIS_WITHOUT`, `CIVVIS_WITH_FILE` and now `CIVVIS_SCREEN_GENE` before
  handing over; only the policy file's honoured keys survive. Use the screen
  file or the policy key, never an export.
- The supervisor's environment is fixed at its start (measured three days
  stale); the screen file is read per batch precisely so the running host
  need not restart.
- `~/.civvis-victory-lane` overrides the lane per game and the lane is in the
  arm's hash: changing it mid-screen re-deals the coins, which is harmless to
  the arms' balance but is a second variable in the comparison — filter with
  `--lane`.
- `civvis_orders` exits 2 on a `--with`/`--without` it cannot seat, AFTER the
  supervisor has built and launched, and a force-on tag that cannot seat
  refuses the whole batch on purpose. The screen validates its tag in Python
  first and never reaches that exit.
- Every `Kind::HostOnly` gene ships ON: `enable_live_bridge_universe` turns
  on every live gene and the ledger holds off only a tag it has priced, which
  no host-only row is. `genes.py list` printed `off` for those rows because
  it printed membership in `deployment_genome`; `genes.py arm` prints the
  seat's default. The off arm of a host-only gene has always been reachable
  (`--civvis-without`); the off arm of an opt-in the ledger turns on is
  reachable from 2026-09-01 (`civvis_orders/agent.rs::withholdable`).
- A `forced` history row (59 of them) is not a control corpus: those bundles
  rotated with the code revision. The first screen starts from zero paired
  data.
