use super::*;

fn gp_board(seed: u64) -> (Game, u32) {
    let mut g = Game::new_full(2, 24, 16, seed, 200, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    let home = g.found_city_for(0, crate::hex::offset_to_axial(5, 8), None);
    let _c2 = g.found_city_for(0, crate::hex::offset_to_axial(10, 8), None);
    let _c3 = g.found_city_for(0, crate::hex::offset_to_axial(15, 8), None);
    g.record_contact(0, 1);
    g.board_written();
    (g, home)
}

#[test]
fn patronage_prices_named_great_people_is_reversible_and_off_by_default() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.patronage_prices_named_great_people);
    ai.enable_patronage_prices_named_great_people();
    assert!(ai.patronage_prices_named_great_people);
    ai.disable_patronage_prices_named_great_people();
    assert!(!ai.patronage_prices_named_great_people);
}

#[test]
fn james_watt_and_hypatia_outscore_lump_gold_merchant() {
    let (g, _home) = gp_board(100_001);
    let watt = &g.rules.great_people["james_watt"];
    let hypatia = &g.rules.great_people["hypatia"];
    let crassus = &g.rules.great_people["marcus_licinius_crassus"];

    let mut on = AdvancedAi::new();
    on.enable_patronage_prices_named_great_people();

    let watt_v = on.named_great_person_effect_value(&g, 0, watt, GrandStrategy::Science);
    let hyp_v = on.named_great_person_effect_value(&g, 0, hypatia, GrandStrategy::Science);
    let gold_v = on.named_great_person_effect_value(&g, 0, crassus, GrandStrategy::Science);

    assert!(
        watt_v > gold_v * 3.0,
        "James Watt (+2 Prod/Factory) must decisively beat lump-gold Crassus ({watt_v} vs {gold_v})"
    );
    assert!(
        hyp_v > gold_v * 2.0,
        "Hypatia (+1 Sci/Library + free Library) must decisively beat Crassus ({hyp_v} vs {gold_v})"
    );
}

#[test]
fn rival_closing_on_s_tier_great_person_raises_patronage_limit_only_when_on() {
    let (mut g, _home) = gp_board(100_002);
    let watt = &g.rules.great_people["james_watt"];
    let cost = 240.0;
    g.players[1].gpp.insert("engineer".to_string(), 200.0);

    let off = AdvancedAi::new();
    let (aff_off, eff_off, lim_off) = off.patronage_named_great_person_pricing(
        &g,
        0,
        "engineer",
        watt,
        GrandStrategy::Expansion,
        cost,
        300.0,
        0.35,
    );
    assert_eq!(aff_off, 300.0);
    assert_eq!(lim_off, 0.35);
    assert!(eff_off < 100.0);

    let mut on = AdvancedAi::new();
    on.enable_patronage_prices_named_great_people();
    let (aff_on, eff_on, lim_on) = on.patronage_named_great_person_pricing(
        &g,
        0,
        "engineer",
        watt,
        GrandStrategy::Expansion,
        cost,
        300.0,
        0.35,
    );
    assert!(eff_on >= 380.0, "James Watt should be S-tier ({eff_on})");
    assert!(aff_on >= 500.0);
    assert!(
        lim_on >= 0.70,
        "Met rival closing on James Watt must raise patronage close limit ({lim_on})"
    );
}
