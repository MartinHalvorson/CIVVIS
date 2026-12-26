# The modifier backlog, measured

[FIDELITY.md](FIDELITY.md) phase 1 established that CIVVIS' rules *numbers*
match the shipped game database — 22 tables at zero divergence. That covers
what things cost and what tiles yield. It says nothing about what things *do*.

Civ VI keeps almost all of that in one place. A leader ability, a belief, a
policy card, a governor promotion and a wonder's effect are the same
construction: a row in `Modifiers` naming a `ModifierType`, which
`DynamicModifiers` resolves into an `EffectType` (what happens) and a
`CollectionType` (who it happens to), plus `ModifierArguments` and an optional
`RequirementSet`. CIVVIS instead hardcodes each effect in Rust.

`tools/civ6_modifiers.py` measures what that costs:

```sh
python tools/civ6_modifiers.py                       # ranked report
python tools/civ6_modifiers.py --effect ADJUST_PLOT_YIELD   # every row using one effect
python tools/civ6_modifiers.py --max-unmodelled N    # ratchet
python tools/civ6_modifiers.py --emit-catalog        # import into data/modifiers.json
python tools/civ6_modifiers.py --check-catalog       # the committed catalog still matches
```

It shares the rules audit's install detection and load order, and applies the
same baseline exclusions, so the two tools describe the same ruleset — and the
importer below is in the same file for the same reason.

## What the census says

2,908 modifier rows across **637 distinct effects**, in the Gathering Storm
baseline with optional game modes excluded, read from the installed load order.

| Status | Effects | Rows |
|---|---:|---:|
| implemented | 87 | 1,666 |
| partial | 1 | 14 |
| unmodelled | 548 | 1,079 |
| out-of-scope | 1 | 149 |

### The two routes now agree on every imported value

⚠ **The expansions rebalance by `<Update>`, not by shipping a new row**, and
this census ignored `<Update>` until 2026-08-24. Gathering Storm leaves the base
`COMPUTERS_BOOST_ALL_TOURISM` row in place and updates its `Amount` from 100 to
25; it does the same to `AIRPORT_BONUS_AIR_SLOTS` and `HANGAR_BONUS_AIR_SLOTS`,
from 2 to 1. The install walk therefore reported base-game numbers while the
compiled cache — which the game built for itself — reported the shipped ones,
and CIVVIS had transcribed the base-game +100% Tourism for Computers.

`tools/civ6_fidelity.py` has always applied `<Update>`; this file had the same
`<Delete>` handling and not the `<Update>` half, which is why the rules-data
audit reported zero divergence on tables the modifier census was reading wrong.
Both routes now emit a byte-identical catalog, which is the strongest available
check that the import reads the ruleset the game runs. Where the two still
disagree — the cache is a smaller ruleset overall — the disagreement is a
finding, not a default.

The compiled `Cache/DebugGameplay.sqlite` is a smaller ruleset than the install
walk when built without optional mods — and a larger one when a live game last
compiled an AI mod alongside Gathering Storm — because it is whatever the game
last compiled for itself rather than a chosen content set in a chosen order.
Both routes emit a byte-identical `data/modifiers.json` (`101` bundles over `22`
effects across `88` wired objects). The installed load-order ratchet now sits
at `1,093`:

```sh
python3 tools/civ6_modifiers.py --max-unmodelled 1093           # installed load order
python3 tools/civ6_modifiers.py --check-catalog                 # catalog, wiring & tree_effects audit
```

Neither database check runs on a CI runner, which has no install and no cache —
the reason `tools/test_ci_wiring.py` lists `civ6_modifiers.py` as one the fleet
checks by hand. What *does* run in CI is `tools/test_civ6_modifiers.py`, whose
hermetic fixtures pin the importer's translations, refusals, and structural
`data/tree_effects.json` duplication guards.

`tools/modifier_coverage.json` holds those judgements with a reason each.
They are seeded by reading the engine for each effect family. **Every covered
row is verified row by row** — all 1,680 of them, against the shipped
`Modifiers` tables. Each entry's note records what was checked and what it
found. Anything absent from the file
counts as unmodelled, so newly shipped content raises the backlog rather than
hiding.

## The finding that matters

The work is not concentrated:

| Share of rows | Effects needed |
|---|---:|
| 50% | 29 |
| 80% | 178 |
| 95% | 492 |
| 100% | 637 |

Twenty-nine effects get you half the rows. The remaining half needs another
608, most of which appear two or three times each. That shape is the argument
for phase 2 stated numerically: hardcoding is efficient right up until it
isn't, and the crossover is around the 50% mark, which CIVVIS is already
approaching. Past it, each additional effect buys roughly three rows, and
there is no batch large enough to be worth a bespoke implementation.

The single largest entry says the same thing from the other direction:
`ATTACH_MODIFIER` is the primitive that lets one modifier attach
another to a collection. It is not a game rule at all — it is the
interpreter's own composition operator, and nothing built out of it can be
expressed without building the interpreter.

## Order of work

1. ~~**Verify the 28 implemented and partial effects row by row.**~~ **DONE**:
   all 33 entries, 1,250 of 1,250 covered rows. Drill in with `--effect`, check
   each row's arguments *and its requirement set* against the CIVVIS path that
   claims to cover it, mark the entry `verified`, and demote whatever does not
   hold. The report prints verified rows against covered rows.

   **The lesson of the pass: the amounts were nearly all right and the
   conditions were not.** `ADJUST_PLOT_YIELD` is the clearest case — 123 rows,
   two defects, and a value-only comparison would have reported zero, because
   both had the correct amount attached to the wrong tiles. Read `Inverse` on
   every requirement (76 of 809 shipped requirements are inverted), read
   `RequirementSetType` (84 of 867 sets are `TEST_ANY`), and follow the grant
   chain: a modifier row says an effect exists, only its owner says whether the
   shipped game ever fires it.

   The divergences it found:

   - a city's Commercial Hub or Harbor granted no Trade Route at all, and
     Merchant Republic none of its two;
   - Theocracy could Faith-buy a Giant Death Robot;
   - the Statue of Liberty granted no Settlers;
   - Laissez-Faire and Nobel Prize each paid one flat number per building tier
     instead of the shipped 2/4 split, and Military Organization was missing
     its flat +4 Great General;
   - Colonial Taxes applied its +25% Gold but not its +10% Production;
   - the Giant Death Robot's tech upgrades hung off the wrong nodes, with an
     invented healing upgrade on Cybernetics and the Particle Beam Siege
     Cannon missing entirely;
   - every unit-Production policy card ignored its era window, so Agoge
     boosted a Modern Infantry as readily as a Warrior.

   Seven errors in ten effects is the argument for running the pass to the
   end:
   the seeded statuses were inspection judgements, and inspection is not
   finding these.

   **Sweep a whole class against its own wording.** `--sweep improvements`
   and its siblings print every entry of a CIVVIS data file beside the
   description the game shows. Effect rows say what a number is; descriptions
   say what clauses exist, and a missing clause is invisible to a row-by-row
   diff because the row simply is not there. Sweeps so far: improvements found
   the Lumber Mill's Mercantilism gate, the Solar Farm's Snow exclusion and a
   hardcoded Appeal list that did not match the shipped table; policies found
   four wrong cards; buildings and districts came back clean.

   Two cautions the sweeps taught. A description can be stale where a table is
   not -- the Ski Resort reads "+4 Tourism" but ships TOURISMSOURCE_APPEAL, so
   **tables win on magnitude and mechanism, descriptions on the existence of a
   clause**. And a card whose effects look nothing like its description is
   usually half-implemented rather than wrong: Public Transport had one of its
   two modifiers, and the description named the other. (Finest Hour was read the
   same way, from the base game's description. Gathering Storm deletes its air
   Production and shows another text.)

   **When two rows disagree, ask the shipped text.** Gathering Storm restates
   beliefs, promotions and city-state bonuses without deleting the base rows,
   so the tables alone often admit two readings. `--describe <tag fragment>`
   prints the localised descriptions with the Gathering Storm wording first: a
   `_EXPANSION2_DESCRIPTION` tag is what the player is actually shown, and the
   plain tag is superseded. That settled the founder beliefs after the tables
   could not, and it is faster than the two structural tells below.

   **Read the condition, not just the amount.** The database ships more than
   one ruleset. City-state Envoy bonuses exist twice over: base-game rows that
   pay the Capital at 1 Envoy and the tier-1 building at 3, and Ethiopia-pack
   rows -- the final-patch structure a Gathering Storm game actually runs --
   that pay Capital *and* tier-1 at 1. They are distinguished only by an
   `_ETHIOPIA` suffix on the `ATTACH_MODIFIER` that binds them. Reading the
   base amounts alone, I "corrected" a correct implementation and had to
   revert it. `--effect` now prints each row's resolved requirement set for
   exactly this reason, and the loader honours `Delete` on attachment tables
   so a detached modifier stops reading as live.

   `ADJUST_CITY_FREE_POWER` is the clean case and shows the shape: fifteen
   rows, of which twelve execute with the shipped amounts (Geothermal Plant 4,
   Hydroelectric Dam 6, three renewables at 2, Reyna's Renewable Subsidizer
   adding 2 to each, Aerospace Contractors' Spaceport 3) and three belong to
   Cardiff, a city-state CIVVIS does not model — content scope, not effect
   scope. Distinguishing those two failure modes is the point of the exercise.
2. **Close the three `partial` entries.** They are now
   `ADJUST_BUILDING_YIELD_CHANGE`, `GRANT_ABILITY` and
   `CITY_GRANT_RANDOM_RESOURCE_PRODUCT` — `ADJUST_PLOT_YIELD` was promoted to
   `implemented` once its two condition defects were fixed and all 123 rows
   checked.

   The first two are partial for the same structural reason: a fixed set of
   named sources executes where the game takes an arbitrary one. **Everything
   they do model is verified correct**, so closing them is not bug-fixing but
   generalisation — which makes them the cheapest rehearsal for the effect
   table in step 3, not independent work.

   `CITY_GRANT_RANDOM_RESOURCE_PRODUCT` is partial for a different reason and
   should not be lumped in: the shipped `ResourceCorporations` effects are
   **+40% modifiers** where CIVVIS pays flat yields. It is Monopolies &
   Corporations content, which the CPL lobby disables with every game mode, so
   it changes no tournament game — and a partial fix there (Wine is grouped
   with Salt where the shipped table puts it with Silk) would leave it
   differently wrong. Convert the whole flat-to-percentage model or leave it.
3. **Then the interpreter**, in the shape phase 2 of FIDELITY.md describes:
   collections, effects, requirement sets, and a loader that reads the shipped
   `Modifiers` rows rather than transcribing them.

The first interpreter slice is now in the engine. A named bundle may declare a
`collection` of `player`, `player_cities`, or `player_units`, plus a borrowed
requirement set with `all`, `any`, and `none` groups. The live collector evaluates
those predicates against the player's current government, civilization,
religion, pantheon, Secret Society, age, policies, technologies, and civics;
changing one of those facts changes the effect without reattaching the bundle.
Static rules-object attachments reject contextual bundles instead of applying
them unconditionally, and nested bundles must be unconditional and stay in the
parent collection. This keeps the existing flattening fast while making the
new conditional path safe to extend.

## The import (shipped)

`data/modifiers.json` is no longer empty, and it is no longer written by hand.
`tools/civ6_modifiers.py --emit-catalog` reads `Modifiers`, `DynamicModifiers`,
`ModifierArguments`, `RequirementSets`, `Requirements` and
`RequirementArguments` through the same loader and the same baseline exclusions
the census uses, translates every row of a **declared** effect into a named
`ModifierSpec` bundle, and prints the wiring that follows: for each bundle, the
CIVVIS ruleset objects the shipped owner tables say grant it. Those objects
carry a `modifiers: ["<bundle>"]` reference, and `Rules::from_values` folds the
bundle into their ordinary effect map, so an imported row executes through the
consumer a hand-written number used to — with the difference that the number is
the game's own. `--check-catalog` re-derives both halves and fails on any drift,
in either direction: a bundle nothing attaches, and an attachment no shipped row
grants, are both errors.

Three refusals keep the import from inventing rules, and they are the part worth
reading:

1. **An effect is imported only when the tool declares a translation for it.**
   Everything else stays in the census as unmodelled. A row emitted under a key
   no consumer reads would be inert data counted as fidelity.
2. **A row carrying an unsupported requirement set is refused.**
   `ModifierRequirement` covers player facts (government, civilization,
   religion, pantheon, Secret Society, age, policies, technologies, civics),
   unit state and identity (`unit_embarked`, `unit_wounded`, `unit_kind`,
   `unit_tag`, `unit_promotion_class`, `unit_domain`, `unit_ability`), and
   plot predicates (`plot_adjacent_feature`, `plot_is_hills`). Unsupported plot
   predicates such as the Diplomatic Quarter's
   `PLOT_ADJACENT_DISTRICT_TYPE_MATCHES`, God of War's 8-tile Holy Site
   requirement, and `COLLECTION_COUNT_ATLEAST` remain refused rather than
   emitted unconditionally.
3. **Only `COLLECTION_OWNER` and `COLLECTION_PLAYER` (plus combat-scoped
   post-combat yield rows) are statically folded.**
   Bundles carrying requirements or unit-scoped collections (`player_units`,
   `all_units`) are wired under `contextual_modifiers` on `data/civs.json`,
   `data/features.json`, `data/techs.json`, and `data/wonders.json` and
   evaluated dynamically against `ModifierContext` rather than flattened into
   static `effects` maps. Innate unit abilities (`UnitAbilities.Inactive = false`)
   resolve through `TypeTags` onto `data/units.json`, while inactive abilities
   remain gated on explicit `GRANT_ABILITY` chains (including `GameModifiers`
   Natural Wonder proximity grants).

The catalog now spans **22 effects, 101 bundles, and 88 wired objects** across
thirteen data files (`buildings.json`, `civics.json`, `civs.json`, `districts.json`,
`features.json`, `governments.json`, `great_people.json`, `policies.json`,
`promotions.json`, `techs.json`, `units.json`, `wonders.json`, and
`modifiers.json`), with install XML and `DebugGameplay.sqlite` emitting
byte-identical JSON:

- **First slice (10 effects, 40 bundles):** `GRANT_INFLUENCE_TOKEN`,
  `ADJUST_PLAYER_DIPLOMATIC_VICTORY_POINTS`,
  `ADJUST_PLAYER_EMBARKED_UNIT_MOVEMENT`, `ADJUST_PLAYER_TOURISM`,
  `ADJUST_PLAYER_DISTRICT_AIR_SLOTS`, `GRANT_AIR_SLOTS`,
  `ADJUST_UNIT_ATTACK_RANGE`, `ADJUST_UNIT_NUM_ATTACKS`,
  `ADJUST_UNIT_ATTACK_AND_MOVE`, and promotion rows of `ADJUST_UNIT_SIGHT`.
- **Second slice (closing `ADJUST_UNIT_SIGHT` + 5 newly promoted effects, +30
  bundles, −36 open rows):**
  - **`ADJUST_UNIT_SIGHT` (`partial` → `implemented`, 7 rows):** unit-state and
    unit-tag predicates in `ModifierRequirement` / `ModifierContext` close the
    honest partial on Phoenicia's `MEDITERRANEAN_COLONIES_EXTRA_SIGHT` (`+2`
    sight when `unit_embarked: true` and `unit_tag: "class_settler"`) and also
    import Portugal's `PORTA_DO_CERCO_EXTRA_SIGHT` (`+1` sight for
    `class_all_units`), evaluated in `unit_sight` and the vision caches.
  - **Rock Band district and improvement selectors (`24` rows):**
    `ADJUST_UNIT_ROCK_BAND_LEVEL_DISTRICT` (15 rows),
    `ADJUST_UNIT_TOURISM_BOMB_DISTRICT` (7 rows),
    `ADJUST_UNIT_ROCK_BAND_LEVEL_IMPROVEMENT` (1 row), and
    `ADJUST_UNIT_TOURISM_BOMB_IMPROVEMENT` (1 row) compile through typed
    district/improvement selectors on `ModifierSpec` and drive
    `rock_concert_venue_details`, `rock_band_stage_future`, and the Rock Band
    promotion chooser directly from `data/modifiers.json`.
  - **`GRANT_SPY` (`5` rows):** `TECH_GRANT_SPY` (Computers), `CIVIC_GRANT_SPY`
    (Diplomatic Service, Nationalism, Ideology, Cold War), `GOV_GRANT_SPY`
    (Intelligence Agency), and Catherine de Medici's Castles-gated
    `UNIQUE_LEADER_ADD_SPY_CAPACITY` on France (`contextual_modifiers`) now all
    flow from `data/modifiers.json`; the duplicated `spy_capacity` rows and a
    double-counted `near_future_governance.governor_titles` row were removed
    from `data/tree_effects.json`, guarded by both structural CI checks in
    `tools/test_civ6_modifiers.py` and live database checks in
    `--check-catalog`.
- **Third slice (+3 promoted effects, +16 bundles, −18 open rows):**
  - **`GRANT_PROMOTION` (`5` rows, all 5 imported):** the four Giant Death
    Robot technology upgrades (`TECH_ADVANCED_AI` → `PROMOTION_GDR_AA_DEFENSE`,
    `TECH_ADVANCED_POWER_CELLS` → `PROMOTION_GDR_SIEGE_LASER`,
    `TECH_CYBERNETICS` → `PROMOTION_GDR_BONUS_MOVEMENT`,
    `TECH_SMART_MATERIALS` → `PROMOTION_GDR_ARMOR_UPGRADE`, each gated on
    `UNIT_TAG_MATCHES(CLASS_GIANT_DEATH_ROBOT)`) wire onto `data/techs.json`
    `contextual_modifiers`, and Mont St. Michel's `MONT_ST_MICHEL_GRANT_MARTYR`
    wires onto `data/wonders.json` `contextual_modifiers` (replacing hardcoded
    `apostles_gain_martyr` and also granting `martyr` to existing Apostles on
    wonder completion).
  - **`ADJUST_UNIT_IGNORE_TERRAIN_COST` (`8` rows, 6 imported + 2 verified
    inactive Natural Wonder abilities):** `ALPINE_IGNORE_HILLS_MOVEMENT_PENALTY`
    (`alpine`), `RANGER_IGNORE_FOREST_MOVEMENT_PENALTY` (`ranger`),
    `ETHIOPIAN_OROMO_CAVALRY_IGNORE_HILLS_MOVEMENT_PENALTY` (`oromo_cavalry`),
    `KHEVSURETI_IGNORE_HILLS` (`khevsureti`), `NAGAO_FOREST_MOVEMENT`
    (`kongo_shield_bearer`), and `MOD_IGNORE_TERRAIN_COST` (`helicopter`, with
    its inactive religious twin running through `missionary_zeal`). The
    remaining two inactive abilities (`ABILITY_ALPINE_TRAINING` / Matterhorn
    and `ABILITY_ALTITUDE_TRAINING` / Mount Everest) stay refused until
    `ModifierRequirement` expresses plot-adjacent feature triggers.
  - **`ADJUST_UNIT_IGNORE_SHORES` (`5` rows, all 5 imported):**
    `AMPHIBIOUS_BONUS_IGNORE_SHORES` (`amphibious`), `REDCOAT_DISEMBARK`
    (`redcoat`), `KNARR_IGNORE_EMBARK_DISEMBARK_COST` (`Norway`:
    `class_all_combat_units` / `class_landcivilian` / `class_support`),
    `MEDITERRANEAN_COLONIES_IGNORE_EMBARK_DISEMBARK_COST` (`Phoenicia`:
    `class_settler`), and `GITARJA_RELIGIOUS_NO_EMBARK_DISEMBARK_COST`
    (`Indonesia`: `class_religious_all`), evaluated through class-level unit
    tags on `ModifierContext`.
- **Fourth slice (+2 promoted effects, +15 bundles, −13 open rows, `1,106 → 1,093`):**
  - **`ADJUST_UNIT_IGNORE_RIVERS` (`2` rows, both imported):**
    `AMPHIBIOUS_BONUS_IGNORE_RIVERS` (`PROMOTION_AMPHIBIOUS` → `promotions.json`)
    and `MOD_IGNORE_CROSSING_RIVERS_COST` (`ABILITY_IGNORE_CROSSING_RIVERS_COST`
    on `CLASS_HELICOPTER` → `units.json` `helicopter`, replacing the hardcoded
    `ignores_river_movement_cost` flag; its inactive religious twin continues
    via Missionary Zeal's `religious_flat_movement`). Evaluated in both
    `MovementTables` river-crossing movement and melee river-attack waivers.
  - **`ADJUST_UNIT_POST_COMBAT_YIELD` (`11` rows in XML, `7` in cache; 6
    modelled-owner rows imported without double-counting):**
    `BOARDING_GOLD_FROM_NAVAL_VICTORY` (`boarding`, 100% Gold vs `DOMAIN_SEA`),
    `NIHANG_FAITH_FOR_VICTORIES` (`trehsool_mukh`, 50% Faith),
    `MANDEKALU_POST_COMBAT_GOLD` (`mandekalu_cavalry`, 100% Gold),
    `ROUGH_RIDER_POST_COMBAT_CULTURE` (`rough_rider`, 50% Culture on home
    continent), `NATIVECONQUEST_ADJUSTPOSTCOMBATYIELD` (`native_conquest`,
    50% Gold vs earlier-era units), and `TRAIT_LEADER_FAITH_KILLS` (`Georgia` /
    Tamar, 50% Faith while preserving BBG's 100% override). The other 5 rows
    (`GOD_OF_WAR_FAITH_KILLS_MODIFIER`, Gorgo's `UNIQUE_LEADER_CULTURE_KILLS`,
    and Varangian Harald's 3 `HARALD_LEVIED_UNITS_*` rows) also execute in
    combat resolution.
  - **Natural Wonder proximity unit abilities (`GameModifiers` +
    `COLLECTION_ALL_UNITS` + `PLOT_ADJACENT_FEATURE_TYPE_MATCHES`, +7 bundles
    closing the remaining 2/8 `ADJUST_UNIT_IGNORE_TERRAIN_COST` rows):**
    `MATTERHORN_ADJACENT_UNITS_GRANT_ABILITY` (`ABILITY_ALPINE_TRAINING`),
    `ALPINE_TRAINING_IGNORE_HILLS`, and `ALPINE_TRAINING_COMBAT_HILLS` (+3 CS on
    Hills) wire onto `data/features.json` `matterhorn.contextual_modifiers`;
    `EVEREST_ADJACENT_UNITS_GRANT_ABILITY` (`ABILITY_ALTITUDE_TRAINING`) and
    `ALTITUDE_TRAINING_IGNORE_HILLS` wire onto `mount_everest.contextual_modifiers`;
    and `GIANTS_CAUSEWAY_GRANT_UNIT_ABILITY` (`ABILITY_SPEAR_OF_FIONN`) +
    `SPEAR_OF_FIONN_ADJUST_COMBAT_STRENGTH` wire onto
    `giants_causeway.contextual_modifiers`. Both XML and `DebugGameplay.sqlite`
    (`GameModifiers` added to `OWNER_TABLES`) emit byte-identical JSON, and
    `src/game/wonder_visits.rs` evaluates persistent ability grants and effects
    directly from the imported bundles.

`src/game/modifier_tests.rs` proves each slice lands in a running game rather
than only in the ruleset.

### Dynamic-fidelity differential replay in CI

Static catalog parity proves rules numbers match; dynamic differential replay
proves multi-turn state transitions stay deterministic and localize drift to an
exact `(turn, phase, occurrence)` frame and RFC 6901 JSON pointer:

- **`tests/fixtures/differential/`:** carries four checked-in corpora:
  1. Compact transition spine (`golden.jsonl`, turns 0–1).
  2. 6-turn multi-subsystem corpus (`multi_turn_*`, turns 0–5, 18 frames).
  3. Sanitized early-game 5-turn live-mirror bridge capture (`live_mirror_*`,
     turns 1–5, 15 frames projected directly through `LiveMirror::new` and
     `LiveMirror::sync`).
  4. Sanitized mid-game 4-turn live-mirror bridge capture
     (`live_mirror_midgame_events.jsonl`, `live_mirror_midgame_golden.jsonl` /
     `live_mirror_midgame_candidate.jsonl` / `live_mirror_midgame_manifest.json`,
     turns 94–97, 12 frames covering active combat HP/XP, diplomatic war and
     6 city-states with live envoy changes, and 4 founded religions with active
     per-city follower and pressure growth).
- **`.github/workflows/tests.yml` (`repository-ratchets`):** runs both
  `python3 tools/check_differential_golden.py` (glob-discovering every
  `*manifest.json` corpus and executing 18 semantic, structural, early-mirror,
  and mid-game combat/diplomacy/religion fault-injection probes via
  `tools/civ6_differential.py`) and
  `python3 tools/civ6_differential.py` directly on the multi-turn corpus,
  graduating `civ6_differential.py` out of `CANNOT_RUN_IN_CI` in
  `tools/test_ci_wiring.py`.
- **`tests/differential_replay.rs` (`rust-target-tests`):** drives deterministic
  multi-turn headless `Game` replays plus both early-game (turns 1–5) and
  mid-game (turns 94–97) sanitized Civ VI bridge `events.jsonl` streams through
  `LiveMirror::new` + `LiveMirror::sync`, serializes canonical JSONL transition
  traces, and runs `tools/civ6_differential.py` to assert zero drift against
  both verified golden mirror traces and exact JSON-pointer localization under
  injected modifier and mirror-sync drift (`unique_leader_add_spy_capacity`,
  `porta_do_cerco_extra_sight`, synced treasury `/gold`, unit coordinates,
  city pop, mid-game combat HP `/units/0/hp`, envoy counts
  `/diplomacy/envoys/*`, and religion followers `/cities/0/religion_followers/*`).
- **`tools/test_civ6_differential.py`:** discovered automatically by
  `tools/run_tool_tests.py`, pinning JSON-pointer escaping, non-finite number
  rejection, strict type checking, turn windowing, and end-to-end golden
  ratchet execution.

### What the next slice should be

The remaining backlog is genuinely long-tailed and its head is content CIVVIS
does not model — Great Person individuals, Commemorations, and unique
civilization traits. Two slices stand out next:

- **Plot-entry Natural Wonder triggers (`PLOT_FEATURE_TYPE_MATCHES`)**:
  extending `ModifierRequirement` with `plot_feature` would import Fountain of
  Youth (`FOUNTAIN_OF_YOUTH_UNITS_GRANT_ABILITY` → `ABILITY_WATER_OF_LIFE`) and
  Bermuda Triangle directly from `GameModifiers`.
- **Policy-card trade multipliers (`ADJUST_PLAYER_TRADE_ROUTE_YIELD_MODIFIER`)**:
  importing Letters of Marque / trade-route percentage multipliers and
  city-happiness yield modifiers (`ADJUST_CITY_HAPPINESS_YIELD`, Scotland's
  4 active rows) from `data/modifiers.json`.

`ADJUST_PLAYER_TRADE_ROUTE_YIELD_MODIFIER`'s 12 rows on `PolicyModifiers` are
all Letters of Marque's, which the CIVVIS deck has had since 2026-12-25
(`trade_route_yield_pct`). Owner tables say what grants a row, not whether this
engine has the grantor; ask the ruleset before ranking.

Content scope — the civilizations, units and buildings CIVVIS does not model
at all — is measured separately by the "Only in Civ VI" columns of
`tools/civ6_fidelity.py`. The two backlogs are independent: implementing an
effect makes the content that uses it expressible, and adding content makes
the effects it needs load-bearing.
