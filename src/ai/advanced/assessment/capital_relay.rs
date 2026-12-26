//! Hand an advancing army its next capital after a successful capture.
//!
//! Rival ranking prizes low military power. It can keep choosing the empire
//! that just lost its capital for exactly the reason it lost it. In team
//! games every enemy is already at war. Look for a route the army can use
//! before it clears a dozen towns from an opponent it has already beaten.

use super::*;

/// An estimate in full-movement turns. The router counts steps, so rough
/// ground, combat and congestion can all lengthen the actual march.
const MARCH: u32 = 6;
const SCOUT_ROUTES: usize = 4;

impl AdvancedAi {
    /// Only redirect an existing war. The ordinary strategy still decides
    /// whether to fight, and which victory clocks must be answered.
    pub(super) fn next_capital_after_capture(
        &self,
        g: &Game,
        pid: usize,
        field: &Field,
        rival: usize,
        objective: Option<u32>,
    ) -> Option<(usize, u32)> {
        if !self.domination_capital_focus
            || field.active_victory_target != Some(VictoryTarget::Domination)
            || !g.effective_victory_conditions().domination
            || self.forced_target_player.is_some()
            || !field.wartime_majors.contains(&rival)
            || field.wartime_majors.len() < 2
            || !g.cities.values().any(|c| {
                c.is_capital
                    && c.original_owner == rival
                    && (c.owner == pid || g.same_team(pid, c.owner))
            })
        {
            return None;
        }
        // Finish the breach before turning away. A lost home city, an
        // endangered capital, or a rival about to win takes precedence.
        if objective
            .and_then(|id| g.cities.get(&id))
            .is_some_and(|c| c.is_capital || (c.wall_hp == 0 && c.hp <= CITY_MAX_HP / 4))
            || Self::our_cities_falling(g, pid)
            || self.urgent_victory_threat(g, rival)
            || self.diplomatic_contender_to_eliminate(g, pid) == Some(rival)
        {
            return None;
        }
        let mut best = None;
        let soldiers = self.campaign_field_army(g, pid);
        let bombers: Vec<_> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                let u = &g.units[uid];
                u.hp >= 50 && Self::air_surge_is_bomber(g, u.kind)
            })
            .collect();
        for city in g.cities.values().filter(|c| {
            c.is_capital
                && c.owner == c.original_owner
                && field.wartime_majors.contains(&c.owner)
                && !g.shares_the_win(pid, c.owner)
                && g.players[pid].explored.contains(&c.pos)
        }) {
            if self.capture_stood_down_holds(g, city.id)
                || Self::should_defer_city_capture(g, pid, city.id)
                || !self.campaign_target_legal(g, pid, city.owner)
            {
                continue;
            }
            let Some(march) = self.capture_body_turns(g, &soldiers, city.pos) else {
                continue;
            };
            let covers = |uid: u32| {
                let base = g.units[&uid].pos;
                g.wdist(base, city.pos) <= g.unit_attack_range(uid)
                    && self.air_base_rebase_allowed(g, pid, uid, base)
            };
            let in_range = bombers.iter().filter(|&&uid| covers(uid)).count();
            // A forward city center often holds only one aircraft. A
            // second Bomber on the other side of the world cannot use
            // the first one's slot. Require a real, safe rebase order.
            let ready = if city.wall_hp <= 0 || in_range >= 2 {
                march
            } else if in_range == 1
                && bombers.iter().any(|&uid| {
                    !covers(uid)
                        && g.legal_doctrine_actions(pid, uid).iter().any(|order| {
                            matches!(order, Action::AirRebase { to, .. }
                        if g.wdist(*to, city.pos) <= g.unit_attack_range(uid)
                            && self.air_base_rebase_allowed(g, pid, uid, *to))
                        })
                })
            {
                march.max(1)
            } else {
                let Some(eta) = self.capital_route(g, &soldiers, city.pos, Some(city.id)) else {
                    continue;
                };
                march.max(eta)
            };
            let key = (ready, city.wall_hp, city.hp, city.owner, city.id);
            if best.is_none_or(|current| key < current) {
                best = Some(key);
            }
        }
        let (turns, _, _, owner, id) = best?;
        let duration = if turns == 1 { "turn" } else { "turns" };
        think!(self.journal(), Strategy, Strategy,
               "Turning the army toward {}", g.cities[&id].name;
               "we hold the original capital of {} and can reach the next in about {turns} {duration} at full movement", g.players[rival].civ;
               g.cities[&id].pos);
        Some((owner, id))
    }

    pub(in crate::ai::advanced) fn capture_body_turns(
        &self,
        g: &Game,
        soldiers: &[u32],
        target: Pos,
    ) -> Option<u32> {
        self.capital_route(g, soldiers, target, None)
    }

    /// Price the journey to the adjacent ring for a capturer or, for
    /// a particular walled city, to firing range for a siege weapon.
    fn capital_route(
        &self,
        g: &Game,
        soldiers: &[u32],
        target: Pos,
        walls: Option<u32>,
    ) -> Option<u32> {
        let mut candidates = Vec::new();
        for &uid in soldiers {
            let u = &g.units[&uid];
            let spec = &g.rules.units[u.kind];
            let range = match walls {
                Some(cid)
                    if spec.siege && Self::domination_breaker_fits(g, u.kind.as_str(), cid) =>
                {
                    g.unit_attack_range(uid)
                }
                None if spec.is_melee_capable() && spec.promotion_class != "recon" => 1,
                _ => continue,
            };
            let distance = g.wdist(u.pos, target);
            let estimate = ((distance - range).max(0) as f64 / spec.moves.max(1.0)).ceil() as u32;
            if estimate <= MARCH
                && u.hp >= 60
                && u.linked_to.is_none()
                && !self.defend_hold_member_v2(uid)
                && !self.guard_is_reserved_for_civilian(uid)
                && !self.guard_is_bound_to_any_settler(uid)
                && !self.builder_guard_reserved(uid)
                && self.occupation_garrison_target(g, u.owner, uid).is_none()
            {
                candidates.push((estimate, distance, uid, range));
            }
        }
        candidates.sort_unstable();
        candidates
            .into_iter()
            .take(SCOUT_ROUTES)
            .filter_map(|(_, _, uid, range)| {
                let route = g.route_distance(uid, target, range)?;
                let movement = g.rules.units[g.units[&uid].kind].moves.max(1.0);
                let turns = (route as f64 / movement).ceil() as u32;
                (turns <= MARCH).then_some(turns)
            })
            .min()
    }
}

#[cfg(test)]
mod tests;
