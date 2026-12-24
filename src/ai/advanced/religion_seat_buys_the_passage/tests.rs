use super::*;
use crate::ai::advanced::passage_waits_past_the_opening::PassageHold;
use crate::ai::advanced::GrandStrategy;
use crate::setup::GameSpeed;
use std::sync::Arc;

/// Off seat 0's trade slot (120 is one) and a turn on which rival 1 is asked.
const ASK_TURN: u32 = 122;

/// Two majors who have met, both holding Early Empire and Gold, on Online
/// speed, at `turn`; the rival fields three times seat 0's military. Seat 0
/// has founded and holds one Scout. The host counts `rival_cities` cities for
/// the rival, none of them seen.
fn board(turn: u32, rival_cities: usize) -> Game {
    let mut game = Game::new_full(2, 18, 10, 79_004, 200, 0, false);
    game.game_speed = GameSpeed::Online;
    game.record_contact(0, 1);
    game.turn = turn;
    for pid in 0..2 {
        game.players[pid].gold = 300.0;
        game.players[pid]
            .civics
            .insert(crate::name!("early_empire"));
    }
    game.players[0].religion = Some("Home Faith".to_string());
    let power = Arc::make_mut(&mut game.observed_military_power);
    power.insert(0, 100.0);
    power.insert(1, 300.0);
    Arc::make_mut(&mut game.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .city_count = Some(rival_cities);
    let start = game
        .units
        .values()
        .find(|unit| unit.owner == 0)
        .map(|unit| unit.pos)
        .expect("seat 0 starts with units");
    game.spawn_unit("scout", 0, start);
    game
}

fn seat(target: VictoryTarget, gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    ai.enable_passage_waits_past_the_opening();
    if gene {
        ai.enable_religion_seat_buys_the_passage();
    }
    ai
}

fn trade(ai: &AdvancedAi, game: &mut Game) -> bool {
    ai.strategic_bilateral_trade(game, 0, None, GrandStrategy::Expansion);
    game.has_open_borders(0, 1)
}

const STRONGER: Option<PassageHold> = Some(PassageHold::Stronger {
    theirs: 300.0,
    ours: 100.0,
});

#[test]
fn an_unseen_rival_waives_the_military_hold_but_not_the_opening() {
    let religion = seat(VictoryTarget::Religion, true);
    assert_eq!(
        seat(VictoryTarget::Religion, false).passage_hold(&board(ASK_TURN, 3), 0, 1),
        STRONGER,
        "off: a rival at 3x is held"
    );
    assert_eq!(religion.passage_hold(&board(ASK_TURN, 3), 0, 1), None);
    assert_eq!(
        religion.passage_hold(&board(79, 3), 0, 1),
        Some(PassageHold::Opening { until: 80 }),
        "no passage before turn 80 Online"
    );
    assert_eq!(
        religion.passage_hold(&board(ASK_TURN, 0), 0, 1),
        STRONGER,
        "every city known: the hold is back"
    );
    assert_eq!(
        seat(VictoryTarget::Culture, true).passage_hold(&board(ASK_TURN, 3), 0, 1),
        STRONGER,
        "another lane"
    );
    let mut unfounded = board(ASK_TURN, 3);
    unfounded.players[0].religion = None;
    assert_eq!(religion.passage_hold(&unfounded, 0, 1), STRONGER);
}

#[test]
fn the_seat_buys_the_passage_of_a_rival_it_cannot_see() {
    let on = seat(VictoryTarget::Religion, true);
    assert!(trade(&on, &mut board(ASK_TURN, 3)));
    assert!(
        !trade(
            &seat(VictoryTarget::Religion, false),
            &mut board(ASK_TURN, 3)
        ),
        "off"
    );
    assert!(!trade(&on, &mut board(ASK_TURN, 0)), "every city known");
    assert!(!trade(&on, &mut board(77, 3)), "inside the opening");
    assert!(
        !trade(&on, &mut board(ASK_TURN + 1, 3)),
        "this rival is asked every third turn"
    );
    let mut poor = board(ASK_TURN, 3);
    poor.players[0].gold = 1.0;
    assert!(!trade(&on, &mut poor), "nothing to pay with");
}

#[test]
fn a_seat_without_an_explorer_buys_nothing() {
    let on = seat(VictoryTarget::Religion, true);
    let mut blind = board(ASK_TURN, 3);
    let scouts: Vec<u32> = blind
        .units
        .values()
        .filter(|unit| unit.kind == "scout")
        .map(|unit| unit.id)
        .collect();
    for uid in scouts {
        blind.remove_unit(uid);
    }
    assert!(!trade(&on, &mut blind));
}

#[test]
fn off_by_default() {
    assert!(!AdvancedAi::targeting(VictoryTarget::Religion).religion_seat_buys_the_passage);
}
