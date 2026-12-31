//! EXPERIMENT, never merged: eight things the best league players have and our
//! seats lack, given away at a table of ten or more to price them. Each seat
//! gets each gift or not by its own bit of a hash of the seed and the seat.
//!
//! - bit 0, Amenities: three more in every city from turn 40.
//! - bit 1, Builders: one in every city on the turn Feudalism is known.
//! - bit 2, Envoys: one every six turns from turn 12 to turn 66, ten in all.
//! - bit 3, Governors: a title on turn 15 and one on turn 30.
//! - bit 4, Housing: three more in every city from turn 30.
//! - bit 5, Scouts: two on turn 2.
//! - bit 6, Culture: three a turn from turn 5 to turn 35.
//! - bit 7, Pantheon: the Faith for one on turn 8.
//! - bit 8, Library: from turn 58 a Eureka each time a rival recruits a Great
//!   Scientist, as the Great Library pays. The only one this version deals.
use super::*;

const AMENITIES: &str = "exp_gift_amenities";
const BUILDERS: &str = "exp_gift_builders";
const HOUSING: &str = "exp_gift_housing";
const SCOUTS: &str = "exp_gift_scouts";

impl Game {
    fn exp_gift_bits(&self, pid: usize) -> u64 {
        if self.planning_role != PlanningRole::Off
            || !self.players[pid].is_major()
            || self.players.iter().filter(|p| p.is_major()).count() < 10
        {
            return 0;
        }
        let mut x = self.seed.wrapping_mul(16).wrapping_add(pid as u64);
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        // Only the Great Library's half is dealt in this version.
        (x ^ (x >> 31)) & 256
    }

    /// The seat's planning board copies its own counters, so it sees these too.
    pub(super) fn exp_gift_amenities(&self, pid: usize) -> i64 {
        if self.turn < 40 {
            return 0;
        }
        self.players[pid]
            .counters
            .get(AMENITIES)
            .copied()
            .unwrap_or(0)
    }

    pub(super) fn exp_gift_housing(&self, pid: usize) -> f64 {
        if self.turn < 30 {
            return 0.0;
        }
        self.players[pid]
            .counters
            .get(HOUSING)
            .copied()
            .unwrap_or(0) as f64
    }

    /// The Great Library's Eureka for a rival's Great Scientist, without the Wonder.
    pub(super) fn exp_gift_library(&self, pid: usize) -> usize {
        usize::from(self.turn >= 58 && self.exp_gift_bits(pid) >> 8 & 1 == 1)
    }

    pub(super) fn exp_count(&mut self, pid: usize, name: &str, by: usize) {
        *self.players[pid]
            .counters
            .entry(name.to_string())
            .or_insert(0) += by as i64;
    }

    pub(super) fn exp_give_gifts(&mut self, pid: usize) {
        let bits = self.exp_gift_bits(pid);
        if bits == 0 {
            return;
        }
        let given = |bit: u64| bits >> bit & 1 == 1;
        if given(0) && self.turn >= 40 && !self.players[pid].counters.contains_key(AMENITIES) {
            self.players[pid].counters.insert(AMENITIES.to_string(), 3);
        }
        if given(1)
            && self.players[pid]
                .civics
                .contains(&crate::name!("feudalism"))
            && !self.players[pid].counters.contains_key(BUILDERS)
        {
            let mut placed = 0;
            for city in self.player_city_ids(pid) {
                let pos = self.cities[&city].pos;
                placed += i64::from(self.place_new_unit("builder", pid, pos).is_some());
            }
            self.players[pid]
                .counters
                .insert(BUILDERS.to_string(), placed);
        }
        if given(2) && (12..=66).contains(&self.turn) && self.turn % 6 == 0 {
            self.players[pid].envoys_free += 1;
        }
        if given(3) && (self.turn == 15 || self.turn == 30) {
            *self.players[pid]
                .counters
                .entry("district_governor_titles".to_string())
                .or_insert(0) += 1;
        }
        if given(4) && self.turn >= 30 && !self.players[pid].counters.contains_key(HOUSING) {
            self.players[pid].counters.insert(HOUSING.to_string(), 3);
        }
        let home = self.player_city_ids(pid).first().copied();
        if given(5) && (2..=6).contains(&self.turn) {
            let sent = self.players[pid].counters.get(SCOUTS).copied().unwrap_or(0);
            if let Some(city) = home.filter(|_| sent == 0) {
                let pos = self.cities[&city].pos;
                for _ in 0..2 {
                    self.place_new_unit("scout", pid, pos);
                }
                self.players[pid].counters.insert(SCOUTS.to_string(), 2);
            }
        }
        if given(6) && (5..=35).contains(&self.turn) && self.players[pid].civic.is_some() {
            self.players[pid].civic_progress += 3.0;
        }
        if given(7) && self.turn == 8 && self.players[pid].pantheon.is_none() {
            let price = self.pantheon_faith_cost();
            self.players[pid].faith += price;
        }
    }
}
