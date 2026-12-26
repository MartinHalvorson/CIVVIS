use super::*;

const OUR_CITY: Pos = (4, 10);
const RIVAL_CITY: Pos = (19, 10);

/// Open grassland with no units: our city at (4, 10), a rival major's at
/// (19, 10), on ground we have explored.
fn board() -> Game {
    let mut g = Game::new_full(2, 32, 20, 48_551, 250, 0, true);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    g.found_city_for(0, OUR_CITY, None);
    g.found_city_for(1, RIVAL_CITY, None);
    g.players[0].explored.insert(RIVAL_CITY);
    g
}

fn plots(g: &Game) -> Vec<Pos> {
    g.map.tiles.keys().copied().collect()
}

fn with_the_gene() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_new_cities_keep_clear_of_rivals();
    ai
}

/// Off, nothing is charged anywhere.
#[test]
fn the_gene_off_charges_nothing() {
    let g = board();
    let off = AdvancedAi::new();
    for pos in plots(&g) {
        assert_eq!(
            off.rival_war_line_site_penalty(&g, 0, pos, &[RIVAL_CITY]),
            0.0
        );
    }
}

/// On, a site pays exactly when the rival major's city is within seven tiles,
/// and the board holds sites on the line and one tile beyond it.
#[test]
fn a_site_pays_at_seven_tiles_from_a_rival_major_and_not_at_eight() {
    let g = board();
    let on = with_the_gene();
    let (mut at_seven, mut at_eight) = (0, 0);
    for pos in plots(&g) {
        let distance = g.wdist(pos, RIVAL_CITY);
        let expected = if distance <= WAR_LINE_TILES {
            WAR_LINE_SITE_PENALTY
        } else {
            0.0
        };
        assert_eq!(
            on.rival_war_line_site_penalty(&g, 0, pos, &[RIVAL_CITY]),
            expected,
            "{pos:?} at {distance} tiles"
        );
        at_seven += usize::from(distance == WAR_LINE_TILES);
        at_eight += usize::from(distance == WAR_LINE_TILES + 1);
    }
    assert!(at_seven > 0, "fixture: a site on the line");
    assert!(at_eight > 0, "fixture: a site one tile beyond it");
}

/// A city of our own and a city-state's are not a rival major's.
#[test]
fn our_own_city_and_a_city_state_charge_nothing() {
    let mut g = board();
    let on = with_the_gene();
    for pos in plots(&g) {
        assert_eq!(on.rival_war_line_site_penalty(&g, 0, pos, &[OUR_CITY]), 0.0);
    }
    g.players[1].is_minor = true;
    for pos in plots(&g) {
        assert_eq!(
            on.rival_war_line_site_penalty(&g, 0, pos, &[RIVAL_CITY]),
            0.0
        );
    }
}

/// The site score carries the charge: the whole of it seven tiles from the
/// rival's city, where the older six-tile term is silent, and none at eight.
#[test]
fn the_site_score_carries_the_charge() {
    let g = board();
    let on = with_the_gene();
    let off = AdvancedAi::new();
    let charge = |pos: Pos| {
        off.settlement_static_value_uncached(&g, 0, pos)
            - on.settlement_static_value_uncached(&g, 0, pos)
    };
    let on_the_line = (RIVAL_CITY.0 - WAR_LINE_TILES, RIVAL_CITY.1);
    let beyond = (RIVAL_CITY.0 - WAR_LINE_TILES - 1, RIVAL_CITY.1);
    assert_eq!(g.wdist(on_the_line, RIVAL_CITY), WAR_LINE_TILES);
    assert_eq!(g.wdist(beyond, RIVAL_CITY), WAR_LINE_TILES + 1);
    assert!(
        (charge(on_the_line) - WAR_LINE_SITE_PENALTY).abs() < 1e-9,
        "on the line"
    );
    assert_eq!(charge(beyond), 0.0, "one tile beyond");
}

/// A fog-honest seat is charged only for a rival city on ground it has
/// explored.
#[test]
fn a_rival_city_in_the_fog_charges_nothing() {
    let mut g = board();
    g.players[0].explored.remove(&RIVAL_CITY);
    let on = with_the_gene();
    assert!(on.battlefront_observation);
    let off = AdvancedAi::new();
    let site = (RIVAL_CITY.0 - WAR_LINE_TILES, RIVAL_CITY.1);
    assert_eq!(
        on.settlement_static_value_uncached(&g, 0, site),
        off.settlement_static_value_uncached(&g, 0, site)
    );
}
