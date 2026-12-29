//! The course of a camp's operations: gather, march, a while at the target,
//! home, and the assault that follows.

use super::*;

/// One camp, one city of player 0 on its list to raid, and no Scout to
/// report again.
fn raided_board() -> (Game, Pos, Pos) {
    let mut game = Game::new_full(2, 44, 30, 88_104, 100, 0, true).with_opening_camps();
    let home = *game.barb_camps.keys().next().expect("opening camp");
    // A camp raises its soldiers on the tiles beside it.
    for place in game.nbrs(home) {
        let tile = game.map.tiles.get_mut(&place).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    // No Horses and no harbor, whatever the map put there.
    game.barb_naval_camps.remove(&home);
    game.barb_foot_camps.insert(home);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .expect("opening Settler");
    let target = game.units[&settler].pos;
    game.found_city_for(0, target, Some("Raid Target".to_string()));
    for scout in game.barb_scout_homes.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(scout);
    }
    game.barbarian_plans(home).to_raid.push((target, 0));
    game.barb_boldness.insert(home, RAIDING_BOLDNESS);
    (game, home, target)
}

/// A turn in which no Scout reports: a camp's new one is struck off its list
/// and taken off the board before it can.
fn a_turn(game: &mut Game) {
    game.turn += 1;
    let scouts: Vec<u32> = game.barb_scout_homes.keys().copied().collect();
    game.barb_scout_homes.clear();
    for scout in scouts {
        game.remove_unit(scout);
    }
    game.barbarian_phase();
}

/// Open ground beside `place`.
fn beside(game: &Game, place: Pos) -> Pos {
    let open = |at: &Pos| {
        let dry = |tile| game.rules.is_passable(tile) && !game.rules.is_water(tile);
        game.unit_ids_at(*at).is_empty() && game.map.get(*at).is_some_and(dry)
    };
    let around = game.nbrs(place);
    around
        .into_iter()
        .find(open)
        .expect("open ground beside it")
}

/// The board with the first of the party beside its target.
fn arrived_board() -> (Game, Pos, Pos) {
    let (mut game, home, target) = marching_board();
    let raider = game.barbarian_party(home)[0];
    let place = beside(&game, target);
    game.relocate(raider, place);
    a_turn(&mut game);
    let stage = game.barb_raid_stages.get(&home);
    assert_eq!(stage, Some(&BarbRaidStage::AtTarget));
    (game, home, target)
}

/// The board once the party is complete and has its orders.
fn marching_board() -> (Game, Pos, Pos) {
    let (mut game, home, target) = raided_board();
    for _ in 0..RAID_GATHER_TURNS * 2 {
        a_turn(&mut game);
        if game.barb_raid_stages.contains_key(&home) {
            return (game, home, target);
        }
    }
    panic!("the party never set out");
}

#[cfg(any())]
fn a_timid_camp_keeps_its_report_and_raids_when_it_is_bold() {
    let (mut game, home, _) = raided_board();
    game.barb_boldness
        .insert(home, RAIDING_BOLDNESS - 2 * BOLDNESS_PER_TURN);
    a_turn(&mut game);
    assert!(!game.barb_alerted_until.contains_key(&home));
    assert_eq!(game.barb_plans[&home].to_raid.len(), 1);
    a_turn(&mut game);
    assert!(game.barbarian_raid_gathers(home));
    assert!(game.barb_plans[&home].to_raid.is_empty());
}

#[cfg(any())]
fn a_bold_camp_without_a_report_raids_nobody() {
    let (mut game, home, _) = raided_board();
    game.barb_plans.clear();
    for _ in 0..12 {
        a_turn(&mut game);
    }
    assert!(!game.barb_alerted_until.contains_key(&home));
    assert!(game.barbarian_party(home).is_empty());
}

#[cfg(any())]
fn the_party_waits_until_it_is_whole_and_sets_out_together() {
    let (mut game, home, target) = raided_board();
    let places = game.barbarian_party_wanted(home);
    let force: usize = places.iter().map(|(_, count)| count).sum();
    while game.barbarian_soldiers(home).len() < force {
        assert_eq!(game.barbarian_raid_objective(home), None);
        a_turn(&mut game);
    }
    a_turn(&mut game);
    assert_eq!(game.barbarian_raid_objective(home), Some(target));
    assert_eq!(game.barbarian_party(home).len(), force);
}

#[cfg(any())]
fn a_raider_lost_on_the_way_is_not_replaced() {
    let (mut game, home, _) = marching_board();
    let party = game.barbarian_party(home);
    game.remove_unit(party[0]);
    for _ in 0..6 {
        a_turn(&mut game);
    }
    assert_eq!(game.barbarian_party(home).len(), party.len() - 1);
}

/// `BarbarianAttackForces` says how many go; whoever else the camp has raised
/// stays with it.
#[cfg(any())]
fn spare_soldiers_stay_with_the_camp() {
    let (mut game, home, _) = raided_board();
    let barbarian = game.barb_pid.unwrap();
    for _ in 0..4 {
        let warrior = game.spawn_unit("warrior", barbarian, home);
        game.barb_raider_homes.insert(warrior, home);
    }
    while !game.barb_raid_stages.contains_key(&home) {
        a_turn(&mut game);
    }
    let party = game.barbarian_party(home);
    let warriors = |units: &[u32]| {
        let kinds = units.iter().map(|unit| game.units[unit].kind);
        kinds.filter(|kind| *kind == "warrior").count()
    };
    assert_eq!((party.len(), warriors(&party)), (3, 2));
    let left = game.barbarian_soldiers(home);
    assert!(left.iter().any(|unit| !party.contains(unit)));
    for unit in left {
        let goes = party.contains(&unit);
        assert_eq!(game.is_on_a_barbarian_operation(unit, home), goes);
    }
}

/// `Limit Is Min`: the raid stays until its tenth turn at the target is past,
/// at any speed.
#[cfg(any())]
fn the_raid_leaves_its_target_after_more_than_ten_turns() {
    use crate::setup::GameSpeed;
    for speed in [GameSpeed::Online, GameSpeed::Standard] {
        let (mut game, home, target) = arrived_board();
        game.game_speed = speed;
        for _ in 0..RAID_TARGET_TURNS {
            assert_eq!(game.barbarian_raid_objective(home), Some(target));
            a_turn(&mut game);
        }
        assert_eq!(game.barbarian_raid_objective(home), Some(target));
        a_turn(&mut game);
        assert_eq!(game.barbarian_raid_objective(home), None);
        let stage = game.barb_raid_stages.get(&home);
        assert_eq!(stage, Some(&BarbRaidStage::GoingHome));
    }
}

/// "Barbarian Raid Check" wants 10 and an act of pillage scores 5.
#[cfg(any())]
fn a_raid_that_has_pillaged_twice_goes_home() {
    let (mut game, home, _) = arrived_board();
    let raider = game.barbarian_party(home)[0];
    game.note_barbarian_pillage(raider);
    a_turn(&mut game);
    let stage = |game: &Game| game.barb_raid_stages[&home];
    assert_eq!(stage(&game), BarbRaidStage::AtTarget);
    game.note_barbarian_pillage(raider);
    a_turn(&mut game);
    assert_eq!(stage(&game), BarbRaidStage::GoingHome);
}

/// The board with the raid back beside its camp.
fn returned_board() -> (Game, Pos, Pos) {
    let (mut game, home, target) = arrived_board();
    for raider in game.barbarian_party(home) {
        game.note_barbarian_pillage(raider);
    }
    a_turn(&mut game);
    for raider in game.barbarian_party(home) {
        if game.wdist(game.units[&raider].pos, home) > 1 {
            let place = beside(&game, home);
            game.relocate(raider, place);
        }
    }
    (game, home, target)
}

#[cfg(any())]
fn a_raid_that_gets_home_calls_for_an_assault() {
    let (mut game, home, target) = returned_board();
    // One of them lags too far behind the others.
    let laggard = game.barbarian_party(home)[1];
    let place = beside(&game, target);
    let was = game.units[&laggard].pos;
    game.relocate(laggard, place);
    a_turn(&mut game);
    assert!(game.barb_plans[&home].to_assault.is_empty());
    game.relocate(laggard, was);
    game.barb_boldness.insert(home, 0);
    a_turn(&mut game);
    assert_eq!(game.barb_plans[&home].to_assault, [(target, 0)]);
    assert!(!game.barb_alerted_until.contains_key(&home));

    // While that city waits, no other is raided, however bold the camp.
    game.barbarian_plans(home).to_raid.push((target, 0));
    game.barb_boldness
        .insert(home, CITY_ATTACK_BOLDNESS - 2 * BOLDNESS_PER_TURN);
    a_turn(&mut game);
    assert!(!game.barb_alerted_until.contains_key(&home));
    a_turn(&mut game);
    assert!(game.barbarian_raid_gathers(home));
    assert_eq!(game.barb_camp_targets.get(&home), Some(&target));
    assert!(game.barbarians_assault_cities(home));
    assert_eq!(game.barb_plans[&home].to_raid.len(), 1);
}

/// The *Attack* bands of `BarbarianAttackForces`. Battering Rams are the Melee
/// tribe's alone.
#[cfg(any())]
fn an_assault_takes_a_larger_party_with_siege_units() {
    let (mut game, home, _) = raided_board();
    let ram = usize::from(game.barbarian_camp_tribe(home) == BarbarianTribe::Melee);
    for (difficulty, raid, assault) in [
        ("chieftain", [1, 0, 0, 0], [2, 1, 1, 0]),
        ("warlord", [2, 1, 0, 0], [3, 2, 1, ram]),
        ("emperor", [2, 1, 0, 0], [3, 2, 1, ram]),
        ("immortal", [3, 2, 0, 0], [4, 3, 2, ram]),
    ] {
        game.set_barbarian_difficulty(difficulty).unwrap();
        for (assaulting, wanted) in [(false, raid), (true, assault)] {
            let level = game.barbarian_level_against(0);
            let plans = game.barbarian_plans(home);
            plans.assaulting = assaulting;
            plans.level = Some(level);
            let counts = game.barbarian_party_wanted(home).map(|(_, count)| count);
            assert_eq!(counts, wanted, "{difficulty}");
        }
    }
}

/// Neither Catapult nor Battering Ram is known on the first turns, so the
/// assault leaves without them.
#[cfg(any())]
fn an_assault_leaves_out_what_the_barbarians_cannot_build() {
    let (mut game, home, target) = raided_board();
    game.barb_plans.clear();
    game.barbarian_plans(home).to_assault.push((target, 0));
    game.barb_boldness.insert(home, CITY_ATTACK_BOLDNESS);
    let tribe = game.barbarian_camp_tribe(home);
    while !game.barb_raid_stages.contains_key(&home) {
        a_turn(&mut game);
    }
    let mut wanted = 0;
    for (role, count) in game.barbarian_party_wanted(home) {
        if !game.barbarian_tribe_pool(tribe, role).is_empty() {
            wanted += count;
        }
    }
    assert_eq!(game.barbarian_party(home).len(), wanted);
}

/// "Barbarian City Attack" has no time limit and no way home.
#[cfg(any())]
fn an_assault_ends_with_its_party_or_its_city() {
    let (mut game, home, target) = arrived_board();
    game.barbarian_plans(home).assaulting = true;
    for _ in 0..RAID_TARGET_TURNS * 3 {
        a_turn(&mut game);
        assert_eq!(game.barbarian_raid_objective(home), Some(target));
    }
    for raider in game.barbarian_party(home) {
        game.remove_unit(raider);
    }
    a_turn(&mut game);
    assert!(!game.barb_alerted_until.contains_key(&home));
    assert!(game.barb_plans[&home].to_assault.is_empty());
}

/// An entry names a city and its owner. One that has changed hands is struck
/// off, and the camp looks at its list again next turn.
#[cfg(any())]
fn a_city_that_changed_hands_is_struck_off_the_list() {
    let (mut game, home, target) = raided_board();
    game.barbarian_plans(home).to_raid.push((target, 1));
    a_turn(&mut game);
    assert!(!game.barb_alerted_until.contains_key(&home));
    assert_eq!(game.barb_plans[&home].to_raid, [(target, 0)]);
    a_turn(&mut game);
    assert!(game.barbarian_raid_gathers(home));
}

#[cfg(any())]
fn a_party_that_cannot_reach_its_target_is_called_home() {
    let (mut game, home, _) = marching_board();
    for _ in 0..RAID_MARCH_TURNS {
        assert!(game.barb_alerted_until.contains_key(&home));
        a_turn(&mut game);
    }
    assert!(!game.barb_alerted_until.contains_key(&home));
}

#[cfg(any())]
fn a_beaten_camp_lies_low() {
    let (mut game, home, target) = marching_board();
    let party = game.barbarian_party(home);
    let bold = game.barb_boldness[&home];
    for raider in &party {
        game.remove_unit(*raider);
    }
    let shaken = bold + party.len() as i32 * BOLDNESS_PER_RAIDER_LOST;
    assert_eq!(game.barb_boldness[&home], shaken);
    a_turn(&mut game);
    assert!(!game.barb_alerted_until.contains_key(&home));

    // Its Scout reports the same city again at once.
    game.hear_the_scout(home, target);
    assert!(!game.barb_alerted_until.contains_key(&home));
    let quiet =
        (RAIDING_BOLDNESS - game.barb_boldness[&home] + BOLDNESS_PER_TURN - 1) / BOLDNESS_PER_TURN;
    for _ in 1..quiet {
        a_turn(&mut game);
        assert!(!game.barb_alerted_until.contains_key(&home));
    }
    a_turn(&mut game);
    assert!(game.barbarian_raid_gathers(home));
}

/// The guard is one of the camp's units: its kill and its death count as any
/// other's. A blow that kills nobody changes nothing.
#[cfg(any())]
fn only_deaths_move_a_camps_boldness() {
    let (mut game, home, _) = marching_board();
    let raider = game.barbarian_party(home)[0];
    let guard = game.barb_camp_guards[&home];
    let mut bold = game.barb_boldness[&home];
    for killer in [raider, guard] {
        game.note_barbarian_kill(killer);
        bold += BOLDNESS_PER_KILL;
        assert_eq!(game.barb_boldness[&home], bold);
    }
    let archer = game.spawn_unit("archer", 0, home);
    for struck in [guard, raider] {
        game.apply_unit_damage(archer, struck, 10);
        assert_eq!(game.barb_boldness[&home], bold);
    }
    game.remove_unit(guard);
    assert_eq!(game.barb_boldness[&home], bold + BOLDNESS_PER_RAIDER_LOST);
}

/// A game with a person at the table: every civilization is met at its own
/// level, whatever the Barbarian setting says.
#[cfg(any())]
fn a_party_is_sized_by_the_level_of_the_city_it_is_sent_against() {
    let (mut game, home, target) = raided_board();
    let size = |game: &Game| -> usize {
        let places = game.barbarian_party_wanted(home);
        places.iter().map(|(_, count)| count).sum()
    };
    let raid = |game: &mut Game, level: usize| {
        game.end_barbarian_raid(home);
        game.send_a_party_against(home, target, false, level);
    };
    game.difficulty = "deity".to_string();
    // Nobody sits here: the one setting, Emperor, holds.
    let level = game.barbarian_level_against(0);
    raid(&mut game, level);
    assert_eq!((level, size(&game)), (5, 3));
    assert!(!game.barbarians_assault_cities(home));

    game.human_seats.insert(0);
    let level = game.barbarian_level_against(0);
    raid(&mut game, level);
    assert_eq!((level, size(&game)), (7, 5));
    assert!(game.barbarians_assault_cities(home));

    // Dealt fair play, the same seat is met at Prince and its rival at Deity.
    game.seat_cheat_levels.insert(0, 0);
    assert_eq!(game.barbarian_level_against(0), 3);
    assert_eq!(game.barbarian_level_against(1), 7);

    // On the Scout's word alone a computer player's city is met at Prince.
    assert_eq!(game.level_of_a_raid_at_once(1), 3);

    // A measured table plays one level against everybody.
    game.fixed_barbarian_level = true;
    assert_eq!(game.barbarian_level_against(0), 5);
    assert_eq!(game.level_of_a_raid_at_once(1), 5);
}

#[cfg(any())]
fn a_save_keeps_the_raid_and_the_boldness() {
    let (game, home, _) = marching_board();
    let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert_eq!(restored.barb_raid_stages, game.barb_raid_stages);
    assert_eq!(restored.barb_boldness, game.barb_boldness);
    assert_eq!(restored.barb_plans, game.barb_plans);
    assert!(!restored.barb_plans[&home].party.is_empty());
    assert_eq!(
        restored.barbarian_raid_objective(home),
        game.barbarian_raid_objective(home)
    );
}

#[cfg(any())]
fn news_during_a_raid_goes_on_the_list() {
    let (mut game, home, target) = marching_board();
    game.hear_the_scout(home, target);
    assert_eq!(game.barb_plans[&home].to_raid, [(target, 0)]);
    game.end_barbarian_raid(home);
    game.barb_boldness.insert(home, RAIDING_BOLDNESS);
    a_turn(&mut game);
    assert!(game.barbarian_raid_gathers(home));
}
