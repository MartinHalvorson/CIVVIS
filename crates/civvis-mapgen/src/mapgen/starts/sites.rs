//! The tests a start site has to pass, in the order the game asks them.
//!
//! `AssignStartingPlots.lua` walks the plots of a region best first and takes
//! the first that passes every test. Where none does, it takes the best of
//! those that got furthest down the list. [`SiteTests::major`] and
//! [`SiteTests::minor`] count how far a plot gets. The distance to the other
//! starts comes before all of them and is the caller's
//! ([`super::StartBuffers`]).
//!
//! The ground itself is no test: Hills, Woods, Rainforest, Marsh and
//! Floodplains are all sites. Only an Oasis is refused.

use super::*;

/// How many tests `__SetStartMajor` asks after the distance to other starts.
pub(super) const MAJOR_TESTS: u8 = 6;

/// How many `__SetStartMinor` asks.
pub(super) const MINOR_TESTS: u8 = 4;

/// `START_MIN_Y` and `START_MAX_Y`, the percent of the rows at each pole no
/// major starts in. Every map script CIVVIS draws passes 15 for both, but for
/// Highlands, which passes 5, and Tilted Axis, whose poles are not at its
/// edges and which passes neither (`None`).
///
/// `__GetValidAdjacent` answers no wherever both are zero for a major, so no
/// plot of a Tilted Axis map passes it, and every start there is one that got
/// as far as the test before.
fn polar_rows_percent(script: MapScript) -> Option<i32> {
    match script {
        MapScript::Highlands => Some(5),
        MapScript::TiltedAxis => None,
        _ => Some(15),
    }
}

/// The script's `WATER` argument.
pub(super) fn is_a_water_map(script: MapScript) -> bool {
    matches!(
        script,
        MapScript::SmallContinents | MapScript::Islands | MapScript::Fjords | MapScript::WaterWorld
    )
}

/// What stands on a site and the plots around it.
#[derive(Default)]
pub(super) struct Ring {
    pub(super) impassable: i32,
    water: i32,
    desert: i32,
    snow: i32,
}

pub(super) struct SiteTests<'a> {
    rules: &'a Rules,
    wm: &'a WorldMap,
    rows: Rows,
    polar_rows_percent: Option<i32>,
    /// [`is_a_water_map`], which lets more of the ring be sea.
    water_map: bool,
    /// The Start Position setting, which only a major's tests read.
    position: StartPosition,
    /// Whether a major must see a luxury. The script gives that up on a map
    /// with more seats than its size is made for.
    pub(super) wants_luxury: bool,
}

impl<'a> SiteTests<'a> {
    pub(super) fn new(
        rules: &'a Rules,
        wm: &'a WorldMap,
        rows: Rows,
        script: MapScript,
        position: StartPosition,
        majors: usize,
        minors: usize,
    ) -> SiteTests<'a> {
        let made_for = resources::stock_size(wm).default_players;
        SiteTests {
            rules,
            wm,
            rows,
            polar_rows_percent: polar_rows_percent(script),
            position,
            water_map: is_a_water_map(script),
            // `math.ceil(major * 1.25) + math.floor(major * 1.5)`.
            wants_luxury: (made_for * 5).div_ceil(4) + made_for * 3 / 2 > majors + minors,
        }
    }

    /// `__SetStartMajor`.
    pub(super) fn major(&self, pos: Pos) -> u8 {
        let tests: [&dyn Fn() -> bool; MAJOR_TESTS as usize] = [
            &|| !self.wants_luxury || self.luxury_near(pos),
            &|| self.has_water(pos),
            &|| self.clear_of_the_poles(pos) && self.major_ring(&self.ring(pos)),
            &|| self.clear_of_wonders(pos, START_DISTANCE_MAJOR_NATURAL_WONDER),
            &|| self.open_to_a_city(pos),
            &|| self.wm.tiles[&pos].feature.as_deref() != Some("oasis"),
        ];
        tests.iter().take_while(|test| test()).count() as u8
    }

    /// `__SetStartMinor`.
    pub(super) fn minor(&self, pos: Pos) -> u8 {
        let tests: [&dyn Fn() -> bool; MINOR_TESTS as usize] = [
            &|| self.rows.row(self.wm, pos) > 0 && self.minor_ring(&self.ring(pos)),
            &|| self.clear_of_wonders(pos, START_DISTANCE_MINOR_NATURAL_WONDER),
            &|| self.open_to_a_city(pos),
            &|| self.wm.tiles[&pos].feature.as_deref() != Some("oasis"),
        ];
        tests.iter().take_while(|test| test()).count() as u8
    }

    /// `__LuxuryBuffer`: a luxury within two plots, as the script walks them
    /// ([`script_square`]).
    pub(super) fn luxury_near(&self, pos: Pos) -> bool {
        script_square(self.wm, pos, 2).into_iter().any(|plot| {
            self.wm
                .get(plot)
                .and_then(|tile| tile.resource)
                .is_some_and(|resource| self.rules.resources[resource].class == "luxury")
        })
    }

    /// `__GetWaterCheck`: fresh water, or a sea coast.
    pub(super) fn has_water(&self, pos: Pos) -> bool {
        self.wm.tiles[&pos].has_river()
            || self
                .wm
                .neighbors(pos)
                .into_iter()
                .filter_map(|plot| self.wm.get(plot))
                .any(|tile| {
                    self.rules.is_fresh_water_source(tile)
                        || (self.rules.is_water(tile) && tile.terrain != "lake")
                })
    }

    /// The first test of `__GetValidAdjacent`. The script counts rows from
    /// zero and refuses `y <= min` and `y > height - max`.
    pub(super) fn clear_of_the_poles(&self, pos: Pos) -> bool {
        let Some(percent) = self.polar_rows_percent else {
            return false;
        };
        let rows = self.rows.count(self.wm);
        let polar = (rows * percent + 99) / 100;
        let row = self.rows.row(self.wm, pos);
        row > polar && row <= rows - polar
    }

    pub(super) fn ring(&self, pos: Pos) -> Ring {
        let mut ring = Ring::default();
        for tile in self
            .wm
            .neighbors(pos)
            .into_iter()
            .filter_map(|plot| self.wm.get(plot))
        {
            ring.impassable += i32::from(!self.rules.is_passable(tile));
            ring.water += i32::from(self.rules.is_water(tile));
            ring.count_ground(tile);
        }
        ring.count_ground(&self.wm.tiles[&pos]);
        ring
    }

    /// The rest of `__GetValidAdjacent(plot, 0)`. A Balanced start is allowed
    /// one less of everything.
    fn major_ring(&self, ring: &Ring) -> bool {
        let balanced = i32::from(self.position == StartPosition::Balanced);
        ring.impassable < 2 - balanced
            && (self.water_map || ring.water + ring.impassable < 4 - balanced)
            && ring.water < 3 - balanced
            && ring.desert <= 2 - balanced
            && ring.snow <= 1 - balanced
    }

    /// `__GetValidAdjacent(plot, 2)`.
    fn minor_ring(&self, ring: &Ring) -> bool {
        ring.impassable < if self.water_map { 6 } else { 4 }
            && (self.water_map || ring.water + ring.impassable < 6)
            && ring.water < 5
            && ring.snow <= 2
    }

    /// `__NaturalWonderBuffer`: no wonder at `floor` plots or nearer. The
    /// Legendary setting does not ask.
    pub(super) fn clear_of_wonders(&self, pos: Pos, floor: i32) -> bool {
        self.position == StartPosition::Legendary
            || !script_square(self.wm, pos, floor).into_iter().any(|plot| {
                self.wm
                    .get(plot)
                    .and_then(|tile| tile.feature)
                    .is_some_and(|feature| self.rules.features[feature].natural_wonder)
            })
    }

    /// No resource, or one the city can be founded over (`__BonusResource`).
    fn open_to_a_city(&self, pos: Pos) -> bool {
        self.wm.tiles[&pos]
            .resource
            .is_none_or(|resource| self.rules.resources[resource].class == "bonus")
    }
}

/// The plots a script's loop over `dx` and `dy` from `-radius` to `radius`
/// reaches, west to east and in each column south to north.
///
/// The scripts call `Map.GetPlotXY` with the radius as a last argument it does
/// not read, so nothing clips the square. On the slant of the game's hex axes
/// it is 25 plots for 2 where a disk has 19, and its two sharp corners lie
/// twice the radius away. Only `Map.GetPlotXYWithRangeCheck` keeps to the disk.
/// A globe has no such axes and takes the disk.
pub(super) fn script_square(wm: &WorldMap, centre: Pos, radius: i32) -> Vec<Pos> {
    script_walk(wm, centre, -radius, radius)
}

/// [`script_square`] over a range that need not be the same both ways.
pub(super) fn script_walk(wm: &WorldMap, centre: Pos, low: i32, high: i32) -> Vec<Pos> {
    if wm.sphere().is_some() {
        return wm.disk(centre, high.max(-low));
    }
    (low..=high)
        .flat_map(|dx| (low..=high).map(move |dy| (centre.0 + dx, centre.1 + dy)))
        .filter_map(|plot| wm.get(wm.folded(plot)).map(|tile| tile.pos))
        .collect()
}

impl Ring {
    fn count_ground(&mut self, tile: &Tile) {
        self.desert += i32::from(tile.terrain == "desert");
        self.snow += i32::from(tile.terrain == "snow");
    }
}
