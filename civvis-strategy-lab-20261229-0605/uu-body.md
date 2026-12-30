## Ownership claim

- Computer: `mbp-m5-max-128`
- Machine ID: `mbp-m5-max-128`
- Agent/session ID: `codex-econ29`
- Task: opening trains the civs archer
- Claimed paths: `src/ai/advanced/outgunned_seat_opens_armed.rs`, `src/ai/advanced/outgunned_seat_opens_armed/tests.rs`, `src/ai/advanced/empire_turn.rs`, `src/ai/advanced.rs`, `src/bin/civvis_orders/decision.rs`
- Coordinated with: #12544, #12613, #12884
- Related issue/request: operator request

## What changed

Nubia offered 462 Pítati Archers and Maya 483 Hul’che on the first city menus of turns 20 through 60 in eight recorded games. Neither offered the ordinary Archer. The opening still asked whether it could train one.

Use the civilization’s available unit for the queue count, eligibility, cost, saved production and host completion times. Keep the ordinary Archer's strength as the threshold for the shooters in the field. Frozen rivals retain the old behaviour.

A city can have a nearly finished Settler before the native planner releases its queue. Read the host queue first. With a shooter in the field, peace and no nearby threat, avoid putting a unique Archer ahead of the last paid turn or two turns on a Settler when the Archer would take at least as long. At Meroë, turn 44 of `civvis-t12-20261213T020104Z`, this keeps 57 of 70 Production on a Settler. The visible threat on turn 43 still permits defence.

## Live target

Reduce early city losses on Lv 8 Deity and improve on the 23/42 wins through December 29 at 05:24 UTC. The deployment genome already arms `outgunned-seat-opens-armed`. The rule appeared on the forced list in 28 of the 42 games. None used either civilization. For exposure, take the latest four earlier six-player Continents Deity games per civilization with opening histories and replay them with the rule on. Watch the next such openings for units in the field, cities lost by turn 100, interrupted Settlers and victories. No activation changes.

## Validation

- [x] Branch started from current `origin/main` at claim time.
- [x] The other shared fields and adapter changes in #12544, #12613 and #12884 handle escorts, army demand and lookahead. The observation added here only passes the city's paid queue. Merged #12695 and adjusted its five test calls for that observation.
- [x] Latest `origin/main` left to `ship`.
- [x] `git diff --check origin/main...` and the staged diff passed. Rustfmt with the 2021 edition passed.
- [x] `python3 tools/harness_share.py --changed` passed all 113 selected tests on the original branch and all 117 after merging main. Cases include the host menu, saved work, the ordinary strength threshold, a shooter in training, a frozen rival, the first shooter, threats and a paid Settler.
- [x] The eight recorded openings changed on 250 of 1,062 frames through turn 60. Every first difference was an order for the unique Archer. All 132 added direct training requests were on the city's menu at that instant. Orders can repeat before execution.
- [x] Only the AI and focused tests change. No engine soak applies.
- [x] No unrelated formatting, generated output or runtime files.

## Results by setting

Compare the tree at `30404f482a` with and without the correction on the same map, civilization, seat, target, five RHAI v5 opponents and rules. Play two 48-map blocks per civilization per setting. Alternate which binary plays first in groups of 16.

- Science without the seat bonus was the primary defence check. Start Nubia at 1867000000 and 1867600000. Add 100000 for Maya. Across 192 pairs the seat lost 222 cities by turn 100 before and 198 after, −0.125 ± 0.097 per game. Twelve fewer in each block. Nubia accounted for 23 of the 24. Neither version won. On turn 60 military strength increased by 19.18 ± 5.49 and Science income fell by 1.38 ± 0.62. Maya knew 0.84 ± 0.17 fewer technologies then. By turn 100 the difference for Maya was −0.39 ± 0.40. Combined Production changed by +3.94 ± 4.32.
- Mixed starts at 1867200000 and 1867800000, also adding 100000 for Maya. The correction gained 29 wins and lost 27, 88 → 90 of 192 or +1.04 ± 3.91 points. Five net wins in the first block and three net losses in the second. City losses by turn 100 rose from 169 to 191, +0.11 ± 0.08. Track this risk. The 16 Rome controls from 1868200000 matched on outcomes and journals, including 121 ordinary Archer claims.
- The assisted Science comparison at 1867400000 and 1867500000 had no new claims and no changed games in 96 pairs. The seat bonus reduces the strength difference below the usual threshold.

An observer linked against the original strategy libraries reproduced all journals and game fields apart from timing on the first four starts per civilization and setting in the first unassisted and mixed blocks. On turn 40, 15 of 16 corrected seats fielded at least four unique Archers. One control did. The tests support restoring the intended unit choice. They do not show that four Archers is the best target or establish a win gain.

The same 5,129 opening decisions reproduced in 40 recent games that use an ordinary Archer. On the eight targeted histories the first timed pass added 0.251 ± 0.117 log percent in retired instructions. Elapsed time was noisy with one large outlier. Two further passes in opposite order averaged +0.275 ± 0.104 in instructions, +0.48 ± 1.25 in CPU and −0.29 ± 1.23 elapsed. Average the two repeats within each game. Every uncertainty above is a paired standard error.

## Integration

Supersedes: #9559 only for the call signature and the test setup for a second city. The existing Walls and Holy Site protections and their assertions remain. The same map search now lives in `second_city` and the earlier callers pass an empty observation.

The comparison predates #12695. Its new tests now pass an empty host observation. The large No Barbarians target and protection for peacetime builds stay in place.

## Notes for integration

Squash merge only. Delete the branch after merge.
