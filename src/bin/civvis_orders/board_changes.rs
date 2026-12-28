//! What two boards of one game say by themselves: who stands where, who owns what, and
//! what changed between them.

use super::*;

pub(super) fn offset_distance(a: (i32, i32), b: (i32, i32)) -> i32 {
    civvis::hex::distance(
        civvis::hex::offset_to_axial(a.0, a.1),
        civvis::hex::offset_to_axial(b.0, b.1),
    )
}

pub(super) fn own_unit(
    state: &civvis::mirror::StateSnapshot,
    id: i64,
) -> Option<&civvis::mirror::StateUnit> {
    state.units.iter().find(|u| u.id == id)
}

pub(super) fn own_city(
    state: &civvis::mirror::StateSnapshot,
    id: i64,
) -> Option<&civvis::mirror::StateCity> {
    state.cities.iter().find(|c| c.id == id)
}

pub(super) fn own_city_at(
    state: &civvis::mirror::StateSnapshot,
    pos: (i32, i32),
) -> Option<&civvis::mirror::StateCity> {
    state.cities.iter().find(|c| (c.x, c.y) == pos)
}

/// Unit numbers are local to the owner. The host omits the owner on
/// nested rows. Only the separate hostile list carries it on each unit.
pub(super) fn foreign_units_by_owner(
    state: &civvis::mirror::StateSnapshot,
) -> impl Iterator<Item = (i64, &civvis::mirror::StateUnit)> {
    let rivals = state.rivals.iter().map(|r| (r.player, &r.units));
    let minors = state.minors.iter().map(|m| (m.player, &m.units));
    rivals
        .chain(minors)
        .flat_map(|(player, army)| army.iter().map(move |unit| (player as i64, unit)))
        .chain(state.hostiles.iter().map(|unit| (unit.player, unit)))
}

pub(super) fn foreign_units(
    state: &civvis::mirror::StateSnapshot,
) -> impl Iterator<Item = &civvis::mirror::StateUnit> {
    foreign_units_by_owner(state).map(|(_, unit)| unit)
}

pub(super) fn foreign_city_at(
    state: &civvis::mirror::StateSnapshot,
    pos: (i32, i32),
) -> Option<&civvis::mirror::StateCity> {
    state
        .rivals
        .iter()
        .flat_map(|r| r.cities.iter())
        .chain(state.minors.iter().flat_map(|m| m.cities.iter()))
        .find(|c| (c.x, c.y) == pos)
}

/// Who holds a foreign city on `pos`: the Firaxis player id of the rival or
/// city-state whose `cities[]` lists it.
pub(super) fn foreign_city_owner_at(
    state: &civvis::mirror::StateSnapshot,
    pos: (i32, i32),
) -> Option<i64> {
    let holds = |cities: &[civvis::mirror::StateCity]| cities.iter().any(|c| (c.x, c.y) == pos);
    state
        .rivals
        .iter()
        .find(|r| holds(&r.cities))
        .map(|r| r.player as i64)
        .or_else(|| {
            state
                .minors
                .iter()
                .find(|m| holds(&m.cities))
                .map(|m| m.player as i64)
        })
}

pub(super) fn at_war_with(state: &civvis::mirror::StateSnapshot, player: i64) -> Option<bool> {
    state
        .rivals
        .iter()
        .find(|r| r.player as i64 == player)
        .map(|r| r.at_war)
        .or_else(|| {
            state
                .minors
                .iter()
                .find(|m| m.player as i64 == player)
                .map(|m| m.at_war)
        })
}

/// The turn we denounced `player` as the host records it (`-1` for never):
/// `Some(None)` when the rival is in the frame but an older mod did not
/// export the field, `None` when the rival is not in the frame at all.
pub(super) fn our_denounce_turn_of(
    state: &civvis::mirror::StateSnapshot,
    player: i64,
) -> Option<Option<i64>> {
    state
        .rivals
        .iter()
        .find(|r| r.player as i64 == player)
        .map(|r| r.our_denounce_turn)
}

/// The captured city's disposition, judged by who holds the city on the next
/// frame. KEEP: still ours and the host no longer waits on a decision for it
/// (`captured_from` clear), else `not_kept`. RAZE: Civilization VI burns a
/// razed city down one citizen a turn and it stays ours while it burns, so
/// the next turn shows it gone or smaller; on a same-turn replan frame the
/// only trace is the decision consumed — the flag clear before any citizen
/// has left — which is accepted there and only there; else `not_razed`.
/// LIBERATE: not ours, and the founder the decision frame named
/// (`original_owner`) holds the plot, else `liberated_to_another` /
/// `not_liberated`. RESTORE is the same for whoever held the city before the
/// war, whom the order does not name.
pub(super) fn verify_city_disposition(
    order: &IssuedOrder,
    before: &civvis::mirror::StateSnapshot,
    after: &civvis::mirror::StateSnapshot,
) -> Verdict {
    let failed = |why: &str| Verdict::Failed(why.to_string());
    let Some(id) = order.subject else {
        return failed("no_subject");
    };
    let verb = order.verb.as_deref().unwrap_or("");
    let was = own_city(before, id);
    let plot = order.pos.or_else(|| was.map(|c| (c.x, c.y)));
    let now = own_city(after, id).or_else(|| plot.and_then(|p| own_city_at(after, p)));
    match verb {
        "KEEP" => match now {
            Some(city) if city.captured_from.is_none() => Verdict::Verified,
            Some(_) => failed("not_kept"),
            None => failed("city_gone"),
        },
        "RAZE" => match now {
            None => Verdict::Verified,
            Some(city) if was.is_some_and(|w| city.pop < w.pop) => Verdict::Verified,
            Some(city)
                if after.turn == before.turn
                    && city.captured_from.is_none()
                    && was.is_some_and(|w| w.captured_from.is_some()) =>
            {
                Verdict::Verified
            }
            Some(_) => failed("not_razed"),
        },
        "LIBERATE" | "RESTORE" => {
            let Some(plot) = plot else {
                return failed("no_plot");
            };
            if now.is_some() {
                return failed("not_liberated");
            }
            let founder = was
                .and_then(|w| w.original_owner)
                .filter(|_| verb == "LIBERATE");
            match foreign_city_owner_at(after, plot) {
                Some(owner) if founder.is_none_or(|f| f == owner) => Verdict::Verified,
                Some(_) => failed("liberated_to_another"),
                None => failed("not_liberated"),
            }
        }
        _ => Verdict::Failed(format!("unknown_city_verb_{verb}")),
    }
}

/// Whether this Great Person's own Great Works grew between the frames.
///
/// A Writer, Artist or Musician holds two or three works and no action
/// charge, so the host keeps the unit and its `charges` at 0 until the last
/// one. Reading charges alone failed 282 of 297 activations that had each
/// made a work (40 live games to 2026-12-17).
pub(super) fn great_work_made(
    person: Option<&civvis::mirror::StateUnit>,
    before: &civvis::mirror::StateSnapshot,
    after: &civvis::mirror::StateSnapshot,
) -> bool {
    let Some(individual) = person
        .and_then(|unit| unit.great_person.as_ref())
        .and_then(|person| person.individual.as_deref())
    else {
        return false;
    };
    let creator = format!("LOC_{individual}_NAME");
    let made = |frame: &civvis::mirror::StateSnapshot| {
        frame
            .cities
            .iter()
            .filter_map(|city| city.great_works.as_ref())
            .flatten()
            .filter(|work| work.creator == creator)
            .count()
    };
    made(after) > made(before)
}

/// Whether whatever stood on `pos` before the order is damaged, gone, or ours.
/// A launch leaves two marks the next frame can show: one device fewer in the
/// stockpile, and a hurt target. Either proves it. A device finished the same
/// turn can hide the first and an empty target hides the second, so a launch
/// fails only when neither shows.
pub(super) fn launch_landed(
    weapon: &str,
    before: &civvis::mirror::StateSnapshot,
    after: &civvis::mirror::StateSnapshot,
    target: Option<(i32, i32)>,
) -> bool {
    let held = |frame: &civvis::mirror::StateSnapshot| {
        let stats = &frame.public_stats;
        let count = if weapon == "WMD_THERMONUCLEAR_DEVICE" {
            stats.thermonuclear_devices
        } else {
            stats.nuclear_devices
        };
        count.filter(|held| *held >= 0)
    };
    let spent = matches!((held(before), held(after)), (Some(was), Some(now)) if now < was);
    spent || target.is_some_and(|pos| target_harmed(before, after, pos))
}

pub(super) fn target_harmed(
    before: &civvis::mirror::StateSnapshot,
    after: &civvis::mirror::StateSnapshot,
    pos: (i32, i32),
) -> bool {
    let unit_harmed = foreign_units_by_owner(before)
        .filter(|(_, unit)| (unit.x, unit.y) == pos)
        .any(|(owner, unit)| {
            foreign_units_by_owner(after)
                .find(|(player, now)| *player == owner && now.id == unit.id)
                .is_none_or(|(_, now)| now.hp < unit.hp)
        });
    if unit_harmed {
        return true;
    }
    match foreign_city_at(before, pos) {
        Some(was) => match foreign_city_at(after, pos) {
            None => own_city_at(after, pos).is_some(),
            Some(now) => now.damage > was.damage || now.wall_damage > was.wall_damage,
        },
        None => false,
    }
}

/// Whether a city holds `item` as a finished building, district, or wonder.
pub(super) fn city_holds(city: &civvis::mirror::StateCity, item: &str) -> bool {
    // A pillaged predecessor is not a completed repair. A queued repair is
    // verified separately by the production arm's current-item check.
    (city.buildings.iter().any(|b| b == item)
        && !city
            .pillaged_buildings
            .as_ref()
            .is_some_and(|items| items.iter().any(|b| b == item)))
        || city.districts.iter().any(|d| d.kind == item && !d.pillaged)
        || city.wonders.iter().any(|w| w.kind == item)
}

pub(super) fn building_repair_status_unknown(
    before: &civvis::mirror::StateSnapshot,
    city: &civvis::mirror::StateCity,
    item: &str,
) -> bool {
    city.pillaged_buildings.is_none()
        && own_city(before, city.id)
            .and_then(|prior| prior.pillaged_buildings.as_ref())
            .is_some_and(|items| items.iter().any(|b| b == item))
}

/// Districts with a non-empty `MilitaryDomain` in Firaxis's `Districts.xml`
/// and expansion district tables, where newly trained units spawn instead of
/// the City Center (`DOMAIN_AIR`, `DOMAIN_LAND`, `DOMAIN_SEA`).
pub(super) fn is_military_spawn_district(kind: &str) -> bool {
    matches!(
        kind,
        "DISTRICT_AERODROME"
            | "DISTRICT_ENCAMPMENT"
            | "DISTRICT_IKANDA"
            | "DISTRICT_THANH"
            | "DISTRICT_HARBOR"
            | "DISTRICT_ROYAL_NAVY_DOCKYARD"
            | "DISTRICT_COTHON"
    )
}

/// A unit of `kind` spawned for `city` that was not there before.
///
/// Civilization VI spawns trained units at the City Center, at the city's
/// completed military district (`DISTRICT_AERODROME`, `DISTRICT_ENCAMPMENT`,
/// `DISTRICT_HARBOR`, and their unique replacements), or — for `UNIT_SPY`
/// (`Units.xml:769`, `Spy="true"`) — in the player's capital regardless of
/// which city trained it. Checking only distance <= 1 from the city center
/// missed 7 of 9 `UNIT_BOMBER` builds (all spawned on the city's Aerodrome at
/// distance 2–3), 4 Encampment/Thanh builds, and 4 of 5 `UNIT_SPY` builds
/// across 40 live Deity games.
pub(super) fn unit_appeared_at_city(
    before: &civvis::mirror::StateSnapshot,
    after: &civvis::mirror::StateSnapshot,
    city: &civvis::mirror::StateCity,
    kind: &str,
) -> bool {
    let is_spy = kind.eq_ignore_ascii_case("UNIT_SPY");
    after.units.iter().any(|u| {
        if u.kind != kind || own_unit(before, u.id).is_some() {
            return false;
        }
        if offset_distance((u.x, u.y), (city.x, city.y)) <= 1 {
            return true;
        }
        if city.districts.iter().any(|d| {
            d.complete
                && is_military_spawn_district(&d.kind)
                && offset_distance((u.x, u.y), (d.x, d.y)) <= 1
        }) {
            return true;
        }
        is_spy
            && after
                .cities
                .iter()
                .any(|c| c.capital && offset_distance((u.x, u.y), (c.x, c.y)) <= 1)
    })
}

/// A newly visible unit can prove either a completed production order or a
/// purchase made in the same turn. When both orders ask the same city for the
/// same unit, the next frame cannot attribute the appearance to production.
/// Keep that ambiguity from turning a refused queue replacement into a false
/// `order_verified` row.
pub(super) fn production_unit_appearance_conflicts_with_purchase(
    order: &IssuedOrder,
    same_turn_orders: &[IssuedOrder],
) -> bool {
    order.kind == "produce"
        && order
            .verb
            .as_deref()
            .is_some_and(|verb| verb.starts_with("UNIT_"))
        && same_turn_orders.iter().any(|other| {
            matches!(other.kind.as_str(), "purchase" | "purchase_faith")
                && other.subject == order.subject
                && other.verb == order.verb
        })
}

/// Civilians carrying `CanRetreatWhenCaptured="True"` in shipped Civ VI
/// (`DLC/Expansion2/Data/Expansion2_Units.xml:42`,
/// `Base/Assets/Gameplay/Data/Units.xml:759-770`) retreat to their owner's
/// nearest friendly city instead of dying or changing owner on capture.
pub(super) fn retreats_when_captured(unit: &civvis::mirror::StateUnit) -> bool {
    matches!(
        unit.kind.as_str(),
        "UNIT_ROCK_BAND" | "UNIT_ARCHAEOLOGIST" | "UNIT_NATURALIST"
    ) || unit.great_person.is_some()
}

/// Whether a `CanRetreatWhenCaptured` foreign civilian standing at `want` on
/// `before` was displaced off `want` during this same turn (before the rival
/// takes its own turn).
pub(super) fn retreating_civilian_displaced(
    before: &civvis::mirror::StateSnapshot,
    turn: u32,
    want: (i32, i32),
    later_states: &[civvis::mirror::StateSnapshot],
    after: &civvis::mirror::StateSnapshot,
) -> bool {
    let retreating: Vec<_> = foreign_units_by_owner(before)
        .filter(|(_, u)| (u.x, u.y) == want && retreats_when_captured(u))
        .collect();
    if retreating.is_empty() {
        return false;
    }
    let same_turn_after = (after.turn == turn && after.frame > before.frame).then_some(after);
    later_states
        .iter()
        .chain(same_turn_after)
        .filter(|state| {
            state.turn == turn
                && state.frame > before.frame
                && host_move_postconditions::same_seat(&state.seat, &before.seat)
        })
        .any(|state| {
            retreating.iter().any(|(owner, was)| {
                foreign_units_by_owner(state)
                    .find(|(player, now)| player == owner && now.id == was.id)
                    .is_none_or(|(_, now)| (now.x, now.y) != want)
            })
        })
}

pub(super) fn great_person_arrived(
    class: &str,
    before: &civvis::mirror::StateSnapshot,
    observed: &civvis::mirror::StateSnapshot,
) -> bool {
    observed.units.iter().any(|unit| {
        unit.great_person
            .as_ref()
            .and_then(|gp| gp.class.as_deref())
            == Some(class)
            && own_unit(before, unit.id).is_none()
    })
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
pub(super) fn finished_project(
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

#[cfg(test)]
#[path = "board_changes/owners_tests.rs"]
mod owners_tests;
