use super::*;

#[cfg(any())]
fn large_no_barbarians_board_arms_space_city_production_focus_with_parity() {
    let mut g = Game::new_full(6, 74, 46, 91_210, 250, 0, false);
    g.barb_pid = None;

    let adaptive = AdvancedAi {
        victory_planning: true,
        ..Default::default()
    };
    assert!(!adaptive.space_city_leans_on_production());
    assert!(adaptive.space_city_focus_auto_armed(&g));

    let mut frozen = adaptive.clone();
    frozen.set_rival_rules_frozen();
    assert!(!frozen.space_city_focus_auto_armed(&g));

    let mut with_barbs = g.clone();
    with_barbs.barb_pid = Some(5);
    assert!(!adaptive.space_city_focus_auto_armed(&with_barbs));

    let small = Game::new_full(2, 24, 16, 91_210, 250, 0, false);
    assert!(!adaptive.space_city_focus_auto_armed(&small));
}
