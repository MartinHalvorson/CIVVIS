//! The growth forecast must break ties in exactly the same order at the map seam.

use super::*;
use crate::hex;

#[test]
fn inner_plots_then_outer_plots_in_position_order() {
    let mut disk = hex::disk((0, 0), 2);
    disk.retain(|&p| p != (0, 0));
    let ordered = WORK_ORDER.map(|i| disk[i]);
    disk.sort_by_key(|&p| (hex::distance((0, 0), p), p));
    assert_eq!(ordered.as_slice(), disk);
}

#[test]
fn same_worked_plots_and_exact_growth_with_wrapping_and_blocked_jobs() {
    let mut g = Game::new_full(2, 32, 20, 853, 250, 0, false);
    assert_eq!(g.map.topology, crate::world::Topology::Cylinder);
    let ai = AdvancedAi::new();

    // All the remaining jobs tie within a ring. A different assignment
    // is detectable even if the growth score itself stays the same.
    for col in 0..g.map.width {
        for row in 6..=12 {
            let p = hex::offset_to_axial(col, row);
            let t = g.map.tiles.get_mut(&p).unwrap();
            t.terrain = crate::name!("plains");
            t.hills = false;
            t.feature = None;
            t.resource = None;
            t.improvement = None;
            t.owner_city = ((col + 3 * row) % 7 == 0).then_some(1);
        }
    }
    let mut scratch = ForecastScratch::new();
    for row in [8, 9] {
        for col in [0, 1, 12, 30, 31] {
            let site = hex::offset_to_axial(col, row);
            let mut indexed = Vec::new();
            let mut rings = Vec::new();
            for p in hex::disk(site, 2) {
                if p == site {
                    continue;
                }
                let (c, r) = hex::axial_to_offset(p.0, p.1);
                let work = hex::offset_to_axial(c.rem_euclid(g.map.width), r);
                indexed.push((work, g.map.tiles.index_of(work).unwrap()));
                rings.push(hex::distance(site, p));
            }
            let mut forecast =
                |plots: &[(Pos, usize)],
                 distances: Option<&[i32]>,
                 cache: Option<&mut SettlementWorkCache>| {
                    let mut worked = Vec::new();
                    let result = SettlementRulesTable::with_rules(&g.rules, |table| {
                        ai.settlement_growth_forecast_core_indexed(
                            &g,
                            0,
                            site,
                            g.map.tiles.index_of(site),
                            plots,
                            distances,
                            5.0,
                            table,
                            cache,
                            None,
                            Some(&mut worked),
                            &mut scratch,
                        )
                    });
                    assert_eq!(worked.is_empty(), plots.is_empty());
                    (
                        result.score.to_bits(),
                        worked.iter().map(|t| (t.ring, t.pos)).collect::<Vec<_>>(),
                    )
                };
            let expected = forecast(&indexed, None, None);
            assert_eq!(
                forecast(&indexed, Some(&rings), None),
                expected,
                "at {site:?}"
            );
            // A site with no work cannot inherit a previous site's plots.
            assert!(forecast(&[], None, None).1.is_empty());
            SettlementWorkCache::with_for(&g, false, false, |cache| {
                assert_eq!(
                    forecast(&indexed, Some(&rings), Some(cache)),
                    expected,
                    "cached at {site:?}"
                );
            });
        }
    }
}
