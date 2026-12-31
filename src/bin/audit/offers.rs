//! What the game offers and what it keeps, asked of a copy of the board.
//!
//! - **Offers.** [`Game::legal_actions`] is the menu a person, the site and
//!   every computer player choose from, and [`Game::apply`] does what they
//!   chose. The two are written apart, so a rule added to one of them alone
//!   offers an order that is refused.
//! - **Saves.** A field the save leaves out loads as a new game's. The loaded
//!   game is compared with the one it was saved from, in what it writes and in
//!   what it does over a round of turns.
//!
//! Neither costs little, so a game is asked on every
//! [`OFFER_CHECK_TURNS`]th and [`SAVE_CHECK_TURNS`]th turn, and its players in
//! rotation.
use civvis::game::{Action, Game};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

use super::Findings;

const OFFER_CHECK_TURNS: usize = 6;
const SAVE_CHECK_TURNS: usize = 40;
/// Offers tried of each kind of action in one look: a late empire has
/// thousands of moves, and they are all of one rule.
const OFFERS_TRIED: usize = 40;

/// The name an action is written under.
fn kind_of(action: &Action) -> String {
    match serde_json::to_value(action) {
        Ok(Value::Object(fields)) => match fields.get("type") {
            Some(Value::String(kind)) => kind.clone(),
            _ => "unnamed".to_string(),
        },
        _ => "unnamed".to_string(),
    }
}

/// `text` with its numbers and coordinates taken out, so that one fault reads
/// the same wherever it is met.
fn without_numbers(text: &str) -> String {
    let mut plain = String::new();
    for c in text.chars() {
        if !c.is_ascii_digit() {
            plain.push(c);
        } else if !plain.ends_with('#') {
            plain.push('#');
        }
    }
    plain
}

/// Tries what `pid` is offered, before it takes its turn.
pub(super) fn audit_offers(g: &Game, pid: usize, found: &mut Findings) {
    if !(g.turn as usize + pid).is_multiple_of(OFFER_CHECK_TURNS) || g.players[pid].is_barbarian {
        return;
    }
    let mut kinds: BTreeMap<String, Vec<Action>> = BTreeMap::new();
    for action in g.legal_actions(pid) {
        kinds.entry(kind_of(&action)).or_default().push(action);
    }
    for (kind, offers) in kinds {
        let stride = offers.len().div_ceil(OFFERS_TRIED);
        // Another offer first each time, so none is always passed over.
        for action in offers.iter().skip(g.turn as usize % stride).step_by(stride) {
            let mut copy = g.clone();
            if let Err(reason) = copy.apply(pid, action) {
                found.violation(
                    format!(
                        "an order offered and refused: {kind}: {}",
                        without_numbers(&reason)
                    ),
                    format!(
                        "t{} {}: {} - {reason}",
                        g.turn,
                        g.players[pid].civ,
                        serde_json::to_string(action).unwrap_or_default()
                    ),
                );
            }
        }
    }
}

/// What a list of numbered things holds, by number.
fn ids(list: &[Value]) -> Option<BTreeMap<u64, String>> {
    list.iter()
        .map(|entry| {
            let id = entry.get("id")?.as_u64()?;
            let what = ["kind", "name"]
                .iter()
                .find_map(|key| entry.get(key)?.as_str());
            Some((id, what.unwrap_or_default().to_string()))
        })
        .collect()
}

/// The first few places two saved games differ, as paths into the save.
fn differences(one: &Value, other: &Value, path: &str, out: &mut Vec<(String, String)>) {
    if out.len() >= 4 || one == other {
        return;
    }
    match (one, other) {
        (Value::Object(one), Value::Object(other)) => {
            let names: BTreeSet<&String> = one.keys().chain(other.keys()).collect();
            for name in names {
                let absent = Value::Null;
                differences(
                    one.get(name).unwrap_or(&absent),
                    other.get(name).unwrap_or(&absent),
                    &format!("{path}.{name}"),
                    out,
                );
            }
        }
        (Value::Array(one), Value::Array(other)) if one.len() == other.len() => {
            for (index, (one, other)) in one.iter().zip(other).enumerate() {
                differences(one, other, &format!("{path}[{index}]"), out);
            }
        }
        (Value::Array(one), Value::Array(other)) if ids(one).is_some() && ids(other).is_some() => {
            let (one, other) = (ids(one).unwrap(), ids(other).unwrap());
            let only = |these: &BTreeMap<u64, String>, those: &BTreeMap<u64, String>| {
                let alone = these.iter().filter(|(id, _)| !those.contains_key(id));
                let named = alone.map(|(id, what)| format!("{id} {what}"));
                named.take(4).collect::<Vec<_>>().join(", ")
            };
            out.push((
                path.to_string(),
                format!(
                    "{path}: only one has [{}], only the other [{}]",
                    only(&one, &other),
                    only(&other, &one)
                ),
            ));
        }
        _ => {
            let short = |value: &Value| value.to_string().chars().take(90).collect::<String>();
            out.push((
                path.to_string(),
                format!("{path}: {} against {}", short(one), short(other)),
            ));
        }
    }
}

/// Pass once per active seat. EndTurn skips eliminated players, so counting
/// roster entries here could play several rounds on a late board.
fn a_round(g: &mut Game) {
    let mut passed = vec![false; g.players.len()];
    while g.winner.is_none() && !passed[g.current] {
        let pid = g.current;
        passed[pid] = true;
        if g.apply(pid, &Action::EndTurn).is_err() {
            return;
        }
    }
}

/// Rotate the check among seats. When the chosen player is out, take the
/// first remaining opportunity, once even if that player fell after its turn.
pub(super) fn save_due(g: &Game, last_check: Option<u32>) -> bool {
    let turn = g.turn as usize;
    if !turn.is_multiple_of(SAVE_CHECK_TURNS) || last_check == Some(g.turn) {
        return false;
    }
    let chosen = turn / SAVE_CHECK_TURNS % g.players.len();
    g.current == chosen || !g.players[chosen].alive
}

/// Saves the game, loads it, and holds the two against each other.
pub(super) fn audit_save(g: &Game, pid: usize, found: &mut Findings) {
    let Ok(saved) = serde_json::to_string(g) else {
        found.violation("a game that cannot be saved", format!("t{}", g.turn));
        return;
    };
    let mut loaded: Game = match serde_json::from_str(&saved) {
        Ok(loaded) => loaded,
        Err(reason) => {
            found.violation(
                "a save that cannot be loaded",
                format!("t{} {reason}", g.turn),
            );
            return;
        }
    };
    let mut report = |what: &str, one: &Value, other: &Value| {
        let mut places = Vec::new();
        differences(one, other, "", &mut places);
        for (path, detail) in places {
            found.violation(
                format!("{what}: {}", without_numbers(&path)),
                format!("t{} {detail}", g.turn),
            );
        }
    };
    let value = |g: &Game| serde_json::to_value(g).unwrap_or_default();
    report("a loaded game differs", &value(g), &value(&loaded));
    let offers = |g: &Game| serde_json::to_value(g.legal_actions(pid)).unwrap_or_default();
    report(
        "a loaded game offers something else",
        &offers(g),
        &offers(&loaded),
    );
    let mut played = g.clone();
    a_round(&mut played);
    a_round(&mut loaded);
    report(
        "a loaded game plays on differently",
        &value(&played),
        &value(&loaded),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_eliminated_player_does_not_cost_the_round_its_save_check() {
        let mut g = Game::new_full(3, 32, 20, 75045, 250, 0, false);
        g.turn = SAVE_CHECK_TURNS as u32;
        g.current = 0;
        assert!(!save_due(&g, None));
        g.current = 1;
        assert!(save_due(&g, None));
        g.current = 0;
        g.players[1].alive = false;
        assert!(save_due(&g, None));
        g.current = 2;
        assert!(!save_due(&g, Some(g.turn)));
        let previous = g.turn;
        g.turn += 1;
        assert!(!save_due(&g, Some(previous)));
        g.turn = 2 * SAVE_CHECK_TURNS as u32;
        assert!(save_due(&g, Some(previous)));
    }

    #[test]
    fn a_save_probe_ends_before_any_survivor_plays_twice() {
        let mut g = Game::new_full(3, 32, 20, 75051, 250, 0, false);
        g.players[1].alive = false;
        let start = (g.turn, g.current);
        a_round(&mut g);
        assert_eq!((g.turn, g.current), (start.0 + 1, start.1));
    }
}
