//! `one-modern-soldier-lifts-every-city`: at war, or watched by a stronger
//! neighbour, train (and if need be research) the one soldier whose strength
//! raises the defence of every city we own.
//!
//! ## Why
//!
//! A city defends with the strongest unit its owner has ever owned, less 10
//! (`Game::city_strength`). In 117 live six-player games against RHAI the
//! turn that best strength rose, every undamaged city without a garrison rose
//! with it, by 8 to 10 points, whether the new unit was melee, anti-cavalry,
//! cavalry or a warship.
//!
//! City strength decides sieges. Over 10,086 live city-turns at Emperor and
//! above with two or more enemy soldiers within six tiles, each ten points
//! between the attackers' strength and the city's multiplied the odds of
//! losing it that turn by 1.5 (z 6.9). In paired Emperor games against
//! RHAI-strength rivals, six free points of city strength took cities lost
//! from 4.9 to 3.7 a game, while sending more soldiers to a falling city
//! changed nothing (#8762).
//!
//! The seat leaves those points unused. On 31% of its threatened turns from
//! 60 to 100 one technology at most six turns away unlocks a soldier five or
//! more points better than any it ever owned and for which it has the
//! material: Military Tactics' Pikeman, which needs none, on more than half
//! of them. On 13% it knows such a soldier and never trained one.
//! `one-upgrade-lifts-every-city` takes the same lift when a Gold upgrade is
//! affordable; the treasury's median there is 60 to 100 Gold.
//!
//! ## What the gene does
//!
//! It asks for a soldier while at war with a major ([`SOLDIER_LIFT_AT_WAR`]
//! points or more above the best we ever owned) or, at peace, while the
//! deterrence or capital watch reads a stronger major
//! ([`SOLDIER_LIFT_AT_PEACE`]).
//!
//! 1. Training. Among our cities and the military units each can train within
//!    [`SOLDIER_BUILD_TURNS`], the best lift per turn of waiting takes that
//!    city's queue, over another soldier too: one Archer more defends one
//!    city, and it keeps its progress. An item that finishes this turn, Walls
//!    with an enemy soldier within [`SOLDIER_WALL_TILES`] and a city below
//!    half health keep the queue.
//! 2. Research, when no city can train such a soldier: the legal technology
//!    at most [`SOLDIER_RESEARCH_TURNS`] away that unlocks one we have the
//!    material for takes the slot `war-learns-the-castle` uses, ahead of it.
//!
//! The first soldier raises the best strength, so both stop by themselves:
//! it is one soldier a tier, not an army. Off: unchanged.

use super::*;

/// Points of city strength one soldier must add, at war with a major.
pub(crate) const SOLDIER_LIFT_AT_WAR: f64 = 5.0;

/// The same at peace, watched by a stronger major.
pub(crate) const SOLDIER_LIFT_AT_PEACE: f64 = 10.0;

/// Most turns a city may need to train the soldier.
pub(crate) const SOLDIER_BUILD_TURNS: f64 = 8.0;

/// Most turns of research to its unlock.
pub(crate) const SOLDIER_RESEARCH_TURNS: f64 = 6.0;

/// Walls keep their queue with an enemy soldier this close to the city.
pub(crate) const SOLDIER_WALL_TILES: i32 = 6;

impl AdvancedAi {
    /// The lift a soldier must bring for the gene to ask for one now, with
    /// the best strength we ever owned. `None` with the gene off or no
    /// danger.
    fn soldier_lift_wanted(&self, g: &Game, pid: usize) -> Option<(f64, f64)> {
        if !self.one_modern_soldier_lifts_every_city
            || g.players[pid].is_barbarian
            || g.players[pid].is_minor
            || g.player_city_ids(pid).is_empty()
        {
            return None;
        }
        let least = if Self::at_war_with_a_major(g, pid) {
            SOLDIER_LIFT_AT_WAR
        } else if self.deterrence_threat(g, pid).is_some()
            || self.capital_watched_major_power(g, pid).is_some()
        {
            SOLDIER_LIFT_AT_PEACE
        } else {
            return None;
        };
        // Same basis the upgrade gene prices: a resumed live board starts
        // with empty counters.
        let (best, _) = Self::city_lift_basis(g, pid);
        Some((least, best))
    }

    fn soldier_turns(g: &Game, pid: usize, cid: u32, item: &Item) -> f64 {
        g.host_production_turns(cid, item)
            .filter(|turns| turns.is_finite() && *turns > 0.0)
            .unwrap_or_else(|| {
                g.item_remaining_cost_for_city(pid, cid, item)
                    / g.city_yields(cid).production.max(0.1)
            })
    }

    /// Of `cities`, the city and soldier with the most lift for the wait,
    /// with the lift and the turns.
    fn soldier_that_lifts(
        g: &Game,
        pid: usize,
        cities: &[u32],
        least: f64,
        best: f64,
    ) -> Option<(u32, Name, f64, f64)> {
        let mut pick: Option<(f64, u32, Name, f64, f64)> = None;
        for (unit, spec) in &g.rules.units {
            let lift = spec.strength - best;
            if spec.class != "military"
                || lift < least
                || spec.domain.as_deref() == Some("air")
                || spec
                    .tech
                    .is_some_and(|tech| !g.players[pid].techs.contains(&tech))
            {
                continue;
            }
            let item = Item::Unit { unit: *unit };
            for &cid in cities {
                if !g.can_produce(pid, cid, &item) {
                    continue;
                }
                let turns = Self::soldier_turns(g, pid, cid, &item);
                if turns > SOLDIER_BUILD_TURNS {
                    continue;
                }
                let value = lift / (turns + 2.0);
                if pick.as_ref().is_none_or(|(old, old_cid, old_unit, ..)| {
                    value > *old + 1e-9
                        || ((value - old).abs() <= 1e-9
                            && (cid, unit.as_str()) < (*old_cid, old_unit.as_str()))
                }) {
                    pick = Some((value, cid, *unit, lift, turns));
                }
            }
        }
        pick.map(|(_, cid, unit, lift, turns)| (cid, unit, lift, turns))
    }

    /// Whether `cid`'s current item outranks the soldier.
    fn queue_keeps_its_head(g: &Game, pid: usize, cid: u32) -> bool {
        let city = &g.cities[&cid];
        if city.hp * 2 < CITY_MAX_HP {
            return true;
        }
        let Some(head) = city.queue.first() else {
            return false;
        };
        if Self::soldier_turns(g, pid, cid, head) <= 1.0 {
            return true;
        }
        let walls = matches!(head, Item::Building { building }
            if g.rules.buildings.get(building).is_some_and(|spec| spec.outer_defense > 0));
        walls
            && g.units.values().any(|unit| {
                unit.owner != pid
                    && g.is_at_war(pid, unit.owner)
                    && g.wdist_capped(city.pos, unit.pos, SOLDIER_WALL_TILES) <= SOLDIER_WALL_TILES
                    && g.rules.units[unit.kind].class == "military"
                    && g.unit_visible_to(unit.id, pid)
            })
    }

    /// `one-modern-soldier-lifts-every-city`: the production claim.
    pub(super) fn claim_one_modern_soldier(&self, g: &mut Game, pid: usize) {
        let Some((least, best)) = self.soldier_lift_wanted(g, pid) else {
            return;
        };
        // One is enough: the first to finish raises every city.
        let training = g.player_city_ids(pid).into_iter().any(|cid| {
            matches!(g.cities[&cid].queue.first(),
            Some(Item::Unit { unit } | Item::Formation { unit, .. })
                if g.rules.units.get(unit).is_some_and(|spec| {
                    spec.class == "military"
                        && spec.domain.as_deref() != Some("air")
                        && spec.strength - best >= least
                }))
        });
        if training {
            return;
        }
        let free: Vec<u32> = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| !Self::queue_keeps_its_head(g, pid, *cid))
            .collect();
        let Some((city, unit, lift, turns)) = Self::soldier_that_lifts(g, pid, &free, least, best)
        else {
            return;
        };
        let head = g.cities[&city].queue.first().cloned();
        let item = Item::Unit { unit };
        if g.apply(pid, &Action::Produce { city, item }).is_err() {
            return;
        }
        think!(self.journal(), Military, Decision,
            "{} trains a {} to strengthen every city",
            g.cities[&city].name, crate::reasoning::plain(unit.as_str());
            "one-modern-soldier-lifts-every-city: {lift:.0} above the strongest unit we ever \
             owned ({best:.0}), and every city defends with that strength; {turns:.0} turns{}",
            head.map_or(String::new(), |item| format!(
                "; {} keeps its progress", Self::plain_item(&item))));
    }

    /// `one-modern-soldier-lifts-every-city`: the unlock as a research goal
    /// while no city can train such a soldier. `None` with the gene off.
    pub(super) fn modern_soldier_research(&self, g: &Game, pid: usize) -> Option<Name> {
        let (least, best) = self.soldier_lift_wanted(g, pid)?;
        let cities = g.player_city_ids(pid);
        if Self::soldier_that_lifts(g, pid, &cities, least, best).is_some() {
            return None;
        }
        let player = &g.players[pid];
        let science = Self::war_science_per_turn(g, pid);
        if let Some(current) = player.research.as_deref() {
            let left = g
                .host_remaining_research_cost(pid, Name::new(current))
                .unwrap_or_else(|| (g.tech_cost(current) - player.research_progress).max(0.0));
            if left <= science {
                return None;
            }
        }
        let production = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.city_yields(cid).production)
            .fold(0.1, f64::max);
        let mut pick: Option<(f64, Name)> = None;
        for (unit, spec) in &g.rules.units {
            let Some(tech) = spec.tech else { continue };
            let lift = spec.strength - best;
            if spec.class != "military"
                || !spec.buildable
                || lift < least
                || matches!(spec.domain.as_deref(), Some("sea" | "air"))
                || spec
                    .unique_to
                    .as_deref()
                    .is_some_and(|civ| civ != player.civ)
                || g.player_unit_replacement(pid, *unit) != *unit
                || player.techs.contains(&tech)
                || spec
                    .civic
                    .is_some_and(|civic| !player.civics.contains(&civic))
                || spec.requires_resource.is_some_and(|resource| {
                    g.strategic_stockpile(pid, resource) < spec.resource_cost.max(1.0)
                })
            {
                continue;
            }
            let legal = g.host_can_research(pid, tech).unwrap_or_else(|| {
                g.rules
                    .tech_ancestors
                    .get(tech.as_str())
                    .is_some_and(|ancestors| {
                        ancestors
                            .iter()
                            .all(|ancestor| player.techs.contains(&Name::new(ancestor)))
                    })
            });
            if !legal {
                continue;
            }
            let research = (Self::war_remaining_research_cost(g, pid, tech) / science)
                .ceil()
                .max(1.0);
            let build = g.item_cost_for(pid, &Item::Unit { unit: *unit }) / production;
            if research > SOLDIER_RESEARCH_TURNS || build > SOLDIER_BUILD_TURNS {
                continue;
            }
            let value = lift / (research + build + 2.0);
            if pick.as_ref().is_none_or(|(old, old_tech)| {
                value > *old + 1e-9
                    || ((value - old).abs() <= 1e-9 && tech.as_str() < old_tech.as_str())
            }) {
                pick = Some((value, tech));
            }
        }
        // Already on it: nothing to change.
        pick.map(|(_, tech)| tech)
            .filter(|tech| player.research.as_deref() != Some(tech.as_str()))
    }
}

#[cfg(test)]
mod tests;
