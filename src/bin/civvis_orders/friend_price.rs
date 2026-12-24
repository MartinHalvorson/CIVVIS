//! The Gold gift that warms a cold rival, priced and aimed by the host's own
//! rules (`StateSnapshot::attitude_rules`).
//!
//! `tribute-buys-the-friendship[-2]` and `tribute-warms-the-neighbour` were
//! written on the shipped rules: ten Gold a point, and an Unfriendly leader
//! turns Neutral at +5. RHAI v5 ships 35 Gold a point
//! (`Diplomacy_Offset/RH_Standard_Offset.sql`) and a line at +10
//! (`RH_Diplomacy.xml`). In 98 live six-player games of 2026-12-20 to 22, 116
//! gifts went to an Unfriendly rival and 45 brought it to +5: 43 of those were
//! no warmer three turns later. Emperor and above, an Unfriendly rival warmed
//! on 3% of its turns at +5 to +9 and on 4 of 6 at +10 to +14.
//!
//! A Neutral rival is the better buy, and it is one for a turn: Emperor and
//! above, the turn after an opinion of -10 to -6 it was Friendly or a declared
//! friend 6% of the time, at -5 to 0 56%, at +1 to +9 84%. Over the host's
//! cooling line (0 under RHAI) it cannot turn Unfriendly at all.
//!
//! So with the host's rules in the frame, both genes send one gift: to a
//! Neutral rival first, else to the Unfriendly one that costs least, and only
//! when the whole gift is affordable and carries the rival over its line. The
//! planner sees the treasury without that Gold, and the friendship ask to a
//! Neutral rival waits for the gift (`AdvancedAi::expect_friend_gift`). A
//! frame without the rules keeps the older pickers.

use super::Order;
use civvis::mirror::{StateRival, StateSnapshot};

/// The host counts about this much Gold of one-sided trade and no more,
/// whatever its own `MaxValue` says (14 to 18 under RHAI). In 64 live games
/// the trade row never passed 3 on 37,532 boards against RHAI (30 Gold a
/// point), 133 rises of three and none larger, and stopped at 10 under the
/// shipped 10 Gold a point. The first gift priced here asked four points for
/// 140 Gold and got three (`civvis-t12-20261222T201927Z`, turn 140).
const GIFT_GOLD_COUNTED: f64 = 100.0;
/// Paid over the host's price. Of 68 live gifts with a visible row, 95% bought
/// the points promised at 35 Gold a point and 98% at 40.
const GIFT_MARGIN: f64 = 8.0 / 7.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Gift {
    /// The host's player number.
    pub player: usize,
    pub gold: i64,
    pub neutral: bool,
}

fn whole_gift(points: f64, gold_per_point: f64) -> i64 {
    ((points.ceil() * gold_per_point * GIFT_MARGIN / 10.0).ceil() as i64 * 10)
        .max(super::TRIBUTE_MIN_GOLD)
}

/// The gift this frame's board calls for, or why none. `tried` names the
/// rivals already sent one lately.
pub(super) fn choose(
    state: &StateSnapshot,
    tried: impl Fn(usize) -> bool,
) -> Result<Gift, &'static str> {
    let Some(rules) = state.attitude_rules.as_ref() else {
        return Err("friend_gift_hold:no_rules");
    };
    let (Some(price), Some(warms_at), Some(cools_to), Some(warms_from)) = (
        rules.gold_per_point.filter(|price| *price > 0.0),
        rules.unfriendly_warms_at,
        rules.neutral_cools_to,
        rules.neutral_warms_from,
    ) else {
        return Err("friend_gift_hold:no_rules");
    };
    if state.gold_per_turn.is_some_and(|income| income < 0.0) {
        return Err("friend_gift_hold:deficit");
    }
    let points_max = (GIFT_GOLD_COUNTED / price).floor();
    let gift = |rival: &StateRival| -> Option<Gift> {
        if rival.at_war || rival.military <= state.military || tried(rival.player) {
            return None;
        }
        let neutral = match rival.diplomatic_state.as_deref()? {
            "DIPLO_STATE_NEUTRAL" => true,
            "DIPLO_STATE_UNFRIENDLY" => false,
            _ => return None,
        };
        let reasons = rival.opinion_modifiers.as_ref()?;
        if reasons.iter().any(|reason| {
            reason.score > 0.0 && reason.text.starts_with(super::TRIBUTE_FAVORABLE_TRADE_ROW)
        }) {
            return None;
        }
        let total: f64 = reasons.iter().map(|reason| reason.score).sum();
        // Past the cooling line first; else the least that may still warm.
        let aims = if neutral {
            [Some(cools_to + 1.0), Some(warms_from)]
        } else {
            [Some(warms_at), None]
        };
        aims.into_iter().flatten().find_map(|aim| {
            let points = aim - total;
            let gold = whole_gift(points, price);
            (points > 0.0 && points <= points_max && gold <= state.gold).then_some(Gift {
                player: rival.player,
                gold,
                neutral,
            })
        })
    };
    state
        .rivals
        .iter()
        .filter_map(|rival| gift(rival).map(|gift| (gift, rival.military)))
        .min_by(|(a, a_power), (b, b_power)| {
            b.neutral
                .cmp(&a.neutral)
                .then(a.gold.cmp(&b.gold))
                .then(b_power.total_cmp(a_power))
                .then(a.player.cmp(&b.player))
        })
        .map(|(gift, _)| gift)
        .ok_or("friend_gift_hold:none_in_reach")
}

/// Put `gift` ahead of this frame's other orders. A mission, deal or
/// declaration to the same rival holds it: a gift sent beside an open session
/// hung the rival's turn (`CivvisTrade.quarantineFrom`). For a Neutral rival a
/// market round, which can wait, gives way instead; for any other the gift
/// waits.
pub(super) fn append(gift: Gift, orders: &mut Vec<Order>) -> Result<(), &'static str> {
    let player = gift.player as i64;
    let market = |order: &Order| matches!(order.kind, "luxury_market" | "favor_market");
    if orders.iter().any(|order| {
        order.subject == Some(player)
            && !market(order)
            && matches!(
                order.kind,
                "sell"
                    | "buy"
                    | "deal"
                    | "aid_gift"
                    | "war"
                    | "peace"
                    | "delegation"
                    | "denounce"
                    | "friendship"
                    | "alliance"
            )
    }) {
        return Err("friend_gift_hold:deal_in_flight");
    }
    if gift.neutral {
        orders.retain(|order| !market(order));
    } else if orders.iter().any(market) {
        return Err("friend_gift_hold:deal_in_flight");
    }
    orders.insert(
        0,
        Order {
            kind: "aid_gift",
            subject: Some(player),
            verb: Some("TRIBUTE".to_string()),
            pos: Some((gift.gold as i32, 0)),
        },
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use civvis::mirror::{StateAttitudeRules, StateOpinionModifier};

    fn rival(player: usize, mood: &str, opinion: f64) -> StateRival {
        StateRival {
            player,
            military: 500.0,
            diplomatic_state: Some(format!("DIPLO_STATE_{mood}")),
            opinion_modifiers: Some(vec![StateOpinionModifier {
                text: "First impressions of you".into(),
                score: opinion,
            }]),
            ..StateRival::default()
        }
    }

    fn rhai(gold: i64, rivals: Vec<StateRival>) -> StateSnapshot {
        StateSnapshot {
            turn: 60,
            gold,
            gold_per_turn: Some(6.0),
            military: 200.0,
            rivals,
            attitude_rules: Some(StateAttitudeRules {
                unfriendly_warms_at: Some(10.0),
                neutral_cools_to: Some(0.0),
                neutral_warms_from: Some(-5.0),
                gold_per_point: Some(30.0),
            }),
            ..StateSnapshot::default()
        }
    }

    fn sent(state: &StateSnapshot) -> Result<(usize, i64), &'static str> {
        choose(state, |_| false).map(|gift| (gift.player, gift.gold))
    }

    #[test]
    fn a_gift_goes_only_where_it_crosses_the_hosts_line() {
        // Three points short of +10, at 30 Gold a point and a seventh over.
        assert_eq!(
            sent(&rhai(300, vec![rival(1, "UNFRIENDLY", 7.0)])),
            Ok((1, 110))
        );
        // Four points short: no gift buys more than three here.
        assert!(sent(&rhai(300, vec![rival(1, "UNFRIENDLY", 6.0)])).is_err());
        // The older pickers paid this one 50 Gold toward +7.
        let far = rhai(300, vec![rival(1, "UNFRIENDLY", 2.0)]);
        assert_eq!(sent(&far), Err("friend_gift_hold:none_in_reach"));
        assert!(sent(&rhai(100, vec![rival(1, "UNFRIENDLY", 7.0)])).is_err());
        assert!(sent(&rhai(300, vec![rival(1, "DENOUNCED", 7.0)])).is_err());
        // Shipped rules: the same rival is over its line already.
        let mut shipped = rhai(300, vec![rival(1, "UNFRIENDLY", 2.0)]);
        shipped.attitude_rules = Some(StateAttitudeRules {
            unfriendly_warms_at: Some(5.0),
            neutral_cools_to: Some(5.0),
            neutral_warms_from: Some(-5.0),
            gold_per_point: Some(10.0),
        });
        assert_eq!(sent(&shipped), Ok((1, 40)));
        // Ten points at the shipped price, and not eleven.
        shipped.rivals = vec![rival(1, "UNFRIENDLY", -5.0)];
        assert_eq!(sent(&shipped), Ok((1, 120)));
        shipped.rivals = vec![rival(1, "UNFRIENDLY", -6.0)];
        assert!(sent(&shipped).is_err());
        shipped.attitude_rules = None;
        assert_eq!(sent(&shipped), Err("friend_gift_hold:no_rules"));
    }

    #[test]
    fn a_neutral_rival_goes_first_and_past_the_cooling_line_when_it_can() {
        let cold = rival(1, "UNFRIENDLY", 9.0);
        let met = rival(2, "NEUTRAL", -2.0);
        assert_eq!(
            sent(&rhai(300, vec![cold.clone(), met.clone()])),
            Ok((2, 110))
        );
        // Not enough for +1 and already over -5: the Unfriendly one instead.
        assert_eq!(sent(&rhai(100, vec![cold, met])), Ok((1, 40)));
        // From -7 the cooling line is out of one gift's reach; -5 may warm.
        assert_eq!(
            sent(&rhai(300, vec![rival(2, "NEUTRAL", -7.0)])),
            Ok((2, 70))
        );
        // From -3 one gift reaches 0, where a Neutral rival may still cool.
        assert!(sent(&rhai(300, vec![rival(2, "NEUTRAL", -3.0)])).is_err());
        assert!(sent(&rhai(300, vec![rival(2, "NEUTRAL", 1.0)])).is_err());
    }

    #[test]
    fn a_gift_waits_out_a_deficit_a_paid_rival_and_a_weaker_one() {
        let mut state = rhai(300, vec![rival(1, "UNFRIENDLY", 7.0)]);
        assert!(choose(&state, |player| player == 1).is_err());
        state.gold_per_turn = Some(-1.0);
        assert_eq!(sent(&state), Err("friend_gift_hold:deficit"));
        state.gold_per_turn = Some(1.0);
        state.military = 600.0;
        assert!(sent(&state).is_err());
        state.military = 200.0;
        state.rivals[0]
            .opinion_modifiers
            .as_mut()
            .unwrap()
            .push(StateOpinionModifier {
                text: "Favorable trade deals to them".into(),
                score: 1.0,
            });
        assert!(sent(&state).is_err());
    }

    #[test]
    fn a_gift_never_shares_its_frame_with_a_session_to_that_rival() {
        let order = |kind: &'static str, subject: i64| Order {
            kind,
            subject: Some(subject),
            verb: None,
            pos: None,
        };
        let gift = |neutral| Gift {
            player: 2,
            gold: 80,
            neutral,
        };
        for kind in ["delegation", "friendship", "sell", "peace"] {
            let mut orders = vec![order(kind, 2)];
            assert!(append(gift(true), &mut orders).is_err(), "{kind}");
            assert_eq!(orders.len(), 1);
            assert!(append(gift(true), &mut vec![order(kind, 3)]).is_ok());
        }
        let mut orders = vec![order("produce", 7), order("luxury_market", 3)];
        assert!(append(gift(false), &mut orders).is_err());
        assert!(append(gift(true), &mut orders).is_ok());
        let kinds: Vec<_> = orders.iter().map(|order| order.kind).collect();
        assert_eq!(kinds, ["aid_gift", "produce"], "first, and no market round");
        assert_eq!(orders[0].verb.as_deref(), Some("TRIBUTE"));
        assert_eq!(orders[0].pos, Some((80, 0)));
    }
}
