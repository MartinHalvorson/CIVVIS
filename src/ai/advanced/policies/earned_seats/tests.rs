use super::*;
use crate::game::{GameOptions, TradeRoute};
use crate::rules::Yields;
use crate::setup::BaseRuleset;
use std::sync::Arc;

/// Four cities among mines, each with a Campus and one Amenity below the next step, no Theater
/// Square for the seated Aesthetics, and Liberalism on the menu.
fn one_amenity_below_the_step(ruleset: BaseRuleset) -> Game {
    let mut g = Game::new_with(GameOptions {
        base_ruleset: ruleset,
        ..GameOptions::new(2, 32, 20, 22_024, 250, 0)
    });
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = true;
        tile.resource = None;
        tile.improvement = None;
    }
    let cities = [(6, 6), (12, 6), (6, 12), (12, 12)].map(|(x, y)| {
        let city = g.found_city_for(0, crate::hex::offset_to_axial(x, y), None);
        crate::game::install_test_district(&mut g, city, "campus");
        city
    });
    g.found_city_for(1, crate::hex::offset_to_axial(25, 10), None);
    for tile in g.map.tiles.values_mut() {
        if tile.district.is_none() {
            tile.improvement = Some(crate::name!("mine"));
        }
    }
    let player = &mut g.players[0];
    player.government = Some("chiefdom".into());
    for civic in [
        "code_of_laws",
        "feudalism",
        "the_enlightenment",
        "medieval_faires",
    ] {
        player.civics.insert(Name::new(civic));
    }
    player.policies = [crate::name!("aesthetics")].into_iter().collect();
    for city in cities {
        for pop in 1..30 {
            g.cities.get_mut(&city).unwrap().pop = pop;
            g.board_written();
            if g.city_amenity_surplus(&g.cities[&city]) == -1 {
                break;
            }
        }
        assert_eq!(g.city_amenity_surplus(&g.cities[&city]), -1);
    }
    assert!(g
        .available_policies(0)
        .contains(&crate::name!("liberalism")));
    g
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    if gene {
        ai.enable_plan_cards_earn_their_seats();
    }
    ai
}

/// The plan's Aesthetics, seated and protected, without the rest of the review.
fn review(ai: &AdvancedAi, g: &mut Game, change: impl FnOnce(&mut Deck)) {
    review_for(GrandStrategy::Science, ai, g, change);
}

fn review_for(
    objective: GrandStrategy,
    ai: &AdvancedAi,
    g: &mut Game,
    change: impl FnOnce(&mut Deck),
) {
    let now = ai.policy_outlook(g, 0, objective);
    let mut deck = Deck {
        cards: vec!["aesthetics"],
        protected: ["aesthetics"].into_iter().collect(),
        ..Deck::default()
    };
    change(&mut deck);
    ai.seat_what_earns_more(g, &now, &deck);
}

fn holds(g: &Game, card: &str) -> bool {
    g.players[0].policies.contains(&Name::new(card))
}

#[test]
fn a_better_card_takes_the_seat_only_with_the_gene_and_in_a_league_game() {
    for (ruleset, gene, leaves) in [
        (BaseRuleset::Bbg, true, true),
        (BaseRuleset::Bbg, false, false),
        (BaseRuleset::Civ6, true, false),
    ] {
        let mut g = one_amenity_below_the_step(ruleset);
        review(&seat(gene), &mut g, |_| {});
        assert_eq!(holds(&g, "liberalism"), leaves, "{ruleset:?} {gene}");
        assert_eq!(holds(&g, "aesthetics"), !leaves);
    }
}

#[test]
fn a_claimed_card_and_one_that_cannot_be_measured_stay() {
    let ai = seat(true);
    let mut g = one_amenity_below_the_step(BaseRuleset::Bbg);
    review(&ai, &mut g, |deck| deck.race = Some("aesthetics"));
    assert!(holds(&g, "aesthetics"));
    let mut g = one_amenity_below_the_step(BaseRuleset::Bbg);
    g.players[0].policies = [crate::name!("serfdom")].into_iter().collect();
    g.board_written();
    review(&ai, &mut g, |_| {});
    assert!(holds(&g, "serfdom"));
}

/// What its cards do for Missionaries is not in the price.
#[test]
fn a_religion_plan_keeps_its_cards() {
    let mut g = one_amenity_below_the_step(BaseRuleset::Bbg);
    let mut open = AdvancedAi::new();
    open.enable_plan_cards_earn_their_seats();
    review_for(GrandStrategy::Religion, &open, &mut g, |_| {});
    assert!(holds(&g, "aesthetics"));
    let mut religion = AdvancedAi::targeting(VictoryTarget::Religion);
    religion.enable_plan_cards_earn_their_seats();
    review(&religion, &mut g, |_| {});
    assert!(holds(&g, "aesthetics"));
    review_for(GrandStrategy::Science, &open, &mut g, |_| {});
    assert!(holds(&g, "liberalism"));
}

#[test]
fn a_card_civ_vi_does_not_offer_stays_outside() {
    let mut g = one_amenity_below_the_step(BaseRuleset::Bbg);
    Arc::make_mut(&mut g.host)
        .host_policy_choices
        .insert(0, [crate::name!("serfdom")].into_iter().collect());
    review(&seat(true), &mut g, |_| {});
    assert!(!holds(&g, "liberalism"));
}

/// Civ VI's own figure for a route does not move when a card is tried. The card is priced on
/// the modeled route, and the figure stays as it was read.
#[test]
fn a_route_card_is_priced_on_a_live_board() {
    let mut g = one_amenity_below_the_step(BaseRuleset::Bbg);
    let mut cities = g.player_city_ids(0);
    cities.sort();
    let (home, other) = (cities[0], cities[1]);
    // Nothing lacks an Amenity here, so that only the routes speak.
    for city in cities {
        g.cities.get_mut(&city).unwrap().pop = 1;
    }
    g.players[0].civics.insert(crate::name!("ideology"));
    for _ in 0..4 {
        g.routes.push(TradeRoute {
            origin: home,
            dest: other,
            owner: 0,
            ends: g.turn + 30,
        });
    }
    let quote = Yields {
        food: 3.0,
        production: 2.0,
        ..Yields::default()
    };
    Arc::make_mut(&mut g.observed_route_yields).insert((home, other), quote);
    g.board_written();
    let before = Arc::clone(&g.observed_route_yields);
    assert!(g
        .available_policies(0)
        .contains(&crate::name!("collectivization")));
    review(&seat(true), &mut g, |_| {});
    assert!(holds(&g, "collectivization"), "{:?}", g.players[0].policies);
    assert!(Arc::ptr_eq(&before, &g.observed_route_yields));
}
