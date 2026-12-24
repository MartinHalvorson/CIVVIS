## Ownership claim

- Machine ID: `mbp-m5-max-128`
- Agent/session ID: `claude-dominate-1221`
- Task: steps by ground
- Claimed paths: `tools/civ6_events.py`, `tools/test_civ6_events.py`, `AGENTS.md`
- Coordinated with: none
- Related issue/request: operator request

## What changed

`python3 tools/civ6_events.py steps` says on what ground our units' single steps fail. A movement rule the simulator lacks shows up there as one kind of ground our units are ordered over and never cross. The missing cliffs (#9279) were found that way, with a throwaway script. Over 56 logs of 2026-12-22 (a seat's first order of the turn, onto a neighbouring plot):

| ground | failed | of |
|---|---:|---:|
| shore, hills | 661 (51%) | 1,304 |
| shore, flat | 76 (3%) | 2,467 |
| land | 596 (2%) | 26,725 |
| water | 42 (2%) | 2,257 |

- A unit that arrives the same turn by other plots (a road) is not a failure; it is counted beside it.
- Shores with a marked cliff (`cf`, exported since #9279) get their own row, so the next game can confirm that fix: that row should be nearly empty, and the hills row should fail like flat ground.
- The edge bits follow `apply_rivers`. Checked on `single-20261224T124449Z`: all 1,316 river edge readings (seats 1, 3 and 5) agree from both sides.
- `stalls` and `steps` now also read a seat that has `decisions.jsonl` and no `orders.sqlite` (hotseat and computer seats).

Python only. No engine, mod or AI change.

## Validation

- [x] Branch started from current `origin/main`
- [x] Ownership/overlap is coordinated above
- [x] Latest `origin/main` merged, or left to `ship` (which merges it or keeps a fresh gate run)
- [x] `git diff --check origin/main...`
- [x] `cargo test`: not run locally, no Rust changed; GitHub runs it
- [x] Relevant focused tests: `tools/test_civ6_events.py` (38), `test_codemap.py`, `test_ci_wiring.py`, `test_no_personal_information.py`
- [x] Soak run for engine changes, or reason it is not applicable: no engine change
- [x] No unrelated formatting, generated output, or runtime artifacts

## Notes for integration

Squash merge only. Delete the branch after merge.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
