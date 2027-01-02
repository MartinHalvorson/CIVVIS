//! `research-parks-at-boost-line`: parks an in-progress Technology or Civic at
//! its boost threshold (`left - rate < boost_credit`) when its Eureka or
//! Inspiration is visibly imminent from our own empire's state, and works on
//! another available node until the boost lands.
//!
//! **Why (Civ VI core rule + 300-map live baseline).**
//! - In Civ VI, switching active research or civics banks 100% of invested
//!   Science/Culture at zero cost (`actions.rs:do_research`, `do_civic`), while
//!   an Eureka or Inspiration pays `min(boost_credit, remaining_cost)`
//!   (`boosts.rs:grant_eureka`). Continuing past the 60% line (50% for China)
//!   before a queued boost triggers permanently destroys up to 40% of the
//!   node's cost.
//! - On the 628-gene `rhai-5-live-whole` baseline (300 games), CIVVIS boosted
//!   only 42.8% of technologies and 32.7% of civics because `advanced_research`
//!   never switches an in-progress civic and only switches an in-progress tech
//!   for urgent interrupts.
//!
//! **Design (100% general, zero fog-of-war peeking).**
//! - Triggers only on planning seats (`plays_planning_rules`) when enabled.
//! - A node `N` should be parked when:
//!   1. `N` is not an urgent/protected node (endgame finishers, Code of Laws,
//!      Political Philosophy, active-war survival techs when threatened, or a
//!      tech chosen by an urgent interrupt this turn).
//!   2. `N` has an unearned boost whose credit is worth at least half a turn of
//!      study (`credit >= 0.5 * rate`) and whose next turn of study would cross
//!      the boost line (`left > 0.0 && left - rate < credit - 1e-6`).
//!   3. Our own public empire state shows the boost trigger landing within
//!      `BOOST_PARK_WAIT_STANDARD` standard turns (queued building/district/
//!      wonder/unit head, active Builder for `<= 2` improvements, city growing
//!      by 1 citizen, walking/queued Settler or Trader, or actively studied
//!      cross-trigger tech/civic).
//! - A node waits once, for the turns forecast when it was first parked. The
//!   forecast assumes the Builder goes to the missing Mine and the city starts
//!   on time; made afresh each turn it read "2 turns" for as long as they did
//!   not. In 55 filmed Series 5 seats 182 nodes were parked for a forecast 2.9
//!   turns and waited 9.1 on average: Apprenticeship 13.5 turns in 22 seats.
//! - Switches to the highest-value available alternative (`!= N`) that is not
//!   itself at an imminent boost line (preferring already-boosted nodes). If no
//!   such alternative exists, finishes `N` normally without stalling. Once a
//!   Science seat races for its launches, only one on their road will do.
//!
//! Exact no-op when off, on `AdvancedAi::legacy()`, and on frozen rival chairs.

use super::*;

/// Maximum standard-speed turns to wait for a visibly imminent boost trigger
/// (scales to 8 turns at Quick and 6 turns at Online).
const BOOST_PARK_WAIT_STANDARD: u32 = 12;

/// Minimum boost value relative to one turn of output before parking is worth
/// deferring the node (avoids delaying trivial 1-turn backfilled nodes).
const MIN_BOOST_TURNS_SAVED: f64 = 0.5;

impl AdvancedAi {
    /// If `node` is sitting at its boost line with a visibly imminent boost,
    /// pick the best un-parked alternative available node (`!= node`).
    /// Returns `None` when off, when `node` should keep running, or when no
    /// un-parked alternative exists.
    pub(super) fn parked_research_alternative(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        node: Name,
        techs: bool,
    ) -> Option<Name> {
        let armed = self.research_parks_at_boost_line || self.large_no_barbarians_planning_game(g);
        if !armed
            || !self.plays_planning_rules()
            || g.is_arena()
            || !g.players.get(pid).is_some_and(|player| player.is_major())
        {
            return None;
        }
        let (eta, trigger) = self.node_boost_park_reason(g, pid, plan, node, techs)?;
        let alt = self.pick_parking_alternative(g, pid, plan, node, techs)?;
        self.research_park_deadlines
            .borrow_mut()
            .entry((techs, node))
            .or_insert(g.turn + eta.ceil().max(1.0) as u32);
        if self.journal().wants(crate::reasoning::Level::Decision) {
            let kind = if techs { "research" } else { "civic" };
            let boost_kind = if techs { "Eureka" } else { "Inspiration" };
            think!(
                self.journal(),
                Research,
                Decision,
                "Parking {} at the boost line for {}",
                node.as_str(),
                alt.as_str();
                "research-parks-at-boost-line: {kind} {}'s {boost_kind} ({trigger}) lands in ~{eta:.0}t; switching to {} so no study crosses the boost cap",
                node.as_str(),
                alt.as_str()
            );
        }
        Some(alt)
    }

    fn node_is_protected_from_parking(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        node: Name,
        techs: bool,
    ) -> bool {
        let name = node.as_str();
        if techs {
            if matches!(
                name,
                "rocketry"
                    | "satellites"
                    | "nanotechnology"
                    | "smart_materials"
                    | "offworld_mission"
                    | "seasteads"
                    | "future_tech"
            ) {
                return true;
            }
            let at_war = g.at_war_with_a_major(pid);
            if (plan.threatened_city.is_some() || at_war)
                && matches!(
                    name,
                    "archery" | "masonry" | "castles" | "siege_tactics" | "steel"
                )
            {
                return true;
            }
            if at_war
                && (plan.threatened_city.is_some()
                    || self.active_victory_target(g) == Some(VictoryTarget::Domination))
                && g.rules.units.values().any(|unit| {
                    unit.tech == Some(node)
                        && unit.class == "military"
                        && unit.promotion_class != "recon"
                })
            {
                return true;
            }
            false
        } else {
            matches!(
                name,
                "code_of_laws"
                    | "political_philosophy"
                    | "cold_war"
                    | "space_race"
                    | "future_civic"
                    | "global_warming_mitigation"
                    | "seasteads"
            ) || self.diplo_match_point_civic(g, pid) == Some(name)
        }
    }

    /// Returns `Some((eta, trigger))` when `node` has an unearned boost that
    /// is both worth parking for (`left - rate < credit`, `credit >= 0.5*rate`)
    /// and visibly imminent from our own empire's state.
    fn node_boost_park_reason(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        node: Name,
        techs: bool,
    ) -> Option<(f64, String)> {
        if self.node_is_protected_from_parking(g, pid, plan, node, techs) {
            return None;
        }
        let waited_out = self
            .research_park_deadlines
            .borrow()
            .get(&(techs, node))
            .is_some_and(|deadline| g.turn >= *deadline);
        if waited_out {
            return None;
        }
        let boost = if techs {
            g.rules.techs.get(node)?.boost.as_ref()?
        } else {
            g.rules.civics.get(node)?.boost.as_ref()?
        };
        if Self::boost_in_hand(g, pid, node.as_str(), techs) {
            return None;
        }
        let rate = Self::research_rate(g, pid, techs);
        if !rate.is_finite() || rate <= 0.0 {
            return None;
        }
        let credit = g.node_boost_credit(pid, node, techs);
        if !credit.is_finite() || credit < MIN_BOOST_TURNS_SAVED * rate {
            return None;
        }
        let left = if techs {
            g.science_left(pid, node)
        } else {
            g.culture_left(pid, node)
        };
        if !left.is_finite() || left <= 0.0 || left - rate >= credit - 1e-6 {
            return None;
        }
        Self::imminent_boost_eta(g, pid, boost)
    }

    fn queue_turns_for(g: &Game, pid: usize, wanted: impl Fn(&Item) -> bool) -> Option<f64> {
        g.player_city_ids(pid)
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
            .min_by(f64::total_cmp)
    }

    fn fastest_city_growth_turns(g: &Game, pid: usize, min_pop: Option<i32>) -> Option<f64> {
        g.player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| {
                let city = &g.cities[&cid];
                if min_pop.is_some_and(|need_pop| city.pop < need_pop) {
                    return None;
                }
                let yields = g.city_yields(cid);
                let surplus = g.city_growth_surplus(
                    pid,
                    cid,
                    yields.food,
                    g.city_housing(city),
                    g.city_amenity_surplus(city),
                );
                if surplus <= 0.0 {
                    return None;
                }
                let needed = (g.growth_cost(city.pop) - city.food).max(0.0);
                Some((needed / surplus).ceil().max(1.0))
            })
            .min_by(f64::total_cmp)
    }

    /// Estimate turns until `boost` completes from verifiable in-empire state
    /// (queued heads, active Builders, growing cities, active tech/civic).
    fn imminent_boost_eta(
        g: &Game,
        pid: usize,
        boost: &crate::rules::BoostSpec,
    ) -> Option<(f64, String)> {
        let (have, need) = g.boost_progress(pid, boost);
        if have >= need {
            return None;
        }
        let remaining = need - have;
        let max_wait = g.standard_duration(BOOST_PARK_WAIT_STANDARD) as f64;
        let trigger = boost.trigger.as_str();
        let active_builders = || -> i64 {
            g.units
                .values()
                .filter(|unit| unit.owner == pid && unit.kind == "builder" && unit.charges > 0)
                .count() as i64
        };
        let eta = match trigger {
            "improvements" => {
                if remaining > 2 {
                    return None;
                }
                let crews = active_builders();
                if crews > 0 {
                    (remaining as f64 / crews as f64).ceil() + 1.0
                } else {
                    Self::queue_turns_for(
                        g,
                        pid,
                        |item| matches!(item, Item::Unit { unit } if unit.as_str() == "builder"),
                    )? + remaining as f64
                }
            }
            "specialty_districts" => {
                if remaining != 1 {
                    return None;
                }
                Self::queue_turns_for(g, pid, |item| {
                    matches!(item, Item::District { district, .. }
                        if g.rules
                            .districts
                            .get(g.district_family(*district))
                            .is_some_and(|spec| spec.specialty))
                })?
            }
            "districts" => {
                if remaining != 1 {
                    return None;
                }
                Self::queue_turns_for(g, pid, |item| matches!(item, Item::District { .. }))?
            }
            "wonders" => {
                if remaining != 1 {
                    return None;
                }
                Self::queue_turns_for(g, pid, |item| matches!(item, Item::Wonder { .. }))?
            }
            "cities" => {
                if remaining != 1 {
                    return None;
                }
                let has_settler = g
                    .units
                    .values()
                    .any(|unit| unit.owner == pid && unit.kind == "settler");
                if has_settler {
                    3.0
                } else {
                    Self::queue_turns_for(
                        g,
                        pid,
                        |item| matches!(item, Item::Unit { unit } if unit.as_str() == "settler"),
                    )? + 3.0
                }
            }
            "trade_routes" => {
                if remaining != 1 {
                    return None;
                }
                let has_trader = g
                    .units
                    .values()
                    .any(|unit| unit.owner == pid && unit.kind == "trader");
                if has_trader {
                    2.0
                } else {
                    Self::queue_turns_for(
                        g,
                        pid,
                        |item| matches!(item, Item::Unit { unit } if unit.as_str() == "trader"),
                    )? + 2.0
                }
            }
            "units" | "land_units" => {
                if remaining != 1 {
                    return None;
                }
                Self::queue_turns_for(g, pid, |item| {
                    matches!(item, Item::Unit { unit }
                    if g.rules.units.get(*unit).is_some_and(|spec| {
                        spec.class == "military"
                            && (trigger == "units"
                                || !matches!(spec.domain.as_deref(), Some("sea" | "air")))
                    }))
                })?
            }
            "pop" => {
                if remaining != 1 {
                    return None;
                }
                Self::fastest_city_growth_turns(g, pid, Some((need - 1) as i32))?
            }
            "total_pop" => {
                if remaining != 1 {
                    return None;
                }
                Self::fastest_city_growth_turns(g, pid, None)?
            }
            _ => {
                if let Some(fam) = trigger.strip_prefix("district:") {
                    if remaining != 1 {
                        return None;
                    }
                    let fam_name = Name::new(fam);
                    Self::queue_turns_for(g, pid, |item| {
                        matches!(item, Item::District { district, .. }
                            if g.district_family(*district) == fam_name)
                    })?
                } else if let Some(bldg) = trigger.strip_prefix("building:") {
                    if remaining != 1 {
                        return None;
                    }
                    let bldg_name = Name::new(bldg);
                    Self::queue_turns_for(g, pid, |item| {
                        matches!(item, Item::Building { building }
                            if g.building_is_family(*building, bldg_name))
                    })?
                } else if let Some(kind) = trigger.strip_prefix("units_of:") {
                    if remaining != 1 {
                        return None;
                    }
                    let own_kind = g.player_unit_replacement(pid, Name::new(kind));
                    Self::queue_turns_for(
                        g,
                        pid,
                        |item| matches!(item, Item::Unit { unit } if *unit == own_kind),
                    )?
                } else if let Some(imp) = trigger
                    .strip_prefix("improvement:")
                    .or_else(|| trigger.strip_prefix("improvement_on_resource:"))
                {
                    let max_rem = if matches!(imp, "farm" | "mine") { 2 } else { 1 };
                    let crews = active_builders();
                    if remaining > max_rem || crews == 0 {
                        return None;
                    }
                    (remaining as f64 / crews as f64).ceil() + 1.5
                } else if let Some(tech) = trigger.strip_prefix("tech:") {
                    if g.players[pid].research.as_deref() != Some(tech) {
                        return None;
                    }
                    let left = g.science_left(pid, Name::new(tech));
                    (left / Self::research_rate(g, pid, true)).ceil().max(1.0)
                } else {
                    let civic = trigger.strip_prefix("civic:")?;
                    if g.players[pid].civic.as_deref() != Some(civic) {
                        return None;
                    }
                    let left = g.culture_left(pid, Name::new(civic));
                    (left / Self::research_rate(g, pid, false)).ceil().max(1.0)
                }
            }
        };
        (eta <= max_wait).then(|| (eta, trigger.to_string()))
    }

    /// Whether a filler is off the road to every launch technology still to come.
    /// Once the Science seat races for its launches, its Science decides the turn
    /// they come. A filler nothing on the road needs costs all it takes, and the
    /// boost pays two fifths of one technology.
    ///
    /// In Game 17 of Series 5 Nuclear Fusion, the last way to the hidden
    /// technologies before Offworld Mission, waited three turns for a Nuclear Power
    /// Plant at Electricity, Computers and Telecommunications.
    fn leaves_the_launch_road(&self, g: &Game, pid: usize, filler: Name) -> bool {
        if self.science_endgame_research_goal(g, pid).is_none() {
            return false;
        }
        // The road to a technology still hidden is a guess.
        let shown = |tech: &Name| {
            g.rules.techs.get(*tech).is_some_and(|spec| {
                !spec.random_prereqs || g.host_research_prerequisites_revealed(*tech)
            })
        };
        !g.rules
            .space_race_techs()
            .iter()
            .map(|tech| Name::new(tech))
            .filter(|tech| !g.players[pid].techs.contains(tech) && shown(tech))
            .any(|tech| filler == tech || self.tech_leads_to(g, filler.as_str(), tech.as_str()))
    }

    fn pick_parking_alternative(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        parked: Name,
        techs: bool,
    ) -> Option<Name> {
        let candidates = if techs {
            g.available_techs(pid)
        } else {
            g.available_civics(pid)
        };
        let offered = |cand: Name| {
            if techs {
                Self::host_offers_research(g, pid, cand)
            } else {
                Self::host_offers_civic(g, pid, cand)
            }
        };
        candidates
            .into_iter()
            .filter(|cand| {
                *cand != parked
                    && offered(*cand)
                    && !(techs && self.leaves_the_launch_road(g, pid, *cand))
                    && self
                        .node_boost_park_reason(g, pid, plan, *cand, techs)
                        .is_none()
            })
            .map(|cand| {
                let mut score = if techs {
                    self.tech_value(g, pid, cand.as_str(), plan.strategy)
                } else {
                    self.civic_value(g, pid, cand.as_str(), plan.strategy)
                };
                if Self::boost_in_hand(g, pid, cand.as_str(), techs) {
                    score += 25.0;
                }
                (cand, score)
            })
            .max_by(|(a, x), (b, y)| x.total_cmp(y).then_with(|| b.cmp(a)))
            .map(|(cand, _)| cand)
    }
}

#[cfg(test)]
mod tests;
