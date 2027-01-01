//! The three ways a land unit flies: the paradrop of the Spec Ops, the airlift
//! between Airports and the jump of the Giant Death Robot. `FIDELITY.md`,
//! "Paradrops and airlifts" and "The Giant Death Robot jumps", has the evidence.

use super::*;

/// `GlobalParameters.PARADROP_SHORT_RANGE`.
const PARADROP_RANGE: i32 = 7;
/// `GlobalParameters.PARADROP_LONG_RANGE`, from an airfield or beside one.
const PARADROP_RANGE_FROM_AIRFIELD: i32 = 12;
/// `GDR_JUMP_ABILITY` of `PROMOTION_GDR_BONUS_MOVEMENT`: how far a Giant Death
/// Robot with Enhanced Mobility jumps.
const JUMP_RANGE: i32 = 5;

impl Game {
    /// Whether `pos` holds an Airstrip of `pid` that works: unpillaged, free
    /// of fallout, and not occupied by an enemy combat unit (`aed6ec`, `2acecc`).
    fn airstrip_at(&self, pid: usize, pos: Pos) -> bool {
        self.map.get(pos).is_some_and(|tile| {
            let owner = match tile.owner_city {
                Some(cid) => self.cities.get(&cid).map(|city| city.owner),
                None => tile.improvement_owner,
            };
            tile.improvement == Some(crate::name!("airstrip"))
                && !tile.pillaged
                && owner == Some(pid)
                && !self.fallout_at(pos)
                && !self.enemy_holds(pid, pos)
        })
    }

    /// Whether `pos` holds an Aerodrome of `pid` that works: unpillaged, free
    /// of fallout, and not occupied by an enemy combat unit (`aed6ec`, `2acecc`).
    fn aerodrome_at(&self, pid: usize, pos: Pos) -> bool {
        self.map.get(pos).is_some_and(|tile| {
            tile.district.is_some_and(|district| {
                self.district_is_family(district, crate::name!("aerodrome"))
                    && tile
                        .owner_city
                        .and_then(|cid| self.cities.get(&cid))
                        .is_some_and(|city| {
                            city.owner == pid
                                && self.district_is_active(city, district, pos)
                                && !self.fallout_at(pos)
                                && !self.enemy_holds(pid, pos)
                        })
            })
        })
    }

    /// Whether `pos` is, or touches, ground of `pid` with a working slot for
    /// aircraft (`bd5ab8`, `aed6ec`). A nuclear-ruined City Center loses its
    /// aircraft slot and ceases to extend paradrop range.
    fn beside_paradrop_airfield(&self, pid: usize, pos: Pos) -> bool {
        self.wdisk(pos, 1).into_iter().any(|near| {
            self.city_at(near).is_some_and(|city| {
                let c = &self.cities[&city];
                c.owner == pid && !c.center_pillaged && !self.enemy_holds(pid, near)
            }) || self.aerodrome_at(pid, near)
                || self.airstrip_at(pid, near)
        })
    }

    /// Whether `pos` holds a field of `pid` that airlifts leave from and land
    /// at: an Aerodrome with an Airport, or an Airstrip.
    fn airlift_field_at(&self, pid: usize, pos: Pos) -> bool {
        self.airstrip_at(pid, pos)
            || (self.aerodrome_at(pid, pos)
                && self
                    .map
                    .get(pos)
                    .and_then(|tile| tile.owner_city)
                    .and_then(|cid| self.cities.get(&cid))
                    .is_some_and(|city| {
                        self.city_building_effect(city, crate::name!("airlift")) > 0.0
                    }))
    }

    /// Whether `unit` may come down on `pos` out of the air: ground it may
    /// enter, with nobody else's unit, city or Encampment on it and its own
    /// place in the stack free.
    fn may_come_down_on(&self, unit: &Unit, pos: Pos) -> bool {
        self.territory_owner_at(pos)
            .is_none_or(|owner| self.unit_has_territory_access(unit, owner))
            && self.fits_when_displaced(unit.id, pos, &BTreeSet::from([unit.id]))
    }

    /// Whether an enemy zone of control covers the tile `unit` stands on.
    fn held_by_a_zone(&self, pid: usize, unit: &Unit) -> bool {
        let war_mask = self.war_mask_cached(pid);
        let cities = self.zoc_enemy_has_cities_for_mask(war_mask);
        self.map.tiles.index_of(unit.pos).is_some_and(|index| {
            self.unit_in_enemy_zoc_with_war_mask(unit, index, war_mask, cities)
        })
    }

    /// How far `uid` may drop from where it stands, or why it may not.
    fn paradrop_range(&self, pid: usize, uid: u32) -> Result<i32, &'static str> {
        let unit = self
            .units
            .get(&uid)
            .filter(|unit| unit.owner == pid)
            .ok_or("not your unit")?;
        if unit.kind != crate::name!("spec_ops") {
            return Err("this unit cannot paradrop");
        }
        if self.is_embarked(unit) {
            return Err("an embarked unit cannot paradrop");
        }
        if unit.moves_left <= 0.0 || unit.moves_left < self.unit_max_moves(uid) {
            return Err("a paradrop takes full movement");
        }
        let airfield = self.beside_paradrop_airfield(pid, unit.pos);
        if !airfield && !self.is_friendly_ground(pid, unit.pos) {
            return Err("a paradrop starts in friendly territory or beside an airfield");
        }
        if self.held_by_a_zone(pid, unit) {
            return Err("in an enemy zone of control");
        }
        Ok(if airfield {
            PARADROP_RANGE_FROM_AIRFIELD
        } else {
            PARADROP_RANGE
        })
    }

    /// Every tile `uid` may drop onto now. It must see the tile, and the tile
    /// must be land.
    pub(super) fn paradrop_destinations(&self, pid: usize, uid: u32) -> Vec<Pos> {
        let Ok(range) = self.paradrop_range(pid, uid) else {
            return Vec::new();
        };
        let unit = &self.units[&uid];
        let visible = self.player_visibility_bits(pid);
        self.wdisk(unit.pos, range)
            .into_iter()
            .filter(|pos| {
                *pos != unit.pos
                    && self.sees(&visible, *pos)
                    && self
                        .map
                        .get(*pos)
                        .is_some_and(|tile| !self.rules.is_water(tile))
                    && self.may_come_down_on(unit, *pos)
            })
            .collect()
    }

    pub(super) fn paradrop_actions(&self, pid: usize, uid: u32) -> Vec<Action> {
        self.paradrop_destinations(pid, uid)
            .into_iter()
            .map(|to| Action::Paradrop { unit: uid, to })
            .collect()
    }

    pub(super) fn do_paradrop(&mut self, pid: usize, uid: u32, to: Pos) -> Result<(), String> {
        self.paradrop_range(pid, uid)?;
        if !self.paradrop_destinations(pid, uid).contains(&to) {
            return Err("the unit cannot drop there".into());
        }
        self.come_down(uid, to);
        self.maybe_clear_camp(uid);
        self.maybe_goody_hut(uid);
        Ok(())
    }

    /// How far `unit` can jump at all: a Giant Death Robot whose owner has
    /// Enhanced Mobility, and nobody else.
    pub(crate) fn jump_reach(&self, unit: &Unit) -> Option<i32> {
        (unit.kind == crate::name!("giant_death_robot")
            && self.unit_modifier_grants_promotion(unit, "gdr_bonus_movement"))
        .then_some(JUMP_RANGE)
    }

    /// How far `uid` may jump from where it stands, or why it may not.
    fn jump_range(&self, pid: usize, uid: u32) -> Result<i32, &'static str> {
        let unit = self
            .units
            .get(&uid)
            .filter(|unit| unit.owner == pid)
            .ok_or("not your unit")?;
        let range = self.jump_reach(unit).ok_or("this unit cannot jump")?;
        if unit.moves_left <= 0.0 || unit.moves_left < self.unit_max_moves(uid) {
            return Err("a jump takes full movement");
        }
        if self.held_by_a_zone(pid, unit) {
            return Err("in an enemy zone of control");
        }
        Ok(range)
    }

    /// Every tile `uid` may jump to now: any it sees and may stand on, water
    /// included, whatever lies between.
    pub(crate) fn jump_destinations(&self, pid: usize, uid: u32) -> Vec<Pos> {
        let Ok(range) = self.jump_range(pid, uid) else {
            return Vec::new();
        };
        let unit = &self.units[&uid];
        let visible = self.player_visibility_bits(pid);
        self.wdisk(unit.pos, range)
            .into_iter()
            .filter(|pos| {
                *pos != unit.pos && self.sees(&visible, *pos) && self.may_come_down_on(unit, *pos)
            })
            .collect()
    }

    pub(super) fn jump_actions(&self, pid: usize, uid: u32) -> Vec<Action> {
        self.jump_destinations(pid, uid)
            .into_iter()
            .map(|to| Action::Jump { unit: uid, to })
            .collect()
    }

    pub(super) fn do_jump(&mut self, pid: usize, uid: u32, to: Pos) -> Result<(), String> {
        self.jump_range(pid, uid)?;
        if !self.jump_destinations(pid, uid).contains(&to) {
            return Err("the unit cannot jump there".into());
        }
        self.come_down(uid, to);
        self.maybe_clear_camp(uid);
        self.maybe_goody_hut(uid);
        Ok(())
    }

    /// Every tile an airlift may take `uid` to: a free one on or beside another
    /// field than the one it stands on or beside. Any movement left is enough.
    pub(super) fn airlift_destinations(&self, pid: usize, uid: u32) -> Vec<Pos> {
        let Some(unit) = self.units.get(&uid).filter(|unit| unit.owner == pid) else {
            return Vec::new();
        };
        let by_land = self.rules.units[unit.kind]
            .domain
            .as_deref()
            .is_none_or(|domain| domain == "land")
            && unit.kind != crate::name!("trader")
            && unit.kind != crate::name!("spy")
            && self.commander_person(uid).is_none();
        if !by_land
            || unit.moves_left <= 0.0
            || self.tree_effect(pid, "airport_transfer") <= 0.0
            || !self
                .wdisk(unit.pos, 1)
                .into_iter()
                .any(|near| self.airlift_field_at(pid, near))
        {
            return Vec::new();
        }
        let mut landing = BTreeSet::new();
        for field in self.map.tiles.keys().copied() {
            if self.wdist(unit.pos, field) > 1 && self.airlift_field_at(pid, field) {
                landing.extend(self.wdisk(field, 1));
            }
        }
        landing
            .into_iter()
            .filter(|pos| self.wdist(unit.pos, *pos) > 1 && self.may_come_down_on(unit, *pos))
            .collect()
    }

    pub(super) fn do_airlift(&mut self, uid: u32, to: Pos) {
        self.come_down(uid, to);
    }

    /// Set `uid` down on `to`: out of its formation, with no movement left.
    fn come_down(&mut self, uid: u32, to: Pos) {
        self.unlink(uid);
        self.units.update_in_place(&uid, |unit| {
            unit.moves_left = 0.0;
            unit.acted = true;
            unit.moved = true;
            unit.fortified = false;
            unit.fortify_turns = 0;
        });
        self.relocate(uid, to);
    }
}

#[cfg(test)]
mod tests;
