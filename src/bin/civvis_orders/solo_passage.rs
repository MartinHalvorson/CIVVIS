//! An ordinary engine passage sale or a bid for a spare luxury is immediate
//! when both sides gain. In Solo the proposer puts its terms in CivvisSoloMail.
//! With optional bargaining off, apply the engine's trade test to those terms.
//! Never counter, transact for a person or ask Firaxis to price a peer.

use super::Order;
use civvis::game::DealItems;
use civvis::mirror::{self, LiveMirror, StateRival, StateSnapshot};
use civvis::trade_decider::value::DEAL_TURNS;
use serde_json::Value;

/// Read the raw list. The general deal reader can skip unknown items, which
/// would make a bundle look like a cheaper offer than the one in the host.
fn side(items: &Value) -> Option<DealItems> {
    let items = items.as_array()?;
    let mut side = DealItems::default();
    if let [agreement] = items.as_slice() {
        if agreement["type"] == "AGREEMENT"
            && agreement["name"] == "OPEN_BORDERS"
            && agreement["duration"].as_u64()? == u64::from(DEAL_TURNS)
        {
            side.open_borders = true;
            return Some(side);
        }
    }
    if !(1..=2).contains(&items.len()) {
        return None;
    }
    for item in items {
        let amount = item["amount"].as_i64()?;
        if item["type"] != "GOLD" || !(1..=i64::from(i32::MAX)).contains(&amount) {
            return None;
        }
        match item["duration"].as_u64()? {
            0 if side.gold == 0.0 => side.gold = amount as f64,
            turns if turns == u64::from(DEAL_TURNS) && side.gold_per_turn == 0.0 => {
                side.gold_per_turn = amount as f64;
            }
            _ => return None,
        }
    }
    Some(side)
}

/// Only a bid for a single spare we can sell. Imported copies are counted by
/// the host as owned, but the trade catalogue determines what we can part with.
fn spare(
    mirror: &LiveMirror,
    state: &StateSnapshot,
    rival: &StateRival,
    board: &Value,
    items: &Value,
) -> Option<DealItems> {
    let [item] = items.as_array()?.as_slice() else {
        return None;
    };
    let name = item["name"].as_str()?;
    let resource = name.strip_prefix("RESOURCE_")?.to_ascii_lowercase();
    let owned = *state.luxury_counts.as_ref()?.get(name)?;
    if item["type"] != "RESOURCE"
        || item["class"] != "luxury"
        || item["amount"] != 1
        || item["duration"].as_u64()? != u64::from(DEAL_TURNS)
        || mirror.game.rules.resources.get(&resource)?.class != "luxury"
        || !owned.is_finite()
        || owned < 2.0
        || *rival.our_tradeable_resources.as_ref()?.get(name)? < 1
    {
        return None;
    }
    // Another buyer or an outstanding offer can claim the same spare.
    let claims = ["incoming", "outgoing"]
        .into_iter()
        .flat_map(|key| board[key].as_array().into_iter().flatten())
        .flat_map(|offer| offer["give"].as_array().into_iter().flatten())
        .filter(|part| part["name"] == name)
        .count();
    if claims != 1 {
        return None;
    }
    Some(DealItems {
        resources: [(resource, 1)].into(),
        ..Default::default()
    })
}

/// Whether `deal` is a one-way lump-Gold Aid Request gift from a fellow CIVVIS
/// rival who is an active member of an ongoing Aid Emergency targeting us.
fn aid_gift_accept(state: &StateSnapshot, rival: &StateRival, deal: &Value) -> bool {
    if !deal["give"].as_array().is_some_and(Vec::is_empty) {
        return false;
    }
    let Some([item]) = deal["get"].as_array().map(Vec::as_slice) else {
        return false;
    };
    let Some(amount) = item["amount"].as_i64() else {
        return false;
    };
    if item["type"] != "GOLD"
        || item["duration"].as_u64() != Some(0)
        || !(1..=i64::from(i32::MAX)).contains(&amount)
        || (amount as f64) > rival.gold
    {
        return false;
    }
    let me = i64::from(state.seat.local_player);
    let sender = rival.player as i64;
    state
        .emergencies
        .as_deref()
        .into_iter()
        .flatten()
        .any(|crisis| {
            matches!(
                crisis.kind.as_str(),
                "EMERGENCY_SEND_AID" | "EMERGENCY_SEND_MILITARY_AID"
            ) && crisis.target == me
                && crisis.begun
                && crisis.turns_left >= 0
                && crisis.members.contains(&sender)
        })
}

fn reply(mirror: &LiveMirror, state: &StateSnapshot, board: &Value, deal: &Value) -> Option<Order> {
    let from = deal["from"].as_u64()?;
    let player = usize::try_from(from).ok()?;
    let id = i32::try_from(deal["id"].as_i64()?).ok()?;
    if deal["from_kind"] != "civvis"
        || !deal["counter_of"].is_null()
        || deal["pending_turns"].as_u64()? > 3
    {
        return None;
    }
    let unique = |row: &&Value| row["from"].as_u64() == Some(from);
    if board["incoming"].as_array()?.iter().filter(unique).count() != 1 {
        return None;
    }
    let mut parties = board["counterparts"]
        .as_array()?
        .iter()
        .filter(|r| r["player"].as_u64() == Some(from));
    if parties.next()?["kind"] != "civvis" || parties.next().is_some() {
        return None;
    }
    let rival = state.rivals.iter().find(|r| r.player == player)?;
    if rival.at_war || rival.person == Some(true) {
        return None;
    }
    if aid_gift_accept(state, rival, deal) {
        return Some(Order {
            kind: "deal",
            subject: Some(player as i64),
            verb: Some("ACCEPT".to_owned()),
            pos: Some((id, 0)),
        });
    }
    let get = side(&deal["get"])?;
    let give = if get.open_borders {
        side(&deal["give"])?
    } else {
        side(&deal["give"]).or_else(|| spare(mirror, state, rival, board, &deal["give"]))?
    };
    if !give.open_borders && !get.open_borders && give.resources.is_empty() {
        return None;
    }
    if (give.open_borders && rival.open_borders_granted != Some(false))
        || (get.open_borders && rival.open_borders != Some(false))
    {
        return None;
    }
    let game = &mirror.game;
    let seats = mirror::host_major_seat_map(state, mirror::modeled_major_player_count(game));
    let &other = seats.get(&player)?;
    if other == 0 || other >= game.players.len() || game.is_at_war(0, other) {
        return None;
    }
    // As in Game::validate_trade. Only the host has the final word on
    // legality and unspent Gold when CivvisSoloMark lays the exact items.
    let (ours, theirs) = game.trade_utilities(0, other, &give, &get);
    let affordable = |terms: &DealItems, gold: f64, income: f64| {
        terms.gold + terms.gold_per_turn <= gold && terms.gold_per_turn <= income.max(0.0)
    };
    let accept = ours.is_finite()
        && theirs.is_finite()
        && ours > 0.25
        && theirs > 0.25
        && affordable(
            &give,
            state.gold as f64,
            state.gold_per_turn.unwrap_or_default(),
        )
        && affordable(&get, rival.gold, rival.gold_per_turn);
    Some(Order {
        kind: "deal",
        subject: Some(player as i64),
        verb: Some(if accept { "ACCEPT" } else { "REJECT" }.to_owned()),
        pos: Some((id, 0)),
    })
}

pub(super) fn replies(mirror: &LiveMirror, state: &StateSnapshot, out: &mut Vec<Order>) {
    if !state.seat.computer || !state.shows_the_opening() {
        return;
    }
    let Some(board) = state.deals.as_ref().filter(|v| v["v"] == 1) else {
        return;
    };
    if let Some(items) = board["incoming"].as_array() {
        out.extend(
            items
                .iter()
                .filter_map(|deal| reply(mirror, state, board, deal)),
        );
    }
}
