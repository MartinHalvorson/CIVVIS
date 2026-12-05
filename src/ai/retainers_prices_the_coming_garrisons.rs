//! `retainers-prices-the-coming-garrisons`: the policy review prices
//! Retainers on the board its own garrisons will make.
//!
//! Retainers (`garrison_amenity`) gives +1 Amenity to a city that holds a
//! soldier. The deck prices every card as a counterfactual on the board as it
//! stands (`policy_deck::policy_card_score`), so Retainers is worth only the
//! short cities that already hold one. `retainers-garrison-the-short-cities`
//! walks an idle soldier into each short city, but only once the card is
//! slotted. Neither starts the other.
//!
//! Live T11 (2026-12-04/05, 84 games, Deity to Prince): from t60, 55-59% of
//! our city-turns stood Displeased or worse, at -10% to every yield and -15%
//! growth (`happiness_yield_mult` by level: 0, -10, -20, -30, -40), and 68%
//! of short cities were exactly ONE Amenity short. With Civil Service known,
//! Retainers was slotted in 137 of 637 sampled states, and 543 of 3,248
//! short city-samples (17%) held a soldier. The garrison gene's own journal
//! shows the walk happens whenever the card is in: 61 garrison lines in one
//! city alone.
//!
//! Under this gene, each review prices Retainers twice: on the real board,
//! and on a preview board where every short city with no soldier receives
//! the nearest eligible soldier (the garrison step's own test, not standing
//! in one of our cities) within the step's range. The card's score gains the
//! difference. Only at peace with every major, where the walk is free; a
//! board with no such pair adds nothing.
use super::policy_deck::empire_reading;
use super::retainers_garrison::RETAINERS_GARRISON_RANGE;
use super::{BasicAi, Weights};
use crate::game::Game;
use crate::name::Name;
use crate::think;
use crate::Pos;
use std::collections::BTreeSet;

/// The card this gene prices.
const RETAINERS: &str = "retainers";

impl BasicAi {
    /// Whether `pid` is at war with a living major.
    fn coming_garrisons_at_war(g: &Game, pid: usize) -> bool {
        g.players.iter().any(|other| {
            other.id != pid
                && other.alive
                && !other.is_minor
                && !other.is_barbarian
                && g.is_at_war(pid, other.id)
        })
    }

    /// The garrisons Retainers would draw: one `(soldier, city)` pair per
    /// short city that holds no soldier, the nearest eligible soldier within
    /// [`RETAINERS_GARRISON_RANGE`] that is not standing in one of our cities,
    /// each soldier used once, cities in id order.
    pub(super) fn coming_retainers_garrisons(g: &Game, pid: usize) -> Vec<(u32, u32)> {
        let city_ids = g.player_city_ids(pid);
        let short: Vec<u32> = city_ids
            .iter()
            .copied()
            .filter(|cid| {
                let city = &g.cities[cid];
                g.city_amenity_surplus(city) < 0 && !Self::city_holds_a_soldier(g, pid, city.pos)
            })
            .collect();
        if short.is_empty() {
            return Vec::new();
        }
        let city_tiles: BTreeSet<Pos> = city_ids.iter().map(|cid| g.cities[cid].pos).collect();
        let mut free: Vec<u32> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                let unit = &g.units[uid];
                Self::retainers_garrison_soldier(g, unit) && !city_tiles.contains(&unit.pos)
            })
            .collect();
        let mut pairs = Vec::new();
        for cid in short {
            let pos = g.cities[&cid].pos;
            let pick = free
                .iter()
                .copied()
                .filter(|uid| g.wdist(g.units[uid].pos, pos) <= RETAINERS_GARRISON_RANGE)
                .min_by_key(|uid| (g.wdist(g.units[uid].pos, pos), *uid));
            if let Some(uid) = pick {
                free.retain(|other| *other != uid);
                pairs.push((uid, cid));
            }
        }
        pairs
    }

    /// Retainers' counterfactual on `board`: the reading with the card less
    /// the reading without it. The deck is left as it was.
    fn retainers_gain(
        board: &mut Game,
        pid: usize,
        card: Name,
        w: &Weights,
        net_maintenance: bool,
        player_income: bool,
    ) -> f64 {
        let held = board.players[pid].policies.contains(&card);
        board.players[pid].policies.insert(card);
        board.board_written();
        let with = empire_reading(board, pid, w, net_maintenance, player_income);
        board.players[pid].policies.remove(&card);
        board.board_written();
        let without = empire_reading(board, pid, w, net_maintenance, player_income);
        if held {
            board.players[pid].policies.insert(card);
            board.board_written();
        }
        with - without
    }

    /// What the coming garrisons add to Retainers' score in this review:
    /// `Some((card, bonus))` when the gene is on, the garrison walk is on,
    /// Retainers is held or available, `pid` is at peace with every major,
    /// and the preview board prices the card above the real one. `None`
    /// otherwise, which leaves the review exactly as it was.
    pub(super) fn retainers_coming_garrison_bonus(
        &self,
        g: &Game,
        pid: usize,
        w: &Weights,
        net_maintenance: bool,
        player_income: bool,
    ) -> Option<(Name, f64)> {
        if !self.retainers_prices_the_coming_garrisons
            || !self.retainers_garrison_the_short_cities
            || self.minor
            || self.barb
        {
            return None;
        }
        let card = Name::new(RETAINERS);
        if !g.rules.policies.contains_key(&card) {
            return None;
        }
        if !g.players[pid].policies.contains(&card) && !g.available_policies(pid).contains(&card) {
            return None;
        }
        if Self::coming_garrisons_at_war(g, pid) {
            return None;
        }
        let coming = Self::coming_retainers_garrisons(g, pid);
        if coming.is_empty() {
            return None;
        }
        let mut real = g.clone();
        let now = Self::retainers_gain(&mut real, pid, card, w, net_maintenance, player_income);
        let mut preview = g.clone();
        for (uid, cid) in &coming {
            let pos = preview.cities[cid].pos;
            preview.relocate(*uid, pos);
        }
        preview.board_written();
        let coming_gain =
            Self::retainers_gain(&mut preview, pid, card, w, net_maintenance, player_income);
        let bonus = coming_gain - now;
        if bonus <= f64::EPSILON {
            return None;
        }
        think!(self.journal, Policies, Detail,
               "Retainers is priced with {} coming garrisons", coming.len();
               "retainers-prices-the-coming-garrisons: {} short cities have a soldier within {} \
                tiles; the card reads {coming_gain:.1} on the board they make against {now:.1} \
                now",
               coming.len(), RETAINERS_GARRISON_RANGE);
        Some((card, bonus))
    }
}

#[cfg(test)]
mod tests;
