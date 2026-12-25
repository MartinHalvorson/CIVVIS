use super::*;
use std::sync::Arc;

const THEIRS: &str = "Orthodoxy";

/// A board of `majors` civilizations where the second has founded a religion.
fn board(majors: usize) -> Game {
    let mut g = Game::new_full(majors, 48, 24, 581144, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    for pid in 0..majors {
        g.found_city_for(pid, (4 + pid as i32 * 8, 8), None);
        if pid > 0 {
            g.record_contact(0, pid);
        }
    }
    g.players[1].religion = Some(THEIRS.into());
    g.turn = 60;
    g
}

fn seat(g: &Game, on: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    if on {
        ai.enable_adaptive_early_victory();
    } else {
        ai.disable_adaptive_early_victory();
    }
    ai.disable_faith_war_at_match_point_2();
    ai.reads_the_table(g, 0);
    ai
}

#[cfg(any())]
fn a_small_table_with_religion_open_is_the_only_game_it_reads() {
    for majors in 2..=4 {
        let mut g = board(majors);
        assert!(
            seat(&g, true).fights_the_converter(),
            "{majors} civilizations"
        );
        assert!(!seat(&g, false).fights_the_converter(), "the gene is off");
        g.victory_conditions.religious = false;
        assert!(!seat(&g, true).fights_the_converter());
    }
    assert!(!seat(&board(5), true).fights_the_converter());
}

#[cfg(any())]
fn a_team_answers_a_faith_together() {
    let mut g = board(4);
    for (pid, player) in g.players.iter_mut().take(4).enumerate() {
        player.team = Some(pid % 2);
    }
    assert!(!seat(&g, true).fights_the_converter());
}

#[cfg(any())]
fn a_live_seat_keeps_the_genes_it_was_given() {
    let mut g = board(2);
    Arc::make_mut(&mut g.host_observed).insert((4, 8));
    let mut ai = seat(&g, true);
    assert!(!ai.fights_the_converter());
    ai.enable_faith_war_at_match_point_2();
    assert!(ai.fights_the_converter());
}
