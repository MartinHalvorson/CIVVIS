//! Which technology to research next.
//!
//! [`AdvancedAi::technology_to_research`] reads every goal once
//! ([`TechnologyGoals`]), gives the slot to the first that wants it
//! ([`AdvancedAi::forced_technology`]) and takes the next step toward it; with
//! no goal it takes the technology worth most to the plan.
//!
//! A new goal is a field of `TechnologyGoals`, a rung at its place in the
//! ladder and, where the era window may leave its steps out, a line in
//! `admit_toward`. `technology_reason` says why it was taken.

use super::native_three_seat_defender::NativeLineDefender;
use super::*;

/// What may take the slot from a technology already under way. Each does only
/// when the ladder agrees ([`Interrupts::allow`]).
struct Interrupts {
    /// A launch goal just came into sight, and the step to it.
    revealed_launch: Option<(&'static str, Name)>,
    /// `capital-walls-before-the-surprise`.
    walls: Option<&'static str>,
    /// `capital-archers-before-the-surprise`: Archery interrupts the way the
    /// walls' Masonry does.
    archers: Option<Name>,
    /// `prophet-builds-its-site`: so does Astrology for a Prophet in hand.
    prophet: Option<Name>,
    ranged_duel_defense: Option<Name>,
    /// `war-learns-the-castle`: outside the duel, the next wall tier for the
    /// capital or a front city at war with a stronger major takes the duel
    /// goal's slot. See `advanced/war_learns_the_castle.rs`.
    war_castle: Option<Name>,
    /// The native duel's wall tier, else `war_castle`.
    capital_walls: Option<Name>,
    /// Next step toward `masonry` when entering a post-peace defense hold
    /// without Masonry yet (`post_peace_defense_hold`).
    post_peace_masonry: Option<Name>,
}

impl Interrupts {
    fn any(&self) -> bool {
        self.revealed_launch.is_some()
            || self.walls.is_some()
            || self.archers.is_some()
            || self.prophet.is_some()
            || self.ranged_duel_defense.is_some()
            || self.capital_walls.is_some()
            || self.post_peace_masonry.is_some()
    }

    /// Whether `tech` may replace the one under way, `goal` owning the slot.
    fn allow(&self, tech: Name, goal: Option<&'static str>) -> bool {
        let step = Some(tech.as_str());
        self.revealed_launch
            .is_some_and(|(launch, next)| goal == Some(launch) && tech == next)
            || (goal == Some("masonry") && self.post_peace_masonry == Some(tech))
            || goal == step
                && (self.walls == step
                    || [
                        self.archers,
                        self.prophet,
                        self.ranged_duel_defense,
                        self.capital_walls,
                    ]
                    .contains(&Some(tech)))
    }
}

/// The air surge's say. See `advanced/air_surge.rs`.
#[derive(Clone, Copy)]
struct AirResearch {
    /// The native duel's ground upgrade before the long way to the Bomber.
    ground: Option<Name>,
    /// `ground`, else the surge's own next milestone.
    goal: Option<&'static str>,
}

/// Every goal that may own the research slot, read once. `None` where the
/// goal does not apply, or its gene is off.
struct TechnologyGoals {
    objective: GrandStrategy,
    science_commitment: bool,
    science_lane_active: bool,
    interrupts: Interrupts,

    /// `capital-archers-before-the-surprise`: Archery ahead of the walls'
    /// Masonry while a Slinger waits at the watched capital.
    capital_archers: Option<&'static str>,
    /// The wall unlock of a frontier or threatened city, else `border_masonry`.
    city_walls: Option<&'static str>,
    /// `border-cities-wall-against-the-stronger`: an unwalled city bordering a
    /// hostile or clearly stronger major unlocks Masonry before the
    /// declaration; version 2 climbs to Castles / Siege Tactics once Ancient
    /// Walls stand. See `advanced/border_cities_wall_against_the_stronger.rs`.
    border_masonry: Option<&'static str>,
    /// Post-peace defense hold Masonry unlock so Ancient-era survivors can
    /// finish Ancient Walls before the 10-turn peace treaty expires.
    post_peace_masonry: Option<&'static str>,
    opening_archery: Option<&'static str>,
    native_line: Option<NativeLineDefender>,

    /// `edge-unit-takes-the-soft-city`: the technology that reveals the edge
    /// unit's resource, then its own, while its window is open.
    edge_unit: Option<&'static str>,
    prophet_astrology: Option<&'static str>,

    /// `decisive-window`: the cheapest research toward an assault and a
    /// breaker that beat the campaign target's defender and walls. See
    /// `advanced/decisive_window.rs`.
    window: Option<decisive_window::DecisiveWindow>,
    decisive_window: Option<&'static str>,
    /// Read when the ladder gets to it (`air_research`).
    air: std::cell::OnceCell<AirResearch>,
    religious_crossing: bool,
    /// `religion-founder-heads-for-the-ocean`.
    founder_crossing: bool,
    standing_army_fuel: Option<&'static str>,
    arms_continuity: Option<&'static str>,
    barbarian_upgrade: Option<&'static str>,
    frontier_archers: Option<&'static str>,
    /// `breaker-research-first`: no non-breaker upgrade while a siege is held
    /// for its wall-breaker. See `advanced/decisive_window.rs`.
    modernization: Option<&'static str>,
    /// Resource-free / empire-wide wartime defensive tech lifeline
    /// (`Machinery` -> `Ballistics` -> `Steel` Urban Defenses) when pressed
    /// in a home war against a stronger major.
    wartime_defense_lifeline: Option<&'static str>,

    first_launch: Option<&'static str>,
    endgame: Option<&'static str>,
    endgame_preempts_war: bool,

    /// `science-seat-writes-first`: Writing once a Science seat knows two
    /// technologies. See `advanced/science_seat_writes_first.rs`.
    science_writes_first: Option<&'static str>,
    writes_before_long_chains: Option<&'static str>,
    production: Option<Name>,
    luxury: Option<&'static str>,
    domination_campus: Option<&'static str>,
    /// `education-follows-the-library`. See `research/domination_education.rs`.
    domination_education: Option<&'static str>,
    /// The same goal ahead of the wartime modernization chain once Education
    /// is at most two technologies short.
    education_before_modernization: Option<&'static str>,
    every_lane_campus: Option<&'static str>,
    standing_archers_machinery: Option<&'static str>,
    science_harbor: Option<&'static str>,
    /// `chemistry-before-the-rocket`: the Research Lab's technology ahead of
    /// the Rocketry goal once a University stands. See
    /// `advanced/chemistry_before_the_rocket.rs`.
    chemistry: Option<&'static str>,
    science_victory: Option<&'static str>,
    great_person: Option<&'static str>,
    culture_education: Option<&'static str>,
    /// `culture-road-earns-its-inspirations`: the technology that inspires a
    /// near civic of the road to Cold War, and that civic. See
    /// `advanced/culture_road_inspirations.rs`.
    culture_road: Option<(Name, Name)>,
}

/// The technologies to choose among.
struct OnOffer {
    techs: Vec<Name>,
    /// The Science milestone, where it is legal but outside the era window.
    milestone: Option<Name>,
}

/// The step taken toward the goal that owns the slot.
struct GoalStep {
    goal: &'static str,
    tech: Name,
    /// `hidden-goal-opens-the-future-tree`: how the step opens the way.
    opening: Option<hidden_goal_opens_the_tree::HiddenGoalStep>,
}

/// Offer `techs` beside those already there.
fn admit(available: &mut Vec<Name>, techs: impl IntoIterator<Item = Name>) {
    for tech in techs {
        if !available.contains(&tech) {
            available.push(tech);
        }
    }
}

/// What a decisive window's breaker is for, after the rest of its sentence.
fn opens_the_walls(window: &decisive_window::DecisiveWindow) -> String {
    window
        .breaker
        .map(|breaker| {
            format!(
                " and {} opens tier-{} walls",
                plain(breaker.as_str()),
                window.wall_tier
            )
        })
        .unwrap_or_default()
}

impl AdvancedAi {
    /// The technology to start now, or `None` to leave research as it is.
    pub(super) fn technology_to_research(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<Name> {
        let interrupts = self.research_interrupts(g, pid);
        let under_way = g.players[pid].research.is_some();
        if under_way && !interrupts.any() {
            return None;
        }
        // Every candidate's value reads the empire's science rate, and a
        // comparator asks for two values per comparison: under one memo
        // each city's yields are derived once for the whole choice.
        let _memo = g.query_memo();
        let goals = self.technology_goals(g, pid, plan, interrupts);
        let mut offer = self.technologies_on_offer(g, pid, &goals);
        let goal = self.forced_technology(g, pid, plan, &goals);
        if let Some(goal) = goal {
            self.admit_toward(g, pid, &goals, goal, &mut offer.techs);
        }
        // A research order names only what the live host's tree offers:
        // a future-era node it has not shown can look available in the
        // drawn layout, and the host refuses it. No-op on a board without
        // the host's answer. See `research/host_offer.rs`.
        let offered = |tech: &Name| Self::host_offers_research(g, pid, *tech);
        offer.techs.retain(offered);
        offer.milestone = offer.milestone.filter(offered);

        let step = goal.and_then(|goal| self.step_toward(g, pid, plan, &goals, goal, &offer));
        // Read each candidate's geography and economy once on this board,
        // and only when no named goal already owns the research slot.
        let values: Vec<(Name, f64)> = match step {
            Some(_) => Vec::new(),
            None => offer
                .techs
                .iter()
                .map(|&tech| (tech, self.tech_value(g, pid, &tech, plan.strategy)))
                .collect(),
        };
        // `boosted-bargain-first-2` enters only here, with no step toward a
        // goal, and may replace the ordinary fallback only with a one-turn
        // boosted node of nearly equal board value. `boost-first-research-2`
        // sits behind it at the same seam: the boost-in-hand scale as a
        // tie-break among comparable candidates, never over a forced goal.
        // See `advanced/boost_research.rs`.
        let tech = match &step {
            Some(step) => step.tech,
            None => {
                let ordinary = most_valuable(&values)?;
                self.boosted_bargain_tech_2(g, pid, plan.strategy, &offer.techs, &ordinary)
                    .unwrap_or(ordinary)
            }
        };
        if under_way && !goals.interrupts.allow(tech, goal) {
            return None;
        }
        if self.journal().wants(crate::reasoning::Level::Decision) {
            let why = match &step {
                Some(step) => self.technology_reason(g, pid, &goals, step),
                None => worth_reason(&values, tech, plan.strategy),
            };
            think!(self.journal(), Research, Decision, "Researching {}", plain(&tech); "{why}");
        }
        Some(tech)
    }

    fn research_interrupts(&self, g: &Game, pid: usize) -> Interrupts {
        let revealed_launch = self.revealed_launch_research_switch(g, pid);
        let walls = self.capital_walls_research_switch(g, pid);
        let archers = self.capital_archers_research_switch(g, pid);
        let prophet = self.prophet_site_research_switch(g, pid);
        let ranged_duel_defense = self.native_duel_ranged_defense_goal(g, pid);
        let duel_walls = self.native_duel_capital_wall_research(g, pid);
        let war_castle = match duel_walls {
            Some(_) => None,
            None => self.war_castle_research(g, pid),
        };
        let post_peace_masonry = self.post_peace_masonry_research_switch(g, pid);
        Interrupts {
            revealed_launch,
            walls,
            archers,
            prophet,
            ranged_duel_defense,
            war_castle,
            capital_walls: duel_walls.or(war_castle),
            post_peace_masonry,
        }
    }

    fn technology_goals(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        interrupts: Interrupts,
    ) -> TechnologyGoals {
        // Explicit evaluator targets and the adaptive live plan must drive the
        // same prerequisite search.  Previously only `victory_target` enabled
        // milestone routing, so a normal spectator AI could correctly assess
        // Science or Culture yet wander through generic unlocks indefinitely.
        let objective = self.decision_objective(plan.strategy);
        let science_commitment = objective == GrandStrategy::Science
            || self.diplomatic_science_backup(g, pid, plan)
            || (self.science_drive_active() && plan.strategy != GrandStrategy::Recovery);
        let science_lane_active = self.victory_target == Some(VictoryTarget::Science)
            || self.phase_specialization_active(g)
            || self.science_drive_active();
        let first_launch = self.first_launch_research_goal(g, pid);
        let chemistry =
            self.chemistry_before_the_rocket_goal(g, pid, objective, science_lane_active);
        let science_victory = first_launch.or_else(|| {
            science_lane_active
                .then(|| Self::science_victory_tech_goal(g, pid, objective))
                .flatten()
        });
        let great_person = BasicAi::live_great_person_tech_goal(g, pid);
        let culture_education = self.culture_education_goal(g, pid);
        let culture_road = self.culture_road_trigger_tech(g, pid);
        let science_harbor = self.science_harbor_research_goal(g, pid, objective);
        let luxury = self.unconnected_luxury_tech(g, pid);
        let barbarian_upgrade = (self.base.barbarian_tactics_enabled()
            && (objective != GrandStrategy::Science || self.barbarian_research_is_urgent(g, pid)))
        .then(|| self.barbarian_research_upgrade_goal(g, pid))
        .flatten();
        let opening_archery = self.opening_archery_goal(g, pid);
        let capital_archers = self.capital_archers_research_goal(g, pid);
        let edge_unit = self.edge_unit_research_goal(g, pid);
        let border_masonry = self.border_masonry_research(g, pid);
        let post_peace_masonry = self.post_peace_masonry_research(g, pid);
        let city_walls = self
            .frontier_walls_research_goal(g, pid)
            .or_else(|| self.defensive_walls_research_goal(g, pid, plan))
            .or(border_masonry)
            .or(post_peace_masonry);
        let standing_army_fuel = self.standing_army_fuel_goal(g, pid);
        let arms_continuity = self.wartime_arms_continuity_goal(g, pid, plan);
        let frontier_archers = self.frontier_archers_goal(g, pid);
        // Once a Culture seat reaches its late-game tourism civics
        // (`conservation`, `cultural_heritage`, or its Rock Band civic) with
        // no city currently threatened, let optional wartime army upgrades and
        // multi-tech `industrialization` detours yield so `flight` -> `radio`
        // -> `computers` (+25% Tourism, Broadcast Centers, Seaside Resorts,
        // and Flight improvement Tourism) are not delayed 30+ turns. Still
        // keep Steel / modernization ahead when actively outnumbered at war
        // against a major or when Steel itself is immediately available at war.
        let culture_has_tourism_civic = g.players[pid].civics.contains(&Self::rock_band_civic(g))
            || g.players[pid]
                .civics
                .contains(&crate::name!("conservation"))
            || g.players[pid]
                .civics
                .contains(&crate::name!("cultural_heritage"));
        let culture_war_needs_steel = g.at_war_with_a_major(pid)
            && !g.players[pid].techs.contains(&crate::name!("steel"))
            && (plan.strategy == GrandStrategy::Recovery
                || g.available_techs(pid).contains(&crate::name!("steel"))
                || g.player_city_ids(pid).into_iter().any(|cid| {
                    let city = &g.cities[&cid];
                    city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 10
                })
                || g.players.iter().any(|rival| {
                    rival.id != pid
                        && rival.alive
                        && rival.is_major()
                        && g.is_at_war(pid, rival.id)
                        && g.military_power(rival.id) >= g.military_power(pid) * 0.80
                }));
        let culture_tourism_preempts_modernization = self.plays_planning_rules()
            && objective == GrandStrategy::Culture
            && self.phase_specialization_active(g)
            && plan.threatened_city.is_none()
            && culture_has_tourism_civic
            && !culture_war_needs_steel
            && !g.players[pid].techs.contains(&crate::name!("computers"));
        // Once a planning Science seat already holds its industrial/research
        // base (`industrialization` + `chemistry` or `scientific_theory`) and
        // is pushing toward `rocketry` with no threatened/falling cities and
        // no recent attack on home cities, keep `rocketry` ahead of multi-step
        // wartime modernization detours (`advanced_ballistics`, `refining`,
        // `combustion`, `combined_arms`). Still keep `steel` (Urban Defenses)
        // ahead when at war without Steel and either Steel is immediately
        // available or a wartime rival fields >= 2x our military power.
        let raw_modernization = self
            .wartime_modernization_tech(g, pid)
            .filter(|tech| !self.modernization_yields_to_the_breaker(g, pid, *tech));
        let modernization_missing_steps = raw_modernization.map_or(0, |tech| {
            g.rules
                .tech_ancestors
                .get(tech.as_str())
                .into_iter()
                .flatten()
                .map(|node| Name::new(node))
                .chain(std::iter::once(tech))
                .filter(|node| !g.players[pid].techs.contains(node))
                .count()
        });
        let has_steel = g.players[pid].techs.contains(&crate::name!("steel"));
        // Live Series 4 Game 5 (MoonshotMaven t113-t144): even with Steel
        // (400-HP Urban Defenses empire-wide), Industrialization, and
        // Scientific Theory already known, a recently attacked border city
        // handed the research slot to a 7-tech `guidance_systems` army upgrade
        // chain instead of finishing Chemistry (Research Labs) and Rocketry.
        // Keep short (1-2 step) upgrades active when a city is under fire, but
        // never let a >= 3-tech Information-Era chain hijack Chemistry/Rocketry
        // once Steel already secures Urban Defenses.
        let science_war_needs_steel_or_defense = g.at_war_with_a_major(pid)
            && ((g.player_city_ids(pid).into_iter().any(|cid| {
                let city = &g.cities[&cid];
                city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 6
            }) && !(has_steel && modernization_missing_steps >= 3))
                || (!has_steel
                    && (g.available_techs(pid).contains(&crate::name!("steel"))
                        || g.players.iter().any(|rival| {
                            rival.id != pid
                                && rival.alive
                                && rival.is_major()
                                && g.is_at_war(pid, rival.id)
                                && g.military_power(rival.id) >= g.military_power(pid) * 2.0
                        }))));
        let science_near_rocketry_preempts_modernization = self.plays_planning_rules()
            && (objective == GrandStrategy::Science
                || self.active_victory_target(g) == Some(VictoryTarget::Science))
            && self.phase_specialization_active(g)
            && plan.threatened_city.is_none()
            && !Self::our_cities_falling(g, pid)
            && !g.players[pid].techs.contains(&crate::name!("rocketry"))
            && g.players[pid]
                .techs
                .contains(&crate::name!("industrialization"))
            && (g.players[pid].techs.contains(&crate::name!("chemistry"))
                || g.players[pid]
                    .techs
                    .contains(&crate::name!("scientific_theory")))
            && !science_war_needs_steel_or_defense;
        let modernization = (!culture_tourism_preempts_modernization
            && !self.x_upgrade_waits(modernization_missing_steps)
            && !science_near_rocketry_preempts_modernization)
            .then_some(raw_modernization.map(Name::as_str))
            .flatten();
        let wartime_defense_lifeline = self.wartime_defense_lifeline_goal(g, pid, plan);
        let wartime_recovery = self.plays_planning_rules()
            && plan.strategy == GrandStrategy::Recovery
            && g.at_war_with_a_major(pid);
        let production = self
            .production_first_tech_goal(g, pid)
            .or_else(|| self.named_production_technology_goal(g, pid, plan))
            .filter(|tech| {
                (!wartime_recovery
                    || *tech != crate::name!("industrialization")
                    || g.available_techs(pid).contains(tech))
                    && (!culture_tourism_preempts_modernization
                        || g.available_techs(pid).contains(tech))
            });
        let domination_campus = self.domination_campus_unlock_goal(g, pid);
        let domination_education = self.domination_education_goal(g, pid);
        let education_before_modernization = Self::domination_education_ahead_of_modernization(
            g,
            pid,
            domination_education,
            modernization,
        );
        let every_lane_campus = self.every_lane_campus_unlock_goal(g, pid);
        let standing_archers_machinery = self.standing_archers_machinery_goal(g, pid);
        let science_writes_first = self.science_seat_writes_first_goal(g, pid);
        let writes_before_long_chains =
            self.science_seat_writes_before_long_chains(g, pid, modernization);
        let endgame = self.science_endgame_research_goal(g, pid);
        let endgame_preempts_war = self.science_endgame_research_preempts_wartime(g, pid, endgame);
        let window = self.decisive_window(g, pid, plan);
        let decisive_window = self.decisive_window_research_goal(g, pid, window.as_ref());
        if self.decisive_window && decisive_window.is_none() {
            self.explain_idle_window(g, window.as_ref());
        }
        let native_line = self.native_three_seat_defender_goal(g, pid);
        let religious_crossing = plan.strategy != GrandStrategy::Recovery
            && plan.threatened_city.is_none()
            && self.religion_corps_needs_ocean(g, pid);
        let founder_crossing = plan.strategy != GrandStrategy::Recovery
            && plan.threatened_city.is_none()
            && self.religion_founder_needs_the_ocean(g, pid);
        let prophet_astrology = self.prophet_site_astrology(g, pid);
        TechnologyGoals {
            objective,
            science_commitment,
            science_lane_active,
            interrupts,
            capital_archers: capital_archers.map(Name::as_str),
            city_walls: city_walls.map(Name::as_str),
            border_masonry: border_masonry.map(Name::as_str),
            post_peace_masonry: post_peace_masonry.map(Name::as_str),
            opening_archery: opening_archery.map(Name::as_str),
            native_line,
            edge_unit: edge_unit.map(Name::as_str),
            prophet_astrology: prophet_astrology.map(Name::as_str),
            window,
            decisive_window: decisive_window.map(Name::as_str),
            air: std::cell::OnceCell::new(),
            religious_crossing,
            founder_crossing,
            standing_army_fuel: standing_army_fuel.map(Name::as_str),
            arms_continuity: arms_continuity.map(Name::as_str),
            barbarian_upgrade: barbarian_upgrade.map(|tech| Name::new(&tech).as_str()),
            frontier_archers: frontier_archers.map(Name::as_str),
            modernization,
            wartime_defense_lifeline,
            first_launch,
            endgame,
            endgame_preempts_war,
            science_writes_first,
            writes_before_long_chains,
            production,
            luxury,
            domination_campus,
            domination_education,
            education_before_modernization,
            every_lane_campus,
            standing_archers_machinery,
            science_harbor,
            chemistry,
            science_victory,
            great_person: great_person.map(|tech| Name::new(&tech).as_str()),
            culture_education,
            culture_road,
        }
    }

    /// Say what the window reads when it does not take the slot, so a live
    /// readout can tell "already armed" from "nothing in reach".
    fn explain_idle_window(&self, g: &Game, window: Option<&decisive_window::DecisiveWindow>) {
        if !self.journal().wants(crate::reasoning::Level::Detail) {
            return;
        }
        match window {
            Some(window) if window.tech_goal.is_some() => {
                think!(self.journal(), Research, Detail, "decisive-window: yields to the faith veto";
                       "{} is owed for {}, but a rival faith is at the bar and Astrology comes first",
                       plain(window.tech_goal.map_or("", Name::as_str)),
                       plain(window.assault.as_str()))
            }
            Some(window) => {
                think!(self.journal(), Research, Detail, "decisive-window: open";
                       "{} beats {}'s best defender ({:.0}) by {:.0}{}",
                       plain(window.assault.as_str()),
                       g.players[window.target].civ,
                       window.defender,
                       window.margin,
                       opens_the_walls(window))
            }
            None => {
                think!(self.journal(), Research, Detail, "decisive-window: no package";
                       "nothing this civilization can train beats the target by {:.0} and opens its walls within {} turns of research",
                       decisive_window::DECISIVE_MARGIN,
                       g.standard_duration(decisive_window::DECISIVE_RESEARCH_HORIZON))
            }
        }
    }

    /// What there is to choose among whatever the ladder says: the rolling era
    /// window's technologies, and those a goal reaches past it for.
    fn technologies_on_offer(&self, g: &Game, pid: usize, goals: &TechnologyGoals) -> OnOffer {
        let mut available = BasicAi::era_window_techs(g, pid);
        admit(&mut available, goals.interrupts.ranged_duel_defense);
        if let Some(goal) = goals.endgame {
            self.admit_steps(g, pid, goal, &mut available);
        }
        admit(&mut available, goals.culture_road.map(|(tech, _)| tech));
        // The rolling window protects unattended research from leaving
        // an old branch behind. An explicit Science target (or an
        // adaptive seat that is already driving) is a different contract:
        // when the next victory milestone is already legal, do not make
        // it wait for unrelated backlog just because its era is outside
        // that floor. Prerequisites still come through the normal window;
        // this only admits the exact, already-unlocked milestone. Keep live
        // Great Person backfill on the original picker: those seats
        // intentionally clear the old branch before resuming their long
        // Science beeline.
        let milestone = goals
            .science_victory
            .filter(|goal| {
                goals.great_person.is_none()
                    && (self.victory_target == Some(VictoryTarget::Science)
                        || self.science_drive_active())
                    && !available.iter().any(|tech| tech.as_str() == *goal)
            })
            .and_then(|goal| {
                g.available_techs(pid)
                    .into_iter()
                    .find(|tech| tech.as_str() == goal)
            });
        admit(&mut available, milestone);
        OnOffer {
            techs: available,
            milestone,
        }
    }

    /// Offer every legal step toward `goal`, itself included.
    fn admit_steps(&self, g: &Game, pid: usize, goal: &str, available: &mut Vec<Name>) {
        let steps = g.available_techs(pid);
        admit(
            available,
            steps
                .into_iter()
                .filter(|tech| self.tech_leads_to(g, tech, goal)),
        );
    }

    /// The ladder: the first goal that wants the slot. The cities first, then
    /// what one cheap unlock opens, then war and the launch, then the lane.
    fn forced_technology(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        goals: &TechnologyGoals,
    ) -> Option<&'static str> {
        self.city_defense_technology(g, pid, goals)
            .or_else(|| self.early_unlock_technology(g, pid, goals))
            .or_else(|| self.x_labs_first(g, pid, plan))
            .or_else(|| self.war_technology(g, pid, plan, goals))
            .or_else(|| self.lane_technology(g, pid, goals))
            // Last, so no lane loses its own opening to it: a Campus building
            // the empire is already equipped for but cannot reach. This is the
            // only goal here that exists because the target is **absent from
            // the candidate list**, not because it ranks below something else —
            // see `unreachable_science_building_tech`. `step_toward` walks
            // the cheapest legal step toward it, which is what crosses the
            // worthless prerequisite the argmax will never take on merit.
            .or_else(|| {
                goals
                    .science_lane_active
                    .then(|| self.unreachable_science_building_tech(g, pid))
                    .flatten()
            })
    }

    fn city_defense_technology(
        &self,
        g: &Game,
        pid: usize,
        goals: &TechnologyGoals,
    ) -> Option<&'static str> {
        // `capital-archers-before-the-surprise`: 25 Science and an
        // upgrade land in 7-8 turns, Masonry and the walls in 17-18;
        // Athens (093423Z) and Uruk (093657Z) fell with their walls
        // at 34 and 35 of 40 and Archery still to come.
        if goals.capital_archers.is_some() {
            return goals.capital_archers;
        }
        // `capital-walls-before-the-surprise`: Masonry for the capital
        // goes ahead of the opening Archery too. 040735Z's slot opened
        // at turn 11 to eight turns of Archery, which left the walls
        // at about turn 31 against a capture at 29.
        if goals.city_walls.is_some()
            && (self.capital_walls_research_threat(g, pid).is_some()
                || self.frontier_walls_research_goal(g, pid).is_some())
        {
            return goals.city_walls;
        }
        goals
            .opening_archery
            .or(goals.city_walls)
            .or(goals.interrupts.capital_walls.map(Name::as_str))
            .or(goals.interrupts.ranged_duel_defense.map(Name::as_str))
            .or(goals.native_line.map(|defender| defender.tech.as_str()))
    }

    /// Cheap unlocks that go ahead of every beeline.
    fn early_unlock_technology(
        &self,
        g: &Game,
        pid: usize,
        goals: &TechnologyGoals,
    ) -> Option<&'static str> {
        // `edge-unit-takes-the-soft-city`: behind the walls, the
        // opening Archery and the openings above, ahead of every lane
        // beeline. See `advanced/edge_unit_takes_the_soft_city.rs`.
        if goals.edge_unit.is_some() {
            return goals.edge_unit;
        }
        // `diplo-match-point-beelines-the-points`: from match point the
        // last points in the tree, whatever the plan reads, ahead of
        // every war and lane goal below. Live Immortal
        // civvis-20261031T011801Z stood on 19 of 20 from t172 while
        // Rocketry (`domination-siege-research`), Guidance Systems (the
        // wartime modernization) and then the counter plan's Satellites
        // and Electricity took the slot; Seasteads started at t201 and
        // Rome won on Science at t205. Behind only the walls and the
        // opening Archery, which are done long before the bar. Exact
        // no-op while the gene is off.
        if let Some(point) = self.diplo_match_point_tech(g, pid) {
            return Some(point);
        }
        // `prophet-builds-its-site`: a Prophet held or two turns away
        // founds only on a Holy Site, and one cheap Ancient node opens
        // it. Behind every city defence above. See `advanced/prophet_site.rs`.
        if goals.prophet_astrology.is_some() {
            return goals.prophet_astrology;
        }
        if g.players[pid].techs.contains(&crate::name!("astrology")) {
            return None;
        }
        // `byzantium-plays-its-lane`: see
        // `advanced/byzantium_plays_its_lane.rs`.
        if self.taxis_kit(g, pid) && g.players[pid].religion.is_none() {
            return Some("astrology");
        }
        // `found-against-a-rival-faith`: one cheap Ancient node opens
        // the Prophet race a rival faith has made worth running. See
        // `advanced/faith_veto.rs`.
        (self.faith_veto_due(g, pid)
            && self.prophet_race_enterable_for(g, pid, self.victory_target))
        .then_some("astrology")
    }

    /// What the war needs, what a launch under way needs, and the unlocks
    /// neither may put off.
    /// Whether a wartime major poses a genuine home-war threat (rather than a
    /// distant across-the-ocean phony war): at least one wartime major either
    /// has a visible land soldier within 10 tiles of our cities, holds a city
    /// within 14 tiles of ours (land-marchable neighbor), or we have a
    /// threatened/recently-attacked city.
    fn wartime_major_in_home_reach(&self, g: &Game, pid: usize, plan: &StrategicPlan) -> bool {
        let Some(player) = g.players.get(pid) else {
            return false;
        };
        if !player.is_major() {
            return false;
        }
        let our_power = g.military_power(pid).max(1.0);
        let wartime_enemies: Vec<usize> = g
            .players
            .iter()
            .filter(|other| {
                other.id != pid && other.alive && other.is_major() && g.is_at_war(pid, other.id)
            })
            .map(|other| other.id)
            .collect();
        if wartime_enemies.is_empty() {
            return false;
        }
        let strongest_enemy_power = wartime_enemies
            .iter()
            .map(|&other| g.military_power(other))
            .fold(0.0_f64, f64::max);
        if strongest_enemy_power < our_power * 1.1 && plan.strategy != GrandStrategy::Recovery {
            return false;
        }
        let city_ids = g.player_city_ids(pid);
        if city_ids.is_empty() {
            return false;
        }
        let recently_attacked = city_ids.iter().any(|cid| {
            let last = g.cities[cid].last_attacked;
            last > 0 && g.turn.saturating_sub(last) <= 8
        });
        if plan.threatened_city.is_some() || recently_attacked {
            return true;
        }
        if plan.strategy != GrandStrategy::Recovery {
            return false;
        }
        let visible = g.player_visibility(pid);
        let enemy_unit_near = g.units.values().any(|unit| {
            wartime_enemies.contains(&unit.owner)
                && visible.contains(&unit.pos)
                && g.rules.units.get(unit.kind).is_some_and(|spec| {
                    spec.class == "military"
                        && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                })
                && city_ids
                    .iter()
                    .any(|cid| g.wdist(g.cities[cid].pos, unit.pos) <= 10)
        });
        if enemy_unit_near {
            return true;
        }
        // Only check cities revealed to `pid` (tournament-legal explored map).
        let explored = &player.explored;
        g.cities.values().any(|enemy_city| {
            wartime_enemies.contains(&enemy_city.owner)
                && explored.contains(&enemy_city.pos)
                && city_ids
                    .iter()
                    .any(|cid| g.wdist(g.cities[cid].pos, enemy_city.pos) <= 14)
        })
    }

    fn war_technology(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        goals: &TechnologyGoals,
    ) -> Option<&'static str> {
        // Once Moon Landing is queued or complete, the remaining Space Race
        // milestones (Nanotechnology, Smart Materials, Offworld Mission) are
        // the direct victory clock and outrank offensive decisive-window or
        // air-surge detours (such as Stealth Technology for Jet Bombers).
        let post_moon_endgame_preempts = self.plays_planning_rules()
            && goals.endgame_preempts_war
            && (g.players[pid]
                .science_projects
                .contains("launch_moon_landing")
                || Self::science_project_is_queued(g, pid, "launch_moon_landing"))
            && goals
                .endgame
                .is_some_and(|goal| g.rules.space_race_techs()[2..].contains(&goal));
        if post_moon_endgame_preempts {
            let air = goals.air.get_or_init(|| {
                let surge = self
                    .air_surge_research_goal(g, pid)
                    .filter(|_| !(self.x_set("no_wing") && goals.objective == GrandStrategy::Science));
                let ground = self.native_duel_ground_recovery_goal(g, pid, plan, surge);
                AirResearch {
                    ground,
                    goal: ground.map(Name::as_str).or(surge),
                }
            });
            if air.ground.is_none() {
                return goals.endgame;
            }
        }
        // `decisive-window`, ahead of the air surge: a package whose
        // assault and breaker already beat the target needs no
        // research and yields the slot, and once the target reaches
        // Urban Defenses the Bomber is itself a priced breaker, so the
        // two goals converge rather than compete. Live King: every
        // breaker arrived one wall tier late while the surge and the
        // one-step modernization owned research.
        if goals.decisive_window.is_some() {
            return goals.decisive_window;
        }
        // `engineering-for-capped-fresh-water`: behind the breaker and
        // ahead of the air surge and every lane beeline, a technology a
        // turn or two away that unlocks the Aqueducts two capped
        // cities are waiting on. One-shot: it ends once known. See
        // `advanced/engineering_for_capped_fresh_water.rs`.
        if let Some(pick) = self.capped_fresh_water_engineering_goal(g, pid) {
            return Some(self.capped_engineering_pick(&pick));
        }
        // Live Series 3 Game 4 p3 SiegeTheDay (t88..t138, 19 Archers, city
        // strike 25, Iron Working + Machinery = 2-3t of Science) and 20/57
        // filmed seats hitting Industrial without Machinery: when
        // `standing_archers_machinery` is already active (which gates on
        // `plays_planning_rules()`, >= 3 Archers or 2 with Machinery ready,
        // city strike < 40, Apprenticeship/Engineering/war, and an active
        // threat) and Machinery is a short detour, take it ahead of long
        // multi-tech `air_surge` and `Industrialization` chains instead of
        // starving it in `lane_technology` until the Modern era.
        let quick_standing_machinery = goals.standing_archers_machinery.is_some_and(|_| {
            let science = Self::war_science_per_turn(g, pid);
            let remaining = Self::war_remaining_research_cost(g, pid, crate::name!("machinery"));
            let turns = (remaining / science).ceil();
            let archers = Self::archers_for_crossbows(g, pid);
            turns > 0.0
                && (turns <= g.game_speed.scale(6.0)
                    || (archers >= 6 && turns <= g.game_speed.scale(10.0)))
        });
        // The air surge's beeline. Behind the Taxis religion
        // opening, ahead of everything else: three technologies is
        // the whole appointment, and a lane goal that displaces one
        // of them turns the surge into a research plan that never
        // launches. See `advanced/air_surge.rs`.
        let air = goals.air.get_or_init(|| {
            let surge = self
                    .air_surge_research_goal(g, pid)
                    .filter(|_| !(self.x_set("no_wing") && goals.objective == GrandStrategy::Science));
            let ground = self.native_duel_ground_recovery_goal(g, pid, plan, surge);
            AirResearch {
                ground,
                goal: ground.map(Name::as_str).or(surge),
            }
        });
        let air_imminent = air.goal == Some("advanced_flight")
            && g.available_techs(pid)
                .contains(&crate::name!("advanced_flight"))
            && (Self::war_remaining_research_cost(g, pid, crate::name!("advanced_flight"))
                / Self::war_science_per_turn(g, pid))
            .ceil()
                <= 2.0;
        if air.goal.is_some() {
            if quick_standing_machinery
                && air.ground.is_none()
                && !air_imminent
                && !goals.endgame_preempts_war
                && goals.standing_army_fuel.is_none()
            {
                return goals.standing_archers_machinery;
            }
            return air.goal;
        }
        // `religion-founder-heads-for-the-ocean`: the whole way to
        // Cartography, not only its last step. See
        // `advanced/religion_founder_heads_for_the_ocean.rs`.
        if goals.founder_crossing && !Self::barbarian_field_attack_is_imminent(g, pid) {
            return Some("cartography");
        }
        // Sweden t85 had Cartography available, three rivals
        // unmet and two charged spreaders. A remote raider and
        // then a tile improvement put the crossing off until t104.
        // Only move the final, available step up. Direct threats
        // and earlier defense priorities still have first call.
        if goals.religious_crossing
            && pid == crate::game::MIRRORED_SEAT
            && !g.host_observed.is_empty()
            && g.available_techs(pid)
                .contains(&crate::name!("cartography"))
            && !Self::barbarian_field_attack_is_imminent(g, pid)
        {
            return Some("cartography");
        }
        // A committed launch chain has already paid for its Spaceport
        // and serial projects. Finish the next science rung before an
        // optional standing-army upgrade, so a Recovery turn cannot
        // strand the expedition without its next launch or laser tech.
        if goals.endgame_preempts_war {
            return goals.endgame;
        }
        let army = goals
            .standing_army_fuel
            // Hold an already-started wartime Machinery/Apprenticeship
            // chain under a >=2x major war or border invasion so barbarian
            // anti-cav detours or peacetime techs cannot abandon it.
            .or(goals.arms_continuity)
            // A nearby barbarian with a materially stronger unit is an
            // immediate modernization problem, even when the empire is
            // pursuing Science or another peaceful victory. The goal is
            // the strongest upgrade supported by the army already in the
            // field; `step_toward` walks its prerequisites.
            .or(goals.barbarian_upgrade)
            // A hostile neighbour can be close enough to justify the
            // upgrade path while we still have time to research it.
            .or(goals.frontier_archers);
        if army.is_some() {
            return army;
        }
        // `culture-faith-site-per-theater-3`: the Holy Site's unlock
        // ahead of the production technologies, never ahead of a
        // launch, wartime-upgrade, siege or endgame goal. See
        // `advanced/culture_faith_sources.rs`.
        if goals.first_launch.is_none()
            && goals.modernization.is_none()
            && goals.endgame.is_none()
            && g.players[pid].techs.len() >= PROPHET_RACE_OPENING_TECHS
            && self.culture_faith_astrology_first(g, pid)
        {
            return Some("astrology");
        }
        // `science-seat-writes-first`: finish the two-tech Ancient
        // Writing unlock before starting a multi-tech wartime
        // modernization chain (e.g. Bronze Working -> Machinery) or a
        // worked-tile production detour (e.g. Construction). One-step
        // immediate military upgrades, walls, Archery, barbarians, and
        // fuel still outrank it.
        // During an outmatched neighboring home war, resource-free city-lift /
        // Urban-Defenses lifelines (`Machinery`, `Ballistics`, `Steel`) outrank
        // the long `Industrialization` chain (`Shipbuilding..Industrialization`),
        // while leaving core `Apprenticeship` and `Education` untouched.
        let lifeline_preempts_long_prod = (goals.wartime_defense_lifeline.is_some()
            || goals.standing_archers_machinery.is_some())
            && !goals
                .production
                .is_some_and(|tech| matches!(tech.as_str(), "apprenticeship" | "education"));
        let production_slot = (!lifeline_preempts_long_prod)
            .then_some(goals.production.map(Name::as_str))
            .flatten();
        goals
            .writes_before_long_chains
            .or(production_slot)
            // An owned Rocketry commits the first launch through Recovery
            // and optional modernization; urgent defenses remain above.
            .or(goals.first_launch)
            // `education-follows-the-library`: Education (or a step at
            // most two short of it) takes the modernization's slot, behind
            // everything above. See `research/domination_education.rs`.
            .or(goals.education_before_modernization)
            .or(goals.religious_crossing.then_some("cartography"))
            .or(goals.modernization)
            .or(goals.wartime_defense_lifeline)
            .or(goals.standing_archers_machinery)
            .or(goals.production.map(Name::as_str))
            // Once the late launch chain is committed, finish its remaining
            // research before optional economic and bargain detours.
            .or(goals.endgame)
    }

    /// The economy's unlocks, then the lane's own.
    fn lane_technology(
        &self,
        g: &Game,
        pid: usize,
        goals: &TechnologyGoals,
    ) -> Option<&'static str> {
        let known = &g.players[pid].techs;
        if goals.science_writes_first.is_some() {
            return goals.science_writes_first;
        }
        // `culture-faith-site-per-theater`: a Culture seat with a
        // standing Theater Square takes it too, so its Holy Sites can
        // start when the Faith sources open. See
        // `advanced/culture_faith_sources.rs`.
        if (self.prophet_race_enterable_for(g, pid, self.victory_target)
            || self.astrology_before_the_second_city_due(g, pid)
            || self.culture_faith_astrology_due(g, pid))
            && known.len() >= PROPHET_RACE_OPENING_TECHS
            && !known.contains(&crate::name!("astrology"))
        {
            return Some("astrology");
        }
        // `connect-the-luxury`: Irrigation and Sailing are dead-end
        // branches no lane goal is an ancestor of, so no beeline ever
        // reaches them — nine live King games researched Irrigation
        // 0 times by t150 while owning a mean 3.1 unimproved
        // Plantation or sea luxuries within three tiles of a city,
        // and ran Displeased on 48 % of city-turns (−10 % on every
        // yield, ≈1,150 yield points a game). Take the cheapest
        // connecting tech once the opening is in; the beeline
        // resumes the turn it lands.
        if goals.luxury.is_some() && known.len() >= PROPHET_RACE_OPENING_TECHS {
            return goals.luxury;
        }
        let named = goals
            // Two founded cities can invest in campuses. Finish their
            // unlock before optional bargains and generic branch scores.
            .domination_campus
            // `education-follows-the-library`: the Universities those
            // campuses are ready for, in the same slot. See
            // `research/domination_education.rs`.
            .or(goals.domination_education)
            // `campus-unlock-every-lane`: the same unlock for a Culture,
            // Religion or adaptive seat, which otherwise has no Writing
            // goal at all. See `advanced/campus_unlock.rs`.
            .or(goals.every_lane_campus)
            .or(goals.science_harbor)
            .or(goals.standing_archers_machinery)
            .or(goals.chemistry)
            .or(goals.science_victory)
            .or(goals.great_person)
            // Libraries are a paid-for foundation for the Culture lane's
            // expensive tourism technologies. Open Universities before
            // its Printing/Radio chain; emergencies and military goals
            // above retain the slot, and existing research is untouched.
            .or(goals.culture_education)
            .or(goals.culture_road.map(|(tech, _)| tech.as_str()));
        if named.is_some() {
            return named;
        }
        // A committed seat with no Science goal left takes no other lane's.
        if goals.science_commitment && goals.science_lane_active {
            return Self::science_victory_tech_goal(g, pid, GrandStrategy::Science);
        }
        let first_unknown = |techs: &[&'static str]| {
            techs
                .iter()
                .copied()
                .find(|tech| !known.contains(&Name::new(tech)))
        };
        match goals.objective {
            GrandStrategy::Culture
                if self.phase_specialization_active(g)
                    || (self.plays_planning_rules() && g.world_era >= 3) =>
            {
                if self.plays_planning_rules() {
                    if g.world_era >= 5 {
                        first_unknown(&["printing", "flight", "steel", "radio", "computers"])
                    } else {
                        first_unknown(&["printing", "flight", "radio", "computers", "steel"])
                    }
                } else {
                    first_unknown(&["printing", "radio", "computers"])
                }
            }
            GrandStrategy::Diplomacy if self.phase_specialization_active(g) => {
                first_unknown(&["seasteads"])
            }
            GrandStrategy::Religion => {
                if self.plays_planning_rules() && g.world_era >= 4 {
                    first_unknown(&["astrology", "steel"])
                } else {
                    first_unknown(&["astrology"])
                }
            }
            _ => None,
        }
    }

    /// Offer the legal steps toward the goal that owns the slot where the
    /// rolling era window would leave them out.
    fn admit_toward(
        &self,
        g: &Game,
        pid: usize,
        goals: &TechnologyGoals,
        goal: &'static str,
        available: &mut Vec<Name>,
    ) {
        let owns = |other: Option<&'static str>| other == Some(goal);
        // The exact short wall unlock, which the host says is legal.
        admit(
            available,
            goals
                .interrupts
                .capital_walls
                .filter(|tech| owns(Some(tech.as_str()))),
        );
        // An appointed wing must be allowed to finish its already legal
        // breakthrough. The rolling era window otherwise strands Advanced
        // Flight behind unrelated Renaissance backlog after Radio lands.
        // Only the exact milestone is admitted; prerequisites and
        // higher-priority military goals keep their rules.
        let surge = match goals.air.get() {
            Some(air) => air.goal.filter(|_| air.ground.is_none()),
            None => self.air_surge_research_goal(g, pid),
        };
        if owns(surge) {
            // `air-surge-2`, Domination lane: every legal step on the
            // chain, not only the milestone. With one Medieval tech
            // unresearched the window ends at the Industrial era, so
            // Flight and Radio (Modern) never become candidates: live
            // King 20261001T022028Z researched Economics and Castles
            // at turns 119-123 between Steam Power and Flight, and
            // 225143Z researched Economics three techs from the
            // Bomber at turn 140.
            if self.air_surge_2 && self.active_victory_target(g) == Some(VictoryTarget::Domination)
            {
                self.admit_steps(g, pid, goal, available);
            } else {
                let legal = g.available_techs(pid);
                admit(
                    available,
                    legal.into_iter().filter(|tech| tech.as_str() == goal),
                );
            }
        }
        // The window's chain crosses eras the rolling window does not offer
        // yet (Military Science behind a Medieval backlog), and so do the edge
        // unit's, the wartime upgrades' and the threatened frontier's. An army
        // already consuming an unrevealed fuel cannot be supplied by unrelated
        // era backfill either.
        if owns(goals.decisive_window)
            || owns(goals.edge_unit)
            || owns(goals.standing_army_fuel)
            || owns(goals.arms_continuity.or(goals.frontier_archers))
            || owns(goals.standing_archers_machinery)
            || owns(goals.wartime_defense_lifeline)
            || (self.plays_planning_rules() && owns(goals.modernization))
            || (self.plays_planning_rules()
                && goals.objective == GrandStrategy::Culture
                && (self.phase_specialization_active(g) || g.world_era >= 3)
                && matches!(
                    goal,
                    "printing" | "flight" | "steel" | "radio" | "computers"
                ))
            || (goals.founder_crossing && goal == "cartography")
        {
            self.admit_steps(g, pid, goal, available);
        }
        // The committed first launch: only its available prerequisites.
        if owns(goals.first_launch) {
            self.admit_steps(g, pid, "satellites", available);
        }
        if owns(goals.chemistry) {
            self.admit_steps(g, pid, goal, available);
        }
        self.admit_science_chain_steps(g, pid, goals.science_victory, Some(goal), available);
        self.admit_offered_seasteads(g, pid, Some(goal), available);
    }

    /// Whether a wartime upgrade that needs Steel anyway takes its Steel
    /// branch first. Steel puts 400 walls round every city for no Production,
    /// and the upgrade costs the same in either order. `rhai5-ffa-20261227T061532Z`
    /// seat 5, turn 222: Rifling known, Replaceable Parts and Steel both 670
    /// toward Advanced Ballistics. Replaceable Parts went first, Steel came at
    /// 237, and five cities, the capital among them, fell from 230 to 235.
    fn steel_leads_the_modernization(&self, g: &Game, pid: usize, goal: &str) -> bool {
        self.plays_planning_rules()
            && !g.players[pid].techs.contains(&crate::name!("steel"))
            && self.tech_leads_to(g, "steel", goal)
            && g.player_city_ids(pid).iter().any(|cid| {
                !g.cities[cid]
                    .buildings
                    .contains(&crate::name!("renaissance_walls"))
            })
    }

    /// The step to take now toward `goal`, which owns the slot; `None` when
    /// nothing on offer leads there.
    fn step_toward(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        goals: &TechnologyGoals,
        goal: &'static str,
        offer: &OnOffer,
    ) -> Option<GoalStep> {
        let available = offer.techs.as_slice();
        let owns = |other: Option<&'static str>| other == Some(goal);
        // The recovery handoff has a direct, already-confirmed native
        // offer. It does not need an era-window detour or another route.
        let confirmed = goals
            .native_line_owning(goal)
            .map(|defender| defender.tech)
            .or(goals.recovery_ground());
        let direct = confirmed
            // An already-legal Science milestone outside the rolling window
            // is the one deliberate exception to the cheapest step.
            .or(offer.milestone.filter(|_| owns(goals.science_victory)))
            .or_else(|| {
                goals
                    .production
                    .filter(|tech| owns(Some(tech.as_str())))
                    .and_then(|tech| self.named_production_technology_step(g, pid, tech))
                    .filter(|tech| Self::host_offers_research(g, pid, *tech))
            });
        let step = direct.or_else(|| {
            let mut steps: Vec<Name> = available
                .iter()
                .copied()
                .filter(|tech| self.tech_leads_to(g, tech, goal))
                .collect();
            if owns(goals.modernization) && self.steel_leads_the_modernization(g, pid, goal) {
                let to_steel = |tech: &Name| self.tech_leads_to(g, tech, "steel");
                if steps.iter().any(to_steel) {
                    steps.retain(to_steel);
                }
            }
            self.next_step(g, pid, plan.strategy, steps, true)
        });
        // `hidden-goal-opens-the-future-tree`: a future-era goal the live
        // game has not revealed is reached by opening the hidden tree,
        // not by the simulator's own drawn prerequisites. See
        // `advanced/hidden_goal_opens_the_tree.rs`.
        let opening = match confirmed {
            Some(_) => None,
            None => self.hidden_goal_step(g, pid, goal).or_else(|| {
                (goal == "seasteads" && step.is_none())
                    .then(|| self.hidden_seasteads_fallback_step(g, pid))
                    .flatten()
            }),
        };
        let tech = if let Some(opening) = &opening {
            Some(opening.step)
        } else if direct.is_some() {
            direct
        } else {
            // `science-road-earns-its-eurekas`: on a Science seat's Rocketry
            // beeline a step whose Eureka is visibly coming waits for it. Only
            // the lane's own road goals: a defence, war or luxury goal's step
            // never waits. See `advanced/science_road_eurekas.rs`.
            let on_the_road = owns(goals.science_victory) || owns(goals.chemistry);
            let road_goal = on_the_road.then_some(goal);
            let step =
                self.science_road_tech_step(g, pid, available, step, road_goal, plan.strategy);
            // `congress-cartography-leads-the-beeline`: a goal Cartography
            // leads to takes its Cartography branch first while a Congress
            // seat has a major unmet. See
            // `advanced/congress_cartography_leads_the_beeline.rs`.
            self.congress_cartography_beeline_step(g, pid, plan.strategy, available, goal, step)
                .or(step)
        }?;
        if owns(goals.chemistry) {
            self.explain_chemistry_before_the_rocket(goal, tech.as_str());
        }
        Some(GoalStep {
            goal,
            tech,
            opening,
        })
    }

    /// Why `step` is taken, for the journal.
    fn technology_reason(
        &self,
        g: &Game,
        pid: usize,
        goals: &TechnologyGoals,
        step: &GoalStep,
    ) -> String {
        if let Some(opening) = &step.opening {
            return Self::hidden_goal_reason(step.goal, opening);
        }
        self.city_defense_reason(g, pid, goals, step.goal)
            .or_else(|| self.war_reason(g, pid, goals, step.goal))
            .unwrap_or_else(|| self.lane_reason(g, pid, goals, step.goal))
    }

    fn city_defense_reason(
        &self,
        g: &Game,
        pid: usize,
        goals: &TechnologyGoals,
        goal: &'static str,
    ) -> Option<String> {
        let owns = |other: Option<&'static str>| other == Some(goal);
        if owns(goals.interrupts.ranged_duel_defense.map(Name::as_str)) {
            return Some("native duel ranged defense: a visible gun and assault unit are near our cities, and our Archer line can reach and afford a quick upgrade".to_string());
        }
        if owns(goals.recovery_ground().map(Name::as_str)) {
            return Some("native duel recovery: fund a nearby standing-army upgrade before the longer Industrialization path".to_string());
        }
        if let Some(defender) = goals.native_line_owning(goal) {
            return Some(defender.reason());
        }
        if owns(goals.capital_archers) {
            if let Some(reason) = self.capital_archers_research_reason(g, pid) {
                return Some(reason);
            }
        }
        if owns(goals.opening_archery) {
            return Some(format!("the first range-two defender is needed against nearby barbarians; unlock {} before the economic beeline", plain(goal)));
        }
        if owns(goals.border_masonry) {
            if let Some(reason) = self.border_masonry_research_reason(g, pid) {
                return Some(reason);
            }
        }
        if owns(goals.post_peace_masonry) {
            if let Some(reason) = self.post_peace_masonry_research_reason(g, pid) {
                return Some(reason);
            }
        }
        if !owns(goals.city_walls) {
            return None;
        }
        if let Some((city, rival, ratio)) = self.frontier_walls_research_threat(g, pid) {
            return Some(format!(
                "frontier-walls-before-the-surprise: unlock Ancient Walls for {}; {} fields {ratio:.1}x our power and its soldier was seen near this frontier",
                g.cities[&city].name, g.players[rival].civ
            ));
        }
        // `capital-walls-before-the-surprise` names its own reason.
        Some(match self.capital_walls_research_threat(g, pid) {
            Some((rival, ratio)) => format!(
                "capital-walls-before-the-surprise: unlock Ancient Walls for the capital; {} fields {ratio:.1}x our power and its soldiers stood within {} tiles",
                g.players[rival].civ,
                capital_walls_before_the_surprise::CAPITAL_WATCH_TILES
            ),
            None => "unlock Ancient Walls for wartime recovery or a stronger hostile approaching an exposed city before the longer army upgrade path".to_string(),
        })
    }

    fn war_reason(
        &self,
        g: &Game,
        pid: usize,
        goals: &TechnologyGoals,
        goal: &'static str,
    ) -> Option<String> {
        let owns = |other: Option<&'static str>| other == Some(goal);
        let order = self.beeline_order();
        let toward = plain(goal);
        if owns(goals.edge_unit) {
            return Some(format!("edge-unit-takes-the-soft-city: the {order} step toward {toward}, which the edge unit outclassing a nearby rival city needs"));
        }
        if owns(goals.prophet_astrology) {
            return Some("prophet-builds-its-site: a Great Prophet of ours is here or two turns away, and no city can build the Holy Site it founds on".to_string());
        }
        if owns(goals.frontier_archers) {
            return Some(format!("frontier-walls-before-the-surprise: the {order} step toward Machinery for our Archers while a hostile neighbour with twice our strength is near a walled city"));
        }
        if owns(goals.barbarian_upgrade) {
            return Some(format!(
                "the {order} step toward {toward}, needed to catch a nearby barbarian army"
            ));
        }
        let window = goals.window.as_ref();
        if let Some(window) = window.filter(|window| owns(window.tech_goal.map(Name::as_str))) {
            return Some(format!(
                "decisive-window: the {order} step toward {toward}; {}{} {} {}'s best defender ({:.0}) by {:.0}{} in {:.0} turns",
                plain(window.assault.as_str()),
                if window.unique { " (our unique unit)" } else { "" },
                if window.margin >= decisive_window::DECISIVE_MARGIN {
                    "beats".to_string()
                } else {
                    format!("at {:.1}x their power faces", window.power_ratio)
                },
                g.players[window.target].civ,
                window.defender,
                window.margin,
                opens_the_walls(window),
                window.turns,
            ));
        }
        if owns(goals.interrupts.war_castle.map(Name::as_str)) {
            return Some("war-learns-the-castle: the next wall tier for the capital or a front city, at war with a major fielding at least our power".to_string());
        }
        if owns(goals.interrupts.capital_walls.map(Name::as_str)) {
            let warning = if g.is_at_war(pid, 1) {
                "a visible gun has an escort"
            } else {
                "a stronger hostile rival holds one of our original cities near the capital"
            };
            return Some(format!(
                "native duel capital fortification: the host quotes a quick unlock and {warning}"
            ));
        }
        if owns(goals.standing_army_fuel) {
            return Some(format!("the {order} step toward {toward}, needed to reveal fuel for the standing army with no reserve"));
        }
        if owns(goals.production.map(Name::as_str)) {
            return Some(format!("the {order} step toward {toward}, needed to unlock production on currently worked tiles"));
        }
        if goals.founder_crossing && goal == "cartography" {
            return Some(format!("religion-founder-heads-for-the-ocean: the {order} step toward Cartography, with a rival still to meet"));
        }
        if goals.religious_crossing && goal == "cartography" {
            return Some(format!("religion-seat-charts-the-rivals: the {order} step toward Cartography, with a major still unmet and spreaders ready to cross the ocean"));
        }
        if owns(goals.arms_continuity) {
            return Some(format!("wartime-arms-continuity: the {order} step toward {toward}, holding the wartime upgrade path under active invasion"));
        }
        if owns(goals.wartime_defense_lifeline) {
            return Some(format!(
                "wartime-defense-lifeline: the {order} step toward {toward} to raise city defense and resource-free defenders under an outmatched home war"
            ));
        }
        owns(goals.modernization).then(|| {
            format!(
                "the {order} step toward {toward}, needed to modernize the standing army at war"
            )
        })
    }

    fn lane_reason(
        &self,
        g: &Game,
        pid: usize,
        goals: &TechnologyGoals,
        goal: &'static str,
    ) -> String {
        let owns = |other: Option<&'static str>| other == Some(goal);
        let order = self.beeline_order();
        let toward = plain(goal);
        if owns(goals.science_writes_first) {
            return format!(
                "science-seat-writes-first: the {order} step toward {toward}, the Campus and Library unlock, now that the seat knows {} techs",
                g.players[pid].techs.len()
            );
        }
        if owns(goals.domination_campus) {
            return "unlock campuses for the expanding domination economy".to_string();
        }
        if owns(goals.domination_education) {
            let ready = Self::education_ready_campus_cities(g, pid);
            let ahead = match (goals.education_before_modernization, goals.modernization) {
                (Some(_), Some(chain)) => format!(
                    ", ahead of the wartime modernization chain toward {}",
                    plain(chain)
                ),
                _ => String::new(),
            };
            return format!(
                "education-follows-the-library: the {order} step toward {toward}{ahead}, opening Universities for {ready} Campus {} with a Library",
                if ready == 1 { "city" } else { "cities" }
            );
        }
        if owns(goals.standing_archers_machinery) {
            let archers = Self::archers_for_crossbows(g, pid);
            return format!(
                "the {order} step toward Machinery to upgrade {archers} standing Archer(s) into Crossbowmen and lift every city's ranged strike"
            );
        }
        if let Some((_, civic)) = goals.culture_road.filter(|(tech, _)| *tech == goal) {
            return format!(
                "culture-road-earns-its-inspirations: {toward} inspires {}, which the road to Cold War takes next",
                plain(&civic)
            );
        }
        self.beeline_reason(goal, goals.objective)
    }

    /// Standing Archers across any victory lane unlock `Machinery` once the
    /// Ancient opening is in: owning 3 Archers already earns the Machinery
    /// Eureka (Technologies.xml:476), Crossbowmen require zero strategic
    /// resources (Units.xml:798), and the first upgrade lifts every city's
    /// ranged strike from 25 to 40.
    pub(in crate::ai::advanced) fn standing_archers_machinery_goal(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<&'static str> {
        let player = g.players.get(pid)?;
        let machinery = crate::name!("machinery");
        if !self.plays_planning_rules()
            || !player.is_major()
            || player.techs.contains(&machinery)
            || !player.techs.contains(&crate::name!("archery"))
            || !player.techs.contains(&crate::name!("writing"))
            || player.techs.len() < 8
        {
            return None;
        }
        let archers = Self::archers_for_crossbows(g, pid);
        if archers < 2 {
            return None;
        }
        // Engineering alone still left Iron Working in the way at t70 of
        // civvis-20261224T012700Z. Count one step only when the seat could
        // pick Machinery itself, including on a host with a different tree.
        let one_step = g
            .rules
            .techs
            .get(machinery.as_str())
            .is_some_and(|spec| spec.requires.iter().all(|tech| player.techs.contains(tech)))
            && Self::host_offers_research(g, pid, machinery);
        if archers == 2 && !one_step {
            return None;
        }
        // If our cities already carry Crossbowman-or-better ranged strike, do
        // not backtrack off a victory tech line while at peace.
        let at_war = g.at_war_with_a_major(pid);
        if !at_war && Self::city_lift_basis(g, pid).1 >= 40.0 {
            return None;
        }
        // Only divert a peaceful victory beeline when an unfriendly stronger
        // major or active threat actually calls for the Crossbowman spike.
        let our_power = g.military_power(pid).max(1.0);
        let threatened = at_war
            || self.threatened_city(g, pid).is_some()
            || self.deterrence_threat(g, pid).is_some()
            || g.players.iter().any(|other| {
                other.id != pid
                    && other.alive
                    && other.is_major()
                    && player.met.contains(&other.id)
                    && !g.are_friends(pid, other.id)
                    && !g.are_allied(pid, other.id)
                    && g.military_power(other.id) >= our_power * 1.1
            });
        if !threatened {
            return None;
        }
        // Let Apprenticeship (Industrial Zones and +1 Mine production) land
        // first at peace unless Machinery is already one step away.
        if !one_step && !at_war && !player.techs.contains(&crate::name!("apprenticeship")) {
            return None;
        }
        let science = Self::war_science_per_turn(g, pid);
        let remaining = Self::war_remaining_research_cost(g, pid, machinery);
        let turns = (remaining / science).ceil();
        (turns > 0.0
            && turns <= g.game_speed.scale(20.0)
            && turns < f64::from(g.max_turns.saturating_sub(g.turn)))
        .then_some("machinery")
    }

    /// Empire-wide wartime defensive technology lifeline (`Machinery` ->
    /// `Ballistics` -> `Steel`) when pressed at home by a stronger major.
    /// Crossbowmen (40 ranged CS) and Field Cannons (60 ranged CS) require zero
    /// strategic resources (`Units.xml:798,809`) and immediately raise every
    /// city's ranged strike, while `Steel` grants automatic 400-HP Urban
    /// Defenses empire-wide for zero Production (`Technologies.xml:565-566`,
    /// `Modifiers.xml:2765-2767`).
    pub(in crate::ai::advanced) fn wartime_defense_lifeline_goal(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<&'static str> {
        if !self.plays_planning_rules() {
            return None;
        }
        let in_home_reach = self.wartime_major_in_home_reach(g, pid, plan);
        let player = g.players.get(pid)?;
        let wartime_enemies: Vec<usize> = g
            .players
            .iter()
            .filter(|other| {
                other.id != pid && other.alive && other.is_major() && g.is_at_war(pid, other.id)
            })
            .map(|other| other.id)
            .collect();
        if wartime_enemies.is_empty() {
            return None;
        }
        let city_ids = g.player_city_ids(pid);
        let known = &player.techs;
        let needs_urban_defenses = || {
            !known.contains(&crate::name!("steel"))
                && city_ids.iter().any(|cid| {
                    !g.cities[cid]
                        .buildings
                        .contains(&crate::name!("renaissance_walls"))
                })
        };
        let science = Self::war_science_per_turn(g, pid);
        let turns_left = f64::from(g.max_turns.saturating_sub(g.turn));
        let within = |tech: Name, standard_cap: f64| -> bool {
            let remaining = Self::war_remaining_research_cost(g, pid, tech);
            let turns = (remaining / science).ceil();
            turns > 0.0 && turns <= g.game_speed.scale(standard_cap) && turns < turns_left
        };
        let steel = crate::name!("steel");
        if !in_home_reach {
            // In the Modern+ era (`world_era >= 5`), start `Steel` (instant
            // 400-HP Urban Defenses empire-wide for zero Production) as soon
            // as an outgunned major war opens — waiting until enemy Tanks or
            // Artillery arrive inside home reach loses cities before Steel lands.
            let our_power = g.military_power(pid).max(1.0);
            let strongest_enemy_power = wartime_enemies
                .iter()
                .map(|&other| g.military_power(other))
                .fold(0.0_f64, f64::max);
            if g.world_era >= 5
                && (plan.strategy == GrandStrategy::Recovery
                    || strongest_enemy_power >= our_power * 0.90)
                && needs_urban_defenses()
                && within(steel, 38.0)
            {
                return Some("steel");
            }
            return None;
        }
        let visible = g.player_visibility(pid);
        let visible_enemy_cs = g
            .units
            .values()
            .filter(|unit| wartime_enemies.contains(&unit.owner) && visible.contains(&unit.pos))
            .filter_map(|unit| g.rules.units.get(unit.kind))
            .filter(|spec| {
                spec.class == "military" && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
            })
            .map(|spec| spec.strength.max(spec.ranged_attack_strength()))
            .fold(0.0_f64, f64::max);

        // 1. One-step Urban Defenses (`Rifling` already known -> `Steel`):
        // instant 400-HP walls in every city for zero Production.
        if known.contains(&crate::name!("rifling"))
            && needs_urban_defenses()
            && (g.world_era >= 4 || visible_enemy_cs >= 55.0)
            && within(steel, 18.0)
        {
            return Some("steel");
        }
        // 2. `Machinery` (Crossbowmen, 40 CS, zero strategic resources).
        let machinery = crate::name!("machinery");
        if !known.contains(&machinery)
            && known.len() >= 8
            && Self::city_lift_basis(g, pid).1 < 40.0
            && (g.world_era >= 2 || visible_enemy_cs >= 30.0)
            && within(machinery, 24.0)
        {
            return Some("machinery");
        }
        // 3. `Ballistics` (Field Cannons, 60 CS, zero strategic resources).
        // `ballistics` requires `metal_casting` (not `machinery`), so a seat
        // that already reached `metal_casting` or lifted city strike >= 40 via
        // Knights/Trebuchets/Bombards must still be allowed to climb into
        // Field Cannons and Urban Defenses (`steel`).
        let ballistics = crate::name!("ballistics");
        if (known.contains(&machinery)
            || known.contains(&crate::name!("metal_casting"))
            || Self::city_lift_basis(g, pid).1 >= 40.0)
            && !known.contains(&ballistics)
            && Self::city_lift_basis(g, pid).1 < 60.0
            && (g.world_era >= 4 || visible_enemy_cs >= 45.0)
            && within(ballistics, 30.0)
        {
            return Some("ballistics");
        }
        // 4. `Steel` (Urban Defenses 400 HP empire-wide + Artillery). Do not
        // require `ballistics` already known: empires with Cavalry/Bombards
        // (`city_lift >= 60`) bypass clause 3 yet still need Steel's 400-HP
        // Urban Defenses against Modern/Atomic assaults.
        let steel_in_reach_cap = if g.world_era >= 5 { 46.0 } else { 34.0 };
        if needs_urban_defenses()
            && (g.world_era >= 5 || visible_enemy_cs >= 55.0)
            && within(steel, steel_in_reach_cap)
        {
            return Some("steel");
        }
        None
    }
}

impl TechnologyGoals {
    /// The defender of the native three-seat line, when `goal` is its
    /// technology.
    fn native_line_owning(&self, goal: &str) -> Option<NativeLineDefender> {
        self.native_line.filter(|defender| defender.tech == goal)
    }

    /// The ground upgrade the air rung took instead of the surge.
    fn recovery_ground(&self) -> Option<Name> {
        self.air.get().and_then(|air| air.ground)
    }
}

#[cfg(test)]
mod culture_tourism_tests {
    use super::*;
    use crate::ai::BasicAi;

    fn culture_flight_board() -> (Game, AdvancedAi, StrategicPlan, u32) {
        let mut g = Game::new_full(2, 40, 24, 936_417, 250, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        g.barb_camps.clear();
        g.barb_naval_camps.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.resource = None;
            tile.hills = false;
        }
        let home = g.found_city_for(0, (6, 12), None);
        g.found_city_for(1, (26, 12), None);
        g.players[0].techs.extend(
            g.rules
                .techs
                .iter()
                .filter(|(_, spec)| spec.era < 3)
                .map(|(tech, _)| *tech),
        );
        g.players[0].techs.extend(
            g.rules.tech_ancestors["flight"]
                .iter()
                .map(|tech| Name::new(tech)),
        );
        g.players[0].techs.insert(crate::name!("printing"));
        // Leave an unrelated Classical tech (`celestial_navigation`, not an
        // ancestor of Flight, Radio, or Steel) unresearched so the rolling era
        // window excludes Modern-era `flight` and `radio`.
        g.players[0]
            .techs
            .remove(&crate::name!("celestial_navigation"));
        g.players[0].research = None;
        g.current = 0;
        g.turn = 140;
        let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
        ai.skip_opening_book();
        let plan = StrategicPlan {
            strategy: GrandStrategy::Culture,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 4,
            assessed_turn: g.turn,
        };
        (g, ai, plan, home)
    }

    #[test]
    fn culture_seat_admits_flight_and_radio_past_the_rolling_era_window() {
        let (mut g, ai, plan, _) = culture_flight_board();
        assert!(g.available_techs(0).contains(&crate::name!("flight")));
        assert!(
            !BasicAi::era_window_techs(&g, 0).contains(&crate::name!("flight")),
            "fixture: Renaissance backlog keeps Modern `flight` outside the rolling era window"
        );
        assert_eq!(
            ai.technology_to_research(&g, 0, &plan),
            Some(crate::name!("flight"))
        );

        let mut frozen = ai.clone();
        frozen.rival_rules_frozen = true;
        assert_ne!(
            frozen.technology_to_research(&g, 0, &plan),
            Some(crate::name!("flight")),
            "frozen rivals stay inside the rolling era window"
        );

        g.players[0].techs.insert(crate::name!("flight"));
        g.players[0].techs.insert(crate::name!("steam_power"));
        assert!(g.available_techs(0).contains(&crate::name!("radio")));
        assert_eq!(
            ai.technology_to_research(&g, 0, &plan),
            Some(crate::name!("radio"))
        );
    }

    #[test]
    fn culture_seat_with_steel_and_cold_war_finishes_flight_before_optional_modernization() {
        let (mut g, ai, plan, home) = culture_flight_board();
        g.players[0].techs.extend(
            g.rules.tech_ancestors["steel"]
                .iter()
                .map(|tech| Name::new(tech)),
        );
        g.players[0].techs.insert(crate::name!("steel"));
        g.players[0].techs.insert(crate::name!("ballistics"));
        g.players[0].civics.insert(crate::name!("cold_war"));
        g.record_contact(0, 1);
        g.at_war.insert((0, 1));
        g.spawn_unit("field_cannon", 0, (6, 12));
        g.spawn_unit("field_cannon", 0, (7, 12));

        assert!(
            ai.wartime_modernization_tech(&g, 0).is_some(),
            "fixture: standing Field Cannon at war asks for wartime modernization"
        );
        assert_eq!(
            ai.technology_to_research(&g, 0, &plan),
            Some(crate::name!("flight")),
            "with Steel Urban Defenses and Cold War and no threatened city, finish Flight before optional modernization"
        );

        // If a city is actively threatened, wartime modernization resumes.
        let mut threatened = plan.clone();
        threatened.threatened_city = Some(home);
        assert_ne!(
            ai.technology_to_research(&g, 0, &threatened),
            Some(crate::name!("flight"))
        );
    }

    #[test]
    fn wartime_recovery_prefers_walls_and_ballistics_over_naval_and_multi_step_industrialization() {
        let mut g = Game::new_full(2, 32, 20, 818_421, 250, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        g.barb_camps.clear();
        g.barb_naval_camps.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.resource = None;
            tile.hills = false;
        }
        let home = g.found_city_for(0, (6, 10), None);
        let enemy = g.found_city_for(1, (14, 10), None);
        g.cities.get_mut(&home).unwrap().pop = 12;
        g.cities
            .get_mut(&home)
            .unwrap()
            .buildings
            .extend([crate::name!("walls"), crate::name!("medieval_walls")]);
        g.players[0].explored.insert(g.cities[&enemy].pos);
        g.record_contact(0, 1);
        g.at_war.insert((0, 1));
        g.at_war.insert((1, 0));
        g.turn = 180;
        g.world_era = 4;
        for dx in 0..4 {
            g.spawn_test_unit("musketman", 1, (12 + dx, 10));
        }

        // 1. In wartime Recovery with Medieval Walls, Siege Tactics outranks
        // Celestial Navigation in `tech_value`, whereas frozen rivals keep the
        // legacy score.
        let ai = AdvancedAi::new();
        let mut frozen = AdvancedAi::new();
        frozen.set_rival_rules_frozen();
        let live_walls = ai.tech_value(&g, 0, "siege_tactics", GrandStrategy::Recovery);
        let live_nav = ai.tech_value(&g, 0, "celestial_navigation", GrandStrategy::Recovery);
        assert!(
            live_walls > live_nav + 3.0,
            "wartime Recovery must value Siege Tactics over Celestial Navigation: {live_walls:.1} vs {live_nav:.1}"
        );
        let frozen_walls = frozen.tech_value(&g, 0, "siege_tactics", GrandStrategy::Recovery);
        assert!(
            frozen_walls + 3.0 < live_walls,
            "frozen rivals keep legacy wall tech valuation: {frozen_walls:.1} vs {live_walls:.1}"
        );

        // 2. `wartime_defense_lifeline_goal` requests Ballistics once
        // Metal Casting is known even if Machinery was skipped.
        g.players[0].techs.extend(
            g.rules.tech_ancestors["ballistics"]
                .iter()
                .map(|t| Name::new(t)),
        );
        g.players[0].techs.insert(crate::name!("metal_casting"));
        g.players[0].techs.remove(&crate::name!("machinery"));
        g.spawn_unit("crossbowman", 0, (6, 10));
        g.cities.get_mut(&home).unwrap().pop = 60;
        std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            home,
            crate::rules::Yields {
                science: 100.0,
                ..Default::default()
            },
        );
        g.board_written();
        let recovery = StrategicPlan {
            strategy: GrandStrategy::Recovery,
            target_player: Some(1),
            target_city: None,
            threatened_city: Some(home),
            desired_cities: 4,
            assessed_turn: g.turn,
        };
        assert_eq!(
            ai.wartime_defense_lifeline_goal(&g, 0, &recovery),
            Some("ballistics"),
            "Metal Casting without Machinery must still climb to Ballistics under outmatched home war"
        );
    }

    #[test]
    fn a_recovery_shelled_from_the_sea_still_researches_ships() {
        let home = (6, 10);
        let mut g = Game::new_full(2, 32, 20, 818_421, 250, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        g.barb_camps.clear();
        g.barb_naval_camps.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.resource = None;
            tile.hills = false;
        }
        // The rival's city is an island; ours stands on the shore.
        for pos in g.wdisk((14, 10), 7) {
            if pos != (14, 10) {
                g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
            }
        }
        g.found_city_for(0, home, None);
        g.found_city_for(1, (14, 10), None);
        g.record_contact(0, 1);
        g.at_war.insert((0, 1));
        g.turn = 120;
        g.spawn_test_unit("musketman", 0, home);
        for tech in [
            "sailing",
            "shipbuilding",
            "celestial_navigation",
            "cartography",
        ] {
            g.players[0].techs.insert(Name::new(tech));
        }
        let ship = g.spawn_test_unit("frigate", 1, (13, 10));
        g.board_written();
        assert_eq!(
            BasicAi::water_research_goal(&g, 0),
            Some("square_rigging"),
            "fixture: a naval war"
        );
        let ai = AdvancedAi::new();
        let value = |g: &Game| ai.tech_value(g, 0, "square_rigging", GrandStrategy::Recovery);
        assert!(!ai.enemy_warships_off_our_cities(&g, 0));
        let far = value(&g);

        g.relocate(ship, (8, 10));
        g.board_written();
        assert!(ai.enemy_warships_off_our_cities(&g, 0));
        let near = value(&g);
        // The value is divided by the root of the technology's cost.
        assert!(near > 1.5 * far, "{near:.1} vs {far:.1}");
    }

    #[test]
    fn peaceful_culture_seat_finishes_flight_without_steel_before_optional_modernization() {
        let (mut g, ai, plan, _) = culture_flight_board();
        // Remove Steel so the Culture seat does not yet have Urban Defenses,
        // keep peace (or equal power) with majors, and hold Conservation.
        g.players[0].techs.remove(&crate::name!("steel"));
        g.players[0].techs.insert(crate::name!("ballistics"));
        g.players[0].civics.insert(crate::name!("conservation"));
        g.record_contact(0, 1);
        g.at_war.insert((0, 1));
        for uid in g
            .units
            .keys()
            .copied()
            .filter(|uid| g.units[uid].owner == 1)
            .collect::<Vec<_>>()
        {
            g.remove_unit(uid);
        }
        g.spawn_unit("field_cannon", 0, (6, 12));
        g.spawn_unit("field_cannon", 0, (7, 12));
        g.board_written();
        assert!(
            ai.wartime_modernization_tech(&g, 0).is_some(),
            "fixture: standing Field Cannon at war asks for wartime modernization"
        );
        assert_eq!(
            ai.technology_to_research(&g, 0, &plan),
            Some(crate::name!("flight")),
            "planning unthreatened Culture seat with Conservation and military superiority rushes Flight even without Steel"
        );

        // Once the enemy matches or exceeds 0.80x our military power at war
        // without Steel, wartime modernization / Steel stays ahead of Flight
        // so the Culture empire does not lose cities without Urban Defenses.
        g.spawn_unit("field_cannon", 1, (14, 12));
        g.spawn_unit("field_cannon", 1, (15, 12));
        g.board_written();
        assert_ne!(
            ai.technology_to_research(&g, 0, &plan),
            Some(crate::name!("flight")),
            "warring Culture seat facing >= 0.80x enemy power without Steel keeps wartime modernization ahead of Flight"
        );
    }

    #[test]
    fn modern_outgunned_war_triggers_steel_lifeline_without_ballistics_or_home_contact() {
        let mut g = Game::new_full(2, 48, 28, 936_501, 250, 0, false);
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
        }
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        let home = g.found_city_for(0, (6, 8), None);
        let far = g.found_city_for(1, (36, 20), None);
        g.record_contact(0, 1);
        g.at_war.insert((0, 1));
        g.at_war.insert((1, 0));
        g.world_era = 5;
        g.turn = 115;
        // Know all pre-Industrial techs (including metal_casting), NOT ballistics/rifling/steel,
        // and hold a Cavalry (62 CS >= 60) that previously bypassed clause 3 & locked out clause 4.
        g.players[0].techs.extend(
            g.rules
                .techs
                .iter()
                .filter(|(_, spec)| spec.era < 4)
                .map(|(tech, _)| *tech),
        );
        g.spawn_test_unit("cavalry", 0, g.cities[&home].pos);
        for _ in 0..4 {
            g.spawn_test_unit("tank", 1, g.cities[&far].pos);
        }
        std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            home,
            crate::rules::Yields {
                science: 220.0,
                ..Default::default()
            },
        );
        g.board_written();

        let ai = AdvancedAi::targeting(VictoryTarget::Domination);
        let plan = StrategicPlan {
            strategy: GrandStrategy::Conquest,
            target_player: Some(1),
            target_city: Some(far),
            threatened_city: None,
            desired_cities: 4,
            assessed_turn: g.turn,
        };
        assert_eq!(
            ai.wartime_defense_lifeline_goal(&g, 0, &plan),
            Some("steel"),
            "Modern-era outgunned war triggers proactive Steel lifeline even before enemy enters home reach and without ballistics"
        );
    }

    #[test]
    fn science_near_rocketry_keeps_rocketry_ahead_of_multi_step_war_modernization() {
        let mut g = Game::new_full(2, 48, 28, 936_502, 250, 0, false);
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
        }
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        let home = g.found_city_for(0, (6, 8), None);
        let far = g.found_city_for(1, (22, 12), None);
        g.record_contact(0, 1);
        g.at_war.insert((0, 1));
        g.at_war.insert((1, 0));
        g.world_era = 5;
        g.turn = 135;
        // Grant all techs up through Industrialization, Chemistry, Steel, and
        // Flight/Radio prereqs so Rocketry is on the next few steps while a
        // standing Field Cannon also asks for wartime modernization.
        for (&tech, spec) in &g.rules.techs {
            if spec.era <= 4 {
                g.players[0].techs.insert(tech);
            }
        }
        for tech in [
            "steel",
            "flight",
            "radio",
            "chemistry",
            "replaceable_parts",
            "steam_power",
        ] {
            if g.rules.techs.contains_key(tech) {
                let mut stack = vec![Name::new(tech)];
                while let Some(t) = stack.pop() {
                    if g.players[0].techs.insert(t) {
                        stack.extend(g.rules.techs[t.as_str()].requires.iter().copied());
                    }
                }
            }
        }
        g.players[0].techs.remove(&crate::name!("rocketry"));
        g.players[0]
            .techs
            .remove(&crate::name!("advanced_ballistics"));
        g.spawn_test_unit("field_cannon", 0, g.cities[&home].pos);
        g.spawn_test_unit("field_cannon", 0, (7, 8));
        g.spawn_test_unit("line_infantry", 1, g.cities[&far].pos);
        g.board_written();

        let ai = AdvancedAi::targeting(VictoryTarget::Science);
        let plan = StrategicPlan {
            strategy: GrandStrategy::Recovery,
            target_player: Some(1),
            target_city: Some(far),
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        assert!(
            ai.wartime_modernization_tech(&g, 0).is_some(),
            "fixture: standing unit at war asks for wartime modernization"
        );
        assert_eq!(
            ai.technology_to_research(&g, 0, &plan),
            Some(crate::name!("rocketry")),
            "unthreatened planning Science seat with Steel + Industrialization + Chemistry finishes Rocketry ahead of optional wartime modernization"
        );

        // Once a home city was attacked recently, a short (1-2 step) wartime
        // modernization upgrade takes back priority.
        g.cities.get_mut(&home).unwrap().last_attacked = g.turn - 2;
        g.board_written();
        assert_ne!(
            ai.technology_to_research(&g, 0, &plan),
            Some(crate::name!("rocketry")),
            "recently attacked home city restores short wartime modernization priority"
        );

        // Live Game 5 MoonshotMaven regression: if the wartime upgrade is a
        // deep (>= 3 missing techs) Information-Era chain like Guidance Systems
        // while Steel already secures Urban Defenses, Rocketry/Chemistry stays
        // ahead of the multi-decade detour.
        for uid in g.player_unit_ids(0) {
            g.remove_unit(uid);
        }
        g.players[0].techs.remove(&crate::name!("guidance_systems"));
        g.players[0]
            .techs
            .remove(&crate::name!("synthetic_materials"));
        g.players[0].techs.remove(&crate::name!("plastics"));
        g.players[0].techs.remove(&crate::name!("combustion"));
        g.spawn_test_unit("artillery", 0, g.cities[&home].pos);
        g.spawn_test_unit("artillery", 0, (7, 8));
        g.board_written();
        assert_eq!(
            ai.wartime_modernization_tech(&g, 0),
            Some(crate::name!("guidance_systems")),
            "fixture: standing Artillery at war asks for multi-step Guidance Systems"
        );
        assert_eq!(
            ai.technology_to_research(&g, 0, &plan),
            Some(crate::name!("rocketry")),
            "Science seat with Steel already securing Urban Defenses keeps Rocketry ahead of 3+ step Guidance Systems detour"
        );
    }

    #[test]
    fn modern_culture_and_industrial_religion_target_steel_urban_defenses() {
        let mut g = Game::new_full(2, 32, 20, 936_503, 250, 0, false);
        g.found_city_for(0, (6, 8), None);
        g.found_city_for(1, (22, 12), None);
        for tech in ["astrology", "printing", "flight"] {
            let mut stack = vec![Name::new(tech)];
            while let Some(t) = stack.pop() {
                if g.players[0].techs.insert(t) {
                    stack.extend(g.rules.techs[t.as_str()].requires.iter().copied());
                }
            }
        }
        g.players[0].techs.remove(&crate::name!("steel"));
        g.players[0].techs.remove(&crate::name!("radio"));
        g.players[0].techs.remove(&crate::name!("computers"));

        let cul_ai = AdvancedAi::targeting(VictoryTarget::Culture);
        let mut frozen_cul = cul_ai.clone();
        frozen_cul.set_rival_rules_frozen();
        let cul_plan = StrategicPlan {
            strategy: GrandStrategy::Culture,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: 90,
        };

        // Before Modern era (world_era 4), Culture keeps Radio ahead of Steel.
        g.world_era = 4;
        g.turn = 90;
        let goal_for = |seat: &AdvancedAi, game: &Game, plan: &StrategicPlan| {
            let interrupts = seat.research_interrupts(game, 0);
            let goals = seat.technology_goals(game, 0, plan, interrupts);
            seat.lane_technology(game, 0, &goals)
        };
        assert_eq!(goal_for(&cul_ai, &g, &cul_plan), Some("radio"));

        // In Modern era (world_era 5), Culture prioritizes Steel (Urban Defenses)
        // right after Flight; frozen rival keeps legacy Radio order.
        g.world_era = 5;
        g.turn = 115;
        assert_eq!(goal_for(&cul_ai, &g, &cul_plan), Some("steel"));
        assert_eq!(goal_for(&frozen_cul, &g, &cul_plan), Some("radio"));

        // Religion: before Industrial era returns None after Astrology; in
        // Industrial+ era targets Steel so it enters Modern with Urban Defenses.
        let rel_ai = AdvancedAi::targeting(VictoryTarget::Religion);
        let mut frozen_rel = rel_ai.clone();
        frozen_rel.set_rival_rules_frozen();
        let rel_plan = StrategicPlan {
            strategy: GrandStrategy::Religion,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: 85,
        };
        g.world_era = 3;
        assert_eq!(goal_for(&rel_ai, &g, &rel_plan), None);
        g.world_era = 4;
        assert_eq!(goal_for(&rel_ai, &g, &rel_plan), Some("steel"));
        assert_eq!(goal_for(&frozen_rel, &g, &rel_plan), None);
    }
}
