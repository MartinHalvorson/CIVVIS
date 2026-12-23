use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

/// A coastal Religion seat that has founded, with an ocean tile explored,
/// `spreaders` ready Missionaries and a rival it has never met. Returns the
/// game, the capital's tile and the rival's city.
fn founder(spreaders: usize) -> (Game, Pos, u32) {
    for seed in 0..60u64 {
        let mut g = Game::new_full(2, 40, 24, 911_300 + seed, 250, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        g.current = 0;
        let mut land: Vec<Pos> = g
            .map
            .tiles
            .iter()
            .filter(|(_, tile)| g.rules.is_passable(tile) && !g.rules.is_water(tile))
            .map(|(pos, _)| *pos)
            .collect();
        land.sort();
        let sea = |g: &Game, pos: Pos| {
            g.nbrs(pos)
                .into_iter()
                .find(|next| g.map.get(*next).is_some_and(|tile| g.rules.is_water(tile)))
        };
        let Some((home, water)) = land
            .iter()
            .find_map(|pos| sea(&g, *pos).map(|water| (*pos, water)))
        else {
            continue;
        };
        let Some(far) = land.iter().copied().find(|pos| g.wdist(*pos, home) >= 12) else {
            continue;
        };
        g.place_city(0, home, None);
        g.place_city(1, far, None);
        g.map.tiles.get_mut(&water).unwrap().terrain = crate::name!("ocean");
        g.players[0].religion = Some("Buddhism".to_string());
        g.players[0].met.remove(&1);
        g.players[1].met.remove(&0);
        g.players[0].explored.clear();
        g.players[0].explored.insert(water);
        for _ in 0..spreaders {
            let uid = g.spawn_test_unit("missionary", 0, home);
            let unit = g.units.get_mut(&uid).unwrap();
            unit.religion = Some("Buddhism".to_string());
            unit.charges = 3;
        }
        let city = g.player_city_ids(1)[0];
        return (g, home, city);
    }
    panic!("fixture: no seed gave a coastal founder and a distant rival");
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_religion_seat_charts_the_rivals();
    if gene {
        ai.enable_religion_crossing_starts_early();
    }
    ai
}

fn go_to_war(g: &mut Game) {
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
}

/// `count` enemy Warriors on land `lo..=hi` tiles from `home`, in our sight.
fn enemies(g: &mut Game, home: Pos, count: usize, lo: i32, hi: i32) -> Vec<u32> {
    let mut spots: Vec<Pos> = g
        .wdisk(home, hi)
        .into_iter()
        .filter(|pos| {
            g.wdist(*pos, home) >= lo
                && g.city_at(*pos).is_none()
                && g.map
                    .get(*pos)
                    .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
        })
        .collect();
    spots.sort();
    assert!(spots.len() >= count, "fixture: land for {count} enemies");
    spots
        .into_iter()
        .take(count)
        .map(|pos| {
            let enemy = g.spawn_test_unit("warrior", 1, pos);
            // A Scout of ours beside it: the seat reads only what it sees.
            g.spawn_test_unit("scout", 0, pos);
            enemy
        })
        .collect()
}

#[test]
fn it_is_opt_in() {
    opt_in_off_in_both_controllers("religion-crossing-starts-early", |ai| {
        ai.religion_crossing_starts_early
    });
}

#[test]
fn one_ready_spreader_opens_the_crossing() {
    let (g, _, _) = founder(1);
    assert!(!seat(false).religion_corps_needs_ocean(&g, 0));
    assert!(seat(true).religion_corps_needs_ocean(&g, 0));
    // None ready: nobody to send.
    let (g, _, _) = founder(0);
    assert!(!seat(true).religion_corps_needs_ocean(&g, 0));
}

#[test]
fn a_met_rival_with_no_city_on_the_map_still_needs_the_ocean() {
    let (mut g, _, city) = founder(2);
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    assert!(!seat(false).religion_corps_needs_ocean(&g, 0));
    assert!(seat(true).religion_corps_needs_ocean(&g, 0));
    // Its city found: the crossing is no longer what is missing.
    let at = g.cities[&city].pos;
    g.players[0].explored.insert(at);
    assert!(!seat(true).religion_corps_needs_ocean(&g, 0));
}

#[test]
fn only_a_war_near_our_cities_shuts_the_crossing() {
    let (mut g, home, _) = founder(2);
    go_to_war(&mut g);
    assert!(!seat(false).religion_corps_needs_ocean(&g, 0));
    assert!(seat(true).religion_corps_needs_ocean(&g, 0), "a quiet war");

    let mut one = g.clone();
    enemies(&mut one, home, 1, 2, NEAR_WAR_TILES);
    assert!(
        seat(true).religion_corps_needs_ocean(&one, 0),
        "one straggler"
    );

    let mut two = g.clone();
    let near = enemies(&mut two, home, NEAR_WAR_SOLDIERS, 2, NEAR_WAR_TILES);
    assert!(!seat(true).religion_corps_needs_ocean(&two, 0));
    // The same two at peace are nobody's war.
    two.at_war.clear();
    assert!(seat(true).religion_corps_needs_ocean(&two, 0));
    assert_eq!(near.len(), NEAR_WAR_SOLDIERS);
}

#[test]
fn it_needs_the_charting_gene_and_the_religion_lane() {
    let (g, _, _) = founder(2);
    let mut bare = AdvancedAi::targeting(VictoryTarget::Religion);
    bare.enable_religion_crossing_starts_early();
    assert!(!bare.religion_corps_needs_ocean(&g, 0));
    let mut science = AdvancedAi::targeting(VictoryTarget::Science);
    science.enable_religion_seat_charts_the_rivals();
    science.enable_religion_crossing_starts_early();
    assert!(!science.religion_corps_needs_ocean(&g, 0));
}
