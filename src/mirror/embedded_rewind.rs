//! Take back a board that was sent before its turn.
//!
//! A rival of the Steam mod can plan its next turn while the person plays
//! theirs (`civvis_orders/session/ahead.rs`). When its turn then opens
//! differently, the early board leaves the log again, with everything read
//! from it, and the turn is planned as if it had never been sent.
//!
//! Only that one line goes. What came with it, the tiles and the blows, are
//! facts of the game and stay.

use super::*;

/// The end of the log before an early board, and what its readers knew there.
pub struct Mark {
    end: usize,
    deaths: host_deaths::Kept,
    people: Option<great_people_used::Kept>,
    climate: climate_history::Kept,
    previews: previewed_cards::Kept,
    prizes: Option<competition_prizes::Kept>,
    dedications: dedication_history::Kept,
}

/// Remember the place before the log's last row, an early board that nobody has read yet.
/// The log is not cut down until it is taken back or its turn has opened.
pub fn mark_embedded_events() -> Option<Mark> {
    EVENTS_READ.with_borrow_mut(|slot| {
        let read = slot.as_mut()?;
        let rows = read.text.strip_suffix('\n')?;
        let end = rows.rfind('\n')? + 1;
        read.history.marked = true;
        Some(Mark {
            end,
            deaths: read.deaths.clone(),
            people: read.people.clone(),
            climate: read.climate.clone(),
            previews: read.previews.clone(),
            prizes: read.prizes.clone(),
            dedications: read.dedications.clone(),
        })
    })
}

/// Go back to `mark`.
pub fn rewind_embedded_events(mark: Mark) {
    EVENTS_READ.with_borrow_mut(|slot| {
        let Some(read) = slot.as_mut().filter(|read| read.text.len() >= mark.end) else {
            return;
        };
        let end = mark.end;
        let text = std::rc::Rc::make_mut(&mut read.text);
        text.truncate(end);
        read.deaths = mark.deaths;
        read.people = mark.people;
        read.climate = mark.climate;
        read.previews = mark.previews;
        read.prizes = mark.prizes;
        read.dedications = mark.dedications;
        read.requested_state = None;
        read.turn_hints.retain(|line, _| line.0 < end);
        read.combat_hints.retain(|line, _| line.0 < end);
        read.history.forget_from(end);
        for hit in read.hits.values_mut() {
            if hit.scanned > end {
                hit.scanned = end;
                let keep = hit.lines.partition_point(|line| line.0 < end);
                std::rc::Rc::make_mut(&mut hit.lines).truncate(keep);
            }
        }
        read.recent.rewind(text);
    });
}
