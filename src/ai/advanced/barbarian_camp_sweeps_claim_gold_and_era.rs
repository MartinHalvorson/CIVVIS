//! `barbarian-camp-sweeps-claim-gold-and-era` (opt-in): during early/mid
//! peacetime, idle healthy land soldiers near an explored Barbarian Camp
//! within 7 tiles of our cities advance and clear the camp rather than idling.
//!
//! Each cleared camp yields +50 Gold, +2..+3 Era Score (helping secure Normal
//! and Golden Ages), and prevents repeated Barbarian raids on Settlers and
//! Builders. `emptied-camp-is-taken` only steps onto camps that are already
//! empty; this rule coordinates healthy idle soldiers to clear occupied or
//! nearby camps cleanly using only explored/visible board information.
//!
//! Off by default (`AdvancedAi::legacy()` and frozen rival chairs stay
//! bit-identical). Grep the journal for
//! `barbarian-camp-sweeps-claim-gold-and-era:`.

use super::battle_planner::DangerField;
use super::*;

/// Maximum distance from one of our cities for a Barbarian Camp to be swept.
const BARB_SWEEP_HOME_RADIUS: i32 = 7;
/// Maximum distance from the camp for a healthy idle soldier to join the sweep.
const BARB_SWEEP_UNIT_RADIUS: i32 = 5;
/// Maximum camps advanced/attacked per turn.
const BARB_SWEEP_MAX_PER_TURN: u32 = 2;
/// Minimum HP required for a soldier to initiate a camp sweep.
const BARB_SWEEP_MIN_HP: i32 = 70;
/// Latest standard turn for peacetime camp sweeps.
const BARB_SWEEP_MAX_STANDARD_TURN: u32 = 110;

impl AdvancedAi {
    /// `barbarian-camp-sweeps-claim-gold-and-era`: coordinate healthy idle
    /// peacetime soldiers to attack or close on nearby explored Barbarian Camps.
    /// Exact no-op when the gene is off, on frozen rivals, or during major war.
    pub(super) fn sweep_nearby_barbarian_camps(
        &mut self,
        g: &mut Game,
        pid: usize,
        field: &mut DangerField,
    ) -> u32 {
        if !self.barbarian_camp_sweeps_claim_gold_and_era
            || !self.plays_planning_rules()
            || g.barb_camps.is_empty()
            || g.at_war_with_a_major(pid)
            || g.turn > g.standard_duration(BARB_SWEEP_MAX_STANDARD_TURN)
        {
            return 0;
        }
        let city_positions: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        if city_positions.is_empty() {
            return 0;
        }
        let visible = self.battlefront_visibility(g, pid);
        let mut targets: Vec<(i32, Pos)> = g
            .barb_camps
            .keys()
            .copied()
            .filter(|camp| g.players[pid].explored.contains(camp))
            .filter_map(|camp| {
                let home_dist = city_positions
                    .iter()
                    .map(|cpos| g.wdist(*cpos, camp))
                    .min()?;
                (home_dist <= BARB_SWEEP_HOME_RADIUS).then_some((home_dist, camp))
            })
            .collect();
        targets.sort_by_shared(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

        let mut sweeps = 0u32;
        for (_, camp) in targets {
            if sweeps >= BARB_SWEEP_MAX_PER_TURN {
                break;
            }
            if !g.barb_camps.contains_key(&camp) {
                continue;
            }
            let Some(uid) = self.barbarian_sweep_soldier(g, pid, camp) else {
                continue;
            };
            let defender_id = g
                .unit_ids_at(camp)
                .into_iter()
                .find(|other| g.units.get(other).is_some_and(|u| u.owner != pid));
            let sees_camp = g.sees(&visible, camp);
            let acted =
                self.engage_or_approach_camp(g, pid, field, sees_camp, uid, camp, defender_id);
            if acted {
                self.battle_planner_ordered.insert(uid);
                sweeps += 1;
            }
        }
        sweeps
    }

    fn barbarian_sweep_soldier(&self, g: &Game, pid: usize, camp: Pos) -> Option<u32> {
        let mut best: Option<(i32, std::cmp::Reverse<i32>, u32)> = None;
        for (uid, unit) in &g.units {
            if unit.owner != pid
                || unit.hp < BARB_SWEEP_MIN_HP
                || unit.moves_left <= 0.0
                || self.battle_planner_ordered.contains(uid)
                || g.is_embarked(unit)
            {
                continue;
            }
            let spec = &g.rules.units[unit.kind];
            if spec.class != "military" || spec.domain.as_deref().is_some_and(|d| d != "land") {
                continue;
            }
            if g.city_at(unit.pos)
                .is_some_and(|cid| g.cities.get(&cid).is_some_and(|c| c.owner == pid))
            {
                continue;
            }
            let guarding_settler = g.unit_ids_at(unit.pos).iter().any(|other| {
                *other != *uid
                    && g.units
                        .get(other)
                        .is_some_and(|u| u.owner == pid && u.kind == "settler")
            });
            if guarding_settler || self.active_siege_member(g, pid, *uid) {
                continue;
            }
            let dist = g.wdist(unit.pos, camp);
            if dist == 0 || dist > BARB_SWEEP_UNIT_RADIUS {
                continue;
            }
            let key = (dist, std::cmp::Reverse(unit.hp), *uid);
            if best.is_none_or(|cur| key < cur) {
                best = Some(key);
            }
        }
        best.map(|(_, _, uid)| uid)
    }

    #[allow(clippy::too_many_arguments)]
    fn engage_or_approach_camp(
        &self,
        g: &mut Game,
        pid: usize,
        field: &mut DangerField,
        sees_camp: bool,
        uid: u32,
        camp: Pos,
        defender_id: Option<u32>,
    ) -> bool {
        let Some(unit) = g.units.get(&uid).cloned() else {
            return false;
        };
        let spec = &g.rules.units[unit.kind];
        let dist = g.wdist(unit.pos, camp);
        if let Some(def_id) = defender_id {
            if sees_camp {
                if spec.range >= 1 && dist <= spec.range {
                    if g.apply(
                        pid,
                        &Action::Ranged {
                            unit: uid,
                            target: camp,
                        },
                    )
                    .is_ok()
                    {
                        think!(self.journal(), Military, Decision,
                            "{} bombards the Barbarian Camp at {:?}", unit.kind, camp;
                            "barbarian-camp-sweeps-claim-gold-and-era: weakening camp defender \
                             for +50 Gold and Era Score";
                            camp);
                        return true;
                    }
                } else if dist == 1 {
                    let favorable = g.units.get(&def_id).is_some_and(|def| {
                        g.rules.units[unit.kind].strength + 2.0 >= g.rules.units[def.kind].strength
                    });
                    let safe_after = field.upper_danger(unit.pos, uid) < f64::from(unit.hp) - 25.0;
                    if favorable
                        && safe_after
                        && g.apply(
                            pid,
                            &Action::Attack {
                                unit: uid,
                                target: camp,
                            },
                        )
                        .is_ok()
                    {
                        think!(self.journal(), Military, Decision,
                            "{} assaults the Barbarian Camp at {:?}", unit.kind, camp;
                            "barbarian-camp-sweeps-claim-gold-and-era: favorable melee assault \
                             on nearby camp for Gold and Era Score";
                            camp);
                        return true;
                    }
                }
            }
        }

        // Otherwise take the safest reachable step strictly closer to the camp.
        let reachable = g.reachable(uid);
        let best_step = reachable
            .into_iter()
            .filter(|pos| {
                let d = g.wdist(*pos, camp);
                if d >= dist {
                    return false;
                }
                if *pos == camp && defender_id.is_some() {
                    return false;
                }
                let margin = if *pos == camp { 15.0 } else { 35.0 };
                field.upper_danger(*pos, uid) < f64::from(unit.hp) - margin
            })
            .min_by(|a, b| {
                g.wdist(*a, camp)
                    .cmp(&g.wdist(*b, camp))
                    .then_with(|| {
                        field
                            .upper_danger(*a, uid)
                            .total_cmp(&field.upper_danger(*b, uid))
                    })
                    .then_with(|| a.cmp(b))
            });
        let Some(step) = best_step else {
            return false;
        };
        if g.apply(
            pid,
            &Action::MoveTo {
                unit: uid,
                to: step,
            },
        )
        .is_ok()
        {
            think!(self.journal(), Military, Decision,
                "{} advances toward the Barbarian Camp at {:?}", unit.kind, camp;
                "barbarian-camp-sweeps-claim-gold-and-era: closing to {:?} to clear nearby camp",
                step;
                camp);
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests;
