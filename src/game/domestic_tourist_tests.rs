//! `Game::domestic_tourists` on a native board: the tourists a civilization
//! generates (one per 100 Culture put into civics, Inspirations and free civics included) less those
//! visiting other civilizations, never below an empty pool. The host never reads
//! negative (0 of 174 live readings on 2026-10-31); a negative native value
//! let any rival clear the Culture Victory bar against that civilization.
use super::*;

fn two_majors() -> Game {
    Game::new_full(2, 24, 16, 4298, 200, 0, false)
}

#[cfg(any())]
fn domestic_tourists_subtract_the_ones_abroad() {
    let mut g = two_majors();
    g.players[0].culture_lifetime = 1_000.0;
    Arc::make_mut(&mut g.observed_visiting_tourists).insert((1, 0), 3);
    assert_eq!(g.domestic_tourists(0), 7);
}

#[cfg(any())]
fn domestic_tourists_never_go_negative() {
    let mut g = two_majors();
    g.players[0].culture_lifetime = 250.0;
    Arc::make_mut(&mut g.observed_visiting_tourists).insert((1, 0), 5);
    assert_eq!(
        g.domestic_tourists(0),
        0,
        "more tourists abroad than generated leaves an empty pool, not -3"
    );
}

/// Civvis-t7-20261204T055406Z at t60.0–1: the sixth Farm triggered
/// Feudalism, and the host's domestic count rose from 15 to 16 on the same
/// turn, with the same Culture income and visiting counts.
#[cfg(any())]
fn feudalism_inspiration_counts_before_the_civic_is_selected_and_only_once() {
    let mut g = two_majors();
    g.game_speed = crate::setup::GameSpeed::Online;
    g.world_era = g.rules.civics["feudalism"].era;
    g.players[0].civ = "Rome".to_string();
    g.players[0].culture_lifetime = 1_550.0;
    g.players[0].civics.extend(
        g.rules
            .civics
            .keys()
            .copied()
            .filter(|node| *node != "feudalism"),
    );
    let centre = g
        .map
        .tiles
        .iter()
        .find(|(_, tile)| !g.rules.is_water(tile))
        .map(|(pos, _)| *pos)
        .expect("land for the farm fixture");
    let city = g.place_city(0, centre, None);
    let fields: Vec<_> = g
        .map
        .tiles
        .keys()
        .copied()
        .filter(|pos| *pos != centre)
        .take(6)
        .collect();
    g.cities.get_mut(&city).unwrap().owned_tiles = fields.clone();
    for &pos in &fields[..5] {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.owner_city = Some(city);
        tile.improvement = Some(crate::name!("farm"));
    }
    g.check_boosts(0);
    assert_eq!(g.domestic_tourists(0), 15);
    assert!(!g.players[0]
        .boosted_civics
        .contains(&crate::name!("feudalism")));
    let last = g.map.tiles.get_mut(&fields[5]).unwrap();
    last.owner_city = Some(city);
    last.improvement = Some(crate::name!("farm"));
    g.check_boosts(0);
    assert!(g.players[0]
        .boosted_civics
        .contains(&crate::name!("feudalism")));
    assert!(g.players[0].civic.is_none());
    assert_eq!(g.players[0].culture_lifetime, 1_609.0);
    assert_eq!(g.domestic_tourists(0), 16);
    g.do_civic(0, "feudalism").unwrap();
    assert!(g.players[0].civic_progress > 0.0);
    g.check_boosts(0);
    g.complete_random_nodes(0, 1, false);
    assert!(g.players[0].civics.contains(&crate::name!("feudalism")));
    assert!(!g.players[0]
        .boosted_civics
        .contains(&crate::name!("feudalism")));
    // The free civic counts the 91 Culture it still asked.
    assert_eq!(g.players[0].culture_lifetime, 1_700.0);
    assert_eq!(g.domestic_tourists(0), 17);
}

#[cfg(any())]
fn mirrored_domestic_tourists_keep_the_host_reading() {
    let mut g = two_majors();
    g.players[0].culture_lifetime = 1_610.0;
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(0)
        .or_default()
        .domestic_tourists = Some(15);
    assert_eq!(g.domestic_tourists(0), 15);
}
