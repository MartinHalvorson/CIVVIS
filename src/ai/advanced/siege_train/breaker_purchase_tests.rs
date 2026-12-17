//! `breaker-bought-for-the-siege`: the wall-breaker a held siege waits for.

use std::sync::Arc;

use super::tests::walled_city;
use super::*;

/// `walled_city` (Ancient Walls, 100 points) at war, a city of ours six to
/// nine tiles away with Masonry and a full treasury, and
/// `melee` Swordsmen plus `ranged` Archers two tiles from the walls.
fn held_siege(melee: usize, ranged: usize) -> (Game, AdvancedAi, u32, u32) {
    let (mut g, cid) = walled_city();
    // Off the arena: an arena builds and buys only fighting units.
    g.map_script = crate::setup::MapScript::Pangaea;
    g.at_war.insert((0, 1));
    g.record_contact(0, 1);
    let target = g.cities[&cid].pos;
    let site = g
        .map
        .tiles
        .values()
        .filter(|tile| {
            g.rules.is_passable(tile)
                && !g.rules.is_water(tile)
                && tile.owner_city.is_none()
                && (6..=9).contains(&g.wdist(tile.pos, target))
        })
        .map(|tile| tile.pos)
        .min()
        .expect("room for a city of ours");
    let own = g.found_city_for(0, site, None);
    for tech in [
        "masonry",
        "bronze_working",
        "construction",
        "mining",
        "the_wheel",
    ] {
        g.players[0].techs.insert(crate::name::Name::new(tech));
    }
    g.players[0].gold = 2_000.0;
    let posts: Vec<Pos> = g
        .wring(target, 2)
        .into_iter()
        .filter(|p| {
            g.map
                .get(*p)
                .is_some_and(|t| g.rules.is_passable(t) && !g.rules.is_water(t))
        })
        .collect();
    assert!(posts.len() >= melee + ranged, "room around the walls");
    for (n, pos) in posts.iter().take(melee + ranged).enumerate() {
        let kind = if n < melee { "swordsman" } else { "archer" };
        g.spawn_test_unit(kind, 0, *pos);
    }
    let mut ai = AdvancedAi::new();
    ai.siege_needs_a_breaker = true;
    ai.siege_breaker_waits.insert(
        target,
        BreakerWait {
            since: g.turn,
            last: g.turn,
            nearest: i32::MAX,
            nearest_turn: g.turn,
        },
    );
    (g, ai, cid, own)
}

fn owned(g: &Game, kind: &str) -> usize {
    g.units
        .values()
        .filter(|unit| unit.owner == 0 && unit.kind == kind)
        .count()
}
