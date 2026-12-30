//! Keep only changes that matter when a planner edits a hand more than
//! once without leaving the policy screen.
use super::Action;
use civvis::name::Name;
use std::collections::BTreeMap;

fn change(a: &Action) -> Option<(Name, bool)> {
    match a {
        Action::SlotPolicy { policy } => Some((*policy, true)),
        Action::UnslotPolicy { policy } => Some((*policy, false)),
        _ => None,
    }
}

// Preserve editing runs, including runs on opposite sides of a Governor,
// Government, move or purchase. Earlier choices have already been planned.
// A full replay must still validate the hand and every dependent action.
pub(super) fn reduce(orders: &mut Vec<Action>) {
    let mut start = 0;
    while start < orders.len() {
        let end = start
            + orders[start..]
                .iter()
                .take_while(|a| change(a).is_some())
                .count();
        if end <= start + 1 {
            start += 1;
            continue;
        }
        let mut edits = BTreeMap::<Name, (bool, bool)>::new();
        for a in &orders[start..end] {
            let (name, put) = change(a).unwrap();
            edits.entry(name).or_insert((!put, put)).1 = put;
        }
        let mut minimal = Vec::new();
        for desired in [false, true] {
            for a in &orders[start..end] {
                let (name, put) = change(a).unwrap();
                if desired == put
                    && edits
                        .get(&name)
                        .is_some_and(|&(had, now)| had != now && desired == now)
                {
                    minimal.push(a.clone());
                    edits.remove(&name);
                }
            }
        }
        if minimal.len() < end - start {
            let count = minimal.len();
            orders.splice(start..end, minimal);
            start += count;
        } else {
            start = end;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use civvis::name;
    #[test]
    fn a_policy_used_between_two_edits_stays_in_place() {
        let first = Action::SlotPolicy {
            policy: name!("colonization"),
        };
        let second = Action::UnslotPolicy {
            policy: name!("colonization"),
        };
        let third = Action::SlotPolicy {
            policy: name!("serfdom"),
        };
        let order = Action::Buy {
            city: 2,
            unit: name!("builder"),
            formation: 0,
            currency: "gold".into(),
        };
        let mut actions = vec![
            first.clone(),
            second.clone(),
            third.clone(),
            order.clone(),
            Action::UnslotPolicy {
                policy: name!("serfdom"),
            },
            first.clone(),
        ];
        reduce(&mut actions);
        assert_eq!(
            actions,
            [
                third,
                order,
                Action::UnslotPolicy {
                    policy: name!("serfdom")
                },
                first
            ]
        );
    }

    #[test]
    fn the_final_card_and_open_slot_agree_with_the_original_across_every_four_card_sequence() {
        for start in 0u8..16 {
            for edits in 0u32..256 {
                let mut expected = start;
                let mut orders = Vec::new();
                let cards = [
                    name!("serfdom"),
                    name!("conscription"),
                    name!("colonization"),
                    name!("insulae"),
                ];
                for index in 0..4 {
                    let card = (edits >> (index * 2)) & 3;
                    let policy = cards[card as usize];
                    expected ^= 1 << card;
                    orders.push(if expected & (1 << card) == 0 {
                        Action::UnslotPolicy { policy }
                    } else {
                        Action::SlotPolicy { policy }
                    });
                }
                reduce(&mut orders);
                let mut actual = start;
                for a in &orders {
                    let (key, slot) = change(a).unwrap();
                    let bit = 1u8 << cards.iter().position(|&name| name == key).unwrap();
                    assert_eq!(actual & bit == 0, slot);
                    actual ^= bit;
                }
                assert_eq!(expected, actual);
                assert_eq!(orders.len(), (start ^ expected).count_ones() as usize);
            }
        }
    }
}
