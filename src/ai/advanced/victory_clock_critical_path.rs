//! `victory-clock-critical-path`: coupled $-\Delta \hat{T}_{\text{finish}}$
//! critical-path DAG bottleneck scoring (`research_ready` vs
//! `production_ready` from `victory_portfolio`), scoped vanilla standing-Theater
//! `Amphitheater` / `Broadcast Center` civic and tourist shield unblock, and
//! conditional Culture-clock lane retention when `forecast_culture` outpaces
//! `forecast_science`.
//!
//! ## Why
//!
//! 1. **Display-only victory clocks never steered the production DAG.**
//!    `victory_portfolio.rs` models the coupled Space Race critical-path DAG
//!    (`research_ready` to `Offworld Mission` vs `production_ready` through the
//!    Spaceport and launch projects), yet explicitly left its output display-only
//!    (`victory_portfolio.rs:365`). When `production_ready` lags
//!    `research_ready` by 15–40 turns (`bottleneck == "launch_production"`),
//!    marginal repeatable `Campus Research Grants` carry $\Delta T_{\text{win}}
//!    \approx 0$ while `Industrial Zone` buildings, Power Plants, `Royal
//!    Society`, and `Industrial Zone Logistics` directly shorten the binding
//!    launch chain. Conversely, when `research_ready` is the binding leg,
//!    unfinished `Library` / `University` / `Research Lab` multipliers sit on
//!    the critical path.
//! 2. **Vanilla `-10,000` Great-Work veto starves standing Theater Squares.**
//!    On BBG (`uses_bbg()`), a non-Culture city that *already* holds a standing
//!    Theater Square may build a Tier-1 `Amphitheater` or `Broadcast Center`
//!    while `globalization` or `synthetic_technocracy` remains open
//!    (`advanced.rs:22657`); on vanilla rulesets that exact city was hard-vetoed
//!    at `-10,000`, even while racing for `Synthetic Technocracy` (+30% Project
//!    Production) or defending domestic tourists against an imminent rival
//!    Culture Victory.
//! 3. **Unconditional Culture-to-Science handover ignores winning Tourism clocks.**
//!    `deity_culture_lane_takes_science.rs` retargeted Culture seats even when
//!    an established Tourism lead (`forecast_culture` beating
//!    `forecast_science` by `>= 10` turns) already gave Culture the faster
//!    victory clock.
//!
//! Off by default (`Kind::OptIn`); every entry point returns immediately before
//! reading the board while off.

use super::*;

const RIVAL_CULTURE_THREAT_HORIZON_TURNS: f64 = 45.0;
const PROD_BOTTLENECK_MARGIN_TURNS: f64 = 10.0;
const RESEARCH_BOTTLENECK_MARGIN_TURNS: f64 = 8.0;
const CULTURE_CLOCK_LEAD_TURNS: f64 = 10.0;

/// Per-seat-turn O(1) cached critical-path snapshot so `production_value` never
/// re-walks the victory-portfolio DAG across cities and items.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct VictoryClockCache {
    turn: u32,
    pid: usize,
    tech_count: usize,
    city_count: usize,
    launch_cid: Option<u32>,
    research_ready_tenths: i32,
    production_ready_tenths: i32,
    rival_culture_threat: bool,
}

impl AdvancedAi {
    fn read_victory_clock_cache(&self, g: &Game, pid: usize) -> VictoryClockCache {
        let tech_count = g.players.get(pid).map_or(0, |p| p.techs.len());
        let city_count = g.player_city_ids(pid).len();
        if let Some(cached) = self.victory_clock_path_cache.get() {
            if cached.turn == g.turn
                && cached.pid == pid
                && cached.tech_count == tech_count
                && cached.city_count == city_count
            {
                return cached;
            }
        }
        let (launch_cid, research_ready, production_ready) =
            Self::science_critical_path_snapshot(g, pid)
                .map_or((None, 0.0, 0.0), |(cid, r, p)| (Some(cid), r, p));
        let rival_culture_threat = Self::fastest_rival_culture_eta(g, pid)
            .is_some_and(|eta| eta <= RIVAL_CULTURE_THREAT_HORIZON_TURNS);
        let fresh = VictoryClockCache {
            turn: g.turn,
            pid,
            tech_count,
            city_count,
            launch_cid,
            research_ready_tenths: (research_ready.clamp(0.0, 20_000.0) * 10.0).round() as i32,
            production_ready_tenths: (production_ready.clamp(0.0, 20_000.0) * 10.0).round() as i32,
            rival_culture_threat,
        };
        self.victory_clock_path_cache.set(Some(fresh));
        fresh
    }

    fn seat_races_science_dag(&self, g: &Game, pid: usize, plan: &StrategicPlan) -> bool {
        g.victory_conditions.science
            && (plan.strategy == GrandStrategy::Science
                || self.active_victory_target(g) == Some(VictoryTarget::Science)
                || self.raced_target() == Some(VictoryTarget::Science)
                || self.science_drive_active()
                || self.science_endgame_lane_committed(g, pid))
    }

    /// `victory-clock-critical-path`: adjust repeatable project valuation in
    /// `district_project_value` according to whether `production_ready` or
    /// `research_ready` is the binding leg of the Space Race critical-path DAG.
    pub(super) fn critical_path_project_adjustment(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        project: &str,
        plan: &StrategicPlan,
        threatened: bool,
    ) -> f64 {
        if !self.victory_clock_critical_path
            || threatened
            || !self.seat_races_science_dag(g, pid, plan)
        {
            return 0.0;
        }
        let snap = self.read_victory_clock_cache(g, pid);
        let Some(launch_cid) = snap.launch_cid else {
            return 0.0;
        };
        let research_ready = f64::from(snap.research_ready_tenths) / 10.0;
        let production_ready = f64::from(snap.production_ready_tenths) / 10.0;

        if production_ready > research_ready + PROD_BOTTLENECK_MARGIN_TURNS {
            let gap =
                (production_ready - research_ready - PROD_BOTTLENECK_MARGIN_TURNS).clamp(0.0, 30.0);
            let scale = 0.4 + 0.6 * (gap / 30.0);
            match project {
                "campus_research_grants" => -240.0 * scale,
                "industrial_zone_logistics" => {
                    let powers_pad = cid == launch_cid
                        && g.cities
                            .get(&launch_cid)
                            .is_some_and(|c| g.city_power_demand(c) > g.city_power_supply(c));
                    let engineer_open =
                        g.live_great_person_offer_blocker(pid, "engineer").is_none();
                    if powers_pad || engineer_open {
                        180.0 * scale
                    } else {
                        0.0
                    }
                }
                _ => 0.0,
            }
        } else {
            0.0
        }
    }

    /// `victory-clock-critical-path`: $-\Delta \hat{T}_{\text{finish}}$
    /// critical-path adjustment on positive `raw` item scores in
    /// `production_value_with_ctx`.
    pub(super) fn critical_path_production_adjustment(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
        plan: &StrategicPlan,
        threatened: bool,
    ) -> f64 {
        if !self.victory_clock_critical_path
            || threatened
            || !self.seat_races_science_dag(g, pid, plan)
        {
            return 0.0;
        }
        let snap = self.read_victory_clock_cache(g, pid);
        let Some(launch_cid) = snap.launch_cid else {
            return 0.0;
        };
        let research_ready = f64::from(snap.research_ready_tenths) / 10.0;
        let production_ready = f64::from(snap.production_ready_tenths) / 10.0;

        // 1. Launch-Production Critical Path (`production_ready > research_ready + 10`).
        if production_ready > research_ready + PROD_BOTTLENECK_MARGIN_TURNS {
            let gap =
                (production_ready - research_ready - PROD_BOTTLENECK_MARGIN_TURNS).clamp(0.0, 30.0);
            let scale = 0.4 + 0.6 * (gap / 30.0);
            let is_launch_city = cid == launch_cid;
            let near_launch_city = !is_launch_city
                && g.cities
                    .get(&cid)
                    .zip(g.cities.get(&launch_cid))
                    .is_some_and(|(here, pad)| g.wdist(here.pos, pad.pos) <= 6);
            return match item {
                Item::District { district, .. } => {
                    let fam = g.district_family(*district);
                    if is_launch_city && fam == "industrial_zone" {
                        260.0 * scale
                    } else if fam == "government_plaza" {
                        220.0 * scale
                    } else {
                        0.0
                    }
                }
                Item::Building { building } => match building.as_str() {
                    "royal_society" => 340.0 * scale,
                    "ancestral_hall"
                    | "audience_chamber"
                    | "warlords_throne"
                    | "foreign_ministry"
                    | "intelligence_agency"
                    | "grand_masters_chapel"
                        if g.players[pid].techs.contains(&crate::name!("chemistry"))
                            || g.players[pid].techs.contains(&crate::name!("rocketry")) =>
                    {
                        240.0 * scale
                    }
                    "workshop"
                    | "factory"
                    | "coal_power_plant"
                    | "oil_power_plant"
                    | "nuclear_power_plant"
                    | "hydroelectric_dam"
                        if is_launch_city =>
                    {
                        320.0 * scale
                    }
                    "factory" | "coal_power_plant" | "oil_power_plant" | "nuclear_power_plant"
                        if near_launch_city =>
                    {
                        170.0 * scale
                    }
                    _ => 0.0,
                },
                Item::Wonder { wonder, .. }
                    if is_launch_city && wonder.as_str() == "ruhr_valley" =>
                {
                    280.0 * scale
                }
                _ => 0.0,
            };
        }

        // 2. Research Critical Path (`research_ready > production_ready * 0.65 + 8`).
        let research_bar = production_ready * 0.65 + RESEARCH_BOTTLENECK_MARGIN_TURNS;
        if research_ready > research_bar {
            let gap = (research_ready - research_bar).clamp(0.0, 30.0);
            let scale = 0.4 + 0.6 * (gap / 30.0);
            return match item {
                Item::Building { building }
                    if matches!(building.as_str(), "library" | "university" | "research_lab") =>
                {
                    240.0 * scale
                }
                Item::Wonder { wonder, .. }
                    if matches!(
                        wonder.as_str(),
                        "oxford_university" | "amundsen_scott_research_station"
                    ) =>
                {
                    220.0 * scale
                }
                _ => 0.0,
            };
        }

        0.0
    }

    /// `victory-clock-critical-path`: allow a non-Culture city that *already*
    /// holds a standing `theater_square` (and is not threatened) to build a
    /// Tier-1 `Amphitheater` or `Broadcast Center` on vanilla rulesets while
    /// `globalization` / `synthetic_technocracy` remain unresearched OR a rival
    /// Culture Victory clock is within 45 turns (growing domestic tourists),
    /// keeping 290-Production Museums vetoed unless homeless Great Works exist.
    pub(super) fn vanilla_standing_theater_culture_allowed(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        building: Name,
        spec: &crate::rules::BuildingSpec,
        civic_tree_open: bool,
    ) -> bool {
        if !self.victory_clock_critical_path {
            return false;
        }
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if city.owner != pid
            || city.hp < CITY_MAX_HP
            || self.plan.as_ref().and_then(|p| p.threatened_city) == Some(cid)
            || !Self::city_holds_district_family(g, city, "theater_square")
        {
            return false;
        }
        let tier1_or_broadcast = (spec.requires.is_empty() && spec.requires_any.is_empty())
            || g.building_is_family(building, crate::name!("broadcast_center"));
        if !tier1_or_broadcast || spec.yields.culture <= 0.0 {
            return false;
        }
        if civic_tree_open {
            return true;
        }
        self.read_victory_clock_cache(g, pid).rival_culture_threat
    }

    /// `victory-clock-critical-path`: keep a Culture seat on Culture when its
    /// `forecast_culture` clock already beats `forecast_science` by at least
    /// [`CULTURE_CLOCK_LEAD_TURNS`] turns (or holds `>= 35%` visitor readiness
    /// when Science has no finish clock).
    pub(super) fn culture_clock_holds_deity_lane(&self, g: &Game, pid: usize) -> bool {
        if !self.victory_clock_critical_path || !g.victory_conditions.culture {
            return false;
        }
        let (cul_finish, cul_readiness, sci_finish) = Self::culture_vs_science_clocks(g, pid);
        if let Some(c_turn) = cul_finish {
            return sci_finish.is_none_or(|s_turn| c_turn + CULTURE_CLOCK_LEAD_TURNS <= s_turn);
        }
        cul_readiness >= 0.35 && sci_finish.is_none()
    }
}

#[cfg(test)]
mod tests;
