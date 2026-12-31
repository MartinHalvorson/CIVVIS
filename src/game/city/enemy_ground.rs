//! What an enemy soldier on a district keeps its city from
//! (docs/FIDELITY.md, "An enemy on a district").
use super::*;

impl Game {
    /// Whether an enemy that can fight stands on `pos`, ground of `owner`'s. The game
    /// asks it for a civilization alone, never for a city-state (`aed6ec`).
    pub(in crate::game) fn enemy_holds(&self, owner: usize, pos: Pos) -> bool {
        // Most ground is empty, and whom an empire is at war with is a poll of every player.
        let here = self.unit_ids_at(pos);
        !here.is_empty()
            && self.players[owner].is_major()
            && self.war_mask_cached(owner) != Some(0)
            && here
                .iter()
                .filter_map(|uid| self.units.get(uid))
                .any(|unit| {
                    unit.owner != owner && self.can_fight(unit) && self.is_at_war(owner, unit.owner)
                })
    }

    /// Whether an enemy stands on any ground of `city`, which is all that most menus ask.
    pub(in crate::game) fn city_ground_is_held(&self, city: &City) -> bool {
        let mut ground = city.owned_tiles.iter();
        ground.any(|pos| self.enemy_holds(city.owner, *pos))
    }

    /// Whether `pid` knows the technology and civic of what is to be repaired. A city that
    /// was taken may hold buildings its new owner cannot mend yet ("Cannot repair, requires
    /// Technology", `95e894`).
    pub(in crate::game) fn may_mend(&self, pid: usize, repair: Name, on: Option<Name>) -> bool {
        let knows = |tech, civic| self.unlocked(pid, tech, civic);
        if repair == crate::name!("district") {
            let spec = on.and_then(|district| self.rules.districts.get(district));
            spec.is_none_or(|spec| knows(&spec.tech, &spec.civic))
        } else if let Some(spec) = self.rules.buildings.get(repair) {
            knows(&spec.tech, &spec.civic)
        } else {
            let spec = self.rules.wonders.get(repair);
            spec.is_none_or(|spec| knows(&spec.tech, &spec.civic))
        }
    }

    /// Whether an enemy keeps `city` from work on `item`: "The district is occupied by an
    /// enemy." The district is the one the item is built or trained in, the ground of a
    /// district or Wonder already begun, or the district a Wonder needs beside it. Projects
    /// go on, and new ground may be chosen under the enemy's feet.
    pub(in crate::game) fn enemy_stops(&self, city: &City, item: &Item) -> bool {
        let held = |family: Name| {
            self.city_district_family_position(city, family)
                .is_some_and(|pos| self.enemy_holds(city.owner, pos))
        };
        match item {
            Item::Unit { unit } | Item::Formation { unit, .. } => {
                let spec = &self.rules.units[*unit];
                // An inland city has its Harbor alone to launch a ship from.
                let ship = spec.domain.as_deref() == Some("sea");
                spec.requires_district.is_some_and(held)
                    || ship && held(crate::name!("harbor")) && !self.has_training_place(city, *unit)
            }
            Item::Building { building } => {
                self.rules.buildings[*building].district.is_some_and(held)
            }
            Item::District { pos, .. } => {
                let begun = self.map.get(*pos).is_some_and(|tile| {
                    tile.district_foundation.is_some() && tile.owner_city == Some(city.id)
                });
                begun && self.enemy_holds(city.owner, *pos)
            }
            Item::Wonder { wonder, pos } => {
                let beside = self.rules.wonders[*wonder].adjacent_district;
                beside.is_some_and(held)
                    || self.enemy_holds(city.owner, *pos)
                        && self.item_invested_production(city.id, item) > 0.0
            }
            Item::Repair { pos, .. } => self.enemy_holds(city.owner, *pos),
            Item::Project { .. } | Item::Product { .. } => false,
        }
    }

    /// Take the district at the head of `cid`'s queue off it when an enemy stands on its
    /// ground. The turn's work is in it by then and stays with it (`2ac428`).
    pub(in crate::game) fn leave_a_held_site(&mut self, cid: u32) {
        let city = &self.cities[&cid];
        let head = city.queue.first();
        if head.is_some_and(|item| {
            matches!(item, Item::District { .. }) && self.enemy_stops(city, item)
        }) {
            self.go_on_to_the_next_order(cid);
        }
    }
}

#[cfg(test)]
#[path = "enemy_ground/tests.rs"]
mod tests;
