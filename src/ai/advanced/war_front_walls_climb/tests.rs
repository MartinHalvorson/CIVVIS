use super::*;
use crate::game::HostMenuEntry;
use crate::Pos;

// The fixtures below sit on the right side of each bar: a 12-turn quote over
// the cap, and a 0.8x enemy between the first tier's bar and the climb's.
const _: () = assert!(12.0 > WAR_FRONT_CLIMB_MAX_TURNS);
const _: () = assert!(0.8 >= super::super::walls_for_the_war_front::WAR_FRONT_RATIO);
const _: () = assert!(0.8 < WAR_FRONT_CLIMB_RATIO);

/// Our capital and a walled second city, a rival city to the east, at war,
/// one rival warrior seven tiles from the second city, and Castles known.
/// The host quotes Medieval Walls at `wall_turns`.
fn walled_front(at_war: bool, soldier: Pos, wall_turns: f64) -> (Game, u32, u32) {
    let mut game = Game::new_full(2, 48, 24, 4063, 650, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.clear_mirror_cities();
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    let capital = game.found_city_for(0, (12, 10), None);
    let front = game.found_city_for(0, (24, 10), None);
    game.found_city_for(1, (35, 10), None);
    {
        let city = game.cities.get_mut(&front).unwrap();
        city.pop = 4;
        city.buildings.push(crate::name!("walls"));
        city.wall_hp = 100;
    }
    game.current = 0;
    game.turn = 110;
    game.record_contact(0, 1);
    for tech in ["mining", "masonry", "construction", "castles"] {
        game.players[0].techs.insert(Name::new(tech));
    }
    Arc::make_mut(&mut game.observed_military_power).insert(0, 100.0);
    Arc::make_mut(&mut game.observed_military_power).insert(1, 250.0);
    if at_war {
        game.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
    }
    assert_eq!(game.is_at_war(0, 1), at_war);
    assert!(game.wdist(game.cities[&capital].pos, soldier) > WAR_FRONT_TILES);
    let unit = game.spawn_test_unit("warrior", 1, soldier);
    game.host_observed = Arc::new(game.wdisk((24, 10), 8).into_iter().collect());
    game.apply(
        0,
        &Action::Produce {
            city: front,
            item: builder(),
        },
    )
    .unwrap();
    quote(&mut game, front, &medieval(), wall_turns);
    quote(&mut game, front, &builder(), 6.0);
    (game, front, unit)
}

fn war_front() -> (Game, u32, u32) {
    walled_front(true, (31, 10), 5.0)
}

fn quote(game: &mut Game, city: u32, item: &Item, turns: f64) {
    Arc::make_mut(&mut game.host_buildable)
        .entry(city)
        .or_default()
        .insert(
            Game::production_block_key(item),
            HostMenuEntry {
                cost: None,
                turns: Some(turns),
            },
        );
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_war_front_walls_climb_the_tiers();
    ai
}

fn medieval() -> Item {
    Item::Building {
        building: crate::name!("medieval_walls"),
    }
}

fn builder() -> Item {
    Item::Unit {
        unit: crate::name!("builder"),
    }
}

fn head(game: &Game, city: u32) -> Option<&Item> {
    game.cities[&city].queue.first()
}

#[cfg(any())]
fn war_front_walls_climb_the_tiers_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "war-front-walls-climb-the-tiers",
        |ai| ai.war_front_walls_climb_the_tiers,
    );
}

/// A walled city on the war front raises Medieval Walls; off, and with only
/// `walls-for-the-war-front` on, nothing moves.
#[cfg(any())]
fn a_walled_city_on_the_war_front_raises_its_next_tier() {
    let (game, front, _) = war_front();
    assert_eq!(
        AdvancedAi::war_front_next_wall(&game, 0, front),
        Some(medieval())
    );

    let mut off = AdvancedAi::new();
    off.remember_war_front_sightings(&game, 0);
    let mut unarmed = game.clone();
    off.claim_war_front_next_wall(&mut unarmed, 0);
    assert_eq!(
        head(&unarmed, front),
        Some(&builder()),
        "off: nothing moves"
    );

    let mut first_tier_only = AdvancedAi::new();
    first_tier_only.enable_walls_for_the_war_front();
    first_tier_only.remember_war_front_sightings(&game, 0);
    let mut v1 = game.clone();
    first_tier_only.claim_walls_for_the_war_front(&mut v1, 0);
    first_tier_only.claim_war_front_next_wall(&mut v1, 0);
    assert_eq!(
        head(&v1, front),
        Some(&builder()),
        "the first-tier writer skips a walled city"
    );
    assert!(
        first_tier_only.war_front_sightings.is_empty(),
        "with the climb off a walled city's sightings are not recorded"
    );

    let mut ai = armed();
    ai.remember_war_front_sightings(&game, 0);
    assert!(ai.war_front_climb_threat(&game, 0, front).is_some());
    let mut on = game.clone();
    ai.claim_war_front_next_wall(&mut on, 0);
    assert_eq!(head(&on, front), Some(&medieval()));
}

#[cfg(any())]
fn the_top_of_the_ladder_is_renaissance_walls() {
    let (mut game, front, _) = war_front();
    game.players[0].techs.insert(crate::name!("siege_tactics"));
    {
        let city = game.cities.get_mut(&front).unwrap();
        city.buildings.push(crate::name!("medieval_walls"));
        city.wall_hp = 200;
    }
    let renaissance = Item::Building {
        building: crate::name!("renaissance_walls"),
    };
    quote(&mut game, front, &renaissance, 6.0);
    assert_eq!(
        AdvancedAi::war_front_next_wall(&game, 0, front),
        Some(renaissance.clone())
    );
    let mut ai = armed();
    ai.remember_war_front_sightings(&game, 0);
    ai.claim_war_front_next_wall(&mut game, 0);
    assert_eq!(head(&game, front), Some(&renaissance));
}

#[cfg(any())]
fn no_wall_no_tech_a_long_build_or_no_threat_moves_nothing() {
    let run = |mut game: Game, front: u32| {
        let mut ai = armed();
        ai.remember_war_front_sightings(&game, 0);
        ai.claim_war_front_next_wall(&mut game, 0);
        head(&game, front).cloned()
    };
    // Unwalled: the first tier is `walls-for-the-war-front`'s.
    let (mut game, front, _) = war_front();
    game.cities.get_mut(&front).unwrap().buildings.clear();
    assert_eq!(AdvancedAi::war_front_next_wall(&game, 0, front), None);
    assert_eq!(run(game, front), Some(builder()));
    // Damaged walls: the host builds no tier over them until they mend.
    let (mut game, front, _) = war_front();
    game.cities.get_mut(&front).unwrap().wall_hp = 60;
    assert_eq!(AdvancedAi::war_front_next_wall(&game, 0, front), None);
    assert_eq!(run(game, front), Some(builder()));
    // Castles unknown.
    let (mut game, front, _) = war_front();
    game.players[0].techs.remove(&crate::name!("castles"));
    assert_eq!(run(game, front), Some(builder()));
    // The host builds it in twelve turns.
    let (game, front, _) = walled_front(true, (31, 10), 12.0);
    assert_eq!(run(game, front), Some(builder()));
    // At peace.
    let (game, front, _) = walled_front(false, (31, 10), 5.0);
    assert_eq!(run(game, front), Some(builder()));
    // The soldier stands nine tiles off.
    let (game, front, _) = walled_front(true, (33, 10), 5.0);
    assert_eq!(run(game, front), Some(builder()));
    // The enemy fields 0.8x our power: enough for the first tier, not the
    // climb.
    let (mut game, front, _) = war_front();
    Arc::make_mut(&mut game.observed_military_power).insert(1, 80.0);
    assert_eq!(run(game, front), Some(builder()));
}

#[cfg(any())]
fn a_started_tier_finishes_past_the_cap_and_the_queue_rules_hold() {
    // Invested: finished even when the sighting is gone and the quote is long.
    let (mut game, front, unit) = walled_front(true, (31, 10), 12.0);
    game.remove_unit(unit);
    let key = Game::item_progress_key(&medieval());
    game.cities
        .get_mut(&front)
        .unwrap()
        .production_progress
        .insert(key, 40.0);
    let mut ai = armed();
    ai.remember_war_front_sightings(&game, 0);
    assert!(ai.war_front_climb_threat(&game, 0, front).is_none());
    ai.claim_war_front_next_wall(&mut game, 0);
    assert_eq!(head(&game, front), Some(&medieval()));

    // A land soldier within two turns of done keeps the queue.
    let (mut game, front, _) = war_front();
    let pike = Item::Unit {
        unit: crate::name!("spearman"),
    };
    game.players[0].techs.insert(crate::name!("bronze_working"));
    quote(&mut game, front, &pike, 1.5);
    game.apply(
        0,
        &Action::Produce {
            city: front,
            item: pike.clone(),
        },
    )
    .unwrap();
    let mut ai = armed();
    ai.remember_war_front_sightings(&game, 0);
    ai.claim_war_front_next_wall(&mut game, 0);
    assert_eq!(head(&game, front), Some(&pike));

    // A wall tier already at the head is left alone.
    let (mut game, front, _) = war_front();
    game.apply(
        0,
        &Action::Produce {
            city: front,
            item: medieval(),
        },
    )
    .unwrap();
    let before = game.cities[&front].queue.clone();
    let mut ai = armed();
    ai.remember_war_front_sightings(&game, 0);
    ai.claim_war_front_next_wall(&mut game, 0);
    assert_eq!(game.cities[&front].queue, before);
}
