//! `science-road-earns-its-eurekas`: a Science seat orders the technologies on
//! its road to Rocketry by when their Eurekas land, and takes first the civic
//! that is a near road technology's Eureka.
//!
//! **Why (38 live Deity Science-lane games, 2026-11-23..28; 35 reached
//! Rocketry).** Every technology in Rocketry's prerequisite closure (35, 32
//! of them with a boost) is researched before Rocketry whatever the order, so
//! the order only decides which Eurekas land in time: a boost pays 40% of its
//! technology, but the host credits it only while the technology is
//! unfinished (`HasBoostBeenTriggered` is reported for unresearched
//! technologies only). A median 22 of the 32 were finished without it, and
//! most road triggers were met a few turns AFTER the technology finished:
//! Scientific Theory's The Enlightenment in 16 of its 21 misses (11 within 5
//! turns), Banking's Guilds in 9 of 11, Stirrups' Feudalism in 8 of 10,
//! Mathematics' third district kind in 23 of 24, Apprenticeship's third Mine
//! in 17 of 20, Military Engineering's Aqueduct in 20 of 20, Economics' second
//! Bank in 19 of 31. When the technology was started, two to four other road
//! technologies were researchable (median), so it could have waited at no
//! cost. Measured at the decision board: The Enlightenment was already in
//! progress at Scientific Theory's start in 6 of its 21 misses and open (not
//! chosen) in 8 more; Guilds open in 7 of Banking's 11, Feudalism in 8 of
//! Stirrups' 10. Priced at the Rocketry turn (40% of the host's cost over the
//! seat's science there), Scientific Theory's boost is 1.2 turns, Banking's
//! 0.8, Stirrups' 0.5, Economics' 1.4.
//!
//! **What the gene does**, for an active Science target before Rocketry:
//!
//! 1. **Order.** On the Rocketry beeline (and the lane's Chemistry and
//!    foundation goals on the road to it), a step whose Eureka is visibly
//!    coming inside [`SCIENCE_ROAD_HORIZON`] standard turns
//!    ([`AdvancedAi::science_road_eureka_eta`]) and would land no more than a
//!    turn before the step finishes ([`SCIENCE_ROAD_LANDING_MARGIN`]) waits; another step with nothing to wait for goes
//!    first, in the beeline's own order. When every step waits, the one whose
//!    trigger lands soonest goes first. "Visibly coming" is: the trigger civic
//!    in progress, or open and about to be taken (part 2); the last of a
//!    building, district or unit count at the head of an owned queue (the
//!    `remaining`-th fastest when more are short); a third district kind at a
//!    queue head; and an improvement count one or two short with Builders out
//!    and a legal tile for each. A Great Scientist, a kill, a contact, an
//!    alliance, a wonder or a National Park is never waited for.
//! 2. **Civics.** On the civic beeline, a step that is the Eureka of a near
//!    road technology (unknown, its boost not in hand, researchable now or
//!    once the research in progress lands) goes first, the one whose Eureka
//!    is worth most, unless its own Inspiration is still ours to earn
//!    (`civic-awaits-its-inspiration` would hold it). The Enlightenment
//!    (inspired by three Great People) is the case the logs show; Feudalism
//!    and Guilds go first only once their Farms or Markets stand.
//!
//! Both are re-orderings of steps the goal pays for anyway, so neither goal
//! can arrive later. Off, nothing changes. Grep the journal for
//! `science-road-earns-its-eurekas:`.

use super::{AdvancedAi, GrandStrategy, VictoryTarget};
use crate::game::{Game, Item};
use crate::name::Name;
use crate::reasoning::plain;
use crate::shared_sort::SharedSort;
use crate::think;

/// The technology whose prerequisite closure is the road. Research past it is
/// the launch lane's (`science_endgame.rs`).
pub(super) const SCIENCE_ROAD_GOAL: &str = "rocketry";

/// The furthest a Eureka may be, in standard turns, and still hold its
/// technology back: 12 Online turns, about the time two or three road
/// technologies take (a median 2 to 4 Online turns each at t60-t130), and the
/// time The Enlightenment (360 Online Culture) takes at the seat's 35-55
/// Culture a turn when it is taken next.
pub(super) const SCIENCE_ROAD_HORIZON: u32 = 24;
/// Extended standard-turn Eureka horizon for Babylon (`enuma_anu_enlil`),
/// whose `-50%` city Science makes hard-researching an unboosted tech whose
/// Eureka is already queued on the board twice as wasteful.
const BABYLON_EUREKA_HORIZON: u32 = 40;
/// Wider landing margin for Babylon so partial beakers are not burned right
/// before a queued Eureka completes the technology.
const BABYLON_LANDING_MARGIN: f64 = 6.0;

/// A Eureka landing on the turn its technology finishes is lost (the host
/// completes the research first: civvis-t7-20261125T052420Z finished
/// Scientific Theory and The Enlightenment both at t95), and the landing turn
/// is read off our own estimates (the model's civic cost, the city yields), so
/// a step waits for a Eureka read as landing up to this many turns before it
/// would finish. Waiting one turn too many only reorders the road.
pub(super) const SCIENCE_ROAD_LANDING_MARGIN: f64 = 1.0;

/// An improvement count is waited for only this many short: Apprenticeship's
/// third Mine stood 3 to 31 turns after the technology in 17 of 20 misses,
/// and a Builder lays one a turn.
pub(super) const SCIENCE_ROAD_IMPROVEMENTS_SHORT: i64 = 2;

impl AdvancedAi {
    /// On, an active Science target (or adaptive Science seat on large
    /// No-Barbarians planning boards), the lane still open, Rocketry unknown.
    pub(super) fn science_road_active(&self, g: &Game, pid: usize) -> bool {
        let babylon_kit = self.plays_planning_rules()
            && g.has_ability(pid, "enuma_anu_enlil")
            && self.active_victory_target(g) != Some(VictoryTarget::Religion);
        let large_nobarb = self.large_no_barbarians_planning_game(g);
        let target = self.active_victory_target(g);
        let eligible_lane = babylon_kit
            || target == Some(VictoryTarget::Science)
            || (large_nobarb
                && target.is_none()
                && (self.science_drive_active()
                    || self
                        .plan
                        .as_ref()
                        .is_some_and(|plan| plan.strategy == GrandStrategy::Science)));
        (self.science_road_earns_its_eurekas || large_nobarb || babylon_kit)
            && !self.lane_lost
            && eligible_lane
            && !g.players[pid].techs.contains(&crate::name!("rocketry"))
    }

    /// Is `tech` on the road to Rocketry (Rocketry included)?
    pub(super) fn science_road_tech(&self, g: &Game, tech: &str) -> bool {
        g.rules.techs.contains_key(tech) && self.tech_leads_to(g, tech, SCIENCE_ROAD_GOAL)
    }

    /// Live turns to finish `tech` from what is left of it, at today's Science.
    /// The host's own quote when the export carried one (it includes partial
    /// research and an earned boost); the printed cost otherwise.
    pub(super) fn science_road_finish_turns(g: &Game, pid: usize, tech: &str) -> f64 {
        let player = &g.players[pid];
        let left = g
            .host_remaining_research_cost(pid, Name::new(tech))
            .unwrap_or_else(|| {
                if player.research.as_deref() == Some(tech) {
                    (g.tech_cost(tech) - player.research_progress).max(0.0)
                } else if Self::boost_in_hand(g, pid, tech, true) {
                    g.tech_cost(tech) * (1.0 - Self::boost_frac(g, tech, true))
                } else {
                    g.tech_cost(tech)
                }
            });
        (left / Self::research_rate(g, pid, true)).ceil().max(1.0)
    }

    /// Live turns to finish `civic` at today's Culture, from its progress when
    /// it is the civic in progress.
    fn science_road_civic_turns(g: &Game, pid: usize, civic: &str) -> f64 {
        let player = &g.players[pid];
        let progress = if player.civic.as_deref() == Some(civic) {
            player.civic_progress
        } else {
            0.0
        };
        ((g.civic_cost(civic) - progress).max(0.0) / Self::research_rate(g, pid, false))
            .ceil()
            .max(1.0)
    }

    /// Live turns until `tech`'s Eureka lands, with its trigger, when our own
    /// play is visibly bringing it inside [`SCIENCE_ROAD_HORIZON`]. `None` for
    /// a technology with no boost, one in hand, or a trigger nothing in hand
    /// advances. See the module.
    pub(super) fn science_road_eureka_eta(
        &self,
        g: &Game,
        pid: usize,
        tech: &str,
    ) -> Option<(f64, String)> {
        let boost = g.rules.techs.get(tech)?.boost.as_ref()?;
        if Self::boost_in_hand(g, pid, tech, true)
            || g.players[pid].techs.contains(&Name::new(tech))
        {
            return None;
        }
        // One memo for the whole sweep; see `Game::query_memo`.
        let _memo = g.query_memo();
        let trigger = boost.trigger.as_str();
        let eta = if let Some(civic) = trigger.strip_prefix("civic:") {
            self.science_road_civic_eta(g, pid, civic)
        } else {
            let (have, need) = g.boost_progress(pid, boost);
            let remaining = Game::boost_shortfall(have, need)?;
            Self::science_road_count_eta(g, pid, trigger, remaining)
        }?;
        let horizon = if self.plays_planning_rules() && g.has_ability(pid, "enuma_anu_enlil") {
            BABYLON_EUREKA_HORIZON
        } else {
            SCIENCE_ROAD_HORIZON
        };
        (eta <= g.standard_duration(horizon) as f64)
            .then(|| (eta, trigger.replace(['_', ':'], " ")))
    }

    /// Live turns until `civic` is adopted: from its progress when in
    /// research; when it is open now, or opening when the civic in progress
    /// lands, and part 2 would take it next, after the civic in progress.
    fn science_road_civic_eta(&self, g: &Game, pid: usize, civic: &str) -> Option<f64> {
        let player = &g.players[pid];
        let spec = g.rules.civics.get(civic)?;
        if player.civics.contains(&Name::new(civic)) {
            return None;
        }
        if player.civic.as_deref() == Some(civic) {
            return Some(Self::science_road_civic_turns(g, pid, civic));
        }
        let opening = spec.requires.iter().all(|req| {
            player.civics.contains(req) || player.civic.as_deref() == Some(req.as_str())
        });
        if !opening || Self::civic_inspiration_pending(g, pid, civic) {
            return None;
        }
        let current = player
            .civic
            .as_deref()
            .filter(|current| g.rules.civics.contains_key(*current))
            .map_or(0.0, |current| {
                Self::science_road_civic_turns(g, pid, current)
            });
        Some(current + Self::science_road_civic_turns(g, pid, civic))
    }

    /// Live turns until a counted trigger is `remaining` short no more, when
    /// the queues or the Builders in hand are visibly closing it.
    fn science_road_count_eta(g: &Game, pid: usize, trigger: &str, remaining: i64) -> Option<f64> {
        if trigger == "specialty_districts" {
            if remaining != 1 {
                return None;
            }
            let owned: Vec<Name> = g
                .player_city_ids(pid)
                .into_iter()
                .flat_map(|cid| g.cities[&cid].districts.keys().copied().collect::<Vec<_>>())
                .map(|district| g.district_family(district))
                .collect();
            return Self::road_queue_turns(g, pid, 1, |item| {
                matches!(item, Item::District { district, .. } if {
                    let family = g.district_family(*district);
                    !owned.contains(&family)
                        && g.rules
                            .districts
                            .get(family.as_str())
                            .is_some_and(|spec| spec.specialty)
                })
            });
        }
        if let Some(unit) = trigger.strip_prefix("units_of:") {
            return Self::road_queue_turns(
                g,
                pid,
                remaining,
                |item| matches!(item, Item::Unit { unit: queued } if *queued == unit),
            );
        }
        if let Some(building) = trigger.strip_prefix("building:") {
            return Self::road_queue_turns(g, pid, remaining, |item| {
                matches!(item, Item::Building { building: queued }
                    if *queued == building || g.building_is_family(*queued, Name::new(building)))
            });
        }
        if let Some(family) = trigger.strip_prefix("district:") {
            return Self::road_queue_turns(
                g,
                pid,
                remaining,
                |item| matches!(item, Item::District { district, .. } if g.district_family(*district) == family),
            );
        }
        let improvement = trigger
            .strip_prefix("improvement:")
            .map(|imp| (imp, false))
            .or_else(|| {
                trigger
                    .strip_prefix("improvement_on_resource:")
                    .map(|imp| (imp, true))
            });
        let (improvement, on_resource) = improvement?;
        if remaining > SCIENCE_ROAD_IMPROVEMENTS_SHORT {
            return None;
        }
        let crews = g
            .units
            .values()
            .filter(|unit| unit.owner == pid && unit.kind == "builder" && unit.charges > 0)
            .count() as i64;
        if crews == 0 || Self::science_road_sites(g, pid, improvement, on_resource) < remaining {
            return None;
        }
        Some((remaining as f64 / crews as f64).ceil() + 1.0)
    }

    /// Owned tiles where a Builder may lay `improvement` now (on a resource
    /// when `on_resource`).
    pub(super) fn science_road_sites(
        g: &Game,
        pid: usize,
        improvement: &str,
        on_resource: bool,
    ) -> i64 {
        let only = [Name::new(improvement)];
        g.cities
            .values()
            .filter(|city| city.owner == pid)
            .flat_map(|city| city.owned_tiles.iter())
            .filter(|pos| {
                g.map.get(**pos).is_some_and(|tile| {
                    tile.improvement.is_none() && (!on_resource || tile.resource.is_some())
                }) && !g
                    .valid_improvements_among(pid, **pos, Some(&only))
                    .is_empty()
            })
            .count() as i64
    }

    /// Turns until `count` of our cities finish a queue head `wanted` names,
    /// read from the host's own count when the export carried it.
    pub(super) fn road_queue_turns(
        g: &Game,
        pid: usize,
        count: i64,
        wanted: impl Fn(&Item) -> bool,
    ) -> Option<f64> {
        let mut turns: Vec<f64> = g
            .player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| {
                let item = g.cities[&cid].queue.first()?;
                if !wanted(item) {
                    return None;
                }
                let turns = g.host_production_turns(cid, item).unwrap_or_else(|| {
                    (g.item_cost_for_city(pid, cid, item) - g.item_invested_production(cid, item))
                        .max(0.0)
                        / g.city_yields(cid).production.max(0.5)
                });
                Some(turns.ceil().max(1.0))
            })
            .collect();
        turns.sort_by_shared(f64::total_cmp);
        usize::try_from(count)
            .ok()
            .filter(|count| *count >= 1)
            .and_then(|count| turns.get(count - 1).copied())
    }

    /// Does `tech` wait: its Eureka lands inside the horizon, no earlier than
    /// [`SCIENCE_ROAD_LANDING_MARGIN`] turns before the turn it would finish
    /// if taken now? The landing turn and the trigger.
    pub(super) fn science_road_waits(
        &self,
        g: &Game,
        pid: usize,
        tech: &str,
    ) -> Option<(f64, String)> {
        let (eta, trigger) = self.science_road_eureka_eta(g, pid, tech)?;
        let margin = if self.plays_planning_rules() && g.has_ability(pid, "enuma_anu_enlil") {
            BABYLON_LANDING_MARGIN
        } else {
            SCIENCE_ROAD_LANDING_MARGIN
        };
        (eta + margin >= Self::science_road_finish_turns(g, pid, tech)).then_some((eta, trigger))
    }

    /// Part 1: the technology to research instead of `pick` on the beeline
    /// toward `goal`, or `pick` itself. Only a beeline toward a technology of
    /// the road (Rocketry itself, or the lane's Chemistry and foundation goals
    /// on the way to it) of an active seat is touched: every step toward such
    /// a goal is a step of the road, so waiting costs the road nothing. The
    /// caller passes no goal for the defence, war and luxury arms (Masonry for
    /// the capital's walls is a road technology too, and must not wait for a
    /// Quarry), and leaves out a pick the beeline did not choose (the
    /// milestone or a named production step), which stands.
    pub(super) fn science_road_tech_step(
        &self,
        g: &Game,
        pid: usize,
        available: &[Name],
        goal_pick: Option<Name>,
        forced_goal: Option<&str>,
        strategy: GrandStrategy,
    ) -> Option<Name> {
        let (Some(pick), Some(goal)) = (goal_pick, forced_goal) else {
            return goal_pick;
        };
        if !self.science_road_tech(g, goal) || !self.science_road_active(g, pid) {
            return goal_pick;
        }
        Some(
            self.science_road_pick(g, pid, available, &pick, goal, strategy)
                .unwrap_or(pick),
        )
    }

    /// The technology to research instead of `pick`, or `None` to keep it.
    fn science_road_pick(
        &self,
        g: &Game,
        pid: usize,
        available: &[Name],
        pick: &Name,
        goal: &str,
        strategy: GrandStrategy,
    ) -> Option<Name> {
        let (pick_eta, trigger) = self.science_road_waits(g, pid, pick.as_str())?;
        let steps: Vec<Name> = available
            .iter()
            .filter(|tech| *tech != pick && self.tech_leads_to(g, tech, goal))
            .cloned()
            .collect();
        let free: Vec<Name> = steps
            .iter()
            .filter(|tech| self.science_road_waits(g, pid, tech.as_str()).is_none())
            .cloned()
            .collect();
        let first = if self.beeline_orders_by_value {
            self.beeline_step(g, pid, strategy, &free, true)
        } else {
            free.into_iter().min_by(|a, b| {
                self.beeline_step_cost(g, a.as_str(), true)
                    .total_cmp(&self.beeline_step_cost(g, b.as_str(), true))
                    .then(a.cmp(b))
            })
        };
        let (choice, why) = match first {
            Some(choice) => (choice, "has nothing to wait for".to_string()),
            None => {
                let (eta, choice) = steps
                    .iter()
                    .filter_map(|tech| {
                        self.science_road_waits(g, pid, tech.as_str())
                            .map(|(eta, _)| (eta, *tech))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)))?;
                if eta >= pick_eta {
                    return None;
                }
                (
                    choice,
                    format!("its own Eureka lands sooner, in about {eta:.0}"),
                )
            }
        };
        think!(self.journal(), Research, Decision,
            "Researching {} before {}", plain(&choice), plain(pick);
            "science-road-earns-its-eurekas: both lead to {}; {}'s Eureka ({}) lands in about \
             {:.0} turns, no more than a turn before it would finish if taken now; {} {}",
            plain(goal), plain(pick), trigger, pick_eta, plain(&choice), why);
        Some(choice)
    }

    /// Is `tech` a near road technology for part 2: on the road, unknown, its
    /// boost not in hand, and researchable now or once the research in
    /// progress lands (or in research itself)?
    pub(super) fn science_road_tech_near(&self, g: &Game, pid: usize, tech: &str) -> bool {
        let player = &g.players[pid];
        let Some(spec) = g.rules.techs.get(tech) else {
            return false;
        };
        if player.techs.contains(&Name::new(tech))
            || Self::boost_in_hand(g, pid, tech, true)
            || !self.science_road_tech(g, tech)
        {
            return false;
        }
        player.research.as_deref() == Some(tech)
            || spec.requires.iter().all(|req| {
                player.techs.contains(req) || player.research.as_deref() == Some(req.as_str())
            })
    }

    /// Part 2: the civic to adopt instead of the civic beeline's `goal_pick`
    /// toward `forced_goal`, or `goal_pick` itself. See the module.
    pub(super) fn science_road_civic_first(
        &self,
        g: &Game,
        pid: usize,
        available: &[Name],
        goal_pick: Option<Name>,
        forced_goal: Option<&str>,
    ) -> Option<Name> {
        let (Some(pick), Some(goal)) = (goal_pick, forced_goal) else {
            return goal_pick;
        };
        if !self.science_road_active(g, pid) {
            return goal_pick;
        }
        let best = available
            .iter()
            .filter(|civic| self.civic_leads_to(g, civic, goal))
            .filter(|civic| !Self::civic_inspiration_pending(g, pid, civic.as_str()))
            .filter_map(|civic| {
                let trigger = format!("civic:{civic}");
                g.rules
                    .techs
                    .iter()
                    .filter(|(tech, spec)| {
                        spec.boost
                            .as_ref()
                            .is_some_and(|boost| boost.trigger == trigger)
                            && self.science_road_tech_near(g, pid, tech.as_str())
                    })
                    .map(|(tech, _)| {
                        (
                            Self::boost_frac(g, tech.as_str(), true) * g.tech_cost(tech.as_str()),
                            *tech,
                        )
                    })
                    .max_by(|a, b| a.0.total_cmp(&b.0).then_with(|| b.1.cmp(&a.1)))
                    .map(|(beakers, tech)| (beakers, tech, *civic))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0).then_with(|| b.2.cmp(&a.2)));
        let Some((beakers, tech, civic)) = best else {
            return goal_pick;
        };
        if civic != pick {
            think!(self.journal(), Research, Decision,
                "Adopting {} before {}", plain(&civic), plain(&pick);
                "science-road-earns-its-eurekas: both lead to {}; {} is the Eureka of {} \
                 ({:.0} science), which the road to Rocketry researches next",
                plain(goal), plain(&civic), plain(&tech), beakers);
        }
        Some(civic)
    }
}

#[cfg(test)]
mod tests;
