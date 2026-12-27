//! `castles-and-siege-tactics-harden-border-cities` (opt-in): climbs wall tiers
//! (Ancient -> Medieval -> Renaissance Walls) in our capital and border cities
//! facing a stronger non-allied neighbor BEFORE a surprise war lands, and
//! without cap during major war.
//!
//! `border-cities-wall-against-the-stronger` stops at Ancient Walls (100 wall
//! HP), which Medieval Battering Rams and Renaissance Knights/Bombards breach
//! in 2-3 turns — driving midgame eliminations (turns 100-174). Upgrading to
//! Medieval Walls (200 HP, immune to Battering Rams) and Renaissance Walls
//! (300 HP, immune to Siege Towers) BEFORE a stronger neighbor declares war
//! turns fragile border towns into fortresses across every victory lane.
//!
//! Off by default (`AdvancedAi::legacy()` and frozen rival chairs stay
//! bit-identical). Grep the journal for
//! `castles-and-siege-tactics-harden-border-cities:`.

use super::*;
use crate::shared_sort::SharedSort;

const BORDER_TIER_TILES: i32 = 9;
const BORDER_TIER_PEACE_RATIO: f64 = 1.5;
const BORDER_TIER_WAR_RATIO: f64 = 0.8;
const BORDER_TIER_MAX_STANDARD_TURNS: u32 = 10;
const BORDER_TIER_PEACE_AT_ONCE: usize = 1;
const BORDER_TIER_KEEP_TURNS: f64 = 2.0;

impl AdvancedAi {
    fn border_wall_next_tier(g: &Game, pid: usize, cid: u32) -> Option<Item> {
        let city = g.cities.get(&cid)?;
        let max_hp = g.city_max_wall_hp(city);
        if max_hp <= 0 || city.hp < CITY_MAX_HP || city.wall_hp < max_hp {
            return None;
        }
        let family = if max_hp < 200 {
            "medieval_walls"
        } else if max_hp < 300 {
            "renaissance_walls"
        } else {
            return None;
        };
        let item = BasicAi::civ_building(g, pid, cid, family)?;
        g.can_produce(pid, cid, &item).then_some(item)
    }

    fn border_wall_tier_threat(g: &Game, pid: usize, cid: u32) -> Option<(usize, i32, f64)> {
        let city = g.cities.get(&cid)?;
        if city.owner != pid {
            return None;
        }
        let ours = g.military_power(pid).max(1.0);
        let visible = g.player_vision_frame(pid);

        let city_threats = g.cities.values().filter_map(|other| {
            if other.owner == pid {
                return None;
            }
            let dist = g.wdist(city.pos, other.pos);
            (dist <= BORDER_TIER_TILES && Self::border_rival(g, pid, other.owner))
                .then(|| (other.owner, dist, g.military_power(other.owner) / ours))
        });

        let remembered_threats = g
            .players
            .get(pid)
            .into_iter()
            .flat_map(|seat| seat.remembered_cities.values())
            .filter_map(|remembered| {
                let owner = remembered.owner;
                if owner == pid {
                    return None;
                }
                let dist = g.wdist(city.pos, remembered.pos);
                (dist <= BORDER_TIER_TILES && Self::border_rival(g, pid, owner))
                    .then(|| (owner, dist, g.military_power(owner) / ours))
            });

        let soldier_threats = g.units.values().filter_map(|unit| {
            if unit.owner == pid
                || !g.sees(&visible, unit.pos)
                || !g.unit_visible_to(unit.id, pid)
                || !Self::border_rival(g, pid, unit.owner)
            {
                return None;
            }
            let land_military = g.rules.units.get(unit.kind).is_some_and(|spec| {
                spec.class == "military" && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
            });
            if !land_military {
                return None;
            }
            let dist = g.wdist(city.pos, unit.pos);
            (dist <= BORDER_TIER_TILES)
                .then(|| (unit.owner, dist, g.military_power(unit.owner) / ours))
        });

        city_threats
            .chain(remembered_threats)
            .chain(soldier_threats)
            .filter(|(rival, _, ratio)| {
                let bar = if g.is_at_war(pid, *rival) {
                    BORDER_TIER_WAR_RATIO
                } else {
                    BORDER_TIER_PEACE_RATIO
                };
                *ratio >= bar
            })
            .min_by(|a, b| a.1.cmp(&b.1).then(b.2.total_cmp(&a.2)).then(a.0.cmp(&b.0)))
    }

    fn border_tier_head_keeps_queue(&self, g: &Game, pid: usize, cid: u32, head: &Item) -> bool {
        if matches!(head, Item::Repair { .. } | Item::Wonder { .. }) {
            return true;
        }
        if matches!(head, Item::Project { project } if *project == "repair_outer_defenses") {
            return true;
        }
        let turns = self.production_build_turns(g, pid, cid, head);
        if turns.is_finite() && turns <= 1.0 + f64::EPSILON {
            return true;
        }
        let keep_settler = matches!(head, Item::Unit { unit } if *unit == "settler")
            && turns.is_finite()
            && turns <= BORDER_TIER_KEEP_TURNS;
        let keep_defender = Self::war_front_defender(g, head)
            && turns.is_finite()
            && turns <= BORDER_TIER_KEEP_TURNS;
        keep_settler || keep_defender
    }

    /// Claim Medieval or Renaissance Walls on walled border cities facing a
    /// stronger non-allied neighbor (or at war). Exact no-op when off or frozen.
    pub(super) fn claim_border_wall_tiers(&self, g: &mut Game, pid: usize) {
        if !self.castles_and_siege_tactics_harden_border_cities || !self.plays_planning_rules() {
            return;
        }
        let max_turns = g.standard_duration(BORDER_TIER_MAX_STANDARD_TURNS) as f64;
        let mut active_climbs = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| {
                g.cities[cid].queue.first().is_some_and(|head| {
                    matches!(head, Item::Building { building }
                        if g.building_is_family(*building, crate::name!("medieval_walls"))
                            || g.building_is_family(*building, crate::name!("renaissance_walls")))
                })
            })
            .count();

        type TierOrder = (u8, i32, i32, u32);
        let mut picks: Vec<(TierOrder, u32, Item, usize, i32, f64, bool)> = Vec::new();
        for cid in g.player_city_ids(pid) {
            let Some(next_wall) = Self::border_wall_next_tier(g, pid, cid) else {
                continue;
            };
            let Some((rival, dist, ratio)) = Self::border_wall_tier_threat(g, pid, cid) else {
                continue;
            };
            let city = &g.cities[&cid];
            if city.queue.first() == Some(&next_wall) {
                continue;
            }
            let invested = g.item_invested_production(cid, &next_wall) > 0.0;
            let turns = self.production_build_turns(g, pid, cid, &next_wall);
            if !invested && (!turns.is_finite() || turns <= 0.0 || turns > max_turns) {
                continue;
            }
            if city
                .queue
                .first()
                .is_some_and(|head| self.border_tier_head_keeps_queue(g, pid, cid, head))
            {
                continue;
            }
            let cap_rank = u8::from(!city.is_capital);
            let uncapped = invested || g.is_at_war(pid, rival);
            picks.push((
                (cap_rank, dist, -city.pop, cid),
                cid,
                next_wall,
                rival,
                dist,
                ratio,
                uncapped,
            ));
        }

        picks.sort_by_key_shared(|pick| pick.0);
        for (_, cid, item, rival, dist, ratio, uncapped) in picks {
            if !uncapped && active_climbs >= BORDER_TIER_PEACE_AT_ONCE {
                continue;
            }
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: item.clone(),
                },
            )
            .is_ok()
            {
                active_climbs += 1;
                let cname = &g.cities[&cid].name;
                let rname = &g.players[rival].civ;
                think!(self.journal(), Military, Decision,
                    "{cname} climbs to {} against {rname}", Self::plain_item(&item);
                    "castles-and-siege-tactics-harden-border-cities: {rname} fields {ratio:.1}x \
                     our power within {dist} tiles");
            }
        }
    }
}

#[cfg(test)]
mod tests;
