use super::*;
use std::sync::Arc;

fn athens() -> (Game, u32, Item) {
    let mut g = Game::new_full(
        1,
        24,
        16,
        crate::rng::fixture_seed("FUELEDREACTOR", 168),
        250,
        0,
        false,
    );
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let cid = g.player_city_ids(0)[0];
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("coal_power_plant"));
    let center = g.cities[&cid].pos;
    Arc::make_mut(&mut g.host_observed).insert(center);
    set_fuel(&mut g, "coal", 0.0, 6.0);
    set_fuel(&mut g, "uranium", 0.0, 0.0);
    let item = Item::Project {
        project: crate::name!("convert_reactor_to_uranium"),
    };
    (g, cid, item)
}

fn set_fuel(g: &mut Game, fuel: &str, stock: f64, rate: f64) {
    let key = Name::new(fuel);
    g.players[0].strategic_resources.insert(key, stock);
    let modeled = g.strategic_resource_rate(0, fuel);
    let adjustments = Arc::make_mut(&mut g.observed_strategic_income_adjustments)
        .entry(0)
        .or_default();
    let previous = adjustments.get(&key).copied().unwrap_or_default();
    adjustments.insert(key, previous + rate - modeled);
}

fn refuses(g: &Game, cid: u32, item: &Item) -> bool {
    AdvancedAi::native_reactor_switch_lacks_fuel(g, 0, &g.cities[&cid], item, "uranium")
}

#[cfg(any())]
fn zero_destination_stock_and_income_do_not_replace_working_fuel() {
    let (g, cid, item) = athens();
    assert!(refuses(&g, cid, &item));
    for (stock, rate) in [(1.0, 0.0), (0.0, 1.0)] {
        let mut funded = g.clone();
        set_fuel(&mut funded, "uranium", stock, rate);
        assert!(!refuses(&funded, cid, &item));
    }
    let mut already_dry = g.clone();
    set_fuel(&mut already_dry, "coal", 0.0, 0.0);
    assert!(!refuses(&already_dry, cid, &item));
}

#[cfg(any())]
fn absent_stock_absent_income_and_paid_conversion_keep_their_old_rules() {
    let (g, cid, item) = athens();
    let mut missing = g.clone();
    missing.players[0]
        .strategic_resources
        .remove(&crate::name!("uranium"));
    assert!(!refuses(&missing, cid, &item));
    missing = g.clone();
    Arc::make_mut(&mut missing.observed_strategic_income_adjustments)
        .get_mut(&0)
        .unwrap()
        .remove(&crate::name!("uranium"));
    assert!(!refuses(&missing, cid, &item));
    let mut paid = g.clone();
    paid.cities
        .get_mut(&cid)
        .unwrap()
        .production_progress
        .insert(Game::item_progress_key(&item), 1.0);
    assert!(!refuses(&paid, cid, &item));
    let mut simulated = g;
    Arc::make_mut(&mut simulated.host_observed).clear();
    assert!(!refuses(&simulated, cid, &item));
}
