## Ownership claim

- Machine ID: `mbp-m5-max-128`
- Agent/session ID: `claude-dominate-1221`
- Task: retreat through own line
- Claimed paths: `src/bin/civvis_orders.rs`, `src/bin/civvis_orders/own_column_tests.rs`
- Coordinated with: none
- Related issue/request: operator request

## What changed

A unit may cross its own line but not stop on it. The planner walks it across hex by hex. Most walks are folded into their last hex, so the host finds its own way through. Three kinds are sent step by step: a wounded unit's near an enemy (`wounded_local_routes`), a retry after a refusal, and a walk after an act. Their step onto a mate's hex was refused (`move_no_path`), and the steps behind it went with it.

Military walks of two steps or more that were sent step by step, 56 logs of 2026-12-22:

| our unit on the way | walks | stood still | then gone the next turn |
|---|---:|---:|---:|
| none | 1,531 | 79 (5%) | 11 |
| on the first hex, staying | 186 | 125 (67%) | 37 |

222 of the 238 units with a staying mate anywhere on the way were already wounded.

Now such a step is left out and the next one is sent (`cross_friendly_held_steps`). A mate that walks off first is still waited for, and a walk that ends on a held hex is still cut back as before. The question "who holds this hex" is the one the cut-back already asked; it moved into `friendly_held_on_board` unchanged.

The host may now choose which hex it crosses for that one step, as it does for every folded walk. The planner's other steps stay.

## Validation

- [x] Branch started from current `origin/main`
- [x] Ownership/overlap is coordinated above
- [x] Latest `origin/main` merged, or left to `ship` (which merges it or keeps a fresh gate run)
- [x] `git diff --check origin/main...`
- [x] `cargo test`: GitHub's full round; not run locally, a live game has the computer
- [x] Relevant focused tests: three new ones in `own_column_tests.rs` (the refused walk of a logged game, which steps are left out, who holds a hex on a live board)
- [x] Soak run for engine changes, or reason it is not applicable: only the live bridge changes, no engine code
- [x] No unrelated formatting, generated output, or runtime artifacts

## Notes for integration

Squash merge only. Delete the branch after merge.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
