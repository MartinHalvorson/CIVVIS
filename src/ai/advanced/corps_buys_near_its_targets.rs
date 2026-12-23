//! `corps-buys-near-its-targets`: a religious unit is bought in the city of
//! ours nearest the cities it is meant to convert.
//!
//! **Why (52 live Religion games that founded, 2026-12-14..22).** The buyer
//! tried our cities in the order they were founded and bought in the first
//! that could pay, so distance never counted. With two or more cities able to
//! sell the unit it was bought in the one nearest a target 13% to 47% of the
//! time. A Missionary started 16 tiles from its nearest target where another
//! city was 13; an Apostle started 17 away where another was 12, and for 46%
//! of Apostles another city was at least five tiles nearer. The walk is what
//! the corps spends its life on: the first spread comes a median of 9 turns
//! after a Missionary is bought and 15 to 17 after an Apostle, and about half
//! of the Apostles are killed or see the game end before doing anything.
//!
//! With the gene on, an offensive purchase tries the cities nearest first:
//! nearest to one of our own cities that needs its faith restored while there
//! is one, since the spreader goes there first, else to the nearest foreign
//! city the campaign still needs. A city with a hostile soldier near it comes
//! last. The distance is a straight line: a target across water counts as near
//! as one across land. While a rival faith holds a city of ours
//! `founder-defends-its-cities` keeps its own order, the Holy City first.
//!
//! What is bought, and when, does not change. Off, nothing changes.

use super::AdvancedAi;
use crate::game::Game;
use crate::Pos;

impl AdvancedAi {
    /// `cities` in the order an offensive religious purchase tries them.
    pub(super) fn corps_purchase_order(
        &self,
        g: &Game,
        pid: usize,
        religion: &str,
        offensive: bool,
        cities: Vec<u32>,
    ) -> Vec<u32> {
        if !self.corps_buys_near_its_targets
            || !offensive
            || cities.len() < 2
            || self.founder_defence_live(g, pid)
        {
            return cities;
        }
        let targets = self.corps_targets(g, pid, religion);
        let mut order: Vec<(bool, i32, usize, u32)> = Vec::with_capacity(cities.len());
        for (rank, cid) in cities.iter().enumerate() {
            let pos = g.cities[cid].pos;
            let Some(nearest) = targets.iter().map(|target| g.wdist(pos, *target)).min() else {
                return cities;
            };
            order.push((
                Self::repair_site_threatened(g, pid, pos),
                nearest,
                rank,
                *cid,
            ));
        }
        order.sort_unstable();
        order.into_iter().map(|(_, _, _, cid)| cid).collect()
    }

    /// Where a spreader bought now would be sent: our own cities that need
    /// the faith restored, else the foreign cities the campaign still needs.
    fn corps_targets(&self, g: &Game, pid: usize, religion: &str) -> Vec<Pos> {
        let home: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| &g.cities[&cid])
            .filter(|city| Self::city_needs_religious_support(g, pid, city, religion))
            .map(|city| city.pos)
            .collect();
        if !home.is_empty() {
            return home;
        }
        g.cities
            .values()
            .filter(|city| {
                city.owner != pid
                    && g.city_religion(city) != Some(religion)
                    && self.religion_target_war_allowed(g, pid, city.owner, religion)
                    && self.religion_campaign_needs_city(g, pid, city, religion)
            })
            .map(|city| city.pos)
            .collect()
    }
}

#[cfg(test)]
mod tests;
