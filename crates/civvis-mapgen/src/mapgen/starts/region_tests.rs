//! The game's own division of the land and its order of the plots.

use super::regions::{first_to_get_furthest, plot_fertility, script_sort, Ground, Region};
use super::*;

/// A board of sea with one block of land on it, all of one continent.
fn island(west: i32, south: i32, width: i32, height: i32, terrain: &str) -> WorldMap {
    let mut wm = WorldMap::new(44, 26);
    for tile in wm.tiles.values_mut() {
        let (column, row) = hex::axial_to_offset(tile.pos.0, tile.pos.1);
        let dry = (west..west + width).contains(&column) && (south..south + height).contains(&row);
        tile.terrain = if dry { terrain } else { "ocean" }.into();
        tile.continent = dry.then_some(0);
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    wm
}

fn at(column: i32, row: i32) -> Pos {
    hex::offset_to_axial(column, row)
}

fn ground<'a>(rules: &Rules, wm: &'a WorldMap) -> Ground<'a> {
    Ground::new(rules, wm, Rows::of(None), 0)
}

#[test]
fn a_plot_is_worth_its_yields_and_what_lies_beside_it() {
    let rules = Rules::embedded();
    let worth = |change: &dyn Fn(&mut WorldMap)| {
        let mut wm = island(10, 5, 9, 9, "grassland");
        change(&mut wm);
        plot_fertility(&rules, &wm, 0, at(14, 9))
    };
    let site = |wm: &mut WorldMap, paint: &dyn Fn(&mut Tile)| {
        paint(wm.tiles.get_mut(&at(14, 9)).unwrap());
    };
    let beside = |wm: &mut WorldMap, count: usize, paint: &dyn Fn(&mut Tile)| {
        for plot in wm.neighbors(at(14, 9)).into_iter().take(count) {
            paint(wm.tiles.get_mut(&plot).unwrap());
        }
    };
    // Two Food at two apiece, and Hills one Production more.
    assert_eq!(worth(&|_| ()), 4);
    assert_eq!(worth(&|wm| site(wm, &|tile| tile.hills = true)), 6);
    // A river is fresh water as well.
    assert_eq!(
        worth(&|wm| site(wm, &|tile| tile.river_edges[0] = true)),
        4 + 1 + 2
    );
    let lake = |tile: &mut Tile| tile.terrain = "lake".into();
    assert_eq!(worth(&|wm| beside(wm, 2, &lake)), 4 + 2);
    // Each Mountain counts, a wonder once.
    let mountain = |tile: &mut Tile| tile.terrain = "mountain".into();
    assert_eq!(worth(&|wm| beside(wm, 3, &mountain)), 4 + 3);
    let wonder = |tile: &mut Tile| tile.feature = Some("uluru".into());
    assert_eq!(worth(&|wm| beside(wm, 2, &wonder)), 4 + 1);
    // Beside Ice, on Snow and on a Mountain nothing is.
    let ice = |tile: &mut Tile| tile.feature = Some("ice".into());
    assert_eq!(worth(&|wm| beside(wm, 1, &ice)), 0);
    for terrain in ["snow", "mountain"] {
        assert_eq!(
            worth(&|wm| site(wm, &|tile| tile.terrain = terrain.into())),
            0
        );
    }
    // Tundra pays one Food, and five less than that is nothing.
    assert_eq!(
        worth(&|wm| site(wm, &|tile| tile.terrain = "tundra".into())),
        0
    );
    // Silk pays a Culture, Horses a Food and a Production, Niter two of each
    // and nothing for being strategic in an Ancient start. Wheat pays its Food.
    for (resource, more) in [
        ("silk", 2 + 5),
        ("horses", 4 + 5),
        ("niter", 4),
        ("wheat", 2),
    ] {
        assert_eq!(
            worth(&|wm| site(wm, &|tile| tile.resource = Some(resource.into()))),
            4 + more,
            "{resource}"
        );
    }
}

/// The parts a rectangle of bare Grassland is cut into, by their seats, first
/// and last rows and columns.
fn cut(width: i32, height: i32, seats: usize) -> Vec<Region> {
    let rules = Rules::embedded();
    let wm = island(4, 3, width, height, "grassland");
    let (parts, poor) = ground(&rules, &wm).major_regions(MapScript::Continents, seats);
    assert!(poor.is_empty());
    parts
}

#[test]
fn land_is_cut_across_its_longer_side_into_as_many_parts_as_the_table_says() {
    for (seats, parts) in [
        (1, 1),
        (2, 2),
        (3, 3),
        (4, 4),
        (5, 6),
        (6, 6),
        (7, 8),
        (8, 8),
        (9, 9),
        (10, 12),
        (13, 16),
        (17, 18),
        (19, 24),
        (21, 24),
        (30, 36),
    ] {
        assert_eq!(cut(36, 20, seats).len(), parts, "{seats} seats");
    }
    // 30 columns of 10: the halves are 15 columns, and the thirds are what is
    // worth 33% of it (9.9 columns, so 10) and half the rest.
    let worth =
        |parts: &[Region]| -> Vec<i32> { parts.iter().map(|part| part.fertility).collect() };
    assert_eq!(worth(&cut(30, 10, 2)), [600, 600]);
    assert_eq!(worth(&cut(30, 10, 3)), [400, 400, 400]);
    // 31 columns: the column that reaches the half belongs to the first part.
    assert_eq!(worth(&cut(31, 10, 2)), [640, 600]);
}

/// The library moves one edge of a region for each plot, so a last row that
/// only makes the region wider is counted in its worth and is no part of it.
#[test]
fn a_last_row_that_only_widens_the_land_is_left_out_of_it() {
    let rules = Rules::embedded();
    for (last_row, reach) in [(3, false), (20, true)] {
        let mut wm = island(4, 3, 20, 10, "grassland");
        let tip = wm.tiles.get_mut(&at(last_row, 13)).unwrap();
        tile_like(tip, "grassland");
        let ground = ground(&rules, &wm);
        let (parts, _) = ground.major_regions(MapScript::Continents, 1);
        assert_eq!(parts[0].fertility, 201 * 4);
        let offered = ground.for_a_major(&parts[0]);
        assert_eq!(offered.contains(&at(last_row, 13)), reach);
        assert_eq!(offered.len(), 200 + usize::from(reach));
    }
}

/// Land of the first continent.
fn tile_like(tile: &mut Tile, terrain: &str) {
    tile.terrain = terrain.into();
    tile.continent = Some(0);
}

#[test]
fn seats_go_where_each_would_have_the_most_and_poor_land_to_city_states() {
    let rules = Rules::embedded();
    let mut wm = island(0, 3, 44, 20, "ocean");
    for tile in wm.tiles.values_mut() {
        let (column, row) = hex::axial_to_offset(tile.pos.0, tile.pos.1);
        // 200 plots, 60 and 20, at 4 apiece: 800, 240 and 80. Three more are
        // worth 12, under the 50 a city-state's land has to be.
        let block = match (column, row) {
            (1..=20, 5..=14) => 0,
            (24..=33, 5..=10) => 1,
            (36..=40, 5..=8) => 2,
            (36..=38, 14) => 3,
            _ => {
                tile.continent = None;
                continue;
            }
        };
        tile.terrain = "grassland".into();
        tile.continent = Some(block);
    }
    let ground = ground(&rules, &wm);
    let (parts, poor) = ground.major_regions(MapScript::Continents, 4);
    // 800, 400 and 266 come before 240, and 240 before 200.
    let worth: Vec<i32> = parts.iter().map(|part| part.fertility).collect();
    assert_eq!(parts.len(), 4);
    assert_eq!(worth.iter().sum::<i32>(), 1_040);
    assert_eq!(*worth.last().unwrap(), 240);
    assert_eq!(poor.len(), 1);
    assert_eq!(poor[0].fertility, 80);
    // City-states are dealt all four and the poor one, from the richest.
    let minors = ground.minor_regions(&parts, &poor, &[], 2);
    assert_eq!(minors.len(), 5);
    assert_eq!(minors.last().unwrap().fertility, 80);
}

#[test]
fn ground_near_a_major_is_written_down_for_a_city_state() {
    let rules = Rules::embedded();
    let wm = island(4, 3, 30, 15, "grassland");
    let ground = ground(&rules, &wm);
    let (parts, poor) = ground.major_regions(MapScript::Continents, 1);
    let left = |majors: &[Pos]| ground.minor_regions(&parts, &poor, majors, 1)[0].fertility;
    let bare = 4 * 30 * 15;
    assert_eq!(left(&[]), bare);
    // The zone of the first start is 3: the 19 plots nearer lose all of their
    // 4, the 18 at 3 lose 3, the 24 at 4 lose 2 and the 30 at 5 lose 1.
    let first = 19 * 4 + 18 * 3 + 24 * 2 + 30;
    assert_eq!(left(&[at(12, 10)]), bare - first);
    // The second start's zone is 1: 1 plot, 6 at 1, 12 at 2 and 18 at 3.
    let second = 4 + 6 * 3 + 12 * 2 + 18;
    assert_eq!(left(&[at(26, 10), at(12, 10)]), bare - first - second);
}

#[test]
fn a_major_is_offered_the_middle_of_its_part_first_and_nothing_by_a_cut() {
    let rules = Rules::embedded();
    // Taller than wide, so the two parts are the south and the north.
    let wm = island(4, 1, 12, 24, "grassland");
    let ground = ground(&rules, &wm);
    let (parts, _) = ground.major_regions(MapScript::Continents, 2);
    assert_eq!(parts.len(), 2);
    for part in &parts {
        let order = ground.for_a_major(part);
        assert_eq!(order.len(), 12 * 12);
        let rows: Vec<i32> = order
            .iter()
            .map(|plot| hex::axial_to_offset(plot.0, plot.1).1)
            .collect();
        let cut = if rows.contains(&1) { 12 } else { 13 };
        // The four rows at the cut come last.
        let last_worth_it = rows.iter().rposition(|row| (row - cut).abs() >= 4).unwrap();
        assert_eq!(last_worth_it, 12 * 8 - 1);
    }
    // Wider than tall, so they are the west and the east, and the rows that
    // lie within four of the cut's COLUMN are the ones worth nothing. The cut
    // is after column 19, so every row of the west part counts and none of
    // the east part does.
    let wm = island(4, 1, 32, 12, "grassland");
    let ground = self::ground(&rules, &wm);
    let (parts, _) = ground.major_regions(MapScript::Continents, 2);
    let orders: Vec<Vec<Pos>> = parts.iter().map(|part| ground.for_a_major(part)).collect();
    let column = |plot: &Pos| hex::axial_to_offset(plot.0, plot.1).0;
    let (west, east): (Vec<&Vec<Pos>>, Vec<&Vec<Pos>>) =
        orders.iter().partition(|order| column(&order[0]) < 20);
    assert_eq!(west[0][0], at(11, 6));
    let mut as_listed: Vec<(i32, Pos)> = Vec::new();
    for row in 1..13 {
        as_listed.extend((20..36).map(|column| (0, at(column, row))));
    }
    script_sort(&mut as_listed, &|a, b| a.0 > b.0);
    let as_listed: Vec<Pos> = as_listed.into_iter().map(|(_, plot)| plot).collect();
    assert_eq!(*east[0], as_listed);
}

#[test]
fn the_first_plot_to_get_furthest_is_taken_unless_it_crowds_a_start() {
    let wm = island(4, 3, 30, 15, "grassland");
    let order: Vec<Pos> = (5..12).map(|column| at(column, 8)).collect();
    let standing = |site: Pos| match hex::axial_to_offset(site.0, site.1).0 {
        5 => None,
        6 | 7 => Some(1),
        9 | 11 => Some(3),
        _ => Some(0),
    };
    let site = |starts: &[Pos]| first_to_get_furthest(&wm, &order, starts, standing);
    assert_eq!(site(&[]), Some(at(9, 8)));
    assert_eq!(site(&[at(8, 8)]), None);
    assert_eq!(site(&[at(7, 8)]), Some(at(11, 8)));
}

/// The orders are what a second copy of the script engine's routine, written
/// apart from this one, makes of the same keys.
#[test]
fn equals_come_out_of_the_scripts_sort_in_an_order_of_its_own() {
    let order = |keys: &[i32]| -> Vec<usize> {
        let mut items: Vec<(i32, usize)> = keys.iter().copied().zip(0..).collect();
        script_sort(&mut items, &|a, b| a.0 > b.0);
        assert!(items.windows(2).all(|pair| pair[0].0 >= pair[1].0));
        items.into_iter().map(|(_, at)| at).collect()
    };
    assert!(order(&[]).is_empty());
    assert_eq!(order(&[4]), [0]);
    assert_eq!(order(&[4, 4]), [0, 1]);
    assert_eq!(order(&[4, 4, 4]), [1, 0, 2]);
    assert_eq!(order(&[4; 4]), [1, 2, 0, 3]);
    assert_eq!(order(&[4; 7]), [5, 3, 4, 0, 1, 2, 6]);
    assert_eq!(order(&[4; 12]), [7, 9, 8, 10, 5, 6, 1, 3, 2, 4, 0, 11]);
    let mixed = [3, 5, 3, 5, 1, 3, 5, 3, 9];
    assert_eq!(order(&mixed), [8, 3, 6, 1, 7, 5, 2, 0, 4]);
}

/// Of the recorded starts that pass every test, 52% have no plot within three
/// of them that passes too and is more fertile. By chance it would be 15%.
/// The rest is the pull of a part's middle, and the parts whose plots the
/// library takes to be worth nothing.
#[test]
fn rolled_majors_stand_on_the_best_ground_about_as_often_as_recorded_ones() {
    let rules = Rules::embedded();
    let size = &crate::setup::CIV6_MAP_SIZES[2];
    let (mut starts, mut best) = (0, 0);
    for seed in 0..12 {
        let (wm, spawns) = generate_with_script(
            &rules,
            size.width,
            size.height,
            size.default_players,
            size.default_city_states,
            size.natural_wonders,
            size.continents,
            MapScript::Continents,
            MapTopology::Flat,
            MapPoles::default(),
            &mut Rng::new(crate::rng::fixture_seed("START_FERTILITY", seed)),
        );
        let tests = SiteTests::new(
            &rules,
            &wm,
            Rows::of(None),
            MapScript::Continents,
            StartPosition::Standard,
            size.default_players,
            size.default_city_states,
        );
        let worth = |site: Pos| plot_fertility(&rules, &wm, 0, site);
        for start in &spawns[..size.default_players] {
            if tests.major(*start) != MAJOR_TESTS {
                continue;
            }
            starts += 1;
            let better = wm.disk(*start, 3).into_iter().any(|site| {
                wm.tiles.contains_key(&site)
                    && rules.is_passable(&wm.tiles[&site])
                    && !rules.is_water(&wm.tiles[&site])
                    && wm.tiles[&site].continent == wm.tiles[start].continent
                    && tests.major(site) == MAJOR_TESTS
                    && worth(site) > worth(*start)
            });
            best += i32::from(!better);
        }
    }
    println!("{best} of {starts} starts have no better ground within three");
    assert!(
        (starts * 35..starts * 70).contains(&(best * 100)),
        "{best} of {starts}"
    );
}

/// What the recorded games are compared with in `docs/FIDELITY.md`, "How the land
/// is dealt among the starts". Run with `--ignored --nocapture`.
#[test]
#[ignore = "a census, not a check"]
fn start_census() {
    let rules = Rules::embedded();
    let at = |values: &mut Vec<i32>, percent: usize| {
        values.sort_unstable();
        let last = values.len().max(1) - 1;
        values.get(last.min(values.len() * percent / 100)).copied()
    };
    for (index, script, worlds) in [
        (2, MapScript::Continents, 120),
        (0, MapScript::Pangaea, 120),
        (2, MapScript::Pangaea, 24),
        (2, MapScript::SmallContinents, 24),
        (2, MapScript::Islands, 24),
        (2, MapScript::InlandSea, 24),
        (2, MapScript::Lakes, 24),
        (2, MapScript::SevenSeas, 24),
        (2, MapScript::WaterWorld, 24),
    ] {
        let size = &crate::setup::CIV6_MAP_SIZES[index];
        let (seats, states) = (size.default_players, size.default_city_states);
        let (mut rivals, mut courted, mut apart, mut from_major) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let (mut hills, mut feature, mut dry, mut walled, mut poor) = (0, 0, 0, 0, 0);
        let (mut passed, mut best, mut nobodys, mut uneven) = (0, 0, 0, 0);
        for seed in 0..worlds {
            let (wm, spawns) = generate_with_script(
                &rules,
                size.width,
                size.height,
                seats,
                states,
                size.natural_wonders,
                size.continents,
                script,
                MapTopology::Flat,
                MapPoles::default(),
                &mut Rng::new(63_000 + seed),
            );
            let position = StartPosition::Standard;
            let rows = Rows::of(None);
            let tests = SiteTests::new(&rules, &wm, rows, script, position, seats, states);
            let (majors, minors) = spawns.split_at(seats);
            let nearest = |site: Pos, group: &[Pos]| {
                let others = group.iter().filter(|other| **other != site);
                others.map(|other| wm.distance(site, *other)).min()
            };
            rivals.extend(majors.iter().filter_map(|site| nearest(*site, majors)));
            courted.extend(majors.iter().filter_map(|site| nearest(*site, minors)));
            apart.extend(minors.iter().filter_map(|site| nearest(*site, minors)));
            from_major.extend(minors.iter().filter_map(|site| nearest(*site, majors)));
            let mut owned = vec![0; seats];
            for minor in minors {
                let owner = (0..seats).min_by_key(|at| wm.distance(*minor, majors[*at]));
                owned[owner.unwrap()] += 1;
            }
            nobodys += owned.iter().filter(|held| **held == 0).count();
            let ceiling = states.div_ceil(seats) + 1;
            uneven += i32::from(
                owned
                    .iter()
                    .any(|held| *held < states / seats || *held > ceiling),
            );
            let worth = |site: Pos| plot_fertility(&rules, &wm, 0, site);
            for start in majors {
                let tile = &wm.tiles[start];
                hills += i32::from(tile.hills);
                feature += i32::from(tile.feature.is_some());
                dry += i32::from(!tests.has_water(*start));
                let beside = wm.neighbors(*start);
                let blocked = beside
                    .iter()
                    .filter(|plot| wm.get(**plot).is_some_and(|tile| !rules.is_passable(tile)));
                walled += i32::from(blocked.count() > 1);
                poor += i32::from(!wm.disk(*start, 2).into_iter().any(|plot| {
                    wm.get(plot)
                        .and_then(|tile| tile.resource)
                        .is_some_and(|resource| rules.resources[resource].class == "luxury")
                }));
                if tests.major(*start) != MAJOR_TESTS {
                    continue;
                }
                passed += 1;
                best += i32::from(!wm.disk(*start, 3).into_iter().any(|site| {
                    wm.get(site).is_some_and(|plot| {
                        rules.is_passable(plot)
                            && !rules.is_water(plot)
                            && plot.continent == tile.continent
                            && tests.major(site) == MAJOR_TESTS
                            && worth(site) > worth(*start)
                    })
                }));
            }
        }
        let all = seats * worlds as usize;
        let within =
            |values: &[i32], most: i32| values.iter().filter(|distance| **distance <= most).count();
        println!("== {script:?} {} x{worlds}: {all} majors", size.id);
        println!("  pass {passed}, best ground {best}; hills {hills}, feature {feature}, dry {dry}, walled {walled}, no luxury {poor}");
        println!(
            "  states 5 or less apart {} of {}, 6 or less from a major {} of {}",
            within(&apart, 5),
            apart.len(),
            within(&from_major, 6),
            from_major.len()
        );
        println!("  nobody's neighbour {nobodys} of {all}, uneven worlds {uneven}");
        for (name, values) in [
            ("rival", &mut rivals),
            ("nearest state", &mut courted),
            ("states apart", &mut apart),
            ("state to major", &mut from_major),
        ] {
            println!(
                "  {name}: {:?}",
                [0, 10, 50, 90, 100].map(|percent| at(values, percent))
            );
        }
    }
}
