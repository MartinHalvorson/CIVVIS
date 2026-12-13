//! Inside `settle-sooner`: a raid asks a city whose Settler is due for one
//! local body, not four.
//!
//! `garrison-under-fire` lets [`BasicAi::barbarian_defense_gap`] ask a city
//! for one local body a raider, up to four, through the Ancient and Classical
//! eras, and says of that demand that it "recedes with the raiders". Beside a
//! standing barbarian camp the raiders do not recede, and the demand is
//! answered ahead of the Settler step for as long as the camp stands.
//!
//! **Why (the owner's hot seat game replayed from its turn-10 save,
//! `settle-check-foge_10x-20261204T1430Z`, Macedon, 2026-12-04).** A camp
//! stood five tiles from Pella from turn 18 to the end of the recording on
//! turn 45. Twenty-one barbarian units were first seen between turns 22 and
//! 45, four to seven of them within eight tiles of Pella and of Dion on every
//! third turn read. Pella started a Warrior on turns 24, 26, 39 and 41 and
//! Dion one on turn 42, each beside the journal line "Settler held in Pella |
//! outranked by warrior earlier in the build order; 2 cities and 0 settlers
//! against a target of 10.0", with three to six soldiers standing for two
//! cities. Four of those Warriors were lost. No Settler was trained after
//! turn 15, and the seat ended turn 45 with two cities; Egypt, with no camp
//! near it, held four by turn 30. The recorded boards replayed through the
//! same decider with `garrison-under-fire` withheld pick a Builder on turn 24
//! and the Settler on turn 27.
//!
//! **The rule.** While this city would train a Settler now (every gate of
//! [`BasicAi::settler_due`] and a practical site), or has one at the head of
//! its queue, the raid asks it for [`RAID_BODIES_BESIDE_A_DUE_SETTLER`] local
//! body. The first body and the first shooter (`early_local_shooter_item`)
//! are still answered ahead of the Settler. With a Settler already walking
//! the city is not due another, and the raid asks for its four again.
//!
//! **Measured (2026-12-04).** Five majors under the hot seat's genes, fog
//! honest, Online speed, each seat paired with itself on the same map.
//!
//! - Two bodies against four (the first form of this rule, #6654), 256 maps,
//!   50 turns: the second city 0.55 turns sooner, the third 0.89; 0.09 more
//!   cities and 0.22 more people a seat at turn 50; military power 9.6 lower
//!   of 145.
//! - One body against two, 128 of those maps, 50 turns: the second city 0.20
//!   turns sooner again and the third 0.98; military power 4.7 lower of 138.
//!   Three bodies settled later than two, and four later than three.
//! - One body against two over 100 turns, on 128 maps none of the above had
//!   seen: the third city 0.97 turns sooner, 0.14 more cities and 0.65 more
//!   people a seat at turn 100 (each interval over maps clear of zero);
//!   military power 1.4 lower of 532 and score 2.0 higher of 306, neither
//!   clear of zero.
//!
//! Off (every controller but the hot seat's, which arms `settle-sooner`),
//! [`BasicAi::raid_body_ceiling`] answers [`RAID_BODIES`] before reading
//! anything.

use super::*;

/// Local bodies `garrison-under-fire` lets a raid ask of one city.
pub(super) const RAID_BODIES: usize = 4;

/// Local bodies a raid asks of a city whose Settler is due or in its queue.
pub(super) const RAID_BODIES_BESIDE_A_DUE_SETTLER: usize = 1;

impl BasicAi {
    /// The most local bodies a raid of `raiders` asks of `cid` under
    /// `garrison-under-fire`. See the module.
    pub(super) fn raid_body_ceiling(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        raiders: usize,
    ) -> usize {
        if !self.raid_yields_to_a_due_settler || raiders <= RAID_BODIES_BESIDE_A_DUE_SETTLER {
            return RAID_BODIES;
        }
        let is_settler = |item: &Item| matches!(item, Item::Unit { unit } if unit == "settler");
        let Some(city) = g.cities.get(&cid).filter(|city| city.owner == pid) else {
            return RAID_BODIES;
        };
        if city.queue.first().is_some_and(is_settler) {
            return RAID_BODIES_BESIDE_A_DUE_SETTLER;
        }
        // Counted as the production pass counts them: every Settler in the
        // field and every one at the head of a queue.
        let city_ids = g.player_city_ids(pid);
        let walking = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| g.units[uid].kind == "settler")
            .count();
        let queued = city_ids
            .iter()
            .filter(|other| g.cities[*other].queue.first().is_some_and(is_settler))
            .count();
        if self.settler_due(g, pid, cid, city_ids.len(), walking + queued)
            && self.has_practical_settle_site(g, pid)
        {
            RAID_BODIES_BESIDE_A_DUE_SETTLER
        } else {
            RAID_BODIES
        }
    }
}

#[cfg(test)]
mod tests;
