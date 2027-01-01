//! General wartime tactical and economic pillaging across every victory lane:
//! land units pillage hostile major districts and improvements when safe, heal
//! on enemy farms when wounded, and naval raiders perform coastal raids.
//!
//! Live CIVVIS vs RHAI free-for-all logs (2026-12-24, 15 seats across 4+
//! games, 25+ wars) recorded only six `PILLAGE` orders total (zero across a
//! 178-turn Domination game). Existing pillaging only fires for `air-surge-2`
//! Domination cavalry, Spaceport pad raids, `army-edge-raids-the-neighbour`,
//! or units trapped with no escape tile. This pass runs after battle-planner
//! kills/rotations/positions, falling-city captures, air assaults, and city
//! holds so it never diverts lethal strikes, captures, or home garrisons:
//!
//! 1. **Naval coastal raids** (`Action::CoastalRaid`) for naval raiders and
//!    Thunderbolt-of-the-North naval melee beside hostile major coastal tiles.
//! 2. **In-place safe land pillaging** (`Action::Pillage`) for any military
//!    unit already standing on a hostile major's pillageable district or
//!    improvement, saving heal-only tiles (Farms) for wounded soldiers and
//!    waiting on high-value prizes when short of movement so the fallback loop
//!    does not walk off them.
//! 3. **Opportunistic 1-turn land raiding** (`Action::MoveTo` onto a safe,
//!    high-value reachable hostile tile) for spare healthy non-siege land
//!    units; on a live host board (`!g.host_observed.is_empty()`), a walk
//!    emits only `MoveTo` on the current frame and waits for the next frame or
//!    turn to pillage from the tile, matching `air_surge/raids.rs`.

use super::super::battle_planner::DangerField;
use super::super::*;
use crate::shared_sort::SharedSort;
use std::collections::BTreeSet;

/// Minimum HP for an ordinary yield/district raid step.
const STEP_RAID_MIN_HP: i32 = 70;
/// Minimum HP when stepping onto a healing improvement that lifts HP to `HEAL_POST_MIN_HP`.
const HEAL_STEP_MIN_HP: i32 = 40;
/// Minimum post-heal HP required to step onto a healing improvement below `STEP_RAID_MIN_HP`.
const HEAL_POST_MIN_HP: i32 = 85;
/// Above this HP, a heal-only tile (e.g. Farm with no bonus yields) is saved
/// for wounded units rather than burned at full health.
const HEAL_NEEDED_CEILING: i32 = 85;
/// Maximum expected incoming danger share of HP for an in-place yield pillage.
const IN_PLACE_DANGER_SHARE: f64 = 0.25;
/// Maximum upper-bound danger share of HP for an in-place non-heal pillage.
const IN_PLACE_UPPER_SHARE: f64 = 0.65;
/// Maximum expected incoming danger share of post-heal HP for a healing pillage.
const HEAL_DANGER_SHARE: f64 = 0.50;
/// Maximum expected incoming danger share of HP for a same-turn step-and-pillage.
const SAME_TURN_STEP_DANGER_SHARE: f64 = 0.20;
/// Maximum upper-bound danger share of HP for a same-turn step-and-pillage.
const SAME_TURN_STEP_UPPER_SHARE: f64 = 0.50;
/// Minimum prize score to hold position or wait a turn on an unguarded tile.
const HOLD_PRIZE_MIN_VALUE: f64 = 100.0;
/// Minimum net score (after distance penalty) to step onto a reachable tile to raid it.
const STEP_RAID_MIN_SCORE: f64 = 65.0;
/// Maximum reachable pillageable tiles evaluated per candidate unit.
const MAX_STEP_TILES: usize = 16;

/// Relative weights for instant era-scaled pillage yields and tactical denial.
const WEIGHT_SCIENCE: f64 = 2.2;
const WEIGHT_SCIENCE_DEFICIT: f64 = 3.2;
const WEIGHT_CULTURE: f64 = 1.6;
const WEIGHT_GOLD: f64 = 1.2;
const WEIGHT_FAITH: f64 = 1.0;
const WEIGHT_FAITH_LANE: f64 = 1.6;
const WEIGHT_HEAL: f64 = 1.4;
const BONUS_DISTRICT_DENIAL: f64 = 55.0;
const BONUS_STACKED_DISTRICT_BUILDING: f64 = 22.0;
const BONUS_RACE_DISTRICT_DENIAL: f64 = 80.0;
const BONUS_STRATEGIC_RESOURCE: f64 = 35.0;
const BONUS_IMPROVEMENT_DENIAL: f64 = 10.0;
const BONUS_SAME_TURN_PILLAGE: f64 = 25.0;
const PENALTY_WAIT_ONE_TURN: f64 = 10.0;
const PENALTY_STEP_DISTANCE: f64 = 6.0;
const TECH_DEFICIT_RAID_BOOST: usize = 5;

#[derive(Clone, Copy, Debug)]
struct PillageScore {
    value: f64,
    heal: i32,
}

impl AdvancedAi {
    /// Execute safe wartime naval coastal raids, in-place land pillages, and
    /// opportunistic 1-turn land raids. Returns unit IDs whose turns are now
    /// consumed or reserved on a prize so the fallback unit loop leaves them
    /// alone; units that still have remaining movement after an in-place
    /// pillage or coastal raid stay unclaimed so they can act again.
    pub(super) fn plan_war_pillaging(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        claimed: &BTreeSet<u32>,
    ) -> BTreeSet<u32> {
        let mut reserved = BTreeSet::new();
        if !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || !g.at_war_with_a_major(pid)
        {
            return reserved;
        }
        let threatened_pos = plan
            .threatened_city
            .and_then(|cid| g.cities.get(&cid))
            .map(|city| city.pos);
        // Never divert spare units on multi-tile step-raids or idle holds
        // while the empire is in Recovery or actively defending a threatened city.
        let allow_step_raids =
            plan.strategy != GrandStrategy::Recovery && plan.threatened_city.is_none();

        let mut naval_candidates = Vec::new();
        let mut land_candidates = Vec::new();
        for uid in g.player_unit_ids(pid) {
            if claimed.contains(&uid)
                || self.battle_planner_ordered.contains(&uid)
                || self.defend_hold_plan.posts.contains_key(&uid)
                || self.guard_is_bound_to_any_settler(uid)
            {
                continue;
            }
            let unit = &g.units[&uid];
            if unit.moves_left <= 0.0
                || unit.acted
                || unit.linked_to.is_some()
                || g.is_embarked(unit)
            {
                continue;
            }
            let spec = &g.rules.units[unit.kind];
            if spec.class != "military" || spec.domain.as_deref() == Some("air") {
                continue;
            }
            if threatened_pos.is_some_and(|pos| g.wdist(unit.pos, pos) <= 3) {
                continue;
            }
            if Self::is_lone_city_garrison(g, pid, uid, unit.pos) {
                continue;
            }
            if spec.domain.as_deref() == Some("sea") {
                if spec.promotion_class == "naval_raider"
                    || (spec.promotion_class == "naval_melee" && g.has_ability(pid, "knarr"))
                {
                    naval_candidates.push(uid);
                }
            } else {
                // Never pull a melee capturer away from a breached enemy city.
                if spec.is_melee_capable() && Self::adjacent_to_capturable_city(g, pid, unit.pos) {
                    continue;
                }
                land_candidates.push(uid);
            }
        }
        if naval_candidates.is_empty() && land_candidates.is_empty() {
            return reserved;
        }

        let mut field: Option<DangerField> = None;

        // Pass 1: Naval Coastal Raids on adjacent hostile major land tiles.
        for uid in naval_candidates {
            self.run_coastal_raid(g, pid, uid, &mut field, &mut reserved);
        }

        // Pass 2: In-place land pillages (or holding on high-value prizes when
        // short of movement) before deciding any walk-and-raid moves.
        let mut step_candidates = Vec::new();
        let mut targeted_tiles = BTreeSet::new();
        for uid in land_candidates {
            let Some((origin, unit_kind)) = g.units.get(&uid).map(|u| (u.pos, u.kind)) else {
                continue;
            };
            if Self::major_war_pillageable(g, pid, origin) {
                let mut pillaged_any = false;
                for _ in 0..6 {
                    if !Self::major_war_pillageable(g, pid, origin) {
                        break;
                    }
                    let Some(cur) = g.units.get(&uid) else {
                        break;
                    };
                    let score = self.score_war_pillage_tile(g, pid, uid, origin);
                    if score.value <= 0.0 || !g.can_unit_pillage(pid, cur) {
                        break;
                    }
                    let post_hp = (cur.hp + score.heal).min(100);
                    let danger_field = self.ensure_war_pillage_field(g, pid, &mut field);
                    let here = danger_field.danger(origin, uid);
                    let upper = danger_field.upper_danger(origin, uid);
                    let is_heal = score.heal > 0 && cur.hp <= HEAL_NEEDED_CEILING;
                    let share = if is_heal {
                        HEAL_DANGER_SHARE
                    } else {
                        IN_PLACE_DANGER_SHARE
                    };
                    let upper_share = if is_heal { 1.0 } else { IN_PLACE_UPPER_SHARE };
                    let safe = here < f64::from(post_hp) * share
                        && upper < f64::from(post_hp) * upper_share;
                    let lifesaver =
                        is_heal && here >= f64::from(cur.hp) && here < f64::from(post_hp);
                    if !(safe || lifesaver) || g.apply(pid, &Action::Pillage { unit: uid }).is_err()
                    {
                        break;
                    }
                    pillaged_any = true;
                    targeted_tiles.insert(origin);
                    if let Some(now) = g.units.get(&uid) {
                        let score_val = score.value;
                        let score_heal = score.heal;
                        think!(self.journal(), Military, Decision,
                            "{} pillages {} at {:?}", plain(now.kind.as_str()), Self::pillage_target_name(g, origin), origin;
                            "war pillage scores {score_val:.0} (heal {score_heal}, danger {here:.0}/{post_hp} hp)");
                    }
                }

                if pillaged_any {
                    let Some(now) = g.units.get(&uid) else {
                        reserved.insert(uid);
                        continue;
                    };
                    if now.moves_left <= 0.0 {
                        reserved.insert(uid);
                        continue;
                    }
                    // If additional unpillaged buildings/district remain under the
                    // unit after movement fell below pillage cost, hold the tile
                    // when safe so the fallback unit loop does not wander off a
                    // half-harvested Campus or Industrial Zone.
                    if allow_step_raids
                        && Self::major_war_pillageable(g, pid, origin)
                        && !g.rules.units[now.kind].has_ranged_attack()
                        && !self.active_siege_member(g, pid, uid)
                    {
                        let rem = self.score_war_pillage_tile(g, pid, uid, origin);
                        let danger_field = self.ensure_war_pillage_field(g, pid, &mut field);
                        let here = danger_field.danger(origin, uid);
                        let upper = danger_field.upper_danger(origin, uid);
                        if rem.value >= STEP_RAID_MIN_SCORE
                            && here < f64::from(now.hp) * IN_PLACE_DANGER_SHARE
                            && upper < f64::from(now.hp) * IN_PLACE_UPPER_SHARE
                        {
                            self.base.fortify_or_stop(g, pid, uid);
                            reserved.insert(uid);
                            continue;
                        }
                    }
                } else {
                    let score = self.score_war_pillage_tile(g, pid, uid, origin);
                    if allow_step_raids
                        && score.value >= HOLD_PRIZE_MIN_VALUE
                        && !g.rules.units[unit_kind].has_ranged_attack()
                        && !self.active_siege_member(g, pid, uid)
                        && !Self::near_enemy_fortification(g, pid, origin, 2)
                    {
                        let danger_field = self.ensure_war_pillage_field(g, pid, &mut field);
                        let here = danger_field.danger(origin, uid);
                        let upper = danger_field.upper_danger(origin, uid);
                        if here <= 0.01 && upper <= 0.01 {
                            self.base.fortify_or_stop(g, pid, uid);
                            targeted_tiles.insert(origin);
                            reserved.insert(uid);
                            continue;
                        }
                    }
                }
            }

            if !allow_step_raids {
                continue;
            }
            let Some(unit) = g.units.get(&uid) else {
                continue;
            };
            let spec = &g.rules.units[unit.kind];
            if !spec.siege
                && !spec.has_ranged_attack()
                && !self.active_siege_member(g, pid, uid)
                && !self.base.move_refusal_blocked(g, uid)
                && unit.moves_left > 0.0
                && unit.hp >= HEAL_STEP_MIN_HP
            {
                step_candidates.push(uid);
            }
        }

        // Pass 3: Opportunistic 1-turn land raiding for spare healthy units.
        // Fast cavalry units pick targets first so they claim high-value tiles
        // they can pillage on the same turn.
        step_candidates.sort_by_key_shared(|uid| {
            let unit = &g.units[uid];
            let spec = &g.rules.units[unit.kind];
            (!spec.cavalry, -(unit.moves_left.round() as i32), *uid)
        });
        for uid in step_candidates {
            self.run_land_step_raid(g, pid, uid, &mut field, &mut targeted_tiles, &mut reserved);
        }

        reserved
    }

    fn ensure_war_pillage_field<'a>(
        &self,
        g: &Game,
        pid: usize,
        slot: &'a mut Option<DangerField>,
    ) -> &'a mut DangerField {
        slot.get_or_insert_with(|| {
            let mut df = self.danger_field(g, pid, self.strike_reach);
            if self.shared_danger {
                df.share(g);
            }
            df
        })
    }

    fn run_coastal_raid(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        field: &mut Option<DangerField>,
        reserved: &mut BTreeSet<u32>,
    ) {
        // Loop so zero-movement coastal raiders (e.g. Barbary Corsair) can raid
        // every eligible adjacent hostile tile before sailing on.
        for _ in 0..6 {
            let Some(unit) = g.units.get(&uid) else {
                break;
            };
            // A ship that raids at no cost may do so with no Movement left.
            let advanced_raid = g.raids_at_no_cost(unit);
            if unit.moves_left <= 0.0 && !advanced_raid {
                reserved.insert(uid);
                break;
            }
            let origin = unit.pos;
            let mut best: Option<(f64, i32, Pos)> = None;
            for pos in g.nbrs(origin) {
                if !g.raid_would_plunder(pid, unit, pos)
                    || !Self::major_war_pillageable(g, pid, pos)
                {
                    continue;
                }
                let score = self.score_war_pillage_tile(g, pid, uid, pos);
                if score.value <= 0.0 {
                    continue;
                }
                if best.is_none_or(|(old, _, old_pos)| {
                    score.value > old || ((score.value - old).abs() <= 1e-9 && pos < old_pos)
                }) {
                    best = Some((score.value, score.heal, pos));
                }
            }
            let Some((value, heal, target)) = best else {
                break;
            };
            if !advanced_raid {
                let post_hp = (unit.hp + heal).min(100);
                let danger_field = self.ensure_war_pillage_field(g, pid, field);
                let here = danger_field.danger(origin, uid);
                let upper = danger_field.upper_danger(origin, uid);
                if here >= f64::from(post_hp) * IN_PLACE_DANGER_SHARE || upper >= f64::from(post_hp)
                {
                    break;
                }
            }
            if g.apply(pid, &Action::CoastalRaid { unit: uid, target })
                .is_err()
            {
                break;
            }
            if let Some(now) = g.units.get(&uid) {
                think!(self.journal(), Military, Decision,
                    "{} coastal-raids {:?} for {value:.0}", plain(now.kind.as_str()), target;
                    "hostile coastal {} is in reach", Self::pillage_target_name(g, target); target);
                if now.moves_left <= 0.0 && !advanced_raid {
                    reserved.insert(uid);
                    break;
                }
            } else {
                reserved.insert(uid);
                break;
            }
        }
    }

    fn run_land_step_raid(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        field: &mut Option<DangerField>,
        targeted_tiles: &mut BTreeSet<Pos>,
        reserved: &mut BTreeSet<u32>,
    ) {
        let Some(unit) = g.units.get(&uid) else {
            return;
        };
        let origin = unit.pos;
        let hp = unit.hp;
        let max_moves = g.unit_max_moves(uid);
        let pillage_cost = g.pillage_price(unit).min(max_moves);

        let mut tiles: Vec<Pos> = g
            .reachable(uid)
            .into_iter()
            .filter(|pos| {
                *pos != origin
                    && !targeted_tiles.contains(pos)
                    && Self::major_war_pillageable(g, pid, *pos)
                    && g.map.get(*pos).is_some_and(|tile| !g.rules.is_water(tile))
            })
            .collect();
        if tiles.is_empty() {
            return;
        }
        tiles.sort_by_key_shared(|pos| (g.wdist(origin, *pos), *pos));
        tiles.truncate(MAX_STEP_TILES);

        let mut best: Option<(f64, Pos)> = None;
        for tile in tiles {
            let score = self.score_war_pillage_tile(g, pid, uid, tile);
            if score.value <= 0.0 {
                continue;
            }
            if hp < STEP_RAID_MIN_HP
                && !(score.heal >= 25 && (hp + score.heal).min(100) >= HEAL_POST_MIN_HP)
            {
                continue;
            }
            let dist = g.wdist(origin, tile);
            let move_spent = if dist == 1 {
                g.step_cost_for(uid, origin, tile)
            } else {
                f64::from(dist) * 1.5
            };
            let likely_same_turn = unit.moves_left - move_spent + 1e-9 >= pillage_cost;
            if !likely_same_turn
                && (score.value < HOLD_PRIZE_MIN_VALUE
                    || Self::near_enemy_fortification(g, pid, tile, 2))
            {
                continue;
            }
            let net = score.value
                + if likely_same_turn {
                    BONUS_SAME_TURN_PILLAGE
                } else {
                    -PENALTY_WAIT_ONE_TURN
                }
                - f64::from(dist) * PENALTY_STEP_DISTANCE;
            if net < STEP_RAID_MIN_SCORE {
                continue;
            }
            let danger_field = self.ensure_war_pillage_field(g, pid, field);
            let danger = danger_field.danger(tile, uid);
            let upper = danger_field.upper_danger(tile, uid);
            let safe = if likely_same_turn {
                let post_hp = (hp + score.heal).min(100);
                danger < f64::from(post_hp) * SAME_TURN_STEP_DANGER_SHARE
                    && upper < f64::from(post_hp) * SAME_TURN_STEP_UPPER_SHARE
            } else {
                danger <= 0.01 && upper <= 0.01
            };
            if !safe {
                continue;
            }
            if best.is_none_or(|(old, old_tile)| {
                net > old || ((net - old).abs() <= 1e-9 && tile < old_tile)
            }) {
                best = Some((net, tile));
            }
        }

        let Some((net, target)) = best else {
            return;
        };
        if g.apply(
            pid,
            &Action::MoveTo {
                unit: uid,
                to: target,
            },
        )
        .is_err()
            || g.units.get(&uid).is_none_or(|u| u.pos != target)
        {
            return;
        }
        targeted_tiles.insert(target);

        // Live host contract (see `air_surge/raids.rs`): `UNITOPERATION_PILLAGE`
        // acts on the plot the unit occupies when the order executes, so never
        // queue `PILLAGE` behind `MOVE_TO` in the same host frame. On a native
        // simulator board (`host_observed.is_empty()`), execute immediately if
        // movement remains; otherwise reserve the unit on its prize.
        if g.host_observed.is_empty() {
            let mut pillaged_layers = 0usize;
            for layer in 0..5 {
                if !Self::major_war_pillageable(g, pid, target) {
                    break;
                }
                let Some(cur) = g.units.get(&uid) else {
                    break;
                };
                if !g.can_unit_pillage(pid, cur) {
                    break;
                }
                if layer > 0 {
                    let rem = self.score_war_pillage_tile(g, pid, uid, target);
                    if rem.value <= 0.0 {
                        break;
                    }
                }
                if g.apply(pid, &Action::Pillage { unit: uid }).is_err() {
                    break;
                }
                pillaged_layers += 1;
            }
            if pillaged_layers > 0 {
                if let Some(now) = g.units.get(&uid) {
                    think!(self.journal(), Military, Decision,
                        "{} rides onto {:?} and pillages {}", plain(now.kind.as_str()), target, Self::pillage_target_name(g, target);
                        "war raid scores {net:.0} ({pillaged_layers} layer(s)) with safe reply"; target);
                    if now.moves_left <= 0.0 || Self::major_war_pillageable(g, pid, target) {
                        reserved.insert(uid);
                    }
                } else {
                    reserved.insert(uid);
                }
                return;
            }
        }
        if let Some(now) = g.units.get(&uid) {
            think!(self.journal(), Military, Decision,
                "{} steps onto {:?} to pillage {}", plain(now.kind.as_str()), target, Self::pillage_target_name(g, target);
                "war raid scores {net:.0}; pillage runs once settled on the tile"; target);
        }
        reserved.insert(uid);
    }

    /// True when `pos` is a pillageable district or improvement belonging to a
    /// major civilization we are currently at war with (excluding barbarian
    /// camps and city-states).
    pub(super) fn major_war_pillageable(g: &Game, pid: usize, pos: Pos) -> bool {
        let Some(tile) = g.map.get(pos) else {
            return false;
        };
        if tile.improvement.as_deref() == Some("barbarian_camp") {
            return false;
        }
        let Some(owner) = tile
            .owner_city
            .and_then(|cid| g.cities.get(&cid))
            .map(|city| city.owner)
        else {
            return false;
        };
        owner != pid
            && g.players
                .get(owner)
                .is_some_and(|p| p.alive && p.is_major())
            && g.is_at_war(pid, owner)
            && g.pillageable_at(pid, pos)
    }

    /// Price the instant plunder and tactical denial of pillaging
    /// `pos` without cloning the board.
    fn score_war_pillage_tile(&self, g: &Game, pid: usize, uid: u32, pos: Pos) -> PillageScore {
        let Some(tile) = g.map.get(pos) else {
            return PillageScore {
                value: 0.0,
                heal: 0,
            };
        };
        let Some(unit) = g.units.get(&uid) else {
            return PillageScore {
                value: 0.0,
                heal: 0,
            };
        };
        let faith_weight = match self.active_victory_target(g) {
            Some(VictoryTarget::Religion | VictoryTarget::Culture) => WEIGHT_FAITH_LANE,
            _ => WEIGHT_FAITH,
        };
        let science_weight = if self.plays_planning_rules()
            && self.science_tech_deficit(g, pid) >= TECH_DEFICIT_RAID_BOOST
        {
            WEIGHT_SCIENCE_DEFICIT
        } else {
            WEIGHT_SCIENCE
        };
        let mut value = 0.0;
        let mut heal = 0i32;

        let mut add_yield = |kind: &str, base: f64| {
            if base <= 0.0 {
                return;
            }
            if kind == "heal" {
                let raw = base.round() as i32;
                heal = heal.saturating_add(raw);
                if unit.hp <= HEAL_NEEDED_CEILING {
                    let gained = ((unit.hp + raw).min(100) - unit.hp).max(0);
                    value += f64::from(gained) * WEIGHT_HEAL;
                }
                return;
            }
            let amount = g.scaled_pillage_amount(pid, kind, base);
            value += match kind {
                "science" => amount * science_weight,
                "culture" => amount * WEIGHT_CULTURE,
                "gold" => amount * WEIGHT_GOLD,
                "faith" => amount * faith_weight,
                _ => 0.0,
            };
        };

        let owner = tile
            .owner_city
            .and_then(|cid| g.cities.get(&cid))
            .map(|city| city.owner);

        if let Some(improvement) = tile.improvement {
            if let Some(spec) = g.rules.improvements.get(improvement) {
                if let Some(kind) = spec.plunder_type.as_deref() {
                    add_yield(kind, spec.plunder_amount);
                }
                for (ability, bonus) in &spec.bonus_pillage {
                    if g.has_ability(pid, ability) {
                        add_yield(&bonus.yield_type, bonus.amount);
                    }
                }
            }
            let strategic = tile.resource.is_some_and(|res| {
                g.rules
                    .resources
                    .get(res)
                    .is_some_and(|spec| spec.class == "strategic")
            });
            // Do not burn a heal-only tile (e.g. a Farm) at full HP unless it
            // also carries a strategic resource or bonus yield.
            if value > 0.0 || strategic {
                value += if strategic {
                    BONUS_STRATEGIC_RESOURCE
                } else {
                    BONUS_IMPROVEMENT_DENIAL
                };
            }
        } else if let Some(district) = tile.district {
            let own = &g.rules.districts[district];
            let family = g.district_family(district);
            let spec = if own.plunder_type.is_some() {
                own
            } else {
                &g.rules.districts[family]
            };
            if let Some(kind) = spec.plunder_type.as_deref() {
                add_yield(kind, spec.plunder_amount);
            }
            // Pillaging a specialty district denies its yields, forces repair,
            // and drops city defense strength once the district tile itself
            // is pillaged. Stacked unpillaged buildings yield sequential
            // full-district plunders on the same tile.
            value += BONUS_DISTRICT_DENIAL;
            if self.plays_planning_rules() {
                if let Some(city) = tile.owner_city.and_then(|cid| g.cities.get(&cid)) {
                    let unpillaged_buildings = city
                        .buildings
                        .iter()
                        .filter(|&&b| {
                            !city.pillaged_buildings.contains(&b)
                                && g.rules
                                    .buildings
                                    .get(b)
                                    .and_then(|bs| bs.district)
                                    .is_some_and(|d| g.district_family(d) == family)
                        })
                        .count();
                    value += unpillaged_buildings.min(3) as f64 * BONUS_STACKED_DISTRICT_BUILDING;
                }
            }
            if let Some(rival) = owner {
                let family_str = family.as_str();
                if (matches!(family_str, "spaceport" | "campus")
                    && self.science_clock_rival(g, rival))
                    || (family_str == "theater_square" && self.culture_clock_rival(g, rival))
                {
                    value += BONUS_RACE_DISTRICT_DENIAL;
                }
            }
        }

        PillageScore { value, heal }
    }

    fn science_clock_rival(&self, g: &Game, rival: usize) -> bool {
        g.victory_conditions.science
            && g.players.get(rival).is_some_and(|p| {
                p.alive
                    && p.is_major()
                    && (p.techs.len() >= 25
                        || !p.science_projects.is_empty()
                        || g.cities.values().any(|c| {
                            c.owner == rival
                                && c.districts
                                    .iter()
                                    .any(|(d, _)| g.district_family(*d) == "spaceport")
                        }))
            })
    }

    fn is_lone_city_garrison(g: &Game, pid: usize, uid: u32, pos: Pos) -> bool {
        let Some(cid) = g.city_at(pos) else {
            return false;
        };
        if g.cities[&cid].owner != pid {
            return false;
        }
        g.unit_ids_at(pos)
            .iter()
            .filter(|other| {
                **other != uid
                    && g.units[other].owner == pid
                    && g.rules.units[g.units[other].kind].class == "military"
            })
            .count()
            == 0
    }

    fn near_enemy_fortification(g: &Game, pid: usize, pos: Pos, radius: i32) -> bool {
        g.cities.values().any(|city| {
            city.owner != pid
                && g.is_at_war(pid, city.owner)
                && g.wdist_capped(pos, city.pos, radius) <= radius
        }) || g.map.tiles.values().any(|tile| {
            tile.district == Some(crate::name!("encampment"))
                && !tile.pillaged
                && tile
                    .owner_city
                    .and_then(|cid| g.cities.get(&cid))
                    .is_some_and(|city| city.owner != pid && g.is_at_war(pid, city.owner))
                && g.wdist_capped(pos, tile.pos, radius) <= radius
        })
    }

    fn adjacent_to_capturable_city(g: &Game, pid: usize, pos: Pos) -> bool {
        g.nbrs(pos).into_iter().any(|n| {
            g.city_at(n).is_some_and(|cid| {
                let city = &g.cities[&cid];
                city.owner != pid
                    && g.is_at_war(pid, city.owner)
                    && city.wall_hp <= 0
                    && city.hp <= 80
            })
        })
    }

    fn pillage_target_name(g: &Game, pos: Pos) -> String {
        g.map
            .get(pos)
            .and_then(|tile| {
                tile.improvement
                    .map(|imp| plain(imp.as_str()))
                    .or_else(|| tile.district.map(|dist| plain(dist.as_str())))
            })
            .unwrap_or_else(|| "a tile".to_string())
    }

    /// How many technologies `pid` trails the furthest-ahead met living major.
    pub(in crate::ai::advanced) fn science_tech_deficit(&self, g: &Game, pid: usize) -> usize {
        let ours = g.players.get(pid).map_or(0, |p| p.techs.len());
        let best_met = g
            .players
            .iter()
            .filter(|other| {
                other.id != pid
                    && other.alive
                    && other.is_major()
                    && !g.same_team(pid, other.id)
                    && g.has_met(pid, other.id)
            })
            .map(|other| other.techs.len())
            .max()
            .unwrap_or(ours);
        best_met.saturating_sub(ours)
    }

    /// True when `pos` yields non-heal instant plunder (`science`, `culture`,
    /// `gold`, or `faith`) that `Raid` / `Total War` multiplies by `+50%`.
    fn tile_has_non_heal_plunder(g: &Game, pid: usize, pos: Pos) -> bool {
        let Some(tile) = g.map.get(pos) else {
            return false;
        };
        if let Some(improvement) = tile.improvement {
            let Some(spec) = g.rules.improvements.get(improvement) else {
                return false;
            };
            if spec.plunder_type.as_deref().is_some_and(|kind| {
                !matches!(kind, "" | "none" | "heal") && spec.plunder_amount > 0.0
            }) {
                return true;
            }
            return spec.bonus_pillage.iter().any(|(ability, bonus)| {
                g.has_ability(pid, ability)
                    && !matches!(bonus.yield_type.as_str(), "" | "none" | "heal")
                    && bonus.amount > 0.0
            });
        }
        if let Some(district) = tile.district {
            let own = &g.rules.districts[district];
            let family = g.district_family(district);
            let spec = if own.plunder_type.is_some() {
                own
            } else {
                &g.rules.districts[family]
            };
            return spec.plunder_type.as_deref().is_some_and(|kind| {
                !matches!(kind, "" | "none" | "heal") && spec.plunder_amount > 0.0
            });
        }
        false
    }

    /// True when at least one healthy military unit of `pid` can safely
    /// execute a yield-bearing ground pillage or coastal raid this turn.
    pub(in crate::ai::advanced) fn has_imminent_yield_pillage(&self, g: &Game, pid: usize) -> bool {
        if !g.at_war_with_a_major(pid) {
            return false;
        }
        let mut field: Option<DangerField> = None;
        for uid in g.player_unit_ids(pid) {
            if self.defend_hold_plan.posts.contains_key(&uid)
                || self.guard_is_bound_to_any_settler(uid)
            {
                continue;
            }
            let unit = &g.units[&uid];
            if unit.moves_left <= 0.0
                || unit.acted
                || unit.linked_to.is_some()
                || unit.hp < 60
                || g.is_embarked(unit)
            {
                continue;
            }
            let spec = &g.rules.units[unit.kind];
            if spec.class != "military" || spec.domain.as_deref() == Some("air") {
                continue;
            }
            if Self::is_lone_city_garrison(g, pid, uid, unit.pos) {
                continue;
            }
            if spec.domain.as_deref() == Some("sea") {
                if spec.promotion_class == "naval_raider"
                    || (spec.promotion_class == "naval_melee" && g.has_ability(pid, "knarr"))
                {
                    let has_coastal = g.nbrs(unit.pos).into_iter().any(|pos| {
                        g.raid_would_plunder(pid, unit, pos)
                            && Self::major_war_pillageable(g, pid, pos)
                            && Self::tile_has_non_heal_plunder(g, pid, pos)
                    });
                    if has_coastal {
                        let df = self.ensure_war_pillage_field(g, pid, &mut field);
                        if g.raids_at_no_cost(unit)
                            || (df.danger(unit.pos, uid)
                                < f64::from(unit.hp) * IN_PLACE_DANGER_SHARE
                                && df.upper_danger(unit.pos, uid) < f64::from(unit.hp))
                        {
                            return true;
                        }
                    }
                }
                continue;
            }
            if spec.is_melee_capable() && Self::adjacent_to_capturable_city(g, pid, unit.pos) {
                continue;
            }
            if Self::major_war_pillageable(g, pid, unit.pos)
                && Self::tile_has_non_heal_plunder(g, pid, unit.pos)
                && g.can_unit_pillage(pid, unit)
            {
                let df = self.ensure_war_pillage_field(g, pid, &mut field);
                if df.danger(unit.pos, uid) < f64::from(unit.hp) * IN_PLACE_DANGER_SHARE
                    && df.upper_danger(unit.pos, uid) < f64::from(unit.hp) * IN_PLACE_UPPER_SHARE
                {
                    return true;
                }
            }
            if spec.siege
                || spec.has_ranged_attack()
                || unit.hp < STEP_RAID_MIN_HP
                || self.active_siege_member(g, pid, uid)
            {
                continue;
            }
            let pillage_cost = g.pillage_price(unit).min(g.unit_max_moves(uid));
            for adj in g.nbrs(unit.pos) {
                if !Self::major_war_pillageable(g, pid, adj)
                    || !Self::tile_has_non_heal_plunder(g, pid, adj)
                    || g.map.get(adj).is_none_or(|t| g.rules.is_water(t))
                {
                    continue;
                }
                let step_cost = g.step_cost_for(uid, unit.pos, adj);
                if unit.moves_left - step_cost + 1e-9 < pillage_cost {
                    continue;
                }
                let df = self.ensure_war_pillage_field(g, pid, &mut field);
                if df.danger(adj, uid) < f64::from(unit.hp) * SAME_TURN_STEP_DANGER_SHARE
                    && df.upper_danger(adj, uid) < f64::from(unit.hp) * SAME_TURN_STEP_UPPER_SHARE
                {
                    return true;
                }
            }
        }
        false
    }

    /// On an open policy-deck turn during a major war with no home threat,
    /// slot `Total War` (or `Raid`) into an open slot or in place of a routine
    /// filler Military card whenever a unit can harvest yield plunder this turn.
    pub(in crate::ai::advanced) fn slot_raid_card_for_active_pillage(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || g.policy_deck_closed(pid)
            || !g.at_war_with_a_major(pid)
            || plan.strategy == GrandStrategy::Recovery
            || plan.threatened_city.is_some()
        {
            return;
        }
        let total_war = crate::name!("total_war");
        let raid = crate::name!("raid");
        if g.players[pid].policies.contains(&total_war) || g.players[pid].policies.contains(&raid) {
            return;
        }
        let wanted = if g.policy_available(pid, total_war) {
            total_war
        } else if g.policy_available(pid, raid) {
            raid
        } else {
            return;
        };
        if !self.has_imminent_yield_pillage(g, pid) {
            return;
        }
        if g.apply(pid, &Action::SlotPolicy { policy: wanted }).is_ok() {
            think!(self.journal(), Policies, Decision,
                "Slotting {} for active wartime pillaging", plain(&wanted);
                "+50% instant pillage yields on reachable enemy districts and improvements");
            return;
        }
        let building_navy = g.player_city_ids(pid).into_iter().any(|cid| {
            matches!(
                g.cities[&cid].queue.first(),
                Some(Item::Unit { unit })
                    if g.rules.units.get(*unit).and_then(|s| s.domain.as_deref()) == Some("sea")
            )
        });
        let rich_treasury = g.players[pid].gold >= 200.0 && g.players[pid].gold_per_turn >= 20.0;
        let donors = [
            "survey",
            "discipline",
            "strategos",
            "after_action_reports",
            "press_gangs",
            "military_research",
            "logistics",
            "conscription",
        ];
        for donor_str in donors {
            if donor_str == "press_gangs" && building_navy {
                continue;
            }
            if donor_str == "conscription" && !rich_treasury {
                continue;
            }
            let donor = Name::new(donor_str);
            if !g.players[pid].policies.contains(&donor)
                || g.rules.policies.get(donor).map(|p| p.slot.as_str()) != Some("military")
            {
                continue;
            }
            if g.apply(pid, &Action::UnslotPolicy { policy: donor })
                .is_ok()
            {
                if g.apply(pid, &Action::SlotPolicy { policy: wanted }).is_ok() {
                    think!(self.journal(), Policies, Decision,
                        "Swapping {} for {} during active pillage window", plain(&donor), plain(&wanted);
                        "+50% pillage yields outearns routine military filler");
                    return;
                }
                let _ = g.apply(pid, &Action::SlotPolicy { policy: donor });
            }
        }
    }
}

#[cfg(test)]
#[path = "war_pillage/tests.rs"]
mod tests;
