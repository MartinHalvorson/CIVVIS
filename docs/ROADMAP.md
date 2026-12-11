# Roadmap

Where the project actually is, and what it is doing next. History below is
kept for orientation; the current-state section and the ranked objectives are
the part to trust, and `python3 tools/live_status.py` prints the numbers they
rest on. `docs/AI_GAPS.md` is the assessment of the AI specifically.

For the standing question this roadmap exists to close — how far CIVVIS is from
Civilization VI, and why measured strength here has not transferred there —
[`docs/THE_GAP.md`](THE_GAP.md) is the synthesis across `FIDELITY.md`,
`GROUNDING.md`, `AI_GAPS.md` and the ladder record. It owns no findings of its
own; each one stays with the document that measured it.

The current evaluation inventory and live-bridge counts are generated in
[`docs/EVAL_STATUS.md`](EVAL_STATUS.md); do not duplicate those numbers in
prose. Refresh it with `python3 tools/eval_manifest.py --write`.

## Where the project is (2026-11-27)

**Run `python3 tools/live_status.py` first.** It reads the live ledger (the
`ledger` branch's `results.jsonl`, one line per game the live seat played) and
prints the win rate at each level against equal odds, the Lv 8 Deity record by
day, how Deity games are lost, the turns games end on, our score against the
best rival's, the live host's throughput and idle time, and the gene backlog
with the armed set the newest game actually played. It counts a game exactly
as the site's Tournaments page does. This section states the shape of things
and no number a tool can print; the one table below is a dated snapshot.

- **The engine and the site are built.** A pure-Rust engine at full rules
  depth, played on civvis.ai in the browser: CIVVIS (a game watched as an AI
  simulation), the AI Debugger family (AI Debugger, Doctor Strange and Edge of
  Tomorrow, one engine), Tournaments, and the Charts pages, each lane
  published from one revision (`docs/SPECTATOR_DEPLOY.md`). Remaining engine
  work is fidelity against real Civilization VI (`docs/FIDELITY.md`).
- **The live seat plays real Civilization VI, and Deity is the front line.**
  One CIVVIS agent against five Firaxis AI on 6P Continents at Online speed,
  played one game at a time by one live host. It has won at every level, wins
  most games up to Emperor, and at Lv 8 Deity wins about one game in five,
  barely above the one in six an even seat would. The Settler-to-Deity ladder
  the 2026-08-17 roadmap below was climbing is done; making Deity a winning
  level is the work.
- **How Deity is lost.** Most losses are a rival's Science victory late in
  the game; a rival's Culture victory and our own elimination in the middle
  game make up most of the rest. Our wins are Religious and Diplomatic, and
  they land before the rival Science clock does. Our score is about half the
  best rival's even in the games we win: we win with a smaller empire.
- **What the measurements say about themselves.** The gene screen prices
  genes at Prince with all six seats ours (`docs/GENE_SCREEN.md`), and
  `data/strategy_elo.json`'s 4-player simulation rates our best agent below
  its own sim Emperor and far below its sim Deity. The live seat beats the
  Firaxis Emperor most games, so the simulator's difficulty scale does not
  describe live play, and a gene priced there has not been priced for Deity.
- **The live seat's armed genome is not the repository's.** `deploy/live-force-on.txt`
  (read by `tools/ops/civvis-game-supervisor.sh` at every batch, and what
  `codemap.py --gene` reports as "armed live") has not changed since
  2026-11-06. Every finished run's `summary.json` on the ledger branch
  records the `forced` list it was launched with, and that list has grown
  almost daily since: the live host plays a larger list the repository does
  not hold. The verified-head launcher clears `CIVVIS_WITH` and
  `CIVVIS_WITH_FILE`, which leaves the supervisor's local override,
  `~/.civvis-live-force-on` on the live host, as the place genes are really
  armed. `tools/live_status.py` prints the played list against the file.
- **The opt-in pile.** Most registry rows are opt-in genes that no live game
  has played and no screen at Deity has priced; `live_status.py` counts them.

Snapshot, 2026-11-27 05:17 UTC (`python3 tools/live_status.py --since all
--tag civvis-t7- --tag civvis-t8-`: the Official Benchmark and Tournament 7, tagged `civvis-t8-`).
**A snapshot, not a status; do not update it by hand.**

| reading | value |
|---|---|
| Lv 8 Deity | 46 / 245 won (19%; 95% 14–24%; equal odds 17%) |
| Tournament 7 (`civvis-t8-`), Deity, Diplomatic victory off | 10 / 58, every win Religious |
| Deity losses | 199: rival Science 146, eliminated 28, rival Culture 24, rival Religious 1 |
| Rival Science victory, turn | p10 173, median 186, p90 199 |
| Our Deity wins, median turn | Religious 167, Diplomatic 173 (one Science win) |
| Our eliminations, turn | p25 78, median 100 |
| Our score / best rival's, median | 0.52 in wins, 0.35 in losses |
| Live host | about 90 finished games a day; idle 29% of wall time (2026-11-24 to 11-27) |

The conflict-hotspot objective of the 2026-08-17 ranking, under History, is
still the table `tools/conflict_hotspots.py --check` holds against the
measured ranking in CI; it moved with the rest of that section unchanged.

## Objectives (ranked 2026-11-27)

1. **The Lv 8 Deity win rate is the project's first number.** Target: 40%
   over 100 games with the Diplomatic victory off (Tournament 7's shape,
   `civvis-t8-`; `python3 tools/live_status.py --since all --tag civvis-t8-
   --victory-settings`). Every other objective below, and every piece of work
   anyone proposes, is ranked by its expected effect on this number. A change
   that cannot say how it moves it waits.
2. **Beat or break the rival Science clock.** A rival's Science victory is
   most Deity losses. Two ways out, both measured on the ledger: win before
   it lands (our Religious and Diplomatic wins already come earlier than the
   rival Science median), or deny it — find the Science leader early, and
   strike its spaceport, campuses and capital. The number to move is the
   rival Science share of Deity losses in `live_status.py`; a graded per-game
   reading of the race (objective 5) shows progress long before the win rate
   can.
3. **Close the economy gap by taking cities.** We win with about half the
   best rival's score, so the seat has to grow by conquest, not only by
   settling. Planned conquest of a chosen neighbour, timed and staged, with
   the operator's campaign tactics in `docs/OFFENSIVE_CAMPAIGN.md`. The
   numbers to move: our score against the best rival's, and cities taken per
   game (the run summaries' `conquest_marks`).
4. **Stop being eliminated.** Elimination in the middle game is a loss no
   late-game plan can recover. Early defence, garrisons and the answer to a
   declared war, in `docs/DEFENSE_TACTICS.md`. The number to move: the
   eliminated share of Deity losses and its turn percentiles.
5. **Measure at Deity, not Prince.** Price genes on a screen whose opponents
   play like the live Deity AI, calibrate the simulator against the live
   ledger (the sim's Emperor and Deity must rank where the Firaxis levels
   rank live), and adopt a graded live metric — the turn margin to the rival
   Science victory, or the score ratio — so a change shows its sign in tens of
   games rather than the hundreds a win rate needs.
6. **Raise live game throughput.** Every live verdict waits on games, and one
   host plays one game at a time. Cut the idle share of wall time that
   `live_status.py` prints and the setup time of each game; add a second
   live seat when one is possible.
7. **Arm or delete the opt-in pile.** No new opt-in gene while your previous
   one has no live verdict. Every behaviour PR names the ledger number it
   should move (a line `live_status.py` prints), in which direction, how many
   live games would show it, and exactly how it is armed for the live seat.
   An opt-in that cannot be armed live or has no measured effect is deleted.
   The live seat's armed list moves into the repository
   (`deploy/live-force-on.txt`) so arming is reviewed, versioned and the same
   on every host.
8. **Direction docs carry no numbers a tool can print.** This file,
   `docs/AI_GAPS.md`, `README.md` and `AGENTS.md` say what to run, not what it
   printed. A dated snapshot, labelled as one, is the only exception.
9. **Own art and a licence.** Nothing cut from the game, in the repository or
   on the site: the art the site draws is CIVVIS's own, and the repository
   carries a licence.
10. **One flagship.** The AI Debugger family — AI Debugger, Doctor Strange and
    Edge of Tomorrow share one engine (`docs/SIM_DEBUGGER.md`) — is finished
    and held to the memory budget (a civvis.ai tab under about 1–1.5 GB, sized
    for an 8 GB laptop, every cache capped or evicted) before new pages are
    added. Wizard Chess and new chart pages wait.

## Future work

Not ranked against the objectives above. The item below shows on the site as
a disabled control marked Later, and `beta/llm_players_test.py` fails if the
control or this entry goes without the other.

- [ ] **TODO: LLMs as human players.** A large language model can take a
  human seat, not only a CIVVIS AI seat (operator, 2026-12-10). It plays the
  way a person does. It sees only what a person in that seat would see (the
  fog-honest view), and it sends only the moves a person in that seat could
  make. On civvis.ai this is the
  disabled "LLMs as human players" checkbox (`#llmplayers`) on the New game
  panel. In the Civilization VI hot seat it is an LLM in a person's seat.
  Credit: DeepMind's work on LLMs as game players, as the operator recalls
  it; confirm which work before this is cited anywhere else. Related work on
  Civilization-style games: Digital Player / CivAgent on Unciv
  (arXiv 2502.20807), Vox Deorum on Civilization V (arXiv 2512.18564) and
  CivBench (arXiv 2604.07733). Steps:
  1. A text view of the seat's own observation, plus a short list of the
     legal moves. An LLM reads text, not the map's pixels.
  2. A driver that keeps the model's API key in the visitor's browser and
     never sends it to CIVVIS. It asks the model for one move at a time and
     sends back only legal moves.
  3. Turn the checkbox on and give each LLM seat a name, so its games land in
     the record under that name.

## History

The two sections this roadmap opened with from 2026-08-17 to 2026-11-27,
unchanged. They are the record of what was believed then, not direction.

### Where the project is (2026-08-17)

Everything the old roadmap called planned has shipped and then some:

- **The engine** is a single pure-Rust crate (serde-only deps) at full rules
  depth — religion, governors, ages, World Congress, aircraft, alliances,
  unique units, the lot. The rules-completion pass closed 2026-07; remaining
  engine work is fidelity against real Civilization VI (`docs/FIDELITY.md`),
  not activation of dormant systems.
- **civvis.ai is live**: the WebAssembly client shipped, with a `/test` lane
  redeployed from head half-hourly, a stable front page moved by operator
  judgment (`docs/SPECTATOR_DEPLOY.md`), native/wasm build-parity gates, and
  three pages that each list all three with the one on screen in gold — a
  home page with the rankings; CIVVIS, a full game watched as an AI
  simulation; and Debugger, the same game played as one civilization
  against AI rivals — over a link to Civilization VI's shop page. The
  Tactics row came off the menu 2026-09-10: the arena is still in the
  engine and still reachable by a hand-typed `?map=battlefield…`, but the
  site no longer offers it.
- **The AI is scripted and measured**: `AdvancedAi`, whose behaviours are
  boolean genes in one registry (`src/ai/advanced/genes.rs`), priced by the
  random-genome gene screen (`docs/GENE_SCREEN.md`) and shipped by the gene
  ledger's default rule. The Glicko-2 selection league, the paired evaluator
  and the `civvis arena` Elo batches are retired (#2351, #2357,
  `docs/closed/LEAGUE.md`). Finished genomes are rated again: named Civ AI
  Agents on an Elo scale pinned to Civilization VI's levels (`docs/ELO.md`,
  `strategy_elo`). No learned policy
  ships; search wins offline but is not live-eligible. `docs/AI_GAPS.md`
  ranks the gaps.
- **The live bridge plays real Civilization VI**: a Lua control mod + macOS
  harness drives full Settler-difficulty games end to end, self-records every
  attempt on the difficulty ladder (`docs/CIV6_LADDER.md`), and carries its
  bridge health (orders-applied rate, ~97%) on the ledger. **Rung 1, Settler,
  was claimed on 2026-08-16** by run `civvis-20260816T054344Z` — a victory
  event naming our own team at turn 251 of a configured 250-turn game, score
  1021. A second Settler win followed the same day (`civvis-20260816T223457Z`,
  1121 against a best rival's 1031). Winning is not yet reliable; the current
  attempt, terminal, and win counts are generated in `docs/EVAL_STATUS.md`,
  rather than repeated here. This is the project's front line.

### Active objectives (ranked 2026-08-17)

1. **Make Settler repeatable, then take Chieftain.** The rung is claimed; two
   wins in 119 attempts is a result, not a capability. The installed supervisor
   now runs a three-game pinned batch by default and asks the read-only
   `tools/civ6_ladder_policy.py` gate which rung to target. The rule
   (operator, 2026-08-23): **play the highest rung the controller has claimed
   until it has three configured wins there, then move up** — wins over the
   whole fleet record, no trailing window, losses are not evidence against a
   rung. Settler (16 wins) and Chieftain (2) are claimed, Warlord was won on
   2026-08-22 on the other seat and waits on `civ6_ladder.py publish` to reach
   the record; the seat plays Warlord once it does.
2. **Close the actuation gap.** ✅ The bridge now carries a host-timed
   `produce_next` lease instead of letting the built-in ladder answer a queue
   completion unseen by CIVVIS; the lease is preserved across slow frames and
   its consume/expiry counts are recorded. Optional envoy spending now has a
   next-frame host readback (`envoy_reconcile`) rather than treating an issued
   request as proof. Batch runs still measure the resulting applied-rate and
   ladder-share change before the next objective is reprioritized.
3. **Price every gene, and only through the screen.** ✅ (re-cut 2026-08-23)
   The paired evaluator and its 228 arms — one flag per arm, priced against a
   fixed background — were retired in favour of the one random-genome
   instrument: `gene_screen` draws every seat's genome independently and
   reads each gene as seats-on against seats-off (`docs/GENE_SCREEN.md`;
   `GENE_HEURISTIC_RANKING.md` is the ledger). What that instrument cannot
   see is now the objective: the host-only treatments only the live seat can
   price (`civvis_orders --without` over ladder games), and a contested board
   that produces the diplomatic and culture endings the live seat loses to —
   which no screen plays yet (`docs/eval/2026-08-23-the-arms-that-were-pre-registered-and-never-run.md`).
4. **A tactics-grade controller for the arena.** ✅ The existing bounded
   portfolio search now auto-activates for promoted `AdvancedAi` on the 20×20
   Battlefield, is measured on the skirmish benchmark, and leaves native-world
   and frozen-anchor identities unchanged.
5. **Relieve the measured conflict hotspots**, which are not the three this
   objective used to name. Measured over the 200 merges preceding 2026-08-18
   (`tools/conflict_hotspots.py`; CI checks the targets below are real).

   ⚠ Two targets were dropped on 2026-08-25 because the measurement moved out
   from under them and the check was failing on its own floor: `src/elo.rs`,
   which no longer exists in the tree at all, and
   `tools/civ6_control/mod/CivvisControlAgent.lua` at 4% — under the 5% floor,
   where the tool's own words are that "splitting a file nobody edits costs a
   large diff and buys nothing". What the last 200 merges actually contend over
   is the gene registry and its toggle table (`src/ai/advanced/genes.rs` 30%,
   `src/ai/advanced/treatment_flags.rs` 28%, `tools/test_genes.py` 18%), and
   those are answered by the per-letter append markers rather than by a split.
   Naming them as new split targets is a decision for whoever owns this
   objective; this edit only removes the two the check refuses.


   | file | merges touching it | why it is contended |
   |---|---:|---|
   | `src/ai/advanced.rs` | 34% | size — 28.8k lines, and its struct alone is 7.9k |

   On 2026-09-11, the same check removes `src/bin/civvis_orders.rs`
   from this target table: its current 200-merge touch rate is 4%, below the
   5% floor. The historical 10% reading no longer justifies a split target.

   On 2026-11-06 it removes `src/ai/advanced/tests.rs` too, at 2% of merges.
   Splitting worked: that row is why the `census` job had been red.

   ⚠ The Lua row was invisible until 2026-08-18. `conflict_hotspots.py` ranked
   `(rs|js|py|sh)` only, so the fifth-most-contended file in the repository
   could not appear in the ranking however contended it became — and an absent
   file prints exactly like an uncontended one. The tool now ranks every
   hand-written source suffix, and a test pins that rather than the rank.

   The old list was built from file size, and size is not the tax. `elo.rs` is
   a seventh of `game.rs`'s length and is contended more often. And
   `web/assets/app.js` — the third-largest file in the repository, and one of
   the three this objective used to name — is touched by **one merge in fifty**;
   it is off the list, because splitting a file nobody edits costs a large diff
   and buys nothing.

   **Two problems, two remedies.** Splitting along seams answers the ones
   contended for their size — `advanced.rs`, then `game.rs`. It does nothing
   for `main.rs`, `elo.rs` and `civvis_orders.rs`, where every treatment PR
   appends to *one shared line or list*: two such PRs conflict whatever the
   file's length, and the fix is to move that data out of source, the way
   `docs/eval/` did it for `docs/EVAL.md`'s single append point.

   **Which problem each file has, measured (2026-08-23).** The table above is
   touch rate, and touch rate scores a file contended for its size and a file
   contended for one shared list identically. `conflict_hotspots.py --modes`
   separates them: for each file it takes every pair of *consecutive* merges
   that touch it, undoes the earlier one and merges the later one in with
   git's own three-way merge, then splits the conflicts into **two pull
   requests appending to one shared list** (both sides only inserted lines, at
   a place where collisions repeat) and **two pull requests editing the same
   code**. Over the 200 merges ending at `2c570f4f`:

   ```
   file                                touch  collide  anchored  verdict
   src/ai/advanced.rs                    24%     8/47      8/16  BOTH
   src/ai/advanced/tests.rs              24%    10/46      0/10  SPREAD
   src/ai/advanced/treatment_flags.rs    22%     7/42       0/7  SPREAD
   src/ai/advanced/treatments.rs         19%    10/37     10/10  ANCHOR
   src/ai.rs                             12%     7/24      2/21  SPREAD
   src/elo.rs                            11%     4/21     15/18  ANCHOR
   src/game.rs                           11%     7/21      2/25  SPREAD
   web/assets/app.js                     10%     1/20       0/3  SPREAD
   ```

   ⚠⚠ **Half of the 2026-08-18 relocation worked and half did not, and only
   this reading can tell which.** `treatment_flags.rs` and `treatments.rs`
   came out of the same effort. The 182 toggles now collide at 182 *different*
   places, which is no anchor at all; the two tables still collide at exactly
   two lines. Moving a list to another file relieves it only if the appends
   stop landing on one line — for the toggles they did, for the tables they
   did not. `tests.rs`, second in the ranking and never on this table before,
   is pure size (0 of 10): splitting is its remedy and moving data is not. And
   `advanced.rs`, recorded below as having had its shared-anchor half done,
   still holds the two largest single anchors in the repository — the flag
   field on `pub struct AdvancedAi` (3 pairs) and its `flag: false,` twin in
   `fn configured` (5), which no list of hotspots had ever named.

   **What the anchor relocation cost, and what replaced it (2026-08-23).**
   #2022 and #2029 moved two anchors out of `advanced.rs` and bought two new
   hotspots at 22% and 19%; `advanced.rs` did not fall. So the second attempt
   does not move anything. Each anchor a treatment pull request appends to —
   the struct field, the `configured` initialiser, the `enable_*`/`disable_*`
   pair, and both tables — now carries a run of markers, one per range of
   first letters, and a treatment is filed under the range its own name falls
   in. Git's merge conflicts only when two insertions land on the same line,
   so two treatments whose names start in different ranges no longer collide
   anywhere. On the 156 existing names the eight ranges hold
   19/20/23/17/24/18/23/12, so two new treatments share a range **13% of the
   time — 7.7x fewer collisions, dividing the rate rather than removing it.**
   Cost: 122 added comment lines, no row re-ordered, no line deleted, no
   consumer touched. `tools/test_treatment_append_points.py` builds two
   synthetic treatment pull requests and *merges* them rather than asserting
   that they would, and pins the same-range case as a control so the suite
   cannot pass by testing nothing.

   ⚠ **Why nothing was re-ordered, and why a data file is not the answer.**
   `gene_screen`'s `draw_genome` walks `ENGINE_REPAIR_TREATMENTS ++
   PRODUCTION_TREATMENTS ++ PRODUCTION_OPT_INS` **positionally**, taking the
   i-th value of one seeded stream for the i-th gene, so re-ordering those
   tables re-assigns every gene's drawn bit. That is why every row has always
   been appended at the very end — the only edit that leaves the existing
   genes' bits alone. A JSON or TOML table would relocate the anchor a third
   time for the reason `treatments.rs` already demonstrates: two pull requests
   appending a row to one file conflict wherever that file lives, and sorting
   it only narrows the collision to neighbouring names.

   **The `fn configured` anchor is gone (2026-11-06).** It had grown to 1,102
   lines, 1,049 of them restating a type's default, and it was the one line
   every gene had to add that said nothing. `AdvancedAi` now derives `Default`,
   and `configured` needs only the 17 fields that differ, so a gene that ships
   off needs no line there. The cost named here earlier was that
   `AdvancedAi::default()` meant `Self::new()`; by then one test called it.
   It now means the blank, and `nothing_plays_the_blank_default` fails if
   anything reaches for it. The markers and a few `false` lines stay in the
   literal only so the gene pull requests open that day still merge cleanly;
   a follow-up removes them.

   **Measured again on 2026-11-06, over 200 merges:** `advanced.rs` 1 of 71
   consecutive pairs collide, `genes.rs` 40 of 58 and `treatment_flags.rs` 16 of
   57, every one of those 56 an append to a single line. So the two registries,
   not `advanced.rs`, were the tax. Their markers went unused because a test
   demanded an exact prefix; #4683 fixed that and capped both old lists, so new
   rows and toggles go under the markers. Separately, 10 of the 14 open pull
   requests in conflict that day conflicted on `docs/EVAL_STATUS.md` and
   `docs/eval_manifest.json` over two running totals nothing read, and #4684
   stopped committing them.

   **Still open:** `advanced.rs`'s size, which is a reading cost rather than a
   merge cost now that its markers work. `elo.rs` and `tests.rs` have left this
   list: `elo.rs` is 415 lines with its registries gone, and `tests.rs` is under
   5% of merges since it was split.

   **`advanced.rs` had both problems, and its shared-anchor half is done
   (2026-08-18).** It is the most contended file in the repository *and* the
   one every live-treatment PR appends to. Both of its append anchors have now left it:
   the `LIVE_TREATMENTS` table to `advanced/treatments.rs` (#2022), and the 182
   `enable_*`/`disable_*` toggles — the anchor whose collisions had already
   swallowed a function's closing brace twice — to
   `advanced/treatment_flags.rs`. A guard in the new file fails when a toggle
   is defined in `advanced.rs` again, so the move does not quietly reverse.
   The size half is untouched: `advanced.rs` is still 27k lines and still
   first on the table above.

   ⚠ Touch rate is exposure, not pain — two PRs editing distant parts of one
   file do not collide. Real conflict counts are not recoverable from `main`,
   because a squash merge records the resolution and never the collision. The
   ranking is what the available evidence supports; a conflict count is not.
6. **Delete measured-null code.** ✅ The 2026-08-17 cleanup removes the
   confirmed-null `bounded_recovery` and `envoy_infrastructure` arms from
   production while retaining explicit evaluator/live-bridge controls and
   their negative records. The remaining off-flags and netless experiment arms
   are still queued for their own evidence-backed cleanup.
7. **wasm/native viewer parity.** Panels that read native-only state are
   silently dead on civvis.ai; implement or hide, and gate the contract.
8. **Headless empire actuation repairs** (housing/loyalty cards, eureka
   asks) — screen first, then gate at the deployment shape.
9. **Drain the stranded-work queue** (`tools/stranded_work_report.py`).
10. **Keep the paper trail true** — this file, retired docs to
    `docs/closed/`, generated ledgers current.

The measurement doctrine behind that ordering, in one line each: actuation
repairs pay and valuation tunes do not; a composite gate licenses the
composite, never its parts; gate on the deployment shape; one seed is never
a result; `audit` detects defects but does not estimate value.

## History (shipped)

### v0.1 — headless engine
Hex map + mapgen, cities/growth/borders, districts with adjacency,
buildings/improvements, tech + civic trees, melee/ranged/city combat,
war/peace, three victory types, fog of war, JSON saves, gym-style env,
scripted AIs, CLI, tests.

### v0.2 — soak
City-states (pre-founded defensive minors, conquerable, excluded from
victory); `soak` playing many full AI games across seeds with anomaly flags.

### v0.3 — Rust performance core
Ported the Python engine to Rust: ~16x single-core (36k vs 2.3k turns/sec),
parallel across cores. (The once-planned PyO3 bindings eventually became
unnecessary: the Python engine was removed instead.)

### v0.4 — rules depth + browser GUI
Housing/amenities, eurekas & inspirations, unit XP/fortify, city strikes,
barbarians, governments, medieval/renaissance content, and `civvis play` —
a zero-dep local web GUI over the JSON action protocol.

### v0.5 — content and systems breadth
Religion, Great People, trade routes, envoys, expanded diplomacy, per-civ
uniques, era score; ruleset data pass.

### v0.6 — pure Rust, rules completion
Python reference implementation removed (2026-07-21); the crate moved to the
repo root with GUI server, observation builder, and Elo harness all in Rust.
The completion pass activated every deferred tactical and world system:
pillaging/repairs, coastal raids, cliffs, aircraft, named Great People and
Governors, belief categories and Apostle promotions, Ages and Dedications,
Quick Deals, grievances, formal wars, alliances, Diplomatic Favor, World
Congress, conquest decisions.

### The browser client (shipped)
What an earlier revision of this file scoped as "planned" is the live site:
a `wasm32-unknown-unknown` build of the engine behind a Worker shim
(`beta/shim.js`), deterministic native/wasm parity checks in CI
(`docs/FLOAT_DETERMINISM.md`), immutable content-hashed static artifacts,
and Cloudflare Pages serving `/` (stable tag) and `/test` (head).
`docs/SPECTATOR_DEPLOY.md` owns the deploy contract. The acceptance gates
that section demanded — parity across seeds, green-only deployment, explicit
lane provenance (`build.json`) — are the shipped `published-build` +
`to-test-auto-30` machinery.

### The live Civilization VI bridge (shipped, climbing)
`tools/civ6_control` (a Lua mod + macOS input/vision harness) configures and
plays real Civ 6 games unattended: `docs/CIV6_COMPUTER_CONTROL.md` is the
contract, `docs/CIV6_LADDER.md` the record, and a supervisor loop plays one
game per fresh build of head. Since 2026-09-01 that loop is also a screening
instrument: one gene per screen, every game dealt an on/off arm from its own
tag, both arms read back with intervals — `docs/LIVE_SCREEN.md`.
