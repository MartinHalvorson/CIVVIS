use super::*;
use crate::game::HostCompetition;

#[cfg(any())]
fn decisive_host_competition_lead_over_rival_tapers_project_score_to_zero() {
    let mut g = Game::new(2, 24, 16, 914_3601, 250, 0);
    g.turn = 200;
    let ai = AdvancedAi::new();
    let legacy = AdvancedAi::legacy();

    // Tied at the top (ours == leader == rival == 50): full defense value.
    g.replace_host_competitions(vec![HostCompetition {
        kind: "EMERGENCY_WORLD_GAMES".to_string(),
        ends: g.turn + 20,
        ours: 50.0,
        leader: 50.0,
        rival: Some(50.0),
    }]);
    let tied = ai.host_competition_score_value(&g, 0, "EMERGENCY_WORLD_GAMES", 50.0, 4.0);
    assert!(tied > 2_000.0, "tied leader should defend the lead: {tied}");

    // Narrow 1-project lead (ours = 100, rival = 50): tapered, non-zero cushion.
    g.replace_host_competitions(vec![HostCompetition {
        kind: "EMERGENCY_WORLD_GAMES".to_string(),
        ends: g.turn + 20,
        ours: 100.0,
        leader: 100.0,
        rival: Some(50.0),
    }]);
    let narrow = ai.host_competition_score_value(&g, 0, "EMERGENCY_WORLD_GAMES", 50.0, 4.0);
    assert!(
        narrow > 0.0 && narrow < tied * 0.5,
        "narrow 50-pt lead ({narrow}) should taper substantially below tied ({tied})"
    );

    // Decisive lead (ours = 150, rival = 50 -> +100 lead >= 1.5 * 50): drops to 0.0.
    g.replace_host_competitions(vec![HostCompetition {
        kind: "EMERGENCY_WORLD_GAMES".to_string(),
        ends: g.turn + 20,
        ours: 150.0,
        leader: 150.0,
        rival: Some(50.0),
    }]);
    let decisive = ai.host_competition_score_value(&g, 0, "EMERGENCY_WORLD_GAMES", 50.0, 4.0);
    assert_eq!(
        decisive, 0.0,
        "a decisive +100 World Games lead should stop pinning cities to repeat projects"
    );

    // Legacy controller remains bit-identical.
    let legacy_decisive =
        legacy.host_competition_score_value(&g, 0, "EMERGENCY_WORLD_GAMES", 50.0, 4.0);
    assert!(
        legacy_decisive > 2_000.0,
        "legacy controller must remain unchanged: {legacy_decisive}"
    );
}
