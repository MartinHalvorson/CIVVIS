//! Upgrade the first available Archer when slow native frontier walls cannot meet a visible attack.

use super::super::gold_and_cards::UPKEEP_RESERVE_TURNS;
use super::*;
use crate::game::MIRRORED_SEAT;
use crate::setup::{GameSpeed, MapScript};

impl AdvancedAi {
    /// Guayaquil faced a Swedish Warrior within two tiles before taking damage.
    /// It had seven host turns left on Walls and Bogotá's first Archer still
    /// needed a turn. A nearby Slinger could upgrade immediately for 30 of 35
    /// Gold, but the ordinary upgrade wanted to keep 30. Release just this
    /// upgrade while the treasury can carry the new defender.
    pub(super) fn upgrade_native_frontier_slinger(&self, g: &mut Game, pid: usize) -> bool {
        let v = &g.victory_conditions;
        if pid != MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.difficulty != "deity"
            || g.game_speed != GameSpeed::Online
            || g.map_script != MapScript::Pangaea
            || crate::mirror::modeled_major_player_count(g) != 3
            || g.turn > g.standard_duration(60)
            || !v.domination
            || !v.score
            || v.science
            || v.culture
            || v.religious
            || v.diplomatic
        {
            return false;
        }
        let archer = g.player_unit_replacement(pid, crate::name!("archer"));
        let (_, existing_ranged) = Self::city_lift_basis(g, pid);
        if g.rules.units[archer].ranged_strength - existing_ranged < CITY_LIFT_MIN {
            return false;
        }
        let player = &g.players[pid];
        let bill = g.unit_gold_maintenance(pid);
        if !player.gold.is_finite() || !player.gold_per_turn.is_finite() || !bill.is_finite() {
            return false;
        }
        let ours = g.military_power(pid).max(1.0);
        let stronger_enemies: BTreeSet<_> = g
            .players
            .iter()
            .filter(|r| {
                r.id != pid
                    && r.alive
                    && !r.is_minor
                    && !r.is_free_city
                    && !r.is_barbarian
                    && g.is_at_war(pid, r.id)
                    && g.military_power(r.id) >= 2.0 * ours
            })
            .map(|r| r.id)
            .collect();
        if stronger_enemies.is_empty() {
            return false;
        }
        let visible = g.player_vision_frame(pid);
        let hostile = g
            .units
            .values()
            .filter(|u| {
                let spec = &g.rules.units[u.kind];
                stronger_enemies.contains(&u.owner)
                    && !g.is_embarked(u)
                    && spec.class == "military"
                    && spec.promotion_class != "recon"
                    && spec.domain.as_deref().is_none_or(|domain| domain == "land")
                    && spec.is_melee_capable()
                    && g.sees(&visible, u.pos)
                    && g.unit_visible_to(u.id, pid)
            })
            .map(|u| u.pos)
            .collect::<Vec<_>>();
        if hostile.is_empty() {
            return false;
        }

        let walls = Item::Building {
            building: crate::name!("walls"),
        };
        let mut best = None;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if city.is_capital
                || g.city_max_wall_hp(city) > 0
                || city.queue.first() != Some(&walls)
                || !g
                    .host_production_turns(cid, &walls)
                    .is_some_and(|t| t.is_finite() && t > 3.0)
                || !hostile
                    .iter()
                    .any(|&at| g.wdist_capped(at, city.pos, 2) <= 2)
            {
                continue;
            }
            for uid in g.player_unit_ids(pid) {
                let unit = &g.units[&uid];
                if unit.kind != "slinger"
                    || unit.hp < 60
                    || unit.linked_to.is_some()
                    || g.is_embarked(unit)
                    || self.amphibious_locked(uid)
                    || self.guard_is_reserved_for_civilian(uid)
                {
                    continue;
                }
                let distance = g.wdist_capped(unit.pos, city.pos, 3);
                if distance > 3 {
                    continue;
                }
                let quoted = g.host_unit_facts.get(&uid).and_then(|f| f.upgrade.as_ref());
                if !quoted.is_some_and(|q| {
                    q.to == Some(archer)
                        && q.cost.is_some_and(|cost| cost.is_finite() && cost >= 0.0)
                        && q.resources
                            .as_ref()
                            .is_some_and(|r| r.resource.is_none() && r.cost == 0.0)
                        && q.blocked.is_none()
                }) {
                    continue;
                }
                let Some((target, gold, resources)) = g.unit_gold_upgrade_offer(pid, uid) else {
                    continue;
                };
                if target != archer || !gold.is_finite() || gold < 0.0 || resources != 0.0 {
                    continue;
                }
                let extra = Self::upgrade_upkeep_delta(g, uid, target);
                let reserve = UPKEEP_RESERVE_TURNS * (bill + extra).max(0.0);
                if !extra.is_finite()
                    || player.gold_per_turn <= extra.max(0.0)
                    || player.gold - gold < reserve
                {
                    continue;
                }
                let preference = (distance, std::cmp::Reverse(unit.hp), cid, uid);
                if best.is_none_or(|(key, _)| preference < key) {
                    best = Some((preference, gold));
                }
            }
        }
        let Some(((_, _, city, unit), gold)) = best else {
            return false;
        };
        if g.apply(pid, &Action::UpgradeUnit { unit }).is_err() {
            return false;
        }
        let name = &g.cities[&city].name;
        think!(self.journal(), Military, Decision,
            "An Archer covers {name} before its walls finish";
            "native frontier first Archer: a visible enemy land taker is within two tiles; the host-authorized Slinger upgrade costs {gold:.0} Gold and leaves upkeep covered");
        true
    }
}

#[cfg(test)]
mod tests;
