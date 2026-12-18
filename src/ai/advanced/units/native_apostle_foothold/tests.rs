use super::*;
use crate::game::ObservedCityFaith;
use std::sync::Arc;

const FAITH: &str = "Buddhism";
const HOME: Pos = (4, 8);
const START: Pos = (8, 8);
const LOCAL: Pos = (12, 8);
const AWAY: Pos = (22, 8);

fn board() -> (Game, AdvancedAi, u32, u32) {
    let mut g = Game::new_full(4, 40, 24, 866_311, 250, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    g.current = 0;
    g.at_war.clear();
    g.victory_conditions.religious = true;
    let home = g.place_city(0, HOME, None);
    let local = g.place_city(1, LOCAL, None);
    g.place_city(2, AWAY, None);
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    for (pid, faith) in [(0, FAITH), (1, "Shinto"), (2, "Taoism"), (3, FAITH)] {
        Arc::make_mut(&mut g.observed_majority_religion).insert(pid, faith.into());
    }
    g.players[0].religion = Some(FAITH.into());
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    g.cities
        .get_mut(&home)
        .unwrap()
        .pressure
        .insert(FAITH.into(), 500.0);
    g.cities
        .get_mut(&local)
        .unwrap()
        .pressure
        .insert("Shinto".into(), 1_682.0);
    g.cities.get_mut(&local).unwrap().pop = 8;
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(0)
        .or_default()
        .religious_conversion = Some([2, 4]);
    let faith_row = |religion: Option<&str>, pressure: f64| ObservedCityFaith {
        religion: religion.map(str::to_string),
        pressure,
        ..ObservedCityFaith::default()
    };
    Arc::make_mut(&mut g.observed_city_faiths).insert(
        local,
        vec![
            faith_row(None, 50.0),
            faith_row(Some(FAITH), 369.0),
            faith_row(Some("Shinto"), 1_682.0),
        ],
    );
    Arc::make_mut(&mut g.host_observed).insert(LOCAL);
    Arc::make_mut(&mut g.observed_city_religion_markers).insert(local);
    let uid = g.spawn_test_unit("apostle", 0, START);
    let unit = g.units.get_mut(&uid).unwrap();
    unit.religion = Some(FAITH.into());
    unit.charges = 2;
    unit.hp = 100;
    unit.moves_left = 4.0;
    unit.promotions.insert(crate::name!("translator"));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_religion_seat_counts_the_pressure();
    (g, ai, uid, local)
}

#[test]
fn a_spare_apostle_can_reinforce_an_uncovered_rival() {
    let (mut g, ai, uid, _) = board();
    g.units.get_mut(&uid).unwrap().charges = 4;
    for owner in [1, 2] {
        Arc::make_mut(&mut g.observed_public_empire_stats)
            .entry(owner)
            .or_default()
            .city_count = Some(1);
    }
    let far = g.city_at(AWAY).unwrap();
    assert!(!g.host_observed.contains(&AWAY));
    Arc::make_mut(&mut g.observed_city_religion_markers).insert(far);
    Arc::make_mut(&mut g.observed_city_faiths).insert(
        far,
        vec![ObservedCityFaith {
            religion: Some("Taoism".into()),
            pressure: 900.0,
            ..ObservedCityFaith::default()
        }],
    );
    let pick = |g: &Game, actor| ai.native_apostle_foothold(g, 0, actor, FAITH, [LOCAL, AWAY]);
    assert_eq!(pick(&g, uid), None);
    let add = |g: &mut Game, pos| {
        let id = g.spawn_test_unit("apostle", 0, pos);
        let unit = g.units.get_mut(&id).unwrap();
        unit.religion = Some(FAITH.into());
        unit.charges = 4;
        unit.hp = 100;
        unit.moves_left = 4.0;
        id
    };
    let close = add(&mut g, (12, 7));
    for pos in [(12, 9), (13, 7), (13, 8), (11, 9), (11, 7)] {
        add(&mut g, pos);
    }
    assert_eq!(pick(&g, uid), None, "still near the front");
    let uid = add(&mut g, (6, 8));
    assert_eq!(pick(&g, uid), Some(1));
    assert_eq!(pick(&g, close), None, "the closest group stays");
    let mut threatened = g.clone();
    let rival = threatened.spawn_test_unit("apostle", 1, (7, 7));
    threatened.units.get_mut(&rival).unwrap().religion = Some("Shinto".into());
    assert_eq!(pick(&threatened, uid), None, "stay for a nearby opponent");
    let mut short = g.clone();
    short.units.get_mut(&uid).unwrap().charges = 2;
    assert_eq!(pick(&short, uid), None, "only one spare charge");
    let mut at_war = g.clone();
    at_war.at_war.insert((0, 2));
    assert_eq!(pick(&at_war, uid), None, "at war with the destination");
    let mut incomplete = g.clone();
    Arc::make_mut(&mut incomplete.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .city_count = Some(5);
    assert_eq!(
        pick(&incomplete, uid),
        None,
        "the local majority is not priced"
    );
    let mut partial = g.clone();
    Arc::make_mut(&mut partial.observed_public_empire_stats)
        .get_mut(&2)
        .unwrap()
        .city_count = Some(12);
    assert_eq!(
        pick(&partial, uid),
        Some(1),
        "one known target is enough to start"
    );
    let mut direct = partial.clone();
    // Leave one spendable charge on five nearby Apostles. The other
    // units keep their last charge and cannot take part in this count.
    for unit in direct.units.values_mut() {
        unit.charges = if matches!(unit.pos, (12, 7) | (12, 9) | (13, 7) | (13, 8) | (11, 9)) {
            2
        } else {
            1
        };
    }
    let nearer = add(&mut direct, (27, 8));
    let local = direct.city_at(LOCAL).unwrap();
    let needed = FlipRows::observed(&direct, &direct.cities[&local], FAITH)
        .unwrap()
        .charges(direct.rules.units["apostle"].religious_spread, 0.25);
    // Four other units contribute one each. Leave exactly two spare.
    assert!(needed >= 3);
    direct.units.get_mut(&close).unwrap().charges = (needed - 1) as _;
    assert_eq!(
        pick(&direct, nearer),
        Some(1),
        "the unsupported city is nearer"
    );
    direct.units.get_mut(&close).unwrap().charges -= 1;
    assert_eq!(pick(&direct, nearer), None, "keep two spare charges");
    let mut opening = partial.clone();
    Arc::make_mut(&mut opening.observed_public_empire_stats)
        .get_mut(&0)
        .unwrap()
        .religious_conversion = Some([1, 4]);
    assert_eq!(
        pick(&opening, uid),
        Some(1),
        "the spare can go while only home follows"
    );
    assert_eq!(
        pick(&opening, close),
        None,
        "the leading group stays home on its first front"
    );
    Arc::make_mut(&mut opening.observed_public_empire_stats)
        .get_mut(&0)
        .unwrap()
        .religious_conversion = Some([0, 4]);
    assert_eq!(pick(&opening, uid), None, "first secure home");
    add(&mut partial, (22, 7));
    assert_eq!(
        pick(&partial, uid),
        None,
        "another spreader is already there"
    );
    let mut covered = g.clone();
    add(&mut covered, (22, 7));
    assert_eq!(pick(&covered, uid), None, "already covered");
    Arc::make_mut(&mut g.observed_city_religion_markers).remove(&far);
    assert_eq!(pick(&g, uid), None, "unsupported destination");
}

#[test]
fn native_foothold_keeps_a_translator_on_its_two_charge_flip() {
    let (g, ai, uid, local) = board();
    let (spread, eviction) = AdvancedAi::spreader_strength(&g, uid);
    assert_eq!(
        FlipRows::observed(&g, &g.cities[&local], FAITH)
            .unwrap()
            .charges(spread, eviction),
        2
    );
    assert_eq!(
        ai.native_apostle_foothold(&g, 0, uid, FAITH, [AWAY, LOCAL]),
        Some(1)
    );
    assert_eq!(
        ai.native_apostle_foothold(&g, 0, uid, FAITH, [LOCAL, AWAY]),
        None
    );
    assert_eq!(
        ai.native_apostle_foothold(&g, 0, uid, FAITH, [HOME, LOCAL]),
        None
    );
}

#[test]
fn native_foothold_needs_charges_observed_pressure_and_a_peaceful_unconverted_rival() {
    let (g, ai, uid, local) = board();
    let mut too_few = g.clone();
    too_few.units.get_mut(&uid).unwrap().charges = 1;
    let mut unpromoted = g.clone();
    unpromoted.units.get_mut(&uid).unwrap().promotions.clear();
    let mut unknown = g.clone();
    Arc::make_mut(&mut unknown.observed_city_faiths).remove(&local);
    let mut at_war = g.clone();
    at_war.at_war.insert((0, 1));
    let mut following = g.clone();
    Arc::make_mut(&mut following.observed_majority_religion).insert(1, FAITH.into());
    let mut opening = g;
    Arc::make_mut(&mut opening.observed_public_empire_stats)
        .get_mut(&0)
        .unwrap()
        .religious_conversion = Some([1, 4]);
    for board in [too_few, unpromoted, unknown, at_war, following, opening] {
        assert_eq!(
            ai.native_apostle_foothold(&board, 0, uid, FAITH, [AWAY, LOCAL]),
            None
        );
    }
}

#[test]
fn two_apostles_can_pay_for_one_city_while_keeping_both_last_charges() {
    let (mut g, ai, uid, local) = board();
    g.units.get_mut(&uid).unwrap().promotions.clear();
    let pick = |g: &Game| ai.native_apostle_foothold(g, 0, uid, FAITH, [AWAY, LOCAL]);
    let rows = FlipRows::observed(&g, &g.cities[&local], FAITH).unwrap();
    let (add, remove) = AdvancedAi::spreader_strength(&g, uid);
    assert_eq!(rows.charges(add, remove), 3);
    assert_eq!(pick(&g), None);
    let partner = g.spawn_test_unit("apostle", 0, (11, 8));
    let other = g.units.get_mut(&partner).unwrap();
    other.religion = Some(FAITH.into());
    other.hp = 100;
    other.charges = 3;
    other.moves_left = 4.0;
    assert_eq!(pick(&g), Some(1));
    assert_eq!(FlipRows::observed(&g, &g.cities[&local], FAITH), Some(rows));
    assert_eq!(g.units[&partner].charges, 3);
    let mut short = g.clone();
    short.units.get_mut(&partner).unwrap().charges = 2;
    let mut hurt = g.clone();
    hurt.units.get_mut(&partner).unwrap().hp = 60;
    let mut foreign = g.clone();
    foreign.units.get_mut(&partner).unwrap().religion = Some("Shinto".into());
    let mut specialist = g;
    specialist
        .units
        .get_mut(&partner)
        .unwrap()
        .promotions
        .insert(crate::name!("translator"));
    for b in [short, hurt, foreign, specialist] {
        assert_eq!(pick(&b), None);
    }
}

#[test]
fn a_missionary_budgets_the_last_charge_before_asking_for_a_partner() {
    let (mut g, ai, uid, local) = board();
    let unit = g.units.get_mut(&uid).unwrap();
    unit.kind = crate::name!("missionary");
    unit.promotions.clear();
    Arc::make_mut(&mut g.observed_city_faiths)
        .get_mut(&local)
        .unwrap()[2]
        .pressure = 820.0;
    let rows = FlipRows::observed(&g, &g.cities[&local], FAITH).unwrap();
    let (add, remove) = AdvancedAi::spreader_strength(&g, uid);
    assert_eq!(rows.charges(add, remove), 2);
    let pick = |g: &Game, id| ai.native_apostle_foothold(g, 0, id, FAITH, [AWAY, LOCAL]);
    assert_eq!(pick(&g, uid), None);
    g.units.get_mut(&uid).unwrap().charges = 3;
    assert_eq!(pick(&g, uid), Some(1));
    g.units.get_mut(&uid).unwrap().charges = 2;

    let partner = g.spawn_test_unit("missionary", 0, (10, 8));
    let other = g.units.get_mut(&partner).unwrap();
    other.religion = Some(FAITH.into());
    other.hp = 100;
    other.charges = 2;
    other.moves_left = 0.0;
    assert_eq!(pick(&g, uid), None);
    g.units.get_mut(&partner).unwrap().moves_left = 4.0;
    assert_eq!(pick(&g, uid), Some(1));
    assert_eq!(pick(&g, partner), Some(1));
    let mut covered = g.clone();
    let third = covered.spawn_test_unit("apostle", 0, (11, 8));
    let apostle = covered.units.get_mut(&third).unwrap();
    apostle.hp = 100;
    apostle.religion = Some(FAITH.into());
    apostle.charges = 3;
    apostle.moves_left = 4.0;
    apostle.promotions.insert(crate::name!("translator"));
    assert_eq!(pick(&covered, uid), None);
    g.units.get_mut(&partner).unwrap().owner = 2;
    assert_eq!(pick(&g, uid), None);
}
