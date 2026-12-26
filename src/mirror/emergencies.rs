//! What the host's running Emergencies take off their target's units.
//!
//! `state.emergencies` names each one's target and members. The members of a
//! Military, Nuclear or Betrayal Emergency have the better of every fight
//! between units with its target (`Game::emergency_strength_against_units`).

use super::HostStepCtx;
use crate::game::emergency_strength_loss;
use std::collections::BTreeMap;

/// The engine's name of the host's `EmergencyAlliances` row.
fn kind(host: &str) -> &'static str {
    match host.trim() {
        "EMERGENCY_MILITARY" => "military",
        "EMERGENCY_NUCLEAR" => "nuclear",
        "EMERGENCY_BACKSTAB" => "betrayal",
        _ => "",
    }
}

pub(super) fn apply(ctx: &mut HostStepCtx<'_>) {
    let Some(emergencies) = &ctx.state.emergencies else {
        // An older control mod; what the board knows stands.
        return;
    };
    let local = i64::from(ctx.state.seat.local_player);
    let seat_of = |host: i64| {
        if host == local {
            return Some(0);
        }
        let host = usize::try_from(host).ok()?;
        ctx.seat_of_host.get(&host).copied()
    };
    let mut lost = vec![BTreeMap::new(); ctx.game.players.len()];
    for emergency in emergencies {
        let amount = emergency_strength_loss(kind(&emergency.kind));
        // At zero turns left it still runs.
        if amount == 0 || !emergency.begun || emergency.turns_left < 0 {
            continue;
        }
        let Some(target) = seat_of(emergency.target) else {
            continue;
        };
        for member in emergency.members.iter().filter_map(|host| seat_of(*host)) {
            *lost[target].entry(member).or_insert(0) += amount;
        }
    }
    for (seat, lost) in lost.into_iter().enumerate() {
        if ctx.game.players[seat].emergency_marks.host_strength != lost {
            ctx.game.players[seat].emergency_marks.host_strength = lost;
        }
    }
}

#[cfg(test)]
mod tests;
