//! `lane-takes-the-weak-neighbour`: a Culture seat takes cities from a
//! neighbour with half its army, then goes back to its own victory.
//!
//! ## Why
//!
//! A planned war needs a Conquest plan, and an assigned lane never makes one
//! (`assessment/posture.rs`, `lane_strategy`). In the hot seat games of
//! 2026-12-17 to 24 against RHAI v5 our seats held it on 24 of 8,123 turns, all
//! of them one Domination seat's. Yet of 81 seats that reached turn 120, 21 had
//! a RHAI neighbour within 12 tiles with two thirds of their army or less, whom
//! they could lawfully attack.
//!
//! `siege_replay` played 16 of the recorded boards on for 60 turns, three seeds
//! each, with every soldier the host reported stationed in its owner's cities:
//!
//! | boards | the neighbour's cities taken or razed, off | on |
//! |---|---|---|
//! | 7 Culture | 0.57 | 3.29 (+1.01 to +4.41; six better, none worse) |
//! | 9 Religion | 0.70 | 1.37 (+0.04 to +1.30; four better, none worse) |
//!
//! The Culture seats' Production rose from 276 to 347 and their science from 126
//! to 149, and they lost 0.05 of their own cities either way.
//!
//! **A Religion seat keeps its lane.** It gains little, and the campaign stops
//! its corps: on the board `rhai5-match-20261218T075324Z` seat 0 at turn 120,
//! twelve seeds, it won by Religion every time, after a median 44.5 turns with
//! the campaign and 36.5 without, and took three cities both ways.
//!
//! A Science seat keeps its lane too: its science fell 9%. With twice the
//! neighbour's army or more the war opened on 10 of 11 boards, and between one
//! and a half times and twice on 4 of 10: hence [`WEAK_NEIGHBOUR_EDGE`]. The
//! patience starts again when the war opens: counted from the turn it left its
//! lane, two boards that marched for 9 to 16 turns gave up the siege.
//!
//! The replay's rivals are our own AI, so read the direction, not the size. How
//! often the gene wins is not settled.
//!
//! ## The rule
//!
//! From [`WEAK_NEIGHBOUR_MIN_TURN`], at peace with every major or at war with
//! that neighbour alone, the seat turns to Domination against the nearest one.
//! The shipped war machinery does the rest: the staging march, the capture
//! forecast before a declaration, the siege. It goes back to its lane when the
//! war ends, when another major is at war with it, when the neighbour's army has
//! caught up, or after [`WEAK_NEIGHBOUR_PATIENCE`] without a war or another
//! city, and then rests for
//! [`WEAK_NEIGHBOUR_REST`]. Off, nothing changes.

use super::{AdvancedAi, VictoryTarget};
use crate::game::Game;
use crate::think;

/// Standard turn from which the seat looks for such a neighbour: 100 Online.
pub(crate) const WEAK_NEIGHBOUR_MIN_TURN: u32 = 150;
/// Our army over the neighbour's steady power.
pub(crate) const WEAK_NEIGHBOUR_EDGE: f64 = 2.0;
/// Tiles from a city of ours to one of the neighbour's.
pub(crate) const WEAK_NEIGHBOUR_REACH: i32 = 12;
/// Standard turns without a war, or without another city, that end it.
pub(crate) const WEAK_NEIGHBOUR_PATIENCE: u32 = 30;
/// Standard turns before the next one.
pub(crate) const WEAK_NEIGHBOUR_REST: u32 = 30;

/// The campaign the seat has left its own victory for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NeighbourCampaign {
    /// The neighbour, by name: a live board may renumber its players.
    pub(crate) civ: String,
    /// The turn it began, its war opened or it last took a city.
    pub(crate) since: u32,
    /// The neighbour's cities when last counted.
    pub(crate) cities: usize,
    /// Whether the war has begun.
    pub(crate) at_war: bool,
}

impl AdvancedAi {
    /// The nearest city of `rival` to one of ours, in tiles.
    fn neighbour_distance(g: &Game, pid: usize, rival: usize) -> Option<i32> {
        let ours = g.player_city_ids(pid);
        g.player_city_ids(rival)
            .iter()
            .flat_map(|theirs| {
                ours.iter()
                    .map(|own| g.wdist(g.cities[own].pos, g.cities[theirs].pos))
            })
            .min()
    }

    /// The neighbour to take cities from: a legal target in reach with at
    /// most half our army, the nearest first and then the weakest. A seat
    /// already at war looks only at its one enemy.
    fn weak_neighbour(&self, g: &Game, pid: usize) -> Option<usize> {
        let power = g.military_power(pid);
        let enemies = self.one_war_enemies(g, pid);
        g.players
            .iter()
            .filter(|p| p.is_major() && enemies.iter().all(|&enemy| enemy == p.id))
            .filter(|p| self.campaign_target_legal(g, pid, p.id))
            .filter_map(|p| {
                let theirs = self.steady_rival_power(g, p.id).max(1.0);
                let distance = Self::neighbour_distance(g, pid, p.id)?;
                (distance <= WEAK_NEIGHBOUR_REACH && power >= WEAK_NEIGHBOUR_EDGE * theirs)
                    .then_some((distance, theirs, p.id))
            })
            .min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)))
            .map(|(_, _, rival)| rival)
    }

    /// Why the campaign is over, if it is.
    fn neighbour_campaign_over(
        &self,
        g: &Game,
        pid: usize,
        campaign: &NeighbourCampaign,
        rival: Option<usize>,
    ) -> Option<&'static str> {
        let Some(rival) = rival else {
            return Some("the neighbour is gone");
        };
        let at_war = g.is_at_war(pid, rival);
        if campaign.at_war && !at_war {
            return Some("the war is over");
        }
        if self
            .one_war_enemies(g, pid)
            .iter()
            .any(|&other| other != rival)
        {
            return Some("another civilization is at war with us");
        }
        if g.military_power(pid) < self.steady_rival_power(g, rival) {
            return Some("its army has caught up with ours");
        }
        (g.turn.saturating_sub(campaign.since) >= g.standard_duration(WEAK_NEIGHBOUR_PATIENCE))
            .then_some(if at_war {
                "no other city has fallen"
            } else {
                "no war could be opened"
            })
    }

    /// Whether the seat is away from its own victory for a neighbour's cities.
    pub(super) fn on_a_neighbour_campaign(&self) -> bool {
        self.neighbour_campaign.is_some()
    }

    /// See the module. Runs once a turn, before the turn reads its target.
    pub(super) fn take_the_weak_neighbour(&mut self, g: &Game, pid: usize) {
        if !self.lane_takes_the_weak_neighbour {
            return;
        }
        if let Some(mut campaign) = self.neighbour_campaign.take() {
            let rival = g
                .players
                .iter()
                .find(|p| p.is_major() && p.alive && p.id != pid && p.civ.as_str() == campaign.civ)
                .map(|p| p.id);
            if let Some(rival) = rival {
                let cities = g.player_city_ids(rival).len();
                if cities < campaign.cities {
                    campaign.since = g.turn;
                }
                campaign.cities = cities;
                // The march to the first city is not time spent at war.
                if !campaign.at_war && g.is_at_war(pid, rival) {
                    campaign.at_war = true;
                    campaign.since = g.turn;
                }
            }
            if let Some(because) = self.neighbour_campaign_over(g, pid, &campaign, rival) {
                think!(self.journal(), Strategy, Strategy,
                       "Back to culture from the campaign on {}", campaign.civ;
                       "lane-takes-the-weak-neighbour: {because}");
                self.retarget(VictoryTarget::Culture);
                self.neighbour_campaign_rests_until =
                    g.turn + g.standard_duration(WEAK_NEIGHBOUR_REST);
                return;
            }
            let rival = rival.expect("a campaign without a rival is over");
            self.forced_target_player = Some(rival);
            self.neighbour_campaign = Some(campaign);
            return;
        }
        if self.active_victory_target(g) != Some(VictoryTarget::Culture)
            || g.turn < g.standard_duration(WEAK_NEIGHBOUR_MIN_TURN)
            || g.turn < self.neighbour_campaign_rests_until
        {
            return;
        }
        let Some(rival) = self.weak_neighbour(g, pid) else {
            return;
        };
        let civ = g.players[rival].civ.to_string();
        think!(self.journal(), Strategy, Strategy,
               "Leaving culture for the cities of {civ}";
               "lane-takes-the-weak-neighbour: {:.0} power against their steady {:.0}, {} tiles away",
               g.military_power(pid), self.steady_rival_power(g, rival),
               Self::neighbour_distance(g, pid, rival).unwrap_or_default());
        self.neighbour_campaign = Some(NeighbourCampaign {
            civ,
            since: g.turn,
            cities: g.player_city_ids(rival).len(),
            at_war: g.is_at_war(pid, rival),
        });
        self.retarget_against(VictoryTarget::Domination, rival);
    }
}

#[cfg(test)]
mod tests;
