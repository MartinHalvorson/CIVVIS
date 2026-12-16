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
    let deficit = city.amenities_needed - city.amenities;
    // One turn of work is not the case this buys. Unknown values, including
    // native -1 sentinels, must not masquerade as a material yield penalty.
    city.producing
        .as_deref()
        .is_some_and(|name| LAUNCH_PROJECTS.contains(&name))
        && city.production_turns.is_finite()
        && city.production_turns > 1.0
        && city.amenities.is_finite()
        && city.amenities >= 0.0
        && city.amenities_needed.is_finite()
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

/// Keep a white offer free. If the AI counters, authorize a modest rate
/// only where ending this war can lift weariness or close a second front.
/// In 20261215T160525Z Mali was fighting Norway and Poland at t133. Norway
/// asked for 4 Gold per turn, against income of 52 and a treasury of 145.
/// The order's y=1 requests a city. Values 2..=5 instead limit the price
/// of a 30-turn peace counter, inspected again in the live session.
pub(super) fn authorize_counter(
    orders: &mut [Order],
    state: &StateSnapshot,
    retries: &HostPeaceRetries,
    refusals: &HostOrderRefusals,
) -> Option<(i64, i32)> {
    if !orders.iter().any(|o| o.kind == "peace") {
        return None;
    }
    let income = state.gold_per_turn.filter(|v| v.is_finite())?;
    let cap = 5_i64
        .min(state.gold / 30)
        .min((income / 10.0).floor() as i64);
    if cap < 2 {
        return None;
    }
    let fronts = state.rivals.iter().filter(|r| r.at_war);
    if fronts.clone().count() < 2
        && !state.cities.iter().any(|c| {
            c.amenities_war_weariness.is_finite()
                && c.amenities_war_weariness >= 1.0
                && (-100.0..=0.0).contains(&c.happiness_yield_mult)
        })
    {
        return None;
    }
    for order in orders {
        if order.kind != "peace"
            || order.verb.as_deref() != Some("MAKE_PEACE")
            || order.pos != Some((0, 0))
        {
            continue;
        }
        let Some(target) = order.subject else {
            continue;
        };
        if fronts.clone().any(|r| r.player as i64 == target)
            && refused_white(target, state.turn, retries, refusals)
        {
            order.pos = Some((0, cap as i32));
            return Some((target, cap as i32));
        }
    }
    None
}

/// Vietnam, 20261216T001145Z. On t100 Georgia offered four Gold per turn
/// for eleven Favor and recognition of its occupation of Đà Nẵng. It had
/// held the city since t39. War weariness cost four amenities in Thăng
/// Long and another city fell next turn.
///
/// Negative y names one lost town on a white retry. The host still has to
/// confirm that specific occupation and the full terms of an AI counter.
/// Older hosts ignore the permission and propose the same white peace.
pub(super) fn authorize_occupied_counter(
    orders: &mut [Order],
    state: &StateSnapshot,
    retries: &HostPeaceRetries,
    refusals: &HostOrderRefusals,
) -> Option<(i64, i32)> {
    if !orders.iter().any(|o| o.kind == "peace")
        || !super::diplomatic_victory_off(state)
        || state.seat.local_player < 0
        || !state.military.is_finite()
        || state.military < 0.0
        || !state.cities.iter().any(|c| {
            c.amenities_war_weariness.is_finite()
                && c.amenities_war_weariness >= 2.0
                && (-100.0..=STALLED_YIELD_PCT).contains(&c.happiness_yield_mult)
        })
    {
        return None;
    }
    for order in orders {
        if order.kind != "peace"
            || order.verb.as_deref() != Some("MAKE_PEACE")
            || order.pos != Some((0, 0))
        {
            continue;
        }
        let Some(target) = order.subject else {
            continue;
        };
        let Some(rival) = state.rivals.iter().find(|r| r.player as i64 == target) else {
            continue;
        };
        if !rival.at_war
            || !rival.military.is_finite()
            || state.military >= 0.75 * rival.military
            || !refused_white(target, state.turn, retries, refusals)
        {
            continue;
        }
        // A damaged city might already be changing hands. Do not guess
        // the town when several fit or the host omitted its capital flag.
        let mut lost = rival.cities.iter().filter(|c| {
            c.original_owner == Some(i64::from(state.seat.local_player))
                && c.original_capital == Some(false)
                && !c.capital
                && c.damage == 0.0
                && c.wall_damage == 0.0
                && (2..=i64::from(i32::MAX)).contains(&c.id)
        });
        let Some(city) = lost.next() else { continue };
        if lost.next().is_some() || state.cities.iter().any(|c| (c.x, c.y) == (city.x, city.y)) {
            continue;
        }
        let id = city.id as i32;
        order.pos = Some((0, -id));
        return Some((target, id));
    }
    None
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
    fn a_second_front_can_authorize_one_affordable_counter_without_offering_gold() {
        let mut state = board();
        state.cities[0].amenities_war_weariness = 0.0;
        state.gold = 145;
        state.gold_per_turn = Some(52.41);
        let (retries, refusals) = refusal(5, Some((0, 0)), "peace_declined");
        let mut orders = [peace(), peace()];
        assert!(authorize_counter(&mut orders, &state, &retries, &refusals).is_none());
        let mut rival = state.rivals[0].clone();
        rival.player = 1;
        state.rivals.push(rival);
        assert_eq!(
            authorize_counter(&mut orders, &state, &retries, &refusals),
            Some((5, 4))
        );
        assert_eq!(orders[0].pos, Some((0, 4)));
        assert_eq!(orders[1].pos, Some((0, 0)));
        state.gold = 2_000;
        state.gold_per_turn = Some(35.0);
        assert_eq!(
            authorize_counter(&mut [peace()], &state, &retries, &refusals),
            Some((5, 3))
        );
    }

    #[test]
    fn weariness_needs_a_current_refusal_and_a_live_budget() {
        let mut state = board();
        state.gold_per_turn = Some(300.0);
        let (retries, refusals) = refusal(5, Some((0, 0)), "peace_declined");
        assert_eq!(
            authorize_counter(&mut [peace()], &state, &retries, &refusals),
            Some((5, 5))
        );
        for variation in [
            "expired",
            "early",
            "at peace",
            "no income",
            "invalid",
            "poor",
            "no strain",
            "unpriced",
        ] {
            let mut s = state.clone();
            let mut o = peace();
            match variation {
                "expired" => s.turn = 172,
                "early" => s.turn = 166,
                "at peace" => s.rivals[0].at_war = false,
                "no income" => s.gold_per_turn = None,
                "invalid" => s.gold_per_turn = Some(f64::NAN),
                "poor" => s.gold = 59,
                "no strain" => s.cities[0].happiness_yield_mult = 10.0,
                "unpriced" => o.pos = None,
                _ => unreachable!(),
            }
            assert!(
                authorize_counter(&mut [o], &s, &retries, &refusals).is_none(),
                "{variation}"
            );
        }
        for pos in [(0, 1), (74, 0), (0, 4)] {
            let mut o = peace();
            o.pos = Some(pos);
            assert!(authorize_counter(&mut [o], &state, &retries, &refusals).is_none());
        }
        for reason in ["no_peace_response", "still_at_war"] {
            let (retries, refusals) = refusal(5, Some((0, 0)), reason);
            assert!(authorize_counter(&mut [peace()], &state, &retries, &refusals).is_none());
        }
    }

    #[test]
    fn recognizes_only_a_former_town_the_other_side_still_holds() {
        let mut state = board();
        state.seat.local_player = 0;
        state.seat.victories = Some(civvis::mirror::SeatVictories {
            diplomatic: Some(false),
            ..Default::default()
        });
        state.rivals[0].cities.push(
            serde_json::from_str(
                r#"{"id":327684,"name":"Đà Nẵng","x":28,"y":13,
                "pop":9,"damage":0,"wall_damage":0,
                "original_owner":0,"capital":false,"original_capital":false}"#,
            )
            .unwrap(),
        );
        let check = |s: &StateSnapshot, reason, order: &mut Order| {
            let (retries, refusals) = refusal(5, Some((0, 0)), reason);
            authorize_occupied_counter(std::slice::from_mut(order), s, &retries, &refusals)
        };
        let mut order = peace();
        assert_eq!(
            check(&state, "peace_declined", &mut order),
            Some((5, 327684))
        );
        assert_eq!(order.pos, Some((0, -327684)));
        assert!(check(&state, "no_peace_response", &mut peace()).is_none());
        for case in [
            "our city",
            "capital",
            "first capital",
            "unknown capital",
            "different founder",
            "recapture",
            "unknown damage",
            "conflict",
            "not losing",
            "no weariness",
            "no penalty",
            "diplomatic",
            "unknown rules",
            "ask",
            "tribute",
            "cooldown",
            "invalid id",
        ] {
            let mut s = state.clone();
            let mut o = peace();
            let c = &mut s.rivals[0].cities[0];
            match case {
                "our city" => s.cities.push(s.rivals[0].cities[0].clone()),
                "capital" => c.capital = true,
                "first capital" => c.original_capital = Some(true),
                "unknown capital" => c.original_capital = None,
                "different founder" => c.original_owner = Some(4),
                "recapture" => c.damage = 10.0,
                "unknown damage" => c.wall_damage = -1.0,
                "conflict" => s.rivals[0].at_war = false,
                "not losing" => s.military = s.rivals[0].military,
                "no weariness" => s.cities[0].amenities_war_weariness = 0.0,
                "no penalty" => s.cities[0].happiness_yield_mult = 0.0,
                "diplomatic" => s.seat.victories.as_mut().unwrap().diplomatic = Some(true),
                "unknown rules" => s.seat.victories = None,
                "ask" => o.pos = Some((0, 1)),
                "tribute" => o.pos = Some((10, 0)),
                "cooldown" => s.turn = 163,
                "invalid id" => c.id = i64::MAX,
                _ => unreachable!(),
            }
            let before = o.pos;
            assert!(check(&s, "peace_declined", &mut o).is_none(), "{case}");
            assert_eq!(o.pos, before, "{case}");
        }
    }

    #[test]
    fn reply_permissions_keep_the_white_offers_refusal_cooldown() {
        let (_, mut history) = refusal(5, Some((0, 0)), "peace_declined");
        for (turn, rate) in [(167, 4), (172, 3)] {
            history.observe(
                &[OrderCheck {
                    order: IssuedOrder {
                        kind: "peace".into(),
                        verb: Some("MAKE_PEACE".into()),
                        subject: Some(5),
                        pos: Some((0, rate)),
                    },
                    verdict: Verdict::Failed("peace_declined".into()),
                }],
                turn,
            );
        }
        for pos in [(0, 0), (0, 2), (0, 5), (0, -327684)] {
            let mut o = peace();
            o.pos = Some(pos);
            assert_eq!(history.withheld(&o, 177), Some("peace_declined"));
            assert!(history.withheld(&o, 182).is_none());
        }
        for pos in [(0, 1), (74, 0)] {
            let mut o = peace();
            o.pos = Some(pos);
            assert!(history.withheld(&o, 177).is_none());
        }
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
