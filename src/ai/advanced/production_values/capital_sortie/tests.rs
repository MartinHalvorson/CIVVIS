//! Native queue evidence and the threats that release it.

use super::super::super::*;
use std::sync::Arc;

fn item(unit: &str) -> Item {
    Item::Unit {
        unit: Name::new(unit),
    }
}

fn quote(g: &mut Game, cid: u32, unit: &str, turns: f64) {
    Arc::make_mut(&mut g.host_buildable)
        .entry(cid)
        .or_default()
        .insert(
            Game::production_block_key(&item(unit)),
            crate::game::HostMenuEntry {
                cost: None,
                turns: Some(turns),
            },
        );
}

fn fixture() -> (Game, AdvancedAi, u32, Pos, u32) {
    let mut g = Game::new_full(2, 40, 24, 478_701, 250, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    g.current = 0;
    g.turn = 133;
    g.game_speed = crate::setup::GameSpeed::Online;
    g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    g.at_war.insert((0, 1));
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    let cid = g.found_city_for(0, (12, 12), None);
    let field = crate::game::install_test_district(&mut g, cid, "aerodrome");
    let city = g.cities.get_mut(&cid).unwrap();
    city.queue = vec![item("bomber")];
    city.production = 58.0;
    city.buildings.push(crate::name!("walls"));
    city.wall_hp = 100;
    Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(cid, 100);
    g.host_observed = Arc::new(g.wdisk((12, 12), 9).into_iter().collect());
    quote(&mut g, cid, "bomber", 5.0);
    quote(&mut g, cid, "musketman", 3.0);
    let tank = g.spawn_test_unit("tank", 1, (15, 12));
    g.spawn_test_unit("tank", 1, (16, 12));
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    (g, ai, cid, field, tank)
}

fn holds(g: &Game, ai: &AdvancedAi, cid: u32) -> bool {
    ai.capital_sortie_holds_the_queue(g, 0, cid, &item("bomber"), &item("musketman"))
}

#[cfg(any())]
fn paid_first_sortie_keeps_its_place_against_tanks() {
    let (g, ai, cid, _, _) = fixture();
    assert!(holds(&g, &ai, cid));
    assert!(!ai.capital_sortie_holds_the_queue(&g, 0, cid, &item("bomber"), &item("at_crew")));
}

#[cfg(any())]
fn breach_gun_in_range_or_two_adjacent_tanks_release_the_queue() {
    let (mut g, ai, cid, _, tank) = fixture();
    g.cities.get_mut(&cid).unwrap().wall_hp -= 1;
    assert!(!holds(&g, &ai, cid));
    g.cities.get_mut(&cid).unwrap().wall_hp += 1;
    let gun = g.spawn_test_unit("artillery", 1, (14, 12));
    assert!(!holds(&g, &ai, cid));
    g.remove_unit(gun);
    g.remove_unit(tank);
    g.spawn_test_unit("tank", 1, (13, 12));
    assert!(holds(&g, &ai, cid));
    g.spawn_test_unit("tank", 1, (12, 13));
    assert!(!holds(&g, &ai, cid));
}

#[cfg(any())]
fn modeled_or_unpaid_or_unlaunchable_bomber_is_not_reserved() {
    let (mut g, ai, cid, field, _) = fixture();
    let observed = g.host_observed.clone();
    g.host_observed = Arc::default();
    assert!(!holds(&g, &ai, cid));
    g.host_observed = observed;
    g.cities.get_mut(&cid).unwrap().production = 0.0;
    assert!(!holds(&g, &ai, cid));
    g.cities.get_mut(&cid).unwrap().production = 58.0;
    quote(&mut g, cid, "bomber", 6.0);
    assert!(!holds(&g, &ai, cid));
    quote(&mut g, cid, "bomber", 5.0);
    g.map.tiles.get_mut(&field).unwrap().pillaged = true;
    assert!(!holds(&g, &ai, cid));
}

#[cfg(any())]
fn a_faster_quoted_anti_tank_crew_releases_the_air_queue() {
    let (mut g, ai, cid, _, _) = fixture();
    let counter = item("at_crew");
    for tech in g.rules.tech_ancestors["chemistry"].clone() {
        g.players[0].techs.insert(Name::new(&tech));
    }
    g.players[0].techs.insert(crate::name!("chemistry"));
    quote(&mut g, cid, "at_crew", 3.0);
    assert!(g.can_produce(0, cid, &counter));
    assert!(!holds(&g, &ai, cid));
    quote(&mut g, cid, "at_crew", 6.0);
    assert!(holds(&g, &ai, cid));
}

/// `stalled-conquest-takes-science` moves a quiet duel to Score, and a seat
/// dealt a victory this lobby lacks holds no live target. The capital still
/// decides the game.
#[cfg(any())]
fn the_paid_sortie_keeps_its_place_whatever_the_seat_aims_at() {
    let (g, mut ai, cid, _, _) = fixture();
    for target in [
        Some(VictoryTarget::Score),
        Some(VictoryTarget::Science),
        None,
    ] {
        ai.victory_target = target;
        assert!(holds(&g, &ai, cid), "{target:?}");
    }
}

#[cfg(any())]
fn planning_rules_holds_capital_bomber_sortie_against_any_war_rival_and_lobby() {
    let (mut g, ai, cid, _, _) = fixture();
    g.difficulty = "emperor".into();
    g.game_speed = crate::setup::GameSpeed::Standard;
    g.map_script = crate::setup::MapScript::Continents;
    g.victory_conditions = crate::game::VictoryConditions::default();
    let mut seat2 = g.players[1].clone();
    seat2.id = 2;
    g.players.push(seat2);
    g.at_war.clear();
    g.at_war.insert((0, 2));
    for uid in g.player_unit_ids(1) {
        g.units.get_mut(&uid).unwrap().owner = 2;
    }
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert!(!holds(&g, &frozen, cid));
    assert!(holds(&g, &ai, cid));
}
