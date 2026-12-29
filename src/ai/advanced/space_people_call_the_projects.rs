//! `space-people-call-the-projects`: while a Great Person who speeds the space
//! race is on offer, a Science seat's Industrial Zones or Campuses run the
//! repeatable district project that earns that class's points.
//!
//! **Why (live Deity, 2026-11-05/06).** Project speed decides the race, and one
//! person sets it. Against its city's Production the near-win 154934Z built all
//! four projects about 2.2 times as fast as the rule (Kwolek), 125414Z went from
//! 1.1 to 2.0 the moment von Braun landed, and 003458Z, 011222Z and 001520Z,
//! with neither, spent 11-13 turns on the Moon alone. Host rows: Kwolek and von
//! Braun are `GREATPERSON_SPACE_RACE_PRODUCTION_RATE_LARGE`, +100% on every
//! space project; Korolev and Sagan grant 1500 and 3000 Production (scaled by
//! speed) into a project.
//!
//! All four are offered in nearly every game, and rivals take them: von Braun
//! went to a rival 15 times of 19 and to us once, Kwolek 23 of 27. He stood on
//! offer for 18-20 turns in 003458Z and 011222Z while the Engineer class earned
//! +10 a turn against a price of 660. Faith cannot bridge that at about 10 a
//! point. But Industrial Zone Logistics and Campus Research Grants pay these
//! same points: 55-69 at t165-180 on live completions, for 138 Production, with
//! 15% back in Gold or Science. Across every offer window of the last 11 games
//! Logistics ran on 0 city-turns, beside 26-73 city-turns of military units and
//! 150-300 empire Production a turn. Taking the person also keeps the doubling
//! from the rival racer who would otherwise hold it.
//!
//! **What the gene does.** On a Science aim, with Rocketry known, the person on
//! offer picks the project: von Braun or Kwolek first, then Korolev or Sagan,
//! the nearest first, and only within [`SPACE_PERSON_MAX_MISSING`] points. Up to
//! [`SPACE_PERSON_CITIES`] of the most productive cities that can run it take it
//! at the head of their queue, no more than the points still missing call for.
//! A city must be safe, and its head must be work no other claim wants
//! ([`AdvancedAi::queue_claim_may_displace`]), and it must not have taken this
//! claim's item away lately ([`AdvancedAi::queue_claim_open`]).
//! [`AdvancedAi::space_person_project_holds`] keeps the project against the
//! governor's rescoring while the call stands. The call ends when the person is
//! recruited, by us or a rival. Off, nothing changes.
//!
//! **Why the two queue rules.** The first live carrier of
//! `sea-scout-claims-the-queue`, civvis-20261106T015754Z, claimed 37 times in a
//! game. At Tuban the Campus building, the Plaza tier, the backlog Builder and
//! the sea scout each retook the head about three times a turn. A claim runs
//! every frame and none of them knows of the others, and "it keeps its progress"
//! takes the loser out of the queue, so it reads as missing and claims again.
//! The Quadrireme never finished and the Intelligence Agency slipped. So a claim
//! leaves other claims' work alone, and a city that took a claim's item away is
//! left alone for [`QUEUE_CLAIM_RETRY`] turns, unless its queue has run dry. A
//! one-frame replay cannot show this: judge carriers on claims per game.

use super::*;
use crate::shared_sort::SharedSort;

fn offered_individual_matches(g: &Game, pid: usize, kind: &str, individual: &str) -> bool {
    if let Some(live) = g.live_great_person_offer_individual(pid, kind) {
        return live == individual;
    }
    if !g.players[pid]
        .live_great_person_offer_individuals
        .is_empty()
    {
        return false;
    }
    g.current_great_person(kind).is_some_and(|(id, spec)| {
        id == individual || spec.name.to_ascii_lowercase().replace(' ', "_") == individual
    })
}

/// Who the space race wants, the class that earns them and the project that
/// earns that class. The two doublings come first, then the two lump grants,
/// then Robert Goddard (+20% Space Race project Production and Rocketry
/// Eureka, arriving in the Modern Era); see the module.
const SPACE_PEOPLE: [(&str, &str, &str); 5] = [
    ("engineer", "wernher_von_braun", "industrial_zone_logistics"),
    ("scientist", "stephanie_kwolek", "campus_research_grants"),
    ("engineer", "sergei_korolev", "industrial_zone_logistics"),
    ("scientist", "carl_sagan", "campus_research_grants"),
    ("engineer", "robert_goddard", "industrial_zone_logistics"),
];

/// The doublings at the head of [`SPACE_PEOPLE`]; a lump grant waits for them.
const SPACE_PEOPLE_DOUBLINGS: usize = 2;

/// Most cities on one call at once. Three projects of about 60 points every
/// four turns plus the class's own income close a typical gap in nine or ten
/// turns, inside most offer windows.
const SPACE_PERSON_CITIES: usize = 3;

/// What one project pays in the window, from live completions of 55-69 points
/// at t165-180. Only sizes how many cities a gap needs.
const SPACE_PERSON_PROJECT_POINTS: f64 = 60.0;

/// The largest gap worth chasing: twelve projects. Sagan at 1,685 with 420
/// points banked is not in reach before a rival takes him.
const SPACE_PERSON_MAX_MISSING: f64 = 720.0;

/// The attack memory a claiming city must be clear of, as the other claims.
const SPACE_PERSON_ATTACK_MEMORY: u32 = 4;

/// How long a city stays out of a claim that it took back, in turns. Long enough
/// for whatever displaced the item to finish, so the claim moves to another city
/// or waits instead of fighting for the head every frame.
const QUEUE_CLAIM_RETRY: u32 = 6;

/// This gene's name in [`AdvancedAi::note_queue_claim`].
const SPACE_PERSON_CLAIM: &str = "space-person";

/// One live call for a space-race person.
struct SpacePersonCall {
    individual: &'static str,
    project: &'static str,
    missing: f64,
}

impl AdvancedAi {
    /// The Great People screen separates recruitment from activation. Each
    /// space specialist needs a completed Spaceport to *act*. In the native
    /// 092403Z game we had 825 of Sagan's 660 points on t152, lost his offer
    /// on t153 and opened our Spaceport on t157. Bank the person on the way
    /// to the pad. Allow a paid bid only once we know Rocketry, when this
    /// strategy also starts spending Production on the race.
    ///
    /// On the planning copy alone, lift a sole Spaceport requirement for the
    /// same named offer. The ordinary recruit and patronage paths still check
    /// the cost and reserves. The host checks the actual claim and retains
    /// every activation requirement on the resulting unit.
    pub fn native_plan_for_space_people(
        &self,
        planned: &mut Game,
        state: &crate::mirror::StateSnapshot,
    ) {
        let pid = crate::game::MIRRORED_SEAT;
        if !self.space_people_call_the_projects
            || !planned.victory_conditions.science
            || self.raced_target() != Some(VictoryTarget::Science)
            || self.lane_lost
            || state.turn != planned.turn
        {
            return;
        }
        let rocketry = planned.players[pid]
            .techs
            .contains(&crate::name!("rocketry"));
        if !rocketry && !planned.players[pid].techs.contains(&crate::name!("flight")) {
            return;
        }
        let (Some(offers), Some(costs)) = (&state.great_person_offers, &state.great_person_costs)
        else {
            return;
        };
        for &(kind, individual, _) in &SPACE_PEOPLE {
            if planned.live_great_person_offer_blocker(pid, kind).is_none()
                || planned.live_great_person_offer_individual(pid, kind) != Some(individual)
                || !planned.great_person_class_offered_now(pid, kind)
            {
                continue;
            }
            let class = format!("GREAT_PERSON_CLASS_{}", kind.to_ascii_uppercase());
            let (Some(offer), Some(&cost)) = (offers.get(&class), costs.get(&class)) else {
                continue;
            };
            let named = offer
                .individual
                .as_deref()
                .and_then(|name| name.strip_prefix("GREAT_PERSON_INDIVIDUAL_"));
            if !named.is_some_and(|name| name.eq_ignore_ascii_case(individual))
                || offer.required_district.as_deref() != Some("DISTRICT_SPACEPORT")
                || offer.required_missing_building.is_some()
                || offer.required_great_work.is_some()
                || cost <= 0.0
                || cost != planned.gp_cost(pid, kind)
            {
                continue;
            }
            let player = &mut planned.players[pid];
            if rocketry || player.gpp.get(kind).is_some_and(|points| *points >= cost) {
                player.live_great_person_offer_blockers.remove(kind);
            }
        }
    }

    /// The space-race person this seat should earn now, if any. See the module.
    fn space_person_called(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<SpacePersonCall> {
        let ext_projects = self.plays_planning_rules();
        let lane_ok = self.raced_target() == Some(VictoryTarget::Science)
            || (ext_projects
                && g.victory_conditions.science
                && (self.science_endgame_lane_committed(g, pid)
                    || (self.active_victory_target(g).is_none()
                        && plan.strategy == GrandStrategy::Science)));
        if (!self.space_people_call_the_projects && !ext_projects)
            || !lane_ok
            || plan.strategy == GrandStrategy::Recovery
        {
            return None;
        }
        let has_rocketry = g.players[pid].techs.contains(&crate::name!("rocketry"));
        let has_industrialization = g.players[pid]
            .techs
            .contains(&crate::name!("industrialization"));
        if !has_rocketry && !has_industrialization {
            return None;
        }
        SPACE_PEOPLE
            .iter()
            .enumerate()
            .filter_map(|(rank, &(kind, individual, project))| {
                // Goddard is a Modern Era Great Engineer who grants Rocketry's
                // Eureka plus permanent +20% Space Race Production, so call
                // him as soon as Industrialization unlocks; the Atomic/Info
                // four still wait on Rocketry.
                let tech_ready = if individual == "robert_goddard" {
                    has_rocketry || has_industrialization
                } else {
                    has_rocketry
                };
                if !tech_ready {
                    return None;
                }
                let offered = g.great_person_class_offered_now(pid, kind)
                    && if ext_projects {
                        offered_individual_matches(g, pid, kind, individual)
                    } else {
                        g.live_great_person_offer_individual(pid, kind) == Some(individual)
                    };
                if !offered {
                    return None;
                }
                let points = g.players[pid].gpp.get(kind).copied().unwrap_or(0.0);
                let missing = (g.gp_cost(pid, kind) - points).max(0.0);
                let tier = if rank < SPACE_PEOPLE_DOUBLINGS {
                    0u8
                } else if individual == "robert_goddard" {
                    2u8
                } else {
                    1u8
                };
                (missing > f64::EPSILON && missing <= SPACE_PERSON_MAX_MISSING).then_some((
                    tier,
                    missing,
                    SpacePersonCall {
                        individual,
                        project,
                        missing,
                    },
                ))
            })
            .min_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)))
            .map(|(_, _, call)| call)
    }

    /// Whether a queue claim may take the head from `head`: what a steal Spy
    /// would displace, less the work other claims keep there every frame. That
    /// is the Plaza's tiers and the Intelligence Agency above all, the Campus
    /// chain, power, the Spaceport and the backlog Builder. See the module.
    pub(super) fn queue_claim_may_displace(g: &Game, head: &Item) -> bool {
        if !Self::spy_displaces(g, head) {
            return false;
        }
        let claimed_family = |family: Name| {
            family == crate::name!("campus")
                || family == crate::name!("spaceport")
                || family == crate::name!("government_plaza")
        };
        match head {
            Item::Building { building } => {
                !building.as_str().contains("power_plant")
                    && g.rules.buildings.get(building).is_none_or(|spec| {
                        spec.district
                            .is_none_or(|district| !claimed_family(g.district_family(district)))
                    })
            }
            Item::District { district, .. } => !claimed_family(g.district_family(*district)),
            Item::Unit { unit } => *unit != "builder",
            _ => true,
        }
    }

    /// Whether `claim` may take `cid` now: it has not claimed there, or
    /// [`QUEUE_CLAIM_RETRY`] turns have passed, or the queue has since run dry.
    /// Never twice in a turn, whatever the queue reads. See the module.
    pub(super) fn queue_claim_open(&self, g: &Game, claim: &'static str, cid: u32) -> bool {
        self.queue_claim_turns
            .get(&(cid, claim))
            .is_none_or(|turn| {
                g.turn >= turn + QUEUE_CLAIM_RETRY
                    || (g.turn > *turn && g.cities[&cid].queue.is_empty())
            })
    }

    /// Remember that `claim` took `cid` this turn.
    pub(super) fn note_queue_claim(&mut self, g: &Game, claim: &'static str, cid: u32) {
        self.queue_claim_turns.insert((cid, claim), g.turn);
    }

    /// Whether `cid` is safe and can run `item`.
    fn space_person_city_is_clear(
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        cid: u32,
        item: &Item,
    ) -> bool {
        let city = &g.cities[&cid];
        let attacked = city.last_attacked > 0
            && g.turn.saturating_sub(city.last_attacked) <= SPACE_PERSON_ATTACK_MEMORY;
        plan.threatened_city != Some(cid) && !attacked && g.can_produce(pid, cid, item)
    }

    /// Put the called project at the head of the most productive clear cities,
    /// no more of them than the missing points need. See the module.
    pub(super) fn claim_queues_for_the_space_people(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if let Some(call) = self.space_person_called(g, pid, plan) {
            let item = Item::Project {
                project: Name::new(call.project),
            };
            let cities = g.player_city_ids(pid);
            let running = cities
                .iter()
                .filter(|cid| g.cities[cid].queue.first() == Some(&item))
                .count();
            let wanted = ((call.missing / SPACE_PERSON_PROJECT_POINTS).ceil() as usize)
                .min(SPACE_PERSON_CITIES);
            if running < wanted {
                let mut open: Vec<(f64, u32)> = cities
                    .into_iter()
                    .filter(|cid| {
                        let head = g.cities[cid].queue.first();
                        let industrial_head = self.plays_planning_rules()
                            && head.is_some_and(|head| match head {
                                Item::District { district, .. } => {
                                    g.district_family(*district) == crate::name!("industrial_zone")
                                }
                                Item::Building { building } => {
                                    g.rules.buildings.get(building).is_some_and(|spec| {
                                        spec.district.is_some_and(|district| {
                                            g.district_family(district)
                                                == crate::name!("industrial_zone")
                                        })
                                    })
                                }
                                _ => false,
                            });
                        head != Some(&item)
                            && !industrial_head
                            && !(self.plays_planning_rules()
                                && self.launch_pad_holds_city(g, pid, *cid))
                            && head.is_none_or(|head| Self::queue_claim_may_displace(g, head))
                            && self.queue_claim_open(g, SPACE_PERSON_CLAIM, *cid)
                            && Self::space_person_city_is_clear(g, pid, plan, *cid, &item)
                    })
                    .map(|cid| (g.city_yields(cid).production, cid))
                    .collect();
                open.sort_by_shared(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
                for (_, city) in open.into_iter().take(wanted - running) {
                    let displaced = g.cities[&city]
                        .queue
                        .first()
                        .map(Self::plain_item)
                        .unwrap_or_else(|| "nothing".to_string());
                    if g.apply(
                        pid,
                        &Action::Produce {
                            city,
                            item: item.clone(),
                        },
                    )
                    .is_ok()
                    {
                        self.note_queue_claim(g, SPACE_PERSON_CLAIM, city);
                        *g.players[pid]
                            .counters
                            .entry("space_person_project_claims".to_string())
                            .or_insert(0) += 1;
                        think!(self.journal(), Economy, Decision,
                               "{} runs {} for {}", g.cities[&city].name,
                               Self::plain_item(&item), crate::reasoning::plain(call.individual);
                               "space-people-call-the-projects: it goes ahead of {displaced}; {:.0} points \
                                short, and a rival who takes this person doubles their own launches",
                               call.missing);
                    }
                }
            }
        }
        self.claim_mature_science_idle_queues(g, pid, plan);
    }

    /// Best legal Campus site in `cid` within `BasicAi::FIRST_CAMPUS_MAX_TURNS`,
    /// preferring plots that clear Rationalism's `>= 4` raw Science threshold.
    fn science_drive_idle_campus_item(g: &Game, pid: usize, cid: u32) -> Option<Item> {
        let city = g.cities.get(&cid)?;
        if city.pop < 3 || g.city_has_district_family(city, crate::name!("campus")) {
            return None;
        }
        let campus = BasicAi::civ_district(g, pid, "campus");
        let sites = g.district_sites(cid, campus);
        if sites.is_empty() {
            return None;
        }
        let best_pos = sites
            .into_iter()
            .filter(|&pos| {
                g.can_produce(
                    pid,
                    cid,
                    &Item::District {
                        district: campus,
                        pos,
                    },
                )
            })
            .map(|pos| {
                let raw_sci: f64 = g
                    .district_adjacency_sources(campus, pos)
                    .into_iter()
                    .filter(|src| src.source != "adjacency_bonus")
                    .map(|src| src.yields.science)
                    .sum();
                let adj = g.district_yields(campus, pos);
                let clears_rat =
                    u8::from(raw_sci >= g.rules.abilities.requires_campus_has_high_adjacency);
                (pos, clears_rat, adj.science, adj.total())
            })
            .max_by(|a, b| {
                a.1.cmp(&b.1)
                    .then_with(|| a.2.total_cmp(&b.2))
                    .then_with(|| a.3.total_cmp(&b.3))
                    .then_with(|| b.0.cmp(&a.0))
            })
            .map(|(pos, ..)| pos)?;
        let item = Item::District {
            district: campus,
            pos: best_pos,
        };
        let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
            let rem =
                g.item_cost_for_city(pid, cid, &item) - g.item_invested_production(cid, &item);
            rem.max(0.0) / g.city_yields(cid).production.max(0.5)
        });
        (turns <= BasicAi::FIRST_CAMPUS_MAX_TURNS).then_some(item)
    }

    /// Best legal Theater Square site in `cid` within `max_turns`, preferring
    /// plots with the strongest Culture adjacency (Wonders, Entertainment
    /// Complexes, Water Parks, Government Plaza, district triangles).
    fn science_drive_idle_theater_item(
        g: &Game,
        pid: usize,
        cid: u32,
        max_turns: f64,
    ) -> Option<Item> {
        let city = g.cities.get(&cid)?;
        if city.pop < 5 || g.city_has_district_family(city, crate::name!("theater_square")) {
            return None;
        }
        let theater = BasicAi::civ_district(g, pid, "theater_square");
        let sites = g.district_sites(cid, theater);
        if sites.is_empty() {
            return None;
        }
        let best_pos = sites
            .into_iter()
            .filter(|&pos| {
                g.can_produce(
                    pid,
                    cid,
                    &Item::District {
                        district: theater,
                        pos,
                    },
                )
            })
            .map(|pos| {
                let adj = g.district_yields(theater, pos);
                (pos, adj.culture, adj.total())
            })
            .max_by(|a, b| {
                a.1.total_cmp(&b.1)
                    .then_with(|| a.2.total_cmp(&b.2))
                    .then_with(|| b.0.cmp(&a.0))
            })
            .map(|(pos, ..)| pos)?;
        let item = Item::District {
            district: theater,
            pos: best_pos,
        };
        let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
            let rem =
                g.item_cost_for_city(pid, cid, &item) - g.item_invested_production(cid, &item);
            rem.max(0.0) / g.city_yields(cid).production.max(0.5)
        });
        (turns <= max_turns).then_some(item)
    }

    /// Best legal Water Park or Entertainment Complex site in `cid` within
    /// `max_turns` for mid-game Pop-10+ Amenity protection.
    fn science_drive_idle_amenity_district_item(
        g: &Game,
        pid: usize,
        cid: u32,
        family: &str,
        max_turns: f64,
    ) -> Option<Item> {
        let city = g.cities.get(&cid)?;
        if g.city_has_district_family(city, crate::name!("entertainment_complex"))
            || g.city_has_district_family(city, crate::name!("water_park"))
        {
            return None;
        }
        let district = BasicAi::civ_district(g, pid, family);
        let sites = g.district_sites(cid, district);
        if sites.is_empty() {
            return None;
        }
        let best_pos = sites
            .into_iter()
            .filter(|&pos| g.can_produce(pid, cid, &Item::District { district, pos }))
            .map(|pos| (pos, g.district_amenity(district, pos)))
            .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
            .map(|(pos, _)| pos)?;
        let item = Item::District {
            district,
            pos: best_pos,
        };
        let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
            let rem =
                g.item_cost_for_city(pid, cid, &item) - g.item_invested_production(cid, &item);
            rem.max(0.0) / g.city_yields(cid).production.max(0.5)
        });
        (turns <= max_turns).then_some(item)
    }

    /// On an assigned driving Science seat, claim still-idle calm queues right
    /// before `delegated_cities` (`BasicAi::pick_item`) fills them with low-value
    /// or Coal-draining filler:
    /// 1. a missing Campus (preferring Rationalism `>= 4` plots) in pop >= 3
    ///    cities once initial expansion is settled (not ahead of early Settlers);
    /// 2. a non-redundant Factory or fuelled Power Plant when dark Research
    ///    Labs or Factories stand in reach;
    /// 3. Industrial Zone Logistics in a city with a dark Research Lab and no
    ///    fuelled plant option (powers the Lab for 0 Coal + Engineer points);
    /// 4. mid-game Pop-10+ Amenity protection (regional Zoo/Aquarium, Arena/
    ///    Ferris Wheel, or an uncovered Water Park / Entertainment Complex)
    ///    when empire Amenities approach or dip below 0;
    /// 5. mid-game Culture catch-up (2-3 Theater Squares + Amphitheaters)
    ///    before Communism (`class_struggle`) when Culture lags Science;
    /// 6. Campus Research Grants in mature (>= 22 prod/t) Campus cities past
    ///    Industrialization whose local research & core industrial chain are done.
    fn claim_mature_science_idle_queues(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        let science_seat = self.victory_target == Some(VictoryTarget::Science)
            || (self.plays_planning_rules()
                && !self.lane_lost
                && g.victory_conditions.science
                && (self.raced_target() == Some(VictoryTarget::Science)
                    || self.science_endgame_lane_committed(g, pid)
                    || (self.active_victory_target(g).is_none()
                        && plan.strategy == GrandStrategy::Science)));
        if !self.science_drive_active()
            || !science_seat
            || plan.strategy == GrandStrategy::Recovery
            || self.base.minor
            || self.base.barb
        {
            return;
        }
        let cities = g.player_city_ids(pid);
        let n_cities = cities.len();
        if n_cities < 3 {
            return;
        }
        let recovery_reserve = 100.0 + 25.0 * n_cities as f64;
        if g.players[pid].gold_per_turn < -0.5 && g.players[pid].gold < recovery_reserve {
            return;
        }
        let at_major_war = g.at_war_with_a_major(pid);
        let settlers = self.counts(g, pid).settlers;
        let expansion_settled = n_cities >= 4
            && (n_cities + settlers >= self.settlement_target(plan)
                || g.turn >= g.standard_duration(100));
        let launch_city = self.science_drive_launch_city(g, pid);
        let has_industrialization = g.players[pid]
            .techs
            .contains(&crate::name!("industrialization"));
        let has_rocketry = g.players[pid].techs.contains(&crate::name!("rocketry"));
        let has_drama_poetry = g.players[pid]
            .civics
            .contains(&crate::name!("drama_poetry"));
        let has_natural_history = g.players[pid]
            .civics
            .contains(&crate::name!("natural_history"));
        let has_class_struggle = g.players[pid]
            .civics
            .contains(&crate::name!("class_struggle"));
        let has_cold_war = g.players[pid].civics.contains(&crate::name!("cold_war"));
        let has_space_race = g.players[pid].civics.contains(&crate::name!("space_race"));
        let has_globalization = g.players[pid]
            .civics
            .contains(&crate::name!("globalization"));
        let crg_open = has_industrialization || g.turn >= g.standard_duration(165);
        let coal_available = g.strategic_resource_rate(pid, "coal") > 0.0
            || g.strategic_stockpile(pid, crate::name!("coal")) >= 4.0;
        let oil_available = g.strategic_resource_rate(pid, "oil") > 0.0
            || g.strategic_stockpile(pid, crate::name!("oil")) >= 4.0;
        let uranium_available = g.strategic_resource_rate(pid, "uranium") > 0.0
            || g.strategic_stockpile(pid, crate::name!("uranium")) >= 4.0;
        let empire_izs = cities
            .iter()
            .filter(|&&other| {
                g.city_has_district_family(&g.cities[&other], crate::name!("industrial_zone"))
            })
            .count();
        let (empire_science, empire_culture, city_surpluses, has_pop10) = {
            let _memo = g.query_memo();
            let extras = g.player_yield_extras(pid);
            let mut sci = extras.science;
            let mut cult = extras.culture;
            let mut surpluses = Vec::with_capacity(n_cities);
            let mut pop10 = false;
            for &other in &cities {
                let y = g.city_yields(other);
                sci += y.science;
                cult += y.culture;
                let c = &g.cities[&other];
                if c.pop >= 10 {
                    pop10 = true;
                }
                surpluses.push((other, g.city_amenity_surplus(c)));
            }
            (sci, cult, surpluses, pop10)
        };
        let short_cities = city_surpluses.iter().filter(|&&(_, s)| s < 0).count();
        let near_zero_pop10 = city_surpluses
            .iter()
            .filter(|&&(cid, s)| g.cities[&cid].pop >= 10 && s <= 0)
            .count();
        let min_surplus = city_surpluses.iter().map(|&(_, s)| s).min().unwrap_or(0);
        let amenity_watch =
            has_pop10 && (short_cities >= 2 || near_zero_pop10 >= 2 || min_surplus <= -1);
        let pressure_cities: Vec<(u32, i64)> = city_surpluses
            .iter()
            .map(|&(cid, s)| (cid, (1 - s).max(0)))
            .collect();
        let mut standing_ec_positions: Vec<Pos> = cities
            .iter()
            .flat_map(|cid| g.cities[cid].districts.iter())
            .filter(|(d, _)| g.district_family(**d) == "entertainment_complex")
            .map(|(_, pos)| *pos)
            .collect();
        let mut standing_wp_positions: Vec<Pos> = cities
            .iter()
            .flat_map(|cid| g.cities[cid].districts.iter())
            .filter(|(d, _)| g.district_family(**d) == "water_park")
            .map(|(_, pos)| *pos)
            .collect();
        let mut queued_amenity_districts = cities
            .iter()
            .filter(|cid| {
                g.cities[cid].queue.first().is_some_and(|item| {
                    matches!(item, Item::District { district, .. }
                    if matches!(
                        g.district_family(*district).as_str(),
                        "entertainment_complex" | "water_park"
                    ))
                })
            })
            .count();
        let mut empire_theaters = cities
            .iter()
            .filter(|cid| {
                let c = &g.cities[cid];
                g.city_has_district_family(c, crate::name!("theater_square"))
                    || c.queue.iter().any(|item| {
                        matches!(item, Item::District { district, .. }
                            if g.district_family(*district) == "theater_square")
                    })
            })
            .count();
        let target_theaters = if n_cities >= 8 {
            4
        } else if n_cities >= 6 {
            3
        } else {
            2
        };
        let needs_late_science_civics =
            has_cold_war && n_cities >= 6 && !(has_space_race && has_globalization);
        let culture_lags = expansion_settled
            && ((!has_class_struggle
                && (empire_culture < empire_science * 0.65 || empire_culture < 120.0))
                || (needs_late_science_civics
                    && (empire_culture < empire_science * 0.55 || empire_culture < 200.0)));
        let crg_item = Item::Project {
            project: crate::name!("campus_research_grants"),
        };
        let iz_logistics = Item::Project {
            project: crate::name!("industrial_zone_logistics"),
        };
        for cid in cities {
            let city = &g.cities[&cid];
            if !city.queue.is_empty()
                || plan.threatened_city == Some(cid)
                || (city.last_attacked > 0
                    && g.turn.saturating_sub(city.last_attacked) <= SPACE_PERSON_ATTACK_MEMORY)
                || self.base.settler_due(g, pid, cid, n_cities, settlers)
            {
                continue;
            }
            if at_major_war && self.hint_city_in_reach_of_war(g, pid, cid) {
                continue;
            }
            // Leave housing-bound cities with a buildable Granary to the Granary.
            if (city.pop as f64) + 1.0 >= g.city_housing(city)
                && BasicAi::civ_building(g, pid, cid, "granary").is_some()
            {
                continue;
            }
            // 1. Missing Campus in pop >= 3 city once initial expansion is settled.
            if expansion_settled {
                if let Some(campus) = Self::science_drive_idle_campus_item(g, pid, cid) {
                    if g.apply(
                        pid,
                        &Action::Produce {
                            city: cid,
                            item: campus,
                        },
                    )
                    .is_ok()
                    {
                        continue;
                    }
                }
            }
            // 2. Non-redundant Factory (or launch city's Factory) & fuelled
            // Power Plant so mid-game Production and Research Lab Power stay
            // ahead of projects.
            if let Some(factory) = BasicAi::civ_building(g, pid, cid, "factory") {
                if (launch_city == Some(cid) || Self::factory_new_reach(g, pid, cid) > 0)
                    && g.apply(
                        pid,
                        &Action::Produce {
                            city: cid,
                            item: factory,
                        },
                    )
                    .is_ok()
                {
                    continue;
                }
            }
            let iz_adj_high = g.cities[&cid]
                .districts
                .iter()
                .find(|(d, _)| g.district_family(**d) == "industrial_zone")
                .is_some_and(|(&d, &pos)| g.district_yields(d, pos).production >= 2.0);
            if Self::plant_new_power(g, pid, cid) > 0 || (coal_available && iz_adj_high) {
                let plant = [
                    (coal_available, "coal_power_plant"),
                    (oil_available, "oil_power_plant"),
                    (uranium_available, "nuclear_power_plant"),
                ]
                .into_iter()
                .find_map(|(has_fuel, building)| {
                    (has_fuel && !self.diplomatic_lane_refuses_fossil_power(building))
                        .then(|| BasicAi::civ_building(g, pid, cid, building))
                        .flatten()
                });
                if let Some(plant) = plant {
                    if g.apply(
                        pid,
                        &Action::Produce {
                            city: cid,
                            item: plant,
                        },
                    )
                    .is_ok()
                    {
                        continue;
                    }
                }
            }
            // Do not convert queues to projects or mid-game support builds
            // during an active major war, when a Campus building or Workshop
            // is buildable, or in a launch city that still needs its Spaceport.
            if at_major_war
                || BasicAi::campus_building_item(g, pid, cid).is_some()
                || BasicAi::civ_building(g, pid, cid, "workshop").is_some()
            {
                continue;
            }
            let city = &g.cities[&cid];
            if launch_city == Some(cid)
                && has_rocketry
                && !g.city_has_district_family(city, crate::name!("spaceport"))
            {
                continue;
            }
            // Pre-Industrialization Culture catch-up: once initial expansion
            // is settled and local Campus/Workshop needs are met, build fast
            // Monuments, Amphitheaters, and well-sited Theater Squares so
            // Science & Civvis seats do not arrive at turn 100-150 15+ civics
            // behind on Feudalism, Enlightenment, Communism, and Globalization.
            if !crg_open {
                if culture_lags {
                    let max_turns = g.standard_duration(16) as f64;
                    if let Some(monument) = BasicAi::civ_building(g, pid, cid, "monument") {
                        let turns = g.item_remaining_cost_for_city(pid, cid, &monument)
                            / g.city_yields(cid).production.max(0.5);
                        if turns <= g.standard_duration(10) as f64
                            && g.apply(
                                pid,
                                &Action::Produce {
                                    city: cid,
                                    item: monument,
                                },
                            )
                            .is_ok()
                        {
                            continue;
                        }
                    }
                    if let Some(amph) = BasicAi::civ_building(g, pid, cid, "amphitheater") {
                        let turns = g.item_remaining_cost_for_city(pid, cid, &amph)
                            / g.city_yields(cid).production.max(0.5);
                        if turns <= max_turns
                            && g.apply(
                                pid,
                                &Action::Produce {
                                    city: cid,
                                    item: amph,
                                },
                            )
                            .is_ok()
                        {
                            continue;
                        }
                    }
                    let has_campus =
                        g.city_has_district_family(&g.cities[&cid], crate::name!("campus"));
                    if has_drama_poetry
                        && empire_theaters < target_theaters
                        && has_campus
                        && launch_city != Some(cid)
                    {
                        if let Some(theater) =
                            Self::science_drive_idle_theater_item(g, pid, cid, max_turns)
                        {
                            if g.apply(
                                pid,
                                &Action::Produce {
                                    city: cid,
                                    item: theater,
                                },
                            )
                            .is_ok()
                            {
                                empire_theaters += 1;
                                continue;
                            }
                        }
                    }
                }
                continue;
            }
            // Keep cities that still need a core Industrial Zone (first 3 IZs)
            // building Production before support districts or projects.
            if empire_izs < 3
                && !g.city_has_district_family(city, crate::name!("industrial_zone"))
                && BasicAi::producer_zone_item(g, pid, cid, n_cities, plan.threatened_city)
                    .is_some()
            {
                continue;
            }
            // 3. If this city has an unpowered Research Lab and an active IZ,
            // Industrial Zone Logistics powers the Lab immediately for 0 Coal.
            let has_dark_lab = !g.city_is_powered(city)
                && city
                    .buildings
                    .iter()
                    .any(|b| g.building_is_family(*b, crate::name!("research_lab")));
            let has_campus = g.city_has_district_family(city, crate::name!("campus"));
            if has_dark_lab
                && g.can_produce(pid, cid, &iz_logistics)
                && g.apply(
                    pid,
                    &Action::Produce {
                        city: cid,
                        item: iz_logistics.clone(),
                    },
                )
                .is_ok()
            {
                continue;
            }
            // 3b. Mid-game Pop-10+ Amenity protection: prefer regional Zoo /
            // Aquarium (6-tile / 9-tile amenity radius) and prerequisite
            // Arena / Ferris Wheel, or open one uncovered Water Park /
            // Entertainment Complex before looping Campus Research Grants.
            if amenity_watch {
                let local_surplus = city_surpluses
                    .iter()
                    .find_map(|&(id, s)| (id == cid).then_some(s))
                    .unwrap_or(0);
                let regional_building = ["aquarium", "zoo"].into_iter().find_map(|b| {
                    let item = BasicAi::civ_building(g, pid, cid, b)?;
                    let Item::Building { building } = item else {
                        return None;
                    };
                    let reached = g.short_cities_reached_by_regional_amenity(
                        &g.cities[&cid],
                        building,
                        &pressure_cities,
                    );
                    (reached >= 2 || local_surplus < 0 || (local_surplus <= 0 && reached >= 1))
                        .then_some(item)
                });
                let direct_building = regional_building.or_else(|| {
                    ["ferris_wheel", "arena"].into_iter().find_map(|b| {
                        let item = BasicAi::civ_building(g, pid, cid, b)?;
                        let regional_ready = has_natural_history && {
                            let reach = if b == "ferris_wheel" { 9 } else { 6 };
                            pressure_cities
                                .iter()
                                .filter(|&&(other, need)| {
                                    need > 0
                                        && g.wdist(g.cities[&cid].pos, g.cities[&other].pos)
                                            <= reach
                                })
                                .count()
                                >= 2
                        };
                        (local_surplus <= 0 || regional_ready).then_some(item)
                    })
                });
                if let Some(item) = direct_building {
                    if g.apply(pid, &Action::Produce { city: cid, item }).is_ok() {
                        continue;
                    }
                }
                let city_pos = g.cities[&cid].pos;
                let covered_by_wp = standing_wp_positions
                    .iter()
                    .any(|&pos| g.wdist(pos, city_pos) <= 9);
                let covered_by_ec = standing_ec_positions
                    .iter()
                    .any(|&pos| g.wdist(pos, city_pos) <= 6);
                if (short_cities >= 2 || min_surplus <= -2)
                    && queued_amenity_districts == 0
                    && launch_city != Some(cid)
                {
                    let max_turns = g.standard_duration(20) as f64;
                    let district_pick = if has_natural_history && !covered_by_wp {
                        let wp_reach = pressure_cities
                            .iter()
                            .filter(|&&(other, need)| {
                                need > 0 && g.wdist(city_pos, g.cities[&other].pos) <= 9
                            })
                            .count();
                        if wp_reach >= 2 {
                            Self::science_drive_idle_amenity_district_item(
                                g,
                                pid,
                                cid,
                                "water_park",
                                max_turns,
                            )
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                    .or_else(|| {
                        if !covered_by_ec && local_surplus <= 0 {
                            Self::science_drive_idle_amenity_district_item(
                                g,
                                pid,
                                cid,
                                "entertainment_complex",
                                max_turns,
                            )
                        } else {
                            None
                        }
                    });
                    if let Some(item) = district_pick {
                        if g.apply(
                            pid,
                            &Action::Produce {
                                city: cid,
                                item: item.clone(),
                            },
                        )
                        .is_ok()
                        {
                            queued_amenity_districts += 1;
                            if let Item::District { district, pos } = item {
                                if g.district_family(district) == "water_park" {
                                    standing_wp_positions.push(pos);
                                } else {
                                    standing_ec_positions.push(pos);
                                }
                            }
                            continue;
                        }
                    }
                }
            }
            // 3c. Mid-game Culture catch-up toward Ideology & Communism:
            // build a missing Monument, Amphitheater, or up to 2 well-sited
            // Theater Squares (3 on 9+ city empires still below 80 Culture/t)
            // in calm mature Campus cities before looping Campus Research Grants.
            if culture_lags {
                let max_turns = g.standard_duration(20) as f64;
                if let Some(monument) = BasicAi::civ_building(g, pid, cid, "monument") {
                    let turns = g.item_remaining_cost_for_city(pid, cid, &monument)
                        / g.city_yields(cid).production.max(0.5);
                    if turns <= g.standard_duration(12) as f64
                        && g.apply(
                            pid,
                            &Action::Produce {
                                city: cid,
                                item: monument,
                            },
                        )
                        .is_ok()
                    {
                        continue;
                    }
                }
                if let Some(amph) = BasicAi::civ_building(g, pid, cid, "amphitheater") {
                    let turns = g.item_remaining_cost_for_city(pid, cid, &amph)
                        / g.city_yields(cid).production.max(0.5);
                    if turns <= max_turns
                        && g.apply(
                            pid,
                            &Action::Produce {
                                city: cid,
                                item: amph,
                            },
                        )
                        .is_ok()
                    {
                        continue;
                    }
                }
                if let Some(museum) = ["art_museum", "archaeological_museum"]
                    .into_iter()
                    .find_map(|b| BasicAi::civ_building(g, pid, cid, b))
                {
                    let turns = g.item_remaining_cost_for_city(pid, cid, &museum)
                        / g.city_yields(cid).production.max(0.5);
                    if turns <= max_turns
                        && g.apply(
                            pid,
                            &Action::Produce {
                                city: cid,
                                item: museum,
                            },
                        )
                        .is_ok()
                    {
                        continue;
                    }
                }
                if has_drama_poetry
                    && empire_theaters < target_theaters
                    && has_campus
                    && launch_city != Some(cid)
                {
                    if let Some(theater) =
                        Self::science_drive_idle_theater_item(g, pid, cid, max_turns)
                    {
                        if g.apply(
                            pid,
                            &Action::Produce {
                                city: cid,
                                item: theater,
                            },
                        )
                        .is_ok()
                        {
                            empire_theaters += 1;
                            continue;
                        }
                    }
                }
            }
            // 4. Mature Campus city (>= 22 prod/t) runs Campus Research Grants
            // instead of falling through to delegated_cities' Stock Exchanges,
            // redundant Factories, Banks, Chanceries and Bread & Circuses.
            if has_campus
                && g.city_yields(cid).production >= 22.0
                && g.can_produce(pid, cid, &crg_item)
            {
                let _ = g.apply(
                    pid,
                    &Action::Produce {
                        city: cid,
                        item: crg_item.clone(),
                    },
                );
            }
        }
    }

    /// `space-people-call-the-projects`' hold: the called project finishes at
    /// the head of a clear city while the call stands. See the module.
    pub(super) fn space_person_project_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        let Item::Project { project } = item else {
            return false;
        };
        self.space_person_called(g, pid, plan)
            .is_some_and(|call| project == call.project)
            && Self::space_person_city_is_clear(g, pid, plan, cid, item)
    }
}

#[cfg(test)]
mod tests;
