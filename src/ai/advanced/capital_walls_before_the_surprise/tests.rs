use super::*;

/// Two majors who have met: our founded capital (population 4, idle), the
/// rival's city 9-12 tiles off, every unit removed, everything within nine
/// tiles of the capital in sight, and the rival at 2.5 times our power.
/// Returns the game and our capital.
fn watched() -> Option<(Game, u32)> {
    let mut game = Game::new_full(2, 32, 20, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")?;
    game.apply(0, &Action::FoundCity { unit: settler }).ok()?;
    for pid in [0, 1] {
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    let mut sites: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            (9..=12).contains(&game.wdist(**pos, home)) && !game.rules.is_water(tile)
        })
        .map(|(pos, _)| *pos)
        .collect();
    sites.sort();
    game.place_city(1, *sites.first()?, None);
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    let city = game.cities.get_mut(&capital).unwrap();
    city.pop = 4;
    city.queue.clear();
    game.turn = 30;
    game.host_observed = Arc::new(game.wdisk(home, 9).into_iter().collect());
    power(&mut game, 0, 100.0);
    power(&mut game, 1, 250.0);
    Some((game, capital))
}

fn power(game: &mut Game, pid: usize, value: f64) {
    Arc::make_mut(&mut game.observed_military_power).insert(pid, value);
}

/// A land tile exactly `gap` tiles from the capital not yet holding a unit.
fn ground(game: &Game, capital: u32, gap: i32) -> Pos {
    let home = game.cities[&capital].pos;
    let mut tiles: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            game.wdist(**pos, home) == gap
                && !game.rules.is_water(tile)
                && !game.units.values().any(|unit| unit.pos == **pos)
        })
        .map(|(pos, _)| *pos)
        .collect();
    tiles.sort();
    tiles[0]
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_capital_walls_before_the_surprise();
    ai
}

fn walls() -> Item {
    Item::Building {
        building: crate::name!("walls"),
    }
}

fn flat_watched_capital() -> (Game, u32) {
    let (mut game, capital) = watched().expect("fixture: watched capital");
    for position in game.map.tiles.keys().copied().collect::<Vec<_>>() {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    (game, capital)
}

fn native_wartime_wall_window() -> (Game, AdvancedAi, u32, Item) {
    let (mut game, capital) = flat_watched_capital();
    game.difficulty = "deity".into();
    game.game_speed = crate::setup::GameSpeed::Online;
    game.map_script = crate::setup::MapScript::Pangaea;
    game.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    game.at_war.insert((0, 1));
    game.turn = 163;
    power(&mut game, 0, 81.0);
    power(&mut game, 1, 2228.0);
    game.players[0].techs.insert(crate::name!("castles"));
    let city = game.cities.get_mut(&capital).unwrap();
    city.buildings.push(crate::name!("walls"));
    city.wall_hp = 100;
    Arc::make_mut(&mut game.observed_city_max_wall_hp).insert(capital, 100);
    let castle = Item::Building {
        building: crate::name!("medieval_walls"),
    };
    Arc::make_mut(&mut game.host_buildable)
        .entry(capital)
        .or_default()
        .insert(
            Game::production_block_key(&castle),
            crate::game::HostMenuEntry {
                cost: Some(110.0),
                turns: Some(4.0),
            },
        );
    let close = ground(&game, capital, 5);
    let visible = game.spawn_unit("modern_armor", 1, close);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_capital_walls_before_the_surprise();
    ai.remember_capital_watch_sightings(&game, 0);
    // The modern armor ducked out of sight on the turn the capital went idle.
    game.remove_unit(visible);
    game.turn += 1;
    (game, ai, capital, castle)
}

#[cfg(any())]
fn an_intact_native_capital_raises_its_quoted_next_tier_after_recent_war_contact() {
    let (mut game, ai, capital, castle) = native_wartime_wall_window();
    assert!(ai.capital_door_threat(&game, 0, capital).is_none());
    assert_eq!(
        ai.capital_walls_threat(&game, 0).map(|(rival, _)| rival),
        Some(1)
    );
    assert_eq!(
        ai.native_capital_next_wall(&game, 0, capital),
        Some(castle.clone())
    );
    ai.claim_capital_walls_before_the_surprise(&mut game, 0);
    assert_eq!(game.cities[&capital].queue, [castle.clone()]);
    assert!(ai.capital_walls_hold(&game, 0, capital, &castle));
}

#[cfg(any())]
fn missing_war_contact_real_offer_or_remaining_window_cannot_leapfrog_work() {
    for case in [
        "peace",
        "cold",
        "no offer",
        "damage",
        "different format",
        "late",
        "wrong profile",
    ] {
        let (mut game, mut ai, capital, _) = native_wartime_wall_window();
        match case {
            "peace" => game.at_war.clear(),
            "cold" => ai.capital_watch_sightings.clear(),
            "no offer" => Arc::make_mut(&mut game.host_buildable).clear(),
            "damage" => game.cities.get_mut(&capital).unwrap().wall_hp = 51,
            "different format" => game.victory_conditions.science = true,
            "late" => game.turn = game.max_turns - 3,
            "wrong profile" => game.difficulty = "immortal".into(),
            _ => unreachable!(),
        }
        assert!(
            ai.native_capital_next_wall(&game, 0, capital).is_none(),
            "{case}"
        );
    }
}

#[cfg(any())]
fn a_local_defender_already_about_to_finish_retains_its_turn() {
    let (mut game, ai, capital, _) = native_wartime_wall_window();
    let item = Item::Unit {
        unit: crate::name!("musketman"),
    };
    let paid = game.item_cost_for_city(0, capital, &item) - 0.01;
    let city = game.cities.get_mut(&capital).unwrap();
    city.queue = vec![item.clone()];
    city.production = paid;
    ai.claim_capital_walls_before_the_surprise(&mut game, 0);
    assert_eq!(game.cities[&capital].queue, [item]);
}

// The T9 Greece seat had a bigger empire army, but the two observed
// Cuirassiers five and six tiles from unwalled Bogotá were locally stronger.
fn native_column_below_capital_parity() -> (Game, u32, u32) {
    let (mut game, capital) = flat_watched_capital();
    power(&mut game, 0, 553.0);
    power(&mut game, 1, 471.0);
    Arc::make_mut(&mut game.observed_city_strength).insert(capital, 44.0);
    game.players[1]
        .observed_diplomatic_state
        .insert(0, "UNFRIENDLY".into());
    let first = ground(&game, capital, 5);
    let second = ground(&game, capital, CAPITAL_DOOR_TILES);
    game.spawn_unit("cuirassier", 1, first);
    let second = game.spawn_unit("cuirassier", 1, second);
    (game, capital, second)
}

#[cfg(any())]
fn an_unwalled_native_capital_prepares_for_the_stronger_local_column() {
    let (mut game, capital, _) = native_column_below_capital_parity();
    let mut ai = armed();
    ai.observe_turn_start_hostiles(&game, 0);
    assert!(ai.capital_watched_major_power(&game, 0).is_none());
    assert_eq!(
        ai.capital_walls_research_threat(&game, 0)
            .map(|(rival, ratio)| (rival, ratio < 1.0)),
        Some((1, true))
    );
    game.players[0].techs.insert(crate::name!("masonry"));
    let mut off = game.clone();
    AdvancedAi::new().claim_capital_walls_before_the_surprise(&mut off, 0);
    assert!(off.cities[&capital].queue.is_empty());
    ai.claim_capital_walls_before_the_surprise(&mut game, 0);
    assert_eq!(game.cities[&capital].queue.first(), Some(&walls()));
    assert!(ai.capital_walls_hold(&game, 0, capital, &walls()));
}

#[cfg(any())]
fn native_walls_need_an_unfriendly_column_that_outclasses_the_local_guard() {
    let (game, capital, second) = native_column_below_capital_parity();
    let ai = armed();
    let check = |case: &Game| assert!(ai.capital_walls_threat(case, 0).is_none());
    let mut lone = game.clone();
    lone.remove_unit(second);
    check(&lone);
    let mut no_attitude = game.clone();
    no_attitude.players[1].observed_diplomatic_state.clear();
    check(&no_attitude);
    let mut no_vision = game.clone();
    no_vision.host_observed = Arc::new([game.cities[&capital].pos].into_iter().collect());
    check(&no_vision);
    let mut strong_guard = game.clone();
    let home = strong_guard.cities[&capital].pos;
    strong_guard.spawn_unit("tank", 0, home);
    check(&strong_guard);
    let mut already_walled = game.clone();
    already_walled
        .cities
        .get_mut(&capital)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    check(&already_walled);
}

#[cfg(any())]
fn peacetime_staging_cannot_march_the_guard_out_of_the_watched_capital() {
    let (mut game, capital) = flat_watched_capital();
    let home = game.cities[&capital].pos;
    game.cities
        .get_mut(&capital)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    let guard = game.spawn_unit("bombard", 0, home);
    let far_guard = ground(&game, capital, 2);
    let outside = ground(&game, capital, 3);
    game.spawn_unit("musketman", 0, far_guard);
    game.spawn_unit("warrior", 0, outside);
    let first = ground(&game, capital, 5);
    let second = ground(&game, capital, 6);
    game.spawn_unit("warrior", 1, first);
    game.spawn_unit("warrior", 1, second);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(game.player_city_ids(1)[0]),
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: game.turn,
    };

    let mut stock = game.clone();
    assert_eq!(
        AdvancedAi::new().campaign_staging_step(&mut stock, 0, guard, &plan),
        Some(true),
        "without the watch a reachable staging ring takes the guard"
    );
    assert_ne!(stock.units[&guard].pos, home);
    let mut ai = armed();
    assert_eq!(
        ai.campaign_staging_step(&mut game, 0, guard, &plan),
        Some(false)
    );
    assert_eq!(game.units[&guard].pos, home);
    assert!(game.units[&guard].fortified);
}

#[cfg(any())]
fn the_watch_keeps_only_the_nearest_guards_while_the_rival_can_surprise_them() {
    let (mut game, capital) = flat_watched_capital();
    let home = game.cities[&capital].pos;
    let guard = game.spawn_unit("bombard", 0, home);
    let inner = ground(&game, capital, 1);
    let second = game.spawn_unit("musketman", 0, inner);
    let outer = ground(&game, capital, 2);
    let extra = game.spawn_unit("courser", 0, outer);
    // The represented three defenders raise our power above the base
    // fixture's observed floor. Keep this arm decisively outmatched.
    power(&mut game, 1, 500.0);
    let first = ground(&game, capital, 5);
    game.spawn_unit("warrior", 1, first);
    let ai = armed();
    assert_eq!(
        ai.capital_staging_garrison(&game, 0, guard),
        None,
        "one passer-by"
    );
    let another = ground(&game, capital, 6);
    game.spawn_unit("warrior", 1, another);
    assert_eq!(ai.capital_staging_garrison(&game, 0, guard), Some(capital));
    assert_eq!(ai.capital_staging_garrison(&game, 0, second), Some(capital));
    assert_eq!(
        ai.capital_staging_garrison(&game, 0, extra),
        None,
        "surplus can march"
    );

    for state in ["weak", "war", "friend", "unseen"] {
        let mut released = game.clone();
        match state {
            "weak" => power(&mut released, 1, 150.0),
            "war" => {
                released.at_war.insert((0, 1));
            }
            "friend" => {
                let until = released.turn + 10;
                released.players[0].friends_until.insert(1, until);
            }
            "unseen" => {
                released.host_observed = Arc::new([home].into_iter().collect());
            }
            _ => unreachable!(),
        }
        assert_eq!(
            ai.capital_staging_garrison(&released, 0, guard),
            None,
            "{state}"
        );
    }
}

/// War must neither erase a recent approach warning nor prevent a new
/// sighting from arming walls before the original capital takes damage.
#[cfg(any())]
fn the_capital_watch_keeps_its_wall_claim_during_war() {
    for seen_before_war in [false, true] {
        let (mut game, capital) = watched().expect("fixture: watched capital");
        game.players[0].techs.insert(crate::name!("masonry"));
        let at = ground(&game, capital, 5);
        game.spawn_unit("warrior", 1, at);
        let builder = Item::Unit {
            unit: crate::name!("builder"),
        };
        game.apply(
            0,
            &Action::Produce {
                city: capital,
                item: builder.clone(),
            },
        )
        .unwrap();
        let mut ai = armed();
        if seen_before_war {
            ai.observe_turn_start_hostiles(&game, 0);
        }
        game.at_war.insert((0, 1));
        game.at_war.insert((1, 0));
        if !seen_before_war {
            ai.observe_turn_start_hostiles(&game, 0);
        }
        assert_eq!(game.cities[&capital].hp, CITY_MAX_HP);
        assert_eq!(game.city_max_wall_hp(&game.cities[&capital]), 0);
        assert!(ai.capital_walls_threat(&game, 0).is_some());

        let mut off = game.clone();
        AdvancedAi::new().claim_capital_walls_before_the_surprise(&mut off, 0);
        assert_eq!(off.cities[&capital].queue.first(), Some(&builder));

        let mut weaker = game.clone();
        power(&mut weaker, 1, 150.0);
        ai.claim_capital_walls_before_the_surprise(&mut weaker, 0);
        assert_eq!(weaker.cities[&capital].queue.first(), Some(&builder));

        ai.claim_capital_walls_before_the_surprise(&mut game, 0);
        assert_eq!(game.cities[&capital].queue.first(), Some(&walls()));
        assert!(ai.capital_walls_hold(&game, 0, capital, &walls()));
    }
}

/// The research leg: a rival soldier seen within eight tiles at 2.5 times
/// our power puts Masonry next; off, at 1.5 times, past the window, or with
/// Masonry known, it does not.
#[cfg(any())]
fn a_stronger_neighbour_seen_near_the_capital_puts_masonry_next() {
    let Some((mut game, capital)) = watched() else {
        panic!("fixture: two majors with a capital each");
    };
    let at = ground(&game, capital, CAPITAL_WATCH_TILES);
    game.spawn_unit("warrior", 1, at);
    let masonry = Some(crate::name!("masonry"));

    let mut stock = AdvancedAi::new();
    stock.observe_turn_start_hostiles(&game, 0);
    assert!(
        stock.capital_watch_sightings.is_empty(),
        "off: nothing remembered"
    );
    let plan = stock.assess(&game, 0);
    assert_ne!(
        stock.defensive_walls_research_goal(&game, 0, &plan),
        masonry
    );

    let mut ai = armed();
    ai.observe_turn_start_hostiles(&game, 0);
    assert_eq!(ai.capital_watch_sightings.get(&1), Some(&game.turn));
    let plan = ai.assess(&game, 0);
    assert_eq!(ai.defensive_walls_research_goal(&game, 0, &plan), masonry);

    let mut level = game.clone();
    power(&mut level, 1, 150.0);
    assert_ne!(
        ai.defensive_walls_research_goal(&level, 0, &plan),
        masonry,
        "1.5x: no"
    );

    let mut later = game.clone();
    later.turn += later.standard_duration(CAPITAL_WATCH_STANDARD) + 1;
    assert_ne!(
        ai.defensive_walls_research_goal(&later, 0, &plan),
        masonry,
        "stale sighting"
    );

    let mut known = game.clone();
    known.players[0].techs.insert(crate::name!("masonry"));
    assert_ne!(ai.defensive_walls_research_goal(&known, 0, &plan), masonry);

    let mut far = game.clone();
    let unit = far.units.values().find(|unit| unit.owner == 1).unwrap().id;
    far.remove_unit(unit);
    let beyond = ground(&far, capital, CAPITAL_WATCH_TILES + 1);
    far.spawn_unit("warrior", 1, beyond);
    let mut fresh = armed();
    fresh.observe_turn_start_hostiles(&far, 0);
    assert!(
        fresh.capital_watch_sightings.is_empty(),
        "nine tiles off: not at our door"
    );
}

/// The walls leg: with Masonry the capital's queue goes to its Walls and
/// they hold over the Builder; a started wall finishes after the sighting goes stale; a
/// Settler two turns from done finishes first; off, nothing moves.
#[cfg(any())]
fn the_capital_takes_its_walls_and_finishes_them() {
    let Some((mut game, capital)) = watched() else {
        panic!("fixture: two majors with a capital each");
    };
    game.players[0].techs.insert(crate::name!("masonry"));
    assert!(
        game.can_produce(0, capital, &walls()),
        "fixture: walls are buildable"
    );
    let at = ground(&game, capital, 5);
    game.spawn_unit("warrior", 1, at);
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    game.apply(
        0,
        &Action::Produce {
            city: capital,
            item: builder.clone(),
        },
    )
    .unwrap();

    let stock = AdvancedAi::new();
    let mut off = game.clone();
    stock.claim_capital_walls_before_the_surprise(&mut off, 0);
    assert_eq!(
        off.cities[&capital].queue.first(),
        Some(&builder),
        "off: no claim"
    );

    let mut ai = armed();
    ai.base.journal = crate::reasoning::Journal::recording();
    ai.observe_turn_start_hostiles(&game, 0);
    let mut on = game.clone();
    ai.claim_capital_walls_before_the_surprise(&mut on, 0);
    assert_eq!(on.cities[&capital].queue.first(), Some(&walls()));
    assert!(ai.capital_walls_hold(&on, 0, capital, &walls()));
    let thoughts = ai.journal().since(0).thoughts;
    assert!(
        thoughts
            .iter()
            .any(|thought| thought.detail.contains("capital-walls-before-the-surprise")),
        "the fire is journalled"
    );

    let mut stale = on.clone();
    stale.turn += stale.standard_duration(CAPITAL_WATCH_STANDARD) + 1;
    assert!(
        !ai.capital_walls_hold(&stale, 0, capital, &walls()),
        "an unstarted wall lapses with the sighting"
    );
    stale.cities.get_mut(&capital).unwrap().production = 5.0;
    assert!(
        ai.capital_walls_hold(&stale, 0, capital, &walls()),
        "a started wall finishes"
    );

    let mut settling = game.clone();
    let settler = Item::Unit {
        unit: crate::name!("settler"),
    };
    settling
        .apply(
            0,
            &Action::Produce {
                city: capital,
                item: settler.clone(),
            },
        )
        .unwrap();
    let production = settling.city_yields(capital).production.max(0.1);
    let cost = settling.item_cost_for_city(0, capital, &settler);
    settling.cities.get_mut(&capital).unwrap().production = cost - 1.5 * production;
    ai.claim_capital_walls_before_the_surprise(&mut settling, 0);
    assert_eq!(
        settling.cities[&capital].queue.first(),
        Some(&settler),
        "a Settler within two turns finishes first"
    );
    settling.cities.get_mut(&capital).unwrap().production = 0.0;
    ai.claim_capital_walls_before_the_surprise(&mut settling, 0);
    assert_eq!(settling.cities[&capital].queue.first(), Some(&walls()));
}

/// The defender leg: two rival soldiers within six tiles and no garrison
/// buy one land defender above the reserve; with no Gold, and no Masonry,
/// the capital trains one instead; with two of ours beside it, nothing.
#[cfg(any())]
fn the_door_signal_buys_or_trains_a_defender() {
    let Some((mut game, capital)) = watched() else {
        panic!("fixture: two majors with a capital each");
    };
    for _ in 0..CAPITAL_DOOR_UNITS {
        let at = ground(&game, capital, 4);
        game.spawn_unit("warrior", 1, at);
    }
    let ours = |game: &Game| game.player_unit_ids(0).len();

    let stock = AdvancedAi::new();
    let mut off = game.clone();
    off.players[0].gold = 500.0;
    assert!(
        !stock.capital_garrison_purchase(&mut off, 0),
        "off: no purchase"
    );

    let mut ai = armed();
    ai.base.journal = crate::reasoning::Journal::recording();
    let mut rich = game.clone();
    rich.players[0].gold = 500.0;
    assert!(
        ai.capital_garrison_purchase(&mut rich, 0),
        "a defender is bought"
    );
    assert_eq!(ours(&rich), 1);
    assert!(rich.players[0].gold < 500.0);
    let bought = rich.units.values().find(|unit| unit.owner == 0).unwrap();
    assert_ne!(
        rich.rules.units[bought.kind].promotion_class, "recon",
        "a soldier, never a Scout"
    );

    let mut poor = game.clone();
    poor.players[0].gold = 0.0;
    assert!(
        !ai.capital_garrison_purchase(&mut poor, 0),
        "no Gold, no purchase"
    );
    ai.claim_capital_walls_before_the_surprise(&mut poor, 0);
    assert!(
        matches!(
            poor.cities[&capital].queue.first(),
            Some(Item::Unit { unit }) if poor.rules.units[unit].class == "military"
        ),
        "without Masonry the capital trains the defender"
    );

    let mut held = game.clone();
    held.players[0].gold = 500.0;
    let home = held.cities[&capital].pos;
    held.spawn_unit("warrior", 0, home);
    let beside = ground(&held, capital, 1);
    held.spawn_unit("warrior", 0, beside);
    assert!(
        !ai.capital_garrison_purchase(&mut held, 0),
        "two of ours: nothing"
    );

    let mut topped = game.clone();
    topped.players[0].gold = 500.0;
    let beside = ground(&topped, capital, 1);
    topped.spawn_unit("slinger", 0, beside);
    assert!(
        ai.capital_garrison_purchase(&mut topped, 0),
        "one of ours: a second is bought"
    );
    ai.claim_capital_walls_before_the_surprise(&mut topped, 0);
    assert!(
        topped.cities[&capital].queue.is_empty(),
        "the bought defender fills the garrison; none is trained the same turn: {:?}",
        topped.cities[&capital].queue.first()
    );

    let mut lone = game.clone();
    lone.players[0].gold = 500.0;
    let first = lone.units.values().find(|unit| unit.owner == 1).unwrap().id;
    lone.remove_unit(first);
    assert!(
        !ai.capital_garrison_purchase(&mut lone, 0),
        "one soldier: no door signal"
    );
}

fn native_denounced_duel() -> (Game, u32, AdvancedAi) {
    let (mut game, capital) = flat_watched_capital();
    game.turn = 152;
    game.difficulty = "deity".into();
    game.game_speed = crate::setup::GameSpeed::Online;
    game.map_script = crate::setup::MapScript::Pangaea;
    game.victory_conditions.domination = true;
    game.victory_conditions.score = true;
    game.victory_conditions.science = false;
    game.victory_conditions.culture = false;
    game.victory_conditions.religious = false;
    game.victory_conditions.diplomatic = false;
    game.players[0].civ = "Ottomans".into();
    game.players[0].government = Some("monarchy".into());
    game.players[0].gold = 174.0;
    game.players[0].faith = 276.0;
    game.players[0].techs.insert(crate::name!("gunpowder"));
    game.players[0]
        .strategic_resources
        .insert(crate::name!("niter"), 12.0);
    // The native Faith unlock came from the Grand Master's Chapel in
    // Ankara, not the capital and not the government.
    let ankara_at = ground(&game, capital, 4);
    let ankara = game.place_city(0, ankara_at, Some("Ankara".into()));
    let plaza_at = game.cities[&ankara]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| *pos != ankara_at)
        .unwrap();
    let plaza = crate::name!("government_plaza");
    let city = game.cities.get_mut(&ankara).unwrap();
    city.districts.insert(plaza, plaza_at);
    city.buildings.push(crate::name!("grand_masters_chapel"));
    game.map.tiles.get_mut(&plaza_at).unwrap().district = Some(plaza);
    game.players[1]
        .observed_diplomatic_state
        .insert(0, "DENOUNCED".into());
    Arc::make_mut(&mut game.observed_city_strength).insert(capital, 78.0);
    power(&mut game, 0, 1114.0);
    power(&mut game, 1, 3098.0);
    Arc::make_mut(&mut game.host_purchasable).insert(
        capital,
        BTreeMap::from([
            (
                "unit:janissary".into(),
                crate::game::HostPurchaseEntry {
                    gold: None,
                    faith: Some(120.0),
                },
            ),
            (
                "unit:horseman".into(),
                crate::game::HostPurchaseEntry {
                    gold: Some(160.0),
                    faith: Some(80.0),
                },
            ),
            (
                "unit:crossbowman".into(),
                crate::game::HostPurchaseEntry {
                    gold: None,
                    faith: Some(180.0),
                },
            ),
            (
                "unit:skirmisher".into(),
                crate::game::HostPurchaseEntry {
                    gold: None,
                    faith: Some(150.0),
                },
            ),
        ]),
    );
    let mut ai = armed();
    ai.victory_target = Some(VictoryTarget::Domination);
    (game, capital, ai)
}

#[cfg(any())]
fn a_denounced_duel_converts_the_capitals_native_faith_quote_into_one_defender() {
    let (mut game, capital, ai) = native_denounced_duel();
    let near = ground(&game, capital, 2);
    game.spawn_unit("crossbowman", 0, near);
    assert!(ai.capital_garrison_purchase(&mut game, 0));
    let guard = AdvancedAi::native_capital_ready_guard(&game, 0, capital).unwrap();
    assert_eq!(game.units[&guard].kind, "janissary");
    assert_eq!(game.units[&guard].pos, game.cities[&capital].pos);
    assert_eq!(game.players[0].faith, 156.0);
    assert_eq!(game.players[0].gold, 174.0);
    assert!(!ai.capital_garrison_purchase(&mut game, 0), "no repeat buy");
    assert_eq!(
        ai.capital_staging_garrison(&game, 0, guard),
        Some(capital),
        "the forecast guard is not sent to the rally"
    );
    game.at_war.extend([(1, 0), (0, 1)]);
    assert_eq!(
        ai.capital_staging_garrison(&game, 0, guard),
        None,
        "the wartime defense planner takes over"
    );
}

#[cfg(any())]
fn the_extra_purchase_needs_the_native_offer_and_the_exact_duel_warning() {
    let (original, capital, ai) = native_denounced_duel();
    let variants: [fn(&mut Game, u32); 7] = [
        |g, _| {
            g.players[1]
                .observed_diplomatic_state
                .insert(0, "UNFRIENDLY".into());
        },
        |g, _| {
            g.at_war.extend([(1, 0), (0, 1)]);
        },
        |g, _| power(g, 1, 2500.0),
        |g, _| g.victory_conditions.religious = true,
        |g, _| g.difficulty = "immortal".into(),
        |g, cap| {
            Arc::make_mut(&mut g.host_purchasable).remove(&cap);
        },
        |g, _| g.players[0].faith = 119.0,
    ];
    for (i, vary) in variants.into_iter().enumerate() {
        let mut game = original.clone();
        vary(&mut game, capital);
        assert!(!ai.capital_garrison_purchase(&mut game, 0), "variant {i}");
    }
    let mut unwatched = original.clone();
    assert!(!AdvancedAi::new().capital_garrison_purchase(&mut unwatched, 0));
    let mut occupied = original;
    let near = ground(&occupied, capital, 1);
    occupied.spawn_unit("janissary", 0, near);
    assert!(!ai.capital_garrison_purchase(&mut occupied, 0));
}

fn native_robot_purchase_window() -> (Game, AdvancedAi, u32) {
    let (mut game, ai, capital, _) = native_wartime_wall_window();
    game.turn = 169;
    game.players[0].gold = 573.0;
    game.players[0]
        .techs
        .extend([crate::name!("castles"), crate::name!("chemistry")]);
    game.players[0]
        .strategic_resources
        .insert(crate::name!("horses"), 25.0);
    Arc::make_mut(&mut game.observed_city_strength).insert(capital, 89.0);
    Arc::make_mut(&mut game.host_buildable).insert(
        capital,
        BTreeMap::from([
            (
                "unit:courser".into(),
                crate::game::HostMenuEntry {
                    cost: Some(100.0),
                    turns: Some(3.0),
                },
            ),
            (
                "unit:at_crew".into(),
                crate::game::HostMenuEntry {
                    cost: Some(200.0),
                    turns: Some(3.0),
                },
            ),
        ]),
    );
    Arc::make_mut(&mut game.host_purchasable).insert(
        capital,
        BTreeMap::from([(
            "unit:courser".into(),
            crate::game::HostPurchaseEntry {
                gold: Some(400.0),
                faith: None,
            },
        )]),
    );
    for gap in [1, 2, 6] {
        let at = ground(&game, capital, gap);
        game.spawn_unit("giant_death_robot", 1, at);
    }
    (game, ai, capital)
}

#[cfg(any())]
fn uruk_keeps_its_gold_when_the_quoted_courser_is_below_its_wartime_line() {
    let (late, ai, capital) = native_robot_purchase_window();
    for (turn, defense, train_turns, cash) in [(165, 75.0, 4.0, 738.0), (169, 89.0, 3.0, 573.0)] {
        let mut game = late.clone();
        game.turn = turn;
        game.players[0].gold = cash;
        Arc::make_mut(&mut game.observed_city_strength).insert(capital, defense);
        Arc::make_mut(&mut game.host_buildable)
            .get_mut(&capital)
            .unwrap()
            .get_mut("unit:at_crew")
            .unwrap()
            .turns = Some(train_turns);
        assert!(ai.capital_door_threat(&game, 0, capital).is_some());
        assert_eq!(
            AdvancedAi::capital_defender_for_sale(&game, 0, capital, 0.0, 0.0),
            Some((400.0, crate::name!("courser"))),
            "without the local floor the original host quote is admissible"
        );
        assert_eq!(
            ai.native_capital_purchase_power_floor(&game, 0, capital, 1),
            Some(if turn == 165 { 50.0 } else { 60.0 })
        );
        assert!(!ai.capital_garrison_purchase(&mut game, 0));
        assert_eq!(game.players[0].gold, cash);
        assert!(game.player_unit_ids(0).is_empty());
    }
}

#[cfg(any())]
fn uruk_still_buys_a_payable_contemporary_quote() {
    let (mut game, ai, capital) = native_robot_purchase_window();
    game.players[0].gold = 800.0;
    Arc::make_mut(&mut game.host_purchasable)
        .get_mut(&capital)
        .unwrap()
        .insert(
            "unit:at_crew".into(),
            crate::game::HostPurchaseEntry {
                gold: Some(530.0),
                faith: None,
            },
        );
    assert!(ai.capital_garrison_purchase(&mut game, 0));
    assert_eq!(game.units[&game.player_unit_ids(0)[0]].kind, "at_crew");
    assert_eq!(game.players[0].gold, 270.0);
}

#[cfg(any())]
fn the_wartime_floor_does_not_block_the_only_known_defender_without_its_native_evidence() {
    let (original, ai, capital) = native_robot_purchase_window();
    let variants: [fn(&mut Game, u32); 6] = [
        |g, _| g.at_war.clear(),
        |g, _| g.victory_conditions.science = true,
        |g, _| g.host_observed = Arc::default(),
        |g, cap| {
            Arc::make_mut(&mut g.observed_city_strength).remove(&cap);
        },
        |g, cap| {
            Arc::make_mut(&mut g.host_buildable)
                .get_mut(&cap)
                .unwrap()
                .remove("unit:at_crew");
        },
        |g, cap| {
            Arc::make_mut(&mut g.host_buildable)
                .get_mut(&cap)
                .unwrap()
                .get_mut("unit:at_crew")
                .unwrap()
                .turns = Some(5.0);
        },
    ];
    for (i, vary) in variants.into_iter().enumerate() {
        let mut game = original.clone();
        vary(&mut game, capital);
        assert_eq!(
            ai.native_capital_purchase_power_floor(&game, 0, capital, 1),
            None,
            "variant {i}"
        );
        assert!(
            ai.capital_garrison_purchase(&mut game, 0),
            "variant {i} keeps the current fallback"
        );
        assert_eq!(game.units[&game.player_unit_ids(0)[0]].kind, "courser");
    }
}

/// `stalled-conquest-takes-science` moves a quiet duel to Score, and a seat
/// dealt a victory this lobby lacks holds no live target. The capital still
/// decides the game.
#[cfg(any())]
fn a_denouncing_rival_is_read_whatever_the_seat_aims_at() {
    let (g, _, mut ai) = native_denounced_duel();
    for target in [
        Some(VictoryTarget::Score),
        Some(VictoryTarget::Science),
        None,
    ] {
        ai.victory_target = target;
        assert!(
            ai.native_duel_denounced_capital_rival(&g, 0).is_some(),
            "{target:?}"
        );
    }
}

#[cfg(any())]
fn capital_door_defender_holds_tracks_active_door_threat_and_garrison() {
    let (mut game, capital) = flat_watched_capital();
    let warrior = Item::Unit {
        unit: crate::name!("warrior"),
    };
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    let ai = armed();
    assert!(
        !ai.capital_door_defender_holds(&game, 0, capital, &warrior),
        "calm capital without visible rival soldiers at the door does not hold"
    );

    let p1 = ground(&game, capital, 4);
    game.spawn_test_unit("warrior", 1, p1);
    let p2 = ground(&game, capital, 5);
    game.spawn_test_unit("warrior", 1, p2);
    assert!(
        ai.capital_door_defender_holds(&game, 0, capital, &warrior),
        "land defender at the original capital holds when two stronger rival soldiers stand at the door"
    );
    assert!(
        !ai.capital_door_defender_holds(&game, 0, capital, &monument),
        "non-military buildings are not held as door defenders"
    );
    assert!(
        !AdvancedAi::new().capital_door_defender_holds(&game, 0, capital, &warrior),
        "inert when capital-walls-before-the-surprise is off"
    );

    let g1 = ground(&game, capital, 1);
    game.spawn_test_unit("warrior", 0, g1);
    let g2 = ground(&game, capital, 2);
    game.spawn_test_unit("warrior", 0, g2);
    assert!(
        !ai.capital_door_defender_holds(&game, 0, capital, &warrior),
        "releases once local capital garrison reaches CAPITAL_GARRISON"
    );
}
