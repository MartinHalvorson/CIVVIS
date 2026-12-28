//! What the Balanced and Legendary settings lay around the majors' starts once
//! all of them are chosen: `__AddResourcesBalanced` and
//! `__AddResourcesLegendary` in `AssignStartingPlots.lua`.
//!
//! Both put each strategic resource of the opening eras near every start.
//! Balanced first takes one resource away from each, and Legendary hands out
//! bonus resources.
//!
//! Three things are not what the script says:
//!
//! - **A strategic resource is laid even where one already is.**
//!   `__FindSpecificStrategic` compares a resource's `Hash` with its index, so
//!   it never finds any.
//! - **Neither setting adds a luxury.** `__AddLuxury` makes the same slip as it
//!   lists the luxuries nearby, and draws from an empty list. So Legendary
//!   carries its luxuries over into two bonus resources each, for every start.
//! - **Balanced adds no bonus resource.** That loop runs while the start's own
//!   `GetPlotFertility` is at least 75 (`START_FERTILITY_WEIGHT_BONUS`), and a
//!   plot is worth twice its yields and at most 15 more ([`super::regions`]).

use super::*;
use crate::mapgen::resources::{can_have, shuffled};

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
            // The script counts both over all the starts together. No luxury
            // is ever laid, so they fall only where continents meet.
            let (mut luxuries, mut bonuses) = (LEGENDARY_LUXURIES, LEGENDARY_BONUSES);
            for start in starts {
                giver.add_strategics(*start, options.start_era);
                luxuries -= i32::from(giver.on_a_divide(*start));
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
    fn walk(&self, centre: Pos, radius: i32) -> Vec<Pos> {
        sites::script_square(self.wm, centre, radius)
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
    /// the eras beside it, laid within two plots if it can be, or else three.
    fn add_strategics(&mut self, start: Pos, era: usize) {
        // `Eras.ChronologyIndex` counts from one.
        let opening = era as i32 + 1;
        for (kind, revealed) in STRATEGICS {
            if (revealed - opening).abs() > STRATEGIC_ERAS_EITHER_SIDE {
                continue;
            }
            let kind = Name::new(kind);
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
