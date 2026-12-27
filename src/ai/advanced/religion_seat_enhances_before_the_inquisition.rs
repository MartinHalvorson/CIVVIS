//! `religion-seat-enhances-before-the-inquisition`: a Religion seat's Apostle
//! evangelizes the religion's missing beliefs before it launches the
//! defensive Inquisition, unless a rival faith already holds a city of ours.
//!
//! **Why (live, 6-player Small, Religious target, Emperor and above,
//! 2026-12-11..13, 13 games: 5 won, 8 lost to a rival's Science victory).**
//! The religion is enhanced by an Apostle's Evangelize Belief: Holy Order
//! (Missionaries and Apostles 30% cheaper) and then the Mosque (one more
//! spread charge), the two beliefs the seat takes every time. The wins
//! enhanced 7 to 12 turns after their first Apostle (t77-82); six of the
//! seven losses that enhanced at all took 17 to 36 turns (t80-111), and one
//! never did:
//!
//! | game | first Apostle | enhanced | |
//! |---|---|---|---|
//! | `civvis-t11-20261211T181948Z` (Immortal) | t75 | t111 | lost |
//! | `civvis-t11-20261212T060135Z` (Immortal) | t69 | t101 | lost |
//! | `civvis-t11-20261212T034614Z` (Immortal) | t78 | t103 | lost |
//! | `civvis-t12-20261213T035308Z` (Deity) | t70 | t99 | lost |
//! | `civvis-t11-20261212T031311Z` (Emperor) | t69 | t77 | won |
//! | `civvis-t11-20261212T150935Z` (Emperor) | t66 | t77 | won |
//!
//! At t80, Holy Order was in four of the five wins' religions and one of the
//! eight losses'.
//!
//! The first Apostle is the defensive one (`religion-seat-defends-its-faith`,
//! "Buying the first defensive apostle | prepare an Inquisition before rival
//! conversion removes our source"), and `advanced_religious_step` sends an
//! Apostle to launch the Inquisition before it evangelizes. The Faith then
//! goes to the first Inquisitor, and the enhancement waits for the next
//! Apostle: soon in the wins, which made 27 to 80 Faith a turn at t70, and 17
//! to 36 turns later in the losses, which made 4 to 37. When the first
//! Apostle came, every city of ours already followed our faith in 12 of the
//! 13 games: there was no heresy for the Inquisition to answer.
//!
//! **What the gene does.** For a seat on the Religion lane whose religion can
//! still take a belief: an Apostle that may evangelize (unspent, under
//! `apostle-evangelizes-unspent`) and that the host offers a belief now
//! evangelizes instead of launching the Inquisition or walking to the Holy
//! City to launch it, while no city of ours follows a rival faith. The
//! Inquisition follows once the religion holds its four beliefs, from an
//! Apostle Holy Order made cheaper. A rival faith in a city of ours, an
//! Apostle the host offers no belief, or a lane other than Religion keeps the
//! old order. Off, nothing changes. Grep the journal for
//! `religion-seat-enhances-before-the-inquisition:`.

use super::*;

/// Beliefs a fully enhanced religion holds: its founder and follower beliefs
/// and the enhancer and worship beliefs Evangelize Belief adds (the cap
/// `Game::do_evangelize_belief` enforces).
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn FULL_RELIGION_BELIEFS() -> usize { crate::ai::knobs::z(749, 4) }

impl AdvancedAi {
    /// Whether the Apostle `uid` evangelizes before any Inquisition: the gene
    /// is on, the seat is on the Religion lane, the religion can still take a
    /// belief, the Apostle may evangelize and `legal` (its offered actions)
    /// holds a belief for it, and no city of ours follows a rival faith.
    pub(super) fn enhancement_comes_first(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        legal: &[Action],
    ) -> bool {
        if !self.religion_seat_enhances_before_the_inquisition
            || self.active_victory_target(g) != Some(VictoryTarget::Religion)
            || g.religion_belief_count(pid) >= FULL_RELIGION_BELIEFS()
            || !self.apostle_may_evangelize(g, uid)
            || !legal.iter().any(
                |action| matches!(action, Action::EvangelizeBelief { unit, .. } if *unit == uid),
            )
        {
            return false;
        }
        let Some(faith) = g.players[pid].religion.as_deref() else {
            return false;
        };
        !g.player_city_ids(pid).iter().any(|cid| {
            g.city_religion(&g.cities[cid])
                .is_some_and(|religion| religion != faith)
        })
    }
}

#[cfg(test)]
mod tests;
