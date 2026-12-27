//! The host can cancel a queued city assault before the walk finishes.
//! At Bogotá on turn 87 the Courser arrived with two moves and an attack
//! after `CivvisQueue.refuseRest` had already discarded the ATTACK. The
//! planner chose the same blow again but the first frame had spent its key.

use super::*;
use mirror::StateSnapshot;

type Plot = (i32, i32);

fn enemy_city(state: &StateSnapshot, at: Plot) -> Option<(usize, i64)> {
    state.rivals.iter().filter(|r| r.at_war).find_map(|r| {
        let city = r.cities.iter().find(|c| (c.x, c.y) == at)?;
        Some((r.player, city.id))
    })
}

/// The receipt names the unit and walk, not the strike plot. Accept only
/// the unambiguous two-row queue and the same enemy city on both boards.
fn arrived(
    previous: &PendingOrders,
    now: &StateSnapshot,
    (unit, target): StrikeKey,
) -> Option<(Plot, Plot)> {
    let mut sequence = previous
        .orders
        .iter()
        .filter(|o| o.kind == "unit" && o.subject == Some(unit));
    let walk = sequence.next()?;
    let attack = sequence.next()?;
    let want = walk.pos?;
    if sequence.next().is_some()
        || walk.verb.as_deref() != Some("MOVE_TO")
        || attack.verb.as_deref() != Some("ATTACK")
        || attack.pos != Some(target)
        || offset_distance(want, target) != 1
    {
        return None;
    }
    let was = own_unit(&previous.before, unit)?;
    let origin = (was.x, was.y);
    let here = own_unit(now, unit)?;
    (origin != want
        && (here.x, here.y) == want
        && here.kind == was.kind
        && here.activity.as_deref() == Some("awake")
        && here.queued_dest.is_none()
        && here.moves > 0.0
        && here.attacks_remaining == Some(1)
        && enemy_city(now, target)? == enemy_city(&previous.before, target)?)
    .then_some((origin, want))
}

/// `CivvisControlAgent.lua` emits this immediately before refusing the
/// remaining queue. A move_noop, late arrival or lack of damage alone
/// proves nothing. Bound the receipt to the two consecutive host boards.
fn discarded(raw: &str, turn: u32, unit: i64, origin: Plot, want: Plot) -> bool {
    let boards = mirror::line_ranges_containing(raw, "\"state\"");
    let [.., (_, lo), (hi, _)] = boards.as_slice() else {
        return false;
    };
    let mut found = false;
    for line in raw[*lo..*hi].lines().filter(|line| {
        line.contains("\"queue_follow_up_unlanded\"")
            || line.contains("\"strike\"")
            || line.contains("\"combat\"")
    }) {
        let Ok(event) = serde_json::from_str::<serde_json::Value>(line) else {
            return false;
        };
        if event["turn"] != turn {
            continue;
        }
        match event["kind"].as_str() {
            Some("strike") if event["unit"] == unit => return false,
            Some("combat") if event["attacker"]["id"] == unit => return false,
            Some("queue_follow_up_unlanded") if event["unit"] == unit => {
                if found
                    || event["next_verb"] != "ATTACK"
                    || event["origin"] != serde_json::json!(origin)
                    || event["want"] != serde_json::json!(want)
                {
                    return false;
                }
                found = true;
            }
            _ => {}
        }
    }
    found
}

impl Attacks {
    /// Permit the planner to choose again. Never generate a strike here.
    pub(crate) fn release_discarded(
        &mut self,
        previous: &mut PendingOrders,
        now: &StateSnapshot,
        events: &Path,
    ) {
        if self.turn != Some(now.turn)
            || previous.turn != now.turn
            || previous.frame.checked_add(1) != Some(now.frame)
            || previous.before.seat.local_player != now.seat.local_player
        {
            return;
        }
        self.sent.retain(|&key, &mut frame| {
            if frame != previous.frame {
                return true;
            }
            let Some((origin, want)) = arrived(previous, now, key) else {
                return true;
            };
            let (unit, target) = key;
            let Ok(raw) = mirror::read_events(events) else {
                return true;
            };
            if !discarded(&raw, now.turn, unit, origin, want) {
                return true;
            }
            // Combat proves an attacker and plot for the whole turn. Keep
            // the walk but do not credit a later fight to the canceled tail.
            previous.orders.retain(|o| {
                !(o.kind == "unit"
                    && o.subject == Some(unit)
                    && o.verb.as_deref() == Some("ATTACK")
                    && o.pos == Some(target))
            });
            false
        });
    }
}
