//! Whether the war on the plan's target opens this turn, and how.
//!
//! The plan names a rival and a city (`StrategicPlan`). [`PlannedWar`] is how
//! that war stands this turn, [`WaysToOpen`] what an army that is ready could
//! open it with. Two rules can hold an offensive back for some turns: the
//! wait for something that breaks walls and the wait for a first strike.

use super::*;

/// The war the plan is about, as it stands this turn.
struct PlannedWar {
    target: usize,
    my_power: f64,
    their_power: f64,
    /// The city the war opens at, and where it stands: the plan's, or the one
    /// that shuts the road to a racer (`racer-blocker-declares`).
    objective: Option<(u32, Pos)>,
    in_reach: bool,
    /// They are about to win (`urgent_victory_threat`).
    urgent: bool,
    /// Their faith is taking our cities (`faith_counter_due`).
    faith_counter: bool,
    /// The objective shuts the road to a racer.
    at_a_blocker: bool,
    /// They shut the road our army is on, and it can force it
    /// (`racer_blocker_front`).
    opens_the_road: bool,
    /// Their Expedition is on its way and they hold the last capital we need
    /// (`launched-racer-yields-the-capital`).
    has_launched: bool,
    /// Theirs is a race that is raided, not besieged: no staging, no edge and
    /// no denouncement first (`launcher-war-ignores-the-edge`).
    raids_a_launcher: bool,
    /// We are too weak even for a war against a faith
    /// (`one_war::COUNTER_WAR_POWER_FLOOR`).
    below_floor: bool,
    /// The war board's verdict on the siege (`war-policy-via-board`).
    board: Option<Result<(), String>>,
    /// We are strong enough.
    ready: bool,
    /// The army stands where the siege begins.
    staged: bool,
}

/// What the war could open with now.
struct WaysToOpen {
    staged: bool,
    /// Aircraft reach a Theater Square of a rival that is winning by Culture.
    air: bool,
    /// The war lets the army condemn the faith that is taking our cities.
    faith: bool,
    /// The war ends the traffic that carries their Tourism to us.
    culture: bool,
    /// We are so much stronger that the army can be staged after the fact.
    overwhelming: bool,
    road: bool,
}

impl WaysToOpen {
    fn any(&self) -> bool {
        self.offensive() || self.air || self.faith || self.culture
    }

    /// The ways that begin with an attack on the objective.
    fn offensive(&self) -> bool {
        self.staged || self.overwhelming || self.road
    }
}

impl AdvancedAi {
    /// Open the war on the plan's target if this is the turn for it. The
    /// turn's one declaration. `my_power` is our military power this turn.
    pub(super) fn open_the_planned_war(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        my_power: f64,
    ) {
        // Deals can change ownership after assessment. Never use the army
        // staged at somebody else's city to open war on its former owner.
        if Self::campaign_city_changed(g, pid, plan) {
            return;
        }
        // While the air surge beelines and arms, a lane seat assesses no
        // rival, so its target stands in for the plan's (`air-surge-2`).
        let Some(target) = plan
            .target_player
            .or_else(|| self.air_surge_diplomacy_target())
        else {
            return;
        };
        // The surge owns the declaration on its own objective, and uses up the
        // turn's one even when it deliberately holds for the wing.
        if self.air_surge_opening(g, pid, target) {
            return;
        }
        let has_launched = self
            .launched_racer_finish(g, pid)
            .is_some_and(|(rival, _)| rival == target);
        if !self.may_open_the_war(g, pid, plan, target, has_launched) {
            return;
        }
        let war = self.planned_war(g, pid, plan, target, my_power, has_launched);
        let ways = self.ways_to_open(g, pid, plan, &war);
        if !(war.in_reach && (war.raids_a_launcher || war.ready && ways.any())) {
            self.journal_no_war(g, &war);
            return;
        }
        if !war.raids_a_launcher {
            let at = war.objective.map(|(_, position)| position);
            // `coalition_before_war_2`: the target's neighbours are invited to
            // a joint war first, and it waits while an answer is due. See
            // `advanced/coalition.rs`.
            if !self.declaration_has_production_parity(g, pid, target, at)
                || self.coalition_invites_before_declaring(g, pid, target)
            {
                return;
            }
        }
        self.declare_the_planned_war(g, pid, &war, &ways);
    }

    /// Whether this is a turn, and a rival, that a war of ours can open on.
    fn may_open_the_war(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        target: usize,
        has_launched: bool,
    ) -> bool {
        // `faith-war-is-no-front`: a running faith war is not the war that
        // holds this declaration. Nor does any, where taking the capital of a
        // racer past its launch wins first.
        let another_front = || {
            !self
                .without_faith_war(g, pid, self.one_war_enemies(g, pid))
                .is_empty()
        };
        let an_emergencys = || {
            g.emergency_objective(pid)
                .is_some_and(|objective| objective.target == target)
        };
        plan.strategy == GrandStrategy::Conquest
            && self.fist_objective().is_none()
            && (has_launched || !another_front())
            && g.turn >= 35
            && g.turn >= self.peace_until
            && g.player_city_ids(pid).len() >= 2
            && !g.is_at_war(pid, target)
            && (an_emergencys() || self.campaign_target_legal(g, pid, target))
    }

    fn planned_war(
        &mut self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        target: usize,
        my_power: f64,
        has_launched: bool,
    ) -> PlannedWar {
        let their_power = g.military_power(target);
        let planned_city = plan.target_city.and_then(|city| g.cities.get(&city));
        let in_reach = planned_city.is_some_and(|city| {
            Self::city_within_declaration_range(g, pid, city.pos)
                || self.denial_reaches_far(g, pid, target, city.pos)
                || self.capital_prey_reaches_far(g, pid, target, city.pos)
        });
        let urgent = self.urgent_victory_threat(g, target);
        let faith_counter = self.faith_counter_due(g, pid, target);
        let board = self.war_policy_declaration(g, pid, target, plan);
        if matches!(board, Some(Err(_))) {
            self.census.war_policy_declarations_held += 1;
        }
        // Against a faith, urgency waives the ratio but not the floor under
        // it, and a staged bill does not stand in for it either.
        // `faith-war-at-match-point`: never against a founder whose faith
        // stands at match point against us.
        let below_floor = self.counter_floor_holds(g, pid, target, urgent);
        // An army at the border is the only practical answer to a rival's last
        // turns: waiting for superiority hands them over. So an urgent war is
        // not held to the ratio of an elective one, from 1.5 times their
        // steady power on (`urgent_denial_has_the_edge`).
        let urgent_edge = self.urgent_denial_has_the_edge(g, pid, target);
        if in_reach && urgent && !urgent_edge {
            think!(self.journal(), Military, Detail,
                   "Holding the urgent denial on {}", g.players[target].civ;
                   "our {my_power:.0} against their {:.0} steady (< {:.1}×): an urgent war short of the edge was routed in G175 and staged wars under 1.5 times routed 13 of 17 on October 4-5",
                   self.steady_rival_power(g, target), one_war::DECLARATION_EDGE_RATIO);
        }
        let raids_a_launcher =
            has_launched || (!below_floor && self.launcher_war_opens(g, pid, target));
        let opens_the_road = self.racer_blocker_front(g, pid) == Some(target);
        let committed_domination = self.victory_target == Some(VictoryTarget::Domination);
        let strong_enough = || {
            if let Some(verdict) = &board {
                verdict.is_ok()
            } else if let Some(campaign) = self.campaign_launch_ready(g, pid, target, plan) {
                // `city_campaign`: the city's own bill, spare included, in
                // place of the empire's ratio.
                campaign
            } else if committed_domination {
                my_power >= their_power * 0.85 && my_power >= 30.0
            } else {
                my_power > their_power * 1.32 + 12.0
            }
        };
        let ready = !below_floor
            && (urgent && urgent_edge || faith_counter || opens_the_road || strong_enough());
        let staged = planned_city.is_some_and(|city| {
            self.campaign_staged_for_war(g, pid, target, city.pos, committed_domination)
        });
        // A war on the blocker of a racer's road is read at the blocker's city
        // on that road, not at the objective of the war the plan keeps.
        let blocker = self
            .racer_blocker_objective(g, pid)
            .filter(|(blocker, _)| *blocker == target)
            .map(|(_, city)| city);
        let objective = blocker
            .or(plan.target_city)
            .and_then(|city| g.cities.get(&city))
            .map(|city| (city.id, city.pos));
        PlannedWar {
            target,
            my_power,
            their_power,
            objective,
            in_reach,
            urgent,
            faith_counter,
            at_a_blocker: blocker.is_some(),
            opens_the_road,
            has_launched,
            raids_a_launcher,
            below_floor,
            board,
            ready,
            staged,
        }
    }

    fn ways_to_open(
        &mut self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        war: &PlannedWar,
    ) -> WaysToOpen {
        let target = war.target;
        let waits_for_a_breaker = self.waits_for_a_breaker(g, pid, war);
        let staged = war.staged && !waits_for_a_breaker;
        // See `overwhelming_power_declares`: at that ratio the war itself
        // writes the Siege row that brings the army to the ring.
        let unstaged = !staged && !self.hold_bars_the_unstaged_paths(waits_for_a_breaker);
        let mut ways = WaysToOpen {
            staged,
            // The Culture clock may run out before capture units reach the
            // ring; a sortie against a Theater Square need not wait for them.
            air: !staged && self.urgent_culture_air_opening_ready(g, pid, target, plan),
            faith: self.answers_a_faith(g, pid, war),
            culture: !staged && self.culture_counter_due(g, pid, target),
            overwhelming: unstaged
                && war.objective.is_some_and(|(_, position)| {
                    self.overwhelming_power_declares(g, pid, target, position)
                }),
            road: unstaged && war.opens_the_road,
        };
        if self.waits_for_a_first_strike(g, pid, war, &ways) {
            ways.staged = false;
            ways.overwhelming = false;
            ways.road = false;
        }
        ways
    }

    /// Whether the war itself answers a rival whose faith is about to win.
    /// Apostles and Inquisitors condemn the founder's units only at war, and
    /// the army pillages its Holy Sites on the way: no siege has to be staged
    /// first. Live King civvis-20261003T113755Z read "the army has not
    /// finished staging" on turns 145-150, at 578-602 power against 210-362,
    /// while Khmer Buddhism took our cities, and lost on 153.
    fn answers_a_faith(&self, g: &Game, pid: usize, war: &PlannedWar) -> bool {
        let at_match_point = war.urgent
            && self.active_victory_target(g) == Some(VictoryTarget::Domination)
            && self.rival_victory_pressure(g, war.target).strategy == GrandStrategy::Religion
            && war.my_power >= war.their_power;
        let edge = self.faith_counter_has_the_edge(g, pid, war.target);
        if war.in_reach && at_match_point && !edge {
            think!(self.journal(), Military, Detail,
                   "Holding the faith counter on {}", g.players[war.target].civ;
                   "{:.0} power against their steady {:.0}: a counter war short of {:.1} times their power took no city in October 4-5's three",
                   war.my_power, self.steady_rival_power(g, war.target), one_war::DECLARATION_EDGE_RATIO);
        }
        at_match_point && edge || war.faith_counter
    }

    /// Whether the declaration waits until the army can break the walls of the
    /// objective: until a siege gun, ram or tower stands on its ring
    /// (`declaration-waits-for-the-breaker`), and until the force beside it
    /// could breach it (`declaration-waits-for-the-breach`). Not for ever, and
    /// never for a counter or for passage.
    fn waits_for_a_breaker(&mut self, g: &Game, pid: usize, war: &PlannedWar) -> bool {
        let city = war.objective.map(|(city, _)| city);
        let no_breaker = self.declaration_waits_for_the_breaker
            && city.is_some_and(|city| !self.declaration_breaker_at_hand(g, pid, city));
        let breach = city
            .filter(|_| self.declaration_waits_for_the_breach)
            .and_then(|city| self.declaration_breach_reading(g, pid, city));
        let breach_short = breach.is_some_and(|(turns, endurance, _)| {
            turns > endurance * siege_train::DECLARATION_BREACH_SHARE
        });
        let holdable = (no_breaker || breach_short)
            && war.staged
            && !war.urgent
            && !war.faith_counter
            && !war.at_a_blocker;
        let waits = self.declaration_hold_patience(
            g,
            war.objective.map(|(_, position)| position),
            no_breaker || breach_short,
            holdable,
        );
        let Some(city) = city.filter(|_| waits).and_then(|city| g.cities.get(&city)) else {
            return waits;
        };
        match breach.filter(|_| !no_breaker) {
            Some((turns, endurance, guns)) => {
                think!(self.journal(), Military, Detail,
                       "Holding the declaration on {} for the breach", g.players[war.target].civ;
                       "{} stands behind {} walls; the force within {} tiles reads {turns:.1} turns \
                        against {endurance:.1} endurance with {guns} gun(s) fit — a war opened now \
                        gives it the turns to raise the next tier",
                       city.name, city.wall_hp, siege_train::MUSTER_BREACH_FAR;
                       city.pos);
            }
            None => {
                think!(self.journal(), Military, Detail,
                       "Holding the declaration on {} for a wall-breaker", g.players[war.target].civ;
                       "{} stands behind {} walls and no siege gun, ram or tower of ours is on its ring; \
                        a war opened now gives it the turns to raise the next tier",
                       city.name, city.wall_hp;
                       city.pos);
            }
        }
        true
    }

    /// `unwalled-target-declares-into-the-strike`: whether an offensive on a
    /// city without walls waits until units that can strike it this turn would
    /// take `FIRST_STRIKE_SHARE` of its health: a rival buys walls on its first
    /// turn at war. Not for ever, and never for a counter.
    fn waits_for_a_first_strike(
        &mut self,
        g: &Game,
        pid: usize,
        war: &PlannedWar,
        ways: &WaysToOpen,
    ) -> bool {
        let could_open = self.unwalled_target_declares_into_the_strike
            && !war.urgent
            && !war.faith_counter
            && war.in_reach
            && war.ready
            && ways.offensive();
        let short = war.objective.filter(|_| could_open).and_then(|(city, _)| {
            let health = f64::from(g.cities.get(&city)?.hp);
            let blows = self.first_strike_blows(g, pid, city)?;
            (blows < health * siege_train::FIRST_STRIKE_SHARE).then_some((city, blows, health))
        });
        let at = war.objective.map(|(_, position)| position);
        let waits = self.first_strike_hold_patience(g, at, short.is_some());
        if let Some((city, blows, health)) = short.filter(|_| waits) {
            let city = &g.cities[&city];
            think!(self.journal(), Military, Detail,
                   "Holding the declaration on {} for a first-turn strike", g.players[war.target].civ;
                   "{} has no walls; the units that can strike it this turn bring {blows:.0} of its \
                    {health:.0} health, under {:.0}% — a war opened now gives it a turn to buy walls",
                   city.name, siege_train::FIRST_STRIKE_SHARE * 100.0;
                   city.pos);
        }
        waits
    }

    /// Declare the war, or the denouncement that licenses it.
    fn declare_the_planned_war(
        &mut self,
        g: &mut Game,
        pid: usize,
        war: &PlannedWar,
        ways: &WaysToOpen,
    ) {
        let target = war.target;
        let opening = match self.preferred_war_opening(g, pid, target) {
            // A denouncement's five turns are five turns of launches: a war on
            // a racer opens by surprise.
            Some(Action::Denounce { .. }) | None if war.has_launched => {
                self.launched_racer_opening(g, pid, target, war.my_power)
            }
            Some(Action::Denounce { .. }) | None if war.raids_a_launcher => {
                self.launcher_war_opening(g, pid, target, war.my_power)
            }
            opening => opening,
        };
        let Some(action) = opening else {
            return;
        };
        let denounces = matches!(action, Action::Denounce { .. });
        // `score-seat-keeps-friends`: a Score seat denounces nobody but the
        // target of its own campaign.
        if denounces && self.score_friends_hold_the_denouncement(g, target) {
            think!(self.journal(), Diplomacy, Decision,
                "Not denouncing {}", g.players[target].civ;
                "score-seat-keeps-friends: a denouncement ends the friendship that keeps \
                 the peace, and the Score seat's own campaign does not name them");
            return;
        }
        if self.journal().wants(crate::reasoning::Level::Strategy) {
            let (my_power, their_power) = (war.my_power, war.their_power);
            if denounces {
                think!(self.journal(), Military, Strategy,
                "Denouncing {} before the war", g.players[target].civ;
                "{my_power:.0} power against their {their_power:.0}; a Formal War opens once the denouncement's five turns have passed");
            } else {
                let casus = match &action {
                    Action::DeclareWarWithCasusBelli { casus_belli, .. } => {
                        format!(" under a {} casus belli", plain(casus_belli))
                    }
                    _ => String::new(),
                };
                think!(self.journal(), Military, Strategy,
                "Declaring war on {}", g.players[target].civ;
                "{my_power:.0} power against their {their_power:.0}, {}{casus}{}",
                self.why_the_war_opens(g, pid, war, ways),
                if war.urgent {
                    ", and they are close enough to winning that waiting loses it"
                } else {
                    ""
                });
            }
        }
        self.base.war_eve_liquidation(g, pid, &action);
        if g.apply(pid, &action).is_ok() {
            self.air_surge_join_declared_war(g, pid, target);
        }
    }

    fn why_the_war_opens(
        &self,
        g: &Game,
        pid: usize,
        war: &PlannedWar,
        ways: &WaysToOpen,
    ) -> std::borrow::Cow<'static, str> {
        if ways.air {
            return "a ready aircraft can disrupt the rival's Theater Square immediately".into();
        }
        if ways.culture {
            return "the war ends the open borders and trade route that carry their tourism to us while the army stages".into();
        }
        if ways.faith && !ways.staged {
            return "the war lets the army condemn the faith taking our cities, before any siege is staged".into();
        }
        if ways.overwhelming {
            return "an overwhelming army needs no staged siege: the war writes the Siege row that brings it to the ring".into();
        }
        if let Some((_, racer, pressure)) = self
            .racer_road_blocker(g, pid)
            .filter(|(blocker, _, _)| *blocker == war.target)
        {
            let at = war
                .objective
                .and_then(|(city, _)| g.cities.get(&city))
                .map(|city| format!(" at {}", city.name))
                .unwrap_or_default();
            return format!(
                "racer-blocker-declares: they shut the only land road to {} ({} {}%, urgent), and the war opens it{at}",
                g.players[racer].civ,
                pressure.strategy.as_str(),
                pressure.progress
            )
            .into();
        }
        if ways.road {
            return "its closed borders have held our siege's march three turns at half our power or under, and the war opens the road".into();
        }
        if war.has_launched && !ways.staged {
            return "launched-racer-yields-the-capital: its Exoplanet Expedition is launched and it holds the last capital Domination needs, so taking that capital wins first".into();
        }
        if war.raids_a_launcher && !ways.staged {
            return "launcher-war-ignores-the-edge: past its Moon with a pad standing, the war raids its pads rather than besieging a city".into();
        }
        "the army is staged within reach of the first objective".into()
    }

    /// Not opening a war is a decision too, and the observer cannot see it any
    /// other way: an army that sits still for thirty turns looks like one
    /// without a plan.
    fn journal_no_war(&self, g: &Game, war: &PlannedWar) {
        if !self.journal().wants(crate::reasoning::Level::Detail) {
            return;
        }
        let blocker = if !war.in_reach {
            "no city of theirs is within 18 tiles of one of mine".to_string()
        } else if war.below_floor {
            format!(
                "the counter-war floor requires {:.0}% of the leader's power",
                one_war::COUNTER_WAR_POWER_FLOOR * 100.0
            )
        } else if !war.ready {
            match &war.board {
                Some(Err(reason)) => reason.clone(),
                _ => "the army is not strong enough yet".to_string(),
            }
        } else {
            "the army has not finished staging".to_string()
        };
        think!(self.journal(), Military, Detail,
               "Holding off war with {}", g.players[war.target].civ;
               "{blocker}; {:.0} power against their {:.0}", war.my_power, war.their_power);
    }
}

#[cfg(test)]
mod tests;
