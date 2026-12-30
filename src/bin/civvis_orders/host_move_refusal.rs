//! Attribute native movement failure evidence to the submitted leg, not the unit-turn.

use super::{IssuedOrder, OrderCheck, Verdict};
use civvis::Pos;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct Key {
    pub(super) turn: u32,
    pub(super) frame: u32,
    pub(super) unit: i64,
    pub(super) to: Pos,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Feedback {
    NoopNoPath,
    NoPath,
    Impassable,
}

pub(super) type Readbacks = BTreeMap<Key, Feedback>;

pub(super) fn collect(out: &mut Readbacks, turn: u32, frame: u32, checks: &[OrderCheck]) {
    for check in checks {
        if check.order.kind != "unit" || check.order.verb.as_deref() != Some("MOVE_TO") {
            continue;
        }
        let (Some(unit), Some(to), Verdict::Failed(reason)) =
            (check.order.subject, check.order.pos, &check.verdict)
        else {
            continue;
        };
        let feedback = match reason.as_str() {
            "host_noop_no_path" => Feedback::NoopNoPath,
            "host_refused_no_path" | "host_noop_capped_no_path" => Feedback::NoPath,
            "host_refused_impassable" => Feedback::Impassable,
            _ => continue,
        };
        out.insert(
            Key {
                turn,
                frame,
                unit,
                to,
            },
            feedback,
        );
    }
}

pub(super) fn unique_target(order: &IssuedOrder, same_turn_orders: &[IssuedOrder]) -> bool {
    order.verb.as_deref() == Some("MOVE_TO")
        && same_turn_orders
            .iter()
            .filter(|other| {
                other.kind == "unit"
                    && other.verb.as_deref() == Some("MOVE_TO")
                    && other.subject == order.subject
                    && other.pos == order.pos
            })
            .nth(1)
            .is_none()
}

fn i32_value(v: &Value) -> Option<i32> {
    v.as_i64()?.try_into().ok()
}

fn point(v: &Value) -> Option<Pos> {
    let values = v.as_array()?;
    if values.len() != 2 {
        return None;
    }
    Some((i32_value(&values[0])?, i32_value(&values[1])?))
}

fn xy(v: &Value, x: &str, y: &str) -> Option<Pos> {
    Some((i32_value(&v[x])?, i32_value(&v[y])?))
}

/// Only a stamped refusal identifies the original leg after reach caps
/// and queue delays. The caller has already matched the unit and turn.
fn issued_leg(refusal: &Value, frame: u32, to: Pos) -> bool {
    refusal["verb"] == "MOVE_TO"
        && refusal["after_fallback"].as_bool() != Some(true)
        && refusal["issued_frame"].as_u64() == Some(u64::from(frame))
        && point(&refusal["issued_want"]) == Some(to)
        && refusal["frame"]
            .as_u64()
            .is_some_and(|f| f >= u64::from(frame))
}

pub(super) fn no_path_from(refusal: &Value, frame: u32, from: Pos, to: Pos) -> bool {
    refusal["why"] == "move_no_path"
        && point(&refusal["at"]) == Some(from)
        && issued_leg(refusal, frame, to)
}

pub(super) fn would_declare_war(refusal: &Value, frame: u32, to: Pos) -> bool {
    issued_leg(refusal, frame, to)
        && refusal["why"]
            .as_str()
            .and_then(|why| why.strip_prefix("would_declare_war:"))
            .is_some_and(|players| players.split(',').all(|id| id.parse::<u32>().is_ok()))
}

pub(super) fn reason(
    evidence: &[Value],
    key: Key,
    from: Pos,
    unique_target: bool,
) -> Option<String> {
    let matches = |event: &&Value, kind: &str| {
        if event["kind"] != kind
            || event["turn"].as_u64() != Some(u64::from(key.turn))
            || event["unit"].as_i64() != Some(key.unit)
            || (event.get("verb").is_some() && event["verb"] != "MOVE_TO")
            || event["after_fallback"].as_bool() == Some(true)
        {
            return false;
        }
        if event.get("issued_frame").is_some() || event.get("issued_want").is_some() {
            // The native queue stamps this before reach-capping. Never use
            // execution frame or a shortened/fallback plot in its place.
            return event["issued_frame"].as_u64() == Some(u64::from(key.frame))
                && point(&event["issued_want"]) == Some(key.to);
        }
        match kind {
            // Older no-op/operation rows had no frame, but do have both ends
            // of the attempted leg. Only use them for a unique matching order.
            "move_noop" => {
                unique_target
                    && point(&event["from"]) == Some(from)
                    && point(&event["want"]) == Some(key.to)
            }
            "move_refused" => {
                unique_target
                    && xy(event, "from_x", "from_y") == Some(from)
                    && xy(event, "x", "y") == Some(key.to)
            }
            "order_refused" => {
                event["frame"].as_u64() == Some(u64::from(key.frame))
                    && xy(event, "x", "y") == Some(key.to)
            }
            _ => false,
        }
    };
    if let Some(noop) = evidence.iter().find(|event| matches(event, "move_noop")) {
        let why = noop["why"]
            .as_str()
            .filter(|why| !why.is_empty())
            .unwrap_or("unknown");
        let shortened = point(&noop["want"]) != Some(key.to);
        return Some(if shortened {
            format!("host_noop_capped_{why}")
        } else {
            format!("host_noop_{why}")
        });
    }
    if evidence.iter().any(|event| {
        matches(&event, "order_refused")
            && event["verb"] == "MOVE_TO"
            && event["why"] == "move_no_path"
    }) {
        return Some("host_refused_no_path".to_string());
    }
    let event = evidence
        .iter()
        .find(|event| matches(event, "move_refused"))?;
    Some(
        if event["dest_impassable"].as_bool() == Some(true) {
            if xy(event, "x", "y") == Some(key.to) {
                "host_refused_impassable"
            } else {
                "host_refused_capped_impassable"
            }
        } else if event["dest_water"].as_bool() == Some(true) {
            "host_refused_water"
        } else {
            "host_refused_move"
        }
        .to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_legacy_noop_needs_a_unique_endpoint_but_an_issued_frame_resolves_it() {
        let key = Key {
            turn: 42,
            frame: 1,
            unit: 7,
            to: (8, 9),
        };
        let from = (7, 9);
        let mut row = serde_json::json!({
            "kind":"move_noop","turn":42,"unit":7,"from":[7,9],"want":[8,9],"why":"no_path"
        });
        assert_eq!(reason(&[row.clone()], key, from, false), None);
        assert_eq!(
            reason(&[row.clone()], key, from, true).as_deref(),
            Some("host_noop_no_path")
        );
        row["issued_frame"] = serde_json::json!(1);
        // Partial metadata is not a licence to fall back to guessing.
        assert_eq!(reason(&[row.clone()], key, from, true), None);
        row["issued_want"] = serde_json::json!([8, 9]);
        assert_eq!(
            reason(&[row.clone()], key, from, false).as_deref(),
            Some("host_noop_no_path")
        );
        row["after_fallback"] = serde_json::json!(true);
        assert_eq!(reason(&[row], key, from, true), None);
    }
}
