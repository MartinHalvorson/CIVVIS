//! Where a city trains its units, what keeps it from buying one, and where a new unit
//! first stands (docs/FIDELITY.md, "Where a new unit starts").
use super::*;

/// Which layers of a city still have room for a bought unit
/// ([`Game::purchase_slot_open`]), read once for a whole menu.
pub(in crate::game) struct PurchaseSlots {
    soldier: bool,
    civilian: bool,
    support: bool,
    /// The City Center is in ruins or contaminated, and each kind has its own answer.
    ask_each: bool,
}

impl Game {
    /// The places where `city` can train a `kind`, in the order it uses them: a ship in the
    /// Harbor and a soldier in the Encampment, each before the City Center, and everyone
    /// else in the Center alone. A Center in ruins trains nobody, and a contaminated one
    /// only Builders. Aircraft have bases of their own ([`Game::place_new_unit`]).
    pub(in crate::game) fn training_places(&self, city: &City, kind: Name) -> [Option<Pos>; 2] {
        let spec = &self.rules.units[kind];
        let ship = spec.domain.as_deref() == Some("sea");
        let family = if ship {
            Some(crate::name!("harbor"))
        } else if spec.class == "military"
            || (city.center_pillaged && kind == crate::name!("military_engineer"))
        {
            Some(crate::name!("encampment"))
        } else {
            None
        };
        let district = family
            .and_then(|family| self.city_active_district_family_position(city, family))
            .filter(|pos| !self.fallout_at(*pos));
        let center = if self.fallout_at(city.pos) {
            kind == crate::name!("builder")
        } else {
            !city.center_pillaged && (!ship || self.city_is_coastal(city))
        };
        [district, center.then_some(city.pos)]
    }

    /// Whether `city` has a place to train a `kind`.
    pub(in crate::game) fn has_training_place(&self, city: &City, kind: Name) -> bool {
        self.rules.units[kind].domain.as_deref() == Some("air")
            || self.training_places(city, kind).iter().any(Option::is_some)
    }

    /// Whether `city` trains and buys ships: its City Center touches water, a lake's
    /// included, or it has a working Harbor however far inland the Center is.
    pub(in crate::game) fn city_launches_ships(&self, city: &City) -> bool {
        (!city.center_pillaged && self.city_is_coastal(city))
            || self.has_training_place(city, crate::name!("galley"))
    }

    /// Whether a bought `kind` has somewhere to stand: a place that trains it and holds no
    /// unit it may not share a tile with ("Too many units of the same class in this
    /// location."). What the city is working on takes no room, and neither do Aircraft and
    /// religious units, which only a City Center in ruins stops.
    pub(in crate::game) fn purchase_slot_open(&self, city: &City, kind: Name) -> bool {
        let spec = &self.rules.units[kind];
        spec.domain.as_deref() == Some("air")
            || self
                .training_places(city, kind)
                .into_iter()
                .flatten()
                .any(|pos| spec.class == "religious" || self.may_start_at(kind, city.owner, pos))
    }

    pub(in crate::game) fn purchase_slots(&self, city: &City) -> PurchaseSlots {
        let ask_each = city.center_pillaged || self.fallout_at(city.pos);
        let quiet = !ask_each
            && self.unit_ids_at(city.pos).is_empty()
            && !self.great_person_plots.contains_key(&city.pos);
        let open = |kind: Name| quiet || self.purchase_slot_open(city, kind);
        PurchaseSlots {
            soldier: open(crate::name!("warrior")),
            civilian: open(crate::name!("builder")),
            support: open(crate::name!("medic")),
            ask_each,
        }
    }

    /// [`Game::purchase_slot_open`] with the menu's reading of the common layers.
    pub(in crate::game) fn slot_open(
        &self,
        slots: &PurchaseSlots,
        city: &City,
        kind: Name,
        spec: &crate::rules::UnitSpec,
    ) -> bool {
        if slots.ask_each || matches!(spec.domain.as_deref(), Some("sea" | "air")) {
            return self.purchase_slot_open(city, kind);
        }
        match spec.class.as_str() {
            "military" => slots.soldier,
            "support" => slots.support,
            "civilian" => slots.civilian || kind == crate::name!("trader"),
            _ => true,
        }
    }

    /// Whether a new `kind` of `owner`'s may first stand on `pos`: ground it can stand on, or
    /// for a ship one of its own City Centers on the water, with nobody in its way.
    fn may_start_at(&self, kind: Name, owner: usize, pos: Pos) -> bool {
        let Some(tile) = self.map.get(pos) else {
            return false;
        };
        let city = self.city_at(pos).map(|cid| &self.cities[&cid]);
        if !self.rules.is_passable(tile) || city.is_some_and(|city| city.owner != owner) {
            return false;
        }
        let spec = &self.rules.units[kind];
        let great_person = spec.class == "civilian"
            && kind != crate::name!("trader")
            && self.great_person_plots.get(&pos) == Some(&owner);
        if great_person {
            return false;
        }
        // A foreign Trader is travelling its route and holds no tile.
        let trader = crate::name!("trader");
        let ship = spec.domain.as_deref() == Some("sea");
        let port = ship && city.is_some_and(|city| self.city_is_coastal(city));
        (port || self.rules.is_water(tile) == ship)
            && self.unit_ids_at(pos).iter().all(|other| {
                let other = &self.units[other];
                other.kind == trader
                    || (other.owner == owner && !self.shares_stacking_layer(kind, other.kind))
            })
    }

    /// Put a new `kind` in the first of `places` that has room, or else beside them. (The
    /// real game stacks it in the first place all the same, and its owner has to step one of
    /// the two aside.)
    pub(super) fn start_near(&mut self, kind: Name, owner: usize, places: &[Pos]) -> Option<u32> {
        let beside = places.iter().flat_map(|place| self.nbrs(*place));
        let start = places
            .iter()
            .copied()
            .chain(beside)
            .find(|pos| self.may_start_at(kind, owner, *pos))?;
        Some(self.spawn_unit(kind.as_str(), owner, start))
    }

    /// Put a unit that `cid` trained or sold where that city starts its kind.
    pub(in crate::game) fn place_city_unit(&mut self, cid: u32, kind: Name) -> Option<u32> {
        let city = &self.cities[&cid];
        let (owner, center) = (city.owner, city.pos);
        if self.rules.units[kind].domain.as_deref() == Some("air") {
            return self.place_new_unit(kind.as_str(), owner, center);
        }
        let mut places: Vec<Pos> = self
            .training_places(city, kind)
            .into_iter()
            .flatten()
            .collect();
        if places.is_empty() {
            places.push(center);
        }
        self.start_near(kind, owner, &places)
    }
}
