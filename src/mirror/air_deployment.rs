//! The deployment plots a fighter can actually use in the observed turn.

use super::StateUnit;
use crate::game::{Game, HostFighterDeployment};
use crate::hex::offset_to_axial;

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
