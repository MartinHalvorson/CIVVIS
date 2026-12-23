use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::VictoryTarget;

const NEAR: Pos = (20, 10);
const FAR: Pos = (38, 10);
const OURS: Pos = (4, 10);

/// Our Missionary at (12, 10), eight tiles east to one rival city, eighteen
/// west around the map to another, and eight west to a city of ours.
fn on_the_march() -> (Game, AdvancedAi, u32) {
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
    let ours = g.found_city_for(0, OURS, None);
    g.found_city_for(1, NEAR, None);
    g.found_city_for(1, FAR, None);
    g.players[0].religion = Some("Taoism".into());
    g.players[0].holy_city = Some(ours);
    let city = g.cities.get_mut(&ours).unwrap();
    city.pressure.clear();
    city.pressure.insert("Taoism".into(), 500.0);
    let uid = g.spawn_test_unit("missionary", 0, (12, 10));
    let unit = g.units.get_mut(&uid).unwrap();
    unit.religion = Some("Taoism".into());
    unit.charges = 3;
    g.current = 0;
    g.turn = 55;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_spreader_keeps_its_target();
    (g, ai, uid)
}

fn kept(ai: &AdvancedAi, g: &Game, uid: u32, sites: &[Pos]) -> Option<usize> {
    ai.kept_spreader_target(g, 0, uid, sites.iter().map(|site| (false, *site)))
}

#[test]
fn spreader_keeps_its_target_is_opt_in() {
    opt_in_off_in_both_controllers("spreader-keeps-its-target", |ai| {
        ai.spreader_keeps_its_target
    });
    let (g, mut ai, uid) = on_the_march();
    ai.disable_spreader_keeps_its_target();
    ai.remember_spreader_target(&g, uid, NEAR);
    assert!(ai.spreader_targets.borrow().is_empty());
}

#[test]
fn an_open_target_is_kept_over_one_that_is_no_nearer() {
    let (g, ai, uid) = on_the_march();
    assert_eq!(kept(&ai, &g, uid, &[FAR, NEAR]), None);
    ai.remember_spreader_target(&g, uid, NEAR);
    assert_eq!(kept(&ai, &g, uid, &[FAR, NEAR]), Some(1));
    assert_eq!(kept(&ai, &g, uid, &[NEAR, FAR]), None);
    // Converted, or covered by an earlier order: no longer in the list.
    assert_eq!(kept(&ai, &g, uid, &[FAR]), None);
}

#[test]
fn a_city_at_most_half_as_far_is_taken_instead() {
    let (g, ai, uid) = on_the_march();
    ai.remember_spreader_target(&g, uid, FAR);
    assert_eq!(kept(&ai, &g, uid, &[NEAR, FAR]), None);
}

#[test]
fn an_urgent_city_is_taken_instead() {
    let (g, ai, uid) = on_the_march();
    ai.remember_spreader_target(&g, uid, NEAR);
    assert_eq!(kept(&ai, &g, uid, &[OURS, NEAR]), None);
    let reopens = [(true, FAR), (false, NEAR)];
    assert_eq!(
        ai.kept_spreader_target(&g, 0, uid, reopens.into_iter()),
        None
    );
}

#[test]
fn a_war_or_three_turns_without_progress_releases_the_target() {
    let (mut g, ai, uid) = on_the_march();
    ai.remember_spreader_target(&g, uid, NEAR);
    g.turn = 58;
    assert_eq!(kept(&ai, &g, uid, &[FAR, NEAR]), Some(1));
    ai.remember_spreader_target(&g, uid, NEAR);
    g.turn = 59;
    assert_eq!(kept(&ai, &g, uid, &[FAR, NEAR]), None);
    g.relocate(uid, (14, 10));
    ai.remember_spreader_target(&g, uid, NEAR);
    assert_eq!(kept(&ai, &g, uid, &[FAR, NEAR]), Some(1));
    g.at_war.insert((0, 1));
    assert_eq!(kept(&ai, &g, uid, &[FAR, NEAR]), None);
}

#[test]
fn the_memory_follows_the_unit_to_its_new_id() {
    let (g, mut ai, uid) = on_the_march();
    ai.remember_spreader_target(&g, uid, NEAR);
    ai.remap_spreader_targets(&BTreeMap::from([(uid, uid + 100)]));
    let targets = ai.spreader_targets.borrow();
    assert_eq!(targets.keys().copied().collect::<Vec<_>>(), [uid + 100]);
}

/// The whole step: a unit that set out for the near city walks on to it even
/// after the far one has grown into the better score.
#[test]
fn the_march_goes_on_to_the_city_it_set_out_for() {
    for gene in [false, true] {
        let (mut g, mut ai, uid) = on_the_march();
        if !gene {
            ai.disable_spreader_keeps_its_target();
        }
        assert!(ai.advanced_missionary_step(&mut g, 0, uid, true));
        let start = g.units[&uid].pos;
        assert!(g.wdist(start, NEAR) < 8, "it sets out for the near city");
        let far = g.city_at(FAR).unwrap();
        g.cities.get_mut(&far).unwrap().pop = 20;
        g.units.get_mut(&uid).unwrap().moves_left = 4.0;
        g.turn += 1;
        assert!(ai.advanced_missionary_step(&mut g, 0, uid, true));
        let now = g.wdist(g.units[&uid].pos, NEAR);
        assert_eq!(now < g.wdist(start, NEAR), gene, "gene {gene}: {now} away");
    }
}
