//! What the host logged about our orders: the lines of `events.jsonl` that count as
//! proof, and what each of them proves.

use super::*;

/// Give every incremental host ledger a seekable view of exactly the
/// journal the mirror read, including when there is no filesystem.
#[cfg(not(target_arch = "wasm32"))]
fn open_events(path: &Path) -> std::io::Result<(std::fs::File, Option<u64>)> {
    let file = std::fs::File::open(path)?;
    let length = file.metadata().ok().map(|meta| meta.len());
    Ok((file, length))
}

#[cfg(target_arch = "wasm32")]
fn open_events(path: &Path) -> std::io::Result<(impl std::io::Read + std::io::Seek, Option<u64>)> {
    struct Bytes(std::rc::Rc<String>);
    impl AsRef<[u8]> for Bytes {
        fn as_ref(&self) -> &[u8] {
            self.0.as_bytes()
        }
    }
    let text = mirror::read_events(path)?;
    let length = text.len() as u64;
    Ok((std::io::Cursor::new(Bytes(text)), Some(length)))
}

/// If the journal opens but its length cannot be read, the aluminum
/// history keeps its place. The other ledgers start over from byte zero.
pub(super) enum MissingLength {
    Reset,
    Keep,
}

impl MissingLength {
    fn truncated(self, length: Option<u64>, offset: u64) -> bool {
        match self {
            Self::Reset => length.unwrap_or(0) < offset,
            Self::Keep => length.is_some_and(|size| size < offset),
        }
    }
}

/// Visit only newly completed rows that can matter to this ledger. The
/// Workshop can use its journal index. A native file may still be growing,
/// so advance by original bytes, including CRLF, and stop before a partial row.
pub(super) fn refresh_events<L: Default, const N: usize>(
    ledger: &mut L,
    events: &Path,
    markers: [&str; N],
    missing: MissingLength,
    cursor: fn(&mut L) -> &mut u64,
    read: fn(&mut L, &[u8]),
) {
    #[cfg(target_arch = "wasm32")]
    if indexed_events(ledger, events, &markers, cursor, read) {
        return;
    }
    use std::io::{Seek, SeekFrom};
    let Ok((mut file, length)) = open_events(events) else {
        return;
    };
    if missing.truncated(length, *cursor(ledger)) {
        *ledger = L::default();
    }
    if file.seek(SeekFrom::Start(*cursor(ledger))).is_err() {
        return;
    }
    let needles = markers.map(memchr::memmem::Finder::new);
    complete_rows(std::io::BufReader::with_capacity(64 * 1024, file), |row| {
        *cursor(ledger) += row.len() as u64;
        if needles.iter().any(|needle| needle.find(row).is_some()) {
            read(ledger, row);
        }
    });
}

/// Most rows fit entirely in one block. Only a row crossing a block
/// boundary needs its own buffer, including a marker split across blocks.
fn complete_rows(mut input: impl std::io::BufRead, mut visit: impl FnMut(&[u8])) {
    let mut partial = Vec::new();
    loop {
        let block = match input.fill_buf() {
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) | Ok([]) => return,
            Ok(bytes) => bytes,
        };
        let mut start = 0;
        for end in memchr::memchr_iter(b'\n', block) {
            let row = &block[start..=end];
            if partial.is_empty() {
                visit(row);
            } else {
                partial.extend_from_slice(row);
                visit(&partial);
                partial.clear();
            }
            start = end + 1;
        }
        partial.extend_from_slice(&block[start..]);
        let used = block.len();
        input.consume(used);
    }
}

/// A ledger's necessary literals are already searchable in the Workshop
/// journal. Skip unrelated exports without reading them into a BufReader and
/// copying each complete board into a second buffer. The ordinary ledger
/// parser still decides which lines are evidence.
///
/// Only whole rows with a cursor at a line boundary take this path. Return
/// false without consuming anything after truncation, on a partial export
/// or with an unusual cursor. The caller then runs its normal stream reader.
#[cfg(any(target_arch = "wasm32", test))]
#[inline(never)]
pub(super) fn indexed_events<L>(
    ledger: &mut L,
    events: &Path,
    markers: &[&str],
    cursor: fn(&mut L) -> &mut u64,
    read: fn(&mut L, &[u8]),
) -> bool {
    let Ok(raw) = civvis::mirror::read_events(events) else {
        return false;
    };
    let Ok(from) = usize::try_from(*cursor(ledger)) else {
        return false;
    };
    let bytes = raw.as_bytes();
    if from > bytes.len()
        || (from > 0 && bytes[from - 1] != b'\n')
        || (!bytes.is_empty() && bytes.last() != Some(&b'\n'))
    {
        return false;
    }
    if from == bytes.len() {
        return true;
    }
    let mut lines = Vec::new();
    for marker in markers {
        let hits = civvis::mirror::line_ranges_containing(&raw, marker);
        let first = hits.partition_point(|&(start, _)| start < from);
        lines.extend_from_slice(&hits[first..]);
    }
    if markers.len() > 1 {
        lines.sort_unstable();
        lines.dedup();
    }
    for (start, end) in lines {
        // Match read_until including the terminator, even on a CRLF relay.
        let next = end + 1 + usize::from(bytes[end] == b'\r');
        read(ledger, &bytes[start..next]);
    }
    *cursor(ledger) = raw.len() as u64;
    true
}

#[cfg(test)]
#[path = "host_log/indexed_tests.rs"]
mod indexed_tests;

/// The events that [`Readback`] reads as proof, or as the reason why there is none.
pub(super) const EVIDENCE_KINDS: &[&str] = &[
    // A step. `move_refused`, `move_noop`, `move_fallback` and `order_refused` carry the
    // host's reason; two positions alone cannot tell a refusal from a unit that had no
    // movement left. `settler_capture_escape` names the tile where the mod's safety pass
    // sent a Settler instead. A Settler follows a detour only if the host quoted one, and
    // `move_capped` and `escort_cap_synced` hold the quotes.
    "move_refused",
    "move_noop",
    "move_fallback",
    "move_capped",
    "escort_cap_synced",
    "order_refused",
    "settler_capture_escape",
    // A blow. The host declined a `range_attack_refused` for its own reason, and the mod a
    // `war_refused` because it would have started a war. A `strike_reserve_released` was
    // never sent, so it is no refusal and must not count against the next one.
    "combat",
    "strike",
    "strike_survival_refused",
    "strike_reserve_released",
    "range_attack_refused",
    "war_refused",
    "combat_policy_applied",
    "condemn_removed",
    // Work on the land.
    "artifact_extraction_pending",
    "improved",
    "improvement_replacement_started",
    "queue_follow_up_unlanded",
    "repair_result",
    // Diplomacy. The mod refused a `deal_refused` as it applied the order, or its session
    // failed; see `hotseat_deals::verify`.
    "deal_answer",
    "deal_closed",
    "deal_declined",
    "deal_offer",
    "deal_refused",
    "deal_session",
    "levy",
    "peace_response",
    "peace_result",
    // The host took the policy change, and put it off for another one in flight.
    "policy_deck_deferred",
];

/// Extra scans of the growing log only pay for orders on this turn.
#[derive(Default)]
pub(super) struct ReceiptNeeds {
    pub(super) repairs: bool,
    pub(super) improvements: bool,
    pub(super) levies: bool,
    pub(super) detours: bool,
    pub(super) capped_walks: bool,
    pub(super) pillages: bool,
    pub(super) spreader_escape: bool,
}

/// Ledger evidence and state frames stamped with one of `turns`.
///
/// A rival answers a deal during its own part of the game turn, so the answer
/// carries our turn; a callback that lands at the start of the next turn
/// carries that one. Both are accepted, restricted by subject in the checks.
///
/// ⚠ The relay re-encodes every line with `": "` spacing, so the cheap
/// pre-filter looks for the quoted kind alone (as `state_from_events` does)
/// and the parsed `kind` decides.
pub(super) fn ledger_evidence_and_states(
    path: &Path,
    turns: &[u32],
    needs: ReceiptNeeds,
) -> (
    Vec<serde_json::Value>,
    Vec<civvis::mirror::StateSnapshot>,
    host_move_postconditions::ArrivalLog,
) {
    let Ok(raw) = civvis::mirror::read_events(path) else {
        return Default::default();
    };
    let mut evidence = Vec::new();
    let mut states = Vec::new();
    let mut arrivals = host_move_postconditions::ArrivalLog::default();
    let mut seat: Option<civvis::mirror::Seat> = None;
    // ★★★★ ONLY THE LINES THAT NAME A KIND WE KEEP, AND ONLY THEIR TURNS.
    // This ran on the first frame of every turn and built a full
    // `serde_json::Value` of EVERY state record of the run (hundreds of
    // 100-300 KB records by turn 200) to keep the one or two turns asked for:
    // the largest single cost of a late decider frame (2,080 of ~7,700 samples
    // on a growing-log replay of civvis-20261003T164758Z t230-245). The lines
    // are the same ones the old `contains` test kept, in file order; a record
    // that spells only other integer turns cannot pass the `as_u64` check below.
    let mut lines = civvis::mirror::line_ranges_containing(&raw, "\"state\"");
    for kind in EVIDENCE_KINDS
        .iter()
        .chain(host_move_postconditions::ARRIVAL_KINDS)
        .chain(needs.pillages.then_some(&"tiles"))
        .chain(needs.spreader_escape.then_some(&"spreader_escaped"))
    {
        // Most turns have no repair request. Do not search the growing log
        // for another event kind unless this settlement can use it.
        if (*kind == "repair_result" && !needs.repairs)
            || (*kind == "queue_follow_up_unlanded" && !needs.improvements)
            || (*kind == "levy" && !needs.levies)
            || (*kind == "move_capped" && !needs.detours && !needs.capped_walks)
            || (*kind == "escort_cap_synced" && !needs.detours)
        {
            continue;
        }
        lines.extend(civvis::mirror::line_ranges_containing(
            &raw,
            &format!("\"{kind}\""),
        ));
    }
    civvis::mirror::retain_possible_turns(&raw, &mut lines, turns);
    // State events omit identity. Add every seat line after filtering so
    // even a seat stamped with an older turn still supplies that identity.
    lines.extend(civvis::mirror::line_ranges_containing(&raw, "\"seat\""));
    lines.sort_unstable();
    lines.dedup();
    for (start, end) in lines {
        #[cfg(target_arch = "wasm32")]
        if let Some((event, mut state)) = mirror::embedded_cached_state(&raw, start, end) {
            if turns.contains(&state.turn) {
                arrivals.note(&event, "state", seat.as_ref());
                if let Some(seat) = &seat {
                    state.seat = seat.clone();
                }
                states.push(state);
            }
            continue;
        }
        let line = &raw[start..end];
        let Ok(event) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if event.get("kind").and_then(|kind| kind.as_str()) == Some("seat") {
            arrivals.note_seat(&event);
            seat = serde_json::from_value(event).ok();
            continue;
        }
        let turn = event.get("turn").and_then(|turn| turn.as_u64());
        if !turn.is_some_and(|turn| turns.iter().any(|want| u64::from(*want) == turn)) {
            continue;
        }
        let kind = event.get("kind").and_then(|k| k.as_str()).unwrap_or("");
        arrivals.note(&event, kind, seat.as_ref());
        if kind == "state" {
            #[cfg(target_arch = "wasm32")]
            let decoded = mirror::embedded_ledger_state(&raw, start, end, event);
            #[cfg(not(target_arch = "wasm32"))]
            let decoded = serde_json::from_value::<civvis::mirror::StateSnapshot>(event);
            if let Ok(mut state) = decoded {
                if let Some(seat) = &seat {
                    state.seat = seat.clone();
                }
                states.push(state);
            }
        } else if EVIDENCE_KINDS.contains(&kind) || unseen_fights::first_sign(&evidence, &event) {
            evidence.push(event);
        }
    }
    (evidence, states, arrivals)
}

/// Unit ids that were explicitly fortified on a later frame of this turn.
pub(super) fn later_fortified_units(
    states: &[civvis::mirror::StateSnapshot],
    turn: u32,
    frame: u32,
) -> std::collections::BTreeSet<i64> {
    states
        .iter()
        .filter(|state| state.turn == turn && state.frame > frame)
        .flat_map(|state| state.units.iter())
        .filter(|unit| unit.fortified || unit.fortify_turns > 0)
        .map(|unit| unit.id)
        .collect()
}

/// The host deferred this exact policy deck on the requested turn because a
/// same-turn policy transaction was still in flight. The event has no frame
/// number, so callers use later-policy supersession first when an earlier
/// frame has a matching replacement that did land.
pub(super) fn policy_deck_deferred_reason(
    evidence: &[serde_json::Value],
    turn: u32,
    order: &IssuedOrder,
) -> Option<String> {
    if order.kind != "policy_deck" {
        return None;
    }
    let requested: Vec<&str> = order
        .verb
        .as_deref()
        .unwrap_or("")
        .split(',')
        .filter(|policy| !policy.is_empty())
        .collect();
    evidence.iter().find_map(|event| {
        if event.get("kind").and_then(|kind| kind.as_str()) != Some("policy_deck_deferred")
            || event.get("turn").and_then(|value| value.as_u64()) != Some(u64::from(turn))
        {
            return None;
        }
        let desired = event.get("desired").and_then(|value| value.as_array())?;
        let exact_deck = desired.len() == requested.len()
            && requested
                .iter()
                .zip(desired)
                .all(|(want, got)| got.as_str() == Some(*want));
        exact_deck.then(|| {
            format!(
                "deferred_{}",
                event
                    .get("why")
                    .and_then(|why| why.as_str())
                    .unwrap_or("same_turn")
            )
        })
    })
}

/// The host's own reason a strike did not happen, when it gave one this turn
/// for exactly this attacker and target.
///
/// `war_refused` (from `CivvisLedger.refuseWarStarter`) verifies as
/// `would_declare_war`: the order was never sent, because the engine would
/// have answered it with a war the agent never declared. `range_attack_refused`
/// carries the host's `why` — `refusalReason`'s localized failure reasons,
/// `"Target is out of range | No line of sight [p4r]"` — and crosses as
/// `host_refused_<why>` with that text reduced to a token; a refusal without
/// words is `host_refused_strike`.
pub(super) fn strike_refusal_reason(
    evidence: &[serde_json::Value],
    turn: u32,
    unit: i64,
    target: Option<(i32, i32)>,
) -> Option<String> {
    let aimed_here = |event: &serde_json::Value| {
        event.get("turn").and_then(|t| t.as_u64()) == Some(u64::from(turn))
            && event.get("unit").and_then(|u| u.as_i64()) == Some(unit)
            && target.is_none_or(|(x, y)| {
                event.get("x").and_then(|v| v.as_i64()) == Some(i64::from(x))
                    && event.get("y").and_then(|v| v.as_i64()) == Some(i64::from(y))
            })
    };
    let of_kind = |event: &serde_json::Value, kind: &str| {
        event.get("kind").and_then(|k| k.as_str()) == Some(kind)
    };
    if evidence
        .iter()
        .any(|event| of_kind(event, "war_refused") && aimed_here(event))
    {
        return Some("would_declare_war".to_string());
    }
    if evidence
        .iter()
        .any(|event| of_kind(event, "strike_survival_refused") && aimed_here(event))
    {
        return Some("lethal_host_preview".to_string());
    }
    let refused = evidence
        .iter()
        .find(|event| of_kind(event, "range_attack_refused") && aimed_here(event))?;
    let why = refused
        .get("why")
        .and_then(|w| w.as_str())
        .unwrap_or("")
        // `refusalReason` suffixes the call form it got the words from.
        .split(" [")
        .next()
        .unwrap_or("");
    let token: String = why
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("_");
    Some(if token.is_empty() || token.starts_with("can_start") {
        "host_refused_strike".to_string()
    } else {
        format!("host_refused_{token}")
    })
}

/// Whether the host deliberately rewrote this Settler leg to an escape plot.
/// The safety pass can replace the planner's destination after the order has
/// already entered the ledger; the event is the bridge's proof of the actual
/// destination, so a farther final position is not a failed MOVE_TO.
pub(super) fn settler_capture_escape_reached(
    evidence: &[serde_json::Value],
    turn: u32,
    unit: i64,
    want: (i32, i32),
    reached: (i32, i32),
) -> bool {
    let point = |event: &serde_json::Value, key: &str| {
        let values = event.get(key)?.as_array()?;
        Some((
            values.first()?.as_i64()? as i32,
            values.get(1)?.as_i64()? as i32,
        ))
    };
    evidence.iter().any(|event| {
        event.get("kind").and_then(|kind| kind.as_str()) == Some("settler_capture_escape")
            && event.get("turn").and_then(|value| value.as_u64()) == Some(u64::from(turn))
            && event.get("settler").and_then(|value| value.as_i64()) == Some(unit)
            && point(event, "want") == Some(want)
            && point(event, "sent") == Some(reached)
    })
}

pub(super) fn strike_reserve_released(
    evidence: &[serde_json::Value],
    turn: u32,
    unit: i64,
    verb: &str,
    target: Option<(i32, i32)>,
) -> bool {
    let Some((x, y)) = target else { return false };
    // A fresh replan can strike at the same plot. Do not let the earlier
    // release absolve an actual later host request that failed to resolve.
    evidence.iter().rev().find_map(|event| {
        let kind = event.get("kind").and_then(|v| v.as_str())?;
        (matches!(kind, "strike" | "strike_reserve_released")
            && event.get("turn").and_then(|v| v.as_u64()) == Some(u64::from(turn))
            && event.get("unit").and_then(|v| v.as_i64()) == Some(unit)
            && event.get("verb").and_then(|v| v.as_str()) == Some(verb)
            && event.get("x").and_then(|v| v.as_i64()) == Some(i64::from(x))
            && event.get("y").and_then(|v| v.as_i64()) == Some(i64::from(y)))
        .then_some(kind)
    }) == Some("strike_reserve_released")
}

/// Whether another friendly unit or city of our seat eliminated the target at
/// `target` on `turn` (`defender_killed: true`) and that eliminated target is
/// gone in `after`. Checking the killed defender's `(player, id)` when present
/// avoids falsely grading an overkill follow-up as `attacker_unproven` when a
/// different hostile unit walks onto `(x, y)` during the interturn.
pub(super) fn sibling_killed_target_at(
    evidence: &[serde_json::Value],
    turn: u32,
    before: &civvis::mirror::StateSnapshot,
    after: &civvis::mirror::StateSnapshot,
    attacker: i64,
    target: Option<(i32, i32)>,
) -> bool {
    let Some((x, y)) = target else {
        return false;
    };
    let local_player = before.seat.local_player;
    if local_player < 0 || foreign_city_at(after, (x, y)).is_some() {
        return false;
    }
    let plot_empty = !foreign_units(after).any(|u| (u.x, u.y) == (x, y));
    evidence.iter().any(|event| {
        if event.get("kind").and_then(|k| k.as_str()) != Some("combat")
            || event.get("turn").and_then(|t| t.as_u64()) != Some(u64::from(turn))
            || event.get("defender_killed").and_then(|v| v.as_bool()) != Some(true)
            || event
                .get("attacker")
                .and_then(|a| a.get("player"))
                .and_then(|p| p.as_i64())
                != Some(i64::from(local_player))
            || !event
                .get("attacker")
                .and_then(|a| a.get("id"))
                .and_then(|id| id.as_i64())
                .is_some_and(|other| other != attacker)
            || event
                .get("defender")
                .and_then(|d| d.get("x"))
                .and_then(|v| v.as_i64())
                != Some(i64::from(x))
            || event
                .get("defender")
                .and_then(|d| d.get("y"))
                .and_then(|v| v.as_i64())
                != Some(i64::from(y))
        {
            return false;
        }
        let killed_id = event
            .get("defender")
            .and_then(|d| d.get("id"))
            .and_then(|v| v.as_i64());
        let killed_player = event
            .get("defender")
            .and_then(|d| d.get("player"))
            .and_then(|v| v.as_i64());
        match (killed_player, killed_id) {
            (Some(player), Some(id)) => {
                !foreign_units_by_owner(after).any(|(owner, u)| owner == player && u.id == id)
            }
            (None, Some(id)) => !foreign_units(after).any(|u| u.id == id),
            _ => plot_empty,
        }
    })
}

pub(super) fn combat_evidence(
    evidence: &[serde_json::Value],
    turn: u32,
    attacker: i64,
    target: Option<(i32, i32)>,
) -> bool {
    evidence.iter().any(|event| {
        event.get("kind").and_then(|k| k.as_str()) == Some("combat")
            && event.get("turn").and_then(|t| t.as_u64()) == Some(u64::from(turn))
            && event
                .get("attacker")
                .and_then(|a| a.get("id"))
                .and_then(|id| id.as_i64())
                == Some(attacker)
            && target.is_none_or(|(x, y)| {
                event
                    .get("defender")
                    .and_then(|defender| defender.get("x"))
                    .and_then(|value| value.as_i64())
                    == Some(i64::from(x))
                    && event
                        .get("defender")
                        .and_then(|defender| defender.get("y"))
                        .and_then(|value| value.as_i64())
                        == Some(i64::from(y))
            })
    })
}

/// Firaxis can finish an aircraft operation with an anonymous plot defender
/// (-1/-1), without any defender position, health or infrastructure result.
/// That own-attacker callback cannot locate this order's effect. Do not turn
/// missing attribution into either a verified strike or a refusal cooldown.
pub(super) fn anonymous_air_combat(
    evidence: &[serde_json::Value],
    turn: u32,
    attacker: i64,
) -> bool {
    evidence.iter().any(|event| {
        event.get("kind").and_then(|v| v.as_str()) == Some("combat")
            && event.get("turn").and_then(|v| v.as_u64()) == Some(u64::from(turn))
            && event.get("ours").and_then(|v| v.as_bool()) == Some(true)
            && event
                .get("attacker")
                .and_then(|v| v.get("id"))
                .and_then(|v| v.as_i64())
                == Some(attacker)
            && event.get("defender").is_some_and(|defender| {
                ["player", "id"].iter().any(|key| {
                    defender
                        .get(key)
                        .and_then(|v| v.as_i64())
                        .is_some_and(|id| id < 0)
                })
            })
    })
}

/// A refusal proves the rival answered. A verdict on peace or an alliance
/// says nothing about a purchase or sale, even in the same turn and session.
pub(super) fn trade_reply(ask: &Readback) -> Verdict {
    let order = ask.order;
    let (Some(rival), Some(verb)) = (order.subject, order.verb.as_deref()) else {
        return Verdict::Unverifiable;
    };
    let mut ambiguous = false;
    for event in ask.evidence {
        let (party, direction, session) = match event["kind"].as_str() {
            Some("deal_closed" | "deal_declined") if event["market"] != true => {
                (&event["from"], &event["direction"], false)
            }
            Some("deal_session") if event["phase"] == "answered" => {
                (&event["target"], &event["session_kind"], true)
            }
            _ => continue,
        };
        if *party != rival
            || event.get("asked_turn").unwrap_or(&event["turn"]) != ask.turn
            || (!direction.is_null() && *direction != order.kind)
        {
            continue;
        }
        // Old session rows lost the request kind when emit set the event
        // name. Keep looking for an actual close, decline or counteroffer.
        if session && (direction.is_null() || event["asked_verb"].is_null()) {
            ambiguous = true;
            continue;
        }
        match event.get("asked_verb") {
            Some(sent) if sent != verb => continue,
            None if trade_counter::conflicting_offer(ask, rival) => ambiguous = true,
            _ => return Verdict::Verified,
        }
    }
    if trade_counter::answered(ask) {
        Verdict::Verified
    } else if ambiguous {
        Verdict::Unverifiable
    } else {
        Verdict::Failed("no_deal_response".into())
    }
}

/// A repair spends no charge and can be queued behind a walk. Use the tile
/// Civ VI actually tried to repair. A site-bound order also needs agreement
/// with that tile, since a replay can send the same Builder somewhere else.
/// Older orders without a site still use the native receipt.
pub(super) fn verify_builder_repair(
    turn: u32,
    frame: u32,
    id: i64,
    site: Option<(i32, i32)>,
    tiles: &civvis::mirror::Snapshot,
    evidence: &[serde_json::Value],
) -> Verdict {
    let this_attempt = |event: &&serde_json::Value| {
        event["turn"].as_u64() == Some(u64::from(turn))
            && event["frame"].as_u64() == Some(u64::from(frame))
            && event["unit"].as_i64() == Some(id)
            && site.is_none_or(|(x, y)| {
                event["x"].as_i64() == Some(i64::from(x))
                    && event["y"].as_i64() == Some(i64::from(y))
            })
    };
    let failed = |reason: &str| Verdict::Failed(reason.to_string());
    let mut unsettled = Verdict::Unverifiable;
    for result in evidence.iter().filter(this_attempt) {
        if result["kind"] == "order_refused" && result["verb"] == "REPAIR" {
            if let Some(reason) = result["why"].as_str() {
                unsettled = failed(reason);
            }
        }
        if result["kind"] != "repair_result" {
            continue;
        }
        match result["submitted"].as_bool() {
            Some(false) => {
                if let Some(reason) = result["why"].as_str() {
                    unsettled = failed(reason);
                }
            }
            Some(true) if result["pillaged_before"].as_bool() == Some(true) => {
                let Some(improvement) = result["improvement"].as_str() else {
                    continue;
                };
                if result["repaired"].as_bool() == Some(true) {
                    return Verdict::Verified;
                }
                let coordinates = || {
                    let x = i32::try_from(result["x"].as_i64()?).ok()?;
                    let y = i32::try_from(result["y"].as_i64()?).ok()?;
                    Some((x, y))
                };
                let Some(pos) = coordinates() else { continue };
                // A delta can be the only readback. In T11 002226Z the
                // Farm cleared in t144/f2 and was absent from t145's tiles.
                // An uncleared plot early in the same turn can still be
                // waiting on the queue. Only a later turn can prove failure.
                let next = turn
                    .checked_add(1)
                    .and_then(|t| tiles.plot_observed_since(pos, t));
                let Some(plot) = next.or_else(|| tiles.plot_later_in_turn(pos, turn, frame)) else {
                    continue;
                };
                if !plot.vis || plot.im.as_deref() != Some(improvement) {
                    continue;
                }
                if plot.p {
                    if next.is_some() {
                        unsettled = failed("not_repaired");
                    }
                    continue;
                }
                // A refusal on a replan belongs to its own frame. Multiple
                // submissions at this site cannot share one success witness.
                let submissions = evidence
                    .iter()
                    .filter(|event| {
                        event["kind"] == "repair_result"
                            && event["turn"] == result["turn"]
                            && event["x"] == result["x"]
                            && event["y"] == result["y"]
                            && event["submitted"].as_bool() == Some(true)
                    })
                    .count();
                if submissions == 1 {
                    return Verdict::Verified;
                }
            }
            _ => {}
        }
    }
    unsettled
}

/// The host's strict FORTIFY gate refused this exact submitted unit order.
/// Requests from a different frame or a queue abort carry no such proof.
pub(super) fn host_refused_fortify(
    evidence: &[serde_json::Value],
    turn: u32,
    frame: u32,
    id: i64,
) -> bool {
    evidence.iter().any(|event| {
        event["kind"] == "order_refused"
            && event["ctx"] == "agent"
            && event["verb"] == "FORTIFY"
            && event["why"] == "cannot_FORTIFY"
            && event["turn"].as_u64() == Some(u64::from(turn))
            && event["frame"].as_u64() == Some(u64::from(frame))
            && event["unit"].as_i64() == Some(id)
    })
}

/// The failure of a peace ask the mod closed before its question went out: the
/// session opened only once the turn had ended (`deal_session`, `unasked`).
/// The rival was asked nothing, so it is no refusal and starts no retry clock.
pub(super) const PEACE_NOT_ASKED: &str = "peace_not_asked";

/// In Single Player another CIVVIS seat can still be considering the
/// offer on the next board. The turn 180 treaty was still in the outbox
/// on 181 and accepted on 182. Nothing has established peace or a refusal
/// until the other seat acts.
fn pending_solo_peace(
    target: i64,
    turn: u64,
    after: &civvis::mirror::StateSnapshot,
    evidence: &[serde_json::Value],
) -> bool {
    let Some(board) = &after.deals else {
        return false;
    };
    let treaty = |side: &serde_json::Value| {
        side.as_array().is_some_and(|items| {
            items.iter().any(|item| {
                item["type"] == "AGREEMENT" && item["name"] == "MAKE_PEACE" && item["duration"] == 0
            })
        })
    };
    board["v"] == 1
        && evidence.iter().any(|e| {
            e["kind"] == "deal_answer"
                && e["session"] == "CIVVIS_SOLO_ASK"
                && e["verb"] == "PEACE"
                && e["turn"] == turn
                && e["to"] == target
                && e["to_kind"] == "civvis"
                && e["sent"] == true
                && e["pending_from_us"] == true
        })
        && board["outgoing"].as_array().is_some_and(|offers| {
            offers.iter().any(|offer| {
                offer["to"] == target
                    && offer["to_kind"] == "civvis"
                    && offer["proposed_turn"] == turn
                    && treaty(&offer["give"])
                    && treaty(&offer["get"])
            })
        })
}

/// A diplomatic reply proves that an offer was answered, not that war ended.
pub(super) fn verify_peace(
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
        None if war_now == Some(true) && pending_solo_peace(target, turn, after, evidence) => {
            Verdict::Unverifiable
        }
        None => failed("no_peace_response"),
    }
}
