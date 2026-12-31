//! The order in which the baseline governor looks for a city's next build.
//!
//! [`NextBuild::choose`] asks its steps one after another and takes the first answer. To
//! add a rule, write a step: a short method that returns `None` when it does not apply,
//! and put it in the list where it belongs.

use std::cell::OnceCell;
use std::cmp::Ordering;

use super::*;
use crate::game::City;

/// What the seat has, on the map and in its queues.
#[derive(Clone, Copy)]
pub(super) struct Holdings {
    pub(super) cities: usize,
    pub(super) settlers: usize,
    pub(super) builders: usize,
    pub(super) traders: usize,
    pub(super) siege_support: usize,
    pub(super) military: usize,
    pub(super) melee: usize,
    pub(super) ranged: usize,
}

/// One city that needs something to build.
pub(super) struct NextBuild<'a> {
    ai: &'a BasicAi,
    g: &'a Game,
    pid: usize,
    cid: u32,
    city: &'a City,
    has: Holdings,
    /// Neither a city-state nor the barbarians.
    major: bool,
    at_major_war: bool,
    /// An enemy is about, and there are fewer soldiers than cities.
    emergency: bool,
    /// The size below which the army comes before the economy.
    military_floor: f64,
    /// A city-state keeps its army within a budget.
    may_add_military: bool,
    /// No unit of any kind, whatever asks for it.
    units_enough: bool,
    settler_due: OnceCell<bool>,
}

type Step<'a> = fn(&NextBuild<'a>) -> Option<Item>;

fn unit(kind: impl AsRef<str>) -> Item {
    Item::Unit {
        unit: Name::new(kind.as_ref()),
    }
}

impl<'a> NextBuild<'a> {
    pub(super) fn new(ai: &'a BasicAi, g: &'a Game, pid: usize, cid: u32, has: Holdings) -> Self {
        let at_major_war = g.at_war_with_a_major(pid);
        let few_soldiers = has.military < has.cities.max(1);
        let alarmed = || {
            at_major_war
                || (ai.barbarian_tactics && ai.barbarian_local_alarm_for_controller(g, pid, cid))
        };
        NextBuild {
            ai,
            g,
            pid,
            cid,
            city: &g.cities[&cid],
            has,
            major: !ai.minor && !ai.barb,
            at_major_war,
            emergency: few_soldiers && alarmed(),
            military_floor: ai.w.mil_per_city * has.cities as f64,
            may_add_military: !ai.minor || has.military < BasicAi::minor_military_budget(g, pid),
            units_enough: ai.minor && BasicAi::minor_has_units_enough(g, pid),
            settler_due: OnceCell::new(),
        }
    }

    pub(super) fn choose(&self) -> Option<Item> {
        // One memo for the whole sweep; see `Game::query_memo`.
        let _memo = self.g.query_memo();
        let urgent = self.first_of(&[Self::repair, Self::defence, Self::city_state_walls]);
        if urgent.is_some() {
            return urgent;
        }
        if self.in_the_red() && !self.emergency {
            return self.recovery();
        }
        self.first_of(&[
            Self::resume_launch_pad,
            Self::ahead_of_the_army,
            Self::army,
            Self::siege_support,
            Self::great_person_site,
            Self::one_time_works,
            Self::navy,
            Self::settler,
            Self::builder,
            Self::trader,
            Self::city_state_district,
            Self::monument,
            Self::campus_building,
            Self::harbor,
            Self::industry_building,
            Self::district,
            Self::building,
            Self::wonder,
            Self::repeatable_project,
            Self::soldier,
        ])
    }

    fn first_of(&self, steps: &[Step<'a>]) -> Option<Item> {
        let wanted = |item: &Item| !(self.units_enough && matches!(item, Item::Unit { .. }));
        steps.iter().find_map(|step| step(self).filter(wanted))
    }

    /// `item`, if the board lets this city build it. An order that the board refuses
    /// costs the city its turn.
    fn if_allowed(&self, item: Item) -> Option<Item> {
        let allowed = self.g.can_produce(self.pid, self.cid, &item);
        allowed.then_some(item)
    }

    /// Whether this city should train a Settler now. Most steps ahead of the army wait
    /// for it.
    fn settler_is_due(&self) -> bool {
        let Holdings {
            cities, settlers, ..
        } = self.has;
        let ask = || {
            self.ai
                .settler_due(self.g, self.pid, self.cid, cities, settlers)
        };
        *self.settler_due.get_or_init(ask)
    }

    // ---- what cannot wait

    /// A repair gives back yields and opens every building and project of the district, so
    /// it comes before anything new. A ruined City Center locks its own buildings and heals
    /// nothing, so it is the first.
    fn repair(&self) -> Option<Item> {
        let (g, pid, cid) = (self.g, self.pid, self.cid);
        let rank = |item: &Item| match item {
            Item::Repair { repair, pos } if repair == "district" && *pos == self.city.pos => 0,
            Item::Repair { repair, .. } if repair == "district" => 1,
            _ => 2,
        };
        let cost = |item: &Item| g.item_cost_for_city(pid, cid, item);
        g.producible_repairs(pid, cid).into_iter().min_by(|a, b| {
            rank(a)
                .cmp(&rank(b))
                .then_with(|| cost(a).total_cmp(&cost(b)))
                .then_with(|| format!("{a:?}").cmp(&format!("{b:?}")))
        })
    }

    /// The count of soldiers in the empire does not show that this one city is about to be
    /// taken.
    fn defence(&self) -> Option<Item> {
        let (ai, g, pid, cid) = (self.ai, self.g, self.pid, self.cid);
        ai.besieged_city_item(g, pid, cid)
            .or_else(|| ai.barbarian_defense_item(g, pid, cid))
    }

    fn city_state_walls(&self) -> Option<Item> {
        if !self.ai.minor {
            return None;
        }
        let repair = Item::Project {
            project: crate::name!("repair_outer_defenses"),
        };
        self.if_allowed(repair).or_else(|| {
            if self.emergency {
                return None;
            }
            self.g.next_wall(self.pid, self.cid)
        })
    }

    fn in_the_red(&self) -> bool {
        let player = &self.g.players[self.pid];
        let reserve = 100.0 + 25.0 * self.has.cities as f64;
        self.major && player.gold_per_turn < -0.5 && player.gold < reserve
    }

    fn recovery(&self) -> Option<Item> {
        let (ai, g, pid, cid) = (self.ai, self.g, self.pid, self.cid);
        ai.economic_recovery_item(g, pid, cid, self.has.traders)
            .or_else(|| ai.upkeep_free_recovery_item(g, pid, cid))
    }

    /// `launch-pad-keeps-its-rung`: the city's own unfinished Spaceport, until the empire
    /// has its first.
    fn resume_launch_pad(&self) -> Option<Item> {
        self.ai.launch_pad_resume_item(self.g, self.pid, self.cid)
    }

    // ---- what may come before the army

    /// The rules that let one thing pass the army's floor. Each has a switch, and none of
    /// them applies in an emergency.
    fn ahead_of_the_army(&self) -> Option<Item> {
        if !self.major || self.emergency {
            return None;
        }
        self.first_of(&[
            Self::granary_of_a_full_city,
            Self::aqueduct_of_a_full_city,
            Self::builder_for_the_backlog,
            Self::builder_before_the_army,
            Self::monument_first,
            Self::settler_after_completion,
            Self::campus_before_the_army,
            Self::granary_before_the_army,
            Self::industrial_hub,
            Self::industrial_zone_in_the_producers,
            Self::industry_before_the_army,
            Self::commercial_hub,
        ])
    }

    /// `housing-bound-city-builds-its-granary`: and then a short city's Amenity.
    fn granary_of_a_full_city(&self) -> Option<Item> {
        let (ai, has) = (self.ai, self.has);
        if !ai.housing_bound_city_builds_its_granary {
            return None;
        }
        ai.housing_bound_granary_step(self.g, self.pid, self.cid, has.cities, has.builders)
    }

    /// `housing-cap-builds-the-aqueduct`: once the Granary stands.
    fn aqueduct_of_a_full_city(&self) -> Option<Item> {
        if !self.ai.housing_cap_builds_the_aqueduct {
            return None;
        }
        self.ai
            .housing_cap_aqueduct_step(self.g, self.pid, self.cid)
    }

    /// `builders-cover-the-worked-backlog`: the charges in hand cover too little of the bare
    /// land that the cities work.
    fn builder_for_the_backlog(&self) -> Option<Item> {
        let (ai, has) = (self.ai, self.has);
        if !ai.builders_cover_the_worked_backlog || self.settler_is_due() {
            return None;
        }
        ai.worked_backlog_builder_step(self.g, self.pid, self.cid, has.cities, has.builders)
    }

    fn builder_before_the_army(&self) -> Option<Item> {
        let (ai, has) = (self.ai, self.has);
        if !ai.builder_before_the_army && !ai.builder_before_the_army_2 {
            return None;
        }
        ai.builder_before_the_army_item(self.g, self.pid, self.cid, has.cities, has.builders)
    }

    /// `monument-first`: the cheapest culture in the game. The capital first sends out the
    /// Settlers of the land grab.
    fn monument_first(&self) -> Option<Item> {
        let settled = self.has.cities + self.has.settlers >= BasicAi::MONUMENT_CAPITAL_MIN_CITIES;
        if !self.ai.monument_first || (self.city.is_capital && !settled) {
            return None;
        }
        self.monument()
    }

    /// `capital-settler-after-completion`: when the capital's queue has run out and it has
    /// the two citizens that a Settler takes, a Settler is next. It keeps the target, the
    /// window and the site search of the ordinary step, and skips only that step's limit on
    /// how many may be on their way.
    fn settler_after_completion(&self) -> Option<Item> {
        let (ai, g, city) = (self.ai, self.g, self.city);
        let wanted = ((self.has.cities + self.has.settlers) as f64) < ai.w.city_target
            && (g.turn as f64) < ai.w.settler_stop_turn;
        if !(ai.capital_settler_after_completion || ai.rapid_city_expansion_2)
            || ai.delegated_wanderer_hold
            || self.at_major_war
            || !(city.is_capital && city.queue.is_empty() && city.pop >= 2)
            || !wanted
            || !ai.has_practical_settle_site(g, self.pid)
            || !ai.settler_seat_admits(self.cid, self.has.settlers)
        {
            return None;
        }
        self.if_allowed(unit("settler"))
    }

    fn campus_before_the_army(&self) -> Option<Item> {
        let (ai, g, pid, cid) = (self.ai, self.g, self.pid, self.cid);
        if !ai.campus_before_the_army_2
            || BasicAi::diplomacy_settles_the_game(g)
            || self.settler_is_due()
        {
            return None;
        }
        let item = BasicAi::campus_before_the_army_item(g, pid, cid, self.has.cities, false)?;
        Some(ai.race_takes_the_district_slot(g, pid, cid, item))
    }

    /// `granary-before-the-army-2`: the housing that the city will need, and an Aqueduct
    /// only if it is soon done.
    fn granary_before_the_army(&self) -> Option<Item> {
        let (g, pid, cid) = (self.g, self.pid, self.cid);
        if !self.ai.granary_before_the_army_2 || self.settler_is_due() {
            return None;
        }
        let turns = |item: &Item| {
            g.host_production_turns(cid, item).unwrap_or_else(|| {
                g.item_cost_for(pid, item) / g.city_yields(cid).production.max(0.5)
            })
        };
        BasicAi::housing_reserve_item(g, pid, cid).filter(|item| {
            !matches!(item, Item::District { .. }) || turns(item) <= BasicAi::FIRST_CAMPUS_MAX_TURNS
        })
    }

    /// `industrial-hub`: one zone, where its Factory reaches the most cities, and its chain.
    fn industrial_hub(&self) -> Option<Item> {
        let (ai, g, pid, cid) = (self.ai, self.g, self.pid, self.cid);
        if !ai.industrial_hub || self.settler_is_due() {
            return None;
        }
        let item = BasicAi::industrial_hub_item(g, pid, cid)
            .filter(|item| !ai.fossil_power_excluded(item))?;
        think!(ai.journal, Cities, Detail,
               "The industrial hub takes the build";
               "{} in {}", crate::reasoning::plain(&format!("{item:?}")), self.city.name);
        Some(item)
    }

    fn industrial_zone_in_the_producers(&self) -> Option<Item> {
        let (ai, g, pid, cid) = (self.ai, self.g, self.pid, self.cid);
        if !ai.industrial_zone_in_the_producers || self.settler_is_due() {
            return None;
        }
        let threatened = ai.plan_threatened_city;
        let item = ai.industrial_zone_producer_item(g, pid, cid, self.has.cities, threatened)?;
        think!(ai.journal, Cities, Detail,
               "{} builds {} for its industry", self.city.name, BasicAi::item_label(&item);
               "industrial-zone-in-the-producers: one of the empire's most productive \
                cities raises its Industrial Zone and Workshop ahead of the army");
        Some(item)
    }

    /// `industry-before-the-army`: the third version waits for the army's floor.
    fn industry_before_the_army(&self) -> Option<Item> {
        let (ai, g, floor, held) = (self.ai, self.g, self.military_floor, self.has.military);
        let third = ai.industry_before_the_army_3;
        if !(ai.industry_before_the_army || (third && held as f64 >= floor))
            || self.settler_is_due()
        {
            return None;
        }
        let (pid, cid, cities) = (self.pid, self.cid, self.has.cities);
        let item = BasicAi::industry_before_the_army_item(g, pid, cid, cities, third)?;
        think!(ai.journal, Cities, Detail,
               "Industry before the army takes the build";
               "{} in {} ahead of a floor of {floor:.1} with {held} held",
               crate::reasoning::plain(&format!("{item:?}")), self.city.name);
        Some(item)
    }

    /// `commercial-hub-and-traders`: a Market, a Trader for an open route, or a hub. With
    /// `campus-buildings-first`, a later hub gives its place to the next Campus building.
    fn commercial_hub(&self) -> Option<Item> {
        let (ai, g, pid, cid) = (self.ai, self.g, self.pid, self.cid);
        if !ai.commercial_hub_window_open(g) || self.settler_is_due() {
            return None;
        }
        let item = ai.commercial_hub_step(g, pid, cid, self.has.cities, self.has.traders)?;
        Some(ai.campus_building_takes_the_hub_slot(g, pid, cid, item))
    }

    // ---- the army

    /// A scout or a ship if the empire has nobody to explore, and otherwise a soldier while
    /// the army is below its floor.
    ///
    /// The floor counts heads. It calls an army of 22 complete when not one of them
    /// explores, so the two missing arms are asked for by name. A city that cannot build
    /// one passes: an army at its floor does not grow for it.
    fn army(&self) -> Option<Item> {
        if !self.may_add_military {
            return None;
        }
        let (ai, g, pid, cid) = (self.ai, self.g, self.pid, self.cid);
        // Without a journal the first answer will do. With one, its line names every arm
        // that is missing.
        let recording = ai.journal.is_recording();
        let blind = ai.recon_is_the_missing_arm(g, pid);
        let scout = blind
            .then(|| ai.best_recon(g, pid, cid))
            .flatten()
            .filter(|kind| !self.recon_too_slow_for_this_city(kind));
        if scout.is_some() && !recording {
            return scout.map(unit);
        }
        let may_chart = recording || (ai.naval_recon_on() && BasicAi::city_is_coastal(g, cid));
        let blind_at_sea = may_chart && ai.naval_recon_is_the_missing_arm(g, pid);
        let ship = blind_at_sea
            .then(|| ai.best_naval_recon(g, pid, cid))
            .flatten()
            .filter(|kind| !self.recon_too_slow_for_this_city(kind));
        if ship.is_some() && !recording {
            return ship.map(unit);
        }
        let (held, floor) = (self.has.military, self.military_floor);
        let soldier = ((held as f64) < floor).then(|| self.soldier_for_the_floor());
        let picked = scout.or(ship).or(soldier.flatten())?;
        think!(ai.journal, Cities, Detail,
               "Military floor takes the build";
               "holding {held} against a floor of {floor:.1}{}{}",
               if blind { ", and the empire has no eyes" } else { "" },
               if blind_at_sea { ", and no ship to chart the sea" } else { "" });
        Some(unit(picked))
    }

    /// Keep a low-production frontier city from paralyzing its opening on a
    /// 30-60 turn replacement Scout/Skirmisher/ship when the empire already
    /// holds 2+ cities and a productive city can build the recon unit instead.
    fn recon_too_slow_for_this_city(&self, kind: &str) -> bool {
        let (ai, g, pid, cid) = (self.ai, self.g, self.pid, self.cid);
        if self.has.cities < 2 || ai.minor || ai.barb || !ai.barbarian_tactics {
            return false;
        }
        let turns = BasicAi::unit_build_turns(g, pid, cid, kind);
        let soft_cap = g.standard_duration(24) as f64;
        let hard_cap = g.standard_duration(36) as f64;
        if turns <= soft_cap {
            return false;
        }
        if turns > hard_cap {
            return true;
        }
        let probe = unit(kind);
        g.player_city_ids(pid).into_iter().any(|other| {
            other != cid
                && g.can_produce(pid, other, &probe)
                && BasicAi::unit_build_turns(g, pid, other, kind) * 2.0 <= turns
        })
    }

    /// `None` leaves the soldier to a city that has it, or has it at the front, sooner.
    fn soldier_for_the_floor(&self) -> Option<String> {
        let (ai, g, pid, cid) = (self.ai, self.g, self.pid, self.cid);
        let held = self.has.military as f64;
        let kind = ai.combined_arms_unit(g, pid, cid, self.has.melee, self.has.ranged)?;
        // A plan can lend the army a higher floor than its own: see `lent_military_floor_base`.
        // Only a fast city builds for the difference.
        if let Some(base) = ai.lent_military_floor_base {
            let limit = g.standard_duration(LENT_FLOOR_MAX_BUILD_TURNS) as f64;
            let below_its_own = held < base * self.has.cities as f64;
            let fast = || BasicAi::unit_build_turns(g, pid, cid, &kind) <= limit;
            if !below_its_own && !fast() {
                return None;
            }
        }
        // `front-weighted-floor`
        let far_below = held < FRONT_FLOOR_SHARE * self.military_floor;
        if ai.front_weighted_floor && !far_below {
            let objective = ai.front_objective.filter(|objective| {
                BasicAi::another_city_arrives_sooner(g, pid, cid, &kind, *objective)
            });
            if let Some(objective) = objective {
                think!(ai.journal, Cities, Detail,
                       "Military floor leaves the {kind} to a city nearer the front";
                       "{} is {} tiles from the campaign's target; another city puts the unit \
                        there sooner", self.city.name, g.wdist(self.city.pos, objective));
                return None;
            }
        }
        Some(kind)
    }

    fn siege_support(&self) -> Option<Item> {
        let wanted = self.may_add_military && self.has.siege_support == 0 && self.has.melee >= 2;
        if self.ai.minor || !wanted {
            return None;
        }
        self.ai
            .siege_support_unit(self.g, self.pid, self.cid)
            .map(unit)
    }

    fn navy(&self) -> Option<Item> {
        let (ai, g, pid) = (self.ai, self.g, self.pid);
        let cap = ai
            .desired_navy(g, pid)
            .min(ai.lent_navy_cap.unwrap_or(usize::MAX));
        if !self.may_add_military
            || BasicAi::naval_counts(g, pid).0 >= cap
            || (ai.settler_before_the_navy && self.major && self.settler_is_due())
        {
            return None;
        }
        ai.best_naval_unit(g, pid, self.cid).map(unit)
    }

    /// The last resort of a city that has nothing else to build.
    fn soldier(&self) -> Option<Item> {
        if !self.may_add_military {
            return None;
        }
        let (melee, ranged) = (self.has.melee, self.has.ranged);
        self.ai
            .combined_arms_unit(self.g, self.pid, self.cid, melee, ranged)
            .map(unit)
    }

    // ---- what is built once

    /// The district or building that a Great Person on the map needs. We have paid for that
    /// person already.
    fn great_person_site(&self) -> Option<Item> {
        self.ai
            .live_great_person_activation_item(self.g, self.pid, self.cid)
    }

    fn one_time_works(&self) -> Option<Item> {
        if !self.major {
            return None;
        }
        self.first_of(&[
            Self::spaceport,
            Self::museum_digger,
            Self::spy,
            Self::product,
            Self::one_time_project,
        ])
    }

    /// The empire's first. `first-pad-in-the-forge` lets only a producer have it.
    fn spaceport(&self) -> Option<Item> {
        let (ai, g, pid) = (self.ai, self.g, self.pid);
        let player = &g.players[pid];
        if ai.exclude_space_race
            || !g.victory_conditions.science
            || !player.techs.contains(&crate::name!("rocketry"))
        {
            return None;
        }
        let begun = if player.live_great_person_activation_needs.is_empty() {
            self.empire_has_or_builds(crate::name!("spaceport"))
        } else {
            // On the live board an unfinished district is a foundation and in no queue.
            BasicAi::empire_district_family_ready_or_queued(g, pid, "spaceport")
        };
        if begun || !ai.first_pad_city_allowed(g, pid, self.cid) {
            return None;
        }
        let district = crate::name!("spaceport");
        let pos = g.district_sites(self.cid, district).into_iter().next()?;
        self.if_allowed(Item::District { district, pos })
    }

    /// A Culture seat fills its empty Museum before it trains another Spy.
    fn museum_digger(&self) -> Option<Item> {
        self.ai.culture_museum_digger(self.g, self.pid, self.cid)
    }

    fn spy(&self) -> Option<Item> {
        if self.ai.spy_training_paused {
            return None;
        }
        self.if_allowed(unit("spy"))
    }

    fn product(&self) -> Option<Item> {
        let mut items = self.g.producible_items(self.pid, self.cid).into_iter();
        items.find(|item| matches!(item, Item::Product { .. }))
    }

    /// The cheapest project that is done once. The two laser stations repeat, but each one
    /// brings the Exoplanet Expedition nearer.
    fn one_time_project(&self) -> Option<Item> {
        let (ai, g, pid) = (self.ai, self.g, self.pid);
        let space = !ai.exclude_space_race && g.victory_conditions.science;
        let open = |name: &str, repeatable: bool| match name {
            "lagrange_laser_station" | "terrestrial_laser_station" => space,
            launch if Game::is_space_project(launch) => space && !repeatable,
            _ => !repeatable && !ai.nuclear_project_barred(name),
        };
        let mut research = None;
        let work = g
            .rules
            .projects
            .iter()
            .filter(|(name, spec)| open(name.as_str(), spec.repeatable))
            .filter_map(|(name, _)| self.if_allowed(Item::Project { project: *name }))
            .filter(|item| {
                if let Some(grants) = self.research_before_nuclear_project(item) {
                    research = Some(grants);
                    false
                } else {
                    true
                }
            })
            .map(|item| (g.item_cost_for(pid, &item), format!("{item:?}"), item))
            .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then_with(|| a.1.cmp(&b.1)))
            .map(|(_, _, item)| item);
        // A launch or laser still goes first. The nuclear project can only
        // start in one city. Once a city has just queued grants in its place,
        // let the other cities keep their normal priorities.
        work.or_else(|| {
            research.filter(|grants| {
                !g.cities.values().any(|c| {
                    c.owner == pid && c.queue.first() == Some(grants) && c.production <= 0.0
                })
            })
        })
    }

    /// Before laser stations unlock, a Science seat can run a shorter
    /// project to help finish the research. After the Moon Landing this
    /// applies beyond the Spaceport too. Otherwise a slower city simply
    /// takes over the same project from the launch city.
    fn research_before_nuclear_project(&self, item: &Item) -> Option<Item> {
        let Item::Project { project } = item else {
            return None;
        };
        if !matches!(project.as_str(), "manhattan_project" | "operation_ivy")
            || self.ai.goal_project != Some("campus_research_grants")
            || self.ai.exclude_space_race
            || !self.g.victory_conditions.science
        {
            return None;
        }
        let (g, pid, cid) = (self.g, self.pid, self.cid);
        let player = &g.players[pid];
        let launches = &player.science_projects;
        if player.techs.contains(&crate::name!("offworld_mission"))
            || g.item_invested_production(cid, item) > 0.0
            || g.host_saved_work
                .get(&cid)
                .and_then(|saved| saved.get(&Game::production_block_key(item)))
                .is_some_and(|&work| work > 0.0)
            || !(g.city_has_district_family(self.city, crate::name!("spaceport"))
                || launches.contains("launch_moon_landing")
                || launches.contains("launch_mars_colony")
                || launches.contains("exoplanet_expedition"))
        {
            return None;
        }
        let grants = self.if_allowed(Item::Project {
            project: crate::name!("campus_research_grants"),
        })?;
        let turns = |project: &Item| {
            g.host_production_turns(cid, project).unwrap_or_else(|| {
                (g.item_cost_for(pid, project) / g.city_yields(cid).production.max(0.5)).ceil()
            })
        };
        (turns(&grants) < turns(item)).then_some(grants)
    }

    // ---- Settlers, Builders and Traders

    fn settler(&self) -> Option<Item> {
        if !self.major {
            return None;
        }
        let (ai, g, pid, cid) = (self.ai, self.g, self.pid, self.cid);
        let Holdings {
            cities, settlers, ..
        } = self.has;
        let target = ai.w.city_target;
        let gates = ai.settler_gates(g, pid, self.city.pop, cities, settlers);
        if !(gates.room && gates.none_in_flight && gates.grown && gates.in_window) {
            self.note_closed_settler_gates(&gates);
            return None;
        }
        if !ai.city_trains_settlers(g, pid, cid) {
            think!(ai.journal, Cities, Detail,
                   "No settler: {} cannot train one", self.city.name;
                   "a policy card or the host's own menu refuses it; {cities} cities \
                    against a target of {target:.1}, and the city builds something else");
            return None;
        }
        if !ai.has_practical_settle_site(g, pid) {
            think!(ai.journal, Cities, Detail,
                   "No settler: every reachable site is refused";
                   "{cities} cities against a target of {target:.1}, and the site \
                    search found nothing within reach");
            return None;
        }
        if !ai.settler_seat_admits(cid, settlers) {
            think!(ai.journal, Cities, Detail,
                   "No settler: the walker would take no free seat from {}", self.city.name;
                   "delegated-settler-asks-the-walker: {settlers} settler{} out or \
                    queued against {} the site gate admits from this city; {cities} \
                    cities against a target of {target:.1}",
                   if settlers == 1 { "" } else { "s" },
                   ai.settler_seat_cap(cid).unwrap_or(0));
            return None;
        }
        Some(unit("settler"))
    }

    /// An empire that ends the game with one city can say which gate was closed.
    fn note_closed_settler_gates(&self, gates: &SettlerGates) {
        let (ai, g) = (self.ai, self.g);
        if !ai.journal.wants(crate::reasoning::Level::Detail) {
            return;
        }
        let mut why: Vec<&str> = Vec::new();
        if !gates.room {
            why.push("already at the city target");
        }
        if !gates.none_in_flight {
            why.push(if ai.delegated_wanderer_hold {
                "a long-wandering settler holds the delegated pipeline"
            } else if gates.parked_brake {
                "a parked settler holds the pipeline"
            } else if gates.pipeline > 1 {
                "the settler pipeline is full"
            } else {
                "a settler is already in flight"
            });
        }
        if !gates.grown {
            why.push("the city is below settler_min_pop");
        }
        if !gates.in_window {
            why.push("past settler_stop_turn");
        }
        think!(ai.journal, Cities, Detail,
               "No settler: {}", why.join(", ");
               "{} cities and {} settlers ({} \
                stranded) against a target of {:.1}, turn {} of {:.0}",
               self.has.cities, self.has.settlers, gates.stranded,
               ai.w.city_target, g.turn, ai.w.settler_stop_turn);
    }

    fn builder(&self) -> Option<Item> {
        let wanted = self.ai.w.builder_per_city * self.has.cities as f64;
        let short = (self.has.builders as f64) < wanted;
        (short && BasicAi::has_builder_work(self.g, self.pid)).then(|| unit("builder"))
    }

    fn trader(&self) -> Option<Item> {
        let (ai, g, pid, cid) = (self.ai, self.g, self.pid, self.cid);
        if ai.minor || !ai.should_add_trader_in_city_for_controller(g, pid, cid, self.has.traders) {
            return None;
        }
        self.if_allowed(unit("trader"))
    }

    // ---- districts

    fn city_state_district(&self) -> Option<Item> {
        if !self.ai.minor {
            return None;
        }
        BasicAi::minor_district_item(self.g, self.pid, self.cid)
    }

    /// A harbor belongs to the plan for the sea, and later ships are built there. So it
    /// does not wait for every district on land.
    fn harbor(&self) -> Option<Item> {
        let (g, pid, cid) = (self.g, self.pid, self.cid);
        if self.ai.minor
            || !BasicAi::city_is_coastal(g, cid)
            || g.city_has_district_family(self.city, crate::name!("harbor"))
        {
            return None;
        }
        self.on_its_best_site(BasicAi::civ_district(g, pid, "harbor"))
    }

    fn on_its_best_site(&self, district: Name) -> Option<Item> {
        let sites = self.g.district_sites(self.cid, district).into_iter();
        let rated = sites.map(|pos| (self.g.district_yields(district, pos).total(), pos));
        let (_, pos) = rated.max_by(|a, b| a.partial_cmp(b).unwrap())?;
        self.if_allowed(Item::District { district, pos })
    }

    fn district(&self) -> Option<Item> {
        let families = self.districts_by_weight();
        families
            .into_iter()
            .find_map(|(family, _)| self.district_of(family))
    }

    /// The district of `family` that this civilization builds: Greece has an Acropolis and
    /// never a Theater Square.
    fn district_of(&self, family: &str) -> Option<Item> {
        let (g, pid) = (self.g, self.pid);
        let player = &g.players[pid];
        if family == "holy_site" && player.religion.is_none() && !self.may_enter_prophet_race() {
            return None;
        }
        if g.city_has_district_family(self.city, Name::new(family)) {
            return None;
        }
        let district = BasicAi::civ_district(g, pid, family);
        let spec = &g.rules.districts[&district];
        let known = spec.tech.is_none_or(|tech| player.techs.contains(&tech))
            && spec
                .civic
                .is_none_or(|civic| player.civics.contains(&civic));
        if !known {
            return None;
        }
        self.on_its_best_site(district)
    }

    /// One Holy Site is enough to race for a Prophet, and no number of them helps once every
    /// religion is founded. A founder may build as many as it likes.
    fn may_enter_prophet_race(&self) -> bool {
        !self.ai.skip_prophet_race
            && self.g.religions_founded() < self.g.max_religions()
            && !self.empire_has_or_builds(crate::name!("holy_site"))
    }

    fn empire_has_or_builds(&self, family: Name) -> bool {
        let g = self.g;
        let builds = |city: &City| {
            matches!(city.queue.first(), Some(Item::District { district, .. })
                if g.district_family(*district) == family)
        };
        let mut mine = g.cities.values().filter(|city| city.owner == self.pid);
        mine.any(|city| g.city_has_district_family(city, family) || builds(city))
    }

    /// The families that this seat wants, the most wanted first.
    fn districts_by_weight(&self) -> Vec<(&'static str, f64)> {
        let (ai, g, w) = (self.ai, self.g, &self.ai.w);
        if ai.minor {
            return Vec::new();
        }
        let weights = [w.d_campus, w.d_commercial, w.d_holy, w.d_theater];
        let mut wanted: Vec<_> = DISTRICT_PRIORITY.into_iter().zip(weights).collect();
        // `industry-in-the-district-list`: between the Campus and the Commercial Hub.
        if ai.industry_in_the_district_list && self.major {
            wanted.push(("industrial_zone", 0.5 * (w.d_campus + w.d_commercial)));
        }
        let top = |wanted: &[(&str, f64)]| wanted.iter().map(|(_, w)| *w).fold(0.0, f64::max);
        if ai.amenity_districts {
            let lane_top = top(&wanted);
            wanted.extend(self.amenity_district(lane_top));
        }
        // The weights are the same in every city, and in every genome of the league the
        // Theater Square is the last of the four. A city reaches it only when it holds the
        // other three, so one live empire ordered 28 Campuses and no Theater Square. A
        // family counts for less, the more of our cities have it.
        if ai.district_coverage {
            let cities = g.cities.values();
            let mine: Vec<&City> = cities.filter(|city| city.owner == self.pid).collect();
            let total = mine.len().max(1) as f64;
            for (family, weight) in &mut wanted {
                let family = Name::new(family);
                let has = |city: &&&City| g.city_has_district_family(city, family);
                let have = mine.iter().filter(has).count() as f64;
                *weight *= 1.0 - 0.5 * (have / total);
            }
        }
        // `enter-the-prophet-race-2`: the empire's first Holy Site leads while the race is open.
        if ai.enter_prophet_race
            && !ai.skip_prophet_race
            && g.players[self.pid].religion.is_none()
            && !self.empire_has_or_builds(crate::name!("holy_site"))
        {
            let lead = top(&wanted) + 1.0;
            let site = wanted.iter_mut().find(|(family, _)| *family == "holy_site");
            if let Some((_, weight)) = site {
                *weight = lead;
            }
        }
        wanted.sort_by_shared(|a, b| b.1.partial_cmp(&a.1).unwrap());
        wanted
    }

    /// A city short of Amenities asks first for the district that brings them, because the
    /// shortage lowers what every other district pays. One Amenity too few costs a tenth, and
    /// a young city is always one short. So it takes a deeper shortage, or a city that has
    /// its first districts: see [`BasicAi::amenity_repair_outranks_lane`].
    fn amenity_district(&self, lane_top: f64) -> Option<(&'static str, f64)> {
        let g = self.g;
        let deficit = (-g.city_amenity_surplus(self.city)).max(0) as f64;
        let specialty = |district: &&Name| {
            !matches!(
                g.district_family(**district).as_str(),
                "city_center" | "aqueduct" | "neighborhood" | "canal" | "dam"
            )
        };
        let held = self.city.districts.keys().filter(specialty).count();
        BasicAi::amenity_repair_outranks_lane(deficit, held)
            .then_some(("entertainment_complex", lane_top + deficit))
    }

    // ---- buildings, wonders and projects

    fn monument(&self) -> Option<Item> {
        BasicAi::civ_building(self.g, self.pid, self.cid, "monument")
    }

    /// `campus-buildings-first`: a Library, University or Research Lab before another
    /// district.
    fn campus_building(&self) -> Option<Item> {
        self.ai
            .campus_buildings_first_item(self.g, self.pid, self.cid)
    }

    /// `industry-in-the-district-list`: a Workshop or Factory before another district.
    fn industry_building(&self) -> Option<Item> {
        if !self.ai.industry_in_the_district_list || !self.major {
            return None;
        }
        BasicAi::industry_building_item(self.g, self.pid, self.cid)
    }

    /// The cheapest building, and with `science-building-first` one that makes science.
    ///
    /// The Art and the Archaeological Museum cost the same and differ only in what they
    /// hold. An artifact needs an Archaeologist, a unit that costs more than the Museum, so
    /// its slot counts for half; a seat that means to dig counts it double. Slots decide
    /// only between two buildings that both have them. Used in every tie, they put an
    /// Obelisk before a Monument.
    fn building(&self) -> Option<Item> {
        let (ai, g, pid) = (self.ai, self.g, self.pid);
        let buildings = &g.rules.buildings;
        let digs = (ai.digs_one_museum && !BasicAi::owns_dig_museum(g, pid))
            || (ai.dig_museums_wanted > 0
                && BasicAi::dig_museums_owned(g, pid) < ai.dig_museums_wanted);
        let slots_decide = ai.slot_kind_tiebreak || digs;
        let slot_worth = |building: &Name| -> f64 {
            let slots = buildings[building].great_work_slots.iter();
            let artifact = if digs { 2.0 } else { 0.5 };
            slots
                .map(|(kind, count)| {
                    let count = (*count).max(0) as f64;
                    count * if kind == "artifact" { artifact } else { 1.0 }
                })
                .sum()
        };
        let by_slots = |a: &Name, b: &Name| {
            if !slots_decide {
                return Ordering::Equal;
            }
            let (a, b) = (slot_worth(a), slot_worth(b));
            if a <= 0.0 || b <= 0.0 {
                return Ordering::Equal;
            }
            b.partial_cmp(&a).unwrap_or(Ordering::Equal)
        };
        let science =
            |building: &Name| ai.science_building_first && buildings[building].yields.science > 0.0;
        let candidates = ai.fallback_buildings(g, pid, self.cid).into_iter();
        let (_, building) = candidates.min_by(|(cost_a, a), (cost_b, b)| {
            science(b)
                .cmp(&science(a))
                .then_with(|| cost_a.cmp(cost_b))
                .then_with(|| by_slots(a, b))
                .then_with(|| a.cmp(b))
        })?;
        Some(Item::Building { building })
    }

    fn wonder(&self) -> Option<Item> {
        let developed = self.city.buildings.len() as f64 >= self.ai.w.wonder_min_bld;
        if self.ai.minor || !developed {
            return None;
        }
        // Once a delegated Science seat enters the Industrial/Space stretch
        // (Scientific Theory, Industrialization, Rocketry, or a met rival in
        // space), let idle core cities fall through to Campus Research Grants
        // instead of starting random fallback Wonders (e.g. Panama Canal,
        // Venetian Arsenal, Potala Palace, Stonehenge).
        let late_science_fallback_skip = self.ai.goal_project == Some("campus_research_grants")
            && (self.g.players[self.pid]
                .techs
                .contains(&crate::name!("scientific_theory"))
                || self.g.players[self.pid]
                    .techs
                    .contains(&crate::name!("industrialization"))
                || self.g.players[self.pid]
                    .techs
                    .contains(&crate::name!("rocketry"))
                || self.g.players.iter().any(|other| {
                    other.id != self.pid
                        && other.alive
                        && other.is_major()
                        && self.g.has_met(self.pid, other.id)
                        && (other.techs.contains(&crate::name!("rocketry"))
                            || !other.science_projects.is_empty())
                }));
        if late_science_fallback_skip {
            return None;
        }
        BasicAi::fallback_wonder_for_goal(
            self.g,
            self.pid,
            self.cid,
            self.ai.goal_project,
            self.ai.filter_religion_fallback_wonders,
        )
    }

    /// Their first cost is low, so any earlier in the list a city would repeat them for ever.
    /// A finished city-state may leave its queue empty.
    fn repeatable_project(&self) -> Option<Item> {
        if !self.major {
            return None;
        }
        let projects = self.ai.fallback_projects(self.g, self.pid, self.cid);
        projects.into_iter().next()
    }
}
