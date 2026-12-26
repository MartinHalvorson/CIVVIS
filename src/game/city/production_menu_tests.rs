//! A shorter production scan must offer every legal order in catalogue order.
use super::*;
use crate::game::install_test_district;

fn capital() -> (Game, u32) {
    let mut g = Game::new_full(2, 28, 18, 71_323, 300, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    let city = g.found_city_for(0, g.units[&settler].pos, None);
    g.remove_unit(settler);
    (g, city)
}

/// The exhaustive menu, including both formation tiers even for a city
/// without infrastructure. Direct edits below need a fresh memo each time.
fn assert_unit_menu(game: &Game, cid: u32) -> Vec<Item> {
    let g = game.clone();
    let mut expected = Vec::new();
    // One menu asked of every unit says what a menu for each says.
    let can_train = g.can_train(0, cid);
    for &unit in g.rules.units.keys() {
        assert_eq!(can_train(unit), g.can_produce(0, cid, &Item::Unit { unit }));
        for item in [
            Item::Unit { unit },
            Item::Formation { unit, formation: 1 },
            Item::Formation { unit, formation: 2 },
        ] {
            if g.can_produce(0, cid, &item) {
                expected.push(item);
            }
        }
    }
    let offered: Vec<_> = g
        .producible_items(0, cid)
        .into_iter()
        .filter(|item| matches!(item, Item::Unit { .. } | Item::Formation { .. }))
        .collect();
    assert_eq!(offered, expected);
    offered
}

#[test]
fn both_formation_tiers_follow_the_city_infrastructure() {
    let (mut g, cid) = capital();
    g.players[0].civ = "Zulu".to_string();
    for civic in ["mercenaries", "nationalism", "mobilization"] {
        g.players[0].civics.insert(Name::new(civic));
    }
    let warrior = |formation| Item::Formation {
        unit: crate::name!("warrior"),
        formation,
    };
    assert!(!assert_unit_menu(&g, cid).contains(&warrior(1)));
    let ikanda = install_test_district(&mut g, cid, "ikanda");
    let menu = assert_unit_menu(&g, cid);
    assert!(menu.contains(&warrior(1)) && menu.contains(&warrior(2)));
    g.map.tiles.get_mut(&ikanda).unwrap().pillaged = true;
    assert!(!assert_unit_menu(&g, cid).contains(&warrior(1)));
    let buildings = &mut g.cities.get_mut(&cid).unwrap().buildings;
    buildings.push(crate::name!("seaport"));
    assert!(!assert_unit_menu(&g, cid).contains(&warrior(1)));
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("military_academy"));
    assert!(assert_unit_menu(&g, cid).contains(&warrior(1)));
}

#[test]
fn a_committed_formation_survives_an_empty_stockpile() {
    let (mut g, cid) = capital();
    g.players[0].civ = "Zulu".to_string();
    g.players[0].civics.insert(crate::name!("nationalism"));
    g.players[0].techs.insert(crate::name!("iron_working"));
    g.players[0]
        .strategic_resources
        .insert(crate::name!("iron"), 0.0);
    install_test_district(&mut g, cid, "ikanda");
    let unit = crate::name!("swordsman");
    let corps = Item::Formation { unit, formation: 1 };
    assert!(!assert_unit_menu(&g, cid).contains(&corps));
    let price = g.unit_resource_cost(cid, &corps);
    assert!(price > 0.0);
    g.cities
        .get_mut(&cid)
        .unwrap()
        .strategic_resource_commitments
        .insert(Game::item_progress_key(&corps), price);
    let menu = assert_unit_menu(&g, cid);
    assert!(!menu.contains(&Item::Unit { unit }));
    assert!(menu.contains(&corps));
}

#[test]
fn society_replacement_needs_the_prerequisite_and_a_working_district() {
    let (mut g, cid) = capital();
    g.players[0].civ = "Zulu".to_string();
    g.players[0].techs.insert(crate::name!("education"));
    let pos = install_test_district(&mut g, cid, "campus");
    let university = Item::Building {
        building: crate::name!("university"),
    };
    let society = Item::Building {
        building: crate::name!("alchemical_society"),
    };
    assert!(!g.can_produce(0, cid, &university));
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("library"));
    assert!(g.can_produce(0, cid, &university));
    assert!(!g.can_produce(0, cid, &society));
    g.game_modes.insert("secret_societies".to_string());
    g.players[0].secret_society = Some("hermetic_order".to_string());
    assert!(!g.can_produce(0, cid, &university));
    assert!(g.can_produce(0, cid, &society));
    g.map.tiles.get_mut(&pos).unwrap().pillaged = true;
    assert!(!g.can_produce(0, cid, &society));
}
