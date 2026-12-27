use super::*;
use crate::ai::advanced::AdvancedAi;

fn start_pantheon_game(seed: u64) -> Game {
    let mut g = Game::new_full(2, 30, 18, seed, 200, 0, false);
    g.current = 0;
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|u| g.units[u].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    g.players[0].faith = 200.0;
    // Take Religious Settlements on rival so we test board choices cleanly.
    g.players[1].pantheon = Some("religious_settlements".to_string());
    g
}

#[test]
fn pantheons_read_full_start_board_is_reversible_and_off_by_default() {
    let basic = BasicAi::new();
    assert!(!basic.pantheons_read_full_start_board);
    let mut ai = AdvancedAi::new();
    ai.enable_pantheons_read_full_start_board();
    ai.disable_pantheons_read_full_start_board();
    let mut g = start_pantheon_game(71_000);
    let cap = g.player_city_ids(0)[0];
    let centre = g.cities[&cap].pos;
    for pos in g.wdisk(centre, 3) {
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            tile.terrain = crate::name!("tundra");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.river_edges = [false; 6];
        }
    }
    let mut off = BasicAi::new();
    off.expansion_pantheon = true;
    off.pursue_religion = true;
    off.research_with_government(&mut g, 0, false, None);
    let off_pick = g.players[0].pantheon.clone();
    assert_ne!(off_pick.as_deref(), Some("dance_of_the_aurora"));
}

#[test]
fn preserves_religious_settlements_when_available() {
    let mut g = start_pantheon_game(71_001);
    g.players[1].pantheon = None;
    let cap = g.player_city_ids(0)[0];
    let centre = g.cities[&cap].pos;
    for pos in g.wdisk(centre, 2) {
        if pos != centre {
            if let Some(tile) = g.map.tiles.get_mut(&pos) {
                tile.terrain = crate::name!("desert");
                tile.feature = Some(crate::name!("floodplains"));
            }
        }
    }
    let mut ai = BasicAi::new();
    ai.expansion_pantheon = true;
    ai.pantheons_read_full_start_board = true;
    ai.research_with_government(&mut g, 0, false, None);
    assert_eq!(
        g.players[0].pantheon.as_deref(),
        Some("religious_settlements"),
        "free Settler must remain #1 when available"
    );
}

#[test]
fn picks_lady_of_the_reeds_on_floodplains_start_when_settlements_taken() {
    let mut g = start_pantheon_game(71_002);
    let cap = g.player_city_ids(0)[0];
    let centre = g.cities[&cap].pos;
    let mut placed = 0;
    for pos in g.wdisk(centre, 2) {
        if pos != centre && placed < 5 {
            if let Some(tile) = g.map.tiles.get_mut(&pos) {
                tile.terrain = crate::name!("desert");
                tile.hills = false;
                tile.feature = Some(crate::name!("floodplains"));
                tile.resource = None;
                placed += 1;
            }
        }
    }
    let mut ai = BasicAi::new();
    ai.expansion_pantheon = true;
    ai.pantheons_read_full_start_board = true;
    ai.research_with_government(&mut g, 0, false, None);
    assert_eq!(
        g.players[0].pantheon.as_deref(),
        Some("lady_of_the_reeds_and_marshes"),
        "5 Floodplains/Marsh tiles should pick Lady of the Reeds (+2 Prod each)"
    );
}

#[test]
fn picks_dance_of_the_aurora_on_tundra_holy_site_start() {
    let mut g = start_pantheon_game(71_003);
    let cap = g.player_city_ids(0)[0];
    let centre = g.cities[&cap].pos;
    for pos in g.wdisk(centre, 3) {
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            tile.terrain = crate::name!("tundra");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.river_edges = [false; 6];
        }
    }
    let mut ai = BasicAi::new();
    ai.expansion_pantheon = true;
    ai.pursue_religion = true;
    ai.pantheons_read_full_start_board = true;
    ai.research_with_government(&mut g, 0, false, None);
    assert_eq!(
        g.players[0].pantheon.as_deref(),
        Some("dance_of_the_aurora"),
        "+6 Tundra Holy Site start should pick Dance of the Aurora"
    );
}

#[test]
fn picks_river_goddess_on_river_religion_start_without_stronger_terrain_pantheon() {
    let mut g = start_pantheon_game(71_004);
    let cap = g.player_city_ids(0)[0];
    let centre = g.cities[&cap].pos;
    for pos in g.wdisk(centre, 3) {
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.river_edges = [true, false, false, false, false, false];
        }
    }
    let mut ai = BasicAi::new();
    ai.expansion_pantheon = true;
    ai.pursue_religion = true;
    ai.pantheons_read_full_start_board = true;
    ai.research_with_government(&mut g, 0, false, None);
    assert_eq!(
        g.players[0].pantheon.as_deref(),
        Some("river_goddess"),
        "river-rich Holy Site start should pick River Goddess (+2 Housing +2 Amenities)"
    );
}
