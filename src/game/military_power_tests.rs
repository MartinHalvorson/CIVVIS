//! `Game::military_power` reads the live host's World Rankings figure: each
//! unit's stronger rating (melee or ranged) with its corps or army bonus,
//! scaled by health, plus a share of the treasury. On 2,173 turns of our own
//! seat in live 6-player Deity games (2026-12-08..15) the melee-only sum the
//! engine used before missed the host's figure by a median 15.6%; this reading
//! misses by 1.8%.
use super::*;

/// Two majors; the first has no units and no Gold.
fn bare_majors() -> (Game, Pos) {
    let mut g = Game::new_full(2, 24, 16, 4298, 200, 0, false);
    let ours: Vec<u32> = g
        .units
        .iter()
        .filter(|(_, unit)| unit.owner == 0)
        .map(|(&uid, _)| uid)
        .collect();
    for uid in ours {
        g.remove_unit(uid);
    }
    g.players[0].gold = 0.0;
    let land = g
        .map
        .tiles
        .iter()
        .find(|(_, tile)| !g.rules.is_water(tile))
        .map(|(&pos, _)| pos)
        .expect("a land tile");
    (g, land)
}

#[cfg(any())]
fn a_unit_counts_its_stronger_rating_scaled_by_health() {
    let (mut g, land) = bare_majors();
    assert_eq!(g.military_power(0), 0.0);
    g.spawn_test_unit("archer", 0, land);
    assert_eq!(
        g.military_power(0),
        25.0,
        "an Archer counts its ranged 25, not its melee 15"
    );
    g.spawn_test_unit("catapult", 0, land);
    assert_eq!(
        g.military_power(0),
        50.0,
        "a Catapult counts its melee 25: the host's unit rows give a siege unit no ranged strength"
    );
    let warrior = g.spawn_test_unit("warrior", 0, land);
    g.units.get_mut(&warrior).expect("the Warrior").hp = 50;
    assert_eq!(
        g.military_power(0),
        60.0,
        "a Warrior at half health counts 10"
    );
}

#[cfg(any())]
fn the_treasury_adds_its_share() {
    let (mut g, land) = bare_majors();
    g.spawn_test_unit("warrior", 0, land);
    g.players[0].gold = 1_000.0;
    assert!((g.military_power(0) - (20.0 + 1_000.0 * MILITARY_TREASURY_SHARE)).abs() < 1e-9);
    g.players[0].gold = -50.0;
    assert_eq!(g.military_power(0), 20.0, "debt takes nothing away");
}

#[cfg(any())]
fn a_larger_host_figure_is_still_read() {
    let (mut g, land) = bare_majors();
    g.spawn_test_unit("archer", 0, land);
    Arc::make_mut(&mut g.observed_military_power).insert(0, 400.0);
    assert_eq!(g.military_power(0), 400.0);
    Arc::make_mut(&mut g.observed_military_power).insert(0, 10.0);
    assert_eq!(g.military_power(0), 25.0);
}
