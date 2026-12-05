//! Friendship asks the host refused, handed to the planner (gene
//! `refused-friendship-waits`, `src/ai/advanced/refused_friendship_waits.rs`).
//!
//! The order channel already keeps the turn of every order's latest failure
//! (`HostOrderRefusals::failed_on`); a `friendship` order's subject is the
//! host player it asked. This reads those turns and puts them on the board's
//! seats, so the planner can pass over a major that refused it instead of
//! asking it again on the next turn.

use std::collections::BTreeMap;

use civvis::mirror::{StateRival, StateSnapshot};

use super::{HostOrderRefusals, OrderCheck, Verdict};

/// Tomyris's Pedro stayed Friendly at +19 but declined. At +25, t132,
/// the host accepted. Ignore cosmetic one-point changes.
const WARMING_POINTS: f64 = 5.0;

fn opinion(rival: &StateRival) -> Option<f64> {
    let total: f64 = rival
        .opinion_modifiers
        .as_ref()?
        .iter()
        .map(|row| row.score)
        .sum();
    total.is_finite().then_some(total)
}

/// Keep the opinion from the start of the first refused request of a turn.
/// A replan can repeat an offer that the host already closed. Its opinion
/// must not replace the readback that preceded the original ask.
pub(super) fn observe_opinions(
    before: &StateSnapshot,
    checks: &[OrderCheck],
    refusals: &mut HostOrderRefusals,
) {
    for check in checks
        .iter()
        .filter(|check| check.order.kind == "friendship")
    {
        let Some(host) = check.order.subject.and_then(|id| usize::try_from(id).ok()) else {
            continue;
        };
        match &check.verdict {
            Verdict::Failed(why) if why == "not_friends" => {
                let read = || {
                    before
                        .rivals
                        .iter()
                        .find(|rival| rival.player == host)
                        .and_then(opinion)
                };
                refusals
                    .friendship_opinion_at_refusal
                    .entry(host)
                    .and_modify(|record| {
                        if record.0 != before.turn {
                            *record = (before.turn, read());
                        }
                    })
                    .or_insert_with(|| (before.turn, read()));
            }
            Verdict::Verified => {
                refusals.friendship_opinion_at_refusal.remove(&host);
            }
            _ => {}
        }
    }
}

/// The turn of each major's latest refused friendship ask, by board seat,
/// within [`super::ORDER_REFUSAL_COOLDOWN_TURNS`] of this board's turn.
/// A material gain in a still-Friendly rival's known opinion is new
/// evidence, not another identical ask. The host's own offer gates still apply.
/// `seats` maps host player ids to board seats (`mirror::host_major_seat_map`).
pub(super) fn refused_seats(
    seats: &BTreeMap<usize, usize>,
    state: &StateSnapshot,
    refusals: &HostOrderRefusals,
) -> BTreeMap<usize, u32> {
    let mut refused: BTreeMap<usize, u32> = BTreeMap::new();
    for ((kind, _, subject, _), failed) in &refusals.failed_on {
        if kind != "friendship"
            || state.turn.saturating_sub(*failed) >= super::ORDER_REFUSAL_COOLDOWN_TURNS
        {
            continue;
        }
        let Some(host) = subject.and_then(|host| usize::try_from(host).ok()) else {
            continue;
        };
        let Some(seat) = seats.get(&host) else {
            continue;
        };
        let warmed = refusals
            .friendship_opinion_at_refusal
            .get(&host)
            .is_some_and(|&(turn, previous)| {
                turn == *failed
                    && previous.is_some_and(|previous| {
                        state
                            .rivals
                            .iter()
                            .find(|rival| rival.player == host)
                            .is_some_and(|rival| {
                                !rival.at_war
                                    && rival.diplomatic_state.as_deref()
                                        == Some("DIPLO_STATE_FRIENDLY")
                                    && opinion(rival)
                                        .is_some_and(|current| current - previous >= WARMING_POINTS)
                            })
                    })
            });
        if warmed {
            continue;
        }
        let latest = refused.entry(*seat).or_insert(*failed);
        *latest = (*latest).max(*failed);
    }
    refused
}

#[cfg(test)]
mod tests {
    use civvis::mirror::StateOpinionModifier;

    use super::super::IssuedOrder;
    use super::*;

    fn friendship(player: i64) -> IssuedOrder {
        IssuedOrder {
            kind: "friendship".to_string(),
            subject: Some(player),
            verb: Some("DECLARE_FRIEND".to_string()),
            pos: None,
        }
    }

    fn check(player: i64, verdict: Verdict) -> OrderCheck {
        OrderCheck {
            order: friendship(player),
            verdict,
        }
    }

    /// `selfplay-duel-20261127T0654Z` seat p1 is host player 1; host player
    /// 0 sits on board seat 1.
    fn duel_seats() -> BTreeMap<usize, usize> {
        BTreeMap::from([(1, 0), (0, 1)])
    }

    fn state(turn: u32, score: Option<f64>) -> StateSnapshot {
        StateSnapshot {
            turn,
            rivals: vec![StateRival {
                player: 0,
                diplomatic_state: Some("DIPLO_STATE_FRIENDLY".into()),
                opinion_modifiers: score.map(|score| {
                    vec![StateOpinionModifier {
                        score,
                        ..StateOpinionModifier::default()
                    }]
                }),
                ..StateRival::default()
            }],
            ..StateSnapshot::default()
        }
    }

    #[test]
    fn a_refused_ask_is_handed_to_the_planner_by_seat_until_the_cooldown() {
        let mut refusals = HostOrderRefusals::default();
        refusals.observe(&[check(0, Verdict::Failed("not_friends".into()))], 51);
        assert_eq!(
            refused_seats(&duel_seats(), &state(52, None), &refusals),
            BTreeMap::from([(1, 51)])
        );
        assert!(refused_seats(
            &duel_seats(),
            &state(51 + super::super::ORDER_REFUSAL_COOLDOWN_TURNS, None),
            &refusals
        )
        .is_empty());
    }

    #[test]
    fn a_verified_ask_and_other_orders_are_not_refusals() {
        let mut refusals = HostOrderRefusals::default();
        refusals.observe(&[check(0, Verdict::Failed("not_friends".into()))], 51);
        refusals.observe(&[check(0, Verdict::Verified)], 52);
        refusals.observe(
            &[OrderCheck {
                order: IssuedOrder {
                    kind: "delegation".to_string(),
                    subject: Some(0),
                    verb: Some("DIPLOMATIC_DELEGATION".to_string()),
                    pos: None,
                },
                verdict: Verdict::Failed("delegation_not_offered".into()),
            }],
            52,
        );
        assert!(refused_seats(&duel_seats(), &state(53, None), &refusals).is_empty());
    }

    #[test]
    fn an_unmapped_player_is_left_out() {
        let mut refusals = HostOrderRefusals::default();
        refusals.observe(&[check(7, Verdict::Failed("not_friends".into()))], 51);
        assert!(refused_seats(&duel_seats(), &state(52, None), &refusals).is_empty());
    }

    #[test]
    fn a_material_improvement_in_pedros_native_opinion_reopens_the_ask() {
        let mut refusals = HostOrderRefusals::default();
        let checks = [check(0, Verdict::Failed("not_friends".into()))];
        observe_opinions(&state(126, Some(19.0)), &checks, &mut refusals);
        observe_opinions(&state(126, Some(21.0)), &checks, &mut refusals);
        refusals.observe(&checks, 126);

        for score in [Some(19.0), Some(23.0), None, Some(f64::NAN)] {
            assert_eq!(
                refused_seats(&duel_seats(), &state(132, score), &refusals),
                BTreeMap::from([(1, 126)])
            );
        }
        let warm = state(132, Some(25.0));
        assert!(refused_seats(&duel_seats(), &warm, &refusals).is_empty());
        let mut cold = warm.clone();
        cold.rivals[0].diplomatic_state = Some("DIPLO_STATE_NEUTRAL".into());
        assert_eq!(
            refused_seats(&duel_seats(), &cold, &refusals),
            BTreeMap::from([(1, 126)])
        );
        let mut war = warm.clone();
        war.rivals[0].at_war = true;
        assert_eq!(
            refused_seats(&duel_seats(), &war, &refusals),
            BTreeMap::from([(1, 126)])
        );
        // Another real rejection at +25 resets the comparison. A newer
        // refusal without enough native evidence cannot inherit an old score.
        observe_opinions(&warm, &checks, &mut refusals);
        refusals.observe(&checks, 132);
        assert_eq!(
            refused_seats(&duel_seats(), &state(133, Some(25.0)), &refusals),
            BTreeMap::from([(1, 132)])
        );
        refusals.observe(&checks, 135);
        assert_eq!(
            refused_seats(&duel_seats(), &state(136, Some(31.0)), &refusals),
            BTreeMap::from([(1, 135)])
        );
    }
}
