//! Premier League Season 6 Phantom City rule. See docs/CPL_PHANTOM_CITY.md.

use super::*;

impl Game {
    pub(super) fn league_allows_settlement(&self, pid: usize, pos: Pos) -> bool {
        if self.base_ruleset != BaseRuleset::CplPractice {
            return true;
        }
        // Unknown terrain in a decision view can still be an approach.
        // Only constrained sites need a prospective loyalty calculation.
        let mut approaches = 0;
        for next in self.nbrs(pos) {
            let tile = &self.map.tiles[&next];
            if self.rules.terrains[tile.terrain].unknown || self.rules.is_passable(tile) {
                approaches += 1;
                if approaches == 4 {
                    return true;
                }
            }
        }
        self.speculative_settlement_loyalty_per_turn(pid, pos, None) >= 0.0
    }

    pub(in crate::game) fn note_league_settlement(&mut self, cid: u32) {
        if self.base_ruleset == BaseRuleset::CplPractice
            && self.settlement_loyalty_per_turn(&self.cities[&cid]) < 0.0
        {
            self.cities.get_mut(&cid).unwrap().phantom_city = Some(PhantomCity::AwaitingRebellion);
        }
    }

    pub(in crate::game) fn note_league_rebellion(&mut self, cid: u32) {
        if self.base_ruleset == BaseRuleset::CplPractice
            && self.cities[&cid].phantom_city == Some(PhantomCity::AwaitingRebellion)
        {
            self.cities.get_mut(&cid).unwrap().phantom_city = Some(PhantomCity::Rebelled);
        }
    }

    // Share the team's own receipt. Neither menus nor forecasts need to
    // inspect hidden city history or the counters of a different player.
    pub(in crate::game) fn league_pillage_spent(&self, pid: usize, cid: u32) -> bool {
        self.base_ruleset == BaseRuleset::CplPractice
            && self.players[pid]
                .counters
                .contains_key(&format!("phantom_pillaged:{cid}"))
    }

    pub(in crate::game) fn note_league_pillage(&mut self, pid: usize, pos: Pos) {
        if self.base_ruleset != BaseRuleset::CplPractice {
            return;
        }
        let Some(city) = self.map.tiles[&pos]
            .owner_city
            .and_then(|cid| self.cities.get(&cid))
        else {
            return;
        };
        let founder = city.original_owner;
        if city.phantom_city != Some(PhantomCity::Rebelled)
            || (founder != pid && !self.same_team(pid, founder))
        {
            return;
        }
        let key = format!("phantom_pillaged:{}", city.id);
        for seat in 0..self.players.len() {
            if founder == seat || self.same_team(seat, founder) {
                self.players[seat].counters.insert(key.clone(), 1);
            }
        }
    }
}

#[cfg(test)]
mod tests;
