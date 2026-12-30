//! Fund the modeled World Leader veto when the current agenda can award the finish.
//!
//! **Among three or more civilizations a rival that runs away is stopped**
//! (2026-12-26): one that has more bonuses than we have or more technologies and
//! civics than anybody else, and with all the Favor that takes. The seat that
//! wins in the World Congress is what most often beats a strong player to it, and
//! a table that stopped that seat too lost more games to the strong player.
//! `docs/VICTORY_GENES.md`, section 12, has the tables. In a duel, in a team game
//! and for a seat that plays as a live one, any leader is stopped with six votes.
//!
//! **A leader that is none of the table's own is stopped however ordinary**
//! (2026-12-30): a named player, or the person where nobody said who sits where
//! ([`AdvancedAi::answers_an_ordinary_leader`]). Free seats let each other finish.

use super::*;
use crate::game::{CongressResolution, DIPLOMATIC_VICTORY_POINTS};

const MATCH_POINT_VOTE_CAP: u32 = 6;

impl AdvancedAi {
    /// The winning target can take two points from World Leader plus one
    /// from each exact prediction, including that same resolution. Korea's
    /// archived Kongo loss had three resolutions and 15 rival points when
    /// Congress opened; treating the finish as four points away was too late.
    /// Reserve the opposition ballot before ordinary proposals spend Favor.
    /// An assigned victory does not excuse a seat: the vote ends its game too.
    pub(super) fn cast_modeled_match_point_veto(&self, g: &mut Game, pid: usize) {
        if !self.victory_planning || !g.victory_conditions.diplomatic || !g.host_observed.is_empty()
        {
            return;
        }
        let Some(session) = g.congress.as_ref().filter(|s| g.turn < s.closes) else {
            return;
        };
        let Some(world) = session
            .resolutions
            .iter()
            .find(|r| r.id == "world_leader" && !r.ballots.contains_key(&pid))
        else {
            return;
        };
        let direct_award = 2;
        let predictions = session
            .resolutions
            .iter()
            .filter(|r| !r.id.starts_with("emergency:"))
            .count() as i64;
        let possible = direct_award + predictions;
        let ours = g.players[pid].dvp;
        let Some(leader) = g
            .players
            .iter()
            .filter(|p| {
                p.id != pid
                    && p.alive
                    && p.is_major()
                    && !g.same_team(pid, p.id)
                    && g.has_met(pid, p.id)
                    && p.dvp > ours
                    && p.dvp.saturating_add(possible) >= DIPLOMATIC_VICTORY_POINTS
            })
            .max_by_key(|p| (p.dvp, std::cmp::Reverse(p.id)))
        else {
            return;
        };
        let choice = format!("B:{}", leader.id);
        let affordable = g.congress_affordable_votes(pid);
        let votes = if self.sits_at_an_open_table(g, pid) {
            if !self.answers_an_ordinary_leader(g, pid, leader.id)
                && !Self::has_more_bonuses(g, pid, leader.id)
                && !Self::knows_most(g, leader.id)
            {
                return;
            }
            Self::votes_against_the_finish(g, leader.id, world).min(affordable)
        } else {
            affordable.min(MATCH_POINT_VOTE_CAP)
        };
        if !world.choices.contains(&choice) || votes < 2 {
            return;
        }
        let leader_civ = leader.civ.clone();
        let leader_points = leader.dvp;
        let resolution = Name::new(&world.id);
        if g.apply(
            pid,
            &Action::CongressVote {
                resolution,
                choice,
                votes,
            },
        )
        .is_ok()
        {
            think!(self.journal(), Diplomacy, Decision,
                "Funding {votes} World Leader votes against {leader_civ}";
                "the current agenda can add {possible} points to {leader_points}, enough for an immediate diplomatic victory");
        }
    }

    /// Three civilizations or more, no teams and no live board.
    fn sits_at_an_open_table(&self, g: &Game, pid: usize) -> bool {
        !self.plays_as_a_live_seat(g, pid)
            && Self::rivals_without_teams(g, pid).is_some_and(|rivals| rivals > 1)
    }

    /// Our share of the votes that beat `leader`'s own, shared with whoever has
    /// still to vote. All we have while it has not voted itself.
    fn votes_against_the_finish(g: &Game, leader: usize, world: &CongressResolution) -> u32 {
        if !world.ballots.contains_key(&leader) {
            return u32::MAX;
        }
        let votes = |side: &str| -> u32 {
            world
                .ballots
                .values()
                .filter(|(choice, _)| Game::congress_choice_parts(choice).0 == side)
                .map(|(_, votes)| *votes)
                .sum()
        };
        let to_vote = g
            .players
            .iter()
            .filter(|p| p.alive && p.is_major() && !world.ballots.contains_key(&p.id))
            .count() as u32;
        (votes("A") + 1)
            .saturating_sub(votes("B"))
            .div_ceil(to_vote.max(1))
            .max(2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::CongressSession;
    use std::sync::Arc;

    fn agenda() -> Game {
        let mut g = Game::new_full(2, 32, 20, 20261009730017, 250, 0, false);
        g.game_speed = crate::setup::GameSpeed::Online;
        g.turn = 200;
        g.record_contact(0, 1);
        g.players[0].dvp = 7;
        g.players[0].diplomatic_favor = 652.0;
        g.players[1].dvp = 15;
        let resolution = |id: &str, choices: Vec<String>| CongressResolution {
            id: id.to_owned(),
            title: id.to_owned(),
            choices,
            ballots: Default::default(),
        };
        g.congress = Some(CongressSession {
            convened: 200,
            closes: 205,
            resolutions: vec![
                resolution("public_works_program", vec!["A:carbon_recapture".into()]),
                resolution("arms_control", vec!["A:0".into()]),
                resolution("world_leader", vec!["A:1".into(), "B:1".into()]),
            ],
        });
        g
    }

    #[test]
    fn the_world_leader_prediction_can_make_fifteen_points_match_point() {
        let mut g = agenda();
        AdvancedAi::new().cast_modeled_match_point_veto(&mut g, 0);
        assert_eq!(
            g.congress.as_ref().unwrap().resolutions[2].ballots[&0],
            ("B:1".to_owned(), 6)
        );
        assert_eq!(g.players[0].diplomatic_favor, 592.0);
    }

    /// A seat with an assigned victory loses the game to the same vote.
    #[test]
    fn a_seat_with_an_assigned_victory_votes_too() {
        for lane in [
            VictoryTarget::Science,
            VictoryTarget::Culture,
            VictoryTarget::Religion,
            VictoryTarget::Domination,
        ] {
            let mut g = agenda();
            AdvancedAi::targeting(lane).cast_modeled_match_point_veto(&mut g, 0);
            assert_eq!(
                g.congress.as_ref().unwrap().resolutions[2].ballots[&0],
                ("B:1".to_owned(), 6),
                "{}",
                lane.as_str()
            );
        }
    }

    /// Among three, on level terms: the leader is the one that knows most, or it
    /// is left alone.
    #[test]
    fn a_table_stops_only_the_leader_that_runs_away() {
        let ballot = |known: usize, bid: Option<u32>, voted: bool| {
            let mut g = Game::new_full(3, 44, 26, 20261226160000, 250, 0, false);
            g.game_speed = crate::setup::GameSpeed::Online;
            g.turn = 200;
            for other in 1..3 {
                g.record_contact(0, other);
            }
            g.players[0].diplomatic_favor = 652.0;
            g.congress = agenda().congress;
            g.players[1].dvp = 15;
            for pid in 0..3 {
                let techs = if pid == 1 { known } else { 20 };
                let names: Vec<Name> = g.rules.techs.keys().take(techs).copied().collect();
                g.players[pid].techs = names.into_iter().collect();
                g.players[pid].civics.clear();
            }
            let world = &mut g.congress.as_mut().unwrap().resolutions[2];
            if let Some(votes) = bid {
                world.ballots.insert(1, ("A:1".to_owned(), votes));
            }
            if voted {
                world.ballots.insert(2, ("B:1".to_owned(), 1));
            }
            AdvancedAi::targeting(VictoryTarget::Culture).cast_modeled_match_point_veto(&mut g, 0);
            g.congress.as_ref().unwrap().resolutions[2]
                .ballots
                .get(&0)
                .cloned()
        };
        let against = |votes: u32| Some(("B:1".to_owned(), votes));
        assert_eq!(ballot(20, None, false), None, "an ordinary leader");
        assert_eq!(ballot(21, None, false), against(18), "all we have");
        assert_eq!(
            ballot(21, Some(12), true),
            against(12),
            "ours to carry alone"
        );
        assert_eq!(ballot(21, Some(12), false), against(7), "half of it");
        assert_eq!(ballot(21, Some(40), true), against(18), "what we can");
    }

    /// An ordinary leader, as the seats of a table see it.
    #[test]
    fn a_table_stops_a_stranger_and_lets_its_own_finish() {
        use SeatPlan::{Free, PlaysFor, Unknown};
        let votes = |line_up: &[SeatPlan], person: bool| {
            let mut g = Game::new_full(3, 44, 26, 20261230160000, 250, 0, false);
            g.game_speed = crate::setup::GameSpeed::Online;
            g.turn = 200;
            for other in 1..3 {
                g.record_contact(0, other);
            }
            let known: Vec<Name> = g.rules.techs.keys().take(20).copied().collect();
            for pid in 0..3 {
                g.players[pid].techs = known.iter().copied().collect();
                g.players[pid].civics.clear();
            }
            g.players[0].diplomatic_favor = 652.0;
            g.players[1].dvp = 15;
            g.congress = agenda().congress;
            if person {
                g.human_seats = [1].into();
            }
            let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
            ai.read_the_line_up(line_up);
            ai.cast_modeled_match_point_veto(&mut g, 0);
            let world = &g.congress.as_ref().unwrap().resolutions[2];
            world
                .ballots
                .get(&0)
                .is_some_and(|(choice, _)| choice == "B:1")
        };
        let named = PlaysFor(VictoryTarget::Diplomacy);
        assert!(votes(&[Free, named, Free], false));
        assert!(votes(&[named, named, Free], false));
        assert!(votes(&[named, Free, Free], false));
        assert!(votes(&[Free, Unknown, Free], false));
        assert!(!votes(&[Free, Free, named], false));
        assert!(votes(&[], true), "the person");
        assert!(!votes(&[], false), "nobody said who it is");
    }

    #[test]
    fn a_shorter_agenda_or_a_native_mirror_keeps_existing_votes() {
        for reason in ["short", "native", "no_favor", "no_penalty_choice"] {
            let mut g = agenda();
            let ai = AdvancedAi::new();
            match reason {
                "short" => {
                    g.congress.as_mut().unwrap().resolutions.remove(0);
                }
                "native" => g.host_observed = Arc::new(BTreeSet::from([(1, 1)])),
                "no_favor" => g.players[0].diplomatic_favor = 0.0,
                "no_penalty_choice" => {
                    g.congress.as_mut().unwrap().resolutions[2].choices.pop();
                }
                _ => unreachable!(),
            }
            ai.cast_modeled_match_point_veto(&mut g, 0);
            assert!(
                g.congress
                    .as_ref()
                    .unwrap()
                    .resolutions
                    .iter()
                    .all(|r| r.ballots.is_empty()),
                "{reason}"
            );
        }
    }
}
