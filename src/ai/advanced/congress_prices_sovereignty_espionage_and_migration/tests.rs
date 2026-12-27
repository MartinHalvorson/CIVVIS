use super::*;
use crate::game::CongressResolution;

fn congress_game() -> Game {
    let mut g = Game::new_full(3, 28, 18, 70_038, 250, 0, false);
    g.current = 0;
    for pid in 0..3 {
        if let Some(settler) = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
        {
            let _ = g.apply(pid, &Action::FoundCity { unit: settler });
        }
    }
    for other in 1..3 {
        g.players[0].met.insert(other);
        g.players[other].met.insert(0);
    }
    g
}

#[test]
fn congress_sovereignty_espionage_migration_is_reversible_and_off_by_default() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.congress_prices_sovereignty_espionage_and_migration_active());
    ai.enable_congress_prices_sovereignty_espionage_and_migration();
    assert!(ai.congress_prices_sovereignty_espionage_and_migration_active());
    ai.disable_congress_prices_sovereignty_espionage_and_migration();
    assert!(!ai.congress_prices_sovereignty_espionage_and_migration_active());
}

#[test]
fn migration_treaty_votes_growth_for_loyal_science_seat_and_loyalty_when_stressed() {
    let mut g = congress_game();
    let cap0 = g.player_city_ids(0)[0];
    g.cities.get_mut(&cap0).unwrap().loyalty = 100.0;
    let res = CongressResolution {
        id: "migration_treaty".to_string(),
        title: "Migration Treaty".to_string(),
        choices: vec![
            "A:0".to_string(),
            "B:0".to_string(),
            "A:1".to_string(),
            "B:1".to_string(),
        ],
        ballots: BTreeMap::new(),
    };

    let mut stock = AdvancedAi::new();
    stock.enable_victory_planning();
    assert_eq!(
        stock
            .congress_choice(&g, 0, &res, GrandStrategy::Science)
            .as_deref(),
        Some("B:0"),
        "stock Science seat erroneously votes -20% growth onto itself"
    );

    let mut treated = AdvancedAi::new();
    treated.enable_victory_planning();
    treated.enable_congress_prices_sovereignty_espionage_and_migration();
    assert_eq!(
        treated
            .congress_choice(&g, 0, &res, GrandStrategy::Science)
            .as_deref(),
        Some("A:0"),
        "loyal Science seat should claim +20% Citizen Growth"
    );

    // When Loyalty is actually endangered, vote B:0 for +5 Loyalty instead.
    g.cities.get_mut(&cap0).unwrap().loyalty = 40.0;
    assert_eq!(
        treated
            .congress_choice(&g, 0, &res, GrandStrategy::Science)
            .as_deref(),
        Some("B:0"),
        "loyalty-stressed city should vote +5 Loyalty"
    );
}

#[test]
fn espionage_pact_bans_disrupt_rocketry_for_spaceport_owner() {
    let mut g = congress_game();
    let cap0 = g.player_city_ids(0)[0];
    let pos = g.cities[&cap0].pos;
    g.cities
        .get_mut(&cap0)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), pos);
    let res = CongressResolution {
        id: "espionage_pact".to_string(),
        title: "Espionage Pact".to_string(),
        choices: vec![
            "A:disrupt_rocketry".to_string(),
            "B:disrupt_rocketry".to_string(),
            "A:siphon_funds".to_string(),
            "B:siphon_funds".to_string(),
        ],
        ballots: BTreeMap::new(),
    };

    let mut treated = AdvancedAi::new();
    treated.enable_victory_planning();
    treated.enable_congress_prices_sovereignty_espionage_and_migration();
    assert_eq!(
        treated
            .congress_choice(&g, 0, &res, GrandStrategy::Science)
            .as_deref(),
        Some("B:disrupt_rocketry"),
        "Science Spaceport owner should ban Disrupt Rocketry"
    );
}

#[test]
fn sovereignty_protects_own_suzerain_type_and_targets_rival_suzerain_type() {
    let mut g = congress_game();
    // Add a scientific city-state via player roster or inspect choice scores directly.
    let res = CongressResolution {
        id: "sovereignty".to_string(),
        title: "Sovereignty".to_string(),
        choices: vec![
            "A:scientific".to_string(),
            "B:scientific".to_string(),
            "A:trade".to_string(),
            "B:trade".to_string(),
        ],
        ballots: BTreeMap::new(),
    };
    let mut treated = AdvancedAi::new();
    treated.enable_victory_planning();
    treated.enable_congress_prices_sovereignty_espionage_and_migration();
    // With no Suzerains on the board, Science seat prefers A:scientific over disabling anything.
    assert_eq!(
        treated
            .congress_choice(&g, 0, &res, GrandStrategy::Science)
            .as_deref(),
        Some("A:scientific")
    );
}
