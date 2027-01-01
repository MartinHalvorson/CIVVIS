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
//!   follow us yet (and, at endgame match point with only one or two
//!   unconverted majors remaining, buffered `>= half + 2` already-converted
//!   neighbours step aside so purchases spawn beside the remaining holdouts and
//!   thin majorities), where the older order was the Holy City first or by
//!   number.
//!
//! Over 320 paired games of that table the seat won 23.1% against 18.4%
//! (z 2.0) and our five seats together 38.1% against 33.1% (z 1.9).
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

    /// Whether already-converted `owner` holds a buffered majority (`>= total / 2 + 2`)
    /// so its remaining minority cities need not draw match-point spreader purchases
    /// away from the final unconverted holdouts. Thin (`half + 1`) majorities stay
    /// in the purchase target set.
    fn converted_rival_has_buffered_majority(&self, g: &Game, owner: usize, faith: &str) -> bool {
        if !self.religion_campaign_releases_civ(g, owner, faith) {
            return false;
        }
        let (mut known_count, mut held) = (0usize, 0usize);
        for city in g.cities.values().filter(|city| city.owner == owner) {
            known_count += 1;
            held += usize::from(g.city_religion(city) == Some(faith));
        }
        let total = g
            .observed_public_empire_stats
            .get(&owner)
            .and_then(|stats| stats.city_count)
            .map_or(known_count, |public| public.max(known_count));
        held >= total / 2 + 2
    }

    /// Order the purchase `cities` by their distance to the nearest city of
    /// another major that does not follow `faith`. At Religious Victory match
    /// point (`1..=2` unconverted living non-team majors remaining), already-won
    /// rivals with a buffered majority (`>= total / 2 + 2`) step aside for
    /// unconverted holdouts and thin majorities. Ties keep the older order.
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
        let all_owed: Vec<Pos> = g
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
        let unconverted_majors = g
            .players
            .iter()
            .filter(|rival| {
                rival.id != pid
                    && rival.alive
                    && rival.is_major()
                    && !g.same_team(pid, rival.id)
                    && !self.religion_campaign_releases_civ(g, rival.id, faith)
            })
            .count();
        let owed = if (1..=2).contains(&unconverted_majors) {
            let mut buffered_mask = 0u64;
            let mut checked_mask = 0u64;
            let mut is_buffered = |owner: usize| {
                let Some(bit) = 1u64.checked_shl(owner as u32) else {
                    return self.converted_rival_has_buffered_majority(g, owner, faith);
                };
                if checked_mask & bit == 0 {
                    checked_mask |= bit;
                    if self.converted_rival_has_buffered_majority(g, owner, faith) {
                        buffered_mask |= bit;
                    }
                }
                buffered_mask & bit != 0
            };
            let mut unbuffered_owed = Vec::new();
            let mut holdout_front = Vec::new();
            for city in g.cities.values() {
                let owner = &g.players[city.owner];
                if city.owner == pid
                    || !owner.alive
                    || !owner.is_major()
                    || g.same_team(pid, city.owner)
                {
                    continue;
                }
                if g.city_religion(city) != Some(faith) {
                    if !is_buffered(city.owner) {
                        unbuffered_owed.push(city.pos);
                    }
                } else if !self.religion_campaign_releases_civ(g, city.owner, faith) {
                    holdout_front.push(city.pos);
                }
            }
            if !unbuffered_owed.is_empty() {
                unbuffered_owed
            } else if !holdout_front.is_empty() {
                holdout_front
            } else {
                all_owed
            }
        } else {
            all_owed
        };
        cities.sort_by_cached_key(|cid| {
            let from = g.cities[cid].pos;
            owed.iter().map(|to| g.wdist(from, *to)).min().unwrap_or(0)
        });
    }
}

#[cfg(test)]
mod tests;
