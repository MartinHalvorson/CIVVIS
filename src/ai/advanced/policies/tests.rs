//! The final strategic deck can only upgrade a card that releases a wildcard.

use super::*;

fn monarchy(economic: &str, overflow: [&str; 2]) -> Game {
    let mut g = Game::new(2, 24, 16, 132_009, 200, 0);
    let unit = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit }).unwrap();
    let cid = g.player_city_ids(0)[0];
    let city = g.cities.get_mut(&cid).unwrap();
    city.districts.insert(crate::name!("campus"), city.pos);
    g.players[0].government = Some("monarchy".into());
    g.players[0].policies = [
        "discipline",
        "limes",
        "merchant_confederation",
        economic,
        overflow[0],
        overflow[1],
    ]
    .into_iter()
    .map(Name::new)
    .collect();
    assert_eq!(g.gov_slots(0).wildcard, 2);
    std::sync::Arc::make_mut(&mut g.host)
        .host_policy_choices
        .insert(0, BTreeSet::from([crate::name!("gov_classical_republic")]));
    g
}

#[test]
fn republican_legacy_upgrades_either_half_without_spending_the_science_card() {
    for card in ["liberalism", "insulae"] {
        let mut g = monarchy(card, ["natural_philosophy", "urban_planning"]);
        let mut expected = g.players[0].policies.clone();
        expected.remove(&Name::new(card));
        expected.insert(crate::name!("gov_classical_republic"));
        AdvancedAi::targeting(VictoryTarget::Science).strategic_policies(
            &mut g,
            0,
            GrandStrategy::Science,
        );
        assert_eq!(g.players[0].policies, expected);
    }
}

#[test]
fn republican_legacy_cannot_fit_a_typed_economic_slot_or_take_an_unrelated_card() {
    for mut g in [
        monarchy("liberalism", ["strategos", "inspiration"]),
        monarchy("civil_prestige", ["natural_philosophy", "urban_planning"]),
    ] {
        let before = g.players[0].policies.clone();
        AdvancedAi::targeting(VictoryTarget::Science).strategic_policies(
            &mut g,
            0,
            GrandStrategy::Science,
        );
        assert_eq!(g.players[0].policies, before);
    }
}

#[test]
fn liberalism_cannot_push_out_an_earned_republican_legacy() {
    let mut g = monarchy("new_deal", ["civil_prestige", "gov_classical_republic"]);
    g.players[0]
        .civics
        .insert(crate::name!("the_enlightenment"));
    std::sync::Arc::make_mut(&mut g.host)
        .host_policy_choices
        .insert(0, BTreeSet::from([crate::name!("liberalism")]));
    assert!(g
        .available_policies(0)
        .contains(&crate::name!("liberalism")));
    let before = g.players[0].policies.clone();
    AdvancedAi::new().strategic_policies(&mut g, 0, GrandStrategy::Recovery);
    assert_eq!(g.players[0].policies, before);
}

#[test]
fn a_displaced_republican_legacy_can_still_upgrade_liberalism() {
    let legacy = crate::name!("gov_classical_republic");
    let market = crate::name!("market_economy");
    for offered in [true, false] {
        let mut g = monarchy("liberalism", ["civil_prestige", "gov_classical_republic"]);
        g.players[0].civics.insert(crate::name!("capitalism"));
        let mut menu = BTreeSet::from([market]);
        if offered {
            menu.insert(legacy);
        }
        std::sync::Arc::make_mut(&mut g.host)
            .host_policy_choices
            .insert(0, menu);
        assert!(!g.available_policies(0).contains(&legacy));

        // Recovery keeps Liberalism and Civil Prestige ahead of Market Economy.
        // The legacy must give way first. It can return in Liberalism's place
        // only when the host still offers it after that swap.
        let mut expected = g.players[0].policies.clone();
        expected.remove(&if offered {
            crate::name!("liberalism")
        } else {
            legacy
        });
        expected.insert(market);
        AdvancedAi::new().strategic_policies(&mut g, 0, GrandStrategy::Recovery);
        assert_eq!(g.players[0].policies, expected, "legacy offered: {offered}");
    }
}

#[test]
fn six_player_wartime_limes_slots_for_active_walls_and_spares_solvency_cards() {
    let mut g = Game::new_full(6, 36, 24, 132_041, 250, 0, false);
    for pid in 0..6 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| g.units[unit].kind == "settler")
            .unwrap();
        let pos = g.units[&settler].pos;
        g.found_city_for(pid, pos, None);
        g.remove_unit(settler);
    }
    let cid = g.player_city_ids(0)[0];
    g.players[0].techs.insert(crate::name!("masonry"));
    g.players[0].civics.extend([
        crate::name!("code_of_laws"),
        crate::name!("craftsmanship"),
        crate::name!("political_philosophy"),
        crate::name!("defensive_tactics"),
    ]);
    g.players[0].government = Some("oligarchy".into());
    g.players[0].policies = [
        "discipline",
        "conscription",
        "urban_planning",
        "charismatic_leader",
    ]
    .into_iter()
    .map(Name::new)
    .collect();
    g.cities.get_mut(&cid).unwrap().queue = vec![Item::Building {
        building: crate::name!("walls"),
    }];
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_walls_for_the_war_front();
    assert_eq!(ai.wartime_limes_window(&g, 0, true), Some(1));
    ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
    assert!(
        g.players[0].policies.contains(&crate::name!("limes")),
        "6P wartime wall build slots Limes: {:?}",
        g.players[0].policies
    );
    assert!(
        g.players[0]
            .policies
            .contains(&crate::name!("conscription")),
        "Limes must not displace Conscription"
    );
    assert!(
        !g.players[0].policies.contains(&crate::name!("discipline")),
        "Limes displaces routine military card Discipline"
    );

    // At peace without a threat, wartime Limes stands down.
    g.at_war.clear();
    assert_eq!(ai.wartime_limes_window(&g, 0, false), None);
}

/// A Dark Age seat with a domestic route, for which Isolationism is the best
/// card on the menu and Survey the only other one.
fn dark_age_seat() -> Game {
    let mut g = Game::new_full(2, 24, 16, 132_010, 200, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let home = g.player_city_ids(0)[0];
    let site = g.cities[&home].pos;
    let second = crate::ai::advanced::tests::found_nearby_test_city(&mut g, 0, site);
    g.routes.push(crate::game::TradeRoute {
        origin: home,
        dest: second,
        owner: 0,
        ends: 90,
    });
    g.world_era = 1;
    g.players[0].civics.insert(crate::name!("code_of_laws"));
    g.players[0].age = "dark".into();
    g.players[0].government = Some("classical_republic".into());
    std::sync::Arc::make_mut(&mut g.host)
        .host_policy_choices
        .insert(
            0,
            BTreeSet::from([crate::name!("isolationism"), crate::name!("survey")]),
        );
    g.board_written();
    g
}

#[test]
fn the_review_leaves_dark_age_cards_to_the_plan() {
    let deck = |left_to_the_plan: bool| {
        let mut g = dark_age_seat();
        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        ai.base.dark_cards_are_the_plans = left_to_the_plan;
        ai.base
            .research_without_government_with_pool(&mut g, 0, None);
        ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
        g.players[0].policies.iter().copied().collect::<Vec<_>>()
    };
    // Slotted by the review and taken out by the plan: the slot stands empty.
    assert!(deck(false).is_empty());
    assert_eq!(deck(true), [crate::name!("survey")]);
}
