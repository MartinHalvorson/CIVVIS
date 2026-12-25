//! What a city may build now, worked out in one pass over the rule tables.
//!
//! `Game::producible_items` answers from its caches where it can, and from
//! [`Game::fresh_producible_items`] where it cannot. `Game::can_produce` answers for
//! one item. A rule that opens or closes an item belongs in both;
//! `fast_menu_parity_tests` compares them.
//!
//! The order of the list is kept: units, buildings, wonders, repairs, projects, the
//! Corporation's product and districts, each kind in the order of the ruleset.

use super::super::district_sites::CitySiteScan;
use super::*;
use crate::small_list::SmallList;
use std::cell::{Cell, OnceCell};

/// A short list of names with a bit for each, so that a name that is not there is
/// mostly found missing without a search.
pub(super) struct NameSet<const N: usize> {
    mask: u64,
    names: SmallList<Name, N>,
}

impl<const N: usize> NameSet<N> {
    pub(super) fn new() -> Self {
        Self {
            mask: 0,
            names: SmallList::new(ProductionNames::get().city_center),
        }
    }

    #[inline]
    pub(super) fn push(&mut self, name: Name) {
        self.mask |= 1u64 << (name.id() & 63);
        self.names.push(name);
    }

    #[inline]
    fn may_hold(&self, name: Name) -> bool {
        self.mask & (1u64 << (name.id() & 63)) != 0
    }

    #[inline]
    fn contains(&self, name: Name) -> bool {
        self.may_hold(name) && self.names.contains(&name)
    }

    fn count(&self, name: Name) -> usize {
        if !self.may_hold(name) {
            return 0;
        }
        self.names.iter().filter(|&&held| held == name).count()
    }
}

/// What the host's own menu says of this city, on a live board.
struct HostGate<'a> {
    blocked: Option<&'a BTreeSet<String>>,
    offered: Option<&'a BTreeMap<String, HostMenuEntry>>,
}

impl HostGate<'_> {
    fn allows(&self, city: &City, item: &Item) -> bool {
        if let Some(blocked) = self.blocked {
            if blocked.contains(Game::production_block_key(item).as_str()) {
                return false;
            }
        }
        let Some(offered) = self.offered.filter(|_| Game::host_menu_gates(item)) else {
            return true;
        };
        let key = Game::production_key(item);
        offered.contains_key(key.to_block_string().as_str())
            || city
                .queue
                .iter()
                .any(|queued| Game::production_key(queued) == key)
    }
}

/// Which formations the city can train at once: a pair, then a three.
#[derive(Default)]
struct Formations {
    /// Corps, Army.
    land: [bool; 2],
    /// Fleet, Armada.
    sea: [bool; 2],
}

/// The families of the districts at work in the city.
struct WorkingDistricts {
    all: NameSet<16>,
    /// Without those an enemy unit stands on.
    unoccupied: NameSet<16>,
}

/// One city being asked what it may build, and what every item asks of it.
struct Menu<'a> {
    game: &'a Game,
    pid: usize,
    cid: u32,
    city: &'a City,
    player: &'a Player,
    tables: &'a ProductionRuleTables,
    names: &'static ProductionNames,
    is_arena: bool,
    minor_or_barb: bool,
    city_owned: bool,
    /// Whether a paused order holds strategic resources already.
    has_commitments: bool,
    host: HostGate<'a>,
    /// The player's technologies and civics as bits, where they fit.
    bits: Option<(u128, u128)>,
    /// The same with `NO_BIT` set, so that one shift answers for an item. `None` for
    /// a ruleset with more technologies or civics than there are bits.
    unlock_bits: Option<(u128, u128)>,
    /// `None` for a city-state, the barbarians and a civilization the ruleset does not
    /// list: they have nothing of their own.
    civ: Option<Name>,
    civ_idx: Option<usize>,
    society: Option<&'a str>,
    /// Every building in the city, and what each one replaces.
    built: NameSet<48>,
    /// The family of every district in the city.
    districts: NameSet<16>,
    built_specialties: usize,
    unit_replacements: SmallList<(Name, Name), 4>,
    stockpiles: [Cell<f64>; 16],
    uses_civ6: OnceCell<bool>,
    launches_ships: OnceCell<bool>,
    site_scan: OnceCell<CitySiteScan>,
}

impl Game {
    /// Works out [`Self::producible_items`] from the board, whatever the caches hold.
    pub(super) fn fresh_producible_items(&self, pid: usize, cid: u32) -> Vec<Item> {
        // Every unit, building, district and wonder in the ruleset is offered
        // to the same city in turn, and each offer re-asks that city the same
        // things.
        let _memo = self.city_yields_query_memo();
        let menu = Menu::of(self, pid, cid);
        let mut items = Vec::new();
        menu.add_units(&mut items);
        if !menu.is_arena {
            let working = menu.working_districts();
            menu.add_buildings(&working, &mut items);
            menu.add_wonders(&mut items);
            self.push_producible_repairs(pid, cid, &mut items);
            if !menu.city.ruined.is_empty() {
                items.extend(self.producible_wonder_repairs(pid, cid));
            }
            menu.add_projects(&working, &mut items);
            menu.add_product(&mut items);
            menu.add_districts(&mut items);
        }
        self.query_memo
            .producible
            .borrow_mut()
            .insert((pid, cid), items.clone());
        items
    }
}

impl<'a> Menu<'a> {
    fn of(game: &'a Game, pid: usize, cid: u32) -> Self {
        let tables = ProductionRuleTables::get(&game.rules);
        let names = ProductionNames::get();
        let (city, player) = (&game.cities[&cid], &game.players[pid]);
        let minor_or_barb = !player.is_major();
        let bits = game.player_tech_civic_bits(pid);
        let civ_idx = if minor_or_barb {
            None
        } else {
            game.player_civ_and_pantheon_idx(pid)
                .and_then(|(civ_idx, _)| civ_idx)
        };
        let mut menu = Self {
            game,
            pid,
            cid,
            city,
            player,
            tables,
            names,
            is_arena: game.is_arena(),
            minor_or_barb,
            city_owned: city.owner == pid,
            has_commitments: !city.strategic_resource_commitments.is_empty(),
            host: HostGate {
                blocked: game.blocked_production.get(&cid).filter(|s| !s.is_empty()),
                offered: game.host_buildable.get(&cid),
            },
            bits,
            unlock_bits: bits
                .filter(|_| tables.all_fit_bits)
                .map(|(techs, civics)| (techs | 1u128 << NO_BIT, civics | 1u128 << NO_BIT)),
            civ: civ_idx.map(|idx| tables.civ_names[idx]),
            civ_idx,
            society: player.secret_society.as_deref(),
            built: NameSet::new(),
            districts: NameSet::new(),
            built_specialties: 0,
            unit_replacements: SmallList::new((names.city_center, names.city_center)),
            stockpiles: [const { Cell::new(f64::NAN) }; 16],
            uses_civ6: OnceCell::new(),
            launches_ships: OnceCell::new(),
            site_scan: OnceCell::new(),
        };
        menu.read_city();
        menu.read_unit_replacements();
        menu
    }

    fn read_city(&mut self) {
        for &building in &self.city.buildings {
            self.built.push(building);
            if let Some(replaced) = self.tables.building_replaces_of(building) {
                self.built.push(replaced);
            }
        }
        for (district, positions) in &self.city.districts.0 {
            if positions.is_empty() {
                continue;
            }
            self.districts.push(self.family_of(*district));
            let specialty = self.tables.district_specialty.get(district.id() as usize);
            if specialty.is_some_and(|&specialty| specialty) {
                self.built_specialties += positions.len();
            }
        }
    }

    /// The units this player trains in place of others: `(instead of, this)`.
    fn read_unit_replacements(&mut self) {
        if self.minor_or_barb || (self.is_arena && !self.game.tactics.unique_units) {
            return;
        }
        // A leader's own unit another leader of the same civilization lacks.
        let withheld = self.game.withheld_leader_unit(self.pid);
        let kept = withheld.map(|(base, _)| base);
        if let Some((base, unique)) = withheld {
            self.unit_replacements.push((unique, base));
        }
        let Some(idx) = self.civ_idx.filter(|_| self.uses_civ6()) else {
            return;
        };
        for &(base, unique) in self.tables.civ_unit_repls[idx].iter() {
            if kept != Some(base) {
                self.unit_replacements.push((base, unique));
            }
        }
    }

    fn replacement_of(&self, unit: Name) -> Name {
        self.unit_replacements
            .iter()
            .find(|&&(base, _)| base == unit)
            .map_or(unit, |&(_, unique)| unique)
    }

    #[inline]
    fn family_of(&self, district: Name) -> Name {
        self.tables
            .district_family_of(district)
            .unwrap_or_else(|| self.game.district_family(district))
    }

    /// Whether the player has the technology and the civic with these bits. `needs`
    /// names them, for a ruleset whose technologies outnumber the bits.
    #[inline]
    fn unlocked(
        &self,
        tech_bit: u8,
        civic_bit: u8,
        needs: impl FnOnce() -> (Option<Name>, Option<Name>),
    ) -> bool {
        if let Some((techs, civics)) = self.unlock_bits {
            return ((techs >> tech_bit) & (civics >> civic_bit)) & 1 != 0;
        }
        bit_unlocked(self.bits, tech_bit, civic_bit).unwrap_or_else(|| {
            let (tech, civic) = needs();
            self.game
                .unlocked_with_bits(self.pid, self.bits, &tech, &civic)
        })
    }

    #[inline]
    fn uses_civ6(&self) -> bool {
        *self
            .uses_civ6
            .get_or_init(|| self.game.uses_civ6_content(self.pid))
    }

    /// Whether an item kept for one civilization, or for none, is open to this one.
    #[inline]
    fn is_ours(&self, unique_to: Option<Name>) -> bool {
        unique_to.is_none() || (unique_to == self.civ && self.uses_civ6())
    }

    /// Whether the city has a place to train the unit (`Game::training_places`).
    #[inline]
    fn has_a_place_for(&self, unit: &UnitFastMeta) -> bool {
        if self.city.center_pillaged {
            return self.game.has_training_place(self.city, unit.name);
        }
        unit.flags & U_SEA == 0
            || *self
                .launches_ships
                .get_or_init(|| self.game.city_launches_ships(self.city))
    }

    #[inline]
    fn host_allows(&self, item: &Item) -> bool {
        (self.host.blocked.is_none() && self.host.offered.is_none())
            || self.host.allows(self.city, item)
    }

    fn has_buildings(&self, all: &[Name], any: &[Name]) -> bool {
        all.iter().all(|&building| self.built.contains(building))
            && (any.is_empty() || any.iter().any(|&building| self.built.contains(building)))
    }

    /// The rows of a table that hold nothing kept for another civilization.
    fn our_rows(&self, generic: &'a [u16], by_civ: &'a [Box<[u16]>]) -> &'a [u16] {
        self.civ_idx.map_or(generic, |idx| &by_civ[idx])
    }

    // Units.

    fn add_units(&self, items: &mut Vec<Item>) {
        if !self.city_owned && !self.has_commitments {
            return;
        }
        let formations = self.formations();
        let tables = self.tables;
        if self.has_commitments {
            // A paused order may be for a unit that is not this player's to begin.
            for unit in tables.buildable_unit_meta.iter() {
                self.add_unit(unit, &formations, items);
            }
            return;
        }
        for &row in self.our_rows(&tables.generic_unit_indices, &tables.civ_unit_indices) {
            let unit = &tables.buildable_unit_meta[usize::from(row)];
            self.add_unit(unit, &formations, items);
        }
    }

    /// The unit alone, then as a pair, then as a three.
    fn add_unit(&self, unit: &UnitFastMeta, formations: &Formations, items: &mut Vec<Item>) {
        // A unit still locked is offered in no form, whatever has been paid.
        let unlocked = self.unlocked(unit.tech_bit, unit.civic_bit, || {
            let spec = &self.game.rules.units[unit.name];
            (spec.tech, spec.civic)
        });
        if !unlocked || !self.has_a_place_for(unit) {
            return;
        }
        let may_train = self.may_train(unit);
        if may_train {
            items.push(Item::Unit { unit: unit.name });
        }
        let fights = U_CAN_FORMATIONS | U_MILITARY;
        if unit.flags & (fights | U_AIR) != fights {
            return;
        }
        let ready = if unit.flags & U_SEA != 0 {
            formations.sea
        } else {
            formations.land
        };
        for (formation, ready) in (1..=2).zip(ready) {
            let item = Item::Formation {
                unit: unit.name,
                formation,
            };
            if ready && self.may_train_formation(unit, may_train, &item) {
                items.push(item);
            }
        }
    }

    fn formations(&self) -> Formations {
        // Every formation needs one of these, even a paused order with
        // resources already committed. Such an order can still qualify
        // when a fresh single unit would fail its own check.
        let (game, pid, names) = (self.game, self.pid, self.names);
        if self.player.is_minor {
            return Formations::default();
        }
        let has_ikanda = || {
            self.city.districts.0.iter().any(|(district, positions)| {
                *district == names.ikanda
                    && positions
                        .iter()
                        .any(|&pos| game.district_is_active(self.city, district, pos))
            })
        };
        let on_land = self.built.contains(names.military_academy) || has_ikanda();
        let at_sea = self.built.contains(names.seaport);
        if !on_land && !at_sea {
            return Formations::default();
        }
        let pairs = game.tree_effect(pid, names.corps_fleets) > 0.0;
        let threes = game.tree_effect(pid, names.armies_armadas) > 0.0;
        // Some civilizations have a kind of formation early, from a civic.
        let early = |effect: Name, civic: Name| {
            game.civ_effect(pid, effect) > 0.0 && game.has_civic_with_bits(pid, self.bits, civic)
        };
        let early_corps = || early(names.land_corps_civic_mercenaries, names.mercenaries);
        let early_army = || early(names.land_army_civic_nationalism, names.nationalism);
        let early_ships =
            at_sea && early(names.naval_formation_civic_mercantilism, names.mercantilism);
        Formations {
            land: [
                on_land && (pairs || early_corps()),
                on_land && (threes || early_army()),
            ],
            sea: [
                at_sea && (pairs || early_ships),
                at_sea && (threes || early_ships),
            ],
        }
    }

    /// Whether the city may train an unlocked unit it has a place for on its own.
    fn may_train(&self, unit: &UnitFastMeta) -> bool {
        let name = unit.name;
        let item = Item::Unit { unit: name };
        self.city_owned
            && unit.flags & (U_RELIGIOUS | U_ROCK_OR_NAT) == 0
            && !self.is_obsolete(unit)
            && self.is_ours(unit.unique_to)
            && !(name == self.names.settler
                && (self.player.is_minor || self.settling_is_forbidden()))
            && !(self.city.pop < 2 && self.game.unit_needs_two_citizens(name))
            && (!self.is_arena || self.game.arena_allows_production(&item))
            && self.host_allows(&item)
            && unit
                .requires_building
                .is_none_or(|building| self.built.contains(building))
            && unit.requires_district_fam.is_none_or(|family| {
                family == self.names.city_center || self.districts.contains(family)
            })
            && self.replacement_of(name) == name
            && !self.successor_is_open(unit)
            && (name != self.names.spy || self.game.can_produce_spy_unit(self.pid, self.cid, name))
            && (name != self.names.trader || self.has_trader_slot())
            && unit.requires_resource.is_none_or(|resource| {
                self.is_committed(&item) || self.has_resource_for(&item, resource)
            })
    }

    fn may_train_formation(&self, unit: &UnitFastMeta, may_train: bool, item: &Item) -> bool {
        (!self.is_arena || self.game.arena_allows_production(item))
            && self.host_allows(item)
            && (self.is_committed(item)
                || (may_train
                    && unit
                        .requires_resource
                        .is_none_or(|resource| self.has_resource_for(item, resource))))
    }

    fn is_obsolete(&self, unit: &UnitFastMeta) -> bool {
        bit_has_tech(self.bits, unit.obsolete_tech_bit).unwrap_or_else(|| {
            let tech = self.game.rules.units[unit.name].obsolete_tech;
            tech.is_some_and(|tech| self.game.has_tech_with_bits(self.pid, self.bits, tech))
        }) || self.game.civic_retires(self.pid, self.bits, unit)
    }

    fn settling_is_forbidden(&self) -> bool {
        (!self.player.policies.is_empty()
            || !self.player.attached_modifiers.is_empty()
            || self.game.query_memo.policy_reads_on.get())
            && self.game.policy_effect(self.pid, self.names.no_settling) > 0.0
    }

    /// Whether the city could train what this unit upgrades to, which then takes its
    /// place on the list.
    fn successor_is_open(&self, unit: &UnitFastMeta) -> bool {
        let Some(base) = unit.upgrade_to else {
            return false;
        };
        let successor = self.replacement_of(base);
        self.tables.unit_meta(successor).is_some_and(|next| {
            next.flags & U_BUILDABLE != 0
                && self.unlocked(next.tech_bit, next.civic_bit, || {
                    let spec = &self.game.rules.units[successor];
                    (spec.tech, spec.civic)
                })
                && next.requires_resource.is_none_or(|resource| {
                    self.game.city_affords_unit(self.cid, successor, resource)
                })
        })
    }

    fn is_committed(&self, item: &Item) -> bool {
        self.has_commitments && self.game.unit_resource_is_committed(self.cid, item)
    }

    fn has_resource_for(&self, item: &Item, resource: Name) -> bool {
        let cost = self.game.unit_resource_cost(self.cid, item);
        cost <= 0.0 || self.stockpile(resource) + f64::EPSILON >= cost
    }

    fn stockpile(&self, resource: Name) -> f64 {
        if self.player.strategic_resources.is_empty() {
            return 0.0;
        }
        let read = || self.game.strategic_stockpile(self.pid, resource);
        let slot = self.tables.resource_slot_of(resource);
        let Some(kept) = slot.and_then(|slot| self.stockpiles.get(slot)) else {
            return read();
        };
        if kept.get().is_nan() {
            kept.set(read());
        }
        kept.get()
    }

    // Buildings.

    fn working_districts(&self) -> WorkingDistricts {
        let game = self.game;
        let at_war = game.war_mask_cached(self.pid) != Some(0);
        let mut working = WorkingDistricts {
            all: NameSet::new(),
            unoccupied: NameSet::new(),
        };
        for (district, positions) in &self.city.districts.0 {
            let family = self.family_of(*district);
            for &pos in positions {
                if !game.district_is_active(self.city, *district, pos) {
                    continue;
                }
                working.all.push(family);
                let occupied = at_war
                    && game.unit_ids_at(pos).iter().any(|unit| {
                        let owner = game.units[unit].owner;
                        owner != self.pid && game.is_at_war(self.pid, owner)
                    });
                if !occupied {
                    working.unoccupied.push(family);
                }
            }
        }
        working
    }

    fn add_buildings(&self, working: &WorkingDistricts, items: &mut Vec<Item>) {
        let tables = self.tables;
        let rows = self.our_rows(
            &tables.generic_building_indices,
            &tables.civ_building_indices,
        );
        for &row in rows {
            let building = &tables.producible_building_meta[usize::from(row)];
            if self.may_build(building, working) {
                items.push(Item::Building {
                    building: building.name,
                });
            }
        }
    }

    fn may_build(&self, building: &ProducibleBuildingMeta, working: &WorkingDistricts) -> bool {
        let (game, pid, city, name) = (self.game, self.pid, self.city, building.name);
        let (flags, traits) = (building.flags, building.extra_flags);
        // A building of a secret society is buildable for its members alone.
        let is_buildable = traits & BX_BUILDABLE != 0;
        if !is_buildable && self.society.is_none() {
            return false;
        }
        let district = building.district_family;
        let has_its_district = if district == self.names.city_center {
            !city.center_pillaged
        } else {
            working.unoccupied.contains(district)
        };
        if !has_its_district {
            return false;
        }
        let unlocked = self.unlocked(building.tech_bit, building.civic_bit, || {
            let spec = &game.rules.buildings[name];
            (spec.tech, spec.civic)
        });
        if !unlocked
            || (self.built.may_hold(name) && city.buildings.contains(&name))
            || self.building_is_replaced(name)
        {
            return false;
        }
        let societies = flags & B_REQ_SOCIETY_MASK;
        if societies & !self.society.and_then(society_bit).unwrap_or(0) != 0 {
            return false;
        }
        if !self.is_ours(building.unique_to)
            || building
                .single_req
                .is_some_and(|required| !self.built.contains(required))
        {
            return false;
        }
        let has_complex_needs = traits & BX_COMPLEX_REQS != 0;
        if has_complex_needs || !is_buildable {
            let spec = &game.rules.buildings[name];
            if has_complex_needs
                && (!self.has_buildings(&spec.requires, &spec.requires_any)
                    || spec
                        .excludes
                        .iter()
                        .any(|&other| self.built.contains(other))
                    || !game.government_tier_reached(pid, spec.government_tier))
            {
                return false;
            }
            if !is_buildable && Game::building_required_society(spec) != self.society {
                return false;
            }
        }
        let item = Item::Building { building: name };
        game.can_produce_building_special_checks(pid, self.cid, city, &item, building)
            && self.host_allows(&item)
    }

    fn has_trader_slot(&self) -> bool {
        self.game
            .has_trader_slot(self.pid, self.cid, TradersInTraining::Count)
    }

    /// Whether one of this player's own buildings stands in the place of this one.
    fn building_is_replaced(&self, building: Name) -> bool {
        let replacers = self
            .tables
            .building_replaced_by_meta
            .get(building.id() as usize);
        replacers.is_some_and(|replacers| {
            replacers.iter().any(|&(civ, society)| {
                (civ.is_some() && self.is_ours(civ))
                    || (society.is_some() && society == self.society)
            })
        })
    }

    // Wonders.

    /// The city's sites for wonders and districts, looked for in one pass over its
    /// tiles and their neighbours, when the first of either asks.
    fn site_scan(&self) -> &CitySiteScan {
        self.site_scan.get_or_init(|| {
            let bits = if self.city_owned {
                self.bits
            } else {
                self.game.player_tech_civic_bits(self.city.owner)
            };
            self.game.build_city_site_scan(self.city, bits)
        })
    }

    fn add_wonders(&self, items: &mut Vec<Item>) {
        if self.player.is_minor || !self.city_owned {
            return;
        }
        let game = self.game;
        // Where the host has listed a wonder's sites, it has asked the city for the
        // religion and the buildings the wonder needs.
        let host_lists_sites = !game.host_wonder_sites.is_empty();
        let mut standing: Option<NameSet<32>> = None;
        for wonder in self.tables.wonder_meta.iter() {
            let name = wonder.name;
            if !host_lists_sites && wonder.founded_religion && self.player.religion.is_none() {
                continue;
            }
            let unlocked = self.unlocked(wonder.tech_bit, wonder.civic_bit, || {
                let spec = &game.rules.wonders[name];
                (spec.tech, spec.civic)
            });
            if !unlocked {
                continue;
            }
            let spec = &game.rules.wonders[name];
            if (!host_lists_sites
                && !self.has_buildings(&spec.requires_buildings, &spec.requires_any_buildings))
                || standing
                    .get_or_insert_with(|| game.standing_wonders())
                    .contains(name)
            {
                continue;
            }
            // The host's menu names a wonder without its place.
            let anywhere = Item::Wonder {
                wonder: name,
                pos: self.city.pos,
            };
            if !self.host_allows(&anywhere) {
                continue;
            }
            if !host_lists_sites && !self.site_scan().has_offgrid {
                game.push_producible_wonders_from_scan(
                    self.city,
                    self.site_scan(),
                    name,
                    spec,
                    items,
                );
                continue;
            }
            let sites = game.wonder_sites_for(self.cid, name, spec, !host_lists_sites);
            items.extend(
                sites
                    .into_iter()
                    .take(2)
                    .map(|pos| Item::Wonder { wonder: name, pos }),
            );
        }
    }

    // Projects and products.

    fn add_projects(&self, working: &WorkingDistricts, items: &mut Vec<Item>) {
        if !self.city_owned {
            return;
        }
        let has_walls = self.game.city_max_wall_hp(self.city) > 0;
        for project in self.tables.project_meta.iter() {
            let item = Item::Project {
                project: project.name,
            };
            let is_open = if project.flags & P_IS_REPAIR != 0 {
                has_walls && self.game.can_produce(self.pid, self.cid, &item)
            } else {
                !self.minor_or_barb && self.may_run(project, working) && self.host_allows(&item)
            };
            if is_open {
                items.push(item);
            }
        }
    }

    fn may_run(&self, project: &ProjectMeta, working: &WorkingDistricts) -> bool {
        let (game, pid, name, flags) = (self.game, self.pid, project.name, project.flags);
        let slice = |names: &'a [Name], (start, len): (u16, u16)| {
            &names[usize::from(start)..usize::from(start + len)]
        };
        // A project that names no district is worked on in the City Center.
        let has_center = !self.city.center_pillaged;
        if project.main_district_fam.is_none() && !has_center {
            return false;
        }
        if let Some(district) = project.main_district_fam {
            let works = |family: Name| {
                if family == self.names.city_center {
                    has_center
                } else {
                    working.all.contains(family)
                }
            };
            let others = slice(
                &self.tables.project_alt_district_fams,
                project.alt_district_range,
            );
            if !works(district) && !others.iter().any(|&family| works(family)) {
                return false;
            }
        }
        let unlocked = self.unlocked(project.tech_bit, project.civic_bit, || {
            let spec = &game.rules.projects[name];
            (spec.tech, spec.civic)
        });
        let done = &self.player.science_projects;
        if !unlocked || (flags & P_REPEATABLE == 0 && done.contains(name.as_str())) {
            return false;
        }
        if game.ai_space_tech_floor.is_some()
            && !game.space_project_tech_floor_met(pid, name.as_str())
        {
            return false;
        }
        if flags & P_REQUIRES_HOST_COMP != 0
            && !game.rules.projects[name]
                .host_competition_kinds()
                .any(|kind| game.host_competition(pid, kind).is_some())
        {
            return false;
        }
        if flags & P_IS_LASER != 0
            && game.tree_effect(pid, self.names.laser_station_projects) <= 0.0
        {
            return false;
        }
        if flags & P_HAS_REQ_PROJECTS != 0
            && !game.rules.projects[name]
                .requires
                .iter()
                .all(|required| done.contains(required.as_str()))
        {
            return false;
        }
        if flags & P_COSTS_RESOURCE != 0 && !game.project_resource_ready(pid, self.cid, name) {
            return false;
        }
        let buildings = slice(
            &self.tables.project_req_buildings,
            project.req_building_range,
        );
        self.has_buildings(buildings, &[])
            && project
                .converted_plant
                .is_none_or(|target| self.power_plant().is_some_and(|plant| plant != target))
    }

    fn power_plant(&self) -> Option<Name> {
        let plants = [
            self.names.coal_power_plant,
            self.names.oil_power_plant,
            self.names.nuclear_power_plant,
        ];
        let buildings = &self.city.buildings;
        buildings
            .iter()
            .find(|building| plants.contains(building))
            .copied()
    }

    /// What a Corporation in the city makes, in the mode that has them.
    fn add_product(&self, items: &mut Vec<Item>) {
        if self.minor_or_barb || self.game.game_modes.is_empty() {
            return;
        }
        if let Some((resource, true)) = self.game.city_active_economic_improvement(self.city) {
            let product = Item::Product { product: resource };
            if self.game.can_produce(self.pid, self.cid, &product) {
                items.push(product);
            }
        }
    }

    // Districts.

    fn add_districts(&self, items: &mut Vec<Item>) {
        let (game, city, names) = (self.game, self.city, self.names);
        // Reuse the precomputed city district families and single-pass site
        // scan so districts blocked by specialty cap, per-city limit, or
        // exclusions skip site evaluation and eligible districts avoid
        // per-district `owned_tiles` scans, `Vec<Pos>` allocations, and
        // full-site sorts. Where the host has listed the sites, it has asked all that.
        let scan = game
            .host_district_sites
            .is_empty()
            .then(|| self.site_scan());
        let specialties_are_full = scan.is_some_and(|scan| {
            self.built_specialties + scan.foundation_specialty_count
                >= game.city_specialty_district_capacity(city)
        });
        let scan_has_sites =
            |scan: &&CitySiteScan| game.host_district_plots.is_empty() && !scan.has_offgrid;
        let has_barrier = city.buildings.contains(&names.flood_barrier)
            && !city.pillaged_buildings.contains(&names.flood_barrier);
        let wants_dry_pad =
            game.host_observed.is_empty() && game.victory_conditions.science && !has_barrier;
        let tables = self.tables;
        let rows = self.our_rows(
            &tables.generic_district_indices,
            &tables.civ_district_indices,
        );
        for &row in rows {
            let district = &tables.buildable_district_meta[usize::from(row)];
            let name = district.name;
            let unlocked = self.unlocked(district.tech_bit, district.civic_bit, || {
                let spec = &game.rules.districts[name];
                (spec.tech, spec.civic)
            });
            if !unlocked || self.district_is_replaced(name) || !self.is_ours(district.unique_to) {
                continue;
            }
            let may_begin = scan.is_none_or(|scan| {
                !(district.specialty && specialties_are_full) && self.has_room_for(district, scan)
            });
            let is_begun = || {
                scan.is_some_and(|scan| scan.foundations.iter().any(|&(_, begun, _)| begun == name))
            };
            if !may_begin && !is_begun() {
                continue;
            }
            let wants_dry_pad = wants_dry_pad && name == names.spaceport;
            if let Some(scan) = scan.filter(scan_has_sites) {
                let spec = &game.rules.districts[name];
                game.push_producible_district_from_scan(
                    city,
                    scan,
                    name,
                    spec,
                    may_begin,
                    wants_dry_pad,
                    items,
                );
            } else {
                self.add_district_sites(name, wants_dry_pad, items);
            }
        }
    }

    /// Whether one of this player's own districts stands in the place of this one.
    fn district_is_replaced(&self, district: Name) -> bool {
        let replacers = self
            .tables
            .district_replaced_by_civ
            .get(district.id() as usize);
        replacers.is_some_and(|civs| civs.iter().any(|&civ| self.is_ours(Some(civ))))
    }

    /// Whether the city's other districts, standing or begun, leave room for this one.
    fn has_room_for(&self, district: &BuildableDistrictMeta, scan: &CitySiteScan) -> bool {
        let begun = |family: Name| {
            let families = scan.foundations.iter().map(|&(_, _, family)| family);
            families.filter(|&other| other == family).count()
        };
        let family = district.family;
        if district
            .max_per_city
            .is_some_and(|limit| self.districts.count(family) + begun(family) >= usize::from(limit))
        {
            return false;
        }
        let is_there = |family: Name| self.districts.contains(family) || begun(family) > 0;
        if let Some(excluded) = district.single_exclude_fam {
            return !is_there(excluded);
        }
        !district.has_complex_excludes
            || !self.game.rules.districts[district.name]
                .excludes
                .iter()
                .any(|&excluded| is_there(self.family_of(excluded)))
    }

    /// The sites already begun, then the two that would yield the most.
    fn add_district_sites(&self, name: Name, wants_dry_pad: bool, items: &mut Vec<Item>) {
        let sites = self.game.district_sites(self.cid, name);
        if let [pos] = sites[..] {
            items.push(Item::District {
                district: name,
                pos,
            });
            return;
        }
        // Rank the sites on values taken once each. Deriving a site's
        // yields means walking its neighbours for adjacency, and a
        // comparator that re-derives both sides pays that for every
        // comparison in the sort rather than for every site.
        let mut ranked: Vec<(bool, f64, Pos)> = sites
            .into_iter()
            .map(|site| {
                (
                    self.game.map.tiles[&site].district_foundation.is_some(),
                    self.game.district_yields(name, site).total(),
                    site,
                )
            })
            .collect();
        ranked.sort_by_shared(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.partial_cmp(&a.1).unwrap())
                .then(a.2.cmp(&b.2))
        });
        // Leave the usual two fresh options in place. In the model,
        // also expose one legal dry Spaceport option to the selectors
        // when the city's unprotected top sites might later flood.
        let is_dry = |&&(begun, _, pos): &&(bool, f64, Pos)| {
            let tile = &self.game.map.tiles[&pos];
            !begun && tile.coastal_lowland == 0 && !tile.flooded && !tile.submerged
        };
        let dry_pad = if wants_dry_pad {
            ranked.iter().find(is_dry).map(|&(_, _, pos)| pos)
        } else {
            None
        };
        let mut fresh_sites = 0usize;
        for (begun, _, pos) in ranked {
            if !begun && fresh_sites >= 2 && Some(pos) != dry_pad {
                continue;
            }
            items.push(Item::District {
                district: name,
                pos,
            });
            fresh_sites += usize::from(!begun);
        }
    }
}

#[cfg(test)]
mod tests {
    /// The menu reads what is a civilization's own by its place in `Rules::civs`.
    #[test]
    fn every_civilization_with_something_of_its_own_is_listed() {
        let rules = crate::rules::Rules::shared();
        let units = rules.units.values().map(|spec| &spec.unique_to);
        let buildings = rules.buildings.values().map(|spec| &spec.unique_to);
        let districts = rules.districts.values().map(|spec| &spec.unique_to);
        let mut owners: Vec<&str> = units
            .chain(buildings)
            .chain(districts)
            .filter_map(|owner| owner.as_deref())
            .collect();
        owners.sort_unstable();
        owners.dedup();
        assert!(owners.len() > 30, "{owners:?}");
        for owner in owners {
            assert!(rules.civs.position_str(owner).is_some(), "{owner}");
        }
    }
}
