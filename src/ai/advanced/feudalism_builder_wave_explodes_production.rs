//! Opt-in gene `feudalism-builder-wave-explodes-production`: once Feudalism's
//! `serfdom` (+2 Builder charges -> 5-charge Builders, +67% value per Hammer)
//! or Civil Engineering's `public_works` (+30% Builder Production & +2 charges)
//! is unlocked and the empire holds a meaningful backlog of unimproved worked
//! tiles (`>= 6`), slot that card proactively and run a bounded peacetime
//! Builder wave (up to 2 safe cities per turn, capped at 3 simultaneous
//! Builders in production) until Builder charges cover 100% of the worked
//! backlog.
//!
//! Directly targets the #1 and #2 empirical win levers (`+20% Production` at
//! t50-t100 and `+2 Housing/city`) without touching wartime production, Wonders,
//! Settlers, Spaceports, Walls, or near-done builds.
//!
//! Off by default (`feudalism_builder_wave_explodes_production = false`) and
//! gated on `self.plays_planning_rules()` for exact frozen/legacy parity.

use super::*;
use crate::shared_sort::SharedSort;

/// Minimum unimproved worked tiles empire-wide before triggering a Feudalism /
/// Public Works Builder wave.
const WAVE_MIN_BACKLOG: usize = 6;

/// Maximum simultaneous Builders training across the empire during a wave so
/// districts and core buildings keep progressing in parallel.
const WAVE_MAX_SIMULTANEOUS_BUILDERS: usize = 3;

/// Maximum new Builder claims issued by the wave on a single turn.
const WAVE_MAX_CLAIMS_PER_TURN: usize = 2;

/// Longest build time (in city turns) a city may spend on a wave Builder.
const WAVE_MAX_BUILD_TURNS: f64 = 10.0;

impl AdvancedAi {
    /// Whether the empire currently has a `+2` Builder charge policy card
    /// (`serfdom` or `public_works`) slotted or already trains 5+ charge
    /// Builders (e.g., Pyramids + Liang).
    pub(super) fn builder_charge_bonus_active(g: &Game, pid: usize) -> bool {
        let policies = &g.players[pid].policies;
        policies.contains(&crate::name!("serfdom"))
            || policies.contains(&crate::name!("public_works"))
            || g.builder_charges(pid) >= 5
    }

    /// Total Builder charges currently afield plus queued across all cities of
    /// `pid` (optionally excluding `exclude_city`'s queued Builder).
    pub(super) fn builder_wave_charge_cover(
        g: &Game,
        pid: usize,
        exclude_city: Option<u32>,
    ) -> usize {
        let per_new = g.builder_charges(pid).max(1) as usize;
        let afield: usize = g
            .player_unit_ids(pid)
            .into_iter()
            .filter_map(|uid| g.units.get(&uid))
            .filter(|u| u.kind == "builder")
            .map(|u| u.charges.max(0) as usize)
            .sum();
        let queued: usize = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| Some(*cid) != exclude_city)
            .filter(|cid| {
                matches!(
                    g.cities[cid].queue.first(),
                    Some(Item::Unit { unit }) if *unit == "builder"
                )
            })
            .count()
            * per_new;
        afield + queued
    }

    /// Proactively request `public_works` or `serfdom` in `policies/deck.rs`
    /// while the empire is at peace with a real unimproved worked-tile backlog,
    /// so the `+2` Builder charges are slotted BEFORE the wave trains.
    pub(super) fn apply_feudalism_builder_wave_card(
        &self,
        g: &Game,
        pid: usize,
        cities: &[u32],
        at_major_war: bool,
        strategy: GrandStrategy,
        timely: &mut Vec<&'static str>,
    ) {
        if !self.feudalism_builder_wave_explodes_production
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || at_major_war
            || strategy == GrandStrategy::Recovery
            || cities.len() < 3
        {
            return;
        }
        let backlog = BasicAi::unimproved_worked_tiles(g, pid);
        if backlog < WAVE_MIN_BACKLOG {
            return;
        }
        let cover = Self::builder_wave_charge_cover(g, pid, None);
        if cover >= backlog {
            return;
        }
        let player = &g.players[pid];
        let offered = |card: &str| {
            let name = Name::new(card);
            player.policies.contains(&name) || g.policy_available(pid, name)
        };
        if offered("public_works") && !timely.contains(&"public_works") {
            timely.push("public_works");
        } else if offered("serfdom") && !timely.contains(&"serfdom") {
            timely.push("serfdom");
        }
    }

    /// Whether a queued Builder in `cid` should be held through
    /// `advanced_production` while the peacetime Feudalism/Public Works wave
    /// is filling the empire's worked-tile backlog.
    pub(super) fn feudalism_builder_wave_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        if !self.feudalism_builder_wave_explodes_production
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || plan.strategy == GrandStrategy::Recovery
            || plan.threatened_city == Some(cid)
            || g.at_war_with_a_major(pid)
            || !Self::builder_charge_bonus_active(g, pid)
        {
            return false;
        }
        if !matches!(item, Item::Unit { unit } if *unit == "builder") {
            return false;
        }
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if city.owner != pid
            || city.queue.first() != Some(item)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
        {
            return false;
        }
        let backlog = BasicAi::unimproved_worked_tiles(g, pid);
        backlog >= WAVE_MIN_BACKLOG && Self::builder_wave_charge_cover(g, pid, Some(cid)) < backlog
    }

    /// Launch a bounded peacetime wave of 5-charge Builders once `serfdom` or
    /// `public_works` is active and unimproved worked tiles remain uncovered.
    /// Exact no-op while the gene is off.
    pub(super) fn claim_feudalism_builder_wave(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.feudalism_builder_wave_explodes_production
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || plan.strategy == GrandStrategy::Recovery
            || plan.threatened_city.is_some()
            || g.at_war_with_a_major(pid)
            || !Self::builder_charge_bonus_active(g, pid)
        {
            return;
        }
        let cities = g.player_city_ids(pid);
        if cities.len() < 3 {
            return;
        }
        let backlog = BasicAi::unimproved_worked_tiles(g, pid);
        if backlog < WAVE_MIN_BACKLOG {
            return;
        }
        let builder_item = Item::Unit {
            unit: crate::name!("builder"),
        };
        let mut in_training = cities
            .iter()
            .filter(|cid| g.cities[cid].queue.first() == Some(&builder_item))
            .count();
        if in_training >= WAVE_MAX_SIMULTANEOUS_BUILDERS {
            return;
        }
        let mut cover = Self::builder_wave_charge_cover(g, pid, None);
        if cover >= backlog {
            return;
        }
        let per_new = g.builder_charges(pid).max(1) as usize;
        let visible = g.player_vision_frame(pid);
        let mut candidates: Vec<(f64, u32)> = Vec::new();
        for cid in cities {
            let city = &g.cities[&cid];
            if city.queue.first() == Some(&builder_item)
                || !g.can_produce(pid, cid, &builder_item)
                || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
                || Self::city_pressure_with_visibility(g, pid, cid, &visible) > 0.0
                || self.early_settler_floor_holds(g, pid, cid, plan)
                || self.pillaged_repair_item(g, pid, cid).is_some()
                || self.paused_district_finish_item(g, pid, cid).is_some()
            {
                continue;
            }
            if let Some(head) = city.queue.first() {
                let protected_head = matches!(
                    head,
                    Item::Wonder { .. } | Item::Project { .. } | Item::Repair { .. }
                ) || matches!(
                    head,
                    Item::Unit { unit } if matches!(unit.as_str(), "settler" | "builder" | "trader")
                ) || matches!(
                    head,
                    Item::District { district, .. } if g.district_family(*district) == "spaceport"
                ) || matches!(
                    head,
                    Item::Building { building } if g.rules.is_wall(*building)
                ) || self.deterrence_unit_holds(g, pid, head)
                    || self.bound_granary_holds(g, pid, cid, plan, head)
                    || self.idle_route_trader_holds(g, pid, cid, plan, head)
                    || self.opening_monument_holds(g, pid, cid, plan, head)
                    || self.campus_and_library_holds(g, pid, cid, plan, head)
                    || self.near_done_head_holds(g, pid, cid, plan, head)
                    || self.capital_door_defender_holds(g, pid, cid, head)
                    || self.post_peace_defender_holds(g, pid, head)
                    || self.diplo_competition_holds(g, pid, cid, plan, head)
                    || self.every_pad_holds_city(g, pid, cid);
                if protected_head {
                    continue;
                }
            }
            let prod = g.city_yields(cid).production.max(1.0);
            let rem = g.item_remaining_cost_for_city(pid, cid, &builder_item);
            let turns = rem / prod;
            if turns <= WAVE_MAX_BUILD_TURNS {
                candidates.push((turns, cid));
            }
        }
        candidates.sort_by_shared(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let mut claimed = 0usize;
        for (_, cid) in candidates {
            if claimed >= WAVE_MAX_CLAIMS_PER_TURN
                || in_training >= WAVE_MAX_SIMULTANEOUS_BUILDERS
                || cover >= backlog
            {
                break;
            }
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: builder_item.clone(),
                },
            )
            .is_ok()
            {
                claimed += 1;
                in_training += 1;
                cover += per_new;
            }
        }
    }
}

#[cfg(test)]
mod tests;
