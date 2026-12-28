//! BBG's Government Plaza buildings. Nkisi's relic modifiers belong to the
//! civilization and run once per building. The Austrian diplomat grants
//! belong to Maria Theresa and share one modifier per tier.
use super::*;

const THERESA: &str = "LEADER_MER_MARIA_THERESA";
const WAITING: &str = "austrian_diplomats_waiting";

fn tier(building: Name) -> Option<usize> {
    match building.as_str() {
        "audience_chamber" | "ancestral_hall" | "warlords_throne" => Some(1),
        "foreign_ministry" | "intelligence_agency" | "grand_masters_chapel" => Some(2),
        "national_history_museum" | "war_department" | "royal_society" => Some(3),
        _ => None,
    }
}

impl Game {
    pub(in crate::game) fn grant_plaza_reward(&mut self, pid: usize, cid: u32, building: Name) {
        if !self.base_ruleset.uses_bbg() || !self.host_observed.is_empty() {
            return;
        }
        let Some(tier) = tier(building) else { return };
        if self.has_ability(pid, "nkisi") {
            let mark = format!("nkisi_relic:{building}");
            if self.players[pid].counters.insert(mark, 1).is_none() {
                self.grant_great_work(pid, "relic", self.world_era, building.as_str());
            }
        } else if self.expanded_leader_is(pid, THERESA) {
            let mark = format!("austrian_diplomat:{tier}");
            if self.players[pid].counters.insert(mark, 1).is_none()
                && !self.place_diplomat(pid, cid)
            {
                *self.players[pid]
                    .counters
                    .entry(WAITING.to_owned())
                    .or_default() += 1;
            }
        }
    }

    /// A unit of its own, with no points, offer or charge from the regular
    /// Great Person market. Do not create an illegal civilian stack.
    fn place_diplomat(&mut self, pid: usize, cid: u32) -> bool {
        let city = &self.cities[&cid];
        let kind = Name::new("great_diplomat");
        let choices = city.owned_tiles.iter().copied().filter(|at| {
            let tile = &self.map.tiles[at];
            self.rules.is_passable(tile)
                && !self.rules.is_water(tile)
                && self.units_at(*at).iter().all(|other| {
                    let unit = &self.units[other];
                    unit.owner == pid && !self.shares_stacking_layer(kind, unit.kind)
                })
        });
        let Some(at) = choices.min_by_key(|&p| (self.wdist(city.pos, p), p)) else {
            return false;
        };
        self.spawn_unit("great_diplomat", pid, at);
        true
    }

    pub(super) fn place_waiting_diplomats(&mut self, pid: usize) {
        if !self.expanded_leader_is(pid, THERESA) || !self.host_observed.is_empty() {
            return;
        }
        let Some(&waiting) = self.players[pid].counters.get(WAITING) else {
            return;
        };
        let mut count = waiting;
        if let Some(city) = self.home_capital(pid).map(|city| city.id) {
            while count > 0 && self.place_diplomat(pid, city) {
                count -= 1;
            }
        }
        if count == 0 {
            self.players[pid].counters.remove(WAITING);
        } else {
            self.players[pid].counters.insert(WAITING.to_owned(), count);
        }
    }

    /// A diplomat must actually reach the territory of a city-state under
    /// the player's suzerainty. A larger city-state elsewhere is irrelevant.
    pub(in crate::game) fn diplomatic_marriage_target(&self, pid: usize, at: Pos) -> Option<u32> {
        let cid = self.map.get(at)?.owner_city?;
        let minor = self.cities.get(&cid)?.owner;
        (self.expanded_leader_is(pid, THERESA)
            && self.players[minor].is_city_state()
            && self.players[minor].alive
            && !self.is_at_war(pid, minor)
            && self.suzerain_of(minor) == Some(pid))
        .then_some(cid)
    }

    pub(in crate::game) fn diplomatic_marriage_places(&self, pid: usize) -> Vec<Pos> {
        if !self.expanded_leader_is(pid, THERESA) {
            return Vec::new();
        }
        let known = &self.players[pid].explored;
        self.suzerained_minors(pid)
            .into_iter()
            .filter(|&minor| !self.is_at_war(pid, minor))
            .flat_map(|minor| self.player_city_ids(minor))
            .flat_map(|cid| self.cities[&cid].owned_tiles.iter().copied())
            .filter(|at| known.contains(at) && self.rules.is_passable(&self.map.tiles[at]))
            .collect()
    }

    pub(in crate::game) fn diplomatic_marriage(
        &mut self,
        pid: usize,
        uid: u32,
    ) -> Result<(), String> {
        let unit = self.own_unit(pid, uid)?;
        if unit.kind != "great_diplomat" || unit.moves_left <= 0.0 {
            return Err("an Austrian Great Diplomat with movement is required".into());
        }
        let target = self
            .diplomatic_marriage_target(pid, unit.pos)
            .ok_or_else(|| {
                "the diplomat must be in a city-state under your suzerainty".to_owned()
            })?;
        // All twelve individuals use the same action modifier and loyalty
        // attachment as Stamford Raffles. No purchase of his offer occurs.
        let at = unit.pos;
        let gifts = self
            .rules
            .great_people
            .get("stamford_raffles")
            .and_then(|spec| spec.gifts.clone())
            .ok_or_else(|| "the city-state absorption effect is unavailable".to_owned())?;
        self.remove_unit(uid);
        self.receive_city_state(pid, target, &gifts);
        self.vatican_great_person_pressure(pid, Some(at));
        self.note(pid, "People", "retired Great Diplomat", Some(at));
        Ok(())
    }

    /// Austria's diplomatic passive has a player stack limit of one.
    /// BBG marks the ring around the original minor capital separately
    /// from the current owner and tests for a neighboring Palace.
    pub(in crate::game) fn diplomat_favor(&self, pid: usize) -> f64 {
        if !self.expanded_leader_is(pid, THERESA) {
            return 0.0;
        }
        let eligible = |at: Pos| {
            if self.tile_owner(at) == Some(pid) {
                return false;
            }
            let mut foreign_palace = false;
            for next in self.nbrs(at) {
                let Some(city) = self.map.tiles[&next]
                    .owner_city
                    .and_then(|cid| self.cities.get(&cid))
                else {
                    continue;
                };
                if city.pos != next {
                    continue;
                }
                if self.players[city.original_owner].is_city_state() {
                    return false;
                }
                foreign_palace |= self.city_has_palace(city);
            }
            foreign_palace
        };
        let active = self.units.with_owner_ids(pid, |ids| {
            ids.iter().any(|id| {
                let u = &self.units[id];
                u.kind == "great_diplomat" && eligible(u.pos)
            })
        });
        f64::from(u8::from(active))
    }
}

#[cfg(test)]
mod tests;
