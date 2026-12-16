//! Great People: points, offers, recruitment, patronage and their effects.
//!
//! Points per turn and the market (`great_person_points_per_turn`,
//! `refresh_great_person_offers`, `gp_cost`, patronage prices), what blocks
//! or allows an offer, activating and claiming a Great Person, and the
//! effects: district and named effects, the land units that Great Generals
//! and Admirals lead, and the recruit/patronize orders.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use super::*;

const GP_KIND_NAMES: [&str; 9] = [
    "admiral",
    "artist",
    "engineer",
    "general",
    "merchant",
    "musician",
    "prophet",
    "scientist",
    "writer",
];

#[inline]
fn gp_kind_slot(kind: &str) -> Option<usize> {
    match kind {
        "admiral" => Some(0),
        "artist" => Some(1),
        "engineer" => Some(2),
        "general" => Some(3),
        "merchant" => Some(4),
        "musician" => Some(5),
        "prophet" => Some(6),
        "scientist" => Some(7),
        "writer" => Some(8),
        _ => None,
    }
}

struct GpKindIndex {
    rules: std::sync::Weak<crate::rules::Rules>,
    listed_total: usize,
    by_slot: [Box<[Name]>; 9],
    /// Flat per-building `(start, len)` into `gpp_entries` for `spec.great_person_points`.
    building_gpp_range: Vec<(u16, u16)>,
    /// Optional `(policy_idx, gp_slot)` for buildings affected by `gpp_*_per_*` policy cards.
    building_policy_slot: Vec<Option<(u8, u8)>>,
    /// Precomputed building parent district family indexed by building `Name::id()`.
    building_district_family: Vec<Option<Name>>,
    /// Flat per-district `(start, len)` into `gpp_entries` for `spec.great_person_points`.
    district_gpp_range: Vec<(u16, u16)>,
    /// Flat per-wonder `(start, len)` into `gpp_entries` for `spec.great_person_points`.
    wonder_gpp_range: Vec<(u16, u16)>,
    /// Shared GPP entries `(slot_or_255, kind_name, points)`.
    gpp_entries: Box<[(u8, Name, f64)]>,
    /// Precomputed district family indexed by district `Name::id()`.
    district_family: Vec<Option<Name>>,
    /// Bitmask of Stockholm/Bologna GPP slots (`0..9`) indexed by district `Name::id()`.
    district_stockholm_mask: Vec<u16>,
    /// Flat policy `gpp_<kind>` slot deltas indexed by policy `Name::id()`.
    policy_gpp_slots: Vec<Option<[f64; 9]>>,
    /// Flat policy `(start, len)` into `policy_bldg_entries` for `gpp_*_per_*` effects.
    policy_bldg_range: Vec<(u16, u16)>,
    policy_bldg_entries: Box<[(u8, f64)]>,
}

const GP_BLDG_POLICY_COUNT: usize = 13;

#[inline]
fn gp_building_policy_info(name: &str) -> Option<(u8, u8)> {
    match name {
        "art_museum" => Some((0, 1)),
        "workshop" => Some((1, 2)),
        "broadcast_center" => Some((2, 5)),
        "armory" => Some((3, 3)),
        "military_academy" => Some((4, 3)),
        "bank" => Some((5, 4)),
        "stock_exchange" => Some((6, 4)),
        "shipyard" => Some((7, 0)),
        "seaport" => Some((8, 0)),
        "university" => Some((9, 7)),
        "research_lab" => Some((10, 7)),
        "factory" => Some((11, 2)),
        "coal_power_plant" | "oil_power_plant" | "nuclear_power_plant" => Some((12, 2)),
        _ => None,
    }
}

#[inline]
fn gp_building_policy_effect_name(idx: usize) -> Name {
    match idx {
        0 => crate::name!("gpp_artist_per_art_museum"),
        1 => crate::name!("gpp_engineer_per_workshop"),
        2 => crate::name!("gpp_musician_per_broadcast_center"),
        3 => crate::name!("gpp_general_per_armory"),
        4 => crate::name!("gpp_general_per_military_academy"),
        5 => crate::name!("gpp_merchant_per_bank"),
        6 => crate::name!("gpp_merchant_per_stock_exchange"),
        7 => crate::name!("gpp_admiral_per_shipyard"),
        8 => crate::name!("gpp_admiral_per_seaport"),
        9 => crate::name!("gpp_scientist_per_university"),
        10 => crate::name!("gpp_scientist_per_research_lab"),
        11 => crate::name!("gpp_engineer_per_factory"),
        _ => crate::name!("gpp_engineer_per_power_plant"),
    }
}

impl GpKindIndex {
    fn build(rules: &Arc<crate::rules::Rules>) -> Self {
        let listed_total: usize = rules.great_people_by_kind.values().map(Vec::len).sum();
        let by_slot = std::array::from_fn(|i| {
            rules
                .great_people_by_kind
                .get(GP_KIND_NAMES[i])
                .cloned()
                .unwrap_or_default()
                .into_boxed_slice()
        });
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

        let mut gpp_entries: Vec<(u8, Name, f64)> = Vec::new();
        let mut push_gpp = |map: &BTreeMap<String, f64>| -> (u16, u16) {
            let start = gpp_entries.len() as u16;
            for (kind, &pts) in map {
                let slot = gp_kind_slot(kind.as_str()).map_or(u8::MAX, |s| s as u8);
                gpp_entries.push((slot, Name::new(kind.as_str()), pts));
            }
            let len = (gpp_entries.len() as u16) - start;
            (start, len)
        };

        let mut max_b = 0usize;
        for &b in rules.buildings.keys() {
            max_b = max_b.max(b.id() as usize + 1);
        }
        let mut building_gpp_range = vec![(0u16, 0u16); max_b];
        let mut building_policy_slot = vec![None; max_b];
        let mut building_district_family = vec![None; max_b];
        for (&b, spec) in &rules.buildings {
            let idx = b.id() as usize;
            if !spec.great_person_points.is_empty() {
                building_gpp_range[idx] = push_gpp(&spec.great_person_points);
            }
            building_policy_slot[idx] = gp_building_policy_info(b.as_str());
            building_district_family[idx] = spec.district.map(&district_family_of);
        }

        let mut max_d = 0usize;
        for &d in rules.districts.keys() {
            max_d = max_d.max(d.id() as usize + 1);
        }
        let mut district_gpp_range = vec![(0u16, 0u16); max_d];
        let mut district_family = vec![None; max_d];
        let mut district_stockholm_mask = vec![0u16; max_d];
        for (&d, spec) in &rules.districts {
            let idx = d.id() as usize;
            let fam = district_family_of(d);
            district_family[idx] = Some(fam);
            district_stockholm_mask[idx] = match fam.as_str() {
                "encampment" => 1u16 << 3,
                "harbor" => 1u16 << 0,
                "campus" => 1u16 << 7,
                "holy_site" => 1u16 << 6,
                "theater_square" => (1u16 << 8) | (1u16 << 1) | (1u16 << 5),
                "industrial_zone" => 1u16 << 2,
                "commercial_hub" => 1u16 << 4,
                _ => 0,
            };
            if !spec.great_person_points.is_empty() {
                district_gpp_range[idx] = push_gpp(&spec.great_person_points);
            }
        }

        let mut max_w = 0usize;
        for &w in rules.wonders.keys() {
            max_w = max_w.max(w.id() as usize + 1);
        }
        let mut wonder_gpp_range = vec![(0u16, 0u16); max_w];
        for (&w, spec) in &rules.wonders {
            if !spec.great_person_points.is_empty() {
                wonder_gpp_range[w.id() as usize] = push_gpp(&spec.great_person_points);
            }
        }

        let slot_effect_names = [
            (3usize, crate::name!("gpp_general")),
            (0, crate::name!("gpp_admiral")),
            (7, crate::name!("gpp_scientist")),
            (6, crate::name!("gpp_prophet")),
            (8, crate::name!("gpp_writer")),
            (1, crate::name!("gpp_artist")),
            (2, crate::name!("gpp_engineer")),
            (4, crate::name!("gpp_merchant")),
            (5, crate::name!("gpp_musician")),
        ];
        let bldg_effect_names: [Name; GP_BLDG_POLICY_COUNT] =
            std::array::from_fn(gp_building_policy_effect_name);
        let mut policy_gpp_slots: Vec<Option<[f64; 9]>> = Vec::new();
        let mut policy_bldg_range: Vec<(u16, u16)> = Vec::new();
        let mut policy_bldg_entries: Vec<(u8, f64)> = Vec::new();
        for (&pname, spec) in &rules.policies {
            if spec.effects.is_empty() {
                continue;
            }
            let pid = pname.id() as usize;
            let mut row = [0.0f64; 9];
            let mut any_slot = false;
            for &(slot, ename) in &slot_effect_names {
                if let Some(val) = spec.effects.get_name(ename) {
                    if val != 0.0 {
                        row[slot] = val;
                        any_slot = true;
                    }
                }
            }
            if any_slot {
                if pid >= policy_gpp_slots.len() {
                    policy_gpp_slots.resize(pid + 1, None);
                }
                policy_gpp_slots[pid] = Some(row);
            }
            let start = policy_bldg_entries.len() as u16;
            for (pidx, &ename) in bldg_effect_names.iter().enumerate() {
                if let Some(val) = spec.effects.get_name(ename) {
                    if val != 0.0 {
                        policy_bldg_entries.push((pidx as u8, val));
                    }
                }
            }
            let len = (policy_bldg_entries.len() as u16) - start;
            if len > 0 {
                if pid >= policy_bldg_range.len() {
                    policy_bldg_range.resize(pid + 1, (0, 0));
                }
                policy_bldg_range[pid] = (start, len);
            }
        }

        Self {
            rules: Arc::downgrade(rules),
            listed_total,
            by_slot,
            building_gpp_range,
            building_policy_slot,
            building_district_family,
            district_gpp_range,
            wonder_gpp_range,
            gpp_entries: gpp_entries.into_boxed_slice(),
            district_family,
            district_stockholm_mask,
            policy_gpp_slots,
            policy_bldg_range,
            policy_bldg_entries: policy_bldg_entries.into_boxed_slice(),
        }
    }

    #[inline]
    fn matches(&self, rules: &Arc<crate::rules::Rules>) -> bool {
        std::ptr::eq(self.rules.as_ptr(), Arc::as_ptr(rules)) && self.rules.strong_count() > 0
    }
}

thread_local! {
    static GP_KIND_INDEX: std::cell::RefCell<[Option<GpKindIndex>; 4]> =
        const { std::cell::RefCell::new([None, None, None, None]) };
}

#[inline]
fn with_gp_kind_index<R>(
    rules: &Arc<crate::rules::Rules>,
    f: impl FnOnce(Option<&GpKindIndex>) -> R,
) -> R {
    GP_KIND_INDEX.with(|cell| {
        if let Ok(slots) = cell.try_borrow() {
            for slot in slots.iter() {
                if let Some(t) = slot.as_ref() {
                    if t.matches(rules) {
                        return f(Some(t));
                    }
                }
            }
        }
        if Arc::strong_count(rules) <= 1 {
            return f(None);
        }
        let Ok(mut slots) = cell.try_borrow_mut() else {
            return f(None);
        };
        if let Some(idx) = slots
            .iter()
            .position(|slot| slot.as_ref().is_some_and(|t| t.matches(rules)))
        {
            if idx != 0 {
                slots[..=idx].rotate_right(1);
            }
            return f(slots[0].as_ref());
        }
        let built = GpKindIndex::build(rules);
        slots.rotate_right(1);
        slots[0] = Some(built);
        f(slots[0].as_ref())
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct GpMarketCacheKey {
    rules_ptr: usize,
    rules_gp_len: usize,
    retired_state_id: u64,
    offer_costs_state_id: u64,
    world_era: usize,
    speed_scale_bits: u64,
}

struct GpMarketCacheEntry {
    key: GpMarketCacheKey,
    rules_weak: std::sync::Weak<crate::rules::Rules>,
    /// Per GP kind slot (`0..9`): `None` = not computed yet, `Some(None)` = class exhausted,
    /// `Some(Some(id))` = current unretired Great Person id.
    current: [Option<Option<Name>>; 9],
    /// Per GP kind slot (`0..9`): `None` = not computed yet, `Some(None)` = class exhausted,
    /// `Some(Some(cost))` = exact point cost (from `great_person_offer_costs` or market formula).
    offer_cost: [Option<Option<f64>>; 9],
    /// Per GP kind slot (`0..9`): cached `great_person_class_earnable` roster availability.
    has_unretired: [Option<bool>; 9],
}

thread_local! {
    static GP_MARKET_CACHE: std::cell::RefCell<[Option<GpMarketCacheEntry>; 4]> =
        const { std::cell::RefCell::new([None, None, None, None]) };
}

impl Game {
    #[inline]
    fn gp_market_cache_key(&self) -> GpMarketCacheKey {
        GpMarketCacheKey {
            rules_ptr: std::sync::Arc::as_ptr(&self.rules) as usize,
            rules_gp_len: self.rules.great_people.len(),
            retired_state_id: self.retired_great_people.state_id(),
            offer_costs_state_id: self.great_person_offer_costs.state_id(),
            world_era: self.world_era,
            speed_scale_bits: self.game_speed.scale(100.0).to_bits(),
        }
    }

    #[inline]
    fn with_gp_market_cache_mut<R>(&self, f: impl FnOnce(&mut GpMarketCacheEntry) -> R) -> R {
        let key = self.gp_market_cache_key();
        GP_MARKET_CACHE.with(|cell| {
            let mut slots = cell.borrow_mut();
            if let Some(pos) = slots.iter().position(|slot| {
                slot.as_ref().is_some_and(|e| {
                    e.key == key
                        && e.rules_weak.strong_count() > 0
                        && std::ptr::eq(e.rules_weak.as_ptr(), std::sync::Arc::as_ptr(&self.rules))
                })
            }) {
                if pos != 0 {
                    slots[..=pos].rotate_right(1);
                }
                return f(slots[0].as_mut().unwrap());
            }
            slots.rotate_right(1);
            slots[0] = Some(GpMarketCacheEntry {
                key,
                rules_weak: std::sync::Arc::downgrade(&self.rules),
                current: [None; 9],
                offer_cost: [None; 9],
                has_unretired: [None; 9],
            });
            f(slots[0].as_mut().unwrap())
        })
    }

    pub fn current_great_person(
        &self,
        kind: &str,
    ) -> Option<(&str, &crate::rules::GreatPersonSpec)> {
        // The class's people are listed at load in the order this takes them
        // (`Rules::great_people_by_kind`): the first not yet retired is the
        // earliest-era, lowest-id one the walk over the whole ruleset would
        // choose. A ruleset edited after load (tests trim it with `retain` or
        // add to it with `insert`) no longer matches its lists — the totals
        // differ, or a listed person is gone — and is walked as before.
        let rules = &self.rules;
        if let Some(slot) = gp_kind_slot(kind) {
            let cached = self.with_gp_market_cache_mut(|entry| {
                if let Some(found) = entry.current[slot] {
                    return Some(found);
                }
                let fast = with_gp_kind_index(rules, |idx_opt| {
                    let idx = idx_opt?;
                    if idx.listed_total != rules.great_people.len() {
                        return None;
                    }
                    let people: &[Name] = &idx.by_slot[slot];
                    let has_retired = !self.retired_great_people.is_empty();
                    for &id in people {
                        if has_retired && self.retired_great_people.contains(id.as_str()) {
                            continue;
                        }
                        return Some(Some(id));
                    }
                    Some(None)
                });
                if let Some(found) = fast {
                    entry.current[slot] = Some(found);
                    entry.has_unretired[slot] = Some(found.is_some());
                    return Some(found);
                }
                None
            });
            if let Some(found) = cached {
                let id = found?;
                if let Some(spec) = rules.great_people.get_interned(id) {
                    return Some((id.as_str(), spec));
                }
            }
        }
        let listed = rules
            .great_people_by_kind
            .values()
            .map(Vec::len)
            .sum::<usize>();
        if listed == rules.great_people.len() {
            let people = rules
                .great_people_by_kind
                .get(kind)
                .map_or(&[][..], Vec::as_slice);
            let mut current = None;
            let mut stale = false;
            let has_retired = !self.retired_great_people.is_empty();
            for &id in people {
                if has_retired && self.retired_great_people.contains(id.as_str()) {
                    continue;
                }
                match rules.great_people.get_interned(id) {
                    Some(spec) => current = Some((id.as_str(), spec)),
                    None => stale = true,
                }
                break;
            }
            if !stale {
                return current;
            }
        }
        rules
            .great_people
            .iter()
            .filter(|(id, spec)| {
                spec.kind == kind && !self.retired_great_people.contains(id.as_str())
            })
            .min_by_key(|(id, spec)| (spec.era, *id))
            .map(|(id, spec)| (id.as_str(), spec))
    }

    /// A class can run out through recruitment or the Great Merchant
    /// spent on a Corporation. That retires its cards for every
    /// civilization, including players with no points in the class.
    pub(super) fn retire_great_person(&mut self, id: String, kind: &str) {
        self.retired_great_people.insert(id);
        if self.current_great_person(kind).is_none() {
            self.retire_class_policies(kind);
        }
    }

    /// Revelation can close for its owner before the last religion
    /// slot fills. Stonehenge and a normal recruitment use the same cap.
    pub(super) fn receive_great_prophet(&mut self, pid: usize) {
        self.players[pid].prophet_pending = true;
        self.retire_class_policies("prophet");
    }

    fn retire_class_policies(&mut self, kind: &str) {
        for pid in 0..self.players.len() {
            if self.great_person_class_earnable(pid, kind) {
                continue;
            }
            self.players[pid].policies.retain(|card| {
                self.rules
                    .policies
                    .get(card)
                    .and_then(|policy| policy.requires_great_person)
                    .is_none_or(|required| required != kind)
            });
        }
    }

    /// Standard-speed base price plus the stock ahead-of-era surcharge. Art
    /// people and Prophets use their listed price without that surcharge.
    fn great_person_market_cost(&self, person: &crate::rules::GreatPersonSpec) -> f64 {
        let standard = if matches!(
            person.kind.as_str(),
            "writer" | "artist" | "musician" | "prophet"
        ) {
            person.cost
        } else {
            let difference = person.era.saturating_sub(self.world_era);
            if difference == 0 {
                person.cost
            } else {
                (person.cost
                    * (1.0 + 0.3 * difference as f64)
                        .powi(difference.try_into().unwrap_or(i32::MAX)))
                .floor()
            }
        };
        self.game_speed.scale(standard)
    }

    /// Record the price of every currently exposed class offer. Existing
    /// entries are intentionally retained when the World Era advances.
    pub(super) fn refresh_great_person_offers(&mut self) {
        let offers: Vec<(String, String, f64)> = self
            .rules
            .great_people
            .values()
            .map(|person| person.kind.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter_map(|kind| {
                let (id, person) = self.current_great_person(&kind)?;
                Some((kind, id.to_string(), self.great_person_market_cost(person)))
            })
            .collect();
        for (_, id, cost) in offers {
            self.great_person_offer_costs.entry(id).or_insert(cost);
        }
    }

    /// Point cost of the named person currently offered in this global
    /// market. The legacy fallback keeps old/modded saves playable when a
    /// ruleset has no named entry for a point type.
    pub fn gp_cost(&self, pid: usize, kind: &str) -> f64 {
        if let Some(slot) = gp_kind_slot(kind) {
            let cached_cost = self.with_gp_market_cache_mut(|entry| entry.offer_cost[slot]);
            if let Some(opt_cost) = cached_cost {
                if let Some(cost) = opt_cost {
                    return cost;
                }
                let n = self.players[pid].gp_claimed.get(kind).copied().unwrap_or(0);
                return 60.0 * (1u64 << n.min(6) as u64) as f64;
            }
            let resolved = self.current_great_person(kind).map(|(id, person)| {
                if !self.great_person_offer_costs.is_empty() {
                    if let Some(&cost) = self.great_person_offer_costs.get(id) {
                        return cost;
                    }
                }
                self.great_person_market_cost(person)
            });
            let can_cache = with_gp_kind_index(&self.rules, |idx_opt| {
                idx_opt.is_some_and(|idx| idx.listed_total == self.rules.great_people.len())
            });
            if can_cache {
                self.with_gp_market_cache_mut(|entry| {
                    entry.offer_cost[slot] = Some(resolved);
                });
            }
            if let Some(cost) = resolved {
                return cost;
            }
            let n = self.players[pid].gp_claimed.get(kind).copied().unwrap_or(0);
            return 60.0 * (1u64 << n.min(6) as u64) as f64;
        }
        if let Some((id, person)) = self.current_great_person(kind) {
            if !self.great_person_offer_costs.is_empty() {
                if let Some(&cost) = self.great_person_offer_costs.get(id) {
                    return cost;
                }
            }
            return self.great_person_market_cost(person);
        }
        let n = self.players[pid].gp_claimed.get(kind).copied().unwrap_or(0);
        60.0 * (1u64 << n.min(6) as u64) as f64
    }

    /// Patronage on the current offer. The host may apply a discount the
    /// simulation cannot infer, or decline one currency independently.
    pub fn great_person_patronage_price(
        &self,
        pid: usize,
        kind: &str,
        currency: &str,
    ) -> Option<f64> {
        if !self.great_person_class_offered_now(pid, kind) {
            return None;
        }
        let cost = if let Some(slot) = gp_kind_slot(kind) {
            let cached_cost = self.with_gp_market_cache_mut(|entry| entry.offer_cost[slot]);
            if let Some(opt_cost) = cached_cost {
                opt_cost?
            } else {
                let (id, person) = self.current_great_person(kind)?;
                let c = if !self.great_person_offer_costs.is_empty() {
                    self.great_person_offer_costs
                        .get(id)
                        .copied()
                        .unwrap_or_else(|| self.great_person_market_cost(person))
                } else {
                    self.great_person_market_cost(person)
                };
                let can_cache = with_gp_kind_index(&self.rules, |idx_opt| {
                    idx_opt.is_some_and(|idx| idx.listed_total == self.rules.great_people.len())
                });
                if can_cache {
                    self.with_gp_market_cache_mut(|entry| {
                        entry.offer_cost[slot] = Some(Some(c));
                    });
                }
                c
            }
        } else {
            let (id, person) = self.current_great_person(kind)?;
            if !self.great_person_offer_costs.is_empty() {
                self.great_person_offer_costs
                    .get(id)
                    .copied()
                    .unwrap_or_else(|| self.great_person_market_cost(person))
            } else {
                self.great_person_market_cost(person)
            }
        };
        let points = self.players[pid].gpp.get(kind).copied().unwrap_or(0.0);
        let missing = (cost - points).max(0.0);
        if missing <= f64::EPSILON {
            return None;
        }
        if let Some(offer) = self.players[pid].live_great_person_patronage.get(kind) {
            let (allowed, price) = match currency {
                "gold" => (offer.can_patron_gold, offer.patron_gold),
                "faith" => (offer.can_patron_faith, offer.patron_faith),
                _ => return None,
            };
            if allowed == Some(false) {
                return None;
            }
            if let Some(price) = price {
                // Unavailable offers can carry INT_MAX as their price.
                return (price > 0.0 && price < f64::from(i32::MAX)).then_some(price);
            }
        }
        // Only whole points already earned reduce the bill. At 772.758
        // of 855, Sagan still cost 83 points' worth in both currencies
        // (civvis-t11-20261212T012206Z, t156).
        let missing = missing.ceil();
        match currency {
            "gold" => Some(200.0 + 15.0 * missing),
            "faith" => {
                let discount = self.empire_wonder_effect(
                    pid,
                    crate::name!("great_person_faith_patronage_discount_pct"),
                );
                Some((150.0 + 10.0 * missing) * (1.0 - discount / 100.0))
            }
            _ => None,
        }
    }

    fn has_foundable_corporation(&self, pid: usize) -> bool {
        if !self.game_mode("monopolies") {
            return false;
        }
        self.cities
            .values()
            .filter(|city| city.owner == pid)
            .flat_map(|city| city.owned_tiles.iter().copied())
            .any(|position| self.can_found_corporation(pid, position))
    }

    /// Whether this empire can still recruit a Great Person of `kind`.
    ///
    /// Civilization VI stops paying a class into the bank the moment nobody of
    /// that class is left to earn: a Great Prophet once the empire holds a
    /// religion (or one is pending, or every religion the map allows has been
    /// founded), and any other class once the last named individual anywhere
    /// has been claimed. On a mirrored seat the host's own timeline is the
    /// authority for the latter (`live_great_person_exhausted`); headless
    /// games ask CIVVIS's roster. What such a class earns is not lost — see
    /// [`Self::unused_great_person_faith`].
    pub fn great_person_class_earnable(&self, pid: usize, kind: &str) -> bool {
        if kind == "prophet" {
            let player = &self.players[pid];
            if player.religion.is_some() || player.prophet_pending {
                return false;
            }
            let claimed = self.religions_founded()
                + self
                    .players
                    .iter()
                    .filter(|player| player.prophet_pending)
                    .count();
            return claimed < self.max_religions();
        }
        if let Some(exhausted) = self.players[pid].live_great_person_exhausted.as_ref() {
            return !exhausted.contains(kind);
        }
        if let Some(slot) = gp_kind_slot(kind) {
            let cached = self.with_gp_market_cache_mut(|entry| {
                if let Some(earnable) = entry.has_unretired[slot] {
                    return Some(earnable);
                }
                let fast = with_gp_kind_index(&self.rules, |idx_opt| {
                    let idx = idx_opt?;
                    if idx.listed_total != self.rules.great_people.len() {
                        return None;
                    }
                    let people: &[Name] = &idx.by_slot[slot];
                    if people.is_empty() {
                        return Some(false);
                    }
                    // Every entry in `people` is distinct; if fewer people in total
                    // have been retired across all classes, at least one remains.
                    if self.retired_great_people.len() < people.len() {
                        return Some(true);
                    }
                    // Check late-era candidates first: until the class is fully
                    // exhausted, the last entry is almost always still available.
                    Some(
                        people
                            .iter()
                            .rev()
                            .any(|id| !self.retired_great_people.contains(id.as_str())),
                    )
                });
                if let Some(earnable) = fast {
                    entry.has_unretired[slot] = Some(earnable);
                }
                fast
            });
            if let Some(earnable) = cached {
                return earnable;
            }
        }
        self.current_great_person(kind).is_some()
    }

    /// Faith Civilization VI grants each turn for Great Person points nobody
    /// can spend: every point per turn of a class this empire can no longer
    /// earn (`great_person_class_earnable`) becomes one Faith, the engine's
    /// `GetFaithFromUnusedGreatPeoplePoints`. Measured on the live Settler
    /// seat across seven games: after the last Great Scientist was claimed the
    /// balance grew by the Campus points to the point (ratio 0.97–1.10, run
    /// civvis-20260816T123936Z t219–239: 23–60 a turn, more than every city
    /// together), and a Holy Site's Prophet points arrive as Faith from the
    /// turn the empire has a religion or the map runs out of them. Zero under
    /// Anarchy, when the empire collects no Faith at all.
    pub fn unused_great_person_faith(&self, pid: usize) -> f64 {
        if self.players[pid].is_minor || self.in_anarchy(pid) {
            return 0.0;
        }
        let (earn_slots, earn_present, earn_extra) = self.great_person_points_per_turn_slots(pid);
        let mut total = 0.0;
        for slot in 0..9 {
            if earn_present[slot] && !self.great_person_class_earnable(pid, GP_KIND_NAMES[slot]) {
                total += earn_slots[slot].max(0.0);
            }
        }
        for (kind, points) in earn_extra {
            if !self.great_person_class_earnable(pid, &kind) {
                total += points.max(0.0);
            }
        }
        total
    }

    /// Great Person points this empire earns per turn, by class, after every
    /// multiplier (Governor, government, World Congress Patronage) — the
    /// figure Civilization VI's `GetPointsPerTurn` reports. Pure: what
    /// `process_great_people` banks each turn, readable without a turn.
    pub fn great_person_points_per_turn(&self, pid: usize) -> BTreeMap<String, f64> {
        let mut earn: BTreeMap<String, f64> = BTreeMap::new();
        if self.players[pid].is_minor {
            return earn;
        }
        let (earn_slots, earn_present, earn_extra) = self.great_person_points_per_turn_slots(pid);
        for slot in 0..9 {
            if earn_present[slot] {
                earn.insert(GP_KIND_NAMES[slot].to_string(), earn_slots[slot]);
            }
        }
        for (kind, amount) in earn_extra {
            earn.insert(kind, amount);
        }
        earn
    }

    fn great_person_points_per_turn_slots(
        &self,
        pid: usize,
    ) -> ([f64; 9], [bool; 9], Vec<(String, f64)>) {
        let mut earn_slots = [0.0_f64; 9];
        let mut earn_present = [false; 9];
        let mut earn_extra: Vec<(String, f64)> = Vec::new();
        let player = &self.players[pid];
        if player.is_minor {
            return (earn_slots, earn_present, earn_extra);
        }

        let monopolies = !self.game_modes.is_empty() && self.game_mode("monopolies");
        let industry_name = crate::name!("industry");
        let oracle_name = crate::name!("oracle");
        let lavra_name = crate::name!("lavra");
        let shrine_name = crate::name!("shrine");
        let temple_name = crate::name!("temple");
        let holy_site_name = crate::name!("holy_site");
        let great_people_pct_name = crate::name!("great_people_pct");
        let scottish_sci = self.civ_effect(pid, crate::name!("happy_campus_scientist_gpp"));
        let scottish_eng = self.civ_effect(pid, crate::name!("happy_industrial_engineer_gpp"));
        let has_scottish = scottish_sci != 0.0 || scottish_eng != 0.0;
        let has_stockholm_or_bologna = self.player_can_have_cs_bonus(pid)
            && self.city_yield_cs_bonus_mask(
                pid,
                super::city::CS_BONUS_STOCKHOLM | super::city::CS_BONUS_BOLOGNA,
            ) != 0;
        let has_cultural_alliance = !self.routes.is_empty()
            && !player.alliances.is_empty()
            && player.alliances.values().any(|alliance| {
                alliance.ends > self.turn && alliance.kind == "cultural" && alliance.level >= 2
            });
        let trace_policy_reads = self.query_memo.policy_reads_on.get();
        let has_policies = !player.policies.is_empty()
            || !player.attached_modifiers.is_empty()
            || trace_policy_reads;
        let fast_policies_ok =
            has_policies && player.attached_modifiers.is_empty() && !trace_policy_reads;
        let has_governors = !player.governor_roster.is_empty();
        let oracle_district_gpp = if self.cities.player_has_any_wonder(pid) {
            self.rules
                .wonders
                .get_interned(oracle_name)
                .and_then(|w| w.effects.get("city_district_gpp").copied())
                .unwrap_or(0.0)
        } else {
            0.0
        };
        let mut bldg_policy_cache: [Option<f64>; GP_BLDG_POLICY_COUNT] =
            [None; GP_BLDG_POLICY_COUNT];
        let mut fast_policy_slot_totals: Option<[f64; 9]> = None;

        with_gp_kind_index(&self.rules, |gp_idx| {
            if let Some(idx) = gp_idx {
                if fast_policies_ok {
                    let mut slot_totals = [0.0f64; 9];
                    let mut bldg_totals = [0.0f64; GP_BLDG_POLICY_COUNT];
                    if player.anarchy_turns == 0 {
                        for &card in &player.policies {
                            let cid = card.id() as usize;
                            if let Some(Some(row)) = idx.policy_gpp_slots.get(cid) {
                                for s in 0..9 {
                                    slot_totals[s] += row[s];
                                }
                            }
                            if let Some(&(start, len)) = idx.policy_bldg_range.get(cid) {
                                if len > 0 {
                                    for &(pidx, val) in &idx.policy_bldg_entries
                                        [start as usize..(start + len) as usize]
                                    {
                                        bldg_totals[pidx as usize] += val;
                                    }
                                }
                            }
                        }
                    }
                    fast_policy_slot_totals = Some(slot_totals);
                    for i in 0..GP_BLDG_POLICY_COUNT {
                        bldg_policy_cache[i] = Some(bldg_totals[i]);
                    }
                }
            }
            self.cities.with_ids_for_owner(pid, |cids| {
                for &cid in cids {
                    let c = &self.cities[&cid];
                    if c.districts.is_empty()
                        && c.buildings.is_empty()
                        && c.wonders.is_empty()
                        && !monopolies
                    {
                        continue;
                    }
                    let mut city_slots = [0.0_f64; 9];
                    let mut city_present = [false; 9];
                    let mut city_extra: Vec<(String, f64)> = Vec::new();
                    let mut add_city = |slot: Option<usize>, kind: &str, amount: f64| {
                        if let Some(slot) = slot.or_else(|| gp_kind_slot(kind)) {
                            city_present[slot] = true;
                            city_slots[slot] += amount;
                        } else if let Some((_, v)) = city_extra.iter_mut().find(|(k, _)| k == kind)
                        {
                            *v += amount;
                        } else {
                            city_extra.push((kind.to_string(), amount));
                        }
                    };
                    if monopolies {
                        let industry_gpp = self.rules.improvements[industry_name]
                            .effects
                            .get("great_merchant_points")
                            .copied()
                            .unwrap_or(0.0);
                        for position in &c.owned_tiles {
                            let tile = &self.map.tiles[position];
                            if !tile.pillaged && tile.improvement == Some(industry_name) {
                                add_city(Some(4), "", industry_gpp);
                            }
                        }
                    }
                    let scottish_happiness = if has_scottish && !c.districts.is_empty() {
                        self.scottish_enlightenment_happiness_scale(c)
                    } else {
                        0.0
                    };
                    let mut cultural_alliance_route: Option<bool> = None;
                    let has_oracle = !c.wonders.is_empty() && c.wonders.contains_key(&oracle_name);
                    for (d, position) in &c.districts {
                        if !self.district_is_active(c, d, *position) {
                            continue;
                        }
                        if let Some(idx) = gp_idx {
                            let (start, len) = idx
                                .district_gpp_range
                                .get(d.id() as usize)
                                .copied()
                                .unwrap_or((0, 0));
                            if len > 0 {
                                for &(slot, kind, points) in
                                    &idx.gpp_entries[start as usize..(start + len) as usize]
                                {
                                    let slot_opt = (slot < 9).then_some(slot as usize);
                                    add_city(slot_opt, kind.as_str(), points);
                                    let cultural_route = if !has_cultural_alliance {
                                        false
                                    } else {
                                        *cultural_alliance_route.get_or_insert_with(|| {
                                            self.routes.iter().any(|route| {
                                                route.origin == c.id
                                                    && self.cities.get(&route.dest).is_some_and(
                                                        |destination| {
                                                            self.alliance_with(
                                                                pid,
                                                                destination.owner,
                                                            )
                                                            .is_some_and(|alliance| {
                                                                alliance.kind == "cultural"
                                                                    && alliance.level >= 2
                                                            })
                                                        },
                                                    )
                                            })
                                        })
                                    };
                                    if cultural_route {
                                        add_city(slot_opt, kind.as_str(), 1.0);
                                    }
                                    if has_oracle {
                                        add_city(slot_opt, kind.as_str(), oracle_district_gpp);
                                    }
                                }
                            }
                        } else {
                            let d_gpp = &self.rules.districts[d].great_person_points;
                            if !d_gpp.is_empty() {
                                for (kind, points) in d_gpp {
                                    add_city(None, kind.as_str(), *points);
                                    let cultural_route = if !has_cultural_alliance {
                                        false
                                    } else {
                                        *cultural_alliance_route.get_or_insert_with(|| {
                                            self.routes.iter().any(|route| {
                                                route.origin == c.id
                                                    && self.cities.get(&route.dest).is_some_and(
                                                        |destination| {
                                                            self.alliance_with(
                                                                pid,
                                                                destination.owner,
                                                            )
                                                            .is_some_and(|alliance| {
                                                                alliance.kind == "cultural"
                                                                    && alliance.level >= 2
                                                            })
                                                        },
                                                    )
                                            })
                                        })
                                    };
                                    if cultural_route {
                                        add_city(None, kind.as_str(), 1.0);
                                    }
                                    if has_oracle {
                                        add_city(None, kind.as_str(), oracle_district_gpp);
                                    }
                                }
                            }
                        }
                        if scottish_happiness != 0.0 {
                            match d.as_str() {
                                "campus" => {
                                    add_city(Some(7), "", scottish_happiness * scottish_sci)
                                }
                                "industrial_zone" => {
                                    add_city(Some(2), "", scottish_happiness * scottish_eng)
                                }
                                _ => {}
                            }
                        }
                        if has_stockholm_or_bologna && !c.buildings.is_empty() {
                            let has_pillaged = !c.pillaged_buildings.is_empty();
                            let has_active_building = if let Some(idx) = gp_idx {
                                let dfam = idx
                                    .district_family
                                    .get(d.id() as usize)
                                    .copied()
                                    .flatten()
                                    .unwrap_or_else(|| self.district_family(*d));
                                c.buildings.iter().any(|building| {
                                    !(has_pillaged && c.pillaged_buildings.contains(building))
                                        && idx
                                            .building_district_family
                                            .get(building.id() as usize)
                                            .copied()
                                            .flatten()
                                            == Some(dfam)
                                })
                            } else {
                                c.buildings.iter().any(|building| {
                                    !(has_pillaged && c.pillaged_buildings.contains(building))
                                        && self.rules.buildings.get(building).is_some_and(|spec| {
                                            spec.district.is_some_and(|family| {
                                                self.district_is_family(d, family)
                                            })
                                        })
                                })
                            };
                            if has_active_building {
                                if let Some(idx) = gp_idx {
                                    let mut mask = idx
                                        .district_stockholm_mask
                                        .get(d.id() as usize)
                                        .copied()
                                        .unwrap_or(0);
                                    while mask != 0 {
                                        let slot = mask.trailing_zeros() as usize;
                                        mask &= mask - 1;
                                        add_city(Some(slot), "", 1.0);
                                    }
                                } else {
                                    let dfam = self.district_family(*d);
                                    let kinds: &[usize] = match dfam.as_str() {
                                        "encampment" => &[3],
                                        "harbor" => &[0],
                                        "campus" => &[7],
                                        "holy_site" => &[6],
                                        "theater_square" => &[8, 1, 5],
                                        "industrial_zone" => &[2],
                                        "commercial_hub" => &[4],
                                        _ => &[],
                                    };
                                    for &slot in kinds {
                                        add_city(Some(slot), "", 1.0);
                                    }
                                }
                            }
                        }
                        if *d == lavra_name {
                            if self.city_has_active_building_family(c, shrine_name) {
                                add_city(Some(8), "", 1.0);
                            }
                            if self.city_has_active_building_family(c, temple_name) {
                                add_city(Some(1), "", 1.0);
                            }
                            let has_worship_building = c.buildings.iter().any(|building| {
                                !c.pillaged_buildings.contains(building)
                                    && self.building_district_is_active(c, building)
                                    && self.rules.buildings.get(building).is_some_and(|spec| {
                                        spec.district == Some(holy_site_name)
                                            && spec
                                                .requires
                                                .iter()
                                                .any(|required| required == "temple")
                                    })
                            });
                            if has_worship_building {
                                add_city(Some(5), "", 1.0);
                            }
                        }
                    }
                    if !c.buildings.is_empty() {
                        let has_pillaged = !c.pillaged_buildings.is_empty();
                        if let Some(idx) = gp_idx {
                            for b in &c.buildings {
                                let bid = b.id() as usize;
                                let (start, len) =
                                    idx.building_gpp_range.get(bid).copied().unwrap_or((0, 0));
                                let pinfo = if has_policies {
                                    idx.building_policy_slot.get(bid).copied().flatten()
                                } else {
                                    None
                                };
                                if len == 0 && pinfo.is_none() {
                                    continue;
                                }
                                if (has_pillaged && c.pillaged_buildings.contains(b))
                                    || !self.building_district_is_active(c, b)
                                {
                                    continue;
                                }
                                if len > 0 {
                                    for &(slot, kind, points) in
                                        &idx.gpp_entries[start as usize..(start + len) as usize]
                                    {
                                        add_city(
                                            (slot < 9).then_some(slot as usize),
                                            kind.as_str(),
                                            points,
                                        );
                                    }
                                }
                                if let Some((pidx, slot)) = pinfo {
                                    let amount = *bldg_policy_cache[pidx as usize]
                                        .get_or_insert_with(|| {
                                            self.policy_effect(
                                                pid,
                                                gp_building_policy_effect_name(pidx as usize),
                                            )
                                        });
                                    if amount != 0.0 {
                                        add_city(Some(slot as usize), "", amount);
                                    }
                                }
                            }
                        } else {
                            for b in &c.buildings {
                                let b_gpp = &self.rules.buildings[b].great_person_points;
                                let pinfo = if has_policies {
                                    gp_building_policy_info(b.as_str())
                                } else {
                                    None
                                };
                                if b_gpp.is_empty() && pinfo.is_none() {
                                    continue;
                                }
                                if (has_pillaged && c.pillaged_buildings.contains(b))
                                    || !self.building_district_is_active(c, b)
                                {
                                    continue;
                                }
                                for (kind, points) in b_gpp {
                                    add_city(None, kind.as_str(), *points);
                                }
                                if let Some((pidx, slot)) = pinfo {
                                    let amount = *bldg_policy_cache[pidx as usize]
                                        .get_or_insert_with(|| {
                                            self.policy_effect(
                                                pid,
                                                gp_building_policy_effect_name(pidx as usize),
                                            )
                                        });
                                    if amount != 0.0 {
                                        add_city(Some(slot as usize), "", amount);
                                    }
                                }
                            }
                        }
                    }
                    if !c.wonders.is_empty() {
                        if let Some(idx) = gp_idx {
                            for wonder in c.wonders.keys() {
                                let (start, len) = idx
                                    .wonder_gpp_range
                                    .get(wonder.id() as usize)
                                    .copied()
                                    .unwrap_or((0, 0));
                                if len > 0 {
                                    for &(slot, kind, points) in
                                        &idx.gpp_entries[start as usize..(start + len) as usize]
                                    {
                                        add_city(
                                            (slot < 9).then_some(slot as usize),
                                            kind.as_str(),
                                            points,
                                        );
                                    }
                                }
                            }
                        } else {
                            for wonder in c.wonders.keys() {
                                for (kind, points) in
                                    &self.rules.wonders[wonder].great_person_points
                                {
                                    add_city(None, kind.as_str(), *points);
                                }
                            }
                        }
                    }
                    let any_city_gpp =
                        city_present.iter().any(|&present| present) || !city_extra.is_empty();
                    if !any_city_gpp {
                        continue;
                    }
                    let city_multiplier = if has_governors {
                        1.0 + self.governor_effect(pid, c.id, great_people_pct_name) / 100.0
                    } else {
                        1.0
                    };
                    for slot in 0..9 {
                        if city_present[slot] {
                            earn_present[slot] = true;
                            earn_slots[slot] += city_slots[slot] * city_multiplier;
                        }
                    }
                    for (kind, amount) in city_extra {
                        let scaled = amount * city_multiplier;
                        if let Some((_, v)) = earn_extra.iter_mut().find(|(k, _)| *k == kind) {
                            *v += scaled;
                        } else {
                            earn_extra.push((kind, scaled));
                        }
                    }
                }
            });
        });
        let mut add_total_slot = |slot: usize, amount: f64| {
            earn_present[slot] = true;
            earn_slots[slot] += amount;
        };
        if has_policies {
            if let Some(totals) = fast_policy_slot_totals {
                for (slot, &amount) in totals.iter().enumerate() {
                    if amount != 0.0 {
                        add_total_slot(slot, amount);
                    }
                }
            } else {
                for (slot, effect) in [
                    (3usize, crate::name!("gpp_general")),
                    (0, crate::name!("gpp_admiral")),
                    (7, crate::name!("gpp_scientist")),
                    (6, crate::name!("gpp_prophet")),
                    (8, crate::name!("gpp_writer")),
                    (1, crate::name!("gpp_artist")),
                    (2, crate::name!("gpp_engineer")),
                    (4, crate::name!("gpp_merchant")),
                    (5, crate::name!("gpp_musician")),
                ] {
                    let amount = self.policy_effect(pid, effect);
                    if amount != 0.0 {
                        add_total_slot(slot, amount);
                    }
                }
            }
        }
        // Exodus of the Evangelists' Golden Age half:
        // COMMEMORATION_RELIGIOUS_GA_GREAT_PROPHET_POINTS, +4 Great Prophet
        // points per turn at the player level. Live Rome (run
        // civvis-20260816T223457Z, t66) earned 8.04 Prophet points a turn
        // from a Holy Site, Shrine and Temple under Classical Republic —
        // (3 + 4) × 1.15 — where the model made 3.45; and with the Prophet
        // class exhausted the four became "+8 from excess Great Person
        // points" of Faith the model was short by.
        if !player.dedications.is_empty()
            && self.dedication_active(pid, "exodus_of_the_evangelists")
        {
            add_total_slot(6, 4.0);
        }
        let divine_spark = if player.pantheon.is_some() {
            self.pantheon_effect(pid, crate::name!("district_gpp"))
        } else {
            0.0
        };
        if divine_spark > 0.0 {
            let campus_name = crate::name!("campus");
            let library_name = crate::name!("library");
            let theater_name = crate::name!("theater_square");
            let amphitheater_name = crate::name!("amphitheater");
            self.cities.with_ids_for_owner(pid, |cids| {
                for &cid in cids {
                    let c = &self.cities[&cid];
                    if c.districts.is_empty() {
                        continue;
                    }
                    let mut mult_cached: Option<f64> = None;
                    for (district, building, slot) in [
                        (campus_name, Some(library_name), 7usize),
                        (holy_site_name, None, 6),
                        (theater_name, Some(amphitheater_name), 8),
                    ] {
                        if self.city_has_active_district_family(c, district)
                            && building.is_none_or(|building| {
                                self.city_has_active_building_family(c, building)
                            })
                        {
                            let city_multiplier = *mult_cached.get_or_insert_with(|| {
                                if has_governors {
                                    1.0 + self.governor_effect(pid, c.id, great_people_pct_name)
                                        / 100.0
                                } else {
                                    1.0
                                }
                            });
                            add_total_slot(slot, divine_spark * city_multiplier);
                        }
                    }
                }
            });
        }
        let policy_pct = if has_policies {
            self.policy_effect(pid, great_people_pct_name)
        } else {
            0.0
        };
        let mult = 1.0 + (self.gov_effects(pid).great_people_pct + policy_pct) / 100.0;
        let has_congress = !self.active_congress_effects.is_empty();
        for slot in 0..9 {
            if earn_present[slot] {
                let kind = GP_KIND_NAMES[slot];
                let congress_mult = if !has_congress {
                    1.0
                } else if self.congress_effect_active("patronage", "A", kind) {
                    2.0
                } else if self.congress_effect_active("patronage", "B", kind) {
                    0.0
                } else {
                    1.0
                };
                earn_slots[slot] *= mult * congress_mult;
            }
        }
        for (t, amt) in earn_extra.iter_mut() {
            let congress_mult = if !has_congress {
                1.0
            } else if self.congress_effect_active("patronage", "A", t) {
                2.0
            } else if self.congress_effect_active("patronage", "B", t) {
                0.0
            } else {
                1.0
            };
            *amt *= mult * congress_mult;
        }
        (earn_slots, earn_present, earn_extra)
    }

    /// Accrue great person points and auto-claim on reaching the threshold
    /// (simplified: generic named-less great people with instant effects).
    ///
    /// Points of a class the empire can no longer earn still land in the
    /// bank — Firaxis's `GetPointsTotal` keeps counting them (773 Scientist
    /// points banked against a 660 cost, twenty turns after the last
    /// Scientist was claimed) — and are paid out again as Faith, one for one,
    /// which is where a late-game empire's Faith actually comes from
    /// (`unused_great_person_faith`).
    pub(super) fn process_great_people(&mut self, pid: usize) {
        if self.players[pid].is_minor {
            return;
        }
        let earn = self.great_person_points_per_turn(pid);
        let anarchy = self.in_anarchy(pid);
        // The World's Fair scores the points as they are generated, not the
        // people they eventually buy. Points that pay out as Faith because the
        // class has run dry were still generated, and Firaxis' `FromGreatPerson`
        // rows do not ask where they went.
        let generated: f64 = earn.values().map(|amount| amount.max(0.0)).sum();
        for (t, amt) in earn {
            if !anarchy && !self.great_person_class_earnable(pid, &t) {
                self.players[pid].faith += amt.max(0.0);
            }
            *self.players[pid].gpp.entry(t).or_insert(0.0) += amt;
        }
        self.score_great_person_point_competition(pid, generated);
        let due: Vec<String> = self.players[pid]
            .gpp
            .iter()
            .filter(|(t, _)| self.great_person_class_offered_now(pid, t))
            .filter(|(t, _)| self.great_person_class_earnable(pid, t))
            .filter(|(t, pts)| **pts >= self.gp_cost(pid, t))
            .map(|(t, _)| t.clone())
            .collect();
        for t in due {
            // A ready Great Merchant may be retired either for their named
            // effect or to found a Corporation. Preserve that player choice
            // instead of auto-activating the Merchant at turn start.
            if t == "merchant" && self.has_foundable_corporation(pid) {
                continue;
            }
            if self.current_great_person(&t).is_some_and(|(_, person)| {
                person.effects.contains_key("wonder_production") && !self.has_queued_wonder(pid)
            }) {
                continue;
            }
            let _ = self.claim_great_person(pid, &t, None);
        }
    }

    fn has_queued_wonder(&self, pid: usize) -> bool {
        self.cities.values().any(|city| {
            city.owner == pid && matches!(city.queue.first(), Some(Item::Wonder { .. }))
        })
    }

    fn has_great_person_district(&self, pid: usize, family: impl AsName) -> bool {
        self.cities
            .values()
            .any(|city| city.owner == pid && self.city_has_active_district_family(city, family))
    }

    /// A live bridge may know that Firaxis's named offer has a prerequisite
    /// CIVVIS's current generic person does not. For example, a Campus empire
    /// can model a Scientist as usable while the host is actually offering
    /// Hildegard of Bingen, who cannot activate without a Holy Site.
    ///
    /// This is deliberately player-local and defaults empty: ordinary games,
    /// saved games, and the frozen tournament anchor retain their historical
    /// offer model unless an authoritative host export supplies a blocker.
    pub fn live_great_person_offer_blocker(&self, pid: usize, kind: &str) -> Option<&str> {
        self.players[pid]
            .live_great_person_offer_blockers
            .get(kind)
            .map(String::as_str)
    }

    /// The normalized named individual presently offered by the host for a
    /// Great Person class. Unlike [`Self::current_great_person`], this is
    /// host authority rather than CIVVIS's native roster, so an AI can value
    /// the actual effect before deciding whether a project race is worthwhile.
    pub fn live_great_person_offer_individual(&self, pid: usize, kind: &str) -> Option<&str> {
        self.players[pid]
            .live_great_person_offer_individuals
            .get(kind)
            .map(String::as_str)
    }

    /// Whether this class is presently recruitable on the host's Great People
    /// screen. The live set is intentionally narrower than
    /// [`Self::great_person_class_earnable`]: a class can have someone later
    /// in Firaxis's timeline without being today's offer. Native and older
    /// mirrored boards retain the historical roster because they leave the
    /// set as `None`.
    pub fn great_person_class_offered_now(&self, pid: usize, kind: &str) -> bool {
        self.players[pid]
            .live_great_person_offers
            .as_ref()
            .is_none_or(|offers| offers.contains(kind))
    }

    /// Why this Great Person cannot be claimed right now, if they cannot.
    /// The reasons are written for a person to read: the observation hands
    /// them to the client so a card with enough points but no Recruit button
    /// can say what is missing instead of looking broken.
    pub(crate) fn great_person_blocker(&self, pid: usize, kind: &str) -> Option<String> {
        let (_, spec) = self.current_great_person(kind)?;
        self.validate_great_person_activation(pid, kind, spec).err()
    }

    pub(super) fn validate_great_person_activation(
        &self,
        pid: usize,
        kind: &str,
        spec: &crate::rules::GreatPersonSpec,
    ) -> Result<(), String> {
        if let Some(blocker) = self.live_great_person_offer_blocker(pid, kind) {
            return Err(blocker.to_string());
        }
        // The live named offer is authoritative. Its exported blocker above
        // carries the host's actual district requirement; applying CIVVIS's
        // locally-current *different* person afterward can invent a false
        // Wonder, Campus, or Industrial Zone gate. Native/older boards keep
        // the complete local activation model.
        let live_named_offer = self.live_great_person_offer_individual(pid, kind).is_some();
        let mut has_wonder_prod = false;
        let mut has_campus_tourism = false;
        let mut has_iz_tourism = false;
        let mut has_trade_city_req = false;
        let mut has_land_promo = false;
        let mut land_formation: Option<f64> = None;
        let mut naval_formation: Option<f64> = None;
        let mut gw_writing = 0usize;
        let mut gw_art = 0usize;
        let mut gw_music = 0usize;
        if !live_named_offer && !spec.effects.is_empty() {
            for (k, &v) in &spec.effects {
                let s = k.as_str();
                match (s.len(), s.as_bytes()[0]) {
                    (17, b'w') if s == "wonder_production" => has_wonder_prod = true,
                    (14, b'c') if s == "campus_tourism" => has_campus_tourism = true,
                    (23, b'i') if s == "industrial_zone_tourism" => has_iz_tourism = true,
                    (11, b'f') if s == "free_trader" => has_trade_city_req = true,
                    (15, b'f') if s == "free_quadrireme" || s == "free_lighthouse" => {
                        has_trade_city_req = true;
                    }
                    (13, b'f') if s == "free_shipyard" => has_trade_city_req = true,
                    (30, b'd') if s == "destination_foreign_trade_gold" => {
                        has_trade_city_req = true;
                    }
                    (25, b'l') if s == "land_unit_promotion_level" => has_land_promo = true,
                    (19, b'l') if s == "land_unit_formation" => land_formation = Some(v),
                    (20, b'n') if s == "naval_unit_formation" => naval_formation = Some(v),
                    (18, b'g') if s == "great_work_writing" => gw_writing = v.round() as usize,
                    (14, b'g') if s == "great_work_art" => gw_art = v.round() as usize,
                    (16, b'g') if s == "great_work_music" => gw_music = v.round() as usize,
                    _ => {}
                }
            }
        }
        if !live_named_offer
            && kind == "scientist"
            && !self.has_great_person_district(pid, crate::name!("campus"))
        {
            return Err("this Great Scientist requires an active Campus".into());
        }
        if !live_named_offer
            && kind == "engineer"
            && !has_wonder_prod
            && !self.has_great_person_district(pid, crate::name!("industrial_zone"))
        {
            return Err("this Great Engineer requires an active Industrial Zone".into());
        }
        if !live_named_offer && kind == "merchant" {
            if has_campus_tourism && !self.has_great_person_district(pid, crate::name!("campus")) {
                return Err("this Great Merchant requires an active Campus".into());
            }
            if has_iz_tourism
                && !self.has_great_person_district(pid, crate::name!("industrial_zone"))
            {
                return Err("this Great Merchant requires an active Industrial Zone".into());
            }
        }
        if kind == "prophet" {
            let claimed = self.religions_founded()
                + self
                    .players
                    .iter()
                    .filter(|player| player.prophet_pending)
                    .count();
            if self.players[pid].religion.is_some() || self.players[pid].prophet_pending {
                return Err("this civilization has already attracted a Great Prophet".into());
            }
            if claimed >= self.max_religions() {
                return Err("all available religions already have Great Prophets".into());
            }
            let has_site = self.has_great_person_district(pid, crate::name!("holy_site"))
                || self.cities.with_ids_for_owner(pid, |cids| {
                    let stonehenge = crate::name!("stonehenge");
                    cids.iter()
                        .any(|cid| self.cities[cid].wonders.contains_key(&stonehenge))
                });
            if !has_site {
                return Err("this Great Prophet requires an active Holy Site or Stonehenge".into());
            }
        }
        if !live_named_offer && has_wonder_prod && !self.has_queued_wonder(pid) {
            return Err("this Great Engineer requires a Wonder under construction".into());
        }
        if !live_named_offer
            && has_trade_city_req
            && self.great_person_trade_city(pid, kind).is_none()
        {
            return Err(format!(
                "this Great {} requires an active {}",
                if kind == "admiral" {
                    "Admiral"
                } else {
                    "Merchant"
                },
                if kind == "admiral" {
                    "Harbor"
                } else {
                    "Commercial Hub"
                }
            ));
        }
        if !live_named_offer && has_land_promo && self.great_person_promotion_unit(pid).is_none() {
            return Err("this Great General requires a promotable military land unit".into());
        }
        if !live_named_offer {
            if let Some(formation) = land_formation {
                if self
                    .great_person_formation_unit(pid, formation as u8, "land")
                    .is_none()
                {
                    return Err("this Great General requires a military land unit".into());
                }
            }
            if let Some(formation) = naval_formation {
                if self
                    .great_person_formation_unit(pid, formation as u8, "sea")
                    .is_none()
                {
                    return Err("this Great Admiral requires a military sea unit".into());
                }
            }
        }
        if !live_named_offer {
            for (count, work) in [
                (gw_writing, "writing"),
                (gw_art, "art"),
                (gw_music, "music"),
            ] {
                if count > 0 && !self.can_house_great_works(pid, work, count) {
                    return Err(format!(
                        "this Great Person requires {count} open {work} Great Work slots"
                    ));
                }
            }
        }
        Ok(())
    }

    pub(crate) fn can_activate_current_great_person(&self, pid: usize, kind: &str) -> bool {
        self.current_great_person(kind).is_some_and(|(_, spec)| {
            self.validate_great_person_activation(pid, kind, spec)
                .is_ok()
        })
    }

    pub(super) fn claim_great_person(
        &mut self,
        pid: usize,
        kind: &str,
        patronage: Option<&str>,
    ) -> Result<(), String> {
        if !self.great_person_class_offered_now(pid, kind) {
            return Err("Great Person class is not currently offered by the live game".into());
        }
        let (id, spec) = self
            .current_great_person(kind)
            .map(|(id, spec)| (id.to_string(), spec.clone()))
            .ok_or_else(|| "no Great Person of that type is currently available".to_string())?;
        self.validate_great_person_activation(pid, kind, &spec)?;
        let points = self.players[pid].gpp.get(kind).copied().unwrap_or(0.0);
        let cost = self.gp_cost(pid, kind);
        let missing = (cost - points).max(0.0);
        match patronage {
            None if missing > 0.0 => return Err("not enough Great Person points".into()),
            Some("gold") => {
                let price = self
                    .great_person_patronage_price(pid, kind, "gold")
                    .ok_or_else(|| "cannot patronize with Gold".to_string())?;
                if missing <= 0.0 || self.players[pid].gold < price {
                    return Err("cannot patronize with Gold".into());
                }
                self.players[pid].gold -= price;
            }
            Some("faith") => {
                let price = self
                    .great_person_patronage_price(pid, kind, "faith")
                    .ok_or_else(|| "cannot patronize with Faith".to_string())?;
                if missing <= 0.0 || self.players[pid].faith < price {
                    return Err("cannot patronize with Faith".into());
                }
                self.players[pid].faith -= price;
            }
            Some(_) => return Err("patronage currency must be gold or faith".into()),
            None => {}
        }
        self.players[pid].gpp.insert(kind.to_string(), 0.0);
        if let Some(offers) = self.players[pid].live_great_person_offers.as_mut() {
            // Native recruitment creates a physical unit. Its separate
            // activation (and any recruitment bonuses) must come from the
            // next host observation, not the effects of our fallback roster.
            // Consume only this observed offer so the same plan cannot buy
            // another local individual before the native timeline refreshes.
            offers.remove(kind);
            *self.players[pid]
                .gp_claimed
                .entry(kind.to_string())
                .or_insert(0) += 1;
            let individual = self
                .live_great_person_offer_individual(pid, kind)
                .unwrap_or(kind)
                .to_string();
            self.note(
                pid,
                "People",
                format!("recruited native {individual}"),
                None,
            );
            return Ok(());
        }
        self.retire_great_person(id.clone(), kind);
        self.note(pid, "People", format!("recruited {}", spec.name), None);
        self.players[pid].great_people.push(id);
        *self.players[pid]
            .gp_claimed
            .entry(kind.to_string())
            .or_insert(0) += 1;
        self.add_historic_moment(
            pid,
            if patronage == Some("faith") && missing > cost / 2.0 {
                "MOMENT_GREAT_PERSON_CREATED_PATRONAGE_FAITH_OVER_HALF"
            } else if patronage == Some("gold") && missing > cost / 2.0 {
                "MOMENT_GREAT_PERSON_CREATED_PATRONAGE_GOLD_OVER_HALF"
            } else if spec.era < self.world_era {
                "MOMENT_GREAT_PERSON_CREATED_PAST_ERA"
            } else {
                "MOMENT_GREAT_PERSON_CREATED_GAME_ERA"
            },
        );
        self.dedication_trigger(pid, "great_person", 1);
        bump(&mut self.players[pid], "great_people");
        let activations = spec.charges
            + if kind == "engineer" {
                self.empire_wonder_effect(pid, crate::name!("great_engineer_charges")) as usize
            } else {
                0
            };
        for _ in 0..activations {
            self.named_great_person_effect(pid, &spec);
            self.vatican_great_person_pressure(pid);
        }
        self.apply_great_person_district_effects(pid);
        self.refresh_great_person_offers();
        Ok(())
    }

    /// Great People are recruited and expended immediately in this rules
    /// model. When more than one city could host the activation, use the
    /// largest eligible city (stable city ID breaks ties).
    pub(super) fn apply_great_person_district_effects(&mut self, pid: usize) {
        let target = self
            .cities
            .values()
            .filter(|city| city.owner == pid)
            .filter(|city| self.city_district_effect(city, "border_growth_on_great_person") > 0.0)
            .max_by_key(|city| (city.pop, Reverse(city.id)))
            .map(|city| city.id);
        if let Some(city) = target {
            self.expand_borders(city);
        }
    }

    fn vatican_great_person_pressure(&mut self, pid: usize) {
        if !self.grants_city_state_unique_bonus(pid, "Vatican City") {
            return;
        }
        let Some(source) = self
            .cities
            .values()
            .filter(|city| city.owner == pid)
            .max_by_key(|city| (city.pop, Reverse(city.id)))
            .map(|city| city.id)
        else {
            return;
        };
        let religion = self.players[pid].religion.clone().or_else(|| {
            self.city_religion(&self.cities[&source])
                .map(str::to_string)
        });
        let Some(religion) = religion else {
            return;
        };
        let source_pos = self.cities[&source].pos;
        let targets: Vec<u32> = self
            .cities
            .values()
            .filter(|city| self.wdist(source_pos, city.pos) <= 10)
            .filter(|city| !self.city_ignores_foreign_religion(city, &religion))
            .map(|city| city.id)
            .collect();
        for cid in targets {
            *self
                .cities
                .get_mut(&cid)
                .unwrap()
                .pressure
                .entry(religion.clone())
                .or_insert(0.0) += 400.0;
        }
        self.check_religious_victory();
    }

    pub(super) fn named_great_person_effect(
        &mut self,
        pid: usize,
        spec: &crate::rules::GreatPersonSpec,
    ) {
        if let Some(amount) = spec.effects.get("gold") {
            self.players[pid].gold += *amount;
        }
        if let Some(amount) = spec.effects.get("envoys") {
            self.players[pid].envoys_free += *amount as i64;
        }
        if let Some(amount) = spec.effects.get("trade_capacity") {
            *self.players[pid]
                .counters
                .entry("great_person_trade_capacity".to_string())
                .or_insert(0) += *amount as i64;
        }
        if spec.effects.get("annex_tile").copied().unwrap_or(0.0) > 0.0 {
            if let Some(city) = self
                .player_city_ids(pid)
                .into_iter()
                .max_by_key(|city| (self.cities[city].pop, Reverse(*city)))
            {
                self.expand_borders(city);
            }
        }
        if let Some(city) = self.great_person_trade_city(pid, &spec.kind) {
            if spec.effects.get("free_trader").copied().unwrap_or(0.0) > 0.0 {
                self.place_new_unit("trader", pid, self.cities[&city].pos);
            }
            if spec.effects.get("free_quadrireme").copied().unwrap_or(0.0) > 0.0 {
                self.place_new_unit("quadrireme", pid, self.cities[&city].pos);
            }
            if let Some(amount) = spec.effects.get("destination_foreign_trade_gold") {
                self.cities
                    .get_mut(&city)
                    .unwrap()
                    .great_person_foreign_route_gold += *amount;
            }
            for (effect, family) in [
                ("free_lighthouse", "lighthouse"),
                ("free_shipyard", "shipyard"),
            ] {
                if spec.effects.get(effect).copied().unwrap_or(0.0) > 0.0 {
                    self.grant_free_building_family(pid, city, family);
                }
            }
        }
        for (effect, counter) in [
            ("campus_tourism", "great_person:campus_tourism"),
            (
                "industrial_zone_tourism",
                "great_person:industrial_zone_tourism",
            ),
            ("oil_per_turn", "great_person:oil_per_turn"),
            (
                "strategic_destination_trade_gold",
                "great_person:strategic_destination_trade_gold",
            ),
            (
                "naval_flanking_bonus_pct",
                "great_person:naval_flanking_bonus_pct",
            ),
            (
                "naval_ranged_production_pct",
                "great_person:naval_ranged_production_pct",
            ),
        ] {
            if let Some(amount) = spec.effects.get(effect) {
                *self.players[pid]
                    .counters
                    .entry(counter.to_string())
                    .or_insert(0) += amount.round() as i64;
            }
        }
        if let Some(amount) = spec.effects.get("land_unit_promotion_level") {
            for _ in 0..amount.round() as usize {
                let Some(unit) = self.great_person_promotion_unit(pid) else {
                    break;
                };
                let level = self.units[&unit].level;
                self.units.get_mut(&unit).unwrap().xp =
                    Self::promotion_threshold(level).max(self.units[&unit].xp);
            }
        }
        for (effect, domain) in [
            ("land_unit_formation", "land"),
            ("naval_unit_formation", "sea"),
        ] {
            if let Some(formation) = spec.effects.get(effect) {
                let formation = (*formation as u8).min(2);
                if let Some(unit) = self.great_person_formation_unit(pid, formation, domain) {
                    self.set_unit_formation(unit, formation);
                    if formation == 1 {
                        bump(&mut self.players[pid], "corps");
                    }
                    self.note_formation_moment(pid, unit);
                }
            }
        }
        if let Some(amount) = spec.effects.get("tech_boosts") {
            self.grant_random_boosts(pid, *amount as usize, true);
        }
        if let Some(amount) = spec.effects.get("modern_atomic_tech_boosts") {
            self.grant_random_tech_boosts_in_eras(pid, *amount as usize, 5, 6);
        }
        if let Some(amount) = spec.effects.get("modern_tech_boosts") {
            self.grant_random_tech_boosts_in_eras(pid, *amount as usize, 5, 5);
        }
        if let Some(amount) = spec.effects.get("city_production") {
            if let Some(cid) = self
                .player_city_ids(pid)
                .into_iter()
                .max_by_key(|cid| self.cities[cid].pop)
            {
                self.cities.get_mut(&cid).unwrap().production += *amount;
            }
        }
        for (effect, counter) in [
            ("libraries_science", "great_person:library_science"),
            ("universities_science", "great_person:university_science"),
            ("research_labs_science", "great_person:research_lab_science"),
            ("workshops_culture", "great_person:workshop_culture"),
        ] {
            if let Some(amount) = spec.effects.get(effect) {
                *self.players[pid]
                    .counters
                    .entry(counter.to_string())
                    .or_insert(0) += amount.round() as i64;
            }
        }
        if spec.effects.contains_key("free_library") || spec.effects.contains_key("free_university")
        {
            let target = self
                .cities
                .values()
                .filter(|city| city.owner == pid)
                .filter(|city| self.city_has_active_district_family(city, crate::name!("campus")))
                .max_by_key(|city| (city.pop, Reverse(city.id)))
                .map(|city| city.id);
            if let Some(city_id) = target {
                for (effect, family) in [
                    ("free_library", "library"),
                    ("free_university", "university"),
                ] {
                    if spec.effects.get(effect).copied().unwrap_or(0.0) <= 0.0
                        || self.city_has_building_family(&self.cities[&city_id], Name::new(family))
                    {
                        continue;
                    }
                    let building = self
                        .rules
                        .buildings
                        .iter()
                        .find(|(_, candidate)| {
                            candidate.replaces == Some(Name::new(family))
                                && candidate
                                    .unique_to
                                    .as_deref()
                                    .is_some_and(|owner| self.owns_civ_unique(pid, owner))
                        })
                        .map(|(name, _)| Name::new(name))
                        .unwrap_or_else(|| Name::new(family));
                    let city = self.cities.get_mut(&city_id).unwrap();
                    city.buildings.push(building);
                    city.building_eras.insert(building, self.world_era);
                    self.note_building_completed_moments(pid, &building);
                }
            }
        }
        if let Some(amount) = spec.effects.get("wonder_production") {
            let target = self
                .player_city_ids(pid)
                .into_iter()
                .filter(|city| matches!(self.cities[city].queue.first(), Some(Item::Wonder { .. })))
                .max_by_key(|city| (self.cities[city].pop, Reverse(*city)));
            if let Some(city) = target {
                let wonder = match self.cities[&city].queue.first() {
                    Some(Item::Wonder { wonder, .. }) => *wonder,
                    _ => unreachable!(),
                };
                let wonder_spec = &self.rules.wonders[wonder];
                let wonder_era = wonder_spec
                    .tech
                    .as_deref()
                    .and_then(|technology| self.rules.techs.get(technology))
                    .map(|technology| technology.era)
                    .or_else(|| {
                        wonder_spec
                            .civic
                            .as_deref()
                            .and_then(|civic| self.rules.civics.get(civic))
                            .map(|civic| civic.era)
                    })
                    .unwrap_or(0);
                let multiplier = if wonder_era <= 1 {
                    spec.effects
                        .get("ancient_classical_wonder_multiplier")
                        .copied()
                        .unwrap_or(1.0)
                } else {
                    1.0
                };
                self.cities.get_mut(&city).unwrap().production += amount * multiplier;
            }
        }
        for (effect, kind) in [
            ("great_work_writing", "writing"),
            ("great_work_art", "art"),
            ("great_work_music", "music"),
        ] {
            if let Some(amount) = spec.effects.get(effect).copied() {
                for _ in 0..amount as usize {
                    self.grant_great_work(pid, kind, spec.era, &spec.name);
                }
            }
        }
        // The existing class effects cover Prophets and military people and
        // remain the fallback primitive for modded named entries.
        if spec.effects.contains_key("found_religion")
            || spec.effects.contains_key("military_promotion")
            || spec.effects.contains_key("naval_promotion")
        {
            self.great_person_effect(pid, &spec.kind);
        }
    }

    fn great_person_trade_city(&self, pid: usize, kind: &str) -> Option<u32> {
        let district = if kind == "admiral" {
            "harbor"
        } else {
            "commercial_hub"
        };
        self.cities
            .values()
            .filter(|city| city.owner == pid)
            .filter(|city| self.city_has_active_district_family(city, Name::new(district)))
            .max_by_key(|city| (city.pop, Reverse(city.id)))
            .map(|city| city.id)
    }

    fn great_person_land_units(&self, pid: usize) -> impl Iterator<Item = u32> + '_ {
        self.units.values().filter_map(move |unit| {
            let spec = &self.rules.units[unit.kind];
            (unit.owner == pid
                && spec.class == "military"
                && !matches!(spec.domain.as_deref(), Some("sea" | "air")))
            .then_some(unit.id)
        })
    }

    fn strongest_great_person_land_unit<I>(&self, units: I) -> Option<u32>
    where
        I: Iterator<Item = u32>,
    {
        units.max_by_key(|unit| {
            let state = &self.units[unit];
            let spec = &self.rules.units[state.kind];
            (
                (spec.strength + self.unit_formation_bonus(state)).round() as i64,
                Reverse(*unit),
            )
        })
    }

    fn great_person_promotion_unit(&self, pid: usize) -> Option<u32> {
        self.strongest_great_person_land_unit(self.great_person_land_units(pid).filter(|unit| {
            let state = &self.units[unit];
            let spec = &self.rules.units[state.kind];
            spec.earns_xp
                && !spec.promotion_class.is_empty()
                && state.level < 8
                && !self.promotion_pending(*unit)
        }))
    }

    fn great_person_formation_unit(&self, pid: usize, formation: u8, domain: &str) -> Option<u32> {
        self.units
            .values()
            .filter(|unit| {
                let spec = &self.rules.units[unit.kind];
                let domain_matches = if domain == "sea" {
                    spec.domain.as_deref() == Some("sea")
                } else {
                    !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                };
                unit.owner == pid
                    && spec.class == "military"
                    && spec.can_formations
                    && domain_matches
                    && unit.formation < formation
            })
            .max_by_key(|unit| {
                let spec = &self.rules.units[unit.kind];
                (
                    (spec.strength + self.unit_formation_bonus(unit)).round() as i64,
                    Reverse(unit.id),
                )
            })
            .map(|unit| unit.id)
    }

    pub(super) fn grant_free_building_family(&mut self, pid: usize, city_id: u32, family: &str) {
        if self.city_has_building_family(&self.cities[&city_id], Name::new(family)) {
            return;
        }
        let building = self
            .rules
            .buildings
            .iter()
            .find(|(_, candidate)| {
                candidate.replaces == Some(Name::new(family))
                    && candidate
                        .unique_to
                        .as_deref()
                        .is_some_and(|owner| self.owns_civ_unique(pid, owner))
            })
            .map(|(name, _)| Name::new(name))
            .unwrap_or_else(|| Name::new(family));
        let city = self.cities.get_mut(&city_id).unwrap();
        city.buildings.push(building);
        city.building_eras.insert(building, self.world_era);
        self.note_building_completed_moments(pid, &building);
    }

    pub(super) fn do_recruit_great_person(&mut self, pid: usize, kind: &str) -> Result<(), String> {
        self.claim_great_person(pid, kind, None)
    }

    pub(super) fn do_patronize_great_person(
        &mut self,
        pid: usize,
        kind: &str,
        currency: &str,
    ) -> Result<(), String> {
        self.claim_great_person(pid, kind, Some(currency))
    }

    /// Simplified instant retirement effects for a claimed great person.
    pub(super) fn great_person_effect(&mut self, pid: usize, kind: &str) {
        match kind {
            "scientist" => self.grant_random_boosts(pid, 2, true),
            "artist" => self.grant_random_boosts(pid, 2, false),
            "engineer" => {
                let best = self
                    .cities
                    .values()
                    .filter(|c| c.owner == pid)
                    .max_by(|a, b| {
                        a.production
                            .partial_cmp(&b.production)
                            .unwrap()
                            .then(a.id.cmp(&b.id))
                    })
                    .map(|c| c.id);
                if let Some(cid) = best {
                    self.cities.get_mut(&cid).unwrap().production += 150.0;
                }
            }
            "merchant" => {
                self.players[pid].gold += 200.0;
                self.players[pid].envoys_free += 1;
            }
            "prophet" => {
                let can_found = self.players[pid].religion.is_none()
                    && self.religions_founded() < self.max_religions()
                    && (self.has_great_person_district(pid, crate::name!("holy_site"))
                        || self.cities.values().any(|city| {
                            city.owner == pid
                                && city.wonders.contains_key(&crate::name!("stonehenge"))
                        }));
                if can_found {
                    self.receive_great_prophet(pid);
                } else {
                    self.players[pid].faith += 100.0;
                }
            }
            "general" | "admiral" => {
                let sea = kind == "admiral";
                for uid in self.player_unit_ids(pid) {
                    let spec = &self.rules.units[self.units[&uid].kind];
                    if spec.class == "military" && (spec.domain.as_deref() == Some("sea")) == sea {
                        let u = self.units.get_mut(&uid).unwrap();
                        u.level = (u.level + 1).min(8);
                    }
                }
                if sea {
                    self.players[pid].gold += 100.0;
                }
            }
            _ => {}
        }
    }

    fn grant_random_tech_boosts_in_eras(
        &mut self,
        pid: usize,
        n: usize,
        minimum_era: usize,
        maximum_era: usize,
    ) {
        for _ in 0..n {
            let candidates: Vec<Name> = self
                .rules
                .techs
                .iter()
                .filter(|(name, tech)| {
                    (minimum_era..=maximum_era).contains(&tech.era)
                        && !self.players[pid].techs.contains(*name)
                        && !self.players[pid].boosted_techs.contains(*name)
                })
                .map(|(name, _)| *name)
                .collect();
            if candidates.is_empty() {
                return;
            }
            let name = candidates[self.rng.below(candidates.len())];
            self.grant_eureka(pid, name);
        }
    }

    // -------------------------------------------------- city-state envoys

    pub fn city_happiness(&self, city: &City) -> &'static str {
        match self.city_amenity_surplus(city) {
            5.. => "ecstatic",
            3..=4 => "happy",
            0..=2 => "content",
            -2..=-1 => "displeased",
            -4..=-3 => "unhappy",
            -6..=-5 => "unrest",
            _ => "revolt",
        }
    }

    /// Scottish Enlightenment has four city-local happiness modifiers. Its
    /// Happy values apply at a +3 surplus and its Ecstatic values are exactly
    /// double at +5; Content and lower bands receive none of the trait.
    pub(super) fn scottish_enlightenment_happiness_scale(&self, city: &City) -> f64 {
        if !self.owns_civ_unique(city.owner, "Scotland") {
            return 0.0;
        }
        match self.city_happiness(city) {
            "ecstatic" => 2.0,
            "happy" => 1.0,
            _ => 0.0,
        }
    }

    pub(crate) fn can_house_great_works(&self, pid: usize, kind: &str, additional: usize) -> bool {
        if self.query_memo.gw_housing.borrow().is_none() {
            return self.can_house_great_works_fast(pid, kind, additional);
        }
        crate::game::remembered(
            &self.query_memo.gw_housing,
            (pid, kind.to_string(), additional),
            || self.can_house_great_works_fast(pid, kind, additional),
        )
    }

    /// Great People are recruited and retired immediately in this rules
    /// model, so they cannot physically stand beside a battle. Preserve the
    /// shipped Moment's useful semantics by letting each recruited General or
    /// Admiral oversee one future offensive in its matching domain.
    pub(super) fn note_great_person_assisted_kill(&mut self, pid: usize, attacker: &Unit) {
        if self.rules.units[attacker.kind].class != "military" {
            return;
        }
        let kind = match self.rules.units[attacker.kind].domain.as_deref() {
            Some("sea") => "admiral",
            Some("air") => return,
            _ => "general",
        };
        let person = self.players[pid].great_people.iter().find(|person| {
            self.rules
                .great_people
                .get(person)
                .is_some_and(|spec| spec.kind == kind)
                && !self.players[pid]
                    .counters
                    .contains_key(&format!("historic_moment:assisted_kill:{person}"))
        });
        if let Some(person) = person.cloned() {
            let moment = if kind == "admiral" {
                "MOMENT_UNIT_KILLED_ASSISTED_BY_ADMIRAL"
            } else {
                "MOMENT_UNIT_KILLED_ASSISTED_BY_GENERAL"
            };
            self.first_historic_moment(pid, &format!("assisted_kill:{person}"), Some(moment), None);
        }
    }
}
