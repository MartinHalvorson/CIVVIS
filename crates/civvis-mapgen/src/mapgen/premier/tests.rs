//! Deal complete practice worlds, including the city-states.
use super::*;
use crate::mapgen::{generate_with_script_and_leader_starts, MapOptions};
use crate::rng::Rng;
use crate::setup::{BaseRuleset, MapPoles, MapSize, MapTopology, StartPosition, WorldAge};

fn deal(script: MapScript, seed: u64) -> (WorldMap, Vec<Pos>) {
    let size = MapSize::for_players(8);
    let (width, height) = script.grid_dimensions(size.width, size.height);
    generate_with_script_and_leader_starts(
        &Rules::base(BaseRuleset::CplPractice),
        width,
        height,
        8,
        12,
        size.natural_wonders,
        size.continents,
        script,
        MapTopology::Flat,
        MapPoles::Poles,
        &[],
        &[],
        MapOptions {
            world_age: WorldAge::New,
            start_position: StartPosition::Balanced,
            first_team_west: (script == MapScript::EastWest).then_some(seed & 1 == 0),
            excluded_natural_wonders: &["bermuda_triangle", "matterhorn", "namib_sand_sea"],
            ..MapOptions::default()
        },
        &mut Rng::new(seed),
    )
}

#[test]
fn bands_at_standard_size_obey_both_strict_boundaries() {
    for x in 0..84 {
        assert_eq!(band(84, x, true, false), (31..=37).contains(&x));
        assert_eq!(band(84, x, false, false), (47..=53).contains(&x));
        assert_eq!(band(84, x, true, true), x < 25);
        assert_eq!(band(84, x, false, true), x > 59);
    }
}

#[test]
fn east_west_has_four_backline_seats_and_four_fronts_in_both_orders() {
    for seed in 320..326 {
        let (world, starts) = deal(MapScript::EastWest, seed);
        assert_eq!(starts.len(), 20);
        assert_eq!(starts.iter().collect::<BTreeSet<_>>().len(), 20);
        for (seat, &pos) in starts.iter().take(8).enumerate() {
            let west = [0, 3, 5, 6].contains(&seat) == (seed & 1 == 0);
            let (x, y) = hex::axial_to_offset(pos.0, pos.1);
            assert!(
                band(world.width, x, west, seat < 4),
                "seed {seed}, seat {seat} at {x},{y}"
            );
            for &other in &starts[..seat] {
                assert!(world.distance(pos, other) > 9);
            }
        }
    }
}

#[test]
fn the_standard_riverlands_grid_retains_its_profile_and_has_more_rivers() {
    let mut banks = [0, 0];
    for seed in 81..84 {
        for (index, map) in [MapScript::RichHighlands, MapScript::RichRiverlands]
            .into_iter()
            .enumerate()
        {
            let (world, starts) = deal(map, seed);
            assert_eq!(starts.len(), 20);
            assert_eq!((world.width, world.height), [(84, 54), (74, 46)][index]);
            let setup = map.size_for_grid(world.width, world.height).unwrap();
            assert_eq!(setup.id, "standard");
            assert_eq!(setup.max_religions, 5);
            banks[index] += world.tiles.values().filter(|tile| tile.has_river()).count();
        }
    }
    assert!(
        banks[1] * 84 * 54 > banks[0] * 74 * 46,
        "river tiles {banks:?}"
    );
}

#[test]
fn rich_highlands_changes_the_deal_without_changing_the_relief() {
    let (stock, _) = deal(MapScript::Highlands, 409);
    let (rich, _) = deal(MapScript::RichHighlands, 409);
    let mut different = 0;
    for (pos, tile) in &stock.tiles {
        let other = &rich.tiles[pos];
        assert_eq!((tile.terrain, tile.hills), (other.terrain, other.hills));
        if tile.resource != other.resource {
            different += 1;
        }
    }
    assert!(different > 0);
}
