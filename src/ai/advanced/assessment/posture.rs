//! Which grand strategy the plan follows, and the reason it gives.

use super::*;

/// The reasons a later step acts on, beside printing them.
const COUNTERING: &str = "countering a rival close to winning";
const COUNTERING_FIRST: &str = "countering a rival close to winning, ahead of the lane";
const TAKING_THE_PAYING_CITY: &str = "a neighbour's open city pays more points than the queues";

/// Mature city core at which a Domination seat with a real military edge exits
/// Expansion into Conquest on large maps instead of waiting until turn 125.
const DOMINATION_MATURE_CORE_CITIES: usize = 6;

/// Civilizations at the table from which a threatened city no longer turns the
/// whole empire to defence.
const LARGE_TABLE_PLAYERS: usize = 8;

impl Posture {
    /// Whether the plan answers a rival about to win.
    fn counters_a_rival(&self) -> bool {
        matches!(self.because, COUNTERING | COUNTERING_FIRST)
    }

    /// Whether `score-seat-takes-what-pays` chose the plan.
    pub(super) fn takes_the_paying_city(&self) -> bool {
        self.strategy == GrandStrategy::Conquest && self.because == TAKING_THE_PAYING_CITY
    }
}

impl AdvancedAi {
    /// What may claim the plan ahead of the lane.
    pub(super) fn claims<'g>(&self, g: &'g Game, pid: usize, field: &Field) -> Claims<'g> {
        let basil_tagma_timing = self.basil_kit(g, pid)
            && (g.players[pid].religion.is_some()
                || g.players[pid]
                    .civics
                    .contains(&crate::name!("divine_right")));
        // `tagma-timing-needs-the-edge`: the timing also asks for the
        // elective war's power bar against the weakest rival. Unchanged with
        // the gene off. See `advanced/tagma_timing_needs_the_edge.rs`.
        let tagma_timing = self.tagma_timing_with_the_edge(
            basil_tagma_timing,
            field.my_power,
            field.weakest_rival,
        );
        // Target selection needs the same public culture-race totals as
        // victory denial. Build them once for the assessment instead of
        // repeating a whole-world tourism scan for every sort comparison.
        let culture_pressures = self.rival_culture_pressures(g);
        let denial =
            self.actionable_victory_denial_with_culture_pressures(g, pid, &culture_pressures);
        let domination_finish = denial
            .and_then(|(rival, _)| {
                self.domination_finishing_capital_for(g, pid, rival)
                    .map(|city| (rival, city))
            })
            // See `domination_finish_at_war`.
            .or_else(|| self.domination_finish_at_war(g, pid))
            // See `free_city_finish`: the last capital held by a Free City.
            .or_else(|| self.free_city_finish(g, pid));
        Claims {
            tagma_timing,
            culture_pressures,
            denial,
            domination_finish,
            emergency: g.emergency_objective(pid),
            // `score-seat-takes-what-pays`: the open city a Score seat takes
            // because it pays more points per Production than its queues, under
            // the gene's circumstances. `None` with the gene off and off the
            // Score lane. See `advanced/score_takes_what_pays.rs`.
            score_take: self.score_take_pick(g, pid, field.threatened_city.is_some()),
        }
    }

    pub(super) fn posture(
        &self,
        g: &Game,
        pid: usize,
        field: &Field,
        settling: &Settling,
        claims: &Claims,
    ) -> Posture {
        let victory = self.victory_focus(g, pid);
        let (strategy, because) = self.chosen_strategy(g, pid, field, settling, claims, &victory);
        // `losing-war-skips-expansion`: a major war we trail by the power-gap
        // ratio does not hand the plan to Expansion once Recovery goes stale.
        // Unchanged with the gene off. See
        // `advanced/losing_war_skips_expansion.rs`.
        let (strategy, because) = self.losing_war_skips_expansion_for(
            strategy,
            because,
            !field.wartime_majors.is_empty() && !field.raid_only_war,
            field.my_power,
            field.recovery_opponent_power,
        );
        let posture = Posture { strategy, because };
        self.journal_posture(g, field, settling, claims, &victory, &posture);
        posture
    }

    /// Each arm carries the reason it fired. The strings are static and
    /// cost nothing to build; they exist so the spectator's reasoning log
    /// can say which of these tests the empire's whole plan turned on
    /// instead of only naming the strategy that came out.
    fn chosen_strategy(
        &self,
        g: &Game,
        pid: usize,
        field: &Field,
        settling: &Settling,
        claims: &Claims,
        victory: &VictoryFocus,
    ) -> (GrandStrategy, &'static str) {
        use GrandStrategy::*;
        let recovery = self.recovery_reason(g, pid, field, claims);
        // A final war has no later to recover for and no race left to deny:
        // every civilization in it attacks. See `last_civ_standing`.
        if last_civ_standing::fights_the_final_war(g, pid) {
            return (Conquest, "only the last civilization standing wins");
        }
        if let Some(because) = recovery {
            return (Recovery, because);
        }
        if claims.emergency.is_some() {
            return (Conquest, "an emergency objective is standing");
        }
        if claims.tagma_timing {
            return (Conquest, "Tagma timing is live");
        }
        if claims.domination_finish.is_some() {
            return (
                Conquest,
                "the rival's original capital completes Domination before its victory clock",
            );
        }
        // `denial-outranks-expansion`: the same answer the adaptive ladder
        // gives, reached before the lane can say "keep expanding". A
        // rival at match point does not wait for our sixth city.
        if let Some((_, counter)) = claims.denial.filter(|(rival, counter)| {
            self.counter_outranks_the_lane(g, pid, field, claims, *rival, *counter)
        }) {
            return (counter, COUNTERING_FIRST);
        }
        if claims.score_take.is_some() {
            return (Conquest, TAKING_THE_PAYING_CITY);
        }
        match field.active_victory_target {
            Some(target) => self.lane_strategy(g, pid, field, settling, target),
            None => self.adaptive_strategy(g, pid, field, settling, claims, victory),
        }
    }

    /// Why the war at home comes before every campaign, if it does.
    fn recovery_reason(
        &self,
        g: &Game,
        pid: usize,
        field: &Field,
        claims: &Claims,
    ) -> Option<&'static str> {
        let Field {
            my_power,
            recovery_opponent_power,
            threatened_city,
            ..
        } = *field;
        // ⚠ Recovery is documented as "a temporary battlefield posture", and
        // the power gap is the only thing that makes it permanent.
        // A threatened city IS transient — the attacker leaves or the city
        // falls. A power gap against a runaway leader is not: Recovery does not
        // build an army, so `my_power * 1.25 < strongest_rival` stays true
        // precisely because Recovery is what we chose, and it re-fires every
        // assessment for the rest of the game.
        //
        // Measured on `civvis-20260802T205959Z` (Sweden, Settler, small): the
        // journal names this exact arm — "at war and losing ground at home" —
        // **160 times**, matching all 160 Recovery turns. The empire held that
        // posture from t65 to t229, 72% of the game, peaking at 4 cities on t61
        // and holding 1 by t85. It finished with ONE warrior, military 34
        // against the Mapuche's 1354, score 205 against 1324.
        //
        // So the power-gap half is bounded and the threatened-city half is not.
        // Local defence no longer depends on this posture in any case: #930's
        // `besieged_city_item` builds walls or a defender for a city with a
        // raiding party at its gates before the ordinary build order, whatever
        // the grand strategy says.
        //
        // ⚠ The bound is measured against the WAR's age, not the plan's. Keyed
        // on `major_war_since`, it releases Recovery until the war ends rather
        // than re-arming after one assessment. Replayed against the real
        // `civvis-20260802T205959Z`
        // mirror that produced a 1-in-25 duty cycle — recovery 86% -> 81%, with
        // only 5 of 93 assessed turns changed, at t87, t153, t176, t201 and
        // t219, each ~25 turns apart. `major_war_since` is monotone for as long
        // as the war lasts, so a posture that has already been given its turns
        // stays released until the war ends.
        let recovery_is_stale = self.bounded_recovery
            && self.major_war_since.is_some_and(|started| {
                g.turn.saturating_sub(started) >= g.standard_duration(RECOVERY_POSTURE_LIMIT).max(1)
            });
        // A stale Recovery normally gives the planner permission to pursue a
        // different win condition. It must not turn a collapsing major war
        // into an offensive denial the army cannot possibly execute: recent
        // live losses repeatedly held 14--41% of the leader's power at this
        // point. Preserve ordinary terminal counters; this is only the live
        // bridge's already-stale, already-at-war, less-than-half-power case.
        let impossible_denial = self.battlefront_observation
            && recovery_is_stale
            && !field.wartime_majors.is_empty()
            && claims.denial.is_some_and(|(rival, counter)| {
                counter == GrandStrategy::Conquest && my_power * 2.0 < g.military_power(rival)
            });
        // An explicit Science contract must not let a power-gap comparison
        // turn a defensive answer into a permanent empire-wide Recovery
        // posture. The comparison is useful for an adaptive seat, but a
        // targeted seat can remain below a wartime rival for the whole race;
        // only a city-level threat should interrupt its research lane.
        // Under planning rules, non-Domination lanes (Culture, Religion, and
        // adaptive Science/Religion drivers) likewise keep their lane out of
        // empire-wide power-gap Recovery while the war is cold at home (no
        // threatened city, no recent city attack, and no visible enemy military
        // unit within 10 tiles of any owned city).
        let cold_non_domination_war = self.plays_planning_rules()
            && threatened_city.is_none()
            && (matches!(
                field.active_victory_target,
                Some(VictoryTarget::Culture | VictoryTarget::Religion)
            ) || (field.active_victory_target.is_none()
                && (self.science_drive_active() || g.players[pid].religion.is_some())))
            && !self.home_war_contact_within(g, pid, 10, 6);
        let power_gap = my_power * 1.25 < recovery_opponent_power
            && !recovery_is_stale
            && !field.raid_only_war
            && !field.science_targeted()
            && !cold_non_domination_war;
        // `recovery-needs-the-deficit`: a threatened city puts a war into
        // Recovery only while the army is short of
        // `RECOVERY_THREAT_POWER_RATIO` times the strongest opponent; above
        // it the Board's Defend rows answer the threat and the Conquest
        // plan's finishing front, capture opportunities and stale swaps stay
        // on. Live King civvis-20261005T141932Z (game 135) flipped to
        // Recovery at turn 224 at 1848 power against 645, one capital from
        // Domination, and the finishing front fell away. Over October 4-5,
        // Recovery turns at twice the strongest rival's power or more lost a
        // city within 5 turns 4 times in 82, against 110 in 807 under parity.
        let threat_recovery = threatened_city.is_some()
            && !(self.recovery_needs_the_deficit
                && my_power >= RECOVERY_THREAT_POWER_RATIO * recovery_opponent_power.max(1.0));
        // `duel-lead-keeps-the-offensive`: in a two-civilization world the
        // one rival is the whole opposition, so a lead of a quarter keeps a
        // threatened city with the Board's Defend rows instead of pulling the
        // whole war home. `false` with the gene off. See
        // `advanced/duel_lead_keeps_the_offensive.rs`.
        let duel_lead_holds = field.at_war()
            && threat_recovery
            && self.duel_lead_keeps_the_offensive_at(g, pid, my_power, recovery_opponent_power);
        if duel_lead_holds {
            think!(self.journal(), Strategy, Detail,
                   "duel-lead-keeps-the-offensive: the war stays out of Recovery";
                   "a city is threatened, but our power {my_power:.0} is at least {:.2}x the \
                    one rival's {recovery_opponent_power:.0}; the Defend rows answer the threat",
                   duel_lead_keeps_the_offensive::DUEL_LEAD_POWER_RATIO);
        }
        // A Domination seat one capital away from winning (`domination_finish`)
        // keeps Conquest while none of its held original capitals is
        // threatened and it matches or outguns the opponent: the Objective
        // Board's Defend rows answer a peripheral non-capital threat without
        // dropping the winning capital siege.
        let held_capital_threatened = threatened_city
            .is_some_and(|cid| g.cities.get(&cid).is_some_and(|city| city.is_capital));
        let finish_holds_conquest = claims.domination_finish.is_some()
            && !held_capital_threatened
            && my_power >= recovery_opponent_power;
        let threat_recovery = threat_recovery && !duel_lead_holds && !finish_holds_conquest;
        if field.at_war()
            && (threat_recovery || power_gap)
            && !self.large_table_keeps_the_plan(g)
        {
            return Some("at war and losing ground at home");
        }
        impossible_denial.then_some("holding the line before an impossible counter-campaign")
    }

    /// Whether a war that threatens a city leaves the empire on its own plan:
    /// a free-for-all of [`LARGE_TABLE_PLAYERS`] or more without Barbarians.
    fn large_table_keeps_the_plan(&self, g: &Game) -> bool {
        self.large_no_barbarians_planning_game(g)
            && g.players.iter().filter(|p| p.is_major()).count() >= LARGE_TABLE_PLAYERS
    }

    /// Whether countering `rival` comes before our own lane.
    fn counter_outranks_the_lane(
        &self,
        g: &Game,
        pid: usize,
        field: &Field,
        claims: &Claims,
        rival: usize,
        counter: GrandStrategy,
    ) -> bool {
        let lane = field.active_victory_target;
        self.domination_counter_target(g, pid, rival)
            // Native Pericles 141453Z kept Culture as its target but
            // answered a launch clock with its own Spaceport. Racing for
            // Science does not deny that clock or serve the Culture goal.
            // Keep the threat and direct military counters; only this
            // empire-wide change to a competing victory yields the lane.
            && !(lane == Some(VictoryTarget::Culture) && counter == GrandStrategy::Science)
            // `science-lane-outlasts-the-futile-counter`: a Science lane
            // is not turned to a Conquest counter its army lacks the
            // edge to declare. False with the gene off. See
            // `advanced/science_lane_outlasts_the_futile_counter.rs`.
            && !self.science_lane_outlasts_the_futile_counter_for(
                g,
                pid,
                lane,
                rival,
                counter,
                &claims.culture_pressures,
            )
            // `diplomacy-lane-outlasts-the-denial`: a Diplomacy lane
            // leading the points is not turned to a Science counter or
            // a Conquest counter its army lacks the edge to declare.
            // False with the gene off. See
            // `advanced/diplomacy_lane_outlasts_the_denial.rs`.
            && !self.diplomacy_lane_outlasts_the_denial_for(g, pid, lane, rival, counter)
    }

    /// An assigned lane: its opening settles, then it is followed.
    fn lane_strategy(
        &self,
        g: &Game,
        pid: usize,
        field: &Field,
        settling: &Settling,
        target: VictoryTarget,
    ) -> (GrandStrategy, &'static str) {
        if target == VictoryTarget::Religion && g.players[pid].religion.is_none() {
            return (
                GrandStrategy::Religion,
                "the religion lane still needs a religion",
            );
        }
        let held = field.cities.len();
        let still_settles = !field.specialization_active
            && held < settling.desired_cities
            && settling.has_site
            // `culture-core-ends-expansion`: the same for an assigned
            // Culture lane at its core of cities. False with the gene
            // off. See `advanced/culture_core_ends_expansion.rs`.
            && !self.culture_core_ends_expansion_on(g, Some(target), held)
            // `stalled-expansion-hands-over-the-lane`: a lane whose city
            // count has not risen for the stall window, with a core in
            // hand, follows the lane; the Settlers read the same city
            // target. False with the gene off. See
            // `advanced/stalled_expansion_hands_over_the_lane.rs`.
            && !self.stalled_expansion_hands_over_for(g, target, held)
            // `domination-lane-hands-over`: a conquest lane with the opening
            // band's cities in hand goes to war; it does not wait for a city
            // target the map cannot meet.
            && !(self.domination_lane_hands_over
                && target == VictoryTarget::Domination
                && held >= DOMINATION_HANDOVER_CITIES
                // ⚠ And only with an army that can win the war it opens. Game 6
                // (2026-09-10) handed over at t100 with power 198 against the
                // strongest rival's 384: Recovery by t116, one city by t170 —
                // a t270 victory-clock loss turned into a t170 suicide. The bar
                // is the elective war's own.
                && field.can_take_the_weakest())
            // On large 10-player maps where `desired_cities` scales to 10-12
            // and Immortal/Deity specialization waits until turn 125, a
            // Domination seat that already built a 6+ city core and holds a
            // real military edge (or a live pre-war denouncement) enters
            // Conquest instead of idling in Expansion until handover kills the
            // lane at turn 125.
            && !(self.plays_planning_rules()
                && target == VictoryTarget::Domination
                && held >= DOMINATION_MATURE_CORE_CITIES
                && ((field.weakest_rival.is_finite()
                    && field.my_power >= field.weakest_rival * 1.35 + 20.0)
                    || self.city_campaign_stands(g, pid)
                    || g.players.iter().any(|rival| {
                        rival.id != pid
                            && rival.alive
                            && rival.is_major()
                            && !g.same_team(pid, rival.id)
                            && g.denounced_active(pid, rival.id)
                            && field.my_power >= g.military_power(rival.id) * 1.25
                    })))
            // `duel-lead-hands-over-the-lane`: in a two-civilization
            // world a quarter's lead over the one rival is the window to
            // take its young cities; the 1.8x bar above is a six-player
            // measurement. False with the gene off. See
            // `advanced/duel_lead_hands_over_the_lane.rs`.
            && !(target == VictoryTarget::Domination
                && held >= DOMINATION_HANDOVER_CITIES
                && self.duel_lead_hands_over_logged(
                    g,
                    pid,
                    field.my_power,
                    field.weakest_rival,
                ));
        if still_settles {
            return (
                GrandStrategy::Expansion,
                "the first half is reserved for expansion and defense",
            );
        }
        (target.strategy(), "following the assigned victory lane")
    }

    /// No lane is assigned: what the board offers, then the best lane open.
    fn adaptive_strategy(
        &self,
        g: &Game,
        pid: usize,
        field: &Field,
        settling: &Settling,
        claims: &Claims,
        victory: &VictoryFocus,
    ) -> (GrandStrategy, &'static str) {
        use GrandStrategy::*;
        if let Some((_, counter)) = claims.denial {
            return (counter, COUNTERING);
        }
        if field.at_war() && !field.raid_only_war {
            return (Conquest, "already at war");
        }
        let held = field.cities.len();
        // ★★★★ Not on the live seat: see `no_elective_war` — eight games,
        // no city ever taken, sixteen lost.
        // ⚠ `elective_war_yields_to_a_lane`: a war we CHOOSE does not take
        // the plan from a lane we are already racing. See that flag.
        if held >= 2 && !self.no_elective_war && !self.elective_war_yields(g, pid) {
            // `city_campaign`: a weaker neighbour appraised on public power
            // and science, and a holdable city priced with the spare. See
            // `advanced/city_campaign.rs`.
            if self.city_campaign_stands(g, pid) {
                return (
                    Conquest,
                    "a city campaign is planned against a weaker neighbour",
                );
            }
            if (g.turn >= 55 && field.can_take_the_weakest())
                || (g.turn >= 35
                    && self.military_civ(g, pid)
                    && field.my_power >= field.strongest_rival * 1.10)
            {
                return (Conquest, "strong enough to take what a neighbour has");
            }
        }
        if self.expansion_before_prophet
            && held < EXPANSION_BEFORE_PROPHET_CITIES
            && settling.has_site
            && self.adaptive_expansion_window_open(g)
            && self.religious_opening_viable(g, pid)
        {
            // ★★★★ The Prophet branch below assumes "the rest of the empire"
            // keeps settling while one city races; with one or two cities the
            // capital is the whole empire, and on the live Settler seat the
            // race was never close. See `expansion_before_prophet`. Only the
            // Religion outcome is displaced: every other branch runs as before.
            return (Expansion, "the third city comes before the Prophet");
        }
        if self.religious_opening_viable(g, pid) {
            // A Prophet is a finite global race, not an economic goal that can
            // wait until the generic city target is complete. Religious
            // production only occupies one city, so the baseline governor can
            // continue settlers and development in the rest of the empire.
            // Keep that commitment independent of the generic progress race:
            // improving a contender's science readiness must not make it
            // abandon a nearly earned, globally limited Prophet.
            return (Religion, "a Prophet is a finite race worth entering now");
        }
        let still_settles = held < settling.desired_cities
            && settling.has_site
            && self.adaptive_expansion_window_open(g);
        if self.victory_planning && !field.specialization_active && still_settles {
            return (
                Expansion,
                "the first half is reserved for expansion and defense",
            );
        }
        if victory.progress >= 65 {
            return (victory.strategy, "already well down its best victory lane");
        }
        if !self.victory_planning && still_settles {
            return (Expansion, "short of cities with land still open");
        }
        (victory.strategy, "its best available victory lane")
    }

    /// `byzantium-plays-its-lane`: with the gene on Byzantium is not a
    /// military civ, and its Tagma timing never reads. See
    /// `advanced/byzantium_plays_its_lane.rs`.
    fn military_civ(&self, g: &Game, pid: usize) -> bool {
        match g.players[pid].civ.as_str() {
            "Sumeria" | "Aztec" | "Nubia" | "Scythia" => true,
            "Byzantium" => !self.byzantium_plays_its_lane,
            _ => false,
        }
    }

    fn journal_posture(
        &self,
        g: &Game,
        field: &Field,
        settling: &Settling,
        claims: &Claims,
        victory: &VictoryFocus,
        posture: &Posture,
    ) {
        think!(self.journal(), Strategy, Strategy,
               "Grand strategy: {}", posture.strategy.as_str();
               "{} — {} cities of {} wanted, power {:.0} \
                against the strongest rival's {:.0}; \
                best lane {} at {}% progress",
               posture.because, field.cities.len(), settling.desired_cities, field.my_power,
               field.strongest_rival, victory.strategy.as_str(), victory.progress);
        // Name the rival a counter answers: "countering a rival close to
        // winning" alone left live King civvis-20261005T143823Z (game 136)
        // unreadable -- 40 turns of the counter from turn 132 while the army
        // stayed on Canada, and the Netherlands won on Culture at 179.
        if let Some((rival, _)) = claims.denial.filter(|_| posture.counters_a_rival()) {
            let pressure =
                self.rival_victory_pressure_with_culture(g, rival, claims.culture_pressure(rival));
            // A culture race also says how many turns it has left
            // (`projected_culture_finish`): 073241Z read "its culture race
            // reads 96%" for 16 turns before Egypt won at 190, and the
            // percentage alone never said whether the army had time.
            let finish = denial_nearest_finish::countering_finish_note(
                pressure.strategy,
                (pressure.strategy == GrandStrategy::Culture)
                    .then(|| self.projected_culture_finish(g, rival))
                    .flatten(),
            );
            think!(self.journal(), Strategy, Strategy,
                   "Countering {}", g.players[rival].civ;
                   "its {} race reads {}%{finish}", pressure.strategy.as_str(), pressure.progress);
        }
        if let Some(city) = field.threatened_city.and_then(|id| g.cities.get(&id)) {
            think!(self.journal(), Strategy, Strategy,
                   "{} is under threat", city.name;
                   "the plan is written around defending it"; city.pos);
        }
    }
}
