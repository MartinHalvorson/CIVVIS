//! `army-edge-raids-the-neighbour` (opt-in): a seat whose army is at least
//! [`RAID_EDGE`] times a neighbour's steady power opens the bounded raid
//! (`advanced/opportunistic_war.rs`) on it for what lies unguarded: its
//! Builders and Settlers, and the districts and improvements within two
//! turns of our soldiers. The raid captures and pillages, then asks for peace.
//!
//! ## Why
//!
//! Operator, 2026-12-08: "our civvis strategies should be more aggressive. we
//! should work to actively scout out and disrupt our neighbors to slow their
//! progress."
//!
//! The live seat holds an army edge for long stretches and never spends it.
//! Over the 90 six-player T11/T12 games of 2026-12-05..09 on disk:
//!
//! - **The edge is common.** On 5,440 rival-turns (78 of the 90 games) we
//!   were at peace with a met major whose cities stand within 12 tiles of
//!   ours while holding 1.5 times its military or more; 1,057 of those at
//!   Deity, in 34 of 43 games. 23 games held that edge over a neighbour that
//!   was not a declared friend for ten turns or more in a row (median 23).
//! - **We open no war.** The seat sent 10 declarations of its own, in 8 of
//!   the 90 games. The 78 wars with a major began at a median of 0.5 times
//!   the rival's military: they were declared on us.
//! - **Prizes walk past.** 204 unescorted Settlers and Builders of a major
//!   at peace with us (27 Settlers, 177 Builders) stood within two tiles of
//!   one of our soldiers before turn 100, in 70 of the 90 games; 61 of them
//!   while our military was at least the owner's. In the same runs the
//!   majors took 130 of our Builders and 15 of our Settlers.
//! - **We pillage nothing.** 0.5 pillages a game; 17 of the 90 games had
//!   one.
//! - **A war from the edge is safe.** Of the 78 wars, those that began with
//!   our military under 0.4 times the rival's lost a city within 30 turns in
//!   24 of 32; at 0.4-1.0 in 15 of 31; at 1.0-1.5 in 2 of 7; at 1.5 or more
//!   in 0 of 8.
//!
//! The raid that would take these prizes (`opportunistic-war-2`, live) is
//! shut by three gates that none of the measurements above pass through:
//!
//! - `raid_opportunity` returns at once on a Science seat, and 74 of the 90
//!   games were Science seats;
//! - its opening asks `declaration-needs-a-capture` for a city the army can
//!   take inside ten turns. A raid takes its prizes by movement and names no
//!   city, so the gate reads the neighbour's walled core and holds;
//! - a raid on a neighbour ahead of us on score needs a Settler, and at
//!   Emperor and above every neighbour is ahead on score.
//!
//! ## What the gene does
//!
//! In a game with Diplomatic Victory off (see below), for a target the raid
//! may already legally name (met, at peace, neither a friend nor an ally, one
//! war at a time, after `RAID_MIN_TURN`, two cities of ours), while our
//! military is at least [`RAID_EDGE`] times the target's steady power
//! (`steady_rival_power`, the highest reading of the last turns, so a dip in
//! its army is not read as an edge):
//!
//! - a Science seat may raid it;
//! - the opening does not ask for a capture forecast;
//! - the score lead does not veto the raid: the neighbour ahead of us is the
//!   one to slow;
//! - the prizes in reach need to be worth [`RAID_EDGE_MIN_VALUE`] instead of
//!   `RAID_WAR_MIN_VALUE`: a Builder with three charges and a tile, two
//!   districts, or four improvements from the Classical era on.
//!
//! Everything else is the raid's own: the surprise war (or a casus belli
//! already legal), the pursuit and pillage steps, the peace offer once
//! nothing survivable is left or after `RAID_MAX_TURNS`, and the cooldown
//! before the next. Without the edge the raid reads exactly as before.
//!
//! ## Only with Diplomatic Victory off
//!
//! The raid opens as a surprise war, and a surprise war's grievances cost
//! Diplomatic Favor every turn they last (`favor_spares_surprise` in
//! `advanced/one_war.rs` records the live reading: Favor went from +4 to +6
//! a turn to -3 to -5 after one). Where Diplomatic Victory is on, Favor buys
//! the Congress votes our wins come from: 32 of the 43 Lv 8 wins in the
//! week to 2026-12-09 were Diplomatic (`tools/live_status.py`). So with
//! Diplomatic Victory on, the gene reads no edge and the raid is unchanged.
//! With it off (the six-player games the live ladder deals without
//! Diplomatic Victory, where a rival's Science victory ends most games),
//! Favor wins nothing and the edge raid runs.
//!
//! ## Live verdict (snapshot of 2026-12-12): armed for the Domination lane only
//!
//! `deploy/live-force-on.txt` armed the gene for every lane from 2026-12-11.
//! The 16 raids it opened on one live host in the next day (T11/T12 runs
//! `20261211T183834Z` to `20261212T035320Z`, each a "Declaring war on ... by
//! surprise" line naming this gene) read:
//!
//! - **Six-player Science seats, 14 raids in 9 games.** The declarations
//!   named 118 pillage tiles and 1 Builder. The raiders pillaged 2 tiles
//!   ("pillages the tile under it" lines in the 25 turns after) and captured
//!   nothing. They lost 88 military units in the 15 turns after the
//!   declarations against 18 in the 15 before (`unit_lost` events less the
//!   `UPGRADE` orders). Peace came inside 14 turns for 8 raids; 4 wars ran
//!   44, 61, 74 and 95 turns because the neighbour refused it, and in the
//!   last (`20261212T035320Z`, Immortal) its army grew from 564 to 2,222
//!   power while ours was routed. Of the 9 games one was won (Prince), seven
//!   were lost to a rival's victory and one was cut at turn 99 with one city
//!   left. The simulator's screen reads the same sign (three win columns
//!   under zero).
//! - **Duels on the Domination lane, 2 raids in 2 games.** Both went on to a
//!   Conquest victory: there the war the raid opens is the lane's own.
//!
//! So the pursuit does not take what the declaration prices: the strikers
//! march on one prize together and stop short of it under the city's fire.
//! Until it does, the tag is armed only in `deploy/lane-force-on/domination.txt`.
//!
//! Journal: "army-edge-raids-the-neighbour:". Off, nothing reads it.

use super::AdvancedAi;
use crate::game::{Action, ActionFamilies, Game};

/// Our military, as a multiple of the neighbour's steady power, at which the
/// raid needs no capture. Live wars that began at 1.5 times or more lost no
/// city of ours within 30 turns (0 of 8); at 1.0-1.5, 2 of 7.
pub(crate) const RAID_EDGE: f64 = 1.5;

/// The prize total an edge raid must clear (`RAID_WAR_MIN_VALUE` is 120): a
/// three-charge Builder (42) and one tile, two districts from the Classical
/// era (2 x 2 x 15), or four improvements.
pub(crate) const RAID_EDGE_MIN_VALUE: f64 = 60.0;

impl AdvancedAi {
    /// Whether this seat holds the raid edge over `target`: the gene is on,
    /// Diplomatic Victory is off in this game, and our military is at least
    /// [`RAID_EDGE`] times the target's steady power. `false` with the gene
    /// off.
    pub(crate) fn raid_edge_over(&self, g: &Game, pid: usize, target: usize) -> bool {
        self.army_edge_raids_the_neighbour
            && !g.victory_conditions.diplomatic
            && g.military_power(pid) >= RAID_EDGE * self.steady_rival_power(g, target).max(1.0)
            // `edge-raid-spares-a-richer-neighbour`: not a neighbour over 4/3
            // of our score. `false` with the gene off. See
            // `advanced/edge_raid_spares_a_richer_neighbour.rs`.
            && !self.edge_raid_spares_the_richer(g, pid, target)
            // `edge-raid-spares-a-richer-neighbour-2`: not a neighbour that
            // makes more Production a turn than we do. `false` with the gene
            // off. See `advanced/edge_raid_spares_a_richer_neighbour_2.rs`.
            && !self.edge_raid_spares_the_richer_producer(g, pid, target)
    }

    /// The edge raid's declaration: a casus belli already legal, else the
    /// surprise war. It is `raid_opening` without the capture forecast, which
    /// prices a siege this war does not lay.
    pub(super) fn edge_raid_opening(&self, g: &Game, pid: usize, target: usize) -> Option<Action> {
        if !self.raid_edge_over(g, pid, target) {
            return None;
        }
        if let Some(action) = self.preferred_war_opening_ungated(g, pid, target) {
            if matches!(action, Action::DeclareWarWithCasusBelli { .. }) {
                return Some(action);
            }
        }
        g.legal_actions_within(pid, ActionFamilies::DIPLOMACY)
            .into_iter()
            .find(|action| matches!(action, Action::DeclareWar { player } if *player == target))
    }
}

#[cfg(test)]
mod tests;
