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
//!   follow us yet, where the order was the Holy City first or by number;
//! - until the first Temple stands, the Missionary cap grows with the cities
//!   still owed and reads the public city totals for the ones we have not seen,
//!   as the Apostle cap does. The Religion seat of Series 5 Game 7
//!   (`rhai5-ffa-20261230T043713Z`) saw 13 of about 95 rival cities at turn 60,
//!   so its cap stood at 4 or 5: it held 4 Missionaries from turn 58 to 63 and
//!   bought none while its bank grew from 311 Faith to 603, with a Missionary
//!   near 105 and no Temple to buy an Apostle. With a Temple the same Faith is
//!   worth more in Apostles.
//!
//! Over 320 paired games of that table the seat won 23.1% against 18.4%
//! (z 2.0) and our five seats together 38.1% against 33.1% (z 1.9).
//!
//! Every other board keeps the older order.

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

    /// How many cities of other majors do not follow our faith yet, the unseen
    /// ones by the public totals. None where these rules are not played, or once
    /// a Temple of ours can sell Apostles.
    pub(super) fn cities_owed_out_of_sight(&self, g: &Game, pid: usize) -> usize {
        if self.active_victory_target(g) == Some(VictoryTarget::Religion)
            && self.large_no_barbarians_planning_game(g)
            && !g
                .player_city_ids(pid)
                .iter()
                .any(|cid| Self::city_holds_family(g, &g.cities[cid], "temple"))
        {
            Self::unconverted_major_cities(g, pid)
        } else {
            0
        }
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
        cities.sort_by_cached_key(|cid| {
            let from = g.cities[cid].pos;
            owed.iter().map(|to| g.wdist(from, *to)).min().unwrap_or(0)
        });
    }
}

#[cfg(test)]
mod tests;
