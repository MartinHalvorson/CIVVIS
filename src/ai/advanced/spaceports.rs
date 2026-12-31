//! The Science lane's launch sites: how many Spaceports it wants, which cities
//! carry them, and what those cities build.
//!
//! How many: `adaptive_science_spaceport_lane` and `science_spaceport_target`.
//! Which cities: a pad counts from the moment it is committed, whether it is
//! standing, placed or queued (`city_has_spaceport_commitment`,
//! `science_spaceport_commitments`), and the highest-production cities carry the
//! open slots (`spaceport_candidate`,
//! `science_spaceport_retained_cities`, `science_spaceport_city_is_admitted`).
//! What they build: `space_race_production` runs the pass, in which
//! `rebalance_science_spaceport_queues` replaces surplus or slower pads and
//! `repair_stalled_science_project_queues` reclaims a queue whose pad was
//! pillaged; `science_production` and `science_spaceport_production` choose the
//! items.
//!
//! The genes that adjust this live beside it, such as
//! `launch_pad_holds_its_queue.rs` and `science_victory_drive.rs`.
//!
//! Moved verbatim out of the `impl AdvancedAi` block in `advanced.rs`
//! (2026-11-06). Methods the rest of the controller calls are `pub(super)`; the
//! code is otherwise unchanged.

use super::*;
use crate::shared_sort::SharedSort;

/// A placed foundation or a queued pad takes precedence over a new site.
/// Within each group prefer larger production, then the smaller city id.
struct LaunchSite {
    committed: bool,
    production: f64,
    city: u32,
}

impl LaunchSite {
    fn rank(&self, other: &Self) -> std::cmp::Ordering {
        other
            .committed
            .cmp(&self.committed)
            .then_with(|| other.production.total_cmp(&self.production))
            .then_with(|| self.city.cmp(&other.city))
    }
}

impl AdvancedAi {
    /// The number of Spaceports the current Science plan is allowed to keep
    /// building. The milestones deliberately stage the investment; the hard
    /// cap is a guard for the generic production governor as well as the
    /// dedicated space-race pass.
    ///
    /// An adaptive controller has no explicit `victory_target`, so its
    /// ordinary Science commitment is the launch chain itself. Before that
    /// chain starts, the generic Spaceport valuation retains its historical
    /// behavior.
    pub(super) fn adaptive_science_spaceport_lane(&self, g: &Game, pid: usize) -> bool {
        if !self.victory_planning || self.victory_target.is_some() || !g.victory_conditions.science
        {
            return false;
        }
        LAUNCHES.into_iter().any(|project| {
            g.players[pid].science_projects.contains(project)
                || Self::science_project_is_queued(g, pid, project)
        })
    }

    fn science_spaceport_cap(&self, g: &Game, pid: usize, city_count: usize) -> usize {
        let completed = &g.players[pid].science_projects;
        let fourth_pad_ready = completed.contains("exoplanet_expedition")
            || Self::science_project_is_queued(g, pid, "exoplanet_expedition")
            || (self.large_no_barbarians_planning_game(g)
                && (completed.contains("launch_moon_landing")
                    || completed.contains("launch_mars_colony")
                    || Self::science_project_is_queued(g, pid, "launch_mars_colony")));
        if self.plays_planning_rules() && city_count >= 8 && fourth_pad_ready {
            SCIENCE_SPACEPORT_CAP + 1
        } else {
            SCIENCE_SPACEPORT_CAP
        }
    }

    pub(super) fn science_spaceport_target(&self, g: &Game, pid: usize) -> usize {
        let city_count = g.player_city_ids(pid).len();
        if city_count == 0 {
            return 0;
        }
        let completed = &g.players[pid].science_projects;
        let earth_satellite_started = !completed.contains("launch_earth_satellite")
            && Self::science_project_is_queued(g, pid, "launch_earth_satellite");
        let moon_started_or_done = completed.contains("launch_moon_landing")
            || Self::science_project_is_queued(g, pid, "launch_moon_landing");
        let mars_started_or_done = completed.contains("launch_mars_colony")
            || Self::science_project_is_queued(g, pid, "launch_mars_colony");
        let exoplanet_started_or_done = completed.contains("exoplanet_expedition")
            || Self::science_project_is_queued(g, pid, "exoplanet_expedition");
        let large_nobarb = self.large_no_barbarians_planning_game(g);
        let adaptive_science = self.adaptive_science_spaceport_lane(g, pid);
        let desired = if self.science_drive_active()
            || (self.victory_planning
                && (self.space_race_lane(g, pid)
                    || self.raced_target() == Some(VictoryTarget::Science)))
            || adaptive_science
        {
            // The drive starts its second pad as soon as the Earth Satellite
            // is underway (or once Pad #1 is committed and Satellites is known
            // on large No-Barbarians boards). Shift Pads #3 and #4 one launch
            // earlier on large No-Barbarians empires so all 3-4 pads stand
            // ready to run parallel Laser Stations the turn Exoplanet launches.
            let pad4_ready = exoplanet_started_or_done
                || (large_nobarb
                    && (completed.contains("launch_moon_landing") || mars_started_or_done));
            let pad3_ready = Self::science_project_is_queued(g, pid, "launch_mars_colony")
                || (self.plays_planning_rules() && city_count >= 6 && moon_started_or_done)
                || (large_nobarb
                    && city_count >= 6
                    && completed.contains("launch_earth_satellite"));
            let pad2_ready = earth_satellite_started
                || (large_nobarb
                    && city_count >= 6
                    && Self::science_spaceport_commitments(g, pid) >= 1
                    && g.players[pid].techs.contains(&crate::name!("satellites")));
            Self::science_drive_desired_pads(g, pid).max(
                if self.plays_planning_rules() && city_count >= 8 && pad4_ready {
                    4
                } else if self.victory_planning && pad3_ready {
                    3
                } else if pad2_ready {
                    2
                } else {
                    1
                },
            )
        } else if self.space_race_lane(g, pid)
            || self.raced_target() == Some(VictoryTarget::Science)
        {
            if completed.contains("launch_mars_colony") {
                3
            } else if completed.contains("launch_moon_landing") {
                2
            } else {
                1
            }
        } else {
            1
        };
        desired
            .min(self.science_spaceport_cap(g, pid, city_count))
            .min(city_count)
    }

    /// A standing Spaceport keeps a city busy with one project at a time;
    /// another one there cannot create useful parallelism.
    pub(super) fn city_has_spaceport(g: &Game, cid: u32) -> bool {
        let pad = crate::name!("spaceport");
        g.cities[&cid]
            .districts
            .keys()
            .any(|district| g.district_family(*district) == pad)
    }

    /// A placed district is a commitment before it is a completed district.
    /// Civilization VI removes the district from the production queue as soon
    /// as the player chooses its plot, while the host state reports the plot
    /// as `complete: false`. The mirror preserves that fact on the tile, not
    /// in `City::districts` or `City::queue`.
    pub(super) fn city_has_spaceport_foundation(g: &Game, cid: u32) -> bool {
        let pad = crate::name!("spaceport");
        g.cities[&cid].owned_tiles.iter().any(|position| {
            g.map
                .get(*position)
                .and_then(|tile| tile.district_foundation.as_ref())
                .is_some_and(|foundation| g.district_family(foundation.district) == pad)
        })
    }

    /// A queued Spaceport is a real future launch site even when another item
    /// precedes it in the city queue.
    fn city_queues_spaceport(g: &Game, cid: u32) -> bool {
        let pad = crate::name!("spaceport");
        g.cities[&cid].queue.iter().any(|item| {
            matches!(item, Item::District { district, .. }
                if g.district_family(*district) == pad)
        })
    }

    /// An uncompleted launch project is a real race commitment as soon as it
    /// is in a city queue. It can sit behind another item while the first pad
    /// is still finishing that item, but the next Spaceport can already be
    /// built in parallel in another city.
    pub(super) fn science_project_is_queued(g: &Game, pid: usize, project: &str) -> bool {
        g.cities.with_ids_for_owner(pid, |ids| {
            ids.iter().any(|cid| {
                let mut queue = g.cities[cid].queue.iter();
                queue.any(
                    |item| matches!(item, Item::Project { project: queued } if queued == project),
                )
            })
        })
    }

    /// A city can expose the same in-progress pad through both the queue and
    /// its foundation on a native board. Count the city once, so changing the
    /// queue item does not turn one placed pad into two commitments.
    pub(super) fn city_has_spaceport_commitment(g: &Game, cid: u32) -> bool {
        Self::city_has_spaceport(g, cid)
            || Self::city_queues_spaceport(g, cid)
            || Self::city_has_spaceport_foundation(g, cid)
    }

    /// Count every standing, placed, and queued Spaceport. Queue depth matters:
    /// a pad behind a project still consumes one of the race's deliberately
    /// small launch-site budget, and a placed foundation remains committed
    /// after Civilization VI removes it from the queue.
    pub(super) fn science_spaceport_commitments(g: &Game, pid: usize) -> usize {
        g.player_city_ids(pid)
            .into_iter()
            .filter(|cid| Self::city_has_spaceport_commitment(g, *cid))
            .count()
    }

    fn spaceport_family_unlocked(g: &Game, pid: usize) -> bool {
        let pad = crate::name!("spaceport");
        let player = &g.players[pid];
        g.rules.districts.iter().any(|(&district, spec)| {
            g.district_family(district) == pad
                && spec.buildable
                && spec
                    .unique_to
                    .as_deref()
                    .is_none_or(|civ| g.owns_civ_unique(pid, civ))
                && spec.tech.as_ref().is_none_or(|t| player.techs.contains(t))
                && spec
                    .civic
                    .as_ref()
                    .is_none_or(|c| player.civics.contains(c))
        })
    }

    /// Completed pads are permanent. Only unfinished cities can compete
    /// for the rest of the launch sites.
    fn unfilled_spaceports(&self, g: &Game, pid: usize, cities: &[u32]) -> usize {
        let completed = cities
            .iter()
            .filter(|&&cid| Self::city_has_spaceport(g, cid))
            .count();
        self.science_spaceport_target(g, pid)
            .saturating_sub(completed)
    }

    fn spaceport_candidate(g: &Game, pid: usize) -> impl Fn(u32, bool) -> Option<LaunchSite> + '_ {
        let pad = crate::name!("spaceport");
        let player = &g.players[pid];
        let pad_unlocked = g.rules.districts.get_interned(pad).is_some_and(|spec| {
            spec.buildable
                && spec.tech.as_ref().is_none_or(|t| player.techs.contains(t))
                && spec
                    .civic
                    .as_ref()
                    .is_none_or(|c| player.civics.contains(c))
        });
        move |city, committed_only| {
            if Self::city_has_spaceport(g, city) {
                return None;
            }
            let committed = Self::city_has_spaceport_commitment(g, city);
            if !(committed
                || (!committed_only
                    && pad_unlocked
                    && g.district_sites(city, pad).into_iter().any(|pos| {
                        g.can_produce(pid, city, &Item::District { district: pad, pos })
                    })))
            {
                return None;
            }
            Some(LaunchSite {
                committed,
                production: g.city_yields(city).production,
                city,
            })
        }
    }

    /// The unfinished launch-site cities the plan should retain.
    pub(super) fn science_spaceport_retained_cities(&self, g: &Game, pid: usize) -> BTreeSet<u32> {
        let cities = g.player_city_ids(pid);
        let remaining = self.unfilled_spaceports(g, pid, &cities);
        if remaining == 0 {
            return BTreeSet::new();
        }
        let _memo = g.query_memo();
        let candidate = Self::spaceport_candidate(g, pid);
        let mut candidates: Vec<_> = cities
            .into_iter()
            .filter_map(|city| candidate(city, false))
            .collect();
        candidates.sort_by_shared(LaunchSite::rank);
        candidates
            .into_iter()
            .take(remaining)
            .map(|site| site.city)
            .collect()
    }

    /// Whether this city is one of the highest-production cities still needed
    /// for a Science Spaceport. This is consulted by the generic production
    /// scorer, which otherwise sees each city in isolation and can start a
    /// fourth (or seventh) pad after the dedicated pass has done its work.
    pub(super) fn science_spaceport_city_is_admitted(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
    ) -> bool {
        let cities = g.player_city_ids(pid);
        let mut remaining = self.unfilled_spaceports(g, pid, &cities);
        if remaining == 0 || !cities.contains(&cid) {
            return false;
        }
        let _memo = g.query_memo();
        let candidate = Self::spaceport_candidate(g, pid);
        let Some(wanted) = candidate(cid, false) else {
            return false;
        };
        // The generic governor asks only about this city. Once enough
        // better sites are known, later cities cannot put it back in.
        // Only another committed site can displace a queued or placed pad.
        for other in cities
            .into_iter()
            .filter(|&city| city != cid)
            .filter_map(|city| candidate(city, wanted.committed))
        {
            if other.rank(&wanted).is_lt() {
                remaining -= 1;
                if remaining == 0 {
                    return false;
                }
            }
        }
        true
    }

    /// Replace surplus or slower in-progress Spaceports with the best useful
    /// local work. `Action::Produce` banks the paused district progress, so a
    /// future genuine need can resume it; meanwhile the city can finish its
    /// research/production infrastructure or, once that is exhausted, run a
    /// deliberately valued district project.
    pub(super) fn rebalance_science_spaceport_queues(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        let pad = crate::name!("spaceport");
        let has_queued_spaceport = g.cities.values().any(|city| {
            city.owner == pid
                && matches!(
                    city.queue.first(),
                    Some(Item::District { district, .. }) if g.district_family(*district) == pad
                )
        });
        if !has_queued_spaceport {
            return;
        }
        let retained = self.science_spaceport_retained_cities(g, pid);
        let city_ids = g.player_city_ids(pid);
        let completed = city_ids
            .iter()
            .filter(|cid| Self::city_has_spaceport(g, **cid))
            .count();
        let target = self
            .science_spaceport_target(g, pid)
            .max(completed)
            .min(self.science_spaceport_cap(g, pid, city_ids.len()));
        let excess: Vec<u32> = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| {
                // Civilization VI repairs a district by producing it at its
                // plot, and the mirror reads that head back as a Spaceport. A
                // city has one at most: one that stands is under repair.
                !retained.contains(cid)
                    && !Self::city_has_spaceport(g, *cid)
                    && matches!(
                        g.cities[cid].queue.first(),
                        Some(Item::District { district, .. })
                            if g.district_family(*district) == pad
                    )
            })
            .collect();
        if excess.is_empty() {
            return;
        }

        let mut counts = self.counts(g, pid);
        for cid in excess {
            let replacement = {
                let _memo = g.query_memo();
                let items: Vec<Item> = g
                    .producible_items(pid, cid)
                    .into_iter()
                    .filter(|item| {
                        !matches!(item, Item::District { district, .. }
                            if g.district_family(*district) == pad)
                    })
                    .collect();
                let normally_valued = items
                    .iter()
                    .cloned()
                    .map(|item| {
                        let value = self.card_boosted_value(
                            g,
                            pid,
                            cid,
                            &item,
                            self.production_value(g, pid, cid, &item, plan, &counts),
                        );
                        (value, format!("{item:?}"), item)
                    })
                    .filter(|(value, _, _)| *value > -1_000.0)
                    .max_by(|left, right| {
                        left.0
                            .total_cmp(&right.0)
                            .then_with(|| right.1.cmp(&left.1))
                    });
                // Every ordinary production score can correctly go negative
                // late in a game. That must not leave
                // an already-illegal fourth Spaceport running, though. In
                // that exceptional case reclaim the queue for a concrete
                // repair/building, a Builder, or finally a Science/Industrial
                // project. The ordinary scorer above remains the route used
                // whenever it has a viable local choice.
                normally_valued.or_else(|| {
                    items
                        .into_iter()
                        .filter_map(|item| {
                            let fallback_rank = match &item {
                                Item::Repair { .. } => 4,
                                Item::Building { .. } => 3,
                                Item::Unit { unit } if *unit == "builder" => 2,
                                Item::Project { project }
                                    if g.rules.projects.get(project).is_some_and(|spec| {
                                        spec.district.is_some_and(|district| {
                                            matches!(
                                                g.district_family(district).as_str(),
                                                "campus" | "industrial_zone"
                                            )
                                        })
                                    }) =>
                                {
                                    1
                                }
                                _ => return None,
                            };
                            Some((fallback_rank, format!("{item:?}"), item))
                        })
                        .max_by(|left, right| {
                            left.0.cmp(&right.0).then_with(|| right.1.cmp(&left.1))
                        })
                        .map(|(_, description, item)| (0.0, description, item))
                })
            };
            let Some((score, _, item)) = replacement else {
                continue;
            };
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: item.clone(),
                },
            )
            .is_err()
            {
                continue;
            }
            if self.journal().wants(crate::reasoning::Level::Decision) {
                let city_name = g.cities[&cid].name.clone();
                think!(self.journal(), Cities, Decision,
                       "{} replaces an excess Spaceport", city_name;
                       "the Science plan keeps at most {target} launch sites; {} is worth {score:.0}",
                       Self::plain_item(&item));
            }
            counts.add_item(g, &item);
        }
    }

    /// The science lane's production pass: on planning seats, schedule active
    /// endgame launches first so `science_spaceport_target` reflects newly
    /// queued launches before excess Spaceports are rebalanced; frozen/legacy
    /// seats preserve the historical rebalance-first order.
    pub(super) fn space_race_production(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !g.victory_conditions.science
            || (self.victory_target == Some(VictoryTarget::Domination)
                && !self.science_endgame_allowed(g, pid))
        {
            return;
        }
        if self.plays_planning_rules() && self.schedule_science_endgame(g, pid) {
            self.rebalance_science_spaceport_queues(g, pid, plan);
            self.science_spaceport_production(g, pid);
            self.repair_stalled_science_project_queues(g, pid);
            return;
        }
        self.rebalance_science_spaceport_queues(g, pid, plan);
        self.science_production(g, pid);
        self.repair_stalled_science_project_queues(g, pid);
    }

    /// Reclaim a committed science queue whose Spaceport has been pillaged.
    ///
    /// `Game::process_city` correctly stalls a launch project while every
    /// Spaceport in that city is pillaged, but the strategic governor normally
    /// treats a non-empty queue as a commitment and never asks the repair menu
    /// again. That makes a spy or raid turn a recoverable infrastructure loss
    /// into an indefinitely frozen race: `Item::Repair { repair: "district" }`
    /// is legal, but the queue head hides it. Switching through `Produce` banks
    /// the project's progress by its normal item key, repairs the launch site,
    /// and lets the next science pass resume the same rung.
    pub(super) fn repair_stalled_science_project_queues(&self, g: &mut Game, pid: usize) {
        let is_science_project = Game::is_space_race_project;
        if !g.cities.values().any(|city| {
            city.owner == pid
                && matches!(
                    city.queue.first(),
                    Some(Item::Project { project }) if is_science_project(project)
                )
        }) {
            return;
        }
        if self.raced_target() != Some(VictoryTarget::Science)
            && !self.science_endgame_committed(g, pid)
        {
            return;
        }
        for cid in g.player_city_ids(pid) {
            let Some(Item::Project { project }) = g.cities[&cid].queue.first() else {
                continue;
            };
            if !is_science_project(project) {
                continue;
            }
            let spaceports: Vec<crate::Pos> = g.cities[&cid]
                .districts
                .iter()
                .filter_map(|(district, position)| {
                    (g.district_family(*district) == "spaceport").then_some(*position)
                })
                .collect();
            if spaceports.is_empty()
                || spaceports
                    .iter()
                    .any(|position| !g.map.tiles[position].pillaged)
            {
                continue;
            }
            let Some(repair) = spaceports.into_iter().find_map(|position| {
                let repair = Item::Repair {
                    repair: crate::name!("district"),
                    pos: position,
                };
                g.can_produce(pid, cid, &repair).then_some(repair)
            }) else {
                continue;
            };
            let project_name = project.to_string();
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: repair.clone(),
                },
            )
            .is_ok()
                && self.journal().wants(crate::reasoning::Level::Decision)
            {
                think!(self.journal(), Cities, Decision,
                    "{} repairs its pillaged Spaceport before resuming {}",
                    g.cities[&cid].name, project_name;
                    "the committed launch queue was stalled because every Spaceport district was inactive; its progress remains banked by item");
            }
        }
    }

    pub(super) fn science_production(&self, g: &mut Game, pid: usize) {
        if !g.victory_conditions.science
            || (self.victory_target == Some(VictoryTarget::Domination)
                && !self.science_endgame_allowed(g, pid))
        {
            return;
        }
        if self.schedule_science_endgame(g, pid) {
            self.science_spaceport_production(g, pid);
            return;
        }
        let spaceport = crate::name!("spaceport");
        let has_standing_spaceport = g
            .cities
            .values()
            .any(|city| city.owner == pid && city.districts.contains_key(spaceport));
        if !has_standing_spaceport {
            self.science_spaceport_production(g, pid);
            return;
        }
        // See `lane_space_race`: every gate below asks for an EXPLICITLY
        // assigned Science target, so the adaptive agent production ships —
        // which has no target at all — races the space race at one pad, and
        // only in a city with nothing else queued. One answer per turn; the
        // three tests below read it.
        let races_science = self.space_race_lane(g, pid);
        let open = Self::open_launches(g, pid);
        let unclaimed = |project: &&&str| !Self::science_project_is_queued(g, pid, project);
        let project = match open.first() {
            // Only the parts of a colony can be open together.
            Some(first) => open.iter().find(unclaimed).unwrap_or(first),
            None => "lagrange_laser_station",
        };
        let project_item = Item::Project {
            project: Name::new(project),
        };
        let parallel_project = matches!(
            project,
            "lagrange_laser_station" | "terrestrial_laser_station"
        );
        let already_queued = !parallel_project
            && g.player_city_ids(pid).iter().any(|cid| {
                matches!(
                    g.cities[cid].queue.first(),
                    Some(Item::Project { project: queued }) if queued == project
                )
            });
        if !already_queued {
            let project_city = {
                let _memo = g.query_memo();
                g.player_city_ids(pid)
                    .into_iter()
                    .filter(|cid| {
                        g.cities[cid]
                            .districts
                            .contains_key(crate::name!("spaceport"))
                            && g.can_produce(pid, *cid, &project_item)
                            && !matches!(
                                g.cities[cid].queue.first(),
                                Some(Item::Project { project: queued }) if queued == project
                            )
                            && (races_science
                                || self.raced_target() == Some(VictoryTarget::Science)
                                || g.cities[cid].queue.is_empty())
                    })
                    .min_by(|a, b| {
                        if races_science || self.raced_target() == Some(VictoryTarget::Science) {
                            Self::science_project_build_turns(g, pid, *a, &project_item)
                                .total_cmp(&Self::science_project_build_turns(
                                    g,
                                    pid,
                                    *b,
                                    &project_item,
                                ))
                                .then_with(|| a.cmp(b))
                        } else {
                            g.city_yields(*b)
                                .production
                                .total_cmp(&g.city_yields(*a).production)
                                .then_with(|| a.cmp(b))
                        }
                    })
            };
            if let Some(city) = project_city {
                let _ = g.apply(
                    pid,
                    &Action::Produce {
                        city,
                        item: project_item,
                    },
                );
                return;
            }
        }

        self.science_spaceport_production(g, pid);
    }

    fn science_spaceport_production(&self, g: &mut Game, pid: usize) {
        if !Self::spaceport_family_unlocked(g, pid) {
            return;
        }
        // Choosing the pad is a read: one memo for the whole sweep, dropped
        // before the claim below writes. See `Game::query_memo`.
        let memo = g.query_memo();
        // ★★★ THE RACE WAS READ EVERY TURN TO DECIDE ABOUT A PAD NO CITY COULD
        // BUILD. `space_race_lane` is `victory_focus`, which derives the whole
        // lane table — every major's culture, tourism and science — and it
        // was the first line of this pass: 2.8% of a site game's thread
        // (`docs/SIMULATOR_PERFORMANCE.md`, 2026-11-11), most of it on the
        // hundred-odd turns before Rocketry, when the loop below admits no
        // city and returns having asked for nothing. It is only read to
        // decide whether a city with work queued may still take the pad, so
        // it is asked there, once, the first time a city gets that far, and
        // after the two cheaper halves of the same test. A read of the same
        // board, so the answer is the one the first line would have had.
        let mut races_science: Option<bool> = None;
        let city_ids = g.player_city_ids(pid);
        if Self::science_spaceport_commitments(g, pid) >= self.science_spaceport_target(g, pid) {
            return;
        }
        let retained = self.science_spaceport_retained_cities(g, pid);
        let mut best: Option<(f64, u32, Pos)> = None;
        for cid in city_ids {
            if Self::city_has_spaceport_commitment(g, cid) {
                continue;
            }
            if !retained.contains(&cid) {
                continue;
            }
            if self.raced_target() != Some(VictoryTarget::Science)
                && !g.cities[&cid].queue.is_empty()
                && !*races_science.get_or_insert_with(|| self.space_race_lane(g, pid))
            {
                continue;
            }
            for item in g.producible_items(pid, cid) {
                let Item::District { district, pos } = item else {
                    continue;
                };
                if g.district_family(district) != "spaceport"
                    || Self::modeled_spaceport_avoids_lowland(g, pid, cid, pos)
                {
                    continue;
                }
                let production = g.city_yields(cid).production;
                if best
                    .map(|old| {
                        production > old.0 || (production == old.0 && (cid, pos) < (old.1, old.2))
                    })
                    .unwrap_or(true)
                {
                    best = Some((production, cid, pos));
                }
            }
        }
        drop(memo);
        if let Some((_, city, pos)) = best {
            let _ = g.apply(
                pid,
                &Action::Produce {
                    city,
                    item: Item::District {
                        district: crate::name!("spaceport"),
                        pos,
                    },
                },
            );
        }
    }
}

#[cfg(test)]
#[path = "spaceports_tests.rs"]
mod tests;

#[cfg(test)]
mod admission_tests;
