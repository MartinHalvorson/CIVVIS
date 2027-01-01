//! Keep native Traders off occupied departures and prefer equally productive rear routes.

use super::*;
use crate::game::{Unit, MIRRORED_SEAT};
use crate::setup::{GameSpeed, MapScript};

const THREATENED_ENDPOINT: i32 = 3;
const REAR_ENDPOINT_BUFFER: i32 = 5;

#[derive(Debug, Eq, PartialEq)]
pub(super) enum TraderDeparture {
    To(u32),
    NoRoute,
    HoldInCity,
}

// Free Cities also carry the barbarian flag. Only the actual Barbarian
// seat and hostile major armies can trigger these native route checks.
fn visible_land_threat(g: &Game, pid: usize, enemy: &Unit) -> bool {
    let player = &g.players[enemy.owner];
    let kind = &g.rules.units[enemy.kind];
    enemy.owner != pid
        && player.alive
        && !player.is_free_city
        && (g.barb_pid == Some(enemy.owner) || (player.is_major()))
        && g.is_at_war(pid, enemy.owner)
        && g.host_observed.contains(&enemy.pos)
        && kind.class == "military"
        && kind.promotion_class != "recon"
        && kind.domain.as_deref().is_none_or(|domain| domain == "land")
        && !g.is_embarked(enemy)
        && g.unit_visible_to(enemy.id, pid)
}

impl AdvancedAi {
    pub(super) fn trader_departure_destination(
        &self,
        g: &Game,
        pid: usize,
        origin: u32,
        strategy: GrandStrategy,
    ) -> TraderDeparture {
        let Some((_, chosen)) = self
            .culture_route_claim(g, pid, origin, strategy)
            .or_else(|| self.solvent_route_past_culture_leader(g, pid, origin, strategy))
            .or_else(|| self.best_trade_route_destination(g, pid, origin, strategy))
        else {
            return TraderDeparture::NoRoute;
        };
        let chosen = self
            .equal_rear_native_route(g, pid, origin, chosen, strategy)
            .unwrap_or(chosen);
        self.departure_around_the_war_party(g, pid, origin, chosen, strategy)
    }

    /// At Mycenae on t39 of Deity Gorgo 053446Z, the host put the Trader
    /// straight onto (29,33), where a Georgian Spearman already stood. It
    /// died and the empire ran without a route until the t84 order. The
    /// host offered two domestic routes in other directions. Its quotes
    /// prove the endpoints are available, not the exact course a route takes.
    fn departure_around_the_war_party(
        &self,
        g: &Game,
        pid: usize,
        origin: u32,
        chosen: u32,
        strategy: GrandStrategy,
    ) -> TraderDeparture {
        let from = g.cities[&origin].pos;
        if !self.trader_fills_the_idle_route
            || pid != MIRRORED_SEAT
            || !g.host_observed.contains(&from)
        {
            return TraderDeparture::To(chosen);
        }
        // Rome t21 (115254Z) had two direct exits. A barbarian Warrior
        // stood on (53,29), and the Trader took the other exit (54,28).
        // The Warrior stepped there and took it before our next turn.
        // London t54 (204824Z) had a rival Warrior on (7,21).
        // The Trader took (6,21) beside it and was gone next turn.
        // Count only land fighters visible on this board.
        let mut army = Vec::new();
        for tile in g.wdisk(from, 2) {
            for &uid in g.unit_ids_at(tile) {
                let enemy = &g.units[&uid];
                if visible_land_threat(g, pid, enemy) {
                    army.push(enemy);
                }
            }
        }
        if army.is_empty() {
            return TraderDeparture::To(chosen);
        }
        // A lone rival two tiles out still blocks only its own tile:
        // Bogotá t95 (023017Z) kept its 9 Gold past a lone Knight.
        // An adjacent rival fighter at the city gates (`wdist == 1`, as at
        // London t54 204824Z) can also redirect to an open rear domestic
        // route when every direct exit is occupied or beside that fighter,
        // without idling the Trader when no rear route exists.
        let multi_or_barb = army.len() > 1 || army.iter().any(|u| g.barb_pid == Some(u.owner));
        let gate_blocker = !multi_or_barb
            && self.plays_planning_rules()
            && army.iter().any(|u| g.wdist(u.pos, from) == 1);
        let threats: Vec<_> = army
            .iter()
            .filter(|unit| {
                army.len() > 1
                    || g.barb_pid == Some(unit.owner)
                    || (gate_blocker && g.wdist(unit.pos, from) == 1)
            })
            .map(|unit| g.threat_reach_arc(unit.id))
            .collect();
        let covered = |step| threats.iter().any(|reach| reach.contains(&step));
        let adjacent = g.nbrs(from);
        let advancing = |goal: Pos, step: Pos| {
            g.wdist(step, goal) < g.wdist(from, goal)
                && g.map
                    .get(step)
                    .is_some_and(|tile| g.rules.is_passable(tile))
        };
        let goal = g.cities[&chosen].pos;
        // The host chooses the actual path. Leave the original route
        // alone if even one direct step is possible outside known danger.
        let mut occupied = false;
        let mut all_occupied = true;
        let mut has_exit = false;
        for step in adjacent
            .iter()
            .copied()
            .filter(|&step| advancing(goal, step))
        {
            has_exit = true;
            if army.iter().any(|unit| unit.pos == step) {
                occupied = true;
            } else {
                all_occupied = false;
                if !g.host_observed.contains(&step) || !covered(step) {
                    return TraderDeparture::To(chosen);
                }
            }
        }
        if !has_exit {
            return TraderDeparture::To(chosen);
        }

        let _memo = g.query_memo();
        let rear = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| *cid != origin && *cid != chosen)
            .filter(|&cid| {
                if !g.observed_route_options.contains_key(&(origin, cid))
                    || !g.can_establish_trade_route(pid, origin, cid)
                {
                    return false;
                }
                let mut exits = adjacent
                    .iter()
                    .copied()
                    .filter(|&step| advancing(g.cities[&cid].pos, step));
                let open = |step| {
                    g.host_observed.contains(&step)
                        && !covered(step)
                        && !army.iter().any(|unit| g.wdist(unit.pos, step) <= 1)
                };
                exits.next().is_some_and(open) && exits.all(open)
            })
            .map(|cid| {
                (
                    self.trade_route_destination_value_from(
                        g,
                        pid,
                        Some(origin),
                        &g.cities[&cid],
                        strategy,
                    ),
                    cid,
                )
            })
            .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))
            .map(|(_, cid)| cid);
        if let Some(cid) = rear {
            think!(self.journal(), Economy, Decision,
                "Trader leaves for {} by the open side", g.cities[&cid].name;
                "visible enemy troops cover every direct exit toward {}; the host quotes a domestic alternative", g.cities[&chosen].name);
            TraderDeparture::To(cid)
        } else if occupied && (multi_or_barb || all_occupied) {
            think!(self.journal(), Economy, Decision,
                "Trader waits in {} for an open exit", g.cities[&origin].name;
                "visible enemy troops cover every direct exit toward {} and no quoted domestic route has a clear direction", g.cities[&chosen].name);
            TraderDeparture::HoldInCity
        } else {
            // Prefer a clear departure to a possible interception.
            // Without an occupied exit, do not idle the only Trader.
            TraderDeparture::To(chosen)
        }
    }

    /// On t51 the Bogotá Trader chose Panamá while the Khmer column was
    /// three tiles away. Firm host quotes to rear cities paid the same +1
    /// Food and +1 Production. This is an endpoint rule, not a forecast that
    /// the host will take a particular road or that the Trader cannot die.
    fn equal_rear_native_route(
        &self,
        g: &Game,
        pid: usize,
        origin: u32,
        chosen: u32,
        strategy: GrandStrategy,
    ) -> Option<u32> {
        if pid != MIRRORED_SEAT || g.host_observed.is_empty() {
            return None;
        }
        let chosen_city = g.cities.get(&chosen).filter(|city| city.owner == pid)?;
        let quoted = g.observed_route_options.get(&(origin, chosen))?;
        let from = g.cities.get(&origin)?.pos;
        let v = &g.victory_conditions;
        let check_majors = (g.difficulty == "deity"
            && g.game_speed == GameSpeed::Online
            && g.map_script == MapScript::Pangaea
            && v.domination
            && v.score
            && !v.science
            && !v.culture
            && !v.religious
            && !v.diplomatic
            && crate::mirror::modeled_major_player_count(g) == 3)
            || (self.trader_fills_the_idle_route
                && self.plays_planning_rules()
                && g.host_observed.contains(&from));
        // Rome t77 (100353Z) chose (47,6) over three equal domestic
        // quotes. A visible barbarian Musketman stood at (48,7). Three
        // turns later the Trader reached that tile and was lost.
        let check_raids = self.trader_fills_the_idle_route
            && g.barb_pid.is_some()
            && g.host_observed.contains(&from);
        if !check_majors && !check_raids {
            return None;
        }
        // Preserve the existing scope for major wars. When fleeing
        // barbarians, still require the alternative to be clear of
        // enemy armies as well.
        let war_contact: Vec<_> = g
            .units
            .values()
            .filter(|u| check_raids || g.barb_pid != Some(u.owner))
            .filter(|u| visible_land_threat(g, pid, u))
            .collect();
        if !war_contact.iter().any(|u| {
            (check_majors || g.barb_pid == Some(u.owner))
                && g.wdist_capped(u.pos, chosen_city.pos, THREATENED_ENDPOINT)
                    <= THREATENED_ENDPOINT
        }) {
            return None;
        }

        let reference_distance = g.wdist(from, chosen_city.pos);
        let nearest_war = |position| {
            war_contact
                .iter()
                .map(|u| g.wdist(position, u.pos))
                .min()
                .unwrap_or(i32::MAX)
        };
        let origin_room = nearest_war(from);
        let (_, _, _, rear) = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|&cid| cid != origin && cid != chosen)
            .filter_map(|cid| {
                let city = &g.cities[&cid];
                let alternative = g.observed_route_options.get(&(origin, cid))?;
                let room = nearest_war(city.pos);
                let travel = g.wdist(from, city.pos);
                if room < REAR_ENDPOINT_BUFFER
                    || room <= origin_room
                    || travel > reference_distance + 2
                    || !g.can_establish_trade_route(pid, origin, cid)
                    || !(alternative.food >= quoted.food
                        && alternative.production >= quoted.production
                        && alternative.gold >= quoted.gold
                        && alternative.science >= quoted.science
                        && alternative.faith >= quoted.faith
                        && alternative.culture >= quoted.culture)
                {
                    return None;
                }
                let value =
                    self.trade_route_destination_value_from(g, pid, Some(origin), city, strategy);
                Some((value, room, travel, cid))
            })
            .max_by(|a, b| {
                a.0.total_cmp(&b.0)
                    .then(a.1.cmp(&b.1))
                    .then(b.2.cmp(&a.2))
                    .then(b.3.cmp(&a.3))
            })?;
        think!(self.journal(), Economy, Decision,
            "Trader chooses the rear route to {}", g.cities[&rear].name;
            "a visible hostile land unit stands within three hexes of {}; the host's rear offer gives up no yield",
            chosen_city.name);
        Some(rear)
    }
}

#[cfg(test)]
mod barbarian_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::VictoryConditions;
    use std::sync::Arc;

    fn board() -> (Game, AdvancedAi, u32, u32, u32, u32) {
        let mut g = Game::new_full(3, 42, 26, 115433, 250, 0, false);
        g.units.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
        }
        let origin = g.found_city_for(0, (12, 10), None);
        let front = g.found_city_for(0, (16, 10), None);
        let rear = g.found_city_for(0, (12, 6), None);
        g.found_city_for(1, (21, 15), None);
        g.found_city_for(2, (27, 19), None);
        g.game_speed = GameSpeed::Online;
        g.map_script = MapScript::Pangaea;
        g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
        g.difficulty = "deity".into();
        g.turn = 51;
        g.at_war.insert((0, 1));
        let danger = g.spawn_test_unit("warrior", 1, (16, 12));
        g.host_observed = Arc::new(g.wdisk((14, 10), 9).into_iter().collect());
        let y = Yields {
            food: 1.0,
            production: 1.0,
            ..Default::default()
        };
        Arc::make_mut(&mut g.observed_route_options)
            .extend([((origin, front), y), ((origin, rear), y)]);
        (
            g,
            AdvancedAi::targeting(VictoryTarget::Domination),
            origin,
            front,
            rear,
            danger,
        )
    }

    #[test]
    fn select_the_equal_quoted_rear_route_when_hostile_troops_watch_the_front() {
        let (g, ai, origin, front, rear, _) = board();
        assert_eq!(
            ai.equal_rear_native_route(&g, 0, origin, front, GrandStrategy::Conquest),
            Some(rear)
        );
    }

    #[test]
    fn no_reroute_without_quote_contact_or_a_rear_offer_as_good() {
        let (g, ai, origin, front, rear, danger) = board();
        for case in 0..6 {
            let mut g = g.clone();
            match case {
                0 => g.at_war.clear(),
                1 => {
                    Arc::make_mut(&mut g.observed_route_options).remove(&(origin, rear));
                }
                2 => {
                    Arc::make_mut(&mut g.observed_route_options)
                        .get_mut(&(origin, rear))
                        .unwrap()
                        .production = 0.0;
                }
                3 => {
                    let at = g.units[&danger].pos;
                    Arc::make_mut(&mut g.host_observed).remove(&at);
                }
                4 => {
                    g.units.get_mut(&danger).unwrap().kind = crate::name!("scout");
                }
                5 => {
                    g.victory_conditions.science = true;
                }
                _ => unreachable!(),
            }
            assert!(
                ai.equal_rear_native_route(&g, 0, origin, front, GrandStrategy::Conquest)
                    .is_none(),
                "case {case}"
            );
        }
    }

    fn blocked_departure() -> (Game, AdvancedAi, u32, u32, u32, u32) {
        let (mut g, mut ai, origin, front, rear, _) = board();
        g.victory_conditions.science = true;
        g.players[0].civics.insert(crate::name!("foreign_trade"));
        ai.enable_trader_fills_the_idle_route();
        Arc::make_mut(&mut g.observed_route_options)
            .get_mut(&(origin, front))
            .unwrap()
            .gold = 10.0;
        let enemy = g.spawn_test_unit("spearman", 1, (13, 10));
        (g, ai, origin, front, rear, enemy)
    }

    #[test]
    fn a_visible_war_party_two_tiles_out_can_intercept_an_empty_exit() {
        let (mut g, mut ai, origin, front, other, _) = board();
        g.victory_conditions.science = true;
        ai.enable_trader_fills_the_idle_route();
        let rear = g.found_city_for(0, (8, 10), None);
        let offers = Arc::make_mut(&mut g.observed_route_options);
        let quote = offers.remove(&(origin, other)).unwrap();
        offers.insert((origin, rear), quote);
        let soldier = g.spawn_test_unit("musketman", 1, (14, 10));
        assert!(g.threat_reach(soldier).contains(&(13, 10)));
        let choose =
            |g: &Game| ai.trader_departure_destination(g, 0, origin, GrandStrategy::Expansion);
        Arc::make_mut(&mut g.observed_route_options)
            .get_mut(&(origin, front))
            .unwrap()
            .food += 1.0;
        assert_eq!(choose(&g), TraderDeparture::To(front));
        g.spawn_test_unit("warrior", 1, (13, 11));
        assert_eq!(choose(&g), TraderDeparture::To(rear));
        // A refused pair cannot supply a detour. A possible interception
        // alone must leave the original route available.
        let blocked = (g.cities[&origin].pos, g.cities[&rear].pos);
        Arc::make_mut(&mut g.blocked_trade_routes).insert(blocked);
        assert_eq!(choose(&g), TraderDeparture::To(front));
        Arc::make_mut(&mut g.blocked_trade_routes).clear();
        let second = g.spawn_test_unit("musketman", 1, (10, 10));
        assert!(g.threat_reach(second).contains(&(11, 10)));
        assert_eq!(choose(&g), TraderDeparture::To(front));
        g.remove_unit(second);
        Arc::make_mut(&mut g.host_observed).remove(&(14, 10));
        assert_eq!(choose(&g), TraderDeparture::To(front));
    }

    #[test]
    fn a_rival_on_one_exit_can_reach_the_other_until_it_moves_away() {
        let (mut g, ai, origin, _, _, enemy) = blocked_departure();
        g.spawn_test_unit("warrior", 1, (14, 10));
        let target = g.found_city_for(0, (15, 11), None);
        let menu = Arc::make_mut(&mut g.observed_route_options);
        menu.clear();
        menu.insert(
            (origin, target),
            Yields {
                production: 2.0,
                ..Default::default()
            },
        );
        let choose =
            |g: &Game| ai.trader_departure_destination(g, 0, origin, GrandStrategy::Expansion);
        assert!(g.threat_reach(enemy).contains(&(12, 11)));
        assert_eq!(choose(&g), TraderDeparture::HoldInCity);
        Arc::make_mut(&mut g.host_observed).remove(&(14, 10));
        assert_eq!(choose(&g), TraderDeparture::To(target));
        Arc::make_mut(&mut g.host_observed).insert((14, 10));
        g.remove_unit(enemy);
        assert_eq!(choose(&g), TraderDeparture::To(target));
    }

    #[test]
    fn a_forecast_purchase_leaves_the_route_open_for_an_observed_trader() {
        let (mut g, ai, origin, _, rear, _) = blocked_departure();
        let uid = g.spawn_test_unit("trader", 0, g.cities[&origin].pos);
        g.units.get_mut(&uid).unwrap().moves_left = 0.0;
        assert!(!ai.start_zero_movement_trader_route(&mut g, 0, uid, GrandStrategy::Expansion));
        assert!(g.routes.is_empty());
        assert!(g.units.contains_key(&uid));

        Arc::make_mut(&mut g.host_unit_facts).insert(
            uid,
            crate::game::HostUnitFacts {
                civ6_id: Some(65536),
                ..Default::default()
            },
        );
        assert!(ai.start_zero_movement_trader_route(&mut g, 0, uid, GrandStrategy::Expansion));
        assert_eq!(g.routes.len(), 1);
        assert_eq!(g.routes[0].dest, rear);
    }

    #[test]
    fn an_occupied_departure_uses_another_host_quoted_direction() {
        let (g, ai, origin, front, rear, _) = blocked_departure();
        assert_eq!(
            ai.best_trade_route_destination(&g, 0, origin, GrandStrategy::Expansion)
                .map(|(_, city)| city),
            Some(front)
        );
        assert_eq!(
            ai.trader_departure_destination(&g, 0, origin, GrandStrategy::Expansion),
            TraderDeparture::To(rear)
        );
    }

    #[test]
    fn a_trader_stays_in_the_city_without_an_open_quote() {
        let (mut g, ai, origin, front, rear, enemy) = blocked_departure();
        Arc::make_mut(&mut g.observed_route_options).remove(&(origin, rear));
        let uid = g.spawn_test_unit("trader", 0, g.cities[&origin].pos);
        assert_eq!(
            ai.trader_departure_destination(&g, 0, origin, GrandStrategy::Expansion),
            TraderDeparture::HoldInCity
        );
        assert!(!ai.advanced_trader_step(&mut g, 0, uid, GrandStrategy::Expansion));
        assert_eq!(g.units[&uid].pos, g.cities[&origin].pos);
        g.remove_unit(enemy);
        assert_eq!(
            ai.trader_departure_destination(&g, 0, origin, GrandStrategy::Expansion),
            TraderDeparture::To(front)
        );
    }

    #[test]
    fn peaceful_unseen_and_unarmed_departures_keep_the_original_route() {
        for case in 0..3 {
            let (mut g, mut ai, origin, front, _, enemy) = blocked_departure();
            match case {
                0 => g.at_war.clear(),
                1 => {
                    let at = g.units[&enemy].pos;
                    Arc::make_mut(&mut g.host_observed).remove(&at);
                }
                2 => ai.disable_trader_fills_the_idle_route(),
                _ => unreachable!(),
            }
            assert_eq!(
                ai.trader_departure_destination(&g, 0, origin, GrandStrategy::Expansion),
                TraderDeparture::To(front),
                "case {case}"
            );
        }
    }

    #[test]
    fn lone_gate_adjacent_war_unit_redirects_to_open_rear_domestic_route_and_all_victory_endpoints_reroute(
    ) {
        // 1. London t54 case: two direct exits toward `target`, one occupied or
        //    threatened by a lone gate-adjacent enemy (`wdist == 1`), with an
        //    open domestic `rear` quote on the opposite side of the city.
        let (mut g, ai, origin, _, rear, enemy) = blocked_departure();
        let target = g.found_city_for(0, (15, 11), None);
        let menu = Arc::make_mut(&mut g.observed_route_options);
        menu.clear();
        menu.insert(
            (origin, target),
            Yields {
                production: 2.0,
                ..Default::default()
            },
        );
        menu.insert(
            (origin, rear),
            Yields {
                food: 1.0,
                production: 1.0,
                ..Default::default()
            },
        );
        assert_eq!(g.wdist(g.units[&enemy].pos, g.cities[&origin].pos), 1);
        assert_eq!(
            ai.trader_departure_destination(&g, 0, origin, GrandStrategy::Expansion),
            TraderDeparture::To(rear)
        );

        // 2. Six-player all-victory board with `trader_fills_the_idle_route`:
        //    equal-yield rear route beats a front endpoint watched by a hostile army.
        let (mut g6, mut ai6, origin6, front6, rear6, _) = board();
        g6.victory_conditions.science = true;
        g6.victory_conditions.culture = true;
        g6.map_script = MapScript::Continents;
        ai6.enable_trader_fills_the_idle_route();
        assert_eq!(
            ai6.equal_rear_native_route(&g6, 0, origin6, front6, GrandStrategy::Science),
            Some(rear6)
        );
    }
}
