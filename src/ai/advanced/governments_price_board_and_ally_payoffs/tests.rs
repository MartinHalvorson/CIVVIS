use super::*;
use crate::game::{AllianceState, GovernorState, TradeRoute};

fn gov_board(seed: u64) -> (Game, u32) {
    let mut g = Game::new_full(3, 24, 16, seed, 200, 0, false);
    let settlers: Vec<_> = g
        .units
        .values()
        .filter(|u| u.kind == "settler")
        .map(|u| (u.owner, u.pos))
        .collect();
    for (owner, pos) in settlers {
        g.found_city_for(owner, pos, None);
    }
    let cid = g.cities.values().find(|c| c.owner == 0).unwrap().id;
    g.cities.get_mut(&cid).unwrap().pop = 16;
    g.players[0].civics.extend([
        crate::name!("political_philosophy"),
        crate::name!("divine_right"),
        crate::name!("exploration"),
        crate::name!("class_struggle"),
        crate::name!("suffrage"),
        crate::name!("totalitarianism"),
    ]);
    g.board_written();
    (g, cid)
}

#[test]
fn governments_price_board_and_ally_payoffs_is_opt_in() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.governments_price_board_and_ally_payoffs);
    ai.enable_governments_price_board_and_ally_payoffs();
    assert!(ai.governments_price_board_and_ally_payoffs);
    ai.disable_governments_price_board_and_ally_payoffs();
    assert!(!ai.governments_price_board_and_ally_payoffs);
}

#[test]
fn communism_beats_democracy_with_governors_and_zero_allies_and_flips_with_ally_routes() {
    let (mut g, cid) = gov_board(92_201);
    // Seat a governor in a 16-pop city, zero Allies, zero routes.
    g.players[0].governor_roster.insert(
        "pingala".to_string(),
        GovernorState {
            city: Some(cid),
            assigned_turn: 10,
            disabled_until: 0,
            promotions: BTreeSet::new(),
        },
    );
    g.board_written();

    let off = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    assert_eq!(
        off.board_government_choice(
            &g,
            0,
            GrandStrategy::Diplomacy,
            GrandStrategy::Diplomacy,
            false,
            false
        ),
        None
    );

    let mut on = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    on.enable_governments_price_board_and_ally_payoffs();
    let comm_no_ally = on.score_board_government(
        &g,
        0,
        "communism",
        GrandStrategy::Diplomacy,
        GrandStrategy::Diplomacy,
    );
    let demo_no_ally = on.score_board_government(
        &g,
        0,
        "democracy",
        GrandStrategy::Diplomacy,
        GrandStrategy::Diplomacy,
    );
    assert!(
        comm_no_ally > demo_no_ally,
        "With governors and 0 allies/routes, Communism ({comm_no_ally}) should beat Democracy ({demo_no_ally})"
    );

    // Now form an Alliance with player 1 and run 6 active international trade routes to them.
    let rival_city = g.cities.values().find(|c| c.owner == 1).unwrap().id;
    let alliance = AllianceState {
        kind: "economic".to_string(),
        level: 1,
        points: 0.0,
        ends: 200,
    };
    g.players[0].alliances.insert(1, alliance.clone());
    g.players[1].alliances.insert(0, alliance);
    for _ in 0..6 {
        g.routes.push(TradeRoute {
            origin: cid,
            dest: rival_city,
            owner: 0,
            ends: 100,
        });
    }
    g.board_written();

    let comm_ally = on.score_board_government(
        &g,
        0,
        "communism",
        GrandStrategy::Science,
        GrandStrategy::Science,
    );
    let demo_ally = on.score_board_government(
        &g,
        0,
        "democracy",
        GrandStrategy::Science,
        GrandStrategy::Science,
    );
    assert!(
        demo_ally > comm_ally,
        "With 6 Allied trade routes (+24 Food/+24 Prod), Democracy ({demo_ally}) should beat Communism ({comm_ally})"
    );
}

#[test]
fn monarchy_outscores_merchant_republic_for_walled_diplomacy_empire() {
    let (mut g, cid) = gov_board(92_202);
    g.cities.get_mut(&cid).unwrap().buildings.extend([
        crate::name!("walls"),
        crate::name!("medieval_walls"),
        crate::name!("renaissance_walls"),
    ]);
    g.board_written();

    let mut on = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    on.enable_governments_price_board_and_ally_payoffs();
    let mon = on.score_board_government(
        &g,
        0,
        "monarchy",
        GrandStrategy::Diplomacy,
        GrandStrategy::Diplomacy,
    );
    let mr = on.score_board_government(
        &g,
        0,
        "merchant_republic",
        GrandStrategy::Diplomacy,
        GrandStrategy::Diplomacy,
    );
    assert!(
        mon > mr,
        "Walled Diplomacy empire should prefer Monarchy ({mon}) over Merchant Republic ({mr})"
    );
}
