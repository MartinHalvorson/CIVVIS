//! Preserve the model's observed ranged-unit history across fresh native boards.
//!
//! This is an estimate from unit types we actually saw, not a cached exact city
//! reading. Unknown native city readings remain unknown; current exact readings
//! still outrank the model in `Game::city_ranged_strength`.

use std::collections::BTreeMap;

use civvis::mirror::{host_major_seat_map, modeled_major_player_count, LiveMirror, StateSnapshot};

#[derive(Clone, Default)]
pub(super) struct History {
    // Host ids survive met-gated roster changes; civilization guards identity.
    strongest: BTreeMap<(usize, String), i64>,
    seat: Option<(i32, String, String, usize)>,
    turn: Option<u32>,
}

impl History {
    /// Call on the imported board BEFORE deciding, never after simulated actions.
    /// Read mapped real units, not counters the planner may have mutated.
    pub(super) fn observe_and_apply(&mut self, board: &mut LiveMirror, state: &StateSnapshot) {
        let seat = (
            state.seat.local_player,
            state.seat.civ.clone(),
            state.seat.leader.clone(),
            state.seat.players,
        );
        if self.seat.as_ref().is_some_and(|previous| *previous != seat)
            || self.turn.is_some_and(|previous| state.turn < previous)
        {
            self.strongest.clear();
        }
        self.seat = Some(seat);
        self.turn = Some(state.turn);

        let seats = host_major_seat_map(state, modeled_major_player_count(&board.game));
        // Firaxis unit IDs are local to each player. The imported facts are
        // keyed by unique board IDs, so two rivals can both contribute even
        // when their host IDs coincide. Ignore unmapped or simulated units.
        let mut observed = vec![0_i64; board.game.players.len()];
        for (uid, facts) in board.game.host_unit_facts.iter() {
            if facts.civ6_id.is_none() {
                continue;
            }
            let Some(unit) = board.game.units.get(uid) else {
                continue;
            };
            let spec = &board.game.rules.units[unit.kind];
            if spec.arms_cities() {
                // Nominal type strength only. Combat modifiers do not persist.
                let best = &mut observed[unit.owner];
                *best = (*best).max(spec.ranged_strength.round() as i64);
            }
        }
        let identities = usize::try_from(state.seat.local_player)
            .ok()
            .map(|host| (host, state.seat.civ.as_str()))
            .into_iter()
            .chain(
                state
                    .rivals
                    .iter()
                    .map(|rival| (rival.player, rival.civ.as_str())),
            );
        for (host, civ) in identities {
            let Some(&owner) = seats.get(&host) else {
                continue;
            };
            let Some(&strength) = observed.get(owner) else {
                continue;
            };
            self.strongest.retain(|(previous_host, previous_civ), _| {
                *previous_host != host || previous_civ == civ
            });
            let remembered = self.strongest.entry((host, civ.to_owned())).or_default();
            *remembered = (*remembered).max(strength);
            if *remembered > 0 {
                let counter = board.game.players[owner]
                    .counters
                    .entry("strongest_ranged_built".into())
                    .or_default();
                *counter = (*counter).max(*remembered);
            }
        }
    }
}

#[cfg(test)]
#[path = "host_ranged_history/tests.rs"]
mod tests;
