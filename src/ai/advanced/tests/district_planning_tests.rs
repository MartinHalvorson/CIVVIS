//! Tests of `advanced/district_planning.rs`: each calls methods of that module and no
//! other domain module's.
//!
//! Moved verbatim out of `advanced/tests.rs` (2026-11-04); a `super::` path
//! there is `super::super::` here. Shared fixtures stay in `tests.rs` and
//! arrive through `use super::*`.

use super::*;

#[cfg(any())]
fn coast_pairs_count_coast_and_lake_neighbours_in_twos() {
    let (mut game, _city, center) = planning_capital();
    let around = game.nbrs(center);
    for p in around.iter() {
        game.map.tiles.get_mut(p).unwrap().terrain = crate::name!("grassland");
    }
    assert_eq!(AdvancedAi::coast_pairs(&game, center), 0);
    game.map.tiles.get_mut(&around[0]).unwrap().terrain = crate::name!("coast");
    assert_eq!(
        AdvancedAi::coast_pairs(&game, center),
        0,
        "one tile is half a pair"
    );
    game.map.tiles.get_mut(&around[1]).unwrap().terrain = crate::name!("lake");
    game.map.tiles.get_mut(&around[2]).unwrap().terrain = crate::name!("coast");
    assert_eq!(AdvancedAi::coast_pairs(&game, center), 1);
    assert!(
        AdvancedAi::keeps_the_coast_credit(
            &game,
            0,
            crate::name!("commercial_hub"),
            center,
            around[3]
        ),
        "a district outside Great Nusantara always passes"
    );
}

#[cfg(any())]
fn great_nusantara_guards_a_theater_square_like_the_other_three() {
    let (mut game, _city, center) = planning_capital();
    game.players[0].civ = "Indonesia".to_string();
    let around = game.nbrs(center);
    game.map.tiles.get_mut(&around[0]).unwrap().terrain = crate::name!("coast");
    game.map.tiles.get_mut(&around[1]).unwrap().terrain = crate::name!("coast");
    assert_eq!(AdvancedAi::coast_pairs(&game, center), 1);
    assert_eq!(AdvancedAi::coast_pairs(&game, around[3]), 0);
    for district in ["campus", "holy_site", "industrial_zone", "theater_square"] {
        assert!(
            !AdvancedAi::keeps_the_coast_credit(
                &game,
                0,
                crate::name::Name::new(district),
                center,
                around[3]
            ),
            "{district} must not trade a Coast pair away"
        );
    }
}

#[cfg(any())]
fn resite_keeps_dry_ground_and_prefers_drier_clean_sites() {
    let (mut game, city, center) = planning_capital();
    let around = game.nbrs(center);
    for p in around.iter() {
        let tile = game.map.tiles.get_mut(p).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.coastal_lowland = 0;
        tile.flooded = false;
        tile.submerged = false;
    }
    let from = around[0];
    let lowland = around[1];
    let dry_clean = around[2];
    game.map.tiles.get_mut(&lowland).unwrap().coastal_lowland = 2;

    // Dry -> coastal lowland is refused without a Flood Barrier.
    assert!(!AdvancedAi::keeps_dry_ground(&game, city, from, lowland));
    // Dry -> dry is allowed.
    assert!(AdvancedAi::keeps_dry_ground(&game, city, from, dry_clean));
    // Lower flood band (3m = risk 1) -> worse flood band (1m = risk 3) is refused.
    game.map.tiles.get_mut(&dry_clean).unwrap().coastal_lowland = 3;
    game.map.tiles.get_mut(&lowland).unwrap().coastal_lowland = 1;
    assert!(!AdvancedAi::keeps_dry_ground(
        &game, city, dry_clean, lowland
    ));
    // Worse flood band (1m) -> safer flood band (3m) or dry is allowed.
    assert!(AdvancedAi::keeps_dry_ground(
        &game, city, lowland, dry_clean
    ));
    assert!(AdvancedAi::keeps_dry_ground(&game, city, lowland, from));

    // An unpillaged Flood Barrier lifts the guard; a pillaged one does not.
    let barrier = crate::name!("flood_barrier");
    game.cities.get_mut(&city).unwrap().buildings.push(barrier);
    assert!(AdvancedAi::keeps_dry_ground(&game, city, from, lowland));
    game.cities
        .get_mut(&city)
        .unwrap()
        .pillaged_buildings
        .insert(barrier);
    assert!(!AdvancedAi::keeps_dry_ground(&game, city, from, lowland));
}

#[cfg(any())]
fn resite_bulldozing_spaceport_avoids_coastal_lowland_and_picks_dry_clean_plot() {
    let (mut game, city, center) = planning_capital();
    game.players[0].techs.insert(crate::name!("rocketry"));
    let owned: Vec<Pos> = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .filter(|pos| *pos != center)
        .collect();
    assert!(owned.len() >= 3);
    for &pos in &owned {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = Some(crate::name!("farm"));
        tile.coastal_lowland = 0;
        tile.flooded = false;
        tile.submerged = false;
    }
    // Leave only two clean plots: an earlier-ordered 2m lowland plot and a
    // later-ordered dry plot, mirroring Tbilisi t140 in 231830Z.
    let mut sorted = owned.clone();
    sorted.sort();
    let lowland = sorted[0];
    let dry_clean = sorted[1];
    let from = sorted[2];
    game.map.tiles.get_mut(&lowland).unwrap().improvement = None;
    game.map.tiles.get_mut(&lowland).unwrap().coastal_lowland = 2;
    game.map.tiles.get_mut(&dry_clean).unwrap().improvement = None;

    let mut ai = AdvancedAi::new();
    ai.enable_districts_price_the_improvement();
    ai.snapshot_bulldoze_sites(&game, 0);

    let pad = crate::name!("spaceport");
    game.apply(
        0,
        &Action::Produce {
            city,
            item: Item::District {
                district: pad,
                pos: from,
            },
        },
    )
    .expect("place spaceport on dry improved plot");

    ai.resite_bulldozing_districts(&mut game, 0);
    assert_eq!(
        game.cities[&city].queue.first(),
        Some(&Item::District {
            district: pad,
            pos: dry_clean,
        }),
        "spaceport must move to the dry clean plot instead of coastal lowland"
    );

    // If the only clean plot is coastal lowland, keep the dry improved plot.
    let mut only_lowland = game.clone();
    only_lowland
        .map
        .tiles
        .get_mut(&dry_clean)
        .unwrap()
        .district_foundation = None;
    only_lowland
        .map
        .tiles
        .get_mut(&dry_clean)
        .unwrap()
        .improvement = Some(crate::name!("farm"));
    only_lowland.cities.get_mut(&city).unwrap().queue.clear();
    let mut ai2 = AdvancedAi::new();
    ai2.enable_districts_price_the_improvement();
    ai2.snapshot_bulldoze_sites(&only_lowland, 0);
    only_lowland
        .apply(
            0,
            &Action::Produce {
                city,
                item: Item::District {
                    district: pad,
                    pos: from,
                },
            },
        )
        .expect("place spaceport on dry improved plot");
    ai2.resite_bulldozing_districts(&mut only_lowland, 0);
    assert_eq!(
        only_lowland.cities[&city].queue.first(),
        Some(&Item::District {
            district: pad,
            pos: from,
        }),
        "spaceport must stay on dry ground when the only clean alternative is lowland"
    );
}
