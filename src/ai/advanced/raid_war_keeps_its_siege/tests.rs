use super::super::opportunistic_war::{RaidWar, RAID_MAX_TURNS};
use super::super::siege_train::{Siege, SiegeStage};
use super::super::{GrandStrategy, StrategicPlan};
use super::{AdvancedAi, RAID_SIEGE_EDGE};
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::game::Game;
use std::collections::BTreeMap;
use std::sync::Arc;

const TAG: &str = "raid-war-keeps-its-siege";

/// Two majors at war, one city each; our raid on player 1 was declared on
/// turn 102 and has run past `RAID_MAX_TURNS`. Military powers are pinned
/// through the observed readings: ours `mine`, theirs `theirs`. Returns the
/// game and player 1's city.
fn board(mine: f64, theirs: f64) -> (Game, u32) {
    let mut game = Game::new_full(2, 28, 18, 8_131, 250, 0, false);
    let mut capitals = Vec::new();
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| game.units[uid].kind == "settler")
            .expect("each fixture major begins with a Settler");
        let position = game.units[&settler].pos;
        capitals.push(game.found_city_for(pid, position, None));
    }
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    game.record_contact(0, 1);
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    game.at_war.insert((0, 1));
    game.current = 0;
    game.turn = 102 + game.standard_duration(RAID_MAX_TURNS) + 1;
    let observed = Arc::make_mut(&mut game.observed_military_power);
    observed.insert(0, mine);
    observed.insert(1, theirs);
    (game, capitals[1])
}

/// The live raid genes with an expired raid on player 1, and a siege of
/// ours staged on `siege_on` when given.
fn seat(game: &Game, enabled: bool, siege_on: Option<u32>) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_opportunistic_war_2();
    ai.enable_raid_pillage_prizes();
    ai.enable_army_edge_raids_the_neighbour();
    if enabled {
        ai.enable_raid_war_keeps_its_siege();
    }
    ai.raid_war = Some(RaidWar {
        target: 1,
        declared: 102,
        value: 1830.0,
        settlers: 0,
        builders: 0,
        pillage_tiles: 47,
    });
    if let Some(cid) = siege_on {
        ai.sieges.insert(
            cid,
            Siege {
                stage: SiegeStage::Stage,
                taker: None,
                entered: game.turn - 7,
                assessed: game.turn - 1,
                posts: BTreeMap::new(),
                short_since: None,
            },
        );
    }
    ai
}

/// The t125 plan of the live game: the first frame read Recovery.
fn recovery_plan(game: &Game) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 10,
        assessed_turn: game.turn,
        rush: false,
    }
}

/// Runs the raid's diplomacy pass; true when it offered peace to player 1.
fn offers_peace(game: &mut Game, ai: &mut AdvancedAi) -> bool {
    let plan = recovery_plan(game);
    ai.opportunistic_war_diplomacy(game, 0, &plan);
    ai.peace_offers.contains(&1)
}

#[cfg(any())]
fn raid_war_keeps_its_siege_is_opt_in() {
    opt_in_off_in_both_controllers(TAG, |ai| ai.raid_war_keeps_its_siege);
}

#[cfg(any())]
fn the_siege_edge_is_the_raids_declaration_edge() {
    assert_eq!(RAID_SIEGE_EDGE, 1.1);
}

/// Live civvis-t11-20261211T010236Z t125: 599 against 494 with the Tyre
/// train standing. Off, the raid sues for peace; on, it keeps the war.
#[cfg(any())]
fn a_standing_siege_keeps_the_expired_raids_war() {
    let (mut game, tyre) = board(599.0, 494.0);
    let mut off = seat(&game, false, Some(tyre));
    assert!(
        offers_peace(&mut game.clone(), &mut off),
        "off, the expired raid sues for peace over the standing siege"
    );
    let mut on = seat(&game, true, Some(tyre));
    assert_eq!(on.raid_siege_city(&game, 0, 1), Some(tyre));
    assert!(
        !offers_peace(&mut game, &mut on),
        "on, the siege of Tyre keeps the war"
    );
    assert!(on.raid_war.is_some(), "the raid record stays open");
}

/// Without a siege on one of the target's cities the raid closes as before.
#[cfg(any())]
fn no_siege_no_kept_war() {
    let (mut game, _) = board(599.0, 494.0);
    let mut on = seat(&game, true, None);
    assert_eq!(on.raid_siege_city(&game, 0, 1), None);
    assert!(offers_peace(&mut game, &mut on));
}

/// A siege on a city the target no longer owns is not its war.
#[cfg(any())]
fn a_siege_on_another_owners_city_does_not_count() {
    let (mut game, _) = board(599.0, 494.0);
    let ours = game.player_city_ids(0)[0];
    let mut on = seat(&game, true, Some(ours));
    assert_eq!(on.raid_siege_city(&game, 0, 1), None);
    assert!(offers_peace(&mut game, &mut on));
}

/// Once the target's army closes inside the edge, the raid's peace goes out.
#[cfg(any())]
fn the_war_is_kept_only_while_the_edge_holds() {
    let (mut game, tyre) = board(520.0, 494.0);
    let mut on = seat(&game, true, Some(tyre));
    assert_eq!(
        on.raid_siege_city(&game, 0, 1),
        None,
        "520 against 494 is 1.05 times"
    );
    assert!(offers_peace(&mut game, &mut on));
}
