//! A defender near a threatened city can replenish its reserve on the next turn.
use super::*;

impl AdvancedAi {
    /// After the ordinary pass, allow one defender to use the part of our
    /// reserve that the next turn's net income can replace. Do not count
    /// future income towards paying the bill itself.
    pub(super) fn upgrade_relief_force(&self, g: &mut Game, pid: usize, floor: f64) {
        let cash = g.players[pid].gold;
        let net = g.players[pid].gold_per_turn;
        if pid != crate::game::MIRRORED_SEAT
            || g.host_unit_facts.is_empty()
            || !cash.is_finite()
            || cash < floor
            || !net.is_finite()
            || net <= 0.0
            || !g.at_war_with_a_major(pid)
        {
            return;
        }
        let Some(upkeep) = g
            .host_maintenance
            .get(&pid)
            .and_then(|bill| bill.units)
            .filter(|n| n.is_finite() && *n >= 0.0)
        else {
            return;
        };
        let reserve = gold_and_cards::upgrade_floor_from(floor, upkeep);
        let edge = self.edge_upgrade_gold_held(g, pid);
        let bow = self.native_capital_crossbow_reserve(g, pid);
        let minimum = (reserve - net).max(edge).max(0.0);
        if minimum >= floor {
            return;
        }
        // Share eligibility and gain-per-Gold ranking. A positive payment
        // closes this pass even if several candidates were in range.
        let taken = BasicAi::modernize_army_with_filter(
            g,
            pid,
            minimum,
            0.0,
            |board, uid, target, resources| {
                if board.players[pid].gold != cash || resources != 0.0 {
                    return false;
                }
                let Some(quote) = board
                    .host_unit_facts
                    .get(&uid)
                    .and_then(|facts| facts.upgrade.as_ref())
                else {
                    return false;
                };
                let Some(gold) = quote.cost.filter(|n| n.is_finite() && *n > 0.0) else {
                    return false;
                };
                let left = cash - gold;
                let u = &board.units[&uid];
                let from = &board.rules.units[u.kind];
                let to = &board.rules.units[target];
                let extra = Self::upgrade_upkeep_delta(board, uid, target).max(0.0);
                quote.to == Some(target)
                    && quote.blocked.is_none()
                    // The host can name Iron or Horses even for a free
                    // carry-over within the same resource line.
                    && quote.resources.as_ref().is_some_and(|bill| {
                        bill.cost == 0.0 && (bill.resource.is_none()
                            || (bill.resource == to.requires_resource
                                && to.requires_resource == from.requires_resource))
                    })
                    && left >= minimum
                    && left < floor
                    && left + net - extra
                        >= gold_and_cards::upgrade_floor_from(floor, upkeep + extra)
                    && from.class == "military"
                    && from.promotion_class != "recon"
                    && from.domain.as_deref().is_none_or(|d| d == "land")
                    && (to.resource_maintenance == 0.0
                        || (to.requires_resource == from.requires_resource
                            && to.resource_maintenance <= from.resource_maintenance))
                    && to.strength.max(to.ranged_attack_strength())
                        >= from.strength.max(from.ranged_attack_strength()) + 10.0
                    && u.hp >= 60
                    && !board.is_embarked(u)
                    && board.available_promotions(uid).is_empty()
                    && self.native_capital_crossbow_allows_upgrade(
                        board, pid, uid, target, bow, minimum,
                    )
                    && self.air_resource_upgrade_preserves_wing(board, pid, uid, target, resources)
                    && Self::relief_near_attack(board, pid, u.pos)
                    && board.legal_unit_combat_actions(pid, uid).is_empty()
                    && !Self::relief_can_strike_after_moving(board, pid, uid)
                    // Leave a payable levy to the wartime diplomacy pass.
                    && !board.players.iter().any(|other| {
                        other.is_city_state()
                            && board.levy_cost(pid, other.id).is_some_and(|price| {
                                price > 0.0 && price <= cash - floor
                            })
                    })
            },
        );
        if taken > 0 {
            think!(self.journal(), Military, Decision,
                   "A defender upgrades against the next turn's surplus";
                   "{:.0} Gold spent, {:.0} left, {net:.0} net income before extra upkeep, {reserve:.0} reserve",
                   cash - g.players[pid].gold, g.players[pid].gold);
        }
    }

    /// A direct attack list misses the Field Cannon three road steps from
    /// its firing position. Use the same movement left as the battle planner.
    fn relief_can_strike_after_moving(g: &Game, pid: usize, uid: u32) -> bool {
        let unit = &g.units[&uid];
        let kind = &g.rules.units[unit.kind];
        if unit.attacks_left == 0 || (kind.sets_up() && !g.siege_may_attack_after_moving(unit)) {
            return false;
        }
        let ranged = kind.ranged_attack_strength() > 0.0;
        let range = if ranged { g.unit_attack_range(uid) } else { 1 };
        g.approach_arrivals(uid).into_iter().any(|(stand, left)| {
            left > 0.0
                && g.map.get(stand).is_some_and(|tile| !g.rules.is_water(tile))
                && g.wdisk(stand, range).into_iter().any(|at| {
                    g.host_observed.contains(&at)
                        && !g.strike_blocked(uid, at)
                        && g.unit_ids_at(at).iter().any(|id| {
                            let other = &g.units[id];
                            let enemy = &g.rules.units[other.kind];
                            enemy.class == "military"
                                && enemy.domain.as_deref() != Some("air")
                                && g.is_at_war(pid, other.owner)
                                && g.unit_detected_by(other, pid)
                        })
                        && (!ranged || g.unit_has_line_of_sight_from(uid, stand, at))
                })
        })
    }

    fn relief_near_attack(g: &Game, pid: usize, here: crate::Pos) -> bool {
        // Keep the unit's options open when already in contact, including
        // a civilian capture that is not listed among ordinary strikes.
        if g.nbrs(here).into_iter().any(|pos| {
            g.host_observed.contains(&pos)
                && g.unit_ids_at(pos)
                    .iter()
                    .filter_map(|id| g.units.get(id))
                    .any(|enemy| g.is_at_war(pid, enemy.owner))
        }) {
            return false;
        }
        g.player_city_ids(pid).into_iter().any(|cid| {
            let center = g.cities[&cid].pos;
            if g.wdist_capped(center, here, 2) > 2 {
                return false;
            }
            let mut contacts = 0;
            let mut close = false;
            for pos in g.wdisk(center, 4) {
                if !g.host_observed.contains(&pos) {
                    continue;
                }
                for enemy in g.unit_ids_at(pos).iter().filter_map(|id| g.units.get(id)) {
                    let spec = &g.rules.units[enemy.kind];
                    if g.players[enemy.owner].is_major()
                        && g.is_at_war(pid, enemy.owner)
                        && spec.class == "military"
                        && spec.promotion_class != "recon"
                        && !g.is_embarked(enemy)
                        && enemy.hp >= 35
                    {
                        contacts += 1;
                        close |= g.wdist_capped(center, pos, 3) <= 3;
                    }
                }
            }
            contacts >= 2 && close
        })
    }
}

#[cfg(test)]
mod tests;
