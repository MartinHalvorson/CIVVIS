use super::*;
use crate::game::TradeRoute;

fn board() -> Game {
    let mut g = Game::new_full(2, 20, 14, 731_009, 220, 0, false);
    g.host_observed = std::sync::Arc::new(g.map.tiles.keys().copied().collect());
    g.world_era = 4;
    g.players[0].age = "normal".into();
    g.players[0].dedication_choices = 1;
    g.players[0].techs.insert(crate::name!("pottery"));
    g.players[0].civics.insert(crate::name!("code_of_laws"));
    g.routes.push(TradeRoute {
        origin: 1,
        dest: 2,
        owner: 0,
        ends: g.turn + 8,
    });
    g
}

fn expect(mut g: Game, mode: DedicationChoice, name: &str) {
    choose_dedications(&mut g, 0, mode);
    assert_eq!(g.players[0].dedication_choices, 0);
    assert!(g.players[0].dedications.contains(name));
}

const STEAM: &str = "heartbeat_of_steam";
const COIN: &str = "reform_the_coinage";

#[cfg(any())]
fn a_route_can_pay_before_we_can_research_industrial_buildings() {
    let mut g = board();
    expect(g.clone(), DedicationChoice::Banking, COIN);
    g.players[0].age = "dark".into();
    choose_conquest_dedications(&mut g, 0, DedicationChoice::Banking);
    assert!(g.players[0].dedications.contains(COIN));
}

#[cfg(any())]
fn only_an_active_route_of_our_own_breaks_a_tie() {
    let mut g = board();
    g.routes[0].owner = 1;
    expect(g.clone(), DedicationChoice::Banking, STEAM);
    g.routes[0].owner = 0;
    g.routes[0].ends = g.turn;
    expect(g.clone(), DedicationChoice::Banking, STEAM);
    g.routes.clear();
    expect(g, DedicationChoice::Banking, STEAM);

    let mut g = board();
    g.players[0]
        .last_era_triggers
        .insert("industrial_building".into(), 1);
    expect(g, DedicationChoice::Banking, STEAM);
    let mut g = board();
    g.players[0].last_era_triggers.insert("army_kill".into(), 1);
    expect(g, DedicationChoice::Banking, "to_arms");
}

#[cfg(any())]
fn keep_steam_when_industrial_is_here_or_one_tech_away() {
    let mut g = board();
    g.players[0].techs.insert(crate::name!("industrialization"));
    expect(g, DedicationChoice::Banking, STEAM);
    let mut g = board();
    g.players[0].civics.insert(crate::name!("natural_history"));
    expect(g, DedicationChoice::Banking, STEAM);
    let mut g = board();
    g.players[0].techs.insert(crate::name!("mass_production"));
    g.players[0].techs.insert(crate::name!("square_rigging"));
    expect(g, DedicationChoice::Banking, STEAM);
}

#[cfg(any())]
fn keep_other_ages_simulations_and_modes_unchanged() {
    let mut g = board();
    for mode in [DedicationChoice::Alphabetical, DedicationChoice::Measured] {
        expect(g.clone(), mode, STEAM);
    }
    for age in ["golden", "heroic"] {
        let mut other = g.clone();
        other.players[0].age = age.into();
        expect(other, DedicationChoice::Banking, STEAM);
    }
    let mut modern = g.clone();
    modern.world_era = 5;
    expect(modern, DedicationChoice::Banking, STEAM);
    g.host_observed = Default::default();
    expect(g, DedicationChoice::Banking, STEAM);
}
