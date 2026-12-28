# Check private Premier rules and starts

Run the local check when changing the league mods, their SQL, the lobby, the
board importer or the simulator rules. It uses a real, offline Firaxis game
and a locally built simulator. A successful run measures the tested rules and
the listed opening boards. It cannot certify later actions, equal play strength,
tournament eligibility or a match result.

The existing control-mod CI job parses the Premier Lua files and runs every
`tools/civ6_control/cpl_*_test.lua` alongside the installed mod fixtures.
Python discovery also runs the portable tests. The public runner has no
Firaxis cache, saves or private game logs. Tests with those dependencies
can skip there. Local qualification runs the Premier modules and the BBG combat class
checks against the same database. It fails if even one test skips.

## Local evidence

1. Use the [private practice setup](COMPETITIVE.md) to verify the four CPL
   releases and bonus-free RHAI. Keep the game's installed assets available.
   Build the current simulator from this checkout with
   `cargo build --locked --release --bin civvis`.
2. Use an accepted [recorded opening](CPL_REPLAY.md) from a drafted,
   RHAI game with the current league settings. Keep its
   `<fixture>/<map>/<side>` directory layout. The checker reconstructs both
   seeds from the fixture name. It reads the raw observer log, recorded lobby,
   board, game receipt and `Player_Stats.csv`. The [opening balance
   check](CPL_OPENING.md) compares all 20 seats in order. Missing evidence,
   a changed draft, a technical hold or mismatched settings should fail. Do not edit an archive to make it pass.
3. After the host exits, keep its `DebugGameplay.sqlite` and sibling
   `DebugConfiguration.sqlite` together. Use an offline copy before that
   profile starts another game. The database must resolve to the same rules
   as the archive. Keep the databases, logs, boards and saves private.
4. Use Python 3.12 with `lupa`, Node.js and Lua 5.1 (`lua5.1` and
   `luac5.1` on PATH). From the checkout, run the following command with
   the paths to the local evidence.

```sh
python3 tools/civ6_cpl_qualify.py \
  --database "$CACHE/DebugGameplay.sqlite" \
  --cli target/release/civvis \
  --opening "$ARCHIVE/PremierRhai01-001/tilted_axis/civvis" \
  --opening "$ARCHIVE/PremierRhai01-001/tilted_axis/control"
```

The example uses an older immediate-gold round. For a standalone game
the checker keeps this default. Use `--gold-policy monitored` for standard
recurring gold and `--domestic-amani` only for restricted practice.
Both databases and every listed opening must use the selected policies.

For a [predeclared series](CPL_SERIES.md), add `--series "$PLAN" --expect "$HASH"`
instead of explicit policies. Supply the plan directory and the fingerprint
recorded before play. Each opening must belong to the declared draw.
The checker verifies the lobby, controller and seats from the event log,
and checks the recorded runner against the plan for plans that pin it.
Keep `inputs.json` and `events.jsonl` with the archive. A standalone check
can compare the installer and observer but cannot independently establish
which runner was planned. The receipt identifies the policies, each board
format and any available runner and series digests.

Add `--opening` once per archive. Add `--all-maps` to require coverage of
all nine Premier maps. Two games on one map count once toward this requirement.
Each board passes through the real scrimmage importer with the clear-start
requirement. The first board also exercises the rejection cases in the replay
suite. The checker does not launch a game or change a controller.

For a current RHAI comparison, include
`--stock-database "$STOCK/DebugGameplay.sqlite"` from the matching
[stock-AI control](CPL_RHAI.md). Keep its configuration file alongside
it. This requires the shared gameplay profile and checks all differences
against the reference. The receipt identifies both databases. Without
that argument, `stock_comparison` is null. A legacy opening check can
still establish coverage of that earlier build. Keep it separate from
new games.

The checker rebuilds the Gathering Storm database from the installed
game files in a temporary directory. It applies the pinned BBG SQL and
compares each generated balance file with this checkout. This avoids
using a stock cache contaminated by another mod. The receipt lists the
remaining exceptions separately. The checker also merges the shipped,
BBG and CPL rules data and compares the result to the data fingerprint
reported by the executable on every board. A different fingerprint
requires a rebuild. Matching data does not prove that all Rust mechanics
are identical, so retain the tested commit and executable hash as well.

A zero exit produces one JSON receipt on standard output. Keep it with the
tested source revision. It lists tested and untested maps, board digests,
mod revisions, RHAI version, database and executable hashes, and actual test
counts. It contains no turn logs or board layouts. Verify conduct and paired
outcomes separately using the [match review](CPL_CONDUCT.md).


## Turn-two yields

New private games record a `CPLINCOME` sample on turn two. Qualification
checks it automatically when the first-turn observer declares the sample.
Pass `--worked-yields` to require this evidence even when checking a mix
of new and historical archives. A missing or repeated sample fails the check.

During `--inspect-starts` on an imported board, the simulator tries settling
in place and evaluates each possible first worked tile. The offline checker
finds the plot worked in Firaxis and compares Food, Production, Gold, Science,
Culture and Faith. The tolerance is one part in 256 plus the rounding of
the four-decimal log. For instance, the host reports 1.2969 Culture where
the simulator computes 1.30.

Every city-state must agree. A new city can leave its only citizen idle
on turn two. There is no tile to compare then, so the report lists that
seat under `idle` and still checks the others. For major civilizations the report counts
capitals settled in place and lists seats that moved or had yet to found a
city. Those seats need a separate comparison. This check isolates yield
rules from the choice of a citizen assignment. It does not measure how often
the two governors choose the same tile. No recorded choices are passed to
agents or to a played scrimmage. Keep the log and the inspection report
private alongside the opening.
