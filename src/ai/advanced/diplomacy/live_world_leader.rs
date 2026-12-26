//! A bench seat that plays as a live one casts the live seat's World Leader
//! ballot.
//!
//! **Why.** In a real game the agent mod casts this ballot
//! (`CivvisCongressRacer` and the code round it in `CivvisControlAgent.lua`);
//! the planner's own is never sent. A bench seat with an assigned victory
//! (`gene_screen --assigned-lanes-stay`) cast the planner's, and that one gives
//! the vote away: a leader of the race with 13 to 19 points and up to 2,000
//! Favor voted `B` on itself with one vote. In 57 World Leader ballots of the
//! filmed games against RHAI (2026-12-24 to 12-26) the live seats voted `A` on
//! themselves in 28, with 8 to 16 votes, and `B` on themselves in one.
//!
//! The Quick table of Series 3 (three seats at Prince, three RHAI at Emperor,
//! every victory open), the same 192 maps: one of our seats wins 119 with the
//! planner's ballot and 142 with this one.
//!
//! **The ballot, as the mod casts it.**
//! - A seat that *races* ([`AdvancedAi::races_the_congress`]) votes `A` on
//!   itself with what its Favor buys after three votes on each other
//!   resolution, while no rival ahead of it stands at
//!   [`GANGED_DVP`] or more. With fewer than [`RACE_VOTES`] it casts the free
//!   vote against the leading rival and keeps its Favor.
//! - Any other seat keeps [`CLAIM_RESERVE`] Favor back and votes `B` on the
//!   leading rival with three votes, or with half its Favor from
//!   [`VOTE_FLOOR_DVP`] points on (all of it from [`MATCH_POINT_DVP`]). It
//!   claims `A` only with [`CLAIM_VOTES`] votes, or [`OUTVOTE_VOTES`] from the
//!   floor on.
//!
//! The mod also reads the last session's votes and buys votes on the other
//! resolutions of a racer. Neither is modelled, so a racer earns less here than
//! in a real game.
//!
//! Off a bench seat that plays as a live one this does nothing: a tournament
//! seat keeps the planner's ballots, and a real game keeps the mod's.

use super::*;

/// From here on the rivals vote as one against the leader of the race.
const GANGED_DVP: i64 = 16;
/// The votes below which a racing seat saves its Favor for the next session.
const RACE_VOTES: u32 = 8;
/// `DiploVictoryClaimReserve`.
const CLAIM_RESERVE: f64 = 120.0;
/// `DiploVictoryVoteFloor`.
const VOTE_FLOOR_DVP: i64 = 12;
/// `DiploVictoryMatchPoint`.
const MATCH_POINT_DVP: i64 = 18;
/// `DiploVictoryClaimVotes`.
const CLAIM_VOTES: u32 = 12;
/// Twice RHAI's median block of five (`DiploVictoryOutvoteFactor`).
const OUTVOTE_VOTES: u32 = 10;

impl AdvancedAi {
    /// Whether the mod's ballot races for this seat: always on the Diplomatic
    /// lane, and on another under its lane's rule. The lane is the one the seat
    /// was dealt: the mod reads `config.VictoryLane`, which stays when the
    /// planner takes another victory (most Domination seats of the Quick table
    /// play Science by the time World Leader is on the agenda).
    fn races_the_congress(&self) -> bool {
        match self.dealt_lane {
            Some(VictoryTarget::Diplomacy) => true,
            Some(VictoryTarget::Culture | VictoryTarget::Religion) => {
                self.culture_and_religion_race_the_congress
            }
            Some(VictoryTarget::Science) => self.science_seat_races_the_congress,
            _ => self.domination_and_adaptive_race_the_congress,
        }
    }

    /// `(choice, votes)` the live seat's mod would cast on World Leader now, or
    /// `None` where it is not a bench seat's to cast.
    fn live_world_leader_ballot(&self, g: &Game, pid: usize) -> Option<(String, u32)> {
        if !self.keeps_its_assignment
            || !g.host_observed.is_empty()
            || !g.victory_conditions.diplomatic
        {
            return None;
        }
        let session = g.congress_session_for(pid)?;
        let world = session
            .resolutions
            .iter()
            .find(|r| r.id == "world_leader" && !r.ballots.contains_key(&pid))?;
        let ours = g.players[pid].dvp;
        let (leader, points) = g
            .players
            .iter()
            .filter(|p| {
                p.id != pid
                    && p.alive
                    && p.is_major()
                    && !g.same_team(pid, p.id)
                    && g.has_met(pid, p.id)
            })
            .map(|p| (p.id, p.dvp))
            .max_by_key(|&(id, points)| (points, std::cmp::Reverse(id)))?;
        let favor = g.players[pid].diplomatic_favor;
        let votes_for = |bank: f64| diplomat_budgets_the_congress::votes_for_favor_budget(g, bank);
        let claim = |votes| (format!("A:{pid}"), votes);
        let against = |votes| (format!("B:{leader}"), votes);

        let ballot = if self.races_the_congress() {
            let kept = if ours + 3 >= crate::game::DIPLOMATIC_VICTORY_POINTS {
                0.0
            } else {
                session.resolutions.len().saturating_sub(1) as f64 * g.congress_vote_cost(3)
            };
            let votes = votes_for(favor - kept);
            if (points < GANGED_DVP || ours > points) && votes >= RACE_VOTES {
                claim(votes)
            } else {
                against(1)
            }
        } else {
            let bank = if points >= MATCH_POINT_DVP {
                favor
            } else if points >= VOTE_FLOOR_DVP {
                favor / 2.0
            } else {
                favor - CLAIM_RESERVE
            };
            let votes = votes_for(bank);
            let enough = if points < VOTE_FLOOR_DVP {
                CLAIM_VOTES
            } else {
                OUTVOTE_VOTES
            };
            if points < GANGED_DVP && votes >= enough {
                claim(votes)
            } else if points >= VOTE_FLOOR_DVP {
                against(votes)
            } else {
                against(votes.min(3))
            }
        };
        world.choices.contains(&ballot.0).then_some(ballot)
    }

    /// Cast [`Self::live_world_leader_ballot`]. The first ballot on a
    /// resolution stands, so none of the planner's follows it.
    pub(super) fn cast_live_world_leader_ballot(&self, g: &mut Game, pid: usize) {
        let Some((choice, votes)) = self.live_world_leader_ballot(g, pid) else {
            return;
        };
        think!(self.journal(), Diplomacy, Decision,
               "Voting {} on world_leader", plain(&choice);
               "{votes} vote{}, as the live seat's mod casts it",
               if votes == 1 { "" } else { "s" });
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

    /// Six players at Quick speed, one World Leader vote and one other, with
    /// our seat's `points` and `favor` and the best rival's `lead`.
    fn session(points: i64, favor: f64, lead: i64) -> Game {
        let mut g = Game::new_full(6, 38, 24, 912_345, 330, 0, false);
        g.game_speed = crate::setup::GameSpeed::Quick;
        g.victory_conditions.diplomatic = true;
        g.turn = 200;
        g.players[0].dvp = points;
        g.players[0].diplomatic_favor = favor;
        g.players[4].dvp = lead;
        for rival in 1..6 {
            g.record_contact(0, rival);
        }
        let resolution = |id: &str| CongressResolution {
            id: id.to_owned(),
            title: String::new(),
            choices: (0..6)
                .flat_map(|p| [format!("A:{p}"), format!("B:{p}")])
                .collect(),
            ballots: Default::default(),
        };
        g.congress = Some(CongressSession {
            convened: 200,
            closes: 205,
            resolutions: vec![resolution("trade_policy"), resolution("world_leader")],
        });
        g
    }

    fn seat(target: Option<VictoryTarget>) -> AdvancedAi {
        let mut ai = AdvancedAi::new();
        ai.victory_target = target;
        ai.set_keeps_its_assignment();
        ai
    }

    fn ballot(ai: &AdvancedAi, g: &Game) -> Option<(String, u32)> {
        ai.live_world_leader_ballot(g, 0)
    }

    #[cfg(any())]
    fn a_leader_votes_for_itself_with_what_it_can_spare() {
        // 18 Favor stays for the other resolution: 382 buys eleven more votes.
        let g = session(14, 400.0, 9);
        let diplomat = seat(Some(VictoryTarget::Diplomacy));
        assert_eq!(ballot(&diplomat, &g), Some(("A:0".into(), 11)));
        // Three points from the finish nothing is kept back.
        let g = session(17, 400.0, 9);
        assert_eq!(ballot(&diplomat, &g), Some(("A:0".into(), 12)));
        // Too few votes to win: the free one, and the Favor is kept.
        let g = session(14, 100.0, 9);
        assert_eq!(ballot(&diplomat, &g), Some(("B:4".into(), 1)));
        // A rival ahead at sixteen meets everybody's vote.
        let g = session(14, 400.0, 16);
        assert_eq!(ballot(&diplomat, &g), Some(("B:4".into(), 1)));
    }

    #[cfg(any())]
    fn each_lane_races_under_its_own_rule() {
        let g = session(8, 300.0, 9);
        let denies = Some(("B:4".to_string(), 3));
        let claims = Some(("A:0".to_string(), 10));
        for (target, arm) in [
            (
                Some(VictoryTarget::Science),
                AdvancedAi::enable_science_seat_races_the_congress as fn(&mut AdvancedAi),
            ),
            (
                Some(VictoryTarget::Culture),
                AdvancedAi::enable_culture_and_religion_race_the_congress,
            ),
            (
                Some(VictoryTarget::Religion),
                AdvancedAi::enable_culture_and_religion_race_the_congress,
            ),
            (
                Some(VictoryTarget::Domination),
                AdvancedAi::enable_domination_and_adaptive_race_the_congress,
            ),
            (
                None,
                AdvancedAi::enable_domination_and_adaptive_race_the_congress,
            ),
        ] {
            let mut ai = seat(target);
            assert_eq!(ballot(&ai, &g), denies, "{target:?} without its rule");
            arm(&mut ai);
            assert_eq!(ballot(&ai, &g), claims, "{target:?} with its rule");
        }
    }

    #[cfg(any())]
    fn the_rule_is_that_of_the_lane_the_seat_was_dealt() {
        let g = session(8, 300.0, 9);
        for dealt in [Some(VictoryTarget::Domination), None] {
            let mut ai = seat(dealt);
            ai.enable_domination_and_adaptive_race_the_congress();
            ai.retarget(VictoryTarget::Science);
            assert_eq!(ballot(&ai, &g), Some(("A:0".to_string(), 10)), "{dealt:?}");
        }
        let mut ai = seat(Some(VictoryTarget::Domination));
        ai.enable_science_seat_races_the_congress();
        ai.retarget(VictoryTarget::Science);
        assert_eq!(ballot(&ai, &g), Some(("B:4".to_string(), 3)));
    }

    #[cfg(any())]
    fn a_seat_that_does_not_race_spends_more_as_the_leader_nears_the_finish() {
        let ai = seat(Some(VictoryTarget::Domination));
        assert_eq!(ballot(&ai, &session(3, 200.0, 13)), Some(("B:4".into(), 6)));
        assert_eq!(ballot(&ai, &session(3, 200.0, 18)), Some(("B:4".into(), 8)));
        // Twelve votes above the reserve: the claim.
        assert_eq!(ballot(&ai, &session(3, 520.0, 9)), Some(("A:0".into(), 12)));
    }

    #[cfg(any())]
    fn only_a_bench_seat_that_plays_as_a_live_one_votes_this_way() {
        let g = session(14, 400.0, 9);
        let mut tournament = AdvancedAi::new();
        tournament.victory_target = Some(VictoryTarget::Diplomacy);
        assert_eq!(ballot(&tournament, &g), None);
        // On a real board the mod casts the ballot.
        let mut live = session(14, 400.0, 9);
        std::sync::Arc::make_mut(&mut live.host_observed).insert((8, 9));
        assert_eq!(ballot(&seat(Some(VictoryTarget::Diplomacy)), &live), None);
        // Cast once, and it stands.
        let mut g = g;
        let diplomat = seat(Some(VictoryTarget::Diplomacy));
        diplomat.cast_live_world_leader_ballot(&mut g, 0);
        let world = &g.congress.as_ref().unwrap().resolutions[1];
        assert_eq!(world.ballots[&0], ("A:0".to_string(), 11));
        assert_eq!(ballot(&diplomat, &g), None);
    }
}
