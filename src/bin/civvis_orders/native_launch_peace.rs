//! Limit what a planned native peace retry can cost.
//!
//! In Deity Korea civvis-t7-20261204T140625Z, Seoul's Moon Landing had thirteen
//! turns left on t171 at -30% yield from amenities. Vietnam had refused two
//! white treaties, was the only major at war with Korea, and had nearly three
//! times Korea's power. The board asked for peace again but gave the bridge a
//! zero Gold cap. War weariness fell from five to zero on the first frame
//! after a later free peace. This policy cannot start a peace negotiation,
//! replace a treaty veto, or decide whether the host will accept any price.

use super::{peace_tribute_cap, HostOrderRefusals, HostPeaceRetries, Order};
use civvis::mirror::{StateCity, StateRival, StateSnapshot};

const OUTMATCHED_RATIO: f64 = 0.62;
const STALLED_YIELD_PCT: f64 = -20.0;

fn strained_launch(city: &StateCity) -> bool {
    const LAUNCH_PROJECTS: [&str; 6] = [
        "PROJECT_LAUNCH_EARTH_SATELLITE",
        "PROJECT_LAUNCH_MOON_LANDING",
        "PROJECT_LAUNCH_MARS_BASE",
        "PROJECT_LAUNCH_EXOPLANET_EXPEDITION",
        "PROJECT_TERRESTRIAL_LASER",
        "PROJECT_ORBITAL_LASER",
    ];
    let Some((amenities, needed)) = city.amenity_ledger() else {
        return false;
    };
    let deficit = needed - amenities;
    // One turn of work is not the case this buys. Unknown values, including
    // native -1 sentinels, must not masquerade as a material yield penalty.
    city.producing
        .as_deref()
        .is_some_and(|name| LAUNCH_PROJECTS.contains(&name))
        && city.production_turns.is_finite()
        && city.production_turns > 1.0
        && deficit >= 2.0
        && city.amenities_war_weariness.is_finite()
        && city.amenities_war_weariness >= deficit
        && city.happiness_yield_mult.is_finite()
        && (-100.0..=STALLED_YIELD_PCT).contains(&city.happiness_yield_mult)
}

fn sole_beleaguering_major(state: &StateSnapshot) -> Option<&StateRival> {
    let mut fronts = state.rivals.iter().filter(|rival| rival.at_war);
    let rival = fronts.next()?;
    if fronts.next().is_some()
        || !state.military.is_finite()
        || state.military < 0.0
        || !rival.military.is_finite()
        || rival.military <= 0.0
        || state.military >= rival.military * OUTMATCHED_RATIO
        || !rival.science_projects.as_ref().is_some_and(|stages| {
            stages.iter().all(|stage| {
                !matches!(
                    stage.as_str(),
                    "PROJECT_LAUNCH_MARS_BASE" | "PROJECT_LAUNCH_EXOPLANET_EXPEDITION"
                )
            })
        })
        || !rival.science_victory_points.is_finite()
        || rival.science_victory_points != 0.0
    {
        return None;
    }
    Some(rival)
}

fn refused_white(
    target: i64,
    turn: u32,
    retries: &HostPeaceRetries,
    refusals: &HostOrderRefusals,
) -> bool {
    let Some(&last) = retries.last_request.get(&target) else {
        return false;
    };
    if !retries.permits(target, turn)
        || turn.saturating_sub(last) >= super::ORDER_REFUSAL_COOLDOWN_TURNS
    {
        return false;
    }
    [None, Some((0, 0))].into_iter().any(|pos| {
        let key = ("peace".into(), Some("MAKE_PEACE".into()), Some(target), pos);
        refusals.failed_on.get(&key) == Some(&last)
            && refusals
                .seen
                .get(&key)
                .is_some_and(|record| record.reason == "peace_declined")
    })
}

/// A changed package consumes its own outbound identity. Require the most
/// recent paced request to have been a confirmed refusal of WHITE peace. No
/// price on the opening offer, no fresh cap on every subsequent frame, and
/// no concession in response to an unverified or cooldown-blocked request.
pub(super) fn price_retry(
    orders: &mut [Order],
    state: &StateSnapshot,
    retries: &HostPeaceRetries,
    refusals: &HostOrderRefusals,
) -> Option<(i64, i32)> {
    let rival = sole_beleaguering_major(state)?;
    let target = rival.player as i64;
    if !refused_white(target, state.turn, retries, refusals)
        || !state.cities.iter().any(strained_launch)
    {
        return None;
    }
    let cap = peace_tribute_cap(state, true);
    if cap == 0 {
        return None;
    }
    let order = orders.iter_mut().find(|order| {
        order.kind == "peace"
            && order.verb.as_deref() == Some("MAKE_PEACE")
            && order.subject == Some(target)
            && matches!(order.pos, None | Some((0, 0)))
    })?;
    order.pos = Some((cap, 0));
    Some((target, cap))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{IssuedOrder, OrderCheck, Verdict};

    fn board() -> StateSnapshot {
        serde_json::from_str(
            r#"{"turn":171,"gold":297,"military":716,"cities":[{
                    "id":65536,"name":"Seoul","x":14,"y":38,"pop":14,
                    "producing":"PROJECT_LAUNCH_MOON_LANDING","production_turns":13,
                    "amenities":1,"amenities_needed":6,"amenities_war_weariness":6,
                    "happiness_yield_mult":-30
                }],"rivals":[{
                    "player":5,"at_war":true,"military":2057,"science_victory_points":0,
                    "science_projects":["PROJECT_LAUNCH_EARTH_SATELLITE","PROJECT_LAUNCH_MOON_LANDING"]
                }]}"#,
        )
        .expect("quoted native position")
    }

    fn peace() -> Order {
        Order {
            kind: "peace",
            subject: Some(5),
            verb: Some("MAKE_PEACE".into()),
            pos: Some((0, 0)),
        }
    }

    fn refusal(
        target: i64,
        pos: Option<(i32, i32)>,
        reason: &str,
    ) -> (HostPeaceRetries, HostOrderRefusals) {
        let mut retries = HostPeaceRetries::default();
        retries.record(target, 162);
        let mut refusals = HostOrderRefusals::default();
        refusals.observe(
            &[OrderCheck {
                order: IssuedOrder {
                    kind: "peace".into(),
                    verb: Some("MAKE_PEACE".into()),
                    subject: Some(target),
                    pos,
                },
                verdict: Verdict::Failed(reason.into()),
            }],
            162,
        );
        (retries, refusals)
    }

    #[test]
    fn prices_a_refused_white_retry_on_seouls_quoted_launch_without_adding_an_order() {
        let state = board();
        let (retries, refusals) = refusal(5, Some((0, 0)), "peace_declined");
        let mut orders = [
            Order {
                kind: "war",
                subject: Some(4),
                verb: Some("DECLARE".into()),
                pos: None,
            },
            peace(),
        ];
        assert_eq!(
            price_retry(&mut orders, &state, &retries, &refusals),
            Some((5, 74))
        );
        assert_eq!(orders[0].pos, None);
        assert_eq!(orders[1].pos, Some((74, 0)));
        assert!(price_retry(&mut [], &state, &retries, &refusals).is_none());
        assert!(price_retry(&mut orders, &state, &retries, &refusals).is_none());
    }

    #[test]
    fn leaves_first_unanswered_stale_paid_and_wrong_rival_offers_alone() {
        let state = board();
        for (target, pos, reason) in [
            (5, Some((0, 0)), "no_peace_response"),
            (5, Some((74, 0)), "peace_declined"),
            (4, Some((0, 0)), "peace_declined"),
            (5, Some((0, 1)), "peace_declined"),
        ] {
            let (retries, refusals) = refusal(target, pos, reason);
            assert!(price_retry(&mut [peace()], &state, &retries, &refusals).is_none());
        }
        let (mut retries, refusals) = refusal(5, Some((0, 0)), "peace_declined");
        retries.last_request.clear();
        assert!(price_retry(&mut [peace()], &state, &retries, &refusals).is_none());
        retries.record(5, 170);
        assert!(price_retry(&mut [peace()], &state, &retries, &refusals).is_none());
        retries.record(5, 161);
        assert!(price_retry(&mut [peace()], &state, &retries, &refusals).is_none());
    }

    #[test]
    fn amenities_below_zero_still_measure_the_strain() {
        let (retries, refusals) = refusal(5, None, "peace_declined");
        let mut state = board();
        state.cities[0].amenities = -1.0;
        state.cities[0].amenities_war_weariness = 8.0;
        state.cities[0].happiness_yield_mult = -40.0;
        assert!(price_retry(&mut [peace()], &state, &retries, &refusals).is_some());
    }

    #[test]
    fn requires_measured_recoverable_weariness_rather_than_any_bad_happiness() {
        let (retries, refusals) = refusal(5, None, "peace_declined");
        let baseline = board();
        for mut state in [
            {
                let mut s = baseline.clone();
                s.cities[0].amenities_war_weariness = 2.0;
                s
            },
            {
                let mut s = baseline.clone();
                s.cities[0].happiness_yield_mult = -1.0;
                s
            },
            {
                let mut s = baseline.clone();
                s.cities[0].amenities = -1.0;
                s.cities[0].amenities_needed = -1.0;
                s
            },
            {
                let mut s = baseline.clone();
                s.cities[0].production_turns = f64::NAN;
                s
            },
            {
                let mut s = baseline.clone();
                s.cities[0].producing = Some("PROJECT_CARBON_RECAPTURE".into());
                s
            },
        ] {
            assert!(price_retry(&mut [peace()], &state, &retries, &refusals).is_none());
            state.cities.clear();
            assert!(price_retry(&mut [peace()], &state, &retries, &refusals).is_none());
        }
    }

    #[test]
    fn protects_the_race_the_war_choice_and_the_existing_treasury_cap() {
        let (retries, refusals) = refusal(5, Some((0, 0)), "peace_declined");
        let mut state = board();
        state.gold = 5000;
        assert_eq!(
            price_retry(&mut [peace()], &state, &retries, &refusals),
            Some((5, 300))
        );
        state.gold = 3;
        assert!(price_retry(&mut [peace()], &state, &retries, &refusals).is_none());
        state.gold = 297;
        let mut different_terms = peace();
        different_terms.pos = Some((0, 1));
        assert!(price_retry(&mut [different_terms], &state, &retries, &refusals).is_none());
        state.rivals[0].science_projects = None;
        assert!(price_retry(&mut [peace()], &state, &retries, &refusals).is_none());
        state.rivals[0].science_projects = Some(vec!["PROJECT_LAUNCH_MARS_BASE".into()]);
        assert!(price_retry(&mut [peace()], &state, &retries, &refusals).is_none());
        state.rivals[0].science_projects = Some(vec![]);
        state.rivals[0].science_victory_points = 1.0;
        assert!(price_retry(&mut [peace()], &state, &retries, &refusals).is_none());
        state.rivals[0].science_victory_points = 0.0;
        state.military = 1600.0;
        assert!(price_retry(&mut [peace()], &state, &retries, &refusals).is_none());
        state.military = 716.0;
        state.rivals.push(StateRival {
            player: 4,
            at_war: true,
            ..StateRival::default()
        });
        assert!(price_retry(&mut [peace()], &state, &retries, &refusals).is_none());
    }
}
