//! `disrupt-before-the-sources`: a Spy standing in a space racer's city runs
//! Disrupt Rocketry when it is offered, before the training step that sends a
//! green Spy on Gain Sources.
//!
//! The spy pass starts every operation in a foreign city with "a Spy below
//! level 2 runs Gain Sources while it is offered" and only then reaches
//! `science-denial-every-pad`'s and `racer-keeps-the-spies`' Disrupt Rocketry.
//! A new live Spy starts at rank 1 (level 0 on the board), so a listed Gain
//! Sources pre-empts the disruption. Disrupt Rocketry is the one operation
//! that stops a launch (`UNITOPERATION_SPY_DISRUPT_ROCKETRY`, TargetDistrict
//! `DISTRICT_SPACEPORT`, `Base/Assets/Gameplay/Data/UnitOperations.xml`).
//!
//! Retained live Immortal games to 2026-10-27: on the turn after an idle
//! Spy-turn with Disrupt Rocketry on the host's menu, the Spy ran it 91 times,
//! Gain Sources 71 times, Listening Post 16 times and nothing 73 times.
//! Technology was the most common played-out loss after the turn-80
//! production rule (10 of 27). In 12 of the 14 retained Science losses a Spy
//! of ours stood in a city of the winner with the disruption offered (first
//! offered at turns 139-183, the winner's projects from 168-210); 061046Z
//! kept one in Beijing from 168 to 196 with it offered on every idle turn and
//! ran it 0 times while China won at 200.
//!
//! Under the gene, in a city of a rival `racer-keeps-the-spies` names a
//! racer, or of a `science-denial-every-pad` threat, that has landed at least
//! [`DISRUPT_FROM_STAGES`] space project, a Spy offered Disrupt Rocketry (by
//! the board or the host) skips the training step; the existing disruption
//! paths then take it. Before the first launch the training step keeps its
//! Spies: the ungated rule lost Spies to capture for nothing in a sim probe.
//! A fresh pair of low disruption odds and guaranteed preparation can also
//! keep the training step before Mars, including at a seen Spaceport.
//!
//! Off: unchanged.

use super::*;

/// Space projects the city's owner must have landed before a green Spy
/// skips its training for the disruption. Before the first launch, Gain
/// Sources levels the Spy; a 12-game Immortal sim probe of the ungated rule
/// (green Spies disrupting from the first offer, capture risk and all) read
/// win -17.5 pp and share -3.6 pp against the training step.
pub(crate) const DISRUPT_FROM_STAGES: usize = 1;

impl AdvancedAi {
    fn disrupt_before_the_sources_active(&self, g: &Game) -> bool {
        self.disrupt_before_the_sources || self.large_no_barbarians_planning_game(g)
    }

    /// `disrupt-before-the-sources`: whether `spy`'s Gain Sources training
    /// step yields to Disrupt Rocketry: the gene is on (or auto-armed on large
    /// No-Barbarians planning boards), the Spy stands in a city of one of
    /// `racers` or `threats` that has landed [`DISRUPT_FROM_STAGES`] space
    /// projects or more, and the disruption is offered there
    /// (`racer_spy_disrupt_offered`). Always `false` with the gene off outside
    /// large No-Barbarians planning boards.
    pub(super) fn training_yields_to_the_disrupt(
        &self,
        g: &Game,
        spy: u32,
        legal: &[Action],
        racers: &BTreeSet<usize>,
        threats: &BTreeSet<usize>,
    ) -> bool {
        if !self.disrupt_before_the_sources_active(g) {
            return false;
        }
        let Some(owner) = g
            .spies
            .get(&spy)
            .and_then(|agent| agent.city)
            .and_then(|city| g.cities.get(&city))
            .map(|city| city.owner)
        else {
            return false;
        };
        if self.native_culture_spy_prepares(g, spy, owner, legal) {
            return false;
        }
        (racers.contains(&owner) || threats.contains(&owner))
            // `disrupt-waits-for-the-match-point` raises the floor unless
            // `disrupt-from-the-first-landing` is active on this board.
            && Self::science_denial_stages(g, owner) >= self.disrupt_from_stages_on(g)
            && Self::racer_spy_disrupt_offered(g, spy, legal)
    }

    /// In 68 of 69 follow-up menus from 106 Deity games, Gain Sources
    /// raised a green Spy's long odds before Mars. The common step was
    /// 25.4% to 49.6%. Once Mars lands the expedition can beat that delay.
    /// Check this before the seen-pad order as well as the training step.
    /// A seat far behind on its own plan can still afford that preparation
    /// at the satellite stage. Keep its immediate response from the Moon
    /// landing on. In Series 5 Game 6 the rival launched four turns after
    /// the second Spy arrived, too soon to prepare and then disrupt.
    pub(super) fn spy_prepares_before_mars(&self, g: &Game, spy: u32, legal: &[Action]) -> bool {
        if !self.disrupt_before_the_sources_active(g) || !g.victory_conditions.science {
            return false;
        }
        let (Some(sources), Some(disrupt)) = (
            g.current_spy_offer(spy, "gain_sources"),
            g.current_spy_offer(spy, "disrupt_rocketry"),
        ) else {
            return false;
        };
        let (Some(prep), Some(hit)) = (sources.turns, disrupt.turns) else {
            return false;
        };
        if prep == 0
            || prep > hit
            || prep.saturating_add(hit) > g.max_turns.saturating_sub(g.turn)
            || !Self::sources_improve_long_odds(sources.success, disrupt.success)
        {
            return false;
        }
        let Some(city) = g
            .spies
            .get(&spy)
            .filter(|agent| agent.level == 0 && agent.promotions.is_empty())
            .and_then(|agent| g.cities.get(&agent.city?))
        else {
            return false;
        };
        let completed = &g.players[city.owner].science_projects;
        if self.lane_lost && completed.contains("launch_moon_landing") {
            return false;
        }
        let offered = |kind: &str, pos| {
            legal.iter().any(|action| {
                matches!(action, Action::SpyMission { spy: id, mission, target }
                if *id == spy && mission == kind && *target == pos)
            })
        };
        Self::science_denial_stages(g, city.owner) >= DISRUPT_FROM_STAGES
            && !reached_mars(completed)
            && !completed.contains("exoplanet_expedition")
            && offered("gain_sources", sources.pos)
            && offered("disrupt_rocketry", disrupt.pos)
    }

    fn sources_improve_long_odds(sources: Option<f64>, disrupt: Option<f64>) -> bool {
        sources == Some(1.0) && disrupt.is_some_and(|chance| (0.0..=1.0 / 3.0).contains(&chance))
    }

    /// Native Culture run 143319, turn154: an unprepared Spy had 25.4%
    /// Disrupt Rocketry odds and guaranteed Gain Sources. The observed quote
    /// rose to 49.6% after preparation. Allow that safe preparation before
    /// the expedition launches; once it is underway, keep urgent disruption.
    /// This older Culture allowance does not need a duration quote.
    fn native_culture_spy_prepares(
        &self,
        g: &Game,
        spy: u32,
        owner: usize,
        legal: &[Action],
    ) -> bool {
        if self.victory_target != Some(VictoryTarget::Culture)
            || self.lane_lost
            || g.players[owner]
                .science_projects
                .contains("exoplanet_expedition")
            || g.spies.get(&spy).is_none_or(|agent| agent.level >= 2)
            || !legal.iter().any(|action| {
                matches!(action, Action::SpyMission { spy: id, mission, .. }
                    if *id == spy && mission == "gain_sources")
            })
        {
            return false;
        }
        let Some(targets) = g
            .host_unit_facts
            .get(&spy)
            .and_then(|facts| facts.spy_targets.as_ref())
        else {
            return false;
        };
        let disrupt = targets
            .get("disrupt_rocketry")
            .and_then(|target| target.success);
        let sources = targets
            .get("gain_sources")
            .and_then(|target| target.success);
        Self::sources_improve_long_odds(sources, disrupt)
    }

    /// Journal a green Spy that skips the training step for the disruption,
    /// with its level, so a live read can tell an attempt that failed from
    /// one that was never made.
    pub(super) fn journal_training_yields(&self, g: &Game, spy: u32) {
        if !self.journal().wants(crate::reasoning::Level::Detail) {
            return;
        }
        let Some(agent) = g.spies.get(&spy) else {
            return;
        };
        let Some(city) = agent.city.and_then(|city| g.cities.get(&city)) else {
            return;
        };
        let level = agent.level;
        let name = city.name.clone();
        let civ = g.players[city.owner].civ.clone();
        think!(self.journal(), Military, Detail,
               "A level {level} Spy disrupts before it gains sources";
               "disrupt-before-the-sources: Disrupt Rocketry is offered in {civ}'s {name}, the space racer's city");
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::super::{AdvancedAi, GrandStrategy, StrategicPlan, VictoryTarget};
    use crate::game::Game;

    #[test]
    fn disrupt_before_the_sources_is_a_native_opt_in_off_in_both_controllers() {
        opt_in_off_in_both_controllers("disrupt-before-the-sources", |ai| {
            ai.disrupt_before_the_sources
        });
    }

    /// Two majors at peace and in contact; seat 1, the space racer, holds
    /// Rocketry, has launched its Earth Satellite and stands a Spaceport seat
    /// 0 has seen. A green Spy of seat 0 stands
    /// in its capital with its sources not yet gained, so the board offers it
    /// both Gain Sources and Disrupt Rocketry.
    fn racer_with_a_pad() -> (Game, u32, u32) {
        let mut g = Game::new_full(2, 30, 20, 41_830, 250, 0, false);
        for pid in 0..2 {
            let settler = g
                .player_unit_ids(pid)
                .into_iter()
                .find(|uid| g.units[uid].kind == "settler")
                .expect("each fixture major begins with a Settler");
            let position = g.units[&settler].pos;
            g.found_city_for(pid, position, None);
            for uid in g.player_unit_ids(pid) {
                g.remove_unit(uid);
            }
        }
        g.current = 0;
        g.turn = 150;
        g.at_war.clear();
        g.record_contact(0, 1);
        let capital = g.player_city_ids(1)[0];
        let centre = g.cities[&capital].pos;
        g.players[0].explored.insert(centre);
        g.players[1].techs.insert(crate::name!("rocketry"));
        g.players[1]
            .science_projects
            .insert("launch_earth_satellite".to_string());
        let pad = g
            .wdisk(centre, 1)
            .into_iter()
            .find(|pos| {
                *pos != centre
                    && g.map
                        .get(*pos)
                        .is_some_and(|tile| tile.district.is_none() && !g.rules.is_water(tile))
            })
            .expect("the fixture city has a free land neighbour");
        let tile = g.map.tiles.get_mut(&pad).unwrap();
        tile.owner_city = Some(capital);
        tile.district = Some(crate::name!("spaceport"));
        tile.pillaged = false;
        tile.improvement = None;
        g.cities
            .get_mut(&capital)
            .unwrap()
            .districts
            .insert(crate::name!("spaceport"), pad);
        g.players[0].explored.insert(pad);
        let spy = g.next_id;
        g.next_id += 1;
        g.spies.insert(
            spy,
            crate::game::Spy {
                id: spy,
                owner: 0,
                level: 0,
                promotions: BTreeSet::new(),
                city: Some(capital),
                ready_turn: g.turn,
                mission: None,
                sources_city: None,
                sources_until: 0,
                captured_by: None,
            },
        );
        (g, capital, spy)
    }

    fn conquest_on(target: usize) -> StrategicPlan {
        StrategicPlan {
            strategy: GrandStrategy::Conquest,
            target_player: Some(target),
            target_city: None,
            threatened_city: None,
            desired_cities: 4,
            assessed_turn: 0,
        }
    }

    /// The live arming the gene joins: the Rocketry-trigger network and the
    /// racer's Spies.
    fn live() -> AdvancedAi {
        let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
        ai.enable_space_denial_spies_from_rocketry();
        ai.enable_racer_keeps_the_spies();
        ai
    }

    fn mission(g: &Game, spy: u32) -> Option<String> {
        g.spies[&spy]
            .mission
            .as_ref()
            .map(|mission| mission.kind.clone())
    }

    #[test]
    fn a_green_spy_in_the_racers_city_disrupts_before_it_gains_sources() {
        let (g, _, spy) = racer_with_a_pad();
        let legal = g.legal_spy_actions(0, spy);
        let offered = |name: &str| {
            legal.iter().any(|action| {
                matches!(action, crate::game::Action::SpyMission { mission, .. } if mission == name)
            })
        };
        assert!(
            offered("gain_sources") && offered("disrupt_rocketry"),
            "fixture: both operations are offered"
        );

        let mut off = g.clone();
        live().advanced_spies(&mut off, 0, &conquest_on(1));
        assert_eq!(
            mission(&off, spy).as_deref(),
            Some("gain_sources"),
            "off, the training step takes the green Spy"
        );

        let mut ai = live();
        ai.enable_disrupt_before_the_sources();
        let mut on = g.clone();
        ai.advanced_spies(&mut on, 0, &conquest_on(1));
        assert_eq!(mission(&on, spy).as_deref(), Some("disrupt_rocketry"));
    }

    #[test]
    fn the_training_step_keeps_a_spy_outside_the_racers_cities() {
        let (g, _, spy) = racer_with_a_pad();
        let legal = g.legal_spy_actions(0, spy);
        let mut ai = live();
        ai.enable_disrupt_before_the_sources();
        let racers: BTreeSet<usize> = [1].into_iter().collect();
        assert!(ai.training_yields_to_the_disrupt(&g, spy, &legal, &racers, &BTreeSet::new()));
        // Seat 1 is no racer and no threat: the training step keeps the Spy.
        assert!(!ai.training_yields_to_the_disrupt(
            &g,
            spy,
            &legal,
            &BTreeSet::new(),
            &BTreeSet::new()
        ));
        // Nothing offered: the training step keeps the Spy.
        assert!(!ai.training_yields_to_the_disrupt(&g, spy, &[], &racers, &BTreeSet::new()));
        // Before the racer's first launch the training step keeps the Spy.
        let mut early = g.clone();
        early.players[1].science_projects.clear();
        assert!(!ai.training_yields_to_the_disrupt(&early, spy, &legal, &racers, &BTreeSet::new()));
    }

    fn quote_preparation(g: &mut Game, spy: u32, city: u32, chance: f64) {
        let pos = g.cities[&city].pos;
        let pad = *g.cities[&city]
            .districts
            .get(crate::name!("spaceport"))
            .unwrap();
        let targets = [
            (
                "gain_sources".to_string(),
                crate::game::HostSpyTarget {
                    observed_turn: None,
                    turns: None,
                    pos,
                    success: Some(1.0),
                    fail: Some(0.0),
                },
            ),
            (
                "disrupt_rocketry".to_string(),
                crate::game::HostSpyTarget {
                    observed_turn: None,
                    turns: None,
                    pos: pad,
                    success: Some(chance),
                    fail: None,
                },
            ),
        ]
        .into_iter()
        .collect();
        std::sync::Arc::make_mut(&mut g.host_unit_facts)
            .entry(spy)
            .or_default()
            .spy_targets = Some(targets);
    }

    fn quoted_pad() -> (Game, u32, AdvancedAi) {
        let (mut g, city, spy) = racer_with_a_pad();
        quote_preparation(&mut g, spy, city, 0.253906);
        let turn = g.turn;
        let facts = std::sync::Arc::make_mut(&mut g.host_unit_facts)
            .get_mut(&spy)
            .unwrap();
        let targets = facts.spy_targets.as_mut().unwrap();
        facts.spy_missions = Some(targets.keys().cloned().collect());
        for target in targets.values_mut() {
            target.observed_turn = Some(turn);
            target.turns = Some(4);
        }
        let mut ai = live();
        ai.enable_disrupt_before_the_sources();
        ai.enable_seen_pad_starts_the_denial();
        assert!(!ai.seen_pad_racers(&g, 0).is_empty());
        (g, spy, ai)
    }

    #[test]
    fn a_current_quote_can_prepare_before_both_the_seen_pad_and_training_orders() {
        for seen in [true, false] {
            let (mut g, spy, mut ai) = quoted_pad();
            ai.seen_pad_starts_the_denial = seen;
            g.max_turns = g.turn + 8;
            ai.advanced_spies(&mut g, 0, &conquest_on(1));
            assert_eq!(mission(&g, spy).as_deref(), Some("gain_sources"));
        }
        // The new exception belongs to the existing opt-in. With that off,
        // the independent seen-pad order still wins.
        let (mut g, spy, mut ai) = quoted_pad();
        ai.disrupt_before_the_sources = false;
        ai.advanced_spies(&mut g, 0, &conquest_on(1));
        assert_eq!(mission(&g, spy).as_deref(), Some("disrupt_rocketry"));
    }

    #[test]
    fn a_trailing_seat_can_still_prepare_before_the_moon() {
        // Series 5 Game 6. At the same Spaceport on turns 131 and 137,
        // two rookies each had a 25.4 percent chance. Only the first
        // had time to prepare. The expedition took off on turn 141.
        for seen in [false, true] {
            for (behind, moon, expected) in [
                (true, false, "gain_sources"),
                (true, true, "disrupt_rocketry"),
                (false, true, "gain_sources"),
            ] {
                let (mut g, spy, mut ai) = quoted_pad();
                ai.seen_pad_starts_the_denial = seen;
                ai.lane_lost = behind;
                if moon {
                    g.players[1]
                        .science_projects
                        .insert("launch_moon_landing".into());
                }
                ai.advanced_spies(&mut g, 0, &conquest_on(1));
                assert_eq!(mission(&g, spy).as_deref(), Some(expected));
            }
        }
    }

    #[test]
    fn falling_behind_never_delays_an_urgent_or_good_disruption() {
        for case in [
            "launch_mars_colony",
            "exoplanet_expedition",
            "clock",
            "odds",
        ] {
            let (mut g, spy, mut ai) = quoted_pad();
            ai.lane_lost = true;
            match case {
                "clock" => g.max_turns = g.turn + 7,
                "odds" => {
                    let facts = std::sync::Arc::make_mut(&mut g.host_unit_facts)
                        .get_mut(&spy)
                        .unwrap();
                    let menu = facts.spy_targets.as_mut().unwrap();
                    menu.get_mut("disrupt_rocketry").unwrap().success = Some(0.496094);
                }
                _ => {
                    g.players[1].science_projects.insert(case.into());
                }
            }
            ai.advanced_spies(&mut g, 0, &conquest_on(1));
            assert_eq!(
                mission(&g, spy).as_deref(),
                Some("disrupt_rocketry"),
                "{case}"
            );
        }
    }

    #[test]
    fn the_spy_takes_an_urgent_disruption_even_with_long_odds() {
        for project in ["launch_mars_colony", "exoplanet_expedition"] {
            let (mut g, spy, mut ai) = quoted_pad();
            g.players[1].science_projects.insert(project.into());
            ai.advanced_spies(&mut g, 0, &conquest_on(1));
            assert_eq!(mission(&g, spy).as_deref(), Some("disrupt_rocketry"));
        }
        let (mut g, spy, mut ai) = quoted_pad();
        g.max_turns = g.turn + 7;
        ai.advanced_spies(&mut g, 0, &conquest_on(1));
        assert_eq!(mission(&g, spy).as_deref(), Some("disrupt_rocketry"));
    }

    #[test]
    fn the_spy_disrupts_as_soon_as_the_host_takes_sources_off_the_menu() {
        let (mut g, spy, mut ai) = quoted_pad();
        let facts = std::sync::Arc::make_mut(&mut g.host_unit_facts)
            .get_mut(&spy)
            .unwrap();
        facts.spy_missions.as_mut().unwrap().remove("gain_sources");
        // Even a lingering quote is no longer an offer.
        ai.advanced_spies(&mut g, 0, &conquest_on(1));
        assert_eq!(mission(&g, spy).as_deref(), Some("disrupt_rocketry"));
    }

    #[test]
    fn preparation_needs_two_current_legal_targets_and_a_short_guaranteed_first_step() {
        let (g, spy, ai) = quoted_pad();
        let legal = g.legal_spy_actions(0, spy);
        let prepares = |board: &Game| ai.spy_prepares_before_mars(board, spy, &legal);
        assert!(prepares(&g));
        for kind in ["gain_sources", "disrupt_rocketry"] {
            let mut withheld = legal.clone();
            withheld.retain(|a| !matches!(a, crate::game::Action::SpyMission { mission, .. } if mission == kind));
            assert!(!ai.spy_prepares_before_mars(&g, spy, &withheld));
            let changed = |edit: fn(&mut crate::game::HostSpyTarget)| {
                let mut board = g.clone();
                let facts = std::sync::Arc::make_mut(&mut board.host_unit_facts)
                    .get_mut(&spy)
                    .unwrap();
                edit(facts.spy_targets.as_mut().unwrap().get_mut(kind).unwrap());
                prepares(&board)
            };
            assert!(!changed(|q| q.observed_turn = Some(149)));
            assert!(!changed(|q| q.turns = None));
            assert!(!changed(|q| q.turns = Some(0)));
            assert!(!changed(|q| q.success = None));
            assert!(!changed(|q| q.success = Some(0.371094)));
            assert!(!changed(|q| q.pos.0 += 1));
            assert_eq!(changed(|q| q.turns = Some(3)), kind == "gain_sources");
        }
        let mut veteran = g.clone();
        let agent = veteran.spies.get_mut(&spy).unwrap();
        agent.level = 1;
        agent.promotions.insert("linguist".into());
        assert!(!prepares(&veteran));
    }

    #[test]
    fn native_culture_prepares_low_odds_before_the_expedition_but_disrupts_after_launch() {
        let (mut g, city, spy) = racer_with_a_pad();
        quote_preparation(&mut g, spy, city, 0.253906);
        let mut ai = live();
        ai.victory_target = Some(VictoryTarget::Culture);
        ai.enable_disrupt_before_the_sources();
        let mut early = g.clone();
        ai.advanced_spies(&mut early, 0, &conquest_on(1));
        assert_eq!(mission(&early, spy).as_deref(), Some("gain_sources"));
        g.players[1]
            .science_projects
            .insert("exoplanet_expedition".into());
        let mut late_ai = live();
        late_ai.victory_target = Some(VictoryTarget::Culture);
        late_ai.enable_disrupt_before_the_sources();
        late_ai.advanced_spies(&mut g, 0, &conquest_on(1));
        assert_eq!(mission(&g, spy).as_deref(), Some("disrupt_rocketry"));
    }

    #[test]
    fn native_preparation_requires_reliable_quotes_legal_sources_and_culture() {
        let (mut g, city, spy) = racer_with_a_pad();
        let mut ai = live();
        ai.victory_target = Some(VictoryTarget::Culture);
        ai.enable_disrupt_before_the_sources();
        let racers = [1].into_iter().collect();
        let legal = g.legal_spy_actions(0, spy);
        assert!(ai.training_yields_to_the_disrupt(&g, spy, &legal, &racers, &BTreeSet::new()));
        for chance in [0.5, -1.0, f64::NAN, f64::INFINITY] {
            quote_preparation(&mut g, spy, city, chance);
            assert!(ai.training_yields_to_the_disrupt(&g, spy, &legal, &racers, &BTreeSet::new()));
        }
        quote_preparation(&mut g, spy, city, 0.253906);
        assert!(!ai.training_yields_to_the_disrupt(&g, spy, &legal, &racers, &BTreeSet::new()));
        assert!(!ai.native_culture_spy_prepares(&g, spy, 1, &[]));
        ai.lane_lost = true;
        assert!(!ai.native_culture_spy_prepares(&g, spy, 1, &legal));
        ai.lane_lost = false;
        for target in VictoryTarget::ALL
            .into_iter()
            .filter(|t| *t != VictoryTarget::Culture)
        {
            ai.victory_target = Some(target);
            assert!(!ai.native_culture_spy_prepares(&g, spy, 1, &legal));
        }
        ai.victory_target = Some(VictoryTarget::Culture);
        std::sync::Arc::make_mut(&mut g.host_unit_facts)
            .get_mut(&spy)
            .unwrap()
            .spy_targets
            .as_mut()
            .unwrap()
            .get_mut("gain_sources")
            .unwrap()
            .success = Some(0.9);
        assert!(!ai.native_culture_spy_prepares(&g, spy, 1, &legal));
    }

    #[test]
    fn large_nobarb_auto_arms_disrupt_before_the_sources_with_parity() {
        let make_board = |barb: bool| {
            let mut options = crate::game::GameOptions::new(8, 76, 48, 41_837, 250, 0);
            options.barbarians = barb;
            let mut g = Game::new_with(options);
            for pid in 0..2 {
                let settler = g
                    .player_unit_ids(pid)
                    .into_iter()
                    .find(|uid| g.units[uid].kind == "settler")
                    .expect("fixture settler");
                let pos = g.units[&settler].pos;
                g.found_city_for(pid, pos, None);
                for uid in g.player_unit_ids(pid) {
                    g.remove_unit(uid);
                }
            }
            g.current = 0;
            g.turn = 150;
            g.at_war.clear();
            g.record_contact(0, 1);
            let capital = g.player_city_ids(1)[0];
            let centre = g.cities[&capital].pos;
            g.players[0].explored.insert(centre);
            g.players[1].techs.insert(crate::name!("rocketry"));
            g.players[1]
                .science_projects
                .insert("launch_earth_satellite".to_string());
            let pad = g
                .wdisk(centre, 1)
                .into_iter()
                .find(|pos| {
                    *pos != centre
                        && g.map
                            .get(*pos)
                            .is_some_and(|tile| tile.district.is_none() && !g.rules.is_water(tile))
                })
                .expect("free pad tile");
            let tile = g.map.tiles.get_mut(&pad).unwrap();
            tile.owner_city = Some(capital);
            tile.district = Some(crate::name!("spaceport"));
            tile.pillaged = false;
            tile.improvement = None;
            g.cities
                .get_mut(&capital)
                .unwrap()
                .districts
                .insert(crate::name!("spaceport"), pad);
            g.players[0].explored.insert(pad);
            let spy = g.next_id;
            g.next_id += 1;
            g.spies.insert(
                spy,
                crate::game::Spy {
                    id: spy,
                    owner: 0,
                    level: 0,
                    promotions: Default::default(),
                    city: Some(capital),
                    ready_turn: g.turn,
                    mission: None,
                    sources_city: None,
                    sources_until: 0,
                    captured_by: None,
                },
            );
            let legal = g.legal_spy_actions(0, spy);
            (g, spy, legal)
        };
        let (g, spy, legal) = make_board(false);
        let (with_barbs, barb_spy, barb_legal) = make_board(true);
        let racers = BTreeSet::from([1]);
        let ai = AdvancedAi::new();
        assert!(!ai.disrupt_before_the_sources);
        assert!(
            ai.training_yields_to_the_disrupt(&g, spy, &legal, &racers, &BTreeSet::new()),
            "large No-Barbarians planning seat runs Disrupt Rocketry ahead of Gain Sources"
        );

        assert!(
            !ai.training_yields_to_the_disrupt(
                &with_barbs,
                barb_spy,
                &barb_legal,
                &racers,
                &BTreeSet::new()
            ),
            "Barbarian board preserves opt-in parity"
        );

        let mut frozen = ai;
        frozen.set_rival_rules_frozen();
        assert!(
            !frozen.training_yields_to_the_disrupt(&g, spy, &legal, &racers, &BTreeSet::new()),
            "frozen rival preserves opt-in parity"
        );
    }
}
