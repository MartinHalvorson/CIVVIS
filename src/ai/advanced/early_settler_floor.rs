//! `early-settler-floor`: before the band turn, while the empire holds fewer
//! than [`EARLY_SETTLER_FLOOR_CITIES`] cities and walkers and no Settler is in
//! production, the unthreatened city that trains one soonest puts a Settler at
//! the head of its queue, ahead of the Prophet race's Holy Site and Shrine,
//! the land-frontier Scout and the strategic scorer's routine builds. Local
//! defence, the conquest opening's capital and investments in progress keep
//! their queues.
//!
//! **Why (10-08 census, 54 gate-era live Emperor runs).** The city count at
//! turn 75 decides the operator's production gate: at four or fewer cities
//! 0 of 19 runs were top two by Production at turn 150, at five or six 2 of 21,
//! at seven or more 8 of 14. The gap opens after turn 20, not before: both
//! groups held a median 2 cities at t25 and 3-4 at t50. Across turns 20-50
//! the four-or-fewer runs started a median one Settler against 2.8 for the
//! seven-plus runs, and their capital spent 3.6-7.6 of those 31 turns on a
//! Settler against 9.9. The walk is not the gap (a median five turns from
//! first sight to founding in every group, and fewer guard holds in the small
//! empires), nor is the site search (two of 19 runs). The capital's turns went
//! elsewhere:
//!
//! - the early-conquest opening's strike force (7 of 19 runs, 13.4 turns of
//!   units in the capital) -- the operator's call, and this gene leaves the
//!   reserved capital alone;
//! - a war a rival declared (7 of 19, from turns 37-72);
//! - and in the 5 peaceful runs the Prophet race's Holy Site and Shrine (about
//!   ten turns), land-frontier Scouts (five to seven), Walls and a Granary,
//!   while the Settler gate itself was open: `--explain-settler` on
//!   civvis-20261008T131421Z t35 reads every gate true and `pick_item`
//!   answering Walls.
//!
//! `expansion-schedule` already measured the same thing from the other side:
//! widening the pipeline cannot fix a city that does not want the Settler it
//! may now build. This gene is the actuation half -- it puts the Settler in
//! the queue -- and is bounded so it cannot outrun the opening: one Settler in
//! production at a time, at most one walker already out, a city at the host's
//! population floor, a build no longer than [`EARLY_SETTLER_MAX_BUILD`]
//! standard turns, and nothing at all past the band turn.

use super::*;

/// Cities plus walkers the floor fills to before the band turn. Seven-city
/// empires at turn 75 passed the gate 57% of the time; a floor of six by the
/// band turn leaves the last city to the ordinary governors.
pub(crate) const EARLY_SETTLER_FLOOR_CITIES: usize = 6;

/// Higher opening floor on Large+ No-Barbarians maps (`width >= 60`), where
/// zero barbarian raid pressure supports faster peaceful expansion.
const LARGE_NO_BARB_EARLY_FLOOR_CITIES: usize = 7;

/// Minimum map width for Large+ No-Barbarians parallel Settler expansion.
pub(super) const LARGE_NO_BARB_MAP_WIDTH: i32 = 60;

/// The longest Settler build, in standard turns, the floor will queue: a
/// city that needs longer is not where the next city comes from.
pub(crate) const EARLY_SETTLER_MAX_BUILD: u32 = 24;

/// The window, in standard turns: 90 standard turns are turn 60 at the live
/// seat's Quick speed. The census decides the gate at turn 75 and the gap
/// opens after turn 20; the floor works before the last walker must leave.
pub(crate) const EARLY_SETTLER_FLOOR_STANDARD_TURN: u32 = 90;

/// A city attacked within this many turns keeps its queue.
const EARLY_SETTLER_ATTACK_MEMORY: u32 = 4;

impl AdvancedAi {
    pub(super) fn early_settler_item() -> Item {
        Item::Unit {
            unit: crate::name!("settler"),
        }
    }

    /// Walking Settlers, and cities whose queue head is a Settler.
    pub(super) fn early_settler_census(g: &Game, pid: usize) -> (usize, usize) {
        let walkers = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| g.units[uid].kind == "settler")
            .count();
        let queued = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| {
                matches!(
                    g.cities[cid].queue.first(),
                    Some(Item::Unit { unit }) if *unit == "settler"
                )
            })
            .count();
        (walkers, queued)
    }

    /// Whether Large+ No-Barbarians parallel Settler rules apply on this board
    /// when `no-city-limit` is off.
    pub(super) fn no_barbarians_large_expansion(&self, g: &Game, pid: usize) -> bool {
        !self.v1_no_city_limit_for(g, pid)
            && self.plays_planning_rules()
            && g.barb_pid.is_none()
            && g.map.width >= LARGE_NO_BARB_MAP_WIDTH
    }

    /// The cities-plus-walkers floor in force now: the band floor, never
    /// above the plan's own target. Zero with the gene off and past the band
    /// turn.
    pub(super) fn early_settler_floor(&self, g: &Game, pid: usize, plan: &StrategicPlan) -> usize {
        if !(self.early_settler_floor || self.v1_no_city_limit_for(g, pid))
            || (g.turn >= g.standard_duration(EARLY_SETTLER_FLOOR_STANDARD_TURN))
        {
            return 0;
        }
        // `no-city-limit`: the opening fills to every seat that pays, not to
        // six. See `advanced/no_city_limit.rs`.
        if self.v1_no_city_limit_for(g, pid) {
            return self.settlement_target(plan).max(1);
        }
        let base_floor = if self.no_barbarians_large_expansion(g, pid) {
            LARGE_NO_BARB_EARLY_FLOOR_CITIES
        } else {
            EARLY_SETTLER_FLOOR_CITIES
        };
        base_floor.min(plan.desired_cities.max(1))
    }

    /// Whether the floor still wants the Settler queued in `cid`: the gene is
    /// on, it is the band window, and the founded cities plus the walkers
    /// already out (this queue excluded) are short of the floor.
    pub(super) fn early_settler_floor_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
    ) -> bool {
        // `holdable-land-keeps-settling`: the mid-game floor's Settler is
        // kept the same way, by every claim that reads this.
        if self.holdable_land_settler_holds(g, pid, cid, plan) {
            return true;
        }
        // `score-seat-builds-the-bath`: so is the Bath its claim raised. See
        // `advanced/score_builds_the_bath.rs`.
        if self.score_bath_holds(g, pid, cid) {
            return true;
        }
        let floor = self.early_settler_floor(g, pid, plan);
        if floor == 0
            || self.post_peace_holds_extra_settlers(g, pid)
            || !matches!(
                g.cities[&cid].queue.first(),
                Some(Item::Unit { unit }) if *unit == "settler"
            )
        {
            return false;
        }
        let (walkers, queued) = Self::early_settler_census(g, pid);
        // `no-city-limit` and Large+ No-Barbarians parallel Settlers count the
        // other queued Settlers so parallel starts do not overshoot the floor.
        let others =
            if self.v1_no_city_limit_for(g, pid) || self.no_barbarians_large_expansion(g, pid) {
                queued.saturating_sub(1)
            } else {
                0
            };
        g.player_city_ids(pid).len() + walkers + others < floor
    }

    /// A visible barbarian raider in the city's home ring. A camp merely in reach
    /// is not enough: the controller's alarm reads one for as long as the camp
    /// stands, and in civvis-20261008T131421Z it held both cities from t24
    /// to t45 while no raider came, the Settler gate open in each.
    pub(super) fn early_settler_raider_near(g: &Game, pid: usize, home: Pos) -> bool {
        let visible = g.player_vision_frame(pid);
        g.units.values().any(|unit| {
            crate::ai::BasicAi::is_barbarian_raider(g, unit)
                && g.sees(&visible, unit.pos)
                && g.unit_visible_to(unit.id, pid)
                && g.wdist(unit.pos, home) <= crate::ai::HOME_THREAT_RADIUS
        })
    }

    /// Whether `cid`'s current queue head may give way to a claim that cannot
    /// wait: the floor's Settler, held land's Settler or the deterrent's soldier.
    pub(super) fn queue_head_may_give_way(g: &Game, pid: usize, cid: u32) -> bool {
        let Some(item) = g.cities[&cid].queue.first() else {
            return true;
        };
        let remaining =
            g.item_cost_for_city(pid, cid, item) - g.item_invested_production(cid, item);
        if remaining <= g.city_yields(cid).production {
            return false;
        }
        match item {
            Item::Building { building } => !g.rules.is_wall(*building),
            Item::District { .. } => g.item_invested_production(cid, item) <= 0.0,
            Item::Unit { unit } => matches!(unit.as_str(), "scout" | "trader"),
            _ => false,
        }
    }

    /// Huilli Mapu could train a four-turn Archer while Ngulu Mapu finished
    /// its Walls, but the opening floor ordered an eleven-turn Settler with
    /// another already walking. Leave the second city's new queue to the
    /// opening deterrent, after the housing and other queue claims have run.
    fn repeat_settler_yields_to_capital_shooter(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        settler_turns: f64,
    ) -> Option<(Item, f64)> {
        let victories = &g.victory_conditions;
        if pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.difficulty != "deity"
            || g.game_speed != crate::setup::GameSpeed::Online
            || g.map_script != crate::setup::MapScript::Pangaea
            || crate::mirror::modeled_major_player_count(g) != 3
            || !victories.domination
            || !victories.score
            || victories.culture
            || victories.science
            || victories.religious
            || victories.diplomatic
            || self.active_victory_target(g) != Some(VictoryTarget::Domination)
            || !g.cities[&cid].queue.is_empty()
            || g.item_invested_production(cid, &Self::early_settler_item()) > 0.0
        {
            return None;
        }
        let capital = Self::capital_watch_city(g, pid)?;
        let home = &g.cities[&capital];
        let city_dist = g.wdist(home.pos, g.cities[&cid].pos);
        if cid == capital
            || city_dist > 6
            || g.city_max_wall_hp(home) > 0
            || !matches!(home.queue.first(),
                Some(Item::Building { building }) if *building == "walls")
        {
            return None;
        }
        let (rival, power) = self.deterrence_threat(g, pid)?;
        if power < 2.0 * g.military_power(pid).max(1.0)
            || g.are_friends(pid, rival)
            || g.are_allied(pid, rival)
            || !Self::capital_watch_seen(g, pid, home.pos, 3).any(|unit| unit.owner == rival)
            // An idle bound city that is not otherwise due a Settler would
            // give this slot to a Granary, not to the later deterrence claim.
            || (self.bound_granary_item(g, pid, cid, plan).is_some()
                && !self.base.settler_due(g, pid, cid, 2, self.counts(g, pid).settlers))
        {
            return None;
        }
        let unit = Self::garrison_shooter_for(g, pid, cid)?;
        if g.rules.units[&unit].range < 2
            || g.units.values().any(|guard| {
                guard.owner == pid
                    && g.rules.units[&guard.kind].range >= 2
                    && Self::deterrence_land_unit(g, &guard.kind)
                    && !g.is_embarked(guard)
                    && g.wdist(home.pos, guard.pos) <= city_dist + 2
            })
        {
            return None;
        }
        let item = Item::Unit { unit };
        let turns = g.host_production_turns(cid, &item)?;
        (turns > 0.0 && turns <= 5.0 && turns + 2.0 <= settler_turns).then_some((item, turns))
    }

    /// See the module: queue one Settler in the unthreatened city that trains
    /// it soonest while the empire is short of the band floor. Exact no-op
    /// with the gene off.
    pub(super) fn claim_early_settler_floor(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        let floor = self.early_settler_floor(g, pid, plan);
        if floor == 0 || self.post_peace_holds_extra_settlers(g, pid) {
            return;
        }
        let city_ids = g.player_city_ids(pid);
        let n_cities = city_ids.len();
        // Ottawa, 20261228T020543Z t55: the cheap site test still said yes
        // while the first Settler kept finding no route. Respect the same
        // recent search failure as the governor before starting another.
        // A long walk alone need not stop the early expansion wave.
        if !self.rival_rules_frozen
            && n_cities >= BasicAi::SETTLER_BACKLOG_MIN_CITIES
            && self.stranded_settlers_out(g, pid) > 0
        {
            return;
        }
        let at_major_war = g.at_war_with_a_major(pid);
        let wide = if self.v1_no_city_limit_for(g, pid) {
            self.no_city_limit_width(g, pid)
        } else {
            None
        };
        let min_parallel_soldiers =
            if self.active_victory_target(g) == Some(VictoryTarget::Domination) {
                n_cities + 1
            } else {
                n_cities
            };
        let nb_parallel = wide.is_none()
            && self.no_barbarians_large_expansion(g, pid)
            && n_cities >= 3
            && !at_major_war
            && plan.threatened_city.is_none()
            && self.counts(g, pid).military >= min_parallel_soldiers;
        let max_passes = if nb_parallel { 2 } else { 1 };
        for _ in 0..max_passes {
            let (walkers, queued) = Self::early_settler_census(g, pid);
            // `no-city-limit`: several Settlers at once. `None` with the gene
            // off. See `advanced/no_city_limit.rs`.
            let full = match wide {
                Some(width) => walkers + queued >= width || n_cities + walkers + queued >= floor,
                None if nb_parallel => {
                    queued >= 2 || walkers + queued >= 3 || n_cities + walkers + queued >= floor
                }
                None => queued > 0 || walkers > 1 || n_cities + walkers >= floor,
            };
            if n_cities == 0 || full {
                return;
            }
            let past_band = g.turn >= g.standard_duration(EARLY_SETTLER_FLOOR_STANDARD_TURN);
            if past_band {
                return;
            }
            // ... and past the band turn it leaves the frontier's queues alone.
            let frontier = if past_band {
                Self::holdable_land_threats(g, pid).rival_cities
            } else {
                Vec::new()
            };
            if walkers > 0 && n_cities < 2 {
                return;
            }
            // A home city under threat answers first; so does an army short of a
            // body per city in a war with a major. `no-city-limit` passes over
            // only the cities at the threatened one.
            if plan.threatened_city.is_some() && wide.is_none() {
                return;
            }
            if at_major_war && self.counts(g, pid).military < n_cities {
                return;
            }
            // `no-city-limit`: at war the cities near a visible enemy soldier
            // train no Settler; it would only shelter there.
            let war_soldiers = if wide.is_some() && at_major_war {
                Self::no_city_limit_war_soldiers(g, pid)
            } else {
                Vec::new()
            };
            if !self.base.has_practical_settle_site(g, pid) {
                return;
            }
            let item = Self::early_settler_item();
            let max_turns = g.standard_duration(EARLY_SETTLER_MAX_BUILD) as f64;
            // The Settlers alive or queued, for the site gate; not counted with
            // the gene off.
            let gate_settlers = if self.settler_claims_ask_the_site_gate {
                self.counts(g, pid).settlers
            } else {
                0
            };
            let mut best: Option<(f64, u32)> = None;
            for &cid in &city_ids {
                let city = &g.cities[&cid];
                if (wide.is_some() && !Self::no_city_limit_city_is_clear(g, plan, cid))
                    || Self::no_city_limit_war_at_the_gates(g, &war_soldiers, city.pos)
                    || (nb_parallel
                        && matches!(
                            city.queue.first(),
                            Some(Item::Unit { unit }) if *unit == "settler"
                        ))
                    || (city.pop as f64) < crate::ai::HOST_SETTLER_MIN_POP
                    || (city.last_attacked > 0
                        && g.turn.saturating_sub(city.last_attacked) <= EARLY_SETTLER_ATTACK_MEMORY)
                    || match wide {
                        // `no-city-limit`: a garrisoned city trains through
                        // raiders.
                        Some(_) => Self::no_city_limit_raider_holds(g, pid, city.pos),
                        None => Self::early_settler_raider_near(g, pid, city.pos),
                    }
                    || self.science_campus_holds_repeat_settler(g, pid, cid, plan)
                    || self.culture_queue_holds_settler(g, pid, cid, plan, n_cities)
                    || (n_cities >= 5
                        && walkers > 0
                        && !at_major_war
                        && self.first_religion_temple_holds_queue(g, pid, cid, plan))
                    || city.queue.first().is_some_and(|head| {
                        self.opening_monument_holds(g, pid, cid, plan, head)
                    })
                    || self.score_bath_holds(g, pid, cid)
                    // `nearly-built-keeps-its-queue`: a build a few turns from
                    // done finishes first. See
                    // `advanced/nearly_built_keeps_its_queue.rs`.
                    || self.nearly_built_holds(g, pid, cid)
                    || Self::score_expands_on_the_frontier(g, &frontier, city.pos)
                    || !Self::queue_head_may_give_way(g, pid, cid)
                    || !g.can_produce(pid, cid, &item)
                {
                    continue;
                }
                let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
                    let prod_mult = if wide.is_some() || self.plays_planning_rules() {
                        // Respect local Settler production multipliers (Ancestral
                        // Hall +50%, Colonization) so the Government Plaza city
                        // with Ancestral Hall is ranked by its real Settler speed.
                        g.item_prod_mult(pid, cid, Some(&item)).max(0.1)
                    } else {
                        1.0
                    };
                    g.item_cost_for_city(pid, cid, &item)
                        / g.city_yields(cid).production.max(0.5)
                        / prod_mult
                });
                if turns > max_turns {
                    continue;
                }
                // `settler-claims-ask-the-site-gate`: a free seat in this city's
                // reach, as the production arm asks. False with the gene off. See
                // `advanced/settler_claims_ask_the_site_gate.rs`.
                if self.settler_claim_gate_holds(g, pid, cid, gate_settlers, "floor") {
                    continue;
                }
                // Leave the other cities in contention for the next Settler.
                if n_cities >= 2 && walkers + queued > 0 && !at_major_war {
                    if let Some(eta) =
                        self.first_trader_before_repeat_settler(g, pid, cid, plan, turns)
                    {
                        think!(self.journal(), Economy, Detail,
                            "{} keeps its first Trader ahead of a repeat Settler", city.name;
                            "Another Settler is already on the way. The paid Trader takes {eta:.1} \
                             turns and a fresh Settler takes {turns:.1}.");
                        continue;
                    }
                }
                if best.is_none_or(|(old, old_city)| {
                    turns + 1e-9 < old || ((turns - old).abs() <= 1e-9 && cid < old_city)
                }) {
                    best = Some((turns, cid));
                }
            }
            let Some((turns, cid)) = best else {
                return;
            };
            if n_cities >= 4
                && walkers > 0
                && !at_major_war
                && self.claim_banked_first_amphitheater(g, pid, cid, plan, turns)
            {
                return;
            }
            // The existing expansion still goes ahead. Use only the otherwise
            // idle second city's *repeat* Settler slot, and never switch a build
            // in progress or change the capital's separate Walls order.
            if n_cities == 2 && walkers == 1 && !at_major_war {
                if let Some((shooter, quoted)) =
                    self.repeat_settler_yields_to_capital_shooter(g, pid, cid, plan, turns)
                {
                    think!(self.journal(), Military, Detail,
                        "{} leaves room to train a supporting {}", g.cities[&cid].name, Self::plain_item(&shooter);
                        "the watched capital finishes its Walls; a {quoted:.1}-turn shooter goes \
                         before a {turns:.1}-turn Settler while one already walks");
                    return;
                }
            }
            let displaced = g.cities[&cid].queue.first().cloned();
            if g.apply(pid, &Action::Produce { city: cid, item }).is_ok() {
                think!(self.journal(), Expansion, Decision,
                    "{} starts a Settler for the early city floor", g.cities[&cid].name;
                    "early-settler-floor: {n_cities} cities and {walkers} walking against a floor of \
                     {floor} before turn {}, {turns:.1} turns{}",
                    g.standard_duration(EARLY_SETTLER_FLOOR_STANDARD_TURN),
                    displaced.map_or(String::new(), |item| format!(
                        "; {} keeps its progress", Self::plain_item(&item))));
            } else {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod ancestral_hall_settler_tests {
    use super::*;

    #[test]
    fn early_settler_floor_stays_at_six_and_ranks_ancestral_hall_settler_bonus() {
        let mut g = Game::new_full(4, 32, 20, 936_225, 250, 0, false);
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        let capital = g.player_city_ids(0)[0];
        let home = g.cities[&capital].pos;
        let second_site = g
            .map
            .tiles
            .keys()
            .copied()
            .find(|pos| {
                !g.rules.is_water(&g.map.tiles[pos])
                    && (4..=6).contains(&g.wdist(*pos, home))
                    && g.cities.values().all(|c| g.wdist(c.pos, *pos) >= 4)
            })
            .unwrap();
        let second = g.found_city_for(0, second_site, None);
        // Explore the map so `has_practical_settle_site` is true on the test fixture.
        g.players[0].explored.extend(g.map.tiles.keys().copied());
        for cid in [capital, second] {
            let c = g.cities.get_mut(&cid).unwrap();
            c.pop = 4;
            c.queue.clear();
        }
        // Give `capital` 12 Production/t and `second` 10 Production/t + Ancestral
        // Hall (+50% Settler production -> effective 15 Production/t for Settlers).
        let cap_base = g.city_yields(capital).production;
        let sec_base = g.city_yields(second).production;
        std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            capital,
            crate::rules::Yields {
                production: 12.0 - cap_base,
                ..Default::default()
            },
        );
        std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            second,
            crate::rules::Yields {
                production: 10.0 - sec_base,
                ..Default::default()
            },
        );
        crate::game::install_test_district(&mut g, second, "government_plaza");
        g.cities
            .get_mut(&second)
            .unwrap()
            .buildings
            .push(crate::name!("ancestral_hall"));
        g.board_written();
        g.turn = 20;
        assert!(
            g.item_prod_mult(0, second, Some(&AdvancedAi::early_settler_item())) > 1.4,
            "fixture: Ancestral Hall grants +50% Settler production in second city"
        );

        let mut plan_ai = AdvancedAi::targeting(VictoryTarget::Science);
        plan_ai.enable_early_settler_floor();
        let mut plan = plan_ai.assess(&g, 0);
        plan.desired_cities = 10;
        assert_eq!(
            plan_ai.early_settler_floor(&g, 0, &plan),
            EARLY_SETTLER_FLOOR_CITIES,
            "opening floor stays bounded at 6 even under No Barbarians"
        );
        plan_ai.claim_early_settler_floor(&mut g, 0, &plan);
        assert_eq!(
            g.cities[&second].queue.first(),
            Some(&AdvancedAi::early_settler_item()),
            "Ancestral Hall city's +50% Settler multiplier wins over slightly higher raw production"
        );
    }

    #[test]
    fn large_no_barbarians_map_queues_two_parallel_settlers_and_raises_floor_to_seven() {
        let mut g = Game::new_full(4, 64, 40, 936_229, 250, 0, false);
        assert!(g.barb_pid.is_none());
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
        }
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        let c1 = g.found_city_for(0, (8, 8), None);
        let c2 = g.found_city_for(0, (14, 8), None);
        let c3 = g.found_city_for(0, (20, 8), None);
        g.players[0].explored.extend(g.map.tiles.keys().copied());
        for cid in [c1, c2, c3] {
            let city = g.cities.get_mut(&cid).unwrap();
            city.pop = 4;
            city.queue.clear();
            let base = g.city_yields(cid).production;
            std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
                cid,
                crate::rules::Yields {
                    production: 15.0 - base,
                    ..Default::default()
                },
            );
        }
        g.board_written();
        g.turn = 20;

        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        ai.enable_early_settler_floor();
        let mut plan = ai.assess(&g, 0);
        plan.desired_cities = 10;
        assert_eq!(
            ai.early_settler_floor(&g, 0, &plan),
            LARGE_NO_BARB_EARLY_FLOOR_CITIES,
            "Large No-Barbarians map lifts opening floor to 7"
        );
        // Without a soldier per city, stay at 1 Settler in parallel so early
        // defense is not hollowed out.
        let mut undefended = g.clone();
        ai.claim_early_settler_floor(&mut undefended, 0, &plan);
        assert_eq!(
            AdvancedAi::early_settler_census(&undefended, 0).1,
            1,
            "undefended 3-city empire stays at 1 Settler until military >= cities"
        );

        // Once the empire fields at least one soldier per city, 2 parallel
        // Settlers start in a single turn.
        for cid in [c1, c2, c3] {
            g.spawn_test_unit("warrior", 0, g.cities[&cid].pos);
        }
        ai.claim_early_settler_floor(&mut g, 0, &plan);
        let (_, queued) = AdvancedAi::early_settler_census(&g, 0);
        assert_eq!(
            queued, 2,
            "defended peaceful 3-city empire on a Large No-Barbarians map starts 2 Settlers in parallel"
        );
        for cid in [c1, c2, c3] {
            if matches!(
                g.cities[&cid].queue.first(),
                Some(Item::Unit { unit }) if *unit == "settler"
            ) {
                assert!(
                    ai.early_settler_floor_holds(&g, 0, cid, &plan),
                    "both parallel Settlers remain protected by early_settler_floor_holds"
                );
            }
        }
    }
}
