//! `GameOptions::ai_space_project_cost_pct`: the four space projects priced
//! for a handicapped AI major only. See `gene_screen --rival-victory-pace`.
use super::{Game, Item};

fn paced() -> Game {
    let mut g = Game::new_full(2, 30, 18, 4_291, 300, 0, false);
    g.handicap_exempt.insert(0);
    g.ai_space_project_cost_pct = Some(150);
    g
}

#[cfg(any())]
fn only_the_rivals_space_projects_are_priced() {
    let g = paced();
    assert_eq!(g.space_project_cost_scale(1, "launch_moon_landing"), 1.5);
    assert_eq!(g.space_project_cost_scale(1, "exoplanet_expedition"), 1.5);
    assert_eq!(
        g.space_project_cost_scale(1, "lagrange_laser_station"),
        1.5,
        "a real rival flies at one light-year a turn half the time"
    );
    assert_eq!(
        g.space_project_cost_scale(0, "launch_moon_landing"),
        1.0,
        "an exempt (measured) seat pays the ordinary cost"
    );
    assert_eq!(g.space_project_cost_scale(1, "manhattan_project"), 1.0);
    let moon = Item::Project {
        project: crate::name!("launch_moon_landing"),
    };
    let mut unpaced = g.clone();
    unpaced.ai_space_project_cost_pct = None;
    assert!(
        (g.item_cost_for(1, &moon) - 1.5 * unpaced.item_cost_for(1, &moon)).abs() <= 2.0,
        "the rival pays half again"
    );
    assert_eq!(g.item_cost_for(0, &moon), unpaced.item_cost_for(0, &moon));
}

#[cfg(any())]
fn the_setting_survives_a_save_and_is_absent_unset() {
    let g = paced();
    let restored: Game = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
    assert_eq!(restored.ai_space_project_cost_pct, Some(150));
    let plain = Game::new_full(2, 30, 18, 4_291, 300, 0, false);
    assert_eq!(
        plain.space_project_cost_scale(1, "launch_moon_landing"),
        1.0
    );
    assert!(!serde_json::to_string(&plain)
        .unwrap()
        .contains("ai_space_project_cost_pct"));
}

/// Rivals dealt unlike pay each their own price for each project, the same in the
/// game, in the view they plan on and after a save; an exempt seat pays the
/// ordinary one.
#[cfg(any())]
fn unlike_rivals_pay_their_own_price_for_each_project() {
    let launches = crate::rules::space_race::SPACE_RACE;
    let game = |seed: u64| {
        let mut g = Game::new_full(6, 40, 24, 4_291, 300, 0, false);
        g.handicap_exempt.insert(0);
        g.ai_space_project_cost_pct = Some(400);
        g.ai_yield_curve = Some(super::RivalYieldCurve::of_rhai().with_unlike_rivals(seed));
        g
    };
    let prices = |g: &Game, pid: usize| launches.map(|p| g.space_project_cost_scale(pid, p));
    let g = game(983_000_000);
    assert_eq!(prices(&g, 0), [1.0; 4], "the measured seat");
    let all: Vec<f64> = (1..6).flat_map(|pid| prices(&g, pid)).collect();
    assert!(
        all.iter().all(|price| (1.5..=10.3).contains(price)),
        "{all:?}"
    );
    assert!(
        (1..6).any(|pid| prices(&g, pid) != prices(&g, 1)),
        "alike rivals"
    );
    assert!(
        (1..6).any(|pid| prices(&g, pid)[0] != prices(&g, pid)[1]),
        "alike projects"
    );
    assert_ne!(prices(&g, 1), prices(&game(983_000_001), 1), "alike games");
    let view = g.player_decision_view(1);
    assert_eq!(
        prices(&view, 1),
        prices(&g, 1),
        "a rival plans with what it pays"
    );
    let restored: Game = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
    assert_eq!(prices(&restored, 3), prices(&g, 3));
    // Over many games the middle price is the one the field is set.
    let mut g = g;
    let mut below = 0;
    for seed in 0..200 {
        g.ai_yield_curve = Some(super::RivalYieldCurve::of_rhai().with_unlike_rivals(seed));
        let dealt = (1..6).flat_map(|pid| prices(&g, pid));
        below += dealt.filter(|&price| price < 4.0).count();
    }
    assert!(
        (1_800..=2_200).contains(&below),
        "{below} of 4,000 below the middle"
    );
}

/// `ai_late_science_pct`: from the late mark the rival's Science bonus is
/// rescaled so its Science is that share; before it, and for an exempt seat,
/// nothing changes.
#[cfg(any())]
fn late_science_scales_the_rivals_science_from_the_mark() {
    let mut g = Game::new_full(2, 30, 18, 4_292, 300, 0, false);
    g.difficulty = "immortal".to_string();
    g.handicap_exempt.insert(0);
    let before = g.handicap_yield_pct(1).science;
    g.ai_late_science_pct = Some(85);
    g.turn = 1;
    assert_eq!(g.handicap_yield_pct(1).science, before, "before the mark");
    g.turn = g.standard_duration(super::AI_LATE_SCIENCE_FROM_STANDARD);
    let after = g.handicap_yield_pct(1).science;
    assert!(
        ((100.0 + after) - 0.85 * (100.0 + before)).abs() < 1e-9,
        "{before} -> {after}"
    );
    assert_eq!(g.handicap_yield_pct(0).science, 0.0, "exempt");
}

/// `ai_space_tech_floor`: a handicapped AI major may not start a space
/// project before it knows that many techs; an exempt seat and any other
/// project are never held.
#[cfg(any())]
fn the_space_floor_holds_only_the_rivals_space_projects() {
    let mut g = Game::new_full(2, 30, 18, 4_293, 300, 0, false);
    g.handicap_exempt.insert(0);
    assert!(
        g.space_project_tech_floor_met(1, "launch_earth_satellite"),
        "unset"
    );
    g.ai_space_tech_floor = Some(58);
    assert!(!g.space_project_tech_floor_met(1, "launch_earth_satellite"));
    assert!(g.space_project_tech_floor_met(1, "manhattan_project"));
    assert!(
        g.space_project_tech_floor_met(0, "launch_earth_satellite"),
        "exempt"
    );
    let techs: Vec<_> = g.rules.techs.keys().take(58).copied().collect();
    g.players[1].techs.extend(techs);
    assert!(g.space_project_tech_floor_met(1, "launch_earth_satellite"));
}
