//! Religion: pantheons, founding, beliefs, followers, and theological
//! combat.
//!
//! The pantheon (`do_choose_pantheon`, `pantheon_effect`, the Holy Site
//! heal), founding a religion (`do_found_religion`, `religions_founded`,
//! `religion_founder`), beliefs and their effects (`religion_belief_effect`,
//! `founder_belief_yields`, combat belief bonuses), a city's religion and
//! followers, and religious units: theological strength and its preview,
//! `do_theological_attack`, `do_heal_religious` and `do_evangelize_belief`.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use super::*;
use crate::small_list::SmallList;

#[derive(Clone, Copy)]
struct BeliefSlot {
    cat: u8,
    idx: u16,
    eff_start: u16,
    eff_len: u8,
    /// One past its row in `founder_rows`, or zero without one.
    founder_row: u16,
    effect_mask: u64,
}

pub(crate) struct BeliefEffectTable {
    by_id: Vec<BeliefSlot>,
    effects_flat: Vec<(Name, f64)>,
    /// Pre-extracted 12 founder-belief yield coefficients of each belief that has any,
    /// found through its slot. Names number in the thousands and beliefs do not:
    /// `[gold_per_city, gold_per_followers, gold_per_commercial_hub,
    ///   culture_per_followers, culture_per_foreign_followers, culture_per_theater_square,
    ///   science_per_followers, science_per_campus,
    ///   faith_per_city, faith_per_foreign_city, faith_per_holy_site, yield_per_wonder_city,
    ///   gold_per_city_at_theology, faith_per_city_at_theology,
    ///   foreign_followers_per_culture, foreign_followers_per_science]`.
    founder_rows: Vec<[f64; 16]>,
    /// Whether this belief contributes any science or culture via founder yields.
    founder_has_sci_cul: Vec<bool>,
}

impl BeliefEffectTable {
    const NONE_CAT: u8 = 0;
    const FOUNDER_CAT: u8 = 1;
    const FOLLOWER_CAT: u8 = 2;
    const ENHANCER_CAT: u8 = 3;
    const WORSHIP_CAT: u8 = 4;

    fn build(rules: &crate::rules::Rules) -> Self {
        let mut by_id: Vec<BeliefSlot> = Vec::new();
        let mut effects_flat: Vec<(Name, f64)> = Vec::new();
        let mut founder_rows: Vec<[f64; 16]> = Vec::new();
        let mut founder_has_sci_cul: Vec<bool> = Vec::new();
        let empty = BeliefSlot {
            cat: Self::NONE_CAT,
            idx: 0,
            eff_start: 0,
            eff_len: 0,
            founder_row: 0,
            effect_mask: 0,
        };
        let mut insert_map = |cat: u8, map: &crate::specmap::SpecMap<crate::rules::BeliefSpec>| {
            for (idx, (&name, spec)) in map.iter().enumerate() {
                let id = name.id() as usize;
                if id >= by_id.len() {
                    by_id.resize(id + 1, empty);
                    founder_has_sci_cul.resize(id + 1, false);
                }
                if by_id[id].cat == Self::NONE_CAT && idx <= usize::from(u16::MAX) {
                    let mut mask = 0u64;
                    let eff_start = effects_flat.len();
                    for (eff_name, eff_val) in spec.effects.iter_named() {
                        mask |= 1u64 << (eff_name.id() & 63);
                        effects_flat.push((eff_name, eff_val));
                    }
                    let eff_len = effects_flat.len() - eff_start;
                    let (eff_start_u16, eff_len_u8) =
                        if eff_start <= usize::from(u16::MAX) && eff_len <= usize::from(u8::MAX) {
                            (eff_start as u16, eff_len as u8)
                        } else {
                            (u16::MAX, 0)
                        };
                    by_id[id] = BeliefSlot {
                        cat,
                        idx: idx as u16,
                        eff_start: eff_start_u16,
                        eff_len: eff_len_u8,
                        founder_row: 0,
                        effect_mask: mask,
                    };
                    if !spec.effects.is_empty() {
                        let row = [
                            spec.effects.get("gold_per_city").copied().unwrap_or(0.0),
                            spec.effects
                                .get("gold_per_followers")
                                .copied()
                                .unwrap_or(0.0),
                            spec.effects
                                .get("gold_per_commercial_hub")
                                .copied()
                                .unwrap_or(0.0),
                            spec.effects
                                .get("culture_per_followers")
                                .copied()
                                .unwrap_or(0.0),
                            spec.effects
                                .get("culture_per_foreign_followers")
                                .copied()
                                .unwrap_or(0.0),
                            spec.effects
                                .get("culture_per_theater_square")
                                .copied()
                                .unwrap_or(0.0),
                            spec.effects
                                .get("science_per_followers")
                                .copied()
                                .unwrap_or(0.0),
                            spec.effects
                                .get("science_per_campus")
                                .copied()
                                .unwrap_or(0.0),
                            spec.effects.get("faith_per_city").copied().unwrap_or(0.0),
                            spec.effects
                                .get("faith_per_foreign_city")
                                .copied()
                                .unwrap_or(0.0),
                            spec.effects
                                .get("faith_per_holy_site")
                                .copied()
                                .unwrap_or(0.0),
                            spec.effects
                                .get("yield_per_wonder_city")
                                .copied()
                                .unwrap_or(0.0),
                            spec.effects
                                .get("gold_per_city_at_theology")
                                .copied()
                                .unwrap_or(0.0),
                            spec.effects
                                .get("faith_per_city_at_theology")
                                .copied()
                                .unwrap_or(0.0),
                            spec.effects
                                .get("foreign_followers_per_culture")
                                .copied()
                                .unwrap_or(0.0),
                            spec.effects
                                .get("foreign_followers_per_science")
                                .copied()
                                .unwrap_or(0.0),
                        ];
                        if row.iter().any(|&v| v != 0.0) {
                            founder_rows.push(row);
                            by_id[id].founder_row = founder_rows.len() as u16;
                            founder_has_sci_cul[id] = row[3] != 0.0
                                || row[4] != 0.0
                                || row[5] != 0.0
                                || row[6] != 0.0
                                || row[7] != 0.0
                                || row[11] != 0.0
                                || row[14] != 0.0
                                || row[15] != 0.0;
                        }
                    }
                }
            }
        };
        insert_map(Self::FOUNDER_CAT, &rules.beliefs.founder);
        insert_map(Self::FOLLOWER_CAT, &rules.beliefs.follower);
        insert_map(Self::ENHANCER_CAT, &rules.beliefs.enhancer);
        insert_map(Self::WORSHIP_CAT, &rules.beliefs.worship);
        Self {
            by_id,
            effects_flat,
            founder_rows,
            founder_has_sci_cul,
        }
    }

    #[inline]
    fn slot(&self, belief: Name) -> BeliefSlot {
        self.by_id
            .get(belief.id() as usize)
            .copied()
            .unwrap_or(BeliefSlot {
                cat: Self::NONE_CAT,
                idx: 0,
                eff_start: 0,
                eff_len: 0,
                founder_row: 0,
                effect_mask: 0,
            })
    }

    #[inline]
    fn founder_row(&self, belief: Name) -> Option<&[f64; 16]> {
        let row = usize::from(self.by_id.get(belief.id() as usize)?.founder_row);
        self.founder_rows.get(row.checked_sub(1)?)
    }

    #[inline]
    fn spec<'a>(
        &self,
        rules: &'a crate::rules::Rules,
        slot: BeliefSlot,
    ) -> Option<&'a crate::rules::BeliefSpec> {
        let idx = usize::from(slot.idx);
        match slot.cat {
            Self::FOUNDER_CAT => rules.beliefs.founder.value_at(idx),
            Self::FOLLOWER_CAT => rules.beliefs.follower.value_at(idx),
            Self::ENHANCER_CAT => rules.beliefs.enhancer.value_at(idx),
            Self::WORSHIP_CAT => rules.beliefs.worship.value_at(idx),
            _ => None,
        }
    }
}

#[inline]
fn with_belief_effect_table<R>(
    rules: &crate::rules::Rules,
    f: impl FnOnce(Option<&BeliefEffectTable>) -> R,
) -> R {
    let table = rules
        .belief_effect_table
        .get_or_init(|| BeliefEffectTable::build(rules));
    f(Some(table))
}

/// One row of a Civ VI city banner's religion list as a live host showed it
/// (`DLC/Expansion2/UI/CityBanners/CityBannerManager.lua:1938-1950`).
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ObservedCityFaith {
    /// The faith by its CIVVIS name; `None` for citizens following none
    /// (the host's pantheon row).
    pub religion: Option<String>,
    /// Citizens following it.
    pub followers: i32,
    /// Pressure accumulated over the city's life, the banner tooltip's figure.
    pub pressure: f64,
    /// Pressure arriving each turn.
    pub per_turn: f64,
}

/// How far a lost religious unit moves pressure, by theological combat or by
/// condemnation: Civ VI's `RELIGION_SPREAD_RANGE_COMBAT_VICTORY` and
/// `RELIGION_SPREAD_RANGE_UNIT_CAPTURE`. In 11 live games of 2026-12-23, 105
/// kills each moved 250 in every seen city out to six tiles and none from
/// seven.
pub(super) const RELIGIOUS_COMBAT_RADIUS: i32 = 6;

/// "Must still have 3 spread charges": what the host asks of an Apostle before
/// it evangelizes a belief or launches the Inquisition. A Lavra's or an
/// Orator's extra charges are above it.
pub(super) const APOSTLE_UNSPENT_CHARGES: i32 = 3;
/// `RELIGION_SPREAD_STRENGTH_PERCENTAGE` over 100: what a point of Religious Strength
/// spreads.
const SPREAD_PER_STRENGTH: f64 = 2.0;

impl Game {
    /// What the host's banner showed of `religion` in city `cid`: its lifetime
    /// pressure and the lifetime pressure of every row together, the
    /// religionless row included. `None` when the host has shown no rows for
    /// the city, which is every city of a simulated game.
    pub fn observed_city_faith_pressure(&self, cid: u32, religion: &str) -> Option<(f64, f64)> {
        let rows = self.observed_city_faiths.get(&cid)?;
        let own = rows
            .iter()
            .filter(|row| row.religion.as_deref() == Some(religion))
            .map(|row| row.pressure)
            .sum();
        let total = rows.iter().map(|row| row.pressure).sum();
        Some((own, total))
    }

    pub fn religions_founded(&self) -> usize {
        self.players.iter().filter(|p| p.religion.is_some()).count()
    }

    /// The four religion beliefs exclude the pantheon. The native mirror
    /// retains the pantheon in `religion_beliefs` for its effects, whereas
    /// founding in the simulator replaces that list with the founding pair.
    /// ReligionScreen.lua:12,1262 counts four entries in `religion.Beliefs`
    /// and displays the pantheon separately (:1022).
    pub(crate) fn religion_belief_count(&self, pid: usize) -> usize {
        let player = &self.players[pid];
        let pantheon = player.pantheon.as_deref();
        player
            .religion_beliefs
            .iter()
            .filter(|belief| {
                !self.rules.beliefs.pantheon.contains_key(belief)
                    && pantheon != Some(belief.as_str())
            })
            .count()
            + player.host_unmapped_religion_beliefs
    }

    pub(super) fn pantheon_effect(
        &self,
        pid: usize,
        effect: impl crate::effect_map::EffectKey,
    ) -> f64 {
        let Some(belief) = self.player_pantheon_spec(pid) else {
            return 0.0;
        };
        if belief.effects.is_empty() {
            return 0.0;
        }
        effect.in_effects(&belief.effects).unwrap_or(0.0)
    }

    /// Total Pressure competing for this city's Citizens, atheists included.
    fn city_total_pressure(&self, city: &City) -> f64 {
        city.pressure
            .values()
            .copied()
            .filter(|pressure| *pressure > 0.0)
            .sum::<f64>()
            + city.atheist_pressure.max(0.0)
    }

    /// Citizens following one row of the city's religion list: a faith by
    /// name, or with `None` the Citizens following no religion.
    ///
    /// Civ VI seats every Citizen. Each row's quota is `Population * Pressure
    /// / Sum of all Religious and Atheist Pressures`; every row takes the
    /// whole part of its quota and the Citizens left over go one each to the
    /// largest fractional parts (the largest-remainder method). Read off the
    /// banner rows of live Deity game civvis-20261110T031523Z
    /// (`CityBannerManager.lua:1938-1950`, `GetReligionsInCity()`): 1,489 of
    /// 1,493 city-turns, where rounding each row on its own gave a city of 3
    /// Citizens at quotas 1.58, 0.80 and 0.62 two followers of the first faith
    /// and the host showed one each. A tied remainder goes to the greater
    /// Pressure, then to a faith ahead of the religionless row.
    fn city_row_followers(&self, city: &City, row: Option<&str>) -> i32 {
        let total = self.city_total_pressure(city);
        self.city_row_followers_with_total(city, row, total)
    }

    fn city_row_followers_with_total(&self, city: &City, row: Option<&str>, total: f64) -> i32 {
        let pop = city.pop.max(0);
        if pop == 0 || total <= f64::EPSILON {
            return 0;
        }
        let pop_f = pop as f64;
        let atheist = city.atheist_pressure.max(0.0);
        // Most cities hold 1-4 active faith rows; collect `(pressure, part)`
        // in one pass, on the stack, so we never walk `city.pressure`
        // twice or recompute `pop * pressure / total` and `.floor()`.
        let mut entries = SmallList::<(f64, f64), 16>::new((0.0, 0.0));
        let mut seated = 0.0;
        let mut target = None;
        for (name, &pressure) in &city.pressure {
            if pressure <= 0.0 {
                continue;
            }
            let quota = pop_f * pressure / total;
            let whole = quota.floor();
            let part = quota - whole;
            seated += whole;
            if row == Some(name.as_str()) {
                target = Some((entries.len(), pressure, whole, part));
            }
            entries.push((pressure, part));
        }
        if atheist > 0.0 {
            let quota = pop_f * atheist / total;
            let whole = quota.floor();
            let part = quota - whole;
            seated += whole;
            if row.is_none() {
                target = Some((entries.len(), atheist, whole, part));
            }
            entries.push((atheist, part));
        }
        let Some((index, pressure, whole, part)) = target else {
            return 0;
        };
        let left = pop_f - seated;
        let mut ahead = 0usize;
        for (other, &(other_pressure, other_part)) in entries.iter().enumerate() {
            if other_part > part
                || (other_part == part
                    && (other_pressure > pressure || (other_pressure == pressure && other < index)))
            {
                ahead += 1;
            }
        }
        (whole + f64::from((ahead as f64) < left)) as i32
    }

    /// Compute follower counts for both `best_row` and (when `need_atheist` is
    /// set) the religionless row in a single pass over `city.pressure`.
    #[cold]
    #[inline(never)]
    fn city_majority_and_atheist_followers(
        city: &City,
        best_row: &str,
        total: f64,
        pop: i32,
        need_atheist: bool,
    ) -> (i32, i32) {
        let pop_f = pop as f64;
        let atheist = city.atheist_pressure.max(0.0);
        let mut entries = SmallList::<(f64, f64), 16>::new((0.0, 0.0));
        let mut seated = 0.0;
        let mut best_target = None;
        let mut atheist_target = None;
        for (name, &pressure) in &city.pressure {
            if pressure <= 0.0 {
                continue;
            }
            let quota = pop_f * pressure / total;
            let whole = quota.floor();
            let part = quota - whole;
            seated += whole;
            if name.as_str() == best_row {
                best_target = Some((entries.len(), pressure, whole, part));
            }
            entries.push((pressure, part));
        }
        if atheist > 0.0 {
            let quota = pop_f * atheist / total;
            let whole = quota.floor();
            let part = quota - whole;
            seated += whole;
            if need_atheist {
                atheist_target = Some((entries.len(), atheist, whole, part));
            }
            entries.push((atheist, part));
        }
        let left = pop_f - seated;
        let seat = |target: Option<(usize, f64, f64, f64)>| -> i32 {
            let Some((index, pressure, whole, part)) = target else {
                return 0;
            };
            let mut ahead = 0usize;
            for (other, &(other_pressure, other_part)) in entries.iter().enumerate() {
                if other_part > part
                    || (other_part == part
                        && (other_pressure > pressure
                            || (other_pressure == pressure && other < index)))
                {
                    ahead += 1;
                }
            }
            (whole + f64::from((ahead as f64) < left)) as i32
        };
        let best_followers = seat(best_target);
        let atheist_followers = if need_atheist && best_followers * 2 == pop {
            seat(atheist_target)
        } else {
            0
        };
        (best_followers, atheist_followers)
    }

    /// A city's majority religion: the faith with the most followers, when
    /// they are more than half of its Citizens, or exactly half with the
    /// religionless Citizens not out-pressing it.
    ///
    /// Followers are whole Citizens ([`Game::city_row_followers`]), so this is
    /// not "more than half of all Pressure". Against the host's own
    /// `GetMajorityReligion()` on 1,493 city-turns of live Deity game
    /// civvis-20261110T031523Z this rule agreed on every one and the Pressure
    /// share rule on 1,363: a city of 3 at 52.6% of the Pressure had one
    /// follower of three and no majority; cities of 2, 4 and 6 at exactly half
    /// their Citizens held one whenever the faith's Pressure was at least the
    /// religionless row's (100 v 100, 202 v 200, 470 v 350) and none below it
    /// (80 v 100, 148 v 200).
    ///
    /// The faith with the most Pressure is the faith with the most followers:
    /// quotas rise with Pressure and a remainder seat never lifts a row past
    /// one with a larger quota.
    #[inline]
    pub fn city_religion<'a>(&self, city: &'a City) -> Option<&'a str> {
        if city.pressure.is_empty() {
            return None;
        }
        if city.pressure.len() == 1 {
            let (name, &value) = city.pressure.first_key_value()?;
            if value <= 0.0 {
                return None;
            }
            let atheist = city.atheist_pressure.max(0.0);
            if value + atheist <= f64::EPSILON {
                return None;
            }
            // With a single faith and atheist pressure, largest-remainder seating
            // of `pop > 0` Citizens gives the faith a majority (or a half-pop tie
            // not out-pressed by atheists) iff `value >= city.atheist_pressure`.
            return if city.pop > 0 {
                (value >= city.atheist_pressure).then_some(name.as_str())
            } else {
                (value * 2.0 > value + atheist).then_some(name.as_str())
            };
        }
        Self::city_religion_multi(city)
    }

    #[inline(never)]
    fn city_religion_multi(city: &City) -> Option<&str> {
        // Single pass in `BTreeMap` key order preserves exact float summation
        // and breaks tied Pressure in favor of the earlier (smaller) faith name.
        let mut pressure_sum = 0.0;
        let mut best_name: Option<&String> = None;
        let mut best_pressure = 0.0;
        for (name, &value) in &city.pressure {
            if value > 0.0 {
                pressure_sum += value;
                if value > best_pressure {
                    best_pressure = value;
                    best_name = Some(name);
                }
            }
        }
        let best_name = best_name?.as_str();
        let atheist = city.atheist_pressure.max(0.0);
        let total = pressure_sum + atheist;
        if total <= f64::EPSILON {
            return None;
        }
        let pop = city.pop.max(0);
        if pop == 0 {
            // No Citizens to seat: keep the Pressure share reading.
            return (best_pressure * 2.0 > total).then_some(best_name);
        }
        // The whole part of the quota settles most cities without seating
        // anyone: already past half, exactly half without being out-pressed
        // by atheist pressure, or unable to reach half with one more.
        let pop_f = pop as f64;
        let quota = pop_f * best_pressure / total;
        let whole = quota as i32;
        if whole * 2 > pop || (whole * 2 == pop && city.atheist_pressure <= best_pressure) {
            return Some(best_name);
        }
        if (whole + 1) * 2 < pop {
            return None;
        }
        let need_atheist = city.atheist_pressure > best_pressure;
        let (followers, atheist_followers) =
            Self::city_majority_and_atheist_followers(city, best_name, total, pop, need_atheist);
        if followers * 2 > pop {
            return Some(best_name);
        }
        let tied_and_out_pressed = need_atheist && atheist_followers == followers;
        (followers * 2 == pop && !tied_and_out_pressed).then_some(best_name)
    }

    #[inline]
    /// The effect a belief pays to the founder of its religion alone: Holy
    /// Order's discount in all the founder's cities and Missionary Zeal for
    /// the founder's units ship behind `PLAYER_FOUNDED_RELIGION_REQUIREMENTS`.
    /// Mvemba shares some of them (`game/borrowed_beliefs.rs`).
    pub(super) fn own_religion_effect(&self, pid: usize, effect: Name) -> f64 {
        let player = &self.players[pid];
        match player.religion.as_deref() {
            Some(religion) => self.religion_belief_effect(religion, effect),
            None if self.base_ruleset.uses_bbg() => 0.0,
            None => (player.borrowed_beliefs.iter())
                .map(|&belief| self.belief_effect(belief, effect))
                .sum(),
        }
    }

    pub(super) fn belief_effect(&self, belief: Name, effect: Name) -> f64 {
        self.belief_spec_for(belief)
            .and_then(|spec| spec.effects.get_name(effect))
            .unwrap_or(0.0)
    }

    pub(super) fn religion_founder(&self, religion: &str) -> Option<usize> {
        let target = religion.as_bytes();
        self.players
            .iter()
            .find(|p| {
                p.religion
                    .as_deref()
                    .is_some_and(|r| crate::specmap::same_bytes(r.as_bytes(), target))
            })
            .map(|p| p.id)
    }

    #[inline]
    fn belief_spec_for(&self, belief: Name) -> Option<&crate::rules::BeliefSpec> {
        let Some(slot) = with_belief_effect_table(&self.rules, |tbl| tbl.map(|t| t.slot(belief)))
        else {
            return self
                .rules
                .beliefs
                .founder
                .get_interned(belief)
                .or_else(|| self.rules.beliefs.follower.get_interned(belief))
                .or_else(|| self.rules.beliefs.enhancer.get_interned(belief))
                .or_else(|| self.rules.beliefs.worship.get_interned(belief));
        };
        let idx = usize::from(slot.idx);
        match slot.cat {
            BeliefEffectTable::FOUNDER_CAT => self.rules.beliefs.founder.value_at(idx),
            BeliefEffectTable::FOLLOWER_CAT => self.rules.beliefs.follower.value_at(idx),
            BeliefEffectTable::ENHANCER_CAT => self.rules.beliefs.enhancer.value_at(idx),
            BeliefEffectTable::WORSHIP_CAT => self.rules.beliefs.worship.value_at(idx),
            _ => None,
        }
    }

    #[inline]
    pub(super) fn founder_belief_effect_named(&self, founder: usize, effect_name: Name) -> f64 {
        let beliefs = &self.players[founder].religion_beliefs;
        let eff_bit = 1u64 << (effect_name.id() & 63);
        with_belief_effect_table(&self.rules, |tbl| {
            let mut total = 0.0;
            if let Some(tbl) = tbl {
                for &belief in beliefs {
                    let slot = tbl.slot(belief);
                    if (slot.effect_mask & eff_bit) == 0 {
                        continue;
                    }
                    if slot.eff_start != u16::MAX {
                        let start = usize::from(slot.eff_start);
                        let end = start + usize::from(slot.eff_len);
                        for &(k, v) in &tbl.effects_flat[start..end] {
                            if k == effect_name {
                                total += v;
                                break;
                            }
                        }
                    } else if let Some(spec) = tbl.spec(&self.rules, slot) {
                        if let Some(value) = spec.effects.get_name(effect_name) {
                            total += value;
                        }
                    }
                }
            } else {
                for &belief in beliefs {
                    if let Some(spec) = self.belief_spec_for(belief) {
                        if let Some(value) = spec.effects.get_name(effect_name) {
                            total += value;
                        }
                    }
                }
            }
            total
        })
    }

    pub(super) fn religion_belief_effect(
        &self,
        religion: &str,
        effect: impl crate::effect_map::EffectKey,
    ) -> f64 {
        let Some((&effect_name, ())) = self.rules.effect_index.beliefs.get_key_value(effect) else {
            return 0.0;
        };
        let Some(founder) = self.religion_founder(religion) else {
            return 0.0;
        };
        if self.players[founder].religion_beliefs.is_empty() {
            return 0.0;
        }
        self.founder_belief_effect_named(founder, effect_name)
    }

    /// What the beliefs of `city`'s majority religion add to `effect`, and in
    /// India the follower beliefs of the other religions there
    /// (`game/follower_beliefs.rs`).
    pub(super) fn city_religion_belief_effect(
        &self,
        city: &City,
        effect: impl crate::effect_map::EffectKey,
    ) -> f64 {
        if city.pressure.is_empty() {
            return 0.0;
        }
        let Some((&effect_name, ())) = self.rules.effect_index.beliefs.get_key_value(effect) else {
            return 0.0;
        };
        let minority = self.minority_follower_belief_effect(city, effect_name);
        let Some(religion) = self.city_religion(city) else {
            return minority;
        };
        let Some(founder) = self.religion_founder(religion) else {
            return minority;
        };
        if self.players[founder].religion_beliefs.is_empty() {
            return minority;
        }
        if self.beliefs_wait(city) {
            return minority;
        }
        self.founder_belief_effect_named(founder, effect_name) + minority
    }

    /// The map stores religious pressure rather than a separate follower
    /// roster. Citizens are seated among the represented faiths and the
    /// religionless by Civ VI's largest-remainder split of `Population *
    /// Pressure / Sum of all Religious and Atheist Pressures`; see
    /// [`Game::city_row_followers`].
    pub(super) fn religious_followers_in_city(&self, city: &City, religion: &str) -> f64 {
        if city.pressure.get(religion).copied().unwrap_or(0.0) <= 0.0 {
            return 0.0;
        }
        f64::from(self.city_row_followers(city, Some(religion)))
    }

    /// Fast check whether the religion that pays `pid` has any founder belief
    /// yielding Science or Culture (e.g., World Church, Stewardship,
    /// Cross-Cultural Dialogue, Lay Ministry, Sacred Places).
    #[inline]
    pub(super) fn founder_belief_has_science_or_culture(&self, pid: usize) -> bool {
        if self.is_paid_for_faith_abroad(pid) {
            return true;
        }
        let Some((_, beliefs)) = self.religion_that_pays(pid) else {
            return false;
        };
        if beliefs.is_empty() {
            return false;
        }
        let table = self
            .rules
            .belief_effect_table
            .get_or_init(|| BeliefEffectTable::build(&self.rules));
        beliefs.iter().any(|&belief| {
            table
                .founder_has_sci_cul
                .get(belief.id() as usize)
                .copied()
                .unwrap_or(false)
        })
    }

    /// What its religion pays the player who founded it: the beliefs, and
    /// Arabia's Science beside them.
    pub(super) fn founder_belief_yields(&self, pid: usize) -> Yields {
        let mut paid = self.beliefs_pay_founder(pid);
        paid.science += self.last_prophet_science(pid);
        paid
    }

    /// `ALLIANCE_YIELDS_FROM_FOLLOWING_ALLY_RELIGION`: at Level 3 of a Religious
    /// Alliance, 1 Faith for each citizen of `pid`'s cities who follows the
    /// religion the ally founded. The library pays it to the player
    /// (`LOC_PLAYER_YIELD_FAITH_FROM_ALLIANCES`, 0x925d04), so no percentage of a
    /// city touches it.
    pub(super) fn faith_from_an_allys_religion(&self, pid: usize) -> f64 {
        if self.players[pid].alliances.is_empty() {
            return 0.0;
        }
        self.alliance_partner(pid, "religious", 3)
            .and_then(|partner| self.players[partner].religion.as_deref())
            .map_or(0.0, |religion| {
                self.player_city_ids(pid)
                    .iter()
                    .map(|city| self.religious_followers_in_city(&self.cities[city], religion))
                    .sum()
            })
    }

    fn beliefs_pay_founder(&self, pid: usize) -> Yields {
        let Some((religion, beliefs)) = self.religion_that_pays(pid) else {
            return Yields::default();
        };
        if beliefs.is_empty() {
            return Yields::default();
        }
        let table = self
            .rules
            .belief_effect_table
            .get_or_init(|| BeliefEffectTable::build(&self.rules));
        let mut coeffs = [0.0f64; 16];
        let mut any_coeff = false;
        for &belief in beliefs {
            if let Some(row) = table.founder_row(belief) {
                any_coeff = true;
                for (acc, &v) in coeffs.iter_mut().zip(row.iter()) {
                    *acc += v;
                }
            }
        }
        if !any_coeff {
            return Yields::default();
        }
        let [gold_per_city, gold_per_followers, gold_per_commercial_hub, culture_per_followers, culture_per_foreign_followers, culture_per_theater_square, science_per_followers, science_per_campus, faith_per_city, faith_per_foreign_city, faith_per_holy_site, yield_per_wonder_city, gold_per_city_at_theology, faith_per_city_at_theology, foreign_followers_per_culture, foreign_followers_per_science] =
            coeffs;
        // `BBG_UTILS_PLAYER_HAS_CIVIC_THEOLOGY_REQSET`, two rows of the league's.
        let theology = (gold_per_city_at_theology != 0.0 || faith_per_city_at_theology != 0.0)
            && self.players[pid].civics.contains(&crate::name!("theology"));
        let (gold_per_city, faith_per_city) = if theology {
            (
                gold_per_city + gold_per_city_at_theology,
                faith_per_city + faith_per_city_at_theology,
            )
        } else {
            (gold_per_city, faith_per_city)
        };

        let need_following = gold_per_city != 0.0 || faith_per_city != 0.0;
        let need_foreign_following = faith_per_foreign_city != 0.0;
        let need_all_followers = gold_per_followers != 0.0
            || culture_per_followers != 0.0
            || science_per_followers != 0.0;
        let need_foreign_followers = culture_per_foreign_followers != 0.0
            || foreign_followers_per_culture != 0.0
            || foreign_followers_per_science != 0.0;
        let need_holy_sites = faith_per_holy_site != 0.0;
        let need_theater_squares = culture_per_theater_square != 0.0;
        let need_wonder_cities = yield_per_wonder_city != 0.0;
        let need_campuses = science_per_campus != 0.0;
        let need_commercial_hubs = gold_per_commercial_hub != 0.0;
        let need_own_followed = need_following
            || need_holy_sites
            || need_theater_squares
            || need_wonder_cities
            || need_campuses
            || need_commercial_hubs;
        let need_followed = need_own_followed || need_foreign_following;

        if !need_followed && !need_all_followers && !need_foreign_followers {
            return Yields::default();
        }

        let holy_site_name = crate::name!("holy_site");
        let theater_square_name = crate::name!("theater_square");
        let campus_name = crate::name!("campus");
        let commercial_hub_name = crate::name!("commercial_hub");

        let mut following = 0.0;
        let mut foreign_following = 0.0;
        let mut followers = 0.0;
        let mut foreign_followers = 0.0;
        let mut holy_sites = 0.0;
        let mut theater_squares = 0.0;
        let mut wonder_cities = 0.0;
        let mut campuses = 0.0;
        let mut commercial_hubs = 0.0;

        for city in self.cities.values() {
            if city.pressure.is_empty() {
                continue;
            }
            let foreign = city.owner != pid;
            if need_all_followers || (need_foreign_followers && foreign) {
                let count = self.religious_followers_in_city(city, religion);
                if need_all_followers {
                    followers += count;
                }
                if need_foreign_followers && foreign {
                    foreign_followers += count;
                }
            }
            if (need_own_followed || (need_foreign_following && foreign))
                && self.city_religion(city) == Some(religion)
            {
                following += 1.0;
                if foreign {
                    foreign_following += 1.0;
                }
                if need_wonder_cities && !city.wonders.is_empty() {
                    wonder_cities += 1.0;
                }
                if (need_holy_sites
                    || need_theater_squares
                    || need_campuses
                    || need_commercial_hubs)
                    && !city.districts.0.is_empty()
                {
                    for &(district, ref positions) in &city.districts.0 {
                        let family = self.district_family(district);
                        let is_hs = need_holy_sites && family == holy_site_name;
                        let is_ts = need_theater_squares && family == theater_square_name;
                        let is_cp = need_campuses && family == campus_name;
                        let is_ch = need_commercial_hubs && family == commercial_hub_name;
                        if !(is_hs || is_ts || is_cp || is_ch) {
                            continue;
                        }
                        let mut active = 0usize;
                        for &position in positions {
                            if self.district_is_active(city, district, position) {
                                active += 1;
                            }
                        }
                        if active > 0 {
                            let active_f = active as f64;
                            if is_hs {
                                holy_sites += active_f;
                            }
                            if is_ts {
                                theater_squares += active_f;
                            }
                            if is_cp {
                                campuses += active_f;
                            }
                            if is_ch {
                                commercial_hubs += active_f;
                            }
                        }
                    }
                }
            }
        }
        let sacred_places = yield_per_wonder_city * wonder_cities;
        // `PerXItems` is a share, not a full group: World Church went up a quarter
        // of a Culture with each follower in the logs (`0x9fe268` divides in 256ths).
        let groups = |size: f64| {
            if size > 0.0 {
                foreign_followers / size
            } else {
                0.0
            }
        };
        Yields {
            // ⚠ Every arm here has a belief that sets it, and that is
            // checked: `tools/civvis_inert.py` fails when this function prices
            // a key no belief supplies.
            //
            // ⚠⚠ THE SHAPES HERE ARE GATHERING STORM'S, NOT THE BASE GAME'S,
            // AND THE TWO DISAGREE ABOUT EXACTLY THESE BELIEFS. Vanilla pays
            // Tithe per follower, World Church and Pilgrimage on what is
            // foreign, and ships Church Property; `Expansion2_RemoveData.xml`
            // deletes all four of those modifiers and `Expansion2_Beliefs.xml`
            // replaces them with the per-city and per-follower forms below.
            // #2049 read the domestic/foreign distinction out of a compiled
            // cache that happened to hold the base game and changed these to
            // match it; #2050 put them back. See `docs/FIDELITY.md`. The base
            // game's forms belong to `mods/standard-rules` and
            // `mods/rise-and-fall`, which set them.
            gold: gold_per_city * following
                + gold_per_followers * followers
                + gold_per_commercial_hub * commercial_hubs
                + sacred_places,
            culture: culture_per_followers * followers
                + culture_per_foreign_followers * foreign_followers
                + groups(foreign_followers_per_culture)
                + culture_per_theater_square * theater_squares
                + sacred_places,
            science: science_per_followers * followers
                + groups(foreign_followers_per_science)
                + science_per_campus * campuses
                + sacred_places,
            faith: faith_per_city * following
                + faith_per_foreign_city * foreign_following
                + faith_per_holy_site * holy_sites
                + sacred_places,
            ..Yields::default()
        }
    }

    /// The league's Defender of the Faith, which asks as well that the unit is the
    /// one attacked. The rest of the test is `religious_combat_belief_bonus`'s.
    pub(super) fn belief_defense_strength(&self, unit: &Unit) -> f64 {
        let tables = super::embarkation::embark_unit_tables(&self.rules);
        if !tables.belief_defends || tables.is_religious_combat_exempt(unit.kind) {
            return 0.0;
        }
        let Some((religion, beliefs)) = self.religion_fought_for(unit) else {
            return 0.0;
        };
        let at_home = self.city_with_land(unit.pos).is_some_and(|city| {
            city.owner == unit.owner && self.city_religion(city) == Some(religion)
        });
        if at_home {
            let effect = crate::name!("friendly_city_defense_strength");
            (beliefs.iter())
                .map(|&belief| self.belief_effect(belief, effect))
                .sum()
        } else {
            0.0
        }
    }

    /// Just War and Defender of the Faith, which ship the same requirement set
    /// bar one argument: both are TEST_ALL of NOT `CLASS_RELIGIOUS`, NOT
    /// `CLASS_SUPPORT`, founding the religion, and standing on the land of a city
    /// that follows it -- `FriendlyCity` 0 for Just War and 1 for Defender. It is
    /// the unit's own tile, wherever it strikes (179 of 179 logged blows), and
    /// friendly means its owner's: an ally's city is as foreign as an enemy's
    /// (`REQUIREMENT_NEAR_RELIGIOUS_CITY` compares the two owners). The two
    /// inverted tags matter: these are army beliefs, and an Apostle gets
    /// nothing from either in theological combat.
    pub(super) fn religious_combat_belief_bonus(&self, unit: &Unit) -> f64 {
        let (owner, position) = (unit.owner, unit.pos);
        let tables = super::embarkation::embark_unit_tables(&self.rules);
        if tables.is_religious_combat_exempt(unit.kind) {
            return 0.0;
        }
        let Some((religion, beliefs)) = self.religion_fought_for(unit) else {
            return 0.0;
        };
        // Most religions carry neither Defender of the Faith nor Crusade; check
        // the founder's beliefs via precomputed table so combat queries skip
        // 4-way belief lookups, city_religion, and suzerain/alliance checks.
        if beliefs.is_empty() {
            return 0.0;
        }
        let mut friendly_bonus = 0.0;
        let mut foreign_bonus = 0.0;
        for &belief in beliefs {
            if let Some((fb, ob)) = tables.belief_combat_bonus(belief) {
                friendly_bonus += fb;
                foreign_bonus += ob;
            }
        }
        if friendly_bonus == 0.0 && foreign_bonus == 0.0 {
            return 0.0;
        }
        let Some(city) = self
            .map
            .get(position)
            .and_then(|tile| tile.owner_city)
            .and_then(|city| self.cities.get(&city))
            .filter(|city| self.city_religion(city) == Some(religion))
        else {
            return 0.0;
        };
        if city.owner == owner {
            friendly_bonus
        } else {
            foreign_bonus
        }
    }

    pub(super) fn award_religious_unity_envoys(&mut self) {
        let awards: BTreeSet<(usize, usize)> = self
            .cities
            .values()
            .filter(|city| self.players[city.owner].is_city_state())
            .filter_map(|city| {
                let religion = self.city_religion(city)?;
                let founder = self.religion_founder(religion)?;
                (self.religion_belief_effect(
                    religion,
                    crate::name!("envoy_first_city_state_conversion"),
                ) > 0.0)
                    .then_some((founder, city.owner))
            })
            .collect();
        for (founder, minor) in awards {
            let key = format!("religious_unity:{minor}");
            if self.players[founder]
                .counters
                .get(&key)
                .copied()
                .unwrap_or(0)
                > 0
            {
                continue;
            }
            self.players[founder].counters.insert(key, 1);
            self.envoy_arrives(founder, minor);
        }
    }

    pub(super) fn do_choose_pantheon(&mut self, pid: usize, belief: &str) -> Result<(), String> {
        if !self.players[pid].is_major() {
            return Err("minor civilizations cannot choose pantheons".into());
        }
        if self.players[pid].pantheon.is_some() {
            return Err("pantheon already chosen".into());
        }
        let cost = self.pantheon_faith_cost();
        if self.players[pid].faith < cost {
            // ⚠ The price, not a literal. The old message said "needs 25 faith" on
            // every speed, so a refusal on Online named a number the game was not
            // charging and read as a CIVVIS bug rather than a scaling one.
            return Err(format!("needs {cost:.0} faith"));
        }
        if !self.rules.beliefs.pantheon.contains_key(belief) {
            return Err("no such pantheon belief".into());
        }
        if self
            .players
            .iter()
            .any(|p| p.pantheon.as_deref() == Some(belief))
            || self.blocked_pantheons.contains(&Name::new(belief))
        {
            return Err("belief already taken".into());
        }
        self.players[pid].pantheon = Some(belief.to_string());
        // ⚠⚠ THE PRICE THE CHECK ASKED FOR, NOT A SECOND LITERAL. #1044 made the
        // check above speed-aware and left this deduction at a bare 25.0, so on any
        // speed but Standard the engine charged MORE than it demanded: Online asks
        // for 12.5 and this took 25, dropping a player who founded at 13 faith to
        // -12. A check and a charge that disagree is worse than both being wrong.
        self.players[pid].faith -= cost;
        let capital = self
            .player_city_ids(pid)
            .into_iter()
            .find(|city| self.city_has_palace(&self.cities[city]))
            .or_else(|| self.player_city_ids(pid).into_iter().min());
        if let Some(city) = capital {
            for (effect, unit) in [
                ("free_builder", "builder"),
                ("free_settler", "settler"),
                ("free_warrior", "warrior"),
            ] {
                if self.pantheon_effect(pid, effect) > 0.0 {
                    let unit = self.player_unit_replacement(pid, Name::new(unit));
                    self.place_new_unit(&unit, pid, self.cities[&city].pos);
                }
            }
        }
        let first_in_world = !self
            .players
            .iter()
            .any(|other| other.id != pid && other.pantheon.is_some());
        self.players[pid]
            .counters
            .insert("historic_moment:pantheon_founded".to_string(), 1);
        self.add_historic_moment(
            pid,
            if first_in_world {
                "MOMENT_PANTHEON_FOUNDED_FIRST_IN_WORLD"
            } else {
                "MOMENT_PANTHEON_FOUNDED"
            },
        );
        Ok(())
    }

    /// Whether `belief` may join a religion that already holds `held`: one
    /// each of Founder, Enhancer and Worship, in any order. ReligionScreen.lua
    /// :466 offers every class but Pantheon once the Follower belief is in,
    /// both on founding day and to an Apostle; 55 of 92 rival religions in 35
    /// live Deity games (2026-12-16..22) were founded with an Enhancer second.
    pub(super) fn belief_class_open(&self, held: &[Name], belief: &str) -> bool {
        let beliefs = &self.rules.beliefs;
        [&beliefs.founder, &beliefs.enhancer, &beliefs.worship]
            .into_iter()
            .find(|class| class.contains_key(belief))
            .is_some_and(|class| !held.iter().any(|chosen| class.contains_key(chosen)))
    }

    /// The Follower and one other class are already spoken for. The bonus
    /// can come from either remaining class and uses the usual global pool.
    pub(crate) fn third_founding_beliefs(&self, pid: usize, second: Name) -> Vec<Name> {
        if !self.grants_third_founding_belief(pid) {
            return Vec::new();
        }
        let beliefs = &self.rules.beliefs;
        [&beliefs.founder, &beliefs.enhancer, &beliefs.worship]
            .into_iter()
            .filter(|class| !class.contains_key(second))
            .flat_map(|class| class.keys().copied())
            .filter(|name| {
                !self
                    .players
                    .iter()
                    .any(|p| p.religion_beliefs.contains(name))
            })
            .collect()
    }

    /// Cities where `pid`'s Prophet may found: "Activate at a Holy Site
    /// district or Stonehenge." The oldest comes first.
    pub(super) fn founding_cities(&self, pid: usize) -> Vec<u32> {
        let site = |city: &City| {
            self.city_has_district_family(city, crate::name!("holy_site"))
                || city.wonders.keys().any(|wonder| {
                    let effects = &self.rules.wonders[wonder].effects;
                    effects
                        .get("religion_founding_site")
                        .is_some_and(|v| *v > 0.0)
                })
        };
        self.cities
            .values()
            .filter(|city| city.owner == pid && site(city))
            .map(|city| city.id)
            .collect()
    }

    /// `founder` is the second belief, of any class but Follower and Pantheon.
    /// `city` becomes the Holy City; `None` is the oldest that will do.
    pub(super) fn do_found_religion(
        &mut self,
        pid: usize,
        follower: &str,
        founder: &str,
        city: Option<u32>,
        third: Option<Name>,
    ) -> Result<(), String> {
        if !self.players[pid].prophet_pending {
            return Err("no great prophet available".into());
        }
        if self.players[pid].pantheon.is_none() {
            return Err("must found a pantheon first".into());
        }
        if self.religions_founded() >= self.max_religions() {
            return Err("this map has reached its religion limit".into());
        }
        if !self.rules.beliefs.follower.contains_key(follower)
            || !self.belief_class_open(&[], founder)
        {
            return Err("no such belief".into());
        }
        let taken = |b: &str| {
            self.players
                .iter()
                .any(|p| p.religion_beliefs.iter().any(|x| x == b))
        };
        if taken(follower) || taken(founder) {
            return Err("belief already taken".into());
        }
        // Recheck the whole choice before using the Prophet. A preceding
        // simultaneous seat can have taken only the third belief.
        if third.is_some_and(|name| {
            !self.grants_third_founding_belief(pid)
                || !self.belief_class_open(&[Name::new(founder)], name.as_str())
                || taken(name.as_str())
        }) {
            return Err("third founding belief unavailable".into());
        }
        let holy_site_cities = self.founding_cities(pid);
        let holy = holy_site_cities
            .iter()
            .copied()
            .find(|site| city.is_none_or(|chosen| chosen == *site))
            .ok_or_else(|| "needs a city with a holy site or Stonehenge".to_string())?;
        let name =
            Self::RELIGION_NAMES[self.religions_founded() % Self::RELIGION_NAMES.len()].to_string();
        self.players[pid].prophet_pending = false;
        self.players[pid].religion = Some(name.clone());
        self.players[pid].holy_city = Some(holy);
        let first_in_world = !self
            .players
            .iter()
            .any(|other| other.id != pid && other.religion.is_some());
        self.players[pid]
            .counters
            .insert("historic_moment:religion_founded".to_string(), 1);
        self.add_historic_moment(
            pid,
            if first_in_world {
                "MOMENT_RELIGION_FOUNDED_FIRST_IN_WORLD"
            } else {
                "MOMENT_RELIGION_FOUNDED"
            },
        );
        let beliefs = [Name::new(follower), Name::new(founder)];
        self.players[pid].religion_beliefs = beliefs.into_iter().chain(third).collect();
        // `RELIGION_SPREAD_HOLY_CITY_PRESSURE_PER_POP` 200. The other faiths'
        // pressure there goes, and that of no faith stays.
        let before = self.religions_of(&holy_site_cities);
        for cid in holy_site_cities {
            let city = self.cities.get_mut(&cid).unwrap();
            city.pressure.clear();
            city.pressure
                .insert(name.clone(), 200.0 * f64::from(city.pop));
        }
        self.cities_turned(&before);
        for belief in beliefs.into_iter().chain(third) {
            self.share_new_belief(pid, belief);
        }
        Ok(())
    }

    /// What a unit brings home that turns a city to its `religion`, if the city never
    /// followed it before by whatever means (`0x32edf0`): 100 Gold for an Indulgence
    /// Vendor, and 20 Science for each Citizen under Fez. Neither asks whose the
    /// religion is (`0xfc0cac`).
    pub(super) fn reward_a_first_conversion(
        &mut self,
        pid: usize,
        unit: &Unit,
        cid: u32,
        religion: &str,
    ) {
        let followed_it = (self.religion_founder(religion))
            .is_some_and(|founder| self.players[founder].converted_cities.contains(&cid));
        if followed_it {
            return;
        }
        self.players[pid].gold += self.promotion_effect(unit, crate::name!("gold_per_conversion"));
        if self.grants_city_state_unique_bonus(pid, "Fez") {
            let each = (self.rules.abilities).minor_civ_fez_initiation_science_population;
            let science = each * f64::from(self.cities[&cid].pop);
            self.players[pid].research_overflow += self.game_speed.scale(science);
        }
    }

    pub(super) fn religious_combat_pressure(
        &mut self,
        winner: Option<(&str, usize)>,
        loser: &str,
        pos: Pos,
        radius: i32,
        amount: f64,
    ) {
        let pressure_loss = (1.0
            - self
                .religion_belief_effect(
                    loser,
                    crate::name!("theological_combat_loss_reduction_pct"),
                )
                .clamp(0.0, 100.0)
                / 100.0)
            .max(0.0);
        let targets: Vec<u32> = self
            .cities
            .values()
            .filter(|city| self.wdist(city.pos, pos) <= radius)
            .map(|city| city.id)
            .collect();
        for cid in targets {
            // Imported majority/warning values are not pressure amounts.
            // Removing a religious unit still changes the unit board, but
            // only a later host snapshot can report nearby conversions.
            if self.observed_city_religion_markers.contains(&cid) {
                continue;
            }
            // Citadel of God (`SINGLE_CITY_RELIGION_IGNORE_COMBAT`) keeps the
            // founder's faith from losing here and any other from gaining.
            let city = &self.cities[&cid];
            let kept = self.citadel_of_god(city)
                && self.players[city.owner].religion.as_deref() == Some(loser);
            let winner =
                winner.filter(|(religion, _)| !self.city_ignores_foreign_religion(city, religion));
            let previous_religion = self.city_religion(&self.cities[&cid]).map(str::to_string);
            let city_owner = self.cities[&cid].owner;
            {
                let city = self.cities.get_mut(&cid).unwrap();
                if !kept {
                    let losing = city.pressure.entry(loser.to_string()).or_insert(0.0);
                    *losing = (*losing - amount * pressure_loss).max(0.0);
                }
                if let Some((religion, _)) = winner {
                    *city.pressure.entry(religion.to_string()).or_insert(0.0) += amount;
                }
            }
            if let Some((religion, converter)) = winner {
                let converted = previous_religion.as_deref() != Some(religion)
                    && self.city_religion(&self.cities[&cid]) == Some(religion);
                if converted {
                    self.break_promises_on_conversion(converter, city_owner);
                }
            }
            self.cities_turned(&[(cid, previous_religion)]);
        }
    }

    /// Pressure added and fraction of rival pressure removed by one spread.
    /// Successive host banners at Évora (9 HP Apostle, +129) and Skedsmo
    /// (72 HP Translator, +576) show that damage costs one pressure per
    /// point before the foreign bonus. It does not reduce eviction.
    /// A Proselytizer's 50% adds to the Apostle's 25%: other religions kept a
    /// quarter of their pressure after all 41 such spreads in 9 live games of
    /// 2026-12-23, and the game's text says 75%.
    pub(crate) fn religious_spread_effect(&self, unit: &Unit, foreign: bool) -> (f64, f64) {
        let damage = 100 - unit.hp.clamp(0, 100);
        let base = self.rules.units[unit.kind].religious_spread;
        let mut pressure = (base - f64::from(damage)).max(0.0);
        if foreign {
            // Religious Orders adds to the promotion in the league's rules.
            let more = self.promotion_effect(unit, crate::name!("foreign_spread_pct"))
                + self.policy_effect(
                    unit.owner,
                    crate::name!("religious_unit_foreign_spread_pct"),
                );
            pressure *= 1.0 + more / 100.0;
        }
        if self.exp_free(unit.owner, super::exp_faith::SPREAD) {
            pressure *= 1.5;
        }
        let eviction: f64 = match unit.kind.as_str() {
            "apostle" => 0.25,
            "missionary" => 0.10,
            _ => 0.0,
        };
        let promoted = self.promotion_effect(unit, crate::name!("rival_pressure_removed_pct"));
        (pressure, (eviction + promoted / 100.0).min(1.0))
    }

    /// What `unit` brings to a religious fight over `ground` whoever it meets
    /// there: its own strength, its promotions and its player's.
    ///
    /// ⚠ `ground` is the DEFENDER's tile, for the attacker too, as in
    /// [`Game::ground_strength`]. An Inquisitor striking out of its own land had
    /// no +35 in 4 of 4 logged fights and had it in 12 of 12 inside, and a Grand
    /// Inquisitor's +10 reached 8 Apostles who stood outside his city's land.
    pub(super) fn theological_strength(&self, unit: &Unit, ground: Pos) -> f64 {
        let mut strength = self.rules.units[unit.kind].religious_strength
            + self.promotion_effect(unit, crate::name!("religious_strength"));
        strength += self.adjacent_friendly_unit_effect(unit, "adjacent_religious_strength");
        strength += self.gov_effects(unit.owner).religious_strength;
        strength += self.policy_effect(unit.owner, crate::name!("religious_strength"));
        strength += self.taxis_holy_city_strength(unit.owner);
        if self.exp_free(unit.owner, super::exp_faith::THEO) {
            strength += 20.0;
        }
        if let Some(city) = self.city_with_land(ground) {
            if city.owner == unit.owner {
                strength += self.policy_effect(unit.owner, crate::name!("home_religious_strength"));
                // `FRIENDLY_TERRITORY_COMBAT`: an Inquisitor's 35 at home.
                strength += self.unit_effect(unit, "home_religious_strength");
                strength +=
                    self.governor_effect(unit.owner, city.id, crate::name!("theological_strength"));
            }
        }
        strength += self.religious_combat_belief_bonus(unit);
        if self.wdisk(unit.pos, 1).into_iter().any(|position| {
            self.unit_ids_at(position).iter().any(|other| {
                self.units[other].owner == unit.owner
                    && self.units[other].kind == "guru"
                    && self.units[other].religion == unit.religion
            })
        }) {
            strength += self
                .empire_wonder_effect(unit.owner, crate::name!("guru_adjacent_religious_strength"));
        }
        if unit
            .religion
            .as_deref()
            .is_some_and(|religion| self.congress_effect_active("world_religion", "A", religion))
        {
            strength += 10.0;
        }
        strength
    }

    fn city_with_land(&self, pos: Pos) -> Option<&City> {
        let city = self.map.get(pos)?.owner_city?;
        self.cities.get(&city)
    }

    /// A defender's Holy Ground: 15 on the land of its religion's Holy City
    /// (`COMBAT_RELIGIOUS_HOLY_CITY_TILE`), or else 5 on that of a city that
    /// follows it (`COMBAT_RELIGIOUS_FOLLOWING_CITY_TILE`). In 2,366 logged
    /// fights 242 defenders had the one, 487 the other and none both, and no
    /// attacker had either, 561 of them right beside a city of their faith.
    fn holy_ground(&self, religion: &str, ground: Pos) -> f64 {
        let Some(city) = self.city_with_land(ground) else {
            return 0.0;
        };
        let holy_city = self
            .religion_founder(religion)
            .and_then(|founder| self.players[founder].holy_city);
        if holy_city == Some(city.id) {
            15.0
        } else if self.city_religion(city) == Some(religion) {
            5.0
        } else {
            0.0
        }
    }

    /// What a Lavra adds to a defender on or beside it, on top of `holy_ground`:
    /// the Faith of the district and its working buildings, where its city follows
    /// the defender's religion, and the best one where there are several. The host
    /// (`ad90cc`) asks for the district that can be a Holy City and is left with
    /// the last such row, the Lavra's, so an ordinary Holy Site adds nothing.
    fn lavra_ground(&self, religion: &str, ground: Pos) -> f64 {
        let near = std::iter::once(ground).chain(self.nbrs(ground));
        near.filter_map(|pos| {
            let lavra = self.map.get(pos)?.district?;
            let city = self.city_with_land(pos)?;
            (lavra == "lavra" && self.city_religion(city) == Some(religion))
                .then(|| self.lavra_faith(city, lavra, pos))
        })
        .fold(0.0, f64::max)
    }

    fn lavra_faith(&self, city: &City, lavra: Name, pos: Pos) -> f64 {
        let district = if self.district_is_active(city, lavra, pos) {
            self.district_yields_for_city(city, lavra, pos, None).faith
        } else {
            0.0
        };
        let holy_site = Some(crate::name!("holy_site"));
        let buildings = city
            .buildings
            .iter()
            .filter(|building| !city.pillaged_buildings.contains(*building))
            .map(|building| &self.rules.buildings[building])
            .filter(|spec| spec.district == holy_site);
        district + buildings.map(|spec| spec.yields.faith).sum::<f64>()
    }

    /// Flanking for whoever attacks `ground`, and Support for whoever defends
    /// it: 2 for each other religious unit of the same player beside it. Neither
    /// waits for Military Tradition here (137 logged fights had Flanking before
    /// it), and neither counts soldiers. The Sultan's count twice.
    fn religious_company(&self, unit: &Unit, ground: Pos) -> f64 {
        let beside = self
            .nbrs(ground)
            .into_iter()
            .flat_map(|pos| self.unit_ids_at(pos))
            .filter(|id| {
                let other = &self.units[id];
                **id != unit.id
                    && other.owner == unit.owner
                    && self.rules.units[other.kind].class == "religious"
            })
            .count();
        2.0 * beside as f64 * (1.0 + self.leader_company_pct(unit.owner) / 100.0)
    }

    /// `unit`'s strength against `foe` over `ground`, before its wounds, less
    /// what depends on which of the two attacks.
    fn theological_strength_against(&self, unit: &Unit, foe: &Unit, ground: Pos) -> f64 {
        let alliance = foe.religion.as_deref().map_or(0.0, |religion| {
            self.religious_alliance_combat_bonus(unit.owner, religion)
        });
        self.theological_strength(unit, ground)
            + alliance
            + self.handicap_combat_strength(unit.owner)
            + self.religious_strength_against(unit, foe.owner, ground)
            - self.enemy_beside_penalty(unit)
    }

    /// What the two sides of a religious fight on `ground` bring to it, wounds
    /// and all: the one arithmetic behind the fight and every preview of it.
    fn theological_attack_and_defense(
        &self,
        attacker: &Unit,
        defender: &Unit,
        ground: Pos,
    ) -> (f64, f64) {
        (
            strength_in_a_blow(
                self.theological_strength_against(attacker, defender, ground)
                    + self.religious_company(attacker, ground),
                attacker.hp,
            ),
            self.theological_defense(attacker, defender, ground),
        )
    }

    fn theological_defense(&self, attacker: &Unit, defender: &Unit, ground: Pos) -> f64 {
        let holy_ground = defender.religion.as_deref().map_or(0.0, |religion| {
            self.holy_ground(religion, ground) + self.lavra_ground(religion, ground)
        });
        strength_in_a_blow(
            self.theological_strength_against(defender, attacker, ground)
                + holy_ground
                + self.rules.parameters.fortification(defender.fortify_turns)
                + self.religious_company(defender, ground),
            defender.hp,
        )
    }

    /// The exchange a `TheologicalAttack` from `uid` on `target` would resolve,
    /// both rolls taken at their mean (the strengths `do_theological_attack`
    /// fights with, no RNG): `(blow dealt, blow received, defender hp)`.
    ///
    /// It is the host's own preview: in 2,366 logged religious fights every
    /// figure there is one of these terms, and they add up to its totals.
    /// `None` when there is no such attacker or no opposing religious unit.
    pub fn theological_exchange_preview(&self, uid: u32, target: Pos) -> Option<(f64, f64, i32)> {
        let attacker = self.units.get(&uid)?;
        let attacker_religion = attacker.religion.as_deref()?;
        let defender_id = self.units_at(target).into_iter().find(|other_id| {
            let defender = &self.units[other_id];
            defender.owner != attacker.owner
                && self.rules.units[defender.kind].class == "religious"
                && defender
                    .religion
                    .as_deref()
                    .is_some_and(|r| r != attacker_religion)
        })?;
        let defender = &self.units[&defender_id];
        let (att, def) = self.theological_attack_and_defense(attacker, defender, target);
        Some((
            self.expected_damage(att, def),
            self.expected_damage(def, att),
            defender.hp,
        ))
    }

    /// [`Self::theological_exchange_preview`] with `defender` read as if it
    /// stood on `at`: Holy Ground, home territory and the units beside it are
    /// asked of that tile. `None` when either unit is missing or faithless, or
    /// the two share a faith.
    pub(crate) fn theological_exchange_preview_with_defender_at(
        &self,
        uid: u32,
        defender: u32,
        at: Pos,
    ) -> Option<(f64, f64, i32)> {
        let att = self.theological_attack_strength(uid, defender, at)?;
        let mut probe = self.units.get(&defender)?.clone();
        probe.pos = at;
        let def = self.theological_defense(self.units.get(&uid)?, &probe, at);
        Some((
            self.expected_damage(att, def),
            self.expected_damage(def, att),
            probe.hp,
        ))
    }

    /// The attacker's half of
    /// [`Self::theological_exchange_preview_with_defender_at`]: `uid`'s
    /// strength against `defender` standing on `at`. `None` exactly when the
    /// preview is.
    pub(crate) fn theological_attack_strength(
        &self,
        uid: u32,
        defender: u32,
        at: Pos,
    ) -> Option<f64> {
        let (attacker, defender) = (self.units.get(&uid)?, self.units.get(&defender)?);
        if attacker.religion.as_deref()? == defender.religion.as_deref()? {
            return None;
        }
        Some(strength_in_a_blow(
            self.theological_strength_against(attacker, defender, at)
                + self.religious_company(attacker, at),
            attacker.hp,
        ))
    }

    /// Whether this Apostle or Inquisitor can start a fight against a unit on
    /// `target`.
    ///
    /// Civ VI has no religious strike of its own. A fight is a melee attack,
    /// so the attacker has to be able to path onto the plot this turn. Across
    /// live logs (2026-11-10), 77 attacks aimed at a rival City Center got a
    /// path once, none of 41 adjacent attacks by a unit short of the movement
    /// to enter the plot landed, and 5 of 71 by an embarked unit at a target
    /// on the water did. Each failure spent the unit's turn. An embarked unit
    /// can still fight onto land, and one on land onto the water if it may
    /// embark: 244 of 289 such attacks with a path landed in 1,500 live games,
    /// all by a civilization with Shipbuilding (2026-12-28).
    pub(crate) fn theological_target_open(&self, uid: u32, target: Pos) -> bool {
        if self.rival_apostle_passes(uid, target) {
            return false;
        }
        let unit = &self.units[&uid];
        let water_fight = self.is_embarked(unit)
            && self
                .map
                .get(target)
                .is_some_and(|tile| self.rules.is_water(tile));
        let foreign_defensible_district = self
            .defending_district_at(target)
            .is_some_and(|cid| self.cities[&cid].owner != unit.owner)
            || self.map.get(target).is_some_and(|tile| {
                !tile.pillaged
                    && tile
                        .district
                        .is_some_and(|kind| self.district_has_defenses(kind))
                    && (self
                        .tile_owner(target)
                        .is_some_and(|owner| owner != unit.owner)
                        || (self.closed_borders_bind(unit.owner)
                            && self.closed_borders.contains(&target)))
            });
        !water_fight
            && self.unit_can_traverse(uid, target)
            && self
                .city_at(target)
                .is_none_or(|city| self.cities[&city].owner == unit.owner)
            && !foreign_defensible_district
            && self.melee_target_territory_open(unit, target)
            && self.can_pay_melee_entry(uid, target)
    }

    /// Whether this kind of unit may open a theological fight. Missionaries and
    /// Gurus can only be struck ("Only Apostles and Inquisitors may initiate
    /// theological combat", Civilopedia).
    pub(super) fn starts_theological_combat(kind: Name) -> bool {
        matches!(kind.as_str(), "apostle" | "inquisitor")
    }

    pub(super) fn do_theological_attack(
        &mut self,
        pid: usize,
        uid: u32,
        target: Pos,
    ) -> Result<(), String> {
        let attacker = self.own_unit(pid, uid)?;
        if !Self::starts_theological_combat(attacker.kind) || attacker.moves_left <= 0.0 {
            return Err("unit cannot initiate theological combat".into());
        }
        if self.wdist(attacker.pos, target) != 1 {
            return Err("target not adjacent".into());
        }
        if !self.theological_target_open(uid, target) {
            return Err("attacker cannot enter that plot".into());
        }
        let attacker_religion = attacker
            .religion
            .clone()
            .ok_or_else(|| "attacker has no religion".to_string())?;
        let defender_id = self
            .units_at(target)
            .into_iter()
            .find(|other_id| {
                let defender = &self.units[other_id];
                let spec = &self.rules.units[defender.kind];
                defender.owner != pid
                    && spec.class == "religious"
                    && defender
                        .religion
                        .as_deref()
                        .is_some_and(|r| r != attacker_religion)
            })
            .ok_or_else(|| "no opposing religious unit".to_string())?;
        let defender = self.units[&defender_id].clone();
        let defender_religion = defender.religion.clone().unwrap();
        let (att, def) = self.theological_attack_and_defense(&attacker, &defender, target);
        let dealt = damage(att, def, &self.rules.parameters, &mut self.rng);
        let received = damage(def, att, &self.rules.parameters, &mut self.rng);
        self.apply_unit_damage(uid, defender_id, dealt);
        self.apply_unit_damage(defender_id, uid, received);
        {
            let unit = self.units.get_mut(&uid).unwrap();
            unit.moves_left = 0.0;
            unit.attacks_left = 0;
            unit.fortify_turns = 0;
            unit.acted = true;
        }
        let attacker_dead = self.units[&uid].hp <= 0;
        let defender_dead = self.units[&defender_id].hp <= 0;
        if defender_dead {
            if self.promotion_effect(&defender, crate::name!("relic_on_death")) > 0.0 {
                let (owner, era) = (defender.owner, self.world_era);
                self.grant_great_work(owner, "relic", era, "martyr");
            }
            self.remove_unit(defender_id);
            self.religious_combat_pressure(
                Some((&attacker_religion, attacker.owner)),
                &defender_religion,
                target,
                RELIGIOUS_COMBAT_RADIUS,
                250.0,
            );
        }
        if attacker_dead {
            if self.promotion_effect(&attacker, crate::name!("relic_on_death")) > 0.0 {
                let (owner, era) = (attacker.owner, self.world_era);
                self.grant_great_work(owner, "relic", era, "martyr");
            }
            self.remove_unit(uid);
            self.religious_combat_pressure(
                Some((&defender_religion, defender.owner)),
                &attacker_religion,
                attacker.pos,
                RELIGIOUS_COMBAT_RADIUS,
                250.0,
            );
        } else if defender_dead {
            self.enter_after_theological_kill(uid, target);
        }
        self.check_religious_victory();
        Ok(())
    }

    /// The winner moves onto the loser's tile unless a soldier still stands
    /// there (docs/FIDELITY.md, "a theological kill"). An escort stays behind.
    fn enter_after_theological_kill(&mut self, uid: u32, target: Pos) {
        if self.a_soldier_holds(target) || !self.can_stop(uid, target) {
            return;
        }
        self.unlink(uid);
        self.enter_tile(uid, target);
    }

    /// The wounded a Guru can heal from where it stands: every religious unit of its
    /// own religion within a tile, whoever owns it (`0xbd6850`), itself among them.
    pub(super) fn patients_of(&self, guru: &Unit) -> Vec<u32> {
        self.wdisk(guru.pos, 1)
            .into_iter()
            .flat_map(|tile| self.unit_ids_at(tile).iter().copied())
            .filter(|id| {
                self.units.get(id).is_some_and(|other| {
                    other.hp < 100
                        && other.religion == guru.religion
                        && self.rules.units[other.kind].class == "religious"
                })
            })
            .collect()
    }

    pub(super) fn do_heal_religious(&mut self, pid: usize, uid: u32) -> Result<(), String> {
        let guru = self.own_unit(pid, uid)?;
        if guru.kind != "guru" || guru.charges <= 0 || guru.moves_left <= 0.0 {
            return Err("not a Guru with a healing charge".into());
        }
        let targets = self.patients_of(&guru);
        if targets.is_empty() {
            return Err("no damaged adjacent religious units".into());
        }
        for target in targets {
            self.units.get_mut(&target).unwrap().hp = (self.units[&target].hp + 40).min(100);
        }
        let guru = self.units.get_mut(&uid).unwrap();
        guru.charges -= 1;
        guru.moves_left = 0.0;
        guru.acted = true;
        if guru.charges <= 0 {
            self.remove_unit(uid);
        }
        Ok(())
    }

    /// The spreads an Apostle must still hold to launch the Inquisition: a
    /// whole Apostle, or one charge under the Dark Age card of that name.
    pub(crate) fn inquisition_launch_charges(&self, pid: usize) -> i32 {
        if self.inquisition_costs_one_charge(pid) {
            1
        } else {
            APOSTLE_UNSPENT_CHARGES
        }
    }

    /// Whether `unit` is of the religion its owner founded. A preacher given to a
    /// city of no religion has none, and an owner who founded none has none
    /// either: that is not the same religion.
    pub(super) fn serves_the_faith_its_owner_founded(&self, unit: &Unit) -> bool {
        unit.religion.is_some() && unit.religion == self.players[unit.owner].religion
    }

    /// Whether `apostle` can launch its owner's Inquisition, wherever it stands: it preaches
    /// their religion, has the spreads left, and they have not launched one before.
    pub(super) fn may_launch_an_inquisition(&self, apostle: &Unit) -> bool {
        let owner = &self.players[apostle.owner];
        apostle.kind == "apostle"
            && apostle.moves_left > 0.0
            && self.serves_the_faith_its_owner_founded(apostle)
            && apostle.charges >= self.inquisition_launch_charges(apostle.owner)
            && owner.counters.get("inquisition").copied().unwrap_or(0) == 0
    }

    /// Whether `unit` stands on a tile its owner holds, which is all the game asks
    /// of the ground under an Apostle that launches the Inquisition or evangelizes
    /// a belief (`0xbcdac0`, `0xbca8a8`).
    pub(super) fn stands_on_own_land(&self, unit: &Unit) -> bool {
        (self.city_with_land(unit.pos)).is_some_and(|city| city.owner == unit.owner)
    }

    /// The city an Inquisitor of `pid` on `ground` would clear of heresy: one of
    /// theirs, under it or on one of the six tiles around (`0xbdaa20`).
    pub(super) fn heresy_city(&self, pid: usize, ground: Pos) -> Option<u32> {
        self.city_at(ground)
            .into_iter()
            .chain(
                self.nbrs(ground)
                    .into_iter()
                    .filter_map(|tile| self.city_at(tile)),
            )
            .find(|city| self.cities[city].owner == pid)
    }

    /// Remove Heresy takes the other religions' pressure away and then adds
    /// `inquisitor`'s own, as a Missionary's spread does: both are one function
    /// (`0xbda3a4`), twice the Religious Strength less a point for each it has lost.
    pub(super) fn remove_heresy_from(&mut self, cid: u32, inquisitor: &Unit, religion: &str) {
        let left = self.heresy_left(inquisitor.owner);
        let lost = f64::from(100 - inquisitor.hp.clamp(0, 100));
        let strength = self.rules.units[inquisitor.kind].religious_strength;
        let added = (strength * SPREAD_PER_STRENGTH - lost).max(0.0);
        // Pressure read off a host's banner is a marker, not a sum (`do_spread`).
        let counted = !self.observed_city_religion_markers.contains(&cid);
        let before = self.religions_of(&[cid]);
        let spared: Vec<String> = (0..self.players.len())
            .filter(|pid| self.exp_free(*pid, super::exp_faith::HERESY))
            .filter_map(|pid| self.players[pid].religion.clone())
            .collect();
        self.exp_count_cleansing(cid, inquisitor.owner, religion);
        for pid in (0..self.players.len()).filter(|pid| self.exp_shown(*pid)) {
            let ours = self.players[pid].religion.as_deref();
            let taken = ours.and_then(|faith| self.cities[&cid].pressure.get(faith));
            if ours != Some(religion) && taken.is_some_and(|amount| *amount > 100.0) {
                eprintln!(
                    "HERESY\t{}\t{}\t{}\t{:.0}\t{}",
                    self.seed, self.turn, inquisitor.owner, taken.unwrap(),
                    self.city_religion(&self.cities[&cid]) == ours,
                );
            }
        }
        let rows = &mut self.cities.get_mut(&cid).unwrap().pressure;
        for (name, pressure) in rows.iter_mut() {
            if name != religion && !spared.iter().any(|faith| *faith == *name) {
                *pressure *= left;
            }
        }
        if counted {
            *rows.entry(religion.to_string()).or_insert(0.0) += added;
            self.cities_turned(&before);
        }
    }

    pub(super) fn inquisition_costs_one_charge(&self, pid: usize) -> bool {
        self.policy_effect(pid, crate::name!("inquisition_costs_one_charge")) > 0.0
    }

    pub(super) fn do_evangelize_belief(
        &mut self,
        pid: usize,
        uid: u32,
        belief: &str,
    ) -> Result<(), String> {
        let apostle = self.own_unit(pid, uid)?;
        if apostle.kind != "apostle"
            || apostle.moves_left <= 0.0
            || !self.serves_the_faith_its_owner_founded(&apostle)
            || apostle.charges < APOSTLE_UNSPENT_CHARGES
            || self.religion_belief_count(pid) >= 4
        {
            return Err("Apostle cannot evangelize another belief".into());
        }
        if !self.stands_on_own_land(&apostle) {
            return Err("Apostle must stand in its owner's territory".into());
        }
        if !self.belief_class_open(&self.players[pid].religion_beliefs, belief) {
            return Err("no open belief class for that belief".into());
        }
        if self
            .players
            .iter()
            .any(|player| player.religion_beliefs.iter().any(|taken| taken == belief))
        {
            return Err("belief already taken".into());
        }
        self.players[pid].religion_beliefs.push(Name::new(belief));
        self.share_new_belief(pid, Name::new(belief));
        if self.religion_belief_count(pid) == 4 {
            self.first_historic_moment(
                pid,
                "religion_fully_developed",
                Some("MOMENT_BELIEF_ADDED_MAX_BELIEFS_REACHED"),
                Some("MOMENT_BELIEF_ADDED_MAX_BELIEFS_REACHED_FIRST_IN_WORLD"),
            );
        }
        self.remove_unit(uid);
        Ok(())
    }
}

#[cfg(test)]
mod fight_tests;
#[cfg(test)]
mod theological_district_tests {
    use super::*;

    fn religious_combat_game() -> (Game, Pos, Pos, u32) {
        let mut game = Game::new_full(2, 24, 18, 7, 250, 0, false);
        for uid in game.units.keys().copied().collect::<Vec<_>>() {
            game.remove_unit(uid);
        }
        game.map.clear_rivers();
        for tile in game.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.owner_city = None;
            tile.district = None;
            tile.road = 0;
            tile.cliff_edges = [false; 6];
        }
        game.current = 0;
        let rival_city = crate::hex::offset_to_axial(10, 8);
        let fort_tile = crate::hex::offset_to_axial(9, 8);
        let attacker_tile = crate::hex::offset_to_axial(8, 8);
        let cid = game.place_city(1, rival_city, Some("Hue".into()));
        game.map.tiles.get_mut(&fort_tile).unwrap().owner_city = Some(cid);
        (game, attacker_tile, fort_tile, cid)
    }

    #[test]
    fn theological_attack_blocks_foreign_encampment_thanh_oppidum_and_allows_own_or_pillaged() {
        for kind in ["encampment", "thanh", "ikanda", "oppidum"] {
            let (mut game, attacker_tile, fort_tile, cid) = religious_combat_game();
            let district = Name::new(kind);
            game.map.tiles.get_mut(&fort_tile).unwrap().district = Some(district);
            game.cities
                .get_mut(&cid)
                .unwrap()
                .districts
                .insert(district, fort_tile);
            game.set_defending_district_state(
                cid,
                crate::game::DefendingDistrict::healthy(district, fort_tile, 0),
            );
            let apostle = game.spawn_test_unit("apostle", 0, attacker_tile);
            game.units.get_mut(&apostle).unwrap().religion = Some("Buddhism".into());
            let target = game.spawn_test_unit("missionary", 1, fort_tile);
            game.units.get_mut(&target).unwrap().religion = Some("Catholicism".into());

            assert!(
                !game.theological_target_open(apostle, fort_tile),
                "foreign intact {kind} must block theological attack"
            );
            assert!(
                game.apply(
                    0,
                    &Action::TheologicalAttack {
                        unit: apostle,
                        target: fort_tile,
                    },
                )
                .is_err(),
                "do_theological_attack must reject foreign intact {kind}"
            );

            // Pillaged foreign defensible district no longer blocks.
            game.map.tiles.get_mut(&fort_tile).unwrap().pillaged = true;
            let mut pillaged = game.defending_district_state(cid, fort_tile).unwrap();
            pillaged.pillaged = true;
            game.set_defending_district_state(cid, pillaged);
            assert!(
                game.theological_target_open(apostle, fort_tile),
                "pillaged foreign {kind} should allow theological attack"
            );

            // Own intact defensible district is open to our own Apostle.
            let own_city_pos = crate::hex::offset_to_axial(6, 8);
            let own_fort = crate::hex::offset_to_axial(8, 7);
            let own_cid = game.place_city(0, own_city_pos, Some("Home".into()));
            game.map.tiles.get_mut(&own_fort).unwrap().owner_city = Some(own_cid);
            game.map.tiles.get_mut(&own_fort).unwrap().district = Some(district);
            game.cities
                .get_mut(&own_cid)
                .unwrap()
                .districts
                .insert(district, own_fort);
            game.set_defending_district_state(
                own_cid,
                crate::game::DefendingDistrict::healthy(district, own_fort, 0),
            );
            assert!(
                game.theological_target_open(apostle, own_fort),
                "own intact {kind} must remain open to own Apostle"
            );
        }
    }
}
