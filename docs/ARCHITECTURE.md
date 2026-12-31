# Architecture

> **Just want to play against CIVVIS AI in Civilization VI?** Subscribe to the
> free **CIVVIS AI fix** Steam Workshop mod via
> [Battle CIVVIS AI in Civ 6](https://civvis.ai/battle-civvis-ai-in-civ-6/) —
> normal Civ VI rules (no modded units or balance changes), fast deterministic
> AI (not an LLM) running 100% offline inside Single Player, and proven beating
> Lv 8 Deity with zero AI bonuses. This document describes the simulator and AI
> engine's internal Rust and browser architecture.

## Layers

```text
data/*.json
    ↓
Rules + map generation
    ↓
Game state machine + Action protocol
    ↓
observations / scripted agents / search experiments
    ↓
CLI / HTTP server / browser / WASM / evaluation tools
```

- **Rules and content** — `crates/civvis-rules/src/rules.rs`, `crates/civvis-rules/src/validate.rs`, and `data/*.json`.
  Units, technologies, civics, buildings, districts, projects, governments,
  policies, leaders, civilizations, map settings, and other catalogues are data.
  The canonical ruleset is embedded in the binary; tools can load a data
  directory for validation and mod work.
- **World generation** — `crates/civvis-mapgen/src/mapgen.rs`, `crates/civvis-world/src/world.rs`, `crates/civvis-foundation/src/fractal.rs`, and
  `crates/civvis-foundation/src/sphere.rs`. Flat maps and geodesic Planet worlds share the same `Pos` and
  adjacency-facing game APIs. A closed world is a lattice cut from a solid
  (`sphere::Solid`): the icosahedron is the Planet, and the tetrahedron is a
  world of four flat faces with a three-sided tile at each corner. Rules ask
  either one only for neighbours, distances and directions. The six world types Civilization VI ships are
  drawn by a port of its own map scripts in `crates/civvis-mapgen/src/mapgen/shipped/`, held to the
  scripts' output by the fixtures beside it. Rivers, sea ice, coastal lowlands
  and resources follow the game's map utilities on every world type
  (`crates/civvis-mapgen/src/mapgen/rivers.rs`, `ice.rs`, `lowlands.rs`, `resources.rs`), and
  `crates/civvis-mapgen/src/mapgen/rows.rs` gives those passes the rows and latitudes a script
  expects on any shape; a stock globe's are those of the Mercator chart its
  script drew on (`crates/civvis-mapgen/src/mapgen/stock.rs`).
- **Game** — `src/game.rs`, with `src/game/` beside it. `Game` owns
  authoritative state: players, map,
  units, cities, diplomacy, victory state, event log, and the serialized RNG.
  All player-visible mutation goes through `Game::apply(pid, &Action)`.
  Illegal actions return an error without becoming a second mutation path.

  `src/game/` holds the production submodules (`adjacency`, `quests`) and
  **every test module**, one file each. Tests used to be written inline, which
  is why `game.rs` reached 77k lines with 27k of them test code interleaved
  through the production body: a change to a method and a change to a test two
  hundred lines away were edits to the same file, and at this repository's
  merge rate that is a conflict. A new test module belongs in `src/game/` as
  `#[cfg(test)] mod name;` — `super` still resolves to `game`, so nothing about
  writing the test changes.
- **Observation** — `src/obs.rs` produces the fog-filtered JSON view used by a
  seated player and the HTTP API. `src/obs_tensor.rs` produces a fog-honest
  spatial tensor for offline learning. The spectator has an explicitly
  omniscient view; it is not a player observation.
- **Agents** — `src/ai.rs` holds the `Ai` trait, `RandomAi` and `BasicAi`,
  which plays city-states and barbarians and is embedded inside `AdvancedAi`.
  `src/ai/advanced.rs` is the production major-civilization controller, and
  `src/ai/advanced/` holds its decision modules, one per domain or gene, with
  every gene declared in `src/ai/advanced/genes.rs`. The order of a turn is in
  `src/ai/advanced/empire_turn.rs`, phase by phase;
  `python3 tools/codemap.py --turn` prints it from the source. A new test goes in `src/ai/advanced/tests.rs`, a file under
  `src/ai/advanced/tests/`, or a `#[cfg(test)]` module beside its code.
  `src/strategic.rs` is a rollout-search experiment, not a seat the live game
  plays.
- **Evaluation and training** — `src/elo.rs` (Elo arithmetic and the built-in
  agent registry), `src/evolve.rs`, `src/action_space.rs`, and the binaries
  under `src/bin/`. The strategy league (`src/league.rs`), the rating layer
  (`src/rating.rs`, `src/arena.rs`) and the tournament harness were removed
  on 2026-08-23 (#2357; `docs/closed/LEAGUE.md`). Python in `tools/`
  trains offline models, analyzes evidence, and supervises deployments; it is
  not the game engine.
- **Interfaces** — `src/main.rs` exposes the CLI, while `src/server.rs` serves
  the JSON protocol and the browser client in `web/index.html`. The browser
  renderer stays in `web/assets/app.js`; the setup and Civilization VI bridge
  live in the separately served `web/assets/app_setup.js`. Both are classic
  scripts intentionally: inline controls and renderer callbacks keep their
  existing global contract while setup work no longer conflicts with map
  rendering edits. Native, beta, and WASM delivery all serve the same pair,
  plus `web/assets/app_palette.js`, `web/assets/app_arena.js`,
  `web/assets/app_clock.js` and `web/assets/app_standings.js` (the map's
  palette, the Arena Stats record between games, the turn plate's Live time
  stopwatch, and the player standings' per-city averages and heading
  explanations; all carved out of `app.js` and loaded ahead of it), `web/assets/app_launches.js` (rockets, nuclear strikes and the fallout they leave, each launch and strike played whole at the pace of the world), `web/assets/app_solid.js` (what a world with flat faces draws differently from a ball: where a direction lands on its face, which faces are in view, and the silhouette), `web/assets/app_mobius.js` (a Möbius strip world in three dimensions: an opaque band with its own ground on each side, upright at the front with its twist behind, and the Flip that rolls it over to the other side), `web/assets/app_moments.js` (sound and payoff banners, which only read
  the turn's events, and the result card's game stats graphs, one per measure with every civ on it, drawn from
  `/state` `game_stats`), `web/assets/app_touch.js` (a finger that holds a button
  or taps a figure reads its hover; the site's other pages carry it too) and `web/assets/app_frontdoor.js`, the main menu, Create
  Game and game menu screens that only the published site shows. The site lands
  on the live AI game: the menu opens only at `?menu` or from inside a game. It
  holds no game logic of its own: it writes the same setup controls and calls
  the same start.
  The same Rust engine is compiled for native and WASM use.
- **Civilization VI bridges** — `tools/civ6_control/rivals/` packages the free
  Steam Workshop mod (**CIVVIS AI fix**), which since version 13 translates the
  Rust deployment planner directly into pure Lua (`tools/workshop_planner.py`) so
  Single Player opponents run completely offline inside Civ VI with no external
  app. The optional desktop controller (`tools/civ6_hotseat.py`,
  `tools/civ6_solo.py`, `tools/civ6_play.py`) drives the Lua control mod over a
  mirror using the native Rust decider for Hot Seat play, faster native
  Gathering Storm turns, and automated benchmarking. (`tools/civ6_strategy.py`,
  which exported a league genome's economic subset to the grounding mod, left
  with the league — #2357.)

The former Python `rules.py`, `game.py`, `hexgrid.py`, `CivEnv`, and
`ai/basic_ai.py` architecture no longer exists.

## Action protocol

`Game::legal_actions(pid)` returns the valid `Action` values for the current
state. `Game::apply` consumes the same enum, so internal agents, the HTTP API,
replay tools, and tests do not maintain separate rule paths. Serde gives each
action its tagged JSON representation.

The enum currently has 106 variants across these families:

- movement, attacks, air operations, fortification, pillaging, upgrades, and
  formations;
- founding, improving, harvesting, purchasing plots, and assigning citizens;
- city production and purchases, districts, projects, specialists, and Great
  People;
- research, civics, governments, policies, governors, dedications, religion,
  and Secret Societies;
- diplomacy, deals, alliances, emergencies, World Congress, espionage, trade,
  envoys, and occupied-city decisions;
- turn completion and other mandatory choices.

Do not add a side-channel for a controller. A new player action needs an
`Action` variant, legality enumeration, a `Game::apply` handler, serialization,
and tests.

## JSON boundary versioning

`src/protocol.rs` owns the contract shared by the native HTTP server and the
WASM router. Public JSON objects carry `protocol: "civvis-json"` and
`protocol_version: 1`; the existing fields stay at the top level so a client
can adopt the marker without rewriting its decoder. Requests may omit the
marker for compatibility with older clients, but a future version is refused
before an action or save is decoded.

Durable saves use the envelope
`{format: "civvis.save", save_format_version: 1, game: {...}}`, with `rivals`
beside the game where a person chose which agent to play against. The loader
accepts that envelope and the raw `Game` JSON written by older builds, making
the migration one-way and explicit. Save files are written atomically, and
the same decoder is used by named saves, autosaves, uploads, and the browser
build so the two runtimes cannot silently develop different formats.

## Where a figure of the standings comes from

Pointing at a figure of Player stats opens what makes it: a civilization's
Science by Campus, Library, city-state and wonder. `GET /stat-sources?player=ID`
(`&city=ID` for one city) answers with every figure of that row at once, and the
page asks when somebody points at one, so a turn nobody asks about costs nothing.

The lines are not a second calculation. The rules that add up a city's yields,
its Loyalty, its Amenities, its Tourism and the speed of its build hand each sum
so far to a `Notes` or `Tally` (`src/game/notes.rs`), and what the sum grew by is
what that source pays. Every other caller passes `NoNotes`, whose methods are
empty. A new source of a yield therefore needs one line after it,
`notes.flat(PaidBy::..., &ys)`. Without that line its pay goes to the next source noted, so
the box still adds up but names the wrong one. `src/game/stat_sources.rs` gathers the notes and
its tests hold every box to the figure beside it.

**B PROD** is what the cities make with everything that stays as it is, and
**E PROD** what goes into the builds at hand with what the player has set up for
them (`Game::city_production_rates`): a city with 6 and a card for +100% toward
ships makes 6 and puts 12 into a Galley. What Envoys, a wonder, a building, a
belief or the civilization's own ability add toward the build is there to stay, so
it is in both. Policy cards, the government, Governors, dedications, alliances and
the World Congress are in the second alone (`stays` in `stat_sources.rs`). A seat
sees its own civilization taken apart and a rival's figures alone, except for the
score.

## Turn lifecycle

Players act sequentially. At a turn boundary the engine refreshes units and
visibility, applies healing and ongoing effects, settles city yields, growth,
production, borders, trade, research, civics, income, maintenance, diplomacy,
climate/disasters, era systems, and victory progress. The game then exposes the
next player's legal actions.

Victory checks use the represented Civilization VI routes: Science, Culture,
Religion, Diplomacy, Domination, and turn-limit Score. The same checks are used
by human play, scripted play, rollouts, tournaments, and exact victory tests.

## AI architecture

### Production controllers

`BasicAi` is a deterministic, full-state heuristic. It is deliberately cheap
and is used for city-states and barbarians. `AdvancedAi` wraps a persistent
hierarchy around the same legal-action interface for major civilizations:

```text
victory pressure and empire assessment
    ↓
persistent strategic plan and city roles
    ↓
campaigns, settlements, builders, trade, diplomacy, and spending
    ↓
domain-specific force groups and tactical candidates
    ↓
Game::apply(Action)
```

Combat units are clustered by movement domain and command distance into
`ForceGroup`s with a shared objective, anchor, focus target, readiness, local
strength, and posture. Orders are recomputed between unit actions, so a kill,
retreat, opened route, or local-power change can alter the rest of the turn.

Candidate attacks use a static exchange score and a bounded forcing-reply
extension on a clone. Only forcing combat responses are expanded. This is real
local search inside `AdvancedAi`; macro rollout search is not the only search in
the codebase.

### Experimental controllers

`StrategicAi` wraps `AdvancedAi` and periodically projects an adaptive branch
plus enabled victory-lane commitments. Decided branches return the outcome;
unresolved branches use score share blended with an optional 25-feature value
net. Priors may answer before a rollout, and `ReviewCensus` reports which path
actually decided each review.

`NeuralAi` applies a similar optional scalar value net to scripted peace/war
rollouts on top of `BasicAi`. `PolicyAi` applies candidate tactical actions to
clones and greedily scores their resulting state before handing routine work to
`AdvancedAi`. `ProductionSearchAi` projects candidate city builds. None is the
default major controller, and the latter two are retained in part because their
controlled evaluations were negative.

The repository embeds an evolved scripted genome but no value net. Agent
factories therefore resolve missing learned artifacts to documented scripted or
score-share behavior. `builtin_provenance` uses the same loaders as the agent
factory so an evaluator can report what will actually play.

### Seating

`Session::ai_fleet` constructs stock `AdvancedAi` — the deployment genome —
for major civilizations and `BasicAi` for minors/barbarians. A person's seat
is named for this game only and rated into nothing; auto-play can hand a seat
to any built-in agent by name. (Rated league seating was removed on
2026-08-23 — #2357, `docs/closed/LEAGUE.md`.)

## Learning surfaces

The runtime and training representations are intentionally distinct:

- `evolve::features` — 25 full-state empire aggregates used by the scalar MLP;
- `obs_tensor` — 25 fog-honest spatial planes plus public/global values;
- `action_space` — stable action-kind names.

The `selfplay` and counterfactual/Q exporters that wrote training corpora, the
34-term `decision_features` vector and the contextual action encoder were
removed with the closed experiments in #7455 (`docs/closed/README.md`). Python
tools train scalar or spatial models. A spatial checkpoint currently has no Rust
consumer, and no learned model file is committed, so these are development
surfaces rather than claims about the live agent.

## Determinism and serialization

One serialized `Rng` drives engine randomness. Scripted agents use seeded local
RNGs only where needed. The same initial state and action sequence reproduce the
same game, and JSON saves round-trip the state required to continue it.

Search clones the same state machine and applies real actions; it does not use a
simplified shadow rules engine. Evaluation relies on that property for paired
maps, replay, counterfactual labels, and provenance checks.
