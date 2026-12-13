//! Compare filtered policy contributions with a full ordered deck scan.

use super::*;
use serde_json::json;

fn scan(g: &Game, effect: &str, unit: Option<&str>) -> f64 {
    let collection = if unit.is_some() {
        ModifierCollection::PlayerUnits
    } else {
        ModifierCollection::PlayerCities
    };
    let attached = g.player_modifier_effect_in_collections(
        0,
        effect,
        &[ModifierCollection::Player, collection],
    );
    if unit.is_none() && !g.rules.effect_index.policies(effect) && g.has_no_attachments(0) {
        return 0.0;
    }
    if g.in_anarchy(0) {
        return attached;
    }
    let window = unit.map(|kind| {
        (
            g.unit_era(kind),
            g.rules.units[kind].promotion_class.as_str(),
        )
    });
    attached
        + g.players[0]
            .policies
            .iter()
            .filter_map(|&name| g.rules.policies.get(name))
            .filter(|spec| {
                window.is_none_or(|(era, class)| {
                    (spec.unit_eras.is_empty() || spec.unit_eras.contains(&era))
                        && !spec
                            .unit_era_gaps
                            .get(class)
                            .is_some_and(|gaps| gaps.contains(&era))
                })
            })
            .filter_map(|spec| spec.effects.get(effect))
            .sum::<f64>()
}

fn check(g: &Game) {
    for effect in g
        .rules
        .effect_index
        .policies
        .keys()
        .copied()
        .chain([crate::name!("unclaimed_key")])
    {
        let text = effect.as_str();
        let expected = scan(g, text, None).to_bits();
        assert_eq!(g.policy_effect(0, text).to_bits(), expected, "{text}");
        assert_eq!(g.policy_effect(0, effect).to_bits(), expected, "{text}");
        for unit in ["warrior", "archer", "builder", "frigate"] {
            assert_eq!(
                g.policy_effect_for_unit(0, text, unit).to_bits(),
                scan(g, text, Some(unit)).to_bits(),
                "{text} for {unit}",
            );
        }
    }
}

#[test]
fn every_key_agrees_for_sparse_full_and_suspended_decks() {
    let mut g = Game::new_full(2, 24, 16, 736801, 140, 0, false);
    let cards: Vec<_> = g.rules.policies.keys().copied().collect();
    for step in [1, 2, 7, 17] {
        for start in 0..step {
            g.players[0].policies = cards.iter().skip(start).step_by(step).copied().collect();
            check(&g);
        }
    }
    g.players[0].policies.clear();
    check(&g);
    g.players[0].policies.extend(cards);
    g.players[0].anarchy_turns = 1;
    check(&g);
}

#[test]
fn overlapping_mod_effects_keep_their_sum_order_and_runtime_attachments() {
    let mut files = Rules::shipped_values_with(json!({
        "funds": {"effects": {"unclaimed_key": 12, "builder_production_pct": 25}}
    }));
    let cards = files.get_mut("policies").unwrap();
    for (card, amount) in [("discipline", 1e16), ("god_king", -1e16), ("survey", 1.0)] {
        cards[card]["effects"]["builder_production_pct"] = json!(amount);
    }
    let mut g = Game::new_full(2, 24, 16, 736802, 140, 0, false);
    g.rules = Arc::new(Rules::from_values(files).unwrap());
    g.players[0].policies = ["discipline", "god_king", "survey"].map(Name::new).into();
    assert_eq!(g.policy_effect(0, "builder_production_pct"), 1.0);
    check(&g);
    g.attach_modifier_to_player(0, "funds").unwrap();
    assert_eq!(g.policy_effect(0, "builder_production_pct"), 26.0);
    assert_eq!(g.policy_effect(0, "unclaimed_key"), 12.0);
    check(&g);
    g.players[0].anarchy_turns = 1;
    assert_eq!(g.policy_effect(0, "builder_production_pct"), 25.0);
    check(&g);
}

#[test]
fn even_a_miss_records_the_effect_for_a_later_swap() {
    let mut g = Game::new_full(2, 24, 16, 736803, 140, 0, false);
    g.players[0].policies.clear();
    let trace = g.trace_policy_reads(0);
    assert_eq!(
        g.policy_effect(0, crate::name!("builder_production_pct")),
        0.0
    );
    let seen = trace.finish();
    assert!(!seen.card_is_inert(&g.rules, crate::name!("ilkum")));
    assert!(seen.card_is_inert(&g.rules, crate::name!("discipline")));
}
