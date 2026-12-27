//! `frontier-fortresses-garrison-and-upgrade-defenders` (opt-in): hardens
//! frontier cities before and during midgame sieges through two live-bridged
//! Civ VI mechanics:
//!
//! 1. **Priority defensive upgrades (`UpgradeUnit`):** when a non-allied
//!    bordering major within 12 hexes fields >= 1.15x our military power (or
//!    during any major war), upgrades obsolete land melee/ranged/anti-cavalry
//!    defenders (strictly solvent on upkeep, preserving air Aluminum/Uranium,
//!    keeping a small peacetime floor of 120 Gold). Because Civ VI derives
//!    every City Center's defense strength from your strongest melee unit and
//!    ranged strike from your strongest ranged unit, upgrading obsolete
//!    defenders lifts the defense of the entire frontier on the same turn.
//! 2. **Frontier City Center garrisons (`MoveTo`):** when threatened by an
//!    unfriendly neighbor at 1.25x+ power within 12 hexes (or at major war),
//!    moves at most 1 idle healthy ranged/melee soldier within 3 hexes into an
//!    ungarrisoned frontier City Center (if safely reachable), giving the city
//!    double-strike firepower and +10 garrison strength before siege begins.
//!
//! Off by default (`AdvancedAi::legacy()` and frozen rival chairs stay
//! bit-identical). Grep the journal for
//! `frontier-fortresses-garrison-and-upgrade-defenders:`.

use super::battle_planner::DangerField;
use super::*;

const FRONTIER_THREAT_RADIUS: i32 = 12;
const FRONTIER_UPGRADE_POWER_RATIO: f64 = 1.15;
const FRONTIER_GARRISON_POWER_RATIO: f64 = 1.25;
const FRONTIER_PEACE_GOLD_FLOOR: f64 = 120.0;
const FRONTIER_GARRISON_PULL_RADIUS: i32 = 3;

impl AdvancedAi {
    fn frontier_border_threat_ratio(&self, g: &Game, pid: usize) -> Option<f64> {
        if g.at_war_with_a_major(pid) {
            return Some(2.0);
        }
        let ours: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        if ours.is_empty() {
            return None;
        }
        let our_power = g.military_power(pid).max(1.0);
        g.players
            .iter()
            .filter(|other| {
                other.id != pid
                    && other.alive
                    && other.is_major()
                    && g.has_met(pid, other.id)
                    && !self.deterrence_spares_a_friend(g, pid, other.id)
                    && !self.four_faces_spares(g, pid, other.id)
            })
            .filter(|other| {
                g.player_city_ids(other.id).into_iter().any(|their_cid| {
                    let pos = g.cities[&their_cid].pos;
                    ours.iter()
                        .any(|our_pos| g.wdist(*our_pos, pos) <= FRONTIER_THREAT_RADIUS)
                })
            })
            .map(|other| g.military_power(other.id) / our_power)
            .max_by(|a, b| a.total_cmp(b))
    }

    /// Upgrade obsolete land defenders ahead of discretionary peacetime spending
    /// when a threatening neighbor sits on the frontier (or during major war).
    /// Exact no-op when off or frozen.
    pub(super) fn frontier_fortress_upgrade_defenders(
        &self,
        g: &mut Game,
        pid: usize,
        _plan: &StrategicPlan,
    ) -> u32 {
        if !self.frontier_fortresses_garrison_and_upgrade_defenders || !self.plays_planning_rules()
        {
            return 0;
        }
        let Some(ratio) = self.frontier_border_threat_ratio(g, pid) else {
            return 0;
        };
        if ratio < FRONTIER_UPGRADE_POWER_RATIO {
            return 0;
        }
        let at_war = g.at_war_with_a_major(pid);
        let floor = if at_war {
            0.0
        } else {
            FRONTIER_PEACE_GOLD_FLOOR
        };
        let mut upgraded = 0u32;
        for _ in 0..3 {
            let bank = g.players[pid].gold;
            let gpt = g.players[pid].gold_per_turn;
            let best = g
                .player_unit_ids(pid)
                .into_iter()
                .filter_map(|uid| {
                    let unit = g.units.get(&uid)?;
                    let spec = g.rules.units.get(unit.kind)?;
                    if spec.class != "military"
                        || spec.siege
                        || spec.domain.as_deref().is_some_and(|d| d != "land")
                    {
                        return None;
                    }
                    let (target, gold_cost, _) = g.unit_gold_upgrade_offer(pid, uid)?;
                    if bank + f64::EPSILON < floor + gold_cost {
                        return None;
                    }
                    let target_spec = g.rules.units.get(target)?;
                    if matches!(
                        target_spec.requires_resource.as_deref(),
                        Some("aluminum" | "uranium")
                    ) {
                        return None;
                    }
                    let extra_upkeep = (target_spec.maintenance - spec.maintenance).max(0.0);
                    if !at_war && gpt < extra_upkeep + 1.0 {
                        return None;
                    }
                    let gain = g.strength_an_upgrade_lends(unit, target);
                    if gain <= 0.0 {
                        return None;
                    }
                    let is_ranged = u8::from(target_spec.has_ranged_attack());
                    let roi = (gain * 100.0 / gold_cost.max(1.0)).round() as i64;
                    Some((
                        is_ranged,
                        (gain * 10.0).round() as i64,
                        roi,
                        std::cmp::Reverse(uid),
                        uid,
                        target,
                        gold_cost,
                    ))
                })
                .max_by(|a, b| {
                    a.0.cmp(&b.0)
                        .then_with(|| a.1.cmp(&b.1))
                        .then_with(|| a.2.cmp(&b.2))
                        .then_with(|| a.3.cmp(&b.3))
                });
            let Some((_, _, _, _, uid, target, gold_cost)) = best else {
                break;
            };
            if g.apply(pid, &Action::UpgradeUnit { unit: uid }).is_ok() {
                upgraded += 1;
                think!(self.journal(), Military, Decision,
                    "Upgraded frontier defender to {}", crate::reasoning::plain(target.as_str());
                    "frontier-fortresses-garrison-and-upgrade-defenders: paid {:.0} Gold \
                     (border threat ratio {:.2}x)",
                    gold_cost, ratio);
            } else {
                break;
            }
        }
        upgraded
    }

    /// Move at most one idle healthy ranged/melee soldier within 3 hexes into
    /// an ungarrisoned frontier City Center when facing a >= 1.25x neighbor or
    /// major war. Exact no-op when off or frozen.
    pub(super) fn garrison_frontier_fortresses(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        field: &mut DangerField,
    ) -> bool {
        if !self.frontier_fortresses_garrison_and_upgrade_defenders || !self.plays_planning_rules()
        {
            return false;
        }
        let Some(ratio) = self.frontier_border_threat_ratio(g, pid) else {
            return false;
        };
        if ratio < FRONTIER_GARRISON_POWER_RATIO {
            return false;
        }
        let rival_cities: Vec<Pos> = g
            .players
            .iter()
            .filter(|other| {
                other.id != pid
                    && other.alive
                    && other.is_major()
                    && g.has_met(pid, other.id)
                    && (g.is_at_war(pid, other.id)
                        || !self.deterrence_spares_a_friend(g, pid, other.id))
            })
            .flat_map(|other| {
                g.player_city_ids(other.id)
                    .into_iter()
                    .map(|cid| g.cities[&cid].pos)
            })
            .collect();
        if rival_cities.is_empty() {
            return false;
        }

        // Find ungarrisoned frontier cities nearest a hostile/unfriendly major.
        let mut frontier_cities: Vec<(u8, i32, u32, Pos)> = g
            .player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| {
                let cpos = g.cities[&cid].pos;
                let has_garrison = g.unit_ids_at(cpos).iter().any(|uid| {
                    g.units.get(uid).is_some_and(|u| {
                        u.owner == pid
                            && g.rules
                                .units
                                .get(u.kind)
                                .is_some_and(|spec| spec.class == "military")
                    })
                });
                if has_garrison {
                    return None;
                }
                let dist = rival_cities.iter().map(|rpos| g.wdist(cpos, *rpos)).min()?;
                if dist > FRONTIER_THREAT_RADIUS {
                    return None;
                }
                let threatened_rank = u8::from(plan.threatened_city != Some(cid));
                Some((threatened_rank, dist, cid, cpos))
            })
            .collect();
        frontier_cities.sort_by_shared(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.cmp(&b.2))
        });

        for (_, _, cid, cpos) in frontier_cities {
            let best_unit = g
                .units
                .iter()
                .filter_map(|(&uid, u)| {
                    if u.owner != pid
                        || u.hp < 60
                        || u.moves_left <= 0.0
                        || self.battle_planner_ordered.contains(&uid)
                        || g.is_embarked(u)
                        || self.active_siege_member(g, pid, uid)
                    {
                        return None;
                    }
                    let spec = g.rules.units.get(u.kind)?;
                    if spec.class != "military"
                        || spec.siege
                        || spec.domain.as_deref().is_some_and(|d| d != "land")
                    {
                        return None;
                    }
                    // Leave other cities' existing garrisons and settler escorts intact.
                    if g.city_at(u.pos).is_some_and(|other_cid| {
                        g.cities.get(&other_cid).is_some_and(|c| c.owner == pid)
                    }) {
                        return None;
                    }
                    let guarding_settler = g.unit_ids_at(u.pos).iter().any(|other| {
                        *other != uid
                            && g.units
                                .get(other)
                                .is_some_and(|ou| ou.owner == pid && ou.kind == "settler")
                    });
                    if guarding_settler {
                        return None;
                    }
                    let d = g.wdist(u.pos, cpos);
                    if d == 0 || d > FRONTIER_GARRISON_PULL_RADIUS {
                        return None;
                    }
                    let is_ranged = u8::from(spec.has_ranged_attack());
                    let can_enter = u8::from(g.reachable(uid).contains(&cpos));
                    Some((
                        can_enter,
                        is_ranged,
                        std::cmp::Reverse(d),
                        std::cmp::Reverse(uid),
                        uid,
                    ))
                })
                .max_by(|a, b| {
                    a.0.cmp(&b.0)
                        .then_with(|| a.1.cmp(&b.1))
                        .then_with(|| a.2.cmp(&b.2))
                        .then_with(|| a.3.cmp(&b.3))
                });
            let Some((_, _, _, _, uid)) = best_unit else {
                continue;
            };
            let cur_dist = g.wdist(g.units[&uid].pos, cpos);
            let hp = f64::from(g.units[&uid].hp);
            let step = if g.reachable(uid).contains(&cpos) {
                Some(cpos)
            } else {
                g.reachable(uid)
                    .into_iter()
                    .filter(|pos| {
                        g.wdist(*pos, cpos) < cur_dist && field.upper_danger(*pos, uid) < hp - 25.0
                    })
                    .min_by(|a, b| {
                        g.wdist(*a, cpos)
                            .cmp(&g.wdist(*b, cpos))
                            .then_with(|| a.cmp(b))
                    })
            };
            let Some(to) = step else {
                continue;
            };
            if g.apply(pid, &Action::MoveTo { unit: uid, to }).is_ok() {
                self.battle_planner_ordered.insert(uid);
                let cname = &g.cities[&cid].name;
                think!(self.journal(), Military, Decision,
                    "Garrisoning frontier fortress {cname}";
                    "frontier-fortresses-garrison-and-upgrade-defenders: moving unit {uid} to {:?} \
                     (border threat ratio {:.2}x)",
                    to, ratio; to);
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests;
