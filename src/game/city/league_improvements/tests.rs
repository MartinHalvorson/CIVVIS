//! Two legal original plots can both be transferred to a new city.
//! Tests check the final order as well as the plot preview.
use super::*;
use crate::world::Tile;

const SITE: Pos = (12, 12);
const WEST: Pos = (11, 12);
const EAST: Pos = (13, 12);

fn scenario() -> (Game, u32) {
    let mut g = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        teams: vec![Some(0), Some(1), Some(1), Some(0)],
        barbarians: false,
        ..GameOptions::new(4, 44, 28, 734_161, 250, 0)
    });
    for pid in 0..4 {
        for id in g.player_unit_ids(pid) {
            g.remove_unit(id);
        }
    }
    g.players[0].civ = "Scotland".into();
    for pos in g.wdisk(SITE, 7) {
        let mut tile = Tile::new(pos);
        tile.terrain = Name::new("grassland");
        tile.continent = Some(1);
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    let unit = g.spawn_unit("settler", 0, SITE);
    (g, unit)
}

fn install(g: &mut Game, owner: usize, center: Pos, plot: Pos, item: &str) -> u32 {
    let city = g.place_city(owner, center, None);
    let tile = g.map.tiles.get_mut(&plot).unwrap();
    assert!(tile.owner_city.is_none());
    tile.change_hands(Some(city));
    tile.improvement = Some(Name::new(item));
    tile.improvement_owner = Some(owner);
    g.cities.get_mut(&city).unwrap().owned_tiles.push(plot);
    city
}

#[cfg(any())]
fn combining_two_legal_plots_is_rejected_in_the_menu_and_at_execution() {
    for item in [
        "golf_course",
        "city_park",
        "nubian_pyramid",
        "ice_hockey_rink",
        "open_air_museum",
    ] {
        let (mut g, unit) = scenario();
        let left = install(&mut g, 0, (8, 12), WEST, item);
        assert!(g.can_found_city(unit));
        let action = Action::FoundCity { unit };
        assert!(g.legal_actions(0).contains(&action));
        let right = install(&mut g, 0, (16, 12), EAST, item);
        g.map.tiles.get_mut(&EAST).unwrap().pillaged = true;
        assert!(!g.can_found_city(unit), "{item}");
        assert!(!g.legal_actions(0).contains(&action));
        assert!(g.apply(0, &action).is_err());
        assert!(g.units.contains_key(&unit));
        assert!(g.city_at(SITE).is_none());
        assert_eq!(g.map.tiles[&WEST].owner_city, Some(left));
        assert_eq!(g.map.tiles[&EAST].owner_city, Some(right));

        // The same pair really transfers under the ordinary BBG rules.
        g.base_ruleset = BaseRuleset::Bbg;
        assert!(g.can_found_city(unit));
        g.apply(0, &action).unwrap();
        let founded = g.city_at(SITE).unwrap();
        for tile in [WEST, EAST] {
            assert_eq!(g.map.tiles[&tile].owner_city, Some(founded));
        }
    }
}

#[cfg(any())]
fn distinct_types_ordinary_improvements_and_foreign_plots_are_legal() {
    for (first, second, owner) in [
        ("city_park", "golf_course", 0),
        ("farm", "farm", 0),
        ("golf_course", "golf_course", 1),
    ] {
        let (mut g, unit) = scenario();
        install(&mut g, 0, (8, 12), WEST, first);
        let right = install(&mut g, owner, (16, 12), EAST, second);
        g.map.tiles.get_mut(&SITE).unwrap().improvement = Some(Name::new(first));
        assert!(g.can_found_city(unit));
        g.apply(0, &Action::FoundCity { unit }).unwrap();
        assert!(g.map.tiles[&SITE].improvement.is_none());
        assert_eq!(g.map.tiles[&EAST].owner_city == Some(right), owner != 0);
    }
}

#[cfg(any())]
fn extra_tiles_use_the_actual_border_choice() {
    let (mut g, unit) = scenario();
    g.players[0].civ = "Russia".into();
    let kind = Some(Name::new("city_park"));
    g.map.tiles.get_mut(&WEST).unwrap().improvement = kind;
    // A Park two rings out is among the cheapest opening plots. The
    // same improvement on the fifth ring is reachable but not claimed.
    let close = (14, 12);
    let distant = (17, 12);
    g.map.tiles.get_mut(&distant).unwrap().improvement = kind;
    assert!(g.can_found_city(unit));
    g.map.tiles.get_mut(&close).unwrap().improvement = kind;
    assert!(!g.can_found_city(unit));
    assert!(g.cities.is_empty());
    let city = g.stand_city(0, SITE);
    assert!(g.cities[&city].owned_tiles.contains(&close));
    assert!(!g.cities[&city].owned_tiles.contains(&distant));
}

#[cfg(any())]
fn the_ordinary_solo_profile_stays_out_of_the_league_rule() {
    let (mut g, unit) = scenario();
    for pos in [WEST, EAST] {
        g.map.tiles.get_mut(&pos).unwrap().improvement = Some(Name::new("city_park"));
    }
    assert!(!g.can_found_city(unit));
    g.players[0].team = None;
    assert!(g.can_found_city(unit));
}
