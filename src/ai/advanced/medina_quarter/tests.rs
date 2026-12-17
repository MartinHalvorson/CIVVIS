//! `medina-quarter-houses-the-districts`: unit tests.
use super::*;
use crate::ai::advanced::{GrandStrategy, StrategicPlan, VictoryTarget};
use crate::game::Action;
use crate::name::Name;

/// Monarchy (2 military, 1 economic, 1 diplomatic, 2 wildcard) with Medieval
/// Faires adopted, `cities` cities of ours, and a Conquest plan. The first
/// `qualifying` cities hold three specialty districts and are housing-bound.
fn empire(cities: usize, qualifying: usize) -> (Game, AdvancedAi) {
    let mut game = Game::new(2, 40, 16, 936_017, 200, 0);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let capital = game.player_city_ids(0)[0];
    let origin = game.cities[&capital].pos;
    let mut ids = vec![capital];
    for step in 1..cities {
        let pos = game
            .map
            .tiles
            .keys()
            .copied()
            .filter(|pos| {
                let tile = &game.map.tiles[pos];
                !game.rules.is_water(tile)
                    && tile.terrain != "mountain"
                    && game
                        .cities
                        .values()
                        .all(|city| game.wdist(city.pos, *pos) >= 5)
                    && game.wdist(origin, *pos) <= 6 + 4 * step as i32
            })
            .min()
            .expect("room for another city");
        ids.push(game.found_city_for(0, pos, None));
    }
    for (index, cid) in ids.iter().enumerate() {
        let city = game.cities.get_mut(cid).unwrap();
        if index < qualifying {
            for district in ["campus", "commercial_hub", "theater_square"] {
                city.districts.insert(Name::new(district), city.pos);
            }
            city.pop = 20;
        } else {
            city.pop = 1;
        }
    }
    game.players[0].government = Some("monarchy".to_string());
    game.players[0].civics.extend([
        crate::name!("code_of_laws"),
        crate::name!("political_philosophy"),
        crate::name!("divine_right"),
        crate::name!("feudalism"),
        crate::name!("medieval_faires"),
    ]);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.plan = Some(StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: game.turn,
        rush: false,
    });
    (game, ai)
}

/// Fill every Monarchy slot: two Economic cards and Urban Planning (a
/// production card) on the economic and wildcard seats, Charismatic Leader
/// on the diplomatic seat, two military cards.
fn full_deck(game: &mut Game) {
    for card in [
        "natural_philosophy",
        "town_charters",
        "urban_planning",
        "charismatic_leader",
        "discipline",
        "survey",
    ] {
        game.players[0].policies.insert(Name::new(card));
    }
}

/// The held cards the housing card may displace, weakest first, with
/// `protected` standing in for the deck's own protections.
fn victims(game: &Game, desired: &[&str], protected: &dyn Fn(&str) -> bool) -> Vec<Name> {
    let mut cards: Vec<Name> = game.players[0]
        .policies
        .iter()
        .filter(|card| {
            AdvancedAi::medina_quarter_may_displace(game, card.as_str())
                && !protected(card.as_str())
        })
        .cloned()
        .collect();
    AdvancedAi::medina_quarter_weakest_first(game, desired, &mut cards);
    cards
}

fn slotted(game: &Game, card: &str) -> bool {
    game.players[0].policies.contains(&Name::new(card))
}

fn medina_lines(ai: &AdvancedAi) -> Vec<String> {
    ai.base
        .journal
        .since(0)
        .thoughts
        .iter()
        .filter(|thought| thought.headline.starts_with("Slotted medina quarter"))
        .map(|thought| format!("{} | {}", thought.headline, thought.detail))
        .collect()
}

#[test]
fn insulae_makes_way_first_and_new_deal_retires_medina_quarter() {
    let mut game = empire(1, 1).0;
    assert_eq!(
        game.rules.policies["medina_quarter"].replaces,
        [crate::name!("insulae")]
    );
    assert_eq!(
        game.rules.policies["new_deal"].replaces,
        [crate::name!("medina_quarter")]
    );
    let card = crate::name!("medina_quarter");
    assert!(game.available_policies(0).contains(&card));
    game.players[0].civics.insert(crate::name!("suffrage"));
    assert!(!game.available_policies(0).contains(&card));

    // An old board can still carry the predecessor into the policy review.
    let (mut game, _) = empire(2, 2);
    for card in ["insulae", "natural_philosophy", "urban_planning"] {
        game.players[0].policies.insert(Name::new(card));
    }
    let desired = ["natural_philosophy"];
    let order = victims(&game, &desired, &|_| false);
    assert_eq!(
        order,
        vec![crate::name!("insulae"), crate::name!("natural_philosophy")],
        "an unwanted card before a wanted one; Urban Planning spared"
    );
    // A protected card is never offered up.
    let protected = victims(&game, &desired, &|card| card == "insulae");
    assert_eq!(protected, vec![crate::name!("natural_philosophy")]);
}

#[test]
fn medina_spares_the_lane_multipliers_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "medina-spares-the-lane-multipliers",
        |ai| ai.medina_spares_the_lane_multipliers,
    );
}

#[test]
fn medina_spares_lane_multipliers_and_lets_them_reclaim_its_slot() {
    let (mut game, mut ai) = empire(2, 2);
    // Keep cities content so `medina-yields-to-the-amenities` does not fire.
    let ids = game.player_city_ids(0);
    let adjustments = std::sync::Arc::make_mut(&mut game.observed_city_amenity_adjustments);
    for cid in ids {
        adjustments.insert(cid, 40);
    }
    full_deck(&mut game);

    // Off: Medina Quarter may displace core multipliers (Natural Philosophy,
    // Scripture, Rationalism, Civil Prestige).
    for card in [
        "natural_philosophy",
        "rationalism",
        "scripture",
        "civil_prestige",
        "liberalism",
    ] {
        assert!(ai.medina_quarter_may_displace_for(&game, card));
        assert!(!ai.lane_multiplier_reclaims_medina_quarter(card, "medina_quarter"));
    }

    // On: core multipliers and Amenity cards are spared and may reclaim Medina
    // Quarter's slot, while routine Economic cards (Insulae, Town Charters)
    // remain displaceable.
    ai.enable_medina_spares_the_lane_multipliers();
    for card in [
        "natural_philosophy",
        "rationalism",
        "scripture",
        "simultaneum",
        "aesthetics",
        "grand_opera",
        "civil_prestige",
        "liberalism",
        "new_deal",
    ] {
        assert!(
            !ai.medina_quarter_may_displace_for(&game, card),
            "{card} must be spared"
        );
        assert!(
            ai.lane_multiplier_reclaims_medina_quarter(card, "medina_quarter"),
            "{card} may reclaim medina_quarter"
        );
    }
    assert!(ai.medina_quarter_may_displace_for(&game, "insulae"));
    assert!(ai.medina_quarter_may_displace_for(&game, "town_charters"));
}
