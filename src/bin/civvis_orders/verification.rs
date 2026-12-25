//! Order verification: did the host do what each issued order asked?
//!
//! Every check reads two consecutive frames, never a return code.
//! `verify_order_with_context` is the per-kind verifier, with the
//! `VerificationContext` it reads; `verify_orders_with_later_fortifications`
//! runs it over a turn, letting a later frame's fortification count as
//! evidence (`LaterOrderEvidence`); `verify_order` and `verify_orders` are
//! the test entry points. `verdict_rows` turns the checks into the verdict
//! rows written back on the reply (`append_rows_to_reply`),
//! `settle_pending_orders` closes out orders whose frames have arrived, and
//! `audit_orders` is the `--audit` mode that replays a run's events
//! against its orders.
//!
//! Moved verbatim out of `civvis_orders.rs` (2026-11-05), which re-exports
//! everything here, so every path is unchanged. Items the rest of the binary
//! uses are `pub(super)`; the code is otherwise unchanged.

use super::*;

#[path = "native_formation_receipts.rs"]
mod native_formation_receipts;

#[path = "trade_counter.rs"]
mod trade_counter;

pub(super) struct VerificationContext<'a> {
    later_great_person: bool,
    later_states: &'a [civvis::mirror::StateSnapshot],
    pub(super) same_turn_orders: &'a [IssuedOrder],
    later_fortified: bool,
    /// The decider moved this unit in a later frame of the same turn, so any
    /// FORTIFY it issued earlier was overridden by its own next decision.
    later_moved: bool,
    later_move_reached: bool,
    /// A later policy-deck replacement in this turn matches the final state,
    /// so this order was superseded by the decider's own re-plan.
    later_policy_deck: bool,
}

#[path = "city_fire.rs"]
mod city_fire;

/// The failure of a peace ask the mod closed before its question went out: the
/// session opened only once the turn had ended (`deal_session`, `unasked`).
/// The rival was asked nothing, so it is no refusal and starts no retry clock.
pub(super) const PEACE_NOT_ASKED: &str = "peace_not_asked";

/// A diplomatic reply proves that an offer was answered, not that war ended.
fn verify_peace(
    subject: Option<i64>,
    turn: u32,
    before: &civvis::mirror::StateSnapshot,
    after: &civvis::mirror::StateSnapshot,
    evidence: &[serde_json::Value],
) -> Verdict {
    let failed = |why: &str| Verdict::Failed(why.to_string());
    let Some(target) = subject else {
        return failed("peace_target_unmapped");
    };
    let turn = u64::from(turn);
    let for_target = |event: &&serde_json::Value| event["target"].as_i64() == Some(target);
    // Only same-turn treaty records are used here. With a later timestamp,
    // use the first board instead: an offline audit can also see callbacks
    // from new orders issued after that board.
    if evidence.iter().filter(for_target).any(|event| {
        event["kind"] == "peace_result"
            && event["turn"].as_u64() == Some(turn)
            && event["enacted"].as_bool() == Some(true)
            && event["at_war"].as_bool() == Some(false)
    }) {
        return Verdict::Verified;
    }
    let reply = evidence.iter().rev().filter(for_target).find_map(|event| {
        let when = event["turn"].as_u64()?;
        if event["kind"] != "peace_response" || !(turn..=turn + 1).contains(&when) {
            return None;
        }
        event["accepted"].as_bool()
    });
    let war_now = at_war_with(after, target);
    match reply {
        Some(false) => failed("peace_declined"),
        _ if at_war_with(before, target) == Some(true) && war_now == Some(false) => {
            Verdict::Verified
        }
        Some(true) if war_now == Some(true) => failed("still_at_war"),
        Some(true) => Verdict::Unverifiable,
        None if evidence.iter().filter(for_target).any(|event| {
            event["kind"] == "deal_session"
                && event["phase"] == "unasked"
                && event["turn"].as_u64() == Some(turn)
        }) =>
        {
            failed(PEACE_NOT_ASKED)
        }
        None => failed("no_peace_response"),
    }
}

/// The next frame's verdict on one order issued on `turn`.
fn verify_order_with_context(
    order: &IssuedOrder,
    turn: u32,
    before: &civvis::mirror::StateSnapshot,
    after: &civvis::mirror::StateSnapshot,
    tiles: &civvis::mirror::Snapshot,
    evidence: &[serde_json::Value],
    context: VerificationContext<'_>,
) -> Verdict {
    if order.kind == "levy" {
        let Some(target) = order.subject else {
            return Verdict::Unverifiable;
        };
        // The host can spend Gold on upgrades or hire another army between
        // these frames. Only this exact request and an observed increase of
        // OUR units leased from its source prove that this levy took effect.
        let submissions = evidence.iter().filter_map(|event| {
            if event["kind"] != "levy"
                || event["source"] != "civvis"
                || event["turn"].as_u64() != Some(u64::from(turn))
                || event["target"].as_i64() != Some(target)
            {
                return None;
            }
            event["frame"].as_u64()
        });
        let frame = u64::from(before.frame);
        let mut matching = 0;
        let mut next_submission = None;
        for submitted in submissions {
            if submitted == frame {
                matching += 1;
            } else if submitted > frame {
                next_submission =
                    Some(next_submission.map_or(submitted, |next: u64| next.min(submitted)));
            }
        }
        if matching != 1 {
            return Verdict::Unverifiable;
        }
        let borrowed = |state: &civvis::mirror::StateSnapshot| {
            state
                .units
                .iter()
                .filter(|unit| unit.levy.is_some_and(|lease| lease.from == target))
                .count()
        };
        let old = borrowed(before);
        // Readback can appear mid-turn and disappear by the opponent's phase
        // (Kandy t102). Do not attribute a later request for the same source
        // to this one: that frame's board precedes its own submission.
        let arrived = context.later_states.iter().any(|state| {
            let later = u64::from(state.frame);
            state.turn == turn
                && later > frame
                && next_submission.is_none_or(|next| later <= next)
                && borrowed(state) > old
        });
        return if arrived || (next_submission.is_none() && borrowed(after) > old) {
            Verdict::Verified
        } else {
            Verdict::Unverifiable
        };
    }
    if unverifiable_kind(&order.kind) {
        return Verdict::Unverifiable;
    }
    let verb = order.verb.as_deref().unwrap_or("");
    let failed = |why: String| Verdict::Failed(why);
    match order.kind.as_str() {
        "combat_policy" => {
            if evidence.iter().any(|event| {
                event["kind"] == "combat_policy_applied"
                    && event["turn"].as_u64() == Some(u64::from(turn))
                    && event["policy"].as_str() == Some(verb)
            }) {
                Verdict::Verified
            } else {
                failed("combat_policy_not_acknowledged".to_string())
            }
        }
        "unit" => verify_unit_order(
            order,
            turn,
            before,
            after,
            tiles,
            evidence,
            LaterFrames {
                fortified: context.later_fortified,
                moved: context.later_moved,
                move_reached: context.later_move_reached,
                states: context.later_states,
                same_turn_orders: context.same_turn_orders,
            },
        ),
        "museum_swap" | "writing_evacuation" => {
            let evacuating = order.kind == "writing_evacuation";
            let building = if evacuating {
                "BUILDING_AMPHITHEATER"
            } else {
                "BUILDING_MUSEUM_ART"
            };
            let slots = if evacuating { 2 } else { 3 };
            let Some(source_id) = order.subject else {
                return failed("museum_source_missing".to_string());
            };
            let Some((destination_id, destination_slot)) = order.pos else {
                return failed("museum_destination_missing".to_string());
            };
            if source_id == i64::from(destination_id)
                || !(0..slots).contains(&destination_slot)
                || verb.is_empty()
            {
                return failed("museum_order_invalid".to_string());
            }
            let cities = (
                own_city(before, source_id),
                own_city(before, i64::from(destination_id)),
                own_city(after, i64::from(destination_id)),
            );
            let (Some(source_city), Some(destination), Some(destination_after)) = cities else {
                return failed("museum_not_ours".to_string());
            };
            let inventories = (
                source_city.great_works.as_deref(),
                destination.great_works.as_deref(),
                destination_after.great_works.as_deref(),
            );
            let (Some(source), Some(destination), Some(destination_after)) = inventories else {
                return failed("museum_inventory_unknown".to_string());
            };
            let Some(original) = source
                .iter()
                .find(|work| work.kind == verb && work.building == building)
            else {
                return failed("museum_source_work_missing".to_string());
            };
            let other = destination
                .iter()
                .find(|work| work.building == building && work.slot == destination_slot)
                .map(|work| work.kind.as_str());
            if evacuating && (other.is_some() || original.object != "GREATWORKOBJECT_WRITING") {
                return failed("writing_evacuation_order_invalid".to_string());
            }
            let arrival = destination_after
                .iter()
                .find(|work| work.building == building && work.slot == destination_slot);
            let Some(still_ours) = own_city(after, source_id) else {
                // Kerma fell between turns 191 and 192. Its writing reached
                // the empty slot in Dangeil, but the old inventory was gone.
                // Require a new owner at the old site as well as the arrival.
                let site = (source_city.x, source_city.y);
                if evacuating
                    && after.turn == turn.saturating_add(1)
                    && own_city_at(after, site).is_none()
                    && foreign_city_at(after, site).is_some()
                    && arrival
                        .is_some_and(|work| work.kind == verb && work.object == original.object)
                {
                    return Verdict::Verified;
                }
                return failed("museum_not_ours".to_string());
            };
            let Some(source_after) = still_ours.great_works.as_deref() else {
                return failed("museum_inventory_unknown".to_string());
            };
            let source_now = source_after
                .iter()
                .find(|work| work.building == building && work.slot == original.slot)
                .map(|work| work.kind.as_str());
            // The slot the work left holds what the destination slot held. A
            // move into an EMPTY slot leaves it empty, unless a Great Person
            // created a new work into it the same turn: live
            // civvis-20261115T114552Z t143, the first swap the host ever
            // carried out (a Hokusai from Astrakhan into Kazan's empty second
            // slot) was reported `museum_swap_not_observed` because a new
            // Monet stood in the vacated slot a turn later. A work the source
            // museum already held is not a new one.
            let vacated = match other {
                Some(_) => source_now == other,
                None => source_now.is_none_or(|kind| !source.iter().any(|work| work.kind == kind)),
            };
            if vacated
                && arrival.is_some_and(|work| work.kind == verb)
                && !source_after.iter().any(|work| work.kind == verb)
            {
                Verdict::Verified
            } else {
                failed("museum_swap_not_observed".to_string())
            }
        }
        // `palace-makes-room-for-the-music`: the work left the Palace and
        // stands in the destination city's slot.
        "palace_rehang" => {
            let (Some(source_id), Some((destination_id, slot))) = (order.subject, order.pos) else {
                return failed("palace_rehang_order_invalid".to_string());
            };
            let works = |state, id| {
                own_city(state, id)
                    .and_then(|city: &civvis::mirror::StateCity| city.great_works.as_deref())
            };
            let (Some(source_after), Some(destination_after)) = (
                works(after, source_id),
                works(after, i64::from(destination_id)),
            ) else {
                return failed("palace_rehang_inventory_unknown".to_string());
            };
            let left = !source_after
                .iter()
                .any(|work| work.kind == verb && work.building == "BUILDING_PALACE");
            let arrived = destination_after.iter().any(|work| {
                work.kind == verb && work.slot == slot && work.building != "BUILDING_PALACE"
            });
            if left && arrived {
                Verdict::Verified
            } else {
                failed(format!(
                    "palace_rehang_not_moved:left={left},arrived={arrived}"
                ))
            }
        }
        "produce" => {
            let Some(city) = order.subject.and_then(|id| own_city(after, id)) else {
                return failed("city_gone".to_string());
            };
            let unit_appeared = unit_appeared_at_city(before, after, city, verb);
            let purchase_conflict =
                production_unit_appearance_conflicts_with_purchase(order, context.same_turn_orders);
            // A later frame on the same turn showing this item queued proves
            // the host accepted a change to `verb` even if interturn events
            // (wall bombardment, wonder completion, tech obsolescence, air-slot
            // exhaustion) cleared the queue before the next turn.
            let queued_later_same_turn = own_city(before, city.id)
                .is_none_or(|prior| prior.producing.as_deref() != Some(verb))
                && context.later_states.iter().any(|state| {
                    state.turn == turn
                        && state.frame > before.frame
                        && own_city(state, city.id)
                            .is_some_and(|later_city| later_city.producing.as_deref() == Some(verb))
                });
            if city.producing.as_deref() == Some(verb) {
                Verdict::Verified
            } else if building_repair_status_unknown(before, city, verb) {
                Verdict::Unverifiable
            } else if city_holds(city, verb) || (unit_appeared && !purchase_conflict) {
                Verdict::Verified
            } else if unit_appeared && purchase_conflict {
                failed("unit_appearance_ambiguous_purchase".to_string())
            } else if queued_later_same_turn {
                Verdict::Verified
            } else if let Some(verdict) = finished_project(before, city, verb) {
                verdict
            } else {
                failed(format!(
                    "producing={}",
                    city.producing.as_deref().unwrap_or("nothing")
                ))
            }
        }
        "purchase" | "purchase_faith" => {
            let Some(city) = order.subject.and_then(|id| own_city(after, id)) else {
                return failed("city_gone".to_string());
            };
            let repair_unknown = building_repair_status_unknown(before, city, verb);
            // A bought unit can walk off in a later frame of the same turn, and
            // income can outrun the price. Then neither the plot nor the treasury
            // shows the purchase: across 60 live logs (2026-11-10) nearly all 150
            // `not_bought` unit purchases had in fact produced the unit.
            let new_unit_of_this_kind = after
                .units
                .iter()
                .any(|unit| unit.kind == verb && own_unit(before, unit.id).is_none());
            let present = (city_holds(city, verb) && !repair_unknown)
                || unit_appeared_at_city(before, after, city, verb)
                || new_unit_of_this_kind;
            let treasury_fell = if order.kind == "purchase_faith" {
                after.faith < before.faith
            } else {
                after.gold < before.gold
            };
            if present || treasury_fell {
                Verdict::Verified
            } else if repair_unknown {
                Verdict::Unverifiable
            } else {
                failed("not_bought".to_string())
            }
        }
        "swap_plot" => native_plot_swap::verify(order, before, after, tiles),
        "buy_plot" => {
            let Some(pos) = order.pos else {
                return failed("no_plot".to_string());
            };
            match tiles.plot(pos) {
                Some(plot) if plot.o == after.seat.local_player => Verdict::Verified,
                Some(_) => failed("plot_not_owned".to_string()),
                None => failed("plot_unseen".to_string()),
            }
        }
        "envoy" => {
            let envoys = |state: &civvis::mirror::StateSnapshot| {
                state
                    .minors
                    .iter()
                    .find(|m| Some(m.player as i64) == order.subject)
                    .map(|m| m.envoys)
            };
            let rose = matches!((envoys(before), envoys(after)), (Some(b), Some(a)) if a > b);
            let spent =
                matches!((before.envoys_free, after.envoys_free), (Some(b), Some(a)) if a < b);
            if rose || spent {
                Verdict::Verified
            } else {
                failed("envoys_unchanged".to_string())
            }
        }
        "sell" | "buy" => {
            if deal_answered(evidence, order.subject)
                || trade_counter::answered(order, turn, before, evidence, &context)
            {
                Verdict::Verified
            } else {
                failed("no_deal_response".to_string())
            }
        }
        "peace" => verify_peace(order.subject, turn, before, after, evidence),
        "war" => match order.subject.and_then(|p| at_war_with(after, p)) {
            Some(true) => Verdict::Verified,
            Some(false) => failed("not_at_war".to_string()),
            None => failed("player_unseen".to_string()),
        },
        // The host's own record of OUR denouncement (`GetDenounceTurn`, the
        // turn it was made, -1 for none) crosses on every rival since #2590;
        // a session asked this turn lands on the next frame with that turn.
        "denounce" => match order.subject.and_then(|p| our_denounce_turn_of(after, p)) {
            Some(Some(since)) if since >= turn as i64 => Verdict::Verified,
            Some(Some(_)) => failed("not_denounced".to_string()),
            Some(None) => Verdict::Unverifiable,
            None => failed("player_unseen".to_string()),
        },
        // CivvisAllianceStep can land the alliance or its prerequisite friendship.
        "friendship" | "alliance" => {
            let Some(rival) = order
                .subject
                .and_then(|p| after.rivals.iter().find(|r| r.player as i64 == p))
            else {
                return failed("player_unseen".to_string());
            };
            let state = rival
                .diplomatic_state
                .as_deref()
                .map(|s| s.strip_prefix("DIPLO_STATE_").unwrap_or(s));
            // GetDeclaredFriendshipTurn can stamp the day a friendship expires.
            // On t72 of civvis-20261224T012700Z Macedon already reported 72
            // before the ask, and still reported 72 while Unfriendly on t73.
            // Only older exports without a state rely on the date alone.
            let declared = rival
                .friendship_turn
                .is_some_and(|since| since >= i64::from(turn))
                && matches!(state, None | Some("DECLARED_FRIEND" | "ALLIED"));
            let alliance = order.kind == "alliance";
            if !rival.at_war && (declared || (alliance && state == Some("ALLIED"))) {
                Verdict::Verified
            } else if alliance {
                failed("not_allied".to_string())
            } else if rival.friendship_turn.is_none() {
                Verdict::Unverifiable
            } else {
                failed("not_friends".to_string())
            }
        }
        "governor_appoint" | "governor_assign" => {
            let governors =
                |state: &civvis::mirror::StateSnapshot| state.governors.clone().unwrap_or_default();
            let seated = governors(after)
                .iter()
                .any(|g| g.kind == verb && Some(g.city) == order.subject);
            let appointed = order.kind == "governor_appoint"
                && governors(after).iter().any(|g| g.kind == verb)
                && !governors(before).iter().any(|g| g.kind == verb);
            // A neutralized Governor cannot take a post, so its refusal says
            // nothing about the order: no strike toward the refusal cooldown.
            let neutralized = governors(before)
                .iter()
                .chain(governors(after).iter())
                .any(|g| g.kind == verb && g.neutralized_turns > 0);
            if seated || appointed {
                Verdict::Verified
            } else if neutralized {
                Verdict::Unverifiable
            } else if order.kind == "governor_appoint" {
                failed("not_appointed".to_string())
            } else {
                failed("not_assigned".to_string())
            }
        }
        "governor_promote" => {
            let (governor, promotion) = verb.split_once(',').unwrap_or((verb, ""));
            let promoted = after.governors.as_ref().is_some_and(|gs| {
                gs.iter()
                    .any(|g| g.kind == governor && g.promotions.iter().any(|p| p == promotion))
            });
            if promoted {
                Verdict::Verified
            } else {
                failed("not_promoted".to_string())
            }
        }
        "research" => {
            if after.research.as_deref() == Some(verb) || after.techs.iter().any(|t| t == verb) {
                Verdict::Verified
            } else {
                failed(format!(
                    "research={}",
                    after.research.as_deref().unwrap_or("nothing")
                ))
            }
        }
        "civic" => {
            if after.civic.as_deref() == Some(verb) || after.civics.iter().any(|c| c == verb) {
                Verdict::Verified
            } else {
                failed(format!(
                    "civic={}",
                    after.civic.as_deref().unwrap_or("nothing")
                ))
            }
        }
        "policy_deck" => {
            let missing: Vec<&str> = verb
                .split(',')
                .filter(|p| !p.is_empty() && !after.policies.iter().any(|have| have == p))
                .collect();
            if missing.is_empty() {
                Verdict::Verified
            } else if context.later_policy_deck {
                failed("superseded_by_policy_deck".to_string())
            } else if let Some(reason) = policy_deck_deferred_reason(evidence, turn, order) {
                failed(reason)
            } else {
                failed(format!("missing={}", missing.join("+")))
            }
        }
        "government" => {
            if after.government.as_deref() == Some(verb) {
                Verdict::Verified
            } else {
                failed(format!(
                    "government={}",
                    after.government.as_deref().unwrap_or("nothing")
                ))
            }
        }
        "pantheon" => {
            if after.pantheon.as_deref() == Some(verb) {
                Verdict::Verified
            } else {
                failed("no_pantheon".to_string())
            }
        }
        "dedication" => match after.dedications.as_ref() {
            Some(dedications) if dedications.iter().any(|dedication| dedication == verb) => {
                Verdict::Verified
            }
            Some(_) => failed("not_dedicated".to_string()),
            None => Verdict::Unverifiable,
        },
        "religion" => {
            let beliefs_held = verb
                .split(',')
                .filter(|b| !b.is_empty())
                .all(|b| after.religion_beliefs.iter().any(|have| have == b));
            let founded = after.founded_religion.is_some() && before.founded_religion.is_none();
            // Founding a religion in Civilization VI is two native steps:
            // `UNITOPERATION_FOUND_RELIGION` consumes the Great Prophet first,
            // and `CivvisReligionFounding.confirm` submits the religion and
            // beliefs once `GetNumBeliefsEarned() > 0` opens on the next tick.
            // When the Prophet activates on the last frame of turn `t`, the
            // first frame of `t + 1` shows the Prophet gone while
            // `prophet_pending` is still true (4 of 12 `not_founded` failures
            // across 40 Deity games).
            let prophet_activated = before
                .units
                .iter()
                .any(|u| u.kind.eq_ignore_ascii_case("UNIT_GREAT_PROPHET"))
                && !after
                    .units
                    .iter()
                    .any(|u| u.kind.eq_ignore_ascii_case("UNIT_GREAT_PROPHET"))
                && after.prophet_pending;
            if founded || beliefs_held || prophet_activated {
                Verdict::Verified
            } else {
                failed("not_founded".to_string())
            }
        }
        "gp_recruit" | "gp_patronize" | "gp_patronize_faith" => {
            // A newly recruited person may activate and disappear before the
            // next turn. A later frame proves its arrival without relying on
            // an operation request or an activation claim.
            if great_person_arrived(verb, before, after) || context.later_great_person {
                Verdict::Verified
            } else {
                failed("no_great_person".to_string())
            }
        }
        "city_focus" => citizen_growth::verify(order, after),
        "city" => verify_city_disposition(order, before, after),
        // A silo's verb is `x:y:weapon`, its source tile and then the device.
        "wmd_strike" => {
            let weapon = verb.rsplit(':').next().unwrap_or("");
            if launch_landed(weapon, before, after, order.pos) {
                Verdict::Verified
            } else {
                failed("device_not_spent".to_string())
            }
        }
        "city_strike" | "encampment_strike" | "district_strike" => {
            if order.pos.is_some_and(|p| target_harmed(before, after, p)) {
                return Verdict::Verified;
            }
            let hit = if order.kind == "city_strike" {
                city_fire::hit(order, turn, before, evidence, context.same_turn_orders)
            } else {
                order
                    .subject
                    .is_some_and(|id| combat_evidence(evidence, turn, id, order.pos))
            };
            if hit {
                Verdict::Verified
            } else {
                failed("target_unharmed".to_string())
            }
        }
        // A hotseat `deal` order: the next turn's `deals` board says whether
        // it landed. See `hotseat_deals::verify`.
        "deal" => hotseat_deals::verify(order, turn, after, evidence),
        _ => Verdict::Unverifiable,
    }
}

/// Verify one order without sibling-order context. The single-order helper
/// remains useful for focused postcondition tests; live settlement supplies
/// the full turn context through `verify_orders` below.
#[cfg(test)]
pub(super) fn verify_order(
    order: &IssuedOrder,
    turn: u32,
    before: &civvis::mirror::StateSnapshot,
    after: &civvis::mirror::StateSnapshot,
    tiles: &civvis::mirror::Snapshot,
    evidence: &[serde_json::Value],
) -> Verdict {
    verify_order_with_context(
        order,
        turn,
        before,
        after,
        tiles,
        evidence,
        VerificationContext {
            later_great_person: false,
            later_states: &[],
            same_turn_orders: &[],
            later_fortified: false,
            later_moved: false,
            later_move_reached: false,
            later_policy_deck: false,
        },
    )
}

/// Every order in `pending` against the frame that followed it.
#[cfg(test)]
pub(super) fn verify_orders(
    pending: &PendingOrders,
    after: &civvis::mirror::StateSnapshot,
    tiles: &civvis::mirror::Snapshot,
    evidence: &[serde_json::Value],
    same_turn_orders: &[IssuedOrder],
) -> Vec<OrderCheck> {
    verify_orders_with_later_fortifications(
        pending,
        after,
        tiles,
        evidence,
        same_turn_orders,
        LaterOrderEvidence {
            states: &[],
            fortified: &std::collections::BTreeSet::new(),
            moved: &std::collections::BTreeSet::new(),
            policy_deck: false,
        },
    )
}

/// Verify pending orders with positive evidence from later same-turn frames.
pub(super) struct LaterOrderEvidence<'a> {
    pub(super) states: &'a [civvis::mirror::StateSnapshot],
    pub(super) fortified: &'a std::collections::BTreeSet<i64>,
    pub(super) moved: &'a std::collections::BTreeSet<i64>,
    pub(super) policy_deck: bool,
}

#[cfg(test)]
pub(super) fn verify_orders_with_later_fortifications(
    pending: &PendingOrders,
    after: &civvis::mirror::StateSnapshot,
    tiles: &civvis::mirror::Snapshot,
    evidence: &[serde_json::Value],
    same_turn_orders: &[IssuedOrder],
    later: LaterOrderEvidence<'_>,
) -> Vec<OrderCheck> {
    verify_orders_with_arrivals(
        pending,
        after,
        tiles,
        evidence,
        same_turn_orders,
        later,
        NativeReadbacks::default(),
    )
}

#[derive(Default)]
struct NativeReadbacks<'a> {
    arrivals: Option<&'a host_move_postconditions::ArrivalLog>,
    formations: Option<&'a native_formation_receipts::Resolved>,
}

fn verify_orders_with_arrivals(
    pending: &PendingOrders,
    after: &civvis::mirror::StateSnapshot,
    tiles: &civvis::mirror::Snapshot,
    evidence: &[serde_json::Value],
    same_turn_orders: &[IssuedOrder],
    later: LaterOrderEvidence<'_>,
    readbacks: NativeReadbacks<'_>,
) -> Vec<OrderCheck> {
    pending
        .orders
        .iter()
        .map(|order| OrderCheck {
            // The per-order endpoint check knows the requested tier, not
            // which submission caused it. Live and audit both resolve that
            // attribution across the turn's exact wire orders first.
            verdict: readbacks
                .formations
                .and_then(|formed| formed.verdict(pending.frame, order))
                .unwrap_or_else(|| {
                    verify_order_with_context(
                        order,
                        pending.turn,
                        &pending.before,
                        after,
                        tiles,
                        evidence,
                        VerificationContext {
                            later_states: later.states,
                            later_great_person: matches!(
                                order.kind.as_str(),
                                "gp_recruit" | "gp_patronize" | "gp_patronize_faith"
                            ) && later.states.iter().any(|state| {
                                state.turn == pending.turn
                                    && state.frame > pending.frame
                                    && great_person_arrived(
                                        order.verb.as_deref().unwrap_or(""),
                                        &pending.before,
                                        state,
                                    )
                            }),
                            same_turn_orders,
                            later_fortified: order
                                .subject
                                .is_some_and(|id| later.fortified.contains(&id)),
                            later_moved: order.subject.is_some_and(|id| later.moved.contains(&id)),
                            later_move_reached: host_move_postconditions::observed_endpoint(
                                pending,
                                order,
                                later.states,
                            ) || readbacks
                                .arrivals
                                .is_some_and(|log| log.reached(pending, order, same_turn_orders)),
                            later_policy_deck: later.policy_deck,
                        },
                    )
                }),
            order: order.clone(),
        })
        .collect()
}

/// The rows that carry one turn's verdicts to the mod: one per checked order
/// and one `turn_verified` tally. `x` carries the verified turn because the
/// order row has no spare column; the mod reads it back as `turn`.
pub(super) fn verdict_rows(turn: u32, checks: &[OrderCheck]) -> Vec<Order> {
    let mut rows = Vec::with_capacity(checks.len() + 1);
    let (mut verified, mut failed, mut unverifiable) = (0usize, 0usize, 0usize);
    for check in checks {
        match &check.verdict {
            Verdict::Verified => {
                verified += 1;
                rows.push(Order {
                    kind: "order_verified",
                    subject: check.order.subject,
                    verb: Some(check.order.label()),
                    pos: Some((turn as i32, -1)),
                });
            }
            Verdict::Failed(why) => {
                failed += 1;
                rows.push(Order {
                    kind: "order_failed",
                    subject: check.order.subject,
                    verb: Some(format!("{} {}", check.order.label(), why)),
                    pos: Some((turn as i32, -1)),
                });
            }
            Verdict::Unverifiable => unverifiable += 1,
        }
    }
    rows.push(Order {
        kind: "turn_verified",
        subject: Some(i64::from(turn)),
        verb: Some(format!(
            "issued={} verified={} failed={} unverifiable={}",
            checks.len(),
            verified,
            failed,
            unverifiable
        )),
        pos: None,
    });
    rows
}

/// Append rows to a reply's `orders` array without disturbing the rest.
pub(super) fn append_rows_to_reply(reply: &str, rows: &[Order]) -> String {
    if rows.is_empty() {
        return reply.to_string();
    }
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(reply) else {
        return reply.to_string();
    };
    let Some(orders) = value.get_mut("orders").and_then(|o| o.as_array_mut()) else {
        return reply.to_string();
    };
    for row in rows {
        if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&row.to_json()) {
            orders.push(parsed);
        }
    }
    value.to_string()
}

/// The verdict rows for every pending frame the new frame answers, and the
/// pending list trimmed to what is still waiting.
#[cfg(test)]
pub(super) fn settle_pending_orders(
    pending: &mut Vec<PendingOrders>,
    events: &Path,
    after: &civvis::mirror::StateSnapshot,
    tiles: &civvis::mirror::Snapshot,
    refusals: &mut HostOrderRefusals,
) -> Vec<Order> {
    settle_pending_orders_with_moves(pending, events, after, tiles, refusals).0
}

pub(super) fn settle_pending_orders_with_moves(
    pending: &mut Vec<PendingOrders>,
    events: &Path,
    after: &civvis::mirror::StateSnapshot,
    tiles: &civvis::mirror::Snapshot,
    refusals: &mut HostOrderRefusals,
) -> (Vec<Order>, host_move_refusal::Readbacks) {
    let answered: Vec<PendingOrders> = {
        let (done, waiting): (Vec<_>, Vec<_>) = std::mem::take(pending)
            .into_iter()
            .partition(|p| p.turn < after.turn);
        *pending = waiting;
        done
    };
    if answered.is_empty() {
        return (Vec::new(), host_move_refusal::Readbacks::new());
    }
    let turns: Vec<u32> = answered.iter().flat_map(|p| [p.turn, p.turn + 1]).collect();
    let verifying_builder_repairs = answered.iter().any(|frame| {
        frame
            .orders
            .iter()
            .any(|order| order.kind == "unit" && order.verb.as_deref() == Some("REPAIR"))
    });
    let verifying_levies = answered
        .iter()
        .flat_map(|frame| &frame.orders)
        .any(|order| order.kind == "levy");
    let needs = ReceiptNeeds {
        repairs: verifying_builder_repairs,
        levies: verifying_levies,
        detours: native_settler_detour::needs_quotes(&answered, after),
    };
    let (evidence, states, arrivals) = ledger_evidence_and_states(events, &turns, needs);
    let mut rows = Vec::new();
    refusals.settler_detour.observe(&answered, after, &evidence);
    let mut move_readbacks = host_move_refusal::Readbacks::new();
    let mut same_turn_orders: std::collections::BTreeMap<u32, Vec<IssuedOrder>> =
        Default::default();
    let mut formation_attempts: std::collections::BTreeMap<
        u32,
        native_formation_receipts::TurnAttempts,
    > = Default::default();
    for frame in &answered {
        same_turn_orders
            .entry(frame.turn)
            .or_default()
            .extend(frame.orders.iter().cloned());
        formation_attempts.entry(frame.turn).or_default().record(
            frame.frame,
            &frame.orders,
            Some(&frame.before),
        );
    }
    let formation_receipts: std::collections::BTreeMap<_, _> = formation_attempts
        .into_iter()
        .map(|(turn, attempts)| (turn, attempts.resolve(turn, after, &states, &evidence)))
        .collect();
    let mut by_turn: std::collections::BTreeMap<u32, Vec<OrderCheck>> = Default::default();
    for frame in &answered {
        let context = same_turn_orders
            .get(&frame.turn)
            .map_or(&[][..], Vec::as_slice);
        let later_fortified = later_fortified_units(&states, frame.turn, frame.frame);
        let later_moved = later_moved_units(&answered, frame.turn, frame.frame);
        let later_policy_replan =
            later_policy_deck_matches(&answered, frame.turn, frame.frame, after);
        let checks = verify_orders_with_arrivals(
            frame,
            after,
            tiles,
            &evidence,
            context,
            LaterOrderEvidence {
                states: &states,
                fortified: &later_fortified,
                moved: &later_moved,
                policy_deck: later_policy_replan,
            },
            NativeReadbacks {
                arrivals: Some(&arrivals),
                formations: formation_receipts.get(&frame.turn),
            },
        );
        super::friendship_refusals::observe_opinions(&frame.before, &checks, refusals);
        host_move_refusal::collect(&mut move_readbacks, frame.turn, frame.frame, &checks);
        by_turn.entry(frame.turn).or_default().extend(checks);
    }
    for (turn, checks) in by_turn {
        // The contract's memory reads the checks here, where an `IssuedOrder`
        // is still paired with its own verdict. The verdict ROWS below carry
        // the turn in `pos` and cannot be joined back to the order that earned
        // them, which is why nothing downstream has ever been able to.
        native_formation_receipts::observe_refusals(refusals, &checks, turn);
        rows.extend(verdict_rows(turn, &checks));
    }
    (rows, move_readbacks)
}

/// Replay a recorded run's orders against its own frames.
///
/// `orders_path` holds the rows the brain wrote to `orders.sqlite`, one JSON
/// object per line (`turn`, `kind`, `subject`, `verb`, `x`, `y`, and optionally
/// `frame`); the frames
/// and the evidence come from the run's `events.jsonl`. Prints one JSON line:
/// what the checks verified, what failed and why, and the mod's own
/// `orders_reported` for the same turns, so the gap can be measured on a run
/// that was played before the checks existed. The board is not replayed, so
/// the plot-bound checks (`buy_plot`, `PILLAGE`, `REPAIR`) are counted apart
/// as `plot_bound` rather than as failures.
pub(super) fn audit_orders(events: &Path, orders_path: &Path) {
    let mut by_frame: std::collections::BTreeMap<(u32, u32), Vec<IssuedOrder>> = Default::default();
    for line in std::fs::read_to_string(orders_path)
        .unwrap_or_default()
        .lines()
    {
        let Ok(row) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let Some(turn) = row.get("turn").and_then(|t| t.as_u64()) else {
            continue;
        };
        let frame = row
            .get("frame")
            .and_then(|frame| frame.as_u64())
            .unwrap_or(0);
        let kind = row
            .get("kind")
            .and_then(|k| k.as_str())
            .unwrap_or("")
            .to_string();
        if kind.is_empty() || VERDICT_ROW_KINDS.contains(&kind.as_str()) {
            continue;
        }
        let x = row.get("x").and_then(|v| v.as_i64());
        let y = row.get("y").and_then(|v| v.as_i64());
        by_frame
            .entry((turn as u32, frame as u32))
            .or_default()
            .push(IssuedOrder {
                kind,
                subject: row.get("subject").and_then(|v| v.as_i64()),
                verb: row.get("verb").and_then(|v| v.as_str()).map(str::to_string),
                pos: match (x, y) {
                    (Some(x), Some(y)) => Some((x as i32, y as i32)),
                    _ => None,
                },
            });
    }
    let raw = std::fs::read_to_string(events).unwrap_or_default();
    let mut frames: std::collections::BTreeMap<u32, civvis::mirror::StateSnapshot> =
        Default::default();
    let mut frame_states: std::collections::BTreeMap<(u32, u32), civvis::mirror::StateSnapshot> =
        Default::default();
    let mut all_states: Vec<civvis::mirror::StateSnapshot> = Vec::new();
    let mut reported: std::collections::BTreeMap<u32, (i64, i64)> = Default::default();
    let mut evidence: Vec<serde_json::Value> = Vec::new();
    let mut seat: Option<civvis::mirror::Seat> = None;
    let mut arrivals = host_move_postconditions::ArrivalLog::default();
    let audited_turns: std::collections::BTreeSet<_> =
        by_frame.keys().map(|&(turn, _)| u64::from(turn)).collect();
    for line in raw.lines() {
        let Ok(event) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let kind = event.get("kind").and_then(|k| k.as_str()).unwrap_or("");
        if event
            .get("turn")
            .and_then(|turn| turn.as_u64())
            .is_some_and(|turn| audited_turns.contains(&turn))
        {
            arrivals.note(&event, kind, seat.as_ref());
        }
        if kind == "seat" {
            arrivals.note_seat(&event);
            seat = serde_json::from_value(event).ok();
        } else if kind == "state" {
            // The opening board of each turn: the one the orders were decided on.
            match serde_json::from_value::<civvis::mirror::StateSnapshot>(event) {
                Ok(mut state) => {
                    if let Some(seat) = &seat {
                        state.seat = seat.clone();
                    }
                    frame_states
                        .entry((state.turn, state.frame))
                        .or_insert_with(|| state.clone());
                    frames.entry(state.turn).or_insert_with(|| state.clone());
                    all_states.push(state);
                }
                Err(why) => eprintln!("audit: state frame skipped: {why}"),
            }
        } else if kind == "turn" && event.get("ctx").and_then(|c| c.as_str()) == Some("agent") {
            if let (Some(turn), Some(seen)) = (
                event.get("turn").and_then(|t| t.as_u64()),
                event.get("orders_seen").and_then(|n| n.as_i64()),
            ) {
                let ok = event
                    .get("orders_reported")
                    .or_else(|| event.get("orders_applied"))
                    .and_then(|n| n.as_i64())
                    .unwrap_or(0);
                let entry = reported.entry(turn as u32).or_insert((0, 0));
                entry.0 += seen;
                entry.1 += ok;
            }
        } else if EVIDENCE_KINDS.contains(&kind) {
            evidence.push(event);
        }
    }
    let tiles = civvis::mirror::Snapshot::from_chunks(&[]);
    let (mut verified, mut failed, mut unverifiable, mut plot_bound, mut unframed) =
        (0, 0, 0, 0, 0);
    let (mut seen, mut ok) = (0i64, 0i64);
    let mut reasons: std::collections::BTreeMap<String, usize> = Default::default();
    let mut by_kind: std::collections::BTreeMap<String, [usize; 3]> = Default::default();
    let mut counted_reported_turns = std::collections::BTreeSet::new();
    let mut same_turn_orders: std::collections::BTreeMap<u32, Vec<IssuedOrder>> =
        Default::default();
    let mut formation_attempts: std::collections::BTreeMap<
        u32,
        native_formation_receipts::TurnAttempts,
    > = Default::default();
    for ((turn, frame), orders) in &by_frame {
        same_turn_orders
            .entry(*turn)
            .or_default()
            .extend(orders.iter().cloned());
        formation_attempts.entry(*turn).or_default().record(
            *frame,
            orders,
            frame_states.get(&(*turn, *frame)),
        );
    }
    let mut formation_receipts: std::collections::BTreeMap<
        u32,
        native_formation_receipts::Resolved,
    > = Default::default();
    // Precomputed because the loop below consumes `by_frame`: for each frame,
    // the units the decider moved in a LATER frame of the same turn. See
    // `later_moved_units` for why a FORTIFY they overrode is not a bridge
    // failure.
    let later_moved_by_frame: std::collections::BTreeMap<
        (u32, u32),
        std::collections::BTreeSet<i64>,
    > = by_frame
        .keys()
        .map(|&(turn, frame)| {
            let moved = by_frame
                .iter()
                .filter(|((t, f), _)| *t == turn && *f > frame)
                .flat_map(|(_, orders)| orders.iter())
                .filter(|order| order.verb.as_deref() == Some("MOVE_TO"))
                .filter_map(|order| order.subject)
                .collect();
            ((turn, frame), moved)
        })
        .collect();
    // A later policy deck is only useful as supersession evidence when the
    // final answering frame contains its requested cards. This mirrors the
    // live settlement path while keeping the replay loop free to consume
    // `by_frame` below.
    let later_policy_deck_by_frame: std::collections::BTreeMap<(u32, u32), bool> = by_frame
        .keys()
        .map(|&(turn, frame)| {
            let matched = frames.get(&(turn + 1)).is_some_and(|after| {
                by_frame
                    .iter()
                    .filter(|((t, f), _)| *t == turn && *f > frame)
                    .flat_map(|(_, orders)| orders.iter())
                    .any(|order| policy_deck_cards_present(order, after))
            });
            ((turn, frame), matched)
        })
        .collect();
    for ((turn, frame), orders) in by_frame {
        let Some(before) = frame_states
            .get(&(turn, frame))
            .or_else(|| frames.get(&turn))
        else {
            unframed += orders.len();
            continue;
        };
        let Some(after) = frames.get(&(turn + 1)) else {
            unframed += orders.len();
            continue;
        };
        let formed = formation_receipts.entry(turn).or_insert_with(|| {
            formation_attempts[&turn].resolve(turn, after, &all_states, &evidence)
        });
        if counted_reported_turns.insert(turn) {
            if let Some((s, a)) = reported.get(&turn) {
                seen += s;
                ok += a;
            }
        }
        let window: Vec<serde_json::Value> = evidence
            .iter()
            .filter(|e| {
                e.get("turn")
                    .and_then(|t| t.as_u64())
                    .is_some_and(|t| t == u64::from(turn) || t == u64::from(turn) + 1)
            })
            .cloned()
            .collect();
        let pending = PendingOrders {
            turn,
            frame,
            orders,
            before: before.clone(),
        };
        let context = same_turn_orders.get(&turn).map_or(&[][..], Vec::as_slice);
        let later_fortified = later_fortified_units(&all_states, turn, frame);
        let later_moved = later_moved_by_frame
            .get(&(turn, frame))
            .cloned()
            .unwrap_or_default();
        let later_policy_replan = later_policy_deck_by_frame
            .get(&(turn, frame))
            .copied()
            .unwrap_or(false);
        for check in verify_orders_with_arrivals(
            &pending,
            after,
            &tiles,
            &window,
            context,
            LaterOrderEvidence {
                states: &all_states,
                fortified: &later_fortified,
                moved: &later_moved,
                policy_deck: later_policy_replan,
            },
            NativeReadbacks {
                arrivals: Some(&arrivals),
                formations: Some(formed),
            },
        ) {
            let label = match check.order.kind.as_str() {
                "unit" => check
                    .order
                    .label()
                    .split(':')
                    .take(2)
                    .collect::<Vec<_>>()
                    .join(":"),
                kind => kind.to_string(),
            };
            let slot = by_kind.entry(label).or_insert([0, 0, 0]);
            match check.verdict {
                Verdict::Verified => {
                    verified += 1;
                    slot[0] += 1;
                }
                Verdict::Failed(why)
                    if why == "plot_unseen" || why == "not_pillaged" || why == "not_repaired" =>
                {
                    plot_bound += 1;
                }
                Verdict::Failed(why) => {
                    failed += 1;
                    slot[1] += 1;
                    let key = why.split('=').next().unwrap_or(&why).to_string();
                    *reasons.entry(key).or_default() += 1;
                }
                Verdict::Unverifiable => {
                    unverifiable += 1;
                    slot[2] += 1;
                }
            }
        }
    }
    println!(
        "{}",
        serde_json::json!({
            "issued": verified + failed + unverifiable + plot_bound + unframed,
            "verified": verified,
            "failed": failed,
            "unverifiable": unverifiable,
            "plot_bound": plot_bound,
            "unframed": unframed,
            "reported_seen": seen,
            "reported_ok": ok,
            "reasons": reasons,
            "by_kind": by_kind,
        })
    );
}

/// What the frame can say about a city project that has left production.
///
/// A project leaves nothing for `city_holds` to list, so one that finished
/// reads exactly like one the host refused: `producing=nothing`. The wall
/// repair finishes in a single turn, so it always read that way: all 10 repairs
/// in 10 live games (2026-11-10) reported failure, and the walls were back in 9.
/// Three such reports on one city withhold its next repair for ten turns
/// (`ORDER_REFUSAL_STRIKES`), which is when a besieged city needs it most.
///
/// The walls are the repair's own witness. Any other project that was already
/// running when this order went out has finished. One first ordered here may
/// equally have been refused, and the frame cannot say which.
fn finished_project(
    before: &civvis::mirror::StateSnapshot,
    city: &civvis::mirror::StateCity,
    verb: &str,
) -> Option<Verdict> {
    if !verb.starts_with("PROJECT_") || city.producing.is_some() {
        return None;
    }
    let prior = own_city(before, city.id)?;
    if verb == "PROJECT_REPAIR_OUTER_DEFENSES" {
        if city.wall_damage < prior.wall_damage || prior.producing.as_deref() == Some(verb) {
            return Some(Verdict::Verified);
        }
        // Interturn bombardment cancels a queued wall repair and leaves the
        // queue empty; rising wall damage cannot distinguish refusal from an
        // accepted repair cancelled by enemy fire.
        return (city.wall_damage > prior.wall_damage).then_some(Verdict::Unverifiable);
    }
    Some(if prior.producing.as_deref() == Some(verb) {
        Verdict::Verified
    } else {
        Verdict::Unverifiable
    })
}
