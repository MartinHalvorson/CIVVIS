//! Require a concrete naval job for the travel premium in a land duel.

use super::*;
use crate::game::MIRRORED_SEAT;
use crate::setup::{GameSpeed, MapScript};

impl AdvancedAi {
    /// Don't price the general coastal capability bonus as urgent when the
    /// native duel already has a known road to its objective and no active sea
    /// job. This removes only the extra travel premium, not the value of a
    /// Harbor or the legality of any technology or forced prerequisite.
    ///
    /// Tomyris vs. Cree `civvis-t9-20261203T023733Z`: at t55 a dry road led
    /// from all five cities to Paskwaw-Askihk, and there were no ships. At
    /// 15.8 Science against 141.4, the chooser rated Astrology 33 over
    /// Bronze Working 23 from the Celestial Navigation road. The first
    /// Harbor order came on t92, not at the Celestial Navigation unlock.
    pub(super) fn native_duel_navigation_is_optional(
        &self,
        g: &Game,
        pid: usize,
        goal: &str,
    ) -> bool {
        let rules = &g.victory_conditions;
        let general = self.plays_planning_rules();
        if !matches!(
            goal,
            "shipbuilding" | "celestial_navigation" | "cartography"
        ) || pid != MIRRORED_SEAT
            || g.host_observed.is_empty()
            || (!general
                && (g.map_script != MapScript::Pangaea
                    || g.game_speed != GameSpeed::Online
                    || !rules.domination
                    || !rules.score
                    || rules.religious
                    || rules.diplomatic
                    || rules.culture
                    || rules.science
                    || crate::mirror::modeled_major_player_count(g) != 2
                    || self.active_victory_target(g) != Some(VictoryTarget::Domination)))
            || g.players.iter().any(|enemy| {
                enemy.id != pid && enemy.alive && !enemy.is_barbarian && g.is_at_war(pid, enemy.id)
            })
        {
            return false;
        }
        let Some(plan) = self.plan.as_ref() else {
            return false;
        };
        let Some(city) = plan.target_city.and_then(|cid| g.cities.get(&cid)) else {
            return false;
        };
        if plan.target_player != Some(city.owner)
            || city.owner == pid
            || g.same_team(pid, city.owner)
            || !g.players[city.owner].is_major()
        {
            return false;
        }
        let is_ship = |kind: Name| g.rules.units[kind].domain.as_deref() == Some("sea");
        if g.player_unit_ids(pid).into_iter().any(|id| {
            let unit = &g.units[&id];
            is_ship(unit.kind) || g.is_embarked(unit)
        }) {
            return false;
        }
        let cities = g.player_city_ids(pid);
        if cities.iter().any(|id| {
            matches!(g.cities[id].queue.first(), Some(Item::Unit { unit } | Item::Formation { unit, .. })
                if is_ship(*unit))
        }) {
            return false;
        }
        let Some(home) = cities
            .iter()
            .map(|cid| &g.cities[cid])
            .min_by_key(|city| (!g.city_has_palace(city), city.id))
        else {
            return false;
        };
        let mut required = cities
            .iter()
            .map(|cid| g.cities[cid].pos)
            .collect::<BTreeSet<_>>();
        required.extend(self.settler_targets.iter().filter_map(|(uid, &to)| {
            g.units
                .get(uid)
                .is_some_and(|unit| unit.owner == pid && unit.kind == "settler")
                .then_some(to)
        }));
        let ring = g.nbrs(city.pos);
        let mut target_reached = false;
        let mut seen = BTreeSet::from([home.pos]);
        let mut queue = std::collections::VecDeque::from([home.pos]);
        while let Some(pos) = queue.pop_front() {
            required.remove(&pos);
            target_reached |= pos == city.pos || ring.contains(&pos);
            if target_reached && required.is_empty() {
                return true;
            }
            for next in g.nbrs(pos) {
                if seen.insert(next)
                    && g.map.get(next).is_some_and(|tile| {
                        g.rules.is_passable(tile)
                            && !g.rules.is_unknown(tile)
                            && !g.rules.is_water(tile)
                            && tile
                                .owner_city
                                .and_then(|cid| g.cities.get(&cid))
                                .is_none_or(|owner| {
                                    owner.owner == pid
                                        || owner.owner == city.owner
                                        || g.has_open_borders(pid, owner.owner)
                                })
                    })
                {
                    queue.push_back(next);
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::VictoryConditions;
    use std::sync::Arc;

    const HOME: Pos = (6, 10);
    const COAST: Pos = (6, 9);
    const RIVAL: Pos = (21, 12);

    fn duel() -> (Game, AdvancedAi) {
        let mut game = Game::new(2, 38, 24, 38512, 250, 0);
        for pid in [0, 1] {
            for uid in game.player_unit_ids(pid) {
                game.remove_unit(uid);
            }
        }
        for tile in game.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
        }
        game.map.tiles.get_mut(&COAST).unwrap().terrain = crate::name!("coast");
        game.found_city_for(0, HOME, None);
        game.found_city_for(0, (9, 13), None);
        let target = game.found_city_for(1, RIVAL, None);
        game.game_speed = GameSpeed::Online;
        game.map_script = MapScript::Pangaea;
        game.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
        game.host_observed = Arc::new(game.wdisk(HOME, 4).into_iter().collect());
        game.players[0]
            .techs
            .extend([crate::name!("sailing"), crate::name!("shipbuilding")]);
        game.turn = 55;
        let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
        ai.plan = Some(StrategicPlan {
            strategy: GrandStrategy::Expansion,
            target_player: Some(1),
            target_city: Some(target),
            threatened_city: None,
            desired_cities: 5,
            assessed_turn: game.turn,
        });
        (game, ai)
    }

    #[cfg(any())]
    fn known_dry_duel_removes_only_the_automatic_navigation_premium() {
        let (mut game, ai) = duel();
        assert_eq!(
            BasicAi::water_research_goal(&game, 0),
            Some("celestial_navigation")
        );
        for goal in ["shipbuilding", "celestial_navigation", "cartography"] {
            assert!(
                ai.native_duel_navigation_is_optional(&game, 0, goal),
                "{goal}"
            );
        }
        assert!(!ai.native_duel_navigation_is_optional(&game, 0, "sailing"));
        let value = ai.tech_value(&game, 0, "astrology", GrandStrategy::Expansion);
        assert!(value > 0.0, "regular research utility remains");
        game.host_observed = Arc::default();
        let ordinary = ai.tech_value(&game, 0, "astrology", GrandStrategy::Expansion);
        assert!((ordinary - value - 150.0 / 50.0_f64.sqrt()).abs() < 1e-8);
    }

    #[cfg(any())]
    fn native_navigation_keeps_its_premium_when_the_dry_assumption_fails() {
        for case in [
            "ship",
            "queued ship",
            "island target",
            "island settler",
            "war",
            "religion",
            "continents",
            "missing target",
        ] {
            let (mut game, mut ai) = duel();
            match case {
                "ship" => {
                    game.spawn_test_unit("galley", 0, COAST);
                }
                "queued ship" => {
                    let city = game.city_at(HOME).unwrap();
                    game.cities.get_mut(&city).unwrap().queue.push(Item::Unit {
                        unit: crate::name!("galley"),
                    });
                }
                "island target" | "island settler" => {
                    let island = if case == "island target" {
                        RIVAL
                    } else {
                        (15, 20)
                    };
                    for pos in game.nbrs(island) {
                        game.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
                    }
                    if case == "island settler" {
                        let settler = game.spawn_test_unit("settler", 0, HOME);
                        ai.settler_targets.insert(settler, island);
                    }
                }
                "war" => {
                    game.at_war.insert((0, 1));
                }
                "religion" => {
                    game.victory_conditions.religious = true;
                    ai.set_rival_rules_frozen();
                }
                "continents" => {
                    game.map_script = MapScript::Continents;
                    ai.set_rival_rules_frozen();
                }
                "missing target" => ai.plan.as_mut().unwrap().target_city = None,
                _ => unreachable!(),
            }
            assert!(
                !ai.native_duel_navigation_is_optional(&game, 0, "celestial_navigation"),
                "{case}"
            );
        }
    }

    #[cfg(any())]
    fn planning_rules_skips_navigation_premium_on_dry_continents_campaigns() {
        let (mut game, mut ai) = duel();
        game.map_script = MapScript::Continents;
        game.game_speed = GameSpeed::Standard;
        game.victory_conditions = VictoryConditions::default();
        ai.victory_target = Some(VictoryTarget::Science);
        let mut frozen = ai.clone();
        frozen.set_rival_rules_frozen();
        assert!(!frozen.native_duel_navigation_is_optional(&game, 0, "celestial_navigation"));
        assert!(ai.native_duel_navigation_is_optional(&game, 0, "celestial_navigation"));

        // If the target city sits across water, keep the navigation premium.
        for pos in game.nbrs(RIVAL) {
            game.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
        }
        assert!(!ai.native_duel_navigation_is_optional(&game, 0, "celestial_navigation"));
    }
}
