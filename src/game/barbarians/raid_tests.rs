//! The course of a raid: gather, march, a while at the target, home.

use super::*;

/// One camp, one city of player 0 for it to raid, and no Scout to report
/// again.
fn raided_board() -> (Game, Pos, Pos) {
    let mut game = Game::new_full(2, 44, 30, 88_103, 100, 0, true);
    let home = *game.barb_camps.keys().next().expect("opening camp");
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
    game.barb_camp_targets.insert(home, target);
    game.barb_boldness.insert(home, RAIDING_BOLDNESS);
    (game, home, target)
}

/// A turn in which no Scout reports: a camp's new one is struck off its list
/// before it can.
fn a_turn(game: &mut Game) {
    game.turn += 1;
    game.barb_scout_homes.clear();
    game.barbarian_phase();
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

#[test]
fn a_timid_camp_keeps_its_report_and_raids_when_it_is_bold() {
    let (mut game, home, _) = raided_board();
    game.barb_boldness
        .insert(home, RAIDING_BOLDNESS - 2 * BOLDNESS_PER_TURN);
    a_turn(&mut game);
    assert!(!game.barb_alerted_until.contains_key(&home));
    assert!(game.barb_camp_targets.contains_key(&home));
    a_turn(&mut game);
    assert!(game.barbarian_raid_gathers(home));
}

#[test]
fn a_bold_camp_without_a_report_raids_nobody() {
    let (mut game, home, _) = raided_board();
    game.barb_camp_targets.clear();
    for _ in 0..12 {
        a_turn(&mut game);
    }
    assert!(!game.barb_alerted_until.contains_key(&home));
    assert!(game.barbarian_party(home).is_empty());
}

#[test]
fn the_party_waits_until_it_is_whole_and_sets_out_together() {
    let (mut game, home, target) = raided_board();
    let force = game.barbarian_raid_force_size();
    while game.barbarian_party(home).len() < force {
        assert_eq!(game.barbarian_raid_objective(home), None);
        a_turn(&mut game);
    }
    a_turn(&mut game);
    assert_eq!(game.barbarian_raid_objective(home), Some(target));
}

/// The last to join walks off the camp's own plot, and the party sets out
/// before anybody stands there again.
#[test]
fn a_camp_is_held_again_after_its_party_has_left() {
    let (mut game, home, _) = marching_board();
    let force = game.barbarian_raid_force_size();
    a_turn(&mut game);
    let guard = game.barb_camp_guards[&home];
    assert_eq!(game.units[&guard].pos, home);
    assert_eq!(game.barbarian_party(home).len(), force);
}

#[test]
fn a_raider_lost_on_the_way_is_not_replaced() {
    let (mut game, home, _) = marching_board();
    let party = game.barbarian_party(home);
    game.remove_unit(party[0]);
    for _ in 0..6 {
        a_turn(&mut game);
    }
    assert_eq!(game.barbarian_party(home).len(), party.len() - 1);
}

#[test]
fn ten_turns_at_the_target_and_the_raid_is_over() {
    let (mut game, home, target) = marching_board();
    let raider = game.barbarian_party(home)[0];
    let beside =
        game.nbrs(target)
            .into_iter()
            .find(|tile| {
                game.unit_ids_at(*tile).is_empty()
                    && game.map.get(*tile).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
            })
            .expect("open ground beside the city");
    game.relocate(raider, beside);
    a_turn(&mut game);
    assert_eq!(
        game.barb_raid_stages.get(&home),
        Some(&BarbRaidStage::AtTarget)
    );
    for _ in 1..RAID_TARGET_TURNS {
        a_turn(&mut game);
        assert_eq!(game.barbarian_raid_objective(home), Some(target));
    }
    a_turn(&mut game);
    assert_eq!(game.barbarian_raid_objective(home), None);
    assert!(!game.barb_alerted_until.contains_key(&home));
    assert!(game.barbarian_party(home).contains(&raider));
}

#[test]
fn a_party_that_cannot_reach_its_target_is_called_home() {
    let (mut game, home, _) = marching_board();
    for _ in 0..RAID_MARCH_TURNS {
        assert!(game.barb_alerted_until.contains_key(&home));
        a_turn(&mut game);
    }
    assert!(!game.barb_alerted_until.contains_key(&home));
}

#[test]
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
    game.barb_camp_targets.insert(home, target);
    let quiet =
        (RAIDING_BOLDNESS - game.barb_boldness[&home] + BOLDNESS_PER_TURN - 1) / BOLDNESS_PER_TURN;
    for _ in 1..quiet {
        a_turn(&mut game);
        assert!(!game.barb_alerted_until.contains_key(&home));
    }
    a_turn(&mut game);
    assert!(game.barbarian_raid_gathers(home));
}

#[test]
fn kills_embolden_a_camp_and_blows_on_its_guard_cow_it() {
    let (mut game, home, _) = marching_board();
    let raider = game.barbarian_party(home)[0];
    let guard = game.barb_camp_guards[&home];
    let bold = game.barb_boldness[&home];
    game.note_barbarian_kill(raider);
    assert_eq!(game.barb_boldness[&home], bold + BOLDNESS_PER_KILL);
    let archer = game.spawn_unit("archer", 0, home);
    game.apply_unit_damage(archer, guard, 10);
    assert_eq!(
        game.barb_boldness[&home],
        bold + BOLDNESS_PER_KILL + BOLDNESS_PER_CAMP_ATTACK
    );
    game.apply_unit_damage(archer, raider, 10);
    assert_eq!(
        game.barb_boldness[&home],
        bold + BOLDNESS_PER_KILL + BOLDNESS_PER_CAMP_ATTACK,
        "a blow on a raider is not one on the camp"
    );
}

#[test]
fn a_save_keeps_the_raid_and_the_boldness() {
    let (game, home, _) = marching_board();
    let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert_eq!(restored.barb_raid_stages, game.barb_raid_stages);
    assert_eq!(restored.barb_boldness, game.barb_boldness);
    assert_eq!(
        restored.barbarian_raid_objective(home),
        game.barbarian_raid_objective(home)
    );
}

#[test]
fn news_during_a_raid_waits_until_the_raid_is_over() {
    let (mut game, home, target) = raided_board();
    let barbarian = game.barb_pid.unwrap();
    let kind = game.barbarian_recon_unit(game.barbarian_camp_tribe(home));
    let scout = game
        .spawn_barbarian_camp_recon(&kind, barbarian, home)
        .expect("a Scout beside its camp");
    game.barb_scout_homes.insert(scout, home);
    let elsewhere = (target.0 + 1, target.1);
    game.barb_scout_targets.insert(scout, elsewhere);
    game.open_barbarian_raid(home);
    game.barbarian_scout_phase(barbarian);
    assert_eq!(game.barb_camp_targets.get(&home), Some(&target));
    assert_eq!(game.barb_scout_targets.get(&scout), Some(&elsewhere));
    game.end_barbarian_raid(home);
    game.barbarian_scout_phase(barbarian);
    assert_eq!(game.barb_camp_targets.get(&home), Some(&elsewhere));
}
