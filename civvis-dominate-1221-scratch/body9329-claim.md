## Ownership claim

- Machine ID: `mbp-m5-max-128`
- Agent/session ID: `claude-dominate-1221`
- Task: floods enrich their floodplains
- Claimed paths: `data/disasters.json`, `src/rules.rs`, `src/rules/tests.rs`, `src/validate.rs`, `src/game/disasters.rs`, `src/game/disasters/flood_fertility_tests.rs`, `docs/FIDELITY.md`
- Coordinated with: #9302, #9308, #9314, #9318
- Related issue/request: operator request

## What changed

Draft claim; implementation is in progress.

## Validation

- [ ] Branch started from current `origin/main`
- [ ] Ownership/overlap is coordinated above
- [ ] Latest `origin/main` merged, or left to `ship` (which merges it or keeps a fresh gate run)
- [ ] `git diff --check origin/main...`
- [ ] `CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256 cargo test --profile ci --locked`
- [ ] Relevant focused tests
- [ ] Soak run for engine changes, or reason it is not applicable
- [ ] No unrelated formatting, generated output, or runtime artifacts

## Notes for integration

Squash merge only. Delete the branch after merge.


