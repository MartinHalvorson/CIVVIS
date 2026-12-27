//! An ordinary engine passage sale is immediate when both sides gain.
//! In Solo the seller instead puts its exact offer in CivvisSoloMail. The
//! buyer may have the optional Hot Seat bargaining strategy off. In that
//! case apply the engine's ordinary trade test to this exchange only.
//! Never counter, transact for a person or ask Firaxis to price a peer.

use super::Order;
use civvis::game::DealItems;
use civvis::mirror::{self, LiveMirror, StateSnapshot};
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
    let get = side(&deal["get"])?;
    let give = side(&deal["give"])?;
    if !give.open_borders && !get.open_borders {
        return None;
    }
    let rival = state.rivals.iter().find(|r| r.player == player)?;
    if rival.at_war
        || rival.person == Some(true)
        || (give.open_borders && rival.open_borders_granted != Some(false))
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
    if !state.seat.computer || state.frame != 0 {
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
