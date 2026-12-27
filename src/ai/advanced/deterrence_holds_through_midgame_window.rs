//! `deterrence-holds-through-midgame-window` (opt-in): extends peacetime
//! military deterrence past `near-rival-deterrence`'s early closing turn
//! (`DETERRENCE_END_STANDARD = 120`, Quick t80 / Online t60) through the
//! midgame window (`standard_duration(270)`) whenever an unfriendly or
//! non-allied bordering major within 12 tiles reaches >= 1.25x our military
//! power.
//!
//! 300-map paired autopsy showed 84.4% of losses are eliminations and 75.6%
//! of those eliminations occur between turns 100 and 174—precisely after
//! early `near-rival-deterrence` has turned off. Holding a standing defensive
//! parity line (up to 0.85x of a threatening neighbor's power, capped at 2
//! queued land units empire-wide, solvent on Gold upkeep, sparing all walls,
//! settlers, repairs, paused districts, near-done heads, wonders, Spaceports,
//! and core victory queues) prevents midgame dogpile wipeouts while keeping
//! peacetime economy intact against friendly neighbors.
//!
//! Off by default (`AdvancedAi::legacy()` and frozen rival chairs stay
//! bit-identical). Grep the journal for
//! `deterrence-holds-through-midgame-window:`.

use super::*;

/// Start of the midgame deterrence window (right where early deterrence closes).
const MIDGAME_DETERRENCE_START_STANDARD: u32 = 120;
/// End of the midgame deterrence window.
const MIDGAME_DETERRENCE_END_STANDARD: u32 = 270;
/// Maximum distance from one of our cities to a rival city to count as a border threat.
const MIDGAME_DETERRENCE_NEAR_TILES: i32 = 12;
/// Rival power / our power threshold required to trigger midgame deterrence.
const MIDGAME_DETERRENCE_TRIGGER_RATIO: f64 = 1.25;
/// Target power ratio (ours / theirs) to stop claiming additional midgame deterrents.
const MIDGAME_DETERRENCE_TARGET_RATIO: f64 = 0.85;
/// Maximum land defenders queued empire-wide under this rule.
const MIDGAME_DETERRENCE_MAX_QUEUED: usize = 2;
/// Maximum turns for a claimed midgame deterrent build.
const MIDGAME_DETERRENCE_MAX_STANDARD_TURNS: u32 = 10;

impl AdvancedAi {
    fn midgame_deterrence_threat(&self, g: &Game, pid: usize) -> Option<(usize, f64)> {
        let ours: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        if ours.is_empty() {
            return None;
        }
        let our_power = g.military_power(pid).max(1.0);
        g.players
            .iter()
            .filter(|other| {
                other.id != pid
                    && other.alive
                    && other.is_major()
                    && g.has_met(pid, other.id)
                    && !g.is_at_war(pid, other.id)
                    && !self.deterrence_spares_a_friend(g, pid, other.id)
                    && !self.four_faces_spares(g, pid, other.id)
            })
            .filter(|other| {
                g.player_city_ids(other.id).into_iter().any(|their_cid| {
                    let pos = g.cities[&their_cid].pos;
                    ours.iter()
                        .any(|our_pos| g.wdist(*our_pos, pos) <= MIDGAME_DETERRENCE_NEAR_TILES)
                })
            })
            .map(|other| (other.id, g.military_power(other.id)))
            .filter(|&(_, theirs)| {
                theirs >= our_power * MIDGAME_DETERRENCE_TRIGGER_RATIO
                    && our_power < theirs * MIDGAME_DETERRENCE_TARGET_RATIO
            })
            .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
    }

    fn midgame_deterrence_head_may_defer(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        head: &Item,
    ) -> bool {
        if self.near_done_head_holds(g, pid, cid, plan, head)
            || self.early_settler_floor_holds(g, pid, cid, plan)
            || self.bound_granary_holds(g, pid, cid, plan, head)
            || self.capped_aqueduct_holds(g, pid, cid, plan, head)
            || self.producer_zone_claim_holds(g, pid, cid, plan, head)
            || self.factory_claim_holds(g, pid, cid, plan, head)
            || self.stuck_trade_slot_market_holds(g, pid, cid, plan, head)
            || self.science_road_build_holds(g, pid, cid, plan, head)
            || self.capital_door_defender_holds(g, pid, cid, head)
            || self.post_peace_defender_holds(g, pid, head)
        {
            return false;
        }
        match head {
            Item::Wonder { .. }
            | Item::Project { .. }
            | Item::Repair { .. }
            | Item::RepairBuilding { .. }
            | Item::Product { .. } => false,
            Item::Unit { unit } | Item::Formation { unit, .. } => {
                if *unit == "settler" {
                    return false;
                }
                g.rules
                    .units
                    .get(unit)
                    .is_some_and(|spec| spec.class != "military")
            }
            Item::District { district, .. } => {
                let family = g.district_family(*district);
                !matches!(
                    family.as_str(),
                    "spaceport" | "campus" | "industrial_zone" | "encampment" | "holy_site"
                )
            }
            Item::Building { building } => {
                if g.rules.is_wall(*building)
                    || matches!(
                        building.as_str(),
                        "library"
                            | "university"
                            | "research_lab"
                            | "workshop"
                            | "factory"
                            | "coal_power_plant"
                            | "oil_power_plant"
                            | "nuclear_power_plant"
                    )
                {
                    return false;
                }
                !g.rules
                    .buildings
                    .get(building)
                    .is_some_and(|spec| spec.wonder || spec.outer_defense > 0)
            }
        }
    }

    fn best_midgame_deterrent_for_city(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        want_ranged: bool,
    ) -> Option<(Item, f64, f64)> {
        let max_turns = g.standard_duration(MIDGAME_DETERRENCE_MAX_STANDARD_TURNS) as f64;
        let gpt = g.players[pid].gold_per_turn;
        let mut best: Option<(u8, i64, std::cmp::Reverse<i64>, Item, f64, f64)> = None;
        for (uname, spec) in &g.rules.units {
            if !Self::deterrence_land_unit(g, uname) {
                continue;
            }
            if gpt < spec.maintenance + 1.0 {
                continue;
            }
            // Do not drain scarce late-game air fuel on peacetime deterrents.
            if matches!(
                spec.strategic_resource.as_deref(),
                Some("aluminum" | "uranium")
            ) {
                continue;
            }
            let item = Item::Unit { unit: *uname };
            if !g.can_produce(pid, cid, &item) {
                continue;
            }
            let turns = self.production_build_turns(g, pid, cid, &item);
            if !turns.is_finite() || turns <= 0.0 || turns > max_turns {
                continue;
            }
            let is_ranged = spec.has_ranged_attack();
            let role_tier = u8::from(is_ranged == want_ranged);
            let strength = if is_ranged {
                spec.ranged_strength.max(spec.strength)
            } else {
                spec.strength
            };
            let key = (
                role_tier,
                (strength * 10.0).round() as i64,
                std::cmp::Reverse((turns * 10.0).round() as i64),
            );
            if best.as_ref().is_none_or(|cur| key > (cur.0, cur.1, cur.2)) {
                best = Some((key.0, key.1, key.2, item, turns, strength));
            }
        }
        best.map(|(_, _, _, item, turns, strength)| (item, turns, strength))
    }

    /// Claim at most one midgame peacetime deterrent land defender per turn
    /// when a non-allied bordering major reaches >= 1.25x our military power.
    /// Exact no-op when off, frozen, at major war, or outside the midgame window.
    pub(super) fn claim_midgame_deterrence_unit(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.deterrence_holds_through_midgame_window
            || !self.plays_planning_rules()
            || g.at_war_with_a_major(pid)
            || g.turn < g.standard_duration(MIDGAME_DETERRENCE_START_STANDARD)
            || g.turn >= g.standard_duration(MIDGAME_DETERRENCE_END_STANDARD)
        {
            return;
        }
        let Some((rival_id, rival_power)) = self.midgame_deterrence_threat(g, pid) else {
            return;
        };
        let queued_land = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| {
                g.cities[cid].queue.first().is_some_and(|head| {
                    matches!(head, Item::Unit { unit } if Self::deterrence_land_unit(g, unit))
                })
            })
            .count();
        if queued_land >= MIDGAME_DETERRENCE_MAX_QUEUED {
            return;
        }
        let mut total_land = 0usize;
        let mut ranged_land = 0usize;
        for u in g.units.values() {
            if u.owner == pid && Self::deterrence_land_unit(g, &u.kind) {
                total_land += 1;
                if g.rules.units[u.kind].has_ranged_attack() {
                    ranged_land += 1;
                }
            }
        }
        let want_ranged = total_land == 0 || ranged_land * 100 < total_land * 45;

        let mut best: Option<(
            std::cmp::Reverse<i64>,
            i64,
            std::cmp::Reverse<u32>,
            u32,
            Item,
            f64,
        )> = None;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if plan.threatened_city == Some(cid)
                || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
                || self.pillaged_repair_item(g, pid, cid).is_some()
                || self.paused_district_finish_item(g, pid, cid).is_some()
            {
                continue;
            }
            if let Some(head) = city.queue.first() {
                if !self.midgame_deterrence_head_may_defer(g, pid, cid, plan, head) {
                    continue;
                }
            }
            let Some((item, turns, strength)) =
                self.best_midgame_deterrent_for_city(g, pid, cid, want_ranged)
            else {
                continue;
            };
            let key = (
                std::cmp::Reverse((turns * 10.0).round() as i64),
                (strength * 10.0).round() as i64,
                std::cmp::Reverse(cid),
            );
            if best.as_ref().is_none_or(|cur| key > (cur.0, cur.1, cur.2)) {
                best = Some((key.0, key.1, key.2, cid, item, turns));
            }
        }
        let Some((_, _, _, cid, item, turns)) = best else {
            return;
        };
        let name = g.cities[&cid].name.clone();
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: item.clone(),
            },
        )
        .is_ok()
        {
            think!(self.journal(), Military, Decision,
                "{name} trains {} for midgame deterrence", Self::plain_item(&item);
                "deterrence-holds-through-midgame-window: {} fields {:.0} power vs our {:.0} \
                 within {} tiles; {:.1} turns",
                g.players[rival_id].civ, rival_power, g.military_power(pid),
                MIDGAME_DETERRENCE_NEAR_TILES, turns);
        }
    }
}

#[cfg(test)]
mod tests;
