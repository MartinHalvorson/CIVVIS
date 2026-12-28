//! What the districts around a city that does not exist yet would earn: the
//! figure `AdvancedAi::settle_value` asks for at every place a settler could go.

use super::earned::Earned;
use super::leaders::LeaderAdjacency;
use super::surroundings::{Kinds, Look, Surroundings};
use super::tables::AdjacencyTables;
use super::PlanAssumption;
use crate::game::city::DistrictPlacement;
use crate::game::Game;
use crate::name::Name;
use crate::rules::{DistrictSpec, Yields};
use crate::small_list::SmallList;
use crate::world::Tile;
use crate::Pos;
use std::cell::RefCell;
use std::cmp::Reverse;

/// What a district asks of the plot it is to stand on, as far as a settler can
/// see it.
#[derive(Clone, Copy)]
pub(super) struct Footing {
    placement: DistrictPlacement,
    on_water: bool,
    /// Nine Dragon River Delta: Vietnam builds its land specialty districts on
    /// Rainforest, Marsh and Woods alone.
    among_plants: bool,
}

impl Footing {
    fn of(spec: &DistrictSpec, civ: &str) -> Self {
        Self {
            placement: DistrictPlacement::parse(&spec.placement),
            on_water: spec.water,
            among_plants: civ == "Vietnam" && spec.is_land_specialty(),
        }
    }

    /// Whether `plot`, of that `ground`, will do. Aqueducts, Dams and Canals
    /// have no adjacency of their own, so nobody asks for them, and the
    /// hydrology they need is nothing a settler can see.
    #[inline]
    fn takes(
        self,
        plot: &Tile,
        ground: Kinds,
        beside_center: bool,
        around: impl FnOnce() -> Surroundings,
    ) -> bool {
        let water = !ground.has(Kinds::LAND);
        let wooded = ground.has(Kinds::FOREST | Kinds::JUNGLE);
        let planted = wooded || ground.has(Kinds::MARSH);
        if self.among_plants && !planted {
            return false;
        }
        match self.placement {
            DistrictPlacement::CoastOrWaterPark => {
                water
                    && ground.has(Kinds::COAST)
                    && plot.feature != Some(crate::name!("reef"))
                    && around().has(Kinds::LAND)
            }
            DistrictPlacement::FlatLand => !water && !plot.hills,
            DistrictPlacement::Hills => !water && plot.hills,
            DistrictPlacement::HillsAdjacentCity => !water && plot.hills && beside_center,
            DistrictPlacement::NotAdjacentCity => {
                !water && !beside_center && !around().has(Kinds::CITY)
            }
            DistrictPlacement::Forest => !water && wooded,
            DistrictPlacement::VietnamFeature => !water && planted,
            DistrictPlacement::Aqueduct | DistrictPlacement::Dam | DistrictPlacement::Canal => {
                false
            }
            DistrictPlacement::Land => !water && !self.on_water,
            DistrictPlacement::Other => water == self.on_water,
        }
    }
}

/// A district that a civilization can ever build.
#[derive(Clone, Copy)]
struct Plannable {
    name: Name,
    footing: Footing,
    leader: Option<LeaderAdjacency>,
    exclude_river: bool,
}

/// Where the prices of a plot are in [`PlotAdjacencies::prices`].
#[derive(Clone, Copy, Default)]
struct Priced {
    /// The [`PlotAdjacencies::round`] they were worked out in.
    round: u32,
    start: u32,
    len: u32,
}

/// What a district would earn on one plot, if it earns anything.
#[derive(Clone, Copy)]
struct Price {
    /// Its place in [`PlotAdjacencies::districts`].
    district: u16,
    total: f64,
    yields: Yields,
}

/// What a player's districts would earn on every plot one settlement scan has
/// asked about, kept for the next centres and the next turns. See
/// [`Game::settlement_adjacency_summary_from_positions`].
#[derive(Default)]
pub(crate) struct PlotAdjacencies {
    /// The board the prices are for; none in a new table.
    board: Option<Board>,
    /// The board as last looked at, by the cheapest test that tells.
    checked: Option<[u64; 3]>,
    districts: Vec<Plannable>,
    /// For each plot, its prices away from a city's centre and beside one.
    plots: Vec<[Priced; 2]>,
    prices: Vec<Price>,
    /// The number of times all prices were thrown away; never 0 in use.
    round: u32,
    /// For each district, the best price around the centre in question.
    best: Vec<Option<u32>>,
}

/// All that the price of a plot depends on.
struct Board {
    pid: usize,
    civ: String,
    /// Lithuanian Union and BBG Japan change prices within a civilization.
    leader_bonus: bool,
    rules: u64,
    /// [`crate::world::TileGrid::state_id`]
    tiles: u64,
    cities: u64,
    /// [`Game::deposits_in_sight`]
    deposits: u64,
}

impl Board {
    fn cities_of(game: &Game) -> u64 {
        game.cities.location_stamp() ^ (game.cities.len() as u64).rotate_left(17)
    }

    fn is_for(&self, game: &Game, pid: usize) -> bool {
        self.pid == pid
            && self.rules == game.rules.id()
            && self.civ == *game.players[pid].civ
            && self.leader_bonus == LeaderAdjacency::leader_bonus(game, pid)
    }
}

impl PlotAdjacencies {
    /// Run `f` with the table this thread kept for `pid`, or a new one. A few
    /// are kept, so that players who take turns do not empty each other's.
    pub(crate) fn with_scratch_for<R>(
        game: &Game,
        pid: usize,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        const KEPT: usize = 8;
        thread_local! {
            /// The last one used first.
            static POOL: RefCell<Vec<PlotAdjacencies>> = const { RefCell::new(Vec::new()) };
        }
        POOL.with(|pool| {
            let Ok(mut pool) = pool.try_borrow_mut() else {
                return f(&mut Self::default());
            };
            let (tiles, cities) = (game.map.tiles.state_id(), Board::cities_of(game));
            let fitting = pool.iter().enumerate().filter_map(|(at, table)| {
                let board = table.board.as_ref().filter(|it| it.is_for(game, pid))?;
                Some((board.cities == cities, board.tiles == tiles, Reverse(at)))
            });
            let at = match fitting.max() {
                Some((_, _, Reverse(at))) => at,
                None => {
                    if pool.len() < KEPT {
                        pool.push(Self::default());
                    }
                    pool.len() - 1
                }
            };
            pool[..=at].rotate_right(1);
            pool[0].checked = None;
            f(&mut pool[0])
        })
    }

    /// Make ready for one more centre on `game`'s board.
    fn prepare(&mut self, game: &Game, pid: usize) {
        self.best.fill(None);
        let tiles = game.map.tiles.state_id();
        // Enough for the next centre of the same scan.
        let now = [game.rules.id(), tiles, game.cities.generation()];
        let same_seat = (self.board.as_ref()).is_some_and(|board| board.is_for(game, pid));
        if same_seat && self.checked == Some(now) {
            return;
        }
        self.checked = Some(now);
        if !same_seat {
            self.districts = game.plannable(pid);
            self.best = vec![None; self.districts.len()];
        }
        let (cities, deposits) = (Board::cities_of(game), game.deposits_in_sight(pid));
        let kept = (self.board.as_ref())
            .filter(|board| same_seat && board.cities == cities && board.deposits == deposits)
            .map(|board| board.tiles);
        if !kept.is_some_and(|tiles| self.forget_written_since(tiles, game)) {
            self.forget_all(game);
        }
        self.board = Some(Board {
            pid,
            civ: game.players[pid].civ.to_string(),
            leader_bonus: LeaderAdjacency::leader_bonus(game, pid),
            rules: game.rules.id(),
            tiles,
            cities,
            deposits,
        });
    }

    /// Forget the plots that a tile written since the `tiles` state can have
    /// changed. False if that is not known, or there are too many.
    fn forget_written_since(&mut self, tiles: u64, game: &Game) -> bool {
        let grid = &game.map.tiles;
        let Some(written) = grid.single_writes_since_state(tiles) else {
            return false;
        };
        if self.plots.len() != grid.len()
            || written.len() > 128
            || self.prices.len() > 16 * grid.len()
        {
            return false;
        }
        for index in written.iter().filter_map(|it| grid.index_of(it.2?)) {
            self.plots[index] = Default::default();
            for &near in game.map.neighbor_indices(index).as_slice() {
                self.plots[near as usize] = Default::default();
            }
        }
        true
    }

    fn forget_all(&mut self, game: &Game) {
        self.prices.clear();
        self.round = self.round.wrapping_add(1);
        if self.round == 0 || self.plots.len() != game.map.tiles.len() {
            self.plots.clear();
            self.plots.resize(game.map.tiles.len(), Default::default());
            self.round = 1;
        }
    }

    /// The prices of the plot at `index`, `beside` the centre that `look`
    /// plans or away from it.
    #[inline(never)]
    fn price(&mut self, look: &Look, index: usize, beside: bool) -> Priced {
        let game = look.game;
        let start = self.prices.len();
        let plot = &game.map.tiles.values().as_slice()[index];
        if game.tile_could_hold_a_district(plot) {
            let tables = AdjacencyTables::get(&game.rules);
            let around = look.around(plot, game.neighbors_at(index));
            let ground = look.kinds.ground(plot);
            for (at, district) in self.districts.iter().enumerate() {
                if !(district.footing).takes(plot, ground, beside, || around) {
                    continue;
                }
                let pay = &tables.districts[district.name];
                let mut earned = Earned::default();
                earned.rows(&pay.rows, &around, district.exclude_river);
                if let (Some(rule), Some(family)) = (district.leader, pay.family) {
                    earned.leader(rule, family, &around);
                }
                let total = earned.total.total();
                if total > 0.0 {
                    self.prices.push(Price {
                        district: at as u16,
                        total,
                        yields: earned.total,
                    });
                }
            }
        }
        Priced {
            round: self.round,
            start: start as u32,
            len: (self.prices.len() - start) as u32,
        }
    }

    /// Weigh a plot's prices against the best so far.
    #[inline]
    fn weigh(&mut self, plot: Priced) {
        let prices = &self.prices;
        for at in plot.start..plot.start + plot.len {
            let price = &prices[at as usize];
            let best = &mut self.best[usize::from(price.district)];
            if best.is_none_or(|best| price.total > prices[best as usize].total) {
                *best = Some(at);
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        let priced = |plot: &Priced| plot.round != 0 && plot.round == self.round;
        !self.plots.iter().flatten().any(priced)
    }
}

impl Game {
    /// The districts with an adjacency that `pid` can ever build, in ruleset
    /// order.
    fn plannable(&self, pid: usize) -> Vec<Plannable> {
        let civ = self.players[pid].civ.as_str();
        let tables = AdjacencyTables::get(&self.rules);
        let districts = self.plannable_districts(pid, true).into_iter();
        let plannable = districts.map(|name| {
            let family = tables.districts[name].family;
            Plannable {
                name,
                footing: Footing::of(&self.rules.districts[name], civ),
                leader: family.and_then(|family| LeaderAdjacency::of(self, pid, family)),
                exclude_river: LeaderAdjacency::excludes_river_gold(self, pid, family),
            }
        });
        plannable.collect()
    }

    /// Which of the resources a technology or civic reveals `pid` can see, a
    /// bit for each in ruleset order.
    pub(crate) fn deposits_in_sight(&self, pid: usize) -> u64 {
        let hidden = (self.rules.resources.iter())
            .filter(|(_, spec)| spec.tech.is_some() || spec.civic.is_some());
        hidden.enumerate().fold(0, |seen, (bit, (name, _))| {
            seen | (u64::from(self.resource_visible_to(pid, *name)) << (bit & 63))
        })
    }

    /// The settle-scoring digest: for each adjacency-bearing district family,
    /// the adjacency its best plot among `positions` would pay, summed into
    /// one figure.  No ledgers are allocated — this is the hot path under
    /// `AdvancedAi::settle_value`, which may sweep every land tile on the
    /// map.  A family whose best plot is negative (a hemmed-in Seowon)
    /// contributes nothing rather than a penalty: the planner simply would
    /// not build it there.
    ///
    /// `plots` carries what earlier centers of the same scan already priced.
    /// Pass an empty table for a single site.
    pub(crate) fn settlement_adjacency_summary_from_positions(
        &self,
        pid: usize,
        center: Pos,
        positions: &[Pos],
        plots: &mut PlotAdjacencies,
    ) -> Yields {
        let mut indexed = SmallList::<(Pos, usize), 37>::new((center, 0));
        for &pos in positions {
            if let Some(index) = self.map.tiles.index_of(pos) {
                indexed.push((pos, index));
            }
        }
        let center_index = self.map.tiles.index_of(center);
        self.settlement_adjacency_summary_from_indexed(pid, center, center_index, &indexed, plots)
    }

    /// [`Game::settlement_adjacency_summary_from_positions`], given each
    /// position's place in the grid.
    ///
    /// The center reaches a plot's adjacency only through a neighbour that is
    /// the center itself. A plot with no such neighbour is paid the same for
    /// every center, and a plot beside it for every center that nothing stands
    /// on, so each is priced once per scan.
    pub(crate) fn settlement_adjacency_summary_from_indexed(
        &self,
        pid: usize,
        center: Pos,
        center_index: Option<usize>,
        positions: &[(Pos, usize)],
        plots: &mut PlotAdjacencies,
    ) -> Yields {
        let Some(center_index) = center_index else {
            return Yields::default();
        };
        plots.prepare(self, pid);
        let plan = PlanAssumption {
            city_center: Some(center),
            foundations: true,
        };
        let look = Look::new(
            self,
            &AdjacencyTables::get(&self.rules).kinds,
            Some(pid),
            plan,
        );
        let site = &self.map.tiles.values().as_slice()[center_index];
        let bare = site.district.is_none()
            && site.district_foundation.is_none()
            && self.city_by_pos.get_index(center_index).is_none();
        let ring = self.map.neighbor_indices(center_index);
        for &(pos, index) in positions {
            if pos == center {
                continue;
            }
            let beside = ring.as_slice().contains(&(index as u32));
            let kept = plots.plots[index][usize::from(beside)];
            let shared = bare || !beside;
            let priced = if shared && kept.round == plots.round {
                kept
            } else {
                let priced = plots.price(&look, index, beside);
                if shared {
                    plots.plots[index][usize::from(beside)] = priced;
                }
                priced
            };
            plots.weigh(priced);
        }
        let mut summary = Yields::default();
        for &best in plots.best.iter().flatten() {
            summary.add(plots.prices[best as usize].yields);
        }
        summary
    }

    /// The placement-rule half, mirroring `district_sites` with the assumed
    /// `center` standing in for the city.
    pub(crate) fn plot_fits_placement(
        &self,
        pid: usize,
        district: Name,
        pos: Pos,
        center: Pos,
    ) -> bool {
        let Some(index) = self.map.tiles.index_of(pos) else {
            return false;
        };
        let plot = &self.map.tiles.values().as_slice()[index];
        let kinds = &AdjacencyTables::get(&self.rules).kinds;
        let look = Look::new(self, kinds, Some(pid), PlanAssumption::default());
        let footing = Footing::of(&self.rules.districts[district], &self.players[pid].civ);
        let beside_center = self.nbrs(pos).contains(&center);
        footing.takes(plot, kinds.ground(plot), beside_center, || {
            look.around(plot, self.neighbors_at(index))
        })
    }
}
