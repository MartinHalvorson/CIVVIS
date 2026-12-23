use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::VictoryTarget;

const NEAR: Pos = (20, 10);
const FAR: Pos = (30, 10);

/// Two open rival cities east of our Missionaries, which stand at the given
/// columns with three charges each and all walk to the near city.
fn corps(columns: &[i32]) -> (Game, AdvancedAi, Vec<u32>, [u32; 2]) {
    let mut g = Game::new_full(2, 44, 24, 372_104, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    let ours = g.found_city_for(0, (4, 10), None);
    let near = g.found_city_for(1, NEAR, None);
    let far = g.found_city_for(1, FAR, None);
    g.players[0].religion = Some("Taoism".into());
    g.players[0].holy_city = Some(ours);
    let city = g.cities.get_mut(&ours).unwrap();
    city.pressure.clear();
    city.pressure.insert("Taoism".into(), 500.0);
    g.current = 0;
    g.turn = 55;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_spreaders_share_out_the_targets();
    let units = columns
        .iter()
        .map(|column| {
            let uid = g.spawn_test_unit("missionary", 0, (*column, 10));
            let unit = g.units.get_mut(&uid).unwrap();
            unit.religion = Some("Taoism".into());
            unit.charges = 3;
            ai.remember_spreader_target(&g, uid, NEAR);
            uid
        })
        .collect();
    (g, ai, units, [near, far])
}

fn covered(ai: &AdvancedAi, g: &Game, uid: u32, cities: [u32; 2]) -> Vec<u32> {
    ai.cities_nearer_spreaders_cover(g, 0, uid, "Taoism", cities.into_iter())
        .into_iter()
        .collect()
}

#[test]
fn spreaders_share_out_the_targets_is_opt_in() {
    opt_in_off_in_both_controllers("spreaders-share-out-the-targets", |ai| {
        ai.spreaders_share_out_the_targets
    });
    let (g, mut ai, units, cities) = corps(&[14, 12]);
    ai.disable_spreaders_share_out_the_targets();
    assert!(covered(&ai, &g, units[1], cities).is_empty());
}

#[test]
fn the_nearest_unit_keeps_the_city_and_the_next_one_leaves_it() {
    let (g, ai, units, cities) = corps(&[14, 12]);
    assert!(covered(&ai, &g, units[0], cities).is_empty());
    assert_eq!(covered(&ai, &g, units[1], cities), vec![cities[0]]);
}

#[test]
fn a_city_that_needs_more_charges_takes_more_units() {
    let (mut g, ai, units, cities) = corps(&[14, 13, 12]);
    let city = g.cities.get_mut(&cities[0]).unwrap();
    city.pressure.insert("Buddhism".into(), 700.0);
    // Three charges, two of them spare, do not turn 700 pressure; six do.
    assert!(covered(&ai, &g, units[1], cities).is_empty());
    assert_eq!(covered(&ai, &g, units[2], cities), vec![cities[0]]);
}

#[test]
fn a_unit_that_stopped_walking_or_lost_its_charges_covers_nothing() {
    let (mut g, ai, units, cities) = corps(&[14, 12]);
    g.turn += WALKING_TURNS;
    assert_eq!(covered(&ai, &g, units[1], cities), vec![cities[0]]);
    g.turn += 1;
    assert!(covered(&ai, &g, units[1], cities).is_empty());
    g.turn -= 1;
    g.units.get_mut(&units[0]).unwrap().charges = 0;
    assert!(covered(&ai, &g, units[1], cities).is_empty());
}

#[test]
fn a_covered_city_stays_when_it_is_the_only_target() {
    let (g, ai, units, cities) = corps(&[14, 12]);
    let only = [cities[0]].into_iter();
    assert!(ai
        .cities_nearer_spreaders_cover(&g, 0, units[1], "Taoism", only)
        .is_empty());
}

/// The whole step: the second unit walks past the near city's queue to the
/// far one, and the first goes on.
#[test]
fn the_step_sends_the_second_unit_to_the_other_city() {
    for gene in [false, true] {
        let (mut g, mut ai, units, _) = corps(&[14, 12]);
        if !gene {
            ai.disable_spreaders_share_out_the_targets();
        }
        ai.enable_spreader_keeps_its_target();
        for uid in &units {
            assert!(ai.advanced_missionary_step(&mut g, 0, *uid, true));
        }
        let walks: Vec<Pos> = units
            .iter()
            .map(|uid| ai.spreader_targets.borrow()[uid].city)
            .collect();
        assert_eq!(walks, vec![NEAR, if gene { FAR } else { NEAR }]);
    }
}
