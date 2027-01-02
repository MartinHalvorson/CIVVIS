//! `runaway-rival-denial`: track the 10-turn public Tourism-gap slope and Space
//! Race ETA to embargo closing rivals, buy emergency Culture buildings to hold
//! the domestic tourist threshold, and preposition Spies on active Spaceports.

use super::gold_and_cards::FALLBACK_DEFENDER_PRICE;
use super::{
    AdvancedAi, GrandStrategy, StrategicPlan, SPY_MISSION_ORDER_PATIENCE, SPY_TRAVEL_ORDER_PATIENCE,
};
use crate::game::{Action, City, DiplomaticDeal, Game, Item, QuickDeal, Spy, VictoryRaces};
use crate::name::Name;
use crate::think;
use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Rolling window (in turns) over which the public Tourism gap is measured.
const TOURISM_SLOPE_WINDOW: u32 = 10;
/// Minimum elapsed turns in the rolling window before projecting a slope ETA.
const TOURISM_SLOPE_MIN_ELAPSED: u32 = 4;
/// Minimum foreign tourists before a rival can be flagged as closing on Culture.
const CLOSING_TOURISM_MIN_FOREIGN: i64 = 3;
/// Culture progress share (%) that flags a rival immediately without waiting on slope.
const CLOSING_TOURISM_HIGH_SHARE: f64 = 75.0;
/// Culture progress share (%) from which a fast slope (`eta <= 22`) flags a spike.
const CLOSING_TOURISM_SPIKE_SHARE: f64 = 35.0;
/// Maximum projected turns to Culture victory for an early/midgame Tourism spike.
const CLOSING_TOURISM_MAX_ETA: u32 = 22;
/// Completed Space Race projects that unconditionally flag `closing_space`.
const CLOSING_SPACE_PROJECTS: usize = 2;
/// Maximum remaining Exoplanet flight ETA that flags `closing_space` from 1+ project.
const CLOSING_SPACE_MAX_FLIGHT_ETA: u32 = 25;
/// Minimum treasury required before emergency Culture building defense considers buying.
const CULTURE_DEFENSE_MIN_GOLD: f64 = 130.0;
/// Emergency Gold floor left untouched by emergency Culture building purchases.
const CULTURE_DEFENSE_EMERGENCY_RESERVE: f64 = 65.0;
/// Minimum City Loyalty required for an emergency Culture building purchase.
const CULTURE_DEFENSE_MIN_LOYALTY: f64 = 70.0;
/// Minimum City Center HP required for an emergency Culture building purchase.
const CULTURE_DEFENSE_MIN_CITY_HP: i32 = 165;

/// Public-scoreboard victory projection for one met living major rival.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RivalFinish {
    pub(crate) closing_tourism: bool,
    pub(crate) closing_space: bool,
    pub(crate) other_closing: bool,
    pub(crate) visitor_turns: Option<u32>,
    pub(crate) flight_turns: Option<u32>,
    pub(crate) domestic_bar: i64,
}

impl RivalFinish {
    /// Whether outgoing pacts, Open Borders, and luxury sales/swaps are embargoed.
    pub(crate) fn embargoed(self) -> bool {
        self.closing_tourism || self.closing_space
    }

    /// Whether the rival is closing on any victory condition.
    pub(crate) fn any_closing(self) -> bool {
        self.closing_tourism || self.closing_space || self.other_closing
    }
}

/// Per-rival rolling 10-turn history of `(turn, culture_target - foreign_tourists)`.
#[derive(Clone, Debug, Default)]
pub(crate) struct RunawayTrends {
    last_turn: Option<u32>,
    last_seat: Option<usize>,
    history: BTreeMap<usize, VecDeque<(u32, i64)>>,
}

/// Project turns until `gap` (`culture_target - foreign_tourists`) reaches zero
/// from a rolling 10-turn history of public scoreboard observations.
pub(crate) fn culture_eta(turn: u32, gap: i64, history: &mut VecDeque<(u32, i64)>) -> Option<u32> {
    while history
        .front()
        .is_some_and(|(t, _)| turn.saturating_sub(*t) > TOURISM_SLOPE_WINDOW)
    {
        history.pop_front();
    }
    if history.back().is_some_and(|(t, _)| *t == turn) {
        history.pop_back();
    }
    history.push_back((turn, gap));
    let (then, prior) = *history.front()?;
    let elapsed = turn.saturating_sub(then);
    if elapsed < TOURISM_SLOPE_MIN_ELAPSED || gap < 0 || prior <= gap {
        return None;
    }
    Some(((gap as f64 * elapsed as f64) / (prior - gap) as f64).ceil() as u32)
}

/// Classify one rival's public victory standing and rolling Tourism-gap ETA.
pub(crate) fn forecast(g: &Game, r: &VictoryRaces, estimate: Option<u32>) -> RivalFinish {
    let enabled = g.effective_victory_conditions();
    let flight_turns = (enabled.science
        && r.exoplanet_speed > 0.0
        && r.exoplanet_distance_target > 0.0)
        .then(|| {
            (((r.exoplanet_distance_target - r.exoplanet_distance).max(0.0)) / r.exoplanet_speed)
                .ceil() as u32
        });
    let closing_tourism = enabled.culture
        && r.foreign_tourists >= CLOSING_TOURISM_MIN_FOREIGN
        && (r.culture >= CLOSING_TOURISM_HIGH_SHARE
            || (r.culture >= CLOSING_TOURISM_SPIKE_SHARE
                && estimate.is_some_and(|eta| eta <= CLOSING_TOURISM_MAX_ETA)));
    let closing_space = enabled.science
        && (r.science_projects >= CLOSING_SPACE_PROJECTS
            || (r.science_projects >= 1
                && flight_turns.is_some_and(|eta| eta <= CLOSING_SPACE_MAX_FLIGHT_ETA)));
    let converts =
        enabled.religious && r.religious_target >= 3 && r.converted_civs + 1 >= r.religious_target;
    let other_closing = converts
        || (enabled.diplomatic && r.diplomatic >= 85.0)
        || (enabled.domination && r.domination >= 80.0);
    RivalFinish {
        closing_tourism,
        closing_space,
        other_closing,
        visitor_turns: estimate
            .filter(|_| enabled.culture && r.foreign_tourists >= CLOSING_TOURISM_MIN_FOREIGN),
        flight_turns,
        domestic_bar: r.culture_target.saturating_sub(1),
    }
}

impl RunawayTrends {
    /// Update the rolling 10-turn window for every met living major rival and
    /// return each rival's current [`RivalFinish`] forecast.
    ///
    /// Clears stored state cleanly on game turn 1, on any turn regression, or
    /// when a planner instance is reused for another seat ID.
    pub(crate) fn read(&mut self, g: &Game, pid: usize) -> BTreeMap<usize, RivalFinish> {
        if g.turn <= 1
            || self.last_turn.is_some_and(|prev| g.turn < prev)
            || self.last_seat.is_some_and(|prev| prev != pid)
        {
            self.history.clear();
        }
        self.last_turn = Some(g.turn);
        self.last_seat = Some(pid);
        self.history.retain(|&id, _| {
            id < g.players.len() && g.players[id].alive && g.players[id].is_major()
        });

        let mut table = BTreeMap::new();
        for p in g.players.iter().filter(|p| {
            p.id != pid
                && p.is_major()
                && p.alive
                && !g.shares_the_win(pid, p.id)
                && g.has_met(pid, p.id)
        }) {
            let r = g.victory_races(p.id, 0);
            let gap = r.culture_target - r.foreign_tourists;
            let estimate = culture_eta(g.turn, gap, self.history.entry(p.id).or_default());
            table.insert(p.id, forecast(g, &r, estimate));
        }
        table
    }
}

impl AdvancedAi {
    /// Whether `runaway-rival-denial` is active on this seat: armed, playing
    /// planning rules (never a frozen rival chair or legacy anchor), and a major.
    pub(crate) fn runaway_rival_denial_active(&self) -> bool {
        self.runaway_rival_denial
            && self.plays_planning_rules()
            && !self.base.minor
            && !self.base.barb
    }

    /// Record this turn's public Tourism-gap observations at turn entry.
    pub(crate) fn observe_runaway_rivals(&self, g: &Game, pid: usize) {
        if !self.runaway_rival_denial_active() {
            return;
        }
        let _ = self.runaway_rival_trends.borrow_mut().read(g, pid);
    }

    /// Current per-rival forecast table; empty when the gene is off or frozen.
    pub(crate) fn runaway_rival_table(&self, g: &Game, pid: usize) -> BTreeMap<usize, RivalFinish> {
        if !self.runaway_rival_denial_active() {
            return BTreeMap::new();
        }
        self.runaway_rival_trends.borrow_mut().read(g, pid)
    }

    /// Rivals subject to the outgoing diplomatic, Open-Borders, and luxury embargo.
    pub(crate) fn runaway_rival_embargo_seats(
        &self,
        table: &BTreeMap<usize, RivalFinish>,
    ) -> BTreeSet<usize> {
        if !self.runaway_rival_denial_active() {
            return BTreeSet::new();
        }
        table
            .iter()
            .filter(|(_, finish)| finish.embargoed())
            .map(|(&rival, _)| rival)
            .collect()
    }

    /// Whether an incoming deal from `deal.from` must be rejected to deny a
    /// `closing_tourism` rival Open Borders, Friendship, or an Alliance.
    pub(crate) fn runaway_rival_refuses_incoming_deal(
        &self,
        g: &Game,
        pid: usize,
        deal: &DiplomaticDeal,
    ) -> bool {
        if !self.runaway_rival_denial_active() {
            return false;
        }
        let grants_open_borders = deal.open_borders
            || deal
                .trade
                .as_ref()
                .is_some_and(|trade| trade.request.open_borders);
        if !grants_open_borders && !deal.friendship && deal.alliance.is_none() {
            return false;
        }
        self.runaway_rival_table(g, pid)
            .get(&deal.from)
            .is_some_and(|finish| finish.closing_tourism)
    }

    /// Whether outgoing Friendship or Alliance proposals to `rival` are blocked.
    pub(crate) fn runaway_rival_bars_pact(&self, g: &Game, pid: usize, rival: usize) -> bool {
        if !self.runaway_rival_denial_active() {
            return false;
        }
        self.runaway_rival_table(g, pid)
            .get(&rival)
            .is_some_and(|finish| finish.embargoed())
    }

    /// Whether a `QuickDeal` passes the outgoing Open-Borders and luxury embargo
    /// against `closing_tourism` and `closing_space` rivals.
    pub(crate) fn runaway_rival_deal_allowed(
        &self,
        g: &Game,
        objective: GrandStrategy,
        deal: &QuickDeal,
        table: &BTreeMap<usize, RivalFinish>,
    ) -> bool {
        if !self.runaway_rival_denial_active() {
            return true;
        }
        let Some(finish) = table.get(&deal.partner) else {
            return true;
        };
        if !finish.embargoed() {
            return true;
        }
        let outgoing_open_borders = deal.offer.open_borders
            || (deal.item == "open_borders" && deal.direction != "buy")
            || (objective != GrandStrategy::Culture && deal.item == "open_borders");
        if outgoing_open_borders {
            return false;
        }
        let outgoing_luxury = (deal.category == "luxury"
            && matches!(deal.direction.as_str(), "sell" | "swap"))
            || deal.offer.resources.keys().any(|res| {
                g.rules
                    .resources
                    .get(res.as_str())
                    .is_some_and(|spec| spec.class == "luxury")
            });
        !outgoing_luxury
    }

    /// Whether `deal` swaps a genuinely spare duplicate luxury of `pid`.
    pub(crate) fn is_spare_luxury_swap(g: &Game, pid: usize, deal: &QuickDeal) -> bool {
        deal.category == "luxury"
            && deal.direction == "swap"
            && deal.my_value > 0.0
            && !deal.offer.resources.is_empty()
            && deal
                .offer
                .resources
                .iter()
                .all(|(item, &count)| g.resource_access_count(pid, item) > count)
    }

    /// Compare two `QuickDeal` candidates: when `runaway-rival-denial` is off,
    /// preserves the exact stock `deal_objective` comparison. When active,
    /// prefers non-closing, lower-score partners for spare luxury swaps and
    /// tied luxury quotes.
    pub(crate) fn runaway_rival_compare_deals(
        &self,
        g: &Game,
        pid: usize,
        left: &QuickDeal,
        right: &QuickDeal,
        table: &BTreeMap<usize, RivalFinish>,
    ) -> Ordering {
        if !self.runaway_rival_denial_active() {
            return self
                .base
                .deal_objective(left)
                .total_cmp(&self.base.deal_objective(right));
        }
        let partner_closing = |partner: usize| {
            table
                .get(&partner)
                .is_some_and(|finish| finish.any_closing())
        };
        if Self::is_spare_luxury_swap(g, pid, left) && Self::is_spare_luxury_swap(g, pid, right) {
            return left
                .my_value
                .total_cmp(&right.my_value)
                .then_with(|| {
                    (!partner_closing(left.partner)).cmp(&(!partner_closing(right.partner)))
                })
                .then_with(|| g.score(right.partner).cmp(&g.score(left.partner)))
                .then_with(|| right.partner.cmp(&left.partner));
        }
        self.base
            .deal_objective(left)
            .total_cmp(&self.base.deal_objective(right))
            .then_with(|| {
                if left.category == "luxury" && right.category == "luxury" {
                    (!partner_closing(left.partner))
                        .cmp(&(!partner_closing(right.partner)))
                        .then_with(|| g.score(right.partner).cmp(&g.score(left.partner)))
                } else {
                    Ordering::Equal
                }
            })
    }

    /// Emergency domestic-tourist bar Gold defense (`protect_culture`):
    /// when a rival is `closing_tourism` and the seat's projected domestic
    /// tourist pool can hold or contest the domestic threshold (or slow a
    /// leader within `eta <= 22`), spend surplus Gold above a `65g` emergency
    /// reserve (lifted to the threatened-city defender floor whenever a city is
    /// threatened) to buy the highest Culture-per-Gold building in a safe city.
    pub(crate) fn runaway_rival_culture_defense_purchase(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.runaway_rival_denial_active() {
            return false;
        }
        let player = &g.players[pid];
        if player.gold < CULTURE_DEFENSE_MIN_GOLD || player.gold_per_turn < 0.0 {
            return false;
        }
        let table = self.runaway_rival_table(g, pid);
        if !table.values().any(|f| f.closing_tourism) {
            return false;
        }
        let own_domestic = g.domestic_tourists(pid);
        let own_culture = g.empire_reading(pid).culture.max(0.0);
        let can_hold_or_contest = table.iter().any(|(&rival, finish)| {
            if rival == pid || !finish.closing_tourism {
                return false;
            }
            let horizon = finish
                .visitor_turns
                .filter(|&eta| eta <= CLOSING_TOURISM_MAX_ETA)
                .map_or(TOURISM_SLOPE_WINDOW, |eta| eta.max(TOURISM_SLOPE_WINDOW))
                as f64;
            let reach = own_domestic + (own_culture * horizon / 100.0).ceil() as i64;
            finish.domestic_bar <= reach
        });
        if !can_hold_or_contest {
            return false;
        }

        let city_threatened = plan
            .threatened_city
            .and_then(|cid| g.cities.get(&cid))
            .is_some_and(|city| city.owner == pid)
            || g.player_city_ids(pid)
                .into_iter()
                .any(|cid| self.native_city_emergency_on(g, pid, cid));
        let emergency_reserve = if city_threatened {
            CULTURE_DEFENSE_EMERGENCY_RESERVE.max(
                self.emergency_defender_price(g, pid)
                    .unwrap_or_else(|| g.game_speed.scale(FALLBACK_DEFENDER_PRICE)),
            )
        } else {
            CULTURE_DEFENSE_EMERGENCY_RESERVE.max(self.threatened_city_gold_floor(g, pid, plan))
        };
        let available_gold = g.players[pid].gold - emergency_reserve;
        if available_gold <= 0.0 {
            return false;
        }

        let voidsingers = g.players[pid].secret_society.as_deref() == Some("voidsingers");
        let building_keys = [
            "broadcast_center",
            "art_museum",
            "amphitheater",
            if voidsingers {
                "old_god_obelisk"
            } else {
                "monument"
            },
        ];

        let mut best_score = 0.0;
        let mut best_choice: Option<(u32, Name, f64)> = None;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            let max_wall = g.city_max_wall_hp(city);
            let walls_healthy = max_wall <= 0 || city.wall_hp < 0 || city.wall_hp * 2 >= max_wall;
            if city.loyalty < CULTURE_DEFENSE_MIN_LOYALTY
                || city.hp < CULTURE_DEFENSE_MIN_CITY_HP
                || !walls_healthy
            {
                continue;
            }
            for key in building_keys {
                let Some((&building, spec)) = g.rules.buildings.get_key_value(key) else {
                    continue;
                };
                if spec.yields.culture <= 0.0
                    || g.purchase_is_blocked(cid, &Item::Building { building })
                {
                    continue;
                }
                let Some(cost) = g.building_purchase_cost(pid, cid, key, "gold") else {
                    continue;
                };
                if cost <= 0.0 || cost > available_gold + f64::EPSILON {
                    continue;
                }
                let score = spec.yields.culture / cost;
                if score > best_score {
                    best_score = score;
                    best_choice = Some((cid, building, cost));
                }
            }
        }

        let Some((city, building, cost)) = best_choice else {
            return false;
        };
        let action = Action::BuyBuilding {
            city,
            building,
            currency: "gold".to_string(),
        };
        if g.apply(pid, &action).is_err() {
            return false;
        }
        *g.players[pid]
            .counters
            .entry("runaway_culture_defense_buys".to_string())
            .or_insert(0) += 1;
        if self.journal().wants(crate::reasoning::Level::Decision) {
            let city_name = g.cities[&city].name.clone();
            think!(self.journal(), Economy, Decision,
                   "Buying {} in {city_name} to hold the domestic tourist bar", building.as_str();
                   "runaway-rival-denial: {cost:.0} Gold above a {emergency_reserve:.0} Gold emergency reserve");
        }
        true
    }

    /// Whether `city` has an explored, unpillaged Spaceport known to `pid`.
    fn city_has_known_active_spaceport(g: &Game, pid: usize, city: &City) -> bool {
        let explored = &g.players[pid].explored;
        city.districts.iter().any(|(district, position)| {
            g.district_family(*district) == "spaceport"
                && explored.contains(position)
                && g.map.get(*position).is_some_and(|tile| !tile.pillaged)
        })
    }

    /// Remaining Exoplanet flight turns for `r`, if an expedition is moving.
    fn space_flight_turns(r: &VictoryRaces) -> Option<u32> {
        (r.exoplanet_speed > 0.0 && r.exoplanet_distance_target > 0.0).then(|| {
            (((r.exoplanet_distance_target - r.exoplanet_distance).max(0.0)) / r.exoplanet_speed)
                .ceil() as u32
        })
    }

    /// Turns `spy` needs to travel to `dest` and establish abroad.
    fn spy_travel_and_establish_turns(g: &Game, spy: &Spy, dest: &City) -> u32 {
        let has_active_family = |family: Name| {
            dest.districts.iter().any(|(district, pos)| {
                g.district_family(*district) == family.as_str()
                    && g.map.get(*pos).is_some_and(|tile| !tile.pillaged)
            })
        };
        let way_in = [
            (crate::name!("aerodrome"), 1.0),
            (crate::name!("harbor"), 2.0),
            (crate::name!("commercial_hub"), 3.0),
        ]
        .into_iter()
        .find(|(family, _)| has_active_family(*family))
        .map_or(4.0, |(_, turns)| turns);
        let journey = g.game_speed.scale(way_in) as u32;
        if dest.owner == spy.owner {
            return journey.max(1);
        }
        let mut establish_less = g.spy_promotion_effect(spy, "spy_establish_time_pct");
        if g.players[spy.owner]
            .dedications
            .iter()
            .any(|d| d == "bodyguard_of_lies")
        {
            establish_less -= 100.0;
        }
        let raw_establish = (3.0 * (100.0 + establish_less.max(-100.0)) / 100.0).trunc();
        let settling = g.game_speed.scale(raw_establish) as u32;
        (journey + settling).max(1)
    }

    /// Priority score `science_projects * 100 + (100 - flight_turns)` for an
    /// active rival Spaceport, or `None` when `science_projects < 1` or when
    /// remaining `flight_turns` cannot cover `needed_turns`.
    pub(crate) fn spaceport_spy_priority(r: &VictoryRaces, needed_turns: u32) -> Option<i64> {
        if r.science_projects < 1 {
            return None;
        }
        let lead = if let Some(turns) = Self::space_flight_turns(r) {
            if turns <= needed_turns {
                return None;
            }
            (100_i64 - i64::from(turns)).clamp(0, 99)
        } else {
            0
        };
        Some((r.science_projects as i64) * 100 + lead)
    }

    /// Travel-aware Spaceport Spy prepositioning (`preposition`):
    /// - Keeps an already-posted Spy on an active rival Spaceport (running
    ///   `disrupt_rocketry` when offered, or stripping `AssignSpy` so downstream
    ///   passes do not shuttle it horizontally).
    /// - Dispatches idle Spies to known active rival Spaceports as soon as
    ///   `science_projects >= 1`, ranked by `science_projects * 100 + (100 - flight_turns)`.
    /// - Refuses futile reassignments when remaining `flight_turns` cannot
    ///   cover travel + `disrupt_rocketry` (and removes futile Spaceport
    ///   assignments from `legal`).
    pub(crate) fn runaway_rival_spy_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        spy_id: u32,
        current_city: Option<u32>,
        legal: &mut Vec<Action>,
    ) -> bool {
        if !self.runaway_rival_denial_active() || !g.effective_victory_conditions().science {
            return false;
        }
        let Some(spy_snapshot) = g.spies.get(&spy_id).cloned() else {
            return false;
        };
        let disrupt_turns = g
            .spy_mission_duration(&spy_snapshot, "disrupt_rocketry")
            .unwrap_or_else(|| g.standard_duration(8));

        // 1. Keep an already-posted Spy on an active rival Spaceport instead of
        // shuttling horizontally, as long as remaining flight turns still cover
        // `disrupt_rocketry`.
        if let Some(here_id) = current_city {
            if let Some(here) = g.cities.get(&here_id) {
                let rival = here.owner;
                if rival != pid
                    && g.players[rival].alive
                    && g.players[rival].is_major()
                    && !g.shares_the_win(pid, rival)
                    && g.has_met(pid, rival)
                    && Self::city_has_known_active_spaceport(g, pid, here)
                    && Self::spy_holding(g, pid, here_id) == Some(spy_id)
                {
                    let race = g.victory_races(rival, 0);
                    if Self::spaceport_spy_priority(&race, disrupt_turns).is_some() {
                        if let Some(disrupt) = legal
                            .iter()
                            .find(|action| {
                                matches!(
                                    action,
                                    Action::SpyMission { mission, .. } if mission == "disrupt_rocketry"
                                )
                            })
                            .cloned()
                        {
                            if g.apply(pid, &disrupt).is_ok() {
                                *g.players[pid]
                                    .counters
                                    .entry("runaway_denial_disrupts".to_string())
                                    .or_insert(0) += 1;
                                self.spy_orders_until.insert(
                                    spy_id,
                                    g.turn + g.standard_duration(SPY_MISSION_ORDER_PATIENCE),
                                );
                                return true;
                            }
                        }
                        // Hold the active Spaceport post for local preparation
                        // or the next disruption window; block horizontal shuttling.
                        legal.retain(|action| !matches!(action, Action::AssignSpy { .. }));
                        return false;
                    }
                }
            }
        }

        // 2. Strip futile Spaceport reassignments whose remaining flight clock
        // cannot cover travel + establish + `disrupt_rocketry`, then dispatch
        // idle Spies to the highest-priority viable rival Spaceport.
        struct SpaceportCandidate {
            key: (i64, i64, Reverse<u32>),
            city: u32,
            action: Action,
        }
        let mut best: Option<SpaceportCandidate> = None;
        let mut futile_cities = BTreeSet::new();
        for action in legal.iter() {
            let Action::AssignSpy { city: cid, .. } = action else {
                continue;
            };
            let Some(dest) = g.cities.get(cid) else {
                continue;
            };
            let rival = dest.owner;
            if rival == pid
                || !g.players[rival].alive
                || !g.players[rival].is_major()
                || g.shares_the_win(pid, rival)
                || !g.has_met(pid, rival)
                || !Self::city_has_known_active_spaceport(g, pid, dest)
            {
                continue;
            };
            let race = g.victory_races(rival, 0);
            if race.science_projects < 1 {
                continue;
            }
            let travel_turns = Self::spy_travel_and_establish_turns(g, &spy_snapshot, dest);
            let needed_turns = travel_turns + disrupt_turns;
            let Some(priority) = Self::spaceport_spy_priority(&race, needed_turns) else {
                futile_cities.insert(*cid);
                continue;
            };
            if Self::other_spy_of_ours_in(g, pid, spy_id, *cid) {
                continue;
            }
            let prod_scaled = (g.city_yields(*cid).production * 100.0).round() as i64;
            let key = (priority, prod_scaled, Reverse(*cid));
            if best.as_ref().is_none_or(|cand| key > cand.key) {
                best = Some(SpaceportCandidate {
                    key,
                    city: *cid,
                    action: action.clone(),
                });
            }
        }
        if !futile_cities.is_empty() {
            legal.retain(|action| {
                !matches!(action, Action::AssignSpy { city, .. } if futile_cities.contains(city))
            });
        }

        let Some(chosen) = best else {
            return false;
        };
        let target_cid = chosen.city;
        let assign_action = chosen.action;
        if g.apply(pid, &assign_action).is_ok() {
            *g.players[pid]
                .counters
                .entry("runaway_denial_spy_posts".to_string())
                .or_insert(0) += 1;
            self.spy_orders_until.insert(
                spy_id,
                g.turn + g.standard_duration(SPY_TRAVEL_ORDER_PATIENCE),
            );
            if self.journal().wants(crate::reasoning::Level::Decision) {
                let city_name = g.cities[&target_cid].name.clone();
                let civ_name = g.players[g.cities[&target_cid].owner].civ.clone();
                think!(self.journal(), Military, Decision,
                       "Prepositioning a Spy at {civ_name}'s Spaceport in {city_name}";
                       "runaway-rival-denial: active Spaceport with landed project and sufficient flight margin");
            }
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests;
