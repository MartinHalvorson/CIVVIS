//! The citizen plan: which tiles and specialist slots a city's citizens
//! work.
//!
//! The strategy a city's governor weights yields by
//! (`citizen_strategy`), the value of one citizen's job under it
//! (`citizen_value`), the specialist jobs a city's districts and
//! buildings offer (`city_specialist_jobs`), and the plan itself
//! (`city_citizen_plan`, `city_citizen_plan_weighted`). `docs/OPENINGS.md`
//! discusses the weights.
//!
//! Moved verbatim out of the `impl Game` block in `game/city.rs`
//! (2026-11-05). Methods the rest of `city` calls are `pub(super)`;
//! methods that were `pub(super)` (all of `game`) are
//! `pub(in crate::game)`, the same reach; the code is otherwise unchanged.

use super::*;
use crate::shared_sort::SharedSort;
use std::cell::RefCell;
use std::sync::OnceLock;

struct CitizenNames {
    encampment: Name,
    farm: Name,
    citizen_food: Name,
    citizen_production: Name,
    citizen_gold: Name,
    citizen_science: Name,
    citizen_culture: Name,
    shrine_food: Name,
    shrine: Name,
    temple_food: Name,
    temple: Name,
}

#[inline]
fn citizen_names() -> &'static CitizenNames {
    static NAMES: OnceLock<CitizenNames> = OnceLock::new();
    NAMES.get_or_init(|| CitizenNames {
        encampment: Name::new("encampment"),
        farm: Name::new("farm"),
        citizen_food: Name::new("citizen_food"),
        citizen_production: Name::new("citizen_production"),
        citizen_gold: Name::new("citizen_gold"),
        citizen_science: Name::new("citizen_science"),
        citizen_culture: Name::new("citizen_culture"),
        shrine_food: Name::new("shrine_food"),
        shrine: Name::new("shrine"),
        temple_food: Name::new("temple_food"),
        temple: Name::new("temple"),
    })
}

#[derive(Clone, Copy, Default)]
struct BuildingSpecialistRow {
    district_family: Option<Name>,
    citizen_slots: u8,
    has_worship: bool,
    bonus_yields: Yields,
}

pub(crate) struct CitizenRuleTables {
    district_family: Vec<Option<Name>>,
    district_citizen_yields: Vec<Yields>,
    building_yields: Vec<Yields>,
    building_spec: Vec<BuildingSpecialistRow>,
    building_is_wonder: Vec<bool>,
    wonder_yields: Vec<Yields>,
    unit_is_military: Vec<bool>,
}

impl CitizenRuleTables {
    fn build(rules: &crate::rules::Rules) -> Self {
        let names = citizen_names();
        let district_family_of = |dname: Name| -> Name {
            let mut cur = dname;
            for _ in 0..rules.districts.len() {
                let Some(parent) = rules.districts.get_interned(cur).and_then(|s| s.replaces)
                else {
                    break;
                };
                cur = parent;
            }
            cur
        };

        let mut max_d = 0usize;
        for &d in rules.districts.keys() {
            max_d = max_d.max(d.id() as usize + 1);
        }
        let mut district_family = vec![None; max_d];
        let mut district_citizen_yields = vec![Yields::default(); max_d];
        for &d in rules.districts.keys() {
            let fam = district_family_of(d);
            let idx = d.id() as usize;
            district_family[idx] = Some(fam);
            district_citizen_yields[idx] = rules
                .districts
                .get_interned(fam)
                .or_else(|| rules.districts.get_interned(d))
                .map(|spec| spec.citizen_yields)
                .unwrap_or_default();
        }

        let mut max_b = 0usize;
        for &b in rules.buildings.keys() {
            max_b = max_b.max(b.id() as usize + 1);
        }
        let mut building_yields = vec![Yields::default(); max_b];
        let mut building_spec = vec![BuildingSpecialistRow::default(); max_b];
        let mut building_is_wonder = vec![false; max_b];
        for (&b, spec) in &rules.buildings {
            let idx = b.id() as usize;
            building_yields[idx] = spec.yields;
            building_is_wonder[idx] = spec.wonder;
            if let Some(b_dist) = spec.district {
                let slots = spec.citizen_slots.max(0);
                let has_worship = spec.worship_belief.is_some();
                let mut bonus = Yields::default();
                if !spec.effects.is_empty() {
                    bonus.food = spec.effects.get_name(names.citizen_food).unwrap_or(0.0);
                    bonus.production = spec
                        .effects
                        .get_name(names.citizen_production)
                        .unwrap_or(0.0);
                    bonus.gold = spec.effects.get_name(names.citizen_gold).unwrap_or(0.0);
                    bonus.science = spec.effects.get_name(names.citizen_science).unwrap_or(0.0);
                    bonus.culture = spec.effects.get_name(names.citizen_culture).unwrap_or(0.0);
                    bonus.faith = spec.effects.get("citizen_faith").copied().unwrap_or(0.0);
                }
                if slots > 0 || has_worship || bonus != Yields::default() {
                    building_spec[idx] = BuildingSpecialistRow {
                        district_family: Some(district_family_of(b_dist)),
                        citizen_slots: slots.min(u8::MAX as i32) as u8,
                        has_worship,
                        bonus_yields: bonus,
                    };
                }
            }
        }

        let mut max_w = 0usize;
        for &w in rules.wonders.keys() {
            max_w = max_w.max(w.id() as usize + 1);
        }
        let mut wonder_yields = vec![Yields::default(); max_w];
        for (&w, spec) in &rules.wonders {
            wonder_yields[w.id() as usize] = spec.yields;
        }

        let mut max_u = 0usize;
        for &u in rules.units.keys() {
            max_u = max_u.max(u.id() as usize + 1);
        }
        let mut unit_is_military = vec![false; max_u];
        for (&u, spec) in &rules.units {
            unit_is_military[u.id() as usize] = spec.class == "military";
        }

        Self {
            district_family,
            district_citizen_yields,
            building_yields,
            building_spec,
            building_is_wonder,
            wonder_yields,
            unit_is_military,
        }
    }
}

#[inline]
fn with_citizen_rule_tables<R>(
    rules: &crate::rules::Rules,
    f: impl FnOnce(Option<&CitizenRuleTables>) -> R,
) -> R {
    let tables = rules
        .citizen_rule_tables
        .get_or_init(|| CitizenRuleTables::build(rules));
    f(Some(tables))
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum CitizenJobKey {
    Specialist(Name, usize),
    Tile((bool, u32), (bool, u32)),
}

impl CitizenJobKey {
    #[inline]
    fn tile(pos: Pos) -> Self {
        let part = |value: i32| (value < 0, value.unsigned_abs());
        CitizenJobKey::Tile(part(pos.0), part(pos.1))
    }
}

#[derive(Clone, Copy)]
enum CitizenSlot {
    Tile(Pos),
    Specialist(Name),
}

#[derive(Clone, Copy)]
struct CitizenJob {
    key: CitizenJobKey,
    slot: CitizenSlot,
    yields: Yields,
    value: f64,
    fallback_tier: u8,
    selected: bool,
    locked: bool,
    is_active_farm: bool,
}

type CitizenPlanSelection = (Vec<Pos>, Vec<String>);

thread_local! {
    static CITIZEN_CANDS: RefCell<Vec<CitizenJob>> = const { RefCell::new(Vec::new()) };
    static CITIZEN_IDX_KEYS: RefCell<Vec<u128>> = const { RefCell::new(Vec::new()) };
    static CITIZEN_YIELD_TILE_IDX: RefCell<Vec<(Pos, u32)>> = const { RefCell::new(Vec::new()) };
    static CITIZEN_YIELD_SPEC_IDX: RefCell<Vec<(Name, u32)>> = const { RefCell::new(Vec::new()) };
    static CITIZEN_SPEC_DISTRICTS: RefCell<Vec<(Name, Yields)>> = const { RefCell::new(Vec::new()) };
    static CITIZEN_SPEC_JOBS: RefCell<Vec<(Name, Yields)>> = const { RefCell::new(Vec::new()) };
}

#[inline]
fn sort_small_by_key<T, K: Ord>(slice: &mut [T], mut key: impl FnMut(&T) -> K) {
    if slice.len() <= 16 {
        for i in 1..slice.len() {
            let mut j = i;
            while j > 0 && key(&slice[j]) < key(&slice[j - 1]) {
                slice.swap(j, j - 1);
                j -= 1;
            }
        }
    } else {
        slice.sort_by_key_shared(key);
    }
}

#[inline]
fn cmp_citizen_job(a: &CitizenJob, b: &CitizenJob) -> std::cmp::Ordering {
    a.fallback_tier
        .cmp(&b.fallback_tier)
        .then_with(|| b.value.partial_cmp(&a.value).unwrap())
        .then_with(|| a.key.cmp(&b.key))
}

#[cfg(test)]
thread_local! {
    /// How many times this thread has taken the empire-wide census below
    /// rather than answering from a scope's memo.
    static WORKED_BACKLOG_CENSUSES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

impl Game {
    /// See [`WORKED_BACKLOG_CENSUSES`]. For a test that pins how often a
    /// caller pays for the census.
    #[cfg(test)]
    pub(crate) fn worked_backlog_censuses() -> u64 {
        WORKED_BACKLOG_CENSUSES.with(std::cell::Cell::get)
    }

    /// Worked plots that need a Builder, taken once per immutable query scope.
    /// The complete citizen assignment and legal improvement tests remain the
    /// original calculation. A policy trace repeats them to retain its reads.
    pub(crate) fn unimproved_worked_tiles(&self, pid: usize) -> usize {
        let _memo = self.query_memo();
        let reuse = !self.query_memo.policy_reads_on.get();
        if reuse {
            if let Some(count) = self
                .query_memo
                .worked_backlog
                .borrow()
                .as_ref()
                .and_then(|memo| memo.get(&pid))
                .copied()
            {
                return count;
            }
        }
        #[cfg(test)]
        WORKED_BACKLOG_CENSUSES.with(|taken| taken.set(taken.get() + 1));
        let count = self
            .cities
            .values()
            .filter(|city| city.owner == pid)
            .map(|city| self.city_unimproved_worked_tiles(pid, city.id))
            .sum();
        if reuse {
            if let Some(memo) = self.query_memo.worked_backlog.borrow_mut().as_mut() {
                memo.insert(pid, count);
            }
        }
        count
    }

    /// `pid`'s production-ground census, `(worked, idle)`, taken once per
    /// immutable query scope: `derive` runs on the first ask and every later
    /// one shares its answer. The census itself belongs to the Builder quota
    /// (`BasicAi::production_tile_backlog`); a policy trace derives it every
    /// time to retain its reads, as [`Self::unimproved_worked_tiles`] does.
    pub(crate) fn production_backlog_once(
        &self,
        pid: usize,
        derive: impl FnOnce() -> (usize, usize),
    ) -> (usize, usize) {
        let _memo = self.query_memo();
        let reuse = !self.query_memo.policy_reads_on.get();
        if reuse {
            if let Some(census) = self
                .query_memo
                .production_backlog
                .borrow()
                .as_ref()
                .and_then(|memo| memo.get(&pid))
                .copied()
            {
                return census;
            }
        }
        let census = derive();
        if reuse {
            if let Some(memo) = self.query_memo.production_backlog.borrow_mut().as_mut() {
                memo.insert(pid, census);
            }
        }
        census
    }

    /// One city's contribution, including authoritative host assignments.
    pub(crate) fn city_unimproved_worked_tiles(&self, pid: usize, cid: u32) -> usize {
        let _memo = self.query_memo();
        self.city_citizen_plan(cid)
            .worked_tiles
            .into_iter()
            .filter(|pos| {
                self.map.get(*pos).is_some_and(|tile| {
                    tile.district.is_none() && (tile.improvement.is_none() || tile.pillaged)
                }) && self.has_valid_builder_improvement(pid, *pos)
            })
            .count()
    }

    /// Build the automatic citizen governor's priorities from three layers:
    /// survival/growth, this city's current role and production, and the
    /// civilization's strengths.  Re-evaluating it from current state means a
    /// city changes jobs immediately when it starts a wonder, goes to war,
    /// reaches its housing cap, or develops a specialty district.
    pub fn citizen_strategy(&self, cid: u32) -> CitizenStrategy {
        self.citizen_strategy_with_food(cid).0
    }

    fn citizen_strategy_with_food(&self, cid: u32) -> (CitizenStrategy, f64, f64) {
        self.citizen_strategy_with_food_inner(cid, true)
    }

    fn citizen_strategy_with_food_inner(
        &self,
        cid: u32,
        need_focus: bool,
    ) -> (CitizenStrategy, f64, f64) {
        let city = &self.cities[&cid];
        let player = &self.players[city.owner];
        let population_settler = matches!(
            city.queue.first(),
            Some(Item::Unit { unit }) if unit == "settler"
        ) && self.settler_consumes_population(city.owner, cid);
        let mut weights = Yields {
            food: 1.25,
            production: 1.55,
            gold: 0.85,
            science: 1.30,
            culture: 1.20,
            faith: 0.90,
        };
        weights.food += player.citizen_food_bias;
        let mut focus = std::borrow::Cow::Borrowed("balanced");

        // Existing districts make cities lean into their established role.
        // This is intentionally based on the district's actual ruleset yields
        // so modded specialty districts inherit sensible behavior.
        let mut specialty = Yields::default();
        let mut district_food = 0.0;
        for (name, pos) in &city.districts {
            let dy = self.district_yields_for_city(city, *name, *pos, None);
            district_food += dy.food;
            specialty.add(dy);
        }
        let mut building_food = 0.0;
        let queue_head = city.queue.first();
        let need_tables = !city.buildings.is_empty()
            || matches!(
                queue_head,
                Some(
                    Item::Unit { .. }
                        | Item::Formation { .. }
                        | Item::Building { .. }
                        | Item::Wonder { .. }
                )
            );
        if need_tables {
            with_citizen_rule_tables(&self.rules, |tables| {
                if !city.buildings.is_empty() {
                    if let Some(t) = tables {
                        let b_yields = t.building_yields.as_slice();
                        for name in &city.buildings {
                            let by = b_yields
                                .get(name.id() as usize)
                                .copied()
                                .unwrap_or_else(|| self.rules.buildings[name].yields);
                            building_food += by.food;
                            specialty.add(by);
                        }
                    } else {
                        for name in &city.buildings {
                            let by = self.rules.buildings[name].yields;
                            building_food += by.food;
                            specialty.add(by);
                        }
                    }
                }
                weights.production += specialty.production * 0.12;
                weights.gold += specialty.gold * 0.12;
                weights.science += specialty.science * 0.18;
                weights.culture += specialty.culture * 0.18;
                weights.faith += specialty.faith * 0.18;
                if need_focus {
                    let specialties = [
                        (specialty.production, "production"),
                        (specialty.gold, "commerce"),
                        (specialty.science, "science"),
                        (specialty.culture, "culture"),
                        (specialty.faith, "faith"),
                    ];
                    if let Some((amount, name)) = specialties
                        .into_iter()
                        .max_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then_with(|| a.1.cmp(b.1)))
                    {
                        if amount > 0.0 {
                            focus = std::borrow::Cow::Borrowed(name);
                        }
                    }
                }
                if let Some(item) = queue_head {
                    match item {
                        Item::Unit { unit } if unit == "settler" => {
                            focus = std::borrow::Cow::Borrowed("expansion");
                            if !population_settler {
                                weights.food += 0.55;
                            }
                            weights.production += 1.15;
                        }
                        Item::Unit { unit } | Item::Formation { unit, .. } => {
                            let is_military = tables
                                .and_then(|t| t.unit_is_military.get(unit.id() as usize).copied())
                                .unwrap_or_else(|| self.rules.units[unit].class == "military");
                            focus = std::borrow::Cow::Borrowed(if is_military {
                                "military"
                            } else {
                                "development"
                            });
                            weights.production += if is_military { 1.35 } else { 0.85 };
                        }
                        Item::Building { building } => {
                            let (is_wonder, by) = if let Some(t) = tables {
                                let idx = building.id() as usize;
                                if idx < t.building_yields.len() {
                                    (t.building_is_wonder[idx], t.building_yields[idx])
                                } else {
                                    let spec = &self.rules.buildings[building];
                                    (spec.wonder, spec.yields)
                                }
                            } else {
                                let spec = &self.rules.buildings[building];
                                (spec.wonder, spec.yields)
                            };
                            focus = std::borrow::Cow::Borrowed(if is_wonder {
                                "wonder"
                            } else {
                                "infrastructure"
                            });
                            weights.production += if is_wonder { 1.75 } else { 0.80 };
                            weights.food += by.food * 0.10;
                            weights.gold += by.gold * 0.15;
                            weights.science += by.science * 0.22;
                            weights.culture += by.culture * 0.22;
                            weights.faith += by.faith * 0.22;
                        }
                        Item::Wonder { wonder, .. } => {
                            let wy = tables
                                .and_then(|t| t.wonder_yields.get(wonder.id() as usize).copied())
                                .unwrap_or_else(|| self.rules.wonders[wonder].yields);
                            focus = std::borrow::Cow::Borrowed("wonder");
                            weights.production += 1.75;
                            weights.gold += wy.gold * 0.15;
                            weights.science += wy.science * 0.22;
                            weights.culture += wy.culture * 0.22;
                            weights.faith += wy.faith * 0.22;
                        }
                        _ => {}
                    }
                }
            });
        } else {
            weights.production += specialty.production * 0.12;
            weights.gold += specialty.gold * 0.12;
            weights.science += specialty.science * 0.18;
            weights.culture += specialty.culture * 0.18;
            weights.faith += specialty.faith * 0.18;
            if need_focus {
                let specialties = [
                    (specialty.production, "production"),
                    (specialty.gold, "commerce"),
                    (specialty.science, "science"),
                    (specialty.culture, "culture"),
                    (specialty.faith, "faith"),
                ];
                if let Some((amount, name)) = specialties
                    .into_iter()
                    .max_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then_with(|| a.1.cmp(b.1)))
                {
                    if amount > 0.0 {
                        focus = std::borrow::Cow::Borrowed(name);
                    }
                }
            }
        }
        if let Some(item) = queue_head {
            match item {
                Item::District { district, pos } => {
                    focus = if need_focus {
                        std::borrow::Cow::Owned(district.replace('_', " "))
                    } else {
                        std::borrow::Cow::Borrowed("district")
                    };
                    weights.production += 1.00;
                    let dy = self.district_yields(district, *pos);
                    weights.gold += dy.gold * 0.16;
                    weights.science += dy.science * 0.22;
                    weights.culture += dy.culture * 0.22;
                    weights.faith += dy.faith * 0.22;
                }
                Item::Repair { .. } => {
                    focus = std::borrow::Cow::Borrowed("repair");
                    weights.production += 1.25;
                }
                Item::Project { .. } => {
                    focus = std::borrow::Cow::Borrowed("space race");
                    weights.production += 1.75;
                    weights.science += 0.60;
                }
                Item::Product { product } => {
                    focus = if need_focus {
                        std::borrow::Cow::Owned(format!("{product} product"))
                    } else {
                        std::borrow::Cow::Borrowed("product")
                    };
                    weights.production += 1.25;
                    weights.gold += 0.40;
                    weights.culture += 0.25;
                }
                Item::Unit { .. }
                | Item::Formation { .. }
                | Item::Building { .. }
                | Item::Wonder { .. } => {}
            }
        }

        // Civilization plans use ability keys rather than seat numbers, so a
        // custom ruleset may reorder civilizations without changing behavior.
        // The roster boundary matters here too: historical identities keep a
        // neutral plan even where a legacy rules row shares their name.
        if !player.is_minor && !player.is_barbarian {
            if let Some(ability) = self
                .player_civ_spec(city.owner)
                .map(|c| c.ability.as_str())
                .filter(|_| self.uses_civ6_content(city.owner))
            {
                match ability {
                    "trajans_column" => {
                        weights.production += 0.30;
                        weights.culture += 0.55;
                    }
                    "iteru" => {
                        weights.production += if self.map.tiles[&city.pos].has_river() {
                            1.00
                        } else {
                            0.55
                        };
                        weights.gold += 0.35;
                    }
                    "platos_republic" => weights.culture += 1.35,
                    "dynastic_cycle" => {
                        weights.production += 0.30;
                        weights.science += 0.75;
                        weights.culture += 0.75;
                    }
                    "epic_quest" => {
                        weights.production += 0.65;
                        weights.gold += 0.45;
                    }
                    "gifts_for_the_tlatoani" => {
                        weights.food += 0.20;
                        weights.production += 0.85;
                        weights.gold += 0.40;
                    }
                    "ta_seti" => {
                        weights.food += 0.20;
                        weights.production += 1.25;
                    }
                    "killer_of_cyrus" => {
                        weights.food += 0.35;
                        weights.production += 1.05;
                    }
                    _ => {}
                }
            }
        }

        let at_war = if let Some(mut mask) = self.war_mask_cached(city.owner) {
            let mut found = false;
            while mask != 0 {
                let idx = mask.trailing_zeros() as usize;
                mask &= mask - 1;
                if idx != city.owner && self.players[idx].alive && !self.players[idx].is_barbarian {
                    found = true;
                    break;
                }
            }
            found
        } else {
            (!self.at_war.is_empty()
                || self.is_arena()
                || self.plays_to_the_last_civ()
                || player.is_free_city
                || self.barb_pid == Some(city.owner))
                && (self.at_war.iter().any(|&(a, b)| {
                    let other_id = if a == city.owner {
                        b
                    } else if b == city.owner {
                        a
                    } else {
                        return false;
                    };
                    self.players
                        .get(other_id)
                        .is_some_and(|o| o.alive && !o.is_barbarian)
                }) || self.players.iter().any(|other| {
                    other.id != city.owner
                        && other.alive
                        && !other.is_barbarian
                        && self.is_at_war(city.owner, other.id)
                }))
        };
        if at_war {
            weights.production += 1.00;
            if city.queue.is_empty() {
                focus = std::borrow::Cow::Borrowed("wartime");
            }
        }

        // Everything above is local: the districts standing here, the item in
        // the queue, the civilization, and one empire-wide `at_war` boolean.
        // None of it can see what the empire is trying to *win*, so a seat
        // racing to Mars and a seat feeding a war work the same tiles. A
        // directive is the channel that carries the plan down to the tile, and
        // it is additive on purpose — the local evidence keeps its full weight
        // and the plan tilts the margin.
        let mut growth_ceiling = f64::INFINITY;
        if !player.city_directives.is_empty() {
            if let Some(directive) = player.city_directives.get(&cid) {
                weights.food += directive.emphasis.food;
                weights.production += directive.emphasis.production;
                weights.gold += directive.emphasis.gold;
                weights.science += directive.emphasis.science;
                weights.culture += directive.emphasis.culture;
                weights.faith += directive.emphasis.faith;

                match directive.role {
                    CityRole::Balanced => {}
                    CityRole::Forge => weights.production += 0.70,
                    CityRole::Breadbasket => weights.food += 0.70,
                    // Double down on whatever this city already earns most of,
                    // reusing the specialty vector measured above rather than
                    // guessing a second time.
                    CityRole::Specialist => match focus.as_ref() {
                        "production" => weights.production += 0.55,
                        "commerce" => weights.gold += 0.55,
                        "science" => weights.science += 0.55,
                        "culture" => weights.culture += 0.55,
                        "faith" => weights.faith += 0.55,
                        _ => {}
                    },
                    CityRole::Bastion => {
                        weights.production += 0.90;
                        if city.queue.is_empty() {
                            focus = std::borrow::Cow::Borrowed("besieged");
                        }
                    }
                }

                // Military awareness, on its own axis from the role: how hard the
                // city is being pressed scales the hammer appetite whatever it is
                // otherwise for, so a Forge two tiles from an enemy army starts
                // paying for its own defense before the alarm names it a Bastion.
                // Capped so a hopeless ratio cannot drive the appetite arbitrarily
                // high.
                if directive.pressure > 0.0 {
                    weights.production += directive.pressure.min(2.0) * 0.80;
                }
                if directive.halt_growth {
                    weights.food *= 0.70;
                    growth_ceiling = 0.0;
                }
                if directive.role != CityRole::Balanced && focus.as_ref() == "balanced" {
                    focus = std::borrow::Cow::Borrowed(directive.role.as_str());
                }
            }
        }

        // The seat's own focus, set from the city panel, on top of whatever an
        // agent's directive asked for. See `Player::citizen_focus`.
        if !player.citizen_focus.is_empty() {
            if let Some(focus) = player.citizen_focus.get(&cid) {
                weights.add(*focus);
            }
        }

        let housing_headroom = self.city_housing(city) - city.pop as f64;
        let room_to_grow = housing_headroom > 1.0;
        // The policy deck also consumes the record of the cards read by
        // this stage. Keep that record even when Housing settles the choice.
        let amenities_allow_growth = (room_to_grow || self.query_memo.policy_reads_on.get())
            && self.city_amenity_surplus(city) >= -2;
        let growth_surplus = if room_to_grow && amenities_allow_growth {
            (0.75 + housing_headroom * 0.25).min(2.0)
        } else {
            // Do not sacrifice useful production/science to grow into a hard
            // housing cap; the food constraint below still prevents starvation.
            weights.food *= 0.55;
            0.0
        };
        if population_settler {
            // Production completes after this turn's growth step, then removes
            // one citizen. Bank at most the smaller city's next growth cost so
            // it can recover that citizen immediately afterward. Food above
            // that threshold has no marginal value while the Settler is in the
            // queue: nutrition remains a hard constraint, while discretionary
            // citizens optimize production and the empire's other yields.
            let post_settler_growth = self.growth_cost((city.pop - 1).max(1));
            growth_ceiling = growth_ceiling.min((post_settler_growth - city.food).max(0.0));
            weights.food = 0.0;
        }
        let food_target = 2.0 * city.pop as f64 + growth_surplus.min(growth_ceiling);
        (
            CitizenStrategy {
                focus: if need_focus {
                    focus.into_owned()
                } else {
                    String::new()
                },
                weights,
                food_target,
            },
            district_food,
            building_food,
        )
    }

    /// Food target for weighted counterfactual probes when policy read tracing
    /// is inactive and the caller discards `CitizenStrategy::focus` and default
    /// weights. Matches `citizen_strategy(cid).food_target` exactly.
    fn citizen_food_target_for_weighted(&self, cid: u32) -> f64 {
        let city = &self.cities[&cid];
        let player = &self.players[city.owner];
        let population_settler = matches!(
            city.queue.first(),
            Some(Item::Unit { unit }) if unit == "settler"
        ) && self.settler_consumes_population(city.owner, cid);
        let mut growth_ceiling = if !player.city_directives.is_empty()
            && player
                .city_directives
                .get(&cid)
                .is_some_and(|directive| directive.halt_growth)
        {
            0.0
        } else {
            f64::INFINITY
        };
        let housing_headroom = self.city_housing(city) - city.pop as f64;
        let room_to_grow = housing_headroom > 1.0;
        let amenities_allow_growth = room_to_grow && self.city_amenity_surplus(city) >= -2;
        let growth_surplus = if room_to_grow && amenities_allow_growth {
            (0.75 + housing_headroom * 0.25).min(2.0)
        } else {
            0.0
        };
        if population_settler {
            let post_settler_growth = self.growth_cost((city.pop - 1).max(1));
            growth_ceiling = growth_ceiling.min((post_settler_growth - city.food).max(0.0));
        }
        2.0 * city.pop as f64 + growth_surplus.min(growth_ceiling)
    }

    pub(in crate::game) fn citizen_value(ys: Yields, weights: Yields) -> f64 {
        ys.food * weights.food
            + ys.production * weights.production
            + ys.gold * weights.gold
            + ys.science * weights.science
            + ys.culture * weights.culture
            + ys.faith * weights.faith
    }

    /// Return one entry for every specialist slot in an active specialty
    /// district. The district supplies the base specialist yield; tier-three
    /// buildings improve every citizen in that district, and every worship
    /// building adds the standard +1 Faith specialist bonus.
    pub(in crate::game) fn city_specialist_jobs(&self, city: &City) -> Vec<(String, Yields)> {
        self.specialist_jobs(city)
            .into_iter()
            .map(|(family, yields)| (family.to_string(), yields))
            .collect()
    }

    // A district can offer several slots. Keep the interned family for
    // ranking and materialize names only for the jobs the caller takes.
    fn specialist_jobs(&self, city: &City) -> Vec<(Name, Yields)> {
        let mut jobs = Vec::new();
        self.fill_specialist_jobs(city, &mut jobs);
        jobs
    }

    fn fill_specialist_jobs(&self, city: &City, jobs: &mut Vec<(Name, Yields)>) {
        jobs.clear();
        if city.districts.is_empty() || city.buildings.is_empty() {
            return;
        }
        let names = citizen_names();
        let encampment = names.encampment;
        let map_tiles = self.map.tiles.values().as_slice();
        with_citizen_rule_tables(&self.rules, |tables| {
            CITIZEN_SPEC_DISTRICTS.with(|cell| {
                let mut districts = cell.borrow_mut();
                districts.clear();
                for (district, position) in &city.districts {
                    let tile = match self.map.tiles.index_of(*position) {
                        Some(index) => &map_tiles[index],
                        None => &self.map.tiles[position],
                    };
                    if tile.pillaged {
                        continue;
                    }
                    let (family, base) = if let Some(t) = tables {
                        let did = district.id() as usize;
                        if let Some(fam) = t.district_family.get(did).copied().flatten() {
                            (fam, t.district_citizen_yields[did])
                        } else {
                            let fam = self.district_family(*district);
                            let base = self
                                .rules
                                .districts
                                .get_interned(fam)
                                .or_else(|| self.rules.districts.get_interned(*district))
                                .map(|spec| spec.citizen_yields)
                                .unwrap_or_default();
                            (fam, base)
                        }
                    } else {
                        let fam = self.district_family(*district);
                        let base = self
                            .rules
                            .districts
                            .get_interned(fam)
                            .or_else(|| self.rules.districts.get_interned(*district))
                            .map(|spec| spec.citizen_yields)
                            .unwrap_or_default();
                        (fam, base)
                    };
                    if city.encampment_pillaged && family == encampment {
                        continue;
                    }
                    if base != Yields::default()
                        && !districts.iter().any(|(existing, _)| *existing == family)
                    {
                        districts.push((family, base));
                    }
                }
                if districts.is_empty() {
                    return;
                }
                // Preserve the lexical ordering of the old BTreeMap<String, Yields>.
                sort_small_by_key(&mut districts, |(family, _)| *family);

                let has_pillaged = !city.pillaged_buildings.is_empty();
                if let Some(t) = tables {
                    if districts.len() <= 16 {
                        let mut slots_per_d = [0usize; 16];
                        let b_spec = t.building_spec.as_slice();
                        for building_name in &city.buildings {
                            let bid = building_name.id() as usize;
                            let Some(row) = b_spec.get(bid) else {
                                continue;
                            };
                            let Some(building_family) = row.district_family else {
                                continue;
                            };
                            let Some(d_idx) =
                                districts.iter().position(|(f, _)| *f == building_family)
                            else {
                                continue;
                            };
                            if (has_pillaged && city.pillaged_buildings.contains(building_name))
                                || (city.encampment_pillaged && building_family == encampment)
                            {
                                continue;
                            }
                            slots_per_d[d_idx] += row.citizen_slots as usize;
                            let yields = &mut districts[d_idx].1;
                            yields.add(row.bonus_yields);
                            if row.has_worship {
                                yields.faith += 1.0;
                            }
                        }
                        for (d_idx, &(family, yields)) in districts.iter().enumerate() {
                            let slots = slots_per_d[d_idx];
                            if slots > 0 {
                                jobs.extend(std::iter::repeat_n((family, yields), slots));
                            }
                        }
                        return;
                    }
                }

                let citizen_food = names.citizen_food;
                let citizen_production = names.citizen_production;
                let citizen_gold = names.citizen_gold;
                let citizen_science = names.citizen_science;
                let citizen_culture = names.citizen_culture;

                for &(family, mut yields) in districts.iter() {
                    let mut slots = 0;
                    for building_name in &city.buildings {
                        let building = &self.rules.buildings[building_name];
                        let Some(building_district) = building.district else {
                            continue;
                        };
                        if building.citizen_slots <= 0
                            && building.effects.is_empty()
                            && building.worship_belief.is_none()
                        {
                            continue;
                        }
                        let building_family = self.district_family(building_district);
                        if building_family != family
                            || (has_pillaged && city.pillaged_buildings.contains(building_name))
                            || (city.encampment_pillaged && building_family == encampment)
                        {
                            continue;
                        }
                        slots += building.citizen_slots.max(0) as usize;
                        if !building.effects.is_empty() {
                            yields.food += building.effects.get_name(citizen_food).unwrap_or(0.0);
                            yields.production +=
                                building.effects.get_name(citizen_production).unwrap_or(0.0);
                            yields.gold += building.effects.get_name(citizen_gold).unwrap_or(0.0);
                            yields.science +=
                                building.effects.get_name(citizen_science).unwrap_or(0.0);
                            yields.culture +=
                                building.effects.get_name(citizen_culture).unwrap_or(0.0);
                            yields.faith += building
                                .effects
                                .get("citizen_faith")
                                .copied()
                                .unwrap_or(0.0);
                        }
                        if building.worship_belief.is_some() {
                            yields.faith += 1.0;
                        }
                    }
                    jobs.extend(std::iter::repeat_n((family, yields), slots));
                }
            });
        });
    }

    /// How many specialist slots each of a city's districts offers, with the
    /// tile the district stands on, for a client that lets a player fill them
    /// by hand. One row per district family that has any slot.
    pub fn city_specialist_slots(&self, cid: u32) -> Vec<(String, Pos, usize)> {
        let Some(city) = self.cities.get(&cid) else {
            return Vec::new();
        };
        let mut slots = std::collections::BTreeMap::<String, usize>::new();
        for (family, _) in self.city_specialist_jobs(city) {
            *slots.entry(family).or_insert(0) += 1;
        }
        let mut rows = Vec::new();
        for (district, position) in &city.districts {
            let family = self.district_family(*district).to_string();
            if let Some(count) = slots.remove(&family) {
                rows.push((family, *position, count));
            }
        }
        rows
    }

    /// Choose the actual population-worked tiles. It exhausts food-bearing and
    /// other usable tiles before falling back to specialists, while choosing
    /// by strategic value within each tier. It then performs the least-cost
    /// swaps needed to hit the food target. A final local improvement pass
    /// recovers strategic value without violating nutrition. This keeps the
    /// hot turn loop fast while preventing a production-focused governor from
    /// starving a city.
    pub fn city_citizen_plan(&self, cid: u32) -> CitizenPlan {
        self.city_citizen_plan_weighted(cid, None)
    }

    /// The same citizen assignment under a substituted weight vector.
    ///
    /// `None` is exactly [`Self::city_citizen_plan`] — this is additive and
    /// changes no behaviour. It exists so an instrument can ask what a city
    /// *would* work under different appetites without the engine adopting
    /// them, which is how `docs/OPENINGS.md` bounds the food ceiling on the
    /// capital: expansion is gated by capital growth, and the shipped weights
    /// value production at 1.55 against food at 1.25.
    pub fn city_citizen_plan_weighted(&self, cid: u32, weights: Option<Yields>) -> CitizenPlan {
        let mut city_ctx: Option<CityTileYieldContext> = None;
        self.city_citizen_plan_weighted_with_ctx(cid, weights, &mut city_ctx)
    }

    pub(super) fn city_citizen_plan_weighted_with_ctx(
        &self,
        cid: u32,
        weights: Option<Yields>,
        city_ctx: &mut Option<CityTileYieldContext>,
    ) -> CitizenPlan {
        // The city's own plan is kept beside its yields from one read-only
        // pass to the next; see `KeptDerivations`. A weighted probe is a
        // what-if and is neither kept nor answered from what is.
        if weights.is_some() {
            return self.city_citizen_plan_derived(cid, weights, city_ctx);
        }
        if let Some(plan) = self.kept_citizen_plan(cid) {
            return plan;
        }
        let plan = self.city_citizen_plan_derived(cid, None, city_ctx);
        self.keep_citizen_plan(cid, &plan);
        plan
    }

    /// Add a city's worked-tile (plus farm-food policy bonus) and specialist yields
    /// directly into `ys`, returning the number of employed citizens.
    ///
    /// On fresh derivations this consumes the yields already computed while ranking
    /// jobs (in exact ascending `Pos` and lexical `Name` order), avoiding a second
    /// pass over `map.tiles`, `query_memo.tile_yields`, and `city_specialist_jobs`,
    /// and skipping `Vec<Pos>`/`Vec<String>` allocations whenever no kept plan needs
    /// to be materialized.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn add_citizen_plan_yields(
        &self,
        cid: u32,
        center: Yields,
        weights: Option<Yields>,
        farm_food: f64,
        city_ctx: &mut Option<CityTileYieldContext>,
        cs_mask: Option<u16>,
        ys: &mut Yields,
    ) -> usize {
        let city = &self.cities[&cid];
        let trace_policy_reads = self.query_memo.policy_reads_on.get();
        let farm_name = citizen_names().farm;

        let apply_existing_plan = |worked_tiles: &[Pos],
                                   specialists: &[String],
                                   city_ctx: &mut Option<CityTileYieldContext>,
                                   ys: &mut Yields|
         -> usize {
            for &pos in worked_tiles {
                let tile_idx = self.map.tiles.index_of(pos);
                let tile = match tile_idx {
                    Some(idx) => &self.map.tiles.values().as_slice()[idx],
                    None => &self.map.tiles[&pos],
                };
                ys.add(self.workable_tile_yields_for_city_lazy(
                    city, pos, tile_idx, tile, city_ctx, cs_mask,
                ));
                if farm_food != 0.0 && !tile.pillaged && tile.improvement == Some(farm_name) {
                    ys.food += farm_food;
                }
            }
            if !specialists.is_empty() {
                let specialist_jobs = self.city_specialist_jobs(city);
                for family in specialists {
                    if let Some((_, specialist_yields)) = specialist_jobs
                        .iter()
                        .find(|(district, _)| district == family)
                    {
                        ys.add(*specialist_yields);
                    }
                }
            }
            worked_tiles.len() + specialists.len()
        };

        if weights.is_none() {
            if let Some(plan) = self.kept_citizen_plan(cid) {
                return apply_existing_plan(&plan.worked_tiles, &plan.specialists, city_ctx, ys);
            }
            if !self.observed_city_worked_tiles.is_empty() {
                if let Some(worked_tiles) = self.observed_city_worked_tiles.get(&cid) {
                    let specialists = self
                        .observed_city_specialists
                        .get(&cid)
                        .cloned()
                        .unwrap_or_default();
                    if self.kept_derivations_for(city.owner).is_some() {
                        let strategy = self.citizen_strategy(cid);
                        let plan = CitizenPlan {
                            strategy,
                            worked_tiles: worked_tiles.clone(),
                            specialists: specialists.clone(),
                        };
                        self.keep_citizen_plan(cid, &plan);
                    }
                    return apply_existing_plan(worked_tiles, &specialists, city_ctx, ys);
                }
            }
            let keep_plan = self.kept_derivations_for(city.owner).is_some();
            let (strategy, district_food, building_food) =
                self.citizen_strategy_with_food_inner(cid, keep_plan);
            let (employed, maybe_plan) = self.city_citizen_plan_jobs_for_yields(
                cid,
                strategy.weights,
                strategy.food_target,
                Some(center),
                Some((district_food, building_food)),
                city_ctx,
                cs_mask,
                keep_plan,
                farm_food,
                ys,
            );
            if let Some((worked_tiles, specialists)) = maybe_plan {
                let plan = CitizenPlan {
                    strategy,
                    worked_tiles,
                    specialists,
                };
                self.keep_citizen_plan(cid, &plan);
            }
            employed
        } else if let Some(custom_weights) = weights {
            if !trace_policy_reads {
                let food_target = self.citizen_food_target_for_weighted(cid);
                let (employed, _) = self.city_citizen_plan_jobs_for_yields(
                    cid,
                    custom_weights,
                    food_target,
                    Some(center),
                    None,
                    city_ctx,
                    cs_mask,
                    false,
                    farm_food,
                    ys,
                );
                employed
            } else {
                let (strategy, district_food, building_food) =
                    self.citizen_strategy_with_food_inner(cid, false);
                let (employed, _) = self.city_citizen_plan_jobs_for_yields(
                    cid,
                    custom_weights,
                    strategy.food_target,
                    Some(center),
                    Some((district_food, building_food)),
                    city_ctx,
                    cs_mask,
                    false,
                    farm_food,
                    ys,
                );
                employed
            }
        } else {
            0
        }
    }

    /// [`Self::city_citizen_plan_weighted`], worked out from the board.
    fn city_citizen_plan_derived(
        &self,
        cid: u32,
        weights: Option<Yields>,
        city_ctx: &mut Option<CityTileYieldContext>,
    ) -> CitizenPlan {
        // A live Firaxis mirror has already made its citizen assignment. Use that
        // exact baseline for ordinary planning and yields; weighted probes remain
        // counterfactual and deliberately run CIVVIS's governor below.
        if weights.is_none() && !self.observed_city_worked_tiles.is_empty() {
            if let Some(worked_tiles) = self.observed_city_worked_tiles.get(&cid) {
                let strategy = self.citizen_strategy(cid);
                return CitizenPlan {
                    strategy,
                    worked_tiles: worked_tiles.clone(),
                    specialists: self
                        .observed_city_specialists
                        .get(&cid)
                        .cloned()
                        .unwrap_or_default(),
                };
            }
        }
        let (mut strategy, district_food, building_food) = self.citizen_strategy_with_food(cid);
        if let Some(weights) = weights {
            strategy.weights = weights;
        }
        let (_, maybe_plan) = self.city_citizen_plan_jobs_for_yields(
            cid,
            strategy.weights,
            strategy.food_target,
            None,
            Some((district_food, building_food)),
            city_ctx,
            None,
            true,
            0.0,
            &mut Yields::default(),
        );
        let (worked_tiles, specialists) = maybe_plan.unwrap_or_default();
        CitizenPlan {
            strategy,
            worked_tiles,
            specialists,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn city_citizen_plan_jobs_for_yields(
        &self,
        cid: u32,
        weights: Yields,
        food_target: f64,
        precomputed_center: Option<Yields>,
        precomputed_food: Option<(f64, f64)>,
        city_ctx: &mut Option<CityTileYieldContext>,
        cs_mask: Option<u16>,
        materialize_plan: bool,
        farm_food: f64,
        ys_out: &mut Yields,
    ) -> (usize, Option<CitizenPlanSelection>) {
        let city = &self.cities[&cid];
        let trace_policy_reads = self.query_memo.policy_reads_on.get();
        let names = citizen_names();
        let farm_name = names.farm;
        let tables = super::worked_yield_tables(&self.rules);
        let has_tile_adj = !self.observed_tile_yield_adjustments.is_empty();
        let mut tile_memo_guard = self.query_memo.tile_yields.borrow_mut();
        if let Some(memo) = tile_memo_guard.as_mut() {
            let need = city.owned_tiles.len() + 1;
            if memo.capacity() - memo.len() < need && !memo.contains_key(&city.pos) {
                memo.reserve(need);
            }
        }
        let center = match precomputed_center {
            Some(c) => c,
            None => {
                let center_idx = self.map.tiles.index_of(city.pos);
                let center_tile = match center_idx {
                    Some(idx) => &self.map.tiles.values().as_slice()[idx],
                    None => &self.map.tiles[&city.pos],
                };
                let mut c = self.workable_tile_yields_for_city_with_memo(
                    city,
                    city.pos,
                    center_idx,
                    center_tile,
                    tables,
                    city_ctx,
                    tile_memo_guard.as_mut(),
                    has_tile_adj,
                    cs_mask,
                );
                c.food = c.food.max(2.0);
                c.production = c.production.max(1.0);
                c
            }
        };

        const FOOD_TILE_TIER: u8 = 0;
        const USABLE_TILE_TIER: u8 = 1;
        const SPECIALIST_TIER: u8 = 2;
        const BARREN_TILE_TIER: u8 = 3;

        // A zero food weight means food is a constraint, not an objective.
        // The Settler budget uses that state: rank every usable job by its
        // other yields first, then let the nutrition swaps below buy only the
        // food still required. Putting food-bearing tiles in the preferred
        // tier here would optimize food beyond that explicit target.
        let growth_supported =
            weights.food > 1e-9 && food_target > 2.0 * city.pop.max(0) as f64 + 1e-9;

        CITIZEN_CANDS.with(|cell| {
            let mut cands = cell.borrow_mut();
            cands.clear();
            let need = city.owned_tiles.len();
            if cands.capacity() < need {
                cands.reserve(need);
            }
            let map_tiles = self.map.tiles.values().as_slice();
            let dense_flat = self.map.sphere().is_none()
                && self.map.tiles.is_complete_dense()
                && matches!(
                    self.map.topology,
                    crate::world::Topology::Cylinder | crate::world::Topology::Rectangle
                );
            let width = self.map.width;
            let height = self.map.height;
            let wraps = self.map.topology == crate::world::Topology::Cylinder;
            let slot_slice = self.map.tiles.slot_slice();
            let mut tiles_already_sorted = true;
            let mut prev_tile_pos: Option<Pos> = None;
            for &pos in &city.owned_tiles {
                if pos == city.pos {
                    continue;
                }
                let (tile_idx, tile) = if dense_flat && (pos.1 as u32) < (height as u32) {
                    let mut col = pos.0 + (pos.1 >> 1);
                    if (col as u32) < (width as u32) {
                        let idx = slot_slice[(pos.1 * width + col) as usize] as usize;
                        (Some(idx), &map_tiles[idx])
                    } else if wraps {
                        col = col.rem_euclid(width);
                        let idx = slot_slice[(pos.1 * width + col) as usize] as usize;
                        (Some(idx), &map_tiles[idx])
                    } else {
                        (None, &self.map.tiles[&pos])
                    }
                } else {
                    match self.map.tiles.index_of(pos) {
                        Some(index) => (Some(index), &map_tiles[index]),
                        None => (None, &self.map.tiles[&pos]),
                    }
                };
                if tile.district.is_some()
                    || tile.district_foundation.is_some()
                    || tile.wonder.is_some()
                {
                    continue;
                }
                if tile
                    .improvement
                    .is_some_and(|improvement| tables.is_unworkable(improvement))
                {
                    continue;
                }
                if tiles_already_sorted && prev_tile_pos.is_some_and(|prev| pos < prev) {
                    tiles_already_sorted = false;
                }
                prev_tile_pos = Some(pos);
                let ys = self.workable_tile_yields_for_city_with_memo(
                    city,
                    pos,
                    tile_idx,
                    tile,
                    tables,
                    city_ctx,
                    tile_memo_guard.as_mut(),
                    has_tile_adj,
                    cs_mask,
                );
                let fallback_tier = if growth_supported && ys.food > 0.0 {
                    FOOD_TILE_TIER
                } else if ys.total() > 0.0 {
                    USABLE_TILE_TIER
                } else {
                    BARREN_TILE_TIER
                };
                let is_active_farm = !tile.pillaged && tile.improvement == Some(farm_name);
                cands.push(CitizenJob {
                    key: CitizenJobKey::tile(pos),
                    slot: CitizenSlot::Tile(pos),
                    yields: ys,
                    value: Self::citizen_value(ys, weights),
                    fallback_tier,
                    selected: false,
                    locked: false,
                    is_active_farm,
                });
            }
            drop(tile_memo_guard);
            let tile_cand_count = cands.len();
            if !city.districts.is_empty() && !city.buildings.is_empty() {
                CITIZEN_SPEC_JOBS.with(|spec_cell| {
                    let mut specialists = spec_cell.borrow_mut();
                    self.fill_specialist_jobs(city, &mut specialists);
                    for (index, &(district, yields)) in specialists.iter().enumerate() {
                        cands.push(CitizenJob {
                            key: CitizenJobKey::Specialist(district, index),
                            slot: CitizenSlot::Specialist(district),
                            yields,
                            value: Self::citizen_value(yields, weights),
                            fallback_tier: SPECIALIST_TIER,
                            selected: false,
                            locked: false,
                            is_active_farm: false,
                        });
                    }
                });
            }
            let has_specialists = cands.len() > tile_cand_count;
            let workers = (city.pop.max(0) as usize).min(cands.len());
            if !trace_policy_reads && workers == 0 {
                return (0, materialize_plan.then(|| (Vec::new(), Vec::new())));
            }
            if !trace_policy_reads && workers == cands.len() {
                if !materialize_plan && tiles_already_sorted {
                    for job in cands.iter() {
                        ys_out.add(job.yields);
                        if farm_food != 0.0 && job.is_active_farm {
                            ys_out.food += farm_food;
                        }
                    }
                    return (cands.len(), None);
                }
                return emit_selected_citizen_jobs(
                    &cands,
                    true,
                    materialize_plan,
                    has_specialists,
                    farm_name,
                    farm_food,
                    ys_out,
                );
            }
            // A citizen the seat placed by hand is seated before anyone else and
            // is never moved by the passes below. Without locks the first
            // `workers` jobs under `cmp_citizen_job` are taken, which is a
            // strict total order (unique `CitizenJobKey`). When `cands.len() <= 64`
            // and no locks exist, select the top `workers` indices into a `u64`
            // bitmask without permuting `cands`: whenever tiles were already in
            // ascending `Pos` order (the common case) and no nutrition swap runs,
            // iterating set bits in ascending index order visits every selected
            // tile in exact ascending `Pos` order and every selected specialist
            // in exact ascending `Name` order with zero struct swaps or sorts.
            let seat = &self.players[city.owner];
            let tile_locks = (!seat.citizen_locks.is_empty())
                .then(|| seat.citizen_locks.get(&cid))
                .flatten()
                .filter(|held| !held.is_empty());
            let slot_locks = (!seat.specialist_locks.is_empty())
                .then(|| seat.specialist_locks.get(&cid))
                .flatten()
                .filter(|held| !held.is_empty());
            let has_locks = tile_locks.is_some() || slot_locks.is_some();
            let mut placed = 0;
            let mut cands_sorted = false;
            let mut selected_mask: Option<u64> = None;
            let selected_food = if has_locks {
                cands.sort_by_shared(cmp_citizen_job);
                cands_sorted = true;
                // Specialist slots of one district are interchangeable, so the
                // first few the sort offers are the ones a placement holds.
                let mut seated = std::collections::BTreeMap::<Name, usize>::new();
                for job in cands.iter_mut() {
                    job.locked = match job.slot {
                        CitizenSlot::Tile(pos) => {
                            tile_locks.is_some_and(|held| held.contains(&pos))
                        }
                        CitizenSlot::Specialist(family) => {
                            let wanted = slot_locks
                                .and_then(|held| held.get(family.as_str()))
                                .copied()
                                .unwrap_or(0);
                            let count = seated.entry(family).or_insert(0);
                            *count += 1;
                            *count <= wanted
                        }
                    };
                    if placed < workers && job.locked {
                        job.selected = true;
                        placed += 1;
                    }
                }
                for job in cands.iter_mut() {
                    if placed >= workers {
                        break;
                    }
                    if !job.selected {
                        job.selected = true;
                        placed += 1;
                    }
                }
                cands
                    .iter()
                    .filter(|c| c.selected)
                    .map(|c| c.yields.food)
                    .sum::<f64>()
            } else if cands.len() <= 64 {
                #[inline(always)]
                fn f64_desc_key(v: f64) -> u64 {
                    let norm = if v == 0.0 { 0.0 } else { v };
                    let bits = norm.to_bits();
                    let asc = if (bits >> 63) != 0 {
                        !bits
                    } else {
                        bits ^ (1u64 << 63)
                    };
                    !asc
                }
                #[derive(Clone, Copy)]
                struct CandKey {
                    desc_val: u64,
                    tier: u8,
                    idx: u8,
                }
                let idx_ordered = tiles_already_sorted && !has_specialists;
                #[inline(always)]
                fn cand_key_lt(
                    a: CandKey,
                    b: CandKey,
                    cands: &[CitizenJob],
                    idx_ordered: bool,
                ) -> bool {
                    if a.tier != b.tier {
                        a.tier < b.tier
                    } else if a.desc_val != b.desc_val {
                        a.desc_val < b.desc_val
                    } else if idx_ordered {
                        a.idx < b.idx
                    } else {
                        cands[a.idx as usize].key < cands[b.idx as usize].key
                    }
                }
                let n = cands.len();
                let all_mask = if n == 64 { u64::MAX } else { (1u64 << n) - 1 };
                let mask = if workers == 0 {
                    0u64
                } else if workers == n {
                    all_mask
                } else if workers == 1 {
                    let mut best = CandKey {
                        desc_val: f64_desc_key(cands[0].value),
                        tier: cands[0].fallback_tier,
                        idx: 0,
                    };
                    for i in 1..n {
                        let k = CandKey {
                            desc_val: f64_desc_key(cands[i].value),
                            tier: cands[i].fallback_tier,
                            idx: i as u8,
                        };
                        if cand_key_lt(k, best, &cands, idx_ordered) {
                            best = k;
                        }
                    }
                    1u64 << best.idx
                } else if workers == 2 {
                    let k0 = CandKey {
                        desc_val: f64_desc_key(cands[0].value),
                        tier: cands[0].fallback_tier,
                        idx: 0,
                    };
                    let k1 = CandKey {
                        desc_val: f64_desc_key(cands[1].value),
                        tier: cands[1].fallback_tier,
                        idx: 1,
                    };
                    let (mut b0, mut b1) = if cand_key_lt(k1, k0, &cands, idx_ordered) {
                        (k1, k0)
                    } else {
                        (k0, k1)
                    };
                    for i in 2..n {
                        let k = CandKey {
                            desc_val: f64_desc_key(cands[i].value),
                            tier: cands[i].fallback_tier,
                            idx: i as u8,
                        };
                        if cand_key_lt(k, b1, &cands, idx_ordered) {
                            if cand_key_lt(k, b0, &cands, idx_ordered) {
                                b1 = b0;
                                b0 = k;
                            } else {
                                b1 = k;
                            }
                        }
                    }
                    (1u64 << b0.idx) | (1u64 << b1.idx)
                } else if workers == 3 {
                    let mut top = [
                        CandKey {
                            desc_val: f64_desc_key(cands[0].value),
                            tier: cands[0].fallback_tier,
                            idx: 0,
                        },
                        CandKey {
                            desc_val: f64_desc_key(cands[1].value),
                            tier: cands[1].fallback_tier,
                            idx: 1,
                        },
                        CandKey {
                            desc_val: f64_desc_key(cands[2].value),
                            tier: cands[2].fallback_tier,
                            idx: 2,
                        },
                    ];
                    if cand_key_lt(top[1], top[0], &cands, idx_ordered) {
                        top.swap(0, 1);
                    }
                    if cand_key_lt(top[2], top[1], &cands, idx_ordered) {
                        top.swap(1, 2);
                        if cand_key_lt(top[1], top[0], &cands, idx_ordered) {
                            top.swap(0, 1);
                        }
                    }
                    for i in 3..n {
                        let k = CandKey {
                            desc_val: f64_desc_key(cands[i].value),
                            tier: cands[i].fallback_tier,
                            idx: i as u8,
                        };
                        if cand_key_lt(k, top[2], &cands, idx_ordered) {
                            if cand_key_lt(k, top[1], &cands, idx_ordered) {
                                if cand_key_lt(k, top[0], &cands, idx_ordered) {
                                    top[2] = top[1];
                                    top[1] = top[0];
                                    top[0] = k;
                                } else {
                                    top[2] = top[1];
                                    top[1] = k;
                                }
                            } else {
                                top[2] = k;
                            }
                        }
                    }
                    (1u64 << top[0].idx) | (1u64 << top[1].idx) | (1u64 << top[2].idx)
                } else if workers + 1 == n {
                    let mut worst = CandKey {
                        desc_val: f64_desc_key(cands[0].value),
                        tier: cands[0].fallback_tier,
                        idx: 0,
                    };
                    for i in 1..n {
                        let k = CandKey {
                            desc_val: f64_desc_key(cands[i].value),
                            tier: cands[i].fallback_tier,
                            idx: i as u8,
                        };
                        if cand_key_lt(worst, k, &cands, idx_ordered) {
                            worst = k;
                        }
                    }
                    all_mask & !(1u64 << worst.idx)
                } else if workers + 2 == n {
                    let k0 = CandKey {
                        desc_val: f64_desc_key(cands[0].value),
                        tier: cands[0].fallback_tier,
                        idx: 0,
                    };
                    let k1 = CandKey {
                        desc_val: f64_desc_key(cands[1].value),
                        tier: cands[1].fallback_tier,
                        idx: 1,
                    };
                    let (mut w0, mut w1) = if cand_key_lt(k0, k1, &cands, idx_ordered) {
                        (k1, k0)
                    } else {
                        (k0, k1)
                    };
                    for i in 2..n {
                        let k = CandKey {
                            desc_val: f64_desc_key(cands[i].value),
                            tier: cands[i].fallback_tier,
                            idx: i as u8,
                        };
                        if cand_key_lt(w1, k, &cands, idx_ordered) {
                            if cand_key_lt(w0, k, &cands, idx_ordered) {
                                w1 = w0;
                                w0 = k;
                            } else {
                                w1 = k;
                            }
                        }
                    }
                    all_mask & !((1u64 << w0.idx) | (1u64 << w1.idx))
                } else if idx_ordered {
                    // Pack `(tier: 2 bits, desc_val: 64 bits, idx: 6 bits)` into a
                    // single `u128` in a reused TLS buffer so `select_nth_unstable`
                    // runs pure integer comparisons with zero stack zero-init and
                    // zero closure dispatch.
                    CITIZEN_IDX_KEYS.with(|kcell| {
                        let mut keys = kcell.borrow_mut();
                        keys.clear();
                        keys.reserve(n);
                        for (idx, job) in cands.iter().enumerate() {
                            keys.push(
                                (u128::from(job.fallback_tier) << 70)
                                    | (u128::from(f64_desc_key(job.value)) << 6)
                                    | (idx as u128),
                            );
                        }
                        keys.select_nth_unstable(workers - 1);
                        let mut m = 0u64;
                        for &k in &keys[..workers] {
                            m |= 1u64 << ((k & 63) as usize);
                        }
                        m
                    })
                } else {
                    // Pack `(desc_val, tier, idx)` into a 16-byte struct so
                    // `select_nth_unstable_by` fits 4 entries per cache line and
                    // avoids touching 96-byte `cands` entries except on exact ties.
                    let mut keys = [CandKey {
                        desc_val: 0,
                        tier: 0,
                        idx: 0,
                    }; 64];
                    for (slot, (idx, job)) in keys.iter_mut().zip(cands.iter().enumerate()).take(n)
                    {
                        *slot = CandKey {
                            desc_val: f64_desc_key(job.value),
                            tier: job.fallback_tier,
                            idx: idx as u8,
                        };
                    }
                    keys[..n].select_nth_unstable_by(workers - 1, |a, b| {
                        a.tier
                            .cmp(&b.tier)
                            .then_with(|| a.desc_val.cmp(&b.desc_val))
                            .then_with(|| cands[a.idx as usize].key.cmp(&cands[b.idx as usize].key))
                    });
                    let mut m = 0u64;
                    for k in &keys[..workers] {
                        m |= 1u64 << k.idx;
                    }
                    m
                };
                selected_mask = Some(mask);
                let mut sum = 0.0;
                let mut m = mask;
                while m != 0 {
                    let idx = m.trailing_zeros() as usize;
                    m &= m - 1;
                    sum += cands[idx].yields.food;
                }
                sum
            } else {
                if workers > 0 && workers < cands.len() {
                    cands.select_nth_unstable_by(workers - 1, cmp_citizen_job);
                }
                let mut sum = 0.0;
                for job in &cands[..workers] {
                    sum += job.yields.food;
                }
                sum
            };
            let emit_from_mask = |cands: &mut [CitizenJob],
                                  mask: u64,
                                  ys_out: &mut Yields|
             -> (usize, Option<CitizenPlanSelection>) {
                if tiles_already_sorted {
                    if !materialize_plan {
                        let mut m = mask;
                        let mut employed = 0usize;
                        while m != 0 {
                            let idx = m.trailing_zeros() as usize;
                            m &= m - 1;
                            let job = &cands[idx];
                            ys_out.add(job.yields);
                            if farm_food != 0.0 && job.is_active_farm {
                                ys_out.food += farm_food;
                            }
                            employed += 1;
                        }
                        return (employed, None);
                    }
                    let tile_mask = if tile_cand_count >= 64 {
                        u64::MAX
                    } else {
                        (1u64 << tile_cand_count) - 1
                    };
                    let mut tbits = mask & tile_mask;
                    let mut sbits = mask & !tile_mask;
                    let mut worked_tiles = Vec::with_capacity(tbits.count_ones() as usize);
                    let mut specialists = Vec::with_capacity(sbits.count_ones() as usize);
                    while tbits != 0 {
                        let idx = tbits.trailing_zeros() as usize;
                        tbits &= tbits - 1;
                        let job = &cands[idx];
                        ys_out.add(job.yields);
                        if farm_food != 0.0 && job.is_active_farm {
                            ys_out.food += farm_food;
                        }
                        if let CitizenSlot::Tile(pos) = job.slot {
                            worked_tiles.push(pos);
                        }
                    }
                    while sbits != 0 {
                        let idx = sbits.trailing_zeros() as usize;
                        sbits &= sbits - 1;
                        let job = &cands[idx];
                        ys_out.add(job.yields);
                        if let CitizenSlot::Specialist(family) = job.slot {
                            specialists.push(family.to_string());
                        }
                    }
                    let employed = worked_tiles.len() + specialists.len();
                    return (employed, Some((worked_tiles, specialists)));
                }
                if !materialize_plan {
                    // Collect only the `k` selected bits directly from `mask`
                    // rather than marking `cands` and rescanning all `cands.len()`
                    // entries inside `emit_selected_citizen_jobs`.
                    let tile_mask = if tile_cand_count >= 64 {
                        u64::MAX
                    } else {
                        (1u64 << tile_cand_count) - 1
                    };
                    let mut tbits = mask & tile_mask;
                    let mut sbits = mask & !tile_mask;
                    let mut employed = 0usize;
                    if tbits != 0 {
                        if tbits & (tbits - 1) == 0 {
                            let idx = tbits.trailing_zeros() as usize;
                            let job = &cands[idx];
                            ys_out.add(job.yields);
                            if farm_food != 0.0 && job.is_active_farm {
                                ys_out.food += farm_food;
                            }
                            employed = 1;
                        } else {
                            let mut sel_tiles = [((0i32, 0i32), 0u8); 64];
                            let mut sel_len = 0usize;
                            let mut sorted = true;
                            let mut prev_pos: Option<Pos> = None;
                            while tbits != 0 {
                                let idx = tbits.trailing_zeros() as usize;
                                tbits &= tbits - 1;
                                if let CitizenSlot::Tile(pos) = cands[idx].slot {
                                    if let Some(prev) = prev_pos {
                                        if pos < prev {
                                            sorted = false;
                                        }
                                    }
                                    prev_pos = Some(pos);
                                    sel_tiles[sel_len] = (pos, idx as u8);
                                    sel_len += 1;
                                }
                            }
                            let slice = &mut sel_tiles[..sel_len];
                            if !sorted && sel_len > 1 {
                                sort_small_by_key(slice, |(pos, _)| *pos);
                            }
                            for &(_, idx) in slice.iter() {
                                let job = &cands[idx as usize];
                                ys_out.add(job.yields);
                                if farm_food != 0.0 && job.is_active_farm {
                                    ys_out.food += farm_food;
                                }
                            }
                            employed = sel_len;
                        }
                    }
                    while sbits != 0 {
                        let idx = sbits.trailing_zeros() as usize;
                        sbits &= sbits - 1;
                        ys_out.add(cands[idx].yields);
                        employed += 1;
                    }
                    return (employed, None);
                }
                let mut m = mask;
                while m != 0 {
                    let idx = m.trailing_zeros() as usize;
                    m &= m - 1;
                    cands[idx].selected = true;
                }
                emit_selected_citizen_jobs(
                    cands,
                    false,
                    materialize_plan,
                    has_specialists,
                    farm_name,
                    farm_food,
                    ys_out,
                )
            };
            // Without locks or observed route overrides, all remaining fixed-food
            // sources (desert center, districts, buildings, routes, envoys, beliefs)
            // are nonnegative. Check cheap building food before scanning districts,
            // routes, or religion; when already well above `food_target`, neither
            // swap pass can run, so those scans can be skipped safely while keeping
            // exact original addition order whenever swaps may run.
            let can_early_skip =
                !has_locks && !trace_policy_reads && self.observed_route_yields.is_empty();
            let mut cached_building_food: Option<f64> = None;
            let skip_swaps = can_early_skip
                && (center.food + selected_food >= food_target + 1e-6
                    || match precomputed_food {
                        Some((df, bf)) => {
                            center.food + df + bf + selected_food >= food_target + 1e-6
                        }
                        None if !city.buildings.is_empty() => {
                            let mut bf = 0.0;
                            for name in &city.buildings {
                                bf += tables.building_food(&self.rules, *name);
                            }
                            cached_building_food = Some(bf);
                            center.food + bf + selected_food >= food_target + 1e-6
                        }
                        None => false,
                    });
            if skip_swaps {
                if let Some(mask) = selected_mask {
                    return emit_from_mask(&mut cands, mask, ys_out);
                }
                return emit_selected_citizen_jobs(
                    &cands[..workers],
                    true,
                    materialize_plan,
                    has_specialists,
                    farm_name,
                    farm_food,
                    ys_out,
                );
            }
            // Fixed food (buildings, districts, routes, envoys, beliefs) satisfies
            // nutrition before citizens are pulled off more valuable jobs. This is
            // important for granary/harbor cities: food infrastructure should let
            // their population work production or specialty yields.
            let mut food = center.food;
            if !seat.is_minor && !seat.is_barbarian {
                food += self.desert_center_yields(city.owner, city.pos).food;
            }
            if let Some((district_food, building_food)) = precomputed_food {
                food += district_food;
                food += building_food;
            } else {
                for (name, pos) in &city.districts {
                    food += self.district_yields(name, *pos).food;
                }
                if let Some(bf) = cached_building_food {
                    food += bf;
                } else {
                    for name in &city.buildings {
                        food += tables.building_food(&self.rules, *name);
                    }
                }
            }
            if can_early_skip && food + selected_food >= food_target + 1e-6 {
                if let Some(mask) = selected_mask {
                    return emit_from_mask(&mut cands, mask, ys_out);
                }
                return emit_selected_citizen_jobs(
                    &cands[..workers],
                    true,
                    materialize_plan,
                    has_specialists,
                    farm_name,
                    farm_food,
                    ys_out,
                );
            }
            if !self.routes.is_empty() {
                let has_observed_routes = !self.observed_route_yields.is_empty();
                for route in self.routes.iter().filter(|r| r.origin == cid) {
                    if let Some(dest_owner) = self.cities.owner_of(route.dest) {
                        food += if has_observed_routes {
                            self.observed_route_yields
                                .get(&(cid, route.dest))
                                .map_or_else(
                                    || self.route_yields(route.dest, dest_owner == city.owner).food,
                                    |observed| observed.food,
                                )
                        } else {
                            self.route_yields(route.dest, dest_owner == city.owner).food
                        };
                    }
                }
            }
            // City-state envoy bonuses (`envoy_yields`) only grant science,
            // culture, faith, production, or gold — never food — and record no
            // policy reads, so they contribute 0.0 to the nutrition check.
            if !city.pressure.is_empty() && !city.buildings.is_empty() {
                if let Some(religion) = self.city_religion(city) {
                    let shrine_food = self.religion_belief_effect(religion, names.shrine_food);
                    if shrine_food != 0.0
                        && self.city_has_active_building_family(city, names.shrine)
                    {
                        food += shrine_food;
                    }
                    let temple_food = self.religion_belief_effect(religion, names.temple_food);
                    if temple_food != 0.0
                        && self.city_has_active_building_family(city, names.temple)
                    {
                        food += temple_food;
                    }
                }
            }
            food += selected_food;

            if !has_locks && food + 1e-9 >= food_target {
                if let Some(mask) = selected_mask {
                    return emit_from_mask(&mut cands, mask, ys_out);
                }
                return emit_selected_citizen_jobs(
                    &cands[..workers],
                    true,
                    materialize_plan,
                    has_specialists,
                    farm_name,
                    farm_food,
                    ys_out,
                );
            }
            if !cands_sorted {
                if selected_mask.is_some() {
                    // `cands` stayed in original order for the bitmask fast path;
                    // sort it now for the exact epsilon tie-breaking order expected
                    // by the nutrition and local-improvement swap passes.
                    cands.sort_by_shared(cmp_citizen_job);
                } else {
                    // Every job in `..workers` precedes every job in `workers..`
                    // under the strict total order `cmp_citizen_job`, so sorting
                    // the two partitions reproduces the exact full-sort order
                    // expected by the epsilon tie-breakers in the swap loops.
                    if workers > 1 {
                        cands[..workers].sort_by_shared(cmp_citizen_job);
                    }
                    if cands.len() - workers > 1 {
                        cands[workers..].sort_by_shared(cmp_citizen_job);
                    }
                }
                for job in &mut cands[..workers] {
                    job.selected = true;
                }
            }

            run_citizen_nutrition_swaps(&mut cands, food, food_target, has_locks);

            emit_selected_citizen_jobs(
                &cands,
                false,
                materialize_plan,
                has_specialists,
                farm_name,
                farm_food,
                ys_out,
            )
        })
    }
}

#[inline(never)]
fn emit_selected_citizen_jobs(
    cands: &[CitizenJob],
    all_selected: bool,
    materialize_plan: bool,
    has_specialists: bool,
    farm_name: Name,
    farm_food: f64,
    ys_out: &mut Yields,
) -> (usize, Option<CitizenPlanSelection>) {
    if !materialize_plan {
        if all_selected && cands.len() == 1 {
            let job = &cands[0];
            ys_out.add(job.yields);
            if farm_food != 0.0 && job.is_active_farm {
                ys_out.food += farm_food;
            }
            return (1, None);
        }
        if all_selected && !has_specialists && cands.len() == 2 {
            let (a, b) = match (cands[0].slot, cands[1].slot) {
                (CitizenSlot::Tile(p0), CitizenSlot::Tile(p1)) if p1 < p0 => (&cands[1], &cands[0]),
                _ => (&cands[0], &cands[1]),
            };
            ys_out.add(a.yields);
            if farm_food != 0.0 && a.is_active_farm {
                ys_out.food += farm_food;
            }
            ys_out.add(b.yields);
            if farm_food != 0.0 && b.is_active_farm {
                ys_out.food += farm_food;
            }
            return (2, None);
        }
        if !has_specialists && cands.len() <= 32 {
            let mut sel_tiles = [((0i32, 0i32), 0u32); 32];
            let mut sel_tiles_len = 0usize;
            let mut tiles_sorted = true;
            let mut prev_pos: Option<Pos> = None;
            for (idx, job) in cands.iter().enumerate() {
                if all_selected || job.selected {
                    if let CitizenSlot::Tile(pos) = job.slot {
                        if let Some(prev) = prev_pos {
                            if pos < prev {
                                tiles_sorted = false;
                            }
                        }
                        prev_pos = Some(pos);
                        sel_tiles[sel_tiles_len] = (pos, idx as u32);
                        sel_tiles_len += 1;
                    }
                }
            }
            let tiles_slice = &mut sel_tiles[..sel_tiles_len];
            if !tiles_sorted && sel_tiles_len > 1 {
                sort_small_by_key(tiles_slice, |(pos, _)| *pos);
            }
            for &(_, idx) in tiles_slice.iter() {
                let job = &cands[idx as usize];
                ys_out.add(job.yields);
                if farm_food != 0.0 && job.is_active_farm {
                    ys_out.food += farm_food;
                }
            }
            return (sel_tiles_len, None);
        }
        if cands.len() <= 32 {
            let mut sel_tiles = [((0i32, 0i32), 0u32); 32];
            let mut sel_tiles_len = 0usize;
            let mut sel_specs = [(farm_name, 0u32); 32];
            let mut sel_specs_len = 0usize;
            let mut tiles_sorted = true;
            let mut prev_pos: Option<Pos> = None;
            let mut specs_sorted = true;
            let mut prev_spec: Option<Name> = None;
            for (idx, job) in cands.iter().enumerate() {
                if all_selected || job.selected {
                    match job.slot {
                        CitizenSlot::Tile(pos) => {
                            if let Some(prev) = prev_pos {
                                if pos < prev {
                                    tiles_sorted = false;
                                }
                            }
                            prev_pos = Some(pos);
                            sel_tiles[sel_tiles_len] = (pos, idx as u32);
                            sel_tiles_len += 1;
                        }
                        CitizenSlot::Specialist(family) => {
                            if let Some(prev) = prev_spec {
                                if family < prev {
                                    specs_sorted = false;
                                }
                            }
                            prev_spec = Some(family);
                            sel_specs[sel_specs_len] = (family, idx as u32);
                            sel_specs_len += 1;
                        }
                    }
                }
            }
            let tiles_slice = &mut sel_tiles[..sel_tiles_len];
            if !tiles_sorted && sel_tiles_len > 1 {
                sort_small_by_key(tiles_slice, |(pos, _)| *pos);
            }
            let specs_slice = &mut sel_specs[..sel_specs_len];
            if !specs_sorted && sel_specs_len > 1 {
                sort_small_by_key(specs_slice, |(family, _)| *family);
            }
            for &(_, idx) in tiles_slice.iter() {
                let job = &cands[idx as usize];
                ys_out.add(job.yields);
                if farm_food != 0.0 && job.is_active_farm {
                    ys_out.food += farm_food;
                }
            }
            for &(_, idx) in specs_slice.iter() {
                ys_out.add(cands[idx as usize].yields);
            }
            return (sel_tiles_len + sel_specs_len, None);
        }
    }
    CITIZEN_YIELD_TILE_IDX.with(|tile_cell| {
        CITIZEN_YIELD_SPEC_IDX.with(|spec_cell| {
            let mut sel_tiles = tile_cell.borrow_mut();
            let mut sel_specs = spec_cell.borrow_mut();
            sel_tiles.clear();
            sel_specs.clear();
            let mut tiles_sorted = true;
            let mut prev_pos: Option<Pos> = None;
            let mut specs_sorted = true;
            let mut prev_spec: Option<Name> = None;
            for (idx, job) in cands.iter().enumerate() {
                if all_selected || job.selected {
                    match job.slot {
                        CitizenSlot::Tile(pos) => {
                            if let Some(prev) = prev_pos {
                                if pos < prev {
                                    tiles_sorted = false;
                                }
                            }
                            prev_pos = Some(pos);
                            sel_tiles.push((pos, idx as u32));
                        }
                        CitizenSlot::Specialist(family) => {
                            if let Some(prev) = prev_spec {
                                if family < prev {
                                    specs_sorted = false;
                                }
                            }
                            prev_spec = Some(family);
                            sel_specs.push((family, idx as u32));
                        }
                    }
                }
            }
            if !tiles_sorted && sel_tiles.len() > 1 {
                sort_small_by_key(&mut sel_tiles, |(pos, _)| *pos);
            }
            if !specs_sorted && sel_specs.len() > 1 {
                sort_small_by_key(&mut sel_specs, |(family, _)| *family);
            }
            for &(_, idx) in sel_tiles.iter() {
                let job = &cands[idx as usize];
                ys_out.add(job.yields);
                if farm_food != 0.0 && job.is_active_farm {
                    ys_out.food += farm_food;
                }
            }
            for &(_, idx) in sel_specs.iter() {
                ys_out.add(cands[idx as usize].yields);
            }
            let employed = sel_tiles.len() + sel_specs.len();
            let plan = materialize_plan.then(|| {
                let worked_tiles = sel_tiles.iter().map(|(pos, _)| *pos).collect();
                let specialists = sel_specs
                    .iter()
                    .map(|(family, _)| family.to_string())
                    .collect();
                (worked_tiles, specialists)
            });
            (employed, plan)
        })
    })
}

#[inline(never)]
fn run_citizen_nutrition_swaps(
    cands: &mut [CitizenJob],
    mut food: f64,
    food_target: f64,
    has_locks: bool,
) {
    // Meet nutrition through the smallest strategic-value sacrifice per
    // useful food. The loop is bounded by the candidate count because
    // every accepted swap strictly raises collected food.
    let mut nutrition_swapped = false;
    for _ in 0..cands.len() {
        if food + 1e-9 >= food_target {
            break;
        }
        let mut max_unsel_food = f64::NEG_INFINITY;
        for c in cands.iter() {
            if !c.selected && c.yields.food > max_unsel_food {
                max_unsel_food = c.yields.food;
            }
        }
        if max_unsel_food == f64::NEG_INFINITY {
            break;
        }
        let need = food_target - food;
        let mut best: Option<(f64, f64, CitizenJobKey, CitizenJobKey, usize, usize)> = None;
        for (out, a) in cands.iter().enumerate() {
            if !a.selected || a.locked || max_unsel_food - a.yields.food <= 1e-9 {
                continue;
            }
            let a_food = a.yields.food;
            let a_value = a.value;
            let a_key = a.key;
            for (inside, b) in cands.iter().enumerate() {
                if b.selected {
                    continue;
                }
                let food_gain = b.yields.food - a_food;
                if food_gain <= 1e-9 {
                    continue;
                }
                let value_gain = b.value - a_value;
                let useful_food = food_gain.min(need);
                let efficiency = value_gain / useful_food;
                let candidate = (efficiency, value_gain, a_key, b.key, out, inside);
                if best
                    .as_ref()
                    .map(|old| {
                        candidate.0 > old.0 + 1e-9
                            || ((candidate.0 - old.0).abs() < 1e-9
                                && (candidate.1 > old.1 + 1e-9
                                    || ((candidate.1 - old.1).abs() < 1e-9
                                        && (candidate.2, candidate.3) < (old.2, old.3))))
                    })
                    .unwrap_or(true)
                {
                    best = Some(candidate);
                }
            }
        }
        match best {
            Some((_, _, _, _, out, inside)) => {
                cands[out].selected = false;
                cands[inside].selected = true;
                food += cands[inside].yields.food - cands[out].yields.food;
                nutrition_swapped = true;
            }
            None => break,
        }
    }

    // One-swap local optimum under the nutrition constraint. When nothing
    // is hand-locked and no nutrition swap ran, the selected set is the exact
    // prefix of `cands` sorted by `(fallback_tier ASC, value DESC)`, so no
    // swap with `b.fallback_tier <= a.fallback_tier` can have positive
    // `value_gain`.
    if nutrition_swapped || has_locks {
        for _ in 0..cands.len() {
            let mut best: Option<(f64, CitizenJobKey, CitizenJobKey, usize, usize)> = None;
            for (out, a) in cands
                .iter()
                .enumerate()
                .filter(|(_, c)| c.selected && !c.locked)
            {
                for (inside, b) in cands.iter().enumerate().filter(|(_, c)| !c.selected) {
                    if b.fallback_tier > a.fallback_tier {
                        continue;
                    }
                    let value_gain = b.value - a.value;
                    let next_food = food + b.yields.food - a.yields.food;
                    if value_gain <= 1e-9 || next_food + 1e-9 < food_target {
                        continue;
                    }
                    let candidate = (value_gain, a.key, b.key, out, inside);
                    if best
                        .as_ref()
                        .map(|old| {
                            candidate.0 > old.0 + 1e-9
                                || ((candidate.0 - old.0).abs() < 1e-9
                                    && (candidate.1, candidate.2) < (old.1, old.2))
                        })
                        .unwrap_or(true)
                    {
                        best = Some(candidate);
                    }
                }
            }
            match best {
                Some((_, _, _, out, inside)) => {
                    cands[out].selected = false;
                    cands[inside].selected = true;
                    food += cands[inside].yields.food - cands[out].yields.food;
                }
                None => break,
            }
        }
    }
}

#[cfg(test)]
mod worked_backlog_memo_tests;
