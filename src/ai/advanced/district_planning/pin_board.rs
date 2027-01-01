//! The board a cluster of cities plans its districts on, and what has been
//! worked out about it.
//!
//! A cluster asks for the worth of the same district on the same plot again
//! and again: once in every round of a city's plan, in both passes, and twice
//! for each support or neighbour. Between two of those questions the board
//! differs by a few pins only, and a district's worth reads its own plot and the
//! plots around it. So a worth is kept under what is pinned on those seven
//! plots, and the plots a city could build on are read once, without any pin.
//!
//! [`PinBoard::plainly`] answers everything from the pinned board itself, which
//! is what the tests compare with.

use super::{AdvancedAi, CityOriginContext, GrandStrategy, SavedPlanTile, PLAN_CLUSTER_MAX_DIST};
use crate::fast_map::FastMap;
use crate::game::Game;
use crate::name::Name;
use crate::Pos;

/// What is pinned on a plot and on the plots around it, a byte for each.
type Around = [u32; 2];

/// A district to be stood on a plot for the length of one question.
#[derive(Clone, Copy)]
pub(super) struct Trial {
    pub(super) city: u32,
    pub(super) district: Name,
    pub(super) pos: Pos,
}

/// A district that a city of the cluster has reserved.
struct Pin {
    city: u32,
    family: Name,
    pos: Pos,
    /// The plot was nobody's.
    bought: bool,
    /// It can open or close another plot to an Aqueduct, a Dam or a Canal.
    moves_water: bool,
    saved: SavedPlanTile,
}

/// A plot where a city could build one of its districts.
#[derive(Clone)]
pub(super) struct Plot {
    pub(super) pos: Pos,
    pub(super) price: Option<f64>,
    /// What no pin changes about it, once asked: what the tile under it would be
    /// missed for, and its pull towards the cities around.
    pub(super) fixed: Option<(f64, f64)>,
    /// A district stands or is begun beside it, whoever's it is.
    beside_district: bool,
    index: usize,
}

/// Where a city could build one district, before anything is pinned.
struct Ground {
    district: Name,
    /// The city could take one at all.
    open: bool,
    /// Another city's pin can close it: the empire may have a few only.
    shared: bool,
    /// Its rules read the plots around it, where a pin may stand.
    reads_around: bool,
    /// The city's own plots, and those it could buy.
    plots: [Option<Vec<Plot>>; 2],
}

/// A city of the cluster with what its plans have read of the board so far.
pub(super) struct ClusterCity {
    pub(super) id: u32,
    pub(super) center: Pos,
    pub(super) ctx: CityOriginContext,
    /// The centres of the cluster's other cities near enough to touch.
    pub(super) siblings: Vec<Pos>,
    grounds: Vec<Ground>,
    for_sale: Option<Vec<(Pos, f64)>>,
    zones: Option<Vec<(Pos, bool)>>,
}

impl ClusterCity {
    pub(super) fn new(g: &Game, id: u32, ctx: CityOriginContext, siblings: Vec<Pos>) -> Self {
        Self {
            id,
            center: g.cities[&id].pos,
            ctx,
            siblings,
            grounds: Vec::new(),
            for_sale: None,
            zones: None,
        }
    }
}

pub(super) struct PinBoard<'a> {
    ai: &'a AdvancedAi,
    g: &'a Game,
    pid: usize,
    lane: GrandStrategy,
    plainly: bool,
    /// `g` with the pins on it, from the first pin on.
    pinned: Option<Game>,
    pins: Vec<Pin>,
    /// By tile index, one more than the place in `kinds` of what is pinned there.
    on_tile: Vec<u8>,
    kinds: Vec<(Name, u32)>,
    worth: FastMap<(u32, Name, Around), f64>,
}

impl<'a> PinBoard<'a> {
    pub(super) fn new(
        ai: &'a AdvancedAi,
        g: &'a Game,
        pid: usize,
        lane: GrandStrategy,
        plainly: bool,
    ) -> Self {
        Self {
            ai,
            g,
            pid,
            lane,
            plainly,
            pinned: None,
            pins: Vec::new(),
            on_tile: vec![0; g.map.tiles.len()],
            kinds: Vec::new(),
            worth: FastMap::default(),
        }
    }

    pub(super) fn board(&self) -> &Game {
        self.pinned.as_ref().unwrap_or(self.g)
    }

    /// The byte for `district` of `city`, if a byte can still tell them apart.
    fn kind(&mut self, district: Name, city: u32) -> Option<u8> {
        let known = self.kinds.iter().position(|kind| *kind == (district, city));
        let at = known.unwrap_or_else(|| {
            self.kinds.push((district, city));
            self.kinds.len() - 1
        });
        u8::try_from(at + 1).ok()
    }

    fn around(&self, index: usize) -> Around {
        let mut around = [u32::from(self.on_tile[index]), 0];
        let ring = self.g.map.neighbor_indices(index);
        for (side, &tile) in ring.as_slice().iter().enumerate() {
            around[side / 3] |= u32::from(self.on_tile[tile as usize]) << (8 * (side % 3 + 1));
        }
        around
    }

    /// Whether a district stands, is begun or is pinned beside `plot`, or on it.
    pub(super) fn has_company(&self, plot: &Plot) -> bool {
        self.plainly || plot.beside_district || self.around(plot.index) != [0, 0]
    }

    /// What `district` at `pos` would yield in the lane's eyes, with every pin
    /// counted as the district it will become.
    pub(super) fn worth(&mut self, district: Name, pos: Pos) -> f64 {
        self.worth_with(district, pos, None)
    }

    /// How much `trial` would add to `district` at `pos`, never less than nothing.
    pub(super) fn gain(&mut self, district: Name, pos: Pos, trial: Trial) -> f64 {
        let before = self.worth_with(district, pos, None);
        (self.worth_with(district, pos, Some(trial)) - before).max(0.0)
    }

    fn worth_with(&mut self, district: Name, pos: Pos, trial: Option<Trial>) -> f64 {
        let Some(index) = self.g.map.tiles.index_of(pos).filter(|_| !self.plainly) else {
            return self.worth_afresh(district, pos, trial);
        };
        let around = match trial {
            None => self.around(index),
            Some(trial) => {
                let under = self.g.map.tiles.index_of(trial.pos);
                let kind = self.kind(trial.district, trial.city);
                let (Some(under), Some(kind)) = (under, kind) else {
                    return self.worth_afresh(district, pos, Some(trial));
                };
                let was = std::mem::replace(&mut self.on_tile[under], kind);
                let around = self.around(index);
                self.on_tile[under] = was;
                around
            }
        };
        let key = (index as u32, district, around);
        if let Some(worth) = self.worth.get(&key) {
            return *worth;
        }
        let worth = self.worth_afresh(district, pos, trial);
        self.worth.insert(key, worth);
        worth
    }

    fn worth_afresh(&mut self, district: Name, pos: Pos, trial: Option<Trial>) -> f64 {
        let (ai, pid, lane) = (self.ai, self.pid, self.lane);
        let value = |g: &Game| {
            ai.yield_value(
                AdvancedAi::projected_district_yields(g, district, pos),
                lane,
            )
        };
        let Some(Trial {
            city,
            district,
            pos,
        }) = trial
        else {
            return value(self.board());
        };
        let board = (self.pinned).get_or_insert_with(|| self.g.speculative_clone());
        let saved = AdvancedAi::reserve_plan_foundation_saved(board, pid, city, pos, district);
        let worth = value(board);
        AdvancedAi::restore_plan_foundations(board, city, vec![saved]);
        worth
    }

    /// Reserves `pos` for `city`'s `district`.
    pub(super) fn pin(&mut self, city: u32, district: Name, pos: Pos) {
        match (self.g.map.tiles.index_of(pos), self.kind(district, city)) {
            (Some(index), Some(kind)) => self.on_tile[index] = kind,
            _ => self.plainly = true,
        }
        let family = self.g.district_family(district);
        let tile = &self.g.map.tiles[&pos];
        // A district clears the feature under it. One that no district may stand
        // on is a Floodplain, which joins a river's, or an Oasis, which feeds
        // an Aqueduct.
        let clears = tile.feature.is_some_and(|feature| {
            (self.g.rules.features.get(feature)).is_none_or(|feature| feature.blocks_district)
        });
        let board = (self.pinned).get_or_insert_with(|| self.g.speculative_clone());
        self.pins.push(Pin {
            city,
            family,
            pos,
            bought: tile.owner_city.is_none(),
            moves_water: clears || matches!(family.as_str(), "dam" | "canal"),
            saved: AdvancedAi::reserve_plan_foundation_saved(board, self.pid, city, pos, district),
        });
    }

    /// Takes every pin of `city` off the board again.
    pub(super) fn unpin(&mut self, city: u32) {
        let (own, others) = (self.pins.drain(..)).partition(|pin| pin.city == city);
        self.pins = others;
        let own: Vec<Pin> = own;
        for pin in &own {
            if let Some(index) = self.g.map.tiles.index_of(pin.pos) {
                self.on_tile[index] = 0;
            }
        }
        if let Some(board) = self.pinned.as_mut() {
            let saved = own.into_iter().map(|pin| pin.saved).collect();
            AdvancedAi::restore_plan_foundations(board, city, saved);
        }
    }

    fn ground<'c>(&self, city: &'c mut ClusterCity, district: Name) -> &'c mut Ground {
        let known = (city.grounds.iter()).position(|ground| ground.district == district);
        let at = known.unwrap_or_else(|| {
            let g = self.g;
            let spec = g.rules.districts.get(district);
            city.grounds.push(Ground {
                district,
                open: g.city_accepts_new_district_site(&g.cities[&city.id], district),
                shared: spec.is_none_or(|spec| spec.max_per_empire.is_some()),
                reads_around: matches!(
                    g.district_family(district).as_str(),
                    "aqueduct" | "dam" | "canal"
                ),
                plots: [None, None],
            });
            city.grounds.len() - 1
        });
        &mut city.grounds[at]
    }

    /// Whether `city` can take `district` beside what is pinned already. A pin
    /// never opens what was closed.
    fn is_open(&self, city: &mut ClusterCity, district: Name) -> bool {
        let id = city.id;
        let ground = self.ground(city, district);
        let as_before = |pin: &Pin| !ground.shared && pin.city != id;
        if !self.plainly && (!ground.open || self.pins.iter().all(as_before)) {
            return ground.open;
        }
        let board = self.board();
        board.city_accepts_new_district_site(&board.cities[&id], district)
    }

    fn plot(&self, pos: Pos, price: Option<f64>) -> Plot {
        let index = (self.g.map.tiles.index_of(pos)).expect("a district's plot is on the map");
        let tiles = self.g.map.tiles.values().as_slice();
        let ring = self.g.map.neighbor_indices(index);
        Plot {
            pos,
            price,
            fixed: None,
            beside_district: ring.as_slice().iter().any(|&tile| {
                let tile = &tiles[tile as usize];
                tile.district.is_some() || tile.district_foundation.is_some()
            }),
            index,
        }
    }

    fn owned_plots(&self, board: &Game, city: u32, district: Name) -> Vec<Plot> {
        let sites = board.district_sites(city, district).into_iter();
        sites
            .filter(|pos| board.map.tiles[pos].district_foundation.is_none())
            .map(|pos| self.plot(pos, None))
            .collect()
    }

    fn plots_for_sale(&self, board: &Game, city: &ClusterCity) -> Vec<(Pos, f64)> {
        let near = board.wdisk(city.center, 3).into_iter();
        near.filter_map(|pos| Some((pos, board.plot_purchase_cost(self.pid, city.id, pos)?)))
            .collect()
    }

    /// The plots on `sale` where `district` would fit `city`.
    fn plots_that_fit(
        &self,
        board: &Game,
        city: &ClusterCity,
        sale: &[(Pos, f64)],
        district: Name,
    ) -> Vec<Plot> {
        let fits = |pos| board.plot_fits_placement(self.pid, district, pos, city.center);
        (sale.iter().filter(|(pos, _)| fits(*pos)))
            .map(|&(pos, price)| self.plot(pos, Some(price)))
            .collect()
    }

    /// What `city` has for `district` with nothing pinned: its own plots, or
    /// those it could buy.
    fn survey<'c>(
        &self,
        city: &'c mut ClusterCity,
        district: Name,
        to_buy: bool,
    ) -> &'c mut Option<Vec<Plot>> {
        let side = usize::from(to_buy);
        if self.ground(city, district).plots[side].is_none() {
            let plots = if to_buy {
                let sale = city.for_sale.take();
                let sale = sale.unwrap_or_else(|| self.plots_for_sale(self.g, city));
                let plots = self.plots_that_fit(self.g, city, &sale, district);
                city.for_sale = Some(sale);
                plots
            } else {
                self.owned_plots(self.g, city.id, district)
            };
            self.ground(city, district).plots[side] = Some(plots);
        }
        &mut self.ground(city, district).plots[side]
    }

    /// Whether `city` may find a plot for `district`, whatever gets pinned. A pin
    /// takes ground and opens none, except that one on a Floodplain can part a
    /// river's from a Dam that had taken it.
    pub(super) fn may_build(&self, city: &mut ClusterCity, district: Name, buying: bool) -> bool {
        if !self.ground(city, district).open {
            return false;
        }
        let mut found = |to_buy| {
            let plots = self.survey(city, district, to_buy).as_ref();
            plots.is_some_and(|plots| !plots.is_empty())
        };
        if found(false) || (buying && found(true)) {
            return true;
        }
        let g = self.g;
        let floods = |pos: &Pos| g.map.tiles[pos].is_floodplain();
        g.district_family(district) == crate::name!("dam")
            && g.cities[&city.id].owned_tiles.iter().any(floods)
    }

    /// Calls `each` with every free plot where `city` could build `district`:
    /// its own, then, where `buying`, those it could buy. What it writes on a plot
    /// stays for the next time.
    pub(super) fn for_each_plot(
        &mut self,
        city: &mut ClusterCity,
        district: Name,
        buying: bool,
        mut each: impl FnMut(&mut Self, &mut ClusterCity, &mut Plot),
    ) {
        if !self.is_open(city, district) {
            return;
        }
        let sides: &[bool] = if buying { &[false, true] } else { &[false] };
        for &to_buy in sides {
            let moved = if to_buy {
                // A plot bought for this city brings those beside it within reach.
                (self.pins.iter()).any(|pin| pin.bought && pin.city == city.id)
            } else {
                self.ground(city, district).reads_around
                    && self.pins.iter().any(|pin| pin.moves_water)
            };
            if self.plainly || moved {
                let board = self.board();
                let plots = if to_buy {
                    let sale = self.plots_for_sale(board, city);
                    self.plots_that_fit(board, city, &sale, district)
                } else {
                    self.owned_plots(board, city.id, district)
                };
                for mut plot in plots {
                    each(self, city, &mut plot);
                }
                continue;
            }
            let mut plots = (self.survey(city, district, to_buy).take()).unwrap_or_default();
            for plot in &mut plots {
                if self.on_tile[plot.index] == 0 {
                    each(self, city, plot);
                }
            }
            self.ground(city, district).plots[usize::from(to_buy)] = Some(plots);
        }
    }

    /// Every Industrial Zone a support of `city` could pay, in the order of the
    /// plots, and whether it is another city's: what stands or is begun, what is
    /// pinned, and where `city` could still build its own `variant`. Nearby
    /// friendly cities' Zones earn in full across the border.
    pub(super) fn zones(&mut self, city: &mut ClusterCity, variant: Name) -> Vec<(Pos, bool)> {
        let mut zones = if self.plainly {
            self.standing_zones(self.board(), city)
        } else {
            let standing = (city.zones.take()).unwrap_or_else(|| self.standing_zones(self.g, city));
            let mut zones = standing.clone();
            city.zones = Some(standing);
            zones.extend(self.pins.iter().filter_map(|pin| {
                let near = || {
                    self.g.wdist(city.center, self.g.cities[&pin.city].pos) <= PLAN_CLUSTER_MAX_DIST
                };
                (pin.family == crate::name!("industrial_zone") && near())
                    .then_some((pin.pos, pin.city != city.id))
            }));
            zones
        };
        self.for_each_plot(city, variant, true, |_, _, plot| {
            zones.push((plot.pos, false));
        });
        zones.sort_unstable();
        // Of one plot named twice, the city's own Zone comes first.
        zones.dedup_by_key(|(pos, _)| *pos);
        zones
    }

    fn standing_zones(&self, board: &Game, city: &ClusterCity) -> Vec<(Pos, bool)> {
        let is_zone = |district| board.district_family(district) == crate::name!("industrial_zone");
        let mut zones = Vec::new();
        for (&id, other) in &board.cities {
            if other.owner != self.pid
                || board.wdist(city.center, other.pos) > PLAN_CLUSTER_MAX_DIST
            {
                continue;
            }
            let standing = other.districts.iter().filter(|(it, _)| is_zone(**it));
            zones.extend(standing.map(|(_, pos)| (*pos, id != city.id)));
            let begun = other.owned_tiles.iter().filter(|pos| {
                let foundation = board.map.tiles[*pos].district_foundation.as_ref();
                foundation.is_some_and(|foundation| is_zone(foundation.district))
            });
            zones.extend(begun.map(|pos| (*pos, id != city.id)));
        }
        zones
    }
}
