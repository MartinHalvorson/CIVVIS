//! What the Balanced and Legendary settings lay around the majors' starts once
//! all of them are chosen: `__AddResourcesBalanced` and
//! `__AddResourcesLegendary` in `AssignStartingPlots.lua`.
//!
//! Both put each strategic resource of the opening eras near every start.
//! Balanced then takes one resource away from each, and Legendary hands out
//! luxuries and bonus resources.
//!
//! **Balanced adds no luxury and no bonus resource**, though the script has
//! loops for both. They run while the start's own `GetPlotFertility` is at
//! least 250 or 75 (`START_FERTILITY_WEIGHT_LUXURY`, `_BONUS`). That function
//! is compiled, but every sign puts one plot far below 75: its shipped terms
//! are 1 for a river or a Mountain, 2 for fresh water and 5 for a luxury, and
//! `Continents.lua` asks 150 of a major's whole region.

use super::*;
use crate::mapgen::resources::{can_have, shuffled};
use crate::shared_sort::SharedSort;

/// `Resources.RevealedEra`, in the order of the shipped table. Iron counts as
/// Classical, though the technology that shows it is Ancient.
const STRATEGICS: [(&str, i32); 7] = [
    ("aluminum", 6),
    ("coal", 5),
    ("horses", 1),
    ("iron", 2),
    ("niter", 3),
    ("oil", 6),
    ("uranium", 7),
];

/// `STRATEGIC_RESOURCE_FERTILITY_STARTING_ERA_RANGE`.
const STRATEGIC_ERAS_EITHER_SIDE: i32 = 1;

/// The shipped table's order after its first row, Bananas, which `ipairs`
/// skips. `__RemoveBonus` goes down it, and takes the first kind it finds.
const REMOVAL_ORDER: [&str; 45] = [
    "cattle", "copper", "crabs", "deer", "fish", "rice", "sheep", "stone", "wheat", "citrus",
    "cocoa", "coffee", "cotton", "diamonds", "dyes", "furs", "gypsum", "incense", "ivory", "jade",
    "marble", "mercury", "pearls", "salt", "silk", "silver", "spices", "sugar", "tea", "tobacco",
    "truffles", "whales", "wine", "aluminum", "coal", "horses", "iron", "niter", "oil", "uranium",
    "amber", "olives", "turtles", "maize", "honey",
];

/// `START_LEGENDARY_LUXURY_QUANTITY` and `START_LEGENDARY_BONUS_QUANTITY`.
const LEGENDARY_LUXURIES: i32 = 3;
const LEGENDARY_BONUSES: i32 = 5;

/// `starts` are the majors' in the order their regions were cut, and nothing
/// is laid on a plot of `occupied`.
pub(super) fn add_resources(
    wm: &mut WorldMap,
    rules: &Rules,
    options: MapOptions,
    starts: &[Pos],
    occupied: &BTreeSet<Pos>,
    rng: &mut Rng,
) {
    let mut giver = Giver {
        wm,
        rules,
        occupied,
        rng,
    };
    match options.start_position {
        StartPosition::Standard => {}
        StartPosition::Balanced => {
            for start in starts {
                giver.remove_one(*start);
                giver.add_strategics(*start, options.start_era);
            }
        }
        StartPosition::Legendary => {
            // The script counts both down over all the starts together, so
            // the first in line gets nearly everything.
            let (mut luxuries, mut bonuses) = (LEGENDARY_LUXURIES, LEGENDARY_BONUSES);
            for start in starts {
                giver.add_strategics(*start, options.start_era);
                if giver.on_a_divide(*start) {
                    luxuries -= 1;
                } else {
                    while luxuries > 0 && giver.add_luxury(*start) {
                        luxuries -= 1;
                    }
                }
                bonuses += 2 * luxuries;
                while bonuses > 0 && giver.add_bonus(*start) {
                    bonuses -= 1;
                }
            }
        }
    }
}

struct Giver<'a> {
    wm: &'a mut WorldMap,
    rules: &'a Rules,
    occupied: &'a BTreeSet<Pos>,
    rng: &'a mut Rng,
}

impl Giver<'_> {
    /// The plots within `radius`, in the script's order: `dx` from the west,
    /// and for each of them `dy` from the south. A globe has no such order.
    fn walk(&self, centre: Pos, radius: i32) -> Vec<Pos> {
        let mut plots = self.wm.disk(centre, radius);
        if self.wm.sphere().is_none() {
            let wrap = if self.wm.wraps_east_west() {
                self.wm.width
            } else {
                0
            };
            plots.sort_by_key_shared(|plot| {
                let east = plot.0 - centre.0;
                let nearest = [east, east - wrap, east + wrap]
                    .into_iter()
                    .min_by_key(|east| east.abs())
                    .unwrap();
                (nearest, plot.1 - centre.1)
            });
        }
        plots
    }

    fn resource_at(&self, plot: Pos) -> Option<Name> {
        self.wm.get(plot).and_then(|tile| tile.resource)
    }

    /// The first plot of `walk` that takes `resource`, given it.
    fn lay(&mut self, start: Pos, radius: i32, resource: Name) -> bool {
        let open = self.walk(start, radius).into_iter().find(|plot| {
            !self.occupied.contains(plot) && can_have(self.wm, self.rules, *plot, resource)
        });
        if let Some(plot) = open {
            self.wm.tiles.get_mut(&plot).unwrap().resource = Some(resource);
        }
        open.is_some()
    }

    /// `__RemoveBonus`. Its list holds every resource and not the bonus ones
    /// alone, so a start with nothing else in reach loses a luxury.
    fn remove_one(&mut self, start: Pos) {
        let near = self.walk(start, 3);
        let first = REMOVAL_ORDER.iter().find_map(|kind| {
            near.iter()
                .find(|plot| self.resource_at(**plot).is_some_and(|here| here == *kind))
        });
        if let Some(plot) = first {
            self.wm.tiles.get_mut(plot).unwrap().resource = None;
        }
    }

    /// `__BalancedStrategic`: each strategic resource of the opening era and
    /// the eras beside it within three plots, laid within two if it can be.
    fn add_strategics(&mut self, start: Pos, era: usize) {
        // `Eras.ChronologyIndex` counts from one.
        let opening = era as i32 + 1;
        for (kind, revealed) in STRATEGICS {
            if (revealed - opening).abs() > STRATEGIC_ERAS_EITHER_SIDE {
                continue;
            }
            let kind = Name::new(kind);
            let near = self.walk(start, 3);
            if near
                .iter()
                .any(|plot| self.resource_at(*plot) == Some(kind))
            {
                continue;
            }
            let _ = self.lay(start, 2, kind) || self.lay(start, 3, kind);
        }
    }

    /// `__IsContinentalDivide`: two different answers to `GetContinentType`
    /// within four plots. Water answers too, with none, so a start near the sea
    /// counts.
    fn on_a_divide(&self, start: Pos) -> bool {
        let mut continents = self
            .walk(start, 4)
            .into_iter()
            .filter_map(|plot| self.wm.get(plot))
            .map(|tile| tile.continent);
        let first = continents.next();
        continents.any(|continent| Some(continent) != first)
    }

    /// `__AddLuxury`: one more, within two plots, of a luxury within four.
    fn add_luxury(&mut self, start: Pos) -> bool {
        let known: Vec<Name> = self
            .walk(start, 4)
            .into_iter()
            .filter_map(|plot| self.resource_at(plot))
            .filter(|resource| self.rules.resources[resource].class == "luxury")
            .collect();
        for plot in self.walk(start, 2) {
            if self.occupied.contains(&plot) {
                continue;
            }
            let fits = shuffled(self.rng, &known)
                .into_iter()
                .find(|luxury| can_have(self.wm, self.rules, plot, *luxury));
            if fits.is_some() {
                self.wm.tiles.get_mut(&plot).unwrap().resource = fits;
                return true;
            }
        }
        false
    }

    /// `__AddBonus`: a bonus resource drawn at random, within two plots.
    fn add_bonus(&mut self, start: Pos) -> bool {
        let bonuses: Vec<Name> = self
            .rules
            .resources
            .iter()
            .filter(|(_, spec)| spec.class == "bonus")
            .map(|(name, _)| *name)
            .collect();
        shuffled(self.rng, &bonuses)
            .into_iter()
            .any(|bonus| self.lay(start, 2, bonus))
    }
}
