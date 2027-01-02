//! Match a contested Writer to a currently authorized Faith purchase.
use super::*;

/// The native Great People screen quotes the actual price and checks the
/// individual. Never infer permission from the bank or a simulator price.
fn quote<'a>(state: &'a StateSnapshot, orders: &[Order]) -> Option<(&'a str, f64)> {
    if state.frame != 0
        || orders.iter().any(|o| {
            matches!(
                o.kind,
                "purchase_faith" | "gp_patronize_faith" | "gp_patronize" | "gp_pass" | "gp_recruit"
            ) || (o.kind == "buy"
                && o.verb
                    .as_deref()
                    .is_some_and(|v| v.starts_with("GREATWORK")))
        })
        || state.units.iter().any(|u| {
            matches!(
                u.kind.as_str(),
                "UNIT_GREAT_WRITER" | "UNIT_GREAT_ARTIST" | "UNIT_GREAT_MUSICIAN"
            )
        })
    {
        return None;
    }
    let offer = state.great_person_offers.as_ref()?.get(WRITER)?;
    if offer.can_patron_faith != Some(true) {
        return None;
    }
    Some((offer.individual.as_deref()?, offer.patron_faith?))
}

const WRITER: &str = "GREAT_PERSON_CLASS_WRITER";

pub(super) fn append(
    ai: &AdvancedAi,
    game: &Game,
    state: &StateSnapshot,
    orders: &mut Vec<Order>,
) -> Option<String> {
    let (name, price) = quote(state, orders)?;
    let cost = *state.great_person_costs.as_ref()?.get(WRITER)?;
    let rate = *state.great_person_points_per_turn.as_ref()?.get(WRITER)?;
    if !ai.contests_writer(game, 0, price, cost, rate) {
        return None;
    }
    orders.push(Order {
        kind: "gp_patronize_faith",
        subject: None,
        verb: Some(WRITER.into()),
        pos: None,
    });
    Some(format!("contested_writer={name},faith={price}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_quoted_price_needs_authorization_and_uncommitted_faith() {
        let mut state: StateSnapshot = serde_json::from_value(json!({
            "turn":116, "faith":585,
            "great_person_offers": {
                "GREAT_PERSON_CLASS_WRITER": {
                    "individual":"GREAT_PERSON_INDIVIDUAL_EDGAR_ALLEN_POE",
                    "patron_faith":450
                }
            }
        }))
        .unwrap();
        assert_eq!(quote(&state, &[]), None);
        for allowed in [false, true] {
            state
                .great_person_offers
                .as_mut()
                .unwrap()
                .get_mut(WRITER)
                .unwrap()
                .can_patron_faith = Some(allowed);
            assert_eq!(quote(&state, &[]).is_some(), allowed);
        }
        for kind in [
            "purchase_faith",
            "gp_patronize_faith",
            "gp_recruit",
            "gp_pass",
        ] {
            let committed = Order {
                kind,
                subject: None,
                verb: None,
                pos: None,
            };
            assert_eq!(quote(&state, &[committed]), None);
        }
        state.frame = 1;
        assert_eq!(quote(&state, &[]), None);
    }
}
