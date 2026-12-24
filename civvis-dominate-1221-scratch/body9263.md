## Ownership claim

- Machine ID: `mbp-m5-max-128`
- Agent/session ID: `claude-dominate-1221`
- Task: a founding waits behind a queued walk
- Claimed paths: `tools/civ6_control/mod/CivvisControlAgent.lua`, `tools/civ6_control/mod/order_queue_test.lua`
- Coordinated with: #8688, #9061
- Related issue/request: operator request

## What changed

A Settler that leaves its escort, steps onto its site and founds there now does all three in the same turn.

The mod tries every `FOUND_CITY` before the walk and, when that is refused, queues it again behind the walk. It did so only when the walk was the Settler's first order. Behind an `EXIT_FORMATION`, a tile that has to empty first or a war request, the walk itself is queued, and the founding was dropped with no refusal in the log. The founding now joins the end of its Settler's queue whichever way the walk was sent. If the first order or the walk is refused, it is still dropped, as before.

## Evidence

From the logs of the single player games of 2026-12-24, for the seats CIVVIS plays:

| Same turn orders | Founded that turn |
|---|---|
| leave the escort, walk, found | 0 of 21 |
| walk, found | 63 of 79 |

Of the first 20, 18 founded later: 2.3 turns later on average, 10 of them on another tile than planned. The other two had not founded when their games stopped. Games changed by experiments are left out. The cause does not rest on the counts: the new test reproduces it on the old code (2 checks fail) and passes on the new.

In 56 logged own-seat games of 2026-12-22 this order sequence never came up, so nothing is claimed for the ladder.

## Live target and activation

- **Number:** `order_failed FOUND_CITY no_city` with no refusal beside it, down to 0 for Settlers that leave an escort.
- **Games to show it:** one or two; it came up about twice a game.
- **Armed by:** nothing to arm. A bug fix in the mod, no gene.

## Validation

- [x] Branch started from current `origin/main`
- [x] Ownership/overlap is coordinated above
- [x] Latest `origin/main` merged, or left to `ship` (which merges it or keeps a fresh gate run)
- [x] `git diff --check origin/main...`
- [x] `CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256 cargo test --profile ci --locked` (run by GitHub in this PR's checks, not on the author's computer: no Rust file changes)
- [x] Relevant focused tests: `lua5.1 tools/civ6_control/mod/order_queue_test.lua` here; every mod test in the `control-mod` check
- [x] Soak run for engine changes, or reason it is not applicable: no engine change, only the mod's order queue
- [x] No unrelated formatting, generated output, or runtime artifacts

## Notes for integration

Squash merge only. Delete the branch after merge.


🤖 Generated with [Claude Code](https://claude.com/claude-code)
