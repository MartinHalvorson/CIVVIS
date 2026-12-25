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
- [ ] `python3 tools/harness_share.py --changed`, or why it has nothing to test (the gate runs every test)
- [ ] Relevant focused tests
- [ ] Soak run for engine changes, or reason it is not applicable
- [ ] No unrelated formatting, generated output, or runtime artifacts

## Notes for integration

Squash merge only. Delete the branch after merge.
