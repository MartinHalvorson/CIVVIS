use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::name;

#[test]
fn target_capturers_and_rams_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("killer-blow-defenders-target-capturers-and-rams", |ai| {
        ai.killer_blow_defenders_target_capturers_and_rams
    });
}

fn siege_defense_board() -> (Game, u32, u32, u32) {
    let mut g = Game::new_full(2, 24, 16, 79_202, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    g.board_written();
    let cid = g.found_city_for(0, (8, 8), None);
    {
        let c = g.cities.get_mut(&cid).unwrap();
        c.buildings.push(name!("walls"));
        c.wall_hp = 60;
        c.hp = 170;
    }
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    let knight = g.spawn_test_unit("knight", 1, (10, 8));
    let ram = g.spawn_test_unit("battering_ram", 1, (9, 8));
    (g, cid, knight, ram)
}

#[test]
fn damaged_walled_city_prioritizes_approaching_knight_and_ram_and_frozen_stays_unchanged() {
    let (g, _cid, knight, ram) = siege_defense_board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_killer_blow_defenders_target_capturers_and_rams();

    // Off and frozen both return 0.0.
    let stock = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(stock.capturer_and_ram_wall_scale(&g, 0, knight), 0.0);
    assert_eq!(stock.capturer_and_ram_wall_scale(&g, 0, ram), 0.0);

    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert_eq!(frozen.capturer_and_ram_wall_scale(&g, 0, knight), 0.0);
    assert_eq!(frozen.capturer_and_ram_wall_scale(&g, 0, ram), 0.0);

    // Enabled planning seat elevates both the Battering Ram and the approaching Knight.
    assert!(ai.capturer_and_ram_wall_scale(&g, 0, ram) >= 1.3);
    assert!(ai.capturer_and_ram_wall_scale(&g, 0, knight) >= 1.3);
    assert!(
        ai.wall_threat_scale(&g, 0, knight) > stock.wall_threat_scale(&g, 0, knight),
        "wall_threat_scale must lift approaching capturer on damaged walls"
    );
    assert!(
        ai.wall_threat_scale(&g, 0, ram) > stock.wall_threat_scale(&g, 0, ram),
        "wall_threat_scale must target Battering Ram beside walled city"
    );
}
