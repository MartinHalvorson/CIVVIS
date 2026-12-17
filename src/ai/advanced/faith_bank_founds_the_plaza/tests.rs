//! `faith-bank-founds-the-plaza`: unit tests.
use super::super::faith_bank_raises_the_chapel::CHAPEL_FAITH_BANK;
use super::super::test_support::opt_in_off_in_both_controllers;
use super::super::*;
use crate::name;

const TAG: &str = "faith-bank-founds-the-plaza";

/// A founded capital on a Conquest plan, 800 Faith banked, a Warrior part
/// built at the head of its queue, State Workforce adopted, no Government
/// Plaza, and the host quoting the Plaza at six turns. (The Chapel claim's
/// board, before its Plaza.)
fn board() -> (Game, u32, StrategicPlan) {
    let mut g = Game::new_full(
        2,
        24,
        16,
        crate::rng::fixture_seed("PLAZAFAITH", 74_541),
        250,
        0,
        false,
    );
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let cid = g.player_city_ids(0)[0];
    g.players[0].civics.insert(name!("state_workforce"));
    g.players[0].faith = 800.0;
    g.players[0].gold = 300.0;
    g.players[0].gold_per_turn = 10.0;
    let city = g.cities.get_mut(&cid).unwrap();
    city.pop = 7;
    city.queue = vec![Item::Unit {
        unit: name!("warrior"),
    }];
    city.production = 5.0;
    let plaza = BasicAi::plaza_site_item(&g, 0, cid).expect("the capital can site a Plaza");
    std::sync::Arc::make_mut(&mut g.host_buildable)
        .entry(cid)
        .or_default()
        .insert(
            Game::production_block_key(&plaza),
            crate::game::HostMenuEntry {
                cost: Some(60.0),
                turns: Some(6.0),
            },
        );
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, cid, plan)
}

fn armed(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    if gene {}
    ai.base.journal = crate::reasoning::Journal::recording();
    ai
}

fn head_is_plaza(g: &Game, cid: u32) -> bool {
    matches!(g.cities[&cid].queue.first(),
        Some(Item::District { district, .. }) if g.district_family(*district) == "government_plaza")
}

fn journaled(ai: &AdvancedAi) -> Vec<String> {
    ai.base
        .journal
        .since(u64::MAX)
        .thoughts
        .into_iter()
        .filter(|thought| thought.detail.contains("faith-bank-founds-the-plaza:"))
        .map(|thought| format!("{} | {}", thought.headline, thought.detail))
        .collect()
}
