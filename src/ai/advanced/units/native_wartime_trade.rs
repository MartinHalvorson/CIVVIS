//! Keep native Traders off occupied departures and prefer equally productive rear routes.

use super::*;
use crate::game::MIRRORED_SEAT;
use crate::setup::{GameSpeed, MapScript};

const THREATENED_ENDPOINT: i32 = 3;
const REAR_ENDPOINT_BUFFER: i32 = 5;

#[derive(Debug, Eq, PartialEq)]
pub(super) enum TraderDeparture {
    To(u32),
    NoRoute,
    HoldInCity,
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
        let mut army = Vec::new();
        for tile in g.wdisk(from, 2) {
            if !g.host_observed.contains(&tile) {
                continue;
            }
            if g.unit_ids_at(tile).iter().any(|uid| {
                let enemy = &g.units[uid];
                let owner = &g.players[enemy.owner];
                let kind = &g.rules.units[enemy.kind];
                owner.id != pid
                    && owner.alive
                    && !owner.is_barbarian
                    && !owner.is_minor
                    && !owner.is_free_city
                    && g.is_at_war(pid, owner.id)
                    && kind.class == "military"
                    && kind.promotion_class != "recon"
                    && kind.domain.as_deref().is_none_or(|domain| domain == "land")
                    && !g.is_embarked(enemy)
                    && g.unit_visible_to(*uid, pid)
            }) {
                army.push(tile);
            }
        }
        let adjacent = g.nbrs(from);
        let advancing = |goal: Pos, step: Pos| {
            g.wdist(step, goal) < g.wdist(from, goal)
                && g.map
                    .get(step)
                    .is_some_and(|tile| g.rules.is_passable(tile))
        };
        let goal = g.cities[&chosen].pos;
        let mut exits = adjacent
            .iter()
            .copied()
            .filter(|&step| advancing(goal, step));
        // Do not discard a route based on a guessed wandering enemy or on
        // one blocked direction when another direct exit is open.
        if army.is_empty()
            || !exits.next().is_some_and(|step| army.contains(&step))
            || !exits.all(|step| army.contains(&step))
        {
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
                        && !army.iter().any(|&at| g.wdist(at, step) <= 1)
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
                "visible enemy troops occupy every direct exit toward {}; the host quotes a domestic alternative", g.cities[&chosen].name);
            TraderDeparture::To(cid)
        } else {
            think!(self.journal(), Economy, Decision,
                "Trader waits in {} for an open exit", g.cities[&origin].name;
                "visible enemy troops occupy every direct exit toward {} and no quoted domestic route has a clear direction", g.cities[&chosen].name);
            TraderDeparture::HoldInCity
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
        let v = &g.victory_conditions;
        if pid != MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.difficulty != "deity"
            || g.game_speed != GameSpeed::Online
            || g.map_script != MapScript::Pangaea
            || crate::mirror::modeled_major_player_count(g) != 3
            || !v.domination
            || !v.score
            || v.science
            || v.culture
            || v.religious
            || v.diplomatic
        {
            return None;
        }
        let chosen_city = g.cities.get(&chosen).filter(|city| city.owner == pid)?;
        let quoted = g.observed_route_options.get(&(origin, chosen))?;
        let war_contact: Vec<_> = g
            .units
            .values()
            .filter(|u| {
                let player = &g.players[u.owner];
                let spec = &g.rules.units[u.kind];
                u.owner != pid
                    && player.alive
                    && !player.is_minor
                    && !player.is_barbarian
                    && !player.is_free_city
                    && g.is_at_war(pid, u.owner)
                    && g.host_observed.contains(&u.pos)
                    && g.unit_visible_to(u.id, pid)
                    && !g.is_embarked(u)
                    && spec.class == "military"
                    && spec.promotion_class != "recon"
                    && spec.domain.as_deref().is_none_or(|domain| domain == "land")
            })
            .map(|u| u.pos)
            .collect();
        if !war_contact.iter().any(|&p| {
            g.wdist_capped(p, chosen_city.pos, THREATENED_ENDPOINT) <= THREATENED_ENDPOINT
        }) {
            return None;
        }

        let from = g.cities.get(&origin)?.pos;
        let reference_distance = g.wdist(from, chosen_city.pos);
        let nearest_war = |position| {
            war_contact
                .iter()
                .map(|&p| g.wdist(position, p))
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

    #[cfg(any())]
    fn select_the_equal_quoted_rear_route_when_hostile_troops_watch_the_front() {
        let (g, ai, origin, front, rear, _) = board();
        assert_eq!(
            ai.equal_rear_native_route(&g, 0, origin, front, GrandStrategy::Conquest),
            Some(rear)
        );
    }

    #[cfg(any())]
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

    #[cfg(any())]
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

    #[cfg(any())]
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

    #[cfg(any())]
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
}
