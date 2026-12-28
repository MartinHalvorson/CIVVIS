//! What the host's running Emergencies take off their target's units, and the
//! Loyalty they give the city they are fought over.
//!
//! `state.emergencies` names each one's target and members. The members of a
//! Military, Nuclear or Betrayal Emergency have the better of every fight
//! between units with its target (`Game::emergency_strength_against_units`), and
//! the city a war Emergency is about gains 20 Loyalty a turn while it runs
//! (`EMERGENCY_PREVENT_FREE_CITY_BUFF`).

use super::HostStepCtx;
use crate::game::{emergency_is_a_war, emergency_strength_loss};
use std::collections::{BTreeMap, BTreeSet};

/// The engine's name of the host's `EmergencyAlliances` row.
fn kind(host: &str) -> &'static str {
    match host.trim() {
        "EMERGENCY_MILITARY" => "military",
        "EMERGENCY_CAPTURE_CITY_STATE" => "city_state",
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
    let mut held = vec![BTreeSet::new(); ctx.game.players.len()];
    for emergency in emergencies {
        let kind = kind(&emergency.kind);
        // At zero turns left it still runs.
        if kind.is_empty() || !emergency.begun || emergency.turns_left < 0 {
            continue;
        }
        let Some(target) = seat_of(emergency.target) else {
            continue;
        };
        if emergency_is_a_war(kind) {
            let named = emergency.target_city_name.as_deref().unwrap_or_default();
            held[target].extend(
                (ctx.game.cities.values())
                    .filter(|city| city.owner == target && !named.is_empty() && city.name == named)
                    .map(|city| city.pos),
            );
        }
        let amount = emergency_strength_loss(kind);
        if amount == 0 {
            continue;
        }
        for member in emergency.members.iter().filter_map(|host| seat_of(*host)) {
            *lost[target].entry(member).or_insert(0) += amount;
        }
    }
    for (seat, lost) in lost.into_iter().enumerate() {
        if ctx.game.players[seat].emergency_marks.host_strength != lost {
            ctx.game.players[seat].emergency_marks.host_strength = lost;
        }
    }
    for (seat, held) in held.into_iter().enumerate() {
        if ctx.game.players[seat].emergency_marks.host_cities != held {
            ctx.game.players[seat].emergency_marks.host_cities = held;
        }
    }
}

#[cfg(test)]
mod tests;
