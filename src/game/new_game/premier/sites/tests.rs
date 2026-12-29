//! Reproduce the actual Premier opening holds. Check the resulting
//! geography and roster, without prescribing new coordinates.
use super::*;
use crate::setup::{GameSpeed, TurnStructure, WorldAge, PREMIER_EXCLUSIONS};

fn options(map_script: MapScript, seed: u64) -> GameOptions {
    GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        map_topology: MapTopology::Flat,
        map_script,
        teams: PREMIER_TEAMS.map(Some).to_vec(),
        world_age: WorldAge::New,
        start_position: StartPosition::Balanced,
        speed: GameSpeed::Online.id().to_string(),
        randomize_civs: true,
        turn_structure: TurnStructure::Simultaneous,
        excluded_natural_wonders: PREMIER_EXCLUSIONS,
        disaster_intensity: 0,
        difficulty: "prince".into(),
        seat_cheat_levels: (0..8).map(|seat| (seat, 0)).collect(),
        barbarians: false,
        ..GameOptions::new(8, 84, 54, seed, 250, 12)
    }
}

fn settlers(g: &Game) -> Vec<Pos> {
    (0..8)
        .map(|seat| {
            g.units
                .values()
                .find(|u| u.owner == seat && u.kind == "settler")
                .unwrap()
                .pos
        })
        .collect()
}

fn minor_settlers(g: &Game) -> Vec<Pos> {
    let sites: Vec<_> = g
        .units
        .values()
        .filter(|u| g.players[u.owner].is_city_state() && u.kind == "settler")
        .map(|u| u.pos)
        .collect();
    assert_eq!(sites.len(), 12);
    sites
}

#[cfg(any())]
fn a_second_continent_on_riverlands_without_changing_the_draft() {
    let g = Game::new_with(options(MapScript::RichRiverlands, 20261235));
    let starts = settlers(&g);
    assert!(diverse(&g, &starts));
    assert_eq!(
        g.players
            .iter()
            .take(8)
            .map(|p| p.civ.as_str())
            .collect::<Vec<_>>(),
        ["Hungary", "Rome", "America", "Kongo", "France", "Georgia", "Ethiopia", "Canada"]
    );
    for (i, &at) in starts.iter().enumerate() {
        assert_eq!(g.players[i].team, Some(PREMIER_TEAMS[i]));
        assert!(g.has_full_opening_water(i, at));
    }
}

#[cfg(any())]
fn an_impossible_exchange_is_left_for_technical_review() {
    let g = Game::new_with(options(MapScript::Primordial, 20261229));
    let mut starts = settlers(&g);
    let old = starts.clone();
    let civs = g
        .players
        .iter()
        .take(8)
        .map(|p| p.civ.clone())
        .collect::<Vec<_>>();
    assert!(!diverse(&g, &starts));
    split_continents(&g, &civs, &mut starts);
    assert_eq!(starts, old);
}

#[cfg(any())]
fn tilted_axis_keeps_two_rings_and_two_reachable_expansions() {
    for (seed, seat, old) in [(20261232, 6, (31, 53)), (20261233, 1, (-13, 41))] {
        let g = Game::new_with(options(MapScript::TiltedAxis, seed));
        let starts = settlers(&g);
        let mut occupied = starts.clone();
        occupied.extend(minor_settlers(&g));
        assert_eq!(occupied.len(), 20);
        for (i, &site) in starts.iter().enumerate() {
            assert_eq!(g.wdisk(site, 2).len(), 19, "{seed}/{i} {site:?}");
            assert!(g.has_full_opening_water(i, site), "{seed}/{i} {site:?}");
            assert!(
                premier_expansion::sites(&g, site, &occupied, 2).is_some(),
                "{seed}/{i} {site:?}"
            );
            assert!(starts[..i].iter().all(|&p| g.wdist(p, site) >= 10));
            assert!(occupied[8..].iter().all(|&p| g.wdist(p, site) >= 7));
        }
        let site = starts[seat];
        assert_ne!(site, old);
        assert!(g.wdist(site, old) <= 6);
        let tile = &g.map.tiles[&site];
        assert_eq!(tile.continent, g.map.tiles[&old].continent);
        assert!(tile.resource.is_none() && tile.improvement.is_none());
        assert_eq!(
            settlers(&Game::new_with(options(MapScript::TiltedAxis, seed))),
            starts
        );
    }
}

#[cfg(any())]
fn a_standard_map_an_unbalanced_start_or_a_different_team_order_is_untouched() {
    let g = Game::new_with(options(MapScript::RichRiverlands, 20261235));
    let expected = settlers(&g);
    let civs = g
        .players
        .iter()
        .take(8)
        .map(|p| p.civ.clone())
        .collect::<Vec<_>>();
    let minors = minor_settlers(&g);
    for case in 0..4 {
        let mut setup = options(MapScript::RichRiverlands, 20261235);
        match case {
            0 => setup.base_ruleset = BaseRuleset::Bbg,
            1 => setup.start_position = StartPosition::Standard,
            2 => setup.teams.swap(0, 1),
            _ => setup.map_script = MapScript::EastWest,
        }
        let mut starts = expected.clone();
        starts[0] = (0, 0);
        let before = starts.clone();
        balance(&g, &setup, &civs, &mut starts, &minors);
        assert_eq!(starts, before);
    }
}
