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
    if gene {
        ai.enable_faith_bank_founds_the_plaza();
    }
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

#[cfg(any())]
fn faith_bank_founds_the_plaza_ships_off_and_is_registered() {
    opt_in_off_in_both_controllers(TAG, |ai| ai.faith_bank_founds_the_plaza);
}

/// Off, the Warrior keeps the queue. On, the capital founds the Plaza ahead
/// of it, the Warrior keeps its progress, the journal names the bank, and a
/// second pass claims nothing more: the Plaza is first in a queue.
#[cfg(any())]
fn a_stranded_bank_with_no_plaza_founds_one_in_the_capital() {
    let (g, cid, plan) = board();

    let mut off = g.clone();
    armed(false).claim_queue_for_the_faith_plaza(&mut off, 0, &plan);
    assert!(!head_is_plaza(&off, cid), "off, nothing changes");

    let ai = armed(true);
    let mut on = g.clone();
    ai.claim_queue_for_the_faith_plaza(&mut on, 0, &plan);
    assert!(head_is_plaza(&on, cid), "{:?}", on.cities[&cid].queue);
    let banked = on.cities[&cid]
        .production_progress
        .values()
        .copied()
        .fold(0.0, f64::max);
    assert!(banked >= 5.0, "the Warrior keeps its progress: {banked}");
    let lines = journaled(&ai);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("800 Faith banked"), "{lines:?}");

    assert!(ai.faith_plaza_claim(&on, 0, &plan).is_none());
}

/// Under the bank, or on a plan that does not spend Faith on soldiers, the
/// Plaza waits.
#[cfg(any())]
fn a_small_bank_or_another_plan_founds_nothing() {
    let ai = armed(true);
    let (mut g, _, plan) = board();
    g.players[0].faith = CHAPEL_FAITH_BANK - 1.0;
    assert!(ai.faith_plaza_claim(&g, 0, &plan).is_none());

    let (g, _, mut plan) = board();
    plan.strategy = GrandStrategy::Expansion;
    assert!(ai.faith_plaza_claim(&g, 0, &plan).is_none());
}

/// The claimed Plaza holds its queue through the Chapel claim's hold, with
/// the Chapel gene itself off, while half the bank is banked; under that it
/// lets go, and a Warrior is never held.
#[cfg(any())]
fn the_claimed_plaza_holds_its_queue_while_the_bank_lasts() {
    let ai = armed(true);
    let (mut g, cid, plan) = board();
    ai.claim_queue_for_the_faith_plaza(&mut g, 0, &plan);
    let plaza = g.cities[&cid].queue.first().cloned().unwrap();
    assert!(ai.chapel_claim_holds(&g, 0, cid, &plan, &plaza));
    assert!(!armed(false).chapel_claim_holds(&g, 0, cid, &plan, &plaza));
    let warrior = Item::Unit {
        unit: name!("warrior"),
    };
    assert!(!ai.chapel_claim_holds(&g, 0, cid, &plan, &warrior));
    g.players[0].faith = CHAPEL_FAITH_BANK / 2.0 - 1.0;
    assert!(!ai.chapel_claim_holds(&g, 0, cid, &plan, &plaza));
}
