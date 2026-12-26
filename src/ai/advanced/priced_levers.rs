//! `price-*`: experiment levers that say what a stolen or a blocked rival
//! Settler is worth to our seat at most, before anybody writes the rule that
//! earns one.
//!
//! **Why.** The operator asked on 2026-12-26 for a seat that finds its
//! rivals, blocks their Settlers and holds their growth down. Every such rule
//! pays for what it does: a soldier that waits on a pass is not at home, and
//! a Settler taken from a rival opens a war with it. What a rule could win is
//! not known. In 1,200 simulated whole Deity games against the live RHAI
//! field (seeds 942000000..599, every victory on and Diplomatic off) the
//! seat took a rival's Settler in 6 and 54 games, and the rules that were
//! worth most in the study of the live list were those that kept the seat
//! from declaring (`unchosen-war-takes-the-first-peace` +5.9 points,
//! `declaration-needs-a-capture` +4.6;
//! `docs/gene_screens/studies/2026-12-26-deity-live-list.json`).
//!
//! So these genes hand the seat the outcome for nothing and the screen says
//! what the outcome is worth. A rule that has to earn it can win no more.
//!
//! - `price-free-settler`: a Settler appears in our capital on turn
//!   [`FREE_SETTLER_TURN`]. What the unit a steal brings home is worth.
//! - `price-neighbour-loses-a-settler`: the first Settler the nearest rival
//!   major holds from turn [`BLOCK_FROM_TURN`] on is removed. What the city
//!   a steal or a block costs the neighbour is worth to us.
//! - `price-neighbour-founds-nothing`: every Settler the nearest rival major
//!   holds on our turns [`BLOCK_FROM_TURN`] to [`BLOCK_THROUGH_TURN`] is
//!   removed. The most that blocking a neighbour's Settlers could do.
//!
//! - `price-free-builder`: a Builder appears in our capital on turn
//!   [`FREE_SETTLER_TURN`]. What a Builder taken in an early war is worth.
//! - `price-meets-every-rival`: on turn [`MEET_TURN`] our seat and every
//!   living major have met. What finding every rival early is worth, with
//!   the wars that a rival who knows us may then declare.
//!
//! - `price-explorers-keep-near-home`: before turn 50 our explorers aim at
//!   no fog farther than eight tiles from the Palace. This one is an order
//!   the seat could give. It prices our own early exploring: the villages
//!   and sites it finds against the rivals it meets, each of whom can
//!   declare war from the turn it knows us.
//!
//! The nearest rival is the living major whose capital is nearest ours when
//! a lever is first pulled, and stays the same one.
//!
//! **Not play.** The levers reach into the board (`Game::spawn_unit`,
//! `Game::remove_unit`): no order in Civilization VI does that. They are off
//! by default, on no list, and act only for a seat the screen measures
//! (`Game::is_handicap_exempt`), so a rival chair that carried one would do
//! nothing. No real game may be played with one on.

use super::AdvancedAi;
use crate::game::Game;

/// The turn the free Settler appears: our second city is founded at turn 17
/// at the median and the third at 27, and a Settler taken at a first meeting
/// would come home about now.
pub(super) const FREE_SETTLER_TURN: u32 = 20;

/// The turn of `price-meets-every-rival`. On `main` our seat has met two
/// rivals by turn 30 in most games and all five by turn 100 in under a third.
pub(super) const MEET_TURN: u32 = 30;

/// The first turn the neighbour's Settlers are removed. The Settlers a Deity
/// rival starts with have founded by then.
pub(super) const BLOCK_FROM_TURN: u32 = 15;

/// The last turn of `price-neighbour-founds-nothing`.
pub(super) const BLOCK_THROUGH_TURN: u32 = 60;

/// What the levers have done in this game.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Pulled {
    /// The free Settler was given.
    settler_given: bool,
    /// The free Builder was given.
    builder_given: bool,
    /// Every rival was introduced.
    rivals_met: bool,
    /// The neighbour whose Settlers are removed, once chosen.
    neighbour: Option<usize>,
    /// How many of its Settlers were removed.
    pub(super) settlers_removed: u32,
}

impl AdvancedAi {
    /// `price-explorers-keep-near-home`: an order the seat could give, not a
    /// reach into the board. See `BasicAi::explorers_keep_near_home`.
    pub fn enable_price_explorers_keep_near_home(&mut self) {
        self.base.explorers_keep_near_home = true;
    }

    pub fn disable_price_explorers_keep_near_home(&mut self) {
        self.base.explorers_keep_near_home = false;
    }

    /// Pull whichever levers are on, once a turn, before the seat plans.
    pub(super) fn pull_the_priced_levers(&mut self, g: &mut Game, pid: usize) {
        if !(self.price_free_settler
            || self.price_free_builder
            || self.price_meets_every_rival
            || self.price_neighbour_loses_a_settler
            || self.price_neighbour_founds_nothing)
            || !g.is_handicap_exempt(pid)
        {
            return;
        }
        let Some(home) = capital_of(g, pid) else {
            return;
        };
        if self.price_free_settler
            && !self.priced_levers.settler_given
            && g.turn >= FREE_SETTLER_TURN
        {
            g.spawn_unit("settler", pid, home);
            self.priced_levers.settler_given = true;
        }
        if self.price_free_builder
            && !self.priced_levers.builder_given
            && g.turn >= FREE_SETTLER_TURN
        {
            g.spawn_unit("builder", pid, home);
            self.priced_levers.builder_given = true;
        }
        if self.price_meets_every_rival && !self.priced_levers.rivals_met && g.turn >= MEET_TURN {
            for other in 0..g.players.len() {
                if other != pid && g.players[other].alive && g.players[other].is_major() {
                    g.record_contact(pid, other);
                }
            }
            self.priced_levers.rivals_met = true;
        }
        let one = self.price_neighbour_loses_a_settler && self.priced_levers.settlers_removed == 0;
        let all = self.price_neighbour_founds_nothing && g.turn <= BLOCK_THROUGH_TURN;
        if g.turn < BLOCK_FROM_TURN || !(one || all) {
            return;
        }
        if self.priced_levers.neighbour.is_none() {
            self.priced_levers.neighbour = nearest_major(g, pid, home);
        }
        let Some(neighbour) = self.priced_levers.neighbour else {
            return;
        };
        let held = g
            .units
            .iter()
            .filter(|(_, unit)| unit.owner == neighbour && unit.kind == "settler")
            .map(|(&uid, _)| uid);
        // All of them, or the one with the lowest id.
        let settlers: Vec<u32> = if all {
            held.collect()
        } else {
            held.min().into_iter().collect()
        };
        for uid in settlers {
            g.remove_unit(uid);
            self.priced_levers.settlers_removed += 1;
        }
    }
}

/// Where `pid`'s capital stands, or its first city when it holds no capital.
fn capital_of(g: &Game, pid: usize) -> Option<crate::Pos> {
    g.cities
        .values()
        .filter(|city| city.owner == pid)
        .min_by_key(|city| (!city.is_capital, city.id))
        .map(|city| city.pos)
}

/// The living rival major whose capital is nearest `home`.
fn nearest_major(g: &Game, pid: usize, home: crate::Pos) -> Option<usize> {
    (0..g.players.len())
        .filter(|&other| other != pid && g.players[other].alive && g.players[other].is_major())
        .filter_map(|other| Some((g.wdist(home, capital_of(g, other)?), other)))
        .min()
        .map(|(_, other)| other)
}

#[cfg(test)]
mod tests;
