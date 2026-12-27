use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

fn early_tech_board(seed: u64) -> (Game, u32) {
    let mut g = Game::new_full(2, 20, 14, seed, 300, 0, false);
    g.current = 0;
    let center = (9, 6);
    for dx in -3..=3 {
        for dy in -3..=3 {
            let p = (center.0 + dx, center.1 + dy);
            if let Some(t) = g.map.tiles.get_mut(&p) {
                t.terrain = crate::name!("grassland");
                t.hills = false;
                t.feature = None;
                t.resource = None;
                t.improvement = None;
                t.district = None;
                t.district_foundation = None;
                t.wonder = None;
            }
        }
    }
    let cid = g.found_city_for(0, center, None);
    let mut owned = Vec::new();
    for dx in -2..=2 {
        for dy in -2..=2 {
            let p = (center.0 + dx, center.1 + dy);
            if g.wdist(center, p) <= 2 && g.map.get(p).is_some() {
                owned.push(p);
                if let Some(t) = g.map.tiles.get_mut(&p) {
                    t.owner_city = Some(cid);
                }
            }
        }
    }
    g.cities.get_mut(&cid).unwrap().owned_tiles = owned;
    g.cities.get_mut(&cid).unwrap().pop = 5;
    g.players[0].techs.clear();
    g.players[0].techs.insert(crate::name!("pottery"));
    (g, cid)
}

#[test]
fn research_unlocks_early_luxuries_and_improvements_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("research-unlocks-early-luxuries-and-improvements", |ai| {
        ai.research_unlocks_early_luxuries_and_improvements
    });
}

#[test]
fn owned_unimproved_silk_triggers_irrigation_only_when_gene_on() {
    let (mut g, cid) = early_tech_board(44_301);
    let silk_pos = (10, 6);
    g.map.tiles.get_mut(&silk_pos).unwrap().resource = Some(crate::name!("silk"));
    // Ensure enough science so Irrigation finishes within the urgent/normal turn cap.
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments)
        .entry(cid)
        .or_default()
        .science += 12.0;

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(ai.early_luxury_and_improvement_tech_goal(&g, 0), None);

    ai.enable_research_unlocks_early_luxuries_and_improvements();
    assert_eq!(
        ai.early_luxury_and_improvement_tech_goal(&g, 0),
        Some("irrigation"),
        "owned unimproved Silk with Pottery known must prioritize Irrigation"
    );

    // Once Silk is already connected, Irrigation is no longer needed.
    g.map.tiles.get_mut(&silk_pos).unwrap().improvement = Some(crate::name!("plantation"));
    assert_eq!(ai.early_luxury_and_improvement_tech_goal(&g, 0), None);
}

#[test]
fn dense_unimproved_hills_trigger_mining_before_midgame() {
    let (mut g, cid) = early_tech_board(44_302);
    for pos in [(10, 6), (9, 7), (8, 7)] {
        g.map.tiles.get_mut(&pos).unwrap().hills = true;
    }
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments)
        .entry(cid)
        .or_default()
        .science += 10.0;

    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_research_unlocks_early_luxuries_and_improvements();
    assert_eq!(
        ai.early_luxury_and_improvement_tech_goal(&g, 0),
        Some("mining"),
        "three owned unimproved Hills must trigger early Mining"
    );

    // Frozen/legacy rival stays bit-identical.
    ai.rival_rules_frozen = true;
    assert_eq!(ai.early_luxury_and_improvement_tech_goal(&g, 0), None);
}
