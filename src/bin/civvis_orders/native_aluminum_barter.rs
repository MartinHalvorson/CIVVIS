//! Retry one native Aluminum purchase in Gold after the host declines its
//! exact barter before submission. The host still prices and validates it.

use super::{Order, GUN_RESOURCE_BUY_CEILING_MAX, GUN_RESOURCE_BUY_CEILING_MIN};
use civvis::mirror::StateSnapshot;
use std::collections::BTreeMap;
use std::io::{BufRead, Seek, SeekFrom};
use std::path::Path;

const SHORT_MEMORY: u32 = 5;
const MIN_DEFENCE_RESERVE: i64 = 120;

pub(super) fn native_duel(state: &StateSnapshot) -> bool {
    state.seat.players == 2
        && state.seat.speed == "GAMESPEED_ONLINE"
        && state.seat.victories.as_ref().is_some_and(|v| {
            v.conquest == Some(true)
                && v.score == Some(true)
                && v.technology == Some(false)
                && v.culture == Some(false)
                && v.religious == Some(false)
                && v.diplomatic == Some(false)
        })
}

#[derive(Clone, Default)]
pub(super) struct AluminumBarterHistory {
    pub(super) offset: u64,
    // One captured session only. Retain the turn as a key so a one-turn
    // replay over a finished log cannot use the host's future responses.
    rejected: BTreeMap<u32, Vec<(i64, String)>>,
}

impl AluminumBarterHistory {
    pub(super) fn refresh(&mut self, events: &Path) {
        #[cfg(target_arch = "wasm32")]
        if super::host_log::indexed_events(
            self,
            events,
            &["barter_short"],
            |ledger| &mut ledger.offset,
            Self::read,
        ) {
            return;
        }
        let Ok((mut file, length)) = super::host_log::open_events(events) else {
            return;
        };
        if length.is_some_and(|size| size < self.offset) {
            *self = Self::default();
        }
        if file.seek(SeekFrom::Start(self.offset)).is_err() {
            return;
        }
        let mut reader = std::io::BufReader::new(file);
        let mut line = Vec::new();
        loop {
            line.clear();
            let Ok(read) = reader.read_until(b'\n', &mut line) else {
                return;
            };
            if read == 0 || line.last() != Some(&b'\n') {
                return;
            }
            self.offset += read as u64;
            self.read(&line);
        }
    }

    fn read(&mut self, line: &[u8]) {
        if !line.windows(12).any(|w| w == b"barter_short") {
            return;
        }
        let Ok(row) = serde_json::from_slice::<serde_json::Value>(line) else {
            return;
        };
        let text = |key: &str| row.get(key).and_then(serde_json::Value::as_str);
        if text("kind") != Some("deal_offer")
            || text("direction") != Some("buy")
            || text("reason") != Some("barter_short")
            || row.get("submitted").and_then(serde_json::Value::as_bool) != Some(false)
        {
            return;
        }
        let (Some(turn), Some(target), Some(verb)) = (
            row.get("turn")
                .and_then(serde_json::Value::as_u64)
                .and_then(|t| u32::try_from(t).ok()),
            row.get("target").and_then(serde_json::Value::as_i64),
            text("verb"),
        ) else {
            return;
        };
        if aluminum_lot(verb).is_some() {
            self.rejected
                .entry(turn)
                .or_default()
                .push((target, verb.to_string()));
        }
    }

    /// Use the already-approved quantity and seller. Never spend expected
    /// income, loosen the price, remove a currently usable offer, or assume
    /// a treasury or host refusal that the snapshot did not carry.
    pub(super) fn retry(
        &self,
        state: &StateSnapshot,
        order: &mut Order,
        upkeep_floor: f64,
        worth: impl FnOnce(u32) -> f64,
    ) -> bool {
        if !native_duel(state) || state.frame != 0 || order.kind != "buy" {
            return false;
        }
        let (Some(target), Some(verb)) = (order.subject, order.verb.as_deref()) else {
            return false;
        };
        let Some((lot, amount)) = aluminum_lot(verb) else {
            return false;
        };
        if !self
            .rejected
            .range(state.turn.saturating_sub(SHORT_MEMORY)..state.turn)
            .any(|(_, entries)| {
                entries
                    .iter()
                    .any(|(who, item)| *who == target && item == verb)
            })
        {
            return false;
        }
        let price = worth(amount);
        if !(upkeep_floor.is_finite() && price.is_finite() && price > 0.0) {
            return false;
        }
        let reserve = (upkeep_floor.ceil() as i64).max(MIN_DEFENCE_RESERVE);
        let cash = state.gold.saturating_sub(reserve).max(0);
        let ceiling = cash
            .min(i64::from(GUN_RESOURCE_BUY_CEILING_MAX))
            .min(price.ceil() as i64);
        if ceiling < i64::from(GUN_RESOURCE_BUY_CEILING_MIN) {
            return false;
        }
        order.verb = Some(lot.to_string());
        order.pos = Some((ceiling as i32, 0));
        true
    }
}

fn aluminum_lot(verb: &str) -> Option<(&str, u32)> {
    let (lot, barter) = verb.split_once(';')?;
    let amount = lot.strip_prefix("RESOURCE_ALUMINUM=")?.parse().ok()?;
    (amount > 0 && !barter.is_empty()).then_some((lot, amount))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASK: &str =
        "RESOURCE_ALUMINUM=6;RESOURCE_HONEY=1,RESOURCE_SILK=1,RESOURCE_WINE=1,RESOURCE_COAL=3";

    fn test_order() -> Order {
        Order {
            kind: "buy",
            subject: Some(1),
            verb: Some(ASK.to_string()),
            pos: Some((0, 0)),
        }
    }

    fn state(turn: u32, gold: i64) -> StateSnapshot {
        StateSnapshot {
            turn,
            gold,
            seat: serde_json::from_value(serde_json::json!({
                "local_player":0,"players":2,"speed":"GAMESPEED_ONLINE","victories":{
                "conquest":true,"score":true,"technology":false,"culture":false,
                "religious":false,"diplomatic":false,
                },
            }))
            .unwrap(),
            ..StateSnapshot::default()
        }
    }

    fn heard() -> AluminumBarterHistory {
        let mut ledger = AluminumBarterHistory::default();
        ledger.read(
            format!(r#"{{"turn":176,"kind":"deal_offer","direction":"buy","submitted":false,"reason":"barter_short","target":1,"verb":"{ASK}"}}"#).as_bytes(),
        );
        ledger
    }

    #[test]
    fn next_exact_german_ask_keeps_seller_and_quantity_but_uses_reserved_cash() {
        let mut order = test_order();
        assert!(
            heard().retry(&state(179, 303), &mut order, 160.0, |amount| {
                assert_eq!(amount, 6);
                200.0
            })
        );
        assert_eq!(order.subject, Some(1));
        assert_eq!(order.verb.as_deref(), Some("RESOURCE_ALUMINUM=6"));
        assert_eq!(order.pos, Some((143, 0)));
    }

    #[test]
    fn future_old_low_gold_and_unlike_requests_leave_the_base_trade_unchanged() {
        for (turn, gold) in [(175, 303), (176, 303), (182, 303), (179, 120)] {
            let mut order = test_order();
            assert!(!heard().retry(&state(turn, gold), &mut order, 0.0, |_| 200.0));
            assert_eq!(order.verb.as_deref(), Some(ASK));
        }
        let mut order = test_order();
        order.subject = Some(3);
        assert!(!heard().retry(&state(179, 303), &mut order, 0.0, |_| 200.0));
        let mut order = test_order();
        order.verb = Some("RESOURCE_ALUMINUM=6;RESOURCE_HONEY=1".into());
        assert!(!heard().retry(&state(179, 303), &mut order, 0.0, |_| 200.0));
        let mut state = state(179, 303);
        state.seat.players = 6;
        assert!(!heard().retry(&state, &mut test_order(), 0.0, |_| 200.0));
    }
}
