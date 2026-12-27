//! Give Mongolia's first short native Keshig a spare queue without borrowing a defense slot.

use super::*;

#[allow(non_snake_case)]
#[inline(always)]
fn MAX_KESHIG_TURNS() -> f64 { crate::ai::knobs::f(979, 8.0) }
#[allow(non_snake_case)]
#[inline(always)]
fn NATIVE_KESHIG_NEAR_PARITY() -> f64 { crate::ai::knobs::f(1073, 0.85) }

#[derive(Default)]
pub(super) struct NativeDuelFirstKeshigQueues {
    idle: Vec<(f64, u32)>,
    active: Option<u32>,
}

fn keshig() -> Item {
    Item::Unit {
        unit: crate::name!("keshig"),
    }
}

fn is_keshig(item: &Item) -> bool {
    matches!(item, Item::Unit { unit } | Item::Formation { unit, .. } if *unit == "keshig")
}

impl AdvancedAi {
    /// Deity T9 Mongolia versus Vietnam (civvis-t9-20261203T035110Z):
    /// Qarabalghasun was idle at t83, with an exact five-turn, five-Horse
    /// Keshig and nine Horses in stock. Its Commercial Hub took the slot.
    /// The first Keshig was only queued behind other work on t111, and the
    /// first fielded unit appeared at t128. Reserve one short native quote
    /// while the major rival is a credible opponent, including a truce.
    pub(super) fn native_duel_first_keshig_queues(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> NativeDuelFirstKeshigQueues {
        let victory = &g.victory_conditions;
        let unit = crate::name!("keshig");
        if pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.host_unit_resource_prices.is_empty()
            || g.difficulty != "deity"
            || !g.owns_civ_unique(pid, "Mongolia")
            || g.game_speed != crate::setup::GameSpeed::Online
            || g.map_script != crate::setup::MapScript::Pangaea
            || !victory.domination
            || !victory.score
            || victory.science
            || victory.religious
            || victory.culture
            || victory.diplomatic
            || crate::mirror::modeled_major_player_count(g) != 2
            || self.active_victory_target(g) != Some(VictoryTarget::Domination)
            || !g.players[pid].techs.contains(&crate::name!("stirrups"))
            || g.players[pid].techs.contains(&crate::name!("ballistics"))
            || g.players[pid].gold_per_turn < 0.0
            || g.unit_is_obsolete(pid, unit)
            || g.player_unit_ids(pid)
                .into_iter()
                .any(|id| g.units[&id].kind == unit)
        {
            return NativeDuelFirstKeshigQueues::default();
        }
        let at_native_parity = |rival| {
            let own = g.observed_military_power.get(&pid).copied()?;
            let other = g.observed_military_power.get(&rival).copied()?;
            Some(
                own.is_finite()
                    && other.is_finite()
                    && own > 0.0
                    && other >= own * NATIVE_KESHIG_NEAR_PARITY(),
            )
        };
        // T9 Genghis v. Ludwig 085120Z: at t83 Germany had 233 to our 264,
        // and Kökeqota had an idle five-turn quote. The strict cutoff passed
        // on it for a Market. Our first actual order at t105 had a 22-turn
        // quote the following board, and Ballistics arrived before it finished.
        // Compare the paired host figures for near parity, only when both
        // are present. Keep the existing model test for older exports.
        let credible_rival = g.players.iter().any(|rival| {
            rival.id != pid
                && rival.alive
                && rival.is_major()
                && !g.same_team(pid, rival.id)
                && g.has_met(pid, rival.id)
                && (g.is_at_war(pid, rival.id)
                    || (!g.are_friends(pid, rival.id)
                        && !g.are_allied(pid, rival.id)
                        && (at_native_parity(rival.id) == Some(true)
                            || g.military_power(rival.id) >= g.military_power(pid))))
        });
        if !credible_rival {
            return NativeDuelFirstKeshigQueues::default();
        }
        let item = keshig();
        let cities = g.player_city_ids(pid);
        for &cid in &cities {
            let queue = &g.cities[&cid].queue;
            if queue.iter().any(is_keshig) {
                return NativeDuelFirstKeshigQueues {
                    idle: Vec::new(),
                    active: (queue.first() == Some(&item)
                        && self.native_keshig_city_can_spare_queue(g, pid, cid, plan))
                    .then_some(cid),
                };
            }
        }
        let mut idle: Vec<_> = cities
            .into_iter()
            .filter(|cid| {
                g.cities[cid].queue.is_empty()
                    && self.native_keshig_city_can_spare_queue(g, pid, *cid, plan)
            })
            .filter_map(|cid| {
                let turns = Self::native_keshig_training_turns(g, pid, cid, &item)?;
                Some((turns, cid))
            })
            .collect();
        idle.sort_by_shared(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        NativeDuelFirstKeshigQueues { idle, active: None }
    }

    fn native_keshig_city_can_spare_queue(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
    ) -> bool {
        g.cities.get(&cid).is_some_and(|c| {
            c.owner == pid
                && plan.threatened_city != Some(cid)
                && c.loyalty >= 50.0
                && (c.last_attacked == 0 || g.turn.saturating_sub(c.last_attacked) > 2)
                && !self.native_city_emergency_on(g, pid, cid)
        })
    }

    fn native_keshig_training_turns(g: &Game, pid: usize, cid: u32, item: &Item) -> Option<f64> {
        let turns = g.host_production_turns(cid, item)?;
        let cited_price = *g.host_unit_resource_prices.get(&cid)?.get("unit:keshig")?;
        // can_produce uses this city's actual native material bill, not the
        // Standard-speed cost. It also respects a bill already committed.
        (turns.is_finite()
            && turns > 0.0
            && turns <= MAX_KESHIG_TURNS()
            && cited_price.is_finite()
            && cited_price >= 0.0
            && g.can_produce(pid, cid, item))
        .then_some(turns)
    }

    /// Replace only an ordinary fresh head in a queue that the host showed
    /// idle, or that had already committed the first Keshig. A Campus,
    /// walls, military, settlers, Builders and paid work keep their place.
    /// Run after defensive handoffs and upgrades spend from the shared pool:
    /// at t90 Choir's emergency Horseman cost ten of thirteen Horses, so
    /// even a safe city's five-Horse Keshig could displace that defense.
    pub(super) fn claim_native_duel_first_keshig(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        queues: &NativeDuelFirstKeshigQueues,
    ) {
        if queues.active.is_none() && queues.idle.is_empty() {
            return;
        }
        let item = keshig();
        // An ordinary writer may have queued or bought one since the
        // original snapshot. Don't claim another city or charge again.
        if g.player_city_ids(pid)
            .into_iter()
            .any(|cid| g.cities[&cid].queue.iter().any(is_keshig))
            || g.player_unit_ids(pid)
                .into_iter()
                .any(|id| g.units[&id].kind == crate::name!("keshig"))
        {
            return;
        }
        let mut choices = queues
            .active
            .into_iter()
            .chain(queues.idle.iter().map(|&(_, cid)| cid));
        let candidate = choices.find_map(|cid| {
            let city = g.cities.get(&cid)?;
            let routine = city.queue.first().is_none_or(|head| {
                g.item_invested_production(cid, head) <= 0.0
                    && match head {
                        Item::Building { building } => matches!(
                            building.as_str(),
                            "monument" | "granary" | "water_mill" | "market"
                        ),
                        Item::District { district, .. } => {
                            g.district_family(*district) == "commercial_hub"
                        }
                        _ => false,
                    }
            });
            if !routine
                || city.queue.len() > 1
                || !self.native_keshig_city_can_spare_queue(g, pid, cid, plan)
            {
                return None;
            }
            let turns = Self::native_keshig_training_turns(g, pid, cid, &item)?;
            Some((cid, turns))
        });
        if let Some((city, turns)) = candidate {
            if g.apply(pid, &Action::Produce { city, item }).is_ok() {
                think!(self.journal(), Economy, Decision,
                    "{} commits the first Keshig", g.cities[&city].name;
                    "native quote: {turns:.0} turns, with Horses available; keep defense and paid work ahead");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{HostMenuEntry, VictoryConditions};
    use crate::setup::{GameSpeed, MapScript};
    use std::sync::Arc;

    fn building(name: &str) -> Item {
        Item::Building {
            building: Name::new(name),
        }
    }

    fn city_head(g: &mut Game, cid: u32, item: Item) {
        g.cities.get_mut(&cid).unwrap().queue = vec![item];
    }

    fn quote(g: &mut Game, cid: u32, turns: Option<f64>, horses: f64) {
        Arc::make_mut(&mut g.host_buildable)
            .entry(cid)
            .or_default()
            .insert(
                Game::production_block_key(&keshig()),
                HostMenuEntry {
                    cost: Some(80.0),
                    turns,
                },
            );
        Arc::make_mut(&mut g.host_unit_resource_prices)
            .entry(cid)
            .or_default()
            .insert("unit:keshig".into(), horses);
    }

    fn board() -> (Game, AdvancedAi, StrategicPlan, [u32; 2]) {
        let mut g = Game::new_full(2, 40, 24, 95_344, 250, 0, false);
        g.units.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.resource = None;
        }
        let ids = [(5, 5), (15, 5)].map(|p| g.found_city_for(0, p, None));
        g.found_city_for(1, (27, 17), None);
        g.spawn_test_unit("warrior", 1, (27, 17));
        g.players[0].civ = "Mongolia".into();
        g.players[0].techs.insert(crate::name!("stirrups"));
        g.players[0]
            .strategic_resources
            .insert(crate::name!("horses"), 9.0);
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        g.players[0].gold_per_turn = 4.0;
        g.game_speed = GameSpeed::Online;
        g.map_script = MapScript::Pangaea;
        g.difficulty = "deity".into();
        g.turn = 83;
        g.victory_conditions = VictoryConditions {
            domination: true,
            score: true,
            culture: false,
            science: false,
            religious: false,
            diplomatic: false,
        };
        g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
        for cid in ids {
            let city = g.cities.get_mut(&cid).unwrap();
            city.queue.clear();
            city.loyalty = 100.0;
        }
        quote(&mut g, ids[0], Some(5.0), 5.0);
        quote(&mut g, ids[1], Some(8.0), 5.0);
        let ai = AdvancedAi::targeting(VictoryTarget::Domination);
        let plan = StrategicPlan {
            strategy: GrandStrategy::Expansion,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 8,
            assessed_turn: g.turn,
        };
        (g, ai, plan, ids)
    }

    #[test]
    fn takes_the_five_turn_native_bill_over_a_fresh_commercial_hub() {
        let (mut g, ai, plan, [fast, slow]) = board();
        assert!(!g.is_at_war(0, 1));
        assert_eq!(g.rules.units["keshig"].resource_cost, 10.0);
        let idle = ai.native_duel_first_keshig_queues(&g, 0, &plan);
        assert_eq!(idle.idle, vec![(5.0, fast), (8.0, slow)]);
        city_head(
            &mut g,
            fast,
            Item::District {
                district: crate::name!("commercial_hub"),
                pos: (6, 5),
            },
        );
        city_head(&mut g, slow, building("granary"));
        ai.claim_native_duel_first_keshig(&mut g, 0, &plan, &idle);
        ai.claim_native_duel_first_keshig(&mut g, 0, &plan, &idle);
        assert_eq!(g.cities[&fast].queue, [keshig()]);
        assert_eq!(g.cities[&slow].queue, [building("granary")]);
        assert_eq!(g.strategic_stockpile(0, crate::name!("horses")), 4.0);
    }

    #[test]
    fn a_short_first_keshig_counts_a_native_rival_just_below_parity() {
        let (mut g, ai, plan, [fast, slow]) = board();
        let armies = Arc::make_mut(&mut g.observed_military_power);
        armies.insert(0, 264.0);
        armies.insert(1, 233.0);
        assert!(g.military_power(0) > g.military_power(1));
        let queues = ai.native_duel_first_keshig_queues(&g, 0, &plan);
        assert_eq!(queues.idle, [(5.0, fast), (8.0, slow)]);
        city_head(&mut g, fast, building("market"));
        ai.claim_native_duel_first_keshig(&mut g, 0, &plan, &queues);
        assert_eq!(g.cities[&fast].queue, [keshig()]);

        let (mut g, ai, plan, _) = board();
        let armies = Arc::make_mut(&mut g.observed_military_power);
        armies.insert(0, 264.0);
        armies.insert(1, 200.0);
        assert!(ai
            .native_duel_first_keshig_queues(&g, 0, &plan)
            .idle
            .is_empty());
        Arc::make_mut(&mut g.observed_military_power).insert(1, 233.0);
        let expiry = g.turn + 30;
        g.players[0].friends_until.insert(1, expiry);
        assert!(ai
            .native_duel_first_keshig_queues(&g, 0, &plan)
            .idle
            .is_empty());
    }

    #[test]
    fn leaves_defense_builders_libraries_paid_work_and_multi_item_queues_intact() {
        let (g, ai, plan, [fast, slow]) = board();
        let idle = ai.native_duel_first_keshig_queues(&g, 0, &plan);
        for item in [
            building("walls"),
            building("library"),
            Item::Unit {
                unit: crate::name!("builder"),
            },
            Item::Unit {
                unit: crate::name!("catapult"),
            },
        ] {
            let mut test = g.clone();
            city_head(&mut test, fast, item.clone());
            city_head(&mut test, slow, building("library"));
            ai.claim_native_duel_first_keshig(&mut test, 0, &plan, &idle);
            assert_eq!(test.cities[&fast].queue, [item]);
            assert_eq!(test.strategic_stockpile(0, crate::name!("horses")), 9.0);
        }
        let mut g = g;
        city_head(&mut g, fast, building("granary"));
        g.cities.get_mut(&fast).unwrap().production = 2.0;
        let market_then_walls = vec![building("market"), building("walls")];
        g.cities.get_mut(&slow).unwrap().queue = market_then_walls.clone();
        ai.claim_native_duel_first_keshig(&mut g, 0, &plan, &idle);
        assert_eq!(g.cities[&fast].queue, [building("granary")]);
        assert_eq!(g.cities[&slow].queue, market_then_walls);
        assert_eq!(g.strategic_stockpile(0, crate::name!("horses")), 9.0);
    }

    #[test]
    fn replans_around_a_city_that_became_threatened_and_rechecks_native_prices() {
        let (g, ai, mut plan, [fast, slow]) = board();
        let idle = ai.native_duel_first_keshig_queues(&g, 0, &plan);
        assert_eq!(idle.idle.len(), 2);
        for (turns, horses) in [(None, 5.0), (Some(9.0), 5.0), (Some(5.0), 10.0)] {
            let mut test = g.clone();
            plan.threatened_city = None;
            quote(&mut test, fast, turns, horses);
            city_head(&mut test, fast, building("market"));
            ai.claim_native_duel_first_keshig(&mut test, 0, &plan, &idle);
            assert_eq!(test.cities[&fast].queue, [building("market")]);
            assert_eq!(test.cities[&slow].queue, [keshig()]);
        }
        let mut g = g;
        plan.threatened_city = Some(fast);
        quote(&mut g, slow, Some(8.0), 0.0);
        city_head(&mut g, fast, building("market"));
        ai.claim_native_duel_first_keshig(&mut g, 0, &plan, &idle);
        assert_eq!(g.cities[&fast].queue, [building("market")]);
        assert_eq!(g.cities[&slow].queue, [keshig()]);
        assert_eq!(g.strategic_stockpile(0, crate::name!("horses")), 9.0);
    }

    #[test]
    fn a_defender_in_another_city_gets_the_shared_horses_first() {
        let (mut g, ai, mut plan, [safe, emergency]) = board();
        plan.threatened_city = Some(emergency);
        g.players[0]
            .strategic_resources
            .insert(crate::name!("horses"), 13.0);
        g.players[0].techs.insert(crate::name!("horseback_riding"));
        let horseman = Item::Unit {
            unit: crate::name!("horseman"),
        };
        Arc::make_mut(&mut g.host_buildable)
            .get_mut(&emergency)
            .unwrap()
            .insert(
                Game::production_block_key(&horseman),
                HostMenuEntry {
                    cost: Some(40.0),
                    turns: Some(3.0),
                },
            );
        Arc::make_mut(&mut g.host_unit_resource_prices)
            .get_mut(&emergency)
            .unwrap()
            .insert("unit:horseman".into(), 10.0);

        let idle = ai.native_duel_first_keshig_queues(&g, 0, &plan);
        assert_eq!(idle.idle, [(5.0, safe)]);
        city_head(&mut g, safe, building("market"));
        // This simulates the earlier emergency handoff claiming the defender
        // in Choir. The Keshig is still quoted but no longer affordable.
        g.apply(
            0,
            &Action::Produce {
                city: emergency,
                item: horseman.clone(),
            },
        )
        .unwrap();
        ai.claim_native_duel_first_keshig(&mut g, 0, &plan, &idle);

        assert_eq!(g.cities[&emergency].queue, [horseman]);
        assert_eq!(g.cities[&safe].queue, [building("market")]);
        assert_eq!(g.strategic_stockpile(0, crate::name!("horses")), 3.0);
    }

    #[test]
    fn no_second_keshig_and_no_fallback_to_a_non_native_quote() {
        let (g, ai, plan, [fast, slow]) = board();
        let choices = |g: &Game| ai.native_duel_first_keshig_queues(g, 0, &plan);
        let mut test = g.clone();
        city_head(&mut test, slow, keshig());
        assert!(choices(&test).idle.is_empty());
        assert_eq!(choices(&test).active, Some(slow));
        let idle = choices(&g);
        ai.claim_native_duel_first_keshig(&mut test, 0, &plan, &idle);
        assert!(test.cities[&fast].queue.is_empty());
        test = g.clone();
        test.spawn_test_unit("keshig", 0, (5, 5));
        assert!(choices(&test).idle.is_empty());
        test = g.clone();
        test.host_unit_resource_prices = Arc::default();
        assert!(choices(&test).idle.is_empty());
        test = g.clone();
        test.victory_conditions.science = true;
        assert!(choices(&test).idle.is_empty());
        test = g;
        test.difficulty = "immortal".into();
        assert!(choices(&test).idle.is_empty());
    }
}
