//! Whose land a combat row asks about, and under whose feet.
//!
//! A modifier is tested on an owner, the unit that has it, and on a subject,
//! which in a fight is the tile under attack. Most rows about a place ask the
//! subject: Hills, Woods, coast, continent. Some ask the owner, and so the
//! tile the unit stands on, from wherever it strikes. `docs/FIDELITY.md`,
//! "Whose tile a combat row asks about", has the list.

use super::*;

impl Game {
    /// Whether `other`'s units and land are friendly to `pid`: its own, an
    /// ally's, and those of a city-state it is Suzerain of.
    pub(super) fn is_friendly_player(&self, pid: usize, other: usize) -> bool {
        other == pid || self.are_allied(pid, other) || self.suzerain_of(other) == Some(pid)
    }

    /// Whether `pos` is land of a player friendly to `pid`.
    pub(super) fn is_friendly_ground(&self, pid: usize, pos: Pos) -> bool {
        self.territory_owner_at(pos)
            .is_some_and(|owner| self.is_friendly_player(pid, owner))
    }

    /// `REQUIREMENT_PLOT_HAS_ANY_DISTRICT`, for Urban Warfare and Marauding: a
    /// City Center or a finished district that is not pillaged. A wonder is none.
    pub(super) fn is_urban_ground(&self, pos: Pos) -> bool {
        self.city_at(pos).is_some() || self.map.tiles[&pos].working_district().is_some()
    }

    /// `COSSACK_PLOT_IS_OWNER_OR_ADJACENT_REQUIREMENTS`, the Cossack's and
    /// Finest Hour's: the tile under attack is `unit`'s owner's, or `unit`
    /// stands outside its owner's land and beside it.
    ///
    /// The first asks about the tile under attack and the second about the
    /// unit's own, so a Cossack that strikes out of its own land has nothing:
    /// 4 of 4 logged strikes, where one from beside the border had its 5.
    pub(super) fn on_own_land_or_from_beside_it(&self, unit: &Unit, ground: Pos) -> bool {
        let own = |pos: Pos| self.territory_owner_at(pos) == Some(unit.owner);
        own(ground) || (!own(unit.pos) && self.nbrs(unit.pos).into_iter().any(own))
    }
}
