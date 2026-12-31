//! What a city may build now: every item, or whether one named item is among them.
//!
//! [`Game::fresh_producible_items`] lists them, for `Game::producible_items`, and
//! [`Menu::offers`] answers `Game::can_produce` for one item. Both ask the same `may_…`
//! steps, so a rule that opens or closes an item is written once, in its step. Only a
//! district's or a Wonder's site is looked for in two ways: the list takes the best few,
//! and the question is about one.
//!
//! The order of the list is kept: units, buildings, wonders, repairs, projects, the
//! Corporation's product and districts, each kind in the order of the ruleset.

use super::super::district_sites::CitySiteScan;
use super::tables::{Building, District, ProductionTables, Project, Unit};
use super::*;
use crate::small_list::SmallList;
use std::cell::OnceCell;

/// A short list of names with a bit for each, so that a name that is not there is
/// mostly found missing without a search.
pub(super) struct NameList<const N: usize> {
    mask: u64,
    names: SmallList<Name, N>,
}

impl<const N: usize> NameList<N> {
    pub(super) fn new() -> Self {
        Self {
            mask: 0,
            names: SmallList::new(crate::name!("city_center")),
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
    /// What the host has refused to begin here.
    blocked: Option<&'a BTreeSet<String>>,
    /// What it offers: `BuildQueue:CanProduce(hash, false, true)` for every family.
    offered: Option<&'a BTreeMap<String, HostMenuEntry>>,
    /// Where it lets each district stand.
    plots: Option<&'a BTreeMap<Name, BTreeSet<Pos>>>,
}

impl HostGate<'_> {
    fn is_silent(&self) -> bool {
        self.blocked.is_none() && self.offered.is_none() && self.plots.is_none()
    }

    /// What is in the queue is exempt: its head is what the host itself reports as in
    /// production, listed or not.
    fn allows(&self, city: &City, item: &Item) -> bool {
        let key = Game::production_key(item);
        let text = OnceCell::new();
        let text = || text.get_or_init(|| key.to_block_string()).as_str();
        if self.blocked.is_some_and(|blocked| blocked.contains(text())) {
            return false;
        }
        if let Item::District { district, pos } = item {
            let plots = self.plots.and_then(|plots| plots.get(district));
            if plots.is_some_and(|plots| !plots.contains(pos)) && !city.queue.contains(item) {
                return false;
            }
        }
        let Some(offered) = self.offered.filter(|_| Game::host_menu_gates(item)) else {
            return true;
        };
        offered.contains_key(text())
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

/// The families of the districts in the city.
struct StandingDistricts {
    families: NameList<16>,
    specialties: usize,
}

/// The families of the districts at work in the city.
struct WorkingDistricts {
    all: NameList<16>,
    /// Without those held by an enemy that can fight, and without a kind whose first in
    /// the city lies on flooded ground.
    to_build_in: NameList<16>,
}

/// One city being asked what it may build. What several items ask of the city is
/// worked out when the first of them asks.
pub(in crate::game) struct Menu<'a> {
    game: &'a Game,
    pid: usize,
    cid: u32,
    city: &'a City,
    player: &'a Player,
    rules: &'a Rules,
    tables: &'a ProductionTables,
    is_arena: bool,
    minor_or_barb: bool,
    city_owned: bool,
    /// Whether a paused order holds strategic resources already.
    has_commitments: bool,
    /// Whether Traders in training elsewhere take up Trade Routes.
    host: HostGate<'a>,
    /// The player's civilization, if it is one with content of its own.
    civ: Option<Name>,
    society: Option<&'a str>,
    launches_ships: OnceCell<bool>,
    built: OnceCell<NameList<48>>,
    standing: OnceCell<StandingDistricts>,
    working: OnceCell<WorkingDistricts>,
    formations: OnceCell<Formations>,
    site_scan: OnceCell<CitySiteScan>,
}

impl Game {
    /// Works out [`Self::producible_items`] from the board as it is now.
    pub(super) fn fresh_producible_items(&self, pid: usize, cid: u32) -> Vec<Item> {
        // Every unit, building, district and wonder in the ruleset is offered
        // to the same city in turn, and each offer re-asks that city the same
        // things.
        let _memo = self.city_yields_query_memo();
        let menu = Menu::of(self, pid, cid);
        let mut items = Vec::new();
        if menu.is_arena && self.tactics.production == 0 {
            return items;
        }
        menu.add_units(&mut items);
        if !menu.is_arena {
            menu.add_buildings(&mut items);
            menu.add_wonders(&mut items);
            self.push_producible_repairs(pid, cid, &mut items);
            if !menu.city.ruined.is_empty() {
                items.extend(self.producible_wonder_repairs(pid, cid));
            }
            menu.add_projects(&mut items);
            menu.add_product(&mut items);
            menu.add_districts(&mut items);
        }
        if self.city_has_fallout(menu.city) {
            items.retain(|item| !self.contamination_stops(menu.city, item));
        }
        if self.city_ground_is_held(menu.city) {
            items.retain(|item| !self.enemy_stops(menu.city, item));
        }
        items
    }
}

impl<'a> Menu<'a> {
    pub(in crate::game) fn of(game: &'a Game, pid: usize, cid: u32) -> Self {
        let (city, player) = (&game.cities[&cid], &game.players[pid]);
        let minor_or_barb = !player.is_major();
        Self {
            game,
            pid,
            cid,
            city,
            player,
            rules: &game.rules,
            tables: ProductionTables::get(&game.rules),
            is_arena: game.is_arena(),
            minor_or_barb,
            city_owned: city.owner == pid,
            has_commitments: !city.strategic_resource_commitments.is_empty(),
            host: HostGate {
                blocked: game.blocked_production.get(&cid).filter(|s| !s.is_empty()),
                offered: game.host_buildable.get(&cid),
                plots: game.host_district_plots.get(&cid),
            },
            civ: game.civ6_name(pid),
            society: player.secret_society.as_deref(),
            launches_ships: OnceCell::new(),
            built: OnceCell::new(),
            standing: OnceCell::new(),
            working: OnceCell::new(),
            formations: OnceCell::new(),
            site_scan: OnceCell::new(),
        }
    }

    /// Whether the city may build `item` now, in the place it names.
    pub(in crate::game) fn offers(&self, item: &Item) -> bool {
        let (game, rules, tables) = (self.game, self.rules, self.tables);
        // Asked after the city's own rules, which close most of what is asked about: a
        // look at the host's menu makes a text of the item and searches for it, and
        // whether an enemy stands in the way is looked up on the map.
        let is_open_here = || {
            self.allows(item)
                && !(game.city_has_fallout(self.city) && game.contamination_stops(self.city, item))
                && !game.enemy_stops(self.city, item)
        };
        match *item {
            Item::Unit { unit } => tables
                .unit(rules, unit)
                .is_some_and(|unit| self.is_open(&unit) && self.may_train(&unit) && is_open_here()),
            Item::Formation { unit, formation } => tables.unit(rules, unit).is_some_and(|unit| {
                let ready = || {
                    let tier = usize::from(formation).checked_sub(1)?;
                    self.formations_of(&unit).get(tier).copied()
                };
                self.is_open(&unit)
                    && ready() == Some(true)
                    && is_open_here()
                    && self.may_train_formation(&unit, self.may_train_alone(&unit, false), item)
            }),
            Item::Building { building } => {
                tables.building(rules, building).is_some_and(|building| {
                    self.unlocked(&building.spec.tech, &building.spec.civic)
                        && self.may_build(&building, false)
                        && is_open_here()
                })
            }
            Item::Wonder { wonder, pos } => {
                self.is_free_ground(pos)
                    && !self.player.is_minor
                    && rules
                        .wonders
                        .get_interned(wonder)
                        .is_some_and(|spec| game.unlocked(self.pid, &spec.tech, &spec.civic))
                    && is_open_here()
                    && !game.wonder_built_name(wonder)
                    && game.wonder_sites(self.cid, &wonder).contains(&pos)
            }
            Item::Repair { repair, pos } => {
                is_open_here()
                    && game.can_produce_repair(self.pid, self.cid, self.city, item, repair, pos)
            }
            Item::Project { project } => tables
                .project(rules, project)
                .is_some_and(|project| is_open_here() && self.may_run(&project)),
            Item::Product { product } => is_open_here() && self.may_make(product),
            Item::District { district, pos } => {
                self.is_free_ground(pos)
                    && tables
                        .district(rules, district)
                        .is_some_and(|district| self.may_have(&district))
                    && is_open_here()
                    && game.district_sites(self.cid, district).contains(&pos)
            }
        }
    }

    /// [`Game::can_take_over_order`].
    pub(super) fn may_take_over(&self, unit: Name, refund: f64) -> bool {
        self.tables
            .unit(self.rules, unit)
            .is_some_and(|unit| self.is_open(&unit) && self.is_fit_for(&unit, refund))
    }

    /// Whether an active live-host queue head for a strategic-resource unit (or
    /// formation) still meets every non-resource legality check.
    ///
    /// Live Civ VI's `BuildQueue:CanProduce(arg, false, true)` asks whether a
    /// *new* copy can be started from the *remaining* stockpile. Once a city
    /// starts a strategic-resource unit (Man-at-Arms, Knight, Musketman,
    /// Bombard, Frigate, Cavalry, Line Infantry, Cuirassier, Tank, etc.), Civ
    /// VI deducts its upfront resource at queue start and omits the unit from
    /// `city.buildable` (`host_buildable`) whenever remaining stock falls below
    /// its cost, even while the city is legally building it. Explicit host
    /// refusals (`blocked_production`), fallout, enemies on the city,
    /// obsolescence, open successors, and missing city/district/building
    /// prerequisites still reject the queue. Always false outside live mirrored
    /// boards (`host_observed` empty).
    pub(super) fn offers_live_paid_unit(&self, item: &Item) -> bool {
        let (game, rules, tables) = (self.game, self.rules, self.tables);
        if game.host_observed.is_empty()
            || self.city.queue.first() != Some(item)
            || !self.allows(item)
            || (game.city_has_fallout(self.city) && game.contamination_stops(self.city, item))
            || game.enemy_stops(self.city, item)
        {
            return false;
        }
        match *item {
            Item::Unit { unit } => tables.unit(rules, unit).is_some_and(|u| {
                u.spec.requires_resource.is_some()
                    && self.is_open(&u)
                    && !self.is_obsolete(&u)
                    && !self.successor_is_open(&u)
                    && self.is_fit_but_for_its_resource(&u)
            }),
            Item::Formation { unit, formation } => tables.unit(rules, unit).is_some_and(|u| {
                let ready = || {
                    let tier = usize::from(formation).checked_sub(1)?;
                    self.formations_of(&u).get(tier).copied()
                };
                u.spec.requires_resource.is_some()
                    && self.is_open(&u)
                    && !self.is_obsolete(&u)
                    && !self.successor_is_open(&u)
                    && self.is_fit_but_for_its_resource(&u)
                    && ready() == Some(true)
            }),
            _ => false,
        }
    }

    /// Whether the arena, and the host's own menu, let the city build this. An arena
    /// builds what fights and nothing else.
    #[inline]
    fn allows(&self, item: &Item) -> bool {
        (!self.is_arena || self.game.arena_allows_production(item))
            && (self.host.is_silent() || self.host.allows(self.city, item))
    }

    fn queued(&self, kind: impl Fn(&Item) -> bool) -> bool {
        self.city.queue.iter().any(kind)
    }

    /// A known host menu can only admit a listed key or one in the queue.
    /// Both it and the rules iterate by name, so visiting the keys with one
    /// prefix keeps the rules' order. A true flag means we already have the
    /// precise key and checked it against refusals. This applies only to
    /// items without plot restrictions. Arena rules and policy tracing need
    /// the full scan, including reads for items absent from the host's list.
    fn candidates<'b, T: 'b>(
        &'b self,
        prefix: &'static str,
        all: impl Iterator<Item = T> + 'b,
        exempt: impl FnOnce() -> bool,
        lookup: impl FnMut(&str) -> Option<T> + 'b,
    ) -> impl Iterator<Item = (T, bool)> + 'b {
        use std::ops::Bound::{Included, Unbounded};

        let menu = self
            .host
            .offered
            .filter(|_| !self.is_arena && !self.game.query_memo.policy_reads_on.get() && !exempt());
        let blocked = self.host.blocked;
        let listed = menu
            .into_iter()
            .flat_map(move |menu| menu.range::<str, _>((Included(prefix), Unbounded)))
            .map_while(move |(key, _)| Some((key, key.strip_prefix(prefix)?)))
            .filter(move |(key, _)| !blocked.is_some_and(|set| set.contains(*key)))
            .map(|(_, name)| name)
            .filter_map(lookup)
            .map(|item| (item, true));
        menu.is_none()
            .then_some(all)
            .into_iter()
            .flatten()
            .map(|item| (item, false))
            .chain(listed)
    }

    /// Every building in the city, and what each one replaces.
    fn built(&self) -> &NameList<48> {
        self.built.get_or_init(|| {
            let mut built = NameList::new();
            for &building in &self.city.buildings {
                built.push(building);
                let spec = self.rules.buildings.get_interned(building);
                if let Some(replaced) = spec.and_then(|spec| spec.replaces) {
                    built.push(replaced);
                }
            }
            built
        })
    }

    fn standing(&self) -> &StandingDistricts {
        self.standing.get_or_init(|| {
            let mut standing = StandingDistricts {
                families: NameList::new(),
                specialties: 0,
            };
            for (district, positions) in &self.city.districts.0 {
                if positions.is_empty() {
                    continue;
                }
                standing
                    .families
                    .push(self.rules.district_family_of(*district));
                let spec = self.rules.districts.get_interned(*district);
                if spec.is_some_and(|spec| spec.specialty) {
                    standing.specialties += positions.len();
                }
            }
            standing
        })
    }

    /// Whether an item kept for one civilization, or for none, is open to this one.
    #[inline]
    fn is_ours(&self, civ: Option<Name>) -> bool {
        civ.is_none() || civ == self.civ
    }

    /// Whether the city has a place to train the unit (`Game::training_places`).
    #[inline]
    fn has_a_place_for(&self, unit: &Unit) -> bool {
        if self.city.center_pillaged || unit.row.is_aircraft {
            return self.game.has_training_place(self.city, unit.name);
        }
        !unit.row.is_ship
            || *self
                .launches_ships
                .get_or_init(|| self.game.city_launches_ships(self.city))
    }

    #[inline]
    fn unlocked(&self, tech: &Option<Name>, civic: &Option<Name>) -> bool {
        self.game.unlocked(self.pid, tech, civic)
    }

    /// Whether the building stands here whole. `built` answers for nearly every city;
    /// only one with something pillaged looks again.
    fn has_whole(&self, building: Name) -> bool {
        self.built().contains(building)
            && (self.city.pillaged_buildings.is_empty()
                || self.game.city_has_whole_building(self.city, building))
    }

    fn has_buildings(&self, all: &[Name], any: &[Name]) -> bool {
        all.iter().all(|&building| self.has_whole(building))
            && (any.is_empty() || any.iter().any(|&building| self.has_whole(building)))
    }

    /// Whether `pos` is the city's own and nothing stands there. A tile the sea has
    /// taken is coast like any other: live rivals begin Harbors and Water Parks on them.
    fn is_free_ground(&self, pos: Pos) -> bool {
        pos != self.city.pos
            && self.game.map.get(pos).is_some_and(|tile| {
                tile.owner_city == Some(self.cid)
                    && tile.district.is_none()
                    && tile.wonder.is_none()
            })
    }

    // Units.

    fn add_units(&self, items: &mut Vec<Item>) {
        if !self.city_owned && !self.has_commitments {
            return;
        }
        // Without a resource commitment a formation requires the unit
        // alone to be allowed too. A paid formation can stand on its own.
        let units = self.candidates(
            "unit:",
            self.tables.units(self.rules),
            || self.has_commitments || self.queued(|item| matches!(item, Item::Unit { .. })),
            |key| {
                self.tables
                    .unit(self.rules, *self.rules.units.get_key_value(key)?.0)
            },
        );
        for (unit, listed) in units {
            // A paused order may be for a unit that is not this player's to begin.
            if unit.row.is_trained && (self.has_commitments || self.is_ours(unit.row.civ)) {
                self.add_unit(&unit, listed, items);
            }
        }
    }

    /// The unit alone, then as a pair, then as a three.
    fn add_unit(&self, unit: &Unit, listed: bool, items: &mut Vec<Item>) {
        if !self.is_open(unit) {
            return;
        }
        let alone = self.may_train_alone(unit, listed);
        if alone {
            items.push(Item::Unit { unit: unit.name });
        }
        for (formation, ready) in (1..=2).zip(self.formations_of(unit)) {
            let item = Item::Formation {
                unit: unit.name,
                formation,
            };
            if ready && self.allows(&item) && self.may_train_formation(unit, alone, &item) {
                items.push(item);
            }
        }
    }

    /// A quick first question that settles most units: the largest formation of this one
    /// that the city may offer (0 for the unit alone), `None` where it offers it in no form.
    /// A unit that no city trains, such as a Missionary, passes too once it is unlocked.
    pub(in crate::game) fn largest_formation(&self, unit: Name) -> Option<u8> {
        let unit = &self.tables.unit(self.rules, unit)?;
        // Only a paused order may be for a unit that is out of date or someone else's.
        let may_begin = || self.is_ours(unit.row.civ) && !self.is_obsolete(unit);
        if !(self.has_commitments || may_begin()) || !self.is_open(unit) {
            return None;
        }
        Some(match self.formations_of(unit) {
            [_, true] => 2,
            [true, false] => 1,
            [false, false] => 0,
        })
    }

    /// Whether the player can train the unit anywhere, and the city has a place for it.
    /// Without both it is offered in no form, whatever has been paid.
    #[inline]
    fn is_open(&self, unit: &Unit) -> bool {
        self.unlocked(&unit.spec.tech, &unit.spec.civic) && self.has_a_place_for(unit)
    }

    /// Can any unit in this city be sold as a pair or a three?
    pub(in crate::game) fn allows_formations(&self) -> bool {
        let formations = self.formations.get_or_init(|| self.formations());
        formations.land.contains(&true) || formations.sea.contains(&true)
    }

    /// Whether the city can train this unit as a pair, and as a three.
    fn formations_of(&self, unit: &Unit) -> [bool; 2] {
        if !unit.row.joins_formations {
            return [false; 2];
        }
        let formations = self.formations.get_or_init(|| self.formations());
        if unit.row.is_ship {
            formations.sea
        } else {
            formations.land
        }
    }

    fn formations(&self) -> Formations {
        // Every formation needs one of these, even a paused order with
        // resources already committed. Such an order can still qualify
        // when a fresh single unit would fail its own check.
        let has_ikanda = || {
            self.city.districts.0.iter().any(|(district, positions)| {
                *district == crate::name!("ikanda")
                    && positions
                        .iter()
                        .any(|&pos| self.game.district_is_active(self.city, district, pos))
            })
        };
        let on_land = self.has_whole(crate::name!("military_academy")) || has_ikanda();
        let at_sea = self.has_whole(crate::name!("seaport"));
        let unlocked = |domain| self.game.formations_unlocked(self.pid, domain);
        let mut formations = Formations::default();
        if on_land && !self.player.is_minor {
            formations.land = unlocked(None);
        }
        if at_sea && !self.player.is_minor {
            formations.sea = unlocked(Some("sea"));
        }
        formations
    }

    /// Whether the city lists an open unit on its own.
    fn may_train_alone(&self, unit: &Unit, listed: bool) -> bool {
        self.may_train(unit) && (listed || self.allows(&Item::Unit { unit: unit.name }))
    }

    /// Whether the city may train an open unit.
    fn may_train(&self, unit: &Unit) -> bool {
        !self.is_obsolete(unit) && self.is_fit_for(unit, 0.0) && !self.successor_is_open(unit)
    }

    /// Whether the player and the city meet what a unit asks of them, its age aside.
    /// `refund` is what an order it takes over gives back of its resource.
    fn is_fit_for(&self, unit: &Unit, refund: f64) -> bool {
        self.is_fit_but_for_its_resource(unit)
            && unit.spec.requires_resource.is_none_or(|resource| {
                let item = Item::Unit { unit: unit.name };
                self.is_committed(&item) || self.has_resource_for(&item, resource, refund)
            })
    }

    fn is_fit_but_for_its_resource(&self, unit: &Unit) -> bool {
        let (name, spec) = (unit.name, unit.spec);
        self.city_owned
            && unit.row.is_trained
            && self.is_ours(unit.row.civ)
            // A city-state is one city for good, whoever hands it a Settler.
            && !(name == crate::name!("settler")
                && (self.player.is_minor || self.settling_is_forbidden()))
            && !(self.player.is_minor && spec.major_civ_only)
            && !(self.city.pop < 2 && self.game.unit_needs_two_citizens(name))
            && self.has_buildings(spec.requires_building.as_slice(), &spec.requires_any_buildings)
            && unit.row.district.is_none_or(|family| {
                family == crate::name!("city_center") || self.working().all.contains(family)
            })
            && self.game.player_unit_replacement(self.pid, name) == name
            && (name != crate::name!("spy")
                || self.game.can_produce_spy_unit(self.pid, self.cid, name))
            && (name != crate::name!("trader") || self.has_trader_slot())
            && (name != crate::name!("archaeologist")
                || self.game.museum_wants_an_archaeologist(self.pid, self.cid))
    }

    /// Every unit the city could train if it had the resource for it. A unit of its
    /// civilization's own counts as the one it replaces.
    pub(super) fn units_but_for_resources(&self) -> Vec<Name> {
        self.tables
            .units(self.rules)
            .filter(|unit| {
                self.is_open(unit)
                    && !self.is_obsolete(unit)
                    && self.is_fit_but_for_its_resource(unit)
            })
            .filter_map(|unit| match unit.row.civ {
                Some(_) => unit.spec.replaces,
                None => Some(unit.name),
            })
            .collect()
    }

    /// Whether the city may train a formation it is ready for. `alone` is whether it
    /// lists the unit on its own. Work paid into a unit that has gone out of date keeps
    /// no order open: 0 of 5,221 logged menus of 306 games.
    fn may_train_formation(&self, unit: &Unit, alone: bool, item: &Item) -> bool {
        (self.is_committed(item) && !self.is_obsolete(unit))
            || (alone
                && unit
                    .spec
                    .requires_resource
                    .is_none_or(|resource| self.has_resource_for(item, resource, 0.0)))
    }

    fn is_obsolete(&self, unit: &Unit) -> bool {
        let (techs, civics) = (&self.player.techs, &self.player.civics);
        (unit.spec.obsolete_tech).is_some_and(|tech| techs.contains(&tech))
            || (unit.spec.obsolete_civic).is_some_and(|civic| civics.contains(&civic))
    }

    fn settling_is_forbidden(&self) -> bool {
        (!self.player.policies.is_empty()
            || !self.player.attached_modifiers.is_empty()
            || self.game.query_memo.policy_reads_on.get())
            && self
                .game
                .policy_effect(self.pid, crate::name!("no_settling"))
                > 0.0
    }

    /// Whether the city could train what this unit upgrades to, which then takes its
    /// place on the list.
    fn successor_is_open(&self, unit: &Unit) -> bool {
        let successor = self.game.unit_upgrade_target(self.pid, unit.name);
        successor.is_some_and(|next| {
            (self.rules.units[next].requires_resource)
                .is_none_or(|resource| self.game.city_affords_unit(self.cid, next, resource))
        })
    }

    fn is_committed(&self, item: &Item) -> bool {
        self.has_commitments && self.game.unit_resource_is_committed(self.cid, item)
    }

    fn has_resource_for(&self, item: &Item, resource: Name, refund: f64) -> bool {
        let cost = self.game.unit_resource_cost(self.cid, item);
        let held = || self.game.strategic_stockpile(self.pid, resource) + refund;
        cost <= 0.0 || held() + f64::EPSILON >= cost
    }

    // Buildings.

    fn working(&self) -> &WorkingDistricts {
        self.working.get_or_init(|| self.working_districts())
    }

    fn working_districts(&self) -> WorkingDistricts {
        let game = self.game;
        let mut working = WorkingDistricts {
            all: NameList::new(),
            to_build_in: NameList::new(),
        };
        // An order puts its building in the city's first Neighborhood, and that one's
        // ground decides for the others too (`docs/FIDELITY.md`).
        let mut homes = NameList::<16>::new();
        let mut flooded = NameList::<16>::new();
        for (district, positions) in &self.city.districts.0 {
            let family = self.rules.district_family_of(*district);
            for &pos in positions {
                if !homes.contains(family) {
                    homes.push(family);
                    if game.map.tiles[&pos].flooded {
                        flooded.push(family);
                    }
                }
                if !game.district_is_active(self.city, *district, pos) {
                    continue;
                }
                working.all.push(family);
                if !flooded.contains(family) && !game.enemy_holds(self.pid, pos) {
                    working.to_build_in.push(family);
                }
            }
        }
        working
    }

    /// Every building the city could build, in the ruleset's order. [`Self::offers`] also
    /// asks whether fallout stops the work.
    pub(in crate::game) fn buildings(&self) -> impl Iterator<Item = Name> + '_ {
        self.buildings_among(|_, _| true)
    }

    /// Those of [`Self::buildings`] that `wanted` lets through. It is asked before
    /// anything else, so a caller after a few of them pays for no others.
    pub(in crate::game) fn buildings_among<'b>(
        &'b self,
        wanted: impl Fn(Name, &BuildingSpec) -> bool + 'b,
    ) -> impl Iterator<Item = Name> + 'b {
        self.candidates(
            "building:",
            self.tables.buildings(self.rules),
            || self.queued(|item| matches!(item, Item::Building { .. })),
            |key| {
                self.tables
                    .building(self.rules, *self.rules.buildings.get_key_value(key)?.0)
            },
        )
        .filter(move |(building, _)| wanted(building.name, building.spec))
        .filter(|(building, listed)| {
            let building_item = Item::Building {
                building: building.name,
            };
            self.may_build(building, *listed) && (*listed || self.allows(&building_item))
        })
        .map(|(building, _)| building.name)
    }

    fn add_buildings(&self, items: &mut Vec<Item>) {
        items.extend(self.buildings().map(|building| Item::Building { building }));
    }

    fn may_build(&self, building: &Building, listed: bool) -> bool {
        let (name, spec, row) = (building.name, building.spec, building.row);
        let is_buildable = match row.society {
            Some(society) => self.society == Some(society),
            None => spec.buildable,
        };
        let host_offered = || {
            listed
                || self.host.offered.is_some_and(|offered| {
                    offered.contains_key(
                        &Game::production_key(&Item::Building { building: name }).to_block_string(),
                    )
                })
        };
        is_buildable
            && self.is_ours(row.civ)
            && row.civ.is_none_or(|civ| {
                self.game.may_replace_building(
                    self.pid,
                    civ.as_str(),
                    spec.replaces.unwrap_or(name),
                )
            })
            && self.unlocked(&spec.tech, &spec.civic)
            && !self.city.buildings.contains(&name)
            && !self.building_is_replaced(building)
            && ((self.has_whole_district(row.district)
                && self.has_buildings(&spec.requires, &spec.requires_any))
                || host_offered())
            && !spec
                .excludes
                .iter()
                .any(|&other| self.built().contains(other))
            && (self.game).government_tier_reached(self.pid, spec.government_tier)
            && self.has_the_ground_for(building)
    }

    /// Whether the city has a district of the `family` to build in, out of enemy hands
    /// and not on flooded ground. On that a City Center takes no Flood Barrier either.
    fn has_whole_district(&self, family: Name) -> bool {
        if family == crate::name!("city_center") {
            !self.city.center_pillaged && !self.game.map.tiles[&self.city.pos].flooded
        } else {
            self.working().to_build_in.contains(family)
        }
    }

    /// What few buildings ask, once everything that all of them ask is met.
    fn has_the_ground_for(&self, building: &Building) -> bool {
        let (game, city, cid) = (self.game, self.city, self.cid);
        let (name, spec) = (building.name, building.spec);
        let effect = |effect: Name| spec.effects.get_name(effect).unwrap_or(0.0) > 0.0;
        if game.congress_forbids_building(name) {
            return false;
        }
        if spec.is_wall() {
            // The most damage to the wall of any of its districts (`2c1588`): a
            // broken one of the Encampment stops the next tier as well.
            if game.broken_wall(city) > 0 {
                return false;
            }
            // STEEL_UNLOCK_URBAN_DEFENSES closes new starts. The
            // native menu keeps work already paid for, even paused
            // walls whose exported progress rounds down to zero.
            let item = Item::Building { building: name };
            if self.host.offered.is_none()
                && game.tree_effect(self.pid, crate::name!("urban_defenses")) > 0.0
                && game.item_invested_production(cid, &item) <= 0.0
            {
                return false;
            }
        }
        // One that is begun goes on when the sea has taken the last of the lowland.
        let has_begun =
            || game.item_invested_production(cid, &Item::Building { building: name }) > 0.0;
        (spec.worship_belief.is_none() || game.worship_house_is_open(cid, city, name))
            && (!effect(crate::name!("protect_coastal_lowlands"))
                || !game.coastal_lowland_tiles(city).is_empty()
                || has_begun())
            && (!effect(crate::name!("requires_river_city"))
                || game.map.tiles[&city.pos].has_river())
    }

    fn has_trader_slot(&self) -> bool {
        self.game.has_trader_slot(self.pid, self.cid)
    }

    /// Whether one of this player's own buildings stands in the place of this one.
    fn building_is_replaced(&self, building: &Building) -> bool {
        building.row.replaced_by.iter().any(|&(civ, society)| {
            (self.is_ours(civ)
                && civ.is_some_and(|civ| {
                    self.game
                        .may_replace_building(self.pid, civ.as_str(), building.name)
                }))
                || (society.is_some() && society == self.society)
        })
    }

    // Wonders.

    /// The city's sites for wonders and districts, looked for in one pass over its
    /// tiles and their neighbours, when the first of either asks.
    fn site_scan(&self) -> &CitySiteScan {
        self.site_scan
            .get_or_init(|| self.game.build_city_site_scan(self.city))
    }

    fn add_wonders(&self, items: &mut Vec<Item>) {
        if self.player.is_minor || !self.city_owned {
            return;
        }
        let game = self.game;
        // Where the host has listed a wonder's sites, it has asked the city for the
        // religion and the buildings the wonder needs.
        let host_lists_sites = !game.host_wonder_sites.is_empty();
        let mut standing: Option<NameList<32>> = None;
        let wonders = self.candidates(
            "wonder:",
            self.rules.wonders.iter(),
            || self.queued(|item| matches!(item, Item::Wonder { .. })),
            |key| self.rules.wonders.get_key_value(key),
        );
        for ((&name, spec), listed) in wonders {
            if !host_lists_sites && spec.founded_religion && self.player.religion.is_none() {
                continue;
            }
            if !self.unlocked(&spec.tech, &spec.civic) {
                continue;
            }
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
            if !listed && !self.allows(&anywhere) {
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

    fn add_projects(&self, items: &mut Vec<Item>) {
        if !self.city_owned {
            return;
        }
        let projects = self.candidates(
            "project:",
            self.tables.projects(self.rules),
            || self.queued(|item| matches!(item, Item::Project { .. })),
            |key| {
                self.tables
                    .project(self.rules, *self.rules.projects.get_key_value(key)?.0)
            },
        );
        for (project, listed) in projects {
            let item = Item::Project {
                project: project.name,
            };
            if self.may_run(&project) && (listed || self.allows(&item)) {
                items.push(item);
            }
        }
    }

    /// Whether another of the player's cities is at work on `project`: one at a time is all
    /// a one-off allows. (On 512 logged city-turns a second Spaceport was never offered the
    /// launch a first was at work on.)
    fn is_run_elsewhere(&self, project: Name) -> bool {
        let game = self.game;
        let at_work = |city: &City| {
            (city.queue.first()).is_some_and(|item| {
                matches!(item, Item::Project { project: head } if *head == project)
                    && game.order_survives_the_pillage(city, item)
            })
        };
        (game.cities.values())
            .any(|city| city.owner == self.pid && city.id != self.cid && at_work(city))
    }

    fn may_run(&self, project: &Project) -> bool {
        self.could_run(project) && (project.spec.repeatable || !self.is_run_elsewhere(project.name))
    }

    /// [`Game::could_run_in_its_place`].
    pub(super) fn could_run_in_its_place(&self, project: Name) -> bool {
        self.allows(&Item::Project { project })
            && (self.tables.project(self.rules, project))
                .is_some_and(|project| self.could_run(&project))
    }

    /// Whether the city may run `project` if no other city of the player's is at it.
    fn could_run(&self, project: &Project) -> bool {
        let (game, pid) = (self.game, self.pid);
        let (name, spec, row) = (project.name, project.spec, project.row);
        // Civilization VI has no project for the Encampment. A pillaged one is
        // repaired as a district, its wall by Repair Outer Defenses, and its
        // garrison heals by itself. The row stays so that a save with one in a
        // queue can finish it.
        if name == crate::name!("repair_encampment") {
            return false;
        }
        if name == crate::name!("repair_outer_defenses") {
            return game.wall_repair_on_offer(self.city);
        }
        let done = &self.player.science_projects;
        // A city-state repairs its city and runs nothing else.
        !self.minor_or_barb
            // The district is looked for by family, and Brazil's Street Carnival is
            // an Entertainment Complex to everything but its own project.
            && self.is_ours(row.civ)
            && self.unlocked(&spec.tech, &spec.civic)
            && row.districts.iter().any(|&family| self.has_working_district(family))
            && (spec.repeatable || !done.contains(name.as_str()))
            && (game.ai_space_tech_floor.is_none()
                || game.space_project_tech_floor_met(pid, name.as_str()))
            && (!spec.requires_host_competition()
                || spec
                    .host_competition_kinds()
                    .any(|kind| game.host_competition(pid, kind).is_some()))
            && (name != crate::name!("cothon_capital_move")
                || game.may_move_the_palace_to(pid, self.city))
            && (spec.leader.as_deref()).is_none_or(|leader| game.runs_the_projects_of(pid, leader))
            && (!Self::is_laser_station(name)
                || game.tree_effect(pid, crate::name!("laser_station_projects")) > 0.0)
            && spec.requires.iter().all(|needed| done.contains(needed.as_str()))
            && game.project_resource_ready(pid, self.cid, name)
            // A pillaged Factory or plant will do: the host lists them all the same.
            && row.buildings.iter().all(|&needed| self.built().contains(needed))
            // The plant the Global Energy Treaty bans is not made by conversion either.
            && row.makes_plant.is_none_or(|target| {
                self.power_plant().is_some_and(|plant| plant != target)
                    && !game.congress_forbids_building(target)
            })
    }

    fn has_working_district(&self, family: Name) -> bool {
        if family == crate::name!("city_center") {
            !self.city.center_pillaged
        } else {
            self.working().all.contains(family)
        }
    }

    fn is_laser_station(project: Name) -> bool {
        project == crate::name!("lagrange_laser_station")
            || project == crate::name!("terrestrial_laser_station")
    }

    fn power_plant(&self) -> Option<Name> {
        let plants = [
            crate::name!("coal_power_plant"),
            crate::name!("oil_power_plant"),
            crate::name!("nuclear_power_plant"),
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
            let item = Item::Product { product: resource };
            if self.may_make(resource) && self.allows(&item) {
                items.push(item);
            }
        }
    }

    fn may_make(&self, product: Name) -> bool {
        let game = self.game;
        let resource = game.rules.resources.get(product);
        !self.minor_or_barb
            && resource.is_some_and(|resource| resource.class == "luxury")
            && game.world_product_count(&product) < 5
            && game.product_slot_city(self.pid, self.cid).is_some()
            && game.city_active_economic_improvement(self.city) == Some((product, true))
    }

    // Districts.

    fn add_districts(&self, items: &mut Vec<Item>) {
        let (game, city) = (self.game, self.city);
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
            self.standing().specialties + scan.foundation_specialty_count
                >= game.city_specialty_district_capacity(city)
        });
        let scan_has_sites =
            |scan: &&CitySiteScan| game.host_district_plots.is_empty() && !scan.has_offgrid;
        let barrier = crate::name!("flood_barrier");
        let has_barrier =
            city.buildings.contains(&barrier) && !city.pillaged_buildings.contains(&barrier);
        let wants_dry_pad =
            game.host_observed.is_empty() && game.victory_conditions.science && !has_barrier;
        for district in self.tables.districts(self.rules) {
            let (name, spec) = (district.name, district.spec);
            if !self.may_have(&district) {
                continue;
            }
            let may_begin = scan.is_none_or(|scan| {
                !(spec.specialty && specialties_are_full) && self.has_room_for(&district, scan)
            });
            let is_begun = || {
                scan.is_some_and(|scan| scan.foundations.iter().any(|&(_, begun, _)| begun == name))
            };
            if !may_begin && !is_begun() {
                continue;
            }
            let wants_dry_pad = wants_dry_pad && name == crate::name!("spaceport");
            if let Some(scan) = scan.filter(scan_has_sites) {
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

    /// Whether the player builds a district of this family anywhere. No menu of
    /// its cities has one before.
    pub(super) fn may_have_one_of(&self, family: Name) -> bool {
        (self.tables.districts(self.rules))
            .any(|district| district.row.family == family && self.may_have(&district))
    }

    /// Whether the player builds this district anywhere.
    fn may_have(&self, district: &District) -> bool {
        let (spec, row) = (district.spec, district.row);
        let eligible = |civ: Name| {
            self.is_ours(Some(civ)) && self.game.structure_owner_eligible(self.pid, civ.as_str())
        };
        spec.buildable
            && row.civ.is_none_or(eligible)
            && (self.unlocked(&spec.tech, &spec.civic)
                || self.game.digs_early(self.pid, district.name))
            && !row.replaced_by.iter().copied().any(eligible)
    }

    /// Whether the city's other districts, standing or begun, leave room for this one.
    fn has_room_for(&self, district: &District, scan: &CitySiteScan) -> bool {
        let begun = |family: Name| {
            let families = scan.foundations.iter().map(|&(_, _, family)| family);
            families.filter(|&other| other == family).count()
        };
        let count = |family: Name| self.standing().families.count(family) + begun(family);
        (district.spec.max_per_city).is_none_or(|limit| count(district.row.family) < limit)
            && !district
                .row
                .excludes
                .iter()
                .any(|&family| count(family) > 0)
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
    use super::*;

    /// A match without unique units gives Greece no Hoplite, so its cities train the
    /// Spearman that the Hoplite replaces everywhere else.
    #[test]
    fn an_arena_without_unique_units_trains_the_ordinary_ones() {
        let trains_spearman = |unique_units: bool| {
            let mut game = Game::new_with(GameOptions {
                map_script: MapScript::Battlefield,
                tactics: TacticsRules {
                    cities: 1,
                    production: 20,
                    unique_units,
                    ..TacticsRules::default()
                },
                civs: vec!["Greece".to_string(), "Rome".to_string()],
                ..GameOptions::new(2, 10, 10, 3_141, 250, 0)
            });
            let city = game.player_city_ids(0)[0];
            game.players[0].techs = [crate::name!("bronze_working")].into();
            let item = Item::Unit {
                unit: crate::name!("spearman"),
            };
            let listed = game.producible_items(0, city).contains(&item);
            assert_eq!(game.can_produce(0, city, &item), listed);
            listed
        };
        assert!(trains_spearman(false));
        assert!(!trains_spearman(true));
    }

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
