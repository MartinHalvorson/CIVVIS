use super::*;

fn game_with_capitals(seed: u64) -> (Game, Vec<u32>) {
    game_of(2, seed)
}

fn game_of(players: usize, seed: u64) -> (Game, Vec<u32>) {
    let mut game = Game::new_full(players, 24, 16, seed, 200, 0, false);
    let mut cities = Vec::new();
    for pid in 0..players {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        let city = game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
        cities.push(city);
    }
    (game, cities)
}

#[cfg(any())]
fn art_museum_theming_needs_one_type_of_art_and_three_artists() {
    let (mut game, cities) = game_with_capitals(91_804);
    let city = cities[0];
    let square = game.cities[&city].owned_tiles[1];
    game.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("theater_square"), square);
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .extend([crate::name!("amphitheater"), crate::name!("art_museum")]);
    for (creator, era) in [
        ("Donatello", 3),
        ("Edmonia Lewis", 6),
        ("Boris Orlovsky", 7),
    ] {
        game.grant_great_work(0, "art", era, creator);
    }
    let culture_themed = game.city_yields(city).culture;
    let tourism_themed = game.tourism_per_turn(0);
    assert!(
        game.boost_met(
            0,
            &crate::rules::BoostSpec {
                trigger: "themed_buildings".to_string(),
                count: 1,
                percent: None,
            }
        ),
        "three sculptures, three artists: themed"
    );

    // Swap one artist for a second work by an existing one: the trio loses
    // its bonus (9 Culture, 6 Tourism), and the repeat pays 1 of each where it
    // paid 3 Culture and 2 Tourism.
    game.players[0].great_work_pieces[2].creator = "Donatello".to_string();
    let culture_plain = game.city_yields(city).culture;
    let tourism_plain = game.tourism_per_turn(0);
    let band = game.amenity_yield_mult(&game.cities[&city]);
    assert!((culture_themed - culture_plain - 11.0 * band).abs() < 1e-9);
    // The trio earns its theming Tourism independently of the Culture bonus.
    assert!((tourism_themed - tourism_plain - 7.0).abs() < 1e-9);
    assert!(!game.boost_met(
        0,
        &crate::rules::BoostSpec {
            trigger: "themed_buildings".to_string(),
            count: 1,
            percent: None,
        }
    ));
}

#[cfg(any())]
fn the_world_aims_for_three_barbarian_camps_per_major_civilization() {
    // BARBARIAN_CAMP_MAX_PER_MAJOR_CIV is 3, and
    // BARBARIAN_CAMP_FIRST_TURN_PERCENT_OF_TARGET_TO_ADD puts a third of
    // that on the map in the Barbarians' first turn. The tournament
    // lobby's eight majors therefore open against a handful of camps and
    // grow toward twenty-four, not toward nine.
    for players in [2_usize, 6, 8] {
        let g = Game::new_full(players, 44, 30, 4_170 + players as u64, 200, 0, true)
            .with_opening_camps();
        assert_eq!(
            g.barbarian_camp_target(),
            3 * players,
            "{players} majors should aim for three camps each"
        );
        let opening = g.barb_camps.len();
        let wanted = g.barbarian_camps_wanted(&g.watched_by_civilizations());
        assert!(
            (1..=(wanted * 33 / 100).max(1)).contains(&opening),
            "{players} majors should open against a third of what the world wants, \
             or one camp a continent: {opening}"
        );
        assert!(
            opening < g.barbarian_camp_target(),
            "the opening placement must leave room to grow"
        );
    }
}

/// A camp that lost its Scout gets another. (One party a report:
/// `barbarians/raid_tests.rs`.)
#[cfg(any())]
fn a_lost_scout_is_replaced() {
    let mut game = Game::new_full(2, 26, 16, 88_101, 200, 0, true).with_opening_camps();
    let barbarian = game.barb_pid.expect("a barbarian seat");
    let camp = *game.barb_camps.keys().next().expect("an opening camp");
    for other in game.barb_camps.keys().copied().collect::<Vec<_>>() {
        if other != camp {
            game.barb_camps.remove(&other);
        }
    }
    let scouts = |game: &Game| {
        game.barb_scout_homes
            .iter()
            .filter_map(|(unit, home)| (*home == camp).then_some(*unit))
            .collect::<Vec<_>>()
    };
    for scout in scouts(&game) {
        game.remove_unit(scout);
    }
    // A turn of the Barbarians, with nobody from another camp about: a Scout of
    // theirs looks round and takes a Builder it meets.
    let turn = |game: &mut Game| {
        for unit in game.player_unit_ids(barbarian) {
            if game.barbarian_unit_home(unit) != Some(camp) {
                game.remove_unit(unit);
            }
        }
        game.turn += 1;
        game.barbarian_phase();
    };
    let mut waited = 0;
    while scouts(&game).is_empty() {
        waited += 1;
        assert!(waited < 100, "the camp never raised another Scout");
        turn(&mut game);
    }
    assert_eq!(scouts(&game).len(), 1);
    assert_eq!(game.units[&scouts(&game)[0]].owner, barbarian);

    // Not on a tile where somebody's Builder stands.
    game.remove_unit(scouts(&game)[0]);
    let builders: Vec<u32> = game
        .wdisk(camp, 2)
        .into_iter()
        .filter(|near| *near != camp)
        .map(|near| game.spawn_unit("builder", 0, near))
        .collect();
    for _ in 0..100 {
        turn(&mut game);
        assert!(scouts(&game).is_empty(), "raised on top of a Builder");
    }
    for builder in builders {
        game.remove_unit(builder);
    }
    for _ in 0..100 {
        turn(&mut game);
    }
    assert_eq!(scouts(&game).len(), 1);
}

#[cfg(any())]
fn a_camp_is_never_seated_where_a_civilization_is_already_looking() {
    // The shipped rule, and the one this engine had no notion of: an
    // outpost appears "in any tile that is outside of the visible range of
    // any non-Barbarian unit or city". Distance floors alone let a camp
    // materialise five tiles from a capital in a Warrior's plain sight.
    let mut game = Game::new_full(6, 44, 30, 4_173, 500, 0, true);
    let barbarian = game.barb_pid.expect("a barbarian seat");
    let watchers: Vec<usize> = (0..game.players.len())
        .filter(|pid| *pid != barbarian)
        .collect();
    let mut checked = 0;
    for _ in 0..60 {
        game.turn += 1;
        game.barbarian_phase();
        for camp in game.barb_camps.keys().copied().collect::<Vec<_>>() {
            for pid in &watchers {
                assert!(
                    !game.player_can_see(*pid, camp),
                    "camp {camp:?} is seated in plain sight of player {pid}"
                );
            }
            for city in game.cities.values() {
                assert!(
                    game.wdist(camp, city.pos) >= BARBARIAN_CAMP_MINIMUM_DISTANCE_CITY,
                    "camp {camp:?} sits {} from a city",
                    game.wdist(camp, city.pos)
                );
            }
            for other in game.barb_camps.keys().filter(|other| **other != camp) {
                assert!(
                    game.wdist(camp, *other) > BARBARIAN_CAMP_MINIMUM_DISTANCE_ANOTHER_CAMP,
                    "camps {camp:?} and {other:?} sit {} apart",
                    game.wdist(camp, *other)
                );
            }
            checked += 1;
        }
    }
    assert!(checked > 0, "no camps were placed to check");
}

#[cfg(any())]
fn the_top_difficulties_also_spawn_barbarians_twice_as_often() {
    // BarbarianAttackForces carries SpawnRate alongside its force sizes,
    // and it is 2 for every band up to Emperor and 1 from Immortal. The
    // top band does not just field bigger parties -- it assembles them
    // twice as often, on the same band boundary the force scale uses.
    let rules = crate::rules::Rules::embedded();
    for difficulty in [
        "settler",
        "chieftain",
        "warlord",
        "prince",
        "king",
        "emperor",
    ] {
        assert_eq!(
            rules.difficulties[difficulty].barb_spawn_scale, 1.0,
            "{difficulty}"
        );
    }
    for difficulty in ["immortal", "deity"] {
        assert_eq!(
            rules.difficulties[difficulty].barb_spawn_scale, 0.5,
            "{difficulty}"
        );
    }

    // It does not reach the map. The game's own log gives every raid "spawn
    // rate 2", at King and at Deity, and the speed of the game shortens it: a
    // unit every second turn at Standard and one a turn on Online.
    use crate::setup::GameSpeed;
    let rearm = |difficulty: &str, speed: GameSpeed| {
        let mut game = Game::new_full(2, 40, 26, 4_172, 200, 0, true).with_opening_camps();
        // The barbarian seat's own rung (2026-08-24): the majors' rung no
        // longer reaches the camp.
        game.set_barbarian_difficulty(difficulty).unwrap();
        game.game_speed = speed;
        let camp = *game.barb_camps.keys().next().unwrap();
        let settler = game
            .player_unit_ids(0)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        let target = game.units[&settler].pos;
        game.found_city_for(0, target, None);
        game.barb_camp_targets.insert(camp, target);
        game.open_barbarian_raid(camp);
        game.barb_next_recruit.insert(camp, game.turn);
        game.barbarian_phase();
        game.barb_next_recruit[&camp] - game.turn
    };
    for difficulty in ["prince", "deity"] {
        assert_eq!(rearm(difficulty, GameSpeed::Standard), 2, "{difficulty}");
        assert_eq!(rearm(difficulty, GameSpeed::Online), 1, "{difficulty}");
    }
}

/// How many soldiers the operation on hand at `camp` takes.
fn party_size(game: &Game, camp: Pos) -> usize {
    let wanted = game.barbarian_party_wanted(camp);
    wanted.iter().map(|(_, count)| count).sum()
}

#[cfg(any())]
fn difficulty_scales_one_reported_barbarian_raid_party() {
    // BarbarianAttackForces bands its forces on difficulty and the bands
    // are what barb_force_scale carries: Settler and Chieftain at 0.5,
    // Warlord through Emperor at 1.0, Immortal and Deity at 1.5. Those
    // boundaries are exactly the shipped MinTargetDifficulty/
    // MaxTargetDifficulty pairs.
    let rules = crate::rules::Rules::embedded();
    for (difficulty, scale) in [
        ("settler", 0.5),
        ("chieftain", 0.5),
        ("warlord", 1.0),
        ("prince", 1.0),
        ("king", 1.0),
        ("emperor", 1.0),
        ("immortal", 1.5),
        ("deity", 1.5),
    ] {
        assert_eq!(
            rules.difficulties[difficulty].barb_force_scale, scale,
            "{difficulty}"
        );
    }

    // And the scale reaches the field rather than sitting in the data: one
    // report raises the exact difficulty-sized party at its own outpost.
    let seed = crate::rng::fixture_seed("BARBRAIDPARTY", 4_177);
    let count = |difficulty: &str| {
        let mut game = Game::new_full(2, 40, 26, seed, 200, 0, true).with_opening_camps();
        game.set_barbarian_difficulty(difficulty).unwrap();
        let camp = *game.barb_camps.keys().next().unwrap();
        let settler = game
            .player_unit_ids(0)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        let target = game.units[&settler].pos;
        game.found_city_for(0, target, None);
        game.barb_camp_targets.insert(camp, target);
        game.open_barbarian_raid(camp);
        game.barb_next_recruit.insert(camp, game.turn);
        let wanted = party_size(&game, camp);
        for _ in 0..20 {
            game.barbarian_phase();
            if game
                .barb_raider_homes
                .values()
                .filter(|home| **home == camp)
                .count()
                == wanted
            {
                break;
            }
            game.turn += 1;
        }
        game.barb_raider_homes
            .values()
            .filter(|home| **home == camp)
            .count()
    };
    let (low, standard, high) = (count("settler"), count("prince"), count("deity"));
    assert_eq!(low, 1, "Settler raises one melee raider");
    assert_eq!(standard, 3, "Prince raises two melee and one ranged raider");
    assert_eq!(high, 5, "Deity raises three melee and two ranged raiders");

    // And the majors' rung is not what decides it any more: a Settler seat
    // with the default barbarian rung (Emperor) stays in the standard band.
    let mut settler_seat = Game::new_full(2, 40, 26, seed, 200, 0, true).with_opening_camps();
    settler_seat.difficulty = "settler".to_string();
    let camp = *settler_seat.barb_camps.keys().next().unwrap();
    assert_eq!(party_size(&settler_seat, camp), 3);
}

/// `BARBARIAN_TECH_PERCENT` 50: a technology is the Barbarians' once half the
/// living majors know it, and not before.
#[cfg(any())]
fn barbarians_know_what_half_the_majors_know() {
    use super::barbarians::{BarbarianRole, BarbarianTribe};
    let mut game = Game::new_full(4, 34, 22, 91_805, 200, 0, true);
    game.set_barbarian_difficulty("prince").unwrap();
    let melee =
        |game: &Game| game.barbarian_tribe_pool(BarbarianTribe::Melee, BarbarianRole::Melee);
    let musketman = crate::name!("musketman");
    let gunpowder = crate::name!("gunpowder");
    assert!(game.rules.units[&musketman].tech.as_deref() == Some("gunpowder"));

    // Nobody knows anything: the camps make do with tech-free units.
    game.barbarians_learn();
    assert!(melee(&game).contains(&crate::name!("warrior")));
    assert!(!melee(&game).contains(&musketman));
    // Shipped `BarbarianFree`: these three are theirs from the start.
    let known = |game: &Game| -> Vec<Name> {
        let techs = game.rules.techs.iter().map(|(name, _)| *name);
        techs.filter(|tech| game.barbarians_know(*tech)).collect()
    };
    let free = known(&game);
    assert_eq!(free, ["bronze_working", "sailing", "shipbuilding"]);
    let ships =
        |game: &Game| game.barbarian_tribe_pool(BarbarianTribe::Naval, BarbarianRole::Ranged);
    assert_eq!(ships(&game), [crate::name!("quadrireme")]);

    // One major of four is a quarter, however far ahead it is.
    let every_tech: Vec<Name> = game.rules.techs.iter().map(|(name, _)| *name).collect();
    game.players[0].techs.extend(every_tech.iter().copied());
    game.barbarians_learn();
    assert!(
        !melee(&game).contains(&musketman),
        "the old rule armed the camps from the leader alone"
    );
    // Minor and barbarian seats are no part of the count.
    let outsiders: Vec<usize> = (0..game.players.len())
        .filter(|pid| !game.players[*pid].is_major())
        .collect();
    assert!(!outsiders.is_empty());
    for pid in outsiders {
        game.players[pid].techs.extend(every_tech.iter().copied());
    }
    game.barbarians_learn();
    assert_eq!(known(&game), free);

    // A dead major is not counted on either side: one of the three left is a
    // third, one of two is half.
    game.players[2].alive = false;
    game.barbarians_learn();
    assert!(!melee(&game).contains(&musketman), "one of three");
    game.players[1].techs.insert(gunpowder);
    game.barbarians_learn();
    assert!(melee(&game).contains(&musketman), "two of three");
    assert_eq!(known(&game).len(), free.len() + 1);
    for unit in &melee(&game) {
        let spec = &game.rules.units[unit];
        assert!(spec.unique_to.is_none());
        assert!(!matches!(spec.domain.as_deref(), Some("sea") | Some("air")));
    }

    // The Privateer's Mercantilism is learned the same way.
    let privateer = crate::name!("privateer");
    assert!(!ships(&game).contains(&privateer));
    for pid in [0, 1] {
        let mercantilism = crate::name!("mercantilism");
        game.players[pid].civics.insert(mercantilism);
    }
    game.barbarians_learn();
    assert!(ships(&game).contains(&privateer));

    // What they know they keep, through the death of one that knew it and
    // through a save.
    game.players[1].alive = false;
    game.players[0].techs.clear();
    game.barbarians_learn();
    assert!(melee(&game).contains(&musketman), "nobody alive knows it");
    let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert!(melee(&restored).contains(&musketman));
    assert!(ships(&restored).contains(&privateer));
}

/// The Barbarians of a measured table bring their rung's field clock: at Deity
/// the camps know what half of a live Deity table's AIs know by that turn,
/// whatever the majors on this board know. No other rung carries a clock, and
/// an ordinary game has none at any rung.
#[cfg(any())]
fn a_measured_tables_barbarians_keep_the_live_fields_clock() {
    use super::barbarians::{BarbarianRole, BarbarianTribe};
    use crate::setup::GameSpeed;
    let mut game = Game::new_full(2, 24, 16, 91_805, 250, 0, true);
    game.game_speed = GameSpeed::Online;
    let clock = game.rules.difficulties["deity"].barb_field_techs.clone();
    let gunpowder = clock["gunpowder"];
    let machinery = clock["machinery"];
    assert!(machinery < gunpowder);
    for (rung, spec) in game.rules.difficulties.iter() {
        assert_eq!(
            spec.barb_field_techs.is_empty(),
            rung.as_str() != "deity",
            "{rung}: only Deity has been measured"
        );
    }
    let melee =
        |game: &Game| game.barbarian_tribe_pool(BarbarianTribe::Melee, BarbarianRole::Melee);
    let musketman = crate::name!("musketman");

    game.set_barbarian_difficulty("deity").unwrap();
    game.turn = gunpowder;
    assert!(
        !melee(&game).contains(&musketman),
        "an ordinary game's Barbarians learn from its civilizations alone"
    );
    game.fixed_barbarian_level = true;
    game.turn = gunpowder - 1;
    assert!(!melee(&game).contains(&musketman));
    assert!(
        game.barbarian_tribe_pool(BarbarianTribe::Melee, BarbarianRole::Ranged)
            .contains(&crate::name!("crossbowman")),
        "Machinery is on the clock before Gunpowder"
    );
    game.turn = gunpowder;
    assert!(
        melee(&game).contains(&musketman),
        "no major on this board knows Gunpowder; the Deity field does"
    );
    assert!(game
        .players
        .iter()
        .all(|p| !p.techs.contains(&crate::name!("gunpowder"))));

    // The same turn at the default rung and at Immortal: no clock, so only
    // what the board's own majors know.
    for rung in ["emperor", "immortal"] {
        game.set_barbarian_difficulty(rung).unwrap();
        assert!(!melee(&game).contains(&musketman), "{rung}");
    }

    // The clock is in Online turns. Standard pays twice Online's costs, so
    // it reaches each entry at twice the turn.
    game.set_barbarian_difficulty("deity").unwrap();
    game.game_speed = GameSpeed::Standard;
    game.turn = gunpowder * 2 - 1;
    assert!(!melee(&game).contains(&musketman));
    game.turn = gunpowder * 2;
    assert!(melee(&game).contains(&musketman));

    // What the majors know still counts beside the clock.
    game.turn = 1;
    assert!(!melee(&game).contains(&musketman));
    game.players[0].techs.insert(crate::name!("gunpowder"));
    game.barbarians_learn();
    assert!(
        melee(&game).contains(&musketman),
        "one of two majors is half"
    );
}

/// The strongest by Combat Strength, whatever it shoots with, and never a
/// draw: the Field Cannon (50) before the Ranger (45), which shoots as hard.
#[cfg(any())]
fn a_camp_raises_the_strongest_unit_it_knows() {
    use super::barbarians::{BarbarianRole as R, BarbarianTribe as T};
    let mut game = Game::new_full(2, 40, 26, 4_172, 200, 0, true).with_opening_camps();
    let camp = *game.barb_camps.keys().next().unwrap();
    let barbarian = game.barb_pid.unwrap();
    game.barb_naval_camps.remove(&camp);
    game.barb_foot_camps.insert(camp);
    assert_eq!(game.barbarian_camp_tribe(camp), T::Melee);
    for beside in game.nbrs(camp) {
        let tile = game.map.tiles.get_mut(&beside).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
    }
    let techs = [
        "iron_working",
        "apprenticeship",
        "archery",
        "machinery",
        "rifling",
        "ballistics",
        "military_tactics",
    ];
    for tech in techs {
        game.barb_techs.insert(Name::new(tech));
    }
    for (role, kind) in [(R::Melee, "man_at_arms"), (R::Ranged, "field_cannon")] {
        for _ in 0..12 {
            assert!(game.raise_a_soldier(barbarian, camp, role));
            let soldier = *game.barb_raider_homes.keys().next().unwrap();
            assert_eq!(game.units[&soldier].kind, kind);
            game.remove_unit(soldier);
        }
    }
    let guard = game.barb_camp_guards[&camp];
    game.remove_unit(guard);
    game.spawn_barbarian_camp_units(camp);
    let guard = game.barb_camp_guards[&camp];
    assert_eq!(game.units[&guard].kind, "pikeman");
}

#[cfg(any())]
fn horses_within_three_tiles_make_a_camp_a_cavalry_tribe() {
    use super::barbarians::BarbarianTribe;
    let mut game = Game::new_full(2, 40, 26, 4_173, 200, 0, true).with_opening_camps();
    let camp = *game.barb_camps.keys().next().unwrap();
    game.barb_naval_camps.remove(&camp);
    let horses: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(_, tile)| tile.resource.as_deref() == Some("horses"))
        .map(|(position, _)| *position)
        .collect();
    for position in horses {
        game.map.tiles.get_mut(&position).unwrap().resource = None;
    }
    assert_eq!(game.barbarian_camp_tribe(camp), BarbarianTribe::Melee);

    let at_range = |game: &Game, range: i32| {
        game.wdisk(camp, range)
            .into_iter()
            .find(|position| game.wdist(camp, *position) == range)
            .unwrap()
    };
    let far = at_range(&game, 4);
    game.map.tiles.get_mut(&far).unwrap().resource = Some(crate::name!("horses"));
    assert_eq!(game.barbarian_camp_tribe(camp), BarbarianTribe::Melee);
    game.map.tiles.get_mut(&far).unwrap().resource = None;

    let near = at_range(&game, 3);
    game.map.tiles.get_mut(&near).unwrap().resource = Some(crate::name!("horses"));
    assert_eq!(game.barbarian_camp_tribe(camp), BarbarianTribe::Cavalry);

    game.barb_naval_camps.insert(camp);
    assert_eq!(game.barbarian_camp_tribe(camp), BarbarianTribe::Naval);
}

#[cfg(any())]
fn each_barbarian_tribe_raises_only_its_shipped_classes() {
    use super::barbarians::{BarbarianRole as R, BarbarianTribe as T};
    let game = Game::new_full(2, 24, 16, 91_805, 200, 0, true);
    let has = |pool: &[Name], unit: Name| pool.contains(&unit);

    let foot = game.barbarian_tribe_pool(T::Melee, R::Melee);
    assert!(has(&foot, crate::name!("warrior")));
    for unit in &foot {
        assert_eq!(game.rules.units[unit].promotion_class, "melee", "{unit}");
    }
    let foot_ranged = game.barbarian_tribe_pool(T::Melee, R::Ranged);
    assert!(has(&foot_ranged, crate::name!("slinger")));
    assert!(!has(&foot_ranged, crate::name!("barbarian_horse_archer")));

    let riders = game.barbarian_tribe_pool(T::Cavalry, R::Melee);
    assert!(has(&riders, crate::name!("barbarian_horseman")));
    assert!(!has(&riders, crate::name!("warrior")));
    let archers = game.barbarian_tribe_pool(T::Cavalry, R::Ranged);
    assert!(has(&archers, crate::name!("barbarian_horse_archer")));

    assert!(has(
        &game.barbarian_tribe_pool(T::Naval, R::Melee),
        crate::name!("galley")
    ));
    let recon = game.barbarian_tribe_pool(T::Melee, R::Recon);
    assert!(has(&recon, crate::name!("scout")));
    assert!(!has(&recon, crate::name!("skirmisher")), "needs Machinery");
}

#[cfg(any())]
fn a_reported_horse_camp_raises_riders_at_the_shipped_mix() {
    let mut game = Game::new_full(2, 40, 26, 4_172, 200, 0, true).with_opening_camps();
    game.set_barbarian_difficulty("deity").unwrap();
    let camp = *game.barb_camps.keys().next().unwrap();
    game.barb_naval_camps.remove(&camp);
    // Raiders stand beside their camp, so give this one room for all five.
    for neighbor in game.nbrs(camp) {
        let tile = game.map.tiles.get_mut(&neighbor).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    let neighbor = game.nbrs(camp)[0];
    game.map.tiles.get_mut(&neighbor).unwrap().resource = Some(crate::name!("horses"));
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let target = game.units[&settler].pos;
    game.found_city_for(0, target, None);
    game.barb_camp_targets.insert(camp, target);
    game.open_barbarian_raid(camp);
    game.barb_camps.insert(camp, game.turn);
    for _ in 0..20 {
        game.barbarian_phase();
        game.turn += 1;
    }
    let party: Vec<&str> = game
        .barb_raider_homes
        .iter()
        .filter(|(_, home)| **home == camp)
        .map(|(unit, _)| game.units[unit].kind.as_str())
        .collect();
    assert_eq!(party.len(), 5, "{party:?}");
    assert_eq!(
        party
            .iter()
            .filter(|kind| **kind == "barbarian_horseman")
            .count(),
        3,
        "{party:?}"
    );
    assert_eq!(
        party
            .iter()
            .filter(|kind| **kind == "barbarian_horse_archer")
            .count(),
        2,
        "{party:?}"
    );
}

#[cfg(any())]
fn a_camp_keeps_off_resources_and_features_it_cannot_stand_on() {
    let mut game = Game::new_full(2, 24, 16, 91_806, 200, 0, true);
    // Nobody to see the ground.
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    let tiles: Vec<Pos> = game.map.tiles.keys().copied().collect();
    for position in &tiles {
        let tile = game.map.tiles.get_mut(position).unwrap();
        if tile.improvement.as_deref() == Some("barbarian_camp") {
            tile.improvement = None;
        }
        tile.resource = Some(crate::name!("wheat"));
        tile.feature = None;
    }
    let camp_count = |game: &Game| game.barb_camps.len();
    game.found_barbarian_camps();
    assert_eq!(camp_count(&game), 0, "every land tile holds a resource");

    for position in &tiles {
        let tile = game.map.tiles.get_mut(position).unwrap();
        tile.resource = None;
        tile.feature = Some(crate::name!("oasis"));
    }
    game.found_barbarian_camps();
    assert_eq!(camp_count(&game), 0, "an Oasis cannot hold a camp");

    for position in &tiles {
        game.map.tiles.get_mut(position).unwrap().feature = Some(crate::name!("marsh"));
    }
    game.found_barbarian_camps();
    assert_eq!(camp_count(&game), 1, "a Marsh can");
}

#[cfg(any())]
fn great_work_pieces_track_counters_through_grants_moves_and_deals() {
    let (mut game, _cities) = game_with_capitals(91_803);
    let tally = |game: &Game, pid: usize, kind: &str| {
        let counted = game.players[pid]
            .counters
            .get(&format!("great_work:{kind}"))
            .copied()
            .unwrap_or(0);
        let pieces = game.players[pid]
            .great_work_pieces
            .iter()
            .filter(|piece| piece.kind == kind)
            .count() as i64;
        (counted, pieces)
    };

    // A named writer leaves two signed, era-stamped works.
    let homer = game.rules.great_people["homer"].clone();
    game.named_great_person_effect(0, &homer);
    assert_eq!(tally(&game, 0, "writing"), (2, 2));
    assert!(game.players[0]
        .great_work_pieces
        .iter()
        .all(|piece| piece.creator == "Homer" && piece.era == homer.era));

    // A dig raises an artifact from a past era.
    game.world_era = 3;
    game.grant_great_work(0, "artifact", 1, "antiquity");
    assert_eq!(tally(&game, 0, "artifact"), (1, 1));

    // Deals and thefts move the piece with the counter.
    let items = DealItems {
        great_works: BTreeMap::from([("writing".to_string(), 1)]),
        ..Default::default()
    };
    game.transfer_great_work_items(0, 1, &items);
    assert_eq!(tally(&game, 0, "writing"), (1, 1));
    assert_eq!(tally(&game, 1, "writing"), (1, 1));
    assert_eq!(game.players[1].great_work_pieces[0].creator, "Homer");
}

/// "A civilization has used a nuclear weapon on a city": the world may be asked to
/// answer it, if two know who fired.
#[cfg(any())]
fn a_nuclear_strike_on_a_city_may_be_answered_by_those_who_know_who_fired() {
    let (mut game, cities) = game_of(3, 91_802);
    let target = game.cities[&cities[1]].pos;
    game.world_era = 6;
    game.players[0].explored.insert(target);
    game.install_test_silo(cities[0]);
    game.players[0]
        .counters
        .insert("project_effect:thermonuclear_devices".to_string(), 1);
    game.record_contact(0, 1);
    game.at_war.insert(pair(0, 1));
    for met in [false, true] {
        let mut game = game.clone();
        if met {
            game.record_contact(0, 2);
        }
        let strike = Action::WmdStrike {
            city: cities[0],
            target,
            thermonuclear: true,
        };
        game.apply(0, &strike).unwrap();
        let asked = game.pending_emergencies.iter();
        let kinds: Vec<&str> = asked.map(|request| request.kind.as_str()).collect();
        assert_eq!(kinds, if met { vec!["nuclear"] } else { vec![] });
    }
}

#[cfg(any())]
fn wmd_strikes_launch_from_range_consume_devices_and_leave_fallout() {
    let (mut game, cities) = game_with_capitals(91_802);
    let (launch, struck) = (cities[0], cities[1]);
    let target = game.cities[&struck].pos;
    let distance = game.wdist(game.cities[&launch].pos, target);
    let spec = game.rules.wmds["thermonuclear_device"].clone();
    assert!(
        distance <= spec.icbm_strike_range,
        "fixture capitals must sit within ICBM range ({distance})"
    );
    game.players[0].explored.insert(target);
    for position in game.wdisk(target, spec.blast_radius) {
        game.players[0].explored.insert(position);
    }
    game.cities.get_mut(&struck).unwrap().pop = 6;
    game.cities.get_mut(&struck).unwrap().wall_hp = 100;
    let city_name = game.cities[&struck].name.clone();
    let defender = game.spawn_test_unit("warrior", 1, target);
    game.install_test_silo(launch);

    let strike = Action::WmdStrike {
        city: launch,
        target,
        thermonuclear: true,
    };
    // No device yet.
    assert!(game.apply(0, &strike).is_err());
    game.players[0]
        .counters
        .insert("project_effect:thermonuclear_devices".to_string(), 1);
    assert!(
        !game.legal_actions(0).contains(&strike),
        "the menu offers no strike that would start a war"
    );
    game.at_war.insert(pair(0, 1));

    // The strike is enumerated once war and a device exist.
    assert!(game.legal_actions(0).contains(&strike));

    let under_the_blast = game.player_unit_ids(1);
    game.apply(0, &strike).unwrap();
    // 48 of 59 strikes on our cities in live games left the Grievances between
    // us as they were.
    assert!(!game.players[1].grievances.contains_key(&0));
    let vaporized = under_the_blast
        .iter()
        .filter(|uid| !game.units.contains_key(uid))
        .count() as u32;
    assert!(vaporized >= 1, "ground zero is lethal");
    assert_eq!(
        game.players[0].counters["project_effect:thermonuclear_devices"],
        0
    );
    assert_eq!(game.players[0].counters["wmd_strikes"], 1);
    let city = &game.cities[&struck];
    // All six worked in the blast. The game refuses a loss that leaves nobody.
    assert_eq!(city.pop, 6);
    assert_eq!(city.wall_hp, 0, "ground zero levels the Outer Defenses");
    assert!(
        game.units
            .get(&defender)
            .is_none_or(|unit| unit.hp <= 0 || unit.hp < 100),
        "a full-health defender cannot shrug off ground zero"
    );
    for position in game.wdisk(target, spec.blast_radius) {
        assert!(
            game.map.tiles[&position].fallout_until >= game.turn + spec.fallout_duration,
            "every blast tile carries fallout"
        );
    }
    // The stockpile is spent: a second launch must be refused.
    assert!(game.apply(0, &strike).is_err());

    // A device is the loudest thing that happens in a war, and its
    // casualties die down the same path a volcano's do — both have to
    // reach the war's ledger anyway.
    let war = game
        .wars
        .get(&pair(0, 1))
        .expect("a strike is fought inside a war");
    let detonation = war
        .highlights
        .iter()
        .find(|moment| moment.kind == "nuclear_strike")
        .expect("the ledger names the detonation");
    assert_eq!((detonation.actor, detonation.subject), (0, 1));
    assert_eq!(detonation.city.as_deref(), Some(city_name.as_str()));
    assert_eq!(
        war.losses_for(1).units,
        vaporized,
        "every unit the blast killed is counted against its side"
    );

    // The engine's own account of the detonation, which is what a client
    // animates and what the notification log is written from.
    let record = game
        .chronicle
        .nuclear_strikes
        .last()
        .expect("a detonation is recorded on the game");
    assert_eq!(record.attacker, 0);
    assert_eq!(record.target, target);
    assert!(record.thermonuclear);
    assert_eq!(record.platform, "missile_silo");
    assert_eq!(record.launched_from, game.cities[&launch].pos);
    assert_eq!(record.blast_radius, spec.blast_radius);
    assert_eq!(record.units_destroyed, vaporized);
    assert_eq!(record.cities, vec![city_name.clone()]);
    assert!(record.victims.contains(&1), "the struck civ is a victim");

    // Both sides hear about it, and both entries are pinned: a log running
    // at speed must not scroll a mushroom cloud past unread.
    let launcher_entry = game
        .events_for(0)
        .into_iter()
        .rev()
        .find(|event| event.text.contains("thermonuclear device"))
        .expect("the launcher's log names the detonation");
    assert!(launcher_entry.important);
    assert!(
        launcher_entry.text.contains(&city_name),
        "the entry names what it hit: {}",
        launcher_entry.text
    );
    let victim_entry = game
        .events_for(1)
        .into_iter()
        .rev()
        .find(|event| event.text.contains("thermonuclear device"))
        .expect("the victim's log names the detonation");
    assert!(victim_entry.important);
    assert_eq!(victim_entry.pos, Some(target));
}

/// `Base/Assets/UI/WorldInput.lua:2143`: a strike that would change who is at war is
/// confirmed as a surprise war, and what the confirmation runs is the strike.
#[cfg(any())]
fn a_strike_on_a_civilization_at_peace_declares_the_surprise_war_by_its_launch() {
    let (mut game, cities) = game_with_capitals(91_802);
    let (launch, struck) = (cities[0], cities[1]);
    let target = game.cities[&struck].pos;
    let blast = game.wdisk(target, 2);
    game.players[0].explored.extend(blast);
    game.install_test_silo(launch);
    let devices = "project_effect:thermonuclear_devices";
    game.players[0].counters.insert(devices.to_string(), 1);
    let strike = Action::WmdStrike {
        city: launch,
        target,
        thermonuclear: true,
    };
    game.record_contact(0, 1);

    // Where no surprise war could be declared the strike is refused, and nothing is spent.
    let mut canada = game.clone();
    canada.players[0].civ = "Canada".to_string();
    let mut treaty = game.clone();
    treaty.peace_treaties.insert(pair(0, 1), treaty.turn + 5);
    for (mut game, why) in [(canada, "no surprise war"), (treaty, "a peace treaty")] {
        let said = game.apply(0, &strike).unwrap_err();
        assert!(said.contains("at peace with: "), "{said}");
        assert!(said.contains(why), "{said}");
        assert_eq!(game.players[0].counters[devices], 1);
        assert!(!game.is_at_war(0, 1));
    }

    // It leaves the world as declaring that war and then striking does.
    let mut declared = game.clone();
    declared
        .apply(0, &Action::DeclareWar { player: 1 })
        .unwrap();
    // Their guns fire at it, though there was peace when it was launched.
    let mut guarded = game.clone();
    let sam = guarded.spawn_unit("mobile_sam", 1, target);
    let strength = crate::rules::Rules::edit(&mut guarded.rules);
    let gun = strength.units.get_mut("mobile_sam").unwrap();
    gun.anti_air_strength = 500.0;
    for game in [&mut game, &mut declared, &mut guarded] {
        game.apply(0, &strike).unwrap();
        assert!(game.is_at_war(0, 1), "the launch is the declaration");
        let war = &game.wars[&pair(0, 1)];
        assert_eq!(war.declared_between(0, 1), Some("surprise_war"));
        assert_eq!(game.players[0].counters[devices], 0);
    }
    assert_eq!(game.cities[&struck].hp, 0);
    let struck_in_it = |moment: &WarHighlight| moment.kind == "nuclear_strike";
    assert!((game.wars[&pair(0, 1)].highlights.iter()).any(struck_in_it));
    for (one, other) in [(0, 1), (1, 0)] {
        let [ours, theirs] = [&game, &declared].map(|game| &game.players[one]);
        let weary = |player: &Player| player.war_weariness_by_enemy.get(&other).copied();
        assert_eq!(weary(ours), weary(theirs));
        assert_eq!(ours.grievances.get(&other), theirs.grievances.get(&other));
    }
    let tired = |game: &Game| game.players[0].war_weariness_by_enemy[&1];
    assert!(tired(&game) > 0.0, "a launch tires whoever ordered it");

    assert!(guarded.units.contains_key(&sam));
    assert!(guarded.cities[&struck].hp > 0, "shot down");
    assert_eq!(tired(&guarded), tired(&game));
}

/// An SSBN is the reason a device has a range at all rather than a launch
/// site: the boat carries the range to the target.
/// Shipped Civilopedia (`NUKES_2`): "units occupying the affected tiles are
/// destroyed", over the whole radius; `GDR_WMD_RESISTANCE`: `Blast` 50,
/// `Fallout` 100. The City Center is ruined, as 80 of ours were in live games.
#[cfg(any())]
fn a_blast_kills_its_whole_radius_but_the_robot_and_empties_the_city() {
    let (mut game, cities) = game_with_capitals(91_802);
    let (launch, struck) = (cities[0], cities[1]);
    let target = game.cities[&struck].pos;
    for position in game.wdisk(target, 2) {
        game.players[0].explored.insert(position);
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    let edge: Vec<_> = game
        .wdisk(target, 2)
        .into_iter()
        .filter(|position| game.wdist(*position, target) == 2)
        .collect();
    let tank = game.spawn_test_unit("modern_armor", 1, edge[0]);
    let robot = game.spawn_test_unit("giant_death_robot", 1, edge[1]);
    game.cities.get_mut(&struck).unwrap().wall_hp = 100;
    game.install_test_silo(launch);
    game.players[0]
        .counters
        .insert("project_effect:thermonuclear_devices".to_string(), 1);
    game.at_war.insert(pair(0, 1));
    game.apply(
        0,
        &Action::WmdStrike {
            city: launch,
            target,
            thermonuclear: true,
        },
    )
    .unwrap();
    assert!(
        !game.units.contains_key(&tank),
        "the outer ring destroys a full-health unit too"
    );
    assert_eq!(game.units[&robot].hp, 50, "the robot takes half the blast");
    let robot_unit = game.units[&robot].clone();
    assert_eq!(game.fallout_damage(&robot_unit), 0);
    let warrior = game.spawn_test_unit("warrior", 0, edge[2]);
    assert_eq!(
        game.fallout_damage(&game.units[&warrior]),
        Game::FALLOUT_UNIT_DAMAGE
    );
    assert_eq!(
        (game.cities[&struck].hp, game.cities[&struck].wall_hp),
        (0, 0),
        "whoever walks in next takes it"
    );
    // Seat 1's own turn processing would heal it, and does not here.
    for _ in 0..4 {
        let seat = game.current;
        let _ = game.apply(seat, &Action::EndTurn);
    }
    assert!(game.cities[&struck].center_pillaged);
    assert_eq!(game.cities[&struck].hp, 0, "a ruined city heals nothing");
}

#[cfg(any())]
fn a_nuclear_submarine_carries_a_device_past_its_launch_city_reach() {
    let (mut game, cities) = game_with_capitals(91_803);
    let launch = cities[0];
    let home = game.cities[&launch].pos;
    let spec = game.rules.wmds["nuclear_device"].clone();
    game.players[0]
        .counters
        .insert("project_effect:nuclear_devices".to_string(), 2);

    // An empty tile beyond every land platform's reach. Nothing lives there,
    // so this isolates range from every other rule the order checks.
    let distant = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| game.wdist(*position, home) > spec.icbm_strike_range)
        .expect("a 24x16 map has a tile out of ICBM range");
    game.players[0].explored.insert(distant);
    let strike = Action::WmdStrike {
        city: launch,
        target: distant,
        thermonuclear: false,
    };
    assert_eq!(
        game.apply(0, &strike),
        Err("target out of ICBM range".to_string()),
        "no land platform reaches that far"
    );

    // A boat within range makes the same order legal, and the record says
    // what carried it.
    let boat = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| {
            *position != distant && game.wdist(*position, distant) <= spec.icbm_strike_range
        })
        .expect("some other tile is within range of the target");
    let submarine = game.spawn_test_unit("nuclear_submarine", 0, boat);
    assert!(game.apply(0, &strike).is_ok());
    let record = game
        .chronicle
        .nuclear_strikes
        .last()
        .expect("the strike is recorded");
    assert_eq!(record.platform, "nuclear_submarine");
    assert_eq!(record.launched_from, boat);
    // The stockpile, not the boat, is what a launch spends.
    assert_eq!(
        game.players[0].counters["project_effect:nuclear_devices"],
        1
    );
    assert!(
        game.units.contains_key(&submarine),
        "the boat survives its own launch"
    );

    // Sinking it takes the reach away again.
    game.remove_unit(submarine);
    assert_eq!(
        game.apply(0, &strike),
        Err("target out of ICBM range".to_string()),
        "the range left with the boat"
    );
}

/// Launches are silos and carriers. A city center was never one: the shipped
/// game's only city launch is aimed from a silo's plot.
#[cfg(any())]
fn a_city_center_is_not_a_launch_site() {
    let (mut game, cities) = game_with_capitals(91_802);
    let (launch, struck) = (cities[0], cities[1]);
    let target = game.cities[&struck].pos;
    game.at_war.insert(pair(0, 1));
    game.players[0]
        .counters
        .insert("project_effect:thermonuclear_devices".to_string(), 1);
    for position in game.wdisk(target, 2) {
        game.players[0].explored.insert(position);
    }
    let strike = Action::WmdStrike {
        city: launch,
        target,
        thermonuclear: true,
    };
    assert!(!game.legal_actions(0).contains(&strike));
    assert_eq!(
        game.apply(0, &strike),
        Err("target out of ICBM range".to_string())
    );

    game.install_test_silo(launch);
    assert!(game.legal_actions(0).contains(&strike));
    assert!(game.apply(0, &strike).is_ok());
    assert_eq!(game.chronicle.nuclear_strikes[0].platform, "missile_silo");
}

/// A bomber drops the device, so it reaches as far as it can fly rather than
/// the silo's 12 or 15, and the launch costs it the turn's attack.
#[cfg(any())]
fn bombers_and_jet_bombers_deliver_a_device_as_far_as_they_fly() {
    for (kind, reach) in [("bomber", 10), ("jet_bomber", 15)] {
        let (mut game, cities) = game_with_capitals(91_803);
        let launch = cities[0];
        // Open ground: nothing in the blast, so range is the only question.
        let quiet = |game: &Game, position: Pos| {
            game.wdisk(position, 1).into_iter().all(|tile| {
                game.unit_ids_at(tile).is_empty()
                    && game.city_at(tile).is_none()
                    && game.defending_district_at(tile).is_none()
            })
        };
        let (target, base, too_far) = game
            .map
            .tiles
            .keys()
            .copied()
            .filter(|target| quiet(&game, *target))
            .find_map(|target| {
                let at = |distance: i32| {
                    game.map
                        .tiles
                        .keys()
                        .copied()
                        .find(|tile| game.wdist(*tile, target) == distance)
                };
                Some((target, at(reach)?, at(reach + 1)?))
            })
            .expect("a 24x16 map has tiles at both distances");
        game.players[0].explored.insert(target);
        game.players[0]
            .counters
            .insert("project_effect:nuclear_devices".to_string(), 2);
        let strike = Action::WmdStrike {
            city: launch,
            target,
            thermonuclear: false,
        };

        let short = game.spawn_test_unit(kind, 0, too_far);
        assert_eq!(
            game.apply(0, &strike),
            Err("target out of ICBM range".to_string()),
            "{kind} one tile beyond its own range"
        );
        game.remove_unit(short);

        let carrier = game.spawn_test_unit(kind, 0, base);
        assert!(game.apply(0, &strike).is_ok(), "{kind} at its own range");
        let record = game
            .chronicle
            .nuclear_strikes
            .last()
            .expect("the strike is recorded");
        assert_eq!(record.platform, kind);
        assert_eq!(record.launched_from, base);
        assert_eq!(
            game.players[0].counters["project_effect:nuclear_devices"],
            1
        );
        assert_eq!(
            game.units[&carrier].attacks_left, 0,
            "{kind} spent its attack"
        );

        // One attack, one device, even with another in the stockpile.
        assert_eq!(
            game.apply(0, &strike),
            Err("target out of ICBM range".to_string()),
            "{kind} has no attack left"
        );
    }
}

/// The AI's only path to a launch is `legal_actions`, so a carrier has to be
/// offered there. Being merely legal through `apply` would leave it idle.
#[cfg(any())]
fn a_bomber_in_range_puts_the_strike_on_the_menu() {
    let (mut game, cities) = game_with_capitals(91_802);
    let (launch, struck) = (cities[0], cities[1]);
    let target = game.cities[&struck].pos;
    game.at_war.insert(pair(0, 1));
    game.players[0].explored.insert(target);
    game.players[0]
        .counters
        .insert("project_effect:nuclear_devices".to_string(), 1);
    let strike = Action::WmdStrike {
        city: launch,
        target,
        thermonuclear: false,
    };
    assert!(!game.legal_actions(0).contains(&strike));
    let base = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|tile| game.wdist(*tile, target) == 5)
        .expect("a tile five away");
    game.spawn_test_unit("bomber", 0, base);
    assert!(game.legal_actions(0).contains(&strike));
}

/// A reloaded game has to remember the war it is in the middle of. The
/// ledger is a new field on a long-lived save format, so the round trip is
/// the thing that proves the `serde` plumbing on all four sides — struct,
/// save struct, and both conversions — is actually wired up.
#[cfg(any())]
fn the_strike_ledger_survives_a_save_round_trip() {
    let (mut game, cities) = game_with_capitals(91_807);
    let (launch, struck) = (cities[0], cities[1]);
    let target = game.cities[&struck].pos;
    let spec = game.rules.wmds["thermonuclear_device"].clone();
    let distance = game.wdist(game.cities[&launch].pos, target);
    assert!(
        distance <= spec.icbm_strike_range,
        "fixture capitals must sit within ICBM range ({distance})"
    );
    game.at_war.insert(pair(0, 1));
    game.install_test_silo(launch);
    game.players[0]
        .counters
        .insert("project_effect:thermonuclear_devices".to_string(), 1);
    for position in game.wdisk(target, spec.blast_radius) {
        game.players[0].explored.insert(position);
    }
    game.apply(
        0,
        &Action::WmdStrike {
            city: launch,
            target,
            thermonuclear: true,
        },
    )
    .unwrap();
    assert_eq!(game.chronicle.nuclear_strikes.len(), 1);

    let encoded = serde_json::to_value(&game).unwrap();
    let restored: Game = serde_json::from_value(encoded).unwrap();
    assert_eq!(
        restored.chronicle.nuclear_strikes,
        game.chronicle.nuclear_strikes
    );

    // And a save written before the ledger existed loads as an empty one
    // rather than refusing to open.
    let mut older = serde_json::to_value(&game).unwrap();
    older
        .as_object_mut()
        .unwrap()
        .remove("nuclear_strikes")
        .expect("the field is written");
    let old_save: Game = serde_json::from_value(older).unwrap();
    assert!(old_save.chronicle.nuclear_strikes.is_empty());
}

/// An empty plains board with an interior tile to walk from, so a route
/// test controls every step cost and nothing ambushes the walker.
fn flat_walking_game(seed: u64) -> (Game, Pos) {
    let mut game = Game::new_full(2, 20, 14, seed, 40, 0, false);
    let ids: Vec<u32> = game.units.keys().copied().collect();
    for id in ids {
        game.remove_unit(id);
    }
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.owner_city = None;
        tile.hills = false;
        tile.road = 0;
    }
    let center = *game
        .map
        .tiles
        .keys()
        .find(|p| game.wdisk(**p, 2).len() == 19)
        .expect("controlled map has an interior tile");
    game.current = 0;
    (game, center)
}

/// The ledger's whole reason to exist: a spectator frame is one seat's
/// entire turn, so the board diff alone cannot say which tiles carried a
/// unit to where it ended up. The recorded route must be the engine's own
/// executed path, tile by tile.
#[cfg(any())]
fn a_move_records_its_exact_walked_route() {
    let (mut game, start) = flat_walking_game(52_001);
    let soldier = game.spawn_unit("warrior", 0, start);
    let destination = *game
        .wdisk(start, 2)
        .iter()
        .find(|position| game.wdist(start, **position) == 2)
        .expect("an interior tile has a neighbor two steps out");
    let mut expected = vec![start];
    expected.extend(game.path_to(soldier, destination).expect("plains walk"));
    game.apply(
        0,
        &Action::MoveTo {
            unit: soldier,
            to: destination,
        },
    )
    .unwrap();
    let trail = game
        .chronicle
        .unit_move_trails
        .last()
        .expect("the walk is recorded");
    assert_eq!(trail.unit, soldier);
    assert_eq!(trail.owner, 0);
    assert_eq!(trail.turn, game.turn);
    assert_eq!(trail.path, expected);
    assert_eq!(*trail.path.last().unwrap(), game.units[&soldier].pos);
    for hop in trail.path.windows(2) {
        assert_eq!(game.wdist(hop[0], hop[1]), 1, "a route only walks");
    }
}

/// One unit's steps within one turn read back as a single route, and the
/// turn boundary starts a fresh one — that boundary is what lets a client
/// age tails out N turns after they were walked.
#[cfg(any())]
fn steps_chain_within_a_turn_and_break_at_the_boundary() {
    let (mut game, start) = flat_walking_game(52_002);
    let soldier = game.spawn_unit("warrior", 0, start);
    let first = game.nbrs(start)[0];
    let second = *game
        .nbrs(first)
        .iter()
        .find(|position| game.wdist(start, **position) == 2)
        .expect("a neighbor's neighbor lies two steps from home");
    game.apply(
        0,
        &Action::Move {
            unit: soldier,
            to: first,
        },
    )
    .unwrap();
    game.units.get_mut(&soldier).unwrap().moves_left = 2.0;
    game.apply(
        0,
        &Action::Move {
            unit: soldier,
            to: second,
        },
    )
    .unwrap();
    assert_eq!(
        game.chronicle.unit_move_trails.len(),
        1,
        "same turn, same route"
    );
    assert_eq!(
        game.chronicle.unit_move_trails[0].path,
        vec![start, first, second]
    );

    game.turn += 1;
    game.units.get_mut(&soldier).unwrap().moves_left = 2.0;
    game.apply(
        0,
        &Action::Move {
            unit: soldier,
            to: first,
        },
    )
    .unwrap();
    assert_eq!(
        game.chronicle.unit_move_trails.len(),
        2,
        "a new turn walks fresh"
    );
    assert_eq!(game.chronicle.unit_move_trails[1].path, vec![second, first]);
    assert_eq!(game.chronicle.unit_move_trails[1].turn, game.turn);
}

/// A reloaded game keeps the tails a client was drawing, and a save
/// written before the ledger existed loads as an empty one rather than
/// refusing to open — the same four-sided `serde` proof the strike ledger
/// needed.
#[cfg(any())]
fn the_trail_ledger_survives_a_save_round_trip() {
    let (mut game, start) = flat_walking_game(52_003);
    let soldier = game.spawn_unit("warrior", 0, start);
    game.apply(
        0,
        &Action::Move {
            unit: soldier,
            to: game.nbrs(start)[0],
        },
    )
    .unwrap();
    assert_eq!(game.chronicle.unit_move_trails.len(), 1);

    let encoded = serde_json::to_value(&game).unwrap();
    let restored: Game = serde_json::from_value(encoded).unwrap();
    assert_eq!(
        restored.chronicle.unit_move_trails,
        game.chronicle.unit_move_trails
    );

    let mut older = serde_json::to_value(&game).unwrap();
    older
        .as_object_mut()
        .unwrap()
        .remove("unit_move_trails")
        .expect("the field is written");
    let old_save: Game = serde_json::from_value(older).unwrap();
    assert!(old_save.chronicle.unit_move_trails.is_empty());
}

/// The ledger is a tail, not a chronicle: however long a game runs, the
/// oldest walks fall off rather than the save growing forever.
#[cfg(any())]
fn the_trail_ledger_stays_bounded() {
    let (mut game, start) = flat_walking_game(52_004);
    let step = game.nbrs(start)[0];
    for walker in 0..600u32 {
        game.record_move_step(0, 900_000 + walker, start, step);
    }
    assert_eq!(game.chronicle.unit_move_trails.len(), 512);
    assert_eq!(
        game.chronicle.unit_move_trails.first().unwrap().unit,
        900_088,
        "the oldest walks are the ones that fell off"
    );
}

/// Teleport-style relocations are not walks: a route that "walked" an
/// airlift would draw a march across the whole map.
#[cfg(any())]
fn a_long_jump_never_chains_into_a_walked_route() {
    let (mut game, start) = flat_walking_game(52_005);
    let far = *game
        .wdisk(start, 2)
        .iter()
        .find(|position| game.wdist(start, **position) == 2)
        .expect("an interior tile has a neighbor two steps out");
    game.record_move_step(0, 900_000, start, far);
    assert!(game.chronicle.unit_move_trails.is_empty());
}

/// Fallout that only cost yields would make a crater the safest ground on
/// the map: nothing contests it, and a wounded army could sit in it and
/// heal.
#[cfg(any())]
fn fallout_wounds_what_stands_in_it_and_stops_it_healing() {
    let (mut game, cities) = game_with_capitals(91_805);
    let position = game.cities[&cities[0]].owned_tiles[1];
    let soldier = game.spawn_test_unit("warrior", 0, position);
    game.units.get_mut(&soldier).unwrap().hp = 60;

    // Clean ground: the same unit on the same tile heals.
    assert!(
        game.unit_heal_rate(soldier) > 0,
        "a wounded unit heals on its own land"
    );

    game.map.tiles.get_mut(&position).unwrap().fallout_until = game.turn + 5;
    assert!(game.fallout_at(position));
    assert_eq!(
        game.unit_heal_rate(soldier),
        0,
        "nothing recovers in fallout"
    );

    game.irradiate_units(0);
    assert_eq!(
        game.units[&soldier].hp,
        60 - Game::FALLOUT_UNIT_DAMAGE,
        "holding irradiated ground costs health every turn"
    );

    // It kills, and the death is logged where the player will see it.
    game.units.get_mut(&soldier).unwrap().hp = Game::FALLOUT_UNIT_DAMAGE;
    game.irradiate_units(0);
    assert!(!game.units.contains_key(&soldier), "fallout finishes it");
    let obituary = game
        .events_for(0)
        .into_iter()
        .rev()
        .find(|event| event.text.contains("nuclear fallout"))
        .expect("a unit lost to fallout is logged");
    assert!(obituary.important);
    assert_eq!(obituary.pos, Some(position));

    // Once it decays, the ground is ordinary again.
    let survivor = game.spawn_test_unit("warrior", 0, position);
    game.units.get_mut(&survivor).unwrap().hp = 60;
    game.turn = game.map.tiles[&position].fallout_until;
    assert!(!game.fallout_at(position));
    assert!(game.unit_heal_rate(survivor) > 0);
    game.irradiate_units(0);
    assert_eq!(game.units[&survivor].hp, 60, "decayed fallout is harmless");
}

fn place_district(game: &mut Game, city: u32, district: &str) -> Pos {
    let center = game.cities[&city].pos;
    let position = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| {
            *position != center
                && game.map.tiles[position].district.is_none()
                && game.map.tiles[position].wonder.is_none()
        })
        .unwrap();
    let tile = game.map.tiles.get_mut(&position).unwrap();
    tile.district = Some(Name::new(district));
    tile.improvement = None;
    tile.pillaged = false;
    game.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(Name::new(district), position);
    position
}

#[cfg(any())]
fn every_district_pays_the_route_yields_its_shipped_row_names() {
    // District_TradeRouteYields, all 44 rows. The City Center's own row is
    // the base every route starts from; each further district adds its own.
    // Unique districts carry their own rows in the table and every one of
    // them repeats its parent's numbers, so testing the families covers
    // them once district_family has resolved the replacement.
    let (game, cities) = game_with_capitals(24_907);
    let dest = cities[1];
    let base_domestic = game.route_yields(dest, true);
    let base_international = game.route_yields(dest, false);
    assert_eq!((base_domestic.food, base_domestic.production), (1.0, 1.0));
    assert_eq!(base_international.gold, 3.0);

    // (district, domestic food/production, international by yield)
    let rows: &[(&str, f64, f64, f64, f64, f64, f64)] = &[
        // district        dom food  dom prod  intl gold  sci  faith  culture
        ("campus", 1.0, 0.0, 0.0, 1.0, 0.0, 0.0),
        ("holy_site", 1.0, 0.0, 0.0, 0.0, 1.0, 0.0),
        ("theater_square", 1.0, 0.0, 0.0, 0.0, 0.0, 1.0),
        ("commercial_hub", 0.0, 1.0, 3.0, 0.0, 0.0, 0.0),
        ("harbor", 0.0, 1.0, 3.0, 0.0, 0.0, 0.0),
        ("government_plaza", 1.0, 1.0, 2.0, 0.0, 0.0, 0.0),
        ("diplomatic_quarter", 1.0, 1.0, 0.0, 0.0, 0.0, 1.0),
    ];
    for &(district, food, production, gold, science, faith, culture) in rows {
        let mut probe = game.clone();
        place_district(&mut probe, dest, district);
        let domestic = probe.route_yields(dest, true);
        assert_eq!(
            domestic.food - base_domestic.food,
            food,
            "{district} domestic Food"
        );
        assert_eq!(
            domestic.production - base_domestic.production,
            production,
            "{district} domestic Production"
        );
        let abroad = probe.route_yields(dest, false);
        assert_eq!(
            abroad.gold - base_international.gold,
            gold,
            "{district} Gold"
        );
        assert_eq!(abroad.science, science, "{district} Science");
        assert_eq!(abroad.faith, faith, "{district} Faith");
        assert_eq!(abroad.culture, culture, "{district} Culture");
    }

    // A pillaged destination district still pays its row (Rome's pillaged
    // Holy Site and Campus kept paying Cumae's route, run
    // civvis-20260816T200454Z t81-95): the row is for the district's
    // existence, not its working state.
    {
        let mut probe = game.clone();
        let campus = place_district(&mut probe, dest, "campus");
        let paid = probe.route_yields(dest, true);
        probe.map.tiles.get_mut(&campus).unwrap().pillaged = true;
        assert_eq!(
            probe.route_yields(dest, true),
            paid,
            "a pillaged Campus still pays"
        );
        assert_eq!(probe.route_yields(dest, false).science, 1.0);
    }

    // These districts pay the same yield on both kinds of route.
    for (district, food, production) in [
        ("encampment", 0.0, 1.0),
        ("industrial_zone", 0.0, 1.0),
        ("entertainment_complex", 1.0, 0.0),
        ("water_park", 1.0, 0.0),
    ] {
        let mut probe = game.clone();
        place_district(&mut probe, dest, district);
        for domestic in [true, false] {
            let base = if domestic {
                &base_domestic
            } else {
                &base_international
            };
            let got = probe.route_yields(dest, domestic);
            assert_eq!(
                got.food - base.food,
                food,
                "{district} Food domestic={domestic}"
            );
            assert_eq!(
                got.production - base.production,
                production,
                "{district} Production domestic={domestic}"
            );
        }
    }

    // A unique district is worth exactly what it replaces.
    for (unique, parent) in [
        ("acropolis", "theater_square"),
        ("cothon", "harbor"),
        ("suguba", "commercial_hub"),
        ("observatory", "campus"),
        ("lavra", "holy_site"),
        ("hansa", "industrial_zone"),
        ("ikanda", "encampment"),
        ("hippodrome", "entertainment_complex"),
        ("copacabana", "water_park"),
        ("street_carnival", "entertainment_complex"),
        ("seowon", "campus"),
        ("royal_navy_dockyard", "harbor"),
        ("oppidum", "industrial_zone"),
        ("thanh", "encampment"),
    ] {
        let (mut a, mut b) = (game.clone(), game.clone());
        place_district(&mut a, dest, unique);
        place_district(&mut b, dest, parent);
        for domestic in [true, false] {
            assert_eq!(
                a.route_yields(dest, domestic),
                b.route_yields(dest, domestic),
                "{unique} should pay what {parent} pays"
            );
        }
    }
}

fn establish_religion(game: &mut Game, city: u32, beliefs: &[&str]) -> String {
    let religion = "Test Faith".to_string();
    game.players[0].religion = Some(religion.clone());
    game.players[0].religion_beliefs = beliefs
        .iter()
        .map(|belief| crate::name::Name::new(belief))
        .collect();
    game.cities
        .get_mut(&city)
        .unwrap()
        .pressure
        .insert(religion.clone(), 1_000.0);
    religion
}

#[cfg(any())]
fn the_pantheon_charges_exactly_what_it_asked_for() {
    // ⚠⚠ #1044 made the CHECK speed-aware and left the SPEND a bare 25.0, so on
    // every speed but Standard the engine demanded one price and took another —
    // Online asked 12.5 and took 25, dropping a founder at 13 faith to -12. That
    // is worse than both being wrong together, because the check licenses a
    // purchase the charge then cannot honour.
    let (mut game, _) = game_with_capitals(91_762);
    game.game_speed = crate::setup::GameSpeed::Online;
    game.players[0].pantheon = None;
    game.players[0].faith = 13.0;
    let belief = *game.rules.beliefs.pantheon.keys().next().unwrap();
    assert!(game.do_choose_pantheon(0, &belief).is_ok());
    assert_eq!(
        game.players[0].faith, 1.0,
        "13 faith minus Online's price of 12; a bare 25.0 would leave -12"
    );

    // Standard still pays 25, so the default speed is untouched.
    let (mut standard, _) = game_with_capitals(91_762);
    standard.game_speed = crate::setup::GameSpeed::Standard;
    standard.players[0].pantheon = None;
    standard.players[0].faith = 30.0;
    let belief = *standard.rules.beliefs.pantheon.keys().next().unwrap();
    assert!(standard.do_choose_pantheon(0, &belief).is_ok());
    assert_eq!(standard.players[0].faith, 5.0);
}

#[cfg(any())]
fn every_pantheon_price_reads_the_same_helper() {
    // ⚠⚠⚠ ONE TABLE, ONE FORMATTER. This rule had THREE spellings — the
    // legality gate and the affordability check in the game, and the AI's own
    // decision gate — and #1044 fixed one of them. The two that were
    // missed are exactly the ones that decide and charge, so the fix looked
    // merged and changed nothing live: on `civvis-20260803T231038Z` the AI was
    // still waiting for 25 while Civilization VI charged ~12 and its own
    // fallback picked the pantheon by database order.
    //
    // Asserted on the SOURCE, because a behavioural test can pass while a fourth
    // spelling is added somewhere it does not reach.
    //
    // Discovered, never listed. This scan used to name `game.rs` and `ai.rs`,
    // and the code it guards left both as they were split into modules: the
    // legality gate is in `game/actions/legal.rs`, the charge in
    // `game/religion.rs`, the AI's gates in `ai/empire_turn.rs` and
    // `ai/advanced/policies.rs`. A scan for the ABSENCE of something cannot
    // fail when its target moves away, so it passed while watching none of
    // them. Now a new module joins this check by existing, and the floor below
    // fails it if the walk ever stops seeing pantheon code.
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("a readable source directory") {
            let path = entry.expect("a readable directory entry").path();
            if path.is_dir() {
                // A `tests` directory holds fixtures, not rules.
                if path.file_name().is_none_or(|name| name != "tests") {
                    walk(&path, out);
                }
            } else if path.extension().is_some_and(|end| end == "rs") {
                let test_file = path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .is_some_and(|stem| stem == "tests" || stem.ends_with("_tests"));
                if !test_file {
                    out.push(path);
                }
            }
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    walk(&root, &mut files);
    files.sort();
    let mut pantheon_lines = 0;
    for file in &files {
        let source = std::fs::read_to_string(file).expect("a readable source file");
        let path = file.strip_prefix(&root).unwrap_or(file).display();
        for (n, line) in source.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            if !code.contains("pantheon") && !code.contains("Pantheon") {
                continue;
            }
            pantheon_lines += 1;
            // ⚠ An assertion ABOUT the price is not a second spelling OF it —
            // `assert_eq!(pantheon_faith_cost(), 25.0)` is exactly the check
            // that pins Standard, and flagging it would make this scan
            // unsatisfiable. Skip assertions and the constant's own definition.
            if code.contains("assert") || code.contains("PANTHEON_FAITH_STANDARD") {
                continue;
            }
            assert!(
                !code.contains("25.0"),
                "{path}:{} spells the pantheon price as a literal; use                      `pantheon_faith_cost()`: {code}",
                n + 1
            );
        }
    }
    assert!(
        pantheon_lines > 100,
        "the scan saw only {pantheon_lines} lines of pantheon code in {} files; it has \
         stopped seeing what it guards",
        files.len()
    );
}

#[cfg(any())]
fn the_pantheon_price_follows_the_game_speed_like_every_other_cost() {
    // ⚠⚠⚠ This was a bare `25.0` in the legality gate AND in `do_choose_pantheon`,
    // while techs, civics and growth beside it all scaled. It cost CIVVIS the
    // decision outright in live games.
    //
    // Measured on live run `civvis-20260803T191900Z` (Online, Rome/Trajan):
    // Civilization VI raised `ENDTURN_BLOCKING_PANTHEON` on turn 19 at FAITH 11,
    // and faith went 11 -> 0 when it was taken. CIVVIS wanted 25, so
    // `ChoosePantheon` never became legal, `civvis_orders` emitted nothing on a
    // replay of turns 18/19/20, and the mod answered instead by walking
    // `GameInfo.Beliefs()` and taking the first untaken row — the empire's one
    // permanent pantheon chosen by database order, in every live game.
    let (mut game, _) = game_with_capitals(91_762);

    game.game_speed = crate::setup::GameSpeed::Standard;
    assert_eq!(game.pantheon_faith_cost(), 25.0, "Standard must not move");

    game.game_speed = crate::setup::GameSpeed::Online;
    assert_eq!(
        game.pantheon_faith_cost(),
        12.0,
        "Online pays half, in whole Faith: the host offers the pantheon at 12"
    );

    // The gate and the action must agree, or one of them is decorative.
    game.players[0].pantheon = None;
    game.players[0].faith = 12.0;
    let belief = *game.rules.beliefs.pantheon.keys().next().unwrap();
    assert!(
        game.legal_actions(0)
            .iter()
            .any(|action| matches!(action, Action::ChoosePantheon { .. })),
        "12 faith on Online is the real price and must offer the action"
    );
    assert!(game.do_choose_pantheon(0, &belief).is_ok());

    // ⚠ And the same faith on Standard must still be refused, or this is not a
    // scaling fix, it is a discount applied everywhere.
    let (mut standard, _) = game_with_capitals(91_762);
    standard.game_speed = crate::setup::GameSpeed::Standard;
    standard.players[0].pantheon = None;
    standard.players[0].faith = 13.0;
    assert!(
        standard
            .legal_actions(0)
            .iter()
            .all(|action| !matches!(action, Action::ChoosePantheon { .. })),
        "13 faith is below Standard's 25 and must not offer it"
    );
}

/// The five pantheons added on 2026-08-18 pay what the install says they pay.
///
/// ⚠ Read from the Gathering Storm **install** (`Expansion*/Data/*.xml`), not
/// the compiled cache. Two of these five are cases where the expansion deletes
/// the base game's row and grants something else — Goddess of Festivals pays
/// Culture where the base game paid Food, and God of Craftsmen pays on any
/// improved Strategic resource where the base game paid only on a Mine. The
/// cache on a machine that last ran the base game states the opposite of both,
/// which is how #2049 shipped four Vanilla belief values as Gathering Storm.
#[cfg(any())]
fn the_added_pantheons_pay_per_improved_tile_at_the_shipped_amounts() {
    let improved = |game: &mut Game, city: u32, improvement: &str, resource: Option<&str>| {
        // The first owned tile that is not the city centre, given an
        // improvement and optionally the resource the pantheon asks for.
        let position = *game.cities[&city]
            .owned_tiles
            .iter()
            .find(|position| **position != game.cities[&city].pos)
            .expect("a capital owns more than its centre");
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.improvement = Some(crate::name::Name::new(improvement));
        tile.pillaged = false;
        tile.resource = resource.map(crate::name::Name::new);
        // A pantheon's improvement bonus is a plot yield: paid only while a
        // citizen works the plot, so keep one on it.
        game.players[0]
            .citizen_locks
            .entry(city)
            .or_default()
            .insert(position);
        position
    };

    // (belief, improvement, resource on the tile, yield read, amount paid).
    // The seed is the index, so each case gets its own map.
    type Case = (
        &'static str,
        &'static str,
        Option<&'static str>,
        &'static str,
        f64,
    );
    let cases: [Case; 9] = [
        ("goddess_of_the_hunt", "camp", None, "food", 1.0),
        ("goddess_of_the_hunt", "camp", None, "production", 1.0),
        ("stone_circles", "quarry", None, "faith", 2.0),
        ("goddess_of_festivals", "plantation", None, "culture", 1.0),
        // Religious Idols asks for a Mine over a Bonus or Luxury resource.
        ("religious_idols", "mine", Some("iron"), "faith", 0.0),
        ("religious_idols", "mine", Some("copper"), "faith", 2.0),
        // God of Craftsmen asks only that a Strategic resource be worked.
        ("god_of_craftsmen", "mine", Some("iron"), "production", 1.0),
        ("god_of_craftsmen", "mine", Some("iron"), "faith", 1.0),
        ("god_of_craftsmen", "mine", Some("copper"), "faith", 0.0),
    ];
    for (index, (belief, improvement, resource, read, amount)) in cases.into_iter().enumerate() {
        let seed = 91_770_u64 + index as u64;

        let (mut game, cities) = game_with_capitals(seed);
        let city = cities[0];
        improved(&mut game, city, improvement, resource);
        // A plot yield reads the owner's knowledge: Iron pays once Bronze
        // Working shows it.
        game.players[0].techs.insert(crate::name!("bronze_working"));
        let read_yield = |game: &Game| {
            let ys = game.city_yields(city);
            match read {
                "food" => ys.food,
                "production" => ys.production,
                "faith" => ys.faith,
                _ => ys.culture,
            }
        };
        let bare = read_yield(&game);
        game.players[0].pantheon = Some(belief.to_string());
        // `city_yields` memoizes per read-only scope; these reads are separate
        // scopes, so nothing is cached across the pantheon being adopted.
        let paid = read_yield(&game) - bare;
        assert_eq!(
            paid, amount,
            "{belief} on a {improvement} with resource {resource:?}: {read} moved by {paid}"
        );
    }
}

#[cfg(any())]
fn pantheons_spend_faith_grant_units_and_apply_exact_production_gates() {
    for (seed, belief, unit) in [
        (91_760, "fertility_rites", "builder"),
        (91_761, "religious_settlements", "settler"),
    ] {
        let (mut game, _) = game_with_capitals(seed);
        game.players[0].faith = 25.0;
        let before = game
            .units
            .values()
            .filter(|candidate| candidate.owner == 0 && candidate.kind == unit)
            .count();
        game.do_choose_pantheon(0, belief).unwrap();
        assert_eq!(game.players[0].faith, 0.0);
        assert_eq!(
            game.units
                .values()
                .filter(|candidate| candidate.owner == 0 && candidate.kind == unit)
                .count(),
            before + 1
        );
    }

    let (mut game, cities) = game_with_capitals(91_762);
    game.players[0].pantheon = Some("god_of_the_forge".to_string());
    let multiplier = |game: &Game, unit: &str| {
        game.item_prod_mult(
            0,
            cities[0],
            Some(&Item::Unit {
                unit: Name::new(unit),
            }),
        )
    };
    assert_eq!(multiplier(&game, "warrior"), 1.25);
    assert_eq!(multiplier(&game, "catapult"), 1.25);
    assert_eq!(multiplier(&game, "infantry"), 1.0);

    game.players[0].pantheon = Some("divine_spark".to_string());
    let holy_site = place_district(&mut game, cities[0], "holy_site");
    assert!(!game.cities[&cities[0]]
        .buildings
        .contains(&crate::name!("shrine")));
    assert!(!game.map.tiles[&holy_site].pillaged);
    game.process_great_people(0);
    assert_eq!(game.players[0].gpp.get("prophet"), Some(&2.0));
}

#[cfg(any())]
fn city_states_cannot_claim_pantheons_that_create_unusable_settlers() {
    let (mut game, _) = game_with_capitals(91_769);
    game.players[0].is_minor = true;
    game.players[0].faith = 25.0;
    let settlers = game
        .units
        .values()
        .filter(|unit| unit.owner == 0 && unit.kind == "settler")
        .count();

    assert!(game.do_choose_pantheon(0, "religious_settlements").is_err());
    assert_eq!(game.players[0].faith, 25.0);
    assert!(game.players[0].pantheon.is_none());
    assert_eq!(
        game.units
            .values()
            .filter(|unit| unit.owner == 0 && unit.kind == "settler")
            .count(),
        settlers
    );
    assert!(game
        .legal_actions(0)
        .iter()
        .all(|action| !matches!(action, Action::ChoosePantheon { .. })));
}

#[cfg(any())]
fn follower_beliefs_execute_building_adjacency_amenity_and_route_effects() {
    let (mut game, cities) = game_with_capitals(91_763);
    establish_religion(&mut game, cities[0], &[]);
    let holy_site = place_district(&mut game, cities[0], "holy_site");
    let mountain = game
        .nbrs(holy_site)
        .into_iter()
        .find(|position| *position != game.cities[&cities[0]].pos)
        .unwrap();
    game.map.tiles.get_mut(&mountain).unwrap().terrain = crate::name!("mountain");
    game.cities
        .get_mut(&cities[0])
        .unwrap()
        .buildings
        .extend([crate::name!("shrine"), crate::name!("temple")]);
    // Isolate the buildings' exact follower-belief yields from the
    // governor's intentional citizen reassignment after fixed food rises.
    game.cities.get_mut(&cities[0]).unwrap().pop = 0;

    // A belief that hands the city Food frees its citizens to leave Food
    // tiles for specialist slots, exactly as Civ VI's citizen manager does,
    // so total city Food is not a clean measure of what the belief granted.
    // Measure the belief's own contribution: city yield minus the yield of
    // whichever tiles the plan settled on.
    let worked_food = |game: &Game| -> f64 {
        game.city_citizen_plan(cities[0])
            .worked_tiles
            .iter()
            .map(|pos| game.player_tile_yields(0, *pos, &game.map.tiles[pos]).food)
            .sum()
    };
    let worked_culture = |game: &Game| -> f64 {
        game.city_citizen_plan(cities[0])
            .worked_tiles
            .iter()
            .map(|pos| {
                game.player_tile_yields(0, *pos, &game.map.tiles[pos])
                    .culture
            })
            .sum()
    };
    let baseline_yields = game.city_yields(cities[0]);
    let baseline_housing = game.city_housing(&game.cities[&cities[0]]);
    let baseline_worked_food = worked_food(&game);
    let baseline_worked_culture = worked_culture(&game);
    game.players[0].religion_beliefs = vec!["feed_the_world".into()];
    assert_eq!(
        game.city_yields(cities[0]).food - worked_food(&game),
        baseline_yields.food - baseline_worked_food + 6.0
    );
    assert_eq!(
        game.city_housing(&game.cities[&cities[0]]),
        baseline_housing + 4.0
    );

    game.players[0].religion_beliefs = vec!["choral_music".into()];
    assert!(
        (game.city_yields(cities[0]).culture
            - worked_culture(&game)
            - (baseline_yields.culture - baseline_worked_culture + 6.0))
            .abs()
            < 1e-9
    );
    // The Khmer Prasat makes 6 Faith and still earns the Temple's 4 Culture
    // (civvis-t12-20261222T152134Z, Angkor Wat from turn 142). Its half
    // Culture a citizen is its own.
    let mut khmer = game.clone();
    let city = khmer.cities.get_mut(&cities[0]).unwrap();
    let citizens = city.pop as f64;
    for building in city.buildings.iter_mut() {
        if *building == crate::name!("temple") {
            *building = crate::name!("prasat");
        }
    }
    assert!(khmer.rules.buildings["prasat"].yields.faith > 4.0);
    let prasat = khmer.city_yields(cities[0]).culture - game.city_yields(cities[0]).culture;
    assert!((prasat - 0.5 * citizens).abs() < 1e-9, "{prasat}");

    game.players[0].religion_beliefs = vec!["work_ethic".into()];
    let holy_site_adjacency = game
        .district_yields(crate::name!("holy_site"), holy_site)
        .faith;
    assert!(holy_site_adjacency >= 1.0);
    assert!(
        (game.city_yields(cities[0]).production
            - (baseline_yields.production + holy_site_adjacency))
            .abs()
            < 1e-9
    );

    let baseline_amenities = game.city_local_amenities(&game.cities[&cities[0]]);
    place_district(&mut game, cities[0], "campus");
    game.players[0].religion_beliefs = vec!["zen_meditation".into()];
    assert_eq!(
        game.city_local_amenities(&game.cities[&cities[0]]),
        baseline_amenities + 1
    );

    game.routes.push(TradeRoute {
        origin: cities[0],
        dest: cities[1],
        owner: 0,
        ends: game.turn + 30,
    });
    game.players[0].religion_beliefs.clear();
    let baseline_route_gold = game.city_yields(cities[0]).gold;
    game.players[0].religion_beliefs = vec!["religious_community".into()];
    assert!((game.city_yields(cities[0]).gold - baseline_route_gold - 6.0).abs() < 1e-9);
}

/// Civ VI grants a majority religion only from half of a city's Citizens,
/// and atheist/pantheon Pressure competes for those Citizens. Without it a
/// trickle of passive Pressure flipped cities outright, which cascaded
/// into Religious victories long before missionaries had done any work.
#[cfg(any())]
fn atheist_pressure_gates_the_majority_religion() {
    let (mut game, cities) = game_with_capitals(91_764);
    let religion = establish_religion(&mut game, cities[0], &[]);
    let target = cities[1];
    game.cities.get_mut(&target).unwrap().pop = 4;
    game.cities.get_mut(&target).unwrap().pressure.clear();
    assert_eq!(game.cities[&target].atheist_pressure, 50.0);

    // Half the Citizens on less Pressure than the religionless half is not
    // a majority (live: Sedeinga 80 v 100, Jerusalem 148 v 200).
    game.cities
        .get_mut(&target)
        .unwrap()
        .pressure
        .insert(religion.clone(), 49.0);
    assert_eq!(game.city_religion(&game.cities[&target]), None);
    assert_eq!(
        game.religious_followers_in_city(&game.cities[&target], &religion),
        2.0
    );

    // Level with them it is one (live: Sedeinga 100 v 100, t32 of
    // civvis-20261110T031523Z), and so is anything past it.
    for pressure in [50.0, 51.0] {
        game.cities
            .get_mut(&target)
            .unwrap()
            .pressure
            .insert(religion.clone(), pressure);
        assert_eq!(
            game.city_religion(&game.cities[&target]),
            Some(religion.as_str()),
            "{pressure}"
        );
    }

    // Growth reinforces whichever side already holds the city: the new
    // Citizen joins the majority faith, and the atheist pool otherwise.
    let converted = game.cities[&target].atheist_pressure;
    game.apply_growth_pressure(target);
    assert_eq!(game.cities[&target].atheist_pressure, converted);
    assert_eq!(game.cities[&target].pressure[&religion], 101.0);

    game.cities.get_mut(&target).unwrap().pressure.clear();
    let atheists = game.cities[&target].atheist_pressure;
    game.apply_growth_pressure(target);
    assert_eq!(game.cities[&target].atheist_pressure, atheists + 50.0);
}

/// The host's own banner rows, live Deity game civvis-20261110T031523Z
/// (`CityBannerManager.lua:1938-1950`): Citizens are seated by the
/// largest-remainder method, and the faith with the most of them is the
/// majority from half the city up. Each row here is a city-turn the host
/// showed: Pressure by row, the followers it listed and its
/// `GetMajorityReligion()`.
#[cfg(any())]
fn followers_and_majorities_match_the_rows_the_host_showed() {
    let (mut game, cities) = game_with_capitals(91_764);
    let city = cities[1];
    // (Citizens, religionless Pressure, [(faith, Pressure, followers)],
    //  religionless followers, majority)
    type Row = (
        i32,
        f64,
        &'static [(&'static str, f64, f64)],
        i32,
        Option<&'static str>,
    );
    let shown: &[Row] = &[
        // Sedeinga t31 and t32: one of two Citizens each.
        (2, 100.0, &[("Buddhism", 80.0, 1.0)], 1, None),
        (2, 100.0, &[("Buddhism", 100.0, 1.0)], 1, Some("Buddhism")),
        // Astrakhan t33: two faiths level on followers, the greater Pressure.
        (
            2,
            50.0,
            &[("Buddhism", 294.0, 1.0), ("Orthodoxy", 90.0, 1.0)],
            0,
            Some("Buddhism"),
        ),
        // Jerusalem t36 and t39: two of four either side of the religionless.
        (4, 200.0, &[("Buddhism", 148.0, 2.0)], 2, None),
        (
            4,
            200.0,
            &[("Buddhism", 202.0, 2.0), ("Hinduism", 24.0, 0.0)],
            2,
            Some("Buddhism"),
        ),
        // Meroe t39: three of six on 55.7% of the Pressure.
        (
            6,
            350.0,
            &[("Buddhism", 470.0, 3.0), ("Hinduism", 24.0, 0.0)],
            3,
            Some("Buddhism"),
        ),
        // Solikamsk t46: 52.6% of the Pressure seats one Citizen of three.
        (
            3,
            100.0,
            &[("Buddhism", 198.0, 1.0), ("Hinduism", 78.0, 1.0)],
            1,
            None,
        ),
        // Jerusalem t45: two of five is short of half.
        (
            5,
            200.0,
            &[
                ("Buddhism", 242.0, 2.0),
                ("Hinduism", 74.0, 1.0),
                ("Orthodoxy", 10.0, 0.0),
            ],
            2,
            None,
        ),
        // Kumasi t48: three rows of two.
        (
            6,
            300.0,
            &[("Buddhism", 256.0, 2.0), ("Orthodoxy", 308.0, 2.0)],
            2,
            None,
        ),
        // Jerusalem t48: the leader has two of five.
        (
            5,
            200.0,
            &[
                ("Buddhism", 174.0, 1.0),
                ("Hinduism", 428.0, 1.0),
                ("Orthodoxy", 609.0, 2.0),
            ],
            1,
            None,
        ),
    ];
    for (pop, atheist, faiths, atheists, majority) in shown {
        {
            let live = game.cities.get_mut(&city).unwrap();
            live.pop = *pop;
            live.atheist_pressure = *atheist;
            live.pressure.clear();
            for (faith, pressure, _) in faiths.iter() {
                live.pressure.insert(faith.to_string(), *pressure);
            }
        }
        let live = &game.cities[&city];
        let mut seated = 0.0;
        for (faith, _, followers) in faiths.iter() {
            assert_eq!(
                game.religious_followers_in_city(live, faith),
                *followers,
                "{faith} of {pop} at {faiths:?}"
            );
            seated += followers;
        }
        assert_eq!(
            seated + f64::from(*atheists),
            f64::from(*pop),
            "every Citizen is seated"
        );
        assert_eq!(game.city_religion(live), *majority, "{pop} at {faiths:?}");
    }
    // A faith with no Pressure in the city has no followers there.
    assert_eq!(
        game.religious_followers_in_city(&game.cities[&city], "Taoism"),
        0.0
    );
}

/// A Trade Route carries religion in both directions but not equally:
/// `RELIGION_SPREAD_TRADE_ROUTE_PRESSURE_FOR_DESTINATION` is 1.0 and
/// `..._FOR_ORIGIN` is 0.5, so sending a Trader *to* a city pressures it
/// twice as hard as receiving one from it. CIVVIS paid a flat 0.5 both
/// ways, halving the main non-missionary route to a foreign city.
#[cfg(any())]
fn a_trade_route_pressures_its_destination_twice_as_hard_as_its_origin() {
    let (mut game, cities) = game_with_capitals(91_764);
    let religion = establish_religion(&mut game, cities[0], &[]);
    let target = cities[1];

    // Passive city-to-city Pressure is whatever the map's spacing gives;
    // measure it once so the route's share can be read as a delta.
    let gain = |game: &mut Game| {
        game.cities.get_mut(&target).unwrap().pressure.clear();
        game.process_pressure(0);
        game.cities[&target]
            .pressure
            .get(&religion)
            .copied()
            .unwrap_or(0.0)
    };
    let passive = gain(&mut game);

    game.routes.push(TradeRoute {
        origin: cities[0],
        dest: target,
        owner: 0,
        ends: game.turn + 30,
    });
    assert_eq!(
        gain(&mut game) - passive,
        1.0,
        "the destination of a route takes the full 1.0 Pressure"
    );

    game.routes.clear();
    game.routes.push(TradeRoute {
        origin: target,
        dest: cities[0],
        owner: 1,
        ends: game.turn + 30,
    });
    assert_eq!(
        gain(&mut game) - passive,
        0.5,
        "the origin of a route takes back only half"
    );
}

#[cfg(any())]
fn the_army_combat_beliefs_do_not_reach_an_apostle() {
    // JUST_WAR_REQUIREMENTS and DEFENDER_OF_FAITH_REQUIREMENTS are the same
    // TEST_ALL set bar one argument, and both open with NOT CLASS_RELIGIOUS
    // and NOT CLASS_SUPPORT. They are army beliefs: an Apostle carries
    // nothing from either into theological combat, where CIVVIS was paying
    // both.
    let (mut game, cities) = game_with_capitals(91_765);
    let religion = establish_religion(&mut game, cities[0], &[]);
    for city in [cities[0], cities[1]] {
        let city = game.cities.get_mut(&city).unwrap();
        city.pressure = BTreeMap::from([(religion.clone(), 100.0)]);
        city.atheist_pressure = 0.0;
    }
    let foreign = game.cities[&cities[1]].pos;

    let apostle = game.spawn_unit("apostle", 0, foreign);
    game.units.get_mut(&apostle).unwrap().religion = Some(religion.clone());
    let bare = game.theological_strength(&game.units[&apostle], foreign);

    game.players[0].religion_beliefs = vec!["just_war".into()];
    assert_eq!(
        game.theological_strength(&game.units[&apostle], foreign),
        bare,
        "Just War is an army belief"
    );
    game.players[0].religion_beliefs = vec!["defender_of_the_faith".into()];
    assert_eq!(
        game.theological_strength(&game.units[&apostle], foreign),
        bare,
        "so is Defender of the Faith"
    );

    // An Inquisitor has no CLASS_RELIGIOUS, and gets it: the host named it for
    // four of them.
    let inquisitor = game.spawn_unit("inquisitor", 0, game.cities[&cities[0]].pos);
    game.units.get_mut(&inquisitor).unwrap().religion = Some(religion.clone());
    let at = game.units[&inquisitor].pos;
    let defended = game.theological_strength(&game.units[&inquisitor], at);
    game.players[0].religion_beliefs = vec![];
    assert_eq!(
        defended - game.theological_strength(&game.units[&inquisitor], at),
        5.0
    );

    // The army still gets it, so the exclusion is narrow rather than a
    // blanket removal.
    let warrior = game.spawn_unit("warrior", 0, foreign);
    let plain = game.unit_unembarked_strength(&game.units[&warrior]);
    game.players[0].religion_beliefs = vec!["just_war".into()];
    assert_eq!(
        game.unit_unembarked_strength(&game.units[&warrior]),
        plain + 10.0
    );
}

#[cfg(any())]
fn founder_unity_combat_and_loyalty_beliefs_use_runtime_city_state() {
    let (mut game, cities) = game_with_capitals(91_764);
    let religion = establish_religion(&mut game, cities[0], &[]);
    // Both cities are fully evangelized: no atheists remain to dilute the
    // three-of-four follower split these founder beliefs are paid on.
    for city in [cities[0], cities[1]] {
        let city = game.cities.get_mut(&city).unwrap();
        city.pop = 4;
        city.pressure =
            BTreeMap::from([(religion.clone(), 75.0), ("Other Faith".to_string(), 25.0)]);
        city.atheist_pressure = 0.0;
    }

    game.players[0].religion_beliefs = vec!["tithe".into()];
    assert_eq!(game.founder_belief_yields(0).gold, 6.0);
    // Six followers are one and a half times four.
    game.players[0].religion_beliefs = vec!["world_church".into()];
    assert_eq!(game.founder_belief_yields(0).culture, 1.5);
    game.players[0].religion_beliefs = vec!["pilgrimage".into()];
    assert_eq!(game.founder_belief_yields(0).faith, 4.0);

    // Lay Ministry: +1 Faith per Holy Site and +1 Culture per Theater
    // Square in cities following the religion (BELIEF_YIELD_PER_DISTRICT);
    // Sacred Places: +2 of every yield per following city with a Wonder
    // (BELIEF_YIELD_PER_CITY_WITH_WONDER). Both are founder income.
    let holy_site = game.cities[&cities[0]]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != game.cities[&cities[0]].pos)
        .unwrap();
    game.map.tiles.get_mut(&holy_site).unwrap().district = Some(crate::name!("holy_site"));
    game.map.tiles.get_mut(&holy_site).unwrap().improvement = None;
    game.cities
        .get_mut(&cities[0])
        .unwrap()
        .districts
        .insert(crate::name!("holy_site"), holy_site);
    game.players[0].religion_beliefs = vec!["lay_ministry".into()];
    assert_eq!(game.founder_belief_yields(0).faith, 1.0);
    assert_eq!(game.founder_belief_yields(0).culture, 0.0);
    let second_center = game.cities[&cities[1]].pos;
    game.cities
        .get_mut(&cities[1])
        .unwrap()
        .wonders
        .insert(crate::name!("stonehenge"), second_center);
    game.players[0].religion_beliefs = vec!["sacred_places".into()];
    let sacred = game.founder_belief_yields(0);
    assert_eq!(
        (sacred.faith, sacred.culture, sacred.science, sacred.gold),
        (2.0, 2.0, 2.0, 2.0)
    );
    // Divine Inspiration is a follower belief: +4 Faith per Wonder in the
    // city that follows, paid in that city's own yields — even a rival's.
    game.players[0].religion_beliefs = vec!["divine_inspiration".into()];
    let without = {
        game.players[0].religion_beliefs.clear();
        game.city_yields(cities[1]).faith
    };
    game.players[0].religion_beliefs = vec!["divine_inspiration".into()];
    assert_eq!(game.city_yields(cities[1]).faith, without + 4.0);
    // Reliquaries triples a Relic's Faith in a following city.
    game.players[0].religion_beliefs.clear();
    game.grant_great_work(1, "relic", 0, "test");
    let plain_relic = game.city_yields(cities[1]).faith;
    game.players[0].religion_beliefs = vec!["reliquaries".into()];
    let housed = game
        .housed_great_works(1)
        .get(&cities[1])
        .and_then(|works| works.get("relic").copied())
        .unwrap_or(0) as f64;
    assert_eq!(
        game.city_yields(cities[1]).faith,
        plain_relic + 2.0 * 4.0 * housed
    );
    assert!(
        housed >= 1.0,
        "the relic has to be housed for the belief to show"
    );

    game.players[1].is_minor = true;
    game.players[0].religion_beliefs = vec!["religious_unity".into()];
    game.award_religious_unity_envoys();
    game.award_religious_unity_envoys();
    assert_eq!(game.players[0].envoys, vec![(1, 1)]);

    let warrior = game.spawn_unit("warrior", 0, game.cities[&cities[1]].pos);
    game.players[0].religion_beliefs = vec!["just_war".into()];
    assert_eq!(game.unit_unembarked_strength(&game.units[&warrior]), 30.0);
    // A friend's or a client's city is as foreign as an enemy's.
    game.players[0].envoys = vec![(1, 6)];
    game.players[0].friends_until.insert(1, game.turn + 30);
    assert_eq!(game.suzerain_of(1), Some(0));
    assert_eq!(game.unit_unembarked_strength(&game.units[&warrior]), 30.0);
    game.players[0].envoys = vec![(1, 1)];
    game.players[0].friends_until.clear();
    game.relocate(warrior, game.cities[&cities[0]].pos);
    game.players[0].religion_beliefs = vec!["defender_of_the_faith".into()];
    assert_eq!(game.unit_unembarked_strength(&game.units[&warrior]), 25.0);

    let target_position = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|position| game.map.tiles[position].owner_city.is_none())
        .find(|position| {
            game.rules.is_passable(&game.map.tiles[position])
                && !game.rules.is_water(&game.map.tiles[position])
        })
        .unwrap();
    let target = game.found_city_for(0, target_position, Some("Loyalty Test".to_string()));
    game.cities.get_mut(&target).unwrap().loyalty = 50.0;
    let encoded = serde_json::to_string(&game).unwrap();
    let mut matching: Game = serde_json::from_str(&encoded).unwrap();
    let mut rival: Game = serde_json::from_str(&encoded).unwrap();
    matching.cities.get_mut(&target).unwrap().pressure =
        BTreeMap::from([(religion.clone(), 100.0)]);
    rival.cities.get_mut(&target).unwrap().pressure =
        BTreeMap::from([("Other Faith".to_string(), 100.0)]);
    matching.process_loyalty(0);
    rival.process_loyalty(0);
    assert_eq!(
        matching.cities[&target].loyalty - rival.cities[&target].loyalty,
        6.0
    );
}

#[cfg(any())]
fn stewardship_pays_science_and_gold_for_following_districts() {
    let (mut game, cities) = game_with_capitals(91_853);
    let religion = establish_religion(&mut game, cities[0], &[]);
    place_district(&mut game, cities[0], "campus");
    place_district(&mut game, cities[0], "commercial_hub");
    game.players[0].religion_beliefs = vec!["stewardship".into()];

    let yields = game.founder_belief_yields(0);
    assert_eq!(game.players[0].religion.as_deref(), Some(religion.as_str()));
    assert_eq!(yields.science, 1.0, "one following Campus");
    assert_eq!(yields.gold, 1.0, "one following Commercial Hub");
}

#[cfg(any())]
fn monastic_isolation_prevents_theological_combat_pressure_loss() {
    let (mut game, cities) = game_with_capitals(91_854);
    let religion = establish_religion(&mut game, cities[0], &["monastic_isolation"]);
    let city = cities[0];
    game.cities.get_mut(&city).unwrap().pressure = BTreeMap::from([(religion.clone(), 500.0)]);
    let position = game.cities[&city].pos;

    game.religious_combat_pressure(None, &religion, position, 0, 125.0);
    assert_eq!(game.cities[&city].pressure[&religion], 500.0);

    game.players[0].religion_beliefs.clear();
    game.religious_combat_pressure(None, &religion, position, 0, 125.0);
    assert_eq!(game.cities[&city].pressure[&religion], 375.0);
}

#[cfg(any())]
fn papal_primacy_adds_religious_pressure_when_an_envoy_is_sent() {
    let mut game = Game::new_full(1, 24, 16, 91_855, 100, 1, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.found_city_for(0, game.units[&settler].pos, None);
    game.remove_unit(settler);
    let minor = game
        .players
        .iter()
        .find(|player| player.is_city_state())
        .map(|player| player.id)
        .unwrap();
    let minor_city = game.player_city_ids(minor)[0];
    game.record_contact(0, minor);
    game.players[0].religion = Some("Test Faith".to_string());
    game.players[0].religion_beliefs = vec!["papal_primacy".into()];
    game.players[0].envoys_free = 1;
    game.cities.get_mut(&minor_city).unwrap().pressure =
        BTreeMap::from([("Other Faith".to_string(), 100.0)]);

    let before = game.cities[&minor_city]
        .pressure
        .get("Test Faith")
        .copied()
        .unwrap_or(0.0);
    game.do_send_envoy(0, minor).unwrap();
    assert_eq!(
        game.cities[&minor_city].pressure["Test Faith"] - before,
        200.0
    );
}

/// The twelve pantheons added on 2026-08-24 pay what the install says they
/// pay, on the plots the install names.
///
/// ⚠ Read from the Gathering Storm **install** (`DLC/Expansion2/Data/*.xml`),
/// with every modifier id checked against `Expansion2_RemoveData.xml`. Three
/// of these twelve are cases where the base-game row states the opposite of
/// the shipped rule and the expansion deletes it: Earth Goddess moves from
/// Charming to Breathtaking, River Goddess from +1 Amenity to +2 Amenities and
/// +2 Housing, and Lady of the Reeds from +1 Production to +2.
///
/// ★ Desert Folklore, Dance of the Aurora and Sacred Path are one predicate
/// over three rows of `PANTHEON_ROWS`, so this asks all three
/// the same question. Both shipped rows of the first two are covered: the
/// terrain pays whether or not the plot is hills, because Civilization VI
/// spells `TERRAIN_DESERT` and `TERRAIN_DESERT_HILLS` separately and CIVVIS
/// carries hills as a flag.
#[cfg(any())]
fn the_holy_site_pantheons_pay_the_ring_the_install_names() {
    // (belief, plot painted around the Holy Site, hills, Faith per plot).
    type Case = (&'static str, &'static str, bool, f64);
    let cases: [Case; 6] = [
        ("desert_folklore", "desert", false, 1.0),
        ("desert_folklore", "desert", true, 1.0),
        ("dance_of_the_aurora", "tundra", false, 1.0),
        ("dance_of_the_aurora", "tundra", true, 1.0),
        ("sacred_path", "jungle", false, 1.0),
        // Desert Folklore is silent about a Tundra ring, which is the whole
        // reason the predicate reads the belief's own plot name.
        ("desert_folklore", "tundra", false, 0.0),
    ];
    for (index, (belief, plot, hills, each)) in cases.into_iter().enumerate() {
        let (mut game, cities) = game_with_capitals(91_820 + index as u64);
        let city = cities[0];
        let holy_site = place_district(&mut game, city, "holy_site");
        // The whole ring is normalised first, so the count this test asserts
        // is the count the belief can see — a map that happened to deal a
        // desert neighbour would otherwise be paid for twice.
        let ring: Vec<Pos> = game.nbrs(holy_site).to_vec();
        assert!(ring.len() >= 2, "the Holy Site has a ring to paint");
        for position in &ring {
            let tile = game.map.tiles.get_mut(position).unwrap();
            tile.terrain = crate::name::Name::new("grassland");
            tile.feature = None;
            tile.district = None;
            tile.hills = false;
        }
        for position in ring.iter().take(2) {
            let tile = game.map.tiles.get_mut(position).unwrap();
            if plot == "jungle" {
                tile.feature = Some(crate::name::Name::new("jungle"));
            } else {
                tile.terrain = crate::name::Name::new(plot);
                tile.hills = hills;
            }
        }
        let bare = game
            .district_yields(crate::name!("holy_site"), holy_site)
            .faith;
        game.players[0].pantheon = Some(belief.to_string());
        let paid = game
            .district_yields(crate::name!("holy_site"), holy_site)
            .faith
            - bare;
        assert_eq!(
            paid,
            2.0 * each,
            "{belief} beside two {plot} plots (hills={hills}) moved Holy Site Faith by {paid}"
        );
    }
}

/// God of War: `PercentDefeatedStrength 50` of the dead unit's Combat
/// Strength, paid only for a kill within 8 tiles of a Holy Site.
///
/// ⚠ The shipped requirement `PLOT_EIGHT_INCLUDE_HOLY_SITE` names no owner and
/// the shipped text agrees by omission — "within 8 tiles of a Holy Site
/// district" — so a RIVAL's Holy Site pays too. The third case is that check,
/// not a duplicate of the first.
#[cfg(any())]
fn god_of_war_pays_half_a_kills_strength_within_eight_of_any_holy_site() {
    // Where the only Holy Site on the board stands, and whether it pays.
    for (seed, holy_site, expected) in [
        (91_840_u64, "ours", true),
        (91_841, "none", false),
        (91_842, "a rival's", true),
    ] {
        let (mut game, cities) = game_with_capitals(seed);
        let walkable = |game: &Game, position: Pos| {
            game.map
                .get(position)
                .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
                && game.unit_ids_at(position).is_empty()
                && game.city_at(position).is_none()
        };
        let capital = game.cities[&cities[0]].pos;
        let ours = game
            .nbrs(capital)
            .into_iter()
            .find(|position| walkable(&game, *position))
            .expect("a plot beside the capital");
        let theirs = game
            .nbrs(ours)
            .into_iter()
            .find(|position| *position != capital && walkable(&game, *position))
            .expect("a plot beside that one");

        match holy_site {
            "ours" => {
                let at = place_district(&mut game, cities[0], "holy_site");
                assert!(game.wdist(at, theirs) <= GOD_OF_WAR_HOLY_SITE_RANGE);
            }
            // The rival's own capital is on the other side of the map, so the
            // check needs a rival Holy Site the kill can actually see.
            "a rival's" => {
                let seat = game
                    .map
                    .tiles
                    .keys()
                    .copied()
                    .find(|position| {
                        game.wdist(*position, theirs) == 3 && walkable(&game, *position)
                    })
                    .expect("ground for a rival city near the fight");
                let rival_city = game.found_city_for(1, seat, None);
                let at = place_district(&mut game, rival_city, "holy_site");
                assert!(game.wdist(at, theirs) <= GOD_OF_WAR_HOLY_SITE_RANGE);
            }
            _ => {}
        }

        game.at_war.insert((0, 1));
        let attacker = game.spawn_test_unit("warrior", 0, ours);
        let victim = game.spawn_test_unit("warrior", 1, theirs);
        game.units.get_mut(&victim).unwrap().hp = 1;
        game.players[0].pantheon = Some("god_of_war".to_string());
        game.current = 0;
        let before = game.players[0].faith;
        game.apply(
            0,
            &Action::Attack {
                unit: attacker,
                target: theirs,
            },
        )
        .unwrap();
        assert!(!game.units.contains_key(&victim), "the defender died");
        let paid = game.players[0].faith - before;
        let want = if expected {
            game.rules.units["warrior"].strength * 0.5
        } else {
            0.0
        };
        assert_eq!(
            paid, want,
            "God of War with {holy_site} Holy Site paid {paid}"
        );
    }
}

/// God of Healing lifts the rate on the Holy Site's own plot and the ring
/// around it (`MinRange 0`), whoever owns the district.
#[cfg(any())]
fn god_of_healing_lifts_the_rate_beside_any_working_holy_site() {
    let (mut game, cities) = game_with_capitals(91_850);
    let holy_site = place_district(&mut game, cities[0], "holy_site");
    let beside = game
        .nbrs(holy_site)
        .into_iter()
        .find(|position| {
            game.map.get(*position).is_some() && game.unit_ids_at(*position).is_empty()
        })
        .expect("a plot beside the Holy Site");
    let far = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| {
            game.wdist(*position, holy_site) > 2 && game.unit_ids_at(*position).is_empty()
        })
        .expect("a plot away from the Holy Site");

    let on = game.spawn_test_unit("warrior", 0, holy_site);
    let next_to = game.spawn_test_unit("warrior", 0, beside);
    let away = game.spawn_test_unit("warrior", 0, far);
    let bare = [on, next_to, away].map(|uid| game.unit_heal_rate(uid));
    game.players[0].pantheon = Some("god_of_healing".to_string());
    let healed = [on, next_to, away].map(|uid| game.unit_heal_rate(uid));
    assert_eq!(healed[0] - bare[0], 30, "the district's own plot counts");
    assert_eq!(healed[1] - bare[1], 30, "and every plot adjacent to it");
    assert_eq!(healed[2] - bare[2], 0, "and nothing further out");

    // The game's test does not ask whose it is, only that it works.
    let (mut rival, cities) = game_with_capitals(91_851);
    let theirs = place_district(&mut rival, cities[1], "holy_site");
    let ours = rival.spawn_test_unit("warrior", 0, theirs);
    let bare = rival.unit_heal_rate(ours);
    rival.players[0].pantheon = Some("god_of_healing".to_string());
    assert_eq!(rival.unit_heal_rate(ours) - bare, 30);
    rival.map.tiles.get_mut(&theirs).unwrap().pillaged = true;
    assert_eq!(rival.unit_heal_rate(ours), bare);
}

#[cfg(any())]
fn a_religious_unit_heals_three_times_what_the_holy_site_yields_unpillaged() {
    let (mut game, cities) = game_with_capitals(91_850);
    let holy_site = place_district(&mut game, cities[0], "holy_site");
    game.cities
        .get_mut(&cities[0])
        .unwrap()
        .buildings
        .push(crate::name!("shrine"));
    let missionary = game.spawn_test_unit("missionary", 0, holy_site);
    let whole = game.unit_heal_rate(missionary);
    let shrine = 3 * game.rules.buildings["shrine"].yields.faith as i32;
    assert!(whole >= shrine, "{whole}");

    game.cities
        .get_mut(&cities[0])
        .unwrap()
        .pillaged_buildings
        .insert(crate::name!("shrine"));
    assert_eq!(whole - game.unit_heal_rate(missionary), shrine);

    game.map.tiles.get_mut(&holy_site).unwrap().pillaged = true;
    assert_eq!(game.unit_heal_rate(missionary), 0);
}

#[cfg(any())]
fn holy_waters_heals_only_matching_religious_units_near_a_following_holy_site() {
    let (mut game, cities) = game_with_capitals(91_852);
    let holy_site = place_district(&mut game, cities[0], "holy_site");
    let beside = game
        .nbrs(holy_site)
        .into_iter()
        .find(|position| game.unit_ids_at(*position).is_empty())
        .expect("a plot beside the Holy Site");
    let far = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| game.wdist(*position, holy_site) > 2)
        .expect("a plot away from the Holy Site");
    let religion = establish_religion(&mut game, cities[0], &[]);
    let on = game.spawn_test_unit("missionary", 0, holy_site);
    let next_to = game.spawn_test_unit("missionary", 0, beside);
    let away = game.spawn_test_unit("missionary", 0, far);
    let warrior = game.spawn_test_unit("warrior", 0, beside);
    for uid in [on, next_to, away] {
        game.units.get_mut(&uid).unwrap().religion = Some(religion.clone());
    }

    let bare = [on, next_to, away, warrior].map(|uid| game.unit_heal_rate(uid));
    game.players[0].religion_beliefs = vec!["holy_waters".into()];
    let healed = [on, next_to, away, warrior].map(|uid| game.unit_heal_rate(uid));
    assert_eq!(healed[0] - bare[0], 10, "the district's own plot counts");
    assert_eq!(healed[1] - bare[1], 10, "and its adjacent ring");
    assert_eq!(healed[2] - bare[2], 0, "nothing beyond the adjacent ring");
    assert_eq!(
        healed[3] - bare[3],
        0,
        "Holy Waters only heals religious units"
    );
}

/// River Goddess pays a Holy Site standing on a river, +2 Amenities and +2
/// Housing, and pays neither away from the water.
///
/// ⚠ Gathering Storm deletes `RIVER_GODDESS_HOLY_SITE_AMENITY` — the base
/// game's +1 Amenity with no Housing at all — so both numbers here are
/// expansion values and a cache read from a base-game machine gets both wrong.
#[cfg(any())]
fn river_goddess_pays_a_holy_site_that_stands_on_a_river() {
    for (seed, river, amenities, housing) in
        [(91_860_u64, true, 2.0, 2.0), (91_861, false, 0.0, 0.0)]
    {
        let (mut game, cities) = game_with_capitals(seed);
        let city = cities[0];
        let holy_site = place_district(&mut game, city, "holy_site");
        game.map.tiles.get_mut(&holy_site).unwrap().river_edges =
            [river, false, false, false, false, false];

        let bare_amenity = game.district_amenity(crate::name!("holy_site"), holy_site);
        let bare_housing = game.district_housing(crate::name!("holy_site"), holy_site);
        let city_housing_before = game.city_housing(&game.cities[&city]);
        game.players[0].pantheon = Some("river_goddess".to_string());
        assert_eq!(
            game.district_amenity(crate::name!("holy_site"), holy_site) - bare_amenity,
            amenities,
            "river={river}"
        );
        assert_eq!(
            game.district_housing(crate::name!("holy_site"), holy_site) - bare_housing,
            housing,
            "river={river}"
        );
        assert_eq!(
            game.city_housing(&game.cities[&city]) - city_housing_before,
            housing,
            "the city's own Housing carries it, river={river}"
        );
    }
}

/// City Patron Goddess pays 25% toward a district only while the city has no
/// specialty district, and Monument to the Gods pays 15% toward an Ancient or
/// Classical wonder and nothing later. Both are production windows rather than
/// yields, so they are asked of the multiplier that decides a build.
#[cfg(any())]
fn the_production_pantheons_open_and_close_their_shipped_windows() {
    let (mut game, cities) = game_with_capitals(91_870);
    let city = cities[0];
    let plot = *game.cities[&city]
        .owned_tiles
        .iter()
        .find(|position| **position != game.cities[&city].pos)
        .unwrap();
    let district = Item::District {
        district: crate::name!("holy_site"),
        pos: plot,
    };
    // Every district's percentage is part of the city's own Production.
    let paid = |game: &Game| {
        let kind = crate::game::build_speed::OrderKind::of(Some(&district));
        game.order_production_pct(&game.cities[&city], kind)
    };
    let bare = (game.item_prod_mult(0, city, Some(&district)), paid(&game));
    game.players[0].pantheon = Some("city_patron_goddess".to_string());
    assert_eq!(
        (game.item_prod_mult(0, city, Some(&district)), paid(&game)),
        (bare.0, bare.1 + 25.0),
        "a city with no specialty district builds its first one faster"
    );
    place_district(&mut game, city, "campus");
    assert_eq!(
        paid(&game),
        bare.1,
        "and the window shuts the moment one stands"
    );

    let (mut game, cities) = game_with_capitals(91_871);
    let city = cities[0];
    let plot = *game.cities[&city]
        .owned_tiles
        .iter()
        .find(|position| **position != game.cities[&city].pos)
        .unwrap();
    // `StartEra ERA_ANCIENT`, `EndEra ERA_CLASSICAL` — the same window the
    // Classical Republic-era policy cards use, which the engine reads as
    // `wonder_era <= 1`.
    let early = game
        .rules
        .wonders
        .keys()
        .find(|wonder| game.wonder_era(wonder) <= 1)
        .copied()
        .expect("an ancient or classical wonder");
    let late = game
        .rules
        .wonders
        .keys()
        .find(|wonder| game.wonder_era(wonder) > 1)
        .copied()
        .expect("a later wonder");
    let item = |wonder: Name| Item::Wonder { wonder, pos: plot };
    let bare_early = game.item_prod_mult(0, city, Some(&item(early)));
    let bare_late = game.item_prod_mult(0, city, Some(&item(late)));
    game.players[0].pantheon = Some("monument_to_the_gods".to_string());
    let paid_early = game.item_prod_mult(0, city, Some(&item(early))) - bare_early;
    assert!(
        (paid_early - 0.15).abs() < 1e-9,
        "{early} is inside the Ancient-to-Classical window: {paid_early}"
    );
    assert_eq!(
        game.item_prod_mult(0, city, Some(&item(late))) - bare_late,
        0.0,
        "{late} is past it"
    );
}

/// Initiation Rites pays for a cleared camp twice, and the second payment is
/// the half a base-game reading misses: `Expansion2_Beliefs.xml` adds
/// `INITIATION_RITES_HEALING_DISPERSAL` on top of the base game's Faith.
#[cfg(any())]
fn initiation_rites_pays_faith_and_heals_the_unit_that_cleared_the_camp() {
    let (mut game, cities) = game_with_capitals(91_880);
    game.barb_pid = Some(1);
    let capital = game.cities[&cities[0]].pos;
    let camp = game
        .nbrs(capital)
        .into_iter()
        .find(|position| {
            game.map
                .get(*position)
                .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
                && game.unit_ids_at(*position).is_empty()
        })
        .expect("a plot beside the capital for the camp");
    game.barb_camps.insert(camp, 0);
    game.map.tiles.get_mut(&camp).unwrap().improvement = Some(crate::name!("barbarian_camp"));
    let from =
        game.nbrs(camp)
            .into_iter()
            .find(|position| {
                *position != capital
                    && game.map.get(*position).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
                    && game.unit_ids_at(*position).is_empty()
            })
            .expect("a plot to attack the camp from");
    let clearer = game.spawn_test_unit("warrior", 0, from);
    game.units.get_mut(&clearer).unwrap().hp = 40;
    game.players[0].pantheon = Some("initiation_rites".to_string());
    let faith = game.players[0].faith;
    game.current = 0;
    game.apply(
        0,
        &Action::Move {
            unit: clearer,
            to: camp,
        },
    )
    .unwrap();
    assert!(!game.barb_camps.contains_key(&camp), "the camp is cleared");
    assert_eq!(game.players[0].faith - faith, 50.0);
    assert_eq!(
        game.units[&clearer].hp, 100,
        "+100 HP on a unit at 40 is capped at whole, not 140"
    );
}

/// The three plot pantheons — Lady of the Reeds and Marshes, Goddess of Fire,
/// Earth Goddess — pay the plots the install names and no others. They share
/// one engine predicate, so this asks all three the same way.
///
/// ⚠ Two of the three are RemoveData cases. Lady of the Reeds pays **2**, not
/// the base game's 1, and its plot set names `FEATURE_FLOODPLAINS` alone —
/// the shipped text says "Marsh, Oasis, and **Desert** Floodplains", so the
/// expansion's own grassland and plains floodplains pay nothing. Earth Goddess
/// pays **Breathtaking** appeal, not the base game's Charming.
#[cfg(any())]
fn the_plot_pantheons_pay_the_features_and_appeal_the_install_names() {
    // (belief, feature to paint or None for a bare plot, appeal wanted, yield, amount)
    type Case = (&'static str, Option<&'static str>, i32, &'static str, f64);
    let cases: [Case; 9] = [
        (
            "lady_of_the_reeds_and_marshes",
            Some("marsh"),
            0,
            "production",
            2.0,
        ),
        (
            "lady_of_the_reeds_and_marshes",
            Some("oasis"),
            0,
            "production",
            2.0,
        ),
        (
            "lady_of_the_reeds_and_marshes",
            Some("floodplains"),
            0,
            "production",
            2.0,
        ),
        // The expansion's own two extra floodplains are NOT in
        // `PLOT_HAS_REEDS_REQUIREMENTS`.
        (
            "lady_of_the_reeds_and_marshes",
            Some("grassland_floodplains"),
            0,
            "production",
            0.0,
        ),
        (
            "goddess_of_fire",
            Some("geothermal_fissure"),
            0,
            "faith",
            2.0,
        ),
        ("goddess_of_fire", Some("volcanic_soil"), 0, "faith", 2.0),
        ("goddess_of_fire", Some("marsh"), 0, "faith", 0.0),
        ("earth_goddess", None, 4, "faith", 1.0),
        // Charming is the base game's bar and the expansion deletes it.
        ("earth_goddess", None, 2, "faith", 0.0),
    ];
    for (index, (belief, feature, appeal, read, amount)) in cases.into_iter().enumerate() {
        let (mut game, cities) = game_with_capitals(91_890 + index as u64);
        let city = cities[0];
        let position = *game.cities[&city]
            .owned_tiles
            .iter()
            .find(|position| **position != game.cities[&city].pos)
            .expect("a capital owns more than its centre");
        {
            let tile = game.map.tiles.get_mut(&position).unwrap();
            tile.feature = feature.map(crate::name::Name::new);
            tile.improvement = None;
            tile.pillaged = false;
        }
        if appeal > 0 {
            // Appeal is derived, never stored, so the band is built rather
            // than asserted about whatever the map dealt: a flat plot with no
            // river reads 0, and each mountain in the ring is +1. The plot is
            // land, because water has no Appeal whatever stands beside it.
            let plot = game.map.tiles.get_mut(&position).unwrap();
            plot.river_edges = [false; 6];
            plot.terrain = crate::name!("grassland");
            plot.hills = false;
            let ring: Vec<Pos> = game.nbrs(position).to_vec();
            assert!(
                ring.len() >= appeal as usize,
                "enough ring to build the band"
            );
            for (index, neighbor) in ring.into_iter().enumerate() {
                let tile = game.map.tiles.get_mut(&neighbor).unwrap();
                tile.terrain = crate::name::Name::new(if index < appeal as usize {
                    "mountain"
                } else {
                    "grassland"
                });
                tile.feature = None;
                tile.district = None;
                tile.improvement = None;
                tile.river_edges = [false; 6];
            }
            assert_eq!(
                game.tile_appeal(position),
                appeal,
                "the test board has to sit in the band it claims"
            );
        }
        let read_yield = |game: &Game| {
            let ys = game.player_tile_yields(0, position, &game.map.tiles[&position]);
            match read {
                "production" => ys.production,
                _ => ys.faith,
            }
        };
        let bare = read_yield(&game);
        game.players[0].pantheon = Some(belief.to_string());
        let paid = read_yield(&game) - bare;
        assert_eq!(
            paid, amount,
            "{belief} on feature {feature:?} at appeal {appeal}: {read} moved by {paid}"
        );
    }
}

/// Every one of the twenty-three pantheons the game ships is modelled, and
/// every one of them can actually be founded.
#[cfg(any())]
fn the_pantheon_roster_is_the_whole_shipped_class() {
    let (mut game, _) = game_with_capitals(91_900);
    assert_eq!(
        game.rules.beliefs.pantheon.len(),
        23,
        "Civilization VI ships 23 pantheons; the roster is the class, not a sample"
    );
    for belief in game
        .rules
        .beliefs
        .pantheon
        .keys()
        .cloned()
        .collect::<Vec<_>>()
    {
        game.players[0].pantheon = None;
        game.players[0].faith = 100.0;
        game.do_choose_pantheon(0, &belief)
            .unwrap_or_else(|why| panic!("{belief} cannot be founded: {why}"));
    }
}

/// `founder_belief_yields` as it stood: each city's religion read for the
/// following count, again for the foreign count and again in each district
/// pass, and each foreign city's followers counted twice.
fn founder_belief_yields_city_by_city(game: &Game, pid: usize) -> Yields {
    let Some(religion) = game.players[pid].religion.as_deref() else {
        return Yields::default();
    };
    let following = game
        .cities
        .values()
        .filter(|city| game.city_religion(city) == Some(religion))
        .count() as f64;
    let foreign_following = game
        .cities
        .values()
        .filter(|city| city.owner != pid && game.city_religion(city) == Some(religion))
        .count() as f64;
    let followers = game
        .cities
        .values()
        .map(|city| game.religious_followers_in_city(city, religion))
        .sum::<f64>();
    let foreign_followers = game
        .cities
        .values()
        .filter(|city| city.owner != pid)
        .map(|city| game.religious_followers_in_city(city, religion))
        .sum::<f64>();
    let effect = |name| game.religion_belief_effect(religion, name);
    let districts = |city: &City, family: &str| {
        city.districts
            .iter()
            .filter(|(district, position)| {
                game.district_is_family(district, Name::new(family))
                    && game.district_is_active(city, district, **position)
            })
            .count() as f64
    };
    let (holy_sites, theater_squares, wonder_cities) = if effect("faith_per_holy_site")
        + effect("culture_per_theater_square")
        + effect("yield_per_wonder_city")
        > 0.0
    {
        game.cities
            .values()
            .filter(|city| game.city_religion(city) == Some(religion))
            .fold((0.0, 0.0, 0.0), |(holy, theater, wonders), city| {
                (
                    holy + districts(city, "holy_site"),
                    theater + districts(city, "theater_square"),
                    wonders + if city.wonders.is_empty() { 0.0 } else { 1.0 },
                )
            })
    } else {
        (0.0, 0.0, 0.0)
    };
    let (campuses, commercial_hubs) =
        if effect("science_per_campus") + effect("gold_per_commercial_hub") > 0.0 {
            game.cities
                .values()
                .filter(|city| game.city_religion(city) == Some(religion))
                .fold((0.0, 0.0), |(campuses, commercial_hubs), city| {
                    (
                        campuses + districts(city, "campus"),
                        commercial_hubs + districts(city, "commercial_hub"),
                    )
                })
        } else {
            (0.0, 0.0)
        };
    let sacred_places = effect("yield_per_wonder_city") * wonder_cities;
    Yields {
        gold: effect("gold_per_city") * following
            + effect("gold_per_followers") * followers
            + effect("gold_per_commercial_hub") * commercial_hubs
            + sacred_places,
        culture: effect("culture_per_followers") * followers
            + effect("culture_per_foreign_followers") * foreign_followers
            + effect("culture_per_theater_square") * theater_squares
            + sacred_places,
        science: effect("science_per_followers") * followers
            + effect("science_per_campus") * campuses
            + sacred_places,
        faith: effect("faith_per_city") * following
            + effect("faith_per_foreign_city") * foreign_following
            + effect("faith_per_holy_site") * holy_sites
            + sacred_places,
        ..Yields::default()
    }
}

/// Founder income read once per city must be the income read city by city,
/// to the bit, for each founder belief alone and all of them together, over
/// cities that follow, that do not, that tie two faiths on Pressure, that
/// hold the districts the beliefs count and a Wonder, at home and abroad.
#[cfg(any())]
fn founder_income_read_once_per_city_is_the_income_read_city_by_city() {
    let (mut game, cities) = game_with_capitals(91_781);
    let religion = establish_religion(&mut game, cities[0], &[]);
    for (index, family) in ["holy_site", "theater_square", "campus", "commercial_hub"]
        .into_iter()
        .enumerate()
    {
        let city = cities[index % 2];
        crate::game::install_test_district(&mut game, city, family);
    }
    let second_center = game.cities[&cities[1]].pos;
    game.cities
        .get_mut(&cities[1])
        .unwrap()
        .wonders
        .insert(crate::name!("stonehenge"), second_center);
    let beliefs: Vec<Name> = game.rules.beliefs.founder.keys().copied().collect();
    assert!(!beliefs.is_empty());
    let shapes: [(i32, f64, f64, f64); 5] = [
        (4, 75.0, 25.0, 0.0),
        (5, 50.0, 50.0, 0.0),
        (6, 30.0, 30.0, 40.0),
        (3, 10.0, 80.0, 10.0),
        (0, 60.0, 40.0, 0.0),
    ];
    let mut paid = 0;
    for (round, _) in shapes.iter().enumerate() {
        for (at, city) in cities.iter().enumerate() {
            let (pop, ours, theirs, atheist) = shapes[(round + at) % shapes.len()];
            let city = game.cities.get_mut(city).unwrap();
            city.pop = pop;
            city.pressure = BTreeMap::from([
                (religion.clone(), ours),
                ("Other Faith".to_string(), theirs),
            ]);
            city.atheist_pressure = atheist;
        }
        let mut sets: Vec<Vec<Name>> = beliefs.iter().map(|belief| vec![*belief]).collect();
        sets.push(beliefs.clone());
        for set in sets {
            game.players[0].religion_beliefs = set.clone();
            let once = game.founder_belief_yields(0);
            let city_by_city = founder_belief_yields_city_by_city(&game, 0);
            assert_eq!(
                format!("{once:?}"),
                format!("{city_by_city:?}"),
                "round {round}, beliefs {set:?}"
            );
            paid += usize::from(once.gold + once.culture + once.science + once.faith > 0.0);
        }
    }
    assert!(paid > 0, "the fixture pays some founder income");
}
