//! `diplomat-budgets-the-congress`: a Diplomatic seat plans its World Congress
//! session as one Favor budget — voting `world_leader` first, using the
//! one-vote self-vote gambit when outvoted as leader, vetoing rival match
//! points, and splitting remaining Favor evenly across the other resolutions.
//!
//! **Why.** In `vote_in_congress` (`advanced/diplomacy.rs`), resolutions are
//! voted in session order and `congress_ballot_size` returns
//! `g.congress_affordable_votes(pid)` for every resolution. On a standard
//! three-resolution session (`[res_0, res_1, world_leader]`):
//! 1. The Diplomatic seat dumps 100% of its Diplomatic Favor onto `res_0`
//!    (e.g., 9 votes = 144 Favor on Online), leaving 0 Favor (1 vote) for
//!    `res_1` and `world_leader`.
//! 2. Both `fund_modeled_closing_ballot` and `cast_modeled_match_point_veto`
//!    explicitly return early when `self.victory_target.is_some()`, excluding
//!    assigned Diplomatic seats from prioritizing `world_leader` or vetoing
//!    rival Diplomatic match points.
//!    (Since 2026-12-26 the veto is cast with an assigned victory as well.)
//! 3. As first mover (`seat 0`) and DVP leader, casting `A:self` with 1 vote
//!    loses 1-to-5 against five rivals voting `B:self` (`-2 DVP`, `+0`
//!    prediction, while all five rivals earn `+1 DVP`), causing the Diplomatic
//!    specialist to go backwards on `world_leader` sessions and win 0/64
//!    Diplomatic victories on calibrated Immortal while rivals won 4/64.
//!
//! **Design.** Active when `diplomat-budgets-the-congress` is enabled,
//! Diplomatic Victory is enabled, and the seat is either racing Diplomacy
//! (`VictoryTarget::Diplomacy` or `GrandStrategy::Diplomacy`) or playing
//! adaptively (`active_victory_target(g).is_none()`, so adaptive seats do not
//! dump 100% of their Favor onto `res_0` while in `Science`/`Culture`/
//! `Expansion`/`Recovery` and leave `world_leader` unfunded):
//! 1. **Evaluate `world_leader` first** before other resolutions drain Favor:
//!    - If a rival is at Diplomatic match point (`dvp + session_max >= 20`),
//!      vote `B:{rival}` (spending enough votes to ensure the veto passes when
//!      needed, or 1 free vote when rivals already carry the block).
//!    - If we are the DVP leader (`Some(pid) == congress_diplomatic_leader`):
//!      vote `A:{pid}` with enough votes to beat rival `B:{pid}` opposition
//!      when affordable (`+3 DVP` = `+2` award + `+1` prediction), and with all
//!      we can spare where the session can finish the race
//!      ([`AdvancedAi::leader_outbids`]); otherwise
//!      cast **1 free vote on `B:{pid}`** (the self-vote gambit: net `-1 DVP`
//!      instead of `-2 DVP` at 0 Favor cost, saving 100% of Favor to sweep the
//!      other resolutions for `+2 DVP` -> net `+1 DVP`).
//!    - If a rival leads below match point: vote `A:{pid}` when we can outvote
//!      their `B:{leader}` consensus (`+3 DVP`), else ride `B:{leader}` with 1
//!      free vote (`+1 DVP` at 0 Favor cost while knocking `-2 DVP` off the
//!      leader).
//! 2. **Split remaining Favor across remaining resolutions**: divide current
//!    Favor evenly by the count of unvoted non-`world_leader` resolutions and
//!    convert via the exact quadratic vote curve (`2k(k+1)` Online, `3k(k+1)`
//!    Quick, `5k(k+1)` Standard), capped at `living_rivals + 1` (minimum 4) so surplus Favor is
//!    banked instead of overpaying on one resolution. Preserves
//!    `world-religion-condemns-the-faith-2` overrides on `world_religion`.
//!
//! **The leader outbids (2026-12-26).** From 14 points on a leader expected five
//! votes more against it than it saw, gave the vote up and voted against itself,
//! with 800 to 2,000 Favor unspent; its rivals had cast one vote each. In 9 of 26
//! such votes that cost it four points and mostly 20 turns. Nothing is lost by a
//! bid that fails, so it now bids what it can, before it stops a rival that is
//! behind. `docs/VICTORY_GENES.md`, section
//! 12, has the tables.
//!
//! Fog-honest: reads only public DVP, our own Diplomatic Favor, living major
//! counts, and ballots already cast in the session. Exact no-op when off.

use super::*;
use crate::game::{CongressResolution, CongressSession, DIPLOMATIC_VICTORY_POINTS};

/// Minimum cap on votes spent on a single non-`world_leader` resolution so a
/// small table still puts credible weight behind its prediction without
/// overspending the session budget.
const MIN_RESOLUTION_VOTE_CAP: u32 = 4;

/// Maximum votes spent on a pre-match-point `world_leader` push when other
/// resolutions remain in the session.
const MAX_PRE_MATCH_WORLD_LEADER_VOTES: u32 = 8;

/// Extra opposition buffer assumed when rivals enter their own Diplomatic
/// match-point veto range (`ours + possible >= 20`).
const MATCH_POINT_RIVAL_VETO_BUFFER: u32 = 5;

/// What winning `A:{self}` on `world_leader` pays: the award and the point for
/// having predicted it.
const WORLD_LEADER_WORTH: i64 = 3;

/// Convert a Favor `budget` into the maximum votes it can pay for under the
/// host's quadratic Congress curve (`Game::congress_affordable_votes`).
pub(super) fn votes_for_favor_budget(g: &Game, budget: f64) -> u32 {
    let favor = budget.max(0.0);
    let factor = g.congress_paid_vote_cost_factor();
    let paid = ((1.0 + 4.0 * favor / factor).sqrt() - 1.0) / 2.0;
    paid.floor().clamp(0.0, (u32::MAX - 1) as f64) as u32 + 1
}

/// Exact Favor cost of casting `votes` on one resolution (`1` vote is free).
fn favor_cost_of_votes(g: &Game, votes: u32) -> f64 {
    let paid = votes.saturating_sub(1) as f64;
    let factor = g.congress_paid_vote_cost_factor();
    factor * paid * (paid + 1.0)
}

/// Living major rivals of `pid` (not minor, barbarian, free city, or teammate).
fn living_major_rivals(g: &Game, pid: usize) -> Vec<usize> {
    g.players
        .iter()
        .filter(|p| p.id != pid && p.alive && p.is_major() && !g.same_team(pid, p.id))
        .map(|p| p.id)
        .collect()
}

/// Total votes already cast on `choice` in `resolution`.
fn observed_votes_for(resolution: &CongressResolution, choice: &str) -> u32 {
    resolution
        .ballots
        .values()
        .filter(|(cast, _)| cast == choice)
        .map(|(_, votes)| *votes)
        .sum()
}

/// Total votes already cast on outcome `outcome` (`"A"` or `"B"`) in
/// `resolution`.
fn observed_outcome_votes(resolution: &CongressResolution, outcome: &str) -> u32 {
    resolution
        .ballots
        .values()
        .filter(|(cast, _)| Game::congress_choice_parts(cast).0 == outcome)
        .map(|(_, votes)| *votes)
        .sum()
}

impl AdvancedAi {
    /// Whether `diplomat-budgets-the-congress` manages this seat's Congress
    /// session. Covers assigned Diplomatic seats, seats currently in
    /// `GrandStrategy::Diplomacy`, and adaptive seats
    /// (`active_victory_target(g).is_none()`) whenever Diplomatic Victory is
    /// enabled; assigned non-Diplomatic seats remain exact no-ops.
    pub(super) fn diplomat_budgets_congress_active(
        &self,
        g: &Game,
        strategy: GrandStrategy,
    ) -> bool {
        g.victory_conditions.diplomatic
            && (self.racer_splits_its_favor()
                || self.diplomat_budgets_the_congress
                    && (self.active_victory_target(g) == Some(VictoryTarget::Diplomacy)
                        || strategy == GrandStrategy::Diplomacy
                        || self.active_victory_target(g).is_none()))
    }

    /// Choose `(choice, votes)` for `world_leader` using public DVP, living
    /// rival counts, already-cast ballots, and our current Diplomatic Favor.
    pub(super) fn diplomat_world_leader_ballot(
        &self,
        g: &Game,
        pid: usize,
        session: &CongressSession,
        world: &CongressResolution,
    ) -> Option<(String, u32)> {
        let rivals = living_major_rivals(g, pid);
        let unvoted_rivals = rivals
            .iter()
            .filter(|id| !world.ballots.contains_key(id))
            .count() as u32;
        let predictions = session
            .resolutions
            .iter()
            .filter(|r| !r.id.starts_with("emergency:"))
            .count() as i64;
        let possible = 2 + predictions;
        let ours = g.players[pid].dvp;
        let affordable = g.congress_affordable_votes(pid);
        let own_a = format!("A:{pid}");
        let own_b = format!("B:{pid}");
        let has_choice = |choice: &str| world.choices.iter().any(|c| c == choice);

        // 0. Finish our own race before stopping anybody else's.
        let leader = Self::congress_diplomatic_leader(g);
        let bid = (leader == Some(pid) && has_choice(&own_a))
            .then(|| self.leader_outbids(g, pid, session, world))
            .flatten();
        if let Some((votes, true)) = bid {
            return Some((own_a, votes));
        }
        // `congress-closes-when-favor-carries-it`: a seat tied for the DVP
        // lead (e.g. higher seat id losing the leader tie-break) still closes
        // `A:{pid}` before vetoing its rival whenever Favor can carry it to 20.
        if self.congress_closes_when_favor_carries_it
            && has_choice(&own_a)
            && ours + WORLD_LEADER_WORTH >= DIPLOMATIC_VICTORY_POINTS
        {
            let max_dvp = g
                .players
                .iter()
                .filter(|p| p.alive && p.is_major())
                .map(|p| p.dvp)
                .max()
                .unwrap_or(0);
            if ours >= max_dvp {
                let needed_close = observed_outcome_votes(world, "B")
                    .saturating_add(unvoted_rivals)
                    .saturating_add(1)
                    .saturating_sub(observed_outcome_votes(world, "A"))
                    .max(1);
                if affordable >= needed_close {
                    return Some((own_a, affordable));
                }
            }
        }

        // 1. Stop a rival Diplomatic match point first so a rival never closes
        //    at 20 DVP ahead of us.
        let rival_threat = rivals
            .iter()
            .copied()
            .filter(|id| g.players[*id].dvp + possible >= DIPLOMATIC_VICTORY_POINTS)
            .max_by_key(|id| (g.players[*id].dvp, std::cmp::Reverse(*id)));
        if let Some(threat) = rival_threat {
            let veto_choice = format!("B:{threat}");
            if has_choice(&veto_choice) {
                let obs_a = observed_outcome_votes(world, "A");
                let obs_b = observed_outcome_votes(world, "B");
                // Estimate rival's own closing push if they haven't voted yet.
                let threat_unvoted = !world.ballots.contains_key(&threat);
                let needed_b = if threat_unvoted {
                    // Other unvoted rivals help veto; commit enough to carry B
                    // over a typical rival closing ballot without bankrupting
                    // if multiple allies join.
                    let allies = unvoted_rivals.saturating_sub(1);
                    let target_total = obs_a.saturating_add(6);
                    target_total
                        .saturating_sub(obs_b.saturating_add(allies))
                        .max(1)
                } else {
                    obs_a.saturating_add(1).saturating_sub(obs_b).max(1)
                };
                let votes = needed_b.min(affordable).max(1);
                return Some((veto_choice, votes));
            }
        }

        let obs_b_total = observed_outcome_votes(world, "B");
        let obs_a_total = observed_outcome_votes(world, "A");

        // 2. When we are the Diplomatic leader, rivals gang up on `B:pid`.
        if leader == Some(pid) {
            if let Some((votes, _)) = bid {
                return Some((own_a, votes));
            }
            let rival_veto_active = ours + possible >= DIPLOMATIC_VICTORY_POINTS;
            let expected_b =
                obs_b_total
                    .saturating_add(unvoted_rivals)
                    .saturating_add(if rival_veto_active {
                        MATCH_POINT_RIVAL_VETO_BUFFER
                    } else {
                        0
                    });
            let needed_a = expected_b
                .saturating_add(1)
                .saturating_sub(obs_a_total)
                .max(1);
            // If winning `A:pid` finishes the game (ours + 3 >= 20) and we can
            // overpower the expected opposition, go all-in on `A:pid`.
            if has_choice(&own_a) && ours + 3 >= DIPLOMATIC_VICTORY_POINTS && affordable >= needed_a
            {
                return Some((own_a, affordable));
            }
            // Pre-match-point: take `+3 DVP` (`+2` award + `+1` prediction)
            // when we can cleanly outvote `B:pid` without draining everything.
            if has_choice(&own_a)
                && !rival_veto_active
                && affordable >= needed_a
                && needed_a <= MAX_PRE_MATCH_WORLD_LEADER_VOTES
            {
                return Some((own_a, needed_a));
            }
            // Self-vote gambit: when rivals will pass `B:pid` anyway, cast 1
            // free vote on `B:pid` (net -1 DVP instead of -2 DVP, 0 Favor spent,
            // saving 100% of Favor to sweep the other resolutions for +2 DVP).
            if has_choice(&own_b) {
                return Some((own_b, 1));
            }
        }

        // 3. A rival leads in DVP (below match point): take `+3 DVP` on `A:pid`
        //    if we can cleanly beat their `B:leader` bloc, else ride `B:leader`
        //    for `+1 DVP` at 0 Favor cost while knocking `-2 DVP` off the leader.
        if let Some(rival_leader) = leader.filter(|id| *id != pid) {
            let leader_b = format!("B:{rival_leader}");
            let expected_b = obs_b_total.saturating_add(unvoted_rivals);
            let needed_a = expected_b
                .saturating_add(1)
                .saturating_sub(obs_a_total)
                .max(1);
            let leave_for_others = session.resolutions.len().saturating_sub(1) as f64 * 12.0;
            let push_cost = favor_cost_of_votes(g, needed_a);
            if has_choice(&own_a)
                && g.players[rival_leader].dvp < 14
                && affordable >= needed_a
                && needed_a <= MAX_PRE_MATCH_WORLD_LEADER_VOTES
                && g.players[pid].diplomatic_favor >= push_cost + leave_for_others
            {
                return Some((own_a, needed_a));
            }
            if has_choice(&leader_b) {
                return Some((leader_b, 1));
            }
        }

        // Fallback: vote `A:pid` with a modest share of Favor.
        if has_choice(&own_a) {
            let votes = votes_for_favor_budget(g, g.players[pid].diplomatic_favor * 0.5)
                .min(affordable)
                .max(1);
            return Some((own_a, votes));
        }
        None
    }

    /// The votes with which the Diplomatic leader carries `A:{pid}` and whether
    /// that can finish its race, or `None` where it cannot carry it: enough to beat what is cast against it and one vote of
    /// every rival still to vote. Where the session can finish the race it
    /// spends all it has, less what the other resolutions need while the finish
    /// needs them too; before that, half of it at most. A losing bid is refunded.
    fn leader_outbids(
        &self,
        g: &Game,
        pid: usize,
        session: &CongressSession,
        world: &CongressResolution,
    ) -> Option<(u32, bool)> {
        if self.plays_as_a_live_seat(g, pid) {
            return None;
        }
        let rivals = living_major_rivals(g, pid);
        let to_vote = rivals
            .iter()
            .filter(|id| !world.ballots.contains_key(id))
            .count() as u32;
        // Votes on a competition or an Emergency predict nothing.
        let others = session
            .resolutions
            .iter()
            .filter(|r| {
                r.id != world.id
                    && Game::competition_voted_on(&r.id).is_none()
                    && g.emergency_proposal_for_resolution(&r.id).is_none()
            })
            .count() as i64;
        let with_the_leadership = g.players[pid].dvp + WORLD_LEADER_WORTH;
        let finishes = with_the_leadership + others >= DIPLOMATIC_VICTORY_POINTS;
        let kept = if with_the_leadership >= DIPLOMATIC_VICTORY_POINTS {
            0.0
        } else {
            others as f64 * favor_cost_of_votes(g, rivals.len() as u32 + 1)
        };
        let spare = (g.players[pid].diplomatic_favor - kept).max(0.0);
        let most = votes_for_favor_budget(g, if finishes { spare } else { spare / 2.0 });
        let needed = (observed_outcome_votes(world, "B") + to_vote + 1)
            .saturating_sub(observed_outcome_votes(world, "A"))
            .max(1);
        if most < needed {
            return None;
        }
        let votes = if finishes {
            most
        } else {
            most.min(needed + 2 * to_vote)
        };
        Some((votes, finishes))
    }

    /// Execute the budgeted Congress voting pass for a Diplomatic seat.
    pub(super) fn diplomat_budget_congress_votes(
        &self,
        g: &mut Game,
        pid: usize,
        strategy: GrandStrategy,
        session: &CongressSession,
    ) {
        let rivals = living_major_rivals(g, pid);
        let win_cap = (rivals.len() as u32 + 1).max(MIN_RESOLUTION_VOTE_CAP);

        // 1. Cast `world_leader` first so other resolutions never starve it.
        if let Some(world) = session
            .resolutions
            .iter()
            .find(|r| r.id == "world_leader" && !r.ballots.contains_key(&pid))
        {
            if let Some((choice, votes)) = self.diplomat_world_leader_ballot(g, pid, session, world)
            {
                think!(self.journal(), Diplomacy, Decision,
                       "Budgeting {} vote{} for {} on world_leader",
                       votes, if votes == 1 { "" } else { "s" }, plain(&choice);
                       "diplomat-budgets-the-congress: evaluated world_leader first ({} DVP, {:.0} Favor)",
                       g.players[pid].dvp, g.players[pid].diplomatic_favor);
                let _ = g.apply(
                    pid,
                    &Action::CongressVote {
                        resolution: Name::new(&world.id),
                        choice,
                        votes,
                    },
                );
            }
        }

        // 2. Collect remaining unvoted resolutions and split Favor evenly.
        let remaining: Vec<&CongressResolution> = session
            .resolutions
            .iter()
            .filter(|r| r.id != "world_leader" && !r.ballots.contains_key(&pid))
            .collect();
        let is_free_non_prediction = |g: &Game, r: &CongressResolution| {
            Game::competition_voted_on(&r.id).is_some()
                || g.emergency_proposal_for_resolution(&r.id).is_some()
        };
        let predictable_total = remaining
            .iter()
            .filter(|r| !is_free_non_prediction(g, r))
            .count();
        let world_leader_max_delta: i64 = session
            .resolutions
            .iter()
            .find(|r| r.id == "world_leader")
            .and_then(|world| world.ballots.get(&pid))
            .map_or(0, |(choice, _)| {
                let (outcome, target) = Game::congress_choice_parts(choice);
                let own_id = pid.to_string();
                match (outcome, target == own_id.as_str()) {
                    ("A", true) => WORLD_LEADER_WORTH,
                    ("B", true) => -1,
                    _ => 1,
                }
            });
        let closing_session = self.congress_closes_when_favor_carries_it
            && predictable_total > 0
            && g.players[pid].dvp + world_leader_max_delta + predictable_total as i64
                >= DIPLOMATIC_VICTORY_POINTS;
        let mut left = remaining.len();
        let mut predictable_left = predictable_total;
        for resolution in remaining {
            let non_prediction = is_free_non_prediction(g, resolution);
            let Some(choice) = self.congress_choice(g, pid, resolution, strategy) else {
                left = left.saturating_sub(1);
                if !non_prediction {
                    predictable_left = predictable_left.saturating_sub(1);
                }
                continue;
            };
            let choice = self
                .vote_that_won_before(g, pid, resolution)
                .unwrap_or(choice);
            let wr_v2_native = resolution.id == "world_religion"
                && self.world_religion_v2_native_override(g, pid, strategy);
            let affordable = g.congress_affordable_votes(pid);
            let divisor = if self.congress_closes_when_favor_carries_it {
                predictable_left.max(1) as f64
            } else {
                left.max(1) as f64
            };
            let votes = if wr_v2_native {
                self.world_religion_v2_vote_count(g, pid, strategy, &choice)
                    .unwrap_or_else(|| {
                        let budget = g.players[pid].diplomatic_favor / divisor;
                        let cap = if closing_session { affordable } else { win_cap };
                        votes_for_favor_budget(g, budget)
                            .min(cap)
                            .min(affordable)
                            .max(1)
                    })
            } else if non_prediction {
                // Competitions and emergency proposals award no DVP prediction; cast 1 free vote.
                1
            } else {
                let budget = g.players[pid].diplomatic_favor / divisor;
                // If already-observed votes strongly favor our choice, save
                // Favor by casting only the votes needed to stay comfortably
                // ahead — except on a closing session, where every spare Favor
                // secures the 20-DVP finish immediately.
                let already = observed_votes_for(resolution, &choice);
                let cap = if closing_session {
                    affordable
                } else if already >= win_cap {
                    1
                } else {
                    win_cap
                };
                votes_for_favor_budget(g, budget)
                    .min(cap)
                    .min(affordable)
                    .max(1)
            };
            think!(self.journal(), Diplomacy, Decision,
                   "Voting {} on {} ({} vote{})", plain(&choice), plain(&resolution.id),
                   votes, if votes == 1 { "" } else { "s" };
                   "diplomat-budgets-the-congress: split {:.0} Favor across {} remaining resolution(s)",
                   g.players[pid].diplomatic_favor,
                   if self.congress_closes_when_favor_carries_it { predictable_left } else { left });
            let _ = g.apply(
                pid,
                &Action::CongressVote {
                    resolution: Name::new(&resolution.id),
                    choice,
                    votes,
                },
            );
            left = left.saturating_sub(1);
            if !non_prediction {
                predictable_left = predictable_left.saturating_sub(1);
            }
        }
    }
}

#[cfg(test)]
mod tests;
