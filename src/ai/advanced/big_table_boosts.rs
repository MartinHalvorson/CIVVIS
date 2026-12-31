//! Among ten or more a Science seat pays for the Eurekas and Inspirations it is
//! up to three buildings or units short of (2026-12-30).
//!
//! `science_road_builds.rs` takes only the last step, only for a technology that
//! can be studied next, and never from a city on a district project. At a league
//! table of ten that leaves a Science seat boosted on 30 of 60 technologies: two
//! Broadcast Centers for Satellites, two Biplanes for Advanced Flight, three Tanks
//! for Composites and two Shipyards for Steam Power are each missed by six to
//! eight seats in ten, with a median 7 to 28 turns between the thing it asks for
//! and the technology it pays. Given away, the boosts that ask for something
//! built were worth 8.0 of 100 games there (error 1.0, 400 maps) and those that
//! ask for units 4.3 (1.0).
//!
//! **What it does**, once a turn, for a seat racing for space
//! ([`AdvancedAi::the_space_race_decides`]):
//!
//! 1. It lists the technologies on the road to the launches, and the civics, at
//!    most [`AHEAD`] unknown steps away, whose boost counts a building or a unit it
//!    is at most [`MOST_SHORT`] short of.
//! 2. **Gold first.** Old units that upgrade into the counted one do, when that
//!    fills the count for at most [`GOLD_PRICE`] Gold a point of research saved.
//! 3. **Then cities.** The fastest cities that can make what is missing take it,
//!    when all of it lands in time and costs at most [`PRICE`] Production a point.
//!    An ordinary district project gives way too. At most a third of the cities
//!    work on boosts at once.

use super::{AdvancedAi, StrategicPlan, VictoryTarget};
use crate::game::{Action, Game, Item};
use crate::name::Name;
use crate::reasoning::plain;
use crate::shared_sort::SharedSort;
use crate::think;

/// How many unknown steps before the node, itself not counted, it looks ahead.
const AHEAD: usize = 4;
/// The most of a trigger it sets out to make at once.
const MOST_SHORT: i64 = 3;
/// Production for one point of Science saved. Late Production has little else to
/// buy: a district project turns 100 of it into 15 Science.
const PRICE: f64 = 2.0;
/// Gold for one point of Science saved.
const GOLD_PRICE: f64 = 3.0;
/// Gold an upgrade leaves in the treasury.
const GOLD_KEPT: f64 = 60.0;
/// What a point of Culture is worth to this seat, in points of Science.
const CIVIC_WORTH: f64 = 0.5;
/// The longest build it starts for a boost, in standard turns.
const LONGEST: u32 = 20;

/// A boost within reach: what it asks for, how many are missing, what it saves,
/// and how soon the node could be known.
struct Want {
    node: Name,
    item: Item,
    short: i64,
    worth: f64,
    eta: f64,
    studied: bool,
}

impl AdvancedAi {
    fn earns_boosts_at_a_big_table(&self, g: &Game, pid: usize) -> bool {
        // EXPERIMENT: every other seat, so that a table shows both.
        pid % 2 == 0
            && self.plays_planning_rules()
            && !self.lane_lost
            && self.active_victory_target(g) == Some(VictoryTarget::Science)
            && Self::the_space_race_decides(g, pid)
            && !super::battle_planner::mirrored_board(g, pid)
    }

    /// Turns until `node` could be known if nothing else were studied, or `None`
    /// when more than [`AHEAD`] steps stand before it.
    fn soonest_known(g: &Game, pid: usize, node: Name, techs: bool, rate: f64) -> Option<f64> {
        let player = &g.players[pid];
        let known = |name: &Name| {
            if techs {
                player.techs.contains(name)
            } else {
                player.civics.contains(name)
            }
        };
        let (current, progress) = if techs {
            (player.research.as_deref(), player.research_progress)
        } else {
            (player.civic.as_deref(), player.civic_progress)
        };
        let (mut stack, mut seen, mut left) = (vec![node], Vec::new(), 0.0);
        while let Some(step) = stack.pop() {
            if known(&step) || seen.contains(&step) {
                continue;
            }
            seen.push(step);
            if seen.len() > AHEAD + 1 {
                return None;
            }
            let cost = if techs {
                g.tech_cost(step.as_str())
            } else {
                g.civic_cost(step.as_str())
            };
            left += if current == Some(step.as_str()) {
                (cost - progress).max(0.0)
            } else if Self::boost_in_hand(g, pid, step.as_str(), techs) {
                cost * (1.0 - Self::boost_frac(g, step.as_str(), techs))
            } else {
                cost
            };
            let tree = if techs {
                &g.rules.techs
            } else {
                &g.rules.civics
            };
            if let Some(spec) = tree.get(step.as_str()) {
                stack.extend(spec.requires.iter().copied());
            }
        }
        Some(left / rate.max(1.0))
    }

    /// The boosts within reach, the one that saves most first. `only` keeps those
    /// that count this item.
    fn boosts_within_reach(&self, g: &Game, pid: usize, only: Option<&Item>) -> Vec<Want> {
        let player = &g.players[pid];
        let mut wants = Vec::new();
        for techs in [true, false] {
            let tree = if techs {
                &g.rules.techs
            } else {
                &g.rules.civics
            };
            let mut rate = None;
            for (node, spec) in tree.iter() {
                let Some(boost) = spec.boost.as_ref() else {
                    continue;
                };
                let trigger = boost.trigger.as_str();
                let item = if let Some(building) = trigger.strip_prefix("building:") {
                    Item::Building {
                        building: Name::new(building),
                    }
                } else if let Some(unit) = trigger.strip_prefix("units_of:") {
                    Item::Unit {
                        unit: g.player_unit_replacement(pid, Name::new(unit)),
                    }
                } else {
                    continue;
                };
                if only.is_some_and(|only| !Self::counts_as(g, &item, only)) {
                    continue;
                }
                let done = if techs {
                    player.techs.contains(node)
                } else {
                    player.civics.contains(node)
                };
                if done
                    || Self::boost_in_hand(g, pid, node.as_str(), techs)
                    || techs && !self.leads_to_a_launch(g, node.as_str())
                {
                    continue;
                }
                let (have, need) = g.boost_progress(pid, boost);
                let Some(short) = Game::boost_shortfall(have, need) else {
                    continue;
                };
                if short > MOST_SHORT {
                    continue;
                }
                let rate = *rate.get_or_insert_with(|| Self::research_rate(g, pid, techs));
                let Some(eta) = Self::soonest_known(g, pid, *node, techs, rate) else {
                    continue;
                };
                let (cost, worth) = if techs {
                    (g.tech_cost(node.as_str()), 1.0)
                } else {
                    (g.civic_cost(node.as_str()), CIVIC_WORTH)
                };
                let current = if techs {
                    player.research.as_deref()
                } else {
                    player.civic.as_deref()
                };
                wants.push(Want {
                    node: *node,
                    item,
                    short,
                    worth: worth * cost * Self::boost_frac(g, node.as_str(), techs),
                    eta,
                    studied: current == Some(node.as_str()),
                });
            }
        }
        wants.sort_by_shared(|a, b| b.worth.total_cmp(&a.worth).then(a.node.cmp(&b.node)));
        wants
    }

    fn leads_to_a_launch(&self, g: &Game, tech: &str) -> bool {
        (g.rules.space_race_techs().iter())
            .any(|goal| g.rules.techs.contains_key(*goal) && self.tech_leads_to(g, tech, goal))
    }

    /// Whether `made` counts for a trigger that asks for `item`.
    fn counts_as(g: &Game, item: &Item, made: &Item) -> bool {
        match (item, made) {
            (Item::Building { building }, Item::Building { building: other }) => {
                g.building_is_family(*other, *building)
            }
            (Item::Unit { unit }, Item::Unit { unit: other }) => other == unit,
            _ => false,
        }
    }

    /// Whether the head of a city's queue may wait for a boost.
    fn head_waits_for_a_boost(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        let Some(head) = g.cities[&cid].queue.first() else {
            return true;
        };
        if let Item::Project { project } = head {
            // A district's own project keeps what was put into it.
            return g.rules.projects.get(project).is_some_and(|spec| {
                spec.repeatable && spec.cost_progression_max_pct > 0.0 && spec.district.is_some()
            });
        }
        Self::science_road_head_may_defer(g, pid, cid, head, g.at_war_with_a_major(pid))
            && (Self::near_done_displacer_is_urgent(g, item)
                || !self.near_done_head_holds(g, pid, cid, plan, head))
            && !self.capital_door_defender_holds(g, pid, cid, head)
            && !self.post_peace_defender_holds(g, pid, head)
    }

    /// Whether `item` at the head of `cid` is one of the last a boost within reach
    /// asks for, so that the claims after this one leave it alone.
    pub(super) fn a_boost_keeps_the_queue(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
    ) -> bool {
        if !matches!(item, Item::Building { .. } | Item::Unit { .. })
            || !self.earns_boosts_at_a_big_table(g, pid)
        {
            return false;
        }
        self.boosts_within_reach(g, pid, Some(item))
            .iter()
            .any(|want| {
                let before = g
                    .player_city_ids(pid)
                    .into_iter()
                    .filter(|other| {
                        *other < cid
                            && (g.cities[other].queue.first())
                                .is_some_and(|head| Self::counts_as(g, &want.item, head))
                    })
                    .count() as i64;
                before < want.short
            })
    }

    /// Cities take what a boost within reach still asks for.
    pub(super) fn claim_boosts_at_a_big_table(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.earns_boosts_at_a_big_table(g, pid) {
            return;
        }
        let wants = self.boosts_within_reach(g, pid, None);
        if wants.is_empty() {
            return;
        }
        let cities = g.player_city_ids(pid);
        let mut busy: Vec<u32> = cities
            .iter()
            .copied()
            .filter(|cid| {
                (g.cities[cid].queue.first()).is_some_and(|head| {
                    wants
                        .iter()
                        .any(|want| Self::counts_as(g, &want.item, head))
                })
            })
            .collect();
        let room = cities.len().div_ceil(3);
        let longest = g.standard_duration(LONGEST) as f64;
        for want in &wants {
            let coming = cities
                .iter()
                .filter(|cid| {
                    (g.cities[cid].queue.iter())
                        .any(|queued| Self::counts_as(g, &want.item, queued))
                })
                .count() as i64;
            let missing = (want.short - coming).max(0) as usize;
            if missing == 0 || busy.len() + missing > room {
                continue;
            }
            // The boost is lost once its node is known. One that waits its turn
            // behind others comes later than its own cost says.
            let in_time = if want.studied {
                want.eta - 1.0
            } else {
                1.5 * want.eta + 3.0
            }
            .min(longest);
            let mut offers: Vec<(f64, f64, u32)> = cities
                .iter()
                .copied()
                .filter_map(|cid| {
                    let city = &g.cities[&cid];
                    if busy.contains(&cid)
                        || plan.threatened_city == Some(cid)
                        || city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4
                        || !g.can_produce(pid, cid, &want.item)
                        || self.pillaged_repair_item(g, pid, cid).is_some()
                        || self.paused_district_finish_item(g, pid, cid).is_some()
                        || !self.head_waits_for_a_boost(g, pid, cid, plan, &want.item)
                    {
                        return None;
                    }
                    let cost = (g.item_cost_for_city(pid, cid, &want.item)
                        - g.item_invested_production(cid, &want.item))
                    .max(0.0);
                    let turns = (cost / g.city_yields(cid).production.max(0.5))
                        .ceil()
                        .max(1.0);
                    (turns <= in_time).then_some((turns, cost, cid))
                })
                .collect();
            if offers.len() < missing {
                continue;
            }
            offers.sort_by_shared(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
            offers.truncate(missing);
            let price: f64 = offers.iter().map(|offer| offer.1).sum();
            if price > PRICE * want.worth {
                continue;
            }
            for (turns, cost, cid) in offers {
                let order = Action::Produce {
                    city: cid,
                    item: want.item.clone(),
                };
                if g.apply(pid, &order).is_err() {
                    continue;
                }
                busy.push(cid);
                think!(self.journal(), Cities, Decision,
                    "{} builds for {}'s boost", g.cities[&cid].name, plain(&want.node);
                    "{missing} missing, {cost:.0} Production in {turns:.0} turns; all of it \
                     {price:.0} for {:.0} saved", want.worth);
            }
        }
    }

    /// Old units upgrade into the ones a boost within reach counts.
    pub(super) fn upgrade_into_a_boost(&self, g: &mut Game, pid: usize) {
        if !self.earns_boosts_at_a_big_table(g, pid) {
            return;
        }
        for want in self.boosts_within_reach(g, pid, None) {
            let Item::Unit { unit: counted } = want.item else {
                continue;
            };
            let missing = want.short.max(0) as usize;
            let mut offers: Vec<(f64, u32)> = g
                .player_unit_ids(pid)
                .into_iter()
                .filter_map(|uid| {
                    let (target, gold, _) = g.unit_gold_upgrade_offer(pid, uid)?;
                    (target == counted).then_some((gold, uid))
                })
                .collect();
            if offers.len() < missing {
                continue;
            }
            offers.sort_by_shared(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            offers.truncate(missing);
            let bill: f64 = offers.iter().map(|offer| offer.0).sum();
            if bill > GOLD_PRICE * want.worth || g.players[pid].gold - bill < GOLD_KEPT {
                continue;
            }
            for (gold, uid) in offers {
                if g.apply(pid, &Action::UpgradeUnit { unit: uid }).is_ok() {
                    think!(self.journal(), Research, Decision,
                        "A unit upgrades for {}'s boost", plain(&want.node);
                        "{gold:.0} Gold of {bill:.0} for {:.0} saved", want.worth);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
