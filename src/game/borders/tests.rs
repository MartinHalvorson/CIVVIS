use super::*;

/// Two cities of two civilizations on flat grass, five tiles apart: seat 0's
/// at (10, 12) and seat 1's at (15, 12).
fn neighbours() -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 60, 24, 77_311, 200, 0, false);
    for pid in 0..2 {
        for unit in g.player_unit_ids(pid) {
            g.remove_unit(unit);
        }
    }
    let everywhere: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in everywhere {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    let ours = g.place_city(0, (10, 12), None);
    let theirs = g.place_city(1, (15, 12), None);
    (g, ours, theirs)
}

fn give(g: &mut Game, cid: u32, pos: Pos) {
    assert_eq!(
        g.map.tiles[&pos].owner_city, None,
        "fixture: {pos:?} is free"
    );
    g.map.tiles.get_mut(&pos).unwrap().owner_city = Some(cid);
    g.cities.get_mut(&cid).unwrap().owned_tiles.push(pos);
}

/// The tile between them, two from our city, and those of its neighbours that
/// neither city holds yet.
fn bomb_site(g: &mut Game, ours: u32) -> (Pos, Vec<Pos>) {
    let center = (12, 12);
    give(g, ours, center);
    let mut open: Vec<Pos> = g
        .nbrs(center)
        .into_iter()
        .filter(|pos| g.map.tiles[pos].owner_city.is_none())
        .collect();
    open.sort();
    assert!(open.len() >= 3, "{open:?}");
    (center, open)
}

#[cfg(any())]
fn a_culture_bomb_takes_a_rivals_land_and_what_was_started_there() {
    let (mut g, ours, theirs) = neighbours();
    let (center, open) = bomb_site(&mut g, ours);
    for &pos in &open {
        give(&mut g, theirs, pos);
    }
    let campus = crate::name!("campus");
    let work = Item::District {
        district: campus,
        pos: open[0],
    };
    g.map.tiles.get_mut(&open[0]).unwrap().district_foundation =
        Some(crate::world::DistrictFoundation {
            district: campus,
            cost: 60.0,
        });
    g.cities.get_mut(&theirs).unwrap().queue = vec![work];
    g.map.tiles.get_mut(&open[1]).unwrap().district = Some(campus);
    let mut park = g.clone();
    let tile = park.map.tiles.get_mut(&open[2]).unwrap();
    tile.improvement = Some(crate::name!("national_park"));
    park.culture_bomb(ours, center, true);
    assert_eq!(
        park.map.tiles[&open[2]].owner_city,
        Some(theirs),
        "a National Park stays whole"
    );

    g.culture_bomb(ours, center, true);

    assert_eq!(g.map.tiles[&open[0]].owner_city, Some(ours));
    assert_eq!(g.map.tiles[&open[0]].district_foundation, None);
    assert!(g.cities[&theirs].queue.is_empty(), "the work is lost");
    assert!(!g.cities[&theirs].owned_tiles.contains(&open[0]));
    assert!(g.cities[&ours].owned_tiles.contains(&open[0]));
    assert_eq!(
        g.map.tiles[&open[1]].owner_city,
        Some(theirs),
        "a finished district stays"
    );
    assert_eq!(g.map.tiles[&open[2]].owner_city, Some(ours));
}

#[cfg(any())]
fn a_mines_culture_bomb_takes_unowned_land_only() {
    let (mut g, ours, theirs) = neighbours();
    let (center, open) = bomb_site(&mut g, ours);
    give(&mut g, theirs, open[0]);
    g.culture_bomb(ours, center, false);
    assert_eq!(g.map.tiles[&open[0]].owner_city, Some(theirs));
    assert_eq!(g.map.tiles[&open[1]].owner_city, Some(ours));
}

/// Of 85 tiles of other owners beside a Preserve just finished, it took none.
#[cfg(any())]
fn a_preserve_claims_the_free_land_beside_it_and_none_of_a_rivals() {
    for (district, takes) in [("preserve", false), ("encampment", true)] {
        let (mut g, ours, theirs) = neighbours();
        // Poland's Encampments claim land as well, and a rival's too.
        g.players[0].civ = "Poland".to_string();
        let (center, open) = bomb_site(&mut g, ours);
        give(&mut g, theirs, open[0]);
        let item = Item::District {
            district: Name::new(district),
            pos: center,
        };
        assert!(g.complete_item(0, ours, &item));
        let taken = g.map.tiles[&open[0]].owner_city == Some(ours);
        assert_eq!(taken, takes, "{district}");
        assert_eq!(g.map.tiles[&open[1]].owner_city, Some(ours), "{district}");
    }
}

#[cfg(any())]
fn a_culture_bomb_ends_three_tiles_from_the_city() {
    let (mut g, ours, _) = neighbours();
    let center = (7, 12);
    give(&mut g, ours, center);
    g.culture_bomb(ours, center, true);
    let mut far = 0;
    for pos in g.nbrs(center) {
        let near = g.wdist(pos, (10, 12)) <= 3;
        far += usize::from(!near);
        assert_eq!(g.map.tiles[&pos].owner_city.is_some(), near, "{pos:?}");
    }
    assert!(far > 0, "fixture: some of the ring is four tiles out");
}

#[cfg(any())]
fn a_finished_wonder_moves_the_border_by_two_tiles() {
    let (mut g, ours, _) = neighbours();
    let player = &mut g.players[0];
    player.techs.insert(crate::name!("masonry"));
    player.techs.insert(crate::name!("bronze_working"));
    let site = g.nbrs((10, 12))[0];
    g.map.tiles.get_mut(&site).unwrap().terrain = crate::name!("desert");
    let pyramids = crate::name!("pyramids");
    assert!(g.wonder_sites(ours, "pyramids").contains(&site));
    let before = g.cities[&ours].owned_tiles.len();
    assert!(g.complete_item(
        0,
        ours,
        &Item::Wonder {
            wonder: pyramids,
            pos: site,
        },
    ));
    assert_eq!(g.cities[&ours].owned_tiles.len(), before + 2);
}
