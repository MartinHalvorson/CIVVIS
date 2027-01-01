//! The final war's doctrine: no defensive plan, a larger army, every idle
//! city arming, and none of it outside a world played on to its last civ.

use super::*;
use crate::game::{install_test_district, PlayOnMode};

/// Two founded capitals, every unit removed, seat 0 to move, at war.
fn two_capitals_at_war() -> Game {
    let mut game = Game::new_full(2, 30, 18, 7_221, 300, 0, false);
    for pid in 0..2 {
        game.current = pid;
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.current = 0;
    game.turn = 200;
    game.at_war.insert((0, 1));
    game
}

/// "Last civ standing" on a decided world: only the survivor can win now.
fn play_to_the_last_civ(game: &mut Game) {
    game.winner = Some(1);
    game.victory_type = Some("score".to_string());
    assert!(game.play_on(PlayOnMode::LastCivStanding));
    assert!(game.plays_to_the_last_civ());
    game.current = 0;
}

/// Five hostile soldiers three tiles from seat 0's capital, in its sight,
/// with its own four tanks nine tiles away: the shipped Recovery fixture.
fn besiege_the_capital(game: &mut Game) -> u32 {
    let home = game.player_city_ids(0)[0];
    let home_pos = game.cities[&home].pos;
    let intruder_pos = game
        .wdisk(home_pos, 6)
        .into_iter()
        .find(|position| game.wdist(*position, home_pos) == 3 && game.city_at(*position).is_none())
        .unwrap();
    let observer_pos = game
        .nbrs(intruder_pos)
        .into_iter()
        .find(|position| {
            *position != home_pos
                && game.city_at(*position).is_none()
                && game.unit_ids_at(*position).is_empty()
        })
        .unwrap();
    let far_pos = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| game.wdist(*position, home_pos) >= 9 && game.city_at(*position).is_none())
        .unwrap();
    for position in [intruder_pos, observer_pos, far_pos] {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    game.spawn_test_unit("scout", 0, observer_pos);
    for _ in 0..4 {
        game.spawn_test_unit("modern_armor", 0, far_pos);
    }
    game.spawn_test_unit("warrior", 1, intruder_pos);
    for _ in 0..4 {
        game.spawn_test_unit("modern_armor", 1, intruder_pos);
    }
    home
}

#[test]
fn a_threatened_seat_keeps_attacking_in_the_final_war() {
    let mut game = two_capitals_at_war();
    let home = besiege_the_capital(&mut game);
    let mut ai = AdvancedAi::new();
    let ordinary = ai.assess(&game, 0);
    assert_eq!(ordinary.strategy, GrandStrategy::Recovery);
    assert_eq!(ordinary.threatened_city, Some(home));

    play_to_the_last_civ(&mut game);
    ai.plays_for_the_last_civ(&game, 0);
    let last = ai.assess(&game, 0);
    assert_ne!(
        last.strategy,
        GrandStrategy::Recovery,
        "there is no later to recover for"
    );
    assert_eq!(
        last.threatened_city,
        Some(home),
        "the threat is still named, so the board still defends the city"
    );
}

#[test]
fn the_final_war_wants_a_larger_army_while_the_treasury_carries_it() {
    let mut game = two_capitals_at_war();
    let ai = AdvancedAi::new();
    assert_eq!(
        ai.final_war_army_target(&game, 0, 3, 6),
        6,
        "an ordinary war keeps the shipped target"
    );
    play_to_the_last_civ(&mut game);
    game.players[0].gold = 0.0;
    game.players[0].gold_per_turn = 5.0;
    assert_eq!(
        ai.final_war_army_target(&game, 0, 3, 6),
        3 * FINAL_WAR_BODIES_PER_CITY
    );
    assert_eq!(
        ai.final_war_army_target(&game, 0, 1, 9),
        9,
        "never under the shipped target"
    );
    game.players[0].gold_per_turn = -5.0;
    game.players[0].gold = 5.0 * FINAL_WAR_DEFICIT_RUNWAY - 1.0;
    assert_eq!(
        ai.final_war_army_target(&game, 0, 3, 6),
        6,
        "a deficit the treasury cannot carry stops the arming"
    );
    game.players[0].gold = 5.0 * FINAL_WAR_DEFICIT_RUNWAY;
    assert_eq!(
        ai.final_war_army_target(&game, 0, 3, 6),
        3 * FINAL_WAR_BODIES_PER_CITY,
        "a treasury with the runway carries it"
    );
}

#[test]
fn an_idle_city_trains_a_soldier_only_in_the_final_war() {
    let mut game = two_capitals_at_war();
    let home = game.player_city_ids(0)[0];
    let mut ai = AdvancedAi::new();
    let plan = ai.assess(&game, 0);
    game.cities.get_mut(&home).unwrap().queue.clear();
    ai.arm_for_the_final_war(&mut game, 0, &plan);
    assert!(
        game.cities[&home].queue.is_empty(),
        "an ordinary war leaves the queue to the governors"
    );

    play_to_the_last_civ(&mut game);
    ai.plays_for_the_last_civ(&game, 0);
    let plan = ai.assess(&game, 0);
    game.cities.get_mut(&home).unwrap().queue.clear();
    game.players[0].gold_per_turn = 5.0;
    ai.arm_for_the_final_war(&mut game, 0, &plan);
    let head = game.cities[&home].queue.first().cloned();
    assert!(
        matches!(&head, Some(Item::Unit { unit }) if game.rules.units[unit].class == "military"),
        "the idle capital trains a soldier, got {head:?}"
    );

    // A queue already at work is not interrupted.
    let busy = game.cities[&home].queue.len();
    ai.arm_for_the_final_war(&mut game, 0, &plan);
    assert_eq!(game.cities[&home].queue.len(), busy);

    // Nor is anything started on a deficit the treasury cannot carry.
    game.cities.get_mut(&home).unwrap().queue.clear();
    game.players[0].gold = 0.0;
    game.players[0].gold_per_turn = -5.0;
    ai.arm_for_the_final_war(&mut game, 0, &plan);
    assert!(game.cities[&home].queue.is_empty());
}

/// Three civilizations on open ground: ours, a rival city five tiles away
/// and another rival's at least fourteen away.
fn three_civs_on_open_ground() -> (Game, u32, u32) {
    let mut game = Game::new_full(3, 40, 24, 7_222, 300, 0, false);
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    let mut tiles: Vec<Pos> = game.map.tiles.keys().copied().collect();
    tiles.sort_unstable();
    let home = tiles[tiles.len() / 2];
    let near = tiles
        .iter()
        .copied()
        .find(|pos| game.wdist(*pos, home) == 5)
        .expect("a tile five from home");
    let far = tiles
        .iter()
        .copied()
        .find(|pos| game.wdist(*pos, home) >= 14 && game.wdist(*pos, near) >= 10)
        .expect("a tile far from both");
    game.found_city_for(0, home, None);
    let near_city = game.found_city_for(1, near, None);
    let far_city = game.found_city_for(2, far, None);
    game.current = 0;
    game.turn = 200;
    for pair in [(0, 1), (0, 2), (1, 2)] {
        game.at_war.insert(pair);
    }
    (game, near_city, far_city)
}

#[test]
fn the_final_war_aims_at_the_nearest_rival_city_and_stays_on_it() {
    let (mut game, near_city, far_city) = three_civs_on_open_ground();
    let mut ai = AdvancedAi::new();
    assert_eq!(
        ai.final_war_objective(&game, 0),
        None,
        "an ordinary war keeps the planner's own target"
    );

    play_to_the_last_civ(&mut game);
    ai.plays_for_the_last_civ(&game, 0);
    assert_eq!(ai.final_war_objective(&game, 0), Some((1, near_city)));
    let plan = ai.assess(&game, 0);
    assert_eq!(plan.strategy, GrandStrategy::Conquest);
    assert_eq!(
        (plan.target_player, plan.target_city),
        (Some(1), Some(near_city)),
        "the plan aims where the objective says"
    );

    // A slightly nearer city does not pull a campaign off its objective;
    // a fresh plan with no objective takes the nearer one.
    let home = game.cities[&game.player_city_ids(0)[0]].pos;
    let nearer = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|pos| {
            game.wdist(*pos, home) == 3
                && game
                    .cities
                    .values()
                    .all(|city| game.wdist(city.pos, *pos) >= 3)
        })
        .expect("a tile three from home");
    let nearer_city = game.found_city_for(2, nearer, None);
    ai.plan = Some(plan);
    assert_eq!(ai.final_war_objective(&game, 0), Some((1, near_city)));
    ai.plan = None;
    assert_eq!(ai.final_war_objective(&game, 0), Some((2, nearer_city)));

    // A city that falls to us is no objective: the next nearest is.
    game.cities.get_mut(&nearer_city).unwrap().owner = 0;
    game.cities.get_mut(&near_city).unwrap().owner = 0;
    assert_eq!(ai.final_war_objective(&game, 0), Some((2, far_city)));
}

/// With no rival civilization left the cities still to take are the city-
/// states' and the Free Cities', and the war aims at those.
#[test]
fn the_final_war_goes_on_to_the_cities_no_civ_holds() {
    let (mut game, near_city, far_city) = three_civs_on_open_ground();
    game.players[1].is_minor = true;
    game.at_war.clear();
    play_to_the_last_civ(&mut game);
    let mut ai = AdvancedAi::new();
    ai.plays_for_the_last_civ(&game, 0);
    game.cities.get_mut(&far_city).unwrap().owner = 0;
    game.players[2].alive = false;
    assert_eq!(game.last_side_standing(), None, "a city-state holds a city");
    assert_eq!(ai.final_war_objective(&game, 0), Some((1, near_city)));
    let plan = ai.assess(&game, 0);
    assert_eq!(
        (plan.target_player, plan.target_city),
        (Some(1), Some(near_city))
    );

    let free = game
        .players
        .iter()
        .find(|player| player.is_free_city)
        .expect("a seat for the Free Cities")
        .id;
    game.players[free].alive = true;
    game.cities.get_mut(&near_city).unwrap().owner = free;
    game.players[1].alive = false;
    assert_eq!(game.last_side_standing(), None, "the Free Cities hold it");
    assert_eq!(ai.final_war_objective(&game, 0), Some((free, near_city)));
}

/// Seat 0 with a silo, one nuclear device and a tank `gap` tiles from the
/// rival city five tiles from home, in a world played to its last civ.
fn armed_beside_a_rival(gap: i32) -> (Game, u32, u32) {
    let (mut game, near_city, _) = three_civs_on_open_ground();
    play_to_the_last_civ(&mut game);
    let home_city = game.player_city_ids(0)[0];
    game.install_test_silo(home_city);
    game.players[0]
        .counters
        .insert("project_effect:nuclear_devices".to_string(), 1);
    game.players[0].gold_per_turn = 50.0;
    let near = game.cities[&near_city].pos;
    for pos in game.wdisk(near, 6) {
        game.players[0].explored.insert(pos);
    }
    let post = game
        .wdisk(near, gap)
        .into_iter()
        .find(|pos| game.wdist(*pos, near) == gap && game.city_at(*pos).is_none())
        .unwrap();
    let tank = game.spawn_test_unit("modern_armor", 0, post);
    game.units.get_mut(&tank).unwrap().moves_left = 4.0;
    let city = game.cities.get_mut(&near_city).unwrap();
    city.pop = 8;
    city.wall_hp = 100;
    (game, near_city, tank)
}

/// The strikes asked for alone are those on the list of everything, and a target is in
/// reach of the launchers where a platform can be named for it.
#[test]
fn strikes_asked_for_alone_are_those_of_the_whole_list() {
    let (mut game, near_city, _) = armed_beside_a_rival(3);
    let listed = |game: &Game| {
        let mut all = game.legal_actions(0);
        all.retain(|action| matches!(action, Action::WmdStrike { .. }));
        all
    };
    assert!(!listed(&game).is_empty());
    assert_eq!(game.legal_nuclear_strikes(0), listed(&game));

    let post = game.cities[&near_city].pos;
    game.spawn_test_unit("nuclear_submarine", 0, post);
    for thermonuclear in [false, true] {
        let launchers = game.wmd_launchers(0, thermonuclear);
        assert_eq!(launchers.len(), 2, "the silo and the submarine");
        let tiles = game.map.tiles.keys().copied();
        let (near, far): (Vec<Pos>, Vec<Pos>) =
            tiles.partition(|pos| game.wmd_can_reach(&launchers, *pos, thermonuclear));
        assert!(!near.is_empty() && !far.is_empty());
        let platforms = |pos: &Pos| game.wmd_platforms(0, None, *pos, thermonuclear);
        assert!(near.iter().all(|pos| !platforms(pos).is_empty()));
        assert!(far.iter().all(|pos| platforms(pos).is_empty()));
    }

    game.cities.get_mut(&near_city).unwrap().owner = 0;
    game.cities.get_mut(&near_city).unwrap().captured_from = Some(1);
    assert!(listed(&game).is_empty() && game.legal_nuclear_strikes(0).is_empty());
}

#[test]
fn a_strike_opens_a_city_and_the_nearest_soldier_walks_in() {
    let (mut game, near_city, tank) = armed_beside_a_rival(3);
    let mut ai = AdvancedAi::new();
    ai.plays_for_the_last_civ(&game, 0);
    let plan = ai.assess(&game, 0);
    ai.advanced_wmd_strikes(&mut game, 0, &plan);
    assert_eq!(
        game.players[0].counters["project_effect:nuclear_devices"], 0,
        "a soldier stands by to take the city, so the device is spent on it"
    );
    assert_eq!(game.cities[&near_city].hp, 0);
    assert_eq!(game.cities[&near_city].owner, 1);

    let ordered = ai.final_war_walk_in(&mut game, 0, &BTreeSet::new());
    assert!(ordered.contains(&tank));
    assert!(
        game.cities
            .get(&near_city)
            .is_none_or(|city| city.owner == 0),
        "the tank crosses the fallout and takes the emptied city in one turn"
    );
}

#[test]
fn a_soldier_half_dead_of_fallout_still_walks_into_the_city_beside_it() {
    let (mut game, near_city, _) = armed_beside_a_rival(5);
    let near = game.cities[&near_city].pos;
    let city = game.cities.get_mut(&near_city).unwrap();
    city.hp = 0;
    city.wall_hp = 0;
    for pos in game.wdisk(near, 1) {
        game.map.tiles.get_mut(&pos).unwrap().fallout_until = game.turn + 10;
    }
    let beside = game.nbrs(near)[0];
    let tank = game.spawn_test_unit("modern_armor", 0, beside);
    let unit = game.units.get_mut(&tank).unwrap();
    unit.hp = Game::FALLOUT_UNIT_DAMAGE;
    unit.moves_left = 4.0;
    let mut ai = AdvancedAi::new();
    ai.final_war_walk_in(&mut game, 0, &BTreeSet::new());
    assert!(game
        .cities
        .get(&near_city)
        .is_none_or(|city| city.owner == 0));
}

#[test]
fn a_device_is_not_spent_on_our_own_army() {
    let (mut game, near_city, _) = armed_beside_a_rival(3);
    let near = game.cities[&near_city].pos;
    for pos in game.nbrs(near) {
        game.spawn_test_unit("modern_armor", 0, pos);
    }
    let mut ai = AdvancedAi::new();
    ai.plays_for_the_last_civ(&game, 0);
    let plan = ai.assess(&game, 0);
    ai.advanced_wmd_strikes(&mut game, 0, &plan);
    assert_eq!(
        game.players[0].counters["project_effect:nuclear_devices"], 1,
        "six tanks in the blast cost more than the city is worth"
    );
}

#[test]
fn an_open_city_calls_nobody_in_an_ordinary_war() {
    let (mut game, near_city, _) = three_civs_on_open_ground();
    let near = game.cities[&near_city].pos;
    let beside = game.nbrs(near)[0];
    game.spawn_test_unit("modern_armor", 0, beside);
    let city = game.cities.get_mut(&near_city).unwrap();
    city.hp = 0;
    city.wall_hp = 0;
    let mut ai = AdvancedAi::new();
    assert!(ai
        .final_war_walk_in(&mut game, 0, &BTreeSet::new())
        .is_empty());
    assert!(ai
        .final_war_march(&mut game, 0, &BTreeSet::new())
        .is_empty());
    assert_eq!(game.cities[&near_city].owner, 1);
}

#[test]
fn soldiers_the_war_left_behind_march_and_the_front_is_left_alone() {
    let (mut game, near_city, far_city) = three_civs_on_open_ground();
    play_to_the_last_civ(&mut game);
    // One rival city left, so there is ground more than fourteen tiles away.
    game.cities.get_mut(&near_city).unwrap().owner = 0;
    let target = game.cities[&far_city].pos;
    game.players[0].explored.insert(target);
    let at = |game: &Game, wanted: std::ops::RangeInclusive<i32>| {
        let mut tiles: Vec<Pos> = game.map.tiles.keys().copied().collect();
        tiles.sort_unstable();
        tiles
            .into_iter()
            .find(|pos| {
                wanted.contains(&game.wdist(*pos, target))
                    && game.city_at(*pos).is_none()
                    && game.unit_ids_at(*pos).is_empty()
            })
            .unwrap()
    };
    let rear_post = at(&game, 16..=19);
    let rear = game.spawn_test_unit("modern_armor", 0, rear_post);
    let front_post = at(&game, 8..=10);
    let front = game.spawn_test_unit("modern_armor", 0, front_post);
    for tank in [rear, front] {
        game.units.get_mut(&tank).unwrap().moves_left = 4.0;
    }
    let mut ai = AdvancedAi::new();
    ai.plays_for_the_last_civ(&game, 0);
    let ordered = ai.final_war_march(&mut game, 0, &BTreeSet::new());
    assert_eq!(ordered, BTreeSet::from([rear]));
    assert!(game.wdist(game.units[&rear].pos, target) < game.wdist(rear_post, target));
    assert_eq!(game.units[&front].pos, front_post);
}

/// Seat 0 with one tank six or more tiles from the last city it does not own,
/// which it cannot see, and the tank's id.
fn a_tank_and_a_city_out_of_sight() -> (Game, u32, u32) {
    let (mut game, near_city, far_city) = three_civs_on_open_ground();
    play_to_the_last_civ(&mut game);
    game.cities.get_mut(&near_city).unwrap().owner = 0;
    let target = game.cities[&far_city].pos;
    let mut tiles: Vec<Pos> = game.map.tiles.keys().copied().collect();
    tiles.sort_unstable();
    let post = tiles
        .into_iter()
        .find(|pos| {
            (6..=9).contains(&game.wdist(*pos, target))
                && game.city_at(*pos).is_none()
                && game.unit_ids_at(*pos).is_empty()
        })
        .unwrap();
    let tank = game.spawn_test_unit("modern_armor", 0, post);
    game.units.get_mut(&tank).unwrap().moves_left = 4.0;
    (game, tank, far_city)
}

#[test]
fn a_city_remembered_under_a_dead_civ_is_looked_at_while_a_rival_lives() {
    let (mut game, tank, far_city) = a_tank_and_a_city_out_of_sight();
    let target = game.cities[&far_city].pos;
    let gap = game.wdist(game.units[&tank].pos, target);
    // Its owner died, so somebody else holds it now and nobody has seen who.
    let owner = game.cities[&far_city].owner;
    game.players[owner].alive = false;
    let mut ai = AdvancedAi::new();
    ai.plays_for_the_last_civ(&game, 0);
    let mut over = game.clone();
    let ordered = ai.final_war_march(&mut game, 0, &BTreeSet::new());
    assert_eq!(ordered, BTreeSet::from([tank]));
    assert!(game.wdist(game.units[&tank].pos, target) < gap);

    // With no rival left alive there is nobody to look for.
    for pid in 1..over.players.len() {
        over.players[pid].alive = false;
    }
    assert!(ai
        .final_war_march(&mut over, 0, &BTreeSet::new())
        .is_empty());
}

#[test]
fn a_rival_nobody_has_found_is_searched_for() {
    let (mut game, tank, far_city) = a_tank_and_a_city_out_of_sight();
    // The view a seat plays on leaves out a city it has never seen.
    game.cities.remove(&far_city);
    let post = game.units[&tank].pos;
    let mut ai = AdvancedAi::new();
    ai.plays_for_the_last_civ(&game, 0);
    let ordered = ai.final_war_march(&mut game, 0, &BTreeSet::new());
    assert_eq!(ordered, BTreeSet::from([tank]));
    assert_ne!(game.units[&tank].pos, post);
}

/// Seat 0's capital able to run every nuclear project.
fn nuclear_capital() -> (Game, u32, AdvancedAi) {
    let mut game = two_capitals_at_war();
    play_to_the_last_civ(&mut game);
    let home = game.player_city_ids(0)[0];
    install_test_district(&mut game, home, "industrial_zone");
    let techs: Vec<_> = game.rules.techs.keys().copied().collect();
    game.players[0].techs.extend(techs);
    // No submarines, so the silo below is the only launcher there is.
    game.players[0]
        .techs
        .remove(&crate::name!("telecommunications"));
    let city = game.cities.get_mut(&home).unwrap();
    city.pop = 12;
    city.queue.clear();
    game.players[0].gold = 500.0;
    game.players[0].gold_per_turn = 60.0;
    // `Project_ResourceCosts`: 10 for a nuclear device, 20 for a thermonuclear.
    game.players[0]
        .strategic_resources
        .insert(crate::name!("uranium"), 50.0);
    let mut ai = AdvancedAi::new();
    ai.plays_for_the_last_civ(&game, 0);
    (game, home, ai)
}

fn project_head(game: &Game, city: u32) -> Option<String> {
    match game.cities[&city].queue.first() {
        Some(Item::Project { project }) => Some(project.to_string()),
        _ => None,
    }
}

#[test]
fn the_final_war_builds_the_bomb_and_then_devices_it_can_launch() {
    let (mut game, home, ai) = nuclear_capital();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: game.turn,
    };
    // The Manhattan Project takes the city from peacetime work.
    let grants = Item::Project {
        project: crate::name!("campus_research_grants"),
    };
    game.cities.get_mut(&home).unwrap().queue = vec![grants.clone()];
    ai.final_war_has_the_last_word(&mut game, 0, &plan);
    assert_eq!(
        project_head(&game, home).as_deref(),
        Some("manhattan_project")
    );

    // With the bomb but nothing to launch it, no device is started.
    game.players[0]
        .science_projects
        .insert("manhattan_project".to_string());
    game.cities.get_mut(&home).unwrap().queue = vec![grants.clone()];
    ai.final_war_has_the_last_word(&mut game, 0, &plan);
    let head = project_head(&game, home);
    assert!(
        head.is_none(),
        "a device nobody can fire is only upkeep, got {head:?}"
    );

    game.install_test_silo(home);
    game.cities.get_mut(&home).unwrap().queue = vec![grants.clone()];
    // Nor without the Uranium it starts with: the city trains soldiers.
    let mut dry = game.clone();
    dry.players[0]
        .strategic_resources
        .insert(crate::name!("uranium"), 9.0);
    ai.final_war_has_the_last_word(&mut dry, 0, &plan);
    assert!(
        matches!(dry.cities[&home].queue.first(), Some(Item::Unit { unit })
            if dry.rules.units[unit].class == "military"),
        "got {:?}",
        dry.cities[&home].queue.first()
    );
    ai.final_war_has_the_last_word(&mut game, 0, &plan);
    let head = project_head(&game, home).unwrap_or_default();
    assert!(head.starts_with("build_"), "got {head:?}");

    // A full stockpile sends the city back to soldiers.
    game.players[0]
        .science_projects
        .insert("operation_ivy".to_string());
    game.players[0].counters.insert(
        "project_effect:nuclear_devices".to_string(),
        arsenal::FINAL_WAR_STOCKPILE,
    );
    ai.final_war_has_the_last_word(&mut game, 0, &plan);
    assert!(
        matches!(game.cities[&home].queue.first(), Some(Item::Unit { unit })
            if game.rules.units[unit].class == "military"),
        "got {:?}",
        game.cities[&home].queue.first()
    );
}

#[test]
fn a_device_the_treasury_cannot_carry_is_not_built() {
    let (mut game, home, ai) = nuclear_capital();
    let plan = ai.assess(&game, 0);
    game.players[0]
        .science_projects
        .insert("manhattan_project".to_string());
    game.install_test_silo(home);
    game.players[0]
        .counters
        .insert("project_effect:nuclear_devices".to_string(), 1);
    game.players[0].gold = 0.0;
    game.players[0].gold_per_turn = -5.0;
    ai.final_war_has_the_last_word(&mut game, 0, &plan);
    assert_eq!(project_head(&game, home), None);
}

#[test]
fn the_final_war_researches_the_bomber_and_the_bomb_first() {
    let mut game = two_capitals_at_war();
    let ai = AdvancedAi::new();
    assert_eq!(ai.final_war_tech_bonus(&game, 0, "advanced_flight"), 0.0);
    play_to_the_last_civ(&mut game);
    let order = [
        "advanced_flight",
        "nuclear_fission",
        "stealth_technology",
        "telecommunications",
        "nuclear_fusion",
    ];
    for (at, tech) in order.iter().enumerate() {
        assert!(
            ai.final_war_tech_bonus(&game, 0, tech) > 0.0,
            "{tech} is next"
        );
        if at + 1 < order.len() {
            assert_eq!(
                ai.final_war_tech_bonus(&game, 0, "nuclear_fusion"),
                0.0,
                "the first bomb comes before the second"
            );
        }
        let tech = Name::new(tech);
        game.players[0].techs.insert(tech);
    }
}

/// Uranium under a tile of the capital's, dug when `mined`, and the tile.
fn uranium_at_home(game: &mut Game, home: u32, mined: bool) -> Pos {
    let center = game.cities[&home].pos;
    let pos = game
        .nbrs(center)
        .into_iter()
        .find(|pos| game.cities[&home].owned_tiles.contains(pos))
        .unwrap();
    let tile = game.map.tiles.get_mut(&pos).unwrap();
    tile.terrain = crate::name!("grassland");
    tile.feature = None;
    tile.hills = false;
    tile.district = None;
    tile.resource = Some(crate::name!("uranium"));
    tile.improvement = mined.then(|| crate::name!("mine"));
    tile.pillaged = false;
    pos
}

#[test]
fn nobody_leaves_the_final_war() {
    let mut game = two_capitals_at_war();
    besiege_the_capital(&mut game);
    play_to_the_last_civ(&mut game);
    let mut ais = [AdvancedAi::new(), AdvancedAi::new()];
    for _ in 0..12 {
        if game.is_finished() {
            break;
        }
        let pid = game.current;
        ais[pid].take_turn(&mut game, pid);
        assert!(game.is_at_war(0, 1));
        assert!(
            game.pending_deals.is_empty(),
            "nothing is offered to a rival only one of us outlives"
        );
        assert_eq!(
            ais[pid].victory_target,
            Some(VictoryTarget::Domination),
            "no lane but conquest is left"
        );
        if !game.is_finished() && game.current == pid {
            game.apply(pid, &Action::EndTurn).unwrap();
        }
    }
}

#[test]
fn a_robot_that_eats_the_bomb_is_neither_built_nor_kept() {
    let (mut game, home, ai) = nuclear_capital();
    uranium_at_home(&mut game, home, true);
    let robot = Item::Unit {
        unit: crate::name!("giant_death_robot"),
    };
    let income = game.strategic_resource_rate(0, "uranium");
    assert!(income > 0.0, "the mine is worked");
    assert!(ai.final_war_keeps_the_uranium(&game, 0, &robot));

    let center = game.cities[&home].pos;
    let standing = game.spawn_test_unit("giant_death_robot", 0, center);
    game.players[0]
        .science_projects
        .insert("manhattan_project".to_string());
    ai.final_war_scraps_the_robots(&mut game, 0);
    assert!(
        game.units.contains_key(&standing),
        "it fights while the stock lasts"
    );
    game.players[0]
        .strategic_resources
        .insert(crate::name!("uranium"), 0.0);
    ai.final_war_scraps_the_robots(&mut game, 0);
    assert!(!game.units.contains_key(&standing));
}

#[test]
fn a_few_submarines_launch_every_device() {
    let (mut game, home, ai) = nuclear_capital();
    let boat = Item::Unit {
        unit: crate::name!("nuclear_submarine"),
    };
    assert!(!ai.final_war_keeps_the_uranium(&game, 0, &boat));
    let center = game.cities[&home].pos;
    for _ in 0..arsenal::FINAL_WAR_CARRIERS {
        game.spawn_test_unit("nuclear_submarine", 0, center);
    }
    assert!(ai.final_war_keeps_the_uranium(&game, 0, &boat));
}

#[test]
fn a_builder_digs_the_uranium_first() {
    let (mut game, home, ai) = nuclear_capital();
    let deposit = uranium_at_home(&mut game, home, false);
    assert_eq!(AdvancedAi::final_war_builder_city(&game, 0), Some(home));
    let builder = game.spawn_test_unit("builder", 0, deposit);
    game.units.get_mut(&builder).unwrap().moves_left = 2.0;
    assert_eq!(
        AdvancedAi::final_war_builder_city(&game, 0),
        None,
        "one Builder is enough for one deposit"
    );
    assert_eq!(ai.final_war_builder_step(&mut game, 0, builder), Some(true));
    assert_eq!(
        game.map.tiles[&deposit].improvement,
        Some(crate::name!("mine"))
    );
}

#[test]
fn a_device_waits_for_soldiers_who_can_follow_it() {
    let (mut game, near_city, tank) = armed_beside_a_rival(3);
    let home = game.cities[&game.player_city_ids(0)[0]].pos;
    let near = game.cities[&near_city].pos;
    let away = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|pos| {
            game.wdist(*pos, near) >= 18
                && game.wdist(*pos, home) >= 2
                && game.city_at(*pos).is_none()
        })
        .unwrap();
    game.remove_unit(tank);
    game.spawn_test_unit("modern_armor", 0, away);
    let mut ai = AdvancedAi::new();
    ai.plays_for_the_last_civ(&game, 0);
    let plan = ai.assess(&game, 0);
    ai.advanced_wmd_strikes(&mut game, 0, &plan);
    assert_eq!(
        game.players[0].counters["project_effect:nuclear_devices"], 1,
        "the city would heal before anybody came"
    );
}

#[test]
fn the_wing_strikes_one_city_together() {
    let (mut game, near_city, _) = armed_beside_a_rival(3);
    let home_city = game.player_city_ids(0)[0];
    let home = game.cities[&home_city].pos;
    let near = game.cities[&near_city].pos;
    let beside = game.nbrs(near)[0];
    game.spawn_test_unit("scout", 0, beside);
    let mut wing = Vec::new();
    for _ in 0..2 {
        let plane = game.spawn_test_unit("bomber", 0, home);
        let unit = game.units.get_mut(&plane).unwrap();
        unit.moves_left = 4.0;
        wing.push(plane);
    }
    let before = game.cities[&near_city].wall_hp + game.cities[&near_city].hp;
    let mut ai = AdvancedAi::new();
    ai.plays_for_the_last_civ(&game, 0);
    let ordered = ai.final_war_bombing(&mut game, 0, &BTreeSet::new());
    assert_eq!(ordered, wing.into_iter().collect::<BTreeSet<_>>());
    let after = game.cities[&near_city].wall_hp + game.cities[&near_city].hp;
    assert!(after < before, "{before} health before and {after} after");
}

#[test]
fn a_seat_with_metal_builds_the_wing() {
    let (mut game, home, ai) = nuclear_capital();
    let offered = [
        Item::Unit {
            unit: crate::name!("bomber"),
        },
        Item::Building {
            building: crate::name!("hangar"),
        },
    ];
    install_test_district(&mut game, home, "aerodrome");
    assert_eq!(
        ai.final_war_wing_item(&game, 0, home, &offered),
        None,
        "no metal, no wing"
    );
    game.players[0]
        .strategic_resources
        .insert(crate::name!("aluminum"), 60.0);
    assert_eq!(
        ai.final_war_wing_item(&game, 0, home, &offered).as_ref(),
        Some(&offered[0])
    );
}

/// The world of `three_civs_on_open_ground` played to its last civ, with a
/// wall of mountains round the rival city nearest home, two tiles out, and in
/// it one bay under cliffs, which is where anybody can see in. Seat 2 is gone
/// if `alone`, and seat 1 a city-state.
fn a_city_behind_mountains(alone: bool) -> (Game, u32, u32, AdvancedAi) {
    let (mut game, near_city, far_city) = three_civs_on_open_ground();
    let near = game.cities[&near_city].pos;
    for pos in game.wdisk(near, 2) {
        if game.wdist(near, pos) == 2 {
            game.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("mountain");
        }
    }
    let bay = (near.0 - 2, near.1);
    game.map.tiles.get_mut(&bay).unwrap().terrain = crate::name!("coast");
    for shore in game.nbrs(bay) {
        game.map
            .set_cliff_edge(bay, shore, game.wdist(near, shore) == 1);
    }
    if alone {
        game.players[1].is_minor = true;
        // The world opens this war itself once seat 2 has fallen.
        game.at_war.clear();
        game.at_war.insert((0, 1));
    }
    play_to_the_last_civ(&mut game);
    if alone {
        game.cities.get_mut(&far_city).unwrap().owner = 0;
        game.players[2].alive = false;
    }
    for pos in game.map.tiles.keys().copied().collect::<Vec<_>>() {
        game.players[0].explored.insert(pos);
    }
    for tech in ["robotics", "cybernetics"] {
        game.players[0].techs.insert(Name::new(tech));
    }
    let mut ai = AdvancedAi::new();
    ai.plays_for_the_last_civ(&game, 0);
    (game, near_city, far_city, ai)
}

#[test]
fn a_robot_jumps_into_the_city_no_soldier_can_reach() {
    let (mut game, city, _, mut ai) = a_city_behind_mountains(true);
    let target = game.cities[&city].pos;
    let sealed = AdvancedAi::final_war_sealed_cities(&game, 0);
    assert_eq!(sealed.len(), 1);
    assert_eq!((sealed[0].id, sealed[0].pos), (city, target));
    assert_eq!(sealed[0].ground.len(), 7, "the city and its ring");

    // The robot is worth the uranium it burns, until one stands.
    let item = Item::Unit {
        unit: crate::name!("giant_death_robot"),
    };
    assert!(AdvancedAi::final_war_wants_a_robot(&game, 0));
    assert!(!ai.final_war_keeps_the_uranium(&game, 0, &item));
    let robot = game.spawn_test_unit("giant_death_robot", 0, (target.0 - 6, target.1));
    assert!(!AdvancedAi::final_war_wants_a_robot(&game, 0));
    assert!(ai.final_war_keeps_the_uranium(&game, 0, &item));

    // It walks up to where it sees the ground, jumps, and takes the city.
    for turn in 0..6 {
        let fresh = game.unit_max_moves(robot);
        let unit = game.units.get_mut(&robot).unwrap();
        (unit.moves_left, unit.attacks_left) = (fresh, 1);
        let walled = turn < 3;
        let open = game.cities.get_mut(&city).unwrap();
        (open.wall_hp, open.hp) = if walled { (50, 200) } else { (0, 1) };
        let ordered = ai.final_war_jump_in(&mut game, 0, &BTreeSet::new());
        assert!(ordered.contains(&robot), "turn {turn}");
        let here = game.units[&robot].pos;
        assert!(turn < 3 || game.wdist(here, target) <= 1, "{here:?}");
        if game.cities[&city].owner == 0 {
            break;
        }
    }
    assert_eq!(game.cities[&city].owner, 0);
}

#[test]
fn a_sealed_city_waits_while_others_are_open() {
    let (game, near_city, far_city, ai) = a_city_behind_mountains(false);
    let near = game.cities[&near_city].pos;
    assert!(AdvancedAi::sealed_ground(&game, 0, near).is_some());
    assert_eq!(
        ai.final_war_objective(&game, 0),
        Some((2, far_city)),
        "the army goes where it can walk"
    );
    assert!(AdvancedAi::final_war_sealed_cities(&game, 0).is_empty());
    assert!(!AdvancedAi::final_war_wants_a_robot(&game, 0));
}

#[test]
fn an_encampment_shuts_the_pass_until_it_falls() {
    let (mut game, city, _, _) = a_city_behind_mountains(true);
    let target = game.cities[&city].pos;
    let pass = game
        .wdisk(target, 2)
        .into_iter()
        .find(|pos| game.map.tiles[pos].terrain == "mountain")
        .unwrap();
    game.map.tiles.get_mut(&pass).unwrap().terrain = crate::name!("grassland");
    assert!(AdvancedAi::sealed_ground(&game, 0, target).is_none());

    let tile = game.map.tiles.get_mut(&pass).unwrap();
    (tile.district, tile.owner_city) = (Some(crate::name!("encampment")), Some(city));
    let holder = game.cities.get_mut(&city).unwrap();
    holder.districts.insert(crate::name!("encampment"), pass);
    holder.encampment_hp = 100;
    assert!(AdvancedAi::sealed_ground(&game, 0, target).is_some());
    game.cities.get_mut(&city).unwrap().encampment_pillaged = true;
    assert!(AdvancedAi::sealed_ground(&game, 0, target).is_none());
}

#[test]
fn a_broke_survivor_pays_for_the_rest_of_the_war_with_its_cities() {
    let (mut game, home, ai) = nuclear_capital();
    install_test_district(&mut game, home, "commercial_hub");
    let head = |game: &Game| game.cities[&home].queue.first().cloned();
    let market = Item::Building {
        building: crate::name!("market"),
    };
    let investment = Item::Project {
        project: crate::name!("commercial_hub_investment"),
    };
    (game.players[0].gold, game.players[0].gold_per_turn) = (0.0, -300.0);
    assert!(ai.final_war_pays_its_way(&mut game, 0).is_empty());
    assert_eq!(
        head(&game),
        None,
        "a rival still lives: the war comes first"
    );

    // With no rival left: what earns for good, for a debt no project covers.
    game.players[1].is_minor = true;
    assert!(ai.final_war_pays_its_way(&mut game, 0).contains(&home));
    assert_eq!(head(&game), Some(market));

    let trade = ["market", "bank", "stock_exchange"].map(Name::new);
    let city = game.cities.get_mut(&home).unwrap();
    city.queue.clear();
    city.buildings.extend(trade);
    ai.final_war_pays_its_way(&mut game, 0);
    assert_eq!(head(&game), Some(investment));

    let city = game.cities.get_mut(&home).unwrap();
    city.queue.clear();
    city.pillaged_buildings.insert(crate::name!("bank"));
    ai.final_war_pays_its_way(&mut game, 0);
    assert!(
        matches!(head(&game), Some(Item::Repair { repair, .. }) if repair == "bank"),
        "a ruined Bank charges its upkeep and earns nothing"
    );

    // A seat that is not in debt goes on arming.
    game.cities.get_mut(&home).unwrap().queue.clear();
    game.players[0].gold_per_turn = 5.0;
    assert!(ai.final_war_pays_its_way(&mut game, 0).is_empty());
}
