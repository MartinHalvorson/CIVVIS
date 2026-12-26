//! The generals and admirals of the host's board, ours and every one in sight.
//!
//! They are left out of the board's units (`is_great_person`), and what they
//! do for the soldiers beside them is read from here
//! (`game/great_commanders.rs`).

use super::{HostStepCtx, StateUnit};
use crate::game::{GreatCommander, Leads};
use std::sync::Arc;

/// Whom this unit helps. A Great General helps by the era of the person, whom
/// the control mod names since 2026-12-23: from an older log a rival's helps
/// nobody here, and only a Comandante General is known by its kind.
fn leads(game: &crate::game::Game, unit: &StateUnit) -> Option<Leads> {
    let leads = match unit.kind.as_str() {
        "UNIT_COMANDANTE_GENERAL" => return Some(Leads::EveryLandUnit),
        "UNIT_GREAT_GENERAL" => Leads::Land,
        "UNIT_GREAT_ADMIRAL" => Leads::Sea,
        _ => return None,
    };
    let individual = unit.great_person.as_ref()?.individual.as_deref()?;
    let name = individual.strip_prefix("GREAT_PERSON_INDIVIDUAL_")?;
    let person = game
        .rules
        .great_people
        .get(name.to_ascii_lowercase().as_str())?;
    Some(leads(person.era))
}

pub(super) fn apply(ctx: &mut HostStepCtx<'_>) {
    let ours = ctx.state.units.iter().map(|unit| (0, unit));
    let theirs = ctx.state.rivals.iter().flat_map(|rival| {
        let owner = ctx.seat_of_host.get(&rival.player).copied();
        rival
            .units
            .iter()
            .filter_map(move |unit| owner.map(|owner| (owner, unit)))
    });
    let commanders = ours
        .chain(theirs)
        .filter_map(|(owner, unit)| {
            Some(GreatCommander {
                owner,
                pos: crate::hex::offset_to_axial(unit.x, unit.y),
                leads: leads(ctx.game, unit)?,
                unit: None,
                person: None,
            })
        })
        .collect();
    ctx.game.great_commanders = Arc::new(commanders);
}

#[cfg(test)]
mod tests;
