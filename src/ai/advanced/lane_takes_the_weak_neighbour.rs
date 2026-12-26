//! `lane-takes-the-weak-neighbour`: a Culture or Science seat takes cities from
//! a neighbour with half its army, then goes back to its own victory.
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
//! where rivals hardly attack: at 1.5 times the army from turn 80, on 120
//! maps, it took 0.70 cities a seat and won 108 games against 117, hence
//! [`WEAK_NEIGHBOUR_EDGE`]; also keeping a war beside a second, weaker enemy
//! and turning at once on whoever attacks us won 346 of 360 games against 348,
//! so neither is in the rule.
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
//! war ends, when another major is at war with it (its own strike on a rival's
//! spreaders aside), when the neighbour's army has caught up, when its own
//! space race can start, or after [`WEAK_NEIGHBOUR_PATIENCE`] without a war or
//! another city, and then rests for [`WEAK_NEIGHBOUR_REST`]. Off, nothing
//! changes.
//!
//! Before the war the neighbour's losses do not renew that patience: they are
//! another civilization's captures. In the filmed game
//! `rhai5-ffa-20261226T063213Z` seat 0 (Korea) left Culture for Brazil on turn
//! 115. Rio de Janeiro fell to Japan on turn 121 and Salvador revolted by 132,
//! each loss began the count again, and the seat came home on turn 152 without
//! a war.
//!
//! ## A strike on another rival's spreaders does not end it
//!
//! A war the seat opened only to condemn spreaders has no front
//! ([`AdvancedAi::no_front_rivals`]) until a city of ours is falling. In the
//! filmed game `rhai5-ffa-20261226T121245Z` seat 2 (India) turned on Macedon
//! on turn 115 and took Alexandria by the Latmus on 122. On 125 it struck
//! China, condemned 6 of its spreaders, and read its own war as another
//! civilization's. The campaign ended there, 1,025 power against Macedon's
//! 289; no city of India's fell in the war with China, which ran to the end.
//!
//! ## A Science seat with Rocketry stays
//!
//! Once its space race can start, a Science seat neither leaves nor arms, and
//! one that is away goes back. In the filmed game `rhai5-ffa-20261225T120025Z`
//! seat 2 (Maya) made 379 Science at turn 130 and its first pad was launching
//! the Earth Satellite when Inca's army fell under half of its own. The seat
//! left Science: an Aerodrome displaced its second Spaceport, and when the
//! satellite was up on turn 133 the pad began a Bombard, not the Moon Landing.
//!
//! ## Arming for it
//!
//! In [`ARMING_TURNS`], at peace with every major, a seat that outweighs such
//! a neighbour by [`ARMING_EDGE`] but not yet by [`WEAK_NEIGHBOUR_EDGE`] wants
//! [`ARMING_SOLDIERS`] soldiers a city, over the maxims that spare the army.
//!
//! On 360 Prince maps in the last of the four settings above it won 353 games
//! against 348 (none lost, 5 gained) and took 0.65 cities a seat against 0.58,
//! a gain within chance. From 1.4 times the army it took more, 0.79 against
//! 0.54 on 120 of the maps, and won 115 games against 119. Two soldiers a city
//! for every seat all game took 1.25 and won 112. In the field as it stands a
//! seat rarely comes that close: on 120 other maps it changed 14 games, won
//! 115 against 115 and took 0.31 cities a seat against 0.28.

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

/// Our army over a neighbour's from which the seat arms for the campaign.
pub(crate) const ARMING_EDGE: f64 = 1.7;
/// Standard turns between which it arms: 90 and 150 Online.
pub(crate) const ARMING_TURNS: (u32, u32) = (135, 225);
/// Soldiers a city it wants meanwhile.
pub(crate) const ARMING_SOLDIERS: f64 = 2.0;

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

    /// Whether a major other than `rival` is at war with us. Our own strike on
    /// a rival's spreaders is not that, unless a city of ours is falling.
    fn another_front(&self, g: &Game, pid: usize, rival: usize) -> bool {
        let no_front = self.no_front_rivals(g, pid);
        Self::majors_at_war_with(g, pid)
            .filter(|&other| other != rival)
            .any(|other| !no_front.contains(&other) || Self::our_cities_falling(g, pid))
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
        self.nearest_neighbour(g, pid, |edge| edge >= WEAK_NEIGHBOUR_EDGE)
    }

    /// The neighbour to arm for: one we outweigh, but not yet by enough to
    /// attack. None while any major is at war with us.
    fn neighbour_worth_arming_for(&self, g: &Game, pid: usize) -> Option<usize> {
        let (from, until) = ARMING_TURNS;
        if !(g.standard_duration(from)..=g.standard_duration(until)).contains(&g.turn)
            || Self::majors_at_war_with(g, pid).next().is_some()
        {
            return None;
        }
        self.nearest_neighbour(g, pid, |edge| {
            (ARMING_EDGE..WEAK_NEIGHBOUR_EDGE).contains(&edge)
        })
    }

    /// Soldiers a city the seat wants while it arms for a neighbour.
    pub(super) fn soldiers_for_the_neighbour(&self) -> Option<f64> {
        self.neighbour_to_arm_for
            .is_some()
            .then_some(ARMING_SOLDIERS)
    }

    /// The nearest legal target in reach whose army ours outweighs by an edge
    /// `wanted` takes.
    fn nearest_neighbour(
        &self,
        g: &Game,
        pid: usize,
        wanted: impl Fn(f64) -> bool,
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
                (distance <= WEAK_NEIGHBOUR_REACH && wanted(power / theirs))
                    .then_some((distance, theirs, p.id))
            })
            .min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)))
            .map(|(_, _, rival)| rival)
    }

    /// Whether the seat's own victory is under way, so that no neighbour is
    /// worth leaving it for: a Science seat that can build its Spaceport.
    fn own_race_is_on(g: &Game, pid: usize, lane: VictoryTarget) -> bool {
        lane == VictoryTarget::Science && g.players[pid].techs.contains(&crate::name!("rocketry"))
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
        if self.another_front(g, pid, rival) {
            return Some("another civilization is at war with us");
        }
        if Self::own_race_is_on(g, pid, campaign.lane) {
            return Some("our own space race can start");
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
        let arming = self.neighbour_to_arm_for.take();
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
            .filter(|lane| !Self::own_race_is_on(g, pid, *lane))
        else {
            return;
        };
        if let Some(rival) = self.neighbour_worth_arming_for(g, pid) {
            let civ = g.players[rival].civ.to_string();
            if arming.as_ref() != Some(&civ) {
                think!(self.journal(), Strategy, Strategy,
                       "Arming for the cities of {civ}";
                       "lane-takes-the-weak-neighbour: {:.0} power against their steady {:.0}; {ARMING_SOLDIERS:.0} soldiers a city until it is {WEAK_NEIGHBOUR_EDGE:.0} to one",
                       g.military_power(pid), self.steady_rival_power(g, rival));
            }
            self.neighbour_to_arm_for = Some(civ);
        }
        if g.turn < g.standard_duration(WEAK_NEIGHBOUR_MIN_TURN)
            || g.turn < self.neighbour_campaign_rests_until
        {
            return;
        }
        let Some(rival) = self.weak_neighbour(g, pid) else {
            return;
        };
        let civ = g.players[rival].civ.to_string();
        self.neighbour_to_arm_for = None;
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
