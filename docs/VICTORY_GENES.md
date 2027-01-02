# A gene for every victory lane

⚠ `ai_eval` was removed in #2351 (2026-08-23): the paired evaluator and its arm registry were retired in favour of the gene screen (`docs/GENE_SCREEN.md`). Every `ai_eval` command in this document is kept as the record of how a result was measured — it does not run against this tree.

The controller is treated as a genome (`docs/GENE_SCREEN.md`): every behaviour
is a gene, on or off, priced regularly by a randomised screen. This file asks
a question that ranking never asks — **which victory is each gene for?** — and
records what the answer says about the lanes the agent can and cannot win in.

The operator's brief: *when it makes sense to go for a particular victory, the
optimal genes for that victory should be available.* That is two claims. The
first is coverage: every lane needs genes of its own. The second is reach: the
lane the empire is racing has to arrive at the decisions that serve it.

## 1. Which lanes land at all

`victory_eval --games 8 --players 6 --width 74 --height 46 --turns 250
--speed online --start-seed 51000000`, one run a lane, at the deployment
shape (`docs/EVAL.md`). Every seat carries the same target, so the table is
about reachability, not about beating a field.

| lane | lands | wonders built, all majors | what the winner had at the end |
|---|---:|---:|---|
| score | **8/8** | 132 | the tally at turn 250 |
| culture | **8/8** | 37 | 66–93 visiting tourists against an 63–91 target; turns 165–230 |
| religious | 5/8 | 4 | — |
| diplomatic | **1/8** | **0** | dvp 20, 18, 16, 16, 13, 12, 10, 8 — **needs 20** |
| science | **0/8** | **0** | 50–57 techs of 77, **2 launch projects of 4**, 0 light-years travelled |
| domination | **0/8** | 0 | every game to the clock, every major alive |

Three readings, in descending order of how much they should change what gets
built next:

1. **Diplomacy is a near miss, not a gap.** Seven of eight games end with the
   leading seat between 8 and 18 of the 20 points it needed. A lane that
   finishes 2 points short is a lane a handful more points wins; that is a
   very different repair from a lane that is not in the race.
2. **Science is out of reach at this clock**, and by a wide margin: two of
   four launch projects, twenty-odd techs short, and the fifty light-years
   never started. `score_horizon` correctly stops paying for it. Whether the
   *economy* can be made to reach it is a different question, under study in
   #2264; nothing in this file claims to move it.
3. **Zero wonders in the science and diplomatic games.** For Diplomacy that is
   7 of the 20 points, and it is **not** a construction gap:
   `docs/eval/2026-08-18-the-wonder-a-city-cannot-start-pays-its-prerequisites.md`
   established that Mahabodhi is religion-gated, the Statue of Liberty
   civic-gated and the Potala Palace priced out by the cost floor on purpose.
   More production credit is the wrong lever there. The other thirteen points
   are.

## 2. Which genes each lane already has

Classification of the **101** rows that stood in `LIVE_TREATMENTS`,
`PRODUCTION_TREATMENTS` and `PRODUCTION_OPT_INS` before the six below, by the
victory they serve. It is a judgement, not a
field in the table — a gene that helps the empire generally helps every lane —
so the useful column is the *specific* one: genes that only exist because of
one victory condition.

| lane | genes specific to it | examples |
|---|---:|---|
| domination | ~31 | `war-economy`, `siege-tracks-wall`, `siege-commitment`, `blind-objective-strength`, `war-patience`, `relief-targets-the-siege`, `contact-posture` |
| score / expansion | ~23 | `wide-map-capacity`, `parallel-settlers`, `settle-sooner`, `land-grab`, `era-paced-expansion`, `stranded-settler-discount` |
| religion | 10 | `founder-temple`, `inquisition-on-threat`, `apostle-promotion-by-role`, `theology-for-founders`, `idle-faith-patronage`, `religion-sues-peace` |
| culture | 4 | `tally-culture`, `culture-building-debt`, `culture-coverage`, `slot-kind-tiebreak` |
| **diplomacy** | **3** | `bank-envoys` *(host-only)*, `stock-denial-lead-time`, `projected-stock-denial` |
| **science** | **1** | `one-launch-pad` |

The two lanes with the fewest genes of their own are the two that never land.
Domination has thirty-one and never lands either — so gene count is plainly
not sufficient — but the converse still holds: **the lanes with nothing built
for them are not lanes the agent can be said to have tried.** Three of the
Diplomacy genes are the Congress-denial family, which exists to stop a *rival*
winning; only `bank-envoys` is about winning it ourselves, and it is host-only
(`FIRAXIS_ONLY_TREATMENTS`), so it is inert on a native board.

## 3. The reach problem, measured

`assess` produces one `StrategicPlan::strategy`, and `take_turn_inner` hands
it to every lane-shaped subsystem of the turn: the World Congress ballot,
Great Person patronage, the policy deck, the Culture Faith pass, the space
race. Two of those are `if plan.strategy == <lane>` gates, so the lane's whole
machinery is off whenever the plan says something else.

The plan says something else more often than the design suggests. `assess`
returns `Expansion` for an assigned lane while the empire is short of cities
("the assigned lane can still afford to expand first"), and for an adaptive
seat whenever it is short of cities with land still open. Measured at the
deployment shape (six games a lane, seeds 52000000.. and 53000000..;
per-seat-turn shares of `AdvancedAi::strategy_census`):

| seat | Expansion | Conquest | Recovery | on a victory lane |
|---|---:|---:|---:|---:|
| `--target culture` | 20.6% | 0.0% | 0.0% | 79.4% |
| `--target diplomatic` | 19.7% | 0.0% | 0.0% | 80.3% |
| `--target science` | 18.9% | 0.0% | 0.0% | 81.1% |
| `--target religious` | 5.2% | 0.0% | 0.0% | 94.8% |
| **adaptive (no target)** | 15.0% | 22.1% | 10.9% | **52.0%** |

A targeted seat spends about a fifth of the game with no victory content in
its plan, and those are the **opening** turns, which the live ladder measures
as the part that decides the game: `tools/civ6_opening_census.py` records
`cities_at_60` as a gate — **0 wins in 22 recorded games below four cities** —
and two thirds of the losses already behind by turn 75. The adaptive seat —
which is what production ships and what every seat in a native `gene_screen`
game is — spends **48% of its seat-turns** under Expansion, Conquest or
Recovery.

`victory_focus` already answers "which victory is this empire racing" for both
kinds of seat: the assigned target when there is one, the best-progress lane
when there is not. `take_turn_inner` already uses exactly that resolution for
city dispositions, and `strategic_wonder_value` already uses the target-first
half of it, with the reason stated in its own comment: *a targeted agent whose
plan has swung to Conquest under pressure is still playing for the target.*
The genes below extend it, one decider at a time.

## 4. The genes

Seven ship **off**, live in `src/ai/advanced/victory_lane.rs`, and are rows
in `PRODUCTION_OPT_INS` — so `gene_screen` discovers them without being told,
and `victory_eval --with <tag>` can seat one by name in the lane it exists
for. Each is one sentence and one call site.

| gene | lane | what it changes |
|---|---|---|
| `lane-congress-ballot` | diplomacy | the World Congress ballot is **scored** for the raced lane — which outcome and target this seat names |
| `lane-congress-favor` | diplomacy | the Favor **stake** behind that ballot. Split from the row above by §8's reading; naming the right outcome is free, buying it is not |
| `lane-great-people` | all four | Great Person patronage **and the Great Person points a project earns** rank classes by the raced lane. The one gene here that overrides a war plan — see §7 for the fires-check that chose that scope |
| `lane-policy-deck` | all four | the policy cards are chosen for the raced lane |
| `lane-culture-spending` | culture | the Naturalist and the touring Rock Bands, and the Faith reserve that keeps them affordable, follow the race rather than the plan |
| `lane-space-race` | science | a Science **racer** is treated as a Science **target** by the space race: three pads for the parallel laser race instead of one, a launch project may claim a city with something else queued, and the pass opens at all |
| `competition-victory-points` | diplomacy | a scored competition's first place is priced by the Diplomatic Victory Points it pays |

And three that are **not new behaviour** — they already existed, off in
production and reachable only as named `elo.rs` arms, so `gene_screen` could
not see them and the genome instrument has never priced any of them (§8):

| gene | lane | what it already did |
|---|---|---|
| `congress-banks-decided` | diplomacy | answer an already-decided resolution with the one free vote on its settled winner. Its own field doc carries the measurement and it has sat unused: **26 of 192 ballot decisions already settled, ~1.4 free points a seat a game** against the twenty |
| `congress-counter-votes` | diplomacy | back a ballot aimed at the empire closest to winning with everything the treasury can spare — a losing vote is refunded in full, so a failed opposition costs no Favor |
| `envoy-infrastructure` | diplomacy | price the Consulate and Chancery by the envoys their influence stream will actually produce before the turn limit |

### Two scopes, and the fires-check that forced them apart

The first draft scoped all six to an `Expansion` plan. A paired fires-check —
`victory_eval` on the same four seeds with and without each gene, seed
54000000.. — said that was right for three of them and inert for three:

| gene | games of 4 that diverged, `Expansion`-scoped |
|---|---:|
| `lane-policy-deck` | **4/4** culture, 2/4 diplomatic |
| `lane-congress-ballot` | **3/4** diplomatic |
| `lane-culture-spending` | 0/4 |
| `lane-space-race` | 0/4 |
| `competition-victory-points` | 0/4 |
| `lane-great-people` | 0/4 |

The three zeros are structural, not noise. A targeted seat's expansion window
shuts at `standard_duration(175)` — turn ~87 at Online — and none of those
three can act that early: a National Park needs `conservation`, a Rock Band
`cold_war`, a Spaceport `rocketry`, and every scored competition is gated on
world era 5 to 8. Restricted to the settling turns they were **strictly
inert**, which is exactly the trap #2264's own body warns about: *check a
gene's branch is reachable under the baseline the screen runs before spending
games on it.*

So the scope now follows the kind of decider, and each kind is stated:

1. **A choice among options the empire is making anyway** — the ballot, the
   patronage ranking, the policy deck. `AdvancedAi::raced_lane` answers `None`
   for every plan that is not `Expansion`: a `Conquest` or `Recovery` plan is
   a *deliberate* refusal of the economic lanes, and overriding it is a much
   riskier claim than filling in a posture that has no victory content yet.
   The war case is otherwise a separate gene and a separate screen — the one
   exception is `lane-great-people`, which §7 explains and which is where that
   claim is actually tested. `raced_lane` also answers `None` when the raced
   lane is Conquest or the score tally, because there is no economic lane to
   substitute.
2. **A whole pass switched off unless the plan names the lane** —
   `culture_spending`, `space_race_production`. What is missing here is not
   the settling turns: an **adaptive** seat holds the Culture plan for 5.0% of
   its turns and the Science plan for 25.3%, so those passes are all but
   unreachable without an assigned target. These follow the race under any
   posture short of `Recovery`.
3. **Pricing a currency** — `competition-victory-points` — needs no posture
   test at all. It asks only whether this empire is racing Diplomacy.

### `competition-victory-points`, and the regime it is live in

Thirteen of the twenty points a diplomatic victory needs come from the World
Congress and its scored competitions. `Game::NATIVE_COMPETITIONS` pays first
place **2** points for the Climate Accords, Send Aid and Send Military Aid,
and **1** for the World Games, the World's Fair, the International Space
Station and the Nobel Peace Prize — all seven Gathering Storm pays a point for,
since #2379. `host_competition_score_value` prices the competition's own *score*,
its deadline and the lead swing — and prices the victory points **at zero**,
at the same rate for a Conquest seat as for a Diplomacy one.

⚠ **This gene was inert in a default native game until 2026-12-24**, when
`Game::native_competitions` still shipped off and no competition was ever
seated: every screen of it from before then reads exactly +0.0, which is what
an unreachable branch reads. Every game holds its competitions now, and the
**live Civilization VI bridge** supplies the host's in
`Game::host_competitions`. The live ladder is where the diplomatic lane
matters most (`docs/CIV6_LADDER.md`: index 6 is the commonest terminal event
in 199 recorded games). `an_open_competition_pays_its_points_to_a_diplomacy_racer`
seats one, so the branch is proved rather than assumed.

This is the same absence `strategic_wonder_value` closed for wonders in #2061,
in the other half of the same lane, and it is closed the same way and with the
same denominator: one point is
`STRATEGIC_WONDER_VICTORY_VALUE / DIPLOMATIC_VICTORY_POINTS`, 700 in the units
`production_value` ranks in — the number calibrated so that the Statue of
Liberty's four points read ~2 800 and outbid a Settler, and one point reads
700 and outbids nothing. It is paid only where the points are collectable: the
raced lane is Diplomacy, the competition is open, and this completion would
put the seat at or in front of the current leader.

Per `docs/GENOME.md`'s standing prior — actuation repairs pay, valuation tunes
do not — five of these six are actuation (a decider that could not see the
lane now sees it) and the sixth is absence-class (a currency that was not
priced at all), which is the class #2061 and #2082 were licensed under.

## 5. What is deliberately not here

- **Domination.** `docs/eval` records the pin as converting and costing −319
  Elo; the lane is closed and this file does not reopen it.
- **The science economy.** Science lands 0/8 because the empire reaches 50–57
  of 77 techs, not because the Spaceport pass is gated wrong. `lane-space-race`
  removes one gate; it does not claim to move the lane. #2264 is the economy
  half.
- **Diplomatic wonders.** Named as a construction gap by the lane table and
  established as a religion/civic gating one by the 2026-08-18 census. More
  production credit is the wrong lever and is not applied.
- **A war plan that outlives the lane.** The larger half of §3 — 33% of an
  adaptive seat's turns under Conquest or Recovery — is left for its own gene.

## 6. How to price them

Both instruments, because they answer different questions:

```sh
# 1. The native screen: every seat adaptive, every gene on in exactly one arm
#    of every pair, all six priced from one batch beside the rest of the genome.
target/ci/gene_screen --genes lane-congress-ballot,lane-great-people,\
lane-policy-deck,lane-culture-spending,lane-space-race,competition-victory-points \
  --pairs 3000 --all-seats --randomize-civs --players 6 --jobs 8 --out lanes.jsonl

# 2. The lane instrument: does the lane the gene is for land more often?
target/ci/victory_eval --target diplomatic --with lane-congress-ballot \
  --with competition-victory-points --games 24 --players 6 --width 74 --height 46 \
  --turns 250 --speed online --start-seed 51000000
```

The screen ranks and directs; `ai_eval` remains the ship decision for any
promotion (`docs/GENE_SCREEN.md`). A `*` here is a candidate for a dedicated
arm, never a promotion.

⚠ **The all-lanes screen cannot price the Diplomacy genes, and its own header
says why.** Its census of how the games ended reads *religious 58%, score 25%,
culture 17%* — **no diplomatic victory at all**, and none expected: the native
regime is the one `docs/GENE_SCREEN.md` records as decided two thirds of the
time by conversion. A gene whose whole purpose is to win the Congress can only
show up there as score share. That is what `--victories` is for, and it is the
same correction the war genes needed (`--victories domination,score` gave "the
31 war and siege genes a game that does not end by conversion at turn 149").
So the lane genes are priced twice: once in the native regime, for the average
marginal effect on the games production actually plays, and once in
`--victories diplomatic,score` and `--victories culture,score`, for the
question the gene was written to answer.

`lane-space-race` gets a third: `--turns 600`, because its lane does not
finish in 250 (§1, §7).

## 7. The fires-check ledger

Before any of these is worth screen games, it has to change a game at all.
Two paired instruments, both on the same seeds with and without one gene:
`victory_eval` (every seat carries the lane's target) and `gene_screen
--genes <one>` (every seat adaptive, the regime production ships).

| gene | targeted, 4 games | native adaptive, seat-pairs | read |
|---|---:|---:|---|
| `lane-policy-deck` | **4/4** culture, 2/4 diplomatic | — | fires |
| `lane-congress-ballot` | **3/4** diplomatic | — | fires |
| `lane-culture-spending` | 0/4 | **5/36** at 250 turns | fires, and only where it was supposed to |
| `lane-great-people` | 0/4 | 0/36 Expansion-scoped → **19/36** at the war scope | the scope was chosen by this row; see below |
| `lane-space-race` | 0/4 at 250 turns, 0/4 at its own 1,300-turn clock | 0/36 at 250 turns → **13/24** at 600 turns | live exactly where the space race can finish |
| `competition-victory-points` | 0/4 | not applicable | `Game::native_competitions` was off, so no competition was ever seated |

Three of those rows are findings in their own right.

**`lane-great-people` was inert at the Expansion scope and could not be
rescued by widening the decider.** Reaching the Great Person points a
*project* earns as well as patronage did not help: 0 of 36 either way. The
reason is not the decider, it is the window — patronage needs a bank the
opening rarely has and a district project needs districts the opening has not
built, so *everything this gene ranks exists only after the settling turns are
over*. It therefore asks its question where the question is live and genuinely
contestable: a `Conquest` plan ranks Generals and Admirals at 2.3 and the class
the empire's own race needs at 0.85. That is the war-scope claim §4 otherwise
defers, made at deliberately the cheapest and most reversible decider — no
production committed, no card slotted, only a ranking among people the empire
is competing for anyway. `Recovery` still keeps its own strategy. 19 of 36.

**`lane-space-race` cannot be checked on a targeted seat at all, by
construction.** `--target science` sets `victory_target`, which is exactly what
all three of `science_production`'s gates already test — so the gene adds
nothing there whatever the clock, which is what 0/4 at 250 turns *and* 0/4 at
1,300 turns says. Its subject is the **adaptive** seat, which has no target and
is therefore held to one launch pad and to spaceport cities with empty queues.
At the deployment clock it is still inert (0/36) for the reason §1 gives —
science does not finish in 250 turns. Give the same adaptive seats 600 turns,
where science victories land at turns 254 and 260, and it moves **13 of 24**
seat-pairs. The gene is live exactly in the games its lane can win, and the
deployment profile is not one of them.

**`competition-victory-points` was inert in a default native game** until
2026-12-24 — see the section above.

## 8. First readings — under-powered, and recorded as such

Five runs now, and the honest summary first: **the only gene to reach a screen
flag is `lane-great-people`, on disjoint seeds; the largest negative of the
first window did not replicate; and one gene is a measured null.** Every
reading below is a screening flag at |z| ≥ 2, never a promotion; nothing here
changes a default.

⚠ **Read §8.6 first, then the rest as history.** Three claims made earlier in
this section were overturned by more of their own data — §8.1's
`lane-culture-spending` negative, §8.2's mechanism for splitting the ballot
gene, and §8.4's `lane-great-people` flag. Each is left in place, unedited,
because what was believed and why is evidence. **None of the three is a
current conclusion.** The one durable reading is in §8.6.

### 8.1 The regime production plays — all six victory conditions

`docs/gene_screens/2026-08-22-v1-victory-lane-genes-native-6p-allseats-486-pairs.json`.
Command, so it can be extended with `--append` and a disjoint `--start-seed`:

```sh
target/ci/gene_screen --genes lane-congress-ballot,lane-policy-deck,\
lane-culture-spending,lane-great-people,congress-banks-decided,\
congress-counter-votes,envoy-infrastructure \
  --pairs 1200 --anchor-pairs 0 --players 6 --all-seats --randomize-civs \
  --jobs 6 --start-seed 62000000 --out lanes.jsonl
```

**486 complete pairs — 2,916 seat-pairs — which resolves a win Δ of ±4.5 pp at
80% power. Nothing here is resolved, and every row reads `~`.** The run was cut
short deliberately: the box is shared with eight other agent sessions and was
running at load 34 on 18 cores. What the rows are good for is direction and a
starting point, not a verdict.

| gene | on% | off% | win Δpp | z | share Δpp | z |
|---|---:|---:|---:|---:|---:|---:|
| `lane-congress-ballot` | 17.1% | 16.3% | +0.8 | +0.50 | +0.06 | +0.37 |
| `envoy-infrastructure` | 17.1% | 16.3% | +0.8 | +0.50 | −0.08 | −0.47 |
| `lane-policy-deck` | 16.9% | 16.5% | +0.4 | +0.26 | +0.07 | +0.43 |
| `congress-counter-votes` | 16.9% | 16.5% | +0.4 | +0.26 | +0.36 | +1.78 |
| `congress-banks-decided` | 16.5% | 16.9% | −0.4 | −0.26 | −0.14 | −1.01 |
| `lane-great-people` | 15.8% | 17.5% | −1.6 | −1.16 | +0.06 | +0.56 |
| `lane-culture-spending` | 15.4% | 17.9% | −2.5 | −1.75 | −0.20 | −1.19 |

The one row that looked worth a sentence was the bottom one:
`lane-culture-spending` is the largest reading in the table and it is
**negative**, in a regime whose own census reads religious 58% — the reading
that suggests an empire spending Faith on a Naturalist and a touring Rock Band
in a world decided by conversion has spent it on the wrong thing.

⚠ **That sentence did not survive its replication.** On a disjoint seed window
the same gene reads **+1.7 pp** — the sign flipped. See §8.4. The paragraph is
left here as written because the point of the replication is that this is what
a z −1.75 reading is worth, and editing the evidence away would hide it.

### 8.2 The lane's own regime — `--victories diplomatic,score`

`docs/gene_screens/2026-08-22-v2-victory-lane-diplomacy-regime-6p-allseats-120-pairs.json`,
seed 64000000. **174 pairs, resolving ±7.1 pp at 80% power**, so the flag
below is a candidate for a dedicated arm and not a verdict; the family-wise
bar for four genes is |z| ≥ 2.50 and nothing clears it.

| gene | on% | off% | win Δpp | z | share Δpp | z | read |
|---|---:|---:|---:|---:|---:|---:|---|
| `congress-banks-decided` | 18.4% | 14.9% | +3.4 | +1.36 | +0.02 | +0.05 | ~ |
| `envoy-infrastructure` | 16.1% | 17.2% | −1.1 | −0.44 | +0.03 | +0.10 | ~ |
| `congress-counter-votes` | 16.1% | 17.2% | −1.1 | −0.57 | −0.37 | −1.55 | ~ |
| `lane-congress-ballot` | 14.9% | 18.4% | −3.4 | −1.36 | **−0.51** | **−2.07** | **share hurts \*** |

Two things happened as this run grew from 120 pairs to 174, and both are worth
recording because they are what a screen is for:

- **`congress-banks-decided` was the strongest reading in this whole body of
  work at 120 pairs (+6.7 pp, z +2.18, `helps *`) and had fallen to +3.4 pp
  (z +1.36, unresolved) by 174.** That is the ordinary behaviour of a
  discovery-sized flag and the reason `docs/GENE_SCREEN.md` says a `*` is a
  candidate for a dedicated arm rather than a promotion. It remains the gene
  worth pointing the next batch at — it is not one this work invented, but one
  that existed, off, reachable only as an `elo.rs` arm, with the number that
  motivates it sitting unused in its own doc comment (26 of 192 ballot
  decisions already settled, ~1.4 free points a seat a game). Registering it
  as a gene cost a toggle pair and a row; §9 is about the other thirty.
- **`lane-congress-ballot`'s negative persisted** across both windows
  (−0.61 z −2.33 at 120, −0.51 z −2.07 at 174), which is why it was split
  rather than left alone.
- **`lane-congress-ballot` reads negative on score share, and has been split
  because of it.** The plausible mechanism is entirely on one side: naming the
  right outcome and target costs nothing, while `congress_affordable_votes`
  empties the treasury behind the ballot and a **winning** ballot is not
  refunded — so a seat still settling pays for a resolution it would have named
  correctly for free. That is two claims, so it is now two genes:
  `lane-congress-ballot` keeps the **scoring** half and `lane-congress-favor`
  takes the **stake**. ⚠ **The reading above belongs to the composite**, which
  is what the screened binary carried; it is attributed to the composite and
  to neither half. The halves are unscreened, and pricing them apart is the
  first thing the next batch should do.

⚠ **Even here the lane barely lands.** The regime census reads *score 94%
(median t250), diplomatic 6% (median t233)* — restricting the game to two
victory conditions does not make the Diplomacy lane reachable, which is the
same finding §1 records at 1/8 and is the reason the near miss is worth
chasing at all.

### 8.3 `lane-space-race` at 600 turns

`docs/gene_screens/2026-08-22-v3-lane-space-race-600-turns-6p-allseats.json`,
seed 63000000. **312 pairs, resolving ±1.8 pp — and the answer is +0.0 pp
(z 0.00), score share −0.02 (z −0.26).**

That is a **null**, not an inert gene, and the distinction is measurable here:
the fires-check (§7) shows the gene moving 13 of 24 seat-pairs, so the games
genuinely differ. They differ without the seat winning more. The gate it
corrects is real — an adaptive Science racer is held to one launch pad and to
spaceport cities with empty queues — and correcting it is worth nothing at
this size. Read it as: *the space race's target-vs-race inconsistency is not
where the science lane is lost.*

⚠ Nothing in this file promotes anything. Every gene remains `default:off`, and
`docs/GENE_SCREEN.md`'s rule stands: the screen ranks and directs, `ai_eval` is
the ship decision.

### 8.4 The same seven genes on a disjoint seed window

`docs/gene_screens/2026-08-22-v5-victory-lane-genes-native-disjoint-seeds-6p-allseats.json`,
seed **66000000** — the same command as §8.1 with a disjoint seed window, so
the genomes drawn are disjoint too. **480 pairs, resolving ±3.2 pp.**

| gene | §8.1 (seed 62000000, 486 pairs) | §8.4 (seed 66000000, 480 pairs) | agree? |
|---|---:|---:|---|
| `lane-great-people` | −1.6 (z −1.16) | **+3.3 (z +2.04) `helps *`** | **no — sign flipped** |
| `lane-culture-spending` | **−2.5 (z −1.75)** | +1.7 (z +0.94) | **no — sign flipped** |
| `congress-banks-decided` | −0.4 (z −0.26) | +2.1 (z +1.30) | no |
| `congress-counter-votes` | +0.4 (z +0.26) | +2.9 (z +1.47) | yes, both positive |
| `lane-policy-deck` | +0.4 (z +0.26) | +1.2 (z +0.62) | yes |
| `envoy-infrastructure` | +0.8 (z +0.50) | −0.4 (z −0.24) | no |
| `lane-congress-ballot` | +0.8 (z +0.50) | −0.4 (z −0.26) | no |

**Five of seven genes changed sign between two windows of the same experiment.**
Neither window resolves anything (±4.5 pp and ±3.2 pp against readings of 0.4
to 3.3), so this is not a contradiction — it is what unresolved means, shown
rather than asserted. `docs/GENE_SCREEN.md` says a pooled flag is a screening
result and consistent direction across chronological windows is the extra
evidence to demand; **this file now has a worked example of why.**

Two specific corrections follow, and both are corrections to things stated
earlier in this same document:

1. **The `lane-culture-spending` sentence in §8.1 is withdrawn.** Its
   motivating reading did not replicate.
2. **`lane-great-people` is the only gene here to reach `helps *`**, at +3.3 pp
   (z +2.04) — and it is the gene that was inert at its first scope, nearly
   dropped, and only kept because the fires-check forced it to the war posture
   (§7). It is the first candidate for a dedicated `ai_eval` arm. One flag in
   one window is not a promotion.

⚠ **A process trap this run found.** `--append` onto an existing rows file is
only valid while the **genome order** is unchanged. `lane-congress-favor` was
added between §8.1 and this run, which shifted every gene's bit position, and
`--analyze` correctly refused to merge the two sections rather than silently
mixing two experiments. Split the file at its second `kind: header` line and
analyse the sections separately — or re-run both halves against one build.

### 8.5 The two ballot halves, priced apart

`docs/gene_screens/2026-08-22-v4-ballot-halves-diplomacy-regime-6p-allseats.json`,
`--victories diplomatic,score`, seed 65000000. **570 pairs, resolving ±2.8 pp**
— the best-powered run in this file, and still nothing clears |z| ≥ 2.

| gene | on% | off% | win Δpp | z | share Δpp | z |
|---|---:|---:|---:|---:|---:|---:|
| `lane-congress-favor` (the stake) | 17.4% | 16.0% | **+1.4** | +1.42 | −0.10 | −0.72 |
| `congress-banks-decided` | 17.2% | 16.1% | +1.1 | +1.14 | +0.10 | +0.81 |
| `lane-congress-ballot` (the naming) | 15.8% | 17.5% | **−1.8** | −1.30 | −0.16 | −1.23 |

**The halves separate, and they separate the wrong way round from the reason
given for splitting them.** §8.2 argued the harm was on the staking side —
that `congress_affordable_votes` empties a treasury a winning ballot does not
refund. Priced apart, the stake is the **positive** half in all four windows
(+3.7 at 108 pairs, +4.2 at 144, +2.0 at 498, +1.4 at 570) and **naming** the
ballot for the raced lane is the half carrying the negative (−1.9, +0.0, −2.0,
−1.8).

So the mechanism in that paragraph, and in `congress_lane`'s doc comment, was
a plausible story that the split itself refuted. What the ordering suggests
instead — and it is a suggestion, at z −1.30 — is that scoring a ballot for
the lane the empire is *racing* rather than the posture it is *in* names the
wrong outcome: a seat still settling has different interests in a resolution
than the diplomat it intends to become, and voting as the diplomat costs it
the Favor refund a losing ballot would have paid. **The splitting was right;
the reason given for it was not.**

### 8.6 ★★★★ Every reading regressed toward zero as the sample grew — except one

Both §8.4 and §8.5 were written from runs still in flight, and both were
re-read at roughly 2.4× the pairs. The summaries in
`docs/gene_screens/2026-08-22-v4-*.json` and `-v5-*.json` are the larger reads;
the tables in §8.4 and §8.5 are the smaller ones, kept as written.

**The native disjoint window (§8.4), 480 → 1,158 pairs:**

| gene | at 480 | at 1,158 |
|---|---:|---:|
| `lane-great-people` | **+3.3 (z +2.04) `helps *`** | **+0.3 (z +0.35)** |
| `congress-banks-decided` | +2.1 (z +1.30) | +1.9 (z +1.87) |
| `congress-counter-votes` | +2.9 (z +1.47) | −0.2 (z −0.15) |
| `lane-culture-spending` | +1.7 (z +0.94) | −0.5 (z −0.52) |
| `lane-policy-deck` | +1.2 (z +0.62) | +1.2 (z +1.04) |
| `envoy-infrastructure` | −0.4 | −0.0 |
| `lane-congress-ballot` | −0.4 (z −0.26) | **−1.0, share −0.20 (z −2.31) `share hurts *`** |

**The ballot halves (§8.5), 570 → 984 pairs:** `lane-congress-favor` +1.4 →
+1.0, `congress-banks-decided` +1.1 → +1.0, `lane-congress-ballot` −1.8 → −1.0.

⚠ **§8.4's headline is withdrawn in its turn.** "`lane-great-people` is the
only gene here to reach `helps *`" was true of 480 pairs and is not true of
1,158: +3.3 pp became +0.3 pp. That is the third claim in this document
overturned by more of its own data, after §8.1's `lane-culture-spending` and
§8.2's mechanism for the ballot split. **The pattern is the finding**: at these
effect sizes, a reading at a few hundred pairs is a draw from noise, and the
honest summary of every positive row in this file is *unresolved*.

**One reading did not regress, and it is the one nobody wanted.**
`lane-congress-ballot` — a gene invented in #2274 to serve the Diplomacy lane —
is negative in **every window of both regimes**: −0.4 and −1.0 native,
−1.9 / +0.0 / −2.0 / −1.8 / −1.0 in `--victories diplomatic,score`, and it now
reads `share hurts *` at z −2.31 on the largest native window. It is the only
gene in this file whose sign has never flipped.

That does not make it a confirmed loss — nothing here clears the family-wise
bar, and §8's whole lesson is that a `*` is a place to point a batch. It does
make it the **first candidate for a dedicated `ai_eval` arm**, ahead of
anything positive, because a consistently-signed reading is worth more than a
loud one. If that arm confirms it, the gene should leave the code by the same
rule that culled the bottom of the ranking — and it will have cost nothing,
because it never shipped on.

### ⚠ The sign flipped on the fourth try, and the arm above is now the wrong ask

**2026-08-23 (#2330).** A cull of `lane-congress-ballot` was proposed on this
section and refused twice over.

*The rule did not license it.* "The same rule that culled the bottom of the
ranking" is a rule about the bottom of the **ranking**, and this gene has no
rank: it sits in `GENE_HEURISTIC_RANKING.md`'s *Awaiting measurement* list, not
in the table, precisely because no screen had priced it. A gene with no reading
cannot be at the bottom of a ranking of readings. Nothing here was ever a
licence to remove code, and the paragraph above should have said what reading
would be — which is what this one is for.

*And the reading arrived, and it is a null.* The first standard-shape screen
([`docs/eval/2026-08-22-standard-gene-screen-23622-paired-seats.md`](eval/2026-08-22-standard-gene-screen-23622-paired-seats.md),
source `b3ad9f00`, 3,937 complete map pairs, **23,622 matched seat comparisons
per gene**, 74×46 Continents with nine city-states) reads
`lane-congress-ballot` at **+0.16 pp, win z +0.51**. Positive, and nowhere near
the screen's family-wise bar of |z| ≥ 3.478. That is one instrument with more
seat comparisons than every window in §8 put together, and the sign it gives is
the opposite of the one "has never flipped" was written about. §8's own
withdrawn headlines are the precedent: a reading at a few hundred pairs is a
draw from noise, and *the pattern is the finding*. The consistency of this
gene's sign across five small windows was the same kind of artefact — five
draws from one under-powered instrument, four of them on the
`--victories diplomatic,score` regime that no longer exists.

**What would decide it now.** Not an `ai_eval` arm. The bar is a
`lane-congress-ballot` row from a **`standard`-shape screen** entering
`docs/gene_ledger.json` and landing below that screen's own column band — the
band derived from the screen's errors, not a number quoted from elsewhere. If a
standard row reproduces §8's negative direction at that size, the gene leaves
the code with the standard number recorded in *Removed from the code*. If it
lands where the 23,622-seat screen has already put it, this section's "one
reading did not regress" was the fifth claim in this file overturned by more of
its own data, and the honest summary of the ballot gene is what §8 says of every
other row here: **unresolved**. Either way the gene stays `off`, which is what it
has always been, and the cost of waiting is one row in a foldover screen and no
games.

The companion refusal is recorded in `docs/gene_ranking_notes.md`: the same
screen prices `barbarian-hunt` at +0.20 pp / z +0.65 against the legacy P10's
−1.73 pp, so the bottom-of-the-ranking cull did not fire on that gene either.

⚠ The four rows files are megabytes and live outside the repository at
`~/civvis-gene-screens/` with a `README.md` naming each command; every one was
stopped short of its `--pairs` target because the box is shared. Continue any
of them with `--append` and a disjoint `--start-seed`, **against a build whose
genome order matches the file's header** (§8.4).

## 9. What the genome instrument cannot see

`gene_screen` discovers its genome from `LIVE_TREATMENTS`,
`PRODUCTION_TREATMENTS` and `PRODUCTION_OPT_INS`. A behaviour with no row in
any of the three is invisible to it however real it is — and a lot of
behaviour has no row:

```sh
python3 - <<'EOF'
import re
adv = open('src/ai/advanced.rs').read()
tre = open('src/ai/advanced/treatments.rs').read()
off = set(re.findall(r'^\s+([a-z0-9_]+): false,\s*$', adv, re.M))
rows = set(re.findall(r'\("([a-z0-9_]+)",', tre)) | set(
    re.findall(r'AdvancedAi::(?:en|dis)able_([a-z0-9_]+)\)', tre))
body = adv[adv.index('fn promoted_policy_envoy'):]
body = body[:body.index('\n    pub fn ')]
on = set(re.findall(r'ai\.([a-z0-9_]+) = true;', body)) | set(
    re.findall(r'ai\.enable_([a-z0-9_]+)\(\)', body))
print(sorted(off - rows - on))
EOF
```

At the time of writing that prints **33** fields that are off in the shipped
agent and named in no table — `coordinated_finish`, `coupled_expansion`,
`early_rush`, `diplomatic_opening`, `city_strategy`, `fog_honest`,
`great_work_veto_by_district`, `price_the_suzerainty`, `timed_war` and two
dozen more. Each is reachable as an `elo.rs` arm and therefore priceable one
batch at a time by `ai_eval`; none of them is priceable by the screen, which
is the instrument `docs/GENE_SCREEN.md` says should run "after each batch of
landed treatments".

The count is a heuristic — it matches field names against table entries, and
an arm whose published identity differs from its field spelling can slip
through either way — so read it as "at least 33", not as a census.

Three of the 33 are the Diplomacy rows added above, chosen because the lane
was the thinnest and because the first of them has a measured number sitting
unused in its own doc comment. The remaining thirty are a standing backlog,
not a claim that any of them helps: **making a behaviour screenable is cheap
(a toggle pair and a row) and says nothing about whether it should ship.**

**2026-08-23: fourteen of that backlog got their rows, and the count is
generated now.** The heuristic above has been replaced by
`docs/EVAL_STATUS.md`'s *Genome coverage* section, which derives the same
question from `treatment_flags.rs` and the three gene tables rather than from a
regex over field spellings, and by `docs/genome_reach_debt.json`, which carries
one line per remaining toggle saying why it is not a gene —
`tools/test_genome_reach_debt.py` requires that file to cover exactly the
computed list, so neither a stale reason nor a new silent debt survives a run.
#2330 moved the published count from **165 toggles / 100 reachable / 65
unreachable** to **166 / 114 / 52**, taking `coordinated_finish` — named first
in the paragraph above, and until then invisible even to the count, because a
field only ever set directly by an `elo.rs` arm has no toggle pair to be
counted by — along with `coupled_expansion`, `tactical_strategy`,
`unit_objective_memory` and ten more. It wrote eighteen rows; the fires gate
the same change adds refused four of them on their own probes, which is the
second half of the point — **a row is cheap to write and the gate is what
makes it mean something.**

⚠ And the residual is not thirty cheap rows. Of the 52 left, **22 are
behaviours production ships ON**, and for those "a toggle pair and a row" is
not cheap and not neutral: `apply_gene_ledger` reads *unmeasured ⇒ off*, so a
gene row switches the behaviour off at deployment while its first screen runs.
That is the right rule for a behaviour that was already off and the wrong one
for one carrying +61 Elo-equivalent (200 pairs, seed 8700000, CI +21..+109, PASS on the corrected-gate matrix; see `AdvancedAi::promoted_policy_envoy`). `docs/GENE_SCREEN.md` §"The toggles no screen
can reach" has the group-by-group account.

## 10. `lane-commit`: from the midpoint, the empire plays for the victory it leads

Operator, 2026-08-24: *"add some logic or some heuristic for steering us
towards our best victory condition harder. From the midpoint of the game, we
should have the victory in mind and be optimizing towards winning that."*

§2 measured the defect this answers: an adaptive seat — production, and every
measured seat in a `gene_screen` game — is on a victory lane for **52% of its
seat-turns**, and the lane it is racing never reaches the deciders keyed on
`victory_target`, because those read the operator's assignment and an
adaptive seat has none. `assess` puts an adaptive seat on a lane only at
`victory_focus` ≥ 65%, or when nothing else claims the plan; and
`victory_focus` re-decides every turn from raw progress.

**The gene** (`AdvancedAi::lane_commit`, `advanced/lane_commit.rs`,
`Kind::OptIn`, off in both controllers, byte-identical when off):

- **At the midpoint** — half the turn cap, turn 125 on the 250-turn Online
  standard; `LANE_COMMIT_MIDPOINT_STANDARD` standard turns with no cap — the
  seat commits to one lane.
- **The lane we lead.** Winning is relative — every rival runs this planner —
  so each lane is read for the seat *and for every living major* on one
  table (`lane_progress_table`: the four readings `victory_focus` ranks,
  minus the civilization preferences). Among the lanes the seat leads, the
  one furthest along; leading none, the furthest along of all — what
  `victory_focus` would have said, made sticky. Domination is never chosen
  (0% at every map and clock).
- **It is the plan's lane pick, not an assigned lane.** `assess` follows the
  commitment in place of `victory_focus`'s per-turn fallback pick, *below*
  every posture that comes first today (a threatened city, an emergency, a
  rival at the wire, a war in progress, a neighbour weak enough to take, a
  Prophet on the table) **and below the adaptive expansion arm** — a seat
  short of cities with land still open keeps settling until the stock window
  shuts (about t200 at Online); the lane comes before more cities only once
  it is 65% along, stock's own bar. City dispositions follow it. The two
  science keys an assigned Science seat has — the rocketry-path tech value
  and the space-race projects and Spaceports — read the commitment through
  `raced_target`. **Nothing else an assigned lane carries does**: not the
  objective resolutions (beeline, society, government, policy deck, Culture
  routing, wonder value), not the vetoes (Congress abstention, missionary and
  Great Work vetoes, space-race block, assigned expansion cutoff), and
  `active_victory_target` stays the operator's (victory denial adaptive,
  `pursue_religion` and the expansion dispatcher unchanged, the census still
  telling an adaptive seat from a targeted one).
- **It holds.** Reviewed every `LANE_COMMIT_REVIEW` (10) standard turns; a
  challenger takes over only when the committed lane's lead is gone and the
  challenger leads, or when it is `LANE_COMMIT_SWITCH_MARGIN` (20) points
  further along at the same standing.

**Four probes on the same maps decided what it does not touch.** Every draft
was probed on the same 24 maps (`gene_screen --games 24 --genes lane-commit
--start-seed 26083100`, 72 on / 72 off seats), so the drafts read against
each other even though none resolves anything alone (±5–6 pp on wins, ±1.2–1.4
on share):

| draft | wins Δ | share Δ | the seat comparison |
|---|---:|---:|---|
| 1 — project each lane's landing turn from its rate, Score fallback, every `victory_target` read routed | **−8.3 ± 5.4** | −1.0 ± 1.2 | science landed in **7 of 24** games (t220–250), six by *off* seats — a linear projection of the science reading (25 + 30 × techs/77, then discrete project steps) says it cannot land; committed seats: five fewer techs (51.9 v 56.8), **a third of the DVP** (3.7 v 9.6 — the Congress abstention), fewer cities, a smaller army (sat above the elective war `opportunistic-war` is priced `helps` for) |
| 2 — the lane we lead; vetoes back on `victory_target`; below the war and Prophet arms | **−5.6 ± 5.8** | −1.8 ± 1.3 | cities **5.4 v 6.8**, deaths 11% v 3%: sat above the adaptive expansion arm, whose stock window (`stock_expansion_deadline`) runs to ~t200 at Online |
| 3 — below the expansion arm; the lane preempts cities only at 65% | **−2.8 ± 5.4** | −1.2 ± 1.4 | army 1020 v 1298, deaths 10% v 6%: the beeline, government and policies served the lane under Conquest and Recovery too |
| 4 — war postures keep their own objective | +5.6 ± 6.1 | **−2.2 ± 1.2** | cities back at **5.4 v 6.8** with the branch order unchanged: routing the objectives to the lane under an *Expansion* plan is what costs the cities — the deck stops serving the settling |
| 5 — no objective routing at all (this version) | see `docs/gene_screens/fires/lane-commit.json` | | |

The pattern is the one #2403 recorded for its first drafts: a delta that
makes the seat *spend more* on its lane loses share on the probe. What
survives is the part that costs nothing — the lane pick made field-relative
and sticky, and the science keys — and on the live bridge, which always
passes `--victory <lane>`, the gene is inert by construction.

**Prediction to read on the next standard screen.** The commitment makes the
post-window lane plan sticky and field-relative; the change is at seats that
lead the religion or diplomacy field at the midpoint, and at Science seats
through the two keys. Expect a small effect on the religious/diplomatic
ending share and on score share, not a large win-rate move. The levers for a
version 2 are the review cadence, the switch margin and the ranking key —
not more reach, which four probes priced.

## 11. `science-victory-drive`: an empire that dominates science drives the space race

Operator, 2026-08-24: *"we have regularly led science and not even attempted a
science victory. a top heuristic would be noting that we are dominating
science towards the end game and scaling science harder, beelining science
victory techs, accelerating the bottleneck, and completing the projects
before others! maybe 2 spaceports."* Shipped **pinned on** at the operator's
instruction (*"default this gene to true initially once you write and merge
it. i'll test it more later"*) — the first gene in the pinned genome before
its first screen.

**The defect, from the live runs** (`~/civvis-civ6-runs/control`, the last
complete `--victory science` games before the 08-19 halt; Settler, 6 players,
250 turns Online):

| run | science/turn at t250 | techs (best rival) | pads | own projects | rivals' projects |
|---|---:|---:|---:|---:|---|
| `081800Z` | **334** | 71 (72) | 1, at ~t210 | 0 | 2, 2, 2 |
| `102855Z` | 234 | 67 (66) | 0 | 0 | 2, 1 |
| `090732Z` | 203 | 64 (76) | 1 | 1, at t242 | 3, 2 |

The seat led the field in science and never ran a launch project. Its
journal says why: from turn ~150 `space_race_can_finish` refused the race
every turn — *"101 turns left; the launch pad, the remaining projects, their
techs and fifty light-years do not fit"*. That estimate prices the chain at
the best city's **current** production (31–46 a turn in those games) and
ignores the engine's own +100% on every Spaceport project
(`Game::item_prod_mult`), so it reads 96 turns of production where the engine
would take 59; and it is self-fulfilling, because the pass it skips is the
one that sites the pad, and nothing else builds production for the race. The
late game went to Builders (20–30 a game after t180), anti-tank crews and
Campus Research Grants.

**The gene** (`AdvancedAi::science_victory_drive`,
`advanced/science_victory_drive.rs`, `Kind::OptIn`, off in both controllers,
byte-identical when off; the module doc has every constant):

1. **Reads the field** every 5 standard turns from 35% of the clock: own
   science a turn and techs against every living major's (public
   information). A seat that leads the field in either **drives**, and keeps
   driving while it holds 75% of the leader's science or is within 3 techs.
   A seat assigned Science (`--victory science`, the live seat) or committed
   to it by `lane-commit` drives from turn one; one assigned another lane
   never does.
2. **The science keys.** `raced_target()` answers Science while driving: the
   rocketry-path tech value is 900, the pad count grows past one, a launch
   project may claim any pad city, the space-race pass runs under every plan
   short of Recovery, and the research beeline follows the chain.
3. **The milestone is the next unknown tech**, not the next unbuilt project
   — stock's beeline goes dark while the Earth Satellite is being built,
   because Rocketry is known and nothing leads to it. Before Rocketry the
   launch city's production techs (`industrialization`, `electricity`) carry
   +400 each.
4. **A launch city and its production**: the pad city, else the best
   producer. From the Industrial era its Industrial Zone (+1,200), Workshop
   (+500), Factory (+700) and first Power Plant (+700) are priced as the
   race's bottleneck; the Spaceport +2,000 on top of the 3,000 first-pad rung
   once Rocketry is known; a Military Academy (+350) once the `space_race`
   civic makes Integrated Space Cell slottable (the engine enforces the
   Academy for its +15%); the Royal Society (+400). Pingala prefers the
   launch city once a pad stands there (Space Initiative +30%); the Gold
   reserve falls to 100 + 25/city once Rocketry is known.
5. **A horizon priced as the engine runs the race** replaces
   `space_race_can_finish` while driving: the launch city's production with
   the zone chain it is about to build (+15% a missing Factory, +15% a
   missing Power Plant), the project multiplier, research overlapping
   production, a flight simulated with every pad building laser stations
   (floored at stock's own three-light-years-a-turn assumption) — accepted
   inside 1.3× the turns left, 1.6× once a pad stands or a project is done,
   always once the expedition is away.
6. **Two pads by the Earth Satellite, three by Mars** (stock: two by the Moon
   Landing), so the second pad stands when the expedition launches and both
   build laser stations.

Nothing here touches `assess`, the expansion arm, the policy deck, the
Congress or any objective routing — §10's four probes priced every form of
that reach at −1 to −2 pp of share.

**Fires probe:** `docs/gene_screens/fires/science-victory-drive.json`
(`gene_screen --games 24 --genes science-victory-drive --start-seed 26082500`)
read **+13.8 pp on wins (z +2.69)**.

### ⭐⭐⭐ The screen that priced it, and what the probe got wrong (2026-08-25)

600 games / 3,600 seats at the documented Emperor rung —
`docs/gene_screens/2026-08-25-emperor-600-games-3600-seats.json`, 25 times the
probe, resolving ±4.0 pp at 80% power:

| axis | on (2,733) | off (867) | Δ | z | read |
|---|---:|---:|---:|---:|---|
| wins | 17.5% | 14.0% | **+3.6 pp** [+1.0, +6.2] | +2.69 | `helps *` |
| score share | | | **−0.60 pp** | −2.48 | `share hurts *` |
| compute | | | +2.44 ± 1.12% per enabled seat | | |

**The probe's +13.8 pp was noise** — a 24-game batch with 111 on and 33 off
seats resolves nothing, and the honest effect is about a quarter of it. This
is the decay `docs/GENE_SCREEN.md` warns about, and the worked example for it.
Neither flag clears the family-wise bar (|z| ≥ 3.57 at 139 genes).

The two flags point opposite ways and that is the gene's actual shape: it
converts seats into science victories (wins up) and the seats whose race does
not land finish a little lower on the tally (share down). It spends on the
race, and the race now pays — at this rung **88% of games end on a science
victory** and none reaches the clock.

⚠ At the time the gene remained **on** because the deployment genome was
operator-pinned (2026-08-24 to 2026-08-25); since then the batch rule decides
it from the ranking's three batch columns, and this batch is not one of them. Its cost column is quotable only loosely — the
batch shared the box with four `victory_eval` arms for its first minutes.

**Still to read on the live seat:** the journal's *"Driving for a science
victory"* line and the turn of the first `PROJECT_LAUNCH_*` build in
`events.jsonl` — `tools/civ6_run_report.py` prints both in its `science race`
section, against a corpus baseline of **13 of 237 endgame runs that ever
launched anything and none that completed the chain**.

## 12. A gene's average can hide the lobby (2026-12-22)

A third of the screened games are played with every victory open, a third with
Diplomacy closed and a third with Diplomacy and Religion closed. The ranking
averages the three. Over the 202,588 games of the 21 newest batches a few
genes that ship on lose wins in one of them (points of win rate, standard error
about 0.14):

| Gene | Every victory open | Diplomacy closed | Both closed |
|---|---:|---:|---:|
| `campus-before-the-army-2` | **-1.19** | +0.55 | +0.28 |
| `first-pad-in-the-forge` | **-0.49** | +0.29 | +0.14 |
| `adaptive-early-victory` | +2.05 | **-0.82** | +1.56 |
| `campus-building-claims-the-queue` (off) | -1.01 | +0.41 | +0.54 |

With every victory open, 93 in 100 of the games are won by Diplomacy, around
turn 181. A Campus started ahead of the army gains 0.17 Science wins per
100 seats there and loses 1.54 Diplomatic ones.

Two genes now read the lobby:

- `campus-before-the-army-2` stands aside when Diplomacy is open and there are
  four or more majors.
- `adaptive-early-victory` opened on Science in a lobby of four or more majors
  with Diplomacy closed. It had opened on nothing there in the default genome.
  Since 2026-12-23 it opens on Religion or Culture instead: see the end of this
  section.

Both rules were played before they shipped, each over 1,800 games of the
default genome with half the seats on each side of the rule, drawn by
`gene_screen` itself and compared inside each game:

| Seat | Lobby | Win rate | Cities lost per seat | Score share |
|---|---|---:|---:|---:|
| Assigned Science from the first turn, against no assigned race | Diplomacy closed | 24.7% against 10.6% (z +17) | 0.045 against 0.075 | +9% |
| `campus-before-the-army-2` off, against on | Every victory open | 17.9% against 15.1% (z +3.2) | 0.052 against 0.072 | +3% |

Survival was level in both. With Diplomacy closed, 1,798 of the 1,800 games
were won by Science and none by Religion, although 95 in 100 of the seats with
no assigned race founded a religion.

That test assigned Science directly, so the rule itself was then checked on 600
of the same maps. On the build without it, assigned Science led seats with no
race by 14.1 points (standard error 1.4). On the build with it the difference
was -1.1 (1.5): seats with no race now open the same way.

An earlier test of the same two rules read as a loss for both and was withdrawn.
Its switch took the seat's side from `g.seed` inside the AI. The planning view
carries a seed of its own that changes every turn, so no seat stayed on one side.
A per-seat test has to draw its sides outside the planning view.

### With every victory open, the wonders decide the session (2026-12-23)

In the 10,000 games of batch `20261223T015415Z-c66c`, those with every victory
open were won at turn 162, 182 or 202, when the Congress meets. A seat ends one
with about 17 of the 20 points whatever it plays for, 15 to 16 of them from
predicted votes. The points left come from wonders:

| Diplomatic seats and seats with no assigned race | Seats | Win rate | Won by turn 165 |
|---|---:|---:|---:|
| All | 14,937 | 20.4% | 5.3% |
| Statue of Liberty (4 points) alone | 1,672 | 54.1% | 9.9% |
| Statue of Liberty and Mahabodhi Temple (4 + 2) | 787 | 86.0% | 48.0% |

Seats that hold a wonder were often ahead already, so the table does not say
what the wonder is worth. A played test does. Only a founder may build the
Mahabodhi Temple, and it costs a third of the Statue. Over 1,800 games of the
default genome with every victory open, a coin decided whether each seat raced
for a Great Prophet (`enter-the-prophet-race-2`):

| Seat | Win rate | Won by turn 165 | Cities lost per 100 seats | Score share |
|---|---:|---:|---:|---:|
| Both kinds | +3.1 (z +3.6) | +2.5 (z +4.0) | -1.0 (z -1.8) | -2.1% (z -3.4) |
| No assigned race | +3.3 (z +2.9) | +2.7 (z +3.3) | +0.1 (z +0.1) | -1.5% |
| Assigned Diplomacy | +2.9 (z +2.5) | +2.2 (z +2.7) | -2.2 (z -2.8) | -2.7% |

A Diplomatic seat under `diplo-seat-wonder-claim` now races for a Prophet in
such a lobby whether or not `enter-the-prophet-race-2` is on. At Deity
`immortal-skips-the-prophet-race` still keeps it out: rivals there finish the
Mahabodhi Temple around turn 65.

The gain is against seats that do not race. With the rule in place, 286 of the
same maps were replayed: both groups founded a religion in 66 to 67 of 100
seats, four religions for six seats, and won alike (+0.9, standard error 2.2).

The same games priced `campus-buildings-first`, which had lost 0.5 points in the
open lobby over the older batches. It read +0.2 (z +0.2) and was left alone.

Two wider questions came back empty, from 120,000 seats split into two halves.
Gene pairs do not repeat from one half to the other: over 342,341 pairs the
correlation is 0.001, and the few that do repeat all involve
`lane-delegates-production-2`. A separate default genome for each victory
target gains an unassigned seat +0.3 points (standard error 0.7). Choosing
genes one at a time, for every target at once, loses nothing that can be
measured.

### The Statue's city is a weak one, and a trade route feeds it (2026-12-23)

The Statue of Liberty needs a Harbor beside its coast tile, so the city that can
build it is seldom a strong one. In 60 live Deity games (2026-12-04 to 12-23) it
made a median 22 Production, fourth of nine cities, and spent 21 turns on the
Statue. A route pays its Production to the city it starts from. The seat ran 5
to 6 routes and none started there.

`statue-city-starts-the-routes` starts them there while a wonder that pays
Diplomatic points is being built. Paired maps at Deity, every victory open,
against the field calibrated to stock Civilization VI
(`docs/CHEAT_SCALE.md`):

| 800 maps, seeds 905551000 to 905551799 | Without | With |
|---|---:|---:|
| Games won | 441 (55.1%) | 499 (62.4%), z +6.3 |
| The city's Production on the Statue | 18.4 | 23.0 |
| Turns spent on the Statue | 26.6 | 21.9 |
| Lost to a rival's Science victory | 348 | 291 |

An idle Trader elsewhere transfers to the city first and loses the rest of its
turn: `TELEPORT_TO_CITY` in the live game, `Action::TransferTrader` in the
engine.

### Which victory a free seat opens on (2026-12-23)

The test above compared Science with no assigned race. It did not compare
Science with the other victories. These tables do: the default genome of
2026-12-23, `production-first` on, 107 games a lobby, six players at Prince,
each seat's victory drawn at random (win rate, standard error 2 to 4 points):

| Seat | Every victory open | Diplomacy closed | Diplomacy and Religion closed |
|---|---:|---:|---:|
| Assigned Culture | 19.7% | **24.6%** | **30.1%** |
| Assigned Religion | 10.5% | 17.9% | 16.1% |
| Assigned Science | 9.3% | 12.7% | 14.7% |
| Assigned Diplomacy | 21.2% | 15.9% | 11.1% |
| Free | 22.3% | 10.1% | 10.7% |

A free seat did worst in the lobbies where it opened on Science. Religion
depends on who else is in the race. In four-player games with Diplomacy closed
(`production-first` still off), a seat alone in it won 83% and one with a single
competitor 12%.

A free seat then opened on the first of these (the order changed again on
2026-12-24, below):

1. Diplomacy, wherever it is open.
2. Culture, with five or more civilizations and no difficulty bonus in play.
3. Religion. It leaves for the next one on this list if its race is lost, or if
   between turns 50 and 100 (Online) a rival it has met follows a faith of its
   own and no rival follows ours. It used to need `religion-lane-hands-over`.
4. Culture, with no difficulty bonus in play or with Science closed.
5. Science, with four or more civilizations. Against a difficulty bonus it goes
   ahead of Religion.

The first version kept Religion first above Prince. It followed Elo tables
played before `production-first`. The three openings at the same tables, with
Diplomacy closed and the pool of `strategy_elo` around them:

| Players | Level | Religion first | Science first | Culture first |
|---|---|---:|---:|---:|
| 4 | Emperor | 8 of 33 | **18 of 31** | 13 of 31 |
| 4 | Immortal | 9 of 32 | 6 of 33 | 11 of 37 |
| 4 | Deity | 4 of 31 | 7 of 34 | 7 of 33 |
| 6 | Emperor | 8 of 57 | **18 of 50** | 17 of 53 |
| 6 | Immortal | 10 of 51 | **20 of 61** | 12 of 56 |
| 6 | Deity | 3 of 46 | **17 of 57** | 8 of 57 |
| | All | 42 of 250 | **86 of 266** | 68 of 267 |

Science against Religion is z +4.1 over all six rows, but four players at
Immortal went the other way. King was not played. A victory pays less when
several seats race for it, and here each opening had one seat.

Those games came before the planner could see which cities follow its religion
(#8970). Played again with that in, Science still leads with six players, 41 of
135 against 26 of 138 for Religion and 25 of 139 for Culture. With four players
the three are level: 15 of 57, 15 of 56 and 14 of 54.

`production-first` turned every free seat to Science at turn 120. A seat that
opened on Religion or Culture now keeps it.

Played at the same tables, with the pool of `strategy_elo` around them and
Diplomacy closed, Prince:

| Players | Before | Religion first | Culture first |
|---|---:|---:|---:|
| 4 | 13 of 49 | **21 of 48** | 17 of 47 |
| 6 | 9 of 60 | 14 of 59 | **19 of 59** |

On the genome before `production-first`, the new rule against the old one:

| Lobby | New | Old | |
|---|---:|---:|---|
| 2 players, Diplomacy closed | 57 of 67 | 40 of 72 | z +4.0 |
| 3 players, Diplomacy closed | 43 of 63 | 17 of 68 | z +5.5 |
| 4 players, Diplomacy closed | 67 of 117 | 25 of 122 | z +6.3 |
| 6 players, Diplomacy closed | 36 of 121 | 24 of 127 | z +2.0 |
| 6 players, Diplomacy and Religion closed | 45 of 128 | 31 of 134 | z +2.2 |
| 4 players, every victory open, opening on Religion | 38 of 115 | 53 of 119 | z -1.8, not shipped |

Staying in a contested race was tried too: on 55 four-player maps the seat won
31 when it could leave and 27 when it could not.

### An assigned Religion seat may leave too (2026-12-24)

A seat that chose Religion left a lost or contested race and an assigned one
played it to the end. About 70 in 100 assigned six-player seats at Prince ended
with fewer than three rivals on their faith, and 1 in 100 of those won. At Prince
and below, with three or more civilizations, no teams and Culture open, an
assigned seat now leaves on the same reading, always for Culture.

**Since 2026-12-25, among four or more, it leaves only once it can no longer found a
religion.** The table below is too favourable: where one table held two such seats, one
could leave and the other could not. The tournament switches `adaptive-early-victory` on and off
at random, and for a seat assigned Religion that gene decides only this. Three
batches at Prince with six players and Religion open, wins of seats:

| The seat | May not leave | May leave | z |
|---|---:|---:|---:|
| Founded a religion (70 in 100 left when they could) | **746 of 3648** | 2045 of 10868 | -2.2 |
| Founded none | 11 of 118 | **76 of 397** | +2.3 |

So a seat with a religion now plays a contested race out. Over the games where no
other seat was assigned Religion, the old rule won 74 of 231 with four players
against 76 of 240 for staying. With three it won 63 of 120 against 50 of 107, so
there it still applies.

Each seat drew the old rule at random (wins of seats, Prince, Religion open):

| Table | Stays | May leave |
|---|---:|---:|
| 6 players, the default table | 13 of 348 | **54 of 376** |
| 8 players | 3 of 263 | **36 of 275** |
| 4 players | 21 of 328 | **58 of 346** |
| 3 players | 36 of 208 | **64 of 189** |

The rule began at five players. With four it made no difference (50 of 195
against 56 of 210) while the other seats let a crusade through. Since #9506 they
defend their cities against conversion, a seat that stays wins far less, and the
three- and four-player rows were played after that.

Above Prince the seat plays the race out. For a day it left there too, with five or
more players and Culture and Diplomacy both open (#9572): 39 of 340 against 15 of
359 at Immortal and 49 of 338 against 29 of 317 at Deity. Those games came before
computer players were paid one step more (#9562). Since then leaving wins no more
than staying. Six players, every victory open:

| Difficulty | Stays | May leave |
|---|---:|---:|
| Immortal | 69 of 562 | 71 of 529 |
| Deity | 49 of 260 | 47 of 236 |

Seats in teams and on a live Civilization VI board play the race out too.

**A duel at Prince or below is left for Diplomacy**, when that is open (later the
same day). Duels on Pangaea with every victory open, wins of assigned seats:
(Too favourable: see "The same rules, counted against other strategies only" below.)

| Difficulty | Stays | May leave for Culture | May leave for Diplomacy |
|---|---:|---:|---:|
| Prince | 34 of 119 | 51 of 132 | **100 of 151** |
| Immortal | 65 of 127 | 55 of 132 | 69 of 134 |

Above Prince and with Diplomacy closed such a seat still plays the race out.

### The order again, once votes stay where they are cast (2026-12-24)

Until #9112 every seat of a simulated Congress moved its votes after seeing the
others', so every ballot ended on the winning side and paid its Diplomatic
point. Of the same 160 deals with every victory open, 140 ended by Diplomacy
with that and 53 without. The free seat still opened on Diplomacy and still
turned to Science at turn 120, and it won 7 in 100 six-player games there, where
an even share is 17.

Every victory open, each free seat's plan drawn at random and kept for the game
(wins of games):

| Table | Diplomacy, Science at 120 (the old rule) | Diplomacy, Culture at 120 | Diplomacy kept | Culture | Religion, else Culture |
|---|---:|---:|---:|---:|---:|
| 6 players, Prince | 18 of 253 | 49 of 260 | 47 of 244 | **65 of 244** | 55 of 257 |
| 4 players, Prince | 9 of 48 | 18 of 41 | 18 of 47 | 28 of 59 | 9 of 28 |
| 4 players, Prince, the last two alone | | | | 42 of 158 | **68 of 178** |
| 2 players, Prince | 8 of 24 | 16 of 24 | 9 of 20 | 12 of 17 | **28 of 29** |
| 6 players, Emperor to Deity | 13 of 68 | 14 of 61 | **23 of 76** | 12 of 67 | 18 of 70 |
| 4 players, Emperor to Deity | 8 of 50 | 7 of 46 | **16 of 56** | 8 of 45 | 18 of 52 |
| 2 players, Emperor to Deity | | | 1 of 64 | 1 of 65 | **13 of 69** |

Bold is what the rule now does. "Else Culture" is the race a seat goes to when
no Prophet is left for it or a rival holds to a faith of its own.

A free seat opens on the first of these that is open:

| | Prince and below | Above Prince |
|---|---|---|
| 5 players or more | Culture, Diplomacy, Religion, Science | Diplomacy, Science, Religion, Culture |
| 4 players | Religion, Culture, Diplomacy, Science | Diplomacy, Science, Religion, Culture |
| 2 or 3 players | Religion, Culture, Diplomacy | Religion, Diplomacy, and Culture if Science is closed |

It keeps that victory to the end, except that it leaves Religion as before. The
choices that are close: Religion against Diplomacy with four players above
Prince is level, and so is Religion against Culture with four at Prince when
the mixed tables are counted in. Three players were not played here.

A free seat that chose Diplomacy keeps `production-first`; one assigned
Diplomacy still stands aside. Over all the tables above a chosen one won 66 of
199 with it and 60 of 181 without.

### A team opens too, and shares the work (2026-12-24)

The opening rule passed over every game with teams, so a team seat had no
victory in mind until `production-first` turned it to Science at turn 120. The
default genome with each team's plan drawn at random (games won of games played
against a team on another plan, every victory open, Prince unless it says
otherwise):

| Plan of the whole team | 3 v 3 | 2 v 2 | 2 v 2, Immortal | 2 v 2 v 2 |
|---|---:|---:|---:|---:|
| Science at turn 120 (the old rule) | 14 of 47 | 10 of 81 | 4 of 35 | 17 of 81 |
| Science | 6 of 36 | | | |
| Culture | | | | 21 of 81 |
| Diplomacy | | | | 33 of 91 |
| Religion | 23 of 44 | 38 of 79 | 12 of 28 | |
| Religion, all but one leaving a contested race | 28 of 37 | 50 of 103 | | 30 of 92 |
| One founder, the others Science | **34 of 46** | | | |
| One founder, the others Culture | | **62 of 95** | **24 of 32** | **42 of 84** |
| One founder, the others Diplomacy | | 71 of 104 | 30 of 45 | |

Bold is the rule now. An even share is a half, and a third with three teams.

A team wins by Religion when each opponent follows any faith of its members, so
against a team that does not found, three founders win most: 79 of 104 with
three a side. Against one that does, they block each other. One founder is
enough for the block, and the others are free for the race the team wins on.
At tables where every team founded, one founder with two on Science won 25 of
40, two with one 18 of 34, and three 10 of 32.

With Religion closed the founder joins the others. With only Science and Culture
to win by, three a side, Science from the first turn won 14 of 20 and the old
rule 8 of 16. A person on the team is never counted on to found. Teams of four
were not played.

### A later start is won in the World Congress (2026-12-24)

The opening rule passed over games that start after the Classical era too. The
World Congress opens once the world reaches the Medieval era, so in those games
it is open from the beginning, long before another victory can be built. The
default genome, each seat's plan drawn at random, every victory open, Prince
unless it says otherwise (wins of games). At a Classical start the old rule was
Culture with six players and Religion with four or fewer:

| Start era | Players | No plan, Science at 120 (the old rule) | Culture | Science | Religion | Diplomacy |
|---|---:|---:|---:|---:|---:|---:|
| Classical | 6 | | 28 of 117 | 8 of 118 | 16 of 133 | **43 of 128** |
| Medieval | 6 | 8 of 141 | 21 of 164 | 10 of 144 | 11 of 141 | **70 of 130** |
| Industrial | 6 | 17 of 153 | 9 of 140 | 8 of 138 | 4 of 159 | **82 of 130** |
| Atomic | 6 | 13 of 135 | 5 of 155 | 8 of 130 | 1 of 146 | **93 of 154** |
| Renaissance, Immortal | 6 | 10 of 103 | 27 of 144 | 18 of 122 | 18 of 132 | **27 of 99** |
| Classical | 4 | | 46 of 179 | | 24 of 147 | **50 of 154** |
| Medieval | 4 | | 27 of 166 | | 19 of 153 | **74 of 161** |
| Renaissance | 4 | 10 of 105 | 21 of 120 | 11 of 124 | 18 of 117 | **90 of 134** |
| Medieval | 3 | | 18 of 124 | | 56 of 136 | **46 of 100** |
| Renaissance | 3 | | 25 of 124 | | 33 of 112 | **62 of 124** |
| Classical | 2 | | 32 of 123 | | **113 of 144** | 55 of 133 |
| Medieval | 2 | 51 of 120 | 40 of 109 | 23 of 126 | **107 of 126** | 79 of 119 |
| Renaissance | 2 | | 29 of 129 | | **92 of 137** | 79 of 134 |
| Industrial | 2 | | 40 of 130 | | 73 of 144 | **87 of 126** |
| Modern | 2 | 49 of 125 | 60 of 135 | 39 of 116 | 60 of 111 | **92 of 113** |

Bold is the rule now. A single seat on Diplomacy at a six-player table won 151
of 157 games from a Medieval, Industrial or Atomic start, since nobody else
contested it. Where two played for it one of them won 66 of 73, and where
three did 23 of 29.

With Diplomacy closed, Culture leads from a Medieval start with six players (49
of 192, the old rule 17 of 178). From the Renaissance on the plans are level or
the old rule is ahead, and it stays. In duels Religion led at every start until
both sides defended against it (last section).

Teams, against a team on another plan, three a side from a Medieval and a Modern
start and two a side from a Renaissance one:

| Plan of the whole team | 3 v 3, Medieval | 3 v 3, Modern | 2 v 2, Renaissance |
|---|---:|---:|---:|
| No plan, Science at 120 (the old rule) | 16 of 51 | 22 of 55 | 16 of 60 |
| One founder and the others, as from an Ancient start | **37 of 47** | 14 of 41 | 42 of 61 |
| Diplomacy | 33 of 44 | **50 of 51** | **58 of 67** |

From a Medieval start the founder's team beat the Diplomatic one 8 to 3, so
teams change plans from the Renaissance.

### A banked victory is followed by another (2026-12-24)

A lobby can require two to six kinds of victory from one civilization. A seat
that finished the one it was playing for went on playing for it. It now goes on
to Diplomacy, then Culture, Science and Score, whichever is open and not banked.

Six players at Prince, two victories required, the change drawn per seat (wins
of games):

| Lobby | Stays on the banked one (the old rule) | Diplomacy next | Science next |
|---|---:|---:|---:|
| Every victory open | 61 of 646 | **157 of 674** | 56 of 324 |
| Diplomacy closed | 20 of 269 | **54 of 229** | 46 of 222 |

With Diplomacy closed the two orders differ only in which of Science and Culture
follows a banked Score or Religion, and the default player opens on Culture, so
both send it to Science.

On 24 games of the site's own table (`clock_export --field site
--required-victories 2`) the winner finished on turn 210 on average, against 231
before, and none ran to the turn limit, against four.

### Computer seats split the races between them (2026-12-24)

The tables above ask which opening wins most often for one seat at a mixed
table, and every default seat then took that opening. Diplomacy and Religion do
not work that way. Six players at Prince on six kinds of map, each seat's plan
drawn at random (wins of seats on Diplomacy, by how many at the table play for
it):

| Map | One seat | Two | Three or more |
|---|---:|---:|---:|
| Lakes and Inland Sea | 60% | 20% | 16% |
| Water World | 59% | 28% | 20% |
| Islands | 54% | 20% | 11% |
| Continents | 45% | 14% | 11% |
| Fjords and Land Only | 44% | 23% | 9% |
| Pangaea and Small Continents | 23% | 12% | 11% |

So the opening is now chosen for the table. The last computer seat plays for
Diplomacy, the one before it for Religion and the rest for Culture, leaving out
a race the lobby has closed. From a Medieval start on, a third seat plays for
Diplomacy too. A person's rivals on the site are all default seats, so this is
the table they sit down at.

The measure is how often an opponent wins against it. One seat plays a plan drawn
at random, one of Culture, Science, Religion and Diplomacy, against a table of
default seats under the old rule and under this one, on the same maps:

| Players | Maps | Opponent won, old rule | Opponent won, now | Its best plan, old rule | Its best plan, now | Game ends, old rule | Game ends, now |
|---|---:|---:|---:|---:|---:|---:|---:|
| 6, Prince | 140 | 42 | **10** | 50% | 11% | 166 | 164 |
| 6, Prince, Small Continents | 120 | 40 | **10** | 61% | 16% | 168 | 164 |
| 6, Immortal | 71 | 37 | **12** | 74% | 26% | 145 | 127 |
| 4, Prince | 153 | 51 | **15** | 52% | 16% | 161 | 154 |
| 4, Immortal | 100 | 65 | **14** | 91% | 27% | 142 | 119 |
| 3, Prince | 100 | 34 | **5** | 63% | 26% | 159 | 129 |
| 8, Prince | 100 | 19 | **9** | 40% | 16% | 171 | 168 |
| 6, Prince, Diplomacy closed | 120 | 23 | **6** | 43% | 12% | 166 | 164 |
| 6, Immortal, Diplomacy closed | 100 | 33 | **3** | 95% | 5% | 135 | 123 |
| 4, Prince, Diplomacy closed | 100 | 20 | **5** | 33% | 11% | 163 | 151 |
| 3, Prince, Diplomacy closed | 100 | 18 | **11** | 41% | 35% | 161 | 140 |
| 6, Immortal, Diplomacy and Religion closed | 100 | 13 | **11** | 31% | 23% | 140 | 129 |
| 6, Medieval start | 100 | 26 | **9** | 40% | 12% | 167 | 152 |
| 6, Industrial start | 100 | 7 | **6** | 19% | 29% | 141 | 125 |
| 4, Medieval start | 100 | 20 | **8** | 43% | 14% | 159 | 147 |
| 3, Medieval start | 100 | 37 | **8** | 79% | 29% | 138 | 124 |

Splits that were played and not taken:

- Science for one or two of the remaining seats: level at Prince and Immortal
  with every victory open, and games end no sooner.
- No Religion seat with Diplomacy closed: the opponent wins as often as before,
  most of it by Religion.
- One Diplomacy seat from a Medieval start: the game ends 12 turns sooner still,
  but an opponent on Diplomacy won 10 of 24, against 3 of 24 with two.
- Both seats on Diplomacy with three players from a Medieval start, as before:
  an opponent on Religion won 27 of 34.
- A second or third Diplomacy seat among six from an Ancient start (2026-12-27).
  Among seats of equal strength it looked right: in 5,112 tournament games with
  every victory open, a seat on Diplomacy won 26% beside one other and one
  Religion seat, and 18% beside two others. Against a stronger player it is
  wrong. One seat alone had King's bonus, 130 maps for each plan it opened on,
  and won this many:

  | It opens on | One Diplomacy seat | Two | Three |
  |---|---:|---:|---:|
  | Culture | **27** | 39 | 43 |
  | Science | **98** | 106 | 114 |
  | Religion | **40** | 57 | 53 |
  | Diplomacy | **90** | 98 | 92 |

  Of the maps two seats changed, it did better on 92 and worse on 47 (z 3.8).
  A lone Diplomacy seat won around turn 162. Two took votes from each other,
  won around turn 169 to 182, and left it that much longer.

With both Diplomacy and Religion closed the seats all play for Culture, now at
every difficulty; above Prince that was Science. From a Renaissance start on with
Diplomacy closed, tables of four or more still open on nothing, since no split
did better there.

The split is for tables of our own players. On a live Civilization VI board the
other seats are the host's, so a live seat with no assigned victory keeps the
order from before: above Prince with four or more civilizations Diplomacy where
it is open. For its first hours the split reached that seat too and opened it on
Culture. With Diplomacy closed that order said Science until the next section.

### Among ten or more the rest play for Science, not Culture (2026-12-30)

The split leaves most seats Culture on level terms. Among ten that race is among the
weakest: its leader must out-draw the best of nine others. So from ten players on
those seats open on Science and stay on it (see "Among ten or more a race given up goes
to Science" below). Prince, Online, goals of the other seats dealt evenly, games won by free seats on
the same maps:

| Table | Maps | Culture | Building first | Science |
|---|---:|---:|---:|---:|
| League rules, 10 players | 200 | 13 of 276 (4.7%) | 26 (9.4%) | **53 (19.2%)** |
| League rules, new maps | 150 | 12 (6.3%) | 21 of 191 (11.0%) | **40 (20.9%)** |
| League rules, three in four seats free | 150 | 67 (5.9%) | 117 of 1,145 (10.2%) | **125 (10.9%)** |
| Standard board, 10 players | 150 | 10 (5.3%) | 17 of 188 (9.0%) | **24 (12.8%)** |
| Standard board, 12 players | 120 | 6 of 176 (3.4%) | | **19 (10.8%)** |

"Building first" is ProdMaxxer's plan, which names Science at turn 120. It was the first
candidate, and had won 20.3% against 4.6% while Science seats still left their race on
turn 75. Beside Science seats that stay it is the weaker plan: over the two new league
rows Science won 12.4%, building first 10.3% (z 3.8 between them) and Culture 5.9%
(z 9.4 against Science). Where three in four seats were free the strangers fell from
23.4% to 7.0%. The league rows are `gene_screen
--table-mix cpl:100`, the others `gene_screen --players` with every victory open.

**Beside named players nothing changes.** With the World Congress open the line-up
sends free seats to Diplomacy, and there that is right: at a standard table of ten it won
80 of 327 seats, and building first 53 of the same ones, most of the difference going to
SwingVote. With Diplomacy closed it sends them to Science already, which won 42 of 244
against 24 for building first.

**Eight or nine players build first where Religion and Diplomacy are closed**: on 8
seats free seats went from 5.0% to 20.5% (z 5.0). With every victory open eight gained
nothing (10.8% to 12.2%, z 0.6) and keep the split. Nine were not played. Science that
stays was not played below ten.

### Beside a person the others leave Religion to its seat (2026-12-27)

The split gives one seat Religion, but the Culture and Diplomacy seats still
raced for a Prophet for the beliefs, and most of them founded a religion. The
Religion seat gives its race up once a rival it has met holds to a faith of its
own. So the table spoiled its own crusade: in 520 six-player games beside a
strong person that seat was still on Religion at the end in 84, and won 6.

Beside people the other computer seats now found no religion, and the seat dealt
Religion plays its race to the end. In a game among computers nothing
changes. Nor does it in teams, where people are as many as computers or more,
where Religion is closed, where no seat is dealt it, or on a live Civilization VI
board.

Measured as before: one seat alone had King's bonuses and counted as the person,
every victory open, default seats without bonuses, the same maps with the rule
and without. Games the person won, on the same 42 maps for each opening, none of
them used while the rule was made:

| It opens on | 6 players: without | with | 4 players: without | with | 3 players: without | with |
|---|---:|---:|---:|---:|---:|---:|
| Science | 28 | **3** | 27 | **12** | 38 | 23 |
| Conquest | 34 | **11** | 23 | **16** | 39 | 31 |
| Diplomacy | 25 | **11** | 29 | **25** | 34 | 36 |
| Religion | 24 | **3** | 22 | **10** | 26 | 30 |
| Culture | 13 | **5** | 18 | **15** | 23 | 33 |
| all, of 210 | 124 | **33** | 119 | **78** | 160 | 153 |

With six players 97 games went to the person only without the rule and 6 only with
it, with four 61 and 20 (counted by map, z 10.3 and 4.9). With three only the
Diplomacy seat is left to stand aside, and the difference is within chance (35 and
28). The maps
the rule was made on said the same: 61 to 15, 73 to 38 and 81 to 75, of 120.

A person without bonuses, on Prince with six players, won 7 of 200 games without
the rule and none with it.

Two people at the table, each stood in for in the same way (either one's wins, 24
maps for each of the five plans):

| Players | Without | With |
|---|---:|---:|
| 6 | 94 of 120 | **77 of 120** |
| 4 | 98 of 120 | 104 of 120 |

So it holds where computers outnumber people. With other numbers of people that is
an assumption.

Five and eight players, played later on 40 maps for each of the five plans: the
person won 118 of 200 games without the rule and **37** with it at five players, 96
and **30** at eight. Of the maps that changed hands the person lost 88 and won 7 at
five, and lost 69 and won 3 at eight.

With six players the Religion seat wins most of those games, around turn 130. A
person set on conquest or Diplomacy often finishes by Science, which is why
Science wins count on those rows too.

**The person's own faith is answered at once.** On the first maps the rule alone
made a person who plays for Religion stronger, 12 of 24 games against 10: with
fewer founders about, their faith spread faster. So the seats answer it as they
do a founder with more bonuses (above, "against more bonuses it answers at
once"): no friendship, soldiers at home against the Missionaries, war at the first
city that turns. That brought it to 2, and it cost nothing against a person on
conquest, Culture or Diplomacy: they won 10 games of 72 with it and 18 without.

### And up to four players they no longer fight it (2026-12-31)

A small table answers every founder, a rule of 2026-12-24 that is older than the split
above. Beside a person it was kept for three and four players, so the last of our own
seats went to war with our own founder. In 26 of 174 games a strong person won among
four, only our own seats still held out against our faith; in 45 more one of ours and
the person did. With six players that war never came.

Now up to four leave it alone as larger tables do (`is_our_tables_faith`), if the
founder is a free seat. The person's faith and a named player's are answered as before.
Nothing changes with five players or more, among computers, in teams or on a live board.

A person's chair at Prince, every victory open, 1,450 maps nobody had used. Games the
person won, and what else changed:

| The person | Players | Maps | Before | Now | Our Religion wins | Games end |
|---|---:|---:|---:|---:|---:|---:|
| Strong, on Science | 4 | 150 | 103 | **64** | 36 to 78 | 147 to 134 |
| Strong, on Culture | 4 | 150 | 95 | **69** | 27 to 47 | 141 to 138 |
| Strong, on Diplomacy | 4 | 150 | 97 | **74** | 29 to 59 | 164 to 152 |
| Strong, on Religion | 4 | 100 | 18 | **13** | 4 to 9 | 160 to 160 |
| Strong, on conquest | 4 | 100 | 48 | **42** | 10 to 20 | 163 to 159 |
| Strong, free | 4 | 200 | 135 | **101** | 47 to 81 | 157 to 145 |
| Even, free, on Diplomacy or Culture | 4 | 300 | 9 | **0** | 152 to 235 | 149 to 129 |
| Strong, on Science, Culture or Diplomacy | 3 | 300 | 247 | **199** | 44 to 87 | 147 to 141 |

Where our seats have King's bonuses, on 100 maps each: an even person won 1 game before
and 0 now, one with King's bonuses on Science 6 and 1, one with Emperor's 35 and 15.

With six players the same rule won nothing (19 and 21 of 100), so it stops at four.

### And the seat on Religion keeps the peace with the person (2026-12-31)

Every computer seat goes to war with a person who leads the Culture race or the race to
space, and signs no pact with them. The seat that plays for Religion did so too, and at
war the person may condemn every Missionary it sends. In 151 of 300 four-player games a
strong person was the last one left to convert for five turns or more. Where our founder
was at war with them when that began, our Religion won 8 games and the person 65;
where it was not, 17 and 28.

A seat with a religion of its own that plays for Religion now opens no such war on a
person and may be their friend (`converts_a_person`). The other seats fight as before.
It holds at any table with two rivals or more, not on a live board.

The same maps as above, with the rule above in both columns:

| The person | Players | Maps | Before | Now | Our Religion wins |
|---|---:|---:|---:|---:|---:|
| Strong, on Science | 4 | 150 | 64 | **41** | 78 to 101 |
| Strong, on Culture | 4 | 150 | 69 | **56** | 47 to 73 |
| Strong, on Diplomacy | 4 | 150 | 74 | **59** | 59 to 73 |
| Strong, on Religion | 4 | 100 | 13 | **14** | 9 to 9 |
| Strong, on conquest | 4 | 100 | 42 | **28** | 20 to 34 |
| Strong, free | 4 | 200 | 101 | **86** | 81 to 95 |
| Even, free, on Diplomacy or Culture | 4 | 300 | 0 | **0** | 235 to 234 |
| Strong, on Science, Culture or Diplomacy | 3 | 300 | 199 | **173** | 87 to 115 |

Where our seats have King's bonuses, on 100 maps each: an even person won 0 games before
and 0 now, one with King's bonuses on Science 1 and 1, one with Emperor's 15 and 9.

With six players a strong person on Science won 19 of 100 games before and 17 with it.

### What did not convert the last opponent (2026-12-31)

With both rules above a strong person still wins 173 of 300 of these games among three
and 156 of 450 among four. Mostly everybody else follows our faith by then and the person
alone holds out for some 60 turns. Tried on `cf8996dfa3`, 400 maps a row, a strong person
on Culture or Diplomacy among three and four unless the row says otherwise. Games the
person won; "price" is a thing handed over for free, to see what it would be worth:

| Tried | Before | After |
|---|---:|---:|
| Price: 20 free Faith a turn from turn 50 | 202 | 191 |
| Price: 60 free Faith a turn | 202 | 178 |
| Price: the person can never found a religion (four players, every plan) | 149 | **72** |
| Our Culture and Diplomacy seats take the last Prophets and found nothing (same games) | 149 | 140 |
| Among three our second seat on Culture, not Diplomacy (every plan) | 231 | **255** |
| Price: the person's soldiers cannot condemn | 202 | **82** |
| The corps presses the last rival (`last_rival.rs`) one city at a time | 202 | **222** |
| It always presses | 202 | **227** |
| It never presses | 202 | 205 |
| Spreaders keep out of the person's land at war | 202 | 188 |
| And at peace too, until they can turn the majority in three turns | 202 | 196 |

Bold rows are beyond chance (p = 0.016 or less); of the others only 178 has p < 0.05, and
it is worth 6 of 100. Turning to the person's cities first moved 196 of 500 to 190.

So neither Faith nor charges are short: about 12 spreaders with 50 charges stand there.
The person's soldiers condemn 21 of them a game, one or two at a time, three in four
within three tiles of a city, a quarter to a third in the first three turns of a war. No
way of walking saved more than one in five. A Prophet cannot be kept from a person who
races for it: ours were first in 115 of 400 games. What was not tried: soldiers that stand
on the spreader's tile, and a pact that keeps the person at peace.

Alone against one of our seats a strong person won 374 of 400 duels, and 339 when that
seat kept to Religion.

### What did not hold a strong person at large tables, in duels and in the Culture race (2026-12-31)

A strong person is one of our own players in a person's chair with King's bonuses: 40% more
Production and Gold, 16% more Science, Culture and Faith. Prince, Online, every victory open.
All of this is closed.

**With six and eight players** (`929775dfe8`, Continents). Games the person won, by the plan
they were given; a second number is a second set of maps:

| The person | 6 players, of 100 | 8 players, of 60 |
|---|---:|---:|
| Free | 42, 37 | 22, 22 |
| On Diplomacy | 27 | 20, 19 |
| On conquest | 25 | 12 |
| On Culture | 21 | 10 |
| On Science | 15 | 15 |
| On Religion | 1 | 0 |

- It is the bonuses. On the 160 maps of the first free games a person without them won 1 and
  one with them 64. Without them they have less science than our best seat (80 a turn
  against 110 at turn 100, six players), with them more (200 against 111).
- The table's plans are right as they are. With one of our seats kept on Religion and the
  rest on Science the person won 117 of those 160, with all of ours on Science 122. Seats
  kept on a plan do not help the table's faith.
- No other seat of ours finishes first. Where only the person was left to convert and they
  won, one of ours was within 15 turns of their finish in 4 of 53 games.

**Our own seat picks well.** One `jack` beside `moonshot`, `swing`, `siege` and `tourist`, four
and six players, 320 maps: it won 90 games as it plays, 93 kept on Science, 79 on Religion,
**51** on Diplomacy, **30** on Culture.

**In a duel a capital that cannot fall would not help.** The person wins 165 of 374 duels by
conquest. With Domination off for both they won 359 of the same 400.

**In the Culture race** (`5f3ab77f55`, three and four players, 200 maps) the person on Culture
won 104 games. "Price" is a thing handed over for free:

| Tried | The person won |
|---|---:|
| As it is | 104 |
| Price: their Great Works earn no Tourism from turn 60 | **74** |
| Price: the same from turn 90 | **70** |
| Price: every other seat has half as many tourists again | **79** |
| Every other seat takes one Great Work every four turns from turn 100, without fail | 105 |
| Two | 98 |

Great Works pay nearly 60% of that person's Tourism, but they house about 20 at turn 100 and
50 at turn 130. Our first Spy stands in their cities at about turn 110. Among three the
thieves run out of slots after some ten works; among four they took 24, and it saved 8 games
of 100. Great People taken first would remove no more. A pillaged building keeps its works.

Bold is beyond chance (p < 0.001).

### A live seat above Prince opens on Religion when Diplomacy is closed (2026-12-24)

Our space race ends around turn 205 whatever the difficulty. In real six-player
games with Diplomacy closed, seats assigned Science won at a median turn 206 at
Prince (18 of 18), King (14 of 18) and Emperor (7 of 17), and won 8 of 127 at
Deity, where the opponents launch at a median turn 188. Seats assigned Religion
won 7 of 30 at Deity, at a median turn 167.

The same maps with our seat assigned each victory, against rivals held to real
ones' yields (`docs/GENE_SCREEN.md`, "Rivals on the real economy"):

| Our seat plays | Prince | King | Emperor | Deity |
|---|---:|---:|---:|---:|
| Science | 77 of 84 | 68 of 84 | 31 of 60 | 4 of 60 |
| **Religion** | 83 of 84 | **81 of 84** | **46 of 59** | **26 of 60** |

Median wins are at turns 206, 207, 205 and 197 for Science and 158, 165, 165 and
164 for Religion. Real games read 206 and 206 at Prince and King for Science, 158
and 164 for Religion.

Then the seat that has to choose, with no assignment and no lane's extra rules,
on 108 other Deity maps:

| It opens on | Won | Against Science, map by map |
|---|---:|---:|
| Science, as before | 15 | |
| **Religion, and keeps it** | **39** | won 31 it lost, lost 7 it won (z +3.9) |
| Religion, left for Culture once a rival holds to its own | 12 | 10 and 13 |

Leaving a contested race is right at a table of our own players and wrong here:
nearly every Deity rival that founds holds its faith at turn 50, and we convert
them later. So a live seat stays until no religion can be founded, and then
plays for Science as before. Prince followed on 2026-12-30, see below.

Culture was played on the same maps and is left out on purpose. The simulated
Culture seat won at Deity with several times the visitors that real seats have at
the same turn (75 to 184 at turn 184), and none of 58 real Deity Culture seats
won, so its simulated wins say nothing yet. For RHAI v5 see the next section.

### A live seat above Prince opens on Religion with Diplomacy open too, except against RHAI v5 (2026-12-24)

With Diplomacy open the same seat still opened on Diplomacy. That is right only
where the others leave the World Congress alone. The CIVVIS AI fix mod's rivals
now vote against a leader in Diplomatic points, and `--rival-contests-diplomacy`
does the same in the simulator (fitted on one live game, so it may be harsher).
Our seat assigned each victory, all six open, on the same maps:

| Rivals | Religion | Diplomacy | Won by one only |
|---|---:|---:|---:|
| Contest a Diplomatic win, Deity | **48 of 99** | 13 of 99 | 42 and 7 (z 5.0) |
| Contest a Diplomatic win, Emperor | **82 of 99** | 60 of 99 | 32 and 10 (z 3.4) |
| Leave it alone, Emperor | 111 of 112 | 111 of 112 | 1 and 1 |
| Leave it alone, King | 113 of 113 | 113 of 113 | 0 and 0 |
| RHAI v5, Emperor | 27 of 65 | 29 of 65 | 9 and 11 |
| RHAI v5, King | 45 of 66 | **55 of 66** | 4 and 14 (z 2.4) |

A Religion seat still collects Diplomatic points: against rivals that leave them
alone it won more than half its games that way.

RHAI v5 is the exception, and with Diplomacy closed as well. A free seat there
won 2 of 25 King games when it opened on Religion and 10 when it opened on
Science (won by one only: 1 and 9), and 0 and 1 of 24 at Emperor. All 10 wins in
29 real six-player games against it with every victory open were Diplomatic. The
game reports which AI mods its seats run (`rival_mods` in the seat event), so a
board whose rivals play RHAI v5 (`Game::rivals_play_rhai_5`) keeps the order from
before: Diplomacy, or Science with it closed.

### With every victory open the opening hardly matters at Deity (2026-12-30)

The same 150 maps (seeds from 996000000, `a48a6c5cf3`), six players at Deity, our
seat without a bonus, dealt a victory or left free:

| Our seat | Firaxis rivals | RHAI rivals | Out of the game, RHAI |
|---|---:|---:|---:|
| Religion | 143 | 75 | 42 |
| Diplomacy | 142 | 77 | 45 |
| Science | 140 | 62 | 59 |
| free (opens on Religion) | 144 | 70 | 48 |

Nearly all wins are Diplomatic whatever the seat plays for: 121 to 141 of them
against the Firaxis AI, 62 to 77 against RHAI. No difference from the free seat
passes z 1.5, so the opening stays.

**Nor is there a choice to learn map by map.** Against RHAI the free seat and the
one dealt Religion, which open alike, end differently on 35 of the 150 maps.
Religion and Diplomacy do on 24. What separates two victories on one map is
no larger than what separates two plays of the same one.

### Nor does changing over at turn 80 (2026-12-30)

The same 150 Deity maps, identical up to turn 80, then our seat goes over to each
victory in turn (#13101; seeds from 976000000 and 977000000). It opened on Religion
and has no bonus of its own:

| From turn 80 | RHAI rivals, every victory open | Firaxis rivals, Diplomacy closed |
|---|---:|---:|
| Religion, left alone | 83 | 34 |
| Religion, dealt again | 75 | 39 |
| Diplomacy | 84 | closed |
| Culture | 78 | 1 |
| Science | 73 | 2 |
| Domination | not played | 4 |

With Diplomacy closed every change loses. With it open nearly every win is
Diplomatic whatever the seat plays for, and no change does better than two plays of
the same victory differ. So there is no choice here for a learned rule to make.

### Below Deity Religion is still the best opening (2026-12-30)

Our seat dealt each victory on the same maps, six players, no bonus of its own
(`ffd5c827e5`). With Diplomacy closed, 150 maps a cell (seeds from 961000000):

| Difficulty | Firaxis rivals, Religion and Science | RHAI rivals, Religion and Science |
|---|---:|---:|
| King | **146** and 135 | **93** and 67 |
| Emperor | **129** and 81 | **26** and 17 |
| Immortal | **96** and 30 | **11** and 3 |

With every victory open, 100 maps a cell (seeds from 962000000):

| Difficulty | Firaxis rivals: Religion, Diplomacy, Science | RHAI rivals: the same |
|---|---:|---:|
| King | 100, 100, 100 | 92, 86, 92 |
| Emperor | 99, 99, 99 | 69, 68, 64 |
| Immortal | 92, 95, 95 | **53**, 41, 38 |

So a live seat keeps opening on Religion in both lobbies. The Science opening
below is for the lobby with Religion closed as well.

### Prince opens the same way once Diplomacy is closed (2026-12-30)

Prince was the last level with an opening of its own: Culture, among five or more,
in every lobby. With Diplomacy closed a live seat there now opens as at the other
levels, on Religion, or on Science with that closed too. A free seat without a
bonus, six players, the old opening and the new one on the same maps, two blocks of
150 a cell (seeds from 981000000 and 982000000; `004aaf42f1` and `d182b65813`):

| Victories closed | Rivals | Culture, as before | Now | Maps gained / lost | z |
|---|---|---:|---:|---:|---:|
| Diplomacy | Firaxis | 150 of 300 | **274**, Religion | 132 / 8 | 10.5 |
| Diplomacy | RHAI | 168 | **237**, Religion | 88 / 19 | 6.7 |
| Diplomacy, Religion | Firaxis | 136 | **290**, Science | 158 / 4 | 12.1 |
| Diplomacy, Religion | RHAI | 147 | **207**, Science | 80 / 20 | 6.0 |
| none | Firaxis | **299** | 296, Religion | 1 / 4 | -1.3 |
| none | RHAI | **293** | 292, Religion | 6 / 7 | -0.3 |

**Religion or Science, with only Diplomacy closed.** A seat dealt Science on the same
600 maps won 294 of 300 against the Firaxis AI, where Religion won 274 (z 3.7), and
216 against RHAI, where Religion won 237 (z 2.3). Together it is even, 58 maps to 57.
Religion wins 35 to 50 turns sooner and is the choice at every other level, so it is
the choice here. (The Firaxis AI banded together against a founder in those games. Since
#13233 it does not, and Religion won 148 of 150 to 141 for Science.)

With every victory open there is nothing to gain, so Culture stays there. A seat that
takes Religion now also stays in a race a rival contests, and goes over to Science,
no longer Culture, when it founds none, as above Prince.

### Four players with a bonus open on Religion too (2026-12-30)

`tools/opening_audit.py` plays a lobby again: the seat as it chooses for itself, and
dealt each other victory, on the same maps. It is for this section, whose choices have
gone out of date within days. Its first reading, after the simulated rivals stopped
banding together against a founder (#13233), Diplomacy closed, 150 maps a row (seeds
from 890000000, 891000000, 892000000, 895000000 and 896000000):

| Players | Difficulty | Rivals | The seat's own bonus | It opens on | Won | The other | Won | Gained / lost | z |
|---|---|---|---|---|---:|---|---:|---:|---:|
| 4 | Deity | RHAI | Emperor's | Science | 90 | Religion | **125** | 39 / 4 | 5.3 |
| 4 | Deity | RHAI | Emperor's | Science | 88 | Religion | **118** | 36 / 6 | 4.6 |
| 4 | Deity | RHAI | Emperor's | Science | 87 | Religion | **122** | 45 / 10 | 4.7 |
| 4 | Deity | RHAI | Deity's | Science | 142 | Religion | 145 | 7 / 4 | 0.9 |
| 4 | Deity | Firaxis | Emperor's | Science | 134 | Religion | **150** | 16 / 0 | 4.0 |
| 4 | Immortal | RHAI | Emperor's | Science | 123 | Religion | **139** | 19 / 3 | 3.4 |
| 4 | Emperor | RHAI | Emperor's | Science | 146 | Religion | 149 | 4 / 1 | 1.3 |
| 6 | Deity | RHAI | Emperor's | Science | 82 | Religion | 88 | 25 / 19 | 0.9 |
| 6 | Deity | RHAI | Deity's | Science | 140 | Religion | 133 | 6 / 13 | -1.6 |
| 6 | Deity | Firaxis | Emperor's | Science | 144 | Religion | 149 | 5 / 0 | 2.2 |
| 6 | Deity | Firaxis | Deity's | Science | 149 | Religion | 149 | 0 / 0 | 0.0 |
| 6 | Immortal | RHAI | Emperor's | Science | 121 | Religion | 118 | 18 / 21 | -0.5 |
| 6 | Deity | RHAI | King's | Religion | **51** | Science | 27 | 11 / 35 | -3.5 |
| 6 | Deity | Firaxis | King's | Religion | **139** | Science | 119 | 4 / 24 | -3.8 |
| 8 | Deity | RHAI | Emperor's | Science | **81** | Religion | 49 | 9 / 41 | -4.5 |
| 10 | Deity | RHAI | Emperor's | Science | **77** | Religion | 28 | 7 / 56 | -6.2 |
| 4 | Deity | Firaxis | none | Religion | **109** | Science | 8 | 0 / 101 | -10.0 |
| 8 | Deity | Firaxis | none | Science | 24 | Religion | 34 | 25 / 15 | 1.6 |
| 8 | Deity | Firaxis | none | Science | 24 | Religion | 22 | 16 / 18 | -0.3 |
| 6 | Prince | Firaxis | none | Religion | **149** | Science | 141 | 1 / 9 | -2.5 |
| 10 | Prince | RHAI | none | Science | **68** of 100 | Religion | 32 | 4 / 40 | -5.4 |

So among four a seat with a bonus of Emperor's or more now opens on Religion, as one
without does. Everywhere else the choice stands. Culture was the worst of the three in
each of the five lobbies it was dealt in. With every victory open, ten players at Prince,
all five openings won 96 to 99 of 100. (The ten-player Prince games were played before
#13233, which changes nothing for RHAI's players there.)

The changed seat, choosing for itself, before and after on the same maps, two blocks of
150 each (from 896000000 and 897000000), four players, Diplomacy closed, Emperor's bonus:

| Difficulty | Rivals | Before | After | Gained / lost | z |
|---|---|---:|---:|---:|---:|
| Deity | RHAI | 181 of 300 | **258** | 89 / 12 | 7.7 |
| Deity | Firaxis | 264 | **298** | 35 / 1 | 5.7 |
| Immortal | RHAI | 240 | **275** | 46 / 11 | 4.6 |

With six players, no bonus, Diplomacy open or Religion closed all 120 games played
were the same before and after. A conquest that takes nothing still leaves for Science there
(`stalled_conquest_takes_science.rs`); that was not played again.

### Two looks for more Religious wins at Deity, neither with a gain (2026-12-30)

A seat dealt Religion, Diplomacy closed, six players. In lost games its wounded
Missionaries and Apostles spend hundreds of turns walking home to heal, so the reach
of `wounded-spreader-spends-far-from-home`, which has them spend a charge on a city
near them first, was played at five values. 450 maps a row, 300 against the Firaxis
AI without a bonus and 150 against RHAI with Emperor's:

| Reach | Won and lost against 4 tiles | z |
|---|---:|---:|
| no such rule | 14 and 31 | -2.5 |
| 2 tiles | 19 and 21 | -0.3 |
| **4 tiles, as it is** | | |
| half the way home (#13129) | 9 and 19 | -1.9 |
| any city nearer than home (#13128) | 14 and 20 | -1.0 |

So the rule earns its place and 4 tiles is right. (The two longer reaches were played
from seed 984000000 on hosted runners, the others from 985000000.)

Then thirteen faith rules that no live Religion seat plays, each drawn at random on 600
maps against the Firaxis AI (seeds from 986000000). The best, at +6.3 points and z 1.9,
was `counterweight-from-the-first-convert`. It and the next three together
(`religion-seat-takes-the-debater`, `religion-founder-heads-for-the-ocean`,
`temple-claim-outranks-builders`) won 58 of 300 fresh maps (from 987000000), and the
seat without them 60. None is switched on. The other nine read between +1.9 and -7.1
points; the lowest was `converter-gets-no-pact`, z -2.2.

In those games the Firaxis AI banded together against a founder, which cost the seat
half its wins (`docs/DEITY_GENE_SCREEN.md`). Without that, on 900 new maps (from
893000000), the same thirteen read between +9.3 and -3.3 points. The best two,
`religious-veto-defence` (z 2.2) and `religion-seat-takes-the-debater` (z 1.4), won 102
of 300 fresh maps together (from 894000000 and 894100000) and the seat without them 111.
So still none is switched on. The reaches were not played again.

### With Religion and Diplomacy closed a live seat above Prince opens on Science (2026-12-30)

This replaces the Culture opening of 2026-12-24, below. A free seat without a
bonus, six players, Science, Culture, Domination and Score open, the old opening
and the new one on the same maps, two blocks of 150 a cell (seeds from 988000000
and 989000000; at Deity 986000000 and 987000000):

| Difficulty | Firaxis rivals, Culture to Science | z | RHAI rivals, Culture to Science | z |
|---|---:|---:|---:|---:|
| King | 162 to **254** of 300 | 8.1 | 79 to **126** of 300 | 5.2 |
| Emperor | 93 to **121** | 2.7 | 9 to 16 | 1.6 |
| Immortal | 32 to **56** | 3.0 | 1 to 6 | 2.2 |
| Deity | 12 to **23** | 2.2 | 0 to 1 | 1.0 |

No block of the sixteen has fewer wins on Science. Seats dealt the two victories
say the same against the Firaxis AI: 73 and 114 of 250 at Emperor, 26 and 45 at
Immortal, 12 and 20 of 300 at Deity.

The games of 12-24 had it the other way round, on the same kind of table. Both
the simulated rivals and our Science play have changed since, and which of them
turned it was not looked into. These are simulated games; a table of four was not
played, and follows the same rule as before.

### A live seat above Prince opens on Culture when Religion and Diplomacy are closed (2026-12-24)

**Replaced on 2026-12-30, see above.**

With both closed the same seat opened on Science. Our seat assigned each victory,
on the same maps, six players, Science, Culture, Domination and Score open, rivals
held to real ones' yields and pace (`--rival-rung -2 --rival-live-yields
--rival-war-pace 100 --rival-space-floor 57 --rival-victory-pace 700 --rival-lanes
science:100`):

| Difficulty | Culture | Science | Won by one only |
|---|---:|---:|---:|
| Emperor | **66 of 117** | 39 of 117 | 39 and 12 (z 3.8) |
| Immortal | **70 of 231** | 27 of 231 | 56 and 13 (z 5.2) |
| Deity | **25 of 128** | 6 of 128 | 22 and 3 (z 3.8) |

It wins sooner as well: at a median turn 189, 186 and 176, against 204, 198 and
193. Real games with both closed are too few to settle it: since 12-12, King to
Immortal and no RHAI, a Culture seat won 6 of 9 and a Science seat 7 of 16. At
Deity a Science seat won 1 of 12, and no Culture seat has played there.

What this does not show: each assigned seat played with its own lane's extra rules
(`deploy/lane-force-on/`), which a free seat does not get; King was not played;
and rivals' visitors come a little early in the simulator at Emperor, which helps
Culture. Against RHAI v5 the two were level (Prince 42 and 33 of 81, King 18 and 18
of 79, all races but Diplomacy open), so that board keeps Science. A table of three
opens on nothing there, as before.

### A Domination seat with no war going leaves conquest (2026-12-24)

SiegeTheDay no longer does (2027-01-01): it conquers to the last turn, whatever that
costs it in wins ([ELO.md](ELO.md)). What follows is about every other seat assigned
Domination.

A seat assigned Domination expanded until turn 125 of an Online game. Then
`stalled-conquest-takes-science` found no rival capital in its hands and gave it
Science. Of 6,275 such seats in one six-player tournament batch at Prince
(`20261224T150535Z-b9f9`, random genomes) none won by conquest and 11 in 100
won at all, where an even share is 17. Science is the wrong place to go there:
it ends around turn 200 and Culture around 181.

At Prince and below, against two rivals or more and without teams, two things
changed:

- a stalled conquest goes to Culture (with three players since 2026-12-26 to
  Diplomacy, see below);
- a seat at peace with every major, holding no city one of them founded, goes
  there from 30% of the clock (turn 75) instead of waiting for turn 125.

Each seat drew the old rule or the new one at random (wins of seats, Prince):

| Table | Old rule | New rule |
|---|---:|---:|
| 6 players, the default table | 6 of 326 | **54 of 329** |
| 4 players | 10 of 204 | **48 of 200** |
| 3 players | 26 of 295 | **130 of 308** |
| 8 players | 10 of 283 | **49 of 266** |

At the default table four seats in six are free and split the races as above.
The new rule was first merged with other figures for these tables: in those games
every Domination seat, under both rules, also went to war from turn 50, a trial
that is not in the code. The games above were played without it.

Neither half does much alone. In a first run, with six players and every plan
dealt at random, and counting only seats without that trial, 2 of 114 won under
the old rule, 5 of 117 with Culture at turn 125, 5 of 95 with Science from turn
75, and 27 of 103 with both.

A seat that leaves takes fewer cities: 0.10 a game against 0.24 at the default
table. Going to war from turn 50 was tried as a rule of its own. The army grew by
a third, the seat still declared few wars, and it won 40 of 447 against 39 of
429.

**Above Prince such a seat leaves at turn 75 too, for Science** (later the same
day). Wins of seats, for the same seat leaving at either time:

| Table | Science, at turn 125 | Science, from turn 75 |
|---|---:|---:|
| Emperor, 6 players | 8 of 196 | **17 of 155** |
| Immortal, 6 players | 11 of 441 | **50 of 477** |
| Deity, 6 players | 3 of 182 | **19 of 163** |
| Immortal, 4 players | 19 of 315 | **44 of 312** |
| Immortal, 3 players | 40 of 304 | **83 of 314** |
| Immortal, 8 players | 8 of 218 | **24 of 207** |

Culture is not the better place there. In the same games as above, seats leaving
at turn 75 for Culture won 19 of 157 at Emperor, 16 of 216 at Immortal and 10 of
165 at Deity, where Science won 17 of 155, 25 of 209 and 19 of 163. King
follows the same rule and was not played.

These games were played before every difficulty from Prince up began to pay
computer players one step more (#9562). At Deity as it is now, 18 of 245
six-player seats won with the rule and none of 239 with the one it replaced.

In teams and on a live Civilization VI board nothing changes.

**In a duel such a seat leaves at turn 75 as well** (later the same day): for
Culture when Religion is closed, at any difficulty, and for Diplomacy at Prince
and below when it is open. Duels at Prince, Pangaea, wins of assigned seats:
(Too favourable: see "The same rules, counted against other strategies only" below.)

| Goes to | Every victory open | Religion closed |
|---|---:|---:|
| Science, at turn 125 (the old rule) | 33 of 94 | 12 of 105 |
| Science, from turn 75 | 36 of 115 | 13 of 110 |
| Culture, from turn 75 | 53 of 98 | **91 of 122** |
| Diplomacy, from turn 75 | **73 of 97** | 63 of 115 |

At Immortal nothing beat the old rule with every victory open, so there it stays:

| Goes to | Every victory open | Religion closed |
|---|---:|---:|
| Science, at turn 125 (the old rule) | 34 of 77 | 20 of 78 |
| Science, from turn 75 | 31 of 77 | 20 of 69 |
| Culture, from turn 75 | 36 of 81 | **63 of 73** |
| Diplomacy, from turn 75 | 35 of 74 | 37 of 72 |

With Diplomacy closed at Prince, Culture won 33 of 60 and the old rule 27 of 51, so
that does not change either. With Religion closed as well Culture won 48 of 64
against 16 of 49. At King, with only Religion closed, it won 22 of 24 against 3
of 19, and at Deity 15 of 16 against 4 of 22.

### A Science seat that trails leaves for Culture (2026-12-25)

(Since 2026-12-31 only a duel is left: see "With three players or more a Science seat that
trails stays on Science".)

At Prince a Culture victory lands around turn 156 of an Online game and a Science
one around turn 175, so few seats assigned Science live to finish. Three ways of
leaving for Culture were dealt at random among those seats, at tables that also
seated Culture, Religion, Domination, Diplomacy and default seats (random
civilizations, every victory open in half the games and Diplomacy closed in the
other half; wins of the seats assigned Science):

| Players | Stays | From turn 75 unless it leads | At turn 75, always | From turn 100 unless it leads |
|---|---:|---:|---:|---:|
| 4 | 8 of 138 | **30 of 160** | 40 of 129 | 13 of 147 |
| 6 | 12 of 280 | **36 of 248** | 54 of 246 | 15 of 223 |

"Leads" is more science a turn than any rival it has met. Technologies do not count:
a native seat's view of a rival holds none, which was found after the table was
played. With the count the game shows for each met rival, 95% of the seats left
instead of 79% and won 58 of 343 against 41 of 346 (six players, 600 games, z +1.9;
always leaving won 56 of 328). That is within chance and would leave next to no
Science play, so the rule stands as it was measured.
Bold is the rule now, at Prince and below with three civilizations or more. Leaving
whatever the standing wins more, since even a seat a third ahead in science at
turn 75 won more often by Culture (21 of 44 against 5 of 28 that stayed, four
players). It was not taken because it leaves no strategy that plays Science.
The seats already on Culture did not pay for it. With none, one and two or more
leavers beside them they won 30%, 31% and 38% of their games with four players,
and 20%, 19% and 21% with six. With six players 10 of the 36 wins under the new
rule were still by Science.

What did not make Science itself faster, in games where every seat played it:
counting Science in full from turn 50 (172 of 800, against 418 of 1,600 as now), and
industry alone to turn 75 (210 of 800). `science-multiplier-payoff` read +8.2
points (z +3.6) as the best of 22 switches and -1.6 (z -0.4) on new maps.

**With three civilizations the rule was added later the same day.** Two sets on
different maps (52x32, four city-states, random civilizations, half with Diplomacy
closed), wins of the seats assigned Science:
(Too favourable: see "The same rules, counted against other strategies only" below.)

| Set | Stays | From turn 75 unless it leads | At turn 75, always |
|---|---:|---:|---:|
| 500 games | 24 of 166 | **29 of 133** | 44 of 141 |
| 523 games | 19 of 202 | **56 of 202** | 62 of 205 |

In the second set 22 of the 56 wins under the rule were still by Science. Leaving for
Diplomacy unless it led won 29 of 150 in the first. Since #10525 that wins more, and it
is the rule now where every victory is open (see below).

**In a duel at Prince or below it leaves on the same reading** (later the same day),
for the victory a stalled conquest takes there: Diplomacy with every victory open,
Culture with Religion closed. Duels on Pangaea (44x26, three city-states, random
civilizations), wins of the seats assigned Science, all from turn 75:
(Too favourable: see "The same rules, counted against other strategies only" below.)

| Closed | Stays | Culture unless it leads | Diplomacy unless it leads | Always |
|---|---:|---:|---:|---:|
| nothing | 37 of 137 | 38 of 137 | **67 of 139** | 68 of 133 |
| Religion | 13 of 95 | **43 of 98** | 18 of 88 | 71 of 93 |
| Religion and Diplomacy | 0 of 61 | **25 of 51** | | 44 of 55 |
| Diplomacy | **32 of 55** | 20 of 57 | | 22 of 47 |

"Always" went for Diplomacy in the first row and for Culture in the others. Bold is
the rule. With only Diplomacy closed the seat stays: Science and conquest won it
half of those duels. With Religion closed a lead in science at turn 75 won little,
and leaving whatever the standing won most. It was not taken then, for the reason above:
it leaves no strategy that plays Science there. Since 2026-12-26 it is the rule: see "In a
duel without Religion both always play for Culture" below.

**Above Prince it leaves a duel for Culture when Religion is closed** (the same day).
The same duels, Religion closed:
(Too favourable: see "The same rules, counted against other strategies only" below.)

| Difficulty | Stays | Culture unless it leads | Diplomacy unless it leads | Always Culture |
|---|---:|---:|---:|---:|
| King | 2 of 55 | **23 of 41** | 4 of 45 | 32 of 47 |
| Emperor | 3 of 47 | **22 of 50** | 10 of 57 | 29 of 45 |
| Immortal | 7 of 67 | **26 of 57** | 13 of 69 | 37 of 70 |
| Deity | 7 of 54 | **23 of 43** | 6 of 57 | 25 of 46 |

In half of the games at King, Emperor and Deity Diplomacy was closed as well, and it
made no difference (36 of 69 against 6 of 77). With every victory open at Immortal
staying won 27 of 60, Culture 32 of 74 and Diplomacy 23 of 54, so there it stays.

### With six players and Diplomacy closed it stays on Science (2026-12-27)

A Rock Band's concert no longer counts through the percentages of a turn's own Tourism
(#11413). In the first 10,000 tournament games with that and the rest of the day's
changes, Culture decided 35.4% of the games and Science 36.4%; in the 10,000 before, 42.5%
and 30.9%. So the switch to Culture was played again on a main that has it (`5088d9a81`): one
assigned Science seat a game, both ways on the same maps, six players at Prince,
Diplomacy closed in every game and Religion too in half of them (Online speed,
Continents, random civilizations). Games it won:

| Lobby | Maps | Leaves for Culture | Stays on Science | Only staying : only leaving | z |
|---|---:|---:|---:|---:|---:|
| Diplomacy closed | 150 | 18 | **24** | 13 : 7 | +1.3 |
| Diplomacy and Religion closed | 150 | 28 | **32** | 13 : 9 | +0.9 |
| Together | 300 | 46 | **56** | 26 : 16 | +1.5 |

That is within chance. It stays because the rule set before the last games were in was to
stay if it did at least as well: a Science seat then plays its own race, and one more
strategy plays Science. Tables of other sizes were not played again and keep leaving.

### Among ten or more a race given up goes to Science, not Culture (2026-12-30)

Both rules that give a race up for Culture on level terms were measured with three to
eight players. At a table of ten nearly nine in ten Science seats left on turn 75, and
few won: Culture's leader must out-draw the best of nine others there. So from ten
players on a Science seat stays on Science, and a stalled conquest goes to Science.
Prince, Online, the same maps under both rules, games won by the seats concerned:

| Table | Seat | Maps | Before | Now | z |
|---|---|---:|---:|---:|---:|
| League rules | assigned Science | 200 | 36 of 281 (12.8%) | **59 (21.0%)** | 3.3 |
| League rules | assigned Domination | 200 | 6 of 251 (2.4%) | **25 (10.0%)** | 4.0 |
| League rules, new maps | assigned Science | 200 | 46 of 252 (18.3%) | **61 (24.2%)** | 2.2 |
| League rules, new maps | assigned Domination | 200 | 5 of 237 (2.1%) | **21 (8.9%)** | 3.4 |
| Standard board | MoonshotMaxxer | 200 | 16 of 233 (6.9%) | **45 (19.3%)** | 5.1 |
| Standard board | SiegeTower | 200 | 0 of 260 (0.0%) | **30 (11.5%)** | 6.3 |

The league rows are `gene_screen --table-mix cpl:100` with the goals dealt evenly; the
standard rows `clock_export` with named players, every victory open. The last four rows
carry other rules under test for other seats: free seats built first in all four, and in
the last two seats that build first named Science at turn 75.

Seats that build first pay for it. They used to win Science when the others left it: at
the league table they fell from 25.9% to 10.5%. Culture seats gain, with fewer beside them
(6.3% to 16.8%). Seven to nine players were not played and keep the old rules, as do
live boards, teams and every level above Prince.

### A Science seat at a league table of ten takes the Colosseum early (2026-12-31)

The league pays a city 8% more of every yield but Food at three spare Amenities and 16%
at five, and the Colosseum gives two to every city within six tiles. Its best players
have it by about turn 50; at our tables it stood in 52 games of 100 by turn 80. Given
free to half the seats on turn 58, it was worth 12.5 wins of 100 to a seat on Science or
without a victory of its own (500 maps, z 6.8), the most of eight Wonders.

So a seat on Science takes Games and Recreation right after its first government, has the
city that weighs best on reach and speed build the Entertainment Complex, the Arena and the
Wonder, and lets Builders clear Woods into it (`advanced/league_colosseum.rs`). One seat can
own it, so one Science or free seat a table was dealt the rule and compared with the others
at the same table. `gene_screen --table-mix cpl:100`, goals dealt evenly:

| Version | Maps | More wins of 100 | z |
|---|---:|---:|---:|
| Without the civic and the Woods | 1,000 | +2.1 | 1.1 |
| As it ships | 1,000 | **+4.8** | 2.9 |
| As it ships, new maps | 500 | +2.6 | 1.2 |
| As it ships, all of them | 1,500 | **+4.1** | 3.1 |

It held the Wonder on turn 80 in 63 games of 100 and on turn 60 in 8, still later than the
league's best. Its cities stood three steps higher in Amenities on turn 100, with 3% more
Production and 4% more Science. As it ships, every Science and free seat of a table has the
rule and they race each other for it. 200 new maps were played on main and with the rule:
those seats stood 2.6 steps higher in Amenities a table on turn 80 (z 6.5), and one of them
won 62 games of 100 with it and 66 without (error 3.4, z -1.2). So the rule helps a seat
against others that lack it; for the group no gain shows, and no sure loss. The Oracle
(-2.5) and the Great Library (+3.7, z 2.0), claimed in the same way, missed their marks
and were left out. Stock rules, smaller tables, other goals, teams and levels above
Prince were not played and keep what they had. A live league game with ten players on
level terms plays the rule too, though all of this was measured in simulated ones.

### And sends its Traders to Pingala's city (2026-12-31)

In the league every domestic route that ends in the city Pingala sits in pays 3 Science and
1 Food more once he has the title for it. The league's best players take that title second
and point every Trader there. Ours took it last, and 1.8 of a seat's routes ended in any one
city on turn 80: a city sends one route to each destination and its Trader comes home to it,
so a city's second Trader finds the hub served.

So a seat on Science takes the title right after Researcher, and from Rocketry on the Space
Initiative right after that. An idle Trader moves to the city of ours whose best route is
worth 15% more (`advanced/league_hub.rs`). 3.8 routes then ended in one city on turn 80.
Each Science or free seat of 1,000 league maps (`gene_screen --table-mix cpl:100`) had the
rule by a coin of its own and was compared with the others at its table:

| | Without | More with the rule | z |
|---|---:|---:|---:|
| Wins of 100 | 15.5 | **+4.7** | 3.2 |
| Science on turn 80 | 114 | +12 | 8.6 |
| Science on turn 125 | 497 | +37 | 5.8 |
| Production on turn 100 | 527 | +27 | 5.4 |

On 500 new maps, with what the league's Wonders and buildings pay corrected, it won 4.7
more again (error 2.0, z 2.3), with 33 more Science on turn 125.

A rule for routes to allies, dealt in the same games, won 1.0 (z 0.7) and was left out. The
rule answers where it was measured: the league's rules, ten players or more, level terms, a
seat on Science.

### And lays its Industrial Zones and Aqueducts out for each other (2026-12-31)

An Industrial Zone earns 2 points from every Aqueduct and Dam beside it, the Craftsmen
double them and a coal plant pays them again. The league's best players stand two zones
between two Aqueducts and show 5 to 7 points a zone; ours earned 2.9 on turn 100.

So a seat on Science has its zones, Aqueducts and Dams ordered on the plots of the city
where they pay each other most, what could still be built counted
(`src/game/adjacency/zone_layout.rs`), and a city builds the Aqueduct or the Dam once that
pays within 30 turns and sooner than anything else
(`advanced/production_first/zone_layout.rs`). It was dealt in the 1,000 games of the
section above, by a coin of its own:

| | Without | More with the rule | z |
|---|---:|---:|---:|
| Wins of 100 | 16.1 | **+4.0** | 2.7 |
| Production on turn 100 | 528 | +28 | 5.4 |
| Production on turn 125 | 774 | +42 | 6.2 |
| Science on turn 125 | 509 | +18 | 2.7 |

On 500 new maps, with what the league's Wonders and buildings pay corrected, it won 1.6 more
(error 1.9, z 0.8), with 52 more Production on turn 125 (z 6.0): above 0, as the mark asked,
but no proof alone. Over all 1,500 maps it won 3.1 more (error 1.2, z 2.6).

Woods cleared into the last ship in the same games won 0.3 (z 0.2) and were left out. The
rule answers for the same seats as the one above.

### With three players or more a Science seat that trails stays on Science (2026-12-31)

At Prince and below, with every victory open, a seat on Science that fell behind in
science between turns 75 and 125 left for Diplomacy (see "With three players a race given
up goes to Diplomacy" below). That was measured before tables voted against whoever is
about to win the World Congress (#13038). In the six-player games of these tests Diplomacy
ended 361 of 640 before it and 58 of 640 after. Now such a seat plays Science to the end.

Both versions sat at every table, on new maps, Prince, Online, 250 turns, Continents, the
other seats drawn from the other strategies. Games won of 100:

| Players | Strategy | Maps | Leaves for Diplomacy | Stays | Difference (error) |
|---:|---|---:|---:|---:|---:|
| 6 | RunUpTheScore | 640 | 9.7 | **36.4** | +26.7 (2.5) |
| 6 | MoonshotFactory | 240 | 15.0 | **49.2** | +34.2 (4.7) |
| 5 | RunUpTheScore | 200 | 7.5 | **39.0** | +31.5 (4.3) |
| 5 | MoonshotFactory | 200 | 15.5 | **42.0** | +26.5 (5.0) |
| 4 | RunUpTheScore | 200 | 18.5 | **41.0** | +22.5 (5.2) |
| 4 | MoonshotFactory | 200 | 24.0 | **43.5** | +19.5 (5.7) |
| 3 | RunUpTheScore | 200 | 27.5 | **49.0** | +21.5 (6.0) |
| 3 | MoonshotFactory | 200 | 24.5 | **48.0** | +23.5 (5.8) |

With only one of the two versions at a table, on the same 250 maps for both, RunUpTheScore
won 17.2 of 100 six-player games leaving and **41.6** staying: +24.4 (3.1).

RunUpTheScore trails at turn 80, when it turns to Science, in about four games of five: it
has spent its first turns on points. Choosing its victory freely from there, as
JackOfAllTrades does, won 14.1 of the same 640 six-player games.

**With a victory closed, and at eight seats, it stays too** (2026-12-31, later the same day).
Such a seat left for Culture there, but for six seats with Diplomacy closed and ten or more,
where it stayed already. Played the same way:

| Closed | Players | Maps | RunUpTheScore leaves | Stays | Maps | MoonshotFactory leaves | Stays |
|---|---:|---:|---:|---:|---:|---:|---:|
| Diplomacy | 3 | 150 | 24 | **54** | 150 | 21 | **47** |
| Diplomacy | 4 | 150 | 12 | **41** | 150 | 21 | **43** |
| Diplomacy | 5 | 150 | 7 | **34** | 150 | 13 | **38** |
| Diplomacy | 8 | 100 | 6 | **23** | 100 | 10 | **33** |
| Religion | 3 | 100 | 18 | **46** | 100 | 20 | **41** |
| Religion | 4 | 150 | 8 | **43** | 150 | 21 | **42** |
| Religion | 5 | 100 | 12 | **43** | 100 | 10 | **47** |
| Religion | 6 | 150 | 5 | **41** | 150 | 11 | **48** |
| Religion | 8 | 100 | 9 | **34** | 100 | 12 | **45** |
| Both | 3 | 100 | 22 | **56** | 100 | 19 | **58** |
| Both | 4 | 100 | 11 | **45** | 100 | 15 | **54** |
| Both | 5 | 100 | 10 | **40** | 100 | 12 | **37** |
| None | 8 | 100 | 2 | **30** | 100 | 11 | **38** |

Both strategies together won 20 to 37 more of 100 in each of these lobbies. Seven and nine
seats were not played and follow eight. So only a duel is left now, for the victory a
stalled conquest takes there.

Duels, levels above Prince, teams and live boards play as before. A stalled conquest still
leaves for Diplomacy with every victory open and three to six players, and HammerTime still
names it. Neither was played again after #13038.

### In a duel without Religion both always play for Culture (2026-12-26)

The rules above and below this section kept an assigned Science or Diplomacy seat on its
own victory in a duel with Religion closed while it led there. That lead does not win the
duel. Such a seat now names Culture on turn 75 of an Online game whatever the standing, at
every difficulty. One assigned seat a duel against the other strategies, both ways on the
same maps, on main with the bigger World Leader bid of #10525 (`ac1bc6720`); duels on
Pangaea, Religion closed. Duels it won:

| Seat | Difficulty | Duels | Leaves unless it leads | Always leaves | Maps only one way won | z |
|---|---|---:|---:|---:|---:|---:|
| Diplomacy (SwingVote) | Prince | 300 | 96 | **133** | 45 to 8 | +5.1 |
| Diplomacy | Emperor | 200 | 40 | **55** | 18 to 3 | +3.3 |
| Diplomacy | Immortal | 200 | 29 | **58** | 29 to 0 | +5.4 |
| Science (MoonshotMaxxer) | Prince | 300 | 106 | **175** | 72 to 3 | +8.0 |
| Science | Emperor | 200 | 54 | **81** | 31 to 4 | +4.6 |
| Science | Immortal | 200 | 56 | **81** | 27 to 2 | +4.6 |
| Science, Diplomacy closed too | Prince | 300 | 99 | **147** | 52 to 4 | +6.4 |

What it costs is variety: 42 of the 96 were won by Diplomacy and 23 of the 106 by Science,
and now every one is won by Culture. In all other games both play as before.

### A Diplomacy seat leaves a duel without Religion for Culture (2026-12-25)

(Since 2026-12-26 it leaves whatever the points: see the section above.)

SwingVote won more than half of its duels at Prince with every victory open, and 37
of 139 with Religion closed. There the rival plays Culture and wins around turn 146
of an Online game, some 16 turns before the World Congress is won. Three ways of
leaving for Culture were dealt at random among the seats assigned Diplomacy. Duels
on Pangaea (44x26, three city-states, random civilizations), Religion closed:
(Too favourable: see "The same rules, counted against other strategies only" below.)

| Difficulty | Stays | From turn 75 unless it leads | At turn 75, always | At turn 50, always |
|---|---:|---:|---:|---:|
| Prince | 7 of 82 | **30 of 70** | 41 of 83 | 48 of 80 |
| Immortal | 7 of 82 | **39 of 85** | 34 of 91 | 49 of 81 |

"Leads" is more Diplomatic points than the rival. Bold is the rule now, at every
difficulty: from turn 75 to turn 125 the seat leaves on the first turn it does not
lead. 24 of its 69 wins were still by Diplomacy. Leaving at turn 50 won most and was
not taken, because it leaves no strategy that plays Diplomacy there.

With Religion open, at larger tables, in teams and on a live Civilization VI board
nothing changes.

### A Culture seat that trails leaves a duel for Diplomacy (2026-12-25)

At Prince, with every victory open, a rival's Diplomacy victory is what beats an
assigned Culture seat in most duels. Such a seat now leaves for Diplomacy from turn 75
to turn 125 of an Online game, on the first turn it does not make more culture than
the rival (`culture_leaves_for_congress.rs`). Ahead, it plays for Culture to the end.

Duels on Pangaea at Prince, every victory open, wins of assigned Culture seats against
other strategies. Each seat drew one of the three at random:

| Culture a turn at turn 75 | Stays | Leaves unless it makes more | Leaves at turn 75 | z, second against first |
|---|---:|---:|---:|---:|
| No more than the rival | 24 of 111 | **45 of 98** | 46 of 108 | +3.7 |
| More than the rival | 97 of 229 | 89 of 197 | 108 of 231 | +0.6 |
| All duels | 123 of 345 | 135 of 303 | 156 of 344 | +2.3 |

The gain is in the duels where the seat is behind, which are the ones the rule changes
at turn 75. It held on the first maps (22 of 47 against 13 of 57) and again on new ones (23 of 51 against 10 of 46). Over all
duels it is smaller and, by itself, not proven.

A seat plans on what it can see, and a rival's unseen cities are missing from a plain
sum over its cities. The first trial made that mistake and never saw itself behind.
What they make is in `observed_yield_adjustments`, which has to be added.

With Religion or Diplomacy closed, above Prince, at larger tables, in teams and on a
live Civilization VI board an assigned Culture seat keeps playing for Culture. Only
these duels were measured.

### With four to six players a race given up goes to Diplomacy too (2026-12-27)

The rule below was for exactly three players. It now covers three to six
(`a_race_given_up_goes_to_diplomacy` in `stalled_conquest_takes_science.rs`).
In 1,000 games at each size, at Prince with every victory open, about half of the
seats assigned Domination or Science followed it and the others left for Culture as
before (main `3821ca786`, random civilizations, opening plans dealt at random).
Science seats stay on Science since 2026-12-31: see the section of that day.
Five players were played after the rule was in, 800 games:

| Players | Assigned | To Culture | To Diplomacy | z |
|---:|---|---:|---:|---:|
| 6 | Domination | 101 of 761 (13%) | **191 of 783 (24%)** | +5.6 |
| 6 | Science | 53 of 377 (14%) | **101 of 352 (29%)** | +4.8 |
| 5 | Domination | 63 of 495 (13%) | **123 of 543 (23%)** | +4.2 |
| 5 | Science | 42 of 250 (17%) | 58 of 266 (22%) | +1.4 |
| 4 | Domination | 109 of 513 (21%) | **162 of 523 (31%)** | +3.6 |
| 4 | Science | 62 of 246 (25%) | 69 of 228 (30%) | +1.2 |

**It pays by how many other seats are on Diplomacy**, assigned to it or gone over to it:

| Others on Diplomacy | 6 players: to Culture | to Diplomacy | 4 players: to Culture | to Diplomacy |
|---:|---:|---:|---:|---:|
| 0 | 13 of 99 | **98 of 195** | 44 of 153 | **137 of 289** |
| 1 | 37 of 374 | **120 of 477** | 66 of 381 | 78 of 362 |
| 2 | 56 of 431 | 51 of 334 | 48 of 195 | 14 of 92 |
| 3 or more | 48 of 234 | 23 of 129 | 13 of 30 | 2 of 8 |

So a second seat that leaves adds little, and with four players a third loses. A seat
cannot tell how many others there are, so the rule does not ask. Tables of more than
six keep going to Culture.

### With three players a race given up goes to Diplomacy (2026-12-26)

At Prince and below, with exactly three players and every victory open, a Domination
seat whose conquest stalls and a Science seat that trails now leave for Diplomacy
instead of Culture. Section above: up to six players since 2026-12-27. **The Science seat
stays on Science since 2026-12-31**: see the section of that day.
When they leave has not changed. With Religion or Diplomacy closed they still leave for
Culture. HammerTime names Diplomacy on turn 75, there and at more tables
(`docs/PRODUCTION_FIRST.md`).

An earlier test of this found nothing (see "Tried with three and four players" below).
It was played before the leader of the World Congress bid all the Favor it can spare
(#10525). Since then an assigned Diplomacy seat wins 117 of 206 such games.

Wins of one tested seat a game on the same maps (52x32, four city-states, random
civilizations, main `08c984880`):

| Tested seat | Maps | To Culture, or as main plays | To Diplomacy | Only Diplomacy : only the other | z |
|---|---:|---:|---:|---:|---:|
| Domination | 300 | 73 | **121** | 81 : 33 | +4.5 |
| Science | 300 | 52 | **100** | 64 : 16 | +5.4 |
| Culture, unless it makes most (not in this rule) | 300 | 97 | 120 | 48 : 25 | +2.7 |
| HammerTime from turn 75, beside its industry | 300 | 78 | **145** | 99 : 32 | +5.9 |

**A second seat in the same race takes much of it away.** The same games by how many
of the other two seats were assigned Diplomacy:

| Tested seat | None | One | Two |
|---|---:|---:|---:|
| Domination | 52 to **99** of 189 | 15 to 18 of 90 | 6 to 4 of 21 |
| Science | 40 to **81** of 195 | 9 to 17 of 94 | 3 to 2 of 11 |
| Culture | 61 to **85** of 170 | 24 to 27 of 109 | 12 to 8 of 21 |
| HammerTime | 57 to **114** of 199 | 14 to **28** of 88 | 7 to 3 of 13 |

**It still pays when everybody follows it.** Here the other two seats had the rule
throughout, and only the tested seat differed. Its other way to play is main's:

| Tested seat | Maps | As main plays | To Diplomacy | Only Diplomacy : only main | z |
|---|---:|---:|---:|---:|---:|
| Domination | 300 | 72 | **105** | 77 : 44 | +3.0 |
| Science | 300 | 52 | **74** | 39 : 17 | +2.9 |
| HammerTime | 300 | 17 | **122** | 113 : 8 | +9.5 |
| Culture, unless it makes most (not in this rule) | 300 | **113** | 93 | 18 : 38 | -2.7 |

**No condition on the rivals was added**, because their race cannot be read in time. In
180 games, of the rivals the tested seat had met:

| Turn | Diplomacy seats that show more points than us | Other seats that do |
|---|---:|---:|
| 75 | 28% | 7% |
| 90 | 42% | 8% |
| 125 | 89% | 16% |

At turn 75 they lead no more city-states than the others (24% of them lead more than
the tested seat, 22% of the others), and hold less Favor (55 against 66 to 88), with
much overlap.

A Culture seat keeps its race: it gains only while the others do not follow it, and loses
once they do.

**With four players, a second test.** Beside the 1,000 games of the section above, one
tested seat a game was played both ways on the same maps, at Prince with every victory
open (60x38, six city-states, main `2cb32ea96`). In the lower rows the other seats
followed the rule named:

| Tested seat | Others that leave for Diplomacy | Maps | As main plays | To Diplomacy | Only Diplomacy : only main | z |
|---|---|---:|---:|---:|---:|---:|
| Domination | none | 300 | 55 | 97 | 67 : 25 | +4.4 |
| Science | none | 300 | 54 | 85 | 55 : 24 | +3.5 |
| Domination | Science, HammerTime | 300 | 48 | 66 | 52 : 34 | +1.9 |
| Science | Domination, HammerTime | 300 | **68** | 54 | 25 : 39 | -1.8 |
| Domination | HammerTime | 300 | 57 | 75 | 48 : 30 | +2.0 |

On the main with this rule the Science seat was played again on 300 new maps, beside a
Domination seat and a HammerTime that leave for Diplomacy: it won 56 when it left for
Culture and 46 when it left for Diplomacy (36 maps to 26, z -1.3 for Diplomacy).

HammerTime's own rows are in `docs/PRODUCTION_FIRST.md`.

The cost is variety: most of these games are won by Diplomacy. At King, with three
players, a Domination seat that left for Diplomacy won 78 of 300 against 67 for Science
(z +1.2), so from King up both keep what they do now. HammerTime names Diplomacy up to
Emperor. Teams and live boards keep theirs too.

### The same rules, counted against other strategies only (2026-12-25)

**The tables of duels and of three civilizations above make most of these rules look
better than they are.** Two seats of one table could be dealt the same victory, and
then they always held different ways of playing it. What the new way won there, the
old way lost. Counted again over the games where no other seat was dealt that victory:

| Rule, from turn 75 | Old play | The rule | z |
|---|---:|---:|---:|
| Domination, duels at Prince, every victory open, to Diplomacy | 20 of 57 | **39 of 60** | +3.2 |
| Domination, duels at Prince, Religion closed, to Culture | 10 of 59 | **40 of 69** | +4.7 |
| The same at King, Immortal and Deity | 16 of 62 | **56 of 64** | +7.0 |
| Religion, duels at Prince, to Diplomacy | 20 of 67 | **45 of 86** | +2.8 |
| Science, duels at Prince, every victory open, to Diplomacy | 23 of 95 | **40 of 89** | +3.0 |
| Science, duels at Prince, Religion closed, to Culture | 9 of 87 | **23 of 96** | +2.4 |
| The same above Prince | 7 of 140 | **17 of 98** | +3.1 |
| Science, three civilizations at Prince, to Culture | 9 of 128 | **16 of 97** | +2.2 |
| Diplomacy, duels from Prince to Deity, Religion closed, to Culture | 15 of 159 | **38 of 147** | +3.8 |

Each still reads better than the old play. The one with three civilizations is not
proven. Leaving a duel without Religion whatever the standing keeps its lead: 56 of
85 for Science at Prince, and 94 of 179 for Diplomacy at turn 50.

A later check played all the rules of this section against none of them, at Prince,
on `142e49ddb`. Counted the same way:

| Assigned | 4 players, old | 4 players, rule | 6 players, old | 6 players, rule |
|---|---:|---:|---:|---:|
| Domination | 15 of 229 | **61 of 208** | 7 of 142 | **28 of 142** |
| Science | 25 of 218 | **59 of 237** | 24 of 161 | 20 of 132 |
| Religion | 76 of 240 | 74 of 231 | 35 of 133 | 29 of 143 |

With three players it was 42 of 103 against 13 of 101 for Domination, 20 of 101
against 15 of 116 for Science (before the three-player rule above) and 63 of 120
against 50 of 107 for Religion.

With four players or more Religion shows no gain, so that rule was narrowed: see "An
assigned Religion seat may leave too". Science with six players shows none in these few games. In the tournament,
where the gene behind the rule is switched at random, it is worth 1.6 points in 100
there (z +3.1), so that rule stays.

### Tried with three and four players, and left out (2026-12-26)

Wins of assigned seats in games with one such seat, each game dealt one way of playing
at random. "Final rule" is main with the rule of the section on a rival that runs away
with the Culture race.

**Leaving for Culture at King, three players, final rule** (700 games):

| Seat | As it plays | To Culture | z |
|---|---:|---:|---:|
| Domination, conquest stalled | 33 of 135 | 32 of 117 | +0.5 |
| HammerTime, from turn 75 | 27 of 125 | 39 of 124 | +1.8 |
| Science, unless it leads | 18 of 79 | 20 of 91 | -0.1 |
| Diplomacy, unless it is ahead | 25 of 81 | 14 of 55 | -0.7 |

On an earlier main (`0122b4f12`) the Domination seat won 46 of 132 that way against 23
of 129, over two sets of maps, and a rule for it was written (#10380). It was closed
when the gain did not survive. With four players at King there was none to begin with
(26 of 139 against 23 of 120).

**The same at Prince, final rule** (600 games a table). The first two are the rules in
force, checked again:

| Seat | 3 players, without | 3 players, with | 4 players, without | 4 players, with |
|---|---:|---:|---:|---:|
| Domination (in force) | 11 of 111 | **40 of 124** | 16 of 110 | **28 of 111** |
| Science (in force) | 16 of 74 | 14 of 63 | 13 of 78 | 20 of 76 |
| Diplomacy, unless it is ahead | 35 of 62 | 28 of 60 | 22 of 54 | 24 of 70 |

**Leaving for Diplomacy instead of Culture or Science**, Prince, three players, every
victory open (500 games on `4f76a9fa0`, before that rule and before #10525; measured
again since, see "With three players a race given up goes to Diplomacy"):

| Seat | As it plays | To Diplomacy | z |
|---|---:|---:|---:|
| Domination, conquest stalled | 34 of 87 | 19 of 73 | -1.7 |
| Science, unless it leads | 22 of 90 | 23 of 91 | +0.1 |
| Culture, unless it makes most | 48 of 89 | 42 of 103 | -1.8 |
| HammerTime, from turn 75 | 12 of 88 | 19 of 96 | +1.1 |

With four players all four leaned worse after 76 games and the run was stopped there.
Two seats on Diplomacy at one table split the votes.

**With every victory open, duels above Prince stay as they are** (657 duels). Science
stays: 47 of 80 won, against 30 of 59 leaving unless it leads and 20 of 58 always
leaving. Diplomacy stays: 21 of 37, against 18 of 32 and 13 of 33.

### A duel is not lost to a Missionary (2026-12-24)

A Religious Victory needs every other civilization to follow the faith. In a
duel that is one civilization. A quarter of duels between two default players
ended that way (106 of 411, around turn 109), and half of those where each seat
was dealt a victory at random (174 of 355).

`faith-war-at-match-point-2` already answers it: soldiers condemn the spreaders
at our cities, and a defensive war opens when they are about to turn our
majority. The gene is off by default, because the screen that sets defaults
seats six players and reads -0.4 points for it there. With
`adaptive-early-victory` a computer player now plays it for the whole of a duel
in which Religious Victory is open.

The same maps on both builds (Prince, 44x26, three city-states), wins against a
rival assigned Religion:

| Seat | Before | After |
|---|---:|---:|
| the default player | 69 of 177 | **88 of 177** |
| assigned another victory | 8 of 79 | **35 of 79** |

Religious endings fell from 197 to 102 of 335 duels and from 174 to 49 of 355.
Two default players break even with or without it (77 wins with the gene to 71
without, one on each side): what they no longer lose to Religion they lose to
conquest and to the World Congress. A version that still accepted friendship
from a stronger rival did no better (56.4% against 56.0%).

In games with Religious Victory closed and on a live Civilization VI board
nothing changes.

### Nor is a small table (2026-12-24)

In the four-player Elo tables of that day the agent assigned Religion won 242 of
349 games, always by Religion and around turn 135. The table of default seats
above was measured against an opponent that opens on Religion and leaves it when
a rival contests it. One that stays does much better, so the defence now plays at
three and four players too. Tables of default seats at Prince (60x38, four and
six city-states), all of them with the defence or all without, and among them
seats assigned a plan (wins of those; in the rows on Religion, one a table):

| Players | It plays for | Without the defence | With it |
|---|---|---:|---:|
| 4 | Religion | 28 of 89 | **3 of 67** |
| 3 | Religion | 17 of 54 | **7 of 59** |
| 4 | Culture | 39 of 149 | 61 of 202 |
| 4 | Diplomacy | 5 of 71 | 8 of 91 |

With a seat on Religion the games end seven turns later, by Culture or in the
World Congress. Of the default seats the one on Diplomacy gains, from 24% to 33%
of its games, and the one that opens on Religion loses, from 24% to 18%: the
others now defend against it as well. A team is left alone, since its founder
already holds its faith for all of them. So were tables of five or more until
2026-12-30 (the next part).

### Nor is a table of any size, and a converter gets no pact (2026-12-30)

Tables of five or more were left out because "on level terms one rarely decides so
large a game". One seat that keeps to Religion does. Nobody with a bonus, our
strategies in every other seat, Continents at Online speed; games the Religion seat
won, the same maps, chosen before a game was played on them:

| Players | Games | Before | With both rules | An even share |
|---|---:|---:|---:|---:|
| 4 | 300 | 196 | **75** | 75 |
| 6 | 200 | 163 | **48** | 33 |
| 10 | 100 | 49 | **4** | 10 |

No defender was eliminated. With no Religion seat at the table and the rules in
half the seats, those seats won 1.0 more of 100 games at six players (standard error
1.2, 800 games) and 0.8 fewer at four (2.5, 400 games): no cost that shows.

Two rules:

- **Every table answers a founder** with `faith-war-at-match-point-2`, as three and
  four players did. Alone that took 50 wins of 60 to 39.
- **A founder whose faith holds a third of the other civilizations gets no
  friendship and no alliance** (`converter-gets-no-pact`; one of three, two of
  five, three of nine). A pact makes the war that condemns its Missionaries
  illegal. In 23 of 25 games lost with the first rule the last civilization the
  faith lacked was the founder's friend. The offers of the coalition and of the
  alliance shield never asked the bar the other offers ask; at four players that
  alone was 34 wins of 80 against 22.

When the bar starts matters. From the first convert it costs friendships over
faiths that were never going to win. From three fifths it is late: 111 wins of 300
against 74 at six players, and no game changed at four. A last civilization that
goes to war sooner, without waiting for its own majority to be in danger, changed
nothing (35 of 80 against 34).

**The third counts converts we have never met (#12985).** Counted by name, the bar
missed them: of 29 last civilizations that lost a four-player game behind a pact, 20
had signed it with the faith at one of three, and the four replayed had each met the
founder before its convert. World Rankings shows a met founder's "converted / living"
civilizations with the unmet ones counted and unnamed (`WorldRankings.lua:2011-2070`).
Live seats had that number from the mod; a simulated seat's view now carries it too
(`RivalReader::religious_conversion`). The Religion seat's wins on maps nobody had used:

| Players | Maps | Before | Now | An even share |
|---:|---:|---:|---:|---:|
| 4 | 600 | 160 | **116** | 150 |
| 6 | 300 | 58 | **45** | 50 |
| 10 | 100 | 3 | **2** | 10 |

At 200 four-player tables without a Religion seat 171 games ended as before.

Beside a person our seats leave the crusade of their own table's Religion seat alone,
since 2026-12-31 with three and four players too. A live Civilization VI board, and so the Steam mod, keeps the genes it
was given.

### How close a Culture seat is, is public too (2026-12-30)

World Rankings prints every met rival's visiting tourists and how many it needs. A
simulated seat had the first number and worked the second out, wrongly: it knew no
tourists of civilizations it had not met, and it counted its own tourists abroad as
at home. Once everybody had met, a rival's need read 1.03 to 1.19 times too high at
the median and up to 1.95. At ten players from turn 150, 395 readings had a rival
past half of its need and the seats saw 295. The view now carries the number (#12990),
as live seats had it from the mod.

One Culture seat at each table, every other seat another goal, maps nobody had used:

| Players | Maps | Culture seat's wins before | Now | An even share |
|---:|---:|---:|---:|---:|
| 4 | 400 | 202 | **176** | 100 |
| 6 | 400 | 127 | **125** | 67 |
| 10 | 150 | 8 | **7** | 15 |

Together 337 to 308 of 950 (41 games lost before and not now, 12 the other way,
p = 0.00008). Space-race seats took most of them, 26.2 to 28.6% of all games.

**Our own tourists too (#12997).** What a seat still misread most was its own tourists
at home: rivals' Tourism against it is not shown, so it counted those abroad as at home,
in 71 to 87% of the readings once everybody had met. The view now carries its own two
numbers as well, from the first major it meets. The same kind of table, unused maps:

| Players | Maps | Culture seat's wins before | Now |
|---:|---:|---:|---:|
| 4 | 800 | 361 | **346** |
| 6 | 400 | 126 | **117** |
| 10 | 150 | 6 | 9 |

Together 493 to 472 of 1,350 (53 games lost before and not now, 32 the other way,
p = 0.029).

### And against more bonuses it answers at once (2026-12-25)

That defence waits until a faith is one civilization from winning. Against a
computer that plays a higher level's bonuses it was too late. One such seat on
Religion against default seats without bonuses, 250 turns, the same maps with
the old rule and the new one (main 285a64752; games the default seats won):

| Players | Its bonuses | Games | Old rule | New rule | Lost to Religion, old | New |
|---|---|---:|---:|---:|---:|---:|
| 4 | King | 80 | 33 | **73** | 47 | 6 |
| 4 | Immortal | 80 | 2 | **17** | 70 | 28 |
| 4 | Deity | 60 | 1 | **7** | 55 | 24 |
| 3 | King | 80 | 24 | **60** | 52 | 16 |

Its Missionaries arrive around turn 25. By turn 40 to 60 our seats had signed a
friendship with it, and a friend cannot be declared war on, so no soldier could
condemn them. Now a founder with more bonuses than ours gets no friendship or
alliance, the defensive war opens at the first of our cities that leans to its
faith or once a third civilization follows it, and while its spreaders are near
there is a soldier at home for each city.

Three limits, each played:

- **Not on level terms.** With the same answer to every founder, the seats that
  gave it won 40 of 198 games at Prince and the seats beside them 59 of 198, with
  0.6 fewer cities: they fought each other over faith. A Religion seat with no
  bonus over ours wins 3 of 67 as it is.
- **Not in duels.** At King our seat won 18 of 100 with it and 20 of 100 without.
- **Not alone.** One default seat among three King rivals held 7.6 cities with it
  and 9.2 without, and won 22 of 105 games against 31 of 113. So a third
  civilization without the bonuses must be there. The first version did not ask
  for one; asking brought that seat from 27 to 45 of 150 games.

At five or more players it was left out at first, and one King rival on Religion
still converted everybody. There a founder with more bonuses is now answered the
same way, and nobody else's faith is:

| Players | Games | Before | Now | Lost to Religion, before | Now |
|---|---:|---:|---:|---:|---:|
| 5 | 110 | 56 | **102** | 51 | 0 |
| 6 | 50 | 35 | **48** | 14 | 0 |

Against a King rival on another plan it changes little: our seats won 60 of 80
before and 56 after when it played for Diplomacy, 25 and 32 when it played for
Science. They held about one city fewer in the first case, since they also fight
a founder that is not playing for Religion.

A Deity rival that is kept from winning by Religion mostly wins by Culture
instead, around turn 114.

### And a stronger Culture rival gets no friendship, then war (2026-12-25)

One King rival assigned Culture, against default seats without bonuses, won 67 of
80 four-player games around turn 129. From turn 105 nearly all of us gave it an
alliance or Open Borders and had a trade route with it. Those are worth +25%
Tourism each, so it earned about 1.4 times what it would have alone. The seats
read its race in time and could not act: 38 of their 40 warnings ended "barred:
we are declared friends".

Now, where a third civilization has no more bonuses than we do, a rival with more
gets no new friendship or alliance once the first tourists visit it, and war once
it has a quarter of the visitors it needs. War cancels the Open Borders and the
routes. No siege is sent, and there is no peace while its race stands that far
along (`advanced/culture_leader_war.rs`).

Games the default seats won, the same maps with the old rule and the new one, 250
turns:

| Players | Its bonuses | Games | Old rule | New rule | Its win, old | New |
|---|---|---:|---:|---:|---:|---:|
| 3 | King | 80 | 5 | **32** | t130 | t140 |
| 4 | King | 80 | 13 | **46** | t128 | t142 |
| 6 | King | 60 | 5 | **41** | t135 | t156 |
| 4 | Immortal | 60 | 2 | 2 | t100 | t110 |

The parts, on the four-player King maps:

| What the rival loses | Won of 80 |
|---|---:|
| Nothing | 13 |
| Friendships and alliances | 9 |
| Those, and the Tourism from Open Borders and routes | 24 |
| Those, by war at a quarter of its race | 44 |

At Immortal it wins about ten turns later and still wins. Our own victory there
would have to come before turn 110, and Diplomacy comes at 162.

Three limits:

- **Not alone.** One default seat among three King rivals won 27 of 150 games
  with the war and 27 without, and held a city fewer (6.6 against 7.6): the other
  rivals stay the leader's friends. So a third civilization without the bonuses
  must be there. With three of each at a table of six our seats won 11 of 80 games
  and 8 without it, and the rivals' Culture wins fell from 24 to 16.
- **Not in duels**, where nobody else is there. Against a King rival assigned
  Culture the war won 67 of 250 duels and 39 were won without it, but against one
  whose plan was drawn 76 of 195 and 100 of 200.
- **Not in a close race on level terms**; the next part has the one that runs away.

Against a King rival on another plan it costs no games. Against Diplomacy our
seats hold about 0.8 fewer cities. Games won by us; the old rule here, and at
Immortal above, was played on a build 13 commits older:

| Players | Its plan | Games | Old rule | New rule |
|---|---|---:|---:|---:|
| 4 | Diplomacy | 80 | 47 | 58 |
| 4 | Science | 80 | 31 | 28 |
| 4 | Religion | 80 | 73 | 74 |
| 6 | Diplomacy | 60 | 36 | 42 |
| 6 | Science | 60 | 19 | 25 |

What is left at King is Science: that rival wins about 60% of the games around
turn 150, twelve turns before our Diplomatic Victory.

### A rival that runs away with the Culture race is fought, whoever it is (2026-12-26)

A person has no bonuses, however strong they play, so nothing above ever answered
one. Now a rival is answered in the same way when it **runs away**: it leads the
Culture race, has at least three visitors and a tenth of what it needs, and has at
least 4% more technologies and civics than anybody else. War still comes at a
quarter. Three or more civilizations, no teams, no live board.

The test is one default player with King's bonuses, on the plan it picks itself,
against default players without them who cannot see that it has them. Games it
won, the same maps, every victory open, 250 turns:

| Players | Games | Before | Now | With an 8% lead asked for |
|---|---:|---:|---:|---:|
| 4 | 100 | 86 | **64** | 67 |
| 6 | 100 | 88 | **58** | 65 |

It wins fewer games by Culture: 62 before and 35 now with four players, 68 and 32
with six. The three others are at war with it by about turn 100, and it wins some
15 turns later.

**Why technologies and civics.** The first version answered any Culture race twice
as far along as the others'. It held the strong player as well (68 of 100 with
four players), but it also answered the ordinary leader among equals: the
tournament's own six-player games grew 6 turns longer and 11% dearer. A strong
player leads in science too, and an ordinary Culture leader trails. At turn 100 a
lead of 8% held for 69% to 82% of the strong players and for 6% of the players
that won tournament games by Culture.

What it costs among equals, at Prince:

- The tournament's games, 184 on the same maps, end at turn 168 and not 164, and
  take 7% more CPU time (5% with the 8% lead).
- With four players, every victory open and one seat that never answers, that seat
  won 46 of 177 games with the rule at the table and 57 of 200 without.

Free seats that vote against a leader's World Leader award were tried beside it and
did nothing: the strong player won 70 and 78 of 100 with six and twenty votes, and
68 without.

### With three players a seat that plays for Science fights the Culture leader (2026-12-26)

Among equals Culture is won some 15 turns before Science, and that is what beats a
Science seat most often: with three players at King 126 of the 228 games one
MoonshotMaxxer lost. So while a seat plays for Science it answers whoever leads the
Culture race, the ordinary leader too, in the way of the section above: no new pact
from a tenth of the race on and three visitors, war at a quarter, no siege. Three
civilizations, no teams, no live board.

One assigned Science seat in every game, with the rule and without it on the same maps
(`ba68ab4ad`, random civilizations, half the games with Diplomacy closed). Games it won:

| Table | Maps | Before | Now | Maps only one way won | z |
|---|---:|---:|---:|---:|---:|
| King, 3 players | 300 | 72 | **96** | 35 to 11 | +3.5 |
| Prince, 3 players | 300 | 54 | **66** | 16 to 4 | +2.7 |
| Prince, 4 players | 300 | 74 | 76 | 7 to 5 | +0.6 |
| King, 4 players | 300 | 89 | 98 | 24 to 15 | +1.4 |

At King it lost 101 games to a Culture win and not 126, and all 96 wins are by Science. At Prince a Science seat that trails left for Culture on turn 75 until 2026-12-31, so the rule
has less to do there: 218 of the 300 games were the same turn for turn.

HammerTime is on Science too for most of a game, and gains as much. One in every game with
three players at King, 300 maps: **79** won with the rule and 62 without (23 to 6, z +3.2),
and 110 lost to a Culture win where 138 were.

**Why not with more.** With four players the gain is too small to tell from chance. The
tournament's own games (six players at Prince, random genomes, 200 on the same maps) with the rule for every seat on Science and for none: 3.2% more CPU
time a game (standard error 0.9%) and an end 1.7 turns later, most of it from games that
went another way. Assigned Science seats won 25 of 169 with it and 26 without, HammerTime
43 of 138 and 36, assigned Culture 22 of 133 and 26. Five players were not played.

### The whole table answers whoever leads the Culture race (2026-12-30)

One Science seat that fights an ordinary Culture leader gains too little to tell with four
players. Everybody doing it is another matter. Every seat of ours now does, on any plan and
at any table but a duel: no new pact from a tenth of the leader's race on, war at a quarter
(`answers_an_ordinary_leader` in `culture_leader_war.rs`). One seat alone that does it won
168 of 750 games and 160 without.

Two things go with it, because the first version cost the standard player 108 to 64 of 500
games: all but two free seats of a table play for Culture, and fought each other.

- **Free seats spare each other.** The line-up says who they are. A game with a person in it
  announces nobody; every computer seat there is a free one, and only the person is answered.
- **Beside a named player no free seat runs for Culture** (`reads_the_line_up.rs`). It takes
  Diplomacy. That alone won it 47 of 240 games, with the war 62, neither 40.

Games won at Prince with every victory open, the same maps, not used before:

| Who | Players | Maps | Before | Now |
|---|---:|---:|---:|---:|
| One Culture seat | 4 | 300 | 133 | **29** |
| One Culture seat | 6 | 200 | 77 | **4** |
| One Culture seat | 10 | 100 | 4 | **0** |
| The standard player, any players beside it | 4 | 500 | 95 | **116** |
| The standard player, any players beside it | 6 | 250 | 51 | **55** |
| One challenger against standard players | 4 | 400 | 92 | **74** |
| One challenger against standard players | 6 | 200 | 49 | **28** |
| A person's chair on Culture | 4 | 200 | 17 | **1** |
| A person's chair on Culture | 6 | 100 | 0 | **0** |
| One Religion seat | 4 | 300 | 71 | **73** |
| One Religion seat | 6 | 150 | 28 | **34** |

The Religion seat's gain is no more than chance (p = 0.34). Games of mixed tables end 8
turns later with four players and 7 with six, and the World Congress now decides 520 of
those 750 games where it decided 358.

On maps used before, waiting with the war until half of the race, or refusing pacts alone,
held the Culture seat to 109 of 400 games; both together held it to 29, and neither to 165.
Live seats, the Workshop's rivals, teams and duels play as before.

**With Diplomacy closed that free seat plays for Science** (2026-12-30). The games above had
every victory open. Without a World Congress the free seat stayed on Culture and was fought
for it. Games it won in mixed tables at Prince, on the same maps, not used before:

| Closed | Players | Maps | Before the war rule | On Culture with it | On Science with it |
|---|---:|---:|---:|---:|---:|
| Diplomacy | 4 | 300 | 60 | 46 | 88 |
| Diplomacy | 6 | 150 | 22 | 16 | 48 |
| Diplomacy and Religion | 4 | 300 | 66 | 55 | 89 |
| Diplomacy and Religion | 6 | 150 | 27 | 18 | 46 |

Culture seats won 184 of those 900 games before and 84 now, and games end 7 turns later than
before the war rule. Tables of three and eight were only probed, with a trial build on 120
and 60 maps for each lobby: with the war rule the free seat won 39 of 240 and 20 of 120 games
on Culture, 58 and 45 on Science.

### Among three and four a person who leads the race to space is fought early (2026-12-30)

A strong person's surest win is Science, and nothing we did against it worked. Pillaging the
Spaceport by Spy changes nothing: in 100 four-player games the person won 71 without it, 69
with it and 67 with every spy rule on, at the same turn 149.

So our seats answer the race long before the launch (`a_person_nears_space.rs`). A person who
knows the most technologies gets no new friendship or alliance from 30% of the tree on, and
war from 50%. It is the war of the section above: no siege is sent, and it ends when somebody
overtakes them. Nobody is announced in a person's game, so only the person is answered.

The person's wins at Prince, the same maps, not used before. "Strong" plays with King's
bonuses, "even" with none:

| The person | Players | Victories closed | Maps | Before | Now |
|---|---:|---|---:|---:|---:|
| Strong, on Science | 4 | none | 300 | 200 | **163** |
| Strong, on Science | 4 | Religion | 150 | 119 | **96** |
| Strong, on Science | 4 | Diplomacy | 150 | 106 | **95** |
| Strong, on Science | 4 | both | 150 | 123 | **126** |
| Strong, on Science | 3 | none | 200 | 129 | **131** |
| Strong, on Culture, Diplomacy, Religion or free | 4 | none | 400 | 214 | **220** |
| Even, on Science or free | 4 | none | 300 | 36 | **29** |
| Even, on Science, our seats with King's bonuses | 4 | none | 150 | 3 | **4** |

The first two rows are beyond chance (p = 2e-5 and 7e-5), the others are not. It gains
nothing among three or with both victories closed, and does no harm there. Games end 2 turns
later.

**Not with more players.** With six our Religion seat wins most games against that person,
and the war is in its way: on 200 maps the person won 48 without it and 69 with it, and our
Religion victories fell from 148 to 111. Five were not played.

**Not against named players.** The same war on whoever led the technologies, from 65% of the
tree on, cost the standard player 52 to 36 of 160 mixed games with Diplomacy closed.

### At six without the Congress and Religion our seats race a person to space (2026-12-30)

With Diplomacy and Religion closed every seat of ours opened on Culture, and an even person
who went to space alone was there first: 86 of 200 six-player games, where 33 is an even
share. At that table our seats now open on Science as well (`only_a_person_is_a_stranger` in
`reads_the_line_up.rs`).

The person's wins with six players and both closed, the same 660 maps, not used before.
"Strong" plays with King's bonuses:

| The person | Maps | Before | Now |
|---|---:|---:|---:|
| Even, on Science | 200 | 86 | **32** |
| Even, on Culture or free | 160 | 10 | **3** |
| Even, on Science, our seats with King's bonuses | 100 | 19 | **0** |
| Even, on Science, our seats with Emperor's bonuses | 100 | 2 | **0** |
| Strong, on Science | 100 | 92 | **97** |

**One mark was missed**, and the operator took the change with it: a strong person was to win
at most 3 of 100 more, and won 5 more (p = 0.18). Such a person wins nearly every one of these
games either way. Games end 7 turns earlier, and 657 of the 660 are now decided by Science.

**Only at six.** Among five a person on Science won 37 of 200 games, no more than a share, and
in a trial on 60 maps more against this than without it (13 to 17). Among four it was 16 to 29
of 100, among seven 16 to 12 of 80, which is no more than chance. From eight on
`big_table_opening.rs` decides.

### The leader of the World Congress outbids, and a table stops only a runaway one (2026-12-26)

The seat that plays for Diplomacy is what most often beats a strong player to the
win, and it was giving games away. It meets the Congress of turn 142 with 13 to 17
of its 20 points. World Leader pays three (two and one for having predicted it) or
costs two. From 14 points on the leader expected five more votes against it than it
saw, gave the vote up and voted against itself, with 800 to 2,000 Favor in hand.
Each of its rivals had cast one vote. That was 9 of 26 such votes, and mostly meant
20 more turns.

Two rules now, in `diplomat-budgets-the-congress` and in the veto of
`diplomacy/match_point.rs`:

- **The leader bids what it can spare.** Where the session can finish its race that
  is everything the other resolutions do not need; before that, enough to win the
  vote and half its Favor at most. A losing bid is refunded in full. It does this
  before it stops a rival that is behind.
- **Among three or more civilizations a seat votes against a leader about to win
  only when that leader runs away** (widened on 2026-12-31, next section): it has more bonuses than we have, or 4% more
  technologies and civics than anybody else. Then it spends all the Favor that takes.
  Since #10459 every seat stopped every such leader with six votes, which stopped
  the table's own Diplomacy seat as often as the strong player.

Duels, team games and seats that play as live ones keep the veto as it was.

The test is one default player with King's bonuses, on the plan it picks itself,
against default players without them who cannot see that it has them. The strong
player bids for World Leader in every column, as a person would. Games it won, the
same maps, every victory open:

| Players | Games | Before | The leader bids | And only a runaway is stopped |
|---|---:|---:|---:|---:|
| 3 | 120 | 89 | 88 | **87** |
| 4 | 120 | 77 | 76 | **63** |
| 6 | 84 | 53 | 51 | **38** |

Among equals the change costs nothing. On 49 of the tournament's own maps (six
players at Prince, Diplomacy open in one of three) games end at turn 167 and not
168 and take 2% less CPU time.

With three players nothing moves: the strong player outbids two rivals that spend
all they have.

What else was tried against a strong player and did nothing, four players, the same
maps: every seat refusing it every pact from turn 1 (44 and 43 of 81 games), every
seat at war with it from turn 60 or from turn 100 (38 and 40 against 39 of 75), and
the others voting as one bloc on every resolution (62 and 63 of 113). It wins
another way instead.

### And a table stops any leader that is none of its own (2026-12-31)

With the Culture race held back, the World Congress decided 665 of 950 mixed games, and
SwingVote won more of its seats than anybody. An ordinary leader was let through. Now a seat
votes against it as well when it is no fellow free seat: a named player, or the person in a
game that announces nobody (`answers_an_ordinary_leader`, the test of the Culture war). Free
seats still let each other finish. Duels, teams and seats that play as live ones are as before.

Games won at Prince with every victory open, the same maps, not used before:

| Mixed tables | Players | Maps | SwingVote before | now | Standard player before | now | Turns longer |
|---|---:|---:|---:|---:|---:|---:|---:|
| Continents | 4 | 300 | 83 | **71** | 60 | **60** | 12.0 |
| Continents | 6 | 200 | 43 | **22** | 53 | **61** | 9.5 |
| Continents | 8 | 100 | 53 | **33** | 32 | **32** | 13.5 |
| Pangaea | 4 | 150 | 34 | **22** | 32 | **37** | 8.9 |
| Small Continents | 6 | 100 | 22 | **16** | 32 | **38** | 10.5 |
| Continents, Standard speed | 4 | 100 | 29 | **23** | 28 | **33** | 30.1 |
| Together | | 950 | 264 | **187** | 237 | **261** | 12.9 |

| A person's chair | Players | Maps | Person wins before | now |
|---|---:|---:|---:|---:|
| Even, on Diplomacy | 4 | 200 | 27 | **6** |
| Even, on Diplomacy, Religion closed | 4 | 100 | 33 | **9** |
| Even, on Diplomacy | 6 | 100 | 3 | **0** |
| Even, free | 4 | 150 | 16 | **6** |
| Strong, on Diplomacy, Science or Culture | 4 | 300 | 165 | **174** |

A first round on 1,750 other maps said the same: SwingVote 250 to 180 of 800 games, a person on
Diplomacy 22 to 6 of 300. Among three players it does less: SwingVote 99 to 85 of 320, and the
standard player 77 to 73.

**What it costs is length.** The Congress now decides 335 of those 950 games. The others go on
for some 15 turns and mostly end in space. Both rounds missed their mark for it: 10 turns where
8 were allowed, then 30 at Standard speed where 14 were (10% of the game, 6 to 8% at Online).
No game of either round reached the turn limit. The operator asked for the second round and left
the decision to its result.

The strong person's nine extra wins are the stand-in's: in all nine our own Diplomacy seat won at
a Congress before, and the player in the person's chair now votes against it, as a person may.

### So a duel opens on Diplomacy (2026-12-24)

Religion opened every duel, the race won soonest by far. That was before both
sides defended against it. Each seat's opening drawn at random, and both with the
defence (44x26, three city-states; wins of duels):

| Lobby | Culture | Science | Religion | Diplomacy |
|---|---:|---:|---:|---:|
| Continents, Prince | 100 of 206 | 67 of 194 | 91 of 201 | **137 of 189** |
| Pangaea, Prince | 56 of 99 | 33 of 113 | 49 of 101 | **72 of 107** |
| Continents, Immortal | 47 of 104 | 48 of 114 | 42 of 89 | **71 of 109** |
| Medieval start, Prince | 30 of 69 | 27 of 101 | 41 of 96 | **85 of 100** |
| Diplomacy closed, Prince | 25 of 46 | 29 of 65 | **40 of 64** | 24 of 61 |
| Religion closed, Prince | **49 of 57** | 13 of 60 | 16 of 59 | 40 of 60 |

Bold is the rule now. Against each other on Continents, Diplomacy beat Religion 41
to 3, Science 36 to 2 and Culture 31 to 18. The rows with a victory closed were
the rule already, and so was Diplomacy from an Industrial start on. With
Diplomacy closed, 20 of the 40 games Religion won were won by Culture, after
leaving a contested race.

A live Civilization VI seat still opens a duel on Religion: its rival is the
host's player.

### And without Religion on Culture, at any level (2026-12-25)

Above Prince the default seat opened such a duel on Diplomacy, and on nothing
with Diplomacy closed as well. The rows that rule came from were a seat without
the difficulty bonus against a rival with it, where neither plan won. Two
computer players share the bonus. Seats dealt at random (44x26, three
city-states; wins of duels):

| Lobby, Religion closed | Default seat | Assigned Culture | Assigned Diplomacy | Assigned Science |
|---|---:|---:|---:|---:|
| Pangaea, King | 46 of 106 | **91 of 109** | 48 of 116 | 27 of 93 |
| Pangaea, Immortal | 55 of 139 | **128 of 148** | 59 of 148 | 58 of 165 |
| Pangaea, Deity | 52 of 162 | **137 of 159** | 50 of 150 | 61 of 129 |
| Continents, Immortal | 24 of 65 | **52 of 60** | 19 of 53 | 25 of 62 |
| Pangaea, Immortal, Diplomacy closed too | 13 of 71 | **54 of 71** | | 40 of 72 |

Against the default seat itself Culture won 143 of 145. A live seat keeps its
order: it plays without the bonus its rivals have.

### Science alone is played for from the first turn (2026-12-25)

With Culture, Diplomacy and Religion closed, a default seat opened on Science only
if the Score victory was open and four or more civilizations played. Otherwise it
opened on nothing and turned to Science at turn 120 (`production-first`). No
measurement stood behind either condition. Default seats and seats assigned
Science dealt at random (wins of seats; z compares the two inside each game):

| Table, Science alone open | Default seat | Assigned Science | z |
|---|---:|---:|---:|
| 2 players, Prince | 45 of 116 | **75 of 124** | 3.9 |
| 2 players, Immortal | 50 of 127 | **70 of 113** | 3.3 |
| 3 players, Prince | 60 of 187 | 60 of 173 | 0.5 |
| 3 players, Immortal | 34 of 184 | **86 of 176** | 6.7 |
| 4 players, Prince | 53 of 229 | 67 of 251 | 0.7 |
| 4 players, Immortal | 40 of 244 | **80 of 236** | 4.4 |
| 6 players, Prince | 60 of 366 | 60 of 354 | 0.1 |
| 6 players, Immortal | 35 of 365 | **85 of 355** | 5.4 |
| 2 players, Prince, Score open too | 52 of 122 | **68 of 118** | 2.5 |
| 2 players, Immortal, Score open too | 59 of 137 | **61 of 103** | 2.4 |

So it now opens on Science there, at any size and level. A game from a
Renaissance start on, a team and a live Civilization VI board keep what they had.

### A small table far above Prince leaves the World Congress alone (2026-12-25)

With three or four civilizations one computer seat played for Diplomacy. The
higher the difficulty the sooner Culture ends the game, and from Emperor up that
seat seldom got there. What an opponent at the same difficulty, on a plan drawn at
random, wins against a table of default seats, and against one with Culture in
place of Diplomacy (the same maps; Continents, every victory open):

| Players, difficulty | Games | Against the split | Against Culture instead | z |
|---|---:|---:|---:|---:|
| 3, Emperor | 300 | 20.0% | **16.3%** | -1.7 |
| 3, Immortal | 300 | 25.0% | **19.7%** | -2.4 |
| 3, Deity | 200 | 29.0% | **21.5%** | -2.4 |
| 4, King | 300 | 15.0% | 17.7% | 1.3 |
| 4, Emperor | 300 | 12.3% | 13.3% | 0.5 |
| 4, Immortal | 900 | 14.2% | **11.9%** | -2.1 |
| 4, Deity | 300 | 17.3% | **12.3%** | -2.5 |
| 6, Immortal | 250 | 6.8% | 10.0% | 1.4 |

What it takes away is the opponent on Culture: 35 of 81 of its games to 21 at
four and Deity. So three civilizations from Emperor up and four from Immortal up
now play Culture and one Religion. Where Culture is closed, in a game from a
Medieval start on and on a live Civilization VI board nothing changes.

### Conquest alone is played for from the first turn (2026-12-25)

With conquest the only victory open, a default seat opened on nothing. Seats dealt
at random, default or assigned Domination, on Pangaea (44x26 with three
city-states, or 60x38 with six):

| Table, only Domination open | Games | Won by Domination seats | Won by default seats |
|---|---:|---:|---:|
| 2 players, Prince, one of each | 104 | **21** | 6 |
| 2 players, Prince, both the same | 45 and 51 | 13 of 45 | 3 of 51 |
| 2 players, Immortal, one of each | 111 | 8 | 6 |
| 2 players, Immortal, both the same | 47 and 42 | 10 of 47 | 0 of 42 |
| 4 players, Prince | 100 | 2 | 0 |

So it now opens on Domination there. At Immortal the two were level against each
other. Most of these games still ended with no winner, for the reason below.

### And nobody is befriended there (2026-12-25)

A friendship bars both sides from declaring war. `befriend-the-strongest` offers
one to the strongest neighbour every third turn it has none, and any seat takes
it. In twelve duels that only conquest could win, the two renewed theirs about
every 24 turns to the end of the game. Every seat assigned Domination, the same
maps with and without friendships and alliances (Pangaea, 250 turns):

| Table, only Domination open | Games | Ended by conquest before | Ended by conquest now | Mean last turn |
|---|---:|---:|---:|---:|
| 2 players, Prince | 120 | 44 | **87** | 225, now 185 |
| 2 players, Immortal | 120 | 34 | **70** | 219, now 177 |
| 4 players, Prince | 60 | 1 | **16** | 250, now 236 |

So where only conquest wins, a seat neither offers nor accepts either
(`conquest_bars_pacts`). Each side of a duel gains alike: with one seat of the two
refusing, 46 wins to 41 and 40 to 49. Lowering the odds
`napoleon-reserves-every-chance` waits for, from 3 to 2 down to even late in the
game, added nothing (92 of 120 games against 87). With every victory open in a
duel it decided little: Domination seats won 72 of 160 and 67 without it. So
those lobbies keep their friendships.

### Religion alone is raced for (2026-12-25)

A seat entered the race for a Prophet only with another victory to fall back on if
the last one went elsewhere. With Religion the only victory open there was none,
so a default seat opened on nothing and never founded a religion for the win.
Default seats and seats assigned Religion dealt at random (Continents, 250 turns;
wins of seats):

| Table, only Religion open | Games | Default seat | Assigned Religion |
|---|---:|---:|---:|
| 2 players, Prince | 120 | 3 of 114 | **33 of 126** |
| 2 players, Immortal | 86 | 3 of 86 | **28 of 86** |
| 4 players, Prince | 100 | 0 of 190 | **28 of 210** |
| 6 players, Prince | 80 | 0 of 216 | 2 of 264 |

So every seat that can still found a religion now opens on it there. With six
players almost nobody converts the whole table in 250 turns. A live Civilization VI
board keeps what it had.
