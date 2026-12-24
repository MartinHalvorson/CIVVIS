## Ownership claim

- Machine ID: `mbp-m5-max-128`
- Agent/session ID: `claude-dominate-1221`
- Task: escorts part before they walk apart
- Claimed paths: `src/bin/civvis_orders.rs`, `src/bin/civvis_orders/escorts_part_ways.rs`
- Coordinated with: #7361, #8063, #8688, #8908, #9061, #9263
- Related issue/request: operator request

## What changed

When a Settler and the unit linked to it are sent to different tiles in one reply, the Settler now gets an `EXIT_FORMATION` first.

Linked units move as one in Civ VI, so an order to either takes both along. In a single player game Civ VI links a computer player's Settler to the unit on its tile as the turn ends. CIVVIS never asks for that link, and plans the two apart: the Settler steps onto its site and founds, the escort walks on. The escort's order then walked both off the site before the city stood.

**Merge after #9263.** Until that lands, the mod drops a founding that follows an `EXIT_FORMATION`.

## Evidence

Single player games of 2026-12-24, seats CIVVIS plays, games changed by experiments left out. Linked pairs sent to different tiles:

| The Settler's order | Without `EXIT_FORMATION` | With it (sent today for other reasons) |
|---|---|---|
| step onto the site and found | 7 of 21 | 0 of 13, the bug #9263 fixes |
| walk | 41 of 64 | 83 of 86 |

The walk row is a comparison of different turns, not a paired test. The cause was read turn by turn in eight failed foundings: in each, both units reach the site and then both leave it for the escort's target. Together the two bugs account for 35 of the 37 failed step-and-found turns in these games.

In the logged own-seat games of 2026-12-22 no Settler was ever linked, so this changes nothing there.

## Live target and activation

- **Number:** `order_failed FOUND_CITY no_city` and `order_failed MOVE_TO did_not_move` for linked Settlers, down. The decider notes `parted_escorts=N`.
- **Games to show it:** one or two; it came up about 1 to 2 times a seat.
- **Armed by:** nothing to arm. A bug fix in the order writer, no gene.

## Validation

- [x] Branch started from current `origin/main`
- [x] Ownership/overlap is coordinated above
- [x] Latest `origin/main` merged, or left to `ship` (which merges it or keeps a fresh gate run)
- [x] `git diff --check origin/main...`
- [x] `CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256 cargo test --profile ci --locked` (run by GitHub in this PR's checks, not on the author's computer)
- [x] Relevant focused tests: the four in `escorts_part_ways.rs`, in GitHub's run
- [x] Soak run for engine changes, or reason it is not applicable: no engine change, only the live order writer
- [x] No unrelated formatting, generated output, or runtime artifacts

## Notes for integration

Squash merge only. Delete the branch after merge.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
