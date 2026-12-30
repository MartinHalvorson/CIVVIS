//! Persistent victory objectives, independent of the current military posture.
//!
//! Forecasts describe a feasible continuation of today's observed capacity;
//! they are estimates, not win probabilities or permission to issue an order.
//! The planner decides on today's pace. The clocks published to the standings
//! are fitted to how self-play games really ended from a board like the one
//! read (`learned_clock`), in a game at the table those games were played
//! at; a road with no fitted clock, and every road of any other game,
//! publishes the forecaster's own, read with that pace still rising
//! (`YieldGrowth::EXPECTED`).
//! Missing capacity stays visible as a bottleneck. In particular, progress
//! percentages from different victory conditions are never compared as clocks.

use super::{AdvancedAi, GrandStrategy, StrategicPlan, VictoryTarget};
use crate::game::{Game, Item};
use crate::name::Name;
use crate::rules::Yields;
use serde::{Deserialize, Serialize};
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

const TRACE_LIMIT: usize = 96;
/// Below this share of the speed's stock clock an empire is too young for its
/// growth so far to say anything about the road ahead, so the curve is anchored
/// here instead of on turn one.
const GROWTH_ORIGIN_SHARE: f64 = 0.1;

/// How the clocks expect an empire's income to keep rising, and how each
/// published clock is calibrated against how recorded games really ended.
///
/// Income follows a power of the turn number: `income(turn) = today ×
/// (turn / now)^k`. Zero is today's pace held to the end of the game, which is
/// what the planner decides on. A power of the turn rather than a fixed
/// percentage because the percentage itself falls as the game goes on, and
/// because the turn cancels out of `turn / now`, so one exponent serves every
/// game speed.
#[derive(Clone, Copy, Debug, PartialEq)]
struct YieldGrowth {
    /// Science and production, which grow alike in recorded host games.
    economy: f64,
    tourism: f64,
    /// Share of the base trip (the points still needed at one a turn) an
    /// expedition not yet launched will take: Laser stations and Lagrange
    /// lasers raise its speed once it flies.
    flight_unlaunched: f64,
    /// Share of distance over current speed a flight in progress will take.
    flight_in_progress: f64,
    /// A science clock longer than the pivot is bent toward it
    /// (`pivot × (remaining / pivot)^bend`); a shorter one is left alone. The
    /// raw clock prices one launch city at a steady rate of growth, and the
    /// further out it reaches the more it overstates what is left. One is no
    /// bend.
    science_bend: f64,
    /// Multipliers on the remaining turns of the Domination and Religious
    /// clocks. One is the clock as the planner prices it.
    domination_scale: f64,
    religious_scale: f64,
    /// Diplomatic Victory Points earned so far, read as a power of the turn:
    /// `points(turn) ∝ turn^p`. `None` gives no Diplomatic clock without an
    /// observed pace, which is what the planner decides on.
    diplomacy_power: Option<f64>,
}

impl YieldGrowth {
    const FLAT: Self = Self::uniform(0.0);

    /// What a published clock assumes: the growth recorded games really
    /// showed, and the calibration that made the clocks match how those games
    /// ended (`docs/eval/2026-12-06-victory-clock-fit.md`, 151 Deity, Immortal
    /// and Emperor Online host games, the newest 61 held out of the fit).
    ///
    /// - Economy 1.5 and tourism 2.5 are the exponents that predicted, without
    ///   bias, what every seat earned over the next 25 to 75 turns.
    /// - Flights not yet launched took a median 0.48 of their base trip in 59
    ///   Science wins; flights in progress took 0.88 of distance over speed.
    /// - The science bend, the Domination and Religious multipliers and the
    ///   Diplomatic power were fitted to the soonest clock's error against the
    ///   real end of the game. A Science winner's own clock then reads
    ///   unbiased (median actual over clock 0.98, from 0.78), and its mean
    ///   error falls from 34 turns to 13.
    const EXPECTED: Self = Self {
        economy: 1.5,
        tourism: 2.5,
        flight_unlaunched: 0.5,
        flight_in_progress: 0.85,
        science_bend: 0.5,
        domination_scale: 3.0,
        religious_scale: 1.3,
        diplomacy_power: Some(2.0),
    };

    /// Income rising by the power `k`, with no calibration: what the replay
    /// audit grids over.
    const fn uniform(k: f64) -> Self {
        Self {
            economy: k,
            tourism: k,
            flight_unlaunched: 1.0,
            flight_in_progress: 1.0,
            science_bend: 1.0,
            domination_scale: 1.0,
            religious_scale: 1.0,
            diplomacy_power: None,
        }
    }
}

/// Further off than this a road has no clock, however it is calibrated.
const MAX_CLOCK_TURNS: f64 = 10_000.0;

/// The science clock's pivot as a share of the speed's stock clock: 75 turns
/// on Online.
const SCIENCE_BEND_PIVOT_SHARE: f64 = 0.3;

/// `remaining` past the pivot, bent toward it by `bend`. A clock inside the
/// pivot, or a bend of one, is left alone, and so is one too far off to be a
/// clock at all (`VictoryEstimate::finish` refuses it).
fn bent_turns(g: &Game, remaining: f64, bend: f64) -> f64 {
    let pivot = f64::from(g.game_speed.turn_limit()) * SCIENCE_BEND_PIVOT_SHARE;
    if bend == 1.0 || !remaining.is_finite() || remaining <= pivot || remaining > MAX_CLOCK_TURNS {
        return remaining;
    }
    pivot * libm::pow(remaining / pivot, bend)
}

/// The turn the growth curve is measured from.
fn growth_origin(g: &Game) -> f64 {
    f64::from(g.turn).max(f64::from(g.game_speed.turn_limit()) * GROWTH_ORIGIN_SHARE)
}

/// Turns needed to earn `flat` turns of today's income, starting `delay` turns
/// from now, when income rises by the power `k` from the turn `origin`.
fn grown_turns(flat: f64, delay: f64, k: f64, origin: f64) -> f64 {
    if flat <= 0.0 || k <= 0.0 || !flat.is_finite() {
        return flat;
    }
    let power = k + 1.0;
    let start = origin + delay;
    libm::pow(
        libm::pow(start, power) + power * flat * libm::pow(origin, k),
        1.0 / power,
    ) - start
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DevelopmentPhase {
    #[default]
    Foundation,
    Buildup,
    Finish,
}

/// Absolute finish turns. `None` means that an actionable finish is not yet
/// supported, not that this lane is impossible for the remainder of the game.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VictoryEstimate {
    pub target: VictoryTarget,
    pub finish_turn: Option<f64>,
    pub optimistic_finish_turn: Option<f64>,
    pub confidence: f64,
    pub readiness: f64,
    pub preparation_turns: f64,
    pub bottleneck: String,
    pub committed: bool,
}

impl VictoryEstimate {
    fn new(target: VictoryTarget, readiness: f64, bottleneck: &str) -> Self {
        Self {
            target,
            finish_turn: None,
            optimistic_finish_turn: None,
            confidence: 0.2,
            readiness: readiness.clamp(0.0, 1.0),
            preparation_turns: 0.0,
            bottleneck: bottleneck.into(),
            committed: false,
        }
    }

    fn finish(&mut self, turn: u32, remaining: f64, confidence: f64) {
        if remaining.is_finite() && (0.0..=MAX_CLOCK_TURNS).contains(&remaining) {
            self.finish_turn = Some(f64::from(turn) + remaining);
            self.optimistic_finish_turn = Some(f64::from(turn) + remaining * 0.8);
            self.confidence = confidence.clamp(0.0, 1.0);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PortfolioTrace {
    pub turn: u32,
    pub posture: String,
    pub phase: DevelopmentPhase,
    pub primary: Option<VictoryTarget>,
    pub cities: usize,
    pub science: f64,
    pub culture: f64,
    pub military: f64,
    pub gold: f64,
    pub faith: f64,
    pub science_projects: usize,
    pub visitors: i64,
    pub diplomatic_points: i64,
    pub capitals: usize,
    /// Observed queue allocation at this snapshot, before issuing orders.
    /// Rates are unmodified city production, not realized expenditure.
    #[serde(default)]
    pub production_allocation: Option<ProductionAllocation>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProductionAllocation {
    pub primary: f64,
    pub other: f64,
    pub idle: f64,
    /// A subset of `other`, kept separately to expose late expansion spending.
    pub settlers_and_builders: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PortfolioReport {
    pub assigned_target: Option<VictoryTarget>,
    pub primary: Option<VictoryTarget>,
    pub phase: DevelopmentPhase,
    pub committed_turn: Option<u32>,
    pub first_commitment_turn: Option<u32>,
    pub primary_switches: u32,
    pub trace: Vec<PortfolioTrace>,
    /// Number omitted from the bounded trace; aggregate counters never reset.
    pub dropped_trace_points: usize,
}

/// The posture trace, copy-on-write so tactical/rehearsal `AdvancedAi::clone`
/// calls share it in O(1) without cloning it.
#[derive(Clone, Debug)]
pub(super) struct PortfolioState(Arc<PortfolioReport>);

impl Default for PortfolioState {
    fn default() -> Self {
        Self(Arc::new(PortfolioReport::default()))
    }
}

impl Deref for PortfolioState {
    type Target = PortfolioReport;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for PortfolioState {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        Arc::make_mut(&mut self.0)
    }
}

fn empire_yields(g: &Game, pid: usize) -> Yields {
    // One memo for the whole sweep; see `Game::query_memo`.
    let _memo = g.query_memo();
    let mut yields = g.player_yield_extras(pid);
    for cid in g.player_city_ids(pid) {
        yields.add(g.city_yields(cid));
    }
    if let Some(adjustment) = g.observed_yield_adjustments.get(&pid) {
        yields.add(*adjustment);
    }
    yields
}

fn opponents(g: &Game, pid: usize) -> Vec<usize> {
    g.players
        .iter()
        .filter(|p| {
            p.id != pid
                && p.alive
                && p.is_major()
                && !g.same_team(pid, p.id)
                && g.has_met(pid, p.id)
        })
        .map(|p| p.id)
        .collect()
}

fn finite_clock(g: &Game) -> Option<f64> {
    g.turn_limit()
        .filter(|limit| *limit > 0 && *limit < 100_000)
        .map(f64::from)
}

/// Science a seat still has to pay on the way to a growing list of goals, each
/// technology counted once.
struct ResearchOwed<'a> {
    g: &'a Game,
    /// By place in `Rules::techs`, which is kept in the order of the names:
    /// what the technology still costs, nothing once it is known.
    owed: Vec<f64>,
    /// Whether a goal so far asks for it.
    needed: Vec<bool>,
}

impl<'a> ResearchOwed<'a> {
    fn read(g: &'a Game, pid: usize) -> Self {
        let player = &g.players[pid];
        let techs = &g.rules.techs;
        let mut owed: Vec<f64> = techs.keys().map(|tech| g.tech_cost(tech)).collect();
        if let Some(at) = player
            .research
            .as_deref()
            .and_then(|tech| techs.position_of(Name::new(tech)))
        {
            owed[at] = (owed[at] - player.research_progress).max(0.0);
        }
        for at in player
            .techs
            .iter()
            .filter_map(|tech| techs.position_of(*tech))
        {
            owed[at] = 0.0;
        }
        let needed = vec![false; owed.len()];
        Self { g, owed, needed }
    }

    /// Add `goal` and every technology before it.
    fn toward(&mut self, goal: Name) {
        if let Some(goal) = self.g.rules.techs.position_of(goal) {
            for &at in &self.g.rules.tech_paths[goal] {
                self.needed[usize::from(at)] = true;
            }
        }
    }

    /// The science owed for the goals so far, summed in the order of the names.
    fn total(&self) -> f64 {
        let techs = self.owed.iter().zip(&self.needed);
        techs
            .filter(|(_, needed)| **needed)
            .map(|(owed, _)| owed)
            .sum()
    }
}

impl AdvancedAi {
    pub fn victory_portfolio_report(&self) -> PortfolioReport {
        (*self.portfolio).clone()
    }

    /// Live frames carry the current decision; the screen writes the full
    /// bounded history once, at the end of the game.
    pub fn victory_portfolio_snapshot(&self) -> PortfolioReport {
        let mut report = self.victory_portfolio_report();
        report.trace = report.trace.into_iter().rev().take(1).collect();
        report
    }

    /// Forecast from the supplied observed board. Used by macro search as well
    /// as the acting controller; callers must not supply hidden opponent facts.
    pub fn victory_forecasts(g: &Game, pid: usize) -> Vec<VictoryEstimate> {
        Self::forecast_portfolio(g, pid, YieldGrowth::FLAT)
    }

    /// The clocks the standings publish: the same roads as
    /// [`Self::victory_forecasts`], each with the clock fitted to how
    /// self-play games really ended from a board like this one, or, where
    /// there is no fit, the forecaster's own read with the economy still
    /// growing. No clock runs past the game's last turn, and the Score clock
    /// is the top score's ([`last_turn::hold`]). Display only, so the
    /// planner's choices do not move with it.
    pub fn victory_clocks(g: &Game, pid: usize) -> Vec<VictoryEstimate> {
        let _memo = g.query_memo();
        let mut clocks = Self::forecast_portfolio(g, pid, YieldGrowth::EXPECTED);
        learned_clock::publish(g, pid, empire_yields(g, pid), &mut clocks);
        last_turn::hold(g, pid, &mut clocks);
        clocks
    }

    /// Whether [`Self::victory_clocks`] publishes the fitted clocks for this
    /// game, or the forecaster's own.
    #[cfg(test)]
    pub(crate) fn victory_clocks_are_fitted(g: &Game) -> bool {
        learned_clock::fitted_for(g)
    }

    /// Coupled Space Race critical-path snapshot `(launch_cid, research_ready,
    /// production_ready)` using `YieldGrowth::EXPECTED` for O(1)-cached per-turn
    /// bottleneck scoring (`victory-clock-critical-path`).
    pub(super) fn science_critical_path_snapshot(g: &Game, pid: usize) -> Option<(u32, f64, f64)> {
        let _memo = g.query_memo();
        let player = g.players.get(pid)?;
        if player.science_projects.contains("exoplanet_expedition") {
            return None;
        }
        let cid = Self::science_drive_pick_launch_city_v2(g, pid)?;
        let city = g.cities.get(&cid)?;
        let yields = empire_yields(g, pid);
        let production = g.city_yields(cid).production;
        if production <= 0.0 || yields.science <= 0.0 {
            return None;
        }
        let growth = YieldGrowth::EXPECTED;
        let science = yields.science;
        let origin = growth_origin(g);
        let grown = |flat: f64, delay: f64| grown_turns(flat, delay, growth.economy, origin);
        let pad = crate::name!("spaceport");
        let mut production_ready: f64 = 0.0;
        let mut research = ResearchOwed::read(g, pid);
        research.toward(crate::name!("rocketry"));
        if !Self::city_has_spaceport(g, cid) {
            let pos = city
                .queue
                .iter()
                .find_map(|item| match item {
                    Item::District { district, pos } if *district == pad => Some(*pos),
                    _ => None,
                })
                .or_else(|| g.district_sites(cid, pad).into_iter().next())?;
            let item = Item::District { district: pad, pos };
            let bank = if city.queue.first() == Some(&item) {
                city.production
            } else {
                0.0
            };
            let r_turns = grown(research.total() / science, 0.0);
            production_ready = r_turns
                + grown(
                    (g.item_cost_for_city(pid, cid, &item) - bank).max(0.0)
                        / (production * g.item_prod_mult(pid, cid, Some(&item))).max(0.1),
                    r_turns,
                );
        }
        let mut research_ready: f64 = 0.0;
        for &name in g.rules.space_race() {
            if player.science_projects.contains(name) {
                continue;
            }
            let project = g.rules.projects.get(name)?;
            let item = Item::Project {
                project: Name::new(name),
            };
            if let Some(tech) = project.tech {
                research.toward(tech);
            }
            let ready = grown(research.total() / science, 0.0);
            research_ready = research_ready.max(ready);
            let bank = if city.queue.first() == Some(&item) {
                city.production
            } else {
                0.0
            };
            let build = (g.item_cost_for_city(pid, cid, &item) - bank).max(0.0)
                / (production * g.item_prod_mult(pid, cid, Some(&item))).max(0.1);
            let start = production_ready.max(ready);
            production_ready = start + grown(build, start);
        }
        Some((cid, research_ready, production_ready))
    }

    /// `(culture_finish_turn, culture_readiness, science_finish_turn)` under
    /// `YieldGrowth::EXPECTED` for conditional Culture viability.
    pub(super) fn culture_vs_science_clocks(
        g: &Game,
        pid: usize,
    ) -> (Option<f64>, f64, Option<f64>) {
        let _memo = g.query_memo();
        let yields = empire_yields(g, pid);
        let cul = Self::forecast_culture(g, pid, yields, YieldGrowth::EXPECTED);
        let sci = Self::forecast_science(g, pid, yields, YieldGrowth::EXPECTED);
        (cul.finish_turn, cul.readiness, sci.finish_turn)
    }

    /// Shortest remaining turns to a Culture Victory among met living major rivals.
    pub(super) fn fastest_rival_culture_eta(g: &Game, pid: usize) -> Option<f64> {
        if !g.victory_conditions.culture {
            return None;
        }
        let _memo = g.query_memo();
        opponents(g, pid)
            .into_iter()
            .filter_map(|rival| {
                let yields = empire_yields(g, rival);
                let est = Self::forecast_culture(g, rival, yields, YieldGrowth::EXPECTED);
                est.finish_turn
                    .map(|fin| (fin - f64::from(g.turn)).max(0.0))
            })
            .min_by(f64::total_cmp)
    }

    /// Every lane's clock with income rising by the power `k`. For replay
    /// audits of the growth a published clock should assume.
    #[cfg(feature = "developer-tools")]
    pub fn victory_forecasts_growing(g: &Game, pid: usize, k: f64) -> Vec<VictoryEstimate> {
        Self::forecast_portfolio(g, pid, YieldGrowth::uniform(k))
    }

    fn forecast_portfolio(g: &Game, pid: usize, growth: YieldGrowth) -> Vec<VictoryEstimate> {
        let _memo = g.query_memo();
        let yields = empire_yields(g, pid);
        let mut result = Vec::new();
        for target in VictoryTarget::ALL {
            if !g.victory_conditions.is_enabled(target.as_str()) {
                continue;
            }
            result.push(match target {
                VictoryTarget::Science => Self::forecast_science(g, pid, yields, growth),
                VictoryTarget::Culture => Self::forecast_culture(g, pid, yields, growth),
                VictoryTarget::Religion => Self::forecast_religion(g, pid, yields, growth),
                VictoryTarget::Diplomacy => Self::forecast_diplomacy(g, pid, growth),
                VictoryTarget::Domination => Self::forecast_domination(g, pid, growth),
                VictoryTarget::Score => Self::forecast_score(g, pid),
            });
        }
        let unknown = g.players.iter().any(|other| {
            other.id != pid
                && other.alive
                && other.is_major()
                && !g.same_team(pid, other.id)
                && !g.has_met(pid, other.id)
        });
        if unknown {
            for forecast in &mut result {
                if matches!(
                    forecast.target,
                    VictoryTarget::Culture
                        | VictoryTarget::Religion
                        | VictoryTarget::Domination
                        | VictoryTarget::Score
                ) {
                    forecast.optimistic_finish_turn =
                        forecast.finish_turn.or(forecast.optimistic_finish_turn);
                    forecast.finish_turn = None;
                    forecast.confidence = forecast.confidence.min(0.25);
                    forecast.bottleneck = "unmet_rivals".into();
                }
            }
        }
        result
    }

    fn forecast_science(
        g: &Game,
        pid: usize,
        yields: Yields,
        growth: YieldGrowth,
    ) -> VictoryEstimate {
        let player = &g.players[pid];
        let mut forecast = VictoryEstimate::new(
            VictoryTarget::Science,
            player.techs.len() as f64 / g.rules.techs.len().max(1) as f64,
            "research",
        );
        if player.science_projects.contains("exoplanet_expedition") {
            let distance =
                (g.science_victory_points_needed(pid) - g.science_victory_points(pid)).max(0.0);
            let speed = g.exoplanet_speed(pid);
            forecast.readiness = 0.9;
            forecast.committed = true;
            forecast.bottleneck = "expedition_speed".into();
            if speed > 0.0 {
                forecast.finish(
                    g.turn,
                    bent_turns(
                        g,
                        distance / speed * growth.flight_in_progress,
                        growth.science_bend,
                    ),
                    0.95,
                );
            }
            return forecast;
        }
        let Some(cid) = Self::science_drive_pick_launch_city_v2(g, pid) else {
            forecast.bottleneck = "launch_site".into();
            return forecast;
        };
        let city = &g.cities[&cid];
        let production = g.city_yields(cid).production;
        if production <= 0.0 || yields.science <= 0.0 {
            return forecast;
        }
        let science = yields.science;
        let origin = growth_origin(g);
        let grown = |flat: f64, delay: f64| grown_turns(flat, delay, growth.economy, origin);
        let pad = crate::name!("spaceport");
        let mut production_ready: f64 = 0.0;
        let mut research = ResearchOwed::read(g, pid);
        research.toward(crate::name!("rocketry"));
        if !Self::city_has_spaceport(g, cid) {
            let Some(pos) = city
                .queue
                .iter()
                .find_map(|item| match item {
                    Item::District { district, pos } if *district == pad => Some(*pos),
                    _ => None,
                })
                .or_else(|| g.district_sites(cid, pad).into_iter().next())
            else {
                return forecast;
            };
            let item = Item::District { district: pad, pos };
            let bank = if city.queue.first() == Some(&item) {
                city.production
            } else {
                0.0
            };
            let research = grown(research.total() / science, 0.0);
            production_ready = research
                + grown(
                    (g.item_cost_for_city(pid, cid, &item) - bank).max(0.0)
                        / (production * g.item_prod_mult(pid, cid, Some(&item))).max(0.1),
                    research,
                );
            forecast.preparation_turns = production_ready;
        }
        let mut research_ready: f64 = 0.0;
        for &name in g.rules.space_race() {
            if player.science_projects.contains(name) {
                forecast.committed = true;
                continue;
            }
            let Some(project) = g.rules.projects.get(name) else {
                return forecast;
            };
            let item = Item::Project {
                project: Name::new(name),
            };
            if let Some(tech) = project.tech {
                research.toward(tech);
            }
            let ready = grown(research.total() / science, 0.0);
            research_ready = research_ready.max(ready);
            let bank = if city.queue.first() == Some(&item) {
                forecast.committed = true;
                city.production
            } else {
                0.0
            };
            let build = (g.item_cost_for_city(pid, cid, &item) - bank).max(0.0)
                / (production * g.item_prod_mult(pid, cid, Some(&item))).max(0.1);
            let start = production_ready.max(ready);
            production_ready = start + grown(build, start);
        }
        forecast.bottleneck = if research_ready > production_ready * 0.55 {
            "research"
        } else {
            "launch_production"
        }
        .into();
        // No free future lasers. Existing production unlocks are options the
        // budget can fund; the central clock assumes the base flight speed.
        // A colony on Mars that ends the race has nowhere to fly.
        let flight = if g.rules.mars_in_parts() {
            0.0
        } else {
            g.science_victory_points_needed(pid)
        };
        forecast.finish(
            g.turn,
            bent_turns(
                g,
                production_ready + flight * growth.flight_unlaunched,
                growth.science_bend,
            ),
            0.6,
        );
        forecast.optimistic_finish_turn = Some(f64::from(g.turn) + production_ready + flight / 2.0);
        forecast
    }

    fn forecast_culture(
        g: &Game,
        pid: usize,
        _yields: Yields,
        growth: YieldGrowth,
    ) -> VictoryEstimate {
        let rivals = opponents(g, pid);
        let visitors = g.foreign_tourists(pid) as f64;
        let bar = rivals
            .iter()
            .map(|other| g.domestic_tourists(*other))
            .max()
            .unwrap_or(0) as f64
            + 1.0;
        let mut forecast = VictoryEstimate::new(
            VictoryTarget::Culture,
            visitors / bar.max(1.0),
            "tourism_sources",
        );
        if rivals.is_empty() {
            forecast.bottleneck = "foreign_access".into();
            return forecast;
        }
        let tourism = g.tourism_per_turn(pid).max(0.0);
        let religious = g.religious_tourism_per_turn(pid).clamp(0.0, tourism);
        let native_rate = rivals
            .iter()
            .map(|other| {
                (tourism - religious) * g.international_tourism_multiplier(pid, *other, false)
                    + religious * g.international_tourism_multiplier(pid, *other, true)
            })
            .sum::<f64>()
            / g.tourism_per_visitor().max(1.0);
        let rate = native_rate;
        if rate <= 0.0 {
            return forecast;
        }
        // Solve against EVERY defender's growing bar, not today's leader only.
        let mut eta: f64 = 0.0;
        for rival in rivals {
            let gap = g.domestic_tourists(rival) as f64 + 1.0 - visitors;
            if gap <= 0.0 {
                continue;
            }
            let growth = empire_yields(g, rival).culture.max(0.0) / 100.0;
            if rate <= growth {
                forecast.bottleneck = "tourism_growth".into();
                forecast.optimistic_finish_turn = Some(f64::from(g.turn) + gap / rate);
                return forecast;
            }
            eta = eta.max(gap / (rate - growth));
        }
        forecast.committed = visitors > 0.0;
        forecast.bottleneck = "tourism_multipliers".into();
        // The visitors and the bar they must clear rise on one curve, so the
        // gap closes on it too.
        let eta = grown_turns(eta, 0.0, growth.tourism, growth_origin(g));
        forecast.finish(g.turn, eta, 0.45);
        forecast
    }

    fn forecast_religion(
        g: &Game,
        pid: usize,
        yields: Yields,
        growth: YieldGrowth,
    ) -> VictoryEstimate {
        let mut forecast =
            VictoryEstimate::new(VictoryTarget::Religion, 0.0, "religion_foundation");
        let Some(faith) = g.players[pid].religion.as_deref() else {
            if g.religions_founded() >= g.max_religions() {
                forecast.bottleneck = "religion_unavailable".into();
            }
            return forecast;
        };
        forecast.committed = true;
        let rivals = opponents(g, pid);
        if rivals.is_empty() {
            forecast.bottleneck = "foreign_access".into();
            return forecast;
        }
        let mut missing_cities = 0usize;
        let mut weakest: f64 = 1.0;
        let mut farthest = 0i32;
        let own = g.player_city_ids(pid);
        for other in rivals.iter().copied().chain(std::iter::once(pid)) {
            if g.civ_follows_religion(other, faith) {
                continue;
            }
            let cities = g.player_city_ids(other);
            if cities.is_empty() {
                forecast.bottleneck = "unknown_conversion_targets".into();
                return forecast;
            }
            let majority = cities.len() / 2 + 1;
            let held = cities
                .iter()
                .filter(|cid| g.city_religion(&g.cities[cid]) == Some(faith))
                .count();
            weakest = weakest.min(held as f64 / majority as f64);
            missing_cities += majority.saturating_sub(held);
            for cid in cities {
                if let Some(distance) = own
                    .iter()
                    .map(|home| g.wdist(g.cities[home].pos, g.cities[&cid].pos))
                    .min()
                {
                    farthest = farthest.max(distance);
                }
            }
        }
        forecast.readiness = 0.25 + 0.75 * weakest;
        forecast.bottleneck = "conversion_holdouts".into();
        let charges: i32 = g
            .player_unit_ids(pid)
            .iter()
            .filter_map(|uid| {
                let unit = &g.units[uid];
                (unit.religion.as_deref() == Some(faith)
                    && g.rules.units[&unit.kind].religious_spread > 0.0)
                    .then_some(unit.charges)
            })
            .sum();
        // Two applications per missing majority city is a capacity estimate;
        // foreign pressure, defenses and access keep its confidence low.
        let needed_charges = (missing_cities as f64 * 2.0 - f64::from(charges.max(0))).max(0.0);
        let price = own
            .iter()
            .filter_map(|cid| {
                g.unit_purchase_cost(pid, *cid, "missionary", "faith")
                    .or_else(|| g.unit_purchase_cost(pid, *cid, "apostle", "faith"))
            })
            .min_by(f64::total_cmp);
        let Some(price) = price.or_else(|| (needed_charges == 0.0).then_some(0.0)) else {
            forecast.bottleneck = "religious_purchase_capacity".into();
            return forecast;
        };
        let funding = (needed_charges / 3.0 * price - g.players[pid].faith.max(0.0)).max(0.0);
        if funding > 0.0 && yields.faith <= 0.0 {
            forecast.bottleneck = "faith_income".into();
            return forecast;
        }
        forecast.preparation_turns = funding / yields.faith.max(1.0);
        forecast.finish(
            g.turn,
            (forecast.preparation_turns + f64::from(farthest) / 2.0 + missing_cities as f64 * 3.0)
                * growth.religious_scale,
            0.35,
        );
        forecast
    }

    fn forecast_diplomacy(g: &Game, pid: usize, growth: YieldGrowth) -> VictoryEstimate {
        let points = g.players[pid].dvp.max(0);
        let required = crate::game::DIPLOMATIC_VICTORY_POINTS;
        let mut forecast = VictoryEstimate::new(
            VictoryTarget::Diplomacy,
            points as f64 / required as f64,
            "diplomatic_point_sources",
        );
        let left = (required - points).max(0) as f64;
        if left == 0.0 {
            forecast.finish(g.turn, 0.0, 0.95);
            return forecast;
        }
        // With no observed pace, a published clock reads the points earned
        // so far as a power of the turn: Congress sessions, competitions
        // and wonders all pay more as the game goes on.
        if let Some(power) = growth.diplomacy_power.filter(|_| points > 0) {
            let turn = f64::from(g.turn.max(1));
            let share = points as f64 / required as f64;
            forecast.bottleneck = "congress_and_competitions".into();
            forecast.committed = points >= required / 2;
            forecast.finish(
                g.turn,
                turn * (libm::pow(1.0 / share, 1.0 / power) - 1.0),
                0.4,
            );
        }
        forecast
    }

    fn forecast_domination(g: &Game, pid: usize, growth: YieldGrowth) -> VictoryEstimate {
        let capitals: Vec<_> = g
            .cities
            .values()
            .filter(|city| city.is_capital && g.players[city.original_owner].is_major())
            .collect();
        let held = capitals
            .iter()
            .filter(|city| city.owner == pid || g.same_team(pid, city.owner))
            .count();
        let mut forecast = VictoryEstimate::new(
            VictoryTarget::Domination,
            held as f64 / capitals.len().max(1) as f64,
            "capital_access",
        );
        let required = g.players.iter().filter(|p| p.is_major() && p.alive).count();
        if capitals.len() < required {
            return forecast;
        }
        let own = g.player_city_ids(pid);
        if own.is_empty() {
            return forecast;
        }
        let mut travel = 0.0;
        let mut strongest: f64 = 0.0;
        let mut remaining = 0usize;
        for city in capitals
            .iter()
            .filter(|city| city.owner != pid && !g.same_team(pid, city.owner))
        {
            let Some(distance) = own
                .iter()
                .map(|home| g.wdist(g.cities[home].pos, city.pos))
                .min()
            else {
                continue;
            };
            travel += f64::from(distance) / 2.0;
            strongest = strongest.max(g.military_power(city.owner));
            remaining += 1;
        }
        let units = g.player_unit_ids(pid);
        let capture = units
            .iter()
            .any(|uid| g.rules.units[&g.units[uid].kind].is_melee_capable());
        let breach = units
            .iter()
            .any(|uid| g.rules.units[&g.units[uid].kind].siege);
        let walls = capitals
            .iter()
            .any(|city| city.owner != pid && g.city_can_strike(city));
        let ratio = g.military_power(pid) / strongest.max(1.0);
        forecast.committed = held > 1;
        if !capture || (walls && !breach) || ratio < 1.15 {
            forecast.bottleneck = if !capture {
                "capture_unit"
            } else if walls && !breach {
                "wall_damage"
            } else {
                "military_advantage"
            }
            .into();
            return forecast;
        }
        forecast.bottleneck = "capital_capture_and_hold".into();
        forecast.preparation_turns = travel;
        forecast.finish(
            g.turn,
            (travel + remaining as f64 * f64::from(g.standard_duration(20).max(5)))
                * growth.domination_scale,
            0.3,
        );
        forecast
    }

    fn forecast_score(g: &Game, pid: usize) -> VictoryEstimate {
        let own = g.team_score_rank_key(pid).0.max(0) as f64;
        let best = opponents(g, pid)
            .iter()
            .map(|other| g.team_score_rank_key(*other).0)
            .max()
            .unwrap_or(0)
            .max(1) as f64;
        let mut forecast = VictoryEstimate::new(
            VictoryTarget::Score,
            (own / best).min(1.0),
            "score_standing",
        );
        if own >= best {
            if let Some(clock) = finite_clock(g) {
                forecast.finish(g.turn, (clock - f64::from(g.turn)).max(0.0), 0.3);
                forecast.optimistic_finish_turn = Some(clock);
            }
        }
        forecast
    }

    /// The lane a decision serves: the assigned target's, else the posture.
    pub(super) fn decision_objective(&self, posture: GrandStrategy) -> GrandStrategy {
        self.victory_target.map_or(posture, VictoryTarget::strategy)
    }

    /// Near-term victory conversion can outweigh score at rollout endpoints.
    /// Low-confidence or distant estimates retain the economic evaluator.
    pub fn victory_finish_value(g: &Game, pid: usize, economic: f64) -> f64 {
        let view = g.player_decision_view(pid);
        let horizon = f64::from(g.standard_duration(80));
        let best = |seat| {
            Self::victory_forecasts(&view, seat)
                .into_iter()
                .filter(|estimate| {
                    estimate.confidence >= 0.6 && estimate.target != VictoryTarget::Score
                })
                .filter_map(|estimate| {
                    estimate
                        .finish_turn
                        .map(|finish| (finish, estimate.confidence))
                })
                .filter(|(finish, _)| *finish <= f64::from(g.turn) + horizon)
                .min_by(|a, b| a.0.total_cmp(&b.0))
        };
        let ours = best(pid);
        let rival = opponents(&view, pid)
            .into_iter()
            .filter_map(best)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let (race, confidence) = match (ours, rival) {
            (Some((ours, a)), Some((theirs, b))) => {
                ((0.5 + (theirs - ours) / horizon).clamp(0.0, 1.0), a.min(b))
            }
            (Some((_, confidence)), None) => (0.9, confidence),
            (None, Some((_, confidence))) => (0.05, confidence),
            (None, None) => return economic,
        };
        economic + 0.65 * confidence * (race - economic)
    }

    pub(super) fn record_portfolio_trace(&mut self, g: &Game, pid: usize, plan: &StrategicPlan) {
        // One memo for the whole sweep; see `Game::query_memo`.
        let _memo = g.query_memo();
        if !self.victory_planning {
            return;
        }
        {
            let focus = self.victory_focus(g, pid).strategy;
            let primary = self.active_victory_target(g).or_else(|| {
                VictoryTarget::ALL
                    .into_iter()
                    .find(|target| target.strategy() == focus)
            });
            let phase = if self.phase_specialization_active(g) {
                DevelopmentPhase::Buildup
            } else {
                DevelopmentPhase::Foundation
            };
            let report = &mut *self.portfolio;
            if primary != report.primary {
                report.primary_switches += u32::from(report.primary.is_some());
                report.committed_turn = None;
            }
            if primary.is_some()
                && phase != DevelopmentPhase::Foundation
                && report.committed_turn.is_none()
            {
                report.committed_turn = Some(g.turn);
                report.first_commitment_turn.get_or_insert(g.turn);
            }
            report.primary = primary;
            report.assigned_target = self.victory_target;
            report.phase = phase;
        }
        let report = &mut *self.portfolio;
        let changed = report.trace.last().is_none_or(|last| {
            last.phase != report.phase
                || last.primary != report.primary
                || last.posture != plan.strategy.as_str()
        });
        if !changed
            && report.trace.last().is_some_and(|last| {
                g.turn.saturating_sub(last.turn) < g.standard_duration(25).max(5)
            })
        {
            return;
        }
        let yields = empire_yields(g, pid);
        let mut allocation = ProductionAllocation::default();
        for cid in g.player_city_ids(pid) {
            let production = g.city_yields(cid).production.max(0.0);
            let Some(item) = g.cities[&cid].queue.first() else {
                allocation.idle += production;
                continue;
            };
            if report
                .primary
                .is_some_and(|target| Self::item_lane_affinity(g, item, target) > 0.0)
            {
                allocation.primary += production;
            } else {
                allocation.other += production;
                if matches!(item, Item::Unit { unit } if unit == "settler" || unit == "builder") {
                    allocation.settlers_and_builders += production;
                }
            }
        }
        let point = PortfolioTrace {
            turn: g.turn,
            posture: plan.strategy.as_str().into(),
            phase: report.phase,
            primary: report.primary,
            cities: g.player_city_ids(pid).len(),
            science: yields.science,
            culture: yields.culture,
            military: g.military_power(pid),
            gold: g.players[pid].gold,
            faith: g.players[pid].faith,
            science_projects: g.players[pid].science_projects.len(),
            visitors: g.foreign_tourists(pid),
            diplomatic_points: g.players[pid].dvp,
            production_allocation: Some(allocation),
            capitals: g
                .cities
                .values()
                .filter(|city| city.is_capital && city.owner == pid)
                .count(),
        };
        if report.trace.last().is_some_and(|last| last.turn == g.turn) {
            report.trace.pop();
        }
        report.trace.push(point);
        if report.trace.len() > TRACE_LIMIT {
            report.trace.remove(1);
            report.dropped_trace_points += 1;
        }
    }

    fn item_lane_affinity(g: &Game, item: &Item, target: VictoryTarget) -> f64 {
        if let Item::Unit { unit } | Item::Formation { unit, .. } = item {
            let spec = &g.rules.units[unit];
            return match target {
                VictoryTarget::Domination
                    if spec.strength > 0.0 && spec.religious_spread == 0.0 =>
                {
                    1.0
                }
                VictoryTarget::Religion if spec.religious_spread > 0.0 => 1.0,
                VictoryTarget::Culture if matches!(unit.as_str(), "naturalist" | "rock_band") => {
                    1.0
                }
                _ => 0.0,
            };
        }
        let family = match item {
            Item::District { district, .. } => Some(g.district_family(*district)),
            Item::Building { building } => g.rules.buildings[building]
                .district
                .map(|district| g.district_family(district)),
            Item::Project { project } => g.rules.projects[project]
                .district
                .map(|district| g.district_family(district)),
            _ => None,
        };
        match (target, family.as_deref()) {
            (VictoryTarget::Science, Some("campus" | "spaceport" | "industrial_zone"))
            | (VictoryTarget::Culture, Some("theater_square"))
            | (VictoryTarget::Religion, Some("holy_site"))
            | (VictoryTarget::Diplomacy, Some("diplomatic_quarter"))
            | (VictoryTarget::Domination, Some("encampment" | "aerodrome")) => 1.0,
            (VictoryTarget::Culture, Some("campus" | "holy_site"))
            | (VictoryTarget::Domination, Some("campus" | "industrial_zone")) => 0.4,
            _ => 0.0,
        }
    }
}

mod clock_model;
mod clock_probe;
mod last_turn;
mod learned_clock;

#[cfg(test)]
mod tests;
