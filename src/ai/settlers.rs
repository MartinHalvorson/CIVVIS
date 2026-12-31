//! Settlers: when the empire wants one, where it goes, and walking it there.
//!
//! Deciding to train one: the opening book's held Settler
//! (`book_settler_pending`, `play_pending_book_settler`), the gates that say
//! whether a Settler is due (`settler_gates`, `settler_due`,
//! `journal_settler_hold`), and how many may be under way at once
//! (`settler_pipeline_width`). Choosing ground: `settle_value`,
//! `valid_settle_site`, `has_practical_settle_site`,
//! `main_landmass_settlement_room`, and the reachable site searches. Moving
//! one: `settler_step`, `settler_step_toward`, and the counts of Settlers that
//! are walking, parked or stranded (`refresh_settler_idle` keeps those).
//!
//! Moved verbatim out of the `impl BasicAi` block in `ai.rs` (2026-11-06).
//! Methods the rest of `ai` calls are `pub(super)`, the same reach a private
//! method of `ai` had; the code is otherwise unchanged.

use super::*;
use crate::per_rules::PerRules;
use crate::shared_sort::SharedSort;
use crate::world::TileBits;
use std::rc::Rc;

/// Per-`Rules` dense flags for settler reachability & room checks.
struct SettlerRulesFlags {
    /// `bit 0 = passable`, `bit 1 = unknown`, `bit 2 = water`.
    terrain_flags: Vec<u8>,
    /// `bit 0 = impassable`, `bit 1 = natural_wonder`.
    feature_flags: Vec<u8>,
}

impl SettlerRulesFlags {
    fn build(rules: &crate::rules::Rules) -> Self {
        let mut terrain_flags = Vec::new();
        for (name, spec) in &rules.terrains {
            let id = name.id() as usize;
            if id >= terrain_flags.len() {
                terrain_flags.resize(id + 1, 0);
            }
            terrain_flags[id] = u8::from(spec.passable)
                | (u8::from(spec.unknown) << 1)
                | (u8::from(spec.water) << 2);
        }
        let mut feature_flags = Vec::new();
        for (name, spec) in &rules.features {
            let id = name.id() as usize;
            if id >= feature_flags.len() {
                feature_flags.resize(id + 1, 0);
            }
            feature_flags[id] = u8::from(spec.impassable) | (u8::from(spec.natural_wonder) << 1);
        }
        Self {
            terrain_flags,
            feature_flags,
        }
    }

    fn with_rules<R>(rules: &std::sync::Arc<crate::rules::Rules>, f: impl FnOnce(&Self) -> R) -> R {
        thread_local! {
            static TABLES: PerRules<Rc<SettlerRulesFlags>> = const { PerRules::new() };
        }
        f(&TABLES.with(|kept| kept.get(rules, |rules| Rc::new(Self::build(rules)))))
    }

    #[inline]
    fn is_passable(&self, tile: &crate::world::Tile) -> bool {
        if let Some(f) = tile.feature {
            if (self
                .feature_flags
                .get(f.id() as usize)
                .copied()
                .unwrap_or(0)
                & 1)
                != 0
            {
                return false;
            }
        }
        let tf = self
            .terrain_flags
            .get(tile.terrain.id() as usize)
            .copied()
            .unwrap_or(0);
        if (tf & 2) != 0 {
            tile.assumed_traversable
        } else {
            (tf & 1) != 0
        }
    }

    #[inline]
    fn is_water(&self, tile: &crate::world::Tile) -> bool {
        (self
            .terrain_flags
            .get(tile.terrain.id() as usize)
            .copied()
            .unwrap_or(0)
            & 4)
            != 0
    }

    #[inline]
    fn is_natural_wonder(&self, feature: crate::name::Name) -> bool {
        (self
            .feature_flags
            .get(feature.id() as usize)
            .copied()
            .unwrap_or(0)
            & 2)
            != 0
    }
}

impl BasicAi {
    /// Whether the opening book's Settler slot is still waiting for the
    /// capital to reach the host's population floor. See
    /// `opening_settler_waits`.
    pub fn book_settler_pending(&self) -> bool {
        self.book_settler_pending
    }

    /// Play the opening book's held Settler the turn the capital reaches the
    /// host's population floor, ahead of whatever filler took its slot. See
    /// `opening_settler_waits`. Returns true when a Settler was started this
    /// call. Idempotent: the hold clears the turn it is played, given up
    /// (no practical site at the floor), or found already answered by a
    /// Settler in the capital's queue.
    pub fn play_pending_book_settler(&mut self, g: &mut Game, pid: usize) -> bool {
        if !self.book_settler_pending || self.minor || self.barb {
            return false;
        }
        let Some(capital) = g
            .player_city_ids(pid)
            .into_iter()
            .find(|cid| g.cities[cid].is_capital)
        else {
            self.book_settler_pending = false;
            return false;
        };
        let city = &g.cities[&capital];
        if matches!(city.queue.first(), Some(Item::Unit { unit }) if unit == "settler") {
            self.book_settler_pending = false;
            return false;
        }
        if (city.pop as f64) < HOST_SETTLER_MIN_POP {
            return false;
        }
        // A Builder this turn finishes is not displaced, and one banked that
        // close takes the empty queue first; the hold plays next turn. Off
        // outside a person's game. See `opening_builder.rs`.
        if self.builder_holds_the_queue_from_the_settler(g, pid, capital) {
            return false;
        }
        let city = &g.cities[&capital];
        self.book_settler_pending = false;
        if !self.has_practical_settle_site(g, pid) {
            return false;
        }
        let filler = city.queue.first().cloned();
        let started = g
            .apply(
                pid,
                &Action::Produce {
                    city: capital,
                    item: Item::Unit {
                        unit: crate::name!("settler"),
                    },
                },
            )
            .is_ok();
        if started {
            think!(self.journal, Cities, Decision,
            "{} starts the opening book's settler", g.cities[&capital].name;
            "the capital has reached population {}, the floor the host asks of a \
             Settler; {} resumes afterwards with its progress banked",
            g.cities[&capital].pop,
            match &filler {
                Some(Item::Unit { unit }) => format!("the {unit}"),
                Some(Item::Building { building }) => format!("the {building}"),
                Some(_) => "the queue".to_string(),
                None => "nothing".to_string(),
            });
        }
        started
    }

    /// Advance each owned Settler's idle counter, once per turn.
    ///
    /// Position is the whole tell. A settler with a target it can reach moves
    /// every turn; one that has been standing on the same tile for a dozen
    /// turns is either blocked, refused by every site it can see, or
    /// oscillating between two — and in all three cases it is not going to
    /// found a city on its own.
    pub(super) fn refresh_settler_idle(&mut self, g: &Game, pid: usize) {
        if !(self.settler_strand_discount || self.settler_backlog_brake)
            || self.settler_idle_turn == Some(g.turn)
        {
            return;
        }
        self.settler_idle_turn = Some(g.turn);
        let mut seen: BTreeSet<u32> = BTreeSet::new();
        for uid in g.player_unit_ids(pid) {
            let unit = &g.units[&uid];
            if unit.kind.as_str() != "settler" {
                continue;
            }
            seen.insert(uid);
            match self.settler_idle.get(&uid) {
                Some((last, idle)) if *last == unit.pos => {
                    let idle = idle.saturating_add(1);
                    self.settler_idle.insert(uid, (unit.pos, idle));
                }
                _ => {
                    self.settler_idle.insert(uid, (unit.pos, 0));
                }
            }
        }
        // A founded city consumes its settler and a killed one is simply gone.
        // Either way the id must not keep a stale idle streak that a recycled
        // id could inherit.
        self.settler_idle.retain(|uid, _| seen.contains(uid));
    }

    /// How many Settlers the empire may have walking or queued at once — the
    /// one width `pick_item` asks before starting a Settler and the queue
    /// revalidation in `cities` asks before keeping one. `settlers` counts
    /// the walkers and every queued Settler.
    pub(super) fn settler_pipeline_width(
        &self,
        g: &Game,
        n_cities: usize,
        settlers: usize,
    ) -> usize {
        let seats_short = (self.w.city_target.ceil().max(0.0) as usize).saturating_sub(n_cities);
        // `rapid-city-expansion-2` answers only while the empire trails
        // the opening pace; `None` falls through to the ordinary gates
        // below, exactly as `AdvancedAi::settler_in_flight_allowed` does.
        // An `unwrap_or(1)` here held the delegated governor to one walker
        // for the rest of the game once the band closed: on King
        // `civvis-20260930T225143Z` the capital's queued Settlers were
        // refused "a settler is already in flight" at 4 cities of 10
        // wanted (t65, t70) while the strategic governor's land-grab width
        // allowed three.
        let rapid = if self.rapid_city_expansion_2 && seats_short > 0 {
            advanced::rapid_city_expansion::pipeline_width(
                g,
                n_cities + seats_short,
                n_cities,
                settlers,
            )
        } else {
            None
        };
        if let Some(width) = rapid {
            width
        } else if self.land_grab && seats_short > 0 {
            (crate::ai::LAND_GRAB_PIPELINE_BASE + n_cities / 3).min(seats_short)
        } else if self.parallel_settlers
            && n_cities >= 2
            && ((n_cities + settlers + 1) as f64) < self.w.city_target
        {
            2
        } else {
            1
        }
    }

    /// How many of this player's Settlers have stopped making progress.
    ///
    /// ⚠ THIS EXISTS BECAUSE ONE STUCK SETTLER USED TO END AN EMPIRE'S
    /// EXPANSION FOR THE REST OF THE GAME. The production and gold gates below
    /// both ask `settlers == 0` — "is a settler already in flight" — so a
    /// settler that never founds anything keeps the answer at "yes" forever.
    ///
    /// Measured over the 25 live Civilization VI runs of 2026-08-07/08:
    /// "a settler is already in flight" is **86% of every refusal to build
    /// one** (1,548 of 1,767 logged reasons), the median game's longest-lived
    /// single settler survives **86 turns** of a 250-turn game without
    /// founding, and nine of those runs carried one alive for 82-171 turns
    /// having moved five times or fewer. Those empires finished on a median of
    /// **5 cities against a `city_target` of 7.8 and a window open to turn
    /// 198** — the target and the window were never the binding constraint,
    /// this gate was. Final score tracked city count at r = 0.81, and all 21
    /// completed games were lost with a median score 0.46x the leader's.
    ///
    /// ⚠ THIS IS A DISCOUNT, NOT A LIFTED CAP, and the distinction is the
    /// whole safety argument. `room` above still counts EVERY settler against
    /// `city_target`, so the empire cannot walk more settlers than cities it
    /// still wants — which is what stops a repeat of the uncapped gate that
    /// once ordered seventeen settlers and founded two cities. Discounting a
    /// stranded settler does not rescue it either; it stops one stuck unit
    /// from also costing every future one.
    ///
    /// The Civ VI mod's own ladder already made exactly this fix and records
    /// the same finding ("with `SettlersInFlight = 1` its mere existence stops
    /// the empire ordering another one FOREVER"). The mod is the FALLBACK
    /// decider; under `--civvis-decides` this function is the one that runs,
    /// and it never got the repair.
    pub(super) fn stranded_settlers(&self, g: &Game, pid: usize) -> usize {
        if !self.settler_strand_discount {
            return 0;
        }
        g.player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                g.units
                    .get(uid)
                    .is_some_and(|unit| unit.kind.as_str() == "settler")
                    && self
                        .settler_idle
                        .get(uid)
                        .is_some_and(|(_, idle)| *idle >= Self::STRANDED_SETTLER_TURNS)
            })
            .count()
    }

    /// Owned Settlers that have stood on one tile for at least `min_idle`
    /// consecutive turns, as `refresh_settler_idle` counts them — the brake's
    /// reading of the same map `stranded_settlers` reads at twelve. Ungated:
    /// the callers gate on their own gene.
    pub(crate) fn parked_settlers(&self, g: &Game, pid: usize, min_idle: u32) -> usize {
        g.player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                g.units
                    .get(uid)
                    .is_some_and(|unit| unit.kind.as_str() == "settler")
                    && self
                        .settler_idle
                        .get(uid)
                        .is_some_and(|(_, idle)| *idle >= min_idle)
            })
            .count()
    }

    /// Settlers that are actually walking to a site, for the expansion gate.
    pub(super) fn walking_settlers(&self, g: &Game, pid: usize, settlers: usize) -> usize {
        settlers.saturating_sub(self.stranded_settlers(g, pid))
    }

    /// The scripted capital opening is an ordering aid, not a safety exemption.
    ///
    /// `cities` normally leaves a non-empty queue alone, then plays the four
    /// opening-book items directly. That bypassed `pick_item`'s local
    /// barbarian answer: a capital could keep a Settler or Builder queued
    /// while a visible raider already made every civilian step unsafe. The
    /// Firaxis bridge is especially exposed because its hostile Scout is a
    /// real civilian captor but does not carry the native camp-scout marker.
    ///
    /// Interrupt only for the first missing body. Once a local defender is
    /// standing, Walls and ordinary development return to their usual queue
    /// rules; an already-queued non-recon soldier is also already the right
    /// answer and is left alone.
    /// Times the opening's barbarian defense may displace a queued Settler
    /// on a live board before the Settler keeps the queue. The defenders it
    /// raises are drawn off by the board to hunt the raiders, so the local
    /// gap reopens every turn: live King 2026-10-03T145118Z started a Settler
    /// at frame 0 and gave it to a Slinger at frame 1 on turns 12-13, 16-17
    /// and 20-21, built Slingers and Archers from turn 10 to 37, and held one
    /// city until turn 41. A besieged capital still answers through
    /// `besieged_city_item`.
    pub(super) const OPENING_DEFENSE_SETTLER_PREEMPTS: u32 = 2;

    /// The live cap on the opening defense's Settler displacements.
    ///
    /// `opening-defense-preempts-once` (2026-10-10 census, 123 live Emperor
    /// runs): the second displacement fired in 73 of them, a median six turns
    /// after the first, once the first Slinger had been drawn off to hunt.
    /// Those runs saw their first and second Settlers at a median t15/t24
    /// against t11/t19 with no displacement, and the second Settler before
    /// t18 passed the t150 gate 5 of 16 against 3 of 38 after t26. One
    /// Settler was captured by t60 across the window, so the second hold buys
    /// little safety for four turns of the expansion clock.
    pub(super) fn opening_defense_settler_preempts(&self) -> u32 {
        if self.opening_defense_preempts_once {
            1
        } else {
            Self::OPENING_DEFENSE_SETTLER_PREEMPTS
        }
    }

    /// Settlers have a persistent, path-checked destination, so follow that
    /// route rather than taking the generic cheap greedy shortcut first. A
    /// geometrically closer tile can be a one-hex cul-de-sac; with two
    /// movement points the generic mover enters it and immediately routes
    /// back out, repeating the same round trip every turn.
    pub(super) fn settler_step_toward(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        target: Pos,
    ) -> bool {
        if let Some(acted) = self.risk_aware_route_step(g, pid, uid, target, 0) {
            return acted;
        }
        if let Some(next) = g
            .route_step(uid, target, 0)
            .filter(|next| g.can_move(uid, *next))
        {
            return self.path_move(g, pid, uid, next);
        }
        self.step_toward(g, pid, uid, target)
    }

    pub(super) fn settle_value(&self, g: &Game, pos: Pos) -> f64 {
        let mut total = 0.0;
        for p in g.wdisk(pos, 1) {
            if let Some(t) = g.map.get(p) {
                if t.owner_city.is_some() {
                    continue;
                }
                let ys = g.rules.tile_yields(t);
                total += ys.food * self.w.settle_food
                    + ys.production * self.w.settle_prod
                    + ys.gold * self.w.settle_gold;
            }
        }
        total
    }

    pub fn valid_settle_site(&self, g: &Game, pid: usize, pos: Pos) -> bool {
        let Some(tile) = g.map.get(pos) else {
            return false;
        };
        if tile
            .owner_city
            .is_some_and(|cid| !g.cities.get(&cid).is_some_and(|city| city.owner == pid))
        {
            return false;
        }
        let min_dist = self.w.min_city_dist;
        let cap = min_dist.ceil() as i32;
        !g.rules.is_water(tile)
            && g.rules.is_passable(tile)
            && !g.tile_is_natural_wonder(tile)
            && !g.cities.values().any(|city| {
                let distance = g.wdist_capped(city.pos, pos, cap);
                // A deliberately wider spacing remains a preference. At
                // stock spacing the third ring opens across a channel.
                f64::from(distance) < min_dist
                    && !(distance == 3 && cap == 4 && g.across_channel(city.pos, pos))
            })
    }

    /// Count only mutually usable city sites on the capital's connected dry
    /// ground. A cluster of plots inside one city radius is one future city,
    /// not several reasons to postpone an overseas search.
    pub(super) fn main_landmass_settlement_room(
        &self,
        g: &Game,
        pid: usize,
        landmass: &crate::world::TileBits,
        wanted: usize,
    ) -> usize {
        if wanted == 0 {
            return 0;
        }
        let tiles = g.map.tiles.values().as_slice();
        let min_dist = self.w.min_city_dist;
        let cap = min_dist.ceil() as i32;
        // Precomputing the union of what each city rules out turns
        // O(|landmass| * |cities|) into O(1) bit checks. Sites compared with
        // each other below share a landmass, so plain distance is the rule.
        let spacing = g.founding_spacing(min_dist);
        let mut city_excluded = crate::world::TileBits::with_capacity(tiles.len());
        for city in g.cities.values() {
            g.for_each_excluded_site(&spacing, city.pos, |idx| {
                city_excluded.insert(idx);
            });
        }
        let mut sites = Vec::with_capacity(wanted);
        SettlerRulesFlags::with_rules(&g.rules, |rules_flags| {
            for index in landmass.iter() {
                if city_excluded.contains(index) {
                    continue;
                }
                let tile = &tiles[index];
                if tile
                    .owner_city
                    .is_some_and(|cid| !g.cities.get(&cid).is_some_and(|city| city.owner == pid))
                {
                    continue;
                }
                if !rules_flags.is_passable(tile)
                    || tile
                        .feature
                        .is_some_and(|f| rules_flags.is_natural_wonder(f))
                {
                    continue;
                }
                let pos = tile.pos;
                if sites
                    .iter()
                    .all(|taken| g.wdist_capped(*taken, pos, cap) as f64 >= min_dist)
                {
                    sites.push(pos);
                    if sites.len() >= wanted {
                        break;
                    }
                }
            }
        });
        sites.len()
    }

    pub fn has_practical_settle_site(&self, g: &Game, pid: usize) -> bool {
        let mut own_cids_stack = [0u32; 32];
        let mut own_cids_len = 0usize;
        let mut own_cids_overflow = false;
        let any_own_city = g.cities.with_ids_for_owner(pid, |ids| {
            if ids.is_empty() {
                return false;
            }
            let take = ids.len().min(own_cids_stack.len());
            own_cids_stack[..take].copy_from_slice(&ids[..take]);
            own_cids_len = take;
            own_cids_overflow = ids.len() > own_cids_stack.len();
            true
        });
        if !any_own_city {
            return false;
        }
        let own_cids = &own_cids_stack[..own_cids_len];
        let is_own_city = |cid: u32| -> bool {
            if !own_cids_overflow {
                own_cids.contains(&cid)
            } else {
                g.cities.get(&cid).is_some_and(|city| city.owner == pid)
            }
        };

        let shipbuilding = g.players[pid].techs.contains(&crate::name!("shipbuilding"));
        let cartography = g.players[pid].techs.contains(&crate::name!("cartography"));
        // Before embarkation, a city only commits to a site close enough to
        // survive an ordinary settlement race. Existing settlers still use
        // the full path search below, but producing one for a site more than
        // eight steps away routinely loses the site after paying Population.
        let max_steps = if shipbuilding {
            g.map.width + g.map.height
        } else {
            8
        };
        // The observed native seat needs shortest routes for its walking budget.
        // Headless reference games keep their recorded depth-first traversal.
        let shortest_routes = pid == crate::game::MIRRORED_SEAT && !g.host_observed.is_empty();

        #[derive(Clone, Copy, PartialEq, Eq)]
        struct PracticalSettleBaseKey {
            rules_ptr: usize,
            slot_ptr: usize,
            tiles_len: u32,
            cities_stamp: u64,
            cities_len: u32,
            pid: u16,
            min_city_dist_bits: u64,
            /// A channel can open or close at a tile the flood never looked
            /// at, so the examined tiles alone cannot vouch for the answer.
            land_areas_stamp: u64,
            flags_bits: u8,
            width: i32,
            height: i32,
        }
        struct PracticalSettleCacheEntry {
            base_key: PracticalSettleBaseKey,
            tiles_state_id: u64,
            rules_weak: std::sync::Weak<crate::rules::Rules>,
            slot_weak: std::sync::Weak<Vec<u32>>,
            result: bool,
            /// Per-tile predicate signature recorded for every tile
            /// examined during the flood (`0` = unexamined, else
            /// `0x80 | passable | (water << 1) | (ocean << 2) | (valid_dest << 3)`,
            /// with the bridge that opens cliffs at bit 4 and the tile's six
            /// cliff edges from bit 8).
            /// Lets Tier-2 delta validation prove bit-identical cache reuse
            /// across routine single-tile writes (farms, mines, roads,
            /// improvements, unrelated borders) in O(writes).
            examined_sig: Vec<u16>,
        }
        thread_local! {
            static PRACTICAL_SETTLE_CACHE: std::cell::RefCell<Box<[Option<PracticalSettleCacheEntry>]>> =
                std::cell::RefCell::new(
                    (0..16)
                        .map(|_| None)
                        .collect::<Vec<_>>()
                        .into_boxed_slice(),
                );
        }
        let practical_settle_audit = {
            static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            *ENABLED.get_or_init(|| std::env::var_os("CIVVIS_PRACTICAL_SETTLE_AUDIT").is_some())
        };
        let tiles_state_id = g.map.tiles.state_id();
        let slot_arc = g.map.tiles.slot_arc();
        let slot_ptr = std::sync::Arc::as_ptr(slot_arc) as usize;
        let tiles = g.map.tiles.values().as_slice();
        let ocean = crate::name!("ocean");
        let spacing = g.founding_spacing(self.w.min_city_dist);
        let base_key = (tiles_state_id != 0).then(|| {
            let flags_bits = u8::from(shipbuilding)
                | (u8::from(cartography) << 1)
                | (u8::from(shortest_routes) << 2)
                | (u8::from(g.map.sphere().is_some()) << 3);
            PracticalSettleBaseKey {
                rules_ptr: std::sync::Arc::as_ptr(&g.rules) as usize,
                slot_ptr,
                tiles_len: g.map.tiles.len() as u32,
                cities_stamp: g.cities.location_stamp(),
                cities_len: g.cities.len() as u32,
                pid: pid as u16,
                min_city_dist_bits: self.w.min_city_dist.to_bits(),
                land_areas_stamp: spacing.stamp(),
                flags_bits,
                width: g.map.width,
                height: g.map.height,
            }
        });
        let tile_sig = |rules_flags: &SettlerRulesFlags, tile: &crate::world::Tile| -> u16 {
            let passable = rules_flags.is_passable(tile);
            let water = rules_flags.is_water(tile);
            let is_ocean = tile.terrain == ocean;
            let valid_dest = passable
                && !water
                && tile.owner_city.is_none_or(is_own_city)
                && !tile
                    .feature
                    .is_some_and(|f| rules_flags.is_natural_wonder(f));
            let bridge = tile.wonder == Some(crate::name!("golden_gate_bridge"));
            let edges = tile.cliff_edges.iter().enumerate();
            let cliffs = edges.fold(0u16, |bits, (at, &edge)| bits | (u16::from(edge) << at));
            0x80u16
                | u16::from(passable)
                | (u16::from(water) << 1)
                | (u16::from(is_ocean) << 2)
                | (u16::from(valid_dest) << 3)
                | (u16::from(bridge) << 4)
                | (cliffs << 8)
        };
        let cached_result = if let Some(bkey) = base_key {
            PRACTICAL_SETTLE_CACHE.with(|cell| {
                let mut slots = cell.borrow_mut();
                // Tier 1: exact state_id hit.
                if let Some(pos) = slots.iter().position(|slot| {
                    slot.as_ref().is_some_and(|e| {
                        e.tiles_state_id == tiles_state_id
                            && e.base_key == bkey
                            && e.rules_weak.strong_count() > 0
                            && e.slot_weak.strong_count() > 0
                    })
                }) {
                    let res = slots[pos].as_ref().unwrap().result;
                    if pos != 0 {
                        slots[..=pos].rotate_right(1);
                    }
                    return Some(res);
                }
                // Tier 2: delta validation over single-tile writes since cached state_id.
                let mut delta_pos = None;
                for (pos, slot) in slots.iter().enumerate() {
                    let Some(e) = slot.as_ref() else {
                        continue;
                    };
                    if e.base_key != bkey
                        || e.examined_sig.len() != tiles.len()
                        || e.rules_weak.strong_count() == 0
                        || e.slot_weak.strong_count() == 0
                    {
                        continue;
                    }
                    let Some(written) = g.map.tiles.single_writes_since_state(e.tiles_state_id)
                    else {
                        continue;
                    };
                    if written.len() > 64 {
                        continue;
                    }
                    let invariant = SettlerRulesFlags::with_rules(&g.rules, |rules_flags| {
                        written.iter().all(|&(_, _, pos_opt)| {
                            let Some(p) = pos_opt else {
                                return false;
                            };
                            let Some(idx) = g.map.tiles.index_of(p) else {
                                return false;
                            };
                            let old = e.examined_sig[idx];
                            old == 0 || tile_sig(rules_flags, &tiles[idx]) == old
                        })
                    });
                    if invariant {
                        delta_pos = Some(pos);
                        break;
                    }
                }
                let pos = delta_pos?;
                let res = {
                    let entry = slots[pos].as_mut().unwrap();
                    entry.tiles_state_id = tiles_state_id;
                    entry.result
                };
                if pos != 0 {
                    slots[..=pos].rotate_right(1);
                }
                Some(res)
            })
        } else {
            None
        };
        if let Some(result) = cached_result {
            if !practical_settle_audit {
                return result;
            }
        }

        let all_cities_indexed = g
            .cities
            .values()
            .all(|city| g.map.tiles.index_of(city.pos).is_some());
        if all_cities_indexed {
            struct PracticalFloodScratch {
                seen_gen: Vec<u32>,
                gen: u32,
                frontier: VecDeque<(usize, i32)>,
                city_excluded: Vec<u64>,
                foreign_cities: Vec<u64>,
            }
            thread_local! {
                static PRACTICAL_FLOOD_SCRATCH: std::cell::RefCell<PracticalFloodScratch> =
                    const {
                        std::cell::RefCell::new(PracticalFloodScratch {
                            seen_gen: Vec::new(),
                            gen: 0,
                            frontier: VecDeque::new(),
                            city_excluded: Vec::new(),
                            foreign_cities: Vec::new(),
                        })
                    };
            }

            let record_sig = base_key.is_some();
            let mut examined_sig: Vec<u16> = if record_sig {
                PRACTICAL_SETTLE_CACHE.with(|cell| {
                    let mut slots = cell.borrow_mut();
                    let mut reused = slots
                        .last_mut()
                        .and_then(|s| s.as_mut())
                        .map(|e| std::mem::take(&mut e.examined_sig))
                        .unwrap_or_default();
                    reused.clear();
                    reused.resize(tiles.len(), 0);
                    reused
                })
            } else {
                Vec::new()
            };
            let cached_nbrs = g.map.cached_neighbor_indices();
            let found = SettlerRulesFlags::with_rules(&g.rules, |rules_flags| {
                PRACTICAL_FLOOD_SCRATCH.with(|cell| {
                    let mut scratch = cell.borrow_mut();
                    let n = tiles.len();
                    let words = n.div_ceil(64);
                    if scratch.seen_gen.len() < n {
                        scratch.seen_gen.resize(n, 0);
                    }
                    scratch.gen = scratch.gen.wrapping_add(1);
                    if scratch.gen == 0 {
                        scratch.seen_gen.fill(0);
                        scratch.gen = 1;
                    }
                    let gen = scratch.gen;
                    scratch.frontier.clear();
                    scratch.city_excluded.clear();
                    scratch.city_excluded.resize(words, 0);
                    scratch.foreign_cities.clear();
                    scratch.foreign_cities.resize(words, 0);
                    for city in g.cities.values() {
                        if city.owner != pid {
                            if let Some(idx) = g.map.tiles.index_of(city.pos) {
                                scratch.foreign_cities[idx >> 6] |= 1u64 << (idx & 63);
                            }
                        } else if let Some(idx) = g.map.tiles.index_of(city.pos) {
                            scratch.seen_gen[idx] = gen;
                            scratch.frontier.push_back((idx, 0));
                        }
                        g.for_each_excluded_site(&spacing, city.pos, |idx| {
                            scratch.city_excluded[idx >> 6] |= 1u64 << (idx & 63);
                        });
                    }
                    while let Some((idx, steps)) = if shortest_routes {
                        scratch.frontier.pop_front()
                    } else {
                        scratch.frontier.pop_back()
                    } {
                        if (scratch.city_excluded[idx >> 6] & (1u64 << (idx & 63))) == 0 {
                            let tile = &tiles[idx];
                            if record_sig && examined_sig[idx] == 0 {
                                examined_sig[idx] = tile_sig(rules_flags, tile);
                            }
                            if !rules_flags.is_water(tile)
                                && tile.owner_city.is_none_or(is_own_city)
                                && rules_flags.is_passable(tile)
                                && !tile
                                    .feature
                                    .is_some_and(|f| rules_flags.is_natural_wonder(f))
                            {
                                return true;
                            }
                        }
                        if steps >= max_steps {
                            continue;
                        }
                        let nbrs_val;
                        let nbrs = match cached_nbrs {
                            Some(adj) => adj[idx].as_slice(),
                            None => {
                                nbrs_val = g.map.neighbor_indices(idx);
                                nbrs_val.as_slice()
                            }
                        };
                        for &ni in nbrs {
                            let next_idx = ni as usize;
                            if scratch.seen_gen[next_idx] == gen {
                                continue;
                            }
                            let tile = &tiles[next_idx];
                            if record_sig && examined_sig[next_idx] == 0 {
                                examined_sig[next_idx] = tile_sig(rules_flags, tile);
                            }
                            if !rules_flags.is_passable(tile)
                                || (rules_flags.is_water(tile) && !shipbuilding)
                                || (tile.terrain == ocean && !cartography)
                                || (scratch.foreign_cities[next_idx >> 6]
                                    & (1u64 << (next_idx & 63)))
                                    != 0
                                || g.cliff_stands_between(&tiles[idx], tile)
                            {
                                continue;
                            }
                            scratch.seen_gen[next_idx] = gen;
                            scratch.frontier.push_back((next_idx, steps + 1));
                        }
                    }
                    false
                })
            });
            if let Some(cached) = cached_result {
                assert_eq!(
                    cached, found,
                    "CIVVIS_PRACTICAL_SETTLE_AUDIT: stale cache for seat {pid} on turn {}",
                    g.turn
                );
            }
            if let Some(bkey) = base_key {
                let rules_weak = std::sync::Arc::downgrade(&g.rules);
                let slot_weak = std::sync::Arc::downgrade(slot_arc);
                PRACTICAL_SETTLE_CACHE.with(|cell| {
                    let mut slots = cell.borrow_mut();
                    slots.rotate_right(1);
                    slots[0] = Some(PracticalSettleCacheEntry {
                        base_key: bkey,
                        tiles_state_id,
                        rules_weak,
                        slot_weak,
                        result: found,
                        examined_sig,
                    });
                });
            }
            return found;
        }

        let mut frontier: VecDeque<(Pos, i32)> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|city| (g.cities[&city].pos, 0))
            .collect();
        let mut seen: FastSet<Pos> = frontier.iter().map(|(position, _)| *position).collect();
        while let Some((position, steps)) = if shortest_routes {
            frontier.pop_front()
        } else {
            frontier.pop_back()
        } {
            if self.valid_settle_site(g, pid, position) {
                return true;
            }
            if steps >= max_steps {
                continue;
            }
            for next in g.nbrs(position) {
                if seen.contains(&next) {
                    continue;
                }
                let Some(tile) = g.map.get(next) else {
                    continue;
                };
                if !g.rules.is_passable(tile)
                    || (g.rules.is_water(tile) && !shipbuilding)
                    || (tile.terrain == "ocean" && !cartography)
                    || g.city_at(next)
                        .is_some_and(|city| g.cities[&city].owner != pid)
                    || g.map
                        .get(position)
                        .is_some_and(|from| g.cliff_stands_between(from, tile))
                {
                    continue;
                }
                seen.insert(next);
                frontier.push_back((next, steps + 1));
            }
        }
        false
    }

    pub(super) fn best_reachable_settle_site(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        radius: i32,
    ) -> Option<(Pos, f64)> {
        let from = g.units[&uid].pos;
        let mut candidates: Vec<(Pos, f64)> = g
            .wdisk(from, radius)
            .into_iter()
            .filter(|pos| self.valid_settle_site(g, pid, *pos))
            .map(|pos| {
                let score =
                    self.settle_value(g, pos) - self.w.settle_dist * g.wdist(from, pos) as f64;
                (pos, score)
            })
            .collect();
        candidates.sort_by_shared(|a, b| b.1.partial_cmp(&a.1).unwrap().then(a.0.cmp(&b.0)));
        Self::first_reachable_settle_site(g, uid, &candidates)
    }

    /// Keep reachability checks bounded without assuming the forty most
    /// valuable geometric sites contain a usable one. Before embarkation an
    /// attractive offshore landmass can fill that entire prefix while an
    /// ordinary site on the settler's own landmass ranks just below it. Test
    /// candidates in batches: the multi-goal flood cheaply rejects a wholly
    /// disconnected batch, and individual routes preserve value ordering in
    /// the first batch that contains any reachable site.
    pub(super) fn first_reachable_settle_site(
        g: &Game,
        uid: u32,
        candidates: &[(Pos, f64)],
    ) -> Option<(Pos, f64)> {
        Self::first_reachable_settle_site_known(g, uid, candidates, &mut None)
    }

    /// `ground`: all that this Settler can walk to, once a search for one of its sites has
    /// failed ([`Game::route_step_with_unreachable`]). It holds until the Settler or the
    /// board moves. The router keeps such ground itself only with nobody beside the
    /// unit, and a guarded Settler has its guard there: a rival at turn 88 of a Large game
    /// searched the whole continent for each site behind a closed border, 28 times the
    /// work of a usual turn (12 s in Civilization VI).
    pub(super) fn first_reachable_settle_site_known(
        g: &Game,
        uid: u32,
        candidates: &[(Pos, f64)],
        ground: &mut Option<TileBits>,
    ) -> Option<(Pos, f64)> {
        let from = g.units.get(&uid)?.pos;
        let inside = |ground: &TileBits, pos: Pos| {
            (g.map.tiles.index_of(pos)).is_some_and(|index| ground.contains(index))
        };
        for batch in candidates.chunks(40) {
            let contains_current = batch.iter().any(|(pos, _)| *pos == from);
            if !contains_current {
                let some_way = match ground.as_ref() {
                    Some(ground) => batch.iter().any(|(pos, _)| inside(ground, *pos)),
                    None => {
                        let goals: crate::fast_map::FastSet<Pos> =
                            batch.iter().map(|(pos, _)| *pos).collect();
                        g.route_step_to_any(uid, &goals).is_some()
                    }
                };
                if !some_way {
                    continue;
                }
            }
            if let Some(candidate) = batch.iter().find(|(pos, _)| {
                *pos == from
                    || g.route_step_with_unreachable(uid, *pos, 0, ground)
                        .is_some()
            }) {
                return Some(*candidate);
            }
        }
        None
    }

    pub(super) fn settler_step(&mut self, g: &mut Game, pid: usize, uid: u32) -> bool {
        if self.minor {
            return false; // city-states and barbarians never settle
        }
        let upos = g.units[&uid].pos;
        let current_target = self.settler_targets.get(&uid).copied().filter(|target| {
            self.valid_settle_site(g, pid, *target)
                && (*target == upos || g.route_step(uid, *target, 0).is_some())
        });
        let target = current_target.or_else(|| {
            let local_radius = if g.player_city_ids(pid).is_empty() {
                2
            } else {
                6
            };
            let local = self.best_reachable_settle_site(g, pid, uid, local_radius);
            // Search distant land even before embarkation. The pathfinder
            // itself rejects disconnected islands; tying the wider search to
            // Shipbuilding stranded settlers whose only site was farther than
            // the local radius on the same landmass.
            let global = self.best_reachable_settle_site(g, pid, uid, g.map.width + g.map.height);
            match (local, global) {
                (Some(local), Some(global)) if global.1 > local.1 + 4.0 => Some(global),
                (Some(local), _) => Some(local),
                (None, global) => global,
            }
            .map(|(target, _)| {
                self.settler_targets.insert(uid, target);
                target
            })
        });
        let Some(target) = target else {
            self.settler_targets.remove(&uid);
            return false;
        };
        if target == upos {
            self.settler_targets.remove(&uid);
            return g.apply(pid, &Action::FoundCity { unit: uid }).is_ok();
        }
        // A linked settler is the follower: the naval military unit is the
        // formation leader and must execute movement for both. Keep the
        // destination for that leader instead of treating the follower's
        // intentionally unavailable Move action as a failed route.
        if let Some(escort) = g.units[&uid].linked_to.filter(|peer| {
            g.units
                .get(peer)
                .is_some_and(|escort| g.rules.units[escort.kind].domain.as_deref() == Some("sea"))
        }) {
            if g.wdist(upos, target) == 1 {
                return g.apply(pid, &Action::UnlinkUnits { unit: escort }).is_ok();
            }
            return false;
        }
        let moved = self.settler_step_toward(g, pid, uid, target);
        if !moved {
            self.settler_targets.remove(&uid);
        }
        moved
    }

    /// The gates of the delegated governor's Settler step, shared with the
    /// steps that must yield to it (`campus_before_the_army_2`).
    pub(super) fn settler_gates(
        &self,
        g: &Game,
        pid: usize,
        city_pop: i32,
        n_cities: usize,
        settlers: usize,
    ) -> SettlerGates {
        let room = ((n_cities + settlers) as f64) < self.w.city_target;
        let stranded = self.stranded_settlers(g, pid);
        // ★★★★ ONE SETTLER AT A TIME IS THE PACE OF THE WHOLE EMPIRE. On the
        // live Civilization VI seat the cities of run civvis-20260815T210845Z
        // were founded at t2/19/45/58/78 and "a settler is already in flight"
        // was the refusal on t19, t42, t43 and t47 — a two-city empire with
        // pop to spare and land open, waiting on one walker. Under
        // `parallel_settlers` a second Settler may start once the empire
        // holds two cities and is still at least two short of its target;
        // the target stays the hard cap and every other gate below is
        // unchanged.
        // ★★★★ AND UNDER THE LAND GRAB THE PIPELINE WIDENS WITH THE
        // EMPIRE: two walkers from the first city, one more per three
        // cities, never more than the seats still short. See `land_grab`
        // and `AdvancedAi::settler_in_flight_allowed`, which opens the
        // same width for the strategic governor.
        let pipeline = self.settler_pipeline_width(g, n_cities, settlers);
        // ★★★★ A PARKED SETTLER HOLDS THE PIPELINE, IT DOES NOT OPEN IT.
        // `stranded-settler-discount` above subtracts a Settler idle
        // twelve turns so its replacement may start — and the replacement
        // refuses the same sites. See `settler_backlog_brake`.
        let v1_scope = self.settler_backlog_brake && n_cities >= Self::SETTLER_BACKLOG_MIN_CITIES;
        let parked = if v1_scope {
            self.parked_settlers(g, pid, Self::SETTLER_BACKLOG_IDLE_TURNS)
        } else {
            0
        };
        let parked_brake = v1_scope && parked > 0;
        let none_in_flight = !parked_brake
            && !self.delegated_wanderer_hold
            && settlers.saturating_sub(stranded) < pipeline;
        // ★★★★ THE HOST'S FLOOR, NOT THE GENOME'S. See `host_settler_pop`:
        // Civilization VI starts a Settler at population 2, and the live
        // genome's 2.456 held a food-poor capital at one city for forty
        // turns waiting for population 3.
        let settler_min_pop = if self.host_settler_pop || self.rapid_city_expansion_2 {
            self.w.settler_min_pop.min(HOST_SETTLER_MIN_POP)
        } else {
            self.w.settler_min_pop
        };
        let grown = (city_pop as f64) >= settler_min_pop;
        // ★★★★ THE LAND GRAB SETTLES UNTIL A SETTLER CAN NO LONGER
        // REPAY, not until the genome's turn. See `land_grab`.
        let in_window = (g.turn as f64) < self.w.settler_stop_turn
            || ((self.land_grab || self.rapid_city_expansion_2)
                && g.turn + g.standard_duration(LAND_GRAB_SETTLE_HORIZON) < g.max_turns);
        SettlerGates {
            room,
            stranded,
            pipeline,
            parked_brake,
            none_in_flight,
            grown,
            in_window,
        }
    }

    /// Whether the Settler step would train a Settler in this city now.
    /// Diagnostic only: when the empire has room for another city and the
    /// build order picked something other than a Settler for `cid`, journal
    /// the first Settler gate that refused it — the pipeline, the city's
    /// population, the expansion window, a practical site — or, when every
    /// gate admitted it, the earlier step that took the queue. One Detail line
    /// every `SETTLER_HOLD_JOURNAL_STRIDE` turns; it reads only, so no order
    /// changes. See `advanced/settler_admission_journal.rs` for the governor's
    /// twin.
    pub(super) fn journal_settler_hold(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        n_cities: usize,
        settlers: usize,
        picked: &Item,
    ) {
        if !g.turn.is_multiple_of(SETTLER_HOLD_JOURNAL_STRIDE)
            || !self.journal.wants(crate::reasoning::Level::Detail)
            || matches!(picked, Item::Unit { unit } if unit == "settler")
        {
            return;
        }
        let city = &g.cities[&cid];
        let gates = self.settler_gates(g, pid, city.pop, n_cities, settlers);
        if !gates.room {
            return;
        }
        let reason = if !gates.none_in_flight {
            if self.delegated_wanderer_hold {
                "a long-wandering Settler holds the delegated pipeline".to_string()
            } else if gates.parked_brake {
                "a parked Settler holds the pipeline".to_string()
            } else {
                format!(
                    "the Settler pipeline is full ({settlers} in flight of {})",
                    gates.pipeline
                )
            }
        } else if !gates.grown {
            format!("population {} is below the Settler floor", city.pop)
        } else if !gates.in_window {
            "the expansion window is closed".to_string()
        } else if !self.city_trains_settlers(g, pid, cid) {
            "the city cannot train a Settler".to_string()
        } else if !self.has_practical_settle_site(g, pid) {
            "no practical settle site".to_string()
        } else {
            format!(
                "outranked by {} earlier in the build order",
                Self::item_label(picked)
            )
        };
        think!(self.journal, Cities, Detail, "Settler held in {}", city.name;
               "{reason}; {n_cities} cities and {settlers} settler{} against a target of {:.1}",
               if settlers == 1 { "" } else { "s" }, self.w.city_target);
    }

    pub(crate) fn settler_due(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        n_cities: usize,
        settlers: usize,
    ) -> bool {
        let gates = self.settler_gates(g, pid, g.cities[&cid].pop, n_cities, settlers);
        gates.room
            && gates.none_in_flight
            && gates.grown
            && gates.in_window
            && self.city_trains_settlers(g, pid, cid)
            && self.has_practical_settle_site(g, pid)
    }

    /// Whether this city can train a Settler at all: the Settler step's last
    /// question, which it did not ask.
    ///
    /// Isolationism, a Dark Age card the deck picks once expansion looks
    /// complete, forbids training Settlers. The step went on answering
    /// "Settler", the board refused the order, and the governor does not ask
    /// twice, so the city built nothing. On the live Deity seat of run
    /// `civvis-20261222T183345Z` the card was in the deck from t95 to t118 and
    /// one city was idle for thirteen turns of it, with nineteen items on its
    /// menu. The steps that stand aside for a due Settler (Campus, Commercial
    /// Hub, Factory, Granary, Aqueduct, Trader) also waited, in every city, for
    /// one that could not come. The host's own menu refuses a Settler for
    /// other reasons too: 1,976 of 38,076 city-turns over 60 live games.
    pub(super) fn city_trains_settlers(&self, g: &Game, pid: usize, cid: u32) -> bool {
        !self.settler_due_asks_the_city
            || g.can_produce(
                pid,
                cid,
                &Item::Unit {
                    unit: crate::name!("settler"),
                },
            )
    }
}

#[cfg(test)]
mod due_tests;
