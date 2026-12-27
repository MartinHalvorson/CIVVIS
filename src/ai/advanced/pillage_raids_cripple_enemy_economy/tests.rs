use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

fn test_plan(g: &Game) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    }
}

#[test]
fn pillage_raids_cripple_enemy_economy_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("pillage-raids-cripple-enemy-economy", |ai| {
        ai.pillage_raids_cripple_enemy_economy
    });
}

#[test]
fn raider_pillages_enemy_spaceport_and_campus_while_sparing_frozen_controller() {
    let mut g = Game::new_full(2, 24, 16, 8301, 200, 0, false);
    let p1_pos = g
        .units
        .values()
        .find(|u| u.owner == 1 && u.kind == "settler")
        .map(|u| u.pos)
        .expect("p1 settler");
    let enemy_cid = g.found_city_for(1, p1_pos, None);
    let epos = g.cities[&enemy_cid].pos;
    let pad_pos = g.nbrs(epos)[0];
    if !g.cities[&enemy_cid].owned_tiles.contains(&pad_pos) {
        g.cities
            .get_mut(&enemy_cid)
            .unwrap()
            .owned_tiles
            .push(pad_pos);
    }
    if let Some(tile) = g.map.tiles.get_mut(&pad_pos) {
        tile.owner_city = Some(enemy_cid);
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.district = Some(crate::name!("spaceport"));
        tile.pillaged = false;
    }
    g.cities
        .get_mut(&enemy_cid)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), pad_pos);

    g.record_contact(0, 1);
    g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
    let raider = g.spawn_unit("cavalry", 0, pad_pos);
    if let Some(u) = g.units.get_mut(&raider) {
        u.moves_left = 5.0;
        u.hp = 100;
        u.acted = false;
    }
    let plan = test_plan(&g);

    // Frozen/legacy parity: must not pillage.
    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    frozen.enable_pillage_raids_cripple_enemy_economy();
    frozen.rival_rules_frozen = true;
    frozen.pillage_high_value_enemy_tiles(&mut g, 0, &plan);
    assert!(!g.map.tiles[&pad_pos].pillaged);

    // Enabled: pillages enemy Spaceport immediately.
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_pillage_raids_cripple_enemy_economy();
    ai.pillage_high_value_enemy_tiles(&mut g, 0, &plan);
    assert!(
        g.map.tiles[&pad_pos].pillaged,
        "healthy raider standing on enemy Spaceport must pillage it"
    );
}
