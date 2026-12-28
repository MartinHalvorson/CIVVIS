//! What eight civilizations' land pays over everybody else's, and the Nubian
//! Pyramid's districts.
//!
//! The shipped rows:
//!
//! - `TRAIT_CIVILIZATION_TA_SETI` (Nubia): a Mine pays 1 Production on a
//!   strategic resource and 2 Gold on a bonus or luxury one;
//! - `TRAIT_CIVILIZATION_KHMER_BARAYS`: a Farm pays 2 Food beside an Aqueduct
//!   and 1 Faith beside a Holy Site, once each however many there are;
//! - `TRAIT_CIVILIZATION_MAYAB`: a Farm pays 1 Gold;
//! - `Farm_FoodObservatoryAdjacency` pays the Maya's Farm 1 Production for each
//!   Observatory beside it, whatever its name says;
//! - `Farm_FoodSeowonAdjacency` and `Mine_ScienceSeowonAdjacency` pay Korea's
//!   Farm 1 Food and its Mine 1 Science for each Seowon beside it;
//! - `Pyramid_*Adjacency` pays the Nubian Pyramid 1 of the matching yield for
//!   each district beside it;
//! - `TRAIT_CIVILIZATION_MAORI_MANA`: Woods and Rainforest with no improvement
//!   pay the Maori 1 Production, 1 more from Mercantilism and 2 more from
//!   Conservation, and Fishing Boats pay 1 Food;
//! - `CLEOPATRA_FLOODPLAINS_RESOURCE_YIELD`: a resource on Floodplains pays the
//!   Ptolemaic Cleopatra 1 Food and 1 Culture;
//! - `TRAIT_LEADER_MAGNIFICENCES`: an improved luxury beside a Theater Square or
//!   a Château pays the second Catherine de Medici 2 Culture, once however many
//!   there are;
//! - `TRAIT_LEADER_ANTIQUES_AND_PARKS`: a Breathtaking plot pays Theodore
//!   Roosevelt (Bull Moose) 2 Science beside a Mountain or a Natural Wonder and
//!   2 Culture beside Woods or a Wonder;
//! - BBG's `BBG_MALI_FOOD_DESERT` and `BBG_MALI_GOLD_DESERT_MINES`, with their
//!   Hills: 2 Food on Mali's Desert and 2 Gold for a Mine on it.
//!
//! `docs/FIDELITY.md`, "Four civilizations' land", has the tile-turns of the live
//! games of 2026-12-22 that agree. No Korean game was among them.

use super::*;

/// `MAGNIFICENCES_CULTURE_LUXURY_ADJACENT_TO_THEATER_SQUARE_OR_CHATEAU`.
const MAGNIFICENCE_CULTURE: f64 = 2.0;

/// `TRAIT_ANTIQUES_AND_PARKS_*`, and the Appeal their plots need.
const ANTIQUES_AND_PARKS: f64 = 2.0;
const BREATHTAKING: i32 = 4;

/// The civilizations with a row on their land.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LeaderLand {
    /// Land Down Under in BBG, once Political Philosophy is in place.
    Australia,
    /// Theodore Roosevelt (Bull Moose), and no other leader of America.
    BullMoose,
    /// BBG's Songs of the Jeli: the Desert itself feeds Mali.
    Jeli,
    Khmer,
    Korea,
    /// Catherine de Medici of the Magnificences, and no other leader of France.
    Magnificence,
    /// The Production a standing wood pays with the civics they have.
    Maori {
        woods: u8,
        boats: bool,
    },
    Maya,
    Nubia,
    /// Victoria's additional Production on improved strategic resources in BBG.
    Steam,
    /// Cleopatra as the Ptolemaic queen, and no other leader of Egypt.
    Ptolemaic,
}

impl LeaderLand {
    fn of_civ(civ: &str) -> Option<Self> {
        Some(match civ {
            "Australia" => Self::Australia,
            "Khmer" => Self::Khmer,
            "Korea" => Self::Korea,
            "Mali" => Self::Jeli,
            "Maori" => Self::Maori {
                woods: 1,
                boats: true,
            },
            "Maya" => Self::Maya,
            "Nubia" => Self::Nubia,
            "Egypt" => Self::Ptolemaic,
            "England" => Self::Steam,
            "France" => Self::Magnificence,
            "America" => Self::BullMoose,
            _ => return None,
        })
    }
}

impl Game {
    pub(super) fn leader_land(&self, pid: usize) -> Option<LeaderLand> {
        let civ = self.players.get(pid)?.civ.as_str();
        let mut land = LeaderLand::of_civ(civ).filter(|_| self.owns_civ_unique(pid, civ))?;
        if land == LeaderLand::Australia
            && !(self.base_ruleset.uses_bbg()
                && self.players[pid]
                    .civics
                    .contains(&crate::name!("political_philosophy")))
        {
            return None;
        }
        if land == LeaderLand::Jeli && !self.base_ruleset.uses_bbg() {
            return None;
        }
        if land == LeaderLand::Ptolemaic && !self.led_by_the_ptolemaic_cleopatra(pid) {
            return None;
        }
        if land == LeaderLand::Steam && !self.league_age_of_steam(pid) {
            return None;
        }
        let observed = match land {
            LeaderLand::Magnificence => Some("LEADER_CATHERINE_DE_MEDICI_ALT"),
            LeaderLand::BullMoose => Some("LEADER_T_ROOSEVELT"),
            _ => None,
        };
        if observed.is_some_and(|leader| {
            self.observed_leader_types
                .get(&pid)
                .is_none_or(|seen| seen != leader)
        }) {
            return None;
        }
        if let LeaderLand::Maori { woods, boats } = &mut land {
            let civics = &self.players[pid].civics;
            if self.base_ruleset.uses_bbg() {
                *woods = u8::from(civics.contains(&crate::name!("early_empire")));
                *boats = self.players[pid]
                    .techs
                    .contains(&crate::name!("celestial_navigation"));
            }
            *woods += u8::from(civics.contains(&crate::name!("mercantilism")));
            *woods += 2 * u8::from(civics.contains(&crate::name!("conservation")));
        }
        Some(land)
    }

    /// What `land` pays the plot at `pos` whatever stands on it: a wood nobody
    /// has improved, a resource on Floodplains, or a view. The caller passes no
    /// resource its owner cannot see.
    pub(super) fn leader_ground_yields(
        &self,
        land: LeaderLand,
        pos: Pos,
        tile: &crate::world::Tile,
    ) -> Yields {
        let mut yields = Yields::default();
        if land == LeaderLand::BullMoose {
            self.add_antiques_and_parks(pos, &mut yields);
        } else if land == LeaderLand::Jeli {
            yields.food = self.jeli_desert_food(pos, tile);
        } else if land != LeaderLand::Ptolemaic {
            yields.production = Self::standing_wood_production(land, tile);
        } else if tile.resource.is_some()
            && tile.feature.is_some_and(|feature| {
                matches!(
                    feature.as_str(),
                    "floodplains" | "grassland_floodplains" | "plains_floodplains"
                )
            })
        {
            yields.food = 1.0;
            yields.culture = 1.0;
        }
        yields
    }

    /// `BBG_MALI_FOOD_DESERT[_HILLS]`: 2 Food on every Desert plot but a City
    /// Center, an Oasis and Floodplains.
    fn jeli_desert_food(&self, pos: Pos, tile: &crate::world::Tile) -> f64 {
        let watered = tile
            .feature
            .is_some_and(|feature| matches!(feature.as_str(), "oasis" | "floodplains"));
        if tile.terrain == crate::name!("desert") && !watered && self.city_at(pos).is_none() {
            2.0
        } else {
            0.0
        }
    }

    /// Each once, however many of them stand beside the plot.
    fn add_antiques_and_parks(&self, pos: Pos, yields: &mut Yields) {
        if self.tile_appeal(pos) < BREATHTAKING {
            return;
        }
        for tile in self.nbrs(pos).into_iter().filter_map(|at| self.map.get(at)) {
            if tile.terrain == crate::name!("mountain") || self.tile_is_natural_wonder(tile) {
                yields.science = ANTIQUES_AND_PARKS;
            }
            if tile.feature == Some(crate::name!("forest")) || tile.wonder.is_some() {
                yields.culture = ANTIQUES_AND_PARKS;
            }
        }
    }

    /// Production `land` pays a wood nobody has improved. A park is no
    /// improvement to the host, and a pillaged Lumber Mill still is one: the
    /// yield readers take it off the tile and leave the tile `pillaged`.
    fn standing_wood_production(land: LeaderLand, tile: &crate::world::Tile) -> f64 {
        let LeaderLand::Maori { woods, .. } = land else {
            return 0.0;
        };
        let standing = tile
            .improvement
            .is_none_or(|imp| imp == crate::name!("national_park"))
            && !tile.pillaged
            && tile.district.is_none()
            && tile.wonder.is_none();
        let wood = tile.feature.is_some_and(|feature| {
            feature == crate::name!("forest") || feature == crate::name!("jungle")
        });
        if standing && wood {
            f64::from(woods)
        } else {
            0.0
        }
    }

    /// [`Game::leader_land_plot`] for a Builder choosing a job: only a resource
    /// `pid` can see counts, Korea's rows are left out because
    /// `korea-mines-beside-the-seowon` prices them, and any job on a Maori wood
    /// costs what the wood pays while it stands.
    pub(crate) fn leader_land_job_yields(&self, pid: usize, pos: Pos, improvement: Name) -> Yields {
        match self.leader_land(pid) {
            None | Some(LeaderLand::Korea) => Yields::default(),
            Some(land) => {
                let resource = self
                    .map
                    .get(pos)
                    .and_then(|tile| tile.resource)
                    .filter(|resource| self.resource_visible_to(pid, *resource));
                let mut yields = self.leader_land_plot(land, pos, resource, improvement);
                if let Some(tile) = self.map.get(pos) {
                    yields.production -= Self::standing_wood_production(land, tile);
                }
                yields
            }
        }
    }

    /// What `land` adds to `improvement` on the plot at `pos`. The caller passes
    /// no resource its owner cannot see.
    pub(super) fn leader_land_plot(
        &self,
        land: LeaderLand,
        pos: Pos,
        resource: Option<Name>,
        improvement: Name,
    ) -> Yields {
        let mut yields = Yields::default();
        if let LeaderLand::Maori { boats, .. } = land {
            if boats && improvement == crate::name!("fishing_boats") {
                yields.food = 1.0;
            }
            return yields;
        }
        if land == LeaderLand::Jeli {
            // `BBG_MALI_GOLD_DESERT[_HILLS]_MINES`.
            if improvement == crate::name!("mine")
                && self
                    .map
                    .get(pos)
                    .is_some_and(|tile| tile.terrain == crate::name!("desert"))
            {
                yields.gold = 2.0;
            }
            return yields;
        }
        if land == LeaderLand::Australia {
            if improvement == crate::name!("pasture") {
                yields.production = 1.0;
            }
            return yields;
        }
        if land == LeaderLand::Magnificence {
            if self.is_a_magnificence(pos, resource, improvement) {
                yields.culture = MAGNIFICENCE_CULTURE;
            }
            return yields;
        }
        if land == LeaderLand::Steam {
            if resource.is_some_and(|name| {
                self.rules.resources[name].class == "strategic"
                    && self.improvement_connects_resource(improvement, name)
            }) {
                yields.production = 1.0;
            }
            return yields;
        }
        let farm = improvement == crate::name!("farm");
        let mine = improvement == crate::name!("mine");
        if !farm && !mine {
            return yields;
        }
        match land {
            LeaderLand::Nubia if mine => {
                let class = resource
                    .and_then(|resource| self.rules.resources.get_interned(resource))
                    .map(|spec| spec.class.as_str());
                match class {
                    Some("strategic") => yields.production = 1.0,
                    Some("bonus" | "luxury") => yields.gold = 2.0,
                    _ => {}
                }
            }
            LeaderLand::Khmer if farm => {
                if self.districts_beside(pos, crate::name!("aqueduct")) > 0.0 {
                    yields.food = 2.0;
                }
                if self.districts_beside(pos, crate::name!("holy_site")) > 0.0 {
                    yields.faith = 1.0;
                }
            }
            LeaderLand::Maya if farm => {
                yields.gold = 1.0;
                yields.production = self.districts_beside(pos, crate::name!("campus"));
            }
            LeaderLand::Korea => {
                let seowons = self.districts_beside(pos, crate::name!("campus"));
                if farm {
                    yields.food = seowons;
                } else {
                    yields.science = seowons;
                }
            }
            _ => {}
        }
        yields
    }

    /// `PLOT_LUXURY_ADJACENT_TO_THEATER_SQUARE_OR_CHATEAU_REQUIREMENTS`: a luxury
    /// under the improvement that works it, beside a Theater Square or a Château
    /// that is not pillaged, whoever has it.
    fn is_a_magnificence(&self, pos: Pos, resource: Option<Name>, improvement: Name) -> bool {
        let chateau = Some(crate::name!("chateau"));
        resource.is_some_and(|resource| {
            self.rules.resources[resource].class == "luxury"
                && self.improvement_connects_resource(improvement, resource)
        }) && (self.districts_beside(pos, crate::name!("theater_square")) > 0.0
            || self.plot_borders(pos, |tile| tile.improvement == chateau && !tile.pillaged))
    }

    /// How many districts of `family` are at work beside `pos`. The Seowon
    /// and the Observatory are their civilizations' Campus.
    fn districts_beside(&self, pos: Pos, family: Name) -> f64 {
        self.nbrs(pos)
            .iter()
            .filter_map(|near| self.map.tiles.get(near)?.working_district())
            .filter(|district| self.district_is_family(*district, family))
            .count() as f64
    }

    /// What the districts beside a Nubian Pyramid pay it.
    pub(super) fn add_nubian_pyramid_districts(&self, pos: Pos, yields: &mut Yields) {
        for near in self.nbrs(pos) {
            if self.city_at(near).is_some() {
                yields.food += 1.0;
                continue;
            }
            let Some(district) = self
                .map
                .tiles
                .get(&near)
                .and_then(crate::world::Tile::working_district)
            else {
                continue;
            };
            let is = |family: Name| self.district_is_family(district, family);
            if is(crate::name!("campus")) {
                yields.science += 1.0;
            } else if is(crate::name!("commercial_hub")) || is(crate::name!("harbor")) {
                yields.gold += 1.0;
            } else if is(crate::name!("holy_site")) {
                yields.faith += 1.0;
            } else if is(crate::name!("industrial_zone"))
                || (self.base_ruleset.uses_bbg()
                    && (is(crate::name!("encampment")) || is(crate::name!("aerodrome"))))
            {
                yields.production += 1.0;
            } else if is(crate::name!("theater_square")) {
                yields.culture += 1.0;
            } else if self.base_ruleset.uses_bbg()
                && (is(crate::name!("government_plaza")) || is(crate::name!("diplomatic_quarter")))
            {
                yields.culture += 1.0;
                yields.gold += 2.0;
            }
        }
    }
}

#[cfg(test)]
mod tests;
