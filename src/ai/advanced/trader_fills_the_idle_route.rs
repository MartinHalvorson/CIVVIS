//! `trader-fills-the-idle-route`: while a trade route slot stands empty (the
//! capacity above the routes running, the Traders afield and the Traders in
//! training), the safe origin city that trains a Trader soonest puts one at
//! the head of its queue, ahead of the delegated governor's rescoring, over an
//! idle queue or a deferrable head. One claim a turn. A Settler, a Builder,
//! Walls, a wonder, a project, the faith defence's Holy Site, Shrine or
//! Temple, a claimed Granary or deterrent, the early Settler floor's city, a
//! threatened or freshly attacked city, and anything finishing this turn keep
//! their queue; at war with a major a military unit keeps its queue too. The
//! displaced item keeps its progress.
//!
//! **Why (2026-10-09 eco5 census, 134 live Emperor GC runs since 10-07 that
//! reached t100).** Foreign Trade opens the first route slot at a median
//! turn 25, and the first route starts at a median turn 69: a 42-turn lag
//! (passers 41, t150 retirees 49). Empty slot-turns by t100 run a median 63
//! (passers 50, retirees 68), and at t100 we hold 2 slots against 1 route.
//! A Trader costs 40 Production (about 3 turns in a working city) and the
//! route options of the time pay 3-6 Gold, or 2-4 Food and 1-2 Production
//! to the origin, every turn, and lay a road. The Trader already has two
//! claims on paper, `BasicAi::pick_item` after the Settler, housing and
//! Builder steps, and `solvency-first-trade-slot`'s reservation in the
//! delegated governor, but both read an idle queue, and in the expansion
//! window the Settler floor, the Granary, the deterrent and the recon and
//! catch-up claims take every idle queue first (G131304Z: slot at t30, a
//! Trader queued t73 and displaced, the first route at t104).
//!
//! The claim runs after the deterrent and before the Prophet race and the
//! routine claims. A repeat Settler can leave a short paid first Trader to
//! finish while another city expands. The Granary and deterrent keep their
//! order. The governor's rescoring then leaves the claimed Trader alone
//! ([`AdvancedAi::idle_route_trader_holds`]). Off, nothing runs.

use super::*;

/// The longest the claimed Trader may take, in standard turns (8 live turns
/// at the seat's speed): a slot is worth claiming in a city that can fill it
/// this decade, not in the one that would take the rest of the era.
pub(crate) const IDLE_ROUTE_TRADER_MAX_STANDARD: u32 = 12;

impl AdvancedAi {
    /// Trade route slots no route, Trader afield or Trader in training
    /// answers. A Trader in `except`'s queue is not counted, so the city that
    /// trains the slot's Trader still sees the slot it is filling.
    pub(super) fn empty_trade_slots(g: &Game, pid: usize, except: Option<u32>) -> i64 {
        let capacity = g.trade_capacity(pid);
        if capacity <= 0 {
            return 0;
        }
        let afield = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| g.units[uid].kind == "trader")
            .count() as i64;
        let training = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| Some(*cid) != except)
            .filter(|cid| {
                g.cities[cid]
                    .queue
                    .iter()
                    .any(|item| matches!(item, Item::Unit { unit } if *unit == "trader"))
            })
            .count() as i64;
        capacity - g.active_routes(pid) - afield - training
    }

    /// The Trader `cid` would train for an empty slot, and how long it
    /// takes: a safe, unthreatened origin that can lay a route now and finish
    /// the Trader in time. `None` with the gene off.
    fn idle_route_trader_item(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
    ) -> Option<(Item, f64)> {
        if !(self.trader_fills_the_idle_route || self.large_no_barbarians_planning_game(g))
            || self.recovery_siege_holds_peacetime_claims(g, pid, plan)
        {
            return None;
        }
        let city = g.cities.get(&cid)?;
        if city.owner != pid
            || plan.threatened_city == Some(cid)
            || (self.plays_planning_rules() && self.city_under_fire_for_the_hold(g, pid, cid))
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
            // `trader-braves-the-far-raid`: only a raid in reach holds the
            // origin. The old test while the gene is off.
            || !self.idle_route_origin_safe(g, pid, cid)
        {
            return None;
        }
        let trader = Item::Unit {
            unit: crate::name!("trader"),
        };
        if !g.can_produce(pid, cid, &trader) {
            return None;
        }
        let turns = g.host_production_turns(cid, &trader).unwrap_or_else(|| {
            let production = g.city_yields(cid).production;
            let remaining =
                g.item_cost_for_city(pid, cid, &trader) - g.item_invested_production(cid, &trader);
            remaining.max(0.0) / production.max(0.5)
        });
        (turns <= g.standard_duration(IDLE_ROUTE_TRADER_MAX_STANDARD) as f64)
            .then_some((trader, turns))
    }

    /// Whether `item` at the head of `cid` is the Trader this gene claims
    /// and its slot still stands empty: the governor's rescoring leaves it
    /// alone. Always false with the gene off.
    pub(super) fn idle_route_trader_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        matches!(item, Item::Unit { unit } if *unit == "trader")
            && Self::empty_trade_slots(g, pid, Some(cid)) > 0
            && self
                .idle_route_trader_item(g, pid, cid, plan)
                .is_some_and(|(trader, _)| trader == *item)
    }

    /// Mycenae, turn 24, had a Settler walking and 12 of 23 production in
    /// its only Trader. A fresh fourteen-turn Settler displaced the last
    /// three turns of that build. Keep a safe first route within reach when
    /// another Settler is already on the way. Four standard turns scale to
    /// three on Online. A paused Settler with paid work still takes priority.
    pub(super) fn first_trader_before_repeat_settler(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        settler_turns: f64,
    ) -> Option<f64> {
        if !(self.trader_fills_the_idle_route || self.large_no_barbarians_planning_game(g))
            || !settler_turns.is_finite()
        {
            return None;
        }
        let head = g.cities[&cid].queue.first()?;
        if !matches!(head, Item::Unit { unit } if *unit == "trader") {
            return None;
        }
        let settler = Self::early_settler_item();
        if g.item_invested_production(cid, &settler) > 0.0
            || g.host_saved_work
                .get(&cid)
                .and_then(|saved| saved.get(&Game::item_progress_key(&settler)))
                .is_some_and(|work| *work > 0.0)
        {
            return None;
        }
        let paid = g.item_invested_production(cid, head);
        let cost = g.item_cost_for_city(pid, cid, head);
        if !cost.is_finite() || cost <= 0.0 || !paid.is_finite() || paid < cost * 0.25 {
            return None;
        }
        // Compare two quotes on a live board, or two estimates in simulation.
        if g.host_buildable.contains_key(&cid) {
            g.host_production_turns(cid, &settler)?;
            g.host_production_turns(cid, head)?;
        }
        let capacity = g.trade_capacity(pid);
        if capacity <= 0 || Self::empty_trade_slots(g, pid, Some(cid)) != capacity {
            return None;
        }
        let (_, turns) = self.idle_route_trader_item(g, pid, cid, plan)?;
        (turns > 0.0 && turns <= g.standard_duration(4) as f64 && turns * 2.0 <= settler_turns)
            .then_some(turns)
    }

    /// Whether the queue head `item` may wait for the Trader: not a Settler
    /// or a Builder, Walls, a wonder, a project or a repair, not the faith
    /// defence's Holy Site, Shrine or Temple, not an Aqueduct, not finishing
    /// this turn, and not a military unit while a major is at war with us.
    pub(super) fn idle_route_trader_may_defer(
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
        at_major_war: bool,
    ) -> bool {
        if Self::live_gp_cultural_building_commitment(g, pid, cid, item) {
            return false;
        }
        let remaining =
            g.item_cost_for_city(pid, cid, item) - g.item_invested_production(cid, item);
        if remaining <= g.city_yields(cid).production {
            return false;
        }
        match item {
            Item::Unit { unit } => match g.rules.units.get(unit) {
                Some(spec) if spec.class == "military" => !at_major_war,
                Some(_) => *unit == "scout",
                None => false,
            },
            Item::Building { building } => {
                !g.rules.is_wall(*building)
                    && !matches!(
                        building.as_str(),
                        "shrine" | "temple" | "granary" | "water_mill"
                    )
            }
            Item::District { district, .. } => {
                let family = g.district_family(*district);
                family != crate::name!("aqueduct")
                    && family != crate::name!("holy_site")
                    && g.item_invested_production(cid, item) <= 0.0
            }
            _ => false,
        }
    }

    /// Finish one inexpensive, paid first Workshop before using its queue
    /// for a spare Trader. Native Meroë t103 already had two routes running
    /// and six turns left on its first Workshop. The Trader took that slot,
    /// then in turn yielded it to a second, slower peacetime siege gun.
    /// This is only a Trader priority: later defense and siege still run.
    fn first_workshop_keeps_trade_queue(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        city_ids: &[u32],
        at_major_war: bool,
    ) -> Option<u32> {
        let victories = &g.victory_conditions;
        if at_major_war
            || pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.difficulty != "deity"
            || g.game_speed != crate::setup::GameSpeed::Online
            || g.map_script != crate::setup::MapScript::Pangaea
            || crate::mirror::modeled_major_player_count(g) != 3
            || !victories.domination
            || !victories.score
            || victories.science
            || victories.culture
            || victories.religious
            || victories.diplomatic
            || !self.conquest_or_score_seat(g)
            || g.players[pid].gold_per_turn < 0.0
            || g.active_routes(pid) == 0
        {
            return None;
        }
        let is_workshop = |building: Name| {
            building == "workshop"
                || g.rules
                    .buildings
                    .get(building)
                    .is_some_and(|spec| spec.replaces == Some(crate::name!("workshop")))
        };
        if city_ids
            .iter()
            .any(|cid| g.cities[cid].buildings.iter().copied().any(is_workshop))
        {
            return None;
        }
        city_ids
            .iter()
            .filter_map(|&cid| {
                let item = g.cities[&cid].queue.first()?;
                let Item::Building { building } = item else {
                    return None;
                };
                if !is_workshop(*building)
                    || g.item_invested_production(cid, item) <= 0.0
                    || !self.producer_zone_claim_holds(g, pid, cid, plan, item)
                {
                    return None;
                }
                let turns = g.host_production_turns(cid, item)?;
                (turns > 0.0 && turns <= 6.0).then_some((turns, cid))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
            .map(|(_, cid)| cid)
    }

    /// See the module: while a trade slot stands empty, the safe origin that
    /// trains a Trader soonest puts one at the head of its queue, idle or
    /// over a deferrable item. One claim a turn. Exact no-op with the gene
    /// off.
    pub(super) fn claim_trader_for_idle_route(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !(self.trader_fills_the_idle_route || self.large_no_barbarians_planning_game(g))
            || Self::empty_trade_slots(g, pid, None) <= 0
        {
            return;
        }
        let at_major_war = g.at_war_with_a_major(pid);
        let city_ids = g.player_city_ids(pid);
        let n_cities = city_ids.len();
        let settlers = self.counts(g, pid).settlers;
        let workshop_city =
            self.first_workshop_keeps_trade_queue(g, pid, plan, &city_ids, at_major_war);
        let mut best: Option<(f64, u32, Item)> = None;
        for cid in city_ids {
            if workshop_city == Some(cid) {
                continue;
            }
            // Most queues hold something that may not wait: ask that first, it
            // is the cheapest of these questions.
            if (g.cities[&cid].queue.first()).is_some_and(|item| {
                !Self::idle_route_trader_may_defer(g, pid, cid, item, at_major_war)
            }) {
                continue;
            }
            let Some((trader, turns)) = self.idle_route_trader_item(g, pid, cid, plan) else {
                continue;
            };
            if self.early_settler_floor_holds(g, pid, cid, plan) {
                continue;
            }
            if self.plays_planning_rules()
                && (self.pillaged_repair_item(g, pid, cid).is_some()
                    || self.paused_district_finish_item(g, pid, cid).is_some()
                    || self.launch_pad_holds_city(g, pid, cid))
            {
                continue;
            }
            match g.cities[&cid].queue.first() {
                Some(item) => {
                    if self.deterrence_unit_holds(g, pid, item)
                        || self.bound_granary_holds(g, pid, cid, plan, item)
                        // `monument-first`: the Monument the city opened on
                        // keeps its queue.
                        || self.opening_monument_holds(g, pid, cid, plan, item)
                        || (self.plays_planning_rules()
                            && (self.near_done_head_holds(g, pid, cid, plan, item)
                                || self.stuck_trade_slot_market_holds(g, pid, cid, plan, item)
                                || self.science_road_build_holds(g, pid, cid, plan, item)
                                || self.keep_royal_society_launch_item(g, pid, cid, item)
                                || self.plaza_claim_holds(g, pid, cid, plan, item)
                                || self.capital_door_defender_holds(g, pid, cid, item)
                                || self.post_peace_defender_holds(g, pid, item)))
                    {
                        continue;
                    }
                }
                // An idle city with a Settler due leaves its queue to the
                // Settler step: the city count is what the gate reads.
                None => {
                    if self.base.settler_due(g, pid, cid, n_cities, settlers) {
                        continue;
                    }
                }
            }
            if best
                .as_ref()
                .is_none_or(|(old, old_city, _)| (turns, cid) < (*old, *old_city))
            {
                best = Some((turns, cid, trader));
            }
        }
        let Some((turns, cid, trader)) = best else {
            return;
        };
        let head = g.cities[&cid].queue.first().cloned();
        let name = g.cities[&cid].name.clone();
        let slots = Self::empty_trade_slots(g, pid, None);
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: trader,
            },
        )
        .is_ok()
        {
            think!(self.journal(), Economy, Decision,
                   "{name} trains a Trader for an empty trade route";
                   "trader-fills-the-idle-route: {slots} slot(s) of {} empty, {turns:.1} turns, \
                    ahead of {}",
                   g.trade_capacity(pid),
                   head.map_or_else(|| "an idle queue".to_string(), |item| format!(
                       "{} (it keeps its progress)", Self::plain_item(&item))));
            self.explain_far_raid_trader(g, pid, cid, "trains");
        }
    }
}

/// `gold-buys-the-idle-trader`: the empty slot's Trader, bought. See
/// `trader_fills_the_idle_route/purchase.rs`.
mod purchase;

#[cfg(test)]
mod purchase_tests;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod under_fire_tests {
    use super::*;

    #[test]
    fn damaged_city_under_fire_keeps_its_defender_ahead_of_idle_trader() {
        let (mut g, cid) = tests::two_city_trade_empire().expect("two-city trade empire");
        let warrior = Item::Unit {
            unit: crate::name!("warrior"),
        };
        g.cities.get_mut(&cid).unwrap().queue = vec![warrior];
        g.cities.get_mut(&cid).unwrap().hp = 195;

        let mut ai = AdvancedAi::new();
        ai.victory_planning = true;
        ai.enable_trader_fills_the_idle_route();
        let plan = StrategicPlan {
            strategy: GrandStrategy::Expansion,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: 17,
        };
        assert!(
            ai.idle_route_trader_item(&g, 0, cid, &plan).is_none(),
            "damaged city under fire must not be claimed for a Trader"
        );
        g.cities.get_mut(&cid).unwrap().hp = CITY_MAX_HP;
        assert!(
            ai.idle_route_trader_item(&g, 0, cid, &plan).is_some(),
            "undamaged safe city may still be claimed for an empty trade slot"
        );
    }

    #[test]
    fn large_no_barbarians_board_arms_idle_route_trader_with_parity() {
        let mut g = Game::new_full(6, 74, 46, 811_202, 250, 0, false);
        assert!(g.barb_pid.is_none());
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .expect("starting settler");
        g.apply(0, &Action::FoundCity { unit: settler })
            .expect("found capital");
        let cid = g.player_city_ids(0)[0];
        let cap_pos = g.cities[&cid].pos;
        let second_pos = g
            .map
            .tiles
            .iter()
            .filter(|(pos, tile)| {
                (5..=10).contains(&g.wdist(**pos, cap_pos))
                    && tile.owner_city.is_none()
                    && g.rules.is_passable(tile)
                    && !g.rules.is_water(tile)
            })
            .map(|(pos, _)| *pos)
            .min()
            .expect("second city site near capital");
        let second = g.spawn_test_unit("settler", 0, second_pos);
        g.current = 0;
        g.apply(0, &Action::FoundCity { unit: second })
            .expect("found second city");
        for uid in g.player_unit_ids(0) {
            g.remove_unit(uid);
        }
        g.players[0].civics.insert(crate::name!("foreign_trade"));
        g.turn = 60;
        g.cities.get_mut(&cid).unwrap().pop = 6;
        g.cities
            .get_mut(&cid)
            .unwrap()
            .buildings
            .push(crate::name!("workshop"));
        g.cities.get_mut(&cid).unwrap().queue.clear();
        let plan = StrategicPlan {
            strategy: GrandStrategy::Expansion,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        let mut ai = AdvancedAi::new();
        ai.victory_planning = true;
        assert!(!ai.trader_fills_the_idle_route);
        assert!(
            ai.idle_route_trader_item(&g, 0, cid, &plan).is_some(),
            "large No-Barbarians planning seat auto-arms idle-route Trader claim"
        );

        let mut frozen = ai.clone();
        frozen.set_rival_rules_frozen();
        assert!(frozen.idle_route_trader_item(&g, 0, cid, &plan).is_none());

        let mut with_barbs = g.clone();
        with_barbs.barb_pid = Some(6);
        assert!(ai
            .idle_route_trader_item(&with_barbs, 0, cid, &plan)
            .is_none());
    }
}
