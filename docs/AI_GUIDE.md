# AI Development Guide

> **Looking to play against CIVVIS AI in Civilization VI?** You do not need to
> build or code anything here — subscribe to the free **CIVVIS AI fix** Steam
> Workshop mod ([Battle CIVVIS AI in Civ 6](https://civvis.ai/battle-civvis-ai-in-civ-6/),
> [CIV6_WORKSHOP.md](CIV6_WORKSHOP.md)): normal Civ VI rules (no modded units
> or balance changes), fast deterministic AI (not an LLM) running 100% offline
> inside Single Player ([CIV6_PLANNER.md](CIV6_PLANNER.md)), and proven beating
> Lv 8 Deity with zero AI bonuses. For live Civ VI results, see
> [ELO Rankings](https://civvis.ai/charts/elo-rankings/) and
> [Win Analytics](https://civvis.ai/charts/win-analytics/).

⚠ Much of this guide describes the system as it stood before the gene screen and before the compiled Civ VI planner shipped on Steam Workshop, and parts of it name tools and modules that are gone. For how the AI works today start with [ARCHITECTURE.md](ARCHITECTURE.md), [GENE_SCREEN.md](GENE_SCREEN.md), [CIV6_PLANNER.md](CIV6_PLANNER.md) and `python3 tools/codemap.py <words>`, which searches the code as it is now.

⚠ `ai_eval` was removed in #2351 (2026-08-23): the paired evaluator and its arm registry were retired in favour of the gene screen (`docs/GENE_SCREEN.md`). Every `ai_eval` command in this document is kept as the record of how a result was measured — it does not run against this tree.

⚠ `civvis tournament`, `civvis league`, `civvis arena` and `civvis rating` were removed in #2357 (2026-08-23) with the league and the Elo ledgers (`docs/closed/LEAGUE.md`, `docs/closed/RATING.md`). Their commands in this document are likewise the record, not instructions.

The engine exists so you can develop advanced AI strategies against a
Civ-6-like game without a UI in the loop.

## Runtime status

CIVVIS does not use a language model at runtime. Its game agents are local Rust
controllers, and the observer's plan/reasoning feed is a deterministic journal
of their decisions rather than generated prose.

Keep deployment, builtins, and evaluator arms separate when describing the AI:

| surface | controller in a normal checkout |
|---|---|
| major civilization, no seated league | stock `AdvancedAi` |
| supervised exhibition | rank-weighted sample from the current table size's top three conservative outright winners; leader/civilization placement rating breaks equal win bounds |
| city-state or barbarian | `BasicAi` |
| human-seat auto-play | selected live roster entry, with scripted builtin fallbacks |
| explicit fair-play arm | `AdvancedAi::fog_honest()` (opt-in; screened, not strength-promoted) |
| civvis.ai table, Fog-honest AI True (always, since 2026-11-26) | each seat's agent with `Ai::set_fog_honest(true)`: an `AdvancedAi` plans on a fog-redacted view and replays the plan (`ai::player::take_turn`); `BasicAi` seats read the board either way |
| `strategic` | champion-weight `StrategicAi` using score-share rollouts; offline `league_only` anchor, not an exhibition seat |

The shipped tree contains and embeds `data/evolved/best.json`; it contains no
`valuenet.json`. `builtin_provenance` reports the effective controller after
those fallbacks. The exhibition supervisor uses `--league
auto`, seeds a mutable runtime roster from `data/league`, and excludes
`league_only` entries from live seating. Without a league, the server uses
stock `AdvancedAi` for every non-human major.

There are four concrete `Ai` implementations: `RandomAi`, `BasicAi`,
`AdvancedAi`, and `StrategicAi`. They are not a linear strength ladder. The
generic `Oracle<A>` wrapper is diagnostic-only and cannot be selected as a
rated entrant.

The real Civilization VI tooling does not transplant this controller whole.
(`tools/civ6_strategy.py`, which exported the economic subset of a
parameterized league strategy while Firaxis' AI handled the rest, left with
the league — #2357.) `tools/civ6_control` is a separate
Lua heuristic seat controller. Its generated ladder currently contains no
completed attempt; neither bridge is external strength evidence for
`AdvancedAi`.

## In-process Rust agents

Implement the `Ai` trait; you get the full `Game` API (`legal_actions`,
`apply`, all queries):

```rust
use civvis::{ai::{Ai, run_game, AdvancedAi}, game::{Action, Game}};

struct MyBot;
impl Ai for MyBot {
    fn take_turn(&mut self, g: &mut Game, pid: usize) {
        // inspect g, apply actions...
        let _ = g.apply(pid, &Action::EndTurn);
    }
}

let mut g = Game::new(4, 28, 18, 1, 250, 2);
let mut ais = AdvancedAi::fleet(&g);
run_game(&mut g, &mut ais);
```

`AdvancedAi` is the default major-civilization agent when no league strategy
is seated. It maintains persistent grand strategy, victory, campaign,
force-group, settlement, builder, and threat
state; coordinates research, civics, policies, governments, Secret Societies,
diplomacy, production, spending, religion, trade, and unit orders; and falls
back to the stable city governor for routine production. `advanced_v1`
preserves the pre-upgrade agent as a frozen regression control. `BasicAi` is
the deterministic lightweight agent used by city-states and barbarians. Stock
`AdvancedAi`, `advanced_v1`, and `BasicAi` read full state (cheat on fog).
`AdvancedAi::fog_honest()` is the explicit fair-play arm: it plans the whole
turn against one fog-redacted, turn-start view, carries stale City Center
combat memory, and replays only the resulting actions against the
authoritative game. It is opt-in (`AdvancedAi::fog_honest()`); the paired
evaluator it was measured with has since been retired, and the record stands
in `docs/EVAL.md`. The pre-registered deployment-shaped screen (20 paired maps,
seed prefix `920000..920019`) retained `advanced`: fog-honest scored 15.0%
(95% Wilson CI 5.2%..36.0%). It is therefore not promoted into the incumbent.

The constructor that screen named is gone from the code; the fog-honest
executor it measured lives on as `AdvancedAi`'s observed-player mode, which
`enable_engine_repairs` and `enable_live_bridge` switch on and
`enable_native_deployment` switches off. Since 2026-11-23 civvis.ai turns it
back on for every Civ AI at a table (`Session::set_fog_honest`), because the
operator asked that AI play there be fog honest "pretty much always". The turn
box's **Fog-honest AI** row that could set a table to False for the world on
screen came off on 2026-11-26 (operator: "this should alawys be true"), so
every site world plays fog-honest; the engine's setting stays for the tools.

Since 2026-12-13 a roster agent is fog-honest as built, not only at a site
table (`through_fog` in `src/strategies.rs`; operator: "we should abide by
honest play at all times, even when testing"). The Elo tables
(`strategy_elo`) seated the rows as built, on the whole board, and now seat
them through fog like every other table; `enable_native_deployment` still
names the whole-board arm and nothing rated plays it. TrainingWheels, the
scripted `BasicAi`, plays through fog as well: its script writes the turn on
the same fog-redacted view and the orders are replayed on the board
(`ai::player::scripted::ScriptedSeat`). City-states and barbarians are the
game's own `BasicAi` and read the whole board.

### Policy and envoy production default (2026-08-17)

`advanced` retains the independently confirmed Live policy deck and the
reachable `envoy-priority` reservation. The route can reserve an idle adaptive
city for the first legal, useful Diplomatic Quarter, Consulate, or Chancery
stage. It still yields to an existing queue, Recovery, local danger, an active
rush, and major war. The promotion does **not** include the separate
`pol_influence` numerical weight, and the measured-null `envoy-infrastructure`
valuation term is now off in production.

This was not inferred from favorable component results. The pre-registered
`advanced_policy_envoy_priority` composite passed its independent matrix
confirmation: on 300 compact Standard maps it scored 52.2% (+15 Elo-equivalent,
95% interval −24 to +54), satisfying the no-regression safety condition; on
300 six-player Online deployment maps it scored 57.2% (+51, +11 to +90), with
115 favorable versus 52 unfavorable map directions and its anytime-valid
e-process crossing the promotion threshold at map 42. See
[`POLICY_ENVOY_COMPOSITE.md`](POLICY_ENVOY_COMPOSITE.md) for the pre-registration,
discovery, and confirmation records, and
[`POLICY_ENVOY_PROMOTION.md`](POLICY_ENVOY_PROMOTION.md) for the production
boundary and compatibility checks. The composite record is historical: its
`envoy-infrastructure` component was subsequently confirmed null at 800 games
and retired from the production constructor on 2026-08-17; the explicit
evaluator arm remains available.

The historical composite name remains selectable only as an exact alias of
`advanced`, so an evaluator reports it as self-play instead of quietly testing
a duplicate factory. The other named policy/envoy arms remain evaluator-only
pre-promotion controls; they explicitly turn off one or more promoted
mechanisms. `advanced_v1` remains the frozen long-run anchor.

Default strategic planning also reads the public victory-race information for
every rival. An imminent science or score win becomes a military-denial target,
a culture lead triggers defensive Culture and Tourism investment, a religious
lead is met with theological pressure (or military denial when no religion is
available), a Diplomatic Victory lead redirects Favor and envoys, and captured
foreign Capitals force a recovery posture. This urgency can override a nearer,
weaker distraction, while an explicit benchmark victory target remains fixed.
Economic plans normally persist for five turns to avoid strategic thrashing,
but a surprise major war, a newly threatened city, or an imminent rival
victory interrupts that window and triggers an immediate reassessment.
Incoming diplomatic proposals are priced against their Gold transfer,
grievances, current strategy, alliance type, war position, and campaign
fatigue; the agent no longer accepts an exploitative friendship payment or a
non-peace pact with the rival it is trying to deny.
Advanced agents proactively seek Research, Cultural, Religious, Military, or
Economic Alliances according to their victory plan, reject imminent victory
rivals, and prefer partners whose technology, Tourism, military, religion, or
city-state network complements the plan. Both AI tiers prioritize the first
bilateral route that accelerates Alliance experience; Advanced Traders also
price the exact route yield and Cultural Alliance Great Person benefit. Trader
production is capped by reachable, empire-wide unreserved destinations, and an
idle Trader relocates when another origin can use the remaining route capacity.
Advanced envoy placement values each named suzerain bonus against the active
victory plan, prices the next 1/3/6 threshold from the empire's actual active
building tiers and production queues on a per-Envoy basis, avoids contesting a
Level 3 Economic partner whose bonus is already shared, and uses actual
Valletta Faith prices when converting reserves into immediate infrastructure
or defenses.
Congress ballots follow the same plan: Diplomatic agents back themselves for
World Leader, other strategies steer target rewards toward the civilization
furthest from victory, and competition votes predict the strongest public
candidate instead of mechanically voting for the current player. Military and
City-State Emergency votes additionally price the target's victory pressure,
Grievances, relative military strength, and the voter's city-state interest.
Supporting agents accept the mandated coalition war, retarget their campaign
at the captured objective, and prefer liberation over keeping or razing it.
Espionage follows the same plan. Advanced agents reserve a home Counterspy for
Science or recovery when a Capital or Spaceport needs protection, and a Science
seat sends an idle Spy to its Spaceport's city when none stands there; other agents
establish sources, select mission promotions, and target rival technologies,
Spaceports, Great Works, city-state Envoys, Governors, production, or Loyalty
according to victory strategy and campaign target. Operation ordering combines
mission value with the live success probability after sources, policies,
buildings, Governors, and defending Spies. The lightweight AI uses the same
legal mission model but maximizes general expected value, and both agents can
recover captured operatives through valued bilateral trades.
District production is family-aware: unique replacements inherit the strategic
role of their standard district, while candidate sites are compared using
their actual adjacency, specialist and Great Person yields, housing, amenities,
Loyalty, air capacity, defenses, appeal, and one-time effects. Housing value is
derived from the post-build city state, including Aqueduct water access and the
appeal bands for Neighborhoods and Preserves; non-specialty districts are not
subject to an invented AI population cap. Search sees each district's
progress-scaled, underbuilt-discounted cost; once a site is selected, that
foundation is offered for resumption ahead of fresh sites and retains its
locked cost through later research. Production search evaluates incremental
remaining cost, so item-specific paused progress and usable overflow act like
cached search work instead of being mistaken for a fresh build. When an
Aqueduct, Dam, or Canal is under construction, a Military Engineer routes to
its foundation and spends charges there instead of being absorbed into an
army's support screen.

## Victory targeting and full-game validation

Every major can be assigned an explicit victory objective. Targeted agents
coordinate research, civics, policy cards, production, diplomacy, spending,
and unit orders around that objective; city-states and barbarians continue to
use the lightweight agent.

The six pipelines are concrete rather than score labels. Science reserves a
Spaceport and completes the launch chain; Culture builds a Theater Square
network, recruits cultural Great People, trains and routes capacity-aware
Archaeologists, reaches the Conservation/Professional Sports tourism unlocks,
improves tourism tiles, connects every rival with a Tourism-amplifying Trade
Route before duplicating links, buys the direction of Open Borders that boosts
its own pressure, buys compatible Great Works from civilizations with genuine
duplicates while preserving its own collection, and sends promoted Rock Bands
to the best risk-adjusted foreign venues. It also matches an available Tier
3/4 government used by the leading Culture defender to remove the
conflicting-government penalty;
Religion founds, enhances, defends,
and spreads its faith while reconverting its own core first;
Diplomacy prioritizes Favor, envoys, alliances, city-state liberation, and
strategic World Congress voting. Congress choices score both the A/B outcome
and its target, coordinate with visible ballots, contest a rival DVP leader,
and spend additional Favor when pursuing a diplomatic victory; Domination
coordinates production and force objectives, then reserves one reachable land
unit per ungarrisoned occupied city in ascending Loyalty order; Score
balances expansion and near-term empire value. Society choice supports the
same goal: Hermetic Order for Science, Voidsingers for Culture/Religion, and
Owls of Minerva for economic, diplomatic, and conquest plans.

```rust
use civvis::ai::{run_game, AdvancedAi, VictoryTarget};
use civvis::game::Game;

let mut game = Game::new(4, 28, 18, 7, 1_200, 0);
let mut ais = AdvancedAi::fleet_targeting(&game, VictoryTarget::Science);
run_game(&mut game, &mut ais);
assert_eq!(game.victory_type.as_deref(), Some("science"));
```

`victory_eval` runs the real game loop without injecting progress or invoking
victory checks directly. It exits nonzero if the resulting victory type does
not exactly match the requested target:

```bash
cargo run --release --features developer-tools --bin victory_eval -- --target all --games 3 \
  --start-seed 9000 --players 2
```

`--target` accepts `science`, `culture`, `religion`, `diplomacy`,
`domination`, `score`, a comma-separated subset, or `all`. Per-condition turn
limits reflect the length of each race; `--turns` overrides them for bounded
diagnostics. Map dimensions can be overridden with `--width` and `--height`.

### Targeted-denial control

`--denial-pair DEFENDER:RIVAL` is the control for the live-only
`deny-while-targeted` treatment. It pins major seat zero to `DEFENDER`, pins
every other major to `RIVAL`, and runs each seed twice from the deployment
bridge: once with the defender's treatment enabled and once with only that
flag withheld. It reports the defender's win/loss outcome and each actionable
denial selection. A defender loss is data rather than a command failure; the
tool exits nonzero only when the control unexpectedly selects denial or the
enabled arm never selects one, which prevents a no-op comparison from being
read as a null.

```bash
cargo run --features developer-tools --profile ci --bin victory_eval -- \
  --denial-pair science:religion --games 8 --start-seed 940000 \
  --players 2 --width 24 --height 16 --turns 200 --speed online
```

That smoke is intentionally small and verifies exposure (the enabled arm
selects a response on at least one of the eight worlds, while the withheld
control never does). It plays eight seeds rather than one because each
deployment change moves some worlds off the branch: one fixed seed went
stale three times, the last time holding a batch publication red for days.
The test that keeps this command honest (`victory_eval`'s
`documented_denial_pair_smoke_exposes_only_the_enabled_defender`) applies
the same rule to the same seeds. A deployment-size read
uses a disjoint seed range and treats the output as a paired measurement, not
as a one-map verdict:

```bash
cargo run --features developer-tools --profile ci --bin victory_eval -- \
  --denial-pair science:diplomatic --games 60 --start-seed 37000000 \
  --players 2 --width 74 --height 46 --turns 250 --speed online
```

The lanes must differ. `science:diplomatic` is a named threat profile, not a
claim that it will settle the treatment's value in sixty seeds; the printed
selection count says whether the arm was exposed before the paired outcomes
are interpreted.

### Validated regression baseline (2026-07-22)

The current engine passes exact, unassisted full-game victories for every
target on two independent seeds. On seeds 20000 and 20001 respectively, the
winning turns were Science 1021/940, Culture 175/385, Religion 79/177,
Diplomacy 395/395, Domination 82/136, and Score 301/301. The diplomatic turns
reflect the stock two-stage resolution model rather than the former
target-only ballots.

Against the frozen `advanced_v1` control on mirrored current-engine maps,
Advanced v2 won 61–39 across 100 four-player games and 26–24 across 50
eight-player games: 87–63 combined (58.0%). Use these as regression baselines,
not universal strength claims; repeat them when rules or evaluation settings
change.

## Coordinated forces

During a war, `AdvancedAi` partitions military and support units by movement
domain and command distance. Each resulting `ForceGroup` is an inspectable army
or fleet order with a common anchor, campaign objective, focus-fire target,
readiness, local strength ratio, and one of five postures: muster, advance,
engage, hold, or recover. Movement then scores the order as a whole: melee
screens ranged and siege units, roles keep useful engagement depth, weak local
odds discourage unsupported advances, and stragglers rejoin their group.
Orders are recomputed before every combat-unit step, so a kill, retreat, newly
opened line, or local-power swing immediately changes the remaining force's
focus and movement instead of waiting for the next turn.
Campaign selection evaluates major civilizations and exposed city-states in
the same distance, strength, development, and victory-pressure frame. A
city-state is discounted as a target when the attacker has invested Envoys,
can secure it immediately with free Envoys, already controls it as Suzerain, or
would discard a valuable type bonus. Major wars prefer an available low-cost
casus belli; otherwise the planner denounces and waits for Formal War, except
when an imminent rival victory makes the five-turn delay strategically fatal.
Within the selected rival, city move ordering combines live Garrison and wall
health, approach width, staged local force, reinforcement distance, post-capture
Loyalty pressure, development, liberation value, Spaceport denial, and the
Domination value of an original Capital. A breached front can therefore be
taken before a poisoned Capital, while the Capital becomes the principal
objective as soon as its defenses and approach make the line forcing.
Positional ties favor taking at least one useful step each turn; remaining in
place is reserved for recovery, attacks, explicit defensive/muster positions,
or cases where every legal move is materially worse. At peace, troops that
have finished exploring rotate among persistent frontier patrol posts instead
of accumulating indefinitely at the capital.

Military units also follow class-specific doctrine rather than sharing one
generic policy. Recon units keep exploring during wars unless a clearly good
attack is available; assault and high-strength units accept thinner combat
advantages; mobile and naval-raider units exploit pillage opportunities;
ranged units preserve firing depth; siege prioritizes cities and districts;
support stays close to the line; fighters compare exact strikes against
interception patrol value, while bombers search cloned strike results and
useful rebasing rather than statically preferring any city. Aircraft are kept
out of ground-force readiness and local-superiority totals. Production reserves
one logistics capability for a real land force (and a second for a large one):
Rams/Towers only for eligible wall eras, Balloons/Drones when siege can exploit
them, and Medic/Convoy support for wounded or mobility-constrained armies. If no recon unit exists, one
ordinary combat unit explores at peace instead of sending the whole army.
When hostile aircraft actually exist, the same reserve searches for the
strongest available Anti-Air Gun or Mobile SAM and sizes coverage to the air
threat instead of counting support weapons as frontline land strength. Before
committing an ordinary melee or ranged attack, the principal evaluator makes
every candidate on a clone and values the seeded damage, kills, survival,
wall/Encampment damage, and actual city transfer. A bounded quiescence search
then orders the opponent's forcing replies and extends the four strongest
branches through a second focus-fire action. This catches poisoned captures,
selects melee city finishes for hybrid units, and distinguishes high-value
kills that static exchanges score as ties without expanding quiet movement
into a full turn-tree search.

```rust
for force in ai.force_groups() {
    println!("{:?} {:?}: {:?}", force.domain, force.posture, force.units);
}
```

The planner is domain-generic: fleets intercept ships and embarked enemies,
screen embarked settlers, and choose adjacent coastal approaches so ranged
ships can reduce defenses before naval melee captures. Coastal empires treat
Sailing, Shipbuilding, Celestial Navigation, and Cartography as a capability
chain, keep a role-balanced exploration/escort fleet, and pursue current naval
upgrades during maritime wars. Settlers retain globally scored, route-checked
colony targets across multiple turns and linked ships lead them over water.
New domains can use the same group/order pipeline instead of adding another
independent-unit AI.

## Genetic strategy evolution

`Weights::to_vec` exposes a 40-gene search surface for part of the advanced
agent. It is not a complete encoding of the policy: research ordering, city
roles, many strategic gates, policy-deck mode, and dedication choice remain
hand-written or live outside the vector. Alongside economy, diplomacy,
production, and exchange evaluation, the vector includes command radius,
muster radius/readiness, cohesion, focus fire, screening, role spacing,
objective pressure, local-superiority caution, and withdraw/rejoin thresholds.

```bash
cargo run --release -- evolve --generations 100 --pop 24 --games 12 \
  --players 4 --threads 8 --dir evolved
civvis tournament --ais evolved,advanced,advanced_v1,basic --games 80  # retired (#2357)
```

Every genome plays the real `AdvancedAi` against the reigning champion on
shared map seeds and rotating seats. Multiplayer training tables also draw from
`archive.json`, a hall of fame of prior champions, to reduce cyclic strategies
and catastrophic forgetting. Fitness combines final score share with a smaller
kill/capture signal so battlefield doctrine can learn before it decides a whole
game. Elites survive; fitter genomes are crossed and mutated within per-gene
bounds. A candidate only replaces `best.json` after a sequential match confirms
a higher win rate and it does not regress on a generation-independent,
fixed-seed holdout benchmark. `population.json` resumes the run, `history.csv`
records training and holdout progress, and `dataset.csv` feeds value training.
Old checkpoints load with defaults for newly introduced genes and validation
metadata.

The continuous league and live exhibition have a different **selection**
contract from the placement ladder. Glicko continues to rate full placement
because that is useful for matchmaking and display, but genome parents, niche
elites, retirement, and live seeded seating are ordered first by 95% Wilson
bounds on **outright wins at the current table size**. A
leader/civilization's placement rating breaks an equal live win bound. A
two-player win rate is not compared as though its parity rate matched a six-
or eight-player table. The roster checkpoints games and wins by seat count;
old rosters recover the retained raw portion from `matches.csv`, preserve
unreconstructable prior games only in the all-history totals, and show both in
`--standings`. Live seating requires enough exact evidence to fill its entire
top-three sample; a new or unmigrated roster otherwise retains the old
placement-only policy. Once that evidence bar is met, seating exhausts the
exact-profile entrants before falling back to unprofiled placement candidates,
so removing the first pick cannot switch the next seat back to a different
objective. This prevents a safe second-place specialist from breeding or being
exhibited because placement compressed who won, a duel-heavy entrant from
winning selection because its wins were easier to obtain, and a two-game lucky
streak from outranking a settled winner.
The `strategic_deep_league` transfer control uses the same conservative
outright-win objective on the committed snapshot; the fixed-profile tournament
below remains the instrument for a fully standardized longitudinal comparison.
The standalone `evolve` fitness above still uses its cheaper score/combat proxy;
its separate promotion gate remains the point where wins decide shipment.

## Elo tournaments

Retired on 2026-08-23 (#2357). The gene screen prices behaviours now
(`docs/GENE_SCREEN.md`). The old section is in `docs/closed/ELO_TOURNAMENTS.md`.

## External agents over HTTP (any language)

`civvis play --no-open --port 8765` exposes the JSON protocol:

- `GET /state` — observation for player 0 (fog applied) + `legal_actions`.
  A currently visible district tile also carries `district_yields` and an
  `adjacency` ledger (one entry per source: `source`, `count`, `percent`,
  `yields`, and the pre-rounding `raw`), and a tile where one of your own
  cities is building a district carries the same figures under
  `planned_district`. Both read the live neighborhood, so they are absent
  under fog
- `POST /action` body `{"action": {"type": "end_turn"}}` — applies, runs the
  AI opponents, returns the new state (+`error` string on illegal actions)
- `POST /travel` body `{"orders": [{"unit": 12, "to": [31, 8]}]}` — walks each
  unit toward its tile as far as this turn lets it, in the order given, and
  returns the new state once, with `movement_paths` and, in `walks`, the orders
  that found no route
- `GET /rules` — the full ruleset (techs, units, costs, ...)
- `POST /new` body `{"seed": 7, "num_players": 4}` — fresh game; selecting a
  player count also applies its full stock Civ VI map profile: 2 = Duel
  (44×26/3 city-states), 4 = Tiny (60×38/6), 6 = Small (74×46/9), 8 = Standard
  (84×54/12), 10 = Large (96×60/15), and 12 = Huge (106×66/18). Explicit
  `width`, `height`, or `num_city_states` fields override individual profile
  values.

A searching agent does not read fogged-tile memory between the root and the
leaf, so `game.set_fog_memory(false)` stops maintaining it: explored ground and
Natural-Wonder discovery are kept (they change the game), while the remembered
map of fogged tiles and cities — which only feeds observations — is left alone.
Outcomes are identical; a clone-and-move drops about a fifth and ending a turn
about a sixth. Turn it back on at a node you intend to observe. `civvis
rollouts` reports both, for a move and for a turn boundary.

An agent that searches spends its time cloning a position and stepping it
forward, not playing whole games, so `civvis rollouts` times that directly:
cloning, cloning plus an ordinary move, and cloning plus ending a turn. Ending
a turn is roughly eight times the cost of a move — it settles every city's
yields and refreshes every seat's map — so a search that ends turns deep in a
line costs far more per node than one that does not.

Actions are plain JSON dicts identical to what `legal_actions` returns, so an
external client can feed them to LLM tool-calling or an RL policy. No in-tree
agent currently does so. One process per concurrent game; in-process Rust
agents remain the fast path for self-play at scale. On an Apple M5 Max, the
current release Advanced-v2 workload measured
1,173 turns/sec for `benchmark --games 100 --turns 100 --jobs 1` (two players,
20×14, one game at a time). A batch that leaves `--jobs` alone plays across
every core and reaches several times that. Throughput varies materially with
map size, era, player count, and agent; older tens-of-thousands figures
describe a much smaller historical rules workload.

## Machine-learning surfaces

- `civvis::obs_tensor::obs_tensor(&game, pid)` renders a fog-honest spatial
  observation: 25 named `f32` feature planes over the wrapped map plus named
  public/global scalars. `civvis selfplay` exported these tensors and
  outcome labels until it was removed with the closed experiments in #7455
  (`docs/closed/README.md`). Nothing in the Rust runtime loads a spatial
  checkpoint.
- `evolve::features` is a different representation: 25 full-state empire
  aggregates. `tools/train_valuenet.py` can fit a 25→64→32→1 state-value MLP
  and write `evolved/valuenet.json`. That artifact is local/generated, not
  committed or embedded.
- `decision_features` widened the scalar input to 34 terms and raised measured
  action visibility from 44.5% to 86.1%, and `action_space` supplied stable IDs
  for all 77 action variants plus contextual destination features. Both were
  offline data surfaces for the closed studies and were removed with them in
  #7455; `action_space` keeps the action-kind names.
- `StrategicAi` rolls out adaptive and victory-lane branches, blending a
  compatible net at 25% when one exists and using score share when it does not.

### Current evidence, with scope

No agent has a profile-independent “strongest” result. The exhibition rotates
through 4–10 seats and matching stock map sizes, while much of the research was
run at four players on a 24×16 Standard map.

| comparison | measured profile | result | interpretation |
|---|---|---|---|
| `advanced` vs `advanced_v1` | 6p, 74×46, 6 city-states, Online | **+207**, gate PASS | robust scripted improvement on that recorded comparison profile |
| `advanced` vs `advanced_v1` | 6p, 74×46, 9 city-states, Online, randomized civilizations | −17, inconclusive (40 maps) | the ordering is not established on the matrix deployment profile |
| `advanced_evolved` vs `advanced` | 6p recorded profile above | −9, inconclusive | small-profile genome gain did not transfer |
| `strategic` vs `advanced` | 6p recorded profile above, 60 maps | −47, wins inconclusive | open; the planned 300-map confirmation did not finish |
| `strategic_cheap` vs `advanced` | 6p recorded profile above | **−63**, retain `advanced` | cheap search regressed |
| `strategic_deep` vs `strategic` | 4p, 24×16, Standard | **+45**, gate PASS | deeper search won on its source benchmark only |
| `policy_wide` vs `advanced` | 4p benchmark | **−313**, 14.2% | outcome correlation was harmful when greedily maximized |
| `production` vs `advanced` | 4p benchmark | 45.0%, sign p=0.0428 | scripted governor retained |

The learned-policy diagnosis is causal, not just a bad score. The original
25-wide policy was unchanged by 96% of tactical candidates. The 34-wide policy
could distinguish them, but selected moves that increased enemy contact—a
correlate of strong attacking positions in the training games—while losing
material. Freezing those two contact inputs restored exact parity. A predictive
state value is therefore not an action value, and calibration alone does not
license an argmax over interventions.

Search remains valuable as a counterfactual laboratory, and one searching seat
was measured at about 6.4× the game-turn cost of an all-scripted six-seat fleet
on a 74×46 map with nine city-states (three early-game seeds). Its live strength
across the rotating exhibition profiles is unmeasured, which is why the shipped
roster keeps `strategic` as an offline-only anchor.
- Ranked AI-strength roadmap and current status: `docs/AI_GAPS.md`.
  Recorded eval baselines and the regression battery: `docs/EVAL.md`.

## Evaluation tips

- Fix multiple seed sets; report paired win rate vs `basic` plus multiplayer Elo.
- A behaviour is priced by the gene screen, not by an arm. The paired
  evaluator (`ai_eval`, its promotion matrix and its 228 named arms —
  `advanced_<x>`, `advanced_without_<x>`, `live_without_<x>`,
  `live_target_<lane>`) was retired on 2026-08-23: one flag per arm priced
  against a fixed background was the instrument the screen replaced, and the
  rounds it produced stay in `docs/EVAL.md` and `docs/eval/` as evidence. A
  flag that the screen flags is confirmed by a single-gene run
  (`gene_screen --genes <tag>`) on disjoint seeds before it moves a default;
  a behaviour the live seat ships is withheld on the ladder with
  `civvis_orders --without <tag>`.
- ⚠ A contested board — chairs seated with agents pursuing the lanes the live
  seat actually loses to (diplomatic, culture) — is not something the screen
  plays yet; until it does, a gene that only pays against such a field is
  invisible to the ranking. Read
  `docs/eval/2026-08-23-the-arms-that-were-pre-registered-and-never-run.md`
  for the one measured example.
- The screen rows carry end-of-game diagnostics (cities, techs, faith,
  military, captures) beside the outcome; read them to catch a regression a
  win rate hides.
- Keep `random` in the pool as a sanity floor.
- `soak` flags anomalies (no tech progress, minor winners) across seeds.

### 2026-08-17 cleanup status

The historical composite still explains the 2026-08-01 promotion, but the
current production controller is Live policy plus `envoy-priority`. The
`envoy-infrastructure` valuation and `bounded_recovery` repair both remain
reachable only through explicit evaluator/live-bridge constructors after null
results (800 and 600 maps respectively). This is a production-work reduction,
not a deletion of the controls or their evidence.

### 2026-08-01 full-prefix status

The confirmed policy/envoy composite was production `advanced`; no other
unconfirmed evaluator behavior was promoted by that change. The later cleanup
above removed its measured-null infrastructure term.

| comparison | matrix sample | compact | deployment | production consequence |
|---|---:|---:|---:|---|
| policy/envoy composite vs pre-promotion `advanced` | 300 independent maps/profile | 52.2%, +15 | 57.2%, +51 | promoted after deployment PASS |
| revised embedded champion vs stock policy/envoy composite | 300 independent maps/profile | 52.9%, +20 | 50.6%, +4 | retain incumbent; deployment is inconclusive |
| commitment vs pre-promotion `advanced` | 120 maps/profile | 51.0%, +7 | 46.5%, −25 | reject treatment |
| pre-revision gen-14 champion vs pre-promotion `advanced` | 120 maps/profile | 57.3%, +51 | 45.6%, −30 | reject transfer |
| live policy deck vs `advanced_v1` | 300 maps/profile | 50.5%, +3 | 53.7%, +26 | anchor retained |

PR #708's revised genome had three prior matrix passes against the then-current
stock controller. Because #746 subsequently promoted the live policy deck and
two envoy mechanisms, the 2026-08-01 confirmation repeated the comparison with
those mechanisms held on for both weight sets. The compact safety profile was
accepted, but the deployment profile was only 50.6% (+4 Elo-equivalent, 95%
Wilson 45.0%..56.2%; 83 champion-favored versus 82 stock-favored map
directions). It did not pass either required deployment strength check.

Production `advanced` consequently remained the stock-weight, live-policy and
envoy-production composite at that historical point. The revised embedded
snapshot remains an evaluator-only candidate; its positive compact result is
not a deployment strength claim. The exact command and complete outcome are recorded in
[`EVAL.md`](EVAL.md).

The historical controls now mean the following relative to the cleaned
default: `advanced_policy_live_control` turns off the retained priority
reservation; `advanced_envoy_policy` also adds the previously excluded
influence weight; `advanced_envoy_infrastructure` restores the Legacy deck,
turns on the measured valuation, and turns off priority;
`advanced_envoy_priority` restores the Legacy deck and valuation; and
`advanced_envoy_economy` adds influence and valuation while turning off
priority. This makes future mechanism checks explicit rather than allowing
ordinary constructors to silently inherit the promoted behavior.

Evaluator-only fallbacks now report what they actually build: champion-backed
netless policy arms are `advanced_evolved`, and champion-backed netless neural
is `basic_evolved`. Direct evaluation refuses degraded artifacts by default;
`--allow-degraded` is a diagnostic opt-in and is forbidden in `--matrix` mode.
The matrix also uses sample-size-independent profile seeds, so extending a
prefix preserves both profiles' earlier maps.

`--stop-when-decisive` (opt-in, off by default) ends a run at the first
scheduling chunk on which the promotion gate reads `PASS` or `RETAIN` instead
of playing every preregistered pair; in `--matrix` mode each profile child
stops on its own verdict. The gate's verdict rests on the anytime-valid betting
evidence and the betting interval, which hold under optional stopping by
construction, so the verdict is unchanged; the sign test and the retired Wilson
interval assume a fixed sample, and a stopped run says so on its report and
prints how many of the preregistered pairs it played. The recorded crossings
(maps 42–134 on runs of 120–400 pairs) put the saving at 0–70% of an
evaluation's wall. Screening runs and NoRegression tripwires are where it
belongs; a run whose sign test or Wilson line will be cited should keep the
default.

The next strength experiment should target a distinct bottleneck, not retest
this promoted bundle under a new name. Preserve the evaluator controls above
for regression diagnosis and measure any candidate on fresh, independently
confirmed matrix prefixes.
