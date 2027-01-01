//! `lane-takes-the-weak-neighbour`: a Culture or Science seat takes cities from
//! a clearly weaker neighbour, then goes back to its own victory.
//!
//! A planned war needs a Conquest plan, and an assigned lane never makes one
//! (`assessment/posture.rs`, `lane_strategy`), so these seats fought only the
//! wars others brought them. In the Hot Seat games against RHAI v5 of
//! 2026-12-17 to 25, 16 of the 62 Culture and Science seats that reached turn
//! 120, in 11 of 31 games, had twice the army of a civilization within
//! [`WEAK_NEIGHBOUR_REACH`] tiles and no other war.
//!
//! ## The evidence
//!
//! 120 Prince maps, three of our seats against three RHAI v5 stand-ins at
//! `--rival-war-pace 560`, each played with the gene off and on in four
//! settings: with and without `landing_siege_keeps_the_war`, against the field
//! as it stands and against chairs that also fight the wars they declare and
//! hold armies as uneven as on film.
//!
//! | | off | on |
//! |---|---|---|
//! | games one of our seats won, of 480 | 470 | 465 (6 lost, 1 gained) |
//! | cities taken, a Science seat | 0.25 | 0.52 |
//! | cities taken, a Culture seat | 0.05 | 0.36 |
//! | cities lost, a seat | 0.13 | 0.16 |
//!
//! It is a rule for pressure, not for wins: our wins came 2 to 3 turns later.
//! Part of the cities change hands between our own seats, which play for
//! themselves. Two variants were measured only at the default war rate of 100,
//! where rivals hardly attack, and neither is in the rule: at 1.5 times the
//! army and already from turn 80, on 120 maps, it took 0.70 cities a seat and
//! won 108 games against 117; keeping a war beside a second, weaker enemy and
//! turning at once on whoever attacks us won 346 of 360 games against 348.
//!
//! A Religion seat keeps its lane: the war stops its spreaders. On the board
//! `rhai5-match-20261218T075324Z` seat 0 at turn 120, twelve seeds, it won by
//! Religion every time, 8 turns later with the campaign.
//!
//! ## The rule
//!
//! From [`WEAK_NEIGHBOUR_MIN_TURN`], at peace with every major or at war with
//! that neighbour alone, the seat turns to Domination against the nearest one.
//! The shipped war machinery does the rest: the staging march, the capture
//! forecast before a declaration, the siege. It goes back to its lane when the
//! war ends, when another major is at war with it, when the neighbour's army
//! has caught up, when its own space race can start, or after
//! [`WEAK_NEIGHBOUR_PATIENCE`] without a war or another city, and then rests
//! for [`WEAK_NEIGHBOUR_REST`]. Off, nothing changes.
//!
//! Before the war the neighbour's losses do not renew that patience: they are
//! another civilization's captures. In the filmed game
//! `rhai5-ffa-20261226T063213Z` seat 0 (Korea) left Culture for Brazil on turn
//! 115. Rio de Janeiro fell to Japan on turn 121 and Salvador revolted by 132,
//! each loss began the count again, and the seat came home on turn 152 without
//! a war.
//!
//! ## A Science seat with Rocketry stays
//!
//! Once its space race can start, a Science seat does not leave, and one that
//! is away goes back. In the filmed game `rhai5-ffa-20261225T120025Z`
//! seat 2 (Maya) made 379 Science at turn 130 and its first pad was launching
//! the Earth Satellite when Inca's army fell under half of its own. The seat
//! left Science: an Aerodrome displaced its second Spaceport, and when the
//! satellite was up on turn 133 the pad began a Bombard, not the Moon Landing.
//!
//! ## One and a half times, with the army it has
//!
//! Until 2026-12-27 the edge was twice the neighbour's army, and from 1.7
//! times a seat first built up to two soldiers a city. In 65 filmed seats the
//! rule left a lane 8 times. The seven wars our seats opened to take cities
//! began at 1.5 to 4.2 times the neighbour's army; six took a city within 30
//! turns and none of the seven lost one in them.
//!
//! Quick games against three Emperor RHAI v5 stand-ins, each map played with
//! both rules:
//!
//! | | twice, arming | 1.5, never arming |
//! |---|---|---|
//! | games won, of 384 | 227 | 227 (6 lost, 6 gained) |
//! | cities taken a seat | 0.26 | 0.34 |
//! | taken from RHAI | 140 | 169 |
//! | taken from our own seats | 130 | 174 |
//! | cities lost a seat | 1.17 | 1.21 |
//!
//! With the arming kept, and begun at 1.3 times, 1.5 won 107 games of 192
//! against 115.

use super::{AdvancedAi, VictoryTarget};
use crate::game::Game;
use crate::think;

/// Standard turn from which the seat looks for such a neighbour: 100 Online.
pub(crate) const WEAK_NEIGHBOUR_MIN_TURN: u32 = 150;
/// Earlier standard turn (67 Online) from which a Science seat with Diplomatic
/// Victory closed or a >=6-tech deficit may absorb a nearby weak neighbour.
pub(crate) const EARLY_SCIENCE_SNOWBALL_MIN_TURN: u32 = 100;
/// Our army over the neighbour's steady power.
pub(crate) const WEAK_NEIGHBOUR_EDGE: f64 = 1.5;
/// Higher army edge required for the pre-Turn-100 Science snowball window.
pub(crate) const EARLY_SCIENCE_SNOWBALL_EDGE: f64 = 1.6;
/// Tiles from a city of ours to one of the neighbour's.
pub(crate) const WEAK_NEIGHBOUR_REACH: i32 = 12;
/// Tighter city distance cap for the pre-Turn-100 Science snowball window.
pub(crate) const EARLY_SCIENCE_SNOWBALL_REACH: i32 = 10;
/// Minimum tech deficit vs met majors that unlocks the early Science window
/// even when Diplomatic Victory is enabled.
const EARLY_SCIENCE_SNOWBALL_TECH_DEFICIT: usize = 6;
/// Standard turns without a war, or without another city, that end it.
pub(crate) const WEAK_NEIGHBOUR_PATIENCE: u32 = 30;
/// Standard turns before the next one.
pub(crate) const WEAK_NEIGHBOUR_REST: u32 = 30;

/// The campaign the seat has left its own victory for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NeighbourCampaign {
    /// The neighbour, by name: a live board may renumber its players.
    pub(crate) civ: String,
    /// The turn it began, its war opened or, in that war, the neighbour last
    /// lost a city.
    pub(crate) since: u32,
    /// The neighbour's cities when last counted.
    pub(crate) cities: usize,
    /// Whether the war has begun.
    pub(crate) at_war: bool,
    /// The victory it returns to.
    pub(crate) lane: VictoryTarget,
}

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

    /// The neighbour to take cities from: a legal target in reach whose army
    /// ours outweighs by `min_edge`, the nearest first and then the weakest.
    /// A seat already at war looks only at its one enemy.
    fn weak_neighbour_with(
        &self,
        g: &Game,
        pid: usize,
        max_reach: i32,
        min_edge: f64,
    ) -> Option<usize> {
        let power = g.military_power(pid);
        let enemies: Vec<usize> = Self::majors_at_war_with(g, pid).collect();
        g.players
            .iter()
            .filter(|p| p.is_major() && enemies.iter().all(|&enemy| enemy == p.id))
            .filter(|p| self.campaign_target_legal(g, pid, p.id))
            .filter_map(|p| {
                let theirs = self.steady_rival_power(g, p.id).max(1.0);
                let distance = Self::neighbour_distance(g, pid, p.id)?;
                (distance <= max_reach && power / theirs >= min_edge)
                    .then_some((distance, theirs, p.id))
            })
            .min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)))
            .map(|(_, _, rival)| rival)
    }

    /// Whether the seat's own victory is under way, so that no neighbour is
    /// worth leaving it for: a Science seat that can build its Spaceport, or
    /// (under `plays_planning_rules`) a Culture seat in its late tourism
    /// conversion window (`Cold War`, `Computers`, or `Conservation` with
    /// established tourism).
    fn own_race_is_on(&self, g: &Game, pid: usize, lane: VictoryTarget) -> bool {
        match lane {
            VictoryTarget::Science => g.players[pid].techs.contains(&crate::name!("rocketry")),
            VictoryTarget::Culture if self.plays_planning_rules() => {
                let player = &g.players[pid];
                player.civics.contains(&crate::name!("cold_war"))
                    || player.techs.contains(&crate::name!("computers"))
                    || (player.civics.contains(&crate::name!("conservation"))
                        && g.tourism_per_turn(pid) >= 40.0)
            }
            _ => false,
        }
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
        if Self::majors_at_war_with(g, pid).any(|other| other != rival) {
            return Some("another civilization is at war with us");
        }
        if self.own_race_is_on(g, pid, campaign.lane) {
            return Some(if campaign.lane == VictoryTarget::Culture {
                "our own tourism race is under way"
            } else {
                "our own space race can start"
            });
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
                // A city that falls before our war began fell to somebody else.
                if campaign.at_war && cities < campaign.cities {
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
                self.neighbour_campaign_rests_until =
                    g.turn + g.standard_duration(WEAK_NEIGHBOUR_REST);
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
            .filter(|lane| !self.own_race_is_on(g, pid, *lane))
        else {
            return;
        };
        if g.turn < self.neighbour_campaign_rests_until {
            return;
        }
        let standard_min = g.standard_duration(WEAK_NEIGHBOUR_MIN_TURN);
        let early_science_window = self.plays_planning_rules()
            && lane == VictoryTarget::Science
            && g.turn >= g.standard_duration(EARLY_SCIENCE_SNOWBALL_MIN_TURN)
            && g.turn < standard_min
            && (!g.victory_conditions.diplomatic
                || self.science_tech_deficit(g, pid) >= EARLY_SCIENCE_SNOWBALL_TECH_DEFICIT);
        if g.turn < standard_min && !early_science_window {
            return;
        }
        let (max_reach, min_edge) = if early_science_window {
            (EARLY_SCIENCE_SNOWBALL_REACH, EARLY_SCIENCE_SNOWBALL_EDGE)
        } else {
            (WEAK_NEIGHBOUR_REACH, WEAK_NEIGHBOUR_EDGE)
        };
        let Some(rival) = self.weak_neighbour_with(g, pid, max_reach, min_edge) else {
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
