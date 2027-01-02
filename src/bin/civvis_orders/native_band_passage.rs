//! Ask for native Open Borders when a single closed rival has all the stages
//! Firaxis offers our named Rock Bands and at least two bands are outside it.
//!
//! Deity Gaul 20261204T101027Z t187: the export still highlighted 18–19
//! Scottish venues per band, but the grant lapsed. On t188 all four menus
//! went empty and stayed empty until the ordinary passage purchase on t191.
//! Use that last positive menu before it disappears. Empty or ambiguous
//! menus do not identify a seller and must not guess one.

use super::{Order, BORDER_BUY_CEILING_MAX, BORDER_BUY_CEILING_MIN, BORDER_BUY_GOLD_RESERVE};
use civvis::mirror::{Snapshot, StateRival, StateSnapshot};

const MIN_BANDS_OUTSIDE: usize = 2;

fn closed_concert_host<'a>(
    snapshot: &Snapshot,
    state: &'a StateSnapshot,
) -> Option<&'a StateRival> {
    let mut host = None;
    let mut outside = 0;
    for unit in state.units.iter().filter(|unit| {
        unit.kind == "UNIT_ROCK_BAND"
            && unit
                .rock_band_name
                .as_deref()
                .is_some_and(|name| !name.is_empty() && !name.starts_with("LOC_"))
    }) {
        let plots = unit.concert_plots.as_ref()?;
        if plots.is_empty() {
            continue;
        }
        for plot in plots {
            let owner = usize::try_from(snapshot.plot((plot.x, plot.y))?.o).ok()?;
            if host
                .replace(owner)
                .is_some_and(|previous| previous != owner)
            {
                return None;
            }
        }
        // Bands already inside the host do not justify a purchase by
        // themselves. Unknown tile ownership is not an outside band either.
        if snapshot
            .plot((unit.x, unit.y))
            .is_some_and(|plot| usize::try_from(plot.o).ok() != host)
        {
            outside += 1;
        }
    }
    if outside < MIN_BANDS_OUTSIDE {
        return None;
    }
    let host = host?;
    state.rivals.iter().find(|rival| {
        rival.player == host
            && !rival.at_war
            && rival.open_borders == Some(false)
            // Not said since #13789, and then shut, as the mirror reads it.
            && rival.enforces_borders != Some(false)
            && rival.alliance_type.is_none()
            && matches!(
                rival.diplomatic_state.as_deref(),
                Some(
                    "DIPLO_STATE_NEUTRAL" | "DIPLO_STATE_FRIENDLY" | "DIPLO_STATE_DECLARED_FRIEND"
                )
            )
    })
}

/// Return the native player asked. The host still decides legality and the
/// actual price. Share the ordinary passage reserve and the general passage
/// hold, but this live band's passage does not wait for the Scout cadence.
pub(super) fn append_order(
    snapshot: &Snapshot,
    state: &StateSnapshot,
    orders: &mut Vec<Order>,
    book: f64,
    may_buy_from: impl FnOnce(usize) -> bool,
) -> Option<usize> {
    if state.frame != 0
        || !book.is_finite()
        || !state
            .civics
            .iter()
            .any(|civic| civic == "CIVIC_EARLY_EMPIRE")
    {
        return None;
    }
    let ceiling = (book.ceil() as i64)
        .clamp(
            i64::from(BORDER_BUY_CEILING_MIN),
            i64::from(BORDER_BUY_CEILING_MAX),
        )
        .min(state.gold.saturating_sub(BORDER_BUY_GOLD_RESERVE));
    if ceiling < i64::from(BORDER_BUY_CEILING_MIN) {
        return None;
    }
    let host = closed_concert_host(snapshot, state)?.player;
    let subject = i64::try_from(host).ok()?;
    if orders
        .iter()
        .any(|order| matches!(order.kind, "buy" | "sell") && order.subject == Some(subject))
        || !may_buy_from(host)
    {
        return None;
    }
    orders.push(Order {
        kind: "buy",
        subject: Some(subject),
        verb: Some("OPEN_BORDERS".into()),
        pos: Some((ceiling as i32, 0)),
    });
    Some(host)
}

#[cfg(test)]
#[path = "native_band_passage_tests.rs"]
mod tests;
