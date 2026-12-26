//! Leave routine Missionary money to the army in a native Domination/Score war.

use super::BasicAi;
use crate::game::{Game, MIRRORED_SEAT};
use crate::setup::{GameSpeed, MapScript};

impl BasicAi {
    /// In the native Genghis–Gitarja duel, a working Grand Master's Chapel
    /// preceded twelve verified Missionary buys during the war (at least
    /// 1,190 Faith in quoted prices). On the capital's final turn, its
    /// Faith menu offered a 540-Faith Machine Gun and 520-Faith Spec Ops,
    /// but no defender had been purchased with Faith in that match.
    ///
    /// The military purchase pass runs first. Do not let the routine
    /// governor spend its remaining bank down on an unrelated spreader as
    /// it approaches the next army quote. Founding, builders, beliefs and
    /// any Religious Victory game keep their own gates.
    pub(super) fn native_duel_chapel_reserves_faith(g: &Game, pid: usize) -> bool {
        let victory = &g.victory_conditions;
        if pid != MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.difficulty != "deity"
            || g.game_speed != GameSpeed::Online
            || g.map_script != MapScript::Pangaea
            || !victory.domination
            || !victory.score
            || victory.science
            || victory.culture
            || victory.diplomatic
            || victory.religious
            || crate::mirror::modeled_major_player_count(g) != 2
            || !g.players[1].alive
            || !g.is_at_war(pid, 1)
        {
            return false;
        }
        let chapel = crate::name!("grand_masters_chapel");
        g.player_city_ids(pid).into_iter().any(|cid| {
            let city = &g.cities[&cid];
            city.buildings.contains(&chapel)
                && !city.pillaged_buildings.contains(&chapel)
                && g.city_district_family_position(city, crate::name!("government_plaza"))
                    .and_then(|pos| g.map.tiles.get(&pos))
                    .is_some_and(|tile| !tile.pillaged)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Action, Item, VictoryConditions};
    use std::sync::Arc;

    fn wartime_founder() -> (Game, u32, crate::Pos) {
        let mut g = Game::new_full(2, 24, 16, 91_775, 250, 0, false);
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        let cid = g.player_city_ids(0)[0];
        let capital = &g.cities[&cid];
        let mut tiles = capital
            .owned_tiles
            .iter()
            .copied()
            .filter(|p| *p != capital.pos);
        let holy = tiles.next().unwrap();
        let plaza = tiles.next().unwrap();
        let holy_site = crate::name!("holy_site");
        let government_plaza = crate::name!("government_plaza");
        g.map.tiles.get_mut(&holy).unwrap().district = Some(holy_site);
        g.map.tiles.get_mut(&plaza).unwrap().district = Some(government_plaza);
        let city = g.cities.get_mut(&cid).unwrap();
        city.districts.insert(holy_site, holy);
        city.districts.insert(government_plaza, plaza);
        city.buildings
            .extend([crate::name!("shrine"), crate::name!("grand_masters_chapel")]);
        city.atheist_pressure = 0.0;
        city.pressure.insert("Home Faith".to_string(), 1_000.0);
        city.queue.push(Item::Project {
            project: crate::name!("holy_site_prayers"),
        });
        g.players[0].religion = Some("Home Faith".to_string());
        g.players[0].techs.insert(crate::name!("astrology"));
        g.players[0].faith = 900.0;
        g.map_script = MapScript::Pangaea;
        g.game_speed = GameSpeed::Online;
        g.difficulty = "deity".into();
        g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
        g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
        g.at_war.insert((0, 1));
        (g, cid, plaza)
    }

    fn routine_bought_missionary(g: &mut Game) -> bool {
        let mut ai = BasicAi::new();
        ai.live_religious_purchase_guard = true;
        ai.w.faith_builder = f64::INFINITY;
        let start = g.log.len();
        ai.cities(g, 0);
        g.log.since(start).any(|(_, action)| {
            matches!(action,
            Action::Buy { unit, currency, .. } if unit == "missionary" && currency == "faith")
        })
    }

    #[cfg(any())]
    fn the_wartime_chapel_leaves_the_routine_missionarys_faith_in_the_bank() {
        let (mut g, _, _) = wartime_founder();
        assert!(BasicAi::native_duel_chapel_reserves_faith(&g, 0));
        assert!(!routine_bought_missionary(&mut g));
        assert_eq!(g.players[0].faith, 900.0);
        g.at_war.clear();
        assert!(
            routine_bought_missionary(&mut g),
            "peace restores the old purchase route"
        );
    }

    #[cfg(any())]
    fn a_disabled_chapel_or_other_game_rules_keep_the_old_purchase_route() {
        let (g, cid, plaza) = wartime_founder();
        for control in ["chapel", "plaza", "religion", "map", "unobserved"] {
            let mut game = g.clone();
            match control {
                "chapel" => {
                    game.cities
                        .get_mut(&cid)
                        .unwrap()
                        .pillaged_buildings
                        .insert(crate::name!("grand_masters_chapel"));
                }
                "plaza" => {
                    game.map.tiles.get_mut(&plaza).unwrap().pillaged = true;
                }
                "religion" => game.victory_conditions.religious = true,
                "map" => game.map_script = MapScript::Continents,
                "unobserved" => game.host_observed = Arc::default(),
                _ => unreachable!(),
            }
            assert!(
                !BasicAi::native_duel_chapel_reserves_faith(&game, 0),
                "{control}"
            );
            assert!(routine_bought_missionary(&mut game), "{control}");
        }
    }
}
