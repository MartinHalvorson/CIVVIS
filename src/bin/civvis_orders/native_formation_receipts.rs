//! Attribute a native Corps or Army tier change to one issued attempt.

use super::{order_identity, own_unit, HostOrderRefusals, IssuedOrder, OrderCheck, Verdict};
use civvis::mirror::StateSnapshot;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Attempt {
    frame: u32,
    actor: i64,
    tier: i32,
    owner: i32,
    partner: i64,
}

impl Attempt {
    fn for_order(frame: u32, order: &IssuedOrder) -> Option<Self> {
        if order.kind != "unit" {
            return None;
        }
        let tier = tier_for(order.verb.as_deref()?)?;
        let (owner, partner) = order.pos?;
        Some(Self {
            frame,
            actor: order.subject?,
            tier,
            owner,
            partner: i64::from(partner),
        })
    }

    fn for_refusal(event: &serde_json::Value, turn: u32) -> Option<(Self, &str)> {
        if event["kind"] != "order_refused"
            || event["ctx"] != "agent"
            || event["turn"].as_u64()? != u64::from(turn)
        {
            return None;
        }
        let tier = tier_for(event["verb"].as_str()?)?;
        let why = event["why"].as_str()?;
        if !(matches!(why, "formation_target_gone" | "throw")
            || (tier == 1 && matches!(why, "cannot_form_corps" | "unknown_cmd_FORM_CORPS"))
            || (tier == 2 && matches!(why, "cannot_form_army" | "unknown_cmd_FORM_ARMY")))
        {
            return None;
        }
        Some((
            Self {
                frame: event["frame"].as_u64()?.try_into().ok()?,
                actor: event["unit"].as_i64()?,
                tier,
                owner: event["x"].as_i64()?.try_into().ok()?,
                partner: event["y"].as_i64()?,
            },
            why,
        ))
    }

    fn is_local(self, state: &StateSnapshot) -> bool {
        self.owner >= 0 && self.owner == state.seat.local_player
    }

    fn is_ready(self, state: &StateSnapshot) -> bool {
        self.is_local(state)
            && known_tier(state, self.actor).is_some_and(|tier| tier < self.tier)
            && self.actor != self.partner
            && own_unit(state, self.partner).is_some()
    }

    fn landed(self, state: &StateSnapshot) -> bool {
        self.is_local(state)
            && known_tier(state, self.actor).is_some_and(|tier| tier >= self.tier)
            && own_unit(state, self.partner).is_none()
    }
}

fn tier_for(verb: &str) -> Option<i32> {
    match verb {
        "FORM_CORPS" => Some(1),
        "FORM_ARMY" => Some(2),
        _ => None,
    }
}

fn known_tier(state: &StateSnapshot, actor: i64) -> Option<i32> {
    own_unit(state, actor)?
        .formation
        .filter(|tier| (0..=2).contains(tier))
}

#[derive(Default)]
struct Submission {
    count: usize,
    ready: bool,
}

struct FirstReadback {
    observed_on: (u32, u32),
    unique_attempt: Option<Attempt>,
}

/// One seat turn's exact wire attempts, including unknown or missing boards.
#[derive(Default)]
pub(super) struct TurnAttempts {
    submitted: BTreeMap<Attempt, Submission>,
}

#[derive(Default)]
pub(super) struct Resolved(BTreeMap<Attempt, Verdict>);

impl Resolved {
    pub(super) fn verdict(&self, frame: u32, order: &IssuedOrder) -> Option<Verdict> {
        if order.kind != "unit" || order.verb.as_deref().and_then(tier_for).is_none() {
            return None;
        }
        Some(
            Attempt::for_order(frame, order)
                .and_then(|key| self.0.get(&key).cloned())
                .unwrap_or(Verdict::Unverifiable),
        )
    }
}

impl TurnAttempts {
    pub(super) fn record(
        &mut self,
        frame: u32,
        orders: &[IssuedOrder],
        before: Option<&StateSnapshot>,
    ) {
        for key in orders
            .iter()
            .filter_map(|order| Attempt::for_order(frame, order))
        {
            let submission = self.submitted.entry(key).or_default();
            submission.count += 1;
            submission.ready |=
                before.is_some_and(|board| board.frame == frame && key.is_ready(board));
        }
    }

    pub(super) fn resolve(
        &self,
        turn: u32,
        after: &StateSnapshot,
        states: &[StateSnapshot],
        evidence: &[serde_json::Value],
    ) -> Resolved {
        if self.submitted.is_empty() {
            return Resolved::default();
        }
        let refusals: BTreeMap<_, _> = evidence
            .iter()
            .filter_map(|event| Attempt::for_refusal(event, turn))
            .collect();
        let next = (turn.checked_add(1) == Some(after.turn)).then_some(after);
        let mut earliest: BTreeMap<(i64, i32), FirstReadback> = BTreeMap::new();
        let mut verdicts = BTreeMap::new();
        for (&key, submission) in &self.submitted {
            // Two identical wire rows in one frame have no native ordinal.
            // A single refusal (or one later combine) cannot settle both.
            if let Some(why) = refusals.get(&key).filter(|_| submission.count == 1) {
                verdicts.insert(key, Verdict::Failed(format!("host_refused_{why}")));
                continue;
            }
            if !submission.ready {
                continue;
            }
            let proof = states
                .iter()
                .filter(|board| board.turn == turn && board.frame > key.frame)
                .chain(next)
                .filter(|board| key.landed(board))
                .map(|board| (board.turn, board.frame))
                .min();
            let Some(when) = proof else {
                if submission.count == 1
                    && next.is_some_and(|board| {
                        key.is_local(board)
                            && known_tier(board, key.actor).is_some_and(|tier| tier < key.tier)
                    })
                {
                    verdicts.insert(
                        key,
                        Verdict::Failed("military_formation_tier_too_low".into()),
                    );
                }
                continue;
            };
            let unique = (submission.count == 1).then_some(key);
            let best = earliest
                .entry((key.actor, key.tier))
                .or_insert(FirstReadback {
                    observed_on: when,
                    unique_attempt: unique,
                });
            if when < best.observed_on {
                best.observed_on = when;
                best.unique_attempt = unique;
            } else if when == best.observed_on && best.unique_attempt != unique {
                best.unique_attempt = None;
            }
        }
        let mut consumption = BTreeMap::<(i32, i64), Option<Attempt>>::new();
        // One actor can cross each tier once, and a consumed partner cannot
        // verify orders by two actors. Leave ties unknown instead of picking
        // a winner by iteration order or counting one native event twice.
        for winner in earliest
            .into_values()
            .filter_map(|best| best.unique_attempt)
        {
            consumption
                .entry((winner.owner, winner.partner))
                .and_modify(|entry| *entry = None)
                .or_insert(Some(winner));
        }
        for winner in consumption.into_values().flatten() {
            verdicts.insert(winner, Verdict::Verified);
        }
        Resolved(verdicts)
    }
}

/// Keep the refused attempt visible on the ledger, but do not train a
/// cooldown against the identical combine that this turn also proved worked.
pub(super) fn observe_refusals(refusals: &mut HostOrderRefusals, checks: &[OrderCheck], turn: u32) {
    let completed = checks
        .iter()
        .filter(|check| {
            check.verdict == Verdict::Verified && Attempt::for_order(0, &check.order).is_some()
        })
        .map(|check| order_identity(&check.order))
        .collect::<std::collections::BTreeSet<_>>();
    let overruled = |check: &OrderCheck| {
        matches!(check.verdict, Verdict::Failed(_))
            && Attempt::for_order(0, &check.order).is_some()
            && completed.contains(&order_identity(&check.order))
    };
    if !completed.is_empty() && checks.iter().any(overruled) {
        let feedback: Vec<_> = checks
            .iter()
            .filter(|check| !overruled(check))
            .cloned()
            .collect();
        refusals.observe(&feedback, turn);
    } else {
        refusals.observe(checks, turn);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use civvis::mirror::{Seat, StateUnit};
    use serde_json::json;

    fn form(actor: i64, partner: i32, verb: &str) -> IssuedOrder {
        IssuedOrder {
            kind: "unit".into(),
            subject: Some(actor),
            verb: Some(verb.into()),
            pos: Some((0, partner)),
        }
    }

    fn board(turn: u32, frame: u32, units: &[(i64, i32)]) -> StateSnapshot {
        StateSnapshot {
            turn,
            frame,
            seat: Seat {
                local_player: 0,
                ..Seat::default()
            },
            units: units
                .iter()
                .map(|&(id, formation)| StateUnit {
                    id,
                    formation: Some(formation),
                    ..StateUnit::default()
                })
                .collect(),
            ..StateSnapshot::default()
        }
    }

    fn shaka_refusal(frame: u32) -> serde_json::Value {
        json!({
            "kind": "order_refused", "ctx": "agent", "turn": 89, "frame": frame,
            "unit": 1245195, "verb": "FORM_CORPS", "x": 0, "y": 1507343,
            "why": "formation_target_gone"
        })
    }

    #[test]
    fn a_refused_replay_never_inherits_the_earlier_success_or_poison_its_memory() {
        // Native Shaka T9 t89, actor and donor unchanged in f1 and raised only in f2.
        let corps = form(1245195, 1507343, "FORM_CORPS");
        let mut attempts = TurnAttempts::default();
        let stale = [(1245195, 0), (1507343, 0)];
        for frame in 0..=1 {
            attempts.record(
                frame,
                std::slice::from_ref(&corps),
                Some(&board(89, frame, &stale)),
            );
        }
        let verdicts = attempts.resolve(
            89,
            &board(90, 0, &[(1245195, 1)]),
            &[board(89, 2, &[(1245195, 1)])],
            &[shaka_refusal(1)],
        );
        assert_eq!(verdicts.verdict(0, &corps), Some(Verdict::Verified));
        let refused = Verdict::Failed("host_refused_formation_target_gone".into());
        assert_eq!(verdicts.verdict(1, &corps), Some(refused.clone()));
        let checks = vec![
            OrderCheck {
                order: corps.clone(),
                verdict: Verdict::Verified,
            },
            OrderCheck {
                order: corps.clone(),
                verdict: refused,
            },
        ];
        let mut refusals = HostOrderRefusals::default();
        observe_refusals(&mut refusals, &checks, 89);
        assert!(!refusals.failed_on.contains_key(&order_identity(&corps)));
        observe_refusals(&mut refusals, &checks[1..], 90);
        assert_eq!(refusals.failed_on.get(&order_identity(&corps)), Some(&90));
    }

    #[test]
    fn an_ambiguous_refusal_does_not_pick_a_successful_attempt() {
        let corps = form(1245195, 1507343, "FORM_CORPS");
        let mut attempts = TurnAttempts::default();
        let stale = [(1245195, 0), (1507343, 0)];
        for frame in 0..=1 {
            attempts.record(
                frame,
                std::slice::from_ref(&corps),
                Some(&board(89, frame, &stale)),
            );
        }
        let after = board(90, 0, &[(1245195, 1)]);
        for (key, wrong) in [
            ("ctx", json!("other")),
            ("turn", json!(90)),
            ("frame", json!(2)),
            ("unit", json!(1)),
            ("verb", json!("FORM_ARMY")),
            ("x", json!(2)),
            ("y", json!(1)),
        ] {
            let mut refusal = shaka_refusal(1);
            refusal[key] = wrong;
            let verdicts = attempts.resolve(89, &after, &[], &[refusal]);
            assert_eq!(
                verdicts.verdict(0, &corps),
                Some(Verdict::Unverifiable),
                "{key}"
            );
            assert_eq!(
                verdicts.verdict(1, &corps),
                Some(Verdict::Unverifiable),
                "{key}"
            );
        }
    }

    #[test]
    fn two_identical_rows_on_one_frame_have_no_attempt_ordinal() {
        let corps = form(1245195, 1507343, "FORM_CORPS");
        let mut attempts = TurnAttempts::default();
        attempts.record(
            0,
            &[corps.clone(), corps.clone()],
            Some(&board(89, 0, &[(1245195, 0), (1507343, 0)])),
        );
        let verdicts =
            attempts.resolve(89, &board(90, 0, &[(1245195, 1)]), &[], &[shaka_refusal(0)]);
        assert_eq!(verdicts.verdict(0, &corps), Some(Verdict::Unverifiable));
    }

    #[test]
    fn same_turn_proof_survives_later_death_and_records_later_army_separately() {
        let corps = form(10, 11, "FORM_CORPS");
        let army = form(10, 12, "FORM_ARMY");
        let before = board(55, 0, &[(10, 0), (11, 0), (12, 0)]);
        let a_corps = board(55, 1, &[(10, 1), (12, 0)]);
        let an_army = board(55, 2, &[(10, 2)]);
        let mut attempts = TurnAttempts::default();
        attempts.record(0, std::slice::from_ref(&corps), Some(&before));
        attempts.record(1, std::slice::from_ref(&army), Some(&a_corps));
        let verdicts = attempts.resolve(55, &board(56, 0, &[]), &[an_army, a_corps], &[]);
        assert_eq!(verdicts.verdict(0, &corps), Some(Verdict::Verified));
        assert_eq!(verdicts.verdict(1, &army), Some(Verdict::Verified));
    }

    #[test]
    fn retains_true_short_tier_failure_but_not_preexisting_tiers_or_unchanged_partners() {
        let corps = form(10, 11, "FORM_CORPS");
        for (before, after, expected) in [
            (
                &[(10, 0), (11, 0)][..],
                &[(10, 0), (11, 0)][..],
                Verdict::Failed("military_formation_tier_too_low".into()),
            ),
            (
                &[(10, 0), (11, 0)][..],
                &[(10, 1), (11, 0)][..],
                Verdict::Unverifiable,
            ),
            (
                &[(10, 1), (11, 0)][..],
                &[(10, 1)][..],
                Verdict::Unverifiable,
            ),
            (&[(10, 0)][..], &[(10, 1)][..], Verdict::Unverifiable),
            (
                &[(10, -1), (11, 0)][..],
                &[(10, 1)][..],
                Verdict::Unverifiable,
            ),
        ] {
            let mut attempts = TurnAttempts::default();
            attempts.record(0, std::slice::from_ref(&corps), Some(&board(55, 0, before)));
            let verdicts = attempts.resolve(55, &board(56, 0, after), &[], &[]);
            assert_eq!(verdicts.verdict(0, &corps), Some(expected));
        }
    }

    #[test]
    fn donor_contention_and_wrong_seat_remain_unverifiable() {
        let a = form(10, 12, "FORM_CORPS");
        let b = form(11, 12, "FORM_CORPS");
        let mut attempts = TurnAttempts::default();
        attempts.record(
            0,
            &[a.clone(), b.clone()],
            Some(&board(55, 0, &[(10, 0), (11, 0), (12, 0)])),
        );
        let after = board(56, 0, &[(10, 1), (11, 1)]);
        let verdicts = attempts.resolve(55, &after, &[], &[]);
        assert_eq!(verdicts.verdict(0, &a), Some(Verdict::Unverifiable));
        assert_eq!(verdicts.verdict(0, &b), Some(Verdict::Unverifiable));
        let mut after = board(56, 0, &[(10, 1), (11, 0)]);
        after.seat.local_player = 1;
        let verdicts = attempts.resolve(55, &after, &[], &[]);
        assert_eq!(verdicts.verdict(0, &a), Some(Verdict::Unverifiable));
        assert_eq!(verdicts.verdict(0, &form(10, 12, "ENTER_FORMATION")), None);
    }

    #[test]
    fn live_settlement_emits_one_native_combine_receipt_and_one_named_refusal() {
        use super::super::{settle_pending_orders, PendingOrders};
        let events = std::env::temp_dir().join(format!(
            "civvis-native-formation-receipt-{}.jsonl",
            std::process::id()
        ));
        let log = shaka_refusal(1).to_string().replace(':', ": ") + "\n";
        std::fs::write(&events, log).unwrap();
        let corps = form(1245195, 1507343, "FORM_CORPS");
        let mut pending = (0..=1)
            .map(|frame| PendingOrders {
                turn: 89,
                frame,
                orders: vec![corps.clone()],
                before: board(89, frame, &[(1245195, 0), (1507343, 0)]),
            })
            .collect();
        let mut refusals = HostOrderRefusals::default();
        let rows = settle_pending_orders(
            &mut pending,
            &events,
            &board(90, 0, &[(1245195, 1)]),
            &civvis::mirror::Snapshot::from_chunks(&[]),
            &mut refusals,
        );
        std::fs::remove_file(events).unwrap();
        assert!(pending.is_empty());
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].kind, "order_verified");
        assert_eq!(rows[1].kind, "order_failed");
        assert_eq!(
            rows[1].verb.as_deref(),
            Some("unit:FORM_CORPS host_refused_formation_target_gone")
        );
        assert_eq!(
            rows[2].verb.as_deref(),
            Some("issued=2 verified=1 failed=1 unverifiable=0")
        );
        assert!(!refusals.failed_on.contains_key(&order_identity(&corps)));
    }
}
