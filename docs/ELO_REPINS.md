# The `advanced_v1` re-pin log

⚠ `ai_eval` was removed in #2351 (2026-08-23): the paired evaluator and its arm registry were retired in favour of the gene screen (`docs/GENE_SCREEN.md`). Every `ai_eval` command in this document is kept as the record of how a result was measured — it does not run against this tree.

Every change that reached `src/ai.rs` or `src/ai/advanced.rs` under the frozen
rating anchor, and the argument for why it did not change what the anchor
plays. It was the paper trail behind `ELO_PROTOCOL_VERSION` and the ledger in
`docs/EVAL.md`; the ledgers and the tournament harness were removed on
2026-08-23 (#2357), and the anchor pin itself stays — `ANCHOR_BEHAVIOUR_FNV`
in `src/main.rs` still hashes what `AdvancedAi::legacy()` plays, because a
change that moves it is a change that reached production without a gene in
front of it. New re-pins still belong here.

## Why it lives here and not in `src/main.rs`

It lived there — 1,371 lines of doc comment on one constant — until 2026-08-17.
That constant was an FNV hash of every byte of both AI files, so any edit to
either, **including a typo fix in a comment**, moved it and had to be re-pinned
with a paragraph explaining why the change was free.

Measured over the thirty days to 2026-08-17: **248 of about 1,669 merged pull
requests rewrote that constant**, at a rising rate (14% on 08-04, 40% on 08-15,
48% on 08-16, 6 of 6 on 08-17), and **173 of the 359 commits that touched
`main.rs` at all touched nothing but this comment**. Both edits landed at a
fixed point, so concurrent pull requests conflicted structurally rather than
occasionally — a serialisation point in the middle of a fleet merging a hundred
changes a day.

The byte hash is gone. `ANCHOR_BEHAVIOUR_FNV` now pins what `advanced_v1`
**does**: every action it applies across five profiles, from a two-player 20x14
duel to the six-player 54x34 deployment shape, plus an archipelago for the
embarkation paths a land map never reaches. A default-off addition cannot move
it, because the anchor never reads one — which is the claim every entry below
makes in prose, now checked by playing the games.

Entries are kept because they are the record of what was argued at the time. New
entries belong here, appended, and no longer need to accompany a constant edit:
**if `advanced_v1` still plays the same game, the test stays green on its own.**
An entry is still worth writing when a change reaches the shared AI files and
you want the reasoning on record.

---

`advanced_v1` freezes the planning configuration, but deliberately shares
the production Basic/Advanced implementation. Pin those sources so a code
edit cannot silently change the longitudinal anchor. If an edit reaches
the legacy path, bump the Elo protocol and start a new ledger; if it is
provably gated away, review that fact before updating this guard.

Recomputed after removing default-off experiments that had no whole-game
proof. The fingerprint covers the whole of both files, so any future edit
must either pass the fixed-prefix compatibility check or advance the Elo
protocol and start a new ledger.

#660 subsequently adds only default-off evaluator fields and a disabled
production prepass. `AdvancedAi::legacy()` leaves those gates off; the merged
source contract was re-pinned only after its fixed-prefix behavior check.

#672 adds two more default-off adaptive-Expansion flags and observer-only
action telemetry. With all flags false, a matched release-mode `ai_eval
advanced basic --pairs 10 --players 4 --turns 200 --seed 31337 --jobs 1`
comparison against pre-#672 `374e0f0` had identical scores, sweeps, seat
metrics, victory mix, and strategy-transition counts across 40 Advanced
seat-games and 4,022 observed Advanced turns. The only added report is a
zero-valued telemetry block, so this fingerprint is deliberately re-pinned
rather than changing the Elo protocol.

#673 similarly adds an empty `BeliefState` and a default-off pressure arm.
A clean `2f3dcb7` release build and this branch both produced the identical
19/20 Advanced game wins, scores, sweeps, seat metrics, victory mix, and
strategy-transition counts across 40 Advanced seat-games and 4,022 observed
Advanced turns on that same fixed prefix. The re-pin is justified because
the arm never observes or contributes a nonzero term while its flag is off.

#686 repairs a legacy settlement path: a passable natural wonder must not
remain a settler target when `Game::can_found_city` will always reject it.
Because that behavior is live for `advanced_v1`, the Elo protocol advances
to v3 and the source contract is recomputed with the new ledger rather than
being treated as a default-off compatibility re-pin.

#697 lands the Civilization VI bridge. It adds `forget_unit_memory` and
`remap_unit_memory` to both agents and a `settle_ranking` wrapper, none of
which the play path calls — only `civvis_orders --fresh-board` and
`civvis-advise` do — and one guard inside `settle_sites` that skips a site in
`Game::blocked_city_sites`. That set has exactly one production writer,
`mirror.rs`, which fills it from a host engine's refusals; `Game::new` and
`From<GameSer>` both leave it empty and nothing in an ordinary game ever
inserts into it, so the guard cannot fire outside the bridge. Measured on the
fixed prefix the re-pins above use — `ai_eval advanced basic --pairs 10
--players 4 --turns 200 --seed 31337 --jobs 1`, release, this branch against
`main` at `81636d9` — the two reports are **byte-identical**: 19/20 game wins,
95.0% paired-map score, 9 sweeps and 1 neutral, and every seat metric equal
across 20 games and 2,310 turns. Default-off compatibility re-pin; the Elo
protocol does not move.

#704 widens `PolicySpec::replaces` from `Option<Name>` to a list, because
Civilization VI's `ObsoletePolicies` lets one card retire several. The only
edit inside this anchor is the obsolete-card scan adapting to the new type:

```text
- .filter_map(|policy| policy.replaces.clone())
+ .flat_map(|policy| policy.replaces.iter().copied())
```

**`data/policies.json` is untouched by that PR**, so every `replaces` still
deserializes to exactly one name, and a `filter_map` over `Option` and a
`flat_map` over a one-element `Vec` collect the identical set. The obsolete
set, and therefore every policy decision downstream, cannot differ — this is
a type change, not a behaviour change. Confirmed on the same fixed prefix,
release, this branch against `main` at `1d8567b`: the two `ai_eval` reports
are **byte-identical**. Compatibility re-pin; the Elo protocol does not move.

#682 adds fog-aware campaign and battlefront observation to the live
controller, but `AdvancedAi::legacy()` explicitly disables every new
branch. A clean `41c02c0` release build and this branch produced identical
output from `ai_eval advanced_v1 basic --pairs 10 --jobs 1 --seed 31337
--players 4 --turns 200 --deployment-comparison`: all 20 game results,
scores, sweeps, seat metrics, victory mix, and strategy-transition counts
matched across 40 Advanced-v1 seat-games and 4,300 observed Advanced-v1
turns. The source contract is deliberately re-pinned after that direct
compatibility check rather than changing the Elo protocol.

#684 adds one default-off evaluator field, `AdvancedAi::plan_city_target`,
and the delegated-call substitution it gates. With the flag false the
substitution is a `bool::then` that returns `None` and touches nothing, so
this is a compatibility re-pin and not a protocol change. It is earned the
way the entries above are: a matched `ai_eval advanced basic --pairs 10
--players 4 --turns 200 --seed 31337 --jobs 1` on a clean `origin/main`
build and on this branch, compared in full.

#719 freezes that live battlefront observation at the start of a major
turn, including camouflage detection. `advanced_v1` still disables the
observation path. Clean before/after release builds produced byte-identical
output from the same 10-map deployment comparison as #682: 16/20
`advanced_v1` game wins, 80.0% paired-map score, six sweeps, and 4,264
observed Advanced-v1 player-turns. The contract is re-pinned because the
gated legacy path did not move; the Elo protocol does not change.

The Civ VI bridge also needs to begin a route for an idle Firaxis Trader
whose normal walking movement is zero. `start_zero_movement_trader_route`
sits behind a default-off bridge flag enabled only by `civvis_orders` before
`Ai::take_turn`; `advance_unit_serial`, which is the native tournament loop,
is unchanged. The new code cannot run in an `advanced_v1` tournament game,
so its historical agent and Elo protocol remain unchanged. Re-pin the source
contract to make that reviewed exception explicit.
#746 promotes the confirmed policy/envoy composite only through the public
production constructors. `AdvancedAi::legacy()` still calls `configured`
directly and cannot reach that wrapper. A release build of `e46d1b7` and a
separately targeted release build of this change produced byte-identical
`ai_eval advanced_v1 basic --pairs 10 --jobs 1 --seed 31337 --players 4
--turns 200 --deployment-comparison` reports. This is a compatibility
re-pin, not an Elo protocol change.

#757 filters only the production controller's coordinated tactical threat
score behind `battlefront_observation`; `AdvancedAi::legacy()` keeps that
gate off. Clean `1c93908` and candidate release reports from the same
10-map deployment comparison were byte-identical after Cargo's build
prelude (SHA-256
`e37ae6f3014c6f13c75ef964027e7b57f5e57e9289f0fdb36cae80f5bb863341`).
This is a compatibility re-pin, not an Elo protocol change.

#761 parallelizes only live policy-card counterfactual scoring. The pool
exists only in `AdvancedAi::fleet_parallel`; `AdvancedAi::legacy()` keeps
`work_pool` at `None`, so its ancillary pass selects the literal serial
scorer. The new `QueryMemo` is confined to an unchanged read-only policy
valuation and drops before a card is changed. Clean `cb7969d` and candidate
release builds produced byte-identical SHA-256 reports from `ai_eval
advanced_v1 basic --pairs 10 --jobs 1 --seed 31337 --players 4 --turns 200
--deployment-comparison` (20 games and 4,264 observed Advanced-v1 turns).
This is a compatibility re-pin, not an Elo protocol change.

#762 bounds that same production-only card scorer to four worker-private
snapshots even when its persistent fleet pool is wider. The `None` branch
used by `AdvancedAi::legacy()` still chooses the literal serial scorer.
Clean `0b04a59` and candidate release builds produced byte-identical
reports from the same 20-game deployment comparison (SHA-256
`932cfabf125e729a5264ce43d2fd8b05d013d3fe84939b1dcd366ff122ddc84a`).
This is a compatibility re-pin, not an Elo protocol change.

#766 bounds only the live controller's clone-heavy purchase-menu batch to
three workers. `AdvancedAi::legacy()` has no `work_pool` and continues to
select the literal serial action enumeration. Clean `8812d36` and candidate
release builds produced byte-identical reports from the same 20-game
deployment comparison (SHA-256
`932cfabf125e729a5264ce43d2fd8b05d013d3fe84939b1dcd366ff122ddc84a`).
This is a compatibility re-pin, not an Elo protocol change.

#782 repairs runaway military production and wartime science/culture
neglect only for the live controller. Every new strategic branch is gated
by `victory_planning`; `AdvancedAi::legacy()` sets that flag false. The
regression test checks the legacy yield weights and production choice as
well as the live behavior. The source contract is deliberately re-pinned;
the Elo protocol does not move.

#786 adds live Delegation/Embassy, Defensive Pact, Joint War, promise, and
demand decisions to the shared Basic and Advanced diplomacy paths. The
frozen `advanced_v1` controller invokes that shared path, so the combined
source contract intentionally moves to protocol v4 with a fresh ledger.

#801 makes compiler-equivalent `BasicAi` cleanup only: redundant clones of
`Copy` values and needless references become direct values, a periodic
modulo test becomes `is_multiple_of`, a candidate tuple gains a name, and
unused mutability goes away. It changes no choice condition, score, or
iteration/action ordering. This was checked rather than inferred: clean
`e3481e4` and candidate release builds produced byte-identical reports from
`ai_eval advanced_v1 basic --pairs 10 --jobs 1 --seed 31337 --players 4
--turns 200 --deployment-comparison` (SHA-256
`f6d9e17ee19fe298e14a573f97a896280a75a767306dca6ef0d80d2020384b2c`).
This is a compatibility re-pin, not an Elo protocol change.

#799 adds the live settlement-site intelligence and visible transit-risk
gates to the shared Advanced source. `AdvancedAi::legacy()` explicitly
keeps the historical settlement scorer and disables those gates, so the
source contract is deliberately re-pinned without moving the Elo protocol.
#802 adds a settle-scoring adjacency term gated behind
`AdvancedAi::adjacency_site_planning` — on in `promoted_policy_envoy`,
off in `configured()`, so `AdvancedAi::legacy()` never evaluates it.
Checked the same way: baseline and branch builds produced byte-identical
`ai_eval advanced_v1 basic --pairs 10 --players 4 --turns 200 --seed
31337` reports. Another compatibility re-pin over the merged sources,
not an Elo protocol change.

#808 records the planner's peace-offer decisions (`peace_offers`, a
BTreeSet written at the offer site) and exposes them on `PlanReport`,
which is observer-only by contract — nothing in play reads the field.
Checked the same way: baseline and branch builds produced byte-identical
`ai_eval advanced_v1 basic --pairs 10 --players 4 --turns 200 --seed
31337 --jobs 1` reports. Another compatibility re-pin over the merged
sources, not an Elo protocol change.

#838 bundles already-shared purchase-scoring inputs and replaces only
`Copy`/iterator idioms in the Advanced source. The control on `main` and
this branch produced byte-identical `ai_eval advanced_v1 basic --pairs 10
--players 4 --turns 200 --seed 31337 --jobs 1 --deployment-comparison`
reports. This is therefore a compatibility re-pin, not an Elo protocol
change.

#840 adds population-four settlement forecasting, bounded travel,
stalled-route recovery, and land escorts to the shared Advanced source.
Every decision path is gated by `settlement_safety`, which
`AdvancedAi::legacy()` disables. Clean `bc58acb` and candidate builds
produced identical `ai_eval advanced_v1 basic --pairs 10 --players 4
--turns 200 --seed 31337 --jobs 1 --deployment-comparison` reports:
18/20 Advanced wins, 119.2 average turns, and identical terminal tables.
#848's progress-versus-motion tracker is now merged into the same path, but
it returns through the prior code whenever `settler_commit` is disabled, as
it is in `AdvancedAi::legacy()`. This is another compatibility re-pin, not
an Elo protocol change.

The live Civ VI mirror's purchase-placement regression moves only a unit in
a `cfg(test)` fixture. The compiled AdvancedAi implementation is unchanged;
this is therefore another reviewed compatibility re-pin.

#896 keeps repeatable economic projects out of the live controller's
wartime land-force gap. The new branch is gated by `victory_planning`,
which `AdvancedAi::legacy()` disables. Clean `f114601` and candidate
release builds produced byte-identical stdout from `ai_eval advanced_v1
basic --pairs 10 --players 4 --turns 200 --seed 31337 --jobs 1
--deployment-comparison`: 16/20 Advanced-v1 wins, 125.9 average turns, and
identical terminal and strategy-transition tables. Compatibility re-pin;
the Elo protocol does not change.

#879 replaces `filter(...).next()` with `find(...)` in one `cfg(test)`
fixture and removes an unnecessary `mut` from another. Neither change is
part of a compiled controller, so Advanced-v1 behavior and the Elo protocol
remain unchanged. The source contract is deliberately re-pinned for this
reviewed test-only diff.

#927 adds escort progress accounting behind `linked_settler_progress`,
which is false for configured and legacy engine agents and enabled only by
the live `civvis_orders` bridge. Engine and Elo trajectories therefore keep
their prior behavior; this is a compatibility re-pin, not a protocol bump.

#929 retries asynchronous Firaxis governor postings behind
`live_governor_assignment_adapter`. Configured and legacy engine agents keep
it false; only `civvis_orders` enables it. Compatibility re-pin, not an Elo
protocol change.

#911's escorted-settler correction remains behind `settlement_safety`,
which `AdvancedAi::legacy()` disables. The live religious-purchase guard
added afterward is likewise default-off in `BasicAi` and enabled only by
`civvis_orders`; its focused test preserves the historical rival-faith
purchase with the flag off. A matched 10-map, 20-game deployment comparison
had identical substantive output across 3,801 observed Advanced-v1 turns.
These are compatibility re-pins, not an Elo protocol change.

#930 adds `besieged_military_floor`, which lets a city under visible siege
raise its standing-army floor against hostiles the empire has no diplomatic
state with (Barbarians are excluded from `at_major_war` by design, so every
defensive escalation in `pick_item` previously read a barbarian siege as no
threat at all). It sits behind `siege_muster`, a `BasicAi` flag that is
false in both constructors and is enabled only by the live `civvis_orders`
bridge, so configured, legacy and Elo agents keep their prior behavior —
`besieged_military_floor` returns 0.0 before reading the board when the flag
is off. Unconditional, the same change perturbed
`oracle::tests::the_modernity_grant_actually_fires`; gated, the full suite
is unchanged. A compatibility re-pin, not a protocol bump. The same flag
also gates `besieged_city_item`, which lets a city with a raiding party at
its gates build walls or a defender ahead of the ordinary build order; both
entry points return early on `!siege_muster` before reading the board.

#933 bounds the defensive-war Recovery posture behind `bounded_recovery`, a
field that is `false` in `AdvancedAi::new()` and set only by
`civvis_orders`. `recovery_is_stale` short-circuits on that flag before it
reads the plan or the clock, so `assess` returns the identical strategy for
configured, legacy and Elo agents. Headless confirmation: 24 paired seeds
with the flag on and off are byte-identical on score, cities and the
strategy census, because the sim reaches Recovery on only 8% of
strategy-turns against the live ladder's 86%. A compatibility re-pin.

#934 re-keys that same bound from the plan's age to the WAR's age
(`major_war_since`). Still behind `bounded_recovery`, still short-circuiting
on the flag before anything is read, so every configured, legacy and Elo
agent is byte-identical. Another compatibility re-pin.

#955 adds `home_defense_objective`, which lets a raider standing in our own
territory claim a unit before the offensive does. Gated behind the new
`home_defense` flag, which is `false` in BOTH `BasicAi` constructors and is
turned on only by the Civilization VI bridge — exactly the contract
`siege_muster` runs under. `home_defense_objective` short-circuits on that
flag before it reads anything, so every configured, legacy and Elo agent is
byte-identical and `the_default_controller_keeps_home_defense_off` asserts
it on a board that DOES yield an objective once enabled. A compatibility
re-pin.

#955 also adds `garrison_assignments`/`garrison_step`, which put a unit on a
threatened city's own tile. Behind the SAME `home_defense` flag, short-
circuiting on it first, so this too is a compatibility re-pin.

#962 gates faith military purchases on whether the empire can pay the GOLD
upkeep the soldier incurs. Behind the new `solvent_faith_army` flag, which is
`false` in `AdvancedAi::configured` (so `new()` and `legacy()` both have it
off) and is turned on only by the Civilization VI bridge —
`faith_military_is_affordable` returns `true` immediately on that flag, so
every configured, legacy and Elo agent buys exactly what it always did.
`the_default_controller_keeps_the_faith_army_ungated` asserts it on a board
that DOES refuse once enabled. A compatibility re-pin.

#957 prices a fogged objective city from this controller's last sighting
inside `local_strength_ratio`, behind `blind_objective_strength` — again
`false` in `AdvancedAi::new()` and set only by `civvis_orders`.
`remembered_objective_strength` returns `None` on that flag before it
touches the belief state, and the fallback is only reachable at all once
`battlefront_observation` is on. `advanced_v1` sets that to `false`, so the
legacy anchor takes the same `Some(g.city_strength(city))` arm it always
took and is byte-identical twice over. A compatibility re-pin.

#963 sizes the siege train against the target city's standing wall, behind
`siege_tracks_the_wall` — `false` in `AdvancedAi::new()` and set only by
`civvis_orders`. `siege_units_wanted` returns the shipped
`usize::from(plan.target_city.is_some())` on that flag before it reads the
board, so the legacy anchor's production value is bit-for-bit what it was.
A compatibility re-pin.
#819 routes `BasicAi::tactical_step` and the Advanced force mover through
`path_move` so a unit stepped twice in one turn cannot reverse its own
first step, behind `recorded_tactical_step` — `false` at both `BasicAi`
construction sites and set only by `civvis_orders`. Unlike the flags
above, this one guards a call that can *refuse*: `path_move` rejects a
reversal, a retread, or a minor leaving its defense area where the raw
`g.apply(Move)` would have moved. `tactical_apply_move` therefore returns
the historical raw apply on the flag before it reaches `path_move` at all,
so `advanced_v1` takes byte-for-byte the arm it always took. A
compatibility re-pin.
#1727 lets a coordinated Advance/Engage unit that has proven a multi-turn
livelock use its A* route through one recorded square. The exception still
keeps same-turn reversal and all normal movement guards, and requires
`recorded_tactical_step`, which the frozen anchor never enables. A
compatibility re-pin.

#974 adds a `Cities/Decision` journal line to `advanced_production`, which
had none. It is inside `if self.journal().wants(Decision)` and writes only
to the reasoning journal — no board state is read or changed, and the
legacy anchor's chosen item is bit-for-bit what it was. A compatibility
re-pin.

#965 promotes wide, developed, defended expansion only in the production
constructor: it enables call-local city/Builder floors, plan delegation plus
the three existing defense flags, and lets that flagged plan consume the
land-aware nine-city ceiling. Stored genomes, `configured`, and
`AdvancedAi::legacy()` retain the historical weights; the controls also keep
their three-city floor, six-city ceiling, flat delegation, and default-off
defense fields. The focused production/control contract test asserts each
side of that boundary. This is therefore a compatibility re-pin for
`advanced_v1`, not an Elo protocol change.

#976 adds `AdvancedAi::enable_live_bridge` (the eight bridge flags in one
place, so a headless arm can play the deployed agent) and three
`disable_*` methods that hold one flag off for a measurement arm. Nothing
calls either from `new()` or `legacy()`, so every configured, legacy and Elo
agent is byte-identical. A compatibility re-pin.

#958 prices research outside the victory lane, behind `research_economy`.
`advanced_v1` is `AdvancedAi::legacy()`, which goes through
`AdvancedAi::configured` and therefore has that field `false`; only
`promoted_policy_envoy` turns it on. The identity is exact rather than
sampled, and it holds in two ways at once:

- the Campus coverage bonus, the peacetime Campus-building debt and the
  policy-deck insertion are each guarded by `if self.research_economy`, so
  for the anchor they are not evaluated at all;
- the three weight terms are floors — `science.max(self.research_weight)` in
  `yield_value`, `yield_weights.science.max(..)` in the search evaluator, and
  `ys.science.max(research_tilt)` in `lane_emphasis`. For an agent without
  the flag, `refresh_research_weight` writes `0.0` and the tilt argument is
  `0.0`, and every value being floored is already non-negative (the lane
  science weights run 1.0-4.2, the evaluator's 0.5-2.8, the emphasis 0.0 or
  0.50). A floor at zero over a non-negative quantity is the identity, so
  this is provably byte-identical and not merely measured to be.

A compatibility re-pin.


#977 raises the wartime army target when the enemy outweighs us, behind
`army_target_weighs_the_enemy` — `false` in `AdvancedAi::new()` and set only
by `civvis_orders`. `wartime_army_target` returns its `shipped` argument
unchanged on that flag before it reads a single player, so every configured,
legacy and Elo agent wants exactly the army it always wanted. A
compatibility re-pin.

#1056 skips policy cards that multiply a suzerainty count of zero, behind
`suzerain_cards_need_a_suzerainty`, `false` in `AdvancedAi::new()` and set
only by `enable_live_bridge`. `strategic_policies` reorders nothing on that
flag before it counts a single city-state, so every configured, legacy and
Elo agent picks exactly the deck it always picked. A compatibility re-pin.

#981 adds `BasicAi::loyalty_emergency`, which ranks loyalty trouble by TURNS
TO FLIP rather than by level, behind the new `loyalty_rate_alarm` flag. The
flag is `false` in both `BasicAi` constructors and `loyalty_emergency`
returns the old level-only answer on it before reading any rate, so every
configured, legacy and Elo agent behaves identically. A compatibility re-pin.

#984 credits a movement tile for the attack it opens, behind
`strike_opening` — `false` in `AdvancedAi::new()` and set only by
`enable_live_bridge`. `strike_opening_value` returns 0.0 on that flag
before it reads the board, so every configured, legacy and Elo agent scores
every tile exactly as it did. A compatibility re-pin.

#990 adds four `disable_*` methods so every flag in `enable_live_bridge` has a
measurement arm. They are called only by `builtin_ai`'s `live_without_*`
factories, never in play, so every configured, legacy and Elo agent is
byte-identical. A compatibility re-pin.

#989 adds a journal line for a DECLINED attack and a diagnostic tally of the
reasons the forward model refuses one. Both are behind
`journal().wants(Detail)` or write only to a process-local census; no board
state is read and no decision changes, so every configured, legacy and Elo
agent attacks exactly what it always did. A compatibility re-pin.

#991 makes a ranged unit prefer a movement tile it can actually see the
target from, behind `ranged_needs_line_of_sight` — `false` in
`AdvancedAi::new()` and set only by `enable_live_bridge`.
`ranged_tile_is_blind` returns `false` on that flag before it reads the
board, so every configured, legacy and Elo agent scores every tile exactly
as it did. A compatibility re-pin.

#999 gives the research chooser a goal for a Campus building the empire is
already equipped for but cannot reach, behind `research_economy`. That field
is `false` in `AdvancedAi::configured`, and `unreachable_science_building_tech`
returns `None` on it before reading the board at all, so `advanced_v1` picks
the technology it always picked. A compatibility re-pin.

#1003 lets the baseline governor build an Entertainment Complex when the
host reports the city paying the Amenity band, behind
`BasicAi::amenity_districts`. That field is `false` in both `BasicAi`
constructors and is set only by `AdvancedAi::promoted_policy_envoy`; the
added block short-circuits on it before reading the board, so `advanced_v1`
ranks the same four district families in the same order. A compatibility

The siege-role branch adds `best_military_role`, `siege_is_the_missing_arm`
and a `missing_siege_arm` term on the army floor, all behind the new
`siege_role` flag. It is `false` in both `BasicAi` constructors and every
new path short-circuits on it before reading anything, so every configured,
legacy and Elo agent picks exactly what it always picked. A compatibility
re-pin.

#1011 holds a promotion until its healing would land, behind
`promote_when_wounded` — `false` in `AdvancedAi::new()` and set by nothing
on the shipped paths (it is native/eval only and deliberately absent from
`enable_live_bridge`). `promotion_heal_is_wasted` returns `false` on that
flag before it reads a unit, so every configured, legacy and Elo agent
promotes exactly when it always did. A compatibility re-pin.

#954 says why a settler was held instead of only that it was marching. The
added block is inside `if !moved && self.journal().wants(Detail)` and every
call it makes is a read: `Game::route_step` and `route_step_to_any` take
`&self`, as do `can_move`, `units_at` and `wdist`, and `think!` writes to the
reasoning journal, which is observer-only by contract. No RNG is drawn and no
board state is touched, so the anchor plays the identical game and only its
journal differs. A compatibility re-pin.
#1026 keeps the land army out of the water, behind `come_ashore` — `false`
in both `BasicAi` constructors and set only by `enable_live_bridge`. Every
one of its paths short-circuits on the flag before reading anything:
`explore_step`'s `dry_only` and `step_toward_range`'s and
`coordinated_tactical_step`'s `prefer_dry` are each `come_ashore && …`, both
`disembark_step` call sites are guarded by `if …come_ashore`, and
`peacetime_step`'s new `at_war` parameter is folded through
`at_war && self.come_ashore`, which reproduces the historical hardcoded
`false` exactly. So every configured, legacy and Elo agent explores and
moves exactly as it always did. A compatibility re-pin.

#1087 lets the baseline governor raise the housing ceiling — the Aqueduct
and the Neighborhood — behind `BasicAi::housing_districts`. That field is
`false` in both `BasicAi` constructors and is set only by
`enable_live_bridge`; the added block in `pick_item` short-circuits on it
before it reads a city, so `advanced_v1` ranks the same district families in
the same order. `Game::city_housing` is refactored onto `city_water` and
`city_housing_floor` without changing a single band, so the housing it
returns is unchanged for every caller. A compatibility re-pin.

#1095 keeps asking for a Campus in every city that can still repay one,
behind `AdvancedAi::campus_every_city` — `false` in the constructor and set
only by `enable_live_bridge`. Both of its paths short-circuit on the flag:
`balanced_core`'s exemption is `campus_every_city && family == "campus"`,
which is `false` for every legacy agent and reproduces the half-empire cliff
exactly, and the coverage term keeps `research_horizon` unless the flag is
set. So `advanced_v1` prices every district exactly as it did. A
compatibility re-pin.

#1099 puts `medina_quarter` and `insulae` in the deck when a city is short
of housing, behind `AdvancedAi::housing_cards` — `false` in the constructor
and set only by `enable_live_bridge`. The block short-circuits on the flag
before it reads a city, so every legacy and Elo agent slots exactly the cards
it always slotted. `Game::city_specialty_district_count` only widens from
private to `pub(crate)`. A compatibility re-pin.

⚠ Re-pinned twice in this PR. The first version was inert — it patched
`BasicAi::tactical_step`, which a live probe showed the deployed controller
never calls; the working change is in
`AdvancedAi::coordinated_tactical_step`. Both edits touch anchored source,
so both moved this hash.

⚠ And again for `blind_objective_units`, which is `false` in both `BasicAi`
constructors' downstream `AdvancedAi` defaults and set only by
`enable_live_bridge`. `local_strength_ratio`'s new term is
`if self.blind_objective_units { … } else { 0.0 }`, so with the flag off the
sum is arithmetically identical to before. A compatibility re-pin.

⚠ And a third time on merging `origin/main`, which had re-pinned the same
constant for the `tactical_strategy` branch documented below. Neither hash
survives a merge of the two — the anchored source is now different from
both — so the value here is the one the test computes over the merged tree.
Both gating arguments still hold independently, which is what makes the
re-pin a compatibility one rather than a ledger break.
The tactical-role branch adds class assignments, projected return-fire,
wall/support coordination, and cavalry action priority behind
`BasicAi::tactical_strategy`. Both Basic constructors leave it `false`, and
`AdvancedAi::promoted_policy_envoy` alone enables it for the production
controller, so frozen Basic, configured, legacy and `advanced_v1` entrants
retain their old branches. A compatibility re-pin.

⚠ And again for a warning fix. `science_goal_for_campus` bound a building's
name it never read; the loop now iterates the map's values. The anchor
hashes whole files, so a change that cannot alter behaviour still moves it.
That this one cannot was checked rather than argued: the same
`BTreeMap<String, BuildingSpec>` in the same key order, with the binding the
compiler proved unused removed. Seed 1002 was then played to completion on
both revisions through the same routes — turn 206, player 4, religious, all
six scores equal (Arabia 994, Aztec 592, Ethiopia 651, Georgia 1012, Khmer
706, Maya 464), and the same 254 requests to get there. A compatibility
re-pin.
⚠ And again for `relief_targets_the_siege`, which is `false` in every
`AdvancedAi` default and set only by `enable_live_bridge`. Its whole effect is
the leading component of one `min_by_key` in `domain_objective`, and with the
flag off that component is the constant `0` — so the ordering, and therefore
every objective any legacy or Elo entrant receives, is bit-for-bit what it was.
A compatibility re-pin.

⚠ And again for the pantheon price, which now reads `Game::pantheon_faith_cost()`
instead of a bare `25.0` in the `ai.rs` gate. `pantheon_faith_cost` is
`game_speed.scale(PANTHEON_FAITH_STANDARD)`, and `GameSpeed::default()` is
`Standard`, whose `cost_percent` is 100 — so at the speed every legacy and Elo
entrant plays, the expression evaluates to exactly `25.0` and the gate is
bit-for-bit what it was. Only Online, Quick, Epic and Marathon move, and those
were charging a price the game does not.
⚠ The value below is recomputed over the MERGED sources: main re-pinned this
constant for its own change while this branch was open, so neither side's
number is right after the merge — only a fresh fingerprint is.
`elo_anchor_speed_is_standard_so_the_pantheon_repin_is_free` checks the
Standard-speed claim rather than asserting it.
⚠ Re-pinned for the unified timed-war appointment. The behavior is behind
`AdvancedAi::timed_war`, initialized `false` by `configured` and enabled
only by the evaluator-only `AdvancedAi::timing_attack` constructor. Every
shared call site short-circuits on an absent `war_plan`; frozen legacy and
`advanced_v1` therefore retain the same research, spending, production,
diplomacy, movement, and upgrade decisions. Focused construction tests
additionally assert that `advanced` reports the treatment off.
⚠ Re-pinned for selective timing v2. Its additional chooser and launch
gates require both `timed_war` and `selective_timed_war`; both initialize
`false`, and only the evaluator-only `selective_timing_attack` constructor
enables them. The typed-arm test checks production `advanced`, v1, and v2
independently, while focused tests cover the selective-only branches.
⚠ Re-pinned again for ready-force v3. `rapid_timed_war` also initializes
`false`, is enabled only by the evaluator constructor, and only narrows the
already-gated chooser before a `WarPlan` exists.
⚠ And again for `settler_blocked_turns` surviving a retarget. That reset lives
AFTER `advanced_settler_step`'s `if !self.settler_commit { return moved; }`
early return, and `settler_commit` is `false` in every default constructor —
only `civvis_orders` turns it on for the live bridge. So the legacy and Elo
entrants return before the changed line is ever reached and the anchor's
behaviour is bit-for-bit what it was. A compatibility re-pin;
`elo_anchor_never_reaches_the_settler_commit_path` checks the claim.
⚠ Re-pinned for test-only seeded-map fixture hardening after Natural
Wonder silhouettes changed. Both edits are inside `#[cfg(test)]` modules;
no controller path is compiled into an Elo game.
⚠ Re-pinned for production unit-objective memory. The full objective,
danger, and retreat path is behind `BasicAi::unit_objective_memory`, which
initializes false in Basic and `AdvancedAi::legacy()` and true only in the
production Advanced constructor. The focused regression test asserts that
split and the production assignment; the frozen anchor never takes either
new movement branch.
⚠ #1162 routes the charged Toa, Legion, and Nau through shared improvement
planning. `AdvancedAi::legacy()` and `BasicAi` can now select real new
improvement actions, so this is deliberately a protocol-v6 change rather
than a compatibility re-pin; the fresh source fingerprint documents that
the new ledger starts from this exact shared controller.
⚠ 2026-08-04 prunes default-off experiments whose measured effects were
negative, inert, or inconclusive. A fixed-prefix `advanced_v1`/`basic`
comparison remains the compatibility check; this is a deliberate re-pin.
#1034 pulls the loyalty policy cards when a city is bleeding loyalty, behind
`loyalty_policy_defence` — `false` in `AdvancedAi::new()` and set only by
`enable_live_bridge`. `strategic_policies` reads the flag before it counts a
single city, so with it off the wishlist is byte-for-byte the old one and
every configured, legacy and Elo agent slots exactly the cards it always did.
A compatibility re-pin.

#1195 bounds only the live controller's global settlement-site search.
`AdvancedAi::legacy()` keeps `settlement_safety` disabled, so it returns
through the historical full-search path and the frozen `advanced_v1`
controller remains byte-identical. Compatibility re-pin; the Elo protocol
does not move.

#1204 makes action-family queries skip unrelated enumeration and removes
duplicate production-catalog work from the purchase-only projection.
`AdvancedAi::legacy()` retains the same action ordering and the BasicAI
purchase helper is outside the frozen controller's path. Clean `origin/main`
and candidate release builds produced byte-identical output from
`ai_eval advanced_v1 basic --pairs 10 --players 4 --turns 200 --seed 31337
--jobs 1 --deployment-comparison`. Compatibility re-pin; the Elo protocol
does not move.

#1206 keeps the live settlement-growth beam's at-most-four selected plots
inline instead of allocating a `Vec` for each candidate branch.
`AdvancedAi::legacy()` keeps `settlement_safety` disabled, so the changed
forecast is outside the frozen controller's path. Clean `origin/main` and
candidate release builds again produced byte-identical output from
`ai_eval advanced_v1 basic --pairs 10 --players 4 --turns 200 --seed 31337
--jobs 1 --deployment-comparison`. Compatibility re-pin; the Elo protocol
does not move.

#1209 partitions settlement-growth forecast layers at the existing beam
width before sorting the survivors. `AdvancedAi::legacy()` keeps
`settlement_safety` disabled, so the changed forecast is outside the frozen
controller's path. Clean `origin/main` and candidate release builds again
produced byte-identical output from `ai_eval advanced_v1 basic --pairs 10
--players 4 --turns 200 --seed 31337 --jobs 1 --deployment-comparison`.
Compatibility re-pin; the Elo protocol does not move.

#1217 reuses exact raw settlement-site values across the live controller's
local and global radius scans. The radius-specific penalties are still
applied at each call site, and a fixed-prefix `ai_eval advanced basic`
comparison produced byte-identical output on clean main and the candidate.
Compatibility re-pin; the Elo protocol does not move.

#1225 reuses the tile appeal computed by one `worthwhile_improvements` call
across that tile's candidate improvements. A fixed-prefix `ai_eval
advanced basic --pairs 10 --players 4 --turns 200 --seed 31337 --jobs 1
--deployment-comparison` comparison produced byte-identical output on
clean main and the candidate (SHA-256
`34c8ccea34d4bf3a8b60ae1b713f82bffbce77a5f1614f07d69db591d6287b24`).
#1227 stops the live religious buyer purchasing a Missionary into a tile that
already holds one of our religious units — the host refuses it outright with
"Too many units of the same class in this location.", 799 times across the
08-04/08-05 runs. The guard is gated on `live_religious_purchase_guard`, like
the majority-religion check beside it, so the frozen controller is untouched:
`ai_eval advanced_v1 basic --pairs 10 --players 4 --turns 200 --seed 31337
--jobs 1 --deployment-comparison` produced BYTE-IDENTICAL output from this
worktree with the change stashed and applied (same base, same build profile).
Compatibility re-pin; the Elo protocol does not move.

#1232 shares the radius-two position disk between settlement growth
forecasting and adjacency scoring inside one visible site valuation. The
legacy controller leaves the settlement-safety path disabled. A fixed-prefix
`ai_eval advanced basic --pairs 10 --players 4 --turns 200 --seed 31337
--jobs 1 --deployment-comparison` comparison produced byte-identical output
on clean main and the candidate (SHA-256
`34c8ccea34d4bf3a8b60ae1b713f82bffbce77a5f1614f07d69db591d6287b24`).
Compatibility re-pin; the Elo protocol does not move.

#1241 moves the friendly-city ownership check ahead of the static movement
predicate in `BasicAi::patrol_tile`. The predicate is unchanged; the new
order rejects the overwhelmingly common unowned map tile before asking the
traversal cache, so the frozen controller's source contract is re-pinned
after the fixed-prefix comparison below.
#1259 guards the special-improver helper at its call site. The guard repeats
the helper's existing eligibility checks, so the advanced_v1 legacy path is
unchanged; the source contract is re-pinned after the fixed-prefix
comparison above.
The Advanced parallel unit planner now primes frontier-post scans inside the
immutable batch snapshot, keyed by traversal class, so each worker reuses
the same read-only map scan without publishing it across a world mutation.
The fixed-prefix output remains byte-identical; compatibility is re-pinned.
`run_game` now also switches the narrated war ledger's per-action re-sync
off beside fog memory. The ledger is observation-only — no rule and no
built-in agent reads it, and declarations, peaces, and turn boundaries
still sync unconditionally — so the frozen controller's decisions are
unchanged and the source contract is re-pinned.
`faith_building_spending` now skips building the purchase menu whenever
the faith bank is below the reserve — the state in which the existing
filter provably rejects every candidate. Identical purchases in every
reachable state, so the frozen controller's decisions are unchanged and
the source contract is re-pinned.
`culture_focus` is removed from `BasicAi`: both constructors pinned it
`false` and nothing else ever set it, so its production blocks and the
`project_matches_focus` helper were unreachable — dead weight, not
behaviour. No reachable decision changes; the source contract is
re-pinned.
#1297 lets the strongest MET major weigh on the army target in PEACETIME,
behind `peacetime_deterrence` — `false` in `AdvancedAi::new()` and set only
by `enable_live_bridge`. `enemy_weighted_army_target` (the renamed
`wartime_army_target`; the wartime term is untouched) multiplies `shipped`
by 1.0 on that flag before it reads a single player, so every configured,
legacy and Elo agent wants exactly the army it always wanted. A
compatibility re-pin.
The `BasicAi` doc comment claiming CIVVIS "ordered an Entertainment
Complex zero times" is corrected — the census's name filter missed the
unique replacements (7 stood across 33 cities, as Hippodromes and a
Street Carnival) — and a test pins that a unique replacement belongs to
the family it replaces. A doc comment and one test; no executable path
changes, so advanced_v1 is byte-identical by construction. Compatibility
re-pin.
#1360 adds a bounded friendly-volley extension only under
`BasicAi::tactical_strategy`. `AdvancedAi::legacy()` leaves that flag false,
so its unit loop never asks for a paired friendly finisher or replaces a
reply price; this is a reviewed compatibility re-pin, not an Elo-protocol
change.
#1363 restores the joint tactical planner (`joint_tactics`, off everywhere
but the `advanced_joint_tactics` arm and the live bridge) and admits the
barbarian seat to the Advanced military step's enemy list behind
`home_defense`. `AdvancedAi::legacy()` leaves `home_defense` false and
`joint_tactics` false, so the anchor's path gains only inert fields and a
set-membership test against an empty set; the STOCK `advanced` entrant
(which ships `home_defense = true`) now answers barbarian raiders at home,
recorded here honestly. Compatibility re-pin for the anchor.
The Tactics arena adds an arena doctrine to both files, every part of it
behind `Game::is_arena()` — which is false for every world a rated game is
ever played on, because the Battlefield script is not a world and no
rating instrument accepts one. With the flag false the three touched
expressions reduce to the shipped ones by construction (`arena || x` is
`x`, `!arena && y` is `y`, and the weight pair is returned unchanged), so
the anchor's decisions are byte-identical. Reviewed compatibility re-pin,
not an Elo-protocol change.
#1386 makes production Scouts collect a tribal village they can currently
see and reach before another unseen exploration tile. The shared branch is
behind `BasicAi::tactical_strategy`: it is false for Basic and
`AdvancedAi::legacy()`, and `promoted_policy_envoy` enables it for the
production controller. The condition tests that flag before reading player
sight, reachability, or village state; the frozen path therefore proceeds
directly into its historical fog-target selection. The focused regression
asserts that split on the same staged board. A matched release
`ai_eval advanced_v1 basic --pairs 10 --players 4 --turns 200 --seed 31337
--jobs 1 --deployment-comparison` report was byte-identical to the
then-current `origin/main` (SHA-256
`1bebbaa15ee7388b3d9427c1d49726d8e29b2328113c9b9409cb60bb7ae813e0`).
Compatibility re-pin, not an Elo-protocol change.
#1384 teaches the joint planner withdrawals and handoff steps and keeps the
per-unit movers off units the plan moved without a blow
(`tactics_withdrawn`). `AdvancedAi::legacy()` leaves `joint_tactics` false,
so the plan never runs, the set stays empty, and the anchor's only new
executable is a set-membership test against an empty set — the same shape
#1363 re-pinned. Compatibility re-pin over the #1382 merge.
#1393 adds the war-conversion trio (`war_economy`, `war_reinforcement`,
`war_patience`), off by default and set only by `enable_live_bridge`.
`AdvancedAi::legacy()` leaves all three false, so its new executable is
three short-circuiting flag tests: the production routing keeps its
historical arms (`false && _` adds nothing), both fatigue sites reduce to
the shipped expression (`!false &&` is identity), and
`wartime_reinforcement_step` returns `None` on its first line. The anchor's
decisions are byte-identical by construction. Compatibility re-pin, not an
Elo-protocol change.
#1399 breaks the Tactics-arena standoff by switching two pieces of
world-preservation logic off on a battlefield: the per-tile
local-superiority brake on closing moves, and the dangerous-approach
memory whose retreat floor assumes healing that an arena does not have.
Both sit behind a `!g.is_arena()` test, and `is_arena()` is false for
every world a rated game is played on, so the anchor's decision stream on
the rated profile is identical by construction — the same shape as the
flag re-pins above, with the map script as the flag. Compatibility
re-pin, not an Elo-protocol change.
The recon-replacement arm adds one disjunct to `pick_item`'s military-floor
condition and one new chooser, behind `BasicAi::recon_replacement`. Both
constructors leave the flag false and only `enable_live_bridge` sets it, so
under the anchor `recon_is_the_missing_arm` returns on its first line, the
added disjunct is a constant `false` that cannot change the `||`, and
`best_recon` is never reached. The anchor's build order is byte-identical by
construction. Compatibility re-pin, not an Elo-protocol change.
#1401 discounts a motionless Settler from the expansion gate's in-flight
test, so one stuck settler stops costing every future one. It sits behind
`BasicAi::settler_strand_discount`, which `AdvancedAi::enable_live_bridge`
sets and nothing else does — `BasicAi::new` and `with_weights` both leave
it false, and both new tests assert the off path is unchanged, so the
anchor's decision stream is identical by construction. Compatibility
re-pin, not an Elo-protocol change.
#1402 counts mirrored `UNIT_SPY` units as espionage agents in the spy
capacity test. A native CIVVIS Spy is a `Game::spies` entry and never a
unit — the production arm returns before `place_new_unit` — so the unit
census contributes 0 to `spy_agents` in every native game and the anchor
sees the same number it always did. Identical by construction, on a rated
profile and off it. Compatibility re-pin, not an Elo-protocol change.
#1404 adds the missing `disable_stranded_settler_discount` counterpart so
the treatment can be held off for a controlled arm. It only writes `false`
into a field the anchor already reads as `false`. Compatibility re-pin, not
an Elo-protocol change.
The siege-commitment term adds one summand to `campaign_city_value`, behind
`AdvancedAi::siege_commitment`. Both constructors leave the flag false and
only `enable_live_bridge` sets it, so under the anchor the `&&` chain
short-circuits on its first test, the term is `0.0`, and the returned score
is the shipped expression minus zero — the anchor's campaign ordering is
byte-identical by construction. Compatibility re-pin, not an Elo-protocol
change.
The wonder-ring settle credit (#1378) adds one term to
`settle_value_visible`, behind `BasicAi::wonder_ring_settle_value`. Both
constructors leave the flag false and only `enable_live_bridge` sets it,
so under the anchor `natural_wonder_ring_value` returns 0.0 on its first
line and the added `value += 0.0` cannot move any site score — and the
anchor reaches `settle_value_visible` only through constructors that keep
`settlement_safety` true, which `legacy()` does not. The anchor's settle
ordering is byte-identical by construction. Compatibility re-pin, not an
Elo-protocol change.
#1401 discounts a motionless Settler from the expansion gate's in-flight
test, so one stuck settler stops costing every future one. It sits behind
`BasicAi::settler_strand_discount`, which `AdvancedAi::enable_live_bridge`
sets and nothing else does — `BasicAi::new` and `with_weights` both leave
it false, and both new tests assert the off path is unchanged, so the
anchor's decision stream is identical by construction. Compatibility
re-pin, not an Elo-protocol change.
#1402 counts mirrored `UNIT_SPY` units as espionage agents in the spy
capacity test. A native CIVVIS Spy is a `Game::spies` entry and never a
unit — the production arm returns before `place_new_unit` — so the unit
census contributes 0 to `spy_agents` in every native game and the anchor
sees the same number it always did. Identical by construction, on a rated
profile and off it. Compatibility re-pin, not an Elo-protocol change.
#1404 adds the missing `disable_stranded_settler_discount` counterpart so
the treatment can be held off for a controlled arm. It only writes `false`
into a field the anchor already reads as `false`. Compatibility re-pin, not
an Elo-protocol change.
#1405 gives the baseline governor's building sort a housing term, behind
`BasicAi::housing_buildings`. The field is `false` in both `BasicAi`
constructors and set only by `enable_live_bridge`, and `housing_lift`
returns 0.0 whenever it is off, so the comparator is the identity it always
was on the anchor. Compatibility re-pin, not an Elo-protocol change.

Merging `origin/main` into this branch brings both sides' live-bridge
treatments into one `BasicAi`/`AdvancedAi`. Every one of them is off in both
constructors and set only by `enable_live_bridge`, so the anchor's decision
stream is unchanged by the union. Compatibility re-pin, not an Elo-protocol
change.
The capture-the-flag objective gives both controllers one new march: land
columns aim at the enemy's flag, via `Game::arena_enemy_flag`. It returns
`None` unless the battle was set up with flags — a shape that exists only
on a Tactics arena that asked for it, and on no world any rated game has
ever been played on — so both guards reduce to a `None` test and the
anchor's decision stream is identical by construction. The same shape as
the #1399 re-pin, with the objective as the flag. Re-pinned when the
objective became a flag per side taken from the enemy, rather than one
neutral flag raced for; the guard's shape did not change, only what it
returns on the arena that has flags at all. Pinned over the merge with
main's own re-pins, every one off in both constructors as their entries
above record. Compatibility re-pin, not an Elo-protocol change.
The garrison-walls arm adds one guarded branch to `pick_item` and its
chooser, behind `BasicAi::garrison_walls`. Both constructors leave the flag
false and only `enable_live_bridge` sets it, so under the anchor
`garrison_walls_item` returns `None` on its first line and the branch can
never take the build. The anchor's build order is byte-identical by
construction. Compatibility re-pin, not an Elo-protocol change.
⚠ **The war-eve liquidation is NOT a free re-pin.** Every entry above ends
with a flag both constructors leave false; this one has no flag at all.
`BasicAi::war_eve_liquidation` runs from the shared `diplomacy` pass and
from `AdvancedAi`'s ordinary declaration, so the `advanced_v1` anchor really
does sell its cancellable promises before it declares, and its Gold, army,
and the victim's treasury all move. `ELO_PROTOCOL_VERSION` is bumped to 7
with this pin; see its own note for what stops comparing.
The settlement atlas reuses static site terms only while an active
battlefront frame and the live settlement-safety controller are present.
`AdvancedAi::legacy()` disables both `battlefront_observation` and
`settlement_safety`, so it stays on the historical uncached settlement
path. The production `advanced` controller does use the atlas, but the
frozen `advanced_v1` anchor cannot observe it. Compatibility re-pin, not
an additional Elo-protocol change.
The disposable speculative branch likewise changes only hypothetical
worlds: the fixed `advanced_v1`/`basic` prefix (`ai_eval advanced_v1 basic
--pairs 10 --players 4 --turns 200 --seed 31337 --jobs 1
--deployment-comparison`) remains byte-identical. Its source contract is
re-pinned below; the Elo protocol does not move.
The Holy Site figure moved onto `Weights::advanced()`, which only
`AdvancedAi::new()` reads. `AdvancedAi::legacy()` builds from
`BasicAi::new()` and therefore from `Weights::default()`, which still pays
`d_holy` 2.0 — the anchor keeps the exact weights it always had, and
`holy_lane_parity` is a flag both constructors leave false. Compatibility
re-pin, not an Elo-protocol change.
The district-weight guard and the roster-composite notes are a test and
doc comments in the hashed sources; no constructor moved and
`AdvancedAi::legacy()` is untouched. Compatibility re-pin.
`diplomatic_opening` is a flag both constructors leave false and
`diplomatic_opening_score` returns 0 without it, so the anchor never
reaches the new lane term. Compatibility re-pin.
`AdvancedAi::new()` is back on `Weights::default()`, which is the
weights `AdvancedAi::legacy()` always used, so the anchor is where it
has always been. Compatibility re-pin.
Doc comments only in the hashed sources: two of them claimed native
games leave `bounded_recovery` disabled when `promoted_policy_envoy`
enables it. No constructor moved and `legacy()` is untouched.
Compatibility re-pin.
A test doc comment only: the evidence ledger for what
`promoted_policy_envoy` enables. No constructor moved and
`legacy()` is untouched. Compatibility re-pin.
The production city-target floor was removed from
`promoted_policy_envoy`. `AdvancedAi::legacy()` builds through
`configured`, never that constructor, and its floor was and remains
3 — pinned by the same test that caught this. Compatibility re-pin.
Three new `disable_*` withholds so every production flag can be
priced. They are evaluator entry points that no constructor calls;
`AdvancedAi::legacy()` never had these flags on. Compatibility
re-pin.
`enable_engine_repairs` and its war/economy halves, so the live-bridge
repair bundle can be priced natively. They are evaluator entry points
reached only by the three `advanced_synergy*` arms in `builtin_ai`;
no constructor calls them, `AdvancedAi::legacy()` builds through
`configured` and never had one of these flags on, and the addition is
purely additive — 115 lines, no deletions. Compatibility re-pin,
asserted rather than asserted-by-comment in
`the_repair_bundle_cannot_reach_the_frozen_anchor`.
Seven production category genes, and `production_value` multiplied by the
one that matches each candidate. Every gene defaults to 1.0 and the
multiply is applied only to a positive score, so a default genome — which
is what `AdvancedAi::legacy()` and `BasicAi::new()` both carry — ranks
builds bit-identically.

⚠ This re-pin is **measured, not argued**. The list above contains one
justified by a comment that was wrong, so this one was checked against the
tree it claims to preserve: `ai_eval advanced advanced_v1
--deployment-comparison --players 4 --pairs 12 --turns 150 --seed
91000000` was run on a build of `a2c8c7f` and on this branch, and the two
outputs are byte-identical across 24 games and 5,712 bytes of diagnostics —
including `advanced_v1`'s own per-seat cities, score, military and victory
types. Compatibility re-pin.
Two further `disable_*` withholds for base-constructor defaults
(`settlement_safety`, `battlefront_observation`). Evaluator entry points no
constructor calls; `legacy()` already turns both off. Compatibility re-pin
recomputed over the merged tree — neither side's value applies.
A test only: `the_withholdable_defaults_are_off_on_the_anchor_and_on_in_production`,
which asserts the claim the re-pins above made in prose — that no
withhold arm for a production default can reach `AdvancedAi::legacy()`.
Compatibility re-pin, and the last one on this branch that needs the
argument, because the assertion now carries it.
`settler_founds_when_stalled` and its `founds_where_it_stands`
branch. The flag defaults false in the struct init both `legacy()`
and `new()` build from, and the branch returns immediately without
it — asserted, not argued, in
`the_repair_bundle_cannot_reach_the_frozen_anchor`, which this
change extends. Compatibility re-pin.
`fortify_idle_units` and the `hold_stood_down_unit` branch that reads
it. Evaluator-only: the flag defaults false in the `BasicAi` init
both `legacy()` and `new()` build from, and the branch keeps its
original stand-down condition without it — asserted in
`the_repair_bundle_cannot_reach_the_frozen_anchor`, which this
change extends. Compatibility re-pin.
⚠ **First city-state discovery is NOT a free re-pin.** The production
Scout's high-information frontier chooser is guarded by `tactical_strategy`,
which `AdvancedAi::legacy()` leaves off, but the corresponding first-contact
Envoy is a `Game` rule. Any controller can earn it by seeing a city-state,
so its influence thresholds and downstream choices differ in a native game.
`ELO_PROTOCOL_VERSION` is bumped to 8; the source contract is re-pinned for
the separately reviewed, legacy-gated Scout source edit.
`with_legacy_policy_deck` plus two comment corrections. The new
constructor is an evaluator entry point no other constructor calls,
and `AdvancedAi::legacy()` never routed through `production_weights`
so its deck was and remains `Legacy` — pinned by
`the_policy_deck_is_live_in_production_and_legacy_on_the_anchor`.
Compatibility re-pin.
`production_builder_floor` and the `delegated_cities` branch reading
it. The whole block is already behind `if !self.plan_city_target`,
which `AdvancedAi::legacy()` leaves false, so the anchor never
reaches it — and the flag defaults true so production is unchanged.
Compatibility re-pin.
`production_settler_deadline` and its `delegated_cities` branch, the
last production-only override to get a withhold. The whole block is
behind `if !self.plan_city_target`, which `AdvancedAi::legacy()`
leaves false, and the flag defaults true so production is unchanged.
Compatibility re-pin.
#1522 gates the Conquest wartime economy on a concrete objective:
`offensive_conquest` (a target city, a threatened city, or an active
major war) now decides the 2x-cities military target, the production
ceiling buffer, and the +160/+120 Conquest production bonuses; an
objective-less Conquest plan keeps the ordinary garrison. Measured on
the fixed prefix — `ai_eval advanced_v1 basic --pairs 10 --jobs 1
--seed 31337 --players 4 --turns 200 --deployment-comparison`, ci
profile, this branch against `main` at `5df102c4` — the two reports
are **byte-identical**: 85.0% paired-map score, 7 sweeps / 3 neutral,
17/40 vs 3/40 seat wins, every metric equal across 20 games averaging
131.9 turns, with conquest plans live on 14.1% of anchored all-game
seat-turns — so wherever the anchor's planner went Conquest, the gate
resolved the same wartime package as before. Compatibility re-pin;
the Elo protocol does not move.
The 2026-08-14 war-half removal: `promoted_policy_envoy` stops setting
`siege_muster`, `home_defense`, `tactical_strategy` and
`unit_objective_memory`, plus the alias declarations and doc updates
that ride with it. `AdvancedAi::legacy()` never routed through
`promoted_policy_envoy` and `BasicAi::new()` constructs all four flags
false, so the anchor's behaviour is unchanged; the four flags are now
false in production too and set only by `enable_live_bridge` (two of
them, as the `siege-muster`/`home-defense` treatments) and the
`advanced_war_half` re-addition arm. Compatibility re-pin; the Elo
protocol does not move.
Live strategic targeting now excludes unintroduced mirror seats behind
`battlefront_observation`. `AdvancedAi::legacy()` holds that flag false, so
both new predicates short-circuit to their historical forms; the focused
regression asserts that boundary. Compatibility re-pin; the Elo protocol
does not move.
The same live-only observation gate keeps a stale major-war defense from
becoming a counter-campaign at less than half the rival's power. The
frozen anchor's false gate preserves its historical denial path, asserted
in the regression. Compatibility re-pin; the Elo protocol does not move.
The live-only peacetime-deterrence gate now converts its raised defender
target into city queues before adaptive Science can refill them with
projects. `AdvancedAi::legacy()` leaves that gate false; the regression
asserts both the frozen project and the live defender. Compatibility re-pin;
the Elo protocol does not move.
The peaceful city-plan handoff is likewise unreachable to the frozen
anchor: its call site requires `victory_planning`, and its own gate is
`plan_city_target`, both false in `AdvancedAi::legacy()`. The regression
holds the anchor's research grant while the live plan replaces it with one
Settler. Compatibility re-pin; the Elo protocol does not move.
The named live-Great-Person gate is a host-only fact in
`Player::live_great_person_offer_blockers` and
`Player::live_great_person_offers`. `Game::new` and old saves leave the
latter `None`, making `great_person_class_offered_now` accept the native
roster; only `mirror.rs` writes Firaxis's current offer set. The assertion
below locks that boundary, so the source-contract re-pin does not silently
alter headless `advanced_v1` tournament rows. Compatibility re-pin; the Elo
protocol does not move.
The severe-Amenity project handoff is false for `AdvancedAi::legacy()` and
becomes live only through `enable_live_bridge` (or an explicit engine-repair
evaluation arm). The frozen `advanced_v1` controller retains its project
queues, so this is a compatibility re-pin rather than an Elo protocol move.
The related Liberalism relief uses that same false-by-default gate before it
reads a city Amenity or policy deck: only a live controller with two
developed, host-observed deficit cities can trade Aesthetics for the
immediately paying card. `AdvancedAi::legacy()` cannot enter the branch, so
this is also a compatibility re-pin rather than an Elo protocol move.
The opening Scout, six-city fog floor, civilian policy timing, government
prerequisite, major-war zero-damage siege handoff, stalled-Settler founding,
and first-Campus Writing handoff changes are all behind live-bridge treatment
flags. `first_campus_tech` short-circuits on `campus_every_city` before it
reads the board, and `AdvancedAi::legacy()` leaves that flag false; the
focused ablation tests lock the boundary. Compatibility re-pin; the Elo
protocol does not move.
Physical Great People that have no host-valid activation plot now add
mirror-only production and research needs. An unfinished host activation
district is also a map foundation, which reserves that family before a
second Spaceport can be ordered. `Game::new` leaves the need list empty, old
saves default it empty, and only `mirror.rs` populates it from a Firaxis unit
export. The assertion below locks that boundary, so the frozen headless
anchor cannot enter any of the new planning branches. Compatibility re-pin;
the Elo protocol does not move.
A named live Great Engineer can ask for a wonder only while the host has not
already refused a wonder in that city. This circuit breaker reads the same
mirror-only activation need and host-refusal map, both empty in ordinary and
frozen games; other cities remain eligible. Compatibility re-pin; the Elo
protocol does not move.
The wartime maintenance-card handoff requires `war_economy`, a zero
treasury, and an active major war. `AdvancedAi::legacy()` leaves
`war_economy` false, so it cannot enter the new policy branch. Compatibility
re-pin; the Elo protocol does not move.
The live war-production solvency handoff is gated by that same
`war_economy` flag. `AdvancedAi::legacy()` leaves it false, so its recovery
chooser and every production queue remain unchanged. Compatibility re-pin;
the Elo protocol does not move.
The local-defense handoff is likewise live-only: `garrison_under_fire`
changes the emergency chooser from a generic military pick to a
melee-capable land defender, lets the queue release replace a siege piece,
lets it start a defender after clearing a host-owned queue, and spends Gold
on that immediate defense before upgrades, patronage, or the ordinary
purchaser can choose a Builder or preserve its strategic reserve.
`AdvancedAi::legacy()` also leaves `amenity_project_preemption` false, so
it never reads the host-calibrated Amenity ledger or reserves an idle Arena
queue. The stricter broad-wartime reservation uses that same gate before it
can inspect an idle or repeatable queue; every frozen constructor returns
before reading a city. Compatibility re-pin; the Elo protocol does not
move.
A fresh direct declaration likewise observes the timed-war endgame reserve
only when `endgame_war_runway` is enabled through the live bridge. The
frozen anchor leaves that flag false, retaining its historical late-war
behavior. Compatibility re-pin; the Elo protocol does not move.
A home barbarian now lets only unclaimed live-bridge units retain their
pre-war campaign staging after the bounded garrison/defense responders get
first claim. `AdvancedAi::legacy()` leaves `home_defense` false, so it
never inserts the barbarian seat into this path. The fixed 10-pair
`advanced_v1`/`basic` seed prefix (31337 through 31346) matched the prior
17/20 wins, 131.9 average turns, score, and per-seat metrics exactly.
Compatibility re-pin; the Elo protocol does not move.
The live wonder race is likewise gated by `live_wonder_race`, which only
`enable_live_bridge` sets: `AdvancedAi::legacy()` and every rated arm keep
the `Item::Wonder` refusal exactly as it was, so no headless anchor can enter
the new valuation branch. Compatibility re-pin; the Elo protocol does not
move.
The same live-only wonder race now closes during the empire-wide `Recovery`
posture, even if the individual building city is not yet threatened. The
frozen anchor leaves `live_wonder_race` false and cannot enter either
branch. Compatibility re-pin; the Elo protocol does not move.
A settler standing on a cached target that `can_found_city` now refuses
retires that target with the bounded avoidance the stall counter uses — behind
`settler_commit`, which `AdvancedAi::legacy()` leaves off
(`elo_anchor_never_reaches_the_settler_commit_path`); the re-validation of a
cached target also refuses `blocked_city_sites`, a set that is empty in every
ordinary and frozen game. Compatibility re-pin; the Elo protocol does not
move.
A new Settler target is forecast through the engine's Loyalty model only
while `loyalty_rate_alarm` is on. Both default constructors and the frozen
anchor leave that treatment flag false; the live bridge enables it with the
live Loyalty emergency handling. If every inspected target is immediately
doomed, the live controller holds rather than falling through to the
unaware baseline picker. Compatibility re-pin; the Elo protocol does not
move.
A missing siege/recon arm now owns a city queue only when that city can
actually build the requested role. Both `siege_role` and
`recon_replacement` remain disabled by `AdvancedAi::legacy()`, so the
frozen anchor retains its prior production path. Compatibility re-pin; the
Elo protocol does not move.
The second settler pipeline slot is behind `parallel_settlers`, which only
the Civilization VI bridge sets (`AdvancedAi::enable_parallel_settlers`); every
native constructor and `AdvancedAi::legacy()` keep the one-at-a-time gate in
both settler routes (asserted). Compatibility re-pin; the Elo protocol does not
move.
`war_patience` is now bounded by `WAR_PATIENCE_LIMIT_TURNS`; the flag is set
only by the live bridge and the native repair bundle, never by
`AdvancedAi::legacy()`, so the anchor's peace rules are unchanged.
Compatibility re-pin; the Elo protocol does not move.
The threat-aware guard wait lives inside `stacked_escort_pace`, behind
`stacked_escort`, which only the live bridge and the native repair bundle set;
`AdvancedAi::legacy()` never reaches it. Compatibility re-pin; the Elo
protocol does not move.
Naval units now count in `settlement_tile_risk` on coastal tiles, and a
threatened settler retreats before any hold; both live under
`settlement_safety`/`stacked_escort`, which `AdvancedAi::legacy()` leaves off.
Compatibility re-pin; the Elo protocol does not move.
The stalemate posture is behind `war_patience`, which `AdvancedAi::legacy()`
never sets; the anchor's grand-strategy selection is unchanged (asserted).
Compatibility re-pin; the Elo protocol does not move.
The generic Wonder fallback reads mirror-only `blocked_wonders`, which
ordinary/headless games never populate. Compatibility re-pin; the Elo
protocol does not move.
Live war patience now recognizes only an observed foreign city changing
hands, so a fresh settlement cannot prolong a stale war; the frozen anchor
never enables `war_patience`. Compatibility re-pin; the Elo protocol does
not move.
The hosted-amenity and regional-reach pricing is behind
`amenity_district_path`, which only the live bridge and the native repair
bundle set; `AdvancedAi::new()` and `AdvancedAi::legacy()` price the
Entertainment Complex exactly as before (asserted). Compatibility re-pin;
the Elo protocol does not move.
A live wonder race now rejects a data-marked religion-founding site after
its civilization has already founded a religion. `live_wonder_race` remains
false for the frozen anchor, so its historical wonder choices cannot enter
the new guard. Compatibility re-pin; the Elo protocol does not move.
The Prophet deferral is behind `expansion_before_prophet`, which only the
live bridge sets (Firaxis-only); `AdvancedAi::new()` and `legacy()` enter
the Prophet race with two cities exactly as before (asserted).
A battlefront-observing controller now requires a legal, known enemy city
before a Conquest denial may replace a stalled war's economic plan; raw
leader pressure remains available to Congress and in-lane counters, while
`advanced_v1` retains its historical all-information path (asserted).
The wonder lanes are behind `live_wonder_race`, which only the live bridge
sets; `AdvancedAi::new()` and `legacy()` refuse wonders exactly as before
(asserted).
Compatibility re-pin; the Elo protocol does not move.
(asserted). Compatibility re-pin; the Elo protocol does not move.
The host Settler population floor is behind `BasicAi::host_settler_pop`,
set only by the Civilization VI bridge; every native constructor and
`AdvancedAi::legacy()` keep the genome's `settler_min_pop` (asserted).
Compatibility re-pin; the Elo protocol does not move.
The elective-war stand-down is behind `no_elective_war`, which only the
live bridge sets (Firaxis-only); `AdvancedAi::new()` and `legacy()` take
the "strong enough" branch exactly as before (asserted). Compatibility
re-pin; the Elo protocol does not move.
The war-patience reference is read only under `war_patience`, which the
frozen anchor never sets. Compatibility re-pin; the Elo protocol does not
move.
A catastrophic multi-front Recovery peace proposal is also behind that
same live-only `war_patience` gate: with it false, the anchor keeps
protecting its active campaign target exactly as before. Compatibility
re-pin; the Elo protocol does not move.
The wonder-race scale is read only under `live_wonder_race`, which the
frozen anchor never sets. Compatibility re-pin; the Elo protocol does not
move.
The wall-tech research goal is behind `garrison_walls`, the live walls
doctrine, which the frozen anchor never sets (asserted). Compatibility
re-pin; the Elo protocol does not move.
A stalled Settler's known-hostile-frontier rejection is read only under the
live `loyalty_rate_alarm`; the frozen anchor cannot enter the guard, so its
historical fallback remains intact (asserted). Compatibility re-pin; the
Elo protocol does not move.
A cached settlement target's arrival forecast reads the same live-only
`loyalty_rate_alarm`; normal and frozen controllers retain their historical
cached-target founding behavior (asserted). Compatibility re-pin; the Elo
protocol does not move.
The exploration dead-target memory is behind `BasicAi::explore_dead_targets`,
set only by the Civilization VI bridge; native constructors and
`AdvancedAi::legacy()` keep the plain goal (asserted). Compatibility re-pin;
the Elo protocol does not move.
The foreign-border settle penalty is behind `settlement_safety`, which
`AdvancedAi::legacy()` leaves off (asserted). Compatibility re-pin; the Elo
protocol does not move.
The Amenity-repair band gate sits inside `amenity_districts`, which every
native constructor and the frozen anchor leave off. Compatibility re-pin;
the Elo protocol does not move.
The every-lane governor routing is behind `governor_every_lane`, which only
the live bridge and the native repair bundle set; `AdvancedAi::new()` and
`legacy()` keep the historical routing (asserted). Compatibility re-pin; the
Elo protocol does not move.
A plan-confirmed pre-damage barbarian siege reuses the live-only
`garrison_under_fire` gate; the frozen anchor never enables it and therefore
keeps its historical queue commitments (asserted). Compatibility re-pin; the
Elo protocol does not move.
The settler retreat limit lives inside the retreat step, behind
`stacked_escort`/`settlement_safety`, which `AdvancedAi::legacy()` leaves
off; carrying retired sites across rebuilds touches only unit-keyed memory.
Compatibility re-pin; the Elo protocol does not move.
The pre-declaration maintenance reserve is guarded by the live-only
`war_economy` flag, which the frozen anchor never enables. Its Conquest
portfolio therefore keeps the historical order until the live bridge opts
into the named-campaign recovery guard (asserted). Compatibility re-pin; the
Elo protocol does not move.
The value below is recomputed after both live-only changes are combined.
The garrisoned-city raid gate is behind `garrison_under_fire`, the live
doctrine that owns the besieged-city path; frozen controllers keep the raid
test as it was (asserted). Compatibility re-pin; the Elo protocol does not
move.
The adjacent-guard march is behind `stacked_escort`/`settlement_safety`,
which `AdvancedAi::legacy()` leaves off. Compatibility re-pin; the Elo
protocol does not move.
The fog-read city ceiling is behind `fog_land_capacity` under
`wide_map_capacity`, both live-only and off for `AdvancedAi::legacy()`
(asserted); a native board carries no unknown terrain, so the estimate
equals the count there. Compatibility re-pin; the Elo protocol does not
move.
The recon flight step is behind `recon_flight`, off for
`AdvancedAi::legacy()` (asserted); the frozen anchor's scouts explore
exactly as before. Compatibility re-pin; the Elo protocol does not move.
The embarked-settler sea link is skipped only under `stacked_escort`,
which `AdvancedAi::legacy()` leaves off (asserted); the frozen anchor
still links a ship to a settler at sea. Compatibility re-pin; the Elo
protocol does not move.
The turn-limit horizon on the space race and the nuclear lane is behind
`score_horizon`, off for `AdvancedAi::legacy()` (asserted); the frozen
anchor races and arms exactly as before. Compatibility re-pin; the Elo
protocol does not move.
The sea's recon arm — the one-ship purchase and the naval explorer — is
behind `naval_recon`, off for `AdvancedAi::legacy()` (asserted); the
frozen anchor's ships and production are unchanged. Its viable-waterway
and lake-bound-hull refinements remain behind that same gate. Compatibility
re-pin; the Elo protocol does not move.
The in-lane answer to a Science or score leader is behind
`counter_in_lane`, which the live bridge now enables and
`AdvancedAi::legacy()` leaves off (asserted); the frozen anchor still
declares. Compatibility re-pin; the Elo protocol does not move.
The era-paced city cadence is behind `era_paced_expansion`, off for
`AdvancedAi::legacy()` (asserted); the frozen anchor still adds a city
per ninety standard turns. Compatibility re-pin; the Elo protocol does
not move.
The tally price of culture is behind `tally_culture`, off for
`AdvancedAi::legacy()` (asserted); the frozen anchor's lanes keep their
bred yield weights and district table. Compatibility re-pin; the Elo
protocol does not move.
The frontier-loyalty settle rule is behind `frontier_loyalty`, off for
`AdvancedAi::legacy()` (asserted); the frozen anchor's settle forecast is
unchanged. Compatibility re-pin; the Elo protocol does not move.
The banked envoy and its final-tier, secure-suzerain marginal-return cap
are behind `bank_envoys`, and the committed outward exploration goal
behind `BasicAi::explore_commit`, all set only by the Civilization VI
bridge and off for `AdvancedAi::new()` and `AdvancedAi::legacy()`
(asserted); the frozen anchor spends every envoy and re-derives its
scout's goal each turn as before. Compatibility re-pin; the Elo protocol
does not move.
The settler-target hysteresis is behind `settler_target_hysteresis`, off
for `AdvancedAi::legacy()` (asserted); the frozen anchor's settler
re-picks exactly as before. Compatibility re-pin; the Elo protocol does
not move.
The tally price of a Great Person is behind `tally_great_people`, off for
`AdvancedAi::legacy()` (asserted); the frozen anchor's patronage keeps its
closeness limit. Compatibility re-pin; the Elo protocol does not move.
The frontier-loyalty rule is now a distance test (own city within nine
tiles), still behind `frontier_loyalty` and off for `AdvancedAi::legacy()`
(asserted). Compatibility re-pin; the Elo protocol does not move.
The barbarian-scout exemption in the settlement risk model is behind
`barbarian_scouts_are_scouts`, off for `AdvancedAi::legacy()` (asserted);
the frozen anchor prices every hostile as before. Compatibility re-pin;
the Elo protocol does not move.
The nine-tile camp reach is behind `BasicAi::camp_reach`, off for
`AdvancedAi::legacy()` (asserted); the frozen anchor's home guard keeps
the six-tile radius for camps and raiders alike. Compatibility re-pin;
the Elo protocol does not move.
The frontier-loyalty reach moves from nine to seven tiles, still behind
`frontier_loyalty` and off for `AdvancedAi::legacy()` (asserted).
Compatibility re-pin; the Elo protocol does not move.
The strategic governor's Expansion routing is behind `governor_every_lane`,
off for `AdvancedAi::legacy()` (asserted); the frozen anchor's baseline
still governs its Expansion lane. Compatibility re-pin; the Elo protocol
does not move.
The settler stack discipline (settlers decide before the engagement,
capture priced as capture, only a guard on the tile counts, bound guards
kept out of the joint plan) is behind `settler_stack_discipline`, and the
peacetime camp party (the whole field army answers home threats, a camp in
reach outranks the countryside, the party sized to the camp's defender)
behind `BasicAi::camp_party`; both off for `AdvancedAi::legacy()`
(asserted). Compatibility re-pin; the Elo protocol does not move.
`recon_is_the_missing_arm` counts a recon unit already in a city queue as
the arm being rebuilt (still behind `recon_replacement`, off for
`AdvancedAi::legacy()`), and `BasicAi::skip_opening_book` lets a decider
restarted mid-game leave the four-build book behind it — the frozen
anchor's opening is unchanged. Compatibility re-pin; the Elo protocol does
not move.
The live envoy bank gates both the plan-aware scorer and the later
`BasicAi` fallback, while `AdvancedAi::legacy()` keeps both historical
paths enabled. Compatibility re-pin; the Elo protocol does not move.
A looped reconnaissance target is retired only behind
`explore_dead_targets`, which the Firaxis order bridge explicitly enables;
`AdvancedAi::legacy()` keeps that flag off. Compatibility re-pin; the Elo
protocol does not move.
The idle Entertainment Complex reservation is behind
`amenity_project_preemption`, which both `AdvancedAi::legacy()` and the
stock constructor keep off (asserted in
`the_repair_bundle_cannot_reach_the_frozen_anchor`). Compatibility re-pin;
the Elo protocol does not move.
A repeatable district project waits behind the Library, University,
Research Lab or Workshop its city can already build, behind
`buildings_before_projects`, off for `AdvancedAi::legacy()` (asserted).
Compatibility re-pin; the Elo protocol does not move.
The live recon arm keeps a second Scout only after city two, still behind
`recon_replacement`, which `AdvancedAi::legacy()` leaves off. Its missing-arm
predicate therefore returns on the same first-line flag check in every
frozen game; the anchor's production decisions remain byte-identical.
Compatibility re-pin; the Elo protocol does not move.
A second already-built sea hull may explore only behind `naval_recon`, which
`AdvancedAi::legacy()` leaves off. The frozen anchor still gets an empty
explorer set before inspecting units, so its movement decisions are
byte-identical. Compatibility re-pin; the Elo protocol does not move.
The recon-flight loop escape is reached only from `recon_flight`; that
live-only flag is false in `AdvancedAi::legacy()`, so a frozen Scout keeps
its historical flight and exploration behavior. Compatibility re-pin; the
Elo protocol does not move.
The hostile-Suzerain peace path is reached only through `bank_envoys`,
which the Firaxis order bridge enables after profitable Envoy placements
have already run. `AdvancedAi::legacy()` keeps that gate false, so its
diplomacy remains historical. Compatibility re-pin; the Elo protocol does
not move.
The wartime second naval eye and its idle-city reservation are both reached
only through `naval_recon`, which `AdvancedAi::legacy()` leaves false.
Compatibility re-pin; the Elo protocol does not move.
The bounded Envoy liquidity reserve is reached only through `bank_envoys`,
false in `AdvancedAi::legacy()`. Compatibility re-pin; the Elo protocol
does not move.
A campaign-target Suzerain cannot make the peace needed for an Envoy
reclaim, so it no longer inflates that live-only liquidity reserve.
Compatibility re-pin; the Elo protocol does not move.
A major-war campaign now keeps its already chosen enemy city until capture,
a target change, or an emergency. That condition is inside
`siege_commitment`, which `AdvancedAi::legacy()` leaves false; the frozen
anchor therefore continues to refresh the city ranking as before.
Compatibility re-pin; the Elo protocol does not move.
The developed-city-state contact sweep's third Scout stays behind
`recon_replacement`, false in `AdvancedAi::legacy()`. Compatibility re-pin;
the Elo protocol does not move.
Patronage skips both a Great Person class the mirrored host reports
exhausted (`live_great_person_exhausted`, read through
`great_person_class_earnable`) and one absent from its current
`live_great_person_offers` screen; native boards carry neither list and are
unchanged. Compatibility re-pin; the Elo protocol does not move.

The 2026-08-17 measured-null production cleanup changes the shared source
file but leaves `AdvancedAi::legacy()` gated away from both retired arms;
compatibility re-pin, not a new rating protocol.

---

## v13 (2026-08-18) — WITHDRAWN, and v14 puts the v12 ruleset back

v13 argued that a rules correction is meant to reach every seat, so moving the
frozen anchor was correct and the ledger should restart. The argument was fine.
**The correction was not a correction.**

#2049 read four Founder-belief modifiers out of the compiled gameplay cache and
changed `beliefs.json` to match them. The cache holds whatever ruleset the game
last ran, and it held the base game. Gathering Storm's
`Expansion2_RemoveData.xml` deletes all four of those modifiers and replaces
them with the per-city and per-follower forms `beliefs.json` already had, so
the change replaced correct expansion values with base-game ones.

#2050 reverted it. The anchor returned to **18,572 decisions** and
`0x3bda_c2f2_b84d_30fc` and the ruleset fingerprint to
`fnv1a64:585ff2655ffd3a6d` — all three the values from before v13, which is how
the revert was verified instead of trusted.

⚠ The version advances to **14** rather than returning to 12. Rows written
under v13 were played on the base game's beliefs and have to stay
identifiable: **v14 rows are comparable to v12 rows, and v13 rows to neither.**

⚠ The lesson is not "be careful with the cache". It is that
`civ6_fidelity.py` had refused a non-Gathering-Storm reference since #1946 and
the refusal sat in `main`, so three lines of `sqlite3` walked past it. It is in
`load_cache_database` now.

---

#2078 makes `BasicAi::military_step` drop attack candidates the engine will
refuse — invisible target, blocked line of sight, wrong melee domain,
unpayable entry — before scoring, behind `legal_tactical_candidates`: `false`
in both `BasicAi` constructors, set only by `AdvancedAi::promoted_policy_envoy`
(production) and withheld by the `advanced_without_legal_candidates` arm. The
anchor's `legacy()` builds its base from `BasicAi::new()` and never sets the
flag, and the two new `Game` predicates (`ranged_order_is_legal`,
`melee_order_is_legal`) are dead code on every frozen path, so `advanced_v1`
keeps proposing — and having refused — the historical candidates.
**Verified by playing, not argued**: `advanced_v1_plays_the_same_game_it_always_did`
passed on this branch at the pre-v15 pin (18,572 decisions,
`0x3bda_c2f2_b84d_30fc`), and again after merging v15 below at its new pin.
Production play does change where a refused order previously won the argmax —
519 authoritative combat-order refusals per censused deployment game, all from
this loop — see `docs/eval/2026-08-18-the-base-picker-stops-proposing-attacks-the-engine-will-refu.md`.

---

## v15 (2026-08-18) — the Builder can reach the pillaged tile

`has_builder_work` decides whether to *train* a Builder and counts a pillaged
improvement anywhere in the empire. The Builder's own target sweep tested only
`valid_improvements`, which a pillaged-but-improved tile fails, and handled
repair for the tile the Builder already stood on and nowhere else.

Two definitions of "work" that disagreed — the wider one spending the
production, the narrower one choosing the destination. The empire trained
Builders for work its Builders could not walk to, and a razed farm went on
earning nothing until one wandered onto it.

Counted over three 250-turn six-player games: Builders reached a decision with
no target 3,704 times, and `has_builder_work` said there was work on **508** of
them.

Unlike almost every entry above, this one is *not* an argument that the change
was free. It reaches every seat: **18,572 decisions became 18,586** across the
five anchor profiles.

⚠ Its strength effect is **not measured**. The justification is that two
definitions of the same thing disagreed and one of them was reachable only by
accident — a defect repair, not a demonstrated gain. Rows before and after v15
are not comparable in any game where an improvement was pillaged.

---

## v16 (2026-08-18) — a scout's report raises its own finite raid

Barbarian Scouts now report only cities they can actually see. The reported
camp then raises one finite, difficulty-shaped raiding party; idle and
unrelated camps cannot consume that party's slots. Each raider retains the
camp that raised it, and the report expires after the party has formed.

This is a native-world rule, not an Advanced-AI controller treatment: every
participant can face the party it creates. The v15 anchor was 18,586 decisions
and `0x2076_c0d8_5213_9238`; with this correction it is **17,494 decisions**
and `0x6cf9_b1fa_a854_dcd6` across the five anchor profiles.

Rows before and after v16 are not comparable. This is a rules correction, not
a compatibility re-pin.

---

## v17 (2026-08-19) — the Great Person roster reaches the Information era

The shipped roster held **29 of Gathering Storm's 213 Great People** and
stopped at the Atomic era. Every class ran out mid-game, and
`Game::unused_great_person_faith` — which correctly models Civilization VI's
`GetFaithFromUnusedGreatPeoplePoints` — then paid the whole Campus, Theatre
Square and Harbour output out as Faith instead of Great People. The engine was
right; the content it was reading from was not there.

Measured over eight 6-player 200-turn games, 48 empire-games, paired on the
same seeds: **26.6% of all non-prophet Great Person points were converted to
Faith**, and seven of the eight non-prophet classes ran dry — writer by median
turn 106, artist 139, scientist 159, admiral 160. With 36 individuals added the
same measurement reports **5.4%**, three classes running dry and none before
turn 172, and **229 Great People recruited against 125**.

Every addition takes its class, era, cost and charges from the shipped
`GreatPersonIndividuals` and `Eras` tables, so `tools/civ6_fidelity.py` still
reports zero divergent fields; the roster row goes from 29/0/0/184 to
65/0/0/148. Effects use only keys the engine already prices —
`tools/civvis_inert.py` still reports zero effect keys with no consumer — and
are class-typical rather than a per-individual translation of each Firaxis
ability, which would need new engine keys.

This is a shared native-world rule with no controller gate: the recruitment
market is the same one every participant draws from. The v16 anchor was 17,494
decisions and `0x6cf9_b1fa_a854_dcd6`; with this correction it is **17,482
decisions** and `0x8162_c919_b83c_40df` across the five anchor profiles.

Rows before and after v17 are not comparable. This is a rules correction, not a
compatibility re-pin.

---

## v18 (2026-08-21) — a Barbarian Scout reports the walkers it sees

`Game::barbarian_phase` gates every raid behind a Scout's report, and v16 gave
each reported outpost a finite, difficulty-shaped party. The report itself
still accepted **a city alone**, so a camp's whole raid throughput was one
Scout's round trip to a settlement — and an empire's Settlers, which is what a
Civilization VI barbarian actually takes, could not start a raid at all. A
Settler walking past a camp was not a sighting.

MEASURED before the change, `ai_eval live live_without_camp_reach`, 12 pairs /
72 seat-games an arm at 6p/150t/online on identical seeds: **0.22 civilians
lost to barbarians per game**. The live Civilization VI seat on the same shape
(run `civvis-20260821T130446Z`) lost **4 of the 8 Settlers that ever walked,
in 104 turns**, at a matching city count — 2 cities at t60 against the
simulation's 2.53. Not an exposure difference; the opponent.

⚠ **CORRECTED 2026-08-21.** This entry first read "8 of 12". The host emits
`unit_lost` when a Settler **founds a city** — the operation consumes the unit,
so `CivvisLedger.onUnitRemoved` reports a founding exactly like a capture, and
counting those events naively doubles the loss. Always subtract the `unit_lost`
events whose `unit` id also carries a `found` event. Across 89 live runs the
real settler-loss rate to turn 100 is **23 %**, not the 56 % a naive count
gives. The conclusion this version rests on is unchanged — the simulation was
an order of magnitude gentler than the host — but the figure was wrong and is
corrected here rather than left to propagate.

With the sighting extended, and with the raider pursuit of #2227 that this
version follows, the same measurement reads **0.61**.

Like v16 this is a **shared native-world rule with no controller gate**: the
Scout phase runs in the engine and every participant faces the same camps, so
`AdvancedAi::legacy()` cannot hold it away from the anchor the way
`barbarian_tactics = false` holds #2227's raider pursuit away. The anchor moves
from v17's 17,482 decisions and `0x8162_c919_b83c_40df` to **18,596 and
`0xf78a_2b10_c0e3_5945`** across its five profiles.

⚠ Rows from v17 and earlier are not comparable with v18 — and that includes
every settler-safety and barbarian-response verdict in `docs/gene_ledger.json`,
each priced at 13,446 pairs against a barbarian that did not hunt civilians.
That family needs re-pricing under v18: `home-defense`, `camp-reach`,
`camp-party`, `civilian-rescue`, `settler-guard-holds`, `stacked-escort`,
`escort-unstick`, `stranded-settler-discount`.

---

## v19 (2026-08-23) — the Great Person roster completes four classes

v17 took the roster from 29 of Gathering Storm's 213 individuals to 65, which
stopped every class running dry mid-game. It did not close the content gap:
`tools/civ6_fidelity.py` still reported **148 individuals the game has and
CIVVIS does not model at all** — by a wide margin the largest *only in Civ VI*
row of the 27 audited tables, ahead of Units at 58 and Promotions at 26.

82 more are added here, taking the roster to **147 of 213**. Four classes are
now complete against the shipped game: every Writer (29), Artist (23), Musician
(18) and Prophet (16). Those four complete because their whole shipped effect
is the Great Works they create, and the per-individual count comes from the
`GreatWorks` table rather than a class constant — which is why Dimitrie
Cantemir and Scott Joplin leave three works where the other sixteen Musicians
leave two.

Class, era, cost and charges again come from `GreatPersonIndividuals`, `Eras`
and `GreatWorks` in the installed Gathering Storm load order, so
`tools/civ6_fidelity.py` still reports zero divergent fields; the roster row
goes from 65/0/0/148 to **147/0/0/66**. `tools/civvis_inert.py` still reports
zero effect keys with no consumer, and
`every_effect_key_in_the_roster_is_read_by_the_engine` now pins that from the
data side as well: every key in all 147 rows is checked against the 34 the
engine branches on, and no row may be effect-less. A Great Person who grants
nothing is worse than an absent one — `current_great_person` offers one
individual per class at a time, so an unread key does not merely grant nothing,
it holds the class at its price.

⚠ The roster is drawn by `min_by_key((era, id))` — era first, then
alphabetically by id — so a new individual can take an opening draw. Two of the
nine move: **Aryabhata replaces Hypatia** as the first Great Scientist and
**Andrei Rublev replaces Donatello** as the first Great Artist, both because
Gathering Storm's Classical Scientists and Renaissance Artists sort ahead of
CIVVIS's incumbent. `the_opening_offer_of_every_class_is_pinned` now names all
nine so the next roster change reports this rather than a recorded game
discovering it.

This is a shared native-world rule with no controller gate: the recruitment
market is the same one every participant draws from. The v18 anchor was 18,596
decisions and `0xf78a_2b10_c0e3_5945`; with this content it is **18,599
decisions** and `0xf412_82b3_5376_9723` across the five anchor profiles.

⚠ Rows before and after v19 are not comparable for the three genes keyed on
which individual is offered — `great-person-housing` (ranked 4, on),
`idle-faith-patronage` (10, on) and `tally-great-people`. Every column in those
`GENE_HEURISTIC_RANKING.md` rows was measured against 65 individuals; a batch
whose `batch.source_commit` predates this must not be pooled with one after it
for them. `docs/eval/2026-08-21-great-people-never-pile-up.md` and
`docs/eval/2026-08-21-idle-faith-buys-great-people.md` are likewise measured on
the old roster: the first counts Engineer blocked seat-turns when five of six
Engineers were wonder-gated (now seven of eight), the second reasons from three
Great Prophets existing (now sixteen).

## v20 (2026-08-24) — the modifier catalog is imported and four rows change the ruleset

Not an AI change at all: `data/modifiers.json` stopped being `{}`. The catalog
is now generated by `tools/civ6_modifiers.py --emit-catalog` from the shipped
`Modifiers`, `DynamicModifiers` and `ModifierArguments` tables, and each CIVVIS
ruleset object that the game says owns a row attaches its bundle by name, so
the loader folds the game's own number into that object's effect map. Most of
the fold restores exactly what CIVVIS already carried and cannot move anything.

Four rows do change the ruleset, and they are why the anchor moves:

- eleven of the thirteen civics that `GRANT_INFLUENCE_TOKEN` pays now award
  their Envoys. CIVVIS carried Colonialism and Conservation and nothing else,
  so twenty-one Envoys per game were never handed out. Envoys buy suzerainty,
  which the AI spends on and plans around, so this is the row that moves the
  decision stream (#2378);
- Jakob Fugger awards the two Envoys his row grants. The other four
  individuals `GRANT_INFLUENCE_TOKEN` reaches — John Jacob Astor, Piero de'
  Bardi, Raja Todar Mal and Ana Nzinga — arrived with v19's roster already
  carrying the right amount, so importing them moves the source of the number
  and not the number;
- Sweeping Wind gains `MOD_MOVE_AFTER_ATTACKING`, which it shares with Elite
  Guard and Breakthrough — CIVVIS had given it to the other two only;
- Computers multiplies Tourism by the +25% `COMPUTERS_BOOST_ALL_TOURISM`
  states, where CIVVIS carried +100%.

There is no controller gate for any of these: they are ruleset data every
participant plays under, so `AdvancedAi::legacy()` cannot hold them away from
the anchor. The anchor moves from v19's 18,599 decisions and
`0xf412_82b3_5376_9723` to **18,368 and `0x02f8_e0dd_ae0a_d0f2`** across its
five profiles. Both numbers were re-derived on the merged tree rather than
carried over: v19 landed while this branch was open, and a constant taken from
either side alone would match neither ruleset.

## v21 (2026-08-24) — the barbarian seat plays at Immortal whatever the majors' rung

A world rule, by operator directive (2026-08-24): *"We need to make the
barbarians in civvis more aggressive. Should still roughly match the Civ 6
behavior. But weak barbarians in civvis leads us to weak training and
favoring the slightly wrong genes … we are playing on level 5 and higher in
Civ 6 verification games. Let's make the barbarians level 6 barbarians in
civvis for now."*

Level 6 on the ladder is Immortal, and Immortal is exactly where the game's
own `BarbarianAttackForces` changes band: `HighDifficultyStandardRaid` (and
its cavalry and attack siblings) assembles three melee and two ranged units
against two and one, at a `SpawnRate` of 1 against 2 — twice as often. Those
are the rows `data/difficulties.json` has carried since the ladder audit as
`barb_force_scale 1.5` / `barb_spawn_scale 0.5` (bands exact, sizes
approximated, `docs/FIDELITY.md`). Until now the barbarian seat read them
from the *majors'* rung, and every native board — the anchor's five
profiles, every gene screen, every fires probe — runs at the Prince default,
so every gene ever priced was priced against the Standard band (two melee
and one ranged, every other turn). `Game::barbarian_difficulty` is now the
rung the barbarian seat plays by, `immortal` by default
(`default_barbarian_difficulty`), settable per game
(`--barbarian-difficulty`, `Game::set_barbarian_difficulty`); the seat's
own rung still governs the human's camp Gold and the AI handicaps.

There is no controller gate for this: it is what the world does, and every
seat in a game meets the same raiders. The anchor moves from v20's 18,368
decisions and `0x02f8_e0dd_ae0a_d0f2` to **18,790 and `0x32d6_ac78_9161_017f`** across its
five profiles — more decisions, as more raiders arrive and are answered.
Two tests that pinned "the majors' rung sizes the raid" now set the
barbarian rung explicitly and additionally pin that a Settler seat meets the
Immortal band; the recon-disruption real-game pin holds its board at the
Standard band, since the barbarians are not what it tests.

What this does to the record: every screen in `docs/gene_screens/` before
this date, and the ledger's verdicts, measured genes against barbarians
that raided at half the cadence with three-fifths of the force. The next
standard screen reprices the pool in the new world; read a gene's newest
column, not its pooled Diff, until one has landed. Raising further ("we can
raise more later") is a one-word change to `default_barbarian_difficulty`
— the data carries Deity at the same band, so a further step is a new
band in the data or a model of the game's `BARBARIAN_LOWER_THROTTLE_PER_
DIFFICULTY` and boldness, which CIVVIS does not carry.

## v22 (2026-08-25) — the data ratchet runs, and seven shipped numbers replace seven remembered ones

`tools/civ6_fidelity.py` documented `--max-divergences 0 # CI gate` from the
day it was written and no workflow ran it. Wired in as
`civ6_fidelity.py --check --max 0` (#2441), its first run against the
compiled Gathering Storm database reported ten divergences that every
gate had been green over. Seven are plain transcriptions and are now the
shipped values: the Tagma costs 220 Production and 4 Gold upkeep and
upgrades to the Cuirassier (it was 180, 3, and a Tank — the Knight's own
successor, `UnitUpgrades`); the Pike and Shot pays 4 upkeep (3); the Prasat
yields +6 Faith and holds one Relic (+4, two); the Sukiennice +2 Gold (+3);
the Tlachtli +2 Culture (+1); Eyjafjallajökull's neighbours take +1 Food
(+2); and the human's camp Gold above Prince, which
`BARBARIAN_CAMP_GOLD_SCALING` runs −5 per rung to −20 at Deity and the data
had stopped transcribing at Warlord's +5. The Vampire Castle's mode-only
terrain, Prince's AI at −1 Combat Strength and Warlord's human bonuses
under an inverse requirement are waived with their reasons in
`tools/fidelity_waivers.json`, which a test now caps at thirteen.

There is no controller gate for a ruleset transcription: every seat reads
the same `data/*.json`. The anchor moves from v21's 18,790 decisions and
`0x32d6_ac78_9161_017f` to **18,796 and `0x0b7b_b89a_2d86_c831`** across its
five profiles — a handful more decisions, as Byzantium's Tagma and the
Aztec and Polish buildings are priced and produced at their shipped values.
The ratchet is a real number only on a fleet Mac (a hosted runner has no
database and the step skips by name), so the number to keep at zero is the
one `ship` validation prints.

## v23 (2026-08-25) — Monumentality gives its movement to Builders, not Settlers

The live verifier caught a Settler repeatedly held at a river crossing even
though the host reported two movement points and no blocking unit. CIVVIS had
modelled Monumentality as +2 movement for both Builders and Settlers, so its
route planner treated that host Settler as a four-move unit that had already
spent part of its allowance; it refused to emit the legal final move. The
shipped database is explicit: `COMMEMORATION_INFRASTRUCTURE_GA_MOVEMENT` uses
`MODIFIER_PLAYER_UNITS_ADJUST_MOVEMENT` with
`UNIT_IS_GOLDEN_AGE_BUILDER`, whose requirement is
`REQUIREMENT_UNIT_IS_BUILDER`. Settlers share Monumentality's faith-purchase
discount, not its movement modifier.

This is a shared rules correction, not a controller treatment that can be
hidden behind a gene: every simulated player must use the same movement
allowance as the host. The anchor therefore moves from v22's 18,796 decisions
and `0x0b7b_b89a_2d86_c831` to **18,797 and
`0x728b_8a78_d941_5de3`** across its five profiles. The dedicated age test
pins both sides of the rule: a golden-age Builder gains two movement and a
golden-age Settler remains at its shipped base allowance.

## v24 (2026-08-26) — a tile keeps what a disaster left on it, and nobody has to own it first

Two rules corrections in one place, both found from the live board: an
operator reported a tile Civilization VI was paying **3 Food 3 Production**
that CIVVIS drew as 2 Food 2 Production, after a volcano went off beside it.

**Fertility was one Food roll; the shipped table rates each yield apart.**
`RandomEvent_Yields` in `DLC/Expansion2/Data/Expansion2_RandomEvents.xml`
carries a row per `YieldType`: a Catastrophic eruption leaves Food on 50% of
the plots it reaches and Production on 25% of them, independently, and a
Megacolossal one 75% and 35%. CIVVIS had a single `fertility_chance` and spent
it on Food. `Tile::disaster_production` existed, was summed into every tile's
yields, and **nothing ever wrote it**. The odds themselves were wrong in four
more places: `river_flood` and `blizzard` sat at zero although the table gives
them 15–60% and 10–20% Food, `volcanic_eruption`'s middle tier read 55%
against the shipped 50%, `hurricane` read 20/40 against 30/45, and
`dust_storm` 25/45 against 10/20. `docs/FIDELITY.md` said the table "cannot be
read"; it was on disk. The one approximation left is `river_flood`, whose
three Floodplains features are rated apart in the file and are averaged into
the single per-severity rate `DisasterSpec` carries.

**And an unowned plot kept none of it.** `Game::modeled_tile_yields` handed a
tile nobody owned straight to `Rules::worked_tile_yields`, which reads terrain,
feature, resource and improvement and knows nothing about the ground's own
history — so disaster fertility, a neighbouring feature's adjacency, drought
and fallout were invisible until a border reached the plot. That is exactly
backwards: unclaimed ground is what a Settler and a Builder choose *between*,
and Volcanic Soil ships with no `Feature_YieldChanges` row at all, so the
fertility is the whole of what such a plot is worth. `ground_tile_yields` now
carries the player-independent half and both the owned and unowned paths go
through it.

Neither half is a controller treatment that could hide behind a gene: every
seat reads the same `data/*.json`, and a tile has to pay every player what the
game pays it. The extra per-tile fertility roll also moves the disaster RNG
stream, so the anchor's games diverge wholesale rather than at the margin. It
moves from v23's 18,797 decisions and `0x728b_8a78_d941_5de3` to **18,557 and
`0x441a_fc9a_dfdb_76ba`** across its five profiles. The shipped ruleset
fingerprint moves with `data/disasters.json`, to
`fnv1a64:fbd69339f1ba4e2b`.

## v25 (2026-08-26) — a unit may walk through its own units

Civilization VI checks the stacking layer at the **end** of a move, not at
every step. A unit crosses a tile held by its own unit of the same layer when
it has the Movement to leave again, and may not finish there. CIVVIS asked that
question at every hex, through a single boolean — `Game::can_enter` — that
answered both "may this unit step onto that tile" and "may it be left standing
there". Every flood, path and route in the engine consumed it, so a friendly
unit was a wall: no column filed through a defile, no front line rotated, no
route was planned through the army occupying it, and the reachability overlay
stopped at our own units.

Reference basis: the in-game
[Civilopedia "Movement" entry](https://www.civilopedia.net/en-US/standard-rules/concepts/movement_3/),
and the shipped end-turn blocker `ENDTURN_BLOCKING_STACKED_UNITS`, which this
repository's own bridge already handles (`docs/CIV6_COMPUTER_CONTROL.md`) and
which exists precisely because units are allowed to be stacked mid-turn. The
whole rule, and what is deliberately not modelled, is written down in
`docs/MOVEMENT.md` and pinned test by test in
`src/game/movement_rule_tests.rs`.

This is a shared-engine rules correction and not a controller treatment: no
gene can keep it away from `legacy()`, because what is *legal* changed. Every
seat plays by it.

**It moves the anchor by four decisions.** `Game::entry_at` now answers
`Blocked` / `Pass` / `Stop`; floods and paths expand on the crossing question
and offer only the stopping one; `Action::MoveTo` executes a walk that crosses
and anchors on the last tile the unit could legally be left on. `BasicAi`
reaches its pass-through walk **last**, after every ordinary step has been
refused, so it replaces a hold rather than a march — which is why five profiles
and roughly eighteen thousand decisions move so little. It goes from v24's
18,557 decisions and `0x441a_fc9a_dfdb_76ba` to **18,553 and
`0x14b8_c800_4f26_5e5b`**. The shipped ruleset fingerprint does not move: no
`data/*.json` changed.

⚠ Worth recording beside the re-pin, because it is the reason this entry is
dated 2026-08-26 and not two years earlier: **no instrument in this repository
could have found it.** Gene screens, the Elo ladder, the Tactics bench and the
doctrine arena all play both arms under the same rules, so a missing rule
cancels out of the control and the treatment identically. It was found by a
person playing the Tactics arena. See `docs/AI_GAPS.md` and `docs/FIDELITY.md`.

## v26 (2026-08-27) — a volcanic Natural Wonder is a volcano

Gathering Storm ships `Features_XP2.Volcano` on **four** features, not one:
the generic `FEATURE_VOLCANO` and the three volcanic Natural Wonders —
`FEATURE_VESUVIUS`, `FEATURE_KILIMANJARO` (both in
`DLC/Expansion2/Data/Expansion2_Features.xml`) and `FEATURE_EYJAFJALLAJOKULL`
(`DLC/VikingsLandmarks/Data/VikingsLandmarks_Expansion2.xml`). Every volcano
test in this engine matched the feature *name* `volcano` instead:
`Game::volcano_active` returned false for the three wonders,
`Game::trigger_eruption` never collected one as a candidate, and
`MOMENT_CITY_BUILT_NEAR_VOLCANO` never fired beside one. So the three were
scenery. They never went active at any disaster intensity, they never erupted,
and not one hex of Volcanic Soil ever came out of one — the feature Gathering
Storm gives a volcanic wonder its whole character by.

The audit could not have caught it either: `Features_XP2` was not in
`TABLE_KEYS`, so `civ6_fidelity.py` had never read the column. It is tracked
now, and `data/features.json` carries a `volcano` flag on exactly the four
features the shipped table names — projected and compared against the install
like every other feature field.

This is a shared-engine rules correction and not a controller treatment: no
gene can keep it away from `legacy()`, because what the *world* does changed.
Every seat plays by it.

**It moves the anchor by thirty-eight decisions.** An eruption that used to be
impossible now damages a ring, pillages what is built on it, kills Citizens and
leaves Volcanic Soil, so a seat living beside one of the three wonders plans a
different game from there on. It goes from v25's 18,553 decisions and
`0x14b8_c800_4f26_5e5b` to **18,515 and `0x04f5_da2a_c86b_099c`**. The shipped
ruleset fingerprint moves with it —
`fnv1a64:fbd69339f1ba4e2b` → `fnv1a64:63b1654facb5b19b` — because
`data/features.json` gained the flag.

The client had the same blind spot and showed it. Volcanic Soil is drawn as an
ash fan anchored to the edge it shares with the volcano that threw it, and both
renderers (flat Strategic and the globe) looked for a neighbour whose feature
was literally `volcano`. Soil beside Vesuvius, Kilimanjaro or Eyjafjallajokull
therefore fell through to the coordinate-seeded fallback and pointed in an
arbitrary direction, away from the only volcano on screen. Both now ask
`isVolcano`, which reads the served `volcano` flag over a four-name roster.

## v27 (2026-08-29) — superseded rules-data re-pin

The full `tools/civ6_fidelity.py` audit against the installed Gathering Storm
database appeared to find nine remaining field mismatches in rows CivVis already
claimed. The patch interpreted the XML/cache discrepancy in the wrong direction:
it changed Pike and Shot upkeep to 3, Tagma to 180/3/Tank, Prasat to 4 Faith and
two Relics, Sukiennice to 3 Gold, Tlachtli to 1 Culture, and Eyjafjallajökull to
2 adjacent Food.

This was a shared rules change, not a controller treatment, and it was therefore
caught by the restored anchor. The direct cache re-check below supersedes this
entry; the current model does not use these nine inverted values.

## v28 (2026-08-29) — the compiled cache is the effective Gathering Storm ruleset

A direct read of the same machine's `DebugGameplay.sqlite`, followed by the
full `tools/civ6_fidelity.py --check --max-divergences 0` audit, showed that v27
had reversed the nine fields. The model is restored to Pike and Shot upkeep 4;
Tagma 220 Production, 4 upkeep and Cuirassier upgrade; Prasat 6 Faith and one
Relic; Sukiennice 2 Gold; Tlachtli 2 Culture; and Eyjafjallajökull adjacent Food
1. The audit is again **0 divergent fields across 29 tables**.

Because the restoration returns the shared rules to v26's effective values, the
anchor returns to **18,515 decisions and `0x04f5_da2a_c86b_099c`**. The Bireme
addition remains in the current rules fingerprint, which is
`fnv1a64:627c58933728c2f1`.

## v29 (2026-08-31) — usable ground before district specialists

The citizen governor compared every workable tile and every district
specialist in one yield-value ranking. A high science or production appetite
could therefore assign a young city's citizen to a specialist while a useful
owned tile sat idle. That is especially harmful in a size-three capital: the
city loses both the tile's output and the growth opportunity that the housing
and amenity checks had already identified.

The planner now uses employment tiers: growth-capable food tiles first, other
usable tiles next, specialists after usable ground, and barren plots last. It
still assigns specialists when a city has no productive ground, and it may
break the tier order when a nutrition swap is required. A focused regression
keeps three productive plots ahead of a high-value Campus specialist while the
existing barren-city tests preserve specialist employment as the fallback.

This is a shared citizen-planning change, not a controller treatment that can
be hidden behind a gene: every simulated seat uses the same assignment logic.
The anchor therefore moves from v28's 18,515 decisions and
`0x04f5_da2a_c86b_099c` to **18,508 and `0x66d9_754b_9443_6085`** across its
five profiles. The shipped ruleset fingerprint does not move.

## v30 (2026-09-01) — superseded manifest-order re-pin

The direct installed audit in v30 changed nine rows after applying content-pack
files alphabetically. That was an audit-loader bug: expansion overlays ran
before the base rows they update, and the cross-expansion overlay was deferred
past the later Expansion 1 content. The resulting values (Pike and Shot 3;
Tagma 180/3/Tank; and the inverted unique-building and wonder rows) were not
the effective Gathering Storm rules.

## v31 (2026-09-01) — follow the game's `.modinfo` database order

`tools/civ6_fidelity.py` now follows the `UpdateDatabase` actions in each
expansion/content-pack manifest, including descending file priorities. The
shared rules are restored to the effective values: Pike and Shot upkeep 4;
Tagma 220 Production, 4 upkeep and Cuirassier upgrade; Prasat 6 Faith with one
Relic slot; Sukiennice 2 Gold; Tlachtli 2 Culture; and Eyjafjallajökull adjacent
Food 1. Both the complete installed audit and the compatible cache audit report
**0 divergent fields across 29 tables**.

This is a fidelity-tool correction plus a shared-rules re-pin, not a controller
treatment. The `advanced_v1` anchor returns to **18,508 decisions and
`0x66d9_754b_9443_6085`**; the shipped ruleset fingerprint returns to
`fnv1a64:7c1bacacca3d4120`.

## v32 (2026-09-01) — district buildings do not grant a trade route

The fallback `Game::trade_capacity` model was granting one route slot to every
Commercial Hub and Harbor, with an additional Royal Navy Dockyard branch. The
installed `DebugGameplay.sqlite` shows no trade-capacity modifier on either
district family: the capacity modifiers attach to the Market and Lighthouse
buildings. The host bridge already reports Firaxis's authoritative outgoing
capacity in live games, but native simulation and offline planning used the
incorrect district bonus whenever an observed capacity was unavailable.

The fallback now follows the shipped modifiers: Foreign Trade supplies the
base slot, Market or Lighthouse supplies the building tier, and the existing
explicit modifiers and Gilded Vault exception remain intact. This is a shared
world-rule correction, not a controller treatment that can be hidden behind a
gene, so the frozen anchor is deliberately re-pinned after the CI behavior
guard caught the change.

The anchor keeps **18,508 decisions** and moves from v31's
`0x66d9_754b_9443_6085` to **`0xb880_bcae_d9b0_9877`**. Live observed capacity
is unchanged; only native/offline fallback behavior is corrected.

## v33 (2026-09-02) — frequent unique unit profiles reach the mirror

The live run archive recorded 624 unit approximations across nine host types;
239 Russian Cossacks, 227 Japanese Samurai and 82 Macedonian Hypaspists made
up 548 of them. The mirror was therefore evaluating the wrong combat strength,
movement, sight, cost or upgrade row whenever one of those units appeared. The
installed Gathering Storm `DebugGameplay.sqlite` now supplies exact static
profiles for the eight observed unique units that had no CIVVIS row, and both
host translation directions and the Civ VI unit glyph atlas know their names.
The database's special abilities remain a separate follow-up where the current
engine has no corresponding aura or post-attack primitive; this change removes
the much larger static-data mismatch without inventing those effects.

This is a shared rules-data correction, not a controller treatment: the frozen
anchor's five profiles include civilizations that can build the newly modeled
units, so the behavior guard caught a real change. The anchor moves from v32's
**18,508 decisions and `0xb880_bcae_d9b0_9877`** to **18,922 decisions and
`0xf78c_7e99_7434_1c40`**. The audited rules fingerprint moves from
`fnv1a64:7c1bacacca3d4120` to `fnv1a64:e69039571d195263`.

## v34 (2026-09-02) — settler food stops at the post-drop growth cost

The citizen governor gave a city producing a Settler an extra 0.55 Food
weight and continued asking for ordinary growth surplus throughout the build.
Any requested surplus also put every food-bearing plot in the preferred
employment tier. Together those rules kept bidding citizens onto Food even
after the city had banked all it could use when the Settler consumed one
Citizen, trading away Production and other yields for surplus Food with no
near-term purpose.

A population-consuming Settler now turns Food into a bounded constraint. The
governor computes the game-speed-scaled growth cost at the post-completion
population, subtracts the Food already banked, and requests no more than that
remainder. Food carries zero marginal weight during the build, so the citizen
planner ranks jobs by their other yields and uses its nutrition swaps to buy
only the outstanding Food budget. Once the smaller city's next growth is
funded, the target falls to current consumption. Magnus's Provision promotion
is explicitly exempt because its Settlers do not consume population and there
is no post-build drop to recover.

This is shared citizen-planning behavior rather than a controller treatment,
so every simulated seat — including `advanced_v1` — uses it. On the combined
tree, the anchor moves from v33's 18,922 decisions and
`0xf78c_7e99_7434_1c40` to **19,113 decisions and
`0x7646_cfed_dde2_cf37`** across the five profiles. The shipped ruleset
fingerprint remains at v33's `fnv1a64:e69039571d195263`.

## v35 (2026-09-02) — research clears the current era before it advances

The unattended Basic and Advanced research controllers previously scored every
prerequisite-satisfied technology together. A later-era strategic target could
therefore keep winning its beeline score while an unrelated earlier technology
remained available; one live game reached turn 155 before Bronze Working was
chosen. The rules remain permissive for players and integrations: this is an AI
candidate policy, not a change to `Game::available_techs`.

Before applying ordinary priorities or a strategic beeline, the controller now
restricts its candidates to the earliest era that still has an unresearched,
non-repeatable technology. It therefore completes every branch of the current
era before considering the next, while Future-era repeatables remain selectable
once the normal technology tree is complete.

This deliberately reaches the shared Basic/Advanced controller, including
`advanced_v1`; it is not a default-off treatment. Across the five anchor
profiles, the anchor moves from v34's 19,113 decisions and
`0x7646_cfed_dde2_cf37` to **19,103 decisions and
`0x6632_65e0_a544_79ca`**. The shipped ruleset fingerprint remains at v33's
`fnv1a64:e69039571d195263`.

## v36 (2026-09-02) — research may span a rolling three-era window

v35 proved that a completely open candidate set can strand Bronze Working
while a Science or military beeline races through much later technology. Its
one-era lock was deliberately conservative, but it also made every side branch
in the current era block useful work in the next one. The controller now keeps
the oldest unfinished non-repeatable era and the next two eras open together.
The window advances only after its oldest backlog is complete, so the AI can
work through three consecutive eras but cannot again leave an Ancient branch
behind while jumping to a Modern or Information-era target.

This is a deliberate shared Basic/Advanced controller change, including
`advanced_v1`. It moves the anchor from v35's 19,103 decisions and
`0x6632_65e0_a544_79ca` to **19,113 decisions and
`0x7646_cfed_dde2_cf37`** across the five profiles — coincidentally the same
stream v34 recorded before v35 introduced the one-era lock. The shipped
ruleset fingerprint remains at v33's `fnv1a64:e69039571d195263`.


## v37 (2026-09-09) — terrain cost when entering a road from off-road

This deliberately corrects shared engine movement, including `advanced_v1`;
no planning gene or legacy-controller configuration is changed. `Rules::move_cost`
previously flattened every roaded destination to one movement point before
`Game::unit_step_cost` could check whether the origin also had a road. A unit
entering a roaded hill from off-road therefore received a route benefit without
a connected route. Terrain pricing now retains the hill and feature costs;
the existing two-endpoint route check applies the road discount. Amphibious
removes the river penalty before route pricing, so its exemption cannot
subsequently overwrite a valid route discount.

In host run `civvis-20260909T052021Z`, Pikeman 2818080 began turn 105 at (53,24)
with 48 HP and two movement points. The planner ordered a retreat through the
roaded hill at (52,23) to (51,23). The host spent the allowance on the hill and
the unit died there. The baseline native probe left one movement point after
that first step; the corrected probe leaves zero and removes (51,23) from the
reachable set. Replaying the same observed frames then selects the reachable
(52,25) refuge. This proves the movement-budget correction and changed order,
not survival in an alternative host game.

The existing five-profile fingerprint probe reproduces v36 exactly on the
baseline: **19,113 decisions and `0x7646_cfed_dde2_cf37`**. Two independent runs
of the corrected engine agree on **19,620 decisions and
`0x4657_4d87_b9c1_7640`**. This re-pin records the intentional shared movement
change rather than hiding an accidental gene leak. Native outcome comparisons
across this boundary must account for the changed engine rules. Focused tests
cover off-road entry at all five route levels, actual movement exhaustion,
connected-road pricing, bridges, and Amphibious crossings.


## v38 (2026-09-11) — ordinary improvements over undiscovered resources

#3503 removes the authoritative improvement veto for an unrevealed resource.
Resource-specific requirements still use the visible resource, and terrain,
feature, technology, territory, and charge checks still apply. This changes
shared engine legality for every controller, including `AdvancedAi::legacy()`;
it is not a new AI policy leaking through a gene gate.

In the native observed seed 26091100 trace, turn 160 Builder 348 stands on
forested hills containing undiscovered coal. The decision view correctly hides
the coal and permits a lumber mill, but the authoritative board returns no
legal improvement. Repeated builder refusals interrupt later military orders.
The regression now executes that observed improvement, preserves the coal,
and spends a builder charge. Revealed coal still rejects a lumber mill, and
a tile without forest still fails the feature requirement.

The unchanged five-profile anchor probe now measures **18,809 decisions and
`0x4158_db2a_5305_81b0`**, replacing the v37 pin of **19,620 decisions and
`0x4657_4d87_b9c1_7640`**. The initial full suite exposed the count change; an
independent probe copied the existing profiles and hashing function to obtain
both values. This re-pin records the deliberate engine correction. Native
outcome comparisons across this boundary must account for the changed rules;
these fingerprints do not demonstrate stronger tactics or a Domination win.


## v39 (2026-09-11) — district sites use discovered resources

#3519 makes both the resource-class veto and the removal-technology check in
`district_sites` use resources visible to the city owner. An undiscovered
strategic deposit no longer rejects a district that the observed board allows.
Revealed strategic deposits still block new placement; visible bonus resources
still require the existing removal technology. The deposit survives foundation
placement and completion, including when it is discovered during construction.

The final #3503 observed trace recorded 55 refused district orders on turns
70–130. Capturing the actual failures proves the mismatch for a Campus over
hidden coal, a Campus and Aqueduct over hidden niter, and an Encampment over
hidden aluminum. These repeated refusals cut off later military orders. This
is a shared engine legality correction, not a change to the legacy AI's genes.

The unchanged five-profile probe reproduces the v38 baseline exactly:
**18,809 decisions / `0x4158_db2a_5305_81b0`**. The corrected engine measures
**18,845 decisions / `0x4a8a_d4ca_1dd9_8783`**. The re-pin records that deliberate
rules change; native outcome comparisons must account for this boundary.
Neither the fingerprint nor the focused legality tests establish a Domination
victory improvement; matched full games measure that separately.


## v40 (2026-09-11) — new games use Emperor barbarians by default

The default barbarian difficulty now uses `emperor`, the sixth named Civ VI
rung and the last standard `BarbarianAttackForces` band. The serialized
save-field fallback follows the same default, while explicit tournament setup
continues to use Deity and saves with an explicit difficulty remain unchanged.
This is an intentional public setup change so ordinary Civvis games provide a
stronger barbarian challenge without changing the tournament treatment.

The unchanged five-profile anchor reproduces the v39 baseline exactly:
**18,845 decisions / `0x4a8a_d4ca_1dd9_8783`**. With the Emperor default it
measures **18,911 decisions / `0xf49f_29f4_564a_dc6e`**. The re-pin records the
deliberate setup change; native outcome comparisons across this boundary must
account for the changed barbarian pressure.

## v41 (2026-09-21) — religious purchases start at their Holy Site

#3650 corrects shared purchase placement: religious units use an available,
active Holy Site, including replacements, before falling back to the city
center. Purchases retain the source city's majority religion and spread-charge
building bonus. This changes the engine used by every controller, including
`AdvancedAi::legacy()`; it is not an AI policy or a gene-gate change.

Native run `civvis-20260921T085911Z-cont3` shows Bogotá's purchased Missionary
at the Holy Site `(51,21)` on turn 68/frame 2, then a second at the city center
`(49,21)` while the Holy Site remains occupied on turn 69/frame 0. Purchases
on turns 76 and 89 also appear at the open Holy Site. The regression covers
this placement order, friendly military stacking, Lavras, majority religion,
and the Mosque bonus at both spawn positions.

The unchanged five-profile probe now measures **18,909 decisions and
`0x73b8_2ccc_dff4_361b`**, replacing v40's **18,911 decisions and
`0xf49f_29f4_564a_dc6e`**. Two independent runs of the existing profile and
hashing function agree. The full suite exposed this deliberate shared-engine
change; updating the pin records that boundary. The fingerprint and smoke
games do not establish stronger play or a native Domination win.

## v42 (2026-10-03) — a ranged strike reads the target's terrain height

d212a7973 corrects shared line of sight for ranged strikes:
`has_line_of_sight` and `unit_has_line_of_sight_from` now measure the target
tile at its terrain height instead of `sight_height`, which added a City
Center's or Encampment's +1 vantage. Civilization VI refuses a shot from flat
ground at a Hills city across a Hills tile; over the recorded range-2 strikes of
five live games the terrain-height target predicts all ten host refusals of a
city shot the vantage had read as clear and contradicts none of the 47 range-2
city hits. Sight itself keeps the vantage. This is engine fidelity that every
controller uses, including `AdvancedAi::legacy()`; it is not an AI policy and
not a gene gate.

A bisect over the pinned live branch (good fa854b694, bad d212a7973, the
commit alone) located the change, and the anchor at d212a7973 and at the
branch tip agree, so nothing later moved it. The unchanged five-profile probe
now measures **18,903 decisions and `0xbad7_b8b7_5c93_0af0`**, replacing v41's
**18,909 decisions and `0x73b8_2ccc_dff4_361b`**. The fingerprint does not
establish stronger play.


## v43 (2026-10-04) — every shipped civilization unique unit is in the rules

The unique-unit roster was completed from the installed game database: 32
civilization and leader uniques the rules lacked (the Immortal, Mamluk, Impi,
Conquistador, Janissary, Redcoat, Garde Imperiale, Huszar, Black Army, Hwacha,
Domrey, Khevsureti, Berserker, Carolean, Digger, Mountie, Hetairoi and their
naval and air peers). Each row is the loader's `Units`, `UnitReplaces`,
`UnitUpgrades` and `Units_XP2.ResourceCost` values; `tools/civ6_fidelity.py`
now compares 132 units with 0 divergent fields (it compared 100 before). A
civilization that owns one now trains it in place of the unit it replaces —
`Game::player_unit_replacement` — so this is shared-engine rules data that
every controller reads, including `AdvancedAi::legacy()`; it is not an AI
policy and not a gene gate. See `docs/DECISIVE_WINDOWS.md` §6.

The same change stops `AdvancedAi::tech_value`'s one-step lookahead from
counting other civilizations' unique units as unlocks. It had always counted
them (the Pitati behind Archery, the Hoplite behind Bronze Working, for every
civilization), and with the whole roster Military Tactics alone carries the
Impi, the Berserker and the Khevsureti: +24 on Mathematics for everyone. The
lookahead now counts a unit only when `unique_to` is absent or names the
seat's own civilization. This reaches `legacy()` too, and belongs to the
roster: without it the new rows would distort every civilization's research.

The genes added alongside it (`decisive-window`, `unique-unit-preference`)
are default-off and left the anchor unchanged at their own commit. The data
alone measured 18,951 decisions and `0x1c4c_d7be_51af_a50e`; with the
lookahead filter the unchanged five-profile probe now measures **19,362
decisions and `0x0f0e_d009_a74c_279c`**, replacing v42's **18,903 decisions and
`0xbad7_b8b7_5c93_0af0`**. The fingerprint does not establish stronger play.

## v44 (2026-10-15) — military improvements outside territory and surviving combat builders

The installed Gathering Storm rows permit Forts, Airstrips, Roman Forts,
Mountain Tunnels, Pa and Qhapaq Nan outside territory. The shared placement
query previously returned before considering any cityless tile. Carrying those
six permissions into placement deliberately reaches every controller,
including `AdvancedAi::legacy()`; this is a rules correction, not a gated AI
policy. Improvement ownership is independent of territorial ownership, as
Gathering Storm `CityBannerManager.lua:2800` reads with
`plot:GetImprovementOwner()`.

The first complete suite exposed a changed anchor. An external probe used the
unchanged five profiles and action hashing function against one compiled
engine. Disabling only the six new flags restored v43 exactly: **19,362
decisions and `0x0f0e_d009_a74c_279c`**. With the flags enabled it measured
**19,299 decisions and `0x4c66_8599_653d_1e2e`**. Three profiles were identical;
the first difference in each changed profile was a Legion building a Roman
Fort on neutral ground. An independent repeat agreed on every profile.

That investigation also found `do_improve` deleting every unit after its final
construction charge. Legions and Toa are land combat units with one build
charge (`Base/Assets/Gameplay/Data/Units.xml:787` and
`DLC/Expansion2/Data/Expansion2_Units_Major.xml:63`). The correction spends
their charge and movement while retaining the combat unit; civilian and
support builders still disappear when depleted. New production-path controls
verify both combat units survive their neutral forts and an exhausted Military
Engineer disappears while leaving a usable Airstrip. This shared correction
also applies to forts in owned territory.

The final probe measures **19,252 decisions and
`0x880c_b390_c0a3_3d00`**, replacing v43. Disabling the outside-territory flags
while keeping combat-builder survival measures **19,359 decisions and
`0x63e3_fde2_c0f5_c490`**, distinguishing the second shared correction. Two
independent runs agree on all profiles and both final fingerprints. The pin
records these deliberate rule changes; it does not establish stronger play
or a native Domination win.

## v45 (2026-11-09) — wonder sites respect resource discovery

#4815 corrects shared wonder placement. District sites already ignored a
strategic deposit the owner had not discovered; wonder sites vetoed it even
while the owner's observed board offered the site as resource-free. The new
deployment selection in #4805 exposed that mismatch: Chengdu repeatedly
ordered Petra over undiscovered Aluminum and the board refused it, losing
Production on an empty queue. Shipped `Resources.xml:214` reveals Aluminum
with Radio, and row 215 reveals Coal with Industrialization.

Wonder placement now uses the owner's resource visibility too. A revealed
strategic or luxury resource still blocks a new site. A wonder already placed
before discovery, including a paused build with saved progress at that site,
can resume and complete without destroying the deposit. This is a shared
engine correction used by every controller, including `AdvancedAi::legacy()`;
the legacy planning configuration and the five anchor profiles are unchanged.

The unchanged five-profile probe reproduces v44 exactly on the pre-fix engine:
**19,252 decisions / `0x880c_b390_c0a3_3d00`**. The corrected engine measures
**19,251 decisions / `0x791f_7a51_8002_0627`**. Comparing the actual action
streams finds the first difference on Pangaea seed 73: seat 1 places its Oracle
at `(10,7)`, over undiscovered Coal, instead of `(11,6)`. The first profile's
action count is unchanged; the six-major profile accounts for the one-action
reduction in the total. The existing test continues to enforce all five
profiles and the full fingerprint. This re-pin records the deliberate rules
boundary; it does not establish stronger play or a Native victory.

## v46 (2026-11-09) — meteor showers fall in every Gathering Storm game

#4896 removes a false gate from the shared engine. Meteor showers were tied to
the Apocalypse game mode, but `GranColombia_Maya.modinfo` loads
`GranColombia_Maya_Expansion2.xml` under `GranColombiaMaya_Expansion2`, so any
Gathering Storm game has them, and only the `*_MODE.xml` files wait on
`GAMEMODE_APOCALYPSE`. Live games with every mode verified off show Meteor Sites
in 42 of 110 games. Every controller, `AdvancedAi::legacy()` included, now plays
on a board where a meteor can fall.

The engine before this change measures v45's **19,251 decisions /
`0x791f_7a51_8002_0627`**. The corrected engine measures **19,571 decisions /
`0x0857_04aa_df50_a040`**. The legacy planning configuration and the five
anchor profiles are unchanged. The anchor is still pinned to the same five
profiles. This re-pin records a rules boundary and does not establish stronger
play.

## v47 (2026-11-09) — Barbarian camps belong to their shipped tribes

#4897 moves camps and their units onto the shipped `BarbarianTribes` rows. A
camp is a Naval, Cavalry or Melee tribe by what surrounds it, raises that
tribe's units, and never stands on a resource or a feature a camp cannot
occupy. Live games back the split: horse units appear 27 times beside horse
camps and twice elsewhere, and foot units 3 times beside them and 287 elsewhere.
Every controller, `AdvancedAi::legacy()` included, now plays against these
camps.

The engine before this change measures v46's **19,571 decisions /
`0x0857_04aa_df50_a040`**. The corrected engine measures **19,002 decisions /
`0xcbc8_700a_0df7_10f5`**. The legacy planning configuration and the five
anchor profiles are unchanged. The anchor is still pinned to the same five
profiles. This re-pin records a rules boundary and does not establish stronger
play.

## v48 (2026-11-09) — City-states run their shipped default kit

#4906 gives every city-state `MINOR_CIV_DEFAULT_TRAIT`: half Production
overall, +200% toward Builders, toward walls, and toward military units while
it has fewer than ten, and free Gold upgrades. Preslav's cavalry kit is gone,
as `RemoveData` deletes it, and it pays +2 Loyalty per Encampment line instead.
The Foreign Ministry bonus now covers every Suzerain city-state unit. Every
controller, `AdvancedAi::legacy()` included, now plays beside these city-states.

The engine before this change measures v47's **19,002 decisions /
`0xcbc8_700a_0df7_10f5`**. The corrected engine measures **18,765 decisions /
`0xaa6b_4e3a_f767_b9e9`**. The legacy planning configuration and the five

## v49 (2026-11-09) — City-state kits and Holy City pressure

#4914 corrects nine rules against the shipped rows. Every religion's Holy City
exerts four times the pressure (`RELIGION_SPREAD_HOLY_CITY_PRESSURE_MULTIPLIER`),
and Jerusalem makes each Holy Site count as one. Cardiff pays Power per harbor
building, levy prices follow game speed, Sumeria levies at half price, and
Tamar's Envoys count double at a city-state of her faith. Wolin pays Great
General or Admiral points by the killer's class, Auckland reads the suzerain's
own era, and Bandar Brunei pays per owned Trading Post on the route. Every
controller, `AdvancedAi::legacy()` included, now plays under these rules.

The engine before this change measures v48's **18,765 decisions /
`0xaa6b_4e3a_f767_b9e9`**. The corrected engine measures **18,828 decisions /
`0xd90f_0e2b_1eab_6f7a`**. The legacy planning configuration and the five
anchor profiles are unchanged. The anchor is still pinned to the same five
profiles. This re-pin records a rules boundary and does not establish stronger
play.

## v50 (2026-11-10) — city majorities and followers follow the rows the host shows

A rules correction in `src/game/religion.rs`, read off the city banner rows a
live Deity game exported (civvis-20261110T031523Z, 1,493 city-turns;
`DLC/Expansion2/UI/CityBanners/CityBannerManager.lua:1938-1950`). Civ VI seats
every Citizen among a city's faiths and its religionless Citizens by the
largest-remainder split of `Population * Pressure / total Pressure`, and the
faith with the most followers is the majority from half the Citizens up
(exactly half only when the religionless half does not out-press it). CIVVIS
rounded each faith's followers on its own and asked for more than half of all
Pressure: it agreed with the host's `GetMajorityReligion()` on 1,363 of those
city-turns and the corrected rule on all 1,493. Every controller,
`AdvancedAi::legacy()` included, now plays under the corrected majorities.

The engine before this change measures v49's **18,828 decisions /
`0xd90f_0e2b_1eab_6f7a`**. The corrected engine measures **18,801 decisions /
`0xcedd_2626_df03_b554`**. The legacy planning configuration and the five
anchor profiles are unchanged. The anchor is still pinned to the same five
profiles. This re-pin records a rules boundary and does not establish stronger
play.

## v51 (2026-11-10) — Tribal Villages follow AddGoodies and starts keep the wonder buffer

#4904 moves two map rules onto the shipped scripts. `AddGoodies` now places the
Tribal Villages last, one per 128 plots walked on a coin flip, off resources and
clear of every start by `GoodyRange` 3. A start site now refuses a Natural Wonder
at exactly the buffer distance, as `__NaturalWonderBuffer` does. Live games back
the village rule: 193 villages in 47 games, none on a resource and none nearer
than 3 to another. Terrain is unchanged, but villages and the camps that avoid
them moved. Every controller, `AdvancedAi::legacy()` included, now plays on
these worlds.

The engine before this change measures v50's **18,801 decisions /
`0xcedd_2626_df03_b554`**. The corrected engine measures **18,921 decisions /
`0xc0d7_2582_ba49_717e`**. The legacy planning configuration and the five
anchor profiles are unchanged. The anchor is still pinned to the same five
profiles. This re-pin records a rules boundary and does not establish stronger
play.

## v52 (2026-11-10) — a Builder works on bare ground

A rules correction in `Game::valid_improvements` (`src/game/city.rs`). The
simulator let a Builder build over a different improvement, and the host
refuses it: across 101 live logs, 98 such orders failed and 7 worked
(`docs/eval/2026-09-22-strategic-improvement-replacement.md` found the same
refusal). An improved tile now offers nothing, except the improvement that
connects a strategic deposit the current one does not, which the agent performs
as `REMOVE_IMPROVEMENT` and then the build. Every controller,
`AdvancedAi::legacy()` included, now plays under the corrected offer.

The engine before this change measures **18,921 decisions /
`0xc0d7_2582_ba49_717e`**. The corrected engine measures **18,761 decisions /
`0x9604_d47e_0940_3530`**. The legacy planning configuration and the five
anchor profiles are unchanged. This re-pin records a rules boundary and does
not establish stronger play.

## v58 (2026-12-12) — count Tourism from eligible sources

The shared game used to add 15% of every city's Culture to its Tourism.
Ordinary Culture counts toward domestic tourists. Great Works, Wonders,
parks and eligible improvements have their own Tourism rules. The change
removes the extra amount from the empire total and the tile breakdown.
No live observation, controller setting or anchor profile changed.

I replayed the five profiles with just the Tourism change and hashed the
serialized actions again. The old run reproduced **18,229 decisions /
`0x5d64_96d0_4dbf_f564`**. The corrected run gave **18,296 decisions /
`0xe30d_69f3_2190_79bc`**. In profile order the first 620, 1,783, 2,317,
2,117 and 1,602 actions matched. Every first difference involved an Open
Borders trade, which changes Tourism pressure. The duel, for instance,
switched from offering to requesting access. This records a change to
the economy shared by all controllers. It says nothing about win rates.

## v59 (2026-12-12) — respect the Monopolies and Corporations setting

The five profiles use standard Gathering Storm. The host loads the
Monopolies and Corporations rules only when that mode is enabled.
Granting those bonuses in ordinary games changed Gold balances, Tourism
and Era Score. The shared rules now consult the mode before paying bonuses,
awarding moments or offering the associated improvements and projects.

I replayed the five profiles with just the mode correction and hashed
their serialized actions. The reference reproduced **18,296 decisions /
`0xe30d_69f3_2190_79bc`**. The corrected engine gave **17,934 decisions /
`0xe4d9_1880_8f43_0d36`**. In profile order the first 365, 778, 793,
1,577 and 680 actions matched. The first differences were two Builder
purchases, a Trader purchase and two Monument purchases. In each case
the corrected seat moved a unit instead. The profiles and legacy planner
are unchanged. This measures a rules change and gives no win estimate.

## v60 (2026-12-12) — City Centers retain permanent features

`Game::found_city_for` used to clear every feature. In the Gathering Storm
`Features` table only Woods, Rainforest and Marsh have `Removable = 1`.
In 1,472 recorded foundations the host retained all 148 floodplains, 12
geothermal fissures and seven volcanic soils. The same rule now applies to
every seat, including `AdvancedAi::legacy()`.

With the old founding rule, the settlement planning changes reproduced
the previous **17,934 decisions / `0xe4d9_1880_8f43_0d36`**. Changing only
the shared founding rule reproduced the full change byte for byte,
**17,773 decisions / `0x97c4_ddd5_53b2_7ed1`**. The profiles and legacy
planner are unchanged.

The revised game on seed 31337 reaches a levy by seat 3 at action 1,808.
The maintenance exemption from #7100 changes the price of two trades,
at actions 2,026 and 2,249. Charging for levied units again in a comparison
build restored every action of the earlier v60 run
(`0xe8f6_e198_3d5a_a7d2`).

| Seed | Old decisions | New decisions | First differing action (one-based) | Retained feature |
|---|---:|---:|---:|---|
| 73 | 855 | 855 | — | — |
| 31337 | 2,342 | 2,340 | 431 | Grassland floodplains at Athens and Memphis |
| 95000000 | 3,468 | 3,575 | 204 | Geothermal fissure at Rome, grassland floodplains at Thebes |
| 424242 | 8,156 | 7,890 | 3,052 | Grassland floodplains at Sparta |
| 8675309 | 3,113 | 3,113 | — | — |

## v61 (2026-12-12) — Serfdom retires Ilkum

Gathering Storm's `ObsoletePolicies` table retires Ilkum at Serfdom and
both Serfdom and Bastions at Public Works. Both later economic cards give
new Builders two additional charges. The shared rules now reflect those
three retirements and the grant from Public Works.

On seed 424242, seat 4 slots Feudal Contract at action 6,753 where
it used to slot the obsolete Ilkum. The other four streams are identical.
The same five profiles and frozen planner go from **17,773 decisions /
`0x97c4_ddd5_53b2_7ed1`** to **17,773 decisions /
`0x4425_764e_5417_62f1`**.

## v62 (2026-12-12) — a resource starts paying on discovery

A citizen in Xi’an worked the same Plains tile for 1 Food and 1 Production
on turns 7 and 8, then 2 of each when Animal Husbandry revealed Horses on
turn 9. The city now prices the ground using its owner's discoveries. An
observer who already sees the deposit cannot make the city earn it sooner.

The five profiles with the same legacy planner move from **17,773
decisions / `0x4425_764e_5417_62f1`** to **17,031 decisions /
`0x4249_0366_10f8_2d8c`**. The first different actions on seeds 73,
31337, 95000000, 424242 and 8675309 are respectively 196, 178, 163,
324 and 131. The same build with the earlier Builder policy rules produced
the same 17,031 actions. This change comes from city income and citizen
assignments.

## v63 (2026-12-12) — a Eureka keeps the Science earned at the time

In `civvis-t11-20261212T012206Z`, Nanotechnology had 515 Science banked
on turn 150 at a cost of 1,293 and still had 515 on turn 174 at a cost
of 862. The engine now prices the grant in the world era when it fires
and keeps that amount through later changes of price.

On seed 31337 Egypt earns 32 Science toward Bronze Working by turn 41
at a cost of 80. On turn 67 that technology costs 64. Keeping the 32
instead of recomputing 25.6 brings Archery forward at action 2,002.
On 95000000 and 424242 the same repricing affected Iron Working and
Masonry. Their first different actions are 2,373 and 2,743. On 8675309
China's mid-research Shipbuilding Eureka pays half of 240 instead of
half of the base 200. Masonry opens at action 865. Seed 73 is unchanged.

The same five profiles and frozen planner move from **17,031 decisions /
`0x4249_0366_10f8_2d8c`** to **17,085 decisions / `0x60d7_e1cf_30b1_23fc`**.

## v64 (2026-12-13) — worship buildings are built with Production

Our rules marked all nine worship buildings `purchase_only`, the
Civilization V rule. Civilization VI sets `MustPurchase` on none of them,
and the host's production menu offers the Mosque at 190 Production. A city
can now build its religion's worship building with Production as well as
buy it with Faith. Every controller's generic production choice reaches
it, `AdvancedAi::legacy()` included, once a founder's religion holds a
Worship belief.

The five profiles with the same legacy planner move from **17,085
decisions / `0x60d7_e1cf_30b1_23fc`** to **17,084 decisions /
`0x1917_804f_e6f1_d8d1`**. The legacy planning configuration and the
five anchor profiles are unchanged. This re-pin records a rules boundary
and does not establish stronger play.

## v74 (2026-12-14) — Religious units scale per copy and unit purchases round down to five

`GameplayDB.Units` sets `COST_PROGRESSION_PREVIOUS_COPIES` on all four
religious units (`UNIT_MISSIONARY` Cost 75 / Param1 6, `UNIT_APOSTLE`
200 / 15, `UNIT_INQUISITOR` 75 / 6, `UNIT_GURU` 120 / 12), and
`GameplayDB.GlobalParameters` sets `PURCHASE_DIVISOR = 5` across unit
purchases after speed-scaled Production truncation, conversion and
discounts. CIVVIS previously stored `missionary` at 100, never scaled
any of the four religious units per copy, rounded down to five only on
Traders and Nihang, applied Monumentality's 30% Builder/Settler
discount only to Faith (not Gold), and applied Holy Order to Inquisitors
and Gurus as well as Missionaries and Apostles.

All eleven scaling unit rows are now data-driven from `data/units.json`
and audited by `tools/civ6_fidelity.py`, all unit purchases round down
to five after discounts (matching live Online quotes such as Builders
100/105/115/120/130, Missionaries 70/80/85/110, Apostles 200/210/230/240,
Inquisitors 70/80/85/90, and Slingers 65), and Monumentality / Holy
Order match their `ModifierArguments`. Because these are engine pricing
rules, every simulated game that buys scaling or discounted units
changes, `AdvancedAi::legacy()` included.

The engine before this change measures **17,417 decisions /
`0xabb4_1d2a_f4a0_98f1`**. The corrected engine measures **17,494
decisions / `0xaa5e_847c_f6a5_aa41`**. The legacy planning configuration
and the five anchor profiles are unchanged. This re-pin records a rules
boundary and does not establish stronger play.

## v73 (2026-12-14) — A barbarian scout takes the walker beside it

The engine's barbarian scout phase (`Game::barbarian_scout_phase`,
`src/game/barbarians.rs`) moved its recon by `relocate`, which has no
capture hook, so a native barbarian scout walked past an undefended Settler
or Builder standing next to it. Civilization VI's barbarian scouts take
them: run civvis-20260828T122324Z shows one scout taking four Settlers by
turn 35, and the live ledger still files 5 of its 152 Deity captures since
2026-12-01 under `barbarian-scout`. A scout beside an undefended Settler
(first) or Builder on passable land now steps onto it through
`resolve_entered_units` before it searches or reports. The scout phase is
engine, not controller, so every world with barbarians changes,
`AdvancedAi::legacy()`'s included.

The engine before this change measures **17,247 decisions /
`0xd2fe_6754_7404_23af`**. The corrected engine measures **17,417
decisions / `0xabb4_1d2a_f4a0_98f1`**, the value CI measured for this
branch (run 49190978616). The legacy planning configuration and the five
anchor profiles are unchanged. This re-pin records a rules boundary and
does not establish stronger play.

## v72 (2026-12-13) — Barbarians know what half the majors know

`Base/Assets/Gameplay/Data/GlobalParameters.xml:68` ships
`<Replace Name="BARBARIAN_TECH_PERCENT" Value="50" />`. The engine gave the
camps the first half, in research order, of the leading major's technology
count. In 90 live Deity games (`civvis-t11-20261208T170342Z` to
`civvis-t12-20261213T182324Z`), 392 Barbarian units were first sighted on a
turn when every major's technologies were on the row. 387 of them needed a
technology that three or more of the six majors knew. The old reading admits
83 (`tools/civ6_barbarian_field.py`, `docs/FIDELITY.md`). A technology is now
the Barbarians' once half the living majors know it.

The Deity barbarian rung also gains the clock of a live Deity table
(`barb_field_techs`). The anchor's Barbarians play the default Emperor rung,
which carries none, so the clock does not reach these games.

Three of the five Standard-speed profiles change. The first changed actions
are

* 73, action 645. Seat 1's unit 48 attacks the tile at (4, 5) in place
  of (3, 4).
* 95000000, action 1,902. Seat 2 moves unit 119 to (8, 10) where it had
  moved unit 118.
* 424242, action 4,551. Seat 2's unit 152 moves to (21, 15) in place of
  (23, 14).

Seeds 31337 and 8675309 play the same actions throughout. The profiles and
the legacy planner are unchanged. The ordered logs go from
**17,232 decisions / `0xef1a_df45_278e_7e72`** to
**17,247 decisions / `0xd2fe_6754_7404_23af`**.

## v71 (2026-12-13) — Different origins can serve the same destination

On v70, only seed 424242 changes. At the start of turn 115 the Aztecs
have routes from city 109 to 38 (ending this turn) and from 38 to 45
(ending on turn 132). The first changed decision is action 6,806. Trader
276 in city 109 chooses 45 in place of 38. Both 38 → 45 and 109 → 45
are active at the start of turn 116. These are distinct city pairs, as in
the Firaxis offers and active routes for Lisbon and Porto to Funchal in
`civvis-t11-20261211T062319Z` on turn 111.

That profile runs for 7,306 decisions in place of 7,308. The four other
action streams are unchanged. The legacy configuration stays fixed.
The five profiles move from **17,234 decisions / `0x4357_da98_95f1_e3d1`**
to **17,232 decisions / `0xef1a_df45_278e_7e72`**.

## v70 (2026-12-13) — Whole points from Eurekas and Inspirations

In the stock games, Scientific Theory at 372 pays 146 Science
(`civvis-t11-20261206T134125Z`, t129). Write its base award of 148
as 101/256 of the price, then drop the fraction after applying any
recipient bonuses. The host preserves fractional progress already
earned. Its prices are whole points after speed and era adjustments.

The five Standard-speed profiles keep their prices. Smaller boost
awards can move a completion by a turn. The first action changes are

* 73, action 772. Egypt enters t60 with 99.07 Culture on Drama and
  Poetry, down from 102.07. It chooses Free Inquiry without first
  selecting Theology.
* 31337, action 341. Foreign Trade pays 15 Culture instead of 16.
  Rome has 39.4 of 40 on t17 and fortifies unit 40 before taking
  Early Empire.
* 95000000, action 334. The same gap leaves Rome at 39.4 of 40 on
  t16. Unit 2 moves before the next civic choice.
* 424242, action 631. China's Sailing boost pays 24 instead of 25.
  It enters t19 with 46 on Sailing and queues a Builder before
  choosing Animal Husbandry.
* 8675309, action 359. After a smaller Sailing grant, China has 16
  on Pottery entering t19, down from 17. Unit 8 moves before
  Irrigation is chosen.

The legacy planner and profiles are unchanged. The ordered logs go from
**17,373 decisions / `0xbe73_3602_3511_e73d`** to
**17,234 decisions / `0x4357_da98_95f1_e3d1`**.

## v69 (2026-12-13) — A Settler can leave and its city regrow in one turn

The host in `civvis-t11-20261212T012206Z` leaves its capital at
population 2 with one Food when a Settler appears at t12. It had seven
stored and one surplus at t11. The Settler spent a citizen, then the
smaller city needed seven to regrow. Banking against twelve before
paying for the unit would have left population 1 and eight Food.

The same order changes the Food and worker assignments in all five
Standard-speed anchor games. The first changed actions are as follows.

* 73, action 276. Rome's t20 Settler leaves 11 Food after regrowth
  instead of 3. Rome reaches three citizens on t24 and chooses Early
  Empire on t27 before moving unit 28.
* 31337, action 618. Xian's t24 Settler leaves two citizens and three
  Food instead of one citizen and 15. On t29 China chooses Early Empire
  before moving unit 60.
* 95000000, action 897. Xian likewise regrows at t24. By t37 it has 52
  Production on its Monument instead of 49, earns nine per turn and
  selects a Settler before unit 71 improves a Mine.
* 424242, action 676. At t20 Uruk has two citizens with two Food after
  its Settler instead of one with 15. Sumeria chooses Early Empire
  before moving unit 79.
* 8675309, action 542. Xian has ten Food after its Settler on t22
  instead of one, reaches three citizens at t27 and chooses Shipbuilding
  at t28 before unit 60 improves a Mine.

The profiles and legacy planner are unchanged. The ordered logs go from
**17,166 decisions / `0x449d_3cbe_9cd5_2de1`** to
**17,373 decisions / `0xbe73_3602_3511_e73d`**.

## v68 (2026-12-13) — Happiness and city growth bonuses add before Housing

The city's Food bank uses the host's growth increments of 1/256.
At turn 27 of `civvis-t11-20261212T002226Z`, Fertility Rites and
Displeased Happiness yield (256 + 25 − 38) / 256 before Housing and
Loyalty. Six surplus Food add 5.6953125 to the bank. The old product
of the bonuses paid 5.61. This shared rule changes two of the five
Standard-speed legacy action logs.

* On 95000000, Chengdu reaches population 3 on turn 49 with 0.03125
  Food left. The old bank was just shy of 24 until turn 50. The extra
  1.2 Production lets Chengdu finish its Theater Square one turn earlier.
  At action 2,099 it requests a Warrior before Luoyang.
* On 424242, Memphis grows on turn 95 with 0.16015625 Food left,
  where the old bank held 43.81 of 44. The extra half Science brings
  Horseback Riding home a turn earlier. At action 5,232 Egypt starts
  Currency before moving unit 175.

The other three ordered logs are identical. With the same planner and
profiles, **17,123 decisions / `0x349c_4164_fbad_2f23`** become
**17,166 decisions / `0x449d_3cbe_9cd5_2de1`**.

## v67 (2026-12-13) — Traders cost more as the empire advances

The Gathering Storm Units rows for the Trader and Nihang specify
`COST_PROGRESSION_GAME_PROGRESS` with a maximum of 400 percent of base
cost. At 35 technologies and 27 civics on turn 128 of
`civvis-t11-20261212T012206Z`, the host quoted 47 Production and 185 Gold
for a Trader at Online speed. The simulator used to charge 20 and 80.
On a mirrored board the host's purchase offer still takes precedence.

Comparing the ordered actions of the same five legacy games, all five
first differences follow Trader payments.

* On 73, Rome spends 44 Production on its Trader. Its Slinger now has 34
  of 35 instead of 38, so the Warrior order at action 409 waits.
* On 31337, Rome has 41 of 43. At action 685 a different city starts a
  Slinger while Rome finishes its Trader.
* On 95000000, Athens has 40 of 43 and delays the Builder at action 1,133.
* On 424242, China pays 180 Gold for a Trader instead of 160. Chengdu's
  Monument purchase at action 1,491 waits one turn.
* On 8675309, Chengdu has 48.6 of 52 and delays the Monument at action
  1,124.

The planner and profiles are unchanged. The total moves from **17,362
decisions / `0x6c75_e65b_e5dc_65c2`** to **17,123 decisions /
`0x349c_4164_fbad_2f23`**.

## v66 (2026-12-13) — An Inspiration keeps its earned Culture

Gathering Storm reprices a civic as the world advances
(`Expansion2_GlobalParameters.xml`). Its existing progress survives.
In `civvis-t11-20261207T003440Z`, Digital Democracy was boosted on turn
144 in world era 6. When selected on turn 184 in era 8, the host showed
717 Culture. Pricing the boost at selection would give 480. Pricing it
when earned gives 720. The live mirror now uses the reported progress
when available and the simulator keeps the grant until selection.

On four profiles Craftsmanship cost 40 when inspired and 32 by the time
it was chosen. Rome and Sumeria keep 16 Culture and China keeps 20.
Repricing the grants would have reduced them to 12.8 and 16. The first
changed action in each game is choosing State Workforce one turn sooner.
Rome does so at action 2,033 on 31337 and 1,901 on 95000000, Sumeria
at 3,006 on 424242 and China at 2,300 on 8675309. All 796 actions on
seed 73 are unchanged.

The same five profiles and planner move from **17,356 decisions /
`0x0d56_0ed8_b26b_549d`** to **17,362 decisions / `0x6c75_e65b_e5dc_65c2`**.

## v65 (2026-12-13) — Revelation retires when Greece earns its Prophet

The Gathering Storm `ObsoletePolicies` row for Revelation names the Great
Prophet class. A player who has earned a Prophet cannot earn another.
The engine now removes that player's Revelation when the Prophet arrives.
Other classes retire their cards when the last person is taken. Civic
successors also retire old cards as soon as the civic is completed.

The first changed decision on three profiles is Greece filling the newly
vacant wildcard with Colonization just before founding a religion. It
happens at action 2,010 on 31337, 3,187 on 424242 and 1,935 on 8675309.
Seeds 73 and 95000000 play the same actions throughout.

The same five profiles and frozen planner move from **17,084 decisions /
`0x1917_804f_e6f1_d8d1`** to **17,356 decisions / `0x0d56_0ed8_b26b_549d`**.

## v53 (2026-11-10) — volcanoes, fissures, seams, lakes and Woods follow the shipped map scripts

A rules correction in map generation (`src/mapgen.rs`, `src/mapgen/lakes.rs`),
read from `DLC/Expansion2/Maps/Utility`. `AddTerrainFromContinents` now sets the
volcano budget and raises Mountains and Hills along continent seams, the fissure
half of `AddFeaturesFromContinents` runs after the Natural Wonders, no world
starts with Volcanic Soil, Marsh and Woods roll against 450, and each script
keeps its own large-lake budget. Every seeded world is redrawn, so every
controller, `AdvancedAi::legacy()` included, now plays on the corrected maps.
`docs/FIDELITY.md` has the table.

The engine before this change measures **18,761 decisions /
`0x9604_d47e_0940_3530`**. The corrected engine measures **19,739 decisions /
`0x89ea_660b_d416_d1c8`**. The legacy planning configuration and the five
anchor profiles are unchanged. This re-pin records a rules boundary and does
not establish stronger play.

## v54 (2026-11-16) — forest and jungle fires break out, spread and regrow

A rules addition in `src/game/fires.rs`, read from
`DLC/GranColombia_Maya/Data/GranColombia_Maya_Expansion2.xml`, which every
Gathering Storm game loads with every game mode off. A fire breaks out at the
shipped 4, 6, 10 or 15 per class per game (`--disasters 1..4`), burns two turns,
lies burnt four and regrows richer, spreads into its own feature, kills
civilians, damages other units and pillages what was built; no city is founded
on burning or burnt ground. Every controller, `AdvancedAi::legacy()` included,
now plays on a board where woods and rainforest can burn. `docs/FIDELITY.md`
has the rows and the live measurements.

The engine before this change measures **19,739 decisions /
`0x89ea_660b_d416_d1c8`**. The corrected engine measures **19,866 decisions /
`0xf971_70e9_be13_b1e2`**. The legacy planning configuration and the five
anchor profiles are unchanged. This re-pin records a rules boundary and does
not establish stronger play.

## v55 (2026-11-22) — the shipped world types are drawn by the shipped map scripts

A rules correction in map generation (`src/mapgen/shipped/`, `src/mapgen/stock.rs`,
`src/mapgen/cliffs.rs`), read from `DLC/Expansion2/Maps` and
`Base/Assets/Maps/Utility`. Continents, Pangaea, Small Continents, Islands,
Inland Sea and Lakes take their land, relief and climate from a port of the
game's own scripts on every board from Duel up, cliffs follow `AddCliffs` on
every world type at those sizes, and a start on such a board keeps the shipped
standoff from a Natural Wonder when its region runs out of candidates. Two of the five anchor
profiles are Duel-sized or larger (44x28 Continents and 54x34 Pangaea), so
every controller, `AdvancedAi::legacy()` included, now plays those two on the
script's worlds; the three boards under Duel are unchanged. `docs/FIDELITY.md`
has the table and the check against the scripts themselves.

The engine before this change measures **19,866 decisions /
`0xf971_70e9_be13_b1e2`**. The corrected engine measures **19,889 decisions /
`0xc8df_373e_53a3_f7b8`**. The legacy planning configuration and the five
anchor profiles are unchanged. This re-pin records a rules boundary and does
not establish stronger play.

## v56 (2026-11-29) — technologies and civics cost Gathering Storm's era rule

A rules correction in `Game::tech_cost` and `Game::civic_cost` (`src/game.rs`),
read from `DLC/Expansion2/Data/Expansion2_GlobalParameters.xml`:
`TECH_COST_PERCENT_CHANGE_BEFORE_GAME_ERA` -20 and `..._AFTER_GAME_ERA` +20
(lines 244/246), and the same `CIVIC_` pair (48/50). A technology or civic from
an era before the world era costs 80% of its speed-scaled base, and one from a
later era 120%, at any distance. The live host's `research_quotes` show exactly
that on 1,035,949 quotes from 53 ladder games (#6141). Every controller,
`AdvancedAi::legacy()` included, now researches at the host's prices from the
first era on, so the anchor's games move. #6138's Future-tree correction, merged
just before, left them unchanged: it passed this test on its own, and the
anchor's games never reach the Information era.

The engine before this change measures **19,889 decisions /
`0xc8df_373e_53a3_f7b8`**. The corrected engine measures **19,905 decisions /
`0x4b96_aeb3_6673_f595`**, the value CI measured for this branch (run
46233254935). The legacy planning configuration and the five anchor profiles
are unchanged. This re-pin records a rules boundary and does not establish
stronger play.

## v57 (2026-12-06) — rivers, sea ice, lowlands and resources follow the shipped map utilities

A rules correction in map generation (`src/mapgen/rivers.rs`, `ice.rs`,
`lowlands.rs`, `resources.rs`, `rows.rs`), read from
`DLC/Expansion2/Maps/Utility`: `RiversLakes.lua`, `FeatureGenerator.lua`,
`CoastalLowlands.lua` and `ResourceGenerator.lua`. A river takes the script's
turn-by-turn course and its four passes, sea ice grows in from the two edge
rows, the low shore is the script's scored top 45%, and resources are placed
by class, luxuries four to a continent and every strategic on every continent,
in place of a 13% roll on each tile and a strategic quota. These passes run on
every world type, so every controller, `AdvancedAi::legacy()` included, now
plays all five anchor profiles on different ground. `docs/FIDELITY.md` has the
table and the script lines.

The engine before this change measures **19,905 decisions /
`0x4b96_aeb3_6673_f595`**. The corrected engine measures **18,229 decisions /
`0x5d64_96d0_4dbf_f564`**. The legacy planning configuration and the five
anchor profiles are unchanged. This re-pin records a rules boundary and does
not establish stronger play.

## v58 (2026-12-17) — military strength counts what the live host counts

A rules correction in `Game::military_power` (`src/game.rs`). A unit counts
its stronger rating, melee or ranged, and a Corps or Army its formation bonus
(+10, +17), each scaled by health, and the treasury adds 0.0835 of its Gold
(`MILITARY_TREASURY_SHARE`). This is the figure the live host reports for
every major: fitted on 2,173 turns of our own seat in 6-player Deity games,
the median miss falls from 18.4% (melee strength alone) to 1.8%. Every
controller reads this figure in its war, peace and agenda gates, the
anchor's `AdvancedAi::legacy()` included, so all five anchor profiles move.
A live seat already read the host's figure (`observed_military_power`); the
change reaches only the simulator.

The engine before this change measures **17,494 decisions /
`0xaa5e_847c_f6a5_aa41`**. The corrected engine measures **17,414 decisions /
`0x06bf_25a7_3ed8_282f`**, the value CI measured for this branch (run
50117912081). The legacy planning configuration and the five anchor profiles
are unchanged. This re-pin records a rules boundary and does not establish
stronger play.

## v59 (2026-12-23) — an Art Museum pays by artist and themes by type

A rules correction in `Game::great_work_extras` (`src/game/art_museum.rs`),
read from `Building_GreatWorks` and `GreatWorks` and measured on live games
(`docs/FIDELITY.md`, "what an Art Museum pays"). A further work by an artist
already in the museum pays 1 Culture and 1 Tourism, a museum is themed by three
works of one type by three artists and not by three of one era, and seven
people's works carry more than their kind. City yields are shared by every
controller, the anchor's `AdvancedAi::legacy()` included.

The engine before this change measures **17,734 decisions /
`0x382d_336b_6636_b8be`**. The corrected engine measures **17,735 decisions /
`0x79e8_1c79_2c4e_3c2a`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v60 (2026-12-23) — leaders' own trade routes

A rules addition, `src/game/trade_routes/leader_routes.rs`: ten leaders and
civilizations are paid for routes as the shipped `TraitModifiers` rows say
(`docs/FIDELITY.md`, "Leaders' own trade routes"). City yields are shared by
every controller, the anchor's `AdvancedAi::legacy()` included. Egypt plays in
all five anchor profiles, and Cleopatra now has 4 Gold from each route abroad.
None of the other civilizations in them has a new rule: with hers alone taken
out, the old pin holds.

The engine before this change measures **17,735 decisions /
`0x79e8_1c79_2c4e_3c2a`**. The corrected engine measures **18,044 decisions /
`0x9243_c7b9_7f6f_4131`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v61 (2026-12-23) — combat strengths match the host's previews

A rules correction in the shared combat code (`src/game/leader_combat.rs`,
`matchup_bonus`, `unit_ranged_strength`, `wounded_penalty`), measured on 6,603
logged strikes (`docs/FIDELITY.md`, "What the host's combat previews say").
Every controller fights by it, the anchor's `AdvancedAi::legacy()` included:
wounds round halves down, promotions that name only an opponent count on
defense, Diplomatic Visibility counts between major civilizations only, and
city-states' units have nothing for Envoys. Leaders' own traits replace the
flat strength seven civilizations carried.

The engine before this change measures **18,044 decisions /
`0x9243_c7b9_7f6f_4131`**. The corrected engine measures **17,749 decisions /
`0x61e8_0d74_61ad_017b`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v75 (2026-12-23) — a blow is the host's

A rules correction in the shared combat code (`src/game.rs`: `blow_scale`,
`damage`, `wounded_penalty`, `settle_melee`), measured on the same logs
(`docs/FIDELITY.md`, "The host's blow"). A blow is a whole number from 24 to 35
times 1.04 for each point of strength between the two, not 30 times e^0.04 with
an even spread of a fifth; a wound takes a tenth of a point per hit point; a
melee that would kill both sides kills one. Every controller fights by it, the
anchor's `AdvancedAi::legacy()` included.

The engine before this change measures **17,749 decisions /
`0x61e8_0d74_61ad_017b`**. The corrected engine measures **17,793 decisions /
`0x11ab_e0bc_d4e8_d9f5`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v76 (2026-12-23) — build times follow the host

A rules correction in what a city puts into a build (`src/game.rs`:
`item_prod_mult`; `src/game/leader_production.rs`), measured on the work that
landed in 60 logged games (`docs/FIDELITY.md`, "What a city puts into a build").
Of the civilizations the anchor plays only Egypt has a row that changed: +15%
toward districts on a river, as well as the wonders it already had. The golden
To Arms! and Heartbeat of Steam reach whichever seat earns them.

The engine before this change measures **17,793 decisions /
`0x11ab_e0bc_d4e8_d9f5`**. The corrected engine measures **17,484 decisions /
`0xd4c2_85f3_4a1e_a59b`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v77 (2026-12-23) — unmet land in sight makes contact

A rules correction in who has met whom (`src/game/visibility.rs`: the contact
scan), measured on 222 logged games (`docs/FIDELITY.md`). Any tile an unmet
empire owns now introduces it; the engine asked for a unit or a City Center.
Every seat meets others by it, the anchor's included.

The engine before this change measures **17,484 decisions /
`0xd4c2_85f3_4a1e_a59b`**. The corrected engine measures **17,534 decisions /
`0x7b58_7c2e_b135_4c18`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v78 (2026-12-24) — mixed-road movement pricing and embark/disembark pre-clamp

A rules correction in unit movement (`src/game/movement.rs`,
`src/game/actions.rs`, `src/game/pathfinding.rs`, `src/game/combat.rs`),
grounded in `Routes.xml`, `GlobalParameters.xml`, `Districts.xml`, and
single-step telemetry across five captured live games. Mixed-road steps now pay
the slower connected route (`origin.road.min(tile.road)`), shore transitions
pre-clamp remaining movement to the destination domain's max movement before
subtracting step cost, and `FreeEmbark` waives the embark surcharge only when
embarking from a facility. Every seat moves by these rules, the anchor's
included.

The engine before this change measures **17,534 decisions /
`0x7b58_7c2e_b135_4c18`**. The corrected engine measures **17,536 decisions /
`0xc1a4_b88a_1945_ada9`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v79 (2026-12-24) — a Missionary stopped by a rival faith has no Movement left

A rules correction in zone of control (`src/game/zone_of_control.rs`:
`stop_unit_by_zoc`), measured on 28 live games (`docs/MECHANICS.md`, "Combat and
zone of control"). A Missionary or Guru that steps beside a rival faith's
spreader now loses its remaining Movement, as civilians do; an Apostle or
Inquisitor, which can start theological combat, keeps it. Every seat's
spreaders move by it, the anchor's included.

The engine before this change measures **17,536 decisions /
`0xc1a4_b88a_1945_ada9`**. The corrected engine measures **17,538 decisions /
`0x5551_a860_50f1_512d`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v80 (2026-12-24) — a Barbarian ship takes nothing on land

A rules correction in what an outpost's scout may capture
(`src/game/barbarians.rs`: `barbarian_scout_prize`). A naval camp's Galley
scouts too, and it took a Builder or Settler standing on the shore by sailing
onto the land tile. A ship now takes nothing there; a scout on foot still does.
The anchor's civilians stand on the same shores as everyone's.

The same change draws a random free technology or civic from the nodes the
player could research (`src/game/boosts.rs`: `complete_random_nodes`). No such
grant happens in the anchor's five profiles, so it moves nothing here.

The engine before this change measures **17,538 decisions /
`0x5551_a860_50f1_512d`**. The corrected engine measures **17,568 decisions /
`0x4d81_d5bb_e9f8_d478`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v81 (2026-12-24) — religion, borders, Envoys and unpaid fuel at the measured rates

Four rules corrections, each measured over 342 live games (`docs/FIDELITY.md`).
Religious pressure (`src/game/passive_pressure.rs`) and Influence
(`src/game/influence.rs`) now scale by game speed; a border tile costs
`10 + (6n)^1.3` Culture, scaled too, and counts only the tiles Culture took
(`src/game/border_price.rs`); a unit short of fuel loses the unpaid share of 20
Strength (`src/game/fuel_shortage.rs`). Every seat plays by them, the anchor's
included.

The engine before this change measures **17,568 decisions /
`0x4d81_d5bb_e9f8_d478`**. The corrected engine measures **16,249 decisions /
`0x0e4f_36f4_e753_47b2`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v82 (2026-12-24) — a village teaches the earliest era first

Four rules corrections, three of them in what a tribal village gives
(`src/game/goody_huts.rs`). Its free Eurekas and Inspirations come from the
earliest era that still has a boost to give, not from the whole tree. Its free
unit no longer stands on the finder's tile when that layer is full. A reward's
opening turn shrinks with the game speed. The fourth drops the policy card of a
slot lost with a Wonder's city (`src/game/city_capture.rs`) and keeps the cards
that still fit (`src/game/congress.rs`). The anchor's scouts enter the same
villages as everyone's.

The engine before this change measures **16,249 decisions /
`0x0e4f_36f4_e753_47b2`**. The corrected engine measures **16,248 decisions /
`0xa83a_fa6a_ec4d_9894`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v83 (2026-12-24) — a Wonder teaches China something of its own era

A rules correction (`src/game/leader_grants.rs`: `wonder_teaches_china`). A
Wonder China finishes brings a random Eureka and a random Inspiration of that
Wonder's era (`TRAIT_CIVIC_BOOST_WONDER_ERA`,
`TRAIT_TECHNOLOGY_BOOST_WONDER_ERA`). One of the anchor's seats plays China.

The same change (#9187) gives Phoenicia, Sweden, Lincoln and Byzantium rows they
lacked and corrects the Statue of Liberty, Stonehenge, the Chancery and units on
a Fort. None of those moved the anchor when it was taken apart on v81's engine:
with China's rule alone switched off it measured v81's pair.

The engine before this change measures **16,248 decisions /
`0xa83a_fa6a_ec4d_9894`**. The corrected engine measures **16,271 decisions /
`0x6f59_d3f7_5c6d_7e7e`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v84 (2026-12-24) — a Farm leaves the floodplain under it

One rules correction, one line of data: the Farm no longer removes the
Floodplains or Volcanic Soil it is built on (`data/improvements.json`). The
shipped `Improvement_ValidFeatures` rows let it stand on both, and none of the
636 desert Farms counted over 600 live games stood on bare ground. The anchor's
cities farm the same rivers as everyone's, and keep the Food under them.

The engine before this change measures **16,271 decisions /
`0x6f59_d3f7_5c6d_7e7e`**. The corrected engine measures **16,328 decisions /
`0xb18c_3726_bb76_5732`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v85 (2026-12-24) — ages and Great People ask what live games ask

Two rules corrections. A Normal Age asks 10 Era Score at Online speed (14 at the
others), three fewer in the Ancient era and one more for every city; a Golden
Age asks 11 more than that (14 at the others). The engine opened every game at
12 and 26 (`src/game/eras.rs`: `age_thresholds`). A Great Person ahead of the
world era costs `(1 + 0.3n)^n` times its base for `n` eras ahead, down to a
multiple of 5, and nothing extra while the world is Ancient
(`src/game/great_people.rs`: `great_person_market_cost`). Every seat plays by
them, the anchor's included.

The engine before this change measures **16,328 decisions /
`0xb18c_3726_bb76_5732`**. The corrected engine measures **16,329 decisions /
`0x03f0_3ee0_669d_e95d`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v86 (2026-12-24) — borders and fire take what stood on the tile

A rules correction (`src/game/swallowed_sites.rs`). A Tribal Village or a
Barbarian Outpost goes when a city's borders reach it, and pays the owner. A
Lumber Mill, a village or an Outpost goes with the woods it stood on when they
burn or are buried. The anchor's cities grow over the same map and lose mills to
the same fires.

The engine before this change measures **16,329 decisions /
`0x03f0_3ee0_669d_e95d`**. The corrected engine measures **16,202 decisions /
`0xfcb8_34af_12ca_5309`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v87 (2026-12-24) — experience rounds up twice and stops at the promotion

An award of experience rounds up before and after its bonuses, a kill doubles it
for the attacker only, and nothing is kept past the next promotion
(`src/game/experience.rs`). A Scout also learns from a village and from a natural
wonder, Scripture strengthens spread by pressure, and Alfred Nobel pays Great
Person points. Every seat plays by them, the anchor's included.

The engine before this change measures **16,202 decisions /
`0xfcb8_34af_12ca_5309`**. The corrected engine measures **16,266 decisions /
`0x8b7f_4660_a1ba_288a`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v88 (2026-12-24) — a city opens its cliffs, a Harbor does not

A rules correction (`src/game/movement.rs`: `unit_can_cross_cliff_between`). Units
cross a cliff where a City Center stands on its land side, and no longer where a
Harbor lies at its foot. The anchor's own units embark, land and sail from Hills
cities by it.

The engine before this change measures **16,266 decisions /
`0x8b7f_4660_a1ba_288a`**. The corrected engine measures **16,419 decisions /
`0x7860_c7e2_f285_f929`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v89 (2026-12-24) — Barbarian camps are as sparse as in live games

A rules correction (`src/game/barbarians.rs`): a try for a new camp draws two
plots and gives up when neither can hold one, one Scout's report raises one
party, and a camp that lost its Scout raises another. The counts behind it are
in `docs/FIDELITY.md`. The anchor's seats meet fewer Barbarians.

The engine before this change measures **16,419 decisions /
`0x7860_c7e2_f285_f929`**. The corrected engine measures **16,355 decisions /
`0xb7d4_f3f4_3951_5959`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v90 (2026-12-24) — closed borders and embarked units move as live ones do

A rules correction (`src/game/movement.rs`). Closing borders move a unit to the
nearest plot it may stand on, not home first, and Mathematics speeds up ships
only, not embarked land units. The anchor's units cross the same borders and
seas.

The engine before this change measures **16,355 decisions /
`0xb7d4_f3f4_3951_5959`**. The corrected engine measures **16,707 decisions /
`0x8189_3a16_14ba_7c77`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v91 (2026-12-24) — a Barbarian raid ends

A rules correction (`src/game/barbarians/raids.rs`, `camp_recruits.rs`). A
raiding party gathers once, marches, pillages for ten turns and goes home, and a
camp raids again only when it is bold enough. Between raids a camp raises a spare
soldier on its tribe's clock. A try for a new camp draws six plots rather than
two, and a lost Scout is replaced one turn in five rather than eight. The counts
behind it are in `docs/FIDELITY.md`. The anchor's seats meet shorter raids.

The engine before this change measures **16,707 decisions /
`0x8189_3a16_14ba_7c77`**. The corrected engine measures **15,861 decisions /
`0x845f_24ba_b553_2490`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v92 (2026-12-24) — units move as in Civ VI

Rules corrections found by comparing each unit's Movement with live games
(`src/game/movement.rs`, `src/game/turn.rs`). The Logistics card counts the land
of a city-state the seat leads. Heavy Chariots, Tanks and their like start fast
from any city and not from Marsh. Vietnam's land units, the Longship, the
Berserker and Phoenicia's Settlers have their bonuses, and a Supply Convoy no
longer speeds up ships. A Barbarian camp does not raise a Scout on top of
another player's unit, and a policy card goes with the slot that a drowned
Wonder, a given-up city or a World Ideology lent. The anchor holds the card and builds the units.

The engine before this change measures **15,861 decisions /
`0x845f_24ba_b553_2490`**. The corrected engine measures **15,907 decisions /
`0xd79c_3145_3b66_2181`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v93 (2026-12-24) — a Governor governs once established

Rules corrections found by comparing each city's yields with live games on the
same turn. Theocracy's Faith and Communism's Production for each Citizen, the
Audience Chamber and the Casa de Contratación wait for an established Governor,
and Civil Prestige for one with two titles. James Watt's 2 Production stay in
the Factory's own city, Johannesburg leaves out the resource under the City
Center, and Hildegard of Bingen's Holy Site pays Science for its Faith
adjacency. The anchor appoints Governors and takes the governments.

The engine before this change measures **15,907 decisions /
`0xd79c_3145_3b66_2181`**. The corrected engine measures **15,879 decisions /
`0xa7af_9502_55cf_a35e`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v94 (2026-12-24) — a suzerain sees what its city-state sees

Rules corrections found by comparing sight with live games
(`src/game/visibility.rs`). A Suzerain sees its city-state's land, the ring
beyond it and what its units see, not three tiles around the centre. A City
Center hides nothing behind it, and one on Hills looks out from a Hill's height.
A city-state first met at war with a seat never shares its sight with it. The
counts are in `docs/FIDELITY.md`. The anchor sees more of its city-states' units
and past more cities.

The engine before this change measures **15,879 decisions /
`0xa7af_9502_55cf_a35e`**. The corrected engine measures **17,041 decisions /
`0x90cf_3362_1ddf_9607`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v95 (2026-12-24) — what things cost, and what makes a city strong

Rules corrections found by comparing prices, upkeep and city Strength with live
games on the same turn. A pillaged building still costs its upkeep and a Corps
pays the half as a whole Gold. Mercenary Companies prices support units,
Theocracy's discount reaches buildings, and the district discount counts
finished districts when a technology or a civic completes. An upgraded Corps
counts with its bonus toward every city's Strength, and an aircraft does not
count. The anchor builds districts and pays the upkeep.

The engine before this change measures **17,041 decisions /
`0x90cf_3362_1ddf_9607`**. The corrected engine measures **17,041 decisions /
`0xb144_83b2_5cd2_034e`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v96 (2026-12-24) — owned-water disembark, defensible-district theological blocks, and closed-border melee

Rules corrections verified against shipped Civ VI (`GameCore_XP2.dll`
`0xaec83c` + `0x82450c`, `DebugGameplay.sqlite` `Districts`, and
`Civ6Common.lua`) and live games (`src/game/embarkation.rs`,
`src/game/movement.rs`, `src/game/religion.rs`, `src/game/actions.rs`,
`src/game/actions/legal.rs`, `src/game/actions/combat.rs`). Disembarking from
any owned water plot waives the `+2` `MOVEMENT_EMBARK_COST` surcharge while
unowned water and open-land embarks still pay it; religious theological combat
cannot enter foreign intact defensible districts (Encampment, Thanh, Ikanda,
Oppidum); and melee attacks check territory access / closed borders before
entering a neutral plot. The anchor crosses coastal water on the Islands
profile and fights around borders and forts.

The engine before this change measures **17,041 decisions /
`0xb144_83b2_5cd2_034e`**. The corrected engine measures **17,093 decisions /
`0x3de4_7098_8228_ac90`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v97 (2026-12-24) — city rules that name their own plot or city

Ten rules read their shipped rows again (`docs/FIDELITY.md`, "Closed: ten city
rules that name their own plot or city"): one Spaceport a city, a Palgum on a
river, the Navigation School's second Harbor adjacency, the Mausoleum off lakes,
Amundsen-Scott's Snow counted city by city, the Colosseum's Loyalty from the
wonder, Capital pressure from the Palace, Vietnam's Woods, Ethiopia's Faith
purchases, and a district's Faith price.

The engine before this change measures **17,093 decisions /
`0x3de4_7098_8228_ac90`**. The corrected engine measures **17,096 decisions /
`0x590d_9876_9bd5_d718`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v98 (2026-12-24) — floods enrich their floodplains

A rules correction (`src/game/disasters.rs`, `data/disasters.json`). A flood
leaves permanent Food and Production on its floodplains at the odds the game
gives each of the three kinds, half of them behind a Dam or the Great Bath. From
the fourth sea-level rise floods and storms leave none. The live gains are in
`docs/FIDELITY.md`. The anchor's seats work richer rivers.

The engine before this change measures **17,096 decisions /
`0x590d_9876_9bd5_d718`**. The corrected engine measures **16,995 decisions /
`0xc7ee_b520_14ad_4bd4`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v99 (2026-12-24) — seven groups of rules read from the live game

Rules corrections, landed as one because each moves the anchor. The rows and the
counts from live games are in `docs/FIDELITY.md`, under the names given here.

- "What a step costs": an Ancient road no longer bridges a river, and a City
  Center waives the crossing at its edge and costs 1 on Hills.
- "What scales with the game speed, and how": costs follow
  `GameSpeeds.CostMultiplier`, durations their own rows, an age's bases
  `SCALING_SLIGHT`. Every civilization opens with its start era's Gold.
- "What a city-state asks, and when": one quest a world era, in the player's era.
- "Who may declare which war, and how long agreements last".
- "What a city gets when it is founded and when it builds": a finished Wonder
  moves its border by two tiles, and a Culture Bomb takes owned land.
- "How far a Trade Route reaches": as far as its Trader can walk.
- Changing policy cards between civics costs Gold (`src/game/policy_unlock.rs`).
  A seat with no named host window changes its cards free on a civic's turn or
  while a slot is empty. The controllers do not pay, so the anchor's seats wait
  for a free turn.

The engine before this change measures **16,995 decisions /
`0xc7ee_b520_14ad_4bd4`**. The corrected engine measures **17,308 decisions /
`0x5ed4_8024_21cb_759b`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v100 (2026-12-24) — combat, religion and research rules taken from their own rows

`docs/FIDELITY.md`, four sections. "Combat rules taken from their own rows":
combat and unit rules, among them how Corps form, where allied land heals and
what Battlecry counts against. "A blow passes over a peaceful civilian". "The
last city is the end": a Settler no longer keeps a civilization that has lost its
last city. "Culture and religion rules taken from their own rows": eighteen more,
among them contact for the Writing Eureka, a Pantheon before a Religion, unspent
Apostles, and a technology or civic that may be left for another and keeps its
progress. "Four leaders' missing rows": Canada and surprise wars, Catherine's
Spies, Mali's districts and the line of the Great Wall.

The engine before this change measures **17,308 decisions /
`0x5ed4_8024_21cb_759b`**. The corrected engine measures
**17,212 decisions / `0xc2e2_e121_32aa_c5a6`**. The legacy planning configuration
and the five anchor profiles are unchanged. This re-pin records a rules boundary
and does not establish stronger play.

## v101 (2026-12-24) — war weariness is counted enemy by enemy

A rules correction. Weariness from a fight counts against the enemy it was
fought with and is halved or cleared enemy by enemy, as the game's own
`Player_WarWeariness.csv` shows; the counts are in `docs/FIDELITY.md`. A few of
the anchor's cities have another Amenity on some turns of war.

The engine before this change measures **17,212 decisions /
`0xc2e2_e121_32aa_c5a6`**. The corrected engine measures **17,215 decisions /
`0x3389_93f7_5516_a0fb`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v102 (2026-12-24) — leftover Production is carried once

A rules correction (`src/game/turn.rs`, `Game::production_left_over`). A finished
build passes on the work paid before the turn plus the city's plain Production,
less its cost, as the game's own `City_BuildQueue.csv` shows; the counts are in
`docs/FIDELITY.md`. The anchor's cities keep less and finish some builds later. A
city without a build now keeps its turns for the next one, and a Wonder finished
elsewhere leaves half its work.

The engine before this change measures **17,215 decisions /
`0x3389_93f7_5516_a0fb`**. The corrected engine measures **17,697 decisions /
`0xedf4_f723_9b1b_fed5`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v103 (2026-12-24) — worlds drawn by the shipped map scripts

`docs/FIDELITY.md`, the sections on natural wonder sites, start positions, start
biases and floodplains. Natural wonders stand where `NaturalWonderGenerator.lua`
puts them, starts are drawn by the ground they stand on and dealt by bias, and
floodplains follow their rivers. The same seed now draws another world, so the
anchor's games are other games.

The engine before this change measures **17,697 decisions /
`0xedf4_f723_9b1b_fed5`**. The corrected engine measures
**16,241 decisions /
`0x5837_08e9_e79b_952f`**. The legacy planning configuration
and the five anchor profiles are unchanged. This re-pin records a rules boundary
and does not establish stronger play.

## v104 (2026-12-24) — Barbarian camps and soldiers as the game logs them

A rules correction (`src/game/barbarians.rs`, `src/game/barbarians/camp_recruits.rs`,
`src/game/barbarians/raids.rs`). How many camps the world wants, where a new one
stands, when a camp raises a soldier and how a raid gathers now follow the game's
own logs. The counts are in `docs/FIDELITY.md`.

The engine before this change measures **16,241 decisions /
`0x5837_08e9_e79b_952f`**. The corrected engine measures **16,634 decisions /
`0xd9fe_6f0e_174a_64e2`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v105 (2026-12-24) — a disaster takes the citizen working the tile

A rules correction (`src/game/disasters.rs`, `src/game/fires.rs`,
`data/disasters.json`). Each struck tile loses the citizen working it at the
odds of the game's `POPULATION_LOSS` row, not a fixed number at a struck City
Center, and floods and eruptions wound a City Center and its walls. The live
counts are in `docs/FIDELITY.md`. The anchor's cities lose citizens on other
turns.

The engine before this change measures **16,634 decisions /
`0xd9fe_6f0e_174a_64e2`**. The corrected engine measures **16,379 decisions /
`0xe356_ee95_9d48_14bb`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v106 (2026-12-24) — Trade Routes last as long as the walk, and can be plundered

`docs/FIDELITY.md`, "Plundered Trade Routes". A route lasts whole return trips of
the tiles its Trader walks, where it counted the straight distance. A combat unit
at war that stands on a Trader's tile can plunder it. The frozen controller never
gives that order, but the Barbarians and city-states of its games do.

The engine before this change measures **16,379 decisions /
`0xe356_ee95_9d48_14bb`**. The corrected engine measures
**16,458 decisions /
`0xf8f5_7623_0c86_d4db`**. The legacy planning configuration
and the five anchor profiles are unchanged. This re-pin records a rules boundary
and does not establish stronger play.

## v107 (2026-12-24) — city-states keep up with the majors and never revolt

A rules correction in three parts, counted on live games in `docs/FIDELITY.md`
("city-states learn what half of the majors know, and never revolt"). Each turn a
city-state gets one technology and one civic that at least half of the living
majors know (`Game::city_state_learns`); its units need no strategic resources; and
its Loyalty stays at 100. The anchor's city-states now defend with the units and
Walls of the age and keep their cities, so every profile with one plays on.

The engine before this change measures **16,458 decisions /
`0xf8f5_7623_0c86_d4db`**. The corrected engine measures **16,398 decisions /
`0x4ee9_87e1_65fe_2e50`**. The legacy planning configuration and the five anchor profiles are
unchanged. This re-pin records a rules boundary and does not establish stronger
play.

## v108 (2026-12-24) — a Barbarian Scout takes the Builder it walks onto

A rules correction (`src/game/barbarians.rs`). Since v104 a Barbarian Scout walks
its whole turn, and its second step could end on a Builder or a Settler without
taking it, with two players' units on one tile. It takes the unit now, as every
other unit does, and stops there. The anchor's games lose a few civilians this way.

The engine before this change measures **16,398 decisions /
`0x4ee9_87e1_65fe_2e50`**. The corrected engine measures **16,339 decisions /
`0xc5a4_892c_c864_5a97`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v109 (2026-12-24) — routes to a new enemy end, and garrisons fall with their city

Rules corrections the self-play checker asked for (#9666). A Trade Route to a
city-state ends when the city-state follows its Suzerain into a war against the
route's owner (`docs/FIDELITY.md`, "A route to an enemy ends"). A levied garrison
falls with its city or Encampment. A linked pair whose walk is cut short goes back
together, a ship leaves a razed port, and a village no longer promotes a Rock Band.

The engine before this change measures **16,339 decisions /
`0xc5a4_892c_c864_5a97`**. The corrected engine measures **16,235 decisions /
`0x9038_2d5b_8a91_9b0b`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v110 (2026-12-24) — Delegations end, visibility has a top, and Envoys go to a Suzerain's city-states

Rules corrections (`src/game/actions.rs`, `src/game/visibility.rs`,
`src/game/trade_routes.rs`). A Delegation ends with its sender's Diplomatic
Service, neither mission goes to a rival after a denouncement, Diplomatic
Visibility stops at four levels, and a city-state its Suzerain brought into a war
still takes Envoys. Which of these moved the anchor was not traced.

The engine before this change measures **16,235 decisions /
`0x9038_2d5b_8a91_9b0b`**. The corrected engine measures **16,235 decisions /
`0xb0d1_04c5_705c_7ed7`**. The
legacy planning configuration and the five anchor profiles are unchanged. This
re-pin records a rules boundary and does not establish stronger play.

## v111 (2026-12-24) — One disaster roll a turn, by river and by volcano

An engine rule, not an AI change. The five profile games have disasters, and
disasters now come from one roll a turn on the wheel the game logs: floods by
known river, eruptions by awake volcano, the rest by the size of the map. Storms
run four to eight tiles a turn down the wind belts and strike each tile once,
hurricanes form on deep Ocean alone, and droughts on Grassland and Plains. The
anchor meets other floods and storms, so other tiles are pillaged and enriched
and it answers them differently.

The engine before this change measures **16,235 decisions /
`0xb0d1_04c5_705c_7ed7`**. The corrected engine measures **16,677 decisions /
`0x25e5_6114_87ba_0ad8`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v112 (2026-12-24) — A village seldom repeats a kind of reward

An engine rule, not an AI change. A tribal village used to draw one of its seven
kinds of reward evenly. A kind now weighs half as much each time the player has
had it, and kinds and rewards with nothing to give today are left out of the
draw, as the game's logged rolls have it. The anchor finds other rewards in the
same villages, and plays on from there.

The engine before this change measures **16,677 decisions /
`0x25e5_6114_87ba_0ad8`**. The corrected engine measures **16,493 decisions /
`0x19d8_94d6_87ab_8359`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v113 (2026-12-24) — A starved city stands one deficit short of growing back

An engine rule, not an AI change. A city that starves used to begin again with an
empty Food box. It now keeps what a citizen fewer needs to grow, less the Food it
is short of each turn, as the game's logs have it, so it grows back as soon as it
is fed. The anchor takes as many decisions and answers a few of them differently.

The engine before this change measures **16,493 decisions /
`0x19d8_94d6_87ab_8359`**. The corrected engine measures **16,493 decisions /
`0x5e00_74df_4620_490c`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v114 (2026-12-24) — A city's borders take the nearest ring first

An engine rule, not an AI change. A ring out from the City Center costs a border
200, as the game's two shipped prices add up to, and not 100. A city finishes a
ring before a Resource draws it on, and within the ring it goes by the order of
1,350 logged tiles. The anchor's cities hold other tiles, and it works and
builds on them.

The engine before this change measures **16,493 decisions /
`0x5e00_74df_4620_490c`**. The corrected engine measures **16,574 decisions /
`0x615e_14de_c40f_ce7f`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v115 (2026-12-25) — a Trading Post abroad refills a Trader's range

A rules correction (`src/game/trade_routes/range.rs`). A Trade Route starts
counting its tiles again at a Trading Post in any city but an enemy's, and not
only in its owner's own cities, so the anchor has more routes to choose from.

The engine before this change measures **16,574 decisions /
`0x615e_14de_c40f_ce7f`**. The corrected engine measures **16,568 decisions /
`0x4b1d_a0a7_eeaa_fd05`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v116 (2026-12-25) — a route's way adds to its Gold

A rules correction (`src/game/trade_routes/range.rs`). A Trade Route abroad earns
more Gold for the water and Railroad tiles on its way, and a Trader embarks at a
City Center, a Harbor or a Canal and not from any coast its owner holds, so the
anchor chooses other routes and has other Gold to spend.

The engine before this change measures **16,568 decisions /
`0x4b1d_a0a7_eeaa_fd05`**. The corrected engine measures **16,568 decisions /
`0x6a58_5bab_da8d_95fe`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v117 (2026-12-25) — seven Historic Moments come as often as in the game

A rules correction (`src/game/actions.rs`, `src/game/visibility.rs`,
`src/game/disasters.rs`, `src/game/city_states.rs`). A floodable river, a volcano
and a flood held back pay one Moment a player, and a Natural Wonder pays one for
the first city beside it. A rival's homeland is no find, while a second continent
in sight of the start is. As many Envoys as a hostile Suzerain topple it. The
anchor's ages turn on other Era Score.

The engine before this change measures **16,568 decisions /
`0x6a58_5bab_da8d_95fe`**. The corrected engine measures **16,538 decisions /
`0x5861_5217_1bfd_44ca`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v118 (2026-12-25) — a new Suzerain gets the city-state's map

A rules correction (`src/game/visibility.rs`). A city-state shows its Suzerain all
it has explored, and an Earth Satellite finds the Natural Wonders and meets the
peoples of the ground it uncovers. The anchor knows more of its world, sooner.

The engine before this change measures **16,538 decisions /
`0x5861_5217_1bfd_44ca`**. The corrected engine measures **16,539 decisions /
`0x4e90_841a_d0bd_5517`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v119 (2026-12-25) — home tourists count the Culture put into civics

A rules correction (`src/game/study.rs`). Home tourists count Culture as civics take
it, free civics included, where they counted it as earned. A Eureka or Inspiration
pays no more than its study still asks, and a windfall goes into the study at hand.

The engine before this change measures **16,539 decisions /
`0x4e90_841a_d0bd_5517`**. The corrected engine measures
**16,712 decisions /
`0x7e54_abea_1cb9_fd75`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v120 (2026-12-25) — whole disaster slices, and luxuries down one queue

Two rules corrections (`src/game/disasters.rs`, `src/game/amenities.rs`). Every slice
of the disaster wheel is a whole number, as the climate screen shows. Luxuries that
serve six cities are shared out first, and level cities are served in the order the
last luxury left them.

The engine before this change measures **16,712 decisions /
`0x7e54_abea_1cb9_fd75`**. The corrected engine measures
**17,138 decisions /
`0x139f_2cb6_6fff_58f8`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v121 (2026-12-25) — the first Warrior starts beside the Settler

A rules correction (`src/game/start_units.rs`). Starting soldiers stand one to a tile
around the Settler, in the game's order, where they all stood on its tile. The Aztecs
and Gaul open with their own Warriors.

The engine before this change measures **17,138 decisions /
`0x139f_2cb6_6fff_58f8`**. The corrected engine measures
**16,853 decisions /
`0x16fa_24dc_f5a9_62cf`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v122 (2026-12-25) — the next Great Person is drawn at random, and past eras are over

A rules correction (`src/game/great_people.rs`). Each Great Person class now draws
at random among the unrecruited people of the earliest era that has somebody left
and that the world has not passed, instead of walking by era and then alphabetically
and continuing to offer past eras. Nobody new enters once the world reaches the
Future era.

The engine before this change measures **16,853 decisions /
`0x16fa_24dc_f5a9_62cf`**. The corrected engine measures
**16,912 decisions /
`0x7dea_75e9_5337_6773`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v123 (2026-12-25) — a Trader walks the way that costs least

A rules correction (`src/game/trade_routes/range.rs`). A Trade Route goes round hills and
woods and along roads. Its turns, its road, the posts that pay it and the tile it is
plundered on follow that way, and the road is laid tile by tile as the Trader goes. The
first technology or civic of an era with a better road betters every road at home.

The engine before this change measures **16,912 decisions /
`0x7dea_75e9_5337_6773`**. The corrected engine measures
**16,443 decisions /
`0x13c0_5d22_c74c_6347`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v124 (2026-12-25) — artifacts lie where history happened

A rules correction (`src/game/antiquities.rs`). No map is made with Antiquity Sites or
Shipwrecks any more. They are laid when the first civilization learns Natural History,
mostly where a village was taken, a camp dispersed, a battle fought or a ship sunk, and
an Artifact is of that event's era and people. The opening draws of every game shift.

The engine before this change measures **16,443 decisions /
`0x13c0_5d22_c74c_6347`**. The corrected engine measures
**16,345 decisions /
`0x3ad8_cd7c_4a04_ba56`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v125 (2026-12-25) — four percentages belong to the empire, not to its cities

A rules correction (`src/game/empire_percent.rs`). International Space Agency,
Collective Activism, Pericles's Surrounded by Glory and Antananarivo multiply the
empire's whole Science and Culture, with the income paid to the player in it, where
they were added to each city's own percentages.

The engine before this change measures **16,345 decisions /
`0x3ad8_cd7c_4a04_ba56`**. The corrected engine measures
**16,531 decisions /
`0x5ec8_b1f6_4628_c62c`**. Four of the five games are the same to the last action;
the six-player one parts at its 4,716th, a move of Greece's. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v126 (2026-12-25) — units start, and are sold, where Civ VI has them

A rules correction (`src/game/completion/training.rs`). A ship starts in the Harbor and
a land soldier in the Encampment, each before the City Center; an inland city with a
working Harbor builds ships; a purchase needs a tile free of the unit's own kind,
whatever the city is working on; and a Trader shares its tile with anybody.

The engine before this change measures **16,531 decisions /
`0x5ec8_b1f6_4628_c62c`**. The corrected engine measures
**16,427 decisions /
`0xd1be_4a92_c9ad_5b59`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v127 (2026-12-25) — districts and wonders wait for the ground to be clearable

A Bonus resource now waits for the technology of its `Resource_Harvests` row, not
for its improvement's; a Deforestation Treaty (outcome A) keeps districts and
wonders off the feature it protects; and a wonder waits for the technology that
clears Woods, Rainforest or Marsh unless it asks for that feature itself. The
numbers are in `FIDELITY.md`, "Where a district and a Wonder may stand". The two
reference players start a few things elsewhere or later, and take three more
decisions between them.

The engine before this change measures **16,427 decisions /
`0xd1be_4a92_c9ad_5b59`**. The corrected engine measures
**16,430 decisions /
`0xbae0_1915_3fa8_c958`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v128 (2026-12-25) — a wonder takes its tile the day it is begun

The tile a wonder stands on is the wonder's from the turn a city begins it: the
improvement and the Bonus resource go at once, no citizen works it, and no
district, improvement or second city takes it. Before, all that waited for the
finished wonder. The Panama Canal's own Canals are laid out the same day. The
numbers are in `FIDELITY.md`, "A wonder takes its tile the day it is begun". The
two reference players lose a few worked tiles while they build and take seven
fewer decisions between them.

The engine before this change measures **16,430 decisions /
`0xbae0_1915_3fa8_c958`**. The corrected engine measures
**16,423 decisions /
`0x6d5c_f745_635d_0381`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v129 (2026-12-25) — the shipped columns nobody had read

Barbarians know Sailing, Bronze Working and Shipbuilding from the first turn, so
their camps by the sea send Quadriremes long before half the majors could. A
disaster leaves a Ski Resort, a Mountain Tunnel and a Qhapaq Nan alone and only
pillages a Great Wall; a drought harms nine kinds of improvement and destroys
some; a storm at the equator has two winds; no city-state builds a Giant Death
Robot. The numbers are in `FIDELITY.md`, "Shipped columns nobody read". The two
reference players take 67 more decisions between them.

The engine before this change measures **16,423 decisions /
`0x6d5c_f745_635d_0381`**. The corrected engine measures
**16,490 decisions /
`0xa055_9511_bc4b_32fd`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v130 (2026-12-25) — each volcano by its own rows

A Catastrophic or Megacolossal eruption now also rolls for Science, so every roll
after it falls differently, and Science in the soil raises what the plot is worth.
Vesuvius, Kilimanjaro and Eyjafjallajokull have their own damage and yields. The
numbers are in `FIDELITY.md`, "Every volcano by its own rows". The two reference
players take 188 more decisions between them.

The engine before this change measures **16,490 decisions /
`0xa055_9511_bc4b_32fd`**. The corrected engine measures
**16,678 decisions /
`0xe1c3_8569_d7fd_cd5a`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v131 (2026-12-25) — Quests, the Congress and random boosts follow the game's draws

Engine rules, not an AI change. City-states now ask for other things in every
game, because the draw has the game's seed in it. The World Congress draws three
resolutions and drops the first if the last session had it. The Great Library and
Macedon's conquests boost something of the earliest era with a boost left. The
anchor answers other quests and other resolutions, and plays on from there.

The engine before this change measures **16,678 decisions /
`0xe1c3_8569_d7fd_cd5a`**. The corrected engine measures **16,657 decisions /
`0x081c_e2af_721b_f4e5`**. The legacy planning configuration and the five anchor
profiles are unchanged. This re-pin records a rules boundary and does not
establish stronger play.

## v132 (2026-12-25) — a city keeps what it has when it changes hands

A city that rebels, joins or is handed over keeps its Walls, and any city keeps the
districts and improvements its new owner cannot build yet. The wall damage goes over
to an owner with Steel; for any other the Walls are whole. The engine took all of
that away. The numbers are in `FIDELITY.md`, "What a city keeps when it changes
hands". The two reference players take as many decisions as before and choose
differently in some of them.

The engine before this change measures **16,657 decisions /
`0x081c_e2af_721b_f4e5`**. The corrected engine measures
**16,657 decisions /
`0xa549_a2ae_8655_22bd`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v133 (2026-12-25) — a conquest rounds down, a land unit at sea heals 15

A conquered city keeps three quarters of its Citizens rounded down, where the engine
rounded up. A land unit at sea heals 15 a turn in friendly waters, not a ship's 20.
Founding a city counts the player's districts again for the discount. The numbers are
in `FIDELITY.md`, "Three rules from a reader's list". The two reference players lose
Citizens with a city, foresee that loss when they choose to keep one, and see other
district prices, and play on from there.

The engine before this change measures **16,657 decisions /
`0xa549_a2ae_8655_22bd`**. The corrected engine measures **16,707 decisions /
`0xdc27_a079_da6a_6e2c`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v134 (2026-12-25) — who presses on a city, and how hard

Citizens of a civilization a city's owner has not met no longer press on its Loyalty,
those of a culturally dominant one press a quarter harder, and the balance of the two
sides loses the half that was added to the lesser. The numbers are in `FIDELITY.md`,
"Who presses on a city, and how hard". The two reference players find other sites safe
to settle, and play on from there.

The engine before this change measures **16,707 decisions /
`0xdc27_a079_da6a_6e2c`**. The corrected engine measures **16,637 decisions /
`0x9be8_c74e_ac89_5cd3`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v135 (2026-12-25) — a Barbarian camp's tribe follows from its ground

Whether a camp is naval, mounted or on foot is read from the land it is founded on,
as the game's own library does it, where the engine rolled one in six for a camp
beside water and counted Horses that had an owner. The rows and the 831 logged camps
are in `FIDELITY.md`, "Barbarian camps belong to their tribes". No die is rolled for
it, so every later roll of the shared stream moves, and the two reference players
meet other Barbarians.

The engine before this change measures **16,637 decisions /
`0x9be8_c74e_ac89_5cd3`**. The corrected engine measures **16,910 decisions /
`0xce3f_7e65_109b_cded`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v136 (2026-12-25) — a Barbarian camp acts on what its Scout reports

A Scout reports land that a full civilization's city works, and its camp raids that
city with the party the shipped table names, brings it home, and assaults the city
once it is bold enough. The engine raided whatever the Scout had seen first, with
every soldier the camp had, and never assaulted. The rules are in `FIDELITY.md`,
"What a Barbarian camp does with a report".

The engine before this change measures **16,910 decisions /
`0xce3f_7e65_109b_cded`**. The corrected engine measures **16,604 decisions /
`0xa1c7_a862_9f9b_01ba`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v137 (2026-12-25) — a Barbarian camp stands where the game puts it

The game scores every plot that may hold a camp by how far it stands from the other
camps and from the cities, and takes the best. A third of the camps come in the
Barbarians' first turn. The engine drew any allowed plot, and seated the first camps
during setup. The rules are in `FIDELITY.md`, "Where a Barbarian camp stands". Setup
no longer rolls for camps, so every later roll of the shared stream moves too.

The engine before this change measures **16,604 decisions /
`0xa1c7_a862_9f9b_01ba`**. The corrected engine measures **15,951 decisions /
`0xf942_4e18_e30e_8f77`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v138 (2026-12-25) — land becomes continents as the game splits it

The game shares the continents out among the large stretches of land by size, splits a
stretch that gets several from its middles outward, and gives every island to the
nearest. The engine grew them from random seeds. Mountains, Volcanoes and Hills follow
the seams between continents, and resources are dealt out by continent, so a rolled
world has other ground. The rules are in `FIDELITY.md`, "How land becomes continents".

The engine before this change measures **15,951 decisions /
`0xf942_4e18_e30e_8f77`**. The corrected engine measures **16,191 decisions /
`0xb20a_cbdc_15df_e146`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v139 (2026-12-25) — a Barbarian Scout has to find the cities

A Barbarian Scout went straight to the nearest city of a full civilization. The
game's does not know where cities are: it moves by the exploring every computer
player's units share, towards what no Barbarian has seen, and keeps off owned land and
out of reach of units. Raids start later and elsewhere. The rules are in
`FIDELITY.md`, "How a Barbarian Scout looks for cities".

The engine before this change measures **16,191 decisions /
`0xb20a_cbdc_15df_e146`**. The corrected engine measures **16,068 decisions /
`0xda48_41ea_acc7_cd8b`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v140 (2026-12-25) — a lost Capital's Palace goes to the largest city

The Palace went to the oldest city left and came back with the first Capital. The
game gives it to the most populous city that is not occupied, and leaves it there. So
the yields, Loyalty and combat rules that ask for "the Capital" ask another city once a
Capital has fallen, and the home continent no longer follows it. The rules are in
`FIDELITY.md`, "Where the Palace goes when a Capital falls".

The engine before this change measures **16,068 decisions /
`0xda48_41ea_acc7_cd8b`**. The corrected engine measures **15,838 decisions /
`0x5c9a_7baa_63e6_8ceb`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v141 (2026-12-25) — starts are dealt out as the game deals them

The game adds the land up by continent, cuts it across by a fixed table, and gives each
civilization the plot of its part that is worth most. The engine grew one region a seat
out of each landmass and drew the plot by odds. Every generated world therefore has
other starts, and the city-states go where the land is worth most rather than to each
civilization in turn. The rules are in `FIDELITY.md`, "How the land is dealt among the
starts".

The engine before this change measures **15,838 decisions /
`0x5c9a_7baa_63e6_8ceb`**. The corrected engine measures **15,814 decisions /
`0x5c55_4d92_9025_c534`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v142 (2026-12-25) — lakes count as coast, and homes gain Housing when the game says

A Lighthouse gives a lakeside city its 2 further Housing, and a city founded by a lake no
longer earns the Eureka for Sailing. Stepwells, Golf Courses and Kampungs house one more
from Sanitation, Globalization and Mass Production. A Neighborhood at Appeal -1 or -3 houses
one more. The rules are in `FIDELITY.md`, "What a lake counts for", "Improvements that house
more later" and "Where Appeal's steps lie for a home".

The engine before this change measures **15,814 decisions /
`0x5c55_4d92_9025_c534`**. The corrected engine measures **15,889 decisions /
`0xdc59_a516_5639_cd44`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v143 (2026-12-25) — a resource improvement's Eureka is judged when it goes up

A Farm, Quarry, Mine or Pasture brings Irrigation, Masonry, The Wheel or Horseback Riding,
and Fishing Boats bring Celestial Navigation, only if the resource was in sight as the
improvement went up. A Mine that turns out years later to stand on a resource brings
nothing. The Eurekas for one named resource wait until it is revealed. The rules are in
`FIDELITY.md`, "When a Mine brings a Eureka".

The engine before this change measures **15,889 decisions /
`0xdc59_a516_5639_cd44`**. The corrected engine measures **16,075 decisions /
`0x4869_b978_5bf6_872d`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v144 (2026-12-25) — water under Sea Ice is no coast

A city between Sea Ice and dry land has the Housing of a dry one and launches no ship
without a Harbor. Seaside Resorts and Kilwa Kisiwani stand by the sea or by a Natural Wonder
that is a lake, and such a lake makes a city coastal. The rules are in `FIDELITY.md`, "What
a lake counts for".

The engine before this change measures **16,075 decisions /
`0x4869_b978_5bf6_872d`**. The corrected engine measures **15,759 decisions /
`0xe29b_583d_305b_f82e`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v145 (2026-12-26) — a village's unit comes to the nearest city, and free units count

A Builder, Trader or Scout from a village appears in the nearest city, and the Scout's reward
is the strongest unit of its class. A Builder or Settler a city is given makes the next one
dearer, as a trained one does. The rules are in `FIDELITY.md`, "Units nobody trained".

The engine before this change measures **15,759 decisions /
`0xe29b_583d_305b_f82e`**. The corrected engine measures **15,666 decisions /
`0x8a0a_96be_63c3_9cce`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v146 (2026-12-26) — a tile added up in the game's order, and where disasters fall

A City Center is raised to 2 Food and 1 Production before its city's bonuses come on top. A
drought takes a City Center's Food too, starts on seven open plots away from rivers and the
sea, and stops the building and repair of Farms. Meteors come off the one disaster roll a
turn by the size of the map, and the largest storms start on two plots together. A Preserve
pays every city of its empire, and Buttress and Flight count a Wonder's era as the game
does. The rules are in `FIDELITY.md`, "one disaster roll a turn" and "What one plot pays".

The engine before this change measures **15,666 decisions /
`0x8a0a_96be_63c3_9cce`**. The corrected engine measures **15,544 decisions /
`0x5c2f_74e3_522f_c2ac`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v147 (2026-12-26) — nothing new on a pillaged building

A new building, Wonder or unit waits until the building it needs is repaired, and a Wonder
needs a neighbouring district that is not pillaged. An order whose district or building is
pillaged leaves the queue and keeps the Production paid into it; the city goes on with its
next order. The rule is in `FIDELITY.md`, "Nothing new on a pillaged building".

The engine before this change measures **15,544 decisions /
`0x5c2f_74e3_522f_c2ac`**. The corrected engine measures **15,529 decisions /
`0xff15_2078_3ebb_6ba0`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v148 (2026-12-26) — a tile that came free does not raise the price of the next

A Wonder's two tiles, a Lavra's, an Envoy's and a liberated city's no longer count among the
tiles a city's Culture has taken, so the next one costs less. A Lavra's tile goes to the
largest city with a Lavra that still has land to take. The rule is in `FIDELITY.md`, "What a
city's next tile costs in Culture".

The engine before this change measures **15,529 decisions /
`0xff15_2078_3ebb_6ba0`**. The corrected engine measures **15,490 decisions /
`0xaa19_bd17_b73d_d714`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v149 (2026-12-26) — a city that changes hands starts with nothing saved up

A city taken, ceded, freed or revolted begins with an empty Food box, no Production kept over,
no work in hand, the price of its next tile as at the start, and none of what its last owner's
Great People left. The rule is in `FIDELITY.md`, "A city starts afresh with each owner".

The engine before this change measures **15,490 decisions /
`0xaa19_bd17_b73d_d714`**. The corrected engine measures **15,481 decisions /
`0x104a_cc1d_6746_df27`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v150 (2026-12-26) — only a unit told to fortify digs in

A soldier left idle stays as it is until it is told to fortify, a Fort gives its bonus to the
unit that steps in and not again every turn, and a government changes free only on a turn a
civic is finished or a policy slot comes or goes. The controllers now give the order themselves
and wait for such a turn. The rules are in `FIDELITY.md`.

The engine before this change measures **15,481 decisions /
`0x104a_cc1d_6746_df27`**. The corrected engine measures **15,413 decisions /
`0xc4b8_c64e_aaa1_6b14`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v151 (2026-12-26) — every planned route stops at a cliff

A unit cannot embark or land across a cliff, and a route search now asks about that on every step.
It asked on the next step only, so units were led to shores they could not climb. The choice of a
new city's site, the count of ground left to settle and the shore an invasion gathers beside ask it
too. The rule is in `FIDELITY.md`, "Cliffs: which ones there are, and what opens them".

The engine before this change measures **15,413 decisions /
`0xc4b8_c64e_aaa1_6b14`**. The corrected engine measures **15,483 decisions /
`0x78af_c6f1_b601_e993`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v152 (2026-12-26) — an eruption takes Bonus resources, and a hot world takes fertility back

A volcano that erupts removes the Bonus resources beside it and leaves the ground of a Floodplain
as it was, and from the fifth phase of climate change storms and droughts take away fertility that
earlier disasters left. The rules are in `FIDELITY.md`.

The engine before this change measures **15,483 decisions /
`0x78af_c6f1_b601_e993`**. The corrected engine measures **15,589 decisions /
`0x2648_3150_133a_e63f`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v153 (2026-12-26) — broken walls weaken a strike, only a City Center heals 20, and occupied cities grow

A city or an Encampment strikes with less Strength the more of its Walls is gone, a unit heals 20 a
turn on a City Center alone and 15 on any other tile of its owner's, an occupied city grows like any
other, a route to a civilization that is culturally dominated pays 4 more Gold, and clearing
pays by whichever of the two trees is farther along. The rules are in `FIDELITY.md`.

The engine before this change measures **15,589 decisions /
`0x2648_3150_133a_e63f`**. The corrected engine measures **15,694 decisions /
`0xc076_c05b_417d_de22`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v154 (2026-12-26) — the map generator does what the shipped map scripts do

Rivers run by `RiversLakes.lua`, ridges by the library's own direction table, and lakes, cliffs,
Oases, reefs, resources, start sites and their gifts follow the scripts in the places a visitor
listed (#10727). Every rolled world is another world. The rules are in `FIDELITY.md`, "Rivers,
lakes and what lies by them".

The engine before this change measures **15,694 decisions /
`0xc076_c05b_417d_de22`**. The corrected engine measures **17,518 decisions /
`0xf51f_8e1a_e8a7_a0be`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v155 (2026-12-26) — repairs cost what was paid, and an Ancient Road does not bridge a river

A pillaged building keeps three quarters of its Production towards the repair, one lost to a nuclear
strike none, a pillaged district is repaired at the price it was placed at, and a step along an
Ancient Road pays for the river it crosses. The rules are in `FIDELITY.md`.

The engine before this change measures **17,518 decisions /
`0xf51f_8e1a_e8a7_a0be`**. The corrected engine measures **17,525 decisions /
`0xd7c5_71c2_2faa_951b`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v156 (2026-12-26) — camps, volcanoes, storms and antiquity sites follow the shipped library

A Barbarian camp rises where nobody at all is looking, volcanoes wake sooner while the world is
short of them, a storm strikes half as often on its last turn, and Antiquity Sites and Shipwrecks
lie where the library puts them, each at its own civic. A visitor listed them (#10766). The rules
are in `FIDELITY.md`.

The engine before this change measures **17,525 decisions /
`0xd7c5_71c2_2faa_951b`**. The corrected engine measures **16,687 decisions /
`0xce24_e101_7c56_1862`**. The legacy
planning configuration and the five anchor profiles are unchanged. This re-pin
records a rules boundary and does not establish stronger play.

## v157 (2026-12-26) — an air strike always lands, and a blow is reckoned in 256ths

An aircraft strikes even when it is shot down, one fighter and one gun at the most meet
it, and damage, wounds and the fuel penalty round where the installed game's library
rounds them. Which unit of a tile takes a blow no longer depends on wounds, ground or
promotions.

The engine before this change measures **16,687 decisions / `0xce24_e101_7c56_1862`**. The
corrected engine measures **16,896 decisions /
`0x52e3_7f0d_52d4_e0a2`**. The legacy planning configuration and the five
anchor profiles are unchanged. This re-pin records a rules boundary and does not establish
stronger play.

## v158 (2026-12-26) — Spies, raids, growth and an empty treasury follow the shipped library

A Spy's level counts in full in its missions, a raid pays by the raider's own technologies
or civics, a city grows after its build, a project that can run once runs in one city at a
time, and an empty treasury costs one unit a turn and not the dearest. A visitor listed them
(#10766). The rules are in `FIDELITY.md`.

The engine before this change measures **16,896 decisions / `0x52e3_7f0d_52d4_e0a2`**. The
corrected engine measures **16,753 decisions /
`0x76e7_4a12_e748_9a70`**. The legacy planning configuration and the five
anchor profiles are unchanged. This re-pin records a rules boundary and does not establish
stronger play.

## v159 (2026-12-26) — first meetings, boosts at once and Free City claims follow the shipped library

Who has met whom, the moment a Eureka or Inspiration is paid, the quest to clear a camp and
which civilization a Free City joins are read as the installed game's library reads them. A
visitor listed them (#10766). The rules are in `FIDELITY.md`.

The engine before this change measures **16,753 decisions / `0x76e7_4a12_e748_9a70`**. The
corrected engine measures **17,101 decisions /
`0x0d9a_b433_9ec5_33c3`**. The legacy planning configuration and the five
anchor profiles are unchanged. This re-pin records a rules boundary and does not establish
stronger play.

## v160 (2026-12-26) — a blow on a city is two rolls, and the World Congress breaks its ties as the library does

The city and its walls each take their own roll of a blow. A civilization that says nothing
in the World Congress votes A, and level options and targets go the library's way. Free
Cities stand by each other, defend with their founder's best unit and teach little, and
Kabul's experience joins the other bonuses. Visitors listed them (#10727, #10766). The rules
are in `FIDELITY.md`.

The engine before this change measures **17,101 decisions / `0x0d9a_b433_9ec5_33c3`**. The
corrected engine measures **16,988 decisions /
`0x38ba_ad2c_12a7_6a7e`**. The legacy planning configuration and the five
anchor profiles are unchanged. This re-pin records a rules boundary and does not establish
stronger play.

## v161 (2026-12-26) — Free Cities raise their own armies

A city that breaks away stands up units of its own every fifth turn, from what its last
owner could train there, and they are gone when it joins anybody. The Free Cities inherit
no technology. A city taken from them is not occupied. New cities take the land the game
gives them, city-states defend with what they have, carbon is counted in whole points, and
Historic Moments pay when the game pays them. The rules are in `FIDELITY.md`.

The engine before this change measures **16,988 decisions /
`0x38ba_ad2c_12a7_6a7e`**. The corrected engine measures **16,856 decisions /
`0x21f5_3fc5_0f7e_4547`**. The legacy planning
configuration and the five anchor profiles are unchanged. This re-pin records a rules
boundary and does not establish stronger play.

## v162 (2026-12-26) — a road is the one of fewest turns

A planned road was the one of fewest tiles, and the common march took the neighbour nearest its
goal in a straight line. Now both take the road that arrives in the fewest turns, priced as the
walk will be charged for it. A unit whose next step costs more than it has left today waits on
its road and keeps its errand; that used to read as "no way there", and it was sent elsewhere.
Searches for the nearest of many places, dry roads and roads that avoid danger still count
tiles. The numbers are in `FIDELITY.md`, "The road of fewest turns".

The engine before this change measures **16,856 decisions /
`0x21f5_3fc5_0f7e_4547`**. The corrected engine measures **16,128 decisions /
`0x37bb_c9b0_030d_a9c8`**. The legacy planning configuration and the five
anchor profiles are unchanged. This re-pin records a rules boundary and does not establish
stronger play.

## v163 (2026-12-27) — a deal pays from the turn after it is signed

Gold by the turn starts with the next turn of the payer, and a deal is bounded by what the
payer earns after costs and not by the treasury. A stockpile below its cap takes the whole of
a delivery, and a damaged or occupied city stays off the table. The rules are in
`FIDELITY.md`, "What a deal may hold".

The engine before this change measures **16,128 decisions /
`0x37bb_c9b0_030d_a9c8`**. The corrected engine measures **16,171 decisions /
`0x85f0_ae91_eab0_a51b`**. The legacy planning
configuration and the five anchor profiles are unchanged. This re-pin records a rules
boundary and does not establish stronger play.

## v164 (2026-12-27) — the cap comes after the fuel, and a disaster kills civilians only

A full stockpile stays full while its income covers what the units and the Power Plants burn.
Floods, storms, eruptions, reactors and fires wound support units, spare those that retreat when
captured, and take garrison and walls from an Encampment. City-states and Free Cities need no
Power. A visitor listed them (#11321). The rules are in `FIDELITY.md`.

The engine before this change measures **16,171 decisions /
`0x85f0_ae91_eab0_a51b`**. The corrected engine measures **16,322 decisions /
`0xe430_7440_eb29_4129`**. The legacy planning
configuration and the five anchor profiles are unchanged. This re-pin records a rules
boundary and does not establish stronger play.

## v165 (2026-12-27) — sea wonders keep well off the Ice, and starting units arm no city

A sea wonder keeps one hex from Ice for every 256 tiles of the map, 24 at most, and a wonder
that is a lake stands beside no other lake, so some seeds draw another map. The units a player
or a city-state starts with, and prisoners, no longer count for the Strength of its cities.
The rules are in `FIDELITY.md`.

The engine before this change measures **16,322 decisions /
`0xe430_7440_eb29_4129`**. The corrected engine measures **17,869 decisions /
`0x681a_ad8b_db4c_6418`**. The legacy planning
configuration and the five anchor profiles are unchanged. This re-pin records a rules
boundary and does not establish stronger play.

## v166 (2026-12-28) — Barbarian camps follow the game's own functions

A camp raises what the Barbarians have learned and may build, on one clock, and its first Scout
goes further than the next ones. The level of whose land it stands on sets the wait after a
report and the size of a raid, only deaths change how bold it is, and its guard comes out for a
blow and walks back. Games nobody sits at keep the level they had. A visitor listed these
(#12155). The rules are in `FIDELITY.md`, "What a Barbarian camp raises, and when" and "What the
guard of a Barbarian camp does".

The engine before this change measures **17,869 decisions /
`0x681a_ad8b_db4c_6418`**. The corrected engine measures **17,187 decisions /
`0x38ae_c18f_8adc_f330`**. The legacy planning
configuration and the five anchor profiles are unchanged. This re-pin records a rules
boundary and does not establish stronger play.

## v167 (2026-12-28) — city-states finish what half of the majors know, and Free Cities strike back

What half of the living majors know leaves a city-state and the Free Cities one point short of
it, and they study the rest themselves. A levy and a quest end in the change that ends them, a
city-state at peace stops at six units of any kind, and a Free City that is attacked or
pillaged sends a raid once. A visitor listed these (#12155). The rules are in `FIDELITY.md`.

The engine before this change measures **17,187 decisions /
`0x38ae_c18f_8adc_f330`**. The corrected engine measures **17,460 decisions /
`0x3f3d_e8d9_c219_7a12`**. The legacy planning
configuration and the five anchor profiles are unchanged. This re-pin records a rules
boundary and does not establish stronger play.

## v168 (2026-12-30) — two computer players settle on a fair price

A Luxury, a strategic resource and Diplomatic Favor are worth what the player needs them for,
a price settles halfway between what the two would take and pay, and a computer player turns
down a trade that leaves either side less than a quarter of the gain. A fogged player has the
rivals' quotes on every turn it may trade. The owner asked for it. The rules are in
`MECHANICS.md`, "The price two computer players settle on".

The engine before this change measures **17,460 decisions /
`0x3f3d_e8d9_c219_7a12`**. The corrected engine measures **17,445 decisions /
`0xf117_d1dd_9446_f686`**. The legacy planning
configuration and the five anchor profiles are unchanged. This re-pin records a rules
boundary and does not establish stronger play.

## v169 (2026-12-31) — a city-state's guard comes home to upgrade

A city-state's soldier two tiles from its city stood guard there for good. That tile is
often past the border, where the game offers no upgrade, so its Warriors stayed Warriors
with Swordsmen unlocked. It now walks home for an upgrade it can pay for, and its owner no
longer keeps 120 Gold back from a 15 Gold bill. An upgrade also goes straight to the newest
unlocked unit, which alone moves none of the five games. The rules are in `FIDELITY.md`, "An
upgrade goes to the newest unlocked unit".

The engine before this change measures **17,445 decisions /
`0xf117_d1dd_9446_f686`**. The corrected engine measures **17,465 decisions /
`0x25de_b7c1_d25d_7e46`**. The legacy planning
configuration and the five anchor profiles are unchanged. This re-pin records a rules
boundary and does not establish stronger play.
