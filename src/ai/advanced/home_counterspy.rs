//! A Spy goes to guard our own Spaceport.
//!
//! A Science seat keeps one Spy at home on Counterspy, but only a Spy that
//! already stood in the Spaceport's city was ever given the post: nothing sent
//! one there. In the filmed game `rhai5-ffa-20261225T120025Z` seat 2 finished
//! its pad on turn 127, a new Spy stood idle in another of its cities on turn
//! 129 and left for a rival's, and on turn 142 an Inca Spy pillaged the pad
//! with the Moon Landing at 521 of 750. The pad was out until turn 147.
//!
//! In the Hot Seat games against RHAI v5 of 2026-12-17 to 25, 21 seats had a
//! Spaceport and six ever had a Counterspy at it. A pad with one was pillaged
//! on 3 of 265 turns, a pad without on 12 of 561. All five Disrupt Rocketry
//! missions the host reported against our pads, three of them successful, met
//! no Spy of ours.
//!
//! While the seat plays for Science and no Spy of ours holds or travels to a
//! city of ours with a Spaceport, one idle Spy goes to such a city, the one
//! building for the space race first. A Spy at home goes before one abroad,
//! and a Spy in a space racer's city is left to its disruption. The home
//! Counterspy order in `advanced/diplomacy.rs` then keeps it there.
//!
//! Live Game 5 (`rhai5-ffa-20261227T140851Z` seat 5 Khmer, turns 173–195)
//! exposed the remaining gap: when we lead the Space Race (no rival has
//! Rocketry yet, so `science-denial-trains-spies` stands down) and existing
//! Spies are busy or captured abroad, nothing claimed a city queue to train
//! a home Counterspy even with open Spy capacity. Angkor Wat stood unguarded
//! for 15 turns until Gaul's Spy ran Disrupt Rocketry on turn 188, pillaging
//! the launch pad during Mars Colony. Under `plays_planning_rules()`,
//! `claim_queue_for_spaceport_guard` trains one Counterspy in the fastest safe
//! non-Spaceport city whenever a standing Spaceport is uncovered, no idle Spy
//! can take the post, and Spy capacity is open.

use super::*;

/// Turns since a city was last attacked under which it keeps its queue.
const GUARD_SPY_ATTACK_MEMORY: u32 = 4;

impl AdvancedAi {
    /// Whether this seat should keep home Counterspies protecting its Spaceports.
    /// On large No-Barbarians planning boards, committed Space Race seats keep
    /// guarding their pads even during brief Recovery turns.
    pub(super) fn spaceport_guard_active(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        g.victory_conditions.science
            && (plan.strategy == GrandStrategy::Science
                || (self.large_no_barbarians_planning_game(g)
                    && self.science_endgame_lane_committed(g, pid)))
    }

    /// How many distinct standing Spaceports should have a home Counterspy.
    /// Multi-Spaceport empires on large No-Barbarians boards guard up to two
    /// pads once at least three Spy slots/agents are available, keeping room
    /// for offensive Disrupt Rocketry abroad.
    pub(super) fn desired_spaceport_guard_count(
        &self,
        g: &Game,
        pad_count: usize,
        spy_pool: usize,
    ) -> usize {
        if pad_count == 0 {
            return 0;
        }
        if self.large_no_barbarians_planning_game(g) && pad_count >= 2 && spy_pool >= 3 {
            pad_count.min(2)
        } else {
            1
        }
    }

    /// Whether our Science seat holds at least one standing Spaceport that still
    /// needs a home Counterspy, has no idle Spy ready to take the post, and
    /// still has open Spy capacity.
    pub(super) fn needs_spaceport_guard_spy(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || !self.spaceport_guard_active(g, pid, plan)
            || self.spy_losses_pause_training(g)
        {
            return false;
        }
        let capacity = g.spy_capacity(pid).max(0) as usize;
        if capacity == 0 || g.spy_agents(pid) >= capacity {
            return false;
        }
        let pads: Vec<u32> = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| Self::holds_a_spaceport(g, *cid))
            .collect();
        let covered = pads
            .iter()
            .filter(|cid| Self::spy_post_is_covered(g, pid, **cid))
            .count();
        let desired = self.desired_spaceport_guard_count(g, pads.len(), capacity);
        if pads.is_empty() || covered >= desired {
            return false;
        }
        // If an idle Spy is already available to take the post this turn,
        // let `spaceport_guard_post` move it instead of training another.
        let racers = self.denial_spy_racers(g, pid);
        self.spaceport_guard_post(g, pid, plan, &racers).is_none()
    }

    /// Keep a running home Counterspy at the head of its queue while a
    /// standing Spaceport remains uncovered and Spy capacity is still open.
    pub(super) fn spaceport_guard_spy_committed(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        if !matches!(item, Item::Unit { unit } if unit == "spy")
            || !self.needs_spaceport_guard_spy(g, pid, plan)
        {
            return false;
        }
        let Some(city) = g.cities.get(&cid).filter(|city| city.owner == pid) else {
            return false;
        };
        city.queue.first() == Some(item)
            && plan.threatened_city != Some(cid)
            && !(city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= GUARD_SPY_ATTACK_MEMORY)
            && Self::production_commitment_is_legal(g, pid, cid, item)
    }

    /// Claim one safe non-Spaceport city queue for a home Counterspy when a
    /// standing Spaceport is uncovered, no idle Spy can take the post, no Spy
    /// is already queued, and Spy capacity is open.
    pub(super) fn claim_queue_for_spaceport_guard(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.needs_spaceport_guard_spy(g, pid, plan) {
            return;
        }
        let spy = Item::Unit {
            unit: crate::name!("spy"),
        };
        let city_ids = g.player_city_ids(pid);
        if city_ids
            .iter()
            .any(|cid| g.cities[cid].queue.contains(&spy))
        {
            return;
        }
        let best = city_ids
            .into_iter()
            .filter(|cid| {
                let city = &g.cities[cid];
                let attacked = city.last_attacked > 0
                    && g.turn.saturating_sub(city.last_attacked) <= GUARD_SPY_ATTACK_MEMORY;
                let busy_with_space = Self::holds_a_spaceport(g, *cid)
                    || Self::city_has_spaceport_foundation(g, *cid)
                    || city.queue.iter().any(|item| {
                        Self::space_race_item(g, item)
                            || matches!(
                                item,
                                Item::District { district, .. }
                                    if g.district_family(*district) == "spaceport"
                            )
                    });
                let head_ok = city.queue.first().is_none_or(|head| {
                    Self::spy_displaces(g, head)
                        && !matches!(head, Item::Unit { unit } if *unit == "builder")
                });
                plan.threatened_city != Some(*cid)
                    && !attacked
                    && !busy_with_space
                    && head_ok
                    && g.can_produce(pid, *cid, &spy)
            })
            .max_by(|a, b| {
                g.city_yields(*a)
                    .production
                    .total_cmp(&g.city_yields(*b).production)
                    .then_with(|| b.cmp(a))
            });
        let Some(city) = best else {
            return;
        };
        let production = g.city_yields(city).production;
        let city_name = g.cities[&city].name.clone();
        if g.apply(pid, &Action::Produce { city, item: spy }).is_ok() {
            think!(self.journal(), Military, Decision,
                "{city_name} trains a Counterspy to guard our Spaceport";
                "home-counterspy: standing Spaceport has no Spy covering it and Spy capacity is open ({production:.0} Production a turn here)");
        }
    }

    /// The Spy to send home and the Spaceport city it guards.
    pub(super) fn spaceport_guard_post(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        racers: &BTreeSet<usize>,
    ) -> Option<(u32, u32)> {
        if !self.spaceport_guard_active(g, pid, plan) {
            return None;
        }
        let pads: Vec<u32> = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| Self::holds_a_spaceport(g, *cid))
            .collect();
        let covered = pads
            .iter()
            .filter(|cid| Self::spy_post_is_covered(g, pid, **cid))
            .count();
        let desired = self.desired_spaceport_guard_count(g, pads.len(), g.spy_agents(pid));
        if pads.is_empty() || covered >= desired {
            return None;
        }
        let post = pads
            .into_iter()
            .filter(|cid| !Self::spy_post_is_covered(g, pid, *cid))
            .max_by_key(|cid| {
                let city = &g.cities[cid];
                let races = city
                    .queue
                    .first()
                    .is_some_and(|item| Self::space_race_item(g, item));
                (races, city.pop, std::cmp::Reverse(*cid))
            })?;
        let owner_of_post = |spy: &crate::game::Spy| {
            spy.city
                .and_then(|city| g.cities.get(&city))
                .map(|city| city.owner)
        };
        let spy_busy = |agent: &crate::game::Spy| {
            agent.mission.is_some()
                || (self.spy_mission_patience && self.spy_orders_until.contains_key(&agent.id))
                || g.host_unit_facts
                    .get(&agent.id)
                    .is_some_and(|facts| facts.spy_operation.is_some())
        };
        let spy = g
            .spies
            .values()
            .filter(|spy| {
                spy.owner == pid
                    && spy.captured_by.is_none()
                    && spy.ready_turn <= g.turn
                    && !spy_busy(spy)
                    // Never pull the sole Counterspy holding another pad; a
                    // spare second Spy in an already-covered pad city remains
                    // free to cover an unguarded Spaceport.
                    && spy.city.is_none_or(|city| {
                        !(g.cities.get(&city).is_some_and(|c| c.owner == pid)
                            && Self::holds_a_spaceport(g, city))
                            || g.spies.values().any(|other| {
                                other.owner == pid
                                    && other.captured_by.is_none()
                                    && other.id != spy.id
                                    && other.city == Some(city)
                                    && (spy_busy(other) || other.id < spy.id)
                            })
                    })
                    && owner_of_post(spy).is_none_or(|owner| !racers.contains(&owner))
            })
            .min_by_key(|spy| (owner_of_post(spy) != Some(pid), spy.id))?;
        Some((spy.id, post))
    }

    /// Aksu and Stirling repaired their pads in one turn, but each guard
    /// took a 50-turn post too far away to defend the restored pad. With
    /// no adjacent post, leave the Spy free for the next host menu only
    /// while the one-turn repair is underway or first in an idle city.
    /// Do not start mission patience for a Spy given no mission.
    pub(super) fn guard_awaits_pad_repair(&self, g: &Game, spy: u32, cid: u32, pad: Pos) -> bool {
        let Some(district) = g.map.tiles[&pad].district else {
            return false;
        };
        let offer = Item::District { district, pos: pad };
        if g.host_production_turns(cid, &offer) != Some(1.0)
            || g.spy_promotion_effect(&g.spies[&spy], "counterspy_entire_city") > 0.0
        {
            return false;
        }
        let repair = Item::Repair {
            repair: crate::name!("district"),
            pos: pad,
        };
        let city = &g.cities[&cid];
        match city.queue.first() {
            Some(head) => head == &repair,
            None => self.pillaged_repair_item(g, city.owner, cid) == Some(repair),
        }
    }

    /// Whether a city holds a Spaceport of any civilization's kind.
    pub(super) fn holds_a_spaceport(g: &Game, cid: u32) -> bool {
        g.cities.get(&cid).is_some_and(|city| {
            city.districts
                .keys()
                .any(|district| g.district_family(*district) == "spaceport")
        })
    }

    /// Target Spy count for planning-seat Spaceport denial when Spy-routing
    /// denial genes are active but `science-denial-trains-spies` is off.
    /// Reads strictly public information: explored rival Spaceports, public
    /// World Rankings launch stages, world era, and public tech counts.
    pub(super) fn planning_space_denial_spy_target(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> usize {
        if !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || !self.deny_leaders
            || !g.victory_conditions.science
            || self.science_denial_trains_spies
            || self.spy_losses_pause_training(g)
            || plan.strategy == GrandStrategy::Recovery
            || !(self.racer_keeps_the_spies
                || self.science_denial_every_pad
                || self.science_threat_denial
                || self.denial_spies_fill_every_slot_3
                || self.large_no_barbarians_planning_game(g))
        {
            return 0;
        }
        let capacity = g.spy_capacity(pid).max(0) as usize;
        if capacity == 0 {
            return 0;
        }
        let explored = &g.players[pid].explored;
        let my_techs = g.players[pid].techs.len();
        let mut seen_pads = 0usize;
        let mut any_launched = false;
        let mut rival_leads_techs = false;
        for rival in &g.players {
            if rival.id == pid
                || !rival.alive
                || !rival.is_major()
                || g.shares_the_win(pid, rival.id)
                || !g.has_met(pid, rival.id)
            {
                continue;
            }
            if Self::science_denial_stages(g, rival.id) >= 1 {
                any_launched = true;
            }
            if rival.techs.len() >= my_techs.saturating_add(4) {
                rival_leads_techs = true;
            }
            for cid in g.player_city_ids(rival.id) {
                seen_pads += g.cities[&cid]
                    .districts
                    .iter()
                    .filter(|(district, pos)| {
                        g.district_family(**district) == "spaceport" && explored.contains(pos)
                    })
                    .count();
            }
        }
        let religion_seat = self.active_victory_target(g) == Some(VictoryTarget::Religion);
        if religion_seat {
            return if any_launched {
                capacity.min(seen_pads.max(1) + 1)
            } else {
                0
            };
        }
        if seen_pads > 0 || any_launched {
            capacity.min(seen_pads.max(1) + 1)
        } else if g.world_era >= 6 && rival_leads_techs {
            capacity.min(1)
        } else {
            0
        }
    }

    /// Keep a running planning Spaceport-denial Spy at the head of its queue
    /// while our Spy count remains below the planning denial target.
    pub(super) fn planning_space_denial_spy_committed(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        if !matches!(item, Item::Unit { unit } if unit == "spy") {
            return false;
        }
        let wanted = self.planning_space_denial_spy_target(g, pid, plan);
        if wanted == 0 || g.spy_agents(pid) >= wanted {
            return false;
        }
        let Some(city) = g.cities.get(&cid).filter(|city| city.owner == pid) else {
            return false;
        };
        city.queue.first() == Some(item)
            && plan.threatened_city != Some(cid)
            && !(city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= GUARD_SPY_ATTACK_MEMORY)
            && Self::production_commitment_is_legal(g, pid, cid, item)
    }

    /// Claim one safe non-Spaceport city queue to train a Spaceport-denial Spy
    /// when Spy-routing denial genes are active on a planning seat. Trains one
    /// Spy at a time in the fastest eligible city so Spies reach rival pads and
    /// finish Gain Sources ahead of Exoplanet launches.
    pub(super) fn claim_planning_space_denial_spy(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        let wanted = self.planning_space_denial_spy_target(g, pid, plan);
        if wanted == 0 || g.spy_agents(pid) >= wanted {
            return;
        }
        let spy = Item::Unit {
            unit: crate::name!("spy"),
        };
        let city_ids = g.player_city_ids(pid);
        if city_ids
            .iter()
            .any(|cid| g.cities[cid].queue.contains(&spy))
        {
            return;
        }
        let active_race = g.players.iter().any(|rival| {
            rival.id != pid
                && rival.alive
                && rival.is_major()
                && !g.shares_the_win(pid, rival.id)
                && g.has_met(pid, rival.id)
                && (Self::science_denial_stages(g, rival.id) >= 1
                    || g.player_city_ids(rival.id).into_iter().any(|cid| {
                        g.cities[&cid].districts.iter().any(|(district, pos)| {
                            g.district_family(*district) == "spaceport"
                                && g.players[pid].explored.contains(pos)
                        })
                    }))
        });
        let max_turns = if active_race {
            f64::INFINITY
        } else {
            g.game_speed.scale(30.0).max(15.0)
        };
        let culture_aim = self.active_victory_target(g) == Some(VictoryTarget::Culture)
            || plan.strategy == GrandStrategy::Culture;
        let religion_aim = self.active_victory_target(g) == Some(VictoryTarget::Religion)
            || plan.strategy == GrandStrategy::Religion;
        let mut best: Option<(f64, f64, u32)> = None;
        for cid in city_ids {
            let city = &g.cities[&cid];
            let attacked = city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= GUARD_SPY_ATTACK_MEMORY;
            if plan.threatened_city == Some(cid)
                || attacked
                || Self::city_has_spaceport_commitment(g, cid)
                || city.queue.iter().any(|item| Self::space_race_item(g, item))
                || self.pillaged_repair_item(g, pid, cid).is_some()
                || self.paused_district_finish_item(g, pid, cid).is_some()
                || !g.can_produce(pid, cid, &spy)
            {
                continue;
            }
            let head_protected = city.queue.first().is_some_and(|head| {
                !Self::spy_displaces(g, head)
                    || self.near_done_head_holds(g, pid, cid, plan, head)
                    || self.capital_door_defender_holds(g, pid, cid, head)
                    || self.post_peace_defender_holds(g, pid, head)
                    || match head {
                        Item::Unit { unit } => {
                            *unit == "builder"
                                || (religion_aim
                                    && g.rules
                                        .units
                                        .get(unit)
                                        .is_some_and(|spec| spec.class == "religious"))
                        }
                        Item::District { district, .. } => {
                            let fam = g.district_family(*district);
                            (culture_aim && fam == "theater_square")
                                || (religion_aim && fam == "holy_site")
                        }
                        Item::Building { building } => {
                            let spec = g.rules.buildings.get_interned(*building);
                            let base = spec
                                .and_then(|s| s.replaces.as_deref())
                                .unwrap_or(building.as_str());
                            matches!(
                                base,
                                "research_lab"
                                    | "factory"
                                    | "coal_power_plant"
                                    | "oil_power_plant"
                                    | "nuclear_power_plant"
                                    | "royal_society"
                            ) || (culture_aim
                                && spec.is_some_and(|spec| {
                                    spec.district.as_deref() == Some("theater_square")
                                        || !spec.great_work_slots.is_empty()
                                }))
                                || (religion_aim
                                    && spec.is_some_and(|spec| {
                                        spec.district.as_deref() == Some("holy_site")
                                    }))
                        }
                        _ => false,
                    }
            });
            if head_protected {
                continue;
            }
            let prod = g.city_yields(cid).production.max(0.5);
            let turns = g
                .host_production_turns(cid, &spy)
                .unwrap_or_else(|| g.item_remaining_cost_for_city(pid, cid, &spy) / prod);
            if turns <= max_turns
                && best.as_ref().is_none_or(|(bt, bp, bc)| {
                    turns
                        .total_cmp(bt)
                        .then_with(|| bp.total_cmp(&prod))
                        .then_with(|| cid.cmp(bc))
                        == std::cmp::Ordering::Less
                })
            {
                best = Some((turns, prod, cid));
            }
        }
        let Some((turns, _, city)) = best else {
            return;
        };
        let city_name = g.cities[&city].name.clone();
        let held = g.spy_agents(pid);
        if g.apply(pid, &Action::Produce { city, item: spy }).is_ok() {
            think!(self.journal(), Military, Decision,
                "{city_name} trains a Spy for Spaceport denial ({held}/{wanted})";
                "planning-spaceport-spy-denial: {turns:.1} turns to train");
        }
    }
}

#[cfg(test)]
mod tests;
