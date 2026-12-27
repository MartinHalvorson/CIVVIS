use super::*;
use crate::game::install_test_district;

fn gp_board(kind: &str, individual: &str, gpp_fraction: f64, gold: f64) -> (Game, u32) {
    let mut g = Game::new_full(2, 30, 18, 912_345, 250, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .expect("fixture: settler");
    g.apply(0, &Action::FoundCity { unit: settler })
        .expect("fixture: found capital");
    let cid = g.player_city_ids(0)[0];
    for district in ["campus", "commercial_hub", "industrial_zone", "spaceport"] {
        install_test_district(&mut g, cid, district);
    }
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("library"));
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("university"));
    g.players[0].gold = gold;
    g.players[0].faith = 0.0;
    let cost = 400.0;
    g.name_great_person_offer(kind, Some(individual), cost);
    g.players[0].gpp.insert(kind.into(), cost * gpp_fraction);
    g.players[0].live_great_person_offers = Some([kind.to_string()].into_iter().collect());
    g.players[0]
        .live_great_person_offer_individuals
        .insert(kind.to_string(), individual.to_string());
    g.board_written();
    (g, cid)
}

#[test]
fn science_planning_seat_patronizes_space_engineer_at_zero_gpp_while_legacy_skips() {
    let (mut g, _) = gp_board("engineer", "wernher_von_braun", 0.0, 20_000.0);
    assert!(g.can_activate_current_great_person(0, "engineer"));

    let mut legacy_board = g.clone();
    AdvancedAi::legacy().advanced_great_people(&mut legacy_board, 0, GrandStrategy::Science);
    assert_eq!(
        legacy_board.players[0].gp_claimed.get("engineer").copied(),
        None,
        "legacy caps engineer Gold patronage at 0.15 missing points"
    );

    let mut untargeted_board = g.clone();
    AdvancedAi::new().advanced_great_people(&mut untargeted_board, 0, GrandStrategy::Science);
    assert_eq!(
        untargeted_board.players[0]
            .gp_claimed
            .get("engineer")
            .copied(),
        None,
        "untargeted AdvancedAi::new() stays unchanged"
    );

    let planning = AdvancedAi::targeting(VictoryTarget::Science);
    planning.advanced_great_people(&mut g, 0, GrandStrategy::Science);
    assert_eq!(
        g.players[0].gp_claimed.get("engineer").copied(),
        Some(1),
        "Science planning seat must patronize Wernher von Braun with surplus Gold"
    );
}

#[test]
fn culture_planning_seat_patronizes_tourism_merchant_and_respects_gold_reserve() {
    let (mut rich, _) = gp_board("merchant", "sarah_breedlove", 0.0, 20_000.0);
    assert!(rich.can_activate_current_great_person(0, "merchant"));

    let planning = AdvancedAi::targeting(VictoryTarget::Culture);
    planning.advanced_great_people(&mut rich, 0, GrandStrategy::Culture);
    assert_eq!(
        rich.players[0].gp_claimed.get("merchant").copied(),
        Some(1),
        "Culture planning seat must buy Sarah Breedlove (+25% Trade Route Tourism) with surplus Gold"
    );

    // Treasury below price + gold_reserve must NOT buy.
    let (mut tight, _) = gp_board("merchant", "sarah_breedlove", 0.0, 200.0);
    planning.advanced_great_people(&mut tight, 0, GrandStrategy::Culture);
    assert_eq!(
        tight.players[0].gp_claimed.get("merchant").copied(),
        None,
        "Gold reserve floor must still be respected"
    );
}

#[test]
fn permanent_multiplier_and_wonder_engineer_follow_tier_a_rules() {
    // Albert Einstein at 30% GPP (missing 0.70 <= 0.75): bought on a Culture seat too.
    let (mut g_buy, _) = gp_board("scientist", "albert_einstein", 0.30, 20_000.0);
    let culture_ai = AdvancedAi::targeting(VictoryTarget::Culture);
    culture_ai.advanced_great_people(&mut g_buy, 0, GrandStrategy::Culture);
    assert_eq!(
        g_buy.players[0].gp_claimed.get("scientist").copied(),
        Some(1),
        "Tier-A permanent Science multiplier bought at 0.70 missing fraction"
    );

    // Albert Einstein at 10% GPP (missing 0.90 > 0.75): skipped on a Culture seat.
    let (mut g_wait, _) = gp_board("scientist", "albert_einstein", 0.10, 20_000.0);
    culture_ai.advanced_great_people(&mut g_wait, 0, GrandStrategy::Culture);
    assert_eq!(
        g_wait.players[0].gp_claimed.get("scientist").copied(),
        None,
        "Tier-A multiplier waits when missing fraction exceeds 0.75"
    );

    // Gustave Eiffel: only boosted when a Wonder is actively queued.
    let (mut g_no_wonder, _) = gp_board("engineer", "gustave_eiffel", 0.30, 20_000.0);
    let diplo_ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    diplo_ai.advanced_great_people(&mut g_no_wonder, 0, GrandStrategy::Diplomacy);
    assert_eq!(
        g_no_wonder.players[0].gp_claimed.get("engineer").copied(),
        None,
        "Wonder Engineer is not boosted when no Wonder is queued"
    );

    let (mut g_wonder, cid) = gp_board("engineer", "gustave_eiffel", 0.30, 20_000.0);
    let wonder = *g_wonder.rules.wonders.keys().next().expect("a wonder rule");
    let pos = g_wonder.cities[&cid].pos;
    g_wonder
        .cities
        .get_mut(&cid)
        .unwrap()
        .queue
        .push(Item::Wonder { wonder, pos });
    diplo_ai.advanced_great_people(&mut g_wonder, 0, GrandStrategy::Diplomacy);
    assert_eq!(
        g_wonder.players[0].gp_claimed.get("engineer").copied(),
        Some(1),
        "Wonder Engineer is patronized when a Wonder is actively queued"
    );
}
