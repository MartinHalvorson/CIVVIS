//! Unblock Corps/Fleets and Armies/Armadas on wide empires, compress tight
//! strategic-resource upkeep, keep the survivor in the better tactical tile,
//! and march nearby same-kind twins adjacent to merge (`plays_planning_rules`).
//!
//! Legacy `advanced_formations` set `reserve = (cities + 3).max(5)`, which
//! forced `max_combinations = 0` on a 12-city empire with 14 units or an
//! 18-city empire with 20 units — leaving late-game armies uncombined against
//! Deity Corps and Armies while paying double Gold and strategic upkeep. It
//! also never stepped twins at distance 2–3 together to combine, and picked
//! survivor position by arbitrary unit ID order (`min`).

use super::*;

const MAX_RENDEZVOUS_STEPS_PER_TURN: usize = 2;

impl AdvancedAi {
    fn planning_pair_relieves_strategic_upkeep(g: &Game, pid: usize, kind: Name) -> bool {
        let Some(res) = g.rules.units[kind].requires_resource else {
            return false;
        };
        g.strategic_stockpile(pid, res) <= 15.0
            || g.strategic_resource_rate(pid, res.as_str()) < 0.0
    }

    fn planning_formation_tier_unlocked(g: &Game, pid: usize, kind: Name, tier: u8) -> bool {
        let civics = &g.players[pid].civics;
        let domain = g.rules.units[kind].domain.as_deref();
        match (domain, tier) {
            (Some("air"), _) => false,
            (Some("sea"), 1) => {
                civics.contains(&crate::name!("nationalism"))
                    || (g.civ_effect(pid, crate::name!("naval_formation_civic_mercantilism")) > 0.0
                        && civics.contains(&crate::name!("mercantilism")))
            }
            (Some("sea"), 2) => {
                civics.contains(&crate::name!("mobilization"))
                    || (g.civ_effect(pid, crate::name!("naval_formation_civic_mercantilism")) > 0.0
                        && civics.contains(&crate::name!("mercantilism")))
            }
            (_, 1) => {
                civics.contains(&crate::name!("nationalism"))
                    || (g.civ_effect(pid, crate::name!("land_corps_civic_mercenaries")) > 0.0
                        && civics.contains(&crate::name!("mercenaries")))
            }
            (_, 2) => {
                civics.contains(&crate::name!("mobilization"))
                    || (g.civ_effect(pid, crate::name!("land_army_civic_nationalism")) > 0.0
                        && civics.contains(&crate::name!("nationalism")))
            }
            _ => false,
        }
    }

    fn planning_pair_could_combine(
        &self,
        g: &Game,
        pid: usize,
        a_id: u32,
        b_id: u32,
    ) -> Option<u8> {
        let (a, b) = (g.units.get(&a_id)?, g.units.get(&b_id)?);
        if a.owner != pid
            || b.owner != pid
            || a.id == b.id
            || a.kind != b.kind
            || a.levied_from.is_some()
            || b.levied_from.is_some()
            || a.linked_to.is_some()
            || b.linked_to.is_some()
            || a.moves_left <= 0.0
            || b.moves_left <= 0.0
            || self.combination_refused(a_id, b_id)
        {
            return None;
        }
        let spec = &g.rules.units[a.kind];
        if spec.class != "military"
            || spec.domain.as_deref() == Some("air")
            || !spec.can_formations
            || !spec.can_combine
        {
            return None;
        }
        match (a.formation, b.formation) {
            (0, 0) if Self::planning_formation_tier_unlocked(g, pid, a.kind, 1) => Some(1),
            (0, 1) | (1, 0) if Self::planning_formation_tier_unlocked(g, pid, a.kind, 2) => Some(2),
            _ => None,
        }
    }

    fn planning_formation_focus(&self, g: &Game, pid: usize) -> Option<Pos> {
        if self.victory_target.is_none() && self.plan.is_none() {
            return None;
        }
        if let Some(plan) = &self.plan {
            if let Some(pos) = plan
                .threatened_city
                .and_then(|cid| g.cities.get(&cid).map(|c| c.pos))
                .or_else(|| {
                    plan.target_city
                        .and_then(|cid| g.cities.get(&cid).map(|c| c.pos))
                })
            {
                return Some(pos);
            }
        }
        let visible = g.player_vision_frame(pid);
        let host_sees = |pos: Pos| g.host_observed.is_empty() || g.host_observed.contains(&pos);
        g.units
            .values()
            .filter(|u| {
                u.owner != pid
                    && u.hp > 0
                    && g.is_at_war(pid, u.owner)
                    && g.rules.units[u.kind].class == "military"
                    && g.sees(&visible, u.pos)
                    && host_sees(u.pos)
                    && g.unit_visible_to(u.id, pid)
            })
            .map(|u| u.pos)
            .min()
            .or_else(|| {
                g.cities
                    .values()
                    .filter(|c| {
                        c.owner != pid
                            && g.is_at_war(pid, c.owner)
                            && g.players[pid].explored.contains(&c.pos)
                            && host_sees(c.pos)
                    })
                    .map(|c| c.pos)
                    .min()
            })
    }

    /// Order `(survivor, consumed)` so the merged formation stays on the better
    /// tactical plot during an active war or threat (friendly city garrison
    /// first, then closer to the active front, then higher HP/promotions). At
    /// peace with no active front, keep deterministic `min(id)` order.
    fn planning_formation_order(
        &self,
        g: &Game,
        pid: usize,
        focus: Option<Pos>,
        first: u32,
        second: u32,
    ) -> (u32, u32) {
        let Some(front) = focus else {
            return (first.min(second), first.max(second));
        };
        let key = |uid: u32| {
            let u = &g.units[&uid];
            let in_friendly_city = g
                .city_at(u.pos)
                .is_some_and(|cid| g.cities[&cid].owner == pid);
            let front_proximity = -g.wdist(u.pos, front);
            (
                in_friendly_city,
                front_proximity,
                u.promotions.len(),
                u.hp,
                std::cmp::Reverse(uid),
            )
        };
        if key(second) > key(first) {
            (second, first)
        } else {
            (first, second)
        }
    }

    fn planning_holds_threatened_garrison(g: &Game, pid: usize, uid: u32) -> bool {
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        let Some(cid) = g.city_at(unit.pos).filter(|cid| g.cities[cid].owner == pid) else {
            return false;
        };
        let city = &g.cities[&cid];
        if city.hp < CITY_MAX_HP || city.wall_hp < g.city_max_wall_hp(city) {
            return true;
        }
        let visible = g.player_vision_frame(pid);
        g.units.values().any(|other| {
            other.owner != pid
                && other.hp > 0
                && g.is_at_war(pid, other.owner)
                && g.rules.units[other.kind].class == "military"
                && g.wdist(other.pos, city.pos) <= 3
                && g.sees(&visible, other.pos)
                && g.unit_visible_to(other.id, pid)
        })
    }

    pub(super) fn planning_combine_formations(&self, g: &mut Game, pid: usize, native_rules: bool) {
        let city_count = g.player_city_ids(pid).len();
        let ordinary_reserve = (city_count + 3).clamp(5, 7);
        let relief_reserve = 3usize;
        let military: Vec<u32> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| g.rules.units[g.units[uid].kind].class == "military")
            .collect();
        let mut live_military = military.len();
        if live_military <= relief_reserve {
            return;
        }

        let focus = self.planning_formation_focus(g, pid);
        let mut pairs = Vec::new();
        for (index, &unit) in military.iter().enumerate() {
            for &with in &military[index + 1..] {
                if self.combination_refused(unit, with) {
                    continue;
                }
                let Some(tier) = g.can_combine_units(pid, unit, with) else {
                    continue;
                };
                let a = &g.units[&unit];
                let b = &g.units[&with];
                let relief = Self::planning_pair_relieves_strategic_upkeep(g, pid, a.kind);
                let wounded_salvage = a.hp.min(b.hp) <= 60 && a.hp.max(b.hp) >= 75;
                let score = i64::from(tier == 2) * 100
                    + i64::from(relief) * 120
                    + i64::from(wounded_salvage) * 40
                    + a.xp.max(b.xp)
                    + a.hp.max(b.hp) as i64 / 10;
                pairs.push((
                    std::cmp::Reverse(score),
                    relief,
                    unit.min(with),
                    unit.max(with),
                ));
            }
        }
        pairs.sort_unstable();

        let capital_formation = if native_rules && !pairs.is_empty() {
            Self::native_capital_formation_anchor(g, pid)
        } else {
            None
        };
        let mut used = HashSet::new();
        for (_, relief, first, second) in pairs {
            let reserve = if relief {
                relief_reserve
            } else {
                ordinary_reserve
            };
            if live_military <= reserve || !used.insert(first) || !used.insert(second) {
                continue;
            }
            let (unit, with) = if capital_formation.is_some() {
                Self::native_capital_formation_order(g, capital_formation, first, second)
            } else {
                self.planning_formation_order(g, pid, focus, first, second)
            };
            if g.apply(pid, &Action::CombineUnits { unit, with }).is_ok() {
                live_military = live_military.saturating_sub(1);
            }
        }

        // Step nearby same-kind combinable twins (distance 2..=3) together so
        // Corps/Armies actually form on active fronts instead of waiting for
        // accidental adjacency. High-move units (Tanks, Cavalry, Ships) step
        // adjacent and merge on the exact same turn.
        let mut rendezvous_steps = 0usize;
        let remaining: Vec<u32> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                !used.contains(uid) && g.rules.units[g.units[uid].kind].class == "military"
            })
            .collect();
        let mut nearby = Vec::new();
        for (index, &first) in remaining.iter().enumerate() {
            for &second in &remaining[index + 1..] {
                let Some(tier) = self.planning_pair_could_combine(g, pid, first, second) else {
                    continue;
                };
                let dist = g.wdist(g.units[&first].pos, g.units[&second].pos);
                if !(2..=3).contains(&dist) {
                    continue;
                }
                let kind = g.units[&first].kind;
                let relief = Self::planning_pair_relieves_strategic_upkeep(g, pid, kind);
                let score = i64::from(tier == 2) * 100 + i64::from(relief) * 120
                    - i64::from(dist) * 25
                    + g.units[&first].xp.max(g.units[&second].xp);
                nearby.push((
                    std::cmp::Reverse(score),
                    relief,
                    first.min(second),
                    first.max(second),
                ));
            }
        }
        nearby.sort_unstable();

        for (_, relief, first, second) in nearby {
            if rendezvous_steps >= MAX_RENDEZVOUS_STEPS_PER_TURN {
                break;
            }
            let reserve = if relief {
                relief_reserve
            } else {
                ordinary_reserve
            };
            if live_military <= reserve
                || !g.units.contains_key(&first)
                || !g.units.contains_key(&second)
                || used.contains(&first)
                || used.contains(&second)
            {
                continue;
            }
            let (anchor, mover) = self.planning_formation_order(g, pid, focus, first, second);
            if Self::planning_holds_threatened_garrison(g, pid, mover) {
                continue;
            }
            let anchor_pos = g.units[&anchor].pos;
            let mover_pos = g.units[&mover].pos;
            let Some(step) = g.route_step(mover, anchor_pos, 0) else {
                continue;
            };
            if g.wdist(step, anchor_pos) >= g.wdist(mover_pos, anchor_pos) {
                continue;
            }
            let blocked_by_hostile = g
                .city_at(step)
                .is_some_and(|cid| g.cities[&cid].owner != pid)
                || g.unit_ids_at(step)
                    .iter()
                    .any(|other| g.units.get(other).is_some_and(|u| u.owner != pid));
            if blocked_by_hostile {
                continue;
            }
            if g.apply(
                pid,
                &Action::Move {
                    unit: mover,
                    to: step,
                },
            )
            .is_ok()
            {
                used.insert(anchor);
                used.insert(mover);
                rendezvous_steps += 1;
                if g.can_combine_units(pid, anchor, mover).is_some()
                    && g.apply(
                        pid,
                        &Action::CombineUnits {
                            unit: anchor,
                            with: mover,
                        },
                    )
                    .is_ok()
                {
                    live_military = live_military.saturating_sub(1);
                }
            }
        }
    }
}
