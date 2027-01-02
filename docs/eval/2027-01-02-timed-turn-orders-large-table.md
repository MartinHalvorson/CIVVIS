# Arming `timed-turn-orders` at large free-for-all tables

2027-01-02. `timed-turn-orders` (#13785, scoped strictly to
`TurnStructure::Simultaneous` in #13812) is off by default in the gene registry and
is now listed in `deploy/large-table-force-on.txt` for free-for-all tables of eight
or more players (`tools/civ6_hotseat.py`, `large_table_treatments`). This note records
the two-block paired confirmation on ten-player simultaneous CPL games and the
sequential whole-game Deity no-op checks.

## What the rule does

`AdvancedAi::timed_turn_orders_on` (`src/ai/advanced/timed_turn_orders.rs`) activates
only when `self.timed_turn_orders` is enabled and
`g.turn_structure == TurnStructure::Simultaneous`. On simultaneous turns it:

- schedules urgent combat (start-of-frame pending city dispositions, war declarations,
  city/district/air/ranged bombardments, melee and theological captures), city
  founding, regular World Congress ballots, and unset research, civic, pantheon, and
  dedication picks ahead of routine orders so turn-clock truncation cannot drop
  decisive actions;
- collapses contiguous `SlotPolicy` / `UnslotPolicy` churn into a minimal net policy
  diff;
- compresses `2..=12` consecutive visible single-tile `Action::Move` steps of an
  unlinked unit across empty non-city tiles into one `Action::MoveTo` verified by
  route preview and speculative replay.

On `TurnStructure::Sequential`, `timed_turn_orders_on` returns `false`, skips the
frame-start board clone, and leaves the action stream untouched byte for byte.

## Paired confirmation on ten-player simultaneous CPL (`2 x 150` maps)

Hosted paired confirmation ran at commit `bceeb8d5c3` across two disjoint 150-map
blocks (`300` paired maps = `600` ten-player CPL games = `6,000` seats, seeds
`20270107100000..20270107100149` and `20270107200000..20270107200149`) on
`cpl-stressor-viable` (`--table-mix cpl:100 --cpl-unstack --cpl-refuse both
--cpl-seconds-per-order 3 --cpl-raiders 2 --cpl-ffa 6`), with two measured CIVVIS
seats per game playing `deploy/live-force-on.txt` with and without
`timed-turn-orders`:

- **Two-block status:** **`confirmed-helps`** (`2/2` blocks; Block 0 `Comp z = +2.81`
  [`helps`], Block 1 `Comp z = +2.08` [`helps`], pooled `Comp z = +3.43`, `0` sign
  flips).

| Metric | Control (Off) | `timed-turn-orders` (On) | Paired Δ (± SE) | z / detail |
| --- | ---: | ---: | ---: | --- |
| Win rate (per seat) | 7.2% | 11.2% | **+4.0 ± 1.3 pp** | `z = +3.09` (Block 0 `+4.3 pp` `z = +2.45`, Block 1 `+3.7 pp` `z = +1.93`; `+43/-19` discordant map wins, sign-test `p = 0.0032`) |
| Finish placement | 48.8% | 52.0% | **+3.1 ± 1.1 pp** | `z = +2.94` |
| Game Elo | 94 | 108 | **+14 ± 4** | `z = +3.48` |
| Turn margin | -85.9t | -77.6t | **+8.2 ± 2.6 t** | `z = +3.17` |
| Score ratio | 0.743x | 0.757x | **+0.014 ± 0.003 x** | `z = +4.48` |
| Combat K/D | 1.12x | 1.41x | **+0.29x** | `z = +2.67` |

An earlier independent 600-game (`2 x 150`) paired run on disjoint maps (seeds
`20270104700000..20270104700149` and `20270104800000..20270104800149`) showed the
same effect on its own sample: `confirmed-helps` (`2/2` blocks, pooled
`Comp z = +3.44`), Win Δ `+4.5 ± 1.3 pp` (`z = +3.52`), and Game Elo Δ `+15 ± 4`
(`z = +3.84`). Each run stands on its own sample; gains across runs are not summed.

## Sequential whole-game Deity verification (`rhai-5-live-whole` and `rhai-5-live-science`)

Hosted paired checks at commits `bceeb8d5c3` / `93466293bb` (`2 x 6` maps = `24`
games per shape, seeds `20270107300000..20270107300005`,
`20270107400000..20270107400005`, and `20270107500000..20270107500005`) ran on both
required sequential Deity whole-game shapes:

| Shape | Turn structure | Paired maps (games) | Changed maps | Metric Δ | Verdict |
| --- | --- | ---: | ---: | ---: | --- |
| `rhai-5-live-whole` | `TurnStructure::Sequential` | `2 x 6` (`24`) | **0/12 (0.0%)** | `+0.0 ± 0.0 pp` (`z = 0.00`) | `inert` |
| `rhai-5-live-science` | `TurnStructure::Sequential` | `2 x 6` (`24`) | **0/12 (0.0%)** | `+0.0 ± 0.0 pp` (`z = 0.00`) | `inert` |

Every shape where `timed-turn-orders` changes a game reads `confirmed-helps`.

## Deployment and live ledger scope

- **Six-player Deity ladder (`python3 tools/live_status.py`):** Sequential 6-player
  Deity ladder games neither read `deploy/large-table-force-on.txt` nor play
  `TurnStructure::Simultaneous`, so `0` live ladder games change.
- **Large free-for-all tables (`deploy/large-table-force-on.txt`):**
  `tools/civ6_hotseat.py` (`large_table_treatments`) passes `timed-turn-orders` at
  free-for-all tables of eight or more players. Simultaneous timed tables gain
  roughly 4 percentage points of per-seat win rate (about 150 to 200 live games to
  observe), while any sequential table of eight or more players remains a no-op under
  the `TurnStructure::Simultaneous` check.

## Limitations

- Simulated CPL stressor games budget turn clocks by order count
  (`--cpl-seconds-per-order 3`) rather than live Civilization VI animation and UI
  dispatch wall time.
- Hot Seat sessions that run `TurnStructure::Sequential` at eight or more players
  receive the tag from `deploy/large-table-force-on.txt` and execute zero reordered
  or compressed turns because `timed_turn_orders_on` requires
  `TurnStructure::Simultaneous`.
- Confirmation at large tables comes from ten-player CPL setups (`cpl:100`); eight-
  and nine-player simultaneous free-for-alls share the `>= 8` `large_table` threshold
  without separate paired blocks.
- Live simultaneous games have not yet accumulated a post-arming sample.
