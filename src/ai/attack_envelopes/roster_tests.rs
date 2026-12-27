//! Reference checks for the reach cache's roster keys and tile sets.

use super::*;
use crate::world::WorldMap;
use std::collections::BTreeSet;
use std::sync::Arc;

#[cfg(any())]
fn a_city_fold_follows_the_roster_across_edits_and_swaps() {
    let mut g = Game::new_full(2, 24, 16, 56_931, 100, 0, false);
    let site = g.units[&g.player_unit_ids(0)[0]].pos;
    let cid = g.found_city_for(0, site, None);
    let fold = |game: &Game| {
        let actual = BasicAi::envelope_city_fingerprint(game);
        // The reach key's fold, finished like every sight key.
        let mut expected = FINGERPRINT_SEED;
        for city in game.cities.values() {
            for value in [
                u64::from(city.id),
                city.owner as u64,
                city.pos.0 as u64,
                city.pos.1 as u64,
            ] {
                expected = (expected ^ value).wrapping_mul(FINGERPRINT_SEED);
                expected ^= expected >> 29;
            }
        }
        assert_eq!(actual, crate::game::vision_avalanche(expected));
        actual
    };
    let stamp = fold(&g);
    let key = BasicAi::attack_envelope_fingerprint(&g, None);
    let mut other = g.clone();
    assert_eq!(other.cities.cached_location_stamp(), Some(stamp));
    other.cities.get_mut(&cid).unwrap().owner = 1;
    assert_eq!(other.cities.cached_location_stamp(), None);
    let captured = fold(&other);
    assert_ne!(captured, stamp);
    assert_eq!(fold(&g), stamp);
    assert_ne!(BasicAi::attack_envelope_fingerprint(&other, None), key);

    std::mem::swap(&mut g.cities, &mut other.cities);
    assert_eq!(g.cities.cached_location_stamp(), Some(captured));
    assert_eq!(fold(&other), stamp);
    g.cities.values_mut().next().unwrap().pos.0 += 1;
    assert_ne!(fold(&g), captured);
    let city = g.cities.remove(&cid).unwrap();
    let empty = fold(&g);
    g.cities.insert(cid, city);
    assert_ne!(fold(&g), empty);
    g.cities.clear();
    assert_eq!(fold(&g), empty);
}

#[cfg(any())]
fn flags_links_and_signed_coordinates_occupy_distinct_fields() {
    let mut g = Game::new_full(2, 24, 16, 65_931, 100, 0, false);
    let uid = g.player_unit_ids(0)[0];
    let mut keys = BTreeSet::new();
    for linked in [None, Some(0), Some(u32::MAX)] {
        for patrol in [None, Some((-1, -1)), Some((0, -1)), Some((-1, 0))] {
            for flags in 0..16 {
                for formation in [0, 1, u8::MAX] {
                    let u = g.units.get_mut(&uid).unwrap();
                    u.formation = formation;
                    u.zoc_stopped = flags & 1 != 0;
                    u.started_turn_in_zoc = flags & 2 != 0;
                    u.acted = flags & 4 != 0;
                    u.moved = flags & 8 != 0;
                    u.air_patrol = true;
                    u.air_patrol_pos = patrol;
                    u.linked_to = linked;
                    assert!(keys.insert(BasicAi::envelope_units_fold(&g, None)));
                }
            }
        }
    }
}

#[cfg(any())]
fn sensitive_positions_include_the_peer_and_two_rings_even_at_seams() {
    let mut g = Game::new_full(2, 24, 16, 56_932, 100, 0, false);
    let uid = g.player_unit_ids(0)[0];
    let peer = g.player_unit_ids(1)[0];
    for map in [
        WorldMap::new(20, 14),
        WorldMap::arena(20, 14),
        WorldMap::mobius(20, 15),
        WorldMap::globe(4),
    ] {
        g.map = map;
        let all: Vec<_> = g.map.tiles.keys().copied().collect();
        let home = all[0];
        let other = *all.last().unwrap();
        g.units.get_mut(&uid).unwrap().pos = home;
        g.units.get_mut(&uid).unwrap().linked_to = Some(peer);
        g.units.get_mut(&peer).unwrap().pos = other;
        for flood in [
            Vec::new(),
            vec![home, home],
            all.iter().step_by(8).copied().collect(),
            all,
        ] {
            let got = BasicAi::envelope_sensitive_tiles(&g, &g.units[&uid], &flood);
            // Two rings: a unit two tiles out can stop a step out of the
            // flood with its zone of control.
            let mut expected = BTreeSet::new();
            for pos in [home, other].into_iter().chain(flood) {
                expected.insert(pos);
                for near in g.nbrs(pos) {
                    expected.insert(near);
                    expected.extend(g.nbrs(near));
                }
            }
            assert!(got.iter().copied().eq(expected));
        }
    }
}

#[cfg(any())]
fn combine_each_pair_of_reach_sets_like_sort_and_dedup() {
    let select = |mask: i32| {
        (0..6)
            .filter(|i| mask & (1 << i) != 0)
            .map(|i| (i - 3, 1))
            .collect::<Vec<_>>()
    };
    for a in 0..64 {
        let raw = Arc::new(EnvelopeReach::from_tiles(select(a)));
        for b in 0..64 {
            let strikes = select(b);
            let union = EnvelopeReach::including_strikes(Some(&raw), strikes.clone());
            assert_eq!(union.as_slice(), select(a | b));
            if b & !a == 0 {
                assert!(Arc::ptr_eq(&union, &raw));
            }
            let unsorted = strikes.iter().rev().chain(&strikes).copied().collect();
            assert_eq!(
                EnvelopeReach::including_strikes(Some(&raw), unsorted),
                union
            );
        }
    }
    assert_eq!(
        EnvelopeReach::including_strikes(None, vec![(1, 0), (1, 0)]).as_slice(),
        &[(1, 0)]
    );
}
