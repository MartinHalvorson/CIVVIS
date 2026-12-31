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
//! - 257: from turn 70 each founder of ours drew each of five gifts or not: every city known,
//!   religious units two tiles faster, healed every turn, Faith +30%, spreads half as strong
//!   again. No other factor is drawn.
//! - 261: each seat of ours drew whether its cities can fall to an attack at all.
//! - 263: each seat of ours drew whether its Mars launch waits, all but finished, until
//!   Smart Materials is known (level 1) or one technology short of Offworld Mission
//!   (level 2). 264 draws the same, and with it factors 11 and 13 of
//!   `ai/advanced/x_research.rs`. 265 adds factor 14 at a table whose rivals befriend us
//!   and hold it against us when we do not renew (`rival_moods`). On film a rival at peace
//!   goes to war in 13% and 23% of the two turns after our third launch, against 1.3% of
//!   all others.
//! - 266: 265's table, with factors 9 and 15 of `ai/advanced/x_research.rs` drawn alone.
//!
//! The one who loses its cities keeps its capital. A seat that founded a religion takes no
//! part. "Ours" are the seats without the rivals' bonuses (`handicap_exempt`).

use super::*;

impl Game {
    pub(super) fn x_merge(&mut self) {
        if self.turn == 60 && !matches!(self.max_turns, 257 | 259..=266) {
            let ours: Vec<usize> = self.handicap_exempt.iter().copied().collect();
            for pid in ours {
                if self.x_draws_every_eureka(pid) {
                    self.x_every_eureka(pid);
                }
            }
        }
        if self.max_turns == 254 && self.turn >= 90 {
            self.x_founders_know_the_map(|_, _| true);
        }
        if self.max_turns == 257 && self.turn >= 70 {
            self.x_founders_know_the_map(|game, pid| game.x_gift(pid, 7));
            self.x_founders_gifts();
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

    /// The level of factor `factor` that `pid` drew, of `levels` and the rule of the day.
    fn x_draw(&self, pid: usize, factor: usize, levels: u64) -> u64 {
        let key = self
            .seed
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .wrapping_add((pid as u64).wrapping_mul(0xD1B5_4A32_D192_ED03));
        let mut h = key ^ 0x51_7C_C1_B7;
        for byte in format!("fac{factor}").bytes() {
            h = (h ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01B3);
        }
        h ^= h >> 31;
        h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h ^= h >> 29;
        ((h >> 16) & 0xFFFF_FFFF) % (levels + 1)
    }

    /// The first level of factor 6 in `ai/advanced/x_research.rs`, worked out from the seed.
    fn x_draws_every_eureka(&self, pid: usize) -> bool {
        self.x_draw(pid, 6, 3) == 1
    }

    /// Arm 263: whether this seat's finished Mars launch still waits.
    pub(super) fn x_holds_mars(&self, pid: usize) -> bool {
        if !matches!(self.max_turns, 263..=265) || !self.handicap_exempt.contains(&pid) {
            return false;
        }
        let known = &self.players[pid].techs;
        match self.x_draw(pid, 10, 2) {
            0 => false,
            1 => !known.contains(&crate::name!("smart_materials")),
            _ => {
                let mut open = vec![crate::name!("offworld_mission")];
                let mut missing = std::collections::BTreeSet::new();
                while let Some(tech) = open.pop() {
                    if known.contains(&tech) || !missing.insert(tech) {
                        continue;
                    }
                    if let Some(spec) = self.rules.techs.get(tech) {
                        open.extend(spec.requires.iter().map(|tech| Name::new(tech)));
                    }
                }
                missing.len() > 1
            }
        }
    }

    /// Arm 261: a city of this owner keeps half its health whatever strikes it.
    pub(super) fn x_unbreakable(&self, pid: usize) -> bool {
        self.max_turns == 261 && self.handicap_exempt.contains(&pid) && self.x_draw(pid, 12, 1) == 1
    }

    /// Arm 257: whether this founder of ours has gift `factor` (7 to 11).
    pub(super) fn x_gift(&self, pid: usize, factor: usize) -> bool {
        self.max_turns == 257
            && self.turn >= 70
            && self.handicap_exempt.contains(&pid)
            && self.players[pid].religion.is_some()
            && self.x_draw(pid, factor, 1) == 1
    }

    /// Two more tiles a turn for a religious unit whose founder has that gift.
    pub(super) fn x_faster(&self, unit: &Unit) -> f64 {
        let quick = self.max_turns == 257
            && self.rules.units[unit.kind].class == "religious"
            && self.x_gift(unit.owner, 8);
        if quick {
            2.0
        } else {
            0.0
        }
    }

    fn x_founders_gifts(&mut self) {
        for pid in 0..self.players.len() {
            if self.x_gift(pid, 9) {
                for uid in self.player_unit_ids(pid) {
                    if self.rules.units[self.units[&uid].kind].class == "religious" {
                        self.units.get_mut(&uid).unwrap().hp = 100;
                    }
                }
            }
            if self.x_gift(pid, 10) {
                let cities = self.player_city_ids(pid);
                let made: f64 = cities.iter().map(|&cid| self.city_yields(cid).faith).sum();
                let faith = made + self.player_yield_extras(pid).faith;
                self.players[pid].faith += 0.3 * faith;
            }
        }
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
    fn x_founders_know_the_map(&mut self, given: impl Fn(&Self, usize) -> bool) {
        let founders: Vec<usize> = self
            .handicap_exempt
            .iter()
            .copied()
            .filter(|&pid| self.players[pid].alive && self.players[pid].religion.is_some())
            .filter(|&pid| given(self, pid))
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
