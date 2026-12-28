//! Keep a nearly ready native capital sortie when a relief unit cannot match the armor.

use super::*;

const ARMOR_SCREEN_TILES: i32 = 6;
const MAX_SORTIE_TURNS: f64 = 5.0;
const MIN_ARMORED_STRENGTH: f64 = 75.0;

impl AdvancedAi {
    /// Qaraqorum had a paid Bomber in a working Aerodrome behind full walls.
    /// Every preemptive siege pass put a Musketman, Cuirassier or Line
    /// Infantry back in front of it while the Tanks worked through the
    /// approaches. Leave the established land response in charge elsewhere.
    pub(super) fn capital_sortie_holds_the_queue(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        head: &Item,
        replacement: &Item,
    ) -> bool {
        let Item::Unit { unit: bomber } = head else {
            return false;
        };
        // Walls, repairs and other non-unit orders still take precedence.
        if !matches!(replacement, Item::Unit { .. } | Item::Formation { .. }) {
            return false;
        }
        let v = &g.victory_conditions;
        let general = self.plays_planning_rules();
        let center = &g.cities[&cid];
        if pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || if general {
                !g.at_war_with_a_major(pid)
            } else {
                g.game_speed != crate::setup::GameSpeed::Online
                    || !v.domination
                    || !v.score
                    || v.science
                    || v.culture
                    || v.religious
                    || v.diplomatic
                    || crate::mirror::modeled_major_player_count(g) != 2
                    || !g.is_at_war(pid, 1)
            }
            || center.owner != pid
            || center.original_owner != pid
            || !center.is_capital
            || center.hp != CITY_MAX_HP
            || center.wall_hp <= 0
            || g.observed_city_max_wall_hp.get(&cid) != Some(&center.wall_hp)
            || !Self::air_surge_is_bomber(g, *bomber)
            || g.item_invested_production(cid, head) <= 0.0
            || !Self::production_commitment_is_legal(g, pid, cid, head)
        {
            return false;
        }
        let max_turns = if general {
            MAX_SORTIE_TURNS.max(g.game_speed.scale(MAX_SORTIE_TURNS))
        } else {
            MAX_SORTIE_TURNS
        };
        let Some(turns) = g
            .host_production_turns(cid, head)
            .filter(|turns| *turns > 0.0 && *turns <= max_turns)
        else {
            return false;
        };
        let airframe = &g.rules.units[bomber];
        let Some(home) = center.districts.iter().find_map(|(district, pos)| {
            (g.district_family(*district) == crate::name!("aerodrome")
                && g.air_capacity_at(pid, *pos) > 0
                && (g
                    .unit_ids_at(*pos)
                    .iter()
                    .filter(|id| g.rules.units[g.units[id].kind].domain.as_deref() == Some("air"))
                    .count() as i32)
                    < g.air_capacity_at(pid, *pos))
            .then_some(*pos)
        }) else {
            return false;
        };
        let mut armor_count = 0;
        let mut adjacent_armor = 0;
        let mut armor_strength = 0.0_f64;
        for enemy in g.units.values().filter(|unit| {
            let hostile = if general {
                unit.owner != pid && g.is_at_war(pid, unit.owner)
            } else {
                unit.owner == 1
            };
            hostile
                && unit.hp >= 40
                && g.host_observed.contains(&unit.pos)
                && !g.is_embarked(unit)
                && g.wdist_capped(center.pos, unit.pos, ARMOR_SCREEN_TILES) <= ARMOR_SCREEN_TILES
        }) {
            let spec = &g.rules.units[enemy.kind];
            // A gun already in range can change the siege clock before the
            // host reports damage. Do not borrow its emergency queue.
            if spec.siege && g.wdist(center.pos, enemy.pos) <= spec.range {
                return false;
            }
            if spec.promotion_class != "heavy_cavalry"
                || spec.strength < MIN_ARMORED_STRENGTH
                || g.wdist(home, enemy.pos) > airframe.range
            {
                continue;
            }
            adjacent_armor += usize::from(g.wdist(center.pos, enemy.pos) <= 1);
            armor_count += 1;
            armor_strength = armor_strength.max(spec.strength);
        }
        // One tank at the wall does not make an outclassed infantry build a
        // better response. A closing ring or a gun in range ends the hold.
        if armor_count < 2
            || adjacent_armor >= 2
            || airframe.bombard_strength - 17.0 < armor_strength
            || g.units.values().any(|unit| {
                unit.owner == pid
                    && unit.hp >= 50
                    && Self::air_surge_is_bomber(g, unit.kind)
                    && g.wdist(center.pos, unit.pos) <= g.rules.units[unit.kind].range
            })
        {
            return false;
        }
        let credibly_stops_armor = |item: &Item| {
            let (unit, formation) = match item {
                Item::Unit { unit } => (unit, 0),
                Item::Formation { unit, formation } => (unit, *formation),
                _ => return false,
            };
            let spec = &g.rules.units[unit];
            let formation_bonus = match formation {
                1 => 10.0,
                2.. => 17.0,
                _ => 0.0,
            };
            let anti_cavalry_bonus = if spec.promotion_class == "anti_cavalry" {
                10.0
            } else {
                0.0
            };
            spec.class == "military"
                && !spec.siege
                && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                && spec.strength.max(spec.ranged_attack_strength())
                    + formation_bonus
                    + anti_cavalry_bonus
                    >= armor_strength
        };
        // Do not supersede a suitable defender the emergency path already
        // selected. Check for a faster legal counter too, in case the generic
        // garrison chooser prefers an older unit's shorter displayed queue.
        !credibly_stops_armor(replacement)
            && !g.producible_items(pid, cid).iter().any(|item| {
                credibly_stops_armor(item)
                    && g.host_production_turns(cid, item)
                        .is_some_and(|eta| eta > 0.0 && eta <= turns)
            })
    }
}

#[cfg(test)]
mod tests;
