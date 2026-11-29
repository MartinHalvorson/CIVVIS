//! `palace-makes-room-for-the-music` on the live bridge: while a Great
//! Musician has no slot, the Palace's Writing or art moves to an empty slot
//! of its own kind, and the freed Palace slot is kept for the Musician. The
//! gene's reasoning lives in `src/ai/advanced/palace_makes_room_for_the_music.rs`.
//!
//! Only the state export is read: `slot_starved` for the Musician, each
//! city's `great_works` for what the Palace, the Amphitheaters and the Art
//! Museums hold, `pillaged_buildings`, and `great_work_turns` for the art
//! lock. A city whose inventory is unknown is never a destination. The
//! control mod re-checks the move against the host (`CivvisPalaceRehang`).

use civvis::mirror::{StateCity, StateSnapshot};

use super::great_works_never_wait;
use super::Order;

const PALACE: &str = "BUILDING_PALACE";
const MUSICIAN: &str = "GREAT_PERSON_CLASS_MUSICIAN";
/// `GREATWORK_ART_LOCK_TIME`, Base/Assets/Gameplay/Data/GlobalParameters.xml.
const ART_LOCK_TURNS: i64 = 10;

/// The building a Palace work of `object` moves to, and its slot count
/// (Buildings.xml `Building_GreatWorks`; `GREATWORKSLOT_ART` takes the four
/// art objects, `GREATWORKSLOT_WRITING` Writing). `None` for Music, which
/// stays, and for kinds with no ordinary home (relics, artifacts).
fn home_for(object: &str) -> Option<(&'static str, i32)> {
    match object {
        "GREATWORKOBJECT_WRITING" => Some(("BUILDING_AMPHITHEATER", 2)),
        "GREATWORKOBJECT_SCULPTURE"
        | "GREATWORKOBJECT_PORTRAIT"
        | "GREATWORKOBJECT_LANDSCAPE"
        | "GREATWORKOBJECT_RELIGIOUS" => Some(("BUILDING_MUSEUM_ART", 3)),
        _ => None,
    }
}

fn is_art(object: &str) -> bool {
    home_for(object).is_some_and(|(building, _)| building == "BUILDING_MUSEUM_ART")
}

/// The lowest empty slot of `building` in `city`, when the city has it
/// unpillaged and its inventory is known.
fn empty_slot(city: &StateCity, building: &str, slots: i32) -> Option<i32> {
    if !city.buildings.iter().any(|held| held == building)
        || city
            .pillaged_buildings
            .as_ref()
            .is_some_and(|pillaged| pillaged.iter().any(|held| held == building))
    {
        return None;
    }
    let works = city.great_works.as_deref()?;
    (0..slots).find(|slot| {
        !works
            .iter()
            .any(|work| work.building == building && work.slot == *slot)
    })
}

/// The one `palace_rehang` order this turn, or `None`. Its `subject` is the
/// Palace city, `verb` the work, `pos` the destination city and slot.
pub(super) fn rehang(state: &StateSnapshot) -> Option<Order> {
    let waiting = state.units.iter().any(|unit| {
        unit.great_person.as_ref().is_some_and(|person| {
            person.class.as_deref() == Some(MUSICIAN) && person.slot_starved()
        })
    });
    if !waiting {
        return None;
    }
    let palace = state
        .cities
        .iter()
        .find(|city| city.buildings.iter().any(|held| held == PALACE))?;
    let work = palace
        .great_works
        .as_deref()?
        .iter()
        .find(|work| work.building == PALACE && home_for(&work.object).is_some())?;
    let (building, slots) = home_for(&work.object)?;
    if is_art(&work.object)
        && palace
            .great_work_turns
            .as_ref()
            .and_then(|turns| turns.get(&work.kind))
            .is_some_and(|made| made + ART_LOCK_TURNS > i64::from(state.turn))
    {
        return None;
    }
    // The Palace's own city first, then by id: deterministic, and the
    // shortest distance from a theme the city may be building.
    let mut cities: Vec<&StateCity> = state.cities.iter().collect();
    cities.sort_by_key(|city| (city.id != palace.id, city.id));
    let (destination, slot) = cities
        .into_iter()
        .find_map(|city| empty_slot(city, building, slots).map(|slot| (city.id, slot)))?;
    Some(Order {
        kind: "palace_rehang",
        subject: Some(palace.id),
        verb: Some(work.kind.clone()),
        pos: Some((i32::try_from(destination).ok()?, slot)),
    })
}

/// Whether one of our Great Musicians is offered the Palace's plot with its
/// slot open: then the Palace is the Musician's.
pub(super) fn musician_holds_the_palace(state: &StateSnapshot) -> bool {
    state.units.iter().any(|unit| {
        unit.great_person.as_ref().is_some_and(|person| {
            person.class.as_deref() == Some(MUSICIAN)
                && person.activation_plots.iter().any(|plot| {
                    plot.slot_open == Some(true)
                        && great_works_never_wait::palace_plot(state, plot.x, plot.y)
                })
        })
    })
}

/// While a Musician holds the Palace, Writers and Artists bound for it go to
/// another open slot within the detour; returns how many orders changed.
pub(super) fn keep_the_palace(state: &StateSnapshot, orders: &mut [Order]) -> usize {
    if !musician_holds_the_palace(state) {
        return 0;
    }
    great_works_never_wait::retarget_classes(
        state,
        orders,
        &["GREAT_PERSON_CLASS_WRITER", "GREAT_PERSON_CLASS_ARTIST"],
    )
}

#[cfg(test)]
#[path = "palace_makes_room_for_the_music/tests.rs"]
mod tests;
