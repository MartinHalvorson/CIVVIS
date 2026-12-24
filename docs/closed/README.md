# Closed study writeups

Finished investigations whose questions are settled. They are preserved as
evidence. Nothing
here describes current behaviour; check the date and the ledger (`docs/EVAL.md`)
before treating a number in one of these as still true.

A writeup belongs here when the lane it studied is closed (shipped, rejected, or
superseded) and nothing live routes a reader here to learn what the code does
now. It moves back out if the lane reopens.

Being closed does not mean being unreferenced. A closed negative result is often
the standing reason a live decision holds, and a null nobody can find gets
re-run: `docs/AI_GAPS.md` cites `FAITH_CONVERSION.md` and
`TERMINAL_FAITH_OPPORTUNITIES.md` for exactly that reason, `docs/EVAL.md` cites
`LIVE_GENOME_TRANSFER.md`, and `src/sphere.rs` names `SPHERE_PERFORMANCE.md` as
the protocol its frozen microbenchmark implements. So when a writeup moves in
here, rewrite every citation to the `docs/closed/` path in the same change —
grep the whole tree, not just `docs/`. A citation that 404s is worse than a
writeup filed in the wrong folder.

The line that does matter: a live doc or tool may cite one of these as *what was
measured*, never as *what the code does*. A writeup that something still needs
in the second sense is not closed yet — leave it in `docs/`.

## The closed experiment executables

Until #7455 (2026-12-13) the executables these studies ran were kept under
`experiments/closed/`, behind a Cargo feature (`closed-experiments`), with
three library modules only they used: `src/oracle.rs`, `src/selfplay.rs` (the
`civvis selfplay` exporter) and `src/decision_features.rs`, plus the contextual
action encoder in `src/action_space.rs`. No workflow ran them or their tests.
The lint job type-checked them on every pull request that changed Rust
(`cargo clippy --all-features`), and that was their only use: about 15,000
lines of Rust kept compiling for nobody. They were removed, and are in the
history at
`4d4eb48c81`, the last commit of `main` that carries them:

```sh
git show 4d4eb48c81:experiments/closed/README.md
git checkout 4d4eb48c81 -- experiments/closed    # the sources, as recorded
```

What each one was, and the decision that closed it:

- `science_parallelism_eval` — development screen STOP; retain `AdvancedAi`
  (`SCIENCE_PARALLELISM.md`).
- `reactor_conversion_eval` — registered null/STOP; retain stock `AdvancedAi`
  (`docs/REACTOR_CONVERSION.md`).
- `faith_conversion_eval` — development STOP; no gameplay integration
  (`FAITH_CONVERSION.md`).
- `q_override_train`, `q_pairwise_calibrate`, `q_train`, `q_counterfactual`,
  `q_advantage_train`, `q_dataset` — the Q line: the recorded corpus cannot
  support a trustworthy selective override (`Q_TERMINAL_COUNTERFACTUALS.md`).
- `ablate` — the oracle ablation harness (`docs/ORACLE.md`, `docs/EVAL.md`).
- `fog_census` — `docs/FOG_CENSUS.md`.
- `expansion_investment` — `docs/EXPANSION_INVESTMENT.md`.
- `gene_objective_probe` — `docs/GENE_OBJECTIVE.md`.
- `terminal_faith_census` — `TERMINAL_FAITH_OPPORTUNITIES.md`; the religious
  lane is measured dead in deployment (n=142, median 0 faith buys).

Do not reopen a result by restoring one of these and rerunning it. A future
experiment needs a new preregistration, fresh independent data, and its own
executable or module. A document that still spells out one of their commands
says in its head that the command does not run against this tree
(`tools/test_docs_commands.py` holds the list).
