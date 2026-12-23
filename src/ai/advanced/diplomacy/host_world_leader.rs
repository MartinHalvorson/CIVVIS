//! A calibrated rival chair votes on World Leader the way the live Deity
//! field does.
//!
//! **Why.** Live, the Firaxis majors vote `A` (+2) for themselves on World
//! Leader and turn on the leader only near the finish. Over 56 World Leader
//! sessions in the 18 Deity Small logs with every victory on
//! (2026-12-04..08, `wc_ballot_context.dv_prediction.review_voters`), the
//! rivals cast 230 `A:self` ballots (median 5 votes), 48 `B:us` (median 6)
//! and 2 `B` on anyone else. The `B:us` ballots track our points:
//!
//! | our DVP at the session | rival ballots `B:us` |
//! |---|---|
//! | under 12 | 6 of 170 (4%) |
//! | 12-15 | 16 of 80 (20%) |
//! | 16 or more | 26 of 30 (87%) |
//!
//! so our seat took the +2 in 20 sessions and the -2 in 7, a net +1.44 a
//! game. The bands hid the line itself. In 336 sessions of 189 six-player
//! games (2026-12-12 to 12-23, every level and rival mod), with our seat
//! leading on the board of the turn before the vote:
//!
//! | our DVP | 10-13 | 14 | 15 | 16 | 17 | 18 |
//! |---|---|---|---|---|---|---|
//! | rival ballots `B:us` | 9% | 18% | 88% | 87% | 84% | 92% |
//!
//! The field turns at fifteen, five short of the win and the most one session
//! can pay. Until 2026-12-23 the chairs waited for sixteen.
//!
//! A chair playing our own genome instead votes `B` on whoever leads
//! the Diplomatic race from the first session (`congress_choice` scores it
//! 900), and the measured seat on the calibrated Deity proxy netted -1.9 to
//! -2.7 a game from World Leader.
//!
//! **Rule.** When the leading other major holds [`HOST_WORLD_LEADER_VETO_DVP`]
//! points or more, the chair votes `B` on it with
//! [`HOST_WORLD_LEADER_VETO_VOTES`]; otherwise `A` on itself with
//! [`HOST_WORLD_LEADER_SELF_VOTES`], each capped by the Favor it holds. The
//! one ballot in ten against a leader short of fifteen is left out, so it
//! meets a slightly kinder field than live.
//!
//! The ballot is cast before any other writer reaches the resolution, and
//! `do_congress_vote` keeps the first ballot, so neither the match-point veto
//! nor a congress gene the chair carries overrides it. Set only by
//! `gene_screen`'s faithful rival chairs; every other seat is unchanged.

use super::*;

/// The leading rival's Diplomatic Victory Points at which the live field turns
/// its World Leader ballots on it.
pub(super) const HOST_WORLD_LEADER_VETO_DVP: i64 = 15;
/// The live field's median `A:self` ballot.
pub(super) const HOST_WORLD_LEADER_SELF_VOTES: u32 = 5;
/// The live field's median `B` ballot against the leader.
pub(super) const HOST_WORLD_LEADER_VETO_VOTES: u32 = 6;

impl AdvancedAi {
    /// `(choice, votes)` the live field would cast on World Leader, or `None`
    /// when this seat is not a calibrated rival chair.
    pub(super) fn host_world_leader_ballot(&self, g: &Game, pid: usize) -> Option<(String, u32)> {
        if !self.rival_votes_host_world_leader {
            return None;
        }
        let leader = g
            .players
            .iter()
            .filter(|player| {
                player.id != pid
                    && player.alive
                    && !player.is_minor
                    && !player.is_barbarian
                    && !player.is_free_city
            })
            .max_by_key(|player| (player.dvp, std::cmp::Reverse(player.id)))
            .filter(|player| player.dvp >= HOST_WORLD_LEADER_VETO_DVP);
        let (choice, wanted) = match leader {
            Some(leader) => (format!("B:{}", leader.id), HOST_WORLD_LEADER_VETO_VOTES),
            None => (format!("A:{pid}"), HOST_WORLD_LEADER_SELF_VOTES),
        };
        Some((choice, wanted.min(g.congress_affordable_votes(pid)).max(1)))
    }

    /// Cast [`Self::host_world_leader_ballot`] on an open World Leader
    /// resolution this chair has not voted on.
    pub(super) fn cast_host_world_leader_ballot(&self, g: &mut Game, pid: usize) {
        let open = g.congress.as_ref().is_some_and(|session| {
            g.turn < session.closes
                && session
                    .resolutions
                    .iter()
                    .any(|r| r.id == "world_leader" && !r.ballots.contains_key(&pid))
        });
        if !open {
            return;
        }
        let Some((choice, votes)) = self.host_world_leader_ballot(g, pid) else {
            return;
        };
        let valid = g.congress.as_ref().is_some_and(|session| {
            session
                .resolutions
                .iter()
                .any(|r| r.id == "world_leader" && r.choices.contains(&choice))
        });
        if !valid {
            return;
        }
        think!(self.journal(), Diplomacy, Decision,
               "Voting {} on world_leader", plain(&choice);
               "{votes} votes, as the live field does");
        let _ = g.apply(
            pid,
            &Action::CongressVote {
                resolution: Name::new("world_leader"),
                choice,
                votes,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{CongressResolution, CongressSession};

    fn session(dvp: [i64; 3]) -> Game {
        let mut game = Game::new_full(3, 32, 20, 95_310, 250, 0, false);
        game.turn = 150;
        for (pid, points) in dvp.into_iter().enumerate() {
            game.players[pid].dvp = points;
            game.players[pid].diplomatic_favor = 200.0;
        }
        let choices = (0..3)
            .flat_map(|pid| [format!("A:{pid}"), format!("B:{pid}")])
            .collect();
        // The chair under test, pid 1, is the seat whose turn it is.
        game.current = 1;
        game.congress = Some(CongressSession {
            convened: game.turn,
            closes: game.turn + 5,
            resolutions: vec![CongressResolution {
                id: "world_leader".into(),
                title: "World Leader".into(),
                choices,
                ballots: Default::default(),
            }],
        });
        game
    }

    fn chair() -> AdvancedAi {
        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        ai.enable_tournament_ballots();
        ai.set_rival_votes_host_world_leader();
        ai
    }

    fn ballot(game: &Game, pid: usize) -> (String, u32) {
        game.congress.as_ref().unwrap().resolutions[0].ballots[&pid].clone()
    }

    #[test]
    fn a_faithful_chair_votes_for_itself_until_the_leader_nears_twenty() {
        let mut game = session([14, 4, 3]);
        chair().vote_in_congress(&mut game, 1, GrandStrategy::Science);
        assert_eq!(
            ballot(&game, 1),
            ("A:1".to_string(), HOST_WORLD_LEADER_SELF_VOTES),
            "live, the field votes A on itself while the leader is under 15"
        );

        let mut game = session([15, 4, 3]);
        chair().vote_in_congress(&mut game, 1, GrandStrategy::Science);
        assert_eq!(
            ballot(&game, 1),
            ("B:0".to_string(), HOST_WORLD_LEADER_VETO_VOTES),
            "and turns on a leader holding 15"
        );
    }

    #[test]
    fn the_free_vote_path_casts_the_same_ballot_and_an_ordinary_seat_is_unchanged() {
        let mut game = session([12, 4, 3]);
        chair().finish_tournament_ballots(&mut game, 1);
        assert_eq!(ballot(&game, 1).0, "A:1");

        let mut game = session([12, 4, 3]);
        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        ai.enable_tournament_ballots();
        ai.vote_in_congress(&mut game, 1, GrandStrategy::Science);
        assert_eq!(
            ballot(&game, 1).0,
            "B:0",
            "a seat without the switch still votes against the leader"
        );
    }

    #[test]
    fn a_poor_chair_votes_what_it_can_afford() {
        let mut game = session([12, 4, 3]);
        game.players[1].diplomatic_favor = 0.0;
        chair().vote_in_congress(&mut game, 1, GrandStrategy::Science);
        assert_eq!(ballot(&game, 1), ("A:1".to_string(), 1));
    }
}
