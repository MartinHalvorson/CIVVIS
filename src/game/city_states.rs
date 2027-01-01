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

/// `LEVY_MILITARY_TURN_DURATION`, at Standard speed.
const LEVY_TURNS: u32 = 30;

/// The city-state whose bonus Sovereignty B leaves alone. Every other one asks
/// for `PLAYER_IS_SUZERAIN_BONUS_ENABLED`, which is what the resolution turns
/// off; the three rows of Vilnius ask for a Suzerain and an Alliance only.
const KEEPS_ITS_BONUS: &str = "Vilnius";

struct CsKindMasksEntry {
    rules_weak: Weak<crate::rules::Rules>,
    minor_alive_mask: u64,
    civ_hash1: u64,
    civ_hash2: u64,
    /// Bitmask of living non-barbarian minor player IDs per city-state type:
    /// 0=scientific, 1=cultural, 2=religious, 3=militaristic, 4=industrial, 5=trade.
    kind_masks: [u64; 6],
}

thread_local! {
    static CS_KIND_MASKS_TLS: RefCell<[Option<CsKindMasksEntry>; 16]> =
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
    pub(super) levy_discount_buildings: Box<[(Name, f64)]>,
    pub(super) gp_kind_index: OnceLock<super::great_people::GpKindIndex>,
}

impl CachedCityStateTypes {
    #[inline]
    pub(super) fn get(rules: &crate::rules::Rules) -> &Self {
        rules.cs_type_cache.get_or_init(|| Self::build(rules))
    }

    #[cold]
    #[inline(never)]
    fn build(rules: &crate::rules::Rules) -> Self {
        let mut by_name = crate::fast_map::FastMap::default();
        by_name.reserve(rules.city_states.roster.len());
        for (idx, seat) in rules.city_states.roster.iter().enumerate() {
            // Preserve `Iterator::find` first-match semantics if a name repeats.
            by_name.entry(seat.name.clone()).or_insert(idx);
        }
        let levy_key = crate::name!("levy_discount_pct");
        let mut levy_discount_buildings = Vec::new();
        for (&bname, spec) in &rules.buildings {
            if !spec.effects.is_empty() {
                if let Some(v) = spec.effects.get_name(levy_key) {
                    if v != 0.0 {
                        levy_discount_buildings.push((bname, v));
                    }
                }
            }
        }
        Self {
            by_name,
            levy_discount_buildings: levy_discount_buildings.into_boxed_slice(),
            gp_kind_index: OnceLock::new(),
        }
    }
}

fn knows(player: &Player, technology: bool, node: Name) -> bool {
    if technology {
        player.techs.contains(&node)
    } else {
        player.civics.contains(&node)
    }
}

/// `BARBARIAN_TECH_PERCENT`: the share of the living majors, and one of them more,
/// that must know a technology or a civic before the others are helped to it.
const HELPED_WHEN_PERCENT_KNOW: usize = 50;
/// What the help leaves to study.
const LEFT_TO_STUDY: f64 = 1.0;

impl Game {
    /// `discoverer` learned `node`. Once half of the living majors know it, every
    /// city-state and the Free Cities are one point short of it, whatever they had
    /// studied and whether or not they know what it needs (`31bc80` for a technology
    /// and `26d2d0` for a civic in the Windows library). They finish it themselves,
    /// so the help comes with a discovery and never by the fall of a major.
    pub(super) fn others_are_helped_to(&mut self, discoverer: usize, technology: bool, node: Name) {
        if !self.players[discoverer].is_major() || !self.half_of_the_majors_know(technology, node) {
            return;
        }
        for pid in 0..self.players.len() {
            self.help_to_study(pid, technology, node);
        }
    }

    /// The Free Cities' seat is there from the first turn in Civ VI and from the first
    /// revolt here, so it is helped to everything at once.
    pub(super) fn free_cities_catch_up(&mut self, pid: usize) {
        let techs: Vec<Name> = self.rules.techs.keys().copied().collect();
        let civics: Vec<Name> = self.rules.civics.keys().copied().collect();
        for (technology, nodes) in [(true, techs), (false, civics)] {
            for node in nodes {
                if self.half_of_the_majors_know(technology, node) {
                    self.help_to_study(pid, technology, node);
                }
            }
        }
    }

    fn half_of_the_majors_know(&self, technology: bool, node: Name) -> bool {
        let majors = || (self.players.iter()).filter(|player| player.alive && player.is_major());
        let knowers = majors()
            .filter(|player| knows(player, technology, node))
            .count();
        knowers >= ((majors().count() + 1) * HELPED_WHEN_PERCENT_KNOW / 100).max(1)
    }

    fn help_to_study(&mut self, pid: usize, technology: bool, node: Name) {
        let player = &self.players[pid];
        let helped = player.is_minor && (!player.is_barbarian || player.is_free_city);
        if !helped || knows(player, technology, node) {
            return;
        }
        let cost = if technology {
            self.tech_cost(&node)
        } else {
            self.civic_cost(&node)
        };
        let progress = (cost - LEFT_TO_STUDY).max(0.0);
        let player = &mut self.players[pid];
        if technology && player.research.as_deref() == Some(node.as_str()) {
            player.research_progress = progress;
        } else if technology {
            player.banked_eurekas.insert(node, progress);
        } else if player.civic.as_deref() == Some(node.as_str()) {
            player.civic_progress = progress;
        } else {
            player.banked_inspirations.insert(node, progress);
        }
    }

    /// The technology (or civic) put aside that `pid` could finish sooner than the one
    /// under study, the cheapest of equals first.
    pub(crate) fn nearest_study(&self, pid: usize, technology: bool) -> Option<Name> {
        let player = &self.players[pid];
        let (aside, under_study, progress) = if technology {
            let current = player.research.as_deref();
            (&player.banked_eurekas, current, player.research_progress)
        } else {
            let current = player.civic.as_deref();
            (&player.banked_inspirations, current, player.civic_progress)
        };
        if aside.is_empty() {
            return None;
        }
        let cost = |node: &str| {
            if technology {
                self.tech_cost(node)
            } else {
                self.civic_cost(node)
            }
        };
        let open = if technology {
            self.available_techs(pid)
        } else {
            self.available_civics(pid)
        };
        let left = under_study.map_or(f64::INFINITY, |node| cost(node) - progress);
        open.into_iter()
            .filter(|node| !knows(player, technology, *node))
            .filter_map(|node| Some((cost(&node) - aside.get(&node)?, cost(&node), node)))
            .filter(|(remaining, _, _)| *remaining < left)
            .min_by(|a, b| {
                (a.0.total_cmp(&b.0))
                    .then(a.1.total_cmp(&b.1))
                    .then_with(|| a.2.cmp(&b.2))
            })
            .map(|(_, _, node)| node)
    }

    /// The shipped `MinorCivBonuses` type a city-state pays its 1/3/6 Envoy
    /// thresholds in. Every seat the roster names carries one; a name the
    /// roster does not know (a mod's own city-state) falls back to Trade,
    /// which is the only type whose bonus needs no matching building tier.
    pub fn cs_type<'a>(&'a self, civ: &str) -> &'a str {
        let cache = CachedCityStateTypes::get(&self.rules);
        cache.by_name.get(civ).copied().map_or("trade", |idx| {
            self.rules.city_states.roster[idx].kind.as_str()
        })
    }

    /// The seven `ADJUST_DISTRICT_PRODUCTION` rows every city-state carries:
    /// all of them construct Harbors 500% faster, and each type constructs
    /// its specialty district 500% faster.  These are city-state-owned
    /// modifiers, not Envoy bonuses a major civilization receives.
    pub(super) fn city_state_district_production_pct(&self, pid: usize, family: &str) -> f64 {
        let Some(player) = self
            .players
            .get(pid)
            .filter(|player| player.is_city_state())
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
        let idx = CachedCityStateTypes::get(&self.rules)
            .by_name
            .get(civ)
            .copied()?;
        let seat = &self.rules.city_states.roster[idx];
        if !seat.implemented {
            return None;
        }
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
                minor.alive && minor.is_city_state() && self.suzerain_of(minor.id) == Some(pid)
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
                    && minor.is_city_state()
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
        if !self.cities.player_has_any_wonder(pid) {
            return 0.0;
        }
        // Hardly any empire has Kilwa. Ask that before every city-state.
        let local = self.kilwa_city_pct(city);
        let empire = self.empire_wonder_effect(pid, crate::name!("suzerain_type_empire_bonus_pct"));
        if local == 0.0 && empire == 0.0 {
            return 0.0;
        }
        match self.suzerain_type_count(pid, kind) {
            0 => 0.0,
            1 => local,
            _ => local + empire,
        }
    }

    fn kilwa_city_pct(&self, city: &City) -> f64 {
        if !city.wonder_works(&crate::name!("kilwa_kisiwani")) {
            return 0.0;
        }
        let kilwa = self.rules.wonders.get("kilwa_kisiwani");
        kilwa
            .and_then(|spec| spec.effects.get("suzerain_type_city_bonus_pct").copied())
            .unwrap_or(0.0)
    }

    /// Most cities have neither modifier. When one does apply, count the
    /// four yield types in one walk. Item production still asks separately
    /// for just its own category in `kilwa_type_bonus_pct`.
    pub(super) fn add_kilwa_yield_pct(&self, city: &City, pct: &mut Yields) {
        if !self.cities.player_has_any_wonder(city.owner) {
            return;
        }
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

    /// Effective representation includes Amani and the Premier Emissary.
    /// Messenger contributes two Envoys and Puppeteer doubles the complete
    /// effective delegation, while the stored envoy balance remains unchanged.
    #[inline]
    pub fn envoys_at(&self, pid: usize, minor: usize) -> i64 {
        let raw = self.raw_envoys_at(pid, minor);
        if self.players[pid].governor_roster.is_empty() {
            return raw;
        }
        let (messenger, multiplier) = self.governor_envoy_terms(pid, minor);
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

    pub fn diag_state(&self) -> String {
        let majors: Vec<_> = (0..4)
            .map(|p| {
                (
                    p,
                    self.players[p].alive,
                    self.envoys_at(p, 5),
                    self.players[p].envoys.clone(),
                    self.players[p]
                        .governor_roster
                        .get_interned(crate::name!("amani"))
                        .map(|s| (s.city, s.disabled_until)),
                    self.is_at_war(1, p),
                    self.is_at_war(5, p),
                )
            })
            .collect();
        format!(
            "suzerain of 5 {:?}, afresh {:?}, war(1,5) {}, turn {}, current {}, majors {majors:?}",
            self.suzerain_of(5),
            self.suzerain_of_uncached(5),
            self.is_at_war(1, 5),
            self.turn,
            self.current
        )
    }

    fn governor_envoy_terms(&self, pid: usize, minor: usize) -> (f64, f64) {
        let (mut envoys, multiplier) = self.amani_envoy_terms(pid, minor);
        if let Some(city) = self
            .emissary_post(pid)
            .filter(|c| c.owner == minor && minor != pid)
        {
            envoys += self.governor_effect(pid, city.id, crate::name!("city_state_envoys"));
        }
        (envoys, multiplier)
    }

    /// The same trade-route condition as Roosevelt's Corollary, once per
    /// Envoy arriving, regardless of where Fire Is Born himself is posted.
    fn outpost_envoys(&self, pid: usize, minor: usize) -> i64 {
        let Some(city) = self.emissary_post(pid) else {
            return 0;
        };
        let extra = self.governor_effect(pid, city.id, crate::name!("trade_route_envoys"));
        if extra > 0.0 && self.trades_with_minor(pid, minor) {
            extra as i64
        } else {
            0
        }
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
                        .and_then(|cid| self.cities.owner_of(cid))
                } else {
                    None
                };
                let mut seen_mask: u32 = 0;
                for m in amani_target.into_iter().chain(self.emissary_minor(p.id)) {
                    if m < n_players && seen_mask & (1u32 << m) == 0 {
                        seen_mask |= 1u32 << m;
                        let n = self.envoys_at(p.id, m);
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
            let represented = has_amani || self.emissary_minor(p.id).is_some();
            if !represented && p.envoys.is_empty() {
                continue;
            }
            let n = if represented {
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
        let held = &self.memo.city_state_names;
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
                            .filter(|seat| seat.alive && seat.is_city_state())
                            .fold(0, |bits, seat| bits | mask(&seat.civ));
                        self.query_memo
                            .city_state_names_stable
                            .set(Some((epoch, bits)));
                        bits
                    }
                };
                if self.memo.yields.is_open() {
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
            if !amani_est
                && !player.envoys.iter().any(|&(_, n)| n >= 3)
                && self.emissary_minor(pid).is_none()
            {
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
            || city_state == KEEPS_ITS_BONUS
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
                // Only a declaration on the city-state itself stops them, not
                // the war its Suzerain brought it into: "as long as you were
                // not the aggressor, you can still send Envoys".
                .unwrap_or_else(|| !self.at_war.contains(&pair(pid, minor)))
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
        let existing = self.raw_envoys_at(pid, minor);
        self.players[pid].envoys_free -= 1;
        self.envoy_arrives(pid, minor);
        // Actual final-patch behavior is narrower than the Civilopedia's
        // summary: the first manually sent Envoy and sends that merely tie the
        // lead do not grow borders. Policy, quest, Governor, and other free
        // Envoys also never add extra tiles. A later deliberate send grows one
        // tile when it leaves this civilization as the unique influence lead.
        let leads = self.envoys_at(pid, minor)
            > self
                .players
                .iter()
                .filter(|player| player.is_major() && player.id != pid)
                .map(|player| self.envoys_at(player.id, minor))
                .max()
                .unwrap_or(0);
        if existing > 0 && leads {
            if let Some(city) = self.player_city_ids(minor).first().copied() {
                self.expand_borders(city);
            }
        }
        Ok(())
    }

    /// One Envoy reaches `minor`. All of them take the same way, whatever brought
    /// them: sent by hand, or earned by a quest, a first meeting, a levy or a
    /// belief (`GameCore_XP2.dll` 0x9a7b48). Of the logged quests done with
    /// Diplomatic League in, those that brought the first Envoy brought two.
    pub(super) fn envoy_arrives(&mut self, pid: usize, minor: usize) {
        // Amani's Envoys are not ones that were sent, so they do not make the
        // next one the second.
        let first = if self.raw_envoys_at(pid, minor) == 0 {
            self.policy_effect(pid, crate::name!("first_envoy_bonus")) as i64
        } else {
            0
        };
        let different_government = self
            .suzerain_of_uncached(minor)
            .filter(|leader| *leader != pid)
            .filter(|leader| self.players[*leader].government != self.players[pid].government)
            .map(|_| {
                self.policy_effect(pid, crate::name!("different_government_envoy_bonus")) as i64
            })
            .unwrap_or(0);
        // Tamar: `ADJUST_DUPLICATE_INFLUENCE_TOKEN_WHEN_SAME_RELIGION` 1. An
        // Envoy counts double at a city-state that follows the religion of more
        // than half of Tamar's cities, whoever founded it: all 29 logged Envoys
        // where it did, 12 of them with that religion not Tamar's own, and none
        // of the 26 where it did not.
        let same_religion = self
            .majority_religion_of(pid)
            .filter(|religion| {
                self.player_city_ids(minor)
                    .first()
                    .is_some_and(|city| self.city_religion(&self.cities[city]) == Some(*religion))
            })
            .map(|_| self.civ_effect(pid, crate::name!("same_religion_envoy_bonus")) as i64)
            .unwrap_or(0);
        let by_route = self.corollary_envoys(pid, minor) + self.outpost_envoys(pid, minor);
        let amount = 1 + first + different_government + same_religion + by_route;
        self.land_envoys(pid, minor, amount);
        self.papal_primacy_presses(pid, minor, amount);
    }

    /// `pid` has `count` Envoys in `minor` from now on, by another way than one
    /// arriving: a war, a scandal, a liberation or a Great Merchant.
    pub(super) fn set_envoys(&mut self, pid: usize, minor: usize, count: i64) {
        if self.raw_envoys_at(pid, minor) == count {
            return;
        }
        let envoys = &mut self.players[pid].envoys;
        match envoys.iter_mut().find(|(held, _)| *held == minor) {
            Some((_, held)) => *held = count,
            None => envoys.push((minor, count)),
        }
        envoys.retain(|(_, held)| *held > 0);
        self.papal_primacy_presses(pid, minor, 1);
    }

    /// Papal Primacy: 200 Pressure for the religion `pid` founded on the
    /// city-state, each time the number of its Envoys there changes
    /// (`GameCore_XP2.dll` 0x9a9774). Each extra Envoy a card or Tamar adds is a
    /// change of its own, and so is losing them.
    fn papal_primacy_presses(&mut self, pid: usize, minor: usize, changes: i64) {
        let Some(religion) = self.players[pid].religion.clone() else {
            return;
        };
        let pressure =
            self.religion_belief_effect(&religion, crate::name!("envoy_religious_pressure"));
        if pressure <= 0.0 {
            return;
        }
        if let Some(city) = self.player_city_ids(minor).first().copied() {
            *self
                .cities
                .get_mut(&city)
                .unwrap()
                .pressure
                .entry(religion)
                .or_insert(0.0) += pressure * changes as f64;
        }
    }

    /// Put `amount` of `pid`'s Envoys in `minor`, sent or earned by a quest,
    /// with the moments that a new Suzerain brings.
    pub(super) fn land_envoys(&mut self, pid: usize, minor: usize, amount: i64) {
        let old_suzerain = self.suzerain_of_uncached(minor);
        let levied = self
            .units
            .values()
            .any(|unit| unit.levied_from == Some(minor));
        let envoys = &mut self.players[pid].envoys;
        match envoys.iter_mut().find(|(m, _)| *m == minor) {
            Some(e) => e.1 += amount,
            None => envoys.push((minor, amount)),
        }
        let new_suzerain = self.suzerain_of_uncached(minor);
        if new_suzerain == Some(pid) && old_suzerain != Some(pid) {
            self.first_historic_moment(
                pid,
                &format!("first_suzerain:{minor}"),
                None,
                Some("MOMENT_PLAYER_GAVE_ENVOY_BECAME_SUZERAIN_FIRST_IN_WORLD"),
            );
            self.show_city_state_map(pid, minor);
        }
        // As many Envoys as the Suzerain topple it, though nobody follows it.
        let toppled = old_suzerain.filter(|&owner| owner != pid && new_suzerain != Some(owner));
        if let Some(owner) = toppled {
            if levied {
                self.add_historic_moment(pid, "MOMENT_PLAYER_GAVE_ENVOY_CANCELED_LEVY");
            }
            if self.is_at_war(pid, owner) {
                self.add_historic_moment(
                    pid,
                    "MOMENT_PLAYER_GAVE_ENVOY_CANCELED_SUZERAIN_DURING_WAR",
                );
            }
        }
    }

    /// Whether a levy takes `unit` along: whatever can fight, and the support
    /// units (`ba6380` in the installed library, which the price and the levy
    /// both ask). A Builder or a Trader stays.
    fn goes_with_a_levy(&self, unit: &Unit) -> bool {
        unit.levied_from.is_none()
            && matches!(
                self.rules.units[unit.kind].class.as_str(),
                "military" | "support"
            )
    }

    /// Gold required to control all currently available military units of a
    /// city-state for the standard 30-turn levy. Civ VI prices a levy at the
    /// units' combined Production costs, a Corps or Army as one unit (1,803 of
    /// 1,815 logged quotes; units out of sight explain 8 of the rest, Sumeria's
    /// half price 4). Foreign Ministry halves that price.
    /// `None` while an earlier levy of the same army still runs.
    pub fn levy_cost(&self, pid: usize, minor: usize) -> Option<f64> {
        if !self
            .players
            .get(minor)
            .is_some_and(|player| player.is_minor && !player.is_barbarian && player.alive)
            || self.suzerain_of(minor) != Some(pid)
            || self.is_at_war(pid, minor)
            || self.players[minor]
                .levy_contract
                .is_some_and(|(holder, until)| holder == pid && self.turn < until)
        {
            return None;
        }
        let quote = self
            .host_levy_quotes
            .get(&(pid, minor))
            .filter(|(observed, _)| *observed == self.turn)
            .map(|(_, price)| *price);
        if quote == Some(None) {
            return None;
        }
        // `LEVY_MILITARY_PERCENT_OF_UNIT_PURCHASE_COST` is 25 of a purchase
        // price of four times the unit's cost, which is that cost at this
        // game's speed.
        let (count, base) = self.units.with_owner_ids(minor, |uids| {
            let mut count = 0usize;
            let mut base = 0.0;
            for &uid in uids {
                let unit = &self.units[&uid];
                if self.goes_with_a_levy(unit) {
                    count += 1;
                    base += self.item_cost_for(minor, &Item::Unit { unit: unit.kind });
                }
            }
            (count, base)
        });
        if count == 0 {
            return None;
        }
        // The host prices the whole army, and a live seat sees only part of it.
        if let Some(price) = quote.flatten() {
            return Some(price);
        }
        let disc_buildings = &CachedCityStateTypes::get(&self.rules).levy_discount_buildings;
        // Each discount is taken off what the ones before it left (`0x9a8ec4`):
        // Sumeria with a Foreign Ministry pays a quarter and not nothing.
        let left_by = |percent: f64| 1.0 - percent.min(100.0) / 100.0;
        let left_by_buildings = if disc_buildings.is_empty() {
            1.0
        } else {
            self.cities.with_ids_for_owner(pid, |cids| {
                let mut left = 1.0;
                for &cid in cids {
                    let c = &self.cities[&cid];
                    if c.buildings.is_empty() {
                        continue;
                    }
                    let has_pillaged = !c.pillaged_buildings.is_empty();
                    for &b in &c.buildings {
                        if let Some(&(_, value)) = disc_buildings.iter().find(|&&(db, _)| db == b) {
                            if !(has_pillaged && c.pillaged_buildings.contains(&b))
                                && self.building_district_is_active(c, b)
                            {
                                left *= left_by(value);
                            }
                        }
                    }
                }
                left
            })
        };
        let left = left_by_buildings
            * left_by(self.civ_effect(pid, crate::name!("levy_discount_pct")))
            * left_by(self.leader_levy_discount_pct(pid));
        // The whole army's price is cut to a whole number once: 62 for a 125 Gold
        // unit at half price, and so in all 32 quotes where that shows.
        Some((base * left).floor())
    }

    /// The treasury has to hold more than the price: exactly 100 Gold does not pay for a
    /// levy of 100 (`2d21b0` in the Windows library).
    pub(crate) fn can_pay_a_levy(&self, pid: usize, cost: f64) -> bool {
        self.players[pid].gold > cost
    }

    pub(super) fn do_levy_military(&mut self, pid: usize, minor: usize) -> Result<(), String> {
        let cost = self
            .levy_cost(pid, minor)
            .ok_or_else(|| "city-state military cannot be levied".to_string())?;
        if !self.can_pay_a_levy(pid, cost) {
            return Err("not enough gold to levy this military".into());
        }
        let units: Vec<u32> = self.units.with_owner_ids(minor, |uids| {
            uids.iter()
                .copied()
                .filter(|uid| self.goes_with_a_levy(&self.units[uid]))
                .collect()
        });
        self.players[pid].gold -= cost;
        // Scaled as costs are, not as a deal's term is: 15 turns at Online
        // (docs/FIDELITY.md, "What scales with the game speed, and how").
        let levied_until = self.turn + self.game_speed.scale_whole(LEVY_TURNS);
        self.players[minor].levy_contract = Some((pid, levied_until));
        for unit_id in units {
            self.transfer_unit_owner(unit_id, pid);
            let unit = self.units.get_mut(&unit_id).unwrap();
            unit.levied_from = Some(minor);
            unit.levied_until = levied_until;
            unit.moves_left = 0.0;
            unit.acted = true;
        }
        self.raven_king_envoys(pid, minor);
        let near_enemy = self.cities.with_ids_for_owner(minor, |cids| {
            cids.iter().any(|&city_id| {
                let city = &self.cities[&city_id];
                self.cities.values().any(|enemy| {
                    enemy.owner != pid
                        && self.players[enemy.owner].alive
                        && self.players[enemy.owner].is_major()
                        && self.is_at_war(pid, enemy.owner)
                        && self.wdist(city.pos, enemy.pos) <= 6
                })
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

    /// An army on loan goes home in the change that costs its holder the city-state, and
    /// not when the holder's turn comes round (`2d6bb0`, which works out the Suzerain,
    /// calls `2d5e70` in the Windows library).
    ///
    /// ⚠ Asked when an order is done (`Game::take`), never in the middle of one: a walk, an
    /// attack or a pillage can earn the Envoy that ends a levy, and the soldier it sends
    /// home, or off the map, may be the one the order still speaks of.
    pub(super) fn end_broken_levies(&mut self) {
        let holder = |minor: &Player| Some((minor.id, minor.levy_contract?.0));
        let broken: Vec<usize> = (self.players.iter())
            .filter_map(holder)
            .filter(|&(minor, holder)| {
                self.suzerain_of(minor) != Some(holder) || self.is_at_war(holder, minor)
            })
            .map(|(_, holder)| holder)
            .collect();
        for holder in broken {
            self.process_levies(holder);
        }
    }

    pub(super) fn process_levies(&mut self, pid: usize) {
        for minor in 0..self.players.len() {
            if let Some((holder, until)) = self.players[minor].levy_contract {
                if holder == pid
                    && (self.turn >= until
                        || self.suzerain_of(minor) != Some(pid)
                        || self.is_at_war(pid, minor))
                {
                    self.players[minor].levy_contract = None;
                }
            }
        }
        let expired: Vec<(u32, usize)> = self.units.with_owner_ids(pid, |uids| {
            let mut expired = Vec::new();
            for &uid in uids {
                let unit = &self.units[&uid];
                if let Some(minor) = unit.levied_from {
                    if self.turn >= unit.levied_until
                        || self.suzerain_of(minor) != Some(pid)
                        || self.is_at_war(pid, minor)
                    {
                        expired.push((unit.id, minor));
                    }
                }
            }
            expired
        });
        if expired.is_empty() {
            return;
        }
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
            let unit = self.units.get_mut(&unit_id).unwrap();
            unit.levied_from = None;
            unit.levied_until = 0;
            unit.moves_left = 0.0;
            unit.acted = true;
            // The unit can lose the right to garrison its former employer's
            // city. If it stays there, a rival can levy that same soldier
            // and march a second one onto it when taking the city. Check the
            // tile as the returning owner, just as when a city changes hands.
            if self.rules.units[unit.kind].domain.as_deref() != Some("air")
                && !self.may_stay_put(unit_id)
            {
                // To the nearest tile it may stand on, as a unit that closing
                // borders turn out.
                match self.border_displacement_destination(unit_id, None) {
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
            .filter(|state| state.alive && state.is_city_state())?;
        let current = self.envoys_at(pid, minor);
        let threshold = [1, 3, 6]
            .into_iter()
            .find(|threshold| *threshold > current)?;
        let kind = self.cs_type(&state.civ);
        let mut gain = Yields::default();
        self.cities.with_ids_for_owner(pid, |cids| {
            for &cid in cids {
                let city = &self.cities[&cid];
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
        });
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
            .filter(|p| p.is_major() && p.id != pid)
            .map(|p| self.envoys_at(p.id, minor))
            .max()
            .unwrap_or(0);
        let capture = 3.max(rival + 1);
        let defend = self.suzerain_of(minor) == Some(pid) && current == rival + 1;
        let target = 6.max(if defend { current + 1 } else { capture });
        let kind = self.cs_type(&self.players[minor].civ);
        let (messenger, multiplier) = self.governor_envoy_terms(pid, minor);
        let extra = self.outpost_envoys(pid, minor);
        let foreign_government = self
            .suzerain_of(minor)
            .filter(|leader| *leader != pid)
            .is_some_and(|leader| self.players[leader].government != self.players[pid].government);
        let mut raw = self.raw_envoys_at(pid, minor);
        let mut previous = current;
        let mut options = Vec::new();
        let max_spent = pool.min((target - current).max(0));
        if max_spent <= 0 {
            return options;
        }
        // Lazily compute empire tier weights once across `pid`'s cities instead of
        // rescanning every city's buildings/districts for every candidate package.
        let mut weights_cached: Option<(usize, usize, usize)> = None;
        let mut diff_gov_bonus: Option<i64> = None;
        let scale = if kind == "trade" { 2.0 } else { 1.0 };
        for spent in 1..=max_spent {
            // Match do_send_envoy: the first *raw* placement gets League;
            // Containment stops when we tie or displace the foreign Suzerain.
            let first = if raw == 0 {
                self.policy_effect(pid, crate::name!("first_envoy_bonus")) as i64
            } else {
                0
            };
            let foreign = if foreign_government && previous < rival {
                *diff_gov_bonus.get_or_insert_with(|| {
                    self.policy_effect(pid, crate::name!("different_government_envoy_bonus")) as i64
                })
            } else {
                0
            };
            raw += 1 + first + foreign + extra;
            let count = ((raw as f64 + messenger) * multiplier).round() as i64;
            let pays = [1, 3, 6]
                .into_iter()
                .any(|tier| previous < tier && count >= tier);
            let captures = previous < capture && count >= capture;
            if pays || captures || (defend && spent == 1) {
                let (w1, w2, w3) = *weights_cached.get_or_insert_with(|| {
                    const CONSULATE_BIT: u32 = 1 << 24;
                    const CHANCERY_BIT: u32 = 1 << 25;
                    let (t1_mask, t2_mask, t3_mask, is_religious) = match kind {
                        "scientific" => (1 << 0, 1 << 1, 1 << 2, false),
                        "cultural" => (1 << 3, (1 << 4) | (1 << 5), 1 << 6, false),
                        "religious" => (1 << 7, 1 << 8, 0, true),
                        "militaristic" => ((1 << 9) | (1 << 10), 1 << 11, 1 << 12, false),
                        "industrial" => {
                            (1 << 13, 1 << 14, (1 << 15) | (1 << 16) | (1 << 17), false)
                        }
                        "trade" => (
                            (1 << 18) | (1 << 19),
                            (1 << 20) | (1 << 21),
                            (1 << 22) | (1 << 23),
                            false,
                        ),
                        _ => (0, 0, 0, false),
                    };
                    let mut w1 = 0usize;
                    let mut w2 = 0usize;
                    let mut w3 = 0usize;
                    self.cities.with_ids_for_owner(pid, |cids| {
                        for &cid in cids {
                            let city = &self.cities[&cid];
                            if !Self::envoy_production_applies(kind, city.queue.first()) {
                                continue;
                            }
                            let has_palace = self.city_has_palace(city);
                            let (mask, worship) = if city.buildings.is_empty() {
                                (0, 0)
                            } else {
                                self.envoy_city_building_profile(city)
                            };
                            w1 += usize::from(has_palace) + (mask & t1_mask).count_ones() as usize;
                            w2 += 2
                                * ((mask & t2_mask).count_ones() as usize
                                    + usize::from((mask & CONSULATE_BIT) != 0));
                            let t3 = if is_religious {
                                worship
                            } else {
                                (mask & t3_mask).count_ones() as usize
                            };
                            w3 += 3 * (t3 + usize::from((mask & CHANCERY_BIT) != 0));
                        }
                    });
                    (w1, w2, w3)
                });
                let amount_for = |n: i64| -> f64 {
                    if n <= 0 {
                        return 0.0;
                    }
                    let mut total = w1;
                    if n >= 3 {
                        total += w2;
                    }
                    if n >= 6 {
                        total += w3;
                    }
                    scale * total as f64
                };
                let delta = amount_for(count) - amount_for(current);
                let mut gain = Yields::default();
                match kind {
                    "scientific" => gain.science = delta,
                    "cultural" => gain.culture = delta,
                    "religious" => gain.faith = delta,
                    "militaristic" | "industrial" => gain.production = delta,
                    _ => gain.gold = delta,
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
        static TABLE: OnceLock<Box<[u8]>> = OnceLock::new();
        let table = TABLE.get_or_init(|| {
            let entries: [(Name, u8); 26] = [
                (crate::name!("library"), 1),
                (crate::name!("university"), 2),
                (crate::name!("research_lab"), 3),
                (crate::name!("amphitheater"), 4),
                (crate::name!("art_museum"), 5),
                (crate::name!("archaeological_museum"), 6),
                (crate::name!("broadcast_center"), 7),
                (crate::name!("shrine"), 8),
                (crate::name!("temple"), 9),
                (crate::name!("barracks"), 10),
                (crate::name!("stable"), 11),
                (crate::name!("armory"), 12),
                (crate::name!("military_academy"), 13),
                (crate::name!("workshop"), 14),
                (crate::name!("factory"), 15),
                (crate::name!("coal_power_plant"), 16),
                (crate::name!("oil_power_plant"), 17),
                (crate::name!("nuclear_power_plant"), 18),
                (crate::name!("market"), 19),
                (crate::name!("lighthouse"), 20),
                (crate::name!("bank"), 21),
                (crate::name!("shipyard"), 22),
                (crate::name!("stock_exchange"), 23),
                (crate::name!("seaport"), 24),
                (crate::name!("consulate"), 25),
                (crate::name!("chancery"), 26),
            ];
            let max_id = entries
                .iter()
                .map(|(n, _)| n.id() as usize)
                .max()
                .unwrap_or(0);
            let mut bits = vec![0u8; max_id + 1];
            for (n, code) in entries {
                bits[n.id() as usize] = code;
            }
            bits.into_boxed_slice()
        });
        let code = table.get(name.id() as usize).copied().unwrap_or(0);
        if code == 0 {
            0
        } else {
            1u32 << (code - 1)
        }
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

    /// Cached per-city-state-type bitmasks of living non-barbarian minors for
    /// `self.players.len() <= 64`. Purely content-keyed on `(rules, minor_alive_mask,
    /// 128-bit minor civ-name hash)` — completely immune to tile writes, unit moves,
    /// policy toggles, and seat epochs, and shared across all players and clones.
    fn minor_kind_masks(&self) -> (u64, [u64; 6]) {
        let mut minor_alive_mask = 0u64;
        let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
        let mut h2: u64 = 0x517c_c1b7_2722_0a95;
        for p in self.players.iter() {
            if p.is_city_state() && p.alive {
                minor_alive_mask |= 1u64 << p.id;
                let id_u64 = p.id as u64;
                h1 = (h1 ^ id_u64).wrapping_mul(0x0100_0000_01b3);
                h2 = h2.rotate_left(11) ^ ((id_u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
                let bytes = p.civ.as_bytes();
                h1 = (h1 ^ (bytes.len() as u64)).wrapping_mul(0x0100_0000_01b3);
                h2 = h2.rotate_left(7) ^ (bytes.len() as u64);
                for &b in bytes {
                    h1 = (h1 ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
                    h2 = h2
                        .rotate_left(5)
                        .wrapping_add(u64::from(b))
                        .wrapping_mul(0x9e37_79b9_7f4a_7c15);
                }
            }
        }
        if minor_alive_mask == 0 {
            return (0, [0; 6]);
        }
        let compute = || {
            let mut masks = [0u64; 6];
            for p in self.players.iter() {
                if p.is_city_state() && p.alive {
                    masks[cs_kind_index(self.cs_type(&p.civ))] |= 1u64 << p.id;
                }
            }
            masks
        };
        let rules_ptr = Arc::as_ptr(&self.rules);
        let kind_masks = CS_KIND_MASKS_TLS.with(|cell| {
            let mut slots = cell.borrow_mut();
            if let Some(pos) = slots.iter().position(|slot| {
                slot.as_ref().is_some_and(|e| {
                    e.minor_alive_mask == minor_alive_mask
                        && e.civ_hash1 == h1
                        && e.civ_hash2 == h2
                        && std::ptr::eq(e.rules_weak.as_ptr(), rules_ptr)
                })
            }) {
                if pos != 0 {
                    slots[..=pos].rotate_right(1);
                }
                return slots[0].as_ref().unwrap().kind_masks;
            }
            let built = compute();
            slots.rotate_right(1);
            slots[0] = Some(CsKindMasksEntry {
                rules_weak: Arc::downgrade(&self.rules),
                minor_alive_mask,
                civ_hash1: h1,
                civ_hash2: h2,
                kind_masks: built,
            });
            built
        });
        (minor_alive_mask, kind_masks)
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

        if self.players.len() <= 64 {
            if let Some(war_mask) = self.war_mask_cached(pid) {
                let represented = if has_gov
                    && player
                        .governor_roster
                        .get_interned(crate::name!("amani"))
                        .is_some_and(|s| s.city.is_some() && self.turn >= s.disabled_until)
                {
                    self.established_governor_city(pid, crate::name!("amani"))
                        .and_then(|post| self.cities.get(&post))
                        .map(|post| post.owner)
                } else {
                    None
                };
                let mut seen_mask = 0u64;
                let mut t1_mask = 0u64;
                let mut t3_mask = 0u64;
                let mut t6_mask = 0u64;
                for minor in represented.into_iter().chain(self.emissary_minor(pid)) {
                    if minor < 64 {
                        let bit = 1u64 << minor;
                        seen_mask |= bit;
                        if (war_mask & bit) == 0 {
                            let envoys = self.envoys_at(pid, minor);
                            if envoys >= 1 {
                                t1_mask |= bit;
                                if envoys >= 3 {
                                    t3_mask |= bit;
                                    if envoys >= 6 {
                                        t6_mask |= bit;
                                    }
                                }
                            }
                        }
                    }
                }
                for &(minor, raw) in &player.envoys {
                    if minor >= 64 {
                        continue;
                    }
                    let bit = 1u64 << minor;
                    if (seen_mask & bit) != 0 {
                        continue;
                    }
                    seen_mask |= bit;
                    if raw >= 1 && (war_mask & bit) == 0 {
                        t1_mask |= bit;
                        if raw >= 3 {
                            t3_mask |= bit;
                            if raw >= 6 {
                                t6_mask |= bit;
                            }
                        }
                    }
                }
                let cached = if t1_mask == 0 {
                    Yields::default()
                } else {
                    let (minor_alive_mask, kind_masks) = self.minor_kind_masks();
                    let t1 = t1_mask & minor_alive_mask;
                    if t1 == 0 {
                        Yields::default()
                    } else {
                        let t3 = t3_mask & minor_alive_mask;
                        let t6 = t6_mask & minor_alive_mask;
                        let mut tiers = [[0u16; 3]; 6];
                        for k in 0..6 {
                            let km = kind_masks[k];
                            if (t1 & km) != 0 {
                                tiers[k][0] = (t1 & km).count_ones() as u16;
                                tiers[k][1] = (t3 & km).count_ones() as u16;
                                tiers[k][2] = (t6 & km).count_ones() as u16;
                            }
                        }
                        Self::envoy_yields_from_tiers(
                            &tiers,
                            has_palace,
                            mask,
                            worship,
                            mil_applies,
                            ind_applies,
                        )
                    }
                };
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
        // Both Governors can represent a seat with no stored Envoys.
        let represented = if player.governor_roster.is_empty() {
            None
        } else {
            self.established_governor_city(pid, crate::name!("amani"))
                .and_then(|post| self.cities.get(&post))
                .map(|post| post.owner)
        };
        let emissary = self.emissary_minor(pid);
        if represented.is_none() && emissary.is_none() && player.envoys.is_empty() {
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
            if !state.is_city_state() || !state.alive || self.is_at_war(pid, minor) {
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
        for (idx, &(minor, raw)) in player.envoys.iter().enumerate() {
            // Preserve `raw_envoys_at`'s first-match semantics if a fixture
            // ever records a minor twice.
            if player.envoys[..idx].iter().any(|&(prev, _)| prev == minor) {
                continue;
            }
            let envoys = if represented == Some(minor) || emissary == Some(minor) {
                self.envoys_at(pid, minor)
            } else {
                raw
            };
            add_minor(&mut yields, minor, envoys);
        }
        for minor in represented
            .into_iter()
            .chain(emissary.filter(|m| represented != Some(*m)))
        {
            if !player.envoys.iter().any(|&(m, _)| m == minor) {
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
            .filter(|state| state.is_city_state() && state.alive)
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
