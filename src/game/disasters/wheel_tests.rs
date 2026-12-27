//! The disaster wheel: one roll a turn, counted by river and volcano, and the
//! storms the wind drives. The rule and its numbers are read off the game's
//! own logs; `docs/FIDELITY.md` has them.

use super::*;

/// A Small-sized world with nothing on it that can flood or erupt.
fn dry_world() -> Game {
    let mut game = Game::new_full(2, 74, 46, 4245, 500, 0, false);
    let volcanic: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(_, tile)| game.rules.is_volcano(tile) || tile.is_floodplain())
        .map(|(position, _)| *position)
        .collect();
    for position in volcanic {
        game.map.tiles.get_mut(&position).unwrap().feature = None;
    }
    game.map.set_floodplains(Vec::new());
    game
}

/// The first `count` open land tiles, no two of them touching.
fn open_ground(game: &Game, count: usize) -> Vec<Pos> {
    let mut found: Vec<Pos> = Vec::new();
    for (position, tile) in game.map.tiles.iter() {
        if !game.rules.is_water(tile)
            && tile.feature.is_none()
            && found.iter().all(|other| game.wdist(*other, *position) > 2)
        {
            found.push(*position);
            if found.len() == count {
                break;
            }
        }
    }
    assert_eq!(found.len(), count);
    found
}

fn become_feature(game: &mut Game, position: Pos, feature: &str) {
    game.map.tiles.get_mut(&position).unwrap().feature = Some(Name::new(feature));
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// A row's slices together: each is a whole number of marks, ten to an
/// occurrence.
fn marks(row: &[f64], wider: f64) -> f64 {
    let slice = |occurrences: &f64| (10.0 * occurrences * wider + 1e-9).floor() / 10.0;
    row.iter().map(slice).sum()
}

/// Moderate's rows for a river's floods and a volcano's eruptions.
const FLOODS: [f64; 3] = [2.0, 1.5, 1.0];
const ERUPTIONS: [f64; 3] = [4.0, 2.5, 1.5];

/// ★ `OccurrencesPerGame` for floods is a river's, not the world's: Moderate's
/// 2, 1.5 and 1 for each river a civilization has seen, three tenths more until
/// the first of each. Read as the world's, the engine had one flood for every
/// ten the game has.
#[cfg(any())]
fn each_river_floods_on_its_own_count() {
    let mut game = dry_world();
    assert_eq!(game.disaster_rate("river_flood"), 0.0);
    let banks = open_ground(&game, 3);
    for bank in &banks {
        become_feature(&mut game, *bank, "grassland_floodplains");
        for pid in 0..game.players.len() {
            game.players[pid].explored.remove(bank);
        }
    }
    game.map
        .set_floodplains(banks.iter().map(|bank| vec![*bank]).collect());
    assert_eq!(
        game.disaster_rate("river_flood"),
        0.0,
        "a river nobody has seen has no name and no floods"
    );
    game.players[0].explored.insert(banks[0]);
    assert!(close(
        game.disaster_rate("river_flood"),
        marks(&FLOODS, 1.3)
    ));
    game.players[1].explored.insert(banks[1]);
    assert!(close(
        game.disaster_rate("river_flood"),
        2.0 * marks(&FLOODS, 1.3)
    ));
    game.disaster_sites.strike(banks[0], 1);
    assert!(close(
        game.disaster_rate("river_flood"),
        2.0 * marks(&FLOODS, 1.3) - 0.3 * 2.0
    ));
}

/// Two floodplains that touch are still two rivers, and each floods alone.
/// A board that was never told takes the patch for one.
#[cfg(any())]
fn rivers_that_touch_flood_apart() {
    let mut game = dry_world();
    let middle = open_ground(&game, 1)[0];
    let other = game.map.neighbors(middle)[0];
    for bank in [middle, other] {
        become_feature(&mut game, bank, "plains_floodplains");
        game.players[0].explored.insert(bank);
    }
    assert_eq!(game.map.floodplains().len(), 1);
    game.map.set_floodplains(vec![vec![middle], vec![other]]);
    assert_eq!(game.map.floodplains().len(), 2);
    assert!(close(
        game.disaster_rate("river_flood"),
        2.0 * marks(&FLOODS, 1.3)
    ));
}

/// Every Floodplains tile of a generated world belongs to a river of its map,
/// and a save keeps them apart.
#[cfg(any())]
fn a_generated_world_knows_which_river_floods_which_ground() {
    let game = Game::new_full(6, 74, 46, 91, 250, 0, false);
    let rivers = game.map.floodplains();
    assert!(rivers.len() >= 5, "{} rivers", rivers.len());
    assert!(rivers.iter().all(|river| (4..=10).contains(&river.len())));
    let told: BTreeSet<Pos> = rivers.iter().flatten().copied().collect();
    let on_the_map: BTreeSet<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(_, tile)| tile.is_floodplain())
        .map(|(position, _)| *position)
        .collect();
    assert!(on_the_map.is_subset(&told));
    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(restored.map.floodplains(), rivers);
}

/// Every cone starts asleep and counts from the turn it wakes. The three
/// volcanic Natural Wonders have rows of their own and are never asleep.
#[cfg(any())]
fn eruptions_count_by_active_volcano() {
    let mut game = dry_world();
    let ground = open_ground(&game, 3);
    become_feature(&mut game, ground[0], "volcano");
    assert!(!game.volcano_active(ground[0]));
    assert_eq!(game.disaster_rate("volcanic_eruption"), 0.0);
    game.disaster_sites.awake.insert(ground[0]);
    assert!(close(
        game.disaster_rate("volcanic_eruption"),
        marks(&ERUPTIONS, 1.3)
    ));
    game.disaster_sites.awake.clear();

    become_feature(&mut game, ground[1], "vesuvius");
    let wheel = game.disaster_wheel();
    let vesuvius: Vec<(u8, f64)> = wheel
        .iter()
        .filter(|slice| slice.class == "volcanic_eruption")
        .map(|slice| (slice.severity, slice.per_game))
        .collect();
    assert_eq!(vesuvius.len(), 1, "only ever the worst eruption");
    assert_eq!(vesuvius[0].0, 3);
    assert!(close(vesuvius[0].1, 7.0 * 1.3));

    become_feature(&mut game, ground[1], "eyjafjallajokull");
    let twin = game.map.neighbors(ground[1])[0];
    become_feature(&mut game, twin, "eyjafjallajokull");
    let rate = game.disaster_rate("volcanic_eruption");
    let row = marks(&[4.0, 2.5], 1.3);
    assert!(close(rate, row), "two tiles, one volcano: {rate}");
}

/// The classes with no place of their own go by the size of the map: Moderate's
/// counts are for a Standard one, and a Small one has three quarters of it.
#[cfg(any())]
fn storms_droughts_and_fires_go_by_the_size_of_the_map() {
    let game = dry_world();
    let small = 74.0 * 46.0 / 4536.0;
    let rows: [(&str, &[f64]); 7] = [
        ("drought", &[23.0, 5.0]),
        ("hurricane", &[15.0, 3.0]),
        ("tornado", &[15.0, 3.0]),
        ("blizzard", &[8.0, 2.0]),
        ("dust_storm", &[8.0, 2.0]),
        ("forest_fire", &[6.0]),
        ("jungle_fire", &[6.0]),
    ];
    for (class, moderate) in rows {
        let rate = game.disaster_rate(class);
        assert!(close(rate, marks(moderate, small)), "{class}: {rate}");
    }
}

/// `ChanceIncreasePerDegree`: warming feeds floods and the worse storms and
/// leaves the milder ones and the volcanoes alone.
#[cfg(any())]
fn a_degree_of_warming_widens_only_the_slices_that_ask_for_it() {
    let mut game = dry_world();
    let ground = open_ground(&game, 2);
    become_feature(&mut game, ground[0], "vesuvius");
    become_feature(&mut game, ground[1], "floodplains");
    game.map.set_floodplains(vec![vec![ground[1]]]);
    game.players[0].explored.insert(ground[1]);
    let width = |game: &Game, class: &str, severity: u8| {
        game.disaster_wheel()
            .iter()
            .filter(|slice| slice.class == class && slice.severity == severity)
            .map(|slice| slice.per_game)
            .sum::<f64>()
    };
    let slices = [
        ("river_flood", 1, 1.4),
        ("river_flood", 3, 1.4),
        ("volcanic_eruption", 3, 1.0),
        ("hurricane", 1, 1.0),
        ("hurricane", 2, 2.0),
        ("drought", 1, 1.0),
        ("drought", 2, 2.0),
        ("forest_fire", 1, 2.0),
    ];
    let cold: Vec<f64> = slices
        .iter()
        .map(|(class, severity, _)| width(&game, class, *severity))
        .collect();
    // Two degrees: four climate points' worth of CO2.
    game.players[0].co2_emissions = 4.0 * game.co2_per_climate_point();
    for ((class, severity, wider), cold) in slices.iter().zip(cold) {
        let warm = width(&game, class, *severity);
        assert!(
            close(warm, marks(&[cold], *wider)),
            "{class} {severity}: {cold} to {warm}"
        );
    }
}

/// Carbon Recapture can leave the world cooler than it began. The host's chance
/// of a flood read 6% cold, 20% at 13.2 degrees and -8% at -13.4.
#[cfg(any())]
fn a_world_cooler_than_it_began_has_fewer_disasters() {
    let mut game = dry_world();
    let bank = open_ground(&game, 1)[0];
    become_feature(&mut game, bank, "floodplains");
    game.map.set_floodplains(vec![vec![bank]]);
    game.players[0].explored.insert(bank);
    let point = game.co2_per_climate_point();
    let at = |game: &mut Game, degrees: f64| {
        // One empire burned, and another took more back than that.
        game.players[0].co2_emissions = 5.0 * point;
        game.players[1].co2_emissions = 2.0 * degrees * point - 5.0 * point;
        ["river_flood", "drought", "volcanic_eruption"].map(|class| game.disaster_rate(class))
    };
    let [floods, droughts, eruptions] = at(&mut game, 0.0);
    assert!(floods > 0.0 && droughts > 0.0);
    let [cooler, drier, _] = at(&mut game, -2.0);
    assert!(close(cooler, floods - marks(&[2.6, 1.9, 1.3], 0.4)));
    assert!(drier < droughts);
    assert_eq!(game.climate_points(), 0);

    // Past five degrees a flood is less likely than never.
    let [frozen, _, same] = at(&mut game, -10.0);
    assert!(close(frozen, -floods));
    assert!(close(same, eruptions));
    let wheel = game.disaster_wheel();
    let rim = game.wheel_rim(&wheel);
    assert!(rim >= f64::from(game.max_turns));
    for spin in 0..2_000 {
        let mut roll = Rng::new(spin).f64() * rim;
        let struck = wheel.iter().find(|slice| {
            roll -= slice.per_game;
            roll < 0.0
        });
        assert!(struck.is_none_or(|slice| slice.per_game > 0.0));
    }
}

/// The climate screen's chances, whole percents of an Online game's 2,500
/// marks. On Small maps live storms read 16% cold, 17% from about a quarter of a
/// degree and 18% from about 0.9; three known rivers read 6% and never 7%, six 13% and never 14%.
#[cfg(any())]
fn the_chances_are_the_ones_the_climate_screen_shows() {
    let mut game = dry_world();
    let percent = |game: &Game, classes: &[&str]| {
        let marks: f64 = classes.iter().map(|class| game.disaster_rate(class)).sum();
        (10.0 * marks / 2_500.0 * 100.0 + 1e-6).floor()
    };
    let storms = ["hurricane", "tornado", "blizzard", "dust_storm"];
    for (degrees, storm, drought) in [(0.0, 16.0, 8.0), (0.3, 17.0, 8.0), (1.0, 18.0, 9.0)] {
        game.players[0].co2_emissions = 2.0 * degrees * game.co2_per_climate_point();
        assert_eq!(percent(&game, &storms), storm, "storms at {degrees}");
        assert_eq!(
            percent(&game, &["drought"]),
            drought,
            "drought at {degrees}"
        );
    }
    game.players[0].co2_emissions = 0.0;
    let banks = open_ground(&game, 6);
    for bank in &banks {
        become_feature(&mut game, *bank, "grassland_floodplains");
        game.players[0].explored.remove(bank);
    }
    game.map
        .set_floodplains(banks.iter().map(|bank| vec![*bank]).collect());
    for (known, flood) in [2.0, 4.0, 6.0, 9.0, 11.0, 13.0].into_iter().enumerate() {
        game.players[0].explored.insert(banks[known]);
        assert_eq!(
            percent(&game, &["river_flood"]),
            flood,
            "{} rivers",
            known + 1
        );
    }
}

/// The game's roll is on a wheel of one the turn the climate changes: nothing
/// new strikes.
#[cfg(any())]
fn nothing_strikes_on_the_turn_the_climate_changes() {
    let mut game = Game::new_full(2, 30, 18, 4243, 5, 0, false);
    game.disaster_intensity = 4;
    for _ in 0..20 {
        game.turn += 1;
        game.process_disasters(true);
    }
    assert!(game.chronicle.disasters.events.is_empty());
    for _ in 0..20 {
        game.turn += 1;
        game.process_disasters(false);
    }
    assert!(!game.chronicle.disasters.events.is_empty());
}

/// Cones wake one at a time, only once a civilization has seen them, and one
/// goes back to sleep once Moderate's 70% are awake.
#[cfg(any())]
fn volcanoes_wake_once_seen_and_fall_asleep_again() {
    let mut game = dry_world();
    let cones = open_ground(&game, 6);
    for cone in &cones {
        become_feature(&mut game, *cone, "volcano");
        for pid in 0..game.players.len() {
            game.players[pid].explored.remove(cone);
        }
    }
    let live = |game: &mut Game, turns: u32| {
        let mut most = 0;
        for _ in 0..turns {
            game.turn += 1;
            let before = game.disaster_sites.awake.len();
            game.stir_volcanoes();
            let after = game.disaster_sites.awake.len();
            assert!(after.abs_diff(before) <= 1);
            most = most.max(after);
        }
        most
    };
    assert_eq!(live(&mut game, 1_000), 0, "nobody has seen one");
    for cone in &cones {
        game.players[0].explored.insert(*cone);
    }
    // Four of six are 67%, so a fifth wakes; five are 83%, so one sleeps.
    assert_eq!(live(&mut game, 4_000), 5);
    assert!(game.disaster_sites.awake.len() >= 4);

    let cone = *game.disaster_sites.awake.first().unwrap();
    game.disaster_sites.strike(cone, 2);
    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(restored.disaster_sites, game.disaster_sites);
}

/// A world of ten cones, of which `seen` are seen, that `awake` woke and
/// that has `wonders` volcanoes among its Natural Wonders. How many of 20,000
/// rolls stir one.
fn stirred(seen: usize, awake: usize, wonders: &[&str]) -> f64 {
    let mut game = dry_world();
    let ground = open_ground(&game, 10 + wonders.len());
    for (place, cone) in ground.iter().enumerate() {
        let wonder = place.checked_sub(10).map(|wonder| wonders[wonder]);
        become_feature(&mut game, *cone, wonder.unwrap_or("volcano"));
        for pid in 0..game.players.len() {
            game.players[pid].explored.remove(cone);
        }
        if place < seen {
            game.players[0].explored.insert(*cone);
        }
        if place < awake {
            game.disaster_sites.awake.insert(*cone);
        }
    }
    let was = game.disaster_sites.clone();
    let mut stirred = 0;
    for turn in 0..20_000 {
        game.turn = turn;
        game.stir_volcanoes();
        stirred += u32::from(game.disaster_sites != was);
        game.disaster_sites = was.clone();
    }
    f64::from(stirred) / 20_000.0
}

/// 500 turns and ten cones: one roll in 25, sooner while the world is short of
/// them by much, and at exactly 70% one falls asleep.
#[cfg(any())]
fn a_world_short_of_volcanoes_wakes_them_sooner() {
    for (seen, awake, wonders, one_in) in [
        // 10 cones seen and 10% awake: 60 missing, 600 in all, six times as
        // likely: 25 / 6 = 4.
        (10, 1, &[][..], 4.0),
        // 3 seen: 60 x 3 = 180 is under 200.
        (3, 1, &[][..], 25.0),
        // 4 seen: 240, twice as likely: 25 / 2 = 12.
        (4, 1, &[][..], 12.0),
        // 60% awake: 10 missing, 100 in all.
        (10, 6, &[][..], 25.0),
        // 70%: one falls asleep, at the plain odds.
        (10, 7, &[][..], 25.0),
        // Three wonders awake too: 100 x 4 / 13 is 30%, 40 missing, 400: 25 / 4.
        (
            10,
            1,
            &["vesuvius", "kilimanjaro", "eyjafjallajokull"][..],
            6.0,
        ),
    ] {
        let share = stirred(seen, awake, wonders);
        let off = (share - 1.0 / one_in).abs();
        assert!(off < 0.02, "{seen} seen, {awake} awake: {share}");
    }
    // Every cone seen is awake: nothing wakes, however few they are.
    assert_eq!(stirred(2, 2, &[]), 0.0);
}

/// On a storm's last turn every chance is half, in whole percents, of harm and
/// of silt; on a coastal lowland the game keeps the row's own number.
#[cfg(any())]
fn a_storm_on_its_last_turn_strikes_half_as_often() {
    let game = dry_world();
    let storm = |ends| Storm {
        kind: "hurricane".to_string(),
        pos: *game.map.tiles.keys().next().unwrap(),
        heading: 0,
        severity: 1,
        ends,
        struck: Vec::new(),
        forecast: Default::default(),
    };
    let whole = game.storm_rows(&storm(game.turn + 2), game.turn).unwrap();
    assert_eq!(whole, game.rules.disasters["hurricane"]);
    let half = game.storm_rows(&storm(game.turn + 1), game.turn).unwrap();
    let [mild, worst] = [1, 2].map(|severity| half.damage(severity));
    assert_eq!(mild.improvement_destroyed, 0.12);
    assert_eq!(mild.improvement_pillaged, 0.25);
    assert_eq!(mild.district_pillaged, 0.07);
    assert_eq!(mild.building_pillaged, 0.2);
    assert_eq!(mild.coastal_lowland_pillaged, 1.0);
    assert_eq!(mild.naval_units, [0.3, 40.0, 60.0]);
    assert_eq!(worst.land_units, [0.5, 40.0, 60.0]);
    assert_eq!(half.fertility_chance, [0.15, 0.22]);
    assert_eq!(half.fertility_production_chance, [0.0, 0.07]);
    assert_eq!((half.movement, &half.hexes), (whole.movement, &whole.hexes));
}

/// The third turn is the last one, and its strikes are the ones that are half.
#[cfg(any())]
fn a_storm_leaves_less_silt_on_its_third_turn() {
    let mut left = [0.0; 2];
    for seed in 0..40 {
        let mut game = dry_world();
        game.seed = seed;
        for tile in game.map.tiles.values_mut() {
            tile.terrain = crate::name!("desert");
            tile.feature = None;
            tile.disaster_food = 0.0;
        }
        let row = game.edit_rules().disasters.get_mut("dust_storm").unwrap();
        row.fertility_chance = vec![1.0; 2];
        game.trigger_storm("dust_storm", 2, &mut Rng::new(seed));
        for share in &mut left {
            let food = |game: &Game| -> f64 {
                game.map.tiles.values().map(|tile| tile.disaster_food).sum()
            };
            let (before, was) = (food(&game), game.storms[0].struck.len());
            game.turn += 1;
            game.advance_storms();
            let fresh = (game.storms[0].struck.len() - was) as f64;
            *share += (food(&game) - before) / fresh / 40.0;
        }
        game.turn += 1;
        game.advance_storms();
        assert!(game.storms.is_empty());
    }
    assert!(left[0] > 0.9, "{left:?}");
    assert!((0.4..0.6).contains(&left[1]), "{left:?}");
}

/// ★ A storm crosses up to eight tiles a turn, one Movement at sea and two on
/// land, and goes the way of its wind belt at every step. It used to creep one
/// tile a turn along a heading drawn at random.
#[cfg(any())]
fn a_storm_runs_with_the_wind() {
    let game = dry_world();
    let spec = game.rules.disasters["hurricane"].clone();
    let mut lengths = BTreeSet::new();
    for (index, (origin, tile)) in game.map.tiles.iter().enumerate() {
        if !game.rules.is_water(tile) || index % 97 != 0 {
            continue;
        }
        let mut storm = Storm {
            kind: "hurricane".to_string(),
            pos: *origin,
            heading: 0,
            severity: 1,
            ends: game.turn + 3,
            struck: Vec::new(),
            forecast: Default::default(),
        };
        // The tiles it can reach are the ones the forecast weighs.
        let mut world = game.clone();
        world.drive_storm(&mut storm, &spec);
        assert!(
            game.storm_strike_chance(
                &Storm {
                    pos: *origin,
                    struck: Vec::new(),
                    forecast: Default::default(),
                    ..storm.clone()
                },
                storm.pos
            ) > 0.0
        );
        lengths.insert(game.wdist(*origin, storm.pos));
    }
    assert!(
        lengths.iter().all(|length| (2..=8).contains(length)),
        "{lengths:?}"
    );
    assert!(lengths.contains(&8) || lengths.contains(&7), "{lengths:?}");

    // Westward in the tropics and past the sixtieth parallels, eastward
    // between, and never straight against the belt.
    let (mut belts, mut equator) = (BTreeSet::new(), 0);
    for position in game.map.tiles.keys() {
        let (_, latitude) = game.map.lon_lat(*position);
        let east = (30.0..60.0).contains(&latitude.abs());
        belts.insert(east);
        for next in game.winds(*position) {
            let heading = game.map.direction_to(*position, next).unwrap();
            assert_eq!([0, 1, 5].contains(&heading), east, "{latitude}: {heading}");
        }
        if latitude.abs() < 5.0 {
            let poleward = if latitude >= 0.0 { 2 } else { 4 };
            let headings: BTreeSet<_> = (game.winds(*position).iter())
                .map(|next| game.map.direction_to(*position, *next).unwrap())
                .collect();
            assert_eq!(headings, BTreeSet::from([3, poleward]), "{latitude}");
            equator += 1;
        }
    }
    assert_eq!(belts.len(), 2);
    assert!(equator > 0);
}

/// Two thousand turns of wind from one place take the storm over each tile as
/// often as the forecast says, and a storm that moved has a forecast anew.
#[cfg(any())]
fn the_forecast_is_how_often_the_wind_takes_a_storm_there() {
    let mut game = dry_world();
    for (class, severity) in [("dust_storm", 1), ("hurricane", 2)] {
        let spec = game.rules.disasters[class].clone();
        let start = *game
            .map
            .tiles
            .keys()
            .find(|position| game.wdisk(**position, 10).len() == 331)
            .unwrap();
        let standing = |ends| Storm {
            kind: class.to_string(),
            pos: start,
            heading: 0,
            severity,
            ends,
            struck: Vec::new(),
            forecast: Default::default(),
        };
        let mut times: BTreeMap<Pos, u32> = BTreeMap::new();
        for turn in 0..2_000 {
            game.turn = turn;
            let mut storm = standing(turn + 3);
            game.drive_storm(&mut storm, &spec);
            for position in &storm.struck {
                *times.entry(*position).or_default() += 1;
            }
        }
        let storm = standing(game.turn + 3);
        for position in game.map.tiles.keys() {
            let often = f64::from(times.get(position).copied().unwrap_or(0)) / 2_000.0;
            let chance = game.storm_strike_chance(&storm, *position);
            assert!(
                (often - chance).abs() < 0.05,
                "{class} at {position:?}: {often} of the time, forecast {chance}"
            );
        }
        let mut moved = storm.clone();
        game.drive_storm(&mut moved, &spec);
        moved.struck.clear();
        assert!(game.map.tiles.keys().any(|position| {
            game.storm_strike_chance(&moved, *position)
                != game.storm_strike_chance(&storm, *position)
        }));
        let mut fresh = moved.clone();
        fresh.forecast = Default::default();
        for position in game.map.tiles.keys() {
            assert_eq!(
                game.storm_strike_chance(&moved, *position),
                game.storm_strike_chance(&fresh, *position)
            );
        }
    }
}

/// A storm that covers seven tiles and moves by one keeps most of its ground
/// from one step to the next, and strikes none of it twice.
#[cfg(any())]
fn a_moving_storm_strikes_a_tile_once() {
    let mut game = dry_world();
    // Every tile struck leaves one Food behind, so Food counts the strikes.
    let spec = {
        let row = game.edit_rules().disasters.get_mut("dust_storm").unwrap();
        row.fertility_chance = vec![1.0; 2];
        row.fertility_production_chance = vec![0.0; 2];
        row.clone()
    };
    let start = *game
        .map
        .tiles
        .iter()
        .find(|(position, _)| {
            game.wdisk(**position, 3).iter().all(|at| {
                let tile = &game.map.tiles[at];
                !game.rules.is_water(tile) && game.rules.is_passable(tile)
            })
        })
        .map(|(position, _)| position)
        .expect("a wide plain");
    for tile in game.map.tiles.values_mut() {
        tile.disaster_food = 0.0;
    }
    let mut storm = Storm {
        kind: "dust_storm".to_string(),
        pos: start,
        heading: 0,
        severity: 2,
        ends: game.turn + 3,
        struck: Vec::new(),
        forecast: Default::default(),
    };
    for _ in 0..2 {
        game.drive_storm(&mut storm, &spec);
        game.turn += 1;
    }
    assert!(storm.struck.len() > 14, "{}", storm.struck.len());
    for (position, tile) in game.map.tiles.iter() {
        let once = storm.struck.contains(position) && !game.rules.is_water(tile);
        assert!(
            tile.disaster_food <= f64::from(u8::from(once)),
            "{position:?} was struck {} times",
            tile.disaster_food
        );
    }
    assert!(storm
        .struck
        .iter()
        .any(|position| game.map.tiles[position].disaster_food > 0.0));
    for position in &storm.struck {
        assert_eq!(game.storm_strike_chance(&storm, *position), 0.0);
    }
}

/// `RandomEvents.Hexes`: 3, 7 or 19 tiles by the storm, 3 being its own and the
/// two to the north.
#[cfg(any())]
fn a_storm_covers_the_shipped_number_of_tiles() {
    let game = dry_world();
    let center = *game
        .map
        .tiles
        .keys()
        .find(|position| game.wdisk(**position, 2).len() == 19)
        .unwrap();
    for (class, hexes) in [
        ("hurricane", [7, 19]),
        ("blizzard", [7, 19]),
        ("dust_storm", [3, 7]),
        ("tornado", [1, 3]),
    ] {
        let spec = &game.rules.disasters[class];
        for (tier, hexes) in hexes.into_iter().enumerate() {
            assert_eq!(spec.hexes(tier as u8 + 1), hexes, "{class}");
            assert_eq!(game.storm_footprint(center, hexes).len(), hexes as usize);
        }
    }
}

/// `RandomEvent_Terrains`. On two maps the game's roll for a hurricane's start
/// was out of 1,585 and 1,674, exactly their deep Ocean plots; CIVVIS had also
/// let one form on the Coast, beside the cities.
#[cfg(any())]
fn every_storm_and_drought_starts_on_its_own_ground() {
    let mut game = dry_world();
    for (class, ground) in [
        ("hurricane", vec!["ocean"]),
        ("tornado", vec!["plains", "grassland"]),
        ("blizzard", vec!["tundra", "snow"]),
        ("dust_storm", vec!["desert"]),
    ] {
        for seed in 0..12 {
            game.storms.clear();
            game.trigger_storm(class, 2, &mut Rng::new(seed));
            let start = game.storms[0].pos;
            let terrain = game.map.tiles[&start].terrain;
            assert!(ground.contains(&terrain.as_str()), "{class}: {terrain}");
        }
    }

    // A drought asks for seven open plots of Grassland and Plains, flat or Hills, with no
    // river and no sea beside any of them. In the logs all the ground of 210 of 222 was.
    let seven = |game: &Game, at: Pos| {
        let ground = game.wdisk(at, 1);
        ground.len() == 7
            && ground.iter().all(|at| {
                let tile = &game.map.tiles[at];
                matches!(tile.terrain.as_str(), "plains" | "grassland")
                    && tile.feature.is_none()
                    && !tile.has_river()
                    && !game.plot_borders(*at, |beside| game.makes_a_coast(beside))
            })
    };
    let open: Vec<Pos> = game.map.tiles.keys().copied().collect();
    let open: BTreeSet<Pos> = open.into_iter().filter(|at| seven(&game, *at)).collect();
    assert!(!open.is_empty());
    for seed in 0..12 {
        game.droughts.clear();
        game.trigger_drought(1, &mut Rng::new(seed));
        assert_eq!(game.droughts.len(), 1);
        let tiles = &game.droughts[0].tiles;
        assert_eq!(tiles.len(), 7);
        let middle = |at: &&Pos| tiles.iter().all(|tile| game.wdist(**at, *tile) <= 1);
        assert!(open.contains(tiles.iter().find(middle).unwrap()));
    }
    game.droughts.clear();
    for tile in game.map.tiles.values_mut() {
        if matches!(tile.terrain.as_str(), "plains" | "grassland") {
            tile.terrain = crate::name!("desert");
        }
    }
    game.trigger_drought(1, &mut Rng::new(1));
    assert!(game.droughts.is_empty(), "the desert has no droughts");
}

/// The wheel has a slice for the mild tornado and the game never makes one.
#[cfg(any())]
fn the_mild_tornado_never_forms() {
    let mut game = dry_world();
    let mut rng = Rng::new(3);
    game.trigger_storm("tornado", 1, &mut rng);
    assert!(game.storms.is_empty());
    game.trigger_storm("tornado", 2, &mut rng);
    assert_eq!(game.storms.len(), 1);
}

/// The storms of nineteen plots start where two plots of their ground lie
/// together away from the edge of the map; the others need one.
#[cfg(any())]
fn a_great_storm_starts_on_two_plots_together_off_the_edge() {
    let ocean = |waters: &[(i32, i32)]| {
        let mut game = dry_world();
        for tile in game.map.tiles.values_mut() {
            if tile.terrain == crate::name!("ocean") {
                tile.terrain = crate::name!("coast");
            }
        }
        for (col, row) in waters {
            let at = crate::hex::offset_to_axial(*col, *row);
            game.map.tiles.get_mut(&at).unwrap().terrain = crate::name!("ocean");
        }
        [1, 2].map(|severity| {
            game.storms.clear();
            game.trigger_storm("hurricane", severity, &mut Rng::new(7));
            game.storms.len()
        })
    };
    assert_eq!(ocean(&[(20, 20)]), [1, 0], "one plot alone");
    assert_eq!(ocean(&[(20, 20), (21, 20)]), [1, 1], "two together");
    assert_eq!(ocean(&[(20, 0), (21, 0)]), [1, 0], "on the edge");
    assert_eq!(ocean(&[]), [0, 0]);
}

/// A flood covers its river's whole floodplain and no other river's.
#[cfg(any())]
fn a_flood_covers_its_own_river() {
    let mut game = dry_world();
    game.edit_rules()
        .disasters
        .get_mut("river_flood")
        .unwrap()
        .fertility_by_feature
        .get_mut(&crate::name!("plains_floodplains"))
        .unwrap()
        .food = vec![1.0; 3];
    let ground = open_ground(&game, 4);
    for bank in &ground {
        become_feature(&mut game, *bank, "plains_floodplains");
        game.map.tiles.get_mut(bank).unwrap().disaster_food = 0.0;
    }
    let slice = DisasterSlice {
        class: crate::name!("river_flood"),
        severity: 1,
        place: Some(DisasterPlace {
            site: ground[0],
            tiles: ground[..3].to_vec(),
            wonder: None,
        }),
        plant: None,
        per_game: 1.0,
    };
    game.strike(&slice, &mut Rng::new(5));
    for (index, bank) in ground.iter().enumerate() {
        assert_eq!(game.map.tiles[bank].disaster_food > 0.0, index < 3);
    }
    assert!(game.disaster_sites.has_struck(ground[0], 1));
    assert!(!game.disaster_sites.has_struck(ground[0], 2));
}
