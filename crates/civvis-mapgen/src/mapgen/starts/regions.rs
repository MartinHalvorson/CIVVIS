//! How the game divides the land among the seats, and which plot of its part
//! each seat takes: `StartPositioner`, read in the installed game's own
//! library on 2026-12-25, and the script that calls it.
//!
//! Every plot of land has a fertility. Land is added up by continent and
//! landmass, seats go to whatever has the most of it for each seat, and what
//! holds more than one is cut across its longer side until every part holds
//! one. The richest parts get the majors. City-states are then dealt the same
//! parts over again, and the islands too poor for a major, by what is left
//! once ground near a major is written down.
//!
//! It is worked on the map's columns and rows, so it needs a world that has
//! them ([`Rows::is_a_grid`]).

use super::*;
use crate::shared_sort::SharedSort;

/// `GOLD_EQUIVALENT_OTHER_YIELDS`: what a point of any yield but Gold counts.
const YIELD_WORTH: f64 = 2.0;
/// `FRESH_WATER_FERTILITY`.
const FRESH_WATER: i32 = 2;
/// `RIVER_FERTILITY`.
const RIVER: i32 = 1;
/// `MOUNTAIN_ADJACENT_FERTILITY`, for each.
const MOUNTAIN_BESIDE: i32 = 1;
/// `NATURAL_WONDER_ADJACENT_FERTILITY`, once.
const WONDER_BESIDE: i32 = 1;
/// `LUXURY_RESOURCE_FERTILITY`. A bonus resource adds nothing of its own.
const LUXURY: i32 = 5;
/// `STRATEGIC_RESOURCE_FERTILITY_STARTING_ERA_ADDITIONAL`, for a strategic
/// resource that shows within [`STRATEGIC_ERAS`] of the era the game opens in.
/// Any other adds nothing.
const STRATEGIC: i32 = 5;
/// `STRATEGIC_RESOURCE_FERTILITY_STARTING_ERA_RANGE`.
const STRATEGIC_ERAS: usize = 1;
/// `TUNDRA_FERTILITY_MODIFIER`.
const TUNDRA: i32 = -5;
/// How near an edge two parts were cut apart at no major starts: a third of
/// `START_DISTANCE_MAJOR_CIVILIZATION`.
const EDGE: i32 = START_DISTANCE_MAJOR / 3;
/// `START_DISTANCE_FERTILITY_EXCLUSION_ZONE`.
const ZONE: i32 = 6;

struct Plot {
    pos: Pos,
    column: i32,
    row: i32,
    continent: usize,
    landmass: usize,
    fertility: i32,
}

/// A part of one continent on one landmass, by its first and last rows and
/// columns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Region {
    continent: usize,
    landmass: usize,
    pub(super) fertility: i32,
    pub(super) seats: usize,
    south: i32,
    north: i32,
    west: i32,
    east: i32,
    cut_south: bool,
    cut_north: bool,
    cut_west: bool,
    cut_east: bool,
}

pub(super) struct Ground<'a> {
    wm: &'a WorldMap,
    /// Row by row from the south, each from the west.
    plots: Vec<Plot>,
}

/// `MIN_MAJOR_CIV_FERTILITY` and `MIN_MINOR_CIV_FERTILITY`: what land must be
/// worth to be dealt to a major, and to a city-state. A script the game does
/// not have is given the commonest pair.
fn floors(script: MapScript) -> (i32, i32) {
    match script {
        MapScript::Pangaea => (300, 50),
        MapScript::InlandSea => (200, 50),
        MapScript::Primordial => (175, 50),
        MapScript::SmallContinents | MapScript::SevenSeas => (110, 25),
        MapScript::Islands => (85, 5),
        _ => (150, 50),
    }
}

/// `StartPositioner.GetPlotFertility` of a plot by itself.
pub(super) fn plot_fertility(rules: &Rules, wm: &WorldMap, start_era: usize, pos: Pos) -> i32 {
    let tile = &wm.tiles[&pos];
    let mountain = crate::name!("mountain");
    if rules.is_water(tile) || tile.terrain == mountain || tile.terrain == crate::name!("snow") {
        return 0;
    }
    let yields = rules.worked_tile_yields(tile);
    let mut worth = (YIELD_WORTH
        * (yields.food + yields.production + yields.science + yields.culture + yields.faith)
        + yields.gold) as i32;
    if let Some(resource) = tile.resource {
        let resource = &rules.resources[resource];
        worth += match resource.class.as_str() {
            "luxury" => LUXURY,
            "strategic" => {
                let tech = resource.tech.map_or(0, |tech| rules.techs[tech].era);
                let civic = resource.civic.map_or(0, |civic| rules.civics[civic].era);
                let near = tech.max(civic).abs_diff(start_era) <= STRATEGIC_ERAS;
                STRATEGIC * i32::from(near)
            }
            _ => 0,
        };
    }
    if tile.terrain == crate::name!("tundra") {
        worth += TUNDRA;
    }
    let mut fresh = tile.has_river();
    worth += RIVER * i32::from(fresh);
    let mut wonder = false;
    for beside in wm.neighbors(pos).into_iter().filter_map(|at| wm.get(at)) {
        if beside.feature == Some(crate::name!("ice")) {
            return 0;
        }
        worth += MOUNTAIN_BESIDE * i32::from(beside.terrain == mountain);
        fresh |= rules.is_fresh_water_source(beside);
        wonder |= beside
            .feature
            .is_some_and(|feature| rules.features[feature].natural_wonder);
    }
    worth += FRESH_WATER * i32::from(fresh) + WONDER_BESIDE * i32::from(wonder);
    worth.max(0)
}

impl<'a> Ground<'a> {
    pub(super) fn new(rules: &Rules, wm: &'a WorldMap, rows: Rows, start_era: usize) -> Ground<'a> {
        let dry: BTreeSet<Pos> = wm
            .tiles
            .values()
            .filter(|tile| tile.continent.is_some() && !rules.is_water(*tile))
            .map(|tile| tile.pos)
            .collect();
        let mut plots: Vec<Plot> = Vec::with_capacity(dry.len());
        for (landmass, land) in connected_components(wm, &dry).into_iter().enumerate() {
            plots.extend(land.into_iter().filter_map(|pos| {
                let (column, row) = rows.plot(wm, pos);
                Some(Plot {
                    pos,
                    column,
                    row,
                    continent: wm.tiles[&pos].continent?,
                    landmass,
                    fertility: plot_fertility(rules, wm, start_era, pos),
                })
            }));
        }
        plots.sort_by_key_shared(|plot| (plot.row, plot.column, plot.pos));
        Ground { wm, plots }
    }

    fn of<'b>(&'b self, region: &'b Region) -> impl Iterator<Item = &'b Plot> + 'b {
        self.plots.iter().filter(move |plot| region.holds(plot))
    }

    /// Every continent on every landmass, richest first.
    fn whole(&self) -> Vec<Region> {
        let mut found: BTreeMap<(usize, usize), Region> = BTreeMap::new();
        for plot in &self.plots {
            let region = found
                .entry((plot.continent, plot.landmass))
                .or_insert(Region {
                    continent: plot.continent,
                    landmass: plot.landmass,
                    fertility: 0,
                    seats: 0,
                    south: plot.row,
                    north: plot.row,
                    west: plot.column,
                    east: plot.column,
                    cut_south: false,
                    cut_north: false,
                    cut_west: false,
                    cut_east: false,
                });
            region.fertility += plot.fertility;
            // One plot moves one edge (library, `b089c8`). The plots come row by
            // row from the south, so a last row whose every plot also widens
            // the region stays outside it.
            if plot.column < region.west {
                region.west = plot.column;
            } else if plot.column > region.east {
                region.east = plot.column;
            } else {
                region.north = region.north.max(plot.row);
            }
        }
        let mut whole: Vec<Region> = found.into_values().collect();
        richest_first(&mut whole);
        whole
    }

    /// `DivideMapIntoMajorRegions`: the parts for the majors, richest first,
    /// and the land that is only good enough for a city-state.
    pub(super) fn major_regions(
        &self,
        script: MapScript,
        seats: usize,
    ) -> (Vec<Region>, Vec<Region>) {
        let (major, minor) = floors(script);
        let (rich, mut poor): (Vec<Region>, Vec<Region>) = self
            .whole()
            .into_iter()
            .partition(|region| region.fertility >= major);
        poor.retain(|region| region.fertility >= minor);
        (self.divide(rich, seats), poor)
    }

    /// `DivideMapIntoMinorRegions`: every part the majors were dealt from and
    /// all of `poor`, by what they are worth now that the majors are down.
    pub(super) fn minor_regions(
        &self,
        parts: &[Region],
        poor: &[Region],
        majors: &[Pos],
        seats: usize,
    ) -> Vec<Region> {
        // The starts are asked after in the order of the map's plots.
        let on_a_start = self.plots.iter().filter(|plot| majors.contains(&plot.pos));
        let starts: Vec<Pos> = on_a_start.map(|plot| plot.pos).collect();
        let worth: Vec<i32> = self
            .plots
            .iter()
            .map(|plot| less(plot.fertility, self.nearness(plot.pos, &starts)))
            .collect();
        let regions = poor
            .iter()
            .chain(parts)
            .map(|region| Region {
                seats: 0,
                fertility: self
                    .plots
                    .iter()
                    .zip(&worth)
                    .filter(|(plot, _)| region.holds(plot))
                    .map(|(_, worth)| worth)
                    .sum(),
                ..*region
            })
            .collect();
        self.divide(regions, seats)
    }

    /// How much of a plot's worth to a city-state the majors' starts take, in
    /// percent. The library means to halve the zone for a city-state, and does
    /// it again for each start it asks after: 3 plots for the first, 1 for the
    /// second and none from the third on.
    fn nearness(&self, pos: Pos, starts: &[Pos]) -> i32 {
        let mut zone = ZONE;
        let mut most = 0;
        for start in starts {
            zone /= 2;
            most = most.max(match self.wm.distance(pos, *start) - zone {
                ..0 => return 100,
                0 => 75,
                1 => 50,
                2 => 25,
                _ => 0,
            });
        }
        most
    }

    /// Deal the seats one at a time to the region with the most fertility for
    /// each it would then hold, and cut every region up among its own.
    fn divide(&self, mut regions: Vec<Region>, seats: usize) -> Vec<Region> {
        for _ in 0..seats {
            let mut best: Option<(i32, usize)> = None;
            for (at, region) in regions.iter().enumerate() {
                let share = region.fertility / (region.seats as i32 + 1);
                if best.is_none_or(|(most, _)| share > most) {
                    best = Some((share, at));
                }
            }
            let Some((_, at)) = best else { break };
            regions[at].seats += 1;
        }
        let mut parts = Vec::with_capacity(regions.len() + seats);
        for region in regions {
            self.split(region, &mut parts);
        }
        richest_first(&mut parts);
        parts
    }

    /// Cut a region until no part holds more than one seat. The parts are as
    /// many as the library's table says, which is sometimes more than the
    /// seats: five seats are cut six ways.
    fn split(&self, mut region: Region, parts: &mut Vec<Region>) {
        let (ways, each) = match region.seats {
            0 | 1 => return parts.push(region),
            2 => (2, 1),
            3 => (3, 1),
            4 => (2, 2),
            5 | 6 => (3, 2),
            7 | 8 => (2, 4),
            9 => (3, 3),
            10..=12 => (3, 4),
            13..=16 => (2, 8),
            17 | 18 => (3, 6),
            19 | 20 => (2, 10),
            21..=24 => (3, 8),
            // The table ends at 24, more than the game ever seats.
            more => (3, more.div_ceil(3)),
        };
        let by_rows = region.north - region.south >= region.east - region.west;
        let mut cut = Vec::with_capacity(3);
        if ways == 3 {
            let mut rest = self.cut(&mut region, by_rows, 33);
            let last = self.cut(&mut rest, by_rows, 50);
            cut.extend([region, rest, last]);
        } else {
            let rest = self.cut(&mut region, by_rows, 50);
            cut.extend([region, rest]);
        }
        for mut part in cut {
            part.seats = each;
            self.split(part, parts);
        }
    }

    /// Keep the first rows or columns that are worth `percent` of a region,
    /// and return the rest of it. The row that reaches the share is kept.
    fn cut(&self, region: &mut Region, by_rows: bool, percent: i32) -> Region {
        let share = region.fertility * percent / 100;
        let (first, last) = if by_rows {
            (region.south, region.north)
        } else {
            (region.west, region.east)
        };
        let mut lines = vec![0; (last - first + 1).max(0) as usize];
        for plot in self.of(region) {
            let line = if by_rows { plot.row } else { plot.column };
            lines[(line - first) as usize] += plot.fertility;
        }
        let mut kept = 0;
        let mut line = first;
        while share > 0 && line < last {
            kept += lines[(line - first) as usize];
            line += 1;
            if kept >= share {
                break;
            }
        }
        // The new part starts with no cut edge but this one, whatever the
        // region it came off had.
        let mut rest = Region {
            fertility: region.fertility - kept,
            seats: 0,
            cut_south: false,
            cut_north: false,
            cut_west: false,
            cut_east: false,
            ..*region
        };
        region.fertility = kept;
        if by_rows {
            (region.north, region.cut_north) = (line - 1, true);
            (rest.south, rest.cut_south) = (line, true);
        } else {
            (region.east, region.cut_east) = (line - 1, true);
            (rest.west, rest.cut_west) = (line, true);
        }
        rest
    }

    /// A region's plots in the order a major is offered them.
    pub(super) fn for_a_major(&self, region: &Region) -> Vec<Pos> {
        self.best_first(region, |plot| region.worth_to_a_major(plot))
    }

    /// A region's plots in the order a city-state is offered them.
    pub(super) fn for_a_city_state(&self, region: &Region) -> Vec<Pos> {
        self.best_first(region, |plot| plot.fertility)
    }

    fn best_first(&self, region: &Region, worth: impl Fn(&Plot) -> i32) -> Vec<Pos> {
        let mut plots: Vec<(i32, Pos)> = self
            .of(region)
            .map(|plot| (worth(plot), plot.pos))
            .collect();
        script_sort(&mut plots, &|a, b| a.0 > b.0);
        plots.into_iter().map(|(_, pos)| pos).collect()
    }
}

impl Region {
    fn holds(&self, plot: &Plot) -> bool {
        plot.continent == self.continent
            && plot.landmass == self.landmass
            && (self.south..=self.north).contains(&plot.row)
            && (self.west..=self.east).contains(&plot.column)
    }

    /// `GetPlotFertility(plot, region, true)`. Nothing within [`EDGE`] of a
    /// cut edge is worth anything, and the rest less the further it lies from
    /// the middle, down to a fifth less in a corner.
    ///
    /// For a cut to the east or the west the library compares the plot's row
    /// where it means its column. So it is kept, and the order it leaves is
    /// often that of plots all worth nothing.
    fn worth_to_a_major(&self, plot: &Plot) -> i32 {
        if (self.cut_north && plot.row + EDGE > self.north)
            || (self.cut_south && plot.row - EDGE < self.south)
            || (self.cut_east && plot.row + EDGE > self.east)
            || (self.cut_west && plot.row - EDGE < self.west)
        {
            return 0;
        }
        let off = |at: i32, first: i32, last: i32| {
            let middle = (first + last) / 2;
            let half = last - middle;
            (half != 0).then(|| (10 * (at - middle) / half).abs())
        };
        let rows = off(plot.row, self.south, self.north);
        let columns = off(plot.column, self.west, self.east);
        match (rows, columns) {
            (Some(rows), Some(columns)) => less(plot.fertility, rows + columns),
            _ => 0,
        }
    }
}

/// `worth` less `percent` of it.
fn less(worth: i32, percent: i32) -> i32 {
    (worth * (100 - percent) / 100).max(0)
}

fn richest_first(regions: &mut [Region]) {
    regions.sort_by_key_shared(|region| std::cmp::Reverse(region.fertility));
}

/// The first of `order` to get furthest, by how far `standing` says it gets.
/// `starts` are the ones already chosen, and a plot that would crowd one is
/// never taken, whatever the game does with it.
pub(super) fn first_to_get_furthest(
    wm: &WorldMap,
    order: &[Pos],
    starts: &[Pos],
    standing: impl Fn(Pos) -> Option<u8>,
) -> Option<Pos> {
    let mut furthest: Option<(u8, Pos)> = None;
    for site in order {
        let Some(got) = standing(*site) else { continue };
        if furthest.is_some_and(|(most, _)| got <= most) {
            continue;
        }
        let crowded = |start: &Pos| wm.distance(*site, *start) < MIN_START_SEPARATION;
        if !starts.iter().any(crowded) {
            furthest = Some((got, *site));
        }
    }
    furthest.map(|(_, site)| site)
}

/// `table.sort`, as the game's script engine does it. It is a quicksort that
/// leaves equals in an order of its own, and the plots of a region are often
/// equals, so the order is part of where a start goes.
pub(super) fn script_sort<T: Copy>(items: &mut [T], before: &dyn Fn(&T, &T) -> bool) {
    let mut items = items;
    while items.len() > 1 {
        let last = items.len() - 1;
        if before(&items[last], &items[0]) {
            items.swap(0, last);
        }
        if last == 1 {
            return;
        }
        let middle = last / 2;
        if !before(&items[0], &items[middle]) {
            items.swap(0, middle);
        } else if !before(&items[middle], &items[last]) {
            items.swap(middle, last);
        }
        if last == 2 {
            return;
        }
        let pivot = items[middle];
        let (mut left, mut right) = (1, last - 1);
        while left <= right {
            while before(&items[left], &pivot) {
                left += 1;
            }
            while before(&pivot, &items[right]) {
                right -= 1;
            }
            if left < right {
                items.swap(left, right);
            }
            if left <= right {
                left += 1;
                right -= 1;
            }
        }
        let (low, high) = std::mem::take(&mut items).split_at_mut(right + 1);
        script_sort(low, before);
        items = &mut high[left - right - 1..];
    }
}
