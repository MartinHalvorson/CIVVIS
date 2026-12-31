//! Industrial Zones, Aqueducts and Dams on plots where they pay each other.
//!
//! An Industrial Zone earns 2 points from every Aqueduct and Dam beside it. A seat that
//! names itself [`Game::zone_layout_for`] has its orders for these three moved, as it plans
//! them, to the city's plot that earns most by that: the plan logs the plot it moved to, and
//! the game sees no other. `ai/advanced/production_first/zone_layout.rs` has the rule and
//! what it won.

use crate::game::{Action, Game, Item};
use crate::name::Name;
use crate::Pos;

impl Game {
    /// `action` on the better plot, for the seat that lays its zones out. `None` leaves it.
    pub(crate) fn on_the_better_plot(&self, pid: usize, action: &Action) -> Option<Action> {
        if self.zone_layout_for != Some(pid) {
            return None;
        }
        let Action::Produce { city, item } = action else {
            return None;
        };
        if self.cities.get(city)?.owner != pid {
            return None;
        }
        let better = self.better_zone_plot(pid, *city, item)?;
        let both = self.can_produce(pid, *city, item) && self.can_produce(pid, *city, &better);
        both.then_some(Action::Produce {
            city: *city,
            item: better,
        })
    }

    /// Whether the ground of `plot` takes an Aqueduct of the city on `center`, or
    /// a Dam, as `district_sites` asks it. `plot_fits_placement` never says yes to either.
    pub(crate) fn takes_a_zone_support(&self, plot: Pos, center: Option<Pos>) -> bool {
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

    /// The plots beside `at` where a city of `pid` could still build an Aqueduct,
    /// one a city, or a Dam. An Industrial Zone at `at` would earn 2 points from each.
    pub(crate) fn zone_supports_beside(&self, pid: usize, at: Pos) -> usize {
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
                    && self.takes_a_zone_support(plot, Some(city.pos))
            });
            if let Some(cid) = host {
                served.push(cid);
                continue;
            }
            let owner = tile.owner_city.and_then(|cid| self.cities.get(&cid));
            if owner.is_some_and(|city| city.owner == pid) && self.takes_a_zone_support(plot, None)
            {
                dams += 1;
            }
        }
        served.len() + dams
    }

    /// The Production a turn an Aqueduct or a Dam of `pid` at `at` adds to the
    /// Industrial Zones beside it. The card that doubles their adjacency is held by four of
    /// five seats from Guilds on and is counted before; a coal plant pays the points again. A
    /// city without a zone that could found one beside it counts for half, once.
    pub(crate) fn zone_support_production(&self, pid: usize, at: Pos) -> f64 {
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

    /// The same build on a better plot of the city: an
    /// Industrial Zone where the most Aqueducts and Dams stand or could still stand beside
    /// it, and an Aqueduct or a Dam where it serves the most zones. `None` where it stands
    /// best already.
    pub(crate) fn better_zone_plot(&self, pid: usize, cid: u32, item: &Item) -> Option<Item> {
        let Item::District { district, pos } = item else {
            return None;
        };
        if self.map.get(*pos)?.district_foundation.is_some() {
            return None;
        }
        let family = self.district_family(*district);
        let zone = family == crate::name!("industrial_zone");
        if !zone && family != crate::name!("aqueduct") && family != crate::name!("dam") {
            return None;
        }
        let worth = |at: Pos| -> f64 {
            if !zone {
                return self.zone_support_production(pid, at);
            }
            let Some(mut bare) = self.map.get(at).copied() else {
                return 0.0;
            };
            bare.district = None;
            let supports = self.zone_supports_beside(pid, at).min(3);
            self.points_before_cards(*district, at, pid, &bare) + 2.0 * supports as f64
        };
        let mut best = (worth(*pos), *pos);
        for at in self.district_sites(cid, *district) {
            let paid = worth(at);
            if paid > best.0 + 1e-9 {
                best = (paid, at);
            }
        }
        (best.1 != *pos).then_some(Item::District {
            district: *district,
            pos: best.1,
        })
    }
}
