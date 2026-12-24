use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;

#[test]
fn breached_wall_mends_first_is_opt_in() {
    opt_in_off_in_both_controllers("breached-wall-mends-first", |ai| {
        ai.breached_wall_mends_first
    });
}

fn unit(kind: &str) -> Item {
    Item::Unit {
        unit: crate::name::Name::new(kind),
    }
}

/// A quiet city with Ancient Walls, `wall_hp` of them standing, that is
/// training a Settler.
fn breached(wall_hp: i32) -> (Game, AdvancedAi, u32) {
    let mut g = Game::new_full(2, 40, 24, 936_005, 200, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    let city = g.found_city_for(0, (8, 12), None);
    g.current = 0;
    g.turn = 80;
    let site = g.cities.get_mut(&city).unwrap();
    site.pop = 4;
    site.buildings.push(crate::name!("walls"));
    site.wall_hp = wall_hp;
    site.queue = vec![unit("settler")];
    let mut ai = AdvancedAi::new();
    ai.enable_breached_wall_mends_first();
    (g, ai, city)
}

fn head_after(g: &mut Game, ai: &AdvancedAi, city: u32) -> Option<Item> {
    ai.claim_breached_wall_repairs(g, 0);
    g.cities[&city].queue.first().cloned()
}

fn repair() -> Option<Item> {
    Some(AdvancedAi::outer_wall_repair())
}

#[test]
fn a_broken_wall_goes_ahead_of_the_settler() {
    let (mut g, ai, city) = breached(55);
    assert_eq!(head_after(&mut g, &ai, city), repair());
}

#[test]
fn nothing_changes_with_the_gene_off() {
    let (mut g, _, city) = breached(55);
    assert_eq!(
        head_after(&mut g, &AdvancedAi::new(), city),
        Some(unit("settler"))
    );
}

#[test]
fn a_scratch_waits() {
    for (standing, mends) in [(100, false), (91, false), (90, true)] {
        let (mut g, ai, city) = breached(standing);
        assert_eq!(
            head_after(&mut g, &ai, city) == repair(),
            mends,
            "{standing} of 100 standing"
        );
    }
}

#[test]
fn a_city_still_under_attack_cannot_mend() {
    let (mut g, ai, city) = breached(55);
    g.cities.get_mut(&city).unwrap().last_attacked = g.turn - 2;
    assert_eq!(head_after(&mut g, &ai, city), Some(unit("settler")));
    g.cities.get_mut(&city).unwrap().last_attacked = g.turn - 3;
    assert_eq!(head_after(&mut g, &ai, city), repair());
}

#[test]
fn work_that_finishes_this_turn_goes_first() {
    let (mut g, ai, city) = breached(55);
    let cost = g.item_cost_for_city(0, city, &unit("settler"));
    g.cities.get_mut(&city).unwrap().production = cost - 0.1;
    assert_eq!(head_after(&mut g, &ai, city), Some(unit("settler")));
}

#[test]
fn a_wonder_keeps_the_queue_until_an_enemy_is_near() {
    let (mut g, ai, city) = breached(55);
    let wonder = Item::Wonder {
        wonder: crate::name!("pyramids"),
        pos: (9, 12),
    };
    g.cities.get_mut(&city).unwrap().queue = vec![wonder.clone()];
    assert_eq!(head_after(&mut g, &ai, city), Some(wonder));
    // Hit four turns ago: the repair is on offer and the war is still here.
    g.cities.get_mut(&city).unwrap().last_attacked = g.turn - 4;
    assert_eq!(head_after(&mut g, &ai, city), repair());
}

#[test]
fn a_repair_the_city_cannot_finish_soon_waits() {
    let (mut g, ai, city) = breached(0);
    let made = g.city_yields(city).production;
    let turns = (100.0 / (WALL_PER_PRODUCTION * made)).ceil();
    assert_eq!(
        head_after(&mut g, &ai, city) == repair(),
        turns <= MEND_WITHIN_TURNS,
        "{made} Production, {turns} turns"
    );
    // Four times the wall at the same Production is out of reach.
    let (mut g, ai, city) = breached(0);
    std::sync::Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(city, 400);
    let turns = (400.0 / (WALL_PER_PRODUCTION * made)).ceil();
    assert!(turns > MEND_WITHIN_TURNS, "{made} Production");
    assert_eq!(head_after(&mut g, &ai, city), Some(unit("settler")));
}
