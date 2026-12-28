//! The planner trades a spare of a class. The host trades a particular work.

use super::{mirror, order, Bridge, DealItems, Order, StateSnapshot, MIRRORED_SEAT};
use civvis::mirror::StateGreatWork;

pub(crate) fn queued(orders: &[Order]) -> bool {
    orders.iter().any(|o| {
        o.kind == "sell"
            && o.verb
                .as_deref()
                .is_some_and(|v| v.starts_with("GREATWORK_"))
    })
}

fn inventory(state: &StateSnapshot) -> impl Iterator<Item = &StateGreatWork> {
    state
        .cities
        .iter()
        .flat_map(|c| c.great_works.iter().flatten())
}

/// Only a distinct, housed second work qualifies. The planner can have
/// created a second one in simulation or already spent it on another deal.
fn spare<'a>(state: &'a StateSnapshot, class: &str) -> Option<&'a StateGreatWork> {
    let mut held = inventory(state).filter(|w| {
        mirror::great_work_kind(&w.object) == Some(class)
            && w.kind.starts_with("GREATWORK_")
            && w.kind
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    });
    let first = held.next()?;
    held.any(|w| w.kind != first.kind && (first.instance.is_none() || w.instance != first.instance))
        .then_some(first)
}

/// A peer proposal uses the instance from GetGreatWorkInSlot, never the
/// database row or the slot. An older recording cannot supply that number.
pub(crate) fn instance(state: &StateSnapshot, name: &str) -> Option<u32> {
    let work = inventory(state).find(|w| w.kind == name)?;
    let class = mirror::great_work_kind(&work.object)?;
    let chosen = spare(state, class)?;
    let id = chosen.instance?;
    (chosen.kind == name && inventory(state).filter(|w| w.instance == Some(id)).count() == 1)
        .then_some(id)
}

impl Bridge<'_> {
    pub(super) fn work_sale(
        &self,
        player: usize,
        offer: &DealItems,
        request: &DealItems,
    ) -> Option<Order> {
        let (class, &count) = offer.great_works.first_key_value()?;
        if count != 1
            || offer.great_works.len() != 1
            || *offer
                != (DealItems {
                    great_works: offer.great_works.clone(),
                    ..Default::default()
                })
        {
            return None;
        }
        let game = &self.mirror.game;
        let target = mirror::host_rival_for_seat(
            self.state,
            player,
            mirror::modeled_major_player_count(game),
        )?;
        if target.at_war || target.person == Some(true) {
            return None;
        }
        let work = spare(self.state, class)?;
        let worth = game
            .trade_utilities(MIRRORED_SEAT, player, offer, request)
            .0;
        let floor = crate::quoted_sale_floor(request, worth)?;
        order(
            "sell",
            Some(target.player as i64),
            format!("{}=1", work.kind),
            Some((floor, 0)),
        )
    }
}

#[cfg(test)]
pub(crate) fn writings() -> Vec<StateGreatWork> {
    (0..2)
        .map(|slot| StateGreatWork {
            kind: format!("GREATWORK_LI_BAI_{}", slot + 1),
            instance: Some(17 + slot as u32),
            object: "GREATWORKOBJECT_WRITING".into(),
            building: "BUILDING_AMPHITHEATER".into(),
            slot,
            ..Default::default()
        })
        .collect()
}

#[cfg(test)]
#[test]
fn a_spare_writing_keeps_the_buyers_id_and_full_price() {
    use civvis::game::Action;
    use civvis::mirror::{LiveMirror, StateRival};
    let (snapshot, mut state) = crate::tests::local_barbarian_defense_board();
    state.rivals = vec![StateRival {
        player: 3,
        gold: 96.0,
        gold_per_turn: 30.99,
        ..Default::default()
    }];
    state.cities[0].great_works = Some(writings());
    let mut mirror = LiveMirror::new(&snapshot, &state, 4, 1, 250, 0);
    mirror.game.players[MIRRORED_SEAT]
        .counters
        .insert("great_work:writing".into(), 2);
    let mut offer = DealItems {
        great_works: [("writing".into(), 1)].into(),
        ..Default::default()
    };
    // The turn 114 quote in civvis-20261224T021453Z.
    let mut request = DealItems {
        gold: 67.0,
        gold_per_turn: 3.4,
        ..Default::default()
    };
    let translate = |state: &_, offer: &DealItems, request: &DealItems| {
        super::translate(
            &Action::Trade {
                player: 1,
                offer: Box::new(offer.clone()),
                request: Box::new(request.clone()),
            },
            &mirror,
            state,
        )
    };
    let order = translate(&state, &offer, &request).expect("a priced spare");
    assert_eq!(order.subject, Some(3));
    assert_eq!(order.verb.as_deref(), Some("GREATWORK_LI_BAI_1=1"));
    assert_eq!(order.pos, Some((152, 0)));
    assert!(queued(&[order]));
    let mut recorded = state.clone();
    for work in recorded.cities[0].great_works.as_mut().unwrap() {
        work.instance = None;
    }
    assert!(translate(&recorded, &offer, &request).is_some());
    assert_eq!(instance(&recorded, "GREATWORK_LI_BAI_1"), None);
    let mut malformed = state.clone();
    malformed.cities[0].great_works.as_mut().unwrap()[0]
        .kind
        .push_str(";GOLD=9");
    assert!(translate(&malformed, &offer, &request).is_none());
    offer.great_works.insert("writing".into(), 2);
    assert!(translate(&state, &offer, &request).is_none());
    offer.great_works.insert("writing".into(), 1);
    offer.gold = 1.0;
    assert!(translate(&state, &offer, &request).is_none());
    offer.gold = 0.0;
    request.open_borders = true;
    assert!(translate(&state, &offer, &request).is_none());
    request.open_borders = false;
    request.gold = f64::NAN;
    assert!(translate(&state, &offer, &request).is_none());
    request.gold = 67.0;
    state.rivals[0].person = Some(true);
    assert!(translate(&state, &offer, &request).is_none());
    state.rivals[0].person = None;
    state.rivals[0].at_war = true;
    assert!(translate(&state, &offer, &request).is_none());
    state.rivals[0].at_war = false;
    state.cities[0].great_works.as_mut().unwrap().pop();
    assert!(translate(&state, &offer, &request).is_none());
}
