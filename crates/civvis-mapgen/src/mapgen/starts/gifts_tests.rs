//! What each Start Position lays around the starts, on boards built for it and
//! on whole rolled worlds.

use super::gifts::add_resources;
use super::*;

fn site() -> Pos {
    hex::offset_to_axial(20, 13)
}

/// Bare Grassland hills on one continent, which take Iron, Copper and Stone,
/// with a flat plot west of the start for Horses.
fn board() -> WorldMap {
    let mut wm = WorldMap::new(44, 26);
    for tile in wm.tiles.values_mut() {
        tile.terrain = "grassland".into();
        tile.feature = None;
        tile.resource = None;
        tile.hills = true;
        tile.continent = Some(0);
    }
    wm
}

fn put(wm: &mut WorldMap, plot: Pos, resource: &str) {
    wm.tiles.get_mut(&plot).unwrap().resource = Some(resource.into());
}

fn give(wm: &mut WorldMap, position: StartPosition, era: usize, starts: &[Pos]) {
    let rules = Rules::embedded();
    let occupied = starts.iter().copied().collect();
    let options = MapOptions {
        start_position: position,
        start_era: era,
        ..MapOptions::default()
    };
    add_resources(wm, &rules, options, starts, &occupied, &mut Rng::new(7));
}

/// Everything the script's walk of three plots round `centre` reaches, by name.
fn near(wm: &WorldMap, centre: Pos) -> Vec<String> {
    let mut found: Vec<String> = sites::script_square(wm, centre, 3)
        .into_iter()
        .filter_map(|plot| wm.tiles[&plot].resource)
        .map(|resource| resource.to_string())
        .collect();
    found.sort();
    found
}

#[test]
fn a_standard_start_is_given_nothing() {
    let mut wm = board();
    give(&mut wm, StartPosition::Standard, 0, &[site()]);
    assert!(near(&wm, site()).is_empty());
}

#[test]
fn a_balanced_start_has_the_strategic_resources_of_its_era() {
    // Open ground for both: hills for Iron, flat land for Horses.
    let flat = wm_step(site(), 2, 0);
    for (era, expected) in [
        (0, vec!["horses", "iron"]),
        (1, vec!["horses", "iron", "niter"]),
        (2, vec!["iron", "niter"]),
    ] {
        let mut wm = board();
        for plot in [flat, wm_step(site(), -2, 0)] {
            wm.tiles.get_mut(&plot).unwrap().hills = false;
        }
        give(&mut wm, StartPosition::Balanced, era, &[site()]);
        assert_eq!(near(&wm, site()), expected, "era {era}");
        assert_eq!(wm.tiles[&site()].resource, None, "never under the start");
    }

    // One already beside the start makes no difference: the script looks for
    // it by the wrong number and lays another.
    let mut wm = board();
    let beside = wm_step(site(), 1, 0);
    put(&mut wm, beside, "iron");
    put(&mut wm, wm_step(site(), 0, 3), "cattle");
    give(&mut wm, StartPosition::Balanced, 0, &[site()]);
    let iron = near(&wm, site());
    assert_eq!(iron.iter().filter(|kind| *kind == "iron").count(), 2);
    assert_eq!(wm.tiles[&beside].resource, Some("iron".into()));
}

fn wm_step(from: Pos, q: i32, r: i32) -> Pos {
    (from.0 + q, from.1 + r)
}

#[test]
fn a_balanced_start_loses_one_resource_and_bananas_are_never_it() {
    let at = |plots: &[(i32, &str)]| {
        let mut wm = board();
        for (column, resource) in plots {
            put(&mut wm, wm_step(site(), *column, 0), resource);
        }
        give(&mut wm, StartPosition::Balanced, 0, &[site()]);
        near(&wm, site())
    };
    // The shipped table's order decides, not how near it is.
    assert_eq!(at(&[(1, "stone"), (3, "cattle")]), ["iron", "stone"]);
    // A luxury goes where no bonus resource is in reach.
    assert_eq!(at(&[(2, "silk")]), ["iron"]);
    assert_eq!(at(&[(1, "bananas"), (2, "silk")]), ["bananas", "iron"]);
    assert_eq!(at(&[(1, "bananas")]), ["bananas", "iron"]);
    // Maize stands near the end of the table, after the luxuries.
    assert_eq!(at(&[(1, "maize"), (2, "silk")]), ["iron", "maize"]);
}

#[test]
fn the_script_walks_its_plots_from_the_west() {
    // Iron goes on the first Hill of the walk, a corner of the slanted square
    // that lies four plots off.
    let mut wm = board();
    give(&mut wm, StartPosition::Balanced, 0, &[site()]);
    assert_eq!(
        wm.tiles[&wm_step(site(), -2, -2)].resource,
        Some("iron".into())
    );
    assert_eq!(wm.distance(site(), wm_step(site(), -2, -2)), 4);
    // The same across the seam of the map.
    let edge = hex::offset_to_axial(0, 12);
    let mut wm = board();
    give(&mut wm, StartPosition::Balanced, 0, &[edge]);
    let west = wm.folded(wm_step(edge, -2, -2));
    assert_eq!(wm.tiles[&west].resource, Some("iron".into()));
}

#[test]
fn legendary_gifts_are_counted_over_all_the_starts_together() {
    let counts = |wm: &WorldMap, start: Pos| {
        let rules = Rules::embedded();
        let of = |class: &str| {
            sites::script_square(wm, start, 2)
                .into_iter()
                .filter_map(|plot| wm.tiles[&plot].resource)
                .filter(|resource| rules.resources[resource].class == class)
                .count()
        };
        (of("luxury"), of("bonus"))
    };
    let starts = [site(), hex::offset_to_axial(5, 13)];
    let with_luxury = |divides: &[Pos]| {
        let mut wm = board();
        for start in starts {
            put(&mut wm, wm_step(start, 4, 0), "marble");
        }
        for start in divides {
            let plot = wm_step(*start, 0, 4);
            wm.tiles.get_mut(&plot).unwrap().continent = None;
        }
        give(&mut wm, StartPosition::Legendary, 0, &starts);
        (counts(&wm, starts[0]), counts(&wm, starts[1]))
    };
    // No luxury is laid. Each start takes two bonus resources for every one of
    // the three still to give, and the first takes the five of its own.
    assert_eq!(with_luxury(&[]), ((0, 11), (0, 6)));
    // A start in sight of the sea counts as on a divide, which spends one for
    // itself and for all after it.
    assert_eq!(with_luxury(&[starts[0]]), ((0, 9), (0, 4)));
}

/// Whole worlds: every Balanced start passes the stricter tests and has Horses
/// and Iron in reach, where Standard starts often do not.
#[test]
fn balanced_worlds_put_horses_and_iron_near_every_start() {
    let rules = Rules::embedded();
    let size = crate::setup::MapSize::for_players(6);
    let supplied = |position: StartPosition| {
        let (mut supplied, mut starts, mut blocked) = (0, 0, 0);
        for seed in 0..6 {
            let (wm, spawns) = generate_with_script_and_leader_starts(
                &rules,
                size.width,
                size.height,
                6,
                size.default_city_states,
                size.natural_wonders,
                size.continents,
                MapScript::Continents,
                MapTopology::Flat,
                MapPoles::Poles,
                &[],
                &[],
                MapOptions {
                    start_position: position,
                    ..MapOptions::default()
                },
                &mut Rng::new(9_100 + seed),
            );
            for start in &spawns[..6] {
                let kinds = near(&wm, *start);
                let has = |kind: &str| kinds.iter().any(|near| near == kind);
                supplied += usize::from(has("horses") && has("iron"));
                blocked += wm
                    .neighbors(*start)
                    .into_iter()
                    .filter_map(|plot| wm.get(plot))
                    .filter(|tile| !rules.is_passable(tile))
                    .count();
                starts += 1;
            }
        }
        (supplied, blocked, starts)
    };
    let (standard, standard_blocked, starts) = supplied(StartPosition::Standard);
    let (balanced, balanced_blocked, _) = supplied(StartPosition::Balanced);
    println!(
        "of {starts}: {standard} -> {balanced}, blocked {standard_blocked} -> {balanced_blocked}"
    );
    assert!(balanced * 10 >= starts * 8, "{balanced} of {starts}");
    assert!(balanced > standard + starts / 4, "{standard} -> {balanced}");
    assert!(balanced_blocked < standard_blocked);
}

/// World Age reaches every rolled world, whichever way its land is drawn, and
/// neither Earth's ranges nor an arena's.
#[test]
fn world_age_raises_the_rolled_worlds_and_no_other() {
    let rules = Rules::embedded();
    let size = crate::setup::MapSize::for_players(6);
    let built = |script: MapScript, topology: MapTopology, world_age: WorldAge| {
        let (width, height) = match script.is_battlefield() {
            true => (20, 20),
            false => size.dimensions(topology),
        };
        let players = if script.is_battlefield() { 2 } else { 6 };
        let (mut raised, mut volcanoes, mut tiles) = (0, 0, Vec::new());
        for seed in 0..8 {
            let (wm, _) = generate_with_script_and_leader_starts(
                &rules,
                width,
                height,
                players,
                0,
                0,
                size.continents,
                script,
                topology,
                MapPoles::Poles,
                &[],
                &[],
                MapOptions {
                    world_age,
                    ..MapOptions::default()
                },
                &mut Rng::new(7_300 + seed),
            );
            for tile in wm.tiles.values() {
                raised += usize::from(tile.hills || tile.terrain == "mountain");
                volcanoes += usize::from(tile.feature.is_some_and(|kind| kind == "volcano"));
                tiles.push((tile.terrain, tile.hills, tile.feature));
            }
            println!("{script:?} {topology:?} {world_age:?} {seed}: {raised} so far");
        }
        (raised, volcanoes, tiles)
    };
    for (script, topology) in [
        (MapScript::Continents, MapTopology::Flat),
        (MapScript::Pangaea, MapTopology::Planet),
        (MapScript::Fjords, MapTopology::Flat),
        (MapScript::LandOnly, MapTopology::Planet),
        (MapScript::Continents, MapTopology::Portals),
    ] {
        let [new, standard, old] = WorldAge::ALL.map(|age| built(script, topology, age));
        println!(
            "{script:?} {topology:?}: raised {} {} {}, volcanoes {} {} {}",
            new.0, standard.0, old.0, new.1, standard.1, old.1
        );
        assert!(new.0 > standard.0 && standard.0 > old.0, "{script:?}");
        assert!(new.1 >= standard.1, "{script:?}");
    }
    for script in [MapScript::Earth, MapScript::Battlefield] {
        let [new, standard, old] = WorldAge::ALL.map(|age| built(script, MapTopology::Flat, age).2);
        assert!(new == standard && old == standard, "{script:?}");
    }
}
