//! Prices for the three separate Ngazargamu purchase modifiers.
use super::*;
use crate::game::city_state_unique_tests::{add_city_state, install_district, make_suzerain};
use crate::setup::BaseRuleset;

fn market(rules: BaseRuleset) -> (Game, u32, usize) {
    let mut game = Game::new_with(GameOptions {
        base_ruleset: rules,
        civs: vec!["LEADER_TRAJAN".into(), "LEADER_CLEOPATRA".into()],
        randomize_civs: true,
        barbarians: false,
        ..GameOptions::new(2, 34, 22, 89131, 250, 0)
    });
    for id in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(id);
    }
    game.cities.clear();
    let minor = add_city_state(&mut game, "Ngazargamu");
    let city = game.place_city(0, (5, 7), None);
    game.place_city(minor, (8, 13), None);
    game.record_contact(0, minor);
    install_district(&mut game, city, "encampment");
    make_suzerain(&mut game, 0, minor);
    (game, city, minor)
}

#[test]
fn league_counts_one_first_tier_including_the_two_replacements() {
    for rules in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let (mut game, city, minor) = market(rules);
        let discount = |g: &Game| {
            let buyer = Buyer::of(g, 0);
            Shop::of(&buyer, city).unwrap().encampment_discount()
        };
        assert_eq!(discount(&game), 0.0);
        for name in ["barracks", "stable", "basilikoi_paides", "ordu"] {
            game.cities
                .get_mut(&city)
                .unwrap()
                .buildings
                .insert(Name::new(name));
            assert_eq!(discount(&game), 10.0, "{rules:?} {name}");
            game.cities
                .get_mut(&city)
                .unwrap()
                .buildings
                .remove(&Name::new(name));
        }
        for (name, rate) in [
            ("barracks", 10.0),
            ("stable", 10.0),
            ("armory", 20.0),
            ("military_academy", 30.0),
        ] {
            game.cities
                .get_mut(&city)
                .unwrap()
                .buildings
                .insert(Name::new(name));
            assert_eq!(discount(&game), rate);
        }
        game.cities
            .get_mut(&city)
            .unwrap()
            .pillaged_buildings
            .insert(crate::name!("armory"));
        assert_eq!(discount(&game), 20.0);
        make_suzerain(&mut game, 1, minor);
        assert_eq!(discount(&game), 0.0);
    }
}

#[test]
fn model_prices_only_discount_eligible_purchases_in_the_buying_city() {
    for (rules, rate) in [
        (BaseRuleset::Civ6, 20.0),
        (BaseRuleset::Bbg, 10.0),
        (BaseRuleset::CplPractice, 10.0),
    ] {
        let (mut game, city, _) = market(rules);
        let price = |g: &Game, kind: &str, coin| {
            let buyer = Buyer::of(g, 0);
            let shop = Shop::of(&buyer, city).unwrap();
            let unit = Name::new(kind);
            shop.model_unit_price(unit, &g.rules.units[unit], 0, coin)
        };
        let costs = |g: &Game| {
            [
                ("warrior", Currency::Gold),
                ("warrior", Currency::Faith),
                ("battering_ram", Currency::Gold),
                ("galley", Currency::Gold),
                ("builder", Currency::Gold),
            ]
            .map(|(kind, coin)| price(g, kind, coin))
        };
        let base = costs(&game);
        game.cities
            .get_mut(&city)
            .unwrap()
            .buildings
            .insert(crate::name!("barracks"));
        let bought = costs(&game);
        for i in 0..3 {
            assert!(bought[i] < base[i], "{rules:?} {i} {bought:?} {base:?}");
        }
        assert_eq!(&bought[3..], &base[3..]);
        let buyer = Buyer::of(&game, 0);
        assert_eq!(Shop::of(&buyer, city).unwrap().encampment_discount(), rate);
    }
}
