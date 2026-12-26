//! Where the Bermuda Triangle sends a unit (`BERMUDA_TRIANGLE_TELEPORT`).
//!
//! From the library's `EFFECT_UNIT_TELEPORT` (`ce2850`, `dafc4`; its roll is
//! named "Unit Teleport to other side of world roll"). The search starts half
//! the map's width and half its height away and goes outward ring by ring. It
//! ends with the ring that brings it to 37 plots, or at half the longer side of
//! the map, and one of those plots is drawn, each as likely as the next. With
//! no plot at all the unit stays.
//!
//! `Feature_UnitMovements` lets a unit end a move on the Triangle and not cross
//! it. So no route leads over or to it ([`closed_to_routes`]), and only a step
//! from beside it enters.

use std::collections::BTreeSet;

use super::*;

/// The plots the roll is over.
const MOST_PLOTS: usize = 37;

/// A feature that a unit may enter and may not pass through.
#[inline]
pub(in crate::game) fn closed_to_routes(feature: Name) -> bool {
    feature == VisitNames::get().triangle
}

impl Game {
    /// `uid` has stepped to where it stands. If that is the Triangle, it and
    /// whoever came with it are somewhere else now.
    pub(in crate::game) fn leave_the_triangle(&mut self, uid: u32) {
        let at = self.units[&uid].pos;
        let inside = self
            .map
            .get(at)
            .and_then(|tile| tile.feature)
            .is_some_and(closed_to_routes);
        if inside {
            self.surface_far_away(uid, at);
        }
    }

    #[cold]
    #[inline(never)]
    fn surface_far_away(&mut self, uid: u32, at: Pos) {
        let company = self.company_of(uid);
        let places = self.plots_far_from(at, &company);
        if places.is_empty() {
            return;
        }
        let place = places[self.rng.below(places.len())];
        for member in company {
            self.relocate(member, place);
        }
    }

    fn plots_far_from(&self, at: Pos, company: &[u32]) -> Vec<Pos> {
        let (width, height) = (self.map.width, self.map.height);
        let (column, row) = crate::hex::axial_to_offset(at.0, at.1);
        let far = crate::hex::offset_to_axial(
            (column + width / 2).rem_euclid(width),
            (row + height / 2).rem_euclid(height),
        );
        let moving: BTreeSet<u32> = company.iter().copied().collect();
        let mut places = Vec::new();
        for radius in 0..=width.max(height) / 2 {
            let ring = self.wring(far, radius);
            let open = ring
                .into_iter()
                .filter(|pos| *pos != at && self.open_ocean_for(*pos, company, &moving));
            places.extend(open.take(MOST_PLOTS - places.len()));
            if places.len() == MOST_PLOTS {
                break;
            }
        }
        places
    }

    /// Ocean without a feature that all of them may enter and have room on.
    fn open_ocean_for(&self, pos: Pos, company: &[u32], moving: &BTreeSet<u32>) -> bool {
        let open = self
            .map
            .get(pos)
            .is_some_and(|tile| tile.terrain == "ocean" && tile.feature.is_none());
        open && company
            .iter()
            .filter(|member| {
                self.rules.units[self.units[member].kind].domain.as_deref() != Some("air")
            })
            .all(|member| {
                let unit = &self.units[member];
                self.territory_owner_at(pos).is_none_or(|owner| {
                    owner == unit.owner
                        || self.is_at_war(unit.owner, owner)
                        || self.unit_has_territory_access(unit, owner)
                }) && self.fits_when_displaced(*member, pos, moving)
            })
    }
}

#[cfg(test)]
mod tests;
