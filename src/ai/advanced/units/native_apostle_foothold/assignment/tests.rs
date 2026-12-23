use super::*;
use std::sync::Arc;

const FAITH: &str = "Buddhism";
const SITE: Pos = (21, 8);
const FIRST: Pos = (6, 18);

fn board() -> (Game, AdvancedAi, u32) {
    let mut g = Game::new_full(4, 40, 24, 866_311, 250, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    g.current = 0;
    g.at_war.clear();
    g.turn = 85;
    g.victory_conditions.religious = true;
    g.place_city(0, (4, 8), None);
    g.place_city(1, FIRST, None);
    let cid = g.place_city(2, SITE, None);
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    g.players[0].religion = Some(FAITH.into());
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    for (owner, faith) in [(0, FAITH), (1, "Shinto"), (2, "Taoism"), (3, FAITH)] {
        Arc::make_mut(&mut g.observed_majority_religion).insert(owner, faith.into());
    }
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(0)
        .or_default()
        .religious_conversion = Some([2, 4]);
    Arc::make_mut(&mut g.observed_city_religion_markers).insert(cid);
    let uid = g.spawn_test_unit("missionary", 0, (8, 8));
    let unit = g.units.get_mut(&uid).unwrap();
    unit.religion = Some(FAITH.into());
    unit.charges = 3;
    unit.hp = 100;
    unit.moves_left = 4.0;
    Arc::make_mut(&mut g.host_unit_facts)
        .entry(uid)
        .or_default()
        .civ6_id = Some(2_228_226);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_religion_seat_counts_the_pressure();
    ai.start_crossing(&g, uid, &g.cities[&cid]);
    (g, ai, uid)
}

fn pick(ai: &AdvancedAi, g: &Game, uid: u32) -> Option<usize> {
    ai.native_apostle_foothold(g, 0, uid, FAITH, [FIRST, SITE])
}

#[test]
fn a_trip_follows_the_host_unit_across_board_ids_and_expires_without_progress() {
    let (mut g, mut ai, uid) = board();
    assert_eq!(pick(&ai, &g, uid), Some(1));
    let next = g.spawn_test_unit("missionary", 0, (10, 8));
    let unit = g.units.get_mut(&next).unwrap();
    unit.religion = Some(FAITH.into());
    unit.charges = 3;
    unit.hp = 100;
    unit.moves_left = 4.0;
    let facts = Arc::make_mut(&mut g.host_unit_facts);
    facts.entry(uid).or_default().civ6_id = Some(999);
    facts.entry(next).or_default().civ6_id = Some(2_228_226);
    ai.remap_unit_memory(&[(uid, next)].into());
    g.turn += 1;
    assert_eq!(pick(&ai, &g, uid), None);
    assert_eq!(pick(&ai, &g, next), Some(1));
    g.turn += 1;
    assert_eq!(pick(&ai, &g, next), Some(1));
    assert_eq!(pick(&ai, &g, next), Some(1), "same frame");
    g.turn += 1;
    assert_eq!(pick(&ai, &g, next), None);
    assert!(ai.spreader_crossings.borrow().is_empty());
}

#[test]
fn a_foreign_city_must_still_be_a_safe_unconverted_target() {
    let (g, ai, uid) = board();
    for case in 0..7 {
        let (mut board, trial) = (g.clone(), ai.clone());
        let cid = board.city_at(SITE).unwrap();
        match case {
            0 => {
                board.at_war.insert((0, 2));
            }
            1 => {
                Arc::make_mut(&mut board.observed_majority_religion).insert(2, FAITH.into());
            }
            2 => board.cities.get_mut(&cid).unwrap().owner = 1,
            3 => {
                Arc::make_mut(&mut board.observed_city_religion_markers).remove(&cid);
            }
            4 => board.units.get_mut(&uid).unwrap().charges = 2,
            5 => {
                let foe = board.spawn_test_unit("apostle", 2, (8, 9));
                board.units.get_mut(&foe).unwrap().religion = Some("Taoism".into());
            }
            _ => board.turn += 3,
        }
        assert_eq!(pick(&trial, &board, uid), None, "case {case}");
        assert_eq!(pick(&trial, &g, uid), None, "released case {case}");
    }
}

#[test]
fn keep_home_and_covered_cities_out_of_the_march() {
    let (g, mut ai, uid) = board();
    let mut fresh = ai.clone();
    fresh.forget_unit_memory();
    assert_eq!(pick(&fresh, &g, uid), None);
    let covered = ai.clone();
    assert_eq!(
        covered.native_apostle_foothold(&g, 0, uid, FAITH, [FIRST]),
        None
    );
    assert_eq!(pick(&covered, &g, uid), None);
    assert_eq!(
        ai.native_apostle_foothold(&g, 0, uid, FAITH, [(4, 8), SITE]),
        None
    );
    assert_eq!(pick(&ai, &g, uid), None);
    ai.start_crossing(&g, uid, &g.cities[&g.city_at(SITE).unwrap()]);
    ai.retarget(VictoryTarget::Science);
    assert_eq!(pick(&ai, &g, uid), None);
}
