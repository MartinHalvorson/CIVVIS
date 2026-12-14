//! `faith-bank-founds-the-plaza` (opt-in): a seat on a Conquest or Recovery
//! plan with a stranded Faith bank and no Government Plaza puts the Plaza at
//! the head of a queue, so `faith-bank-raises-the-chapel` has a Plaza to
//! raise the Grand Master's Chapel in.
//!
//! **The finding (live T11/T12 Emperor to Deity, 2026-12-12/13, 25
//! Domination games).**
//! - No seat built the Grand Master's Chapel, the only building that puts
//!   land soldiers on the host's Faith menu (#6817: none in 30 games without
//!   it, Theocracy included).
//! - 12 seats spent turns at war with 600+ Faith banked and no Chapel, with
//!   peaks of 1,122 to 7,351 Faith. By then every Great Person class read
//!   exhausted, and most of these seats had founded their own religion, so
//!   `idle-faith-patronage` (no religion only) could not spend the bank.
//! - 6 of the 12 never held a Plaza on those turns: `civvis-t12-20261213T032135Z`
//!   (2,919 Faith), `045915Z` (2,011), `125402Z` (5,221), `143120Z` (1,782),
//!   `155633Z` (788) and `195501Z` (3,518). `faith-bank-raises-the-chapel`
//!   claims only the next building of a standing Plaza, and the Plaza's own
//!   reservation (`reserve_government_plaza`) takes only an idle,
//!   unthreatened queue and is skipped while a war holds the claims, which in
//!   a duel is most of the game.
//!
//! **The gene.** On a Conquest or Recovery plan, with at least
//! [`CHAPEL_FAITH_BANK`] Faith banked, no soldier on the Faith menu
//! (`faith_buys_a_soldier`) and no Plaza standing or first in any queue
//! (`plaza_absent`), the original capital puts the Plaza (on the site
//! `plaza_site_item` picks) at the head of its queue; when the capital cannot,
//! the city that produces most and can. The head it displaces keeps its
//! progress. Each city waits under the Chapel claim's own tests: a quote over
//! [`CHAPEL_MAX_STANDARD_TURNS`], a wonder at the head, a head that finishes
//! this turn, or a soldier at the head of a city attacked this turn or last.
//! The claimed Plaza then holds its queue through routine rescoring and the
//! upkeep wait while half the bank is still banked (through
//! `chapel_claim_holds`). Off, nothing changes.
//!
//! Journal: "faith-bank-founds-the-plaza:".

use super::faith_bank_raises_the_chapel::{CHAPEL_FAITH_BANK, CHAPEL_MAX_STANDARD_TURNS};
use super::*;

impl AdvancedAi {
    /// Whether the plan spends Faith on soldiers and the bank and the board
    /// call for the Plaza: the gene, a Conquest or Recovery plan, at least
    /// `bank` Faith, and no soldier already on the Faith menu.
    fn faith_plaza_wanted(&self, g: &Game, pid: usize, plan: &StrategicPlan, bank: f64) -> bool {
        self.faith_bank_founds_the_plaza
            && !self.base.minor
            && !self.base.barb
            && matches!(
                plan.strategy,
                GrandStrategy::Conquest | GrandStrategy::Recovery
            )
            && g.players[pid].faith >= bank
            && !self.faith_buys_a_soldier(g, pid)
    }

    /// The Plaza `faith-bank-founds-the-plaza` would put at the head of a
    /// queue this turn: its city, the item and its turns. `None` with the gene
    /// off, or with a Plaza standing or first in a queue.
    pub(super) fn faith_plaza_claim(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<(u32, Item, f64)> {
        if !self.faith_plaza_wanted(g, pid, plan, CHAPEL_FAITH_BANK)
            || !BasicAi::plaza_absent(g, pid)
        {
            return None;
        }
        let cities = g.player_city_ids(pid);
        let capital = cities.iter().copied().find(|cid| {
            let city = &g.cities[cid];
            city.is_capital && city.original_owner == pid
        });
        let fit = |cid: u32| -> Option<(u32, Item, f64)> {
            let item = BasicAi::plaza_site_item(g, pid, cid)?;
            let city = &g.cities[&cid];
            let production = g.city_yields(cid).production;
            let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
                let remaining =
                    g.item_cost_for_city(pid, cid, &item) - g.item_invested_production(cid, &item);
                remaining.max(0.0) / production.max(0.5)
            });
            if !turns.is_finite() || turns > g.standard_duration(CHAPEL_MAX_STANDARD_TURNS) as f64 {
                return None;
            }
            if let Some(head) = city.queue.first() {
                let wonder = matches!(head, Item::Wonder { .. })
                    || matches!(head, Item::Building { building }
                        if g.rules.buildings[building].wonder);
                let finishing = city.production + production + f64::EPSILON
                    >= g.item_cost_for_city(pid, cid, head);
                let soldier = matches!(head, Item::Unit { unit }
                    if g.rules.units[unit].class == "military");
                let attacked =
                    city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 1;
                if wonder || finishing || (soldier && attacked) {
                    return None;
                }
            }
            Some((cid, item, turns))
        };
        capital.and_then(fit).or_else(|| {
            cities
                .iter()
                .copied()
                .filter(|cid| Some(*cid) != capital)
                .filter_map(|cid| fit(cid).map(|claim| (g.city_yields(cid).production, claim)))
                .max_by(|a, b| a.0.total_cmp(&b.0).then((b.1).0.cmp(&(a.1).0)))
                .map(|(_, claim)| claim)
        })
    }

    /// Whether the queue head `item` of `cid` is a Government Plaza this gene
    /// still wants: a Plaza district, on a Conquest or Recovery plan, with no
    /// soldier on the Faith menu and at least half the claim's bank still
    /// banked. Read through `chapel_claim_holds`, so routine rescoring and the
    /// upkeep wait leave such a head alone. Always false with the gene off.
    pub(super) fn faith_plaza_claim_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        // The production valuation asks this of every item, so the item's
        // kind is read first.
        let Item::District { district, .. } = item else {
            return false;
        };
        g.cities.get(&cid).is_some_and(|city| city.owner == pid)
            && g.district_family(*district) == "government_plaza"
            && self.faith_plaza_wanted(g, pid, plan, CHAPEL_FAITH_BANK / 2.0)
    }

    /// `faith-bank-founds-the-plaza`: put the claim at the head of its city's
    /// queue and journal it. A no-op with the gene off.
    pub(super) fn claim_queue_for_the_faith_plaza(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        let Some((cid, item, turns)) = self.faith_plaza_claim(g, pid, plan) else {
            return;
        };
        let before = g.cities[&cid].queue.first().cloned();
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: item.clone(),
            },
        )
        .is_err()
        {
            return;
        }
        let city = &g.cities[&cid];
        let displaced = before.as_ref().map_or_else(
            || "an idle queue".to_string(),
            |head| format!("{} (it keeps its progress)", Self::plain_item(head)),
        );
        think!(self.journal(), Economy, Decision,
               "{} founds the Government Plaza for the Faith bank", city.name;
               "faith-bank-founds-the-plaza: {:.0} Faith banked, no soldier on the Faith purchase list and no Plaza for the Grand Master's Chapel; {:.1} turns, ahead of {displaced}",
               g.players[pid].faith, turns;
               city.pos);
    }
}

#[cfg(test)]
mod tests;
