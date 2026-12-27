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
//!   vote against the leading rival and keeps its Favor. Under
//!   `racer-names-the-likely-winner` that free vote is an `A` for the leading
//!   rival below [`GANGED_DVP`]: whoever names the winner earns a point.
//! - From [`BRACE_DVP`] points it votes `B` on itself with one vote, for the
//!   point that earns if the others vote it down. A session it is voted down
//!   in ends one point up at best, so under `racer-wastes-no-late-ballot` that
//!   waits for [`LATE_BRACE_DVP`], where one point wins. (The mod also does it
//!   from 14 points after any vote on it; not modelled.)
//! - Any other seat keeps [`CLAIM_RESERVE`] Favor back and votes `B` on the
//!   leading rival with three votes, or with half its Favor from
//!   [`VOTE_FLOOR_DVP`] points on (all of it from [`MATCH_POINT_DVP`]). It
//!   claims `A` only with [`CLAIM_VOTES`] votes, or [`OUTVOTE_VOTES`] from the
//!   floor on.
//!
//! **The other resolutions.** With `racer-spends-its-idle-favor` a racing seat
//! splits the Favor that ballot left evenly over them
//! ([`AdvancedAi::racer_splits_its_favor`]) and repeats the option and target
//! that won a kind of resolution earlier in the game
//! ([`AdvancedAi::vote_that_won_before`]); without it a seat that does not play
//! for Diplomacy casts its one free vote on each. In a real game the mod also
//! buys a few counts read off older games and sizes a World Leader claim from
//! the last session. Neither is modelled.
//!
//! Off a bench seat that plays as a live one this does nothing: a tournament
//! seat keeps the planner's ballots, and a real game keeps the mod's.

use super::*;
use crate::game::CongressResolution;

/// From here on the rivals vote as one against the leader of the race.
#[allow(non_snake_case)]
#[inline(always)]
fn GANGED_DVP() -> i64 { crate::ai::knobs::i6(752, 16) }
/// The votes below which a racing seat saves its Favor for the next session.
#[allow(non_snake_case)]
#[inline(always)]
fn RACE_VOTES() -> u32 { crate::ai::knobs::u(1302, 8) }
/// `DiploRacerGangSelf`: from here on the mod votes against its own seat.
#[allow(non_snake_case)]
#[inline(always)]
fn BRACE_DVP() -> i64 { crate::ai::knobs::i6(132, 16) }
/// `DiploRacerBraceFrom`: the same under `racer-wastes-no-late-ballot`.
#[allow(non_snake_case)]
#[inline(always)]
fn LATE_BRACE_DVP() -> i64 { crate::ai::knobs::i6(907, 19) }
/// `DiploVictoryClaimReserve`.
#[allow(non_snake_case)]
#[inline(always)]
fn CLAIM_RESERVE() -> f64 { crate::ai::knobs::f(303, 120.0) }
/// `DiploVictoryVoteFloor`.
#[allow(non_snake_case)]
#[inline(always)]
fn VOTE_FLOOR_DVP() -> i64 { crate::ai::knobs::i6(1802, 12) }
/// `DiploVictoryMatchPoint`.
#[allow(non_snake_case)]
#[inline(always)]
fn MATCH_POINT_DVP() -> i64 { crate::ai::knobs::i6(960, 18) }
/// `DiploVictoryClaimVotes`.
#[allow(non_snake_case)]
#[inline(always)]
fn CLAIM_VOTES() -> u32 { crate::ai::knobs::u(305, 12) }
/// Twice RHAI's median block of five (`DiploVictoryOutvoteFactor`).
#[allow(non_snake_case)]
#[inline(always)]
fn OUTVOTE_VOTES() -> u32 { crate::ai::knobs::u(1154, 10) }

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

    /// `racer-spends-its-idle-favor`: whether this bench seat splits what its
    /// World Leader ballot left over the session's other resolutions, as the
    /// mod does for a racing seat (`CivvisRacerIdleVotes`). The votes are
    /// [`AdvancedAi::diplomat_budget_congress_votes`]'s: an even share of the
    /// bank each, at most one vote more than there are rivals.
    pub(in crate::ai::advanced) fn racer_splits_its_favor(&self) -> bool {
        self.racer_spends_its_idle_favor && self.keeps_its_assignment && self.races_the_congress()
    }

    /// Keep what the last session decided: each law in force, which every
    /// player is shown. A law outlasts the session after its own by a turn, so
    /// a seat that looks each turn misses none.
    pub(super) fn note_congress_results(&mut self, g: &Game) {
        if !self.racer_splits_its_favor() {
            return;
        }
        for law in &g.active_congress_effects {
            self.congress_results.insert(
                law.resolution.clone(),
                format!("{}:{}", law.outcome, law.target),
            );
        }
    }

    /// The option and target that won this kind of resolution the last time
    /// this game voted on it, where a racing seat repeats it
    /// (`CivvisRacerLastWinner`). Not a penalty on ourselves, a target no longer
    /// offered, or a World Religion vote for a rival's faith or against our own.
    pub(in crate::ai::advanced) fn vote_that_won_before(
        &self,
        g: &Game,
        pid: usize,
        resolution: &CongressResolution,
    ) -> Option<String> {
        if !self.racer_splits_its_favor() {
            return None;
        }
        let won = self.congress_results.get(&resolution.id)?;
        let (outcome, target) = Game::congress_choice_parts(won);
        if outcome == "B" && *target == pid.to_string() {
            return None;
        }
        if resolution.id == "world_religion" {
            let ours = g.players[pid].religion.as_deref() == Some(target);
            if (outcome == "A") != ours {
                return None;
            }
        }
        resolution.choices.contains(won).then(|| won.clone())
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
            let kept = session.resolutions.len().saturating_sub(1) as f64 * g.congress_vote_cost(3);
            let votes = votes_for(favor - kept);
            let brace_from = if self.racer_wastes_no_late_ballot {
                LATE_BRACE_DVP()
            } else {
                BRACE_DVP()
            };
            let open = points < GANGED_DVP() || ours > points;
            if open && ours >= brace_from {
                (format!("B:{pid}"), 1)
            } else if open && votes >= RACE_VOTES() {
                claim(votes)
            } else if self.racer_names_the_likely_winner && points < GANGED_DVP() {
                (format!("A:{leader}"), 1)
            } else {
                against(1)
            }
        } else {
            let bank = if points >= MATCH_POINT_DVP() {
                favor
            } else if points >= VOTE_FLOOR_DVP() {
                favor / 2.0
            } else {
                favor - CLAIM_RESERVE()
            };
            let votes = votes_for(bank);
            let enough = if points < VOTE_FLOOR_DVP() {
                CLAIM_VOTES()
            } else {
                OUTVOTE_VOTES()
            };
            if points < GANGED_DVP() && votes >= enough {
                claim(votes)
            } else if points >= VOTE_FLOOR_DVP() {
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
    use crate::game::{CongressEffect, CongressSession};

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

    #[test]
    fn a_leader_votes_for_itself_with_what_it_can_spare() {
        // 18 Favor stays for the other resolution: 382 buys eleven more votes.
        let g = session(14, 400.0, 9);
        let diplomat = seat(Some(VictoryTarget::Diplomacy));
        assert_eq!(ballot(&diplomat, &g), Some(("A:0".into(), 11)));
        // From sixteen points the mod votes against its own seat.
        let g = session(16, 400.0, 9);
        assert_eq!(ballot(&diplomat, &g), Some(("B:0".into(), 1)));
        // Too few votes to win: the free one, and the Favor is kept.
        let g = session(14, 100.0, 9);
        assert_eq!(ballot(&diplomat, &g), Some(("B:4".into(), 1)));
        // A rival ahead at sixteen meets everybody's vote.
        let g = session(14, 400.0, 16);
        assert_eq!(ballot(&diplomat, &g), Some(("B:4".into(), 1)));
    }

    #[test]
    fn a_seat_near_the_finish_wastes_no_ballot() {
        let cast = |armed: bool, points: i64, favor: f64, lead: i64| {
            let mut ai = seat(Some(VictoryTarget::Diplomacy));
            if armed {
                ai.enable_racer_wastes_no_late_ballot();
            }
            ballot(&ai, &session(points, favor, lead)).expect("a ballot")
        };
        // On sixteen it claims instead of voting against itself.
        assert_eq!(cast(false, 16, 400.0, 9), ("B:0".into(), 1));
        assert_eq!(cast(true, 16, 400.0, 9), ("A:0".into(), 11));
        assert_eq!(cast(true, 18, 400.0, 9), ("A:0".into(), 11));
        assert_eq!(cast(true, 19, 400.0, 9), ("B:0".into(), 1));
        // Without the Favor for a claim the free vote goes to the leader's name.
        assert_eq!(cast(false, 16, 60.0, 9), ("B:0".into(), 1));
        assert_eq!(cast(true, 16, 60.0, 9), ("B:4".into(), 1));
        // Below sixteen both are the same.
        assert_eq!(cast(true, 8, 60.0, 9), cast(false, 8, 60.0, 9));
        assert_eq!(cast(true, 15, 400.0, 9), cast(false, 15, 400.0, 9));
    }

    #[test]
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

    #[test]
    fn a_racer_spends_what_the_claim_left_on_the_other_resolutions() {
        let trade_votes = |armed: bool, races: bool, points: i64, favor: f64| {
            let mut g = session(points, favor, 9);
            let mut ai = seat(Some(VictoryTarget::Domination));
            if races {
                ai.enable_domination_and_adaptive_race_the_congress();
            }
            if armed {
                ai.enable_racer_spends_its_idle_favor();
            }
            ai.vote_in_congress(&mut g, 0, GrandStrategy::Conquest);
            let session = g.congress.as_ref().expect("the session is open");
            session.resolutions[0]
                .ballots
                .get(&0)
                .map_or(0, |(_, votes)| *votes)
        };
        // No claim to make with 100 Favor: six votes, one more than there are
        // rivals, for 90. The claim of a leader at 14 takes 330 of its 400.
        assert_eq!(trade_votes(true, true, 8, 100.0), 6);
        assert_eq!(trade_votes(true, true, 14, 400.0), 5);
        // Without the rule, or for a seat that does not race: the free vote.
        for (armed, races) in [(false, true), (true, false)] {
            assert!(trade_votes(armed, races, 8, 100.0) <= 1, "{armed} {races}");
        }
    }

    #[test]
    fn a_racer_short_of_a_claim_names_the_likely_winner() {
        let cast = |armed: bool, races: bool, favor: f64, lead: i64| {
            let mut ai = seat(Some(VictoryTarget::Domination));
            if races {
                ai.enable_domination_and_adaptive_race_the_congress();
            }
            if armed {
                ai.enable_racer_names_the_likely_winner();
            }
            ballot(&ai, &session(8, favor, lead)).expect("a ballot")
        };
        assert_eq!(cast(true, true, 100.0, 9), ("A:4".into(), 1));
        assert_eq!(cast(true, true, 100.0, 15), ("A:4".into(), 1));
        // At sixteen the others vote against the leader, and +3 is near the end.
        assert_eq!(cast(true, true, 100.0, 16), ("B:4".into(), 1));
        // A seat that can claim the points still does.
        assert_eq!(cast(true, true, 300.0, 9), ("A:0".into(), 10));
        // Without the rule, or for a seat that does not race: the old vote.
        assert_eq!(cast(false, true, 100.0, 9), ("B:4".into(), 1));
        assert_eq!(cast(true, false, 100.0, 9).0, "B:4");
    }

    #[test]
    fn a_racer_repeats_the_vote_that_won() {
        let again = |armed: bool, id: &str, outcome: &str, target: &str, ours: Option<&str>| {
            let mut g = session(8, 100.0, 9);
            g.players[0].religion = ours.map(Into::into);
            g.active_congress_effects = vec![CongressEffect {
                resolution: id.into(),
                outcome: outcome.into(),
                target: target.into(),
                expires: 201,
            }];
            let mut ai = seat(Some(VictoryTarget::Culture));
            ai.enable_culture_and_religion_race_the_congress();
            if armed {
                ai.enable_racer_spends_its_idle_favor();
            }
            ai.note_congress_results(&g);
            g.active_congress_effects.clear();
            let ballot = CongressResolution {
                id: id.into(),
                title: String::new(),
                choices: ["A:0", "B:0", "A:3", "B:3", "A:Islam", "B:Islam"]
                    .map(String::from)
                    .to_vec(),
                ballots: Default::default(),
            };
            ai.vote_that_won_before(&g, 0, &ballot)
        };
        let vote = |choice: &str| Some(choice.to_string());
        assert_eq!(again(true, "trade_policy", "B", "3", None), vote("B:3"));
        assert_eq!(again(true, "trade_policy", "A", "0", None), vote("A:0"));
        assert_eq!(again(false, "trade_policy", "B", "3", None), None);
        // A penalty on ourselves, and a player no longer on the ballot.
        assert_eq!(again(true, "trade_policy", "B", "0", None), None);
        assert_eq!(again(true, "trade_policy", "A", "5", None), None);
        // A faith is strengthened if it is ours and condemned if it is not.
        let faith = |outcome, ours| again(true, "world_religion", outcome, "Islam", ours);
        assert_eq!(faith("A", Some("Islam")), vote("A:Islam"));
        assert_eq!(faith("B", Some("Islam")), None);
        assert_eq!(faith("A", None), None);
        assert_eq!(faith("B", None), vote("B:Islam"));
    }

    #[test]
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

    #[test]
    fn a_seat_that_does_not_race_spends_more_as_the_leader_nears_the_finish() {
        let ai = seat(Some(VictoryTarget::Domination));
        assert_eq!(ballot(&ai, &session(3, 200.0, 13)), Some(("B:4".into(), 6)));
        assert_eq!(ballot(&ai, &session(3, 200.0, 18)), Some(("B:4".into(), 8)));
        // Twelve votes above the reserve: the claim.
        assert_eq!(ballot(&ai, &session(3, 520.0, 9)), Some(("A:0".into(), 12)));
    }

    #[test]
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
