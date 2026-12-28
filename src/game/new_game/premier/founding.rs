//! On the host the first eight players act before any city-state has
//! territory. The founding unit belongs to the minor until its own turn.
//! Keep the identity through saves so a captured Settler cannot found twice.
use super::*;
use crate::setup::{BaseRuleset, GameSpeed};

#[cfg(test)]
mod tests;

const PENDING: &str = "premier_opening_settler";

impl GameOptions {
    pub(in crate::game::new_game) fn premier_first_settlers(&self) -> bool {
        self.premier_minor_spacing()
            && self.start_era == 0
            && self.speed == GameSpeed::Online.id()
            && self.difficulty == "prince"
            && self.city_states == 12
    }
}

impl Game {
    pub(in crate::game::new_game) fn deal_minor_settler(&mut self, pid: usize, pos: Pos) {
        let uid = self.spawn_unit("settler", pid, pos);
        self.players[pid]
            .counters
            .insert(PENDING.to_owned(), i64::from(uid));
    }

    pub(in crate::game::new_game) fn deal_premier_minor(&mut self, pos: Pos, name: String) {
        let pid = self.players.len();
        self.players.push(Player::new(pid, &name, true));
        self.arming_no_city(pid, |game| {
            game.deal_minor_settler(pid, pos);
            for _ in 0..2 {
                game.place_start_soldier("warrior", pid, pos);
            }
        });
    }

    pub(in crate::game) fn settle_opening_minor(&mut self, pid: usize) {
        if self.base_ruleset != BaseRuleset::CplPractice || !self.players[pid].is_city_state() {
            return;
        }
        let Some(uid) = self.players[pid]
            .counters
            .remove(PENDING)
            .and_then(|id| u32::try_from(id).ok())
        else {
            return;
        };
        let Some(unit) = self.units.get(&uid) else {
            return;
        };
        if unit.owner != pid || unit.kind != "settler" || !self.player_city_ids(pid).is_empty() {
            return;
        }
        let pos = unit.pos;
        let tile = &self.map.tiles[&pos];
        if !self.terrain_allows_founding(tile)
            || tile.owner_city.is_some()
            || self.within_city_range(pos)
        {
            return;
        }
        let city = self.found_city_for(pid, pos, Some(self.players[pid].civ.clone()));
        self.remove_unit(uid);
        self.grant_starting_buildings(city);
    }
}
