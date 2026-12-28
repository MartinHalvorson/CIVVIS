//! A coalition invitation is a proposal to the partner. It is never a
//! declaration against either player. Only the host can conclude the deal.
use super::Order;
use civvis::ai::AdvancedAi;
use civvis::mirror::{self, LiveMirror, StateSnapshot};
use civvis::trade_decider::board::IncomingDeal;

pub(super) fn invite(
    mirror: &LiveMirror,
    state: &StateSnapshot,
    partner: usize,
    target: usize,
) -> Option<Order> {
    let majors = mirror::modeled_major_player_count(&mirror.game);
    let other = mirror::host_rival_for_seat(state, partner, majors)?;
    let rival = mirror::host_rival_for_seat(state, target, majors)?;
    if partner == 0
        || target == 0
        || other.player == rival.player
        || other.at_war
        || rival.at_war
        || !other.joint_war_targets.contains(&rival.player)
    {
        return None;
    }
    Some(Order {
        kind: "joint_war",
        subject: Some(other.player as i64),
        verb: Some(rival.player.to_string()),
        pos: None,
    })
}

/// The barter reader deliberately ignores unrecognized fields. For a war
/// commitment require exactly one agreement in the original proposal, with
/// the target and war type that the mod also includes in its deal ID.
pub(super) fn invited_target(state: &StateSnapshot, deal: &IncomingDeal) -> Option<usize> {
    let [term] = deal.terms.get.as_slice() else {
        return None;
    };
    if term.kind != "AGREEMENT"
        || term.name.as_deref() != Some("JOINT_WAR")
        || !deal.terms.give.is_empty()
        || !matches!(deal.from_kind.as_str(), "civvis" | "person")
        || deal.counter_of.is_some()
    {
        return None;
    }
    let mut offers = state
        .deals
        .as_ref()?
        .get("incoming")?
        .as_array()?
        .iter()
        .filter(|item| item["from"].as_u64() == Some(deal.from as u64));
    let offer = offers.next()?;
    if offers.next().is_some()
        || offer["id"].as_i64()? != deal.id
        || !offer["give"].as_array()?.is_empty()
    {
        return None;
    }
    let [item] = offer["get"].as_array()?.as_slice() else {
        return None;
    };
    if item["type"] != "AGREEMENT"
        || item["name"] != "JOINT_WAR"
        || item["duration"].as_i64()? < 0
        || !offer["counter_of"].is_null()
    {
        return None;
    }
    item["war_type"].as_i64()?;
    let target = usize::try_from(item["target"].as_u64()?).ok()?;
    (deal.from != target
        && [deal.from, target]
            .iter()
            .all(|&pid| state.rivals.iter().any(|r| r.player == pid && !r.at_war)))
    .then_some(target)
}

pub(super) fn welcome(
    ai: &AdvancedAi,
    mirror: &LiveMirror,
    state: &StateSnapshot,
    from: usize,
    target: usize,
) -> bool {
    let seats =
        mirror::host_major_seat_map(state, mirror::modeled_major_player_count(&mirror.game));
    match (seats.get(&from), seats.get(&target)) {
        (Some(&other), Some(&rival)) => ai.welcomes_joint_war(&mirror.game, 0, other, rival),
        _ => false,
    }
}

/// Another diplomacy session in the same frame can leave Civ VI waiting
/// on both. Keep the army's supplies and existing commitments first.
fn available(orders: &[Order], buys_material: bool) -> bool {
    !buys_material
        && !orders.iter().any(|row| {
            matches!(
                row.kind,
                "war" | "peace" | "alliance" | "borders" | "denounce" | "friendship" | "delegation"
            ) || (row.kind == "deal"
                && !row
                    .verb
                    .as_deref()
                    .is_some_and(|v| v.starts_with("PROPOSE;")))
        })
}

/// A reply takes precedence over a fresh invitation and ordinary trades.
pub(super) fn reserve_reply(orders: &mut Vec<Order>, buys_material: bool) -> bool {
    if !available(orders, buys_material) {
        return false;
    }
    orders.retain(|row| !matches!(row.kind, "buy" | "sell" | "deal" | "joint_war"));
    true
}

pub(super) fn one_session(orders: &mut Vec<Order>, buys_material: bool) -> usize {
    if !orders.iter().any(|row| row.kind == "joint_war") {
        return 0;
    }
    let invite = available(orders, buys_material);
    let mut pending = invite;
    let before = orders.len();
    orders.retain(|row| match row.kind {
        "joint_war" => std::mem::take(&mut pending),
        "buy" | "sell" | "deal" => !invite,
        _ => true,
    });
    before - orders.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use civvis::mirror::{Snapshot, TilesChunk};

    #[test]
    fn joint_war_targets_and_partner_use_host_numbers_including_zero() {
        let mut state = mirror::state_from_json(
            r#"{"turn":42,"cities":[{"id":1,"name":"Roma","x":3,"y":3,"pop":5,"capital":true}],
            "rivals":[{"player":1,"civ":"CIVILIZATION_INCA","joint_war_targets":[0]},
                      {"player":0,"civ":"CIVILIZATION_JAPAN"}]}"#,
        )
        .unwrap();
        state.seat.players = 4;
        state.seat.local_player = 2;
        let snapshot = Snapshot::from_chunks(&[TilesChunk {
            turn: state.turn,
            width: 20,
            height: 20,
            chunk: 1,
            plots: vec![serde_json::from_str(r#"{"x":3,"y":3,"t":"TERRAIN_GRASS"}"#).unwrap()],
        }]);
        let mirror = LiveMirror::new(&snapshot, &state, 4, 1, 250, 0);
        let order = invite(&mirror, &state, 2, 1).unwrap();
        assert_eq!(
            (order.kind, order.subject, order.verb.as_deref()),
            ("joint_war", Some(1), Some("0"))
        );
        for (partner, target) in [(1, 2), (2, 2), (2, 3), (0, 1), (2, 0)] {
            assert!(invite(&mirror, &state, partner, target).is_none());
        }
        state.rivals[0].joint_war_targets.clear();
        assert!(invite(&mirror, &state, 2, 1).is_none());
    }

    #[test]
    fn one_joint_war_session_leaves_the_other_orders_alone() {
        let row = |kind| Order {
            kind,
            subject: Some(3),
            verb: None,
            pos: None,
        };
        let mut orders = vec![
            row("move"),
            row("sell"),
            row("joint_war"),
            row("buy"),
            row("joint_war"),
        ];
        orders.push(Order {
            verb: Some("PROPOSE;give=GOLD=1".into()),
            ..row("deal")
        });
        let mut replying = vec![row("move"), row("sell"), row("joint_war"), row("buy")];
        assert!(reserve_reply(&mut replying, false));
        assert_eq!(replying.len(), 1);
        assert_eq!(replying[0].kind, "move");
        assert_eq!(one_session(&mut orders, false), 4);
        assert_eq!([orders[0].kind, orders[1].kind], ["move", "joint_war"]);
        for first in [
            "war",
            "peace",
            "alliance",
            "deal",
            "friendship",
            "delegation",
            "denounce",
            "buy",
        ] {
            let mut orders = vec![row("joint_war"), row(first)];
            assert!(!reserve_reply(&mut orders, first == "buy"));
            assert_eq!(one_session(&mut orders, first == "buy"), 1);
            assert_eq!(orders[0].kind, first);
        }
    }
}
