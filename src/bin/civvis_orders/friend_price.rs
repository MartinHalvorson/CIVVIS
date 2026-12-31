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
//!
//! `friend-gift-grants-borders` (opt-in): the same deal also grants our Open
//! Borders, once Early Empire is known. The host scores them +3
//! ([`BORDERS_OPINION`]) and they cost no Gold, so the gift reaches six points
//! and pays only for those the borders leave. Counted on the boards of the
//! same 98 games, one deal a rival in 30 turns: 0.22 friends a game by turn 60
//! at Emperor and above against 0.04 for Gold alone, 0.73 against 0.16 by turn
//! 100. No borders were ever granted outside an alliance, so what a Neutral or
//! an Unfriendly rival answers is unknown; both sold us theirs (5 of 5 and 42
//! of 46). The deal goes through a session (`TRIBUTE_BORDERS` in the mod): the
//! host answered no agreement sent without one.
//!
//! **A gift we cannot pay at once is paid by the turn** ([`instalments`], under
//! the same gene). In 37 hotseat games of 2026-12-22 to 12-29 our seats met 343
//! RHAI rivals while Neutral and read them again a turn later. Of the 168 that
//! ended the meeting at -6 to 0, 87 were Unfriendly or worse by then; of the 27
//! above 0, none. And at the ten-player table, of the 182 wars RHAI opened on
//! our seats nine were opened by a friend, an ally or a Friendly rival. The
//! median seat had 19 Gold at a meeting before turn 60, so the 110 Gold for
//! three points was hardly ever there. It did have 7 to 12 Gold a turn, and the
//! deal screen sells by the turn too.
//! The Delegation (+3) was missed in 92 of the 324 meetings from turn 15 on, so
//! until every rival is met the plan leaves [`MEETING_GOLD`] in hand.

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

/// Opinion the host adds while we grant a rival Open Borders at peace
/// (`Leaders.xml`: `STANDARD_DIPLOMATIC_OPEN_BORDERS`, `InitialValue` 3). It
/// read +3 the same turn on all 33 grants of 2026-12-20 to 22.
const BORDERS_OPINION: f64 = 3.0;
/// Gold a turn is counted at this many turns of the thirty a deal runs: a
/// payment by the turn is worth less to the host than the same Gold today.
const INSTALMENT_TURNS: f64 = 20.0;
/// Of our income, the part a gift by the turn may take.
const INSTALMENT_SHARE: f64 = 0.5;
/// Gold beside a grant that needs none. RHAI values our borders at 0 from
/// Neutral and -5 from Unfriendly (`RH_Diplomacy.xml`, `Worth`).
const BORDERS_GOLD: i64 = 10;

/// A Delegation and the token beside our borders.
const MEETING_GOLD: i64 = 35;
/// Raw turns on which it is kept. Before them a first Builder or Settler is
/// worth more; after them the treasury holds as much anyway.
const MEETING_TURNS: std::ops::RangeInclusive<u32> = 15..=100;

/// The Gold the plan leaves in hand for the rival we may meet this turn. None
/// at war or in deficit, and none beside a Neutral rival: that is the meeting
/// the Gold was kept for.
pub(super) fn kept_for_a_meeting(state: &StateSnapshot, unmet: bool) -> i64 {
    let spends = state.rivals.iter().any(|rival| {
        rival.at_war || rival.diplomatic_state.as_deref() == Some("DIPLO_STATE_NEUTRAL")
    });
    let kept = unmet
        && !spends
        && state.attitude_rules.is_some()
        && state.gold_per_turn.is_some_and(|income| income >= 0.0)
        && MEETING_TURNS.contains(&state.turn);
    if kept {
        MEETING_GOLD.min(state.gold.max(0))
    } else {
        0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Gift {
    /// The host's player number.
    pub player: usize,
    pub gold: i64,
    /// Gold a turn for thirty turns, when `gold` cannot be paid at once.
    pub per_turn: i64,
    pub neutral: bool,
    /// Our Open Borders go with the Gold.
    pub borders: bool,
}

fn whole_gift(points: f64, gold_per_point: f64) -> i64 {
    ((points.ceil() * gold_per_point * GIFT_MARGIN / 10.0).ceil() as i64 * 10)
        .max(super::TRIBUTE_MIN_GOLD)
}

/// The Gold a turn that buys `points`, or `None` when it is more than our income
/// can carry.
fn instalments(points: f64, gold_per_point: f64, income: f64) -> Option<i64> {
    let gold = points.ceil() * gold_per_point * GIFT_MARGIN;
    let per_turn = (gold / INSTALMENT_TURNS).ceil();
    (per_turn <= income * INSTALMENT_SHARE).then_some(per_turn as i64)
}

/// Whether `rival` is an active Culture-victory contender whom granting our
/// Open Borders (+25% rival Tourism multiplier for 30 turns) would accelerate.
fn rival_is_culture_borders_threat(state: &StateSnapshot, rival: &StateRival) -> bool {
    if rival.culture_turns_to_victory.is_finite()
        && rival.culture_turns_to_victory > 0.0
        && rival.culture_turns_to_victory <= 45.0
    {
        return true;
    }
    let (min_tourists, min_pressure) = if state.seat.bbg == Some(true) {
        (12.0, 20.0)
    } else {
        (25.0, 35.0)
    };
    if rival.foreign_tourists.is_finite() && rival.foreign_tourists >= min_tourists {
        if let Some(req) = rival.culture_tourists_required.filter(|&req| req > 0) {
            if rival.foreign_tourists * 100.0 >= (req as f64) * min_pressure {
                return true;
            }
        }
    }
    false
}

/// Whether `rival` is a Firaxis AI seat whose DiplomaticAI actually scores
/// one-sided opinion gifts (`STANDARD_DIPLOMATIC_ONE_SIDED_TRADES`). Human
/// players and fellow CIVVIS seats ignore Firaxis opinion thresholds.
pub(super) fn tribute_target(state: &StateSnapshot, rival: &StateRival) -> bool {
    rival.person != Some(true)
        && rival.fellow_seat != Some(true)
        && super::hotseat_deals::answers_asks(state, rival.player)
}

/// The gift this frame's board calls for, or why none. `tried` names the
/// rivals already sent one lately; `grants_borders` is
/// `friend-gift-grants-borders`.
pub(super) fn choose(
    state: &StateSnapshot,
    grants_borders: bool,
    tried: impl Fn(usize) -> bool,
) -> Result<Gift, &'static str> {
    if state.seat.no_trading_all == Some(true) || state.seat.no_trading_gold == Some(true) {
        return Err("friend_gift_hold:trade_banned");
    }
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
    let grants_borders = grants_borders
        && state.seat.no_trading_agreements != Some(true)
        && state
            .civics
            .iter()
            .any(|civic| civic == "CIVIC_EARLY_EMPIRE");
    let deficit = state.gold_per_turn.is_some_and(|income| income < 0.0);
    if deficit && !grants_borders {
        return Err("friend_gift_hold:deficit");
    }
    let points_max = (GIFT_GOLD_COUNTED / price).floor();
    let gift = |rival: &StateRival| -> Option<Gift> {
        if rival.at_war
            || rival.military <= state.military
            || tried(rival.player)
            || !tribute_target(state, rival)
        {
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
        let borders = grants_borders
            && rival.open_borders_granted == Some(false)
            && !rival_is_culture_borders_threat(state, rival);
        // Past the cooling line first; else the least that may still warm.
        let aims = if neutral {
            [Some(cools_to + 1.0), Some(warms_from)]
        } else {
            [Some(warms_at), None]
        };
        aims.into_iter().flatten().find_map(|aim| {
            let short = aim - total;
            let points = if borders {
                short - BORDERS_OPINION
            } else {
                short
            };
            if short <= 0.0 || points > points_max {
                return None;
            }
            let gold = if points <= 0.0 {
                BORDERS_GOLD.min(state.gold)
            } else {
                whole_gift(points, price)
            };
            let affordable = gold > 0 && gold <= state.gold && (points <= 0.0 || !deficit);
            let gift = Gift {
                player: rival.player,
                gold,
                per_turn: 0,
                neutral,
                borders,
            };
            if affordable {
                return Some(gift);
            }
            // A Neutral rival's reading is gone next turn; the Gold is not.
            let income = state.gold_per_turn.unwrap_or(0.0);
            (neutral && borders && points > 0.0)
                .then(|| instalments(points, price, income))
                .flatten()
                .map(|per_turn| Gift {
                    gold: 0,
                    per_turn,
                    ..gift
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
/// waits. A sale or purchase with that Neutral rival gives way too when our
/// borders are in the gift: on 3 of 55 recorded boards it held the gift that
/// the friendship ask was already waiting for, and neither went.
pub(super) fn append(gift: Gift, orders: &mut Vec<Order>) -> Result<(), &'static str> {
    let player = gift.player as i64;
    let market = |order: &Order| matches!(order.kind, "luxury_market" | "favor_market");
    let gives_way = |order: &Order| {
        market(order)
            || gift.neutral
                && gift.borders
                && order.subject == Some(player)
                && matches!(order.kind, "sell" | "buy")
    };
    if orders.iter().any(|order| {
        order.subject == Some(player)
            && !gives_way(order)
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
        orders.retain(|order| !gives_way(order));
    } else if orders.iter().any(market) {
        return Err("friend_gift_hold:deal_in_flight");
    }
    orders.insert(
        0,
        Order {
            kind: "aid_gift",
            subject: Some(player),
            verb: Some(
                if gift.borders {
                    "TRIBUTE_BORDERS"
                } else {
                    "TRIBUTE"
                }
                .to_string(),
            ),
            pos: Some((gift.gold as i32, gift.per_turn as i32)),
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
        choose(state, false, |_| false).map(|gift| (gift.player, gift.gold))
    }

    /// The gift with `friend-gift-grants-borders` on: Gold, and whether our
    /// borders go with it.
    fn sent_with_borders(state: &StateSnapshot) -> Result<(i64, bool), &'static str> {
        choose(state, true, |_| false).map(|gift| (gift.gold, gift.borders))
    }

    fn borders_open_to_grant(gold: i64, mood: &str, opinion: f64) -> StateSnapshot {
        let mut state = rhai(gold, vec![rival(1, mood, opinion)]);
        state.civics = vec!["CIVIC_EARLY_EMPIRE".into()];
        state.rivals[0].open_borders_granted = Some(false);
        state
    }

    #[test]
    fn our_borders_carry_three_of_the_points() {
        let board = borders_open_to_grant;
        // Over the cooling line on the borders alone, with a token of Gold.
        assert_eq!(
            sent_with_borders(&board(300, "NEUTRAL", -2.0)),
            Ok((10, true))
        );
        assert_eq!(sent_with_borders(&board(4, "NEUTRAL", -2.0)), Ok((4, true)));
        assert!(sent_with_borders(&board(0, "NEUTRAL", -2.0)).is_err());
        // Six points short: Gold buys the three the borders leave.
        assert_eq!(
            sent_with_borders(&board(300, "NEUTRAL", -5.0)),
            Ok((110, true))
        );
        assert_eq!(
            sent_with_borders(&board(300, "UNFRIENDLY", 4.0)),
            Ok((110, true))
        );
        assert!(sent_with_borders(&board(300, "UNFRIENDLY", 3.0)).is_err());
        assert_eq!(
            sent_with_borders(&board(20, "UNFRIENDLY", 7.0)),
            Ok((10, true))
        );
        // The Gold for +1 is not there, and six Gold a turn carry no more than
        // three of it: the borders alone reach -5.
        assert_eq!(
            sent_with_borders(&board(50, "NEUTRAL", -8.0)),
            Ok((10, true))
        );
        // A grant that crosses no line is not sent.
        assert!(sent_with_borders(&board(50, "NEUTRAL", -5.0)).is_err());
        assert!(sent_with_borders(&board(300, "NEUTRAL", -12.0)).is_err());
        assert!(sent_with_borders(&board(300, "NEUTRAL", 1.0)).is_err());
    }

    #[test]
    fn a_gift_beyond_our_gold_is_paid_by_the_turn() {
        let gift = |gold: i64, income: f64, mood: &str, opinion: f64| {
            let mut state = borders_open_to_grant(gold, mood, opinion);
            state.gold_per_turn = Some(income);
            choose(&state, true, |_| false).map(|gift| (gift.gold, gift.per_turn, gift.borders))
        };
        // From -3 the borders leave one point: two Gold a turn, of six.
        assert_eq!(gift(20, 6.0, "NEUTRAL", -3.0), Ok((0, 2, true)));
        assert_eq!(gift(20, 12.0, "NEUTRAL", -5.0), Ok((0, 6, true)));
        // The Gold is there: it is paid at once.
        assert_eq!(gift(110, 12.0, "NEUTRAL", -5.0), Ok((110, 0, true)));
        // More than half of what we make, or a deficit.
        assert!(gift(20, 11.0, "NEUTRAL", -5.0).is_err());
        assert!(gift(20, -1.0, "NEUTRAL", -3.0).is_err());
        // The borders alone are a gift already.
        assert_eq!(gift(20, 12.0, "NEUTRAL", -2.0), Ok((10, 0, true)));
        // An Unfriendly rival is as cold next turn: that gift waits for its Gold.
        assert!(gift(20, 30.0, "UNFRIENDLY", 5.0).is_err());
        // Without our borders in it the gift is Gold at once, as it was.
        let mut state = borders_open_to_grant(20, "NEUTRAL", -2.0);
        state.gold_per_turn = Some(30.0);
        assert!(choose(&state, false, |_| false).is_err());
        let orders = &mut Vec::new();
        let monthly = Gift {
            player: 2,
            gold: 0,
            per_turn: 6,
            neutral: true,
            borders: true,
        };
        assert!(append(monthly, orders).is_ok());
        assert_eq!(orders[0].pos, Some((0, 6)));
    }

    #[test]
    fn the_meeting_gold_is_kept_until_the_last_rival_is_met() {
        let mut state = rhai(60, vec![rival(1, "UNFRIENDLY", -6.0)]);
        state.turn = 30;
        assert_eq!(kept_for_a_meeting(&state, true), 35);
        assert_eq!(kept_for_a_meeting(&state, false), 0);
        for turn in [14, 101] {
            let other = StateSnapshot {
                turn,
                ..state.clone()
            };
            assert_eq!(kept_for_a_meeting(&other, true), 0, "turn {turn}");
        }
        let mut poor = state.clone();
        poor.gold = 12;
        assert_eq!(kept_for_a_meeting(&poor, true), 12);
        poor.gold_per_turn = Some(-1.0);
        assert_eq!(kept_for_a_meeting(&poor, true), 0);
        // The meeting itself, and a war, spend it.
        let mut met = state.clone();
        met.rivals.push(rival(2, "NEUTRAL", -8.0));
        assert_eq!(kept_for_a_meeting(&met, true), 0);
        state.rivals[0].at_war = true;
        assert_eq!(kept_for_a_meeting(&state, true), 0);
    }

    #[test]
    fn borders_are_granted_only_when_they_can_be() {
        let ready = borders_open_to_grant(300, "NEUTRAL", -2.0);
        // Off, the same board is the Gold gift it always was.
        assert_eq!(sent(&ready), Ok((1, 110)));
        assert!(!choose(&ready, false, |_| false).unwrap().borders);
        // No Early Empire, or a grant that stands or was not read: Gold only.
        let mut early = ready.clone();
        early.civics.clear();
        assert_eq!(sent_with_borders(&early), Ok((110, false)));
        for granted in [Some(true), None] {
            let mut state = ready.clone();
            state.rivals[0].open_borders_granted = granted;
            assert_eq!(sent_with_borders(&state), Ok((110, false)));
        }
        // A deficit keeps the Gold, not the borders.
        let mut poor = ready.clone();
        poor.gold_per_turn = Some(-1.0);
        assert_eq!(sent_with_borders(&poor), Ok((10, true)));
        poor.rivals = borders_open_to_grant(300, "NEUTRAL", -5.0).rivals;
        assert!(sent_with_borders(&poor).is_err());
        let mut war = ready;
        war.rivals[0].at_war = true;
        assert!(sent_with_borders(&war).is_err());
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
        assert!(choose(&state, false, |player| player == 1).is_err());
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
            per_turn: 0,
            neutral,
            borders: false,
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
        let mut orders = Vec::new();
        let grant = Gift {
            borders: true,
            ..gift(true)
        };
        assert!(append(grant, &mut orders).is_ok());
        assert_eq!(orders[0].verb.as_deref(), Some("TRIBUTE_BORDERS"));
        // A sale to that Neutral rival waits a turn; the reading will not.
        let mut orders = vec![order("sell", 2), order("sell", 3)];
        assert!(append(grant, &mut orders).is_ok());
        let sold: Vec<_> = orders[1..].iter().map(|order| order.subject).collect();
        assert_eq!(sold, [Some(3)]);
        // An Unfriendly one keeps its mood, so there the gift waits.
        let cold = Gift {
            neutral: false,
            ..grant
        };
        assert!(append(cold, &mut vec![order("sell", 2)]).is_err());
        assert!(append(grant, &mut vec![order("delegation", 2)]).is_err());
    }

    #[test]
    fn tribute_skips_human_and_fellow_civvis_seats_but_keeps_firaxis_ai() {
        let mut person = rival(1, "NEUTRAL", -1.0);
        person.person = Some(true);
        let mut fellow = rival(2, "NEUTRAL", -1.0);
        fellow.fellow_seat = Some(true);
        let mapped_civvis = rival(3, "NEUTRAL", -1.0);
        let firaxis = rival(4, "NEUTRAL", -1.0);
        let mut state = rhai(200, vec![person, fellow, mapped_civvis, firaxis]);
        state.deals = Some(serde_json::json!({
            "v": 1,
            "counterparts": [
                {"player": 1, "kind": "person"},
                {"player": 2, "kind": "civvis"},
                {"player": 3, "kind": "civvis"},
                {"player": 4, "kind": "ai"}
            ],
            "incoming": [],
            "outgoing": []
        }));
        let picked = choose(&state, false, |_| false).expect("Firaxis rival remains eligible");
        assert_eq!(picked.player, 4);
        let mut solo = state.clone();
        solo.seat.computer = true;
        assert_eq!(
            choose(&solo, false, |_| false),
            Err("friend_gift_hold:none_in_reach"),
            "Single Player SoloSeat rivals skip Firaxis AI opinion tributes too"
        );
        state.rivals.pop();
        assert_eq!(
            choose(&state, false, |_| false),
            Err("friend_gift_hold:none_in_reach")
        );
    }

    #[test]
    fn culture_threat_withholds_open_borders_from_friend_gift() {
        let mut safe = rival(1, "NEUTRAL", -2.0);
        safe.open_borders_granted = Some(false);
        safe.foreign_tourists = 12.0;
        safe.culture_tourists_required = Some(100);

        let mut safe_state = rhai(200, vec![safe]);
        safe_state.civics.push("CIVIC_EARLY_EMPIRE".into());
        let safe_gift = choose(&safe_state, true, |_| false).expect("safe rival receives borders");
        assert!(safe_gift.borders);
        assert_eq!(safe_gift.gold, BORDERS_GOLD);

        // Once the rival reaches >= 35% of the required visitors (with >= 25 tourists),
        // we refuse to bundle our Open Borders (+25% rival Tourism) into the gift.
        let mut threat = rival(1, "NEUTRAL", -2.0);
        threat.open_borders_granted = Some(false);
        threat.foreign_tourists = 40.0;
        threat.culture_tourists_required = Some(100);
        let mut threat_state = rhai(200, vec![threat]);
        threat_state.civics.push("CIVIC_EARLY_EMPIRE".into());
        let gold_only =
            choose(&threat_state, true, |_| false).expect("falls back to Gold-only tribute");
        assert!(
            !gold_only.borders,
            "must never grant Open Borders to a >= 35% Culture-victory contender"
        );
        assert!(gold_only.gold > BORDERS_GOLD);

        // Likewise under BBG (20% threshold with >= 12 foreign tourists).
        let mut bbg_threat = rival(1, "NEUTRAL", -2.0);
        bbg_threat.open_borders_granted = Some(false);
        bbg_threat.foreign_tourists = 22.0;
        bbg_threat.culture_tourists_required = Some(100);
        let mut bbg_state = rhai(200, vec![bbg_threat]);
        bbg_state.seat.bbg = Some(true);
        bbg_state.civics.push("CIVIC_EARLY_EMPIRE".into());
        let bbg_gold_only =
            choose(&bbg_state, true, |_| false).expect("BBG 22% contender gets Gold-only tribute");
        assert!(!bbg_gold_only.borders);

        // Likewise when the host reports <= 45 turns until Culture victory.
        let mut eta_threat = rival(1, "NEUTRAL", -2.0);
        eta_threat.open_borders_granted = Some(false);
        eta_threat.culture_turns_to_victory = 28.0;
        let mut eta_state = rhai(200, vec![eta_threat]);
        eta_state.civics.push("CIVIC_EARLY_EMPIRE".into());
        let eta_gift = choose(&eta_state, true, |_| false).expect("Gold-only tribute on short ETA");
        assert!(!eta_gift.borders);
    }
}
