//! `declaration-needs-a-capture` (opt-in): the last gate on a declaration of
//! war on a major. A war we open must be able to take a city: the capture
//! forecast (`advanced/assault_forecast.rs`) of the soldiers already within
//! reach of one of the target's cities has to read a capture inside the
//! window the walls leave, or the declaration is held and the journal names
//! what is short (a taker, a breaker, or bodies).
//!
//! # Why
//!
//! The live census of 2026-11-12/13 (108 Deity games, 195 wars our seat
//! declared on a major; `docs/ASSAULT_FORECAST.md`, "Declarations"):
//!
//! - 143 were faith wars (the `faith-war-before-the-flip` family, the faith
//!   strike, the religious interception). Their point is the spreaders, not
//!   a city. They took 7 cities and lost 6 to their target, and they hold the
//!   conversion: our cities on the target's faith fell by 0.66 (Domination)
//!   and 1.13 (Score) in the 15 turns after one, against a rise of 1.46 and
//!   1.42 after a faith war the seat wanted and held. They are exempt.
//! - The other 48 (science denial, the main path's staged and counter wars,
//!   the open-city front, the launcher war) took no city within 30 turns and
//!   lost 13 to the war's target, and 189 units to its 72. The three the
//!   reader saw read 0%, 6% and 0% at the declaration.
//! - 4 more had no opener line; they are not declarations this gate sees.
//!
//! The sim cannot judge it. On the two live lane recipes (16 paired worlds
//! each, `src/bin/gene_screen/war_gate_tests.rs`) the measured seat declared
//! 16 wars in each arm's 16 Domination games and none in the Score games,
//! every one a faith war. The gate held 10 declaration turns and changed no
//! game.
//!
//! # The rule
//!
//! - **Pool:** our land soldiers, Battering Rams and Siege Towers within
//!   [`POOL_TURNS`] turns of their moves of one of the target's cities.
//! - **Cities:** the target's cities with a pool member in reach, the
//!   [`MAX_CITIES`] with the most first.
//! - **Reading:** the corps search (`assault_corps_best`) on each, as if the
//!   war began this turn, within [`OPEN_WINDOW`] turns for an open city (the
//!   owner raises walls about seven turns into a war) or [`WALLED_WINDOW`]
//!   for a walled one, calibrated (`calibrated_within`) for its walls.
//! - **Go:** some city reads at least [`DECLARE_P`], and a walled one has a
//!   siege gun, or a Ram or Tower that works on its walls, in the corps.
//!   A Domination or Score seat must also be able to pay through that same
//!   window after losing its active trade with the target. A rival on an
//!   urgent victory clock is exempt from the treasury check.
//! - **Hold:** otherwise; the line names the best city, its reading and what
//!   one more unit would lift it most (`ShortOf`).
//!
//! The faith openers call `preferred_war_opening_ungated`; every other road
//! to a declaration on a major passes here. Off, nothing reads it and every
//! opening is what it was.

mod declared_objective;
pub(crate) use declared_objective::DeclaredCapture;

use super::assault_forecast::{AssaultCorps, ShortOf, CALIBRATED_FROM, HIGH_BIN_TAKEN};
use super::AdvancedAi;
use crate::game::Game;
use crate::shared_sort::SharedSort;
use crate::think;
use crate::Pos;
use std::collections::{BTreeMap, BTreeSet};

/// Calibrated P(capture within the window) a declaration needs.
pub(crate) const DECLARE_P: f32 = 0.5;
/// The window for a city with no walls standing: the owner raised walls 7
/// turns into the war in a replayed live game (100, then 200 ten turns on).
pub(crate) const OPEN_WINDOW: usize = 7;
/// The window for a walled city: the forecast's own go horizon.
pub(crate) const WALLED_WINDOW: usize = 10;
/// A pool member stands within this many turns of its moves of the city.
pub(crate) const POOL_TURNS: f64 = 5.0;
/// The target's cities read, the ones with the most pool members first.
pub(crate) const MAX_CITIES: usize = 2;

/// One city's reading at the gate.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CaptureReading {
    pub(crate) city: u32,
    pub(crate) pos: Pos,
    pub(crate) window: usize,
    /// The city's wall pool.
    pub(crate) walls: i32,
    /// Calibrated P(capture within `window`).
    pub(crate) chance: f32,
    /// The raw reading.
    pub(crate) raw: f32,
    pub(crate) corps: usize,
    pub(crate) pool: usize,
    /// Walls stand and nothing in the corps can open them.
    pub(crate) needs_breaker: bool,
    pub(crate) short_of: Option<ShortOf>,
}

impl CaptureReading {
    fn passes(&self) -> bool {
        self.chance >= DECLARE_P && !self.needs_breaker
    }
}

/// The gate's verdict on one target.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum CaptureVerdict {
    Go(CaptureReading),
    /// The best reading, or `None` when no soldier of ours is in reach.
    Hold(Option<CaptureReading>),
}

/// The turn's verdicts, by target, so a turn reads and journals once.
#[derive(Clone, Default)]
pub(crate) struct CaptureMemo {
    turn: u32,
    windows: BTreeMap<usize, Option<usize>>,
    reported_runway: BTreeSet<usize>,
    /// `declared-capture-is-the-objective`: this turn's Go readings, by
    /// target. See `declaration_needs_a_capture/declared_objective.rs`.
    go: BTreeMap<usize, CaptureReading>,
}

/// The raw reading whose calibrated value is `bar` against `walls`.
fn raw_for(bar: f32, walls: i32) -> f32 {
    if bar <= CALIBRATED_FROM {
        return bar;
    }
    let tier = if walls < 50 {
        0
    } else if walls < 150 {
        1
    } else if walls < 250 {
        2
    } else {
        3
    };
    let (_, read_high, taken) = HIGH_BIN_TAKEN[tier];
    let top = taken as f32 / read_high as f32;
    (CALIBRATED_FROM + (bar - CALIBRATED_FROM) * (1.0 - CALIBRATED_FROM) / (top - CALIBRATED_FROM))
        .min(1.0)
}

const SUPPORT_KINDS: [&str; 2] = ["battering_ram", "siege_tower"];

/// A land soldier, Ram or Tower of ours: what a corps can hold.
fn pool_member(g: &Game, pid: usize, uid: u32) -> bool {
    let Some(unit) = g.units.get(&uid) else {
        return false;
    };
    let spec = &g.rules.units[unit.kind];
    unit.owner == pid
        && !g.is_embarked(unit)
        && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
        && ((spec.class == "military" && (spec.is_melee_capable() || spec.has_ranged_attack()))
            || SUPPORT_KINDS.contains(&unit.kind.as_str()))
}

/// Our pool members within [`POOL_TURNS`] turns of their moves of `pos`.
fn pool_in_reach(g: &Game, pid: usize, pos: Pos) -> Vec<u32> {
    g.player_unit_ids(pid)
        .into_iter()
        .filter(|uid| pool_member(g, pid, *uid))
        .filter(|uid| {
            let reach = (POOL_TURNS * g.unit_max_moves(*uid).max(1.0)).ceil() as i32;
            g.wdist(g.units[uid].pos, pos) <= reach
        })
        .collect()
}

/// Whether `uid` can open the walls of `cid`: a land siege gun, or a Ram or
/// Tower the city's walls admit.
fn opens_walls(g: &Game, uid: u32, cid: u32) -> bool {
    let Some(unit) = g.units.get(&uid) else {
        return false;
    };
    let spec = &g.rules.units[unit.kind];
    (spec.siege && !matches!(spec.domain.as_deref(), Some("sea" | "air")))
        || (SUPPORT_KINDS.contains(&unit.kind.as_str())
            && g.city_allows_siege_support(cid, unit.kind.as_str()))
}

impl AdvancedAi {
    /// `declaration-needs-a-capture`: whether the gene holds a declaration of
    /// war on `target` this turn. `false` with the gene off, for a city-state,
    /// the barbarians, a dead major or one we are already at war with.
    pub(super) fn declaration_lacks_a_capture(&self, g: &Game, pid: usize, target: usize) -> bool {
        if !self.declaration_needs_a_capture {
            return false;
        }
        let Some(player) = g.players.get(target) else {
            return false;
        };
        if target == pid
            || player.is_minor
            || player.is_barbarian
            || !player.alive
            || g.is_at_war(pid, target)
        {
            return false;
        }
        // `launcher-war-raids-without-a-capture`: a war on a space racer whose
        // pad our soldiers reach is fought for the pad, not a city.
        if self.pad_raid_waives_the_capture(g, pid, target) {
            return false;
        }
        let cached = {
            let memo = self.declaration_capture_memo.borrow();
            if memo.turn == g.turn {
                memo.windows.get(&target).copied()
            } else {
                None
            }
        };
        let window = cached.unwrap_or_else(|| {
            let need_hold_details = self.journal().wants(crate::reasoning::Level::Decision);
            let verdict = self.capture_verdict_inner(g, pid, target, need_hold_details);
            self.journal_capture_verdict(g, target, &verdict);
            let window = match &verdict {
                CaptureVerdict::Go(reading) => Some(reading.window),
                CaptureVerdict::Hold(_) => None,
            };
            let mut memo = self.declaration_capture_memo.borrow_mut();
            if memo.turn != g.turn {
                memo.turn = g.turn;
                memo.windows.clear();
                memo.reported_runway.clear();
                memo.go.clear();
            }
            memo.windows.insert(target, window);
            declared_objective::remember_go(&mut memo, target, &verdict);
            window
        });
        let Some(window) = window else { return true };
        // Capturing changes the board slowly, but cash, cards, and routes
        // can change before the next opening attempt on the same turn.
        let Some((trade, income, needed)) =
            self.declaration_capture_runway_shortfall(g, pid, target, window)
        else {
            return false;
        };
        if self
            .declaration_capture_memo
            .borrow_mut()
            .reported_runway
            .insert(target)
        {
            think!(self.journal(), Military, Decision,
                   "Holding the war on {} for the capture budget", player.civ;
                   "war ends {trade:.1} Gold per turn in active trade with the target; {income:.1} Gold per turn leaves {:.1} in the treasury against {needed:.1} needed for {window} turns",
                   g.players[pid].gold);
        }
        true
    }

    /// A capture forecast does not pay the army. The Firaxis Sumeria loss
    /// to Phoenicia on t190 cleared a 10-turn capture forecast, but canceled
    /// all seven routes to the target and turned +39.7 income into -73.8.
    /// Price only routes the declaration itself ends, not all foreign
    /// trade, prospective routes or cash the army might loot. For a native
    /// route without a yield witness do not make up a number. Self-play can
    /// use its own route's modeled base yield.
    pub(super) fn declaration_capture_runway_shortfall(
        &self,
        g: &Game,
        pid: usize,
        target: usize,
        window: usize,
    ) -> Option<(f64, f64, f64)> {
        if !self.conquest_or_score_seat(g) {
            return None;
        }
        let lost: f64 = g
            .routes
            .iter()
            .filter(|route| {
                route.owner == pid
                    && route.ends > g.turn
                    && g.cities
                        .get(&route.dest)
                        .is_some_and(|city| city.owner == target)
            })
            .filter_map(|route| {
                g.observed_route_yields
                    .get(&(route.origin, route.dest))
                    .map(|yields| yields.gold)
                    .or_else(|| {
                        g.host_observed
                            .is_empty()
                            .then(|| g.trade_route_yields(pid, route.dest).gold)
                    })
            })
            .filter(|gold| gold.is_finite() && *gold > 0.0)
            .sum();
        let player = &g.players[pid];
        let income = player.gold_per_turn - lost;
        let needed = -income * window as f64;
        if lost > 0.0
            && needed.is_finite()
            && needed > player.gold.max(0.0)
            && !self.urgent_victory_threat(g, target)
        {
            Some((lost, income, needed))
        } else {
            None
        }
    }

    /// The gate's reading of a war on `target` begun this turn.
    #[cfg(test)]
    pub(crate) fn capture_verdict(&self, g: &Game, pid: usize, target: usize) -> CaptureVerdict {
        self.capture_verdict_inner(g, pid, target, true)
    }

    fn capture_verdict_inner(
        &self,
        g: &Game,
        pid: usize,
        target: usize,
        need_hold_details: bool,
    ) -> CaptureVerdict {
        let ours: Vec<(u32, i32)> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| pool_member(g, pid, *uid))
            .map(|uid| {
                let reach = (POOL_TURNS * g.unit_max_moves(uid).max(1.0)).ceil() as i32;
                (uid, reach)
            })
            .collect();
        // The target's cities with a pool member in reach, most first.
        let mut cities: Vec<(usize, i32, u32, Vec<u32>)> = g
            .player_city_ids(target)
            .into_iter()
            .filter_map(|cid| {
                let pos = g.cities.get(&cid)?.pos;
                let pool: Vec<u32> = ours
                    .iter()
                    .filter_map(|&(uid, reach)| {
                        (g.wdist(g.units[&uid].pos, pos) <= reach).then_some(uid)
                    })
                    .collect();
                if pool.is_empty() {
                    return None;
                }
                let near = pool
                    .iter()
                    .map(|uid| g.wdist(g.units[uid].pos, pos))
                    .min()
                    .unwrap_or(i32::MAX);
                Some((pool.len(), near, cid, pool))
            })
            .collect();
        cities.sort_by_shared(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        cities.truncate(MAX_CITIES);
        let mut best: Option<CaptureReading> = None;
        for (_, _, cid, pool) in cities {
            let Some(reading) = self.capture_reading_inner(g, pid, cid, &pool, need_hold_details)
            else {
                continue;
            };
            if reading.passes() {
                return CaptureVerdict::Go(reading);
            }
            if need_hold_details {
                let better = best.as_ref().is_none_or(|held| {
                    (!reading.needs_breaker, reading.chance) > (!held.needs_breaker, held.chance)
                });
                if better {
                    best = Some(reading);
                }
            }
        }
        // What one more unit would lift the best reading most, read with the
        // short-of reruns only when a caller or journal inspects the Hold line.
        if need_hold_details {
            if let Some(reading) = best.as_mut() {
                reading.short_of = if reading.needs_breaker {
                    Some(ShortOf::Breaker)
                } else {
                    self.capture_short_of(g, pid, reading)
                };
            }
        }
        CaptureVerdict::Hold(best)
    }

    /// Read the land force and the confirmed volleys on the same turn clock.
    /// Keep the original wall tier's calibration and declaration window.
    pub(super) fn declaration_land_and_air_take_city(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        original_walls: i32,
        air_volleys: &[super::assault_forecast::AirVolley],
    ) -> bool {
        let Some(city) = g.cities.get(&cid).filter(|_| !air_volleys.is_empty()) else {
            return false;
        };
        let pool: Vec<_> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                let reach = (POOL_TURNS * g.unit_max_moves(*uid).max(1.0)).ceil() as i32;
                pool_member(g, pid, *uid) && g.wdist(g.units[uid].pos, city.pos) <= reach
            })
            .collect();
        self.assault_corps_with_air(
            g,
            pid,
            cid,
            &pool,
            raw_for(DECLARE_P, original_walls),
            WALLED_WINDOW,
            air_volleys,
        )
        .is_some_and(|corps| {
            let chance = corps.forecast.calibrated_within(WALLED_WINDOW, original_walls);
            think!(self.journal(), Military, Detail,
                   "The combined forecast checks the ground finish";
                   "{:.1}% calibrated (raw {:.1}%) within {WALLED_WINDOW} turns; {} corps, {} available",
                   100.0 * chance, 100.0 * corps.forecast.within(WALLED_WINDOW),
                   corps.members.len(), pool.len(); city.pos);
            chance >= DECLARE_P
        })
    }

    fn capture_reading(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        pool: &[u32],
    ) -> Option<CaptureReading> {
        self.capture_reading_inner(g, pid, cid, pool, true)
    }

    fn capture_reading_inner(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        pool: &[u32],
        need_hold_details: bool,
    ) -> Option<CaptureReading> {
        let city = g.cities.get(&cid)?;
        let walls = g.city_max_wall_hp(city).max(city.wall_hp);
        let open = city.wall_hp <= 0;
        if !need_hold_details {
            // Every corps is a subset of `pool`: if walls stand and no unit in
            // `pool` can open them, `needs_breaker` is guaranteed true and the
            // city cannot pass. Likewise, only non-siege, non-ranged melee
            // units receive `F_CAPTURES` in `assault_forecast`.
            if !open && !pool.iter().any(|uid| opens_walls(g, *uid, cid)) {
                return None;
            }
            let has_capturer = pool.iter().any(|uid| {
                g.units.get(uid).is_some_and(|u| {
                    let spec = &g.rules.units[u.kind];
                    !spec.siege && !spec.has_ranged_attack() && spec.is_melee_capable()
                })
            });
            if !has_capturer {
                return None;
            }
        }
        let window = if open { OPEN_WINDOW } else { WALLED_WINDOW };
        let AssaultCorps { members, forecast } =
            self.assault_corps_best(g, pid, cid, pool, raw_for(DECLARE_P, walls), window)?;
        let needs_breaker = !open && !members.iter().any(|uid| opens_walls(g, *uid, cid));
        Some(CaptureReading {
            city: cid,
            pos: city.pos,
            window,
            walls,
            chance: forecast.calibrated_within(window, walls),
            raw: forecast.within(window),
            corps: members.len(),
            pool: pool.len(),
            needs_breaker,
            short_of: None,
        })
    }

    /// The full at-peace reading of the best corps, with its short-of reruns.
    fn capture_short_of(&self, g: &Game, pid: usize, reading: &CaptureReading) -> Option<ShortOf> {
        let ours: Vec<u32> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| pool_member(g, pid, *uid))
            .filter(|uid| {
                let reach = (POOL_TURNS * g.unit_max_moves(*uid).max(1.0)).ceil() as i32;
                g.wdist(g.units[uid].pos, reading.pos) <= reach
            })
            .collect();
        self.assault_forecast_at_peace(g, pid, reading.city, &ours)
            .and_then(|forecast| forecast.short_of)
    }

    fn journal_capture_verdict(&self, g: &Game, target: usize, verdict: &CaptureVerdict) {
        if !self.journal().wants(crate::reasoning::Level::Decision) {
            return;
        }
        let civ = g.players[target].civ.clone();
        let name = |cid: u32| {
            g.cities
                .get(&cid)
                .map_or_else(String::new, |c| c.name.clone())
        };
        match verdict {
            CaptureVerdict::Go(reading) => {
                think!(self.journal(), Military, Decision,
                       "The war on {} has its capture", civ;
                       "declaration-needs-a-capture: {} reads {:.0}% within {} turns (calibrated; raw {:.0}%), walls {}, a corps of {} of the {} within reach",
                       name(reading.city), reading.chance * 100.0, reading.window, reading.raw * 100.0,
                       reading.walls, reading.corps, reading.pool;
                       reading.pos);
            }
            CaptureVerdict::Hold(None) => {
                think!(self.journal(), Military, Decision,
                       "Holding the war on {} for a capture", civ;
                       "declaration-needs-a-capture: no soldier of ours stands within {} turns of any of its cities; short of: bodies",
                       POOL_TURNS);
            }
            CaptureVerdict::Hold(Some(reading)) => {
                let short = reading.short_of.map_or("unread", ShortOf::as_str);
                let breaker = if reading.needs_breaker {
                    ", and nothing in the corps opens its walls"
                } else {
                    ""
                };
                think!(self.journal(), Military, Decision,
                       "Holding the war on {} for a capture", civ;
                       "declaration-needs-a-capture: the best city, {}, reads {:.0}% within {} turns (calibrated; raw {:.0}%; needs {:.0}%), walls {}, a corps of {} of the {} within reach{breaker}; short of: {short}",
                       name(reading.city), reading.chance * 100.0, reading.window, reading.raw * 100.0,
                       DECLARE_P * 100.0, reading.walls, reading.corps, reading.pool;
                       reading.pos);
            }
        }
    }
}

#[cfg(test)]
mod tests;
