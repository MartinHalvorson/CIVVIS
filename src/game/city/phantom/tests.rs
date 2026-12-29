//! Premier League founding and the team's one pillage after rebellion.

use super::*;

const SITE: Pos = (13, 10);
const FIRST: Pos = (14, 10);
const OTHER: Pos = (12, 10);

fn board(base_ruleset: BaseRuleset, hostile: bool) -> (Game, u32) {
    let mut g = Game::new_with(GameOptions {
        base_ruleset,
        turn_structure: TurnStructure::Simultaneous,
        teams: vec![Some(0), Some(0), Some(1), Some(2)],
        barbarians: false,
        ..GameOptions::new(4, 36, 22, 118_771, 250, 0)
    });
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        *tile = crate::world::Tile::new(tile.pos);
        tile.terrain = crate::name!("grassland");
        tile.continent = Some(1);
    }
    g.players[0].civ = "Rome".into();
    g.players[2].civ = "Egypt".into();
    g.place_city(0, (3, 10), None);
    let rival = g.place_city(2, if hostile { (17, 10) } else { (26, 10) }, None);
    g.cities.get_mut(&rival).unwrap().pop = 28;
    g.current = 0;
    let id = g.spawn_test_unit("settler", 0, SITE);
    (g, id)
}

fn found(g: &mut Game, id: u32) -> u32 {
    g.apply(0, &Action::FoundCity { unit: id }).unwrap();
    g.city_at(SITE).unwrap()
}

fn rebelled() -> (Game, u32) {
    let (mut g, id) = board(BaseRuleset::CplPractice, true);
    let city = found(&mut g, id);
    assert!(g.city_loyalty_per_turn(&g.cities[&city]) < 0.0);
    g.cities.get_mut(&city).unwrap().loyalty = 1.0;
    g.process_loyalty(0);
    let owner = g.cities[&city].owner;
    assert!(g.players[owner].is_free_city);
    for uid in g.player_unit_ids(owner) {
        g.remove_unit(uid);
    }
    for pos in [FIRST, OTHER] {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.owner_city = Some(city);
        tile.improvement = Some(crate::name!("farm"));
        tile.road = 1;
    }
    (g, city)
}

#[cfg(any())]
fn only_a_negative_site_in_practice_requires_four_attackable_neighbors() {
    for rules in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        for hostile in [false, true] {
            let (mut g, id) = board(rules, hostile);
            let ring = g.nbrs(SITE);
            for pos in &ring[..3] {
                g.map.tiles.get_mut(pos).unwrap().terrain = crate::name!("mountain");
            }
            assert_eq!(
                g.speculative_settlement_loyalty_per_turn(0, SITE, None) < 0.0,
                hostile
            );
            let allowed = !hostile || rules != BaseRuleset::CplPractice;
            let action = Action::FoundCity { unit: id };
            assert_eq!(g.can_found_city(id), allowed);
            assert_eq!(g.legal_actions(0).contains(&action), allowed);
            if !allowed {
                assert!(g.apply(0, &action).is_err());
                assert!(g.units.contains_key(&id));
                let fourth = g.map.tiles.get_mut(&ring[0]).unwrap();
                fourth.terrain = crate::name!("coast");
                fourth.feature = Some(crate::name!("ice"));
                assert!(!g.can_found_city(id));
                g.map.tiles.get_mut(&ring[0]).unwrap().feature = None;
                assert!(g.can_found_city(id));
            }
            found(&mut g, id);
        }
    }
}

#[cfg(any())]
fn teammate_cannot_spend_the_same_pillage_twice_even_if_both_orders_were_legal() {
    let (mut g, _) = rebelled();
    let raider = g.spawn_test_unit("horseman", 0, FIRST);
    let ally = g.spawn_test_unit("horseman", 1, OTHER);
    let later = Action::Pillage { unit: ally };
    g.current = 1;
    assert!(g.legal_actions(1).contains(&later));
    g.current = 0;
    g.apply(0, &Action::Pillage { unit: raider }).unwrap();
    g.current = 1;
    assert!(!g.legal_actions(1).contains(&later));
    let before = g.units[&ally].moves_left;
    assert!(g.apply(1, &later).is_err());
    assert_eq!(g.units[&ally].moves_left, before);
    assert!(!g.map.tiles[&OTHER].pillaged);
    assert!(g.pillageable_at(2, OTHER));
}

#[cfg(any())]
fn air_coast_and_road_share_the_allowance_and_refusals_leave_it_open() {
    for mode in ["air", "coast", "road"] {
        let (mut g, city) = rebelled();
        let sea = (15, 10);
        g.map.tiles.get_mut(&sea).unwrap().terrain = crate::name!("coast");
        g.place_city(0, (9, 10), None);
        let bomber = g.spawn_test_unit("bomber", 0, (9, 10));
        g.spawn_test_unit("scout", 0, (14, 11));
        let ship = g.spawn_test_unit("privateer", 0, sea);
        let road = g.spawn_test_unit("horseman", 0, OTHER);
        let air_action = Action::AirPillage {
            unit: bomber,
            target: FIRST,
        };
        let coast_action = Action::CoastalRaid {
            unit: ship,
            target: FIRST,
        };
        let road_action = Action::PillageRoad { unit: road };
        g.units.get_mut(&bomber).unwrap().attacks_left = 0;
        assert!(g.apply(0, &air_action).is_err());
        assert!(!g.league_pillage_spent(0, city));
        g.units.get_mut(&bomber).unwrap().attacks_left = 1;
        let all = [air_action, coast_action, road_action];
        let before = g.legal_actions(0);
        for action in &all {
            assert!(before.contains(action), "{action:?}");
        }
        let which = match mode {
            "air" => 0,
            "coast" => 1,
            _ => 2,
        };
        g.apply(0, &all[which]).unwrap();
        assert!(g.league_pillage_spent(0, city), "{mode}");
        // Restore all targets and re-arm without changing the settlement.
        g.map.tiles.get_mut(&FIRST).unwrap().pillaged = false;
        g.map.tiles.get_mut(&OTHER).unwrap().road = 1;
        g.reset_player_units_for_turn(0);
        let after = g.legal_actions(0);
        for action in &all {
            assert!(!after.contains(action), "{action:?}");
            assert!(g.apply(0, action).is_err(), "{action:?}");
        }
        assert!(!g.air_pillageable_at(0, FIRST));
        assert!(!g.coastal_raid_targets(0, &g.units[&ship]).contains(&FIRST));
        assert!(g.pillageable_at(2, FIRST));
        // A Coastal Raid to capture a civilian remains legal on the same Farm.
        let owner = g.cities[&city].owner;
        g.spawn_test_unit("builder", owner, FIRST);
        assert!(g.coastal_raid_targets(0, &g.units[&ship]).contains(&FIRST));
        g.apply(0, &all[1]).unwrap();
        assert!(!g.map.tiles[&FIRST].pillaged);
        // A route outside this city's territory remains available.
        g.map.tiles.get_mut(&OTHER).unwrap().owner_city = None;
        assert!(g.can_pillage_road(0, &g.units[&road]));
        // A stale city id after razing must not block a neutral route.
        g.cities.remove(&city);
        g.map.tiles.get_mut(&OTHER).unwrap().owner_city = Some(city);
        assert!(g.can_pillage_road(0, &g.units[&road]));
    }
}

#[cfg(any())]
fn separate_district_layers_share_one_pillage_even_after_save_and_capture() {
    let (mut g, city) = rebelled();
    let tile = g.map.tiles.get_mut(&FIRST).unwrap();
    tile.improvement = None;
    tile.district = Some(crate::name!("campus"));
    let c = g.cities.get_mut(&city).unwrap();
    c.districts.insert(crate::name!("campus"), FIRST);
    c.buildings.push(crate::name!("library"));
    let uid = g.spawn_test_unit("horseman", 1, FIRST);
    let pending = serde_json::to_string(&g).unwrap();
    let mut g: Game = serde_json::from_str(&pending).unwrap();
    g.current = 1;
    g.apply(1, &Action::Pillage { unit: uid }).unwrap();
    assert!(
        g.pillageable_at(2, FIRST),
        "the district itself is still available"
    );
    assert!(!g.pillageable_at(1, FIRST));
    let saved = serde_json::to_string(&g).unwrap();
    let mut restored: Game = serde_json::from_str(&saved).unwrap();
    restored.transfer_city(city, 2, true);
    restored.at_war.insert((0, 2));
    assert!(restored.league_pillage_spent(0, city));
    assert!(!restored.pillageable_at(0, OTHER));
    assert!(!restored.pillageable_after_declaring(1, OTHER));
    assert!(restored.pillageable_after_declaring(3, OTHER));
    let legacy = pending.replace(",\"phantom_city\":\"Rebelled\"", "");
    assert_ne!(legacy, pending);
    let mut old: Game = serde_json::from_str(&legacy).unwrap();
    old.current = 1;
    old.apply(1, &Action::Pillage { unit: uid }).unwrap();
    assert!(old.pillageable_at(1, FIRST));
}

#[cfg(any())]
fn history_is_local_to_the_team_and_does_not_disclose_hidden_rebellions() {
    let (mut g, city) = rebelled();
    let uid = g.spawn_test_unit("horseman", 0, FIRST);
    let ally = g.spawn_test_unit("horseman", 1, OTHER);
    g.apply(0, &Action::Pillage { unit: uid }).unwrap();
    g.current = 1;
    let view = g.player_decision_view(1);
    assert!(view.league_pillage_spent(1, city));
    assert!(!view.can_unit_pillage(1, &view.units[&ally]));
    assert!(!view
        .legal_actions(1)
        .contains(&Action::Pillage { unit: ally }));
    let rival = g.player_decision_view(2);
    assert!(!rival.league_pillage_spent(0, city));
    assert!(!rival.league_pillage_spent(1, city));
    g.transfer_city(city, 2, false);
    let owner = g.player_decision_view(2);
    assert_eq!(owner.cities[&city].phantom_city, None);
    assert_eq!(g.cities[&city].phantom_city, Some(PhantomCity::Rebelled));
}

#[cfg(any())]
fn peaceful_transfer_or_later_unhappiness_is_not_a_negative_founding_and_rebellion() {
    for hostile in [false, true] {
        let (mut g, id) = board(BaseRuleset::CplPractice, hostile);
        let city = found(&mut g, id);
        if hostile {
            g.transfer_city(city, 2, false);
            g.at_war.insert((0, 2));
        } else {
            g.revolt_to_free_cities(city, 0);
        }
        for pos in [FIRST, OTHER] {
            let tile = g.map.tiles.get_mut(&pos).unwrap();
            tile.owner_city = Some(city);
            tile.improvement = Some(crate::name!("farm"));
            let uid = g.spawn_test_unit("horseman", 0, pos);
            g.apply(0, &Action::Pillage { unit: uid }).unwrap();
        }
        assert!(!g.league_pillage_spent(0, city));
    }
}

#[cfg(any())]
fn ordinary_rules_allow_pillaging_a_rebellion_more_than_once() {
    for rules in [BaseRuleset::Civ6, BaseRuleset::Bbg] {
        let (mut g, id) = board(rules, true);
        let city = found(&mut g, id);
        assert!(g.city_loyalty_per_turn(&g.cities[&city]) < 0.0);
        g.revolt_to_free_cities(city, 0);
        assert_eq!(g.cities[&city].phantom_city, None);
        for pos in [FIRST, OTHER] {
            let tile = g.map.tiles.get_mut(&pos).unwrap();
            tile.owner_city = Some(city);
            tile.improvement = Some(crate::name!("farm"));
            let uid = g.spawn_test_unit("horseman", 0, pos);
            g.apply(0, &Action::Pillage { unit: uid }).unwrap();
        }
    }
}
