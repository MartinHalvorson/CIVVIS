//! `world-leader-outvotes-the-self-votes`: below the field's veto line, a
//! Diplomatic seat that can afford it takes World Leader with one vote more
//! than the largest single ballot the field casts for itself.
//!
//! **Why (calibrated Deity proxy, Diplomatic lane, 2026-12-16).** Today's
//! live Diplomatic genome, read from the `genome_treatments` of live T11
//! `civvis-t11-20261216T122450Z`, was played over 240 games with and without
//! `statue-civic-skips-the-tier-two-wait`. World Leader paid winning seats
//! 2.74 points a game and losing seats 0.68. Congress predictions were
//! close: 14.6 in wins, 13.8 in losses.
//!
//! The live Deity field votes `A` for itself on World Leader, a median five
//! votes each. It turns `B` on a leader only from sixteen points:
//! 230 `A:self` ballots, 48 `B:us` and 2 `B` on anyone else over 56 sessions
//! (`diplomacy/host_world_leader.rs`, which seats the calibrated chairs).
//! Below that line, six votes on `A:pid` beat every `A:self` target. They
//! pay `+3`: the award and an exact prediction.
//!
//! `diplomat-budgets-the-congress` (live) prices the opposition to `A:pid`
//! as a `B` bloc of one vote per rival that has not voted yet. It counts
//! `A` ballots for other targets as support. When a rival leads, it also
//! holds back twelve Favor for each other resolution. Below the veto line
//! it then rides `B:leader` or `B:pid` with one vote. That outcome loses,
//! so the vote earns nothing. Three losses were traced:
//! - `…99024` (Zulu) held 82 Favor at t151 on 10 points. Six votes cost 60,
//!   and the reserve asked for 84. It voted `B:3` and lost at t184 on 19.
//! - `…99015` (China) held 60 Favor at t153 on 10 points and voted `B:3`.
//!   It lost at t184 on 19.
//! - `…99000` (China) voted `B:5` and `B:3` at t111 and t131 on 22 and 30
//!   Favor, three and four votes' worth, and earned nothing from either. It
//!   lost at t194 on 19. Those sessions could not buy six votes, and the gene
//!   leaves them alone.
//!
//! **What the gene does.** It applies where `diplomat-budgets-the-congress`
//! acts, on a seat below [`FIELD_VETO_DVP`] points, after the rival match
//! point veto, which keeps its place. It counts the largest `A` tally on any
//! other target among the ballots cast, and [`FIELD_SELF_VOTES`] for a rival
//! still to vote. With `A:pid` on the ballot, the seat casts one vote more
//! than that, less any `A:pid` votes already cast, when it can afford them.
//! It does not hold Favor back for the other resolutions; they split what
//! is left as before. When the seat cannot afford the push, the module's
//! own rules decide as before. Fog-honest: it reads only our DVP, our Favor,
//! the ballots already cast and which rivals are still to vote. With the
//! gene off, nothing changes.

use super::*;
use crate::game::CongressResolution;

/// Our points from which the live field votes `B` on the leader instead of
/// `A` on itself (`diplomacy/host_world_leader.rs`,
/// `HOST_WORLD_LEADER_VETO_DVP`).
pub(super) const FIELD_VETO_DVP: i64 = 16;
/// The live field's median `A:self` ballot on World Leader
/// (`diplomacy/host_world_leader.rs`, `HOST_WORLD_LEADER_SELF_VOTES`).
pub(super) const FIELD_SELF_VOTES: u32 = 5;

impl AdvancedAi {
    /// `(A:pid, votes)` that outvotes the field's largest self-vote, or
    /// `None` with the gene off, at or above [`FIELD_VETO_DVP`], without
    /// `A:pid` on the ballot, or when the seat cannot afford it.
    pub(super) fn world_leader_self_vote_push(
        &self,
        g: &Game,
        pid: usize,
        world: &CongressResolution,
        rivals: &[usize],
    ) -> Option<(String, u32)> {
        if !self.world_leader_outvotes_the_self_votes || g.players[pid].dvp >= FIELD_VETO_DVP {
            return None;
        }
        let own_a = format!("A:{pid}");
        if !world.choices.iter().any(|choice| *choice == own_a) {
            return None;
        }
        let ours = pid.to_string();
        let mut a_targets: BTreeMap<&str, u32> = BTreeMap::new();
        for (voter, (choice, votes)) in &world.ballots {
            if *voter == pid {
                continue;
            }
            let (outcome, target) = Game::congress_choice_parts(choice);
            if outcome == "A" {
                *a_targets.entry(target).or_insert(0) += *votes;
            }
        }
        let for_us = a_targets.get(ours.as_str()).copied().unwrap_or(0);
        let observed = a_targets
            .iter()
            .filter(|(target, _)| **target != ours)
            .map(|(_, votes)| *votes)
            .max()
            .unwrap_or(0);
        let unvoted = rivals.iter().any(|id| !world.ballots.contains_key(id));
        let largest = observed.max(if unvoted { FIELD_SELF_VOTES } else { 0 });
        let needed = (largest + 1).saturating_sub(for_us).max(1);
        (g.congress_affordable_votes(pid) >= needed).then_some((own_a, needed))
    }
}
