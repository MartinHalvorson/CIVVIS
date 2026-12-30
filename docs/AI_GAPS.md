# AI status: what works, what fails, and what is still missing

> **Looking for live strength ratings or the Civ VI mod?** Browse the live
> [ELO Rankings](https://civvis.ai/charts/elo-rankings/) and
> [Win Analytics](https://civvis.ai/charts/win-analytics/), or play against
> CIVVIS AI inside *Civilization VI* with the free
> [CIVVIS AI fix Steam Workshop mod](https://steamcommunity.com/sharedfiles/filedetails/?id=3859997201)
> ([setup guide](https://civvis.ai/battle-civvis-ai-in-civ-6/)). This page is an
> internal engineering assessment log.

⚠ `ai_eval` was removed in #2351 (2026-08-23): the paired evaluator and its arm registry were retired in favour of the gene screen (`docs/GENE_SCREEN.md`). Every `ai_eval` command in this document is kept as the record of how a result was measured — it does not run against this tree.

This is the current assessment of the game-playing AI. `docs/EVAL.md` is the
chronological experiment log; older entries there preserve what was believed at
the time and are not automatically the current conclusion.

The same rule now applies inside this file. **No ranking in this file is live
any more.** The project's ranked objectives are
[`docs/ROADMAP.md`'s](ROADMAP.md#objectives-ranked-2026-11-27) (2026-11-27),
ordered by their expected effect on the live Lv 8 Deity win rate, and the
numbers behind them are printed on demand by `python3 tools/live_status.py`.
Four sections here used to compete for the role; all four are still present,
under `Superseded ranking` headings, because what was believed and why is
evidence — but none of them is an instruction any more.


> **2026-08-27 — decisions tracked to completion.** `docs/COMMITMENTS.md`:
> a commitment ledger observes every settle, improve and capture decision at
> the turn boundary and counts what became of it. First reading, eight
> deployment maps: 263 conquest decisions → 10 captures; a quarter of
> settler and Builder commitment-turns forgotten (the owner had movement and
> did not act), 2,684 of them frozen with a hostile within two; everything
> at half its priced pace. No existing gene closes a class; the first
> ledger-acting gene is `capture-go-or-stand-down`.

## Superseded ranking (2026-08-17): current ranked next work

*Superseded on 2026-11-27 by [`docs/ROADMAP.md`'s ranked
objectives](ROADMAP.md#objectives-ranked-2026-11-27) — kept as the record of
what was believed and why. It was written while the live seat was climbing
Settler; the live seat now plays Lv 8 Deity, and `python3
tools/live_status.py` prints where it stands.*

Ordered by the largest remaining decision risk rather than by how local the next
code edit is. This is the 2026-07-31 turn-frame ordering further down, minus the
entries the dated sections after it record as answered, plus the one entry the
later rankings dropped without ever resolving. Nothing here is re-ranked on
judgement: every surviving entry keeps the relative position its own list gave
it, and the note on each says what has since moved under it.

1. **Test one rational composite, pre-registered.** Evaluate the live policy
   deck plus direct envoy production on new stable deployment and compact
   prefixes, preserving the matrix gate and recording build opportunity costs.
   Mark it as a deployment comparison; do not attribute its outcome to either
   component or sweep parameters on the confirmation seeds. *(Turn-frame #2.
   The 2026-07-31 full-prefix resolution below closed the single-component
   question in both directions — neither the 120-map direct envoy-production
   treatment nor the 300-map live-policy control cleared the unchanged matrix
   rule, though both pointed +30 Elo-equivalent at deployment — which is what
   leaves one bounded composite worth running. No dated section since records
   the composite as run.)*
2. **Validate a fresh action-conditioned candidate.** Use the trainer and
   fixed-threshold evaluator on disjoint action corpora; do not tune coverage on
   the deployment profile, and do not integrate a candidate before the mirrored
   gameplay gate. A state-value argmax is not an action-value policy.
   *(Turn-frame #4. The infrastructure half landed 2026-08-17: the corpus →
   trainer → schema-validated artifact → abstaining loader path is reproducible
   and refuses to emit on held-out BCE, coverage, or gated-lift failure. What
   remains is exactly the evidence — a fresh external screen and the mirrored
   A/B. No policy file is embedded and no default AI loads one.)*
3. **Search the full expansion investment, then price strategic search.** Model
   production, population, travel, settlement, and payback together; retain
   expensive macro search only if a genome-matched deployment comparison pays
   for its measured turn cost. *(Turn-frame #5. `AdvancedAi::coupled_expansion`
   now prices one legal Settler as a bounded investment against a 90-turn payoff
   horizon and is registered as a typed evaluator arm, off in production
   (2026-08-17). The modelling is done; the disjoint gameplay screen that would
   promote or reject it has not run. The strategic-search half is untouched.)*
4. **External calibration.** Complete retained games against Firaxis' AI and
   humans with named settings. Internal Elo remains an internal ruler.
   *(Carried from the 2026-07-30 ranking, the last list to contain it: the two
   rankings after it dropped this entry without recording an answer, and
   “Internal ratings are not external strength” is still a live failure below.
   The two Settler-rung claims out of 119 attempts are the first external
   datapoints and the file already says what they establish — that the
   integration path can finish a game in front, not that the controller is
   strong.)*

Answered, and therefore **not** carried forward:

- **Separate discovery from confirmation effect sizes** (turn-frame #1) —
  landed. `ai_eval` now compares full inclusive `[seed, seed + pairs - 1]`
  intervals, rejects any overlap, fails closed on `u64` overflow, and applies
  the check in matrix mode before the fixed compact/deployment stride. The word
  *disjoint* is now mechanical rather than a convention (2026-08-17, below).
- **Screen the fog-honest major controller** (turn-frame #3) — screened and
  decided in #1940. The opt-in `AdvancedAi::fog_honest()` arm consumes
  observation, memory and belief end-to-end and is exposed as `fog_honest`; its
  first deployment-shaped screen scored 15.0% (95% Wilson CI 5.2%..36.0%, 20
  paired maps, seed prefix `920000..920019`), the matched compact screen was
  exactly neutral, and stock `advanced` retained the strength gate. The arm
  shipped; the incumbent did not change. The successor the screen itself names
  is to improve fair-play economic planning *before* re-running the gate —
  which is not yet a ranked item because no ranking in this file has priced it
  (2026-08-17, below).
  ⚠ **That successor's premise is now measured, and it is wrong** (2026-08-24,
  last section): at matched states the fog-honest planner's economic
  *decisions* are within 5% of the omniscient controller's, and what it loses
  is execution — one production order in four is refused by the authoritative
  board, and two trades in three. The arm is screenable again for the first
  time since `ai_eval` was deleted in #2351, and its re-run says 6.6% against
  stock's 30.5% (z −7.83): the 15.0% did not move, it merely stopped being
  compatible with parity. One repair aimed at the refusals was screened and
  lost 5.7 pp.
- **Policy-deck transfer confirmation** (2026-07-30 #4) — resolved against the
  treatment by the full-prefix follow-through below; it survives only as the
  first component of item 1.

Nothing on this list is licensed to skip the dated sections below. Several of
them record ★★★★★ defects with named, unrun remedies (the great-work veto's
district-vs-slot key; the five bridge flags the `live` arm is missing). Those
are findings with a route, not ranked work, and they are deliberately left where
their evidence is.

For implementation details see `docs/AI_GUIDE.md`; for the run-by-run evidence
and its corrections see `docs/EVAL.md`; for the rating/seating contract see
`docs/closed/LEAGUE.md`. Closed lanes keep their writeups in `docs/closed/`, including
the two that answer the recurring “spend the terminal Faith” question with a
measured null: `docs/closed/FAITH_CONVERSION.md` (the conversion-policy
development screen, stopped with no gameplay integration) and
`docs/closed/TERMINAL_FAITH_OPPORTUNITIES.md` (the frozen descriptive contract
over 376 terminal major seats holding a mean 4,486.5 Faith). A closed writeup
records what was measured, never what the code does now.

## First: what “AI” means in CIVVIS

CIVVIS has no runtime LLM, prompt pipeline, or hosted-model dependency. The
agents that play the game are local Rust controllers. The browser's AI plan and
reasoning views display deterministic `PlanReport` and `Journal` records emitted
by those controllers; they are not generated explanations.

There are four concrete `Ai` implementations, with different purposes (`NeuralAi`,
`PolicyAi` and `ProductionSearchAi` have since been removed):

| implementation | purpose | live by default? |
|---|---|---|
| `RandomAi` | legal-action baseline | no |
| `BasicAi` | cheap deterministic heuristic | city-states and barbarians |
| `AdvancedAi` | stateful hierarchical scripted play | yes, directly or through league variants |
| `StrategicAi` | victory-lane rollout search over `AdvancedAi` | offline league anchor only |

The generic `Oracle<A>` wrapper is not an entrant. It deliberately cheats by
granting a subsystem for free so an ablation can measure the maximum headroom in
that subsystem.

The supervised exhibition uses `--league auto`: it copies the committed roster
to a mutable runtime directory and makes a rank-weighted choice from the exact
table size's top three conservative outright winners. The lower 95% Wilson win
bound orders that pool; the exact leader/civilization placement rating breaks a
tie. Seating avoids repeats, exhausts profiled winners before an unprofiled
fallback, and retains the old placement-only policy until at least three exact
profiles exist. Those entries are scripted `AdvancedAi` variants and baselines.
The only searching roster entry, `strategic`, is marked `league_only` and is
excluded from exhibition and auto-play choices. Without a seated league, every
non-human major uses stock `AdvancedAi`; minors and barbarians use `BasicAi`.

The repository ships and embeds the champion in `data/evolved/best.json`. It
stores the 40 genes that existed when it was bred; the seven added by #1520
fill from `#[serde(default)]` at their identity, so the artifact keeps loading
unchanged. It ships no `valuenet.json`. That distinction matters:
the genome changes a scripted policy, while a value net would be a learned
model. `ai_eval` reports the artifact provenance and effective fallback for
every named entrant.

Two tools reach the real Civilization VI executable, but neither runs the Rust
agent unchanged. The grounding mod imports only the economic subset of a league
genome and leaves tactics to Firaxis' AI. The computer-control mod is a separate
Lua heuristic controller that issues its own orders. The first has two
explicitly anecdotal 60-turn strategy-transfer datapoints; the second has
**claimed the Settler rung twice on 2026-08-16** out of 119 attempts since
2026-08-10 (`docs/CIV6_LADDER.md`). That is the project's first external
result and the smallest one available — Settler is the rung where Firaxis'
AI takes no bonuses. It establishes that the integration path can finish a
game in front, not that the controller is strong.

## Where the AI is used well

### 1. Scripted hierarchy coordinates a very large rules surface

`AdvancedAi` is where most effective play lives. It keeps persistent grand
strategy, victory route, campaign, force-group, settlement, builder, city-role,
and threat state. Research, civics, governments, policies, diplomacy,
production, purchases, religion, trade, envoys, Congress, espionage, and unit
orders consume that shared state instead of behaving as unrelated greedy
systems.

Its tactical layer also performs real bounded search. Candidate attacks are
applied to cloned games and checked against the opponent's best forcing reply.
`StrategicAi` is therefore not “the only agent that searches”; it is the agent
that adds periodic macro rollouts.

The scripted agent has a strong recorded regression result: on the recorded
six-player 74×46, six-city-state Online benchmark, `advanced` measured +207
Elo-equivalent against the frozen `advanced_v1` control and passed the promotion
gate. Separate exact full-game tests complete all six victory conditions without
injected progress. The first result is evidence of relative strength on that
profile; the second is evidence of coverage, not human-level skill.

### 2. Cheap controllers are used where their cost is appropriate

`BasicAi` is deterministic, small, and fast. Using it for city-states and
barbarians avoids paying the persistent-planning cost of a major-civilization
agent for actors with a narrower job. `RandomAi` remains a clean zero-point for
legality, determinism, and tournament sanity checks.

### 3. The evaluation system finds failures before deployment

The engine is deterministic and cheaply cloneable. `ai_eval` uses paired maps
and swapped seats, reports win and terminal-state diagnostics separately, names
the exact player/map/speed profile, exposes macro-search review counts, and
prints artifact provenance. Promotion gates are based on wins rather than an
internal Elo label.

That instrumentation has caught several failures that an aggregate win rate
would hide:

- missing model files silently turning named learned agents into scripted ones;
- duel priors preventing `StrategicAi` from reaching its rollouts;
- a value function that is predictive but never changes the lane argmax;
- action features that are visible but reward the wrong causal direction;
- small-map gains that disappear or reverse on a larger Online game;
- score-share improvements that do not produce more victories.

The deterministic `Journal` is useful here too: it reports the actual rule,
candidate, and reason used by the controller, without pretending to be a
post-hoc natural-language explanation.

### 4. Search, evolution, and learned representations are useful laboratories

On the four-player 24×16 Standard benchmark, deeper/frequent macro search has
won controlled comparisons: `strategic_deep` beat `strategic` by about +45
Elo-equivalent in its pre-registered promotion run. The embedded evolved genome
also beat stock weights by +58 on that source profile. Those are real,
profile-scoped results.

The learning data surfaces are substantial even though they are not deployed:

- `obs_tensor` supplies 25 fog-honest spatial planes plus public/global values;
- `selfplay` exported tensors and terminal labels, `decision_features` made
  many more action consequences visible, and `action_space` encoded all 77
  action variants with destination context. All three fed the closed
  value-estimator studies and left the tree with them in #7455
  (`docs/closed/README.md`); `action_space` keeps the action-kind names;
- counterfactual and Q-data tools measure sibling actions without changing the
  source trajectory.

These tools have answered research questions. They have not yet produced a
learned controller that wins.

## Where it is failing

### 1. Production agents cheat on fog

`BasicAi` and stock production `AdvancedAi` still read the full `Game`, including
information a seated player cannot observe. The HTTP observation and spatial
tensor honor fog, but the incumbent policy does not consume either. The new
opt-in `AdvancedAi::fog_honest()` closes that architecture gap for a complete
major turn: it plans production, diplomacy, campaign, and tactics on one
turn-start fog-redacted world, carries controller-owned belief memory, and
replays only the resulting actions on the authoritative game. It is a
correctness implementation, not yet a strength-promoted replacement; the
incumbent remains unchanged until a paired deployment screen resolves the
cost. `advanced_belief_pressure` remains the narrower evaluator arm for
isolating the memory term inside stock `AdvancedAi`.

### 2. No learned policy ships

`tools/train_spatial.py` writes a PyTorch checkpoint that no Rust agent loads.
The scalar value-net trainer can write `evolved/valuenet.json`, but that file is
generated, untracked, and absent from the shipped tree. In a normal checkout:

| requested name | effective behavior |
|---|---|
| `neural` | champion-weight `BasicAi` |
| `policy` | champion-weight `AdvancedAi` |
| `strategic` | macro search evaluated by score share (`strategic_score`) |

Calling these names “learned agents” without stating the artifact is therefore
incorrect.

The next-step boundary is now implemented without changing that conclusion.
`tools/action_policy_train.py` trains a low-capacity, replica-aware pairwise
ranker from fresh `q_counterfactual` games, splits by independent game, and
refuses to write a candidate unless held-out BCE, fixed 0.70 abstention
coverage, and gated return lift all clear their declared bars. The reusable
`tools/action_conditioned_eval.py` consumes that artifact and refuses to open
an untouched external profile after a failed selection gate. Rust's optional
`valuenet::ActionPolicy` loader validates the same schema and returns to the
scripted expert for missing, malformed, tied, or low-confidence candidates.
This closes the reproducible action-conditioned training and safety boundary;
it does **not** promote a model or change the live controller. A fresh external
profile and a mirrored gameplay A/B remain required evidence for that separate
decision.

### 3. Predicting outcomes has not produced a safe action objective

The 25-feature value net uses full-state empire aggregates. Historical models
beat a constant predictor on grouped held-out games, but that establishes
correlation with eventual wins, not the consequence of a candidate action.

The tactical policy made the distinction measurable:

- With 25 features, 96% of evaluated tactical candidates left the value
  unchanged, so the learned layer mostly declined to act.
- A 34-feature vector raised action visibility from 44.5% to 86.1%.
- The resulting `policy_wide` agent then won only 14.2% against `advanced`,
  about −313 Elo-equivalent.
- It maximized enemy contact because contact correlates with strong empires
  pressing an attack in the training games. Chosen moves increased contact far
  more than the average legal move while losing material.
- Freezing exactly the two contact terms restored 50.0%, causally confirming
  the mechanism. It did not create an improvement.

The first learned advantage/ranking heads also failed to transfer across
profiles or confidence gates. Destination context can imitate which move the
scripted expert chose, but imitation and value prediction are not evidence that
the move wins more games.

### 4. Production rollout search optimizes the wrong endpoint

`ProductionSearchAi` won 45.0% against the scripted governor (9 paired-map
directions for, 21 against, sign p=0.0428). Replacing score share with the scalar
value net changed one game. Raising the horizon ceiling from 40 to 200 left 54
of 56 choices unchanged.

The evaluator can distinguish the builds and sees them after their payoff has
landed; it still ranks them worse than the hand-written sequencing. The failure
is the unresolved-game proxy, not simply a short horizon.

### 5. Search and evolution overfit their measurement profile

Results that passed at four players on 24×16 Standard did not transfer to the
recorded six-player 74×46, six-city-state Online benchmark:

| treatment | small Standard profile | 6p 74×46, 6 city-states, Online |
|---|---:|---:|
| evolved genome vs stock | +58, PASS | −9, inconclusive |
| `strategic` vs `advanced` | +117, PASS | −47, wins inconclusive; terminal score worse |
| cheap search vs `advanced` | +16 | −63, significant against |
| `advanced` vs `advanced_v1` | +114 | +207, PASS |

The final row shows that the larger profile can resolve a real difference; it
is not merely compressing every comparison. The completed 300-map confirmation
for `strategic` at the larger profile does not exist, so neither “search wins in
deployment” nor “search is a proven regression” is supported.

The live exhibition now rotates through 4–10 seats, matching stock map sizes,
map scripts, and flat/planet shapes. That makes any single-profile “strongest
agent” label even less defensible.

### 6. The search surface is narrower than the policy and often bypassed

The active gene vector is 47 entries, 40 of them until #1520. The policy
appetites and the policy-deck and dedication selectors stored beside it in
`Weights` are not genes. Research order, city roles, strategic gates, and many
tactical decisions are also outside the vector.

**Production valuation was the largest thing outside it, and is now partly
inside.** `AdvancedAi::production_value` is 1,014 lines that rank every
candidate build, every city, every turn. Measured on the body of that function:
**291 numeric literals, 93 of them distinct, and zero reads of `Weights`.** Not
one of the 40 genes reached a build priority, so no run of `evolve` had ever
tuned one, the macro search had never perturbed one, and every change to that
ranking had to be a hand-picked constant defended in prose. The tree already
said so about a single one of the 93 — `settler_price` exists because *"920 is
a hardcoded literal: not a gene, so no run of `evolve` has tuned it"* — without
noticing the other ninety-two.

#1520 adds seven category multipliers (`p_military`, `p_builder`, `p_trader`,
`p_building`, `p_district`, `p_wonder`, `p_project`) applied to the matching
arm's score, after the refusal sentinel so a gene tilts what a city wants and
never argues with what it may not build. Each defaults to 1.0 and the multiply
lands only on a positive score; the same `ai_eval advanced advanced_v1` run
built before and after is byte-identical across 24 games, so the default
genome — which `BasicAi::new()` and `AdvancedAi::legacy()` both carry — ranks
builds exactly as it did.

⚠ **This widens what can be searched. It is not a strength result and must not
be cited as one.** Whether the surface contains anything worth finding is an
open question, and answering it needs an `evolve` run against the win-based
gate, with a control that separates the wider surface from simply more
breeding.

### ★★★ The settler's price is not a live control surface

An eighth gene was implemented and then cut on its own evidence, which is worth
recording because it independently confirms a conclusion this document reached
from the other direction:

```
gene_census --games 96 --start-seed 93500000
  p_settler   stock 1.000  probe 4.000   97% identical   nearly inert
  p_building  stock 1.000  probe 4.000   30% identical   live
```

**Scoring the settler at four times its shipped value leaves 97% of games
outcome-identical.** `docs/EVAL.md` 2026-07-28 found production preemption a
null and diagnosed why: the settler is not blocked by losing a ranking, it is
blocked *before* the ranking is consulted — "no city at pop 2" on 23.8% of
seat-turns, a growth constraint no price can buy past. The census says the same
thing from the valuation side, on a different mechanism and different seeds.

It follows that `settler_price` and the 920 literal it scales are an argument
about a knob that barely connects, which is the more useful form of the
complaint that started this: the problem with the 93 literals was never only
that they are untuned. Some of them cannot matter.

The other seven probe live at 17–67% identical under the same treatment, so
none of them ships silent — which is the standing complaint two paragraphs
below.

An older report said “11 of 48 genes” were silent, but the implementation's
vector had 40 entries when that was written — 47 since #1520 — and that
report's table names only ten. Treat the ratio as
a historical bookkeeping error, not a current genome fact. The supported
finding is narrower: causal probes have found multiple parameters that do not
change the sampled `AdvancedAi` games, often because the live hierarchical path
bypasses the `BasicAi` consumer. Silence on a finite sample is not proof of
global inertness.

Standalone evolution still has an objective problem. Score share is cheap and
correlated with winning, but controlled changes have improved score
significantly without changing wins. Direct win-rate selection is too noisy for
its cheap per-genome fitness estimate, so its separate win-based promotion gate
remains essential.

The continuous league no longer shares that mistake: parent choice, niche
elites, and retirement now use conservative Wilson bounds on outright wins at
the current round's exact table size, with placement Glicko only breaking a
tie. Retained raw matches backfill old rosters without assigning an invented
size to older aggregate history. On the production log, mixed-history evidence
would breed `advanced_evolved` then `advanced`; exact six-player evidence ranks
`g28-28` 12/33 (22.2% lower bound), `g676-58` 5/12 (19.3%), then `advanced`
7/27 (13.2%). That aligns the objective; it does not yet establish that the
next offspring generation improves.

### 7. Search is not live-validated and is materially more expensive

One `StrategicAi` among five scripted seats measured about 6.4× the all-scripted
game-turn cost on three early-game seeds; an all-searching fleet measured about
29×. That makes a single offline entrant feasible, not free. The shipped roster
keeps it as a `league_only` anchor so the league can compare against an axis
breeding cannot create without putting that unresolved cost/strength trade into
the exhibition.

The retired `joint-tactics` experiment's original structural probe overstated
its headroom because it reconstructed the lane pass under the doctrine in
force; the live lane pass used the unchanged base genome. Against that corrected
comparator, a deployment-profile run on 20 mirrored 6p 74×46 Online maps split
**every map**: 20/40 wins per arm, +0 Elo-equivalent (95% −148 to +148). The
search changed only 10/268 eligible rollout reviews (3.7%) while evaluating 28
branches rather than the sequential policy's 11. That interval did not justify
buying the extra rollout compute. The gene and its evaluator arms were removed
on 2026-08-25; production remains sequential.

### 8. Internal ratings are not external strength

League Glicko and tournament Elo compare agents inside CIVVIS. Difficulty
handicaps test how the same internal controller responds to bonuses; they do not
calibrate it against a human or Firaxis' AI.

The first external rung now exists, and it is small. The separate Civilization
VI Lua controller **beat Settler on 2026-08-16** — `CIV6_LADDER.md` rung 1,
run `civvis-20260816T054344Z`, a victory event naming our own team at turn 251
of a configured 250-turn game — and won again the same day. That is a real
external datapoint and it is the weakest rung of eight, on the difficulty where
Firaxis' AI receives no bonuses at all. Two wins in the 119 attempts since
2026-08-10 is not yet a capability, and Settler says nothing about Prince. The
external ruler now reads one notch above zero; it is still not calibrated.

The fixed-profile, fixed-anchor tournament ledger now gives internal versions a
replayable longitudinal baseline: compare the order-independent direct Elo and
its pair-score interval against `advanced_v1` at the same game count and under
the profile-bound `advanced / advanced_v1 / basic / random` controller roles.
The canonical 40-game ledger records `advanced-20260730` at direct 1708.2
against the 1500 anchor from a 31/40 pair score (95% Elo 1588.7–1841.0); its
order-sensitive online path is separately labelled 1588.5. The rules
fingerprint, four-player 60×38 Standard profile, source-pinned anchor, raw
games, and immutable controller identities make that number replayable rather
than portable to a different experiment. This fixes an internal measurement
problem; it does not supply the missing external rung.

Claims such as “world-class,” “superhuman,” or “three times stronger” are not
supported. The defensible form is always: agent A beat agent B, on a named
profile, under a named decision rule.

## 2026-07-31 ranked intervention audit

The first implementation set ranked envoy acquisition first, strategy
commitment second, and a cross-profile promotion gate third. The ordering came
from replicated headroom rather than code aesthetics: suzerainty has the
largest oracle win-rate ceiling, and the deployment evaluator records 2–3
unanchored midgame plan changes per seat-game.

Both direct hypotheses were implemented behind independent evaluator arms and
then rejected as defaults. Influence infrastructure and influence-aware policy
selection increased the named resource in some compact samples, but component
controls could not attribute the promising deployment direction to either
mechanism. Corrected trigger-scoped commitment reliably reduced churn and
pointed +26 on compact and +35 at deployment, but both 20-map results were
inconclusive; deployment therefore failed the strength gate. These are useful
bounded results: more envoys are not automatically worth their opportunity
cost, and less plan motion is not yet established as stronger adaptation.

The systematic item did survive. `ai_eval --matrix` now requires a strength
PASS on the six-player Online deployment and no statistically established
regression on the compact Standard safety profile. Insufficient evidence fails
closed, both profiles run concurrently under one job budget, and matrix mode
owns all outcome-affecting profile flags. This closes the specific process hole
that allowed compact-only gains to acquire unqualified “stronger” labels.

A fresh 40-map comparison of retained `advanced` with `advanced_v1` on that
nine-city-state, randomized-civilization deployment profile was itself
inconclusive: 47.5% (−17 Elo-equivalent, 95% CI −124..+89). That does not erase
the recorded +207/PASS result on the older six-city-state fixed-roster profile,
but it does prevent a profile-independent “top-tier” claim. The strongest
supported conclusion is that `advanced` remains the production incumbent and
no tested replacement cleared the deployment gate.

## Superseded ranking (2026-07-30): next priorities

*Superseded — kept as the record of what was believed and why. The live
ranking is [`docs/ROADMAP.md`'s ranked objectives](ROADMAP.md#objectives-ranked-2026-11-27).*

The first of the three rankings this file accumulated. Items 1–4 were
re-expressed by the two rankings after it; item 5, external calibration, was
not, and is item 4 of the current list.

1. **Fog-honest major controller.** Extend the bounded belief-pressure use into
   a major civilization that consumes the existing observation, memory, and
   belief surfaces end-to-end. This is the largest remaining rules-integrity
   gap and creates honest uncertainty for every later policy improvement.
2. **Action-conditioned return with external-profile calibration.** Expand the
   counterfactual Q/advantage corpus well beyond the current 52-game sample,
   reserve the deployment profile as an untouched calibration set, and require
   selective abstention when the model is out of distribution. Do not greedily
   maximize another state-outcome correlate.
3. **Cost-aware expansion search.** Expansion is the second replicated oracle
   ceiling, but seven decision treatments failed because the oracle removed
   settler production and population costs. The evaluator-ready
   `advanced_coupled_expansion` arm now values the full paid
   build-settle-payback sequence; its disjoint outcome screen is still pending.
4. **Policy-deck transfer confirmation.** The existing live deck, not the new
   influence terms, produced the clearest direction in the envoy decomposition.
   Its first 20-map matrix scored 53.8% (+26) at deployment with 52.1% terminal
   score, while compact safety was inconclusive rather than harmful. Extend the
   same pre-declared seed prefix until the anytime gate resolves; promote only
   if deployment passes and compact continues not to retain the incumbent.
5. **External calibration.** Complete retained games against Firaxis' AI and
   humans with named settings. Internal Elo remains an internal ruler.

For implementation details see `docs/AI_GUIDE.md`; for the run-by-run evidence
and its corrections see `docs/EVAL.md`; for the rating/seating contract see
`docs/closed/LEAGUE.md`.

## 2026-07-31 full-prefix resolution

The fixed-prefix follow-through strengthens the audit's negative conclusion.
Neither a 120-map direct envoy-production treatment nor a 300-map live-policy
control cleared the unchanged matrix rule. Both pointed +30 Elo-equivalent on
deployment, and the envoy treatment raised deployment envoys from 14.3 to 19.3
and suzerainty share from 0.41 to 0.70, but both Wilson lower bounds still
included 50%. Strategy commitment regressed over 120 maps, and champion-weight
commitment regressed sharply. Stock `advanced` therefore remains the production
incumbent by failed-replacement logic, not by a claim of universal superiority.

The work also found a measurement defect with direct implications for future
research: extending `--pairs` used to move the deployment seed prefix because
the profile offset depended on sample size. Matrix profile seeds now have a
constant stride. Effective controller aliases and champion consumption are also
canonicalized through the same table used by construction; strict evaluator
construction now fails closed on degraded artifacts, and effective self-play
also fails closed in promotion mode.

## Superseded ranking (2026-07-31): next ranked work after the identity implementation

*Superseded — kept as the record of what was believed and why. The live
ranking is [`docs/ROADMAP.md`'s ranked objectives](ROADMAP.md#objectives-ranked-2026-11-27).*

Superseded by the turn-frame ranking immediately below, which says so in its
own closing line.

The former first item is now landed: every selectable arm has a typed
`AgentSpec`, evaluator preflight prints its actual comparison axes, and an
unlabelled multi-axis result cannot start. The remaining work should build on
that boundary rather than re-running the old stringly comparisons.

1. **Separate discovery from confirmation effect sizes.** Treat a promotion run
   as a decision, not an unbiased estimate: record its result as discovery and
   use disjoint, pre-registered confirmation maps for the reported effect size.
   This is R3 in `EVAL_INTEGRITY.md`.
2. **Test one rational composite, pre-registered.** Combine the live policy deck
   with direct envoy production, because the two controls independently moved
   deployment outcomes and the latter demonstrably moved the resource. Use new
   stable, disjoint 300+ map prefixes, preserve compact safety, and record build
   opportunity costs. Mark it as a deployment comparison; do not attribute its
   outcome to either component or run a parameter sweep on the confirmation
   seeds.
3. **Build a fog-honest major controller.** Extend the now-tested bounded
   belief-pressure surface into a major civilization that consumes observation,
   memory, and belief end-to-end. This remains the largest rules-integrity gap
   and is prerequisite to honest learned policies.
4. **Validate a fresh action-conditioned candidate.** The trainer, artifact
   loader, and selection gate now exist; the remaining work is data collection
   on disjoint profiles and the mirrored gameplay A/B. Keep deployment
   untouched until selection passes, and fall back to scripted play outside the
   supported distribution. A state-value argmax is not an action-value policy.
5. **Screen the full expansion investment.** The bounded
   `advanced_coupled_expansion` treatment now models settler production,
   population, escort, travel, settlement, and payback together. The oracle
   ceiling is large, but seven city-target treatments failed because the oracle
   removed those costs; only a disjoint gameplay screen can decide whether the
   paid policy earns promotion.
6. **Price strategic search on deployment.** Compare the searching controller
   with a genome-matched sequential control and keep it out of the live league
   unless its measured gain justifies its roughly 6.4× turn cost.

## Superseded ranking (2026-07-31): ranked next work after the turn-frame repair

*Superseded — kept as the record of what was believed and why. The live
ranking is [`docs/ROADMAP.md`'s ranked objectives](ROADMAP.md#objectives-ranked-2026-11-27).*

The direct ancestor of the current list: items 2, 4 and 5 survive there, items
1 and 3 have since been answered, and the resolution of each is recorded at the
top rather than here.

The current-main battlefront follow-up froze the already-promoted observation
boundary for one major turn. The opt-in `AdvancedAi::fog_honest()` arm now
extends that boundary across the complete major turn; it does not yet prove a
strength gain or change the incumbent/champion distinction. The next work
remains ordered by the largest remaining decision risk rather than by how local
the next code edit is:

1. **Separate discovery from confirmation effect sizes.** Keep promotion as a
   decision and quote effect sizes only from a disjoint, pre-registered
   confirmation prefix.
2. **Test one rational composite.** Evaluate the live policy deck plus direct
   envoy production on new stable deployment and compact prefixes, preserving
   the matrix gate and recording build opportunity costs.
3. **Screen the fog-honest major controller.** Run the opt-in arm on disjoint
   compact and deployment prefixes, measure replay refusals and throughput,
   and promote it only if the matrix gate pays for the information boundary.
4. **Validate a fresh action-conditioned candidate.** Use the new trainer and
   fixed-threshold evaluator on disjoint action corpora; do not tune coverage
   on the deployment profile, and do not integrate a candidate before the
   mirrored gameplay gate.
5. **Search full expansion investment, then price strategic search.** Model
   production, population, travel, settlement, and payback together; retain
   expensive macro search unless a genome-matched deployment comparison pays
   for its measured turn cost.

This supersedes the ordering immediately above: evaluator trust comes first,
and the now-resolved policy/envoy prefixes justify one bounded composite before
broader search.

## 2026-08-01 settlement-site intelligence

The shared production `AdvancedAi` path now prices the city a settler is trying
to reach rather than treating every legal plot as an interchangeable founding
opportunity. The default scorer gives early ring-one food extra weight,
explicitly rewards freshwater, keeps production and resource value, and looks
ahead to the strongest Campus, Industrial Zone, Commercial Hub, Harbor, Holy
Site, and Theater Square adjacency opportunities around the prospective center.

It also subtracts known operational risk: visible military attack envelopes,
nearby visible enemy cities and barbarian camps, isolation from the existing
empire, and the movement cost and visible threat exposure of the actual route.
Settlers refuse a visible direct attack tile, try a lower-risk progress step,
and re-plan rather than founding on a newly exposed tile. The behavior is on
for `advanced`, weighted/targeted Advanced variants, and the StrategicAi
controllers through their shared constructor; the historical `legacy` control
keeps the old score.

This closes the local site-selection and transit-safety gap. The remaining
economic question is now isolated behind the evaluator-only
`advanced_coupled_expansion` arm: it charges production, population cost,
escort availability, travel, founding lag, visible safety, and city payback
before a Settler can win a queue. The arm is deliberately not in production and
has no outcome claim until a disjoint screen resolves it.

## 2026-08-17 coupled expansion is a paid evaluator treatment

The previous expansion score treated a legal Settler as a large fixed prize and
left the real trade implicit. `AdvancedAi::coupled_expansion` now routes the
adaptive Expansion lane through strategic production and prices one legal
Settler as a bounded investment. Its score uses the existing settlement
forecast for the first four jobs, then subtracts the exact remaining Settler
production, the population point and recovery interval, estimated travel time,
escort availability, visible settlement safety, and the founding lag. A
90-standard-turn payoff horizon closes late candidates that cannot earn back
the investment.

The implementation does not clone terminal games or grant a free city; the
closed `expansion_investment` experiment remains the higher-cost terminal
counterfactual validation harness. `advanced_coupled_expansion` is registered
as a typed evaluator arm and is **off in production**. The focused tests pin the
dispatcher seam, a legal early paid candidate, and rejection when the remaining
turns cannot cover founding and payback. A replicated gameplay result is still
required before promotion.

## 2026-08-10 the live-bridge repair bundle does not transfer to native play

`AdvancedAi::enable_live_bridge` carries 41 measured repairs, and the doc
comment on each one is unusually convincing: an army admitted as a clique at
`command_radius` and then judged at half of it, clearing its own muster gate on
5 of 85 turns; a siege that walks away from a city at 25 hp and hands the
defender 200 hp of healing back; a relief column that marches at the besieger
nearest *itself* rather than the one killing the city; an army target already
reading satisfied on 94 of 188 war turns.

Every one of them is gated "live-bridge only", and the stated reason is always
versioning: the frozen `advanced_v1` anchor and the recorded ladders have to
keep running the controller they were rated with. Nothing in the tree ever
claimed the repairs were *wrong* natively — only that turning them on would
move a rating anchor.

**So the bundle had never been priced against `advanced`.** `live` has only ever
been compared with its own `live_without_*` ablations, and each of those holds
one flag off inside a bundle that still contains the other forty. That measures
a link. It cannot measure the chain against no chain at all, and the repairs are
serially coupled — readiness gates the march, the march gates the siege, the
siege gates the capture, and the army target decides whether there is anything
to march with.

`advanced_synergy` is the 37 of those repairs that fix a CIVVIS defect rather
than encode a rule of Firaxis' game, applied to the stock production
controller. `live_trader_route_adapter`, `live_religious_purchase_guard` and
`solvent_faith_army` are excluded as Firaxis semantics. The war (23) and economy
(14) halves are separate arms so the composite's interaction is measured rather
than assumed.

| arm | compact-standard | deployment-online |
|---|---:|---:|
| `advanced_synergy_war` (23 repairs) | −47, sign p = 0.0007 | −85, sign p = 0.0000, RETAIN |
| `advanced_synergy_war`, replication | −44, sign p = 0.0005 | −72, sign p = 0.0004, RETAIN |
| `advanced_synergy_economy` (14 repairs) | −31, sign p = 0.0488 | −65, sign p = 0.0005 |
| `advanced_synergy` (all 37), discovery | −60, sign p = 0.0000 | −129, RETAIN |
| **`advanced_synergy`, CONFIRMED** | **−76** (95% CI −140..−13) | **−108** (95% CI −172..−43) |

⚠ **Quote the confirmed row.** A promotion run is a decision, not an unbiased
estimate: the discovery effect size is conditioned on having fired the gate and
is biased away from parity. The confirmed row is `--confirm` on seed prefixes
disjoint from discovery, and it is the one that is quotable — this is R3 in
`EVAL_INTEGRITY.md` doing its job, and note that it moved the compact estimate
*further* from parity (−60 to −76) and the deployment estimate *toward* it
(−129 to −108). The direction of the bias is not knowable in advance, which is
why the disjoint prefix is run rather than reasoned about.

On the confirmation prefixes the multi-profile gate reads **0/2 profiles
cleared**: both profiles now retain `advanced` outright rather than one
retaining and one landing inconclusive.

The war replication is a disjoint seed prefix (86000000 against 83000000) run
after #1512 landed, which changed `remembered_objective_strength` — a repair
this half carries. Giving a never-seen city the conservative floor instead of
the `hostile <= 0` sentinel is worth something (−85 to −72) and is nowhere near
parity. Two independent prefixes, same direction, both significant.

⚠ Seed bookkeeping, recorded because this document has been wrong about a seed
stream before: the war replication was launched at base 86000000 while the
composite confirmation's *deployment* profile also derives 86000000 (base
85000000 plus one `MATRIX_PROFILE_SEED_STRIDE`). The numeric ranges overlap.
No games are shared — the war replication's 86000000 prefix is the four-player
24×16 compact profile and the confirmation's is the six-player 74×46 online
one, so the same integer seeds generate different maps under different rules —
but the two runs should not be described as drawing from disjoint *streams*,
only as measuring different arms on different profiles.

```
ai_eval advanced_synergy advanced --matrix --pairs 120 --seed 81000000
  compact-standard    41.5% (95% Wilson 33.0..50.4)   direction 15 / 53 / 52
  deployment-online   32.3% (95% Wilson 24.6..41.1)   direction 11 / 42 / 67
  multi-profile promotion gate: RETAIN advanced — cleared 1/2 profiles

ai_eval advanced_synergy advanced --matrix --pairs 120 --seed 85000000 --confirm 81000000
  compact-standard    39.2% (95% Wilson 30.9..48.1)   direction  8 / 61 / 51
  deployment-online   35.0% (95% Wilson 27.1..43.9)   direction 15 / 44 / 61
  multi-profile promotion gate: RETAIN advanced — cleared 0/2 profiles
```

**Both halves lose independently and the damage is close to additive**
(−85 and −65 against a composite −129 at deployment; −47 and −31 against −60 on
compact — halves and composite compared at discovery, the only prefixes on
which all three were run). There is no single villain to bisect out and no destructive
interaction between them: the bundle is not one bad repair poisoning thirty-six
good ones.

### Where the loss actually shows up

At deployment the arm is not out-expanded — cities land at 6.25 against 6.31,
population 73.6 against 74.7. It is out-*developed*:

| | `advanced_synergy` | `advanced` |
|---|---:|---:|
| districts | 27.0 | 24.1 |
| buildings | 75.9 | 94.1 |
| builders | 2.39 | 4.08 |
| gold | 216.0 | 727.6 |
| military | 749.7 | 1030.0 |
| science victories | 47 | 127 |

More districts, fewer buildings, 3.4x less gold, and a smaller army. The
economy is being spent on district and housing infrastructure it cannot fund,
and the military that infrastructure was supposed to pay for is smaller, not
larger.

### What this is evidence of

This is §5 above — results overfitting their measurement profile — with an axis
that matters more than map size: **regime**. Nearly every measurement quoted in
those doc comments comes from a live Civilization VI bridge run
(`civvis-2026…Z`), where CIVVIS issues orders into Firaxis' engine and reads
Firaxis' economy. The native engine is a different decision problem, and a
repair validated in one does not transfer to the other.

`muster_at_command_radius` states the mechanism against itself: it trades an
army that never advances for one that advances spread over six hexes and "can
be defeated in detail". Natively that trade loses.

⚠ This does **not** say the deployed Civilization VI agent is carrying harmful
changes — it is playing a different engine, which is exactly the point, and no
measurement here reaches it. What it does say is that the "live-bridge only"
gating, adopted as versioning conservatism, turns out to be load-bearing on
strength grounds as well, and that promoting any of these repairs into the
native controller on the strength of its doc comment would have cost real Elo.

The arms are eval-only and nothing in the shipped tree changes. Two guards keep
the bundles from drifting apart:
`engine_repairs_are_the_live_bridge_minus_the_firaxis_semantics` asserts the
flag-level partition and `engine_repair_tags_partition_the_bridge` asserts it
for the tag lists `differing_axes` reports.


## 2026-08-11 what the production controller is now known to be worth, flag by flag

`AdvancedAi::new()` routes through `promoted_policy_envoy`. Historically that
constructor turned on thirteen behaviours, while `configured` turned on ten
more for every non-`legacy` agent. Before this audit, **all twenty-three shared
one composite number** between them — the 2026-08-01 promotion. That is the
condition that let a component costing forty-one Elo ship and sit unnoticed
for ten days. The 2026-08-17 cleanup now leaves the two confirmed null arms at
their configured defaults; the evaluator and live bridge still expose them
explicitly so their negative evidence remains reproducible.

Each was priced by **withholding** it and running the paired evaluator at the
deployment shape. The table is the current state; `docs/EVAL.md` has the runs.

| flag | measured | status |
|---|---|---|
| `city_target_floor = 6` | **−41 Elo** (matrix PASS, 400 pairs, seed 8600000) | **REMOVED** #1504 |
| `settlement_safety` | **+31 Elo** (65/101, p=0.0064) | keep, now measured |
| `settler_commit` | **+30 Elo** (60/95, p=0.0061) | keep, now measured |
| the four war flags together | +32 / +34 at all-six victories; **+13, p=0.47 on the gate** | gate REJECT, off |
| ├ `siege_muster` + `home_defense` | +21 selected → **+15, p=0.18 fresh** | gate REJECT, off |
| └ `tactical_strategy` + `unit_objective_memory` | +11, p=0.32 | null |
| `plan_city_target` | null (64/64, p=1.0000) | keep |
| `bounded_recovery` | null over 600 maps, two seeds | **removed from production 2026-08-17**; live bridge/evaluator arm retained |
| `envoy_infrastructure` | null at 800 games | **removed from production 2026-08-17**; evaluator arm retained |
| `deny_leaders` | near-inert — **370 of 400 maps unchanged** | keep |
| `battlefront_observation` | null (49/56, p=0.5584) | keep |
| the four economy flags together | null (79/87, p=0.5871) | keep |

**Two of twenty-three were worth measuring and one was actively harmful.** The
rest are nulls or near-inert. That is the honest shape of this controller: it is
not a stack of small wins, it is a stack of small nothings with one liability in
it, and the liability was found only because every part was priced separately.

### 2026-08-17 measured-null cleanup

The production constructor now keeps the confirmed nulls out of the stock
controller. `envoy_priority` remains on because it is the actuation mechanism
that can reserve a legal Diplomatic Quarter → Consulate → Chancery stage;
`envoy_infrastructure` was only the netless valuation term around that path.
`bounded_recovery` remains available to `enable_live_bridge` and explicit
evaluator bundles, but `advanced_without_bounded_recovery` resolves to
`advanced` and fails closed as a historical alias. This removes measured-null
work from every ordinary production turn without erasing the controls or the
600/800-game negative records that justify the decision.

### The four traps this audit walked into, so the next reader does not

1. **`AdvancedAi::new()` plus a flag is usually a no-op.** The constructor
   already sets most of them, so an "add" arm is byte-identical to the control
   and reports a clean, meaningless null. **Withhold, never add.** Three arms in
   `elo.rs` had this defect and now fail closed as self-play.
2. **`ai_eval --city-states` defaults to zero.** Any arm acting through minors —
   envoys, influence, suzerainty, the Diplomacy lane — measures nothing on the
   stock profile. `ai_eval` now warns; the promotion matrix does seat them.
3. **`ai_eval`'s defaults are not the deployment, and can flip an effect's
   sign.** `d_holy` measured +20 Elo at 4p 24x16 (52.9%, 95% CI 50.1%..55.7%,
   1200 maps, seed 4400000, PR #1469) and parity at the shape the exhibition
   runs (+2, CI −46..+50, 400 maps, seed 5900000); it shipped and was reverted
   the same day, PR #1491. Gate on the deployment shape from the first run, or
   name the profile in the claim.
4. **A composite gate licenses the composite, never its parts.** The eight-flag
   remainder read +9 net (CI −25..+43, 400 maps, seed 9300000) and contained a
   war half at +32 (97/60, p=0.0039, seed 10800000) offset by an economy half at
   −7 (79/87, p=0.5871, seed 10700000). Bisect before concluding a group is inert.

### What the audit says about where strength is not

Every motion symptom `audit` reports was chased and none converted: a settler
idling two hundred turns on foundable ground (~5 Elo, unresolvable), ninety-four
circling warriors (1.21% of unit-turns), and an army standing unfortified on
7.73% of unit-turns declining a free +6 defensive strength (**−2 Elo, resolved
null over 72 discordant maps**). **`audit` is an excellent defect detector and a
poor value estimator** — a large symptom is a reason to look, never a reason to
expect Elo.

The same holds for the genome. Eight of its forty genes cannot change a game at
all (`src/bin/gene_census.rs`), the roster's winners are worse than the
incumbent when copied (46.9%, 95% CI 42.6%..51.3%, Elo −22, 500 maps, seed
5000000, PR #1486), and `docs/GENOME.md`'s conclusion stands: no
parameter tune has ever promoted. **The only gain in this audit came from
deleting work, not adding or re-weighting it.**

### The victory-set question the audit raised is settled (2026-08-14)

The promotion matrix ran **three of six victory conditions**
(`science,culture,domination`, hard-coded since #658) on both children, so
religious, diplomatic and score victories were invisible to it, and it produced
two recorded divergences from the deployment configuration: `d_holy`'s
three-victory read said −44 Elo where the deployment set says parity (#1491),
and it retained a war-flag withhold that replicated +32/+34 where the
exhibition plays (seeds 10800000/11000000). The question was settled on its own
evidence, not for a treatment that wanted it: the **Strength** child
(`deployment-online`) now plays all six victories — the estimand it certifies
is deployment, so its games must end every way a deployment game can — while
`compact-standard` keeps the three-victory set for its measured ~23% higher
decisive-map rate, which is exactly what a NoRegression tripwire should buy.
The full decision, its cost, and the single pre-registered corrected-gate
re-run (the war half, seed 17000000, terminal decision rule) are in
`docs/EVAL.md` (2026-08-14, "the Strength profile now plays the deployment's
victory set"). Prior verdicts stand as decisions of the instrument that made
them.

That pre-registered re-run has since answered: **PASS** — deployment-online
55.5% (Wilson CI 51.5%..59.4%), Elo +38 (CI +10..+66), sign p=0.0000,
e-process crossed at map 57 (600 pairs, seed stream 18000000), compact-standard
no-regression ACCEPT with direction *for* the withhold (167/123, p=0.0114).
The four war flags (`siege_muster`, `home_defense`, `tactical_strategy`,
`unit_objective_memory`) left `promoted_policy_envoy` on 2026-08-14; their
withhold arms are aliases of `advanced`, the re-addition treatment is
`advanced_war_half`, and the anchor is untouched (compatibility re-pin). The
count of production behaviours priced by removal rises to two shipped removals
(`city_target_floor` −41, the war half ~+32..+38 across 1,400 pairs on three
disjoint seed streams; see `docs/EVAL.md` 2026-08-14, "the war half leaves the
shipped controller").

## 2026-08-17 end-to-end fog-honest major

The first complete fair-play controller now exists as the opt-in
`AdvancedAi::fog_honest()` arm. At the beginning of a major turn it refreshes
the controller-owned `BeliefState`, opts into persistent player map memory,
and creates one disposable planning world from current visibility plus those
last-known tiles. Hidden foreign units are absent; unseen terrain is an
explicit unknown prior; and a foreign City Center is represented only by its
last-seen owner, health, walls, and displayed combat strength. Production,
diplomacy, campaign selection, and tactics all consume that same world. The
action tape is then replayed against the authoritative game, where hidden
blockers and combat remain the legality authority.

This closes the architecture gap without silently changing the incumbent.
The strict evaluator now exposes the arm as `fog_honest`, and its first
deployment-shaped screen (20 paired maps, seed prefix `920000..920019`) made
the decision explicit: stock `advanced` retained the strength gate. The
fog-honest arm scored 15.0% (95% Wilson CI 5.2%..36.0%), with the incumbent
favoured on 15 of 20 map directions. The matched compact-standard screen
(20 pairs, `910000..910019`) was exactly neutral at 50.0% (95% Wilson CI
29.9%..70.1%) and therefore inconclusive; deployment is the required strength
profile, so the arm is not promoted into the incumbent. Focused tests prove
redaction, invariance to unseen enemy
movement/health changes, stale-city reference cleanup, and a short two-major
replay. The next useful work is to improve fair-play economic planning before
re-running the gate, not to relabel this negative screen as a promotion.

## 2026-08-17 the great-work veto outranks the treatment that pays for great-work buildings

★★★★★ **Unpriced, and it makes an existing measured null unattributable.**

`production_value`'s `Item::Building` arm opens with a hard veto
(`src/ai/advanced.rs:18482-18489`): any building carrying a great-work slot
returns `-10_000.0` when a `victory_target` is set to anything other than
Culture. Roughly 115 lines later the same arm pays `CULTURE_BUILDING_DEBT` to
Theater Square buildings whose district is already standing (`:18597`).

Every Theater Square building except `marae` has great-work slots
(`data/buildings.json`: amphitheater `writing:2`, art_museum `art:3`,
archaeological_museum `artifact:3`, broadcast_center `music:1`, film_studio
`music:1`). So on any seat with a non-Culture target the veto returns first and
`culture_building_debt` cannot fire for the buildings it exists to buy. The
treatment is live only on an untargeted seat (`AdvancedAi::new()`), which is
what `advanced` is in the evaluator — so the arm measures the mechanism, while a
targeted deployment gets none of it. **Any reading taken from a targeted seat is
a reading of the veto, not of the treatment**, and the two are not currently
distinguished anywhere.

Two further consequences, both unmeasured:

1. The veto is keyed on the great-work slot rather than on the district, so it
   also refuses `national_history_museum` — a **Government Plaza** building
   (`data/buildings.json`, `great_work_slots: {any: 4}`). A science-targeted
   seat declines a Government Plaza building because a culture lane it is not
   playing would have wanted it. Whether that is intended is not recorded.
2. The veto is total rather than a discount, so a targeted seat builds no
   Amphitheater at any price, and the Amphitheater is also the civic-yield
   building on that district.

This bears directly on the objective list, because #1871 made Culture
selectable: a Culture-targeted seat is the *only* configuration in which either
mechanism has ever been able to act, and none of the 307 recorded ladder
attempts ran one.

**Do not tune this.** It needs an arm and a pre-registered run, not a judgement:
price the veto's district-vs-slot key (`advanced_great_work_veto_by_district`)
against stock on the deployment profile, and re-read `culture_building_debt` on
a Culture-targeted seat where it can actually fire. The measurement route and
its integrity rules are in `docs/EVAL.md`; the standing prior on this ledger is
that most such repairs measure null.

## 2026-08-17 the `live` evaluator arm is five flags short of the agent that plays

★★★★★ **The one comparison that is supposed to be exact, is not.**

`AdvancedAi::enable_live_bridge` carries an explicit instruction
(`src/ai/advanced.rs:4349`):

> ⚠ ADD NEW BRIDGE FLAGS HERE, not in the binary, or the arm silently stops
> matching the deployment

Five flags are set in the binary. `src/bin/civvis_orders.rs` calls
`enable_live_bridge()` and then turns on five more:

| flag | in `LIVE_TREATMENTS` | has a `disable_*` twin |
|---|---|---|
| `parallel_settlers` | no | **no** |
| `host_settler_pop` | no | **no** |
| `explore_dead_targets` | no | **no** |
| `explore_commit` | no | yes |
| `bank_envoys` | no | yes |

`enable_live_bridge` turns on 68 flags and `LIVE_TREATMENTS` has 68 rows, so the
registry test `live_bundle_and_registry_agree` (`advanced.rs:27912`) passes — it
walks the *bundle*, and a flag set outside the bundle is invisible to it. The
test enforces the rule only against people who already followed it.

Three consequences, all unmeasured:

1. **`elo.rs`'s `live` controller is a different agent from the one that plays
   Civilization VI.** It is sold as the deployment's twin and is five flags
   short of it. Every `live` vs `live_without_*` reading is therefore taken
   against a base that is not the deployment.
2. **None of the five can be withheld.** `--without` resolves against
   `LIVE_TREATMENTS` (#1884), so these five ship unpriceable — the same defect
   the eleven missing control arms had, one level up.
3. **The per-run provenance line under-reports the deployed configuration by
   five**, so a ladder row's own record of what it ran is incomplete.

**The remedy, and why it is not a one-line move.** Registering them means
writing three new `disable_*` methods, adding five `LIVE_TREATMENTS` rows,
bumping the array to 73, and moving the five `enable_*` calls out of the binary
into the bundle. The deployed agent does not change — the same flags end up on —
but the **`live` arm does**, by gaining the five it should always have had.
That makes prior `live`-arm readings non-comparable with later ones, which is a
decision to register rather than a change to slip in: rows either side of it are
not comparable, and the entry that makes the move should say so in `docs/EVAL.md`
the way every other identity change here does.

Recorded now because #1884 has just made the eleven *registered* treatments
withholdable, and these five are what is left.

## 2026-08-17 discovery and confirmation prefixes are now mechanically disjoint

The evaluator already labels a gate-selected point estimate as a `DISCOVERY
ESTIMATE` and a later `--confirm` run as `CONFIRMED`. The remaining integrity
hole was the word *disjoint*: before this repair the guard rejected only an
identical base seed. A discovery run on `1000..=1049` could therefore be
"confirmed" on `1025..=1074`, reusing half the selected maps while claiming an
independent estimate.

`ai_eval` now checks the full inclusive `[seed, seed + pairs - 1]` intervals,
rejects any overlap, and fails closed if either endpoint would overflow `u64`.
Matrix mode applies the same check before adding its fixed compact/deployment
stride, so both profile streams inherit the separation. The focused evaluator
tests cover adjacent prefixes, partial overlap, same-base confirmation, and
overflow; a CLI smoke run exits before starting a game on an overlapping pair.

The confirmation estimate remains the quotable number. A pooled point estimate
would still contain the discovery prefix selected on the gate, so it is not
printed as a headline unless per-map results are retained for a separate,
explicit diagnostic.

## 2026-08-17 the action-conditioned policy boundary is now reproducible

The repository now has one path from a fresh causal corpus to a safely
reviewable candidate. `tools/action_policy_train.py` retains all four matched
doctrine returns as pairwise posterior targets, keeps train/selection games
disjoint, and refuses to emit an artifact when held-out BCE, fixed-threshold
coverage, or gated lift fails. `tools/action_conditioned_eval.py` enforces the
same 34-state + 133-action schema and will not inspect an untouched external
profile after selection fails. `valuenet::ActionPolicy` validates the emitted
schema and abstains on malformed, tied, or low-confidence candidate sets.

This is an infrastructure completion, not a strength claim: no policy file is
embedded, no default AI loads it, and the incumbent remains scripted. A future
fresh external screen and mirrored gameplay A/B must earn promotion; the
rejected historical Q corpora remain closed.

## 2026-08-24 the fog-honest gap is execution, not economic judgement — and a repair that lost

★★★★★ **The premise this work started from is refuted by its own first
measurement.** The section above closes the fog-honest screen by naming its
successor — *improve fair-play economic planning before re-running the gate* —
on the reading that a controller collapsing to 15.0% must be one whose
economics fall apart without omniscience. Nothing had ever checked that. The
first instrument that does says the economics are close to intact and the
damage is somewhere else.

`fog_planning` (a closed experiment executable, no longer in the tree) is two
readings, both at the standard screen's
own shape — six majors, 74x46 continents, nine city-states, Online, 250 turns —
so they describe the world the ledger measures in.

### The matched-state decision diff

A control game is played with every major on the deployment controller. At
sampled turns the world **and the acting seat's controller** are cloned twice;
one clone takes its turn normally, the other takes the same turn with
`fog_honest` on. Both start from a byte-identical state, so every difference
between the two action tapes is the information contract and nothing else. The
source line runs with `set_fog_memory(true)` deliberately: a real fog-honest
game turns remembered tiles on at its first turn, and a clone that switched
memory on at turn T would meet `fogged_clone` with an empty memory and read
every explored-but-unseen plot as unknown ground — measuring a controller
nobody plays.

24 games, seeds `930000..930023`, **334 matched decision points**:

| | |
|---|---:|
| decision points whose tapes differed | **280 (83.8%)** |
| city foundings lost / gained | 1 / 0 |
| Settler starts lost / gained | 4 / 2 |

What the fog-honest controller did against what the stock controller did at the
identical state, over the same 334 states:

| action kind | fog-honest | stock | Δ |
|---|---:|---:|---:|
| `move` | 8,788 | 8,929 | −1.6% |
| `fortify` | 437 | 408 | +7.1% |
| `slot_policy` | 300 | 233 | **+28.8%** |
| `produce` | 295 | 310 | −4.8% |
| `unslot_policy` | 283 | 224 | **+26.3%** |
| `attack` | 163 | 162 | +0.6% |
| `improve` | 138 | 139 | −0.7% |
| `buy` | 69 | 60 | +15.0% |

Where the two tapes **first** part, by the stock side's action kind: `move`
164, `produce` 43, `buy` 9, `unslot_policy` 6, everything else ≤ 5.

**What this rules out.** It rules out paralysis: the fog-honest planner is not
failing to act. At matched states its production volume is within 5% of the
omniscient controller's, its improvement and combat volumes within 1%, and it
founds and starts almost the same number of cities and Settlers. It rules out
the tidy story that fog-honesty breaks *expansion* specifically — the expansion
actions barely move.

**What it rules in.** The divergence is overwhelmingly **movement** — 164 of
280 first differences, against 43 for production — and the policy deck
**thrashes**: a quarter more slot and unslot actions for the same number of
slots, which is a valuation recomputed every turn on a world that keeps
changing shape underneath it.

⚠ This is a diff of decisions, not a strength measurement, and it does not say
the movement differences are *worse* — only that they are where the two
controllers part company. It redirects the fog-honest question from the
economic planner to the tactical layer and the policy valuation. Whoever takes
that question next should start there and not, as this task did on the strength
of a plausible sentence, in `settle_sites_scanning`.

### The replay boundary, which discarded every answer it got

A fog-honest turn is one plan made inside a redacted clone and replayed against
the real board, where hidden blockers and combat are the legality authority.
Every one of those replays did `let _ = authoritative.apply(..)`. The one
number that says whether fair-play planning is *executing* — how much of the
plan the board accepts — was recorded nowhere, and the superseded ranking below
asks for exactly it ("measure replay refusals and throughput").

`AdvancedAi::fog_plan_census()` now returns a `FogPlanCensus`: actions planned,
applied and refused, bucketed by `action_space::kind_name`, plus turns whose
tape was abandoned because the seat lost the turn cursor. It is telemetry —
nothing in it feeds a decision, a score, or an action choice — and a stock
controller's copy stays empty.

Its first reading — `--census`, 12 paired games, seeds `940000..940011`, one
seat on `AdvancedAi::fog_honest()` against the same seat on `AdvancedAi::new()`
with the other five majors identical, **2,371 fog-honest turns**:

| | |
|---|---:|
| actions planned | 75,483 |
| applied by the authoritative board | 73,182 (**97.0%**) |
| refused | 2,301 (3.05% of the plan) |
| turns carrying at least one refusal | **896 of 2,371 (37.8%)** |
| abandoned to a lost turn cursor | 0 |

★★★★★ **The refusals are not spread evenly, and where they concentrate is not
where the fog is.**

| action kind | refused | planned | rate |
|---|---:|---:|---:|
| `trade` | 68 | 101 | **67.3%** |
| `produce` | 619 | 2,490 | **24.9%** |
| `levy_military` | 7 | 36 | 19.4% |
| `found_city` | 10 | 70 | 14.3% |
| `assign_spy` | 5 | 55 | 9.1% |
| `trade_route` | 5 | 120 | 4.2% |
| `move` | 1,569 | 56,538 | 2.8% |
| `attack` | 4 | 1,025 | 0.4% |
| `spread` | 2 | 729 | 0.3% |

Movement refuses at 2.8% and combat at 0.4% — which is what a hidden blocker
should look like. **One production order in four is refused, and two trades in
three.** Production and trade legality is a fact about the seat's *own* empire —
its cities, treasury, queues and stockpiles — which the redacted planning world
has no reason to get wrong. Either `Game::fogged_clone` is redacting something
about the acting seat's own economy that it should not, or the tape's own
earlier actions change what the later ones cost. Neither is established here;
the census only proves the size, and the size is large.

⚠ Read the comparison carefully. A stock controller has no replay boundary at
all — it plans and acts against one world — so its comparable refusal count is
zero *by construction*, not by merit. This number is the cost the fog boundary
introduces, not a defect stock also has and hides.

The same twelve pairs, on outcomes, with the paired standard error:

| | fog-honest | stock | Δ |
|---|---:|---:|---:|
| score share | 0.127 | 0.160 | **−0.033 ± 0.014** |
| cities | 5.00 | 6.33 | −1.33 ± 0.75 |
| techs | 40.1 | 51.3 | −11.25 ± 6.02 |
| population | 47.3 | 63.7 | −16.3 ± 10.1 |
| wins | 0.000 | 0.083 | −0.083 ± 0.083 |

So the *whole-game* economic deficit is real and large, while the *matched-state*
economic decisions are nearly identical. Those two facts together are the
finding: fog-honesty does not make this controller choose worse economically —
it makes a quarter of its economic orders fail to land, and the empire that
results is one city and eleven techs behind by the end. n = 12 pairs; the score
share Δ is about 2.4 standard errors, the rest are one to two.

### ⚠⚠ The settler-idling lane cannot be screened at all, and that is why it has not moved

The concrete fair-play expansion defect this file already records is the
`beyond_loyalty_reach` veto: no own city within `FRONTIER_LOYALTY_RADIUS`, and
any unexplored plot within nine tiles, refuses the site — which on an
unexplored frontier is permanently true. 115–213 refusals a run, idle-settler
turns 45–112. Land recon was added (#2080) and refusals did not fall, because
exploration targeting never aims at the vetoed disks; the recorded next step is
to steer recon at the unexplored plots inside the veto radius of the best
refused site.

**No headless screen can price that work.** `frontier_loyalty` is
`Kind::HostOnly` in `src/ai/advanced/genes.rs`. So it is off in
`AdvancedAi::new()`, off in `enable_engine_repairs_universe()` — which is
exactly how `gene_screen::seat_with_genome` builds a seat — and never screened,
because host-only genes are deliberately excluded from the screened set. The
veto therefore **never fires on a native board**, a gene that answers its
question would produce a zero-width interval, and `tools/gene_fires.py --max 0`
would refuse it as a gene that never fired.

This is not an argument against the repair. It is the reason the repair has sat
unclaimed: its evidence has to come from the live seat (`civvis_orders
--without`, the ladder), and the ladder is halted. Anyone who picks the lane up
from the paragraph above alone will build the gene, run a probe, and discover
this after the batch. `docs/genome_reach_debt.json` already names the move that
would fix it — `frontier-loyalty` out of the host-only half into an
`ENGINE_REPAIR_*` one — and correctly calls it a deployment decision wearing an
instrument's clothes, not a side effect of adding a row.

**Update 2026-08-27 — the lane now has a native instrument and a repair, and
the repair ships on.** `settler_idle_census`
(`src/ai/advanced/settler_idle_census.rs`) plays the live seat's genome on a
native board and reads, per settler-turn, moved / founded / idle, where the
unit stood, and the reason the seat's own journal gave. Four maps, 6p 60×38
Online: **87% of settler-turns idle, 33% of all settler-turns idle on an own
city tile, 27.5% of settlers idle ten or more turns in a city**, the five worst
standing in the city that built them for 149–185 turns. 62.5% of the idle
turns were "no target": every preferred site refused (this veto, the Loyalty
forecast, the thirty-turn retirements compounding) and the code held. The
deployment genome natively read 20–25% idle, 4–6% on a city tile. The repair
is `settler-never-idles` (`src/ai/advanced/settler_never_idles.rs`, pinned
on): exhaustion asks two wider questions instead of holding, a stranded
settler founds where it stands or says so, and a watchdog marches any settler
held past `SETTLER_IDLE_PATIENCE` turns on the exact-reach rule alone. See
`docs/eval/2026-08-27-settlers-never-idle.md`.

### What shipped, and what is deliberately not claimed

Three things, none of them a strength claim:

1. **`fog-honest` is a screenable gene.** Its only recorded screen was 20
   paired maps on `ai_eval`, and `ai_eval` was deleted in #2351 — so the arm
   this file most wants re-screened had **no instrument at all**. It now has a
   row in the one registry and can be priced by the one screen, on the same
   terms as every other gene. `docs/genome_reach_debt.json` had held it out as
   an aggregate over `blind-objective-strength` and `blind-objective-units`; it
   still is one, and its column prices the arm **as constructed**
   (`AdvancedAi::fog_honest()`) — which is exactly what the 15.0% priced, so
   the two numbers answer the same question.
2. **`FogPlanCensus`**, above.
3. **`fog-honest-2`**, a versioned sibling: when the authoritative board
   refuses an order, version 1 applies the rest of a tape that assumed the
   refusal did not happen and then ends the turn on that tape's own `EndTurn`.
   Version 2 drops the stale remainder and crosses the fog boundary again from
   the board as it now stands, at most `FOG_REPLAN_LIMIT` times a turn.
   **It was screened and it lost** — see the section below. It ships off, with
   its verdict on its row, because a priced negative with a mechanism is worth
   more to the next agent than a deleted branch.

### The screen, and a version that lost

The re-run of the 15.0% is done, and the repair is refused by it.

`gene_screen --genes fog-honest,fog-honest-2`, standard shape, seeds
`955000000..955000068`. ⚠ **PARTIAL: 414 of 1,440 pre-registered seats
(28.8%)** — the batch was declared at 240 games and cut at 69 because the box
was carrying about fourteen agents at load 130-150; the artifact says so on its
own first line. It resolves a win Δ of ±8.1 pp (share Δ ±2.41 pp) at 80% power,
and the family-wise 5% bar for two genes is |z| ≥ 2.24.

| level | seats | win | score share |
|---|---:|---:|---:|
| off (stock `advanced`) | 200 | **30.5%** | 20.7% |
| `fog-honest` (version 1) | 106 | **6.6%** | 14.1% |
| `fog-honest-2` (version 2) | 108 | **0.9%** | 11.7% |

| contrast | win Δ | share Δ |
|---|---:|---:|
| `fog-honest` − off | **−23.9 pp ± 3.1 (z −7.83)** | −6.61 pp (z −7.31) |
| `fog-honest-2` − off | −29.6 pp ± 1.8 (z −16.87) | −9.05 pp (z −13.41) |
| `fog-honest-2` − `fog-honest` | **−5.7 pp ± 2.5 (z −2.25)** | −2.44 pp (z −3.10) |

**Did the 15.0% move? No — and it is now resolved instead of merely
suspected.** The 2026-08-17 reading was a paired-map score of 15.0% with a
Wilson interval from 5.2% to 36.0%, wide enough to contain parity. This is a
different statistic on a different instrument — a seat's win rate in a
random-genome batch, against a 16.7% chance baseline — so the two numbers are
not the same quantity and must not be subtracted. What they agree on is the
direction and now the size: the fog-honest arm wins **6.6%** where stock wins
30.5%, at z −7.83, past the family-wise bar. The old screen could not exclude
parity; this one excludes it by a mile. The incumbent keeps the gate, for the
third time and now for a stated reason.

**And `fog-honest-2` is refused.** *"An improvement improves when its 'against
the version before it' contrast is positive on the win axis and it also beats
off."* It is negative on both axes — −5.7 pp on wins (z −2.25) and −2.44 pp on
share (z −3.10, past the family-wise bar). Version 2 is worse than version 1.
Both stay `unmeasured` / off in the ledger — see the note below on why this
source is not entered.

**Why it is worse, which is the useful part.** The re-plan is not free: to
reach it, version 2 has to *stop replaying the tape at the first refusal*,
because the tape's own trailing `EndTurn` would otherwise close the seat's turn
before anything could be re-planned. That treats the tape as one dependent
chain. It is not — it is many units' and cities' independent plans
concatenated, and a refused Settler move says nothing about a Builder's
`improve` twelve actions later. With a refusal on 37.8% of turns and only
`FOG_REPLAN_LIMIT` = 1 re-plan to recover with, version 2 discards more good
orders than it replaces. Its own compute column agrees: −0.15 ± 5.82% per
enabled seat, where a genuinely extra planning pass should have cost more —
the turns are ending early.

The version that is worth building is therefore **v3: skip only the refused
actor's remaining actions and keep everyone else's**, which needs no early
`EndTurn` and no re-plan at all. This writeup does not build it, because a
third version guessed from the mechanism of a second is exactly the kind of
unpriced iteration this ledger exists to stop; it needs its own row and its own
screen.

**2026-08-25 — that row now exists, natively: `order-retry`**
(`src/ai/advanced/order_retry.rs`, `Kind::OptIn`, off). It is the v3 shape
taken on the native board rather than on the live tape, which is what lets it
be screened: nothing is re-planned, no turn is ended early, and one refused
decision costs only that decision. It acts at the three places a ranked list of
alternatives *already exists*, so the next-best candidate is free — the city
production governor (the `produce` 24.9% above), the gold purchase loop (where
a single refusal used to `break` out of the **entire remaining purchase budget
for the turn**), and the builder's `worthwhile_improvements`, whose ranked
vector was only ever read at `.first()`. Bounded at `ORDER_RETRY_LIMIT`
alternatives per decision, and byte-identical when off.

★★★★ **The screen is recorded as an artifact and deliberately NOT entered as
a ledger source, because entering it exposed a defect in the ranking's own
arithmetic.** `GENE_HEURISTIC_RANKING.md` builds each gene's column as
`(win_on − chance) × PER` and its error as `column_se`, and
`tools/test_genes.py::test_the_band_is_the_columns_own_scale_not_the_differences`
proves the two are on the same scale by requiring `column / column_se` to
reproduce the screen's own `win_z`. That identity holds only when a gene's on
and off arms are the **same size**, which is true at `p = ½`: the two arms then
straddle chance symmetrically and `win_on − chance` is exactly half the on−off
difference.

**A versioned family breaks it.** The family is drawn as one level and its
probability is split across its versions, so each version is on for about a
quarter of seats and off for about three quarters, and its off arm no longer
sits at chance. On this batch `fog-honest` reads `win_on − chance` = −10.07 pp
where half the on−off difference is −6.77 pp, and the identity misses by 49%:
`column / column_se` = −6.96 against a `win_z` of −4.68. Recording the source
therefore fails that test — correctly, and for a reason that is general to
**every** versioned family, not to this one. `escort-unstick` /
`escort-unstick-2` has not hit it only because version 2 has never been in a
recorded source.

So the numbers above are published here and in
`docs/eval/2026-08-24-the-fog-honest-arm-re-screened-and-a-version-that-lost.md`,
the artifact is committed at
`docs/gene_screens/2026-08-24-fog-honest-family-direct-6p-allseats-414-seats.json`
(which is also what proves both genes fire), and both genes stay `unmeasured`
/ off. Whoever owns the ranking should fix the column to be half the on−off
difference rather than the distance from chance — the two agree at `p = ½` and
diverge for every unbalanced draw — and then this source can be entered as it
stands. Adding an unbalanced-draw source to a ledger whose band arithmetic
assumes balance is exactly the mis-scaling #2266 removed eight genes over.

⚠ Honest limits on this screen. It is 28.8% of a pre-registered batch, one seed
stream, and its `fog-honest` and `fog-honest-2` columns are that stream's first
and only reading. The −23.9 pp is far outside anything this instrument's noise
produces and is safe; the −5.7 pp version contrast sits just past |z| 2 on wins
and is the number a confirmation run on disjoint seeds should re-read before
anyone treats the mechanism above as established. A full 240-game batch would
have resolved ±6.7 pp, and ~440 games are needed for ±5 pp before clustering.

### What the next agent should do, in order

1. **Find out why one production order in four is refused.** It is the largest
   single number in this writeup, it is in the economic layer the successor
   item was pointed at all along, and it is an execution defect rather than a
   valuation one — the shape this repository's own ledger says pays. Start by
   diffing `Game::fogged_clone`'s treatment of the *acting seat's own* cities,
   treasury, stockpiles and queues against the authoritative game; a redaction
   that touches the seat's own economy is a bug, not a fair-play boundary.
   `trade` at 67.3% is the same question with a louder answer. Fixing the
   refusals is a better lever than reacting to them — which is what
   `fog-honest-2` measured, and it lost 5.7 pp doing it.
2. **Take the movement and policy-churn question**, not the settle question:
   164 of 280 first divergences are `move`, and the policy deck slots and
   unslots a quarter more often behind the boundary.
3. **Do not build the recon-steering gene against `beyond_loyalty_reach`
   without first moving `frontier-loyalty` out of `Kind::HostOnly`**, for the
   reason two sections up. It cannot fire on the board the screen plays.

## Actuation is counted per order kind (2026-08-25)

Every live run's `summary["orders"]` now carries seen, applied and the refusal
reasons **per order kind** (`civ6_ladder.orders_by_kind`, from the mod's
`seen_by`/`refused_by` on the `orders` event). That is the issuing side only:
an `applied` host call can still leave the board unchanged. The decider's next
frame emits `order_verified` / `order_failed` events, and
`civ6_ladder.postconditions_by_kind` keeps those receiving-side results by the
original order kind and named failure reason.

`tools/live_actuation.py table|check|floors` now prints both host acceptance
and verified/checkable postcondition rate, with separate monotone floors in
`tools/actuation_floors.json`. `tools/fidelity_queue.py` also queues a
postcondition failure above its kind's configured share, so a no-op can no
longer look healthy merely because its Lua call returned. A legacy verdict
without an order kind remains explicitly unattributed and never creates a
named-kind verification floor. Read both columns before calling a lane
"decided badly" when it was in fact refused or silently failed to land.

## A rule error is invisible to every instrument here (2026-08-26)

CIVVIS refused to move a unit through a tile held by one of its own units. The
shipped game checks the stacking layer at the **end** of a move; this engine
asked at every step, so a friendly unit was a wall in every flood, path and
route. Fixed, pinned and sourced in `docs/MOVEMENT.md` and
`src/game/movement_rule_tests.rs`.

**What it did to the AI.** No unit could file through its own column, so a
front line could not rotate a damaged unit out of contact, a march could not
push through a defile its own vanguard occupied, and `approach_reach` — the
candidate generator behind every tactical line — never offered a stand on the
far side of our own units. `AdvancedAi::walk_to_stand` executed an
`approach_reach` path one `Move` at a time, which stops dead on a friendly
tile; it now orders the walk with `MoveTo`.

⚠ **And why nothing here found it in roughly 2,400 pull requests.** Every
instrument in this repository compares CIVVIS against CIVVIS:

- Gene screens, the Elo ladder, the Tactics bench and the doctrine arena all
  play both arms under the same rules. A missing rule cancels out of the
  control and the treatment identically, so no A/B can see one, however large.
  The whole `docs/TACTICS.md` programme was tuned inside this wall.
- The one decision-diff study in this file — "the divergence is overwhelmingly
  movement — 164 of 280 first differences" — compared a fog-honest CIVVIS
  controller against an omniscient CIVVIS controller. Both were walled.
- The refusal census counts refused `move` actions (1,569 of 56,538) with no
  bucket for *why*, so "refused because one of ours was standing there" was
  never a number anybody could look at. Bucketing movement refusals by cause —
  `own_unit`, `foreign_unit`, `zoc`, `border`, `mp`, `terrain` — is the
  measurement that would have surfaced this, and is now the natural companion
  to the per-kind actuation table above.
- The outcome gap that *was* visible (HoF kill:loss 0.18 against Firaxis 1.71)
  pointed at the tactical layer, and attention went to orders-per-turn, invented
  movement points and roads. Never to whether the legal move set was right.

The general form, worth stating because it will produce the next one: **an
instrument that plays both arms under the same rules measures controllers, not
rules.** Rules are measured against the shipped game or not at all — see the
open item in `docs/FIDELITY.md` on verifying legality in both directions across
the live bridge.

## The engine has no Great General (2026-08-26)

Recorded because a ranking asked for a Great General aura and there is
nothing to give one to. Great People are recruited *effects*, not board
pieces: `data/units.json` has no `great_person` class and no general unit,
and `Game`'s `"general"` / `"admiral"` arm is a one-shot empire-wide `+1
level` on recruitment plus 100 gold for an admiral. Civilization VI's own
Great General is a unit that moves with an army and gives +5 combat strength
and +1 movement to land units within two tiles — a persistent, positional
effect that is a large part of how a real army fights, and the reason a
player escorts one.

The engine's only adjacency combat terms are `flanking_bonus` (+2 per
adjacent friend of the attacker, once `flanking_support` is unlocked),
`support_bonus` (the same for the defender), and one unique unit carrying
`adjacent_combat_strength`. The support-unit auras
(`adjacent_siege_range`, `adjacent_heal`, `adjacent_movement`,
`adjacent_siege_bombard`) are real but none is a combat-strength aura.

This is a fidelity gap in the engine, not a controller gene: a Great General
would need a unit kind, a recruitment path that puts it on the board, an
aura in `unit_unembarked_strength`, and a controller that keeps it alive
behind the line. `civ6_fidelity` would be the instrument to size it.

## Exact arithmetic did not make the controller fight better (2026-08-26)

`exchange-is-the-engines` and `defend-where-you-stand` (`Kind::OptIn`, both
off) replace the controller's two hand-written estimates of a fight with the
engine's own: `melee_exchange_strengths` / `ranged_strike_strengths` in
`exchange_score`, and the defender priced on the candidate tile with that
tile's defence in `projected_counter_damage` and the mover's threat term.
Both are strictly more accurate. Both measure null: `battle_bench` +10.9 ±
11.9 and +5.4 ± 16.2, the doctrine curriculum +8.1 ± 10.3 and +2.1 ± 6.4,
and a captured 68-war file −10.0 ± 6.7 and −13.9 ± 8.8 with healing on. They
fire heavily — 79 and 140 of 160 skirmish seeds diverged — so this is a
measurement, not a silent arm.

The hypothesis worth testing next, from `docs/TACTICS.md` §3's own lesson
("charge the shipped attack toll", or a change conflates two things):
`exchange_score`'s output is compared against `attack_threshold`, and that
threshold was calibrated against the *biased* estimate. Making the estimate
exact without recalibrating the toll changes every accept/decline decision
as a side effect, which is a second change riding along with the first. A
version that re-fits `attack_threshold` to the exact scale — or that applies
the exact pricing only to `force_focus_target`, which is pure ranking with
no threshold — would separate them.

## A six-player 250-turn screen crawls after about turn 200, and it is not a livelock (2026-08-27)

Recorded because the symptom reads as a hang and the first diagnosis — mine —
was wrong.

A 1,200-game continuous-shape batch (6p, 74×46 continents, online, 250 turns,
9 city-states) completed 226 games and then completed **none** for over two
hours while its twelve workers burned about eleven cores. Nothing was
deadlocked: `sample` on two workers put the main thread here, in both arms,
including the arm with no treatment genes on at all:

```
AdvancedAi::take_turn → take_turn_inner → advanced_units
  → advance_unit_serial → advanced_military_step_with_decline
    → BasicAi::healing_step → retreat_step        (and safe_healing_step)
      → BasicAi::enemy_attack_envelopes
        → compute_enemy_attack_envelopes
          → Game::attack_reach_from_flood → Game::flow_past
```

That is exactly the pathology `BasicAi::enemy_attack_envelopes` documents on
itself, arriving at late-game scale: the envelope table is keyed on a
board-wide fingerprint, `retreat_step` asks for it **per own military unit
per turn**, and each miss is one `attack_reach` flood **per visible enemy**.
A serial unit loop moves an own unit between two asks, which moves the
fingerprint, so the whole table is rebuilt for the next unit. The cost is
roughly own-units × enemy-units × flood, and on turn 200 of a six-player
continental game both factors are large. Early games finish in about a
minute; the late ones do not finish at all on a contended machine.

**The mitigation exists and was priced and rejected.**
`BasicAi::envelope_cache_across_own_moves` drops this seat's own units from
the fingerprint, so the table survives a serial loop. Its own doc records the
verdict: `--matrix --pairs 40` **retained the exact key** — parity on the
fieldless profiles, but 43.8 % on the contested one (11 of 80 games against
21, twelve maps to two, sign p = 0.013). It is off in production on purpose.
The instrument that priced it — the evaluator arms — was retired on
2026-08-23, so the flag is now an unreachable toggle in
`docs/genome_reach_debt.json` with no route to a re-measurement.

**What to do about it, in order.** (1) Do not read this as a hang: no
watchdog, no livelock hunt, and `audit`'s livelock reading will not find it.
(2) Size a batch by *completed* games and expect the tail to be
disproportionately expensive; a 3,000-game rotation is not three times a
1,000-game one. (3) The real fix is neither the coarse key nor the rejected
one: `retreat_step` needs the table for a membership question
(`anything_can_reach`) far more often than for the damage arithmetic, and the
per-enemy `EnemyEnvelope { reach, sensitive }` neighbourhood keys already in
`compute_enemy_attack_envelopes` are the shape a correct fix would extend —
reuse an unmoved enemy's flood across an own move, without changing what any
seat decides. That would be a perf change with a byte-identical report, which
is the only kind this subsystem has ever accepted.

## The evacuation was ordered and did not happen (2026-09-01)

Across the 32 live ledger runs of 2026-08-30..09-01 that reached turn 100,
461 of our units died in combat (408 to barbarians), 352 of them at or
below 50 HP, and 383 of them made **no host move on the turn before they
died** — most had a `MOVE_TO` that turn which the host accepted and never
walked. The controller's recovery had chosen the evacuation; the leg did
not land, and nothing on the bridge could tell an accepted-but-unwalked leg
from one still walking until the next turn's `did_not_move`. The failure is
actuation, in the class `docs/LIVE_TACTICS.md` §20 measures and this repo
has found to pay; the mod now names and answers the no-op in the same pass
(`MoveFallback`), the `wounded-out-of-reach` gene withdraws on the top of
the roll and remembers raiders in the fog, and the ledger row carries
`deaths_after_unexecuted_move` so the next runs can say whether it moved.
