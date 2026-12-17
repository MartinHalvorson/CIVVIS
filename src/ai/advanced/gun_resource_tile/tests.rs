use super::super::*;

/// One city of ours, Military Engineering and Metal Casting known (the
/// Bombard needs Niter), no Niter drawn, and an unowned plains tile in the
/// city's ring `ring` whose Niter `beside` says whether the tile touches the
/// city's own. Returns the game, the city and the deposit.
fn niter_case(ring: i32, beside: bool) -> (Game, u32, crate::Pos) {
    let mut g = Game::new_full(2, 40, 26, 81_407, 500, 0, false);
    g.current = 0;
    let settler = g
        .units
        .values()
        .find(|u| u.kind == "settler" && u.owner == 0)
        .map(|u| u.pos)
        .expect("our settler");
    let city = g.found_city_for(0, settler, None);
    g.players[0]
        .techs
        .extend(["military_engineering", "metal_casting"].map(crate::name::Name::new));
    let centre = g.cities[&city].pos;
    // No deposit of the map's own nearby: the fixture's is the only one.
    for pos in g.wdisk(centre, 6) {
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            if matches!(
                tile.resource.as_ref().map(|r| r.as_str()),
                Some("niter" | "oil")
            ) {
                tile.resource = None;
            }
        }
    }
    let ours = |g: &Game, pos: crate::Pos| {
        g.nbrs(pos).into_iter().any(|n| {
            g.map
                .tiles
                .get(&n)
                .is_some_and(|t| t.owner_city == Some(city))
        })
    };
    let land = |g: &Game, pos: crate::Pos| {
        g.map.get(pos).is_some_and(|tile| {
            tile.owner_city.is_none() && g.rules.is_passable(tile) && !g.rules.is_water(tile)
        })
    };
    let deposit = g
        .wdisk(centre, ring)
        .into_iter()
        .find(|pos| {
            g.wdist(*pos, centre) == ring
                && land(&g, *pos)
                && ours(&g, *pos) == beside
                && (beside
                    || g.nbrs(*pos)
                        .into_iter()
                        .any(|n| land(&g, n) && ours(&g, n) && g.wdist(n, centre) <= 3))
        })
        .expect("an unowned deposit tile for the fixture");
    {
        let tile = g.map.tiles.get_mut(&deposit).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = Some(crate::name!("niter"));
    }
    for pos in g.wdisk(centre, 4) {
        g.players[0].explored.insert(pos);
    }
    g.players[0].gold = 500.0;
    assert_eq!(g.strategic_resource_rate(0, "niter"), 0.0);
    (g, city, deposit)
}

fn plan() -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: 0,
        rush: false,
    }
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai
}

#[test]
fn artillery_wants_its_oil() {
    let (mut g, _, _) = niter_case(2, true);
    g.players[0]
        .techs
        .extend(["steel", "refining"].map(crate::name::Name::new));
    assert!(armed()
        .gun_tile_resources_wanted(&g, 0)
        .contains(&crate::name!("oil")));
}

/// A land deposit already inside our borders waits on its Builder, so no
/// tile is wanted; a sea one (an Offshore Oil Rig waits on Plastics) does not
/// stand in for it.
#[test]
fn an_owned_land_deposit_stops_the_want_and_a_sea_one_does_not() {
    let (mut g, city, _) = niter_case(2, true);
    g.players[0]
        .techs
        .extend(["steel", "refining"].map(crate::name::Name::new));
    let centre = g.cities[&city].pos;
    let ours = g
        .wdisk(centre, 1)
        .into_iter()
        .find(|pos| *pos != centre && g.map.tiles[pos].owner_city == Some(city))
        .expect("a ring-one tile of ours");
    {
        let tile = g.map.tiles.get_mut(&ours).unwrap();
        tile.terrain = crate::name!("desert");
        tile.feature = None;
        tile.district = None;
        tile.wonder = None;
        tile.resource = Some(crate::name!("oil"));
    }
    let oil = crate::name!("oil");
    assert!(!armed().gun_tile_resources_wanted(&g, 0).contains(&oil));
    g.map.tiles.get_mut(&ours).unwrap().terrain = crate::name!("coast");
    assert!(armed().gun_tile_resources_wanted(&g, 0).contains(&oil));
}
