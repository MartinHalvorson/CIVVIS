## Ownership claim

- Machine ID: `mbp-m5-max-128`
- Agent/session ID: `claude-dominate-1221`
- Task: an imported luxury cannot be passed on
- Claimed paths: `src/bin/civvis_orders/hotseat_deals.rs`
- Coordinated with: #9061
- Related issue/request: operator request

## What changed

When the game refuses one of our luxuries for a trade offer, a computer player no longer offers it again two turns later.

A computer player's seat makes one opening proposal a turn. Its count of a luxury includes copies other players trade to it, and the game does not let anyone pass those on. #8554 remembered such a refusal for one turn and one buyer, so the same offer came back every second turn and went to the other buyers in between.

The game's list of what we can give (`our_tradeable_resources`) cannot decide this by itself. A luxury is missing from it for two reasons: it is an import, or it is promised in a pending offer, which our control mod hides and the game still accepts. The refusal tells the two apart. A refused luxury now waits, for every buyer, until the game lists it again or the refusal is ten turns old (the orders binary's usual memory).

Measured on the 296 seat logs on disk on 2026-12-24, opening offers of one of our luxuries:

| | refused offers avoided (of 89) | sent offers held back (of 163) |
|---|---|---|
| #8554's rule (already in those games) | 0 | 0 |
| **this change** | **55** | **0** |
| trusting the list alone | 86 | 14 |

A board without the list keeps #8554's rule. Counteroffers, replies, purchases and strategic resources are unchanged. Hot Seat and Single Player computer seats only: the single-seat live games and the simulator do not use this code. No control-mod change, so nothing overlaps #9061.

This counts choices on recorded games. What the freed proposals earn is not measured.

## Validation

- [x] Branch started from current `origin/main`
- [x] Ownership/overlap is coordinated above
- [x] Latest `origin/main` merged, or left to `ship` (which merges it or keeps a fresh gate run)
- [x] `git diff --check origin/main...`
- [x] `CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256 cargo test --profile ci --locked`: run by GitHub on this head, every check passed
- [x] Relevant focused tests: `a_refused_import_waits_until_the_host_lists_it_again` (new) and #8554's test, in the same round
- [x] Soak run for engine changes, or reason it is not applicable: no engine change
- [x] No unrelated formatting, generated output, or runtime artifacts

## Notes for integration

Squash merge only. Delete the branch after merge.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
