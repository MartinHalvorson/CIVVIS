//! `launch-pad-holds-its-queue`: the empire's unfinished first Spaceport goes
//! back to the head of its city's queue after every ordinary writer and claim,
//! and the Spy trainer looks for another city.
//!
//! `launch-pad-keeps-its-rung` (live) prices the placed pad at the first-pad
//! rung again and resumes it ahead of the delegated governor's economy steps.
//! The claims that run outside those steps still take the queue, and the Spy
//! trainer picks the top-Production city, which is the launch city.
//! `science_denial_trains_spies` counts any district at the head as routine
//! work a Spy may displace, the pad included.
//!
//! Live King, 2026-11-01, the pad city's queue between the pad's placement
//! and its finish:
//! - civvis-20261101T085353Z (Religion): Mbwila placed the pad at t175 and
//!   left it at t180 for a Spy ("science-denial-trains-spies: 3 held and 0
//!   queued against 4 needed; 68 Production a turn here"), then a reactor
//!   conversion, a Modern AT for the air surge and Campus Research Grants.
//!   It was back on the pad only from t195, by the Great Person activation
//!   path, and finished at t206: 32 turns for a 900-point pad at 50-69 a turn.
//!   The Earth Satellite landed at 215 against Khmer's 177.
//! - civvis-20261101T081602Z (Culture): Rome placed the pad at t191 and
//!   trained Spies from t193 on; no Earth Satellite by the loss at 241.
//! - civvis-20261101T091422Z-cont5 (Culture, with `launch-pad-keeps-its-rung`):
//!   Jönköping held 811 of 900 at t203 when it trained a Spy against Rome's
//!   space race; `paused-district-finishes` brought the pad back at t205.
//! - civvis-20261101T063953Z (Culture): Stirling had worked its pad at 34 a
//!   turn from t193 when a Neighborhood took the queue at t215; the pad never
//!   finished.
//!
//! While no pad of ours stands, the city carrying the first one
//! (`unfinished_launch_pad_site`) has that pad put back at the
//! head of its queue. It runs after every ordinary writer and claim and
//! before the surprise-defence, declaration and loyalty handoffs, which keep
//! the last word. Not when the city is the plan's threatened city, was
//! attacked in the last `PAD_HOLD_ATTACK_MEMORY` turns, or can be struck
//! next turn, and not over a head item the host finishes this turn. The Spy
//! trainer skips that city, so the Spy is trained in the next-best one rather
//! than queued in the pad city and never finished. A second pad gains
//! nothing, and the hold ends once a pad stands.
//!
//! A seat presently racing Science also protects paid work on its first
//! placed pad without the wider gene. Native Egypt parked 441 Production
//! and six turns of remaining work for a Spy at Thebes. The satellite's
//! global sight did not arrive until turn 165, 36 turns after the Inca's
//! first launch. An unstarted pad, an emergency, or a known deadline before
//! the pad can even launch the satellite is not a reason to tie up the city.

use super::*;

/// Turns since the pad city was last attacked under which the hold leaves the
/// queue to the defence. The Spy claim's memory.
pub(super) const PAD_HOLD_ATTACK_MEMORY: u32 = 4;

impl AdvancedAi {
    fn launch_pad_holds_its_queue_on(&self, g: &Game) -> bool {
        self.launch_pad_holds_its_queue || self.large_no_barbarians_planning_game(g)
    }

    /// Whether `cid` carries a first pad that the Spy trainers leave alone.
    pub(super) fn launch_pad_holds_city(&self, g: &Game, pid: usize, cid: u32) -> bool {
        let first = Self::city_has_spaceport_commitment(g, cid)
            && if self.launch_pad_holds_its_queue_on(g) && !self.committed_first_launch_race(g, pid)
            {
                Self::unfinished_launch_pad_site(g, pid) == Some(cid)
            } else {
                self.launch_pad_hold(g, pid)
                    .is_some_and(|(city, _)| city == cid)
            };
        // Later pads still use their original gate and retained-city rule.
        first || self.every_pad_holds_city(g, pid, cid)
    }

    fn first_launch_pad_item(g: &Game, pid: usize) -> Option<(u32, Item)> {
        let cid = Self::unfinished_launch_pad_site(g, pid)?;
        let city = g.cities.get(&cid)?;
        let queued = city.queue.iter().find(|item| {
            matches!(item, Item::District { district, .. } if g.district_family(*district) == "spaceport")
        });
        let item = queued.cloned().or_else(|| {
            city.owned_tiles.iter().find_map(|pos| {
                let foundation = g.map.tiles.get(pos)?.district_foundation.as_ref()?;
                (g.district_family(foundation.district) == "spaceport").then_some(Item::District {
                    district: foundation.district,
                    pos: *pos,
                })
            })
        })?;
        Some((cid, item))
    }

    fn committed_first_launch_race(&self, g: &Game, pid: usize) -> bool {
        self.victory_planning
            && g.victory_conditions.science
            && !g.players[pid]
                .science_projects
                .contains("launch_earth_satellite")
            && (self.raced_target() == Some(VictoryTarget::Science) || self.space_race_lane(g, pid))
    }

    fn paid_spaceport_foundation(g: &Game, cid: u32, pad: &Item) -> bool {
        let Item::District { district, pos } = pad else {
            return false;
        };
        g.item_invested_production(cid, pad) > 0.0
            && g.map.get(*pos).is_some_and(|tile| {
                tile.owner_city == Some(cid)
                    && tile
                        .district_foundation
                        .as_ref()
                        .is_some_and(|foundation| foundation.district == *district)
            })
    }

    /// If our very first launch cannot happen before an observed deadline,
    /// free the city for other responses, including training a denial Spy.
    fn first_launch_beats_the_deadline(g: &Game, pid: usize, cid: u32, pad: &Item) -> bool {
        let pad_turns = g
            .host_production_turns(cid, pad)
            .filter(|turns| turns.is_finite() && *turns > 0.0)
            .unwrap_or_else(|| Self::science_project_build_turns(g, pid, cid, pad));
        let satellite = Item::Project {
            project: crate::name!("launch_earth_satellite"),
        };
        let first_launch_turns =
            pad_turns.ceil() + Self::science_project_build_turns(g, pid, cid, &satellite).ceil();
        let game_limit = if g.max_turns == 0 {
            f64::INFINITY
        } else {
            f64::from(g.max_turns.saturating_sub(g.turn))
        };
        let horizon = g
            .players
            .iter()
            .filter(|rival| {
                rival.id != pid
                    && rival.alive
                    && rival.is_major()
                    && !g.shares_the_win(pid, rival.id)
                    && g.has_met(pid, rival.id)
            })
            .filter_map(|rival| Self::science_expedition_clock(g, rival.id))
            .fold(game_limit, f64::min);
        first_launch_turns.is_finite() && first_launch_turns < horizon
    }

    /// Preserve an actual investment in Science, or the wider placement
    /// protection with its opt-in. A Science seat respects its deadline
    /// even with the wider gene armed.
    pub(super) fn launch_pad_hold(&self, g: &Game, pid: usize) -> Option<(u32, Item)> {
        if self.base.minor || self.base.barb {
            return None;
        }
        let race = self.committed_first_launch_race(g, pid);
        let armed = self.launch_pad_holds_its_queue_on(g);
        if !race && !armed {
            return None;
        }
        let (cid, item) = Self::first_launch_pad_item(g, pid)?;
        (g.can_produce(pid, cid, &item)
            && (armed || Self::paid_spaceport_foundation(g, cid, &item))
            && (!race || Self::first_launch_beats_the_deadline(g, pid, cid, &item)))
        .then_some((cid, item))
    }

    /// See the module: put the first pad back at the head of its city's
    /// queue while the city is free to finish its launch site.
    pub(super) fn claim_launch_pad_holds_its_queue(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if let Some((cid, pad)) = self.launch_pad_hold(g, pid) {
            let city = &g.cities[&cid];
            let displaced = city.queue.first().cloned();
            let attacked = city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= PAD_HOLD_ATTACK_MEMORY;
            let finishing = displaced.as_ref().is_some_and(|head| {
                g.host_production_turns(cid, head)
                    .is_some_and(|turns| turns.is_finite() && turns > 0.0 && turns <= 1.0)
            });
            // Never overwrite an active defensive build (repair_outer_defenses,
            // Walls, or a defender in an under-fire city) with the Spaceport
            // (prevents same-turn thrash between Spaceport hold and besieged-
            // city repair/defender claims).
            let under_fire_or_defending = self.plays_planning_rules()
                && displaced.as_ref().is_some_and(|head| match head {
                    Item::Project { project } if project == "repair_outer_defenses" => true,
                    Item::Building { building } if g.rules.is_wall(*building) => true,
                    _ => {
                        Self::active_queue_is_defensive(g, head)
                            && self.city_under_fire_for_the_hold(g, pid, cid)
                    }
                });
            if displaced.as_ref() != Some(&pad)
                && plan.threatened_city != Some(cid)
                && !attacked
                && !finishing
                && !under_fire_or_defending
                && !Self::imminent_city_attack(g, pid, cid, &g.player_vision_frame(pid))
            {
                let turns = g
                    .host_production_turns(cid, &pad)
                    .filter(|turns| turns.is_finite() && *turns > 0.0);
                if g.apply(
                    pid,
                    &Action::Produce {
                        city: cid,
                        item: pad.clone(),
                    },
                )
                .is_ok()
                {
                    let waits = displaced.map_or_else(
                        || "an empty queue".to_string(),
                        |item| Self::plain_item(&item),
                    );
                    let turns =
                        turns.map_or_else(|| "unquoted".to_string(), |turns| format!("{turns:.0}"));
                    let rule = if self.launch_pad_holds_its_queue {
                        "launch-pad-holds-its-queue"
                    } else {
                        "paid Science launch pad"
                    };
                    think!(self.journal(), Economy, Decision,
                        "{} keeps its Spaceport at the head", g.cities[&cid].name;
                        "{rule}: the empire's first pad, {turns} host turn(s) left; {waits} waits");
                }
            }
        }
        self.redirect_science_waste_queues(g, pid, plan);
        self.x_sprint(g, pid, plan);
    }

    /// Whether a freshly queued (`invested == 0`) head item chosen by the
    /// delegated governor on an assigned driving Science seat is a Coal-
    /// draining non-Lab building (Stock Exchange, redundant non-launch Factory,
    /// Broadcast Center, Stadium, Airport, etc.) that would cannibalize Coal
    /// Power away from Research Labs.
    fn is_science_power_drain_head(
        g: &Game,
        pid: usize,
        cid: u32,
        launch_city: Option<u32>,
        head: &Item,
    ) -> bool {
        if g.item_invested_production(cid, head) > 0.0 {
            return false;
        }
        let Item::Building { building } = head else {
            return false;
        };
        let Some(spec) = g.rules.buildings.get_interned(*building) else {
            return false;
        };
        let base = spec.replaces.unwrap_or(*building);
        if base == "research_lab" {
            return false;
        }
        if base == "factory" {
            return launch_city != Some(cid) && Self::factory_new_reach(g, pid, cid) == 0;
        }
        spec.power > 0.0
    }

    /// Post-delegated Power-drain blocker for an assigned driving Science seat:
    /// runs AFTER `delegated_cities` and BEFORE every defense handoff. Only
    /// intercepts freshly queued Coal-draining non-Lab buildings (Stock
    /// Exchanges, redundant non-launch Factories, etc.) and swaps them for a
    /// missing Campus building, fuelled Power Plant, Industrial Zone Logistics
    /// for a dark Research Lab, or Campus Research Grants.
    fn redirect_science_waste_queues(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.science_drive_active()
            || self.victory_target != Some(VictoryTarget::Science)
            || plan.strategy == GrandStrategy::Recovery
            || self.base.minor
            || self.base.barb
        {
            return;
        }
        let cities = g.player_city_ids(pid);
        if cities.len() < 3 {
            return;
        }
        let player = &g.players[pid];
        let has_industrialization = player.techs.contains(&crate::name!("industrialization"));
        let has_rocketry = player.techs.contains(&crate::name!("rocketry"));
        let crg_open = has_industrialization || g.turn >= g.standard_duration(165);
        let coal_available = g.strategic_resource_rate(pid, "coal") > 0.0
            || g.strategic_stockpile(pid, crate::name!("coal")) >= 4.0;
        let oil_available = g.strategic_resource_rate(pid, "oil") > 0.0
            || g.strategic_stockpile(pid, crate::name!("oil")) >= 4.0;
        let uranium_available = g.strategic_resource_rate(pid, "uranium") > 0.0
            || g.strategic_stockpile(pid, crate::name!("uranium")) >= 4.0;
        let at_major_war = g.at_war_with_a_major(pid);
        let launch_city = self.science_drive_launch_city(g, pid);
        let iz_logistics = Item::Project {
            project: crate::name!("industrial_zone_logistics"),
        };
        let crg_item = Item::Project {
            project: crate::name!("campus_research_grants"),
        };
        for cid in cities {
            let city = &g.cities[&cid];
            if plan.threatened_city == Some(cid)
                || (city.last_attacked > 0
                    && g.turn.saturating_sub(city.last_attacked) <= PAD_HOLD_ATTACK_MEMORY)
            {
                continue;
            }
            let Some(head) = city.queue.first().cloned() else {
                continue;
            };
            if !Self::is_science_power_drain_head(g, pid, cid, launch_city, &head) {
                continue;
            }
            // 1. Missing Campus building (Library -> University -> Research Lab).
            if let Some(campus_bldg) = BasicAi::campus_building_item(g, pid, cid) {
                if g.can_produce(pid, cid, &campus_bldg)
                    && g.apply(
                        pid,
                        &Action::Produce {
                            city: cid,
                            item: campus_bldg,
                        },
                    )
                    .is_ok()
                {
                    continue;
                }
            }
            // 2. Fuelled Power Plant (Coal -> Oil -> Nuclear) for dark Labs/Factories.
            let iz_adj_high = g.cities[&cid]
                .districts
                .iter()
                .find(|(d, _)| g.district_family(**d) == "industrial_zone")
                .is_some_and(|(&d, &pos)| g.district_yields(d, pos).production >= 2.0);
            if Self::plant_new_power(g, pid, cid) > 0 || (coal_available && iz_adj_high) {
                let plant = [
                    (coal_available, "coal_power_plant"),
                    (oil_available, "oil_power_plant"),
                    (uranium_available, "nuclear_power_plant"),
                ]
                .into_iter()
                .find_map(|(has_fuel, building)| {
                    (has_fuel && !self.diplomatic_lane_refuses_fossil_power(building))
                        .then(|| BasicAi::civ_building(g, pid, cid, building))
                        .flatten()
                });
                if let Some(plant) = plant {
                    if g.apply(
                        pid,
                        &Action::Produce {
                            city: cid,
                            item: plant,
                        },
                    )
                    .is_ok()
                    {
                        continue;
                    }
                }
            }
            // 3. Industrial Zone Logistics powers a dark Research Lab for 0 Coal.
            let city = &g.cities[&cid];
            let has_dark_lab = !g.city_is_powered(city)
                && city
                    .buildings
                    .iter()
                    .any(|b| g.building_is_family(*b, crate::name!("research_lab")));
            let has_campus = g.city_has_district_family(city, crate::name!("campus"));
            if !at_major_war
                && has_dark_lab
                && g.can_produce(pid, cid, &iz_logistics)
                && g.apply(
                    pid,
                    &Action::Produce {
                        city: cid,
                        item: iz_logistics.clone(),
                    },
                )
                .is_ok()
            {
                continue;
            }
            // 4. Campus Research Grants instead of Coal-draining filler.
            let launch_needs_pad = launch_city == Some(cid)
                && has_rocketry
                && !g.city_has_district_family(&g.cities[&cid], crate::name!("spaceport"));
            if !at_major_war
                && crg_open
                && has_campus
                && !launch_needs_pad
                && BasicAi::civ_building(g, pid, cid, "workshop").is_none()
                && g.can_produce(pid, cid, &crg_item)
            {
                let _ = g.apply(
                    pid,
                    &Action::Produce {
                        city: cid,
                        item: crg_item.clone(),
                    },
                );
            }
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod pad_defense_hold_tests {
    use super::*;

    #[test]
    fn launch_pad_hold_does_not_overwrite_repair_outer_defenses() {
        let mut g = Game::new_full(2, 24, 16, 88_901, 250, 0, false);
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        let cid = g.player_city_ids(0)[0];
        g.players[0].techs.insert(crate::name!("rocketry"));
        let pad_pos = *g
            .district_sites(cid, crate::name!("spaceport"))
            .first()
            .expect("the city can place a Spaceport");
        g.map.tiles.get_mut(&pad_pos).unwrap().district_foundation =
            Some(crate::world::DistrictFoundation {
                district: crate::name!("spaceport"),
                cost: 900.0,
            });
        let repair = Item::Project {
            project: crate::name!("repair_outer_defenses"),
        };
        g.cities.get_mut(&cid).unwrap().queue = vec![repair.clone()];

        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        ai.enable_launch_pad_holds_its_queue();
        let plan = StrategicPlan {
            strategy: GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 4,
            assessed_turn: g.turn,
        };
        ai.claim_launch_pad_holds_its_queue(&mut g, 0, &plan);
        assert_eq!(
            g.cities[&cid].queue.first(),
            Some(&repair),
            "Spaceport queue hold must not overwrite an active repair_outer_defenses queue"
        );
    }
}
