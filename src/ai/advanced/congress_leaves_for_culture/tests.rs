use super::*;
use crate::game::VictoryConditions;
use crate::setup::GameSpeed;
use std::sync::Arc;

/// `players` civilizations on turn 75 of an Online game at `rung` with Religion
/// closed, level in Diplomatic points.
fn congress(players: usize, rung: &str) -> Game {
    let mut g = Game::new_full(players, 44, 26, 420_075, 250, 0, false);
    g.game_speed = GameSpeed::Online;
    g.difficulty = rung.to_string();
    g.victory_conditions =
        VictoryConditions::parse("science,culture,diplomatic,domination,score").unwrap();
    g.turn = 75;
    g
}

fn plays_after(g: &Game, ai: &mut AdvancedAi) -> VictoryTarget {
    ai.enable_adaptive_early_victory();
    ai.choose_early_victory(g, 0);
    ai.victory_target().unwrap()
}

fn after(g: &Game) -> VictoryTarget {
    plays_after(g, &mut AdvancedAi::targeting(VictoryTarget::Diplomacy))
}

#[test]
fn a_congress_seat_leaves_a_duel_without_religion() {
    for rung in ["prince", "king", "immortal", "deity"] {
        let mut g = congress(2, rung);
        assert_eq!(after(&g), VictoryTarget::Culture, "level at {rung}");
        g.players[0].dvp = 3;
        g.players[1].dvp = 2;
        assert_eq!(after(&g), VictoryTarget::Culture, "it leads at {rung}");
    }
}

#[test]
fn it_may_leave_from_turn_75_to_turn_125() {
    let mut g = congress(2, "prince");
    for (turn, lane) in [
        (74, VictoryTarget::Diplomacy),
        (75, VictoryTarget::Culture),
        (125, VictoryTarget::Culture),
        (126, VictoryTarget::Diplomacy),
    ] {
        g.turn = turn;
        assert_eq!(after(&g), lane, "turn {turn}");
    }
}

#[test]
fn elsewhere_it_plays_for_the_congress_to_the_end() {
    let stays = |g: &Game, why: &str| assert_eq!(after(g), VictoryTarget::Diplomacy, "{why}");
    let mut g = congress(2, "prince");
    g.victory_conditions.religious = true;
    stays(&g, "Religion is open");
    let mut g = congress(2, "prince");
    g.victory_conditions.culture = false;
    stays(&g, "Culture is closed");
    for players in [3, 6] {
        stays(&congress(players, "prince"), "a larger table");
    }
    let mut g = congress(2, "prince");
    g.host_observed = Arc::new([(0, 0)].into());
    stays(&g, "a live board");
    // A seat that chose Diplomacy itself, one told to keep it, and ProdMaxxer.
    let g = congress(2, "prince");
    let mut free = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    free.chose_its_lane = true;
    assert_eq!(plays_after(&g, &mut free), VictoryTarget::Diplomacy);
    let mut kept = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    kept.set_keeps_its_assignment();
    assert_eq!(plays_after(&g, &mut kept), VictoryTarget::Diplomacy);
    let mut maxxer = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    maxxer.play_industry_first();
    assert_eq!(plays_after(&g, &mut maxxer), VictoryTarget::Diplomacy);
}

/// Three or four players with another CIVVIS rival at the table, or a duel with
/// Religion closed: Culture from the first turn, and no Mahabodhi loan afterwards.
#[test]
fn a_rival_of_the_mod_at_a_small_table_plays_culture_from_the_start() {
    let seated = |seats: usize| {
        let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        ai.set_keeps_its_assignment();
        let seat = crate::ai::advanced::TableSeat {
            victory: Some(VictoryTarget::Diplomacy),
            names_it_late: false,
            no_prophet: false,
        };
        ai.table_seats = vec![seat; seats];
        ai
    };
    let stays = VictoryTarget::Diplomacy;
    for rung in ["prince", "deity"] {
        for players in [3, 4] {
            let mut g = congress(players, rung);
            g.turn = 1;
            assert_eq!(plays_after(&g, &mut seated(2)), VictoryTarget::Culture);
            assert_eq!(plays_after(&g, &mut seated(1)), stays, "no other of ours");
            g.victory_conditions.culture = false;
            assert_eq!(plays_after(&g, &mut seated(2)), stays, "Culture is closed");
        }
        for players in [5, 6] {
            let mut g = congress(players, rung);
            g.turn = 1;
            assert_eq!(plays_after(&g, &mut seated(2)), stays, "{players} players");
        }
        let mut duel = congress(2, rung);
        duel.turn = 1;
        assert_eq!(plays_after(&duel, &mut seated(1)), VictoryTarget::Culture);
        assert_eq!(plays_after(&duel, &mut seated(0)), stays, "not the mod's");
        duel.victory_conditions.religious = true;
        assert_eq!(
            plays_after(&duel, &mut seated(1)),
            stays,
            "Religion is open"
        );
    }
    let mut g = congress(4, "deity");
    g.turn = 1;
    g.victory_conditions = VictoryConditions::default();
    let mut ai = seated(2);
    ai.enable_diplomat_founds_for_the_mahabodhi();
    assert_eq!(plays_after(&g, &mut ai), VictoryTarget::Culture);
    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Culture));
}
