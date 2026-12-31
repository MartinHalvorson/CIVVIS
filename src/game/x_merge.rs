//! EXPERIMENT, never merged: what one of our seats is worth with a neighbour's cities.
//!
//! The arm is the last turn of the game, so that every arm plays the same maps:
//! - 250: nothing.
//! - 251: at turn 60 the larger of the two nearest seats of ours gets the other's cities.
//! - 252: the same for two pairs of our seats.
//! - 253: at turn 100 our largest seat gets the cities of the nearest rival.
//! - 254: from turn 90 a founder of ours knows where every city of every major stands.
//! - 255: a founder's corps keeps three times the charges for known cities before it searches
//!   (`ai/advanced/religion_seat_charts_the_rivals.rs`).
//!
//! The one who loses its cities keeps its capital. A seat that founded a religion takes no
//! part. "Ours" are the seats without the rivals' bonuses (`handicap_exempt`).

use super::*;

impl Game {
    pub(super) fn x_merge(&mut self) {
        if self.turn == 60 {
            let ours: Vec<usize> = self.handicap_exempt.iter().copied().collect();
            for pid in ours {
                if self.x_draws_every_eureka(pid) {
                    self.x_every_eureka(pid);
                }
            }
        }
        if self.max_turns == 254 && self.turn >= 90 {
            self.x_founders_know_the_map();
        }
        let pairs = match (self.max_turns, self.turn) {
            (251, 60) => 1,
            (252, 60) => 2,
            (253, 100) => 0,
            _ => return,
        };
        let mut ours: Vec<usize> = self
            .handicap_exempt
            .iter()
            .copied()
            .filter(|&pid| self.players[pid].alive && self.players[pid].religion.is_none())
            .collect();
        if pairs == 0 {
            let Some(&taker) = ours.iter().max_by_key(|&&pid| self.x_people(pid)) else {
                return;
            };
            let rival = (0..self.players.len())
                .filter(|&pid| self.players[pid].alive && self.players[pid].is_major())
                .filter(|pid| !self.handicap_exempt.contains(pid))
                .filter_map(|pid| Some((self.x_gap(taker, pid)?, pid)))
                .min();
            if let Some((gap, rival)) = rival {
                self.x_take(taker, rival, gap);
            }
            return;
        }
        for _ in 0..pairs {
            let nearest = ours
                .iter()
                .enumerate()
                .flat_map(|(at, &a)| ours[at + 1..].iter().map(move |&b| (a, b)))
                .filter_map(|(a, b)| Some((self.x_gap(a, b)?, a, b)))
                .min();
            let Some((gap, a, b)) = nearest else {
                return;
            };
            let (taker, giver) = if self.x_people(a) >= self.x_people(b) {
                (a, b)
            } else {
                (b, a)
            };
            self.x_take(taker, giver, gap);
            ours.retain(|&pid| pid != a && pid != b);
        }
    }

    /// The first level of factor 6 in `ai/advanced/x_research.rs`, worked out from the seed.
    fn x_draws_every_eureka(&self, pid: usize) -> bool {
        let key = self
            .seed
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .wrapping_add((pid as u64).wrapping_mul(0xD1B5_4A32_D192_ED03));
        let mut h = key ^ 0x51_7C_C1_B7;
        for byte in "fac6".bytes() {
            h = (h ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01B3);
        }
        h ^= h >> 31;
        h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h ^= h >> 29;
        ((h >> 16) & 0xFFFF_FFFF) % 4 == 1
    }

    fn x_every_eureka(&mut self, pid: usize) {
        let known = &self.players[pid];
        let due: Vec<Name> = self
            .rules
            .techs
            .iter()
            .filter(|(name, node)| {
                node.boost.is_some()
                    && !known.techs.contains(*name)
                    && !known.boosted_techs.contains(*name)
            })
            .map(|(name, _)| *name)
            .collect();
        for tech in due {
            self.grant_eureka(pid, tech);
        }
    }

    /// A gift: the cities of every living major are on the map of each founder of ours.
    fn x_founders_know_the_map(&mut self) {
        let founders: Vec<usize> = self
            .handicap_exempt
            .iter()
            .copied()
            .filter(|&pid| self.players[pid].alive && self.players[pid].religion.is_some())
            .collect();
        for pid in founders {
            let rivals: Vec<usize> = (0..self.players.len())
                .filter(|&other| other != pid)
                .filter(|&other| self.players[other].alive && self.players[other].is_major())
                .collect();
            for rival in rivals {
                if !self.has_met(pid, rival) {
                    self.record_contact(pid, rival);
                }
                let there: Vec<Pos> = self
                    .cities
                    .values()
                    .filter(|city| city.owner == rival)
                    .map(|city| city.pos)
                    .collect();
                for pos in there {
                    self.players[pid].explored.insert(pos);
                }
            }
        }
    }

    /// This player meets every city-state it has not met.
    pub(crate) fn x_meet_all(&mut self, pid: usize) {
        for minor in 0..self.players.len() {
            let there = &self.players[minor];
            if there.is_minor && !there.is_barbarian && there.alive && !self.has_met(pid, minor) {
                self.record_contact(pid, minor);
            }
        }
    }

    fn x_people(&self, pid: usize) -> i64 {
        let cities = self.cities.values().filter(|city| city.owner == pid);
        cities.map(|city| i64::from(city.pop)).sum()
    }

    /// Tiles between the two nearest cities of two players.
    fn x_gap(&self, a: usize, b: usize) -> Option<i32> {
        let of = |pid: usize| self.cities.values().filter(move |city| city.owner == pid);
        of(a)
            .flat_map(|x| of(b).map(move |y| self.map.distance(x.pos, y.pos)))
            .min()
    }

    fn x_take(&mut self, taker: usize, giver: usize, gap: i32) {
        let cities: Vec<u32> = self
            .cities
            .iter()
            .filter(|(_, city)| city.owner == giver && !city.is_capital)
            .map(|(&cid, _)| cid)
            .collect();
        eprintln!(
            "x_merge t{} seat {taker} takes {} cities of {giver}, {gap} tiles away",
            self.turn,
            cities.len()
        );
        for cid in cities {
            self.transfer_city(cid, taker, false);
        }
    }
}
