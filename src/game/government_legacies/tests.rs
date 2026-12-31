//! A government's card is earned by its tier's Plaza building and pays what
//! the government paid.

use super::*;

fn board(government: &str) -> (Game, u32) {
    let mut g = Game::new_full(2, 24, 16, 208, 200, 0, false);
    let cid = g.found_city_for(0, (6, 8), None);
    g.install_government(0, government);
    (g, cid)
}

fn complete(g: &mut Game, cid: u32, building: &str) {
    assert!(g.complete_item(
        0,
        cid,
        &Item::Building {
            building: Name::new(building),
        },
    ));
}

fn offered(g: &Game) -> Vec<String> {
    g.available_policies(0)
        .iter()
        .filter(|card| card.as_str().starts_with("gov_"))
        .map(|card| card.to_string())
        .collect()
}

fn slot(g: &mut Game, card: &str) {
    g.apply(
        0,
        &Action::SlotPolicy {
            policy: Name::new(card),
        },
    )
    .unwrap();
}

fn hold(g: &mut Game, card: &str) {
    g.players[0].policies.insert(Name::new(card));
    g.board_written();
}

fn fields(effects: &GovEffects) -> serde_json::Map<String, serde_json::Value> {
    serde_json::to_value(effects)
        .unwrap()
        .as_object()
        .unwrap()
        .clone()
}

#[test]
fn a_card_pays_its_governments_own_numbers_and_every_one_is_added() {
    let rules = Rules::embedded();
    let none = fields(&GovEffects::default());
    let mut cards = 0;
    for (card, spec) in rules.policies.iter() {
        let Some(kept) = spec.legacy_effects.as_deref() else {
            continue;
        };
        cards += 1;
        let government = fields(&rules.governments[spec.legacy_of.unwrap().as_str()].effects);
        let mut summed = GovEffects::default();
        summed.add_legacy(kept);
        let summed = fields(&summed);
        for (key, value) in fields(kept) {
            if value == none[&key] {
                continue;
            }
            assert_eq!(value, government[&key], "{card}: {key}");
            // Strength is added to each unit, not to the player.
            if !key.ends_with("combat_strength") {
                assert_eq!(value, summed[&key], "{card}: {key} is dropped");
            }
        }
    }
    assert_eq!(cards, 8);
}

/// `civvis-t12-20261222T145845Z`: Monarchy, then Merchant Republic, the
/// second-tier Plaza building under it, then Communism. The host offered the
/// Merchant Republic's card and never Monarchy's.
#[test]
fn a_tiers_building_fixes_the_last_government_of_that_tier() {
    let (mut g, cid) = board("classical_republic");
    complete(&mut g, cid, "ancestral_hall");
    g.install_government(0, "monarchy");
    assert_eq!(offered(&g), ["gov_classical_republic"]);
    g.install_government(0, "merchant_republic");
    complete(&mut g, cid, "foreign_ministry");
    assert_eq!(offered(&g), ["gov_classical_republic"]);
    g.install_government(0, "communism");
    assert_eq!(
        offered(&g),
        ["gov_classical_republic", "gov_merchant_republic"]
    );
    g.install_government(0, "monarchy");
    g.install_government(0, "democracy");
    assert_eq!(
        offered(&g),
        ["gov_classical_republic", "gov_merchant_republic"]
    );
    complete(&mut g, cid, "royal_society");
    g.install_government(0, "digital_democracy");
    assert_eq!(
        offered(&g),
        [
            "gov_classical_republic",
            "gov_democracy",
            "gov_merchant_republic"
        ]
    );
}

/// `solo-20261224T081825Z-p1`: Autocracy to Monarchy, with the card on offer
/// the turn Monarchy began.
#[test]
fn autocracys_card_pays_for_the_palace_and_the_plaza() {
    let (mut g, cid) = board("autocracy");
    crate::game::install_test_district(&mut g, cid, "government_plaza");
    complete(&mut g, cid, "ancestral_hall");
    g.install_government(0, "monarchy");
    assert_eq!(offered(&g), ["gov_autocracy"]);
    let before = g.city_yields(cid);
    slot(&mut g, "gov_autocracy");
    let after = g.city_yields(cid);
    assert_eq!(after.food, before.food + 2.0);
    assert_eq!(after.production, before.production + 2.0);
    assert_eq!(after.culture, before.culture + 2.0);
    assert_eq!(after.faith, before.faith + 2.0);
    // Not Autocracy's 10% toward Wonders.
    assert_eq!(g.gov_effects(0).wonder_production_pct, 0.0);

    g.players[0].anarchy_turns = 1;
    assert_eq!(
        g.gov_effects(0).government_building_yields,
        Yields::default()
    );
    g.players[0].anarchy_turns = 0;
    g.install_government(0, "autocracy");
    assert!(g.players[0].policies.is_empty());
    assert!(offered(&g).is_empty());
}

#[test]
fn the_deck_reader_knows_a_legacy_card_can_move_a_city() {
    let (g, cid) = board("monarchy");
    let trace = g.trace_policy_reads(0);
    g.city_yields(cid);
    let reads = trace.finish();
    for card in ["gov_autocracy", "gov_monarchy", "gov_communism"] {
        assert!(!reads.card_is_inert(&g.rules, Name::new(card)), "{card}");
    }
}

#[test]
fn the_war_governments_cards_reach_the_units_their_governments_did() {
    let (mut g, _) = board("monarchy");
    let warrior = g.spawn_test_unit("warrior", 0, (9, 8));
    let archer = g.spawn_test_unit("archer", 0, (10, 8));
    let strengths = |g: &Game| {
        [warrior, archer].map(|uid| {
            let unit = &g.units[&uid];
            [
                g.unit_strength(unit, false),
                g.unit_strength(unit, true),
                g.unit_ranged_strength(unit),
            ]
        })
    };
    let bare = strengths(&g);
    let mut oligarch = g.clone();
    hold(&mut oligarch, "gov_oligarchy");
    let [melee, ranged] = strengths(&oligarch);
    assert_eq!(melee, [bare[0][0] + 4.0, bare[0][1] + 4.0, 0.0]);
    assert_eq!(ranged, bare[1]);

    hold(&mut g, "gov_fascism");
    let [melee, ranged] = strengths(&g);
    assert_eq!(melee, [bare[0][0] + 5.0, bare[0][1], 0.0]);
    assert_eq!(ranged, [bare[1][0] + 5.0, bare[1][1], bare[1][2] + 5.0]);
    assert_eq!(g.gov_effects(0).war_weariness_reduction_pct, -20.0);
}

#[test]
fn strengths_read_together_are_those_read_alone() {
    for (government, card) in [
        ("fascism", "gov_oligarchy"),
        ("oligarchy", "gov_fascism"),
        ("monarchy", "gov_fascism"),
    ] {
        let (mut g, _) = board(government);
        hold(&mut g, card);
        for (kind, at) in [
            ("warrior", (9, 8)),
            ("archer", (10, 8)),
            ("settler", (8, 8)),
        ] {
            let uid = g.spawn_test_unit(kind, 0, at);
            let unit = &g.units[&uid];
            assert_eq!(
                g.government_strengths(unit),
                (
                    g.government_strength(unit),
                    g.government_attack_strength(unit)
                ),
                "{kind} under {government} with {card}"
            );
            assert_eq!(
                g.unit_strengths(unit),
                (g.unit_strength(unit, false), g.unit_strength(unit, true)),
                "{kind} under {government} with {card}"
            );
        }
    }
}
