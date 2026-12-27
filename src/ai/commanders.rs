//! What a controller does with a Great General or a Great Admiral: he walks to
//! the place where his deed is worth the most, or to the nearest that he can
//! reach, and retires.
//!
//! Before 2026-12-26 a recruited one did it at once, wherever the place was, so
//! this keeps to that as closely as a person on the map can. Leading an army
//! with him first is for a gene to try.

use super::*;

/// How many places to look for a way to, the nearest first.
#[allow(non_snake_case)]
#[inline(always)]
fn PLACES_TRIED() -> usize { crate::ai::knobs::z(1198, 4) }

impl BasicAi {
    pub(super) fn commander_step(&self, g: &mut Game, pid: usize, uid: u32) -> bool {
        let from = g.units[&uid].pos;
        let mut places = g.commander_places(pid, uid);
        places.sort_by_key_shared(|place| (g.wdist(from, *place), *place));
        let best = g.best_commander_place(pid, uid, &places);
        let place = best
            .into_iter()
            .chain(places)
            .take(PLACES_TRIED())
            .find(|place| *place == from || g.route_step(uid, *place, 0).is_some());
        match place {
            Some(place) if place == from => g
                .apply(pid, &Action::RetireGreatPerson { unit: uid })
                .is_ok(),
            Some(place) => self.step_toward(g, pid, uid, place),
            None => false,
        }
    }
}

#[cfg(test)]
mod tests;
