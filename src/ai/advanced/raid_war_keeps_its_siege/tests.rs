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
    if enabled {}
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

#[test]
fn the_siege_edge_is_the_raids_declaration_edge() {
    assert_eq!(RAID_SIEGE_EDGE, 1.1);
}
