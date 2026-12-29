//! Check the resource arguments independently of the later city-site pass.
use super::*;
use crate::mapgen::generate_with_script_and_leader_starts;
use crate::setup::{BaseRuleset, MapPoles, MapTopology, WorldAge};

#[test]
fn only_ffa_uses_the_bbm_abundant_settings() {
    let normal = MapOptions::default().resources;
    assert_eq!(normal, ResourceProfile::Standard);
    let stock = Density::new(normal, StartPosition::Balanced, MapScript::Pangaea);
    assert_eq!(
        (stock.target, stock.luxury, stock.strategic),
        (30.0, 19.33, 21.7)
    );
    assert_eq!(
        (stock.land_weight, stock.sea_divisor, stock.sea_adjacent),
        (1.0, 12.0, 3.0)
    );

    let ffa = ResourceProfile::CplFfa;
    let rich = Density::new(ffa, StartPosition::Balanced, MapScript::Pangaea);
    assert_eq!(
        (rich.target, rich.luxury, rich.strategic),
        (32.0, 20.0, 19.0)
    );
    assert_eq!(
        (rich.land_weight, rich.sea_divisor, rich.sea_adjacent),
        (1.2, 6.0, 1.5)
    );
    assert_eq!(
        Density::new(ffa, StartPosition::Standard, MapScript::Pangaea).land_weight,
        1.0
    );
    assert_eq!(
        Density::new(ffa, StartPosition::Balanced, MapScript::Primordial).land_weight,
        1.0
    );
    assert_eq!(arguments(MapScript::Highlands, ffa).water_luxuries, 1);
    assert_eq!(arguments(MapScript::RichHighlands, ffa).water_luxuries, 3);
    assert_eq!(arguments(MapScript::Primordial, ffa).water_luxuries, 2);
    assert_eq!(arguments(MapScript::Primordial, normal).water_luxuries, 3);
}

#[test]
fn the_new_rates_reach_the_land_and_sea_before_players_are_seated() {
    let size = MapSize::for_players(10);
    let rules = Rules::base(BaseRuleset::CplPractice);
    let count = |profile| {
        let mut totals = [0_usize; 4];
        for seed in 611400..611404 {
            let (map, _) = generate_with_script_and_leader_starts(
                &rules,
                size.width,
                size.height,
                10,
                15,
                size.natural_wonders,
                size.continents,
                MapScript::Pangaea,
                MapTopology::Flat,
                MapPoles::Poles,
                &[],
                &[],
                MapOptions {
                    resources: profile,
                    world_age: WorldAge::New,
                    start_position: StartPosition::Balanced,
                    ..MapOptions::default()
                },
                &mut Rng::new(seed),
            );
            for t in map.tiles.values() {
                let Some(r) = t.resource else {
                    continue;
                };
                let i = if rules.is_water(t) {
                    3
                } else {
                    match rules.resources[r].class.as_str() {
                        "luxury" => 0,
                        "strategic" => 1,
                        "bonus" => 2,
                        _ => continue,
                    }
                };
                totals[i] += 1;
            }
        }
        totals
    };
    let regular = count(ResourceProfile::Standard);
    let abundant = count(ResourceProfile::CplFfa);
    for i in 0..4 {
        assert!(abundant[i] > regular[i], "{i}: {regular:?} -> {abundant:?}");
    }
}
