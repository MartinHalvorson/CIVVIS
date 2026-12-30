//! BBG 7.5.1 uses world eras for João's capacity and the owner's research
//! for each of Portugal's international yield modifiers.
use super::*;

fn portugal(rules: BaseRuleset) -> (Game, u32, u32, u32) {
    let (mut g, home, second, abroad) = three_cities_with("Portugal", rules);
    led_by(&mut g, 0, "LEADER_JOAO_III");
    (g, home, second, abroad)
}

#[test]
fn starting_era_and_later_eras_each_count_once_and_foreign_trade_still_unlocks_the_trader() {
    for rules in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let (mut g, home, ..) = portugal(rules);
        g.players[0].met.clear();
        assert_eq!(g.trade_capacity(0), 1);
        g.record_contact(0, 1);
        assert_eq!(g.trade_capacity(0), 1);
        let trader = Item::Unit {
            unit: crate::name!("trader"),
        };
        assert!(!g.can_produce(0, home, &trader));
        g.players[0].civics.insert(crate::name!("foreign_trade"));
        assert_eq!(g.trade_capacity(0), 2);
        assert!(g.can_produce(0, home, &trader));
        g.world_era = 1;
        assert_eq!(g.trade_capacity(0), 3);
        g.world_era = 2;
        assert_eq!(g.trade_capacity(0), 4);
        let mut reloaded: Game = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
        assert_eq!(reloaded.trade_capacity(0), 4);
        reloaded.start_era = 2;
        assert_eq!(reloaded.trade_capacity(0), 2, "no credit for earlier eras");
        led_by(&mut reloaded, 0, "LEADER_OTHER");
        assert_eq!(reloaded.trade_capacity(0), 1);
        Arc::make_mut(&mut g.observed_trade_capacity).insert(0, 9);
        assert_eq!(
            g.trade_capacity(0),
            9,
            "the host already included the trait"
        );
    }
}

#[test]
fn meeting_the_other_nine_players_cannot_grant_trade_slots_in_cpl_practice() {
    let leaders = [
        "JOAO_III",
        "BARBAROSSA",
        "POUNDMAKER",
        "AMANITORE",
        "JAYAVARMAN",
        "LADY_SIX_SKY",
        "PACHACUTI",
        "PEDRO",
        "PETER_GREAT",
        "SEONDEOK",
    ]
    .map(|key| format!("LEADER_{key}"));
    let mut g = Game::new_ffa_practice(700_229, MapScript::Pangaea, &leaders).unwrap();
    assert_eq!(g.trade_capacity(0), 1);
    for opponent in 1..10 {
        g.record_contact(0, opponent);
    }
    g.players[0].civics.insert(crate::name!("foreign_trade"));
    g.world_era = 2;
    assert_eq!(g.trade_capacity(0), 4);
    let view = g.player_decision_view(0);
    assert_eq!(view.trade_capacity(0), 4);
    assert_eq!(view.player_decision_view(0).trade_capacity(0), 4);
}

#[test]
fn international_percentages_belong_to_the_owner_and_start_independently() {
    let plain = pays(2.0, 4.0, 6.0, 2.0, 4.0, 8.0);
    for rules in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let (mut g, home, second, abroad) = portugal(rules);
        g.players[1]
            .techs
            .extend([crate::name!("cartography"), crate::name!("education")]);
        g.players[1].civics.insert(crate::name!("medieval_faires"));
        for mask in 0..8 {
            let mut board = g.clone();
            let mut paid = plain;
            if mask & 1 != 0 {
                board.players[0].techs.insert(crate::name!("cartography"));
                paid.gold = 9.0;
            }
            if mask & 2 != 0 {
                board.players[0].techs.insert(crate::name!("education"));
                paid.science = 3.0;
            }
            if mask & 4 != 0 {
                board.players[0]
                    .civics
                    .insert(crate::name!("medieval_faires"));
                paid.culture = 6.0;
            }
            let send =
                |a, b| board.with_leader_route_yields(&board.cities[&a], &board.cities[&b], plain);
            assert_eq!(send(home, abroad), paid);
            assert_eq!(send(home, second), plain);
            assert_eq!(send(abroad, home), plain);
            assert_eq!(board.with_arrival_percents(0, plain), paid);
            assert_eq!(board.with_arrival_percents(1, plain), plain);
        }
    }
}

#[test]
fn a_portuguese_quote_and_the_city_payment_agree_before_and_after_research() {
    for rules in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let (mut g, home, _, abroad) = portugal(rules);
        build(
            &mut g,
            abroad,
            &["campus", "commercial_hub", "theater_square", "holy_site"],
        );
        let plain = pays(0.0, 0.0, 6.0, 1.0, 1.0, 1.0);
        assert_eq!(g.quoted_route_yields(0, home, abroad), plain);
        // `sent` subtracts two fractional city totals. A unit of Culture
        // can come back as 0.9999999999999998 even with an exact quote.
        let paid = sent(&mut g, 0, home, abroad).0;
        for (actual, expected) in [
            (paid.food, plain.food),
            (paid.production, plain.production),
            (paid.gold, plain.gold),
            (paid.science, plain.science),
            (paid.culture, plain.culture),
            (paid.faith, plain.faith),
        ] {
            assert!((actual - expected).abs() < 1e-9, "{paid:?} vs {plain:?}");
        }
        g.players[0]
            .techs
            .extend([crate::name!("cartography"), crate::name!("education")]);
        g.players[0].civics.insert(crate::name!("medieval_faires"));
        let bonus = pays(0.0, 0.0, 9.0, 1.5, 1.5, 1.0);
        assert_eq!(g.quoted_route_yields(0, home, abroad), bonus);
        assert_eq!(g.whole_route_yields(&g.routes[0]), bonus);
        let observed = pays(0.0, 1.0, 7.5, 1.5, 1.0, 0.0);
        Arc::make_mut(&mut g.observed_route_yields).insert((home, abroad), observed);
        assert_eq!(g.whole_route_yields(&g.routes[0]), observed);
    }
}

#[test]
fn portuguese_arrival_gold_waits_for_cartography_on_actual_routes() {
    for rules in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        for learned in [false, true] {
            let (mut g, home, _, abroad) = portugal(rules);
            g.cities
                .get_mut(&home)
                .unwrap()
                .great_person_foreign_route_gold = 2.0;
            if learned {
                g.players[0].techs.insert(crate::name!("cartography"));
            }
            let earned = sent(&mut g, 1, abroad, home).1;
            let expected = if learned || rules == BaseRuleset::Civ6 {
                3.0
            } else {
                2.0
            };
            assert_eq!(earned.gold, expected);
        }
    }
}
