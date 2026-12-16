//! `hint-runs-the-claims`: the live production hint asks the same claim chain
//! the main production path asks.
//!
//! **Why (live Lv 8 Deity Korea, 2026-11-05).** When a live city's item
//! finishes, the bridge answers Civilization VI's production prompt with a
//! deferred `produce_next` hint (`civvis_orders`, `emit_deferred_production_hints`).
//! The hint comes from [`AdvancedAi::preview_live_production`], which clears
//! that city's queue on a throwaway board and runs only `advanced_production`.
//! The idle-queue claims in `take_turn_inner` never see that queue. Those are
//! the early Settler floor, the holdable-land Settler, granaries, the
//! deterrent, the Trader, the backlog Builder, the Aqueduct, the
//! Neighborhood, the Industrial Zone and Factory, the Campus claims, and the
//! culture and diplomacy claims. When the host consumes a hint it holds the
//! hinted item at the next frame, so an idle-queue claim finds no idle queue.
//!
//! The bridge's counters (`civvis_notes.jsonl`, `production_next_*`) size it:
//! a live game issues 250-500 hints and consumes 50-75 of them, against
//! 170-280 direct `produce` orders, so consumed hints decide about a quarter
//! of live production choices. The native board has no hint.
//!
//! An earlier version of this note said two thirds, comparing hints issued
//! with direct orders, and blamed this gap for the Korea-seat sim holding
//! 7.5 cities at t100 against 5 live. That was wrong: only about 15% of issued
//! hints are used, and this gene cannot explain most of that gap. It is a
//! fidelity fix for the quarter of choices a hint does make.
//!
//! **What it does.** [`AdvancedAi::run_idle_queue_claims`] is the claim chain,
//! moved verbatim out of `take_turn_inner`, which still calls it in the same
//! place: off, nothing changes. With the gene on and the opening book done,
//! the preview runs it on its throwaway board before `advanced_production`.
//! The finishing city's hint is then what the main path would have chosen
//! for an empty queue. After the governor it also runs the defensive writers
//! that follow the governors on the main path
//! ([`AdvancedAi::run_hint_defence_writers`]: the capital's and the frontier's
//! Walls, the surprise-war wave, the threatened city's defender), so a claim
//! never takes a hint the main path would give to Walls. The preview is a clone
//! of the agent, so its journal is silent (`Journal::clone`) and none of its
//! claims reach the live `why.log`.

use super::*;

/// Turns after a hit on a city during which its hint keeps the governor's
/// own choice. Matches the production scorer's four-turn `threatened` window.
pub(crate) const HINT_ATTACK_MEMORY: u32 = 4;

impl AdvancedAi {
    /// The idle-queue claims, in the order `take_turn_inner` has always run
    /// them. Each is an exact no-op while its own gene is off. Returns
    /// `threatened-war-holds-the-claims`' hold, which the later claims in
    /// `take_turn_inner` also read.
    pub(super) fn run_idle_queue_claims(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        self.run_idle_queue_claims_with_repairs(g, pid, plan).0
    }

    /// The turn keeps the affordable repairs until both governors have
    /// filled the queues. A next-production preview has no final head yet.
    pub(super) fn run_idle_queue_claims_with_repairs(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> (bool, Vec<(u32, Item)>) {
        // `forward-airfield-project`: a project already in flight takes
        // its producer's idle queue for the next stage before the routine
        // claims below refill it. Exact no-op while the gene is off or no
        // project is in flight. See `claim_forward_airfield_stage_in_flight`.
        // `threatened-war-holds-the-claims`: while a war with a major
        // threatens a home city, the economy's idle-queue claims below
        // stand aside so those queues reach the war target. Exact no-op
        // while the gene is off. See
        // `advanced/threatened_war_holds_the_claims.rs`.
        let war_holds = self.threatened_war_holds_the_claims_holds(g, pid, plan);
        // `rear-cities-grow-through-the-war-hold`: under that hold, the growth
        // claims below (Granary, Trader, parallel Library, backlog Builder,
        // Aqueduct, Neighbourhood, Campus building, free-slot Campus) still run, but only for
        // the cities away from the front. Each claim's city loop skips the
        // rest (`claim_open_behind_the_front`). Exact no-op while the gene is
        // off. See `advanced/rear_cities_grow_through_the_war_hold.rs`.
        let rear_grows = self.open_rear_cities_under_the_war_hold(g, pid, plan, war_holds);
        // `outgrown-army-holds-the-claims`: a near neighbour at peace
        // outgrowing our army holds the same claims, every city (there is no
        // front to stand behind). Exact no-op while the gene is off. See
        // `advanced/outgrown_army_holds_the_claims.rs`.
        let outgrown = !war_holds && self.outgrown_army_holds_the_claims_holds(g, pid);
        let war_holds = war_holds || outgrown;
        let growth_claims = !war_holds || rear_grows;
        // `bombed-city-raises-its-anti-air`: a city a hostile bomber reaches,
        // or the original capital at war with a major, starts one ground
        // anti-air unit, ahead of every economy claim and under the war hold
        // too (it is the war's defence). Exact no-op while the gene is off.
        // See `advanced/bombed_city_raises_its_anti_air.rs`.
        self.claim_bombed_city_anti_air(g, pid, plan);
        self.claim_forward_airfield_stage_in_flight(g, pid, plan);
        // `early-settler-floor`: a Settler for the opening's band floor
        // goes first, ahead of the Prophet race and the routine claims
        // below. Exact no-op while the gene is off. See
        // `advanced/early_settler_floor.rs`.
        // `score-seat-expands-hard`: the Ancestral Hall first, once the Plaza
        // stands. Exact no-op while the gene is off. See
        // `advanced/score_expands_hard.rs`.
        self.claim_score_expansion_hall(g, pid, plan);
        // `score-seat-builds-the-bath`: the seat's unique Aqueduct in every
        // city that can hold one. Exact no-op while the gene is off. See
        // `advanced/score_builds_the_bath.rs`.
        self.claim_score_bath(g, pid, plan);
        self.claim_early_settler_floor(g, pid, plan);
        // `banked-settler-resumes`: an idle queue with Settler work banked
        // takes the Settler back before the growth claims below. Exact no-op
        // with the gene off. See `advanced/banked_settler_resumes.rs`.
        if growth_claims {
            self.claim_banked_settler(g, pid, plan);
        }
        // `edge-unit-takes-the-soft-city`: the capital and the two cities
        // nearest the soft city train the edge force (and a breaker for
        // walls) while its window is open, ahead of a deferrable item. Exact
        // no-op while the gene is off. See
        // `advanced/edge_unit_takes_the_soft_city.rs`.
        self.claim_edge_unit_queue(g, pid);
        // `holdable-land-keeps-settling`: past the opening floor, a
        // Settler for a holdable seat, ahead of the routine claims below.
        // Exact no-op while the gene is off. See
        // `advanced/holdable_land_keeps_settling.rs`.
        self.claim_holdable_land_settler(g, pid, plan);
        // `first-capital-before-the-walls`: the utility governor's army
        // reservation must also reach idle queues consumed by these claims
        // and by live hints. The helper preserves the first expansion and
        // existing builds. Keep the Monument from retaking a reserved body
        // on the next poll, when its queue is no longer idle.
        let first_capital_reserves = self.first_capital_active()
            && self.conquest_reservation_open(g)
            && g.player_city_ids(pid).len() >= self.conquest_first_settler_cities();
        if first_capital_reserves {
            self.conquest_opening_production(g, pid, plan);
        }
        let first_capital_training = first_capital_reserves
            && Self::conquest_capital(g, pid).is_some_and(|cid| {
                g.cities[&cid]
                    .queue
                    .first()
                    .is_some_and(|item| self.first_capital_training_holds(g, pid, cid, item))
            });
        // `the-worked-backlog-gets-its-builder-first`: while the worked
        // backlog runs two or more tiles ahead of the Builder charges, the
        // backlog Builder's claim is asked here too, ahead of the Monument,
        // Granary, breaker, deterrent and Trader claims. Exact no-op while
        // the gene is off. See
        // `advanced/the_worked_backlog_gets_its_builder_first.rs`.
        if !war_holds {
            self.claim_worked_backlog_builder_first(g, pid, plan);
        }
        // `capital-monument-after-the-second-city`: the capital's Monument,
        // once the second city stands, after the floor's Settler and ahead
        // of the routine claims. Exact no-op while the gene is off. See
        // `advanced/capital_monument.rs`.
        if !war_holds && !first_capital_training {
            self.claim_capital_monument(g, pid, plan);
        }
        // `monument-first`: every other city with no Monument takes its idle
        // queue for one, after the floor's Settler and the backlog's first
        // Builder and ahead of the routine claims below, which leave it at
        // the head (`opening_monument_holds`). It stands aside under the
        // war's and the outgrown army's holds, as the capital's claim does.
        // Exact no-op while the gene is off. See `advanced/monument_first.rs`.
        if !war_holds {
            self.claim_opening_monuments(g, pid, plan);
        }
        // `granary-claims-the-bound-queue`: a housing-bound city's Granary
        // ahead of the deterrent and the routine claims below; a due
        // Settler and the faith defence above keep their order. See
        // `advanced/granary_claims_the_bound_queue.rs`.
        if growth_claims {
            self.claim_bound_granaries(g, pid, plan);
        }
        // `domination-target-gets-its-breaker`: the Domination target's
        // Ram, Tower or gun, after the Settler, Monument and Granary and
        // ahead of the deterrent, which otherwise takes every idle queue a
        // breaker could have. Exact no-op while the gene is off. See
        // `advanced/domination_target_gets_its_breaker.rs`.
        let _ = self.claim_domination_breaker(g, pid, plan);
        // `near-rival-deterrence`: a land unit while a neighbour at peace
        // out-guns us, after the floor's Settler and ahead of the Prophet
        // race and the routine claims. Exact no-op while the gene is off.
        // See `advanced/near_rival_deterrence.rs`.
        self.claim_deterrence_unit(g, pid, plan);
        // `trader-fills-the-idle-route`: an empty trade route slot's
        // Trader, after the floor's Settler, the Granary and the deterrent
        // and ahead of the Prophet race and the routine claims. Exact
        // no-op while the gene is off. See
        // `advanced/trader_fills_the_idle_route.rs`.
        if growth_claims {
            self.claim_trader_for_idle_route(g, pid, plan);
        }
        // Remember idle opportunities before routine claims fill them.
        let commerce = if !war_holds {
            self.culture_commerce_candidate(g, pid, plan)
        } else {
            None
        };
        // `backlog-builder-takes-the-queue`: the worked backlog's Builder,
        // after the Trader and ahead of the Prophet race and the routine
        // claims. Exact no-op while the gene is off. See
        // `advanced/backlog_builder_takes_the_queue.rs`.
        let early_library = if growth_claims {
            self.claim_parallel_library_backlog(g, pid, plan)
        } else {
            None
        };
        if growth_claims {
            self.claim_backlog_builder(g, pid, plan);
        }
        // `aqueduct-claims-the-capped-queue`: the most capped city's legal
        // Aqueduct, after the backlog Builder and ahead of the Prophet race
        // and the routine claims. Exact no-op while the gene is off. See
        // `advanced/aqueduct_claims_the_capped_queue.rs`.
        if growth_claims {
            self.claim_capped_aqueduct(g, pid, plan);
        }
        // `neighborhood-houses-the-capped-city`: after the Aqueduct, the
        // most capped city's Neighborhood. Exact no-op while the gene is
        // off. See `advanced/neighborhood_houses_the_capped_city.rs`.
        if growth_claims {
            self.claim_capped_neighborhood(g, pid, plan);
        }
        // The Royal Society supports a real launch from a second city. Its
        // idle Plaza goes before geographic development and Campus catch-up.
        self.claim_native_royal_society(g, pid, plan);
        // `royal-society-feeds-the-launch`: claims the Plaza->Royal Society
        // chain and nearby launch Builders on all rungs. Exact no-op when off.
        self.claim_royal_society_launch(g, pid, plan);
        // `diplo-seat-statue-harbor-2`: the Statue of Liberty's Harbor goes
        // ahead of the district claims below (the Industrial Zone, the
        // free-slot Campus, the Commercial Hub and the Culture and Score
        // slot claims), each of which can take the city's last free slot.
        // A queued district holds its slot, so once the Harbor is queued
        // they pass the city by. Live Deity 050856Z (Mapuche, Science):
        // Wente Mapu's University finished at t115 with one free slot and
        // a 10-turn Harbor on offer; the live hint was an Industrial Zone
        // and the slot went to a Commercial Hub at t117. The Harbor came at
        // t165 in another city, and the Statue never did. `None` (and the
        // claim at its old place below) with the gene off.
        let statue_claims_early = self
            .diplo_seat_statue_harbor_2
            .then(|| self.statue_claims_run(g, war_holds, outgrown));
        if statue_claims_early == Some(true) {
            self.claim_statue_harbor(g, pid, plan);
        } else if statue_claims_early == Some(false) {
            // `statue-harbor-claim-behind-the-front`: under the threatened
            // war's hold, the rear cities. Exact no-op with the gene off.
            self.claim_statue_harbor_behind_the_front(g, pid, plan, war_holds && !outgrown);
        }
        // `rear-cities-industrialize-through-the-war`: under the war's hold
        // (not the outgrown army's, which has no front) the two industry
        // claims below still run, for the rear cities only. Exact no-op
        // while the gene is off. See
        // `advanced/rear_cities_industrialize_through_the_war.rs`.
        let rear_industry =
            war_holds && !outgrown && self.open_rear_industry_under_the_war_hold(g, pid, plan);
        // `industrial-zone-claims-the-producer-queue`: the producer step's
        // Industrial Zone or Workshop, after the Aqueduct and ahead of the
        // Prophet race and the routine claims. Exact no-op while the gene
        // is off. See `advanced/industrial_zone_claims_the_producer_queue.rs`.
        if !war_holds || rear_industry {
            self.claim_producer_zone(g, pid, plan);
        }
        // `industrial-zone-claims-the-factory`: the Factory that reaches
        // the most new cities, or the plant that powers the most Factories,
        // after the Industrial Zone and ahead of the Campus building claim.
        // Exact no-op while the gene is off. See
        // `advanced/industrial_zone_claims_the_factory.rs`.
        if !war_holds || rear_industry {
            self.claim_factory(g, pid, plan);
        }
        self.close_rear_industry_under_the_war_hold();
        // `campus-building-claims-the-queue`: a standing Campus's next
        // building, after the Industrial Zone and ahead of the Prophet race
        // and the routine claims. Exact no-op while the gene is off. See
        // `advanced/campus_building_claims_the_queue.rs`.
        let library_still_held = early_library.as_ref().is_some_and(|(cid, item)| {
            g.cities
                .get(cid)
                .is_some_and(|city| city.queue.first() == Some(item))
        });
        if growth_claims && !library_still_held {
            self.claim_campus_building(g, pid, plan);
        }
        // `campus-claims-the-free-slot`: a free district slot's first
        // Campus, after the Campus building claim and ahead of the Prophet
        // race and the routine claims. Exact no-op while the gene is off.
        // See `advanced/campus_claims_the_free_slot.rs`. Under the war hold
        // it runs for the rear cities alone (`rear-cities-grow-through-the-war-hold`).
        if growth_claims {
            self.claim_free_slot_campus(g, pid, plan);
        } else if outgrown {
            // `outgrown-hold-lets-the-first-campus-through`: under the
            // outgrown army's hold alone, the empire's first Campus is still
            // claimed on a board of three or more majors at peace. Exact
            // no-op while the gene is off. See
            // `advanced/outgrown_hold_lets_the_first_campus_through.rs`.
            self.claim_first_campus_through_the_hold(g, pid, plan);
        }
        // `trade-district-follows-the-campus`: on a Science or Diplomatic
        // seat at peace, a standing Commercial Hub's or Harbor's Market or
        // Lighthouse, and one Hub or Harbor a turn in a city with a Campus
        // and its Library, after the Campus claims (whose heads it leaves
        // alone). Exact no-op while the gene is off. See
        // `advanced/trade_district_follows_the_campus.rs`.
        if !war_holds {
            self.claim_trade_district(g, pid, plan);
        }
        // `score-seat-fills-its-district-slots`: a Score seat's free slot
        // takes the cheapest district it can place, after the Campus claims
        // (whose heads it leaves alone). Exact no-op while the gene is off.
        // See `advanced/score_fills_its_slots.rs`.
        if growth_claims {
            self.claim_score_slots(g, pid, plan);
        }
        // `domination-seat-raises-its-culture`: a Domination seat's Monuments,
        // after the Campus claims (whose heads they leave alone) and ahead of
        // the Prophet race and the routine claims. Under the war's hold, the
        // rear cities alone. Exact no-op while the gene is off. See
        // `advanced/domination_culture.rs`.
        if growth_claims {
            self.claim_domination_monuments(g, pid, plan);
        }
        // `culture-seat-theater-first`: a Culture seat's first Theater
        // Squares, after the Campus claims (which yield those cities) and
        // ahead of the Prophet race and the routine claims. Under the war's
        // hold, the rear cities alone (`rear-cities-grow-through-the-war-hold`).
        // Exact no-op while the gene is off. See `advanced/culture_theater_first.rs`.
        if growth_claims {
            self.claim_culture_theaters(g, pid, plan);
        }
        // `culture-road-takes-the-unique-first`: Builders for the seat's own
        // Culture improvement shortly before its civic lands. Exact no-op
        // while the gene is off. See `advanced/culture_unique_first.rs`.
        if !war_holds {
            self.claim_unique_source_builders(g, pid, plan);
        }
        // `culture-seat-monuments`: a Culture seat's Monuments, after the
        // Theater claim (whose heads they leave alone). Exact no-op while
        // the gene is off. Version two holds a Monument only in a city that
        // is itself threatened, so the war's hold does not reach it; so does
        // `science-seat-monuments` on a Science seat. See
        // `advanced/culture_monuments.rs`.
        if !war_holds || self.culture_monuments_hold_locally(g) {
            self.claim_culture_monuments(g, pid, plan);
        }
        // `culture-road-builds-its-triggers`: the last Market a near road
        // civic's Inspiration counts, after the Culture claims. Exact no-op
        // while the gene is off. See `advanced/culture_road_triggers.rs`.
        if !war_holds {
            self.claim_culture_road_triggers(g, pid, plan);
        }
        // `science-road-builds-its-eurekas`: the last building or unit a near
        // road technology's Eureka counts, on a Science seat. Exact no-op
        // while the gene is off. See `advanced/science_road_builds.rs`.
        if !war_holds {
            self.claim_science_road_builds(g, pid, plan);
        }
        // `science-seat-builds-the-culture-engine`: once the opening Campus
        // core stands, safe Campus-complete Science cities claim up to two
        // Theater Squares and Amphitheaters ahead of routine filler work. Exact
        // no-op while the gene is off. See `advanced/science_culture_engine.rs`.
        self.claim_science_culture_engine(g, pid, plan);
        // `culture-digs-every-site`: the Museum city's Archaeologist, after
        // the Culture claims, and while the war holds the economy's claims
        // too (a threatened city and a military head at war keep their
        // queue). Exact no-op while the gene is off. See
        // `advanced/culture_digs_every_site.rs`.
        self.claim_dig_archaeologist(g, pid, plan);
        // `great-works-never-wait`: a waiting Artist's or Musician's slot
        // building, likewise while the war holds the economy's claims.
        // Exact no-op while the gene is off. See
        // `advanced/great_works_never_wait.rs`.
        self.claim_great_work_slot_building(g, pid, plan);
        // `culture-seat-fills-its-district-slots`: a Culture seat's Theater
        // city takes a Campus, a Commercial Hub or a Harbor for its free slot,
        // after the Culture claims, so it takes only a queue none of them
        // wanted (ahead of them, 60 paired sims lost 14 Culture at t150).
        // Exact no-op while the gene is off. See
        // `advanced/culture_fills_its_slots.rs`.
        if growth_claims {
            self.claim_culture_slots(g, pid, plan);
        }
        // `statue-claim-outlasts-the-army-hold`: under the outgrown-army
        // hold the two Statue claims below still run. Exactly `!war_holds`
        // while the gene is off. See
        // `advanced/statue_claim_outlasts_the_army_hold.rs`.
        let statue_claims =
            statue_claims_early.unwrap_or_else(|| self.statue_claims_run(g, war_holds, outgrown));
        // `diplo-seat-statue-harbor`: the Statue of Liberty's Harbor on a
        // Diplomacy seat. Exact no-op while the gene is off. See
        // `advanced/diplo_statue_harbor.rs`.
        if statue_claims {
            self.claim_statue_harbor(g, pid, plan);
        } else {
            // `statue-harbor-claim-behind-the-front`: see above.
            self.claim_statue_harbor_behind_the_front(g, pid, plan, war_holds && !outgrown);
        }
        // `diplo-seat-wonder-claim`: one Diplomatic-point wonder in the
        // strongest city of a Diplomatic seat, after the Culture claims
        // and ahead of the Prophet race and the routine claims. Exact
        // no-op while the gene is off. See `advanced/diplo_wonder_claim.rs`.
        // Under an actual war hold the wonder claim admits only a Statue
        // that wins on the points in hand, and only behind the front.
        if statue_claims || rear_grows {
            self.claim_diplo_wonder(g, pid, plan);
        }
        // `diplo-seat-claims-the-competition`: one scored competition's
        // project in the city that finishes it soonest, after the
        // Diplomatic-point wonder. Exact no-op while the gene is off. See
        // `advanced/diplo_competition_claim.rs`.
        if !war_holds {
            self.claim_diplo_competition(g, pid, plan);
        }
        // `duel-peace-takes-the-bargain-wonders`: a Domination seat in a
        // two-player game at peace starts the wonder one of its strongest
        // cities finishes within twelve turns, after the Diplomatic claims.
        // Exact no-op while the gene is off. See
        // `advanced/duel_peace_takes_the_bargain_wonders.rs`.
        if !war_holds {
            self.claim_duel_bargain_wonder(g, pid, plan);
        }
        // `prophet-builds-its-site`: the Holy Site a Prophet founds on
        // goes first. Exact no-op while the gene is off.
        self.reserve_prophet_site(g, pid, plan);
        // `prophet-race-earns-its-points`: the race's Holy Site city
        // starts its Shrine. Exact no-op while the gene is off.
        self.reserve_race_shrine(g, pid, plan);
        if let Some((city, item)) = commerce {
            self.claim_culture_commerce(g, pid, plan, city, item);
        }
        // `pillaged-districts-repair-first`: a pillaged district's repair,
        // after every claim above so none of them takes the queue back.
        // Exact no-op while the gene is off. See
        // `advanced/pillaged_repairs_first.rs`.
        if !war_holds {
            self.claim_pillaged_repairs(g, pid);
        }
        // `endgame-army-takes-the-queue`: once a Domination seat's clock is
        // short, idle queues and the fresh long-payback builds the claims
        // above started train the army as far as the income carries its
        // upkeep. Last in the chain, so a claim that defers a soldier at
        // peace (`capped_aqueduct_may_defer`) cannot take its queue back.
        // Exact no-op while the gene is off. See
        // `advanced/endgame_army_takes_the_queue.rs`.
        self.claim_endgame_army_queues(g, pid, plan);
        let repairs = self.idle_rear_repairs(g, pid);
        self.close_rear_cities_under_the_war_hold();
        (war_holds, repairs)
    }

    /// Keep the capital's assault body or breaker through the peacetime
    /// Monument and Granary claims while its first-capital window is open.
    /// The queued body can fill the final shortfall itself; asking whether
    /// another body is missing would let the last one be displaced again.
    pub(super) fn first_capital_training_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
    ) -> bool {
        // `edge-unit-takes-the-soft-city`: the edge force's unit (or its
        // breaker) in one of its training cities holds that queue too while
        // the window is open. `false` with the gene off. See
        // `advanced/edge_unit_takes_the_soft_city.rs`.
        if self.edge_unit_training_holds(g, pid, cid, item) {
            return true;
        }
        if !self.first_capital_active()
            || !self.conquest_reservation_open(g)
            || g.player_city_ids(pid).len() < self.conquest_first_settler_cities()
            || Self::conquest_capital(g, pid) != Some(cid)
        {
            return false;
        }
        let Item::Unit { unit } = item else {
            return false;
        };
        let spec = &g.rules.units[unit];
        Self::conquest_ranged_body(spec)
            || Self::conquest_melee_body(spec)
            || matches!(unit.as_str(), "battering_ram" | "siege_tower")
    }

    /// The defensive writers that `take_turn_inner` runs after the governors,
    /// in its order, restricted to those that need no turn-start state: the
    /// capital's and the frontier's Walls before a surprise war, the surprise
    /// war's defensive wave, and the threatened city's defender. Under
    /// `hint-runs-the-claims` the preview runs them after `advanced_production`,
    /// so a claim never takes a hint the main path would have given to Walls.
    /// Live replay (civvis-20261105T133505Z t80/t90) and -78's 188-board census
    /// showed the claims alone displacing Walls on hint turns.
    pub(super) fn run_hint_defence_writers(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        self.claim_capital_walls_before_the_surprise(g, pid);
        // `watched-capital-trains-its-defender`: no-op with the gene off.
        self.claim_watched_capital_defender(g, pid);
        // `capital-archers-before-the-surprise`: no-op with the gene off.
        self.claim_capital_archers_before_the_surprise(g, pid);
        self.claim_frontier_walls_before_the_surprise(g, pid);
        // `border-cities-wall-against-the-stronger`: no-op with the gene off.
        self.claim_border_cities_wall_against_the_stronger(g, pid);
        // `walls-for-the-war-front`: no-op with the gene off.
        self.claim_walls_for_the_war_front(g, pid);
        // `war-front-walls-climb-the-tiers`: no-op with the gene off.
        self.claim_war_front_next_wall(g, pid);
        // `border-cities-wall-against-the-stronger-2`: no-op with the version
        // off.
        self.claim_border_walls_climb(g, pid);
        // `raided-city-builds-its-walls`: no-op with the gene off.
        self.claim_raided_city_walls(g, pid);
        self.mobilize_surprise_defense_production(g, pid);
        self.redirect_unsafe_city_queue_for_defense(g, pid, plan.threatened_city);
        // `threatened-capital-trains-its-shooters`: no-op with the gene off.
        self.claim_threatened_capital_shooters(g, pid);
    }

    /// Whether the city a hint is for stands in the war's reach: hit within
    /// [`HINT_ATTACK_MEMORY`] turns, or under visible or remembered pressure
    /// from a hostile military unit inside the threat radius (six tiles,
    /// barbarians included). Such a city keeps the governor's own choice, and
    /// neither the claims nor the extra writers run for its hint.
    ///
    /// -78's census of 523 live boards (every third turn t60-150, 28 Deity
    /// Korea games, ± the gene with #4565 in) found 10 of the 12 lost Walls
    /// hints in cities with a hostile within six tiles.
    pub(super) fn hint_city_in_reach_of_war(&self, g: &Game, pid: usize, cid: u32) -> bool {
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= HINT_ATTACK_MEMORY
        {
            return true;
        }
        let visible = g.player_vision_frame(pid);
        self.city_pressure_with_belief(g, pid, cid, &visible) > 0.0
    }
}

#[cfg(test)]
mod tests;
