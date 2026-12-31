//! What a Science seat among ten makes for the boosts within its reach.

use super::*;
use crate::name;
use crate::setup::GameSpeed;

/// `players` at an Online table on level terms, seat 0 with six cities of 40
/// Production, Gunpowder and Machinery known and Metal Casting not.
fn empire(players: usize) -> Game {
    let mut g = Game::new_full(players, 96, 60, 731_204, 250, 0, false);
    g.game_speed = GameSpeed::Online;
    for unit in g.player_unit_ids(0) {
        g.remove_unit(unit);
    }
    while g.player_city_ids(0).len() < 6 {
        let site = g
            .map
            .tiles
            .values()
            .filter(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
            .map(|tile| tile.pos)
            .filter(|pos| g.cities.values().all(|city| g.wdist(city.pos, *pos) >= 4))
            .min()
            .expect("room for six cities");
        g.found_city_for(0, site, None);
    }
    let mut stack = vec![name!("gunpowder"), name!("machinery")];
    while let Some(tech) = stack.pop() {
        if g.players[0].techs.insert(tech) {
            stack.extend(g.rules.techs[tech.as_str()].requires.iter().copied());
        }
    }
    for cid in g.player_city_ids(0) {
        std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            cid,
            crate::rules::Yields {
                production: 40.0,
                ..Default::default()
            },
        );
    }
    g.turn = 70;
    g
}

fn crossbowman() -> Item {
    Item::Unit {
        unit: name!("crossbowman"),
    }
}

/// How many cities have one at the head of their queue.
fn in_hand(g: &Game) -> usize {
    g.player_city_ids(0)
        .into_iter()
        .filter(|cid| g.cities[cid].queue.first() == Some(&crossbowman()))
        .count()
}

#[test]
fn two_short_puts_two_cities_to_work_and_no_more() {
    let mut g = empire(10);
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let plan = ai.assess(&g, 0);
    ai.claim_boosts_at_a_big_table(&mut g, 0, &plan);
    assert_eq!(in_hand(&g), 2);
    ai.claim_boosts_at_a_big_table(&mut g, 0, &plan);
    assert_eq!(in_hand(&g), 2, "both are coming");
    let holds = |cid: &u32| ai.a_boost_keeps_the_queue(&g, 0, *cid, &crossbowman());
    let working: Vec<u32> = g
        .player_city_ids(0)
        .into_iter()
        .filter(|cid| g.cities[cid].queue.first() == Some(&crossbowman()))
        .collect();
    assert!(working.iter().all(holds));
}

#[test]
fn a_small_table_another_race_and_a_boost_in_hand_ask_for_nothing() {
    let science = AdvancedAi::targeting(VictoryTarget::Science);
    let mut small = empire(6);
    let plan = science.assess(&small, 0);
    science.claim_boosts_at_a_big_table(&mut small, 0, &plan);
    assert_eq!(in_hand(&small), 0, "six players");
    let culture = AdvancedAi::targeting(VictoryTarget::Culture);
    let mut g = empire(10);
    let plan = culture.assess(&g, 0);
    culture.claim_boosts_at_a_big_table(&mut g, 0, &plan);
    assert_eq!(in_hand(&g), 0, "Culture");
    g.players[0].boosted_techs.insert(name!("metal_casting"));
    let plan = science.assess(&g, 0);
    science.claim_boosts_at_a_big_table(&mut g, 0, &plan);
    assert_eq!(in_hand(&g), 0, "boosted");
}

#[test]
fn two_archers_upgrade_for_it_when_there_is_gold() {
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    for (gold, upgraded) in [(1_000.0, 2), (80.0, 0)] {
        let mut g = empire(10);
        g.players[0].gold = gold;
        for cid in g.player_city_ids(0).into_iter().take(2) {
            let pos = g.cities[&cid].pos;
            g.spawn_unit("archer", 0, pos);
        }
        ai.upgrade_into_a_boost(&mut g, 0);
        let crossbowmen = g
            .player_unit_ids(0)
            .into_iter()
            .filter(|uid| g.units[uid].kind == "crossbowman")
            .count();
        assert_eq!(crossbowmen, upgraded, "{gold} Gold");
    }
}
