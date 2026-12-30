# The Civilization VI lab: many games at once

> **Want to play against CIVVIS AI in Civilization VI?** You do **not** need
> this benchmark lab. Subscribe to the free
> [CIVVIS AI fix Steam Workshop mod](https://steamcommunity.com/sharedfiles/filedetails/?id=3859997201)
> ([setup guide](https://civvis.ai/battle-civvis-ai-in-civ-6/)) — normal Civ VI
> rules (no modded units or balance changes), fast deterministic AI (not an LLM)
> running 100% offline inside Single Player with no external app, proven beating
> Lv 8 Deity with zero AI bonuses. This page documents the internal parallel
> testing harness used to compare CIVVIS AI fix builds.

`tools/civ6_lab.py` plays computer-only games of the real Civilization VI side by
side on one Mac, to test changes to CIVVIS AI fix ([CIV6_WORKSHOP.md](CIV6_WORKSHOP.md)).
An 18-core Mac plays eight to ten at a time, about 135 games to turn 142 an hour.
`tools/civ6_ai_fix_bench.py` plays one at a time.

```sh
python3 tools/civ6_lab.py arm main --ref origin/main      # a build of the mod under a name
python3 tools/civ6_lab.py arm walls ~/walls/rivals        # one from a `rivals` folder with a change
cat > jobs.txt <<'EOF'
+d1 main
d1_t4 main 110 d1mix/main 1,3,5
d1_t4 walls 110 d1mix/walls 1,3,5
EOF
python3 tools/civ6_lab.py run jobs.txt --parallel 6
python3 tools/civ6_lab_read.py main walls
```

The first job makes a new map and saves it on turn 4 as `d1_t4`. A name that starts
with `p` makes a Prince game, any other a Deity game. The next two play that save
twice, with the build in computer seats 1, 3 and 5 and the game's own AI in 2 and 4.

**Two builds in one game** make every seat count:

```sh
cat > jobs.txt <<'EOF'
+e1 walls UNTIL=110 AT=1,3,5 REST=main OUT=e1a/walls
+e1 walls UNTIL=110 AT=2,4 REST=main OUT=e1b/walls
EOF
python3 tools/civ6_lab_read.py main walls --games both
```

`REST` is the arm for the other computer seats. The name of the map is its seed, so both
games have the same map and opponents. They start on turn 1: a save opens only with the
mods it was made with. The reader divides the one build by the other inside each game
and takes the mean of the two games, in which they had each other's seats. A gain here
can also be the other build's loss, land above all. What a build changes in the rules
or in a behavior tree holds for every computer player of the game, so it cannot be
measured this way.

Builds, saves, logs and results are in `~/civvis-civ6-lab` (`CIVVIS_CIV6_LAB`).

## Play one CIVVIS seat against the original AI

To test a change to the Rust player on a Mac, keep this checkout and its
deployment files fixed and give the lab two builds of `civvis_orders`.
Run `cargo build --release --bin civvis_orders` in each checkout first.
The example uses a baseline checkout in `../base`.

```sh
python3 tools/civ6_lab_seat.py d1 --bin ../base/target/release/civvis_orders --label base
python3 tools/civ6_lab_seat.py d1 --bin ./target/release/civvis_orders --label change
```

The name of the start sets both seeds. Each game starts on turn one with
CIVVIS in seat zero and five original opponents on Deity, Small Continents,
Online speed, Gathering Storm. The defaults are Trajan and the adaptive
`civvis` victory choice. Keep `--leader` and `--victory` the same for a pair.
Use `--until 60` to stop after turn 60 without shortening the game's clock.
Use `--home 2` if another lab job already has the first scratch home.

The lab takes deal sessions, trade and voting switches from the launching
checkout's `deploy/live-policy.txt`. It ignores environment and host overrides
for these switches. Launch both workers from the same checkout to compare
binaries. In `seat.json`, compare `policy` (requested) with `policy_loaded`
(what the game's controller read). The lab rejects a missing or different
report.

The worker runs a private copy of the executable and stays on it throughout
the game. The lab checks the requested seat and seeds against the game's
report, including an empty list of active rival AI mods. A missing or
different setup, fallback orders, an unanswered batch, a reply the host
never received on a completed turn or a stopped worker invalidates a game.
Read `out/seats/d1/base/seat.json` for the binary digest, forced genes,
host readback, orders applied, verification counts and outcome.
The host can verify orders on a later turn and verifies standing combat
policy separately. The counts by order kind include both, so dividing the
total verified by the total applied gives a misleading rate.
A partial game has no winner. Compare the two games only when both are
valid. Matching seeds cannot guarantee identical play. Check for early
order failures in the journal beside the report, `events.jsonl.gz`.
These experiments stay in the lab and never enter the ladder.

### Play a hundred starts

The roadmap's target is 40% of 100 Deity games won with the Diplomatic victory
off. A series plays that shape on seeds and builds that stay the same for days:

```sh
python3 tools/civ6_lab_series.py play nodiplo --games 100 --parallel 6 \
  --victories-off VICTORY_DIPLOMATIC --victory religious \
  --arm base=../base/target/release/civvis_orders --arm change=./target/release/civvis_orders
python3 tools/civ6_lab_series.py read nodiplo
```

The first call writes `out/series/nodiplo/plan.json` and copies the builds next
to it. After a stop, `play nodiplo --parallel 6` goes on with the games that are
missing. It refuses to go on from another checkout, since the genes and the live
policy come from there. Leave out the second `--arm` for a baseline alone.
`--leaders LEADER_TRAJAN,LEADER_PERICLES` deals leaders to the starts in turn.

`civ6_lab_seat.py` takes `--victories-off` too. The game reports all six
victory switches from `Game.IsVictoryEnabled`, and one that differs invalidates
the game. A broken game is played again, up to three times in all, and is then
named in the table and left out of the count. A game that was stopped for a
person or the operator's halt keeps its tries.

`read` prints each build's wins with their 95% interval, how its games ended,
and the starts won by one build and lost by the other. Decide the number of
games before the first one. With 100 games the interval is about 10 points to
either side, so a change of a few points needs the comparison by starts.

### Compare the played orders with a packaged planner

The ordinary lab seat uses the live ladder settings. To check the lane
used for private player games, select `--player-profile` when starting
the game. This includes the settings from `deploy/hotseat-force-on.txt`.
The player profile also renders the world in the private lab home. On
macOS, an incoming first meeting stalled in interface-only mode. The
same save advanced three turns with normal rendering, both with and
without the six optional interface mods. This can cost more GPU time.
The ordinary lab and the player's graphics file are unchanged.

Use matching native and Workshop builds and the same checkout throughout.
After the game, run the comparison with Lua 5.1 available.

```sh
python3 tools/civ6_lab_seat.py d1 --bin ./target/release/civvis_orders --label player --player-profile
python3 tools/workshop_lab_match.py /path/to/content /path/to/out/seats/d1/player \
  --bin ./target/release/civvis_orders
```

The comparison reads the compressed game journal, checks the native
worker and player settings, and sends successive observations to one
packaged planner session. It compares the returned orders to the native
worker's recorded orders, including replans. The first mismatch names
the turn, frame and row. Keep the raw observations private. The JSON
summary reports counts and digests.

The native worker played the human seat against the original opponents.
A match demonstrates order parity on those observations for that lane.
Measure turn time, host execution and results from actual Workshop
opponents separately. For a Workshop seat playing inside the game, see
[the private trial](CIV6_PLANNER.md#isolated-game-check-on-macos).

## Private CPL practice against RHAI

Use [the verified CPL cache](CPL_MATCHES.md) on a Mac with the supported Civ VI
install and the DLC required by all four mods, including Julius Caesar. Close
the ordinary game first. From the repository root, run

```sh
python3 -m tools.civ6_control.cpl fetch
python3 tools/civ6_control/rival_mods.py fetch rhai-5-fair
python3 tools/civ6_cpl_match.py LakesCheck --map lakes --pair --until 5
python3 tools/civ6_cpl_match.py Round1Game1 --pair
```

To use the game's AI on the same league mods, skip the RHAI fetch and
add `--stock` to the match command. For example, run a short check with

```sh
python3 tools/civ6_cpl_match.py StockLakes --map lakes --pair --until 5 --stock
```

Both games remove difficulty bonuses for every major and disable aid and
emergency missions. The first also runs the CIVVIS trial on the second team.
The control requires a recorded empty list of rival AI mods. Check
`inputs.database.base_ai` before comparing games. Keep stock and RHAI
results separate. A verified cache alone cannot prove that a game loaded
BBG Expanded. Check the in-game mod list and all six luxury definitions.
If the game lacks Julius Caesar, that dependency can leave Expanded inactive
even when every file is present. Discard the run.

Without `--stock` the pinned, bonus-free RHAI build
is still required.

Give each start a new name. It determines both game seeds and, by default,
the [private Season 6 draft](CPL_DRAFT.md). Both games receive the same draft.
Use `--draft FILE` for an existing transcript or `--draft-seed KEY` to keep a
draft across new rolls. Add `--history FILE` to apply the bans from completed
private rounds. The host verifies the actual map and all eight leaders. An
explicit `--map` instead runs a map probe with random leaders.

Use `--home` to select a free lab home. Without `--pair`, the command plays
just the CIVVIS arm. Use `--control` for the baseline alone. The lab waits for
available CPU and the game lock.

Both teams play on Prince with the stock major difficulty effects removed.
The default pairs use [RHAI v5.222 without its AI bonuses](CHEAT_SCALE.md).
Civ VI shares one AI database among all computer players. The question this
pair answers is how much the CIVVIS AI fix controller adds to that common
base. In the first game it plays slots 1, 2, 4 and 7, counting from zero.
In the second game the shared baseline plays all eight slots alone. The two games use
the same four competition mods and the same rules for both teams.
By default the host permits recurring gold and reviews income and payments.
Use `--immediate-gold` for a separate practice series with a more restrictive
policy for both teams. Keep the two series separate.

The runner hides subscribed Workshop files from the child process. It uses
the local game's DLC selection in the temporary profile and removes that
copy on exit. BBG Expanded 2.1's custom graphics caused repeat Mac crashes
in the offscreen lab. The private manifest skips only its 36 `UpdateArt`
actions. All database changes and gameplay scripts remain enabled. Receipts
record the exception. No change is made to the mod cache or installed game.

Read `out/cpl/NAME/MAP/civvis/match.json` and its `control` counterpart under
the lab directory. They record the versions, active mods, settings, controller
seats, game result and reasons for rejection. The runner also checks the
gameplay database for difficulty effects, RHAI grants, the 51 eligible
wonders, six Expanded luxuries, capital yields and [BBG Default victory
rules](CPL_VICTORIES.md). It reads back the active
ruleset, speed, era, map script, size and the natural wonders placed on the
board. The pair check compares the
actual board fingerprint, city-states, leaders, teams and starting positions.
`pair.json` reports outcomes only after both games finish, match and pass
the [conduct checks](CPL_CONDUCT.md). Read `conduct_review` for any side
that needs attention. Private rules block aid and emergency missions on
both teams and leave scored World Congress competitions available.
A short test can pass without a winner. A crash, a setup mismatch or a
flagged start exits with an error. Keep every attempt, including rejected
starts, separate from the six-player ladder.

Each game keeps automatic saves under `turns/` next to `match.json`.
[Check the archive](CPL_CONDUCT.md#turn-saves) before reviewing a game.
The archives are private. Allow space for two full sets per pair.

These are private, unbroadcast tests. The runner requests simultaneous turns
and records simultaneous activity separately. In the Mac trials Firaxis
activated one AI at a time. Single Player lacks the competitive network
clock. Premier League prohibits automated play in competition.

The host checks BBM placement, starting distances, map edges, opening housing
and continents. The [map review](CPL_REMAP.md) looks for enough mutually
separated sites within seven turns of land travel. It flags a capital dropping
to one population through turn ten for review. These checks cannot decide
whether a disaster caused a loss, account for every movement bonus or give
a staff ruling.

Both private teams follow a fixed policy of declining discretionary remaps.
After the turn-ten review, `practice_vote` records the policy and resulting
token state. It is simulated. No votes are sent to MPH. If a technical check
fails, inspect the evidence before accepting another roll. Keep both teams
on the same draft and repeat both games on that roll.

## How it works

- Every game has a **home of its own** (`HOME` and `CFFIXED_USER_HOME`): its own
  options, Mods folder, saves and logs. Nothing is written into the game or into the
  user's own Civilization VI folder.
- The program is the **installed game itself**, started directly as the harness does
  (`civ6_control/launcher.py`). Never copy, rename or re-sign it to get more games or
  a name of one's own: macOS refuses an altered copy as damaged, and rightly so.
- A few lines after the main menu's own script, in that home only, load the save
  (`Network.LoadGame`) or host the new game. Nothing is clicked. No window comes to
  the screen and no game takes the focus (`SDL_MAC_BACKGROUND_APP`), so the Mac stays
  usable.
- For a new single-player game with missing global map options added by a
  mod, the lab uses Play Now's setup logic before applying the requested
  settings. It looks up custom map sizes in the front-end configuration
  when the main menu lacks the player count. Saved games keep their settings.
- If Civ VI returns to the menu with a load error, the lab ends that job
  and records the reason in `lab.json` and `Automation.log`. For example,
  `start failed (SCRIPT_PROCESSING)` means a startup script failed.
  Check the log for the selected map and active mods before retrying.
  The error alone cannot identify a damaged download.
- With the 2K login unreachable, a "Connection Issue" notice stands before the main
  menu. The lab presses that notice's OK. It never answers a legal text or a login.
- The **copyright notice** is the user's to accept. A home starts with a copy of
  their options, so the version they accepted is on record there. Without that record
  for the installed version the lab does not start, and it never writes it.
- A run holds the **lock all harnesses share** (`civ6_control/gamelock.py`) from its
  first game to its last, so none of them starts in between, and it waits while one of
  them has it. For a long list, agree on who plays when. A game opened by hand always
  goes first: while a run only waits for it, the lock is free.
- A game starts only while 25% of the processors are idle and two others at most are
  loading, so the Mac as a whole stays under 90%. More games at once do not play more
  an hour: on a full Mac each takes up to twice as much processor time.
- **What a game costs** was measured on 25 December 2026 (one save to turn 61, processor time,
  the same moves in every row; the setting is in `APP_OPTIONS`):

  | Engine threads | Pause between frames | Processor time | Time |
  |---|---|---:|---:|
  | the game decides | none | 2:37 | 76 s |
  | 1 | none | 1:56 | 87 s |
  | 2 | none | 2:00 | 88 s |
  | the game decides | 5 ms | 2:04 | 79 s |
  | **1** | **5 ms** | **1:31** | 86 s |

  The helper threads mostly wait by spinning, and without a pause the game draws as fast as it
  can. A pause of 10 ms makes each turn longer, for a turn goes on only from frame to frame.
- Ctrl-C ends the run and its games. A line `stop` in the list, or the operator's halt
  (`gamelock.py --halt-status`), ends it after the games that are on.

A replay is exact: the same save with the same build gives the same game, on any
home and beside any other game. Without `--ai-logs` the AI's own logs (`AI_*.csv`)
are left out. That saves a quarter of the work and the game stays the same.

## How to read it

**Every game goes its own way after the first order that differs.** Two builds that
differ in one line end 30 to 50% apart from the same start. So:

- **Fifteen starts at least,** and more for anything smaller than a quarter. The
  interval in the table is over the starts, not over the seats: seats of one game
  share a map.
- **Beside the original AI.** On 2026-12-24 a change (schools that Civ VI had
  abandoned were ordered again every turn) gave 1.33 (1.12 to 1.58) times the
  Science times Production at turn 100 on six of six starts, all five seats on the
  mod. Beside the game's own AI, over nineteen starts, it was 0.97 (0.83 to 1.15)
  with a weaker army. The six starts were the ones it had been made on.
- **Write the rule first:** which starts, which number, which limit, what happens
  then. Starts that gave the idea do not count.
- **Choose on some starts, confirm on others.** The best of five arms looks better
  than it is.

`civ6_lab_read.py` prints one line an arm: Science times Production with its
interval, the yields, people, military strength, cities, cities lost to an attack
and through loyalty, and the faults the mod reported.

## Counting wins on matched maps

For a change that passes its early test, play fresh maps through victory.
Keep the two arm folders unchanged until the report is done. Write down
the starts and seats in advance. The two maps below illustrate the format.

```sh
cat > wins.txt <<'EOF'
+w1 main UNTIL=250 AT=1,3,5 OUT=w1/main Difficulty=DIFFICULTY_WARLORD
+w1 walls UNTIL=250 AT=1,3,5 OUT=w1/walls Difficulty=DIFFICULTY_WARLORD
+w2 walls UNTIL=250 AT=2,4 OUT=w2/walls Difficulty=DIFFICULTY_WARLORD
+w2 main UNTIL=250 AT=2,4 OUT=w2/main Difficulty=DIFFICULTY_WARLORD
EOF
python3 tools/civ6_lab.py run wins.txt
python3 tools/civ6_lab_wins.py main walls --starts w1,w2
```

Each map counts once. Both games start on turn one with the same seats
beside Firaxis. The reader checks the decision scripts' build IDs against
the two arms and compares the settings, seeds, leaders, teams and seats
reported by the game. It checks which seats actually got plans. A failed
order is reported and the result still counts. A missing game, no victory
or a mismatch leaves the pair out and gives a nonzero exit status. Pass
`--json` to see the settings, winner, victory type, turn and faults for
each pair.

The first number in each column is for the base. A win by slot 0 on
autoplay counts as a loss for the mod. A gain means the mod lost the map
with the base and won it with the change. A loss is the reverse. The
two-sided exact paired test asks how often a fair coin would give at
least that much imbalance among the gains and losses. A few maps leave
considerable uncertainty.
