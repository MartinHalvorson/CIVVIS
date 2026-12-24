## Ownership claim

- Machine ID:
- Agent/session ID:
- Task:
- Claimed paths:
- Coordinated with: none
- Related issue/request:

## What changed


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
