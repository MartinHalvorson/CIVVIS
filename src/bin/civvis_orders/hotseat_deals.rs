//! Hotseat deals answered by this seat's own price (gene
//! `own-price-answers-the-deal`, `src/ai/advanced/own_price_answers_the_deal.rs`):
//! the `deal` orders of contract "deals v1"
//! (`~/civvis-civ6-runs/hotseat/findings/trade-deals-design.md` section 4b).
//!
//! On the turn's opening frame, each proposer gets at most one
//! order: `ACCEPT`, `REJECT` or `COUNTER;give=<items>;get=<items>`, with the
//! deal's board `id` in `x` so the mod answers only the deal that was priced
//! (`deal_changed` otherwise). The price is `civvis::trade_decider`'s, from
//! this seat's board alone. The host can only send an AI an acceptance.

use civvis::trade_decider::answer::{self, Answer, Exchange};
use civvis::trade_decider::board::DealBoard;
use civvis::trade_decider::limits::TradeLimits;
use civvis::trade_decider::propose::EngineOffer;
use civvis::trade_decider::value::Position;
use std::collections::{BTreeMap, BTreeSet};

/// Our Great Works' type names to their object class, for pricing ours.
fn own_works(state: &civvis::mirror::StateSnapshot) -> BTreeMap<String, String> {
    state
        .cities
        .iter()
        .flat_map(|city| city.great_works.iter().flatten())
        .map(|work| (work.kind.clone(), work.object.clone()))
        .collect()
}

/// This seat's position for pricing, with what the deal board says that the
/// plain state does not: the free Great Work walls, and the stockpile cap
/// (one cap for every strategic resource in Gathering Storm; the smallest is
/// taken).
fn position_for(
    state: &civvis::mirror::StateSnapshot,
    board: &DealBoard,
    lane: Option<civvis::ai::VictoryTarget>,
) -> Position {
    let mut position = Position::from_board(state, lane);
    position.great_work_room = board.great_work_room.clone();
    if let Some(cap) = board
        .strategic_caps
        .values()
        .copied()
        .filter(|cap| *cap > 0.0)
        .min_by(f64::total_cmp)
    {
        position.strategic_cap = cap;
    }
    position
}

#[derive(Default)]
pub(super) struct Replies {
    pub orders: Vec<super::Order>,
    pub notes: Vec<String>,
    pub invitation: bool,
}

/// The supported `deal` replies on `state`'s board, at most one per
/// proposer, and a journal note for each. Nothing off the opening frame, and
/// nothing on a board with no readable `deals`.
pub(super) fn answer_orders_with_invitations(
    state: &civvis::mirror::StateSnapshot,
    lane: Option<civvis::ai::VictoryTarget>,
    price_trades: bool,
    refusals: &super::HostOrderRefusals,
    welcomes: impl Fn(usize, usize) -> bool,
) -> Replies {
    let mut replies = Replies::default();
    if !state.shows_the_opening() {
        return replies;
    }
    let Some(raw) = state.deals.as_ref() else {
        return replies;
    };
    // Most frames have no proposal. Avoid parsing the whole market to
    // discover that, especially when only a war invitation can get an answer.
    if !raw["incoming"].as_array().is_some_and(|incoming| {
        incoming
            .iter()
            .any(|offer| price_trades || offer["get"][0]["name"] == "JOINT_WAR")
    }) {
        return replies;
    }
    let Some(board) = DealBoard::from_json(raw) else {
        return replies;
    };
    // One bare strategic invitation uses this frame's diplomacy session.
    // No barter valuation, second reply or fresh proposal can share it.
    for deal in &board.incoming {
        if state
            .rivals
            .iter()
            .any(|rival| rival.player == deal.from && rival.at_war)
        {
            continue;
        }
        let Some(target) = super::joint_war::invited_target(state, deal) else {
            continue;
        };
        let Ok(id) = i32::try_from(deal.id) else {
            continue;
        };
        let verb = if welcomes(deal.from, target) {
            "ACCEPT"
        } else {
            "REJECT"
        };
        replies
            .notes
            .push(format!("joint_war_offer={}:{}:{verb}", deal.from, target));
        replies.orders.push(super::Order {
            kind: "deal",
            subject: Some(deal.from as i64),
            verb: Some(verb.to_owned()),
            pos: Some((id, 0)),
        });
        replies.invitation = true;
        return replies;
    }
    if !price_trades {
        return replies;
    }
    let position = position_for(state, &board, lane);
    let works = own_works(state);
    let limits = TradeLimits::of(&state.seat);
    let turn = i64::from(state.turn);
    let mut seen: BTreeSet<usize> = BTreeSet::new();
    for deal in &board.incoming {
        if !seen.insert(deal.from) {
            continue;
        }
        let Ok(id) = i32::try_from(deal.id) else {
            replies
                .notes
                .push(format!("own_price_deal={}:id_out_of_range", deal.from));
            continue;
        };
        // In Hot Seat, Firaxis's DealManager sometimes returns a one-sided
        // AI counter giving small Gold for nothing (`give: []`). Ignore those
        // glitch offers instead of farming free Gold from computer players.
        if deal.from_kind == "ai" && deal.terms.give.is_empty() {
            replies.notes.push(format!(
                "own_price_deal={}:ai_one_sided_gift_ignored",
                deal.from
            ));
            continue;
        }
        let position = &position;
        let partner = state.rivals.iter().find(|rival| rival.player == deal.from);
        if partner.is_some_and(|rival| rival.at_war) {
            replies
                .notes
                .push(format!("own_price_deal={}:at_war_ignored", deal.from));
            continue;
        }
        if deal.from_kind != "ai" && limits.bar(&deal.terms) {
            replies
                .notes
                .push(format!("own_price_deal={}:REJECT:lobby_bars_it", deal.from));
            replies.orders.push(super::Order {
                kind: "deal",
                subject: Some(deal.from as i64),
                verb: Some("REJECT".to_string()),
                pos: Some((id, 0)),
            });
            continue;
        }
        let mut refused = answer::refused_terms(&board.outcomes, deal.from, turn);
        if board.is_person(deal.from) {
            refused.extend(
                board
                    .refused_by_person
                    .iter()
                    .filter_map(|(_, _, terms)| terms.key()),
            );
        }
        // In Hot Seat, a counterpart's counteroffer (`deal.counter_of`) leaves our
        // earlier outgoing offer open in `board.outgoing` instead of moving it to
        // `board.outcomes`. Treat that countered outgoing offer's terms as refused
        // so we never bounce the exact same terms back.
        if let Some(counter_of) = deal.counter_of {
            refused.extend(
                board
                    .outgoing
                    .iter()
                    .filter(|out| out.to == deal.from && out.id == counter_of)
                    .filter_map(|out| out.terms.key()),
            );
        }
        let exchange = Exchange {
            counters_sent: answer::counters_sent(deal, &board.outcomes, turn),
            refused,
            limits,
        };
        let net = deal
            .terms
            .deal(&works)
            .map_or(f64::NAN, |priced| position.net(&priced, partner));
        // The person is booking the terms we published in Quick Deals. The
        // host matched every item to the reviewed quote. Keep the posted
        // price when the still-legal deal arrives, rather than negotiating
        // it under the manual barter book. The engine revalidates on close.
        let quoted = deal.from_kind == "person"
            && board.quick_deals_quotes.get(&deal.from) == Some(&deal.id)
            && net.is_finite();
        let answered = if quoted {
            Some(Answer::Accept)
        } else {
            answer::answer(position, deal, partner, &works, &exchange)
        };
        let Some(answered) = answered else {
            replies
                .notes
                .push(format!("own_price_deal={}:unpriced", deal.from));
            continue;
        };
        // If the exact counter we would send is already live in `board.outgoing`
        // for this counterpart, don't re-send it every turn: Civ VI Hot Seat leaves
        // both deals open until the counterpart answers, so resending burns our
        // Hot Seat deal session and triggers repeated `deal_still_incoming` failures.
        if deal.from_kind != "ai"
            && matches!(&answered, Answer::Counter(terms) if counter_already_pending(&board, deal.from, terms))
        {
            replies.notes.push(format!(
                "own_price_deal={}:counter_pending:net={net:.0}",
                deal.from
            ));
            continue;
        }
        let (verb, counter_fallback) = match &answered {
            Answer::Accept => ("ACCEPT".to_string(), false),
            Answer::Reject(_) => ("REJECT".to_string(), false),
            Answer::Counter(terms) => match terms.render() {
                Some(items) => {
                    let counter = format!("COUNTER;{items}");
                    if deal.from_kind != "ai"
                        && counter_refused_by_host(refusals, state.turn, deal.from, id, &counter)
                    {
                        ("REJECT".to_string(), true)
                    } else {
                        (counter, false)
                    }
                }
                None => ("REJECT".to_string(), false),
            },
        };
        let why = match &answered {
            Answer::Accept if quoted => ":quick_deals_quote".to_string(),
            Answer::Reject(why) => format!(":{why}"),
            Answer::Counter(_) if counter_fallback => ":counter_refused".to_string(),
            _ => String::new(),
        };
        // CivvisTrade.seatOrder returns deal_not_human for every other
        // reply to an AI. Keep the price in the journal and leave that
        // offer pending. A later turn can still find it worth taking.
        let action = verb.split(';').next().unwrap_or("");
        if deal.from_kind == "ai" && !matches!(answered, Answer::Accept) {
            replies.notes.push(format!(
                "own_price_deal={}:ai_accept_only:{action}{why}:net={net:.0}",
                deal.from
            ));
            continue;
        }
        replies.notes.push(format!(
            "own_price_deal={}:{action}{why}:net={net:.0}",
            deal.from
        ));
        replies.orders.push(super::Order {
            kind: "deal",
            subject: Some(deal.from as i64),
            verb: Some(verb),
            pos: Some((id, 0)),
        });
    }
    replies
}

/// Whether `terms` is already live in `board.outgoing` for `to`.
fn counter_already_pending(
    board: &DealBoard,
    to: usize,
    terms: &civvis::trade_decider::board::Terms,
) -> bool {
    let Some(key) = terms.key() else {
        return false;
    };
    board
        .outgoing
        .iter()
        .any(|out| out.to == to && out.terms.key().as_deref() == Some(key.as_str()))
}

/// Whether a rendered `COUNTER;give=...;get=...` verb carries `item`
/// (`OPEN_BORDERS`, `RESOURCE_HORSES`, `GOLD`, `FAVOR`, `GREATWORK#<id>` or
/// `GREATWORK`).
fn counter_carries_item(verb: &str, item: &str) -> bool {
    let Some(body) = verb.strip_prefix("COUNTER;") else {
        return false;
    };
    body.split(';').any(|side| {
        side.strip_prefix("give=")
            .or_else(|| side.strip_prefix("get="))
            .is_some_and(|list| {
                list.split(',').any(|token| {
                    let head = token.split(['=', '@']).next().unwrap_or("");
                    head == item || (item == "GREATWORK" && head.starts_with("GREATWORK#"))
                })
            })
    })
}

/// Whether the host recently refused a `COUNTER` on this same incoming deal
/// `(from, id)` because an item or the terms could not be built
/// (`deal_item_refused:*`, `deal_item_unsupported:*`, `deal_invalid`,
/// `deal_empty`). Transient session refusals (`deal_session_open`, etc.) do
/// not match.
fn counter_refused_by_host(
    refusals: &super::HostOrderRefusals,
    turn: u32,
    from: usize,
    id: i32,
    verb: &str,
) -> bool {
    let subject = Some(from as i64);
    let pos = Some((id, 0));
    refusals.failed_on.iter().any(|(key, &failed)| {
        let (kind, Some(prior_verb), prior_subject, prior_pos) = key else {
            return false;
        };
        if kind != "deal"
            || *prior_subject != subject
            || *prior_pos != pos
            || !prior_verb.starts_with("COUNTER;")
            || !(1..super::ORDER_REFUSAL_COOLDOWN_TURNS).contains(&turn.saturating_sub(failed))
        {
            return false;
        }
        let Some(record) = refusals.seen.get(key) else {
            return false;
        };
        let reason = record.reason.as_str();
        if prior_verb == verb
            && matches!(
                reason,
                "deal_refused:deal_invalid" | "deal_refused:deal_empty"
            )
        {
            return true;
        }
        reason
            .strip_prefix("deal_refused:deal_item_refused:")
            .or_else(|| reason.strip_prefix("deal_refused:deal_item_unsupported:"))
            .is_some_and(|item| counter_carries_item(verb, item))
    })
}

/// Our luxuries the host lately refused to put into an opening proposal, each
/// with the buyers it refused them for on the previous turn. A refused item
/// on the other side says nothing about our supply.
fn refused_offer_items(
    refusals: &super::HostOrderRefusals,
    turn: u32,
) -> BTreeMap<&str, BTreeSet<usize>> {
    let mut items: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
    for (key, &failed) in &refusals.failed_on {
        let (kind, Some(verb), Some(to), _) = key else {
            continue;
        };
        let age = turn.saturating_sub(failed);
        if kind != "deal" || !(1..super::ORDER_REFUSAL_COOLDOWN_TURNS).contains(&age) {
            continue;
        }
        let Some((name, _)) = verb
            .strip_prefix("PROPOSE;give=")
            .and_then(|items| items.split_once(";get="))
            .and_then(|(give, _)| give.split_once('='))
        else {
            continue;
        };
        let refused = refusals.seen.get(key).is_some_and(|record| {
            record
                .reason
                .strip_prefix("deal_refused:deal_item_refused:")
                == Some(name)
        });
        if refused {
            let buyers = items.entry(name).or_default();
            if let (1, Ok(to)) = (age, usize::try_from(*to)) {
                buyers.insert(to);
            }
        }
    }
    items
}

/// Can we rule out giving this luxury to this buyer? A complete list
/// accounts for every luxury on our side of a clean working deal.
///
/// A luxury the host leaves off a buyer's list is one of two things. Copies
/// other players trade to us are in our count, and the host does not let us
/// pass them on to anyone. A copy promised in a pending offer is hidden by
/// the control mod, and the host still takes it. On an incomplete list
/// a refusal tells them apart. A refused luxury waits until the host lists it
/// again or the refusal is forgotten. On the 296 seat logs of 2026-12-24 this
/// spares 55 of 89 refused proposals and holds back none of the 163 that were
/// sent; trusting the list alone would have held back 14 of those.
///
/// A board without the list says nothing about our supply: there only the
/// same buyer waits for the refusal to expire.
fn unavailable_luxury(
    refused: &BTreeMap<&str, BTreeSet<usize>>,
    partner: &civvis::mirror::StateRival,
    name: &str,
) -> bool {
    match &partner.our_tradeable_resources {
        Some(listed) => {
            (partner.our_luxury_menu_complete || refused.contains_key(name))
                && listed.get(name).is_none_or(|n| *n <= 0)
        }
        None => refused
            .get(name)
            .is_some_and(|buyers| buyers.contains(&partner.player)),
    }
}

/// Counterparts whose `PROPOSE` the host recently refused with `deal_cooldown`
/// (e.g. a stale hotseat session whose `seat.proposed[to]` never reached
/// `board.outcomes`) or `deal_pending_exists`. Filtering them inside
/// `propose_with_engine_offers` lets the seat propose to the next eligible
/// partner instead of burning turns repeating a cooldown refusal.
fn refused_propose_partners(refusals: &super::HostOrderRefusals, turn: u32) -> BTreeSet<usize> {
    let cooldown = u32::try_from(civvis::trade_decider::propose::PROPOSE_COOLDOWN_TURNS)
        .unwrap_or(5)
        .saturating_sub(1);
    let mut blocked = BTreeSet::new();
    for (key, &failed) in &refusals.failed_on {
        let (kind, Some(verb), Some(to), None) = key else {
            continue;
        };
        if kind != "deal" || !verb.starts_with("PROPOSE;") {
            continue;
        }
        let age = turn.saturating_sub(failed);
        if age == 0 {
            continue;
        }
        let Some(record) = refusals.seen.get(key) else {
            continue;
        };
        let skip = match record.reason.as_str() {
            "deal_refused:deal_cooldown" => age < cooldown,
            "deal_refused:deal_pending_exists" => age == 1,
            _ => false,
        };
        if skip {
            if let Ok(player) = usize::try_from(*to) {
                blocked.insert(player);
            }
        }
    }
    blocked
}

/// `own-price-proposes-the-deal`: this turn's one proposal, if the seat has
/// a deal worth proposing (`trade_decider::propose`), as a `PROPOSE` order,
/// with its journal note. Nothing off the opening frame or without a board.
/// The person is asked only in this seat's window of the table's rotation
/// (`propose::person_slot_open`, by the seat's own player id and the
/// table's player count from its `seat` record).
pub(super) fn propose_order(
    state: &civvis::mirror::StateSnapshot,
    lane: Option<civvis::ai::VictoryTarget>,
    refusals: &super::HostOrderRefusals,
    engine_offers: &[(usize, EngineOffer)],
) -> Option<(super::Order, String)> {
    if state.frame != 0 {
        return None;
    }
    let board = state.deals.as_ref().and_then(DealBoard::from_json)?;
    let position = position_for(state, &board, lane);
    let person_window = civvis::trade_decider::propose::person_slot_open(
        i64::from(state.seat.local_player),
        i64::try_from(state.seat.players).unwrap_or(0),
        i64::from(state.turn),
    );
    let limits = TradeLimits::of(&state.seat);
    let refused = refused_offer_items(refusals, state.turn);
    let blocked_partners = refused_propose_partners(refusals, state.turn);
    // Replies and proposals share one snapshot. A bid just accepted can
    // take our last spare before a new proposal reaches another buyer.
    let committed = |name: &str| {
        let claimed = board
            .incoming
            .iter()
            .flat_map(|deal| &deal.terms.give)
            .filter(|item| item.name.as_deref() == Some(name))
            .count();
        claimed > 0 && position.luxuries.get(name).copied().unwrap_or(0) <= 1 + claimed as i64
    };
    let proposal = civvis::trade_decider::propose::propose_with_engine_offers(
        &position,
        &state.rivals,
        &board,
        &own_works(state),
        person_window,
        engine_offers,
        |partner, terms| {
            !blocked_partners.contains(&partner.player)
                && !limits.bar(terms)
                && !terms.give.iter().any(|item| {
                    item.class.as_deref() == Some("luxury")
                        && item.name.as_deref().is_some_and(|name| {
                            committed(name) || unavailable_luxury(&refused, partner, name)
                        })
                })
        },
    )?;
    let items = proposal.terms.render()?;
    Some((
        super::Order {
            kind: "deal",
            subject: Some(proposal.to as i64),
            verb: Some(format!("PROPOSE;{items}")),
            pos: None,
        },
        format!(
            "own_price_propose={}:gain={:.0}",
            proposal.to, proposal.gain
        ),
    ))
}

/// The next turn's verdict on a `deal` order, from that turn's opening
/// `deals` board (contract "deals v1", section 4c) and the seat's own
/// `deal_answer` record of the send:
///   * ACCEPT / REJECT / COUNTER are verified once the deal they answered
///     (`x`, its board id) is no longer on `incoming` from that seat;
///   * PROPOSE is verified while it waits on `outgoing` for that seat, or
///     once an outcome of it with that seat was seen after the order's turn
///     (the other seat plays between our two turns, so an answered proposal
///     is already off `outgoing` when we look);
///   * WITHDRAW is verified once nothing of ours waits for that seat.
///
/// An order the mod refused when it applied it (`deal_refused`) or a send
/// that failed inside its session (`deal_answer` with `sent:false`) fails
/// with the mod's own reason. A board with no readable
/// `deals` (a mod from before #6045) proves nothing either way. So a
/// proposal the mod refuses (`deal_item_refused:…`, `deal_invalid`) fails
/// the same way on every turn it is sent, and `HostOrderRefusals` withholds
/// it after `ORDER_REFUSAL_STRIKES` (see `withheld_deal_orders`).
pub(super) fn verify(
    order: &super::IssuedOrder,
    turn: u32,
    after: &civvis::mirror::StateSnapshot,
    evidence: &[serde_json::Value],
) -> super::Verdict {
    let failed = |why: &str| super::Verdict::Failed(why.to_string());
    let Some(subject) = order.subject else {
        return failed("no_subject");
    };
    let Some(board) = after.deals.as_ref().and_then(DealBoard::from_json) else {
        return super::Verdict::Unverifiable;
    };
    let action = order
        .verb
        .as_deref()
        .and_then(|verb| verb.split(';').next())
        .unwrap_or("");
    let ours = |event: &serde_json::Value, kind: &str| {
        event["kind"] == kind
            && event["turn"].as_u64() == Some(u64::from(turn))
            && event["to"].as_i64() == Some(subject)
            && event["verb"].as_str() == Some(action)
    };
    let why = |event: &serde_json::Value| event["why"].as_str().unwrap_or("unknown").to_string();
    // Refused when it was applied (`deal_refused`, a mod with #6079), or
    // sent from its session and failed there.
    if let Some(refused) = evidence.iter().find(|event| ours(event, "deal_refused")) {
        return super::Verdict::Failed(format!("deal_refused:{}", why(refused)));
    }
    if let Some(unsent) = evidence
        .iter()
        .find(|event| ours(event, "deal_answer") && event["sent"].as_bool() == Some(false))
    {
        return super::Verdict::Failed(format!("deal_not_sent:{}", why(unsent)));
    }
    let with = |player: usize| i64::try_from(player).ok() == Some(subject);
    match action {
        "ACCEPT" | "REJECT" | "COUNTER" => {
            let id = order.pos.map(|(x, _)| i64::from(x));
            if board
                .incoming
                .iter()
                .any(|deal| with(deal.from) && (id.is_none() || Some(deal.id) == id))
            {
                failed("deal_still_incoming")
            } else {
                super::Verdict::Verified
            }
        }
        "PROPOSE" => {
            let waiting = board.outgoing.iter().any(|deal| with(deal.to));
            let answered = board
                .outcomes
                .iter()
                .any(|outcome| with(outcome.with) && outcome.turn > i64::from(turn));
            if waiting || answered {
                super::Verdict::Verified
            } else {
                failed("deal_not_pending")
            }
        }
        "WITHDRAW" => {
            if board.outgoing.iter().any(|deal| with(deal.to)) {
                failed("deal_still_pending")
            } else {
                super::Verdict::Verified
            }
        }
        _ => failed("deal_verb_unknown"),
    }
}

/// The deal orders the order channel's strike list holds back
/// (`HostOrderRefusals`: the same order failed with the same reason
/// `ORDER_REFUSAL_STRIKES` turns running), dropped from `orders` and named.
/// The deal genes add their orders after the channel's own withholding pass,
/// so without this a refused proposal was planned and sent again each turn.
pub(super) fn withheld_deal_orders(
    orders: &mut Vec<super::Order>,
    refusals: &super::HostOrderRefusals,
    turn: u32,
) -> Vec<String> {
    let mut held = Vec::new();
    orders.retain(|order| {
        if order.kind != "deal" {
            return true;
        }
        match refusals.withheld(order, turn) {
            Some(reason) => {
                held.push(format!(
                    "{}:{} {reason}",
                    order.subject.unwrap_or(-1),
                    order
                        .verb
                        .as_deref()
                        .and_then(|verb| verb.split(';').next())
                        .unwrap_or("-")
                ));
                false
            }
            None => true,
        }
    });
    held
}

/// A camera-paced upgrade can settle after a purchase sent in the same
/// reply. Price simple luxury purchases against the Gold left by the
/// upgrades in that reply. An offer can wait without being rejected.
pub(super) fn hold_luxuries_for_upgrades(
    state: &civvis::mirror::StateSnapshot,
    orders: &mut Vec<super::Order>,
) -> usize {
    let acceptance =
        |order: &super::Order| order.kind == "deal" && order.verb.as_deref() == Some("ACCEPT");
    if state.seat.computer || state.frame != 0 || !orders.iter().any(acceptance) {
        return 0;
    }
    let reserved = state
        .units
        .iter()
        .filter(|unit| unit.upgrade_to.is_some() && unit.upgrade_blocked_reason.is_none())
        .filter(|unit| {
            orders.iter().any(|order| {
                order.kind == "unit"
                    && order.subject == Some(unit.id)
                    && order.verb.as_deref() == Some("UPGRADE")
            })
        })
        .filter_map(|unit| unit.upgrade_cost)
        .filter(|cost| cost.is_finite() && *cost > 0.0)
        .sum::<f64>();
    if reserved == 0.0 || reserved > state.gold as f64 {
        return 0;
    }
    let Some(board) = state.deals.as_ref().and_then(DealBoard::from_json) else {
        return 0;
    };
    let mut cash = state.gold - reserved.ceil() as i64;
    let before = orders.len();
    orders.retain(|order| {
        if !acceptance(order) {
            return true;
        }
        let Some((id, _)) = order.pos else {
            return true;
        };
        let Some(deal) = board
            .incoming
            .iter()
            .find(|deal| order.subject == Some(deal.from as i64) && deal.id == i64::from(id))
        else {
            return true;
        };
        let ([gold], [item]) = (deal.terms.give.as_slice(), deal.terms.get.as_slice()) else {
            return true;
        };
        if !matches!(deal.from_kind.as_str(), "ai" | "civvis")
            || board.is_person(deal.from)
            || gold.gold_kind() != Some(false)
            || gold.amount <= 0
            || item.kind != "RESOURCE"
            || item.class.as_deref() != Some("luxury")
        {
            return true;
        }
        if gold.amount > cash {
            return false;
        }
        cash -= gold.amount;
        true
    });
    before - orders.len()
}

/// Keep at most one hotseat-session `deal` order on this frame.
///
/// `CivvisTrade.seatOrder` runs one `kind = "hotseat"` diplomacy session at a
/// time and refuses any second hotseat `deal` in the same frame with
/// `deal_session_open`. AI `ACCEPT` orders use `seatAcceptAi`
/// (`sessionless = true`) and do not contend for that session.
///
/// A computer player's seat (`Seat::computer`) sends them all: its offers wait in a
/// mailbox, and `CivvisSoloSeat.lua` closes the session before the next one asks.
pub(super) fn keep_one_hotseat_session(
    state: &civvis::mirror::StateSnapshot,
    orders: &mut Vec<super::Order>,
) -> usize {
    if state.seat.computer {
        return 0;
    }
    let Some(board) = state.deals.as_ref().and_then(DealBoard::from_json) else {
        return 0;
    };
    let before = orders.len();
    let mut used_hotseat_session = false;
    orders.retain(|order| {
        if order.kind != "deal" || !human_counterpart(&board, order.subject) {
            return true;
        }
        if used_hotseat_session {
            return false;
        }
        used_hotseat_session = true;
        true
    });
    before - orders.len()
}

fn peer_offer(
    state: &civvis::mirror::StateSnapshot,
    board: &DealBoard,
    order: &super::Order,
) -> Option<(usize, EngineOffer)> {
    let peer = usize::try_from(order.subject?).ok()?;
    if board.counterparts.get(&peer)? != "civvis" {
        return None;
    }
    let (price, cash) = order.pos?;
    let offer = match (order.kind, order.verb.as_deref()?) {
        ("sell", "OPEN_BORDERS") => EngineOffer::GrantPassage(price),
        ("sell", verb) if verb.starts_with("GREATWORK_") && cash == 0 && price > 0 => {
            let name = verb.strip_suffix("=1")?;
            let instance = super::work_sale::instance(state, name)?;
            // A pending sale or a reply on this board can already have
            // promised the spare. Wait for a fresh inventory.
            let incoming = board.incoming.iter().flat_map(|d| &d.terms.give);
            let outgoing = board.outgoing.iter().flat_map(|d| &d.terms.give);
            if incoming
                .chain(outgoing)
                .any(|item| item.kind == "GREATWORK")
            {
                return None;
            }
            EngineOffer::SellGreatWork {
                name: name.into(),
                instance,
                floor: price,
            }
        }
        ("buy", verb) if verb.starts_with("RESOURCE_") => {
            let (name, gpt) = verb.split_once(";GPT_CAP=")?;
            let per_turn = gpt.parse::<i32>().ok()?;
            if i64::from(price) != i64::from(cash) + 25 * i64::from(per_turn) {
                return None;
            }
            EngineOffer::BuyLuxury {
                name: name.into(),
                cash,
                per_turn,
            }
        }
        _ => return None,
    };
    Some((peer, offer))
}

/// No `sell` or `buy` ask toward a hotseat human seat. Both are EQUALIZE /
/// INSPECT asks a deal AI answers, and a human seat has none (the owner's
/// self-play duel `selfplay-duel-20261127T0654Z-p0`: `deal_offer OPEN_BORDERS
/// EQUALIZE` t54, `deal_expired` t60), so since #6050 the mod refuses each
/// one unsent as `deal_human_seat`, every turn it is planned. At a hotseat
/// table a trade goes as a `deal` order. Only a board that carries `deals`
/// (hotseat) is touched, and only orders whose counterpart the board calls
/// `person` or `civvis`. Keep the planner's offer for a CIVVIS peer so it
/// can compete with the other proposals in the seat's own mailbox.
pub(super) fn drop_human_seat_asks(
    state: &civvis::mirror::StateSnapshot,
    orders: &mut Vec<super::Order>,
) -> (usize, Vec<(usize, EngineOffer)>) {
    let mut engine_offers = Vec::new();
    let Some(board) = state.deals.as_ref().and_then(DealBoard::from_json) else {
        return (0, engine_offers);
    };
    let before = orders.len();
    orders.retain(|order| {
        if !matches!(order.kind, "sell" | "buy")
            || (!state.seat.computer && !human_counterpart(&board, order.subject))
        {
            return true;
        }
        if let Some(quote) = peer_offer(state, &board, order) {
            engine_offers.push(quote);
        }
        false
    });
    (before - orders.len(), engine_offers)
}

/// Whether `player` can answer a `sell` or `buy` ask: everyone away from a Hot
/// Seat table, the computer players at a Hot Seat human table, and nobody on a
/// Single Player computer rival (`Seat::computer`, where `CivvisSoloSeat.lua`
/// cannot evaluate Firaxis AI deals; [`drop_human_seat_asks`]).
pub(super) fn answers_asks(state: &civvis::mirror::StateSnapshot, player: usize) -> bool {
    if state.seat.computer {
        return false;
    }
    let board = state.deals.as_ref().and_then(DealBoard::from_json);
    !board.is_some_and(|board| human_counterpart(&board, Some(player as i64)))
}

pub(super) fn human_counterpart(board: &DealBoard, subject: Option<i64>) -> bool {
    subject
        .and_then(|player| usize::try_from(player).ok())
        .and_then(|player| board.counterparts.get(&player))
        .is_some_and(|kind| kind == "person" || kind == "civvis")
}

/// Either deal gene: drop the session asks a hotseat human seat
/// cannot answer (friendship, delegation and embassy, alliance) toward a
/// `person` or `civvis` counterpart. Each such session opens and closes on
/// the asker's own turn, before the other seat ever plays: the owner's game
/// `hotseat-20261128T045523Z` (DiplomacyManager.csv, t16 1->0 and 2->1
/// delegations, t27 1->2, t28 3->1 and t30 1->0 friendships, each
/// "Processing Immediately" then "Closing Session"; DiplomacySummary.csv has
/// none), and 33 `order_failed friendship not_friends` in
/// `selfplay-duel-20261127T0654Z-p1`. Returns how many were dropped.
///
/// A computer player's seat (`Seat::computer`) keeps its friendships, delegations,
/// embassies, and alliances toward fellow CIVVIS rivals (`CivvisSolo.pact` /
/// `CivvisSolo.act`) and the human player (`CivvisSolo.befriend` / `CivvisSoloSpeak`
/// / locked `ALLIANCE` deals), while dropping session asks toward Firaxis AI seats
/// in Split games that `CivvisSoloSeat.lua` cannot answer.
pub(super) fn hold_human_sessions(
    state: &civvis::mirror::StateSnapshot,
    orders: &mut Vec<super::Order>,
) -> usize {
    let Some(board) = state.deals.as_ref().and_then(DealBoard::from_json) else {
        return 0;
    };
    let before = orders.len();
    orders.retain(|order| {
        if !matches!(order.kind, "friendship" | "delegation" | "alliance") {
            return true;
        }
        hears_sessions(state, &board, order.subject)
    });
    before - orders.len()
}

/// Whether a session ask of this seat can be answered by `subject`.
fn hears_sessions(
    state: &civvis::mirror::StateSnapshot,
    board: &DealBoard,
    subject: Option<i64>,
) -> bool {
    human_counterpart(board, subject) == state.seat.computer
}

/// The board seats whose friendship ask [`hold_human_sessions`] would drop, for
/// the planner not to spend its one ask a turn on them. `seats` maps host player
/// ids to board seats (`mirror::host_major_seat_map`).
pub(super) fn unheard_friendships(
    seats: &BTreeMap<usize, usize>,
    state: &civvis::mirror::StateSnapshot,
) -> BTreeSet<usize> {
    let Some(board) = state.deals.as_ref().and_then(DealBoard::from_json) else {
        return BTreeSet::new();
    };
    seats
        .iter()
        .filter(|(host, _)| !hears_sessions(state, &board, Some(**host as i64)))
        .map(|(_, seat)| *seat)
        .collect()
}

/// Once a turn, the other CIVVIS rivals whose friendship this computer player's seat
/// would accept ([`civvis::ai::AdvancedAi::welcomes_a_pact`]), for the script to match
/// with what they ask for: `FROM=2,4`. An empty list takes back the last one.
pub(super) fn pact_welcome(
    state: &civvis::mirror::StateSnapshot,
    welcomes: impl Fn(usize) -> bool,
) -> Option<super::Order> {
    if !state.seat.computer || state.frame != 0 {
        return None;
    }
    let board = state.deals.as_ref().and_then(DealBoard::from_json)?;
    let from: Vec<String> = board
        .counterparts
        .iter()
        .filter(|(player, kind)| kind.as_str() == "civvis" && welcomes(**player))
        .map(|(player, _)| player.to_string())
        .collect();
    Some(super::Order {
        kind: "pact_welcome",
        subject: None,
        verb: Some(format!("FROM={}", from.join(","))),
        pos: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer_orders(
        state: &civvis::mirror::StateSnapshot,
        lane: Option<civvis::ai::VictoryTarget>,
    ) -> (Vec<super::super::Order>, Vec<String>) {
        let reply =
            answer_orders_with_invitations(state, lane, true, &Default::default(), |_, _| {
                panic!("unexpected invitation")
            });
        (reply.orders, reply.notes)
    }

    /// Seat p3 (Canada) of the owner's game `hotseat-20261128T045523Z` on
    /// turn 32, as `civvis::trade_decider`'s tests read it, with a `deals`
    /// board of the contract's shape: the Ottomans ask for 10 Horses for
    /// nothing, the person offers 20 Gold for Canada's only Furs.
    fn canada_with_deals(frame: u32) -> civvis::mirror::StateSnapshot {
        let mut state: civvis::mirror::StateSnapshot = serde_json::from_str(
            r#"{"turn":32,"frame":0,"gold":73,"gold_per_turn":8,"favor":0,"luxury_counts":{"RESOURCE_FURS":1},"strategic_resources":{"RESOURCE_HORSES":12},"strategic_resource_income":{"RESOURCE_HORSES":2},"tourism_per_turn":0,"military":32,"world_era":1,"score":44,"cities":[{"id":65536,"name":"Ottawa","x":18,"y":8,"pop":4,"capital":true,"housing":7,"amenities":3,"amenities_needed":2,"amenities_luxuries":1,"happiness_yield_mult":0,"happiness_growth_mult":0,"growth_turns":2,"food_surplus":5,"yields":{"culture":2.19922,"faith":0,"food":13,"gold":8,"production":10,"science":4},"loyalty_per_turn":28},{"id":131073,"name":"Halifax","x":13,"y":7,"pop":2,"capital":false,"housing":5,"amenities":1,"amenities_needed":1,"amenities_luxuries":1,"happiness_yield_mult":0,"happiness_growth_mult":0,"growth_turns":1,"food_surplus":3,"yields":{"culture":0.597656,"faith":0,"food":7,"gold":0,"production":3,"science":1},"loyalty_per_turn":20}],"rivals":[{"player":0,"civ":"CIVILIZATION_SUMERIA","score":102,"military":123,"at_war":false,"gold":26,"gold_per_turn":9},{"player":1,"civ":"CIVILIZATION_OTTOMAN","score":60,"military":53,"at_war":false,"gold":2.5,"gold_per_turn":2}],
               "deals":{"v":1,
                 "incoming":[
                   {"from":1,"from_kind":"civvis","id":5101,"first_seen_turn":32,"pending_turns":0,
                    "give":[{"type":"RESOURCE","name":"RESOURCE_HORSES","amount":10,"duration":0,"class":"strategic"}],"get":[]},
                   {"from":0,"from_kind":"person","id":5100,"first_seen_turn":31,"pending_turns":1,
                    "give":[{"type":"RESOURCE","name":"RESOURCE_FURS","amount":1,"duration":30,"class":"luxury"}],
                    "get":[{"type":"GOLD","amount":20,"duration":0}]},
                   {"from":0,"from_kind":"person","id":5102,"give":[],"get":[{"type":"GOLD","amount":5,"duration":0}]}],
                 "counterparts":[{"player":0,"kind":"person"},{"player":1,"kind":"civvis"}]}}"#,
        )
        .expect("the board parses");
        state.seat.speed = "GAMESPEED_ONLINE".to_string();
        state.seat.max_turns = 250;
        state.frame = frame;
        state
    }

    fn rendered(orders: &[super::super::Order]) -> Vec<String> {
        orders.iter().map(super::super::Order::to_json).collect()
    }

    /// Seat p1 (Ottoman) of the same game and turn, two Displeased cities
    /// and no luxury, with a `deals` board that has nothing pending.
    fn ottoman_with_table() -> civvis::mirror::StateSnapshot {
        let mut state: civvis::mirror::StateSnapshot = serde_json::from_str(
            r#"{"turn":32,"frame":0,"gold":47,"gold_per_turn":2,"favor":0,"military":53,"world_era":1,"cities":[{"id":65536,"name":"Istanbul","x":18,"y":18,"pop":4,"housing":6,"amenities":2,"amenities_needed":2,"amenities_luxuries":0,"happiness_yield_mult":0,"growth_turns":3,"food_surplus":7,"yields":{"culture":2.19922,"food":15,"gold":5,"production":9,"science":4},"loyalty_per_turn":28},{"id":131073,"name":"Trabzon","x":17,"y":22,"pop":3,"housing":5,"amenities":0,"amenities_needed":2,"amenities_luxuries":0,"happiness_yield_mult":-10,"growth_turns":3,"food_surplus":2,"yields":{"culture":0.808594,"faith":3.60156,"food":8,"production":7.20312,"science":1.35156},"loyalty_per_turn":17},{"id":196610,"name":"Ankara","x":17,"y":14,"pop":1,"housing":5,"amenities":0,"amenities_needed":1,"amenities_luxuries":0,"happiness_yield_mult":-10,"growth_turns":2,"food_surplus":1,"yields":{"culture":0.269531,"food":3,"production":4.5,"science":0.453125},"loyalty_per_turn":10.2812}],
               "rivals":[{"player":0,"civ":"CIVILIZATION_SUMERIA","military":123,"at_war":false,"gold":26,"gold_per_turn":9,"tradeable_luxuries":["RESOURCE_SILVER","RESOURCE_SUGAR"]},{"player":3,"civ":"CIVILIZATION_CANADA","military":38,"at_war":false,"gold":65,"gold_per_turn":8,"tradeable_luxuries":["RESOURCE_FURS"],"tradeable_strategics":{"RESOURCE_HORSES":10}}],
               "deals":{"v":1,"incoming":[],"outgoing":[],"outcomes":[],"refused_by_person":[],
                 "counterparts":[{"player":0,"kind":"person"},{"player":3,"kind":"civvis"}]}}"#,
        )
        .expect("the board parses");
        state.seat.speed = "GAMESPEED_ONLINE".to_string();
        state.seat.max_turns = 250;
        state
    }

    #[test]
    fn the_seat_proposes_the_deal_it_gains_most_from_to_a_seat_first() {
        let state = ottoman_with_table();
        let (order, note) = propose_order(
            &state,
            Some(civvis::ai::VictoryTarget::Religion),
            &Default::default(),
            &[],
        )
        .expect("a proposal");
        assert_eq!(
            order.to_json(),
            r#"{"kind":"deal","subject":3,"verb":"PROPOSE;give=GOLD=2@30,GOLD=30;get=RESOURCE_FURS=1@30","x":null,"y":null}"#
        );
        assert!(note.starts_with("own_price_propose=3:gain="), "{note}");
        let mut later = state.clone();
        later.frame = 1;
        assert!(
            propose_order(&later, None, &Default::default(), &[]).is_none(),
            "the opening frame only"
        );
        let mut bare = state;
        bare.deals = None;
        assert!(propose_order(&bare, None, &Default::default(), &[]).is_none());
    }

    /// The goods Multiplayer Helper's free-for-all preset takes off the table.
    fn bar_as_the_series_does(state: &mut civvis::mirror::StateSnapshot) {
        state.seat.no_trading_gold = Some(true);
        state.seat.no_trading_favor = Some(true);
        state.seat.no_trading_strategics = Some(true);
    }

    #[test]
    fn a_seat_offers_a_spare_luxury_where_the_lobby_bars_gold() {
        let mut state = ottoman_with_table();
        bar_as_the_series_does(&mut state);
        let ask = |state: &_| {
            propose_order(state, None, &Default::default(), &[]).and_then(|(order, _)| order.verb)
        };
        assert_eq!(
            ask(&state).as_deref(),
            Some("PROPOSE;give=OPEN_BORDERS@30;get=OPEN_BORDERS@30"),
            "without a spare luxury it has only passage to give"
        );
        state.luxury_counts = Some([("RESOURCE_WINE".to_string(), 2.0)].into());
        assert_eq!(
            ask(&state).as_deref(),
            Some("PROPOSE;give=RESOURCE_WINE=1@30;get=RESOURCE_FURS=1@30")
        );
    }

    #[test]
    fn a_seat_turns_down_what_the_lobby_bars() {
        let mut state = canada_with_deals(0);
        bar_as_the_series_does(&mut state);
        let (orders, notes) = answer_orders(&state, None);
        assert_eq!(
            rendered(&orders),
            [
                r#"{"kind":"deal","subject":1,"verb":"REJECT","x":5101,"y":0}"#,
                r#"{"kind":"deal","subject":0,"verb":"REJECT","x":5100,"y":0}"#,
            ]
        );
        assert!(
            notes.iter().all(|note| note.ends_with(":lobby_bars_it")),
            "{notes:?}"
        );
        // A computer player's own offer is no person's: it is priced as before.
        state.deals.as_mut().unwrap()["incoming"] = serde_json::json!([
            {"from":4,"from_kind":"ai","id":9,"get":[{"type":"GOLD","amount":400,"duration":0}],
             "give":[{"type":"RESOURCE","name":"RESOURCE_FURS","amount":1,"duration":30,"class":"luxury"}]}
        ]);
        let (orders, _) = answer_orders(&state, None);
        assert_eq!(orders[0].verb.as_deref(), Some("ACCEPT"));
    }

    #[test]
    fn a_session_a_human_seat_cannot_answer_is_not_asked() {
        let state = ottoman_with_table();
        let ask = |kind: &'static str, subject: i64| super::super::Order {
            kind,
            subject: Some(subject),
            verb: Some("DECLARE_FRIEND".to_string()),
            pos: None,
        };
        let mut orders = vec![
            ask("friendship", 0),
            ask("delegation", 3),
            ask("alliance", 3),
            ask("friendship", 7),
            ask("research", 0),
        ];
        assert_eq!(hold_human_sessions(&state, &mut orders), 3);
        assert_eq!(
            orders
                .iter()
                .map(|o| (o.kind, o.subject))
                .collect::<Vec<_>>(),
            [("friendship", Some(7)), ("research", Some(0))],
            "a seat the board does not call human, and every other order, stay"
        );
        let seats = BTreeMap::from([(0, 1), (3, 2), (7, 3)]);
        assert_eq!(
            unheard_friendships(&seats, &state),
            BTreeSet::from([1, 2]),
            "the planner is told of the same seats, by its own numbers"
        );
        let mut bare = state;
        bare.deals = None;
        let mut kept = vec![ask("friendship", 0)];
        assert_eq!(
            hold_human_sessions(&bare, &mut kept),
            0,
            "off hotseat, nothing changes"
        );
        assert!(unheard_friendships(&seats, &bare).is_empty());
    }

    #[test]
    fn a_computer_seat_makes_friends_with_the_other_engines_and_says_whose_it_would_take() {
        let mut state = ottoman_with_table();
        assert!(pact_welcome(&state, |_| true).is_none(), "a person's seat");
        state.seat.computer = true;
        let ask = |kind: &'static str, subject: i64| super::super::Order {
            kind,
            subject: Some(subject),
            verb: None,
            pos: None,
        };
        let mut orders = vec![
            ask("friendship", 3),
            ask("alliance", 3),
            ask("delegation", 3),
            ask("friendship", 0),
            ask("delegation", 0),
            ask("alliance", 0),
            ask("friendship", 4),
            ask("alliance", 4),
        ];
        assert_eq!(hold_human_sessions(&state, &mut orders), 2);
        assert_eq!(
            orders
                .iter()
                .map(|o| (o.kind, o.subject))
                .collect::<Vec<_>>(),
            [
                ("friendship", Some(3)),
                ("alliance", Some(3)),
                ("delegation", Some(3)),
                ("friendship", Some(0)),
                ("delegation", Some(0)),
                ("alliance", Some(0)),
            ],
            "a computer seat keeps friendships, delegations and alliances with fellow rivals and the person, and drops them for Firaxis AI seats"
        );
        let said = |state: &civvis::mirror::StateSnapshot, yes: bool| {
            pact_welcome(state, |player| yes && player == 3).and_then(|order| order.verb)
        };
        assert_eq!(said(&state, true).as_deref(), Some("FROM=3"));
        assert_eq!(said(&state, false).as_deref(), Some("FROM="));
        state.frame = 1;
        assert!(said(&state, true).is_none(), "once a turn");
    }

    #[test]
    fn joint_war_prices_only_one_exact_invitation_from_a_known_partner() {
        let mut state = canada_with_deals(0);
        let ask = serde_json::json!({
            "from":1,"from_kind":"civvis","id":7,"give":[],
            "get":[{"type":"AGREEMENT","name":"JOINT_WAR","duration":30,"target":0,"war_type":-72}]
        });
        let offers = |s: &mut civvis::mirror::StateSnapshot, rows: serde_json::Value| {
            s.deals.as_mut().unwrap()["incoming"] = rows;
        };
        assert!(answer_orders_with_invitations(
            &state,
            None,
            false,
            &Default::default(),
            |_, _| unreachable!()
        )
        .orders
        .is_empty());
        offers(&mut state, serde_json::json!([ask]));
        // A later look answers only what came after orders planned ahead of the turn.
        for (planned_ahead, answers) in [(false, 0), (true, 1)] {
            let mut later = state.clone();
            (later.frame, later.planned_ahead) = (1, planned_ahead);
            let reply =
                answer_orders_with_invitations(&later, None, false, &Default::default(), |_, _| {
                    true
                });
            assert_eq!(reply.orders.len(), answers);
        }
        for approved in [false, true] {
            let reply = answer_orders_with_invitations(
                &state,
                None,
                false,
                &Default::default(),
                |from, rival| {
                    assert_eq!((from, rival), (1, 0));
                    approved
                },
            );
            let with_trades =
                answer_orders_with_invitations(&state, None, true, &Default::default(), |_, _| {
                    approved
                });
            assert!(reply.invitation && with_trades.invitation);
            let orders = reply.orders;
            assert_eq!(rendered(&orders), rendered(&with_trades.orders));
            assert_eq!(orders.len(), 1);
            assert_eq!(orders[0].subject, Some(1));
            assert_eq!(orders[0].pos, Some((7, 0)));
            assert_eq!(
                orders[0].verb.as_deref(),
                Some(if approved { "ACCEPT" } else { "REJECT" })
            );
        }
        for path in ["/get/0/target", "/get/0/war_type", "/get/0/duration"] {
            let mut bad = ask.clone();
            *bad.pointer_mut(path).unwrap() = serde_json::Value::Null;
            offers(&mut state, serde_json::json!([bad]));
            assert!(answer_orders(&state, None)
                .0
                .iter()
                .all(|r| r.verb.as_deref() != Some("ACCEPT")));
        }
        for change in [
            serde_json::json!({"from_kind":"ai"}),
            serde_json::json!({"counter_of":3}),
            serde_json::json!({"give":[{"type":"GOLD","amount":1}]}),
        ] {
            let mut bad = ask.clone();
            bad.as_object_mut()
                .unwrap()
                .extend(change.as_object().unwrap().clone());
            offers(&mut state, serde_json::json!([bad]));
            assert!(answer_orders(&state, None)
                .0
                .iter()
                .all(|r| r.verb.as_deref() != Some("ACCEPT")));
        }
        offers(&mut state, serde_json::json!([ask, ask]));
        assert!(answer_orders(&state, None)
            .0
            .iter()
            .all(|r| r.verb.as_deref() != Some("ACCEPT")));
    }

    #[test]
    fn each_proposer_gets_one_answer_by_our_own_price() {
        let state = canada_with_deals(0);
        let (orders, notes) = answer_orders(&state, Some(civvis::ai::VictoryTarget::Science));
        assert_eq!(
            rendered(&orders),
            [
                r#"{"kind":"deal","subject":1,"verb":"COUNTER;give=RESOURCE_HORSES=10;get=GOLD=1@30","x":5101,"y":0}"#,
                r#"{"kind":"deal","subject":0,"verb":"COUNTER;give=RESOURCE_FURS=1@30;get=GOLD=20,GOLD=2@30","x":5100,"y":0}"#,
            ],
            "the person's second deal waits for the first to be answered"
        );
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert!(
            notes[0].starts_with("own_price_deal=1:COUNTER:net="),
            "{notes:?}"
        );
    }

    #[test]
    fn a_reviewed_quick_deals_offer_keeps_its_price_but_cannot_overdraw_favor() {
        let mut state = canada_with_deals(0);
        state.favor = Some(20.0);
        state.deals.as_mut().unwrap()["incoming"] = serde_json::json!([
            {"from":0,"from_kind":"person","id":5100,
             "give":[{"type":"FAVOR","amount":20}],
             "get":[{"type":"GOLD","amount":42,"duration":0}]}
        ]);

        let (manual, _) = answer_orders(&state, None);
        assert_ne!(manual[0].verb.as_deref(), Some("ACCEPT"));

        state.deals.as_mut().unwrap()["incoming"][0]["quick_deals_quote"] = true.into();
        let (quoted, notes) = answer_orders(&state, None);
        assert_eq!(quoted[0].verb.as_deref(), Some("ACCEPT"));
        assert_eq!(quoted[0].pos, Some((5100, 0)));
        assert!(notes[0].contains(":quick_deals_quote"));

        state.favor = Some(19.0);
        let (stale, _) = answer_orders(&state, None);
        assert_ne!(stale[0].verb.as_deref(), Some("ACCEPT"));

        state.favor = Some(20.0);
        state.deals.as_mut().unwrap()["incoming"][0]["from_kind"] = "civvis".into();
        let (not_person, _) = answer_orders(&state, None);
        assert_ne!(not_person[0].verb.as_deref(), Some("ACCEPT"));
    }

    #[test]
    fn nothing_is_answered_off_the_opening_frame_or_without_a_board() {
        let (orders, _) = answer_orders(&canada_with_deals(1), None);
        assert!(orders.is_empty());
        let mut bare = canada_with_deals(0);
        bare.deals = None;
        let (orders, notes) = answer_orders(&bare, None);
        assert!(orders.is_empty() && notes.is_empty());
        let mut newer = canada_with_deals(0);
        newer.deals = Some(serde_json::json!({"v": 2, "incoming": []}));
        assert!(answer_orders(&newer, None).0.is_empty());
    }

    #[test]
    fn the_ai_can_receive_an_accept_but_cannot_receive_a_counter() {
        let mut state = canada_with_deals(0);
        let lane = Some(civvis::ai::VictoryTarget::Science);
        let original = rendered(&answer_orders(&state, lane).0);
        let deals = state.deals.as_mut().unwrap();
        deals["counterparts"][1]["kind"] = "ai".into();
        deals["incoming"][0]["from_kind"] = "ai".into();

        let (orders, notes) = answer_orders(&state, lane);
        assert_eq!(
            rendered(&orders),
            original[1..],
            "keep the person's counter"
        );
        assert!(notes[0].starts_with("own_price_deal=1:ai_accept_only:COUNTER:"));

        let offer = &mut state.deals.as_mut().unwrap()["incoming"][0];
        offer["give"] = serde_json::json!([]);
        offer["get"] = serde_json::json!([{"type":"GOLD","amount":15,"duration":0}]);
        let (orders, notes) = answer_orders(&state, lane);
        assert_eq!(rendered(&orders), original[1..]);
        assert_eq!(notes[0], "own_price_deal=1:ai_one_sided_gift_ignored");

        let offer = &mut state.deals.as_mut().unwrap()["incoming"][0];
        offer["give"] = serde_json::json!([{"type":"RESOURCE","name":"RESOURCE_HORSES","amount":10,"duration":0}]);
        offer["get"] = serde_json::json!([{"type":"GOLD","amount":200,"duration":0}]);
        let (orders, notes) = answer_orders(&state, lane);
        assert_eq!(orders[0].subject, Some(1));
        assert_eq!(orders[0].verb.as_deref(), Some("ACCEPT"));
        assert_eq!(orders[0].pos, Some((5101, 0)));
        assert!(notes[0].starts_with("own_price_deal=1:ACCEPT:"));
        assert_eq!(rendered(&orders[1..]), original[1..]);
    }

    #[test]
    fn a_refused_counter_is_not_sent_again() {
        let mut state = canada_with_deals(0);
        let deals = state.deals.as_mut().unwrap();
        deals["outcomes"] = serde_json::json!([
            {"with": 1, "id": 5000, "proposed_turn": 30, "turn": 31, "outcome": "rejected",
             "give": [{"type": "RESOURCE", "name": "RESOURCE_HORSES", "amount": 10, "duration": 0}],
             "get": [{"type": "GOLD", "amount": 1, "duration": 30}]}
        ]);
        let (orders, _) = answer_orders(&state, Some(civvis::ai::VictoryTarget::Science));
        assert_eq!(orders[0].subject, Some(1));
        assert_eq!(orders[0].verb.as_deref(), Some("REJECT"));

        let deals = state.deals.as_mut().unwrap();
        deals["counterparts"][1]["kind"] = "ai".into();
        deals["incoming"][0]["from_kind"] = "ai".into();
        let (to_ai, notes) = answer_orders(&state, Some(civvis::ai::VictoryTarget::Science));
        assert_eq!(rendered(&to_ai), rendered(&orders[1..]));
        assert!(notes[0].starts_with("own_price_deal=1:ai_accept_only:REJECT:"));
    }

    #[test]
    fn ai_favor_offers_use_standard_market_valuation() {
        use civvis::ai::VictoryTarget::{Diplomacy, Science};
        let mut state = canada_with_deals(0);
        state.favor = Some(116.0);
        state.world_era = Some(2);
        let offered = |lump: i64| {
            serde_json::json!({"v": 1,
                "counterparts": [{"player": 3, "kind": "ai"}],
                "incoming": [{"from": 3, "id": 1892196625, "from_kind": "ai",
                    "give": [{"type": "FAVOR", "amount": 96}],
                    "get": [{"type": "GOLD", "amount": lump, "duration": 0}]}]})
        };
        // Below the standard market price (~5.5 Gold/Favor), an AI offer is not
        // accepted via a Hot Seat fire-sale discount.
        state.deals = Some(offered(400));
        assert!(answer_orders(&state, Some(Science)).0.is_empty());
        // A full market offer still clears for a non-Diplomacy seat, while a
        // Diplomacy seat keeps its votes.
        state.deals = Some(offered(700));
        let (orders, notes) = answer_orders(&state, Some(Science));
        assert_eq!(orders.len(), 1, "{notes:?}");
        assert_eq!(orders[0].verb.as_deref(), Some("ACCEPT"));
        assert!(answer_orders(&state, Some(Diplomacy)).0.is_empty());
    }

    fn issued(subject: i64, verb: &str, x: Option<i32>) -> super::super::IssuedOrder {
        super::super::IssuedOrder {
            kind: "deal".to_string(),
            subject: Some(subject),
            verb: Some(verb.to_string()),
            pos: x.map(|x| (x, 0)),
        }
    }

    /// Turn 33's opening board of seat p3 after the turn-32 board above:
    /// `deals` as given.
    fn next_turn(deals: serde_json::Value) -> civvis::mirror::StateSnapshot {
        let mut state = canada_with_deals(0);
        state.turn = 33;
        state.deals = Some(deals);
        state
    }

    fn verdict(
        order: &super::super::IssuedOrder,
        after: &civvis::mirror::StateSnapshot,
        evidence: &[serde_json::Value],
    ) -> super::super::Verdict {
        verify(order, 32, after, evidence)
    }

    #[test]
    fn an_answer_is_verified_once_the_deal_it_answered_is_gone() {
        use super::super::Verdict;
        let accept = issued(0, "ACCEPT", Some(5100));
        let counter = issued(
            1,
            "COUNTER;give=RESOURCE_HORSES=10;get=GOLD=1@30",
            Some(5101),
        );
        let still = next_turn(serde_json::json!({"v": 1,
            "incoming": [{"from": 0, "from_kind": "person", "id": 5100, "give": [], "get": []}]}));
        assert_eq!(
            verdict(&accept, &still, &[]),
            Verdict::Failed("deal_still_incoming".to_string())
        );
        assert_eq!(verdict(&counter, &still, &[]), Verdict::Verified);
        // The person put a new deal up since: the one answered is gone.
        let newer = next_turn(serde_json::json!({"v": 1,
            "incoming": [{"from": 0, "from_kind": "person", "id": 7777, "give": [], "get": []}]}));
        assert_eq!(verdict(&accept, &newer, &[]), Verdict::Verified);
        // The send itself failed in the session: the mod's reason.
        let unsent = [
            serde_json::json!({"kind": "deal_answer", "turn": 32, "to": 0,
            "verb": "ACCEPT", "sent": false, "why": "deals_not_equal"}),
        ];
        let empty = next_turn(serde_json::json!({"v": 1, "incoming": []}));
        assert_eq!(
            verdict(&accept, &empty, &unsent),
            Verdict::Failed("deal_not_sent:deals_not_equal".to_string())
        );
        // Refused when it was applied: the mod's reason, ahead of the board.
        let refused = [
            serde_json::json!({"kind": "deal_refused", "turn": 32, "to": 1,
            "verb": "COUNTER", "why": "deal_item_refused:RESOURCE_HORSES"}),
        ];
        assert_eq!(
            verdict(&counter, &still, &refused),
            Verdict::Failed("deal_refused:deal_item_refused:RESOURCE_HORSES".to_string())
        );
        // Another seat's, another verb's or another turn's record is not ours.
        for other in [
            serde_json::json!({"kind": "deal_answer", "turn": 32, "to": 1,
                "verb": "ACCEPT", "sent": false, "why": "x"}),
            serde_json::json!({"kind": "deal_answer", "turn": 32, "to": 0,
                "verb": "REJECT", "sent": false, "why": "x"}),
            serde_json::json!({"kind": "deal_answer", "turn": 31, "to": 0,
                "verb": "ACCEPT", "sent": false, "why": "x"}),
            serde_json::json!({"kind": "deal_answer", "turn": 32, "to": 0,
                "verb": "ACCEPT", "sent": true}),
        ] {
            assert_eq!(verdict(&accept, &empty, &[other]), Verdict::Verified);
        }
    }

    #[test]
    fn a_proposal_is_verified_while_it_waits_or_once_it_was_answered() {
        use super::super::Verdict;
        let propose = issued(1, "PROPOSE;give=GOLD=30;get=RESOURCE_FURS=1@30", None);
        let waiting = next_turn(serde_json::json!({"v": 1,
            "outgoing": [{"to": 1, "id": 42, "proposed_turn": 32}]}));
        assert_eq!(verdict(&propose, &waiting, &[]), Verdict::Verified);
        // Seat 1 played between our two turns and answered it.
        let answered = next_turn(serde_json::json!({"v": 1, "outgoing": [],
            "outcomes": [{"with": 1, "id": 42, "proposed_turn": 32, "turn": 33,
                          "outcome": "rejected"}]}));
        assert_eq!(verdict(&propose, &answered, &[]), Verdict::Verified);
        // Nothing pending with seat 1 and no outcome after the order: the mod
        // refused it (or it never went). An outcome older than the order, or
        // another seat's, does not count.
        let refused = next_turn(serde_json::json!({"v": 1,
            "outgoing": [{"to": 2, "id": 43, "proposed_turn": 30}],
            "outcomes": [{"with": 1, "id": 40, "proposed_turn": 30, "turn": 32,
                          "outcome": "accepted"},
                         {"with": 2, "id": 41, "proposed_turn": 32, "turn": 33,
                          "outcome": "accepted"}]}));
        assert_eq!(
            verdict(&propose, &refused, &[]),
            Verdict::Failed("deal_not_pending".to_string())
        );
        let withdraw = issued(1, "WITHDRAW", None);
        assert_eq!(
            verdict(&withdraw, &waiting, &[]),
            Verdict::Failed("deal_still_pending".to_string())
        );
        assert_eq!(verdict(&withdraw, &answered, &[]), Verdict::Verified);
        // A board with no `deals` proves nothing.
        let mut bare = canada_with_deals(0);
        bare.turn = 33;
        bare.deals = None;
        assert_eq!(verdict(&propose, &bare, &[]), Verdict::Unverifiable);
        assert_eq!(
            verify(&issued(1, "HAGGLE", None), 32, &waiting, &[]),
            Verdict::Failed("deal_verb_unknown".to_string())
        );
    }

    #[test]
    fn a_refused_spare_gives_the_next_trade_a_turn() {
        use super::super::{HostOrderRefusals, OrderCheck, Verdict};
        let mut state = ottoman_with_table();
        state.luxury_counts = Some(BTreeMap::from([("RESOURCE_COCOA".into(), 2.0)]));
        let proposal = |state: &_, refusals: &_| {
            let (order, _) =
                propose_order(state, None, refusals, &[]).expect("a trade with Canada");
            assert_eq!(order.subject, Some(3));
            order.verb.unwrap()
        };
        let blocked = "PROPOSE;give=RESOURCE_COCOA=1@30;get=RESOURCE_FURS=1@30";
        let refused = |seat, verb: &str, reason: &str| {
            let mut refusals = HostOrderRefusals::default();
            refusals.observe(
                &[OrderCheck {
                    order: issued(seat, verb, None),
                    verdict: Verdict::Failed(reason.into()),
                }],
                31,
            );
            refusals
        };
        let issue = "deal_refused:deal_item_refused:RESOURCE_COCOA";
        assert_eq!(proposal(&state, &Default::default()), blocked);
        let history = refused(3, blocked, issue);
        let alternative = proposal(&state, &history);
        assert!(
            alternative.starts_with("PROPOSE;give=GOLD="),
            "{alternative}"
        );
        assert!(alternative.ends_with(";get=RESOURCE_FURS=1@30"));

        // The host refused our Cocoa for this buyer. Changing the ask cannot fix it.
        let sale = "PROPOSE;give=RESOURCE_COCOA=1@30;get=GOLD=20";
        assert_eq!(proposal(&state, &refused(3, sale, issue)), alternative);
        for other in [
            refused(0, blocked, issue),
            refused(3, blocked, "deal_refused:deal_session_open"),
            refused(3, blocked, "deal_refused:deal_item_refused:RESOURCE_FURS"),
            refused(3, "COUNTER;give=RESOURCE_COCOA=1@30;get=GOLD=20", issue),
        ] {
            assert_eq!(proposal(&state, &other), blocked);
        }
        let mut next = state.clone();
        next.turn += 1;
        assert_eq!(proposal(&next, &history), blocked);
        let seller = &mut state
            .rivals
            .iter_mut()
            .find(|p| p.player == 3)
            .unwrap()
            .our_tradeable_resources;
        *seller = Some(BTreeMap::new());
        assert_eq!(proposal(&state, &history), alternative);
        // A new quote overrides the old refusal as soon as it arrives.
        state
            .rivals
            .iter_mut()
            .find(|p| p.player == 3)
            .unwrap()
            .our_tradeable_resources = Some(BTreeMap::from([("RESOURCE_COCOA".into(), 1)]));
        assert_eq!(proposal(&state, &history), blocked);
    }

    #[test]
    fn a_complete_seller_menu_can_rule_out_imported_cocoa_before_the_first_offer() {
        let mut state = ottoman_with_table();
        state.luxury_counts = Some(BTreeMap::from([("RESOURCE_COCOA".into(), 2.0)]));
        let canada = state.rivals.iter().position(|p| p.player == 3).unwrap();
        let propose = |state: &_| {
            let (order, _) = propose_order(state, None, &Default::default(), &[]).unwrap();
            assert_eq!(order.subject, Some(3));
            order.verb.unwrap()
        };
        let swap = "PROPOSE;give=RESOURCE_COCOA=1@30;get=RESOURCE_FURS=1@30";
        assert_eq!(propose(&state), swap);
        state.rivals[canada].our_tradeable_resources = Some(BTreeMap::new());
        assert_eq!(propose(&state), swap, "a promise could hide a spare");
        state.rivals[canada].our_luxury_menu_complete = true;
        let buy = propose(&state);
        assert!(buy.starts_with("PROPOSE;give=GOLD="), "{buy}");
        assert!(buy.ends_with(";get=RESOURCE_FURS=1@30"));
        state.rivals[canada].our_tradeable_resources =
            Some(BTreeMap::from([("RESOURCE_COCOA".into(), 1)]));
        assert_eq!(propose(&state), swap);
        state.rivals[canada].our_tradeable_resources = None;
        assert_eq!(propose(&state), swap, "a missing menu proves nothing");
    }

    #[test]
    fn a_refused_import_waits_until_the_host_lists_it_again() {
        use super::super::{HostOrderRefusals, OrderCheck, Verdict};
        let mut state = ottoman_with_table();
        state.luxury_counts = Some(BTreeMap::from([("RESOURCE_COCOA".into(), 2.0)]));
        let listed = |state: &mut civvis::mirror::StateSnapshot, offers: &[(&str, i64)]| {
            let canada = state.rivals.iter_mut().find(|p| p.player == 3).unwrap();
            canada.our_tradeable_resources =
                Some(offers.iter().map(|(n, v)| (n.to_string(), *v)).collect());
        };
        let offers_cocoa = |state: &_, refusals: &_| {
            propose_order(state, None, refusals, &[])
                .and_then(|(order, _)| order.verb)
                .is_some_and(|verb| verb.starts_with("PROPOSE;give=RESOURCE_COCOA="))
        };
        // Refused for another buyer on turn 31.
        let mut refusals = HostOrderRefusals::default();
        refusals.observe(
            &[OrderCheck {
                order: issued(0, "PROPOSE;give=RESOURCE_COCOA=1@30;get=GOLD=20", None),
                verdict: Verdict::Failed("deal_refused:deal_item_refused:RESOURCE_COCOA".into()),
            }],
            31,
        );
        // Off the list and never refused: it may be promised in a pending
        // offer, and the host still takes it.
        listed(&mut state, &[("RESOURCE_HORSES", 12)]);
        assert!(offers_cocoa(&state, &HostOrderRefusals::default()));
        // Off the list and refused: an import, for every buyer and not only
        // on the next turn.
        assert!(!offers_cocoa(&state, &refusals));
        state.turn = 31 + super::super::ORDER_REFUSAL_COOLDOWN_TURNS - 1;
        assert!(!offers_cocoa(&state, &refusals));
        // Listed again, or the refusal is old: it is offered.
        listed(&mut state, &[("RESOURCE_COCOA", 1)]);
        assert!(offers_cocoa(&state, &refusals));
        listed(&mut state, &[("RESOURCE_HORSES", 12)]);
        state.turn += 1;
        assert!(offers_cocoa(&state, &refusals));
    }

    #[test]
    fn a_proposal_refused_three_turns_running_is_held_back() {
        use super::super::{HostOrderRefusals, OrderCheck, Verdict};
        let verb = "PROPOSE;give=GOLD=30;get=RESOURCE_FURS=1@30";
        let planned = || super::super::Order {
            kind: "deal",
            subject: Some(1),
            verb: Some(verb.to_string()),
            pos: None,
        };
        let mut refusals = HostOrderRefusals::default();
        for turn in 30..33 {
            let mut orders = vec![planned()];
            assert!(withheld_deal_orders(&mut orders, &refusals, turn).is_empty());
            assert_eq!(orders.len(), 1, "turn {turn}: still sent");
            refusals.observe(
                &[OrderCheck {
                    order: issued(1, verb, None),
                    verdict: Verdict::Failed("deal_not_pending".to_string()),
                }],
                turn,
            );
        }
        let mut orders = vec![
            planned(),
            super::super::Order {
                kind: "deal",
                subject: Some(0),
                verb: Some("ACCEPT".to_string()),
                pos: Some((5100, 0)),
            },
            super::super::Order {
                kind: "research",
                subject: None,
                verb: Some(verb.to_string()),
                pos: None,
            },
        ];
        let held = withheld_deal_orders(&mut orders, &refusals, 33);
        assert_eq!(held, ["1:PROPOSE deal_not_pending"]);
        assert_eq!(
            orders
                .iter()
                .map(|o| (o.kind, o.subject))
                .collect::<Vec<_>>(),
            [("deal", Some(0)), ("research", None)],
            "only the struck-out proposal is held"
        );
    }

    #[test]
    fn an_incoming_bid_and_a_new_offer_cannot_spend_the_same_spare() {
        let mut state = ottoman_with_table();
        let gives_cocoa = |state: &_| {
            propose_order(state, None, &Default::default(), &[])
                .and_then(|(order, _)| order.verb)
                .is_some_and(|verb| verb.starts_with("PROPOSE;give=RESOURCE_COCOA="))
        };
        state.luxury_counts = Some([("RESOURCE_COCOA".into(), 2.0)].into());
        assert!(gives_cocoa(&state));
        state.deals.as_mut().unwrap()["incoming"] = serde_json::json!([{
            "from":0, "from_kind":"civvis", "id":6, "pending_turns":0,
            "give":[{"type":"RESOURCE","name":"RESOURCE_COCOA","class":"luxury","amount":1,"duration":30}],
            "get":[{"type":"GOLD","amount":26,"duration":0}]
        }]);
        assert!(!gives_cocoa(&state));
        state.luxury_counts = Some([("RESOURCE_COCOA".into(), 3.0)].into());
        assert!(gives_cocoa(&state));
    }

    #[test]
    fn only_the_selected_peer_can_answer_a_missing_luxury_bid() {
        let mut state = ottoman_with_table();
        state.gold = 120;
        state.rivals = vec![civvis::mirror::StateRival {
            player: 3,
            tradeable_luxuries: Some(vec!["RESOURCE_TEA".into()]),
            ..Default::default()
        }];
        let ask = |id| super::super::Order {
            kind: "buy",
            subject: Some(id),
            verb: Some("RESOURCE_TEA;GPT_CAP=0".to_string()),
            pos: Some((26, 26)),
        };
        let mut orders = vec![ask(0), ask(3)];
        let (dropped, quotes) = drop_human_seat_asks(&state, &mut orders);
        assert_eq!(dropped, 2);
        assert!(orders.is_empty());
        assert_eq!(
            quotes,
            [(
                3,
                EngineOffer::BuyLuxury {
                    name: "RESOURCE_TEA".into(),
                    cash: 26,
                    per_turn: 0
                }
            )]
        );
        let proposal =
            |s: &_| propose_order(s, None, &Default::default(), &quotes).and_then(|(o, _)| o.verb);
        assert_eq!(
            proposal(&state).as_deref(),
            Some("PROPOSE;give=GOLD=26;get=RESOURCE_TEA=1@30")
        );
        state.rivals[0].tradeable_luxuries = Some(Vec::new());
        let ordinary =
            propose_order(&state, None, &Default::default(), &[]).and_then(|(order, _)| order.verb);
        assert_eq!(proposal(&state), ordinary);
        assert!(!ordinary.is_some_and(|verb| verb.contains("RESOURCE_TEA")));
    }

    #[test]
    fn a_peer_buys_the_actual_spare_instance_or_receives_no_quote() {
        let mut state = ottoman_with_table();
        state.rivals = vec![civvis::mirror::StateRival {
            player: 3,
            gold: 550.0,
            our_tradeable_resources: Some(Default::default()),
            ..Default::default()
        }];
        state.cities[0].great_works = Some(crate::work_sale::writings());
        let proposal = |state: &_, seat| {
            let mut orders = vec![super::super::Order {
                kind: "sell",
                subject: Some(seat),
                verb: Some("GREATWORK_LI_BAI_1=1".to_string()),
                pos: Some((450, 0)),
            }];
            let (dropped, quotes) = drop_human_seat_asks(state, &mut orders);
            assert_eq!(dropped, 1);
            assert!(orders.is_empty());
            if quotes.is_empty() {
                return None;
            }
            propose_order(state, None, &Default::default(), &quotes)
                .and_then(|(order, _)| order.verb)
        };
        assert_eq!(
            proposal(&state, 3).as_deref(),
            Some("PROPOSE;give=GREATWORK#17;get=GOLD=450")
        );
        assert_eq!(proposal(&state, 0), None);
        state.cities[0].great_works.as_mut().unwrap()[0].instance = None;
        assert_eq!(proposal(&state, 3), None);
        state.cities[0].great_works.as_mut().unwrap()[0].instance = Some(18);
        assert_eq!(proposal(&state, 3), None);
        state.cities[0].great_works.as_mut().unwrap()[0].instance = Some(17);
        state.deals.as_mut().unwrap()["incoming"] = serde_json::json!([{
            "from":0, "from_kind":"person", "id":6, "pending_turns":0,
            "give":[{"type":"GREATWORK","instance":17,"name":"GREATWORK_LI_BAI_1"}],
            "get":[{"type":"GOLD","amount":450,"duration":0}]
        }]);
        assert_eq!(proposal(&state, 3), None);
    }

    #[test]
    fn a_priced_grant_competes_in_the_other_seats_mailbox_only_once() {
        let mut state = ottoman_with_table();
        state.rivals = vec![civvis::mirror::StateRival {
            player: 3,
            gold: 65.0,
            open_borders: Some(true),
            open_borders_granted: Some(false),
            our_tradeable_resources: Some(Default::default()),
            ..Default::default()
        }];
        let sale = |id| super::super::Order {
            kind: "sell",
            subject: Some(id),
            verb: Some("OPEN_BORDERS".to_string()),
            pos: Some((40, 0)),
        };
        let mut orders = vec![sale(0), sale(3)];
        let (dropped, quotes) = drop_human_seat_asks(&state, &mut orders);
        assert!(orders.is_empty());
        assert_eq!(dropped, 2);
        assert_eq!(
            quotes,
            [(3, EngineOffer::GrantPassage(40))],
            "a person's seat receives no automatic quote"
        );
        let proposal = |state: &_, quotes: &[(usize, EngineOffer)]| {
            propose_order(state, None, &Default::default(), quotes)
                .and_then(|(order, _)| order.verb)
        };
        let expected = Some("PROPOSE;give=OPEN_BORDERS@30;get=GOLD=40".to_string());
        assert_ne!(proposal(&state, &[]), expected);
        assert_eq!(proposal(&state, &quotes), expected);
        state.frame = 1;
        assert_ne!(proposal(&state, &quotes), expected);
        state.frame = 0;
        state.rivals[0].open_borders_granted = Some(true);
        assert_ne!(proposal(&state, &quotes), expected);
    }

    #[test]
    fn no_equalize_ask_goes_to_a_human_seat_at_a_hotseat_table() {
        let state = ottoman_with_table();
        let ask = |kind: &'static str, subject: i64| super::super::Order {
            kind,
            subject: Some(subject),
            verb: Some("RESOURCE_HORSES=5".to_string()),
            pos: Some((40, 0)),
        };
        let mut orders = vec![
            ask("sell", 0),
            ask("buy", 3),
            ask("sell", 7),
            ask("deal", 3),
            ask("friendship", 0),
        ];
        assert_eq!(drop_human_seat_asks(&state, &mut orders), (2, vec![]));
        assert_eq!(
            orders
                .iter()
                .map(|o| (o.kind, o.subject))
                .collect::<Vec<_>>(),
            [
                ("sell", Some(7)),
                ("deal", Some(3)),
                ("friendship", Some(0))
            ],
            "a seat the board does not call human, and every other kind, stay"
        );
        let mut bare = state;
        bare.deals = None;
        let mut kept = vec![ask("sell", 0)];
        assert_eq!(
            drop_human_seat_asks(&bare, &mut kept),
            (0, vec![]),
            "off hotseat, nothing changes"
        );

        // Single Player computer rival (`Seat::computer`): drops EQUALIZE asks for Firaxis AI too.
        let mut solo = ottoman_with_table();
        solo.seat.computer = true;
        let mut solo_orders = vec![
            ask("sell", 0),
            ask("buy", 3),
            ask("sell", 7),
            ask("deal", 3),
        ];
        assert_eq!(drop_human_seat_asks(&solo, &mut solo_orders), (3, vec![]));
        assert_eq!(
            solo_orders
                .iter()
                .map(|o| (o.kind, o.subject))
                .collect::<Vec<_>>(),
            [("deal", Some(3))],
            "SoloSeat drops sell/buy EQUALIZE asks for all counterparts including Firaxis AI in Split games"
        );
        assert!(!answers_asks(&solo, 7));
    }

    #[test]
    fn the_person_is_asked_only_in_this_seats_window() {
        // The Ottomans (player 1 of six) with only the person to ask: the
        // person offers Silver and Sugar.
        let mut state = ottoman_with_table();
        state.deals = Some(serde_json::json!({"v": 1, "incoming": [], "outgoing": [],
            "outcomes": [], "refused_by_person": [],
            "counterparts": [{"player": 0, "kind": "person"}]}));
        state.seat.local_player = 1;
        state.seat.players = 6;
        // Player 1's window is turns 3-5 of every 18: turn 32 is player 4's.
        assert!(propose_order(
            &state,
            Some(civvis::ai::VictoryTarget::Religion),
            &Default::default(),
            &[],
        )
        .is_none());
        state.turn = 39;
        let (order, _) = propose_order(
            &state,
            Some(civvis::ai::VictoryTarget::Religion),
            &Default::default(),
            &[],
        )
        .expect("the person, in our window");
        assert_eq!(order.subject, Some(0));
        // A seat whose id the board does not carry never asks the person.
        state.seat.local_player = -1;
        assert!(propose_order(
            &state,
            Some(civvis::ai::VictoryTarget::Religion),
            &Default::default(),
            &[],
        )
        .is_none());
    }

    #[test]
    fn incoming_deals_from_at_war_rivals_are_ignored() {
        let mut state = canada_with_deals(0);
        state
            .rivals
            .iter_mut()
            .find(|r| r.player == 1)
            .unwrap()
            .at_war = true;
        let (orders, notes) = answer_orders(&state, Some(civvis::ai::VictoryTarget::Science));
        assert_eq!(orders.len(), 1, "{:?}", rendered(&orders));
        assert_eq!(orders[0].subject, Some(0));
        assert!(
            notes.iter().any(|n| n == "own_price_deal=1:at_war_ignored"),
            "{notes:?}"
        );

        // Joint War invitations from an at-war seat are also skipped.
        state.deals.as_mut().unwrap()["incoming"] = serde_json::json!([{
            "from": 1, "from_kind": "civvis", "id": 7, "give": [],
            "get": [{"type": "AGREEMENT", "name": "JOINT_WAR", "duration": 30, "target": 0, "war_type": -72}]
        }]);
        let reply =
            answer_orders_with_invitations(&state, None, false, &Default::default(), |_, _| {
                unreachable!("at-war proposer must not be answered")
            });
        assert!(reply.orders.is_empty());
        assert!(!reply.invitation);
    }

    #[test]
    fn host_refused_counter_falls_back_to_reject_and_clears_deadlock() {
        use super::super::{HostOrderRefusals, OrderCheck, Verdict};
        let state = canada_with_deals(0);
        let lane = Some(civvis::ai::VictoryTarget::Science);
        // Baseline on turn 32: seat 1 gets COUNTER;give=RESOURCE_HORSES=10;get=GOLD=1@30
        let baseline = answer_orders(&state, lane).0;
        assert_eq!(
            baseline[0].verb.as_deref(),
            Some("COUNTER;give=RESOURCE_HORSES=10;get=GOLD=1@30")
        );

        // If the host refused a COUNTER on this incoming deal (5101) on turn 31
        // because RESOURCE_HORSES could not be added (even if the Gold ask shifted),
        // fall back immediately to REJECT instead of deadlocking the mailbox.
        let mut refusals = HostOrderRefusals::default();
        refusals.observe(
            &[OrderCheck {
                order: issued(
                    1,
                    "COUNTER;give=RESOURCE_HORSES=10;get=GOLD=2@30",
                    Some(5101),
                ),
                verdict: Verdict::Failed("deal_refused:deal_item_refused:RESOURCE_HORSES".into()),
            }],
            31,
        );
        let reply =
            answer_orders_with_invitations(&state, lane, true, &refusals, |_, _| unreachable!());
        assert_eq!(reply.orders[0].subject, Some(1));
        assert_eq!(reply.orders[0].verb.as_deref(), Some("REJECT"));
        assert_eq!(reply.orders[0].pos, Some((5101, 0)));
        assert!(
            reply.notes[0].starts_with("own_price_deal=1:REJECT:counter_refused:net="),
            "{:?}",
            reply.notes
        );

        // Transient session refusals must NOT trigger REJECT.
        let mut transient = HostOrderRefusals::default();
        transient.observe(
            &[OrderCheck {
                order: issued(
                    1,
                    "COUNTER;give=RESOURCE_HORSES=10;get=GOLD=1@30",
                    Some(5101),
                ),
                verdict: Verdict::Failed("deal_refused:deal_session_open".into()),
            }],
            31,
        );
        let retry =
            answer_orders_with_invitations(&state, lane, true, &transient, |_, _| unreachable!());
        assert_eq!(
            retry.orders[0].verb.as_deref(),
            Some("COUNTER;give=RESOURCE_HORSES=10;get=GOLD=1@30")
        );

        // Exact-match deal_invalid also falls back to REJECT, and OPEN_BORDERS item tokens match cleanly.
        assert!(counter_carries_item(
            "COUNTER;give=OPEN_BORDERS@25;get=GOLD=26",
            "OPEN_BORDERS"
        ));
        assert!(!counter_carries_item(
            "COUNTER;give=OPEN_BORDERS@25;get=GOLD=26",
            "OPEN"
        ));
        assert!(counter_carries_item(
            "COUNTER;give=GREATWORK#17;get=GOLD=200",
            "GREATWORK"
        ));
    }

    // Series 5 Game 9, Gran Colombia, turn 74. Honey cost 12 Gold and
    // settled before Civ VI tried the Archer's 125 Gold upgrade.
    fn honey_and_archer() -> (civvis::mirror::StateSnapshot, Vec<super::super::Order>) {
        let mut state = canada_with_deals(0);
        state.gold = 135;
        state.units = vec![civvis::mirror::StateUnit {
            id: 2424839,
            kind: "UNIT_ARCHER".into(),
            upgrade_to: Some("UNIT_CROSSBOWMAN".into()),
            upgrade_cost: Some(125.0),
            ..Default::default()
        }];
        state.deals = Some(serde_json::json!({
            "v": 1,
            "incoming": [
                {"from":2,"from_kind":"ai","id":1843941528,
                 "give":[{"type":"GOLD","amount":12,"duration":0}],
                 "get":[{"type":"RESOURCE","name":"RESOURCE_HONEY","amount":1,"duration":30,"class":"luxury"}]},
                {"from":3,"from_kind":"civvis","id":42,
                 "give":[{"type":"GOLD","amount":9,"duration":0}],
                 "get":[{"type":"RESOURCE","name":"RESOURCE_DYES","amount":1,"duration":30,"class":"luxury"}]}
            ]
        }));
        let orders = vec![
            super::super::Order {
                kind: "unit",
                subject: Some(2424839),
                verb: Some("UPGRADE".into()),
                pos: None,
            },
            super::super::Order {
                kind: "deal",
                subject: Some(2),
                verb: Some("ACCEPT".into()),
                pos: Some((1843941528, 0)),
            },
            super::super::Order {
                kind: "deal",
                subject: Some(3),
                verb: Some("ACCEPT".into()),
                pos: Some((42, 0)),
            },
        ];
        (state, orders)
    }

    #[test]
    fn the_archer_keeps_its_upgrade_and_can_afford_dyes_but_not_honey() {
        let (state, mut orders) = honey_and_archer();
        assert_eq!(hold_luxuries_for_upgrades(&state, &mut orders), 1);
        assert_eq!(orders.len(), 2);
        assert_eq!(orders[0].verb.as_deref(), Some("UPGRADE"));
        assert_eq!(orders[1].subject, Some(3));
        assert_eq!(orders[1].verb.as_deref(), Some("ACCEPT"));
    }

    #[test]
    fn two_luxuries_share_the_gold_left_after_an_upgrade() {
        let (mut state, mut orders) = honey_and_archer();
        state.gold = 137;
        assert_eq!(hold_luxuries_for_upgrades(&state, &mut orders), 1);
        assert_eq!(orders[1].subject, Some(2));
        let (mut state, mut orders) = honey_and_archer();
        state.gold = 146;
        assert_eq!(hold_luxuries_for_upgrades(&state, &mut orders), 0);
        assert_eq!(orders.len(), 3);
    }

    #[test]
    fn a_quote_needs_a_matching_order_and_only_a_simple_luxury_purchase_waits() {
        let (mut state, mut orders) = honey_and_archer();
        let unchanged = |state: &civvis::mirror::StateSnapshot,
                         orders: &mut Vec<super::super::Order>| {
            let before = rendered(orders);
            assert_eq!(hold_luxuries_for_upgrades(state, orders), 0);
            assert_eq!(rendered(orders), before);
        };
        state.seat.computer = true;
        unchanged(&state, &mut orders);
        state.seat.computer = false;
        state.units[0].upgrade_cost = None;
        unchanged(&state, &mut orders);
        state.units[0].upgrade_cost = Some(125.0);
        state.units[0].upgrade_blocked_reason = Some("Unavailable".into());
        unchanged(&state, &mut orders);
        state.units[0].upgrade_blocked_reason = None;
        orders[0].subject = Some(123);
        unchanged(&state, &mut orders);
        orders[0].subject = Some(2424839);
        orders[1].subject = Some(4);
        unchanged(&state, &mut orders);
        orders[1].subject = Some(2);
        orders[1].pos = Some((52, 0));
        unchanged(&state, &mut orders);
        orders[1].pos = Some((1843941528, 0));
        for (field, value) in [
            ("/from_kind", serde_json::json!("person")),
            ("/get/0/class", serde_json::json!("strategic")),
            ("/give/0/duration", serde_json::json!(30)),
        ] {
            let offer = &mut state.deals.as_mut().unwrap()["incoming"][0];
            let saved = offer.clone();
            *offer.pointer_mut(field).unwrap() = value;
            unchanged(&state, &mut orders);
            state.deals.as_mut().unwrap()["incoming"][0] = saved;
        }
        orders.remove(0);
        unchanged(&state, &mut orders);
    }

    #[test]
    fn keep_one_hotseat_session_holds_extra_human_deals_but_keeps_ai_accepts() {
        let mut state = canada_with_deals(0);
        state.deals.as_mut().unwrap()["counterparts"] = serde_json::json!([
            {"player": 0, "kind": "person"},
            {"player": 1, "kind": "civvis"},
            {"player": 3, "kind": "ai"}
        ]);
        let mut orders = vec![
            super::super::Order {
                kind: "deal",
                subject: Some(3),
                verb: Some("ACCEPT".into()),
                pos: Some((5200, 0)),
            },
            super::super::Order {
                kind: "deal",
                subject: Some(1),
                verb: Some("COUNTER;give=RESOURCE_HORSES=10;get=GOLD=1@30".into()),
                pos: Some((5101, 0)),
            },
            super::super::Order {
                kind: "deal",
                subject: Some(0),
                verb: Some("PROPOSE;give=GOLD=20;get=RESOURCE_SILVER=1@30".into()),
                pos: None,
            },
        ];
        state.seat.computer = true;
        assert_eq!(keep_one_hotseat_session(&state, &mut orders), 0);
        assert_eq!(
            orders.len(),
            3,
            "a computer player's offers need no session"
        );
        state.seat.computer = false;
        assert_eq!(keep_one_hotseat_session(&state, &mut orders), 1);
        assert_eq!(
            orders.iter().map(|o| o.subject).collect::<Vec<_>>(),
            vec![Some(3), Some(1)],
            "sessionless AI ACCEPT and the first hotseat deal stay; the second waits a turn"
        );
    }

    #[test]
    fn host_refused_deal_cooldown_and_pending_skip_partner_for_next_counterpart() {
        use super::super::{HostOrderRefusals, OrderCheck, Verdict};
        let mut state = ottoman_with_table();
        // Baseline on turn 32 picks seat 3 (Canada).
        let (base, _) = propose_order(&state, None, &Default::default(), &[])
            .expect("baseline proposes to Canada");
        assert_eq!(base.subject, Some(3));

        // After host refuses seat 3 with deal_cooldown on turn 31, turns 32..=34
        // skip seat 3 and fall through to seat 0; turn 35 (age 4 = PROPOSE_COOLDOWN_TURNS - 1)
        // allows seat 3 again.
        let mut cooldown = HostOrderRefusals::default();
        cooldown.observe(
            &[OrderCheck {
                order: issued(3, "PROPOSE;give=OPEN_BORDERS@30;get=OPEN_BORDERS@30", None),
                verdict: Verdict::Failed("deal_refused:deal_cooldown".into()),
            }],
            31,
        );
        for turn in 32..=34 {
            state.turn = turn;
            let picked = propose_order(&state, None, &cooldown, &[]).map(|(o, _)| o.subject);
            assert_ne!(picked, Some(Some(3)), "seat 3 must wait on turn {turn}");
        }
        state.turn = 35;
        let resumed = propose_order(&state, None, &cooldown, &[])
            .expect("seat 3 resumes once host cooldown expires");
        assert_eq!(resumed.0.subject, Some(3));

        // deal_pending_exists skips the partner on the very next turn (age == 1)
        // and resumes once a turn passes (age == 2).
        let mut pending = HostOrderRefusals::default();
        pending.observe(
            &[OrderCheck {
                order: issued(3, "PROPOSE;give=GOLD=20;get=RESOURCE_FURS=1@30", None),
                verdict: Verdict::Failed("deal_refused:deal_pending_exists".into()),
            }],
            31,
        );
        state.turn = 32;
        let skipped = propose_order(&state, None, &pending, &[]).map(|(o, _)| o.subject);
        assert_ne!(skipped, Some(Some(3)));
        state.turn = 33;
        let cleared =
            propose_order(&state, None, &pending, &[]).expect("seat 3 resumes after pending wait");
        assert_eq!(cleared.0.subject, Some(3));
    }

    #[test]
    fn countered_outgoing_terms_are_refused_and_pending_counter_is_not_resent() {
        let mut state = canada_with_deals(0);
        let lane = Some(civvis::ai::VictoryTarget::Science);
        // Baseline on turn 32: seat 1 gets COUNTER;give=RESOURCE_HORSES=10;get=GOLD=1@30.
        let baseline = answer_orders(&state, lane).0;
        assert_eq!(
            baseline[0].verb.as_deref(),
            Some("COUNTER;give=RESOURCE_HORSES=10;get=GOLD=1@30")
        );

        // When incoming deal 5101 is a counter to our still-open outgoing offer 7777
        // carrying those exact terms, those terms are already refused -> REJECT instead
        // of bouncing the same offer back into a Hot Seat deadlock.
        let outgoing_counter = serde_json::json!([{
            "to": 1, "id": 7777, "proposed_turn": 31,
            "give": [{"type": "RESOURCE", "name": "RESOURCE_HORSES", "amount": 10, "duration": 0, "class": "strategic"}],
            "get": [{"type": "GOLD", "amount": 1, "duration": 30}]
        }]);
        state.deals.as_mut().unwrap()["outgoing"] = outgoing_counter;
        state.deals.as_mut().unwrap()["incoming"][0]["counter_of"] = serde_json::json!(7777);
        let (orders, notes) = answer_orders(&state, lane);
        assert_eq!(orders[0].subject, Some(1));
        assert_eq!(orders[0].verb.as_deref(), Some("REJECT"));
        assert!(
            notes[0].starts_with("own_price_deal=1:REJECT:no_terms_worth_it:net="),
            "{notes:?}"
        );

        // When outgoing offer 7777 is our already-sent counter waiting on seat 1
        // (not what 5101 countered), skip re-sending the identical COUNTER so we
        // don't burn our Hot Seat deal session or loop `deal_still_incoming`.
        state.deals.as_mut().unwrap()["incoming"][0]
            .as_object_mut()
            .unwrap()
            .remove("counter_of");
        let (orders, notes) = answer_orders(&state, lane);
        assert_eq!(orders.len(), 1, "{:?}", rendered(&orders));
        assert_eq!(orders[0].subject, Some(0));
        assert!(
            notes
                .iter()
                .any(|n| n.starts_with("own_price_deal=1:counter_pending:net=")),
            "{notes:?}"
        );
    }
}
