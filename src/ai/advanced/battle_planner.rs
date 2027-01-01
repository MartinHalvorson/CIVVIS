//! The battle planner: a force's turn planned jointly — the danger field,
//! the kill plan, the heal rotation.
//!
//! The deployed controller plays its units one at a time down a ladder
//! (`advanced_military_step_with_decline`): each unit prices its own attack
//! from where it stands, on an exact clone, with the force's `focus_target`
//! as the one shared hint. `fire-plan` (`fire_plan.rs`) orders that loop so
//! the shooters that can finish a target go first, and `swap-rotation`
//! (`swap_rotation.rs`) trades a wounded front-liner for the fresh unit
//! behind it. Both leave the unit-at-a-time decision in place. What no
//! controller here has done is plan the turn as one decision: which blows,
//! from which tiles, in which order, and which units sit the turn out to
//! heal — priced against what the enemy can do back next turn.
//!
//! This gene does that, in three parts, each its own function with its own
//! tests, and each built on the engine's own arithmetic rather than a copy:
//!
//! 1. **The danger field.** `danger(tile, unit)` is the damage every visible
//!    hostile that can reach and attack `tile` next turn would do to our unit
//!    standing there unfortified, plus the strike of every walled enemy city
//!    or Encampment within two tiles. The reach is `Game::attack_reach`; the
//!    blows are `melee_exchange_strengths` / `ranged_strike_strengths` and
//!    `expected_damage`, evaluated on one speculative probe of the board with
//!    our unit relocated onto the tile — so matchup, terrain, river, support
//!    and promotions are the engine's, not a re-derivation. Cached per
//!    (tile, unit) for the frame.
//! 2. **The kill plan.** Every legal strike each of our units could make —
//!    from its own tile, or after a move to a reachable tile (never a siege
//!    unit that moved) — is a candidate priced with the exact pair. A beam
//!    search (width `BEAM_WIDTH`, at most `MAX_SHOOTERS` shooters and
//!    `MAX_TARGETS` targets) finds the ordered sequence maximising kill value
//!    minus return damage, minus the danger of every end tile, minus a
//!    penalty for a target left at 1–30 hit points with a finisher to spare.
//!    A kill counts only when the cumulative expected damage reaches the hit
//!    points times `KILL_MARGIN`; ranged blows go before a melee finisher;
//!    the value scale is `tactical_attack_result_in`'s, so the gene's
//!    numbers read against the ladder's. Three vetoes: no blow whose return
//!    kills the attacker unless it completes a kill worth more than the
//!    attacker; no blow from a unit under `WOUNDED_STRIKER_HP` unless it is
//!    the finishing blow and its end tile is safe; and no melee into a walled
//!    city — cities are not targets here at all (see below). The chosen
//!    sequence is then replayed on ONE speculative clone through
//!    `tactical_attack_result_in` and blows the clone refuses are dropped,
//!    before the survivors are applied in order, moves first.
//! 3. **The heal rotation.** A unit under `ROTATE_HP`, or standing where the
//!    danger exceeds its hit points minus `ROTATE_DANGER_MARGIN`, that is
//!    not a planned striker moves to the nearest reachable tile with no
//!    danger — preferring a City Center or district, friendly ground, and a
//!    tile beside an `adjacent_heal` support unit — and fortifies. It is then
//!    kept out of the kill plan until it is back at `RETURN_HP`
//!    (`battle_planner_recovering`, cleared on death). Where a fresh friend
//!    stands adjacent, further from the enemy and `Action::Swap` is legal,
//!    the swap is preferred so the tile stays held.
//!
//! 4. **The positions plan** (`battle-planner-2` only). After the kill plan
//!    and the rotation, every advancing or engaging force lays out *slots*
//!    against the enemy contact and the objective — never against the
//!    group's own anchor — and the members that were given no strike and no
//!    rotation are placed in them by a minimum-cost assignment. Front slots
//!    (Vanguard and Mobile) stand at distance one from the nearest contacts,
//!    on our side, scored by `tile_defense_bonus` and a river between slot
//!    and enemy; with no enemy within `CONTACT_BAND` they stand at the
//!    front's depth from the objective instead. Shooter slots stand at
//!    attack range from the most finishable targets with line of sight and a
//!    front slot between them and the enemy, or one tile further back where
//!    no front slot covers them; siege slots in range of the
//!    objective city behind a front slot; support slots beside the most
//!    front slots; and a unit under `HEAL_SLOT_HP`, where the board heals,
//!    takes a heal slot — a tile the field reads as zero, a district or
//!    friendly ground preferred — and enters the recovery. Units go to slots
//!    by the Hungarian method on route turns plus danger past the unit's
//!    spare hit points; a lethal slot is never taken. A unit with a blow to
//!    offer — the kill plan's shooters, spent or declined, and any unit with
//!    an enemy city in its attack reach — is not placed: it stays the
//!    ladder's, which prices the blow on its own clone exactly as version
//!    one does. Every assigned tile is
//!    reserved, each unit's end tile this turn is chosen against the
//!    reservations, and the moves are issued front to rear so a rear unit
//!    can enter the tile a front unit vacates. On the approach — no enemy
//!    within `close_as_a_body::CONTACT_RANGE` of any member — no unit ends
//!    more than the body's pace plus one closer to the objective than the
//!    slowest member stood; in contact nothing is paced. Cohesion here is a
//!    property of the slot layout alone: there is no scored adjacency or
//!    support term, which `docs/TACTICS.md` §4 and §7 measured null and
//!    refuted.
//!
//! Units the plan has ordered are marked (`battle_planner_ordered`) and the
//! per-unit ladder leaves them alone for the turn; everyone else plays the
//! ladder exactly as before. Under version one `coordinated_tactical_step`
//! moves every unit that is not striking; under version two it moves only
//! the units the positions plan did not place — a unit without a group, a
//! scout, a garrison, a member of a holding or mustering force, or one whose
//! every slot was unreachable or lethal — so behaviour changes only where a
//! slot plan exists. One version of the family plays: `enable_battle_planner_2`
//! turns version one off, and the seam reads `battle_planner_on()`.
//!
//! **Cities are not kill-plan targets.** A blow on a City Center is priced
//! by `city_take_damage` — walls absorb a share that depends on the wall
//! fraction and the attacker's class — and its value is progress, not a
//! kill. The ladder already prices that on an exact clone; a siege unit
//! within range of an enemy city is therefore left to the ladder rather than
//! spent on a unit shot, and the walls veto is satisfied by construction.
//! Pricing the assault jointly is the follow-up this module leaves room for.
//!
//! **Arenas that do not heal.** `healing_step` refuses recovery on a
//! Tactics board with healing off, because nothing recovers there and a
//! unit pulled out never comes back. The rotation follows the same rule: on
//! such a board only the lethal trigger fires — a unit the field says would
//! be removed next turn still steps out of reach — and nothing is
//! remembered, so a unit is never walked out of reach one turn and back
//! into it the next.
//!
//! `Kind::OptIn`, off in `AdvancedAi::new()` and `legacy()`, byte-identical
//! when off: `plan_battle` returns before it reads the board, the ordered
//! set is empty, and the ladder's own `prioritize_immediate_kills` and
//! `plan_fire` run as they always have. Priced on the arena first
//! (`battle_bench`, `doctrine_arena --a advanced+battle-planner`); the
//! whole-game screen is the no-harm check (`docs/DOCTRINE_ARENA.md`, "The
//! gate for a tactical gene").

//!
//! **Version three** (`battle-planner-3`, `enable_battle_planner_3` turns
//! versions one and two off; `battle_planner_on()` covers all three) is
//! version two plus three readings of the wider machinery:
//!
//! - **The taker is the siege's.** A unit `siege_train.rs` has reserved
//!   (`unit_is_reserved`) is skipped by the kill plan, the heal rotation and
//!   the positions plan — the Take blow is the siege train's own step, and
//!   the planner never spends the unit that walks in.
//! - **The host's price beats the closed form.** Where
//!   `Game::host_preview` holds the host's own `SimulateAttackInto` reading
//!   for a `(unit, target, ranged)` pair (a `preview` order answered the
//!   frame before), the candidate carries the host's damage both ways in
//!   place of `expected_damage`'s centre roll, and a blow the host says
//!   kills the attacker is vetoed outright — no kill is worth the unit on
//!   the host's word. Native boards hold no previews, so the closed form
//!   stands there.
//! - **Asking for the price.** Before the search, the top
//!   [`MAX_WANTED_PREVIEWS`] candidate pairs by closed-form damage from the
//!   unit's own tile that have no host reading yet are published through
//!   [`AdvancedAi::wanted_previews`]; `civvis_orders` turns them into
//!   `preview` orders ahead of the frame's strikes, and the answers reach
//!   `Game::host_previews` on the turn's next frame.

//!
//! **`strike-reach`** (opt-in, separate from the version family so any
//! version can carry it): the danger field's reach. Read off
//! `Game::attack_reach`, a hostile's reach is the movement flood's, and
//! `flow_past` writes zero movement into a tile that enters our zone of
//! control — so a melee unit two tiles off could not close and strike, and a
//! shooter one step out of range could not step and shoot, and the field read
//! zero at every tile only such a unit could hit. The engine does not resolve
//! a blow that way: a unit stopped by a zone of control keeps its unused
//! movement for the attack (`approach_reach`, `do_attack`), and on the live
//! host it is the ordinary way a unit dies — measured over the seven games of
//! 2026-09-02 with the planner on, the rotation stood 58 units on a tile the
//! field read as zero that were killed there, 36 of the killers in sight at
//! the start of the turn and 34 of those within one move and a blow, 17 of
//! them melee at exactly two tiles. With the gene on, `DangerField` stands
//! each hostile at the start of its own turn on the probe (full movement, no
//! zone-of-control memory), takes `approach_reach` for the tiles it can end
//! on with the movement it keeps there, and counts a melee blow on every
//! neighbour of a stand with movement left and a ranged blow on every tile in
//! range of one (a siege unit only from its own tile, as before). On the
//! mirrored board — `MIRRORED_SEAT` with `Game::host_observed` filled — the
//! ranged blow also drops the per-unit line-of-sight test: a Civilization VI
//! ranged attack needs the target tile visible to the player, not a line from
//! the unit, and the barbarian's other units see for it. Native boards keep
//! the test, which is the engine's own `do_ranged` rule there. The kill plan,
//! the rotation and the positions plan read the same field, so all three
//! move with it; nothing else changes.
//! **`safest-stand`** (opt-in, separate from the version family): the
//! rotation's answer when no tile in reach reads as zero. Until this the
//! rotation skipped such a unit in silence and the ladder played it — over
//! the seven live games of 2026-09-02 the largest row of the loss taxonomy
//! (38 of 145) was a unit killed under 50 hit points that the rotation had
//! logged nothing for, and twelve of those were a ladder attack by the
//! wounded unit. With the gene on, `least_danger_stand` ranks the unit's own
//! tile and every reachable tile by the field's reading, then the heal
//! preference, then the distance, and the unit takes the least — moving if it
//! is elsewhere, holding if it is here — and fortifies, marked ordered and
//! recovering like any rotation. Two refusals: a stand the field says would
//! still remove the unit is no stand (the ladder keeps it for a last blow),
//! and an exposed-but-healthy unit falls back only where the step cuts the
//! danger by `ROTATE_DANGER_MARGIN`. Census `battle_plan_fallbacks`; the
//! rotation's Decision line says "falls back to the least danger" or "holds
//! under fire and fortifies".
//! **`doomed-blow-veto`** (opt-in, separate from the version family): the
//! plan leaves every unit with a legal blow it did not spend to the ladder,
//! which prices the blow on its own clone and takes it more often — and the
//! ladder's reply price reads the movement flood, not the danger field.
//! Twelve of the 145 losses in the 2026-09-02 taxonomy were such an attack:
//! the unit struck, stood beside its target, and was removed on the enemy's
//! turn. With the gene on, `doomed_shooters` reads every candidate blow of
//! every shooter — return damage (a melee blow's) plus the field's danger at
//! the stand — and a shooter with no blow that leaves it above zero is not
//! armed: if it is wounded or exposed where it stands the rotation takes it
//! out of reach (or to the least danger under `safest-stand`); if it is safe
//! where it stands it holds that ground and fortifies — the ladder's attack
//! is the one thing denied it. (The first cut rotated every doomed unit and
//! read −338 ± 84 on the_ridge: a unit safe on its hill was walked off it.)
//! A unit with one survivable blow keeps the ladder's freedom, and
//! the kill plan's own vetoes and values are unchanged. Census
//! `battle_plan_doomed`; one Decision line per plan when it fires.

use crate::shared_sort::SharedSort;
use crate::small_list::SmallList;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::close_as_a_body::{BODY_PACE_SLACK, CONTACT_RANGE};
use super::last_orders::OrderStep;
use super::{AdvancedAi, AppliedAttack, ForceGroup, ForcePosture, ForceRole, StrategicPlan};
use crate::game::{effective_strength, Action, Game};
use crate::think;
use crate::Pos;

/// Planned damage over the target's hit points before a kill is counted.
/// The engine's roll runs 19% either side of the centre, so a plan at the
/// centre fails half the time; fifteen percent is the same margin
/// `fire_plan` chose, and the same reason.
pub(super) const KILL_MARGIN: f64 = 1.15;
/// States kept at each depth of the sequence search.
pub(super) const BEAM_WIDTH: usize = 32;
/// Shooters a plan may spend, and the search depth.
pub(super) const MAX_SHOOTERS: usize = 12;
/// Targets a plan considers at once.
pub(super) const MAX_TARGETS: usize = 8;
/// `battle-planner-3`: candidate pairs asked of the host a frame, by
/// closed-form damage.
pub(super) const MAX_WANTED_PREVIEWS: usize = 24;
/// A pair the plan wants the host to price: `(unit, target tile, ranged)`.
pub type WantedPreview = (u32, Pos, bool);
/// Stands kept per (shooter, target): the unit's own tile, then the safest.
const FROM_TILES_PER_PAIR: usize = 3;
/// How much of next turn's expected damage a striker's end tile costs, on
/// the ladder's attacker-loss scale. Half: the enemy has to choose to spend
/// its blows there, and the ladder's own reply search prices a forcing reply
/// at `trade_caution`, not at par.
const DANGER_WEIGHT: f64 = 0.5;
/// A unit under this strikes only to finish a kill, and only from safety.
pub(super) const WOUNDED_STRIKER_HP: i32 = 50;
/// `falling-city-outranks-the-heal`: a hostile city with no walls standing
/// at or under this health is falling.
pub(super) const FALLING_CITY_HP: i32 = 50;
/// `falling-city-outranks-the-heal`: how near a falling city calls a
/// recovering melee unit back: the muster line, two marching turns. The
/// G428 takers held to heal seven tiles from Yokohama.
pub(super) const FALLING_CITY_REACH: i32 = 8;
/// A unit under this is rotated out to heal where the board heals.
pub(super) const ROTATE_HP: i32 = 50;
/// A rotated unit rejoins the kill plan at this.
pub(super) const RETURN_HP: i32 = 80;
/// Danger above `hp - this` rotates a unit whatever its hit points.
pub(super) const ROTATE_DANGER_MARGIN: i32 = 20;
/// A target left at or under this, with a finisher to spare, is a plan that
/// chipped: the penalty says finish it or leave it whole.
const UNFINISHED_HP: f64 = 30.0;
const UNFINISHED_PENALTY_SHARE: f64 = 0.35;
/// The relief in a swap has to be this much healthier; `swap_rotation`'s
/// `ROTATION_HP_MARGIN`, for the same reason.
const RELIEF_HP_MARGIN: i32 = 25;
/// Danger this small is none: the field sums exact blows, so zero is zero.
const NO_DANGER: f64 = 1e-9;
/// `battle-planner-2`: a visible hostile within this many tiles of a member
/// is a contact, and the slots are laid against the contacts rather than
/// the objective.
pub(super) const CONTACT_BAND: i32 = 3;
/// `battle-planner-2`: a member under this, where the board heals, takes a
/// heal slot instead of a role slot and enters the recovery. Above
/// `ROTATE_HP`, which the rotation already handles, and below the return.
pub(super) const HEAL_SLOT_HP: i32 = 60;
/// `battle-planner-2`: hit points a unit keeps in hand before the danger at
/// a slot starts to cost it turns in the assignment.
const DANGER_FREE_HP: i32 = 30;
/// `battle-planner-2`: route turns one hit point of danger past the spare
/// hit points costs. Twenty points past them weigh a turn of marching.
const DANGER_COST_PER_HP: f64 = 0.05;
/// `battle-planner-2`: members one plan places; the rest keep today's step.
const MAX_PLANNED_UNITS: usize = 20;
/// The most steps of its route a unit takes in one turn: more than any land
/// unit's Movement, so its Movement is what ends the walk.
const MAX_ROUTE_STEPS: usize = 12;
/// `battle-planner-2`: a river between a front slot and the enemy it faces,
/// on `tile_defense_bonus`'s scale, where a hill is three.
const RIVER_SLOT_BONUS: f64 = 5.0;
/// `battle-planner-2`: slot tiles are sought this far around each contact,
/// or around the objective.
const SLOT_RADIUS: i32 = 4;
/// `battle-planner-2`: the most finishable contacts shooter slots are laid
/// against.
const SHOOTER_TARGETS: usize = 3;
/// `battle-planner-2`: a pairing the assignment must not make — unreachable,
/// or lethal. Finite so the potentials stay finite.
const UNASSIGNABLE: f64 = 1.0e6;
/// `battle-planner-2`: maximum distance behind the group's median distance to
/// the target before a trailing reinforcement is treated as a straggler rather
/// than anchoring the approach `pace_floor`.
const PACE_STRAGGLER_GAP: i32 = 8;
/// `battle-planner-2`: maximum local strength ratio for a land force near a
/// friendly walled city to anchor defensively behind its walls instead of
/// sallying out to `depth == 1` of the besiegers.
const WALL_DEFENSE_RATIO_CEILING: f64 = 1.15;
/// `battle-planner-2`: how close a land force's anchor must stand to a
/// friendly walled city to anchor its defensive formation there.
const WALL_ANCHOR_FORCE_RADIUS: i32 = 4;
/// `battle-planner-2`: how close a visible hostile land soldier must stand to
/// a friendly walled city to count as approaching or besieging it.
const WALL_BESIEGER_APPROACH_RADIUS: i32 = 8;
/// `battle-planner-2`: outer defense HP at or below which a walled city's
/// breach is imminent (or already open), shifting one melee defender onto the
/// best enemy capture approach tile.
const WALL_BREACH_IMMINENT_HP: i32 = 40;
/// `battle-planner-2`: fractional threshold denominator (`wall_hp * 3 <=
/// max_wall_hp`) for higher wall tiers whose breach is imminent before outer
/// defense HP drops all the way to `WALL_BREACH_IMMINENT_HP`.
const WALL_BREACH_IMMINENT_RATIO_DEN: i32 = 3;
/// `battle-planner-2`: maximum distance from a walled city for a visible
/// hostile melee capturer to trigger breach ring-blocking.
const WALL_BREACH_CAPTURER_RADIUS: i32 = 5;

/// Effective combat threat of a unit for kill/damage prioritization: uses the
/// strongest of its defending melee strength, ranged attack strength, and
/// bombard strength so glass-cannon shooters and siege engines are not
/// undervalued behind basic melee infantry.
fn threat_strength(g: &Game, unit: &crate::game::Unit) -> f64 {
    let spec = &g.rules.units[unit.kind];
    g.unit_strength(unit, true)
        .max(spec.ranged_attack_strength())
        .max(spec.bombard_strength)
}

/// A kill's worth, on `tactical_attack_result_in`'s scale. Ranged and siege
/// attackers deliver zero-retaliation damage each turn and are priced on par
/// with melee capturers rather than discounted by their low melee defence.
fn unit_value(cost: f64, strength: f64, siege: bool, captures: bool, ranged: bool) -> f64 {
    190.0
        + cost * 0.45
        + strength * 1.8
        + if siege { 65.0 } else { 0.0 }
        + if captures { 30.0 } else { 0.0 }
        + if ranged && !siege { 30.0 } else { 0.0 }
}

/// Damage that leaves the defender standing, on the same scale.
fn damage_value(damage: f64, strength: f64, siege: bool, captures: bool, ranged: bool) -> f64 {
    damage * (1.0 + strength / 100.0)
        + if siege { 18.0 } else { 0.0 }
        + if captures { 6.0 } else { 0.0 }
        + if ranged && !siege { 6.0 } else { 0.0 }
}

/// Hit points our attacker gives up, on the same scale.
fn loss_value(hp_lost: f64, cost: f64) -> f64 {
    hp_lost * (1.25 + cost / 800.0)
}

/// Our attacker removed, on the same scale.
fn death_value(cost: f64) -> f64 {
    230.0 + cost * 0.65
}

/// The term `effective_strength` takes off a wounded unit. Used only to
/// recover a strength's base from the engine's effective reading, so the
/// same base can be re-read at a planned hit-point total through
/// `effective_strength` itself.
pub(super) fn wounded_penalty(hp: i32) -> f64 {
    crate::game::wounded_penalty(hp)
}

/// Whether `pid` is the live seat on a mirrored board: the one place the host
/// has shown the seat what it can see. Empty everywhere else, including every
/// arena and screen board, so a rule keyed on it is inert there.
pub(super) fn mirrored_board(g: &Game, pid: usize) -> bool {
    pid == crate::game::MIRRORED_SEAT && !g.host_observed.is_empty()
}

/// `strike-reach`: every tile the hostile `uid` could strike on its next
/// turn, read the way the engine resolves the blow rather than the way the
/// movement flood records it. The hostile is taken at the start of its own
/// turn — full movement, no zone-of-control memory from the turn it has just
/// ended — `approach_reach` gives the tiles it can end on with the movement
/// it keeps there (a zone-of-control stop keeps it; `flow_past` zeroes it),
/// and from its own tile and every stand with movement left it strikes each
/// neighbour (melee) or each tile in range (ranged; a siege unit only from
/// its own tile unless it may attack after moving). Ranged blows keep the
/// engine's line-of-sight test on a native board and drop it on the mirrored
/// one, where the host's rule is the player's visibility. Ascending and
/// distinct, like `attack_reach`.
///
/// ★★★ IT READS THE BOARD IT IS GIVEN. Until 2026-11-11 this took `&mut
/// Game`, wrote the hostile's turn state fresh, flooded, and wrote it back,
/// so every caller first made a copy of the game to hand it. Now the flood
/// is asked for the fresh turn directly
/// (`Game::approach_arrivals_on_a_fresh_turn`, where the argument that the
/// two are the same flood is written down). `strike_reach_tests` keeps the
/// old route as its reference.
#[derive(Clone, Copy, PartialEq, Eq)]
struct StrikeBoardStamp {
    rules_ptr: usize,
    grid: crate::world::TileGridWeak,
    is_mirrored: bool,
    turn: u32,
    board_fp: u64,
}

struct StrikeReachBoardSlot {
    stamp: Option<StrikeBoardStamp>,
    rules: std::sync::Weak<crate::rules::Rules>,
    entries: crate::fast_map::FastMap<u32, Arc<[Pos]>>,
}

impl StrikeReachBoardSlot {
    fn new() -> Self {
        Self {
            stamp: None,
            rules: std::sync::Weak::new(),
            entries: crate::fast_map::FastMap::default(),
        }
    }
}

struct StrikeReachBoardCache {
    slots: [StrikeReachBoardSlot; 4],
}

impl StrikeReachBoardCache {
    fn new() -> Self {
        Self {
            slots: [
                StrikeReachBoardSlot::new(),
                StrikeReachBoardSlot::new(),
                StrikeReachBoardSlot::new(),
                StrikeReachBoardSlot::new(),
            ],
        }
    }
}

#[inline]
fn strike_board_stamp(g: &Game, pid: usize) -> Option<StrikeBoardStamp> {
    if !g.host_unit_facts.is_empty() || !g.great_person_plots.is_empty() {
        return None;
    }
    Some(StrikeBoardStamp {
        rules_ptr: Arc::as_ptr(&g.rules) as usize,
        grid: g.map.tiles.weak_token(),
        is_mirrored: mirrored_board(g, pid),
        turn: g.turn,
        board_fp: crate::ai::BasicAi::attack_envelope_fingerprint(g, None),
    })
}

#[inline]
fn empty_pos_arc() -> Arc<[Pos]> {
    static EMPTY: std::sync::OnceLock<Arc<[Pos]>> = std::sync::OnceLock::new();
    Arc::clone(EMPTY.get_or_init(|| Arc::from(Vec::<Pos>::new())))
}

/// Shared-slice variant of [`strike_reach_of`] backed by an exact 2-slot MRU
/// per-board TLS cache so `MovementReachCache`, `DangerField::with_reach`
/// and `AdvancedAi::danger_field` share identical board queries
/// without re-flooding or evicting the main board on speculative probes.
pub(crate) fn strike_reach_of_shared(g: &Game, pid: usize, uid: u32) -> Arc<[Pos]> {
    let Some(stamp) = strike_board_stamp(g, pid) else {
        return Arc::from(strike_reach_reading(g, pid, uid));
    };
    let hit = STRIKE_REACH_BOARD_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        let pos = cache
            .slots
            .iter()
            .position(|s| s.stamp == Some(stamp) && s.rules.strong_count() > 0)?;
        if pos != 0 {
            cache.slots[..=pos].rotate_right(1);
        }
        cache.slots[0].entries.get(&uid).map(Arc::clone)
    });
    if let Some(cached) = hit {
        return cached;
    }
    let built: Arc<[Pos]> = Arc::from(strike_reach_reading(g, pid, uid));
    STRIKE_REACH_BOARD_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if let Some(pos) = cache
            .slots
            .iter()
            .position(|s| s.stamp == Some(stamp) && s.rules.strong_count() > 0)
        {
            if pos != 0 {
                cache.slots[..=pos].rotate_right(1);
            }
            cache.slots[0].entries.insert(uid, Arc::clone(&built));
        } else {
            cache.slots.rotate_right(1);
            let slot = &mut cache.slots[0];
            slot.entries.clear();
            slot.stamp = Some(stamp);
            slot.rules = Arc::downgrade(&g.rules);
            slot.entries.insert(uid, Arc::clone(&built));
        }
    });
    built
}

pub(crate) fn strike_reach_of(g: &Game, pid: usize, uid: u32) -> Vec<Pos> {
    strike_reach_of_shared(g, pid, uid).to_vec()
}

/// Word-tracked TLS bitset for accumulating tile-index sets across one or more
/// `strikes_from_stands` calls without heap allocation or full-map zeroing.
pub(super) struct StrikeBitAccumulator {
    words: Vec<u64>,
    min_word: usize,
    max_word: usize,
}

impl StrikeBitAccumulator {
    const fn new() -> Self {
        Self {
            words: Vec::new(),
            min_word: usize::MAX,
            max_word: 0,
        }
    }

    pub(super) fn prepare(&mut self, n_tiles: usize) {
        let needed = n_tiles.div_ceil(64);
        if self.words.len() < needed {
            self.words.resize(needed, 0);
        }
        self.min_word = usize::MAX;
        self.max_word = 0;
    }

    #[inline]
    pub(super) fn mark(&mut self, idx: usize) {
        let w = idx >> 6;
        self.words[w] |= 1u64 << (idx & 63);
        if w < self.min_word {
            self.min_word = w;
        }
        if w > self.max_word {
            self.max_word = w;
        }
    }

    #[inline]
    fn contains(&self, idx: usize) -> bool {
        (self.words[idx >> 6] & (1u64 << (idx & 63))) != 0
    }

    pub(super) fn drain_positions(&mut self, tiles: &[crate::world::Tile], out: &mut Vec<Pos>) {
        if self.min_word > self.max_word {
            return;
        }
        for w in self.min_word..=self.max_word {
            let mut bits = self.words[w];
            if bits == 0 {
                continue;
            }
            self.words[w] = 0;
            let base = w << 6;
            while bits != 0 {
                let b = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                out.push(tiles[base + b].pos);
            }
        }
        self.min_word = usize::MAX;
        self.max_word = 0;
    }

    pub(super) fn clear_dirty(&mut self) {
        if self.min_word <= self.max_word {
            self.words[self.min_word..=self.max_word].fill(0);
            self.min_word = usize::MAX;
            self.max_word = 0;
        }
    }
}

thread_local! {
    static STRIKE_STANDS_SCRATCH: std::cell::RefCell<Vec<(Pos, f64)>> =
        const { std::cell::RefCell::new(Vec::new()) };
    static STRIKE_BITS_SCRATCH: std::cell::RefCell<StrikeBitAccumulator> =
        const { std::cell::RefCell::new(StrikeBitAccumulator::new()) };
    static STRIKE_REACH_BOARD_CACHE: std::cell::RefCell<StrikeReachBoardCache> =
        std::cell::RefCell::new(StrikeReachBoardCache::new());
}

pub(super) fn with_strike_bits<R>(
    n_tiles: usize,
    f: impl FnOnce(&mut StrikeBitAccumulator) -> R,
) -> R {
    let mut acc = STRIKE_BITS_SCRATCH
        .with(|cell| std::mem::replace(&mut *cell.borrow_mut(), StrikeBitAccumulator::new()));
    acc.prepare(n_tiles);
    let out = f(&mut acc);
    acc.clear_dirty();
    STRIKE_BITS_SCRATCH.with(|cell| {
        let mut slot = cell.borrow_mut();
        if acc.words.capacity() > slot.words.capacity() {
            *slot = acc;
        }
    });
    out
}

const RING1_DIRS: [Pos; 6] = [(1, 0), (1, -1), (0, -1), (-1, 0), (-1, 1), (0, 1)];

/// [`strike_reach_of`], read off the board without its cache.
fn strike_reach_reading(g: &Game, pid: usize, uid: u32) -> Vec<Pos> {
    let Some(unit) = g.units.get(&uid) else {
        return Vec::new();
    };
    let spec = &g.rules.units[unit.kind];
    if spec.class != "military" || !(spec.is_melee_capable() || spec.has_ranged_attack()) {
        return Vec::new();
    }
    if spec.domain.as_deref() == Some("air") {
        return g.attack_reach(uid);
    }
    let max_moves = g.unit_max_moves(uid);
    if max_moves <= 0.0 {
        return Vec::new();
    }
    let tiles = g.map.tiles.values().as_slice();
    let mut out = Vec::new();
    with_strike_bits(tiles.len(), |acc| {
        strike_reach_reading_into(g, pid, uid, max_moves, acc);
        acc.drain_positions(tiles, &mut out);
    });
    out
}

fn strike_reach_reading_into(
    g: &Game,
    pid: usize,
    uid: u32,
    max_moves: f64,
    acc: &mut StrikeBitAccumulator,
) {
    let unit = &g.units[&uid];
    let spec = &g.rules.units[unit.kind];
    let mut stands = STRIKE_STANDS_SCRATCH.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
    stands.clear();
    stands.push((unit.pos, max_moves));
    let only_from_origin = !spec.is_melee_capable()
        && spec.has_ranged_attack()
        && spec.sets_up()
        && !g.siege_may_attack_after_moving(unit);
    if !only_from_origin {
        g.approach_arrivals_on_a_fresh_turn(uid, &mut stands);
    }
    mark_strikes_from_stands(g, pid, uid, &stands, acc);
    stands.clear();
    STRIKE_STANDS_SCRATCH.with(|cell| {
        let mut slot = cell.borrow_mut();
        if stands.capacity() > slot.capacity() {
            *slot = stands;
        }
    });
}

/// A unit [`DangerField::with_reach`] prices: a visible military unit of a
/// seat at war with `pid` that can strike at all. Visible is in this seat's
/// sight (`visible`, its vision frame) and not hidden by camouflage: the live
/// board holds no other hostile.
pub(super) fn hostile_in_field(
    g: &Game,
    pid: usize,
    visible: Option<&crate::world::TileBits>,
    unit: &crate::game::Unit,
) -> bool {
    if unit.owner == pid || !g.is_at_war(pid, unit.owner) {
        return false;
    }
    let spec = &g.rules.units[unit.kind];
    spec.class == "military"
        && (spec.is_melee_capable() || spec.has_ranged_attack())
        && visible.is_none_or(|visible| g.sees(visible, unit.pos))
        && g.unit_detected_by(unit, pid)
}

/// The reference for [`strike_reach_of`]: the route it took before it read
/// the board, standing the hostile up on a board it may write to.
#[cfg(test)]
pub(crate) fn strike_reach_by_standing_the_hostile_up(
    probe: &mut Game,
    pid: usize,
    uid: u32,
) -> Vec<Pos> {
    let Some(saved) = probe.units.get(&uid).cloned() else {
        return Vec::new();
    };
    let spec = &probe.rules.units[saved.kind];
    if spec.class != "military" || !(spec.is_melee_capable() || spec.has_ranged_attack()) {
        return Vec::new();
    }
    if spec.domain.as_deref() == Some("air") {
        return probe.attack_reach(uid);
    }
    let max_moves = probe.unit_max_moves(uid);
    if max_moves <= 0.0 {
        return Vec::new();
    }
    if let Some(live) = probe.units.get_mut(&uid) {
        live.moves_left = max_moves;
        live.moved = false;
        live.acted = false;
        live.zoc_stopped = false;
        live.started_turn_in_zoc = false;
    }
    let mut stands: Vec<(Pos, f64)> = vec![(saved.pos, max_moves)];
    stands.extend(probe.approach_arrivals(uid));
    if let Some(live) = probe.units.get_mut(&uid) {
        *live = saved;
    }
    strikes_from_stands(probe, pid, uid, stands)
}

/// Every tile `uid` strikes from its own tile and from each stand it reaches
/// with movement left. `stands` leads with the unit's own tile.
#[cfg(test)]
fn strikes_from_stands(g: &Game, pid: usize, uid: u32, stands: Vec<(Pos, f64)>) -> Vec<Pos> {
    let tiles = g.map.tiles.values().as_slice();
    let mut out = Vec::new();
    with_strike_bits(tiles.len(), |acc| {
        mark_strikes_from_stands(g, pid, uid, &stands, acc);
        acc.drain_positions(tiles, &mut out);
    });
    out
}

/// Every tile `uid` strikes from its own tile and from each stand it reaches
/// with movement left. `stands` leads with the unit's own tile.
fn mark_strikes_from_stands(
    g: &Game,
    pid: usize,
    uid: u32,
    stands: &[(Pos, f64)],
    shot: &mut StrikeBitAccumulator,
) {
    mark_strikes_from_stands_inner(g, pid, uid, stands, false, shot);
}

fn mark_strikes_from_stands_inner(
    g: &Game,
    pid: usize,
    uid: u32,
    stands: &[(Pos, f64)],
    allow_all_siege_stands: bool,
    shot: &mut StrikeBitAccumulator,
) {
    let unit = &g.units[&uid];
    let spec = &g.rules.units[unit.kind];
    let melee = spec.is_melee_capable();
    let ranged = spec.has_ranged_attack();
    let sets_up = spec.sets_up();
    let sea = spec.domain.as_deref() == Some("sea");
    let range = if ranged {
        g.unit_attack_range(uid).max(1)
    } else {
        0
    };
    let after_move = ranged && sets_up && g.siege_may_attack_after_moving(unit);
    let host_sight = mirrored_board(g, pid);
    let see_through_woods = ranged && !host_sight && g.unit_sees_through_woods(unit);
    let land_only_melee = !sea && unit.kind != "giant_death_robot";
    let grid = &g.map.tiles;
    let tiles = grid.values().as_slice();
    let nbr_table = g.map.cached_neighbor_indices();
    let tables = g.movement_tables();
    let width = g.map.width;
    let height = g.map.height;
    let slots = grid.slot_slice();
    let dense_grid = grid.is_complete_dense()
        && width > 0
        && height > 0
        && slots.len() == (width * height) as usize;
    let flat_ring2_map = !host_sight
        && range >= 2
        && g.map.topology.wraps_east_west()
        && g.map.sphere().is_none()
        && width > 4;
    let dense_ring2 = flat_ring2_map && dense_grid;
    let direct_range3 = flat_ring2_map && width > range.saturating_mul(2);
    let ring_idx_at = |q: i32, r: i32| -> Option<usize> {
        if dense_ring2 {
            if r < 0 || r >= height {
                return None;
            }
            let mut col = q + (r >> 1);
            if col < 0 {
                col += width;
            } else if col >= width {
                col -= width;
            }
            debug_assert!((0..width).contains(&col));
            Some(slots[(r * width + col) as usize] as usize)
        } else {
            grid.index_of(crate::hex::canon((q, r), width))
        }
    };
    for &(from, kept) in stands {
        if kept <= 0.0 {
            continue;
        }
        let from_idx = if dense_grid {
            let col = from.0 + (from.1 >> 1);
            if (col as u32) < (width as u32) && (from.1 as u32) < (height as u32) {
                Some(slots[(from.1 * width + col) as usize] as usize)
            } else {
                None
            }
        } else {
            grid.index_of(from)
        };
        // A land unit standing on water is embarked there and strikes nothing.
        let embarked = !sea
            && from_idx
                .map(|i| &tiles[i])
                .or_else(|| g.map.get(from))
                .is_some_and(|tile| tables.is_water(tile));
        if embarked {
            continue;
        }
        if melee {
            if let Some(fi) = from_idx {
                let nbrs = match nbr_table {
                    Some(adj) => adj[fi],
                    None => g.map.neighbor_indices(fi),
                };
                for &ni in nbrs.as_slice() {
                    let index = ni as usize;
                    if !shot.contains(index) {
                        let ok = if land_only_melee {
                            !tables.is_water(&tiles[index])
                        } else {
                            g.unit_can_melee_target_domain(uid, tiles[index].pos)
                        };
                        if ok {
                            shot.mark(index);
                        }
                    }
                }
            } else {
                for target in g.nbrs(from) {
                    if let Some(index) = grid.index_of(target) {
                        if !shot.contains(index) && g.unit_can_melee_target_domain(uid, target) {
                            shot.mark(index);
                        }
                    }
                }
            }
        }
        if ranged && (!sets_up || allow_all_siege_stands || from == unit.pos || after_move) {
            if range == 1 {
                if let Some(fi) = from_idx {
                    let nbrs = match nbr_table {
                        Some(adj) => adj[fi],
                        None => g.map.neighbor_indices(fi),
                    };
                    for &ni in nbrs.as_slice() {
                        shot.mark(ni as usize);
                    }
                } else {
                    for target in g.nbrs(from) {
                        if let Some(index) = grid.index_of(target) {
                            shot.mark(index);
                        }
                    }
                }
            } else if let Some(from_i) = from_idx.filter(|_| flat_ring2_map) {
                let from_col = from.0 + (from.1 >> 1);
                let interior_ring2 = dense_ring2
                    && from.1 >= 2
                    && from.1 + 2 < height
                    && from_col >= 2
                    && from_col + 2 < width;
                let mut ring1_idx = [usize::MAX; 6];
                let mut ring2_unmarked = [(usize::MAX, 0u8, 0u8); 12];
                let mut ring2_len = 0usize;
                if interior_ring2 {
                    for (k, &(dq, dr)) in RING1_DIRS.iter().enumerate() {
                        let r = from.1 + dr;
                        let col = from.0 + dq + (r >> 1);
                        let idx = slots[(r * width + col) as usize] as usize;
                        ring1_idx[k] = idx;
                        shot.mark(idx);
                    }
                    for (k, &(dq1, dr1)) in RING1_DIRS.iter().enumerate() {
                        let r1 = from.1 + dr1 * 2;
                        let c1 = from.0 + dq1 * 2 + (r1 >> 1);
                        let idx1 = slots[(r1 * width + c1) as usize] as usize;
                        if !shot.contains(idx1) {
                            ring2_unmarked[ring2_len] = (idx1, k as u8, k as u8);
                            ring2_len += 1;
                        }
                        let next = if k == 5 { 0 } else { k + 1 };
                        let (dq2, dr2) = RING1_DIRS[next];
                        let r2 = from.1 + dr1 + dr2;
                        let c2 = from.0 + dq1 + dq2 + (r2 >> 1);
                        let idx2 = slots[(r2 * width + c2) as usize] as usize;
                        if !shot.contains(idx2) {
                            ring2_unmarked[ring2_len] = (idx2, k as u8, next as u8);
                            ring2_len += 1;
                        }
                    }
                } else {
                    for (k, &(dq, dr)) in RING1_DIRS.iter().enumerate() {
                        if let Some(idx) = ring_idx_at(from.0 + dq, from.1 + dr) {
                            ring1_idx[k] = idx;
                            shot.mark(idx);
                        }
                    }
                    for (k, &(dq1, dr1)) in RING1_DIRS.iter().enumerate() {
                        if let Some(idx) = ring_idx_at(from.0 + dq1 * 2, from.1 + dr1 * 2) {
                            if !shot.contains(idx) {
                                ring2_unmarked[ring2_len] = (idx, k as u8, k as u8);
                                ring2_len += 1;
                            }
                        }
                        let next = if k == 5 { 0 } else { k + 1 };
                        let (dq2, dr2) = RING1_DIRS[next];
                        if let Some(idx) = ring_idx_at(from.0 + dq1 + dq2, from.1 + dr1 + dr2) {
                            if !shot.contains(idx) {
                                ring2_unmarked[ring2_len] = (idx, k as u8, next as u8);
                                ring2_len += 1;
                            }
                        }
                    }
                }
                if ring2_len > 0 {
                    let attacker_height = g.see_from_level_at(from_i, &tiles[from_i]);
                    let mut ring1_blocker = [i32::MIN; 6];
                    let mut blocker_for = |k: usize| -> i32 {
                        let cached = ring1_blocker[k];
                        if cached != i32::MIN {
                            return cached;
                        }
                        let idx = ring1_idx[k];
                        let h = if idx == usize::MAX {
                            0
                        } else {
                            g.blocker_height_at(&tiles[idx], see_through_woods)
                        };
                        ring1_blocker[k] = h;
                        h
                    };
                    for &(idx, k1, k2) in &ring2_unmarked[..ring2_len] {
                        let b = if k1 == k2 {
                            blocker_for(k1 as usize)
                        } else {
                            blocker_for(k1 as usize).min(blocker_for(k2 as usize))
                        };
                        if b <= attacker_height || b < g.strike_target_height_at(&tiles[idx]) {
                            shot.mark(idx);
                        }
                    }
                }
                if range >= 3 {
                    if direct_range3 {
                        for dq in -range..=range {
                            let dr_min = (-range).max(-range - dq);
                            let dr_max = range.min(range - dq);
                            let abs_dq = dq.abs();
                            for dr in dr_min..=dr_max {
                                if abs_dq.max(dr.abs()).max((dq + dr).abs()) < 3 {
                                    continue;
                                }
                                if let Some(index) = ring_idx_at(from.0 + dq, from.1 + dr) {
                                    shot.mark(index);
                                }
                            }
                        }
                    } else {
                        g.map.for_each_disk(from, range, |target| {
                            if target == from {
                                return;
                            }
                            if let Some(index) = grid.index_of(target) {
                                if !shot.contains(index) && g.wdist_capped(from, target, 2) >= 3 {
                                    shot.mark(index);
                                }
                            }
                        });
                    }
                }
            } else {
                g.map.for_each_disk(from, range, |target| {
                    if target == from {
                        return;
                    }
                    if let Some(index) = grid.index_of(target) {
                        if !shot.contains(index)
                            && (host_sight || g.unit_has_line_of_sight_from(uid, from, target))
                        {
                            shot.mark(index);
                        }
                    }
                });
            }
        }
    }
}

/// Each source's expected blow on one of our units at one tile: `None` is a
/// movement hazard; a unit source is named so a plan that kills it can leave
/// its blow out; a City Center or Encampment strike is named by its city id
/// tagged with [`STRUCTURE_SOURCE`], so `shared-danger` can split it too.
type Blows = Arc<Vec<(Option<u32>, f64)>>;

fn empty_blows_arc() -> Blows {
    static EMPTY: std::sync::OnceLock<Blows> = std::sync::OnceLock::new();
    Arc::clone(EMPTY.get_or_init(|| Arc::new(Vec::new())))
}

/// One source's blow before the roll (`DangerField::blow_pairs_at_hp_into`): a
/// movement hazard's planning damage, or a strike's two strengths as the
/// engine resolves it, each already through its own side's wound penalty.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum BlowPair {
    Hazard(f64),
    Strike { att: f64, def: f64 },
}

impl BlowPair {
    /// The blow at the centre of its roll: what the field reads.
    pub(super) fn expected(self, g: &Game) -> f64 {
        match self {
            BlowPair::Hazard(damage) => damage,
            BlowPair::Strike { att, def } => g.expected_damage(att, def),
        }
    }
}

/// The tag on a structure's blow source: a city id with this bit set is its
/// City Center's strike, and with [`ENCAMPMENT_SOURCE`] set as well, its
/// Encampment's.
pub(super) const STRUCTURE_SOURCE: u32 = 1 << 31;
const ENCAMPMENT_SOURCE: u32 = 1 << 30;

#[derive(Clone)]
pub(super) struct HostileReach {
    tiles: Arc<[Pos]>,
    bounds: (i32, i32, i32, i32),
}

impl HostileReach {
    #[inline]
    fn compute_bounds(tiles: &[Pos]) -> (i32, i32, i32, i32) {
        let Some(&first) = tiles.first() else {
            return (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
        };
        let min_q = first.0;
        let max_q = tiles[tiles.len() - 1].0;
        let mut min_r = first.1;
        let mut max_r = first.1;
        for &(_, r) in &tiles[1..] {
            if r < min_r {
                min_r = r;
            }
            if r > max_r {
                max_r = r;
            }
        }
        (min_q, max_q, min_r, max_r)
    }

    pub(super) fn new(tiles: Arc<[Pos]>) -> Self {
        let bounds = Self::compute_bounds(&tiles);
        Self { tiles, bounds }
    }

    #[inline]
    pub(super) fn tiles(&self) -> &[Pos] {
        &self.tiles
    }

    #[inline]
    pub(super) fn contains(&self, pos: &Pos) -> bool {
        let (min_q, max_q, min_r, max_r) = self.bounds;
        pos.0 >= min_q
            && pos.0 <= max_q
            && pos.1 >= min_r
            && pos.1 <= max_r
            && self.tiles.binary_search(pos).is_ok()
    }
}

pub(super) type SharedHostile = (u32, Arc<[Pos]>, Option<Arc<[Pos]>>);

#[derive(Clone, Copy)]
pub(super) struct HostileStructure {
    pub(super) pos: Pos,
    source: u32,
    att: f64,
}

#[inline]
fn sorted_has_tile_not_in(needles: &[Pos], haystack: &[Pos]) -> bool {
    if needles.len() > haystack.len() {
        return true;
    }
    let mut hi = 0usize;
    for &n in needles {
        while hi < haystack.len() && haystack[hi] < n {
            hi += 1;
        }
        if hi >= haystack.len() || haystack[hi] != n {
            return true;
        }
        hi += 1;
    }
    false
}

/// The danger field for one frame of the board: what every visible hostile
/// could do to one of our units on a tile next turn.
///
/// Owns a speculative probe of the board so a unit can be stood on a tile,
/// unfortified, and priced there by the engine's own pair functions, then
/// put back. The same probe stands a shooter on a candidate tile for the
/// kill plan's legality and strength reads.
pub(super) struct DangerField {
    pid: usize,
    probe: Game,
    /// Every visible hostile that can fight, with the tiles it can strike
    /// next turn (`Game::attack_reach`: full movement, read through units),
    /// ascending and distinct so membership is a binary search.
    reaches: Vec<(u32, HostileReach)>,
    /// Union bitset over `probe.map.tiles` indices for every tile covered by
    /// `reaches`, enabling O(1) rejection of unthreatened tiles in
    /// `blow_pairs_at_hp_into`, `reaches_tile`, and `may_threaten_within`.
    union_reach_bits: crate::world::TileBits,
    /// True when every tile in `reaches` mapped onto `probe.map.tiles`.
    union_complete: bool,
    /// When `reaches.len() <= 64` and all reach rows lie in `0..height`
    /// (`height <= 256`), `row_masks[r]` holds bit `i` iff `reaches[i]` spans
    /// row `r`.
    row_masks: Vec<u64>,
    /// Precomputed hostile walled cities and defending districts that can fire
    /// within two tiles next turn, avoiding `wdisk(tile, 2)` and `unit_strength`
    /// on tiles outside every structure's range.
    hostile_structures: Vec<HostileStructure>,
    /// (tile, our unit, remaining HP) → each source's expected blow there.
    cache: crate::fast_map::FastMap<(Pos, u32, i32), Blows>,
    /// Reusable scratch buffer for `contributions_at_hp` so cache misses avoid
    /// allocating an intermediate `Vec<(Option<u32>, BlowPair)>`.
    blow_scratch: Vec<(Option<u32>, BlowPair)>,
    /// `strike-reach`: hostiles whose strike reach held a tile the movement
    /// flood did not. Zero with the gene off.
    pub(super) widened: u32,
    /// `shared-danger`: each hostile's share, one over the number of our
    /// land units inside its reach. Empty with the gene off, and then every
    /// reading below is the full field.
    shares: crate::fast_map::FastMap<u32, f64>,
    /// A native duel should not move a ground shooter into a fresh fort
    /// shot for a clearly unfavorable exchange.
    native_duel_city_trade: bool,
}

impl DangerField {
    pub(super) fn native_duel_city_trade(g: &Game, pid: usize) -> bool {
        let v = &g.victory_conditions;
        pid == crate::game::MIRRORED_SEAT
            && !g.host_observed.is_empty()
            && g.game_speed == crate::setup::GameSpeed::Online
            && v.domination
            && v.score
            && !v.science
            && !v.culture
            && !v.diplomatic
            && !v.religious
            && crate::mirror::modeled_major_player_count(g) == 2
    }

    fn build_reach_index(
        g: &Game,
        reaches: &[(u32, HostileReach)],
    ) -> (crate::world::TileBits, bool, Vec<u64>) {
        if reaches.is_empty() {
            return (crate::world::TileBits::with_capacity(0), true, Vec::new());
        }
        let tile_count = g.map.tiles.values().as_slice().len();
        let mut union = crate::world::TileBits::with_capacity(tile_count);
        let mut complete = true;
        let height = g.map.height;
        let mut use_rows = reaches.len() <= 64 && height > 0 && height <= 256;
        let mut row_masks = if use_rows {
            vec![0u64; height as usize]
        } else {
            Vec::new()
        };
        for (slot, (_, entry)) in reaches.iter().enumerate() {
            if use_rows {
                let (_, _, min_r, max_r) = entry.bounds;
                if min_r < 0 || max_r >= height {
                    use_rows = false;
                    row_masks.clear();
                } else {
                    let bit = 1u64 << slot;
                    for mask in &mut row_masks[min_r as usize..=max_r as usize] {
                        *mask |= bit;
                    }
                }
            }
            for &pos in entry.tiles() {
                if let Some(idx) = g.map.tiles.index_of(pos) {
                    union.insert(idx);
                } else {
                    complete = false;
                }
            }
        }
        (union, complete, row_masks)
    }

    #[inline]
    fn union_contains(&self, tile: Pos) -> bool {
        if !self.union_complete {
            return true;
        }
        self.probe
            .map
            .tiles
            .index_of(tile)
            .is_some_and(|idx| self.union_reach_bits.contains(idx))
    }

    /// Could a standing hostile fort hit the new stand but not the old
    /// one? This only needs the geometry, so a movement-only caller can
    /// check it without cloning the board or projecting unit counterblows.
    pub(super) fn enters_fort_fire(g: &Game, pid: usize, from: Pos, to: Pos) -> bool {
        let garrison = |p| g.city_at(p).is_some() || g.defending_district_at(p).is_some();
        if from == to || garrison(to) {
            return false;
        }
        let was_garrisoned = garrison(from);
        let hostile = |city: &crate::game::City| city.owner != pid && g.is_at_war(pid, city.owner);
        g.map.disk_any(to, 2, |pos| {
            if !was_garrisoned && g.wdist(from, pos) <= 2 {
                return false;
            }
            g.city_at(pos)
                .is_some_and(|cid| hostile(&g.cities[&cid]) && g.cities[&cid].wall_hp > 0)
                || g.defending_district_at(pos).is_some_and(|cid| {
                    hostile(&g.cities[&cid])
                        && g.defending_district_state(cid, pos)
                            .is_some_and(|district| {
                                district.hp > 0 && district.wall_hp > 0 && !district.pillaged
                            })
                })
        })
    }

    /// Compare only the added fire from standing forts. Ordinary mobile
    /// retaliation keeps its existing value, and one wall already firing
    /// at this unit is not a reason to stop shooting without moving.
    fn new_structure_reply(&mut self, uid: u32, from: Pos, to: Pos) -> f64 {
        if !self.native_duel_city_trade || from == to {
            return 0.0;
        }
        let Some(unit) = self.probe.units.get(&uid) else {
            return 0.0;
        };
        let spec = &self.probe.rules.units[unit.kind];
        if matches!(spec.domain.as_deref(), Some("air" | "sea")) || self.probe.is_embarked(unit) {
            return 0.0;
        }
        let structure = |field: &mut Self, pos| -> f64 {
            field
                .contributions(pos, uid)
                .iter()
                .filter_map(|(source, damage)| {
                    source
                        .is_some_and(|id| id & STRUCTURE_SOURCE != 0)
                        .then_some(*damage)
                })
                .sum()
        };
        let after = structure(self, to);
        if after == 0.0 {
            return 0.0;
        }
        (after - structure(self, from)).max(0.0)
    }

    /// Whether two fields price the same hostiles over the same reaches.
    #[cfg(test)]
    pub(super) fn same_reaches(&self, other: &DangerField) -> bool {
        self.same_reaches_as(other)
    }

    /// The field on the movement flood's reach (`Game::attack_reach`).
    pub(super) fn new(g: &Game, pid: usize) -> Self {
        Self::with_reach(g, pid, false)
    }

    /// Collect visible hostile combat unit IDs for `pid` in ascending unit ID
    /// order using `war_mask_cached` and `units.by_owner_arc()` when available.
    fn collect_hostile_unit_ids(g: &Game, pid: usize) -> Vec<u32> {
        let visible = g.rival_unit_sight(pid);
        if let Some(mut mask) = g.war_mask_cached(pid) {
            if mask == 0 {
                return Vec::new();
            }
            let single_owner = mask.is_power_of_two();
            let by_owner = g.units.by_owner_arc();
            let mut ids = Vec::new();
            while mask != 0 {
                let owner = mask.trailing_zeros() as usize;
                mask &= mask - 1;
                if let Some(uids) = by_owner.get(owner) {
                    for &uid in uids {
                        let Some(unit) = g.units.get(&uid) else {
                            continue;
                        };
                        let spec = &g.rules.units[unit.kind];
                        if spec.class == "military"
                            && (spec.is_melee_capable() || spec.has_ranged_attack())
                            && visible
                                .as_ref()
                                .is_none_or(|visible| g.sees(visible, unit.pos))
                            && g.unit_detected_by(unit, pid)
                        {
                            ids.push(uid);
                        }
                    }
                }
            }
            if !single_owner && ids.len() > 1 {
                ids.sort_unstable();
            }
            ids
        } else {
            g.units
                .values()
                .filter(|unit| hostile_in_field(g, pid, visible.as_deref(), unit))
                .map(|unit| unit.id)
                .collect()
        }
    }

    /// The field on the flood's reach, or with `strike_reach` on the reach
    /// the engine resolves a blow over (`strike_reach_of`).
    pub(super) fn with_reach(g: &Game, pid: usize, strike_reach: bool) -> Self {
        let hostile_ids = Self::collect_hostile_unit_ids(g, pid);
        let _memo = (!hostile_ids.is_empty()).then(|| g.movement_query_memo());
        let hostiles = hostile_ids
            .into_iter()
            .map(|uid| {
                let flood: Arc<[Pos]> = Arc::from(g.attack_reach(uid));
                let strike = strike_reach.then(|| strike_reach_of_shared(g, pid, uid));
                (uid, flood, strike)
            })
            .collect();
        Self::from_shared_hostiles(g, pid, hostiles)
    }

    /// [`Self::with_reach`] on the strike reach, for a caller that does not
    /// ask how many reaches it widened: only that count needs the plain flood.
    pub(super) fn on_strike_reach(g: &Game, pid: usize) -> Self {
        let hostile_ids = Self::collect_hostile_unit_ids(g, pid);
        let _memo = (!hostile_ids.is_empty()).then(|| g.movement_query_memo());
        let hostiles = hostile_ids
            .into_iter()
            .map(|uid| (uid, strike_reach_of_shared(g, pid, uid), None))
            .collect();
        Self::from_shared_hostiles(g, pid, hostiles)
    }

    pub(super) fn collect_hostile_structures(g: &Game, pid: usize) -> Vec<HostileStructure> {
        let war_mask = g.war_mask_cached(pid);
        if war_mask == Some(0) {
            return Vec::new();
        }
        let mut structures = Vec::new();
        let mut war = war_mask.is_none().then(|| crate::ai::WarMemo::new(g, pid));
        for city in g.cities.values() {
            let at_war = match war_mask {
                Some(mask) => (mask & (1u64 << city.owner)) != 0,
                None => city.owner != pid && war.as_mut().unwrap().at_war_with(city.owner),
            };
            if !at_war {
                continue;
            }
            let mut att: Option<f64> = None;
            let mut get_att = || *att.get_or_insert_with(|| g.city_ranged_strength(city.id));
            if city.wall_hp > 0 && g.city_at(city.pos) == Some(city.id) {
                structures.push(HostileStructure {
                    pos: city.pos,
                    source: STRUCTURE_SOURCE | city.id,
                    att: get_att(),
                });
            }
            let mut saw_roster = false;
            for district in g.defending_districts(city) {
                saw_roster = true;
                if district.hp > 0
                    && district.wall_hp > 0
                    && !district.pillaged
                    && g.defending_district_at(district.pos) == Some(city.id)
                {
                    structures.push(HostileStructure {
                        pos: district.pos,
                        source: STRUCTURE_SOURCE | ENCAMPMENT_SOURCE | city.id,
                        att: get_att(),
                    });
                }
            }
            if !saw_roster
                && city.encampment_hp > 0
                && city.encampment_wall_hp > 0
                && !city.encampment_pillaged
            {
                for pos in g.wdisk(city.pos, 3) {
                    if g.defending_district_at(pos) == Some(city.id) {
                        structures.push(HostileStructure {
                            pos,
                            source: STRUCTURE_SOURCE | ENCAMPMENT_SOURCE | city.id,
                            att: get_att(),
                        });
                    }
                }
            }
        }
        structures
    }

    /// The field over hostiles whose reaches the caller already holds, each
    /// `(id, flood, strike)` exactly as [`Self::with_reach`] reads them on
    /// `g` (`strike` is `None` without `strike-reach`), in `g.units` order.
    #[cfg(test)]
    pub(super) fn from_hostiles(
        g: &Game,
        pid: usize,
        hostiles: Vec<(u32, Vec<Pos>, Option<Vec<Pos>>)>,
    ) -> Self {
        let shared = hostiles
            .into_iter()
            .map(|(id, flood, strike)| (id, Arc::from(flood), strike.map(Arc::from)))
            .collect();
        Self::from_shared_hostiles(g, pid, shared)
    }

    pub(super) fn from_shared_hostiles(g: &Game, pid: usize, hostiles: Vec<SharedHostile>) -> Self {
        let probe = g.speculative_clone();
        let mut reaches = Vec::with_capacity(hostiles.len());
        let mut widened = 0u32;
        for (id, flood, strike) in hostiles {
            let reach = match strike {
                Some(strike) => {
                    if sorted_has_tile_not_in(&strike, &flood) {
                        widened += 1;
                    }
                    strike
                }
                None => flood,
            };
            if !reach.is_empty() {
                reaches.push((id, HostileReach::new(reach)));
            }
        }
        if reaches.windows(2).any(|pair| pair[0].0 > pair[1].0) {
            reaches.sort_by_key_shared(|(id, _)| *id);
        }
        let (union_reach_bits, union_complete, row_masks) = Self::build_reach_index(g, &reaches);
        DangerField {
            pid,
            probe,
            reaches,
            union_reach_bits,
            union_complete,
            row_masks,
            hostile_structures: Self::collect_hostile_structures(g, pid),
            cache: crate::fast_map::FastMap::default(),
            blow_scratch: Vec::new(),
            widened,
            shares: crate::fast_map::FastMap::default(),
            native_duel_city_trade: Self::native_duel_city_trade(g, pid),
        }
    }

    /// Whether `self` prices the same hostiles over the same reaches as
    /// `other` (the audit of [`AdvancedAi::danger_field`]).
    fn same_reaches_as(&self, other: &DangerField) -> bool {
        self.pid == other.pid
            && self.widened == other.widened
            && self.reaches.len() == other.reaches.len()
            && self
                .reaches
                .iter()
                .zip(other.reaches.iter())
                .all(|((id_a, a), (id_b, b))| id_a == id_b && a.tiles.as_ref() == b.tiles.as_ref())
    }

    /// `shared-danger`: a hostile strikes once a turn, so its blow lands on
    /// one of the units inside its reach, not on each of them. The full field
    /// charges every blow to every unit at once; around unwalled Stockholm
    /// (live King `civvis-20260930T221624Z`) a crossbowman, a catapult and a
    /// defender made every firing tile read 95-127, and a nine-unit siege
    /// rotated and held for 27 turns against three strikes a turn. Each
    /// hostile's share is one over the land units of ours standing in its
    /// reach now; `shared_reading` never falls under the strongest single
    /// blow, because any one hostile can still spend all of its strike on
    /// the unit asked about.
    pub(super) fn share(&mut self, g: &Game) {
        if self.reaches.is_empty() && self.hostile_structures.is_empty() {
            return;
        }
        let war_mask = g.war_mask_cached(self.pid);
        let mut ours: Vec<Pos> = Vec::new();
        g.units.with_owner_ids(self.pid, |ids| {
            for &uid in ids {
                let Some(unit) = g.units.get(&uid) else {
                    continue;
                };
                let spec = &g.rules.units[unit.kind];
                if spec.class == "military"
                    && spec.domain.as_deref() != Some("air")
                    && !g.is_embarked(unit)
                {
                    ours.push(unit.pos);
                }
            }
        });
        self.shares = self
            .reaches
            .iter()
            .map(|(id, entry)| {
                let exposed = ours.iter().filter(|pos| entry.contains(pos)).count().max(1);
                (*id, 1.0 / exposed as f64)
            })
            .collect();
        // A City Center or an Encampment strikes once a turn too, at one
        // unit within two tiles of it.
        if war_mask == Some(0) {
            return;
        }
        let exposed_within_two = |at: Pos| {
            ours.iter()
                .filter(|pos| g.wdist(**pos, at) <= 2)
                .count()
                .max(1) as f64
        };
        for player in &g.players {
            if player.id == self.pid || !player.alive {
                continue;
            }
            let at_war = match war_mask {
                Some(mask) if player.id < 64 => (mask & (1u64 << player.id)) != 0,
                _ => g.is_at_war(self.pid, player.id),
            };
            if !at_war {
                continue;
            }
            g.cities.with_ids_for_owner(player.id, |cids| {
                for &cid in cids {
                    let Some(city) = g.cities.get(&cid) else {
                        continue;
                    };
                    debug_assert!(
                        city.id < ENCAMPMENT_SOURCE,
                        "city ids stay below the tag bits"
                    );
                    self.shares.insert(
                        STRUCTURE_SOURCE | city.id,
                        1.0 / exposed_within_two(city.pos),
                    );
                    if let Some(at) = g
                        .wdisk(city.pos, 3)
                        .into_iter()
                        .find(|pos| g.encampment_at(*pos) == Some(city.id))
                    {
                        self.shares.insert(
                            STRUCTURE_SOURCE | ENCAMPMENT_SOURCE | city.id,
                            1.0 / exposed_within_two(at),
                        );
                    }
                }
            });
        }
    }

    fn shared_reading(&self, blows: impl Iterator<Item = (Option<u32>, f64)>) -> f64 {
        let (mut shared, mut strongest) = (0.0_f64, 0.0_f64);
        for (source, blow) in blows {
            strongest = strongest.max(blow);
            let share = source
                .and_then(|id| self.shares.get(&id).copied())
                .unwrap_or(1.0);
            shared += blow * share;
        }
        shared.max(strongest)
    }

    /// The rotation's reading at one tile: the full field, or the shared
    /// one with `shared-danger` on.
    pub(super) fn rotation_danger(&mut self, tile: Pos, uid: u32) -> f64 {
        if self.shares.is_empty() {
            return self.danger(tile, uid);
        }
        let blows = self.contributions(tile, uid);
        self.shared_reading(blows.iter().copied())
    }

    /// Every blow that would land on `uid` standing unfortified on `tile`
    /// next turn, by source.
    pub(super) fn contributions(&mut self, tile: Pos, uid: u32) -> Blows {
        let hp = self.probe.units.get(&uid).map_or(0, |unit| unit.hp);
        self.contributions_at_hp(tile, uid, hp)
    }

    /// A melee strike wounds the attacker before the enemy replies. Its
    /// reduced defensive strength belongs in the reply price and cache key.
    pub(super) fn contributions_at_hp(&mut self, tile: Pos, uid: u32, hp: i32) -> Blows {
        if let Some(hit) = self.cache.get(&(tile, uid, hp)) {
            return Arc::clone(hit);
        }
        if !self.probe.units.contains_key(&uid) {
            return empty_blows_arc();
        }
        let mut scratch = std::mem::take(&mut self.blow_scratch);
        self.blow_pairs_at_hp_into(tile, uid, hp, &mut scratch);
        let out = if scratch.is_empty() {
            empty_blows_arc()
        } else {
            Arc::new(
                scratch
                    .iter()
                    .map(|(source, pair)| (*source, pair.expected(&self.probe)))
                    .collect(),
            )
        };
        self.blow_scratch = scratch;
        self.cache.insert((tile, uid, hp), Arc::clone(&out));
        out
    }

    /// Every blow [`Self::contributions_at_hp`] reads, before the roll: a
    /// movement hazard's planning damage, or each strike's two strengths as
    /// the engine resolves them (the striker's through its own wound, ours
    /// through the wound at `hp`). Same sources, same order. Uncached.
    pub(super) fn blow_pairs_at_hp_into(
        &mut self,
        tile: Pos,
        uid: u32,
        hp: i32,
        out: &mut Vec<(Option<u32>, BlowPair)>,
    ) {
        out.clear();
        let Some(saved) = self
            .probe
            .units
            .get(&uid)
            .map(|u| (u.pos, u.fortified, u.fortify_turns, u.hp))
        else {
            return;
        };
        let hazard = crate::ai::BasicAi::movement_hazard_damage(&self.probe, self.pid, tile);
        if hazard > 0.0 {
            out.push((None, BlowPair::Hazard(hazard)));
        }
        if self.reaches.is_empty() && self.hostile_structures.is_empty() {
            return;
        }
        // A garrison is not a combat target: blows on a City Center or an
        // Encampment damage the district, not the unit inside it.
        let garrisoned =
            self.probe.city_at(tile).is_some() || self.probe.defending_district_at(tile).is_some();
        if !garrisoned {
            let mut hitting_enemies = SmallList::<u32, 16>::new(0);
            if !self.reaches.is_empty() && self.union_contains(tile) {
                if !self.row_masks.is_empty() {
                    let mut cand_mask = 0u64;
                    if tile.1 >= 0 && (tile.1 as usize) < self.row_masks.len() {
                        cand_mask |= self.row_masks[tile.1 as usize];
                    }
                    while cand_mask != 0 {
                        let slot = cand_mask.trailing_zeros() as usize;
                        cand_mask &= cand_mask - 1;
                        let (enemy, ref entry) = self.reaches[slot];
                        if entry.contains(&tile) && self.probe.units.contains_key(&enemy) {
                            hitting_enemies.push(enemy);
                        }
                    }
                } else {
                    for (enemy, entry) in &self.reaches {
                        if entry.contains(&tile) && self.probe.units.contains_key(enemy) {
                            hitting_enemies.push(*enemy);
                        }
                    }
                }
            }
            let hitting_enemies: &[u32] = &hitting_enemies;
            #[cfg(debug_assertions)]
            {
                let expected: Vec<u32> = self
                    .reaches
                    .iter()
                    .filter(|(enemy, entry)| {
                        entry.contains(&tile) && self.probe.units.contains_key(enemy)
                    })
                    .map(|(enemy, _)| *enemy)
                    .collect();
                debug_assert_eq!(hitting_enemies, expected.as_slice());
            }
            if !hitting_enemies.is_empty() || !self.hostile_structures.is_empty() {
                Self::price_ungarrisoned_blow_pairs(
                    &mut self.probe,
                    self.pid,
                    &self.hostile_structures,
                    tile,
                    uid,
                    hp,
                    saved,
                    hitting_enemies,
                    out,
                );
            }
        }
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn price_ungarrisoned_blow_pairs(
        probe: &mut Game,
        pid: usize,
        hostile_structures: &[HostileStructure],
        tile: Pos,
        uid: u32,
        hp: i32,
        saved: (Pos, bool, i32, i32),
        hitting_enemies: &[u32],
        out: &mut Vec<(Option<u32>, BlowPair)>,
    ) {
        let (saved_pos, saved_fortified, saved_fortify_turns, saved_hp) = saved;
        let mut structure_hits = 0usize;
        let mut single_structure: Option<HostileStructure> = None;
        for &s in hostile_structures {
            if probe.wdist(s.pos, tile) <= 2 {
                structure_hits += 1;
                single_structure = Some(s);
            }
        }
        if hitting_enemies.is_empty() && structure_hits == 0 {
            return;
        }
        let moved = tile != saved_pos;
        if moved {
            probe.relocate(uid, tile);
        }
        let stats_changed = saved_fortified || saved_fortify_turns != 0 || saved_hp != hp;
        if stats_changed {
            if let Some(unit) = probe.units.get_mut(&uid) {
                unit.fortified = false;
                unit.fortify_turns = 0;
                unit.hp = hp;
            }
        }
        for &enemy in hitting_enemies {
            let Some(attacker) = probe.units.get(&enemy) else {
                continue;
            };
            let pair = if probe.rules.units[attacker.kind].has_ranged_attack() {
                probe.ranged_strike_strengths(enemy, uid, tile)
            } else {
                probe.melee_exchange_strengths(enemy, uid)
            };
            if let Some((att, def)) = pair {
                out.push((Some(enemy), BlowPair::Strike { att, def }));
            }
        }
        // A walled city or a standing defending district strikes within
        // two tiles next turn whether or not it fired this one. The defence
        // is `do_city_strike`'s: the unit's own strength on the tile plus
        // the tile's defence.
        if structure_hits > 0 {
            let defence = {
                let standing = &probe.units[&uid];
                effective_strength(
                    probe.unit_strength(standing, true) + probe.tile_defense_bonus(tile),
                    standing.hp,
                )
            };
            if structure_hits == 1 {
                let s = single_structure.expect("single structure");
                out.push((
                    Some(s.source),
                    BlowPair::Strike {
                        att: s.att,
                        def: defence,
                    },
                ));
            } else {
                let mut cities = BTreeSet::new();
                let mut encampments = BTreeSet::new();
                for pos in probe.wdisk(tile, 2) {
                    if let Some(cid) = probe.city_at(pos) {
                        let city = &probe.cities[&cid];
                        if city.owner != pid
                            && probe.is_at_war(pid, city.owner)
                            && city.wall_hp > 0
                            && cities.insert(cid)
                        {
                            out.push((
                                Some(STRUCTURE_SOURCE | cid),
                                BlowPair::Strike {
                                    att: probe.city_ranged_strength(cid),
                                    def: defence,
                                },
                            ));
                        }
                    }
                    if let Some(cid) = probe.defending_district_at(pos) {
                        let city = &probe.cities[&cid];
                        if city.owner != pid
                            && probe.is_at_war(pid, city.owner)
                            && probe
                                .defending_district_state(cid, pos)
                                .is_some_and(|district| {
                                    // The enemy's turn resets its shot budget.
                                    district.hp > 0 && district.wall_hp > 0 && !district.pillaged
                                })
                            && encampments.insert((cid, pos))
                        {
                            out.push((
                                Some(STRUCTURE_SOURCE | ENCAMPMENT_SOURCE | cid),
                                BlowPair::Strike {
                                    att: probe.city_ranged_strength(cid),
                                    def: defence,
                                },
                            ));
                        }
                    }
                }
            }
        }
        if moved {
            probe.relocate(uid, saved_pos);
        }
        if stats_changed {
            if let Some(unit) = probe.units.get_mut(&uid) {
                unit.fortified = saved_fortified;
                unit.fortify_turns = saved_fortify_turns;
                unit.hp = saved_hp;
            }
        }
    }

    pub(super) fn reaches_tile(&self, tile: Pos) -> bool {
        if self.union_complete {
            let hit = self
                .probe
                .map
                .tiles
                .index_of(tile)
                .is_some_and(|idx| self.union_reach_bits.contains(idx));
            debug_assert_eq!(
                hit,
                self.reaches.iter().any(|(_, entry)| entry.contains(&tile))
            );
            return hit;
        }
        self.reaches.iter().any(|(_, entry)| entry.contains(&tile))
    }

    /// The whole field at one tile.
    pub(super) fn danger(&mut self, tile: Pos, uid: u32) -> f64 {
        self.contributions(tile, uid)
            .iter()
            .map(|(_, blow)| blow)
            .sum()
    }

    /// The field with the named enemies already dead.
    fn danger_without(&mut self, tile: Pos, uid: u32, hp: i32, dead: &[u32]) -> f64 {
        self.contributions_at_hp(tile, uid, hp)
            .iter()
            .filter(|(source, _)| source.is_none_or(|id| !dead.contains(&id)))
            .map(|(_, blow)| blow)
            .sum()
    }

    /// `slots-survive-the-roll`: the whole field at one tile with every
    /// blow at the top of its roll. A movement hazard is no roll and counts
    /// as it reads. Unshared: the question is whether the unit can be
    /// removed there, and any hostile may spend its strike on it.
    pub(super) fn upper_danger(&mut self, tile: Pos, uid: u32) -> f64 {
        self.contributions(tile, uid)
            .iter()
            .map(|(source, blow)| {
                if source.is_some() {
                    upper_roll_damage(&self.probe, *blow)
                } else {
                    *blow
                }
            })
            .sum()
    }

    fn upper_danger_without(&mut self, tile: Pos, uid: u32, hp: i32, dead: &[u32]) -> f64 {
        let blows = self.contributions_at_hp(tile, uid, hp);
        let alive = blows
            .iter()
            .filter(|(source, _)| source.is_none_or(|id| !dead.contains(&id)))
            .map(|(source, blow)| (*source, upper_roll_damage(&self.probe, *blow)));
        if self.shares.is_empty() {
            return alive.map(|(_, blow)| blow).sum();
        }
        self.shared_reading(alive)
    }

    /// Stand `uid` on `to` by an actual `MoveTo` on the probe, read the board
    /// there, and put it back. `None` when the move is refused or stops
    /// short — then the stand is not one this unit can take this turn. The
    /// unit's remaining movement, `moved` flag and zone-of-control state on
    /// the probe are the engine's, so the legality predicates read there are
    /// the ones the real move would face.
    fn at_stand<R>(&mut self, uid: u32, to: Pos, read: impl FnOnce(&Game) -> R) -> Option<R> {
        let saved = self.probe.units.get(&uid).cloned()?;
        if saved.pos == to {
            return Some(read(&self.probe));
        }
        let moved = self
            .probe
            .apply(self.pid, &Action::MoveTo { unit: uid, to })
            .is_ok()
            && self
                .probe
                .units
                .get(&uid)
                .is_some_and(|unit| unit.pos == to);
        let out = moved.then(|| read(&self.probe));
        // Put the unit back whatever happened: a refused move may still have
        // walked part of the way.
        if let Some(unit) = self.probe.units.get(&uid) {
            if unit.pos != saved.pos {
                self.probe.relocate(uid, saved.pos);
            }
        }
        if let Some(unit) = self.probe.units.get_mut(&uid) {
            *unit = saved;
        }
        out
    }
}

/// The danger field at one tile for one of our units, on a fresh frame.
/// `DangerField` is the cached form the planner uses; this is the reading
/// alone, for a test asking about one tile.
#[cfg(test)]
pub(super) fn danger(g: &Game, pid: usize, tile: Pos, uid: u32) -> f64 {
    DangerField::new(g, pid).danger(tile, uid)
}

/// The same reading on the strike reach (`strike-reach` on).
pub(super) fn strike_danger(g: &Game, pid: usize, tile: Pos, uid: u32) -> f64 {
    DangerField::on_strike_reach(g, pid).danger(tile, uid)
}

/// One of our units that could strike this turn.
#[derive(Clone, Debug)]
struct Shooter {
    uid: u32,
    pos: Pos,
    hp: i32,
    cost: f64,
    /// What we would lose if it died, on the kill scale — the bar a kill has
    /// to clear before this unit is spent for it.
    value: f64,
    /// `defenders-hold-the-walls`: a healthy defender of a threatened city
    /// of ours, whose blow is not refused for the danger at its stand. See
    /// `advanced/defenders_hold_the_walls.rs`.
    holds_walls: bool,
}

/// One hostile unit the plan could finish: the strongest military defender
/// on its tile, as the engine will resolve the blow.
#[derive(Clone, Debug)]
struct Target {
    uid: u32,
    pos: Pos,
    hp: i32,
    /// Its defending strength, unwounded, for the value scale.
    strength: f64,
    kill_value: f64,
    siege: bool,
    captures: bool,
    ranged: bool,
    /// `siege-at-the-walls-dies-first`: how hard this unit presses our walls
    /// (`wall_threat_scale`; zero when it does not). Its kill value already
    /// carries the premium at that scale; a wound earns the damage premium at
    /// it. Zero with the gene off.
    wall_threat: f64,
    /// `taken-settler-is-retaken`: what the civilians taken from us that
    /// share this tile are worth. A kill frees them and earns all of it; a
    /// wound earns its share of the hit points. Zero with the gene off.
    hostage: f64,
}

/// One legal blow: a shooter, from a stand, at a target, with the exact
/// pair read there. `att` is our attacker's effective strength (its hit
/// points do not move within the plan); `def_base` is the defender's
/// strength before the wound, re-read at each planned hit-point total.
#[derive(Clone, Debug)]
struct Candidate {
    shooter: usize,
    target: usize,
    from: Pos,
    ranged: bool,
    att: f64,
    def_base: f64,
    /// `battle-planner-3`: the host's own reading of this pair from the
    /// unit's tile, `(damage to the defender, damage to the attacker)`,
    /// when `Game::host_preview` holds one. Replaces the closed form.
    host: Option<(f64, f64)>,
    /// `ranged-kills-are-free`: a ranged blow from the shooter's own tile by
    /// a recovering or doomed shooter. It joins a sequence only where its
    /// target dies in that sequence, and the danger at its stand is not
    /// charged to it: the unit stands there whether or not it shoots.
    kill_only: bool,
}

impl Candidate {
    /// The damage this blow deals against a defender at `def`: the host's
    /// reading when it has one, the centre roll otherwise.
    fn damage_on(&self, g: &Game, def: f64) -> f64 {
        self.host.map_or_else(
            || g.expected_damage(self.att, def),
            |(to_defender, _)| to_defender,
        )
    }

    /// The damage a melee blow takes back from a defender at `def`.
    fn return_on(&self, g: &Game, def: f64) -> f64 {
        self.host.map_or_else(
            || g.expected_damage(def, self.att),
            |(_, to_attacker)| to_attacker,
        )
    }
}

/// A blow the plan has chosen, in the words the board needs.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Blow {
    pub unit: u32,
    pub from: Pos,
    pub target: Pos,
    pub defender: u32,
    pub ranged: bool,
    /// The centre-roll damage the plan expects from this blow.
    pub expected: f64,
    /// Whether the plan expects this blow to finish the defender.
    pub finishes: bool,
}

/// Stack-allocated set of killed target unit IDs (at most `MAX_TARGETS`).
#[derive(Clone, Copy, Debug, Default)]
struct DeadIds {
    ids: [u32; MAX_TARGETS],
    len: usize,
}

impl DeadIds {
    #[inline]
    fn as_slice(&self) -> &[u32] {
        &self.ids[..self.len]
    }
}

/// One partial sequence in the beam.
#[derive(Clone, Copy, Debug)]
struct BeamState {
    blows: [usize; MAX_SHOOTERS],
    blows_len: usize,
    spent: u32,
    /// End tiles taken by movers and by melee finishers stepping into the
    /// tile they emptied.
    occupied: [Pos; MAX_SHOOTERS],
    occupied_len: usize,
    dealt: [f64; MAX_TARGETS],
    killed: u32,
    /// Targets a melee blow has landed on: no ranged blow follows it there.
    melee_on: u32,
    score: f64,
    /// Each striker's post-blow stand `(shooter, end_tile, hp_after_return)`
    /// for repricing reply costs whenever a later blow in the same sequence
    /// kills a hostile that would otherwise strike back.
    reply_stands: [(usize, Pos, f64); MAX_SHOOTERS],
    reply_stands_len: usize,
    reply_cost: f64,
    survives: bool,
    /// `ranged-kills-are-free`: targets a kill-only blow has landed on; the
    /// sequence is worthless unless each of them dies in it.
    kill_only_on: u32,
    /// Targets that must fall before a new fort-fire exposure pays for
    /// itself. Track by target so the beam can still find a joint kill.
    city_trade_kill_on: u32,
}

impl BeamState {
    fn empty(targets: usize) -> Self {
        debug_assert!(targets <= MAX_TARGETS);
        BeamState {
            blows: [0; MAX_SHOOTERS],
            blows_len: 0,
            spent: 0,
            occupied: [(0, 0); MAX_SHOOTERS],
            occupied_len: 0,
            dealt: [0.0; MAX_TARGETS],
            killed: 0,
            melee_on: 0,
            score: 0.0,
            reply_stands: [(0, (0, 0), 0.0); MAX_SHOOTERS],
            reply_stands_len: 0,
            reply_cost: 0.0,
            survives: true,
            kill_only_on: 0,
            city_trade_kill_on: 0,
        }
    }

    #[inline]
    fn blows(&self) -> &[usize] {
        &self.blows[..self.blows_len]
    }

    /// The targets a kill mask has finished, by unit id.
    #[inline]
    fn dead_of(killed: u32, targets: &[Target]) -> DeadIds {
        let mut dead = DeadIds::default();
        let mut mask = killed;
        while mask != 0 {
            let index = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            if let Some(target) = targets.get(index) {
                dead.ids[dead.len] = target.uid;
                dead.len += 1;
            }
        }
        dead
    }

    /// The sequence with `candidate` appended, or `None` where a veto or a
    /// conflict refuses it.
    fn extend(
        &self,
        index: usize,
        candidate: &Candidate,
        shooters: &[Shooter],
        targets: &[Target],
        field: &mut DangerField,
        survival_after_sequence: bool,
    ) -> Option<BeamState> {
        let shooter = &shooters[candidate.shooter];
        let target = &targets[candidate.target];
        let shooter_bit = 1u32 << candidate.shooter;
        let target_bit = 1u32 << candidate.target;
        if self.spent & shooter_bit != 0 || self.killed & target_bit != 0 {
            return None;
        }
        if candidate.ranged && self.melee_on & target_bit != 0 {
            return None;
        }
        let moves = candidate.from != shooter.pos;
        if moves && self.occupied[..self.occupied_len].contains(&candidate.from) {
            return None;
        }
        let remaining = (f64::from(target.hp) - self.dealt[candidate.target]).max(1.0);
        let def = effective_strength(candidate.def_base, remaining.round() as i32);
        let damage = candidate.damage_on(&field.probe, def);
        let dealt = self.dealt[candidate.target] + damage;
        let kill = dealt >= f64::from(target.hp) * KILL_MARGIN;
        let gain = if kill {
            target.kill_value + target.hostage
        } else {
            damage_value(
                damage.min(remaining),
                target.strength,
                target.siege,
                target.captures,
                target.ranged,
            ) + super::siege_at_the_walls_dies_first::WALL_THREAT_DAMAGE_PREMIUM
                * target.wall_threat
                * damage.min(remaining)
                + target.hostage * damage.min(remaining) / f64::from(target.hp.max(1))
        };
        let mut cost = 0.0;
        let mut returned = 0.0;
        let mut dies = false;
        if !candidate.ranged {
            returned = candidate.return_on(&field.probe, def);
            if survival_after_sequence {
                returned = upper_roll_damage(&field.probe, returned);
            }
            if returned >= f64::from(shooter.hp) {
                // The host's word that the attacker dies is a veto, whatever
                // the kill is worth (`battle-planner-3`).
                if candidate.host.is_some() || survival_after_sequence {
                    return None;
                }
                // The return kills the attacker: only for a kill worth more
                // than the unit, and then at the price of the unit.
                if !(kill && target.kill_value > shooter.value) {
                    return None;
                }
                dies = true;
                cost += death_value(shooter.cost);
            } else {
                cost += loss_value(returned, shooter.cost);
            }
        }
        let mut killed = self.killed;
        if kill {
            killed |= target_bit;
        }
        // A melee finisher steps into the tile it emptied; everyone else
        // ends where it stood to strike.
        let end = if !candidate.ranged && kill {
            target.pos
        } else {
            candidate.from
        };
        let mut danger = 0.0;
        let mut own_reply_cost = 0.0;
        if !dies && !survival_after_sequence && !candidate.kill_only {
            let dead = Self::dead_of(killed, targets);
            danger = field.danger_without(
                end,
                shooter.uid,
                (f64::from(shooter.hp) - returned).floor().max(1.0) as i32,
                dead.as_slice(),
            );
            own_reply_cost = if danger >= f64::from(shooter.hp) - returned {
                death_value(shooter.cost)
            } else {
                DANGER_WEIGHT * loss_value(danger, shooter.cost)
            };
            cost += own_reply_cost;
        }
        // A wounded unit strikes only to finish, only from safety, and
        // never as a trade of itself.
        if shooter.hp < WOUNDED_STRIKER_HP
            && !candidate.kill_only
            && (dies || !(kill && (survival_after_sequence || danger <= NO_DANGER)))
        {
            return None;
        }
        let mut next = *self;
        next.blows[next.blows_len] = index;
        next.blows_len += 1;
        next.spent |= shooter_bit;
        if moves || (!candidate.ranged && kill) {
            next.occupied[next.occupied_len] = end;
            next.occupied_len += 1;
        }
        next.dealt[candidate.target] = dealt;
        next.killed = killed;
        if candidate.kill_only {
            next.kill_only_on |= target_bit;
        }
        // Move-and-fire previews price a simulated stand, not a native
        // exchange. At Geneva t105 a forecast 11 out / 16 back was in
        // fact 19 out / 11 back. Require a clear (two-to-one) difference
        // before vetoing a non-kill rather than treating a close estimate
        // as certain. The t56 Geneva mistake still qualifies (12 / 27).
        if candidate.ranged
            && moves
            && !shooter.holds_walls
            && target.wall_threat == 0.0
            && target.hostage == 0.0
            && field.new_structure_reply(shooter.uid, shooter.pos, candidate.from)
                > 2.0 * damage.min(remaining) + f64::EPSILON
        {
            next.city_trade_kill_on |= target_bit;
        }
        if !candidate.ranged {
            next.melee_on |= target_bit;
        }
        next.score = self.score + gain - cost;
        if survival_after_sequence {
            next.reply_stands[next.reply_stands_len] =
                (candidate.shooter, end, f64::from(shooter.hp) - returned);
            next.reply_stands_len += 1;
            next.reply_cost = 0.0;
            next.survives = true;
            let dead = Self::dead_of(killed, targets);
            let dead_slice = dead.as_slice();
            for &(index, tile, hp) in &next.reply_stands[..next.reply_stands_len] {
                let striker = &shooters[index];
                let incoming = field.upper_danger_without(
                    tile,
                    striker.uid,
                    hp.floor().max(1.0) as i32,
                    dead_slice,
                );
                let lethal = incoming >= hp;
                // `defenders-hold-the-walls`: a city's defender may be
                // answered where it strikes.
                next.survives &= striker.holds_walls
                    || (!lethal && (striker.hp >= WOUNDED_STRIKER_HP || incoming <= NO_DANGER));
                next.reply_cost += if lethal {
                    death_value(striker.cost)
                } else {
                    DANGER_WEIGHT * loss_value(incoming, striker.cost)
                };
            }
            // A later kill can remove an earlier striker's only reply. Keep
            // that unfinished combination in the beam and refund its old
            // exposure price; only a surviving terminal plan can be selected.
            next.score += self.reply_cost - next.reply_cost;
        } else {
            if !dies && !candidate.kill_only {
                next.reply_stands[next.reply_stands_len] =
                    (candidate.shooter, end, f64::from(shooter.hp) - returned);
                next.reply_stands_len += 1;
                next.reply_cost = self.reply_cost + own_reply_cost;
            }
            // When this blow kills a new target, earlier strikers in the same
            // sequence no longer take counter-damage from that dead enemy.
            // Reprice their reply exposure using the same mean danger cost and
            // refund the eliminated counter-attack cost.
            if kill && self.reply_stands_len > 0 {
                let dead = Self::dead_of(killed, targets);
                let dead_slice = dead.as_slice();
                let mut repriced = 0.0;
                for &(index, tile, hp) in &next.reply_stands[..next.reply_stands_len] {
                    let striker = &shooters[index];
                    let incoming = field.danger_without(
                        tile,
                        striker.uid,
                        hp.floor().max(1.0) as i32,
                        dead_slice,
                    );
                    repriced += if incoming >= hp {
                        death_value(striker.cost)
                    } else {
                        DANGER_WEIGHT * loss_value(incoming, striker.cost)
                    };
                }
                next.score += next.reply_cost - repriced;
                next.reply_cost = repriced;
            }
        }
        Some(next)
    }

    /// The sequence's worth once it stops: its running score less the
    /// penalty for every target it left low with a finisher still to spare.
    fn terminal(&self, shooters: &[Shooter], targets: &[Target], candidates: &[Candidate]) -> f64 {
        if !self.survives || self.city_trade_kill_on & !self.killed != 0 {
            return f64::NEG_INFINITY;
        }
        for (index, target) in targets.iter().enumerate() {
            let bit = 1u32 << index;
            if self.kill_only_on & bit != 0
                && self.killed & bit == 0
                && self.dealt[index] < f64::from(target.hp)
            {
                return f64::NEG_INFINITY;
            }
        }
        let mut score = self.score;
        for (index, target) in targets.iter().enumerate() {
            let bit = 1u32 << index;
            if self.killed & bit != 0 || self.dealt[index] <= 0.0 {
                continue;
            }
            let remaining = f64::from(target.hp) - self.dealt[index];
            if remaining <= 0.0 || remaining > UNFINISHED_HP {
                continue;
            }
            let finisher_spare = candidates.iter().any(|candidate| {
                candidate.target == index
                    && self.spent & (1 << candidate.shooter) == 0
                    && shooters[candidate.shooter].hp >= WOUNDED_STRIKER_HP
            });
            if finisher_spare {
                score -= UNFINISHED_PENALTY_SHARE * target.kill_value;
            }
        }
        score
    }
}

/// The ordered sequence of candidate indices with the best terminal score,
/// and that score. Empty, at zero, when no sequence beats doing nothing.
fn search_kill_sequence(
    shooters: &[Shooter],
    targets: &[Target],
    candidates: &[Candidate],
    field: &mut DangerField,
    survival_after_sequence: bool,
) -> (Vec<usize>, f64) {
    let mut beam = Vec::with_capacity(BEAM_WIDTH);
    beam.push(BeamState::empty(targets.len()));
    let mut next: Vec<BeamState> =
        Vec::with_capacity(BEAM_WIDTH.saturating_mul(candidates.len().min(32)));
    let mut best: (Vec<usize>, f64) = (Vec::new(), 0.0);
    for _depth in 0..MAX_SHOOTERS.min(shooters.len()) {
        next.clear();
        for state in &beam {
            for (index, candidate) in candidates.iter().enumerate() {
                if let Some(extended) = state.extend(
                    index,
                    candidate,
                    shooters,
                    targets,
                    field,
                    survival_after_sequence,
                ) {
                    next.push(extended);
                }
            }
        }
        if next.is_empty() {
            break;
        }
        // Best first; equal scores by the sequence itself, so the plan is a
        // function of the board alone.
        next.sort_by_shared(|a, b| {
            b.score
                .total_cmp(&a.score)
                .then_with(|| a.blows().cmp(b.blows()))
        });
        next.truncate(BEAM_WIDTH);
        for state in &next {
            let terminal = state.terminal(shooters, targets, candidates);
            if terminal > best.1 + 1e-9
                || (terminal > best.1 - 1e-9
                    && !best.0.is_empty()
                    && state.blows() < best.0.as_slice())
            {
                best = (state.blows().to_vec(), terminal);
            }
        }
        std::mem::swap(&mut beam, &mut next);
    }
    best
}

/// `doomed-blow-veto`: the shooters whose every candidate blow would leave
/// them dead on the enemy's next turn — the return damage of the blow (a
/// melee blow's; a ranged blow takes none) plus the danger field at the
/// post-strike stand, priced at its remaining HP, at or over the unit's hit
/// points. A killed target contributes no reply; a melee finisher stands on
/// the tile it emptied. Such a unit has no blow worth the ladder's freedom:
/// the rotation takes it as exposed instead.
fn doomed_shooters(
    shooters: &[Shooter],
    targets: &[Target],
    candidates: &[Candidate],
    field: &mut DangerField,
) -> BTreeSet<u32> {
    let mut doomed = BTreeSet::new();
    let monotonic = candidates
        .windows(2)
        .all(|pair| pair[0].shooter <= pair[1].shooter);
    let mut cursor = 0usize;
    for (index, shooter) in shooters.iter().enumerate() {
        let own_slice: Option<&[Candidate]> = if monotonic {
            while cursor < candidates.len() && candidates[cursor].shooter < index {
                cursor += 1;
            }
            let start = cursor;
            while cursor < candidates.len() && candidates[cursor].shooter == index {
                cursor += 1;
            }
            Some(&candidates[start..cursor])
        } else {
            None
        };
        // `defenders-hold-the-walls`: a threatened city's defender is never
        // doomed by the danger at its stand.
        if shooter.holds_walls {
            continue;
        }
        let check = |candidate: &Candidate, field: &mut DangerField| -> bool {
            let target = &targets[candidate.target];
            let def = effective_strength(candidate.def_base, target.hp);
            let back = if candidate.ranged {
                0.0
            } else {
                upper_roll_damage(&field.probe, candidate.return_on(&field.probe, def))
            };
            let hp = f64::from(shooter.hp) - back;
            if hp <= 0.0 {
                return false;
            }
            let kill = candidate.damage_on(&field.probe, def) >= f64::from(target.hp) * KILL_MARGIN;
            let end = if kill && !candidate.ranged {
                target.pos
            } else {
                candidate.from
            };
            let dead_buf = [target.uid];
            let dead: &[u32] = if kill { &dead_buf } else { &[] };
            let after =
                field.upper_danger_without(end, shooter.uid, hp.floor().max(1.0) as i32, dead);
            hp - after > 0.0
        };
        let (any, survivable) = match own_slice {
            Some(slice) => (!slice.is_empty(), slice.iter().any(|c| check(c, field))),
            None => {
                let mut any = false;
                let mut ok = false;
                for c in candidates.iter().filter(|c| c.shooter == index) {
                    any = true;
                    if check(c, field) {
                        ok = true;
                        break;
                    }
                }
                (any, ok)
            }
        };
        if any && !survivable {
            doomed.insert(shooter.uid);
        }
    }
    doomed
}

fn upper_roll_damage(g: &Game, mean: f64) -> f64 {
    (mean * g.combat_roll_max()).ceil().min(100.0)
}

pub(super) fn melee_health_floor(g: &Game, pid: usize, action: &Action) -> Option<(u32, i32)> {
    let Action::Attack { unit, target } = action else {
        return None;
    };
    let attacker = g.units.get(unit)?;
    g.unit_ids_at(*target)
        .iter()
        .filter_map(|enemy| {
            let defender = &g.units[enemy];
            (defender.owner != pid
                && g.is_at_war(pid, defender.owner)
                && g.rules.units[defender.kind].class == "military")
                .then(|| g.melee_exchange_strengths(*unit, *enemy))
                .flatten()
                .map(|(att, def)| upper_roll_damage(g, g.expected_damage(def, att)) as i32)
        })
        .max()
        .map(|damage| (*unit, attacker.hp - damage))
}

thread_local! {
    /// Each hostile's strike reach beside the envelope it was read with:
    /// (seat, hostile) → (that envelope, strike reach). See
    /// [`AdvancedAi::danger_field`]. Holding the envelope keeps its address
    /// from being reused, so a pointer match cannot be a different envelope.
    static KEPT_STRIKE_REACH: std::cell::RefCell<KeptStrikeReach> =
        const { std::cell::RefCell::new(BTreeMap::new()) };
}

type KeptStrikeReach = BTreeMap<(usize, u32), (Arc<crate::ai::EnvelopeReach>, Arc<[Pos]>)>;

#[cfg(test)]
thread_local! {
    /// How many strike reaches [`AdvancedAi::danger_field`] read fresh.
    pub(super) static STRIKE_REACH_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The strike reach of hostile `id` that seat `pid`'s danger field has read
/// beside `envelope`, for another reader of the same envelope.
pub(crate) fn kept_strike_reach(
    pid: usize,
    id: u32,
    envelope: &Arc<crate::ai::EnvelopeReach>,
) -> Option<Arc<[Pos]>> {
    KEPT_STRIKE_REACH.with(|slot| {
        let kept = slot.borrow();
        let (seen, strike) = kept.get(&(pid, id))?;
        Arc::ptr_eq(seen, envelope).then(|| Arc::clone(strike))
    })
}

fn danger_field_audit_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("CIVVIS_DANGER_FIELD_AUDIT").is_some())
}

impl AdvancedAi {
    /// [`DangerField::with_reach`] on the board this seat is acting on, with
    /// each hostile's reach read from the seat's envelope table instead of
    /// flooded again.
    ///
    /// The planner, the siege stage and the muster each built a fresh field
    /// several times a turn, and every field flooded every visible hostile
    /// twice: `attack_reach`, then `strike_reach_of`. The envelope table
    /// (`BasicAi::enemy_attack_envelopes`) already holds the first, as the
    /// same `attack_reach`, and keeps a hostile's entry — the same `Arc` —
    /// exactly while nothing it read has changed (#5361: no unit that differs
    /// on its sensitive tiles, no map write within its sight; #5366 for air).
    /// The strike reach reads no more than that (its arrivals stay inside the
    /// attack flood and shoot from inside it), so it is kept beside the
    /// envelope and re-read only when the envelope is: the argument
    /// `movement_risk`'s `MovementReachCache` already rests on. A hostile the
    /// table does not hold (an empty attack reach) is read fresh.
    ///
    /// ⚠ Only for the board the seat acts on. Asking the envelope table about
    /// a speculative copy feeds it another branch, and its next ask on the
    /// real board would then recompute every envelope; those callers keep
    /// `with_reach`. With `envelope_cache_across_own_moves` (an evaluator arm,
    /// off in play) the table can lag our own units, so this falls back to
    /// `with_reach` too. `CIVVIS_DANGER_FIELD_AUDIT=1` builds both and reports
    /// any difference.
    pub(super) fn danger_field(&self, g: &Game, pid: usize, strike_reach: bool) -> DangerField {
        if self.base.envelope_cache_across_own_moves {
            return DangerField::with_reach(g, pid, strike_reach);
        }
        let envelopes = self.base.enemy_attack_envelopes(g, pid);
        let field = KEPT_STRIKE_REACH.with(|slot| {
            let mut kept = slot.borrow_mut();
            // Bound what a reused worker thread carries between games.
            if kept.len() > 4096 {
                kept.clear();
            }
            let mut memo = None;
            let hostiles = DangerField::collect_hostile_unit_ids(g, pid)
                .into_iter()
                .map(|id| {
                    let Ok(at) = envelopes.binary_search_by_key(&id, |(hostile, _)| *hostile)
                    else {
                        let flood = if g.host_observed.is_empty() {
                            empty_pos_arc()
                        } else {
                            let _ = memo.get_or_insert_with(|| g.movement_query_memo());
                            Arc::from(g.attack_reach(id))
                        };
                        return (
                            id,
                            flood,
                            strike_reach.then(|| {
                                let _ = memo.get_or_insert_with(|| g.movement_query_memo());
                                strike_reach_of_shared(g, pid, id)
                            }),
                        );
                    };
                    let envelope = &envelopes[at].1;
                    let strike = strike_reach.then(|| match kept.get(&(pid, id)) {
                        Some((seen, strike)) if Arc::ptr_eq(seen, envelope) => Arc::clone(strike),
                        _ => {
                            #[cfg(test)]
                            STRIKE_REACH_READS.with(|reads| reads.set(reads.get() + 1));
                            let _ = memo.get_or_insert_with(|| g.movement_query_memo());
                            let strike = strike_reach_of_shared(g, pid, id);
                            kept.insert((pid, id), (Arc::clone(envelope), Arc::clone(&strike)));
                            strike
                        }
                    });
                    (id, envelope.shared(), strike)
                })
                .collect();
            DangerField::from_shared_hostiles(g, pid, hostiles)
        });
        if danger_field_audit_enabled() {
            let fresh = DangerField::with_reach(g, pid, strike_reach);
            if !field.same_reaches_as(&fresh) {
                eprintln!(
                    "danger-field: STALE field, seat {pid} turn {}: kept {} hostiles, fresh {}",
                    g.turn,
                    field.reaches.len(),
                    fresh.reaches.len()
                );
                let visible = g.rival_unit_sight(pid);
                for unit in g
                    .units
                    .values()
                    .filter(|unit| hostile_in_field(g, pid, visible.as_deref(), unit))
                {
                    let id = unit.id;
                    let envelope = envelopes
                        .binary_search_by_key(&id, |(hostile, _)| *hostile)
                        .ok()
                        .map(|at| envelopes[at].1.as_slice());
                    let flood = g.attack_reach(id);
                    let kept_reach = field
                        .reaches
                        .iter()
                        .find(|(hostile, _)| *hostile == id)
                        .map(|(_, entry)| entry.tiles.as_ref());
                    let fresh_reach = fresh
                        .reaches
                        .iter()
                        .find(|(hostile, _)| *hostile == id)
                        .map(|(_, entry)| entry.tiles.as_ref());
                    if envelope.is_some_and(|tiles| tiles != flood.as_slice())
                        || kept_reach != fresh_reach
                    {
                        eprintln!(
                            "  hostile {id} {} owner {} at {:?} air {}: envelope {} flood {} \
                             (envelope==flood {}), strike kept {} fresh {}",
                            unit.kind.as_str(),
                            unit.owner,
                            unit.pos,
                            g.rules.units[unit.kind].domain.as_deref() == Some("air"),
                            envelope.map_or(-1, |tiles| tiles.len() as i64),
                            flood.len(),
                            envelope.is_none_or(|tiles| tiles == flood.as_slice()),
                            kept_reach.map_or(0, |reach| reach.len()),
                            fresh_reach.map_or(0, |reach| reach.len()),
                        );
                    }
                }
            }
            return fresh;
        }
        field
    }

    /// Speculative-clone counterpart to [`Self::danger_field`]: reuses every
    /// unaffected hostile's cached live attack reach and `KEPT_STRIKE_REACH`
    /// entry read-only via [`BasicAi::peek_speculative_hostile_envelopes`]
    /// without mutating `attack_envelope_cache`, `envelope_board`,
    /// `enemy_envelope_cache`, or `KEPT_STRIKE_REACH`.
    pub(super) fn danger_field_speculative(
        &self,
        g: &Game,
        pid: usize,
        strike_reach: bool,
    ) -> DangerField {
        if self.base.envelope_cache_across_own_moves {
            return DangerField::with_reach(g, pid, strike_reach);
        }
        let hostile_ids = DangerField::collect_hostile_unit_ids(g, pid);
        if hostile_ids.is_empty() {
            return DangerField::from_shared_hostiles(g, pid, Vec::new());
        }
        let cached = self
            .base
            .peek_speculative_hostile_envelopes(g, pid, &hostile_ids);
        let field = KEPT_STRIKE_REACH.with(|slot| {
            let kept = slot.borrow();
            let mut memo = None;
            let hostiles = hostile_ids
                .into_iter()
                .zip(cached)
                .map(|(id, env_opt)| match env_opt {
                    Some(envelope) => {
                        let strike = strike_reach.then(|| match kept.get(&(pid, id)) {
                            Some((seen, strike)) if Arc::ptr_eq(seen, &envelope) => {
                                Arc::clone(strike)
                            }
                            _ => {
                                let _ = memo.get_or_insert_with(|| g.movement_query_memo());
                                strike_reach_of_shared(g, pid, id)
                            }
                        });
                        (id, envelope.shared(), strike)
                    }
                    None => {
                        let _ = memo.get_or_insert_with(|| g.movement_query_memo());
                        let flood: Arc<[Pos]> = Arc::from(g.attack_reach(id));
                        let strike = strike_reach.then(|| strike_reach_of_shared(g, pid, id));
                        (id, flood, strike)
                    }
                })
                .collect();
            DangerField::from_shared_hostiles(g, pid, hostiles)
        });
        if danger_field_audit_enabled() {
            let fresh = DangerField::with_reach(g, pid, strike_reach);
            assert!(
                field.same_reaches_as(&fresh),
                "danger-field-speculative: STALE field, seat {pid} turn {}: kept {} hostiles, fresh {}",
                g.turn,
                field.reaches.len(),
                fresh.reaches.len()
            );
            return fresh;
        }
        field
    }
}

impl AdvancedAi {
    /// `falling-city-outranks-the-heal`: whether a melee land unit fit to
    /// fight ([`ROTATE_HP`] or more) but still recovering toward
    /// [`RETURN_HP`] stays in the fight because a hostile city with no
    /// walls standing and at most [`FALLING_CITY_HP`] health lies within
    /// [`FALLING_CITY_REACH`] tiles. Such a city cannot strike, and a blow
    /// takes it; the heal slot and the recovery rotation otherwise held the
    /// bodies that would.
    ///
    /// Live Emperor civvis-20261008T182825Z (game 428): Yokohama stood with
    /// no walls at 1 to 40 health from turn 142 to 153 while the takers in
    /// reach logged "holds position to heal" at 63 and 78 hp seven tiles out
    /// and the capture read "6 no walk"; Japan won on Culture at 161. Over the 10-06/07/08
    /// runs, 11 of 26 such falling cities took more than two turns or never
    /// fell.
    pub(super) fn falling_city_calls(&self, g: &Game, pid: usize, uid: u32) -> bool {
        if !self.falling_city_outranks_the_heal {
            return false;
        }
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        let spec = &g.rules.units[unit.kind];
        if unit.hp < ROTATE_HP
            || !spec.is_melee_capable()
            || spec
                .domain
                .as_deref()
                .is_some_and(|domain| domain != "land")
            || g.is_embarked(unit)
        {
            return false;
        }
        g.cities.values().any(|city| {
            city.owner != pid
                && g.is_at_war(pid, city.owner)
                && city.wall_hp <= 0
                && city.hp <= FALLING_CITY_HP
                && g.wdist(city.pos, unit.pos) <= FALLING_CITY_REACH
        })
    }

    /// The live controller must also honor this policy when its fresh combat
    /// preview disagrees with the native damage model.
    pub fn live_strike_survival_enabled(&self) -> bool {
        self.doomed_blow_veto || self.doomed_blow_veto_2
    }

    /// Gene `dialogue-never-declares-war`. The brain never sees a leader
    /// statement; the live controller's dialogue closer answers it, so the
    /// bridge reply carries the policy there.
    pub fn dialogue_never_declares_war_enabled(&self) -> bool {
        self.dialogue_never_declares_war
    }

    /// Gene `ranged-before-melee`: the live bridge orders a frame's shots at
    /// a target ahead of the melee blows on it.
    pub fn ranged_before_melee_enabled(&self) -> bool {
        self.ranged_before_melee
    }

    /// Apply the selected survival policy to a live bridge finishing volley.
    /// The bridge commits these actions before `take_turn`, so the ordinary
    /// battle planner cannot protect their strikers afterwards. Recheck the
    /// whole resulting board: a later friendly kill can remove an earlier
    /// striker's reply threat. Off, neither the actions nor the board are read.
    pub fn live_finishing_actions_survive<'a>(
        &self,
        before: &Game,
        pid: usize,
        actions: impl IntoIterator<Item = &'a Action>,
    ) -> bool {
        self.live_finishing_actions_survive_with_guards(before, pid, actions, &BTreeSet::new())
    }

    /// Apply the finishing forecast to the named capital guards without
    /// enabling the wider survival policy for the rest of the army.
    pub(crate) fn live_finishing_actions_survive_with_guards<'a>(
        &self,
        before: &Game,
        pid: usize,
        actions: impl IntoIterator<Item = &'a Action>,
        capital_guards: &BTreeSet<u32>,
    ) -> bool {
        let check_all = self.doomed_blow_veto || self.doomed_blow_veto_2;
        if !check_all && capital_guards.is_empty() {
            return true;
        }
        let mut after = before.speculative_clone();
        let mut strikers = BTreeSet::new();
        for action in actions {
            let protected = match action {
                Action::Attack { unit, .. } | Action::Ranged { unit, .. }
                    if check_all || capital_guards.contains(unit) =>
                {
                    Some(*unit)
                }
                _ => None,
            };
            // A sampled melee exchange is not the health the host promises.
            // Reserve the upper roll before pricing the reply at the resulting
            // wounded strength. Do not spend uncertain post-kill healing here.
            let health_floor = protected.and_then(|_| melee_health_floor(&after, pid, action));
            if after.apply(pid, action).is_err() {
                return false;
            }
            if let Some((uid, hp)) = health_floor {
                if hp <= 0 {
                    return false;
                }
                if let Some(unit) = after.units.get_mut(&uid) {
                    unit.hp = unit.hp.min(hp);
                }
            }
            if let Some(unit) = protected {
                strikers.insert(unit);
            }
        }
        let mut field = self.danger_field_speculative(&after, pid, self.strike_reach);
        strikers.into_iter().all(|uid| {
            after.units.get(&uid).is_some_and(|unit| {
                // Each source rounds independently; rounding only their sum
                // can lose a lethal point when several enemies can reply.
                let incoming = field.upper_danger_without(unit.pos, uid, unit.hp, &[]);
                let started_healthy = before
                    .units
                    .get(&uid)
                    .is_some_and(|unit| unit.hp >= WOUNDED_STRIKER_HP);
                incoming < f64::from(unit.hp) && (started_healthy || incoming <= NO_DANGER)
            })
        })
    }

    /// Whether the battle plan has already ordered this unit this turn, so
    /// the per-unit ladder leaves it where the plan put it.
    pub(super) fn battle_planner_claims(&self, uid: u32) -> bool {
        self.battle_planner_ordered.contains(&uid)
    }

    /// Plan and play the force's turn: the kill plan, then the heal
    /// rotation, then — version two — the positions plan. `true` when a blow
    /// landed, so the caller rebuilds its force picture. Nothing is read with
    /// both versions off.
    pub(super) fn plan_battle(&mut self, g: &mut Game, pid: usize, plan: &StrategicPlan) -> bool {
        self.battle_planner_ordered.clear();
        if !self.battle_planner_on() {
            return false;
        }
        self.credit_orders(g, OrderStep::Withdraw);
        self.battle_planner_recovering.retain(|uid| {
            g.units
                .get(uid)
                .is_some_and(|unit| unit.owner == pid && unit.hp < RETURN_HP)
        });
        self.prune_stale_siege_reservations(g, pid);
        let mut captured_city = false;
        if self.siege_assault_turn_solver {
            captured_city = self.solve_immediate_city_capture(g, pid, plan);
            if captured_city {
                self.credit_orders(g, OrderStep::BattlePlanner);
            }
        }
        let mut field = self.danger_field(g, pid, self.strike_reach);
        if self.shared_danger {
            field.share(g);
        }
        self.census.strike_reach_widened += field.widened;
        if field.widened > 0 {
            think!(self.journal(), Military, Detail,
                "Strike reach: {} hostile(s) can hit tiles the movement flood read as safe", field.widened;
                "a unit stopped by our zone of control keeps its movement for the blow; \
                 the danger field, the rotation and the slots read that reach");
        }
        let (blows, armed, wanted, mut doomed) = self.kill_sequence_in(g, pid, &mut field);
        self.battle_planner_wanted_previews = wanted;
        let mut struck = false;
        let mut strikers = BTreeSet::new();
        if !blows.is_empty() {
            let planned_kills = blows.iter().filter(|blow| blow.finishes).count() as u32;
            self.census.battle_plan_kills += planned_kills;
            let (verified, verified_kills, dropped) = self.verify_blows(g, pid, plan, &blows);
            self.census.battle_plan_verified_kills += verified_kills;
            self.census.battle_plan_dropped_blows += dropped;
            self.journal_kill_plan(g, &verified);
            strikers.extend(verified.iter().map(|blow| blow.unit));
            struck = self.apply_blows(g, pid, &verified);
            self.credit_orders(g, OrderStep::BattlePlanner);
        }
        if struck {
            field = self.danger_field(g, pid, self.strike_reach);
            if self.shared_danger {
                field.share(g);
            }
        }
        // `emptied-camp-is-taken`: a camp the blows emptied, or one that
        // stood empty, is walked onto before the rotation and the positions
        // plan claim the soldier that can reach it. Nothing with the gene off.
        // See `advanced/emptied_camp_is_taken.rs`.
        self.take_emptied_camps(g, pid, &mut field);
        if self.doomed_blow_veto_2 {
            doomed.retain(|uid| !strikers.contains(uid));
        }
        // An active Domination siege owns its members' blows: its train has
        // priced the assault as a whole. See `active_siege_member`.
        doomed.retain(|uid| !self.active_siege_member(g, pid, *uid));
        self.census.battle_plan_doomed += doomed.len() as u32;
        if !doomed.is_empty() {
            think!(self.journal(), Military, Decision,
                "Battle plan: {} unit(s) have no blow they would survive", doomed.len();
                "return damage plus the danger at every stand reaches their hit points; \
                 the rotation takes them as exposed and the ladder leaves them alone");
        }
        let (rotations, covering_fire) =
            self.rotate_wounded(g, pid, &mut field, &strikers, &doomed);
        struck |= covering_fire | captured_city;
        self.credit_orders(g, OrderStep::Rotation);
        self.census.battle_plan_rotations += rotations;
        if self.siege_assault_turn_solver
            && self.solve_siege_ring_and_bombardment(g, pid, plan, &mut field)
        {
            struck = true;
            self.credit_orders(g, OrderStep::BattlePlanner);
        }
        // `battle-planner-2` (and three): the positions plan, on a force
        // picture that no longer holds the defenders the kill plan removed.
        // The caller's own rebuild after a strike is the version-one
        // contract and stands.
        if self.positions_plan_on() {
            if struck {
                self.rebuild_force_groups(g, pid, plan);
                self.force_groups_dirty = false;
            }
            self.plan_positions(g, pid, plan, &mut field, &armed);
        }
        struck
    }

    /// The kill plan alone — the ordered blows the search chose, before any
    /// clone has seen them. Pure: for tests and explainers.
    #[cfg(test)]
    pub(super) fn kill_sequence(&self, g: &Game, pid: usize) -> Vec<Blow> {
        let mut field = DangerField::new(g, pid);
        self.kill_sequence_in(g, pid, &mut field).0
    }

    /// `battle-planner-3`: the pairs the kill plan wants the host to price —
    /// `(unit, target tile, ranged)` — as the last plan left them. Empty
    /// with the version off. `civvis_orders` reads it after `take_turn` and
    /// issues a `preview` order per pair.
    pub fn wanted_previews(&self) -> Vec<WantedPreview> {
        self.battle_planner_wanted_previews.clone()
    }

    /// The top [`MAX_WANTED_PREVIEWS`] candidate pairs by closed-form
    /// damage, read from the unit's own tile (where the host would simulate
    /// them), that the host has not priced yet.
    fn wanted_previews_of(
        &self,
        g: &Game,
        shooters: &[Shooter],
        targets: &[Target],
        candidates: &[Candidate],
    ) -> Vec<WantedPreview> {
        if !self.battle_planner_3 {
            return Vec::new();
        }
        let mut ranked: Vec<(f64, u32, Pos, bool)> = candidates
            .iter()
            .filter(|candidate| {
                candidate.host.is_none() && candidate.from == shooters[candidate.shooter].pos
            })
            .map(|candidate| {
                let target = &targets[candidate.target];
                let damage =
                    candidate.damage_on(g, effective_strength(candidate.def_base, target.hp));
                (
                    damage,
                    shooters[candidate.shooter].uid,
                    target.pos,
                    candidate.ranged,
                )
            })
            .collect();
        ranked.sort_by_shared(|a, b| {
            b.0.total_cmp(&a.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.cmp(&b.2))
                .then_with(|| a.3.cmp(&b.3))
        });
        let mut wanted: Vec<WantedPreview> = Vec::new();
        for (_, uid, pos, ranged) in ranked {
            if wanted.len() >= MAX_WANTED_PREVIEWS {
                break;
            }
            if !wanted.contains(&(uid, pos, ranged)) {
                wanted.push((uid, pos, ranged));
            }
        }
        wanted
    }

    /// The ordered blows, every unit that had a legal blow to offer, the
    /// pairs version three wants the host to price, and — `doomed-blow-veto`
    /// — the shooters whose every blow would leave them dead next turn.
    fn kill_sequence_in(
        &self,
        g: &Game,
        pid: usize,
        field: &mut DangerField,
    ) -> (Vec<Blow>, BTreeSet<u32>, Vec<WantedPreview>, BTreeSet<u32>) {
        let (shooters, targets, mut candidates, mut armed) = self.strike_candidates(g, pid, field);
        if candidates.is_empty() {
            return (Vec::new(), armed, Vec::new(), BTreeSet::new());
        }
        let doomed = if self.doomed_blow_veto || self.doomed_blow_veto_2 {
            doomed_shooters(&shooters, &targets, &candidates, field)
        } else {
            BTreeSet::new()
        };
        armed.retain(|uid| !doomed.contains(uid));
        let wanted = self.wanted_previews_of(g, &shooters, &targets, &candidates);
        // Rotation runs after the selected blows have been applied. A veto
        // must therefore reach the search itself, before a profitable trade
        // can spend a unit whose every strike was judged unsurvivable.
        if self.doomed_blow_veto && !doomed.is_empty() {
            candidates.retain(|candidate| {
                candidate.kill_only || !doomed.contains(&shooters[candidate.shooter].uid)
            });
        }
        let (sequence, score) = search_kill_sequence(
            &shooters,
            &targets,
            &candidates,
            field,
            self.doomed_blow_veto_2,
        );
        if score <= 0.0 || sequence.is_empty() {
            return (Vec::new(), armed, wanted, doomed);
        }
        let mut dealt = vec![0.0; targets.len()];
        let mut blows = Vec::with_capacity(sequence.len());
        for index in sequence {
            let candidate = &candidates[index];
            let target = &targets[candidate.target];
            let remaining = (f64::from(target.hp) - dealt[candidate.target]).max(1.0);
            let def = effective_strength(candidate.def_base, remaining.round() as i32);
            let expected = candidate.damage_on(g, def);
            dealt[candidate.target] += expected;
            blows.push(Blow {
                unit: shooters[candidate.shooter].uid,
                from: candidate.from,
                target: target.pos,
                defender: target.uid,
                ranged: candidate.ranged,
                expected,
                finishes: dealt[candidate.target] >= f64::from(target.hp) * KILL_MARGIN,
            });
        }
        (blows, armed, wanted, doomed)
    }

    /// Every legal blow each eligible unit could make this turn, from its
    /// own tile or after a move, priced with the engine's pair on the probe.
    ///
    /// The fourth element is every unit that has a legal blow this turn —
    /// the shooters, whether or not the search spends them, and a siege
    /// unit left to the ladder for a city shot. `battle-planner-2` leaves
    /// these to the ladder rather than placing them: a declined shot is
    /// still the ladder's to price on its own clone, as it always was.
    fn strike_candidates(
        &self,
        g: &Game,
        pid: usize,
        field: &mut DangerField,
    ) -> (Vec<Shooter>, Vec<Target>, Vec<Candidate>, BTreeSet<u32>) {
        // Targets: the strongest hostile military unit on each visible tile
        // that is not a City Center or an Encampment — the defender the
        // engine will resolve against, as `fire_plan` reads it.
        let war_mask = g.war_mask_cached(pid);
        if war_mask == Some(0) {
            return (Vec::new(), Vec::new(), Vec::new(), BTreeSet::new());
        }
        let mut war = crate::ai::WarMemo::new(g, pid);
        let mut enemy_owners = crate::small_list::SmallList::<usize, 16>::new(0);
        for player in &g.players {
            if player.id != pid && player.alive {
                let at_war = match war_mask {
                    Some(mask) if player.id < 64 => (mask & (1u64 << player.id)) != 0,
                    _ => war.at_war_with(player.id),
                };
                if at_war {
                    enemy_owners.push(player.id);
                }
            }
        }
        let mut tile_entries: Vec<(Pos, (u32, f64))> = Vec::new();
        for &enemy_owner in &enemy_owners {
            g.units.with_owner_ids(enemy_owner, |ids| {
                for &uid in ids {
                    let Some(unit) = g.units.get(&uid) else {
                        continue;
                    };
                    let spec = &g.rules.units[unit.kind];
                    if spec.class != "military"
                        || !g.unit_detected_by(unit, pid)
                        || g.city_at(unit.pos).is_some()
                        || g.defending_district_at(unit.pos).is_some()
                    {
                        continue;
                    }
                    let unit_eff = effective_strength(g.unit_strength(unit, true), unit.hp);
                    if let Some((_, entry)) =
                        tile_entries.iter_mut().find(|(pos, _)| *pos == unit.pos)
                    {
                        let (current, current_eff) = *entry;
                        if unit_eff > current_eff || (unit_eff == current_eff && unit.id < current)
                        {
                            *entry = (unit.id, unit_eff);
                        }
                    } else {
                        tile_entries.push((unit.pos, (unit.id, unit_eff)));
                    }
                }
            });
        }
        tile_entries.sort_by_key_shared(|(pos, _)| *pos);
        let mut targets: Vec<Target> = tile_entries
            .into_iter()
            .map(|(pos, (uid, _))| {
                let unit = &g.units[&uid];
                let spec = &g.rules.units[unit.kind];
                let strength = threat_strength(g, unit);
                // `siege-at-the-walls-dies-first`: see
                // `advanced/siege_at_the_walls_dies_first.rs`.
                let wall_threat = if self.siege_at_the_walls_dies_first {
                    self.wall_threat_scale(g, pid, uid)
                } else {
                    0.0
                };
                let hostage = self.taken_civilian_value_at(g, pid, pos);
                // Killing an enemy escort stacked on a rival Settler or Builder
                // exposes that civilian for immediate capture. Keep the bonus
                // kill-only (inside `kill_value`, not `hostage`) so we focus-fire
                // to finish escorts without taking losing non-killing pokes.
                let escort_kill_prize = if hostage == 0.0 && !self.base.minor {
                    g.unit_ids_at(pos)
                        .iter()
                        .filter_map(|&oid| {
                            let stacked = g.units.get(&oid)?;
                            if stacked.owner == pid
                                || !war.at_war_with(stacked.owner)
                                || !g.unit_detected_by(stacked, pid)
                            {
                                return None;
                            }
                            match stacked.kind.as_str() {
                                "settler" => Some(220.0),
                                "builder" => Some(75.0),
                                _ => None,
                            }
                        })
                        .fold(0.0_f64, f64::max)
                } else {
                    0.0
                };
                Target {
                    uid,
                    pos,
                    hp: unit.hp,
                    strength,
                    kill_value: unit_value(
                        spec.cost,
                        strength,
                        spec.siege,
                        spec.is_melee_capable(),
                        spec.has_ranged_attack(),
                    ) + super::siege_at_the_walls_dies_first::WALL_THREAT_KILL_PREMIUM
                        * wall_threat
                        + escort_kill_prize,
                    siege: spec.siege,
                    captures: spec.is_melee_capable(),
                    ranged: spec.has_ranged_attack(),
                    wall_threat,
                    // `taken-settler-is-retaken`: see
                    // `advanced/taken_settler_is_retaken.rs`.
                    hostage,
                }
            })
            .collect();
        let mut armed: BTreeSet<u32> = BTreeSet::new();
        if targets.is_empty() {
            return (Vec::new(), Vec::new(), Vec::new(), armed);
        }
        let wall_threats = targets
            .iter()
            .filter(|target| target.wall_threat > 0.0)
            .count();
        if wall_threats > 0 {
            think!(self.journal(), Military, Detail,
                "Wall threats: {} gun(s) or taker(s) at our walls are the kill plan's first targets", wall_threats;
                "siege-at-the-walls-dies-first: a kill adds {:.0}, a point of damage {:.0}",
                super::siege_at_the_walls_dies_first::WALL_THREAT_KILL_PREMIUM,
                super::siege_at_the_walls_dies_first::WALL_THREAT_DAMAGE_PREMIUM);
        }
        let mut enemy_city_positions = crate::small_list::SmallList::<Pos, 16>::new((0, 0));
        for &enemy_owner in &enemy_owners {
            g.cities.with_ids_for_owner(enemy_owner, |cids| {
                for &cid in cids {
                    if let Some(city) = g.cities.get(&cid) {
                        enemy_city_positions.push(city.pos);
                    }
                }
            });
        }
        let enemy_city_near = |pos: Pos, range: i32| {
            enemy_city_positions
                .iter()
                .any(|&city_pos| g.wdist(city_pos, pos) <= range)
        };
        let min_step_at_least_quarter = g.rules.terrains.values().all(|t| t.move_cost >= 0.25);
        let mut ids = g.player_unit_ids(pid);
        ids.sort_unstable();
        let frame = g.player_vision_frame(pid);
        let viewers = g.visibility_viewers(pid);
        let mut shooters: Vec<Shooter> = Vec::new();
        let mut candidates: Vec<Candidate> = Vec::new();
        for uid in ids {
            let unit = &g.units[&uid];
            let spec = &g.rules.units[unit.kind];
            if spec.class != "military"
                || spec.domain.as_deref() == Some("air")
                || unit.linked_to.is_some()
                || unit.attacks_left <= 0
                || unit.moves_left <= 0.0
                || !(spec.is_melee_capable() || spec.has_ranged_attack())
                || self.battle_planner_recovering.contains(&uid)
                || self.battle_planner_ordered.contains(&uid)
                || (self.guard_is_reserved_for_civilian(uid)
                    // `every-shooter-at-the-walls`: an escort may shoot a
                    // wall threat from where it stands.
                    && !(self.every_shooter_at_the_walls_active() && spec.has_ranged_attack()))
                // `battle-planner-3`: the siege's taker is held back once the
                // target city can actually be captured (walls breached, siege
                // tower bypass, `Take`, or an explicit reservation).
                || (self.battle_planner_3 && self.taker_held_for_capture(g, pid, uid))
            {
                continue;
            }
            let range = if spec.has_ranged_attack() {
                g.unit_attack_range(uid).max(1)
            } else {
                1
            };
            // A siege unit within range of an enemy city is the ladder's:
            // its shot is the wall, not a unit.
            if spec.siege && enemy_city_near(unit.pos, range + g.unit_max_moves(uid).ceil() as i32)
            {
                armed.insert(uid);
                continue;
            }
            // So is a shooter of a siege reducing an unwalled city: its shot
            // is the city's health, not the next reliever. See
            // `siege_train::unwalled_siege_member`.
            if spec.has_ranged_attack() && self.unwalled_siege_member(g, pid, uid) {
                armed.insert(uid);
                continue;
            }
            let recovering = self.battle_planner_recovering.contains(&uid)
                || self.guard_is_reserved_for_civilian(uid);
            if recovering && !spec.has_ranged_attack() {
                continue;
            }
            // Even on railroads (0.25 MP/tile), a unit cannot reach farther than
            // `ceil(moves_left * 4) + 1` hexes. Skip `g.reachable(uid)` for units
            // that cannot reach within `range` of any visible hostile target.
            if recovering {
                if !targets
                    .iter()
                    .any(|t| g.wdist_capped(unit.pos, t.pos, range) <= range)
                {
                    continue;
                }
            } else if min_step_at_least_quarter {
                let max_reach = (unit.moves_left * 4.0)
                    .ceil()
                    .max(1.0)
                    .min(i32::MAX as f64 / 2.0) as i32
                    + 1
                    + range;
                if !targets
                    .iter()
                    .any(|t| g.wdist_capped(unit.pos, t.pos, max_reach) <= max_reach)
                {
                    continue;
                }
            }
            let shooter_index = shooters.len();
            let mut own: Vec<Candidate> = Vec::new();
            let firing_post = self.defensive_firing_radius(g, pid, uid);
            let immobile_siege = !spec.is_melee_capable()
                && spec.sets_up()
                && !g.siege_may_attack_after_moving(unit);
            let mut stands: Vec<Pos> = vec![unit.pos];
            if !recovering && !immobile_siege {
                stands.extend(g.reachable(uid));
            }
            // Tile distance is a metric, so a target farther from the unit
            // than its farthest stand plus its range is out of range from
            // every stand: the per-stand scans below read only the rest, in
            // the same order.
            let spread = stands
                .iter()
                .map(|stand| g.wdist(unit.pos, *stand))
                .max()
                .unwrap_or(0);
            let reach = spread.saturating_add(range);
            let near: Vec<usize> = (0..targets.len())
                .filter(|&index| g.wdist_capped(unit.pos, targets[index].pos, reach) <= reach)
                .collect();
            if near.is_empty() {
                continue;
            }
            let value = unit_value(
                spec.cost,
                threat_strength(g, unit),
                spec.siege,
                spec.is_melee_capable(),
                spec.has_ranged_attack(),
            );
            for stand in stands {
                if !near
                    .iter()
                    .any(|&index| g.wdist(stand, targets[index].pos) <= range)
                {
                    continue;
                }
                let ranged_stand_allowed =
                    firing_post.is_none_or(|(city, radius)| g.wdist(stand, city) <= radius);
                if stand != unit.pos {
                    let can_fire_after_move = spec.has_ranged_attack()
                        && ranged_stand_allowed
                        && (!spec.sets_up() || g.siege_may_attack_after_moving(unit));
                    let any_plausible = near.iter().any(|&index| {
                        let target_pos = targets[index].pos;
                        let dist = g.wdist(stand, target_pos);
                        if dist > range {
                            return false;
                        }
                        let ranged_ok = can_fire_after_move
                            && !g.strike_blocked(uid, target_pos)
                            && g.unit_has_line_of_sight_from(uid, stand, target_pos);
                        let melee_ok = spec.is_melee_capable()
                            && dist == 1
                            && !g.strike_blocked(uid, target_pos)
                            && g.unit_can_melee_target_domain(uid, target_pos)
                            && g.melee_target_territory_open(unit, target_pos);
                        ranged_ok || melee_ok
                    });
                    if !any_plausible {
                        continue;
                    }
                }
                let read = |board: &Game| -> Vec<Candidate> {
                    let mut found = Vec::new();
                    for &target_index in &near {
                        let target = &targets[target_index];
                        if g.wdist(stand, target.pos) > range {
                            continue;
                        }
                        if spec.has_ranged_attack()
                            && ranged_stand_allowed
                            && board.ranged_order_is_legal(
                                pid,
                                uid,
                                target.pos,
                                frame.as_ref(),
                                &viewers,
                            )
                        {
                            if let Some((att, def)) =
                                board.ranged_strike_strengths(uid, target.uid, target.pos)
                            {
                                found.push(Candidate {
                                    shooter: shooter_index,
                                    target: target_index,
                                    from: stand,
                                    ranged: true,
                                    att,
                                    def_base: def + wounded_penalty(target.hp),
                                    host: None,
                                    kill_only: false,
                                });
                            }
                        }
                        if spec.is_melee_capable()
                            && board.melee_order_is_legal(pid, uid, target.pos)
                        {
                            if let Some((att, def)) =
                                board.melee_exchange_strengths(uid, target.uid)
                            {
                                found.push(Candidate {
                                    shooter: shooter_index,
                                    target: target_index,
                                    from: stand,
                                    ranged: false,
                                    att,
                                    def_base: def + wounded_penalty(target.hp),
                                    host: None,
                                    kill_only: false,
                                });
                            }
                        }
                    }
                    found
                };
                let mut found = if stand == unit.pos {
                    read(g)
                } else {
                    field.at_stand(uid, stand, read).unwrap_or_default()
                };
                // `battle-planner-3`: the host's own reading of the pair
                // replaces the closed form for that pair, from every stand:
                // the reading is made of the defender's tile and health and
                // the attacker's health and promotions, none of which a move
                // changes (a river crossing is the one term it misses).
                if self.battle_planner_3 {
                    for candidate in &mut found {
                        candidate.host = g
                            .host_preview(uid, targets[candidate.target].pos, candidate.ranged)
                            .map(|(_, _, to_attacker, to_defender)| {
                                (f64::from(to_defender), f64::from(to_attacker))
                            });
                    }
                }
                own.extend(found);
            }
            if recovering {
                // `stands` is already limited to `unit.pos`; drop any melee
                // blow read from it too.
                own.retain(|candidate| candidate.ranged && candidate.from == unit.pos);
                // `every-shooter-at-the-walls`: an escort's shot at a wall
                // threat is a full blow, not kill-only. Nothing else changes.
                let escort_fires = self.every_shooter_at_the_walls_active()
                    && !self.battle_planner_recovering.contains(&uid);
                for candidate in &mut own {
                    candidate.kill_only =
                        !(escort_fires && targets[candidate.target].wall_threat > 0.0);
                }
                if escort_fires {
                    own.retain(|candidate| !candidate.kill_only);
                }
            }
            if own.is_empty() {
                continue;
            }
            if !recovering {
                armed.insert(uid);
            }
            // Per target keep the unit's own tile and the safest stands
            // after it, so the search is not spent choosing among tiles
            // that differ only in exposure. Sort once by `target` and slice
            // contiguous runs instead of scanning all `targets` per shooter.
            own.sort_by_key_shared(|candidate| candidate.target);
            let mut kept: Vec<Candidate> = Vec::with_capacity(own.len());
            let mut keyed: Vec<(bool, f64, f64, i64, Pos, bool, usize)> = Vec::new();
            let mut stands_kept: Vec<Pos> = Vec::new();
            let mut cursor = 0usize;
            while cursor < own.len() {
                let target_index = own[cursor].target;
                let mut end = cursor + 1;
                while end < own.len() && own[end].target == target_index {
                    end += 1;
                }
                let target = &targets[target_index];
                let target_eff = effective_strength(own[cursor].def_base, target.hp);
                keyed.clear();
                keyed.extend((cursor..end).map(|idx| {
                    let candidate = &own[idx];
                    let def = if (candidate.def_base - own[cursor].def_base).abs() == 0.0 {
                        target_eff
                    } else {
                        effective_strength(candidate.def_base, target.hp)
                    };
                    let danger = field.danger(candidate.from, uid);
                    let damage = candidate.damage_on(g, def);
                    let cover = -(g.tile_defense_bonus(candidate.from) * 10.0).round() as i64;
                    (
                        candidate.from != unit.pos,
                        danger,
                        -damage,
                        cover,
                        candidate.from,
                        !candidate.ranged,
                        idx,
                    )
                }));
                keyed.sort_by_shared(|a, b| {
                    a.0.cmp(&b.0)
                        .then_with(|| a.1.total_cmp(&b.1))
                        .then_with(|| a.2.total_cmp(&b.2))
                        .then_with(|| a.3.cmp(&b.3))
                        .then_with(|| a.4.cmp(&b.4))
                        .then_with(|| a.5.cmp(&b.5))
                });
                stands_kept.clear();
                for &(_, _, _, _, from, _, idx) in &keyed {
                    if !stands_kept.contains(&from) {
                        if stands_kept.len() >= FROM_TILES_PER_PAIR {
                            continue;
                        }
                        stands_kept.push(from);
                    }
                    kept.push(own[idx].clone());
                }
                cursor = end;
            }
            shooters.push(Shooter {
                uid,
                pos: unit.pos,
                hp: unit.hp,
                cost: spec.cost,
                value,
                holds_walls: self.holds_the_walls(g, pid, uid),
            });
            candidates.extend(kept);
        }
        if candidates.is_empty() {
            return (Vec::new(), Vec::new(), Vec::new(), armed);
        }
        // The most finishable targets, and the shooters with the heaviest
        // blow, within the search's bounds.
        let mut has_candidate = vec![false; targets.len()];
        for candidate in &candidates {
            has_candidate[candidate.target] = true;
        }
        let mut target_order: Vec<usize> = (0..targets.len())
            .filter(|&index| has_candidate[index])
            .collect();
        target_order.sort_by_shared(|a, b| {
            // `siege-at-the-walls-dies-first`: wall threats are never the
            // targets trimmed away. Constant false with the gene off.
            targets[*b]
                .wall_threat
                .total_cmp(&targets[*a].wall_threat)
                .then_with(|| targets[*a].hp.cmp(&targets[*b].hp))
                .then_with(|| targets[*b].kill_value.total_cmp(&targets[*a].kill_value))
                .then_with(|| targets[*a].uid.cmp(&targets[*b].uid))
        });
        target_order.truncate(MAX_TARGETS);
        let mut target_selected = vec![false; targets.len()];
        for &t in &target_order {
            target_selected[t] = true;
        }
        let mut heaviest = vec![0.0_f64; shooters.len()];
        for candidate in &candidates {
            if target_selected[candidate.target] {
                let dmg = candidate.damage_on(
                    g,
                    effective_strength(candidate.def_base, targets[candidate.target].hp),
                );
                if dmg > heaviest[candidate.shooter] {
                    heaviest[candidate.shooter] = dmg;
                }
            }
        }
        let mut shooter_order: Vec<usize> =
            (0..shooters.len()).filter(|&s| heaviest[s] > 0.0).collect();
        shooter_order.sort_by_shared(|&a, &b| {
            heaviest[b]
                .total_cmp(&heaviest[a])
                .then_with(|| shooters[a].uid.cmp(&shooters[b].uid))
        });
        shooter_order.truncate(MAX_SHOOTERS);
        let mut target_remap = vec![usize::MAX; targets.len()];
        let mut shooter_remap = vec![usize::MAX; shooters.len()];
        let mut kept_targets: Vec<Target> = Vec::with_capacity(target_order.len());
        let mut kept_shooters: Vec<Shooter> = Vec::with_capacity(shooter_order.len());
        let mut order = target_order;
        order.sort_unstable();
        for index in order {
            target_remap[index] = kept_targets.len();
            kept_targets.push(targets[index].clone());
        }
        shooter_order.sort_unstable();
        for index in shooter_order {
            shooter_remap[index] = kept_shooters.len();
            kept_shooters.push(shooters[index].clone());
        }
        let kept: Vec<Candidate> = candidates
            .into_iter()
            .filter_map(|mut candidate| {
                let shooter = shooter_remap[candidate.shooter];
                let target = target_remap[candidate.target];
                if shooter == usize::MAX || target == usize::MAX {
                    return None;
                }
                candidate.shooter = shooter;
                candidate.target = target;
                Some(candidate)
            })
            .collect();
        targets = kept_targets;
        (kept_shooters, targets, kept, armed)
    }

    /// Replay the plan on one speculative clone, through the same exact
    /// forward model the ladder scores with, and keep the blows it accepts.
    /// Returns them with the kills the clone saw and the blows it dropped.
    fn verify_blows(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        blows: &[Blow],
    ) -> (Vec<Blow>, u32, u32) {
        let mut clone = g.speculative_clone();
        let mut verified = Vec::with_capacity(blows.len());
        let mut kills = 0u32;
        let mut dropped = 0u32;
        for blow in blows {
            let Some(unit) = clone.units.get(&blow.unit) else {
                dropped += 1;
                continue;
            };
            if unit.pos != blow.from {
                let walked = clone
                    .apply(
                        pid,
                        &Action::MoveTo {
                            unit: blow.unit,
                            to: blow.from,
                        },
                    )
                    .is_ok()
                    && clone
                        .units
                        .get(&blow.unit)
                        .is_some_and(|unit| unit.pos == blow.from);
                if !walked {
                    dropped += 1;
                    continue;
                }
            }
            let action = if blow.ranged {
                Action::Ranged {
                    unit: blow.unit,
                    target: blow.target,
                }
            } else {
                Action::Attack {
                    unit: blow.unit,
                    target: blow.target,
                }
            };
            let (result, applied) =
                Self::tactical_attack_result_in(&mut clone, pid, blow.unit, &action, plan);
            match applied {
                AppliedAttack::Applied if result.eliminates_enemy_unit || result.value >= 0.0 => {
                    if result.eliminates_enemy_unit {
                        kills += 1;
                    }
                    verified.push(blow.clone());
                }
                _ => {
                    dropped += 1;
                }
            }
        }
        if self.doomed_blow_veto_2 {
            loop {
                let (rejected, surviving_kills) =
                    self.rejected_strikers_in_sequence(g, pid, plan, &verified);
                if rejected.is_empty() {
                    kills = surviving_kills;
                    break;
                }
                let before = verified.len();
                verified.retain(|blow| !rejected.contains(&blow.unit));
                dropped += (before - verified.len()) as u32;
            }
        }
        (verified, kills, dropped)
    }

    /// Replay only retained blows. Removing a rejected rescuer may expose
    /// an earlier striker, so the caller repeats until the sequence is
    /// stable. Independent safe shots remain available throughout.
    fn rejected_strikers_in_sequence(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        blows: &[Blow],
    ) -> (BTreeSet<u32>, u32) {
        let mut rejected = BTreeSet::new();
        let mut kills = 0;
        if blows.is_empty() {
            return (rejected, kills);
        }
        let mut after = g.speculative_clone();
        for blow in blows {
            let Some(unit) = after.units.get(&blow.unit) else {
                rejected.insert(blow.unit);
                continue;
            };
            if unit.pos != blow.from
                && (after
                    .apply(
                        pid,
                        &Action::MoveTo {
                            unit: blow.unit,
                            to: blow.from,
                        },
                    )
                    .is_err()
                    || after
                        .units
                        .get(&blow.unit)
                        .is_none_or(|unit| unit.pos != blow.from))
            {
                rejected.insert(blow.unit);
                continue;
            }
            let action = if blow.ranged {
                Action::Ranged {
                    unit: blow.unit,
                    target: blow.target,
                }
            } else {
                Action::Attack {
                    unit: blow.unit,
                    target: blow.target,
                }
            };
            let health_floor = melee_health_floor(&after, pid, &action);
            let (result, applied) =
                Self::tactical_attack_result_in(&mut after, pid, blow.unit, &action, plan);
            if let Some((uid, hp)) = health_floor {
                if hp <= 0 {
                    rejected.insert(uid);
                } else if let Some(unit) = after.units.get_mut(&uid) {
                    unit.hp = unit.hp.min(hp);
                }
            }
            if matches!(applied, AppliedAttack::Applied)
                && (result.eliminates_enemy_unit || result.value >= 0.0)
            {
                kills += u32::from(result.eliminates_enemy_unit);
            } else {
                rejected.insert(blow.unit);
            }
        }
        let mut field = self.danger_field_speculative(&after, pid, self.strike_reach);
        for blow in blows {
            let survives = after.units.get(&blow.unit).is_some_and(|unit| {
                let incoming = field.upper_danger_without(unit.pos, unit.id, unit.hp, &[]);
                incoming < f64::from(unit.hp)
                    && (g.units[&blow.unit].hp >= WOUNDED_STRIKER_HP || incoming <= NO_DANGER)
            });
            // `defenders-hold-the-walls`: see `holds_the_walls`.
            if !survives && !self.holds_the_walls(g, pid, blow.unit) {
                rejected.insert(blow.unit);
            }
        }
        (rejected, kills)
    }

    /// Land the verified blows on the real board, in order, each mover
    /// walking first. Units that struck are the plan's for the turn.
    fn apply_blows(&mut self, g: &mut Game, pid: usize, blows: &[Blow]) -> bool {
        let mut struck = false;
        for blow in blows {
            let Some(unit) = g.units.get(&blow.unit) else {
                continue;
            };
            let from = unit.pos;
            // The battle plan can reserve a ship before its own turn sees
            // the fog. Let the appointed Religion scout sail here as well,
            // but leave a finishing blow or a coordinated volley intact.
            if !blow.finishes
                && g.rules.units[unit.kind].domain.as_deref() == Some("sea")
                && g.units.get(&blow.defender).is_some_and(|enemy| {
                    Some(enemy.owner) == g.barb_pid
                        && blow.expected * g.combat_roll_max() < f64::from(enemy.hp)
                })
                && blows.iter().filter(|b| b.target == blow.target).count() == 1
                && self.charting_ship_sails_past_the_skirmish(g, pid, blow.unit)
            {
                self.battle_planner_ordered.insert(blow.unit);
                continue;
            }
            if from != blow.from
                && (!self.base.path_walk_to(g, pid, blow.unit, blow.from)
                    || g.units
                        .get(&blow.unit)
                        .is_none_or(|unit| unit.pos != blow.from))
            {
                self.census.battle_plan_dropped_blows += 1;
                continue;
            }
            let action = if blow.ranged {
                Action::Ranged {
                    unit: blow.unit,
                    target: blow.target,
                }
            } else {
                Action::Attack {
                    unit: blow.unit,
                    target: blow.target,
                }
            };
            if g.apply(pid, &action).is_ok() {
                struck = true;
                self.battle_planner_ordered.insert(blow.unit);
            } else {
                self.census.battle_plan_dropped_blows += 1;
            }
        }
        if struck {
            self.force_groups_dirty = true;
        }
        struck
    }

    /// One "Military/Decision" line per planned kill.
    fn journal_kill_plan(&self, g: &Game, blows: &[Blow]) {
        if !self.journal().wants(crate::reasoning::Level::Decision) {
            return;
        }
        let mut seen: BTreeSet<u32> = BTreeSet::new();
        for blow in blows.iter().filter(|blow| blow.finishes) {
            if !seen.insert(blow.defender) {
                continue;
            }
            let on_target: Vec<&Blow> = blows
                .iter()
                .filter(|other| other.defender == blow.defender)
                .collect();
            let expected: f64 = on_target.iter().map(|other| other.expected).sum();
            let ranged = on_target.iter().filter(|other| other.ranged).count();
            let (kind, hp) = g
                .units
                .get(&blow.defender)
                .map(|unit| (unit.kind.to_string(), unit.hp))
                .unwrap_or_else(|| ("unit".to_string(), 0));
            think!(self.journal(), Military, Decision,
                "Battle plan: {} blow(s) finish the {kind} at {:?}", on_target.len(), blow.target;
                "expected {expected:.0} damage on {hp} hp (kill margin {KILL_MARGIN:.2}); \
                 {ranged} ranged first, {} melee last", on_target.len() - ranged);
        }
    }

    /// The fresh friend a wounded unit should trade places with, if any:
    /// adjacent, ours, melee-capable, healthier by `RELIEF_HP_MARGIN`,
    /// further from the nearest hostile than the wounded unit, and standing
    /// where the wounded unit would be less exposed.
    fn rotation_relief(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        field: &mut DangerField,
        here: f64,
    ) -> Option<u32> {
        let unit = g.units.get(&uid)?;
        let hostile_distance = |pos: Pos| {
            g.units
                .values()
                .filter(|other| {
                    other.owner != pid
                        && g.is_at_war(pid, other.owner)
                        && g.rules.units[other.kind].class == "military"
                        && g.unit_visible_to(other.id, pid)
                })
                .map(|other| g.wdist(pos, other.pos))
                .min()
        };
        let ours = hostile_distance(unit.pos)?;
        let mut best: Option<(i32, u32)> = None;
        for pos in g.nbrs(unit.pos) {
            for other_id in g.unit_ids_at(pos) {
                let Some(other) = g.units.get(other_id) else {
                    continue;
                };
                let spec = &g.rules.units[other.kind];
                if other.owner != pid
                    || other.id == uid
                    || other.linked_to.is_some()
                    || other.moves_left <= 0.0
                    || spec.class != "military"
                    || !spec.is_melee_capable()
                    || other.hp < unit.hp + RELIEF_HP_MARGIN
                    || self.battle_planner_ordered.contains(other_id)
                    || self.battle_planner_recovering.contains(other_id)
                {
                    continue;
                }
                if hostile_distance(other.pos).unwrap_or(i32::MAX) <= ours {
                    continue;
                }
                if field.danger(other.pos, uid) >= here - NO_DANGER {
                    continue;
                }
                if best.is_none_or(|(hp, id)| other.hp > hp || (other.hp == hp && other.id < id)) {
                    best = Some((other.hp, other.id));
                }
            }
        }
        best.map(|(_, id)| id)
    }

    /// Denying a suicidal attack need not deny a healthy siege reinforcement
    /// its approach. Take only one legal, strictly closer step with no reply
    /// damage predicted by the same field that vetoed the attack. The caller
    /// ends the unit's turn afterwards, so this cannot reopen that attack.
    fn advance_vetoed_siege_unit(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        field: &mut DangerField,
    ) -> bool {
        if !self.siege_train_on() {
            return false;
        }
        let unit = &g.units[&uid];
        if unit.hp < RETURN_HP || g.is_embarked(unit) {
            return false;
        }
        let Some(target) = self.force_groups.iter().find_map(|group| {
            (group.domain == super::ForceDomain::Land
                && group.units.contains(&uid)
                && matches!(
                    group.posture,
                    ForcePosture::Muster | ForcePosture::Advance | ForcePosture::Engage
                ))
            .then_some(group.objective)
            .filter(|pos| {
                g.city_at(*pos)
                    .is_some_and(|cid| g.is_at_war(pid, g.cities[&cid].owner))
            })
        }) else {
            return false;
        };
        let distance = g.wdist(unit.pos, target);
        if distance <= super::siege_train::STAGING_FAR {
            return false;
        }
        let next = g
            .nbrs(unit.pos)
            .into_iter()
            .filter(|pos| g.wdist(*pos, target) < distance && g.can_move(uid, *pos))
            .filter(|pos| {
                !g.unit_ids_at(*pos)
                    .iter()
                    .any(|other| g.is_at_war(pid, g.units[other].owner))
            })
            .filter(|pos| field.danger(*pos, uid) <= NO_DANGER)
            .min_by_key(|pos| (g.wdist(*pos, target), *pos));
        next.is_some_and(|pos| self.base.tactical_apply_move(g, pid, uid, pos))
    }

    /// A free scout must not spend every turn beside a contact merely because
    /// attacking it is fatal. Leave for reachable dry ground with no predicted
    /// reply damage; the caller still ends the turn and owns the attack veto.
    fn escape_vetoed_recon(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        field: &mut DangerField,
    ) -> bool {
        if !self.distance_scout_available(g, pid, uid) {
            return false;
        }
        let from = g.units[&uid].pos;
        if g.is_embarked(&g.units[&uid]) {
            return false;
        }
        let in_danger = field.danger(from, uid) > NO_DANGER;
        if !in_danger && !self.plays_planning_rules() {
            return false;
        }
        let destination = if in_danger {
            g.reachable(uid)
                .into_iter()
                .filter(|pos| {
                    *pos != from && g.map.get(*pos).is_some_and(|tile| !g.rules.is_water(tile))
                })
                .filter(|pos| {
                    !g.unit_ids_at(*pos)
                        .iter()
                        .any(|other| g.is_at_war(pid, g.units[other].owner))
                })
                .filter(|pos| field.danger(*pos, uid) <= NO_DANGER)
                .min_by_key(|pos| (g.wdist(from, *pos), *pos))
        } else {
            // Live Game 6 (`rhai5-ffa-20261227T182221Z`, seat 0, T67-T152): a
            // 3-move Scout standing at 0 danger 3 tiles from a slower or
            // fortified hostile still has a vetoed suicide strike in reach,
            // freezing it in place for 85+ turns if we refuse to step away.
            // Step strictly farther from every visible war hostile onto safe
            // dry ground so the Scout exits strike range and resumes exploring.
            let vis = g.player_vision_frame(pid);
            let hostiles: Vec<Pos> = g
                .units
                .values()
                .filter(|other| {
                    other.owner != pid
                        && g.is_at_war(pid, other.owner)
                        && g.sees(&vis, other.pos)
                        && g.unit_visible_to(other.id, pid)
                })
                .map(|other| other.pos)
                .collect();
            let hostile_cities: Vec<Pos> = g
                .cities
                .values()
                .filter(|city| {
                    city.owner != pid && g.is_at_war(pid, city.owner) && g.sees(&vis, city.pos)
                })
                .map(|city| city.pos)
                .collect();
            let min_hostile_dist = |pos: Pos| {
                hostiles
                    .iter()
                    .chain(hostile_cities.iter())
                    .map(|threat| g.wdist(pos, *threat))
                    .min()
            };
            let Some(here_dist) = min_hostile_dist(from) else {
                return false;
            };
            g.reachable(uid)
                .into_iter()
                .filter(|pos| {
                    *pos != from && g.map.get(*pos).is_some_and(|tile| !g.rules.is_water(tile))
                })
                .filter(|pos| {
                    !g.unit_ids_at(*pos)
                        .iter()
                        .any(|other| g.is_at_war(pid, g.units[other].owner))
                })
                .filter(|pos| field.danger(*pos, uid) <= NO_DANGER)
                .filter_map(|pos| {
                    let dist = min_hostile_dist(pos)?;
                    (dist > here_dist).then_some((dist, g.wdist(from, pos), pos))
                })
                .max_by(|a, b| {
                    a.0.cmp(&b.0)
                        .then_with(|| a.1.cmp(&b.1))
                        .then_with(|| b.2.cmp(&a.2))
                })
                .map(|(_, _, pos)| pos)
        };
        destination.is_some_and(|to| self.base.path_walk_to(g, pid, uid, to))
    }

    /// Recovery orders belong to the support formation, not just its carrier.
    /// The follower's later unit step must not undo the carrier's safe stand.
    fn claim_recovery_formation(&mut self, g: &Game, uid: u32) {
        self.battle_planner_ordered.insert(uid);
        if super::siege_train::linked_support_carrier(g, uid) {
            if let Some(peer) = g.units[&uid].linked_to {
                self.battle_planner_ordered.insert(peer);
            }
        }
    }

    /// Pull the wounded and the exposed out of reach and fortify them.
    /// Returns how many moved or swapped and whether one fired from cover.
    pub(super) fn rotate_wounded(
        &mut self,
        g: &mut Game,
        pid: usize,
        field: &mut DangerField,
        strikers: &BTreeSet<u32>,
        doomed: &BTreeSet<u32>,
    ) -> (u32, bool) {
        let heals = !g.is_arena() || g.tactics.heal;
        let mut ids = g.player_unit_ids(pid);
        ids.sort_unstable();
        let mut rotations = 0u32;
        let mut fired = false;
        for uid in ids {
            let Some(unit) = g.units.get(&uid).cloned() else {
                continue;
            };
            let spec = &g.rules.units[unit.kind];
            let shooter = spec.has_ranged_attack();
            if strikers.contains(&uid)
                || self.battle_planner_ordered.contains(&uid)
                || spec.class != "military"
                || spec.domain.as_deref() == Some("air")
                // Support carriers already advance with the siege train.
                // Their formation must not exempt them from recovery, while
                // civilian/religious escorts retain their separate controller.
                || (unit.linked_to.is_some()
                    && !super::siege_train::linked_support_carrier(g, uid))
                || unit.moves_left <= 0.0
                || !(spec.is_melee_capable() || spec.has_ranged_attack())
                || self.guard_is_reserved_for_civilian(uid)
                // `battle-planner-3`: a taker ready to capture now (or manually
                // reserved) holds its post unconditionally.
                || (self.battle_planner_3 && self.taker_ready_to_capture(g, pid, uid))
            {
                continue;
            }
            if g.city_at(unit.pos).is_some() || g.defending_district_at(unit.pos).is_some() {
                // A recovering garrison already reached safety. Keep its
                // reservation across live frames until RETURN_HP, otherwise
                // the per-unit ladder can undo the rotation with a sortie.
                // Other garrisons still need the proposed-strike veto.
                if doomed.contains(&uid) || (heals && self.battle_planner_recovering.contains(&uid))
                {
                    self.base.fortify_or_stop(g, pid, uid);
                    self.claim_recovery_formation(g, uid);
                }
                continue;
            }
            let here = field.rotation_danger(unit.pos, uid);
            // `falling-city-outranks-the-heal`: see `falling_city_calls`.
            let wounded = heals
                && (unit.hp < ROTATE_HP
                    || (self.battle_planner_recovering.contains(&uid)
                        && !self.falling_city_calls(g, pid, uid)));
            // `battle-planner-3`: a breached-city taker not yet able to take
            // this turn holds its post while healthy and out of lethal fire,
            // but rotates out rather than dying on its ring tile.
            if self.battle_planner_3
                && self.taker_held_for_capture(g, pid, uid)
                && !wounded
                && here < f64::from(unit.hp)
            {
                continue;
            }
            // A healthy member of an active Domination siege stays on its
            // post: the field charges every enemy blow to every unit at once,
            // and on King `civvis-20260930T221624Z` it rotated 89-hp archers
            // off an unwalled Stockholm for 27 turns while the train read
            // "damage ready". Only the wounded come out — or, under
            // `shared-danger`, a member whose upper-roll shared reply would
            // remove it next turn.
            // A healthy member of a siege still in Stage is the train's to
            // move as well: its Stage step holds a gun back on the gun's own
            // risk limit (so under `shared-danger`, only guns bypass rotation
            // in Stage, keeping melee and shooters protected from barbarians
            // and sallies before Invest).
            let siege_holds = self.active_siege_member(g, pid, uid)
                || (self.staging_siege_member(g, pid, uid) && (!self.shared_danger || spec.siege));
            let lethal_shared =
                self.shared_danger && upper_roll_damage(g, here) >= f64::from(unit.hp);
            if !wounded && !lethal_shared && siege_holds {
                continue;
            }
            // `defenders-hold-the-walls`: so does a threatened city's healthy
            // defender. See `advanced/defenders_hold_the_walls.rs`.
            if !wounded && self.holds_the_walls(g, pid, uid) {
                continue;
            }
            // A healthy explorer is not a garrison either. The same summed
            // field read 88-138 danger around full-health Skirmishers on King
            // `civvis-20261001T050754Z` and "rotated them out to heal" at 100
            // hp every turn from t90 to t130, so the two explorers paced the
            // home cities while Germany, the culture winner, went uncharted
            // until t147. Its own route (`explorer_turn`) steers around
            // known threats; only the wounded come out. A vetoed attacker
            // keeps the doomed path below, which has its own recon escape.
            if !wounded && !doomed.contains(&uid) && self.distance_scout_available(g, pid, uid) {
                continue;
            }
            // Where nothing heals, a unit is pulled out only when it would
            // otherwise be removed: without a recovery to remember, a margin
            // would walk it out of reach one turn and back into it the next.
            let margin = if heals { ROTATE_DANGER_MARGIN } else { 0 };
            let exposed = here > f64::from(unit.hp - margin);
            // `doomed-blow-veto`: a unit with no blow it would survive that is
            // neither wounded nor exposed may take a safe siege approach
            // step before fortifying — the ladder's attack stays denied;
            // one that is also exposed rotates like any other.
            if doomed.contains(&uid) && !(wounded || exposed) {
                let advanced = self.advance_vetoed_siege_unit(g, pid, uid, field);
                let escaped = !advanced && self.escape_vetoed_recon(g, pid, uid, field);
                let pillaged = !advanced
                    && !escaped
                    && here <= NO_DANGER
                    && g.units
                        .get(&uid)
                        .is_some_and(|current| g.can_unit_pillage(pid, current))
                    && g.apply(pid, &Action::Pillage { unit: uid }).is_ok();
                self.base.fortify_or_stop(g, pid, uid);
                self.claim_recovery_formation(g, uid);
                if let Some(now) = g.units.get(&uid) {
                    if advanced {
                        think!(self.journal(), Military, Decision,
                            "Battle plan: the {} advances from {:?} to {:?} toward its siege", now.kind, unit.pos, now.pos;
                            "every attack was vetoed; this approach step has no predicted reply damage, and the unit's turn ends here");
                    } else if escaped {
                        think!(self.journal(), Military, Decision,
                            "Battle plan: the {} escapes from {:?} to {:?}", now.kind, unit.pos, now.pos;
                            "every attack was vetoed; this recon move has no predicted reply damage, and the unit's turn ends here");
                    } else if pillaged {
                        think!(self.journal(), Military, Decision,
                            "Battle plan: the {} at {:?} pillages while holding", now.kind, now.pos;
                            "{} hp, no predicted incoming damage; every attack was vetoed, so it raids the tile before fortifying",
                            now.hp);
                    } else {
                        think!(self.journal(), Military, Decision,
                        "Battle plan: the {} at {:?} holds rather than strike", now.kind, now.pos;
                        "{} hp, danger {here:.0} where it stands; every blow it has would leave it dead next turn",
                        now.hp);
                    }
                }
                continue;
            }
            if !(wounded || exposed) {
                continue;
            }
            // `duel-capital-ring-holds-the-one-blow`: nor, in a duel at war,
            // a healthy soldier beside our original capital. See
            // `advanced/duel_capital_ring_holds_the_one_blow.rs`.
            if !wounded && self.duel_ring_holds(g, pid, uid, here) {
                continue;
            }
            // `wounded-ship-sails-on`: neutral water heals a ship nothing, so
            // one with no friendly water in reach would wait here forever.
            // See `advanced/wounded_ship_sails_on.rs`.
            if wounded && here <= NO_DANGER && self.wounded_ship_sails_on(g, pid, uid) {
                self.battle_planner_recovering.remove(&uid);
                *g.players[pid]
                    .counters
                    .entry("wounded_ships_sailed_on".to_string())
                    .or_insert(0) += 1;
                think!(self.journal(), Military, Decision,
                    "Battle plan: the {} at {:?} sails on", unit.kind, unit.pos;
                    "wounded-ship-sails-on: {} hp, no danger here, and no water in reach heals a \
                     ship, so it charts rather than wait for health that cannot come",
                    unit.hp);
                continue;
            }
            let healing_pillage = wounded
                && here <= NO_DANGER
                && g.pillageable_at(pid, unit.pos)
                && g.map
                    .get(unit.pos)
                    .and_then(|tile| tile.improvement.as_ref())
                    .and_then(|improvement| g.rules.improvements.get(improvement))
                    .is_some_and(|improvement| {
                        improvement.plunder_type.as_deref() == Some("heal")
                            && improvement.plunder_amount > 0.0
                    });
            if healing_pillage && g.apply(pid, &Action::Pillage { unit: uid }).is_ok() {
                self.base.fortify_or_stop(g, pid, uid);
                self.claim_recovery_formation(g, uid);
                self.battle_planner_recovering.insert(uid);
                if let Some(now) = g.units.get(&uid) {
                    think!(self.journal(), Military, Decision,
                        "Battle plan: the {} at {:?} pillages to recover", now.kind, now.pos;
                        "{} hp becomes {} hp on a legal healing improvement with no predicted incoming damage",
                        unit.hp, now.hp);
                }
                continue;
            }
            let mut tiles = vec![unit.pos];
            tiles.extend(g.reachable(uid));
            let mut safe: Vec<(i32, i32, Pos)> = tiles
                .into_iter()
                .filter(|tile| field.danger(*tile, uid) <= NO_DANGER)
                .map(|tile| {
                    (
                        -g.unit_heal_rate_at(uid, tile),
                        g.wdist(unit.pos, tile),
                        tile,
                    )
                })
                .collect();
            safe.sort_unstable();
            let relief = self.rotation_relief(g, pid, uid, field, here);
            let mut moved = false;
            let mut fell_back = false;
            if let Some(relief) = relief {
                moved = g
                    .apply(
                        pid,
                        &Action::Swap {
                            unit: uid,
                            other: relief,
                        },
                    )
                    .is_ok();
            }
            // `wounded-walks-home-to-heal`: a slow heal in reach loses to a
            // walk home. Embarked land units and combat ships on zero-heal
            // water also step toward healing shore or friendly water rather
            // than freezing forever at 0 HP/turn. See
            // `advanced/wounded_walks_home_to_heal.rs`.
            let home = if !moved && wounded {
                self.wounded_walks_home(g, pid, uid, &safe)
                    .or_else(|| self.wounded_leaves_zero_heal_water(g, pid, uid, &safe))
            } else {
                None
            };
            if let Some(home) = home {
                if self.base.path_walk_to(g, pid, uid, home.stand) {
                    rotations += 1;
                    *g.players[pid]
                        .counters
                        .entry("wounded_walked_home".to_string())
                        .or_insert(0) += 1;
                    self.base.fortify_or_stop(g, pid, uid);
                    self.claim_recovery_formation(g, uid);
                    if heals {
                        self.battle_planner_recovering.insert(uid);
                    }
                    if let Some(now) = g.units.get(&uid) {
                        think!(self.journal(), Military, Decision,
                            "Battle plan: the {} at {:?} walks home to heal", now.kind, now.pos;
                            "wounded-walks-home-to-heal: {} hp heals {} a turn in reach; the site at {:?} heals {} and is {} turn(s) away",
                            now.hp, home.here_rate, home.city, home.home_rate, home.walk_turns);
                    }
                    continue;
                }
            }
            if !moved
                && wounded
                && here <= NO_DANGER
                && self.wounded_embarked_recon_sails_on(g, uid, &safe)
            {
                self.battle_planner_recovering.remove(&uid);
                think!(self.journal(), Military, Decision,
                    "Battle plan: the embarked {} at {:?} sails on", unit.kind, unit.pos;
                    "zero-heal water escape: {} hp, no danger here, and no explored land in reach heals an embarked recon unit",
                    unit.hp);
                continue;
            }
            if !moved && safe.is_empty() && heals && unit.hp < RETURN_HP {
                let heal_amount = g
                    .pillageable_at(pid, unit.pos)
                    .then(|| {
                        g.map
                            .get(unit.pos)
                            .and_then(|tile| tile.improvement.as_ref())
                            .and_then(|improvement| g.rules.improvements.get(improvement))
                            .filter(|improvement| {
                                improvement.plunder_type.as_deref() == Some("heal")
                                    && improvement.plunder_amount > 0.0
                            })
                            .map(|improvement| improvement.plunder_amount.round() as i32)
                    })
                    .flatten();
                if let Some(amount) = heal_amount {
                    let healed_hp = (unit.hp + amount).min(100);
                    if here <= f64::from(healed_hp - margin).max(0.0)
                        && g.apply(pid, &Action::Pillage { unit: uid }).is_ok()
                    {
                        self.base.fortify_or_stop(g, pid, uid);
                        self.claim_recovery_formation(g, uid);
                        if g.units.get(&uid).is_some_and(|now| now.hp < RETURN_HP) {
                            self.battle_planner_recovering.insert(uid);
                        }
                        if let Some(now) = g.units.get(&uid) {
                            think!(self.journal(), Military, Decision,
                                "Battle plan: the {} at {:?} pillages under fire to survive", now.kind, now.pos;
                                "no safe escape tile in reach; {} hp becomes {} hp against {here:.0} predicted incoming damage",
                                unit.hp, now.hp);
                        }
                        continue;
                    }
                }
            }
            if !moved {
                let stand = match safe.first() {
                    Some(&(_, _, best))
                        if best != unit.pos
                            && self.battle_planner_3
                            && self.free_shot_is_taken
                            && shooter =>
                    {
                        self.retreat_with_line_of_fire(g, pid, uid, &safe)
                            .or(Some(best))
                    }
                    Some(&(_, _, best)) => Some(best),
                    // `safest-stand`: no tile out of reach — the least
                    // dangerous one, or nothing.
                    None if self.safest_stand => {
                        self.least_danger_stand(g, uid, field, here, wounded)
                    }
                    None => None,
                };
                let Some(best) = stand else {
                    continue;
                };
                fell_back = safe.is_empty();
                if best != unit.pos {
                    if !self.base.path_walk_to(g, pid, uid, best) {
                        continue;
                    }
                    moved = true;
                }
            }
            if moved {
                rotations += 1;
            }
            if fell_back {
                self.census.battle_plan_fallbacks += 1;
            }
            // The withdrawal chose the safest healing tile first. If the
            // shooter got there with movement left, a shot need not delay
            // recovery. Refresh the reply after a hit before the next unit
            // chooses where to stand.
            if self.battle_planner_3
                && moved
                && self.free_shot_is_taken
                && shooter
                && self.fire_after_rotation(g, pid, uid, fell_back)
            {
                fired = true;
                *field = self.danger_field(g, pid, self.strike_reach);
                if self.shared_danger {
                    field.share(g);
                }
            } else {
                self.base.fortify_or_stop(g, pid, uid);
            }
            self.claim_recovery_formation(g, uid);
            if heals {
                self.battle_planner_recovering.insert(uid);
            }
            if let Some(now) = g.units.get(&uid) {
                think!(self.journal(), Military, Decision,
                    "Battle plan: the {} at {:?} {} to heal", now.kind, now.pos,
                    match (fell_back, moved) {
                        (false, true) => "rotates out",
                        (false, false) => "holds position",
                        (true, true) => "falls back to the least danger",
                        (true, false) => "holds under fire",
                    };
                    "{} hp, danger {here:.0} where it stood, {} where it stands{}",
                    now.hp, field.danger(now.pos, uid),
                    if fell_back { "; no tile in reach is out of reach" } else { "" });
            }
        }
        (rotations, fired)
    }

    /// `safest-stand`: the least dangerous tile a unit with no zero-danger
    /// tile can stand on — the field's reading first, then the heal
    /// preference, then the distance — or `None` when even that tile would
    /// remove the unit (the ladder keeps it for a last blow) or, for a unit
    /// that is exposed but not wounded, when the step does not cut the danger
    /// by `ROTATE_DANGER_MARGIN` (a healthy unit's line is worth more than a
    /// few points off the field).
    fn least_danger_stand(
        &self,
        g: &Game,
        uid: u32,
        field: &mut DangerField,
        here: f64,
        wounded: bool,
    ) -> Option<Pos> {
        let unit = g.units.get(&uid)?;
        let mut tiles = vec![unit.pos];
        tiles.extend(g.reachable(uid));
        let mut ranked: Vec<(i64, i32, i32, Pos)> = tiles
            .into_iter()
            .map(|tile| {
                (
                    (field.danger(tile, uid) * 100.0).round() as i64,
                    -g.unit_heal_rate_at(uid, tile),
                    g.wdist(unit.pos, tile),
                    tile,
                )
            })
            .collect();
        ranked.sort_unstable();
        let &(least, _, _, best) = ranked.first()?;
        let least = least as f64 / 100.0;
        if least >= f64::from(unit.hp) {
            return None;
        }
        if !wounded && here - least < f64::from(ROTATE_DANGER_MARGIN) {
            return None;
        }
        Some(best)
    }
}

/// `battle-planner-2`: the kind of slot a role stands in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum SlotRole {
    Front,
    Shooter,
    Siege,
    Support,
}

/// `battle-planner-2`: one tile the plan wants held, and how deep it is —
/// its distance to the nearest contact, or to the target on an approach.
/// The front is ordered on the depth.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Slot {
    pub role: SlotRole,
    pub tile: Pos,
    pub depth: i32,
}

/// `battle-planner-2`: one unit sent to one tile. `role` is `None` for a
/// heal slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Placement {
    pub unit: u32,
    pub tile: Pos,
    pub role: Option<SlotRole>,
    pub depth: i32,
}

/// `battle-planner-2`: a force's positions plan before anything moves.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct PositionPlan {
    pub group: u32,
    pub target: Pos,
    pub contacts: usize,
    pub slots: Vec<Slot>,
    /// Front to rear: heal slots first (they vacate the line), then by
    /// depth, role and unit.
    pub placements: Vec<Placement>,
    /// On the approach: the nearest distance to the target a unit may end
    /// the turn at, and the pace it came from.
    pub pace_floor: Option<(i32, i32)>,
}

/// One visible hostile that can fight, within the contact band.
#[derive(Clone, Copy, Debug)]
struct Contact {
    pos: Pos,
    hp: i32,
    uid: u32,
}

/// The minimum-cost assignment of rows to columns, rows ≤ columns: the
/// Hungarian method with potentials, O(rows² · columns). Every row gets a
/// column; a pairing at `UNASSIGNABLE` is one the caller drops. Ties fall to
/// the input order, so the plan is a function of the board alone.
fn assign_min_cost(cost: &[Vec<f64>]) -> Vec<usize> {
    let rows = cost.len();
    if rows == 0 {
        return Vec::new();
    }
    let cols = cost[0].len();
    debug_assert!(rows <= cols);
    let mut u = vec![0.0f64; rows + 1];
    let mut v = vec![0.0f64; cols + 1];
    let mut matched = vec![0usize; cols + 1];
    let mut way = vec![0usize; cols + 1];
    for row in 1..=rows {
        matched[0] = row;
        let mut j0 = 0usize;
        let mut minv = vec![f64::INFINITY; cols + 1];
        let mut used = vec![false; cols + 1];
        loop {
            used[j0] = true;
            let i0 = matched[j0];
            let mut delta = f64::INFINITY;
            let mut j1 = 0usize;
            for j in 1..=cols {
                if used[j] {
                    continue;
                }
                let current = cost[i0 - 1][j - 1] - u[i0] - v[j];
                if current < minv[j] {
                    minv[j] = current;
                    way[j] = j0;
                }
                if minv[j] < delta {
                    delta = minv[j];
                    j1 = j;
                }
            }
            for j in 0..=cols {
                if used[j] {
                    u[matched[j]] += delta;
                    v[j] -= delta;
                } else {
                    minv[j] -= delta;
                }
            }
            j0 = j1;
            if matched[j0] == 0 {
                break;
            }
        }
        loop {
            let j1 = way[j0];
            matched[j0] = matched[j1];
            j0 = j1;
            if j0 == 0 {
                break;
            }
        }
    }
    let mut out = vec![0usize; rows];
    for j in 1..=cols {
        if matched[j] != 0 {
            out[matched[j] - 1] = j - 1;
        }
    }
    out
}

impl AdvancedAi {
    /// Any version of the battle planner. The seam reads this; the
    /// positions plan itself reads `positions_plan_on`.
    pub(super) fn battle_planner_on(&self) -> bool {
        self.battle_planner || self.battle_planner_2 || self.battle_planner_3
    }

    /// Versions two and three lay out the positions plan.
    pub(super) fn positions_plan_on(&self) -> bool {
        self.battle_planner_2 || self.battle_planner_3
    }

    /// The slot a role stands in. `None` is a role the plan does not place.
    fn slot_role(g: &Game, uid: u32, city_objective: bool) -> Option<SlotRole> {
        match Self::force_role(g, uid) {
            ForceRole::Vanguard | ForceRole::Mobile => Some(SlotRole::Front),
            ForceRole::Ranged => Some(SlotRole::Shooter),
            ForceRole::Siege if city_objective => Some(SlotRole::Siege),
            ForceRole::Siege => Some(SlotRole::Shooter),
            ForceRole::Support => Some(SlotRole::Support),
            ForceRole::Recon | ForceRole::AirStrike => None,
        }
    }

    /// The members of a force the positions plan may place: not already
    /// ordered or recovering, a field unit with movement left, not a garrison,
    /// not a bound guard, not a scout — and not a unit with a blow to offer.
    /// `armed` is the kill plan's set: every unit that had a legal blow on a
    /// hostile unit this turn, spent or declined; a unit with an enemy city
    /// inside its attack reach joins it here. Both are the ladder's, which
    /// prices the blow on its own clone as it always has and moves the unit
    /// as before when it declines. Measured before this rule: placing the
    /// declined shooters read −129 ± 30 a seed on four archers and two
    /// warriors, less material destroyed, not more lost — the shots the
    /// ladder would have taken. The `MAX_PLANNED_UNITS` nearest the target,
    /// ascending by id.
    fn planned_members(
        &self,
        g: &Game,
        pid: usize,
        group: &ForceGroup,
        target: Pos,
        armed: &BTreeSet<u32>,
    ) -> Vec<u32> {
        let enemy_cities: Vec<Pos> = g
            .cities
            .values()
            .filter(|city| city.owner != pid && g.is_at_war(pid, city.owner))
            .map(|city| city.pos)
            .collect();
        let city_in_reach = |uid: u32| -> bool {
            let unit = &g.units[&uid];
            let spec = &g.rules.units[unit.kind];
            if enemy_cities.is_empty()
                || unit.attacks_left <= 0
                || !(spec.is_melee_capable() || spec.has_ranged_attack())
            {
                return false;
            }
            let range = if spec.has_ranged_attack() {
                g.unit_attack_range(uid).max(1)
            } else {
                1
            };
            let mut stands = vec![unit.pos];
            stands.extend(g.reachable(uid));
            enemy_cities
                .iter()
                .any(|city| stands.iter().any(|stand| g.wdist(*stand, *city) <= range))
        };
        let mut members: Vec<u32> = group
            .units
            .iter()
            .copied()
            .filter(|uid| {
                let Some(unit) = g.units.get(uid) else {
                    return false;
                };
                let spec = &g.rules.units[unit.kind];
                unit.owner == pid
                    && !self.battle_planner_ordered.contains(uid)
                    && !self.battle_planner_recovering.contains(uid)
                    && !armed.contains(uid)
                    // `defend-force-holds-the-city-2`: a soldier this turn's
                    // posts may take is not the positions plan's. `false`
                    // with the version off.
                    && !self.defend_hold_member_v2(*uid)
                    && matches!(spec.class.as_str(), "military" | "support")
                    && spec.domain.as_deref() != Some("air")
                    && unit.linked_to.is_none()
                    && unit.moves_left > 0.0
                    && !g.is_embarked(unit)
                    && g.city_at(unit.pos).is_none()
                    && g.defending_district_at(unit.pos).is_none()
                    && !self.guard_is_reserved_for_civilian(*uid)
                    && !matches!(
                        Self::force_role(g, *uid),
                        ForceRole::Recon | ForceRole::AirStrike
                    )
                    && !city_in_reach(*uid)
                    // `battle-planner-3`: a taker held for capture is not placed.
                    && !(self.battle_planner_3 && self.taker_held_for_capture(g, pid, *uid))
            })
            .collect();
        members.sort_by_key_shared(|uid| (g.wdist(g.units[uid].pos, target), *uid));
        members.truncate(MAX_PLANNED_UNITS);
        members.sort_unstable();
        members
    }

    /// Every visible hostile that can fight within `band` of a member, most
    /// finishable first.
    fn contacts(g: &Game, pid: usize, members: &[u32], band: i32) -> Vec<Contact> {
        let mut contacts: Vec<Contact> = g
            .units
            .values()
            .filter(|other| {
                let spec = &g.rules.units[other.kind];
                other.owner != pid
                    && g.is_at_war(pid, other.owner)
                    && spec.class == "military"
                    && (spec.is_melee_capable() || spec.has_ranged_attack())
                    && g.unit_visible_to(other.id, pid)
                    && members
                        .iter()
                        .any(|uid| g.wdist(g.units[uid].pos, other.pos) <= band)
            })
            .map(|other| Contact {
                pos: other.pos,
                hp: other.hp,
                uid: other.id,
            })
            .collect();
        contacts.sort_by_key_shared(|contact| (contact.hp, contact.uid));
        contacts
    }

    /// Whether a walled city's outer defense HP is dropping toward 0 (breach
    /// imminent) — or has just been breached when `defend-force-holds-the-city-2`
    /// is off — so a melee capture is threatened on the next turn. When
    /// `defend-force-holds-the-city-2` is on, broken-wall cities (`wall_hp == 0`)
    /// stay owned by that hold system instead.
    pub(super) fn wall_breach_imminent(&self, g: &Game, city: &crate::game::City) -> bool {
        let max_wall_hp = g.city_max_wall_hp(city).max(city.wall_hp);
        if max_wall_hp <= 0 {
            return false;
        }
        if city.wall_hp <= 0 {
            return !self.defend_force_holds_the_city_2;
        }
        let wall_thin = city.wall_hp <= WALL_BREACH_IMMINENT_HP
            || city.wall_hp.saturating_mul(WALL_BREACH_IMMINENT_RATIO_DEN) <= max_wall_hp;
        (city.wall_hp <= 25 && city.hp <= 170) || (wall_thin && city.hp <= 150)
    }

    /// Friendly walled city a land force should anchor around when
    /// `defensive_formation_anchor` is `None` (arena sieges like `the_storming`
    /// and `the_relief`, or game forces defending a threatened walled city
    /// while outnumbered). Keeps outnumbered garrisons from marching out in
    /// front of friendly walls to lay `Front` slots at `depth == 1` of the
    /// besiegers.
    fn walled_city_defense_anchor(&self, g: &Game, pid: usize, group: &ForceGroup) -> Option<Pos> {
        if group.domain != super::ForceDomain::Land {
            return None;
        }
        if g.city_at(group.objective).is_some_and(|cid| {
            let city = &g.cities[&cid];
            city.owner != pid && g.is_at_war(pid, city.owner)
        }) {
            return None;
        }
        if self.objective_board
            && self.objective_board_state.forces.iter().any(|task| {
                task.id == group.id
                    && matches!(
                        task.objective_key,
                        super::objective_board::ObjectiveKey::Siege(_)
                    )
            })
        {
            return None;
        }
        if group.local_strength_ratio >= WALL_DEFENSE_RATIO_CEILING {
            return None;
        }
        g.cities
            .values()
            .filter(|city| {
                let walled_for_anchor = city.wall_hp > 0
                    || (!self.defend_force_holds_the_city_2 && g.city_max_wall_hp(city) > 0);
                city.owner == pid
                    && walled_for_anchor
                    && g.wdist(group.anchor, city.pos) <= WALL_ANCHOR_FORCE_RADIUS
                    && g.units.values().any(|enemy| {
                        let spec = &g.rules.units[enemy.kind];
                        enemy.owner != pid
                            && Some(enemy.owner) != g.barb_pid
                            && enemy.hp > 0
                            && g.is_at_war(pid, enemy.owner)
                            && spec.class == "military"
                            && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                            && g.unit_visible_to(enemy.id, pid)
                            && g.wdist(enemy.pos, city.pos) <= WALL_BESIEGER_APPROACH_RADIUS
                    })
            })
            .min_by_key(|city| (city.wall_hp <= 0, g.wdist(group.anchor, city.pos), city.id))
            .map(|city| city.pos)
    }

    /// Lay out defensive slots anchored to a friendly walled city under siege:
    /// a shooter takes an empty City Center first (zero danger, full
    /// wall-supported fire), and remaining shooters, front units, and support
    /// hold the sheltered ring behind and beside the city rather than sallying
    /// onto open ground in front of the walls. When outer defense HP drops
    /// toward zero (breach imminent) and hostile melee capturers are within
    /// approach reach, shift one melee defender onto the best survivable enemy
    /// capture approach tile on ring 1 so besieging melee units cannot walk
    /// straight into the breached city on the next turn.
    #[allow(clippy::too_many_arguments)]
    fn walled_garrison_slots(
        &self,
        g: &Game,
        pid: usize,
        group: &ForceGroup,
        city_pos: Pos,
        pool: &BTreeSet<Pos>,
        by_role: &[Vec<u32>; 4],
        field: &mut DangerField,
        slots: &mut Vec<Slot>,
        taken: &mut BTreeSet<Pos>,
    ) {
        let on_post =
            |tile| g.wdist(tile, city_pos) <= super::defenders_hold_the_walls::WALL_DEFENDER_REACH;
        let mut besiegers: Vec<Pos> = Vec::new();
        let mut capturers: Vec<Pos> = Vec::new();
        for enemy in g.units.values() {
            let spec = &g.rules.units[enemy.kind];
            if enemy.owner != pid
                && Some(enemy.owner) != g.barb_pid
                && enemy.hp > 0
                && g.is_at_war(pid, enemy.owner)
                && spec.class == "military"
                && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                && g.unit_visible_to(enemy.id, pid)
                && g.wdist(enemy.pos, city_pos) <= WALL_BESIEGER_APPROACH_RADIUS
            {
                besiegers.push(enemy.pos);
                if spec.is_melee_capable()
                    && g.wdist(enemy.pos, city_pos) <= WALL_BREACH_CAPTURER_RADIUS
                {
                    capturers.push(enemy.pos);
                }
            }
        }
        let breach_imminent = g
            .city_at(city_pos)
            .is_some_and(|cid| self.wall_breach_imminent(g, &g.cities[&cid]));
        let threat_dist = |tile: Pos| -> i32 {
            besiegers
                .iter()
                .map(|pos| g.wdist(tile, *pos))
                .min()
                .unwrap_or_else(|| g.wdist(tile, group.objective))
        };
        let sum_besieger_dist = |tile: Pos| -> i32 {
            if besiegers.is_empty() {
                g.wdist(tile, group.objective)
            } else {
                besiegers.iter().map(|pos| g.wdist(tile, *pos)).sum()
            }
        };
        let city_sum_dist = sum_besieger_dist(city_pos);
        let sheltered = |tile: Pos| -> bool { sum_besieger_dist(tile) >= city_sum_dist };
        let nearest_besieger = |tile: Pos| -> Option<Pos> {
            besiegers
                .iter()
                .copied()
                .min_by_key(|pos| (g.wdist(tile, *pos), *pos))
        };
        let city_unoccupied = !g.unit_ids_at(city_pos).iter().any(|other| {
            let unit = &g.units[other];
            unit.owner == pid && g.rules.units[unit.kind].class == "military"
        });
        let n_shooter = by_role[SlotRole::Shooter as usize].len();
        let n_front = by_role[SlotRole::Front as usize].len();

        if n_shooter > 0 {
            let range = by_role[SlotRole::Shooter as usize]
                .iter()
                .map(|uid| g.unit_attack_range(*uid).max(1))
                .min()
                .unwrap_or(1);
            let mut candidates: Vec<(u8, bool, bool, i32, f64, i32, Pos)> = pool
                .iter()
                .copied()
                .filter(|tile| on_post(*tile) && !taken.contains(tile))
                .filter_map(|tile| {
                    let city_dist = g.wdist(tile, city_pos);
                    if city_dist == 0 {
                        if !city_unoccupied {
                            return None;
                        }
                        return Some((0, true, true, i32::MAX, 0.0, 0, tile));
                    }
                    let is_sheltered = sheltered(tile);
                    let tier = if city_dist == 1 && is_sheltered {
                        1
                    } else if city_dist == 2 && is_sheltered {
                        2
                    } else if city_dist == 1 {
                        3
                    } else {
                        return None;
                    };
                    let td = threat_dist(tile);
                    let in_range = besiegers
                        .iter()
                        .any(|b| g.wdist(tile, *b) <= range && g.line_of_sight_from(tile, *b));
                    Some((
                        tier,
                        td >= 2,
                        in_range,
                        td,
                        g.tile_defense_bonus(tile),
                        g.wdist(tile, group.anchor),
                        tile,
                    ))
                })
                .collect();
            candidates.sort_by_shared(|a, b| {
                a.0.cmp(&b.0)
                    .then_with(|| b.1.cmp(&a.1))
                    .then_with(|| b.2.cmp(&a.2))
                    .then_with(|| b.3.cmp(&a.3))
                    .then_with(|| b.4.total_cmp(&a.4))
                    .then_with(|| a.5.cmp(&b.5))
                    .then_with(|| a.6.cmp(&b.6))
            });
            for (_, _, _, _, _, _, tile) in candidates.into_iter().take(n_shooter) {
                taken.insert(tile);
                slots.push(Slot {
                    role: SlotRole::Shooter,
                    tile,
                    depth: g.wdist(tile, city_pos),
                });
            }
        }

        if n_front > 0 {
            let mut remaining_front = n_front;
            if city_unoccupied
                && n_shooter == 0
                && pool.contains(&city_pos)
                && !taken.contains(&city_pos)
            {
                taken.insert(city_pos);
                slots.push(Slot {
                    role: SlotRole::Front,
                    tile: city_pos,
                    depth: 0,
                });
                remaining_front -= 1;
            }
            if breach_imminent && !capturers.is_empty() && remaining_front > 0 {
                let front_units = &by_role[SlotRole::Front as usize];
                let mut blockers: Vec<(usize, f64, i32, i32, Pos)> = pool
                    .iter()
                    .copied()
                    .filter(|tile| g.wdist(*tile, city_pos) == 1 && !taken.contains(tile))
                    .filter_map(|tile| {
                        let blocked = capturers
                            .iter()
                            .filter(|&&c| g.wdist(tile, c) < g.wdist(city_pos, c))
                            .count();
                        if blocked == 0 {
                            return None;
                        }
                        let survivable = front_units.iter().any(|&uid| {
                            let hp = f64::from(g.units[&uid].hp);
                            field.danger(tile, uid) < hp
                                && (!self.slots_survive_the_roll
                                    || field.upper_danger(tile, uid) < hp)
                        });
                        if !survivable {
                            return None;
                        }
                        let direct_entry_blocked = capturers
                            .iter()
                            .filter(|&&c| g.wdist(city_pos, c) == 2 && g.wdist(tile, c) == 1)
                            .count();
                        let cap_sum: i32 = capturers.iter().map(|c| g.wdist(tile, *c)).sum();
                        let mut score = g.tile_defense_bonus(tile) + (blocked as f64) * 2.0;
                        if let Some(facing) = capturers
                            .iter()
                            .copied()
                            .min_by_key(|pos| (g.wdist(tile, *pos), *pos))
                        {
                            if g.wdist(tile, facing) == 1 && g.map.has_river_edge(tile, facing) {
                                score += RIVER_SLOT_BONUS;
                            }
                        }
                        Some((
                            direct_entry_blocked,
                            score,
                            cap_sum,
                            g.wdist(tile, group.anchor),
                            tile,
                        ))
                    })
                    .collect();
                blockers.sort_by_shared(|a, b| {
                    b.0.cmp(&a.0)
                        .then_with(|| b.1.total_cmp(&a.1))
                        .then_with(|| a.2.cmp(&b.2))
                        .then_with(|| a.3.cmp(&b.3))
                        .then_with(|| a.4.cmp(&b.4))
                });
                if let Some((_, _, _, _, blocker_tile)) = blockers.into_iter().next() {
                    taken.insert(blocker_tile);
                    slots.push(Slot {
                        role: SlotRole::Front,
                        tile: blocker_tile,
                        depth: 1,
                    });
                    remaining_front -= 1;
                }
            }
            if remaining_front > 0 {
                let mut candidates: Vec<(u8, f64, i32, Pos)> = pool
                    .iter()
                    .copied()
                    .filter(|tile| on_post(*tile) && !taken.contains(tile) && *tile != city_pos)
                    .filter_map(|tile| {
                        let city_dist = g.wdist(tile, city_pos);
                        let is_sheltered = sheltered(tile);
                        let tier = if city_dist == 1 && is_sheltered {
                            1
                        } else if city_dist == 2 && is_sheltered {
                            2
                        } else if city_dist == 1 {
                            3
                        } else {
                            return None;
                        };
                        let mut score = g.tile_defense_bonus(tile);
                        if let Some(facing) = nearest_besieger(tile) {
                            if g.wdist(tile, facing) == 1 && g.map.has_river_edge(tile, facing) {
                                score += RIVER_SLOT_BONUS;
                            }
                        }
                        Some((tier, score, g.wdist(tile, group.anchor), tile))
                    })
                    .collect();
                candidates.sort_by_shared(|a, b| {
                    a.0.cmp(&b.0)
                        .then_with(|| b.1.total_cmp(&a.1))
                        .then_with(|| a.2.cmp(&b.2))
                        .then_with(|| a.3.cmp(&b.3))
                });
                for (_, _, _, tile) in candidates.into_iter().take(remaining_front) {
                    taken.insert(tile);
                    slots.push(Slot {
                        role: SlotRole::Front,
                        tile,
                        depth: g.wdist(tile, city_pos),
                    });
                }
            }
        }

        let front_tiles: Vec<Pos> = slots
            .iter()
            .filter(|slot| slot.role == SlotRole::Front)
            .map(|slot| slot.tile)
            .collect();
        let n_support = by_role[SlotRole::Support as usize].len();
        if n_support > 0 {
            let mut candidates: Vec<(bool, usize, f64, i32, Pos)> = pool
                .iter()
                .copied()
                .filter(|tile| on_post(*tile) && !taken.contains(tile) && *tile != city_pos)
                .map(|tile| {
                    let beside = front_tiles
                        .iter()
                        .filter(|front| g.wdist(tile, **front) == 1)
                        .count()
                        + usize::from(g.wdist(tile, city_pos) == 1);
                    (
                        sheltered(tile),
                        beside,
                        g.tile_defense_bonus(tile),
                        g.wdist(tile, group.anchor),
                        tile,
                    )
                })
                .collect();
            candidates.sort_by_shared(|a, b| {
                b.0.cmp(&a.0)
                    .then_with(|| b.1.cmp(&a.1))
                    .then_with(|| b.2.total_cmp(&a.2))
                    .then_with(|| a.3.cmp(&b.3))
                    .then_with(|| a.4.cmp(&b.4))
            });
            for (_, _, _, _, tile) in candidates.into_iter().take(n_support) {
                taken.insert(tile);
                slots.push(Slot {
                    role: SlotRole::Support,
                    tile,
                    depth: g.wdist(tile, city_pos),
                });
            }
        }
    }

    /// Approach pace floor `(min_dist_to_target, pace)` over the coherent main
    /// body: excludes trailing stragglers more than `PACE_STRAGGLER_GAP` hexes
    /// behind the group median and reads `rear` at the 80th percentile of slow
    /// members so one rear reinforcement cannot deadlock an advancing army.
    fn approach_pace_floor(g: &Game, members: &[u32], target: Pos) -> (i32, i32) {
        let mut all_dists: Vec<i32> = members
            .iter()
            .map(|uid| g.wdist(g.units[uid].pos, target))
            .collect();
        all_dists.sort_unstable();
        let median_dist = all_dists[(all_dists.len() - 1) / 2];
        let body: Vec<u32> = members
            .iter()
            .copied()
            .filter(|uid| g.wdist(g.units[uid].pos, target) <= median_dist + PACE_STRAGGLER_GAP)
            .collect();
        let body = if body.is_empty() {
            members
        } else {
            body.as_slice()
        };
        let pace = body
            .iter()
            .map(|uid| g.unit_max_moves(*uid).floor() as i32)
            .min()
            .unwrap_or(1)
            .max(1);
        let mut slow_dists: Vec<i32> = body
            .iter()
            .filter(|uid| g.unit_max_moves(**uid).floor() as i32 == pace)
            .map(|uid| g.wdist(g.units[uid].pos, target))
            .collect();
        slow_dists.sort_unstable();
        let rear = if slow_dists.is_empty() {
            0
        } else if slow_dists.len() >= 8 {
            let idx = (slow_dists.len() * 4).div_ceil(5).saturating_sub(1);
            slow_dists[idx]
        } else {
            *slow_dists.last().unwrap()
        };
        (rear - (pace + BODY_PACE_SLACK), pace)
    }

    /// Clean route-step advance goal for a trailing straggler more than
    /// `PACE_STRAGGLER_GAP` hexes behind the vanguard median: traces the
    /// turn-0 A* route toward the vanguard rally point (routing cleanly around
    /// mountains, lakes, and peninsulas rather than stalling on straight-line
    /// hex distance or going unplaced when frontline slots fill up).
    fn straggler_rally_goal(
        &self,
        g: &Game,
        field: &mut DangerField,
        uid: u32,
        rally_point: Pos,
        target: Pos,
        reserved: &BTreeSet<Pos>,
    ) -> Option<Pos> {
        let unit = g.units.get(&uid)?;
        let hp = f64::from(unit.hp);
        let roll = self.slots_survive_the_roll;
        let dry_ok = |tile: Pos| -> bool {
            g.is_embarked(unit)
                || g.rules.units[unit.kind].domain.as_deref() == Some("sea")
                || g.map.get(tile).is_some_and(|t| !g.rules.is_water(t))
        };
        let safe = |tile: Pos, field: &mut DangerField| -> bool {
            field.danger(tile, uid) < hp && (!roll || field.upper_danger(tile, uid) < hp)
        };
        let goal = if g.wdist(unit.pos, rally_point) > 1 {
            rally_point
        } else {
            target
        };
        let reachable = g.reachable(uid);
        let preview_dest = if g.unit_ids_at(goal).is_empty()
            && g.map
                .get(goal)
                .is_some_and(|_| dry_ok(goal) && g.unit_can_traverse(uid, goal))
        {
            Some(goal)
        } else {
            g.nbrs(goal)
                .into_iter()
                .filter(|&tile| {
                    tile != unit.pos
                        && dry_ok(tile)
                        && g.unit_can_traverse(uid, tile)
                        && g.unit_ids_at(tile).is_empty()
                })
                .min_by_key(|&tile| (g.wdist(unit.pos, tile), tile))
        };
        if let Some(dest) = preview_dest {
            if let Some(walk) = g.route_preview(uid, dest) {
                let mut best: Option<Pos> = None;
                for (step, turn) in walk {
                    if turn > 0 {
                        break;
                    }
                    if !dry_ok(step) || !safe(step, field) {
                        break;
                    }
                    if !reserved.contains(&step) && reachable.contains(&step) {
                        best = Some(step);
                    }
                }
                if best.is_some() {
                    return best;
                }
            }
        }
        for anchor in [goal, target] {
            if let Some(step) = g
                .route_step(uid, anchor, 1)
                .or_else(|| g.route_step(uid, anchor, 2))
            {
                if dry_ok(step)
                    && safe(step, field)
                    && !reserved.contains(&step)
                    && reachable.contains(&step)
                {
                    return Some(step);
                }
            }
        }
        if let Some(step) = g.pass_through_destination(uid, goal, 1) {
            if dry_ok(step) && safe(step, field) && !reserved.contains(&step) {
                return Some(step);
            }
        }
        None
    }

    /// The positions plan for one force, before anything moves: the slots,
    /// the assignment and the pace floor. `None` when the force is not one
    /// the plan places — not advancing or engaging, a force of one, or no
    /// member left to place. Pure but for the field's cache; for tests and
    /// explainers as much as for `plan_positions`.
    pub(super) fn position_plan(
        &self,
        g: &Game,
        pid: usize,
        group: &ForceGroup,
        field: &mut DangerField,
        armed: &BTreeSet<u32>,
    ) -> Option<PositionPlan> {
        if !matches!(group.posture, ForcePosture::Advance | ForcePosture::Engage) {
            return None;
        }
        let explicit_defense = self.defensive_formation_anchor(g, pid, group);
        let walled_fallback = if explicit_defense.is_none() {
            self.walled_city_defense_anchor(g, pid, group)
        } else {
            None
        };
        let defense_anchor = explicit_defense.or(walled_fallback);
        let walled_garrison = defense_anchor.filter(|&anchor| {
            group.local_strength_ratio < WALL_DEFENSE_RATIO_CEILING
                && g.city_at(anchor).is_some_and(|cid| {
                    let city = &g.cities[&cid];
                    city.owner == pid
                        && (city.wall_hp > 0
                            || (!self.defend_force_holds_the_city_2
                                && g.city_max_wall_hp(city) > 0))
                })
        });
        let target = defense_anchor.unwrap_or(match group.posture {
            ForcePosture::Engage => group.focus_target.unwrap_or(group.objective),
            _ => group.objective,
        });
        let on_post = |tile| {
            defense_anchor.is_none_or(|anchor| {
                g.wdist(tile, anchor) <= super::defenders_hold_the_walls::WALL_DEFENDER_REACH
            })
        };
        // A force of one is not a formation and keeps today's step; a force
        // of several is planned even when the armed and the ordered leave a
        // single member to place.
        let members = self.planned_members(g, pid, group, target, armed);
        if group.units.len() < 2 || members.is_empty() {
            return None;
        }
        let heals = !g.is_arena() || g.tactics.heal;
        let city_objective = g.city_at(target).is_some_and(|cid| {
            let city = &g.cities[&cid];
            city.owner != pid && g.is_at_war(pid, city.owner)
        });
        let mut contacts = Self::contacts(g, pid, &members, CONTACT_BAND);
        // `siege-at-the-walls-dies-first`: the shooters are laid at range of
        // the guns at our walls before the most finishable contacts, so the
        // next turn's shot is from where they stand. A stable sort; nothing
        // moves with the gene off.
        if self.siege_at_the_walls_dies_first {
            contacts.sort_by_key_shared(|contact| !self.wall_threat(g, pid, contact.uid));
        }
        if let Some(anchor) = defense_anchor {
            contacts.retain(|contact| {
                g.wdist(contact.pos, anchor) <= super::defenders_hold_the_walls::WALL_THREAT_REACH
            });
        }
        let in_contact = !Self::contacts(g, pid, &members, CONTACT_RANGE).is_empty();

        // Who wants what. A wounded unit on a board that heals wants a heal
        // slot whatever its role. Trailing stragglers more than
        // `PACE_STRAGGLER_GAP` hexes behind the group median (not wounded and
        // not in local contact) receive clean route-step rally goals toward
        // the vanguard rally point rather than competing for distant frontline
        // slots or stalling on straight-line hex distance.
        let (straggler_cutoff, rally_point) = if walled_garrison.is_none() && members.len() >= 2 {
            let mut all_dists: Vec<i32> = members
                .iter()
                .map(|uid| g.wdist(g.units[uid].pos, target))
                .collect();
            all_dists.sort_unstable();
            let median_dist = all_dists[(all_dists.len() - 1) / 2];
            let cutoff = median_dist + PACE_STRAGGLER_GAP;
            let rally = members
                .iter()
                .copied()
                .filter(|uid| g.wdist(g.units[uid].pos, target) <= cutoff)
                .min_by_key(|uid| {
                    let d = g.wdist(g.units[uid].pos, target);
                    ((d - median_dist).abs(), d, *uid)
                })
                .map(|uid| g.units[&uid].pos);
            (Some(cutoff), rally)
        } else {
            (None, None)
        };
        let mut wounded: Vec<u32> = Vec::new();
        let mut by_role: [Vec<u32>; 4] = Default::default();
        let mut rally_stragglers: Vec<(u32, SlotRole)> = Vec::new();
        for uid in &members {
            let unit = &g.units[uid];
            if heals && unit.hp < HEAL_SLOT_HP && !self.falling_city_calls(g, pid, *uid) {
                wounded.push(*uid);
                continue;
            }
            if let Some(role) = Self::slot_role(g, *uid, city_objective) {
                let is_straggler = straggler_cutoff.is_some_and(|cutoff| {
                    rally_point.is_some()
                        && g.wdist(unit.pos, target) > cutoff
                        && !contacts
                            .iter()
                            .any(|contact| g.wdist(unit.pos, contact.pos) <= CONTACT_BAND)
                });
                if is_straggler {
                    rally_stragglers.push((*uid, role));
                } else {
                    by_role[role as usize].push(*uid);
                }
            }
        }

        // The pool of tiles a slot may be: land within `SLOT_RADIUS` of a
        // contact (or of the target), that the force can walk and no one
        // else stands on.
        let probe = members[0];
        let mut centres: Vec<Pos> = if contacts.is_empty() {
            vec![target]
        } else {
            contacts.iter().map(|contact| contact.pos).collect()
        };
        if let Some(city_pos) = walled_garrison {
            if !centres.contains(&city_pos) {
                centres.push(city_pos);
            }
        }
        let mut pool: BTreeSet<Pos> = BTreeSet::new();
        for centre in &centres {
            for tile in g.wdisk(*centre, SLOT_RADIUS) {
                let Some(t) = g.map.get(tile) else {
                    continue;
                };
                if g.rules.is_water(t)
                    || !g.unit_can_traverse(probe, tile)
                    || g.city_at(tile)
                        .is_some_and(|cid| g.cities[&cid].owner != pid)
                    || g.unit_ids_at(tile)
                        .iter()
                        .any(|other| g.units[other].owner != pid)
                {
                    continue;
                }
                pool.insert(tile);
            }
        }
        let nearest_contact = |tile: Pos| -> Option<Pos> {
            contacts
                .iter()
                .map(|contact| (g.wdist(tile, contact.pos), contact.pos))
                .min()
                .map(|(_, pos)| pos)
        };
        let depth = |tile: Pos| -> i32 {
            nearest_contact(tile)
                .map(|pos| g.wdist(tile, pos))
                .unwrap_or_else(|| g.wdist(tile, target))
        };
        // On our side of the enemy: no further from the anchor than the
        // contact the tile faces.
        let our_side = |tile: Pos| -> bool {
            nearest_contact(tile)
                .is_none_or(|pos| g.wdist(tile, group.anchor) <= g.wdist(pos, group.anchor))
        };
        let mut slots: Vec<Slot> = Vec::new();
        let mut taken: BTreeSet<Pos> = BTreeSet::new();

        if let Some(city_pos) = walled_garrison {
            self.walled_garrison_slots(
                g, pid, group, city_pos, &pool, &by_role, field, &mut slots, &mut taken,
            );
        } else {
            // Front slots: at depth one, on our side, the best ground first.
            let n_front = by_role[SlotRole::Front as usize].len();
            if n_front > 0 {
                let mut candidates: Vec<(f64, i32, Pos)> = pool
                    .iter()
                    .copied()
                    .filter(|tile| on_post(*tile))
                    .filter(|tile| depth(*tile) == 1 && our_side(*tile))
                    .map(|tile| {
                        let facing = nearest_contact(tile).unwrap_or(target);
                        let mut score = g.tile_defense_bonus(tile);
                        if g.wdist(tile, facing) == 1 && g.map.has_river_edge(tile, facing) {
                            score += RIVER_SLOT_BONUS;
                        }
                        (score, g.wdist(tile, group.anchor), tile)
                    })
                    .collect();
                candidates.sort_by_shared(|a, b| {
                    b.0.total_cmp(&a.0)
                        .then_with(|| a.1.cmp(&b.1))
                        .then_with(|| a.2.cmp(&b.2))
                });
                for (_, _, tile) in candidates.into_iter().take(n_front) {
                    taken.insert(tile);
                    slots.push(Slot {
                        role: SlotRole::Front,
                        tile,
                        depth: 1,
                    });
                }
            }
            let front_tiles: Vec<Pos> = slots.iter().map(|slot| slot.tile).collect();
            let screened = |tile: Pos| -> bool {
                front_tiles
                    .iter()
                    .any(|front| g.wdist(tile, *front) == 1 && depth(*front) < depth(tile))
            };

            // Shooter slots: at range from the most finishable targets, in line
            // of sight, behind a front slot; where no front slot covers a tile at
            // range, one tile further back instead — a shooter the plan places
            // has no shot this turn, and standing unscreened at range only puts
            // it inside the enemy foot's reach for nothing, where a tile back it
            // steps in and fires next turn (measured: four archers and two
            // warriors read −69 ± 29 a seed with the unscreened tile at range
            // taken first). Unscreened at range is the last resort.
            let n_shooter = by_role[SlotRole::Shooter as usize].len();
            if n_shooter > 0 {
                let range = by_role[SlotRole::Shooter as usize]
                    .iter()
                    .map(|uid| g.unit_attack_range(*uid).max(1))
                    .min()
                    .unwrap_or(1);
                let aims: Vec<Pos> = if contacts.is_empty() {
                    vec![target]
                } else {
                    contacts
                        .iter()
                        .take(SHOOTER_TARGETS)
                        .map(|contact| contact.pos)
                        .collect()
                };
                let mut candidates: Vec<(u8, f64, i32, Pos)> = pool
                    .iter()
                    .copied()
                    .filter(|tile| on_post(*tile))
                    .filter(|tile| !taken.contains(tile) && depth(*tile) >= range.min(2))
                    .filter_map(|tile| {
                        let at_range = aims.iter().any(|aim| {
                            g.wdist(tile, *aim) == range && g.line_of_sight_from(tile, *aim)
                        });
                        let standoff = depth(tile) > range
                            && aims.iter().any(|aim| g.wdist(tile, *aim) == range + 1);
                        let tier = if at_range && screened(tile) {
                            0
                        } else if standoff {
                            1
                        } else if at_range {
                            2
                        } else {
                            return None;
                        };
                        Some((
                            tier,
                            g.tile_defense_bonus(tile),
                            g.wdist(tile, group.anchor),
                            tile,
                        ))
                    })
                    .collect();
                candidates.sort_by_shared(|a, b| {
                    a.0.cmp(&b.0)
                        .then_with(|| b.1.total_cmp(&a.1))
                        .then_with(|| a.2.cmp(&b.2))
                        .then_with(|| a.3.cmp(&b.3))
                });
                for (_, _, _, tile) in candidates.into_iter().take(n_shooter) {
                    taken.insert(tile);
                    slots.push(Slot {
                        role: SlotRole::Shooter,
                        tile,
                        depth: depth(tile),
                    });
                }
            }

            // Siege slots: in range of the objective city, behind a front slot,
            // the furthest standoff first.
            let n_siege = by_role[SlotRole::Siege as usize].len();
            if n_siege > 0 {
                let range = by_role[SlotRole::Siege as usize]
                    .iter()
                    .map(|uid| g.unit_attack_range(*uid).max(1))
                    .min()
                    .unwrap_or(1);
                let mut candidates: Vec<(bool, i32, f64, i32, Pos)> = pool
                    .iter()
                    .copied()
                    .filter(|tile| on_post(*tile))
                    .filter(|tile| {
                        let reach = g.wdist(*tile, target);
                        !taken.contains(tile)
                            && reach <= range
                            && reach >= 2.min(range)
                            && g.line_of_sight_from(*tile, target)
                    })
                    .map(|tile| {
                        (
                            screened(tile),
                            g.wdist(tile, target),
                            g.tile_defense_bonus(tile),
                            g.wdist(tile, group.anchor),
                            tile,
                        )
                    })
                    .collect();
                candidates.sort_by_shared(|a, b| {
                    b.0.cmp(&a.0)
                        .then_with(|| b.1.cmp(&a.1))
                        .then_with(|| b.2.total_cmp(&a.2))
                        .then_with(|| a.3.cmp(&b.3))
                        .then_with(|| a.4.cmp(&b.4))
                });
                for (_, _, _, _, tile) in candidates.into_iter().take(n_siege) {
                    taken.insert(tile);
                    slots.push(Slot {
                        role: SlotRole::Siege,
                        tile,
                        depth: depth(tile),
                    });
                }
            }

            // Support slots: beside the most front slots, behind the line.
            let n_support = by_role[SlotRole::Support as usize].len();
            if n_support > 0 {
                let mut candidates: Vec<(usize, f64, i32, Pos)> = pool
                    .iter()
                    .copied()
                    .filter(|tile| on_post(*tile))
                    .filter(|tile| !taken.contains(tile) && depth(*tile) >= 2)
                    .map(|tile| {
                        let beside = front_tiles
                            .iter()
                            .filter(|front| g.wdist(tile, **front) == 1)
                            .count();
                        (
                            beside,
                            g.tile_defense_bonus(tile),
                            g.wdist(tile, group.anchor),
                            tile,
                        )
                    })
                    .collect();
                candidates.sort_by_shared(|a, b| {
                    b.0.cmp(&a.0)
                        .then_with(|| b.1.total_cmp(&a.1))
                        .then_with(|| a.2.cmp(&b.2))
                        .then_with(|| a.3.cmp(&b.3))
                });
                for (_, _, _, tile) in candidates.into_iter().take(n_support) {
                    taken.insert(tile);
                    slots.push(Slot {
                        role: SlotRole::Support,
                        tile,
                        depth: depth(tile),
                    });
                }
            }
        }

        // Heal slots first: a wounded unit steps out of the line, so its
        // tile is one the line can use.
        let mut placements: Vec<Placement> = Vec::new();
        let mut reserved: BTreeSet<Pos> = taken.clone();
        for uid in &wounded {
            let unit = &g.units[uid];
            let mut tiles = vec![unit.pos];
            tiles.extend(g.reachable(*uid));
            let best = tiles
                .into_iter()
                .filter(|tile| !reserved.contains(tile) && field.danger(*tile, *uid) <= NO_DANGER)
                .map(|tile| {
                    (
                        -g.unit_heal_rate_at(*uid, tile),
                        g.wdist(unit.pos, tile),
                        tile,
                    )
                })
                .min();
            if let Some((_, _, tile)) = best {
                reserved.insert(tile);
                placements.push(Placement {
                    unit: *uid,
                    tile,
                    role: None,
                    depth: -1,
                });
            }
        }

        // Units to slots, a role at a time: rows are the slots, columns the
        // units, so every slot is filled when a unit can take it.
        for role in [
            SlotRole::Front,
            SlotRole::Shooter,
            SlotRole::Siege,
            SlotRole::Support,
        ] {
            let units = &by_role[role as usize];
            if units.is_empty() {
                continue;
            }
            let role_slots: Vec<&Slot> = slots.iter().filter(|slot| slot.role == role).collect();
            if role_slots.is_empty() {
                continue;
            }
            let reach: Vec<Vec<Pos>> = units.iter().map(|uid| g.reachable(*uid)).collect();
            let cost: Vec<Vec<f64>> = role_slots
                .iter()
                .map(|slot| {
                    units
                        .iter()
                        .zip(&reach)
                        .map(|(uid, reachable)| {
                            self.slot_cost(g, field, *uid, slot.tile, reachable)
                        })
                        .collect()
                })
                .collect();
            let assignment = assign_min_cost(&cost);
            for (row, column) in assignment.into_iter().enumerate() {
                if cost[row][column] >= UNASSIGNABLE {
                    continue;
                }
                let slot = role_slots[row];
                placements.push(Placement {
                    unit: units[column],
                    tile: slot.tile,
                    role: Some(slot.role),
                    depth: slot.depth,
                });
            }
        }
        // Trailing stragglers (> `PACE_STRAGGLER_GAP` hexes behind the vanguard
        // median) march along clean A* route steps toward the vanguard rally
        // point rather than stalling or dithering.
        if let Some(rally_pos) = rally_point {
            rally_stragglers
                .sort_by_key_shared(|(uid, _)| (g.wdist(g.units[uid].pos, rally_pos), *uid));
            for (uid, role) in rally_stragglers {
                if let Some(goal) =
                    self.straggler_rally_goal(g, field, uid, rally_pos, target, &reserved)
                {
                    reserved.insert(goal);
                    placements.push(Placement {
                        unit: uid,
                        tile: goal,
                        role: Some(role),
                        depth: g.wdist(g.units[&uid].pos, target),
                    });
                }
            }
        }
        placements
            .sort_by_key_shared(|placement| (placement.depth, placement.role, placement.unit));

        // The pace floor, on the approach only (and never holding a walled
        // garrison back from stepping into its own walls).
        let pace_floor = (!in_contact && walled_garrison.is_none())
            .then(|| Self::approach_pace_floor(g, &members, target));
        Some(PositionPlan {
            group: group.id,
            target,
            contacts: contacts.len(),
            slots,
            placements,
            pace_floor,
        })
    }

    /// What a unit pays to take a slot: the route in turns plus the danger
    /// there past the hit points it can spare, in turns. `UNASSIGNABLE` for a
    /// slot it cannot reach or would not survive.
    fn slot_cost(
        &self,
        g: &Game,
        field: &mut DangerField,
        uid: u32,
        tile: Pos,
        reachable: &[Pos],
    ) -> f64 {
        let unit = &g.units[&uid];
        let danger = field.danger(tile, uid);
        if danger >= f64::from(unit.hp) {
            return UNASSIGNABLE;
        }
        // `slots-survive-the-roll`: the centre roll is not the bar. A slot
        // whose blows at the top of their roll meet the unit's hit points is
        // one it would not survive, and is never assigned.
        if self.slots_survive_the_roll && field.upper_danger(tile, uid) >= f64::from(unit.hp) {
            return UNASSIGNABLE;
        }
        let turns = if tile == unit.pos {
            0.0
        } else if reachable.contains(&tile) {
            1.0
        } else {
            match g.route_distance(uid, tile, 0) {
                Some(steps) => (steps as f64 / g.unit_max_moves(uid).max(1.0))
                    .ceil()
                    .max(1.0),
                None => return UNASSIGNABLE,
            }
        };
        turns + (danger - f64::from(unit.hp - DANGER_FREE_HP)).max(0.0) * DANGER_COST_PER_HP
    }

    /// Where a placed unit ends this turn: its slot if it can reach it, else
    /// the reachable tile nearest the slot that no one else has reserved,
    /// that would not kill it, and that keeps the pace floor. The flag says
    /// the floor changed the choice.
    fn position_end_tile(
        &self,
        g: &Game,
        field: &mut DangerField,
        uid: u32,
        slot: Pos,
        reserved: &BTreeSet<Pos>,
        plan: &PositionPlan,
    ) -> (Pos, bool) {
        let target = plan.target;
        let pace_floor = plan.pace_floor.map(|(floor, _)| floor);
        let unit = &g.units[&uid];
        let hp = f64::from(unit.hp);
        let mut options = vec![unit.pos];
        options.extend(g.reachable(uid));
        let free: Vec<Pos> = options
            .into_iter()
            .filter(|tile| *tile == slot || !reserved.contains(tile))
            .collect();
        let roll = self.slots_survive_the_roll;
        let here_removed = roll && field.upper_danger(unit.pos, uid) >= hp;
        let here_lethal = field.danger(unit.pos, uid) >= hp;
        let mut stay_dry = self.plays_planning_rules()
            && !g.is_embarked(unit)
            && g.rules.units[unit.kind].domain.as_deref() != Some("sea")
            && g.same_dry_landmass(unit.pos, slot);
        if stay_dry && !here_removed && !here_lethal && !free.contains(&slot) {
            // Water lies between and a road goes round it: the unit takes the
            // road (`walks_the_route`), which may first lead away from the slot.
            if super::siege_train::dry_march_step(g, uid, slot, 0).is_some() {
                return (unit.pos, false);
            }
            // The same land, but closed borders or a very long way round. It
            // swims: kept dry, it stood on the shore every turn.
            stay_dry = g
                .route_step(uid, slot, 0)
                .is_none_or(|step| g.map.get(step).is_none_or(|tile| !g.rules.is_water(tile)));
        }
        let mut keyed: Vec<(bool, bool, bool, i32, Pos)> = free
            .iter()
            .map(|tile| {
                let removed = roll && field.upper_danger(*tile, uid) >= hp;
                let lethal = field.danger(*tile, uid) >= hp;
                let embarks = stay_dry && g.map.get(*tile).is_some_and(|t| g.rules.is_water(t));
                (removed, lethal, embarks, g.wdist(*tile, slot), *tile)
            })
            .collect();
        keyed.sort_unstable();
        let unbounded = keyed.first().map(|(_, _, _, _, tile)| *tile);
        let bounded = keyed
            .iter()
            .find(|(removed, lethal, embarks, _, tile)| {
                pace_floor.is_none_or(|floor| g.wdist(*tile, target) >= floor)
                    && (!*removed || here_removed)
                    && (!*lethal || here_lethal)
                    && (!*embarks || here_removed || here_lethal)
            })
            .map(|(_, _, _, _, tile)| *tile);
        match bounded {
            Some(tile) => (tile, unbounded != Some(tile)),
            None => (unit.pos, unbounded.is_some_and(|tile| tile != unit.pos)),
        }
    }

    /// Lay out and play every advancing or engaging force's positions.
    /// Nothing is read with version two off.
    fn plan_positions(
        &mut self,
        g: &mut Game,
        pid: usize,
        strategy: &StrategicPlan,
        field: &mut DangerField,
        armed: &BTreeSet<u32>,
    ) {
        if !self.positions_plan_on() {
            return;
        }
        let groups = self.force_groups.clone();
        for group in &groups {
            // The siege doctrine owns this formation's approach and firing
            // posts. A generic slot can hold a gun outside range and claim
            // its turn before the siege ladder gets to move it. Kill shots
            // and wounded-unit rotations have already run above.
            // Under `siege-positive-damage-budget` (without `siege-train`),
            // keep battle-planner formation marching for distant columns still
            // far from the target, and yield once the train is near the city
            // or actively investing/reducing/taking (never while in `Hold`).
            if self.siege_train_on()
                && group.domain == super::ForceDomain::Land
                && self
                    .siege_city_of(g, pid, strategy, group)
                    .is_some_and(|cid| {
                        !self.city_contested_by_relief(g, pid, cid)
                            && (self.siege_train || self.siege_train_owns_positions(g, cid, group))
                    })
            {
                continue;
            }
            let Some(plan) = self.position_plan(g, pid, group, field, armed) else {
                continue;
            };
            let (placed, paced) = self.apply_position_plan(g, pid, field, &plan);
            self.census.battle_plan_slots += plan.slots.len() as u32;
            self.census.battle_plan_positioned += placed;
            self.census.battle_plan_paced += paced;
            think!(self.journal(), Military, Decision,
                "Battle plan: a {} force of {} takes {} slot(s) — {} unit(s) placed, {} paced",
                group.domain.as_str(), group.units.len(), plan.slots.len(), placed, paced;
                "target {:?}, {} contact(s), {} heal slot(s){}",
                plan.target, plan.contacts,
                plan.placements.iter().filter(|placement| placement.role.is_none()).count(),
                plan.pace_floor.map_or(String::new(), |(floor, pace)| {
                    format!(", pace {pace}: no unit ends nearer the target than {floor}")
                });
                plan.target);
        }
    }

    /// Walk a unit that no nearer hex is open to along the route to its slot:
    /// round a mountain and, where a road of a sensible length goes round it
    /// (`siege_train::march_step`), round the water, as far as its Movement
    /// goes. A frozen rival takes the one step it always took, by the ordinary
    /// route. `true` when the unit moved.
    fn walks_the_route(
        &self,
        g: &mut Game,
        pid: usize,
        field: &mut DangerField,
        plan: &PositionPlan,
        placement: &Placement,
        reserved: &BTreeSet<Pos>,
    ) -> bool {
        let (uid, slot) = (placement.unit, placement.tile);
        let floor = plan.pace_floor.map(|(floor, _)| floor);
        let road = self.plays_planning_rules();
        let mut moved = false;
        for _ in 0..if road { MAX_ROUTE_STEPS } else { 1 } {
            let Some(unit) = g.units.get(&uid) else {
                break;
            };
            if unit.pos == slot || unit.moves_left <= 0.0 {
                break;
            }
            let swims =
                g.is_embarked(unit) || g.rules.units[unit.kind].domain.as_deref() == Some("sea");
            let hp = f64::from(unit.hp);
            let next = if road {
                super::siege_train::march_step(g, uid, slot, 0)
            } else {
                g.route_step(uid, slot, 0)
            };
            let Some(step) = next else {
                break;
            };
            let dry_ok = swims || g.map.get(step).is_some_and(|tile| !g.rules.is_water(tile));
            let safe = field.danger(step, uid) < hp
                && (!self.slots_survive_the_roll || field.upper_danger(step, uid) < hp);
            let paced_ok = floor.is_none_or(|floor| g.wdist(step, plan.target) >= floor);
            if !(dry_ok
                && safe
                && paced_ok
                && (step == slot || !reserved.contains(&step))
                && g.can_move(uid, step)
                && self.base.tactical_apply_move(g, pid, uid, step))
            {
                break;
            }
            moved = true;
        }
        moved
    }

    /// Play one force's plan: front to rear, each unit walking to its end
    /// tile against the reservations, two units that stand on each other's
    /// slots swapping, and a second pass for anyone the first left short.
    /// Returns how many units the plan placed and how many the pace held.
    fn apply_position_plan(
        &mut self,
        g: &mut Game,
        pid: usize,
        field: &mut DangerField,
        plan: &PositionPlan,
    ) -> (u32, u32) {
        let heals = !g.is_arena() || g.tactics.heal;
        let mut reserved: BTreeSet<Pos> = plan.placements.iter().map(|p| p.tile).collect();
        let mut placed = 0u32;
        let mut paced = 0u32;
        let floor = plan.pace_floor.map(|(floor, _)| floor);
        let mut relief = floor.and_then(|_| self.native_capital_relief_anchor(g, pid, plan.group));
        let mut staged = None;
        for placement in &plan.placements {
            let uid = placement.unit;
            let Some(unit) = g.units.get(&uid).cloned() else {
                continue;
            };
            if unit.moves_left <= 0.0 || self.battle_planner_ordered.contains(&uid) {
                continue;
            }
            let heal = placement.role.is_none();
            if unit.pos == placement.tile {
                self.base.fortify_or_stop(g, pid, uid);
                self.battle_planner_ordered.insert(uid);
                if heal && heals {
                    self.battle_planner_recovering.insert(uid);
                }
                placed += 1;
                continue;
            }
            // Two units standing on each other's slots trade places.
            let counterpart = g.unit_ids_at(placement.tile).iter().copied().find(|other| {
                plan.placements
                    .iter()
                    .any(|q| q.unit == *other && q.tile == unit.pos)
                    && !self.battle_planner_ordered.contains(other)
            });
            if let Some(other) = counterpart {
                if g.wdist(unit.pos, placement.tile) == 1
                    && g.apply(pid, &Action::Swap { unit: uid, other }).is_ok()
                {
                    self.battle_planner_ordered.insert(uid);
                    self.battle_planner_ordered.insert(other);
                    if heal && heals {
                        self.battle_planner_recovering.insert(uid);
                    }
                    placed += 2;
                    continue;
                }
            }
            let (end, held) =
                self.position_end_tile(g, field, uid, placement.tile, &reserved, plan);
            if held && placement.role == Some(SlotRole::Front) {
                if let Some(stage) = relief.and_then(|center| {
                    Self::native_capital_relief_step(g, field, uid, center, end, &reserved)
                }) {
                    if self.base.path_walk_to(g, pid, uid, stage) {
                        reserved.insert(stage);
                        self.battle_planner_ordered.insert(uid);
                        staged = Some(uid);
                        relief = None;
                        placed += 1;
                        think!(self.journal(), Military, Decision,
                            "Battle plan: the {} stages to relieve its capital", unit.kind;
                            "the column's pace would stop it farther from the threatened city; the known staging tile {:?} has no predicted reply",
                            stage; stage);
                        continue;
                    }
                }
            }
            if end == unit.pos {
                // If an obstacle blocks straight-line hex progress toward the
                // slot (not held by the approach pace floor), follow the
                // engine's safe route around it rather than freezing in place.
                if !held && self.walks_the_route(g, pid, field, plan, placement, &reserved) {
                    reserved.extend(g.units.get(&uid).map(|unit| unit.pos));
                    self.battle_planner_ordered.insert(uid);
                    if heal && heals {
                        self.battle_planner_recovering.insert(uid);
                    }
                    placed += 1;
                    continue;
                }
                // Nothing nearer the slot is open this turn: hold here.
                self.base.fortify_or_stop(g, pid, uid);
                self.battle_planner_ordered.insert(uid);
                placed += 1;
                paced += u32::from(held);
                continue;
            }
            if !self.base.path_walk_to(g, pid, uid, end) {
                // Refused: the ladder plays this unit as before.
                continue;
            }
            reserved.insert(end);
            self.battle_planner_ordered.insert(uid);
            if heal && heals {
                self.battle_planner_recovering.insert(uid);
            }
            placed += 1;
            paced += u32::from(held);
        }
        // Second pass: a unit that stopped short because its slot was still
        // occupied walks on once the occupant has left.
        for placement in &plan.placements {
            let uid = placement.unit;
            let Some(unit) = g.units.get(&uid) else {
                continue;
            };
            if staged == Some(uid)
                || !self.battle_planner_ordered.contains(&uid)
                || unit.pos == placement.tile
                || unit.moves_left <= 0.0
                || floor.is_some_and(|floor| g.wdist(placement.tile, plan.target) < floor)
                || !g.reachable(uid).contains(&placement.tile)
            {
                continue;
            }
            self.base.path_walk_to(g, pid, uid, placement.tile);
        }
        (placed, paced)
    }
}

mod native_capital_relief;

#[cfg(test)]
mod healing_tests;

#[cfg(test)]
mod linked_recovery_tests;

#[cfg(test)]
mod roll_tests;

#[cfg(test)]
mod recon_veto_tests;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod native_city_fire_tests;

#[cfg(test)]
mod siege_position_tests;

#[cfg(test)]
mod siege_veto_advance_tests;

#[cfg(test)]
mod future_district_fire_tests;

#[cfg(test)]
mod strike_reach_tests;
