//! The final war's bombers: the walls that no soldier breaches fall to a wing
//! flown together at one city, and the same planes drop the bomb.

use super::*;

/// Bombers a seat flies at most.
const FINAL_WAR_WING: usize = 8;

/// Turns of metal the stock must hold for a Bomber the income does not feed.
const WING_STOCK_TURNS: f64 = 20.0;

/// Cities a wing's Aerodromes stand in at most.
const WING_FIELDS: usize = 2;

impl AdvancedAi {
    fn final_war_is_bomber(g: &Game, unit: Name) -> bool {
        let spec = &g.rules.units[unit];
        spec.domain.as_deref() == Some("air") && spec.promotion_class == "air_bomber"
    }

    /// Bombers this seat's metal feeds, up to [`FINAL_WAR_WING`].
    fn final_war_wing_goal(g: &Game, pid: usize) -> usize {
        if !g.players[pid]
            .techs
            .contains(&crate::name!("advanced_flight"))
        {
            return 0;
        }
        let metal = "aluminum";
        let rate = g.strategic_resource_rate(pid, metal).max(0.0);
        let stock = g.strategic_stockpile(pid, crate::name!("aluminum"));
        if lever(0) {
            // An unpaid Bomber loses the unpaid share of 20 Strength, and still
            // breaks walls: twice what the income feeds hits half as hard again.
            return ((2.0 * rate + stock / 5.0) as usize).min(12);
        }
        let fed = rate + stock / WING_STOCK_TURNS;
        (fed as usize).min(FINAL_WAR_WING)
    }

    /// The wing's next piece in this city, if it is short of one: an
    /// Aerodrome near the war, its Hangar, or a Bomber.
    pub(super) fn final_war_wing_item(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        offered: &[Item],
    ) -> Option<Item> {
        if !doctrine() {
            return None;
        }
        let goal = Self::final_war_wing_goal(g, pid);
        if goal < 2 {
            return None;
        }
        let aerodrome = crate::name!("aerodrome");
        let mut fields = 0;
        let mut planes = 0;
        let mut slots = 0;
        for own in g.player_city_ids(pid) {
            let city = &g.cities[&own];
            for (district, pos) in &city.districts {
                if g.district_family(*district) == aerodrome {
                    fields += 1;
                    slots += g.air_capacity_at(pid, *pos).max(0) as usize;
                }
            }
            match city.queue.first() {
                Some(Item::District { district, .. })
                    if g.district_family(*district) == aerodrome =>
                {
                    fields += 1;
                }
                Some(Item::Unit { unit }) if Self::final_war_is_bomber(g, *unit) => planes += 1,
                _ => {}
            }
        }
        planes += g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| Self::final_war_is_bomber(g, g.units[uid].kind))
            .count();
        if planes < goal.min(slots) {
            let best = offered
                .iter()
                .filter_map(|item| match item {
                    Item::Unit { unit } if Self::final_war_is_bomber(g, *unit) => {
                        Some((g.rules.units[*unit].ranged_attack_strength(), item))
                    }
                    _ => None,
                })
                .max_by(|left, right| left.0.total_cmp(&right.0))
                .map(|(_, item)| item.clone());
            if best.is_some() {
                return best;
            }
        }
        if slots < goal {
            let hangar = offered.iter().find(|item| {
                matches!(item, Item::Building { building } if building == "hangar" || building == "airport")
            });
            if let Some(hangar) = hangar {
                return Some(hangar.clone());
            }
        }
        if fields >= if lever(0) { 4 } else { WING_FIELDS } || fields > 0 && slots >= goal {
            return None;
        }
        // The field stands within a Bomber's flight of the objective.
        let objective = self
            .plan
            .as_ref()
            .and_then(|plan| plan.target_city)
            .and_then(|target| g.cities.get(&target))
            .map(|city| city.pos)?;
        let reach = g.rules.units[crate::name!("bomber")].range;
        offered
            .iter()
            .filter_map(|item| match item {
                Item::District { district, pos } if g.district_family(*district) == aerodrome => {
                    let gap = g.wdist(*pos, objective);
                    (gap <= reach || g.player_city_ids(pid).len() < 3).then_some((gap, *pos, item))
                }
                _ => None,
            })
            .min_by_key(|(gap, pos, _)| (*gap, *pos))
            .map(|(_, _, item)| item.clone())
            .filter(|_| g.cities[&cid].wall_hp > 0 || g.cities[&cid].hp > 100)
    }

    /// The wing's turn: every Bomber that can reach it strikes one city, the
    /// one a soldier of ours stands nearest to, until nothing is left of its
    /// walls and garrison. The rest move to a base nearer the war. Returns the
    /// planes that took their orders here.
    pub(in crate::ai::advanced) fn final_war_bombing(
        &mut self,
        g: &mut Game,
        pid: usize,
        claimed: &BTreeSet<u32>,
    ) -> BTreeSet<u32> {
        let mut ordered = BTreeSet::new();
        if !doctrine() || !fights_the_final_war(g, pid) {
            return ordered;
        }
        let planes: Vec<u32> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                let unit = &g.units[uid];
                !claimed.contains(uid)
                    && unit.moves_left > 0.0
                    && unit.hp >= 50
                    && Self::final_war_is_bomber(g, unit.kind)
            })
            .collect();
        if planes.is_empty() {
            return ordered;
        }
        let frame = g.player_vision_frame(pid);
        let mut targets: Vec<(i32, i32, Pos, u32)> = g
            .cities
            .values()
            .filter(|city| {
                final_war_enemy(g, pid, city.owner)
                    && g.players[pid].explored.contains(&city.pos)
                    && city.wall_hp + city.hp > 20
            })
            .map(|city| {
                let march = Self::final_war_taker_turns(g, pid, city.pos).unwrap_or(99);
                // What a few turns of marching buy is worth about a sortie each.
                (
                    march * 20 + (city.wall_hp + city.hp) / 5,
                    march,
                    city.pos,
                    city.id,
                )
            })
            .collect();
        if lever(6) {
            targets.retain(|(_, march, _, _)| *march <= 6);
        }
        targets.sort_unstable();
        let seen: Vec<(Pos, u32)> = targets
            .iter()
            .filter(|(_, _, pos, _)| g.sees(&frame, *pos))
            .map(|(_, _, pos, cid)| (*pos, *cid))
            .collect();
        let mut struck: Option<Pos> = None;
        for (target, cid) in seen {
            for uid in &planes {
                if ordered.contains(uid)
                    || g.cities
                        .get(&cid)
                        .is_none_or(|city| city.wall_hp <= 0 && city.hp <= 1)
                {
                    continue;
                }
                if g.apply(pid, &Action::AirStrike { unit: *uid, target })
                    .is_ok()
                {
                    ordered.insert(*uid);
                    struck = Some(target);
                }
            }
            if struck.is_some() {
                break;
            }
        }
        if let Some(target) = struck {
            let left = g
                .city_at(target)
                .map_or(0, |cid| g.cities[&cid].wall_hp + g.cities[&cid].hp);
            think!(self.journal(), Military, Decision,
                "{} Bombers strike {}", ordered.len(), g.city_at(target).map(|cid| g.cities[&cid].name.clone()).unwrap_or_default();
                "one city at a time, the one our soldiers stand nearest to; {left} health is left of its walls and garrison";
                target);
        }
        // A plane with nothing in reach moves up.
        let Some(front) = targets.first().map(|(_, _, pos, _)| *pos) else {
            return ordered;
        };
        let bases = Self::air_surge_bases(g, pid);
        for uid in planes {
            if ordered.contains(&uid) {
                continue;
            }
            let Some(unit) = g.units.get(&uid) else {
                continue;
            };
            let here = g.wdist(unit.pos, front);
            let mut nearer: Vec<(i32, Pos)> = bases
                .iter()
                .map(|base| (g.wdist(*base, front), *base))
                .filter(|(gap, _)| *gap < here && *gap >= 3)
                .collect();
            nearer.sort_unstable();
            for (_, base) in nearer.into_iter().take(6) {
                if g.apply(
                    pid,
                    &Action::AirRebase {
                        unit: uid,
                        to: base,
                    },
                )
                .is_ok()
                {
                    ordered.insert(uid);
                    break;
                }
            }
        }
        ordered
    }
}
