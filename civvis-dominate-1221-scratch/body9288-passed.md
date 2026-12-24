## Ownership claim

- Machine ID: `mbp-m5-max-128`
- Agent/session ID: `claude-dominate-1221`
- Task: a great person asks for few paths
- Claimed paths: `tools/civ6_control/mod/CivvisControlAgent.lua`, `tools/civ6_control/mod/great_person_path_test.lua`
- Coordinated with: #9061, #8688, #9279
- Related issue/request: operator request

## What changed

`orderGreatPerson` asked the game for a path to every plot where the Great Person may be used, then picked the nearest. A Great General may be used almost anywhere: 3,101 paths, and the game stood still for 14 seconds, twice in one turn (`single-20261224T124449Z`, seat 1, turn 139; `AStar_APP.log`).

It now sorts the plots first (same rank, distance and order as before) and stops at the first one that can be reached, so the choice is the same. New limit: after 60 plots out of reach it waits where it is.

This is commit 7458285a95 of #9061, written by `claude-superhuman-mod`, taken over unchanged at that session's request so that own-seat games get it before #9061 lands.

## Validation

- [x] Branch started from current `origin/main`
- [x] Ownership/overlap is coordinated above
- [x] Latest `origin/main` merged, or left to `ship` (which merges it or keeps a fresh gate run)
- [x] `git diff --check origin/main...`
- [x] `cargo test`: not run locally, no Rust changed; GitHub runs it
- [x] Relevant focused tests: `great_person_path_test.lua` and every mod test naming a Great Person, under lua5.1
- [x] Soak run for engine changes, or reason it is not applicable: the mod only
- [x] No unrelated formatting, generated output, or runtime artifacts

## Notes for integration

Squash merge only. Delete the branch after merge.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
