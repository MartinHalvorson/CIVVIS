//! `diplomatic-league-doubles-the-envoys`: times the `Diplomatic League`
//! policy card (`first_envoy_bonus: +1`, doubling the first Envoy sent to each
//! 0-Envoy City-State) across every planning lane.
//!
//! **Why (Civ VI tournament mechanic + engine ordering audit).**
//! - In Civ VI Gathering Storm and in the engine (`city_states.rs:envoy_arrives`),
//!   slotting `Diplomatic League` turns every first raw Envoy placement at a
//!   0-Envoy City-State into **two Envoys** (+100% free Envoys, unlocking faster
//!   1/3-Envoy tier yields, Suzerainties, +1 Favor/turn per Suzerain, and Kilwa
//!   Kisiwani multipliers).
//! - Previously, `empire_turn.rs::govern` ran `advanced_envoys` *before*
//!   `strategic_government` (so Envoys were always spent before any free policy
//!   swap), `policies/deck.rs` never requested `diplomatic_league` ahead of
//!   routine diplomatic cards (`charismatic_leader`, `gunboat_diplomacy`, `raj`,
//!   `merchant_confederation`), and Envoys were spent even when a free policy
//!   swap was only 1–3 turns away.
//!
//! **What the gene does (100% general, strictly one policy swap per turn).**
//! 1. On a free policy-change turn (`!g.policy_deck_closed(pid)`) when we have
//!    unspent Envoys (`envoys_free >= 1`), `diplomatic_league` available, a
//!    Diplomatic policy slot, and at least one met peaceful 0-Envoy City-State:
//!    runs `strategic_government` *before* `advanced_envoys` (skipping the
//!    second `strategic_government` call that turn so only one legal policy
//!    swap occurs), seating `diplomatic_league` in the Diplomatic slot over
//!    routine diplomatic cards (never displacing a loyalty `praetorium` or a
//!    bankruptcy drain card).
//! 2. While `diplomatic_league` is slotted, `advanced_envoys` adds a mild
//!    tie-breaker bonus for 0-Envoy City-States so the doubled first Envoy is
//!    cashed in before the card swaps back out on the next free policy turn.
//! 3. When the deck is closed at peace and our active civic finishes within 3
//!    turns (unlocking a free policy swap with `diplomatic_league` available or
//!    finishing `political_philosophy`), holds non-urgent Envoys for those 1–3
//!    turns so they double on the free swap.
//! 4. On any subsequent free swap once no unspent Envoys or 0-Envoy City-States
//!    remain, `diplomatic_league` drops off the wanted list so routine
//!    diplomatic cards immediately reclaim the slot.
//!
//! Exact no-op when off, on `AdvancedAi::legacy()`, and on frozen rival chairs.

use super::*;

/// Maximum turns remaining on our active civic for which we briefly bank
/// non-urgent Envoys before a free policy swap slots `Diplomatic League`.
const DIPLOMATIC_LEAGUE_WAIT_TURNS: f64 = 3.0;

/// Mild scoring preference in `advanced_envoys` for 0-Envoy City-States while
/// `Diplomatic League` is slotted, capturing the free doubled Envoy without
/// overriding high-value immediate Suzerain steals.
const DIPLOMATIC_LEAGUE_FIRST_ENVOY_BONUS: i64 = 30;

impl AdvancedAi {
    /// Raw Envoy tokens placed by `pid` at `minor` (excluding Amani's bonus,
    /// matching `Game::raw_envoys_at` for `Diplomatic League`'s trigger).
    pub(super) fn raw_envoys_at(g: &Game, pid: usize, minor: usize) -> i64 {
        g.players[pid]
            .envoys
            .iter()
            .find(|(m, _)| *m == minor)
            .map(|(_, n)| *n)
            .unwrap_or(0)
    }

    /// Met, alive, peaceful City-States where we currently hold zero raw
    /// Envoys (each eligible for `Diplomatic League`'s +1 bonus Envoy).
    pub(super) fn diplomatic_league_zero_envoy_targets(g: &Game, pid: usize) -> usize {
        g.players
            .iter()
            .filter(|minor| {
                g.can_send_envoy(pid, minor.id) && Self::raw_envoys_at(g, pid, minor.id) == 0
            })
            .count()
    }

    /// Whether the seat wants `Diplomatic League` in a Diplomatic slot on this
    /// turn: unspent Envoys in hand, card available or slotted, a Diplomatic
    /// policy slot open in the current government, and at least one met
    /// peaceful 0-Envoy City-State.
    pub(super) fn diplomatic_league_wanted(&self, g: &Game, pid: usize) -> bool {
        if !self.diplomatic_league_doubles_the_envoys
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
        {
            return false;
        }
        let Some(player) = g.players.get(pid) else {
            return false;
        };
        if !player.is_major() || player.envoys_free < 1 || g.gov_slots(pid).diplomatic <= 0 {
            return false;
        }
        let card = crate::name!("diplomatic_league");
        (player.policies.contains(&card) || g.policy_available(pid, card))
            && Self::diplomatic_league_zero_envoy_targets(g, pid) >= 1
    }

    /// Whether `govern` should run `strategic_government` before
    /// `advanced_envoys` on this free policy-swap turn so `Diplomatic League`
    /// is already seated when Envoys are placed.
    pub(super) fn diplomatic_league_swaps_before_envoys(&self, g: &Game, pid: usize) -> bool {
        self.diplomatic_league_wanted(g, pid)
            && !g.players[pid]
                .policies
                .contains(&crate::name!("diplomatic_league"))
            && !g.policy_deck_closed(pid)
    }

    /// Whether `advanced_envoys` should briefly hold non-urgent Envoys because
    /// the policy deck is closed today at peace and our active civic finishes
    /// within [`DIPLOMATIC_LEAGUE_WAIT_TURNS`] turns to unlock a free swap for
    /// `Diplomatic League`.
    pub(super) fn diplomatic_league_waits_for_swap(&self, g: &Game, pid: usize) -> bool {
        if !self.diplomatic_league_doubles_the_envoys
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
        {
            return false;
        }
        let Some(player) = g.players.get(pid) else {
            return false;
        };
        if !player.is_major()
            || player.envoys_free < 1
            || player.policies.contains(&crate::name!("diplomatic_league"))
            || !g.policy_deck_closed(pid)
            || g.at_war_with_a_major(pid)
            || Self::diplomatic_league_zero_envoy_targets(g, pid) == 0
        {
            return false;
        }
        let Some(civic) = player.civic.as_deref() else {
            return false;
        };
        if !g.rules.civics.contains_key(civic) {
            return false;
        }
        let unlocked_at_swap = (g.policy_available(pid, crate::name!("diplomatic_league"))
            && g.gov_slots(pid).diplomatic > 0)
            || civic == "political_philosophy";
        if !unlocked_at_swap {
            return false;
        }
        let rate = Self::research_rate(g, pid, false);
        let left = g.culture_left(pid, Name::new(civic));
        rate.is_finite()
            && rate > 0.0
            && left.is_finite()
            && left > 0.0
            && (left / rate).ceil() <= DIPLOMATIC_LEAGUE_WAIT_TURNS
    }

    /// Mild bonus in `advanced_envoys` when `Diplomatic League` is active and
    /// `minor` still yields a doubled first Envoy.
    pub(super) fn diplomatic_league_first_envoy_bonus(
        &self,
        g: &Game,
        pid: usize,
        minor: usize,
    ) -> i64 {
        if self.diplomatic_league_doubles_the_envoys
            && self.plays_planning_rules()
            && g.players[pid]
                .policies
                .contains(&crate::name!("diplomatic_league"))
            && Self::raw_envoys_at(g, pid, minor) == 0
        {
            DIPLOMATIC_LEAGUE_FIRST_ENVOY_BONUS
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests;
