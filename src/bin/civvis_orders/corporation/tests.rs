use super::super::{
    great_person_orders, tests::local_barbarian_defense_board, translate, verify_order, Action,
    IssuedOrder, Verdict,
};
use super::*;
use civvis::mirror::{LiveMirror, Snapshot, TilesChunk};

#[test]
fn a_corporation_recruits_with_its_offset_site_and_only_in_the_mode() {
    let (tiles, mut state) = local_barbarian_defense_board();
    let action = Action::FoundCorporation {
        pos: civvis::hex::offset_to_axial(8, 5),
    };
    let board = LiveMirror::new(&tiles, &state, 3, 1, 250, 0);
    assert!(translate(&action, &board, &state).is_none());
    state.seat.modes.push("GAMEMODE_MONOPOLIES".into());
    let claim = translate(&action, &board, &state).unwrap();
    assert_eq!(claim.kind, "gp_recruit");
    assert_eq!(claim.verb.as_deref(), Some("GREAT_PERSON_CLASS_MERCHANT"));
    assert_eq!(claim.pos, Some((8, 5)));
    assert_eq!(claim.subject, None);
}

#[test]
fn only_one_claim_can_reach_the_merchants_current_offer() {
    let claim = |kind, pos| Order {
        kind,
        pos,
        verb: Some("GREAT_PERSON_CLASS_MERCHANT".into()),
        subject: None,
    };
    let mut other = claim("gp_recruit", None);
    other.verb = Some("GREAT_PERSON_CLASS_ENGINEER".into());
    let mut orders = vec![claim("gp_patronize", None), other];
    reserve_offer(&mut orders);
    assert_eq!(orders.len(), 2);
    orders.extend([
        claim("gp_recruit", Some((7, 9))),
        claim("gp_recruit", None),
        claim("gp_patronize_faith", None),
        claim("gp_recruit", Some((4, 8))),
    ]);
    reserve_offer(&mut orders);
    assert_eq!(orders.len(), 2);
    assert_eq!(
        orders[0].verb.as_deref(),
        Some("GREAT_PERSON_CLASS_ENGINEER")
    );
    assert_eq!(orders[1].pos, Some((7, 9)));
}

fn reserved() -> StateSnapshot {
    let mut state = StateSnapshot::default();
    state.seat.modes.push("GAMEMODE_MONOPOLIES".into());
    state.seat.moves_at_turn_start = true;
    state.units.push(StateUnit {
        id: 41,
        x: 3,
        y: 5,
        moves: 4.0,
        kind: "UNIT_GREAT_MERCHANT".into(),
        great_person: Some(StateGreatPerson {
            class: Some("GREAT_PERSON_CLASS_MERCHANT".into()),
            corporation_site: Some([8, 5]),
            can_activate: true,
            charges: 1,
            ..Default::default()
        }),
        ..Default::default()
    });
    state
}

#[test]
fn only_the_assigned_merchant_walks_holds_and_upgrades_instead_of_activating() {
    let mut state = reserved();
    let check = |state: &StateSnapshot, verb, site| {
        let (rows, _) = great_person_orders(state);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].subject, Some(41));
        assert_eq!(rows[0].verb.as_deref(), Some(verb));
        assert_eq!(rows[0].pos, site);
    };
    check(&state, "MOVE_TO", Some((8, 5)));
    state.units[0].x = 8;
    state.units[0].moves = 0.0;
    check(&state, "KEEP_GREAT_PERSON", None);
    state.units[0].moves = 2.0;
    check(&state, "IMPROVE:IMPROVEMENT_CORPORATION", Some((8, 5)));
    state.units[0]
        .great_person
        .as_mut()
        .unwrap()
        .corporation_site = None;
    check(&state, "ACTIVATE_GREAT_PERSON", None);
}

#[test]
fn only_a_fresh_corporation_at_the_chosen_site_proves_the_build() {
    let mut before = reserved();
    before.turn = 91;
    before.units[0].x = 8;
    let after = StateSnapshot {
        turn: 92,
        ..Default::default()
    };
    let order = IssuedOrder {
        kind: "unit".into(),
        subject: Some(41),
        verb: Some("IMPROVE:IMPROVEMENT_CORPORATION".into()),
        pos: Some((8, 5)),
    };
    let check = |turn, x, improvement: &str| {
        let tiles = Snapshot::from_chunks(&[TilesChunk {
            turn,
            width: 12,
            height: 12,
            chunk: 1,
            plots: vec![serde_json::from_value(serde_json::json!({
                "x": x, "y": 5, "t": "TERRAIN_GRASS", "im": improvement
            }))
            .unwrap()],
        }]);
        verify_order(&order, before.turn, &before, &after, &tiles, &[])
    };
    assert_eq!(check(92, 8, "IMPROVEMENT_CORPORATION"), Verdict::Verified);
    assert_eq!(
        check(91, 8, "IMPROVEMENT_CORPORATION"),
        Verdict::Unverifiable
    );
    assert_eq!(
        check(92, 7, "IMPROVEMENT_CORPORATION"),
        Verdict::Unverifiable
    );
    assert_eq!(
        check(92, 8, "IMPROVEMENT_INDUSTRY"),
        Verdict::Failed("no_improvement".into())
    );
}
