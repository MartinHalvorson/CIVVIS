//! Destroy and ClearCamp: hostile forces in the field, and their nests.

use super::super::super::camps_close_the_age::{
    CAMP_AGE_BODIES, CAMP_AGE_MARGIN, CAMP_AGE_PREMIUM, CAMP_AGE_SHOOTERS,
};
use super::super::super::raiders_holding_a_settler::{
    holds_a_settler, settler_hostage_value, SETTLER_HOLD_RADIUS,
};
use super::*;
#[allow(unused_imports)]
use crate::chipcheck::{ChipCmp as _, PlatMath as _};

impl AdvancedAi {
    /// Destroy: hostile forces in the field not covered by a Defend, and
    /// not the defenders of a city under Siege — the campaign bill already
    /// counts those.
    pub(super) fn destroy_rows(
        &self,
        survey: &Survey,
        rows: &[Objective],
        stood_down: &[Pos],
    ) -> Vec<Objective> {
        let &Survey { g, pid, .. } = survey;
        // `raiders-holding-a-settler-are-hunted`: our Settlers in the field;
        // empty with the gene off. See `advanced/raiders_holding_a_settler.rs`.
        let field_settlers = self.settlers_in_the_field(g, pid);
        let mut destroy = Vec::new();
        for force in self.hostile_forces(survey, &field_settlers) {
            let tiles: Vec<Pos> = force.iter().map(|uid| g.units[uid].pos).collect();
            let Some(at) = medoid(g, &tiles) else {
                continue;
            };
            let hostage = settler_hostage_value(g, &force, &field_settlers);
            // `taken-settler-is-retaken`: the civilians taken from us that a
            // body of the force stands on. Zero with the gene off. See
            // `advanced/taken_settler_is_retaken.rs`.
            let taken = self.taken_civilian_value_in(g, pid, &force);
            // A Defend force holds its city; it does not walk out to free a
            // Settler, so a nearby Defend row does not cover these raiders.
            let holds_ours = hostage > 0.0 || taken > 0.0;
            let near = |pos: Pos| g.wdist(pos, at) <= THREAT_RELIEF_RADIUS;
            let covered = stood_down.iter().any(|pos| near(*pos))
                || rows.iter().any(|row| match row.kind {
                    ObjectiveKind::Siege => near(row.at),
                    ObjectiveKind::Defend => !holds_ours && near(row.at),
                    _ => false,
                });
            if covered {
                continue;
            }
            if hostage > 0.0 {
                think!(self.journal(), Military, Detail,
                    "Raiders holding a settler are hunted";
                    "raiders-holding-a-settler-are-hunted: {} hostile(s) within {} tiles of a Settler \
                     of ours in the field; the Destroy row carries the Settler's {:.0}",
                    force.len(), SETTLER_HOLD_RADIUS, hostage; at);
            }
            if taken > 0.0 {
                think!(self.journal(), Military, Detail,
                    "The captor of our civilian is hunted";
                    "taken-settler-is-retaken: {} hostile(s) stand on a civilian taken from us; \
                     the Destroy row carries its {:.0}",
                    force.len(), taken; at);
            }
            destroy.push(destroy_row(survey, &force, at, hostage, taken));
        }
        destroy
    }

    /// Visible hostile military units clustered into forces: single linkage
    /// at [`FORCE_LINK`]. Barbarians count within [`THREAT_RELIEF_RADIUS`]
    /// of one of our cities; on an arena everything hostile counts.
    fn hostile_forces(&self, survey: &Survey, field_settlers: &[Pos]) -> Vec<Vec<u32>> {
        let &Survey {
            g, pid, visible, ..
        } = survey;
        let arena = g.is_arena();
        let hostiles = g
            .units
            .values()
            .filter(|unit| unit.owner != pid && g.is_at_war(pid, unit.owner))
            .filter(|unit| {
                let spec = &g.rules.units[unit.kind];
                spec.class == "military" && spec.domain.as_deref() != Some("air")
            })
            .filter(|unit| self.observed(g, pid, visible, unit))
            .filter(|unit| {
                if arena || Some(unit.owner) != g.barb_pid {
                    return true;
                }
                !BasicAi::is_barbarian_scout(g, unit.id)
                    && (survey.near_a_city(unit.pos, THREAT_RELIEF_RADIUS)
                        // `raiders-holding-a-settler-are-hunted`: a raider
                        // beside a Settler of ours in the field counts
                        // wherever our cities are. Empty with the gene off.
                        || holds_a_settler(g, unit.pos, field_settlers)
                        // `taken-settler-is-retaken`: a barbarian standing on
                        // a civilian it took from us counts wherever it
                        // stands. False with the gene off.
                        || self.holds_a_taken_civilian(g, pid, unit.pos))
            })
            .map(|unit| unit.id)
            .collect();
        linked_forces(g, hostiles)
    }

    /// ClearCamp: the barbarian camps near our cities, early in the game.
    pub(super) fn camp_rows(&mut self, survey: &Survey) -> Vec<Objective> {
        let g = survey.g;
        if g.turn >= g.standard_duration(CAMP_TURN_LIMIT) {
            return Vec::new();
        }
        // `camps-close-the-age-3`: a seat a camp or two short of a Normal
        // Age raises every ClearCamp row, asks two bodies and a shooter of
        // each at a wider margin, and dates them to the era's end. A near
        // camp is raised and armed so in any era, while its guard is small.
        // See `advanced/camps_close_the_age.rs`.
        let age_short = self.camp_age_short(g, survey.pid).is_some();
        let deadline = age_short.then(|| self.camp_age_deadline(g)).flatten();
        let mut rows = Vec::new();
        for camp in g.barb_camps.keys().copied() {
            // `camp-stall-goes-home`: a party that stood beside this camp
            // three turns without a blow has gone home for ten. `false`
            // with the gene off. See `advanced/camp_stall_goes_home.rs`.
            if !survey.near_a_city(camp, CAMP_RADIUS) || self.camp_stall_closes_the_row(g, camp) {
                continue;
            }
            let near = survey.near_a_city(camp, CAMP_NEAR_RADIUS);
            let pressed = age_short || (self.camps_close_the_age_3 && near);
            let (guard_strength, guard_cost) = camp_guard(g, camp).unwrap_or(if near {
                (CAMP_UNSEEN_GUARD_STRENGTH, 0.0)
            } else {
                (0.0, 0.0)
            });
            let bodies = if near { CAMP_NEAR_BODIES } else { 0 };
            let (premium, margin, ranged, bodies) = if pressed {
                (
                    CAMP_AGE_PREMIUM,
                    CAMP_AGE_MARGIN,
                    CAMP_AGE_SHOOTERS,
                    bodies.max(CAMP_AGE_BODIES),
                )
            } else {
                (0.0, 1.0, 0, bodies)
            };
            rows.push(Objective {
                requirement: ForceNeed {
                    strength: guard_strength * CAMP_MARGIN * margin,
                    melee: 1,
                    ranged,
                    siege: 0,
                    bodies,
                },
                deadline,
                ..Objective::new(
                    ObjectiveKind::ClearCamp,
                    ObjectiveKey::Camp(camp),
                    camp,
                    CAMP_VALUE + guard_cost + premium,
                    format!("camp at {camp:?}"),
                )
            });
        }
        rows
    }
}

/// The Destroy row of one hostile force, worth its units and the civilians
/// it holds.
fn destroy_row(survey: &Survey, force: &[u32], at: Pos, hostage: f64, taken: f64) -> Objective {
    let g = survey.g;
    let strength: f64 = force.iter().map(|uid| defending_strength(g, *uid)).sum();
    let value = force.iter().map(|uid| unit_value(g, *uid)).sum::<f64>() + hostage + taken;
    let naval = force.iter().any(|uid| BasicAi::waterborne(g, *uid));
    let land = force.iter().any(|uid| !BasicAi::waterborne(g, *uid));
    // A body in the field falls due when the nearest unit of ours can
    // reach it: the nearer body ranks first at equal value, as the
    // central position asks, and a farther one outranks it only by
    // being worth proportionally more.
    let reach = survey
        .pool
        .iter()
        .map(|uid| UnitFacts::of(g, *uid).travel_turns(g, at, 1))
        .min()
        .unwrap_or(1)
        .max(1);
    let kind = crate::reasoning::plain(&g.units[&force[0]].kind);
    Objective {
        requirement: ForceNeed {
            strength: strength * DESTROY_MARGIN,
            melee: 1,
            ..ForceNeed::default()
        },
        deadline: Some(reach),
        land: land || !naval,
        sea: naval,
        ..Objective::new(
            ObjectiveKind::Destroy,
            ObjectiveKey::Destroy(force[0]),
            at,
            value.max(1.0),
            format!("{} of {kind}", force.len()),
        )
    }
}

/// The units in groups, each within [`FORCE_LINK`] of another of its group,
/// the lowest id first.
fn linked_forces(g: &Game, mut remaining: BTreeSet<u32>) -> Vec<Vec<u32>> {
    let mut forces: Vec<Vec<u32>> = Vec::new();
    while let Some(seed) = remaining.pop_first() {
        let mut force = vec![seed];
        let mut frontier = vec![seed];
        while let Some(from) = frontier.pop() {
            let near: Vec<u32> = remaining
                .iter()
                .copied()
                .filter(|other| g.wdist(g.units[&from].pos, g.units[other].pos) <= FORCE_LINK)
                .collect();
            for other in near {
                remaining.remove(&other);
                force.push(other);
                frontier.push(other);
            }
        }
        force.sort_unstable();
        forces.push(force);
    }
    forces
}

/// The strongest barbarian soldier on the camp, the lower id among equals:
/// its strength and its cost.
fn camp_guard(g: &Game, camp: Pos) -> Option<(f64, f64)> {
    g.unit_ids_at(camp)
        .iter()
        .filter(|uid| {
            let unit = &g.units[uid];
            Some(unit.owner) == g.barb_pid && g.rules.units[unit.kind].class == "military"
        })
        .map(|uid| (defending_strength(g, *uid), *uid))
        .max_by(|a, b| a.0.chip_cmp(&b.0).then_with(|| b.1.cmp(&a.1)))
        .map(|(strength, uid)| (strength, g.rules.units[g.units[&uid].kind].cost))
}
