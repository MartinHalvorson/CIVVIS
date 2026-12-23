//! What the spy screen shows of a rival city.
//!
//! A decision view keeps rival cities without their districts and Great Works,
//! and rivals without their technologies. A mission is offered only where its
//! district stands, so a simulated seat was never offered `steal_tech_boost`,
//! `siphon_funds`, `great_work_heist` or `sabotage_production`: none in 2,859
//! missions of 24 six-player games. Its Spies were posted by Population alone.
//!
//! Civilization VI hides none of it. `EspionageChooser.lua` lists every
//! revealed city (`AddPlayerCities`, line 426) with an icon for each completed
//! district, seen or not (`RefreshDistrictIcon`, line 565), and the missions
//! `CanStartOperation` allows there. The live bridge reads that menu
//! (`HostUnitFacts::spy_targets`). This gives a simulated seat the same.
//!
//! The districts stay out of `City::districts` on the view: its rival yields
//! are the public totals less what that board models, and a Campus put back
//! would be counted twice.

use super::*;
use crate::game::espionage::{SpyDossier, SPY_TARGET_FAMILIES};

impl Game {
    /// What a player with a Spy could read of each rival city on `view`,
    /// `pid`'s board. Empty for a seat without one, and on a board that
    /// mirrors a host, whose own menu decides.
    pub(super) fn spy_screen(&self, pid: usize, view: &Game) -> BTreeMap<u32, SpyDossier> {
        if !self.host_observed.is_empty() || !self.spies.values().any(|spy| spy.owner == pid) {
            return BTreeMap::new();
        }
        view.cities
            .keys()
            .filter_map(|cid| {
                let city = self.cities.get(cid)?;
                let owner = &self.players[city.owner];
                (city.owner != pid && !owner.is_minor && !owner.is_barbarian)
                    .then(|| (*cid, self.spy_dossier(pid, city)))
            })
            .collect()
    }

    fn spy_dossier(&self, pid: usize, city: &City) -> SpyDossier {
        SpyDossier {
            districts: SPY_TARGET_FAMILIES
                .iter()
                .map(|(family, _)| Name::new(family))
                .filter(|family| {
                    city.districts
                        .keys()
                        .any(|district| self.district_is_family(*district, *family))
                })
                .map(|family| (family, self.active_spy_target_position(city, family)))
                .collect(),
            held: city.districts.len(),
            tech: self.spy_city_has_stealable_tech(pid, city.id),
            work: self.spy_city_has_stealable_work(pid, city.id),
        }
    }
}

#[cfg(test)]
mod tests;
