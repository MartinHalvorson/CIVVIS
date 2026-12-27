//! A city taken this turn can list a finished wonder a frame before
//! GetWonderType starts naming its plot again. Keep the last observed name
//! only for that transfer. Neither a district nor a plot name proves completion
//! on its own. Both can also be present on a foundation.

use super::{
    apply_observed_city_infrastructure, Plot, Snapshot, StateCity, StateSnapshot, StateWonder,
};

#[derive(Debug, Clone)]
pub(super) struct Transfer {
    pub(super) turn: u32,
    from: i32,
    owner: i32,
    city: i64,
    wonder: StateWonder,
}

impl Snapshot {
    /// Called only for a visible, unnamed wonder plot belonging to a city.
    pub(super) fn remember_transfer(&mut self, plot: &Plot, city: i64, turn: u32) {
        let Some(old) = self.plot((plot.x, plot.y)) else {
            return;
        };
        // A rival can reveal the building without a district type in the
        // last delta before the capture. The new city must confirm both.
        if old.o < 0 || old.o == plot.o {
            return;
        }
        let Some(kind) = old.wo.clone() else { return };
        self.transfers.push(Transfer {
            turn,
            from: old.o,
            owner: plot.o,
            city,
            wonder: StateWonder {
                kind,
                x: plot.x,
                y: plot.y,
            },
        });
    }

    fn captured_plots(&self, state: &StateSnapshot, city: &StateCity) -> Option<Box<StateCity>> {
        let from = city.captured_from?;
        let mut restored: Option<Box<StateCity>> = None;
        for record in &self.transfers {
            let wonder = &record.wonder;
            if record.turn != state.turn
                || record.owner != state.seat.local_player
                || record.city != city.id
                || i64::from(record.from) != from
                || !city.buildings.contains(&wonder.kind)
                || !city.districts.iter().any(|d| {
                    d.complete && d.kind == "DISTRICT_WONDER" && (d.x, d.y) == (wonder.x, wonder.y)
                })
            {
                continue;
            }
            let Some(plot) = self.plot((wonder.x, wonder.y)) else {
                continue;
            };
            if plot.o != record.owner
                || plot.oc != Some(city.id)
                || !plot.vis
                || plot.d.as_deref() != Some("DISTRICT_WONDER")
                || plot.wo.is_some()
                || plot.dc != Some(true)
            {
                continue;
            }
            let existing = restored.as_deref().unwrap_or(city);
            if existing
                .wonders
                .iter()
                .any(|seen| seen.kind == wonder.kind || (seen.x, seen.y) == (wonder.x, wonder.y))
            {
                continue;
            }
            restored
                .get_or_insert_with(|| Box::new(city.clone()))
                .wonders
                .push(wonder.clone());
        }
        restored
    }

    pub(super) fn apply_own_infrastructure(
        &self,
        state: &StateSnapshot,
        game: &mut crate::game::Game,
        cid: u32,
        city: &StateCity,
        unmapped: &mut Vec<String>,
    ) {
        let restored = self.captured_plots(state, city);
        apply_observed_city_infrastructure(
            game,
            cid,
            restored.as_deref().unwrap_or(city),
            unmapped,
        );
    }
}

#[cfg(test)]
mod tests;
