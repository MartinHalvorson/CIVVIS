//! `lane-takes-the-weak-neighbour`: a Culture or Science seat takes cities from
//! a neighbour with half its army, then goes back to its own victory.
//!
//! @@DOC@@

use super::{AdvancedAi, VictoryTarget};
use crate::game::Game;
use crate::think;

/// Standard turn from which the seat looks for such a neighbour: 100 Online.
pub(crate) const WEAK_NEIGHBOUR_MIN_TURN: u32 = 150;
/// Our army over the neighbour's steady power.
pub(crate) const WEAK_NEIGHBOUR_EDGE: f64 = 2.0;
/// Tiles from a city of ours to one of the neighbour's.
pub(crate) const WEAK_NEIGHBOUR_REACH: i32 = 12;
/// Our army over a second enemy's steady power at which an open war goes on.
pub(crate) const SECOND_WAR_EDGE: f64 = 1.3;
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
    /// The victory it returns to.
    pub(crate) lane: VictoryTarget,
}

const ATTACKED: &str = "another civilization is at war with us";

impl AdvancedAi {
    /// Every living major at war with us, whether or not we have seen a city
    /// of theirs.
    fn majors_at_war_with(g: &Game, pid: usize) -> impl Iterator<Item = usize> + '_ {
        g.players
            .iter()
            .filter(move |p| p.id != pid && p.alive && p.is_major() && g.is_at_war(pid, p.id))
            .map(|p| p.id)
    }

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
        let enemies: Vec<usize> = Self::majors_at_war_with(g, pid).collect();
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
        // A war already open goes on beside a second one we out-muscle.
        if Self::majors_at_war_with(g, pid).any(|other| {
            other != rival
                && !(at_war
                    && g.military_power(pid) >= SECOND_WAR_EDGE * self.steady_rival_power(g, other))
        }) {
            return Some(ATTACKED);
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
                       "Back to {} from the campaign on {}", campaign.lane.as_str(), campaign.civ;
                       "lane-takes-the-weak-neighbour: {because}");
                self.retarget(campaign.lane);
                // Whoever attacked us may be the next one at once.
                self.neighbour_campaign_rests_until = if because == ATTACKED {
                    g.turn
                } else {
                    g.turn + g.standard_duration(WEAK_NEIGHBOUR_REST)
                };
                return;
            }
            let rival = rival.expect("a campaign without a rival is over");
            self.forced_target_player = Some(rival);
            self.neighbour_campaign = Some(campaign);
            return;
        }
        let Some(lane) = self
            .active_victory_target(g)
            .filter(|lane| matches!(lane, VictoryTarget::Culture | VictoryTarget::Science))
        else {
            return;
        };
        if g.turn < g.standard_duration(WEAK_NEIGHBOUR_MIN_TURN)
            || g.turn < self.neighbour_campaign_rests_until
        {
            return;
        }
        let Some(rival) = self.weak_neighbour(g, pid) else {
            return;
        };
        let civ = g.players[rival].civ.to_string();
        think!(self.journal(), Strategy, Strategy,
               "Leaving {} for the cities of {civ}", lane.as_str();
               "lane-takes-the-weak-neighbour: {:.0} power against their steady {:.0}, {} tiles away",
               g.military_power(pid), self.steady_rival_power(g, rival),
               Self::neighbour_distance(g, pid, rival).unwrap_or_default());
        self.neighbour_campaign = Some(NeighbourCampaign {
            civ,
            since: g.turn,
            cities: g.player_city_ids(rival).len(),
            at_war: g.is_at_war(pid, rival),
            lane,
        });
        self.retarget_against(VictoryTarget::Domination, rival);
    }
}

#[cfg(test)]
mod tests;
