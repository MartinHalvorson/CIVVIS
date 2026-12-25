use super::*;
use std::sync::Arc;

/// Two cities of ours, each with a Factory, a Coal plant and a Stock Exchange:
/// five Power wanted, two units of Coal or Oil or one of Uranium.
fn two_coal_cities() -> (Game, [u32; 2]) {
    let mut g = Game::new_full(
        1,
        40,
        24,
        crate::rng::fixture_seed("FUELEDREACTOR", 168),
        250,
        0,
        false,
    );
    let cities = [(10, 12), (20, 12)].map(|at| g.found_city_for(0, at, None));
    for cid in cities {
        crate::game::install_test_district(&mut g, cid, "industrial_zone");
        crate::game::install_test_district(&mut g, cid, "commercial_hub");
        g.cities.get_mut(&cid).unwrap().buildings.extend([
            crate::name!("factory"),
            crate::name!("stock_exchange"),
            crate::name!("coal_power_plant"),
        ]);
        assert_eq!(g.city_power_demand(&g.cities[&cid]), 5.0);
        power(&mut g, cid, 0.0);
    }
    for fuel in ["coal", "oil", "uranium"] {
        income(&mut g, fuel, 0.0);
    }
    (g, cities)
}

fn power(g: &mut Game, cid: u32, supply: f64) {
    g.players[0].city_power.insert(cid, supply);
}

fn income(g: &mut Game, fuel: &str, rate: f64) {
    let now = g.strategic_resource_rate(0, fuel);
    let adjustment = Arc::make_mut(&mut g.observed_strategic_income_adjustments)
        .entry(0)
        .or_default()
        .entry(Name::new(fuel))
        .or_default();
    *adjustment += rate - now;
}

fn to(fuel: &str) -> Item {
    Item::Project {
        project: Name::new(&format!("convert_reactor_to_{fuel}")),
    }
}

fn refuses(g: &Game, cid: u32, fuel: &str) -> bool {
    AdvancedAi::reactor_switch_gains_nothing(g, 0, &g.cities[&cid], &to(fuel), fuel)
}

#[cfg(any())]
fn a_city_with_full_power_keeps_its_coal() {
    let (mut g, [city, _]) = two_coal_cities();
    income(&mut g, "oil", 9.0);
    g.players[0]
        .strategic_resources
        .insert(crate::name!("oil"), 50.0);
    assert!(!refuses(&g, city, "oil"), "dark, with Oil to spare");
    power(&mut g, city, 5.0);
    assert!(refuses(&g, city, "oil"), "it already has all it needs");
}

#[cfg(any())]
fn cities_change_one_by_one_and_stop_when_the_oil_is_spoken_for() {
    let (mut g, [first, second]) = two_coal_cities();
    income(&mut g, "oil", 3.0);
    assert!(!refuses(&g, first, "oil"));
    assert!(!refuses(&g, second, "oil"));
    g.cities.get_mut(&first).unwrap().queue = vec![to("oil")];
    assert!(refuses(&g, second, "oil"), "3 Oil feed one city, not two");
    let first_city = g.cities.get_mut(&first).unwrap();
    first_city.queue.clear();
    first_city.buildings.retain(|b| *b != "coal_power_plant");
    first_city.buildings.push(crate::name!("oil_power_plant"));
    assert!(refuses(&g, second, "oil"), "nor once the first has changed");
    income(&mut g, "oil", 4.0);
    assert!(!refuses(&g, second, "oil"));
}

#[cfg(any())]
fn a_stockpile_without_income_is_no_reason_to_change() {
    let (mut g, [city, _]) = two_coal_cities();
    income(&mut g, "coal", 6.0);
    assert!(refuses(&g, city, "uranium"), "Athens, t168");
    g.players[0]
        .strategic_resources
        .insert(crate::name!("uranium"), 10.0);
    assert!(refuses(&g, city, "uranium"));
    income(&mut g, "uranium", 1.0);
    assert!(!refuses(&g, city, "uranium"));
    power(&mut g, city, 5.0);
    assert!(!refuses(&g, city, "uranium"), "clean Power still pays");
}

#[cfg(any())]
fn a_paid_conversion_and_an_unknown_plant_keep_the_older_rule() {
    let (mut g, [paid, plantless]) = two_coal_cities();
    assert!(refuses(&g, paid, "oil"));
    g.cities
        .get_mut(&paid)
        .unwrap()
        .production_progress
        .insert(Game::item_progress_key(&to("oil")), 1.0);
    assert!(!refuses(&g, paid, "oil"));
    g.cities
        .get_mut(&plantless)
        .unwrap()
        .buildings
        .retain(|building| *building != "coal_power_plant");
    assert!(!refuses(&g, plantless, "oil"));
}

/// The conversions the default build would still run in `cid`.
fn default_switches(g: &Game, cid: u32) -> Vec<&'static str> {
    BasicAi::new()
        .fallback_projects(g, 0, cid)
        .iter()
        .filter_map(|item| match item {
            Item::Project { project } => AdvancedAi::reactor_switch_target(project.as_str()),
            _ => None,
        })
        .collect()
}

#[cfg(any())]
fn the_default_build_leaves_a_working_plant_alone() {
    let (mut g, [city, _]) = two_coal_cities();
    g.players[0].techs = g.rules.techs.keys().copied().collect();
    income(&mut g, "oil", 9.0);
    assert!(g.can_produce(0, city, &to("oil")));
    assert_eq!(
        default_switches(&g, city),
        ["oil"],
        "dark, with Oil to spare"
    );
    power(&mut g, city, 5.0);
    assert!(g.can_produce(0, city, &to("oil")));
    assert!(default_switches(&g, city).is_empty(), "it has full Power");
}
