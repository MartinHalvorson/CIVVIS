//! Whom and what an order means on the host's side: its ids for the cities, the
//! players and the city-states of the planning board.

use civvis::game::Game;
use civvis::mirror::{self, LiveMirror, StateSnapshot};
use civvis::{hex, Pos};

/// The host's id for one of our own cities.
pub(crate) fn host_city_id(mirror_state: &LiveMirror, city: u32) -> Option<i64> {
    let mut ids = mirror_state.cid_of.iter();
    ids.find_map(|(host, model)| (*model == city).then_some(*host))
}

/// Any city the host has shown us, by its plot: its host id and its owner. The host
/// numbers cities within a player, so an id without the owner names nothing.
pub(crate) fn host_city_target(
    mirror_state: &LiveMirror,
    state: &StateSnapshot,
    city: u32,
) -> Option<(i64, i32)> {
    let city = mirror_state.game.cities.get(&city)?;
    let (x, y) = hex::axial_to_offset(city.pos.0, city.pos.1);
    if let Some(host) = state.cities.iter().find(|host| (host.x, host.y) == (x, y)) {
        let owner = if state.seat.local_player >= 0 {
            state.seat.local_player
        } else {
            0
        };
        return Some((host.id, owner));
    }
    for rival in &state.rivals {
        if let Some(host) = rival.cities.iter().find(|host| (host.x, host.y) == (x, y)) {
            return Some((host.id, rival.player as i32));
        }
    }
    for minor in &state.minors {
        if let Some(host) = minor.cities.iter().find(|host| (host.x, host.y) == (x, y)) {
            return Some((host.id, minor.player as i32));
        }
    }
    None
}

/// The host's player id for a seat of the board.
///
/// A major keeps its seat. A city-state is found through a city of its own, since
/// the board's roster of them need not have the host's numbering.
pub(crate) fn host_player_target(
    mirror_state: &LiveMirror,
    state: &StateSnapshot,
    player: usize,
) -> Option<i64> {
    mirror::host_rival_for_seat(
        state,
        player,
        mirror::modeled_major_player_count(&mirror_state.game),
    )
    .map(|rival| rival.player as i64)
    .or_else(|| {
        mirror_state
            .game
            .cities
            .values()
            .filter(|city| city.owner == player)
            .find_map(|city| {
                host_city_target(mirror_state, state, city.id).map(|(_, owner)| owner as i64)
            })
    })
}

/// The host's player id for a city-state's seat, by the mirror's own seating rule.
///
/// Not through a city: one met by a Scout before its centre is in view has none on
/// the board, and the first envoy to it must still cross.
pub(crate) fn host_minor_target(
    mirror_state: &LiveMirror,
    state: &StateSnapshot,
    player: usize,
) -> Option<i64> {
    mirror::minor_actor_assignments(&mirror_state.game, state)
        .into_iter()
        .find(|(minor, seat)| *seat == player && minor.is_city_state())
        .map(|(minor, _)| minor.player as i64)
}

/// Whether a move is the capture of a civilian: an enemy civilian or support unit
/// stands on the tile, and neither a soldier of theirs nor a unit of ours.
/// Religious units are neither captured nor killed by walking onto them.
pub(crate) fn move_captures(game: &Game, unit: u32, to: Pos) -> bool {
    let Some(mover) = game.units.get(&unit) else {
        return false;
    };
    // `CanCapture` in `Units.xml` is for land and naval soldiers only.
    let mover_spec = &game.rules.units[mover.kind];
    if mover_spec.class != "military" || mover_spec.domain.as_deref() == Some("air") {
        return false;
    }
    let mut civilian = false;
    for other in game.units.values().filter(|other| other.pos == to) {
        if other.owner == mover.owner || !game.is_at_war(mover.owner, other.owner) {
            return false;
        }
        // A Trader is plundered (`UNITOPERATION_PILLAGE_ROUTE`), not captured.
        if other.kind == "trader" {
            continue;
        }
        match game.rules.units[other.kind].class.as_str() {
            "military" => return false,
            "civilian" | "support" => civilian = true,
            _ => {}
        }
    }
    civilian
}
