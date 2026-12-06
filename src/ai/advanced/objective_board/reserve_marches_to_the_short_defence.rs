//! `reserve-marches-to-the-short-defence`: a Defend row the allocation left
//! short takes the Reserve's land soldiers from beyond the relief radius.
//!
//! **Why (tourney fixer, five of forty Lv 7-8 T11 games, 2026-12-05).** A
//! Defend row takes only the units within [`THREAT_RELIEF_RADIUS`] (six) of
//! its city unless it is urgent, and the Relieve row behind it asks only
//! for the hostile strength minus *every* soldier of ours within six,
//! whatever force those soldiers serve. So a city can end the allocation
//! short with no Relieve row at all, while the Reserve's soldiers stand
//! seven to twelve tiles away and keep holding:
//! - `civvis-t11-20261205T211100Z` t173-t177: Defend Cairo had 4-8 units
//!   and read short; the land Reserve held 9-20 soldiers aimed at Cairo
//!   with 0-20% at the city, 13 of them five to seven tiles off around
//!   Damascus and Sana'a. Cairo (pop 12) was stormed at t178.
//! - `civvis-t11-20261205T192805Z` t109-t111: the Reserve held at Rome
//!   while Defend Cumae read short (need 194-260); Cumae (pop 10) fell at
//!   t113.
//!
//! **What this does.** After the ranked allocation, each land Defend row
//! still short, in rank order, takes Reserve soldiers (or soldiers no force
//! holds) within [`RESERVE_MARCH_REACH`] of its city, nearest first, until
//! its need is met or no soldier would add to it. Scouts and siege guns
//! stay where they are. On an arena the army is already one force, so the
//! pass does nothing. Off, nothing changes.

use super::*;

/// How far, in tiles, a short Defend row reaches into the Reserve: two
/// relief radii. Rome to Cumae in `civvis-t11-20261205T192805Z` is twelve.
pub(super) const RESERVE_MARCH_REACH: i32 = 2 * THREAT_RELIEF_RADIUS;

impl AdvancedAi {
    /// Moves Reserve land soldiers into every short land Defend row, and
    /// returns `(row label, soldiers moved)` for each row that took any.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn reserve_marches_to_the_short_defence(
        &self,
        g: &Game,
        rows: &[Objective],
        pool: &[u32],
        facts: &BTreeMap<u32, UnitFacts>,
        forces: &mut Vec<TaskForce>,
        assignment: &mut BTreeMap<u32, usize>,
        next_id: &mut u32,
    ) -> Vec<(String, usize)> {
        let mut moved = Vec::new();
        if !self.reserve_marches_to_the_short_defence || g.is_arena() {
            return moved;
        }
        for row in rows {
            if row.kind != ObjectiveKind::Defend || !row.land {
                continue;
            }
            let mut force_index = forces.iter().position(|force| {
                force.objective_key == row.key && force.domain == ForceDomain::Land
            });
            let mut have = ForceNeed::default();
            if let Some(index) = force_index {
                for uid in &forces[index].units {
                    if let Some(unit) = facts.get(uid) {
                        have.add(unit);
                    }
                }
            }
            let mut candidates: Vec<(i32, u32)> = pool
                .iter()
                .copied()
                .filter(|uid| {
                    let Some(unit) = facts.get(uid) else {
                        return false;
                    };
                    unit.domain == ForceDomain::Land
                        && !unit.recon
                        && !unit.siege
                        && unit.strength > 0.0
                        && assignment.get(uid).is_none_or(|index| {
                            forces[*index].objective_key == ObjectiveKey::Reserve
                        })
                })
                .map(|uid| (g.wdist(facts[&uid].pos, row.at), uid))
                .filter(|(distance, _)| *distance <= RESERVE_MARCH_REACH)
                .collect();
            candidates.sort_unstable();
            let mut count = 0;
            for (_, uid) in candidates {
                let unmet = row.requirement.unmet(&have);
                if unmet.is_zero() {
                    break;
                }
                let unit = &facts[&uid];
                if unit.contribution(&unmet) <= 0.0 {
                    continue;
                }
                if let Some(current) = assignment.remove(&uid) {
                    forces[current].units.retain(|other| *other != uid);
                }
                let index = match force_index {
                    Some(index) => index,
                    None => {
                        forces.push(TaskForce {
                            id: *next_id,
                            objective_key: row.key,
                            domain: ForceDomain::Land,
                            units: Vec::new(),
                            rally: row.at,
                            doctrine_state: ForcePosture::Muster,
                            aimed_at: row.at,
                            formed: g.turn,
                        });
                        *next_id += 1;
                        force_index = Some(forces.len() - 1);
                        forces.len() - 1
                    }
                };
                forces[index].units.push(uid);
                forces[index].aimed_at = row.at;
                assignment.insert(uid, index);
                have.add(unit);
                count += 1;
            }
            if count > 0 {
                moved.push((row.label.clone(), count));
            }
        }
        moved
    }
}
