//! At a league table of ten a seat that plays for Science goes for the
//! Colosseum as soon as it can (2026-12-31).
//!
//! Better Balanced Game 7.5.1 pays a city 8% more of every yield but Food at
//! three spare Amenities and 16% at five. The Colosseum gives two to every city
//! within six tiles. The league's best players have it by about turn 50 (Online);
//! at our tables it stood at 52 of 100 by turn 80. Given free on turn 58 it was
//! worth 12.5 wins of 100 to a seat on Science or without a victory of its own,
//! the most of eight Wonders.
//!
//! From the first government on:
//! - Games and Recreation is the next civic
//!   ([`AdvancedAi::colosseum_wants_its_civic`]).
//! - One city builds the Entertainment Complex, its Arena and the Wonder
//!   ([`AdvancedAi::next_league_colosseum_build`]): the one that weighs best on how
//!   many of our cities the Wonder would reach, four turns for each, less the turns
//!   until it stands. Its Settler, and what it ends within two turns, go first.
//! - Builders clear Woods into the Wonder once it is begun
//!   ([`AdvancedAi::chops_for_the_colosseum`]), the tiles it works included.
//!
//! Only one seat can own it, so it was dealt to one Science or free seat a table and
//! compared with the others there, on 1,000 league maps: 4.8 more wins of 100
//! (z 2.9; +2.7 and +7.0 in the halves). It held the Wonder at turn 80 in 64 games
//! of 100. A first version, without the civic and the Woods, won 2.1 (z 1.1).
//! `docs/VICTORY_GENES.md`, section 12, has the table.
//!
//! The rule answers where it was measured: the league's rules, ten players or more,
//! level terms, a seat on Science. Journal: "league-colosseum:".

use super::duel_grows_first_then_guards::{at_this_speed, COLOSSEUM_CITY_TURNS, COLOSSEUM_MAX};
use super::*;

/// Turns beyond [`COLOSSEUM_MAX`] that all three builds may take, and that the rest
/// of them may where the Complex stands or a place for it is chosen.
const NEW_COMPLEX_GRACE: u32 = 5;
const BEGUN_COMPLEX_GRACE: u32 = 15;

impl AdvancedAi {
    /// Whether this seat goes for the Colosseum early. See the module.
    pub(super) fn wants_the_league_colosseum(&self, g: &Game, pid: usize) -> bool {
        self.plays_the_league_space_race(g, pid)
    }

    /// Whether this seat plays for Science under the league's rules at a table of ten or
    /// more on level terms: where the rules for it were measured.
    pub(super) fn plays_the_league_space_race(&self, g: &Game, pid: usize) -> bool {
        g.base_ruleset.uses_bbg()
            && self.plays_planning_rules()
            && !self.base.minor
            && !self.base.barb
            && self.active_victory_target(g) == Some(VictoryTarget::Science)
            && Self::the_space_race_decides(g, pid)
    }

    /// EXPERIMENT: whether this seat was dealt `rule` at a table the rule does not answer for.
    pub(super) fn holds_the_coin(&self, g: &Game, pid: usize, rule: &str) -> bool {
        self.plays_planning_rules()
            && !self.base.minor
            && !self.base.barb
            && g.players[pid].counters.contains_key(rule)
    }

    /// Its civic comes right after the first government.
    pub(super) fn colosseum_wants_its_civic(&self, g: &Game, pid: usize) -> bool {
        !g.players[pid]
            .civics
            .contains(&crate::name!("games_recreation"))
            && self.wants_the_league_colosseum(g, pid)
    }

    /// Builders clear Woods into it once it is begun.
    pub(super) fn chops_for_the_colosseum(&self, g: &Game, pid: usize, head: &Item) -> bool {
        matches!(head, Item::Wonder { wonder, .. } if *wonder == crate::name!("colosseum"))
            && self.wants_the_league_colosseum(g, pid)
    }

    /// The city and the next of the three builds, where it can still be had.
    pub(super) fn league_colosseum_step(&self, g: &Game, pid: usize) -> Option<(u32, Item)> {
        let colosseum = crate::name!("colosseum");
        let civic = crate::name!("games_recreation");
        // A seat is told of a Wonder finished in a city it has never seen.
        let gone = g.host_unavailable_wonders.contains(&colosseum)
            || (g.map.tiles.values()).any(|tile| tile.wonder == Some(colosseum));
        if gone || !g.players[pid].civics.contains(&civic) {
            return None;
        }
        self.next_league_colosseum_build(g, pid)
    }

    /// The city that weighs best, and what it builds next. Nothing while a city is
    /// at work on the Wonder.
    fn next_league_colosseum_build(&self, g: &Game, pid: usize) -> Option<(u32, Item)> {
        let complex = crate::name!("entertainment_complex");
        let colosseum = crate::name!("colosseum");
        let arena = Item::Building {
            building: crate::name!("arena"),
        };
        let cities = g.player_city_ids(pid);
        let centers: Vec<Pos> = cities.iter().map(|cid| g.cities[cid].pos).collect();
        let mut best: Option<(f64, u32, Item)> = None;
        for cid in cities {
            let city = &g.cities[&cid];
            let head = city.queue.first();
            if matches!(head, Some(Item::Wonder { wonder, .. }) if *wonder == colosseum) {
                return None;
            }
            if !self.duel_city_is_quiet(g, cid) {
                continue;
            }
            let made = g.city_yields(cid).production.max(0.5);
            let turns_for = |item: &Item| g.item_remaining_cost_for_city(pid, cid, item) / made;
            let is_complex = |item: &Item| match item {
                Item::District { district, pos } if g.district_family(*district) == complex => {
                    Some(*pos)
                }
                _ => None,
            };
            let wait = head.map_or(0.0, |head| {
                let turns = turns_for(head);
                let first = matches!(head, Item::Unit { unit } if *unit == "settler");
                if (first || turns <= 2.0) && is_complex(head).is_none() {
                    turns
                } else {
                    0.0
                }
            });
            // The Complex that stands or is being built, or each place for a new one.
            let mut plans: Vec<(Pos, Option<Item>)> = Vec::new();
            if let Some(pos) = g.city_district_family_position(city, complex) {
                plans.push((pos, None));
            } else if let Some((pos, item)) = head.and_then(|head| Some((is_complex(head)?, head)))
            {
                plans.push((pos, Some(item.clone())));
            } else {
                for item in g.producible_items(pid, cid) {
                    if let Some(pos) = is_complex(&item) {
                        plans.push((pos, Some(item)));
                    }
                }
            }
            let has_arena = city.buildings.contains(&crate::name!("arena"));
            for (by, start) in plans {
                let sites = g.wonder_sites(cid, colosseum.as_str());
                let listed = sites
                    .into_iter()
                    .map(|pos| (Self::colosseum_reaches(g, pos, &centers), pos))
                    .max_by_key(|(reach, pos)| (*reach, std::cmp::Reverse(*pos)));
                let ground = listed.or_else(|| Self::colosseum_ground(g, cid, by, &centers));
                let Some((reach, pos)) = ground else {
                    continue;
                };
                let wonder = Item::Wonder {
                    wonder: colosseum,
                    pos,
                };
                let mut turns = wait + turns_for(&wonder);
                if !has_arena {
                    turns += turns_for(&arena);
                }
                let new = start.is_some();
                turns += start.as_ref().map_or(0.0, turns_for);
                let next = match start {
                    Some(item) => item,
                    None if has_arena => wonder,
                    None => arena.clone(),
                };
                let grace = if new {
                    NEW_COMPLEX_GRACE
                } else {
                    BEGUN_COMPLEX_GRACE
                };
                if turns > f64::from(at_this_speed(g, COLOSSEUM_MAX + grace))
                    || (!new && head != Some(&next) && !g.can_produce(pid, cid, &next))
                {
                    continue;
                }
                let score = reach as f64 * COLOSSEUM_CITY_TURNS - turns;
                if best.as_ref().is_none_or(|(most, ..)| score > *most) {
                    best = Some((score, cid, next));
                }
            }
        }
        best.map(|(_, cid, item)| (cid, item))
    }
}

#[cfg(test)]
mod tests;
