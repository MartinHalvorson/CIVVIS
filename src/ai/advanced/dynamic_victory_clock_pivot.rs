//! `dynamic-victory-clock-pivot`: hysteresis-confirmed multi-lane victory-clock
//! pivot and emergency domestic-tourist bar Gold building defense for unpinned
//! games with four or more living major players.
//!
//! Mirrors the fog-honest shrinking-gap tourist ETA tracker, two-review 5-turn
//! confirmation hysteresis, multi-lane finish comparison, crowded-Science
//! mid-game pivot to Culture or Religion, and peaceful domestic-bar Gold
//! building defense from `ffa` (`src/ffa/player/finish.rs` and
//! `src/ffa/player/races.rs`), scaled by `GameSpeed::turn_limit()`.

use super::*;
use crate::game::{EmpireReading, Item, VictoryRaces, DIPLOMATIC_VICTORY_POINTS};
use std::collections::{BTreeMap, VecDeque};

/// Sliding window (in turns) for the public tourist-gap slope.
const TOURISM_GAP_WINDOW: u32 = 10;
/// Minimum elapsed turns in the sliding window before projecting a slope ETA.
const TOURISM_GAP_MIN_ELAPSED: u32 = 4;
/// Review cadence (in turns) for non-urgent lane clock checks.
const REVIEW_STRIDE: u32 = 5;
/// Maximum turn gap across which a pending non-urgent proposal can confirm.
const CONFIRM_MAX_GAP: u32 = 10;
/// Extra margin (in turns) an alternative finish needs over a viable current route.
const SWITCH_MARGIN_TURNS: u32 = 6;
/// Rival finish horizon (in turns) within which a slower current route becomes urgent.
const LAST_CHANCE_DEADLINE: u32 = 15;
/// Minimum City Loyalty for an emergency Culture building purchase.
const DEFENSE_MIN_LOYALTY: f64 = 70.0;
/// Minimum City Center HP for an emergency Culture building purchase.
const DEFENSE_MIN_CITY_HP: i32 = 165;

/// Per-seat rolling public victory-clock tracker and confirmation state.
#[derive(Clone, Debug, Default)]
pub(crate) struct DynamicVictoryClockState {
    pub(crate) last_seen_turn: u32,
    pub(crate) last_seat: Option<usize>,
    pub(crate) trends: BTreeMap<usize, VecDeque<(u32, i64)>>,
    pub(crate) reviewed_turn: Option<u32>,
    pub(crate) pending: Option<(VictoryTarget, u32)>,
    pub(crate) faith_opening: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct Finish {
    tourism: bool,
    visitor_turns: Option<u32>,
    flight_turns: Option<u32>,
    domestic_bar: i64,
    soon: bool,
    closing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Route {
    target: VictoryTarget,
    turns: u32,
}

#[derive(Default)]
struct Field {
    known: usize,
    researchers: usize,
    cultural_rivals: usize,
    top_culture: f64,
}

fn culture_eta(turn: u32, gap: i64, history: &mut VecDeque<(u32, i64)>) -> Option<u32> {
    while history
        .front()
        .is_some_and(|(t, _)| turn.saturating_sub(*t) > TOURISM_GAP_WINDOW)
    {
        history.pop_front();
    }
    if history.back().is_some_and(|(t, _)| *t == turn) {
        history.pop_back();
    }
    history.push_back((turn, gap));
    let (then, prior) = *history.front()?;
    let elapsed = turn.saturating_sub(then);
    if elapsed < TOURISM_GAP_MIN_ELAPSED || gap < 0 || prior <= gap {
        return None;
    }
    Some(((gap as f64 * elapsed as f64) / (prior - gap) as f64).ceil() as u32)
}

fn forecast(g: &Game, r: &VictoryRaces, estimate: Option<u32>) -> Finish {
    let enabled = g.effective_victory_conditions();
    let tourism = enabled.culture
        && r.foreign_tourists >= 3
        && (r.culture >= 75.0 || r.culture >= 35.0 && estimate.is_some_and(|t| t <= 22));
    let space = enabled.science && r.science >= 65.0;
    let converts =
        enabled.religious && r.religious_target >= 3 && r.converted_civs + 1 >= r.religious_target;
    let closing = tourism
        || space
        || converts
        || enabled.diplomatic && r.diplomatic >= 85.0
        || enabled.domination && r.domination >= 80.0;
    let soon = tourism && (r.culture >= 90.0 || estimate.is_some_and(|t| t <= 9))
        || space
            && r.exoplanet_speed > 0.0
            && r.exoplanet_distance + 10.0 * r.exoplanet_speed >= r.exoplanet_distance_target
        || converts
        || enabled.diplomatic && r.diplomatic >= 95.0;
    Finish {
        tourism,
        visitor_turns: estimate.filter(|_| enabled.culture && r.foreign_tourists >= 3),
        flight_turns: (enabled.science
            && r.exoplanet_speed > 0.0
            && r.exoplanet_distance_target > 0.0)
            .then(|| {
                ((r.exoplanet_distance_target - r.exoplanet_distance).max(0.0) / r.exoplanet_speed)
                    .ceil() as u32
            }),
        domestic_bar: r.culture_target.saturating_sub(1),
        soon,
        closing,
    }
}

fn online_age(g: &Game) -> f64 {
    let clock = f64::from(g.game_speed.turn_limit().max(1));
    f64::from(g.turn) * 250.0 / clock
}

impl DynamicVictoryClockState {
    fn sync_game(&mut self, turn: u32, pid: usize) {
        if turn <= 1 || turn < self.last_seen_turn || self.last_seat.is_some_and(|prev| prev != pid)
        {
            self.trends.clear();
            self.reviewed_turn = None;
            self.pending = None;
            self.faith_opening = false;
        }
        self.last_seen_turn = turn;
        self.last_seat = Some(pid);
    }

    fn read_table(&mut self, g: &Game, pid: usize) -> BTreeMap<usize, Finish> {
        self.sync_game(g.turn, pid);
        self.trends.retain(|&id, _| {
            id < g.players.len() && g.players[id].alive && g.players[id].is_major()
        });
        let mut table = BTreeMap::new();
        for p in g
            .players
            .iter()
            .filter(|p| p.is_major() && p.alive && (p.id == pid || g.has_met(pid, p.id)))
        {
            let r = g.victory_races(p.id, 0);
            let estimate = culture_eta(
                g.turn,
                r.culture_target - r.foreign_tourists,
                self.trends.entry(p.id).or_default(),
            );
            table.insert(p.id, forecast(g, &r, estimate));
        }
        table
    }

    fn confirm(
        &mut self,
        turn: u32,
        proposal: Option<(VictoryTarget, bool)>,
    ) -> Option<VictoryTarget> {
        let pending = self.pending.take();
        let (target, urgent) = proposal?;
        if urgent {
            return Some(target);
        }
        let since = pending
            .filter(|&(t, start)| t == target && turn <= start + CONFIRM_MAX_GAP)
            .map_or(turn, |(_, start)| start);
        if (since + REVIEW_STRIDE..=since + CONFIRM_MAX_GAP).contains(&turn) {
            return Some(target);
        }
        self.pending = Some((target, since));
        None
    }
}

fn earlier(
    current: Option<VictoryTarget>,
    routes: &[Route],
    deadline: Option<u32>,
) -> Option<(VictoryTarget, bool)> {
    let best = routes
        .iter()
        .min_by_key(|r| (r.turns, Some(r.target) != current))?;
    if Some(best.target) == current || deadline.is_some_and(|t| best.turns >= t) {
        return None;
    }
    let staying = routes.iter().find(|r| Some(r.target) == current);
    let last_chance =
        deadline.is_some_and(|t| t <= LAST_CHANCE_DEADLINE && staying.is_none_or(|r| r.turns >= t));
    if !last_chance && staying.is_some_and(|r| r.turns <= best.turns + SWITCH_MARGIN_TURNS) {
        return None;
    }
    Some((best.target, best.turns <= 10 || last_chance))
}

impl Field {
    fn read(
        g: &Game,
        pid: usize,
        table: &BTreeMap<usize, Finish>,
        r: &VictoryRaces,
        own: &EmpireReading,
    ) -> Self {
        let mut field = Self::default();
        let age = online_age(g);
        for i in table
            .keys()
            .copied()
            .filter(|&i| i != pid && !g.shares_the_win(pid, i))
        {
            let Some(report) = g.yield_correction(i) else {
                continue;
            };
            let mut rate = g.player_yield_extras(i);
            for city in g.player_city_ids(i) {
                rate.add(g.city_yields(city));
            }
            rate.add(report);
            field.known += 1;
            field.top_culture = field.top_culture.max(rate.culture);
            if rate.culture >= rate.science && rate.culture >= 0.5 * age {
                field.cultural_rivals += 1;
            }
            if rate.science > 1.15 * own.science
                && g.observed_public_empire_stats
                    .get(&i)
                    .and_then(|s| s.techs)
                    .is_some_and(|t| t >= r.techs)
            {
                field.researchers += 1;
            }
        }
        field
    }

    fn favors_culture(&self, g: &Game, r: &VictoryRaces, own: &EmpireReading) -> bool {
        if r.domestic_tourists * 5 < r.rival_domestic * 4 {
            return false;
        }
        let clock = g.game_speed.turn_limit();
        let turn = g.turn;
        let age = online_age(g);
        let early_window = (20 * clock / 100..=26 * clock / 100).contains(&turn);
        let mid_window = (28 * clock / 100..=34 * clock / 100).contains(&turn);
        let opportunity = if early_window {
            self.cultural_rivals <= 1 && self.researchers >= 1
        } else if mid_window {
            self.researchers >= 2
        } else {
            false
        };
        if opportunity
            && self.known >= 5
            && own.production >= 1.8 * age
            && own.culture >= 0.35 * age
            && own.culture >= 0.8 * own.science.max(self.top_culture)
        {
            return true;
        }
        let advantage = own.culture >= 1.25 * own.science && r.domestic_tourists > r.rival_domestic;
        (self.researchers > 0 || advantage)
            && (self.cultural_rivals < 3 || own.culture >= 0.8 * self.top_culture)
            && turn >= 22 * clock / 100
            && own.culture >= own.science
            && own.culture >= 0.5 * age
    }
}

fn prophet_sites(g: &Game, pid: usize, city: u32) -> impl Iterator<Item = (Item, f64)> + '_ {
    let district = g.civ_district_variant(pid, "holy_site");
    let worked = g.city_citizen_plan(city);
    g.district_sites(city, district)
        .into_iter()
        .filter_map(move |pos| {
            let tile = &g.map.tiles[&pos];
            if tile.improvement.is_some()
                || tile.resource.is_some()
                || tile.owner_city != Some(city)
                || !g.player_can_see(pid, pos)
                || worked.worked_tiles.contains(&pos)
            {
                return None;
            }
            let faith = g.district_yields(district, pos).faith;
            (faith >= 3.0).then_some((Item::District { district, pos }, faith))
        })
}

fn open_faith(
    g: &Game,
    pid: usize,
    table: &BTreeMap<usize, Finish>,
    r: &VictoryRaces,
    own: &EmpireReading,
) -> bool {
    let age = online_age(g);
    if !g.effective_victory_conditions().religious
        || g.religions_founded() != 0
        || !g.great_person_class_earnable(pid, "prophet")
        || own.production < age
        || g.player_city_ids(pid).len() < 3
        || Field::read(g, pid, table, r, own).researchers == 0
    {
        return false;
    }
    let mut cities = 0;
    let mut best = 0.0_f64;
    for city in g.player_city_ids(pid) {
        let Some(yield_here) = prophet_sites(g, pid, city)
            .map(|(_, faith)| faith)
            .reduce(f64::max)
        else {
            continue;
        };
        cities += 1;
        best = best.max(yield_here);
        if own.faith >= 0.5 * own.science || cities >= 2 && best >= 4.0 {
            return true;
        }
    }
    false
}

fn can_spread(g: &Game, pid: usize, faith: f64) -> bool {
    let p = &g.players[pid];
    if let Some(religion) = p.religion.as_deref() {
        return g.civ_follows_religion(pid, religion)
            && g.player_city_ids(pid).iter().any(|&city| {
                g.unit_purchase_cost(pid, city, "missionary", "faith")
                    .is_some_and(|cost| cost <= 3.0 * faith)
            });
    }
    if p.prophet_pending {
        return true;
    }
    let clock = g.game_speed.turn_limit();
    if g.turn > 26 * clock / 100
        || !g.great_person_class_earnable(pid, "prophet")
        || g.religions_founded() + 2 > g.max_religions()
    {
        return false;
    }
    if g.great_person_points_per_turn(pid)
        .get("prophet")
        .is_some_and(|&rate| rate > 0.0)
    {
        return true;
    }
    for city in g.player_city_ids(pid) {
        let plans = g.district_adjacency_calculator(city);
        let Some(d) = plans.iter().find(|d| d.family == "holy_site") else {
            continue;
        };
        if d.sites.iter().any(|s| {
            s.yields.faith >= 3.0
                && g.can_produce(
                    pid,
                    city,
                    &Item::District {
                        district: d.district,
                        pos: s.pos,
                    },
                )
        }) {
            return true;
        }
    }
    false
}

fn invest(
    g: &Game,
    pid: usize,
    table: &BTreeMap<usize, Finish>,
    r: &VictoryRaces,
    own: &EmpireReading,
) -> Option<VictoryTarget> {
    let enabled = g.effective_victory_conditions();
    let age = online_age(g);
    if own.production < 1.5 * age {
        return None;
    }
    let field = Field::read(g, pid, table, r, own);
    if enabled.religious
        && field.researchers > 0
        && own.faith >= own.science
        && own.faith >= age * 0.4
        && can_spread(g, pid, own.faith)
    {
        return Some(VictoryTarget::Religion);
    }
    (enabled.culture && field.favors_culture(g, r, own)).then_some(VictoryTarget::Culture)
}

fn fallback(
    g: &Game,
    pid: usize,
    table: &BTreeMap<usize, Finish>,
    r: &VictoryRaces,
    own: &EmpireReading,
) -> Option<VictoryTarget> {
    let player = &g.players[pid];
    if player.prophet_pending {
        return None;
    }
    let clock = g.game_speed.turn_limit();
    if let Some(faith) = player.religion.as_deref() {
        let home = usize::from(g.civ_follows_religion(pid, faith));
        if g.turn < 28 * clock / 100 || r.converted_civs > home {
            return None;
        }
    } else if g
        .great_person_points_per_turn(pid)
        .get("prophet")
        .is_some_and(|&rate| rate > 0.0)
    {
        return None;
    }
    let enabled = g.effective_victory_conditions();
    let age = online_age(g);
    if enabled.culture
        && table.len() >= 4
        && own.production >= 1.5 * age
        && Field::read(g, pid, table, r, own).favors_culture(g, r, own)
    {
        return Some(VictoryTarget::Culture);
    }
    (player.religion.is_none() && enabled.science).then_some(VictoryTarget::Science)
}

fn congress(g: &Game, points: i64) -> Option<u32> {
    let left = DIPLOMATIC_VICTORY_POINTS.saturating_sub(points).max(0) as u32;
    if left > 6 {
        return None;
    }
    let interval = g.standard_duration(30);
    let first = g
        .congress
        .as_ref()
        .map_or(interval, |c| c.closes.saturating_sub(g.turn));
    Some(first + left.div_ceil(2).saturating_sub(1) * interval)
}

fn leads(g: &Game, pid: usize) -> bool {
    let own_score = g.score(pid);
    g.players
        .iter()
        .filter(|p| p.id != pid && p.alive && p.is_major())
        .all(|p| g.has_met(pid, p.id) && g.score(p.id) < own_score)
}

fn routes(g: &Game, pid: usize, own: &Finish, limit: Option<u32>, r: &VictoryRaces) -> Vec<Route> {
    use VictoryTarget::{Culture, Diplomacy, Domination, Religion, Science, Score};
    let enabled = g.effective_victory_conditions();
    let max_route_turns = 26 * g.game_speed.turn_limit() / 100;
    let mut choices = Vec::new();
    for e in AdvancedAi::victory_forecasts(g, pid) {
        if !enabled.is_enabled(e.target.as_str()) {
            continue;
        }
        let eta = e
            .finish_turn
            .map(|t| (t - f64::from(g.turn)).max(0.0).ceil() as u32);
        let turns = match e.target {
            Science => own.flight_turns.or(eta),
            Culture if r.culture >= 20.0 && g.tourism_per_turn(pid) > 0.0 => own
                .visitor_turns
                .map(|t| eta.map_or(t, |model| model.max(t))),
            Religion if r.converted_civs >= 2 && g.players[pid].religion.is_some() => {
                eta.map(|t| t + t / 3)
            }
            Domination if e.committed => eta.map(|t| t + t / 3),
            Diplomacy => congress(g, r.diplomatic_points),
            Score if limit.is_some_and(|t| t <= 10) && leads(g, pid) => limit,
            _ => None,
        };
        if let Some(turns) = turns.filter(|&turns| {
            turns <= max_route_turns && limit.is_none_or(|t| turns < t || e.target == Score)
        }) {
            choices.push(Route {
                target: e.target,
                turns,
            });
        }
    }
    choices
}

impl AdvancedAi {
    /// Strict eligibility gate for `dynamic-victory-clock-pivot`.
    pub(crate) fn dynamic_victory_clock_pivot_eligible(&self, g: &Game, pid: usize) -> bool {
        if !self.dynamic_victory_clock_pivot
            || self.rival_rules_frozen
            || self.base.minor
            || self.base.barb
            || pid >= g.players.len()
            || !g.players[pid].alive
            || !g.players[pid].is_major()
            || self.keeps_its_assignment
            || super::battle_planner::mirrored_board(g, pid)
            || self.forced_target_player.is_some()
            || self.plays_industry_first
            || self.conquers_to_the_end()
            || self.plays_for_points
        {
            return false;
        }
        g.players.iter().filter(|p| p.is_major() && p.alive).count() >= 4
    }

    /// Hook 1: update public victory-clock trends and evaluate a confirmed lane pivot.
    pub(crate) fn review_dynamic_victory_clock_pivot(&mut self, g: &Game, pid: usize) {
        if self.forced_target_player.is_some() {
            self.dynamic_victory_clock.pending = None;
            self.dynamic_victory_clock.faith_opening = false;
            return;
        }
        if !self.dynamic_victory_clock_pivot_eligible(g, pid) {
            return;
        }
        let table = self.dynamic_victory_clock.read_table(g, pid);
        let Some(&own_finish) = table.get(&pid) else {
            return;
        };
        let clock = g.game_speed.turn_limit();
        let limit = g.turn_limit().map(|t| t.saturating_sub(g.turn));
        let urgent = table.values().any(|f| f.soon) || limit.is_some_and(|t| t <= 10);
        if self.dynamic_victory_clock.reviewed_turn == Some(g.turn)
            || (!urgent && (g.turn < clock / 10 || !g.turn.is_multiple_of(REVIEW_STRIDE)))
        {
            return;
        }
        self.dynamic_victory_clock.reviewed_turn = Some(g.turn);
        let _memo = g.query_memo();
        let deadline = table
            .iter()
            .filter(|(&i, _)| i != pid && !g.shares_the_win(pid, i))
            .filter_map(|(_, f)| {
                f.flight_turns
                    .into_iter()
                    .chain(f.visitor_turns.filter(|_| f.tourism))
                    .min()
            })
            .min();
        let current = self.victory_target;
        self.dynamic_victory_clock.faith_opening &= current == Some(VictoryTarget::Religion);
        let r = g.victory_races(pid, 0);
        let open_routes = if urgent || g.turn >= 16 * clock / 100 {
            routes(g, pid, &own_finish, limit, &r)
        } else {
            Vec::new()
        };
        let proposal = if !open_routes.is_empty() {
            earlier(current, &open_routes, deadline)
        } else if (clock / 10..=34 * clock / 100).contains(&g.turn)
            && !g.at_war_with_a_major(pid)
            && !table.values().any(|f| f.closing)
            && limit.is_none_or(|t| t > 26 * clock / 100)
        {
            let target = match current {
                Some(VictoryTarget::Science) if table.len() >= 4 => {
                    let own_reading = g.empire_reading(pid);
                    if g.turn <= 16 * clock / 100 && open_faith(g, pid, &table, &r, &own_reading) {
                        Some(VictoryTarget::Religion)
                    } else if g.turn >= 16 * clock / 100 {
                        invest(g, pid, &table, &r, &own_reading)
                    } else {
                        None
                    }
                }
                Some(VictoryTarget::Religion)
                    if self.dynamic_victory_clock.faith_opening && g.turn >= 22 * clock / 100 =>
                {
                    fallback(g, pid, &table, &r, &g.empire_reading(pid))
                }
                _ => None,
            };
            target.map(|target| (target, false))
        } else {
            None
        };
        let was_urgent = proposal.is_some_and(|(_, u)| u);
        if let Some(target) = self.dynamic_victory_clock.confirm(g.turn, proposal) {
            let from = current.map_or("untargeted", VictoryTarget::as_str);
            self.dynamic_victory_clock.faith_opening =
                target == VictoryTarget::Religion && g.turn <= 16 * clock / 100;
            self.chose_its_lane = false;
            think!(
                self.journal(),
                Strategy,
                Strategy,
                "Pivoting victory clock from {from} to {}",
                target.as_str();
                "dynamic-victory-clock-pivot: turn {} (urgent={}, rival deadline={:?})",
                g.turn,
                was_urgent,
                deadline
            );
            self.retarget(target);
        }
    }

    /// Peaceful purchase-phase wrapper calling [`Self::defend_tourism_bar_with_gold`]
    /// only when no city is threatened.
    pub(super) fn buy_tourism_bar_defense(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if plan.threatened_city.is_some() || g.at_war_with_a_major(pid) {
            return false;
        }
        self.defend_tourism_bar_with_gold(g, pid)
    }

    /// Hook 2: buy the highest Culture-per-Gold legal building in a healthy city
    /// when a met rival is closing on a Culture victory and the domestic tourist
    /// bar lies within ten turns of Culture output, keeping mobilization and
    /// military upgrade reserves untouched.
    pub(crate) fn defend_tourism_bar_with_gold(&mut self, g: &mut Game, pid: usize) -> bool {
        if !self.dynamic_victory_clock_pivot_eligible(g, pid)
            || !g.effective_victory_conditions().culture
            || g.at_war_with_a_major(pid)
            || self
                .plan
                .as_ref()
                .is_some_and(|plan| plan.threatened_city.is_some())
        {
            return false;
        }
        let mobilization = g.game_speed.scale(130.0);
        let min_gold = g.game_speed.scale(260.0);
        let reserve = self.purchase_upkeep_floor(g, pid, mobilization)
            + self.watched_capital_defender_reserve(g, pid);
        let p = &g.players[pid];
        if p.gold < min_gold.max(reserve) || p.gold_per_turn < 0.0 {
            return false;
        }
        let budget = p.gold - reserve;
        if budget <= 0.0 {
            return false;
        }
        let table = self.dynamic_victory_clock.read_table(g, pid);
        let reach = g.domestic_tourists(pid)
            + (g.empire_reading(pid).culture.max(0.0) * 10.0 / 100.0).ceil() as i64;
        if !table.iter().any(|(&i, f)| {
            i != pid && !g.shares_the_win(pid, i) && f.tourism && f.domestic_bar <= reach
        }) {
            return false;
        }
        let mut best_score = 0.0_f64;
        let mut best_choice: Option<(u32, Name, f64)> = None;
        for id in g.player_city_ids(pid) {
            let c = &g.cities[&id];
            if c.loyalty < DEFENSE_MIN_LOYALTY || c.hp < DEFENSE_MIN_CITY_HP {
                continue;
            }
            for key in ["broadcast_center", "art_museum", "amphitheater", "monument"] {
                let Some((&building, spec)) = g.rules.buildings.get_key_value(key) else {
                    continue;
                };
                if spec.yields.culture <= 0.0
                    || g.purchase_is_blocked(id, &Item::Building { building })
                {
                    continue;
                }
                let Some(cost) = g.building_purchase_cost(pid, id, key, "gold") else {
                    continue;
                };
                if !cost.is_finite() || cost <= 0.0 || cost > budget + 1e-9 {
                    continue;
                }
                let score = spec.yields.culture / cost;
                if score > best_score {
                    best_score = score;
                    best_choice = Some((id, building, cost));
                }
            }
        }
        let Some((city, building, cost)) = best_choice else {
            return false;
        };
        let bank = g.players[pid].gold;
        if g.apply(
            pid,
            &Action::BuyBuilding {
                city,
                building,
                currency: "gold".to_string(),
            },
        )
        .is_err()
        {
            return false;
        }
        think!(
            self.journal(),
            Economy,
            Decision,
            "{} buys {} to hold the domestic tourist bar",
            g.cities[&city].name,
            building.as_str();
            "dynamic-victory-clock-pivot: {cost:.0} of {bank:.0} Gold spent above a {reserve:.0} Gold reserve"
        );
        true
    }
}

#[cfg(test)]
mod tests;
