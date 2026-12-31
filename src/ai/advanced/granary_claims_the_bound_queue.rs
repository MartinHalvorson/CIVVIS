//! `granary-claims-the-bound-queue`: a city within one of its housing whose
//! Granary it can finish within [`BOUND_GRANARY_MAX_STANDARD`] standard turns
//! puts that Granary at the head of its queue ahead of the controller's
//! routine claims: the deterrent, the worked backlog's Builder, the recon and
//! catch-up claims, and the delegated governor's rescoring. A Settler (which
//! relieves the housing; an idle city with one due is left to the Settler
//! step), Walls, a wonder, a project, the faith defence's Holy Site, Shrine or
//! Temple, a threatened or freshly attacked city, and anything finishing this
//! turn keep their queue; at war with a major a military unit keeps its queue
//! too. Before a barbarian raid, an unwalled city also finishes a nearby
//! defender it has already half trained. The displaced item keeps its progress.
//! In the native Deity duel, a newly idle secondary city at war also leaves
//! room for the existing local raid response to start its quoted Ancient Walls.
//!
//! **Why (2026-10-09 eco3 census, 145 live Emperor GC runs, turns 25-90).**
//! 21,729 city-turns were housing-bound (the host's growth multiplier below
//! 1: 0.5 at one under housing, 0.25 at or over it), and 13,409 of them (62%)
//! had no Granary while one was buildable. They came in 1,092 streaks, median
//! 9 turns, p75 18, p90 29, against a median 5.3 turns (83% within 8) to
//! build the Granary at the city's own Production. What held those queues,
//! by city-turns: Walls under a siege or barbarian alarm 891 (kept), the
//! worked backlog's Builder 757, the religious defence's Holy Site 710, the
//! early Settler floor 683 (kept), near-rival-deterrence 595, the routine
//! Archer 534, Settler 470 (kept) and Monument 442, the founder's second
//! source 421, the sea-scout Galley 377, the Plaza 483 and the research
//! catch-up Campus 387. `housing-bound-city-builds-its-granary` already puts
//! the Granary first in `BasicAi::pick_item`, but those claims run before the
//! delegated governor and take the idle queue first; a deterrent then
//! displaces a Granary in progress (Quito, civvis-20261009T061536Z t46: 15 of
//! 32 built, then 25 turns of Archers and Walls at population 1 of 2).
//!
//! The claim runs after the religious defence and the early Settler floor
//! and before the deterrent, so a due Settler and the faith defence keep
//! their order; the deterrent and the delegated governor's rescoring then
//! leave the claimed Granary alone ([`AdvancedAi::bound_granary_holds`]).
//! Off, nothing runs.

use super::*;

/// The longest the claimed Granary may take, in standard turns (10 live turns
/// at the seat's speed). 83% of the census's Granaries were within 8.
pub(crate) const BOUND_GRANARY_MAX_STANDARD: u32 = 15;

/// The Noviodunum Archer had four Online turns left before the Granary
/// interrupted it. Protect the short finish, not a new training programme.
const RAID_DEFENDER_MAX_STANDARD: u32 = 6;

impl AdvancedAi {
    /// Whether `cid` is housing-bound, unthreatened and short of a Granary it
    /// can build in time; the Granary item when it is. `None` with the gene
    /// off.
    pub(super) fn bound_granary_item(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
    ) -> Option<(Item, f64)> {
        if g.players[pid].counters.contains_key("exp_no_rush")
            || !(self.granary_claims_the_bound_queue || self.large_no_barbarians_planning_game(g))
            || self.recovery_siege_holds_peacetime_claims(g, pid, plan)
        {
            return None;
        }
        let city = &g.cities[&cid];
        if plan.threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
            || (city.pop as f64) + 1.0 < g.city_housing(city)
        {
            return None;
        }
        let granary = BasicAi::civ_building(g, pid, cid, "granary")?;
        let production = g.city_yields(cid).production;
        let turns = g.host_production_turns(cid, &granary).unwrap_or_else(|| {
            let remaining = g.item_cost_for_city(pid, cid, &granary)
                - g.item_invested_production(cid, &granary);
            remaining.max(0.0) / production.max(0.5)
        });
        (turns <= g.standard_duration(BOUND_GRANARY_MAX_STANDARD) as f64)
            .then_some((granary, turns))
    }

    /// Whether `item` at the head of `cid` is the Granary this gene claims and
    /// the city still wants it: the deterrent and the delegated governor's
    /// rescoring leave it alone. Always false with the gene off.
    pub(super) fn bound_granary_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        self.bound_granary_item(g, pid, cid, plan)
            .is_some_and(|(granary, _)| granary == *item)
    }

    /// Whether the queue head `item` may wait for the Granary: not a Settler,
    /// Walls, a wonder, a project or a repair, not the faith defence's Holy
    /// Site, Shrine or Temple, not finishing this turn, and not a military
    /// unit while a major is at war with us or a paid defender close to
    /// completion with barbarians outside an unwalled city.
    #[cfg(test)]
    fn bound_granary_may_defer(
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
        at_major_war: bool,
    ) -> bool {
        Self::bound_granary_may_defer_inner(g, pid, cid, item, at_major_war, false)
    }

    fn bound_granary_may_defer_inner(
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
        at_major_war: bool,
        planning: bool,
    ) -> bool {
        if Self::live_gp_cultural_building_commitment(g, pid, cid, item) {
            return false;
        }
        let invested = g.item_invested_production(cid, item);
        let remaining = g.item_cost_for_city(pid, cid, item) - invested;
        if remaining <= g.city_yields(cid).production {
            return false;
        }
        match item {
            Item::Unit { unit } => {
                if *unit == "settler" {
                    return false;
                }
                match g.rules.units.get(unit) {
                    Some(spec) if spec.class == "military" => {
                        !at_major_war
                            && (matches!(spec.domain.as_deref(), Some("sea" | "air"))
                                || !Self::bound_granary_paid_raid_defender(
                                    g, pid, cid, item, invested, remaining,
                                ))
                    }
                    Some(_) => matches!(unit.as_str(), "builder" | "scout" | "trader"),
                    None => false,
                }
            }
            Item::Building { building } => {
                let core_district_building = planning
                    && g.rules.buildings.get(building).is_some_and(|spec| {
                        matches!(
                            spec.replaces.unwrap_or(*building).as_str(),
                            "library"
                                | "university"
                                | "research_lab"
                                | "amphitheater"
                                | "art_museum"
                                | "archaeological_museum"
                                | "broadcast_center"
                                | "workshop"
                                | "factory"
                                | "market"
                                | "bank"
                        ) || building.as_str().contains("power_plant")
                    });
                !core_district_building
                    && !g.rules.is_wall(*building)
                    && !matches!(building.as_str(), "shrine" | "temple")
                    && g.rules
                        .buildings
                        .get(building)
                        .is_none_or(|spec| spec.district.as_deref() != Some("government_plaza"))
            }
            Item::District { district, .. } => {
                let family = g.district_family(*district);
                let core_specialty = planning
                    && matches!(
                        family.as_str(),
                        "campus"
                            | "theater_square"
                            | "industrial_zone"
                            | "commercial_hub"
                            | "harbor"
                            | "spaceport"
                            | "encampment"
                    );
                !core_specialty
                    && family != crate::name!("aqueduct")
                    && family != crate::name!("holy_site")
                    && family != crate::name!("government_plaza")
            }
            _ => false,
        }
    }

    /// Preserve a half-paid land defender while a visible land barbarian is
    /// at most two tiles from its unwalled city. A scout is a warning too:
    /// in live Deity 20261203T102614Z a scout was next to Noviodunum when
    /// the city swapped 17/30 Archer Production for a Granary. The first
    /// bow hit seven turns later, and the city fell before the restarted
    /// defense could stop the raid. No threat is inferred from fog.
    fn bound_granary_paid_raid_defender(
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
        invested: f64,
        remaining: f64,
    ) -> bool {
        let city = &g.cities[&cid];
        if !invested.is_finite()
            || !remaining.is_finite()
            || remaining <= 0.0
            || invested < remaining
            || g.city_max_wall_hp(city) > 0
        {
            return false;
        }
        let turns = g
            .host_production_turns(cid, item)
            .unwrap_or_else(|| remaining / g.city_yields(cid).production.max(0.5));
        if !turns.is_finite()
            || turns <= 0.0
            || turns > g.standard_duration(RAID_DEFENDER_MAX_STANDARD) as f64
        {
            return false;
        }
        let visible = g.player_vision_frame(pid);
        g.units.values().any(|u| {
            g.players[u.owner].is_barbarian
                && u.hp > 0
                && !g.is_embarked(u)
                && g.wdist_capped(city.pos, u.pos, 2) <= 2
                && g.sees(&visible, u.pos)
                && g.unit_visible_to(u.id, pid)
                && g.rules.units.get(u.kind).is_some_and(|spec| {
                    spec.strength > 0.0 && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                })
        })
    }

    /// Durocortorum's Granary blocked the idle queue on turn 81. The local
    /// raid controller already wanted Ancient Walls, but those only started
    /// on turn 82 and were unfinished when the city fell. Use the same local
    /// alarm and answer as production, not a second military threat model.
    fn bound_granary_yields_to_raid_wall(&self, g: &Game, pid: usize, cid: u32) -> bool {
        let city = &g.cities[&cid];
        let v = &g.victory_conditions;
        if pid != crate::game::MIRRORED_SEAT
            || g.difficulty != "deity"
            || g.map_script != crate::setup::MapScript::Pangaea
            || g.game_speed != crate::setup::GameSpeed::Online
            || !v.domination
            || !v.score
            || v.science
            || v.culture
            || v.religious
            || v.diplomatic
            || g.host_observed.is_empty()
            || crate::mirror::modeled_major_player_count(g) != 2
            || city.is_capital
            || g.observed_city_max_wall_hp.get(&cid) != Some(&0)
            || (self.walls_after_districts && city.districts.is_empty())
        {
            return false;
        }
        let wall = Item::Building {
            building: crate::name!("walls"),
        };
        g.host_production_turns(cid, &wall)
            .is_some_and(|t| t > 0.0 && t < f64::from(g.max_turns.saturating_sub(g.turn)))
            && self.base.barbarian_defense_item(g, pid, cid) == Some(wall)
    }

    /// See the module: every housing-bound city short of a Granary it can
    /// build in time puts it at the head of its queue, idle or over a
    /// deferrable item. Exact no-op with the gene off.
    pub(super) fn claim_bound_granaries(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if g.players[pid].counters.contains_key("exp_no_rush")
            || !(self.granary_claims_the_bound_queue || self.large_no_barbarians_planning_game(g))
        {
            return;
        }
        let at_major_war = g.at_war_with_a_major(pid);
        let city_ids = g.player_city_ids(pid);
        let n_cities = city_ids.len();
        let settlers = self.counts(g, pid).settlers;
        for cid in city_ids {
            let Some((granary, turns)) = self.bound_granary_item(g, pid, cid, plan) else {
                continue;
            };
            let head = g.cities[&cid].queue.first().cloned();
            if head.as_ref() == Some(&granary) {
                continue;
            }
            // Live Game 4: `claim_bound_granaries` runs before
            // `claim_pillaged_repairs`, `claim_paused_district_finishes`,
            // `claim_near_done_work_finishes`, and `claim_domination_monuments`.
            // Leave planning seats to complete ready repairs, paused districts,
            // or cities where `domination-seat-raises-its-culture` would
            // immediately overwrite the Granary on the same frame (Chengdu t47,
            // Changsha t52-54, Shendu t69).
            if self.plays_planning_rules()
                && (self.pillaged_repair_item(g, pid, cid).is_some()
                    || self.paused_district_finish_item(g, pid, cid).is_some()
                    || self.launch_pad_holds_city(g, pid, cid)
                    || self.campus_and_library_will_reclaim(g, pid, cid, plan, &granary)
                    || (self.endgame_army_clock(g, pid).is_none()
                        && !self.early_settler_floor_holds(g, pid, cid, plan)
                        && self
                            .domination_monument_item(g, pid, cid, plan)
                            .is_some_and(|(_, _, army)| {
                                self.domination_monument_passes(g, pid, cid, &granary, army)
                                    .is_some()
                            })))
            {
                continue;
            }
            match &head {
                Some(item) => {
                    let near_done_head = self.plays_planning_rules()
                        && self.near_done_work_finishes
                        && plan.strategy != GrandStrategy::Recovery
                        && plan.threatened_city != Some(cid)
                        && !(g.cities[&cid].last_attacked > 0
                            && g.turn.saturating_sub(g.cities[&cid].last_attacked) <= 4)
                        && g.item_invested_production(cid, item) > 0.0
                        && {
                            let rem_turns = self.production_build_turns(g, pid, cid, item);
                            rem_turns.is_finite()
                                && rem_turns <= super::near_done_work_finishes::NEAR_DONE_MAX_TURNS
                        };
                    if near_done_head
                        || (self.plays_planning_rules()
                            && (self.capital_door_defender_holds(g, pid, cid, item)
                                || self.post_peace_defender_holds(g, pid, item)
                                || self.keep_royal_society_launch_item(g, pid, cid, item)
                                || self.stuck_trade_slot_market_holds(g, pid, cid, plan, item)))
                        || self.charting_hull_holds(g, pid, cid, plan, item)
                        || self.first_capital_training_holds(g, pid, cid, item)
                        // `campus-and-library-before-the-claims`: its first
                        // Campus, Library or University goes first.
                        || self.campus_and_library_holds(g, pid, cid, plan, item)
                        // `domination-seat-raises-its-culture`: its Monument
                        // goes first.
                        || self.domination_monument_holds(g, pid, cid, plan, item)
                        // `monument-first`: so does the Monument the city
                        // opened on.
                        || self.opening_monument_holds(g, pid, cid, plan, item)
                        // `science-road-builds-its-eurekas`: keep a short
                        // Science-road Eureka build instead of displacing it on
                        // the next frame.
                        || self.science_road_build_holds(g, pid, cid, plan, item)
                        // `backlog-builder-takes-the-queue`: so does the
                        // Builder this Granary has just waited for.
                        || (self.backlog_builder_holds(g, pid, cid, plan, item)
                            && BasicAi::granary_waits_for_the_builder(
                                g,
                                pid,
                                cid,
                                &granary,
                                g.builder_charges(pid).max(1),
                            ))
                        || !Self::bound_granary_may_defer_inner(
                            g,
                            pid,
                            cid,
                            item,
                            at_major_war,
                            self.plays_planning_rules(),
                        )
                    {
                        continue;
                    }
                }
                // An idle bound city with a Settler due leaves its queue to
                // the Settler step: the Settler relieves the housing too, and
                // the city count is what the gate reads.
                None => {
                    if self.base.settler_due(g, pid, cid, n_cities, settlers)
                        || (at_major_war && self.bound_granary_yields_to_raid_wall(g, pid, cid))
                    {
                        continue;
                    }
                }
            }
            let (name, pop, housing) = {
                let city = &g.cities[&cid];
                (city.name.clone(), city.pop, g.city_housing(city))
            };
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: granary,
                },
            )
            .is_ok()
            {
                think!(self.journal(), Cities, Decision,
                       "{name} claims its Granary at its housing";
                       "granary-claims-the-bound-queue: population {pop} against housing \
                        {housing:.0}, {turns:.1} turns, ahead of {}",
                       head.map_or_else(|| "an idle queue".to_string(), |item| format!(
                           "{} (it keeps its progress)", Self::plain_item(&item))));
            }
        }
    }
}

#[cfg(test)]
mod tests;
