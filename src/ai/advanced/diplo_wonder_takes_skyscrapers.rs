//! `diplo-wonder-takes-skyscrapers`: while a city of ours builds a wonder
//! worth Diplomatic Victory points, the strategic policy pass seats
//! Skyscrapers (+15% Production toward wonders) ahead of its own portfolio.
//!
//! **Why (live T11/T12, Diplomatic victory on, 6 majors, Online).** The Statue
//! of Liberty is four of the twenty points, and it decides games. The three
//! Deity Diplomatic-on games won since 2026-12-06T08:00Z finished it one or
//! two turns before the win (t161, t179, t180); the three lost never did and
//! ended on 16-18 points, one Statue short: civvis-t11-20261206T070053Z (it
//! was offered from t136 in Norrköping, 9-18 Production, claimed only at t174
//! for 37 turns; lost on 16 at t186), civvis-t11-20261206T075014Z (lost on 16
//! at t188) and civvis-t12-20261206T080428Z (Ulm claimed it at t150, 15
//! Production for 42 turns; lost on 18 at t170). The Statue costs 620 at
//! Online and stands only on a coast beside a Harbor, so it goes up in
//! whichever city has that coast, often a small one: 080428Z's three 41-49
//! Production cities had no Statue tile within three tiles (Magdeburg's only
//! free coast beside its Harbor site lies four tiles out), and the Statue went
//! to Ulm at 15.
//!
//! Skyscrapers comes with Civil Engineering, the Statue's own civic, and the
//! engine applies it to every wonder (`Game::item_prod_mult`: the host's
//! SKYSCRAPERS_INDUSTRIALINFORMATION window runs Ancient to Future). In the
//! 15 Diplomatic-on games of 2026-12-04..06 that built the Statue (Emperor to
//! Deity, 1,074 state frames with it in production) the card was on offer in
//! every frame and slotted in none. The base review prices it at the
//! Production it adds to the head, 2-3 a turn in one city, against cards
//! that add as much in every city, and the strategic pass's lane portfolio
//! never names it. Those builds ran 20-40 turns; +15% takes 13% off what is
//! left, three to five turns, which is the margin 080428Z lost by.
//!
//! **What the gene does**, with the Diplomatic victory on: while a city of ours
//! has a wonder worth Diplomatic Victory points at its head
//! ([`super::diplo_wonder_claim::diplomatic_points`]: the Statue, Mahabodhi,
//! Potala) with at least [`DIPLO_WONDER_CARD_MIN_TURNS`] turns left, and
//! Skyscrapers is on offer or held, the pass puts Skyscrapers first in its
//! portfolio. It takes a free seat, else an Economic or wildcard seat from a
//! card the portfolio ranks after it: a card the portfolio does not want
//! first, the one whose loss the deck's own empire reading prices lowest,
//! else the wanted card it ranks last (the pass's ordinary order, the oldest
//! card first, gave up Natural Philosophy in the replays below),
//! never a loyalty, culture-defence, Nobel Peace,
//! upgrade, builder-window or race card, the Amenity repair's Liberalism or
//! the maintenance emergency's conscription. Once the wonder stands, is
//! within the last turns or leaves the head, the card leaves the portfolio
//! and the review takes the seat back. Off, nothing changes.
//!
//! The pass runs only when the host lets the deck change for free
//! (`Game::host_policy_change_blocked`: a civic just finished), so the card
//! comes in on the first such turn of the build. In the 15 Diplomatic-on
//! Statue builds of 2026-12-05/06 whose logs remain, that turn came 0-8 turns
//! after the build began (median 2), and each build held 1-9 such turns.
//!
//! **Replayed** on 28 Statue-building frames of the 14 of those games whose
//! logs remain (the turn after each build began and its midpoint; each frame
//! the turn's first state frame, `civvis_orders --resumed` with the run's own
//! genome, on adding this gene): the deck changes on all 4 frames where the
//! policy change was free and on none of the 24 where it cost 110-350 Gold.
//! Off, those 4 seated nothing; on, Skyscrapers took the seat of Natural
//! Philosophy (113834Z t129, 080428Z t151), Public Works (202809Z t153) and
//! Scripture (021751Z t185) under the pass's oldest-card order, which is why
//! the gene now chooses the seat as above. A wanted card that gives its seat
//! cannot take another wanted card's, so the card left out is always one the
//! portfolio ranks after Skyscrapers.

use super::diplo_wonder_claim::diplomatic_points;
use super::*;
use crate::ai::policy_deck::empire_reading;
#[allow(unused_imports)]
use crate::chipcheck::{ChipCmp as _, PlatMath as _};
use crate::shared_sort::SharedSort;

/// The card the gene seats: +15% Production toward every wonder.
pub(super) const DIPLO_WONDER_CARD: &str = "skyscrapers";

/// Turns left on the wonder below which the card is not worth a seat: the
/// swap would speed at most a turn of building.
pub(super) const DIPLO_WONDER_CARD_MIN_TURNS: f64 = 3.0;

impl AdvancedAi {
    /// The city building a Diplomatic Victory point wonder that the card would
    /// speed, with the wonder and its turns left: the most points, then the
    /// most turns left. `None` with the gene off, the Diplomatic victory off,
    /// the card neither held nor on offer, or no such head with
    /// [`DIPLO_WONDER_CARD_MIN_TURNS`] left.
    pub(super) fn diplo_wonder_card_city(&self, g: &Game, pid: usize) -> Option<(u32, Item, f64)> {
        if !self.diplo_wonder_takes_skyscrapers || !g.victory_conditions.diplomatic {
            return None;
        }
        let card = crate::name!("skyscrapers");
        if !g.rules.policies.contains_key(card)
            || (!g.players[pid].policies.contains(&card)
                && !g.available_policies(pid).contains(&card))
        {
            return None;
        }
        g.player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| {
                let item = g.cities.get(&cid)?.queue.first()?.clone();
                let points = diplomatic_points(g, &item);
                if points <= 0.0 {
                    return None;
                }
                let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
                    let left = g.item_cost_for_city(pid, cid, &item)
                        - g.item_invested_production(cid, &item);
                    left.max(0.0) / g.city_yields(cid).production.max(0.5)
                });
                (turns >= DIPLO_WONDER_CARD_MIN_TURNS).then_some((points, cid, item, turns))
            })
            .max_by(|a, b| {
                a.0.chip_cmp(&b.0)
                    .then(a.3.chip_cmp(&b.3))
                    .then(b.1.cmp(&a.1))
            })
            .map(|(_, cid, item, turns)| (cid, item, turns))
    }

    /// The card the strategic policy pass seats first this turn, journalled
    /// when it is not yet held. See the module.
    pub(super) fn diplo_wonder_card(&self, g: &Game, pid: usize) -> Option<&'static str> {
        let (cid, item, turns) = self.diplo_wonder_card_city(g, pid)?;
        if !g.players[pid]
            .policies
            .contains(&crate::name!("skyscrapers"))
        {
            let name = g.cities.get(&cid).map_or("", |city| city.name.as_str());
            think!(self.journal(), Policies, Decision,
                   "Skyscrapers for the {} in {name}", Self::plain_item(&item);
                   "diplo-wonder-takes-skyscrapers: {} Diplomatic Victory point(s), {turns:.0} \
                    turns left; +15% Production toward it ahead of the lane's portfolio",
                   diplomatic_points(g, &item));
        }
        Some(DIPLO_WONDER_CARD)
    }

    /// `replaceable` reordered: first the cards the lane's portfolio
    /// (`desired`) does not want, the one whose loss the deck's own reading
    /// ([`empire_reading`]) prices lowest first; then the wanted cards, the
    /// one the portfolio ranks last first, which is the card the portfolio
    /// would have left out had it named Skyscrapers first itself. Ties by
    /// name. The pass's ordinary order is the oldest card of the same type,
    /// which in the live replays gave up Natural Philosophy (+100% Campus
    /// adjacency) for the Statue. The board is put back as it was after each
    /// reading.
    pub(super) fn diplo_wonder_card_cheapest_first(
        &self,
        g: &mut Game,
        pid: usize,
        desired: &[&str],
        replaceable: &mut Vec<Name>,
    ) {
        if replaceable.len() < 2 {
            return;
        }
        let w = &self.base.w;
        let maintenance = self.base.maintenance_aware_deck;
        let income = self.base.deck_reads_player_income;
        let now = empire_reading(g, pid, w, maintenance, income);
        // (the wanted rank counted from the tail, or None for an unwanted
        // card; the reading's loss; the card)
        let mut priced: Vec<(Option<std::cmp::Reverse<usize>>, f64, Name)> = replaceable
            .iter()
            .map(|card| {
                let rank = desired
                    .iter()
                    .position(|wanted| *wanted == card.as_str())
                    .map(std::cmp::Reverse);
                let loss = if rank.is_none() {
                    g.players[pid].policies.remove(card);
                    g.board_written();
                    let without = empire_reading(g, pid, w, maintenance, income);
                    g.players[pid].policies.insert(*card);
                    g.board_written();
                    now - without
                } else {
                    0.0
                };
                (rank, loss, *card)
            })
            .collect();
        priced.sort_by_shared(|a, b| a.0.cmp(&b.0).then(a.1.chip_cmp(&b.1)).then(a.2.cmp(&b.2)));
        *replaceable = priced.into_iter().map(|(_, _, card)| card).collect();
    }
}

#[cfg(test)]
mod tests;
