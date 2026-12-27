//! Gathering Storm's random disasters: the intensity setting, the four storm
//! systems, river floods, droughts and volcanic eruptions, and the way a
//! warming world makes all of them more frequent and more severe.
use super::{Drought, Game, Item, Pos, Storm, DEFAULT_DISASTER_INTENSITY};
use crate::name::Name;
use std::collections::BTreeMap;

fn quiet_game() -> Game {
    // Disasters roll against a per-turn probability derived from `max_turns`,
    // so every test states the turn budget it is reasoning about.
    let seed = crate::rng::fixture_seed("DISASTERQUIET", 4245);
    Game::new_full(2, 30, 18, seed, 500, 0, false)
}

fn game_with_capitals() -> Game {
    with_capitals(quiet_game())
}

fn with_capitals(mut game: Game) -> Game {
    let majors = game.players.iter().filter(|player| player.is_major());
    for pid in majors.map(|player| player.id).collect::<Vec<_>>() {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("each major starts with a settler");
        game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
    }
    game
}

/// Player 0 and the two who have to be there before it can ask for aid.
fn three_who_have_met() -> Game {
    let seed = crate::rng::fixture_seed("DISASTERTHREE", 4245);
    let mut game = with_capitals(Game::new_full(3, 30, 18, seed, 500, 0, false));
    for (one, other) in [(0, 1), (0, 2), (1, 2)] {
        game.record_contact(one, other);
    }
    game
}

/// Drive whole game turns so the world-turn phases (including disasters) run.
fn advance(game: &mut Game, turns: u32) {
    let target = game.turn + turns;
    while game.turn < target {
        let before = game.turn;
        while game.turn == before {
            let current = game.current;
            game.apply(current, &super::Action::EndTurn).unwrap();
        }
    }
}

fn land_tile(game: &Game) -> Pos {
    *game
        .map
        .tiles
        .iter()
        .find(|(_, tile)| !game.rules.is_water(tile) && tile.feature.is_none())
        .map(|(position, _)| position)
        .expect("the map has open land")
}

fn volcano_and_ring(game: &Game) -> (Pos, Vec<Pos>) {
    game.map
        .tiles
        .keys()
        .find_map(|position| {
            let ring: Vec<Pos> = game.map.neighbors(*position).into_iter().collect();
            (ring.len() == 6).then_some((*position, ring))
        })
        .expect("the map has an interior tile with a complete ring")
}

fn arm_certain_eruption(game: &mut Game, volcano: Pos, ring: &[Pos]) {
    let spec = game
        .edit_rules()
        .disasters
        .get_mut("volcanic_eruption")
        .unwrap();
    spec.fertility_chance = vec![1.0; 3];
    for own in spec.wonder_rows.values_mut() {
        own.fertility_chance = vec![1.0; 3];
    }
    {
        let tile = game.map.tiles.get_mut(&volcano).unwrap();
        tile.terrain = crate::name!("mountain");
        tile.hills = false;
        tile.feature = Some(crate::name!("volcano"));
        tile.owner_city = None;
    }
    for position in ring {
        let tile = game.map.tiles.get_mut(position).unwrap();
        tile.terrain = crate::name!("plains");
        tile.hills = false;
        tile.feature = None;
        tile.improvement = None;
        tile.district = None;
        tile.district_foundation = None;
        tile.wonder = None;
        tile.owner_city = None;
        tile.pillaged = false;
    }
}

/// Fill the map so that one land tile, dressed as asked, is the only place
/// left for a strike.
fn only_open_tile(game: &mut Game, terrain: Name, feature: Option<Name>) -> Pos {
    let target = land_tile(game);
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("tundra");
    }
    let tile = game.map.tiles.get_mut(&target).unwrap();
    tile.improvement = None;
    tile.owner_city = None;
    tile.district = None;
    tile.wonder = None;
    tile.terrain = terrain;
    tile.feature = feature;
    target
}

/// A Standard map has the shipped counts and another its share of them by tiles:
/// 300 logged games had 271 Meteor Sites on 179 Small maps and 87 on 116 Duel
/// ones, where every map had six a game here.
#[cfg(any())]
fn meteors_fall_with_every_game_mode_off_by_the_size_of_the_map() {
    for (width, height, moderate) in [(84, 54, 6.0), (74, 46, 4.5), (44, 26, 1.5)] {
        let mut game = Game::new_full(2, width, height, 4245, 500, 0, false);
        assert!(!game.game_mode("apocalypse"));
        assert_eq!(game.disaster_rate("meteor_shower"), moderate, "{width}");
        game.disaster_intensity = 4;
        let share = f64::from(width * height) / 4_536.0;
        let hyperreal = (150.0 * share + 1e-9).floor() / 10.0;
        assert_eq!(game.disaster_rate("meteor_shower"), hyperreal, "{width}");
        // Warming brings no more of them.
        game.players[0].co2_emissions = 6.0 * game.co2_per_climate_point();
        assert_eq!(game.disaster_rate("meteor_shower"), hyperreal, "{width}");
    }
}

#[cfg(any())]
fn the_shipped_counts_of_meteors_at_every_setting() {
    let mut game = quiet_game();
    for (intensity, showers) in [(0u8, 3u32), (1, 4), (2, 6), (3, 10), (4, 15)] {
        game.disaster_intensity = intensity;
        assert_eq!(game.meteor_showers_per_game(), showers, "{intensity}");
    }
}

/// One roll a turn: over many games' worth of turns the wheel drops as many
/// meteors as its slice says, each leaving a site.
#[cfg(any())]
fn the_wheel_drops_the_meteors() {
    let mut game = quiet_game();
    let expected = game.disaster_rate("meteor_shower") * 20.0;
    let turns = game.max_turns;
    for turn in 0..20 * turns {
        game.turn = turn;
        game.process_disasters(false);
        for tile in game.map.tiles.values_mut() {
            if tile.improvement == Some(crate::name!("meteor_goody")) {
                tile.improvement = None;
            }
        }
    }
    let fell = f64::from(game.chronicle.disasters.events["meteor_shower"]);
    assert!(
        (fell - expected).abs() < 4.0 * expected.sqrt(),
        "{fell} fell where {expected} were due"
    );
}

#[cfg(any())]
fn the_apocalypse_mode_raises_the_showers_to_its_megadisasters_row() {
    let mut game = quiet_game();
    game.game_modes.insert("apocalypse".to_string());
    assert_eq!(game.meteor_showers_per_game(), 20);
}

#[cfg(any())]
fn a_battlefield_has_no_meteor_showers() {
    assert!(!Game::script_disaster_allowed(
        crate::setup::MapScript::Battlefield,
        "meteor_shower"
    ));
}

#[cfg(any())]
fn a_meteor_lands_on_every_feature_a_live_site_was_seen_on() {
    for feature in [
        None,
        Some(crate::name!("forest")),
        Some(crate::name!("jungle")),
        Some(crate::name!("marsh")),
        Some(crate::name!("floodplains")),
        Some(crate::name!("grassland_floodplains")),
        Some(crate::name!("plains_floodplains")),
        Some(crate::name!("oasis")),
        Some(crate::name!("geothermal_fissure")),
        Some(crate::name!("volcanic_soil")),
        Some(crate::name!("burnt_jungle")),
        Some(crate::name!("chocolate_hills")),
    ] {
        let mut game = quiet_game();
        let target = only_open_tile(&mut game, crate::name!("plains"), feature);
        game.meteor_falls(&mut crate::rng::Rng::new(1));
        assert_eq!(
            game.map.get(target).unwrap().improvement.as_deref(),
            Some("meteor_goody"),
            "feature {feature:?}"
        );
    }
}

#[cfg(any())]
fn a_meteor_takes_the_place_of_a_village_and_of_an_outpost() {
    let mut game = quiet_game();
    let village = only_open_tile(&mut game, crate::name!("plains"), None);
    game.map.tiles.get_mut(&village).unwrap().improvement = Some(crate::name!("goody_hut"));
    game.meteor_falls(&mut crate::rng::Rng::new(1));
    let site = Some(crate::name!("meteor_goody"));
    assert_eq!(game.map.tiles[&village].improvement, site);

    game.map.tiles.get_mut(&village).unwrap().improvement = Some(crate::name!("barbarian_camp"));
    game.barb_camps.insert(village, game.turn);
    game.meteor_falls(&mut crate::rng::Rng::new(1));
    assert_eq!(game.map.tiles[&village].improvement, site);
    assert!(!game.barb_camps.contains_key(&village));
}

#[cfg(any())]
fn a_meteor_stays_off_tundra_and_off_a_volcano() {
    // `RandomEvent_Terrains` has no Tundra row, though the site's own
    // `Improvement_ValidTerrains` does.
    for (terrain, feature) in [
        (crate::name!("tundra"), None),
        (crate::name!("plains"), Some(crate::name!("volcano"))),
    ] {
        let mut game = quiet_game();
        let target = only_open_tile(&mut game, terrain, feature);
        game.meteor_falls(&mut crate::rng::Rng::new(1));
        let fell = &game.chronicle.disasters.events;
        assert!(fell.is_empty(), "{terrain:?} {feature:?}");
        assert!(game.map.get(target).unwrap().improvement.is_none());
    }
}

#[cfg(any())]
fn the_default_intensity_is_the_middle_of_the_five_settings() {
    let game = quiet_game();
    assert_eq!(game.disaster_intensity(), DEFAULT_DISASTER_INTENSITY);
    assert_eq!(DEFAULT_DISASTER_INTENSITY, 2);
}

/// "0 (less frequent and intense natural disasters) to 4", the game says of its
/// slider. The lowest is `REALISM_SETTING_MINIMAL`, with rows of its own and
/// none for the worst of a kind.
#[cfg(any())]
fn the_lowest_setting_is_the_shipped_minimal_and_not_none() {
    let mut game = quiet_game();
    game.disaster_intensity = 0;
    let shipped = |class: &str| game.shipped_occurrences(&game.rules.disasters[class]);
    for (class, minimal) in [
        ("volcanic_eruption", vec![2.0, 1.0, 0.5]),
        ("river_flood", vec![1.0, 0.6, 0.0]),
        ("drought", vec![6.0, 0.0]),
        ("hurricane", vec![4.0, 0.0]),
        ("tornado", vec![4.0, 0.0]),
        ("blizzard", vec![2.0, 0.0]),
        ("dust_storm", vec![2.0, 0.0]),
        ("forest_fire", vec![3.0]),
        ("jungle_fire", vec![3.0]),
    ] {
        assert_eq!(shipped(class), minimal, "{class}");
    }
    assert!(game.volcanoes_erupt());

    // What happens in a game, and that the worst of it never does.
    let struck = weather_of_a_game(0, 4711);
    let storms = |struck: &BTreeMap<String, u32>| -> u32 { struck.values().sum() };
    assert!(storms(&struck) > 0, "{struck:?}");
    assert!(storms(&struck) < storms(&weather_of_a_game(2, 4711)));
}

/// Chaos Monkey's dial at nought is a world without disasters of any kind.
#[cfg(any())]
fn the_dial_at_nought_is_the_world_without_disasters() {
    let mut game = quiet_game();
    game.set_disaster_frequency(0.0);
    assert!(!game.volcanoes_erupt());
    let volcano = land_tile(&game);
    game.map.tiles.get_mut(&volcano).unwrap().feature = Some(crate::name!("volcano"));
    game.players[0].explored.insert(volcano);
    advance(&mut game, 30);
    assert!(game.storms.is_empty() && game.droughts.is_empty() && game.fires.is_empty());
    assert!(game.chronicle.disasters.events.is_empty());
}

/// A player who actually loses population to a random disaster asks for
/// aid; other majors, never the target, may score the 200-point project.
#[cfg(any())]
fn disaster_population_loss_seats_a_targeted_native_aid_request() {
    let mut game = three_who_have_met();
    let target = 0;
    let member = 1;
    let target_city = game.player_city_ids(target)[0];
    let member_city = game.player_city_ids(member)[0];
    let aid = Item::Project {
        project: crate::name!("send_aid"),
    };
    game.cities.get_mut(&target_city).unwrap().pop = 9;
    game.one_disaster_kills(target_city, 4);
    assert!(
        game.pending_emergencies.is_empty(),
        "no World Congress sits before the Medieval era"
    );
    game.world_era = 2;
    game.cities.get_mut(&target_city).unwrap().pop = 9;
    game.one_disaster_kills(target_city, 4);
    assert!(
        game.aid_requests.is_empty(),
        "the Congress votes on it first"
    );
    game.pass_every_request();
    let running = &game.aid_requests[0];
    assert_eq!(running.kind, "EMERGENCY_SEND_AID");
    assert_eq!(running.target, Some(target));
    assert_eq!(
        running.ends,
        game.turn + game.standard_duration(30),
        "Send Aid's shipped duration is 30 turns"
    );

    assert!(
        game.host_competition(member, "EMERGENCY_SEND_AID")
            .is_some(),
        "another major is a request member"
    );
    assert!(
        game.host_competition(target, "EMERGENCY_SEND_AID")
            .is_none(),
        "the affected civilization receives aid rather than scoring it"
    );
    assert!(game.can_produce(member, member_city, &aid));
    assert!(!game.can_produce(target, target_city, &aid));

    assert!(game.complete_item(member, member_city, &aid));
    let score = game.aid_requests[0].scores[&member];
    assert_eq!(
        score, game.rules.projects["send_aid"].competition_score,
        "the request uses the shipped 200-point Send Aid project"
    );
    assert!(
        game.complete_item(target, target_city, &aid),
        "the low-level completion path remains harmless when called directly"
    );
    assert_eq!(
        game.aid_requests[0].scores[&member], score,
        "the aid target cannot manufacture a score through that direct path"
    );

    let before = game.players[member].dvp;
    game.turn = game.aid_requests[0].ends;
    game.close_native_competition();
    assert_eq!(
        game.players[member].dvp - before,
        2,
        "Gathering Storm pays an Aid Request's first-place member two Diplomatic Victory Points"
    );
}

/// `WORLD_CONGRESS_REQUEST_FOR_AID_DAMAGE_MIN`: the citizens and buildings one
/// disaster took count together, and a citizen must be among them.
#[cfg(any())]
fn aid_is_asked_for_only_after_four_losses_in_one_disaster() {
    let mut asked = three_who_have_met();
    asked.native_competitions = true;
    asked.world_era = 2;
    let city = asked.player_city_ids(0)[0];
    asked.cities.get_mut(&city).unwrap().pop = 20;
    let asks_after = |citizens: i32, buildings: &[&'static str]| {
        let mut game = asked.clone();
        let before = game.disaster_harm();
        game.disaster_population_loss(city, citizens);
        let pillaged = buildings.iter().map(|name| Name::new(name));
        let struck = game.cities.get_mut(&city).unwrap();
        struck.pillaged_buildings.extend(pillaged);
        game.let_the_stricken_ask(&before);
        !game.pending_emergencies.is_empty()
    };
    assert!(!asks_after(3, &[]));
    assert!(asks_after(4, &[]));
    assert!(asks_after(1, &["library", "university", "market"]));
    assert!(!asks_after(1, &["library", "university"]));
    assert!(!asks_after(0, &["library", "university", "market", "bank"]));

    // Losses of separate disasters are not added up.
    let mut game = asked.clone();
    for _ in 0..4 {
        game.one_disaster_kills(city, 1);
    }
    assert!(game.pending_emergencies.is_empty());
}

/// `GameOptions::ai_leaves_the_statue` (`gene_screen`'s calibrated rival
/// chairs): a handicapped AI major leaves most Aid Requests alone and never
/// sends the finishing gift. A request it leaves is not on its menu at all;
/// the measured seat and every seat of an ordinary game keep it.
#[cfg(any())]
fn a_calibrated_rival_seat_answers_aid_requests_as_live_rivals_do() {
    let aid = Item::Project {
        project: crate::name!("send_aid"),
    };
    let mut game = three_who_have_met();
    game.native_competitions = true;
    game.world_era = 2;
    let member_city = game.player_city_ids(1)[0];
    let target_city = game.player_city_ids(0)[0];
    game.cities.get_mut(&target_city).unwrap().pop = 9;
    game.turn = 60;
    game.one_disaster_kills(target_city, 4);
    game.pass_every_request();
    assert_eq!(game.aid_requests.len(), 1);
    assert!(!game.sends_no_aid_gift(1));

    let answers = |game: &Game, opened: u32| {
        (0..600u64)
            .filter(|seed| {
                let mut one = game.clone();
                one.seed = *seed;
                one.turn = opened;
                one.aid_requests[0].ends = opened + one.standard_duration(30);
                let answered = one.host_competition(1, "EMERGENCY_SEND_AID").is_some();
                assert_eq!(one.can_produce(1, member_city, &aid), answered, "{seed}");
                answered
            })
            .count() as f64
            / 6.0
    };
    let late = game.standard_duration(172);
    assert_eq!(
        answers(&game, 60),
        100.0,
        "an ordinary game changes nothing"
    );

    game.ai_leaves_the_statue = true;
    assert!(game.sends_no_aid_gift(1));
    assert!((answers(&game, late - 1) - 19.0).abs() < 6.0);
    assert!((answers(&game, late) - 45.0).abs() < 7.0);

    // The measured seat is exempt from the handicap and keeps every request.
    game.handicap_exempt.insert(1);
    assert!(!game.sends_no_aid_gift(1));
    assert_eq!(answers(&game, 60), 100.0);
}

/// Such a seat decides request by request. The menu that it had while it left
/// one alone once stayed on for the next one, which it answers.
#[cfg(any())]
fn a_calibrated_rivals_menu_follows_the_aid_request_that_is_open() {
    let aid = Item::Project {
        project: crate::name!("send_aid"),
    };
    let mut game = three_who_have_met();
    game.native_competitions = true;
    game.world_era = 2;
    let member_city = game.player_city_ids(1)[0];
    let target_city = game.player_city_ids(0)[0];
    game.cities.get_mut(&target_city).unwrap().pop = 9;
    game.turn = 60;
    game.one_disaster_kills(target_city, 4);
    game.pass_every_request();
    game.ai_leaves_the_statue = true;

    let first = game.aid_requests[0].ends;
    let mut menu_when_it_ends = |ends: u32| {
        game.aid_requests[0].ends = ends;
        game.query_memo.producible.borrow_mut().clear();
        let on_menu = game.producible_items(1, member_city).contains(&aid);
        assert_eq!(on_menu, game.can_produce(1, member_city, &aid), "{ends}");
        on_menu
    };
    let answered = (first..first + 60)
        .filter(|&ends| menu_when_it_ends(ends))
        .count();
    assert!((1..60).contains(&answered), "it answers some: {answered}");
}

#[cfg(any())]
fn an_eruption_damages_the_ring_and_leaves_volcanic_soil() {
    let mut game = quiet_game();
    let volcano = land_tile(&game);
    game.map.tiles.get_mut(&volcano).unwrap().feature = Some(crate::name!("volcano"));
    let ring: Vec<Pos> = game
        .wdisk(volcano, 1)
        .into_iter()
        .filter(|position| *position != volcano && !game.rules.is_water(&game.map.tiles[position]))
        .collect();
    assert!(!ring.is_empty(), "the volcano needs land around it");
    for position in &ring {
        let tile = game.map.tiles.get_mut(position).unwrap();
        tile.feature = None;
        tile.improvement = Some(crate::name!("farm"));
        tile.pillaged = false;
    }

    // The soil lands where the ash enriched the ground; make that certain,
    // since the ring may be a single tile.
    game.edit_rules()
        .disasters
        .get_mut("volcanic_eruption")
        .unwrap()
        .fertility_chance = vec![1.0; 3];
    game.resolve_eruption(volcano, 3);

    assert!(
        ring.iter().all(|position| {
            let tile = &game.map.tiles[position];
            tile.pillaged || tile.improvement.is_none()
        }),
        "a megacolossal eruption destroys or pillages every farm around the cone"
    );
    assert!(
        ring.iter()
            .any(|position| game.map.tiles[position].feature.as_deref() == Some("volcanic_soil")),
        "ash leaves Volcanic Soil behind"
    );
    assert_eq!(
        game.map.tiles[&volcano].feature.as_deref(),
        Some("volcano"),
        "the cone itself is not buried"
    );
}

/// ★★★★ A VOLCANIC NATURAL WONDER IS A VOLCANO, AND THIS ENGINE SAID IT WAS
/// SCENERY.
///
/// Gathering Storm ships `Features_XP2.Volcano` on FOUR features: the generic
/// `FEATURE_VOLCANO` and the three volcanic Natural Wonders — Vesuvius,
/// Kilimanjaro and Eyjafjallajokull. Every volcano test in this engine matched
/// the feature NAME `volcano` instead, so the three wonders were dormant for
/// good: they never entered the activation lottery, `trigger_eruption` never
/// drew one, and not one hex of Volcanic Soil ever came out of one.
#[cfg(any())]
fn the_shipped_volcano_flag_names_the_three_volcanic_natural_wonders_too() {
    let rules = crate::rules::Rules::embedded();
    let volcanic: Vec<&str> = rules
        .features
        .iter()
        .filter(|(_, spec)| spec.volcano)
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(
        volcanic,
        ["eyjafjallajokull", "kilimanjaro", "vesuvius", "volcano"],
        "the shipped Features_XP2 Volcano roster is these four features"
    );
    for wonder in ["vesuvius", "kilimanjaro", "eyjafjallajokull"] {
        assert!(
            rules.features[wonder].natural_wonder,
            "{wonder} is a Natural Wonder as well as a volcano"
        );
    }
}

#[cfg(any())]
fn a_volcanic_natural_wonder_erupts_and_leaves_its_own_volcanic_soil() {
    for wonder in ["vesuvius", "kilimanjaro", "eyjafjallajokull"] {
        let mut game = quiet_game();
        let (volcano, ring) = volcano_and_ring(&game);
        arm_certain_eruption(&mut game, volcano, &ring);
        game.map.tiles.get_mut(&volcano).unwrap().feature = Some(Name::new(wonder));

        game.resolve_eruption(volcano, 3);

        assert!(
            ring.iter().all(
                |position| game.map.tiles[position].feature.as_deref() == Some("volcanic_soil")
            ),
            "{wonder} left no Volcanic Soil on the ring it reached"
        );
        assert_eq!(
            game.map.tiles[&volcano].feature.as_deref(),
            Some(wonder),
            "the wonder itself is not buried by its own eruption"
        );
    }
}

/// A second hex of the same wonder — Eyjafjallajokull is a two-tile footprint —
/// is part of the cone, not ground the cone can bury.
#[cfg(any())]
fn an_eruption_does_not_bury_the_rest_of_its_own_natural_wonder() {
    let mut game = quiet_game();
    let (volcano, ring) = volcano_and_ring(&game);
    arm_certain_eruption(&mut game, volcano, &ring);
    game.map.tiles.get_mut(&volcano).unwrap().feature = Some(crate::name!("eyjafjallajokull"));
    let twin = ring[0];
    game.map.tiles.get_mut(&twin).unwrap().feature = Some(crate::name!("eyjafjallajokull"));

    game.resolve_eruption(volcano, 3);

    assert_eq!(
        game.map.tiles[&twin].feature.as_deref(),
        Some("eyjafjallajokull"),
        "the wonder's other hex kept its own feature"
    );
}

/// ★★★★★ FERTILITY IS FOOD **AND PRODUCTION**, ROLLED APART.
///
/// `RandomEvent_Yields` rates each yield type separately — a Catastrophic
/// eruption leaves Food on half the plots it reaches and Production on a
/// quarter of them — and this engine rolled once and granted Food.
/// `Tile::disaster_production` was summed into a tile's yields the whole time
/// and nothing ever wrote it, so a plot Civilization VI pays 3 Food 3
/// Production after an eruption was paid 3 Food 2 Production here, and the same
/// gap reached the mirrored board through the tile catalogue.
#[cfg(any())]
fn an_eruption_leaves_production_fertility_and_not_only_food() {
    let mut game = quiet_game();
    let (volcano, ring) = volcano_and_ring(&game);
    arm_certain_eruption(&mut game, volcano, &ring);
    {
        let spec = game
            .edit_rules()
            .disasters
            .get_mut("volcanic_eruption")
            .unwrap();
        spec.fertility_chance = vec![1.0; 3];
        spec.fertility_production_chance = vec![1.0; 3];
        // Nothing may be pillaged out from under the fertility roll.
        spec.damage.clear();
    }

    game.resolve_eruption(volcano, 3);

    let fertile: Vec<&Pos> = ring
        .iter()
        .filter(|position| game.map.tiles[*position].disaster_food > 0.0)
        .collect();
    assert!(
        !fertile.is_empty(),
        "a certain eruption fertilises its ring"
    );
    for position in fertile {
        assert_eq!(
            game.map.tiles[position].disaster_production, 1.0,
            "the shipped table's YIELD_PRODUCTION half has to land too"
        );
    }
}

/// The two halves are independent rolls, so a class the shipped table gives
/// Production and no Food — none ships that way today, but the shape is the
/// point — must still pay its Production.
#[cfg(any())]
fn production_fertility_is_rolled_apart_from_food_fertility() {
    let mut game = quiet_game();
    let (volcano, ring) = volcano_and_ring(&game);
    arm_certain_eruption(&mut game, volcano, &ring);
    {
        let spec = game
            .edit_rules()
            .disasters
            .get_mut("volcanic_eruption")
            .unwrap();
        spec.fertility_chance = vec![0.0; 3];
        spec.fertility_production_chance = vec![1.0; 3];
        spec.damage.clear();
    }

    game.resolve_eruption(volcano, 3);

    let enriched: Vec<&Pos> = ring
        .iter()
        .filter(|position| game.map.tiles[*position].disaster_production > 0.0)
        .collect();
    assert!(
        !enriched.is_empty(),
        "Production fertility does not need a Food roll"
    );
    for position in &enriched {
        assert_eq!(
            game.map.tiles[*position].disaster_food, 0.0,
            "a Food chance of zero must leave no Food"
        );
        assert_eq!(
            game.map.tiles[*position].feature.as_deref(),
            Some("volcanic_soil"),
            "`ReplaceFeature` rides on the yield rows, so ash settles where fertility did"
        );
    }
}

/// The shipped rates, read out of `Expansion2_RandomEvents.xml` rather than
/// guessed: every class the table gives a fertility row has one here, and the
/// two it gives none — Tornado and Drought — stay at zero. A flood's rows are
/// per floodplain; `disasters/flood_fertility_tests.rs` reads them.
#[cfg(any())]
fn the_shipped_fertility_table_is_what_the_ruleset_carries() {
    let game = quiet_game();
    for (id, food, production) in [
        ("volcanic_eruption", true, true),
        ("hurricane", true, true),
        ("blizzard", true, false),
        ("dust_storm", true, true),
    ] {
        let spec = &game.rules.disasters[id];
        assert!(
            spec.fertility_chance.iter().any(|chance| *chance > 0.0) == food,
            "{id} Food fertility"
        );
        assert!(
            spec.fertility_production_chance
                .iter()
                .any(|chance| *chance > 0.0)
                == production,
            "{id} Production fertility"
        );
    }
    for id in ["tornado", "drought"] {
        let spec = &game.rules.disasters[id];
        assert!(
            spec.fertility_chance.iter().all(|chance| *chance == 0.0),
            "{id}"
        );
        assert!(
            spec.fertility_production_chance
                .iter()
                .all(|chance| *chance == 0.0),
            "{id}"
        );
    }
}

/// ★★★★★ AND AN UNOWNED PLOT KEEPS IT TOO.
///
/// `modeled_tile_yields` used to hand a tile nobody owns straight to
/// `Rules::worked_tile_yields`, which reads terrain, feature, resource and
/// improvement and knows nothing about the ground's own history — so the
/// fertility an eruption left, a neighbouring wonder's adjacency, drought and
/// fallout were all invisible until somebody's border reached the plot. That is
/// exactly backwards: unclaimed ground is what a Settler and a Builder are
/// choosing BETWEEN, and Volcanic Soil has no yields of its own, so the
/// fertility is the whole of what the plot is worth.
#[cfg(any())]
fn unclaimed_ground_still_pays_the_fertility_a_disaster_left_on_it() {
    let mut game = quiet_game();
    let position = land_tile(&game);
    {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.owner_city = None;
    }
    let bare = game.modeled_tile_yields(position);
    assert_eq!((bare.food, bare.production), (2.0, 0.0), "{bare:?}");

    {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.feature = Some(crate::name!("volcanic_soil"));
        tile.disaster_food = 1.0;
        tile.disaster_production = 3.0;
    }
    let fertile = game.modeled_tile_yields(position);
    assert_eq!(
        (fertile.food, fertile.production),
        (3.0, 3.0),
        "unclaimed volcanic soil pays what the ash left: {fertile:?}"
    );

    // And the ground stops paying while it is under fallout, whoever holds it.
    game.map.tiles.get_mut(&position).unwrap().fallout_until = game.turn + 5;
    assert_eq!(
        game.modeled_tile_yields(position),
        crate::rules::Yields::default()
    );
}

#[cfg(any())]
fn an_eruption_keeps_volcanic_soil_off_mountains_and_every_kind_of_water() {
    let mut game = quiet_game();
    let (volcano, ring) = volcano_and_ring(&game);
    arm_certain_eruption(&mut game, volcano, &ring);
    for (position, terrain) in ring[..4].iter().zip(["mountain", "coast", "lake", "ocean"]) {
        game.map.tiles.get_mut(position).unwrap().terrain = Name::new(terrain);
    }
    game.map.tiles.get_mut(&ring[5]).unwrap().terrain = crate::name!("snow");
    game.map.tiles.get_mut(&ring[5]).unwrap().hills = true;

    game.resolve_eruption(volcano, 3);

    for position in &ring[..4] {
        assert_eq!(
            game.map.tiles[position].feature, None,
            "{} cannot carry Volcanic Soil",
            game.map.tiles[position].terrain
        );
    }
    for position in &ring[4..] {
        assert_eq!(
            game.map.tiles[position].feature.as_deref(),
            Some("volcanic_soil"),
            "{} land can carry Volcanic Soil",
            game.map.tiles[position].terrain
        );
    }
}

#[cfg(any())]
fn eruption_soil_obeys_replacement_and_built_site_rules() {
    let mut game = quiet_game();
    let (volcano, ring) = volcano_and_ring(&game);
    arm_certain_eruption(&mut game, volcano, &ring);
    game.map.tiles.get_mut(&ring[0]).unwrap().district = Some(crate::name!("campus"));
    game.map.tiles.get_mut(&ring[1]).unwrap().wonder = Some(crate::name!("pyramids"));
    game.map.tiles.get_mut(&ring[2]).unwrap().feature = Some(crate::name!("forest"));
    game.map.tiles.get_mut(&ring[3]).unwrap().feature = Some(crate::name!("geothermal_fissure"));

    game.resolve_eruption(volcano, 3);

    for position in &ring[..3] {
        assert_eq!(
            game.map.tiles[position].feature.as_deref(),
            Some("volcanic_soil"),
            "soil is compatible with built sites and replaces ordinary ground cover"
        );
    }
    assert_eq!(
        game.map.tiles[&ring[3]].feature.as_deref(),
        Some("geothermal_fissure"),
        "a feature no Builder can clear survives the eruption"
    );
}

#[cfg(any())]
fn the_top_two_intensities_widen_the_eruption_to_two_rings() {
    let mut game = quiet_game();
    let volcano = land_tile(&game);
    game.map.tiles.get_mut(&volcano).unwrap().feature = Some(crate::name!("volcano"));
    let second_ring: Vec<Pos> = game
        .wdisk(volcano, 2)
        .into_iter()
        .filter(|position| {
            game.wdist(*position, volcano) == 2 && !game.rules.is_water(&game.map.tiles[position])
        })
        .collect();
    assert!(!second_ring.is_empty());
    let arm = |game: &mut Game| {
        for position in &second_ring {
            let tile = game.map.tiles.get_mut(position).unwrap();
            tile.feature = None;
            tile.improvement = Some(crate::name!("farm"));
            tile.pillaged = false;
        }
    };

    game.disaster_intensity = 2;
    arm(&mut game);
    game.resolve_eruption(volcano, 3);
    assert!(
        !second_ring
            .iter()
            .any(|position| game.map.tiles[position].pillaged),
        "at Moderate an eruption reaches one ring"
    );

    game.disaster_intensity = 4;
    arm(&mut game);
    game.resolve_eruption(volcano, 3);
    assert!(
        second_ring.iter().any(|position| {
            let tile = &game.map.tiles[position];
            tile.pillaged || tile.improvement.is_none()
        }),
        "at Hyperreal it reaches two"
    );
}

/// `2e87e4` in the game's library asks for a finished Aqueduct, Bath or Dam, or
/// a Stepwell in reach, and looks at the plunder of the Stepwell alone.
#[cfg(any())]
fn what_keeps_a_citys_food_in_a_drought() {
    let mut game = game_with_capitals();
    let city = game.player_city_ids(0)[0];
    let centre = game.cities[&city].pos;
    let owned = game.cities[&city].owned_tiles.clone();
    let mut land = owned.into_iter().filter(|at| *at != centre);
    let (field, well) = (land.next().unwrap(), land.next().unwrap());
    for at in [field, well] {
        let tile = game.map.tiles.get_mut(&at).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
    }
    let food = |game: &Game| {
        let tile = &game.map.tiles[&field];
        game.player_tile_yields(0, field, tile).food
    };
    let whole = food(&game);
    game.resolve_drought(&[field], 1, &mut crate::rng::Rng::new(1));
    assert_eq!(food(&game), whole - 1.0);

    let build = |game: &mut Game, pillaged: bool| {
        let tile = game.map.tiles.get_mut(&well).unwrap();
        tile.improvement = Some(crate::name!("stepwell"));
        tile.pillaged = pillaged;
    };
    build(&mut game, false);
    assert_eq!(food(&game), whole, "one Stepwell for the city");
    assert!(game.city_disaster_shelter(city).drought);
    build(&mut game, true);
    assert_eq!(food(&game), whole - 1.0);
    // Out of the city's reach, it keeps nothing.
    build(&mut game, false);
    let far = (game.map.tiles.keys().copied()).find(|at| game.wdist(centre, *at) == 4);
    let far = far.unwrap();
    let tile = game.map.tiles.get_mut(&well).unwrap();
    tile.improvement = None;
    game.map.tiles.get_mut(&far).unwrap().improvement = Some(crate::name!("stepwell"));
    game.cities.get_mut(&city).unwrap().owned_tiles.push(far);
    assert_eq!(food(&game), whole - 1.0);

    let aqueduct = crate::name!("aqueduct");
    let there = game.cities.get_mut(&city).unwrap();
    there.districts.insert(aqueduct, well);
    let tile = game.map.tiles.get_mut(&well).unwrap();
    tile.district = Some(aqueduct);
    for pillaged in [false, true] {
        game.map.tiles.get_mut(&well).unwrap().pillaged = pillaged;
        assert_eq!(food(&game), whole, "an Aqueduct, pillaged: {pillaged}");
    }
}

/// "This improvement cannot be built while a drought is in progress", and the same of a
/// repair: the improvements a drought plunders, and no others.
#[cfg(any())]
fn nobody_farms_in_a_drought() {
    let mut game = game_with_capitals();
    let city = game.player_city_ids(0)[0];
    let centre = game.cities[&city].pos;
    let field = (game.cities[&city].owned_tiles.iter().copied())
        .find(|at| *at != centre)
        .unwrap();
    let tile = game.map.tiles.get_mut(&field).unwrap();
    tile.terrain = crate::name!("grassland");
    tile.hills = false;
    tile.feature = None;
    tile.resource = None;
    tile.improvement = None;
    tile.pillaged = false;
    let farm = crate::name!("farm");
    let offered = |game: &Game| game.valid_improvements(0, field).contains(&farm);
    assert!(offered(&game));
    game.map.tiles.get_mut(&field).unwrap().drought = true;
    assert!(!offered(&game));

    let ruined = |game: &mut Game, improvement: &str| {
        let tile = game.map.tiles.get_mut(&field).unwrap();
        tile.improvement = Some(crate::name::Name::new(improvement));
        tile.pillaged = true;
        game.repairable_improvement_owner(field)
    };
    assert_eq!(ruined(&mut game, "farm"), None);
    assert_eq!(ruined(&mut game, "mine"), Some(0), "a drought spares Mines");
    game.clear_drought(&[field]);
    assert_eq!(ruined(&mut game, "farm"), Some(0));
}

/// Two droughts may share ground, and it stays dry until the last of them ends.
#[cfg(any())]
fn ground_under_two_droughts_waits_for_both() {
    let mut game = quiet_game();
    let shared = land_tile(&game);
    game.resolve_drought(&[shared], 1, &mut crate::rng::Rng::new(1));
    for turns in [2, 5] {
        game.droughts.push(Drought {
            tiles: vec![shared],
            severity: 1,
            ends: game.turn + turns,
        });
    }
    advance(&mut game, 3);
    assert_eq!(game.droughts.len(), 1);
    assert!(game.map.tiles[&shared].drought);
    advance(&mut game, 3);
    assert!(!game.map.tiles[&shared].drought);
}

#[cfg(any())]
fn a_drought_holds_its_tiles_then_lifts_on_schedule() {
    let mut game = quiet_game();
    let farm = land_tile(&game);
    game.map.tiles.get_mut(&farm).unwrap().improvement = Some(crate::name!("farm"));
    game.resolve_drought(&[farm], 1, &mut crate::rng::Rng::new(1));
    game.droughts.push(Drought {
        tiles: vec![farm],
        severity: 1,
        ends: game.turn + 3,
    });
    assert!(game.map.tiles[&farm].drought);

    advance(&mut game, 2);
    assert!(game.map.tiles[&farm].drought, "the drought has not run out");

    advance(&mut game, 2);
    assert!(!game.map.tiles[&farm].drought, "the rain came back");
    assert!(game.droughts.is_empty());
    assert!(
        game.map.tiles[&farm].pillaged,
        "the farm it killed stays killed until it is repaired"
    );
}

#[cfg(any())]
fn a_storm_drifts_for_three_turns_and_then_dissipates() {
    let mut game = quiet_game();
    let origin = *game
        .map
        .tiles
        .iter()
        .find(|(_, tile)| tile.terrain == "plains")
        .map(|(position, _)| position)
        .expect("the map has plains");
    game.storms.push(Storm {
        kind: "tornado".to_string(),
        pos: origin,
        heading: 0,
        severity: 1,
        ends: game.turn + 3,
        struck: Vec::new(),
        forecast: Default::default(),
    });
    // Anything a storm forms on top of is not what the storm is; clear the
    // rest of the roll so only this system is under test.
    game.set_disaster_frequency(0.0);

    advance(&mut game, 1);
    let moved = game.storms.first().map(|storm| storm.pos);
    assert!(moved.is_some(), "the system is still alive on turn one");
    assert_ne!(moved, Some(origin), "a storm does not sit still");
    assert!(
        game.map
            .tiles
            .values()
            .any(|tile| tile.storm.as_deref() == Some("tornado")),
        "the tiles under it are marked while it passes"
    );

    advance(&mut game, 3);
    assert!(game.storms.is_empty(), "three turns and it is gone");
    assert!(
        game.map.tiles.values().all(|tile| tile.storm.is_none()),
        "and it leaves no marker behind"
    );
}

#[cfg(any())]
fn disasters_actually_fire_over_a_full_game() {
    // The rates are per-game expectations, so a real run has to produce
    // events; a system that never triggers is the failure this guards. The
    // two sit still, and in the open Barbarians would end the game.
    let mut game = with_capitals(Game::new_full(2, 30, 18, 31337, 200, 0, false));
    game.disaster_intensity = 4;
    let mut storms = 0usize;
    let mut droughts = 0usize;
    for _ in 0..60 {
        advance(&mut game, 1);
        storms += game.storms.len();
        droughts += game.droughts.len();
    }
    assert!(
        storms > 0 || droughts > 0,
        "sixty turns at Hyperreal produced no disasters at all"
    );
}

#[cfg(any())]
fn disaster_state_survives_a_save() {
    let mut game = quiet_game();
    let farm = land_tile(&game);
    game.map.tiles.get_mut(&farm).unwrap().disaster_food = 2.0;
    game.disaster_intensity = 3;
    game.storms.push(Storm {
        kind: "blizzard".to_string(),
        pos: farm,
        heading: 2,
        severity: 2,
        ends: game.turn + 3,
        struck: Vec::new(),
        forecast: Default::default(),
    });
    game.droughts.push(Drought {
        tiles: vec![farm],
        severity: 1,
        ends: game.turn + 5,
    });

    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(restored.disaster_intensity, 3);
    assert_eq!(restored.storms, game.storms);
    assert_eq!(restored.droughts, game.droughts);
    assert_eq!(restored.map.tiles[&farm].disaster_food, 2.0);
}

#[cfg(any())]
fn a_save_written_before_disasters_loads_at_the_default_intensity() {
    let game = quiet_game();
    let mut value: serde_json::Value =
        serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    let object = value.as_object_mut().unwrap();
    object.remove("disaster_intensity");
    object.remove("storms");
    object.remove("droughts");
    let restored: Game = serde_json::from_value(value).unwrap();
    assert_eq!(restored.disaster_intensity(), DEFAULT_DISASTER_INTENSITY);
    assert!(restored.storms.is_empty());
}

/// What a whole game's turns of a Standard-sized world bring, by class.
/// The world is left alone but for its weather.
fn weather_of_a_game(intensity: u8, seed: u64) -> BTreeMap<String, u32> {
    let mut game = Game::new_full(2, 84, 54, seed, 500, 0, false);
    game.disaster_intensity = intensity;
    for _ in 0..500 {
        game.turn += 1;
        game.process_disasters(false);
    }
    game.chronicle.disasters.events.clone()
}

/// The counts in `disasters.json` are per-game expectations, so a full game
/// has to land near them. This is the guard on the whole scheduler: a class
/// that silently stops firing, or one that fires every turn, shows up here.
#[cfg(any())]
fn a_full_game_lands_near_the_rates_the_ruleset_asks_for() {
    let mut struck: BTreeMap<String, u32> = BTreeMap::new();
    for seed in 900..904 {
        for (class, count) in weather_of_a_game(DEFAULT_DISASTER_INTENSITY, seed) {
            *struck.entry(class).or_default() += count;
        }
    }
    // Moderate's rows for four games, the mild tornado's 15 aside; each may
    // miss by about four standard deviations.
    for (class, a_game) in [
        ("hurricane", 18.0),
        ("tornado", 3.0),
        ("blizzard", 10.0),
        ("dust_storm", 10.0),
        ("drought", 28.0),
        ("forest_fire", 6.0),
        ("jungle_fire", 6.0),
    ] {
        let expected: f64 = 4.0 * a_game;
        let count = f64::from(struck.get(class).copied().unwrap_or(0));
        assert!(
            (count - expected).abs() <= 4.0 * expected.sqrt(),
            "{class}: {count} where the rows ask for {expected}"
        );
    }
}

/// Intensity has to move the whole system, not just the volcano share.
#[cfg(any())]
fn raising_the_intensity_raises_what_actually_happens() {
    let storms = |intensity: u8| -> u32 {
        let struck = weather_of_a_game(intensity, 4711);
        ["hurricane", "tornado", "blizzard", "dust_storm"]
            .iter()
            .filter_map(|class| struck.get(*class))
            .sum()
    };
    // The rows: 26 a game at Light and 80 at Hyperreal, the mild tornado's
    // aside.
    let light = storms(1);
    let hyperreal = storms(4);
    assert!(
        hyperreal > light * 2,
        "Hyperreal produced {hyperreal} storms against Light's {light}"
    );
}

#[cfg(any())]
fn every_disaster_covers_the_tile_count_its_hexes_column_ships() {
    let rules = crate::rules::Rules::embedded();
    // (disaster, severity, shipped Hexes)
    let expected: &[(&str, u8, u32)] = &[
        // HURRICANE_CAT_4 7, CAT_5 19.
        ("hurricane", 1, 7),
        ("hurricane", 2, 19),
        // BLIZZARD_SIGNIFICANT 7, CRIPPLING 19.
        ("blizzard", 1, 7),
        ("blizzard", 2, 19),
        // TORNADO_FAMILY is a single tile, TORNADO_OUTBREAK 3.
        ("tornado", 1, 1),
        ("tornado", 2, 3),
        // DUST_STORM_GRADIENT 3, HABOOB 7.
        ("dust_storm", 1, 3),
        ("dust_storm", 2, 7),
    ];
    for &(disaster, severity, hexes) in expected {
        assert_eq!(
            rules.disasters[disaster].hexes(severity),
            hexes,
            "{disaster} severity {severity}"
        );
    }
    // DROUGHT_MAJOR and _EXTREME are both 7, a tile and its ring.
    let drought = &rules.disasters["drought"];
    assert_eq!((drought.radius(1), drought.radius(2)), (1, 1));

    // Drought ships two levels, not three -- RANDOM_EVENT_DROUGHT_MAJOR at
    // Severity 0 and _EXTREME at Severity 1 -- and their Durations are 5 and
    // 10, where CIVVIS carried an invented third level running 8/12/16.
    assert_eq!(drought.severities, 2);
    assert_eq!(drought.duration(1), 5);
    assert_eq!(drought.duration(2), 10);

    // Every storm system ships Duration 3.
    for storm in ["hurricane", "blizzard", "tornado", "dust_storm"] {
        for severity in 1..=2 {
            assert_eq!(rules.disasters[storm].duration(severity), 3, "{storm}");
        }
    }
}

/// Every class of random disaster the ruleset ships.
const CLASSES: [&str; 9] = [
    "volcanic_eruption",
    "river_flood",
    "drought",
    "hurricane",
    "tornado",
    "blizzard",
    "dust_storm",
    "forest_fire",
    "jungle_fire",
];

/// Chaos Monkey's dial (operator 2026-11-25: "Here we can run civvis sims
/// with a very high frequency of natural disasters") multiplies how often
/// every class strikes and changes nothing else.
#[cfg(any())]
fn the_dial_multiplies_every_rate_and_at_one_is_the_shipped_game() {
    let mut game = quiet_game();
    game.map.tiles.get_mut(&land_tile(&game)).unwrap().feature = Some(crate::name!("vesuvius"));
    let river = land_tile(&game);
    game.map.tiles.get_mut(&river).unwrap().feature = Some(crate::name!("grassland_floodplains"));
    game.map.set_floodplains(vec![vec![river]]);
    game.players[0].explored.insert(river);
    assert_eq!(game.disaster_frequency(), super::DEFAULT_DISASTER_FREQUENCY);
    let shipped: Vec<f64> = CLASSES
        .iter()
        .map(|class| game.disaster_rate(class))
        .collect();
    assert!(shipped.iter().all(|rate| *rate > 0.0), "{shipped:?}");
    game.set_disaster_frequency(30.0);
    for (class, shipped) in CLASSES.iter().zip(&shipped) {
        assert_eq!(game.disaster_rate(class), shipped * 30.0, "{class}");
    }
    // It turns the wheel of the setting it stands on.
    game.disaster_intensity = 0;
    game.set_disaster_frequency(1.0);
    let minimal = game.disaster_rate("river_flood");
    game.set_disaster_frequency(30.0);
    assert_eq!(game.disaster_rate("river_flood"), minimal * 30.0);
}

/// At one the wheel turns once and stops on one disaster at most. The dial
/// buys more turns of it, and at nought there are none.
#[cfg(any())]
fn the_dial_is_how_often_the_wheel_turns() {
    let struck = |frequency: f64, turns: u32| {
        // A game this short fills the whole wheel with disasters.
        let mut game = Game::new_full(2, 30, 18, 4243, 5, 0, false);
        game.disaster_intensity = 4;
        game.set_disaster_frequency(frequency);
        let mut most = 0;
        for _ in 0..turns {
            let before: u32 = game.chronicle.disasters.events.values().sum();
            game.turn += 1;
            game.process_disasters(false);
            most = most.max(game.chronicle.disasters.events.values().sum::<u32>() - before);
        }
        most
    };
    assert_eq!(struck(1.0, 40), 1);
    assert_eq!(struck(0.0, 40), 0);
    assert!(struck(20.0, 10) > 5);
}

#[cfg(any())]
fn the_dial_is_held_between_nothing_and_its_limit() {
    let mut game = quiet_game();
    game.set_disaster_frequency(-5.0);
    assert_eq!(game.disaster_frequency(), 0.0);
    game.set_disaster_frequency(1.0e9);
    assert_eq!(game.disaster_frequency(), super::MAX_DISASTER_FREQUENCY);
    game.set_disaster_frequency(f64::NAN);
    assert_eq!(game.disaster_frequency(), super::DEFAULT_DISASTER_FREQUENCY);
}

/// What Chaos Monkey reads afterwards: what a disaster took, from whom.
#[cfg(any())]
fn the_census_counts_what_disasters_took_from_a_civilization() {
    let mut game = game_with_capitals();
    let capital = game.player_city_ids(0)[0];
    let center = game.cities[&capital].pos;
    game.cities.get_mut(&capital).unwrap().pop = 5;
    game.disaster_population_loss(capital, 2);
    assert_eq!(game.chronicle.disasters.losses[&0].citizens, 2);
    // A city never falls below one citizen, and only those lost are counted.
    game.disaster_population_loss(capital, 9);
    assert_eq!(game.cities[&capital].pop, 1);
    assert_eq!(game.chronicle.disasters.losses[&0].citizens, 4);

    // An improvement left pillaged is counted once, however often the
    // ground is struck again before anyone repairs it.
    let farm = game.cities[&capital]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != center && !game.rules.is_water(&game.map.tiles[position]))
        .expect("a capital owns land beside itself");
    game.map.tiles.get_mut(&farm).unwrap().improvement = Some(crate::name!("farm"));
    game.damage_disaster_tile(farm, 20);
    game.damage_disaster_tile(farm, 20);
    assert_eq!(game.chronicle.disasters.losses[&0].tiles, 1);
    // The other civilization lost nothing, so it has no row.
    assert!(!game.chronicle.disasters.losses.contains_key(&1));

    // A unit a disaster kills is its owner's loss.
    let warrior = game
        .player_unit_ids(1)
        .into_iter()
        .find(|unit| game.units[unit].kind == "warrior")
        .expect("each major starts with a warrior");
    let stands = game.units[&warrior].pos;
    game.damage_disaster_tile(stands, 1_000);
    assert_eq!(game.chronicle.disasters.losses[&1].units, 1);
}

#[cfg(any())]
fn a_save_carries_the_dial_only_when_it_was_turned() {
    let mut game = quiet_game();
    let shipped = serde_json::to_value(&game).unwrap();
    assert!(
        shipped.get("disaster_frequency").is_none(),
        "a world nobody turned the dial on saves as it always did"
    );
    game.set_disaster_frequency(30.0);
    let turned = serde_json::to_value(&game).unwrap();
    assert_eq!(turned["disaster_frequency"], 30.0);
    let restored: Game = serde_json::from_value(turned).unwrap();
    assert_eq!(restored.disaster_frequency(), 30.0);
    let restored: Game = serde_json::from_value(shipped).unwrap();
    assert_eq!(restored.disaster_frequency(), 1.0);
}

/// ★ A Category 4 hurricane harms only ships: its rows have
/// `UNIT_DAMAGE_NAVAL` and no `UNIT_DAMAGE_LAND`. A Category 5 wounds every
/// land unit it reaches by 40 to 60 HP. Both used to take a flat 30.
#[cfg(any())]
fn a_category_four_hurricane_spares_the_army_ashore() {
    let mut game = quiet_game();
    let spec = game.rules.disasters["hurricane"].clone();
    let land = *game
        .map
        .tiles
        .keys()
        .find(|position| {
            !game.rules.is_water(&game.map.tiles[*position]) && game.units_at(**position).is_empty()
        })
        .unwrap();
    let warrior = game.spawn_unit("warrior", 0, land);
    let hp = game.units[&warrior].hp;
    let mut rng = crate::rng::Rng::new(5);
    for _ in 0..20 {
        game.strike_disaster_tile("hurricane", land, &spec, 1, None, &mut rng);
    }
    assert_eq!(game.units[&warrior].hp, hp);
    game.strike_disaster_tile("hurricane", land, &spec, 2, None, &mut rng);
    let lost = hp - game.units[&warrior].hp;
    assert!((40..=60).contains(&lost), "lost {lost}");
}
