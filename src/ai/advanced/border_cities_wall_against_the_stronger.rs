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
//!
//! **Version 2, `border-cities-wall-against-the-stronger-2`: the border
//! climbs the tiers.** Version 1 stops at Ancient Walls, and so does every
//! peace-time wall writer: `war-front-walls-climb-the-tiers` raises the next
//! tier only once the war has begun, and `war-learns-the-castle` researches
//! it only then. Against a stronger neighbour that has been hostile for many
//! turns, the declaration comes too late for both:
//! - `civvis-t11-20261211T232732Z` (Deity, Rome): India, 4 tiles from Rome,
//!   was Unfriendly from t148 at 1.2-1.3x our power, 2.5x at t170. It
//!   declared at t171, the turn Castles landed; Medieval Walls were ordered
//!   in five cities (3-6 turns) and Rome (the capital, pop 12, Ancient Walls)
//!   fell at t174, three more cities by t182.
//! - `civvis-t11-20261211T222952Z` (Deity, Vietnam): the Cree, 8 tiles from
//!   Thăng Long, were Unfriendly at 1.0-1.2x from t114 and Denounced us at
//!   1.6x by t125. They declared at t129; the capital fell at t138 behind
//!   Ancient Walls, Castles at t148.
//! - Over the 6-player T11/T12 games of 12-05..11, 19 cities were stormed
//!   from t70 before we knew Castles; 5 fell within 4 turns of the
//!   declaration, against an attacker at 1.8-4.9x our power three turns
//!   before it. Other hostile majors in both traced games stood 12-22 tiles
//!   away.
//!
//! Version 2 carries version 1 and adds, for a city that already stands
//! behind a tier with one above it (Ancient Walls → Medieval Walls,
//! Medieval Walls → Renaissance Walls), the same border reading with one
//! more condition: the stronger major is hostile to us (at war, or the host
//! reads it Unfriendly or Denounced; unobserved, it has denounced us).
//! - Research: the tier's unlock (Castles, Siege Tactics) becomes the
//!   defensive walls goal when it is legal, inside the era window, and at
//!   most [`BORDER_CLIMB_RESEARCH_TURNS`] away. It takes the next research
//!   slot; it does not interrupt the current technology.
//! - Production: once the tier is on the menu, the city claims it under
//!   version 1's head rules and cap ([`BORDER_AT_ONCE`] tier builds at a time
//!   at peace, none at war), when it builds within
//!   [`BORDER_CLIMB_MAX_TURNS`]. A tier invested finishes.
//!
//! The capital is served first, then the city nearest the rival's city,
//! then the larger. Journal: "border-cities-wall-against-the-stronger-2:".

use super::*;
use crate::shared_sort::SharedSort;

pub(super) const BORDER_TILES: i32 = 9;
pub(super) const BORDER_RATIO: f64 = 1.0;
pub(super) const BORDER_MASONRY_RATIO: f64 = 1.2;
pub(super) const BORDER_MAX_WALL_TURNS: f64 = 12.0;
pub(super) const BORDER_AT_ONCE: usize = 2;
const BORDER_KEEP_TURNS: f64 = 2.0;

/// Most turns of research version 2 spends on a wall tier's unlock.
pub(super) const BORDER_CLIMB_RESEARCH_TURNS: f64 = 8.0;

/// Most turns of production version 2 takes on for a wall tier, the cap
/// `war-front-walls-climb-the-tiers` builds under.
pub(super) const BORDER_CLIMB_MAX_TURNS: f64 = 8.0;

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

    /// The stronger major whose city (visible or remembered) or hostile land
    /// soldier stands nearest this unwalled city, with that distance and its
    /// power over ours. `None` for a walled city or when no stronger major
    /// reaches within [`BORDER_TILES`].
    pub(super) fn border_walls_threat(g: &Game, pid: usize, cid: u32) -> Option<(usize, i32, f64)> {
        let city = g.cities.get(&cid)?;
        if city.owner != pid || g.city_max_wall_hp(city) > 0 {
            return None;
        }
        let ours = g.military_power(pid).max(1.0);
        let city_threats = g.cities.values().filter_map(|other| {
            if other.owner == pid {
                return None;
            }
            let distance = g.wdist(city.pos, other.pos);
            (distance <= BORDER_TILES && Self::border_rival(g, pid, other.owner))
                .then(|| (other.owner, distance, g.military_power(other.owner) / ours))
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
                let distance = g.wdist(city.pos, remembered.pos);
                (distance <= BORDER_TILES && Self::border_rival(g, pid, owner))
                    .then(|| (owner, distance, g.military_power(owner) / ours))
            });
        // On a live board a rival's nearest city may still lie under fog while
        // its hostile soldiers already patrol outside our unwalled border town.
        let visible = g.player_vision_frame(pid);
        let soldier_threats = g.units.values().filter_map(|unit| {
            if unit.owner == pid
                || !g.sees(&visible, unit.pos)
                || !g.unit_visible_to(unit.id, pid)
                || !Self::border_rival(g, pid, unit.owner)
                || !Self::border_rival_hostile(g, pid, unit.owner)
            {
                return None;
            }
            let land_military = g.rules.units.get(&unit.kind).is_some_and(|spec| {
                spec.class == "military"
                    && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
            });
            if !land_military {
                return None;
            }
            let distance = g.wdist(city.pos, unit.pos);
            (distance <= BORDER_TILES)
                .then(|| (unit.owner, distance, g.military_power(unit.owner) / ours))
        });
        city_threats
            .chain(remembered_threats)
            .chain(soldier_threats)
            .filter(|(_, _, ratio)| *ratio >= BORDER_RATIO)
            .min_by(|a, b| a.1.cmp(&b.1).then(b.2.total_cmp(&a.2)).then(a.0.cmp(&b.0)))
    }

    /// The nearest unwalled city whose border threat warrants unlocking
    /// Masonry before a war starts: a stronger border rival at or above
    /// [`BORDER_MASONRY_RATIO`] or already hostile (Unfriendly, Denounced, or
    /// at war). `None` with both border-wall genes off or once Masonry is
    /// known.
    pub(super) fn border_masonry_research_threat(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<(u32, usize, i32, f64)> {
        if (!self.border_cities_wall_against_the_stronger
            && !self.border_cities_wall_against_the_stronger_2)
            || g.players[pid].techs.contains(&crate::name!("masonry"))
            || g.max_turns.saturating_sub(g.turn) <= 10
        {
            return None;
        }
        g.player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| {
                let (rival, distance, ratio) = Self::border_walls_threat(g, pid, cid)?;
                (ratio >= BORDER_MASONRY_RATIO || Self::border_rival_hostile(g, pid, rival))
                    .then_some((cid, rival, distance, ratio))
            })
            .min_by(|a, b| {
                a.2.cmp(&b.2)
                    .then(b.3.total_cmp(&a.3))
                    .then(a.0.cmp(&b.0))
                    .then(a.1.cmp(&b.1))
            })
    }

    /// `border-cities-wall-against-the-stronger`: unlock Masonry ahead of
    /// economic beelines when an unwalled city borders a hostile or clearly
    /// stronger major. `None` with the gene off or once Masonry is known.
    pub(super) fn border_masonry_research(&self, g: &Game, pid: usize) -> Option<Name> {
        self.border_masonry_research_threat(g, pid)
            .map(|_| crate::name!("masonry"))
    }

    /// Journal reason for [`Self::border_masonry_research`].
    pub(super) fn border_masonry_research_reason(&self, g: &Game, pid: usize) -> Option<String> {
        let (cid, rival, distance, ratio) = self.border_masonry_research_threat(g, pid)?;
        Some(format!(
            "border-cities-wall-against-the-stronger: unlock Masonry for {}; {} fields {ratio:.1}x our power within {distance} tiles",
            g.cities[&cid].name, g.players[rival].civ
        ))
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
        // Version 2 carries version 1.
        if !self.border_cities_wall_against_the_stronger
            && !self.border_cities_wall_against_the_stronger_2
        {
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

impl AdvancedAi {
    /// Whether `rival` is hostile to us: at war, the host reading it
    /// Unfriendly or Denounced, or, with no host reading, a denouncement of
    /// us that still stands.
    pub(super) fn border_rival_hostile(g: &Game, pid: usize, rival: usize) -> bool {
        if g.is_at_war(pid, rival) {
            return true;
        }
        let Some(player) = g.players.get(rival) else {
            return false;
        };
        match player
            .observed_diplomatic_state
            .get(&pid)
            .map(String::as_str)
        {
            Some(state) => matches!(state, "UNFRIENDLY" | "DENOUNCED" | "WAR"),
            None => player
                .denounced_until
                .get(&pid)
                .is_some_and(|until| *until > g.turn),
        }
    }

    /// The tier above the walls `cid` stands behind and its unlock: Ancient
    /// Walls → Medieval Walls (Castles), Medieval Walls → Renaissance Walls
    /// (Siege Tactics). `None` unwalled or at the top.
    pub(super) fn border_climb_tier(g: &Game, cid: u32) -> Option<(Name, Name)> {
        let city = g.cities.get(&cid)?;
        match g.city_max_wall_hp(city) {
            100 => Some((crate::name!("medieval_walls"), crate::name!("castles"))),
            200 => Some((
                crate::name!("renaissance_walls"),
                crate::name!("siege_tactics"),
            )),
            _ => None,
        }
    }

    /// `border-cities-wall-against-the-stronger-2`: the hostile stronger
    /// major whose city stands nearest our walled city `cid` that has a tier
    /// above it, with that distance and its power over ours. `None` with
    /// the version off.
    pub(super) fn border_climb_threat(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
    ) -> Option<(usize, i32, f64)> {
        if !self.border_cities_wall_against_the_stronger_2 {
            return None;
        }
        let city = g.cities.get(&cid)?;
        if city.owner != pid || city.hp <= 0 {
            return None;
        }
        Self::border_climb_tier(g, cid)?;
        let ours = g.military_power(pid).max(1.0);
        let city_threats = g.cities.values().filter_map(|other| {
            if other.owner == pid {
                return None;
            }
            let distance = g.wdist(city.pos, other.pos);
            (distance <= BORDER_TILES
                && Self::border_rival(g, pid, other.owner)
                && Self::border_rival_hostile(g, pid, other.owner))
            .then(|| (other.owner, distance, g.military_power(other.owner) / ours))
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
                let distance = g.wdist(city.pos, remembered.pos);
                (distance <= BORDER_TILES
                    && Self::border_rival(g, pid, owner)
                    && Self::border_rival_hostile(g, pid, owner))
                .then(|| (owner, distance, g.military_power(owner) / ours))
            });
        city_threats
            .chain(remembered_threats)
            .filter(|(_, _, ratio)| *ratio >= BORDER_RATIO)
            .min_by(|a, b| a.1.cmp(&b.1).then(b.2.total_cmp(&a.2)).then(a.0.cmp(&b.0)))
    }

    /// Our threatened walled cities, capital first, then the nearest rival
    /// city, then the larger, with their threat.
    fn border_climb_cities(&self, g: &Game, pid: usize) -> Vec<(u32, usize, i32, f64)> {
        let mut cities: Vec<_> = g
            .player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| {
                self.border_climb_threat(g, pid, cid)
                    .map(|(rival, distance, ratio)| (cid, rival, distance, ratio))
            })
            .collect();
        cities.sort_by_key_shared(|(cid, _, distance, _)| {
            let city = &g.cities[cid];
            (!city.is_capital, *distance, -city.pop, *cid)
        });
        cities
    }

    /// `border-cities-wall-against-the-stronger-2`: the wall tier's unlock
    /// for the first threatened city whose unlock is legal, in the era window
    /// and at most [`BORDER_CLIMB_RESEARCH_TURNS`] away. `None` with the
    /// version off. Read by `research.rs` as a defensive walls goal.
    pub(super) fn border_climb_research(&self, g: &Game, pid: usize) -> Option<Name> {
        if !self.border_cities_wall_against_the_stronger_2 {
            return None;
        }
        let cities = self.border_climb_cities(g, pid);
        if cities.is_empty() {
            return None;
        }
        let window = BasicAi::era_window_techs(g, pid);
        let science = Self::war_science_per_turn(g, pid);
        cities.iter().find_map(|(cid, ..)| {
            let (_, tech) = Self::border_climb_tier(g, *cid)?;
            if g.players[pid].techs.contains(&tech)
                || !window.contains(&tech)
                || g.host_can_research(pid, tech) == Some(false)
            {
                return None;
            }
            let research = (Self::war_remaining_research_cost(g, pid, tech) / science)
                .ceil()
                .max(1.0);
            (research <= BORDER_CLIMB_RESEARCH_TURNS
                && f64::from(g.max_turns.saturating_sub(g.turn)) > research)
                .then_some(tech)
        })
    }

    /// The journal reason for [`Self::border_climb_research`]'s pick.
    pub(super) fn border_climb_research_reason(
        &self,
        g: &Game,
        pid: usize,
        tech: Name,
    ) -> Option<String> {
        self.border_climb_cities(g, pid)
            .into_iter()
            .find(|(cid, ..)| Self::border_climb_tier(g, *cid).is_some_and(|(_, unlock)| unlock == tech))
            .map(|(cid, rival, distance, ratio)| {
                format!(
                    "border-cities-wall-against-the-stronger-2: unlock {} for {}'s next wall tier; {} is hostile, fields {ratio:.1}x our power and has a city {distance} tiles away",
                    crate::reasoning::plain(tech.as_str()),
                    g.cities[&cid].name,
                    g.players[rival].civ
                )
            })
    }

    /// `border-cities-wall-against-the-stronger-2`: each threatened city
    /// whose next tier is on the menu claims it. Exact no-op with the
    /// version off. See the module.
    pub(super) fn claim_border_walls_climb(&self, g: &mut Game, pid: usize) {
        if !self.border_cities_wall_against_the_stronger_2 {
            return;
        }
        let tier_item = |g: &Game, cid: u32| -> Option<Item> {
            let (family, _) = Self::border_climb_tier(g, cid)?;
            BasicAi::civ_building(g, pid, cid, family.as_str())
        };
        let mut building = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| {
                g.cities[cid]
                    .queue
                    .first()
                    .is_some_and(|head| tier_item(g, *cid).as_ref() == Some(head))
            })
            .count();
        for (cid, rival, distance, ratio) in self.border_climb_cities(g, pid) {
            let Some(wall) = tier_item(g, cid) else {
                continue;
            };
            let head = g.cities[&cid].queue.first().cloned();
            if head.as_ref() == Some(&wall) {
                continue;
            }
            let invested = g.item_invested_production(cid, &wall) > 0.0;
            let turns = g
                .host_production_turns(cid, &wall)
                .filter(|turns| turns.is_finite() && *turns > 0.0)
                .unwrap_or_else(|| {
                    g.item_remaining_cost_for_city(pid, cid, &wall)
                        / g.city_yields(cid).production.max(0.1)
                });
            if !invested && turns > BORDER_CLIMB_MAX_TURNS {
                continue;
            }
            if head
                .as_ref()
                .is_some_and(|item| Self::border_head_keeps_the_queue(g, pid, cid, item))
            {
                continue;
            }
            let uncapped = invested || g.is_at_war(pid, rival);
            if !uncapped && building >= BORDER_AT_ONCE {
                continue;
            }
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: wall.clone(),
                },
            )
            .is_err()
            {
                continue;
            }
            building += 1;
            think!(self.journal(), Military, Decision,
                "{} raises its {} against {}", g.cities[&cid].name, Self::plain_item(&wall), g.players[rival].civ;
                "border-cities-wall-against-the-stronger-2: {} is hostile, fields {ratio:.1}x our power and has a city {distance} tiles away; {turns:.1} turns{}",
                g.players[rival].civ,
                head.map_or(String::new(), |item| format!(
                    "; {} keeps its progress", Self::plain_item(&item))));
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod climb_tests;
