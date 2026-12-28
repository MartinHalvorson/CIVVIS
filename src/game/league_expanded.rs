//! Distinguish the seven BBG Expanded civilizations and five additional
//! leaders from the base game and the neutral historical roster.
use super::*;
use crate::leaders;
use civvis_rules::premier::expanded;

impl GameOptions {
    pub(super) fn expanded_roster(&self) -> bool {
        expanded::available_in(self.base_ruleset, self.leader_pool, self.map_script)
    }

    pub(super) fn selected_leader(
        choice: &str,
        expanded: bool,
    ) -> Option<&'static leaders::Leader> {
        leaders::find(choice).or_else(|| {
            if expanded {
                expanded::find(choice)
            } else {
                None
            }
        })
    }
}

impl Game {
    /// Native host type for a drafted Expanded seat. Even a matching
    /// civilization name in an unrelated game cannot activate these rules.
    pub fn premier_leader(&self, pid: usize) -> Option<&'static expanded::Entry> {
        if self.base_ruleset != BaseRuleset::CplPractice || self.leader_pool != LeaderPool::Civ6 {
            return None;
        }
        let leader = expanded::entry(self.observed_leader_types.get(&pid)?)?;
        let player = self.players.get(pid)?;
        (player.is_major() && player.civ == leader.leader.civ).then_some(leader)
    }
}

mod economy;
mod powers;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod fixture {
    use super::*;
    pub(super) const HOME: Pos = (4, 4);

    pub(super) fn board(leader: &str) -> Game {
        let mut game = Game::new_with(GameOptions {
            base_ruleset: BaseRuleset::CplPractice,
            randomize_civs: true,
            civs: vec![leader.to_string(), "LEADER_TRAJAN".to_string()],
            barbarians: false,
            ..GameOptions::new(2, 36, 24, 591106, 250, 2)
        });
        assert_eq!(game.premier_leader(0).unwrap().leader.host, leader);
        for id in game.units.keys().copied().collect::<Vec<_>>() {
            game.remove_unit(id);
        }
        game.map.clear_rivers();
        for tile in game.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
            tile.district = None;
            tile.owner_city = None;
        }
        game
    }
}
