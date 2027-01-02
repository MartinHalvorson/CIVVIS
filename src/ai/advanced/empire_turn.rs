//! A major's whole turn, phase by phase.
//!
//! [`AdvancedAi::take_turn_inner`] is the order of the phases, and each phase is the order of
//! its own steps. The order is the behaviour: of two steps that write one queue or spend one
//! treasury, the earlier has the first claim on the coins and the later has the last word on
//! the queue. The functions stand in the order of the turn, so "above" and "below" hold
//! across them. A new step goes in the phase it belongs to, beside the steps it must come
//! before or after. `python3 tools/codemap.py --turn` prints them all.

use super::*;

/// The victory this seat is after, as this turn reads it.
#[derive(Clone, Copy)]
struct Lane {
    target: Option<VictoryTarget>,
    specialized: bool,
    /// See `lane_delegates_production_2`: an assigned lane's cities may take
    /// the unassigned seat's dispatch.
    delegating: bool,
}

/// Whether this turn's one defensive purchase was made. It owns the treasury: the peaceful
/// purchases wait for the next turn.
#[derive(Clone, Copy, PartialEq)]
enum DefensePurchase {
    None,
    /// For a city that can fall next turn.
    Emergency,
    /// Against a surprise declaration, or a neighbour that may make one.
    Surprise,
}

/// The host reviews this turn has to answer when it closes.
struct HostReviews {
    builder: Option<builder_policy::BuilderReview>,
    upkeep: Option<host_government_deck::UpkeepReview>,
    campus: Option<campus_policy::CampusReview>,
    opening_finishes: outgunned_seat_opens_armed::OpeningFinishes,
}

/// The queues the war holds, read before diplomacy can end it.
struct WarQueues {
    confirmed_defense: Option<(u32, Item)>,
    frontier_wall: Option<(u32, Item)>,
    wall_breakers: Vec<(u32, Item)>,
}

/// What stood in the queues before any production writer, for the claims that give it back.
struct QueuesBefore {
    capital_workshop: Option<native_capital_workshop_commitment::NativeCapitalWorkshop>,
    near_done_heads: BTreeMap<u32, Item>,
    first_campus_queues: native_duel_first_campus::NativeDuelFirstCampusQueues,
    banked_library: Option<capital_campus_claim::NativeBankedLibrary>,
    banked_builder: Option<backlog_builder_takes_the_queue::BankedFirstBacklogBuilder>,
    race_guard_heads: BTreeMap<u32, Item>,
    held_recovery_breach: Option<recovery_holds_the_muster::HeldProduction>,
    breach_defender: Option<(u32, Item)>,
    breach_capital_defender: Option<(u32, Item)>,
    held_faith_slots: Option<culture_theater_first::CultureSiteReservation>,
}

/// The opening builds that wait for the units to have moved.
struct Openings {
    first_keshig_queues: native_duel_first_keshig::NativeDuelFirstKeshigQueues,
    screened_first_campus: native_screened_first_campus::ScreenedCampusOpening,
}

impl AdvancedAi {
    pub(super) fn take_turn_inner(&mut self, g: &mut Game, pid: usize) {
        // An earlier planning pass may write a different local queue. Read
        // the paid native commitment before pricing a secondary wall.
        let observed_frontier_queues = self.take_frontier_wall_production(g, pid);
        let observed_continents_shooter = self.observed_native_continents_shooter(g, pid);
        self.read_the_rules_in_play(g, pid);
        let reviews = HostReviews {
            builder: self.native_builder_review.take(),
            upkeep: self.host_upkeep_review(g, pid),
            campus: self.host_campus_review(g, pid),
            opening_finishes: self.take_opening_finishes(g, pid),
        };
        self.forget_the_last_turn(g, pid);
        self.notice_what_happened(g, pid);
        self.choose_a_lane(g, pid);
        let lane = self.read_the_lane(g);
        self.weigh_the_race_for_a_prophet(g, pid, lane);
        self.hold_to_the_lane(g, pid, lane);
        if self.base.minor || self.base.barb {
            self.base.take_turn(g, pid);
            return;
        }
        // At a league table of ten zones and Aqueducts go where they pay each other. See
        // `advanced/production_first/zone_layout.rs`.
        self.lay_out_the_zones(g, pid);
        self.take_simultaneous_turn_initiative(g, pid);
        let prev_prod_builders = self.base.prod_tiles_call_the_builders;
        let prev_band_stage = self.base.band_plays_its_stage;
        let prev_band_bar = self.base.bands_draw_from_the_bar;
        let prev_band_l3 = self.base.band_plays_at_level_three;
        if self.large_no_barbarians_planning_game(g) {
            self.base.prod_tiles_call_the_builders = true;
            self.base.band_plays_its_stage = true;
            self.base.bands_draw_from_the_bar = true;
            self.base.band_plays_at_level_three = true;
        }
        // `duel-grows-first-then-guards`: no Walls in this turn's builds and
        // purchases; given back in `close_the_turn`.
        let early_walls = self.hold_the_early_walls(g, pid);
        self.read_the_board(g, pid, lane);
        self.keep_the_campaigns_current(g, pid);
        self.read_the_rivals(g, pid);
        let plan = &self.settle_on_a_plan(g, pid);
        self.prepare_for_the_plan(g, pid, plan, lane);

        let production_stands = std::mem::take(&mut self.production_stands);
        let spending_begins = g.log.len();
        self.advanced_research(g, pid, plan);
        if let Some(learned) = self.learns {
            if learned == Learned::Civic {
                self.govern(g, pid, plan);
                self.strategic_policies(g, pid, self.policy_lane(plan));
            }
            self.close_the_turn(g, pid, reviews, early_walls);
            return;
        }
        let defense = self.buy_the_defense(g, pid, plan);
        let (acropolis_site, serfdom_wave_bought) = self.buy_at_peace(g, pid, plan, defense);
        self.modernize_the_army(g, pid, plan);
        self.govern(g, pid, plan);
        self.spend_on_the_plan(g, pid, plan, defense);
        // The cards a completed Culture game seats
        // (`heritage_tourism`, `satellite_broadcasts`, `sports_media`) are
        // not on an expansion deck.
        self.strategic_policies(g, pid, self.policy_lane(plan));
        if !serfdom_wave_bought
            && defense == DefensePurchase::None
            && !self.base.civil_purchases_held
        {
            self.serfdom_wave_builder_purchase(g, pid, plan);
        }
        self.slot_raid_card_for_active_pillage(g, pid, plan);
        let war = self.hold_the_war_queues(g, pid, plan, &observed_frontier_queues);
        self.deal_with_the_world(g, pid, plan);

        // A frame planned again keeps the queues of the frame before it while
        // nothing they were chosen from has moved.
        let production_stands = production_stands
            && standing_production::production_has_nothing_new(g, pid, spending_begins);
        self.production_kept = production_stands;
        let openings = if production_stands {
            Openings {
                first_keshig_queues: self.native_duel_first_keshig_queues(g, pid, plan),
                screened_first_campus: self.observe_screened_first_campus(g, pid, plan),
            }
        } else {
            self.run_production(g, pid, plan, lane, war, observed_continents_shooter)
        };

        self.spend_what_is_left(g, pid, plan, lane, defense, acropolis_site);
        self.move_the_units(g, pid, plan);
        self.settle_the_last_heads(g, pid, plan, openings);
        self.close_the_turn(g, pid, reviews, early_walls);
        self.base.prod_tiles_call_the_builders = prev_prod_builders;
        self.base.band_plays_its_stage = prev_band_stage;
        self.base.bands_draw_from_the_bar = prev_band_bar;
        self.base.band_plays_at_level_three = prev_band_l3;
    }

    // ---- what the turn starts from

    fn read_the_rules_in_play(&mut self, g: &mut Game, pid: usize) {
        // See `last_civ_standing`: "last civ standing" leaves one lane.
        self.plays_for_the_last_civ(g, pid);
        self.reads_the_table(g, pid);
        // `culture-keeps-pingala-home`: both Loyalty passes read the runway.
        // See `advanced/culture_pingala_first.rs`.
        self.base.pingala_loyalty_runway =
            self.culture_pingala_stays_home(g).map(|(_, runway)| runway);
        // `districts-price-the-improvement`: what a District could bulldoze.
        self.snapshot_bulldoze_sites(g, pid);
        // `breach-support-reads-the-wall-tier`: see `Game::observed_wall_tier_rules`.
        let next_wall_tier = self.breach_support_reads_the_wall_tier;
        // `trade-quotes-pay-the-lump`: see `Game::lump_quote_viewer`.
        let next_lump_viewer = self.trade_quotes_pay_the_lump.then_some(pid);
        if g.observed_wall_tier_rules != next_wall_tier || g.lump_quote_viewer != next_lump_viewer {
            g.observed_wall_tier_rules = next_wall_tier;
            g.lump_quote_viewer = next_lump_viewer;
            // Neither setting is read by city-yield, citizen-plan, or
            // luxury-split derivations (they govern siege wall-tier combat and
            // trade lump-gold quotes), so `own_yields` and `rival_yields`
            // carried from `player_decision_view` remain exact without calling
            // `g.board_written()`.
        }
        // See `defeated_majors` (`defeated-majors-leave-the-board`): before
        // any living-majors reading of this turn.
        self.retire_defeated_majors(g, pid);
        self.turn_start_policies = g.players[pid].policies.clone();
    }

    fn forget_the_last_turn(&mut self, g: &mut Game, pid: usize) {
        self.serfdom_wave_policy_turn.set(None);
        // See `founder_faith` (`founder-spreads-only-its-faith`).
        self.record_turn_start_faith(g, pid);
        self.air_city_assault = None;
        self.base.gun_lethal_tiles.clear();
        self.base.unit_lethal_blows.clear();
        self.builder_support.clear();
        self.battlefront_frame = None;
        self.settlement_atlas.borrow_mut().expire();
        self.lane_progress_cache.0.borrow_mut().clear();
        // Before anything in this turn is priced. Every science term downstream
        // reads this one number, so the horizon cannot drift between the
        // production ordering, the citizen governor, and the search evaluator.
        self.refresh_research_weight(g);
        // `denial-spies-count-their-losses`: the base production fallback
        // reads this. See `advanced/denial_spies_count_their_losses.rs`.
        self.base.spy_training_paused = self.spy_losses_pause_training(g);
        // `parity-upgrades-before-it-buys-2`: the base defender purchases
        // read this. See `advanced/parity_upgrades_before_it_buys.rs`.
        self.base.obsolete_military_buys_barred = self.obsolete_military_buys_barred();
        // `plaza-serves-the-scientist` (and version 2, which carries it): the
        // Plaza's tier list reads this.
        self.base.plaza_serves_science =
            self.plaza_serves_science_on() || self.native_culture_plaza_economy(g, pid);
        self.refresh_campus_multiplier_constants(g);
    }

    fn notice_what_happened(&mut self, g: &mut Game, pid: usize) {
        self.resolve_vanished_settlers(g, pid);
        // `taken-settler-is-retaken`: which of our civilians a hostile took
        // since the last turn. Exact no-op with the gene off.
        self.observe_taken_civilians(g, pid);
        self.base.minor = g.players[pid].is_minor;
        self.base.barb = g.players[pid].is_barbarian;
        self.base.fog_honest_targets = self.battlefront_observation && !self.base.barb;
        // `fresh-war-holds-the-home`: a war declared on us since our last
        // turn, and the ground its soldiers hold. Exact no-op with the gene
        // off.
        self.observe_fresh_wars(g, pid);
        // 10-turn post-peace defense hold after peace with a stronger major.
        self.observe_post_peace_defense_hold(g, pid);
        // `production-first`: see `advanced/production_first.rs`. Exact no-op
        // with the gene off.
        self.production_first_citizens(g, pid);
        self.observe_prophet_offer(g, pid);
    }

    // ---- which victory

    fn choose_a_lane(&mut self, g: &mut Game, pid: usize) {
        // `diplomat-founds-for-the-mahabodhi`: a Diplomatic seat holds the
        // Religion target until the Mahabodhi Temple is settled. Before the
        // hand-over below, which gives a lost race to Science. See
        // `advanced/diplomat_founds_for_the_mahabodhi.rs`.
        self.diplomat_founds_first(g, pid);
        // `religion-lane-hands-over`: a Religion seat that lost the Prophet
        // race takes Science before the turn reads its target. See
        // `advanced/religion_lane_hands_over.rs`.
        self.hand_over_a_lost_religion_lane(g, pid);
        // `deity-culture-lane-takes-science`: at Deity, and at a large table
        // whose rivals hold a bonus, a Culture seat takes Science. See
        // `advanced/deity_culture_lane_takes_science.rs`.
        self.hand_over_the_deity_culture_lane(g, pid);
        // `dynamic-victory-clock-pivot`: review public finish clocks and
        // crowded-Science mid-game pivots across two 5-turn readings. Exact
        // no-op with the gene off. See
        // `advanced/dynamic_victory_clock_pivot.rs`.
        self.review_dynamic_victory_clock_pivot(g, pid);
        // `religion-seat-takes-the-faith-beliefs`: read by the founding in
        // `BasicAi`'s ancillary pass, after any hand-over above.
        self.base.founder_takes_the_faith_beliefs = self.founder_takes_the_faith_beliefs(g);
        // `religion-seat-charts-the-rivals`: read by the contact gap in
        // `BasicAi`'s exploration and the hull claims, after any hand-over.
        self.base.charts_rival_majorities = self.religion_seat_charts_the_rivals_active(g, pid);
        // `domination-charts-every-capital`: the same read for a lane charting
        // gene's own gap.
        self.base.lane_charting_gap = self.lane_charts_the_water(g, pid);
        // `lane-takes-the-weak-neighbour`: see
        // `advanced/lane_takes_the_weak_neighbour.rs`.
        self.take_the_weak_neighbour(g, pid);
        // RunUpTheScore's war for cities: see `advanced/runs_up_the_score.rs`.
        self.go_to_war_for_points(g);
        self.turn_to_a_victory(g, pid);
        // `stalled-conquest-takes-science`: see
        // `advanced/stalled_conquest_takes_science.rs`.
        self.hand_over_a_stalled_conquest(g, pid);
        // `production-first`: the opening's industry turns to a victory. See
        // `advanced/production_first.rs`.
        self.production_first_names_its_victory(g, pid);
        // `hopeless-duel-plays-for-score`: a duel whose offensive has read
        // hopeless past mid-game plays Score until the walls open. See
        // `advanced/hopeless_duel_plays_for_score.rs`.
        self.play_a_hopeless_duel_for_score(g, pid);
        // `last_civ_standing`: whatever those chose, conquest it stays.
        self.plays_for_the_last_civ(g, pid);
    }

    fn read_the_lane(&self, g: &Game) -> Lane {
        let target = self.active_victory_target(g);
        Lane {
            target,
            specialized: self.phase_specialization_active(g),
            delegating: self.lane_delegates_now(target),
        }
    }

    fn weigh_the_race_for_a_prophet(&mut self, g: &mut Game, pid: usize, lane: Lane) {
        // See `religion_race_is_closed`: the world's religions are all
        // founded and none of them is ours, so no prophet this empire ever
        // recruits can found one. Kongo is exempt -- Taxis pays it for
        // everyone else's religion, so its faith economy is unconditional.
        let religion_race_closed = self.religion_race_closed_for(g, pid);
        // `byzantium-plays-its-lane`: Taxis forces the race only with the
        // gene off. See `advanced/byzantium_plays_its_lane.rs`.
        self.base.pursue_religion = (self.taxis_kit(g, pid)
            || lane.target == Some(VictoryTarget::Religion)
            || lane.target.is_none())
            && !religion_race_closed;
        // The prize and the entry fee are two different gates. Clearing
        // `pursue_religion` alone discards the winnings while still paying for
        // the Holy Site that contests the race, so carry the flag down to the
        // reservation as well — but never against a seat whose own lane is
        // Religion, and never for Kongo, whose Taxis ability makes the faith
        // economy unconditional.
        // See `diplomatic_lane_refuses_fossil_power`: the baseline governor,
        // which fills a delegating lane's routine queues, refuses the plants
        // too.
        self.base.exclude_fossil_power =
            self.diplomatic_lane_refuses_fossil_power("coal_power_plant");
        self.base.skip_prophet_race = religion_race_closed
            && !self.taxis_kit(g, pid)
            && lane.target != Some(VictoryTarget::Religion);
        // `enter-the-prophet-race-2`: the entry fee AND the prize, together,
        // while a slot is still open for this seat — and the prize again once
        // it holds a religion. The closed case above still wins, because
        // `prophet_race_open_for` is false by then.
        // `found-against-a-rival-faith` keeps the prize once its race won a
        // religion. See `advanced/faith_veto.rs`.
        let prophet_race_enabled = self.prophet_race_enabled_for(g, lane.target)
            || (self.found_against_a_rival_faith && lane.target == Some(VictoryTarget::Domination));
        let prophet_race_open = self.prophet_race_enterable_for(g, pid, lane.target);
        self.base.enter_prophet_race = prophet_race_open;
        self.base.founds_no_religion = self.leaves_the_prophets(g, pid);
        // `prophet-race-takes-divine-spark`: see
        // `advanced/astrology_before_the_second_city.rs`.
        self.base.pantheon_for_the_prophet_race =
            self.prophet_race_takes_divine_spark && self.race_points_wanted(g, pid);
        self.base.pantheon_by_the_land = self.chooses_the_pantheon_by_the_land(g);
        if prophet_race_open || (prophet_race_enabled && g.players[pid].religion.is_some()) {
            self.base.pursue_religion = true;
        }
    }

    fn hold_to_the_lane(&mut self, g: &mut Game, pid: usize, lane: Lane) {
        // An explicit Science target is a production contract, not only a
        // research tie-break. The live genome may withhold the opt-in
        // `science-building-first` treatment, but a targeted seat must still
        // finish the Campus chain before spending its cities on unrelated
        // buildings. Keep the opt-in available for adaptive seats while
        // making the named Science lane self-consistent.
        self.base.science_building_first = self.science_building_first
            || (lane.specialized && lane.target == Some(VictoryTarget::Science));
        // One reading a turn: `Game::victory_races` walks every city of every
        // major, and `production_value` asks this question per item per city.
        self.lane_lost = self.assigned_lane_is_lost(g, pid);
    }

    // ---- the board, the rivals and the plan

    fn read_the_board(&mut self, g: &mut Game, pid: usize, lane: Lane) {
        // `city-strike-takes-the-gun`: the delegated city loop leaves the
        // strikes to `advanced_city_strikes`, which runs only under victory
        // planning. See `advanced/siege_at_the_walls_dies_first.rs`.
        self.base.city_strikes_left_to_the_planner =
            self.city_strike_takes_the_gun && self.victory_planning;
        // The fallback record for `turn_start_hostiles`: nothing of ours has
        // acted yet on a native turn. The live bridge records earlier, before
        // its finishing volley, and this call then does nothing.
        self.observe_turn_start_hostiles(g, pid);
        self.capture_battlefront_frame(g, pid);
        // Campaign and battlefront planning share this fog-safe history. A
        // refresh sees only the acting seat's current vision, so a hidden
        // heal, garrison move, or ownership change cannot rewrite a plan.
        // `advanced_v1` keeps its original opt-in pressure observation only.
        if self.battlefront_observation {
            self.belief.observe(g, pid);
        }
        // `science_victory_drive`: read the field and decide whether the
        // seat drives the space race this turn. Exact no-op while off. See
        // `advanced/science_victory_drive.rs`.
        self.maintain_science_drive(g, pid);
        // `growth_to_settle`: hand the citizen governor this turn's food
        // appetite. Exact no-op while off. See
        // `advanced/growth_to_settle.rs`.
        self.maintain_growth_to_settle(g, pid);
        let disposition_strategy = lane
            .target
            .map(VictoryTarget::strategy)
            .unwrap_or_else(|| self.victory_focus(g, pid).strategy);
        self.resolve_city_dispositions(g, pid, disposition_strategy);
    }

    fn keep_the_campaigns_current(&mut self, g: &mut Game, pid: usize) {
        self.observe_campaign(g, pid);
        self.observe_victory_conversion(g, pid);
        // `city-state-harvest`: name, keep or release the city-state city
        // the plan conquers next. Exact no-op while off. See
        // `advanced/city_state_harvest.rs`.
        self.maintain_city_state_harvest(g, pid);
        // `edge-unit-takes-the-soft-city`: open, keep or close the window,
        // muster and declare, and at war take, go on or ask for peace.
        // Exact no-op while off. See
        // `advanced/edge_unit_takes_the_soft_city.rs`.
        self.maintain_edge_unit_window(g, pid);
        // `city_campaign`: drop the cities the plan has taken, expire one
        // never launched, draw or refresh one at peace. See
        // `advanced/city_campaign.rs`.
        self.maintain_city_campaign(g, pid);
    }

    fn read_the_rivals(&mut self, g: &mut Game, pid: usize) {
        // One stock-pressure sample per rival per turn, before anything reads
        // urgency this turn. See `projected_stock_denial`.
        self.record_stock_pressures(g, pid);
        // See `capital_prey_beside_the_front`: the prey and its near misses,
        // once a turn, at war or at peace.
        self.journal_capital_prey(g, pid);
        // See `journal_silent_counter`: an urgent racer whose Conquest counter
        // cannot be executed says why. Journal only.
        self.journal_silent_counter(g, pid);
        // See `denial_keeps_its_rival`: this turn's counter rival, chosen
        // against last turn's, is the incumbent for the next.
        if self.denial_keeps_its_rival {
            self.denial_incumbent = self
                .actionable_victory_denial(g, pid)
                .map(|(rival, _)| rival);
        }
        // `denial-nearest-finish`: one culture-curve reading per rival.
        self.record_culture_curves(g, pid);
        // See `engine_culture_clock`: one reading per rival per turn.
        self.record_engine_culture_clock(g, pid);
        // `napoleon-cool-head`: the turn's threat reading, once, before the
        // plan is judged stale. Nothing with the gene off. See
        // `advanced/napoleon_maxims.rs`.
        self.napoleon_read_the_threat(g, pid);
    }

    fn settle_on_a_plan(&mut self, g: &mut Game, pid: usize) -> StrategicPlan {
        // The air surge's own lifecycle. The surge overlay below runs only
        // from its Strike phase. Exact no-op while `air_surge` is off. See
        // `advanced/air_surge.rs`.
        self.maintain_air_surge(g, pid);
        if self.plan_stale(g, pid) {
            let mut next = self.assess(g, pid);
            // `napoleon-keeps-one-line`: nothing with the gene off. See
            // `advanced/napoleon_campaign.rs`.
            self.napoleon_keep_the_line(g, &mut next);
            self.apply_city_state_harvest_to_strategy(g, pid, &mut next);
            // `edge-unit-takes-the-soft-city`: no-op with the gene off.
            self.apply_edge_unit_to_strategy(g, pid, &mut next);
            self.apply_air_surge_to_strategy(g, pid, &mut next);
            self.plan = Some(next);
        } else if let Some(mut current) = self.plan.take() {
            self.apply_city_state_harvest_to_strategy(g, pid, &mut current);
            self.apply_edge_unit_to_strategy(g, pid, &mut current);
            self.apply_air_surge_to_strategy(g, pid, &mut current);
            self.plan = Some(current);
        }
        // Read the current physical package after both persistent overlays,
        // including turns on which the ordinary assessment stays current.
        if self.elimination_yields_to_a_launch_2 {
            if let Some(mut current) = self.plan.take() {
                self.apply_culture_air_interception_to_strategy(g, pid, &mut current);
                self.plan = Some(current);
            }
        }
        let mut plan = self.plan.clone().unwrap();
        self.keep_culture_plan(g, pid, &mut plan);
        plan
    }

    fn prepare_for_the_plan(&mut self, g: &mut Game, pid: usize, plan: &StrategicPlan, lane: Lane) {
        // Napoleon's campaign maxims: the weights this turn plays, returned
        // when it closes. See `advanced/napoleon_campaign.rs`.
        self.napoleon_lend_weights(g, pid, plan);
        // `air-surge-2`: the wing adopts the land campaign's city while it is
        // still being built. See `AdvancedAi::air_surge_adopt_campaign`.
        self.air_surge_adopt_campaign(g, pid, plan);
        self.record_portfolio_trace(g, pid, plan);
        // The activation chooser is also reached by the ordinary city pass
        // later this turn.  Stamp its narrow Science-expansion policy once so
        // every route agrees about whether a low-impact, off-lane named person
        // may open a wholly new prerequisite chain.
        self.base.set_defer_low_impact_science_activation_paths(
            lane.target == Some(VictoryTarget::Science)
                && plan.strategy == GrandStrategy::Expansion
                && g.player_city_ids(pid).len() < plan.desired_cities,
        );
        // `stranded-scientist-frees-the-queue`: Mary Leakey's Artifact path
        // stays open only for a Culture seat.
        self.base.activation_serves_the_culture_lane = lane.target == Some(VictoryTarget::Culture);
        // `coalition_before_war_2`: open, keep or close the coalition window
        // for this turn's target, before envoys and diplomacy read it. Exact
        // no-op with the gene off. See `advanced/coalition.rs`.
        self.coalition_observe(g, pid, plan);
        self.census.count(plan.strategy);
    }

    // ---- Gold, Faith and government

    fn buy_the_defense(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> DefensePurchase {
        // `capital-archers-before-the-surprise`: the Slingers at the watched
        // capital take their Archer upgrade before any purchase below can
        // spend its price. Exact no-op while the gene is off. See
        // `advanced/capital_archers_before_the_surprise.rs`.
        self.capital_archers_upgrade(g, pid);
        // A city that can fall next turn cannot wait for an upgrade, Great
        // Person patronage, or a generic reserve-aware purchase scorer. The
        // emergency spends at most one action and suppresses that later
        // generic pass for this turn.
        let emergency_city_defense = self.emergency_city_defense_purchase(g, pid, plan)
            // `exalted-goddess-buys-the-coastal-guard`: Faith before Gold.
            // See `advanced/exalted_goddess_buys_the_coastal_guard.rs`.
            || self.exalted_goddess_coastal_guard(g, pid)
            // `threatened-city-buys-its-defender`: see
            // `advanced/threatened_city_purchase.rs`.
            || self.threatened_city_defender_purchase(g, pid, plan.threatened_city);
        // A surprise declaration is itself a timing attack. Before the
        // peaceful purchase portfolio can spend the treasury, put one body in
        // the city nearest the declarer. An already executed city-saving
        // purchase owns this lane for the turn.
        // `capital-walls-before-the-surprise`: a defender bought into the
        // original capital while a stronger neighbour at peace stands at its
        // door owns the turn the same way. See
        // `advanced/capital_walls_before_the_surprise.rs`.
        // `capital-archers-before-the-surprise`: likewise the capital's
        // missing shooter, bought at once. `false` with the gene off.
        // `fresh-war-holds-the-home`: one shooter while a fresh war at parity
        // holds the home. `false` with the gene off.
        let surprise_defense_purchase = !emergency_city_defense
            && (self.surprise_defense_purchase(g, pid)
                || self.capital_garrison_purchase(g, pid)
                || self.capital_archers_purchase(g, pid)
                || self.fresh_war_defender_purchase(g, pid));
        // `breaker-bought-for-the-siege`: after the city-saving purchases,
        // the wall-breaker a held siege is waiting for. See
        // `advanced/siege_train/breaker_purchase.rs`.
        if !emergency_city_defense && !surprise_defense_purchase {
            // `faith-war-at-match-point-2`: buy a fast/cheap home condemner
            // when match-point spreaders stand at our cities and we lack home
            // military bodies to condemn them. Exact no-op while off.
            let bought_condemner = self.buy_emergency_heretic_condemner(g, pid);
            // `domination-target-gets-its-breaker`: the Domination target's
            // breaker, when the war or the declaration waits on it. Exact
            // no-op while the gene is off.
            if !bought_condemner {
                self.buy_domination_breaker(g, pid, plan);
            }
        }
        if emergency_city_defense {
            DefensePurchase::Emergency
        } else if surprise_defense_purchase {
            DefensePurchase::Surprise
        } else {
            DefensePurchase::None
        }
    }

    /// The purchases that wait while a city is in danger. Returns the site held for an Acropolis
    /// and whether `serfdom-builder-wave` already executed its Gold Builder purchase this frame.
    fn buy_at_peace(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        defense: DefensePurchase,
    ) -> (Option<culture_theater_first::CultureSiteReservation>, bool) {
        // A watched prewar capital can arm one healthy Slinger before the
        // peaceful portfolio spends. Then `gold-buys-the-idle-trader` fills
        // an empty route slot. Both preserve the city-saving purchase lane.
        // `capital-archers-before-the-surprise`: the Trader, Builder and tile
        // purchases wait while a 2.5x major is watched at the unwalled
        // capital. `false` with the gene off.
        // `besieged-capital-holds-the-chest`: the capital's siege holds every
        // peacetime buy below; the watched capital's Slinger upgrade still
        // runs. `false` with the gene off.
        let besieged_capital_chest = self.besieged_capital_holds_the_chest(g, pid);
        let fresh_war_chest =
            defense == DefensePurchase::None && self.fresh_war_holds_the_chest(g, pid);
        // The baseline buyer's civil branches and the worked backlog's
        // Builder purchase read the same hold until the baseline buyer has
        // run in `spend_what_is_left`.
        self.base.civil_purchases_held = besieged_capital_chest || fresh_war_chest;
        if defense != DefensePurchase::None
            || self.capital_archers_hold_the_chest(g, pid)
            || besieged_capital_chest
            || fresh_war_chest
        {
            return (None, false);
        }
        // `serfdom-builder-wave`: slots `Serfdom` / `Public Works` first when a
        // free policy window is open for an eligible five-charge Gold Builder
        // wave, or buys an urgent zero-copy luxury Builder. Exact no-op while off.
        let serfdom_wave_bought = self.serfdom_wave_builder_purchase(g, pid, plan);
        // `gold-buys-the-opening-builder`: a builderless opening's Builder
        // before the route slot's Trader. See
        // `advanced/gold_buys_the_opening_builder.rs`.
        self.opening_builder_purchase(g, pid, plan);
        let held_acropolis_site = self.culture_acropolis_site_purchase(g, pid, plan);
        // `gold-buys-the-production-tile`: then a border tile of two or
        // more Production beside a city working a poorer one. See
        // `advanced/gold_buys_the_production_tile.rs`.
        // `watched-capital-keeps-its-defender-gold`: the buys around
        // here leave the capital's missing defenders' price. See
        // `advanced/watched_capital_keeps_its_defender_gold.rs`.
        self.note_watched_capital_defender_reserve(g, pid);
        // `dynamic-victory-clock-pivot`: peaceful emergency Culture building
        // purchase when a met rival is closing on Tourism and the domestic bar
        // lies within ten turns of Culture output. Exact no-op while off.
        self.buy_tourism_bar_defense(g, pid, plan);
        // On large No-Barbarians planning boards during early Expansion (< 5
        // cities), let a Science seat fund its open Trade Route Traders and
        // worked-tile backlog Builders before spending Gold on Libraries; from
        // city 5 onward, Gold Libraries accelerate mid-game Science immediately.
        let defer_early_library_buy = self.defer_early_science_library_buy(g, pid, plan);
        if !defer_early_library_buy {
            // `science-gold-buys-the-library`: a standing Campus's next
            // building, ahead of the tile, the Trader and the backlog Builder.
            // See `advanced/science_gold_buys_the_library.rs`.
            self.science_library_purchase(g, pid, plan);
        }
        // `chokepoint-claim` + `encampment-seals-the-pass`: buy an unowned
        // ring-2/3 frontier mountain pass tile ahead of generic production
        // tiles at peace while keeping emergency defender, upkeep,
        // watched-capital, and opening Builder Gold reserves intact.
        self.peacetime_chokepoint_pass_tile_buyout(g, pid, plan);
        self.production_tile_purchase(g, pid, plan);
        self.idle_trader_purchase(g, pid, plan);
        // `culture-digs-every-site`: an Archaeologist whose queue is slow.
        // See `advanced/culture_digs_every_site.rs`.
        self.dig_archaeologist_purchase(g, pid, plan);
        // `gold-buys-the-backlog-builder`: past the opening buy and the
        // route slot's Trader, a Builder for the unimproved worked tiles
        // the queues have not answered. See
        // `advanced/gold_buys_the_backlog_builder.rs`.
        self.backlog_builder_purchase(g, pid, plan);
        if defer_early_library_buy {
            self.science_library_purchase(g, pid, plan);
        }
        (held_acropolis_site, serfdom_wave_bought)
    }

    fn modernize_the_army(&mut self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.fund_native_duel_emergency_ranged_upgrade(g, pid, plan) {
            self.fund_domination_upgrades(g, pid, plan);
            self.fund_timing_push_upgrades(g, pid, plan);
        }
        self.modernize_science_core(g, pid);
        // Modernization normally waits until after every purchase. A defender
        // that did not choose the declaration timing gets the wartime upgrade
        // pass now.
        self.surprise_defense_modernize(g, pid);
        // A nearby barbarian quality gap is an undeclared war at home. Spend
        // the upgrade budget before the strategic purchase portfolio can use
        // it on a district or Great Person; the shared pass keeps its normal
        // legality checks and only lowers the reserve for this emergency.
        if self.base.barbarian_tactics_enabled() && BasicAi::barbarian_military_gap(g, pid) {
            self.upgrade_units_preserving_air_wing(g, pid);
        }
    }

    /// Envoys, Governors, the government and its corporations.
    fn govern(&mut self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if self.victory_planning {
            let denied_rival = plan
                .target_player
                .filter(|target| self.rival_victory_pressure(g, *target).progress >= 78);
            self.advanced_envoys(g, pid, plan.strategy, denied_rival);
            self.advanced_secret_society(g, pid, plan.strategy);
        }
        self.plan_governors(g, pid, plan);
        // Keep the mature ancillary systems: governments, policies, beliefs,
        // religions, and envoys. Research is already selected.
        // Under the live bridge's envoy cap, what the bounded pass left
        // unspent stays unspent: the ancillary fallback must not place it.
        let banked_by_base = self.base.bank_envoys;
        self.base.bank_envoys |= self.envoy_order_budget.is_some();
        self.base.keeps_religious_orders = self.religion_seat_keeps_the_orders(g, pid);
        self.base
            .research_without_government_with_pool(g, pid, self.work_pool.as_deref());
        self.base.keeps_religious_orders = false;
        self.base.bank_envoys = banked_by_base;
        self.strategic_government(g, pid, plan.strategy);
        self.advanced_products(g, pid, plan.strategy);
    }

    /// Great People, Faith, then the general purchase pass.
    fn spend_on_the_plan(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        defense: DefensePurchase,
    ) {
        // See `lane_great_people`: a Great Person is a finite global race,
        // and an Expansion plan reads 0.85 for every class the lane needs.
        // `war-faith-buys-the-army`: at war, the army's faith purchase comes
        // before patronage and the religious spenders. See
        // `advanced/war_faith.rs`.
        let war_unit = self.war_faith_buys_the_army_now(g, pid, plan) && {
            let reserve = self.war_faith_reserve(g, pid);
            self.military_faith_spending_above(g, pid, plan, reserve)
        };
        // `score-seat-sprints-to-the-tally`: inside the tally window the Gold
        // and Faith above a small reserve buy the fewest coins a point,
        // after the defence purchases above and before patronage and the
        // stock purchase pass. Exact no-op while the gene is off. See
        // `advanced/score_sprints_to_the_tally.rs`.
        let fresh_war_chest =
            defense == DefensePurchase::None && self.fresh_war_holds_the_chest(g, pid);
        if defense == DefensePurchase::None && !fresh_war_chest {
            self.score_sprint_purchases(g, pid, plan);
        }
        // `culture-faith-patronizes-the-creators`: a Culture seat's idle Faith
        // buys its Writers, Artists and Musicians before the ordinary pass.
        // Exact no-op while the gene is off. See
        // `advanced/culture_faith_patronizes_the_creators.rs`.
        self.culture_faith_patronizes_the_creators(g, pid);
        self.advanced_great_people(g, pid, self.great_person_lane(g, pid, plan));
        // `religion-seat-fields-apostles`: a positive saving decision below
        // reaches the later city governor, and expires before the next pass.
        self.base.bank_faith_for_apostle = false;
        // `religion-seat-builds-the-worship-house`: the worship building in
        // the corps' purchase city before the corps spends the bank. Exact
        // no-op with the gene off.
        self.religion_seat_buys_the_worship_house(g, pid, plan);
        let religion_campaign_keeps_faith = self.active_victory_target(g)
            == Some(VictoryTarget::Religion)
            && g.players[pid].religion.is_some()
            && plan.threatened_city.is_none();
        if self.victory_planning && g.victory_conditions.religious {
            let committed = plan.strategy == GrandStrategy::Religion
                || self.religion_lane_spreads(g, pid)
                || religion_campaign_keeps_faith;
            if !committed && self.culture_bank_holds_secondary_religion(g, pid) {
                // Keep `BasicAi::cities` from spending the held Rock Band /
                // Naturalist Faith on routine Missionaries either.
                self.base.bank_faith_for_apostle = true;
            } else {
                let offensive = self.religious_offensive_posture(g, pid, plan.strategy)
                    || religion_campaign_keeps_faith;
                // A secondary campaign spends only the bank above a substantial
                // reserve, leaving Culture agents able to buy Naturalists or Rock
                // Bands and every other plan able to react to an emergency.
                let reserve = if committed {
                    80.0
                } else {
                    g.game_speed.scale(1_200.0)
                };
                // See `advanced/culture_band_bank.rs`.
                let reserve = reserve.max(self.culture_band_bank(g, pid));
                self.religious_spending_with_reserve(g, pid, offensive, reserve);
            }
        }
        // See `lane_culture_spending`: the Culture reserve that keeps a
        // Naturalist affordable is chosen by this same value.
        self.faith_building_spending(g, pid, self.culture_faith_lane(g, pid, plan));
        // A Religion-target founder keeps its Faith for Apostles and
        // Missionaries unless a home city is actually under threat; a distant
        // war on a Recovery plan must not drain the Apostle war chest on land
        // units through Grand Master's Chapel.
        let army_unit =
            !religion_campaign_keeps_faith && self.military_faith_spending(g, pid, plan);
        // Live spectator majors choose an adaptive plan instead of carrying
        // an explicit `victory_target`. Give both modes the same strategic
        // purchase pass; otherwise the adaptive agents are limited to the
        // baseline building/unit buyer and can carry thousands of Gold past
        // an immediately affordable plan-critical district.
        // `modernize-before-spending`: the standing army is upgraded before
        // the purchase pass can spend the treasury on the queue. A
        // city-saving or surprise-defense purchase already owns the turn.
        if defense == DefensePurchase::None {
            self.modernize_before_the_purchase_pass(g, pid);
            // `chokepoint-claim` + `encampment-seals-the-pass`: strictly-safe
            // wartime ring-2/3 major pass buyout once wartime upgrades have run
            // and before discretionary Gold spending drains the treasury.
            self.wartime_chokepoint_pass_tile_buyout(g, pid, plan);
            if !fresh_war_chest {
                // `culture-gold-buys-the-shrines`: a standing Holy Site's Shrine
                // or Temple, before the general purchase pass. Exact no-op while
                // the gene is off. See `advanced/culture_faith_sources.rs`.
                self.buy_culture_shrine(g, pid, plan);
                // `royal-society-feeds-the-launch`: surplus-Gold launch Builders
                // near the Spaceport once Royal Society stands. Exact no-op while
                // the gene is off. See `advanced/royal_society_feeds_the_launch.rs`.
                self.buy_royal_society_builder(g, pid, plan);
                self.buy_magnus_chop_builder(g, pid, plan);
            }
        }
        if self.victory_planning && defense == DefensePurchase::None && !fresh_war_chest {
            self.advanced_gold_spending(g, pid, plan);
        }
        // An exposed home city can use the Faith left after a spreader.
        // Keep every earlier purchase and leave a filled defense slot alone.
        if defense == DefensePurchase::None && !war_unit && !army_unit {
            self.native_frontier_faith_defender(g, pid);
        }
    }

    // ---- the war's queues, and diplomacy

    fn hold_the_war_queues(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        observed_frontier_queues: &BTreeMap<u32, f64>,
    ) -> WarQueues {
        // Defense must read the active war before diplomacy can accept the
        // plan's peace offer. The planning clone clears `at_war` immediately
        // when that offer is applied; running this handoff afterward made the
        // major-war branch disappear on exactly the turn a threatened city
        // needed it. The final queue-authority reapply runs after production
        // (`hand_queues_to_the_defense`), once every ordinary queue writer has
        // had its turn.
        let confirmed_defense_queue =
            self.redirect_unsafe_city_queue_for_defense(g, pid, plan.threatened_city);
        // One approaching armored force can menace several cities at once.
        // Keep the confirmed defense intact and reserve one different, still
        // undamaged frontier queue with a short native wall quote.
        let frontier_wall_queue = self.claim_native_duel_frontier_wall(
            g,
            pid,
            confirmed_defense_queue.as_ref().map(|(city, _)| *city),
            observed_frontier_queues,
        );
        WarQueues {
            confirmed_defense: confirmed_defense_queue,
            frontier_wall: frontier_wall_queue,
            wall_breakers: self.invested_wall_breaker_queues(g, pid, plan),
        }
    }

    fn deal_with_the_world(&mut self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if self.war_decision_ranker.is_some() || self.forced_war_decision.is_some() {
            self.advanced_diplomacy_with_war_ranker(g, pid, plan);
        } else {
            self.advanced_diplomacy(g, pid, plan);
        }
        // `bankruptcy-exits-the-drain`: after diplomacy's ordinary trade,
        // before production and movement. See `advanced/solvency.rs`.
        self.exit_the_drain(g, pid);
        self.advanced_spies(g, pid, plan);
        self.byzantium_tagma_production(g, pid, plan);
    }

    // ---- production

    /// Fill the queues: the claims that come first, the opening book or the governors, then the
    /// claims that take a head back from them. Defence has the last word.
    fn run_production(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        lane: Lane,
        mut war: WarQueues,
        continents_shooter: Option<(u32, Item)>,
    ) -> Openings {
        let early_prod_hook = self.early_prod_ranker.is_some()
            || self.mid_late_prod_ranker.is_some()
            || self.forced_early_prod.is_some();
        let idle_cities_before: Vec<u32> = if early_prod_hook {
            g.player_city_ids(pid)
                .into_iter()
                .filter(|cid| g.cities[cid].queue.is_empty())
                .collect()
        } else {
            Vec::new()
        };
        let (mut before, openings) = self.read_the_queues(g, pid, plan);
        self.claim_before_the_governors(g, pid, plan);
        // Preserve the proven four-build opening before switching every city
        // to utility planning. This also keeps the frozen baseline comparable.
        if self.base.book_pos < 4 {
            let restore_space_race = self.base.exclude_space_race;
            self.base.exclude_space_race = self.space_race_unavailable(g);
            self.base.cities(g, pid);
            self.base.exclude_space_race = restore_space_race;
        } else {
            self.run_the_governors(g, pid, plan, lane, &mut war);
        }
        Self::culture_faith_release_the_slots(g, before.held_faith_slots.take());
        Self::restore_recovery_breach_production(g, before.held_recovery_breach.take());
        self.keep_the_opening_builds(g, pid, plan, &before);
        self.finish_what_was_begun(g, pid, plan, &mut before);
        self.keep_the_lane_builds(g, pid, plan, &mut before);
        self.guard_the_cities(g, pid, plan);
        self.hand_queues_to_the_defense(g, pid, plan, &war, &before, continents_shooter);
        if early_prod_hook {
            self.apply_early_prod_ranker(g, pid, plan, &idle_cities_before);
        }
        openings
    }

    fn read_the_queues(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> (QueuesBefore, Openings) {
        // Assessment can ask for a settle site before research, government,
        // or policy changes land. Those changes affect adjacency and tile
        // pricing, so the production pass starts a fresh static atlas from
        // the final pre-production state.
        self.settlement_atlas.borrow_mut().expire();
        self.lane_progress_cache.0.borrow_mut().clear();

        // `saved-work-is-seen`: the host's paused units, buildings and
        // projects join the saved-work bank before any production writer
        // prices an item. Exact no-op while the gene is off.
        self.see_host_saved_work(g, pid);
        let capital_workshop = self.observe_native_capital_workshop(g, pid, plan);
        // `near-done-work-finishes`: every city's head before any production
        // writer runs. Empty while the gene is off.
        let near_done_heads = self.near_done_heads(g, pid);
        let first_campus_queues = self.native_duel_first_campus_queues(g, pid, plan);
        let screened_first_campus = self.observe_screened_first_campus(g, pid, plan);
        let banked_library = self.native_banked_capital_library(g, pid, plan);
        let banked_builder = self.banked_first_backlog_builder(g, pid, plan);
        let first_keshig_queues = self.native_duel_first_keshig_queues(g, pid, plan);
        // `religion-seat-guards-the-race`: Prayers heads before any writer.
        let race_guard_heads = self.race_guard_heads(g, pid);
        let held_recovery_breach = self.reserve_recovery_breach_production(g, pid, plan);
        let breach_defender = held_recovery_breach
            .as_ref()
            .and_then(|_| self.claim_recovery_breach_defender(g, pid, plan, None));
        let breach_capital_defender =
            self.claim_recovery_capital_beside_a_defender(g, pid, plan, breach_defender.as_ref());
        // `culture-faith-site-per-theater-3`: a Theater city's last free
        // district slot waits for its Holy Site through the same pass,
        // released just before the field slot. Nothing is held with the gene
        // off. See `advanced/culture_faith_sources.rs`.
        let held_faith_slots = self.culture_faith_hold_the_slots(g, pid);

        let openings = Openings {
            first_keshig_queues,
            screened_first_campus,
        };
        let before = QueuesBefore {
            capital_workshop,
            near_done_heads,
            first_campus_queues,
            banked_library,
            banked_builder,
            race_guard_heads,
            held_recovery_breach,
            breach_defender,
            breach_capital_defender,
            held_faith_slots,
        };
        (before, openings)
    }

    fn claim_before_the_governors(&mut self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        // Physical Firaxis Great People with no legal activation plot are
        // mirror-owned assets the ordinary immediate-retirement model cannot
        // see. Reserve the fastest idle city for their missing prerequisite
        // before strategic production fills every queue with another project.
        // A targeted Science seat still expanding is the narrow exception:
        // do not open a new off-lane activation chain for the named low-impact
        // Scientist while it is short of the plan's city target.  Existing
        // foundations remain resumable. The named Domination seat also keeps
        // its existing exclusion of Spaceport production on this direct path.
        let restore_space_race = self.base.exclude_space_race;
        self.base.exclude_space_race = self.space_race_unavailable(g);
        self.base.prioritize_live_great_person_activation(g, pid);
        self.base.exclude_space_race = restore_space_race;
        // Native boards have no host need list, but the same blockers: a
        // Writer's points at the price with no open Writing slot pile up
        // forever while a non-Culture lane vetoes every slot building. See
        // `great_person_housing.rs`.
        self.great_person_housing(g, pid, plan);

        // A broad wartime Amenity loss must be inspected before either the
        // baseline opening or the Conquest production governor fills its one
        // remaining amenity slot. The helper's `broad_wartime_only` arm is
        // otherwise a no-op and never replaces a unit, wall, active district,
        // or threatened-city queue.
        self.redirect_repeatable_projects_for_amenity_crisis(g, pid, plan, true);

        // `second-city-closes-the-book`: with two cities standing the opening
        // book is over, before its held Settler or its branch below can take a
        // queue. Exact no-op while the gene is off. See
        // `advanced/second_city_closes_the_book.rs`.
        self.close_the_book_at_the_second_city(g, pid);
        // `gold-buys-the-opening-builder`: a Builder one turn from done keeps
        // the capital's queue ahead of the Settlers below. See
        // `ai/opening_builder.rs`.
        self.base.builder_finishes_before_the_settler = self.gold_buys_the_opening_builder;
        // The opening book's held Settler takes the capital's queue the turn
        // the city reaches the host's floor, whether or not the book is still
        // in play. See `opening_settler_waits`.
        self.base.play_pending_book_settler(g, pid);
        // Keep a completed Holy Site in the still-open Prophet race before
        // the book or expansion takes its next idle queue.
        self.claim_religion_prophet_queue(g, pid, plan);
        // `religion-seat-founds-first`: a Religion-target seat's Holy Site in
        // the first idle city, inside the book and before the third city.
        // Exact no-op while the gene is off. See
        // `advanced/religion_seat_founds_first.rs`.
        self.claim_religion_seat_holy_site(g, pid, plan);
        // `religion-seat-builds-holy-sites`: a founder's Shrine and Temple
        // ahead of the ordinary claims, then more Holy Sites. See
        // `advanced/religion_seat_fields_apostles.rs`.
        self.claim_religion_seat_faith_economy(g, pid, plan);
        // See `last_civ_standing`: in a final war every idle queue arms.
        self.arm_for_the_final_war(g, pid, plan);
        // `edge-unit-rushes-from-the-capital`: the rush's first bodies take
        // the capital's idle queue ahead of the opening book and of the
        // governor. Exact no-op off the rush. See
        // `advanced/edge_unit_takes_the_soft_city.rs`.
        self.claim_edge_rush_queue(g, pid);
    }

    fn run_the_governors(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        lane: Lane,
        war: &mut WarQueues,
    ) {
        self.reserve_queues_for_the_plan(g, pid, plan, lane, war);
        // The idle-queue claims, in their fixed order. Moved verbatim into
        // `advanced/hint_runs_the_claims.rs` so the live production hint
        // can run the same chain (`hint-runs-the-claims`).
        self.claim_encampment_seals_the_pass(g, pid);
        self.claim_prewar_encampment_seals_the_pass(g, pid);
        self.run_idle_queue_claims(g, pid, plan);
        // Emergency and victory reservations have had their turn. Reclaim
        // useful interrupted work before either routine governor fills
        // the remaining idle cities with unrelated new investments.
        self.reconcile_production_commitments(g, pid, plan);
        let dispatch_target = if lane.delegating { None } else { lane.target };
        // The delegated governor never sees the strategic scorer's siege
        // composition reservation. Claim its first wall breaker here.
        if lane.delegating && lane.target == Some(VictoryTarget::Domination) {
            if let Some(claim) = self.reserve_delegated_domination_siege(g, pid, plan) {
                war.wall_breakers.push(claim);
            }
        }
        // `faith-war-at-match-point-2`: queue a cheap fast home condemner
        // when match-point spreaders stand at our cities and we lack home
        // land military units. Exact no-op while off.
        self.claim_emergency_heretic_condemner(g, pid);
        // `domination-target-gets-its-breaker`: the target's Ram, Tower or
        // gun, before the war as well as during it. Exact no-op while the
        // gene is off. See `advanced/domination_target_gets_its_breaker.rs`.
        if let Some(claim) = self.claim_domination_breaker(g, pid, plan) {
            war.wall_breakers.push(claim);
        }
        let city_assault_support_reserved = self.claim_idle_queues(g, pid, plan);
        if (self.governor_in_recovery && plan.strategy == GrandStrategy::Recovery)
            || dispatch_target.is_some()
        // ★★★★★ `war_economy`'s CONQUEST ROUTING WAS REMOVED
        // 2026-08-20, by its own numbers, after three repairs in
        // three cycles. Unrepaired it measured −7.2 pp wins over
        // 4,000 native pairs (seeds 40M) and **−26.7 pp (z −29)**
        // in the domination,score regime it was built for (seeds
        // 41M). The declared-war gate took the war regime to −18.1
        // (seeds 44M); the front bound to −7.4 (seeds 48M); the
        // stall clock to **−6.8 [−10.0, −3.5], z −4.1** (seeds
        // 50M) — statistically unmoved. Routing an empire's
        // production through the war path loses the development
        // race in every regime and every design measured, however
        // the routing is bounded. The flag and its PROTECTIVE
        // halves stay (`live_war_economy_requires_recovery`, the
        // maintenance-emergency policy cards — they prevent the
        // recorded bankruptcy disbands). Do not re-add a Conquest
        // routing here without a mechanism the three removed gates did
        // not have.
        {
            self.advanced_production(g, pid, plan);
        }
        // Strategic production may have just refilled an idle city with a
        // repeatable Research Grant. Run this handoff afterwards so its
        // single concrete Amenity repair is the final queue decision.
        if self.victory_planning {
            self.redirect_repeatable_projects_for_amenity_crisis(g, pid, plan, false);
        }
        if dispatch_target.is_none() {
            if !city_assault_support_reserved {
                self.advanced_support_production(g, pid, plan);
            }
            // The adaptive empire's Settler gate lives in the baseline
            // governor. Thread the larger, speed-aware plan through that
            // call without leaking it to later consumers.
            self.delegated_cities(g, pid, plan);
        }
    }

    /// What the plan's own victory needs, before any routine work.
    fn reserve_queues_for_the_plan(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        lane: Lane,
        war: &WarQueues,
    ) {
        if self.victory_planning {
            // One guarded supply colony may be needed after ordinary
            // expansion has closed. Reserve its idle queue before the
            // peacetime army floor, while existing defense and stability
            // reservations keep their queues.
            self.reserve_air_resource_colony(g, pid, plan);
            // Force readiness uses the remaining queues; the ordinary
            // settlement handoff can then spend a separate project queue
            // only while the empire is short of its city plan.
            self.redirect_repeatable_projects_for_force_gap(g, pid, plan);
            self.redirect_repeatable_projects_for_settlement_gap(g, pid, plan);
        }
        if lane.specialized && lane.target == Some(VictoryTarget::Science) {
            // The named research chain owns an idle Campus city before
            // ancillary reservations such as Envoy infrastructure, so a
            // one-off district cannot hide the Library/University debt.
            self.reserve_targeted_research_buildings(g, pid, plan);
        }
        // Reserve one reachable diplomatic stage before baseline queues fill.

        self.prioritize_envoy_infrastructure(g, pid, plan);
        // And the air surge's package, for the same reason: the adaptive
        // controller hands empty cities to `BasicAi::cities`, which never
        // consults `production_value`, so without this claim the surge
        // would price an Aerodrome nobody ever asked it about. One idle,
        // unthreatened queue per turn; exact no-op while the gene is off.
        self.air_surge_production_keeping_defense(
            g,
            pid,
            war.confirmed_defense.as_ref().map(|(city, _)| *city),
        );
        self.reserve_adopted_faith_sanctuary(g, pid, plan);
        // Explicit victory-target runs use strategic production directly;
        // otherwise the baseline governor remains the stronger general
        // policy in paired evaluation.
        if self.victory_planning && plan.strategy == GrandStrategy::Religion {
            self.religious_production(g, pid);
        } else if self.victory_planning && g.victory_conditions.religious {
            // `religion-lane-spreads-from-founding`: a Religion-target
            // founder in another plan still fills idle Holy Site queues
            // with its Shrine and Temple. See
            // `advanced/religion_lane_spreads.rs`.
            if self.religion_lane_spreads(g, pid) {
                self.religious_production(g, pid);
            }
        }
        if self.victory_planning
            && g.victory_conditions.religious
            && self.counterweight_faithless(g, pid)
            && (plan.strategy != GrandStrategy::Religion
                || lane.target == Some(VictoryTarget::Domination)
                // `religion-seat-defends-its-faith`: a Religion seat that
                // lost the founding race still defends its homeland.
                || (self.religion_seat_defends_its_faith_on(g)
                    && lane.target == Some(VictoryTarget::Religion)))
        {
            // Every other strategy still defends its homeland: a rival's
            // religious victory needs a majority in every living major,
            // and before this pass non-religion civilizations never spent
            // a point of Faith resisting conversion.
            // `religious_veto_defence`: when the shipped warning is silent,
            // the threat is the faith nearest a victory we are a veto on.
            let shipped = self.home_conversion_threat(g, pid);
            if let Some(threat) = self.religious_veto_threat(g, pid, shipped) {
                self.religious_defense(g, pid, &threat);
            }
        }
        // See `lane_space_race`: the last disjunct opens the pass for an
        // empire racing Science that has not finished settling.
        let expedition_committed = g.players[pid]
            .science_projects
            .contains("exoplanet_expedition")
            || Self::science_project_is_queued(g, pid, "exoplanet_expedition");
        if (self.science_endgame_lane_committed(g, pid) && expedition_committed)
            || (self.victory_planning
                && (expedition_committed
                    || self.science_endgame_production_committed(g, pid)
                    || self.science_drive_opens(plan.strategy)
                    || (lane.specialized
                        && (plan.strategy == GrandStrategy::Science
                            || self.diplomatic_science_backup(g, pid, plan)
                            || self.space_race_lane_opens(g, pid, plan)))))
        {
            self.space_race_production(g, pid, plan);
        }
        // See `lane_culture_spending`: the Naturalist and the touring
        // Rock Bands are the Culture lane's only Faith purchases, and a
        // Culture racer still settling never reaches them.
        if self.victory_planning
            && (plan.strategy == GrandStrategy::Culture
                || self.culture_lane_spends(g, pid, plan)
                // See `lane_release_when_hopeless`: for a religion-less
                // empire the Naturalist and the Rock Band are the only
                // Faith purchases left in the game, and the live King seat
                // ended with 6,329 Faith and no way to spend a coin of it.
                || self.lane_lost)
        {
            let reserve = if plan.strategy == GrandStrategy::Recovery && self.plays_planning_rules()
            {
                self.recovery_culture_faith_reserve(g, pid)
            } else {
                0.0
            };
            self.culture_spending_with_reserve(g, pid, reserve);
        }
    }

    /// One queue each, for the claims that outrank routine work. Whether an assault on a foreign
    /// city took one for its support.
    fn claim_idle_queues(&mut self, g: &mut Game, pid: usize, plan: &StrategicPlan) -> bool {
        // Reserve one useful support element before broad production
        // consumes the idle queues of an active foreign-city assault.
        let city_assault_support_reserved = self.reserve_foreign_city_assault_support(g, pid, plan);
        // `builders-cover-the-worked-backlog`: the backlog's Builder takes
        // one idle queue ahead of the routine claims below, or is bought.
        // Exact no-op while the gene is off. See
        // `advanced/worked_backlog_claim.rs`.
        self.claim_idle_queue_for_worked_backlog(g, pid, plan);
        // `science-denial-trains-spies`: against a decisive space racer,
        // the top-Production cities train the Spies its pads need, ahead
        // of the routine claims below (the defence redirects at the end of
        // the turn still win). Exact no-op while the gene is off. See
        // `advanced/science_denial_trains_spies.rs`.
        self.claim_queues_for_denial_spies(g, pid, plan);
        // Train one home Counterspy when a standing Spaceport has no Spy
        // covering it and Spy capacity is open. See `advanced/home_counterspy.rs`.
        self.claim_queue_for_spaceport_guard(g, pid, plan);
        // Train Spaceport-denial Spies on planning seats when Spy-routing
        // denial genes are active and `science-denial-trains-spies` is off.
        self.claim_planning_space_denial_spy(g, pid, plan);
        // `plaza-serves-the-scientist-2`: the Science Plaza's next tier
        // building (the Intelligence Agency's Spy slot and level) under
        // the same displacement rule. Exact no-op while the gene is off.
        self.claim_queue_for_the_plaza_tier(g, pid, plan);
        // `plaza-serves-the-scientist-3`: the Plaza district itself, once
        // the capital's Campus stands. Exact no-op while the gene is off.
        self.claim_queue_for_the_plaza_district(g, pid, plan);
        // `kristina-builds-the-bibliotheque`: Sweden's Plaza tier, else the
        // Plaza itself, under the same displacement rule. Exact no-op while
        // the gene is off. See `advanced/kristina_builds_the_bibliotheque.rs`.
        self.claim_queue_for_kristinas_plaza(g, pid, plan);
        // `space-people-call-the-projects`: the district projects that earn
        // a space-race person on offer. Exact no-op while the gene is off.
        self.claim_queues_for_the_space_people(g, pid, plan);
        // `commercial-hub-claims-a-peace-queue`: at peace, a Commercial
        // Hub's Market, then the empire's first Hub, ahead of a routine
        // queue. Exact no-op while the gene is off. See
        // `advanced/commercial_hub_claims_a_peace_queue.rs`.
        self.claim_peace_queue_for_the_commercial_hub(g, pid, plan);
        // `score-seat-raises-wonders`: a Score seat's wonder lanes take the
        // capital's (and later a second city's) routine queue, and its
        // standing races are resolved. No new race while the war holds the
        // claims. Exact no-op while the gene is off. See
        // `advanced/score_wonders.rs`.
        self.claim_queue_for_the_score_wonder(g, pid, plan, true);
        // A broad host-observed Amenity deficit can persist through an
        // active Conquest plan while every city finishes an unrelated
        // queue. This comes after force, settlement, envoy, religion, and
        // Science reservations, then claims only an idle, non-threatened
        // city before the generic strategic scorer can refill it with a
        // Builder or unit.
        // `capital-campus-before-the-plaza`: the capital's first Campus,
        // then its Library, ahead of the Plaza and the shortfall. Exact
        // no-op while the gene is off. See `advanced/capital_campus_claim.rs`.
        // `faith-bank-raises-the-chapel`: a stranded Faith bank's Chapel,
        // war or not (the war is when its soldiers count). Exact no-op
        // while the gene is off. See
        // `advanced/faith_bank_raises_the_chapel.rs`.
        self.claim_queue_for_the_chapel(g, pid, plan);
        self.claim_capital_campus(g, pid, plan);
        self.reserve_higher_level_investment(g, pid, plan);
        self.reserve_idle_entertainment_path_for_widespread_crisis(g, pid, plan);
        // One bounded forward-field project takes an idle queue only
        // after the emergency, victory and economy reservations above.
        self.claim_forward_airfield_project(g, pid, plan);
        // A fighting Galley cannot also be the empire's sole eye. This
        // claims only one idle, safe queue after all higher-priority
        // strategic reservations, before generic production buries the
        // reconnaissance gap under another building or wonder.
        // `sea-scout-claims-the-queue`: the same eye, from a working queue
        // once it can cross Ocean. Exact no-op while the gene is off.
        self.claim_queue_for_the_sea_scout(g, pid, plan);
        // `duel-scout-charts-the-rival`: the land eye from a working
        // queue in a duel blind to the rival's cities. Exact no-op while
        // the gene is off.
        self.claim_queue_for_the_duel_scout(g, pid, plan);
        self.reserve_idle_naval_recon(g, pid, plan);
        // And the land eye, which the settler veto reads: the loyalty
        // forecast's unexplored-ground clause held four settlers idle for
        // the whole back half of run civvis-20260818T212725Z while the
        // empire owned zero recon units and the strategic scorer priced a
        // Scout as a weak Warrior. Same claim discipline as the naval eye:
        // one idle, safe queue, only while `recon_is_the_missing_arm`.
        self.reserve_idle_land_recon(g, pid, plan);
        // And when no queue fell idle for it: an empire with no land eye
        // at all takes one from a working queue. Same repair; see
        // `advanced/land_eye_keeps_its_queue.rs`.
        self.claim_queue_for_the_missing_land_eye(g, pid, plan);
        city_assault_support_reserved
    }

    fn keep_the_opening_builds(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        before: &QueuesBefore,
    ) {
        // Start only over a fresh Monument or keep an observed first
        // Campus active through a routine Monument or extra Trader claim.
        // Defence wins.
        self.claim_native_duel_first_campus(g, pid, plan, &before.first_campus_queues);
        // `religion-seat-first-shrine`: the founder's first Shrine, after every
        // ordinary writer so none of them takes the head back, and before the
        // defence handoffs below, which may. An earlier claim here was
        // journalled on t40-49 of civvis-20261109T142418Z and overwritten by a
        // Monument and an Archer the same turn. See
        // `advanced/religion_seat_first_shrine.rs`.
        self.claim_religion_seat_first_shrine(g, pid, plan);
        // `religion-seat-second-city-first`: a one-city Religion seat's first
        // Settler over the Holy Site chain and routine work, after the first
        // Shrine's claim and before the paused finishes, the Prayers guard
        // and the defence handoffs below. Exact no-op while the gene is off.
        // See `advanced/religion_seat_second_city_first.rs`.
        self.claim_religion_seat_second_city(g, pid, plan);
        // `religion-seat-third-city-first`: the same for a two-city seat's next
        // Settler, before the band turn. Exact no-op while the gene is off.
        // See `advanced/religion_seat_third_city_first.rs`.
        self.claim_religion_seat_third_city(g, pid, plan);
        // `prophet-race-holds-the-queue`: protect the first Holy Site and Holy
        // Site Prayers from opening distractions while the Prophet race is
        // open. Exact no-op while the gene is off. See
        // `advanced/prophet_race_holds_the_queue.rs`.
        self.claim_prophet_race_holds_the_queue(g, pid, plan);
        // `capital-walls-before-the-surprise`: the original capital's Walls,
        // or its defender, after every ordinary writer (the opening book and
        // both governors), before the paused finishes and the defence
        // handoffs below. Exact no-op while the gene is off. See
        // `advanced/capital_walls_before_the_surprise.rs`.
        self.claim_capital_walls_before_the_surprise(g, pid);
        // `watched-capital-trains-its-defender`: behind the walls' claim, the
        // watched capital's own defender while its garrison is short. Exact
        // no-op while the gene is off.
        self.claim_watched_capital_defender(g, pid);
        // `capital-archers-before-the-surprise`: behind the walls' claim, the
        // capital's second shooter ahead of the next Settler. Exact no-op
        // while the gene is off.
        self.claim_capital_archers_before_the_surprise(g, pid);
        // `first-ship-closes-the-dark-age`: the first ship, a 2-point Moment,
        // when it alone closes the Age. Exact no-op while the gene is off. See
        // `advanced/first_ship_closes_the_age.rs`.
        self.claim_first_ship_for_the_age(g, pid);
    }

    fn finish_what_was_begun(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        before: &mut QueuesBefore,
    ) {
        // `culture-theater-buildings-pass-the-claims`: a Culture seat's next
        // Theater building over the routine claims' passable heads, after
        // every ordinary writer and before the paused-district, near-done
        // and defence writers below. Exact no-op while the gene is off. See
        // `advanced/culture_theater_buildings_pass_the_claims.rs`.
        self.claim_culture_theater_buildings(g, pid, plan);
        // `stuck-trade-slot-reclaims-the-market`: below one trade slot per
        // three cities, a standing Hub's Market or Harbor's Lighthouse takes
        // its queue back from the writers above, before the paused-district,
        // near-done and defence writers below. Exact no-op while the gene is
        // off. See `advanced/stuck_trade_slot_reclaims_the_market.rs`.
        self.claim_stuck_trade_slot_market(g, pid, plan);
        // `paused-district-finishes`: after every ordinary writer, before the
        // declaration response and the defence handoffs below.
        self.claim_paused_district_finishes(g, pid);
        // `encampment-seals-the-pass`: keep an already-placed pass-sealing
        // Encampment (or one <= 3 turns from completion under threat) from
        // being bumped by routine mid-game economy writers; emergency walls
        // and last-gasp defenders below still retain final authority.
        self.persist_pass_sealing_encampment(g, pid, plan);
        // A zero-investment diplomatic foundation may be called paused by
        // the mirror. Give the short first Campus the final say over that
        // one rival queue; paid work and defence still keep their own gates.
        self.native_capital_campus_before_diplomacy(g, pid, plan);
        // `near-done-work-finishes`: a head displaced this turn that finishes
        // within two turns goes back to the head, after every ordinary writer
        // and before the pad holds and the defence handoffs below. Exact
        // no-op while the gene is off. See `advanced/near_done_work_finishes.rs`.
        self.claim_near_done_work_finishes(g, pid, plan, &before.near_done_heads);
        self.claim_native_banked_capital_library(g, pid, before.banked_library.take());
        // A confirmed one-turn Builder may reclaim an unpaid civic build.
        // The wartime and local emergency handoffs below still own defense.
        self.resume_banked_first_backlog_builder(g, pid, before.banked_builder.take());
        // `gold-buys-the-opening-builder` (a person's game): a Builder a turn
        // from done and a Settler two turns from done take the head from
        // routine work, after every ordinary writer and before the defence
        // handoffs below. Exact no-op while the gene is off. See
        // `advanced/banked_work_finishes_first.rs`.
        self.claim_banked_work_finishes_first(g, pid, plan);
        // `score-seat-raises-wonders`: a standing race a later writer displaced
        // with routine work goes back to the head, before the defence handoffs
        // below, which keep the last word. Starts nothing. Exact no-op while
        // the gene is off. See `advanced/score_wonders.rs`.
        self.claim_queue_for_the_score_wonder(g, pid, plan, false);
        // `religion-seat-guards-the-race`: Prayers finishing this turn and a
        // pillaged Holy Site's repair, after every ordinary writer. See
        // `advanced/religion_seat_guards_the_race.rs`.
        self.claim_religion_seat_guards_the_race(g, pid, plan, &before.race_guard_heads);
    }

    fn keep_the_lane_builds(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        before: &mut QueuesBefore,
    ) {
        // `launch-pad-holds-its-queue`: the first pad back at the head of its
        // city, before the defence and loyalty handoffs below.
        self.claim_launch_pad_holds_its_queue(g, pid, plan);
        // `every-pad-holds-its-queue`: the later pads the plan keeps, in the
        // same slot. Exact no-op while the gene is off. See
        // `advanced/every_pad_holds_its_queue.rs`.
        self.claim_every_pad_holds_its_queue(g, pid, plan);
        // `satellite-holds-the-pad`: the standing pad keeps the Earth
        // Satellite until it lands, bridging the pad hold and
        // `launch-commits-the-endgame`.
        self.claim_satellite_holds_the_pad(g, pid, plan);
        // `air-surge-holds-its-queue`: the surge's airfield or Bomber back at
        // the head of its city, after every ordinary claim and before the
        // defence handoffs below. Exact no-op while the gene is off. See
        // `advanced/air_surge_holds_its_queue.rs`.
        self.claim_air_surge_holds_its_queue(g, pid, plan);
        // `score-seat-sprints-to-the-tally`: inside the tally window every
        // queue takes what scores most a Production and finishes in time,
        // after every ordinary writer and the pad holds, before the defence
        // handoffs below, which keep the last word. Exact no-op while the
        // gene is off. See `advanced/score_sprints_to_the_tally.rs`.
        self.claim_score_sprint_queues(g, pid, plan);
        self.keep_native_capital_workshop(g, pid, before.capital_workshop.take());
    }

    fn guard_the_cities(&mut self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        self.claim_frontier_walls_before_the_surprise(g, pid);
        // `border-cities-wall-against-the-stronger`: see
        // `advanced/border_cities_wall_against_the_stronger.rs`.
        self.claim_border_cities_wall_against_the_stronger(g, pid);
        // 10-turn post-peace defense hold: finish walls and garrisons while
        // lagging neighbors after a routed/outmatched peace treaty.
        self.claim_post_peace_defense_hold(g, pid);
        // `walls-for-the-war-front`: see `advanced/walls_for_the_war_front.rs`.
        self.claim_walls_for_the_war_front(g, pid);
        // `raided-city-builds-its-walls`: see
        // `advanced/raided_city_builds_its_walls.rs`.
        self.claim_raided_city_walls(g, pid);
        // Both production governors feed this handoff. Uruk's native turn
        // delegated to the basic governor, even though the seat targeted
        // Domination. Leave selected walls and paid work alone.
        self.claim_native_capital_elite_defense(g, pid);
        // Make the declaration response the final authority over queues this
        // turn. Earlier governors can continue to express their peaceful
        // plan; switching banks that progress and this bounded pass reclaims
        // only the still-missing defensive wave.
        self.mobilize_surprise_defense_production(g, pid);
        // This is deliberately after every strategic and delegated production
        // route: either governor may have just selected a Settler, but a city
        // whose observed Loyalty clock expires before it can use that Settler
        // must bank the queue for a stabilizing build instead.
        self.redirect_loyalty_endangered_settler_queues(g, pid, plan);
    }

    fn hand_queues_to_the_defense(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        war: &WarQueues,
        before: &QueuesBefore,
        continents_shooter: Option<(u32, Item)>,
    ) {
        // The first defense handoff (`hold_the_war_queues`) must run before
        // diplomacy so an offered peace cannot erase the active-war evidence
        // it needs. Every production route runs after that handoff, however,
        // and can replace the same city's wall or defender in the same turn.
        // Re-run the selector for any newly observed threat, then restore the
        // exact already-confirmed defense after those writers and after the
        // final queue rescue, so a city cannot finish the turn on a campus,
        // project, or unrelated unit.
        self.redirect_unsafe_city_queue_for_defense(g, pid, plan.threatened_city);
        self.reapply_confirmed_defense_queue(g, pid, war.confirmed_defense.as_ref());
        self.restore_wall_breaker_queues(
            g,
            pid,
            plan,
            &war.wall_breakers,
            war.confirmed_defense.as_ref(),
        );
        // `threatened-capital-trains-its-shooters`: the original capital's
        // shooter or walls while an enemy at war stands at its door, after
        // every writer above, the wall-breaker restore included. Exact no-op
        // while the gene is off. See
        // `advanced/threatened_capital_trains_its_shooters.rs`.
        self.claim_threatened_capital_shooters(g, pid);
        self.claim_native_continents_shooter(g, pid, continents_shooter);
        self.reapply_confirmed_defense_queue(g, pid, war.frontier_wall.as_ref());
        // A governor may have repriced the confirmed short defender as
        // ordinary work. Keep the native emergency queue through that pass.
        self.reapply_confirmed_defense_queue(g, pid, before.breach_defender.as_ref());
        self.reapply_confirmed_defense_queue(g, pid, before.breach_capital_defender.as_ref());
        // See `last_civ_standing`: a final war has the last word on a queue.
        self.final_war_has_the_last_word(g, pid, plan);
    }

    // ---- once every queue stands

    fn spend_what_is_left(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        lane: Lane,
        defense: DefensePurchase,
        acropolis_site: Option<culture_theater_first::CultureSiteReservation>,
    ) {
        // A delegating lane has already spent through the baseline governor.
        if lane.target.is_some() && !lane.delegating && defense != DefensePurchase::Surprise {
            let counts = self.counts(g, pid);
            let cities = g.player_city_ids(pid);
            // `threatened-city-reserve`: the baseline buyer is the one that
            // actually spends on the live seat (its wartime reserve is
            // 40 + 10 a city); hand it the same floor for this call only.
            let floor = self.threatened_city_gold_floor(g, pid, plan);
            self.base.reserve_floor = self.purchase_upkeep_floor(g, pid, floor);
            self.base.spend_gold(
                g,
                pid,
                &cities,
                counts.settlers,
                counts.builders,
                counts.traders,
                counts.military,
                counts.melee,
                counts.ranged,
            );
            self.base.reserve_floor = 0.0;
        }
        self.base.civil_purchases_held = false;
        Self::release_culture_acropolis_site(g, acropolis_site);
    }

    fn move_the_units(&mut self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if self.victory_planning {
            self.advanced_command_actions(g, pid, plan);
        }
        self.upgrade_units_preserving_air_wing(g, pid);
        self.advanced_units(g, pid, plan);
        // `commitment-owner-acts`: the owners the unit pass left standing with
        // movement and an open decision act on it now, or the decision is
        // released with its reason. Exact no-op while the gene is off. See
        // `advanced/commitments.rs`.
        self.commitment_owners_act(g, pid);
        // Nobody stays on contaminated ground who can walk off it. See
        // `advanced/leave_the_fallout.rs`.
        self.leave_the_fallout(g, pid);
        // Observes only: see `advanced/last_orders.rs`.
        self.close_unit_orders(g, pid);
        // ★★ THE PLANNING BOARD TOOK A CITY THE HOST DID NOT. Domination pair
        // seed 37140004, turn 162: the wing's opening sorties and a cavalry
        // blow captured and razed Gisborne on this seat's own board, this
        // re-read found the objective gone and moved the wing to Hastings,
        // and the real Gisborne stood at 76 of 200 behind fallen walls the
        // next turn with nobody coming. `air-surge-2` reads the wing's
        // lifecycle only from observed boards: the next frame's (or turn's)
        // `maintain_air_surge` sees a capture that really happened.
        if !self.air_surge_2 {
            self.maintain_air_surge(g, pid);
        }
        self.resolve_city_dispositions(g, pid, plan.strategy);
        // The last reading of the turn: what became of every decision, with
        // `Unit::acted` still saying what each unit did. Observes only.
        self.reconcile_commitments(g, pid);
    }

    fn settle_the_last_heads(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        openings: Openings,
    ) {
        // `diplo-seat-statue-is-the-finisher`: the last production writer. A
        // finishing wonder at its last turn waits for the points that win, or
        // takes its queue the turn they are there. Exact no-op while the gene
        // is off. See `advanced/diplo_wonder_claim.rs`.
        // `statue-outranks-the-lost-race`: while our space race trails, the
        // Statue of Liberty takes back the head the space writers above took.
        // Before the finisher, which keeps the last word on a held Statue.
        // Exact no-op while the gene is off.
        self.statue_outranks_the_lost_race(g, pid, plan);
        self.hold_the_diplo_finisher(g, pid);
        // A calibrated rival chair (`gene_screen --rivals firaxis-faithful`)
        // leaves the Statue of Liberty to others, after every writer that
        // could have put it at a head. Exact no-op for every other seat.
        self.rival_leaves_the_statue(g, pid);
        // `districts-price-the-improvement`: a fresh District on a Farm,
        // Mine or bonus resource moves to a clean site before the turn ends.
        self.resite_bulldozing_districts(g, pid);
        // All cities share the Horse stockpile. Let a threatened city's
        // confirmed defender and the live upgrades commit theirs before
        // diverting a quiet city's routine development to the first Keshig.
        self.claim_native_duel_first_keshig(g, pid, plan, &openings.first_keshig_queues);
        // Keep the native first Campus from becoming a speculative movement
        // objective. The final queue and the projected post-movement screen
        // still have to qualify, so the claim cannot displace a defender.
        self.claim_screened_first_campus(g, pid, plan, openings.screened_first_campus);
    }

    fn close_the_turn(
        &mut self,
        g: &mut Game,
        pid: usize,
        reviews: HostReviews,
        early_walls: Option<duel_grows_first_then_guards::HeldWalls>,
    ) {
        if let Some(review) = reviews.builder {
            self.finish_host_builder_review(g, pid, review);
        }
        if let Some(review) = reviews.upkeep {
            self.finish_host_upkeep_review(g, pid, review);
        }
        if let Some(review) = reviews.campus {
            self.finish_host_campus_review(g, pid, review);
        }
        // Compare the route income against the actual outgoing deck,
        // including any stronger Campus card that just earned its seat.
        self.compare_route_income(g, pid);
        // `outgunned-seat-opens-armed`: the opening's four Archers, after every
        // other writer of the queues. Exact no-op with the gene off.
        self.claim_opening_archer(g, pid, &reviews.opening_finishes);
        // `duel-grows-first-then-guards`: the Colosseum's three builds, and
        // the end of the turn's hold on Walls. No-op with the gene off.
        self.claim_the_colosseum(g, pid);
        Self::release_the_early_walls(g, early_walls);
        if self.early_prod_ranker.is_some()
            || self.mid_late_prod_ranker.is_some()
            || self.forced_early_prod.is_some()
        {
            self.reassert_early_prod_override(g, pid);
        }
        self.review_queue_production_cards(g, pid);
        // `fresh-war-holds-the-home`: the majors at peace with us once our
        // own declarations are made. Exact no-op with the gene off.
        self.note_fresh_war_peace(g, pid);
        if g.winner.is_none() && g.current == pid {
            if self.timed_turn_orders_on(g) && self.learns.is_none() {
                self.finish_tournament_ballots(g, pid);
            }
            g.fortify_idle_soldiers(pid);
            let _ = g.apply(pid, &Action::EndTurn);
        }
        self.battlefront_frame = None;
    }

    pub(super) fn defer_early_science_library_buy(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        self.large_no_barbarians_planning_game(g)
            && self.active_victory_target(g) == Some(VictoryTarget::Science)
            && plan.strategy == GrandStrategy::Expansion
            && g.player_city_ids(pid).len() < 5
    }
}

#[cfg(test)]
mod science_research_reservation_tests {
    use super::*;

    #[test]
    fn specialized_science_reserves_campus_buildings_on_large_nobarb_below_desired_cities() {
        let mut g = Game::new_full(6, 74, 46, 914_501, 250, 0, false);
        g.barb_pid = None;
        g.game_speed = crate::setup::GameSpeed::Online;
        g.turn = 110;
        g.victory_conditions.science = true;
        g.players[0].techs.insert(crate::name!("writing"));
        g.players[0].techs.insert(crate::name!("education"));
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
        }
        let mut cids = Vec::new();
        for idx in 0..6 {
            let cid = g.found_city_for(0, (6 + idx * 6, 12), None);
            let city = g.cities.get_mut(&cid).unwrap();
            city.pop = 7;
            city.queue.clear();
            cids.push(cid);
        }
        crate::game::install_test_district(&mut g, cids[0], "campus");
        g.cities
            .get_mut(&cids[0])
            .unwrap()
            .buildings
            .push(crate::name!("library"));
        g.board_written();

        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        let plan = StrategicPlan {
            strategy: GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 13,
            assessed_turn: g.turn,
        };
        let lane = Lane {
            target: Some(VictoryTarget::Science),
            specialized: true,
            delegating: false,
        };
        let war = WarQueues {
            confirmed_defense: None,
            frontier_wall: None,
            wall_breakers: Vec::new(),
        };
        ai.reserve_queues_for_the_plan(&mut g, 0, &plan, lane, &war);
        assert_eq!(
            g.cities[&cids[0]].queue.first(),
            Some(&Item::Building {
                building: crate::name!("university"),
            }),
            "specialized Science must reserve University even below 13 desired_cities pre-Rocketry"
        );

        // Library Gold deferral holds only below 5 cities during Expansion and
        // stays off on Barbarian boards and frozen rivals.
        let exp_plan = StrategicPlan {
            strategy: GrandStrategy::Expansion,
            ..plan
        };
        assert!(!ai.defer_early_science_library_buy(&g, 0, &exp_plan));
        for cid in cids.drain(4..) {
            g.cities.remove(&cid);
        }
        assert!(ai.defer_early_science_library_buy(&g, 0, &exp_plan));
        let mut barb_g = g.clone();
        barb_g.barb_pid = Some(99);
        assert!(!ai.defer_early_science_library_buy(&barb_g, 0, &exp_plan));
        let mut frozen = ai;
        frozen.set_rival_rules_frozen();
        assert!(!frozen.defer_early_science_library_buy(&g, 0, &exp_plan));
    }
}
