//! Housing and Amenities a city has for its civilization and its leader.
//!
//! Each row is a trait of the shipped database. [`Game::add_leader_housing`]
//! and [`Game::leader_amenities`] are what the city's own sums read.
//!
//! `docs/FIDELITY.md`, "Housing and Amenities of a civilization's own", has
//! what the logged games showed.

use super::*;

/// A row of the table. One civilization has one at most.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LeaderComfort {
    /// Mayab: no Housing from fresh water or the coast, 1 Housing from each Farm
    /// on top of anybody's half, however far from the city, and an Amenity for
    /// each luxury beside the City Center.
    Maya,
    /// Kupe's Voyage: +3 Housing and +1 Amenity from the Palace.
    Kupe,
    /// Grand Barays: +1 Amenity from an Aqueduct. Monasteries of the King: +2
    /// Housing from a Holy Site on a river.
    Khmer,
    /// Dharma: +1 Amenity for each religion with a follower in the city.
    India,
    /// Great Turkish Bombard: +1 Amenity in a city the Ottomans did not found.
    Ottomans,
    /// Great Nusantara: +1 Amenity from an Entertainment Complex on the coast.
    Indonesia,
    /// Abraham Lincoln: +2 Amenities from an Industrial Zone.
    Lincoln,
    /// Land Down Under: +3 Housing on the coast. BBG also rewards Appeal.
    Australia,
}

impl LeaderComfort {
    fn of_civ(civ: &str) -> Option<Self> {
        Some(match civ {
            "Maya" => Self::Maya,
            "Maori" => Self::Kupe,
            "Khmer" => Self::Khmer,
            "India" => Self::India,
            "Ottomans" => Self::Ottomans,
            "Indonesia" => Self::Indonesia,
            "America" => Self::Lincoln,
            "Australia" => Self::Australia,
            _ => return None,
        })
    }

    /// The leader the row belongs to, where the civilization has more than one
    /// and the trait is the leader's. Each of them plays by default.
    fn leader(self) -> Option<&'static str> {
        match self {
            Self::Lincoln => Some("LEADER_ABRAHAM_LINCOLN"),
            _ => None,
        }
    }
}

impl Game {
    #[inline]
    fn leader_comfort(&self, pid: usize) -> Option<LeaderComfort> {
        let player = &self.players[pid];
        let row = LeaderComfort::of_civ(&player.civ)?;
        if !player.is_major() {
            return None;
        }
        if let (Some(leader), Some(observed)) = (row.leader(), self.observed_leader_types.get(&pid))
        {
            if observed != leader {
                return None;
            }
        }
        Some(row)
    }

    /// Whether the capital would have full opening water housing on this
    /// tile. Mayab receives the same housing anywhere. Land Down Under
    /// supplies three extra on the coast even without a river.
    pub fn has_full_opening_water(&self, seat: usize, at: Pos) -> bool {
        let tile = &self.map.tiles[&at];
        if self.rules.is_water(tile) || !self.terrain_allows_founding(tile) {
            return false;
        }
        let (fresh, coastal) = self.city_site_water(seat, at);
        match self.leader_comfort(seat) {
            Some(LeaderComfort::Maya) => true,
            Some(LeaderComfort::Australia) => fresh || coastal,
            _ => fresh,
        }
    }

    /// Put `city`'s Housing right for its civilization and leader, once the
    /// rules every city shares have been added up.
    #[inline]
    pub(super) fn add_leader_housing(
        &self,
        city: &City,
        has_aqueduct: bool,
        sources: &mut HousingSources,
    ) {
        match self.leader_comfort(city.owner) {
            Some(LeaderComfort::Maya) => {
                sources.water = Self::city_housing_floor(false, false, has_aqueduct);
                let farm = crate::name!("farm");
                let mut farms = 0;
                for &at in &city.owned_tiles {
                    let tile = self.map.get(at).filter(|tile| !tile.pillaged);
                    farms += usize::from(tile.is_some_and(|tile| {
                        tile.improvement == Some(farm) && !self.pays_its_builder_abroad(tile)
                    }));
                }
                if self.city_has_palace(city) {
                    // BBG 7.5.1 sql/NFP/Maya.sql, BBG_MAYA_CAPITAL_HOUSING.
                    if self.base_ruleset.uses_bbg() {
                        sources.buildings += 1.0;
                    }
                    let abroad = self.works_abroad(city.owner);
                    farms += abroad.filter(|tile| tile.improvement == Some(farm)).count();
                }
                sources.improvements += farms as f64;
            }
            Some(LeaderComfort::Kupe) if self.city_has_palace(city) => {
                sources.buildings += 3.0;
            }
            Some(LeaderComfort::Khmer) => {
                let on_a_river = self
                    .active_districts_of(city, crate::name!("holy_site"))
                    .filter(|&at| self.map.get(at).is_some_and(Tile::has_river));
                sources.districts += 2.0 * on_a_river.count() as f64;
            }
            Some(LeaderComfort::Australia)
                if city.keepsakes.sea_came_late == 0 && self.city_water(city).1 =>
            {
                sources.water += 3.0;
            }
            _ => {}
        }
    }

    /// The Amenities `city` has for its civilization and leader.
    #[inline]
    pub(super) fn leader_amenities(&self, city: &City) -> f64 {
        if let Some(amenities) = self.batey_policy_amenities(city) {
            return amenities;
        }
        if self.league_seondeok(city.owner) {
            return f64::from(u8::from(self.city_governor_active(city.owner, city.id)));
        }
        let Some(row) = self.leader_comfort(city.owner) else {
            return 0.0;
        };
        match row {
            LeaderComfort::Maya => self.luxuries_beside(city.pos) as f64,
            LeaderComfort::Kupe => f64::from(u8::from(
                self.city_has_palace(city) && !self.kupe_opens_on_land(city.owner),
            )),
            LeaderComfort::Khmer => self
                .active_districts_of(city, crate::name!("aqueduct"))
                .count() as f64,
            LeaderComfort::India => self.religions_followed_in(city).count() as f64,
            LeaderComfort::Ottomans => f64::from(u8::from(city.original_owner != city.owner)),
            LeaderComfort::Indonesia => {
                let on_the_coast = self
                    .active_districts_of(city, crate::name!("entertainment_complex"))
                    .filter(|&at| {
                        !city.sunk_land.is_inland(at)
                            && self.nbrs(at).into_iter().any(|beside| {
                                self.map.get(beside).is_some_and(|tile| {
                                    tile.terrain == crate::name!("coast")
                                        || tile.terrain == crate::name!("lake")
                                })
                            })
                    });
                on_the_coast.count() as f64
            }
            LeaderComfort::Lincoln => {
                2.0 * self
                    .active_districts_of(city, crate::name!("industrial_zone"))
                    .count() as f64
            }
            LeaderComfort::Australia if self.appeal_gives_amenities(city.owner) => {
                // BBG's two modifiers each have only a minimum and stack at 4 Appeal.
                match self.tile_appeal(city.pos) {
                    4.. => 2.0,
                    2..=3 => 1.0,
                    _ => 0.0,
                }
            }
            LeaderComfort::Australia => 0.0,
        }
    }

    fn appeal_gives_amenities(&self, pid: usize) -> bool {
        self.base_ruleset.uses_bbg()
            && self.players[pid]
                .civics
                .contains(&crate::name!("early_empire"))
    }

    /// [`Game::leader_amenities`] of a city `pid` founds at `site`, or `None`
    /// where only the founded city can tell.
    pub(super) fn leader_amenities_once_founded(
        &self,
        pid: usize,
        site: Pos,
        is_palace: bool,
    ) -> Option<f64> {
        match self.leader_comfort(pid) {
            Some(LeaderComfort::Maya) => Some(self.luxuries_beside(site) as f64),
            // Owner-wide Appeal modifiers only take effect on the settled plot.
            Some(LeaderComfort::Australia) if self.appeal_gives_amenities(pid) => None,
            Some(LeaderComfort::Kupe) => Some(f64::from(u8::from(
                is_palace && !self.kupe_opens_on_land(pid),
            ))),
            // It may begin with followers of the founder's religion.
            Some(LeaderComfort::India) if self.players[pid].religion.is_some() => None,
            _ => Some(0.0),
        }
    }

    fn luxuries_beside(&self, at: Pos) -> usize {
        let luxuries = self.nbrs(at).into_iter().filter(|&beside| {
            self.map
                .get(beside)
                .and_then(|tile| tile.resource)
                .is_some_and(|resource| self.rules.resources[resource].class == "luxury")
        });
        luxuries.count()
    }

    /// Where `city` has a working district of `family`.
    fn active_districts_of<'a>(
        &'a self,
        city: &'a City,
        family: Name,
    ) -> impl Iterator<Item = Pos> + 'a {
        city.districts
            .iter()
            .filter(move |(district, _)| self.district_is_family(**district, family))
            .map(|(_, at)| *at)
            .filter(|at| self.map.get(*at).is_some_and(|tile| !tile.pillaged))
    }
}

#[cfg(test)]
mod tests;
