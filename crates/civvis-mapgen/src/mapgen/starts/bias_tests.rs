//! The rows each civilization ships and how the starts are dealt by them.

use super::*;
use crate::rules::{StartBias, TerrainBias};

/// Bare Grassland, with the starts of a small layout on it.
fn board() -> (WorldMap, Vec<Pos>) {
    let mut wm = WorldMap::new(44, 26);
    for tile in wm.tiles.values_mut() {
        tile.terrain = "grassland".into();
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
        tile.river_edges = [false; 6];
    }
    let starts = [(6, 8), (18, 8), (30, 8), (12, 18)];
    (wm, starts.map(|(x, y)| hex::offset_to_axial(x, y)).to_vec())
}

/// The plot `east` columns along the start's own row.
fn beside(start: Pos, east: i32) -> Pos {
    (start.0 + east, start.1)
}

fn civs(names: [&str; 4]) -> Vec<String> {
    names.map(str::to_string).to_vec()
}

fn dealt(wm: &WorldMap, starts: &[Pos], names: [&str; 4], seed: u64) -> Vec<Pos> {
    let mut sites = starts.to_vec();
    assign_starts_by_bias(
        &Rules::embedded(),
        wm,
        &mut sites,
        &civs(names),
        &mut Rng::new(seed),
    );
    let mut sorted = sites.clone();
    sorted.sort_unstable();
    let mut whole = starts.to_vec();
    whole.sort_unstable();
    assert_eq!(sorted, whole, "every start is dealt, and dealt once");
    sites
}

#[test]
fn seats_without_a_bias_are_dealt_every_start_once() {
    let (wm, starts) = board();
    for seed in 0..20 {
        dealt(&wm, &starts, ["Rome", "China", "Aztec", "Rome"], seed);
    }
}

#[test]
fn a_terrain_bias_takes_the_start_with_the_most_of_it() {
    let (mut wm, starts) = board();
    // Three starts have Tundra in reach, the third of them the most.
    for (start, plots) in [(0, 1), (2, 5), (3, 3)] {
        let ring = wm.disk(starts[start], 2);
        for plot in ring.into_iter().filter(|p| *p != starts[start]).take(plots) {
            wm.tiles.get_mut(&plot).unwrap().terrain = "tundra".into();
        }
    }
    for seed in 0..20 {
        let sites = dealt(&wm, &starts, ["Rome", "Russia", "China", "Aztec"], seed);
        assert_eq!(sites[1], starts[2]);
        // Canada asks a tier sooner, and Russia has the next best.
        let sites = dealt(&wm, &starts, ["Russia", "Rome", "Canada", "Aztec"], seed);
        assert_eq!((sites[2], sites[0]), (starts[2], starts[3]));
    }
}

#[test]
fn a_resource_is_looked_for_within_two_plots() {
    let (mut wm, starts) = board();
    let near = beside(starts[3], 2);
    wm.tiles.get_mut(&near).unwrap().resource = Some("horses".into());
    let far = beside(starts[0], 3);
    wm.tiles.get_mut(&far).unwrap().resource = Some("horses".into());
    for seed in 0..20 {
        let sites = dealt(&wm, &starts, ["Mongolia", "Rome", "China", "Aztec"], seed);
        assert_eq!(sites[0], starts[3]);
    }
}

#[test]
fn a_river_is_looked_for_beside_the_start_and_then_three_plots_off() {
    let (mut wm, starts) = board();
    let far = beside(starts[1], 2);
    wm.tiles.get_mut(&far).unwrap().river_edges[0] = true;
    for seed in 0..20 {
        let sites = dealt(&wm, &starts, ["Rome", "China", "France", "Aztec"], seed);
        assert_eq!(sites[2], starts[1], "the only river within three");
    }
    let near = beside(starts[2], -1);
    wm.tiles.get_mut(&near).unwrap().river_edges[0] = true;
    for seed in 0..20 {
        let sites = dealt(&wm, &starts, ["Rome", "China", "France", "Aztec"], seed);
        assert_eq!(sites[2], starts[2], "a river next to the start comes first");
    }
}

#[test]
fn a_city_state_is_dealt_its_start_within_two_plots() {
    let (mut wm, starts) = board();
    let near = beside(starts[2], 1);
    wm.tiles.get_mut(&near).unwrap().terrain = "coast".into();
    let far = beside(starts[0], -3);
    wm.tiles.get_mut(&far).unwrap().terrain = "coast".into();
    let dry = beside(starts[1], 1);
    wm.tiles.get_mut(&dry).unwrap().terrain = "desert".into();
    for seed in 0..20 {
        let mut sites = starts.clone();
        assign_city_states_by_bias(
            &Rules::embedded(),
            &wm,
            &mut sites,
            &civs(["Nazca", "Kabul", "Geneva", "Nan Madol"]),
            &mut Rng::new(seed),
        );
        assert_eq!((sites[0], sites[3]), (starts[1], starts[2]));
    }
}

fn terrain(rows: &[(&str, Option<bool>, i32)]) -> Vec<TerrainBias> {
    rows.iter()
        .map(|(terrain, hills, tier)| TerrainBias {
            terrain: (*terrain).into(),
            hills: *hills,
            tier: *tier,
        })
        .collect()
}

/// `StartBiasTerrains`, `StartBiasFeatures`, `StartBiasResources` and
/// `StartBiasRivers`, by the tier each row ships.
#[test]
fn every_start_bias_carries_the_tier_its_row_ships() {
    let rules = Rules::embedded();
    let bias = |civ: &str| -> &StartBias { rules.civs[civ].start_bias.as_ref().expect(civ) };
    let hills = |tier: i32| {
        let climates = ["desert", "grassland", "plains", "tundra"];
        terrain(&climates.map(|climate| (climate, Some(true), tier)))
    };
    let one = |name: &str, tier: i32| terrain(&[(name, None, tier)]);
    for (civ, rows) in [
        ("Greece", hills(3)),
        ("Korea", hills(3)),
        ("Ethiopia", hills(2)),
        ("Mali", one("desert", 1)),
        ("Nubia", one("desert", 2)),
        ("Russia", one("tundra", 2)),
        ("Canada", terrain(&[("tundra", None, 1), ("snow", None, 5)])),
        (
            "Scythia",
            terrain(&[("grassland", Some(false), 5), ("plains", Some(false), 5)]),
        ),
        (
            "Maya",
            terrain(&[
                ("grassland", None, 1),
                ("plains", None, 1),
                ("desert", None, 3),
                ("snow", None, 3),
                ("tundra", None, 3),
            ]),
        ),
        ("Inca", one("mountain", 2)),
        ("America", one("mountain", 3)),
        ("Mapuche", one("mountain", 3)),
        ("Portugal", one("coast", 1)),
        ("Australia", one("coast", 2)),
        ("Indonesia", one("coast", 2)),
        ("Phoenicia", one("coast", 2)),
        ("England", one("coast", 3)),
        ("Japan", one("coast", 3)),
        ("Norway", one("coast", 3)),
        ("Netherlands", one("coast", 4)),
    ] {
        assert_eq!(bias(civ).terrain, rows, "{civ}");
    }

    let tiers = |tier: fn(&StartBias) -> i32| -> Vec<(&str, i32)> {
        let mut found: Vec<(&str, i32)> = rules
            .civs
            .iter()
            .filter_map(|(civ, spec)| Some((civ.as_str(), tier(spec.start_bias.as_ref()?))))
            .filter(|(_, tier)| *tier > 0)
            .collect();
        found.sort_unstable_by_key(|(civ, tier)| (*tier, *civ));
        found
    };
    assert_eq!(
        tiers(|bias| bias.feature_tier),
        [
            ("Vietnam", 1),
            ("Brazil", 2),
            ("Egypt", 2),
            ("Kongo", 2),
            ("Spain", 3),
            ("Hungary", 5),
            ("Norway", 5),
        ]
    );
    assert_eq!(
        tiers(|bias| bias.resource_tier),
        [
            ("Gaul", 2),
            ("Maya", 2),
            ("Mongolia", 2),
            ("Scythia", 2),
            ("Australia", 5),
            ("England", 5),
            ("Mali", 5),
            ("Nubia", 5),
            ("Ottomans", 5),
        ]
    );
    assert_eq!(
        tiers(|bias| bias.river_tier),
        [
            ("Netherlands", 2),
            ("Babylon", 3),
            ("France", 3),
            ("Hungary", 3),
            ("Khmer", 3),
            ("Sumeria", 3),
            ("Egypt", 5),
            ("Germany", 5),
        ]
    );

    let city_states: Vec<&str> = rules
        .city_states
        .roster
        .iter()
        .filter(|seat| seat.start_bias.is_some())
        .map(|seat| seat.name.as_str())
        .collect();
    assert_eq!(city_states, ["Nan Madol", "Nazca", "Rapa Nui"]);
}

#[test]
fn kupe_uses_a_shore_start_only_in_the_practice_profile() {
    let rules = Rules::base(crate::setup::BaseRuleset::CplPractice);
    let original = Rules::embedded();
    assert!(starts_at_sea(&original, "Maori"));
    assert!(!starts_at_sea(&rules, "Maori"));
    let (mut wm, mut starts) = board();
    let harbor = starts[3];
    wm.tiles.get_mut(&beside(harbor, 1)).unwrap().terrain = "coast".into();
    assign_starts_by_bias(
        &rules,
        &wm,
        &mut starts,
        &civs(["Maori", "Rome", "Rome", "Rome"]),
        &mut Rng::new(17),
    );
    assert_eq!(starts[0], harbor);
}

#[test]
fn practice_checks_a_second_resource_or_feature_tier_independently() {
    let rules = Rules::base(crate::setup::BaseRuleset::CplPractice);
    for (civ, resource, feature) in [
        ("Scythia", Some("sheep"), None),
        ("Kongo", None, Some("forest")),
    ] {
        let (mut wm, mut starts) = board();
        let target = starts[2];
        let tile = wm.tiles.get_mut(&beside(target, 1)).unwrap();
        tile.resource = resource.map(Name::new);
        tile.feature = feature.map(Name::new);
        assert!(start_answers_bias(&rules, &wm, target, civ));
        assert!(!start_answers_bias(&rules, &wm, starts[0], civ));
        assign_starts_by_bias(
            &rules,
            &wm,
            &mut starts,
            &civs([civ, "Rome", "Rome", "Rome"]),
            &mut Rng::new(27),
        );
        assert_eq!(starts[0], target);
    }
}
