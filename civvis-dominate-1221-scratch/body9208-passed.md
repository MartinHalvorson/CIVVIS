## Ownership claim

- Machine ID: `mbp-m5-max-128`
- Agent/session ID: `claude-dominate-1221`
- Task: computer seats attacks out of view
- Claimed paths: `src/bin/civvis_orders.rs`, `src/bin/civvis_orders/unseen_fights.rs`, `src/bin/civvis_orders/unseen_fights_tests.rs`
- Coordinated with: #7361, #8063, #8688, #8908, #9061
- Related issue/request: operator request

## What changed

An attack by a computer player's seat in Single Player is no longer graded a failure because the game did not show the fight.

The game reports a fight only when it draws it for the person at the screen. A computer player fights out of that person's sight, so its attacks land without a `combat` record and each one was graded `attacker_unproven`. After three in a row, the refusal memory holds the same attack back for ten turns. That is exactly what a siege is: one unit, one target plot, turn after turn.

Measured on the 125 computer seats with failed orders logged on 2026-12-24:

| | |
|---|---|
| attacks graded `attacker_unproven` | 1,497 |
| of those, on a turn the seat's own moves were reported out of view | 1,497 |
| of those, really sent to the game (`strike`) | 1,487 |
| later shots held back for it | 120 |

Such an attack now counts as neither a success nor a failure, as with an anonymous air fight. It needs all of these:

- the game took the attack (`strike` for this unit, verb and plot this turn),
- it gave no reason against it,
- the target was hurt or is gone,
- the seat had one of its own moves reported out of view this turn (`locally_visible` false on `host_move`).

An attack that hurt nobody is still `target_unharmed`, and one never sent is still `attacker_unproven`.

The seat a person watches is unchanged: over 20 of its games, 0 of 43,204 moves were reported out of view. No new opt-in setting; no engine rule, data or mod file is touched.

## Validation

- [x] Branch started from current `origin/main`
- [x] Ownership/overlap is coordinated above
- [x] Latest `origin/main` merged, or left to `ship` (which merges it or keeps a fresh gate run)
- [x] `git diff --check origin/main...`
- [x] `CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256 cargo test --profile ci --locked`: run by GitHub's test jobs on this branch, not on the authoring Mac, which is kept free for real games
- [x] Relevant focused tests (`unseen_fights_tests`), in the same jobs
- [x] Soak run for engine changes, or reason it is not applicable: only the grading of orders sent to the real game changes; the simulator never runs it
- [x] No unrelated formatting, generated output, or runtime artifacts

## Notes for integration

Squash merge only. Delete the branch after merge.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
