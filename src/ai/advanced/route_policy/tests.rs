use super::*;
use crate::game::{HostPolicyWindow, TradeRoute};
use std::sync::Arc;

fn fixture() -> (Game, AdvancedAi) {
    let mut g = Game::new_full(2, 26, 16, 88_206, 120, 0, false);
    let [home, away] = [0, 1].map(|pid| {
        let unit = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|id| g.units[id].kind == "settler")
            .unwrap();
        g.found_city_for(pid, g.units[&unit].pos, None)
    });
    g.routes.push(TradeRoute {
        origin: home,
        dest: away,
        owner: 0,
        ends: g.turn + 30,
    });
    g.players[0].government = Some("chiefdom".into());
    g.players[0].civics.extend(
        ["code_of_laws", "recorded_history", "mercenaries"]
            .into_iter()
            .map(Name::new),
    );
    g.players[0].policies = [crate::name!("natural_philosophy")].into_iter().collect();
    Arc::make_mut(&mut g.observed_route_yields).insert(
        (home, away),
        Yields {
            gold: 77.0,
            food: 3.0,
            science: 9.0,
            culture: 6.0,
            ..Default::default()
        },
    );
    let turn = g.turn;
    g.host_policy_windows
        .insert(0, HostPolicyWindow { turn, open: true });
    g.host_policy_choices.insert(
        0,
        [crate::name!("trade_confederation")].into_iter().collect(),
    );
    g.board_written();
    (g, AdvancedAi::targeting(VictoryTarget::Science))
}

#[cfg(any())]
fn the_planned_deck_can_gain_from_an_international_route_without_rewriting_the_quote() {
    let (mut g, ai) = fixture();
    let before = Arc::clone(&g.observed_route_yields);
    let count = g.players[0].policies.len();
    ai.compare_route_income(&mut g, 0);
    assert_eq!(count, g.players[0].policies.len());
    assert!(g.players[0]
        .policies
        .contains(&crate::name!("trade_confederation")));
    assert!(Arc::ptr_eq(&before, &g.observed_route_yields));
}

#[cfg(any())]
fn a_quote_cannot_override_the_menu_the_window_or_a_timing_card() {
    let (base, ai) = fixture();
    for mut g in (0..9).map(|case| {
        let mut g = base.clone();
        match case {
            0 => g.host_policy_choices.get_mut(&0).unwrap().clear(),
            1 => g.host_policy_windows.get_mut(&0).unwrap().open = false,
            2 => g.turn += 1,
            3 => g.observed_route_yields = Default::default(),
            4 => g.players[0].policies = [crate::name!("serfdom")].into_iter().collect(),
            5 => g.players[0].pending_government = Some("oligarchy".into()),
            6 => {
                g.host_policy_choices.remove(&0);
            }
            7 => {
                // The unit has an order, but the host hasn't reported
                // that route. An unrelated old quote cannot fund it.
                let quotes = Arc::make_mut(&mut g.observed_route_yields);
                quotes.clear();
                quotes.insert((999, 1000), Yields::default());
            }
            _ => g.players[0].policies = [crate::name!("liberalism")].into_iter().collect(),
        }
        g
    }) {
        let before = g.players[0].policies.clone();
        ai.compare_route_income(&mut g, 0);
        assert_eq!(g.players[0].policies, before);
    }
}

#[cfg(any())]
fn compare_every_offer_and_preserve_the_rest_of_the_deck() {
    let (mut g, ai) = fixture();
    g.players[0].civics.insert(crate::name!("foreign_trade"));
    g.players[0].policies.insert(crate::name!("discipline"));
    g.host_policy_choices
        .get_mut(&0)
        .unwrap()
        .insert(crate::name!("caravansaries"));
    g.board_written();
    ai.compare_route_income(&mut g, 0);
    assert_eq!(
        g.players[0].policies,
        [
            crate::name!("trade_confederation"),
            crate::name!("discipline")
        ]
        .into_iter()
        .collect()
    );
}

#[cfg(any())]
fn domestic_routes_do_not_pay_the_international_card() {
    let (mut g, ai) = fixture();
    let away = g.routes[0].dest;
    g.cities.get_mut(&away).unwrap().owner = 0;
    let before = g.players[0].policies.clone();
    ai.compare_route_income(&mut g, 0);
    assert_eq!(g.players[0].policies, before);
}

#[cfg(any())]
fn more_gold_cannot_buy_away_even_a_small_science_loss() {
    let (mut g, ai) = fixture();
    let home = g.routes[0].origin;
    g.players[0].policies = [crate::name!("rationalism")].into_iter().collect();
    g.players[0]
        .civics
        .insert(crate::name!("the_enlightenment"));
    g.players[0].civics.insert(crate::name!("foreign_trade"));
    g.host_policy_choices
        .insert(0, [crate::name!("caravansaries")].into_iter().collect());
    let city = &g.cities[&home];
    let site = *city.owned_tiles.iter().find(|p| **p != city.pos).unwrap();
    g.map.tiles.get_mut(&site).unwrap().district = Some(crate::name!("campus"));
    let city = g.cities.get_mut(&home).unwrap();
    city.pop = 15;
    city.districts.insert(crate::name!("campus"), site);
    city.buildings.push(crate::name!("library"));
    g.board_written();
    assert!(g.city_qualifies_for_rationalism(&g.cities[&home]));
    let before = g.players[0].policies.clone();
    ai.compare_route_income(&mut g, 0);
    assert_eq!(g.players[0].policies, before);
    g.cities.get_mut(&home).unwrap().buildings.clear();
    g.board_written();
    ai.compare_route_income(&mut g, 0);
    assert!(g.players[0]
        .policies
        .contains(&crate::name!("caravansaries")));
}
