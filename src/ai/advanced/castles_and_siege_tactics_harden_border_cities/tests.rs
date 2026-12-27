use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::name;

#[test]
fn border_wall_tiers_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("castles-and-siege-tactics-harden-border-cities", |ai| {
        ai.castles_and_siege_tactics_harden_border_cities
    });
}

fn border_tier_board() -> (Game, u32) {
    let mut g = Game::new_full(2, 28, 16, 79_101, 250, 0, false);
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
    let cid = g.found_city_for(0, (6, 6), None);
    let _rival = g.found_city_for(1, (12, 6), None);
    g.record_contact(0, 1);
    g.players[0].techs.insert(name!("masonry"));
    g.players[0].techs.insert(name!("castles"));
    {
        let c = g.cities.get_mut(&cid).unwrap();
        c.buildings.push(name!("walls"));
        c.wall_hp = 100;
        c.hp = CITY_MAX_HP;
        c.queue.clear();
    }
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cid,
        crate::rules::Yields {
            production: 45.0,
            ..Default::default()
        },
    );
    std::sync::Arc::make_mut(&mut g.observed_military_power).insert(0, 100.0);
    std::sync::Arc::make_mut(&mut g.observed_military_power).insert(1, 200.0);
    (g, cid)
}

#[test]
fn peacetime_stronger_neighbor_triggers_medieval_walls_and_frozen_stays_unchanged() {
    let (mut g, cid) = border_tier_board();
    let medieval = Item::Building {
        building: name!("medieval_walls"),
    };
    assert!(g.can_produce(0, cid, &medieval));

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_castles_and_siege_tactics_harden_border_cities();

    // Frozen rival stays a strict no-op.
    let mut frozen_g = g.clone();
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    frozen.claim_border_wall_tiers(&mut frozen_g, 0);
    assert!(frozen_g.cities[&cid].queue.is_empty());

    // Enabled planning seat claims Medieval Walls even before hostility/denunciation.
    ai.claim_border_wall_tiers(&mut g, 0);
    assert_eq!(g.cities[&cid].queue.first(), Some(&medieval));
}

#[test]
fn border_wall_tiers_spares_friendly_neighbors_and_near_done_heads() {
    let (mut g, cid) = border_tier_board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_castles_and_siege_tactics_harden_border_cities();

    // Declared friendship stands down peacetime wall climbing.
    let mut friend_g = g.clone();
    friend_g.players[0].friends_until.insert(1, 300);
    friend_g.players[1].friends_until.insert(0, 300);
    ai.claim_border_wall_tiers(&mut friend_g, 0);
    assert!(friend_g.cities[&cid].queue.is_empty());

    // A nearly done head (<= 1 turn) is never interrupted.
    let monument = Item::Building {
        building: name!("monument"),
    };
    g.cities.get_mut(&cid).unwrap().queue = vec![monument.clone()];
    g.cities
        .get_mut(&cid)
        .unwrap()
        .production_progress
        .insert(Game::item_progress_key(&monument), 55.0);
    ai.claim_border_wall_tiers(&mut g, 0);
    assert_eq!(g.cities[&cid].queue.first(), Some(&monument));
}
