use super::super::tests::{fresh, setup};
use super::*;
use crate::name;

const CROSSING: Pos = (19, 10);
const CAPITAL: Pos = (20, 10);

struct Battle {
    g: Game,
    ai: AdvancedAi,
    plan: StrategicPlan,
    soldier: u32,
    guard: u32,
    city: u32,
    wing: Vec<u32>,
}

fn crossing() -> Battle {
    let (mut g, mut ai, plan, soldier, city) = setup(2);
    ai.air_surge_2 = true;
    g.players[0]
        .strategic_resources
        .insert(name!("aluminum"), 40.0);
    g.cities.get_mut(&city).unwrap().hp = 21;
    g.units.get_mut(&soldier).unwrap().moves_left = 1.0;
    let guard = g.spawn_test_unit("man_at_arms", 1, CROSSING);
    let wing: Vec<_> = (0..3)
        .map(|_| g.spawn_test_unit("bomber", 0, (10, 10)))
        .collect();
    for &id in &wing {
        fresh(&mut g, id);
    }
    ai.observe_air_assault_frame(BTreeSet::from([CAPITAL, CROSSING]), 4);
    Battle {
        g,
        ai,
        plan,
        soldier,
        guard,
        city,
        wing,
    }
}

impl Battle {
    fn play(&mut self) -> Option<u32> {
        self.ai
            .close_breach_window(&mut self.g, 0, &self.plan, None)
    }

    fn expect_no_orders(mut self) {
        let before = self.g.log.len();
        assert_eq!(self.play(), None);
        assert_eq!(self.g.log.len(), before);
        assert!(self.g.units.contains_key(&self.guard));
    }
}

#[test]
fn a_healed_capital_can_be_reached_one_turn_earlier_by_removing_its_guard() {
    let mut b = crossing();
    let before = b.g.log.len();
    assert_eq!(b.play(), Some(b.soldier));
    assert!(!b.g.units.contains_key(&b.guard));
    assert_eq!(b.g.units[&b.soldier].pos, CROSSING);
    assert_eq!(b.g.cities[&b.city].hp, 21);
    let orders: Vec<_> = b.g.log.since(before).cloned().collect();
    assert!(orders.len() >= 2);
    assert_eq!(
        orders.last(),
        Some(&(
            0,
            Action::Move {
                unit: b.soldier,
                to: CROSSING
            }
        ))
    );
    assert!(orders[..orders.len() - 1].iter().all(|(_, a)| matches!(a,
        Action::AirStrike{unit,target} if *target==CROSSING && b.wing.contains(unit))));
    b.g.turn += 1;
    fresh(&mut b.g, b.soldier);
    assert_eq!(b.play(), Some(b.soldier));
    assert_eq!(b.g.cities[&b.city].owner, 0);
}

#[test]
fn a_single_accurate_shot_saves_the_rest_of_the_wing() {
    let mut b = crossing();
    b.g.units.get_mut(&b.guard).unwrap().hp = 1;
    let before = b.g.log.len();
    assert_eq!(b.play(), Some(b.soldier));
    assert_eq!(
        b.g.log
            .since(before)
            .filter(|(_, a)| matches!(a, Action::AirStrike { .. }))
            .count(),
        1
    );
}

#[test]
fn the_guard_and_the_city_both_need_current_sight() {
    for visible in [CAPITAL, CROSSING] {
        let mut b = crossing();
        b.ai.observe_air_assault_frame(BTreeSet::from([visible]), 4);
        b.expect_no_orders();
    }
}

#[test]
fn the_defender_is_left_alone_when_a_soldier_can_walk_around() {
    let mut b = crossing();
    let other = b.g.spawn_test_unit("infantry", 0, (18, 11));
    fresh(&mut b.g, other);
    b.g.units.get_mut(&other).unwrap().moves_left = 1.0;
    b.expect_no_orders();
}

#[test]
fn do_not_strip_a_guard_or_use_a_wounded_arrival() {
    let mut b = crossing();
    b.ai.settler_guards.insert(900, b.soldier);
    b.expect_no_orders();
    let mut b = crossing();
    b.g.units.get_mut(&b.soldier).unwrap().hp = ASSAULT_MIN_HP - 1;
    b.expect_no_orders();
}

#[test]
fn the_guard_must_fall_on_the_low_forecast() {
    let mut b = crossing();
    for &uid in b.wing.iter().skip(1) {
        b.g.units.get_mut(&uid).unwrap().acted = true;
    }
    b.expect_no_orders();
    let mut b = crossing();
    for &uid in &b.wing {
        b.g.units.get_mut(&uid).unwrap().moves_left = 0.0;
    }
    b.expect_no_orders();
}

#[test]
fn no_sorties_into_a_support_stack_or_nearby_air_defence() {
    for at in [CROSSING, (19, 11)] {
        let mut b = crossing();
        b.g.spawn_test_unit("anti_air_gun", 1, at);
        b.ai.observe_air_assault_frame(BTreeSet::from([at, CAPITAL, CROSSING]), 4);
        b.expect_no_orders();
    }
}

#[test]
fn leave_the_normal_planner_in_charge_before_the_breach_or_at_home() {
    let mut b = crossing();
    b.g.cities.get_mut(&b.city).unwrap().wall_hp = 15;
    b.expect_no_orders();
    let mut b = crossing();
    b.g.cities.get_mut(&b.city).unwrap().hp = 22;
    b.expect_no_orders();
    let mut b = crossing();
    b.plan.threatened_city = Some(b.g.player_city_ids(0)[0]);
    b.expect_no_orders();
    let mut b = crossing();
    b.ai.air_surge_2 = false;
    b.expect_no_orders();
}

#[test]
fn a_reachable_capture_precedes_the_bomber_detour() {
    let mut b = crossing();
    let fast = b.g.spawn_test_unit("infantry", 0, (20, 11));
    fresh(&mut b.g, fast);
    assert_eq!(b.play(), Some(fast));
    assert_eq!(b.g.cities[&b.city].owner, 0);
    assert!(b.g.units.contains_key(&b.guard));
    assert!(b.wing.iter().all(|id| !b.g.units[id].acted));
}

#[test]
fn an_observed_fighter_patrol_covers_the_crossing_from_its_post() {
    let mut b = crossing();
    let fighter = b.g.spawn_test_unit("fighter", 1, CAPITAL);
    let plane = b.g.units.get_mut(&fighter).unwrap();
    plane.air_patrol = true;
    plane.air_patrol_pos = Some((19, 11));
    assert!(!b.ai.covered_by_air_defence(&b.g, 0, CROSSING));
    b.ai.observe_air_assault_frame(BTreeSet::from([CAPITAL, CROSSING, (19, 11)]), 4);
    b.expect_no_orders();
}

#[test]
fn the_host_must_show_an_empty_crossing_before_the_melee_move() {
    let mut b = crossing();
    b.g.host_observed = std::sync::Arc::new(b.g.map.tiles.keys().copied().collect());
    let at = b.g.units[&b.soldier].pos;
    let before = b.g.log.len();
    assert_eq!(b.play(), Some(b.soldier));
    assert_eq!(b.g.units[&b.soldier].pos, at);
    assert!(b.g.log.len() > before);
    assert!(b.g.log.since(before).all(|(_, a)| matches!(a,
        Action::AirStrike { target, .. } if *target == CROSSING)));
}
