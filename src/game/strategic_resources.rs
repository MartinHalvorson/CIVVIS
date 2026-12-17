//! Strategic resources: which tiles supply them, what an empire earns each
//! turn, and its stockpiles.
//!
//! Whether an improvement or a tile connects a resource
//! (`improvement_connects_resource`, `tile_connects_resource`); the
//! per-turn income, as the host reports it and as the engine models it
//! (`strategic_resource_rate`, `modeled_strategic_resource_rate`); the
//! stockpile and its capacity; and the turn's
//! `process_strategic_resources`, which banks income and burns the fuel
//! that power plants consume. The fuel profile itself is shared with
//! `game/power.rs` and stays in `game.rs`.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use super::*;
use std::sync::OnceLock;

#[derive(Clone, Copy)]
struct StrategicNames {
    horses: Name,
    iron: Name,
    niter: Name,
    coal: Name,
    oil: Name,
    aluminum: Name,
    uranium: Name,
    industry: Name,
    corporation: Name,
    strategic_resource_accumulation: Name,
    spaceport: Name,
    early_strategic_resource_rate: Name,
    industrial_strategic_resource_rate: Name,
    modern_strategic_resource_rate: Name,
    spaceport_aluminum: Name,
    iron_per_turn: Name,
    amani: Name,
}

impl StrategicNames {
    #[inline]
    fn get() -> &'static Self {
        static NAMES: OnceLock<StrategicNames> = OnceLock::new();
        NAMES.get_or_init(|| Self {
            horses: crate::name!("horses"),
            iron: crate::name!("iron"),
            niter: crate::name!("niter"),
            coal: crate::name!("coal"),
            oil: crate::name!("oil"),
            aluminum: crate::name!("aluminum"),
            uranium: crate::name!("uranium"),
            industry: crate::name!("industry"),
            corporation: crate::name!("corporation"),
            strategic_resource_accumulation: crate::name!("strategic_resource_accumulation"),
            spaceport: crate::name!("spaceport"),
            early_strategic_resource_rate: crate::name!("early_strategic_resource_rate"),
            industrial_strategic_resource_rate: crate::name!("industrial_strategic_resource_rate"),
            modern_strategic_resource_rate: crate::name!("modern_strategic_resource_rate"),
            spaceport_aluminum: crate::name!("spaceport_aluminum"),
            iron_per_turn: crate::name!("iron_per_turn"),
            amani: crate::name!("amani"),
        })
    }

    #[inline]
    fn standard_resources(&self) -> [Name; 7] {
        [
            self.horses,
            self.iron,
            self.niter,
            self.coal,
            self.oil,
            self.aluminum,
            self.uranium,
        ]
    }

    #[inline]
    fn standard_slot(&self, res: Name) -> Option<usize> {
        if res == self.horses {
            Some(0)
        } else if res == self.iron {
            Some(1)
        } else if res == self.niter {
            Some(2)
        } else if res == self.coal {
            Some(3)
        } else if res == self.oil {
            Some(4)
        } else if res == self.aluminum {
            Some(5)
        } else if res == self.uranium {
            Some(6)
        } else {
            None
        }
    }

    #[inline]
    fn resource_name(&self, res: &str) -> Name {
        match res {
            "horses" => self.horses,
            "iron" => self.iron,
            "niter" => self.niter,
            "coal" => self.coal,
            "oil" => self.oil,
            "aluminum" => self.aluminum,
            "uranium" => self.uranium,
            _ => Name::new(res),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct StrategicRateTlsKey {
    rules_ptr: usize,
    pid: u16,
    tiles_state_id: u64,
    tiles_len: u32,
    tech_bits: u128,
    civic_bits: u128,
    player_sig: u64,
    cities_sig: u64,
}

struct StrategicRateTlsEntry {
    key: StrategicRateTlsKey,
    rules_weak: std::sync::Weak<crate::rules::Rules>,
    /// Optional city-state id governed by Amani (so Tier-2 distant-tile survival
    /// invalidates on writes to tiles owned by that city-state too).
    amani_minor: Option<usize>,
    rates: [f64; 7],
}

thread_local! {
    static STRATEGIC_RATE_TLS: std::cell::RefCell<[Option<StrategicRateTlsEntry>; 32]> =
        const { std::cell::RefCell::new([const { None }; 32]) };
}

#[inline]
fn strategic_rate_audit_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("CIVVIS_STRATEGIC_RATE_AUDIT")
            .ok()
            .is_some_and(|v| !v.is_empty() && v != "0")
    })
}

impl Game {
    /// Whether an improvement is one of the ruleset-defined ways to connect
    /// the resource beneath it. Water alternates such as Offshore Oil Rigs on
    /// Oil and Fishing Boats on Amber live in `ImprovementSpec.resources`,
    /// while Industries and Corporations inherit their resource from the tile.
    #[inline]
    pub(super) fn improvement_connects_resource(&self, improvement: Name, resource: Name) -> bool {
        let Some(resource_spec) = self.rules.resources.get_interned(resource) else {
            return false;
        };
        let names = StrategicNames::get();
        resource_spec.improvement == improvement.as_str()
            || improvement == names.industry
            || improvement == names.corporation
            || self
                .rules
                .improvements
                .get_interned(improvement)
                .is_some_and(|spec| spec.resources.contains(&resource))
    }

    /// A resource connection is live only while the tile is unpillaged. City
    /// Centers connect their resource directly; every other tile must have a
    /// matching improvement under the shared ruleset predicate above.
    #[inline]
    pub(super) fn tile_connects_resource(
        &self,
        tile: &Tile,
        resource: Name,
        city_center: bool,
    ) -> bool {
        tile.resource == Some(resource)
            && !tile.pillaged
            && self.rules.resources.contains_name(resource)
            && (city_center
                || tile.improvement.is_some_and(|improvement| {
                    self.improvement_connects_resource(improvement, resource)
                }))
    }

    pub fn strategic_resource_rate(&self, pid: usize, res: &str) -> f64 {
        let modeled = self.modeled_strategic_resource_rate(pid, res);
        if self.observed_strategic_income_adjustments.is_empty() {
            return modeled;
        }
        let adjustment = self
            .observed_strategic_income_adjustments
            .get(&pid)
            .and_then(|rates| rates.get(&StrategicNames::get().resource_name(res)))
            .copied();
        adjustment.map_or(modeled, |delta| (modeled + delta).max(0.0))
    }

    #[inline]
    fn strategic_rate_tls_key(&self, pid: usize) -> Option<(StrategicRateTlsKey, Option<usize>)> {
        if self.query_memo.policy_reads_on.get() {
            return None;
        }
        let tiles_state_id = self.map.tiles.state_id();
        if tiles_state_id == 0 {
            return None;
        }
        let player = self.players.get(pid)?;
        if !player.attached_modifiers.is_empty() {
            return None;
        }
        let (tech_bits, civic_bits) = self.player_tech_civic_bits(pid)?;

        const MUL: u64 = 0x9E37_79B9_7F4A_7C15;
        let mix = |h: &mut u64, v: u64| {
            *h = (*h ^ v).wrapping_mul(MUL);
        };
        let mix_str = |h: &mut u64, s: &str| {
            let mut sh = 0xcbf2_9ce4_8422_2325u64 ^ (s.len() as u64);
            for &b in s.as_bytes() {
                sh = (sh ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
            }
            mix(h, sh);
        };

        let mut player_sig = u64::from(player.alive)
            | (u64::from(player.is_minor) << 1)
            | (u64::from(player.is_barbarian) << 2)
            | (u64::from(player.anarchy_turns) << 8)
            | ((player.techs.len() as u64) << 24)
            | ((player.civics.len() as u64) << 44);
        if let Some(gov) = player.government.as_deref() {
            mix_str(&mut player_sig, gov);
        }
        mix(&mut player_sig, player.policies.len() as u64);
        for &p in &player.policies {
            mix(&mut player_sig, u64::from(p.id()));
        }
        mix(&mut player_sig, player.governor_roster.len() as u64);
        if !player.governor_roster.is_empty() {
            for (&gname, gstate) in &player.governor_roster {
                let is_established = self
                    .established_roster_governor(pid, gname, gstate)
                    .is_some();
                let is_not_disabled = self.turn >= gstate.disabled_until;
                mix(&mut player_sig, u64::from(gname.id()));
                mix(
                    &mut player_sig,
                    (u64::from(gstate.city.unwrap_or(u32::MAX)) << 32)
                        | u64::from(is_established)
                        | (u64::from(is_not_disabled) << 1),
                );
                for promo in &gstate.promotions {
                    mix_str(&mut player_sig, promo.as_str());
                }
            }
        }
        let mut active_alliances = 0u64;
        if !player.alliances.is_empty() {
            for (&partner, a) in &player.alliances {
                if a.ends > self.turn {
                    active_alliances += 1;
                    mix(&mut player_sig, (partner as u64) ^ ((a.level as u64) << 16));
                    mix_str(&mut player_sig, a.kind.as_str());
                }
            }
        }
        mix(&mut player_sig, active_alliances);
        mix(&mut player_sig, player.envoys.len() as u64);
        let mut has_3_envoys = false;
        for &(cs, cnt) in &player.envoys {
            if cnt >= 3 {
                has_3_envoys = true;
            }
            mix(&mut player_sig, ((cs as u64) << 24) | (cnt as u64));
        }
        if !player.counters.rules().is_empty() {
            if let Some(&oil) = player.counters.rules().get("great_person:oil_per_turn") {
                mix(&mut player_sig, (oil as u64) ^ 0x55AA_55AA);
            }
        }
        player_sig ^= player_sig >> 29;

        let names = StrategicNames::get();
        let amani_minor = if !player.governor_roster.is_empty() {
            self.established_governor_city(pid, names.amani)
                .and_then(|cid| self.cities.get(&cid).map(|city| city.owner))
        } else {
            None
        };
        let mut cities_sig = self.cities.with_vision_stamps(|stamps| stamps.owned(pid));
        self.cities.with_ids_for_owner(pid, |cids| {
            mix(&mut cities_sig, cids.len() as u64);
            for &cid in cids {
                let Some(c) = self.cities.get(&cid) else {
                    continue;
                };
                mix(
                    &mut cities_sig,
                    (u64::from(c.id) << 32)
                        | (u64::from(c.encampment_pillaged) << 1)
                        | (c.districts.len() as u64),
                );
                for (d, _) in c.districts.iter() {
                    mix(&mut cities_sig, u64::from(d.id()));
                }
                mix(&mut cities_sig, c.buildings.len() as u64);
                for &b in &c.buildings {
                    mix(&mut cities_sig, u64::from(b.id()));
                }
                mix(&mut cities_sig, c.pillaged_buildings.len() as u64);
                for &b in &c.pillaged_buildings {
                    mix(&mut cities_sig, u64::from(b.id()));
                }
                mix(&mut cities_sig, c.wonders.len() as u64);
                for &w in c.wonders.keys() {
                    mix(&mut cities_sig, u64::from(w.id()));
                }
            }
        });
        if let Some(m) = amani_minor {
            mix(&mut cities_sig, (m as u64) ^ 0xA11A_11A1);
        }
        let has_active_alliances = active_alliances > 0;
        let may_have_cs = has_active_alliances
            || (!player.is_minor && player.alive && (has_3_envoys || amani_minor.is_some()));
        if may_have_cs {
            for minor in &self.players {
                if !minor.is_minor || minor.is_barbarian || !minor.alive {
                    continue;
                }
                let is_amani = amani_minor == Some(minor.id);
                let env = if has_3_envoys {
                    self.raw_envoys_at(pid, minor.id)
                } else {
                    0
                };
                let is_hattusa_ally = has_active_alliances && minor.civ == "Hattusa";
                if !is_amani && env < 3 && !is_hattusa_ally {
                    continue;
                }
                let suz = self.suzerain_of(minor.id);
                let linked = suz == Some(pid) || is_amani;
                mix(
                    &mut cities_sig,
                    ((minor.id as u64) << 48)
                        ^ ((suz.unwrap_or(usize::MAX) as u64) << 16)
                        ^ (env as u64),
                );
                if linked || is_hattusa_ally {
                    mix_str(&mut cities_sig, minor.civ.as_str());
                }
                if linked {
                    let owned = self
                        .cities
                        .with_vision_stamps(|stamps| stamps.owned(minor.id));
                    mix(&mut cities_sig, owned);
                }
            }
        }
        if !self.active_congress_effects.is_empty() {
            for eff in &self.active_congress_effects {
                if eff.expires > self.turn {
                    mix_str(&mut cities_sig, eff.resolution.as_str());
                    mix_str(&mut cities_sig, eff.outcome.as_str());
                    mix_str(&mut cities_sig, eff.target.as_str());
                }
            }
        }
        cities_sig ^= cities_sig >> 29;

        Some((
            StrategicRateTlsKey {
                rules_ptr: std::sync::Arc::as_ptr(&self.rules) as usize,
                pid: pid as u16,
                tiles_state_id,
                tiles_len: self.map.tiles.len() as u32,
                tech_bits,
                civic_bits,
                player_sig,
                cities_sig,
            },
            amani_minor,
        ))
    }

    #[inline]
    fn strategic_key_matches_ignoring_tiles(
        a: &StrategicRateTlsKey,
        b: &StrategicRateTlsKey,
    ) -> bool {
        a.rules_ptr == b.rules_ptr
            && a.pid == b.pid
            && a.tiles_len == b.tiles_len
            && a.tech_bits == b.tech_bits
            && a.civic_bits == b.civic_bits
            && a.player_sig == b.player_sig
            && a.cities_sig == b.cities_sig
    }

    fn distant_tile_writes_leave_strategic_rates_unchanged(
        &self,
        pid: usize,
        amani_minor: Option<usize>,
        prev_tiles_state_id: u64,
    ) -> bool {
        let Some(writes) = self
            .map
            .tiles
            .single_writes_since_state(prev_tiles_state_id)
        else {
            return false;
        };
        if writes.len() > 256 {
            return false;
        }
        let linked_mask = (self.players.len() <= 64).then(|| {
            let mut m = 1u64 << pid;
            if let Some(am) = amani_minor {
                if am < 64 {
                    m |= 1u64 << am;
                }
            }
            for minor in &self.players {
                if minor.is_minor && !minor.is_barbarian && self.suzerain_of(minor.id) == Some(pid)
                {
                    m |= 1u64 << minor.id;
                }
            }
            m
        });
        let tiles = self.map.tiles.values().as_slice();
        for &(_, _, pos_opt) in writes {
            let Some(wpos) = pos_opt else {
                return false;
            };
            let Some(widx) = self.map.tiles.index_of(wpos) else {
                return false;
            };
            if let Some(towner) = tiles[widx]
                .owner_city
                .and_then(|ocid| self.cities.owner_of(ocid))
            {
                if let Some(mask) = linked_mask {
                    if (mask & (1u64 << towner)) != 0 {
                        return false;
                    }
                } else if towner == pid
                    || amani_minor == Some(towner)
                    || self.suzerain_of(towner) == Some(pid)
                {
                    return false;
                }
            }
        }
        true
    }

    fn modeled_standard_strategic_rates_cached(&self, pid: usize) -> Option<[f64; 7]> {
        if self.query_memo.policy_reads_on.get() {
            return None;
        }
        let tiles_state_id = self.map.tiles.state_id();
        if tiles_state_id == 0 {
            return None;
        }
        let player = self.players.get(pid)?;
        if !player.attached_modifiers.is_empty() {
            return None;
        }
        let (key, amani_minor) = self.strategic_rate_tls_key(pid)?;
        let hit = STRATEGIC_RATE_TLS.with(|cell| {
            let mut slots = cell.borrow_mut();
            // Pass 1: exact match before walking tile write logs.
            for (pos, slot) in slots.iter().enumerate() {
                if let Some(e) = slot.as_ref() {
                    if e.key == key && e.rules_weak.strong_count() > 0 {
                        let val = e.rates;
                        if pos != 0 {
                            slots[..=pos].rotate_right(1);
                        }
                        return Some(val);
                    }
                }
            }
            // Pass 2: Tier-2 distant-write reconciliation on the same board chain.
            for (pos, slot) in slots.iter_mut().enumerate() {
                let Some(e) = slot.as_mut() else {
                    continue;
                };
                if e.rules_weak.strong_count() == 0
                    || e.amani_minor != amani_minor
                    || !Self::strategic_key_matches_ignoring_tiles(&e.key, &key)
                {
                    continue;
                }
                if self.distant_tile_writes_leave_strategic_rates_unchanged(
                    pid,
                    amani_minor,
                    e.key.tiles_state_id,
                ) {
                    e.key.tiles_state_id = key.tiles_state_id;
                    let val = e.rates;
                    if pos != 0 {
                        slots[..=pos].rotate_right(1);
                    }
                    return Some(val);
                }
            }
            None
        });
        if let Some(rates) = hit {
            return Some(rates);
        }
        let rates = self.modeled_standard_strategic_rates_uncached(pid);
        let rules_weak = std::sync::Arc::downgrade(&self.rules);
        STRATEGIC_RATE_TLS.with(|cell| {
            let mut slots = cell.borrow_mut();
            // Replace an existing dead slot or a strictly older state on the
            // same board chain so authoritative `self` and redacted views
            // never evict one another.
            let replace_idx = slots.iter().position(|s| {
                s.as_ref().is_none_or(|e| {
                    e.rules_weak.strong_count() == 0
                        || (e.key.pid == key.pid
                            && e.key.rules_ptr == key.rules_ptr
                            && e.key.tiles_state_id != key.tiles_state_id
                            && self
                                .map
                                .tiles
                                .single_writes_since_state(e.key.tiles_state_id)
                                .is_some())
                })
            });
            match replace_idx {
                Some(idx) => {
                    slots[idx] = Some(StrategicRateTlsEntry {
                        key,
                        rules_weak,
                        amani_minor,
                        rates,
                    });
                    if idx != 0 {
                        slots[..=idx].rotate_right(1);
                    }
                }
                None => {
                    slots.rotate_right(1);
                    slots[0] = Some(StrategicRateTlsEntry {
                        key,
                        rules_weak,
                        amani_minor,
                        rates,
                    });
                }
            }
        });
        Some(rates)
    }

    pub(super) fn modeled_strategic_resource_rate(&self, pid: usize, res: &str) -> f64 {
        let names = StrategicNames::get();
        let resource = names.resource_name(res);
        if let Some(slot) = names.standard_slot(resource) {
            if let Some(rates) = self.modeled_standard_strategic_rates_cached(pid) {
                let cached = rates[slot];
                if strategic_rate_audit_enabled() {
                    let fresh = self.modeled_strategic_resource_rate_uncached(pid, res);
                    assert_eq!(
                        cached.to_bits(),
                        fresh.to_bits(),
                        "strategic_resource_rate TLS mismatch pid={pid} res={res} turn={}",
                        self.turn
                    );
                }
                return cached;
            }
        }
        self.modeled_strategic_resource_rate_uncached(pid, res)
    }

    fn modeled_strategic_resource_rate_uncached(&self, pid: usize, res: &str) -> f64 {
        let names = StrategicNames::get();
        let resource = names.resource_name(res);
        let Some(resource_spec) = self.rules.resources.get_interned(resource) else {
            return 0.0;
        };
        let bits = self.player_tech_civic_bits(pid);
        if !self.unlocked_with_bits(pid, bits, &resource_spec.tech, &resource_spec.civic) {
            return 0.0;
        }
        let player = &self.players[pid];
        let is_major = !player.is_minor && !player.is_barbarian;
        let can_have_cs_bonus = !player.is_minor || !player.alliances.is_empty();
        let has_governors = !player.governor_roster.is_empty();
        let accumulation_effect = names.strategic_resource_accumulation;
        let spaceport_family = names.spaceport;
        let check_spaceport = resource == names.aluminum;
        let mut has_spaceport = false;
        let mut improved = 0.0;
        let mut government_improved = 0.0;
        let mut governor_accumulation = 0.0;
        let mut building = 0.0;
        let map_tiles = self.map.tiles.values().as_slice();
        let grid = &self.map.tiles;
        let dense = grid.is_complete_dense();
        let slots = grid.slot_slice();
        let width = self.map.width;
        let height = self.map.height;
        let industry = names.industry;
        let corporation = names.corporation;
        let req_imp =
            (!resource_spec.improvement.is_empty()).then(|| Name::new(&resource_spec.improvement));
        self.cities.with_ids_for_owner(pid, |cids| {
            for &cid in cids {
                let c = &self.cities[&cid];
                if check_spaceport
                    && !has_spaceport
                    && !c.districts.is_empty()
                    && self.city_has_district_family(c, spaceport_family)
                {
                    has_spaceport = true;
                }
                let mut city_connected = false;
                let mut city_gov_accum: Option<f64> = None;
                for &pos in &c.owned_tiles {
                    let tile = if dense {
                        let (col, row) = crate::hex::axial_to_offset(pos.0, pos.1);
                        if col >= 0 && col < width && row >= 0 && row < height {
                            &map_tiles[slots[(row * width + col) as usize] as usize]
                        } else {
                            &grid[&pos]
                        }
                    } else {
                        match grid.index_of(pos) {
                            Some(index) => &map_tiles[index],
                            None => &grid[&pos],
                        }
                    };
                    if tile.resource != Some(resource) || tile.pillaged {
                        continue;
                    }
                    let imp_connects = tile.improvement.is_some_and(|improvement| {
                        req_imp == Some(improvement)
                            || improvement == industry
                            || improvement == corporation
                            || self
                                .rules
                                .improvements
                                .get_interned(improvement)
                                .is_some_and(|imp_spec| imp_spec.resources.contains(&resource))
                    });
                    if imp_connects || pos == c.pos {
                        city_connected = true;
                        improved += 1.0;
                        if imp_connects {
                            government_improved += 1.0;
                        }
                        if has_governors {
                            governor_accumulation += *city_gov_accum.get_or_insert_with(|| {
                                self.governor_effect(pid, c.id, accumulation_effect)
                            });
                        }
                    }
                }
                if city_connected && !c.buildings.is_empty() {
                    building += self.city_building_effect(c, accumulation_effect);
                }
            }
        });
        let extra = if improved > 0.0 {
            if resource == names.horses || resource == names.iron {
                self.policy_effect(pid, names.early_strategic_resource_rate)
            } else if resource == names.niter || resource == names.coal {
                self.policy_effect(pid, names.industrial_strategic_resource_rate)
            } else if resource == names.oil || resource == names.aluminum {
                self.policy_effect(pid, names.modern_strategic_resource_rate)
            } else {
                0.0
            }
        } else {
            0.0
        };
        let spaceport = if has_spaceport {
            self.policy_effect(pid, names.spaceport_aluminum)
        } else {
            0.0
        };
        let wonder = if resource == names.iron && self.cities.player_has_any_wonder(pid) {
            self.empire_wonder_effect(pid, names.iron_per_turn)
        } else {
            0.0
        };
        // Gathering Storm sources do not all accumulate at one unit per turn:
        // Horses/Iron/Niter/Aluminum produce 2, while Coal/Oil/Uranium produce 3.
        // The three resource policies add one to each improved source.
        let base = if resource == names.horses
            || resource == names.iron
            || resource == names.niter
            || resource == names.aluminum
        {
            2.0
        } else if resource == names.coal || resource == names.oil || resource == names.uranium {
            3.0
        } else {
            0.0
        };
        let amani_minor = if base > 0.0 && has_governors {
            self.established_governor_city(pid, names.amani)
                .and_then(|cid| self.cities.get(&cid).map(|city| city.owner))
        } else {
            None
        };
        let suzerain_city_states = if base > 0.0
            && is_major
            && (amani_minor.is_some() || player.envoys.iter().any(|&(_, n)| n >= 3))
        {
            self.players
                .iter()
                .filter(|minor| {
                    minor.alive
                        && minor.is_minor
                        && !minor.is_barbarian
                        && (amani_minor == Some(minor.id) || self.raw_envoys_at(pid, minor.id) >= 3)
                        && self.suzerain_of(minor.id) == Some(pid)
                })
                .map(|minor| self.connected_resource_count_unchecked(minor.id, res) as f64 * base)
                .sum::<f64>()
        } else {
            0.0
        };
        let amani = if base > 0.0 && amani_minor.is_some() {
            self.amani_city_state_for_effect(pid, "city_state_resource_access")
                .map(|(_, minor)| {
                    let mut sources = 0usize;
                    self.cities.with_ids_for_owner(minor, |cids| {
                        for &cid in cids {
                            let city = &self.cities[&cid];
                            for &position in &city.owned_tiles {
                                let tile = match self.map.tiles.index_of(position) {
                                    Some(index) => &map_tiles[index],
                                    None => &self.map.tiles[&position],
                                };
                                if self.tile_connects_resource(tile, resource, position == city.pos)
                                {
                                    sources += 1;
                                }
                            }
                        }
                    });
                    // Foreign Investor supplies the assigned state's resources
                    // without Suzerainty. If Amani also makes us Suzerain, this
                    // becomes the second copy; the ordinary Suzerain copy is
                    // accounted for above.
                    sources as f64 * base
                })
                .unwrap_or(0.0)
        } else {
            0.0
        };
        let hattusa = if improved == 0.0
            && can_have_cs_bonus
            && (!player.alliances.is_empty()
                || (!player.is_minor
                    && player.alive
                    && (amani_minor.is_some() || player.envoys.iter().any(|&(_, n)| n >= 3))))
            && self.grants_city_state_unique_bonus(pid, "Hattusa")
        {
            2.0
        } else {
            0.0
        };
        let great_person = if resource == names.oil && !player.counters.rules().is_empty() {
            player
                .counters
                .rules()
                .get("great_person:oil_per_turn")
                .copied()
                .unwrap_or(0) as f64
        } else {
            0.0
        };
        let government_bonus = if government_improved > 0.0 {
            government_improved * self.gov_effects(pid).improved_strategic_resource_rate
        } else {
            0.0
        };
        improved * (base + extra)
            + government_bonus
            + governor_accumulation
            + spaceport
            + wonder
            + building
            + suzerain_city_states
            + amani
            + hattusa
            + great_person
    }

    /// Compute [`Self::modeled_strategic_resource_rate`] for several unlocked
    /// strategic resources in a single pass over `pid`'s cities and owned tiles.
    pub(super) fn modeled_strategic_resource_rates_batch(
        &self,
        pid: usize,
        resources: &[Name],
    ) -> Vec<(Name, f64)> {
        if resources.is_empty() {
            return Vec::new();
        }
        let names = StrategicNames::get();
        if resources.iter().all(|&r| names.standard_slot(r).is_some()) {
            if let Some(rates) = self.modeled_standard_strategic_rates_cached(pid) {
                let out: Vec<(Name, f64)> = resources
                    .iter()
                    .map(|&r| (r, rates[names.standard_slot(r).unwrap()]))
                    .collect();
                if strategic_rate_audit_enabled() {
                    let fresh =
                        self.modeled_strategic_resource_rates_batch_uncached(pid, resources);
                    for ((n1, v1), (n2, v2)) in out.iter().zip(fresh.iter()) {
                        assert_eq!(n1, n2);
                        assert_eq!(
                            v1.to_bits(),
                            v2.to_bits(),
                            "strategic_resource_rates_batch TLS mismatch pid={pid} res={n1} turn={}",
                            self.turn
                        );
                    }
                }
                return out;
            }
        }
        self.modeled_strategic_resource_rates_batch_uncached(pid, resources)
    }

    fn modeled_standard_strategic_rates_uncached(&self, pid: usize) -> [f64; 7] {
        let std_res = StrategicNames::get().standard_resources();
        let mut rates = [0.0f64; 7];
        self.modeled_strategic_resource_rates_into(pid, &std_res, &mut rates);
        rates
    }

    fn modeled_strategic_resource_rates_batch_uncached(
        &self,
        pid: usize,
        resources: &[Name],
    ) -> Vec<(Name, f64)> {
        if resources.is_empty() {
            return Vec::new();
        }
        if resources.len() == 1 || resources.len() > 8 {
            return resources
                .iter()
                .map(|&r| (r, self.modeled_strategic_resource_rate(pid, r.as_str())))
                .collect();
        }
        let mut totals = [0.0f64; 8];
        self.modeled_strategic_resource_rates_into(pid, resources, &mut totals[..resources.len()]);
        resources
            .iter()
            .enumerate()
            .map(|(i, &r)| (r, totals[i]))
            .collect()
    }

    fn modeled_strategic_resource_rates_into(
        &self,
        pid: usize,
        resources: &[Name],
        out: &mut [f64],
    ) {
        let n = resources.len();
        let names = StrategicNames::get();
        let bits = self.player_tech_civic_bits(pid);
        let mut unlocked = [false; 8];
        let mut req_imp = [None; 8];
        let mut base = [0.0f64; 8];
        let mut any_unlocked = false;
        let mut check_spaceport = false;
        for (i, &res) in resources.iter().enumerate() {
            let Some(spec) = self.rules.resources.get_interned(res) else {
                continue;
            };
            if !self.unlocked_with_bits(pid, bits, &spec.tech, &spec.civic) {
                continue;
            }
            unlocked[i] = true;
            any_unlocked = true;
            req_imp[i] = (!spec.improvement.is_empty()).then(|| Name::new(&spec.improvement));
            base[i] = if res == names.horses
                || res == names.iron
                || res == names.niter
                || res == names.aluminum
            {
                2.0
            } else if res == names.coal || res == names.oil || res == names.uranium {
                3.0
            } else {
                0.0
            };
            if res == names.aluminum {
                check_spaceport = true;
            }
        }
        if !any_unlocked {
            for v in out.iter_mut() {
                *v = 0.0;
            }
            return;
        }
        let player = &self.players[pid];
        let is_major = !player.is_minor && !player.is_barbarian;
        let can_have_cs_bonus = !player.is_minor || !player.alliances.is_empty();
        let has_governors = !player.governor_roster.is_empty();
        let accumulation_effect = names.strategic_resource_accumulation;
        let spaceport_family = names.spaceport;
        let mut has_spaceport = false;
        let mut improved = [0.0f64; 8];
        let mut government_improved = [0.0f64; 8];
        let mut governor_accumulation = [0.0f64; 8];
        let mut building = [0.0f64; 8];
        let map_tiles = self.map.tiles.values().as_slice();
        let grid = &self.map.tiles;
        let dense = grid.is_complete_dense();
        let slots = grid.slot_slice();
        let width = self.map.width;
        let height = self.map.height;
        let industry = names.industry;
        let corporation = names.corporation;
        self.cities.with_ids_for_owner(pid, |cids| {
            for &cid in cids {
                let c = &self.cities[&cid];
                if check_spaceport
                    && !has_spaceport
                    && !c.districts.is_empty()
                    && self.city_has_district_family(c, spaceport_family)
                {
                    has_spaceport = true;
                }
                let mut city_connected = [false; 8];
                let mut any_city_connected = false;
                let mut city_gov_accum: Option<f64> = None;
                for &pos in &c.owned_tiles {
                    let tile = if dense {
                        let (col, row) = crate::hex::axial_to_offset(pos.0, pos.1);
                        if col >= 0 && col < width && row >= 0 && row < height {
                            &map_tiles[slots[(row * width + col) as usize] as usize]
                        } else {
                            &grid[&pos]
                        }
                    } else {
                        match grid.index_of(pos) {
                            Some(index) => &map_tiles[index],
                            None => &grid[&pos],
                        }
                    };
                    let Some(tres) = tile.resource else {
                        continue;
                    };
                    if tile.pillaged {
                        continue;
                    }
                    let mut slot_idx = usize::MAX;
                    for (i, &res) in resources.iter().enumerate() {
                        if unlocked[i] && tres == res {
                            slot_idx = i;
                            break;
                        }
                    }
                    if slot_idx == usize::MAX {
                        continue;
                    }
                    let resource = resources[slot_idx];
                    let imp_connects = tile.improvement.is_some_and(|improvement| {
                        req_imp[slot_idx] == Some(improvement)
                            || improvement == industry
                            || improvement == corporation
                            || self
                                .rules
                                .improvements
                                .get_interned(improvement)
                                .is_some_and(|imp_spec| imp_spec.resources.contains(&resource))
                    });
                    if imp_connects || pos == c.pos {
                        city_connected[slot_idx] = true;
                        any_city_connected = true;
                        improved[slot_idx] += 1.0;
                        if imp_connects {
                            government_improved[slot_idx] += 1.0;
                        }
                        if has_governors {
                            governor_accumulation[slot_idx] +=
                                *city_gov_accum.get_or_insert_with(|| {
                                    self.governor_effect(pid, c.id, accumulation_effect)
                                });
                        }
                    }
                }
                if any_city_connected && !c.buildings.is_empty() {
                    let b_accum = self.city_building_effect(c, accumulation_effect);
                    if b_accum != 0.0 {
                        for i in 0..n {
                            if city_connected[i] {
                                building[i] += b_accum;
                            }
                        }
                    }
                }
            }
        });

        let any_positive_base = (0..n).any(|i| unlocked[i] && base[i] > 0.0);
        let amani_minor = if any_positive_base && has_governors {
            self.established_governor_city(pid, names.amani)
                .and_then(|cid| self.cities.get(&cid).map(|city| city.owner))
        } else {
            None
        };
        let has_3_envoys = player.envoys.iter().any(|&(_, count)| count >= 3);
        // Single-pass scan over suzerained minors and Amani's minor, eliminating
        // up to 7x redundant tile walks per batch miss and avoiding heap allocs.
        let mut suzerain_rates = [0.0f64; 8];
        if any_positive_base && is_major && (amani_minor.is_some() || has_3_envoys) {
            for minor in &self.players {
                if minor.alive
                    && minor.is_minor
                    && !minor.is_barbarian
                    && (amani_minor == Some(minor.id) || self.raw_envoys_at(pid, minor.id) >= 3)
                    && self.suzerain_of(minor.id) == Some(pid)
                {
                    let mut minor_counts = [0i32; 8];
                    self.cities.with_ids_for_owner(minor.id, |cids| {
                        for &cid in cids {
                            let city = &self.cities[&cid];
                            for &position in &city.owned_tiles {
                                let tile = if dense {
                                    let (col, row) =
                                        crate::hex::axial_to_offset(position.0, position.1);
                                    if col >= 0 && col < width && row >= 0 && row < height {
                                        &map_tiles[slots[(row * width + col) as usize] as usize]
                                    } else {
                                        &grid[&position]
                                    }
                                } else {
                                    match grid.index_of(position) {
                                        Some(index) => &map_tiles[index],
                                        None => &grid[&position],
                                    }
                                };
                                let Some(tres) = tile.resource else {
                                    continue;
                                };
                                if tile.pillaged {
                                    continue;
                                }
                                for (i, &res) in resources.iter().enumerate() {
                                    if unlocked[i] && base[i] > 0.0 && tres == res {
                                        let connects = position == city.pos
                                            || tile.improvement.is_some_and(|improvement| {
                                                req_imp[i] == Some(improvement)
                                                    || improvement == industry
                                                    || improvement == corporation
                                                    || self
                                                        .rules
                                                        .improvements
                                                        .get_interned(improvement)
                                                        .is_some_and(|imp_spec| {
                                                            imp_spec.resources.contains(&res)
                                                        })
                                            });
                                        if connects {
                                            minor_counts[i] += 1;
                                        }
                                        break;
                                    }
                                }
                            }
                        }
                    });
                    for i in 0..n {
                        if minor_counts[i] > 0 {
                            suzerain_rates[i] += minor_counts[i] as f64 * base[i];
                        }
                    }
                }
            }
        }
        let mut amani_counts = [0usize; 8];
        if any_positive_base && amani_minor.is_some() {
            if let Some((_, minor)) =
                self.amani_city_state_for_effect(pid, "city_state_resource_access")
            {
                self.cities.with_ids_for_owner(minor, |cids| {
                    for &cid in cids {
                        let city = &self.cities[&cid];
                        for &position in &city.owned_tiles {
                            let tile = if dense {
                                let (col, row) =
                                    crate::hex::axial_to_offset(position.0, position.1);
                                if col >= 0 && col < width && row >= 0 && row < height {
                                    &map_tiles[slots[(row * width + col) as usize] as usize]
                                } else {
                                    &grid[&position]
                                }
                            } else {
                                match grid.index_of(position) {
                                    Some(index) => &map_tiles[index],
                                    None => &grid[&position],
                                }
                            };
                            let Some(tres) = tile.resource else {
                                continue;
                            };
                            if tile.pillaged {
                                continue;
                            }
                            for (i, &res) in resources.iter().enumerate() {
                                if unlocked[i] && base[i] > 0.0 && tres == res {
                                    if self.tile_connects_resource(tile, res, position == city.pos)
                                    {
                                        amani_counts[i] += 1;
                                    }
                                    break;
                                }
                            }
                        }
                    }
                });
            }
        }
        let mut hattusa_cached: Option<bool> = None;
        let may_have_hattusa = can_have_cs_bonus
            && (!player.alliances.is_empty()
                || (!player.is_minor && player.alive && (amani_minor.is_some() || has_3_envoys)));
        let mut gov_rate: Option<f64> = None;
        for (i, &resource) in resources.iter().enumerate() {
            if !unlocked[i] {
                out[i] = 0.0;
                continue;
            }
            let extra = if improved[i] > 0.0 {
                if resource == names.horses || resource == names.iron {
                    self.policy_effect(pid, names.early_strategic_resource_rate)
                } else if resource == names.niter || resource == names.coal {
                    self.policy_effect(pid, names.industrial_strategic_resource_rate)
                } else if resource == names.oil || resource == names.aluminum {
                    self.policy_effect(pid, names.modern_strategic_resource_rate)
                } else {
                    0.0
                }
            } else {
                0.0
            };
            let spaceport = if resource == names.aluminum && has_spaceport {
                self.policy_effect(pid, names.spaceport_aluminum)
            } else {
                0.0
            };
            let wonder = if resource == names.iron && self.cities.player_has_any_wonder(pid) {
                self.empire_wonder_effect(pid, names.iron_per_turn)
            } else {
                0.0
            };
            let suzerain_city_states = suzerain_rates[i];
            let amani = amani_counts[i] as f64 * base[i];
            let hattusa = if improved[i] == 0.0
                && may_have_hattusa
                && *hattusa_cached
                    .get_or_insert_with(|| self.grants_city_state_unique_bonus(pid, "Hattusa"))
            {
                2.0
            } else {
                0.0
            };
            let great_person = if resource == names.oil && !player.counters.rules().is_empty() {
                player
                    .counters
                    .rules()
                    .get("great_person:oil_per_turn")
                    .copied()
                    .unwrap_or(0) as f64
            } else {
                0.0
            };
            let government_bonus = if government_improved[i] > 0.0 {
                government_improved[i]
                    * *gov_rate.get_or_insert_with(|| {
                        self.gov_effects(pid).improved_strategic_resource_rate
                    })
            } else {
                0.0
            };
            out[i] = improved[i] * (base[i] + extra)
                + government_bonus
                + governor_accumulation[i]
                + spaceport
                + wonder
                + building[i]
                + suzerain_city_states
                + amani
                + hattusa
                + great_person;
        }
    }

    /// Gathering Storm Resource_Consumption.StockpileCap is 50 for every
    /// accumulating resource. The host scales both this and the building
    /// grants. On Online speed civvis-t11-20261207T003440Z went from 33
    /// Niter at +8 to 40 with three grants, and England in
    /// civvis-t11-20261213T130646Z held 30 Horses with one Lighthouse.
    pub fn strategic_stockpile_capacity(&self, pid: usize) -> f64 {
        let english = self.players[pid].civ == "England";
        let mut capacity = 50.0;
        let stockpile_eff = crate::name!("strategic_stockpile");
        let eng_buildings = [
            crate::name!("lighthouse"),
            crate::name!("shipyard"),
            crate::name!("seaport"),
        ];
        self.cities.with_ids_for_owner(pid, |cids| {
            for &cid in cids {
                let city = &self.cities[&cid];
                if !city.buildings.is_empty() {
                    capacity += self.city_building_effect(city, stockpile_eff);
                    if english {
                        // TRAIT_CIVILIZATION_INDUSTRIAL_REVOLUTION grants
                        // TRAIT_ADJUST_{LIGHTHOUSE,SHIPYARD,SEAPORT}_STOCKPILE_CAP.
                        for building in eng_buildings {
                            if self.city_has_active_building_family(city, building) {
                                capacity += 10.0;
                            }
                        }
                    }
                }
            }
        });
        self.game_speed.scale(capacity).floor()
    }

    pub fn strategic_stockpile(&self, pid: usize, resource: impl AsName) -> f64 {
        self.players[pid]
            .strategic_resources
            .get(&resource.as_name())
            .copied()
            .unwrap_or(0.0)
    }

    /// Accumulate improved strategic resources, then pay fuel maintenance.
    /// Every unit using an under-supplied fuel receives the same -1 Strength
    /// per unpaid unit, capped at -20, matching Gathering Storm's shortage rule.
    pub(super) fn process_strategic_resources(&mut self, pid: usize) {
        if self.players[pid].is_barbarian {
            self.players[pid].strategic_resource_shortages.clear();
            return;
        }
        let mut resources_buf = [StrategicNames::get().horses; 16];
        let mut n_res = 0usize;
        let mut overflow_res: Vec<Name> = Vec::new();
        for (&resource, spec) in self.rules.resources.iter() {
            if spec.class == "strategic" {
                if n_res < resources_buf.len() && overflow_res.is_empty() {
                    resources_buf[n_res] = resource;
                    n_res += 1;
                } else {
                    if overflow_res.is_empty() {
                        overflow_res.extend_from_slice(&resources_buf[..n_res]);
                    }
                    overflow_res.push(resource);
                }
            }
        }
        let resources: &[Name] = if overflow_res.is_empty() {
            &resources_buf[..n_res]
        } else {
            &overflow_res
        };
        let capacity = self.strategic_stockpile_capacity(pid);
        let mut demands_buf = [0.0f64; 16];
        let mut overflow_demands: Vec<f64> = if overflow_res.is_empty() {
            Vec::new()
        } else {
            vec![0.0; overflow_res.len()]
        };
        let demands: &mut [f64] = if overflow_res.is_empty() {
            &mut demands_buf[..n_res]
        } else {
            &mut overflow_demands
        };
        self.units.with_owner_ids(pid, |uids| {
            for &uid in uids {
                let unit = &self.units[&uid];
                if unit.free_upkeep {
                    continue;
                }
                let spec = &self.rules.units[unit.kind];
                if let Some(req) = spec.requires_resource.as_deref() {
                    if spec.resource_maintenance != 0.0 {
                        for (i, &res) in resources.iter().enumerate() {
                            if res.as_str() == req {
                                demands[i] += spec.resource_maintenance;
                                break;
                            }
                        }
                    }
                }
            }
        });
        let mut accumulated_buf = [0.0f64; 16];
        let mut overflow_acc: Vec<f64> = if overflow_res.is_empty() {
            Vec::new()
        } else {
            vec![0.0; overflow_res.len()]
        };
        let accumulated: &mut [f64] = if overflow_res.is_empty() {
            &mut accumulated_buf[..n_res]
        } else {
            &mut overflow_acc
        };
        let mut plant_emissions_buf = [0.0f64; 16];
        let mut overflow_em: Vec<f64> = if overflow_res.is_empty() {
            Vec::new()
        } else {
            vec![0.0; overflow_res.len()]
        };
        let plant_emissions: &mut [f64] = if overflow_res.is_empty() {
            &mut plant_emissions_buf[..n_res]
        } else {
            &mut overflow_em
        };
        for (i, &resource) in resources.iter().enumerate() {
            accumulated[i] = (self.strategic_stockpile(pid, resource)
                + self.strategic_resource_rate(pid, resource.as_str()))
            .min(capacity);
            plant_emissions[i] = self
                .fuel_resource_profile(resource.as_str())
                .map_or(0.0, |(_, power, co2, _)| power * co2);
        }
        let unit_co2_mult =
            (1.0 - self.tree_effect(pid, "unit_co2_reduction_pct") / 100.0).max(0.0);
        let player = &mut self.players[pid];
        let mut maintenance_emissions = 0.0;
        player.strategic_resource_shortages.clear();
        for (i, &resource) in resources.iter().enumerate() {
            let acc = accumulated[i];
            let demand = demands[i];
            let paid = acc.min(demand);
            maintenance_emissions += paid * plant_emissions[i] * 0.5 * unit_co2_mult;
            player.strategic_resources.insert(resource, acc - paid);
            let unpaid = (demand - paid).ceil() as i32;
            if unpaid > 0 {
                player
                    .strategic_resource_shortages
                    .insert(resource, unpaid.min(20));
            }
        }
        player.co2_emissions += maintenance_emissions;
        self.process_power(pid);
    }
}
