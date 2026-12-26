//! What the league's pantheons pay for a plot by its feature, its resource, its
//! Appeal or a Volcano beside it: the plot tests the stock pantheons do not make.
//! Every one is `MODIFIER_CITY_PLOT_YIELDS_ADJUST_PLOT_YIELD`, so a citizen has
//! to work the plot.

use super::*;
use crate::effect_map::EffectMap;

/// `CLASS_FERTILITY_RITES_FOOD`.
const STAPLES: [&str; 4] = ["cattle", "maize", "rice", "wheat"];
/// The features of `LADY_OF_THE_REEDS_PRODUCTION2_MODIFIER` in the league.
const WETLANDS: [&str; 5] = [
    "marsh",
    "oasis",
    "ubsunur_hollow",
    "fountain_of_youth",
    "pantanal",
];
const FLOODPLAINS: [&str; 3] = [
    "floodplains",
    "grassland_floodplains",
    "plains_floodplains",
];
/// `REQUIREMENT_PLOT_IS_APPEAL_BETWEEN`, `MinimumAppeal`.
const CHARMING: i32 = 2;

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct PantheonGround {
    staple_resource_food: f64,
    wetland_production: f64,
    improved_floodplains_production: f64,
    geothermal_faith: f64,
    volcanic_soil_faith: f64,
    beside_volcano_faith: f64,
    charming_appeal_faith: f64,
}

impl PantheonGround {
    /// `None` for a pantheon that pays for none of these, as all the stock ones.
    pub(super) fn of(effects: &EffectMap) -> Option<Self> {
        let amount = |key: Name| effects.get_name(key).unwrap_or(0.0);
        let ground = Self {
            staple_resource_food: amount(crate::name!("staple_resource_food")),
            wetland_production: amount(crate::name!("wetland_production")),
            improved_floodplains_production: amount(crate::name!(
                "improved_floodplains_production"
            )),
            geothermal_faith: amount(crate::name!("geothermal_faith")),
            volcanic_soil_faith: amount(crate::name!("volcanic_soil_faith")),
            beside_volcano_faith: amount(crate::name!("beside_volcano_faith")),
            charming_appeal_faith: amount(crate::name!("charming_appeal_faith")),
        };
        (ground != Self::default()).then_some(ground)
    }
}

impl Game {
    /// Adds to `yields` what `ground` pays for the plot at `pos`, which the city
    /// at `center` owns.
    pub(super) fn add_pantheon_ground(
        &self,
        ground: &PantheonGround,
        center: Pos,
        pos: Pos,
        tile: &crate::world::Tile,
        yields: &mut Yields,
    ) {
        if let Some(resource) = tile.resource {
            if ground.staple_resource_food != 0.0 && STAPLES.contains(&resource.as_str()) {
                yields.food += ground.staple_resource_food;
            }
        }
        if let Some(feature) = tile.feature.as_deref() {
            if WETLANDS.contains(&feature) {
                yields.production += ground.wetland_production;
            }
            let settled = pos == center || tile.improvement.is_some() && !tile.pillaged;
            if settled && FLOODPLAINS.contains(&feature) {
                yields.production += ground.improved_floodplains_production;
            }
            if feature == "geothermal_fissure" {
                yields.faith += ground.geothermal_faith;
            }
            if feature == "volcanic_soil" {
                yields.faith += ground.volcanic_soil_faith;
            }
        }
        if ground.beside_volcano_faith != 0.0 {
            let volcano = self
                .nbrs(pos)
                .into_iter()
                .filter_map(|near| self.map.get(near))
                .any(|near| self.rules.is_volcano(near));
            if volcano {
                yields.faith += ground.beside_volcano_faith;
            }
        }
        if ground.charming_appeal_faith != 0.0 && pos != center && self.tile_appeal(pos) >= CHARMING
        {
            yields.faith += ground.charming_appeal_faith;
        }
    }
}
