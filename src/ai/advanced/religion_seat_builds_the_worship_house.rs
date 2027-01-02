//! `religion-seat-builds-the-worship-house`: a Religion-target founder buys
//! the worship building its religion unlocks before the corps spends the
//! turn's Faith, first in the city the corps buys its units from.
//!
//! **Why (live Emperor-Deity Religious seats, 2026-12-11..13).** Twelve
//! six-player games at Emperor and above on the Religious lane: 5 won, 7 lost
//! to a rival's Science victory. Faith a turn at t120 was a median 211 in the
//! wins and 72 in the losses, with 8 and 7 Holy Sites. Every seat founded on
//! the same beliefs and added the Mosque by an Apostle's Evangelize Belief.
//!
//! | | belief added | first Mosque | Mosques bought in the 25 turns after |
//! |---|---|---|---|
//! | 5 wins | t80-t85 | t91-t101 | 3-5 each |
//! | 4 losses (181948Z, 034614Z, 060135Z, 201353Z) | t100-t118 | t127-t146 | none |
//!
//! In those 25 turns the four losses bought 12-17 Missionaries, Apostles,
//! Gurus and Inquisitors each, and no Mosque. At 25 turns after the belief
//! each held 4-5 Temples and no Mosque, while Mosques stood for sale at 190
//! Faith (Online) beside banks of 197-598.
//!
//! Two things keep the Mosque unbought:
//! - `faith_building_spending`, the only buyer of a worship building, needs
//!   the bank to clear its price plus the lane's 180 Faith, the Apostle
//!   corps' reserve (one Apostle, 220 Faith live) and the Inquisition's:
//!   around 590 Faith;
//! - the corps' own purchases (`religious_spending_with_reserve`) run before
//!   it in the purchase pass and spend each bank down to 80 Faith, so 590
//!   never stands in it.
//!
//! The queue cannot take it instead: our rules mark every worship building
//! `purchase_only`, so no production path exists in the model or, through
//! `can_produce`, on a live board.
//!
//! A worship building pays +3 Faith (the Synagogue +5), and every Missionary
//! and Apostle bought in its city carries one more charge
//! (`religious_unit_spread_charges`): four instead of three, a third more
//! conversions for the same Faith. The corps buys in
//! `founder_purchase_order`, the Holy City first when the founder's defence
//! is live and otherwise the empire's first city, so nearly every unit comes
//! from one city.
//!
//! **What the gene does.** In the purchase pass, before the religious
//! spending and under the gates of `religion-seat-builds-holy-sites` (the
//! Religion target, a founded religion, past the opening book, that gene on),
//! once every Holy Site city of ours following our religion holds its Temple,
//! the cities of `founder_purchase_order` that follow our religion and hold a
//! Holy Site and a Temple are read in order:
//! - the first of them is the corps' purchase city. It buys its worship
//!   building as soon as the bank covers the price and the Inquisition's
//!   reserve; the Apostle reserve does not apply, since that Apostle would
//!   carry one charge fewer bought there without it;
//! - every later one buys its worship building only when the bank also
//!   covers the corps' Apostle reserve, so it never delays the Apostle the
//!   corps is saving for.
//!
//! A city that already holds the building, is the plan's threatened city or
//! was attacked within four turns is passed over. One purchase a turn. A seat
//! whose religion has no Worship belief buys nothing. Off, nothing changes.
//! Journal: "religion-seat-builds-the-worship-house:".

use super::*;

impl AdvancedAi {
    /// The worship building one of `pid`'s religion beliefs unlocks: the
    /// first by name if more than one does. `None` without a Worship belief.
    pub(super) fn our_worship_building(g: &Game, pid: usize) -> Option<Name> {
        let beliefs = &g.players[pid].religion_beliefs;
        g.rules
            .buildings
            .iter()
            .filter(|(_, spec)| {
                spec.worship_belief
                    .as_ref()
                    .is_some_and(|belief| beliefs.contains(belief))
            })
            .map(|(name, _)| *name)
            .min()
    }

    /// The worship-building purchase, one a turn, ahead of the corps' unit
    /// purchases. True when it bought. Exact no-op with the gene off. See the
    /// module.
    pub(super) fn religion_seat_buys_the_worship_house(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        let bbg_auto = g.base_ruleset.uses_bbg() && self.plays_planning_rules();
        let explicit =
            self.religion_seat_builds_the_worship_house && self.religion_seat_builds_holy_sites;
        if !(explicit || bbg_auto)
            || self.base.book_pos < 4
            || self.active_victory_target(g) != Some(VictoryTarget::Religion)
        {
            return false;
        }
        let Some(religion) = g.players[pid].religion.clone() else {
            return false;
        };
        let Some(house) = Self::our_worship_building(g, pid) else {
            return false;
        };
        let ours = |g: &Game, cid: u32| {
            let city = &g.cities[&cid];
            g.city_religion(city) == Some(religion.as_str())
                && g.city_has_district_family(city, crate::name!("holy_site"))
        };
        let mut order = self.founder_purchase_order(g, pid);
        let fast_bbg_mosques = super::exp_wave1::exp_on(super::exp_wave1::REL_MOSQ)
            && g.base_ruleset.uses_bbg()
            && house == crate::name!("mosque");
        if fast_bbg_mosques {
            self.buy_spreaders_beside_the_work(g, pid, &religion, &mut order);
        }
        // Under BBG 7.5.1, Mosque grants +2 extra spread charges on every
        // Missionary and Apostle plus a free Missionary. Buy it in the corps'
        // lead purchase city as soon as that city holds a Temple instead of
        // waiting for every outlying Holy Site city to finish a Temple first.
        let bbg_mosque = bbg_auto && house == crate::name!("mosque");
        // An owed Temple comes first: `religion-seat-builds-holy-sites` buys
        // or queues it later this turn.
        if !bbg_mosque
            && order
                .iter()
                .any(|cid| ours(g, *cid) && !Self::city_holds_family(g, &g.cities[cid], "temple"))
        {
            return false;
        }
        let inquisition = self.inquisition_faith_reserve(g, pid);
        let corps = self.religion_seat_apostle_reserve(g, pid);
        let mut lead = true;
        for cid in order {
            if !ours(g, cid) {
                continue;
            }
            let first = std::mem::replace(&mut lead, false);
            let city = &g.cities[&cid];
            if !Self::city_holds_family(g, city, "temple")
                || city.buildings.contains(&house)
                || plan.threatened_city == Some(cid)
                || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
            {
                continue;
            }
            let Some(cost) = g.building_faith_purchase_cost(pid, cid, house.as_str()) else {
                continue;
            };
            let reserve = if first || fast_bbg_mosques {
                inquisition
            } else {
                corps + inquisition
            };
            let faith = g.players[pid].faith;
            if faith + f64::EPSILON < cost + reserve {
                continue;
            }
            if g.apply(
                pid,
                &Action::BuyBuilding {
                    city: cid,
                    building: house,
                    currency: "faith".to_string(),
                },
            )
            .is_ok()
            {
                think!(self.journal(), Faith, Decision,
                "{} buys its {}", g.cities[&cid].name, house;
                "religion-seat-builds-the-worship-house: {:.0} Faith clears its price of {:.0} and a reserve of {:.0}; {}",
                faith, cost, reserve,
                if first {
                    "the corps buys its units here, and each now carries one more charge"
                } else {
                    "the corps' Apostle reserve stays banked"
                });
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests;
