//! Keep one host-confirmed paid ocean scout from being replaced by routine construction.
//!
//! In native Basil 154830Z, Amaseia put 11 Production into a Frigate by
//! t147, then switched to a museum. Nicaea's t155 Frigate had 18 Production
//! and 9 turns left when a Commercial Hub took the queue. The Aztecs had
//! already landed a Moon project, but none of their territory was located.

#[allow(unused_imports)]
use civvis::chipcheck::ChipCmp as _;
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
) -> Option<(&'a StateCity, &'a str)> {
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
                .chip_cmp(&b.production_turns)
                .then_with(|| b.production_progress.chip_cmp(&a.production_progress))
                .then_with(|| a.id.cmp(&b.id))
        })?;
    ai.native_unlocated_launch_needs_contact_hull(&board.game, 0)
        .then_some((city, city.producing.as_deref()?))
}

/// Do not set aside something the host can finish this turn, or a paid
/// near-completion visible in its menu. Basil's t140 Amphitheater with 62
/// production banked had two turns left, unlike its slow t147 Museum.
pub(super) fn routine_work_can_wait(city: &StateCity, native_item: &str) -> bool {
    !city.buildable.as_ref().is_some_and(|menu| {
        menu.iter().any(|offer| {
            offer.t == native_item
                && offer.p > 0.0
                && (offer.p <= 1.0
                    || (offer.p <= 2.0
                        && offer.pr.is_some_and(|work| work.is_finite() && work > 0.0)))
        })
    })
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

    #[test]
    fn the_order_filter_spares_quoted_short_finishes_but_not_fresh_routine_work() {
        let city: StateCity = serde_json::from_value(serde_json::json!({
            "x": 0, "y": 0,
            "buildable": [
                {"t":"BUILDING_AMPHITHEATER","p":2,"pr":62},
                {"t":"BUILDING_TEMPLE","p":2,"pr":40},
                {"t":"BUILDING_MONUMENT","p":1,"pr":0},
                {"t":"BUILDING_GRANARY","p":2,"pr":0},
                {"t":"BUILDING_MUSEUM_ART","p":12,"pr":8},
                {"t":"DISTRICT_COMMERCIAL_HUB","p":5,"pr":85}
            ]
        }))
        .unwrap();
        assert!(!routine_work_can_wait(&city, "BUILDING_AMPHITHEATER"));
        assert!(!routine_work_can_wait(&city, "BUILDING_TEMPLE"));
        assert!(!routine_work_can_wait(&city, "BUILDING_MONUMENT"));
        assert!(routine_work_can_wait(&city, "BUILDING_GRANARY"));
        assert!(routine_work_can_wait(&city, "BUILDING_MUSEUM_ART"));
        assert!(routine_work_can_wait(&city, "DISTRICT_COMMERCIAL_HUB"));
    }
}
