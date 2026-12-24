//! A leader screen can stay busy until the turn ends. On turn 113 in
//! civvis-t12-20261220T082237Z only player 4 heard the peace offer. Player
//! 5 had three troops within two tiles of Fukushima, never heard the
//! question, and took the city next turn. Choose which existing question
//! gets the first screen after cooldowns have removed ineligible orders.
use super::Order;
use civvis::hex::offset_to_axial;
use civvis::mirror::StateSnapshot;
use civvis::Pos;

/// Move one offer to the front of the first uninterrupted peace batch.
/// The host passes both troop and city positions in offset coordinates.
/// The mirror supplies the map's wrapping distance.
pub(super) fn prioritize(
    state: &StateSnapshot,
    orders: &mut [Order],
    distance: impl Fn(Pos, Pos) -> i32,
) -> Option<i64> {
    let first = orders.iter().position(|o| o.kind == "peace")?;
    let batch = &mut orders[first..];
    let len = batch.iter().take_while(|o| o.kind == "peace").count();
    if len < 2 {
        return None;
    }

    let mut leader = 0;
    let mut largest = 1;
    let retry_limit = super::peace_tribute_cap(state, true);
    for (i, offer) in batch[..len].iter().enumerate() {
        // In the Fukushima replay both orders carry a 30 Gold retry limit.
        // The host still asks for free on first contact. Rotate the whole
        // order so each rival keeps its own limit, including a zero limit.
        // Preserve the batch around a city request or unfamiliar terms.
        let (cap, ask_city) = offer.pos.unwrap_or_default();
        if offer.verb.as_deref() != Some("MAKE_PEACE")
            || ask_city != 0
            || (cap != 0 && cap != retry_limit)
        {
            return None;
        }
        let target = usize::try_from(offer.subject?).ok()?;
        let rival = state
            .rivals
            .iter()
            .find(|r| r.player == target && r.at_war)?;
        // Use the largest force near one city. A unit between two of our
        // cities counts only once in either force. Include troops landing
        // on the coast (Hattin, t88 in civvis-t12-20261220T104509Z).
        for city in &state.cities {
            let home = offset_to_axial(city.x, city.y);
            let close = rival
                .units
                .iter()
                .filter(|u| {
                    u.hp > 0.0
                        && (u.combat > 0.0 || u.ranged > 0.0)
                        && distance(home, offset_to_axial(u.x, u.y)) <= 2
                })
                .count();
            if close > largest {
                largest = close;
                leader = i;
            }
        }
    }
    if leader == 0 {
        return None;
    }
    batch[..=leader].rotate_right(1);
    batch[0].subject
}

#[cfg(test)]
#[path = "peace_priority/tests.rs"]
mod tests;
