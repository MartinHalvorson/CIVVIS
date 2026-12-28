use super::shipped::{self, Grid, StockScript, PLOT_HILLS, PLOT_OCEAN};
use super::*;
use crate::setup::{MapPoles, MapScript, MapTopology, WorldAge, CIV6_MAP_SIZES};

const FLAT: MapTopology = MapTopology::Flat;
const GLOBE: MapTopology = MapTopology::Planet;
const POLED: MapPoles = MapPoles::Poles;

/// The world types the game ships, each with the script that draws it.
const STOCK: [(MapScript, StockScript); 11] = [
    (MapScript::Continents, StockScript::Continents),
    (MapScript::Pangaea, StockScript::Pangaea),
    (MapScript::SmallContinents, StockScript::SmallContinents),
    (MapScript::Islands, StockScript::IslandPlates),
    (MapScript::InlandSea, StockScript::InlandSea),
    (MapScript::Lakes, StockScript::Lakes),
    (MapScript::SevenSeas, StockScript::SevenSeas),
    (MapScript::ContinentsIslands, StockScript::ContinentsIslands),
    (MapScript::Primordial, StockScript::Primordial),
    (MapScript::TiltedAxis, StockScript::TiltedAxis),
    (MapScript::Highlands, StockScript::Highlands),
];

fn is_sea(tile: &crate::world::Tile) -> bool {
    matches!(tile.terrain.as_str(), "coast" | "ocean")
}

fn is_water(tile: &crate::world::Tile) -> bool {
    matches!(tile.terrain.as_str(), "coast" | "ocean" | "lake")
}

/// A Small world, six seats and nine city-states, the shape the games are
/// played on.
fn small_world(script: MapScript, topology: MapTopology, seed: u64) -> WorldMap {
    let rules = Rules::embedded();
    let mut rng = Rng::new(seed);
    generate_with_script(
        &rules, 74, 46, 6, 9, 4, 3, script, topology, POLED, &mut rng,
    )
    .0
}

/// Every world type the game ships is on the list, and nothing of CIVVIS's
/// own is: a type either has a script to follow or it does not.
#[test]
fn the_shipped_world_types_and_no_others_have_a_stock_script() {
    for (script, stock) in STOCK {
        assert_eq!(stock_script(script), Some(stock), "{script:?}");
    }
    for spec in crate::setup::CIV6_MAP_SCRIPTS {
        let listed = STOCK.iter().any(|(script, _)| *script == spec.script);
        assert_eq!(
            stock_script(spec.script).is_some(),
            listed,
            "{:?}",
            spec.script
        );
    }
}

/// The stock scripts draw every board the game could itself make, and none
/// it could not: Duel is the smallest map there is, and the boards under it
/// are fixtures that keep the compact generators they were built on.
#[test]
fn a_stock_script_draws_from_duel_up_and_not_below() {
    for size in CIV6_MAP_SIZES {
        for topology in [FLAT, GLOBE] {
            let (width, height) = size.dimensions(topology);
            for (script, stock) in STOCK {
                assert_eq!(
                    draws_by_stock_script(script, width, height),
                    Some(stock),
                    "{script:?} on {} {topology:?}",
                    size.name
                );
            }
        }
    }
    for (width, height) in [(8, 8), (20, 14), (24, 16), (32, 24), (40, 26), (43, 26)] {
        for (script, _) in STOCK {
            assert_eq!(
                draws_by_stock_script(script, width, height),
                None,
                "{script:?} at {width}x{height}"
            );
        }
    }
    assert_eq!(
        draws_by_stock_script(MapScript::TeninsBall, 74, 46),
        None,
        "Tennis Ball is CIVVIS's own and has no script to follow"
    );
}

/// On a flat map the tile is the plot: the seas the game plays on are the
/// seas the script drew, from the same seed. Later passes only ever take
/// land away (a lake) or rename enclosed water (a lake again), so every plot
/// the script left as Ocean is water and every tile of open sea was Ocean to
/// the script.
#[test]
fn a_flat_stock_world_has_the_seas_its_script_drew() {
    let rules = Rules::embedded();
    for (script, stock) in STOCK {
        for size in &CIV6_MAP_SIZES[..4] {
            let seed = 4_100 + size.width as u64;
            let (world, _) = generate_with_script(
                &rules,
                size.width,
                size.height,
                size.default_players,
                size.default_city_states,
                size.natural_wonders,
                size.continents,
                script,
                FLAT,
                POLED,
                &mut Rng::new(seed),
            );
            let grid = Grid {
                w: size.width,
                h: size.height,
                wrap_x: shipped::wraps_east_west(stock),
            };
            let drawn =
                shipped::generate(stock, grid, WorldAge::Standard, false, &mut Rng::new(seed));
            let water = world.tiles.values().filter(|tile| is_water(tile));
            let seas = connected_components(&world, &water.map(|tile| tile.pos).collect());
            for row in 0..size.height {
                for col in 0..size.width {
                    let tile = &world.tiles[&hex::offset_to_axial(col, row)];
                    if drawn.plot(col, row) == PLOT_OCEAN {
                        assert!(
                            is_water(tile),
                            "{script:?} {}: the script's sea at ({col}, {row}) is {}",
                            size.name,
                            tile.terrain
                        );
                    } else {
                        // The shore of a pond the script drew may flood, and
                        // past nine plots the pond is no longer a lake.
                        assert!(
                            !is_sea(tile)
                                || seas
                                    .iter()
                                    .any(|sea| { sea.len() < 40 && sea.contains(&tile.pos) }),
                            "{script:?} {}: the script's land at ({col}, {row}) is {}",
                            size.name,
                            tile.terrain
                        );
                    }
                }
            }
        }
    }
}

/// Continents, as the games meet it: two continents with open sea between
/// them, on the size and seat count self-play runs.
#[test]
fn a_small_continents_world_has_two_continents() {
    let mut split = 0;
    let worlds = 12;
    for seed in 0..worlds {
        let world = small_world(MapScript::Continents, FLAT, 9_000 + seed);
        let land: BTreeSet<Pos> = world
            .tiles
            .iter()
            .filter(|(_, tile)| !is_water(tile))
            .map(|(pos, _)| *pos)
            .collect();
        let mut sizes: Vec<usize> = connected_components(&world, &land)
            .iter()
            .map(BTreeSet::len)
            .collect();
        sizes.sort_unstable_by(|a, b| b.cmp(a));
        if sizes.len() >= 2 && sizes[1] * 100 >= land.len() * 15 {
            split += 1;
        }
    }
    assert!(
        split * 10 >= worlds * 8,
        "only {split} of {worlds} Small Continents worlds had a second continent"
    );
}

/// `InlandSea.lua` returns `WrapX = false` from `GetMapInitData`: the world
/// has an east edge and a west edge, and land along both. `Tilted_Axis.lua`
/// does too. Every other stock world wraps.
#[test]
fn a_flat_inland_sea_and_a_tilted_world_do_not_wrap_and_every_other_stock_world_does() {
    for (script, _) in STOCK {
        let world = small_world(script, FLAT, 77);
        assert_eq!(
            world.wraps_east_west(),
            !matches!(script, MapScript::InlandSea | MapScript::TiltedAxis),
            "{script:?}"
        );
    }
    let world = small_world(MapScript::InlandSea, FLAT, 77);
    for row in 0..46 {
        for col in [1, 73] {
            let tile = &world.tiles[&hex::offset_to_axial(col, row)];
            assert!(!is_sea(tile), "open sea on the rim at ({col}, {row})");
        }
    }
    let far_west = hex::offset_to_axial(0, 20);
    let far_east = hex::offset_to_axial(73, 20);
    assert!(
        world.distance(far_west, far_east) >= 70,
        "the two rims are {} apart",
        world.distance(far_west, far_east)
    );
}

/// A globe wraps the script's rectangle round a sphere. The twelve pentagons
/// stay sea, so every land tile keeps six neighbours, and no deep ocean
/// touches land: the shallows are found on the globe's own adjacency.
#[test]
fn a_stock_globe_keeps_its_pentagons_wet_and_its_shores_shallow() {
    let on_a_globe = |script: &MapScript| script.shape_built(GLOBE) == GLOBE;
    for script in STOCK
        .map(|(script, _)| script)
        .into_iter()
        .filter(on_a_globe)
    {
        let world = small_world(script, GLOBE, 31);
        let sphere = world.sphere().expect("a globe");
        for pentagon in sphere.pentagons() {
            assert!(
                is_water(&world.tiles[&pentagon]),
                "{script:?}: a pentagon is {}",
                world.tiles[&pentagon].terrain
            );
        }
        for (pos, tile) in world.tiles.iter() {
            if tile.terrain != "ocean" {
                continue;
            }
            for neighbor in world.neighbors(*pos) {
                assert!(
                    is_water(&world.tiles[&neighbor]),
                    "{script:?}: deep ocean at {pos:?} beside {}",
                    world.tiles[&neighbor].terrain
                );
            }
        }
    }
}

/// The same continents arrive on a globe: Continents is still two of them
/// and Pangaea still one, read through longitude and latitude.
#[test]
fn a_stock_globe_keeps_the_shape_of_its_world_type() {
    let masses = |script: MapScript, seed: u64| {
        let world = small_world(script, GLOBE, seed);
        let land: BTreeSet<Pos> = world
            .tiles
            .iter()
            .filter(|(_, tile)| !is_water(tile))
            .map(|(pos, _)| *pos)
            .collect();
        let mut sizes: Vec<usize> = connected_components(&world, &land)
            .iter()
            .map(BTreeSet::len)
            .collect();
        sizes.sort_unstable_by(|a, b| b.cmp(a));
        (land.len(), sizes)
    };
    let mut split = 0;
    for seed in 0..8 {
        let (land, sizes) = masses(MapScript::Continents, 600 + seed);
        if sizes.len() >= 2 && sizes[1] * 100 >= land * 15 {
            split += 1;
        }
        let (land, sizes) = masses(MapScript::Pangaea, 600 + seed);
        assert!(
            sizes[0] * 100 >= land * 75,
            "seed {seed}: a Pangaea globe's biggest landmass holds {} of {land}",
            sizes[0]
        );
    }
    assert!(split >= 6, "only {split} of 8 Continents globes were split");
}

/// `AddCliffs`: a cliff stands on a water edge of a Hills plot that touches
/// the sea, and nowhere else. Flat coast is never a cliff, which is what
/// keeps every landmass with a way ashore; and a landmass with no flat coast
/// of its own, or of a single plot, is left with none, so its hills stay
/// open.
#[test]
fn cliffs_stand_on_coastal_hills_and_never_on_flat_coast() {
    let rules = Rules::embedded();
    for (script, stock) in STOCK {
        let seed = 512;
        let (world, _) = generate_with_script(
            &rules,
            74,
            46,
            6,
            9,
            4,
            3,
            script,
            FLAT,
            POLED,
            &mut Rng::new(seed),
        );
        let grid = Grid {
            w: 74,
            h: 46,
            wrap_x: shipped::wraps_east_west(stock),
        };
        let drawn = shipped::generate(stock, grid, WorldAge::Standard, false, &mut Rng::new(seed));
        // Which land stands on a landmass the rule cliffs at all.
        let land: BTreeSet<Pos> = world
            .tiles
            .iter()
            .filter(|(_, tile)| !is_water(tile))
            .map(|(pos, _)| *pos)
            .collect();
        let mut cliffed_landmass: BTreeSet<Pos> = BTreeSet::new();
        for area in connected_components(&world, &land) {
            // Not one a wonder made, which is raised once the cliffs are cut.
            let flat_coast = area.iter().any(|pos| {
                let tile = &world.tiles[pos];
                let by_a_wonder = std::iter::once(*pos)
                    .chain(world.neighbors(*pos))
                    .filter_map(|at| world.tiles[&at].feature)
                    .any(|name| rules.features[name].natural_wonder);
                !by_a_wonder
                    && !tile.hills
                    && tile.terrain != "mountain"
                    && world
                        .neighbors(*pos)
                        .into_iter()
                        .any(|neighbor| is_sea(&world.tiles[&neighbor]))
            });
            if area.len() > 1 && flat_coast {
                cliffed_landmass.extend(area);
            }
        }
        let mut cliffs = 0;
        let mut open_hill_shores = 0;
        for (pos, tile) in world.tiles.iter() {
            if is_water(tile) {
                continue;
            }
            let (col, row) = hex::axial_to_offset(pos.0, pos.1);
            let table_hills = drawn.plot(col, row) == PLOT_HILLS;
            let neighbors = world.neighbors(*pos);
            let beside_sea = neighbors
                .into_iter()
                .any(|neighbor| is_sea(&world.tiles[&neighbor]));
            let beside_ice = neighbors
                .into_iter()
                .any(|neighbor| world.tiles[&neighbor].feature.as_deref() == Some("ice"));
            let beside_river = neighbors
                .into_iter()
                .any(|neighbor| world.tiles[&neighbor].has_river());
            let cliffs_here = table_hills && beside_sea && !beside_ice && !beside_river;
            for neighbor in neighbors {
                if !is_water(&world.tiles[&neighbor]) {
                    continue;
                }
                if world.has_cliff_edge(*pos, neighbor) {
                    cliffs += 1;
                    // The one other cliff the game cuts is along the shore of
                    // a wonder its script lays out (`SetNaturalCliff`).
                    let scripted_wonder = tile
                        .feature
                        .is_some_and(|name| rules.features[name].placement.shape.is_custom());
                    assert!(
                        cliffs_here || scripted_wonder,
                        "{script:?}: a cliff at {pos:?} on ground the rule does not cliff"
                    );
                } else if cliffs_here && cliffed_landmass.contains(pos) {
                    open_hill_shores += 1;
                }
            }
        }
        assert!(cliffs > 0, "{script:?}: no cliffs at all");
        // A wonder raised after the cliffs were laid can take a landmass's
        // one flat shore or give it one, which moves a handful of edges at
        // most; anything more is the rule not being followed.
        assert!(
            open_hill_shores * 50 <= cliffs,
            "{script:?}: {open_hill_shores} hill shores left open beside {cliffs} cliffs"
        );
    }
}

/// CIVVIS's own world types take the stock cliff rule too at any size the
/// game could make, without a throw of their dice moving: the land, rivers
/// and resources of a seeded Tennis Ball are where they were.
#[test]
fn a_world_of_civviss_own_takes_the_stock_cliffs() {
    let rules = Rules::embedded();
    let world = small_world(MapScript::TeninsBall, FLAT, 2_024);
    let mut cliffs = 0;
    for (pos, tile) in world.tiles.iter() {
        if is_water(tile) {
            continue;
        }
        for neighbor in world.neighbors(*pos) {
            if is_water(&world.tiles[&neighbor]) && world.has_cliff_edge(*pos, neighbor) {
                cliffs += 1;
                // The one other cliff the game cuts is along the shore of a
                // wonder its script lays out (`SetNaturalCliff`).
                let scripted_wonder = tile
                    .feature
                    .is_some_and(|feature| rules.features[feature].placement.shape.is_custom());
                assert!(
                    tile.hills || scripted_wonder,
                    "a cliff on flat ground at {pos:?}"
                );
            }
        }
    }
    assert!(cliffs > 0);
}

/// The relief of a finished Continents world against the game's own.
///
/// Sixty-four recorded Continents games on the Standard map show 8.2% of
/// revealed land as Mountains, 26.3% as Hills and one volcano to 198 land
/// plots (`docs/FIDELITY.md`). A generated world of that size has to come
/// out in the same country: the script's own ranges and lonely peaks, plus
/// what `AddTerrainFromContinents` raises along the seams.
#[test]
fn a_standard_continents_world_has_the_live_games_relief() {
    let rules = Rules::embedded();
    let worlds = 10;
    let (mut land, mut mountains, mut hills, mut volcanoes) = (0usize, 0usize, 0usize, 0usize);
    for seed in 0..worlds {
        let (world, _) = generate_with_script(
            &rules,
            84,
            54,
            8,
            12,
            5,
            4,
            MapScript::Continents,
            FLAT,
            POLED,
            &mut Rng::new(70_000 + seed),
        );
        for tile in world.tiles.values() {
            if is_water(tile) {
                continue;
            }
            land += 1;
            if tile.terrain == "mountain" {
                mountains += 1;
            }
            if tile.hills {
                hills += 1;
            }
            if tile.feature.as_deref() == Some("volcano") {
                volcanoes += 1;
            }
        }
    }
    let mountain_share = 100.0 * mountains as f64 / land as f64;
    let hill_share = 100.0 * hills as f64 / land as f64;
    let land_per_volcano = land as f64 / volcanoes.max(1) as f64;
    eprintln!(
        "Continents 84x54 over {worlds} worlds: {:.0} land plots a world, {mountain_share:.1}% \
         Mountains, {hill_share:.1}% Hills, {land_per_volcano:.0} land plots per volcano",
        land as f64 / worlds as f64
    );
    assert!(
        (6.5..=11.5).contains(&mountain_share),
        "{mountain_share:.1}% Mountains"
    );
    assert!(
        (22.0..=31.0).contains(&hill_share),
        "{hill_share:.1}% Hills"
    );
    assert!(
        (150.0..=270.0).contains(&land_per_volcano),
        "{land_per_volcano:.0} land plots per volcano"
    );
}

/// `Primordial.lua` carries its own `AddTerrainFromContinents` (four
/// volcanoes where the shared one wants one), its own `MarkCoastalLowlands`
/// (half as much again, and a lake's shore counts), and asks the feature
/// generator for three times the marsh and half as much rainforest again.
/// The land drawing is held plot for plot by `shipped/tests.rs`; these passes
/// run after it.
#[test]
fn a_primordial_world_erupts_floods_and_steams() {
    let per_land = |script, wanted: &dyn Fn(&crate::world::Tile) -> bool| {
        let (mut found, mut land) = (0, 0);
        for seed in 0..6 {
            for tile in small_world(script, FLAT, 9_100 + seed).tiles.values() {
                land += usize::from(!is_water(tile));
                found += usize::from(wanted(tile));
            }
        }
        found as f64 / land as f64
    };
    let ratio = |wanted: &dyn Fn(&crate::world::Tile) -> bool| {
        per_land(MapScript::Primordial, wanted) / per_land(MapScript::ContinentsIslands, wanted)
    };
    let feature =
        |name: &'static str| move |tile: &crate::world::Tile| tile.feature.as_deref() == Some(name);
    let volcanoes = ratio(&feature("volcano"));
    assert!(volcanoes > 2.5, "{volcanoes:.2} times the volcanoes");
    let marsh = ratio(&feature("marsh"));
    assert!(marsh > 2.0, "{marsh:.2} times the marsh");
    let jungle = ratio(&feature("jungle"));
    assert!(jungle > 1.1, "{jungle:.2} times the rainforest");
    let lowland = ratio(&|tile| tile.coastal_lowland > 0);
    assert!(lowland > 1.4, "{lowland:.2} times the lowland");
    // The budget itself, at each World Age: `iDivisor` times fifty, over four.
    let budget = |script| crate::setup::WorldAge::ALL.map(|age| land_per_volcano(script, age));
    assert_eq!(budget(MapScript::Primordial), [25.0, 37.5, 50.0]);
    assert_eq!(budget(MapScript::Continents), [150.0, 250.0, 300.0]);
}

/// `Tilted_Axis.lua` puts a pole in the middle of the map. Everything its own
/// functions lay goes by the distance from there: the polar sea and its ice,
/// the cold round them and in the corners, the rainforest on a ring between.
#[test]
fn a_tilted_world_is_laid_out_round_the_pole_in_its_middle() {
    let (mut ice, mut near_water, mut rainforest) = (0, 0, 0);
    let (mut reefs, mut coast) = (0, 0);
    for seed in 0..12 {
        let world = small_world(MapScript::TiltedAxis, GLOBE, 4_200 + seed);
        assert!(world.sphere().is_none(), "a tilted world is flat");
        let pole = hex::offset_to_axial((world.width + 1) / 2, (world.height + 1) / 2);
        // The nearest a layer of islands comes, the script's equator, and
        // twenty degrees either side of it.
        let (sea, equator) = (world.height / 19, (world.height + 1) / 2);
        let tropics = f64::from(20 * world.height) / 180.0;
        for (pos, tile) in &world.tiles {
            let plots = hex::distance(*pos, pole);
            let feature = tile.feature.as_deref();
            // A layer is written one plot along from where it was judged.
            if plots < sea {
                assert!(is_sea(tile), "land {plots} plots from the pole");
            }
            match feature {
                Some("ice") => {
                    assert!(plots <= 4, "ice {plots} plots from the pole");
                    ice += 1;
                }
                Some("jungle") => {
                    let off = f64::from((plots - equator).abs());
                    assert!(off <= tropics, "rainforest {plots} plots from the pole");
                    rainforest += 1;
                }
                Some("oasis" | "geothermal_fissure") => panic!("{feature:?} on a tilted world"),
                Some("reef") => {
                    assert!(plots > (world.height + 9) / 10);
                    reefs += 1;
                }
                _ => {}
            }
            coast += usize::from(tile.terrain == "coast");
            near_water += usize::from(plots <= 4 && is_sea(tile));
            // The bands' edges are roughened by up to two plots.
            if tile.terrain == "snow" {
                let cold = f64::from(65 * world.height) / 180.0 - 2.0;
                assert!(
                    f64::from((plots - equator).abs()) >= cold,
                    "snow at {plots}"
                );
            }
        }
    }
    // Sixty throws in sixty-five freeze a plot on a Small map.
    let share = ice as f64 / near_water as f64;
    assert!(
        (0.85..0.97).contains(&share),
        "{share:.2} of the polar sea froze"
    );
    assert!(rainforest > 100, "{rainforest}");
    assert!(reefs * 100 < coast * 9, "{reefs} reefs on {coast}");
}
