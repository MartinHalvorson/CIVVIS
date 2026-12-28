//! The deployment plots a fighter can actually use in the observed turn.

use super::StateUnit;
use crate::game::{Game, HostFighterDeployment};
use crate::hex::offset_to_axial;
use crate::Pos;

/// Firaxis reports the deployed flag at its patrol station. CIVVIS keeps
/// the fighter at its base and records the station separately. Only use a
/// district assignment for a spent fighter on a board with reliable moves.
/// A fighter that can still act needs the host's actual attack origin.
pub(super) fn positions(game: &Game, unit: &StateUnit, trust_moves: bool) -> (Pos, Option<Pos>) {
    let flag = offset_to_axial(unit.x, unit.y);
    let Some(index) = unit.patrol_base else {
        return (flag, None);
    };
    let (width, height) = (game.map.width, game.map.height);
    if !trust_moves
        || unit.moves != 0.0
        || unit.activity.as_deref() != Some("intercept")
        || unit.class.as_deref() != Some("PROMOTION_CLASS_AIR_FIGHTER")
        || unit.patrol_plots.is_some()
        || !(0..width).contains(&unit.x)
        || !(0..height).contains(&unit.y)
        || index < 0
        || index / width >= height
    {
        return (flag, None);
    }
    let home = offset_to_axial(index % width, index / width);
    if home != flag && game.air_capacity_at(0, home) > 0 {
        (home, Some(flag))
    } else {
        (flag, None)
    }
}

/// The UI returns plot indices on this exact board. Reject a partial or
/// malformed reading rather than silently shrinking the menu.
pub(super) fn observe(
    game: &Game,
    uid: u32,
    unit: &StateUnit,
) -> Option<Box<HostFighterDeployment>> {
    let indices = unit.patrol_plots.as_ref()?;
    let pilot = game.units.get(&uid)?;
    let (width, height) = (game.map.width, game.map.height);
    let size = width.checked_mul(height)?;
    if pilot.owner != 0
        || width <= 0
        || height <= 0
        || !(0..width).contains(&unit.x)
        || !(0..height).contains(&unit.y)
        || indices.len() > size as usize
        || indices.iter().any(|&x| !(0..size).contains(&x))
    {
        return None;
    }
    let mut plots: Vec<_> = indices
        .iter()
        .map(|&i| offset_to_axial(i % width, i / width))
        .collect();
    plots.sort_unstable();
    plots.dedup();
    Some(Box::new(HostFighterDeployment {
        turn: game.turn,
        origin: offset_to_axial(unit.x, unit.y),
        kind: pilot.kind,
        plots,
    }))
}

#[cfg(test)]
mod tests;
