//! `culture-seat-theater-first` gives eligible Culture cities priority for
//! their first Theater Square or Acropolis. Once one stands, the free-slot
//! Campus claim can take a single slot for an equally quick first Campus in
//! peacetime. On 12 of 24 Deity Culture starts playing both claims from
//! December 6–12, another Theater entered a queue after Writing with no
//! Campus standing or queued. Of the 19 opening runs that reached turn 150,
//! only three had Flight.
//!
//! **Why (live Prince Pericles, 2026-10-30, the first two Culture seats).**
//! - Drama and Poetry came at t62 and t63, but the first Acropolis was started
//!   only at t110 and t121: 50-60 turns of an unlocked culture district never
//!   built while the Campus claims (`campus-claims-the-free-slot-2`,
//!   `campus-before-the-army-2` and the rest, all forced on the domination
//!   lineage and none gated on the victory target) took every first slot.
//!   civvis-20261030T043401Z stood at 5 / 7 / 10 Campuses and 0 / 0 / 3
//!   Acropoleis at t80 / t100 / t138, with 0 Great Works at t138.
//! - Tourism ran 8 a turn from t60 to t120 in both games, against rivals
//!   already hosting visitors. 043401Z still won at t188, but 044531Z lost
//!   a Culture race to France at t228 with our tourism at 317 and rising:
//!   France held 24 visiting tourists at t150 when we had 0, and the
//!   Theater chain started 50 turns late is the gap.
//!
//! **What the gene does.** For a Culture seat, a city with no Theater Square
//! standing or queued that can finish one in time
//! ([`BasicAi::first_theater_item`]) claims it: an idle queue, or one over a
//! deferrable head that keeps its progress. A Settler, Walls, a wonder, a
//! project, a repair, the faith defence's Holy Site, Shrine or Temple, an
//! Aqueduct, anything finishing this turn, a military unit while a major is
//! at war with us, and the queues other claims hold keep their place. The
//! claim runs after the Campus claims; the free-slot Campus claim yields a
//! city this claim wants ([`AdvancedAi::culture_theater_item`]), and the
//! delegated governor's rescoring leaves the claimed Theater alone
//! ([`AdvancedAi::culture_theater_holds`]).
//!
//! A seat defending against a Culture leader can also claim the district
//! and its buildings. Its Campuses always limit that investment. See
//! [`AdvancedAi::needs_theater_chain`].
//!
//! **Version two, `culture-seat-theater-first-2`, balances the claim against
//! the Campuses.** A city claims its first Theater Square only while the
//! empire's Theater Squares, standing or queued, number fewer than its
//! Campuses (at least one: the first Theater always goes ahead, which keeps
//! version one's fix); otherwise the free-slot Campus claim keeps that city's
//! slot. The two settle near one each. Live King culture seats today stood
//! at 2-4 Campuses against 4-5 Theaters at t100 (063953Z 2/4, 081602Z 2/4,
//! 091422Z 4/5, 112906Z 3/5) and 2-7 Campuses on 7-10 cities at t150, sat
//! 5-10 technologies behind the rival mean, and lost mostly to a rival
//! Science finish at t222-244. Small cities hold one or two district slots,
//! so a Theater first in every city leaves each Campus waiting for the
//! second. Enabling one version turns the other off.
//!
//! **`culture-theaters-lead-the-campuses` takes that balance away again for a
//! planning seat, and is off by default.** With it a Theater Square waits for
//! no Campus and the two-Campus claim below stands aside; Campuses come by
//! the ordinary claims and the governor. Played as a trial switch on
//! 2027-01-01 and 01-02, same maps and deal as its control:
//!
//! | Bench | Control wins | Without the balance |
//! |---|---:|---:|
//! | Rated Culture seat, nobody answers it, 600 games a side | 207 | 233 |
//! | Live Culture list, Prince rivals, 300 maps | 151 | 172 |
//! | Live Culture list, King rivals, 300 maps | 118 | 136 |
//!
//! Map by map at Prince and King together 101 were gained and 62 lost
//! (sign test 0.003), and the Culture win came 6 and 4 turns sooner on the
//! maps both arms won. The price is the one version two was written to
//! avoid: 0.3 Campuses at turn 80 where the control holds 2.2, three to
//! four technologies fewer in the middle of the game, and Radio later (37%
//! of seats know it at turn 140, for 76%). Visitors still lead, 1.22 times the
//! control's at turn 150. Those tables model Civilization's own AI; against
//! RHAI with bonuses the seat wins 2 real games of 16 either way, so the
//! rule ships off until a test on new maps decides.
//!
//! The first district must also finish its first Amphitheater. Native Deity
//! Pericles 20261106T211946Z had three Acropoleis at turn 60, five at 100,
//! and no Amphitheater or Tourism through turn 100. The ordinary governor
//! kept selecting infrastructure; the first Amphitheater arrived after 120.
//! Both versions therefore reserve one safe, fastest build for the empire's
//! first Amphitheater, leaving settlers, defenses and imminent completions
//! under the same protections as the district claim. Additional Amphitheaters
//! may be built in parallel after the first: a safe, solvent city must
//! finish within fourteen Online turns, with at least twenty-eight more turns to use it.
//! Native Deity 20261107T040449Z and 044901Z had five/four Acropoleis
//! at turn 100 but only one Amphitheater through 125; infrastructure kept
//! displacing the remaining writing slots, Culture income and Writer points.
//!
//! The first Art Museum receives the same reservation after Humanism. Native
//! Deity Pericles 20261106T233736Z still had no art slots at turn 162 despite
//! 1,555 Faith and 472 Artist points: patronage correctly refused an unusable
//! creator. One legal Art Museum opens three slots and the Artist economy; an
//! Archaeological Museum does not supply compatible art slots.
//! A reserved University keeps its queue ahead of that first Museum unless a
//! recruited cultural person needs the Museum's slot chain. Native Deity
//! Pericles 20261109T005826Z/t101 claimed a four-turn University and replaced
//! it with a Museum in the same pass; the University first stood at t129.

use super::*;

pub(super) type CultureSiteReservation = (
    Arc<BTreeMap<u32, BTreeSet<String>>>,
    Arc<BTreeMap<u32, BTreeSet<Name>>>,
);

impl AdvancedAi {
    /// Buy one native-quoted hill when ownership alone prevents a Greek
    /// Culture city's first Acropolis. The next host frame, rather than this
    /// suitability hint, must authorize district construction.
    pub(super) fn culture_acropolis_site_purchase(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<CultureSiteReservation> {
        if !self.theater_first_active(g)
            || self.active_victory_target(g) != Some(VictoryTarget::Culture)
            || (self.theater_first_active(g) && !self.theaters_go_ahead(g, pid))
            || g.players[pid].civ != "Greece"
            || !g.players[pid]
                .civics
                .contains(&crate::name!("drama_poetry"))
            || g.players[pid].gold_per_turn < 0.0
            || g.at_war_with_a_major(pid)
        {
            return None;
        }
        let reserve = self.purchase_upkeep_floor(
            g,
            pid,
            self.base
                .reserve_floor
                .max(self.threatened_city_gold_floor(g, pid, plan)),
        );

        let acropolis = crate::name!("acropolis");
        let mut choice: Option<(f64, u32, Pos)> = None;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            // The picker can reject a slow build despite a legal owned site.
            // A positive native placement offer needs no additional hill.
            let native_owned_site = g
                .host_district_plots
                .get(&cid)
                .and_then(|plots| plots.get(&acropolis))
                .is_some_and(|sites| !sites.is_empty());
            if plan.threatened_city == Some(cid)
                || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
                || !g.city_accepts_new_district_site(city, acropolis)
                || city.queue.iter().any(|item| {
                    matches!(item, Item::District { district, .. }
                    if g.district_family(*district) == "theater_square")
                })
                || native_owned_site
                || BasicAi::first_theater_item(g, pid, cid).is_some()
            {
                continue;
            }
            let Some(quotes) = g.host_plot_purchases.get(&cid) else {
                continue;
            };
            for quote in quotes {
                if quote.can_have_acropolis != Some(true) {
                    continue;
                }
                let Some(cost) = g.plot_purchase_cost(pid, cid, quote.pos) else {
                    continue;
                };
                if g.players[pid].gold - cost + f64::EPSILON < reserve {
                    continue;
                }
                let candidate = (cost, cid, quote.pos);
                if choice.is_none_or(|old| {
                    candidate
                        .0
                        .total_cmp(&old.0)
                        .then_with(|| candidate.1.cmp(&old.1))
                        .then_with(|| candidate.2.cmp(&old.2))
                        .is_lt()
                }) {
                    choice = Some(candidate);
                }
            }
        }
        let (cost, city, pos) = choice?;
        if g.apply(pid, &Action::BuyPlot { city, pos, cost }).is_err() {
            return None;
        }
        think!(self.journal(), Cities, Decision,
            "{} buys a native Acropolis site", g.cities[&city].name;
            "culture-seat-theater-first: {cost:.0} Gold at {pos:?}; placement waits for the host's build menu");
        let held = (
            Arc::clone(&g.blocked_production),
            Arc::clone(&g.blocked_districts),
        );
        let mut production = (*held.0).clone();
        let mut districts = (*held.1).clone();
        let actor = &g.cities[&city];
        for (district, spec) in &g.rules.districts {
            if !spec.specialty
                || g.district_family(*district) == "theater_square"
                || actor.owned_tiles.iter().any(|position| {
                    g.map.tiles[position]
                        .district_foundation
                        .as_ref()
                        .is_some_and(|foundation| {
                            g.district_family(foundation.district) == g.district_family(*district)
                        })
                })
            {
                continue;
            }
            districts.entry(city).or_default().insert(*district);
            production
                .entry(city)
                .or_default()
                .insert(format!("district:{district}"));
        }
        g.blocked_districts = Arc::new(districts);
        g.replace_blocked_production(production);
        Some(held)
    }

    pub(super) fn release_culture_acropolis_site(
        g: &mut Game,
        held: Option<CultureSiteReservation>,
    ) {
        if let Some((production, districts)) = held {
            g.blocked_districts = districts;
            g.replace_blocked_production((*production).clone());
        }
    }

    /// Either version is on, or auto-armed on large No-Barbarians boards.
    fn theater_first_active(&self, g: &Game) -> bool {
        self.culture_seat_theater_first_2 || self.large_no_barbarians_planning_game(g)
    }

    /// A Culture seat can use `culture-theaters-lead-the-campuses` to
    /// claim Theaters before Campuses. Defenders and large league tables
    /// where the seat opens with Science ([`Self::culture_waits_here`])
    /// keep version two's gate. See
    /// `docs/eval/2027-01-02-culture-theaters-lead-the-campuses.md`.
    fn theaters_go_ahead(&self, g: &Game, pid: usize) -> bool {
        (self.culture_theaters_lead_the_campuses
            && self.plays_planning_rules()
            && self.active_victory_target(g) == Some(VictoryTarget::Culture)
            && !self.culture_waits_here(g, pid))
            || self.theaters_trail_campuses(g, pid)
    }

    /// Version two's gate: the empire's Theater Squares, standing or queued,
    /// number fewer than its Campuses, or than one. Once a Culture empire of
    /// four or more cities has funded its two-Campus science foundation
    /// (matching `culture_other_campuses_cover_foundation`) or reached Flight,
    /// further Theater Squares are no longer held behind a third Campus.
    /// Only the offense lifts that limit. Defenders keep at most one
    /// priority Theater per Campus, with a first one before any Campus.
    fn theaters_trail_campuses(&self, g: &Game, pid: usize) -> bool {
        let holds = |city: &crate::game::City, family: &str| {
            g.city_has_district_family(city, Name::new(family))
                || city.queue.iter().any(|item| {
                    matches!(item, Item::District { district, .. }
                        if g.district_family(*district) == family)
                })
        };
        let (mut cities, mut theaters, mut campuses) = (0usize, 0usize, 0usize);
        for city in g.cities.values().filter(|city| city.owner == pid) {
            cities += 1;
            theaters += usize::from(holds(city, "theater_square"));
            campuses += usize::from(holds(city, "campus"));
        }
        if self.active_victory_target(g) == Some(VictoryTarget::Culture)
            && ((campuses >= 2 && cities >= 4)
                || g.players[pid].techs.contains(&crate::name!("flight")))
        {
            return true;
        }
        theaters < campuses.max(1)
    }

    /// A safe city with no Theater standing or queued can claim its
    /// first one, either for Culture or to defend against it.
    pub(super) fn culture_theater_item(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
    ) -> Option<(Item, f64)> {
        if !self.theater_first_active(g)
            || !self.needs_theater_chain(g, pid)
            || !self.theaters_go_ahead(g, pid)
        {
            return None;
        }
        let city = g.cities.get(&cid)?;
        if city.owner != pid
            || plan.threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
        {
            return None;
        }
        let queued = city.queue.iter().any(|item| {
            matches!(item, Item::District { district, .. }
                if g.district_family(*district) == "theater_square")
        });
        if queued {
            return None;
        }
        let item = BasicAi::first_theater_item(g, pid, cid)?;
        let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
            g.item_cost_for(pid, &item) / g.city_yields(cid).production.max(0.5)
        });
        Some((item, turns))
    }

    /// Whether this claim protects the current queue against later routine
    /// decisions, including the Culture seat's Monument pass.
    pub(super) fn culture_theater_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        if !self.theater_first_active(g) || !self.needs_theater_chain(g, pid) {
            return false;
        }
        if self.culture_faith_source_holds(g, pid, cid, plan, item) {
            return true;
        }
        match item {
            Item::District { district, .. } if g.district_family(*district) == "campus" => {
                let v2_balancing = self.theater_first_active(g)
                    && !g.players[pid].techs.contains(&crate::name!("flight"))
                    && g.cities.get(&cid).is_some_and(|city| {
                        city.owner == pid
                            && plan.threatened_city != Some(cid)
                            && city.queue.first() == Some(item)
                            && !g.city_has_district_family(city, crate::name!("campus"))
                    });
                v2_balancing
            }
            Item::Building { building } => {
                [crate::name!("amphitheater"), crate::name!("art_museum")]
                    .into_iter()
                    .any(|family| {
                        g.building_is_family(*building, family)
                            && (self.culture_needs_first_building(g, pid, family)
                                || (family == "amphitheater"
                                    && Self::culture_followup_amphitheater_turns(
                                        g, pid, cid, plan,
                                    )
                                    .is_some()))
                    })
                    && g.cities.get(&cid).is_some_and(|city| {
                        city.owner == pid
                            && plan.threatened_city != Some(cid)
                            && city.queue.first() == Some(item)
                    })
            }
            Item::District { district, .. } => {
                g.district_family(*district) == "theater_square"
                    && g.cities.get(&cid).is_some_and(|city| {
                        city.owner == pid
                            && plan.threatened_city != Some(cid)
                            && !g.city_has_district_family(city, crate::name!("theater_square"))
                    })
            }
            _ => false,
        }
    }

    /// Whether the queue head `item` may wait for the Theater Square.
    pub(super) fn culture_theater_may_defer(
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
        at_major_war: bool,
    ) -> bool {
        if Self::live_gp_cultural_building_commitment(g, pid, cid, item) {
            return false;
        }
        let remaining =
            g.item_cost_for_city(pid, cid, item) - g.item_invested_production(cid, item);
        if remaining <= g.city_yields(cid).production {
            return false;
        }
        match item {
            Item::Unit { unit } => {
                if *unit == "settler" {
                    return false;
                }
                match g.rules.units.get(unit) {
                    Some(spec) if spec.class == "military" => !at_major_war,
                    Some(_) => matches!(unit.as_str(), "builder" | "scout" | "trader"),
                    None => false,
                }
            }
            Item::Building { building } => {
                !g.rules.is_wall(*building)
                    && !matches!(building.as_str(), "shrine" | "temple")
                    && g.rules
                        .buildings
                        .get(building)
                        .is_none_or(|spec| spec.district.as_deref() != Some("government_plaza"))
            }
            Item::District { district, .. } => {
                let family = g.district_family(*district);
                family != crate::name!("aqueduct")
                    && family != crate::name!("holy_site")
                    && family != crate::name!("theater_square")
                    && family != crate::name!("government_plaza")
            }
            _ => false,
        }
    }

    /// With a Theater already standing, let one city fund the research for
    /// Flight before starting another Theater. A paid Theater keeps its slot.
    /// Compare two host quotes on a live board, or two estimates in simulation.
    fn claim_first_campus_before_another_theater(
        &self,
        g: &mut Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        theater: &Item,
        theater_turns: f64,
    ) -> Option<f64> {
        if g.item_invested_production(cid, theater) > 0.0
            || g.host_saved_work
                .get(&cid)
                .and_then(|saved| saved.get(&Game::item_progress_key(theater)))
                .is_some_and(|work| *work > 0.0)
        {
            return None;
        }
        let (campus, turns) = self.free_slot_campus_candidate(g, pid, cid, plan, false)?;
        if g.host_buildable.contains_key(&cid) {
            g.host_production_turns(cid, theater)?;
            g.host_production_turns(cid, &campus)?;
        }
        if !turns.is_finite() || turns <= 0.0 || !theater_turns.is_finite() || turns > theater_turns
        {
            return None;
        }
        g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: campus,
            },
        )
        .ok()?;
        Some(turns)
    }

    /// Claim each eligible city's first Theater Square, allowing one early
    /// Campus alongside the Theater economy when both claims are enabled.
    pub(super) fn claim_culture_theaters(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.theater_first_active(g) || !self.needs_theater_chain(g, pid) {
            return;
        }
        let at_major_war = g.at_war_with_a_major(pid);
        let city_ids = g.player_city_ids(pid);
        let mut can_start_campus = false;
        for cid in city_ids {
            let Some((theater, turns)) = self.culture_theater_item(g, pid, cid, plan) else {
                continue;
            };
            if self.plays_planning_rules()
                && (self.pillaged_repair_item(g, pid, cid).is_some()
                    || self.paused_district_finish_item(g, pid, cid).is_some())
            {
                continue;
            }
            let head = g.cities[&cid].queue.first().cloned();
            if let Some(item) = &head {
                if self.early_settler_floor_holds(g, pid, cid, plan)
                    || self.culture_theater_holds(g, pid, cid, plan, item)
                    || self.bound_granary_holds(g, pid, cid, plan, item)
                    // See `advanced/acropolis_before_the_deterrent.rs`.
                    // `culture-seat-builds-past-the-deterrent`: see
                    // `advanced/culture_past_the_deterrent.rs`.
                    || (self.deterrent_holds_against_culture(g, pid, item)
                        && !self.quick_theater_passes_the_deterrent(g, turns))
                    || self.idle_route_trader_holds(g, pid, cid, plan, item)
                    || self.backlog_builder_holds(g, pid, cid, plan, item)
                    || self.capped_aqueduct_holds(g, pid, cid, plan, item)
                    || (self.plays_planning_rules()
                        && (self.near_done_head_holds(g, pid, cid, plan, item)
                            || self.stuck_trade_slot_market_holds(g, pid, cid, plan, item)
                            || self.science_road_build_holds(g, pid, cid, plan, item)
                            || self.capital_door_defender_holds(g, pid, cid, item)
                            || self.post_peace_defender_holds(g, pid, item)))
                    || !Self::culture_theater_may_defer(g, pid, cid, item, at_major_war)
                {
                    continue;
                }
            }
            let name = g.cities[&cid].name.clone();
            if can_start_campus {
                if let Some(eta) = self
                    .claim_first_campus_before_another_theater(g, pid, cid, plan, &theater, turns)
                {
                    can_start_campus = false;
                    think!(self.journal(), Cities, Decision,
                           "{name} starts the first Campus before another Theater Square";
                           "A Theater already stands. The Campus takes {eta:.1} turns and helps research Flight. Another Theater takes {turns:.1}.");
                    continue;
                }
            }
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: theater.clone(),
                },
            )
            .is_ok()
            {
                let goal = if self.active_victory_target(g) == Some(VictoryTarget::Culture) {
                    "for the Culture victory"
                } else {
                    "to keep more tourists at home"
                };
                think!(self.journal(), Cities, Decision,
                       "{name} claims its {} {goal}", Self::plain_item(&theater);
                       "culture-seat-theater-first: {turns:.1} turns, ahead of {}",
                       head.map_or_else(|| "an idle queue".to_string(), |item| format!(
                           "{} (it keeps its progress)", Self::plain_item(&item))));
            }
        }
        for building in [crate::name!("amphitheater"), crate::name!("art_museum")] {
            self.claim_first_culture_building(g, pid, plan, at_major_war, building);
        }
        self.claim_culture_faith_source(g, pid, plan);
        if self.theater_first_active(g) {
            self.claim_culture_balancing_campuses(g, pid, plan, at_major_war);
        }
    }

    /// When `culture-seat-theater-first-2` is armed without the broad
    /// free-slot Campus claims, fill the Culture seat's two-Campus science
    /// foundation once a Theater Square already stands so the empire never
    /// deadlocks at one Theater Square and zero Campuses.
    fn claim_culture_balancing_campuses(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        at_major_war: bool,
    ) {
        if !g.victory_conditions.culture
            || self.active_victory_target(g) != Some(VictoryTarget::Culture)
            || g.players[pid].techs.contains(&crate::name!("flight"))
            || self.theaters_go_ahead(g, pid)
        {
            return;
        }
        let has_campus = |game: &Game, city: &crate::game::City| {
            game.city_has_district_family(city, crate::name!("campus"))
                || city.queue.iter().any(|item| {
                    matches!(item, Item::District { district, .. }
                        if game.district_family(*district) == "campus")
                })
        };
        let mut campuses = g
            .cities
            .values()
            .filter(|city| city.owner == pid && has_campus(g, city))
            .count();
        if campuses >= 2 {
            return;
        }
        let budget = BasicAi::FIRST_CAMPUS_MAX_TURNS;
        let min_pop = super::campus_claims_the_free_slot::FREE_SLOT_CAMPUS_MIN_POP;
        while campuses < 2 {
            let mut best: Option<(f64, u32, Item)> = None;
            for cid in g.player_city_ids(pid) {
                let city = &g.cities[&cid];
                if city.pop < min_pop
                    || plan.threatened_city == Some(cid)
                    || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
                    || has_campus(g, city)
                    || g.city_has_district_family(city, crate::name!("theater_square"))
                    || city.queue.iter().any(|item| {
                        matches!(item, Item::District { district, .. }
                            if g.district_family(*district) == "theater_square")
                    })
                {
                    continue;
                }
                if self
                    .base
                    .race_site_city(g, pid)
                    .is_some_and(|(site, _)| site == cid)
                    || self
                        .culture_faith_source_target(g, pid, plan)
                        .is_some_and(|(source, _, _)| source == cid)
                {
                    continue;
                }
                let Some(campus) = BasicAi::first_campus_item_with_budget(g, pid, cid, budget)
                else {
                    continue;
                };
                let turns = g.host_production_turns(cid, &campus).unwrap_or_else(|| {
                    g.item_cost_for(pid, &campus) / g.city_yields(cid).production.max(0.5)
                });
                if self.plays_planning_rules()
                    && (self.pillaged_repair_item(g, pid, cid).is_some()
                        || self.paused_district_finish_item(g, pid, cid).is_some())
                {
                    continue;
                }
                if let Some(item) = city.queue.first() {
                    if self.early_settler_floor_holds(g, pid, cid, plan)
                        || self.bound_granary_holds(g, pid, cid, plan, item)
                        || self.culture_theater_holds(g, pid, cid, plan, item)
                        || self.deterrent_holds_against_culture(g, pid, item)
                        || self.idle_route_trader_holds(g, pid, cid, plan, item)
                        || self.backlog_builder_holds(g, pid, cid, plan, item)
                        || self.capped_aqueduct_holds(g, pid, cid, plan, item)
                        || (self.plays_planning_rules()
                            && (self.near_done_head_holds(g, pid, cid, plan, item)
                                || self.stuck_trade_slot_market_holds(g, pid, cid, plan, item)
                                || self.science_road_build_holds(g, pid, cid, plan, item)
                                || self.capital_door_defender_holds(g, pid, cid, item)
                                || self.post_peace_defender_holds(g, pid, item)))
                        || !Self::culture_theater_may_defer(g, pid, cid, item, at_major_war)
                    {
                        continue;
                    }
                }
                if best
                    .as_ref()
                    .is_none_or(|(old, old_cid, _)| (turns, cid) < (*old, *old_cid))
                {
                    best = Some((turns, cid, campus));
                }
            }
            let Some((turns, cid, campus)) = best else {
                break;
            };
            let head = g.cities[&cid].queue.first().cloned();
            let name = g.cities[&cid].name.clone();
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: campus.clone(),
                },
            )
            .is_err()
            {
                break;
            }
            campuses += 1;
            think!(self.journal(), Cities, Decision,
                   "{name} claims a balancing {} for the Culture seat", Self::plain_item(&campus);
                   "culture-seat-theater-first-2: {turns:.1} turns to fund the two-Campus science foundation ahead of {}",
                   head.map_or_else(|| "an idle queue".to_string(), |item| format!(
                       "{} (it keeps its progress)", Self::plain_item(&item))));
        }
    }

    /// Whether a Culture seat's claimed Theater Square, Amphitheater, or Art
    /// Museum at the head of `cid` should keep its queue against Settler
    /// claims: always for an idle Great Person's building, from two cities for
    /// the empire's first Theater Square, and from four cities for any claimed
    /// Theater Square or building. False with the gene off or off the Culture
    /// lane.
    pub(super) fn culture_queue_holds_settler(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        n_cities: usize,
    ) -> bool {
        if !self.theater_first_active(g)
            || self.active_victory_target(g) != Some(VictoryTarget::Culture)
        {
            return false;
        }
        let Some(head) = g.cities.get(&cid).and_then(|city| city.queue.first()) else {
            return false;
        };
        if Self::live_gp_cultural_building_commitment(g, pid, cid, head) {
            return true;
        }
        if !self.culture_theater_holds(g, pid, cid, plan, head) {
            return false;
        }
        if n_cities >= 4 {
            return true;
        }
        n_cities >= 2
            && matches!(head, Item::District { district, .. } if g.district_family(*district) == "theater_square")
            && !g.cities.values().any(|city| {
                city.owner == pid
                    && g.city_has_district_family(city, crate::name!("theater_square"))
            })
    }

    fn culture_needs_first_building(&self, g: &Game, pid: usize, family: Name) -> bool {
        !g.cities.values().any(|city| {
            city.owner == pid
                && city
                    .buildings
                    .iter()
                    .any(|building| g.building_is_family(*building, family))
        })
    }

    /// Finish a paid first Amphitheater when the floor is about to start a
    /// fresh repeat Settler in the same queue. In native 20261129T030443Z,
    /// Mecca had 11 Production banked and a six-turn offer at t54. Two
    /// settlers were already out, and the floor chose a new eight-turn
    /// Settler. Sana’a's comparable queue was training a needed deterrent.
    /// The floor has already verified this city's military and settler
    /// gates. The shorter build does not relax any of them.
    pub(super) fn claim_banked_first_amphitheater(
        &self,
        g: &mut Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        settler_turns: f64,
    ) -> bool {
        let building = crate::name!("amphitheater");
        let amphitheater = Item::Building { building };
        let settler = Self::early_settler_item();
        let city = &g.cities[&cid];
        let player = &g.players[pid];
        let host_bank = g.host_saved_work.get(&cid);
        let model_saved = g.item_invested_production(cid, &amphitheater);
        // The mirror keeps paused native work separate unless the broad
        // saved-work treatment is on. This one decision needs the receipt
        // even if that treatment is off. An active head already has it.
        let saved = if city.queue.first() == Some(&amphitheater) {
            model_saved
        } else {
            host_bank
                .and_then(|bank| bank.get(&Game::item_progress_key(&amphitheater)))
                .copied()
                .unwrap_or(0.0)
        };
        if !self.theater_first_active(g)
            || self.active_victory_target(g) != Some(VictoryTarget::Culture)
            || plan.threatened_city.is_some()
            || city.hp < CITY_MAX_HP
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
            || (player.gold_per_turn < 0.0
                && player.gold < 100.0 + 25.0 * g.player_city_ids(pid).len() as f64)
            || city.queue.first().is_some_and(|head| head != &amphitheater)
            || g.item_invested_production(cid, &settler) > 0.0
            || host_bank
                .and_then(|bank| bank.get(&Game::item_progress_key(&settler)))
                .is_some_and(|paid| *paid > 0.0)
            || !(saved.is_finite() && saved > 0.0)
            || !g.can_produce(pid, cid, &amphitheater)
            || !self.culture_needs_first_building(g, pid, building)
            || g.player_city_ids(pid)
                .into_iter()
                .any(|other| other != cid && g.cities[&other].queue.contains(&amphitheater))
        {
            return false;
        }
        let Some(turns) = g.host_production_turns(cid, &amphitheater) else {
            return false;
        };
        if !(turns > 0.0
            && turns <= g.standard_duration(14) as f64
            && turns + 2.0 <= settler_turns
            && turns.ceil() < g.max_turns.saturating_sub(g.turn) as f64)
        {
            return false;
        }
        if city.queue.first() == Some(&amphitheater) {
            return true;
        }
        let name = city.name.clone();
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: amphitheater,
            },
        )
        .is_err()
        {
            return false;
        }
        // Produce already withdrew any model-bank copy of the receipt.
        // Restore only the difference, and keep unassigned overflow intact.
        g.cities
            .get_mut(&cid)
            .expect("produced in this city")
            .production += saved - model_saved;
        think!(self.journal(), Cities, Decision,
            "{name} resumes its first Amphitheater";
            "culture-seat-theater-first: {turns:.1} turns left on paid Writing slots; the {settler_turns:.1}-turn repeat Settler can wait");
        true
    }

    /// Complete existing theaters without diverting slow, insolvent or
    /// locally threatened cities from their ordinary recovery work.
    fn culture_followup_amphitheater_turns(
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
    ) -> Option<f64> {
        let city = g.cities.get(&cid)?;
        if city.owner != pid
            || plan.threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
            || (g.players[pid].gold_per_turn < 0.0
                && g.players[pid].gold < 100.0 + 25.0 * g.player_city_ids(pid).len() as f64)
        {
            return None;
        }
        let visible = g.player_vision_frame(pid);
        if g.units.values().any(|unit| {
            unit.owner != pid
                && g.is_at_war(pid, unit.owner)
                && g.sees(&visible, unit.pos)
                && g.unit_visible_to(unit.id, pid)
                && g.rules.units[&unit.kind].class == "military"
                && g.wdist(city.pos, unit.pos) <= 6
        }) {
            return None;
        }
        let item = Item::Building {
            building: crate::name!("amphitheater"),
        };
        let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
            (g.item_cost_for_city(pid, cid, &item) - g.item_invested_production(cid, &item))
                .max(0.0)
                / g.city_yields(cid).production.max(0.5)
        });
        let cap = g.standard_duration(20) as f64;
        (turns.is_finite()
            && turns <= cap
            && g.max_turns.saturating_sub(g.turn) as f64 > turns + cap * 2.0)
            .then_some(turns)
    }

    fn claim_first_culture_building(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        at_major_war: bool,
        building: Name,
    ) {
        let first = self.culture_needs_first_building(g, pid, building);
        if !first && building != "amphitheater" {
            return;
        }
        let item = Item::Building { building };
        // Reserve only one empire-opening building. Once Writing slots exist,
        // another city's construction must not serialize the whole empire's
        // Writer points and Culture income. Each followup still passes its own
        // bounded build-time, solvency, survival and queue-commitment checks.
        if first
            && g.cities
                .values()
                .any(|city| city.owner == pid && city.queue.contains(&item))
        {
            return;
        }
        let waiting_for_art_slots = g.players[pid]
            .live_great_person_activation_needs
            .iter()
            .any(|need| {
                BasicAi::live_great_person_work(need).is_some_and(|work| {
                    BasicAi::live_great_person_work_chain(work).contains(&"art_museum")
                        && BasicAi::live_great_person_work_stage_needed(g, pid, work, "art_museum")
                })
            });
        let choice = g
            .player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| {
                let city = &g.cities[&cid];
                if city.queue.contains(&item)
                    || plan.threatened_city == Some(cid)
                    || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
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
                    // The Campus claim already selected this short University.
                    // Another city can open the first art slots, or this city
                    // can do so after its University. A physical person's
                    // missing activation chain retains its immediate priority.
                    let university_held = building == "art_museum"
                        && !waiting_for_art_slots
                        && matches!(head, Item::Building { building }
                            if g.building_is_family(*building, crate::name!("university")))
                        && self.campus_building_claim_holds(g, pid, cid, plan, head);
                    // Planning Culture seats never clobber an already-queued
                    // Archaeological Museum or Broadcast Center when claiming
                    // the empire's first Art Museum; another Theater city can
                    // open the first Art slots instead.
                    let theater_building_held = self.plays_planning_rules()
                        && matches!(head, Item::Building { building: head_bldg }
                            if g.building_is_family(*head_bldg, crate::name!("archaeological_museum"))
                                || g.building_is_family(*head_bldg, crate::name!("art_museum"))
                                || g.building_is_family(*head_bldg, crate::name!("broadcast_center")));
                    if self.early_settler_floor_holds(g, pid, cid, plan)
                        || self.bound_granary_holds(g, pid, cid, plan, head)
                        || self.deterrent_holds_against_culture(g, pid, head)
                        || self.idle_route_trader_holds(g, pid, cid, plan, head)
                        || self.backlog_builder_holds(g, pid, cid, plan, head)
                        || self.capped_aqueduct_holds(g, pid, cid, plan, head)
                        || university_held
                        || theater_building_held
                        || (self.plays_planning_rules()
                            && (self.near_done_head_holds(g, pid, cid, plan, head)
                                || self.stuck_trade_slot_market_holds(g, pid, cid, plan, head)
                                || self.science_road_build_holds(g, pid, cid, plan, head)
                                || self.capital_door_defender_holds(g, pid, cid, head)
                                || self.post_peace_defender_holds(g, pid, head)))
                        || !Self::culture_theater_may_defer(g, pid, cid, head, at_major_war)
                    {
                        return None;
                    }
                }
                let turns = if first {
                    g.host_production_turns(cid, &item).unwrap_or_else(|| {
                        (g.item_cost_for_city(pid, cid, &item)
                            - g.item_invested_production(cid, &item))
                        .max(0.0)
                            / g.city_yields(cid).production.max(0.5)
                    })
                } else {
                    Self::culture_followup_amphitheater_turns(g, pid, cid, plan)?
                };
                Some((turns, cid))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        if let Some((turns, cid)) = choice {
            if g.apply(pid, &Action::Produce { city: cid, item }).is_ok() {
                think!(self.journal(), Cities, Decision,
                    "{} claims {} for the Culture victory", g.cities[&cid].name, building;
                    "culture-seat-theater-first: compatible work slots in {turns:.1} turns (first: {first})");
            }
        }
    }
}

#[cfg(test)]
mod tests;
