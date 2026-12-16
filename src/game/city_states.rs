//! City-states: envoys, suzerainty, levies, and what a city-state grants.
//!
//! A city-state's type and the bonuses its envoys and suzerain earn
//! (`cs_type`, `cs_bonus`, `envoy_yields`, the per-type yields and the
//! next envoy tier, the district-production and Kilwa type bonuses, unique
//! suzerain bonuses); counting envoys and finding the suzerain
//! (`envoys_at`, `suzerain_of`); sending envoys and where an envoy is worth
//! sending (`can_send_envoy`, `do_send_envoy`, `envoy_investment_options`,
//! Amani's terms); and levying a city-state's military (`levy_cost`,
//! `do_levy_military`, `process_levies`).
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! and `pub(crate)` methods are unchanged; the code is otherwise unchanged.

use std::cell::RefCell;
use std::sync::{Arc, OnceLock, Weak};

use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
struct EnvoyTierKey {
    rules_ptr: usize,
    pid: usize,
    player_ptr: usize,
    players_len: usize,
    pid_seat_epoch: u64,
    war_mask: u64,
    minor_alive_mask: u64,
    minors_seat_hash: u64,
    amani_turn: u32,
    amani_cities_gen: u64,
}

struct EnvoyTierEntry {
    key: EnvoyTierKey,
    rules_weak: Weak<crate::rules::Rules>,
    grid: crate::world::TileGridWeak,
    /// `[kind_idx][tier]` where `kind_idx` is:
    /// 0=scientific, 1=cultural, 2=religious, 3=militaristic, 4=industrial, 5=trade,
    /// and `tier` is `[envoys >= 1, envoys >= 3, envoys >= 6]`.
    tiers: [[u16; 3]; 6],
}

thread_local! {
    static ENVOY_TIER_TLS: RefCell<[Option<EnvoyTierEntry>; 16]> =
        const { RefCell::new([const { None }; 16]) };
}

#[inline]
fn envoy_yields_audit_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("CIVVIS_ENVOY_YIELDS_AUDIT")
            .ok()
            .is_some_and(|v| !v.is_empty() && v != "0")
    })
}

#[inline]
fn cs_kind_index(kind: &str) -> usize {
    match kind {
        "scientific" => 0,
        "cultural" => 1,
        "religious" => 2,
        "militaristic" => 3,
        "industrial" => 4,
        _ => 5,
    }
}

pub(crate) struct CachedCityStateTypes {
    by_name: crate::fast_map::FastMap<String, usize>,
}

impl CachedCityStateTypes {
    fn build(rules: &crate::rules::Rules) -> Self {
        let mut by_name = crate::fast_map::FastMap::default();
        by_name.reserve(rules.city_states.roster.len());
        for (idx, seat) in rules.city_states.roster.iter().enumerate() {
            // Preserve `Iterator::find` first-match semantics if a name repeats.
            by_name.entry(seat.name.clone()).or_insert(idx);
        }
        Self { by_name }
    }
}

impl Game {
    /// The shipped `MinorCivBonuses` type a city-state pays its 1/3/6 Envoy
    /// thresholds in. Every seat the roster names carries one; a name the
    /// roster does not know (a mod's own city-state) falls back to Trade,
    /// which is the only type whose bonus needs no matching building tier.
    pub fn cs_type<'a>(&'a self, civ: &str) -> &'a str {
        if Arc::strong_count(&self.rules) > 1 {
            let cache = self
                .rules
                .cs_type_cache
                .get_or_init(|| CachedCityStateTypes::build(&self.rules));
            return cache.by_name.get(civ).copied().map_or("trade", |idx| {
                self.rules.city_states.roster[idx].kind.as_str()
            });
        }
        self.rules
            .city_states
            .roster
            .iter()
            .find(|seat| seat.name == civ)
            .map_or("trade", |seat| seat.kind.as_str())
    }

    /// The seven `ADJUST_DISTRICT_PRODUCTION` rows every city-state carries:
    /// all of them construct Harbors 500% faster, and each type constructs
    /// its specialty district 500% faster.  These are city-state-owned
    /// modifiers, not Envoy bonuses a major civilization receives.
    pub(super) fn city_state_district_production_pct(&self, pid: usize, family: &str) -> f64 {
        let Some(player) = self
            .players
            .get(pid)
            .filter(|player| player.is_minor && !player.is_barbarian)
        else {
            return 0.0;
        };
        if family == "harbor" {
            return 500.0;
        }
        let specialty = match self.cs_type(&player.civ) {
            "scientific" => "campus",
            "cultural" => "theater_square",
            "religious" => "holy_site",
            "militaristic" => "encampment",
            "industrial" => "industrial_zone",
            "trade" => "commercial_hub",
            _ => return 0.0,
        };
        if family == specialty {
            500.0
        } else {
            0.0
        }
    }

    /// The bespoke Suzerain bonus key a city-state carries, if the engine
    /// implements one. A declared-but-unimplemented bonus reads as `None` so
    /// no code path can act on a bonus that does not exist yet.
    pub fn cs_bonus<'a>(&'a self, civ: &str) -> Option<&'a str> {
        self.city_state_type_and_bonus(civ).map(|(_, bonus)| bonus)
    }

    /// Both fields must come from the first matching row, even when a mod
    /// lists a city-state more than once.
    fn city_state_type_and_bonus(&self, civ: &str) -> Option<(&str, &str)> {
        let seat = self
            .rules
            .city_states
            .roster
            .iter()
            .find(|seat| seat.name == civ)
            .filter(|seat| seat.implemented)?;
        Some((&seat.kind, seat.bonus.as_deref()?))
    }

    fn envoy_tier_building_count(&self, city: &City, kind: &str, tier: i32) -> usize {
        if kind == "religious" && tier == 3 {
            return city
                .buildings
                .iter()
                .filter(|building| {
                    !city.pillaged_buildings.contains(*building)
                        && self.building_district_is_active(city, building)
                })
                .filter(|building| self.rules.buildings[building].worship_belief.is_some())
                .count();
        }
        let families: &[Name] = match (kind, tier) {
            ("scientific", 1) => &[crate::name!("library")],
            ("scientific", 2) => &[crate::name!("university")],
            ("scientific", 3) => &[crate::name!("research_lab")],
            ("cultural", 1) => &[crate::name!("amphitheater")],
            ("cultural", 2) => &[
                crate::name!("art_museum"),
                crate::name!("archaeological_museum"),
            ],
            ("cultural", 3) => &[crate::name!("broadcast_center")],
            ("religious", 1) => &[crate::name!("shrine")],
            ("religious", 2) => &[crate::name!("temple")],
            ("militaristic", 1) => &[crate::name!("barracks"), crate::name!("stable")],
            ("militaristic", 2) => &[crate::name!("armory")],
            ("militaristic", 3) => &[crate::name!("military_academy")],
            ("industrial", 1) => &[crate::name!("workshop")],
            ("industrial", 2) => &[crate::name!("factory")],
            ("industrial", 3) => &[
                crate::name!("coal_power_plant"),
                crate::name!("oil_power_plant"),
                crate::name!("nuclear_power_plant"),
            ],
            ("trade", 1) => &[crate::name!("market"), crate::name!("lighthouse")],
            ("trade", 2) => &[crate::name!("bank"), crate::name!("shipyard")],
            ("trade", 3) => &[crate::name!("stock_exchange"), crate::name!("seaport")],
            _ => &[],
        };
        families
            .iter()
            .filter(|family| self.city_has_active_building_family(city, **family))
            .count()
    }

    fn envoy_production_applies(kind: &str, item: Option<&Item>) -> bool {
        match kind {
            "militaristic" => matches!(item, Some(Item::Unit { .. } | Item::Formation { .. })),
            "industrial" => matches!(
                item,
                Some(Item::Building { .. } | Item::District { .. } | Item::Wonder { .. })
            ),
            _ => true,
        }
    }

    /// Each living city-state of which this player is Suzerain. Test the
    /// memoized Suzerain first so that a player with none skips all roster
    /// lookups (see `docs/SIMULATOR_PERFORMANCE.md`, 2026-11-15).
    fn suzerain_types(&self, pid: usize) -> impl Iterator<Item = &str> {
        self.players
            .iter()
            .filter(move |minor| {
                minor.alive
                    && minor.is_minor
                    && !minor.is_barbarian
                    && self.suzerain_of(minor.id) == Some(pid)
            })
            .map(|minor| self.cs_type(&minor.civ))
    }

    pub(super) fn suzerain_type_count(&self, pid: usize, kind: &str) -> usize {
        self.suzerain_types(pid).filter(|&ty| ty == kind).count()
    }

    /// [`Self::suzerain_type_count`] as it was written first, the type read
    /// before the Suzerain. Test-only: what the reordered count is compared
    /// against.
    #[cfg(test)]
    pub(super) fn suzerain_type_count_reading_the_type_first(
        &self,
        pid: usize,
        kind: &str,
    ) -> usize {
        self.players
            .iter()
            .filter(|minor| {
                minor.alive
                    && minor.is_minor
                    && !minor.is_barbarian
                    && self.cs_type(&minor.civ) == kind
                    && self.suzerain_of(minor.id) == Some(pid)
            })
            .count()
    }

    /// Kilwa grants 15% in its own city for one Suzerain of a type and a
    /// further empire-wide 15% once the civilization controls two of that
    /// same type. Production types retain their unit versus infrastructure
    /// restrictions through the caller.
    pub(super) fn kilwa_type_bonus_pct(&self, pid: usize, city: &City, kind: &str) -> f64 {
        let count = self.suzerain_type_count(pid, kind);
        if count == 0 {
            return 0.0;
        }
        let local = self.kilwa_city_pct(city);
        let empire = if count >= 2 {
            self.empire_wonder_effect(pid, crate::name!("suzerain_type_empire_bonus_pct"))
        } else {
            0.0
        };
        local + empire
    }

    fn kilwa_city_pct(&self, city: &City) -> f64 {
        if city.wonders.contains_key(&crate::name!("kilwa_kisiwani")) {
            self.rules.wonders["kilwa_kisiwani"]
                .effects
                .get("suzerain_type_city_bonus_pct")
                .copied()
                .unwrap_or(0.0)
        } else {
            0.0
        }
    }

    /// Most cities have neither modifier. When one does apply, count the
    /// four yield types in one walk. Item production still asks separately
    /// for just its own category in `kilwa_type_bonus_pct`.
    pub(super) fn add_kilwa_yield_pct(&self, city: &City, pct: &mut Yields) {
        let local = self.kilwa_city_pct(city);
        let empire =
            self.empire_wonder_effect(city.owner, crate::name!("suzerain_type_empire_bonus_pct"));
        if local == 0.0 && empire == 0.0 {
            return;
        }
        let (mut science, mut culture, mut trade, mut religious) = (0, 0, 0, 0);
        for kind in self.suzerain_types(city.owner) {
            match kind {
                "scientific" => science += 1,
                "cultural" => culture += 1,
                "trade" => trade += 1,
                "religious" => religious += 1,
                _ => {}
            }
        }
        let bonus = |n| match n {
            0 => 0.0,
            1 => local,
            _ => local + empire,
        };
        pct.science += bonus(science);
        pct.culture += bonus(culture);
        pct.gold += bonus(trade);
        pct.faith += bonus(religious);
    }

    #[inline]
    pub(super) fn raw_envoys_at(&self, pid: usize, minor: usize) -> i64 {
        let envoys = &self.players[pid].envoys;
        if envoys.is_empty() {
            return 0;
        }
        envoys
            .iter()
            .find(|(m, _)| *m == minor)
            .map(|(_, n)| *n)
            .unwrap_or(0)
    }

    /// Effective city-state representation includes an established Amani.
    /// Messenger contributes two Envoys and Puppeteer doubles the complete
    /// effective delegation, while the stored envoy balance remains unchanged.
    #[inline]
    pub fn envoys_at(&self, pid: usize, minor: usize) -> i64 {
        let raw = self.raw_envoys_at(pid, minor);
        if self.players[pid].governor_roster.is_empty() {
            return raw;
        }
        let (messenger, multiplier) = self.amani_envoy_terms(pid, minor);
        if messenger == 0.0 && multiplier == 1.0 {
            return raw;
        }
        ((raw as f64 + messenger) * multiplier).round() as i64
    }

    /// What an established Amani adds to `pid`'s delegation at `minor`, as
    /// `(messenger, multiplier)` with `envoys_at = round((raw + messenger) *
    /// multiplier)`; `(0.0, 1.0)` when she is not established in one of that
    /// city-state's cities. Public to the crate so a mirrored board can store
    /// the host's count NET of these terms — the host's `GetTokensReceived`
    /// already includes her, and storing it raw counted her twice.
    pub(crate) fn amani_envoy_terms(&self, pid: usize, minor: usize) -> (f64, f64) {
        let none = (0.0, 1.0);
        let roster = &self.players[pid].governor_roster;
        if roster.is_empty() {
            return none;
        }
        let amani = crate::name!("amani");
        if roster
            .get_interned(amani)
            .is_none_or(|s| s.city.is_none() || self.turn < s.disabled_until)
        {
            return none;
        }
        let Some(city) = self.established_governor_city(pid, amani) else {
            return none;
        };
        if self.cities.get(&city).map(|c| c.owner) != Some(minor) {
            return none;
        }
        let messenger = self.governor_effect(pid, city, crate::name!("city_state_envoys"));
        let multiplier = self
            .governor_effect(pid, city, crate::name!("city_state_envoys_multiplier"))
            .max(1.0);
        (messenger, multiplier)
    }

    /// Suzerain: at least 3 envoys and strictly more than every other major.
    ///
    /// Answers directly from the flat per-minor `suzerain_stable` table keyed
    /// by `(players.epoch_beyond_sight(), cities.generation(), turn)`, so unit
    /// moves (`sight_mut`) never invalidate it and hits avoid a `FastMap` hash
    /// or `BTreeMap` walk.
    #[inline]
    pub fn suzerain_of(&self, minor: usize) -> Option<usize> {
        let stamp: SuzerainStamp = (
            self.players.epoch_beyond_sight(),
            self.cities.generation(),
            self.turn,
        );
        {
            let stable = self.query_memo.suzerain_stable.borrow();
            if let Some((held, answers)) = stable.as_ref() {
                if *held == stamp {
                    if let Some(&Some(suzerain)) = answers.get(minor) {
                        return suzerain;
                    }
                }
            }
        }
        self.suzerain_of_miss(minor, stamp)
    }

    #[cold]
    #[inline(never)]
    fn suzerain_of_miss(&self, minor: usize, stamp: SuzerainStamp) -> Option<usize> {
        let n_players = self.players.len();
        if n_players <= 32 && minor < n_players {
            const NONE_PID: u8 = 0xFF;
            const TIED_PID: u8 = 0xFE;
            let mut best_n = [2i64; 32];
            let mut best_pid = [NONE_PID; 32];
            let amani = crate::name!("amani");
            let cs_envoys = crate::name!("city_state_envoys");
            let cs_mult = crate::name!("city_state_envoys_multiplier");
            for p in self.players.iter() {
                if p.is_minor
                    || !p.alive
                    || p.id >= 32
                    || (p.envoys.is_empty() && p.governor_roster.is_empty())
                {
                    continue;
                }
                let amani_target = if !p.governor_roster.is_empty()
                    && p.governor_roster
                        .get_interned(amani)
                        .is_some_and(|s| s.city.is_some() && self.turn >= s.disabled_until)
                {
                    self.established_governor_city(p.id, amani)
                        .and_then(|cid| self.cities.get(&cid).map(|c| (cid, c.owner)))
                } else {
                    None
                };
                let mut seen_mask: u32 = 0;
                if let Some((cid, m)) = amani_target {
                    if m < n_players {
                        seen_mask |= 1u32 << m;
                        let raw = self.raw_envoys_at(p.id, m);
                        let messenger = self.governor_effect(p.id, cid, cs_envoys);
                        let multiplier = self.governor_effect(p.id, cid, cs_mult).max(1.0);
                        let n = if messenger == 0.0 && multiplier == 1.0 {
                            raw
                        } else {
                            ((raw as f64 + messenger) * multiplier).round() as i64
                        };
                        if n > best_n[m] {
                            best_n[m] = n;
                            best_pid[m] = p.id as u8;
                        } else if n == best_n[m] && best_pid[m] != NONE_PID {
                            best_pid[m] = TIED_PID;
                        }
                    }
                }
                for &(m, count) in &p.envoys {
                    if m >= n_players {
                        continue;
                    }
                    let bit = 1u32 << m;
                    if (seen_mask & bit) != 0 {
                        continue;
                    }
                    seen_mask |= bit;
                    if count < best_n[m] {
                        continue;
                    }
                    if count > best_n[m] {
                        best_n[m] = count;
                        best_pid[m] = p.id as u8;
                    } else if best_pid[m] != NONE_PID {
                        best_pid[m] = TIED_PID;
                    }
                }
            }
            let decode = |slot: u8| -> Option<usize> {
                if slot < 32 {
                    Some(slot as usize)
                } else {
                    None
                }
            };
            let suzerain = decode(best_pid[minor]);
            let mut stable = self.query_memo.suzerain_stable.borrow_mut();
            match stable.as_mut() {
                Some((held, answers)) => {
                    *held = stamp;
                    if answers.len() < n_players {
                        answers.resize(n_players, None);
                    }
                    for (slot, &pid) in answers.iter_mut().zip(best_pid[..n_players].iter()) {
                        *slot = Some(decode(pid));
                    }
                    for slot in answers.iter_mut().skip(n_players) {
                        *slot = None;
                    }
                }
                None => {
                    let mut answers = Vec::with_capacity(n_players);
                    for &pid in &best_pid[..n_players] {
                        answers.push(Some(decode(pid)));
                    }
                    *stable = Some((stamp, answers));
                }
            }
            return suzerain;
        }
        let suzerain = self.suzerain_of_uncached(minor);
        let mut stable = self.query_memo.suzerain_stable.borrow_mut();
        match stable.as_mut() {
            Some((held, answers)) if *held == stamp => {
                if answers.len() <= minor {
                    answers.resize(minor + 1, None);
                }
                answers[minor] = Some(suzerain);
            }
            Some((held, answers)) => {
                *held = stamp;
                let needed = self.players.len().max(minor + 1);
                answers.fill(None);
                if answers.len() < needed {
                    answers.resize(needed, None);
                }
                answers[minor] = Some(suzerain);
            }
            None => {
                let mut answers = vec![None; self.players.len().max(minor + 1)];
                answers[minor] = Some(suzerain);
                *stable = Some((stamp, answers));
            }
        }
        suzerain
    }

    pub(super) fn suzerain_of_uncached(&self, minor: usize) -> Option<usize> {
        let amani = crate::name!("amani");
        let mut best_n: i64 = 2;
        let mut best_pid: Option<usize> = None;
        let mut tied = false;
        for p in self.players.iter() {
            if p.is_minor || !p.alive {
                continue;
            }
            let has_amani = !p.governor_roster.is_empty()
                && p.governor_roster
                    .get_interned(amani)
                    .is_some_and(|s| s.city.is_some() && self.turn >= s.disabled_until);
            if !has_amani && p.envoys.is_empty() {
                continue;
            }
            let n = if has_amani {
                self.envoys_at(p.id, minor)
            } else {
                p.envoys
                    .iter()
                    .find(|&&(m, _)| m == minor)
                    .map_or(0, |&(_, count)| count)
            };
            if n < best_n {
                continue;
            }
            if n > best_n {
                best_n = n;
                best_pid = Some(p.id);
                tied = false;
            } else if best_pid.is_some() {
                tied = true;
            }
        }
        if tied {
            None
        } else {
            best_pid
        }
    }

    /// An empire's cities ask after many more unique bonuses than there
    /// are city-states playing. In a read-only query, scan the seats once
    /// to rule out names that cannot be present. Names can share a bit,
    /// so a hit always goes through the exact name and eligibility checks.
    #[inline]
    fn may_have_city_state(&self, name: &str) -> bool {
        let mask = |name: &str| -> u64 {
            let bytes = name.as_bytes();
            let first = u32::from(bytes.first().copied().unwrap_or_default());
            let last = u32::from(bytes.last().copied().unwrap_or_default());
            let mid = u32::from(bytes.get(bytes.len() >> 1).copied().unwrap_or_default());
            let len = bytes.len() as u32;
            let h1 = first.wrapping_mul(31) ^ last ^ len;
            let h2 = mid.wrapping_mul(17) ^ first.wrapping_add(len.wrapping_mul(7));
            (1_u64.wrapping_shl(h1)) | (1_u64.wrapping_shl(h2))
        };
        let held = &self.query_memo.city_state_names;
        let names = match held.get() {
            Some(names) => names,
            None => {
                // Always reuse the epoch-validated bloom mask across memo scopes
                // while keeping `city_state_names` populated inside a memo.
                let epoch = self.players.epoch_beyond_sight();
                let bits = match self.query_memo.city_state_names_stable.get() {
                    Some((held_epoch, bits)) if held_epoch == epoch => bits,
                    _ => {
                        let bits = self
                            .players
                            .iter()
                            .filter(|seat| seat.alive && seat.is_minor && !seat.is_barbarian)
                            .fold(0, |bits, seat| bits | mask(&seat.civ));
                        self.query_memo
                            .city_state_names_stable
                            .set(Some((epoch, bits)));
                        bits
                    }
                };
                if self.query_memo.yields.borrow().is_some() {
                    held.set(Some(bits));
                }
                bits
            }
        };
        let bits = mask(name);
        (names & bits) == bits
    }

    /// A civilization receives a city-state's unique bonus either by being
    /// its direct Suzerain or through a Level 3 Economic Alliance with that
    /// direct Suzerain. Sharing is deliberately non-transitive: a partner's
    /// own Economic Alliance cannot relay the bonus through a third empire.
    pub(super) fn grants_city_state_unique_bonus(&self, pid: usize, city_state: &str) -> bool {
        if !self.may_have_city_state(city_state) {
            return false;
        }
        // Check suzerainty (and any Level-3 Economic Alliance relay) before
        // scanning the city-state roster table or Congress resolutions: even
        // when a named city-state is in the game, most seats are not its
        // Suzerain.
        let Some(player) = self.players.get(pid) else {
            return false;
        };
        let has_alliances = !player.alliances.is_empty();
        if !has_alliances {
            if player.is_minor || !player.alive {
                return false;
            }
            let amani_est = !player.governor_roster.is_empty()
                && player
                    .governor_roster
                    .get_interned(crate::name!("amani"))
                    .is_some_and(|s| s.city.is_some() && self.turn >= s.disabled_until);
            if !amani_est && !player.envoys.iter().any(|&(_, n)| n >= 3) {
                return false;
            }
        }
        let mut economic_partner: Option<Option<usize>> = None;
        let mut suzerain_matched = false;
        for minor in &self.players {
            if !minor.is_minor || !minor.alive || minor.is_barbarian || minor.civ != city_state {
                continue;
            }
            if !has_alliances && self.envoys_at(pid, minor.id) < 3 {
                continue;
            }
            let suzerain = self.suzerain_of(minor.id);
            if suzerain == Some(pid) {
                suzerain_matched = true;
                break;
            }
            if has_alliances && suzerain.is_some() {
                let partner = *economic_partner
                    .get_or_insert_with(|| self.alliance_partner(pid, "economic", 3));
                if partner.is_some() && suzerain == partner {
                    suzerain_matched = true;
                    break;
                }
            }
        }
        if !suzerain_matched {
            return false;
        }
        let Some((kind, _)) = self.city_state_type_and_bonus(city_state) else {
            return false;
        };
        self.active_congress_effects.is_empty()
            || !self.congress_effect_active("sovereignty", "B", kind)
    }

    /// Whether this civilization can currently send one of its Envoys to a
    /// city-state. Contact is part of legality, not merely presentation: an
    /// unmet city-state's identity and influence table are hidden information.
    pub(crate) fn can_send_envoy(&self, pid: usize, minor: usize) -> bool {
        self.players
            .get(pid)
            .is_some_and(|player| player.envoys_free > 0)
            && self
                .players
                .get(minor)
                .is_some_and(|player| player.is_minor && !player.is_barbarian && player.alive)
            && self.has_met(pid, minor)
            && self
                .host_envoy_permissions
                .get(&(pid, minor))
                .filter(|(observed, _)| *observed == self.turn)
                .map(|(_, allowed)| *allowed)
                .unwrap_or_else(|| !self.is_at_war(pid, minor))
    }

    pub(super) fn do_send_envoy(&mut self, pid: usize, minor: usize) -> Result<(), String> {
        if self
            .players
            .get(pid)
            .is_none_or(|player| player.envoys_free <= 0)
        {
            return Err("no envoys to send".into());
        }
        if !self.can_send_envoy(pid, minor) {
            return Err("invalid city-state".into());
        }
        let old_suzerain = self.suzerain_of_uncached(minor);
        let canceled_levy = old_suzerain.is_some_and(|owner| {
            owner != pid
                && self
                    .units
                    .values()
                    .any(|unit| unit.levied_from == Some(minor))
        });
        // Diplomatic League reacts to the first envoy actually sent; Amani's
        // virtual Envoys do not consume that one-time trigger.
        let existing = self.raw_envoys_at(pid, minor);
        let first_bonus = if existing == 0 {
            self.policy_effect(pid, crate::name!("first_envoy_bonus")) as i64
        } else {
            0
        };
        let different_government_bonus = self
            .suzerain_of_uncached(minor)
            .filter(|leader| *leader != pid)
            .filter(|leader| self.players[*leader].government != self.players[pid].government)
            .map(|_| {
                self.policy_effect(pid, crate::name!("different_government_envoy_bonus")) as i64
            })
            .unwrap_or(0);
        // Tamar: `ADJUST_DUPLICATE_INFLUENCE_TOKEN_WHEN_SAME_RELIGION` 1. An
        // Envoy counts double at a city-state following your religion.
        let same_religion_bonus = self.players[pid]
            .religion
            .as_deref()
            .filter(|religion| {
                self.player_city_ids(minor)
                    .first()
                    .is_some_and(|city| self.city_religion(&self.cities[city]) == Some(*religion))
            })
            .map(|_| self.civ_effect(pid, crate::name!("same_religion_envoy_bonus")) as i64)
            .unwrap_or(0);
        let amount = 1 + first_bonus + different_government_bonus + same_religion_bonus;
        let papal_religion = self.players[pid].religion.clone();
        let papal_pressure = papal_religion
            .as_deref()
            .map(|religion| {
                self.religion_belief_effect(religion, crate::name!("envoy_religious_pressure"))
            })
            .unwrap_or(0.0);
        let p = &mut self.players[pid];
        p.envoys_free -= 1;
        match p.envoys.iter_mut().find(|(m, _)| *m == minor) {
            Some(e) => e.1 += amount,
            None => p.envoys.push((minor, amount)),
        }
        if papal_pressure > 0.0 {
            if let Some(city) = self.player_city_ids(minor).first().copied() {
                if let Some(religion) = papal_religion {
                    *self
                        .cities
                        .get_mut(&city)
                        .unwrap()
                        .pressure
                        .entry(religion)
                        .or_insert(0.0) += papal_pressure;
                }
            }
        }
        // Actual final-patch behavior is narrower than the Civilopedia's
        // summary: the first manually sent Envoy and sends that merely tie the
        // lead do not grow borders. Policy, quest, Governor, and other free
        // Envoys also never add extra tiles. A later deliberate send grows one
        // tile when it leaves this civilization as the unique influence lead.
        let leads = self.envoys_at(pid, minor)
            > self
                .players
                .iter()
                .filter(|player| !player.is_minor && !player.is_barbarian && player.id != pid)
                .map(|player| self.envoys_at(player.id, minor))
                .max()
                .unwrap_or(0);
        if existing > 0 && leads {
            if let Some(city) = self.player_city_ids(minor).first().copied() {
                self.expand_borders(city);
            }
        }
        let new_suzerain = self.suzerain_of_uncached(minor);
        if new_suzerain == Some(pid) && old_suzerain != Some(pid) {
            self.first_historic_moment(
                pid,
                &format!("first_suzerain:{minor}"),
                None,
                Some("MOMENT_PLAYER_GAVE_ENVOY_BECAME_SUZERAIN_FIRST_IN_WORLD"),
            );
            if canceled_levy {
                self.add_historic_moment(pid, "MOMENT_PLAYER_GAVE_ENVOY_CANCELED_LEVY");
            }
            if old_suzerain.is_some_and(|owner| self.is_at_war(pid, owner)) {
                self.add_historic_moment(
                    pid,
                    "MOMENT_PLAYER_GAVE_ENVOY_CANCELED_SUZERAIN_DURING_WAR",
                );
            }
        }
        Ok(())
    }

    /// Gold required to control all currently available military units of a
    /// city-state for the standard 30-turn levy. Civ VI prices a levy at the
    /// units' combined Production costs; Foreign Ministry halves that price.
    pub fn levy_cost(&self, pid: usize, minor: usize) -> Option<f64> {
        if !self
            .players
            .get(minor)
            .is_some_and(|player| player.is_minor && !player.is_barbarian && player.alive)
            || self.suzerain_of(minor) != Some(pid)
            || self.is_at_war(pid, minor)
        {
            return None;
        }
        let units: Vec<&Unit> = self
            .units
            .values()
            .filter(|unit| unit.owner == minor && unit.levied_from.is_none())
            .filter(|unit| self.rules.units[unit.kind].class == "military")
            .collect();
        if units.is_empty() {
            return None;
        }
        // `LEVY_MILITARY_PERCENT_OF_UNIT_PURCHASE_COST` is 25 of a purchase
        // price of four times the unit's cost, which is that cost at this
        // game's speed.
        let base = units
            .iter()
            .map(|unit| self.item_cost_for(minor, &Item::Unit { unit: unit.kind }))
            .sum::<f64>();
        let discount = self.empire_building_sum(pid, |building| {
            building
                .effects
                .get("levy_discount_pct")
                .copied()
                .unwrap_or(0.0)
        }) + self.civ_effect(pid, crate::name!("levy_discount_pct"));
        Some(base * (1.0 - discount / 100.0).max(0.0))
    }

    pub(super) fn do_levy_military(&mut self, pid: usize, minor: usize) -> Result<(), String> {
        let cost = self
            .levy_cost(pid, minor)
            .ok_or_else(|| "city-state military cannot be levied".to_string())?;
        if self.players[pid].gold + f64::EPSILON < cost {
            return Err("not enough gold to levy this military".into());
        }
        let units: Vec<u32> = self
            .units
            .values()
            .filter(|unit| unit.owner == minor && unit.levied_from.is_none())
            .filter(|unit| self.rules.units[unit.kind].class == "military")
            .map(|unit| unit.id)
            .collect();
        self.players[pid].gold -= cost;
        let levied_until = self.turn + self.standard_duration(STANDARD_DEAL_TURNS);
        for unit_id in units {
            self.transfer_unit_owner(unit_id, pid);
            let unit = self.units.get_mut(&unit_id).unwrap();
            unit.levied_from = Some(minor);
            unit.levied_until = levied_until;
            unit.moves_left = 0.0;
            unit.acted = true;
        }
        let near_enemy = self.player_city_ids(minor).into_iter().any(|city_id| {
            let city = &self.cities[&city_id];
            self.cities.values().any(|enemy| {
                enemy.owner != pid
                    && self.players[enemy.owner].alive
                    && !self.players[enemy.owner].is_minor
                    && !self.players[enemy.owner].is_barbarian
                    && self.is_at_war(pid, enemy.owner)
                    && self.wdist(city.pos, enemy.pos) <= 6
            })
        });
        self.add_historic_moment(
            pid,
            if near_enemy {
                "MOMENT_PLAYER_LEVIED_MILITARY_NEAR_ENEMY_CITY"
            } else {
                "MOMENT_PLAYER_LEVIED_MILITARY"
            },
        );
        Ok(())
    }

    pub(super) fn process_levies(&mut self, pid: usize) {
        let expired: Vec<(u32, usize)> = self
            .units
            .values()
            .filter(|unit| unit.owner == pid)
            .filter_map(|unit| unit.levied_from.map(|minor| (unit, minor)))
            .filter(|(unit, minor)| {
                self.turn >= unit.levied_until
                    || self.suzerain_of(*minor) != Some(pid)
                    || self.is_at_war(pid, *minor)
            })
            .map(|(unit, minor)| (unit.id, minor))
            .collect();
        for (unit_id, minor) in expired {
            // A levy outlives the city-state that raised it: the unit belongs
            // to the Suzerain while it serves, so elimination -- which disbands
            // that civilization's army -- never sees it. Handing it back to a
            // player who no longer exists strands it on the map, because
            // nobody takes turns for the dead: it would hold its tile and its
            // zone of control for the rest of the game. The rest of the
            // city-state's army went with the city-state, and so does this.
            if !self.players[minor].alive {
                self.remove_unit(unit_id);
                continue;
            }
            self.transfer_unit_owner(unit_id, minor);
            let (class, current_pos) = {
                let unit = self.units.get_mut(&unit_id).unwrap();
                unit.levied_from = None;
                unit.levied_until = 0;
                unit.moves_left = 0.0;
                unit.acted = true;
                (self.rules.units[unit.kind].class.clone(), unit.pos)
            };
            let occupied = self.unit_ids_at(current_pos).iter().any(|other| {
                *other != unit_id
                    && self.units[other].owner == minor
                    && self.rules.units[self.units[other].kind].class == class
            });
            if occupied {
                // Look outward from where the operative actually stands before
                // falling back to the city-state's first city: a levy can
                // expire far from home, and searching only around that city
                // can miss every reachable tile near the unit.
                let origin = self
                    .player_city_ids(minor)
                    .first()
                    .map(|city| self.cities[city].pos)
                    .unwrap_or(current_pos);
                let mut candidates = self.wdisk(current_pos, 4);
                candidates.extend(self.wdisk(origin, 4));
                candidates.dedup();
                let free = candidates.into_iter().find(|position| {
                    self.unit_can_traverse(unit_id, *position)
                        && !self.unit_ids_at(*position).iter().any(|other| {
                            self.units[other].owner == minor
                                && self.rules.units[self.units[other].kind].class == class
                        })
                });
                match free {
                    Some(position) => self.relocate(unit_id, position),
                    // One unit of a class per tile is an invariant the rest of
                    // the engine relies on -- zone of control, combat and
                    // stacking all assume it. A returning levy with nowhere
                    // legal to stand used to simply stay where it was, leaving
                    // two of the same class on one tile for the rest of the
                    // match (seen in a finished game: two Coursers of Valletta
                    // sharing its own city centre). A unit that cannot be
                    // placed does not exist, which is what `place_new_unit`
                    // already decides for the same situation.
                    None => self.remove_unit(unit_id),
                }
            }
        }
    }

    /// Final-patch city-state type bonuses: the 1/3/6 thresholds grant
    /// +1/+2/+3 in the Capital or tier-1/2/3 matching buildings, with the
    /// latter two tiers also applying in the Consulate/Chancery. Trade
    /// city-states grant twice those Gold amounts. Militaristic and Industrial
    /// Production only applies to their respective queue categories.
    pub(super) fn envoy_type_yields_for_count(&self, city: &City, kind: &str, n: i64) -> Yields {
        if n <= 0 || !Self::envoy_production_applies(kind, city.queue.first()) {
            return Yields::default();
        }
        let scale = if kind == "trade" { 2.0 } else { 1.0 };
        let mut amount = 0.0;
        if n >= 1 {
            if self.city_has_palace(city) {
                amount += scale;
            }
            amount += scale * self.envoy_tier_building_count(city, kind, 1) as f64;
        }
        if n >= 3 {
            amount += 2.0 * scale * self.envoy_tier_building_count(city, kind, 2) as f64;
            if self.city_has_active_building_family(city, crate::name!("consulate")) {
                amount += 2.0 * scale;
            }
        }
        if n >= 6 {
            amount += 3.0 * scale * self.envoy_tier_building_count(city, kind, 3) as f64;
            if self.city_has_active_building_family(city, crate::name!("chancery")) {
                amount += 3.0 * scale;
            }
        }
        let mut yields = Yields::default();
        match kind {
            "scientific" => yields.science = amount,
            "cultural" => yields.culture = amount,
            "religious" => yields.faith = amount,
            "militaristic" | "industrial" => yields.production = amount,
            _ => yields.gold = amount,
        }
        yields
    }

    /// Return the number of additional Envoys and the empire-wide yield gain
    /// at the next type-bonus threshold. This gives strategic AI an exact
    /// marginal value for the civilization's active buildings and queues.
    pub(crate) fn next_envoy_type_bonus(&self, pid: usize, minor: usize) -> Option<(i64, Yields)> {
        let state = self
            .players
            .get(minor)
            .filter(|state| state.alive && state.is_minor && !state.is_barbarian)?;
        let current = self.envoys_at(pid, minor);
        let threshold = [1, 3, 6]
            .into_iter()
            .find(|threshold| *threshold > current)?;
        let kind = self.cs_type(&state.civ);
        let mut gain = Yields::default();
        for city in self.cities.values().filter(|city| city.owner == pid) {
            let before = self.envoy_type_yields_for_count(city, kind, current);
            let mut after = self.envoy_type_yields_for_count(city, kind, threshold);
            after.food -= before.food;
            after.production -= before.production;
            after.gold -= before.gold;
            after.science -= before.science;
            after.culture -= before.culture;
            after.faith -= before.faith;
            gain.add(after);
        }
        Some((threshold - current, gain))
    }

    /// Affordable envoy packages, priced with the same active buildings as
    /// turn income. Each row is (placements, effective delegation, yield gain).
    /// Stop at the last paying tier or a one-envoy suzerainty defense margin.
    pub(crate) fn envoy_investment_options(
        &self,
        pid: usize,
        minor: usize,
    ) -> Vec<(i64, i64, Yields)> {
        self.envoy_investment_options_within(pid, minor, self.players[pid].envoys_free)
    }

    /// `envoy_investment_options` for a pool of `pool` Envoys instead of the
    /// one on hand: the packages a saving seat is waiting to afford
    /// (`saved-envoys-work-the-takeover`).
    pub(crate) fn envoy_investment_options_within(
        &self,
        pid: usize,
        minor: usize,
        pool: i64,
    ) -> Vec<(i64, i64, Yields)> {
        if !self.can_send_envoy(pid, minor) {
            return Vec::new();
        }
        let current = self.envoys_at(pid, minor);
        let rival = self
            .players
            .iter()
            .filter(|p| !p.is_minor && !p.is_barbarian && p.id != pid)
            .map(|p| self.envoys_at(p.id, minor))
            .max()
            .unwrap_or(0);
        let capture = 3.max(rival + 1);
        let defend = self.suzerain_of(minor) == Some(pid) && current == rival + 1;
        let target = 6.max(if defend { current + 1 } else { capture });
        let kind = self.cs_type(&self.players[minor].civ);
        let (messenger, multiplier) = self.amani_envoy_terms(pid, minor);
        let foreign_government = self
            .suzerain_of(minor)
            .filter(|leader| *leader != pid)
            .is_some_and(|leader| self.players[leader].government != self.players[pid].government);
        let mut raw = self.raw_envoys_at(pid, minor);
        let mut previous = current;
        let mut options = Vec::new();
        for spent in 1..=pool.min((target - current).max(0)) {
            // Match do_send_envoy: the first *raw* placement gets League;
            // Containment stops when we tie or displace the foreign Suzerain.
            let first = if raw == 0 {
                self.policy_effect(pid, crate::name!("first_envoy_bonus")) as i64
            } else {
                0
            };
            let foreign = if foreign_government && previous < rival {
                self.policy_effect(pid, crate::name!("different_government_envoy_bonus")) as i64
            } else {
                0
            };
            raw += 1 + first + foreign;
            let count = ((raw as f64 + messenger) * multiplier).round() as i64;
            let pays = [1, 3, 6]
                .into_iter()
                .any(|tier| previous < tier && count >= tier);
            let captures = previous < capture && count >= capture;
            if pays || captures || (defend && spent == 1) {
                let mut gain = Yields::default();
                for city in self.cities.values().filter(|city| city.owner == pid) {
                    let before = self.envoy_type_yields_for_count(city, kind, current);
                    let mut after = self.envoy_type_yields_for_count(city, kind, count);
                    after.food -= before.food;
                    after.production -= before.production;
                    after.gold -= before.gold;
                    after.science -= before.science;
                    after.culture -= before.culture;
                    after.faith -= before.faith;
                    gain.add(after);
                }
                options.push((spent, count, gain));
            }
            previous = count;
            if count >= target {
                break;
            }
        }
        options
    }

    #[inline]
    fn envoy_building_bit(name: Name) -> u32 {
        static TABLE: OnceLock<Vec<u32>> = OnceLock::new();
        let table = TABLE.get_or_init(|| {
            let entries: [(Name, u32); 26] = [
                (crate::name!("library"), 1 << 0),
                (crate::name!("university"), 1 << 1),
                (crate::name!("research_lab"), 1 << 2),
                (crate::name!("amphitheater"), 1 << 3),
                (crate::name!("art_museum"), 1 << 4),
                (crate::name!("archaeological_museum"), 1 << 5),
                (crate::name!("broadcast_center"), 1 << 6),
                (crate::name!("shrine"), 1 << 7),
                (crate::name!("temple"), 1 << 8),
                (crate::name!("barracks"), 1 << 9),
                (crate::name!("stable"), 1 << 10),
                (crate::name!("armory"), 1 << 11),
                (crate::name!("military_academy"), 1 << 12),
                (crate::name!("workshop"), 1 << 13),
                (crate::name!("factory"), 1 << 14),
                (crate::name!("coal_power_plant"), 1 << 15),
                (crate::name!("oil_power_plant"), 1 << 16),
                (crate::name!("nuclear_power_plant"), 1 << 17),
                (crate::name!("market"), 1 << 18),
                (crate::name!("lighthouse"), 1 << 19),
                (crate::name!("bank"), 1 << 20),
                (crate::name!("shipyard"), 1 << 21),
                (crate::name!("stock_exchange"), 1 << 22),
                (crate::name!("seaport"), 1 << 23),
                (crate::name!("consulate"), 1 << 24),
                (crate::name!("chancery"), 1 << 25),
            ];
            let max_id = entries
                .iter()
                .map(|(n, _)| n.id() as usize)
                .max()
                .unwrap_or(0);
            let mut bits = vec![0u32; max_id + 1];
            for (n, bit) in entries {
                bits[n.id() as usize] = bit;
            }
            bits
        });
        table.get(name.id() as usize).copied().unwrap_or(0)
    }

    /// Tally the active envoy-paying buildings in `city` once so `envoy_yields`
    /// does not re-scan `city.buildings` and `city.districts` for every
    /// city-state delegation.
    fn envoy_city_building_profile(&self, city: &City) -> (u32, usize) {
        let mut mask = 0u32;
        let mut worship = 0usize;
        let has_pillaged = !city.pillaged_buildings.is_empty();
        for &building in &city.buildings {
            if has_pillaged && city.pillaged_buildings.contains(&building) {
                continue;
            }
            let spec = self.rules.buildings.get_interned(building);
            let mut bit = Self::envoy_building_bit(building);
            let mut is_worship = false;
            if let Some(spec) = spec {
                if let Some(replaces) = spec.replaces {
                    bit |= Self::envoy_building_bit(replaces);
                }
                is_worship = spec.worship_belief.is_some();
            }
            if bit == 0 && !is_worship {
                continue;
            }
            if !self.building_district_is_active(city, building) {
                continue;
            }
            mask |= bit;
            if is_worship {
                worship += 1;
            }
        }
        (mask, worship)
    }

    #[cfg(test)]
    pub(super) fn envoy_yields(&self, pid: usize, city: &City) -> Yields {
        self.envoy_yields_with_palace(pid, city, self.city_has_palace(city))
    }

    fn envoy_yields_from_tiers(
        tiers: &[[u16; 3]; 6],
        has_palace: bool,
        mask: u32,
        worship: usize,
        mil_applies: bool,
        ind_applies: bool,
    ) -> Yields {
        const CONSULATE_BIT: u32 = 1 << 24;
        const CHANCERY_BIT: u32 = 1 << 25;
        let has_consulate = usize::from((mask & CONSULATE_BIT) != 0);
        let has_chancery = usize::from((mask & CHANCERY_BIT) != 0);
        let palace = usize::from(has_palace);
        let kind_total = |k: usize, t1_bits: u32, t2_bits: u32, t3_count: usize| -> f64 {
            let [c1, c3, c6] = tiers[k];
            if c1 == 0 {
                return 0.0;
            }
            let w1 = palace + (mask & t1_bits).count_ones() as usize;
            let w2 = 2 * ((mask & t2_bits).count_ones() as usize + has_consulate);
            let w3 = 3 * (t3_count + has_chancery);
            (c1 as usize * w1 + c3 as usize * w2 + c6 as usize * w3) as f64
        };
        let mut prod = 0.0;
        if mil_applies {
            prod += kind_total(
                3,
                (1 << 9) | (1 << 10),
                1 << 11,
                (mask & (1 << 12)).count_ones() as usize,
            );
        }
        if ind_applies {
            prod += kind_total(
                4,
                1 << 13,
                1 << 14,
                (mask & ((1 << 15) | (1 << 16) | (1 << 17))).count_ones() as usize,
            );
        }
        Yields {
            food: 0.0,
            production: prod,
            gold: 2.0
                * kind_total(
                    5,
                    (1 << 18) | (1 << 19),
                    (1 << 20) | (1 << 21),
                    (mask & ((1 << 22) | (1 << 23))).count_ones() as usize,
                ),
            science: kind_total(0, 1 << 0, 1 << 1, (mask & (1 << 2)).count_ones() as usize),
            culture: kind_total(
                1,
                1 << 3,
                (1 << 4) | (1 << 5),
                (mask & (1 << 6)).count_ones() as usize,
            ),
            faith: kind_total(2, 1 << 7, 1 << 8, worship),
        }
    }

    fn compute_envoy_tier_counts(&self, pid: usize, war_mask: u64) -> [[u16; 3]; 6] {
        let player = &self.players[pid];
        let represented = if player.governor_roster.is_empty() {
            None
        } else {
            self.established_governor_city(pid, crate::name!("amani"))
                .and_then(|post| self.cities.get(&post))
                .map(|post| post.owner)
        };
        let mut tiers = [[0u16; 3]; 6];
        let mut record_minor = |minor: usize, envoys: i64| {
            if envoys <= 0 {
                return;
            }
            let Some(state) = self.players.get(minor) else {
                return;
            };
            if !state.is_minor
                || state.is_barbarian
                || !state.alive
                || (minor < 64 && (war_mask & (1u64 << minor)) != 0)
            {
                return;
            }
            let k = cs_kind_index(self.cs_type(&state.civ));
            tiers[k][0] += 1;
            if envoys >= 3 {
                tiers[k][1] += 1;
            }
            if envoys >= 6 {
                tiers[k][2] += 1;
            }
        };
        let mut handled_represented = false;
        for (idx, &(minor, raw)) in player.envoys.iter().enumerate() {
            if player.envoys[..idx].iter().any(|&(prev, _)| prev == minor) {
                continue;
            }
            let envoys = if represented == Some(minor) {
                handled_represented = true;
                self.envoys_at(pid, minor)
            } else {
                raw
            };
            record_minor(minor, envoys);
        }
        if !handled_represented {
            if let Some(minor) = represented {
                record_minor(minor, self.envoys_at(pid, minor));
            }
        }
        tiers
    }

    pub(super) fn envoy_yields_with_palace(
        &self,
        pid: usize,
        city: &City,
        has_palace: bool,
    ) -> Yields {
        let yields = Yields::default();
        if !has_palace && city.buildings.is_empty() {
            return yields;
        }
        let player = &self.players[pid];
        let has_gov = !player.governor_roster.is_empty();
        if !has_gov && player.envoys.is_empty() {
            return yields;
        }
        let (mask, worship) = self.envoy_city_building_profile(city);
        if !has_palace && mask == 0 && worship == 0 {
            return yields;
        }
        let queue_head = city.queue.first();
        let mil_applies = Self::envoy_production_applies("militaristic", queue_head);
        let ind_applies = Self::envoy_production_applies("industrial", queue_head);

        if let (Some(war_mask), Some(pid_seat_epoch)) =
            (self.war_mask_cached(pid), self.players.seat_epoch(pid))
        {
            if self.players.len() <= 64 {
                let mut minor_alive_mask = 0u64;
                let mut minors_seat_hash: u64 = 0x517c_c1b7_2722_0a95;
                for p in self.players.iter() {
                    if p.is_minor && !p.is_barbarian && p.alive {
                        minor_alive_mask |= 1u64 << p.id;
                        let ep = self.players.seat_epoch(p.id).unwrap_or(0);
                        minors_seat_hash = minors_seat_hash.rotate_left(7)
                            ^ (ep.wrapping_mul(0x9e37_79b9_7f4a_7c15))
                            ^ (p.civ.len() as u64);
                    }
                }
                let key = EnvoyTierKey {
                    rules_ptr: Arc::as_ptr(&self.rules) as usize,
                    pid,
                    player_ptr: std::ptr::from_ref(player) as usize,
                    players_len: self.players.len(),
                    pid_seat_epoch,
                    war_mask,
                    minor_alive_mask,
                    minors_seat_hash,
                    amani_turn: if has_gov { self.turn } else { 0 },
                    amani_cities_gen: if has_gov { self.cities.generation() } else { 0 },
                };
                let tiers = ENVOY_TIER_TLS.with(|cell| {
                    let mut slots = cell.borrow_mut();
                    if let Some(pos) = slots.iter().position(|slot| {
                        slot.as_ref().is_some_and(|e| {
                            e.key == key
                                && e.rules_weak.strong_count() > 0
                                && std::ptr::eq(e.rules_weak.as_ptr(), Arc::as_ptr(&self.rules))
                                && e.grid.matches(&self.map.tiles)
                        })
                    }) {
                        if pos != 0 {
                            slots[..=pos].rotate_right(1);
                        }
                        return slots[0].as_ref().unwrap().tiers;
                    }
                    let built = self.compute_envoy_tier_counts(pid, war_mask);
                    slots.rotate_right(1);
                    slots[0] = Some(EnvoyTierEntry {
                        key,
                        rules_weak: Arc::downgrade(&self.rules),
                        grid: self.map.tiles.weak_token(),
                        tiers: built,
                    });
                    built
                });
                let cached = Self::envoy_yields_from_tiers(
                    &tiers,
                    has_palace,
                    mask,
                    worship,
                    mil_applies,
                    ind_applies,
                );
                if envoy_yields_audit_enabled() {
                    let fresh = self.envoy_yields_with_palace_uncached(
                        pid,
                        has_palace,
                        mask,
                        worship,
                        mil_applies,
                        ind_applies,
                    );
                    assert_eq!(
                        (
                            cached.food.to_bits(),
                            cached.production.to_bits(),
                            cached.gold.to_bits(),
                            cached.science.to_bits(),
                            cached.culture.to_bits(),
                            cached.faith.to_bits(),
                        ),
                        (
                            fresh.food.to_bits(),
                            fresh.production.to_bits(),
                            fresh.gold.to_bits(),
                            fresh.science.to_bits(),
                            fresh.culture.to_bits(),
                            fresh.faith.to_bits(),
                        ),
                        "CIVVIS_ENVOY_YIELDS_AUDIT mismatch on turn {} pid {} city {}",
                        self.turn,
                        pid,
                        city.id,
                    );
                }
                return cached;
            }
        }

        self.envoy_yields_with_palace_uncached(
            pid,
            has_palace,
            mask,
            worship,
            mil_applies,
            ind_applies,
        )
    }

    fn envoy_yields_with_palace_uncached(
        &self,
        pid: usize,
        has_palace: bool,
        mask: u32,
        worship: usize,
        mil_applies: bool,
        ind_applies: bool,
    ) -> Yields {
        let mut yields = Yields::default();
        let player = &self.players[pid];
        // Amani can represent a seat even without a single stored Envoy.
        // Only the owner of her post can have an adjusted delegation.
        let represented = if player.governor_roster.is_empty() {
            None
        } else {
            self.established_governor_city(pid, crate::name!("amani"))
                .and_then(|post| self.cities.get(&post))
                .map(|post| post.owner)
        };
        if represented.is_none() && player.envoys.is_empty() {
            return yields;
        }
        const CONSULATE_BIT: u32 = 1 << 24;
        const CHANCERY_BIT: u32 = 1 << 25;
        let has_consulate = (mask & CONSULATE_BIT) != 0;
        let has_chancery = (mask & CHANCERY_BIT) != 0;
        let add_minor = |yields: &mut Yields, minor: usize, envoys: i64| {
            if envoys <= 0 {
                return;
            }
            let Some(state) = self.players.get(minor) else {
                return;
            };
            if !state.is_minor || state.is_barbarian || !state.alive || self.is_at_war(pid, minor) {
                return;
            }
            let kind = self.cs_type(&state.civ);
            if (kind == "militaristic" && !mil_applies) || (kind == "industrial" && !ind_applies) {
                return;
            }
            let (t1_mask, t2_mask, t3_mask, is_religious) = match kind {
                "scientific" => (1 << 0, 1 << 1, 1 << 2, false),
                "cultural" => (1 << 3, (1 << 4) | (1 << 5), 1 << 6, false),
                "religious" => (1 << 7, 1 << 8, 0, true),
                "militaristic" => ((1 << 9) | (1 << 10), 1 << 11, 1 << 12, false),
                "industrial" => (1 << 13, 1 << 14, (1 << 15) | (1 << 16) | (1 << 17), false),
                "trade" => (
                    (1 << 18) | (1 << 19),
                    (1 << 20) | (1 << 21),
                    (1 << 22) | (1 << 23),
                    false,
                ),
                _ => (0, 0, 0, false),
            };
            let scale = if kind == "trade" { 2.0 } else { 1.0 };
            let mut amount = 0.0;
            if envoys >= 1 {
                if has_palace {
                    amount += scale;
                }
                amount += scale * (mask & t1_mask).count_ones() as f64;
            }
            if envoys >= 3 {
                amount += 2.0 * scale * (mask & t2_mask).count_ones() as f64;
                if has_consulate {
                    amount += 2.0 * scale;
                }
            }
            if envoys >= 6 {
                let t3 = if is_religious {
                    worship
                } else {
                    (mask & t3_mask).count_ones() as usize
                };
                amount += 3.0 * scale * t3 as f64;
                if has_chancery {
                    amount += 3.0 * scale;
                }
            }
            match kind {
                "scientific" => yields.science += amount,
                "cultural" => yields.culture += amount,
                "religious" => yields.faith += amount,
                "militaristic" | "industrial" => yields.production += amount,
                _ => yields.gold += amount,
            }
        };
        // A city-state at war with the seat suspends its type bonuses for the
        // war's length: Ostia's "+2 from Consulate" Culture (Caguana, three
        // Envoys) went to nothing on the turn Caguana's new Suzerain brought it
        // into a war against us (run civvis-20260816T223457Z t90) and came
        // back the turn peace was made (t98); Rome's capital point from the
        // same city-state went and returned with it.
        let mut handled_represented = false;
        for (idx, &(minor, raw)) in player.envoys.iter().enumerate() {
            // Preserve `raw_envoys_at`'s first-match semantics if a fixture
            // ever records a minor twice.
            if player.envoys[..idx].iter().any(|&(prev, _)| prev == minor) {
                continue;
            }
            let envoys = if represented == Some(minor) {
                handled_represented = true;
                self.envoys_at(pid, minor)
            } else {
                raw
            };
            add_minor(&mut yields, minor, envoys);
        }
        if !handled_represented {
            if let Some(minor) = represented {
                add_minor(&mut yields, minor, self.envoys_at(pid, minor));
            }
        }
        yields
    }

    /// [`Self::envoy_yields`] as it was written first, every city-state's
    /// type read whether or not the seat has an Envoy there. Test-only: what
    /// the shorter walk is compared against.
    #[cfg(test)]
    pub(super) fn envoy_yields_reading_every_type(&self, pid: usize, city: &City) -> Yields {
        let mut yields = Yields::default();
        for state in self
            .players
            .iter()
            .filter(|state| state.is_minor && !state.is_barbarian && state.alive)
            .filter(|state| !self.is_at_war(pid, state.id))
        {
            yields.add(self.envoy_type_yields_for_count(
                city,
                self.cs_type(&state.civ),
                self.envoys_at(pid, state.id),
            ));
        }
        yields
    }
}
