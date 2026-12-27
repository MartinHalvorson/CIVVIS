//! `besieged-frontier-buys-emergency-garrison-defender` (opt-in): during major
//! war, buys the strongest affordable land ranged (preferred) or melee
//! garrison defender directly with Gold inside an ungarrisoned besieged city
//! (capital OR non-capital frontier town) whose HP or walls are taking damage
//! or which faces multiple visible hostile land troops within 4 hexes.
//!
//! `capital-walls-before-the-surprise` only buys defenders in the original
//! capital, and `fresh-war-holds-the-home` only buys one ranged unit once per
//! 10-turn declaration window. Buying an instant garrison inside a besieged
//! frontier city lifts its defense strength immediately and adds an extra
//! defensive ranged shot every turn.
//!
//! Off by default (`AdvancedAi::legacy()` and frozen rival chairs stay
//! bit-identical). Grep the journal for
//! `besieged-frontier-buys-emergency-garrison-defender:`.

use super::*;
use crate::shared_sort::SharedSort;

const BESIEGED_ENEMY_RADIUS: i32 = 4;

impl AdvancedAi {
    fn city_has_military_garrison(g: &Game, pid: usize, cid: u32) -> bool {
        let pos = g.cities[&cid].pos;
        g.unit_ids_at(pos).iter().any(|uid| {
            g.units.get(uid).is_some_and(|u| {
                u.owner == pid
                    && g.rules
                        .units
                        .get(u.kind)
                        .is_some_and(|spec| spec.class == "military")
            })
        })
    }

    fn visible_hostiles_near_city(g: &Game, pid: usize, cid: u32, visible: &TileBits) -> usize {
        let cpos = g.cities[&cid].pos;
        g.units
            .values()
            .filter(|u| {
                u.owner != pid
                    && g.is_at_war(pid, u.owner)
                    && g.sees(visible, u.pos)
                    && g.unit_visible_to(u.id, pid)
                    && g.wdist(cpos, u.pos) <= BESIEGED_ENEMY_RADIUS
                    && g.rules.units.get(u.kind).is_some_and(|spec| {
                        spec.class == "military"
                            && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                    })
            })
            .count()
    }

    /// Buy at most one instant emergency garrison defender with Gold inside an
    /// ungarrisoned besieged city during major war. Exact no-op when off,
    /// frozen, or not at war with a major.
    pub(super) fn buy_emergency_frontier_garrison(&self, g: &mut Game, pid: usize) -> bool {
        if !self.besieged_frontier_buys_emergency_garrison_defender
            || !self.plays_planning_rules()
            || !g.at_war_with_a_major(pid)
        {
            return false;
        }
        let bank = g.players[pid].gold;
        if bank < 40.0 {
            return false;
        }
        let gpt = g.players[pid].gold_per_turn;
        let visible = g.player_vision_frame(pid);

        type SiegeCityKey = (u8, i32, i32, std::cmp::Reverse<usize>, u32);
        let mut cities: Vec<(SiegeCityKey, u32, bool)> = g
            .player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| {
                if Self::city_has_military_garrison(g, pid, cid) {
                    return None;
                }
                let city = &g.cities[&cid];
                let max_wall = g.city_max_wall_hp(city);
                let hp_hurt = city.hp < CITY_MAX_HP;
                let walls_hurt = max_wall > 0 && city.wall_hp < max_wall;
                let hostiles = Self::visible_hostiles_near_city(g, pid, cid, &visible);
                if !(hp_hurt || walls_hurt || hostiles >= 2) {
                    return None;
                }
                let critical = city.hp <= 150 || city.wall_hp <= 0;
                let cap_rank = u8::from(!city.is_capital);
                Some((
                    (
                        cap_rank,
                        city.hp,
                        city.wall_hp,
                        std::cmp::Reverse(hostiles),
                        cid,
                    ),
                    cid,
                    critical,
                ))
            })
            .collect();
        cities.sort_by_key_shared(|entry| entry.0);

        for (_, cid, critical) in cities {
            type DefenderKey = (u8, i64, std::cmp::Reverse<i64>, Name);
            let best_unit = g
                .rules
                .units
                .iter()
                .filter_map(|(&uname, spec)| {
                    if spec.class != "military"
                        || spec.siege
                        || spec.domain.as_deref().is_some_and(|d| d != "land")
                        || !(spec.has_ranged_attack() || spec.is_melee_capable())
                        || matches!(
                            spec.requires_resource.as_deref(),
                            Some("aluminum" | "uranium")
                        )
                    {
                        return None;
                    }
                    if !critical && gpt < spec.maintenance {
                        return None;
                    }
                    let price = g.unit_purchase_cost(pid, cid, uname.as_str(), "gold")?;
                    if bank + f64::EPSILON < price {
                        return None;
                    }
                    let item = Item::Unit { unit: uname };
                    if g.purchase_is_blocked(cid, &item) {
                        return None;
                    }
                    let is_ranged = u8::from(spec.has_ranged_attack());
                    let power = if spec.has_ranged_attack() {
                        spec.ranged_strength.max(spec.strength)
                    } else {
                        spec.strength
                    };
                    let key: DefenderKey = (
                        is_ranged,
                        (power * 10.0).round() as i64,
                        std::cmp::Reverse(price.round() as i64),
                        uname,
                    );
                    Some((key, uname, price))
                })
                .max_by(|a, b| a.0.cmp(&b.0));

            let Some((_, unit, price)) = best_unit else {
                continue;
            };
            let action = Action::Buy {
                city: cid,
                unit,
                formation: 0,
                currency: "gold".to_string(),
            };
            if g.apply(pid, &action).is_ok() {
                let cname = &g.cities[&cid].name;
                think!(self.journal(), Military, Decision,
                    "Emergency garrison buys {} in besieged {cname}", crate::reasoning::plain(unit.as_str());
                    "besieged-frontier-buys-emergency-garrison-defender: paid {price:.0} Gold \
                     (city hp {}, wall hp {})",
                    g.cities[&cid].hp, g.cities[&cid].wall_hp);
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests;
