//! Loyalty: how loyal each city is, and what happens when it is lost.
//!
//! `loyalty_change_for_city` and its pressure breakdown, `city_loyalty_per_turn`,
//! the effects of happiness and of friends on loyalty, the yield and growth
//! multipliers loyalty applies, a city's `loyalty_state`, and the turn's
//! `process_loyalty`. When a city declares independence, the Free City
//! player and its defenders come from here too.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

mod asked_to_join;
mod captured_and_governed;
mod claims;
pub mod rebels;

use super::notes::{NoNotes, Paid, PaidBy, Tally};
use super::*;
use crate::shared_sort::SharedSort;
use std::sync::OnceLock;

/// XP1/xp1__rise_and_fall.sql removes the building requirement and both
/// later tiers. The one remaining modifier applies to every city.
const BBG_PRESLAV_LOYALTY: f64 = 40.0;

/// Format `n` into a stack buffer as ASCII decimal with zero heap allocation.
#[inline]
fn fmt_usize_stack(mut n: usize, buf: &mut [u8; 20]) -> &str {
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    // SAFETY: `buf[i..]` contains only ASCII digits `b'0'..=b'9'`.
    unsafe { std::str::from_utf8_unchecked(&buf[i..]) }
}

/// The melee units a city that revolts over its Loyalty stands up at once.
const FREE_CITY_DEFENDERS: usize = 2;

/// Tiles a Governor's Loyalty reaches: `CITIZEN_IDENTITY_PRESSURE_RADIUS_CUTOFF`.
/// The Civilopedia's "within 9 tiles" is right for Citizens, who weigh nothing
/// at the tenth. Garrison Commander's 4 is paid there in full.
pub(super) const GOVERNOR_REACH: i32 = 10;

#[inline]
fn speculative_loyalty_audit_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("CIVVIS_SPECULATIVE_LOYALTY_AUDIT")
            .ok()
            .is_some_and(|v| !v.is_empty() && v != "0")
    })
}

struct LoyaltyNames {
    governor_loyalty: Name,
    governor_loyalty_per_title: Name,
    no_governor_loyalty: Name,
    nearby_city_loyalty: Name,
    garrison_loyalty: Name,
    formation_garrison_loyalty: Name,
    amani: Name,
    foreign_city_loyalty: Name,
    barracks: Name,
    stable: Name,
    armory: Name,
    military_academy: Name,
    mission: Name,
    foreign_continent_city_loyalty: Name,
    city_loyalty: Name,
    regional_full_loyalty_range: Name,
}

#[inline]
fn loyalty_names() -> &'static LoyaltyNames {
    static NAMES: OnceLock<LoyaltyNames> = OnceLock::new();
    NAMES.get_or_init(|| LoyaltyNames {
        governor_loyalty: Name::new("governor_loyalty"),
        governor_loyalty_per_title: Name::new("governor_loyalty_per_title"),
        no_governor_loyalty: Name::new("no_governor_loyalty"),
        nearby_city_loyalty: Name::new("nearby_city_loyalty"),
        garrison_loyalty: Name::new("garrison_loyalty"),
        formation_garrison_loyalty: Name::new("formation_garrison_loyalty"),
        amani: Name::new("amani"),
        foreign_city_loyalty: Name::new("foreign_city_loyalty"),
        barracks: Name::new("barracks"),
        stable: Name::new("stable"),
        armory: Name::new("armory"),
        military_academy: Name::new("military_academy"),
        mission: Name::new("mission"),
        foreign_continent_city_loyalty: Name::new("foreign_continent_city_loyalty"),
        city_loyalty: Name::new("city_loyalty"),
        regional_full_loyalty_range: Name::new("regional_full_loyalty_range"),
    })
}

/// Empire-wide loyalty terms invariant across all cities of `pid` within one
/// read-only sweep (`player_decision_view_inner`, `process_loyalty`, settler
/// loyalty forecasting).
pub(crate) struct LoyaltyEmpireCtx {
    no_gov_loyalty: f64,
    loyalty_posts: Vec<(Pos, f64)>,
    amani_sources: Vec<(Pos, f64)>,
    toqui: Vec<captured_and_governed::ToquiReach>,
    wonder_protectors: Vec<(Pos, i32)>,
    regional_wonders: Vec<(Pos, i32, f64)>,
    preslav: bool,
    /// Eleanor's cities that weigh on this empire's: `game/leader_reach.rs`.
    courts: Vec<(Pos, f64)>,
    congress_delta: f64,
    has_active_emergency: bool,
    has_policy_effects: bool,
    trace_policy_reads: bool,
    governor_loyalty_policy: f64,
    governor_title_loyalty_policy: f64,
    garrison_loyalty_policy: f64,
    foreign_continent_city_loyalty_policy: f64,
    city_loyalty_policy: f64,
    garrison_loyalty_civ: f64,
    formation_garrison_loyalty_civ: f64,
}

/// Clone-free exact bounds on [`Game::settlement_loyalty_per_turn`] for a
/// speculative city founding.
#[derive(Clone, Copy, Debug)]
pub(crate) enum SpeculativeLoyaltyBounds {
    /// Regional full-loyalty wonder locks the city at 100 (`delta == 0.0`).
    LockedZero,
    /// Exact loyalty rate lies in `[base - 10.0, base + 6.0]`.
    Range { base: f64 },
    /// Caller must run the exact forecast (e.g. policy-read tracing active).
    Unknown,
}

/// Which side of a city's Loyalty balance a nearby city's Citizens weigh on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PressureSide {
    Domestic,
    Foreign,
}

/// A city of `pop` Citizens' pressure `distance` tiles off (at most nine):
/// each Citizen weighs `per_citizen`, falling off by one tenth a tile.
pub(super) fn citizen_pressure_at(pop: i32, distance: i32, per_citizen: f64) -> f64 {
    pop as f64 * (10.0 - distance as f64) * per_citizen
}

/// The Loyalty a turn that two sides' Citizen pressures come to: ten for each
/// time over the greater outweighs the lesser, at most twenty.
pub(super) fn pressure_balance(domestic: f64, foreign: f64) -> f64 {
    let (more, less, sign) = if domestic >= foreign {
        (domestic, foreign, 1.0)
    } else {
        (foreign, domestic, -1.0)
    };
    if more <= less {
        0.0
    } else if less <= 0.0 {
        20.0 * sign
    } else {
        (10.0 * (more / less - 1.0)).min(20.0) * sign
    }
}

/// The row of `LoyaltyLevels` a city is on, 0 for Unrest to 3 for Loyal. The rows run
/// from whole number to whole number (76 to 100), and the game drops the fraction first
/// (`2cf144` in the installed library): 75.9 is still Wavering.
fn loyalty_level(loyalty: f64) -> usize {
    match loyalty.floor() as i64 {
        ..=25 => 0,
        26..=50 => 1,
        51..=75 => 2,
        _ => 3,
    }
}

impl Game {
    pub(super) fn ensure_free_city_player(&mut self) -> usize {
        if let Some(player) = self.players.iter().find(|player| player.is_free_city) {
            return player.id;
        }
        let pid = self.players.len();
        let mut player = Player::new(pid, "Free Cities", true);
        player.alive = false;
        player.is_barbarian = true;
        player.is_free_city = true;
        self.players.push(player);
        self.free_cities_catch_up(pid);
        pid
    }

    pub(super) fn place_city_state_starting_unit(&mut self, kind: &str, owner: usize, center: Pos) {
        if self.place_new_unit(kind, owner, center).is_some() {
            return;
        }
        let want_sea = self.rules.units[kind].domain.as_deref() == Some("sea");
        let mut candidates = self.wdisk(center, 6);
        candidates.sort_by_key_shared(|position| (self.wdist(center, *position), *position));
        let position = candidates.into_iter().find(|position| {
            self.map.get(*position).is_some_and(|tile| {
                self.rules.is_passable(tile)
                    && self.rules.is_water(tile) == want_sea
                    && self.unit_ids_at(*position).is_empty()
                    && tile
                        .owner_city
                        .is_none_or(|city| self.cities[&city].owner == owner)
            })
        });
        if let Some(position) = position {
            self.spawn_unit(kind, owner, position);
        }
    }

    // -------------------------------------------------- difficulty and speed

    /// Gilgamesh: standing beside him, and beside the people he stands with.
    pub(super) fn loyalty_to_friends(&self, observer: usize, subject: usize) -> f64 {
        let mut score: f64 = 0.0;
        if self.are_allied(observer, subject) {
            score += 1.0;
        } else if self.are_friends(observer, subject) {
            score += 0.6;
        }
        if self.is_at_war(observer, subject) {
            score -= 1.0;
        }
        // Attacking his friends is the same offence as attacking him.
        for player in &self.players {
            if player.id == observer || player.id == subject || player.is_barbarian {
                continue;
            }
            let befriended =
                self.are_friends(observer, player.id) || self.are_allied(observer, player.id);
            if befriended && self.is_at_war(subject, player.id) {
                score -= 0.5;
            }
        }
        score.clamp(-1.0, 1.0)
    }

    /// Happiness is a direct Loyalty source in Rise & Fall / Gathering
    /// Storm: Happy/Ecstatic add +3/+6; Displeased and every worse state
    /// subtract -3/-6 respectively.
    pub(super) fn happiness_loyalty_delta(&self, surplus: i64) -> f64 {
        self.rules.parameters.happiness_at(surplus).loyalty
    }

    /// Rise & Fall / Gathering Storm loyalty yield band, taken from the
    /// shipped `LoyaltyLevels` table (`YieldChange` per level, one step per
    /// display band): Loyal 76-100 pays 0, Wavering 51-75 pays -0.25,
    /// Disloyal 26-50 pays -0.5, and Unrest 0-25 pays -1.0 — a city in
    /// Unrest really does produce nothing.
    ///
    /// The Civilopedia prose ("below 75 … penalized 25%; below 25 … 50%
    /// yields and 75% growth") describes two steps and disagrees with the
    /// table the game actually runs on. The table wins; do not "fix" this
    /// back from the prose.
    pub(super) fn loyalty_yield_mult(loyalty: f64) -> f64 {
        [0.0, 0.50, 0.75, 1.0][loyalty_level(loyalty)]
    }

    /// `LoyaltyLevels.GrowthChange` is the multiplier outright: Loyal 1.0,
    /// Wavering 0.75, Disloyal 0.25, Unrest 0.0.
    pub(super) fn loyalty_growth_mult(loyalty: f64) -> f64 {
        [0.0, 0.25, 0.75, 1.0][loyalty_level(loyalty)]
    }

    pub fn loyalty_state(loyalty: f64) -> &'static str {
        ["unrest", "disloyal", "wavering", "loyal"][loyalty_level(loyalty)]
    }

    /// Calculate one city's complete per-turn Loyalty change. Keeping this
    /// read-only makes the exact value available to clients and AI without
    /// duplicating (and eventually drifting from) the turn processor.
    /// What one Citizen of `owner`'s cities weighs in Loyalty pressure for
    /// the empire's age: half in a Dark Age, half again in a Golden or Heroic
    /// one.
    pub(super) fn citizen_age_factor(&self, owner: usize) -> f64 {
        match self.players[owner].age.as_str() {
            "golden" | "heroic" => 1.5,
            "dark" => 0.5,
            _ => 1.0,
        }
    }

    /// The Loyalty a turn a city of `holder`'s loses for the Grievances its
    /// founder holds against them: `IDENTITY_PER_TURN_FROM_OCCUPATION_MULTIPLIER`
    /// 25 thousandths of each, which the host keeps in 256ths and so counts as
    /// 6, from `_MIN` 0 to `_MAX` 10. It is the founder's Grievances, not those
    /// of whom the city was taken from, however the city was gained and in peace
    /// as in war: `docs/FIDELITY.md`, "What a city's founder still charges".
    fn founder_grievance_loyalty(&self, holder: usize, founder: usize) -> f64 {
        if founder == holder {
            return 0.0;
        }
        self.players
            .get(founder)
            .filter(|player| player.alive && player.is_major())
            .and_then(|player| player.grievances.get(&holder))
            .map_or(0.0, |held| (held * 6.0 / 256.0).clamp(0.0, 10.0))
    }

    /// The domestic and foreign Citizen pressure on a city of `pid` at `cpos`
    /// from every city within nine tiles, and the foreign pressure by
    /// civilization. `own` is the city itself, whose own Citizens count even
    /// when it is a minor's; `None` asks for a city not yet founded.
    #[cfg(test)]
    pub(super) fn citizen_pressures(
        &self,
        pid: usize,
        cpos: Pos,
        own: Option<u32>,
    ) -> (f64, f64, BTreeMap<usize, f64>) {
        self.citizen_pressures_inner(pid, cpos, own, true)
    }

    fn citizen_pressures_inner(
        &self,
        pid: usize,
        cpos: Pos,
        own: Option<u32>,
        track_by_civ: bool,
    ) -> (f64, f64, BTreeMap<usize, f64>) {
        let mut domestic_pressure = 0.0;
        let mut foreign_pressure = 0.0;
        let mut pressure_by_civ: BTreeMap<usize, f64> = BTreeMap::new();
        // "This city will be immune to Loyalty pressure from your cities and
        // governors" (`LOC_RAZE_CITY_LIBERATE_EXPLANATION`), as one they
        // refused is.
        let pressed = own.and_then(|cid| self.cities.get(&cid));
        let freed_by = pressed.and_then(|city| city.freed_by);
        let refused_by = pressed
            .map(|city| &city.refused_by)
            .filter(|refused| !refused.is_empty());
        let ruler = self.map.ruler(cpos);
        for source in self.cities.values() {
            if Some(source.id) != own {
                let owner = &self.players[source.owner];
                // Its own owner's other cities speak for it, the Free Cities' and
                // a city-state's too (library `2d8074`).
                if (!owner.is_major() && source.owner != pid)
                    || freed_by == Some(source.owner)
                    || refused_by.is_some_and(|refused| refused.contains(&source.owner))
                {
                    continue;
                }
            }
            let Some(distance) = ruler.within(source.pos, 9) else {
                continue;
            };
            let Some((pressure_per_citizen, side)) = self.citizen_pressure_source(pid, source, own)
            else {
                continue;
            };
            let pressure = citizen_pressure_at(source.pop, distance, pressure_per_citizen);
            match side {
                PressureSide::Domestic => domestic_pressure += pressure,
                PressureSide::Foreign => {
                    foreign_pressure += pressure;
                    if track_by_civ {
                        *pressure_by_civ.entry(source.owner).or_insert(0.0) += pressure;
                    }
                }
            }
        }

        (domestic_pressure, foreign_pressure, pressure_by_civ)
    }

    /// What one Citizen of `source` weighs in Loyalty pressure on a city of
    /// `pid`, before the distance falloff, and on which side of its balance;
    /// `None` when `source` speaks for nobody there. `own` as in
    /// [`Game::citizen_pressures`].
    pub(super) fn citizen_pressure_source(
        &self,
        pid: usize,
        source: &City,
        own: Option<u32>,
    ) -> Option<(f64, PressureSide)> {
        let owner = &self.players[source.owner];
        // A true barbarian speaks for nobody. The Free Cities seat carries
        // the same hostile flag so that everyone is at war with it, so it
        // has to be named apart from them here.
        if owner.is_barbarian && !owner.is_free_city {
            return None;
        }
        // A minor civilization projects no pressure onto its neighbours:
        // the shipped population tooltip drops the "also applies to other
        // cities within 9 tiles" clause for minors. Its own Citizens still
        // speak for the city they live in and for its owner's others: Free
        // Cities hold each other up. Skipping them
        // outright left every city-state comparing 0 against its
        // neighbours and reading a permanent -20.
        //
        // Dramatic Ages has Free Cities press on everybody by
        // `FREE_CITY_INFLUENCE`; without that mode the row is missing and the
        // library multiplies by 0 (`2d8340`).
        if (owner.is_minor || owner.is_free_city) && source.owner != pid && Some(source.id) != own {
            return None;
        }
        let (side, weight) = self.who_presses(pid, source.owner)?;
        // "Each Citizen exerts a base pressure of 1, but it can be
        // modified. For example, Citizens in a Capital city exert an
        // additional 1 pressure." Every per-citizen modifier stacks onto
        // that base before the distance falloff is applied to the total.
        let project_pressure = if matches!(source.queue.first(), Some(Item::Project { .. })) {
            self.city_active_project_effect(source, "citizen_loyalty_pressure")
        } else {
            0.0
        };
        let mut pressure_per_citizen = self.citizen_age_factor(source.owner) + project_pressure;
        if self.presses_as_a_capital(source) {
            pressure_per_citizen += 1.0;
        }
        // `NUCLEAR_EMERGENCY_TARGET_CULTURAL_IDENTITY_REWARD`.
        pressure_per_citizen -= owner.emergency_marks.loyalty_pressure_lost as f64;
        Some((pressure_per_citizen.max(0.0) * weight, side))
    }

    /// On which side of a city of `pid`'s balance the Citizens of `owner`'s
    /// cities weigh, and how many times their usual weight; `None` when they
    /// weigh nothing there: a team mate's, a cultural ally's, those a Grand
    /// Vizier keeps out, and those of a civilization that has not met `pid`.
    ///
    /// `CITIZEN_IDENTITY_PRESSURE_MOD_CULTURAL_DOMINANCE` is 25 percent.
    pub(super) fn who_presses(&self, pid: usize, owner: usize) -> Option<(PressureSide, f64)> {
        if owner == pid {
            return Some((PressureSide::Domestic, 1.0));
        }
        if self.shuts_out_pressure(pid, owner) || self.known_strangers(owner, pid) {
            return None;
        }
        let weight = if self.culturally_dominates(owner, pid) {
            1.25
        } else {
            1.0
        };
        Some((PressureSide::Foreign, weight))
    }

    /// Whether nothing of `other`'s presses on `pid`'s cities: its Citizens, its
    /// Governors or its Great Works.
    pub(super) fn shuts_out_pressure(&self, pid: usize, other: usize) -> bool {
        // Team cities are neutral rather than one population-pressure empire,
        // matching their permanent-alliance semantics.
        self.same_team(pid, other)
            || self
                .alliance_with(pid, other)
                .is_some_and(|alliance| alliance.kind == "cultural")
            // `GRAND_VIZIER_ADJUST_IGNORE_CULTURAL_IDENTITY`.
            || self.vizier_effect_on(pid, other, crate::name!("host_loyalty_pressure_ignored"))
                > 0.0
    }

    /// Whether `one` is known not to have met `other`. A live board hears only
    /// whom its own seat has met, so two rivals on it pass for acquainted.
    pub(super) fn known_strangers(&self, one: usize, other: usize) -> bool {
        !self.has_met(one, other) && (!self.leaders_come_from_a_host() || one == 0 || other == 0)
    }

    pub(super) fn loyalty_change_for_city(&self, pid: usize, cid: u32) -> LoyaltyChange {
        self.loyalty_change_for_city_with_pressure(pid, cid, None)
    }

    pub(super) fn loyalty_change_for_city_with_pressure(
        &self,
        pid: usize,
        cid: u32,
        population_pressure: Option<f64>,
    ) -> LoyaltyChange {
        self.loyalty_change_for_city_inner(pid, cid, population_pressure, true)
    }

    pub(crate) fn loyalty_empire_ctx(&self, pid: usize) -> LoyaltyEmpireCtx {
        let names = loyalty_names();
        let player = &self.players[pid];
        let trace_policy_reads = self.query_memo.policy_reads_on.get();
        let has_policy_effects = !player.policies.is_empty()
            || !player.attached_modifiers.is_empty()
            || trace_policy_reads;
        let no_gov_loyalty = self.cities.with_ids_for_owner(pid, |cids| {
            cids.iter()
                .map(|cid| &self.cities[cid])
                .filter(|source| !source.buildings.is_empty())
                .map(|source| self.city_building_effect(source, names.no_governor_loyalty))
                .sum::<f64>()
        });
        let loyalty_posts = self.governor_loyalty_at_home(pid).collect();
        let mut amani_sources = Vec::new();
        for (diplomat, p) in self.players.iter().enumerate() {
            if diplomat == pid
                || p.governor_roster.is_empty()
                || self.shuts_out_pressure(pid, diplomat)
            {
                continue;
            }
            if let Some(source) = self.established_governor_city(diplomat, names.amani) {
                if let Some(source_city) = self.cities.get(&source) {
                    amani_sources.push((
                        source_city.pos,
                        self.governor_effect(diplomat, source, names.foreign_city_loyalty),
                    ));
                }
            }
        }
        let toqui = self.toqui_reaches(pid);
        let mut wonder_protectors = Vec::new();
        let mut regional_wonders = Vec::new();
        if self.cities.player_has_any_wonder(pid) {
            self.cities.with_ids_for_owner(pid, |cids| {
                for cid in cids {
                    let source = &self.cities[cid];
                    if source.wonders.is_empty() {
                        continue;
                    }
                    for (wonder, position) in &source.wonders {
                        let spec = &self.rules.wonders[wonder];
                        if !spec.effects.is_empty() {
                            if let Some(range) =
                                spec.effects.get_name(names.regional_full_loyalty_range)
                            {
                                wonder_protectors.push((*position, range as i32));
                            }
                        }
                        if spec.regional_loyalty > 0.0 && spec.regional_range > 0 {
                            regional_wonders.push((
                                *position,
                                spec.regional_range,
                                spec.regional_loyalty,
                            ));
                        }
                    }
                }
            });
        }
        let preslav = self.player_can_have_cs_bonus(pid)
            && self.grants_city_state_unique_bonus(pid, "Preslav");
        let congress_delta = if !self.active_congress_effects.is_empty() {
            let mut pid_buf = [0u8; 20];
            let pid_str = fmt_usize_stack(pid, &mut pid_buf);
            if self.congress_effect_active("migration_treaty", "A", pid_str) {
                -5.0
            } else if self.congress_effect_active("migration_treaty", "B", pid_str) {
                5.0
            } else {
                0.0
            }
        } else {
            0.0
        };
        let has_active_emergency = !self.players[pid].emergency_marks.host_cities.is_empty()
            || self
                .active_emergencies
                .iter()
                .any(|emergency| emergency.ends > self.turn && emergency.target == pid);
        let (
            governor_loyalty_policy,
            governor_title_loyalty_policy,
            garrison_loyalty_policy,
            foreign_continent_city_loyalty_policy,
            city_loyalty_policy,
        ) = if has_policy_effects && !trace_policy_reads {
            (
                self.policy_effect(pid, names.governor_loyalty),
                self.policy_effect(pid, names.governor_loyalty_per_title),
                self.policy_effect(pid, names.garrison_loyalty),
                self.policy_effect(pid, names.foreign_continent_city_loyalty),
                self.policy_effect(pid, names.city_loyalty),
            )
        } else {
            (0.0, 0.0, 0.0, 0.0, 0.0)
        };
        let garrison_loyalty_civ = self.civ_effect(pid, names.garrison_loyalty);
        let formation_garrison_loyalty_civ = self.civ_effect(pid, names.formation_garrison_loyalty);
        LoyaltyEmpireCtx {
            no_gov_loyalty,
            loyalty_posts,
            amani_sources,
            toqui,
            wonder_protectors,
            regional_wonders,
            preslav,
            courts: self.courts_against(pid),
            congress_delta,
            has_active_emergency,
            has_policy_effects,
            trace_policy_reads,
            governor_loyalty_policy,
            governor_title_loyalty_policy,
            garrison_loyalty_policy,
            foreign_continent_city_loyalty_policy,
            city_loyalty_policy,
            garrison_loyalty_civ,
            formation_garrison_loyalty_civ,
        }
    }

    fn loyalty_is_wonder_protected(
        &self,
        pid: usize,
        cpos: Pos,
        ctx: Option<&LoyaltyEmpireCtx>,
    ) -> bool {
        if let Some(ctx) = ctx {
            return ctx
                .wonder_protectors
                .iter()
                .any(|&(position, range)| self.wdist_capped(position, cpos, range) <= range);
        }
        let names = loyalty_names();
        self.cities.player_has_any_wonder(pid)
            && self.cities.with_ids_for_owner(pid, |cids| {
                cids.iter().any(|cid| {
                    let source = &self.cities[cid];
                    !source.wonders.is_empty()
                        && source.wonders.iter().any(|(wonder, position)| {
                            let effects = &self.rules.wonders[wonder].effects;
                            !effects.is_empty()
                                && effects
                                    .get_name(names.regional_full_loyalty_range)
                                    .is_some_and(|range| {
                                        self.wdist_capped(*position, cpos, range as i32)
                                            <= range as i32
                                    })
                        })
                })
            })
    }

    /// Accumulate all post-starvation loyalty modifiers onto `delta` in the
    /// exact evaluation order required for bit-identical rounding.
    fn loyalty_post_starvation_terms(
        &self,
        pid: usize,
        cid: u32,
        city: &City,
        cpos: Pos,
        delta: f64,
        ctx: Option<&LoyaltyEmpireCtx>,
    ) -> f64 {
        self.loyalty_post_starvation_terms_noted(pid, cid, city, cpos, delta, ctx, &mut NoNotes)
    }

    /// The same, telling `tally` what each term adds.
    #[allow(clippy::too_many_arguments)]
    fn loyalty_post_starvation_terms_noted<T: Tally>(
        &self,
        pid: usize,
        cid: u32,
        city: &City,
        cpos: Pos,
        mut delta: f64,
        ctx: Option<&LoyaltyEmpireCtx>,
        tally: &mut T,
    ) -> f64 {
        let names = loyalty_names();
        let tf_table = super::player_view::TerrainFlagsTable::get(&self.rules);
        let player = &self.players[pid];
        if city.keepsakes.loyalty != 0 {
            delta += f64::from(city.keepsakes.loyalty);
            tally.reach(PaidBy::GreatPeople, delta);
        }
        let trace_policy_reads = ctx
            .map(|c| c.trace_policy_reads)
            .unwrap_or_else(|| self.query_memo.policy_reads_on.get());
        let has_policy_effects = ctx.map(|c| c.has_policy_effects).unwrap_or_else(|| {
            !player.policies.is_empty()
                || !player.attached_modifiers.is_empty()
                || trace_policy_reads
        });
        if let Some(name) = self.active_city_governor(pid, cid) {
            let (gov_policy, title_policy) = if !has_policy_effects {
                (0.0, 0.0)
            } else if let Some(c) = ctx.filter(|_| !trace_policy_reads) {
                (c.governor_loyalty_policy, c.governor_title_loyalty_policy)
            } else {
                (
                    self.policy_effect(pid, names.governor_loyalty),
                    self.policy_effect(pid, names.governor_loyalty_per_title),
                )
            };
            let pressure = if self.base_ruleset.uses_bbg() {
                self.rules
                    .governors
                    .get(name.as_str())
                    .and_then(|spec| spec.effects.get("loyalty"))
                    .copied()
                    .unwrap_or(8.0)
            } else {
                8.0
            };
            delta += pressure + gov_policy;
            if title_policy != 0.0 {
                // The library adds the card to this base once for each promotion held,
                // the one a Governor starts with included (`7099e0`).
                let titles: usize = player
                    .governor_roster
                    .values()
                    .filter(|state| state.city == Some(cid))
                    .map(|state| 1 + state.promotions.len())
                    .sum();
                delta += title_policy * titles as f64;
            }
        }
        // `GOV_TALL_LOYALTY_DEBUFF` asks for a Governor who is established. The loyalty
        // above is there from the turn they arrive.
        let without_governor = match ctx {
            Some(c) => c.no_gov_loyalty,
            None => self.cities.with_ids_for_owner(pid, |cids| {
                cids.iter()
                    .map(|cid| &self.cities[cid])
                    .filter(|source| !source.buildings.is_empty())
                    .map(|source| self.city_building_effect(source, names.no_governor_loyalty))
                    .sum::<f64>()
            }),
        };
        if without_governor != 0.0 && !self.city_has_established_governor(pid, cid) {
            delta += without_governor;
        }
        // The host includes the Governor's own city. In BBG, Victor and
        // Amani can both reach the same city, including from a foreign post.
        let mut apply = |(position, bonus)| {
            if self.a_governor_reaches(position, cpos) {
                delta += bonus;
            }
        };
        if let Some(c) = ctx {
            c.loyalty_posts.iter().copied().for_each(&mut apply);
        } else {
            self.governor_loyalty_at_home(pid).for_each(apply);
        }
        tally.reach(PaidBy::Governors, delta);
        let occupier = city
            .occupied_from
            .filter(|former| self.players.get(*former).is_some_and(|player| player.alive));
        let need_garrison = occupier.is_some()
            || trace_policy_reads
            || (delta == 0.0 && delta.is_sign_negative())
            || match ctx {
                Some(c) => {
                    (has_policy_effects && c.garrison_loyalty_policy != 0.0)
                        || c.garrison_loyalty_civ != 0.0
                        || c.formation_garrison_loyalty_civ != 0.0
                }
                None => true,
            };
        let garrison_formation = if !need_garrison {
            None
        } else {
            self.garrison_formation(city)
        };
        let garrisoned = garrison_formation.is_some();
        if let Some(formation) = garrison_formation {
            if has_policy_effects {
                delta += if let Some(c) = ctx.filter(|_| !trace_policy_reads) {
                    c.garrison_loyalty_policy
                } else {
                    self.policy_effect(pid, names.garrison_loyalty)
                };
            }
            delta += if formation > 0 {
                ctx.map(|c| c.formation_garrison_loyalty_civ)
                    .unwrap_or_else(|| self.civ_effect(pid, names.formation_garrison_loyalty))
            } else {
                ctx.map(|c| c.garrison_loyalty_civ)
                    .unwrap_or_else(|| self.civ_effect(pid, names.garrison_loyalty))
            };
            tally.reach(PaidBy::Garrison, delta);
        }
        // What a garrison buys in a conquest is
        // `IDENTITY_PER_TURN_FROM_MARTIAL_LAW` +8 (+5 for a person at Emperor
        // and above, `extra_martial_law`).
        if occupier.is_some() && garrisoned {
            delta += 8.0 + self.extra_martial_law(pid);
            tally.reach(PaidBy::Garrison, delta);
        }
        delta -= self.founder_grievance_loyalty(pid, city.original_owner);
        tally.reach(PaidBy::Occupation, delta);
        delta += match ctx {
            Some(c) => self.court_loyalty(&c.courts, cpos),
            None => self.court_loyalty(&self.courts_against(pid), cpos),
        };
        tally.reach(PaidBy::Other, delta);
        if let Some(founded_religion) = player.religion.as_deref() {
            if let Some(city_religion) = self.city_religion(city) {
                delta += if city_religion == founded_religion {
                    3.0
                } else {
                    -3.0
                };
            }
        }
        tally.reach(PaidBy::Beliefs, delta);
        // Amani's Emissary pressure applies to every city in range that is
        // not owned by her civilization, including from a city-state post.
        if let Some(c) = ctx {
            if !c.amani_sources.is_empty() {
                delta += c
                    .amani_sources
                    .iter()
                    .filter(|&&(src_pos, _)| self.a_governor_reaches(src_pos, cpos))
                    .map(|&(_, bonus)| bonus)
                    .sum::<f64>();
            }
        } else {
            delta += (0..self.players.len())
                .filter(|&diplomat| {
                    diplomat != pid
                        && !self.players[diplomat].governor_roster.is_empty()
                        && !self.shuts_out_pressure(pid, diplomat)
                })
                .filter_map(|diplomat| {
                    let source = self.established_governor_city(diplomat, names.amani)?;
                    self.a_governor_reaches(self.cities.get(&source)?.pos, cpos)
                        .then(|| self.governor_effect(diplomat, source, names.foreign_city_loyalty))
                })
                .sum::<f64>();
        }
        if let Some(liberator) = city.freed_by.filter(|liberator| *liberator != pid) {
            delta -= self.governor_loyalty_abroad(liberator, pid, cpos);
        }
        for &refuser in &city.refused_by {
            if city.freed_by != Some(refuser) {
                delta -= self.governor_loyalty_abroad(refuser, pid, cpos);
            }
        }
        delta += match ctx {
            Some(c) => self.toqui_loyalty(&c.toqui, cpos, Some(city)),
            None => self.toqui_loyalty(&self.toqui_reaches(pid), cpos, Some(city)),
        };
        tally.reach(PaidBy::Governors, delta);
        delta += self.captured_city_loyalty(pid, city);
        tally.reach(PaidBy::Occupation, delta);
        delta += self.radio_oranje_loyalty(pid, cid);
        delta += self.lincolns_loyalty(pid, city);
        tally.reach(PaidBy::Civilization, delta);
        if !city.districts.is_empty() {
            delta += city
                .districts
                .iter()
                .filter_map(|(district, position)| {
                    let &(base, foreign) = tf_table.district_loyalty.get(district.id() as usize)?;
                    if base == 0.0 && foreign == 0.0 {
                        return None;
                    }
                    if !self.district_is_active(city, district, *position) {
                        return None;
                    }
                    let foreign_bonus =
                        if foreign != 0.0 && self.on_foreign_continent(pid, *position) {
                            foreign
                        } else {
                            0.0
                        };
                    Some(base + foreign_bonus)
                })
                .sum::<f64>();
            tally.reach(PaidBy::Districts, delta);
        }
        if !city.buildings.is_empty() {
            let has_pillaged = !city.pillaged_buildings.is_empty();
            delta += city
                .buildings
                .iter()
                .filter_map(|building| {
                    let &val = tf_table
                        .building_loyalty_per_turn
                        .get(building.id() as usize)?;
                    if val == 0.0
                        || (has_pillaged && city.pillaged_buildings.contains(building))
                        || !self.building_district_is_active(city, building)
                    {
                        return None;
                    }
                    Some(val)
                })
                .sum::<f64>();
        }
        tally.reach(PaidBy::Buildings, delta);
        // In BBG this includes a new city with no buildings.
        let league = self.base_ruleset.uses_bbg();
        let has_preslav = (league || !city.buildings.is_empty())
            && ctx.map(|c| c.preslav).unwrap_or_else(|| {
                (!player.is_minor || !player.alliances.is_empty())
                    && self.grants_city_state_unique_bonus(pid, "Preslav")
            });
        if has_preslav && league {
            delta += BBG_PRESLAV_LOYALTY;
        } else if has_preslav {
            // Gathering Storm: Barracks or Stable is one TEST_ANY row.
            let held = usize::from(
                self.city_has_active_building_family(city, names.barracks)
                    || self.city_has_active_building_family(city, names.stable),
            ) + usize::from(self.city_has_active_building_family(city, names.armory))
                + usize::from(self.city_has_active_building_family(city, names.military_academy));
            delta += 2.0 * held as f64;
        }
        tally.reach(PaidBy::Suzerain, delta);
        // Improvement loyalty is city-scoped even when the tile is not being
        // worked: Sweden's Open-Air Museum stabilizes its host city, and a
        // Spanish Mission beside an overseas City Center anchors that colony.
        if !tf_table.improvement_city_loyalty.is_empty() {
            let tiles_slice = self.map.tiles.values().as_slice();
            delta += city
                .owned_tiles
                .iter()
                .filter_map(|&position| {
                    let tile = match self.map.tiles.index_of(position) {
                        Some(idx) => &tiles_slice[idx],
                        None => &self.map.tiles[&position],
                    };
                    if tile.pillaged {
                        return None;
                    }
                    let imp = tile.improvement?;
                    let &val = tf_table.improvement_city_loyalty.get(imp.id() as usize)?;
                    (val != 0.0).then_some(val)
                })
                .sum::<f64>();
        }
        let foreign_continent = self.on_foreign_continent(pid, cpos);
        if foreign_continent {
            let mission_name = names.mission;
            let mission_count = if let Some(cidx) = self.map.tiles.index_of(cpos) {
                let tiles = self.map.tiles.values().as_slice();
                self.map
                    .neighbor_indices(cidx)
                    .as_slice()
                    .iter()
                    .filter(|&&nb_idx| {
                        let tile = &tiles[nb_idx as usize];
                        tile.owner_city == Some(cid)
                            && !tile.pillaged
                            && tile.improvement == Some(mission_name)
                    })
                    .count()
            } else {
                0
            };
            if mission_count > 0 {
                let per_mission = tf_table.mission_foreign_continent_loyalty;
                for _ in 0..mission_count {
                    delta += per_mission;
                }
            }
        }
        tally.reach(PaidBy::Improvement(names.mission), delta);
        if has_policy_effects {
            let colonial = if let Some(c) = ctx.filter(|_| !trace_policy_reads) {
                c.foreign_continent_city_loyalty_policy
            } else {
                self.policy_effect(pid, names.foreign_continent_city_loyalty)
            };
            if colonial != 0.0 && self.is_colony_ground(pid, cpos) {
                delta += colonial;
            }
        }
        // Automated Workforce's ADJUST_IDENTITY_PER_TURN (-5), every city.
        if has_policy_effects {
            delta += if let Some(c) = ctx.filter(|_| !trace_policy_reads) {
                c.city_loyalty_policy
            } else {
                self.policy_effect(pid, names.city_loyalty)
            };
            tally.reach(PaidBy::Policies, delta);
        }
        if let Some(c) = ctx {
            if !c.regional_wonders.is_empty() {
                delta += c
                    .regional_wonders
                    .iter()
                    .filter(|&&(src_pos, range, _)| {
                        self.wdist_capped(src_pos, cpos, range) <= range
                    })
                    .map(|&(_, _, val)| val)
                    .sum::<f64>();
            }
        } else if self.cities.player_has_any_wonder(pid) {
            delta += self.cities.with_ids_for_owner(pid, |cids| {
                cids.iter()
                    .map(|cid| &self.cities[cid])
                    .filter(|source| !source.wonders.is_empty())
                    // Measured from the wonder's own plot, as `regional_wonders` is.
                    .flat_map(|source| source.wonders.iter())
                    .map(|(wonder, &at)| {
                        let spec = &self.rules.wonders[wonder];
                        if spec.regional_loyalty > 0.0
                            && spec.regional_range > 0
                            && self.wdist_capped(at, cpos, spec.regional_range)
                                <= spec.regional_range
                        {
                            spec.regional_loyalty
                        } else {
                            0.0
                        }
                    })
                    .sum::<f64>()
            });
        }
        tally.reach(PaidBy::FarWonders, delta);
        if let Some(c) = ctx {
            delta += c.congress_delta;
        } else if !self.active_congress_effects.is_empty() {
            let mut pid_buf = [0u8; 20];
            let pid_str = fmt_usize_stack(pid, &mut pid_buf);
            if self.congress_effect_active("migration_treaty", "A", pid_str) {
                delta -= 5.0;
            } else if self.congress_effect_active("migration_treaty", "B", pid_str) {
                delta += 5.0;
            }
        }
        tally.reach(PaidBy::Congress, delta);
        let check_emergencies = ctx.map(|c| c.has_active_emergency).unwrap_or(true);
        if check_emergencies
            && (self.players[pid]
                .emergency_marks
                .host_cities
                .contains(&cpos)
                || self.active_emergencies.iter().any(|emergency| {
                    emergency.ends > self.turn
                        && emergency.is_a_war()
                        && emergency.target == pid
                        && emergency.city == cid
                }))
        {
            delta += 20.0;
        }
        tally.reach(PaidBy::Emergencies, delta);
        delta
    }

    /// Whether the Loyalty a Governor at `seat` brings or takes, beyond the city
    /// they are in, reaches one at `at`.
    fn a_governor_reaches(&self, seat: Pos, at: Pos) -> bool {
        self.wdist_capped(seat, at, GOVERNOR_REACH) <= GOVERNOR_REACH
    }

    /// Whether a city of `pid`'s at `at`, founded by `founder`, is loyal
    /// whatever presses on it. The standard rules know no other city.
    pub(super) fn never_revolts(&self, pid: usize, founder: usize, at: Pos) -> bool {
        !self.rules.parameters.loyalty
            || self.is_loyal_colony(pid, founder, at)
            || self.bakuhan_holds(pid, at)
    }

    /// Sources that grant pressure to nearby cities of their owner.
    fn governor_loyalty_at_home(&self, pid: usize) -> impl Iterator<Item = (Pos, f64)> + '_ {
        let effect = loyalty_names().nearby_city_loyalty;
        (!self.players[pid].governor_roster.is_empty())
            .then(|| super::GovernorEffectTable::get(&self.rules).governors_with(effect))
            .into_iter()
            .flatten()
            .filter_map(move |governor| {
                let seat = self.established_governor_city(pid, governor)?;
                let bonus = self.governor_effect(pid, seat, effect);
                (bonus != 0.0).then_some((self.cities[&seat].pos, bonus))
            })
    }

    /// What `diplomat`'s Amani puts on a city of `pid`'s at `cpos`.
    fn governor_loyalty_abroad(&self, diplomat: usize, pid: usize, cpos: Pos) -> f64 {
        if self.shuts_out_pressure(pid, diplomat) {
            return 0.0;
        }
        let names = loyalty_names();
        self.established_governor_city(diplomat, names.amani)
            .filter(|seat| {
                let seat = self.cities.get(seat);
                seat.is_some_and(|seat| self.a_governor_reaches(seat.pos, cpos))
            })
            .map_or(0.0, |seat| {
                self.governor_effect(diplomat, seat, names.foreign_city_loyalty)
            })
    }

    fn loyalty_change_for_city_inner(
        &self,
        pid: usize,
        cid: u32,
        population_pressure: Option<f64>,
        need_foreign_pressure: bool,
    ) -> LoyaltyChange {
        self.loyalty_change_for_city_with_ctx(
            pid,
            cid,
            population_pressure,
            need_foreign_pressure,
            None,
        )
    }

    pub(super) fn loyalty_change_for_city_with_ctx(
        &self,
        pid: usize,
        cid: u32,
        population_pressure: Option<f64>,
        need_foreign_pressure: bool,
        ctx: Option<&LoyaltyEmpireCtx>,
    ) -> LoyaltyChange {
        self.loyalty_change_noted(
            pid,
            cid,
            population_pressure,
            need_foreign_pressure,
            ctx,
            &mut NoNotes,
        )
    }

    /// Where `city`'s Loyalty per turn comes from, in the terms of
    /// [`Self::city_loyalty_per_turn`], which their sum is.
    pub(super) fn city_loyalty_sources(&self, city: &City) -> Vec<(PaidBy, f64)> {
        let mut paid = Paid::default();
        let modeled = self
            .loyalty_change_noted(city.owner, city.id, None, false, None, &mut paid)
            .delta;
        // The Loyalty that stands is the host's own on a live board.
        let left = self.city_loyalty_per_turn(city) - modeled;
        paid.part(PaidBy::Host, left);
        paid.lines
    }

    fn loyalty_change_noted<T: Tally>(
        &self,
        pid: usize,
        cid: u32,
        population_pressure: Option<f64>,
        need_foreign_pressure: bool,
        ctx: Option<&LoyaltyEmpireCtx>,
        tally: &mut T,
    ) -> LoyaltyChange {
        let city = &self.cities[&cid];
        let cpos = city.pos;
        if self.loyalty_is_wonder_protected(pid, cpos, ctx)
            || self.never_revolts(pid, city.original_owner, cpos)
            || self.players[pid].is_city_state()
        {
            tally.part(PaidBy::Base, 100.0 - city.loyalty);
            return LoyaltyChange {
                delta: 100.0 - city.loyalty,
                locked: true,
                ..LoyaltyChange::default()
            };
        }
        // Loyalty weighs this city against every other within range, and asks
        // several of them the same empire-wide questions.
        let _memo = self.city_yields_query_memo();

        let (mut delta, pressure_by_civ) =
            if let (Some(pressure), false) = (population_pressure, need_foreign_pressure) {
                (pressure, BTreeMap::new())
            } else {
                let (domestic_pressure, foreign_pressure, pressure_by_civ) =
                    self.citizen_pressures_inner(pid, cpos, Some(cid), need_foreign_pressure);
                let pop_delta = population_pressure
                    .unwrap_or(pressure_balance(domestic_pressure, foreign_pressure));
                (pop_delta, pressure_by_civ)
            };
        tally.reach(PaidBy::Population, delta);
        // `IDENTITY_PER_TURN_FROM_FREE_CITIES`: a Free City's desire for
        // independence. Neither its Amenities nor hunger move it (library
        // `2cfb38`, `2cfbd0`).
        if self.players[pid].is_free_city {
            delta += 10.0;
        } else {
            delta += self.happiness_loyalty_delta(self.city_amenity_surplus(city));
            tally.reach(PaidBy::Happiness, delta);
            let cannot_starve = city.pop <= 1 && self.a_lone_citizen_is_fed(pid, cpos);
            if !cannot_starve && self.city_yields(cid).food + f64::EPSILON < 2.0 * city.pop as f64 {
                delta -= 4.0;
                tally.reach(PaidBy::Starvation, delta);
            }
        }
        delta = self.loyalty_post_starvation_terms_noted(pid, cid, city, cpos, delta, ctx, tally);

        LoyaltyChange {
            delta,
            foreign_pressure: pressure_by_civ,
            locked: false,
        }
    }

    /// Whether a city of `pid`'s at `at` surely has the two Food its first
    /// Citizen eats. A City Center brings them, and no shipped rule takes from
    /// them but a drought and a few leaders' own ([`Game::may_lose_food`]).
    pub(super) fn a_lone_citizen_is_fed(&self, pid: usize, at: Pos) -> bool {
        !self.is_arena()
            && self.observed_city_yield_adjustments.is_empty()
            && self.players[pid].attached_modifiers.is_empty()
            && (self.game_modes.is_empty() || !self.game_mode("monopolies"))
            && !self.may_lose_food(pid, at)
    }

    /// Per-turn Loyalty step for [`Self::process_loyalty`]. For a non-Free-City
    /// already at 100 Loyalty, `(100.0 + delta).clamp(0.0, 100.0)` is `100.0`
    /// whenever `delta >= 0.0`. Worst-case unhappiness is `-6.0` and starvation
    /// is `-4.0`, so when the cheap terms already clear those bounds with
    /// margin we skip `city_amenity_surplus` and/or `city_yields` without
    /// altering any city's post-clamp loyalty.
    fn loyalty_change_for_city_for_process(
        &self,
        pid: usize,
        cid: u32,
        ctx: Option<&LoyaltyEmpireCtx>,
    ) -> LoyaltyChange {
        let is_free_city = self.players[pid].is_free_city;
        let city = &self.cities[&cid];
        if is_free_city || city.loyalty < 100.0 {
            return self.loyalty_change_for_city_with_ctx(pid, cid, None, is_free_city, ctx);
        }
        let cpos = city.pos;
        if self.loyalty_is_wonder_protected(pid, cpos, ctx)
            || self.never_revolts(pid, city.original_owner, cpos)
            || self.players[pid].is_city_state()
        {
            return LoyaltyChange {
                delta: 100.0 - city.loyalty,
                locked: true,
                ..LoyaltyChange::default()
            };
        }
        let (domestic_pressure, foreign_pressure, _) =
            self.citizen_pressures_inner(pid, cpos, Some(cid), false);
        let pop_delta = pressure_balance(domestic_pressure, foreign_pressure);
        let cheap_total = self.loyalty_post_starvation_terms(pid, cid, city, cpos, pop_delta, ctx);
        if cheap_total >= 10.1 {
            return LoyaltyChange {
                delta: 0.0,
                ..LoyaltyChange::default()
            };
        }
        if cheap_total >= -1.9 {
            let happiness = self.happiness_loyalty_delta(self.city_amenity_surplus(city));
            if cheap_total + happiness >= 4.1 {
                return LoyaltyChange {
                    delta: 0.0,
                    ..LoyaltyChange::default()
                };
            }
        }
        self.loyalty_change_for_city_with_ctx(pid, cid, Some(pop_delta), false, ctx)
    }

    pub fn city_loyalty_per_turn(&self, city: &City) -> f64 {
        self.city_loyalty_per_turn_with_ctx(city, None)
    }

    pub(super) fn city_loyalty_per_turn_with_ctx(
        &self,
        city: &City,
        ctx: Option<&LoyaltyEmpireCtx>,
    ) -> f64 {
        if let Some(delta) = (!self.observed_city_loyalty_per_turn.is_empty())
            .then(|| self.observed_city_loyalty_per_turn.get(&city.id))
            .flatten()
        {
            return *delta;
        }
        self.loyalty_change_for_city_with_ctx(city.owner, city.id, None, false, ctx)
            .delta
    }

    /// Exact clone-free bounds on [`Game::settlement_loyalty_per_turn`] for a
    /// hypothetical city founded by `pid` at `site`.
    ///
    /// Every term of [`Game::loyalty_change_for_city_with_ctx`] except
    /// `happiness_loyalty_delta` (always in `[-6.0, +6.0]`) and starvation
    /// (`0.0` or `-4.0`) can be read directly on `&self` without cloning the
    /// board or founding a speculative city. Callers whose decision threshold
    /// lies outside `[base - 10.0, base + 6.0]` skip `speculative_clone()`.
    pub(crate) fn speculative_settlement_loyalty_bounds(
        &self,
        pid: usize,
        site: Pos,
        ctx: &LoyaltyEmpireCtx,
    ) -> SpeculativeLoyaltyBounds {
        self.speculative_settlement_loyalty_eval(pid, site, ctx, None)
    }

    /// Core clone-free evaluator shared by [`Self::speculative_settlement_loyalty_bounds`]
    /// and [`Self::speculative_settlement_loyalty_per_turn`]. When `happiness_delta`
    /// is `Some(h)`, `h` is added at the exact position `loyalty_change_for_city_with_ctx`
    /// adds `happiness_loyalty_delta`, preserving floating-point addition order.
    fn speculative_settlement_loyalty_eval(
        &self,
        pid: usize,
        site: Pos,
        ctx: &LoyaltyEmpireCtx,
        happiness_delta: Option<f64>,
    ) -> SpeculativeLoyaltyBounds {
        if ctx.trace_policy_reads
            || self.opens_in_a_later_era()
            || self.map.tiles.get(&site).is_none()
            || self
                .observed_city_loyalty_per_turn
                .contains_key(&self.next_id)
        {
            return SpeculativeLoyaltyBounds::Unknown;
        }
        let player = &self.players[pid];
        let next_id = self.next_id;
        if !player.governor_roster.is_empty() && self.city_governor_active(pid, next_id) {
            return SpeculativeLoyaltyBounds::Unknown;
        }
        if self.loyalty_is_wonder_protected(pid, site, Some(ctx))
            || self.never_revolts(pid, pid, site)
        {
            return SpeculativeLoyaltyBounds::LockedZero;
        }
        let names = loyalty_names();
        let tf_table = super::player_view::TerrainFlagsTable::get(&self.rules);
        let is_minor = player.is_minor;
        let is_free_city = player.is_free_city;
        let foreign_continent = self.on_foreign_continent(pid, site);

        let mut delta = if let Some(pressure) = self.native_settlement_pressure(pid, site) {
            pressure
        } else {
            let (mut domestic, foreign, _) = self.citizen_pressures_inner(pid, site, None, false);
            if !(player.is_barbarian && !is_free_city) {
                let is_capital = !is_minor
                    && !self
                        .cities
                        .values()
                        .any(|c| c.original_owner == pid && c.is_capital);
                let pop = if !is_minor
                    && self.dedication_active(pid, "hic_sunt_dracones")
                    && foreign_continent
                {
                    // Three more than the first, as in `stand_city`.
                    4
                } else {
                    1
                };
                let mut per_citizen = self.citizen_age_factor(pid);
                let first = !is_minor
                    && self
                        .cities
                        .with_ids_for_owner(pid, |cities| cities.is_empty());
                let is_palace = self.observed_city_palaces.get(&next_id).copied();
                if is_palace.unwrap_or(is_capital || first) {
                    per_citizen += 1.0;
                }
                domestic += citizen_pressure_at(pop, 0, per_citizen);
            }
            pressure_balance(domestic, foreign)
        };

        if is_free_city {
            delta += 10.0;
        } else if is_minor {
            delta += 20.0;
        }
        if let Some(happiness) = happiness_delta {
            delta += happiness;
        }

        // Post-starvation terms for a freshly founded city (no governor,
        // no occupation, no districts, no wonders, optional Trajan monument).
        let has_trajan_monument = !is_minor && self.founds_with_a_monument(pid);
        delta += ctx.no_gov_loyalty;
        if has_trajan_monument {
            let monument = crate::name!("monument");
            if let Some(spec) = self.rules.buildings.get(monument) {
                if !spec.effects.is_empty() {
                    if let Some(val) = spec.effects.get_name(names.no_governor_loyalty) {
                        delta += val;
                    }
                }
            }
        }
        for &(position, bonus) in &ctx.loyalty_posts {
            if self.a_governor_reaches(position, site) {
                delta += bonus;
            }
        }
        let tile_units = self.unit_ids_at(site);
        let garrison_formation = if tile_units.is_empty() {
            None
        } else {
            tile_units
                .iter()
                .filter(|uid| {
                    let u = &self.units[uid];
                    u.owner == pid
                        && tf_table
                            .unit_is_military
                            .get(u.kind.id() as usize)
                            .copied()
                            .unwrap_or(false)
                })
                .map(|uid| self.units[uid].formation)
                .max()
        };
        if let Some(formation) = garrison_formation {
            if ctx.has_policy_effects {
                delta += ctx.garrison_loyalty_policy;
            }
            delta += if formation > 0 {
                ctx.formation_garrison_loyalty_civ
            } else {
                ctx.garrison_loyalty_civ
            };
        }
        delta += self.court_loyalty(&ctx.courts, site);
        if let Some(founded_religion) = player.religion.as_deref() {
            if let Some(religion) = self.faith_of_new_cities(pid) {
                delta += if religion == founded_religion {
                    3.0
                } else {
                    -3.0
                };
            }
        }
        if !ctx.amani_sources.is_empty() {
            delta += ctx
                .amani_sources
                .iter()
                .filter(|&&(src_pos, _)| self.a_governor_reaches(src_pos, site))
                .map(|&(_, bonus)| bonus)
                .sum::<f64>();
        }
        delta += self.toqui_loyalty(&ctx.toqui, site, None);
        if has_trajan_monument {
            let monument = crate::name!("monument");
            if let Some(&val) = tf_table
                .building_loyalty_per_turn
                .get(monument.id() as usize)
            {
                if val != 0.0 {
                    delta += val;
                }
            }
        }
        if ctx.preslav && self.base_ruleset.uses_bbg() {
            delta += BBG_PRESLAV_LOYALTY;
        }
        // `prepare_city_center` clears improvements on `site`. Of what the city opens on past
        // the free tiles of its ring, an improvement that brings Loyalty is seldom there.
        let brings_loyalty = |improvement: Name| {
            let every = &tf_table.improvement_city_loyalty;
            every
                .get(improvement.id() as usize)
                .is_some_and(|&it| it != 0.0)
                || foreign_continent && improvement == names.mission
        };
        if self.opens_on_more_than_its_free_ring(pid, site, |tile| {
            !tile.pillaged && tile.improvement.is_some_and(brings_loyalty)
        }) {
            return SpeculativeLoyaltyBounds::Unknown;
        }
        if !tf_table.improvement_city_loyalty.is_empty() {
            if let Some(cidx) = self.map.tiles.index_of(site) {
                let tiles = self.map.tiles.values().as_slice();
                for &nb_idx in self.map.neighbor_indices(cidx).as_slice() {
                    let tile = &tiles[nb_idx as usize];
                    if tile.owner_city.is_some() || tile.pillaged {
                        continue;
                    }
                    if let Some(imp) = tile.improvement {
                        if let Some(&val) = tf_table.improvement_city_loyalty.get(imp.id() as usize)
                        {
                            if val != 0.0 {
                                delta += val;
                            }
                        }
                    }
                }
            } else {
                for nb in self.nbrs(site) {
                    if let Some(tile) = self.map.tiles.get(&nb) {
                        if tile.owner_city.is_some() || tile.pillaged {
                            continue;
                        }
                        if let Some(imp) = tile.improvement {
                            if let Some(&val) =
                                tf_table.improvement_city_loyalty.get(imp.id() as usize)
                            {
                                if val != 0.0 {
                                    delta += val;
                                }
                            }
                        }
                    }
                }
            }
        }
        if foreign_continent {
            let mission_name = names.mission;
            let mission_count = if let Some(cidx) = self.map.tiles.index_of(site) {
                let tiles = self.map.tiles.values().as_slice();
                self.map
                    .neighbor_indices(cidx)
                    .as_slice()
                    .iter()
                    .filter(|&&nb_idx| {
                        let tile = &tiles[nb_idx as usize];
                        tile.owner_city.is_none()
                            && !tile.pillaged
                            && tile.improvement == Some(mission_name)
                    })
                    .count()
            } else {
                0
            };
            if mission_count > 0 {
                let per_mission = tf_table.mission_foreign_continent_loyalty;
                for _ in 0..mission_count {
                    delta += per_mission;
                }
            }
        }
        if ctx.has_policy_effects
            && ctx.foreign_continent_city_loyalty_policy != 0.0
            && self.is_colony_ground(pid, site)
        {
            delta += ctx.foreign_continent_city_loyalty_policy;
        }
        if ctx.has_policy_effects {
            delta += ctx.city_loyalty_policy;
        }
        if !ctx.regional_wonders.is_empty() {
            delta += ctx
                .regional_wonders
                .iter()
                .filter(|&&(src_pos, range, _)| self.wdist_capped(src_pos, site, range) <= range)
                .map(|&(_, _, val)| val)
                .sum::<f64>();
        }
        delta += ctx.congress_delta;
        if ctx.has_active_emergency
            && self.active_emergencies.iter().any(|emergency| {
                emergency.ends > self.turn
                    && emergency.is_a_war()
                    && emergency.target == pid
                    && emergency.city == next_id
            })
        {
            delta += 20.0;
        }

        SpeculativeLoyaltyBounds::Range { base: delta }
    }

    /// Exact [`Game::settlement_loyalty_per_turn`] for a speculative city
    /// founded by `pid` at `site`. Evaluates directly on `&self` without
    /// cloning the board or copying `TileGrid` on the common pop-1 founding
    /// path, falling back to `speculative_clone` on rare edge cases (pop-3
    /// Hic Sunt Dracones, newly connected luxuries, active World Congress
    /// resolutions, or National Parks).
    pub(crate) fn speculative_settlement_loyalty_per_turn(
        &self,
        pid: usize,
        site: Pos,
        ctx: Option<&LoyaltyEmpireCtx>,
    ) -> f64 {
        let owned_ctx;
        let ctx_ref = match ctx {
            Some(c) => c,
            None => {
                owned_ctx = self.loyalty_empire_ctx(pid);
                &owned_ctx
            }
        };
        if let Some(exact) = self.speculative_settlement_loyalty_clone_free(pid, site, ctx_ref) {
            if speculative_loyalty_audit_enabled() {
                let mut forecast = self.speculative_clone();
                let cid = forecast.stand_city(pid, site);
                let _memo = forecast.city_yields_query_memo();
                let fresh = forecast
                    .settlement_loyalty_per_turn_with_ctx(&forecast.cities[&cid], Some(ctx_ref));
                assert_eq!(
                    exact.to_bits(),
                    fresh.to_bits(),
                    "CIVVIS_SPECULATIVE_LOYALTY_AUDIT mismatch on turn {} pid {} site {:?}: fast={} fresh={}",
                    self.turn,
                    pid,
                    site,
                    exact,
                    fresh,
                );
            }
            return exact;
        }
        let mut forecast = self.speculative_clone();
        let cid = forecast.stand_city(pid, site);
        let _memo = forecast.city_yields_query_memo();
        forecast.settlement_loyalty_per_turn_with_ctx(&forecast.cities[&cid], Some(ctx_ref))
    }

    fn speculative_settlement_loyalty_clone_free(
        &self,
        pid: usize,
        site: Pos,
        ctx: &LoyaltyEmpireCtx,
    ) -> Option<f64> {
        let next_id = self.next_id;
        if ctx.trace_policy_reads
            || self.is_arena()
            || (!self.observed_city_loyalty_per_turn.is_empty()
                && self.observed_city_loyalty_per_turn.contains_key(&next_id))
            || (!self.observed_city_yield_adjustments.is_empty()
                && self.observed_city_yield_adjustments.contains_key(&next_id))
            || !self.observed_tile_yield_adjustments.is_empty()
            || (!self.observed_incoming_route_deltas.is_empty()
                && self.observed_incoming_route_deltas.contains_key(&next_id))
            || (!self.game_modes.is_empty() && self.game_mode("monopolies"))
        {
            return None;
        }
        let player = &self.players[pid];
        if !player.governor_roster.is_empty() && self.city_governor_active(pid, next_id) {
            return None;
        }
        if self.loyalty_is_wonder_protected(pid, site, Some(ctx))
            || self.never_revolts(pid, pid, site)
        {
            return Some(0.0);
        }
        let is_minor = player.is_minor;
        if is_minor && self.cities.palace_city_id(pid).is_none() {
            return None;
        }
        let foreign_continent = self.on_foreign_continent(pid, site);
        if !is_minor && foreign_continent && self.dedication_active(pid, "hic_sunt_dracones") {
            // Pop-3 speculative city can starve; fall back to full forecast.
            return None;
        }
        // Guarantee a freshly founded pop-1 city cannot starve: its city center
        // floors food at 2.0, `pct.food >= 0.0`, and every additive food term
        // is non-negative when these guards hold.
        if self.may_lose_food(pid, site) {
            return None;
        }
        if !is_minor
            && !player.is_barbarian
            && self
                .player_civ_spec(pid)
                .is_some_and(|c| c.effects.get("city_food").copied().unwrap_or(0.0) < 0.0)
        {
            return None;
        }
        if (!player.policies.is_empty() || !player.attached_modifiers.is_empty())
            && self.policy_effect(pid, crate::name!("farm_food")) < 0.0
        {
            return None;
        }
        if player.pantheon.is_some()
            && self
                .player_pantheon_spec(pid)
                .is_some_and(|p| p.effects.get("camp_food").copied().unwrap_or(0.0) < 0.0)
        {
            return None;
        }
        let site_idx = self.map.tiles.index_of(site)?;
        let tiles = self.map.tiles.values().as_slice();
        if tiles[site_idx].disaster_food < 0.0 {
            return None;
        }
        for &nb_idx in self.map.neighbor_indices(site_idx).as_slice() {
            if tiles[nb_idx as usize].disaster_food < 0.0 {
                return None;
            }
        }

        let is_capital = !is_minor
            && !self
                .cities
                .values()
                .any(|c| c.original_owner == pid && c.is_capital);
        let has_trajan_monument = !is_minor && self.founds_with_a_monument(pid);
        let surplus = self.speculative_new_city_amenity_surplus(
            pid,
            site,
            is_capital,
            has_trajan_monument,
            next_id,
        )?;
        let happiness = self.happiness_loyalty_delta(surplus);
        match self.speculative_settlement_loyalty_eval(pid, site, ctx, Some(happiness)) {
            SpeculativeLoyaltyBounds::LockedZero => Some(0.0),
            SpeculativeLoyaltyBounds::Range { base } => Some(base),
            SpeculativeLoyaltyBounds::Unknown => None,
        }
    }

    /// A city declares independence: it passes to the hostile Free Cities
    /// seat with its Loyalty whole, and `defenders` of the best melee units its
    /// owner could train there stand up around it (`loyalty/rebels.rs`). A
    /// Loyalty revolt fields [`FREE_CITY_DEFENDERS`]; a civilization that
    /// breaks up fields more (`game/black_swan.rs`).
    pub(super) fn revolt_to_free_cities(&mut self, cid: u32, defenders: usize) {
        let free_cities = self.ensure_free_city_player();
        let position = self.cities[&cid].pos;
        self.note_league_rebellion(cid);
        self.transfer_city(cid, free_cities, false);
        let city = self.cities.get_mut(&cid).unwrap();
        city.loyalty = 100.0;
        city.captured_from = None;
        city.occupied_from = None;
        city.free_city_pressure.clear();
        self.reveal(free_cities, position, 3);
        self.raise_defenders(cid, defenders);
    }

    /// Apply population pressure and every local Loyalty source. A major city
    /// first revolts into the hostile Free Cities seat at 100 Loyalty, unless
    /// Eleanor presses on it hardest and takes it at once. A Free
    /// City at zero then joins the living major that pressed on it most over
    /// its independence (`loyalty/claims.rs`).
    ///
    /// A city-state never revolts. Of 171 that lost their city in 141 live games
    /// (165,536 city-state turns), 147 were conquered and one was seen in the
    /// Free Cities' hands. The shipped +20 a turn
    /// (`IDENTITY_PER_TURN_FROM_CITY_STATES`) covers the most its neighbours
    /// can press, and nothing here tells what covers the rest, so its Loyalty
    /// is held at 100. Barbarians hold no Loyalty at all — but the Free Cities
    /// seat is flagged as one so that everybody is at war with it, so it is
    /// named apart from them.
    pub(super) fn process_loyalty(&mut self, pid: usize) {
        let player = &self.players[pid];
        if player.is_barbarian && !player.is_free_city {
            return;
        }

        enum Flip {
            Revolt(u32),
            Join(u32, usize),
        }

        // ★★ EVERY CITY'S CHANGE IS READ FIRST, UNDER ONE MEMO. Each city's
        // change used to open a scope of its own, and each asked for its
        // Amenities, which split the empire's luxuries between all of its
        // cities: so the empire's split, and every city's local Amenities, were
        // derived once per city, every turn (1.8% of a late site game).
        //
        // Reading them all before writing any is the same: the loop below
        // writes a city's `loyalty` and `free_city_pressure`, and a change
        // reads neither of another city's. `free_city_pressure` is read
        // only here, of the city just written. A city's loyalty is read
        // by its own change (when a wonder locks it), its own yields (the
        // loyalty band, a full-loyalty building) and its own growth; the
        // pressure a city exerts reads its population, palace, age and
        // projects, and the luxury split reads Amenities and population.
        // Cities change hands only after the loop.
        let city_ids = self.player_city_ids(pid);
        if city_ids.is_empty() {
            return;
        }
        let changes: Vec<(u32, LoyaltyChange)> = {
            let _memo = self.city_yields_query_memo();
            let ctx = self.loyalty_empire_ctx(pid);
            city_ids
                .into_iter()
                .map(|cid| {
                    (
                        cid,
                        self.loyalty_change_for_city_for_process(pid, cid, Some(&ctx)),
                    )
                })
                .collect()
        };
        let is_free_city = self.players[pid].is_free_city;
        let courted = self.somebody_holds_court();
        let mut flips = Vec::new();
        for (cid, change) in changes {
            if change.locked {
                if self.cities[&cid].loyalty.to_bits() != 100.0f64.to_bits() {
                    self.cities.get_mut(&cid).unwrap().loyalty = 100.0;
                }
                continue;
            }
            if is_free_city {
                let claims = self.claims_on_city(cid, change.foreign_pressure);
                let city = self.cities.get_mut(&cid).unwrap();
                for (civilization, pressure) in claims {
                    *city.free_city_pressure.entry(civilization).or_insert(0.0) += pressure;
                }
                city.loyalty = (city.loyalty + change.delta).clamp(0.0, 100.0);
                if city.loyalty > 0.0 {
                    continue;
                }
            } else {
                let current = self.cities[&cid].loyalty;
                let next = (current + change.delta).clamp(0.0, 100.0);
                if next.to_bits() != current.to_bits() {
                    self.cities.get_mut(&cid).unwrap().loyalty = next;
                }
                if next > 0.0 {
                    continue;
                }
            }
            if is_free_city {
                if let Some(new_owner) = self.free_city_chooses(cid) {
                    flips.push(Flip::Join(cid, new_owner));
                }
            } else if let Some(new_owner) = (courted && !self.players[pid].is_minor)
                .then(|| {
                    let pos = self.cities[&cid].pos;
                    let citizens = self.citizen_pressures_inner(pid, pos, Some(cid), true).2;
                    self.court_claims(&self.claims_on_city(cid, citizens))
                })
                .flatten()
            {
                flips.push(Flip::Join(cid, new_owner));
            } else {
                flips.push(Flip::Revolt(cid));
            }
        }

        for flip in flips {
            match flip {
                Flip::Revolt(cid) => {
                    // The world's own tally of cities this seat lost to
                    // Loyalty: the gene screen's `loyalty_revolts` column.
                    *self.players[pid]
                        .counters
                        .entry("loyalty_revolts".to_string())
                        .or_default() += 1;
                    self.revolt_to_free_cities(cid, FREE_CITY_DEFENDERS)
                }
                Flip::Join(cid, new_owner) => {
                    if !is_free_city {
                        self.note_league_rebellion(cid);
                        *self.players[pid]
                            .counters
                            .entry("loyalty_revolts".to_string())
                            .or_default() += 1;
                    }
                    self.transfer_city(cid, new_owner, false);
                    let city = self.cities.get_mut(&cid).unwrap();
                    city.asks_to_join = true;
                    city.loyalty = 100.0;
                    city.captured_from = None;
                    city.occupied_from = None;
                    city.free_city_pressure.clear();
                }
            }
        }
    }

    // -------------------------------------------------- world congress
}

#[cfg(test)]
mod founder_grievances_tests;
#[cfg(test)]
mod preslav_tests;
#[cfg(test)]
mod who_presses_tests;

#[cfg(test)]
mod speculative_loyalty_tests {
    use super::*;

    /// What a leader's own rules bring a new city, or take from it, is in the
    /// estimate made before there is one.
    #[test]
    fn a_planned_city_is_judged_by_its_leaders_own_rules() {
        let rates_with = |civ: &str, leader: Option<&str>, league: Option<&[&str]>| {
            let mut g = Game::new_full(2, 44, 24, 86_941, 200, 0, false);
            for pid in 0..2 {
                for unit in g.player_unit_ids(pid) {
                    g.remove_unit(unit);
                }
            }
            let everywhere: Vec<Pos> = g.map.tiles.keys().copied().collect();
            for pos in everywhere {
                let mut tile = crate::world::Tile::new(pos);
                tile.terrain = crate::name!("desert");
                tile.continent = Some(1 + usize::from(pos.0 >= 16));
                *g.map.tiles.get_mut(&pos).unwrap() = tile;
            }
            g.place_city(0, (8, 12), None);
            g.players[0].civ = civ.to_string();
            g.players[1].civ = "Rome".to_string();
            if let Some(leader) = leader {
                Arc::make_mut(&mut Arc::make_mut(&mut g.host).observed_leader_types)
                    .insert(0, leader.to_string());
            }
            if let Some(civics) = league {
                g.base_ruleset = crate::setup::BaseRuleset::Bbg;
                g.rules = crate::rules::Rules::base(g.base_ruleset);
                (g.players[0].civics).extend(civics.iter().map(|civic| Name::new(civic)));
            }
            // Four tiles from the capital; the same beside a luxury; far off.
            let sites = [(12, 12), (8, 16), (20, 12)];
            let beside = g.nbrs(sites[1])[0];
            g.map.tiles.get_mut(&beside).unwrap().resource = Some(crate::name!("cocoa"));
            sites.map(|site| {
                let planned = g.speculative_settlement_loyalty_per_turn(0, site, None);
                let mut founded = g.speculative_clone();
                let cid = founded.found_city_for(0, site, None);
                let real = founded.settlement_loyalty_per_turn(&founded.cities[&cid]);
                assert_eq!(planned.to_bits(), real.to_bits(), "{civ} at {site:?}");
                planned
            })
        };
        let rates = |civ: &str, leader: Option<&str>| rates_with(civ, leader, None);
        let [near, luxury, far] = rates("Egypt", None);
        assert_eq!(rates("Maya", None), [near, luxury + 3.0, far - 4.0]);
        let nzinga = rates("Kongo", Some("LEADER_NZINGA_MBANDE"));
        assert_eq!(nzinga, [near, luxury, far - 4.0]);
        assert_eq!(rates("Kongo", None), [near, luxury, far]);
        // The league's Seondeok pays from Feudalism on in every city without a Governor.
        let korea = |civics: &[&str]| rates_with("Korea", Some("LEADER_SEONDEOK"), Some(civics));
        assert_eq!(korea(&["feudalism"]), korea(&[]).map(|rate| rate - 4.0));
    }

    /// A drought takes one of the City Center's two Food, and the Desert around it
    /// has none. Fallout leaves the Center its two.
    #[test]
    fn a_lone_citizen_goes_hungry_in_a_drought() {
        let rate = |strike: fn(&mut crate::world::Tile)| {
            let mut g = Game::new_full(2, 44, 24, 86_941, 200, 0, false);
            for unit in g.units.keys().copied().collect::<Vec<_>>() {
                g.remove_unit(unit);
            }
            for tile in g.map.tiles.values_mut() {
                *tile = crate::world::Tile::new(tile.pos);
                tile.terrain = crate::name!("desert");
                tile.continent = Some(1);
            }
            g.place_city(0, (8, 12), None);
            g.players[0].civ = "Egypt".to_string();
            let site = (12, 12);
            strike(g.map.tiles.get_mut(&site).unwrap());
            let planned = g.speculative_settlement_loyalty_per_turn(0, site, None);
            let cid = g.found_city_for(0, site, None);
            let founded = g.city_loyalty_per_turn(&g.cities[&cid]);
            assert_eq!(planned.to_bits(), founded.to_bits());
            founded
        };
        let fed = rate(|_| {});
        assert_eq!(rate(|tile| tile.drought = true), fed - 4.0);
        assert_eq!(rate(|tile| tile.fallout_until = 999), fed);
    }

    #[test]
    fn speculative_loyalty_per_turn_and_bounds_match_full_founding() {
        for seed in [42u64, 918, 2025] {
            let mut game = Game::new_full(4, 32, 22, seed, 250, 0, false);
            let sites: Vec<Pos> = game
                .map
                .tiles
                .values()
                .filter(|tile| {
                    !game.rules.is_water(tile)
                        && game.rules.is_passable(tile)
                        && tile.owner_city.is_none()
                        && game.city_at(tile.pos).is_none()
                })
                .map(|tile| tile.pos)
                .take(12)
                .collect();
            for pid in 0..2 {
                let ctx = game.loyalty_empire_ctx(pid);
                for &site in &sites {
                    let mut full = game.speculative_clone();
                    let cid = full.found_city_for(pid, site, None);
                    let expected = full.settlement_loyalty_per_turn(&full.cities[&cid]);
                    let fast = game.speculative_settlement_loyalty_per_turn(pid, site, Some(&ctx));
                    assert_eq!(
                        fast.to_bits(),
                        expected.to_bits(),
                        "seed={seed} pid={pid} site={site:?}: fast={fast} expected={expected}"
                    );
                    match game.speculative_settlement_loyalty_bounds(pid, site, &ctx) {
                        SpeculativeLoyaltyBounds::LockedZero => {
                            assert_eq!(expected, 0.0);
                        }
                        SpeculativeLoyaltyBounds::Range { base } => {
                            assert!(
                                expected >= base - 10.0 - 1e-9 && expected <= base + 6.0 + 1e-9,
                                "seed={seed} pid={pid} site={site:?}: expected={expected} outside [{}, {}]",
                                base - 10.0,
                                base + 6.0
                            );
                        }
                        SpeculativeLoyaltyBounds::Unknown => {}
                    }
                }
            }
            // Also verify with native settler lens populated.
            let lens = Arc::new(game.board_settler_lens(0));
            game.observed_settlement_loyalty = Some(lens);
            let ctx = game.loyalty_empire_ctx(0);
            for &site in sites.iter().take(6) {
                let mut full = game.speculative_clone();
                let cid = full.found_city_for(0, site, None);
                let expected = full.settlement_loyalty_per_turn(&full.cities[&cid]);
                let fast = game.speculative_settlement_loyalty_per_turn(0, site, Some(&ctx));
                assert_eq!(
                    fast.to_bits(),
                    expected.to_bits(),
                    "with-lens seed={seed} site={site:?}: fast={fast} expected={expected}"
                );
                if let SpeculativeLoyaltyBounds::Range { base } =
                    game.speculative_settlement_loyalty_bounds(0, site, &ctx)
                {
                    assert!(
                        expected >= base - 10.0 - 1e-9 && expected <= base + 6.0 + 1e-9,
                        "with-lens seed={seed} site={site:?}: expected={expected} outside [{}, {}]",
                        base - 10.0,
                        base + 6.0
                    );
                }
            }
        }
    }
}
