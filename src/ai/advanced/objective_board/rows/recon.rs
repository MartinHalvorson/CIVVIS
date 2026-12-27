//! Recon: the sectors near home that no scout has seen or holds.

use super::*;

/// The nearest unexplored sectors, at most [`RECON_ROWS_MAX`].
pub(super) fn sector_rows(survey: &Survey) -> Vec<Objective> {
    let g = survey.g;
    if survey.cities.is_empty() {
        return Vec::new();
    }
    let scouts: Vec<Pos> = g
        .player_unit_ids(survey.pid)
        .into_iter()
        .filter(|uid| BasicAi::unit_doctrine(g, *uid) == UnitDoctrine::Recon)
        .map(|uid| g.units[&uid].pos)
        .collect();
    let columns = (g.map.width + SECTOR() - 1) / SECTOR();
    let mut sectors: Vec<(i32, u32, Pos)> = Vec::new();
    for row in 0..(g.map.height + SECTOR() - 1) / SECTOR() {
        for column in 0..columns {
            let centre = crate::hex::offset_to_axial(
                (column * SECTOR() + SECTOR() / 2).min(g.map.width - 1),
                (row * SECTOR() + SECTOR() / 2).min(g.map.height - 1),
            );
            let home = survey
                .cities
                .iter()
                .map(|(_, pos)| g.wdist(*pos, centre))
                .min()
                .unwrap_or(i32::MAX);
            let held = || {
                scouts
                    .iter()
                    .any(|pos| g.wdist(*pos, centre) <= RECON_HOLD_RADIUS())
            };
            if home <= RECON_REACH() && !held() && worth_a_look(survey, column, row) {
                sectors.push((home, (row * columns + column) as u32, centre));
            }
        }
    }
    sectors.sort_unstable();
    let scout_cost = g.rules.units.get("scout").map_or(30.0, |spec| spec.cost);
    sectors
        .into_iter()
        .take(RECON_ROWS_MAX())
        .map(|(_, index, centre)| Objective {
            requirement: ForceNeed {
                bodies: 1,
                ..ForceNeed::default()
            },
            ..Objective::new(
                ObjectiveKind::Recon,
                ObjectiveKey::Recon(index),
                centre,
                scout_cost,
                format!("sector {index}"),
            )
        })
        .collect()
}

/// Whether a third of the sector is land and most of it is unexplored.
fn worth_a_look(survey: &Survey, column: i32, row: i32) -> bool {
    let g = survey.g;
    let explored = &g.players[survey.pid].explored;
    let (mut tiles, mut land, mut seen) = (0usize, 0usize, 0usize);
    for r in row * SECTOR()..((row + 1) * SECTOR()).min(g.map.height) {
        for c in column * SECTOR()..((column + 1) * SECTOR()).min(g.map.width) {
            let pos = crate::hex::offset_to_axial(c, r);
            let Some(tile) = g.map.get(pos) else {
                continue;
            };
            tiles += 1;
            land += usize::from(!g.rules.is_water(tile));
            seen += usize::from(explored.contains(&pos));
        }
    }
    tiles > 0 && land * 3 >= tiles && (seen as f64) < SECTOR_EXPLORED_SHARE() * tiles as f64
}
