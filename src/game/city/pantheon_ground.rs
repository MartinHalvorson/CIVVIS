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
const FLOODPLAINS: [&str; 3] = ["floodplains", "grassland_floodplains", "plains_floodplains"];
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

fn holds(names: &[&str], held: Option<Name>) -> bool {
    held.is_some_and(|held| names.contains(&held.as_str()))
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
        let mut paid = Yields::default();
        if holds(&STAPLES, tile.resource) {
            paid.food += ground.staple_resource_food;
        }
        if tile.feature.is_some() {
            if holds(&WETLANDS, tile.feature) {
                paid.production += ground.wetland_production;
            }
            let settled = pos == center || tile.improvement.is_some() && !tile.pillaged;
            if settled && holds(&FLOODPLAINS, tile.feature) {
                paid.production += ground.improved_floodplains_production;
            }
            if holds(&["geothermal_fissure"], tile.feature) {
                paid.faith += ground.geothermal_faith;
            }
            if holds(&["volcanic_soil"], tile.feature) {
                paid.faith += ground.volcanic_soil_faith;
            }
        }
        if ground.beside_volcano_faith != 0.0 && self.is_beside_volcano(pos) {
            paid.faith += ground.beside_volcano_faith;
        }
        if ground.charming_appeal_faith != 0.0 && pos != center && self.tile_appeal(pos) >= CHARMING
        {
            paid.faith += ground.charming_appeal_faith;
        }
        // On top of the City Center's minimum, as Russia's Tundra is
        // (`add_mother_russia_plot`).
        if pos == center && paid != Yields::default() {
            yields.food = yields.food.max(2.0);
            yields.production = yields.production.max(1.0);
        }
        yields.add(paid);
    }

    /// Whether the plot at `pos` is one `effect` pays, once it is improved.
    pub(crate) fn pantheon_ground_reaches(&self, effect: &str, pos: Pos) -> bool {
        let Some(tile) = self.map.get(pos) else {
            return false;
        };
        match effect {
            "staple_resource_food" => holds(&STAPLES, tile.resource),
            "wetland_production" => holds(&WETLANDS, tile.feature),
            "improved_floodplains_production" => holds(&FLOODPLAINS, tile.feature),
            "geothermal_faith" => holds(&["geothermal_fissure"], tile.feature),
            "volcanic_soil_faith" => holds(&["volcanic_soil"], tile.feature),
            "beside_volcano_faith" => self.is_beside_volcano(pos),
            "charming_appeal_faith" => self.tile_appeal(pos) >= CHARMING,
            _ => false,
        }
    }

    /// `BBG_TILE_ADJACENT_TO_VOLCANO_REQSET`: a Volcano, Mount Vesuvius, Mount
    /// Kilimanjaro or Eyjafjallajökull next to the plot.
    fn is_beside_volcano(&self, pos: Pos) -> bool {
        self.nbrs(pos)
            .into_iter()
            .filter_map(|near| self.map.get(near))
            .any(|near| self.rules.is_volcano(near))
    }
}
