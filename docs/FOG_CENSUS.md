# Fog information-set census

⚠ `ai_eval` was removed in #2351 (2026-08-23): the paired evaluator and its arm registry were retired in favour of the gene screen (`docs/GENE_SCREEN.md`). Every `ai_eval` command in this document is kept as the record of how a result was measured — it does not run against this tree.

⚠ `fog_census` was removed in #7455 (2026-12-13) with the other closed experiment executables, which no workflow ran or tested. Every `fog_census` command in this document is kept as the record of how a result was measured — it does not run against this tree. The source is in the history at `4d4eb48c81` (`docs/closed/README.md`).

`fog_census` is a fast, headless differential test for the question that a
normal replay cannot answer: *did a controller use a fact that its seated
player could not observe?*

It is a diagnostic, not a fog-honest controller. Its first purpose is to make
the production-policy integrity gap measurable before treating a replacement
controller as a fix.

## End-to-end fair-play arm

`AdvancedAi::fog_honest()` is now the explicit controller for the rules-
integrity item. At the start of its turn it refreshes the controller-owned
`BeliefState`, builds one disposable planning world from the acting seat's
current visibility plus its remembered tiles, and removes every hidden foreign
unit. Unseen terrain becomes an explicit `unknown` prior; a foreign City Center
survives only as its last-seen owner, hitpoints, wall hitpoints, and displayed
combat strength. Production, diplomacy, campaign selection, and tactical
movement all run inside that same world. The resulting action tape is replayed
on the authoritative game, where hidden blockers and combat still decide
legality.

The mode is opt-in and default-off. It is a fair-play implementation and
correctness boundary, not the strength incumbent: the strict evaluator now
exposes it as `fog_honest`, and the 20-map deployment-shaped screen at seed
prefix `920000..920019` retained stock `advanced` (15.0% paired score, 95%
Wilson CI 5.2%..36.0%). Focused regressions cover hidden-unit/terrain
redaction, action invariance under unseen enemy changes, stale-city reference
cleanup, and a short two-major replay.

## Run it

```sh
cargo run --release --locked --bin fog_census -- \
  --maps 64 --probes 12 --players 4 --width 44 --height 28 \
  --turns 200 --seed 862000 --jobs 8
```

`--probes` is a per-map cap. The executable spaces probes through the match
instead of spending the whole cap in the opening, where neither diplomacy nor
military pressure has had time to become meaningful. It runs majors only and
prefers at-war targets. A failed integrity check exits with status 2.

## What one probe proves

At a live `AdvancedAi` decision point, the census:

1. selects one enemy fact that is currently hidden from the acting seat;
2. rebuilds a no-op branch and a modified branch through the public save
   format, preserving `Game`'s private occupancy indexes;
3. checks that the source, no-op, and modified worlds have byte-identical
   `obs_tensor` values for that seat; and
4. replays cloned controller state through the complete current turn on all
   three worlds.

The no-op branch must reproduce both the full action trace and the observer
`PlanReport`. That makes serialization, fresh derived caches, and controller
cloning part of the control rather than unexamined assumptions. If it does not,
the whole run is invalid and no treatment rate is reported.

The modified branch cycles through three treatments:

- changing a hidden military unit's HP;
- changing a hidden city's HP; and
- moving a hidden military unit to a legal, still-fogged neighbouring tile.

Position treatments rank an at-war unit crossing into an owned city's
six-hex pressure radius first. HP treatments likewise rank hidden hostile
units already in that radius. Those are not arbitrary map edits: they target
the exact full-world `AdvancedAi::city_pressure` input that can redirect a
plan toward recovery.

A treatment is a **controlled witness** when either the action trace or the
`PlanReport` differs. The latter matters: a controller can expose hidden-state
dependence in its current policy update even when that update has not yet
changed an order during this turn. An action difference is reported separately,
including its first differing action index.

## Fixed-seed release census

The fixed-seed release census (`4p`, `44x28`, 200-turn cap, 12 spaced
probes/map, 64 maps, eight workers) completed in 49.6 wall-clock seconds after
the one-time optimized build and yielded 714 valid probes:

| check | result |
|---|---:|
| modified tensor matches | 714 / 714 |
| save/load tensor matches | 714 / 714 |
| no-op controller decisions match | 714 / 714 |
| decision divergences | 42 / 714 (5.9%) |
| plan-report divergences | 31 / 714 |
| action-trace divergences | 18 / 714 |

The sample contained 366 unit-position, 181 unit-HP, and 167 city-HP
treatments; 545 targeted an active war. A separate 32-map run at seed 860000
found 24 decision divergences in 348 valid probes (6.9%), including five action
traces. A four-map seed-863000 spot check produced the exact same counts and
witnesses with one worker and four workers. On a larger deployment-style
six-player 74x46 profile (12 maps, 250-turn cap, seed 864000), all 142 controls
also matched and 16 decisions diverged (11.3%; eight plan reports and nine
action traces). Together, those divergences are evidence that `AdvancedAi`
reads full `Game` state that the tensor does not reveal. They do **not** measure
every possible leak, and a zero result on any finite treatment set would not
establish fog honesty.

## Visible-only pressure baseline

After the visible-only city-pressure repair, and before the battlefront
observation repair below, a current-main spot check at
seed `872000` (`16` maps, the same four-player 44×28/200-turn shape, 12
probes/map, six workers) produced 177 valid controls. All modified tensors,
save/load tensors, and no-op decisions matched; 6/177 decisions diverged
(3.4%): four plan reports and two action traces. The sample had 90 hidden unit
positions, 45 unit HP values, 42 city HP values, and 135 active-war targets.
This smaller run is not a replacement for the 64-map release census, but it
confirms that filtering one pressure path reduced neither the broader
information-set problem nor the need for a fog-honest controller.

`advanced_belief_pressure` is a default-off evaluator arm that now consumes
last-seen, player-visible military observations only for that repaired pressure
path. Its memory term is intentionally too narrow to affect the census's other
full-state reads, so it must not be cited as a fog-honesty repair.

## Battlefront observation repair

`AdvancedAi` now refreshes a controller-local `BeliefState` before every
major turn. A foreign City Center sighting retains only the combat-relevant
state that was visible then: owner, HP, wall HP, and the displayed city
strength. Campaign scoring uses that report rather than a hidden city's live
heal, breach, or garrison-derived strength; a never-seen city gets a
conservative generic defense estimate instead of its private live state.

The battlefront layer now also filters current hostile units and City Centers
through the acting seat's turn-start observation frame when it chooses a domain
objective, focus target, local force ratio, and force posture. Last-seen
military contacts remain available only through the existing bounded belief
memory. That is an information-set repair for these decision boundaries, not a
claim that the full controller is fog honest.

The same `872000` spot-check shape now has 178 valid controls and 3/178
divergences (1.7%): no plan-report divergence remains, and all three remaining
witnesses are unit-position action differences. On the larger fixed
`862000..862063` release shape, the pre-repair controller yielded 28/717
divergences (3.9%; 11 plan reports); the repaired controller yielded 18/725
(2.5%; zero plan reports). The probe counts differ because the altered
controller reaches a slightly different sequence of live decision points, so
this is a reproducible before/after regression measure, **not** a paired
effect-size estimate.

The repaired run's treatment breakdown is 14 hidden-unit-position witnesses,
4 hidden-unit-HP witnesses, and **0 hidden-city-HP witnesses**. `fog_census`
now prints that breakdown and both actions at the first action difference,
which makes the remaining lower-level tactical leaks actionable without
mistaking a reduced rate for a full proof of fog honesty.

As a gameplay safety screen, the repaired controller and its immediately
preceding build were both run against `basic` on identical seed prefixes. The
compact 60-map/120-game screen was exactly equal at 113 `advanced` wins. On a
24-map/48-game six-player 74×46 Online/planet deployment shape, the preceding
build had 16 `advanced` wins and the repaired build had 14; terminal-score
share was effectively unchanged (57.2% and 57.3%). This is not a
promotion-strength comparison, and the small deployment difference is recorded
as a regression screen rather than interpreted as an effect.

### Turn-start frame follow-up

The initial battlefront repair recomputed `player_vision_now` at each planning
consumer. That was an internally inconsistent frame: an earlier movement could
reveal a tile, or move a detector next to a camouflaged unit, before a later
consumer rebuilt force groups. `AdvancedAi` now captures both visible tiles and
the observed unit IDs before a major takes its first action, then clears that
frame after the turn. Campaign scoring, domain objectives, focus targets,
local strength, posture, and the remembered-hidden-contact term use the same
frame. A focused regression test creates exactly that sequence — a scout
reveals a previously hidden hostile after capture — and verifies the frame
retains the pre-move tile and unit observations used by those consumers.

The current-main release baseline at `63d2cc8` and the frame build were run on
the identical fixed `862000..862063` census profile. Both had zero
plan-report witnesses and 16 controlled action witnesses: **16/725 (2.2%)**
before and **16/724 (2.2%)** after. Every treatment tensor, save/load tensor,
and null-control decision matched in both runs. The different valid-probe count
and individual witness list show that the controller's trajectories changed;
the equal finite-sample rate does **not** establish an integrity improvement or
fog honesty. It establishes that the newly covered same-turn frame has no
observed regression on this release profile while the remaining tactical leaks
are still measurable.

The behavior change also received matched, fixed-seed safety screens against
`basic`, not a direct promotion comparison between the two builds. On 60
four-player compact Standard pairs (`865000..865059`), current-main recorded
105/120 `advanced` game wins and 57.5% terminal-score share; the frame build
recorded 104/120 and the same 57.5% share. On 24 six-player 74×46 Online
deployment pairs (`865100..865123`), those figures were 33/48 and 55.7%
before, 32/48 and 56.0% after. A one-game movement in either screen is not an
effect-size estimate, but neither screen exposes a material regression. The
frozen `advanced_v1` anchor is stronger evidence for the ledger boundary: the
two clean release `ai_eval advanced_v1 basic --pairs 10 --jobs 1 --seed 31337
--players 4 --turns 200 --deployment-comparison` reports are byte-identical,
with SHA-256 `e37ae6f3014c6f13c75ef964027e7b57f5e57e9289f0fdb36cae80f5bb863341`.
Three alternating one-at-a-time release benchmarks (100 two-player 20×14,
100-turn games each) had medians of 715 turns/sec before and 712 turns/sec
with the frame. The individual readings (715/724/711 and 714/705/712) do not
show a material single-simulation throughput regression.

## Residual action localization

The turn-start frame leaves a small but concrete residual set. Before choosing
another broad controller repair, the census now aggregates the **first
different action pair** for every action witness: its stable public action
kind, the acting-seat relation, and the action's directly encoded
destination/target relative to the treated fact. The kind is the shared,
exhaustive `action_space::kind_name` taxonomy rather than a local hand-written
bucket, so a new `Action` variant cannot silently become `other`.

For the geometry count, a source action's `to`, `target`, or explicit `pos` is
measured against the source fact and a treated action's equivalent field
against the treated fact; the smaller hex distance is reported. Actions that
name only an entity ID are intentionally not reverse-resolved after replay.
That makes this a conservative description of where the logged command points,
not a claim that a nearby command necessarily read the hidden fact or that a
remote command did not.

At current-main `f56b118`, this release command (the classifier itself changes
only the diagnostic binary and this document) produced the following exact
evidence:

```sh
cargo run --release --locked --bin fog_census -- \
  --maps 64 --probes 12 --players 4 --width 44 --height 28 \
  --turns 200 --seed 862000 --jobs 8
```

| check | result |
|---|---:|
| valid controls (all tensor/save-load/null checks) | 713 / 713 |
| decision / action witnesses | 11 / 713 (1.5%) |
| plan-report witnesses | 0 / 713 |
| treatment witnesses | 9 unit positions, 2 unit HP, 0 city HP |
| first-difference action kind | 11 `move → move` |
| first-difference actor | 11 same acting seat |
| first-difference movement unit | 11 same unit |
| difference at action index zero | 0 / 713 |
| direct destination/target 2–3 hexes from fact | 6 |
| direct destination/target 4+ hexes from fact | 5 |
| direct destination/target at or adjacent to fact | 0 |

A 16-map prefix of the same profile (`862000..862015`) produced byte-identical
reports after normalizing only the printed worker count between `--jobs 1` and
`--jobs 8` (180 valid controls and four `move → move` witnesses each). That
checks that the new parallel aggregation is deterministic as well as that its
release result is internally valid.

Thus, on this fixed sample, the residual witnesses are not plan changes, seat
ordering changes, or direct attacks/moves onto the counterfactual tile. They
are later reroutes of the same unit. That narrows the next repair investigation
to downstream unit-order/objective consumers, but does **not** identify the
internal reader or establish a causal path. Any controller change must still
add a targeted counterfactual regression and pass its own strength/safety
screen; this reporting change alters no production behavior.

### Coordinated-mover follow-up

The first bounded follow-up applies the same `BattlefrontFrame` to
`coordinated_tactical_step`'s one-ply threat score. A force's target, posture,
and local-strength estimate already used the turn-start frame, but its mover
could still price every hostile's current range, position, and HP from the full
`Game`. The production mover now admits an opposing tactical threat only when
the hostile tile and unit identity both belonged to that frame. It deliberately
does not turn the generic `BasicAi` sparring controller into a fog controller.

The focused regression starts from an open tactical fork where the legacy
mover reroutes around a Giant Death Robot. It captures the production frame
before placing that hostile, verifies the contact is absent from the frame, and
then requires the production mover to retain its original route. This guards
the information boundary without pretending that a generated unit arrangement
proves the whole controller safe.

On the same 16-map `862000..862015` prefix used above, the pre-change build
had 4/180 controlled action witnesses and this build had 3/179. Every source,
treatment, save/load, and null-control tensor comparison matched in both
runs; neither build had a plan-report divergence. The different valid-probe
count means this is a reproducible directional check, not a paired effect-size
estimate. It shows that the local guard removes one observed witness while
three later `move → move` witnesses remain, so it is neither a claim of full
fog honesty nor a gameplay-strength claim.

## Scope and limitations

The census uses `obs_tensor` as the implementation's fog-honest input
contract. It disables presentation-only fog memory to match ordinary headless
simulation; explored ground and live visibility remain in the world. A future
tensor plane that reveals a selected fact automatically invalidates that probe
rather than silently weakening the test.

The test is deliberately black-box. It does not assert which internal function
read the fact, nor does it prove that every branch with an unchanged report is
fog safe. It establishes a reproducible lower bound on observable
information-set violations and supplies compact seed/turn/seat witnesses for a
subsequent fog-controller refactor.
