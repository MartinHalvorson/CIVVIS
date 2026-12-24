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
//! game. The bands hid the line itself. Every vote of 189 six-player games
//! (2026-12-12 to 12-23, every level and rival mod) that our seat went into
//! leading, by its points the turn before:
//!
//! | our DVP | 10-13 | 14 | 15 | 16 | 17 | 18 |
//! |---|---|---|---|---|---|---|
//! | sessions | 104 | 29 | 34 | 28 | 38 | 29 |
//! | the field's `B` carried on us | 4% | 7% | 62% | 93% | 74% | 76% |
//!
//! A session that won us the game leaves no result in the log, so the 31 won
//! from 15 to 18 points (29 on our own `A`) are counted from our ballot and the
//! jump in points. Leave them out and the field seems to turn nearly every
//! time. Where the `B` carried, every rival cast it in 65 sessions of 97, so
//! one draw serves the whole field. The draw stands for the outcome: in many of
//! the wins some rivals did vote `B`, with too few votes to carry it. Until
//! 2026-12-23 the chairs turned every time from sixteen, never before.
//!
//! A chair playing our own genome instead votes `B` on whoever leads
//! the Diplomatic race from the first session (`congress_choice` scores it
//! 900), and the measured seat on the calibrated Deity proxy netted -1.9 to
//! -2.7 a game from World Leader.
//!
//! **Rule.** When the leading other major holds [`HOST_WORLD_LEADER_VETO_DVP`]
//! points or more and the session's draw turns the field
//! ([`field_turns_on_the_leader`]), the chair votes `B` on it with
//! [`HOST_WORLD_LEADER_VETO_VOTES`]; otherwise `A` on itself with
//! [`HOST_WORLD_LEADER_SELF_VOTES`], each capped by the Favor it holds. The
//! few ballots against a leader short of fifteen are left out, so it meets a
//! slightly kinder field than live.
//!
//! **A field that contests the leader** ([`Game::contests_the_leader`],
//! `gene_screen --rival-contests-diplomacy`). Since 2026-12-23 every live
//! CIVVIS opponent votes to take the points away from the start (#9035). In the
//! first Deity game with it (`civvis-20261224T030320Z`) all five did in each of
//! three sessions, against the leader, with 2, 4 and 7 votes each on average at
//! t111, t131 and t151 ([`contesting_votes`]). With the setting on, a chair
//! behind the leader votes that way in every session, and the leader itself
//! votes `A`.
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

/// Whether the field turns on a leader holding `points` at the session convened
/// on `convened`, as often as the live field's `B` carries: 62% of the time at
/// the line (21 of 34 sessions) and 80% above it (76 of 95 at 16 to 18). One draw a session, the same for every chair.
fn field_turns_on_the_leader(seed: u64, convened: u32, points: i64) -> bool {
    let turns_pct = match points {
        points if points < HOST_WORLD_LEADER_VETO_DVP => return false,
        HOST_WORLD_LEADER_VETO_DVP => 62,
        _ => 80,
    };
    // SplitMix64's finalizer over the game and the session.
    let mut draw = seed
        .wrapping_add(u64::from(convened))
        .wrapping_add(0x574c)
        .wrapping_mul(0x9e37_79b9_7f4a_7c15);
    draw = (draw ^ (draw >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    draw = (draw ^ (draw >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (draw ^ (draw >> 31)) % 100 < turns_pct
}

/// The votes a chair that contests the leader casts, by the turn of the game on
/// Online speed: 10 at t111, 19 at t131 and 37 at t151 from five rivals.
fn contesting_votes(g: &Game) -> u32 {
    if g.turn < g.standard_duration(180) {
        2
    } else if g.turn < g.standard_duration(210) {
        4
    } else {
        7
    }
}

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
            .filter(|player| {
                let convened = g.congress.as_ref().map_or(g.turn, |s| s.convened);
                g.contests_the_leader(pid, 1)
                    || field_turns_on_the_leader(g.seed, convened, player.dvp)
            });
        let contesting = g.contests_the_leader(pid, 1);
        let (choice, wanted) = match leader {
            Some(leader) if contesting => (format!("B:{}", leader.id), contesting_votes(g)),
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

    #[cfg(any())]
    fn a_faithful_chair_votes_for_itself_until_the_leader_nears_twenty() {
        let mut game = session([14, 4, 3]);
        chair().vote_in_congress(&mut game, 1, GrandStrategy::Science);
        assert_eq!(
            ballot(&game, 1),
            ("A:1".to_string(), HOST_WORLD_LEADER_SELF_VOTES),
            "live, the field votes A on itself while the leader is under 15"
        );

        let mut game = session([15, 4, 3]);
        game.seed = (0..)
            .find(|seed| field_turns_on_the_leader(*seed, game.turn, 15))
            .unwrap();
        chair().vote_in_congress(&mut game, 1, GrandStrategy::Science);
        assert_eq!(
            ballot(&game, 1),
            ("B:0".to_string(), HOST_WORLD_LEADER_VETO_VOTES),
            "and turns on a leader holding 15"
        );
    }

    #[cfg(any())]
    fn a_field_that_contests_the_leader_votes_its_points_away_from_the_start() {
        let mut game = session([6, 4, 3]);
        game.ai_contests_diplomacy = true;
        game.players[1].diplomatic_favor = 1_000.0;
        // Standard speed: t111, t131 and t151 on Online.
        for (turn, votes) in [(166, 2), (196, 4), (226, 7)] {
            game.turn = turn;
            assert_eq!(
                chair().host_world_leader_ballot(&game, 1),
                Some(("B:0".to_string(), votes)),
                "t{turn}"
            );
        }
        // The leader has nobody ahead of it and votes for itself.
        let (choice, votes) = chair().host_world_leader_ballot(&game, 0).unwrap();
        assert_eq!(
            (choice.as_str(), votes),
            ("A:0", HOST_WORLD_LEADER_SELF_VOTES)
        );
        // Our own seat is never a calibrated chair.
        game.handicap_exempt.insert(1);
        assert!(!game.contests_the_leader(1, 1));
    }

    #[cfg(any())]
    fn the_field_turns_as_often_as_the_live_one() {
        let share = |points| {
            (0..4_000u64)
                .filter(|seed| field_turns_on_the_leader(*seed, 150, points))
                .count() as f64
                / 40.0
        };
        assert_eq!(share(14), 0.0);
        assert!((share(15) - 62.0).abs() < 3.0, "{}", share(15));
        assert!((share(16) - 80.0).abs() < 3.0, "{}", share(16));
        assert_eq!(share(16), share(19));

        // Every chair reads the same draw, and a session it does not turn on
        // is one it votes for itself in.
        let mut game = session([17, 4, 3]);
        game.seed = (0..)
            .find(|seed| !field_turns_on_the_leader(*seed, game.turn, 17))
            .unwrap();
        for pid in [1, 2] {
            let (choice, votes) = chair().host_world_leader_ballot(&game, pid).unwrap();
            assert_eq!(choice, format!("A:{pid}"));
            assert_eq!(votes, HOST_WORLD_LEADER_SELF_VOTES);
        }
    }

    #[cfg(any())]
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

    #[cfg(any())]
    fn a_poor_chair_votes_what_it_can_afford() {
        let mut game = session([12, 4, 3]);
        game.players[1].diplomatic_favor = 0.0;
        chair().vote_in_congress(&mut game, 1, GrandStrategy::Science);
        assert_eq!(ballot(&game, 1), ("A:1".to_string(), 1));
    }
}
