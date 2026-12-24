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

#[derive(Clone, Copy)]
struct BeliefSlot {
    cat: u8,
    idx: u16,
    eff_start: u16,
    eff_len: u8,
    effect_mask: u64,
}

pub(crate) struct BeliefEffectTable {
    by_id: Vec<BeliefSlot>,
    effects_flat: Vec<(Name, f64)>,
    /// Pre-extracted 12 founder-belief yield coefficients per belief `Name::id()`:
    /// `[gold_per_city, gold_per_followers, gold_per_commercial_hub,
    ///   culture_per_followers, culture_per_foreign_followers, culture_per_theater_square,
    ///   science_per_followers, science_per_campus,
    ///   faith_per_city, faith_per_foreign_city, faith_per_holy_site, yield_per_wonder_city]`.
    founder_rows: Vec<Option<[f64; 12]>>,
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
        let mut founder_rows: Vec<Option<[f64; 12]>> = Vec::new();
        let mut founder_has_sci_cul: Vec<bool> = Vec::new();
        let empty = BeliefSlot {
            cat: Self::NONE_CAT,
            idx: 0,
            eff_start: 0,
            eff_len: 0,
            effect_mask: 0,
        };
        let mut insert_map = |cat: u8, map: &crate::specmap::SpecMap<crate::rules::BeliefSpec>| {
            for (idx, (&name, spec)) in map.iter().enumerate() {
                let id = name.id() as usize;
                if id >= by_id.len() {
                    by_id.resize(id + 1, empty);
                    founder_rows.resize(id + 1, None);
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
                        ];
                        if row.iter().any(|&v| v != 0.0) {
                            founder_rows[id] = Some(row);
                            founder_has_sci_cul[id] = row[3] != 0.0
                                || row[4] != 0.0
                                || row[5] != 0.0
                                || row[6] != 0.0
                                || row[7] != 0.0
                                || row[11] != 0.0;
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
                effect_mask: 0,
            })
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

    /// God of Healing: `GOD_OF_HEALING_UNIT_HEALING_MODIFIER`,
    /// `MODIFIER_PLAYER_UNITS_ADJUST_HEAL_PER_TURN` with `Amount 30` and
    /// `Type ALL`, over `PLOT_ADJACENT_INCLUDE_HOLY_SITE`
    /// (`REQUIREMENT_PLOT_ADJACENT_DISTRICT_TYPE_MATCHES`, `DISTRICT_HOLY_SITE`,
    /// `MinRange 0`) — so the Holy Site's own plot counts as well as the ring
    /// around it, and every class heals, religious units included.
    ///
    /// ⚠ The requirement set names no owner; the shipped text does — "in YOUR
    /// Holy Site district, or any adjacent tiles" — so a rival's Holy Site does
    /// not heal this army. No id in this belief appears in
    /// `Expansion2_RemoveData.xml`.
    pub(super) fn pantheon_holy_site_heal(&self, unit: &Unit) -> i32 {
        static NAMES: std::sync::OnceLock<(Name, Name)> = std::sync::OnceLock::new();
        let &(holy_site_heal, holy_site) =
            NAMES.get_or_init(|| (crate::name!("holy_site_heal"), crate::name!("holy_site")));
        let amount = self.pantheon_effect(unit.owner, holy_site_heal);
        if amount == 0.0 {
            return 0;
        }
        let beside_a_holy_site =
            std::iter::once(unit.pos)
                .chain(self.nbrs(unit.pos))
                .any(|position| {
                    self.map.get(position).is_some_and(|tile| {
                        tile.district
                            .is_some_and(|district| self.district_is_family(district, holy_site))
                            && tile
                                .owner_city
                                .and_then(|city_id| self.cities.get(&city_id))
                                .is_some_and(|city| city.owner == unit.owner)
                    })
                });
        if beside_a_holy_site {
            amount.round() as i32
        } else {
            0
        }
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
        self.players[pid]
            .religion_beliefs
            .iter()
            .filter(|belief| !self.rules.beliefs.pantheon.contains_key(belief))
            .count()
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
        // in one pass into a stack buffer so we never walk `city.pressure`
        // twice or recompute `pop * pressure / total` and `.floor()`.
        let mut stack = [(0.0f64, 0.0f64); 16];
        let mut overflow: Vec<(f64, f64)> = Vec::new();
        let mut count = 0usize;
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
                target = Some((count, pressure, whole, part));
            }
            if count < stack.len() {
                stack[count] = (pressure, part);
            } else {
                if overflow.is_empty() {
                    overflow.extend_from_slice(&stack);
                }
                overflow.push((pressure, part));
            }
            count += 1;
        }
        if atheist > 0.0 {
            let quota = pop_f * atheist / total;
            let whole = quota.floor();
            let part = quota - whole;
            seated += whole;
            if row.is_none() {
                target = Some((count, atheist, whole, part));
            }
            if count < stack.len() {
                stack[count] = (atheist, part);
            } else {
                if overflow.is_empty() {
                    overflow.extend_from_slice(&stack);
                }
                overflow.push((atheist, part));
            }
            count += 1;
        }
        let Some((index, pressure, whole, part)) = target else {
            return 0;
        };
        let left = pop_f - seated;
        let entries: &[(f64, f64)] = if overflow.is_empty() {
            &stack[..count]
        } else {
            &overflow
        };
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
        let mut stack = [(0.0f64, 0.0f64); 16];
        let mut overflow: Vec<(f64, f64)> = Vec::new();
        let mut count = 0usize;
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
                best_target = Some((count, pressure, whole, part));
            }
            if count < stack.len() {
                stack[count] = (pressure, part);
            } else {
                if overflow.is_empty() {
                    overflow.extend_from_slice(&stack);
                }
                overflow.push((pressure, part));
            }
            count += 1;
        }
        if atheist > 0.0 {
            let quota = pop_f * atheist / total;
            let whole = quota.floor();
            let part = quota - whole;
            seated += whole;
            if need_atheist {
                atheist_target = Some((count, atheist, whole, part));
            }
            if count < stack.len() {
                stack[count] = (atheist, part);
            } else {
                if overflow.is_empty() {
                    overflow.extend_from_slice(&stack);
                }
                overflow.push((atheist, part));
            }
            count += 1;
        }
        let left = pop_f - seated;
        let entries: &[(f64, f64)] = if overflow.is_empty() {
            &stack[..count]
        } else {
            &overflow
        };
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
    pub(super) fn own_religion_effect(&self, pid: usize, effect: Name) -> f64 {
        self.players[pid]
            .religion
            .as_deref()
            .map_or(0.0, |religion| {
                self.religion_belief_effect(religion, effect)
            })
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

    /// Fast check whether `pid`'s founded religion has any founder belief
    /// yielding Science or Culture (e.g., World Church, Stewardship,
    /// Cross-Cultural Dialogue, Lay Ministry, Sacred Places).
    #[inline]
    pub(super) fn founder_belief_has_science_or_culture(&self, pid: usize) -> bool {
        if self.is_paid_for_faith_abroad(pid) {
            return true;
        }
        let Some(religion) = self.players[pid].religion.as_deref() else {
            return false;
        };
        let Some(founder) = self.religion_founder(religion) else {
            return false;
        };
        let beliefs = &self.players[founder].religion_beliefs;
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

    fn beliefs_pay_founder(&self, pid: usize) -> Yields {
        let Some(religion) = self.players[pid].religion.as_deref() else {
            return Yields::default();
        };
        let Some(founder) = self.religion_founder(religion) else {
            return Yields::default();
        };
        let beliefs = &self.players[founder].religion_beliefs;
        if beliefs.is_empty() {
            return Yields::default();
        }
        let table = self
            .rules
            .belief_effect_table
            .get_or_init(|| BeliefEffectTable::build(&self.rules));
        let mut coeffs = [0.0f64; 12];
        let mut any_coeff = false;
        for &belief in beliefs {
            if let Some(Some(row)) = table.founder_rows.get(belief.id() as usize) {
                any_coeff = true;
                for (acc, &v) in coeffs.iter_mut().zip(row.iter()) {
                    *acc += v;
                }
            }
        }
        if !any_coeff {
            return Yields::default();
        }
        let [gold_per_city, gold_per_followers, gold_per_commercial_hub, culture_per_followers, culture_per_foreign_followers, culture_per_theater_square, science_per_followers, science_per_campus, faith_per_city, faith_per_foreign_city, faith_per_holy_site, yield_per_wonder_city] =
            coeffs;

        let need_following = gold_per_city != 0.0 || faith_per_city != 0.0;
        let need_foreign_following = faith_per_foreign_city != 0.0;
        let need_all_followers = gold_per_followers != 0.0
            || culture_per_followers != 0.0
            || science_per_followers != 0.0;
        let need_foreign_followers = culture_per_foreign_followers != 0.0;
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
            // match it; #2050 put them back. See `docs/FIDELITY.md`.
            gold: gold_per_city * following
                + (gold_per_followers * followers).floor()
                + gold_per_commercial_hub * commercial_hubs
                + sacred_places,
            culture: (culture_per_followers * followers).floor()
                + (culture_per_foreign_followers * foreign_followers).floor()
                + culture_per_theater_square * theater_squares
                + sacred_places,
            science: (science_per_followers * followers).floor()
                + science_per_campus * campuses
                + sacred_places,
            faith: faith_per_city * following
                + faith_per_foreign_city * foreign_following
                + faith_per_holy_site * holy_sites
                + sacred_places,
            ..Yields::default()
        }
    }

    /// Just War and Defender of the Faith, which ship the same requirement set
    /// bar one argument: both are TEST_ALL of NOT `CLASS_RELIGIOUS`, NOT
    /// `CLASS_SUPPORT`, founding the religion, and standing near a city that
    /// follows it -- `FriendlyCity` 0 for Just War and 1 for Defender. The two
    /// inverted tags matter: these are army beliefs, and an Apostle gets
    /// nothing from either in theological combat.
    pub(super) fn religious_combat_belief_bonus(&self, unit: &Unit) -> f64 {
        let (owner, position) = (unit.owner, unit.pos);
        let tables = super::embarkation::embark_unit_tables(&self.rules);
        if tables.is_religious_combat_exempt(unit.kind) {
            return 0.0;
        }
        let Some(religion) = self.players[owner].religion.as_deref() else {
            return 0.0;
        };
        let Some(founder) = self.religion_founder(religion) else {
            return 0.0;
        };
        // Most religions carry neither Defender of the Faith nor Crusade; check
        // the founder's beliefs via precomputed table so combat queries skip
        // 4-way belief lookups, city_religion, and suzerain/alliance checks.
        let beliefs = &self.players[founder].religion_beliefs;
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
        let friendly = city.owner == owner
            || self.suzerain_of(city.owner) == Some(owner)
            || self.are_allied(owner, city.owner)
            || self.players[owner]
                .friends_until
                .get(&city.owner)
                .is_some_and(|until| *until > self.turn);
        if friendly {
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
            match self.players[founder]
                .envoys
                .iter_mut()
                .find(|(city_state, _)| *city_state == minor)
            {
                Some((_, envoys)) => *envoys += 1,
                None => self.players[founder].envoys.push((minor, 1)),
            }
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
            .find(|city| self.city_capital_flag(&self.cities[city]))
            .or_else(|| self.player_city_ids(pid).into_iter().min());
        if let Some(city) = capital {
            for (effect, unit) in [("free_builder", "builder"), ("free_settler", "settler")] {
                if self.pantheon_effect(pid, effect) > 0.0 {
                    self.place_new_unit(unit, pid, self.cities[&city].pos);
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

    /// `founder` is the second belief, of any class but Follower and Pantheon.
    pub(super) fn do_found_religion(
        &mut self,
        pid: usize,
        follower: &str,
        founder: &str,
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
        let can_found_here = |city: &City| {
            self.city_has_district_family(city, crate::name!("holy_site"))
                || city.wonders.keys().any(|wonder| {
                    self.rules.wonders[wonder]
                        .effects
                        .get("religion_founding_site")
                        .copied()
                        .unwrap_or(0.0)
                        > 0.0
                })
        };
        let holy_site_cities: Vec<u32> = self
            .cities
            .values()
            .filter(|city| city.owner == pid && can_found_here(city))
            .map(|city| city.id)
            .collect();
        let holy = holy_site_cities
            .first()
            .copied()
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
        self.players[pid].religion_beliefs = vec![Name::new(follower), Name::new(founder)];
        for cid in holy_site_cities {
            self.cities
                .get_mut(&cid)
                .unwrap()
                .pressure
                .insert(name.clone(), 1000.0);
        }
        Ok(())
    }

    pub(super) fn city_ignores_foreign_religion(&self, city: &City, religion: &str) -> bool {
        self.governor_effect(
            city.owner,
            city.id,
            crate::name!("ignore_foreign_religious_pressure"),
        ) > 0.0
            && self.players[city.owner].religion.as_deref() != Some(religion)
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
            if self.city_ignores_foreign_religion(&self.cities[&cid], loser)
                || winner.is_some_and(|(religion, _)| {
                    self.city_ignores_foreign_religion(&self.cities[&cid], religion)
                })
            {
                continue;
            }
            let previous_religion = self.city_religion(&self.cities[&cid]).map(str::to_string);
            let city_owner = self.cities[&cid].owner;
            {
                let city = self.cities.get_mut(&cid).unwrap();
                let losing = city.pressure.entry(loser.to_string()).or_insert(0.0);
                *losing = (*losing - amount * pressure_loss).max(0.0);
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
        if let Some(gift) = crate::game::seat_gift()
            .filter(|gift| gift.spread > 0.0 && self.is_handicap_exempt(unit.owner))
        {
            pressure *= gift.spread;
        }
        if foreign {
            pressure *=
                1.0 + self.promotion_effect(unit, crate::name!("foreign_spread_pct")) / 100.0;
        }
        let eviction: f64 = match unit.kind.as_str() {
            "apostle" => 0.25,
            "missionary" => 0.10,
            _ => 0.0,
        };
        let promoted = self.promotion_effect(unit, crate::name!("rival_pressure_removed_pct"));
        (pressure, (eviction + promoted / 100.0).min(1.0))
    }

    pub(super) fn theological_strength(&self, unit: &Unit) -> f64 {
        let mut strength = self.rules.units[unit.kind].religious_strength
            + self.promotion_effect(unit, crate::name!("religious_strength"));
        strength += self.adjacent_friendly_unit_effect(unit, "adjacent_religious_strength");
        strength += crate::game::seat_gift()
            .filter(|_| self.is_handicap_exempt(unit.owner))
            .map_or(0.0, |gift| gift.theology);
        strength += self.gov_effects(unit.owner).religious_strength;
        strength += self.policy_effect(unit.owner, crate::name!("religious_strength"));
        strength += self.taxis_holy_city_strength(unit.owner);
        if self
            .map
            .get(unit.pos)
            .and_then(|tile| tile.owner_city)
            .and_then(|city_id| self.cities.get(&city_id))
            .is_some_and(|city| city.owner == unit.owner)
        {
            strength += self.policy_effect(unit.owner, crate::name!("home_religious_strength"));
            // `FRIENDLY_TERRITORY_COMBAT`: an Inquisitor's 35 at home.
            strength += self.unit_effect(unit, "home_religious_strength");
        }
        strength += self.religious_combat_belief_bonus(unit);
        if let Some(city) = self
            .map
            .get(unit.pos)
            .and_then(|tile| tile.owner_city)
            .and_then(|city_id| self.cities.get(&city_id))
            .filter(|city| city.owner == unit.owner)
        {
            strength +=
                self.governor_effect(unit.owner, city.id, crate::name!("theological_strength"));
        }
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
        let Some(religion) = unit.religion.as_deref() else {
            return strength;
        };
        if self.congress_effect_active("world_religion", "A", religion) {
            strength += 10.0;
        }
        strength += self.theological_holy_ground(unit, religion);
        // The unit's own id never stands beside its own tile; the filter
        // matters only to a probe read off its tile (see
        // `theological_exchange_preview_with_defender_at`).
        strength
            + 2.0
                * self
                    .nbrs(unit.pos)
                    .into_iter()
                    .flat_map(|pos| self.unit_ids_at(pos))
                    .filter(|id| {
                        **id != unit.id && self.units[id].religion.as_deref() == Some(religion)
                    })
                    .count() as f64
    }

    /// The tile-bound part of [`Self::theological_strength`]: land of a city
    /// of this faith, beside one of its Holy Sites, and its Holy City's land.
    fn theological_holy_ground(&self, unit: &Unit, religion: &str) -> f64 {
        let mut ground = 0.0;
        if self
            .map
            .get(unit.pos)
            .and_then(|tile| tile.owner_city)
            .and_then(|cid| self.cities.get(&cid))
            .is_some_and(|city| self.city_religion(city) == Some(religion))
        {
            ground += 5.0;
        }
        if self.wdisk(unit.pos, 1).into_iter().any(|position| {
            let Some(tile) = self.map.get(position) else {
                return false;
            };
            tile.district.is_some_and(|district| {
                self.district_is_family(district, crate::name!("holy_site"))
            }) && tile
                .owner_city
                .and_then(|cid| self.cities.get(&cid))
                .is_some_and(|city| self.city_religion(city) == Some(religion))
        }) {
            ground += 5.0;
        }
        if self
            .religion_founder(religion)
            .and_then(|founder| self.players[founder].holy_city)
            .and_then(|cid| self.cities.get(&cid))
            .is_some_and(|city| city.owned_tiles.contains(&unit.pos))
        {
            ground += 15.0;
        }
        ground
    }

    /// The exchange a `TheologicalAttack` from `uid` on `target` would resolve,
    /// both rolls taken at their mean (the strengths `do_theological_attack`
    /// fights with, no RNG): `(blow dealt, blow received, defender hp)`.
    /// `None` when there is no such attacker or no opposing religious unit.
    pub(crate) fn theological_exchange_preview(
        &self,
        uid: u32,
        target: Pos,
    ) -> Option<(f64, f64, i32)> {
        self.theological_exchange_reading(uid, target, false)
    }

    /// [`Self::theological_exchange_preview`] with the strength a live host
    /// adds to a theological fight beyond [`Self::theological_strength`]: each
    /// side's difficulty bonus and its visibility edge over the other. The
    /// host's own preview of 75 religious strikes on 2026-11-09 named "+4
    /// Combat Strength bonus due to difficulty" on 68 defenders and "+3" or
    /// "+6 Intel on opponent's movements" on 55.
    ///
    /// It also takes the attacker's Holy Ground back out: in 346 previews
    /// from 2026-11-05 to 11-09 the term appears on 79 defenders and on no
    /// attacker, including attackers standing on their own faith's land.
    pub fn theological_exchange_with_host_edge(
        &self,
        uid: u32,
        target: Pos,
    ) -> Option<(f64, f64, i32)> {
        self.theological_exchange_reading(uid, target, true)
    }

    fn theological_exchange_reading(
        &self,
        uid: u32,
        target: Pos,
        host_edge: bool,
    ) -> Option<(f64, f64, i32)> {
        let attacker = self.units.get(&uid)?;
        let attacker_religion = attacker.religion.clone()?;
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
        let defender_religion = defender.religion.clone()?;
        let edge = |owner: usize, opponent: usize| {
            if host_edge {
                self.handicap_combat_strength(owner) + self.visibility_combat_bonus(owner, opponent)
            } else {
                0.0
            }
        };
        let attacker_ground = if host_edge {
            self.theological_holy_ground(attacker, &attacker_religion)
        } else {
            0.0
        };
        let att = effective_strength(
            self.theological_strength(attacker) - attacker_ground
                + self.religious_alliance_combat_bonus(attacker.owner, &defender_religion)
                + edge(attacker.owner, defender.owner),
            attacker.hp,
        );
        let def = effective_strength(
            self.theological_strength(defender)
                + self.religious_alliance_combat_bonus(defender.owner, &attacker_religion)
                + edge(defender.owner, attacker.owner),
            defender.hp,
        );
        Some((
            expected_damage(att, def),
            expected_damage(def, att),
            defender.hp,
        ))
    }

    /// [`Self::theological_exchange_preview`] with `defender` read as if it
    /// stood on `at`: the tile-bound terms of its strength (home territory, a
    /// city or Holy Site of its faith, its Holy City, the units of its faith
    /// beside it) follow it there. `None` when either unit is missing or
    /// faithless, or the two share a faith.
    pub(crate) fn theological_exchange_preview_with_defender_at(
        &self,
        uid: u32,
        defender: u32,
        at: Pos,
    ) -> Option<(f64, f64, i32)> {
        let att = self.theological_attack_strength(uid, defender)?;
        self.theological_exchange_preview_given_attack(uid, att, defender, at)
    }

    /// The attacker's half of
    /// [`Self::theological_exchange_preview_with_defender_at`]: its effective
    /// strength against `defender`'s faith. Nothing in it depends on where
    /// the defender stands, so a caller weighing one defender on many tiles
    /// reads it once. `None` exactly when the preview is.
    pub(crate) fn theological_attack_strength(&self, uid: u32, defender: u32) -> Option<f64> {
        let attacker = self.units.get(&uid)?;
        let attacker_religion = attacker.religion.as_deref()?;
        let defender_religion = self.units.get(&defender)?.religion.as_deref()?;
        if defender_religion == attacker_religion {
            return None;
        }
        Some(effective_strength(
            self.theological_strength(attacker)
                + self.religious_alliance_combat_bonus(attacker.owner, defender_religion),
            attacker.hp,
        ))
    }

    /// [`Self::theological_exchange_preview_with_defender_at`] with the
    /// attacker's half already read ([`Self::theological_attack_strength`]
    /// on this same board): the defender's half, read on `at`.
    pub(crate) fn theological_exchange_preview_given_attack(
        &self,
        uid: u32,
        att: f64,
        defender: u32,
        at: Pos,
    ) -> Option<(f64, f64, i32)> {
        let attacker_religion = self.units.get(&uid)?.religion.clone()?;
        let mut probe = self.units.get(&defender)?.clone();
        probe.pos = at;
        let def = effective_strength(
            self.theological_strength(&probe)
                + self.religious_alliance_combat_bonus(probe.owner, &attacker_religion),
            probe.hp,
        );
        Some((
            expected_damage(att, def),
            expected_damage(def, att),
            probe.hp,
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
    /// can still fight onto land.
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
            && self
                .city_at(target)
                .is_none_or(|city| self.cities[&city].owner == unit.owner)
            && !foreign_defensible_district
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
        let att = effective_strength(
            self.theological_strength(&attacker)
                + self.religious_alliance_combat_bonus(attacker.owner, &defender_religion),
            attacker.hp,
        );
        let def = effective_strength(
            self.theological_strength(&defender)
                + self.religious_alliance_combat_bonus(defender.owner, &attacker_religion),
            defender.hp,
        );
        let dealt = damage(att, def, &mut self.rng);
        let received = damage(def, att, &mut self.rng);
        self.apply_unit_damage(uid, defender_id, dealt);
        self.apply_unit_damage(defender_id, uid, received);
        {
            let unit = self.units.get_mut(&uid).unwrap();
            unit.moves_left = 0.0;
            unit.attacks_left = 0;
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
        }
        self.check_religious_victory();
        Ok(())
    }

    pub(super) fn do_heal_religious(&mut self, pid: usize, uid: u32) -> Result<(), String> {
        let guru = self.own_unit(pid, uid)?;
        if guru.kind != "guru" || guru.charges <= 0 || guru.moves_left <= 0.0 {
            return Err("not a Guru with a healing charge".into());
        }
        let religion = guru.religion.clone();
        let targets: Vec<u32> = self
            .player_unit_ids(pid)
            .into_iter()
            .filter(|other_id| self.wdist(guru.pos, self.units[other_id].pos) <= 1)
            .filter(|other_id| {
                self.rules.units[self.units[other_id].kind].class == "religious"
                    && self.units[other_id].religion == religion
                    && self.units[other_id].hp < 100
            })
            .collect();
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
    pub(super) fn inquisition_launch_charges(&self, pid: usize) -> i32 {
        if self.inquisition_costs_one_charge(pid) {
            1
        } else {
            APOSTLE_UNSPENT_CHARGES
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
            || apostle.religion != self.players[pid].religion
            || apostle.charges < APOSTLE_UNSPENT_CHARGES
            || self.religion_belief_count(pid) >= 4
        {
            return Err("Apostle cannot evangelize another belief".into());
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
