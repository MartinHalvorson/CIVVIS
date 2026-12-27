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
//! **RHAI v5 splits its votes** ([`rhai_five_ballot`], the `rhai-5-live`
//! chairs). The draw above pools every rival mod. On the ledger's 64 World
//! Leader sessions against RHAI v5 (2026-12-15 to 12-24, every level), by the
//! points our seat went in with:
//!
//! | session | carried `A:us` | carried `B:us` | the field draw's `B:us` |
//! |---|---|---|---|
//! | we lead, under 15 | 25 of 34 | 6 of 34 | none |
//! | we lead, 15 or more | 14 of 15 | 1 of 15 | 75% |
//!
//! Each rival votes by itself: about 55 in 100 vote `B` on whoever leads the
//! race, whatever its points, with 1 to 4 votes as a rule, and the rest vote
//! `A` on themselves with about 5. Split like that, 5 to 13 of our votes carry
//! the resolution. Given the live seat's points and Favor in each session, this
//! rule gives us 82% and 90% of the two rows, live 74% and 93%.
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
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn HOST_WORLD_LEADER_SELF_VOTES() -> u32 { crate::ai::knobs::u(849, 5) }
/// The live field's median `B` ballot against the leader.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn HOST_WORLD_LEADER_VETO_VOTES() -> u32 { crate::ai::knobs::u(850, 6) }

/// How many RHAI v5 rivals in 100 vote `B` on the leader of the Diplomatic race.
#[allow(non_snake_case)]
#[inline(always)]
fn RHAI_FIVE_AGAINST_PCT() -> u64 { crate::ai::knobs::u6(1384, 55) }
/// The votes on RHAI v5's `B` ballots at Immortal and Deity, by tenths.
const RHAI_FIVE_AGAINST_VOTES: [u32; 10] = [1, 1, 1, 1, 2, 2, 3, 4, 4, 6];
/// And on its ballots for itself.
const RHAI_FIVE_SELF_VOTES: [u32; 10] = [1, 1, 2, 3, 4, 5, 5, 6, 8, 11];

/// SplitMix64's finalizer over the game, the session and a salt. `seed` is the
/// game's own: the seed in a seat's view holds only the turn and the seat, so
/// until 2026-12-24 these draws came out the same in every game.
fn session_draw(seed: u64, convened: u32, salt: u64) -> u64 {
    let mut draw = seed
        .wrapping_add(u64::from(convened))
        .wrapping_add(salt)
        .wrapping_mul(0x9e37_79b9_7f4a_7c15);
    draw = (draw ^ (draw >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    draw = (draw ^ (draw >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    draw ^ (draw >> 31)
}

/// `(choice, votes)` an RHAI v5 rival casts on World Leader, drawn for this
/// chair and session alone.
fn rhai_five_ballot(g: &Game, pid: usize, seed: u64, convened: u32) -> (String, u32) {
    let draw = session_draw(seed, convened, 0x5648 + ((pid as u64) << 32));
    let tenth = (draw >> 32) as usize % 10;
    let leader = g
        .players
        .iter()
        .filter(|player| player.alive && player.is_major())
        .max_by_key(|player| (player.dvp, std::cmp::Reverse(player.id)))
        .map(|player| player.id);
    match leader {
        Some(leader) if leader != pid && draw % 100 < RHAI_FIVE_AGAINST_PCT() => {
            (format!("B:{leader}"), RHAI_FIVE_AGAINST_VOTES[tenth])
        }
        _ => (format!("A:{pid}"), RHAI_FIVE_SELF_VOTES[tenth]),
    }
}

/// Whether the field turns on a leader holding `points` at the session convened
/// on `convened`, as often as the live field's `B` carries: 62% of the time at
/// the line (21 of 34 sessions) and 80% above it (76 of 95 at 16 to 18). One draw a session, the same for every chair.
fn field_turns_on_the_leader(seed: u64, convened: u32, points: i64) -> bool {
    let turns_pct = match points {
        points if points < HOST_WORLD_LEADER_VETO_DVP => return false,
        HOST_WORLD_LEADER_VETO_DVP => 62,
        _ => 80,
    };
    session_draw(seed, convened, 0x574c) % 100 < turns_pct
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
        let seed = self.rival_leader_vote_seed?;
        let convened = g.congress.as_ref().map_or(g.turn, |s| s.convened);
        let leader = g
            .players
            .iter()
            .filter(|player| player.id != pid && player.alive && player.is_major())
            .max_by_key(|player| (player.dvp, std::cmp::Reverse(player.id)))
            .filter(|player| {
                g.contests_the_leader(pid, 1)
                    || field_turns_on_the_leader(seed, convened, player.dvp)
            });
        let contesting = g.contests_the_leader(pid, 1);
        let (choice, wanted) = match leader {
            _ if self.rival_votes_as_rhai_five && !contesting => {
                rhai_five_ballot(g, pid, seed, convened)
            }
            Some(leader) if contesting => (format!("B:{}", leader.id), contesting_votes(g)),
            Some(leader) => (format!("B:{}", leader.id), HOST_WORLD_LEADER_VETO_VOTES()),
            None => (format!("A:{pid}"), HOST_WORLD_LEADER_SELF_VOTES()),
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

    const SEED: u64 = 95_310;

    fn session(dvp: [i64; 3]) -> Game {
        let mut game = Game::new_full(3, 32, 20, 95_310, 250, 0, false);
        game.turn = 150;
        // A ballot names only civilizations the voter has met.
        for (one, other) in [(0, 1), (0, 2), (1, 2)] {
            game.record_contact(one, other);
        }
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
        ai.set_rival_votes_host_world_leader(SEED);
        ai
    }

    /// The first game, from [`SEED`], whose field does or does not turn.
    fn seed_where(turns: bool, turn: u32, points: i64) -> u64 {
        (SEED..)
            .find(|seed| field_turns_on_the_leader(*seed, turn, points) == turns)
            .unwrap()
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
            ("A:1".to_string(), HOST_WORLD_LEADER_SELF_VOTES()),
            "live, the field votes A on itself while the leader is under 15"
        );

        let mut game = session([15, 4, 3]);
        let mut turned = chair();
        turned.set_rival_votes_host_world_leader(seed_where(true, game.turn, 15));
        turned.vote_in_congress(&mut game, 1, GrandStrategy::Science);
        assert_eq!(
            ballot(&game, 1),
            ("B:0".to_string(), HOST_WORLD_LEADER_VETO_VOTES()),
            "and turns on a leader holding 15"
        );
    }

    #[test]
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
            ("A:0", HOST_WORLD_LEADER_SELF_VOTES())
        );
        // Our own seat is never a calibrated chair.
        game.handicap_exempt.insert(1);
        assert!(!game.contests_the_leader(1, 1));
    }

    #[test]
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
        let game = session([17, 4, 3]);
        let mut spared = chair();
        spared.set_rival_votes_host_world_leader(seed_where(false, game.turn, 17));
        for pid in [1, 2] {
            let (choice, votes) = spared.host_world_leader_ballot(&game, pid).unwrap();
            assert_eq!(choice, format!("A:{pid}"));
            assert_eq!(votes, HOST_WORLD_LEADER_SELF_VOTES());
        }
    }

    #[test]
    fn rhai_five_chairs_split_their_votes_on_a_leader_near_the_finish() {
        let mut rhai = chair();
        rhai.set_rival_votes_as_rhai_five();
        for points in [8, 18] {
            let game = session([points, 4, 3]);
            let (mut against, mut votes, mut both) = (0, 0, 0);
            for seed in 0..2_000 {
                rhai.set_rival_votes_host_world_leader(seed);
                // A seat votes on its view of the game, which hides the seed.
                let ballots = [1, 2].map(|pid| rhai.host_world_leader_ballot(&game, pid).unwrap());
                let turned = ballots.iter().filter(|(choice, _)| choice == "B:0").count();
                against += turned;
                both += usize::from(turned == 1);
                votes += ballots.iter().map(|(_, votes)| votes).sum::<u32>();
                for (pid, (choice, votes)) in [1, 2].into_iter().zip(&ballots) {
                    assert!(choice == "B:0" || *choice == format!("A:{pid}"), "{choice}");
                    assert!((1..=11).contains(votes));
                }
            }
            let share = against as f64 / 40.0;
            assert!((share - 55.0).abs() < 3.0, "{points} points: {share}");
            // Each chair draws by itself: one of the two turns in half the games.
            assert!((both as f64 / 20.0 - 49.5).abs() < 4.0, "{both}");
            let mean = f64::from(votes) / 4_000.0;
            assert!((mean - 3.4).abs() < 0.3, "{mean}");
        }
        // Whoever leads the race votes for itself.
        let game = session([18, 4, 3]);
        assert_eq!(rhai.host_world_leader_ballot(&game, 0).unwrap().0, "A:0");
        // A field told to contest the leader still does.
        let mut game = session([18, 4, 3]);
        game.ai_contests_diplomacy = true;
        for seed in 0..40 {
            rhai.set_rival_votes_host_world_leader(seed);
            assert_eq!(rhai.host_world_leader_ballot(&game, 1).unwrap().0, "B:0");
        }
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
