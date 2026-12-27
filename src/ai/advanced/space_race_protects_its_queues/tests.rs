use super::*;
use crate::game::install_test_district;

fn space_game(seed: u64) -> (Game, u32) {
    let mut game = Game::new_full(2, 40, 24, seed, 250, 0, false);
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    let pos = game
        .map
        .tiles
        .iter()
        .find(|(_, tile)| {
            game.rules.is_passable(tile) && !game.rules.is_water(tile) && tile.owner_city.is_none()
        })
        .map(|(pos, _)| *pos)
        .expect("fixture: land tile");
    let cid = game.place_city(0, pos, None);
    game.players[0].techs.insert(crate::name!("rocketry"));
    (game, cid)
}

#[test]
fn active_space_race_closes_lane_lost_off_lane_wonders() {
    let (mut game, cid) = space_game(921_101);
    install_test_district(&mut game, cid, "spaceport");
    game.players[0]
        .science_projects
        .insert("earth_satellite".to_string());

    let mut off = AdvancedAi::targeting(VictoryTarget::Score);
    off.lane_lost = true;
    let plan = off.assess(&game, 0);
    assert!(!off.space_race_closes_off_lane_wonders(&game, 0, &plan));

    let mut on = AdvancedAi::targeting(VictoryTarget::Score);
    on.lane_lost = true;
    on.enable_space_race_protects_its_queues();
    assert!(on.space_race_closes_off_lane_wonders(&game, 0, &plan));
    assert!(on.space_race_active_now(&game, 0, &plan));
}

#[test]
fn spaceport_district_head_and_exoplanet_spaceport_city_are_protected() {
    let (mut game, cid) = space_game(921_102);
    let pad_pos = game.cities[&cid].pos;
    let spaceport_item = Item::District {
        district: crate::name!("spaceport"),
        pos: pad_pos,
    };

    let mut on = AdvancedAi::targeting(VictoryTarget::Science);
    on.enable_racer_seat_claims_the_competition();
    on.enable_space_race_protects_its_queues();
    assert!(on.space_race_holds_spaceport_head(&game, &spaceport_item));
    assert!(!on.space_race_holds_spaceport_head(
        &game,
        &Item::District {
            district: crate::name!("campus"),
            pos: pad_pos,
        }
    ));

    install_test_district(&mut game, cid, "spaceport");
    game.players[0]
        .science_projects
        .insert("exoplanet_expedition".to_string());
    game.players[0].dvp = 8;
    assert!(on.space_race_exoplanet_spares_spaceport_city(&game, 0, cid));

    // Near Diplomatic match point (dvp >= 16), the racer may still claim.
    game.players[0].dvp = 16;
    assert!(!on.space_race_exoplanet_spares_spaceport_city(&game, 0, cid));
}

#[test]
fn lane_lost_keeps_launch_trader_relocation_when_building_spaceport() {
    let (mut game, cid) = (921_103u64..921_163)
        .find_map(|seed| {
            let (game, cid) = space_game(seed);
            let legal = game.producible_items(0, cid).into_iter().any(|item| {
                matches!(item, Item::District { district, .. } if game.district_family(district) == "spaceport")
            });
            legal.then_some((game, cid))
        })
        .expect("fixture: seed with legal Spaceport site");
    let spaceport_item = game
        .producible_items(0, cid)
        .into_iter()
        .find(|item| {
            matches!(item, Item::District { district, .. } if game.district_family(district) == "spaceport")
        })
        .expect("fixture: Spaceport item");
    game.cities
        .get_mut(&cid)
        .unwrap()
        .queue
        .push(spaceport_item);
    assert!(
        AdvancedAi::city_building_spaceport_or_launch(&game, 0, cid).is_some(),
        "fixture: city building Spaceport"
    );

    let mut on = AdvancedAi::targeting(VictoryTarget::Score);
    on.lane_lost = true;
    on.enable_space_race_protects_its_queues();
    assert!(on.space_race_keeps_launch_trader_relocation(&game, 0));

    let mut off = AdvancedAi::targeting(VictoryTarget::Score);
    off.lane_lost = true;
    assert!(!off.space_race_keeps_launch_trader_relocation(&game, 0));
}

#[test]
fn off_legacy_and_frozen_rivals_are_exact_noops() {
    let (mut game, cid) = space_game(921_104);
    install_test_district(&mut game, cid, "spaceport");
    game.players[0]
        .science_projects
        .insert("exoplanet_expedition".to_string());
    let spaceport_item = Item::District {
        district: crate::name!("spaceport"),
        pos: game.cities[&cid].pos,
    };

    let off = AdvancedAi::targeting(VictoryTarget::Science);
    let plan = off.assess(&game, 0);
    assert!(!off.space_race_protects_its_queues);
    assert!(!off.space_race_closes_off_lane_wonders(&game, 0, &plan));
    assert!(!off.space_race_holds_spaceport_head(&game, &spaceport_item));
    assert!(!off.space_race_exoplanet_spares_spaceport_city(&game, 0, cid));
    assert!(!off.space_race_keeps_launch_trader_relocation(&game, 0));

    let mut legacy = AdvancedAi::legacy();
    legacy.enable_space_race_protects_its_queues();
    assert!(!legacy.space_race_closes_off_lane_wonders(&game, 0, &plan));
    assert!(!legacy.space_race_holds_spaceport_head(&game, &spaceport_item));
    assert!(!legacy.space_race_exoplanet_spares_spaceport_city(&game, 0, cid));
    assert!(!legacy.space_race_keeps_launch_trader_relocation(&game, 0));

    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    frozen.enable_racer_seat_claims_the_competition();
    frozen.enable_space_race_protects_its_queues();
    frozen.set_rival_rules_frozen();
    assert!(!frozen.space_race_closes_off_lane_wonders(&game, 0, &plan));
    assert!(!frozen.space_race_holds_spaceport_head(&game, &spaceport_item));
    assert!(!frozen.space_race_exoplanet_spares_spaceport_city(&game, 0, cid));
    assert!(!frozen.space_race_keeps_launch_trader_relocation(&game, 0));
}
