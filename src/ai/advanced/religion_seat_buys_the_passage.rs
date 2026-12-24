//! `religion-seat-buys-the-passage`: a Religion seat that has founded buys Open
//! Borders from every met rival whose cities it knows too few of to convert.
//!
//! **Why (111 real Religion games, 2026-12-12..23, 6 majors, Online).** A
//! religion wins by majority in every major's cities, so a rival's cities have
//! to be known first. At turn 100 the seat knew 13 of the 21 cities of the
//! rivals it had met at Prince and King, and 13 of 36 at Emperor and above. It
//! had one or two Scouts all along, half of their turns within five tiles of a
//! rival city, and they found 6% of the cities first seen from turn 86 to 110:
//! every met rival enforced its border (3.2 of 3.2 and 3.7 of 3.7 at turn 100)
//! and 0.14-0.18 of them had opened it to us. Only Missionaries and Apostles,
//! which ignore borders, saw inside. The seats that lost at Emperor and above
//! knew enough of their second rival's cities at turn 117, the winners at 98.
//!
//! The seat asked for passage about once a game. Culture seats, which
//! `culture-keeps-every-border-open` has ask every turn, sent 16-24 asks and
//! closed 5 a game, for a few Gold each, and had 1.8 of 3.9 borders open at
//! turn 120. Rivals say yes that often from turn 25 on.
//!
//! **What stood in the way.** `passage-waits-past-the-opening` withholds the
//! purchase before turn 80 Online, and after it from any rival over 1.5 times
//! our military: 57% of the rivals met at turn 100. Its evidence is grants at
//! turns 24-42 that a war followed. Over 444 real games of every lane, a grant
//! that began at turn 80 or later was followed by war with that rival within
//! 20 turns in 6.2% of 193 cases when the rival was over the ratio, against
//! 7.6% of rival-turns without a grant; 2.0% of 453 against 5.1% when it was
//! not.
//!
//! **What the gene does.** For a seat aiming at Religion that has founded, and
//! a met major at peace that is still under-charted
//! ([`crate::ai::BasicAi::rival_is_under_charted`]):
//!
//! - the passage gate's military clause is waived for that rival, so every
//!   lane the gate filters (the live bridge's own passage lane included) may
//!   ask it. The opening clause stays: nothing is bought before turn 80 Online;
//! - the seat buys its passage outright, priced and filtered as the Culture
//!   lane's purchases are, while it holds a unit that can use it: a Scout of
//!   any era or a ship. One ask to each rival every [`PASSAGE_ASK_TURNS`]
//!   turns, never on the six-turn trade slot, whose sale it would displace.
//!
//! Once enough of the rival's cities are known, both end for that rival. Off,
//! nothing changes.

use super::{AdvancedAi, VictoryTarget};
use crate::ai::BasicAi;
use crate::game::Game;
use crate::think;
use std::collections::BTreeSet;

/// Turns between two asks to the same rival. The host keeps a refusal for a
/// few turns, and an ask it has just refused is only noise.
pub(super) const PASSAGE_ASK_TURNS: u32 = 3;

impl AdvancedAi {
    /// Whether the seat wants `rival`'s passage to chart its cities. False
    /// with the gene off.
    pub(super) fn religion_chart_wants_passage(&self, g: &Game, pid: usize, rival: usize) -> bool {
        self.religion_seat_buys_the_passage
            && self.active_victory_target(g) == Some(VictoryTarget::Religion)
            && g.players[pid].religion.is_some()
            && g.players.get(rival).is_some_and(|player| {
                rival != pid
                    && player.alive
                    && !player.is_minor
                    && !player.is_barbarian
                    && !player.is_free_city
            })
            && !g.same_team(pid, rival)
            && g.has_met(pid, rival)
            && BasicAi::rival_is_under_charted(g, pid, rival)
    }

    /// Whether the seat holds a unit a closed border stops from charting: a
    /// Scout of any era, or a ship. A religious unit walks in without passage.
    fn holds_a_border_bound_explorer(g: &Game, pid: usize) -> bool {
        g.units.by_owner_arc().get(pid).is_some_and(|uids| {
            uids.iter().any(|uid| {
                let spec = &g.rules.units[g.units[uid].kind];
                spec.promotion_class == "recon"
                    || (spec.class == "military" && spec.domain.as_deref() == Some("sea"))
            })
        })
    }

    /// Buy passage from every rival [`Self::religion_chart_wants_passage`]
    /// names and whose turn to be asked it is. Returns how many closed.
    pub(super) fn religion_seat_buys_the_passage(
        &self,
        g: &mut Game,
        pid: usize,
        excluded_partner: Option<usize>,
        culture_threats: &BTreeSet<usize>,
        science_threats: &BTreeSet<usize>,
    ) -> usize {
        if !self.religion_seat_buys_the_passage || g.turn % 6 == pid as u32 % 6 {
            return 0;
        }
        let wanted: Vec<usize> = (0..g.players.len())
            .filter(|rival| Some(*rival) != excluded_partner)
            .filter(|rival| (g.turn + *rival as u32).is_multiple_of(PASSAGE_ASK_TURNS))
            .filter(|rival| self.religion_chart_wants_passage(g, pid, *rival))
            .filter(|rival| self.passage_hold(g, pid, *rival).is_none())
            .collect();
        if wanted.is_empty() || !Self::holds_a_border_bound_explorer(g, pid) {
            return 0;
        }
        let revealed = Self::reveal_enforcing_civics(g, pid);
        let mut closed = 0;
        for rival in wanted {
            let Some(deal) = Self::lump_open_borders_quote(g, pid, rival)
                .filter(|deal| {
                    self.culture_deal_allowed(deal, culture_threats)
                        && self.science_denial_deal_allowed(deal, science_threats)
                })
                .filter(|deal| Self::open_borders_affordable(g, pid, deal))
            else {
                continue;
            };
            let price = deal.offer.gold;
            if self.base.close_quick_deal(g, pid, deal) {
                closed += 1;
                think!(self.journal(), Diplomacy, Decision,
                    "Buying {}'s passage for the Scouts", g.players[rival].civ;
                    "religion-seat-buys-the-passage: too few of its cities are known to convert a majority, and its border stops every explorer but a religious unit; {price:.0} Gold");
            }
        }
        for rival in revealed {
            g.players[rival]
                .civics
                .remove(&crate::name!("early_empire"));
        }
        closed
    }
}

#[cfg(test)]
mod tests;
