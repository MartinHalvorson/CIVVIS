use super::*;

#[test]
fn evangelize_picks_lane_and_housing_beliefs_is_reversible_and_off_by_default() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.evangelize_picks_lane_and_housing_beliefs);
    ai.enable_evangelize_picks_lane_and_housing_beliefs();
    assert!(ai.evangelize_picks_lane_and_housing_beliefs);
    ai.disable_evangelize_picks_lane_and_housing_beliefs();
    assert!(!ai.evangelize_picks_lane_and_housing_beliefs);
}

#[test]
fn culture_and_science_lanes_price_gurdwara_meeting_house_and_defender_above_generic_fallbacks() {
    let mut g = Game::new_full(2, 24, 16, 72_001, 200, 0, false);
    g.current = 0;
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|u| g.units[u].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let cap = g.player_city_ids(0)[0];
    g.cities.get_mut(&cap).unwrap().pop = 5;

    let off = AdvancedAi::new();
    assert_eq!(
        off.evangelize_belief_board_bonus(&g, 0, GrandStrategy::Culture, "gurdwara"),
        0
    );

    let mut on = AdvancedAi::new();
    on.enable_evangelize_picks_lane_and_housing_beliefs();
    // Culture: Gurdwara (+3 Food +2 Housing) outranks Cathedral (300 - 110 = 190 vs 100 + 255+).
    let culture_gurdwara =
        100 + on.evangelize_belief_board_bonus(&g, 0, GrandStrategy::Culture, "gurdwara");
    let culture_cathedral =
        300 + on.evangelize_belief_board_bonus(&g, 0, GrandStrategy::Culture, "cathedral");
    assert!(
        culture_gurdwara > culture_cathedral,
        "Gurdwara ({culture_gurdwara}) should outrank single-slot Cathedral ({culture_cathedral})"
    );

    // Religion: Missionary Zeal outranks generic Wat/Pagoda fallbacks.
    let rel_zeal =
        100 + on.evangelize_belief_board_bonus(&g, 0, GrandStrategy::Religion, "missionary_zeal");
    let rel_wat = 180 + on.evangelize_belief_board_bonus(&g, 0, GrandStrategy::Religion, "wat");
    assert!(
        rel_zeal > rel_wat,
        "Missionary Zeal ({rel_zeal}) should outrank Wat ({rel_wat}) for Religion"
    );

    // Science: Gurdwara and Meeting House outrank Mosque/Pagoda fallbacks.
    let sci_gurdwara =
        100 + on.evangelize_belief_board_bonus(&g, 0, GrandStrategy::Science, "gurdwara");
    let sci_mosque =
        180 + on.evangelize_belief_board_bonus(&g, 0, GrandStrategy::Science, "mosque");
    assert!(
        sci_gurdwara > sci_mosque,
        "Gurdwara ({sci_gurdwara}) should outrank Mosque ({sci_mosque}) for Science"
    );
}
