//! Match the original sort down to the winning tiles, including ties and gaps.

use super::*;
use crate::hex::{axial_to_offset, disk, distance, offset_to_axial};
use crate::name::Name;

#[test]
fn interior_slots_are_the_sorted_disk_without_its_center() {
    let center = (-11, 13);
    let mut tiles = disk(center, 2);
    tiles.retain(|&p| p != center);
    let actual: Vec<_> = (0..tiles.len())
        .map(|i| {
            let (slot, ring) = WorkOrder::Interior.slot(i);
            (ring.unwrap(), tiles[slot])
        })
        .collect();
    let mut expected: Vec<_> = tiles
        .into_iter()
        .map(|p| (distance(p, center), p))
        .collect();
    expected.sort_unstable();
    assert_eq!(actual, expected);
}

fn tiles(work: &[SettlementWorkTile]) -> Vec<(Pos, i32, Yields, u64)> {
    work.iter()
        .map(|t| (t.pos, t.ring, t.yields, t.resource_value.to_bits()))
        .collect()
}

#[test]
fn growth_matches_a_measured_and_sorted_scan_including_at_the_seam() {
    let mut game = Game::new_full(2, 32, 20, 529, 250, 0, false);
    game.map.topology = crate::world::Topology::Cylinder;
    let ai = AdvancedAi::new();
    for (col, row) in [(10, 10), (22, 11), (0, 9), (31, 10)] {
        let center = offset_to_axial(col, row);
        let mut positions = Vec::new();
        let mut rings = Vec::new();
        for p in disk(center, 2) {
            if p == center {
                continue;
            }
            let (x, y) = axial_to_offset(p.0, p.1);
            let work = offset_to_axial(x.rem_euclid(game.map.width), y);
            positions.push((work, game.map.tiles.index_of(work).unwrap()));
            rings.push(distance(p, center));
        }
        let order = if col == 0 || col == game.map.width - 1 {
            WorkOrder::Wrapped(&rings)
        } else {
            WorkOrder::Interior
        };
        for blocked in [0, 0x12a45, 0x3ffff] {
            for (i, &(work, _)) in positions.iter().enumerate() {
                let tile = game.map.tiles.get_mut(&work).unwrap();
                tile.owner_city = (blocked & (1 << i) != 0).then_some(0);
                tile.terrain = Name::new("plains");
                tile.hills = blocked != 0 && i % 3 == 0;
                tile.feature = None;
                tile.resource = None;
                tile.improvement = None;
            }
            SettlementRulesTable::with_rules(&game.rules, |rules| {
                let forecast = |walk: WorkOrder<'_>, cache: Option<&mut SettlementWorkCache>| {
                    let mut scratch = ForecastScratch::new();
                    let mut worked = Vec::new();
                    let summary = ai.settlement_growth_forecast_core_indexed(
                        &game,
                        0,
                        center,
                        game.map.tiles.index_of(center),
                        &positions,
                        walk,
                        5.0,
                        rules,
                        cache,
                        None,
                        Some(&mut worked),
                        &mut scratch,
                    );
                    (
                        summary.score.to_bits(),
                        summary.turns_to_four.map(f64::to_bits),
                        summary.reached_population,
                        summary.dependable_jobs.to_bits(),
                        tiles(&scratch.candidates),
                        tiles(&worked),
                    )
                };
                let reference = forecast(WorkOrder::Measure, None);
                assert_eq!(forecast(order, None), reference);
                let mut cache = SettlementWorkCache::default();
                cache.prepare(&game, false, false);
                assert_eq!(forecast(order, Some(&mut cache)), reference);
                assert_eq!(forecast(order, Some(&mut cache)), reference);
            });
        }
    }
}
