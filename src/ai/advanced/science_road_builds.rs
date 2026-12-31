//! `science-road-builds-its-eurekas`: a Science seat lays the last Mines,
//! Quarry or Pasture and builds the last Bank, Workshop, Water Mill,
//! Crossbowman or Galley a near technology of its road to Rocketry is
//! waiting on, when that costs less than the science the Eureka saves.
//!
//! **Why (38 live Deity Science-lane games, 2026-11-23..28).** Of the 32 road
//! technologies with a boost a median 22 finished without it.
//! `science-road-earns-its-eurekas` holds a technology back while its trigger
//! is visibly coming; this makes the cheap ones come. Each road Eureka was
//! read at the boards of the 15 turns before its technology started, for the
//! games that missed it, with the trigger from the installed
//! `DebugGameplay.sqlite` `Boosts` table and the cheapest city's quote for the
//! last step (Online production; beakers = 40% of the host's cost; turns = at
//! the seat's science at Rocketry):
//!
//! | technology | trigger | one step short (games) | last step | beakers / production | turns at Rocketry |
//! |---|---|---:|---|---:|---:|
//! | Economics | 2 Banks | 5 | Bank, 4 turns | 1.8 | 1.7 each |
//! | Metal Casting | 2 Crossbowmen | 6 | Crossbowman, 2 turns | 2.9 | 1.0 each |
//! | Industrialization | 2 Workshops | 2 | Workshop, 6 turns | 2.3 | 1.3 each |
//! | Shipbuilding | 2 Galleys | 6 | Galley, 2 turns | 1.5 | 0.2 each |
//! | Construction | a Water Mill | 5 | Water Mill, 3 turns | 1.2 | 0.3 each |
//! | Apprenticeship | 3 Mines | 6 (20 missed) | a Builder charge | - | 0.4 each |
//! | Horseback Riding | a Pasture | 10 | a Builder charge | - | 0.15 each |
//! | Masonry | a Quarry | 12 | a Builder charge | - | 0.1 each |
//! | Cartography, Military Engineering | 2 Harbors, an Aqueduct | 6, 7 | a district | 1.7 | 0.8, 0.5 |
//! | Mathematics | 3 district kinds | 22 | a district, 4 turns | 0.8 | 0.3 |
//!
//! Districts are not claimed here (they need a site; the Aqueduct is
//! `housing-cap-builds-the-aqueduct`'s, and Mathematics' third district costs
//! more than its boost); `science-road-earns-its-eurekas` waits for one already
//! at a queue head. Steam Power's Shipyards, Sanitation's Neighborhoods,
//! Flight's wonder, Radio's National Park, Chemistry's level-2 alliance and
//! Replaceable Parts' Line Infantry are the expensive ones and are left alone.
//!
//! **What the gene does**, for an active Science target before Rocketry. A
//! road technology is *near* while it is in research, or researchable now or
//! once the research in progress lands, and its boost is not in hand.
//!
//! 1. **Builders.** A Builder job that lays the improvement a near road
//!    technology counts (a Mine for Apprenticeship, a Quarry on its resource
//!    for Masonry, a Pasture for Horseback Riding, a Lumber Mill for Mass
//!    Production) earns [`SCIENCE_ROAD_IMPROVEMENT_PREMIUM`] while the empire
//!    is short of it and holds at least as many Builder charges as it is
//!    short. `eureka-chasing-builder-2` pays only for the technology in
//!    research; on this seat the research slot holds a road technology for
//!    two or three turns, which no Builder walk fits.
//! 2. **The last building or unit.** When a near road technology counts
//!    buildings or units and the empire is exactly one short (queued ones
//!    included), the fastest city that can make it inside
//!    [`super::science_road_eurekas::SCIENCE_ROAD_HORIZON`], for less
//!    production than the boost's science and before the technology would
//!    finish if it is in research, claims it over a deferrable queue head
//!    (the Theater claim's rule, and never a Campus district or building).
//!
//! Off, nothing changes. Grep the journal for `science-road-builds-its-eurekas:`.

use super::science_road_eurekas::SCIENCE_ROAD_HORIZON;
use super::{AdvancedAi, GrandStrategy, StrategicPlan, VictoryTarget};
use crate::game::{Action, Game, Item};
use crate::name::Name;
use crate::reasoning::plain;
use crate::think;
use crate::Pos;

/// The premium on a Builder job that lays a near road technology's counted
/// improvement: above any ordinary tile improvement and a luxury connection
/// (14), below a strategic deposit (30) in `improvement_value_with_appeal`;
/// the same as `culture-road-builds-its-triggers`' Farm.
pub(super) const SCIENCE_ROAD_IMPROVEMENT_PREMIUM: f64 = 20.0;

#[derive(Clone, Copy)]
enum BuilderBoostTrigger {
    Improvement(Name),
    ImprovementOnResource(Name),
    ImproveResource(Name),
}

struct ScienceRoadBoostEntry {
    tech: Name,
    trigger: BuilderBoostTrigger,
}

struct ScienceRoadBoostCache {
    builder_entries: Box<[ScienceRoadBoostEntry]>,
}

impl ScienceRoadBoostCache {
    fn build(rules: &crate::rules::Rules) -> Self {
        let mut builder_entries = Vec::new();
        for (&tech, spec) in &rules.techs {
            let Some(boost) = spec.boost.as_ref() else {
                continue;
            };
            let trigger = if let Some(named) = boost.trigger.strip_prefix("improvement:") {
                BuilderBoostTrigger::Improvement(Name::new(named))
            } else if let Some(named) = boost.trigger.strip_prefix("improvement_on_resource:") {
                BuilderBoostTrigger::ImprovementOnResource(Name::new(named))
            } else if let Some(wanted) = boost.trigger.strip_prefix("improve_resource:") {
                BuilderBoostTrigger::ImproveResource(Name::new(wanted))
            } else {
                continue;
            };
            builder_entries.push(ScienceRoadBoostEntry { tech, trigger });
        }
        Self {
            builder_entries: builder_entries.into_boxed_slice(),
        }
    }
}

#[inline]
fn with_science_road_boost_cache<R>(
    rules: &crate::rules::Rules,
    f: impl FnOnce(Option<&ScienceRoadBoostCache>) -> R,
) -> R {
    let cache = rules
        .science_road_boost_cache
        .get_or_init(|| ScienceRoadBoostCache::build(rules));
    f(Some(cache))
}

impl AdvancedAi {
    fn science_road_builds_lane_ok(
        &self,
        g: &Game,
        pid: usize,
        plan: Option<&StrategicPlan>,
    ) -> bool {
        if self.lane_lost || !g.victory_conditions.science {
            return false;
        }
        self.active_victory_target(g) == Some(VictoryTarget::Science)
            || self.science_endgame_lane_committed(g, pid)
            || (self.active_victory_target(g).is_none()
                && plan
                    .or(self.plan.as_ref())
                    .is_some_and(|p| p.strategy == GrandStrategy::Science))
    }

    fn science_launch_road_tech(&self, g: &Game, tech: &str) -> bool {
        g.rules.techs.contains_key(tech)
            && (g.rules.space_race_techs().iter())
                .any(|goal| g.rules.techs.contains_key(*goal) && self.tech_leads_to(g, tech, goal))
    }

    fn science_launch_road_tech_near(&self, g: &Game, pid: usize, tech: &str) -> bool {
        let player = &g.players[pid];
        let Some(spec) = g.rules.techs.get(tech) else {
            return false;
        };
        if player.techs.contains(&Name::new(tech))
            || Self::boost_in_hand(g, pid, tech, true)
            || !self.science_launch_road_tech(g, tech)
        {
            return false;
        }
        player.research.as_deref() == Some(tech)
            || spec.requires.iter().all(|req| {
                player.techs.contains(req) || player.research.as_deref() == Some(req.as_str())
            })
    }

    /// On, an active Science target, the lane still open, Rocketry unknown.
    pub(super) fn science_road_builds_active(&self, g: &Game, pid: usize) -> bool {
        self.science_road_builds_its_eurekas
            && !self.lane_lost
            && self.active_victory_target(g) == Some(VictoryTarget::Science)
            && !g.players[pid].techs.contains(&crate::name!("rocketry"))
    }

    /// The near road technologies whose trigger `wanted` accepts, with how
    /// many of it the empire is still short.
    fn science_road_build_shortfall(
        &self,
        g: &Game,
        pid: usize,
        extended_launch: bool,
        wanted: impl Fn(&str) -> bool,
    ) -> Vec<(Name, String, i64)> {
        g.rules
            .techs
            .iter()
            .filter_map(|(tech, spec)| {
                let boost = spec.boost.as_ref()?;
                if !wanted(boost.trigger.as_str()) {
                    return None;
                }
                let near = if extended_launch {
                    self.science_launch_road_tech_near(g, pid, tech.as_str())
                } else {
                    self.science_road_tech_near(g, pid, tech.as_str())
                };
                if !near {
                    return None;
                }
                let (have, need) = g.boost_progress(pid, boost);
                let short = Game::boost_shortfall(have, need)?;
                Some((*tech, boost.trigger.clone(), short))
            })
            .collect()
    }

    /// Part 1: the premium on a Builder job laying `improvement` at `pos`.
    /// Zero with the gene off on the legacy controller.
    pub(super) fn science_road_builder_premium(
        &self,
        g: &Game,
        pos: Pos,
        improvement: &str,
    ) -> f64 {
        if !self.science_road_builds_its_eurekas && !self.plays_planning_rules() {
            return 0.0;
        }
        let Some(tile) = g.map.get(pos) else {
            return 0.0;
        };
        let Some(pid) = tile
            .owner_city
            .and_then(|cid| g.cities.get(&cid))
            .map(|city| city.owner)
        else {
            return 0.0;
        };
        let ext = self.plays_planning_rules();
        if !self.science_road_builds_active(g, pid)
            && !(ext && self.science_road_builds_lane_ok(g, pid, None))
        {
            return 0.0;
        }
        let resource = tile.resource;
        let resource_str = resource.map(Name::as_str);
        let imp_name = Name::new(improvement);
        let short = with_science_road_boost_cache(&g.rules, |cache| {
            let mut max_short: Option<i64> = None;
            if let Some(cache) = cache {
                for entry in &cache.builder_entries {
                    let matched = match entry.trigger {
                        BuilderBoostTrigger::Improvement(named) => named == imp_name,
                        BuilderBoostTrigger::ImprovementOnResource(named) => {
                            named == imp_name && resource.is_some()
                        }
                        BuilderBoostTrigger::ImproveResource(wanted) => {
                            resource == Some(wanted)
                                && Self::improvement_connects(g, improvement, wanted.as_str())
                        }
                    };
                    let near = if ext {
                        self.science_launch_road_tech_near(g, pid, entry.tech.as_str())
                    } else {
                        self.science_road_tech_near(g, pid, entry.tech.as_str())
                    };
                    if !matched || !near {
                        continue;
                    }
                    let Some(boost) = g
                        .rules
                        .techs
                        .get_interned(entry.tech)
                        .and_then(|spec| spec.boost.as_ref())
                    else {
                        continue;
                    };
                    let (have, need) = g.boost_progress(pid, boost);
                    if let Some(short) = Game::boost_shortfall(have, need) {
                        max_short = Some(max_short.map_or(short, |prev| prev.max(short)));
                    }
                }
            } else {
                for (tech, spec) in &g.rules.techs {
                    let Some(boost) = spec.boost.as_ref() else {
                        continue;
                    };
                    let trigger = boost.trigger.as_str();
                    let matched = if let Some(named) = trigger.strip_prefix("improvement:") {
                        named == improvement
                    } else if let Some(named) = trigger.strip_prefix("improvement_on_resource:") {
                        named == improvement && resource_str.is_some()
                    } else if let Some(wanted) = trigger.strip_prefix("improve_resource:") {
                        resource_str == Some(wanted)
                            && Self::improvement_connects(g, improvement, wanted)
                    } else {
                        false
                    };
                    let near = if ext {
                        self.science_launch_road_tech_near(g, pid, tech.as_str())
                    } else {
                        self.science_road_tech_near(g, pid, tech.as_str())
                    };
                    if !matched || !near {
                        continue;
                    }
                    let (have, need) = g.boost_progress(pid, boost);
                    if let Some(short) = Game::boost_shortfall(have, need) {
                        max_short = Some(max_short.map_or(short, |prev| prev.max(short)));
                    }
                }
            }
            max_short
        });
        let Some(short) = short else {
            return 0.0;
        };
        let charges: i64 = g
            .units
            .values()
            .filter(|unit| unit.owner == pid && unit.kind == "builder")
            .map(|unit| i64::from(unit.charges.max(0)))
            .sum();
        if charges >= short {
            SCIENCE_ROAD_IMPROVEMENT_PREMIUM
        } else {
            0.0
        }
    }

    /// A queue head part 2 never displaces: what the Theater claim would keep,
    /// and anything of the Campus, Spaceport, Government Plaza, or Power Plant
    /// chain.
    pub(super) fn science_road_head_may_defer(
        g: &Game,
        pid: usize,
        cid: u32,
        head: &Item,
        at_major_war: bool,
    ) -> bool {
        let protected_family = |family: Name| {
            family == crate::name!("campus")
                || family == crate::name!("spaceport")
                || family == crate::name!("government_plaza")
        };
        let protected = match head {
            Item::District { district, .. } => protected_family(g.district_family(*district)),
            Item::Building { building } => {
                building.as_str().contains("power_plant")
                    || g.rules
                        .buildings
                        .get(building)
                        .and_then(|spec| spec.district)
                        .is_some_and(|district| protected_family(g.district_family(district)))
            }
            Item::Project { project } => g.rules.projects.get(project).is_some_and(|spec| {
                spec.district
                    .is_some_and(|district| g.district_family(district) == "spaceport")
            }),
            _ => false,
        };
        !protected && Self::culture_theater_may_defer(g, pid, cid, head, at_major_war)
    }

    /// Whether `item` at the head of `cid` is an active last-step Science-road
    /// Eureka build that earlier production claims (`claim_campus_building`,
    /// `claim_bound_granaries`) should let finish instead of evicting on the
    /// next frame.
    ///
    /// Live Game 3 (`p1` Timbuktu, t116–118): `claim_science_road_builds`
    /// queued a 3-turn Archer for Machinery's Eureka (`64` Science saved), and
    /// `claim_campus_building` immediately displaced it on the next frame for
    /// an 18-turn University, ping-ponging with `near-done-work-finishes` until
    /// Machinery finished unboosted.
    ///
    /// Exact no-op on `AdvancedAi::legacy()` and frozen rival chairs.
    pub(super) fn science_road_build_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        if self.rival_rules_frozen {
            return false;
        }
        if plan.threatened_city != Some(cid) && self.a_boost_keeps_the_queue(g, pid, cid, item) {
            return true;
        }
        let ext = self.plays_planning_rules();
        if !self.science_road_builds_active(g, pid)
            && !(ext && self.science_road_builds_lane_ok(g, pid, Some(plan)))
        {
            return false;
        }
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if city.owner != pid
            || plan.threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
            || !g.can_produce(pid, cid, item)
        {
            return false;
        }
        let horizon = g.standard_duration(SCIENCE_ROAD_HORIZON) as f64;
        let wants = self.science_road_build_shortfall(g, pid, ext, |trigger| {
            trigger.starts_with("building:") || trigger.starts_with("units_of:")
        });
        let cost =
            (g.item_cost_for_city(pid, cid, item) - g.item_invested_production(cid, item)).max(0.0);
        let turns = g
            .host_production_turns(cid, item)
            .unwrap_or_else(|| cost / g.city_yields(cid).production.max(0.5))
            .ceil()
            .max(1.0);
        if turns > horizon {
            return false;
        }
        for (tech, trigger, short) in wants {
            if short != 1 {
                continue;
            }
            let matches_item = if let Some(building) = trigger.strip_prefix("building:") {
                matches!(item, Item::Building { building: other }
                    if g.building_is_family(*other, Name::new(building)))
            } else if let Some(unit) = trigger.strip_prefix("units_of:") {
                if self.plays_planning_rules()
                    && g.map_script == crate::setup::MapScript::Pangaea
                    && g.rules
                        .units
                        .get(unit)
                        .is_some_and(|spec| spec.domain.as_deref() == Some("sea"))
                {
                    false
                } else {
                    matches!(item, Item::Unit { unit: other } if other.as_str() == unit)
                }
            } else {
                false
            };
            if !matches_item {
                continue;
            }
            let value = Self::boost_frac(g, tech.as_str(), true) * g.tech_cost(tech.as_str());
            if cost > value {
                continue;
            }
            let deadline = if g.players[pid].research.as_deref() == Some(tech.as_str()) {
                Self::science_road_finish_turns(g, pid, tech.as_str())
            } else {
                f64::INFINITY
            };
            if turns >= deadline {
                continue;
            }
            // Protect only the first city (lowest id) currently building this
            // Eureka step so multiple cities cannot all lock on the same step.
            let earlier_city_building = g.player_city_ids(pid).into_iter().any(|other_cid| {
                other_cid < cid
                    && g.cities[&other_cid]
                        .queue
                        .iter()
                        .any(|queued| match (item, queued) {
                            (Item::Building { building }, Item::Building { building: other }) => {
                                g.building_is_family(*other, *building)
                            }
                            (Item::Unit { unit }, Item::Unit { unit: other }) => other == unit,
                            _ => false,
                        })
            });
            if !earlier_city_building {
                return true;
            }
        }
        false
    }

    /// Part 2: a near road technology one building or unit short claims the
    /// fastest city's. Exact no-op with the gene off on the legacy controller.
    pub(super) fn claim_science_road_builds(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        let ext = self.plays_planning_rules();
        if !self.science_road_builds_active(g, pid)
            && !(ext && self.science_road_builds_lane_ok(g, pid, Some(plan)))
        {
            return;
        }
        let at_major_war = g.players.iter().any(|other| {
            other.id != pid
                && other.alive
                && !other.is_barbarian
                && !other.is_minor
                && g.is_at_war(pid, other.id)
        });
        let horizon = g.standard_duration(SCIENCE_ROAD_HORIZON) as f64;
        let wants = self.science_road_build_shortfall(g, pid, ext, |trigger| {
            trigger.starts_with("building:") || trigger.starts_with("units_of:")
        });
        for (tech, trigger, short) in wants {
            let item = if let Some(building) = trigger.strip_prefix("building:") {
                Item::Building {
                    building: Name::new(building),
                }
            } else if let Some(unit) = trigger.strip_prefix("units_of:") {
                if self.plays_planning_rules()
                    && g.map_script == crate::setup::MapScript::Pangaea
                    && g.rules
                        .units
                        .get(unit)
                        .is_some_and(|spec| spec.domain.as_deref() == Some("sea"))
                {
                    continue;
                }
                Item::Unit {
                    unit: Name::new(unit),
                }
            } else {
                continue;
            };
            let same = |queued: &Item| match (&item, queued) {
                (Item::Building { building }, Item::Building { building: other }) => {
                    g.building_is_family(*other, *building)
                }
                (Item::Unit { unit }, Item::Unit { unit: other }) => other == unit,
                _ => false,
            };
            let queued = g
                .player_city_ids(pid)
                .into_iter()
                .filter(|cid| g.cities[cid].queue.iter().any(&same))
                .count() as i64;
            if short - queued != 1 {
                continue;
            }
            let value = Self::boost_frac(g, tech.as_str(), true) * g.tech_cost(tech.as_str());
            // In research, the step must land before the technology does, or
            // the host never credits the boost.
            let deadline = if g.players[pid].research.as_deref() == Some(tech.as_str()) {
                Self::science_road_finish_turns(g, pid, tech.as_str())
            } else {
                f64::INFINITY
            };
            let choice = g
                .player_city_ids(pid)
                .into_iter()
                .filter_map(|cid| {
                    let city = &g.cities[&cid];
                    if plan.threatened_city == Some(cid)
                        || (city.last_attacked > 0
                            && g.turn.saturating_sub(city.last_attacked) <= 4)
                        || !g.can_produce(pid, cid, &item)
                    {
                        return None;
                    }
                    if self.plays_planning_rules()
                        && (self.pillaged_repair_item(g, pid, cid).is_some()
                            || self.paused_district_finish_item(g, pid, cid).is_some())
                    {
                        return None;
                    }
                    if let Some(head) = city.queue.first() {
                        if !Self::science_road_head_may_defer(g, pid, cid, head, at_major_war)
                            || (self.plays_planning_rules()
                                && ((!Self::near_done_displacer_is_urgent(g, &item)
                                    && self.near_done_head_holds(g, pid, cid, plan, head))
                                    || self.capital_door_defender_holds(g, pid, cid, head)
                                    || self.post_peace_defender_holds(g, pid, head)))
                        {
                            return None;
                        }
                    }
                    let cost = (g.item_cost_for_city(pid, cid, &item)
                        - g.item_invested_production(cid, &item))
                    .max(0.0);
                    let turns = g
                        .host_production_turns(cid, &item)
                        .unwrap_or_else(|| cost / g.city_yields(cid).production.max(0.5))
                        .ceil()
                        .max(1.0);
                    (turns <= horizon && turns < deadline && cost <= value)
                        .then_some((turns, cost, cid))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.2.cmp(&b.2)));
            let Some((turns, cost, cid)) = choice else {
                continue;
            };
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: item.clone(),
                },
            )
            .is_ok()
            {
                let what = trigger.replace(['_', ':'], " ");
                think!(self.journal(), Cities, Decision,
                    "{} claims the last step of {}'s Eureka", g.cities[&cid].name, plain(&tech);
                    "science-road-builds-its-eurekas: {} ({}), {:.0} production in {:.0} turns \
                     against {:.0} science saved on the road to Rocketry",
                    what, plain(&tech), cost, turns, value);
            }
        }
    }
}

#[cfg(test)]
mod tests;
