//! Which civic to adopt next.
//!
//! [`AdvancedAi::civic_to_adopt`] gives the slot to the first goal that wants
//! it ([`AdvancedAi::forced_civic`]) and takes the next step toward it; with
//! no goal it takes the civic worth most to the plan. A new goal is a rung at
//! its place in the ladder.

use super::*;

impl AdvancedAi {
    /// The civic to start now that the slot is free, or `None` when nothing is
    /// on offer.
    pub(super) fn civic_to_adopt(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<Name> {
        let _memo = g.query_memo();
        let mut available = g.available_civics(pid);
        available.retain(|civic| Self::host_offers_civic(g, pid, *civic));
        let goal = self.forced_civic(g, pid, plan, &available);
        // Refine only the route already selected by the civic ladder.
        // A unit, defense or victory goal of its own keeps the slot.
        let goal = self.band_defense_civic(g, pid, goal, &available).or(goal);
        let step = goal.and_then(|goal| {
            let steps = available
                .iter()
                .copied()
                .filter(|civic| self.civic_leads_to(g, civic, goal));
            self.next_step(g, pid, plan.strategy, steps.collect(), false)
        });
        // `science-road-earns-its-eurekas`: a civic step that is a near
        // road technology's Eureka goes first on a Science seat. See
        // `advanced/science_road_eurekas.rs`.
        let step = self.science_road_civic_first(g, pid, &available, step, goal);
        let goal = goal.filter(|_| step.is_some());
        let values: Vec<(Name, f64)> = match step {
            Some(_) => Vec::new(),
            None => available
                .iter()
                .map(|&civic| (civic, self.civic_value(g, pid, &civic, plan.strategy)))
                .collect(),
        };
        let first = step.or_else(|| most_valuable(&values))?;
        // `civic-awaits-its-inspiration`: a civic that would finish before
        // its near inspiration lands gives way. See
        // `advanced/civic_inspiration_wait.rs`.
        // `culture-road-earns-its-inspirations` orders the beeline in its
        // place on a Culture seat. See `advanced/culture_road_inspirations.rs`.
        let instead = match goal.filter(|_| self.culture_road_active(g)) {
            Some(goal) => self.culture_road_pick(g, pid, &available, &first, goal, plan.strategy),
            None => self.civic_awaits_its_inspiration_pick(
                g,
                pid,
                &available,
                &first,
                goal,
                plan.strategy,
            ),
        };
        let civic = instead.unwrap_or(first);
        if self.journal().wants(crate::reasoning::Level::Decision) {
            let why = match goal {
                Some(goal) => self.beeline_reason(goal, self.decision_objective(plan.strategy)),
                None => worth_reason(&values, civic, plan.strategy),
            };
            think!(self.journal(), Research, Decision, "Adopting the {} civic", plain(&civic);
                   "{why}");
        }
        Some(civic)
    }

    /// The ladder: the first goal that wants the slot.
    fn forced_civic(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        available: &[Name],
    ) -> Option<&'static str> {
        let religion = self.religion_seat_civic_goal(g, pid);
        // `byzantium-plays-its-lane`: false with the gene on.
        let basil_kit = self.basil_kit(g, pid);
        // An assigned Religion seat needs Temples now, even though
        // Theology also belongs to the Tagma's longer Divine Right road.
        // Its other branch spent Byzantium t52-t71 on Games and
        // Recreation and Defensive Tactics in t8-20261126T101919Z.
        let tagma_waits_for_theology = basil_kit && religion == Some("theology");
        if basil_kit
            && !tagma_waits_for_theology
            && !g.players[pid]
                .civics
                .contains(&crate::name!("divine_right"))
        {
            return Some("divine_right");
        }
        self.opening_civic(g, pid)
            .or_else(|| self.tourism_civic(g, pid, plan))
            // `statue-civic-skips-the-tier-two-wait`: an assigned
            // Diplomatic seat's Civil Engineering, the Statue of
            // Liberty's civic, ahead of the decisive window's unit
            // civics. See `advanced/statue_civic_skips_the_tier_two_wait.rs`.
            .or_else(|| self.statue_civic_outranks_the_window(g, pid))
            // `decisive-window`: a civic-gated window unit (the Samurai's
            // Feudalism, the Tagma's Divine Right, the Winged Hussar's
            // Mercantilism). See `advanced/decisive_window.rs`.
            .or_else(|| {
                let unit_civic = self.decisive_window_civic_goal(g, pid, plan)?.as_str();
                Some(match unit_civic {
                    "divine_right" if tagma_waits_for_theology => "theology",
                    _ => unit_civic,
                })
            })
            .or_else(|| self.domination_upgrade_civic_goal(g, pid))
            .or_else(|| self.timing_push_civic_goal(g, pid))
            .or_else(|| self.civic_before_the_next_government(g, pid, plan, religion, available))
            .or_else(|| self.serfdom_wave_civic_goal(g, pid, plan, available))
            .or_else(|| self.science_feudalism_goal(g, pid, plan, available))
            .or_else(|| self.government_ladder_goal(g, pid, self.decision_objective(plan.strategy)))
            .or_else(|| self.lane_civic(g, pid, plan))
    }

    /// What even the first government waits for, that government, and the
    /// points a victory still needs.
    fn opening_civic(&self, g: &Game, pid: usize) -> Option<&'static str> {
        if let Some(civic) = BasicAi::live_great_person_civic_goal(g, pid) {
            return Some(Name::new(&civic).as_str());
        }
        // See `advanced/culture_drama_first.rs`. No-ops with both genes off.
        if self.culture_drama_before_government(g, pid) {
            return Some("drama_poetry");
        }
        // A victory beeline cannot usefully precede the government's
        // policy capacity. Science formerly aimed at Space Race from turn
        // one, letting Games and Drama delay Political Philosophy while
        // the empire needed Colonization. Secure the first government,
        // then resume the victory lane.
        if self.wide_map_capacity
            && !g.players[pid]
                .civics
                .contains(&crate::name!("political_philosophy"))
        {
            return Some("political_philosophy");
        }
        if self.culture_drama_after_government(g, pid) {
            return Some("drama_poetry");
        }
        // See `advanced/league_colosseum.rs`.
        if self.colosseum_wants_its_civic(g, pid) {
            return Some("games_recreation");
        }
        // `diplo-match-point-beelines-the-points`: the civic's point,
        // whatever the plan reads -- ahead of the war civics and the
        // government ladder. Live Immortal civvis-20261030T190332Z
        // stood on 18 of 20 from t172, its civic slot on
        // `government_ladder_goal`'s Corporate Libertarianism, and lost
        // to Technology at t175. Exact no-op while the gene is off.
        self.diplo_match_point_civic(g, pid)
    }

    /// The tourism unlocks a Culture seat takes ahead of its next government.
    fn tourism_civic(&self, g: &Game, pid: usize, plan: &StrategicPlan) -> Option<&'static str> {
        // `culture-road-takes-the-unique-first`: the civic that unlocks
        // the seat's own largest Culture source (Sweden's Open-Air
        // Museum at Nationalism) ahead of the museum unlock and the
        // Cold War goal. See `advanced/culture_unique_first.rs`.
        // No-op with the gene off.
        if let Some(civic) = self.unique_first_goal(g, pid) {
            return Some(civic);
        }
        let culture_lane =
            self.decision_objective(plan.strategy) == GrandStrategy::Culture && !self.lane_lost;
        let culture_plan = plan.strategy == GrandStrategy::Culture;
        // Put an already-built museum to work before buying more
        // government capacity. Recovery keeps the normal ladder.
        if culture_lane && culture_plan {
            if let Some(civic) = self.culture_museum_unlock_goal(g, pid) {
                return Some(civic);
            }
        }
        // The active Culture plan needs its Faith-to-tourism unlocks.
        // A later government's cheapest path can postpone Conservation
        // and take Professional Sports before Cold War.
        // An assigned Culture lane keeps this priority through a
        // temporary counterplan once it has six policy slots. Native
        // 040449Z reached 121 Faith/turn but lost at 179 without Cold
        // War after researching Class Struggle and then Suffrage.
        // See `advanced/cold_war_before_conservation.rs`. No-op with
        // the gene off.
        if let Some(civic) = self.cold_war_first_goal(g, pid) {
            return Some(civic);
        }
        let holds_through_a_counterplan = || {
            let slots = g.gov_slots(pid);
            self.active_victory_target(g) == Some(VictoryTarget::Culture)
                && slots.military + slots.economic + slots.diplomatic + slots.wildcard >= 6
        };
        if self.culture_cold_war_window
            && culture_lane
            && (culture_plan || holds_through_a_counterplan())
        {
            return self.culture_civic_goal(g, pid).filter(|civic| {
                matches!(*civic, "conservation" | "cold_war")
                    || (self.plays_planning_rules()
                        && !Self::rock_bands_unlock_at_cold_war(g)
                        && matches!(*civic, "capitalism" | "space_race"))
            });
        }
        None
    }

    /// Rome could start Space Race on turn 121 of Series 5 Game 15.
    /// Sweden already had 89/120 visitors. Sports and Rapid Deployment
    /// took seven turns before Rome even started unlocking Music Censorship.
    /// Recovery was already pursuing Synthetic Technocracy. Move one
    /// of its required steps ahead of the others without adding a civic.
    fn band_defense_civic(
        &self,
        g: &Game,
        pid: usize,
        goal: Option<&str>,
        available: &[Name],
    ) -> Option<&'static str> {
        use super::super::culture_strategy::CULTURE_ATOMIC_CENSORSHIP_PRESSURE;
        if goal != Some("synthetic_technocracy")
            || !self.civic_leads_to(g, "space_race", "synthetic_technocracy")
            || !available.contains(&crate::name!("space_race"))
            || !g.base_ruleset.uses_bbg()
            || !self.large_no_barbarians_planning_game(g)
            || g.world_era < 4
        {
            return None;
        }
        let slots = g.gov_slots(pid);
        if slots.military + slots.economic + slots.diplomatic + slots.wildcard < 8 {
            return None;
        }
        // A missing finish estimate can cap pressure at 50 even with a
        // large visitor count. Use the public count for the card threshold
        // and require the existing runaway warning for this same rival.
        let ours = g.domestic_tourists(pid);
        g.players
            .iter()
            .any(|rival| {
                let id = rival.id;
                g.observed_culture_target(id).is_some_and(|target| {
                    10 * ours >= 9 * (target - 1)
                        && 100 * g.foreign_tourists(id)
                            >= i64::from(CULTURE_ATOMIC_CENSORSHIP_PRESSURE) * target
                        && self.runaway_culture_trade_threat(g, pid, id)
                })
            })
            .then_some("space_race")
    }

    /// Unlocks worth more now than the next government's policy slots.
    fn civic_before_the_next_government(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        religion: Option<&'static str>,
        available: &[Name],
    ) -> Option<&'static str> {
        let objective = self.decision_objective(plan.strategy);
        // The first Rock Band is already funded and Cold War is
        // available now. No reason to finish a later government
        // before opening the tour; keep the window goals above it.
        self.funded_cold_war_goal(g, pid, plan, available)
            // `cold-war-then-heritage`: after Cold War, Conservation and
            // then Cultural Heritage, below the emergency and window goals
            // above and ahead of the government ladder and the culture
            // list. See `advanced/cold_war_then_heritage.rs`. No-op with
            // the gene off.
            .or_else(|| self.cold_war_then_heritage_pick(g, pid))
            // Filled museums can use this tourism card now; eight slots
            // already provide room for it. Keep emergency and unit-window
            // goals above this, and return to the ladder after the unlock.
            .or_else(|| {
                (objective == GrandStrategy::Culture)
                    .then(|| self.culture_heritage_unlock_goal(g, pid))
                    .flatten()
            })
            // The Apostle treatment reaches Theology before a later
            // government's prerequisites; its separate later-civic gene
            // continues to Reformed Church. See `religion_seat_reformed_church`.
            .or(religion)
            // `diplo-seat-statue-civic-first`: Civil Engineering, the
            // Statue of Liberty's civic, ahead of the government ladder
            // that took it last. See `advanced/diplo_statue_harbor.rs`.
            // No-op with the gene off.
            .or_else(|| self.diplo_statue_civic_goal(g, pid))
            .or_else(|| self.native_heritage_civic(g, pid, plan, available))
            // Route optional `the_enlightenment` on Science seats once
            // >= 3 Campus cities qualify (`adj >= 4` or `pop >= 13`) and
            // early survival / tier-2 government are secured, without
            // delaying an immediately available Ideology or Class Struggle.
            .or_else(|| self.science_enlightenment_civic_goal(g, pid, objective, plan, available))
            // Once Communism (`class_struggle` / tier-3) is owned on a Science
            // seat, finish `cold_war` -> `space_race` (Integrated Space Cell +
            // Music Censorship) before tier-4 government filler.
            .or_else(|| self.science_space_race_civic_goal(g, pid, objective, plan))
            // Once `space_race` and a tier-3 government are owned on a Science
            // seat, finish the `rapid_deployment` -> `globalization` branch of
            // `synthetic_technocracy`'s prerequisites first (International Space
            // Agency +5% Science/Suzerain, Ecommerce +2 Prod/route, Robotics
            // 40% Eureka) without adding a single civic to the tier-4 road.
            .or_else(|| self.science_globalization_before_tier4(g, pid, objective, plan))
            // Prioritize Cultural Heritage and Environmentalism ahead of
            // tier-4 government filler once Cold War and a tier-3 government
            // are held on a Culture seat.
            .or_else(|| self.culture_post_cold_war_tourism_civic(g, pid, objective, plan))
    }

    /// Take the `rapid_deployment` -> `globalization` half of tier-4
    /// `synthetic_technocracy`'s prerequisite DAG first once `space_race` and
    /// a tier-3 government are owned on a Science seat. Because `globalization`
    /// is itself a prerequisite of `synthetic_technocracy`, ordering it before
    /// `professional_sports` -> `social_media` never delays tier-4 while
    /// unlocking `international_space_agency` (+5% Science per City-State
    /// Suzerain), `ecommerce` (+2 Production / +5 Gold per Trade Route), and
    /// the 40% `robotics` Eureka earlier.
    fn science_globalization_before_tier4(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
        plan: &StrategicPlan,
    ) -> Option<&'static str> {
        if !self.plays_planning_rules() || self.base.minor || self.base.barb || self.lane_lost {
            return None;
        }
        let science_seat = objective == GrandStrategy::Science
            || (self.victory_target == Some(VictoryTarget::Science) && !self.lane_lost);
        let player = &g.players[pid];
        if !science_seat
            || plan.strategy == GrandStrategy::Recovery
            || plan.threatened_city.is_some()
            || !player.civics.contains(&crate::name!("space_race"))
            || player.civics.contains(&crate::name!("globalization"))
            || !g.rules.civics.contains_key("globalization")
        {
            return None;
        }
        let slots = g.gov_slots(pid);
        let has_tier3 = player.civics.contains(&crate::name!("class_struggle"))
            || slots.military + slots.economic + slots.diplomatic + slots.wildcard >= 8;
        has_tier3.then_some("globalization")
    }

    /// Science civic beeline: `space_race`, then (under planning rules)
    /// `globalization` (`international_space_agency`, `ecommerce`, and the
    /// `robotics` Eureka), then `synthetic_technocracy` (+30% Space Project
    /// Production, +3 Power in all cities, 10 policy slots), and finally
    /// `exodus_imperative` (`future_victory_science`) once visible on the
    /// Future Civic Tree.
    ///
    /// Live confirmation (`rhai5-ffa-20261227T140851Z` seat 5, turns 195-199):
    /// stopping the Science lane beeline at `space_race` while past the 50%
    /// `government_ladder_goal` window left Khmer backfilling Ancient/Medieval
    /// filler (`military_tradition`, `military_training`, `reformed_church`,
    /// `mercenaries`, `exploration`) for five straight turns during the Space
    /// Race instead of advancing to `globalization` and `synthetic_technocracy`.
    fn science_lane_civic_goal(&self, g: &Game, pid: usize) -> Option<&'static str> {
        let player = &g.players[pid];
        if !player.civics.contains(&crate::name!("space_race")) {
            return Some("space_race");
        }
        if !self.plays_planning_rules() || self.base.minor || self.base.barb {
            return None;
        }
        if !player.civics.contains(&crate::name!("globalization"))
            && g.rules.civics.contains_key("globalization")
        {
            return Some("globalization");
        }
        if !player
            .civics
            .contains(&crate::name!("synthetic_technocracy"))
            && g.rules.civics.contains_key("synthetic_technocracy")
        {
            return Some("synthetic_technocracy");
        }
        if !player.civics.contains(&crate::name!("exodus_imperative"))
            && g.rules.civics.contains_key("exodus_imperative")
            && g.available_civics(pid)
                .iter()
                .any(|civic| self.civic_leads_to(g, civic, "exodus_imperative"))
        {
            return Some("exodus_imperative");
        }
        None
    }

    /// The lane's own beeline.
    fn lane_civic(&self, g: &Game, pid: usize, plan: &StrategicPlan) -> Option<&'static str> {
        // See `lane_release_when_hopeless`: a lane that cannot be won
        // does not get to spend the rest of the game's civics on its
        // own beeline. The live King seat took "the cheapest step
        // toward global warming mitigation" for every civic from turn
        // 107 to turn 229 while its diplomatic race stood at 2 points
        // against 19 -- a path that crosses no government civic at
        // all, and never arrived. Released, `civic_value`'s argmax
        // takes the slot back.
        if self.lane_lost {
            return None;
        }
        let end = match self.decision_objective(plan.strategy) {
            GrandStrategy::Culture => return self.culture_civic_goal(g, pid),
            GrandStrategy::Science => return self.science_lane_civic_goal(g, pid),
            GrandStrategy::Diplomacy => "global_warming_mitigation",
            GrandStrategy::Religion => "theology",
            _ => return None,
        };
        (!g.players[pid].civics.contains(&Name::new(end))).then_some(end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grant_civic_ancestors(g: &mut Game, target: &str) {
        let mut stack = vec![Name::new(target)];
        while let Some(civic) = stack.pop() {
            if g.players[0].civics.insert(civic) {
                if let Some(spec) = g.rules.civics.get(civic) {
                    for req in &spec.requires {
                        stack.push(Name::new(req));
                    }
                }
            }
        }
    }

    fn late_science_board() -> (Game, StrategicPlan) {
        let (mut g, _) = crate::ai::industrial_zones::tests::producer_empire("SCIEND", 91_374, 3);
        g.current = 0;
        g.turn = 195;
        g.max_turns = 330;
        g.world_era = 6;
        g.players[0].government = Some("communism".to_string());
        // Own the exact prerequisite chains through `space_race` and
        // `class_struggle`, leaving optional Ancient/Medieval/Renaissance
        // filler (`military_tradition`, `reformed_church`, etc.) unowned
        // (matching Live Game 5 seat 5 at turn 195).
        grant_civic_ancestors(&mut g, "space_race");
        grant_civic_ancestors(&mut g, "class_struggle");
        let plan = StrategicPlan {
            strategy: GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        (g, plan)
    }

    #[test]
    fn a_leading_defender_takes_the_offered_band_defense_before_government_filler() {
        let mut options = crate::game::GameOptions::new(6, 76, 48, 15_121, 250, 0);
        options.barbarians = false;
        options.base_ruleset = crate::setup::BaseRuleset::Bbg;
        let mut g = Game::new_with(options);
        g.turn = 121;
        g.world_era = 5;
        g.record_contact(0, 1);
        g.players[0].government = Some("communism".to_string());
        grant_civic_ancestors(&mut g, "class_struggle");
        grant_civic_ancestors(&mut g, "cold_war");
        let stats = std::sync::Arc::make_mut(&mut g.observed_public_empire_stats);
        stats.entry(0).or_default().domestic_tourists = Some(118);
        let rival = stats.entry(1).or_default();
        rival.domestic_tourists = Some(252);
        rival.foreign_tourists = Some(89);
        rival.culture_tourists_required = Some(120);
        rival.culture_turns_to_victory = Some(-1.0);
        std::sync::Arc::make_mut(&mut g.observed_tourism_per_turn).insert(1, 1101.0);
        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        ai.enable_culture_reads_the_engine_clock();
        let plan = StrategicPlan {
            strategy: GrandStrategy::Recovery,
            target_player: Some(1),
            target_city: None,
            threatened_city: Some(1),
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        let space = crate::name!("space_race");
        let goal = Some("synthetic_technocracy");
        assert_eq!(ai.civic_to_adopt(&g, 0, &plan), Some(space));
        assert_eq!(
            ai.band_defense_civic(&g, 0, goal, &[space]),
            Some("space_race")
        );
        assert_eq!(ai.band_defense_civic(&g, 0, goal, &[]), None);
        for change in [
            |g: &mut Game| g.barb_pid = Some(5),
            |g: &mut Game| g.victory_conditions.culture = false,
            |g: &mut Game| g.base_ruleset = crate::setup::BaseRuleset::Civ6,
            |g: &mut Game| g.players[0].government = None,
            |g: &mut Game| {
                std::sync::Arc::make_mut(&mut g.observed_public_empire_stats)
                    .get_mut(&0)
                    .unwrap()
                    .domestic_tourists = Some(80);
            },
            |g: &mut Game| {
                std::sync::Arc::make_mut(&mut g.observed_public_empire_stats)
                    .get_mut(&1)
                    .unwrap()
                    .foreign_tourists = Some(71);
            },
            |g: &mut Game| {
                std::sync::Arc::make_mut(&mut g.observed_tourism_per_turn).remove(&1);
            },
        ] {
            let mut copy = g.clone();
            change(&mut copy);
            assert_eq!(ai.band_defense_civic(&copy, 0, goal, &[space]), None);
        }
        for urgent in [None, Some("mobilization"), Some("rapid_deployment")] {
            assert_eq!(ai.band_defense_civic(&g, 0, urgent, &[space]), None);
        }
        ai.set_rival_rules_frozen();
        assert_eq!(ai.band_defense_civic(&g, 0, goal, &[space]), None);
    }

    #[test]
    fn science_continues_past_space_race_to_globalization_and_synthetic_technocracy() {
        let (mut g, plan) = late_science_board();
        let ai = AdvancedAi::targeting(VictoryTarget::Science);

        // Past the 50% government-ladder window (t195/330), `space_race` is owned:
        // advance `rapid_deployment` -> `globalization` instead of Ancient filler.
        assert_eq!(
            ai.civic_to_adopt(&g, 0, &plan),
            Some(crate::name!("rapid_deployment"))
        );

        g.players[0].civics.insert(crate::name!("rapid_deployment"));
        assert_eq!(
            ai.civic_to_adopt(&g, 0, &plan),
            Some(crate::name!("globalization"))
        );

        // Once `globalization` is owned, advance to tier-4 `synthetic_technocracy`
        // via `professional_sports` -> `social_media` -> `synthetic_technocracy`.
        g.players[0].civics.insert(crate::name!("globalization"));
        assert_eq!(
            ai.civic_to_adopt(&g, 0, &plan),
            Some(crate::name!("professional_sports"))
        );
        g.players[0]
            .civics
            .insert(crate::name!("professional_sports"));
        assert_eq!(
            ai.civic_to_adopt(&g, 0, &plan),
            Some(crate::name!("social_media"))
        );
        g.players[0].civics.insert(crate::name!("social_media"));
        assert_eq!(
            ai.civic_to_adopt(&g, 0, &plan),
            Some(crate::name!("synthetic_technocracy"))
        );

        // Once `synthetic_technocracy` is owned and `exodus_imperative` is open,
        // route along its (potentially shuffled Future-era) prerequisite path.
        g.players[0]
            .civics
            .insert(crate::name!("synthetic_technocracy"));
        assert_eq!(ai.science_lane_civic_goal(&g, 0), Some("exodus_imperative"));
        let next = ai
            .civic_to_adopt(&g, 0, &plan)
            .expect("should pick a step toward exodus_imperative");
        assert!(
            ai.civic_leads_to(&g, &next, "exodus_imperative"),
            "expected step leading to exodus_imperative, got {next}"
        );
    }

    #[test]
    fn globalization_leads_synthetic_technocracy_even_within_ladder_window() {
        let (mut g, mut plan) = late_science_board();
        g.turn = 140;
        plan.assessed_turn = g.turn;
        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        ai.enable_government_ladder_2();

        // Even while `government_ladder_goal` is still active (< 50% clock),
        // take `rapid_deployment` -> `globalization` ahead of `professional_sports`.
        assert_eq!(
            ai.civic_to_adopt(&g, 0, &plan),
            Some(crate::name!("rapid_deployment"))
        );
    }

    #[test]
    fn legacy_ai_and_recovery_stand_down_post_space_race_routing() {
        let (g, mut plan) = late_science_board();
        let legacy = AdvancedAi::legacy();
        assert_eq!(legacy.lane_civic(&g, 0, &plan), None);
        assert_eq!(
            legacy.science_globalization_before_tier4(&g, 0, GrandStrategy::Science, &plan),
            None
        );

        let ai = AdvancedAi::targeting(VictoryTarget::Science);
        plan.strategy = GrandStrategy::Recovery;
        assert_eq!(
            ai.science_globalization_before_tier4(&g, 0, GrandStrategy::Science, &plan),
            None
        );
    }
}
