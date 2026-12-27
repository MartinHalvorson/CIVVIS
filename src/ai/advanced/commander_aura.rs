//! Keep Great Generals, Great Admirals, and Comandante Generals leading active
//! armies for their +5 Combat Strength and +1 Movement aura before retiring
//! (`plays_planning_rules`).
//!
//! `BasicAi::commander_step` walks every recruited Great General, Great
//! Admiral, and Comandante General straight to a retirement tile and deletes
//! him immediately. On Deity and general maps, +5 CS and +1 Movement across
//! every same-era/next-era unit within 2 tiles reverses Deity's +4 combat
//! bonus and lets Siege units (Catapults, Trebuchets, Bombards, Artillery)
//! move into range and fire on the same turn.
//!
//! Under `plays_planning_rules()`, a commander stays on the field covering the
//! highest-value cluster of era-compatible combat units (preferring frontline
//! units, Corps/Armies, Siege units, and guarded tiles, while spreading
//! non-stacking Great Generals across fronts) until fewer than two eligible
//! units remain (or until an economic Great Admiral stands at peace with no
//! Conquest plan), at which point he retires cleanly via `commander_step`.

use super::*;
use crate::game::Leads;

const AURA_RADIUS: i32 = 2;
const CANDIDATES_ROUTED: usize = 8;

impl AdvancedAi {
    fn commander_leads_unit(g: &Game, leads: Leads, unit: &crate::game::Unit) -> bool {
        if unit.kind == "giant_death_robot" {
            return false;
        }
        let spec = &g.rules.units[unit.kind];
        if spec.class != "military" || spec.promotion_class == "recon" {
            return false;
        }
        let domain = spec.domain.as_deref();
        let era_matches = |era: usize| {
            let unit_era = g.unit_era(unit.kind.as_str());
            unit_era == era || unit_era == era + 1
        };
        match leads {
            Leads::Land(era) => domain.is_none() && era_matches(era),
            Leads::Sea(era) => domain == Some("sea") && era_matches(era),
            Leads::EveryLandUnit => domain.is_none(),
        }
    }

    fn commander_same_stack(a: Leads, b: Leads) -> bool {
        matches!(
            (a, b),
            (Leads::Land(_), Leads::Land(_))
                | (Leads::Sea(_), Leads::Sea(_))
                | (Leads::EveryLandUnit, Leads::EveryLandUnit)
        )
    }

    fn commander_can_stand_on(g: &Game, pid: usize, leads: Leads, pos: Pos) -> bool {
        let Some(tile) = g.map.get(pos) else {
            return false;
        };
        if !g.rules.is_passable(tile) {
            return false;
        }
        let friendly_city = g
            .city_at(pos)
            .is_some_and(|cid| g.cities[&cid].owner == pid);
        let hostile_city = g
            .city_at(pos)
            .is_some_and(|cid| g.cities[&cid].owner != pid);
        if hostile_city {
            return false;
        }
        let has_hostile_unit = g
            .unit_ids_at(pos)
            .into_iter()
            .any(|other| g.units.get(&other).is_some_and(|u| u.owner != pid));
        if has_hostile_unit {
            return false;
        }
        match leads {
            Leads::Sea(_) => g.rules.is_water(tile) || friendly_city,
            Leads::Land(_) | Leads::EveryLandUnit => !g.rules.is_water(tile) || friendly_city,
        }
    }

    /// Position a Great General, Great Admiral, or Comandante General with the
    /// active army while its +5 CS / +1 Movement aura buffs multiple eligible
    /// units; otherwise fall back to `BasicAi::commander_step` to retire.
    pub(super) fn advanced_commander_step(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.plays_planning_rules() || self.base.minor || self.base.barb {
            return self.base.commander_step(g, pid, uid);
        }
        let Some(unit) = g.units.get(&uid).cloned() else {
            return false;
        };
        let leads = g
            .great_commanders
            .iter()
            .find(|c| c.owner == pid && c.unit == Some(uid))
            .map(|c| c.leads)
            .or_else(|| (unit.kind == "comandante_general").then_some(Leads::EveryLandUnit));
        let Some(leads) = leads else {
            return self.base.commander_step(g, pid, uid);
        };

        let eligible: Vec<(u32, Pos, u8, bool)> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter_map(|other_id| {
                let other = g.units.get(&other_id)?;
                if other.hp <= 0 || !Self::commander_leads_unit(g, leads, other) {
                    return None;
                }
                let is_siege = g.rules.units[other.kind].promotion_class == "siege";
                Some((other_id, other.pos, other.formation, is_siege))
            })
            .collect();

        let active_campaign = g.at_war_with_a_major(pid)
            || plan.strategy == GrandStrategy::Conquest
            || plan.threatened_city.is_some();
        let should_lead = match leads {
            Leads::Sea(_) => active_campaign && eligible.len() >= 2,
            Leads::Land(_) => (active_campaign && eligible.len() >= 2) || eligible.len() >= 3,
            Leads::EveryLandUnit => eligible.len() >= 2,
        };
        if !should_lead {
            return self.base.commander_step(g, pid, uid);
        }

        let visible = g.player_vision_frame(pid);
        let hostile_positions: Vec<Pos> = g
            .units
            .values()
            .filter(|other| {
                other.owner != pid
                    && other.hp > 0
                    && g.is_at_war(pid, other.owner)
                    && g.rules.units[other.kind].class == "military"
                    && g.sees(&visible, other.pos)
                    && g.unit_visible_to(other.id, pid)
            })
            .map(|other| other.pos)
            .collect();

        let focus = plan
            .threatened_city
            .and_then(|cid| g.cities.get(&cid).map(|city| city.pos))
            .or_else(|| {
                plan.target_city
                    .and_then(|cid| g.cities.get(&cid).map(|city| city.pos))
            })
            .or_else(|| {
                hostile_positions.iter().copied().min_by_key(|&hpos| {
                    eligible
                        .iter()
                        .map(|(_, upos, _, _)| g.wdist(*upos, hpos))
                        .min()
                        .unwrap_or(i32::MAX)
                })
            });

        let sibling_positions: Vec<Pos> = g
            .great_commanders
            .iter()
            .filter(|c| {
                c.owner == pid && c.unit != Some(uid) && Self::commander_same_stack(leads, c.leads)
            })
            .map(|c| c.pos)
            .collect();

        let from = unit.pos;
        let mut candidates = BTreeSet::new();
        candidates.insert(from);
        for &(_, upos, _, _) in &eligible {
            if Self::commander_can_stand_on(g, pid, leads, upos) {
                candidates.insert(upos);
            }
            for nbr in g.nbrs(upos) {
                if Self::commander_can_stand_on(g, pid, leads, nbr) {
                    candidates.insert(nbr);
                }
            }
        }

        let mut scored: Vec<(f64, Pos)> = candidates
            .into_iter()
            .map(|pos| {
                let mut aura_value = 0.0;
                for &(_, upos, formation, is_siege) in &eligible {
                    if g.wdist(pos, upos) > AURA_RADIUS {
                        continue;
                    }
                    let mut weight = 100.0 + f64::from(formation) * 40.0;
                    if is_siege {
                        weight += 65.0;
                    }
                    if focus.is_some_and(|fpos| g.wdist(upos, fpos) <= 6) {
                        weight += 55.0;
                    }
                    if sibling_positions
                        .iter()
                        .any(|&spos| g.wdist(spos, upos) <= AURA_RADIUS)
                    {
                        weight *= 0.25;
                    }
                    aura_value += weight;
                }
                let guarded = g
                    .city_at(pos)
                    .is_some_and(|cid| g.cities[&cid].owner == pid)
                    || g.unit_ids_at(pos).into_iter().any(|other_id| {
                        g.units.get(&other_id).is_some_and(|other| {
                            other.owner == pid && g.rules.units[other.kind].class == "military"
                        })
                    });
                let exposed = !guarded
                    && hostile_positions
                        .iter()
                        .any(|&hpos| g.wdist(pos, hpos) <= 2);
                let guard_bonus = if guarded {
                    45.0
                } else if exposed {
                    -400.0
                } else {
                    0.0
                };
                let travel_penalty = 8.0 * f64::from(g.wdist(from, pos));
                (aura_value + guard_bonus - travel_penalty, pos)
            })
            .collect();

        scored.sort_by_shared(|left, right| {
            right
                .0
                .total_cmp(&left.0)
                .then_with(|| left.1.cmp(&right.1))
        });

        let target = scored
            .into_iter()
            .take(CANDIDATES_ROUTED)
            .map(|(_, pos)| pos)
            .find(|&pos| pos == from || g.route_step(uid, pos, 0).is_some());

        match target {
            Some(pos) if pos == from => self.base.fortify_or_stop(g, pid, uid),
            Some(pos) => self.base.step_toward(g, pid, uid, pos),
            None => self.base.fortify_or_stop(g, pid, uid),
        }
    }
}
