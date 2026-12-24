## Ownership claim

- Machine ID: `mbp-m5-max-128`
- Agent/session ID: `claude-dominate-1221`
- Task: no gold for borders that are still open
- Claimed paths: `src/trade_decider/propose.rs`, `src/trade_decider/propose/tests.rs`
- Coordinated with: #9061, #9222
- Related issue/request: operator request

## What changed

A computer player no longer offers Gold, or a swap, for Open Borders to a player whose borders are not closed yet.

Borders close with the Early Empire civic. Until the other player has it, anyone may walk through its land, and the game does not let it promise passage. Our seats asked anyway, nearly always in the first 15 turns, and each refusal used up the turn's only opening proposal. The board already says whether a rival enforces its borders (`enforces_borders`); the proposer did not read it.

Opening proposals that ask for Open Borders, on all Hot Seat and Single Player seat logs on disk on 2026-12-24:

| the other player | sent | item refused by the game |
|---|---|---|
| does not enforce its borders yet | 0 | 50 |
| enforces its borders | 28 | 4 |

A board that does not say (`None`) keeps today's behavior. Answers to incoming offers are unchanged. Hot Seat and Single Player computer seats only: the single-seat live games and the simulator do not use this code. No control-mod change.

This counts recorded proposals. What the freed proposals earn is not measured.

## Validation

- [x] Branch started from current `origin/main`
- [x] Ownership/overlap is coordinated above
- [x] Latest `origin/main` merged, or left to `ship` (which merges it or keeps a fresh gate run)
- [x] `git diff --check origin/main...`
- [x] `CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256 cargo test --profile ci --locked`: run by GitHub on this head, every check passed
- [x] Relevant focused tests: `passage_is_not_asked_of_a_seat_whose_borders_are_not_closed_yet` (new) and the other `propose` tests, in the same round
- [x] Soak run for engine changes, or reason it is not applicable: no engine change
- [x] No unrelated formatting, generated output, or runtime artifacts

## Notes for integration

Squash merge only. Delete the branch after merge.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
