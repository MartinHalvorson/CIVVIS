//! A unit entering a zone can keep movement for an attack. Firaxis
//! exports the point, but no flag saying it cannot pay for a second walk.
//! Restore the same constraint a simulated step sets, only with a fully witnessed
//! walk and the same visible source of control before and after arrival.

use super::*;
use civvis::game::{Game, Unit};
use civvis::hex::offset_to_axial as at;
use civvis::mirror::StateUnit;
use serde_json::Value;
use std::collections::BTreeMap;

#[path = "zone_stops/faith.rs"]
mod faith;

/// One MOVE_TO with no tail, not an advance after combat or part of a
/// longer order sequence. Callbacks must cover the entire change of position.
fn candidates<'a>(
    previous: &PendingOrders,
    now: &'a StateSnapshot,
    held: &BTreeMap<i64, Source>,
) -> BTreeMap<i64, (Proof, &'a StateUnit)> {
    let mut orders = BTreeMap::new();
    for order in previous.orders.iter().filter(|o| o.kind == "unit") {
        if let Some(id) = order.subject {
            orders
                .entry(id)
                .and_modify(|e| *e = None)
                .or_insert(Some(order));
        }
    }
    let old: BTreeMap<_, _> = previous.before.units.iter().map(|u| (u.id, u)).collect();
    let mut proofs = BTreeMap::new();
    for here in &now.units {
        let id = here.id;
        let Some(was) = old.get(&id) else { continue };
        if here.moves <= 0.0
            || here.attacks_remaining != Some(1)
            || was.attacks_remaining != here.attacks_remaining
            || !same_land_unit(was, here)
            || (faith::fighter(here) && (was.religion != here.religion || was.hp != here.hp))
        {
            continue;
        }
        let from = (was.x, was.y);
        let to = (here.x, here.y);
        let proof = match orders.get(&id) {
            Some(Some(order))
                if order.verb.as_deref() == Some("MOVE_TO")
                    && order.pos == Some(to)
                    && (offset_distance(from, to) == 1 || (from != to && faith::fighter(here)))
                    && was.moves > here.moves
                    // An Apostle can open the turn with yesterday's stalled
                    // destination. Only the complete witnessed path to
                    // this turn's order and an empty queue can supersede it.
                    && (was.queued_dest.is_none_or(|dest| dest == to)
                        || (previous.frame == 0
                            && faith::fighter(here)
                            && matches!(was.activity.as_deref(), Some("awake" | "operation"))))
                    && here.activity.as_deref() == Some("awake")
                    && here.queued_dest.is_none() =>
            {
                Proof::Expected(ObservedHostMove {
                    turn: now.turn,
                    unit: id,
                    from,
                    to,
                })
            }
            // An uninterrupted stop survives further replans until turn
            // rollover, provided its original controller remains visible.
            None if previous.frame > 0 && from == to && was.moves == here.moves => {
                let Some(&source) = held.get(&id) else {
                    continue;
                };
                Proof::Held(source)
            }
            _ => continue,
        };
        proofs.insert(id, (proof, here));
    }
    proofs
}

fn same_land_unit(a: &StateUnit, b: &StateUnit) -> bool {
    a.id >= 0
        && a.id == b.id
        && a.hp > 0.0
        && b.hp > 0.0
        && a.formation_count == b.formation_count
        && a.kind == b.kind
        && a.embarked == Some(false)
        && b.embarked == Some(false)
        && a.promotions.is_some()
        && a.promotions == b.promotions
}

fn exact_land_unit(game: &Game, u: &Unit, seen: &StateUnit, owner: usize) -> bool {
    let spec = &game.rules.units[u.kind];
    u.owner == owner
        && u.pos == at(seen.x, seen.y)
        && seen
            .kind
            .strip_prefix("UNIT_")
            .is_some_and(|name| u.kind.as_str().eq_ignore_ascii_case(name))
        && spec.domain.as_deref().is_none_or(|d| d == "land")
        && game.host_unit_facts.get(&u.id).and_then(|f| f.civ6_id) == Some(seen.id)
}

fn can_still_attack(game: &Game, unit: &Unit, here: &StateUnit) -> bool {
    match game.rules.units[unit.kind].class.as_str() {
        "military" => true,
        "religious" => faith::fighter(here) && unit.religion.is_some(),
        _ => false,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    City(usize, i64),
    Soldier(usize, i64),
    Religious(usize, i64),
}

#[derive(Clone, Default)]
pub(super) struct Stops(BTreeMap<i64, Source>);

/// Foreign unit ids are local to the owner. A remembered city is not
/// enough: cityRangedStrength in CivvisControlAgent checks current sight.
fn controller(
    board: &LiveMirror,
    snapshot: &Snapshot,
    before: &StateSnapshot,
    now: &StateSnapshot,
    uid: u32,
) -> Option<Source> {
    let game = &board.game;
    let unit = &game.units[&uid];
    let pos = unit.pos;
    if unit.zoc_stopped || unit.moves_left <= 0.0 || game.unit_ignores_zoc(uid) {
        return None;
    }
    let religious = game.rules.units[unit.kind].class == "religious";
    let hostile = game.in_enemy_zoc(0, pos);
    if !religious && !hostile {
        return None;
    }
    let owners = mirror::host_major_seat_map(now, mirror::modeled_major_player_count(game));
    let adjacent = |x, y| {
        let p = at(x, y);
        civvis::hex::distance(pos, p) == 1
            && snapshot
                .plot((x, y))
                .is_some_and(|plot| plot.vis && !plot.w)
            && !game.map.has_river_edge(p, pos)
            && !game.map.has_river_edge(pos, p)
    };
    now.rivals.iter().find_map(|r| {
        if !religious && !r.at_war {
            return None;
        }
        let owner = *owners.get(&r.player)?;
        let old = before
            .rivals
            .iter()
            .find(|o| o.player == r.player && o.at_war == r.at_war && o.civ == r.civ)?;
        if owner == 0 {
            return None;
        }
        if religious {
            if let Some(source) = faith::controller(game, unit, owner, old, r, adjacent) {
                return Some(source);
            }
        }
        if !hostile || !r.at_war || !game.is_at_war(0, owner) {
            return None;
        }
        if let Some(city) = r.cities.iter().find(|c| {
            c.id >= 0
                && c.ranged_strength.is_some()
                && adjacent(c.x, c.y)
                && old.cities.iter().any(|o| {
                    o.id == c.id && (o.x, o.y) == (c.x, c.y) && o.ranged_strength.is_some()
                })
                && game
                    .city_at(at(c.x, c.y))
                    .is_some_and(|id| game.cities[&id].owner == owner)
        }) {
            return Some(Source::City(r.player, city.id));
        }
        // A soldier alone does not pin an Apostle. In one game ten
        // further walks beside hostile troops actually crossed a tile.
        if religious {
            return None;
        }
        r.units
            .iter()
            .find(|enemy| {
                adjacent(enemy.x, enemy.y)
                    && old
                        .units
                        .iter()
                        .any(|o| (o.x, o.y) == (enemy.x, enemy.y) && same_land_unit(o, enemy))
                    && game.units_at(at(enemy.x, enemy.y)).iter().any(|id| {
                        let u = &game.units[id];
                        exact_land_unit(game, u, enemy, owner)
                            && game.rules.units[u.kind].class == "military"
                            && game.exerts_zoc(u)
                    })
            })
            .map(|enemy| Source::Soldier(r.player, enemy.id))
    })
}

enum Proof {
    Expected(ObservedHostMove),
    Arrived,
    Held(Source),
}

/// Civ VI can report several edges for a single MOVE_TO. On turn 185
/// an Apostle walked (26,22) through (25,22) to (24,22) beside an enemy
/// city. A further walk stalled, along with two Apostles waiting behind it.
/// Accept intermediate steps only for religious fighters, on known land,
/// each one strictly closer to the ordered destination.
fn confirmed_step(
    expected: &ObservedHostMove,
    here: &StateUnit,
    ev: &Value,
    snapshot: &Snapshot,
) -> Option<Proof> {
    let edge = observed_host_move(ev)?;
    if edge.from != expected.from
        || edge.unit != expected.unit
        || edge.turn != expected.turn
        || ev["state_change"] != false
        || !ev["locally_visible"].is_boolean()
        || ev["unit_kind"] != here.kind
    {
        return None;
    }
    if edge.to == expected.to {
        return (offset_distance(edge.from, edge.to) == 1).then_some(Proof::Arrived);
    }
    if !faith::fighter(here)
        || snapshot.plot(edge.to).is_none_or(|plot| plot.w)
        || offset_distance(edge.from, edge.to) != 1
        || offset_distance(edge.to, expected.to) >= offset_distance(edge.from, expected.to)
    {
        return None;
    }
    Some(Proof::Expected(ObservedHostMove {
        from: edge.to,
        ..*expected
    }))
}

/// Check callbacks between the two latest boards once for the whole army.
/// CivvisLedger.onUnitMoved filters on the acting seat even when
/// locally_visible is false (an offscreen Solo computer).
fn check_receipts(
    raw: &str,
    now: &StateSnapshot,
    snapshot: &Snapshot,
    proofs: &mut BTreeMap<i64, (Proof, &StateUnit)>,
) -> Option<()> {
    let states = mirror::line_ranges_containing(raw, "\"state\"");
    let [.., (start, lo), (hi, _)] = states.as_slice() else {
        return None;
    };
    let seat = mirror::line_ranges_containing(raw, "\"seat\"")
        .into_iter()
        .rev()
        .filter(|(left, _)| left < start)
        .filter_map(|(a, b)| serde_json::from_str::<Value>(&raw[a..b]).ok())
        .find(|v| v["kind"] == "seat")?;
    let run = seat["run"].as_str().filter(|s| !s.is_empty())?;
    if seat["ctx"] != "agent" || seat["local_player"] != now.seat.local_player {
        return None;
    }
    // The rows of the map are long, and `memmem` has a form for Lua.
    let witnesses = ["unit", "seat", "order_refused", "combat"].map(|name| format!("\"{name}\""));
    let witnesses = witnesses.each_ref().map(memchr::memmem::Finder::new);
    let tells = |line: &&str| {
        witnesses
            .iter()
            .any(|name| name.find(line.as_bytes()).is_some())
    };
    for line in raw[*lo..*hi].lines().filter(tells) {
        let ev: Value = serde_json::from_str(line).ok()?;
        let id = match ev["kind"].as_str()? {
            "seat" => return None,
            "host_move" | "unit_lost" | "strike" | "move_noop" | "move_refused"
            | "order_refused" | "move_capped" => {
                ev["unit"].as_i64().or_else(|| ev["subject"].as_i64())
            }
            "combat" => ev["attacker"]["id"].as_i64(),
            _ => continue,
        };
        let Some(id) = id else { continue };
        let Some((proof, here)) = proofs.get_mut(&id) else {
            continue;
        };
        if ev["ctx"] != "agent" || ev["run"] != run || ev["turn"] != now.turn {
            return None;
        }
        let next = match proof {
            Proof::Expected(step) => confirmed_step(step, here, &ev, snapshot),
            // A path the host queued but never walked is not a new step.
            // It can neither prove a stop nor undo one we already witnessed.
            Proof::Held(_) if ev["kind"] == "move_noop" => continue,
            _ => None,
        };
        if let Some(next) = next {
            *proof = next;
        } else {
            proofs.remove(&id);
        }
    }
    Some(())
}

impl Stops {
    pub(super) fn observe(
        &mut self,
        board: &mut LiveMirror,
        snapshot: &Snapshot,
        previous: Option<&PendingOrders>,
        now: &StateSnapshot,
        events: &Path,
    ) {
        let Some(previous) = previous.filter(|_| {
            now.frame > 0 && (now.rivals.iter().any(|r| r.at_war) || faith::possible(now))
        }) else {
            self.0.clear();
            return;
        };
        let Ok(raw) = mirror::read_events(events) else {
            self.0.clear();
            return;
        };
        self.restore(board, snapshot, previous, now, &raw);
    }

    fn restore(
        &mut self,
        board: &mut LiveMirror,
        snapshot: &Snapshot,
        previous: &PendingOrders,
        now: &StateSnapshot,
        raw: &str,
    ) {
        let held = std::mem::take(&mut self.0);
        let before = &previous.before;
        if now.seat.local_player < 0
            || now.seat.players < 2
            || !before.seat.moves_at_turn_start
            || !before.seat.replan_frames
            || previous.turn != now.turn
            || before.turn != previous.turn
            || before.frame != previous.frame
            || previous.frame.checked_add(1) != Some(now.frame)
            || !host_move_postconditions::same_seat(&before.seat, &now.seat)
            || !now.seat.moves_at_turn_start
            || !now.seat.replan_frames
        {
            return;
        }
        let mut proofs = candidates(previous, now, &held);
        // A receipt can prove a walk but cannot put an enemy beside it.
        // Find the units the two boards could stop before reading the log.
        let mut possible = Vec::new();
        for (&id, (proof, here)) in &proofs {
            let Some(&uid) = board.uid_of.get(&id) else {
                continue;
            };
            let Some(unit) = board.game.units.get(&uid) else {
                continue;
            };
            if !snapshot
                .plot((here.x, here.y))
                .is_some_and(|p| p.vis && !p.w)
                || !exact_land_unit(&board.game, unit, here, 0)
                || !can_still_attack(&board.game, unit, here)
            {
                continue;
            }
            let Some(source) = controller(board, snapshot, before, now, uid) else {
                continue;
            };
            if matches!(proof, Proof::Held(old) if *old != source) {
                continue;
            }
            possible.push((id, uid, source));
        }
        // Check the whole group. A callback from a different run for a
        // unit outside the zone still invalidates the other receipts.
        if possible.is_empty() || check_receipts(raw, now, snapshot, &mut proofs).is_none() {
            return;
        }
        for (id, uid, source) in possible {
            if !matches!(proofs.get(&id), Some((Proof::Arrived | Proof::Held(_), _))) {
                continue;
            }
            board.game.units.get_mut(&uid).unwrap().zoc_stopped = true;
            self.0.insert(id, source);
        }
    }
}

#[cfg(test)]
#[path = "zone_stops/tests.rs"]
mod tests;
