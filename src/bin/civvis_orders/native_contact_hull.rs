//! Keep one host-confirmed paid ocean scout from being replaced by routine construction.
//!
//! In native Basil 154830Z, Amaseia put 11 Production into a Frigate by
//! t147, then switched to a museum. Nicaea's t155 Frigate had 18 Production
//! and 9 turns left when a Commercial Hub took the queue. The Aztecs had
//! already landed a Moon project, but none of their territory was located.

use civvis::ai::AdvancedAi;
use civvis::mirror::{LiveMirror, StateCity, StateSnapshot};

fn paid_soon(city: &StateCity) -> bool {
    // A short prelaunch window warrants a shorter hold than a routine
    // contact claim. Use the running head's actual quote.
    city.producing
        .as_deref()
        .is_some_and(|head| head.starts_with("UNIT_"))
        && city.production_progress.is_finite()
        && city.production_progress > 0.0
        && (1.0..=12.0).contains(&city.production_turns)
}

pub(super) fn paid_scout<'a>(
    ai: &AdvancedAi,
    board: &LiveMirror,
    state: &'a StateSnapshot,
) -> Option<(i64, &'a str)> {
    let city = state
        .cities
        .iter()
        .filter(|city| paid_soon(city))
        .filter(|city| {
            board
                .cid_of
                .get(&city.id)
                .is_some_and(|cid| ai.native_contact_hull_has_safe_launch(&board.game, 0, *cid))
        })
        .min_by(|a, b| {
            a.production_turns
                .total_cmp(&b.production_turns)
                .then_with(|| b.production_progress.total_cmp(&a.production_progress))
                .then_with(|| a.id.cmp(&b.id))
        })?;
    ai.native_unlocated_launch_needs_contact_hull(&board.game, 0)
        .then_some((city.id, city.producing.as_deref()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_paid_unit_with_a_near_host_finish_counts() {
        let mut city = StateCity {
            producing: Some("UNIT_FRIGATE".to_string()),
            production_progress: 18.0,
            production_turns: 9.0,
            ..Default::default()
        };
        assert!(paid_soon(&city));
        for (progress, turns) in [(0.0, 9.0), (18.0, 13.0), (18.0, -1.0), (18.0, f64::NAN)] {
            city.production_progress = progress;
            city.production_turns = turns;
            assert!(!paid_soon(&city));
        }
        city.production_progress = 18.0;
        city.production_turns = 9.0;
        city.producing = Some("BUILDING_MUSEUM_ART".to_string());
        assert!(!paid_soon(&city));
    }
}
