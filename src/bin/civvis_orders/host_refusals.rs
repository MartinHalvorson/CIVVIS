//! What the host refused, so the order channel stops asking.
//!
//! Move refusals: a unit's move the host turned down, the attempt and the
//! frontier probe behind it, the production lease a fortifying queue
//! holds, and `HostMoveRefusals`, which routes later moves around a refused
//! step. Order refusals: the strike count and cooldown before an order is
//! withheld (`ORDER_REFUSAL_STRIKES`, `ORDER_REFUSAL_COOLDOWN_TURNS`), the
//! identity an order is remembered by, `HostOrderRefusals` with its
//! records, and the two filters the turn applies (`withhold_refused_orders`,
//! `defer_host_peace_retries`).
//!
//! Moved verbatim out of `civvis_orders.rs` (2026-11-05), which re-exports
//! everything here, so every path is unchanged. Items the rest of the binary
//! uses are `pub(super)`; the code is otherwise unchanged.

use super::*;

#[path = "host_refusals/discarded_rebase.rs"]
mod discarded_rebase;
#[path = "host_refusals/empty_queue.rs"]
mod empty_queue;
#[path = "host_refusals/focus_rollback.rs"]
mod focus_rollback;

/// Plots the host will not walk a unit onto, learned from moves that went
/// nowhere.
///
/// ★★★★ AN ACCEPTED MOVE THAT NEVER MOVES IS THE MIRROR'S BLIND SPOT. The
/// mirror marks unrevealed plots within the frontier depth as traversable so
/// exploration and expansion can aim outward, and Civilization VI accepts a
/// `MOVE_TO` toward one without a `move_refused` — then, if the plot is really
/// ice, ocean or a mountain behind a hill, walks the unit nowhere. Run
/// civvis-20260816T093036Z: the only Scout stood on (12,12) from t13 to t49
/// ordered `MOVE_TO (9,11)` on 28 consecutive turns; 193 plots revealed by t50.
/// #1735 retires an exploration GOAL the unit stands still for, but the goal
/// varied while the coalesced first step through (9,11) did not, so nothing
/// fired. The host receives a coalesced destination, but CIVVIS still knows
/// each local step that led there. A unit that never starts a long route first
/// retries that exact speculative step; only if Firaxis names that probe an
/// impossible path (or an older host supplies no reason) does it become
/// unwalkable. `cannot_start`, a zone of control, a friendly stack, and an
/// exhausted move allowance are all facts about the moment, not the terrain.
/// The mirror then stops assuming only proved-dead ground is traversable, and
/// every path — exploration, settlers, the army — routes around it. Revealed
/// terrain is never overridden: once the plot is seen, its real terrain governs.
#[derive(Clone, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct HostUnitOrderKey {
    pub(super) verb: String,
    pub(super) pos: Option<(i32, i32)>,
    // A production contribution is a different action only after a new
    // authoritative charge count, not merely another same-turn frame.
    pub(super) builder_charges: Option<i32>,
}

#[derive(Clone)]
struct SameTurnBuilderWork {
    frame: u32,
    site: Option<(i32, i32)>,
    verb: String,
}

#[derive(Clone)]
enum ProductionFocus {
    Requested,
    FinishRequested,
    Starved,
}

#[derive(Clone, Default)]
pub(super) struct HostMoveRefusals {
    /// The last `MOVE_TO` sent per host unit: where it stood, the long
    /// destination sent to Firaxis, the first unknown local step, and the turn.
    pub(super) sent: std::collections::BTreeMap<i64, HostMoveAttempt>,
    /// A first unknown hop from a long route the host did not begin. It must
    /// become the next exact `MOVE_TO` before terrain is declared dead.
    pub(super) pending_probes: std::collections::BTreeMap<i64, HostFrontierProbe>,
    /// Speculative plots proved unwalkable, in host offset coordinates.
    pub(super) dead: std::collections::BTreeSet<(i32, i32)>,
    /// Unit orders already emitted during the current turn, keyed by host unit.
    /// Same-turn frames can still carry the previous frame's positions, so an
    /// identical movement command is a replay of a request the host has already
    /// consumed rather than a new route decision.
    pub(super) same_turn_orders:
        std::collections::BTreeMap<i64, std::collections::BTreeSet<HostUnitOrderKey>>,
    /// Turn-ending Builder work operations (`IMPROVE:*`, `REMOVE_FEATURE`,
    /// `HARVEST_RESOURCE`, `PLANT_FOREST`, `CLEAR_CONTAMINATION`, `EXCAVATE`,
    /// `DESIGNATE_PARK`) already issued this turn (`(site, verb)`). In Civ VI
    /// (`Base/Assets/Gameplay/Data/UnitOperations.xml`), these consume all
    /// remaining movement; if an intermediate replan frame fires while the
    /// queued work order is still pending behind its walk, a fresh `MOVE_TO`
    /// only hits `move_unit_spent` / `move_no_moves_this_turn`. Cleared if the
    /// host explicitly reports refusing that site/verb.
    same_turn_builder_work: std::collections::BTreeMap<i64, SameTurnBuilderWork>,
    /// `MOVE_TO`s sent this turn onto a plot another of our units stood on,
    /// with the plot each was sent from. The host silently drops such a
    /// request while the occupant is still there, even when the occupant was
    /// ordered off first: across 16 live logs (2026-11-10), 841 units stayed
    /// put with their movement unspent while the unit ahead of them left.
    /// Removing an entry spends the one retry `release_chained_move` allows.
    pub(super) same_turn_chained_moves: std::collections::BTreeMap<(i64, (i32, i32)), (i32, i32)>,
    /// Units that already received a movement or combat order in an earlier
    /// frame of the current host turn (`MOVE_TO`, `CAPTURE`, `SWAP`, `ATTACK`,
    /// `RANGE_ATTACK`, `AIR_ATTACK`, `PILLAGE`), mapped to the earliest frame
    /// they were issued on. Even when an intermediate replan frame still
    /// exports stale `moves == max_moves` while `activity` reads `operation`,
    /// Civ VI cannot start a fresh `FORTIFY` after a same-turn move or attack.
    pub(super) same_turn_moved_units: std::collections::BTreeMap<i64, u32>,
    /// The diplomacy arm also has one working deal per rival and keeps an ask
    /// pending or cooling down across same-turn frames. An identical
    /// `sell`/`buy` in a later frame therefore cannot be a new deal request.
    same_turn_deal_orders: std::collections::BTreeSet<i64>,
    /// `CivvisMuseumSwaps.lastTurn` allows at most one Great Work transfer
    /// per turn across all replan frames, including an evacuation.
    same_turn_museum_swap_sent: bool,
    /// A release on the opening board can reflect changes since last turn.
    /// Only a focus tried and released in this turn tests today's workers.
    same_turn_focus: std::collections::BTreeMap<i64, ProductionFocus>,
    focus_trials: focus_rollback::Trials,
    /// A failed long route gets individually planned steps on the next turn.
    /// This does not label known terrain impassable after a transient failure.
    pub(super) local_retry: std::collections::BTreeMap<i64, (u32, (i32, i32))>,
    /// The first city production request emitted during the current turn,
    /// keyed by Civilization VI city id. Production is a replacement operation:
    /// a later same-turn request competes with the queue already sent to the
    /// host, even when it asks for a different item. Retain its item and frame
    /// so only a refused queue or a fresh observed Wall handoff can replace it.
    pub(super) same_turn_production_orders: std::collections::BTreeMap<i64, HostProductionLease>,
    pub(super) same_turn: Option<u32>,
    /// Fog the host refused to enter because the move would start a war.
    pub(super) closed_ground: closed_ground::Ledger,
    /// `asks-go-once-a-turn`: the diplomatic asks, deals and Trader routes
    /// already sent this host turn. Empty with the gene off. See
    /// `asks_once_a_turn`.
    pub(super) asks: asks_once_a_turn::Asks,
    /// `attack-goes-once-a-turn`: the melee ATTACKs already sent this host
    /// turn. Empty with the gene off. See `attack_once_a_turn`.
    pub(super) attacks: attack_once_a_turn::Attacks,
    /// Naval firing approaches the host stopped short this turn.
    pub(super) stalled_shots: Vec<attack_once_a_turn::StalledShot>,
    /// `purchases-and-founds-go-once-a-turn`: the last frame that bought
    /// with Gold this host turn, and the FOUND_CITYs already sent. Empty with
    /// the gene off. See `purchases_and_founds_once_a_turn`.
    pub(super) purchases_and_founds: purchases_and_founds_once_a_turn::PurchasesAndFounds,
}

#[derive(Clone, Copy)]
pub(super) struct HostMoveAttempt {
    pub(super) from: (i32, i32),
    pub(super) destination: (i32, i32),
    /// The first unrevealed step CIVVIS simulated before coalescing the whole
    /// path into `destination`, or that destination for a fully revealed route.
    /// It is the actionable feedback target when the host never starts the
    /// route at all.
    frontier_step: (i32, i32),
    pub(super) turn: u32,
    frame: u32,
}

#[derive(Clone, Copy)]
pub(super) struct HostFrontierProbe {
    pub(super) from: (i32, i32),
    pub(super) target: (i32, i32),
}

#[derive(Clone)]
pub(super) struct HostProductionLease {
    pub(super) verb: String,
    pub(super) frame: u32,
}

impl HostMoveRefusals {
    /// Drop stale unit, deal, and city-production replays from one turn.
    ///
    /// The host may apply a queued move before the next exported frame catches
    /// up. CIVVIS then plans from the old tile and emits the same `MOVE_TO`
    /// again; the host records that as `from == destination` / `move_refused`.
    /// Waiting for the next turn is the only useful retry because this frame has
    /// no newer authoritative position. FORTIFY, civilian CAPTURE and SWAP have
    /// the same stale-state failure mode (a swap re-derived from the old frame
    /// is aimed at the tile the unit has already taken). The diplomacy arm has the same shape:
    /// its pending/cooldown guards mean a repeated deal order can only be
    /// refused again. City production is also a single host queue: once the
    /// first `produce` request has left, a later same-turn request can only
    /// replace or be refused against that queue. A fresh host readback may
    /// hand a non-fortified queue to Walls once, without reopening routine
    /// production churn. Attack orders are deliberately
    /// excluded: a fresh combat frame may legitimately finish the same target.
    ///
    /// `ours` is repaired when a later production choice is dropped. The map is
    /// consulted before the next frame's speculative board is built; leaving the
    /// discarded choice there would make the host's still-running queue look
    /// foreign and cause another unnecessary replan.
    pub(super) fn suppress_same_turn_replays(
        &mut self,
        orders: &mut Vec<Order>,
        state: &civvis::mirror::StateSnapshot,
        ours: &mut std::collections::BTreeMap<i64, String>,
    ) -> usize {
        if self.same_turn != Some(state.turn) {
            self.same_turn = Some(state.turn);
            self.same_turn_orders.clear();
            self.same_turn_builder_work.clear();
            self.same_turn_chained_moves.clear();
            self.same_turn_moved_units.clear();
            self.same_turn_deal_orders.clear();
            self.same_turn_museum_swap_sent = false;
            self.same_turn_focus.clear();
            self.focus_trials.begin_turn(state.turn);
            self.same_turn_production_orders.clear();
        }
        // A planner may revise a queue several times before this batch is
        // sent (for example, restoring a military build after an economic
        // pass). Only its final choice should acquire the host-turn lease.
        // Later calls keep the sent choice except for a refused queue or
        // an observed non-fortified queue handing off to Walls.
        let final_production: std::collections::BTreeMap<_, _> = orders
            .iter()
            .enumerate()
            .filter(|(_, order)| order.kind == "produce" && order.verb.is_some())
            .filter_map(|(index, order)| order.subject.map(|city| (city, index)))
            .collect();
        let before = orders.len();
        let mut index = 0;
        orders.retain(|order| {
            let keep = order.kind != "produce"
                || order.verb.is_none()
                || order
                    .subject
                    .is_none_or(|city| final_production[&city] == index);
            index += 1;
            keep
        });
        let frame = state.frame;
        let mut dropped = before - orders.len();
        let mut planned_move_dest: std::collections::BTreeMap<i64, (i32, i32)> =
            std::collections::BTreeMap::new();
        let mut suppressed_move_units: std::collections::BTreeSet<i64> =
            std::collections::BTreeSet::new();
        orders.retain(|order| {
            if order.kind == "produce" {
                if let (Some(city), Some(verb)) = (order.subject, order.verb.as_deref()) {
                    let first = match self.same_turn_production_orders.entry(city) {
                        std::collections::btree_map::Entry::Vacant(entry) => {
                            let selected = verb.to_string();
                            entry.insert(HostProductionLease {
                                verb: selected.clone(),
                                frame: state.frame,
                            });
                            // Keep the helper self-contained as well as safe
                            // for the normal translation path, which records
                            // this before reaching the filter.
                            ours.insert(city, selected);
                            None
                        }
                        std::collections::btree_map::Entry::Occupied(mut entry) => {
                            let refused = state.refused_production.get(&city);
                            if entry.get().verb != verb
                                && (refused.is_some_and(|items| {
                                    items.contains(&entry.get().verb) && !items.contains(verb)
                                }) || same_turn_wall_handoff(state, city, entry.get(), verb))
                            {
                                entry.insert(HostProductionLease {
                                    verb: verb.to_string(),
                                    frame: state.frame,
                                });
                                ours.insert(city, verb.to_string());
                                None
                            } else {
                                Some(entry.get().verb.clone())
                            }
                        }
                    };
                    if let Some(first) = first {
                        // A production order replaces the city's queue. The
                        // retained request remains authoritative for this host
                        // turn, including when the replan is still frame 0.
                        ours.insert(city, first);
                        dropped += 1;
                        return false;
                    }
                }
            }

            if order.kind == "city_focus" && self.redundant_production_focus(order, state) {
                dropped += 1;
                return false;
            }

            let Some(unit) = order.subject else {
                return true;
            };
            let Some(verb) = order.verb.as_deref() else {
                return true;
            };
            if order.kind == "unit"
                && frame > 0
                && self.same_turn_builder_work.get(&unit).is_some_and(|work| {
                    work.frame < frame
                        && !builder_work_was_refused(state, unit, work.site, &work.verb)
                })
                && (matches!(verb, "MOVE_TO" | "CAPTURE" | "FORTIFY" | "SWAP")
                    || is_turn_ending_builder_work(verb))
            {
                if verb == "MOVE_TO" {
                    suppressed_move_units.insert(unit);
                }
                dropped += 1;
                return false;
            }
            if order.kind == "unit"
                && (matches!(
                    verb,
                    "MOVE_TO"
                        | "CAPTURE"
                        | "FORTIFY"
                        | "SWAP"
                        | "REBASE"
                        | "PATROL"
                        | "PRIORITY_TARGET"
                        // A queued rail already names its destination. Repeating
                        // the same request on three boards of turn 181 invoked
                        // a ten-turn cooldown after a single turn of refusals.
                        | "BUILD_RAILROAD"
                        | "BUILD_ROAD"
                        | "PILLAGE_ROUTE"
                        | "REPAIR_ROUTE"
                        | "CONTRIBUTE_DISTRICT"
                        | "CONTRIBUTE_BUILDING"
                        | "CONTRIBUTE_WONDER"
                ) || verb.starts_with("REMOVE_IMPROVEMENT:"))
            {
                let contribution = matches!(
                    verb,
                    "CONTRIBUTE_DISTRICT" | "CONTRIBUTE_BUILDING" | "CONTRIBUTE_WONDER"
                );
                let key = HostUnitOrderKey {
                    verb: verb.to_string(),
                    pos: order.pos,
                    builder_charges: if contribution {
                        state
                            .units
                            .iter()
                            .find(|actor| actor.id == unit)
                            .and_then(|actor| actor.build_charges)
                    } else {
                        None
                    },
                };
                let seen = self.same_turn_orders.entry(unit).or_default();
                let duplicate = !seen.insert(key);
                if verb == "MOVE_TO" && !duplicate {
                    self.note_chained_move(unit, order.pos, state);
                }
                let retry = verb == "MOVE_TO"
                    && duplicate
                    && self.release_chained_move(unit, order.pos, state);
                if (frame > 0 || contribution) && duplicate && !retry {
                    if verb == "MOVE_TO" {
                        suppressed_move_units.insert(unit);
                    }
                    dropped += 1;
                    return false;
                }
                if verb == "MOVE_TO" {
                    suppressed_move_units.remove(&unit);
                    if let Some(dest) = order.pos {
                        planned_move_dest.insert(unit, dest);
                    }
                }
            } else if order.kind == "unit"
                && (matches!(
                    verb,
                    "SPREAD_RELIGION"
                        | "CONDEMN_HERETIC"
                        | "RELIGIOUS_HEAL"
                        | "REMOVE_HERESY"
                        | "LAUNCH_INQUISITION"
                        | "CONVERT_BARBARIANS"
                        | "ACTIVATE_GREAT_PERSON"
                        | "TOURISM_BOMB"
                ) || verb.starts_with("EVANGELIZE_BELIEF:"))
            {
                // Parameterless turn-ending operations (`UnitOperations.xml:104`
                // `SPREAD_RELIGION`, `UnitCommands.xml:47` `CONDEMN_HERETIC`,
                // `UNITCOMMAND_ACTIVATE_GREAT_PERSON`, `UNITOPERATION_TOURISM_BOMB`,
                // `UNITOPERATION_EVANGELIZE_BELIEF`, etc.) act on the tile the
                // unit stands on or walks onto in this frame. Re-sending them
                // on a later replan frame for the same effective site — or after
                // their preceding `MOVE_TO` was just suppressed — only hits
                // `cannot_SPREAD_RELIGION` / `ACTIVATE_GREAT_PERSON` (moves 0) /
                // `religion_choice_pending` / `unit_gone` or cancels an in-flight
                // `CONDEMN_HERETIC` ledger witness. A fresh `MOVE_TO` to a
                // different plot stays eligible.
                if suppressed_move_units.contains(&unit) {
                    dropped += 1;
                    return false;
                }
                let site = order
                    .pos
                    .or_else(|| planned_move_dest.get(&unit).copied())
                    .or_else(|| own_unit(state, unit).map(|actor| (actor.x, actor.y)));
                let dedup_verb = if verb.starts_with("EVANGELIZE_BELIEF:") {
                    "EVANGELIZE_BELIEF"
                } else {
                    verb
                };
                let key = HostUnitOrderKey {
                    verb: dedup_verb.to_string(),
                    pos: site,
                    builder_charges: None,
                };
                let seen = self.same_turn_orders.entry(unit).or_default();
                let duplicate = !seen.insert(key);
                if frame > 0 && duplicate {
                    dropped += 1;
                    return false;
                }
            } else if order.kind == "unit" && is_turn_ending_builder_work(verb) {
                if suppressed_move_units.contains(&unit) {
                    dropped += 1;
                    return false;
                }
                let site = order
                    .pos
                    .or_else(|| planned_move_dest.get(&unit).copied())
                    .or_else(|| own_unit(state, unit).map(|actor| (actor.x, actor.y)));
                self.same_turn_builder_work.insert(
                    unit,
                    SameTurnBuilderWork {
                        frame,
                        site,
                        verb: verb.to_string(),
                    },
                );
            }

            if matches!(
                order.kind,
                "writing_evacuation" | "museum_swap" | "palace_rehang" | "move_product"
            ) {
                if self.same_turn_museum_swap_sent {
                    dropped += 1;
                    return false;
                }
                self.same_turn_museum_swap_sent = true;
                return true;
            }

            if matches!(order.kind, "sell" | "buy") {
                // Buy and sell share the host's single working deal per rival.
                // Different items in the same frame still compete for it.
                if !self.same_turn_deal_orders.insert(unit) {
                    dropped += 1;
                    return false;
                }
            }
            true
        });
        dropped
    }

    /// Forget a production order of this turn that was withheld after all. Planned
    /// ahead of the turn, it asked a busy city to switch. By the time the turn
    /// opens that city can stand idle, and then the same order has to go out.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(super) fn keep_issued_production(&mut self, issued: &[IssuedOrder]) {
        self.same_turn_production_orders.retain(|city, lease| {
            issued.iter().any(|order| {
                order.kind == "produce"
                    && order.subject == Some(*city)
                    && order.verb.as_ref() == Some(&lease.verb)
            })
        });
    }

    /// Releasing the governor's focus restores the earlier surplus. That
    /// restored Food is no evidence that focusing again will feed the city.
    fn redundant_production_focus(
        &mut self,
        order: &Order,
        state: &civvis::mirror::StateSnapshot,
    ) -> bool {
        let Some(id) = order.subject else {
            return false;
        };
        match order.verb.as_deref() {
            Some("RELEASE_PRODUCTION") => {
                let Some(attempt) = self.same_turn_focus.get_mut(&id) else {
                    return false;
                };
                if state.cities.iter().any(|city| {
                    city.id == id
                        && city.production_focus_managed == Some(true)
                        && city.production_favored == Some(true)
                        && city.food_surplus.is_finite()
                        && city.food_surplus < 0.0
                }) {
                    *attempt = ProductionFocus::Starved;
                    self.focus_trials.release(state, id);
                }
                false
            }
            Some("FAVOR_PRODUCTION_FINISH") => {
                // Later frames can still show the original workers while
                // the governor processes the first request. Try once per city.
                let attempt = self
                    .same_turn_focus
                    .entry(id)
                    .or_insert(ProductionFocus::Requested);
                if matches!(attempt, ProductionFocus::Requested) {
                    *attempt = ProductionFocus::FinishRequested;
                    false
                } else {
                    true
                }
            }
            Some(
                verb @ ("FAVOR_PRODUCTION" | "FAVOR_PRODUCTION_CAPPED" | "FAVOR_PRODUCTION_WONDER"),
            ) => {
                if matches!(
                    self.same_turn_focus.get(&id),
                    Some(ProductionFocus::Starved)
                ) || self.focus_trials.repeat(state, id, verb)
                {
                    return true;
                }
                self.same_turn_focus
                    .entry(id)
                    .or_insert(ProductionFocus::Requested);
                false
            }
            _ => false,
        }
    }

    /// Remember a `MOVE_TO` sent onto a plot another of our units stands on.
    fn note_chained_move(
        &mut self,
        unit: i64,
        to: Option<(i32, i32)>,
        state: &civvis::mirror::StateSnapshot,
    ) {
        let (Some(to), Some(stands)) = (to, state.units.iter().find(|u| u.id == unit)) else {
            return;
        };
        if state.units.iter().any(|u| u.id != unit && (u.x, u.y) == to) {
            self.same_turn_chained_moves
                .insert((unit, to), (stands.x, stands.y));
        }
    }

    /// Whether this repeat of a chained `MOVE_TO` should go out after all: the
    /// unit has not moved and its destination has cleared. That frame shows
    /// the occupant gone, so it is not the stale frame the replay filter is
    /// for. Allowed once, so a move the host still refuses cannot repeat.
    fn release_chained_move(
        &mut self,
        unit: i64,
        to: Option<(i32, i32)>,
        state: &civvis::mirror::StateSnapshot,
    ) -> bool {
        let Some(to) = to else {
            return false;
        };
        let cleared = self.chained_move_has_cleared(unit, to, state);
        if cleared {
            self.same_turn_chained_moves.remove(&(unit, to));
        }
        cleared
    }

    fn chained_move_has_cleared(
        &self,
        unit: i64,
        to: (i32, i32),
        state: &civvis::mirror::StateSnapshot,
    ) -> bool {
        let Some(&from) = self.same_turn_chained_moves.get(&(unit, to)) else {
            return false;
        };
        state
            .units
            .iter()
            .any(|u| u.id == unit && (u.x, u.y) == from)
            && !state.units.iter().any(|u| u.id != unit && (u.x, u.y) == to)
    }

    /// Send again every chained move whose plot has cleared and whose unit has
    /// no order in this frame. A replan frame often covers only the units near
    /// new information, so the follower of a chain may never be proposed
    /// again: on the first five games with the retry, 83 of 87 chained moves
    /// still lost got no second order at all. Returns how many went out.
    pub(super) fn resend_cleared_chained_moves(
        &mut self,
        orders: &mut Vec<Order>,
        state: &civvis::mirror::StateSnapshot,
    ) -> usize {
        if state.frame == 0 {
            return 0;
        }
        let cleared: Vec<(i64, (i32, i32))> = self
            .same_turn_chained_moves
            .keys()
            .copied()
            .filter(|(unit, to)| {
                !orders
                    .iter()
                    .any(|order| order.kind == "unit" && order.subject == Some(*unit))
                    && self.chained_move_has_cleared(*unit, *to, state)
            })
            .collect();
        for (unit, to) in &cleared {
            self.same_turn_chained_moves.remove(&(*unit, *to));
            orders.push(Order {
                kind: "unit",
                subject: Some(*unit),
                verb: Some("MOVE_TO".to_string()),
                pos: Some(*to),
            });
        }
        cleared.len()
    }

    /// Compare this turn's positions with last turn's orders and the verifier's
    /// exact movement readback. Never borrow a denial from another waypoint.
    pub(super) fn observe(
        &mut self,
        state: &civvis::mirror::StateSnapshot,
        moves: &super::host_move_refusal::Readbacks,
    ) {
        use super::host_move_refusal::{Feedback, Key};
        self.local_retry.retain(|_, (turn, _)| *turn >= state.turn);
        let sent = std::mem::take(&mut self.sent);
        for (unit, attempt) in sent {
            // The ladder asks several times per turn; a same-turn frame cannot
            // judge last frame's move yet, so keep it for the turn that can.
            if state.turn <= attempt.turn {
                self.sent.insert(unit, attempt);
                continue;
            }
            if state.turn != attempt.turn.saturating_add(1) {
                self.pending_probes.remove(&unit);
                continue;
            }
            let Some(now) = state.units.iter().find(|u| u.id == unit) else {
                self.pending_probes.remove(&unit);
                continue;
            };
            let feedback = moves.get(&Key {
                turn: attempt.turn,
                frame: attempt.frame,
                unit,
                to: attempt.destination,
            });
            if (now.x, now.y) == attempt.from
                && attempt.from != attempt.destination
                && matches!(feedback, Some(Feedback::NoopNoPath | Feedback::NoPath))
            {
                self.local_retry.insert(unit, (state.turn, attempt.from));
            }
            if (now.x, now.y) != attempt.from || attempt.from == attempt.destination {
                self.pending_probes.remove(&unit);
            } else if attempt.destination == attempt.frontier_step {
                // This was already the exact local step, rather than a long
                // route containing it. A named no-op distinguishes an
                // impassable route from a temporarily unavailable operation.
                self.pending_probes.remove(&unit);
                if matches!(feedback, Some(Feedback::NoopNoPath | Feedback::Impassable)) {
                    self.dead.insert(attempt.frontier_step);
                }
            } else {
                self.pending_probes.insert(
                    unit,
                    HostFrontierProbe {
                        from: attempt.from,
                        target: attempt.frontier_step,
                    },
                );
            }
        }
    }

    /// Replace a repeated long move with the one unknown hop the host just
    /// failed to begin. This keeps healthy paths coalesced at full speed and
    /// gathers exact terrain evidence only on a failed route.
    pub(super) fn cap_pending_frontier_moves(
        &mut self,
        orders: &mut [Order],
        state: &civvis::mirror::StateSnapshot,
        first_unknown_steps: &std::collections::BTreeMap<i64, (i32, i32)>,
    ) -> usize {
        let pending = std::mem::take(&mut self.pending_probes);
        let mut capped = 0;
        for (unit, probe) in pending {
            let still_at_from = state
                .units
                .iter()
                .find(|candidate| candidate.id == unit)
                .is_some_and(|candidate| (candidate.x, candidate.y) == probe.from);
            if !still_at_from {
                continue;
            }
            // A replan that chose a different opening is already escaping the
            // failed route. Do not overwrite its tactical judgment with stale
            // exploration feedback.
            if first_unknown_steps.get(&unit) != Some(&probe.target) {
                continue;
            }
            if let Some(order) = orders.iter_mut().find(|order| {
                order.kind == "unit"
                    && order.subject == Some(unit)
                    && order.verb.as_deref() == Some("MOVE_TO")
                    && order.pos.is_some()
            }) {
                if order.pos != Some(probe.target) {
                    order.pos = Some(probe.target);
                    capped += 1;
                }
                self.pending_probes.insert(unit, probe);
            }
        }
        capped
    }

    /// Remember where each `MOVE_TO` in `orders` sends which host unit from.
    ///
    /// `frontier_steps` comes from the uncoalesced action log. It identifies the
    /// first unknown hop along an otherwise long host route; a one-step or fully
    /// revealed route falls back to its final destination, preserving the ordinary
    /// refusal behaviour.
    pub(super) fn record(
        &mut self,
        orders: &[Order],
        state: &civvis::mirror::StateSnapshot,
        frontier_steps: &std::collections::BTreeMap<i64, (i32, i32)>,
    ) {
        // A sequenced turn can carry a second MOVE_TO for the same unit, planned
        // from where an earlier act leaves it. Only the FIRST is judged against
        // the unit's exported position next turn; the second would read a unit
        // that walked, struck and walked on as "never moved".
        if self.same_turn != Some(state.turn) {
            self.same_turn = Some(state.turn);
            self.same_turn_moved_units.clear();
        }
        let mut recorded = std::collections::BTreeSet::new();
        for order in orders {
            if order.kind != "unit" {
                continue;
            }
            if let (Some(unit), Some(verb)) = (order.subject, order.verb.as_deref()) {
                if spends_unit_action(verb) || matches!(verb, "MOVE_TO" | "CAPTURE" | "SWAP") {
                    self.same_turn_moved_units
                        .entry(unit)
                        .or_insert(state.frame);
                }
            }
            if order.verb.as_deref() != Some("MOVE_TO") {
                continue;
            }
            let (Some(unit), Some(dest)) = (order.subject, order.pos) else {
                continue;
            };
            if !recorded.insert(unit) {
                continue;
            }
            let Some(from) = state
                .units
                .iter()
                .find(|u| u.id == unit)
                .map(|u| (u.x, u.y))
            else {
                continue;
            };
            let frontier_step = self
                .pending_probes
                .get(&unit)
                .filter(|probe| probe.from == from && probe.target == dest)
                .map(|probe| probe.target)
                .or_else(|| frontier_steps.get(&unit).copied())
                .unwrap_or(dest);
            self.sent.insert(
                unit,
                HostMoveAttempt {
                    from,
                    destination: dest,
                    frontier_step,
                    turn: state.turn,
                    frame: state.frame,
                },
            );
        }
    }

    /// Take the proved-unwalkable plots off the mirror's speculative frontier —
    /// both domains' priors, since the refusal came from whichever unit was sent
    /// and the plot is dead for the sea's scout as much as the land's.
    pub(super) fn apply(&self, mirror: &mut civvis::mirror::LiveMirror) {
        for &(x, y) in &self.dead {
            let pos = civvis::hex::offset_to_axial(x, y);
            if let Some(tile) = mirror.game.map.tiles.get_mut(&pos) {
                if tile.terrain == "unknown" {
                    tile.assumed_traversable = false;
                    tile.assumed_navigable = false;
                }
            }
        }
    }
}

/// ⭐ THE ACTUATION CONTRACT: an order earns a verified outcome or an explained
/// refusal, and one the host has provably refused stops being re-sent.
///
/// ## What was happening instead
///
/// The bridge already checks every order it sends. `settle_pending_orders`
/// pairs each `IssuedOrder` with a [`Verdict`] on the next turn's frame and
/// ships the answers back as `order_verified` / `order_failed` rows. Nothing
/// then reads them. The verdicts are a ledger, and the decision that produced
/// the order never sees one — so an order the host refuses is re-derived from
/// the same persistent agent state next turn, re-translated to a byte-identical
/// `Order`, and sent again. Recorded live: **13.9% of all orders come back
/// `did_not_move`**, and the same refused `MOVE_TO` has been re-issued **eleven
/// turns running**. `suppress_same_turn_replays` cannot see it: it resets on
/// every new turn, so it stops a duplicate within a turn and never a repeat
/// across one.
///
/// ## What this does
///
/// Counts *consecutive identical* failures. An order is identified by
/// everything the host is told — kind, verb, subject and target plot — so a
/// re-planned destination is a different order and starts clean. A failure
/// after [`ORDER_REFUSAL_COOLDOWN_TURNS`] quiet turns starts the count again:
/// the same order failing on turns 86, 101 and 147 is three separate events,
/// not one standing refusal. After
/// [`ORDER_REFUSAL_STRIKES`] failures with the same reason, that exact order is
/// withheld for [`ORDER_REFUSAL_COOLDOWN_TURNS`] host turns and the reply says
/// so by name. Any `Verified` for that identity clears the record immediately.
///
/// ⚠ **The reason is compared, not classified.** `HostMoveRefusals` keeps a
/// hand-written list of two reason strings it trusts as proof of dead ground
/// and rejects the rest as transient. That list is right for the question it
/// asks and would be wrong here, and a hand-written list of reasons is exactly
/// the shape that goes stale as the mod learns to name new ones. A genuinely
/// transient condition — no movement left, a unit in the way this turn — does
/// not produce the *same* reason three turns running; a standing refusal does.
/// So the rule needs no list and cannot fall behind the mod.
///
/// ⚠ `Unverifiable` never counts, in either direction. An order whose effect
/// the frame cannot show is not evidence of anything, so it neither earns a
/// strike nor clears one.
pub(super) const ORDER_REFUSAL_STRIKES: u32 = 3;

/// How long a struck-out order stays withheld, in host turns. Long enough that
/// the agent's own re-planning gets a clear run at the problem, short enough
/// that ground which genuinely opens up — a war ending, a border opening, a
/// blocking unit leaving — is retried inside one era.
pub(super) const ORDER_REFUSAL_COOLDOWN_TURNS: u32 = 10;

/// Everything the host is told about one order. Two orders with the same
/// identity are the same request; anything else is a new one.
pub(super) type OrderIdentity = (String, Option<String>, Option<i64>, Option<(i32, i32)>);

pub(super) fn order_identity(order: &IssuedOrder) -> OrderIdentity {
    (
        order.kind.clone(),
        order.verb.clone(),
        order.subject,
        order.pos,
    )
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct RefusalRecord {
    /// Consecutive failures carrying `reason`.
    pub(super) strikes: u32,
    pub(super) reason: String,
    /// The turn the cooldown expires on, once the strikes are spent.
    pub(super) until: Option<u32>,
}

#[derive(Clone, Default)]
pub(super) struct HostOrderRefusals {
    pub(super) seen: std::collections::BTreeMap<OrderIdentity, RefusalRecord>,
    /// A failed replacement gets one chance as a start while its cooldown lasts.
    reopened_production: std::collections::BTreeSet<OrderIdentity>,
    /// The turn of each order's latest failure, cleared when it is
    /// verified. See `formation_refusals`.
    pub(super) failed_on: std::collections::BTreeMap<OrderIdentity, u32>,
    /// By host player: the refused ask's turn and the opinion before it.
    pub(super) friendship_opinion_at_refusal:
        std::collections::BTreeMap<usize, super::friendship_refusals::RefusedWhile>,
    pub(super) settler_detour: super::native_settler_detour::History,
    pub(super) aluminum_barter: super::native_aluminum_barter::AluminumBarterHistory,
    war_permissions: std::collections::BTreeMap<i64, bool>,
    typed_war_permissions: std::collections::BTreeMap<(i64, String), bool>,
    founding_plot: Option<(i64, i32, i32)>,
}

impl HostOrderRefusals {
    /// A religion order names the beliefs, so its identity stays the same as
    /// the Prophet travels. In civvis-20261214T203212Z, failures en route
    /// kept the Prophet idle on the highlighted site from turn 75 to 81.
    /// Allow a fresh try on arrival or when the Pantheon comes through.
    /// The host still checks FOUND_RELIGION before spending the Prophet.
    fn observe_founding_plot(&mut self, state: &civvis::mirror::StateSnapshot) {
        if !state.prophet_pending || state.founded_religion.is_some() {
            self.founding_plot = None;
            return;
        }
        let Some(prophet) = state.units.iter().find(|u| u.kind == "UNIT_GREAT_PROPHET") else {
            return;
        };
        let here = (prophet.id, prophet.x, prophet.y);
        // A new frame, refreshed moves, or a momentarily missing highlight
        // at the same site must never keep clearing fresh refusals.
        if self.founding_plot == Some(here) {
            return;
        }
        self.founding_plot = None;
        if state.pantheon.is_none()
            || prophet.moves <= 0.0
            || !prophet.great_person.as_ref().is_some_and(|person| {
                person
                    .activation_plots
                    .iter()
                    .any(|plot| (plot.x, plot.y) == (prophet.x, prophet.y))
            })
        {
            return;
        }
        self.founding_plot = Some(here);
        self.seen.retain(|identity, record| {
            if identity.0 == "religion" && record.reason == "not_founded" {
                self.failed_on.remove(identity);
                return false;
            }
            true
        });
    }

    /// A changed host permission is new evidence, not another blind retry.
    /// Keep ordinary cooldowns while permission stays true or is unknown.
    pub(super) fn observe_war_permissions(&mut self, state: &civvis::mirror::StateSnapshot) {
        for rival in &state.rivals {
            if let Some(facts) = &rival.war_declarations {
                for fact in facts {
                    let Some(allowed) = fact.allowed else {
                        continue;
                    };
                    let target = rival.player as i64;
                    let prior = self
                        .typed_war_permissions
                        .insert((target, fact.statement.clone()), allowed);
                    if allowed && prior == Some(false) {
                        self.seen.retain(|(kind, verb, subject, _), record| {
                            let statement = match verb.as_deref() {
                                Some("DECLARE") => Some("DECLARE_SURPRISE_WAR"),
                                other => other,
                            };
                            !(kind == "war"
                                && *subject == Some(target)
                                && statement == Some(fact.statement.as_str())
                                && matches!(
                                    record.reason.as_str(),
                                    "not_at_war" | "cannot_declare"
                                ))
                        });
                    }
                }
                // Some different war becoming available is not permission to
                // repeat the exact type the native host just refused.
                continue;
            }
            let Some(allowed) = rival.can_declare else {
                continue;
            };
            let prior = self.war_permissions.insert(rival.player as i64, allowed);
            if allowed && prior == Some(false) {
                self.seen.retain(|(kind, _, subject, _), record| {
                    !(kind == "war"
                        && *subject == Some(rival.player as i64)
                        && matches!(record.reason.as_str(), "not_at_war" | "cannot_declare"))
                });
            }
        }
    }

    /// Read one turn's checks. `turn` is the turn the orders were sent on.
    pub(super) fn observe(&mut self, checks: &[OrderCheck], turn: u32) {
        for check in checks {
            // A Builder repairs the tile under it when the host runs the
            // order. Refusing one such tile must not block a later legal
            // repair by this Builder somewhere else.
            if check.order.kind == "unit"
                && check.order.verb.as_deref() == Some("REPAIR")
                && check.order.pos.is_none()
            {
                continue;
            }
            let identity = order_identity(&check.order);
            match &check.verdict {
                // The host did what was asked, so whatever went before is
                // history: this order works.
                Verdict::Verified => {
                    self.seen.remove(&identity);
                    self.failed_on.remove(&identity);
                    self.reopened_production.remove(&identity);
                }
                // The rival never heard this ask, so it refused nothing.
                Verdict::Failed(reason) if reason == PEACE_NOT_ASKED => {}
                Verdict::Failed(reason) => {
                    // One strike per order a turn for a city, governor or
                    // diplomacy order: a replan frame re-sends the same order,
                    // and its refusal is the same answer again, not another
                    // turn of it. Counting frames struck an order out inside
                    // one turn -- live King civvis-20261005T141932Z (game 135)
                    // sent Victor's post in three frames of turn 142 and could
                    // not send it again until 152. A unit's order keeps a
                    // strike per check: a plane strikes once a turn, so a
                    // refused strike re-sent in the same turn is futile
                    // (`air_pillage_tests`), and a move's same-turn replays are
                    // already suppressed upstream.
                    let previous = self.failed_on.insert(identity.clone(), turn);
                    // A failed start often reports "producing=nothing". Keep
                    // the original replacement cooldown until it expires. A
                    // new reason must neither restart nor extend the wait.
                    if self.reopened_production.contains(&identity) {
                        continue;
                    }
                    let struck_this_turn = check.order.kind != "unit" && previous == Some(turn);
                    let after_a_quiet_spell = previous.is_none_or(|last| {
                        turn.saturating_sub(last) >= ORDER_REFUSAL_COOLDOWN_TURNS
                    });
                    let record = self.seen.entry(identity).or_insert(RefusalRecord {
                        strikes: 0,
                        reason: reason.clone(),
                        until: None,
                    });
                    if refusal_cause_key(&record.reason) == refusal_cause_key(reason)
                        && !after_a_quiet_spell
                    {
                        record.reason = reason.clone();
                        if !struck_this_turn {
                            record.strikes += 1;
                        }
                    } else {
                        // A different answer is a different problem, and an
                        // old one is history. The host is not standing on one
                        // refusal, so the count starts again rather than
                        // accumulating across causes or across the whole game.
                        record.reason = reason.clone();
                        record.strikes = 1;
                    }
                    record.until = (record.strikes >= ORDER_REFUSAL_STRIKES)
                        .then_some(turn + ORDER_REFUSAL_COOLDOWN_TURNS);
                }
                Verdict::Unverifiable => {}
            }
        }
    }

    /// Recover a city shot that the final refusal filter would discard.
    /// Use the observed board and leave the rest of the volley intact.
    /// Replanning the volley displaced a recorded Archer kill on turn 63
    /// of civvis-t12-20261222T105623Z. Never claim a target another
    /// order is using, or choose between competing targets here.
    pub(super) fn retarget_city_strikes(
        &self,
        board: &mirror::LiveMirror,
        state: &mirror::StateSnapshot,
        orders: &mut [Order],
    ) -> usize {
        let held = |order: &Order| {
            order.kind == "city_strike"
                && order.verb.is_none()
                && order.pos.is_some()
                && self.withheld(order, state.turn).is_some()
        };
        if !orders.iter().any(held) {
            return 0;
        }
        let legal = board
            .game
            .legal_actions_within(0, civvis::game::ActionFamilies::STRIKES);
        let mut count = 0;
        for i in 0..orders.len() {
            let order = &orders[i];
            if !held(order) {
                continue;
            }
            let Some(&city) = order.subject.and_then(|id| board.cid_of.get(&id)) else {
                continue;
            };
            let mut unclaimed = legal
                .iter()
                .filter(
                    |action| matches!(action, Action::CityStrike { city: id, .. } if *id == city),
                )
                .filter_map(|action| translate(action, board, state))
                .filter(|shot| {
                    !held(shot)
                        && !orders.iter().any(|other| {
                            matches!(
                                other.kind,
                                "unit"
                                    | "city_strike"
                                    | "district_strike"
                                    | "encampment_strike"
                                    | "wmd_strike"
                            ) && other.pos == shot.pos
                        })
                });
            if let (Some(shot), None) = (unclaimed.next(), unclaimed.next()) {
                orders[i] = shot;
                count += 1;
            }
        }
        count
    }

    fn planned_identity(order: &Order) -> OrderIdentity {
        (
            order.kind.to_string(),
            order.verb.clone(),
            order.subject,
            order.pos,
        )
    }

    /// Why this order is withheld, if it is.
    pub(super) fn withheld(&self, order: &Order, turn: u32) -> Option<&str> {
        self.seen
            .get(&Self::planned_identity(order))
            .filter(|record| record.until.is_some_and(|until| turn < until))
            .map(|record| record.reason.as_str())
    }

    /// Drop records whose cooldown has run out, so the table tracks the live
    /// problem rather than the whole game's history.
    pub(super) fn sweep(&mut self, turn: u32) {
        self.seen
            .retain(|_, record| record.until.is_none_or(|until| turn < until));
        self.reopened_production
            .retain(|identity| self.seen.contains_key(identity));
        self.failed_on
            .retain(|_, failed| turn.saturating_sub(*failed) < ORDER_REFUSAL_COOLDOWN_TURNS);
    }
}

/// Withhold the orders that have struck out, and name each one.
///
/// Returns the surviving orders and one `kind:verb reason` line per withheld
/// order, so a refusal that stops being sent is visible in the reply rather
/// than simply absent.
#[cfg(test)]
pub(super) fn withhold_refused_orders(
    orders: Vec<Order>,
    state: &civvis::mirror::StateSnapshot,
    refusals: &mut HostOrderRefusals,
) -> (Vec<Order>, Vec<String>) {
    let (allowed, withheld, _) =
        withhold_refused_orders_sparing(orders, state, refusals, |_, _| false);
    (allowed, withheld)
}

/// `withhold_refused_orders`, except that an order `spare` names is sent
/// even when it has struck out; the count of those comes back third.
/// `tribute-and-friendship-land` spares the friendship ask, which the mod
/// paces itself.
pub(super) fn withhold_refused_orders_sparing(
    orders: Vec<Order>,
    state: &civvis::mirror::StateSnapshot,
    refusals: &mut HostOrderRefusals,
    spare: impl Fn(&Order, &str) -> bool,
) -> (Vec<Order>, Vec<String>, usize) {
    let turn = state.turn;
    refusals.observe_war_permissions(state);
    refusals.observe_founding_plot(state);
    refusals.sweep(turn);
    let mut allowed = Vec::with_capacity(orders.len());
    let mut withheld = Vec::new();
    let mut spared = 0;
    for order in orders {
        match refusals.withheld(&order, turn) {
            Some(reason)
                if empty_queue::can_start(&order, state, reason)
                    && !refusals
                        .reopened_production
                        .contains(&HostOrderRefusals::planned_identity(&order)) =>
            {
                refusals
                    .reopened_production
                    .insert(HostOrderRefusals::planned_identity(&order));
                allowed.push(order);
            }
            Some(reason) if spare(&order, reason) => {
                spared += 1;
                allowed.push(order);
            }
            Some(reason) => withheld.push(format!(
                "{}:{} {}",
                order.kind,
                order.verb.as_deref().unwrap_or("-"),
                reason
            )),
            None => allowed.push(order),
        }
    }
    (allowed, withheld, spared)
}

/// A rival's plain "no" to a peace is an answer for that turn, not an order the
/// host refuses, and [`defer_host_peace_retries`] already paces the next ask.
/// Three of them used to silence the peace for ten more turns: 422 turns over 39
/// live games of 2026-12-21 and 22, against 353 turns with an ask sent. An ask
/// nobody answered still counts, because its session may be stuck.
pub(super) fn declined_peace_is_paced_elsewhere(order: &Order, reason: &str) -> bool {
    order.kind == "peace" && reason == "peace_declined"
}

/// Withhold only peace orders whose known cooldown has not expired.
///
/// This is deliberately below translation, so native `MakePeace`, negotiated
/// peace deals, and the report-only mirrored peace path all obey the same host
/// contract. Other diplomacy stays untouched.
///
/// Offers beside each other go out longest unheard first. They wait for one
/// leader screen, and when the turn ends before all were put, the same enemy
/// was last again the next turn (`CivvisTrade.OPENING_HOLD_SECONDS`).
pub(super) fn defer_host_peace_retries(
    mut orders: Vec<Order>,
    state: &civvis::mirror::StateSnapshot,
    retries: &mut HostPeaceRetries,
) -> (Vec<Order>, Vec<i64>) {
    retries.observe(state);
    for offers in orders.chunk_by_mut(|a, b| a.kind == "peace" && b.kind == "peace") {
        offers.sort_by_key(|offer| {
            let target = offer.subject.unwrap_or_default();
            retries.last_request.get(&target).copied()
        });
    }
    let mut allowed = Vec::with_capacity(orders.len());
    let mut deferred = Vec::new();
    for order in orders {
        let Some(target) = (order.kind == "peace").then_some(order.subject).flatten() else {
            allowed.push(order);
            continue;
        };
        if retries.permits(target, state.turn) {
            retries.record(target, state.turn);
            allowed.push(order);
        } else {
            deferred.push(target);
        }
    }
    (allowed, deferred)
}

#[cfg(test)]
#[path = "host_refusals/tests.rs"]
mod city_strike_tests;

#[cfg(test)]
#[path = "host_refusals/prophet_tests.rs"]
mod prophet_tests;

#[cfg(test)]
#[path = "host_refusals/empty_queue/tests.rs"]
mod empty_queue_tests;

#[cfg(test)]
mod museum_swap_tests {
    use super::*;

    #[test]
    fn writing_evacuation_shares_the_turn_with_art_and_palace_moves() {
        let mut refusals = HostMoveRefusals::default();
        let mut ours = std::collections::BTreeMap::new();
        let mut state = civvis::mirror::StateSnapshot {
            turn: 191,
            ..Default::default()
        };
        let transfer = |kind, city| Order {
            kind,
            subject: Some(10),
            verb: Some("GREATWORK_A".to_string()),
            pos: Some((city, 0)),
        };
        let mut batch = vec![
            transfer("writing_evacuation", 20),
            transfer("writing_evacuation", 30),
            transfer("palace_rehang", 40),
            transfer("museum_swap", 50),
            transfer("move_product", 60),
        ];
        assert_eq!(
            refusals.suppress_same_turn_replays(&mut batch, &state, &mut ours),
            4
        );
        assert_eq!(batch[0].kind, "writing_evacuation");
        assert_eq!(batch[0].pos, Some((20, 0)));
        state.frame = 1;
        let mut later = vec![transfer("writing_evacuation", 30)];
        assert_eq!(
            refusals.suppress_same_turn_replays(&mut later, &state, &mut ours),
            1
        );
        state.turn += 1;
        state.frame = 0;
        let mut next = vec![
            transfer("museum_swap", 50),
            transfer("writing_evacuation", 20),
        ];
        assert_eq!(
            refusals.suppress_same_turn_replays(&mut next, &state, &mut ours),
            1
        );
        assert_eq!(next[0].kind, "museum_swap");
    }

    /// Replaying `civvis-t12-20261221T010720Z`, a plan made ahead of turn 12 wanted
    /// city 65536 to switch from its Slinger to a Settler. The order was withheld, the
    /// Slinger finished, and the later look at the turn left the city idle.
    #[test]
    fn a_withheld_early_order_leaves_the_city_free_when_its_build_is_done() {
        let settler = || {
            vec![Order {
                kind: "produce",
                subject: Some(65536),
                verb: Some("UNIT_SETTLER".to_string()),
                pos: None,
            }]
        };
        let sent = || {
            let mut sent = settler();
            let order = sent.remove(0);
            IssuedOrder {
                kind: order.kind.to_string(),
                subject: order.subject,
                verb: order.verb,
                pos: order.pos,
            }
        };
        for (issued, dropped) in [(vec![], 0), (vec![sent()], 1)] {
            let mut refusals = HostMoveRefusals::default();
            let mut ours = std::collections::BTreeMap::new();
            let mut state = civvis::mirror::StateSnapshot {
                turn: 12,
                ..Default::default()
            };
            refusals.suppress_same_turn_replays(&mut settler(), &state, &mut ours);
            refusals.keep_issued_production(&issued);
            (state.frame, state.planned_ahead) = (1, true);
            let mut later = settler();
            let held = refusals.suppress_same_turn_replays(&mut later, &state, &mut ours);
            assert_eq!((held, later.len()), (dropped, 1 - dropped));
        }
    }

    #[test]
    fn suppress_same_turn_replays_caps_museum_transfers_to_one_per_turn() {
        let mut refusals = HostMoveRefusals::default();
        let mut ours = std::collections::BTreeMap::new();
        let state_f0 = civvis::mirror::StateSnapshot {
            turn: 134,
            frame: 0,
            ..Default::default()
        };
        let mut batch = vec![
            Order {
                kind: "museum_swap",
                subject: Some(10),
                verb: Some("GREATWORK_A".to_string()),
                pos: Some((20, 0)),
            },
            Order {
                kind: "museum_swap",
                subject: Some(10),
                verb: Some("GREATWORK_B".to_string()),
                pos: Some((20, 1)),
            },
        ];
        let dropped = refusals.suppress_same_turn_replays(&mut batch, &state_f0, &mut ours);
        assert_eq!(dropped, 1);
        assert_eq!(batch.len(), 1);

        // A later replan frame on the same turn must not emit a second transfer.
        let state_f1 = civvis::mirror::StateSnapshot {
            turn: 134,
            frame: 1,
            ..Default::default()
        };
        let mut second_frame = vec![Order {
            kind: "palace_rehang",
            subject: Some(10),
            verb: Some("GREATWORK_C".to_string()),
            pos: Some((20, 2)),
        }];
        let dropped_f1 =
            refusals.suppress_same_turn_replays(&mut second_frame, &state_f1, &mut ours);
        assert_eq!(dropped_f1, 1);
        assert!(second_frame.is_empty());

        // The next turn re-opens the one-per-turn Great Work move budget.
        let state_next = civvis::mirror::StateSnapshot {
            turn: 135,
            frame: 0,
            ..Default::default()
        };
        let mut next_turn = vec![Order {
            kind: "museum_swap",
            subject: Some(10),
            verb: Some("GREATWORK_B".to_string()),
            pos: Some((20, 1)),
        }];
        let dropped_next =
            refusals.suppress_same_turn_replays(&mut next_turn, &state_next, &mut ours);
        assert_eq!(dropped_next, 0);
        assert_eq!(next_turn.len(), 1);
    }
}

/// Builder work operations that consume all remaining movement in Civ VI
/// (`Base/Assets/Gameplay/Data/UnitOperations.xml`).
fn is_turn_ending_builder_work(verb: &str) -> bool {
    verb.starts_with("IMPROVE:")
        || matches!(
            verb,
            "REMOVE_FEATURE"
                | "HARVEST_RESOURCE"
                | "PLANT_FOREST"
                | "CLEAR_CONTAMINATION"
                | "EXCAVATE"
                | "DESIGNATE_PARK"
        )
}

/// Whether the host explicitly reported refusing this same-turn Builder work
/// operation, freeing the Builder to move or try another job on a later frame.
fn builder_work_was_refused(
    state: &civvis::mirror::StateSnapshot,
    unit: i64,
    site: Option<(i32, i32)>,
    verb: &str,
) -> bool {
    let Some(offset) = site else {
        return false;
    };
    if let Some(kind) = verb.strip_prefix("IMPROVE:") {
        let axial = civvis::hex::offset_to_axial(offset.0, offset.1);
        return state.refused_improves.contains(&axial)
            || state
                .refused_improvement_names
                .get(&axial)
                .is_some_and(|names| names.iter().any(|name| civ6_improvement_type(name) == kind));
    }
    civvis::mirror::BuilderWorkVerb::from_wire(verb)
        .is_some_and(|op| state.refused_builder_sites.contains(&(unit, offset, op)))
}

#[cfg(test)]
mod railroad_tests {
    use super::*;
    use civvis::mirror::StateSnapshot;

    const ENGINEER: i64 = 10_092_580;
    const SITE: (i32, i32) = (44, 24);

    fn rail(unit: i64, site: (i32, i32)) -> Order {
        Order {
            kind: "unit",
            subject: Some(unit),
            verb: Some("BUILD_RAILROAD".into()),
            pos: Some(site),
        }
    }

    fn filter(memory: &mut HostMoveRefusals, turn: u32, frame: u32, orders: &mut Vec<Order>) {
        let state = StateSnapshot {
            turn,
            frame,
            ..Default::default()
        };
        memory.suppress_same_turn_replays(orders, &state, &mut Default::default());
    }

    #[test]
    fn replaying_ground_work_does_not_queue_it_twice() {
        for verb in [
            "BUILD_ROAD",
            "PILLAGE_ROUTE",
            "REPAIR_ROUTE",
            "REMOVE_IMPROVEMENT:IMPROVEMENT_FARM",
        ] {
            let mut memory = HostMoveRefusals::default();
            let request = |site| Order {
                verb: Some(verb.into()),
                ..rail(ENGINEER, site)
            };
            let mut batch = vec![request(SITE)];
            filter(&mut memory, 180, 0, &mut batch);
            assert_eq!(batch.len(), 1);
            batch.push(request((43, 24)));
            filter(&mut memory, 180, 1, &mut batch);
            assert_eq!(batch.len(), 1, "{verb}");
            assert_eq!(batch[0].pos, Some((43, 24)));
            filter(&mut memory, 181, 0, &mut batch);
            assert_eq!(batch.len(), 1);
        }
    }

    #[test]
    fn rail_replans_cannot_trigger_a_ten_turn_cooldown_on_one_refusal() {
        let mut memory = HostMoveRefusals::default();
        let mut failures = HostOrderRefusals::default();
        let request = || rail(ENGINEER, SITE);
        // Turn 180 paired the build with a walk from (44,25).
        // The following turn offered three looks at the same Modern Road.
        for (turn, frames) in [(180, 2), (181, 3), (182, 1)] {
            assert_eq!(failures.withheld(&request(), turn), None);
            let mut checks = Vec::new();
            for frame in 0..frames {
                let mut orders = vec![request()];
                if (turn, frame) == (180, 0) {
                    orders.insert(
                        0,
                        Order {
                            verb: Some("MOVE_TO".into()),
                            ..request()
                        },
                    );
                }
                filter(&mut memory, turn, frame, &mut orders);
                if (turn, frame) == (180, 0) {
                    assert_eq!(orders.remove(0).verb.as_deref(), Some("MOVE_TO"));
                }
                for order in orders {
                    checks.push(OrderCheck {
                        order: IssuedOrder {
                            kind: order.kind.into(),
                            subject: order.subject,
                            verb: order.verb,
                            pos: order.pos,
                        },
                        verdict: Verdict::Failed("no_railroad".into()),
                    });
                }
            }
            assert_eq!(checks.len(), 1, "turn {turn}");
            failures.observe(&checks, turn);
        }
        assert_eq!(failures.withheld(&request(), 183), Some("no_railroad"));
        assert_eq!(failures.withheld(&request(), 192), None);
    }

    #[test]
    fn rail_suppression_requires_the_same_session_engineer_and_site() {
        let mut memory = HostMoveRefusals::default();
        let send = |memory: &mut HostMoveRefusals, frame, order| {
            let mut orders = vec![order];
            filter(memory, 181, frame, &mut orders);
            !orders.is_empty()
        };
        assert!(send(&mut memory, 0, rail(ENGINEER, SITE)));
        assert!(!send(&mut memory, 1, rail(ENGINEER, SITE)));
        assert!(send(&mut memory, 1, rail(ENGINEER, (45, 24))));
        assert!(send(&mut memory, 1, rail(2, SITE)));
        // A fresh opening board or a new worker starts with a usable request.
        assert!(send(&mut memory, 0, rail(ENGINEER, SITE)));
        let mut reloaded = HostMoveRefusals::default();
        assert!(send(&mut reloaded, 1, rail(ENGINEER, SITE)));
    }
}

/// Lugudunon, turn 151: the governor moved the city from +9 Food to −2,
/// then back to +9 on release. The last reading is for the restored workers.
#[cfg(test)]
mod production_focus_tests {
    use super::*;
    use civvis::mirror::{StateCity, StateSnapshot};

    fn city(id: i64, focused: bool, food: f64) -> StateCity {
        StateCity {
            id,
            pop: 10,
            housing: Some(10.0),
            food_surplus: food,
            production_favored: Some(focused),
            production_disfavored: Some(false),
            production_focus_managed: Some(focused),
            food_favored: Some(false),
            food_disfavored: Some(false),
            ..Default::default()
        }
    }

    #[test]
    fn a_starving_city_keeps_the_release_of_a_focus_it_just_tried() {
        let mut memory = HostMoveRefusals::default();
        let mut ours = std::collections::BTreeMap::new();
        let mut frame = |turn, frame, cities| {
            let state = StateSnapshot {
                turn,
                frame,
                cities,
                ..Default::default()
            };
            let mut orders = Vec::new();
            append_citizen_growth_orders(
                &Default::default(),
                &state,
                false,
                citizen_growth::ProductionLeans {
                    capped_city: true,
                    ..Default::default()
                },
                &mut orders,
            );
            let dropped = memory.suppress_same_turn_replays(&mut orders, &state, &mut ours);
            let sent: Vec<_> = orders
                .into_iter()
                .map(|o| (o.subject.unwrap(), o.verb.unwrap()))
                .collect();
            (dropped, sent)
        };
        let favor = |id| (id, "FAVOR_PRODUCTION_CAPPED".to_string());
        assert_eq!(
            frame(151, 0, vec![city(12, false, 9.0)]),
            (0, vec![favor(12)])
        );
        assert_eq!(
            frame(151, 1, vec![city(12, true, -2.0)]),
            (0, vec![(12, "RELEASE_PRODUCTION".into())])
        );
        assert_eq!(
            frame(151, 2, vec![city(12, false, 9.0), city(13, false, 5.0)]),
            (1, vec![favor(13)])
        );
        assert_eq!(
            frame(152, 0, vec![city(12, false, 9.0)]),
            (0, vec![favor(12)])
        );
    }

    #[test]
    fn the_same_workers_do_not_retry_yesterdays_starving_spaceport_for_no_gain() {
        let mut memory = HostMoveRefusals::default();
        let mut ours = std::collections::BTreeMap::new();
        let mut attempt = |turn, frame, active, production| {
            let state = StateSnapshot {
                turn,
                frame,
                cities: vec![StateCity {
                    pop: 14,
                    housing: Some(15.0),
                    food_focus_managed: Some(false),
                    production,
                    producing: Some("DISTRICT_SPACEPORT".into()),
                    ..city(262147, active, if active { -5.0 } else { 5.0 })
                }],
                ..Default::default()
            };
            let mut orders = Vec::new();
            append_citizen_growth_orders(
                &Default::default(),
                &state,
                false,
                citizen_growth::ProductionLeans {
                    space_city: true,
                    ..Default::default()
                },
                &mut orders,
            );
            assert_eq!(orders.len(), 1);
            let verb = if active {
                "RELEASE_PRODUCTION"
            } else {
                "FAVOR_PRODUCTION"
            };
            assert_eq!(orders[0].verb.as_deref(), Some(verb));
            memory.suppress_same_turn_replays(&mut orders, &state, &mut ours)
        };
        assert_eq!(attempt(164, 1, false, 71.0), 0);
        assert_eq!(attempt(164, 2, true, 71.0), 0);
        assert_eq!(attempt(165, 0, false, 71.0), 1);
        assert_eq!(attempt(165, 1, false, 71.0), 1);
        assert_eq!(attempt(166, 0, false, 71.0), 0);
        assert_eq!(attempt(166, 1, true, 71.0), 0);
        assert_eq!(attempt(167, 0, false, 72.0), 0);
    }

    #[test]
    fn a_wonder_retries_when_the_work_changed_or_the_switch_gained_production() {
        let temple = "BUILDING_MAHABODHI_TEMPLE";
        let attempt = |gain: f64, next: &str, new_food: f64, frame: u32| {
            let mut memory = HostMoveRefusals::default();
            let mut ours = std::collections::BTreeMap::new();
            let mut send = |turn, frame, build: &str, prod, food, active| {
                let state = StateSnapshot {
                    turn,
                    frame,
                    cities: vec![StateCity {
                        production: prod,
                        producing: Some(build.to_owned()),
                        food_focus_managed: Some(false),
                        ..city(12, active, food)
                    }],
                    ..Default::default()
                };
                let verb = if active {
                    "RELEASE_PRODUCTION"
                } else {
                    "FAVOR_PRODUCTION_WONDER"
                };
                let mut orders = vec![Order {
                    kind: "city_focus",
                    subject: Some(12),
                    verb: Some(verb.into()),
                    pos: None,
                }];
                memory.suppress_same_turn_replays(&mut orders, &state, &mut ours)
            };
            assert_eq!(send(92, 0, temple, 14.0, 5.0, false), 0);
            assert_eq!(send(92, frame, temple, 14.0 + gain, -3.0, true), 0);
            send(93, 0, next, 14.0, new_food, false)
        };
        assert_eq!(attempt(0.0, temple, 5.0, 1), 1);
        assert_eq!(attempt(0.0, temple, 5.0, 0), 0);
        assert_eq!(attempt(1.0, temple, 5.0, 1), 0);
        assert_eq!(attempt(0.0, temple, 6.0, 1), 0);
        assert_eq!(attempt(0.0, "BUILDING_POTALA_PALACE", 5.0, 1), 0);
    }

    #[test]
    fn a_shorter_finish_is_tried_once_per_city_and_turn() {
        let mut memory = HostMoveRefusals::default();
        let mut ours = std::collections::BTreeMap::new();
        let mut send = |turn, frame, id, verb: &str| {
            let release = verb == "RELEASE_PRODUCTION";
            let state = StateSnapshot {
                turn,
                frame,
                cities: vec![city(id, release, if release { -1.0 } else { 3.0 })],
                ..Default::default()
            };
            let mut orders = vec![Order {
                kind: "city_focus",
                subject: Some(id),
                verb: Some(verb.into()),
                pos: None,
            }];
            memory.suppress_same_turn_replays(&mut orders, &state, &mut ours)
        };
        let finish = "FAVOR_PRODUCTION_FINISH";
        assert_eq!(send(36, 0, 12, finish), 0);
        assert_eq!(send(36, 1, 12, finish), 1);
        assert_eq!(send(36, 1, 13, finish), 0);
        assert_eq!(send(36, 2, 12, "RELEASE_PRODUCTION"), 0);
        assert_eq!(send(36, 3, 12, "FAVOR_PRODUCTION_CAPPED"), 1);
        assert_eq!(send(36, 3, 12, finish), 1);
        assert_eq!(send(37, 0, 12, finish), 0);
    }

    #[test]
    fn a_carried_focus_or_a_fed_city_can_still_try_a_new_build() {
        for (carried, food) in [(true, -2.0), (false, 0.0)] {
            let mut memory = HostMoveRefusals::default();
            let mut ours = std::collections::BTreeMap::new();
            let mut send = |frame, city, verb: &str| {
                let state = StateSnapshot {
                    turn: 7,
                    frame,
                    cities: vec![city],
                    ..Default::default()
                };
                let mut orders = vec![Order {
                    kind: "city_focus",
                    subject: Some(21),
                    verb: Some(verb.into()),
                    pos: None,
                }];
                memory.suppress_same_turn_replays(&mut orders, &state, &mut ours)
            };
            if !carried {
                assert_eq!(send(0, city(21, false, 5.0), "FAVOR_PRODUCTION_CAPPED"), 0);
            }
            assert_eq!(send(1, city(21, true, food), "RELEASE_PRODUCTION"), 0);
            assert_eq!(send(2, city(21, false, 4.0), "FAVOR_PRODUCTION"), 0);
        }
    }

    #[test]
    fn turn_ending_unit_activations_and_priority_target_do_not_replay_same_turn() {
        let mut memory = HostMoveRefusals::default();
        let mut ours = std::collections::BTreeMap::new();
        let make_state = |turn, frame, uid, x, y| StateSnapshot {
            turn,
            frame,
            units: vec![civvis::mirror::StateUnit {
                id: uid,
                x,
                y,
                ..Default::default()
            }],
            ..Default::default()
        };
        let unit_order = |uid, verb: &str, pos| Order {
            kind: "unit",
            subject: Some(uid),
            verb: Some(verb.to_string()),
            pos,
        };

        // ACTIVATE_GREAT_PERSON (Series 3 Games 1 & 3, 12x moves=0 frame 1/2 refusals)
        let mut orders = vec![unit_order(3670035, "ACTIVATE_GREAT_PERSON", None)];
        assert_eq!(
            memory.suppress_same_turn_replays(
                &mut orders,
                &make_state(111, 0, 3670035, 30, 24),
                &mut ours
            ),
            0
        );
        assert_eq!(orders.len(), 1);
        let mut replay = vec![unit_order(3670035, "ACTIVATE_GREAT_PERSON", None)];
        assert_eq!(
            memory.suppress_same_turn_replays(
                &mut replay,
                &make_state(111, 1, 3670035, 30, 24),
                &mut ours
            ),
            1
        );
        assert!(replay.is_empty());

        // TOURISM_BOMB does not replay on frame 1 at the same site.
        let mut concert0 = vec![unit_order(8001, "TOURISM_BOMB", None)];
        assert_eq!(
            memory.suppress_same_turn_replays(
                &mut concert0,
                &make_state(111, 0, 8001, 10, 12),
                &mut ours
            ),
            0
        );
        let mut concert1 = vec![unit_order(8001, "TOURISM_BOMB", None)];
        assert_eq!(
            memory.suppress_same_turn_replays(
                &mut concert1,
                &make_state(111, 1, 8001, 10, 12),
                &mut ours
            ),
            1
        );

        // EVANGELIZE_BELIEF suppresses same-turn replays even if belief name shifts while popup is pending.
        let mut ev0 = vec![unit_order(
            4194333,
            "EVANGELIZE_BELIEF:BELIEF_DEFENDER_OF_FAITH",
            None,
        )];
        assert_eq!(
            memory.suppress_same_turn_replays(
                &mut ev0,
                &make_state(111, 0, 4194333, 6, 32),
                &mut ours
            ),
            0
        );
        let mut ev1 = vec![unit_order(4194333, "EVANGELIZE_BELIEF:BELIEF_MOSQUE", None)];
        assert_eq!(
            memory.suppress_same_turn_replays(
                &mut ev1,
                &make_state(111, 1, 4194333, 6, 32),
                &mut ours
            ),
            1
        );

        // PRIORITY_TARGET suppresses same-turn duplicate for the same target plot, allows different target.
        let mut pt0 = vec![unit_order(9109545, "PRIORITY_TARGET", Some((20, 32)))];
        assert_eq!(
            memory.suppress_same_turn_replays(
                &mut pt0,
                &make_state(111, 0, 9109545, 23, 23),
                &mut ours
            ),
            0
        );
        let mut pt1 = vec![unit_order(9109545, "PRIORITY_TARGET", Some((20, 32)))];
        assert_eq!(
            memory.suppress_same_turn_replays(
                &mut pt1,
                &make_state(111, 1, 9109545, 23, 23),
                &mut ours
            ),
            1
        );
        let mut pt_other = vec![unit_order(9109545, "PRIORITY_TARGET", Some((21, 32)))];
        assert_eq!(
            memory.suppress_same_turn_replays(
                &mut pt_other,
                &make_state(111, 1, 9109545, 23, 23),
                &mut ours
            ),
            0
        );

        // On the next turn, all operations are eligible again.
        let mut next_turn = vec![unit_order(3670035, "ACTIVATE_GREAT_PERSON", None)];
        assert_eq!(
            memory.suppress_same_turn_replays(
                &mut next_turn,
                &make_state(112, 0, 3670035, 30, 24),
                &mut ours
            ),
            0
        );
        assert_eq!(next_turn.len(), 1);
    }

    #[test]
    fn dynamic_readback_values_accumulate_refusal_strikes_without_merging_distinct_causes() {
        let order = Order {
            kind: "produce",
            subject: Some(65536),
            verb: Some("BUILDING_WATER_MILL".to_string()),
            pos: None,
        };
        let issued = IssuedOrder {
            kind: "produce".to_string(),
            subject: Some(65536),
            verb: Some("BUILDING_WATER_MILL".to_string()),
            pos: None,
        };
        let check = |why: &str| OrderCheck {
            order: issued.clone(),
            verdict: Verdict::Failed(why.to_string()),
        };

        let mut refusals = HostOrderRefusals::default();
        // Background queue shifts across three consecutive turns while the same
        // Water Mill request keeps failing (`producing=*`).
        refusals.observe(&[check("producing=BUILDING_GRANARY")], 40);
        assert!(refusals.withheld(&order, 41).is_none());
        refusals.observe(&[check("producing=UNIT_BUILDER")], 41);
        assert!(refusals.withheld(&order, 42).is_none());
        refusals.observe(&[check("producing=nothing")], 42);
        assert_eq!(
            refusals.withheld(&order, 43),
            Some("producing=nothing"),
            "third consecutive producing=* failure must trigger cooldown with latest readback"
        );

        // Distinct structural causes without shared key=value prefix must NOT merge.
        let war_order = Order {
            kind: "war",
            subject: Some(2),
            verb: Some("DECLARE_FORMAL_WAR".to_string()),
            pos: None,
        };
        let war_issued = IssuedOrder {
            kind: "war".to_string(),
            subject: Some(2),
            verb: Some("DECLARE_FORMAL_WAR".to_string()),
            pos: None,
        };
        let war_check = |why: &str| OrderCheck {
            order: war_issued.clone(),
            verdict: Verdict::Failed(why.to_string()),
        };
        let mut war_refusals = HostOrderRefusals::default();
        war_refusals.observe(&[war_check("not_at_war")], 50);
        war_refusals.observe(&[war_check("not_at_war")], 51);
        war_refusals.observe(&[war_check("cannot_declare")], 52);
        assert!(
            war_refusals.withheld(&war_order, 53).is_none(),
            "switching to a genuinely different static cause resets the strike counter"
        );
    }
}

/// Strip volatile host-state suffixes (`producing=*`, `research=*`, `civic=*`,
/// `government=*`, `missing=*`, `palace_rehang_not_moved:left=*,arrived=*`) so
/// consecutive failures of the same order do not reset their strike counter
/// when the background queue, research, or deck changes between turns.
fn refusal_cause_key(reason: &str) -> &str {
    match reason.split_once(':') {
        Some((head, tail)) if tail.contains('=') => head,
        _ => match reason.split_once('=') {
            Some((key, _)) if !key.is_empty() => key,
            _ => reason,
        },
    }
}
