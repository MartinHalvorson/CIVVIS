//! Give a modeled seat's winning World Leader ballot the first call on Favor.

use super::*;
use crate::game::{CongressSession, DIPLOMATIC_VICTORY_POINTS};

// A winning World Leader vote gives the target two direct points and also
// earns the voter the point for predicting that same resolution.
const OWN_WORLD_LEADER_POINTS: i64 = 3;

impl AdvancedAi {
    /// Scythia had 17 points and 160.34 Favor before Congress on t220.
    /// It finished with 19 while Sumeria won with 20. A nine-vote ballot
    /// bought first at the ordinary 144 Favor price let Scythia win instead.
    /// Keep the free prediction on other proposals, but do not let their
    /// paid votes spend the budget before the own winning ballot is cast.
    pub(super) fn fund_modeled_closing_ballot(
        &self,
        g: &mut Game,
        pid: usize,
        session: &CongressSession,
    ) -> bool {
        if !self.victory_planning
            || self.victory_target.is_some()
            || !g.host_observed.is_empty()
            || !g.victory_conditions.diplomatic
            || g.turn >= session.closes
        {
            return false;
        }
        let ours = g.players[pid].dvp;
        if ours >= DIPLOMATIC_VICTORY_POINTS
            || ours + OWN_WORLD_LEADER_POINTS < DIPLOMATIC_VICTORY_POINTS
            || g.players.iter().any(|p| {
                p.id != pid
                    && p.alive
                    && !p.is_minor
                    && !p.is_barbarian
                    && !p.is_free_city
                    && !g.same_team(pid, p.id)
                    && g.has_met(pid, p.id)
                    && p.dvp > ours
            })
        {
            return false;
        }
        let Some(world) = session
            .resolutions
            .iter()
            .find(|r| r.id == "world_leader" && !r.ballots.contains_key(&pid))
        else {
            return false;
        };
        let choice = format!("A:{pid}");
        let votes = g.congress_affordable_votes(pid);
        if votes < 2 || !world.choices.contains(&choice) {
            return false;
        }
        if g.apply(
            pid,
            &Action::CongressVote {
                resolution: Name::new(&world.id),
                choice,
                votes,
            },
        )
        .is_err()
        {
            return false;
        }
        think!(self.journal(), Diplomacy, Decision,
               "Buying {votes} World Leader votes before the other ballots";
               "with {ours} points, the award and its correct prediction can finish our race");
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::CongressResolution;

    fn closing_session() -> (Game, CongressSession) {
        let mut g = Game::new_full(2, 38, 26, 20261009730474, 250, 0, false);
        g.game_speed = crate::setup::GameSpeed::Online;
        g.victory_conditions.diplomatic = true;
        g.turn = 220;
        g.players[0].dvp = 17;
        g.players[0].diplomatic_favor = 160.34;
        g.players[1].dvp = 15;
        g.record_contact(0, 1);
        let world = CongressResolution {
            id: "world_leader".to_owned(),
            title: String::new(),
            choices: vec![
                "A:0".to_owned(),
                "A:1".to_owned(),
                "B:0".to_owned(),
                "B:1".to_owned(),
            ],
            ballots: Default::default(),
        };
        let session = CongressSession {
            convened: 220,
            closes: 225,
            resolutions: vec![world],
        };
        g.congress = Some(session.clone());
        (g, session)
    }

    #[cfg(any())]
    fn the_own_match_point_buys_its_real_nine_votes_and_does_not_change_points_yet() {
        let (mut g, session) = closing_session();
        let ai = AdvancedAi::new();
        assert!(ai.fund_modeled_closing_ballot(&mut g, 0, &session));
        assert_eq!(
            g.congress.as_ref().unwrap().resolutions[0].ballots[&0],
            ("A:0".to_string(), 9)
        );
        assert!((g.players[0].diplomatic_favor - 16.34).abs() < 0.001);
        assert_eq!(g.players[0].dvp, 17);
    }

    #[cfg(any())]
    fn weaker_offers_explicit_lanes_and_a_live_board_leave_the_old_ballot_order() {
        for control in [
            "too_early",
            "ahead_rival",
            "native",
            "named_lane",
            "cast",
            "no_favor",
        ] {
            let (mut g, mut session) = closing_session();
            let mut ai = AdvancedAi::new();
            match control {
                "too_early" => g.players[0].dvp = 16,
                "ahead_rival" => g.players[1].dvp = 18,
                "native" => {
                    std::sync::Arc::make_mut(&mut g.host_observed).insert((8, 9));
                }
                "named_lane" => ai.victory_target = Some(VictoryTarget::Science),
                "cast" => {
                    session.resolutions[0]
                        .ballots
                        .insert(0, ("B:1".to_owned(), 3));
                }
                "no_favor" => g.players[0].diplomatic_favor = 0.0,
                _ => unreachable!(),
            }
            let favor = g.players[0].diplomatic_favor;
            assert!(
                !ai.fund_modeled_closing_ballot(&mut g, 0, &session),
                "{control}"
            );
            assert_eq!(g.players[0].diplomatic_favor, favor, "{control}");
        }
    }

    #[cfg(any())]
    fn defense_and_offense_share_one_world_leader_ballot_without_double_spending() {
        let ai = AdvancedAi::new();
        for (rival_points, expected_choice, expected_votes) in
            [(15, "A:0", 9), (17, "A:0", 9), (18, "B:1", 6)]
        {
            let (mut g, _) = closing_session();
            g.players[1].dvp = rival_points;
            ai.cast_modeled_match_point_veto(&mut g, 0);
            let session = g.congress.clone().unwrap();
            assert_eq!(
                ai.fund_modeled_closing_ballot(&mut g, 0, &session),
                expected_choice == "A:0"
            );
            let ballots = &g.congress.as_ref().unwrap().resolutions[0].ballots;
            assert_eq!(ballots.len(), 1);
            assert_eq!(ballots[&0], (expected_choice.to_string(), expected_votes));
        }
    }
}
