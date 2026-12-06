//! `border-cities-wall-against-the-stronger`: an unwalled city of ours that
//! stands within [`BORDER_TILES`] of a city of a stronger major starts its
//! Walls before that major declares, not after.
//!
//! T11 bench, 12-05/06 (6 of 40 reviewed Lv 8/6 games,
//! `midgame-cities-lost-without-walls`). Jimma (Hungary, declared t107, fell
//! t110), Damascus (Vietnam, t85 / t87), Eger (Sweden, t49 / t52) and Walata
//! (Norway, t116 / t119) all fell with no Walls; Shenyang (Norway, t102 /
//! t105) finished its Walls the turn before it fell. Each started its Walls
//! only from `walls-for-the-war-front`, on the turn of the declaration, and
//! a two-to-seven-turn wall cannot beat an army already at the gates. Walls
//! are production-only in Civ VI, so nothing bought them in time either.
//! The pre-war signals each game had for 15 or more turns: a city of the
//! attacker 4 to 9 tiles away, and that attacker at 1.1x to 3.3x our
//! military power. `frontier-walls-before-the-surprise` only reads a soldier
//! sighting at 2x our power (Walata's Norway stood at 1.4x to 1.6x,
//! Shenyang's at 1.1x to 1.2x), and four of the six games played an arm
//! that did not carry it.
//!
//! The claim: a met major that is not on our team, not a declared friend,
//! not an ally and not bound by a peace treaty, that fields at least
//! [`BORDER_RATIO`] of our military power and owns a city within
//! [`BORDER_TILES`] of our unwalled city, puts Walls at the head of that
//! city's queue. Walls slower than [`BORDER_MAX_WALL_TURNS`] are left alone.
//! At peace at most [`BORDER_AT_ONCE`] cities start new border Walls at a
//! time, nearest rival city first, then the larger city; a wall already
//! invested finishes regardless, and at war with that major the cap is off.
//! A head that finishes this turn, a Settler within two turns, or a land
//! soldier within two turns keeps the queue; the head displaced keeps its
//! progress. The claim runs beside the frontier and war-front wall claims,
//! so the later defence handoffs keep the last word.

use super::*;
use crate::shared_sort::SharedSort;

pub(super) const BORDER_TILES: i32 = 9;
pub(super) const BORDER_RATIO: f64 = 1.0;
pub(super) const BORDER_MAX_WALL_TURNS: f64 = 12.0;
pub(super) const BORDER_AT_ONCE: usize = 2;
const BORDER_KEEP_TURNS: f64 = 2.0;

/// One city that may start its border Walls this turn.
struct BorderPick {
    /// Nearest rival city first, then the larger city, then the id.
    order: (i32, i32, u32),
    rival: usize,
    ratio: f64,
    /// An invested wall, or a war with that rival: not held by the cap.
    uncapped: bool,
}

impl AdvancedAi {
    fn border_rival(g: &Game, pid: usize, other: usize) -> bool {
        g.players.get(other).is_some_and(|player| {
            other != pid
                && player.alive
                && !player.is_minor
                && !player.is_barbarian
                && !player.is_free_city
                && g.has_met(pid, other)
                && !g.same_team(pid, other)
                && !g.are_friends(pid, other)
                && g.alliance_with(pid, other).is_none()
                && g.peace_treaty_until(pid, other).is_none()
        })
    }

    /// The stronger major whose city stands nearest this unwalled city, with
    /// that distance and its power over ours. `None` for a walled city or
    /// when no stronger major has a city within [`BORDER_TILES`].
    pub(super) fn border_walls_threat(g: &Game, pid: usize, cid: u32) -> Option<(usize, i32, f64)> {
        let city = g.cities.get(&cid)?;
        if city.owner != pid || g.city_max_wall_hp(city) > 0 {
            return None;
        }
        let ours = g.military_power(pid).max(1.0);
        g.cities
            .values()
            .filter(|other| other.owner != pid)
            .filter_map(|other| {
                let distance = g.wdist(city.pos, other.pos);
                (distance <= BORDER_TILES && Self::border_rival(g, pid, other.owner))
                    .then(|| (other.owner, distance, g.military_power(other.owner) / ours))
            })
            .filter(|(_, _, ratio)| *ratio >= BORDER_RATIO)
            .min_by(|a, b| a.1.cmp(&b.1).then(b.2.total_cmp(&a.2)).then(a.0.cmp(&b.0)))
    }

    fn border_head_keeps_the_queue(g: &Game, pid: usize, cid: u32, head: &Item) -> bool {
        let production = g.city_yields(cid).production.max(0.1);
        let remaining = g.item_remaining_cost_for_city(pid, cid, head);
        let turns = g
            .host_production_turns(cid, head)
            .filter(|turns| turns.is_finite() && *turns > 0.0)
            .unwrap_or(remaining / production);
        remaining <= production + f64::EPSILON
            || (matches!(head, Item::Unit { unit } if unit == "settler")
                && turns <= BORDER_KEEP_TURNS)
            || (Self::war_front_defender(g, head) && turns <= BORDER_KEEP_TURNS)
    }

    pub(super) fn claim_border_cities_wall_against_the_stronger(&self, g: &mut Game, pid: usize) {
        if !self.border_cities_wall_against_the_stronger {
            return;
        }
        let walls = Item::Building {
            building: crate::name!("walls"),
        };
        let mut building = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| g.cities[cid].queue.first() == Some(&walls))
            .count();
        let mut picks: Vec<BorderPick> = Vec::new();
        for cid in g.player_city_ids(pid) {
            let Some((rival, distance, ratio)) = Self::border_walls_threat(g, pid, cid) else {
                continue;
            };
            let city = &g.cities[&cid];
            if city.queue.first() == Some(&walls) || !g.can_produce(pid, cid, &walls) {
                continue;
            }
            let invested = g.item_invested_production(cid, &walls) > 0.0;
            let turns = g
                .host_production_turns(cid, &walls)
                .filter(|turns| turns.is_finite() && *turns > 0.0)
                .unwrap_or_else(|| {
                    g.item_remaining_cost_for_city(pid, cid, &walls)
                        / g.city_yields(cid).production.max(0.1)
                });
            if !invested && turns > BORDER_MAX_WALL_TURNS {
                continue;
            }
            if city
                .queue
                .first()
                .is_some_and(|head| Self::border_head_keeps_the_queue(g, pid, cid, head))
            {
                continue;
            }
            let uncapped = invested || g.is_at_war(pid, rival);
            picks.push(BorderPick {
                order: (distance, -city.pop, cid),
                rival,
                ratio,
                uncapped,
            });
        }
        picks.sort_by_key_shared(|pick| pick.order);
        for BorderPick {
            order: (distance, _, cid),
            rival,
            ratio,
            uncapped,
        } in picks
        {
            if !uncapped && building >= BORDER_AT_ONCE {
                continue;
            }
            let head = g.cities[&cid].queue.first().cloned();
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: walls.clone(),
                },
            )
            .is_err()
            {
                continue;
            }
            building += 1;
            let turns = g
                .host_production_turns(cid, &walls)
                .filter(|turns| turns.is_finite() && *turns > 0.0)
                .unwrap_or_else(|| {
                    g.item_remaining_cost_for_city(pid, cid, &walls)
                        / g.city_yields(cid).production.max(0.1)
                });
            think!(self.journal(), Military, Decision,
                "{} walls its border against {}", g.cities[&cid].name, g.players[rival].civ;
                "border-cities-wall-against-the-stronger: {} fields {ratio:.1}x our power and has a city {distance} tiles away; {turns:.1} turns{}",
                g.players[rival].civ,
                head.map_or(String::new(), |item| format!(
                    "; {} keeps its progress", Self::plain_item(&item))));
        }
    }
}

#[cfg(test)]
mod tests;
