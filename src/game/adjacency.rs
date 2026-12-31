//! District adjacency calculator: what every district would earn at every
//! candidate plot, before anything is built.
//!
//! [`Game::district_adjacency`] answers what a district *does* earn where it
//! stands.  Planning needs the other direction — every plot a district *could*
//! stand on, ranked, with the ledger that explains each figure — and it needs
//! two assumptions live yields must never make: a city center that does not
//! exist yet (settlement planning) and foundations counted as the districts
//! they will become (build-order planning).  Those assumptions are a
//! [`PlanAssumption`] handed to the one adjacency implementation, so the
//! calculator can never drift from what the engine pays:
//!
//! - `surroundings.rs` counts what stands around a plot, once for every rule;
//! - `tables.rs` is what the ruleset pays for it;
//! - `leaders.rs` is what some civilizations are paid besides;
//! - `earned.rs` adds it all up, with a ledger for whoever asks;
//! - `settlement.rs` prices the plots around a city that does not exist yet.
//!
//! Consumers: `AdvancedAi::settle_value` (a site's district potential),
//! production site ranking (via `district_yields`, unchanged), and the
//! server's `GET /adjacency` for anyone planning against a live game.

use super::{AdjacencySource, Game};
use crate::name::Name;
use crate::rules::Yields;
use crate::shared_sort::SharedSort;
use crate::world::Tile;
use crate::Pos;

mod earned;
mod leaders;
mod settlement;
mod surroundings;
mod tables;
mod zone_layout;

pub(crate) use settlement::PlotAdjacencies;
pub(in crate::game) use surroundings::{Kinds, Look, Surroundings};
pub(in crate::game) use tables::{AdjacencyFamily, AdjacencyTables};

/// Planning assumptions layered onto the live adjacency rules.  `None`
/// everywhere reproduces live yields exactly.
#[derive(Clone, Copy, Default)]
pub struct PlanAssumption {
    /// Treat this tile as a city center — the city a settler is about to
    /// found.  Pays the `city_center` and `district` adjacency keys.
    pub city_center: Option<Pos>,
    /// Count district foundations under construction as the districts they
    /// will become, so a queued Aqueduct already attracts the Industrial
    /// Zone beside it.
    pub foundations: bool,
}

/// One candidate plot in a district's forecast.
#[derive(Clone, serde::Serialize)]
pub struct SiteForecast {
    pub pos: Pos,
    /// Adjacency yields alone — base district yields are site-independent.
    pub yields: Yields,
    /// The ledger: every source line that pays at this plot.
    pub sources: Vec<AdjacencySource>,
}

/// Everything one district could earn in one city: every legal (or, for
/// settlement, plausible) plot, best first.
#[derive(Clone, serde::Serialize)]
pub struct DistrictForecast {
    /// The concrete district this civilization builds — `seowon` for Korea
    /// where everyone else forecasts `campus`.
    pub district: Name,
    /// The base family, so callers can group uniques with their stand-ins.
    pub family: Name,
    pub sites: Vec<SiteForecast>,
}

impl Game {
    /// The district `pid`'s civilization builds for `family`: its unique
    /// replacement where it has one, otherwise the family itself. The engine
    /// blocks the ordinary district for a civilization with its own.
    pub fn civ_district_variant(&self, pid: usize, family: &str) -> Name {
        let family = Name::new(family);
        self.rules
            .districts
            .iter()
            .find(|(_, spec)| {
                spec.replaces == Some(family)
                    && spec.unique_to.as_deref().is_some_and(|civ| {
                        self.owns_civ_unique(pid, civ) && self.structure_owner_eligible(pid, civ)
                    })
            })
            .map_or(family, |(name, _)| *name)
    }

    /// Every district `pid`'s civilization can ever build, uniques standing
    /// in for the families they replace, in ruleset order.  Tech and civic
    /// gates are deliberately ignored: planning is about the future.
    /// `adjacency_only` limits the list to districts with adjacency rules —
    /// the settlement path wants only those, the city calculator wants all.
    pub fn plannable_districts(&self, pid: usize, adjacency_only: bool) -> Vec<Name> {
        let civ = self.players[pid].civ.as_str();
        let eligible = self.structure_owner_eligible(pid, civ);
        self.rules
            .districts
            .iter()
            .filter(|(name, spec)| {
                spec.buildable
                    && (!adjacency_only || !spec.adjacency.is_empty())
                    && spec
                        .unique_to
                        .as_ref()
                        .is_none_or(|unique| unique == civ && eligible)
                    && !self.rules.districts.values().any(|candidate| {
                        candidate.replaces == Some(**name)
                            && candidate.unique_to.as_deref() == Some(civ)
                            && eligible
                    })
            })
            .map(|(name, _)| *name)
            .collect()
    }

    /// The full calculator for a standing city: every buildable district ×
    /// every legal site, adjacency yields and ledger, best site first.
    /// Foundations count as districts, so a build queue's own plan is part
    /// of the forecast.  Sites the city has already founded a district on
    /// are included (they come back from `district_sites`) — their forecast
    /// is what the queued district will earn.
    pub fn district_adjacency_calculator(&self, cid: u32) -> Vec<DistrictForecast> {
        let city = &self.cities[&cid];
        let owner = city.owner;
        let plan = PlanAssumption {
            city_center: None,
            foundations: true,
        };
        self.plannable_districts(owner, false)
            .into_iter()
            .map(|district| {
                let sites = self
                    .district_sites(cid, district)
                    .into_iter()
                    .map(|pos| self.site_forecast(owner, district, pos, plan))
                    .collect();
                DistrictForecast {
                    district,
                    family: self.district_family(district),
                    sites: rank(sites),
                }
            })
            .collect()
    }

    /// The calculator for a city that does not exist: what would each
    /// adjacency-bearing district earn near a city founded at `center`?
    /// Candidate plots are the unclaimed, physically legal tiles within
    /// `radius` (keep it ≤ 2 on hot paths; every check here is
    /// neighbour-local, so the sphere never pays a distance search).
    /// Ownership and tech gates are ignored — the future city will own the
    /// ground and research the unlocks; permanent terrain is what a settler
    /// can still choose between.
    pub fn settlement_adjacency_potential(
        &self,
        pid: usize,
        center: Pos,
        radius: i32,
    ) -> Vec<DistrictForecast> {
        let plan = PlanAssumption {
            city_center: Some(center),
            foundations: true,
        };
        let candidates = self.settlement_candidates(center, radius);
        self.plannable_districts(pid, true)
            .into_iter()
            .map(|district| {
                let sites = candidates
                    .iter()
                    .copied()
                    .filter(|pos| self.plot_fits_placement(pid, district, *pos, center))
                    .map(|pos| self.site_forecast(pid, district, pos, plan))
                    .collect();
                DistrictForecast {
                    district,
                    family: self.district_family(district),
                    sites: rank(sites),
                }
            })
            .collect()
    }

    /// EXPERIMENT: the points of the district of `cid` at `pos`, of the best other site
    /// on the city's own ground, and of the best within three tiles that no other city
    /// owns. Before cards, foundations counted, `pos` itself bare.
    pub fn exp_site_points(&self, cid: u32, district: Name, pos: Pos) -> Option<[f64; 3]> {
        let city = &self.cities[&cid];
        let mut bare = *self.map.get(pos)?;
        bare.district = None;
        bare.district_foundation = None;
        let here = self.exp_points(district, pos, city.owner, &bare);
        let mut best = [here; 3];
        for at in self.wdisk(city.pos, 3) {
            let Some(tile) = self.map.get(at).filter(|_| at != pos && at != city.pos) else {
                continue;
            };
            let ours = tile.owner_city == Some(cid);
            let mut free = *tile;
            free.owner_city = None;
            if !(ours || tile.owner_city.is_none())
                || !self.tile_could_hold_a_district(&free)
                || !self.plot_fits_placement(city.owner, district, at, city.pos)
            {
                continue;
            }
            let points = self.exp_points(district, at, city.owner, &bare);
            if ours {
                best[1] = best[1].max(points);
            }
            best[2] = best[2].max(points);
        }
        Some(best)
    }

    /// EXPERIMENT: whether the ground of `plot` takes an Aqueduct of the city on `center`, or
    /// a Dam, as `district_sites` asks it. `plot_fits_placement` never says yes to either.
    pub(crate) fn exp_takes_a_support(&self, plot: Pos, center: Option<Pos>) -> bool {
        let Some(tile) = self.map.get(plot) else {
            return false;
        };
        let is =
            |feature: Option<Name>, names: &[Name]| feature.is_some_and(|it| names.contains(&it));
        let Some(center) = center else {
            let plains = [
                crate::name!("floodplains"),
                crate::name!("grassland_floodplains"),
                crate::name!("plains_floodplains"),
            ];
            return is(tile.feature, &plains) && self.dam_has_available_river(plot);
        };
        let around = self.nbrs(plot);
        if !around.contains(&center) {
            return false;
        }
        let shared = self.map.direction_to(plot, center);
        let river = (tile.river_edges.iter().enumerate())
            .any(|(edge, present)| *present && Some(edge) != shared);
        river
            || around.iter().any(|beside| {
                self.map.get(*beside).is_some_and(|tile| {
                    tile.terrain == crate::name!("mountain")
                        || tile.terrain == crate::name!("lake")
                        || is(tile.feature, &[crate::name!("oasis")])
                })
            })
    }

    /// EXPERIMENT: the plots beside `at` where a city of `pid` could still build an Aqueduct,
    /// one a city, or a Dam. An Industrial Zone at `at` would earn 2 points from each.
    pub(crate) fn exp_supports_beside(&self, pid: usize, at: Pos) -> usize {
        let aqueduct = crate::name!("aqueduct");
        let mut served: Vec<u32> = Vec::new();
        let mut dams = 0;
        for plot in self.nbrs(at) {
            let Some(tile) = self.map.get(plot) else {
                continue;
            };
            let mut free = *tile;
            free.owner_city = None;
            if self.city_at(plot).is_some() || !self.tile_could_hold_a_district(&free) {
                continue;
            }
            let theirs = |cid: u32| tile.owner_city.is_none_or(|owner| owner == cid);
            let host = self.player_city_ids(pid).into_iter().find(|cid| {
                let city = &self.cities[cid];
                theirs(*cid)
                    && !served.contains(cid)
                    && !self.city_has_district_family(city, aqueduct)
                    && self.city_foundation_count(city, Some(aqueduct)) == 0
                    && self.exp_takes_a_support(plot, Some(city.pos))
            });
            if let Some(cid) = host {
                served.push(cid);
                continue;
            }
            let owner = tile.owner_city.and_then(|cid| self.cities.get(&cid));
            if owner.is_some_and(|city| city.owner == pid) && self.exp_takes_a_support(plot, None) {
                dams += 1;
            }
        }
        served.len() + dams
    }

    /// EXPERIMENT: the Production a turn an Aqueduct or a Dam of `pid` at `at` adds to the
    /// Industrial Zones beside it. The card that doubles their adjacency is held by four of
    /// five seats from Guilds on and is counted before; a coal plant pays the points again. A
    /// city without a zone that could found one beside it counts for half, once.
    pub(crate) fn exp_support_production(&self, pid: usize, at: Pos) -> f64 {
        let family = crate::name!("industrial_zone");
        let card = self.policy_effect(pid, crate::name!("industrial_zone_adjacency_pct"));
        let point = 1.0 + (card / 100.0).max(1.0);
        let (mut paid, mut planned) = (0.0, false);
        for plot in self.nbrs(at) {
            let Some(tile) = self.map.get(plot) else {
                continue;
            };
            let owner = tile.owner_city.and_then(|cid| self.cities.get(&cid));
            let Some(city) = owner.filter(|city| city.owner == pid) else {
                continue;
            };
            let begun = tile.district_foundation.as_ref().map(|it| it.district);
            if let Some(district) = tile.district.or(begun) {
                if self.district_family(district) == family {
                    let plant = city.buildings.contains(&crate::name!("coal_power_plant"));
                    paid += 2.0 * point * if plant { 2.0 } else { 1.0 };
                }
                continue;
            }
            let mut free = *tile;
            free.owner_city = None;
            planned |= self.city_at(plot).is_none()
                && self.tile_could_hold_a_district(&free)
                && !self.city_has_district_family(city, family)
                && self.city_foundation_count(city, Some(family)) == 0;
        }
        paid + if planned { point } else { 0.0 }
    }

    /// EXPERIMENT: by the coin `exp_setups`, the same build on a better plot of the city: an
    /// Industrial Zone where the most Aqueducts and Dams stand or could still stand beside
    /// it, and an Aqueduct or a Dam where it serves the most zones. `None` where it stands
    /// best already.
    pub(crate) fn exp_setup_item(
        &self,
        pid: usize,
        cid: u32,
        item: &super::Item,
    ) -> Option<super::Item> {
        let super::Item::District { district, pos } = item else {
            return None;
        };
        if !self.players[pid].counters.contains_key("exp_setups")
            || self.map.get(*pos)?.district_foundation.is_some()
        {
            return None;
        }
        let family = self.district_family(*district);
        let zone = family == crate::name!("industrial_zone");
        if !zone && family != crate::name!("aqueduct") && family != crate::name!("dam") {
            return None;
        }
        let worth = |at: Pos| -> f64 {
            if !zone {
                return self.exp_support_production(pid, at);
            }
            let Some(mut bare) = self.map.get(at).copied() else {
                return 0.0;
            };
            bare.district = None;
            let supports = self.exp_supports_beside(pid, at).min(3);
            let given = if self.players[pid].counters.contains_key("exp_together") {
                self.exp_given(pid, *district, at)
            } else {
                0.0
            };
            self.exp_points(*district, at, pid, &bare) + 2.0 * supports as f64 + given
        };
        let mut best = (worth(*pos), *pos);
        for at in self.district_sites(cid, *district) {
            let paid = worth(at);
            if paid > best.0 + 1e-9 {
                best = (paid, at);
            }
        }
        (best.1 != *pos).then_some(super::Item::District {
            district: *district,
            pos: best.1,
        })
    }

    /// EXPERIMENT: Gold and Faith points count half.
    fn exp_point_worth(&self, district: Name) -> f64 {
        match self.district_family(district).as_str() {
            "commercial_hub" | "harbor" | "holy_site" => 0.5,
            _ => 1.0,
        }
    }

    /// EXPERIMENT: what `district` at `at` adds to the districts of `pid` beside it.
    fn exp_given(&self, pid: usize, district: Name, at: Pos) -> f64 {
        let Some(mut bare) = self.map.get(at).copied() else {
            return 0.0;
        };
        bare.district = None;
        bare.district_foundation = None;
        let mut placed = bare;
        placed.district = Some(district);
        placed.improvement = None;
        placed.feature = None;
        placed.pillaged = false;
        let mut given = 0.0;
        for beside in self.nbrs(at) {
            let Some(tile) = self.map.get(beside) else {
                continue;
            };
            let owner = tile.owner_city.and_then(|cid| self.cities.get(&cid));
            let begun = tile.district_foundation.as_ref().map(|it| it.district);
            let Some(name) = tile.district.or(begun) else {
                continue;
            };
            if owner.is_none_or(|city| city.owner != pid) {
                continue;
            }
            let more = self.exp_points(name, beside, pid, &placed)
                - self.exp_points(name, beside, pid, &bare);
            given += self.exp_point_worth(name) * more;
        }
        given
    }

    /// EXPERIMENT: a district's own points at `at` and what it adds to those beside it.
    fn exp_together_points(&self, pid: usize, district: Name, at: Pos) -> f64 {
        let Some(mut bare) = self.map.get(at).copied() else {
            return 0.0;
        };
        bare.district = None;
        bare.district_foundation = None;
        self.exp_point_worth(district) * self.exp_points(district, at, pid, &bare)
            + self.exp_given(pid, district, at)
    }

    /// EXPERIMENT: the points of the district of `cid` at `pos` with what it adds beside it,
    /// and of the best plot its city could give it today, `pos` included.
    pub fn exp_together_room(&self, cid: u32, district: Name, pos: Pos) -> [f64; 2] {
        let city = &self.cities[&cid];
        let here = self.exp_together_points(city.owner, district, pos);
        let mut best = here;
        for at in self.wdisk(city.pos, 3) {
            let free = self.map.get(at).is_some_and(|tile| {
                let mut free = *tile;
                free.owner_city = None;
                tile.owner_city == Some(cid) && self.tile_could_hold_a_district(&free)
            });
            if at != city.pos
                && free
                && self.plot_fits_placement(city.owner, district, at, city.pos)
            {
                best = best.max(self.exp_together_points(city.owner, district, at));
            }
        }
        [here, best]
    }

    /// EXPERIMENT: by the coin `exp_together`, the same district on the plot of the city where
    /// its own points and what it adds to the districts beside it are highest, if that is a
    /// point more. See `PREREG.md`.
    pub(crate) fn exp_together_item(
        &self,
        pid: usize,
        cid: u32,
        item: &super::Item,
    ) -> Option<super::Item> {
        let super::Item::District { district, pos } = item else {
            return None;
        };
        let counters = &self.players[pid].counters;
        let from = self.map.get(*pos)?;
        if !counters.contains_key("exp_together") || from.district_foundation.is_some() {
            return None;
        }
        let moves = match self.district_family(*district).as_str() {
            "campus" | "theater_square" | "commercial_hub" | "harbor" | "holy_site"
            | "government_plaza" | "diplomatic_quarter" => true,
            "industrial_zone" => !counters.contains_key("exp_setups"),
            _ => false,
        };
        if !moves {
            return None;
        }
        let least = self.exp_together_points(pid, *district, *pos) + 1.0 - 1e-9;
        let mut best: Option<(f64, Pos)> = None;
        for at in self.district_sites(cid, *district) {
            let low = (self.map.get(at)).is_none_or(|tile| tile.coastal_lowland > 0);
            if at == *pos || low && from.coastal_lowland == 0 {
                continue;
            }
            let points = self.exp_together_points(pid, *district, at);
            if points >= least && best.is_none_or(|(most, _)| points > most + 1e-9) {
                best = Some((points, at));
            }
        }
        best.map(|(_, pos)| super::Item::District {
            district: *district,
            pos,
        })
    }

    /// EXPERIMENT: every district of `pid` that its neighbours pay, finished or founded:
    /// its city, its name, its family, its tile, whether it is finished, and what it
    /// earns now before cards.
    pub fn exp_paid_districts(&self, pid: usize) -> Vec<(u32, Name, Name, Pos, bool, f64)> {
        let mut found = Vec::new();
        for cid in self.player_city_ids(pid) {
            let city = &self.cities[&cid];
            let mut note = |name: Name, pos: Pos, done: bool| {
                if !self.rules.districts[name].adjacency.is_empty() {
                    let now = self.district_base_adjacency(name, pos).total();
                    found.push((cid, name, self.district_family(name), pos, done, now));
                }
            };
            for (name, pos) in &city.districts {
                note(*name, *pos, true);
            }
            for pos in &city.owned_tiles {
                let tile = self.map.get(*pos);
                if let Some(begun) = tile.and_then(|tile| tile.district_foundation.as_ref()) {
                    note(begun.district, *pos, false);
                }
            }
        }
        found
    }

    /// Unclaimed, physically buildable plots within `radius` of `center`.
    fn settlement_candidates(&self, center: Pos, radius: i32) -> Vec<Pos> {
        self.wdisk(center, radius)
            .into_iter()
            .filter(|pos| *pos != center)
            .filter(|pos| {
                (self.map.get(*pos)).is_some_and(|it| self.tile_could_hold_a_district(it))
            })
            .collect()
    }

    fn site_forecast(
        &self,
        pid: usize,
        district: Name,
        pos: Pos,
        plan: PlanAssumption,
    ) -> SiteForecast {
        let mut sources = Vec::new();
        let yields =
            self.district_adjacency_for_settler(district, pos, plan, Some(&mut sources), pid);
        SiteForecast {
            pos,
            yields,
            sources,
        }
    }

    /// The physical half of `district_sites`'s fresh-plot filter, for a plot
    /// no city owns yet: nothing standing on it, nothing irreplaceable under
    /// it.  Tech-gated feature removal is deliberately not checked.
    fn tile_could_hold_a_district(&self, tile: &Tile) -> bool {
        let taken = tile.flooded
            || tile.district.is_some()
            || tile.is_a_building_site()
            || tile.wonder.is_some()
            || tile.improvement == Some(crate::name!("national_park"))
            || tile.owner_city.is_some();
        if taken || !self.rules.is_passable(tile) {
            return false;
        }
        let feature = tile.feature.map(|it| &self.rules.features[it]);
        if feature.is_some_and(|spec| spec.natural_wonder || spec.blocks_district) {
            return false;
        }
        // Deposits reserve their tile exactly as in `district_sites`; buried
        // antiquity is destroyed by construction, not reserved.
        let deposit = tile.resource.map(|it| &self.rules.resources[it]);
        deposit.is_none_or(|spec| matches!(spec.class.as_str(), "bonus" | "artifact"))
    }
}

/// Best site first: adjacency total, then position for determinism.
fn rank(mut sites: Vec<SiteForecast>) -> Vec<SiteForecast> {
    sites.sort_by_shared(|a, b| {
        b.yields
            .total()
            .partial_cmp(&a.yields.total())
            .unwrap()
            .then(a.pos.cmp(&b.pos))
    });
    sites
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flattened_game() -> (Game, u32, Pos) {
        let mut game = Game::new_full(2, 28, 18, 91_779, 200, 0, false);
        let capital = found_capital(&mut game, 0);
        let center = game.cities[&capital].pos;
        (game, capital, center)
    }

    fn found_capital(game: &mut Game, pid: usize) -> u32 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("seat starts with a settler");
        let city = game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
        city
    }

    fn flatten(game: &mut Game, positions: &[Pos]) {
        for position in positions {
            let Some(tile) = game.map.tiles.get_mut(position) else {
                continue;
            };
            tile.terrain = crate::name!("plains");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
            tile.district = None;
            tile.wonder = None;
        }
    }

    /// Every adjacency key any district ships must be one the engine counts —
    /// a typo'd key would otherwise score zero forever and no live path would
    /// ever notice.
    #[test]
    fn every_shipped_adjacency_key_is_recognised() {
        let (game, _, _) = flattened_game();
        for (district, spec) in &game.rules.districts {
            for key in spec.adjacency.keys() {
                assert_ne!(
                    AdjacencyTables::get(&game.rules)
                        .kinds
                        .counted_by(key, spec.adjacency_to_originals),
                    Kinds::NONE,
                    "{district} adjacency key {key} is neither a counted kind nor a district"
                );
            }
        }
    }

    /// A settlement scan shares one `PlotAdjacencies` table across all the
    /// centers it prices. Every center must read exactly what it reads with
    /// a table of its own, so the table may only ever answer for plots that
    /// no center reaches. Centers ring a real capital with a district beside
    /// it, so the `city_center`, `district` and family keys all count.
    #[test]
    fn a_shared_plot_table_prices_every_center_as_its_own_table_does() {
        let (mut game, _, capital) = flattened_game();
        let campus = game
            .wdisk(capital, 2)
            .into_iter()
            .find(|position| {
                game.wdist(capital, *position) == 2 && game.map.get(*position).is_some()
            })
            .expect("a plot two from the capital");
        game.map.tiles.get_mut(&campus).unwrap().district = Some(crate::name!("campus"));
        let bits = |yields: Yields| {
            [
                yields.food,
                yields.production,
                yields.gold,
                yields.science,
                yields.culture,
                yields.faith,
            ]
            .map(f64::to_bits)
        };
        let mut shared = PlotAdjacencies::default();
        let mut paying = 0;
        for center in game.wdisk(capital, 6) {
            let positions = game.wdisk(center, 2);
            let alone = game.settlement_adjacency_summary_from_positions(
                0,
                center,
                &positions,
                &mut PlotAdjacencies::default(),
            );
            let sharing = game.settlement_adjacency_summary_from_positions(
                0,
                center,
                &positions,
                &mut shared,
            );
            assert_eq!(bits(sharing), bits(alone), "center {center:?}");
            paying += usize::from(alone.total() > 0.0);
        }
        assert!(
            paying > 0,
            "no center paid any adjacency; the test reads nothing"
        );
        assert!(!shared.is_empty(), "the scan shared no plot");
    }

    /// The calculator covers every buildable district for the seat's civ and
    /// its ledgers add up to the yields it forecasts.
    #[test]
    fn calculator_covers_every_buildable_district_and_ledgers_add_up() {
        let (game, capital, _) = flattened_game();
        let owner = game.cities[&capital].owner;
        let forecasts = game.district_adjacency_calculator(capital);
        let expected = game.plannable_districts(owner, false);
        assert_eq!(
            forecasts.len(),
            expected.len(),
            "one forecast per plannable district"
        );
        for forecast in &forecasts {
            for site in &forecast.sites {
                let mut ledger = Yields::default();
                for source in &site.sources {
                    ledger.add(source.yields);
                }
                assert_eq!(
                    ledger, site.yields,
                    "{} at {:?}: ledger must add up to the forecast",
                    forecast.district, site.pos
                );
            }
        }
    }

    #[test]
    fn empty_adjacencies_disappear_but_fractional_sources_stay() {
        let mut game = Game::new_full(2, 28, 18, 91_779, 200, 0, false);
        let site = game
            .map
            .tiles
            .keys()
            .copied()
            .find(|pos| game.nbrs(*pos).len() == 6)
            .unwrap();
        let ring = game.nbrs(site);
        flatten(&mut game, &ring);
        assert!(game
            .district_adjacency_sources(crate::name!("campus"), site)
            .is_empty());
        for (pos, feature) in ring.into_iter().zip([
            "reef",
            "great_barrier_reef",
            "pamukkale",
            "geothermal_fissure",
            "jungle",
            "forest",
        ]) {
            game.map.tiles.get_mut(&pos).unwrap().feature = Some(Name::new(feature));
        }
        game.map.tiles.get_mut(&ring[5]).unwrap().resource = Some(crate::name!("iron"));

        let mut sources = Vec::new();
        let campus = game.district_adjacency(crate::name!("campus"), site, Some(&mut sources));
        assert_eq!(campus.science, 8.0);
        assert_eq!(sources.len(), 4);
        let rainforest = sources.iter().find(|s| s.source == "rainforest").unwrap();
        assert_eq!(rainforest.count, 1);
        assert_eq!(rainforest.raw.science, 0.5);
        assert_eq!(rainforest.yields.science, 0.0);
        assert_eq!(
            game.district_adjacency(crate::name!("holy_site"), site, None)
                .faith,
            5.0
        );
        assert_eq!(
            game.district_adjacency(crate::name!("industrial_zone"), site, None)
                .production,
            1.0
        );
    }

    #[test]
    fn gaul_can_earn_a_family_bonus_when_the_general_district_count_is_zero() {
        let (mut game, capital, center) = flattened_game();
        game.players[0].civ = "Gaul".to_string();
        let site = game
            .wdisk(center, 2)
            .into_iter()
            .find(|p| game.wdist(center, *p) == 2)
            .unwrap();
        let ring = game.nbrs(site);
        flatten(&mut game, &ring);
        game.map.tiles.get_mut(&site).unwrap().owner_city = Some(capital);
        game.map.tiles.get_mut(&ring[0]).unwrap().district = Some(crate::name!("government_plaza"));
        assert_eq!(game.surroundings(0, site).count(Kinds::DISTRICT), 0);
        let campus = crate::name!("campus");
        let mut sources = Vec::new();
        let paid = game.district_adjacency(campus, site, Some(&mut sources));
        assert_eq!(paid.science, 1.0);
        assert_eq!(sources[0].source, "government_plaza");
    }

    /// A foundation under construction already pays neighbouring plans: the
    /// calculator's whole point is seeing the cluster before it stands.
    #[test]
    fn foundations_count_toward_planned_neighbors() {
        let (mut game, _capital, center) = flattened_game();
        let site = game
            .nbrs(center)
            .into_iter()
            .find(|position| game.map.get(*position).is_some())
            .unwrap();
        let ring: Vec<Pos> = game.wdisk(site, 1);
        flatten(&mut game, &ring);
        let neighbor = game
            .nbrs(site)
            .into_iter()
            .find(|position| *position != center && game.map.get(*position).is_some())
            .unwrap();
        game.map
            .tiles
            .get_mut(&neighbor)
            .unwrap()
            .district_foundation = Some(crate::world::DistrictFoundation {
            district: crate::name!("campus"),
            cost: 0.0,
        });

        let live = game.district_adjacency_sources(crate::name!("holy_site"), site);
        assert!(
            !live
                .iter()
                .any(|source| source.source == "district" && source.count > 1),
            "live yields must not pay unfinished districts"
        );
        let assume = PlanAssumption {
            city_center: None,
            foundations: true,
        };
        let mut sources = Vec::new();
        game.district_adjacency_assuming(
            crate::name!("holy_site"),
            site,
            Some(&assume),
            Some(&mut sources),
        );
        let district_line = sources
            .iter()
            .find(|source| source.source == "district")
            .expect("the planned campus and the city center are neighbours");
        // City center plus the foundation: two planned district neighbours.
        assert_eq!(district_line.count, 2);
        assert_eq!(district_line.yields.faith, 1.0);
    }

    /// Settlement planning sees the city that is not there yet: a Harbor
    /// forecast beside the assumed center pays its `city_center` key, and a
    /// mountain ridge pays a Campus, with no city founded anywhere near.
    /// A deterministic patch of open ground away from both starting settlers.
    fn open_center(game: &Game) -> Pos {
        let mut land: Vec<Pos> = game.map.tiles.keys().copied().collect();
        land.sort();
        land.into_iter()
            .find(|pos| {
                game.map
                    .get(*pos)
                    .is_some_and(|tile| !game.rules.is_water(tile) && game.rules.is_passable(tile))
                    && game
                        .units
                        .values()
                        .all(|unit| game.wdist(unit.pos, *pos) > 4)
                    && game
                        .wdisk(*pos, 1)
                        .iter()
                        .all(|ring| game.map.get(*ring).is_some())
            })
            .expect("map has open ground")
    }

    #[test]
    fn settlement_potential_pays_the_assumed_center_and_terrain() {
        let mut game = Game::new_full(2, 28, 18, 91_779, 200, 0, false);
        let center = open_center(&game);
        let disk = game.wdisk(center, 2);
        flatten(&mut game, &disk);
        let plot = game
            .nbrs(center)
            .into_iter()
            .find(|pos| game.map.get(*pos).is_some())
            .unwrap();
        for pos in game.nbrs(plot) {
            if pos != center && game.map.get(pos).is_some() {
                game.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("mountain");
            }
        }

        let forecasts = game.settlement_adjacency_potential(0, center, 2);
        let campus = forecasts
            .iter()
            .find(|forecast| forecast.family == crate::name!("campus"))
            .expect("campus is plannable for every stock civ");
        let best = campus.sites.first().expect("open plots exist");
        assert_eq!(best.pos, plot, "the ridge plot is the best campus site");
        // Four mountains (six neighbours minus the center and the off-map or
        // flattened remainder — at least the ring we raised) plus the
        // assumed center as half a district point.
        assert!(
            best.yields.science >= 4.0,
            "a mountain ring is a real campus: got {}",
            best.yields.science
        );
        assert!(
            best.sources
                .iter()
                .any(|source| source.source == "district"),
            "the assumed city center pays the district key"
        );
    }

    /// The settlement path only proposes plots that could really hold the
    /// district: water districts on coast, land districts on land, nothing
    /// on reserved deposits or natural wonders.
    #[test]
    fn settlement_plots_respect_physical_placement() {
        let game = Game::new_full(2, 28, 18, 91_779, 200, 0, false);
        let center = open_center(&game);
        for forecast in game.settlement_adjacency_potential(0, center, 2) {
            let spec = &game.rules.districts[forecast.district];
            for site in &forecast.sites {
                let tile = game
                    .map
                    .get(site.pos)
                    .expect("forecast sites are on the map");
                assert_eq!(
                    game.rules.is_water(tile),
                    spec.water,
                    "{} forecast at {:?} is in the wrong domain",
                    forecast.district,
                    site.pos
                );
                assert!(
                    tile.owner_city.is_none(),
                    "claimed ground is not settleable"
                );
            }
        }
    }

    /// The tables `PlotAdjacencies::with_scratch_for` keeps must match fresh per-center
    /// evaluation bit-for-bit across repeated scans, incremental tile writes,
    /// and city additions.
    #[test]
    fn persistent_scratch_matches_fresh_across_tile_and_city_mutations() {
        let (mut game, _, capital) = flattened_game();
        let bits = |yields: Yields| {
            [
                yields.food,
                yields.production,
                yields.gold,
                yields.science,
                yields.culture,
                yields.faith,
            ]
            .map(f64::to_bits)
        };
        let centers = game.wdisk(capital, 5);
        // Prime the persistent TLS cache and verify initial scan.
        PlotAdjacencies::with_scratch_for(&game, 0, |plots| {
            for &center in &centers {
                let positions = game.wdisk(center, 2);
                let alone = game.settlement_adjacency_summary_from_positions(
                    0,
                    center,
                    &positions,
                    &mut PlotAdjacencies::default(),
                );
                let cached =
                    game.settlement_adjacency_summary_from_positions(0, center, &positions, plots);
                assert_eq!(bits(cached), bits(alone), "initial center {center:?}");
            }
        });
        // Second scan on unchanged board (full hit path).
        PlotAdjacencies::with_scratch_for(&game, 0, |plots| {
            for &center in &centers {
                let positions = game.wdisk(center, 2);
                let alone = game.settlement_adjacency_summary_from_positions(
                    0,
                    center,
                    &positions,
                    &mut PlotAdjacencies::default(),
                );
                let cached =
                    game.settlement_adjacency_summary_from_positions(0, center, &positions, plots);
                assert_eq!(bits(cached), bits(alone), "repeat center {center:?}");
            }
        });
        // Mutate a tile (add mountain + campus) and verify incremental invalidation.
        let mut_pos = centers
            .iter()
            .copied()
            .find(|&p| game.wdist(capital, p) == 2 && game.map.get(p).is_some())
            .unwrap();
        game.map.tiles.get_mut(&mut_pos).unwrap().district = Some(crate::name!("campus"));
        if let Some(nb) = game
            .nbrs(mut_pos)
            .into_iter()
            .find(|&p| p != capital && game.map.get(p).is_some())
        {
            game.map.tiles.get_mut(&nb).unwrap().terrain = crate::name!("mountain");
        }
        PlotAdjacencies::with_scratch_for(&game, 0, |plots| {
            for &center in &centers {
                let positions = game.wdisk(center, 2);
                let alone = game.settlement_adjacency_summary_from_positions(
                    0,
                    center,
                    &positions,
                    &mut PlotAdjacencies::default(),
                );
                let cached =
                    game.settlement_adjacency_summary_from_positions(0, center, &positions, plots);
                assert_eq!(bits(cached), bits(alone), "after tile edit {center:?}");
            }
        });
        // Found a new city and verify city_sig invalidation.
        if let Some(spot) = centers.iter().copied().find(|&p| {
            game.wdist(capital, p) >= 4
                && game
                    .map
                    .get(p)
                    .is_some_and(|t| !game.rules.is_water(t) && game.rules.is_passable(t))
        }) {
            game.found_city_for(0, spot, None);
            PlotAdjacencies::with_scratch_for(&game, 0, |plots| {
                for &center in &centers {
                    let positions = game.wdisk(center, 2);
                    let alone = game.settlement_adjacency_summary_from_positions(
                        0,
                        center,
                        &positions,
                        &mut PlotAdjacencies::default(),
                    );
                    let cached = game
                        .settlement_adjacency_summary_from_positions(0, center, &positions, plots);
                    assert_eq!(bits(cached), bits(alone), "after city found {center:?}");
                }
            });
        }
    }
}
