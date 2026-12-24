//! `camp-tile-buyout-2`: buy out a Barbarian Outpost for what it really costs.
//!
//! Version 1 (`advanced/camp_buyout.rs`) was written on the belief that an
//! outpost stays when its plot is bought, so it treats the plot as a surplus
//! purchase: the shopping reserve plus 200 Gold must be left over, which for
//! two cities is about 600 Gold to buy a 50-Gold plot, and a soldier must be
//! near to do the clearing.
//!
//! A purchase does clear it. In 600 live games 9 of 9 bought plots lost their
//! outpost that turn and paid its reward, 30 Gold at Deity and 50 at Prince.
//!
//! **What it leaves on the table.** In the same games 165 outposts touched our
//! land, in 142 games, from a median turn 57. They stood there a median 12
//! turns with 1.5 Barbarians within two tiles, and 151 of them on a turn when
//! we held 50 Gold or more.
//!
//! **What it does.** The plot is bought when being rid of the outpost is worth
//! more than its price less the reward. No soldier is asked for, and the bank
//! keeps only [`DEFICIT_TURNS`] turns of a deficit and the Gold other rules
//! hold for upgrades. An empty outpost with a soldier of ours beside it is
//! left for the soldier, who takes it free. At most one a turn. Off, nothing
//! changes.

use super::camp_buyout::{CAMP_PARTY_CAP, CAMP_PARTY_RADIUS, CAMP_PARTY_UNIT};
use super::camp_buyout::{CAMP_RING_SHARE, CAMP_STANDING_COST};
use super::AdvancedAi;
use crate::game::{Action, Game};
use crate::think;
use crate::Pos;

/// Turns of a Gold deficit a purchase leaves in the bank.
pub(super) const DEFICIT_TURNS: f64 = 5.0;

impl AdvancedAi {
    /// What being rid of the outpost at `pos` is worth to `city` in Gold, on
    /// version 1's scale. `None` when we cannot see it, or when a soldier of
    /// ours beside it can walk in.
    fn outpost_nuisance(&self, g: &Game, pid: usize, city: u32, pos: Pos) -> Option<f64> {
        let ring = g.wdist(g.cities.get(&city)?.pos, pos);
        let share = *CAMP_RING_SHARE.get(usize::try_from(ring).ok()?.checked_sub(1)?)?;
        let visible = g.player_vision_frame(pid);
        if !g.sees(&visible, pos) {
            return None;
        }
        let (mut party, mut held, mut soldier) = (0, false, false);
        for unit in g.units.values() {
            let away = g.wdist(unit.pos, pos);
            if Some(unit.owner) == g.barb_pid {
                if away <= CAMP_PARTY_RADIUS && g.sees(&visible, unit.pos) {
                    party += 1;
                    held |= away == 0;
                }
            } else if unit.owner == pid && away <= 1 {
                let spec = &g.rules.units[unit.kind];
                soldier |= spec.class == "military" && spec.promotion_class != "recon";
            }
        }
        if soldier && !held {
            return None;
        }
        Some(CAMP_STANDING_COST * share + party.min(CAMP_PARTY_CAP) as f64 * CAMP_PARTY_UNIT)
    }

    /// Buy out the outpost worth the most over its real price, if any is.
    pub(super) fn camp_tile_buyout_2_purchase(&self, g: &mut Game, pid: usize) -> bool {
        if g.barb_camps.is_empty() {
            return false;
        }
        let bank = g.players[pid].gold;
        let deficit = (-g.players[pid].gold_per_turn).max(0.0);
        let floor = self.purchase_upkeep_floor(g, pid, DEFICIT_TURNS * deficit);
        let reward = g.outpost_reward(pid);
        let camps: Vec<Pos> = g.barb_camps.keys().copied().collect();
        let mut best: Option<(f64, f64, u32, Pos)> = None;
        for city in g.player_city_ids(pid) {
            for &pos in &camps {
                let Some(cost) = g.plot_purchase_cost(pid, city, pos) else {
                    continue;
                };
                let price = cost - reward;
                if bank < cost || bank - price < floor {
                    continue;
                }
                let Some(nuisance) = self.outpost_nuisance(g, pid, city, pos) else {
                    continue;
                };
                let margin = nuisance - price;
                if margin > 0.0
                    && best.is_none_or(|(most, _, from, at)| (margin, pos, city) > (most, at, from))
                {
                    best = Some((margin, cost, city, pos));
                }
            }
        }
        let Some((_, cost, city, pos)) = best else {
            return false;
        };
        if g.apply(pid, &Action::BuyPlot { city, pos, cost }).is_err() {
            return false;
        }
        if self.journal().wants(crate::reasoning::Level::Decision) {
            let name = g.cities[&city].name.clone();
            think!(self.journal(), Economy, Decision,
                "Buying out a Barbarian Outpost beside {name}";
                "{cost:.0} Gold for the hex at {pos:?}, and the outpost pays {reward:.0} back");
        }
        true
    }
}
