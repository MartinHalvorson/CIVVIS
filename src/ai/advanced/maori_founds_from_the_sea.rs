//! `founding-voyage-3`: an embarked Settler of a seat that holds no city sails
//! to the edge of what it can see when no site is reachable, so the Māori
//! start finds land and founds its capital.
//!
//! **Why (live, both Māori seats).** 20261101T110607Z (King) and
//! 20261103T142545Z (Immortal): the starting Settler and Warrior stood
//! embarked on deep ocean with full movement from turn 1 to turn 6, no site was
//! ever named, and the controller reported the defeat "no cities remain" at
//! turn 6. At turn 1 the seat knew 37 plots, every one ocean.
//! - The mirror plans through fog with two priors: `assumed_traversable`,
//!   grown from revealed land and read by every domain, and
//!   `assumed_navigable`, grown from revealed water and read by ships alone
//!   (`Game::class_can_traverse`). With no revealed land there is no land
//!   prior, and an embarked Settler is not a ship, so every unknown plot is
//!   untraversable for it: no site, no frontier goal, nothing to do.
//! - `settler_frontier_step` (the stranded Settler's recovery) waits for
//!   `SETTLER_IDLE_PATIENCE` idle turns and looks only for unexplored land; the
//!   defeat lands first.
//! - The native screen reveals the whole board, so it founds from the same
//!   start at once.
//!
//! **What the gene does.** When the Settler step did not act, the seat holds
//! no city, and the Settler stands embarked, it steps along known water toward
//! the known plot at the edge of the fog that lies nearest the middle of the
//! map (ties: nearest the Settler). Each step reveals more of the board; once
//! land is in sight the ordinary site search takes over. Off, nothing changes.
//!
//! ## `founding-voyage-2`: the escort sails with it
//!
//! **Why (hotseat `live-6p-20261128T0446Zd`, seat p1, Kupe, 2026-11-28).**
//! The voyage was armed nowhere, so a CIVVIS seat that drew Kupe stood its
//! embarked Settler (39,22) and Warrior (38,22) on deep ocean, 4 of 4 moves,
//! turns 1 to 6, with only research and civics ordered (`hotseat.log`: "0
//! opening orders applied ... cities 0, units 2" on turns 2-4). The seat's
//! mirror knew 37 plots, every one ocean (`tiles`, turn 1). Replayed with the
//! CI-built decider of #6020 on that board (`--turn 1..4 --resumed`), version
//! one sails the Settler four plots east to (42,22) every turn and leaves the
//! Warrior where it stands, holding "for the reserve" on its own tile: the
//! Settler reaches land alone, on a turn when the guard is four plots back.
//!
//! **What version two adds.** Everything version one does, and after each
//! voyage step the Settler's soldier at sea sails after it: its bound guard,
//! or else the nearest soldier of ours (no ship, no plane) that stands
//! embarked within [`VOYAGE_ESCORT_REACH`] plots of where the Settler stood,
//! steps toward the Settler's new plot until it shares it or runs out of
//! movement. A Settler and a soldier share a plot (two stacking layers). The
//! landfall and the founding are the ordinary site search's, as in version
//! one. Off, nothing changes; with version one alone, nothing of this runs.
//! Grep the journal for `founding-voyage-2:`.
//!
//! ## `founding-voyage-3`: one heading, then the coast, then the land
//!
//! **Why (hotseat check game `fast1-A-0802Z`, seat p1, Kupe, 2026-11-28).**
//! With version two armed, the Settler and its Warrior sailed from civ6
//! (40,15) for fifteen turns, saw 243 water plots and no land plot, and the
//! seat held no city at turn 15. Every step re-picked its goal as the known
//! plot at the fog's edge nearest `(width / 2, height / 2)`, which is an
//! axial position: on the 74 x 46 board it is civ6 (48,23), eleven columns
//! east of the real middle. Each step uncovered the plots nearest that point
//! and moved the nearest edge round it, so the route boxed inside about 12
//! by 13 plots around it (journal: goal (41,23) east on turn 6, then (33,24)
//! west for turns 6 to 8). On turn 6 the Settler stood at civ6 (52,23), two
//! plots from the first coast plot it ever saw, (54,23), and four from the
//! land the other seats saw at (56,23); the next steps took it west.
//!
//! **What the map scripts make likely.** Continents (the hotseat default,
//! `DLC/Expansion2/Maps/Continents.lua`) keeps the polar rows ocean (:172
//! `local iBuffer = math.floor(g_iH/13.0);`, :182-183 `if(y <= iBuffer or y >=
//! g_iH - iBuffer - 1) then` / `plotTypes[i] = g_PLOT_TYPE_OCEAN;`), shifts the
//! most water-heavy columns onto the map edge (`Base/Assets/Maps/Utility/
//! MapUtilities.lua`:184-186, `DetermineXShift`: "align the most water-heavy
//! vertical portion of the map with the vertical map edge"), and cuts an ocean
//! rift down the middle (`Continents.lua`:332-333, `GenerateCenterRift`:
//! "Causes a rift to break apart and separate any landmasses overlaying the
//! map center."). On a wrapping map the land therefore lies about a quarter
//! of the width from the seam and from the middle column, in the rows between
//! the polar buffers. Kupe's ocean start sits in one of the two ocean lines
//! (tonight's five: civ6 x 33, 39, 40, 43 and 72 of 74). And a Coast plot
//! lies near land: water next to land becomes Coast, then three passes turn
//! about a quarter of the ocean next to Coast into Coast
//! (`DLC/Expansion2/Maps/Utility/TerrainGenerator.lua`:170-171 `if
//! (IsAdjacentToLand(plotTypes, iX, iY)) then` / `terrainTypes[index] =
//! g_TERRAIN_TYPE_COAST;`, :236 `for iI = 0, 2 do`, :244 `if
//! (IsAdjacentToShallowWater(terrainTypes, iX, iY) and
//! TerrainBuilder.GetRandomNumber(4, "add shallows") == 0) then`), so a Coast
//! plot stands at most four plots from land.
//!
//! **What version three does.** Everything version two does (the escort
//! sails with it), with the voyage's goal chosen in this order:
//! 1. *Land.* Once any land plot the Settler could stand on is known, it
//!    sails for the nearest one it can reach, however far: a seat that ever
//!    saw land does not wander off at sea. The landing and the founding stay
//!    the ordinary site search's, and under `capital-founds-before-it-flees`
//!    the first plot it stands on with movement left, three turns in.
//! 2. *Coast.* Else, with a Coast plot known at the fog's edge within
//!    [`FOUNDING_VOYAGE_RADIUS`], it sails for the nearest, and the heading
//!    turns that way.
//! 3. *Heading.* Else it keeps the line it set out on: from where the voyage
//!    began toward the nearer quarter column (a wrapping map; the middle
//!    column on a bounded one) on the middle row. Each step goes to the known
//!    plot at the fog's edge furthest along that line and nearest it, within
//!    about 63 degrees of the heading, never one behind it. At the edge of
//!    what the board knows it stops for the frame (its own sight uncovers the
//!    sea ahead for the next one) rather than turn; it turns a sixth of a
//!    circle only when the sea ahead is all known, and its north-south part
//!    turns back within [`VOYAGE_POLAR_ROWS`] of a polar edge. The line is
//!    kept until the seat holds a city.
//!
//! **A simulated game or a named Workshop rival opening at sea** plays version three
//! whatever the genes say: nothing else in the controller looks for land there.
//! Ashore, it founds by the rules of `capital-founds-before-it-flees`.
//!
//! A globe, where the plane does not hold, plays version one's goal. The
//! voyage requires an embarked Settler and a seat without a city. Grep
//! the journal for `founding-voyage-3:`.

use super::*;

/// `founding-voyage-3`: how far apart two rows of plots stand, in column
/// widths (the hexes' rows are three quarters of a hex apart; a column is
/// `sqrt(3) / 2` of a hex across).
#[allow(non_snake_case)]
#[inline(always)]
fn VOYAGE_ROW_PITCH() -> f64 { crate::ai::knobs::f(1805, 0.866_025_403_784_438_6) }

/// `founding-voyage-3`: within how many rows of the top or bottom row a
/// heading that still points that way turns back (Continents' polar buffer,
/// `floor(height / 13)`, is 3 rows on the Small map).
#[allow(non_snake_case)]
#[inline(always)]
fn VOYAGE_POLAR_ROWS() -> i32 { crate::ai::knobs::i(1804, 4) }

/// `founding-voyage-3`: the line a voyage sails, from where it set out (or
/// last turned) along a unit heading on the plane (east, north).
#[derive(Clone, Copy, Debug)]
pub(super) struct VoyageLine {
    pub(super) origin: Pos,
    pub(super) toward: (f64, f64),
}

/// How far, in tiles, the voyage looks for the edge of the known sea.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn FOUNDING_VOYAGE_RADIUS() -> i32 { crate::ai::knobs::i(721, 12) }

/// `founding-voyage-2`: how near the Settler's plot, before its step, a
/// soldier at sea stands to sail with it. Kupe's Warrior starts beside it.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn VOYAGE_ESCORT_REACH() -> i32 { crate::ai::knobs::i(1803, 2) }

impl AdvancedAi {
    /// See the module. Returns whether the Settler moved.
    pub(super) fn founding_voyage_step(&self, g: &mut Game, pid: usize, uid: u32) -> bool {
        let holds_a_heading =
            self.founding_voyage_3 || (!self.founding_voyage_2 && self.opened_at_sea(g, pid));
        if !(self.founding_voyage_2 || holds_a_heading) {
            return false;
        }
        if !g.player_city_ids(pid).is_empty() {
            // `founding-voyage-3`: the voyage is over.
            self.founding_voyage_heading.set(None);
            return false;
        }
        let from = g.units.get(&uid).map(|unit| unit.pos);
        // `founding-voyage-3` chooses its own goal; a globe, where its plane
        // does not hold, plays version one's.
        let sailed = if holds_a_heading {
            self.voyage_3_step(g, pid, uid)
                .unwrap_or_else(|| self.voyage_step(g, pid, uid))
        } else {
            self.voyage_step(g, pid, uid)
        };
        // `founding-voyage-2` (and three): the escort sails after the Settler.
        if sailed {
            if let Some(from) = from {
                self.voyage_escort_follows(g, pid, uid, from);
            }
        }
        sailed
    }

    /// The Workshop plays the named roster on an observed board. Kupe needs
    /// the roster's implicit voyage there too. Leave ordinary live experiments
    /// under their explicit treatment controls, including a withheld voyage.
    pub fn use_workshop_sea_opening(&mut self) {
        self.workshop_sea_opening = true;
    }

    pub(super) fn opened_at_sea(&self, g: &Game, pid: usize) -> bool {
        (g.host_observed.is_empty() || self.workshop_sea_opening)
            && crate::mapgen::starts_at_sea(&g.rules, &g.players[pid].civ)
    }

    /// Version one's step: see the module.
    fn voyage_step(&self, g: &mut Game, pid: usize, uid: u32) -> bool {
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        if unit.owner != pid || unit.moves_left <= 0.0 || !g.is_embarked(unit) {
            return false;
        }
        let current = unit.pos;
        let centre = (g.map.width / 2, g.map.height / 2);
        let edge = g
            .wdisk(current, FOUNDING_VOYAGE_RADIUS())
            .into_iter()
            .filter(|pos| {
                *pos != current
                    && g.map
                        .get(*pos)
                        .is_some_and(|tile| !g.rules.is_unknown(tile))
                    && g.unit_can_traverse(uid, *pos)
                    // Fog is a plot the mirror marks unknown or does not
                    // carry at all (a fresh mirror holds only what is seen).
                    && g.nbrs(*pos).iter().any(|next| {
                        g.map
                            .get(*next)
                            .is_none_or(|tile| g.rules.is_unknown(tile))
                    })
            })
            .min_by_key(|pos| (g.wdist(*pos, centre), g.wdist(*pos, current), *pos));
        let Some(goal) = edge else {
            return false;
        };
        let goals: HashSet<Pos> = [goal].into_iter().collect();
        let Some(next) = g
            .route_step_to_any(uid, &goals)
            .filter(|next| g.can_move(uid, *next))
        else {
            return false;
        };
        if !self.base.path_move(g, pid, uid, next) {
            return false;
        }
        think!(self.journal(), Expansion, Detail, "Settler sails to find land";
               "the seat holds no city and no site is in sight, so it sails toward the \
                edge of the known sea at {goal:?}, nearest the middle of the map"; next);
        true
    }

    /// `founding-voyage-3`'s step: see the module. `None` on a globe (the
    /// caller plays version one's goal) or when no goal of its own has a
    /// route; otherwise whether the Settler moved.
    fn voyage_3_step(&self, g: &mut Game, pid: usize, uid: u32) -> Option<bool> {
        if g.map.sphere().is_some() {
            return None;
        }
        let unit = g.units.get(&uid)?;
        if unit.owner != pid || unit.moves_left <= 0.0 || !g.is_embarked(unit) {
            return Some(false);
        }
        let current = unit.pos;
        let fog_edge = |g: &Game, pos: Pos| {
            g.nbrs(pos)
                .iter()
                .any(|next| g.map.get(*next).is_none_or(|tile| g.rules.is_unknown(tile)))
        };
        // 1. Land: any known plot the Settler could stand on, however far.
        let land: HashSet<Pos> = g
            .map
            .tiles
            .iter()
            .filter(|(pos, tile)| {
                **pos != current
                    && !g.rules.is_unknown(tile)
                    && !g.rules.is_water(tile)
                    && g.unit_can_traverse(uid, **pos)
            })
            .map(|(pos, _)| *pos)
            .collect();
        if let Some(next) = g
            .route_step_to_any(uid, &land)
            .filter(|next| g.can_move(uid, *next))
        {
            let nearest = land
                .iter()
                .copied()
                .min_by_key(|pos| (g.wdist(*pos, current), *pos));
            if !self.base.path_move(g, pid, uid, next) {
                return Some(false);
            }
            let off = nearest.map_or(0, |pos| g.wdist(pos, current));
            think!(self.journal(), Expansion, Detail, "Settler sails for the land it has seen";
                   "founding-voyage-3: the seat holds no city and land is known, the nearest \
                    at {nearest:?} {off} plots off, so it sails there to land instead of on \
                    across the sea"; next);
            return Some(true);
        }
        let line = self
            .founding_voyage_heading
            .get()
            .unwrap_or_else(|| VoyageLine {
                origin: current,
                toward: Self::voyage_first_heading(g, current),
            });
        let heading = line.toward;
        // 2. Coast: shallow water at the fog's edge lies beside land.
        let coast = g
            .wdisk(current, FOUNDING_VOYAGE_RADIUS())
            .into_iter()
            .filter(|pos| {
                *pos != current
                    && g.map.get(*pos).is_some_and(|tile| tile.terrain == "coast")
                    && g.unit_can_traverse(uid, *pos)
                    && fog_edge(g, *pos)
            })
            .min_by_key(|pos| (g.wdist(*pos, current), *pos));
        if let Some(goal) = coast {
            let goals: HashSet<Pos> = [goal].into_iter().collect();
            if let Some(next) = g
                .route_step_to_any(uid, &goals)
                .filter(|next| g.can_move(uid, *next))
            {
                let turned =
                    Self::voyage_unit(Self::voyage_delta(g, current, goal)).unwrap_or(heading);
                if !self.base.path_move(g, pid, uid, next) {
                    return Some(false);
                }
                self.founding_voyage_heading.set(Some(VoyageLine {
                    origin: current,
                    toward: turned,
                }));
                think!(self.journal(), Expansion, Detail, "Settler sails for the coast";
                       "founding-voyage-3: the seat holds no city and Coast is in sight at \
                        {goal:?}, and Coast lies at most four plots from land, so it sails \
                        there and its heading turns {}", Self::voyage_compass(turned); next);
                return Some(true);
            }
        }
        // 3. Heading: the known sea's edge furthest along the line, never
        // behind.
        let ahead = |g: &Game, line: VoyageLine| {
            g.wdisk(current, FOUNDING_VOYAGE_RADIUS())
                .into_iter()
                .filter(|pos| {
                    *pos != current
                        && g.map
                            .get(*pos)
                            .is_some_and(|tile| !g.rules.is_unknown(tile))
                        && g.unit_can_traverse(uid, *pos)
                        && fog_edge(g, *pos)
                })
                .filter_map(|pos| {
                    // Within about 63 degrees of the heading from here, and
                    // the nearer the line the better, so that steps the route
                    // takes one axis at a time do not drift off it.
                    let (dx, dy) = Self::voyage_delta(g, line.origin, pos);
                    let off_line = (dx * line.toward.1 - dy * line.toward.0).abs();
                    let (sx, sy) = Self::voyage_delta(g, current, pos);
                    let along = sx * line.toward.0 + sy * line.toward.1;
                    (Self::voyage_along(g, current, pos, line.toward) > 0.0)
                        .then_some((along - 0.5 * off_line, pos))
                })
                .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))
                .map(|(_, pos)| pos)
        };
        let (held, at_the_pole) = Self::voyage_turned_at_the_pole(g, current, heading);
        let held = if at_the_pole {
            VoyageLine {
                origin: current,
                toward: held,
            }
        } else {
            line
        };
        let (choice, toward, goal) = if let Some(goal) = ahead(g, held) {
            (0, held, goal)
        } else {
            // The Settler stands at the edge of what this board knows: the
            // fog ahead is uncovered by its own sight, and the next frame (or
            // turn) plans further. Turning here would turn the heading every
            // frame; it turns only when the sea ahead is all known.
            let fog_ahead = g
                .wdisk(current, FOUNDING_VOYAGE_RADIUS())
                .into_iter()
                .any(|pos| {
                    g.map.get(pos).is_some_and(|tile| g.rules.is_unknown(tile))
                        && Self::voyage_along(g, current, pos, held.toward) > 0.0
                });
            if fog_ahead {
                return Some(false);
            }
            let middle_row = f64::from(g.map.height - 1) / 2.0 * VOYAGE_ROW_PITCH();
            let row_now = Self::voyage_plane(current).1;
            let mut turns = [
                Self::voyage_rotated(held.toward, true),
                Self::voyage_rotated(held.toward, false),
            ];
            // Of the two turns, first the one toward the middle row.
            turns.sort_by_shared(|a, b| {
                let toward = |h: &(f64, f64)| (middle_row - row_now) * h.1;
                toward(b).total_cmp(&toward(a))
            });
            turns.into_iter().enumerate().find_map(|(choice, toward)| {
                let turned = VoyageLine {
                    origin: current,
                    toward,
                };
                ahead(g, turned).map(|goal| (choice + 1, turned, goal))
            })?
        };
        let goals: HashSet<Pos> = [goal].into_iter().collect();
        let next = g
            .route_step_to_any(uid, &goals)
            .filter(|next| g.can_move(uid, *next))?;
        if !self.base.path_move(g, pid, uid, next) {
            return Some(false);
        }
        self.founding_voyage_heading.set(Some(toward));
        let way = Self::voyage_compass(toward.toward);
        let turned = if choice > 0 {
            format!(
                " (turned from {}: no known sea's edge lies ahead)",
                Self::voyage_compass(held.toward)
            )
        } else if at_the_pole {
            format!(
                " (turned from {} at the polar rows)",
                Self::voyage_compass(heading)
            )
        } else {
            String::new()
        };
        think!(self.journal(), Expansion, Detail, "Settler holds its heading";
               "founding-voyage-3: the seat holds no city and neither land nor Coast is in \
                sight, so it keeps its heading {way}{turned} and sails for {goal:?}, the \
                known sea's edge furthest along it"; next);
        Some(true)
    }

    /// `founding-voyage-3`: the heading a voyage sets out on from `from`,
    /// toward the nearer quarter column on a wrapping map (the middle column
    /// on a bounded one), on the middle row. See the module.
    fn voyage_first_heading(g: &Game, from: Pos) -> (f64, f64) {
        let (x, y) = Self::voyage_plane(from);
        let width = f64::from(g.map.width);
        let dx = if g.map.wraps_east_west() {
            let west = Self::voyage_wrapped(0.25 * width - x, width);
            let east = Self::voyage_wrapped(0.75 * width - x, width);
            if west.abs() <= east.abs() {
                west
            } else {
                east
            }
        } else {
            (width - 1.0) / 2.0 - x
        };
        let dy = f64::from(g.map.height - 1) / 2.0 * VOYAGE_ROW_PITCH() - y;
        Self::voyage_unit((dx, dy)).unwrap_or((1.0, 0.0))
    }

    /// `founding-voyage-3`: a heading whose north-south part points at the
    /// polar rows it already stands within, turned back, and whether it was.
    fn voyage_turned_at_the_pole(g: &Game, at: Pos, heading: (f64, f64)) -> ((f64, f64), bool) {
        let (_, row) = crate::hex::axial_to_offset(at.0, at.1);
        let (dx, dy) = heading;
        if (row <= VOYAGE_POLAR_ROWS() && dy < 0.0)
            || (row >= g.map.height - 1 - VOYAGE_POLAR_ROWS() && dy > 0.0)
        {
            ((dx, -dy), true)
        } else {
            (heading, false)
        }
    }

    /// `founding-voyage-3`: a plot's place on the plane, in column widths,
    /// east and north (Civ VI's row 0 is the south edge; odd rows sit half a
    /// column east).
    fn voyage_plane(pos: Pos) -> (f64, f64) {
        let (col, row) = crate::hex::axial_to_offset(pos.0, pos.1);
        let shift = if (row & 1) == 1 { 0.5 } else { 0.0 };
        (f64::from(col) + shift, f64::from(row) * VOYAGE_ROW_PITCH())
    }

    /// `founding-voyage-3`: from `from` to `to` on the plane, the short way
    /// round a wrapping map.
    fn voyage_delta(g: &Game, from: Pos, to: Pos) -> (f64, f64) {
        let (ax, ay) = Self::voyage_plane(from);
        let (bx, by) = Self::voyage_plane(to);
        let dx = if g.map.wraps_east_west() {
            Self::voyage_wrapped(bx - ax, f64::from(g.map.width))
        } else {
            bx - ax
        };
        (dx, by - ay)
    }

    /// `founding-voyage-3`: how far `to` lies along `heading` from `from`,
    /// less half its distance across it: above zero within about 63 degrees
    /// of the heading.
    fn voyage_along(g: &Game, from: Pos, to: Pos, heading: (f64, f64)) -> f64 {
        let (dx, dy) = Self::voyage_delta(g, from, to);
        let along = dx * heading.0 + dy * heading.1;
        let across = (dx * heading.1 - dy * heading.0).abs();
        along - 0.5 * across
    }

    /// An east-west offset folded into the half width either side.
    fn voyage_wrapped(dx: f64, width: f64) -> f64 {
        (dx + width / 2.0).rem_euclid(width) - width / 2.0
    }

    /// `v` scaled to length one, or `None` for no direction at all.
    fn voyage_unit((dx, dy): (f64, f64)) -> Option<(f64, f64)> {
        let length = (dx * dx + dy * dy).sqrt();
        (length > 1e-9).then_some((dx / length, dy / length))
    }

    /// `heading` turned a sixth of a circle.
    fn voyage_rotated((dx, dy): (f64, f64), clockwise: bool) -> (f64, f64) {
        let (cos, sin) = (0.5, VOYAGE_ROW_PITCH());
        if clockwise {
            (dx * cos + dy * sin, dy * cos - dx * sin)
        } else {
            (dx * cos - dy * sin, dy * cos + dx * sin)
        }
    }

    /// The nearest of the eight compass points to a heading, for the journal.
    fn voyage_compass((dx, dy): (f64, f64)) -> &'static str {
        // tan(22.5 degrees): within it of an axis, the heading is that axis.
        const SLANT: f64 = 0.414_213_562_373_095;
        if dy.abs() <= SLANT * dx.abs() {
            if dx > 0.0 {
                "east"
            } else {
                "west"
            }
        } else if dx.abs() <= SLANT * dy.abs() {
            if dy > 0.0 {
                "north"
            } else {
                "south"
            }
        } else {
            match (dy > 0.0, dx > 0.0) {
                (true, true) => "north-east",
                (true, false) => "north-west",
                (false, true) => "south-east",
                (false, false) => "south-west",
            }
        }
    }

    /// `founding-voyage-2`: the soldier that sails with the Settler, read
    /// before its step from `from`: its bound guard, else the nearest soldier
    /// of ours at sea within [`VOYAGE_ESCORT_REACH`] with movement left.
    fn voyage_escort(&self, g: &Game, pid: usize, settler: u32, from: Pos) -> Option<u32> {
        let at_sea_soldier = |uid: u32| {
            g.units.get(&uid).is_some_and(|unit| {
                let spec = &g.rules.units[unit.kind];
                uid != settler
                    && unit.owner == pid
                    && spec.class == "military"
                    && spec.strength > 0.0
                    && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                    && unit.moves_left > 0.0
                    && g.is_embarked(unit)
            })
        };
        if let Some(guard) = self
            .settler_guards
            .get(&settler)
            .copied()
            .filter(|guard| at_sea_soldier(*guard))
        {
            return Some(guard);
        }
        g.player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                at_sea_soldier(*uid) && g.wdist(g.units[uid].pos, from) <= VOYAGE_ESCORT_REACH()
            })
            .min_by_key(|uid| (g.wdist(g.units[uid].pos, from), *uid))
    }

    /// `founding-voyage-2`: step the escort toward the Settler's plot until it
    /// shares it or has no movement left.
    fn voyage_escort_follows(&self, g: &mut Game, pid: usize, settler: u32, from: Pos) {
        let Some(escort) = self.voyage_escort(g, pid, settler, from) else {
            return;
        };
        let Some(to) = g.units.get(&settler).map(|unit| unit.pos) else {
            return;
        };
        let goals: HashSet<Pos> = [to].into_iter().collect();
        let mut stepped = 0;
        while let Some(unit) = g.units.get(&escort) {
            if unit.pos == to || unit.moves_left <= 0.0 || stepped >= 8 {
                break;
            }
            let Some(next) = g
                .route_step_to_any(escort, &goals)
                .filter(|next| g.can_move(escort, *next))
            else {
                break;
            };
            if !self.base.path_move(g, pid, escort, next) {
                break;
            }
            stepped += 1;
        }
        if stepped > 0 {
            let kind = plain(g.units[&escort].kind.as_str());
            let at = g.units[&escort].pos;
            let version = if self.founding_voyage_3 { 3 } else { 2 };
            think!(self.journal(), Expansion, Detail, "The {kind} sails with the Settler";
                   "founding-voyage-{version}: the Settler sailed from {from:?} to {to:?}; its \
                    escort follows to {at:?}"; at);
        }
    }
}

#[cfg(test)]
mod tests;
