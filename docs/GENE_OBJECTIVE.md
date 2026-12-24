# Does the GA need combat score to evolve war?

⚠ `gene_objective_probe` was removed in #7455 (2026-12-13) with the other closed experiment executables, which no workflow ran or tested. Every `gene_objective_probe` command in this document is kept as the record of how a result was measured — it does not run against this tree. The source is in the history at `4d4eb48c81` (`docs/closed/README.md`).

> **Profile note (2026-07-30).** “Deployment” in this dated experiment names
> its fixed six-player 74×46 Online comparison. The live exhibition now rotates
> through 4–10 seats and matching stock profiles.

## Pre-registration — 2026-07-29

`FitnessObservation::selection_value` ranks genomes by scaled Civilization
score share plus combat-achievement share. The combat term is real signal, but
on 120 finished games it changed the table leader in the wrong direction 13
times and the right direction twice (`docs/EVAL.md`). Removing it may align the
breeder more closely with winning. The unresolved objection is causal: it may
also be the only dense signal reached by military genes.

This experiment intervenes on that objection before changing the breeder. For
each of the 21 military genes, move the shipped champion to both ends of that
gene's declared bounds. Play the endpoint and unmodified champion on identical
map seeds, candidate seats, turn budgets, opponents, and speed through
`evolve::fitness_observations`. Compare the paired change in:

- the score component, `50 * players * score_share`;
- the combat component, `12 * players * combat_share`; and
- their sum, which is the production selection objective.

The primary run uses the recorded six-seat comparison rather than the evaluator
default:
six players, 74x46, Online speed, a 250-turn base budget, 24 common-seed games
per candidate, and seed 9,800,000. As in production evolution, every third game
gets twice the base turn budget. The embedded shipped champion is both the
intervention base and the non-anchor opponent.

### Fixed fires-check

For a gene, take whichever bound gives the larger mean absolute response in the
**current full objective**. This gives the incumbent objective first choice of
the intervention and prevents the score-only arm from cherry-picking the more
favorable bound. The score-only channel remains a plausible breeding signal
only if all three gates pass:

1. score share changes on at least 25% of paired games for at least 16 of 21
   military genes (75% coverage);
2. the median across genes of `mean |score delta| / mean |full delta|` is at
   least 0.50; and
3. fewer than six genes (25%) are combat-only: the full objective changes on at
   least 25% of games while score changes on fewer than 10%.

These thresholds are fixed before the probe is compiled or run. Exact paired
changes establish reach, not strength. Passing the fires-check earns a second,
independent experiment comparing which candidates score-only and the production
objective select; it does **not** change `selection_value`. Failing retains the
combat term and directs work toward a win-aligned dense military statistic.

### Secondary diagnostics

The probe will also report signed paired means and standard errors, how often
the combat term reverses the score term's direction, and leave-one-map-out
selection outcomes. Those explain the primary result but cannot override its
gate. The selection diagnostic is exploratory because endpoint interventions
are not the mutation distribution and 24 held-out outcomes have low power.

## Result

### Integrity rejection before inference

The first execution completed all 1,008 games and printed a nominal three-gate
PASS. It is **invalid and contributes no evidence**. Every endpoint changed
score on all 24 maps, and several unrelated genes produced byte-identical
rows. The suspicious result led to a round-trip test, which failed:

```text
load_champion("evolved").policy_deck               Live
Weights::from_vec(champion.to_vec()).policy_deck   Legacy
```

The committed generation-14 artifact predates the non-gene `policy_deck`
field. `Weights` explicitly defaults to the measured production deck,
`Legacy`, but the enum independently derived `Default` as `Live`. Serde uses
the enum default for the missing field, while gene-vector reconstruction uses
`Weights::default`. Therefore all 41 purported single-gene interventions also
switched the candidate from Live to Legacy. Their mean score deltas of roughly
10--16 objective points measured that shared deck change, not military-gene
reach.

This is a production evolution defect as well as an instrument defect:
`evolve::mutate` and `crossover` reconstruct gene vectors, so the first child
of an old loaded champion silently changes its non-gene policy. The first
repair made the enum default match `Weights::default` so the gene experiment
could proceed without the confound. The deployment A/B below later rejected
changing the champion's behavior; the final repair instead preserves the
template's non-gene state through vector reconstruction.

No threshold or seed was inspected or changed. The exact pre-registered command
must be rerun after the integrity test passes; only that run can populate the
result.

### Legacy-deck mechanism screen

The corrected run used the exact pre-registered command, thresholds and seed.
All candidates in this internally valid screen preserve the Legacy deck, and
the result changed qualitatively:

```sh
cargo run --release --bin gene_objective_probe -- \
  --policy-deck legacy --players 6 --games 24 --width 74 --height 46 \
  --speed online --turns 250 --seed 9800000 --jobs 12
```

| fires-check | required | observed | verdict |
|---|---:|---:|---|
| score-responsive military genes | at least 16/21 | **17/21** | PASS |
| median `mean |score delta| / mean |full delta|` | at least 0.50 | **0.831** | PASS |
| combat-only genes | fewer than 6 | **0/21** | PASS |

The four genes score could not reach were `war_ratio`, `war_margin`,
`peace_ratio`, and `war_min_turn`. Both bounds of all four produced zero score
change **and zero full-objective change on all 24 maps**. The combat term does
not rescue them; for this champion under the Legacy-deck counterfactual, the
war-declaration block is unreachable by either breeding objective.

The genes that did fire did not merely perturb combat. Score changed in 15--24
of 24 maps for the incumbent-favorable endpoint, with a median 83.1% of the
full objective's mean absolute response. The largest effects were army size,
attack threshold, movement support/threat, withdrawal, and rejoining. Removing
combat would reduce dense signal but would not strand any observed military
gene.

The predeclared exploratory leave-one-map-out comparison selected the same
endpoint for 17/24 held-out maps. Where the objectives differed, score-only
selection won 8 games against 7 for the full objective (two discordances for,
one against) and improved held-out score share by **+0.01278 +/- 0.00507**.
This is directionally consistent with the earlier independent finding that the
combat term reduced agreement with the win gate, but it was explicitly not a
gate and does not change production.

## Confirmation pre-registration — 2026-07-29

Replicate the complete endpoint grid and leave-one-map-out selection procedure
on 24 disjoint comparison-profile maps at seed 9,810,000. All candidates,
thresholds, game options, and the fixed Legacy-deck integrity tests remain
unchanged.

```sh
cargo run --release --bin gene_objective_probe -- \
  --policy-deck legacy --players 6 --games 24 --width 74 --height 46 \
  --speed online --turns 250 --seed 9810000 --jobs 12
```

The hypothesis is that removing the combat term improves the generalization of
selection because combat achievement is a distinct, partly anti-aligned target,
while score retains most of its useful causal response. Score-only earns a
production change only if all three confirmation gates pass:

1. the two objectives select different candidates on at least four held-out
   maps, so the A/B actually fires;
2. the mean held-out score-share difference, score-only minus full, is positive
   by at least two paired standard errors; and
3. score-only wins at least as many held-out games as the full objective.

If the confirmation passes, production selection becomes
`62 * players * score_share`: the factor 62 preserves the current objective's
parity value and therefore the separately calibrated 65-point screen, while
not affecting genome rankings. Champion promotion remains outcome-only and is
unchanged. Any failure retains the current combat term.

### Confirmation result — combat retained

The disjoint seed-9,810,000 grid reproduced the causal mechanism almost
exactly: 17/21 score-responsive genes, median response retention **0.837**, no
combat-only genes, and the same four entirely unreachable war-declaration
genes. The objective-selection result did not reproduce at the required power:

| confirmation gate | required | observed | verdict |
|---|---:|---:|---|
| objectives choose differently | at least 4/24 maps | **7/24** | PASS |
| held-out score-share gain | positive by at least 2 SE | **+0.00315 +/- 0.00351** | FAIL |
| held-out wins | score-only at least full | **4 vs 4** | PASS |

The direction remained positive but was smaller than its uncertainty. Per the
pre-registration, `FitnessObservation::selection_value` is unchanged and the
combat term remains. The supported conclusion is about representation, not a
new objective: score alone reaches the military genome under the Legacy-deck
counterfactual, while the four war-declaration parameters are dead under both
dense signals on two disjoint deployment samples. The deployment A/B below
rejects making Legacy the production controller, so these gene-level findings
must not be silently generalized to the stronger Live-deck champion.

## Champion policy-default repair

The integrity failure changes runtime behavior, not only the probe. The
generation-14 artifact omits `policy_deck`, so before this repair every
`advanced_evolved` or Strategic agent loaded the off-by-default Live deck.
`Weights::default`, every vector-reconstructed child, and the documented
production controller use Legacy. The shipped champion and its first child
therefore differed on a non-gene dimension before mutation touched anything.

The first repair candidate made the Serde/enum default agree with
`Weights::default` at Legacy. This is the deck already measured against Live
over 120 small-profile mirrored maps: 18 directions for Live, 15 for Legacy,
sign p=0.7283, terminal score flat. That old result is not a deployment-profile
result, so the candidate required the A/B below.

### Deployment A/B pre-registration — 2026-07-29

Run the existing symmetric policy evaluator with the embedded champion as both
arms' base, changing only Legacy (treatment, repaired behavior) versus Live
(control, pre-repair behavior): 120 maps, two directions, six players, 74x46,
six city-states, Online speed, 250 turns, seed 9,820,000, 12 jobs.

Legacy is retained unless the paired map-direction sign test is significant
against it at p < 0.05. That asymmetric rule is deliberate and fixed before
the run: Legacy is the documented default, preserves vector mutation exactly,
and removes policy-evaluation cost; Live needs evidence of strength to justify
silently re-entering through an old artifact. Wins decide, with terminal score
reported only as diagnosis.

### Deployment result — retain Live, preserve it through mutation

The deployment profile rejects Legacy significantly:

```text
decisive games   Legacy 106/240 (44.2%)
map directions  12 for / 26 against / 82 neutral
sign test        p = 0.0336
terminal score  48.4% (parity 50.0%)
```

Per the pre-registration, the enum/Serde default stays Live. The small-map null
did not transfer: changing the old artifact to the documented Legacy default
would have shipped a measurable regression.

The integrity defect is repaired at the actual mutation boundary instead.
`Weights::from_vec_like` reconstructs the 40 genes and copies every non-gene
policy appetite, deck, and Dedication from a template. `evolve::mutate`,
`crossover`, population initialization/resume, and the gene probe now use it.
Therefore a loaded Live champion, the hand-default seed genome, resumed
parents, and every child share one fixed non-gene experiment configuration
until an explicit non-gene experiment changes it. Plain `Weights::from_vec`
keeps supplying ordinary production defaults to callers that have no template.
The probe's explicit `--policy-deck legacy` keeps both recorded mechanism runs
reproducible while its default `--policy-deck artifact` tests the artifact
exactly as deployed. Tests pin mutation, crossover, and population alignment.

## Production Live-deck military search — pre-registration, 2026-07-29

The Legacy counterfactual cannot establish which military parameters the
deployed controller can evolve. The artifact intentionally resolves to Live,
and the deployment A/B above shows that controller is materially stronger.
This experiment repeats the endpoint intervention on the production artifact
and adds a prospectively fixed route from dense fitness to a win-rate change.

The causal code audit makes one prediction before the run. Candidate majors in
`evolve::make_table` are `AdvancedAi`. Major turns call
`AdvancedAi::advanced_diplomacy`, not `BasicAi::diplomacy`; the latter is used
only for minor and barbarian fallback turns. Repository-wide reference search
finds `war_ratio`, `war_margin`, `peace_ratio`, and `war_min_turn` in the
Basic diplomacy path, while Advanced diplomacy uses separate hard-coded
thresholds. Therefore both endpoints of exactly those four genes should make
zero paired difference for the candidate major. This is a prediction, not a
post-hoc explanation.

### Discovery

Run every non-incumbent bound intervention and the incumbent through the exact
production fitness schedule on 24 new maps. This is 41 interventions: one
champion value already equals its declared bound, so constructing that bound
would be an identical second incumbent rather than an intervention.

```sh
cargo run --release --bin gene_objective_probe -- \
  --policy-deck artifact --players 6 --games 24 --width 74 --height 46 \
  --speed online --turns 250 --seed 9840000 --jobs 12
```

The run is valid only if the probe reports that `artifact` resolves to `Live`,
the champion survives templated gene reconstruction, and both endpoints of the
four predicted inactive genes change neither score nor full fitness on any map.
At least 12 of the other 17 military genes must change score on six or more of
24 maps; otherwise the active search surface is too sparse for endpoint
selection and this line stops for instrumentation or representation work.

For a possible strength change, nominate exactly one endpoint: the one with
the largest mean paired change in the current full production objective. The
fixed discovery gate requires all of:

1. mean full-objective delta is positive by at least two paired standard
   errors;
2. mean score-component delta is positive;
3. full fitness changes on at least 12 of 24 maps; and
4. the endpoint wins at least as many of the 24 games as the incumbent.

The 41-way discovery comparison is not confirmatory. It only freezes the gene,
bound, and numeric value for one disjoint test. No runner-up or threshold is
substituted after seeing the results.

### Disjoint confirmation and gameplay gate

Only after a discovery pass, repeat the complete frozen grid at seed 9,850,000
with every other option unchanged. The nominated endpoint confirms only if the
same four conditions pass again when applied to that already-frozen endpoint.
Its rank among the other endpoints is reported but is not a gate. Any failure
ends the line without retry.

Only a confirmation pass spends the final evaluation: 120 mirrored maps,
two directions, six players, 74x46, six city-states, Online speed, 250 turns,
seed 9,860,000. Both arms load the embedded champion and use the Live deck;
the treatment alone receives the frozen gene value through `policy_eval`.
The endpoint earns a champion change only if it wins both directions on more
maps than it loses both directions with an exact two-sided sign-test p < 0.05.
Terminal score is diagnostic because wins, not score, own deployment. A pass
authorizes changing that one embedded champion gene and rerunning the full
validation; a failure changes no gameplay default.

The combat term remains regardless of this experiment. It already failed its
own disjoint removal gate, and this study is candidate optimization under the
objective that actually ships.

### Discovery result — endpoint rejected, representation gap confirmed

The exact seed-9,840,000 run completed against the embedded artifact and
resolved `artifact` to `Live`. The integrity predictions all passed. Both
bounds of `war_ratio`, `war_margin`, `peace_ratio`, and `war_min_turn` changed
neither score nor full fitness on any of the 24 paired maps. Every one of the
other 17 military genes changed score on at least 6/24 maps, so the failure is
localized to the four parameters bypassed by `AdvancedAi` rather than a dead
fitness pipeline.

The prospectively selected endpoint was `rejoin_hp=high`, value 100:

| discovery gate | required | observed | verdict |
|---|---:|---:|---|
| mean full-objective delta | positive by at least 2 SE | **+5.673 +/- 4.140** | FAIL |
| mean score-component delta | positive | **+5.162 +/- 3.124** | PASS |
| maps with changed full fitness | at least 12/24 | **24/24** | PASS |
| wins | at least incumbent | **4/24 vs 6/24** | FAIL |

The effect was too uncertain and lost two wins. Per the pre-registration, the
line stops here: there is no seed-9,850,000 confirmation, no mirrored gameplay
A/B, and no champion or production-default change. The combat term remains.

This Live result independently reproduces the Legacy mechanism result. Live
reached 17/21 military genes with median absolute score/full response retention
of **0.815**, compared with **0.831** and **0.837** on the two Legacy samples;
all three runs found the same four unreachable genes and no combat-only gene.
Several endpoint extremes were actively harmful. For example,
`muster_radius=low` changed full fitness by **-3.688 +/- 1.507** and
`screen=low` by **-3.407 +/- 1.566**. This is evidence against indiscriminate
boundary search and for preserving the champion's locally robust interior
values.

The actionable result is structural. Four of 40 evolved dimensions (10% of
the genome) cannot tune war or peace for the deployed major controller, while
`AdvancedAi::advanced_diplomacy` keeps its own ratio, margin, and timing
thresholds as constants. A follow-up should represent those actual Advanced
thresholds as backward-compatible genes whose defaults reproduce current
behavior, then measure their reach before spending another evolution budget.
The failed `rejoin_hp` endpoint is not a substitute for that experiment.

## Advanced diplomacy genome repair — pre-registration, 2026-07-29

The Live intervention above makes the representation defect prospective rather
than speculative: three independent samples found exactly the same four dead
military dimensions, while every other military dimension reached the
production objective. This experiment replaces those wasted slots with the
four thresholds the deployed major controller actually reads. It does not add
capacity or change the incumbent before measurement.

Implementation is deferred until the active owners of `src/ai.rs` and
`src/ai/advanced.rs` clear. The representation and every numeric choice below
are fixed before that implementation begins.

### Backward-compatible representation

The genome remains exactly 40 dimensions. The slots currently named
`war_ratio`, `war_margin`, `peace_ratio`, and `war_min_turn` are retired from
evolution; those fields remain serialized Basic-AI configuration and
`Weights::from_vec_like` must preserve them from its template. The same four
vector slots become new serialized fields used only by
`AdvancedAi::advanced_diplomacy`:

| new gene | incumbent/default | low bound | high bound | exact consumer |
|---|---:|---:|---:|---|
| `advanced_war_ratio` | 1.32 | 0.95 | 1.80 | elective-war power ratio |
| `advanced_war_margin` | 12 | 0 | 30 | elective-war additive power margin |
| `advanced_peace_ratio` | 0.62 | 0.35 | 0.90 | outmatched peace-offer ratio |
| `advanced_war_min_turn` | 35 | 20 | 60 | non-rush elective-war turn floor |

The bounds are not fitted to outcome data. They bracket the current constants
and deliberately include materially more permissive and more conservative
policies. The three elective-war genes do not alter ancient-rush, urgent
victory-denial, or committed-Domination readiness branches. The peace gene
does not alter Recovery- or stalled-campaign peace offers.

Old champion artifacts omit the new fields, so their Serde defaults must be
exactly 1.32, 12, 0.62, and 35. Loading the embedded champion, reconstructing
it from its vector with a template, and running the incumbent must therefore
reproduce today's Advanced decisions. Tests must also prove that mutation and
crossover preserve the four retired Basic fields, just as they preserve the
policy deck. A threshold fixture for each new gene must place the game on both
sides of the relevant comparison and show that changing only that gene changes
the intended decision. These are integrity requirements, not strength claims.

### Live causal-reach screen

Add a strict comma-separated `--genes` filter to `gene_objective_probe`; an
unknown or duplicate name is an error. With the implementation and bounds
frozen, run only the eight new endpoint interventions plus the incumbent on 24
fresh common-random-number maps:

```sh
cargo run --release --bin gene_objective_probe -- \
  --genes advanced_war_ratio,advanced_war_margin,advanced_peace_ratio,advanced_war_min_turn \
  --policy-deck artifact --players 6 --games 24 --width 74 --height 46 \
  --speed online --turns 250 --seed 9870000 --jobs 12
```

The screen is valid only if `artifact` resolves to Live, the old artifact
loads the four exact incumbent values above, templated reconstruction is exact,
and all direct threshold fixtures pass. The behavior-neutral representation
repair may land only if at least three of the four new genes have an endpoint
that changes full production fitness on at least 6/24 maps. This improves the
measured game-level search surface from 0/4 dead-slot genes; a weaker result
means the replacement is not sufficiently reachable and the gameplay wiring
is reverted.

Independently, nominate one possible strength candidate: the endpoint with the
largest mean paired full-objective delta among the eight. It advances only if
all four discovery conditions hold:

1. mean full-objective delta is positive by at least two paired standard
   errors;
2. mean score-component delta is positive;
3. full fitness changes on at least 12/24 maps; and
4. the endpoint wins at least as many games as the incumbent.

The reach gate can authorize a behavior-neutral representation repair; it
cannot authorize changing a champion value. If the strength gate fails, the
new fields remain at constants that reproduce current play and no runner-up,
interior value, bound, or seed is substituted.

### Frozen confirmation and outcome gate

Only a discovery strength pass repeats the complete eight-endpoint grid at
seed 9,871,000 with the same 24-map schedule and unchanged implementation. The
already nominated endpoint must pass the same four conditions; its new rank is
reported but is not a gate. Any failure ends candidate promotion.

Only a confirmation pass spends the final 120-map mirrored outcome test:

⚠ `policy_eval` was removed in #1278 as an unreferenced binary. The command below is kept as the record of how this was measured — it does not run against this tree. Restoring it follows the pattern in #1876: bring the source back with tests, so the audit's question and the real one agree.

```sh
cargo run --release --bin policy_eval -- \
  --base evolved --treatment live --control live \
  --gene <frozen-gene> --value <frozen-bound> \
  --players 6 --maps 120 --width 74 --height 46 --city-states 6 \
  --speed online --turns 250 --seed 9872000 --jobs 12
```

Both arms load the same embedded Live champion; the treatment changes only the
frozen new gene. A champion value changes only if favorable map directions
outnumber adverse directions and the exact two-sided sign test has `p < 0.05`.
Terminal score remains diagnostic. A pass changes one champion value, while a
failure retains all four compatibility constants. Neither outcome changes the
previously retained combat term.
