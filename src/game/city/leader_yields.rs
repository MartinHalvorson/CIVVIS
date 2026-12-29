//! What a leader's own trait pays a city: the rows of the shipped database
//! that adjust a city's yields and belong to one leader or civilization.
//!
//! Two hooks in `Game::city_yields_for_order_with_cs`: `add_leader_yields`
//! before the percentages, `add_leader_yield_pct` in their one additive sum.
//! Ethiopia's Science and Culture come after both, because the host reads the
//! city's finished Faith (`faith_to_science_and_culture`). A civilization with
//! no row here costs one `None` check.

use super::*;
use crate::game::adjacency::Kinds;

/// The civilizations with a row, some of them for one of their leaders only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::game) enum LeaderYields {
    /// Lady Six Sky: `OBJECT_IS_6_TILES_FROM_CAPITAL_NOT_CAPITAL` +10% of all
    /// six yields, `OBJECT_IS_7_OR_MORE_TILES_FROM_CAPITAL` -15%.
    Maya,
    /// Toqui: +5% Production and Culture in a city with a Governor, +15% if
    /// another player founded it.
    Mapuche,
    /// Nzinga Mbande: +10% of all six on the capital's continent, -15% off it.
    Nzinga,
    /// Grand Barays: a Faith a citizen in a city with an Aqueduct. Monasteries
    /// of the King: a Holy Site's Faith adjacency is paid again as Food.
    Khmer,
    /// Aksumite Legacy: every improved resource pays a Faith for each copy of
    /// it the city has improved, so three Stone pay nine. Menelik: a city on
    /// Hills earns 15% of its Faith as Science and as Culture.
    Ethiopia,
    /// Hwarang (Seondeok): +3% Science and Culture for each title of the
    /// city's Governor, the first included.
    Seondeok,
    /// Suleiman the Magnificent: +15% Science and Culture in a Golden Age.
    Suleiman,
    /// Yongle pays per citizen from 10 citizens, with lower rates under BBG.
    Yongle,
    /// Theodora: a Holy Site's Faith adjacency is paid again as Culture, and a
    /// Farm pays the Holy Site or Hippodrome beside it a Faith.
    Theodora,
    /// Victoria, Age of Steam: +10% Production for each industrial building.
    /// BBG awards 5% each for the Factory and Power Plant.
    AgeOfSteam,
    /// Exalted Goddess of the Three Worlds: 2 Faith from a coastal City Center.
    /// In BBG, Sailing unlocks this and a separate payment on coastal districts.
    Gitarja,
    /// Ludwig, Swan King: Culture from a Wonder for each district beside
    /// it. [`Game::swan_king_tourism`] is the rest of the trait.
    SwanKing,
    /// Saladin, Righteousness of the Faith: +10% Science, Faith and Culture in
    /// a city with his religion's worship building.
    Saladin,
}

const MAYA_NEAR: i32 = 6;

impl LeaderYields {
    /// The row `civ` may have. [`Game::leader_yields`] checks the leader.
    pub(super) fn of_civ(civ: &str) -> Option<Self> {
        Some(match civ {
            "Maya" => Self::Maya,
            "Mapuche" => Self::Mapuche,
            "Kongo" => Self::Nzinga,
            "Khmer" => Self::Khmer,
            "Ethiopia" => Self::Ethiopia,
            "Korea" => Self::Seondeok,
            "Ottomans" => Self::Suleiman,
            "China" => Self::Yongle,
            "Byzantium" => Self::Theodora,
            "England" => Self::AgeOfSteam,
            "Indonesia" => Self::Gitarja,
            "Germany" => Self::SwanKing,
            "Arabia" => Self::Saladin,
            _ => return None,
        })
    }

    /// The one leader the row belongs to, and whether a game that observed no
    /// leader plays them (`leader` in `data/civs.json`).
    fn leader(self) -> Option<(&'static str, bool)> {
        match self {
            Self::Nzinga => Some(("LEADER_NZINGA_MBANDE", false)),
            Self::Seondeok => Some(("LEADER_SEONDEOK", true)),
            Self::Suleiman => Some(("LEADER_SULEIMAN_ALT", false)),
            Self::Yongle => Some(("LEADER_YONGLE", false)),
            Self::Theodora => Some(("LEADER_THEODORA", false)),
            Self::AgeOfSteam => Some(("LEADER_VICTORIA_ALT", false)),
            Self::Gitarja => Some(("LEADER_GITARJA", true)),
            Self::SwanKing => Some(("LEADER_LUDWIG", false)),
            Self::Saladin => Some(("LEADER_SALADIN", true)),
            Self::Maya => Some(("LEADER_LADY_SIX_SKY", true)),
            Self::Mapuche | Self::Khmer | Self::Ethiopia => None,
        }
    }
}

impl Game {
    /// Hwarang is Seondeok's. BBG has six separate Science grants, each
    /// requiring one more title of an established Governor.
    #[inline]
    pub(in crate::game) fn league_seondeok(&self, pid: usize) -> bool {
        self.base_ruleset.uses_bbg() && self.led_by_default(pid, "Korea", "LEADER_SEONDEOK")
    }

    /// BBG moves several English production bonuses to this persona alone.
    #[inline]
    pub(in crate::game) fn league_age_of_steam(&self, pid: usize) -> bool {
        self.base_ruleset.uses_bbg()
            && self.owns_civ_unique(pid, "England")
            && self.leader_yields(pid, LeaderYields::AgeOfSteam).is_some()
    }

    /// BBG's two Lijia milestones use the same random boosts as a village.
    /// Record a crossing per city so losing citizens and regrowing cannot
    /// farm the reward. Loading an older game does not itself award boosts.
    pub(in crate::game) fn note_yongle_growth(&mut self, pid: usize, cid: u32, pop: i64) {
        if !self.owns_civ_unique(pid, "China")
            || self.leader_yields(pid, LeaderYields::Yongle).is_none()
        {
            return;
        }
        let milestone = format!("yongle_population:{cid}:{pop}");
        if self.players[pid].counters.insert(milestone, 1).is_none() {
            self.grant_earliest_boosts(pid, 1, pop == 13);
        }
    }

    /// `row` if the leader `pid` plays is the one it belongs to.
    pub(in crate::game) fn leader_yields(
        &self,
        pid: usize,
        row: LeaderYields,
    ) -> Option<LeaderYields> {
        let Some((leader, by_default)) = row.leader() else {
            return Some(row);
        };
        match self.observed_leader_types.get(&pid) {
            Some(observed) => observed == leader,
            None => by_default,
        }
        .then_some(row)
    }

    #[cold]
    #[inline(never)]
    pub(super) fn add_leader_yields(&self, row: LeaderYields, city: &City, ys: &mut Yields) {
        let citizens = city.pop as f64;
        match row {
            LeaderYields::Khmer => {
                if self.city_has_active_district_family(city, crate::name!("aqueduct")) {
                    ys.faith += self.rules.abilities.barays_faith_population * citizens;
                }
                ys.food += self.holy_site_faith_adjacency(city);
            }
            LeaderYields::Theodora => {
                ys.culture += self.holy_site_faith_adjacency(city);
                ys.faith += self.hippodrome_farm_faith(city);
            }
            LeaderYields::Ethiopia => ys.faith += self.improved_resource_copies_squared(city),
            LeaderYields::Gitarja => ys.faith += self.gitarja_coastal_faith(city),
            LeaderYields::SwanKing => {
                for wonder in self.wonder_plots(city) {
                    ys.culture += self.swan_king_culture(city.owner, wonder);
                }
            }
            LeaderYields::Yongle if city.pop >= 10 => {
                let (science, culture, gold) = if self.base_ruleset.uses_bbg() {
                    (0.7, 0.5, 0.5)
                } else {
                    (1.0, 1.0, 2.0)
                };
                ys.science += science * citizens;
                ys.culture += culture * citizens;
                ys.gold += gold * citizens;
            }
            _ => {}
        }
    }

    fn gitarja_coastal_faith(&self, city: &City) -> f64 {
        let league = self.base_ruleset.uses_bbg();
        let techs = &self.players[city.owner].techs;
        if league && !techs.contains(&crate::name!("sailing")) {
            return 0.0;
        }
        let mut faith = if city.keepsakes.water_came_late == 0 && self.city_is_coastal(city) {
            2.0
        } else {
            0.0
        };
        if league {
            // BBG_FAITH_DISTRICT_INDO_BASE and its Shipbuilding partner
            // check each finished district's own shore, even in an inland city.
            let per = if techs.contains(&crate::name!("shipbuilding")) {
                2.0
            } else {
                1.0
            };
            for &(district, ref positions) in &city.districts.0 {
                if matches!(
                    self.district_family(district).as_str(),
                    "city_center"
                        | "aqueduct"
                        | "canal"
                        | "dam"
                        | "neighborhood"
                        | "spaceport"
                        | "wonder"
                ) {
                    continue;
                }
                for &at in positions {
                    if self.district_is_active(city, district, at)
                        && !city.sunk_land.is_inland(at)
                        && self.plot_borders(at, |tile| {
                            matches!(tile.terrain.as_str(), "coast" | "lake")
                        })
                    {
                        faith += per;
                    }
                }
            }
        }
        faith
    }

    fn maya_capital(&self, pid: usize) -> Option<&City> {
        self.cities
            .values()
            .find(|city| city.owner == pid && self.city_has_palace(city))
    }

    /// Whether a city of `pid`'s at `at` may have less than its Center's 2 Food:
    /// in a drought, or because [`Game::add_leader_yield_pct`] takes from all six
    /// yields, for how far off it lies or for having no Governor, as every new city.
    pub(in crate::game) fn may_lose_food(&self, pid: usize, at: Pos) -> bool {
        if self.turn < 100_000 {
            return false;
        }
        if self.map.get(at).is_some_and(|tile| tile.drought) {
            return true;
        }
        let row = LeaderYields::of_civ(&self.players[pid].civ);
        match row.and_then(|row| self.leader_yields(pid, row)) {
            Some(LeaderYields::Maya) => self
                .maya_capital(pid)
                .is_some_and(|capital| self.wdist(capital.pos, at) > MAYA_NEAR),
            Some(LeaderYields::Nzinga) if !self.base_ruleset.uses_bbg() => {
                self.home_continent(pid).is_some() && self.on_foreign_continent(pid, at)
            }
            Some(LeaderYields::Seondeok) if self.base_ruleset.uses_bbg() => self.players[pid]
                .civics
                .contains(&crate::name!("feudalism")),
            _ => false,
        }
    }

    #[cold]
    #[inline(never)]
    pub(super) fn add_leader_yield_pct(&self, row: LeaderYields, city: &City, pct: &mut Yields) {
        let all_six = |pct: &mut Yields, percent: f64| {
            pct.add(Yields {
                food: percent,
                production: percent,
                gold: percent,
                science: percent,
                culture: percent,
                faith: percent,
            });
        };
        match row {
            LeaderYields::Maya => {
                let capital = self.maya_capital(city.owner);
                if let Some(capital) = capital.filter(|capital| capital.id != city.id) {
                    let near = self.wdist(capital.pos, city.pos) <= MAYA_NEAR;
                    let amounts = &self.rules.abilities;
                    let percent = if near {
                        amounts.trait_leader_nearby_cities_gain_yields
                    } else {
                        amounts.trait_leader_nearby_cities_lose_yields
                    };
                    all_six(pct, percent);
                }
            }
            LeaderYields::Nzinga if self.base_ruleset.uses_bbg() => {
                // BBG_CITY_HAS_MBANZA pays once per city, even with two.
                if !city.districts.positions(crate::name!("mbanza")).is_empty() {
                    pct.gold += 15.0;
                    pct.culture += 15.0;
                }
            }
            LeaderYields::Nzinga => {
                if self.home_continent(city.owner).is_some() {
                    let abroad = self.on_foreign_continent(city.owner, city.pos);
                    all_six(pct, if abroad { -15.0 } else { 10.0 });
                }
            }
            LeaderYields::Mapuche if self.city_governor_titles(city) > 0 => {
                let percent = if city.original_owner == city.owner {
                    5.0
                } else {
                    15.0
                };
                pct.production += percent;
                pct.culture += percent;
            }
            LeaderYields::Seondeok if self.base_ruleset.uses_bbg() => {
                // BBG_CITY_FOUNDED_AND_NO_GOV_REQSET checks assignment.
                // The established Governor's bonus applies to buildings
                // alone, alongside the Rationalism multiplier.
                if city.owner == city.original_owner
                    && self.players[city.owner]
                        .civics
                        .contains(&crate::name!("feudalism"))
                    && !self.city_governor_active(city.owner, city.id)
                {
                    all_six(pct, -10.0);
                }
            }
            LeaderYields::Seondeok => {
                let percent = 3.0 * self.city_governor_titles(city) as f64;
                pct.science += percent;
                pct.culture += percent;
            }
            LeaderYields::Suleiman
                if matches!(self.players[city.owner].age.as_str(), "golden" | "heroic") =>
            {
                pct.science += 15.0;
                pct.culture += 15.0;
            }
            LeaderYields::AgeOfSteam => {
                let built = |names: &[Name]| {
                    names
                        .iter()
                        .any(|&name| self.city_has_active_building_family(city, name))
                };
                let league = self.base_ruleset.uses_bbg();
                let steps = [
                    !league && built(&[crate::name!("workshop")]),
                    built(&[crate::name!("factory")]),
                    built(&[
                        crate::name!("coal_power_plant"),
                        crate::name!("oil_power_plant"),
                        crate::name!("nuclear_power_plant"),
                    ]),
                ];
                let percent = if league { 5.0 } else { 10.0 };
                pct.production += percent * steps.iter().filter(|built| **built).count() as f64;
            }
            LeaderYields::Saladin if self.has_own_worship_building(city) => {
                let bonus = self.worship_yield_pct(city.owner);
                pct.science += bonus;
                pct.faith += bonus;
                pct.culture += bonus;
            }
            _ => {}
        }
    }

    /// Menelik's share of a Hills city's `faith`, which is the city's finished
    /// figure: Harar's 8 at -10% Amenities paid 1.08, not 1.2. The league's rules
    /// also pay it to a city that stands on a resource.
    pub(super) fn faith_to_science_and_culture(
        &self,
        row: LeaderYields,
        city: &City,
        faith: f64,
    ) -> f64 {
        if row != LeaderYields::Ethiopia {
            return 0.0;
        }
        let Some(tile) = self.map.get(city.pos) else {
            return 0.0;
        };
        let abilities = &self.rules.abilities;
        let on_a_resource = abilities.trait_faith_into_science_resource;
        let percent = if tile.hills {
            abilities.trait_faith_into_science_hills
        } else if on_a_resource > 0.0
            && tile
                .resource
                .is_some_and(|resource| self.resource_visible_to(city.owner, resource))
        {
            on_a_resource
        } else {
            0.0
        };
        percent / 100.0 * faith.max(0.0)
    }

    /// The plots of `city`'s Wonders, finished or only begun, whether it goes on with
    /// them or not. To the game such a plot is a finished district from the day the Wonder
    /// is begun. So Ludwig is paid for it, "even if not finished", and a Suzerain of Nan
    /// Madol too. The Canals the Panama Canal lays out are no Wonders.
    pub(in crate::game) fn wonder_plots<'a>(
        &'a self,
        city: &'a City,
    ) -> impl Iterator<Item = Pos> + 'a {
        let begun = city.owned_tiles.iter().copied().filter(|&at| {
            let tile = self.map.get(at);
            let wonder = tile.and_then(|tile| tile.wonder_foundation);
            wonder.is_some_and(|wonder| self.rules.wonders.contains_key(wonder))
        });
        city.wonders.values().copied().chain(begun)
    }

    /// The Culture Ludwig is paid for the Wonder at `at`. A City Center beside
    /// it counts as a district, as it does for every other adjacency, and so does
    /// a pillaged district: the row is one of `adjacency/leaders.rs`'s kind.
    fn swan_king_culture(&self, pid: usize, at: Pos) -> f64 {
        let districts = self.surroundings(pid, at).count(Kinds::ANY_DISTRICT);
        self.rules.abilities.ludwig_wonder_adjacency * districts as f64
    }

    /// `LUDWIG_CULTURE_TOURISM_DISTRICTS`: with Castles, a Wonder and a
    /// district each pay their Culture adjacency again as Tourism. Lists the
    /// tiles that pay, each with its city, and how much.
    pub(in crate::game) fn swan_king_tourism(&self, pid: usize) -> Vec<(u32, Pos, f64)> {
        let row = LeaderYields::SwanKing;
        if !self.owns_civ_unique(pid, "Germany")
            || self.leader_yields(pid, row).is_none()
            || !self.players[pid].techs.contains(&crate::name!("castles"))
        {
            return Vec::new();
        }
        let mut sites = Vec::new();
        for id in self.player_city_ids(pid) {
            let city = &self.cities[&id];
            sites.extend(
                self.wonder_plots(city)
                    .map(|at| (id, at, self.swan_king_culture(pid, at))),
            );
            for &(district, ref positions) in &city.districts.0 {
                for &at in positions {
                    if self.district_is_active(city, district, at) {
                        let beside = self.district_adjacency_for_city(city, district, at);
                        sites.push((id, at, beside.culture.trunc()));
                    }
                }
            }
        }
        sites.retain(|&(_, _, tourism)| tourism > 0.0);
        sites
    }

    /// Titles of the Governor established in `city`: the appointment and each
    /// promotion. `GovernorState::promotions` leaves the appointment out.
    pub(in crate::game) fn city_governor_titles(&self, city: &City) -> usize {
        self.players[city.owner]
            .governor_roster
            .iter()
            .filter(|(_, state)| state.city == Some(city.id))
            .filter(|(&name, state)| {
                self.established_roster_governor(city.owner, name, state)
                    .is_some()
            })
            .map(|(_, state)| 1 + state.promotions.len())
            .sum()
    }

    /// The Faith adjacency of the city's Holy Site as its cards leave it: the
    /// host paid Khmer 12 Food beside 12 Faith under Scripture.
    pub(in crate::game) fn holy_site_faith_adjacency(&self, city: &City) -> f64 {
        let mut faith = 0.0;
        for &(district, ref positions) in &city.districts.0 {
            if !self.district_is_family(district, crate::name!("holy_site")) {
                continue;
            }
            for &position in positions {
                if self.district_is_active(city, district, position) {
                    faith += self
                        .district_yields_for_city(city, district, position, None)
                        .faith;
                }
            }
        }
        faith
    }

    /// The sum over the city's improved resources of the square of how many
    /// plots of each it has improved.
    fn improved_resource_copies_squared(&self, city: &City) -> f64 {
        let improved = self.resources_improved_in(city);
        let squares = improved.iter().map(|&(_, plots)| f64::from(plots * plots));
        squares.sum()
    }
}

#[cfg(test)]
mod tests;
