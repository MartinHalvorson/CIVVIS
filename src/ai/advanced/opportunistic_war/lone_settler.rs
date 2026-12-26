//! `raid-takes-the-lone-settler` (opt-in, off): the raid's surprise war for
//! one unguarded Settler that a soldier of ours takes on the turn of the
//! declaration, whatever the army ratio and whatever lane the seat plays.
//!
//! ## Why
//!
//! The raid already prices an unescorted Settler and opens a bounded war for
//! it, but only on a neighbour no stronger than [`super::RAID_POWER_RATIO`]
//! times our army, and a seat on a peaceful lane raids only with
//! `army-edge-raids-the-neighbour`'s edge. A Deity rival stands at three to
//! eight times our army and our seat plays Science, Religion, Culture or
//! Diplomacy, so the raid is unarmed there: it opened in none of 611 live
//! Deity games (`docs/OFFENSIVE_CAMPAIGN.md`) and in none of 200 simulated
//! ones (2026-12-26).
//!
//! What the Settler is worth was priced before this was written (draft
//! #10664, a pilot of 100 whole Deity games against `rhai-5-live` rivals on
//! one computer). A Settler handed to our seat on turn 20 won 56 games
//! against the baseline's 47 on the same maps (+9 points, standard error 6),
//! with 0.47 more cities at turn 60. Keeping the nearest rival from founding
//! anything on turns 15 to 60 did not: our seat held the same number of
//! cities and won no more. The Settler pays when it becomes OUR city.
//!
//! ## What it does
//!
//! When the stock raid finds nothing, the diplomacy pass asks
//! [`AdvancedAi::lone_settler_raid`]. It answers with a rival and its
//! Settler when all of this holds:
//!
//! - the stock raid's test of a Settler ([`AdvancedAi::raid_prizes_against`])
//!   less one line: in our sight, no foreign soldier on its tile or beside
//!   it, not in a city, a site of ours to found, a city of ours within
//!   [`super::RAID_SETTLER_HOME_RADIUS`] tiles. The stock test also asks
//!   that no Settler of our own is walking; this one does not, because the
//!   seat handed a second Settler on turn 20 founded with both;
//! - no soldier of that rival in our sight within [`LONE_SETTLER_CLEAR_TILES`]
//!   tiles of the Settler: the escort that is two steps behind retakes it;
//! - a soldier of ours stands on a tile from which it takes the Settler this
//!   turn, read on the board as it will be after the declaration;
//! - the raid's standing rules: one war at a time, not before
//!   [`super::RAID_MIN_TURN`], not inside a stand-down, a declaration the
//!   game allows.
//!
//! The declaration, the walk onto the prize, the bounded war and the peace
//! offer are the raid's own (`opportunistic_war.rs`).
//!
//! ## How the screen answers it
//!
//! `gene_screen`'s calibrated rivals used to take their war footing only for
//! wars they opened, so a simulated raid was answered from the rival's drawn
//! lane. `PacedSeat::answer_the_seats_wars` (`src/rival_war_pace.rs`) puts a
//! chair our seat declares on on the same footing.

use super::{RaidOpportunity, RaidPrize, RAID_MIN_TURN, RAID_SETTLER_HOME_RADIUS, SETTLER_PRIZE};
use crate::ai::advanced::AdvancedAi;
use crate::game::{Action, ActionFamilies, Game};
use crate::Pos;

/// No soldier of the raided rival in our sight this close to the Settler.
pub(crate) const LONE_SETTLER_CLEAR_TILES: i32 = 3;

impl AdvancedAi {
    /// Whether any rule of the raid family is on: the raid's bookkeeping, its
    /// walk onto a prize and its peace offer serve all three.
    pub(crate) fn raid_rules_on(&self) -> bool {
        self.opportunistic_war || self.opportunistic_war_2 || self.raid_takes_the_lone_settler
    }

    /// The rival whose unguarded Settler a soldier of ours takes this turn,
    /// with that Settler as the raid's prize. See the module.
    pub(crate) fn lone_settler_raid(&self, g: &Game, pid: usize) -> Option<RaidOpportunity> {
        if !self.raid_takes_the_lone_settler
            || self.raid_war.is_some()
            || g.turn < g.standard_duration(RAID_MIN_TURN)
            || g.turn < self.peace_until
            || g.player_city_ids(pid).is_empty()
        {
            return None;
        }
        if g.players
            .iter()
            .any(|other| other.id != pid && other.is_major() && g.is_at_war(pid, other.id))
        {
            return None;
        }
        let strikers = self.raid_strikers(g, pid);
        if strikers.is_empty() {
            return None;
        }
        // A Settler is a prize when there is land of ours to put it on. One of
        // our own on the road does not unmake it: a seat handed a second
        // Settler on turn 20 founded with both (#10664).
        if !self.base.has_practical_settle_site(g, pid) {
            return None;
        }
        let visible = self.battlefront_visibility(g, pid);
        let homes: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        let mut best: Option<RaidOpportunity> = None;
        for action in g.legal_actions_within(pid, ActionFamilies::DIPLOMACY) {
            let Action::DeclareWar { player: target } = action else {
                continue;
            };
            let rival = &g.players[target];
            if !rival.alive
                || !rival.is_major()
                || !g.has_met(pid, target)
                || !self.campaign_target_legal(g, pid, target)
            {
                continue;
            }
            let mut prizes = self.lone_settlers_of(g, pid, target, &visible, &homes);
            if prizes.is_empty() {
                continue;
            }
            // Borders open with the war, and so does the Settler's tile: read
            // the walk on the board as the declaration leaves it.
            let mut at_war = g.speculative_clone();
            if at_war
                .apply(pid, &Action::DeclareWar { player: target })
                .is_err()
            {
                continue;
            }
            prizes.retain(|prize| {
                strikers.iter().any(|striker| {
                    at_war.can_move(striker.uid, prize.pos())
                        || at_war.reachable(striker.uid).contains(&prize.pos())
                })
            });
            if prizes.is_empty() {
                continue;
            }
            let value: f64 = prizes.iter().map(|prize| prize.value()).sum();
            if best.as_ref().is_none_or(|current| value > current.value) {
                best = Some(RaidOpportunity {
                    target,
                    value,
                    prizes,
                });
            }
        }
        best
    }

    /// The Settlers of `target` this rule may take: in our sight, outside a
    /// city, within [`RAID_SETTLER_HOME_RADIUS`] of a city of ours, with no
    /// other player's soldier on or beside them (the stock test) and none of
    /// `target`'s in our sight within [`LONE_SETTLER_CLEAR_TILES`].
    fn lone_settlers_of(
        &self,
        g: &Game,
        pid: usize,
        target: usize,
        visible: &crate::world::TileBits,
        homes: &[Pos],
    ) -> Vec<RaidPrize> {
        let soldier = |uid: &u32| {
            let unit = &g.units[uid];
            unit.owner != pid
                && !g.players[unit.owner].is_barbarian
                && g.rules.units[unit.kind].class == "military"
        };
        g.units
            .values()
            .filter(|unit| unit.owner == target && unit.kind.as_str() == "settler")
            .filter(|unit| {
                g.sees(visible, unit.pos)
                    && self.battlefront_unit_visible(g, pid, unit.id)
                    && g.city_at(unit.pos).is_none()
                    && homes
                        .iter()
                        .any(|home| g.wdist(*home, unit.pos) <= RAID_SETTLER_HOME_RADIUS)
            })
            .filter(|unit| {
                !g.wdisk(unit.pos, 1)
                    .into_iter()
                    .flat_map(|position| g.unit_ids_at(position))
                    .any(soldier)
            })
            .filter(|unit| {
                !g.units.values().any(|other| {
                    other.owner == target
                        && g.rules.units[other.kind].class == "military"
                        && g.wdist(other.pos, unit.pos) <= LONE_SETTLER_CLEAR_TILES
                        && g.sees(visible, other.pos)
                        && self.battlefront_unit_visible(g, pid, other.id)
                })
            })
            .map(|unit| RaidPrize::Settler {
                pos: unit.pos,
                value: SETTLER_PRIZE,
            })
            .collect()
    }

    /// The declaration of a lone-Settler raid: a casus belli that is already
    /// legal, else the surprise war. It asks for no capture forecast
    /// (`declaration-needs-a-capture` prices a siege this war does not lay).
    pub(crate) fn lone_settler_opening(
        &self,
        g: &Game,
        pid: usize,
        target: usize,
    ) -> Option<Action> {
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
