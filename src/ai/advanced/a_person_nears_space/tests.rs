use super::*;
use std::sync::Arc;

/// `majors` civilizations that have all met us. The second is a person who knows `leads`
/// percent of all technologies; everybody else knows two fewer.
fn board(majors: usize, leads: usize) -> Game {
    let mut g = Game::new_full(majors, 48, 24, 581144, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    for pid in 0..majors {
        g.found_city_for(pid, (4 + pid as i32 * 7, 8), None);
        if pid > 0 {
            g.record_contact(0, pid);
        }
    }
    g.turn = 90;
    g.human_seats = [1].into();
    knows(&mut g, 1, leads, 0);
    for pid in (0..majors).filter(|&pid| pid != 1) {
        knows(&mut g, pid, leads, 2);
    }
    g
}

/// `pid` is seen to know `percent` of all technologies, less `fewer`.
fn knows(g: &mut Game, pid: usize, percent: usize, fewer: usize) {
    let count = (g.rules.techs.len() * percent).div_ceil(100);
    let row = Arc::make_mut(&mut g.observed_public_empire_stats);
    row.entry(pid).or_default().techs = Some(count - fewer);
    g.board_written();
}

fn seat() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_adaptive_early_victory();
    ai
}

#[test]
fn a_person_who_leads_the_technologies_loses_our_pacts_and_then_gets_war() {
    for (leads, pact, war) in [(28, false, false), (32, true, false), (52, true, true)] {
        let g = board(4, leads);
        let ai = seat();
        assert_eq!(ai.culture_leader_bars_pact(&g, 0, 1), pact, "{leads}%");
        assert_eq!(ai.space_race_to_fight(&g, 0, 1).is_some(), war, "{leads}%");
        // The seats beside us are never answered.
        assert!(!ai.culture_leader_bars_pact(&g, 0, 2));
        assert_eq!(ai.space_race_to_fight(&g, 0, 2), None);
    }
}

#[test]
fn it_is_fought_only_where_it_can_win_and_we_are_not_alone() {
    let fights = |g: &Game, ai: &AdvancedAi| ai.space_race_to_fight(g, 0, 1).is_some();
    let g = board(4, 60);
    assert!(fights(&g, &seat()));
    assert!(fights(&board(3, 60), &seat()));
    assert!(!fights(&board(2, 60), &seat()), "a duel");
    for majors in [5, 6] {
        let g = board(majors, 60);
        assert!(!fights(&g, &seat()), "{majors} civilizations");
        assert!(!seat().culture_leader_bars_pact(&g, 0, 1));
    }

    let mut other = g.clone();
    other.victory_conditions.science = false;
    assert!(!fights(&other, &seat()), "no space race");

    let mut other = g.clone();
    knows(&mut other, 3, 60, 0);
    assert!(fights(&other, &seat()), "level with the first");
    knows(&mut other, 3, 70, 0);
    assert!(!fights(&other, &seat()), "somebody knows more");

    let mut other = g.clone();
    other.human_seats.clear();
    assert!(!fights(&other, &seat()), "nobody is a person");
    other.human_seats = [0, 1].into();
    assert!(!fights(&other, &seat()), "we stand in for a person");

    let mut ai = seat();
    ai.set_keeps_its_assignment();
    assert!(!fights(&g, &ai), "a live seat");
}

#[test]
fn the_war_is_opened_kept_and_let_go() {
    let mut g = board(4, 60);
    let mut ai = seat();
    // The host may ask for a denouncement and five turns first.
    for _ in 0..12 {
        g.current = 0;
        if g.is_at_war(0, 1) || !ai.culture_leader_war_opening(&mut g, 0) {
            break;
        }
        g.turn += 5;
    }
    assert!(g.is_at_war(0, 1));
    assert!(!g.is_at_war(0, 2) && !g.is_at_war(0, 3));
    assert!(ai.culture_leader_war_is_kept(&g, 0, 1));
    assert!(ai.no_front_rivals(&g, 0).contains(&1), "no siege is sent");
    knows(&mut g, 2, 70, 0);
    assert!(!ai.culture_leader_war_is_kept(&g, 0, 1), "it was overtaken");
}

#[test]
fn a_crusader_leaves_the_war_to_the_others() {
    let mut g = board(4, 60);
    g.victory_conditions.religious = true;
    g.players[0].religion = Some("Islam".into());
    let mut ai = seat();
    assert!(ai.space_race_to_fight(&g, 0, 1).is_some(), "on no crusade");
    ai.victory_target = Some(VictoryTarget::Religion);
    assert_eq!(ai.space_race_to_fight(&g, 0, 1), None);
    assert!(!ai.culture_leader_bars_pact(&g, 0, 1));
    g.victory_conditions.religious = false;
    assert!(ai.space_race_to_fight(&g, 0, 1).is_some(), "it is closed");
}
