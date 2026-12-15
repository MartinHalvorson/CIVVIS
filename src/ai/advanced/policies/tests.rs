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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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
