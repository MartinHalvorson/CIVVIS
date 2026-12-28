//! Independent combat state for a non-center defending district, kept by
//! position so a city can hold more than one.

use super::*;
use crate::shared_sort::SharedSort;

/// A non-center district's independent combat state. Encampment-family saves
/// continue to use City's existing inline fields; the other districts use a
/// position-keyed vector so a city can hold an Encampment and an Oppidum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefendingDistrict {
    pub kind: Name,
    pub pos: Pos,
    pub hp: i32,
    pub wall_hp: i32,
    pub struck: bool,
    pub extra_strikes_used: i32,
    pub last_attacked: u32,
    pub pillaged: bool,
}

impl DefendingDistrict {
    pub(crate) fn healthy(kind: Name, pos: Pos, wall_hp: i32) -> Self {
        Self {
            kind,
            pos,
            hp: 100,
            wall_hp,
            struck: false,
            extra_strikes_used: 0,
            last_attacked: 0,
            pillaged: false,
        }
    }

    pub(crate) fn remembered(mut self) -> Self {
        self.struck = false;
        self.extra_strikes_used = 0;
        self.last_attacked = 0;
        self
    }
}

impl Game {
    pub(crate) fn district_has_defenses(&self, kind: Name) -> bool {
        // By the name in hand: its text was hashed for every district a
        // sight ray or a movement flood passed.
        kind != crate::name!("city_center")
            && self
                .rules
                .districts
                .get_interned(kind)
                .is_some_and(|spec| spec.defense > 0.0)
    }

    pub(crate) fn defending_districts<'a>(
        &'a self,
        city: &'a City,
    ) -> impl Iterator<Item = DefendingDistrict> + 'a {
        let encampment = city.districts.iter().find_map(|(kind, pos)| {
            self.district_is_family(kind, crate::name!("encampment"))
                .then_some(DefendingDistrict {
                    kind: *kind,
                    pos: *pos,
                    hp: city.encampment_hp,
                    wall_hp: city.encampment_wall_hp,
                    struck: city.encampment_struck,
                    extra_strikes_used: city.encampment_extra_strikes_used,
                    last_attacked: city.encampment_last_attacked,
                    pillaged: city.encampment_pillaged,
                })
        });
        encampment
            .into_iter()
            .chain(city.defending_districts.iter().copied().filter(|state| {
                self.district_has_defenses(state.kind)
                    && !self.district_is_family(state.kind, crate::name!("encampment"))
                    && city
                        .districts
                        .iter()
                        .any(|(kind, pos)| *kind == state.kind && *pos == state.pos)
            }))
    }

    /// The plots a garrison of `city` may stand on: its City Center, and every
    /// defending district that is not pillaged. `CITY_HAS_GARRISON_UNIT` walks
    /// the city's defended districts and stops at the first with a soldier on
    /// it, and the Loyalty of an occupied city asks the same
    /// (docs/FIDELITY.md, "A soldier in the Encampment garrisons the city").
    pub(crate) fn garrison_plots<'a>(&'a self, city: &'a City) -> impl Iterator<Item = Pos> + 'a {
        std::iter::once(city.pos).chain(
            self.defending_districts(city)
                .filter(|fort| !fort.pillaged)
                .map(|fort| fort.pos),
        )
    }

    /// The largest formation among the soldiers garrisoning `city`: 0 for a
    /// single unit, `None` for a city without one.
    pub(crate) fn garrison_formation(&self, city: &City) -> Option<u8> {
        let military = &super::player_view::TerrainFlagsTable::get(&self.rules).unit_is_military;
        self.garrison_plots(city)
            .flat_map(|plot| self.unit_ids_at(plot))
            .map(|uid| &self.units[uid])
            .filter(|unit| {
                unit.owner == city.owner
                    && military
                        .get(unit.kind.id() as usize)
                        .copied()
                        .unwrap_or(false)
            })
            .map(|unit| unit.formation)
            .max()
    }

    /// Whether a unit on `pos` may be some city's garrison, so that a step onto
    /// it or off it can change what a city yields.
    pub(crate) fn holds_a_garrison(&self, pos: Pos) -> bool {
        self.city_at(pos).is_some() || self.defending_district_at(pos).is_some()
    }

    /// The most wall missing from the City Center or from any one of the
    /// city's defending districts. Repair Outer Defenses mends them side by
    /// side: with both broken the live menu priced the larger gap (21 offers
    /// of 21), and with the City Center's wall whole it priced the
    /// district's (100 of 100, 91 Deity games of 2026-12-18..24).
    pub(crate) fn broken_wall(&self, city: &City) -> i32 {
        let whole = self.city_max_wall_hp(city);
        if whole <= 0 {
            return 0;
        }
        self.defending_districts(city)
            .map(|fort| whole - fort.wall_hp)
            .fold(whole - city.wall_hp, i32::max)
            .max(0)
    }

    /// The Production Repair Outer Defenses takes in `city` as it stands.
    pub(crate) fn wall_repair_production(&self, city: &City) -> f64 {
        let a_point_mends = self.rules.parameters.combat_heal_city_outer_defenses;
        f64::from(self.broken_wall(city)) / a_point_mends
    }

    /// What the game's menu asks for Repair Outer Defenses. The work goes by the
    /// wall and not by this, but this is what a finished repair is taken to have
    /// cost: on Online half of what went in.
    pub(super) fn wall_repair_price(&self, city: &City) -> f64 {
        let price = self.wall_repair_production(city).floor();
        self.game_speed.scale(price).floor()
    }

    /// Whether `city` may work on Repair Outer Defenses: a wall is broken,
    /// nothing that carries one was hit in the last three turns, and no
    /// defending district is pillaged. The live menu never offered it beside
    /// a pillaged Encampment (0 of 149 readings), nor with the City Center in
    /// ruins; those are repaired first, as districts.
    pub(crate) fn wall_repair_on_offer(&self, city: &City) -> bool {
        let quiet = |hit: u32| self.turn.saturating_sub(hit) >= 3;
        self.broken_wall(city) > 0
            && !city.center_pillaged
            && quiet(city.last_attacked)
            && self
                .defending_districts(city)
                .all(|fort| !fort.pillaged && quiet(fort.last_attacked))
            // "Production cannot be applied to anything in tiles containing
            // contamination" (`NUKES_3`).
            && !self.fallout_at(city.pos)
    }

    pub(crate) fn defending_district_state(&self, cid: u32, pos: Pos) -> Option<DefendingDistrict> {
        let city = self.cities.get(&cid)?;
        if let Some(state) = self
            .defending_districts(city)
            .find(|state| state.pos == pos)
        {
            return Some(state);
        }
        // Public legacy city records do not hold a district roster. Their
        // observed tile and inline Encampment pools still identify that actor.
        let tile = self.map.get(pos)?;
        let kind = tile.district?;
        (tile.owner_city == Some(cid) && self.district_is_family(kind, crate::name!("encampment")))
            .then_some(DefendingDistrict {
                kind,
                pos,
                hp: city.encampment_hp,
                wall_hp: city.encampment_wall_hp,
                struck: city.encampment_struck,
                extra_strikes_used: city.encampment_extra_strikes_used,
                last_attacked: city.encampment_last_attacked,
                pillaged: city.encampment_pillaged,
            })
    }

    pub(crate) fn refresh_defending_district_memory(
        &self,
        memory: &mut RememberedCity,
        visible: &impl super::visibility::SightSet,
    ) {
        let Some(city) = self
            .cities
            .get(&memory.id)
            .filter(|city| city.owner == memory.owner)
        else {
            return;
        };
        memory
            .defending_districts
            .retain(|state| !visible.sees_tile(state.pos));
        memory.defending_districts.extend(
            self.defending_districts(city)
                .filter(|state| {
                    visible.sees_tile(state.pos)
                        && !self.district_is_family(state.kind, crate::name!("encampment"))
                })
                .map(DefendingDistrict::remembered),
        );
        memory
            .defending_districts
            .sort_unstable_by_key_shared(|state| state.pos);
    }

    pub(crate) fn set_defending_district_state(&mut self, cid: u32, state: DefendingDistrict) {
        let encampment = self.district_is_family(state.kind, crate::name!("encampment"));
        let city = self
            .cities
            .get_mut(&cid)
            .expect("defending district parent exists");
        if encampment {
            city.encampment_hp = state.hp;
            city.encampment_wall_hp = state.wall_hp;
            city.encampment_struck = state.struck;
            city.encampment_extra_strikes_used = state.extra_strikes_used;
            city.encampment_last_attacked = state.last_attacked;
            city.encampment_pillaged = state.pillaged;
        } else if let Some(previous) = city
            .defending_districts
            .iter_mut()
            .find(|d| d.pos == state.pos)
        {
            *previous = state;
        } else {
            city.defending_districts.push(state);
            city.defending_districts
                .sort_unstable_by_key_shared(|d| d.pos);
        }
    }

    pub(crate) fn defending_district_can_strike(
        &self,
        city: &City,
        state: &DefendingDistrict,
    ) -> bool {
        if self.map.get(state.pos).is_some_and(|tile| tile.pillaged) {
            return false;
        }
        if self.district_is_family(state.kind, crate::name!("encampment")) {
            return self.encampment_can_strike(city);
        }
        state.hp > 0
            && state.wall_hp > 0
            && !state.pillaged
            && (!state.struck
                || state.extra_strikes_used
                    < self.governor_effect(city.owner, city.id, crate::name!("city_extra_strike"))
                        as i32)
    }

    pub(crate) fn defending_district_strike_action(
        &self,
        cid: u32,
        state: &DefendingDistrict,
        target: Pos,
    ) -> Action {
        if self.district_is_family(state.kind, crate::name!("encampment")) {
            Action::EncampmentStrike { city: cid, target }
        } else {
            Action::DistrictStrike {
                city: cid,
                source: state.pos,
                target,
            }
        }
    }

    /// Zero HP remains a military target until melee enters and pillages it.
    pub fn defending_district_at(&self, pos: Pos) -> Option<u32> {
        let tile = self.map.get(pos)?;
        let kind = tile.district?;
        if !self.district_has_defenses(kind) || tile.pillaged {
            return None;
        }
        let cid = tile.owner_city?;
        let state = self.defending_district_state(cid, pos)?;
        (state.kind == kind && !state.pillaged).then_some(cid)
    }

    pub(crate) fn defending_district_strength(&self, cid: u32, pos: Pos) -> f64 {
        let state = self
            .defending_district_state(cid, pos)
            .expect("defending district exists");
        self.district_strength_from_health(cid, pos, state.hp, state.wall_hp)
    }

    /// [`blow_on_a_city`] for a district of 100 hit points.
    pub(super) fn blow_on_an_encampment(&mut self, attack: f64, defense: f64) -> (i32, i32) {
        let garrison = damage(attack, defense, &self.rules.parameters, &mut self.rng);
        let walls = damage(attack, defense, &self.rules.parameters, &mut self.rng);
        (garrison, walls)
    }

    pub(super) fn defending_district_take_damage(
        &mut self,
        cid: u32,
        pos: Pos,
        (damage, on_walls): (i32, i32),
        wall_mult: f64,
        bypass_walls: bool,
    ) {
        let mut state = self
            .defending_district_state(cid, pos)
            .expect("defending district exists");
        let max = self.city_max_wall_hp(&self.cities[&cid]);
        state.last_attacked = self.turn;
        if state.wall_hp > 0 && max > 0 {
            let through = if bypass_walls {
                damage
            } else {
                Self::city_damage_through_walls(damage, state.wall_hp, max)
            };
            state.wall_hp = (state.wall_hp - Self::wall_loss(on_walls, wall_mult)).max(0);
            state.hp -= through;
        } else {
            state.hp -= damage;
        }
        self.set_defending_district_state(cid, state);
    }

    pub(super) fn set_defending_district_hp(&mut self, cid: u32, pos: Pos, hp: i32) {
        let mut state = self
            .defending_district_state(cid, pos)
            .expect("defending district exists");
        state.hp = hp;
        self.set_defending_district_state(cid, state);
    }

    /// Upgrade old saves with an unmodeled fort, preserving all existing
    /// district pools, including a measured zero or a spent attack.
    pub(crate) fn restore_other_defending_districts(&mut self, cid: u32) {
        let city = &self.cities[&cid];
        let max = self.city_max_wall_hp(city);
        let states: Vec<_> = city
            .districts
            .iter()
            .filter(|(kind, _)| {
                self.district_has_defenses(**kind)
                    && !self.district_is_family(*kind, crate::name!("encampment"))
            })
            .map(|(kind, pos)| {
                city.defending_districts
                    .iter()
                    .find(|d| d.kind == *kind && d.pos == *pos)
                    .copied()
                    .unwrap_or_else(|| DefendingDistrict::healthy(*kind, *pos, max))
            })
            .collect();
        self.cities.get_mut(&cid).unwrap().defending_districts = states;
    }
}
