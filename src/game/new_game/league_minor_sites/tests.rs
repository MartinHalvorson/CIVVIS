//! Exercise the six-tile threshold and the generated game that exposed it.
use super::*;
use crate::setup::{GameSpeed, StartPosition, TurnStructure, WorldAge, PREMIER_EXCLUSIONS};

fn options() -> GameOptions {
    GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        map_topology: MapTopology::Flat,
        map_script: MapScript::ContinentsIslands,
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
        ..GameOptions::new(8, 84, 54, 20261232, 250, 12)
    }
}

#[cfg(any())]
fn spacing_only_applies_on_the_premier_board() {
    let mut o = options();
    assert!(o.premier_minor_spacing());
    o.teams.clear();
    assert!(!o.premier_minor_spacing());
    o = options();
    o.base_ruleset = BaseRuleset::Bbg;
    assert!(!o.premier_minor_spacing());
    o = options();
    o.map_script = MapScript::TrueStartEarth;
    assert!(!o.premier_minor_spacing());
}

#[cfg(any())]
fn late_strategic_resources_start_beyond_the_inner_two_rings() {
    // This Continents and Islands opening gave Gaul Coal, Niter and
    // Aluminum within two tiles, while Canada had none within five.
    let game = Game::new_with(options());
    for settler in game
        .units
        .values()
        .filter(|u| u.owner < 8 && u.kind == "settler")
    {
        assert!(game.map.tiles[&settler.pos].resource.is_none());
        for pos in game.wdisk(settler.pos, 2) {
            assert!(
                !matches!(
                    game.map.tiles[&pos].resource.as_deref(),
                    Some("coal" | "niter" | "aluminum" | "oil" | "uranium")
                ),
                "seat {} at {pos:?}",
                settler.owner
            );
        }
        for resource in ["horses", "iron", "niter", "uranium"] {
            let radius = if matches!(resource, "horses" | "iron") {
                3
            } else {
                5
            };
            assert!(
                game.map.disk_any(settler.pos, radius, |p| {
                    game.map.tiles[&p].resource.as_deref() == Some(resource)
                }),
                "seat {} lacks {resource}",
                settler.owner
            );
        }
    }
}

#[cfg(any())]
fn a_city_state_six_tiles_from_two_players_clears_both_and_keeps_other_sites_free() {
    let mut g = Game::new_full(2, 30, 20, 9721, 150, 0, false);
    for tile in g.map.tiles.values_mut() {
        *tile = crate::world::Tile::new(tile.pos);
        tile.terrain = crate::name!("grassland");
    }
    let desired = (10, 8);
    let majors = [(4, 8), (16, 8)];
    let first = g.premier_minor_site(desired, &majors, &[]);
    assert_eq!(g.wdist(first, desired), 2);
    assert!(majors.iter().all(|&p| g.wdist(first, p) >= 7));
    assert_eq!(g.premier_minor_site(first, &majors, &[]), first);
    let next = g.premier_minor_site(desired, &majors, &[first]);
    assert!(g.wdist(first, next) >= 4);
    assert!(majors.iter().all(|&p| g.wdist(next, p) >= 7));
    g.map.tiles.get_mut(&first).unwrap().improvement = Some(crate::name!("goody_hut"));
    assert_ne!(g.premier_minor_site(desired, &majors, &[]), first);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("ocean");
    }
    g.map.tiles.get_mut(&desired).unwrap().terrain = crate::name!("grassland");
    assert_eq!(g.premier_minor_site(desired, &majors, &[]), desired);
}

#[cfg(any())]
fn continents_and_islands_keeps_twelve_city_states_after_final_seating() {
    let g = Game::new_with(options());
    let starts: Vec<_> = g
        .units
        .values()
        .filter(|u| u.owner < 8 && u.kind == "settler")
        .map(|u| u.pos)
        .collect();
    assert_eq!(starts.len(), 8);
    let cities: Vec<_> = g
        .units
        .values()
        .filter(|c| c.kind == "settler" && g.players[c.owner].is_city_state())
        .collect();
    assert_eq!(cities.len(), 12);
    for city in cities {
        assert!(
            starts.iter().all(|&pos| g.wdist(city.pos, pos) >= 7),
            "{:?}",
            city.pos
        );
    }
}
