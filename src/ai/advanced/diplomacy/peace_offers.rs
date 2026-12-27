//! Which wars the AI asks to end, and why.
//!
//! A rival is asked for peace when there is a [`PeaceReason`] and nothing
//! keeps the war going in spite of it (`keeps_the_war`). Whether to take
//! peace from a rival who asks is decided with the other deals, in
//! `missions_and_deals.rs`.

use super::*;

/// Why a rival is asked for peace. Of several, the journal gives the one that
/// comes first here.
#[derive(Clone, Debug, PartialEq)]
enum PeaceReason {
    /// Envoys in the bank take a city-state from them once its Suzerain is at
    /// peace with us.
    ReclaimsACityState { minor: usize, envoys: i64 },
    /// See `home_front_truce.rs`.
    HomeFront { city: u32 },
    /// Fighting two+ majors while another enemy is a materially larger or
    /// homeland/victory threat: consolidate by making peace on the weaker
    /// secondary front.
    ConsolidateTwoFront { primary: usize },
    /// `stalled-surge-takes-the-peace`: turns since the air surge declared.
    StalledSurge { age: u32 },
    /// They are too strong for us: in the war board's words where it judges
    /// the wars (`war-policy-via-board`), else by power alone.
    Outmatched { board: Option<String>, giant: bool },
    /// `unchosen-war-takes-the-first-peace`: the turn they declared.
    Unchosen { since: u32 },
    /// The Recovery plan is about another war, or none.
    NotTheRecoverysWar,
    /// Missionaries do not enter a civilization that is at war with theirs.
    HoldsUpTheFaith,
    /// `religious_interception_handoff_peace`.
    InterceptionIsOver,
    /// `faith_war_exit_peace`.
    FaithWarIsOver,
    /// `score_take_peace_due`.
    ScoreCityIsTaken,
    /// A Science seat with a city in danger has no use for a war it did not
    /// choose.
    ScienceInDanger,
    /// Many turns without a gain.
    Stalled,
}

impl PeaceReason {
    fn is_unchosen(&self) -> bool {
        matches!(self, Self::Unchosen { .. })
    }
}

impl AdvancedAi {
    /// Ask for peace where there is a reason to. `my_power` is our military
    /// power this turn.
    pub(super) fn ask_for_peace(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        my_power: f64,
    ) {
        self.peace_offers.clear();
        self.peace_routed.clear();
        self.peace_asks_city.clear();
        let rivals: Vec<usize> = g
            .players
            .iter()
            .filter(|p| p.id != pid && p.alive && !p.is_barbarian && g.has_met(pid, p.id))
            .map(|p| p.id)
            .collect();
        for rival in rivals {
            // Nothing ends the war a world plays out to its last civilization.
            if g.fight_to_the_last(pid, rival) || !g.is_at_war(pid, rival) {
                continue;
            }
            let reasons = self.peace_reasons(g, pid, rival, plan, my_power);
            if !reasons.is_empty()
                && self.may_ask_for_peace(g, pid, rival)
                && !self.keeps_the_war(g, pid, rival, &reasons)
            {
                self.offer_peace(g, pid, rival, plan, my_power, &reasons);
            }
        }
    }

    /// Every reason to end the war with `rival`, in the order of [`PeaceReason`].
    fn peace_reasons(
        &self,
        g: &Game,
        pid: usize,
        rival: usize,
        plan: &StrategicPlan,
        my_power: f64,
    ) -> Vec<PeaceReason> {
        let stalled_surge = self.stalled_surge_front(g, pid, rival, plan);
        // Neither banked Envoys nor a finished interception nor a stall is
        // worth the front the Domination wing holds.
        let air_front = self.holds_air_front(g, pid, rival, plan);
        let siege_grace = self.domination_siege_has_grace(g, pid, rival);
        let their_power = g.military_power(rival);

        let mut reasons = Vec::new();
        if let Some((minor, envoys)) = self
            .banked_envoy_reclaim_after_peace(g, pid, rival, plan)
            .filter(|_| !air_front)
        {
            reasons.push(PeaceReason::ReclaimsACityState { minor, envoys });
        }
        if let Some(city) = self.home_front_truce_city(g, pid, rival, plan) {
            reasons.push(PeaceReason::HomeFront { city });
        }
        if let Some(primary) = self.secondary_war_front_threat(g, pid, rival, plan, my_power) {
            reasons.push(PeaceReason::ConsolidateTwoFront { primary });
        }
        if let Some(age) = stalled_surge {
            reasons.push(PeaceReason::StalledSurge { age });
        }
        // `war-policy-via-board`: no siege of theirs is feasible and the tide
        // is against us. See `advanced/war_policy.rs`.
        let board = self.war_policy_peace(g, pid, rival);
        // `the-giant-gets-the-peace-offer`: see `advanced/giant_peace.rs`.
        let giant = self.giant_gets_the_peace_offer_from(g, pid, rival);
        let outgunned = !self.war_policy_via_board && my_power < their_power * 0.62;
        if board.is_some() || giant || outgunned {
            reasons.push(PeaceReason::Outmatched { board, giant });
        }
        if let Some(since) = self.unchosen_war_peace_since(g, pid, rival, plan) {
            reasons.push(PeaceReason::Unchosen { since });
        }
        // The wing's front rides out a Recovery reading: an unfought surge
        // stands itself down after two in a row (`AIR_SURGE_RECOVERY_LIMIT`).
        // Nor does an emergency at home buy peace with the rival a Domination
        // seat is countering or has at its mercy: live King
        // civvis-20261003T093332Z offered Brazil peace on turn 121, at 661
        // power against 391, and declared on it again on 122.
        let at_our_mercy = || {
            self.active_victory_target(g) == Some(VictoryTarget::Domination)
                && (self.domination_counter_target(g, pid, rival)
                    || self.domination_capital_prey(g, pid, rival))
        };
        if plan.strategy == GrandStrategy::Recovery
            && plan.target_player != Some(rival)
            && !siege_grace
            && !air_front
            && !at_our_mercy()
            && !self.war_holds_the_road(g, pid, rival)
            && !self.recovery_keeps_the_war(g, pid, rival, plan)
            && self.recovery_peace_ready(g)
        {
            reasons.push(PeaceReason::NotTheRecoverysWar);
        }
        if self.religion_sues_peace && plan.strategy == GrandStrategy::Religion && !air_front {
            reasons.push(PeaceReason::HoldsUpTheFaith);
        }
        if self.religious_interception_handoff_peace(g, pid, rival, plan) && !air_front {
            reasons.push(PeaceReason::InterceptionIsOver);
        }
        if self.faith_war_exit_peace(g, pid, rival, plan) {
            reasons.push(PeaceReason::FaithWarIsOver);
        }
        if self.score_take_peace_due(g, pid, rival) {
            reasons.push(PeaceReason::ScoreCityIsTaken);
        }
        // Before the ordinary power threshold, but the other side decides.
        if self.victory_target == Some(VictoryTarget::Science)
            && plan.strategy != GrandStrategy::Conquest
            && plan.threatened_city.is_some()
            && my_power < their_power * 0.85
            && g.peace_available_at(pid, rival).is_none()
        {
            reasons.push(PeaceReason::ScienceInDanger);
        }
        let long_without_a_gain = self
            .major_war_since
            .is_some_and(|started| g.turn.saturating_sub(started) >= 24)
            && g.turn.saturating_sub(self.last_campaign_progress) >= 12;
        if long_without_a_gain
            && !air_front
            && !siege_grace
            && !self.domination_siege_is_progressing(g, pid, rival, plan)
            && !self.domination_siege_train_mobilizing(g, pid, rival, plan)
            && !self.domination_front_crushed(g, pid, rival)
            && !self.stalled_peace_spares(g, pid, rival)
            && g.player_city_ids(rival).len() > 1
        {
            reasons.push(PeaceReason::Stalled);
        }
        reasons
    }

    /// Whether the war is one that asking can end, and no answer is due.
    fn may_ask_for_peace(&self, g: &Game, pid: usize, rival: usize) -> bool {
        let asked = g.pending_deals.iter().any(|deal| {
            deal.peace
                && deal.expires >= g.turn
                && ((deal.from, deal.to) == (pid, rival) || (deal.from, deal.to) == (rival, pid))
        });
        !asked
            && !g.emergency_war_pair(pid, rival)
            && !g.players[rival].is_minor
            && !self.religious_interception_holds_war(g, pid, rival)
            && !self.last_capital_war_kept(g, pid, rival)
            && !self.team_siege_keeps_the_war(g, pid, rival)
    }

    /// Whether the war goes on although there are `reasons` to end it.
    fn keeps_the_war(
        &mut self,
        g: &Game,
        pid: usize,
        rival: usize,
        reasons: &[PeaceReason],
    ) -> bool {
        // `peace-waits-for-the-host-minimum`: the host signs no peace in the
        // first turns of a war declared on us, and an offer then would spend
        // the bridge's retry window. See `advanced/unchosen_war_peace.rs`.
        if let Some(age) = self.young_war_peace_waits(g, pid, rival) {
            if self.journal().wants(crate::reasoning::Level::Decision) {
                think!(self.journal(), Diplomacy, Decision,
                       "Holding the peace offer to {}", g.players[rival].civ;
                       "peace-waits-for-the-host-minimum: their war on us is {age} turn(s) old and the host signs none before {}; an ask now would hold the next one five turns",
                       g.standard_duration(super::unchosen_war_peace::PEACE_HOST_MINIMUM_STANDARD));
            }
            return true;
        }
        // A city of ours is still being converted to the faith of the rival
        // the war is about. See `advanced/faith_war_before_the_flip.rs`.
        if self.faith_war_keeps_the_war(g, pid, rival) {
            self.journal_faith_war_keeps(g, pid, rival, false);
            return true;
        }
        // See `advanced/culture_leader_war.rs`.
        if self.culture_leader_war_is_kept(g, pid, rival) {
            return true;
        }
        // A threatened Science seat or a two-front consolidation asks whatever
        // stands to be won on the weaker side front.
        if reasons.contains(&PeaceReason::ScienceInDanger)
            || reasons
                .iter()
                .any(|reason| matches!(reason, PeaceReason::ConsolidateTwoFront { .. }))
        {
            return false;
        }
        // An open city of theirs is ours to take within a few turns. See
        // `advanced/open_city_objective.rs`.
        if self.open_city_keeps_the_war(g, pid, rival) {
            self.journal_open_city_keeps_the_war(g, pid, rival, false);
            return true;
        }
        // A siege is forecast to take a city of theirs. See
        // `advanced/landing_siege_keeps_the_war.rs`.
        if self.landing_siege_keeps_the_war(g, pid, rival) {
            self.journal_landing_siege(g, pid, rival, false);
            return true;
        }
        // `prey-war-is-kept`: prey never outmatches us on power, and the war
        // board's "no siege is feasible" is the stall this rule keeps. See
        // `advanced/prey_war_is_kept.rs`.
        if self.prey_war_is_kept_with(g, pid, rival) {
            self.journal_prey_war_is_kept(g, pid, rival);
            return true;
        }
        false
    }

    /// Ask `rival` for peace: in a live game through the turn's report, else as
    /// a deal they may refuse.
    fn offer_peace(
        &mut self,
        g: &mut Game,
        pid: usize,
        rival: usize,
        plan: &StrategicPlan,
        my_power: f64,
        reasons: &[PeaceReason],
    ) {
        let unchosen = reasons.iter().any(PeaceReason::is_unchosen);
        let home_front = reasons
            .iter()
            .any(|reason| matches!(reason, PeaceReason::HomeFront { .. }));
        self.peace_offers.insert(rival);
        if reasons
            .iter()
            .any(|reason| matches!(reason, PeaceReason::Outmatched { board: Some(_), .. }))
        {
            self.census.war_policy_peace_offers += 1;
        }
        if home_front || self.is_routed_by(g, pid, rival, my_power, reasons) {
            self.peace_routed.insert(rival);
            if self.battlefront_observation {
                self.post_peace_stronger_wars.insert(rival);
            }
        }
        // `peace-asks-a-city`: a white offer made from strength asks them to
        // cede a town (`PEACE_CITY_ASK_RATIO`), but not where all we want is
        // for the war to end.
        if !unchosen && !home_front && self.peace_asks_city_from_strength(g, pid, rival) {
            self.peace_asks_city.insert(rival);
        }
        if self.journal().wants(crate::reasoning::Level::Decision) {
            let because = self.peace_reason_text(g, pid, plan, &reasons[0]);
            think!(self.journal(), Diplomacy, Decision,
                   "Offering peace to {}", g.players[rival].civ;
                   "{because}: {my_power:.0} power against their {:.0}",
                   g.military_power(rival));
        }
        // A live peace order is only an offer. The host may refuse it or
        // require tribute, so its next exported war state must end the war.
        // The turn's report carries the offer, and this speculative pass does
        // not turn the army's threat field off.
        if pid == crate::game::MIRRORED_SEAT && !g.host_observed.is_empty() {
            return;
        }
        // Peace between majors takes both, a threatened Science defender's
        // offer included: in self-play 20261009733945 India ended Byzantium's
        // invasion by itself, twice. The war, the defense and the history
        // stand until the other side accepts, as in the live bridge.
        //
        // From clear military superiority an even turn asks for reparations;
        // an odd one offers white peace, so that no war goes on because they
        // were declined.
        let (request_gold, request_gpt) =
            self.peace_reparations_ask(g, pid, rival, unchosen, home_front);
        let (give_gold, give_gpt) = self.peace_tribute_offer(g, pid, rival);
        let offer = Action::ProposeDeal {
            player: rival,
            give_gold,
            give_gpt,
            request_gold,
            request_gpt,
            open_borders: false,
            friendship: false,
            peace: true,
            alliance: None,
        };
        if g.apply(pid, &offer).is_ok() && request_gpt > 0.0 {
            think!(
                self.journal(),
                Diplomacy,
                Decision,
                "Requesting {request_gold:.0} Gold + {request_gpt:.0} GPT reparations from {}",
                g.players[rival].civ;
                "peace-request-gpt: {my_power:.0} power vs their {:.0}; extracting recurring Gold over {} turns",
                g.military_power(rival),
                g.diplomatic_deal_turns()
            );
        }
    }

    /// Whether the war is lost badly enough to pay tribute for its end. Any
    /// other reason still gives white peace, the board's word in an even war
    /// among them.
    fn is_routed_by(
        &self,
        g: &Game,
        pid: usize,
        rival: usize,
        my_power: f64,
        reasons: &[PeaceReason],
    ) -> bool {
        let giant = reasons.iter().find_map(|reason| match reason {
            PeaceReason::Outmatched { giant, .. } => Some(*giant),
            _ => None,
        });
        if !self.war_policy_via_board {
            return giant.is_some();
        }
        if giant == Some(true) {
            return true;
        }
        let their_power = g.military_power(rival);
        if my_power >= their_power * 0.62 {
            return false;
        }
        let holds_our_city = || {
            g.cities
                .values()
                .any(|city| city.owner == rival && city.original_owner == pid)
        };
        let unchosen = || reasons.iter().any(PeaceReason::is_unchosen);
        Self::our_cities_falling(g, pid)
            || holds_our_city()
            || ((giant.is_some() || unchosen()) && their_power >= 2.5 * my_power.max(1.0))
    }

    fn peace_reason_text(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        reason: &PeaceReason,
    ) -> String {
        match reason {
            PeaceReason::ReclaimsACityState { minor, envoys } => format!(
                "the plan has no campaign there and {envoys} banked Envoy{} can immediately take {} after the Suzerain war ends",
                if *envoys == 1 { "" } else { "s" },
                g.players[*minor].civ
            ),
            PeaceReason::HomeFront { city } => format!(
                "a local capturer threatens {} while a second war is open",
                g.cities[city].name
            ),
            PeaceReason::ConsolidateTwoFront { primary } => format!(
                "consolidating two-front war to focus on primary threat {}",
                g.players[*primary].civ
            ),
            PeaceReason::StalledSurge { age } => format!(
                "stalled-surge-takes-the-peace: the air surge declared this war {age} turns ago and the campaign has not advanced in {} turns",
                g.turn.saturating_sub(self.last_campaign_progress)
            ),
            PeaceReason::Outmatched { board, .. } => {
                board.clone().unwrap_or_else(|| "outmatched".to_string())
            }
            // Those two lanes are offered peace whether or not a siege is
            // feasible: see `peaceful_lane` in `unchosen_war_peace_since`.
            PeaceReason::Unchosen { since } => format!(
                "unchosen-war-takes-the-first-peace: they declared at turn {since}, {} and we hold {} of the {} cities we want",
                match self.active_victory_target(g) {
                    Some(VictoryTarget::Culture | VictoryTarget::Religion) =>
                        "the war holds up our own victory",
                    _ => "no siege of ours against them is feasible",
                },
                g.player_city_ids(pid).len(),
                plan.desired_cities
            ),
            PeaceReason::NotTheRecoverysWar => {
                "this is not the war the recovery plan is fighting".to_string()
            }
            PeaceReason::HoldsUpTheFaith => {
                "the religion plan cannot spread into a war".to_string()
            }
            PeaceReason::InterceptionIsOver => {
                "the religious interception is over and another city is ready for a conquest campaign".to_string()
            }
            PeaceReason::FaithWarIsOver => {
                "faith-war-before-the-flip: no spreader of its faith has stood at our cities for five turns and no city of ours is converting".to_string()
            }
            PeaceReason::ScoreCityIsTaken => {
                "score-seat-takes-what-pays: we took the city we went for and no second paying city of theirs stands in reach".to_string()
            }
            PeaceReason::ScienceInDanger => {
                "a city of ours is in danger and the science plan has no use for this war".to_string()
            }
            PeaceReason::Stalled => "the war has stalled".to_string(),
        }
    }

    /// When fighting two or more major civilizations, identify whether `rival`
    /// is a weaker secondary front we should make peace with so our army can
    /// concentrate on a materially more dangerous primary enemy (`Some(primary)`).
    ///
    /// Guarded on `self.plays_planning_rules()` so legacy and frozen rival
    /// chairs stay unchanged.
    pub(super) fn secondary_war_front_threat(
        &self,
        g: &Game,
        pid: usize,
        rival: usize,
        plan: &StrategicPlan,
        my_power: f64,
    ) -> Option<usize> {
        if !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || self.forced_target_player.is_some()
            || !g.is_at_war(pid, rival)
            || g.fight_to_the_last(pid, rival)
            || g.emergency_war_pair(pid, rival)
            || !g
                .players
                .get(rival)
                .is_some_and(|p| p.alive && p.is_major())
            || self.urgent_victory_threat(g, rival)
            || self.last_capital_war_kept(g, pid, rival)
            || self.faith_war_keeps_the_war(g, pid, rival)
            || self
                .domination_finish_front(g, pid)
                .is_some_and(|(target, _)| target == rival)
        {
            return None;
        }
        // Finish taking an enemy city that is literally about to fall right now
        // before signing peace on that front.
        let rival_city_about_to_fall = g.cities.values().any(|city| {
            city.owner == rival
                && city.hp <= 40
                && city.wall_hp == 0
                && g.units.values().any(|unit| {
                    unit.owner == pid
                        && unit.hp >= 30
                        && g.wdist(unit.pos, city.pos) <= 2
                        && g.rules.units[unit.kind].is_melee_capable()
                })
        });
        if rival_city_about_to_fall {
            return None;
        }

        let sight = g.player_vision_frame(pid);
        let rival_power = g.military_power(rival);
        let own_cities = g.player_city_ids(pid);
        let enemy_at_our_gates = |enemy: usize| -> bool {
            g.units.values().any(|unit| {
                unit.owner == enemy
                    && g.rules.units[unit.kind].class == "military"
                    && g.sees(&sight, unit.pos)
                    && g.unit_visible_to(unit.id, pid)
                    && own_cities.iter().any(|cid| {
                        let city = &g.cities[cid];
                        let under_pressure = plan.threatened_city == Some(*cid)
                            || city.hp < 200
                            || (city.last_attacked > 0
                                && g.turn.saturating_sub(city.last_attacked) <= 4);
                        let radius = if under_pressure { 6 } else { 4 };
                        g.wdist(unit.pos, city.pos) <= radius
                    })
            })
        };
        let rival_at_gates = enemy_at_our_gates(rival);

        g.players
            .iter()
            .filter(|p| {
                p.id != pid
                    && p.id != rival
                    && p.alive
                    && p.is_major()
                    && g.is_at_war(pid, p.id)
                    && self.home_front_truce_city(g, pid, p.id, plan).is_none()
            })
            .filter_map(|other| {
                let other_power = g.military_power(other.id);
                let other_urgent = self.urgent_victory_threat(g, other.id);
                let other_at_gates = enemy_at_our_gates(other.id);
                let homeland_threat =
                    other_at_gates && (!rival_at_gates || other_power >= rival_power * 1.15);
                let stronger_invader =
                    other_power >= my_power * 0.85 && other_power >= rival_power * 1.40;
                (other_urgent || homeland_threat || stronger_invader).then_some((
                    other_urgent,
                    other_at_gates,
                    (other_power * 100.0) as i64,
                    other.id,
                ))
            })
            .max()
            .map(|(_, _, _, other_id)| other_id)
    }
}

#[cfg(test)]
#[path = "two_front_peace_tests.rs"]
mod two_front_peace_tests;
