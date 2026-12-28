//! Spend one native garrison upgrade below the ordinary reserve only after a breach.

use super::*;

const OUTER_RING: i32 = 4;
const MIN_GARRISON_HP: i32 = 60;
const MIN_RANGED_GAIN: f64 = 10.0;

impl AdvancedAi {
    pub(super) fn upgrade_native_breach_garrison(
        &self,
        g: &mut Game,
        pid: usize,
        ordinary_floor: f64,
    ) -> bool {
        let general = self.plays_planning_rules();
        if pid != crate::game::MIRRORED_SEAT
            || g.host_unit_facts.is_empty()
            || (!general
                && (g.difficulty != "deity" || crate::mirror::modeled_major_player_count(g) != 6))
        {
            return false;
        }
        let Some(cid) = Self::capital_watch_city(g, pid) else {
            return false;
        };
        let city = &g.cities[&cid];
        let center = city.pos;
        let income = g.players[pid].gold_per_turn;
        if !(1..200).contains(&city.hp)
            || city.wall_hp != 0
            || !g
                .observed_city_max_wall_hp
                .get(&cid)
                .is_some_and(|hp| *hp > 0)
            || !income.is_finite()
            || income < 4.0
        {
            return false;
        }
        let Some(upkeep) = g
            .host_maintenance
            .get(&pid)
            .and_then(|bill| bill.units)
            .filter(|bill| bill.is_finite() && *bill >= 0.0)
        else {
            return false;
        };
        let reserve = upkeep.max(10.0);
        let Some((uid, to, gold)) = g.unit_ids_at(center).iter().find_map(|&uid| {
            let unit = &g.units[&uid];
            if unit.owner != pid || unit.hp < MIN_GARRISON_HP || g.is_embarked(unit) {
                return None;
            }
            let from = &g.rules.units[unit.kind];
            if !Self::breach_field_shooter(from) {
                return None;
            }
            let quote = g.host_unit_facts.get(&uid)?.upgrade.as_ref()?;
            let (to, gold, material) = g.unit_gold_upgrade_offer(pid, uid)?;
            let successor = &g.rules.units[to];
            let left = g.players[pid].gold - gold;
            (quote.to == Some(to)
                && quote.cost == Some(gold)
                && quote.blocked.is_none()
                && quote.resources.as_ref().is_some_and(|bill| {
                    bill.resource.is_none() && bill.cost == 0.0 && material == 0.0
                })
                && gold.is_finite()
                && gold > 0.0
                && left >= reserve
                && left < ordinary_floor
                && Self::breach_field_shooter(successor)
                && successor.ranged_strength >= from.ranged_strength + MIN_RANGED_GAIN
                && income > (successor.maintenance - from.maintenance).max(0.0))
            .then_some((uid, to, gold))
        }) else {
            return false;
        };
        // An observed column from one warring major, not a global power ratio.
        // Preserve a potentially lethal shot from the garrison this turn.
        let mut contacts: BTreeMap<usize, (u8, bool)> = BTreeMap::new();
        let range = g.unit_attack_range(uid);
        for pos in g.wdisk(center, OUTER_RING) {
            if !g.host_observed.contains(&pos) {
                continue;
            }
            let distance = g.wdist_capped(center, pos, OUTER_RING);
            for &enemy_id in g.unit_ids_at(pos) {
                let enemy = &g.units[&enemy_id];
                if enemy.owner == pid
                    || (!general && enemy.owner >= 6)
                    || !g.is_at_war(pid, enemy.owner)
                    || g.is_embarked(enemy)
                {
                    continue;
                }
                let spec = &g.rules.units[enemy.kind];
                if spec.class != "military"
                    || spec.promotion_class == "recon"
                    || spec
                        .domain
                        .as_deref()
                        .is_some_and(|domain| domain != "land")
                {
                    continue;
                }
                if (distance <= range && enemy.hp <= 35 && !g.strike_blocked(uid, pos))
                    || g.host_preview(uid, pos, true)
                        .is_some_and(|(_, _, _, damage)| damage >= enemy.hp)
                {
                    return false;
                }
                if enemy.hp >= 35 && spec.strength.max(spec.ranged_attack_strength()) >= 35.0 {
                    let (count, touching) = contacts.entry(enemy.owner).or_insert((0, false));
                    *count = count.saturating_add(1);
                    *touching |= distance <= 1;
                }
            }
        }
        if !contacts
            .into_values()
            .any(|(count, touching)| count >= 2 && touching)
            || g.apply(pid, &Action::UpgradeUnit { unit: uid }).is_err()
        {
            return false;
        }
        think!(self.journal(), Military, Decision,
               "The breached capital upgrades its garrison";
               "{} spends {gold:.0} Gold on {}; {:.0} remains against {upkeep:.0} observed unit upkeep",
               g.cities[&cid].name, plain(&to), g.players[pid].gold);
        true
    }

    fn breach_field_shooter(spec: &crate::rules::UnitSpec) -> bool {
        spec.class == "military"
            && !spec.siege
            && spec.domain.as_deref().is_none_or(|domain| domain == "land")
            && spec.promotion_class != "recon"
            && spec.ranged_strength > 0.0
            && spec.has_ranged_attack()
    }
}

#[cfg(test)]
mod tests;
