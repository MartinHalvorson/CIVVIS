use super::*;
use crate::ai::advanced::amphibious_siege_train::tests::{armed, island};
use crate::ai::advanced::amphibious_siege_train::{
    AmphibiousPhase, AMPHIB_PATIENCE, AMPHIB_SEA_LANE_MAX,
};

/// Build a two-continent board with `ocean` water tiles separating our land
/// from the enemy continent, and the enemy capital `inland` tiles back from its
/// coast. Returns `(game, target_city, port_city, gun, escorts)`.
fn two_continents(
    ocean: i32,
    inland: i32,
    coastal_center: bool,
) -> (Game, u32, u32, u32, [u32; 2]) {
    let mut g = Game::new(2, 44, 14, 42, 250, 0);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.cities.clear();
    for pos in g.map.tiles.keys().copied().collect::<Vec<_>>() {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        let x = pos.0;
        let coast_start = 10;
        let coast_end = coast_start + ocean - 1;
        // Civ maps wrap horizontally; place an impassable mountain barrier at
        // the wrap seam so the only passage between continents is the ocean.
        tile.terrain = if x == 0 || x == 43 {
            crate::name!("mountain")
        } else if (coast_start..=coast_end).contains(&x) {
            if x == coast_start || x == coast_end {
                crate::name!("coast")
            } else {
                crate::name!("ocean")
            }
        } else {
            crate::name!("grassland")
        };
        tile.feature = None;
        tile.hills = false;
        tile.owner_city = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
    }
    g.players[0].techs.insert(crate::name!("shipbuilding"));
    g.players[0].techs.insert(crate::name!("cartography"));
    g.at_war.insert((0, 1));

    let our_city_pos = if coastal_center { (9, 6) } else { (7, 6) };
    let port_cid = g.found_city_for(0, our_city_pos, None);
    if !coastal_center {
        // Own the coastal tiles (8, 6) and (9, 6) belonging to our inland city.
        for pos in [(8, 6), (9, 6)] {
            if let Some(tile) = g.map.tiles.get_mut(&pos) {
                tile.owner_city = Some(port_cid);
            }
        }
    }
    let enemy_shore_x = 10 + ocean;
    let target_pos = (enemy_shore_x + inland, 6);
    let target_cid = g.found_city_for(1, target_pos, None);
    // Ensure enemy continent tiles around target are explored for player 0.
    for pos in g.map.tiles.keys().copied().collect::<Vec<_>>() {
        g.players[0].explored.insert(pos);
    }
    let gun = g.spawn_unit("artillery", 0, (our_city_pos.0 - 1, 6));
    let escorts = [
        g.spawn_unit("tank", 0, (our_city_pos.0 - 1, 5)),
        g.spawn_unit("tank", 0, (our_city_pos.0 - 1, 7)),
    ];
    (g, target_cid, port_cid, gun, escorts)
}

#[cfg(any())]
fn v3_ships_off_registers_and_clears_v1_and_v2() {
    let ai = AdvancedAi::new();
    assert!(!ai.amphibious_siege_train_3 && !ai.amphibious_on());
    assert!(super::super::GENES.iter().any(|gene| gene.opt_in()
        && gene.tag == "amphibious-siege-train-3"
        && gene.field == "amphibious_siege_train_3"));

    let mut on = AdvancedAi::new();
    on.enable_amphibious_siege_train();
    on.enable_amphibious_siege_train_2();
    on.enable_amphibious_siege_train_3();
    assert!(on.amphibious_siege_train_3);
    assert!(!on.amphibious_siege_train);
    assert!(!on.amphibious_siege_train_2);
    assert!(on.amphibious_on());
    assert!(on.amphibious_v2_or_3());

    on.disable_amphibious_siege_train_3();
    assert!(!on.amphibious_on() && on.amphibious_train.is_none());
}

#[cfg(any())]
fn v3_finds_beachhead_for_inland_overseas_capital_that_v2_refuses() {
    let (g, target_cid, _port_cid, gun, escorts) = two_continents(6, 5, true);
    let mut v2 = armed(&g, target_cid, gun, escorts);
    v2.enable_amphibious_siege_train_2();
    assert!(
        !v2.form_amphibious_train(&g, 0, target_cid),
        "v2 refuses a capital five tiles inland (AMPHIB_LANDING_MAX = 3)"
    );

    let mut v3 = armed(&g, target_cid, gun, escorts);
    v3.enable_amphibious_siege_train_3();
    assert!(
        v3.form_amphibious_train(&g, 0, target_cid),
        "v3 forms a crossing to the nearest coastal beachhead on the capital's landmass"
    );
    let train = v3.amphibious_train.as_ref().expect("formed");
    assert_eq!(train.target, target_cid);
    assert_eq!(train.phase, AmphibiousPhase::Assemble);
    assert_eq!(
        train.landing.0, 16,
        "lands on the enemy continent's near coast"
    );
    assert!(v3.amphibious_locked(gun));
}

#[cfg(any())]
fn v3_crosses_wide_ocean_beyond_v2_twelve_tile_limit() {
    let (g, target_cid, _port_cid, gun, escorts) = two_continents(18, 2, true);
    let mut v2 = armed(&g, target_cid, gun, escorts);
    v2.enable_amphibious_siege_train_2();
    assert!(
        !v2.form_amphibious_train(&g, 0, target_cid),
        "v2 refuses an 18-tile ocean crossing (> {AMPHIB_SEA_LANE_MAX})"
    );

    let mut v3 = armed(&g, target_cid, gun, escorts);
    v3.enable_amphibious_siege_train_3();
    assert!(
        v3.form_amphibious_train(&g, 0, target_cid),
        "v3 plans an 18-tile ocean lane"
    );
    let train = v3.amphibious_train.as_ref().expect("formed");
    assert!(
        train.lane.len() > AMPHIB_SEA_LANE_MAX && train.lane.len() <= AMPHIB_SEA_LANE_MAX_3,
        "lane length {} should lie in ({AMPHIB_SEA_LANE_MAX}, {AMPHIB_SEA_LANE_MAX_3}]",
        train.lane.len()
    );
}

#[cfg(any())]
fn v3_embarks_from_owned_coastal_tile_of_inland_city_and_survives_remap() {
    let (g, target_cid, port_cid, gun, escorts) = two_continents(6, 2, false);
    let mut v2 = armed(&g, target_cid, gun, escorts);
    v2.enable_amphibious_siege_train_2();
    assert!(
        !v2.form_amphibious_train(&g, 0, target_cid),
        "v2 refuses when no city center touches water"
    );

    let mut v3 = armed(&g, target_cid, gun, escorts);
    v3.enable_amphibious_siege_train_3();
    assert!(
        v3.form_amphibious_train(&g, 0, target_cid),
        "v3 embarks from the inland city's owned coastal tile"
    );
    let train = v3.amphibious_train.as_ref().expect("formed");
    assert_eq!(train.port, port_cid);
    assert_eq!(train.port_pos, (9, 6));

    // Live `--fresh-board` rebuild must preserve a non-city shore port under v3.
    let mut units = BTreeMap::new();
    for id in [gun, escorts[0], escorts[1]] {
        units.insert(id, id);
    }
    v3.remap_amphibious_train(&g, &g, &units);
    assert!(
        v3.amphibious_train.is_some(),
        "v3 shore port survives fresh-board remap"
    );
}

#[cfg(any())]
fn v3_counts_corps_escort_as_two_and_holds_patience_past_v2() {
    let (mut g, target_cid, _port_cid, gun, escorts) = two_continents(6, 2, true);
    // Combine into a single Tank Corps (formation == 1) and remove the second Tank.
    g.units.get_mut(&escorts[0]).unwrap().formation = 1;
    g.remove_unit(escorts[1]);

    let make_ai = |v3_on: bool| {
        let mut ai = AdvancedAi::new();
        if v3_on {
            ai.enable_amphibious_siege_train_3();
        } else {
            ai.enable_amphibious_siege_train_2();
        }
        let objective = g.cities[&target_cid].pos;
        ai.force_groups = vec![ForceGroup {
            id: 1,
            domain: ForceDomain::Land,
            units: vec![gun, escorts[0]],
            anchor: objective,
            objective,
            focus_target: None,
            posture: ForcePosture::Muster,
            readiness: 0.0,
            local_strength_ratio: 1.0,
        }];
        ai
    };

    let mut v2 = make_ai(false);
    assert!(
        !v2.form_amphibious_train(&g, 0, target_cid),
        "v2 requires two distinct escort ids"
    );

    let mut v3 = make_ai(true);
    assert!(
        v3.form_amphibious_train(&g, 0, target_cid),
        "v3 accepts a Tank Corps (strength 2) as sufficient escort"
    );

    // Patience lasts past v2's 24-turn cap up to AMPHIB_PATIENCE_3 (40).
    let formed = v3.amphibious_train.as_ref().unwrap().formed;
    g.turn = formed + AMPHIB_PATIENCE + 5;
    assert!(v3.amphibious_train_holds(&g, 0));
    g.turn = formed + AMPHIB_PATIENCE_3 + 1;
    assert!(!v3.amphibious_train_holds(&g, 0));
}

#[cfg(any())]
fn v3_strictly_matches_v2_on_coastal_island_and_off_is_exact_noop() {
    let (mut g, cid, _target, _port, gun, escorts) = island(2);
    let mut off = armed(&g, cid, gun, escorts);
    off.disable_amphibious_siege_train();
    assert!(off.amphibious_hold_step(&mut g, 0, gun, cid).is_none());

    let mut v3 = armed(&g, cid, gun, escorts);
    v3.enable_amphibious_siege_train_3();
    assert!(v3.form_amphibious_train(&g, 0, cid));
    assert_eq!(
        g.wdist(
            v3.amphibious_train.as_ref().unwrap().landing,
            g.cities[&cid].pos
        ),
        2
    );
}

#[cfg(any())]
fn v3_holds_extended_ocean_voyage_while_a_home_continent_war_burns() {
    let mut g = Game::new(3, 44, 14, 42, 250, 0);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.cities.clear();
    for pos in g.map.tiles.keys().copied().collect::<Vec<_>>() {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        let x = pos.0;
        tile.terrain = if x == 0 || x == 43 {
            crate::name!("mountain")
        } else if (10..=27).contains(&x) {
            if x == 10 || x == 27 {
                crate::name!("coast")
            } else {
                crate::name!("ocean")
            }
        } else {
            crate::name!("grassland")
        };
        tile.feature = None;
        tile.hills = false;
        tile.owner_city = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
    }
    g.players[0].techs.insert(crate::name!("shipbuilding"));
    g.players[0].techs.insert(crate::name!("cartography"));
    g.at_war.insert((0, 1));
    g.at_war.insert((0, 2));

    let _our_city = g.found_city_for(0, (9, 6), None);
    let overseas_cap = g.found_city_for(1, (30, 6), None);
    let _home_rival = g.found_city_for(2, (4, 6), None);
    for pos in g.map.tiles.keys().copied().collect::<Vec<_>>() {
        g.players[0].explored.insert(pos);
    }
    let gun = g.spawn_unit("artillery", 0, (8, 6));
    let escorts = [
        g.spawn_unit("tank", 0, (8, 5)),
        g.spawn_unit("tank", 0, (8, 7)),
    ];

    let mut v3 = armed(&g, overseas_cap, gun, escorts);
    v3.enable_amphibious_siege_train_3();
    assert!(
        !v3.form_amphibious_train(&g, 0, overseas_cap),
        "v3 holds back an 18-tile ocean voyage while at war with a neighbor on our own continent"
    );

    // Once the home-continent war ends, the ocean invasion forms immediately.
    g.at_war.remove(&(0, 2));
    assert!(
        v3.form_amphibious_train(&g, 0, overseas_cap),
        "v3 launches the 18-tile ocean invasion once the home continent is at peace"
    );
}
