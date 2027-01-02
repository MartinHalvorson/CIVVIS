//! At the ten-player table a Religion seat's spreaders set out sooner, from
//! nearer, and over any ground.
//!
//! **Why (Series 5, Prince, 5 of our seats v 5 RHAI, Large Pangaea).** Nine
//! rivals must follow our faith, and most live a continent away. Over 20 games
//! of that table simulated on 2026-12-29, 80-87% of the unit-turns of a
//! Missionary or Apostle went on walking, 7-9% on a spread, and a spreader's
//! first charge landed 16 turns after it was bought and 22 tiles away. 120 of
//! the 366 charges bought were still on the road when the game ended. In the
//! four filmed games it was 10-12 turns and 18-23 tiles.
//!
//! **What changes on a large No-Barbarians planning board**, for a seat on the
//! Religion objective:
//! - Missionary Zeal (terrain and features do not slow a religious unit) comes
//!   before Holy Order (30% off their price) when an Apostle adds a belief;
//! - Missionaries below their cap are bought while the bank is short of an
//!   Apostle. Both carry three charges and a Missionary costs about 105 Faith to
//!   an Apostle's 280 (Online, turn 60);
//! - a spreader is bought in the city nearest a rival's city that does not
//!   follow us yet, where the order was the Holy City first or by number.
//!
//! Over 320 paired games of that table the seat won 23.1% against 18.4%
//! (z 2.0) and our five seats together 38.1% against 33.1% (z 1.9).
//!
//! Tried and left out (#13564): with one or two rivals still to convert, buy
//! past the won rivals whose majority has a city to spare. On 300 fresh maps it
//! changed the order on 133, and CIVVIS won 118 against 120 without it.
//!
//! Every other board keeps the older order.
//!
//! **Tried and taken out (#12904, 2026-12-30): the Missionary cap counting the
//! cities we have not seen.** It let a seat buy more Missionaries out of the
//! same Faith its Apostles need. Over 600 paired games of that table the five
//! seats won 37.5% with it and 37.7% without, and the Religion seat's score
//! against the best rival's fell 1.0 point (z -1.7); over 480 against a stronger
//! field, 31.9% against 32.3% and 2.1 points (z -2.5). Keeping it only until the
//! first Temple won no more (36.2%). The simulated seats plan on what they have
//! seen, as a live one does (10.5 rival cities known at turn 60 against 12.2),
//! so these games do price it.

use super::*;

impl AdvancedAi {
    /// Whether an Apostle takes `belief` before Holy Order.
    pub(super) fn zeal_before_holy_order(&self, g: &Game, belief: &str) -> bool {
        belief == "missionary_zeal" && self.large_no_barbarians_planning_game(g)
    }

    /// Whether a Missionary may be bought out of an Apostle's savings.
    pub(super) fn missionaries_outrank_the_apostle_fund(
        &self,
        g: &Game,
        missionaries: usize,
        cap: usize,
    ) -> bool {
        missionaries < cap && self.large_no_barbarians_planning_game(g)
    }

    /// Order the purchase `cities` by their distance to the nearest city of
    /// another major that does not follow `faith`. Ties keep the older order.
    pub(super) fn buy_spreaders_beside_the_work(
        &self,
        g: &Game,
        pid: usize,
        faith: &str,
        cities: &mut [u32],
    ) {
        if cities.len() < 2 || !self.large_no_barbarians_planning_game(g) {
            return;
        }
        let owed: Vec<Pos> = g
            .cities
            .values()
            .filter(|city| {
                let owner = &g.players[city.owner];
                city.owner != pid
                    && owner.alive
                    && owner.is_major()
                    && !g.same_team(pid, city.owner)
                    && g.city_religion(city) != Some(faith)
            })
            .map(|city| city.pos)
            .collect();
        let prefer_mosque = super::exp_wave1::exp_on(super::exp_wave1::REL_MOSQ);
        cities.sort_by_cached_key(|cid| {
            let city = &g.cities[cid];
            let dist = owed.iter().map(|to| g.wdist(city.pos, *to)).min().unwrap_or(0);
            if prefer_mosque {
                let extra: i32 = city
                    .buildings
                    .iter()
                    .filter_map(|b| g.rules.buildings.get(b))
                    .map(|spec| {
                        spec.effects
                            .get("religious_unit_spread_charges")
                            .copied()
                            .unwrap_or(0.0) as i32
                    })
                    .sum();
                // Under BBG Mosque gives +2 charges (+67% value); worth walking up to ~18 extra tiles.
                dist.saturating_sub(extra * 10)
            } else {
                dist
            }
        });
    }
}

#[cfg(test)]
mod tests;
