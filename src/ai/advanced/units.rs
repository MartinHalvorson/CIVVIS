//! The unit turn: how `AdvancedAi` moves each of its units.
//!
//! `advanced_units` walks the empire's units each turn and applies their
//! intents (`apply_unit_intents`, `advance_unit_serial`). The kills on offer
//! come first (`prioritize_immediate_kills`, `immediate_kill_value`,
//! `air_strike_value`). Then most land and naval units go through
//! `advanced_military_step_with_decline` (`units/military_turn.rs`), the
//! per-unit step, which strikes through `units/strike_in_reach.rs`. Religious
//! units go through `advanced_religious_step` (missionaries,
//! `condemn_step`), Traders through `advanced_trader_step`, and explorers
//! through `explorer_turn`/`naval_explorer`.
//!
//! Methods the rest of the controller calls are `pub(super)`.

use super::last_orders::OrderStep;
use super::*;

mod capital_column;
mod military_turn;
mod native_frontier_prewar;
mod native_holdout_missionary;
mod native_prewar_capital_posts;
mod native_wartime_trade;
mod strike_in_reach;
use crate::shared_sort::SharedSort;
use native_wartime_trade::TraderDeparture;

#[path = "coastal_capital_garrison.rs"]
mod coastal_capital_garrison;
mod native_apostle_foothold;
#[path = "war_pillage.rs"]
mod war_pillage;

impl AdvancedAi {
    pub(super) fn guard_is_bound_to_any_settler(&self, guard: u32) -> bool {
        self.settler_guards
            .values()
            .chain(self.settler_sea_guards.values())
            .any(|bound| *bound == guard)
    }

    pub(super) fn advanced_trader_step(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        strategy: GrandStrategy,
    ) -> bool {
        let current = g.units[&uid].pos;
        let origin = g.city_at(current).filter(|cid| g.cities[cid].owner == pid);
        // The native simulation lets a Trader walk to its origin, while the
        // live bridge may expose that walk as several host turns. A nearby
        // camp/raider makes the exposed path a bad trade: return to a friendly
        // city before searching for a route. Starting from the city itself is
        // still allowed because route creation is immediate there.
        // The danger result only affects an exposed Trader. A Trader already
        // in its origin starts a route below regardless, so do not scan every
        // city's camps and the world's units to compute an unused answer.
        if origin.is_none()
            && self.base.barbarian_tactics_enabled()
            && (self.base.barbarian_trade_risk_for_controller(g, pid)
                || g.player_city_ids(pid).into_iter().any(|city| {
                    self.base
                        .barbarian_threat_pressure_for_controller(g, pid, city)
                        != 0
                }))
        {
            let target = g
                .cities
                .values()
                .filter(|city| city.owner == pid)
                .min_by_key(|city| (g.wdist(current, city.pos), city.id))
                .map(|city| city.pos);
            if let Some(target) = target {
                return self.base.step_toward(g, pid, uid, target);
            }
        }
        // `statue-city-starts-the-routes`: transfer to the city building the
        // wonder when a route from there is worth more. The live bridge asks
        // `native_wonder_trade_origin` instead. `None` with the gene off. See
        // `advanced/statue_city_starts_the_routes.rs`.
        if let Some(city) = origin.and_then(|from| {
            self.trader_transfers_to_the_wonder(g, pid, uid, from, strategy)
                .or_else(|| {
                    self.trader_transfers_to_spaceport_or_wonder(g, pid, uid, from, strategy)
                })
                .or_else(|| self.trader_transfers_for_culture_market(g, pid, uid, from, strategy))
                // At a league table of ten, to the city whose best route is worth more. See
                // `advanced/league_hub.rs`.
                .or_else(|| self.trader_transfers_to_a_better_start(g, pid, uid, from, strategy))
        }) {
            if g.apply(pid, &Action::TransferTrader { unit: uid, city })
                .is_ok()
            {
                return true;
            }
        }
        if let Some(origin) = origin {
            // `culture-routes-reach-every-rival`: a rival without a route of
            // ours first. `None` while the gene is off. See
            // `advanced/culture_routes.rs`.
            match self.trader_departure_destination(g, pid, origin, strategy) {
                TraderDeparture::To(city) => {
                    return g
                        .apply(pid, &Action::TradeRoute { unit: uid, city })
                        .is_ok();
                }
                TraderDeparture::HoldInCity => return false,
                TraderDeparture::NoRoute => {}
            }
        }
        let Some((_, origin)) = self.best_trade_route_origin(g, pid, current, strategy) else {
            return false;
        };
        self.base.step_toward(g, pid, uid, g.cities[&origin].pos)
    }

    /// Start a route for the non-walking Trader representation used by the
    /// Civilization VI live bridge.
    ///
    /// Firaxis exports an idle Trader with zero normal movement, while CIVVIS's
    /// native simulation gives it walking movement until it reaches an origin.
    /// Keep that adaptation out of [`Self::advance_unit_serial`]: the latter is
    /// the tournament agent's historical path.  The bridge calls this only for
    /// an externally-normalized, stationary Trader after its ordinary turn.
    fn start_zero_movement_trader_route(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        strategy: GrandStrategy,
    ) -> bool {
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        if unit.owner != pid || unit.kind != "trader" || unit.moves_left > 0.0 {
            return false;
        }
        // A purchase forecast has zero movement too, but cannot start a
        // route or consume its slot before the host gives the Trader an ID.
        if pid == crate::game::MIRRORED_SEAT
            && !g.host_observed.is_empty()
            && g.host_unit_facts
                .get(&uid)
                .and_then(|u| u.civ6_id)
                .is_none()
        {
            return false;
        }
        let current = unit.pos;
        let Some(origin) = g.city_at(current).filter(|cid| g.cities[cid].owner == pid) else {
            return false;
        };
        let TraderDeparture::To(city) = self.trader_departure_destination(g, pid, origin, strategy)
        else {
            return false;
        };
        g.apply(pid, &Action::TradeRoute { unit: uid, city })
            .is_ok()
    }

    pub(super) fn advanced_missionary_step(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        offensive: bool,
    ) -> bool {
        // A non-founder can still buy a Missionary of a purchase city's
        // adopted majority faith to repel a competing conversion. That unit
        // has no player-owned religion to read, so its own faith is the
        // authority for both its defensive target and its Spread action.
        // `missionary_evades_raiders`: a spreader inside a visible raider's
        // reach leaves it before anything else, the heal included — a
        // condemned unit heals nothing.
        if let Some(acted) = self.religious_unit_evades_raiders(g, pid, uid) {
            return acted;
        }
        // `charge-spent-at-the-gate`: the owed city it stands beside comes
        // before every other errand. False off.
        if self.spends_its_charge_at_the_gate(g, pid, uid, offensive) {
            return true;
        }
        // `spreader-steps-out-of-the-apostle`: out of a rival Apostle's reach
        // before the heal, too — a unit killed in a fight heals nothing.
        if let Some(acted) = self.religious_unit_evades_apostles(g, pid, uid) {
            return acted;
        }
        // `corps-comes-home-alive`: a wounded unit walks to a Holy Site of
        // ours and heals there. See `advanced/apostle_army.rs`.
        if let Some(acted) = self.wounded_preacher_goes_home(g, pid, uid) {
            return acted;
        }
        self.spreader_errand(g, pid, uid, offensive)
    }

    /// [`Self::advanced_missionary_step`] for a unit that has just asked, on
    /// this very board, whether it flees, spreads at the gate or goes home:
    /// every one of those would say no again.
    fn spreader_errand(&self, g: &mut Game, pid: usize, uid: u32, offensive: bool) -> bool {
        if offensive {
            if let Some(acted) = self.reinforce_fragile_majority_before_scout(g, pid, uid) {
                return acted;
            }
            // Apostles have already checked after adjacent combat. A scout
            // can take the deciding city before it leaves to chart the map.
            let unit = &g.units[&uid];
            if unit.kind == "missionary"
                && unit.charges == 1
                && self.take_adjacent_holdout_flip(g, pid, uid, offensive)
            {
                return true;
            }
        }
        // `last-charge-joins-the-army`: the kept charge hunts or scouts and
        // never reaches the spread below.
        if let Some(acted) = self
            .army_apostle_step(g, pid, uid)
            .or_else(|| self.scout_missionary_step(g, pid, uid))
        {
            return acted;
        }
        let Some(religion) = g.units[&uid]
            .religion
            .clone()
            .or_else(|| g.players[pid].religion.clone())
        else {
            return false;
        };
        // Recheck an adopted defender every turn. A founder with a surviving
        // faith keeps its usual guard. An extinct founder can use the same
        // safe Missionary it was allowed to buy, strictly at home.
        let veto = self.religious_veto_engaged(g, pid);
        let counterweight = veto.as_ref().filter(|_| {
            g.players[pid].religion.as_deref() != Some(religion.as_str())
                && self.veto_counterweight_enabled(g)
                && self.counterweight_faithless(g, pid)
        });
        if counterweight.is_none() && self.founder_holds_a_foreign_spreader(g, pid, &religion) {
            think!(self.journal(), Faith, Decision,
                "Holding a {} spreader", religion;
                "founder-spreads-only-its-faith: a foreign charge would convert cities away from the founded religion");
            return false;
        }
        let allowed = match counterweight {
            Some(threat) => {
                religion != threat.religion && self.counterfaith_is_safe(g, pid, &religion)
            }
            None => self.adopted_faith_spread_allowed(g, pid, &religion),
        };
        if !allowed {
            think!(self.journal(), Faith, Decision,
                "Holding an adopted {} spreader", religion;
                "this faith threatens a Religious Victory or has too few holdouts for a safe counterweight");
            return false;
        }
        let offensive = offensive && counterweight.is_none();
        if self.founder_opens_second_recruitment_source(g, pid, uid, &religion) {
            return true;
        }
        // See `holy_city_guard_step` (`founder-holds-the-holy-city`): the
        // guarded Holy City takes the spreader before any other target.
        if let Some(acted) = self.holy_city_guard_step(g, pid, uid, &religion) {
            return acted;
        }
        if self.founder_reopens_lost_holy_city(g, pid, uid, &religion) {
            return true;
        }
        if offensive && self.reinforce_fragile_foreign_majority(g, pid, uid, &religion) {
            return true;
        }
        if offensive && self.convert_before_scouting(g, pid, uid, &religion) {
            return true;
        }
        // `religion-seat-seeks-the-unseen-rival`: one spreader for each met
        // rival with no city on our map looks for it. False off. See
        // `advanced/religion_seat_seeks_the_unseen_rival.rs`.
        if self.religion_seat_seeker_step(g, pid, uid, &religion, offensive) {
            return true;
        }
        // `religion-seat-charts-the-rivals`: the corps' scout charts an
        // under-charted rival while the rest work. False off.
        if self.religion_seat_scout_charts(g, pid, uid, &religion, offensive) {
            return true;
        }
        let current = g.units[&uid].pos;
        let recovery = self.counterfaith_recruitment_targets(g, pid, &religion);
        // A defensive spreader only sees its own cities. No foreign pressure
        // score can reach that target list.
        let pressure_plan = if offensive {
            self.religion_seat_pressure_plan(g, pid, uid, &religion)
        } else {
            BTreeMap::new()
        };
        let waits = if offensive {
            self.exp_rivals_that_wait(g, pid, &religion)
        } else {
            Vec::new()
        };
        let may_target = self.religion_targets(g, pid, &religion);
        let mut targets: Vec<(bool, i32, std::cmp::Reverse<u32>, Pos)> = g
            .cities
            .values()
            .filter(|city| {
                Self::city_needs_religious_support(g, pid, city, &religion)
                    || (offensive
                        && city.owner != pid
                        && may_target(city.owner)
                        && self.religion_campaign_needs_city(g, pid, city, &religion)
                        && g.city_religion(city) != Some(religion.as_str()))
            })
            .map(|city| {
                let own_pressure = city.pressure.get(&religion).copied().unwrap_or(0.0);
                let rival_pressure = city
                    .pressure
                    .iter()
                    .filter(|(belief, _)| belief.as_str() != religion)
                    .map(|(_, pressure)| *pressure)
                    .fold(0.0_f64, f64::max);
                let swing = (rival_pressure - own_pressure).clamp(0.0, 500.0) as i32;
                let foreign = (city.owner != pid) as i32;
                let defensive_conversion = (city.owner == pid) as i32 * 170;
                let held = veto
                    .as_ref()
                    .is_some_and(|veto| g.city_religion(city) == Some(veto.religion.as_str()));
                let war_guard_penalty = if city.owner != pid
                    && g.is_at_war(pid, city.owner)
                    && self.city_guarded_by_war_enemy(g, pid, city.pos)
                {
                    250
                } else {
                    0
                };
                let score = defensive_conversion
                    + foreign * 90
                    + city.pop * 12
                    + city.is_capital as i32 * 18
                    + swing / 10
                    + pressure_plan.get(&city.id).copied().unwrap_or(0)
                    + Self::religious_veto_target_bonus(pid, city, veto.as_ref(), held)
                    - g.wdist(current, city.pos) * 4
                    - war_guard_penalty
                    - waits.contains(&city.owner) as i32 * 10_000;
                (
                    recovery.contains(&city.id),
                    score,
                    std::cmp::Reverse(city.id),
                    city.pos,
                )
            })
            .collect();
        drop(may_target);
        // The native city banners still show this frame's opening pressure.
        // Don't send the whole group to finish the same conversion.
        if targets.len() > 1 && !pressure_plan.is_empty() {
            let covered = self.planned_conversions(g, pid, &religion, &pressure_plan);
            if !covered.is_empty() && targets.iter().any(|(_, _, id, _)| !covered.contains(&id.0)) {
                targets.retain(|(_, _, id, _)| !covered.contains(&id.0));
                think!(self.journal(), Faith, Detail,
                    "Spreader {} leaves {} projected conversions to earlier charges", uid, covered.len();
                    "planned-spread: an earlier order covers the observed pressure and another target needs us");
            }
        }
        targets.sort_by_shared(|left, right| right.cmp(left));
        // See `founder_home_targets` (`founder-converts-its-own-cities`): a
        // founder's spreader converts our own cities before any foreign one.
        self.founder_home_targets(g, pid, &religion, &mut targets, |(_, _, _, pos)| *pos);
        if offensive {
            if let Some(index) = self.native_apostle_foothold(
                g,
                pid,
                uid,
                &religion,
                targets.iter().map(|(_, _, _, pos)| *pos),
            ) {
                targets[..=index].rotate_right(1);
            }
            // `spare-charges-hold-the-majority`: this spreader's own city
            // leads its list, a won rival's thin majority included.
            if let Some(site) = self.corps_errand(g, pid, uid, &religion) {
                match targets.iter().position(|(_, _, _, pos)| *pos == site) {
                    Some(index) => targets[..=index].rotate_right(1),
                    None => targets.insert(0, (false, 0, std::cmp::Reverse(0), site)),
                }
            }
        }
        // `missionary_last_charge_explores*`: the third charge is the unit's
        // life, and the fog is worth more than a third pass at the same city.
        // Version two is an intentionally separate long-range expedition, so
        // the registry can screen it beside the original local policy.
        let sites: Vec<Pos> = targets.iter().map(|(_, _, _, target)| *target).collect();
        if !waits.is_empty() && g.exp_choices_shown(pid) {
            let apart = |late: bool| {
                let of = |at: &Pos| g.city_at(*at).map(|city| g.cities[&city].owner);
                let kept = sites.iter().filter(|at| {
                    of(at).is_some_and(|owner| owner != pid && waits.contains(&owner) == late)
                });
                let near = kept.clone().map(|at| g.wdist(current, *at)).min().unwrap_or(-1);
                (kept.count(), near)
            };
            let (first, first_near) = apart(false);
            let (late, late_near) = apart(true);
            let left: Vec<String> = g
                .players
                .iter()
                .filter(|rival| {
                    rival.id != pid
                        && rival.alive
                        && rival.is_major()
                        && !waits.contains(&rival.id)
                        && !self.religion_campaign_releases_civ(g, rival.id, &religion)
                })
                .map(|rival| {
                    let open = g
                        .cities
                        .values()
                        .filter(|city| city.owner == rival.id && g.city_religion(city) != Some(religion.as_str()))
                        .count();
                    let war = if g.is_at_war(pid, rival.id) { "war" } else { "peace" };
                    format!("{}:{open}:{war}", rival.id)
                })
                .collect();
            let leads = sites.first().is_some_and(|at| {
                g.city_at(*at).is_some_and(|city| waits.contains(&g.cities[&city].owner))
            });
            eprintln!(
                "WAIT\t{}\t{}\t{uid}\t{}\t{}\t{first}\t{first_near}\t{late}\t{late_near}\t{leads}\t{}\t{}",
                g.seed, g.turn, g.units[&uid].kind, g.units[&uid].charges, left.join(","), waits.len(),
            );
        }
        if let Some(acted) = self.last_charge_missionary_explores(g, pid, uid, &religion, &sites) {
            return acted;
        }
        let mut march_ctx = None;
        // Whether another hold this turn would be no news: see `record_spreader_hold`.
        let mut hold_noted = !self.records_spreader_holds(g);
        // Whether it can step anywhere at all, once a march got it nowhere.
        let mut cornered = None;
        let mut idx = 0;
        while idx < targets.len() {
            let target = targets[idx].3;
            if g.wdist(current, target) <= 1 {
                return g.apply(pid, &Action::Spread { unit: uid }).is_ok();
            }
            let ctx = march_ctx.get_or_insert_with(|| self.march_on_cities(g, pid, uid));
            if ctx.apostle.active || ctx.field_active {
                // Keep one QueryMemo warm across consecutive read-only target
                // probes until a step or adjacent spread is found.
                let mut picked_spread = false;
                let mut picked_apostle = None;
                let mut picked_field = None;
                let mut held_targets = Vec::new();
                // A march that would refuse every safe step goes nowhere, whatever the city, so
                // only one it stands beside still matters. A ship's detour asks for the last.
                let goes_nowhere = ctx.safe_steps().all_refused()
                    && (ctx.apostle.active || !g.is_embarked(&g.units[&uid]));
                {
                    let _memo = g.query_memo();
                    while idx < targets.len() {
                        let cand = targets[idx].3;
                        idx += 1;
                        if g.wdist(current, cand) <= 1 {
                            picked_spread = true;
                            break;
                        }
                        if goes_nowhere && (hold_noted || !ctx.apostle.active) {
                            g.forget_road(uid);
                            continue;
                        }
                        if ctx.apostle.active {
                            if let Some(decision) =
                                self.pick_apostle_aware_step(g, pid, uid, cand, 1, &ctx.apostle)
                            {
                                match decision {
                                    Some(super::apostle_evasion::ApostleMarchDecision::Hold {
                                        target,
                                    }) => {
                                        held_targets.push(target);
                                        hold_noted = true;
                                    }
                                    Some(move_decision) => {
                                        picked_apostle = Some(move_decision);
                                        break;
                                    }
                                    None => {}
                                }
                            }
                        } else if let Some(next) =
                            Self::pick_religious_field_step(g, uid, cand, 1, ctx)
                        {
                            picked_field = Some(next);
                            break;
                        }
                    }
                }
                for held in held_targets {
                    self.apply_apostle_march_decision(
                        g,
                        pid,
                        uid,
                        Some(super::apostle_evasion::ApostleMarchDecision::Hold { target: held }),
                    );
                }
                if picked_spread {
                    return g.apply(pid, &Action::Spread { unit: uid }).is_ok();
                }
                if let Some(decision) = picked_apostle {
                    let step = decision.step();
                    if self.apply_apostle_march_decision(g, pid, uid, Some(decision)) {
                        return true;
                    }
                    if let Some(step) = step {
                        self.march_refused(g, pid, uid, step, ctx.safe_steps());
                    }
                    continue;
                }
                if let Some(next) = picked_field {
                    if self.field_march_step(g, pid, uid, next) {
                        return true;
                    }
                    self.march_refused(g, pid, uid, next, ctx.safe_steps());
                    continue;
                }
                if offensive && ctx.field_active {
                    if let Some(next) = self.embarked_spreader_detour(g, uid, target, ctx) {
                        let acted = self.field_march_step(g, pid, uid, next);
                        if acted && g.units.get(&uid).is_some_and(|unit| unit.pos == next) {
                            think!(self.journal(), Faith, Decision,
                                "Spreader {} sails around a guarded landing", uid;
                                "the direct approach stalled and a safe first step follows a charted route";
                                next);
                        }
                        return acted;
                    }
                }
                break;
            }
            if cornered == Some(true) && g.pass_through_destination(uid, target, 1).is_none() {
                g.forget_road(uid);
            } else {
                if self.quiet_march_step(g, pid, uid, target, 1) {
                    return true;
                }
                cornered.get_or_insert_with(|| self.cornered(g, pid, uid));
            }
            idx += 1;
        }
        // `spreaders-spread-before-they-chart`: a city it was sent to is
        // still on its road, so the march was held, not finished: it waits
        // for that city. False off. See
        // `advanced/spreaders_spread_before_they_chart.rs`.
        if self.held_spreader_waits_for_its_city(g, uid, &religion, &sites) {
            return false;
        }
        // `religion-seat-charts-the-rivals`: nothing in sight to convert, so
        // walk into an under-charted rival's ground. False off.
        self.religion_seat_spreader_charts(g, pid, uid, &religion, offensive)
    }

    pub(super) fn advanced_religious_step(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        offensive: bool,
    ) -> bool {
        // `missionary_evades_raiders` covers the whole corps: an Apostle or a
        // Guru inside a raider's reach leaves it before it does anything else.
        if let Some(acted) = self.religious_unit_evades_raiders(g, pid, uid) {
            return acted;
        }
        // `religion-seat-presses-the-campaign`: a winnable fight comes before
        // stepping away. See `advanced/religion_seat_fields_apostles.rs`.
        if let Some(acted) = self.religion_seat_apostle_fights_first(g, pid, uid) {
            return acted;
        }
        // `charge-spent-at-the-gate`: the owed city it stands beside comes
        // before every other errand. False off.
        if self.spends_its_charge_at_the_gate(g, pid, uid, offensive) {
            return true;
        }
        // `spreader-steps-out-of-the-apostle`: the whole corps, likewise, out
        // of a rival Apostle's reach first.
        if let Some(acted) = self.religious_unit_evades_apostles(g, pid, uid) {
            return acted;
        }
        // `corps-comes-home-alive`: see `advanced/apostle_army.rs`.
        if let Some(acted) = self.wounded_preacher_goes_home(g, pid, uid) {
            return acted;
        }
        let unit = g.units[&uid].clone();
        let religion = unit
            .religion
            .clone()
            .or_else(|| g.players[pid].religion.clone());
        let legal = g.legal_religious_unit_actions(pid, uid);

        // A lost core city is more urgent than another enhancer or worship
        // belief. Preserve this Apostle until it reaches the Holy City, then
        // launch the inquisition before the rival can close out the match.
        // One with too few spreads left could only walk home for nothing.
        let wants_inquisition = unit.kind == "apostle"
            && unit.religion == g.players[pid].religion
            && (unit.charges >= g.inquisition_launch_charges(pid) || !self.plays_planning_rules())
            && g.players[pid]
                .counters
                .get("inquisition")
                .copied()
                .unwrap_or(0)
                == 0
            && (self.defensive_inquisition_ready(g, pid)
                || religion.as_ref().is_some_and(|faith| {
                    // A city without a religion is ours to convert, not lost.
                    g.player_city_ids(pid).iter().any(|city| {
                        match g.city_religion(&g.cities[city]) {
                            Some(held) => held != faith.as_str(),
                            None => !self.plays_planning_rules(),
                        }
                    })
                }));
        // `religion-seat-enhances-before-the-inquisition`: with no rival faith
        // in our cities, the religion's missing beliefs come first. See
        // `advanced/religion_seat_enhances_before_the_inquisition.rs`.
        let enhance_first = wants_inquisition && self.enhancement_comes_first(g, pid, uid, &legal);
        if enhance_first {
            think!(self.journal(), Faith, Decision,
                "Apostle {uid} evangelizes before the Inquisition";
                "religion-seat-enhances-before-the-inquisition: the religion holds {} of {} beliefs and no city of ours follows a rival faith, so Holy Order and the worship belief come before the defensive Inquisition",
                g.religion_belief_count(pid),
                super::religion_seat_enhances_before_the_inquisition::FULL_RELIGION_BELIEFS);
        }
        let needs_inquisition = wants_inquisition && !enhance_first;
        if needs_inquisition {
            if let Some(action) = legal
                .iter()
                .find(|action| matches!(action, Action::LaunchInquisition { unit } if *unit == uid))
                .cloned()
            {
                return g.apply(pid, &action).is_ok();
            }
            if let Some(target) = g.players[pid]
                .holy_city
                .and_then(|city| g.cities.get(&city).map(|city| city.pos))
            {
                return self.religious_step_toward_range(g, pid, uid, target, 0);
            }
        }

        // `apostle-evangelizes-unspent`: the host refuses an Apostle that has
        // spent a charge. See `advanced/apostle_evangelizes_unspent.rs`.
        if unit.kind == "apostle"
            && g.religion_belief_count(pid) < 4
            && self.apostle_may_evangelize(g, uid)
        {
            // `byzantium-plays-its-lane`: see
            // `advanced/byzantium_plays_its_lane.rs`.
            let objective = if self.taxis_kit(g, pid) {
                GrandStrategy::Conquest
            } else {
                self.decision_objective(GrandStrategy::Religion)
            };
            let evangelize = legal
                .iter()
                .filter_map(|action| match action {
                    Action::EvangelizeBelief { unit, belief } if *unit == uid => {
                        let lane = match (objective, belief.as_str()) {
                            (GrandStrategy::Religion, name)
                                if self.zeal_before_holy_order(g, name) =>
                            {
                                320
                            }
                            (GrandStrategy::Science, "wat")
                            | (GrandStrategy::Culture, "cathedral")
                            | (GrandStrategy::Diplomacy, "pagoda")
                            | (GrandStrategy::Conquest, "just_war")
                            | (GrandStrategy::Expansion, "religious_colonization")
                            | (GrandStrategy::Religion, "holy_order") => 300,
                            (GrandStrategy::Conquest, "meeting_house")
                            | (GrandStrategy::Expansion, "gurdwara")
                            | (GrandStrategy::Religion, "mosque") => 240,
                            (_, "holy_order" | "mosque" | "wat" | "pagoda") => 180,
                            _ => 100,
                        };
                        Some((lane, std::cmp::Reverse(*belief), action.clone()))
                    }
                    _ => None,
                })
                .max_by_key(|(score, belief, _)| (*score, *belief));
            if let Some((_, _, action)) = evangelize {
                return g.apply(pid, &action).is_ok();
            }
        }

        if unit.kind == "guru" {
            if let Some(action) = legal
                .iter()
                .find(|action| matches!(action, Action::HealReligious { unit } if *unit == uid))
                .cloned()
            {
                return g.apply(pid, &action).is_ok();
            }
        }
        let mut inquisitor_holding = false;
        if unit.kind == "inquisitor" {
            // `religious_veto_defence`: the charge goes where the heresy is.
            match self.inquisitor_veto_step(g, pid, uid, &legal) {
                Some(true) => return true,
                // Holding a faithful source still permits the existing
                // adjacent combat choice. It spends no cleansing charge
                // and must not send the defender off its post afterward.
                Some(false) => inquisitor_holding = true,
                None => {
                    if let Some(action) = legal
                        .iter()
                        .find(|action| matches!(action, Action::RemoveHeresy { unit } if *unit == uid))
                        .cloned()
                    {
                        return g.apply(pid, &action).is_ok();
                    }
                }
            }
        }

        let theological = legal
            .iter()
            .filter_map(|action| match action {
                Action::TheologicalAttack { unit, target } if *unit == uid => {
                    // `theology-fights-only-to-win`: a fight the mean roll loses
                    // is not taken (see `theology_fight_is_winnable`).
                    let tf_on = self.theology_fights_only_to_win || self.plays_planning_rules();
                    if tf_on && !self.theology_fight_is_winnable(g, uid, *target) {
                        return None;
                    }
                    let defender_hp = g
                        .unit_ids_at(*target)
                        .iter()
                        .filter(|other| {
                            let other = &g.units[other];
                            g.rules.units[other.kind].class == "religious"
                                && other.religion != religion
                        })
                        .map(|other| g.units[other].hp)
                        .min()
                        .unwrap_or(100);
                    Some((100 - defender_hp, *target, action.clone()))
                }
                _ => None,
            })
            .max_by_key(|(score, target, _)| (*score, std::cmp::Reverse(*target)));
        if let Some((score, _, action)) = theological {
            if unit.hp >= 55 || score >= 45 {
                return g.apply(pid, &action).is_ok();
            }
        }

        if inquisitor_holding {
            if self.inquisitor_home_intercept_step(g, pid, uid) {
                return true;
            }
            return false;
        }

        if self.take_adjacent_holdout_flip(g, pid, uid, offensive) {
            return true;
        }

        // `last-charge-joins-the-army`: an Apostle on its kept charge, or a
        // Debater with prey in sight, hunts before anything is spread.
        if let Some(acted) = self.army_apostle_step(g, pid, uid) {
            return acted;
        }

        // Nothing has been written since the first four checks above: every
        // step that writes to the board returned.
        if g.rules.units[unit.kind].religious_spread > 0.0 && unit.charges > 0 {
            return self.spreader_errand(g, pid, uid, offensive);
        }

        // `guru-walks-to-the-wounded`: a Guru cannot start a fight, so it goes
        // to its patients instead of at the nearest rival.
        if let Some(target) = self.guru_walk_target(g, pid, uid) {
            return self.religious_step_toward_range(g, pid, uid, target, 1);
        }

        let target = g
            .units
            .values()
            .filter(|other| {
                other.owner != pid
                    && g.rules.units[other.kind].class == "religious"
                    && other.religion != religion
            })
            .min_by_key(|other| (g.wdist(unit.pos, other.pos), other.id))
            .map(|other| other.pos)
            .or_else(|| {
                g.players[pid]
                    .holy_city
                    .and_then(|cid| g.cities.get(&cid).map(|city| city.pos))
            });
        target.is_some_and(|target| self.religious_step_toward_range(g, pid, uid, target, 0))
    }

    /// Reserve one reachable land combat unit for each ungarrisoned occupied
    /// city, weakest-loyalty first. The assignment is recomputed from the
    /// current position before every unit acts, so a completed garrison is
    /// immediately removed from the demand set and cannot attract a second
    /// unit. This is the strategic counterpart to Gathering Storm's -5
    /// occupation Loyalty penalty.
    pub(super) fn occupation_garrison_target(&self, g: &Game, pid: usize, uid: u32) -> Option<Pos> {
        let asking = g.units.get(&uid)?;
        if asking.owner != pid || asking.linked_to.is_some() {
            return None;
        }
        let asking_spec = &g.rules.units[asking.kind];
        if asking_spec.class != "military"
            || matches!(asking_spec.domain.as_deref(), Some("sea" | "air"))
        {
            return None;
        }
        let mut cities: Vec<&crate::game::City> = Vec::new();
        g.cities.with_ids_for_owner(pid, |cids| {
            for cid in cids {
                let city = &g.cities[cid];
                if city
                    .occupied_from
                    .is_some_and(|former| g.players.get(former).is_some_and(|p| p.alive))
                    && !g.unit_ids_at(city.pos).iter().any(|unit| {
                        g.units[unit].owner == pid
                            && g.rules.units[g.units[unit].kind].class == "military"
                    })
                {
                    cities.push(city);
                }
            }
        });
        if cities.is_empty() {
            return None;
        }
        cities.sort_by_shared(|left, right| {
            self.conversion_garrison_priority(g, left)
                .total_cmp(&self.conversion_garrison_priority(g, right))
                .then_with(|| left.id.cmp(&right.id))
        });
        let mut available: BTreeSet<u32> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|unit| {
                let spec = &g.rules.units[g.units[unit].kind];
                spec.class == "military"
                    && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                    && g.units[unit].linked_to.is_none()
            })
            .collect();
        // The nearest, then weakest, reachable unit takes each city. Rank the
        // candidates first and route only until one answers: a route search
        // per unit per city was most of this function's cost, and the unit
        // ranked first can almost always reach. Strength does not depend on
        // the city, so it is read once per unit.
        let strength: BTreeMap<u32, i32> = available
            .iter()
            .map(|unit| (*unit, g.unit_strength(&g.units[unit], true) as i32))
            .collect();
        for city in cities {
            let mut ranked: Vec<(i32, i32, u32)> = available
                .iter()
                .map(|unit| (g.wdist(g.units[unit].pos, city.pos), strength[unit], *unit))
                .collect();
            ranked.sort_unstable();
            let selected = ranked.into_iter().map(|(_, _, unit)| unit).find(|unit| {
                g.units[unit].pos == city.pos || g.route_step(*unit, city.pos, 0).is_some()
            });
            if let Some(selected) = selected {
                available.remove(&selected);
                if selected == uid {
                    return Some(city.pos);
                }
            }
        }
        None
    }

    /// The combat actions this controller can use to remove a unit now.  City
    /// and Encampment strikes have their own always-fire command phase; this
    /// is the unit-order seam where an exchange threshold or reply estimate
    /// used to let a kill sit on the board.
    fn unit_strike_actor_and_target(action: &Action) -> Option<(u32, Pos)> {
        match action {
            Action::Attack { unit, target }
            | Action::Ranged { unit, target }
            | Action::AirStrike { unit, target }
            | Action::PriorityTarget { unit, target } => Some((*unit, *target)),
            _ => None,
        }
    }

    /// Return the positive immediate exchange value and number of hostile
    /// units removed by `action`.  The cloned forward model is intentional:
    /// combat rolls are seeded, so an advertised finishing blow is only a
    /// finish when the exact action actually removes the defender.
    ///
    /// A finish must pay for itself and leave a surviving attacker outside
    /// lethal reply damage. Removing one hostile does not remove its allies.
    pub(super) fn immediate_kill_value(
        &self,
        g: &Game,
        pid: usize,
        action: &Action,
        plan: &StrategicPlan,
    ) -> Option<(f64, usize)> {
        let (uid, target) = Self::unit_strike_actor_and_target(action)?;
        let threatened: Vec<u32> = g
            .unit_ids_at(target)
            .iter()
            .filter(|other| {
                let other = &g.units[other];
                other.owner != pid && g.is_at_war(pid, other.owner)
            })
            .copied()
            .collect();
        if threatened.is_empty() {
            return None;
        }
        let mut after = g.speculative_clone();
        if after.apply(pid, action).is_err() {
            return None;
        }
        let eliminated = threatened
            .iter()
            .filter(|other| !after.units.contains_key(other))
            .count();
        if eliminated == 0 || !self.finisher_survives_reach(&after, pid, uid) {
            return None;
        }
        let value = match action {
            Action::Attack { .. } | Action::Ranged { .. } | Action::PriorityTarget { .. } => {
                let exact = Self::tactical_attack_result_owned(
                    g.speculative_clone(),
                    pid,
                    uid,
                    action,
                    plan,
                );
                exact.value
            }
            Action::AirStrike { .. } => self.air_strike_value(g, pid, uid, target, plan),
            _ => return None,
        };
        (value.is_finite() && value > 0.0).then_some((value, eliminated))
    }

    /// Price the post-strike tile and remaining enemies, with next-turn reach.
    /// The killing blow can move a melee attacker out of cover and reduce its
    /// HP; pricing either the original tile or original HP misses that trap.
    pub(super) fn finisher_survives_reach(&self, after: &Game, pid: usize, uid: u32) -> bool {
        let Some(unit) = after.units.get(&uid) else {
            return false;
        };
        let envelopes = self
            .base
            .enemy_attack_envelopes_for_tile_speculative(after, pid, unit.pos);
        let incoming = BasicAi::incoming_damage(after, pid, uid, unit.pos, &envelopes);
        incoming.total * after.combat_roll_max() < f64::from(unit.hp)
    }

    /// Spend one immediate, positive kill per unit before either tactical
    /// planner can decline it.  This deliberately enumerates engine-legal
    /// actions rather than reproducing visibility, terrain, embarkation, and
    /// formation gates locally.  Barbarian seats satisfy `is_at_war`, so this
    /// stays a one-hex opportunistic finish instead of widening the normal
    /// campaign's bounded barbarian target list.
    pub(super) fn prioritize_immediate_kills(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> usize {
        let actions = g.legal_unit_strike_actions(pid);
        let mut spent: BTreeSet<u32> = BTreeSet::new();
        let mut kills = 0usize;
        loop {
            let best = actions
                .iter()
                .enumerate()
                .filter_map(|(order, action)| {
                    let (uid, target) = Self::unit_strike_actor_and_target(action)?;
                    (!spent.contains(&uid) && !self.builder_guard_reserved(uid))
                        .then(|| self.immediate_kill_value(g, pid, action, plan))
                        .flatten()
                        .map(|(value, eliminated)| (value, eliminated, target, uid, order, action))
                })
                .max_by(|left, right| {
                    left.0
                        .total_cmp(&right.0)
                        .then_with(|| left.1.cmp(&right.1))
                        .then_with(|| right.2.cmp(&left.2))
                        .then_with(|| right.3.cmp(&left.3))
                        .then_with(|| right.4.cmp(&left.4))
                });
            let Some((_, eliminated, _, uid, _, action)) = best else {
                break;
            };
            // Every candidate above landed on an exact clone.  A prior kill
            // can still invalidate a later choice from this turn's static
            // action list, so mark its unit spent and continue rather than
            // letting one stale line abort other independent finishes.
            spent.insert(uid);
            if g.apply(pid, action).is_ok() {
                kills += eliminated;
                self.force_groups_dirty = true;
            }
        }
        kills
    }

    /// The tactical scan starts from an enemy tile, not `Game::legal_actions`,
    /// so it must retain the engine's melee preflight before it clones and
    /// scores a proposed strike.  In particular, entering a forest across a
    /// river can cost more movement than a unit has left, and a plot shared by
    /// an enemy and a peaceful foreign unit is not a legal plot-addressed
    /// strike because Civilization VI chooses the defender from that plot.
    pub(super) fn tactical_melee_candidate_is_legal(
        g: &Game,
        pid: usize,
        uid: u32,
        target: Pos,
    ) -> bool {
        // Keep this call on the authoritative engine predicate.  Repeating
        // only the movement/domain half here let a peaceful bystander through
        // and paid for a speculative clone that `Game::apply` immediately
        // refused.
        g.melee_order_is_legal(pid, uid, target)
    }

    /// Evaluate an air strike by making it on a cloned position. This captures
    /// the seeded combat roll, interception damage, wall-vs-city damage, and
    /// kills in one bounded result score instead of ordering targets by their
    /// pre-combat HP alone.
    pub(super) fn air_strike_value(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        target: Pos,
        plan: &StrategicPlan,
    ) -> f64 {
        let attacker = &g.units[&uid];
        let attacker_spec = &g.rules.units[attacker.kind];
        let target_city = g
            .city_at(target)
            .filter(|city| g.cities[city].owner != pid && g.is_at_war(pid, g.cities[city].owner));
        if target_city.is_some_and(|cid| Self::native_revolt_retaking_would_not_hold(g, pid, cid)) {
            return f64::NEG_INFINITY;
        }
        let target_encampment = target_city
            .is_none()
            .then(|| g.defending_district_at(target))
            .flatten();
        let target_unit = (target_city.is_none() && target_encampment.is_none())
            .then(|| {
                g.unit_ids_at(target).iter().find(|other| {
                    let defender = &g.units[other];
                    defender.owner != pid
                        && g.is_at_war(pid, defender.owner)
                        && g.rules.units[defender.kind].class == "military"
                })
            })
            .flatten();
        let action = Action::AirStrike { unit: uid, target };
        let mut after = g.speculative_clone();
        if after.apply(pid, &action).is_err() {
            return f64::NEG_INFINITY;
        }

        let attacker_loss = match after.units.get(&uid) {
            Some(survivor) => {
                (attacker.hp - survivor.hp).max(0) as f64 * (1.4 + attacker_spec.cost / 700.0)
            }
            None => 260.0 + attacker_spec.cost * 0.7,
        };
        let mut value = -attacker_loss;
        if let Some(unit) = target_unit {
            let defender = &g.units[unit];
            let spec = &g.rules.units[defender.kind];
            let role_value = if spec.siege { 70.0 } else { 0.0 }
                + if spec.is_melee_capable() { 30.0 } else { 0.0 }
                + if spec.domain.as_deref() == Some("air") {
                    85.0
                } else {
                    0.0
                };
            value += match after.units.get(unit) {
                None => {
                    190.0 + spec.cost * 0.45 + g.unit_strength(defender, true) * 1.8 + role_value
                }
                Some(survivor) => {
                    (defender.hp - survivor.hp).max(0) as f64
                        * (1.0 + g.unit_strength(defender, true) / 100.0)
                        + role_value * 0.25
                }
            };
        } else if let Some(city) = target_city {
            let before = &g.cities[&city];
            let after_city = &after.cities[&city];
            let wall_damage = (before.wall_hp - after_city.wall_hp).max(0) as f64;
            let city_damage = (before.hp - after_city.hp).max(0) as f64;
            let progress = wall_damage * 1.35 + city_damage;
            value += progress;
            if progress > 0.0 && plan.target_city == Some(city) {
                value += 45.0;
            }
            if before.is_capital && progress > 0.0 && plan.strategy == GrandStrategy::Conquest {
                value += 25.0;
            }
            // The live Amsterdam assault bombed its original capital to a
            // sliver, then pillaged airstrips for several turns while city
            // healing erased the opening. When a capture body is already on
            // the ring, keep reducing that capital instead of taking the
            // one-time infrastructure payout.
            if progress > 0.0
                && before.is_capital
                && self.active_victory_target(g) == Some(VictoryTarget::Domination)
                && (before.wall_hp <= 100 || before.hp <= 120)
                && g.units.values().any(|unit| {
                    let spec = &g.rules.units[unit.kind];
                    unit.owner == pid
                        && unit.hp >= 50
                        && spec.class == "military"
                        && spec.is_melee_capable()
                        && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                        && !g.is_embarked(unit)
                        && g.wdist(unit.pos, before.pos) <= 3
                })
            {
                value += 200.0;
            }
        } else if let Some(city) = target_encampment {
            let before = g.defending_district_state(city, target).unwrap();
            let after_district = after.defending_district_state(city, target).unwrap();
            value += (before.wall_hp - after_district.wall_hp).max(0) as f64 * 1.35
                + (before.hp - after_district.hp).max(0) as f64;
        }
        value
    }

    /// Condemning a foreign Missionary or Apostle destroys it and reduces
    /// its faith's nearby pressure. Preserve a safe competing faith when a
    /// different foreign religion is taking our empire. Previously this only fired when an enemy religious unit
    /// happened to already share our tile, which almost never happens, so
    /// the counter was effectively dead. Now a military unit will step onto
    /// an adjacent one and condemn it.
    pub(super) fn condemn_step(&mut self, g: &mut Game, pid: usize, uid: u32) -> bool {
        let condemnable = |game: &Game, at: Pos| -> Option<u32> {
            game.units_at(at).into_iter().find(|target| {
                let target = &game.units[target];
                target.owner != pid
                    && (game.is_at_war(pid, target.owner)
                        || self.world_religion_condemns(game, target))
                    && game.rules.units[target.kind].class == "religious"
                    && !self.preserve_competing_faith(game, pid, target)
            })
        };
        let here = g.units[&uid].pos;
        if let Some(target_unit) = condemnable(g, here) {
            if g.apply(
                pid,
                &Action::CondemnHeretic {
                    unit: uid,
                    target_unit,
                },
            )
            .is_ok()
            {
                return true;
            }
        }
        // Only chase intruders around our own territory: a lone unit running
        // down missionaries across the map abandons the campaign.
        let near_home = g
            .cities
            .values()
            .any(|city| city.owner == pid && g.wdist(here, city.pos) <= 6);
        if !near_home {
            return false;
        }
        let mut targets: Vec<Pos> = g
            .nbrs(here)
            .into_iter()
            .filter(|n| condemnable(g, *n).is_some() && g.can_move(uid, *n))
            .collect();
        targets.sort();
        let Some(to) = targets.first().copied() else {
            return false;
        };
        if g.apply(pid, &Action::Move { unit: uid, to }).is_err() {
            return false;
        }
        if let Some(target_unit) = condemnable(g, to) {
            let _ = g.apply(
                pid,
                &Action::CondemnHeretic {
                    unit: uid,
                    target_unit,
                },
            );
        }
        true
    }

    pub(super) fn unit_uses_general_planner(&self, g: &Game, uid: u32) -> bool {
        let unit = &g.units[&uid];
        !matches!(
            unit.kind.as_str(),
            "settler"
                | "builder"
                | "military_engineer"
                | "naturalist"
                | "archaeologist"
                | "trader"
                | "missionary"
                | "rock_band"
        ) && (unit.charges <= 0 || g.rules.units[unit.kind].builds.is_empty())
            && !(self.victory_planning && g.rules.units[unit.kind].class == "religious")
    }

    pub(super) fn advance_unit_serial(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        plan: &StrategicPlan,
        religious_offensive: bool,
        decline_settlers: bool,
    ) -> bool {
        let mut took_a_turn = false;
        for _ in 0..8 {
            if !g.units.contains_key(&uid) || g.units[&uid].moves_left <= 0.0 {
                break;
            }
            let kind = g.units[&uid].kind;
            let is_religious = self.victory_planning && g.rules.units[kind].class == "religious";
            let acted = match kind.as_str() {
                // `score-seat-founds-early`: a Score seat's Settler past its
                // patience takes a safe site in reach first. `None` while the
                // gene is off. See `advanced/score_seat_founds_early.rs`.
                "settler" => {
                    // The walk standard remembers the plan this Settler holds
                    // before any rule replaces it. Nothing while no reader is
                    // on. See `advanced/settler_walk_standard.rs`.
                    self.note_settler_plan(uid);
                    self.score_seat_founds_early_step(g, pid, uid)
                        .unwrap_or_else(|| self.advanced_settler_step(g, pid, uid))
                }
                "builder" => self
                    .final_war_builder_step(g, pid, uid)
                    .unwrap_or_else(|| self.advanced_builder_step(g, pid, uid, plan.strategy)),
                "military_engineer" => self
                    .clean_the_city_center_step(g, pid, uid)
                    .or_else(|| self.final_war_engineer_step(g, pid, uid))
                    .or_else(|| self.forward_airfield_engineer_step(g, pid, uid, plan))
                    .unwrap_or_else(|| self.base.military_engineer_step(g, pid, uid)),
                "naturalist" => self.base.naturalist_step(g, pid, uid),
                "great_general" | "great_admiral" | "comandante_general" | "great_diplomat" => {
                    self.base.commander_step(g, pid, uid)
                }
                // `culture-digs-every-site`: see `advanced/culture_digs_every_site.rs`.
                "archaeologist" if self.dig_every_site_active(g) => {
                    self.dig_every_site_step(g, pid, uid)
                }
                "archaeologist" => self.base.archaeologist_step(g, pid, uid),
                "trader" => self.advanced_trader_step(g, pid, uid, plan.strategy),
                "missionary" if self.victory_planning => {
                    self.advanced_missionary_step(g, pid, uid, religious_offensive)
                }
                "missionary" => self.base.missionary_step(g, pid, uid),
                "rock_band" => self.base.rock_band_step_with_reachable(
                    g,
                    pid,
                    uid,
                    self.base.band_plays_what_it_can_reach || self.plays_planning_rules(),
                ),
                _ if is_religious => self.advanced_religious_step(g, pid, uid, religious_offensive),
                _ => self.credited_military_step(g, pid, uid, plan, decline_settlers),
            };
            // A civilian's step can move its escort. See `advanced/last_orders.rs`.
            self.credit_orders(g, OrderStep::Escort);
            if !acted {
                break;
            }
            took_a_turn = true;
            if self.base.is_waiting(g, uid) {
                break;
            }
        }
        took_a_turn
    }

    pub(super) fn apply_unit_intents(
        &mut self,
        g: &mut Game,
        pid: usize,
        ids: &[u32],
        intents: Vec<UnitIntent>,
        plan: &StrategicPlan,
        flags: UnitTurnFlags,
    ) {
        let mut snapshot_invalid = false;
        for (&uid, intent) in ids.iter().zip(intents) {
            if snapshot_invalid || !g.units.contains_key(&uid) {
                self.base.clear_prepared_patrol_posts();
                let took_a_turn = g.units.contains_key(&uid)
                    && self.advance_unit_serial(
                        g,
                        pid,
                        uid,
                        plan,
                        flags.religious_offensive,
                        flags.decline_settlers,
                    );
                if !took_a_turn {
                    self.stand_down(g, pid, uid);
                }
                continue;
            }

            let mut took_a_turn = false;
            let mut valid = true;
            for action in &intent.actions {
                let invalidates_followers = match action {
                    Action::Move { to, .. } => {
                        g.barb_camps.contains_key(to)
                            || g.map.get(*to).is_some_and(|tile| {
                                matches!(
                                    tile.improvement.as_deref(),
                                    Some("goody_hut" | "meteor_goody" | "barbarian_camp")
                                )
                            })
                            || g.unit_ids_at(*to)
                                .iter()
                                .any(|other| g.units[other].owner != pid)
                    }
                    // Ordinary empty-tile movement, rebasing, patrol, and
                    // fortification only change this unit. Every other action
                    // available to the general planner can damage, remove,
                    // convert, or alter the shared map and therefore ends the
                    // immutable-position batch after it is committed.
                    Action::AirRebase { .. }
                    | Action::AirPatrol { .. }
                    | Action::Fortify { .. } => false,
                    _ => true,
                };
                if g.apply(pid, action).is_err() {
                    valid = false;
                    break;
                }
                took_a_turn = true;
                if matches!(
                    action,
                    Action::Attack { .. }
                        | Action::Ranged { .. }
                        | Action::AirStrike { .. }
                        | Action::PriorityTarget { .. }
                ) {
                    self.force_groups_dirty = true;
                }
                snapshot_invalid |= invalidates_followers;
            }
            self.credit_orders(g, intent.step);
            if valid {
                self.base.merge_unit_plan_state(uid, intent.base_state);
                took_a_turn |= intent.took_a_turn;
            } else if g.units.contains_key(&uid) {
                // Earlier moves can occupy a planned route. Keep anything
                // already committed, then finish this unit from live state.
                snapshot_invalid = true;
                took_a_turn |= self.advance_unit_serial(
                    g,
                    pid,
                    uid,
                    plan,
                    flags.religious_offensive,
                    flags.decline_settlers,
                );
            }
            if !took_a_turn {
                self.stand_down(g, pid, uid);
            }
        }
        self.base.clear_prepared_patrol_posts();
    }

    /// Whether this hull is on the sea-scout roster this turn. See
    /// `naval_explorer`.
    fn is_naval_explorer(&self, g: &Game, pid: usize, uid: u32) -> bool {
        g.rules.units[g.units[&uid].kind].domain.as_deref() == Some("sea")
            && self.naval_explorer_holds(g, pid, uid)
    }

    /// Whether `uid` is on the `naval_explorer` roster, stopping at `uid`. The
    /// roster is the first `NAVAL_RECON_EXPLORER_MAX` passing hulls in id
    /// order, so a later id cannot change whether `uid` is on it: the hulls
    /// after it are never walked for a question about it.
    pub(super) fn naval_explorer_holds(&self, g: &Game, pid: usize, uid: u32) -> bool {
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        let spec = &g.rules.units[unit.kind];
        if unit.owner != pid
            || spec.class != "military"
            || spec.domain.as_deref() != Some("sea")
            || unit.moves_left <= 0.0
            || unit.linked_to.is_some()
            || !self.base.naval_recon_on()
            || !BasicAi::unseen_water_remains(g, pid)
        {
            return false;
        }
        let mut ahead = 0;
        let mut charts = crate::ai::naval::WaterwayCharts::new(g, pid);
        g.units.with_owner_ids(pid, |ids| {
            for &id in ids {
                if id > uid {
                    return false;
                }
                let unit = &g.units[&id];
                let spec = &g.rules.units[unit.kind];
                let passes = spec.class == "military"
                    && spec.domain.as_deref() == Some("sea")
                    && unit.moves_left > 0.0
                    && unit.linked_to.is_none()
                    && BasicAi::naval_recon_ship_can_chart_charted(g, id, &mut charts);
                if id == uid {
                    return passes;
                }
                if passes {
                    ahead += 1;
                    if ahead == NAVAL_RECON_EXPLORER_MAX {
                        return false;
                    }
                }
            }
            false
        })
    }

    /// An explorer's turn: slip out of a visible hostile's reach first, take
    /// an empty camp beside it, then sail or walk for the fog. `Some(acted)`
    /// when one of those settled the turn; `None` lets the caller's later
    /// branches have the unit. Shared by the wartime tactical path and the
    /// peacetime path so the two cannot drift apart again.
    pub(super) fn explorer_turn(&mut self, g: &mut Game, pid: usize, uid: u32) -> Option<bool> {
        // An empty camp beside the explorer is a completed reward, not fog
        // to scout past.
        if self.base.clear_adjacent_empty_barbarian_camp(g, pid, uid) {
            return Some(true);
        }
        if self.base.explore_step(g, pid, uid) {
            return Some(true);
        }
        None
    }

    /// The bounded set of ships that explore: the first two movable, unlinked
    /// sea military units with an open route while water remains unseen. A
    /// lake-bound hull cannot hold the job over a real scout. The production
    /// arm still buys only the first ship; this merely lets a spare hull open
    /// a distinct frontier instead of standing down. See `BasicAi::naval_recon`.
    #[cfg(test)]
    pub(super) fn naval_explorer(&self, g: &Game, pid: usize) -> Vec<u32> {
        if !self.base.naval_recon_on() || !BasicAi::unseen_water_remains(g, pid) {
            return Vec::new();
        }
        // `player_unit_ids` follows the roster's BTreeMap order.  The old
        // collect/sort/truncate therefore returned exactly the first two ids
        // that pass this predicate; once both are known, asking every later
        // ship to flood its waterway cannot change the roster.
        let ids = g.player_unit_ids(pid);
        debug_assert!(ids.windows(2).all(|pair| pair[0] < pair[1]));
        let mut ships = Vec::with_capacity(NAVAL_RECON_EXPLORER_MAX);
        // Hulls on one charted sea share its walk; see `WaterwayCharts`.
        let mut charts = crate::ai::naval::WaterwayCharts::new(g, pid);
        for uid in ids {
            let unit = &g.units[&uid];
            let spec = &g.rules.units[unit.kind];
            if spec.class == "military"
                && spec.domain.as_deref() == Some("sea")
                && unit.moves_left > 0.0
                && unit.linked_to.is_none()
                && BasicAi::naval_recon_ship_can_chart_charted(g, uid, &mut charts)
            {
                ships.push(uid);
                if ships.len() == NAVAL_RECON_EXPLORER_MAX {
                    break;
                }
            }
        }
        ships
    }

    pub(super) fn advanced_units(&mut self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        // `camp-stall-goes-home`: where this pass begins in the log, for the
        // watch at its end.
        let pass_begins = g.log.len();
        // Observes only: see `advanced/last_orders.rs`.
        self.open_unit_orders(g, pid);
        self.builder_support.clear();
        self.base.begin_movement_turn(g, pid);
        self.refresh_wonder_clearance(g, pid);
        // In a native game a Trader has walking movement and the ordinary unit
        // loop below handles it. Firaxis exports an idle Trader with zero
        // walking movement but still permits TradeRoute from the city it
        // occupies. Handle exactly that bridge-only representation before the
        // ordinary loop, while it is still this player's turn.
        if self.live_trader_route_adapter {
            let stationary_traders = g
                .player_unit_ids(pid)
                .into_iter()
                .filter(|uid| {
                    let unit = &g.units[uid];
                    unit.kind == "trader" && unit.moves_left <= 0.0
                })
                .collect::<Vec<_>>();
            for uid in stationary_traders {
                let _ = self.start_zero_movement_trader_route(g, pid, uid, plan.strategy);
            }
        }
        // `objective-board` runs for every major seat, `victory_planning` or
        // not. See `advanced/objective_board.rs`.
        if self.victory_planning || self.objective_board {
            self.rebuild_force_groups(g, pid, plan);
        } else {
            self.force_groups.clear();
        }
        self.force_groups_dirty = false;
        let religious_offensive = self.religious_offensive_posture(g, pid, plan.strategy);
        self.spend_native_holdout_missionary_charge(g, pid, religious_offensive);
        // Settlement feasibility is an empire/map question, not a unit
        // question. It used to rescan the known world and recompute empire
        // counts up to eight times for every military unit in the same turn.
        // Only another player's Settler can be declined, so with none on the
        // board nobody reads the answer.
        let settler = crate::name!("settler");
        let decline_settlers = self.counts(g, pid).settlers > 0
            || !(g.units.values()).any(|unit| unit.owner != pid && unit.kind == settler)
            || !self.base.has_practical_settle_site(g, pid);
        // The ordinary order gives Settlers priority. While the first city is
        // still unfounded, this opt-in deliberately gives one nearby Warrior a
        // full turn first, then makes the Settler choose from its fresh sight.
        let opening_recon_warrior = self.opening_recon_warrior(g, pid);
        if let Some(warrior) = opening_recon_warrior {
            let before = g.units[&warrior].pos;
            let explored_before = g.players[pid].explored.len();
            let took_a_turn = self.advance_unit_serial(
                g,
                pid,
                warrior,
                plan,
                religious_offensive,
                decline_settlers,
            );
            if !took_a_turn {
                self.stand_down(g, pid, warrior);
            }
            self.refresh_opening_settler_targets_after_recon(
                g,
                pid,
                warrior,
                before,
                explored_before,
            );
        }
        // ★★★★ SETTLERS DECIDE BEFORE THE MILITARY PRE-PASS. See
        // `settler_stack_discipline`: the immediate-kill pass below can kill
        // raiders on the board, and a settler that reads the board afterwards
        // steps beside a raider the host may not have touched (t60 of
        // civvis-20260816T200454Z, `planned_risk 0.0` beside a live slinger).
        // Apart from `opening-warrior-recon-2` above, Settlers lead the unit
        // order; this only moves them ahead of the one thing that used to run
        // first.
        let mut settled_first: Vec<u32> = Vec::new();
        if self.live_formationless_settler_shadow {
            let mut settlers: Vec<u32> = g
                .player_unit_ids(pid)
                .into_iter()
                .filter(|uid| g.units[uid].kind == "settler")
                .collect();
            settlers.sort_unstable();
            for uid in settlers {
                let took_a_turn = self.advance_unit_serial(
                    g,
                    pid,
                    uid,
                    plan,
                    religious_offensive,
                    decline_settlers,
                );
                if !took_a_turn {
                    self.stand_down(g, pid, uid);
                }
                settled_first.push(uid);
            }
        }
        // Reserve civilian support before any military pre-pass can spend it.
        self.plan_builder_support(g, pid);
        if !self.builder_support.is_empty() {
            self.rebuild_force_groups(g, pid, plan);
        }
        let evacuated_aircraft = self.evacuate_air_bases(g, pid, plan);
        self.stage_culture_air_interception(g, pid, plan);
        let held_aircraft = self.hold_staged_culture_aircraft(g, pid, plan);
        let battery_garrison = self.hold_native_capital_battery_garrison(g, pid);
        let ground_air_cover = self.native_capital_ground_post(g, pid);
        // `bombed-city-raises-its-anti-air`: the covering anti-air units hold
        // their posts through the turn. Empty with the gene off.
        let anti_air_posts = self.bombed_city_anti_air_posts(g, pid);
        self.execute_culture_air_interception(g, pid, plan);
        self.credit_orders(g, OrderStep::Air);
        // Hide our reserved interceptors and the fixed garrison from early
        // assignments. Restore their real readiness afterwards: holding is
        // no action, not an engine operation or a permanent readiness change.
        let mut held_readiness: Vec<_> = held_aircraft
            .iter()
            .chain(battery_garrison.iter())
            .chain(ground_air_cover.iter())
            .chain(anti_air_posts.iter())
            .filter_map(|uid| {
                let unit = g.units.get_mut(uid)?;
                let saved = (*uid, unit.moves_left, unit.attacks_left);
                unit.moves_left = 0.0;
                unit.attacks_left = 0;
                Some(saved)
            })
            .collect();
        // A direct kill is a local opportunity, not a new campaign objective.
        // Resolve those exact, positive exchanges before the remaining unit
        // loop runs, then rebuild once if the board changed so the force
        // picture does not retain a dead defender in its old group.
        //
        // `battle-planner` takes this seam over: the turn's kills are planned
        // jointly and verified on one clone, the wounded are rotated out,
        // and the planned units are marked so the ladder below leaves them
        // alone. The immediate-kill pass and `fire-plan` are its unplanned
        // predecessors and do not run beside it. Either version of the
        // family; version two adds the positions plan inside. See
        // `advanced/battle_planner.rs`.
        // `war-kills-the-bands-2`: the band hunt claims its bodies before the
        // battle is planned. Nothing with the version off. See
        // `advanced/band_hunt.rs`.
        // `owned_pass`: each pre-pass below runs under `one-owner-per-unit`
        // and credits its orders; with the gene off it is the pass and the
        // credit. See `advanced/unit_owner.rs`.
        let early_band_hunters = if self.war_kills_the_bands_2 && g.victory_conditions.culture {
            self.owned_pass(g, OrderStep::Hunts, |ai, g| {
                ai.plan_band_hunt(g, pid, plan, &BTreeSet::new())
            })
        } else {
            self.credit_orders(g, OrderStep::Hunts);
            BTreeSet::new()
        };
        // `stacked-shooter-steps-out`: a City Center where stacking blocks
        // a shooter, an enemy soldier in sight
        // nearby, keeps one shooter and steps the others beside it, before
        // the capital's shooters are called and the battle is planned.
        // Nothing with the gene off. See `advanced/stacked_shooter_steps_out.rs`.
        let (_, breached_keepers) =
            if self.stacked_shooter_steps_out && !self.base.minor && !self.base.barb {
                self.owned_pass(g, OrderStep::CentreGarrison, |ai, g| {
                    ai.unstack_city_centres(g, pid)
                })
            } else {
                self.credit_orders(g, OrderStep::CentreGarrison);
                (0, Vec::new())
            };
        for &uid in &breached_keepers {
            if let Some(unit) = g.units.get_mut(&uid) {
                held_readiness.push((uid, unit.moves_left, unit.attacks_left));
                unit.moves_left = 0.0;
                unit.attacks_left = 0;
            }
        }
        // `shooters-man-the-capital`: with a war party or a siege engine in
        // sight of the original capital, the called shooters take their
        // orders before the battle is planned and are held for the turn (the
        // plan, the later pre-passes and the ladder leave them where they
        // stand). Nothing with the gene off. See
        // `advanced/shooters_man_the_capital.rs`.
        let manning =
            if self.shooters_man_the_capital_active() && !self.base.minor && !self.base.barb {
                self.owned_pass(g, OrderStep::CentreGarrison, |ai, g| {
                    ai.plan_shooters_man_the_capital(g, pid)
                })
            } else {
                self.credit_orders(g, OrderStep::CentreGarrison);
                BTreeSet::new()
            };
        for uid in &manning {
            if let Some(unit) = g.units.get_mut(uid) {
                held_readiness.push((*uid, unit.moves_left, unit.attacks_left));
                unit.moves_left = 0.0;
                unit.attacks_left = 0;
            }
        }
        // The capital's posts get first choice. One unclaimed frontier
        // defender can then walk early enough to meet a visible prewar mass.
        let frontier_post = if !g.host_observed.is_empty()
            && g.turn >= 16
            && (g.turn <= 44
                || self.plays_planning_rules()
                || crate::mirror::modeled_major_player_count(g) == 2)
        {
            self.owned_pass(g, OrderStep::CentreGarrison, |ai, g| {
                ai.stage_native_frontier_prewar(g, pid, &held_readiness)
            })
        } else {
            self.credit_orders(g, OrderStep::CentreGarrison);
            None
        };
        if let Some(unit) = frontier_post.and_then(|uid| g.units.get_mut(&uid)) {
            held_readiness.push((unit.id, unit.moves_left, unit.attacks_left));
            unit.moves_left = 0.0;
            unit.attacks_left = 0;
        }
        // `defend-force-holds-the-city-2`: the soldiers this turn's posts may
        // take, before the planner's positions plan. Nothing with the version
        // off. See `advanced/defend_force_holds_the_city.rs`.
        self.preview_hold_members(g, pid);
        // Give the existing attack solvers the common objective first.
        // No civilian task or empire-wide commitment is rewritten.
        let empire_plan = plan;
        let column = self.capital_column(g, pid, plan);
        let plan = column.as_ref().map_or(plan, |force| &force.orders);
        // Last turn's approach earned a real capture. Check the new frame
        // before the kill plan or a rotation spends the finishing blow.
        let (early_taker, volley_taker) = if self.breach_assault_on(g)
            && self.breach_assault_closes_in
            && self.battle_planner_on()
        {
            let taken = self.owned_pass(g, OrderStep::SiegeDoctrine, |ai, g| {
                ai.close_breach_window(g, pid, plan, None)
            });
            let waiting = if taken.is_none() {
                self.volley_taker(g, pid, plan)
            } else {
                None
            };
            let waiting = waiting.and_then(|uid| {
                let u = g.units.get_mut(&uid)?;
                let readiness = (uid, u.moves_left, u.attacks_left);
                u.moves_left = 0.0;
                u.attacks_left = 0;
                Some(readiness)
            });
            (taken, waiting)
        } else {
            (None, None)
        };
        if let Some(uid) = early_taker {
            if let Some(unit) = g.units.get_mut(&uid) {
                held_readiness.push((uid, unit.moves_left, unit.attacks_left));
                unit.moves_left = 0.0;
                unit.attacks_left = 0;
            }
            self.rebuild_force_groups(g, pid, plan);
            self.force_groups_dirty = false;
        }
        if self.battle_planner_on() {
            if self.owned_pass(g, OrderStep::Positions, |ai, g| {
                ai.plan_battle(g, pid, plan)
            }) {
                self.rebuild_force_groups(g, pid, plan);
                self.force_groups_dirty = false;
            }
            self.fire_plan_orders = fire_plan::FirePlan::default();
        } else {
            self.credit_orders(g, OrderStep::Withdraw);
            let killed = if self.victory_planning {
                self.owned_pass(g, OrderStep::ImmediateKills, |ai, g| {
                    ai.prioritize_immediate_kills(g, pid, plan) > 0
                })
            } else {
                self.credit_orders(g, OrderStep::ImmediateKills);
                false
            };
            if killed {
                self.rebuild_force_groups(g, pid, plan);
                self.force_groups_dirty = false;
            }
            // `fire-plan`: this turn's kills, drawn once from the board the
            // unit loop is about to play, so the shooters that finish them go
            // first. Empty with the gene off. See `advanced/fire_plan.rs`.
            self.plan_fire(g, pid);
        }
        self.mark_gun_lethal_tiles(g, pid);
        if !self.base.gun_lethal_tiles.is_empty() {
            self.owned_pass(g, OrderStep::GunsOutOfReach, |ai, g| {
                ai.guns_step_out_of_reach(g, pid);
            });
        } else {
            self.credit_orders(g, OrderStep::GunsOutOfReach);
        }
        // Recheck both the volley and the capture after the field
        // battle. When the opportunity is gone, the unit is free.
        if let Some((uid, moves, attacks)) = volley_taker {
            if let Some(u) = g.units.get_mut(&uid) {
                u.moves_left = moves;
                u.attacks_left = attacks;
            }
        }
        let mut air_assault_units = self.owned_pass(g, OrderStep::Air, |ai, g| {
            ai.plan_air_city_assault(g, pid, plan)
        });
        air_assault_units.extend(early_taker);
        air_assault_units.extend(manning.iter().copied());
        air_assault_units.extend(frontier_post);
        // The early pass zeros readiness only until it is restored below.
        // A keeper must also skip the later tactical claims and unit loop:
        // even a melee attack can empty the centre if it kills its target.
        air_assault_units.extend(breached_keepers);
        if let Some(force) = &column {
            let advance = self.owned_pass(g, OrderStep::Reinforcement, |ai, g| {
                ai.advance_column(g, pid, force, &air_assault_units)
            });
            air_assault_units.extend(advance);
            let rebase = self.owned_pass(g, OrderStep::Air, |ai, g| {
                ai.rebase_column(g, pid, force, &air_assault_units)
            });
            air_assault_units.extend(rebase);
        }
        for (uid, moves, attacks) in held_readiness {
            if let Some(unit) = g.units.get_mut(&uid) {
                unit.moves_left = moves;
                unit.attacks_left = attacks;
            }
        }
        air_assault_units.extend(held_aircraft);
        air_assault_units.extend(battery_garrison);
        air_assault_units.extend(anti_air_posts);
        // A final war walks into every city standing open. Nothing outside
        // one. See `last_civ_standing/takers.rs`.
        if last_civ_standing::fights_the_final_war(g, pid) {
            let bombing = self.owned_pass(g, OrderStep::Air, |ai, g| {
                ai.final_war_bombing(g, pid, &air_assault_units)
            });
            air_assault_units.extend(bombing);
            let jumping_in = self.owned_pass(g, OrderStep::FallingCity, |ai, g| {
                ai.final_war_jump_in(g, pid, &air_assault_units)
            });
            air_assault_units.extend(jumping_in);
            let walking_in = self.owned_pass(g, OrderStep::FallingCity, |ai, g| {
                ai.final_war_walk_in(g, pid, &air_assault_units)
            });
            air_assault_units.extend(walking_in);
            let marching = self.owned_pass(g, OrderStep::Reinforcement, |ai, g| {
                ai.final_war_march(g, pid, &air_assault_units)
            });
            air_assault_units.extend(marching);
        }
        // `falling-city-calls-the-takers`: a falling city is taken, or its
        // nearest fit bodies close in. Nothing with the gene off. See
        // `advanced/falling_city_takers.rs`.
        let falling_takers = if self.falling_city_calls_the_takers_on(g) {
            self.owned_pass(g, OrderStep::FallingCity, |ai, g| {
                ai.plan_falling_city_takers(g, pid, plan, &air_assault_units)
            })
        } else {
            self.credit_orders(g, OrderStep::FallingCity);
            BTreeSet::new()
        };
        air_assault_units.extend(falling_takers);
        // The volley can open the objective before the rest of the train
        // forms up. Give one free melee unit the walk that earns a capture.
        if self.breach_assault_on(g) && self.breach_assault_closes_in {
            let taker = self.owned_pass(g, OrderStep::SiegeDoctrine, |ai, g| {
                ai.close_breach_window(g, pid, plan, Some(&air_assault_units))
            });
            air_assault_units.extend(taker);
        }
        // A local assault should not change the orders of the raiders,
        // the home guard, or the rest of the army and civilians.
        let plan = empire_plan;
        // `air-surge-2` raiders: spare surge cavalry pillage behind the wing.
        // Nothing is read outside a Domination surge at war. See
        // `advanced/air_surge/raids.rs`.
        // `invest-keeps-its-cavalry`: see `assess_sieges_before_the_raids`.
        self.assess_sieges_before_the_raids(g, pid, plan);
        let raiders = if self.air_surge_2
            && self.active_victory_target(g) == Some(VictoryTarget::Domination)
            && !self.air_surge_status.denial_elsewhere
        {
            self.owned_pass(g, OrderStep::Raids, |ai, g| {
                ai.plan_air_surge_raids(g, pid, plan, &air_assault_units)
            })
        } else {
            self.credit_orders(g, OrderStep::Raids);
            BTreeSet::new()
        };
        air_assault_units.extend(raiders);
        // A faithless Domination seat condemns the spreaders converting it.
        // See `advanced/air_surge/heretic_hunt.rs`.
        let hunters = if g.victory_conditions.religious && self.heretic_hunt_runs(g) {
            self.owned_pass(g, OrderStep::Hunts, |ai, g| {
                ai.plan_heretic_hunt(g, pid, &air_assault_units)
            })
        } else {
            self.credit_orders(g, OrderStep::Hunts);
            BTreeSet::new()
        };
        air_assault_units.extend(hunters);
        // `war-kills-the-bands`: an enemy Rock Band in reach is run down.
        // Nothing with the gene off. See `advanced/band_hunt.rs`.
        // Version two hunted before the battle (`early_band_hunters`).
        let band_hunters = if self.war_kills_the_bands_2 {
            self.credit_orders(g, OrderStep::Hunts);
            early_band_hunters
        } else {
            self.credit_orders(g, OrderStep::Hunts);
            BTreeSet::new()
        };
        air_assault_units.extend(band_hunters);
        // `war-raids-the-pads`: a decisive space racer's standing pads are
        // pillaged from the air or on foot. Nothing with the gene off. See
        // `advanced/launcher_war.rs`.
        let pad_raiders = if self.war_raids_the_pads_on(g) {
            self.owned_pass(g, OrderStep::Raids, |ai, g| {
                ai.plan_pad_raids(g, pid, plan, &air_assault_units)
            })
        } else {
            self.credit_orders(g, OrderStep::Raids);
            BTreeSet::new()
        };
        air_assault_units.extend(pad_raiders);
        // `pass-picket-2`: this turn's recon orders, drawn once from the
        // start-of-turn board so units planned in parallel agree on them.
        // Nothing is read with the gene off. See
        // `advanced/recon_disruption.rs`.
        self.recon_disruption_plan(g, pid);
        // `defend-force-holds-the-city`: every threatened city's posts, drawn
        // after every other claim of the turn. Nothing with the gene off. See
        // `advanced/defend_force_holds_the_city.rs`.
        if self.defend_hold_on() {
            let mut claimed: BTreeSet<u32> = air_assault_units.iter().copied().collect();
            claimed.extend(opening_recon_warrior);
            self.owned_pass(g, OrderStep::DefendHold, |ai, g| {
                ai.hold_the_cities(g, pid, &claimed)
            });
        }
        // Safe wartime pillaging and naval coastal raiding across all lanes,
        // after battle-planner kills/positions, city captures, air assaults,
        // and threatened-city holds. See `advanced/war_pillage.rs`.
        let war_pillagers = self.owned_pass(g, OrderStep::Raids, |ai, g| {
            ai.plan_war_pillaging(g, pid, plan, &air_assault_units)
        });
        air_assault_units.extend(war_pillagers);
        let mut ids = g.player_unit_ids(pid);
        ids.retain(|uid| {
            !settled_first.contains(uid)
                && Some(*uid) != opening_recon_warrior
                && !air_assault_units.contains(uid)
                && !evacuated_aircraft.contains(uid)
        });
        if ids.len() > 1 {
            let mut keyed: Vec<((u32, u8, u32), u32)> = ids
                .iter()
                .map(|&uid| {
                    let u = &g.units[&uid];
                    let spec = &g.rules.units[u.kind];
                    let order: u8 = match u.kind.as_str() {
                        "settler" => 0,
                        "builder" | "naturalist" | "archaeologist" => 1,
                        "trader" => 2,
                        "missionary" | "rock_band" => 3,
                        _ if spec.has_ranged_attack() && !spec.siege => 4,
                        _ if spec.siege => 5,
                        _ => 6,
                    };
                    // Zero for every unit with `fire-plan` off: the shipped key.
                    ((self.fire_plan_rank(uid), order, uid), uid)
                })
                .collect();
            keyed.sort_unstable();
            ids.clear();
            ids.extend(keyed.into_iter().map(|(_, uid)| uid));
        }
        let pool = self
            .work_pool
            .clone()
            .filter(|_| !self.journal().is_recording());
        let mut cursor = 0;
        while cursor < ids.len() {
            let uid = ids[cursor];
            if pool.is_none() || !self.unit_uses_general_planner(g, uid) {
                let took_a_turn = self.advance_unit_serial(
                    g,
                    pid,
                    uid,
                    plan,
                    religious_offensive,
                    decline_settlers,
                );
                if !took_a_turn {
                    self.stand_down(g, pid, uid);
                }
                cursor += 1;
                continue;
            }

            let end = (cursor + 1..ids.len())
                .find(|index| !self.unit_uses_general_planner(g, ids[*index]))
                .unwrap_or(ids.len());
            let batch = ids[cursor..end].to_vec();
            if batch.len() == 1 {
                let took_a_turn = self.advance_unit_serial(
                    g,
                    pid,
                    uid,
                    plan,
                    religious_offensive,
                    decline_settlers,
                );
                if !took_a_turn {
                    self.stand_down(g, pid, uid);
                }
                cursor = end;
                continue;
            }

            let pool = pool.as_ref().expect("parallel unit batch has a pool");
            let batch_ids = Arc::new(batch.clone());
            self.base.prepare_patrol_posts(g, pid, &batch);
            let plan_snapshot = plan.clone();
            let active = pool.threads().min(batch.len());
            let states = (0..active)
                .map(|_| (g.speculative_clone(), self.clone()))
                .collect::<Vec<_>>();
            let intents = pool.map_stateful(batch.len(), states, move |(game, ai), indices| {
                indices
                    .map(|index| {
                        let mut branch = game.speculative_clone();
                        let mut planner = ai.clone();
                        let intent = planner.plan_general_unit_turn(
                            &mut branch,
                            pid,
                            batch_ids[index],
                            &plan_snapshot,
                            decline_settlers,
                        );
                        (index, intent)
                    })
                    .collect()
            });
            self.apply_unit_intents(
                g,
                pid,
                &batch,
                intents,
                plan,
                UnitTurnFlags {
                    religious_offensive,
                    decline_settlers,
                },
            );
            cursor = end;
        }
        // `stacked-soldiers-step-apart`: soldiers of ours the passes above
        // left on one tile step apart, so the host can take a hold for each.
        // Nothing with the gene off. See
        // `advanced/stacked_soldiers_step_apart.rs`.
        self.step_stacked_soldiers_apart(g, pid);
        self.settler_targets
            .retain(|uid, _| g.units.contains_key(uid));
        self.settler_guards
            .retain(|settler, guard| g.units.contains_key(settler) && g.units.contains_key(guard));
        self.settler_sea_guards
            .retain(|settler, guard| g.units.contains_key(settler) && g.units.contains_key(guard));
        self.settler_escort_journeys.retain(|settler, journey| {
            g.units.contains_key(settler)
                && self.settler_targets.get(settler) == Some(&journey.target)
        });
        self.guard_wait.retain(|uid, _| g.units.contains_key(uid));
        self.settler_stalls
            .retain(|uid, _| g.units.contains_key(uid));
        self.settler_blocked_turns
            .retain(|uid, _| g.units.contains_key(uid));
        self.settler_avoid
            .retain(|uid, _| g.units.contains_key(uid));
        self.settler_closest
            .retain(|uid, _| g.units.contains_key(uid));
        self.settler_walk_started
            .retain(|uid, _| g.units.contains_key(uid));
        self.settler_walk_clock
            .retain(|uid, _| g.units.contains_key(uid));
        self.settler_idle_streak
            .retain(|uid, _| g.units.contains_key(uid));
        self.settler_stranded_at
            .retain(|uid, _| g.units.contains_key(uid));
        self.settler_relaxed_targets
            .retain(|uid, _| g.units.contains_key(uid));
        self.stalled_settler_floor
            .retain(|uid, _| g.units.contains_key(uid));
        self.settler_walk_plans
            .retain(|uid, _| g.units.contains_key(uid));
        self.builder_targets
            .retain(|uid, _| g.units.contains_key(uid));
        self.builder_avoid
            .retain(|uid, _| g.units.contains_key(uid));
        // A host-refused step first asks for a detour. Only sites with no
        // remaining route are deferred, and only for the refusal's lifetime.
        self.retire_frozen_settler_targets(g);
        // `camp-stall-goes-home`: did each camp's party stand beside its
        // guarded camp this pass, and strike it? Nothing with the gene off.
        // See `advanced/camp_stall_goes_home.rs`.
        self.observe_camp_stalls(g, pid, pass_begins);
    }

    /// Retain reachable city sites across replans; a remembered refusal must
    /// not retire every new target for thirty turns without attempting it.
    pub(super) fn retire_frozen_settler_targets(&mut self, g: &Game) {
        if !self.live_move_refusal_break {
            return;
        }
        let frozen: Vec<u32> = self
            .settler_targets
            .keys()
            .copied()
            .filter(|uid| {
                self.base.move_refusal_blocked(g, *uid)
                    && self
                        .settler_refusal_waypoint(g, *uid, self.settler_targets[uid])
                        .is_none()
            })
            .collect();
        for uid in frozen {
            let Some(target) = self.settler_targets.remove(&uid) else {
                continue;
            };
            self.settler_relaxed_targets.remove(&uid);
            self.settler_dead_sites
                .entry(uid)
                .or_default()
                .insert(target, self.base.move_refusal_blocks[&uid].1);
            think!(self.journal(), Expansion, Detail,
                   "Settler retires a destination the host will not walk it toward";
                   "no route avoids the step refused on consecutive turns without the unit \
                    moving, so {target:?} is set aside and a fresh site is chosen";
                   target);
        }
    }
}

#[cfg(test)]
#[path = "units/surprise_garrison_tests.rs"]
mod surprise_garrison_tests;
