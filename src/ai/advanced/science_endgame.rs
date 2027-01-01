//! Schedule the serial launches and parallel acceleration by completion time.
//! Research and construction overlap; a busy launch pad must not prevent the
//! rest of the empire from preparing or running its own laser stations.

use super::{AdvancedAi, GrandStrategy, StrategicPlan, VictoryTarget};
use crate::game::{Action, Game, Item};
use crate::name::Name;
use crate::rules::space_race::{LAUNCHES, MARS_PARTS};
use crate::shared_sort::SharedSort;

const LASERS: [&str; 2] = ["lagrange_laser_station", "terrestrial_laser_station"];
const LOGISTICS: &str = "industrial_zone_logistics";

impl AdvancedAi {
    /// A Culture target does not start a space program for an idle person.
    /// An expedition already committed before a target switch still needs
    /// its existing research and acceleration support.
    pub(super) fn science_endgame_allowed(&self, g: &Game, pid: usize) -> bool {
        !self.space_race_excluded_for(g)
            || ((self.victory_target == Some(VictoryTarget::Culture)
                || (self.large_no_barbarians_planning_game(g)
                    && !self.lane_lost
                    && self.victory_target == Some(VictoryTarget::Domination)))
                && (g.players[pid]
                    .science_projects
                    .contains("exoplanet_expedition")
                    || Self::science_project_is_queued(g, pid, "exoplanet_expedition")))
    }

    pub(super) fn science_endgame_committed(&self, g: &Game, pid: usize) -> bool {
        self.science_endgame_allowed(g, pid)
            && self.victory_planning
            && g.victory_conditions.science
            && (self.raced_target() == Some(VictoryTarget::Science)
                || self.space_race_lane(g, pid)
                || g.players[pid]
                    .science_projects
                    .contains("exoplanet_expedition")
                || Self::science_project_is_queued(g, pid, "exoplanet_expedition")
                // `launch-commits-the-endgame`: our own Earth Satellite commits
                // an assigned lane too. See `advanced/launch_commits_endgame.rs`.
                || ((self.raced_target().is_none())
                    && LAUNCHES
                        .iter()
                        .any(|project| g.players[pid].science_projects.contains(*project))))
    }

    /// A launch that has started is a finite commitment, even when the next
    /// turn's strategic posture is Recovery. Keep the serial chain's queue
    /// authority alive until it reaches the expedition; an emergency plan may
    /// still replace an illegal or threatened queue, but it must not turn a
    /// completed Earth Satellite into an abandoned Moon Landing.
    pub(super) fn science_endgame_production_committed(&self, g: &Game, pid: usize) -> bool {
        self.science_endgame_lane_committed(g, pid)
            && (self.raced_target() == Some(VictoryTarget::Science)
                || (self.large_no_barbarians_planning_game(g) && self.victory_target.is_none()))
            && LAUNCHES.iter().any(|project| {
                g.players[pid].science_projects.contains(*project)
                    || Self::science_project_is_queued(g, pid, project)
            })
    }

    /// Rocketry opens the pad. Research can run ahead of construction:
    /// waiting for the Moon queue to protect Nanotechnology leaves the pad
    /// idle after the Moon. This priority sits below immediate defences in
    /// advanced_research and drops out during a city emergency.
    fn launch_research_underway(&self, g: &Game, pid: usize) -> bool {
        let science_driver = self.active_victory_target(g) == Some(VictoryTarget::Science)
            || (self.plays_planning_rules()
                && self.victory_target.is_none()
                && (self.science_drive_active() || self.space_race_lane(g, pid)))
            || (self.large_no_barbarians_planning_game(g)
                && self.raced_target() == Some(VictoryTarget::Science));
        (self.science_victory_drive_2
            || (self.plays_planning_rules() && self.science_drive_enabled_for(g)))
            && science_driver
            && g.players[pid].techs.contains(&crate::name!("rocketry"))
            && !Self::our_cities_falling(g, pid)
            && self.threatened_city(g, pid).is_none()
    }

    pub(super) fn science_endgame_research_goal(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<&'static str> {
        if !self.science_endgame_lane_committed(g, pid) {
            return None;
        }
        if self.launch_research_underway(g, pid) {
            return Self::science_drive_milestone(g, pid);
        }
        if !g.players[pid]
            .science_projects
            .contains("launch_moon_landing")
            && !Self::science_project_is_queued(g, pid, "launch_moon_landing")
        {
            return None;
        }
        g.rules.space_race_techs()[2..]
            .iter()
            .copied()
            .find(|tech| !g.players[pid].techs.contains(&Name::new(tech)))
    }

    /// The launches we could be working on: the first one still to come and,
    /// where the colony on Mars goes up in parts, every part we have the
    /// technology for. The parts do not wait for each other, and one pad can
    /// work on one of them at a time. Empty once the last one is up.
    pub(super) fn open_launches(g: &Game, pid: usize) -> Vec<&'static str> {
        let player = &g.players[pid];
        let mut left = g.rules.space_race().iter().copied();
        let mut open = Vec::new();
        open.extend(left.find(|launch| !player.science_projects.contains(*launch)));
        if open.first().is_some_and(|first| MARS_PARTS.contains(first)) {
            let known = |part: &&str| {
                let tech = g.rules.projects.get(*part).and_then(|spec| spec.tech);
                tech.is_none_or(|tech| player.techs.contains(&tech))
            };
            let parts = MARS_PARTS
                .into_iter()
                .filter(|part| !player.science_projects.contains(*part));
            let ready: Vec<_> = parts.filter(known).collect();
            if !ready.is_empty() {
                open = ready;
            }
        }
        open
    }

    /// Science remains a commitment once the final expedition is queued or
    /// complete, even if the broader victory planner has gone dormant. The
    /// project is already consuming a Spaceport and cannot be recovered by
    /// an unrelated military queue or research goal, so keep both halves of
    /// the endgame lane alive until the flight can be accelerated.
    pub(super) fn science_endgame_lane_committed(&self, g: &Game, pid: usize) -> bool {
        let live_controller = self.victory_planning || self.victory_target.is_some();
        self.science_endgame_allowed(g, pid)
            && g.victory_conditions.science
            && (self.science_endgame_committed(g, pid)
                || (live_controller
                    && (g.players[pid]
                        .science_projects
                        .contains("exoplanet_expedition")
                        || Self::science_project_is_queued(g, pid, "exoplanet_expedition"))))
    }

    /// The dedicated Science pass runs before generic production. A fresh
    /// launch or laser has no invested production yet, so the generic scorer
    /// can otherwise treat a lane that has already committed to the flight as
    /// worthless after the public plan changes.
    pub(super) fn science_endgame_queue_authoritative(
        &self,
        g: &Game,
        pid: usize,
        city: u32,
        item: &Item,
    ) -> bool {
        self.science_endgame_lane_committed(g, pid)
            && matches!(
                item,
                Item::Project { project }
                    if LAUNCHES.contains(&project.as_str())
                        || LASERS.contains(&project.as_str())
                        || (project == LOGISTICS
                            && g.laser_power_shortfall(city)
                            && g.players[pid].science_projects.contains("exoplanet_expedition"))
            )
    }

    /// A completed Terrestrial Laser Station adds one light-year per turn
    /// only while its city is fully powered. Industrial Zone Logistics gives
    /// the city full Power while active (Projects_XP2). An additional station
    /// would increase the shortfall by five and leave the flight unchanged.
    fn power_terrestrial_stations(
        g: &mut Game,
        pid: usize,
        city: u32,
        head: Option<&Item>,
    ) -> bool {
        if !g.laser_power_shortfall(city) {
            return false;
        }
        // The mirror has already checked the native commitment. A bid
        // for an idle city would otherwise be replaced by a new unpowered
        // station below. Preserve Logistics and any new orbital station.
        if matches!(head, Some(Item::Project { project }) if project == LOGISTICS || project == LASERS[0])
        {
            return true;
        }
        Self::offered_logistics(g, pid, city)
            .is_some_and(|item| g.apply(pid, &Action::Produce { city, item }).is_ok())
    }

    fn offered_logistics(g: &Game, pid: usize, city: u32) -> Option<Item> {
        let item = Item::Project {
            project: Name::new(LOGISTICS),
        };
        // A mirrored board asks the host's menu; a native one has none, and
        // `can_produce` is the whole answer there.
        if !g.host_buildable.is_empty() {
            g.host_production_turns(city, &item)?;
        }
        g.can_produce(pid, city, &item).then_some(item)
    }

    /// The deferred production prompt can arrive after Logistics expires,
    /// before another turn of planning. Avoid restarting the unpowered laser
    /// there too. A defender or an orbital station keeps its priority.
    pub(super) fn powered_laser_hint(
        &self,
        g: &Game,
        pid: usize,
        city: u32,
        choice: &Item,
    ) -> Item {
        if matches!(choice, Item::Project { project } if project == LASERS[1])
            && g.laser_power_shortfall(city)
            && g.players[pid]
                .science_projects
                .contains("exoplanet_expedition")
            && self.science_endgame_lane_committed(g, pid)
        {
            if let Some(item) = Self::offered_logistics(g, pid, city) {
                return item;
            }
        }
        choice.clone()
    }

    /// Once the serial launch chain has reached its late research rungs, the
    /// next Science technology is the remaining victory clock. It outranks an
    /// optional wartime upgrade so a completed expedition can unlock its laser
    /// station before the turn cap even if the public lane changed afterward.
    /// The caller still keeps the ordinary war and recovery priorities when no
    /// launch chain is committed.
    pub(super) fn science_endgame_research_preempts_wartime(
        &self,
        g: &Game,
        pid: usize,
        goal: Option<&str>,
    ) -> bool {
        if goal.is_some()
            && goal == Self::science_drive_milestone(g, pid)
            && self.launch_research_underway(g, pid)
            && self.science_endgame_lane_committed(g, pid)
        {
            return true;
        }
        goal.is_some_and(|goal| g.rules.space_race_techs()[2..].contains(&goal))
            && (g.players[pid]
                .science_projects
                .contains("launch_moon_landing")
                || Self::science_project_is_queued(g, pid, "launch_moon_landing"))
            && self.science_endgame_lane_committed(g, pid)
    }

    /// Use remaining production, local modifiers and whole turn boundaries.
    /// Keeping the incumbent on a tie avoids wasting already-invested work.
    fn science_endgame_turns(g: &Game, pid: usize, cid: u32, item: &Item) -> f64 {
        g.host_production_turns(cid, item)
            .filter(|turns| turns.is_finite() && *turns >= 0.0)
            .unwrap_or_else(|| Self::science_project_build_turns(g, pid, cid, item))
            .ceil()
            .max(1.0)
    }

    /// Repairing a nearly finished launch may beat restarting it elsewhere.
    /// The caller leaves that queue in place for the existing repair pass.
    fn science_endgame_pad_repair_turns(g: &Game, pid: usize, cid: u32) -> Option<f64> {
        g.cities[&cid]
            .districts
            .iter()
            .filter(|(district, pos)| {
                g.district_family(**district) == "spaceport" && g.map.tiles[pos].pillaged
            })
            .map(|(_, pos)| Item::Repair {
                repair: crate::name!("district"),
                pos: *pos,
            })
            .filter(|repair| g.can_produce(pid, cid, repair))
            .map(|repair| Self::science_endgame_turns(g, pid, cid, &repair))
            .min_by(f64::total_cmp)
    }

    /// A legal replacement is required before moving a serial launch. This
    /// banks the old city's investment and prevents duplicate launches from
    /// consuming production until the faster city's project finishes.
    fn science_endgame_support(&self, g: &Game, pid: usize, cid: u32) -> Option<Item> {
        let plan = StrategicPlan {
            strategy: GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: g.player_city_ids(pid).len(),
            assessed_turn: g.turn,
        };
        let counts = self.counts(g, pid);
        g.producible_items(pid, cid)
            .into_iter()
            .filter(|item| match item {
                Item::Project { project } => {
                    !LAUNCHES.contains(&project.as_str()) && !LASERS.contains(&project.as_str())
                }
                Item::District { district, .. } => g.district_family(*district) != "spaceport",
                _ => true,
            })
            .map(|item| {
                let value = self.production_value(g, pid, cid, &item, &plan, &counts);
                (value, item)
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, item)| item)
    }

    /// Returns false for the frozen controller and uncommitted opportunists,
    /// which retain their existing idle-queue production policy.
    pub(super) fn schedule_science_endgame(&self, g: &mut Game, pid: usize) -> bool {
        if !self.science_endgame_lane_committed(g, pid) {
            return false;
        }
        let cities = g.player_city_ids(pid);
        let mut open: Vec<Name> = Self::open_launches(g, pid)
            .into_iter()
            .map(Name::new)
            .collect();
        if open.len() > 1 {
            // The part nobody builds comes first, then the one that would be up
            // last: a free pad starts a new part before it takes over a begun one.
            let left = |project: Name| {
                let item = Item::Project { project };
                cities
                    .iter()
                    .filter(|cid| g.cities[*cid].queue.first() == Some(&item))
                    .map(|cid| Self::science_endgame_turns(g, pid, *cid, &item))
                    .fold(f64::INFINITY, f64::min)
            };
            let mut timed: Vec<_> = open.into_iter().map(|part| (left(part), part)).collect();
            timed.sort_by_shared(|a, b| b.0.total_cmp(&a.0));
            open = timed.into_iter().map(|(_, part)| part).collect();
        }
        for project in open.iter().copied() {
            let item = Item::Project { project };
            // A pad that works on another open launch is taken.
            let cities: Vec<u32> = cities
                .iter()
                .copied()
                .filter(|cid| match g.cities[cid].queue.first() {
                    Some(Item::Project { project: head }) => {
                        *head == project || !open.contains(head)
                    }
                    _ => true,
                })
                .collect();
            let incumbent = cities
                .iter()
                .copied()
                .filter(|cid| g.cities[cid].queue.first() == Some(&item))
                .min_by(|a, b| {
                    Self::science_endgame_turns(g, pid, *a, &item)
                        .total_cmp(&Self::science_endgame_turns(g, pid, *b, &item))
                        .then(a.cmp(b))
                });
            let best = {
                let _memo = g.query_memo();
                cities
                    .iter()
                    .copied()
                    .filter(|cid| {
                        g.can_produce(pid, *cid, &item)
                            || incumbent.is_some() && g.could_run_in_its_place(pid, *cid, project)
                    })
                    .min_by(|a, b| {
                        Self::science_endgame_turns(g, pid, *a, &item)
                            .total_cmp(&Self::science_endgame_turns(g, pid, *b, &item))
                            .then_with(|| (Some(*b) == incumbent).cmp(&(Some(*a) == incumbent)))
                            .then(a.cmp(b))
                    })
            };
            if let Some(best) = best {
                if Some(best) != incumbent {
                    if incumbent.is_some_and(|cid| {
                        Self::science_endgame_pad_repair_turns(g, pid, cid).is_some_and(|repair| {
                            repair + Self::science_endgame_turns(g, pid, cid, &item)
                                <= Self::science_endgame_turns(g, pid, best, &item)
                        })
                    }) {
                        continue;
                    }
                    // Prepare every displaced queue before changing anything.
                    let replacements: Option<Vec<_>> = cities
                        .iter()
                        .copied()
                        .filter(|cid| *cid != best && g.cities[cid].queue.first() == Some(&item))
                        .map(|cid| {
                            self.science_endgame_support(g, pid, cid)
                                .map(|item| (cid, item))
                        })
                        .collect();
                    if let Some(replacements) = replacements {
                        // A launch is run in one city at a time: the slow one stops first.
                        for (city, item) in replacements {
                            let _ = g.apply(pid, &Action::Produce { city, item });
                        }
                        let _ = g.apply(pid, &Action::Produce { city: best, item });
                    }
                }
            }
        }
        if open.is_empty() {
            // Both forms boost the same flight. Consult legality separately:
            // a live host may offer only one of them in a particular city.
            //
            // The Lagrange station spends Aluminum the moment it starts
            // (`DLC/Expansion2/Data/Expansion2_Projects.xml:78`,
            // `Project_ResourceCosts`: `PROJECT_ORBITAL_LASER`,
            // `RESOURCE_ALUMINUM`, `StartProductionCost="30"`; 15 at Online),
            // and the stockpile holds less than two of them. The host offers
            // it to every pad city while the stock covers one and refuses the
            // second start, so a second city sent the same order keeps its
            // old queue for a turn: live Deity civvis-t7-20261125T052420Z
            // t196 ordered it in all three pad cities, Akhetaten took it,
            // Nekhen answered `producing=UNIT_MISSILE_CRUISER` and Ra-Kedet
            // stood empty; both took the Terrestrial station a turn later.
            // Only a host menu's offer is rationed: one new Lagrange station a
            // turn, the Terrestrial one for every other pad that may build it.
            // A simulated board charges the first start itself, so the second
            // pad's `can_produce` already answers for the stock that is left.
            let mut lagrange_started = false;
            for city in cities {
                let head = g.cities[&city].queue.first().cloned();
                // A Spaceport city repairing its ruined City Center or
                // answering an active siege (`repair_outer_defenses`, walls, or
                // a land defender while besieged/under emergency) is put right
                // back onto that defence by
                // `redirect_unsafe_city_queue_for_defense` on the same frame
                // (Game 4 p3 Xi'an t257-259 7x bounce against
                // `terrestrial_laser_station`). Keep that defensive head in
                // place instead of ping-ponging across frames.
                if self.plays_planning_rules()
                    && head.as_ref().is_some_and(|item| {
                        Self::repairs_the_city_center(g, city, item)
                            || (Self::active_queue_answers_siege(g, item)
                                && ((self.defence_holds_under_fire
                                    && self.city_under_fire_for_the_hold(g, pid, city))
                                    || self.base.besieged_city_item(g, pid, city).is_some()
                                    || self.native_emergency_item(g, pid, city).is_some()))
                    })
                {
                    continue;
                }
                if Self::power_terrestrial_stations(g, pid, city, head.as_ref()) {
                    continue;
                }
                let mut offered: Vec<Item> = LASERS
                    .into_iter()
                    .map(|project| Item::Project {
                        project: Name::new(project),
                    })
                    .filter(|item| g.can_produce(pid, city, item))
                    .collect();
                let lagrange = Item::Project {
                    project: Name::new(LASERS[0]),
                };
                if lagrange_started
                    && offered.len() > 1
                    && head.as_ref() != Some(&lagrange)
                    && g.host_production_turns(city, &lagrange).is_some()
                {
                    offered.retain(|item| *item != lagrange);
                }
                let best = offered.into_iter().min_by(|a, b| {
                    Self::science_endgame_turns(g, pid, city, a)
                        .total_cmp(&Self::science_endgame_turns(g, pid, city, b))
                        .then_with(|| (head.as_ref() == Some(b)).cmp(&(head.as_ref() == Some(a))))
                });
                if let Some(item) = best {
                    if head.as_ref() != Some(&item) {
                        let starts_lagrange = item == lagrange;
                        if g.apply(pid, &Action::Produce { city, item }).is_ok() && starts_lagrange
                        {
                            lagrange_started = true;
                        }
                    }
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests;
