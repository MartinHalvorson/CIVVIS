//! Barbarians: their camps, raids and scouts.
//!
//! The barbarian spec and difficulty, camp placement and spawning
//! (`spawn_camp`, `spawn_barbarian_camp_recon`/`_units`), the tribes and
//! their unit pools (guards, raid forces and their ranged share), the scout and
//! raid phases (`barbarian_scout_phase`, `barbarian_phase`), and clearing or
//! converting a camp.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use super::*;

mod camp_recruits;
mod raids;
pub use raids::BarbRaidStage;
use raids::RAID_SPAWN_RATE;

/// `TRIBE_CAVALRY`'s `ResourceRange` in `Barbarians.xml`.
const BARBARIAN_CAVALRY_RESOURCE_RANGE: i32 = 3;

/// A landmass of fewer tiles than this has only naval camps. The game's own
/// code holds the number; no shipped table does.
const BARBARIAN_NAVAL_ISLE: usize = 15;

/// Shipped `BARBARIAN_TECH_PERCENT`
/// (`Base/Assets/Gameplay/Data/GlobalParameters.xml:68`,
/// `<Replace Name="BARBARIAN_TECH_PERCENT" Value="50" />`): the share of the
/// major civilizations that must know a technology before the Barbarians do.
const BARBARIAN_TECH_PERCENT: usize = 50;

/// The three `BarbarianTribes` rows in `Base/Assets/Gameplay/Data/Barbarians.xml`.
/// A camp's tribe fixes which unit classes it raises.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BarbarianTribe {
    Melee,
    Cavalry,
    Naval,
}

/// The tribe columns that name a unit class: `MeleeTag`, `RangedTag` and
/// `ScoutTag`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BarbarianRole {
    Melee,
    Ranged,
    Recon,
}

impl Game {
    /// The rung the barbarian seat plays by: its raid band and spawn cadence.
    /// See [`default_barbarian_difficulty`]. Falls back to the seat's rung if
    /// a save names a rung this ruleset does not have.
    pub fn barbarian_spec(&self) -> &DifficultySpec {
        self.rules
            .difficulties
            .get(&self.barbarian_difficulty)
            .unwrap_or_else(|| self.difficulty_spec())
    }

    /// Set the barbarian seat's rung; refused for a key the ruleset lacks.
    pub fn set_barbarian_difficulty(&mut self, key: &str) -> Result<(), String> {
        if !self.rules.difficulties.contains_key(key) {
            return Err(format!("unknown barbarian difficulty {key}"));
        }
        self.barbarian_difficulty = key.to_string();
        Ok(())
    }

    /// Below Prince a human is paid more for clearing a Barbarian camp. A
    /// seat dealt its own cheat level is on the AI's side of the bargain.
    pub(super) fn human_camp_gold(&self, pid: usize) -> f64 {
        if self.is_human_seat(pid)
            && self.takes_handicap(pid)
            && self.seat_cheat_level(pid).is_none()
        {
            self.difficulty_spec().human_camp_gold
        } else {
            0.0
        }
    }

    /// Shipped `BARBARIAN_CAMP_MAX_PER_MAJOR_CIV` is 3: the most camps the
    /// world wants, on a map nobody has explored.
    pub(super) fn barbarian_camp_target(&self) -> usize {
        3 * self.players.iter().filter(|p| !p.is_minor).count()
    }

    /// How many camps the world wants now: `barbarian_camp_target`, times the
    /// share of the land no full civilization sees, rounded down. The game logs
    /// all four numbers every turn (`Barbarians.csv`); 466 turns of four games
    /// all fit (docs/FIDELITY.md, "Barbarian camps and soldiers, as logged").
    pub(super) fn barbarian_camps_wanted(&self, watched: &TileBits) -> usize {
        let (mut land, mut dark) = (0, 0);
        for (index, tile) in self.map.tiles.values().enumerate() {
            if self.rules.is_water(tile) {
                continue;
            }
            land += 1;
            dark += usize::from(!watched.contains(index));
        }
        Self::camps_for_the_dark(self.barbarian_camp_target(), dark, land)
    }

    fn camps_for_the_dark(most: usize, dark: usize, land: usize) -> usize {
        most * dark / land.max(1)
    }

    /// Everything a full civilization can currently see: what the game's
    /// "No Visibility" counts, and where a camp may not appear. City-states
    /// are not asked. 6 of 32 logged camps rose two or three tiles from one's
    /// city.
    ///
    /// The engine's own terrain-aware sight rather than a disk around each
    /// pair of eyes. Asked on nearly every turn, so it reads the cached frames.
    pub(super) fn watched_by_the_majors(&self) -> TileBits {
        let mut watched = TileBits::with_capacity(self.map.tiles.len());
        for player in self.players.iter().filter(|player| player.is_major()) {
            watched.union_with(&self.player_vision_frame(player.id));
        }
        watched
    }

    /// One more camp for a running world, on the open plot farthest from every
    /// camp there has been, cleared ones included. From turn 2 the game rolls
    /// for a region (`RandCalls.csv`), but 45 of 67 rolls had only one to choose
    /// and none more than five. Of 32 logged camps the median stood on one of
    /// the three farthest plots.
    fn spawn_camp(&mut self, watched: &TileBits) {
        let open: Vec<Pos> = self
            .barbarian_camp_plots(watched)
            .into_iter()
            .filter(|pos| Self::barbarian_camp_can_stand_on(&self.map.tiles[pos]))
            .collect();
        let steps = self.steps_from_a_camp();
        let far = |pos: &Pos| {
            let index = self.map.tiles.index_of(*pos);
            index.map_or(u32::MAX, |index| steps[index])
        };
        let Some(farthest) = open.iter().map(far).max() else {
            return;
        };
        let best: Vec<Pos> = open
            .into_iter()
            .filter(|pos| far(pos) == farthest)
            .collect();
        let pos = best[self.rng.below(best.len())];
        self.seat_barbarian_camp(pos);
    }

    /// Steps from every tile to the nearest plot a camp has ever stood on, by
    /// tile index. One sweep of the map, because a globe answers a long
    /// `wdist` with a path search.
    fn steps_from_a_camp(&self) -> Vec<u32> {
        let mut steps = vec![u32::MAX; self.map.tiles.len()];
        let mut edge: Vec<Pos> = self.barb_camp_sites.keys().copied().collect();
        for site in &edge {
            if let Some(index) = self.map.tiles.index_of(*site) {
                steps[index] = 0;
            }
        }
        let mut step = 0;
        while !edge.is_empty() {
            step += 1;
            let mut next = Vec::new();
            for pos in edge {
                for near in self.nbrs(pos) {
                    if let Some(index) = self.map.tiles.index_of(near) {
                        if steps[index] == u32::MAX {
                            steps[index] = step;
                            next.push(near);
                        }
                    }
                }
            }
            edge = next;
        }
        steps
    }

    /// `Improvement_ValidFeatures` for the camp, which has no
    /// `Improvement_ValidResources` row: none of 113 camps seen in live games
    /// sat on a resource.
    fn barbarian_camp_can_stand_on(tile: &Tile) -> bool {
        tile.resource.is_none()
            && tile.feature.as_deref().is_none_or(|feature| {
                matches!(
                    feature,
                    "forest"
                        | "jungle"
                        | "marsh"
                        | "floodplains"
                        | "grassland_floodplains"
                        | "plains_floodplains"
                        | "volcanic_soil"
                )
            })
    }

    /// Seat one camp at setup, given what the world can already see. Setup places a
    /// third of the target in one go and nothing moves between those
    /// placements, so it works the sight out once and passes it in rather
    /// than re-sweeping the whole world per camp — the difference between one
    /// visibility pass and twenty on a globe seating twenty-one civilizations.
    pub(super) fn spawn_camp_unwatched(&mut self, watched: &TileBits) {
        let cands = self.barbarian_camp_plots(watched);
        if cands.is_empty() {
            return;
        }
        // One draw over every open plot, then the first plot from there a camp
        // can stand on. Filtering before the draw would change which index
        // every camp rolls, and so move the camps of every seeded world.
        let first = self.rng.below(cands.len());
        let Some(pos) = (0..cands.len())
            .map(|step| cands[(first + step) % cands.len()])
            .find(|pos| Self::barbarian_camp_can_stand_on(&self.map.tiles[pos]))
        else {
            return;
        };
        self.seat_barbarian_camp(pos);
    }

    /// Every plot that keeps the shipped floors and that nobody is looking at.
    /// What stands on the plot is `barbarian_camp_can_stand_on`'s question.
    fn barbarian_camp_plots(&self, watched: &TileBits) -> Vec<Pos> {
        // The shipped placement floors: 4 tiles from any city, 7 from another
        // camp. Both are clearance radii, so they are read off a disk around
        // each city and camp rather than measured from every tile on the map.
        // The distinction is the whole cost of the routine on a globe: a flat
        // map answers `wdist` with arithmetic, but a sphere past its cached
        // ring answers with an A* search of the world, and asking that once
        // per land tile per city never finished. A land-heavy globe seating 30
        // civilizations hung in setup, before turn one, because a third of the
        // camp target is placed there. A disk of radius 3 or 6 stays inside
        // the sphere's precomputed rings, so it is a table lookup either way.
        let tiles = self.map.tiles.values().as_slice();
        let tile_count = tiles.len();
        let mut blocked = TileBits::with_capacity(tile_count);
        blocked.union_with(watched);
        // A full civilization's cities: a city-state keeps no distance.
        for city in self
            .cities
            .values()
            .filter(|city| self.players[city.owner].is_major())
        {
            self.map
                .for_each_disk(city.pos, BARBARIAN_CAMP_MINIMUM_DISTANCE_CITY - 1, |pos| {
                    if let Some(idx) = self.map.tiles.index_of(pos) {
                        blocked.insert(idx);
                    }
                });
        }
        // A civilization that has not founded yet is still a civilization. At
        // setup every major is a Settler standing on the plot that becomes its
        // capital next turn and only the city-states hold cities, so a floor
        // measured from cities alone left the starts — the one place on the
        // map a camp must never be — guarded by nothing but a Settler's own
        // sight, and opening camps duly landed three tiles off them. A Settler
        // in the field is a city that has not happened yet, and it clears the
        // same four tiles.
        let settler = crate::name!("settler");
        for unit in self.units.values() {
            if unit.kind == settler && !self.players[unit.owner].is_barbarian {
                self.map
                    .for_each_disk(unit.pos, BARBARIAN_CAMP_MINIMUM_DISTANCE_CITY - 1, |pos| {
                        if let Some(idx) = self.map.tiles.index_of(pos) {
                            blocked.insert(idx);
                        }
                    });
            }
        }
        for &camp in self.barb_camps.keys() {
            self.map.for_each_disk(
                camp,
                BARBARIAN_CAMP_MINIMUM_DISTANCE_ANOTHER_CAMP - 1,
                |pos| {
                    if let Some(idx) = self.map.tiles.index_of(pos) {
                        blocked.insert(idx);
                    }
                },
            );
        }
        // And the rule that decides where a camp may be at all: nowhere any
        // non-Barbarian unit or city is looking. A camp is seated in the fog
        // and found by exploring; it is never watched into existence next to
        // a Warrior standing in the open, which is what a placement that only
        // measured distance to *cities* allowed. It is also what keeps the
        // world's camp count honest as the map fills — Civ VI seats fewer
        // camps late not because it wants to but because there is less dark
        // ground left to seat them on.
        let flags = super::player_view::TerrainFlagsTable::get(&self.rules);
        let terrain_flags = &flags.terrain_flags;
        let impassable_feature = &flags.impassable_feature;
        let mut cands: Vec<Pos> = Vec::new();
        for (w_idx, &b_word) in blocked.words().iter().enumerate() {
            let base = w_idx << 6;
            if base >= tile_count {
                break;
            }
            let mut open = !b_word;
            if base + 64 > tile_count {
                open &= (1u64 << (tile_count - base)) - 1;
            }
            while open != 0 {
                let tz = open.trailing_zeros() as usize;
                open &= open - 1;
                let idx = base + tz;
                let t = &tiles[idx];
                if t.owner_city.is_some()
                    || t.improvement.is_some()
                    || self.city_by_pos.get_index(idx).is_some()
                    || !self.occ.get_index(idx).is_empty()
                {
                    continue;
                }
                let tf = terrain_flags
                    .get(t.terrain.id() as usize)
                    .copied()
                    .unwrap_or(0);
                if (tf & super::player_view::VIEW_T_WATER) != 0 {
                    continue;
                }
                if t.feature.is_some_and(|f| {
                    impassable_feature
                        .get(f.id() as usize)
                        .copied()
                        .unwrap_or(false)
                }) {
                    continue;
                }
                let passable = if (tf & super::player_view::VIEW_T_UNKNOWN) != 0 {
                    t.assumed_traversable
                } else {
                    (tf & super::player_view::VIEW_T_PASSABLE) != 0
                };
                if !passable {
                    continue;
                }
                cands.push(t.pos);
            }
        }
        cands
    }

    fn seat_barbarian_camp(&mut self, pos: Pos) {
        self.map.tiles.get_mut(&pos).unwrap().improvement = Some(crate::name!("barbarian_camp"));
        match self.founding_tribe(pos) {
            BarbarianTribe::Naval => {
                self.barb_naval_camps.insert(pos);
            }
            BarbarianTribe::Melee if self.horses_near(pos).next().is_some() => {
                self.barb_foot_camps.insert(pos);
            }
            _ => {}
        }
        self.barb_camps.insert(pos, self.turn + 2);
        self.barb_camp_sites.insert(pos, self.turn);
        self.wind_the_first_recruit_clock(pos);
        self.spawn_barbarian_camp_units(pos);
    }

    /// The outpost assignment held by a barbarian unit. Scouts, standing
    /// guards, and raiders all use the same durable home relationship; callers
    /// may still supply a legacy nearest-camp fallback for an old save that
    /// predates raider assignments.
    pub(crate) fn barbarian_unit_home(&self, uid: u32) -> Option<Pos> {
        self.barb_camp_guards
            .iter()
            .find_map(|(camp, guard)| (*guard == uid).then_some(*camp))
            .or_else(|| self.barb_scout_homes.get(&uid).copied())
            .or_else(|| self.barb_raider_homes.get(&uid).copied())
    }

    /// `BarbarianAttackForces` supplies one melee attacker below Warlord,
    /// two melee plus one ranged unit through Emperor, and three melee plus
    /// two ranged units at Immortal and Deity. The difficulty data carries
    /// those three force bands as 0.5, 1.0, and 1.5 respectively — read from
    /// the barbarian seat's own rung (`barbarian_spec`), not the majors'.
    pub(super) fn barbarian_raid_force_size(&self) -> usize {
        match self.barbarian_spec().barb_force_scale {
            scale if scale <= 0.5 => 1,
            scale if scale <= 1.0 => 3,
            _ => 5,
        }
    }

    pub(super) fn barbarian_raid_ranged_size(&self) -> usize {
        self.barbarian_raid_force_size() / 2
    }

    pub(super) fn barbarian_scout_phase(&mut self, bpid: usize) {
        self.barb_scout_homes.retain(|unit, camp| {
            self.units
                .get(unit)
                .is_some_and(|scout| scout.owner == bpid)
                && self.barb_camps.contains_key(camp)
        });
        self.barb_scout_targets.retain(|unit, _| {
            self.units
                .get(unit)
                .is_some_and(|scout| scout.owner == bpid)
        });
        // Only the recon unit assigned to an outpost searches and reports.
        // Later-raised Scouts are ordinary raiders, while a naval camp's
        // Galley occupies this same role on water.
        let scouts: Vec<u32> = self.barb_scout_homes.keys().copied().collect();
        for unit in scouts {
            let position = self.units[&unit].pos;
            let Some(home) = self.barb_scout_homes.get(&unit).copied().or_else(|| {
                self.barb_camps
                    .keys()
                    .min_by_key(|camp| self.wdist(position, **camp))
                    .copied()
            }) else {
                continue;
            };
            self.barb_scout_homes.insert(unit, home);
            if let Some(prize) = self.barbarian_scout_prize(unit) {
                self.relocate(unit, prize);
                self.resolve_entered_units(unit, prize);
                continue;
            }
            if !self.barb_scout_targets.contains_key(&unit) {
                let visible = self.unit_visible_tiles(unit);
                // ★★★★★ A SETTLER WALKING PAST A CAMP WAS NOT A SIGHTING, SO
                // NOTHING A CAMP EVER DID WAS TRIGGERED BY THE THING WORTH
                // RAIDING.
                //
                // Only a CITY could be reported, so a camp's entire raid
                // throughput was one Scout's round trip to a settlement and
                // back — and an empire's walkers, which is what a
                // Civilization VI barbarian actually takes, were invisible to
                // the pipeline that decides whether a camp raises anybody at
                // all. MEASURED with the report as cities-only, `ai_eval`
                // 72 seat-games an arm at 6p/150t/online: 0.47 civilians lost
                // to barbarians per game, against 8 Settlers in 104 turns on
                // the live Civilization VI seat — a seventeen-fold gap that
                // no tuning value inside the alert window can close, because
                // the window mostly never opens near an expanding empire.
                //
                // A Civilization VI Scout reports what it SEES. So does this
                // one now: the nearest visible major settlement or unit,
                // whichever is closer. Everything downstream is unchanged —
                // the Scout still has to walk home before the camp is
                // alerted, the alert still expires, and the party size still
                // comes from the difficulty band.
                let city = self
                    .cities
                    .values()
                    .filter(|city| {
                        let owner = &self.players[city.owner];
                        owner.alive && !owner.is_minor && !owner.is_barbarian
                    })
                    .filter(|city| visible.contains(&city.pos))
                    .map(|city| (self.wdist(position, city.pos), city.pos));
                // A Scout that has to walk home before anything happens cannot
                // chase; the sighting is a REPORT, and the position it carries
                // is where our people were standing when it saw them.
                let quarry = self
                    .units
                    .values()
                    .filter(|other| {
                        let owner = &self.players[other.owner];
                        owner.alive && !owner.is_minor && !owner.is_barbarian
                    })
                    .filter(|other| visible.contains(&other.pos))
                    .map(|other| (self.wdist(position, other.pos), other.pos));
                if let Some((_, target)) = city.chain(quarry).min() {
                    self.barb_scout_targets.insert(unit, target);
                }
            }
            if let Some(target) = self.barb_scout_targets.get(&unit).copied() {
                if self.wdist(position, home) <= 1 {
                    // A raid keeps the target it set out for. News that comes
                    // in during one waits at the camp until it is over.
                    if self.barb_alerted_until.contains_key(&home) {
                        continue;
                    }
                    self.barb_camp_targets.insert(home, target);
                    self.barb_scout_targets.remove(&unit);
                    continue;
                }
                self.barbarian_scout_walks(unit, home, 1);
                continue;
            }

            // An unalerted Scout actively searches toward the nearest major
            // settlement until it reaches sight range, then reports home.
            let sight = self.unit_sight(unit);
            let nearest = self
                .cities
                .values()
                .filter(|city| {
                    let owner = &self.players[city.owner];
                    owner.alive && !owner.is_minor && !owner.is_barbarian
                })
                .min_by_key(|city| (self.wdist(position, city.pos), city.id))
                .map(|city| city.pos);
            if let Some(target) = nearest {
                self.barbarian_scout_walks(unit, target, sight);
            }
        }
    }

    /// A Scout walks toward `to` for its whole turn, not one tile of it: live
    /// Scouts cover two or three tiles on 39% of the turns they are watched.
    fn barbarian_scout_walks(&mut self, scout: u32, to: Pos, stop_range: i32) {
        let mut left = self.unit_max_moves(scout);
        let mut first = true;
        while let Some(step) = self.route_step(scout, to, stop_range) {
            let cost = self.unit_step_cost(scout, self.units[&scout].pos, step);
            // The first step is always allowed, as for any unit with its full
            // movement. One that costs nothing would never end the turn.
            if !first && (cost > left || cost <= 0.0) {
                return;
            }
            self.relocate(scout, step);
            // It takes a Builder or Settler it walks onto, and stops there.
            let owner = self.units[&scout].owner;
            let here = self.unit_ids_at(step).iter();
            if here.into_iter().any(|id| self.units[id].owner != owner) {
                self.resolve_entered_units(scout, step);
                return;
            }
            left -= cost;
            first = false;
        }
    }

    /// ★ A BARBARIAN SCOUT TAKES THE WALKER BESIDE IT (2026-12-14).
    ///
    /// The scout phase moves its recon by `relocate`, which has no capture
    /// hook, so a native barbarian scout walked past an undefended Settler
    /// standing next to it. Civilization VI's do not: run
    /// civvis-20260828T122324Z shows a barbarian scout standing on our
    /// captured Settler at (46,25) on t22 and taking three more by t35, six of
    /// that day's twenty-four captures; the live ledger still files 5 of its
    /// 152 Deity captures since 2026-12-01 under `barbarian-scout`
    /// (`tools/civ6_settler_captures.py`). The live seat already prices a
    /// scout as a capture threat (`live-barbarian-scouts-capture`, a
    /// host-only gene on in every native seat), so on the Deity proxy that
    /// gene paid for caution against a threat the simulator never carried
    /// out: in 203 games withholding it gave the measured seat +0.87 pp of
    /// score share (z 2.7) and 1.3 more cities.
    ///
    /// The tile beside the scout holding an undefended Settler (first) or
    /// Builder of a non-barbarian player, on passable land and not a city, in
    /// coordinate order among equals. Undefended: no military unit of another
    /// player stands on it, which is what `resolve_entered_units` takes.
    /// Unconditional: a simulator gap, not a strategy (operator 2026-12-13,
    /// "we very much want the simulator to reflect live games").
    ///
    /// A naval camp's Galley scouts too, and takes nothing here: the prize
    /// stands on land, where a ship cannot go. It used to sail in after it.
    fn barbarian_scout_prize(&self, unit: u32) -> Option<Pos> {
        let scout = self.units.get(&unit)?;
        if self.rules.units[scout.kind].domain.as_deref() == Some("sea") {
            return None;
        }
        let owner = scout.owner;
        self.nbrs(scout.pos)
            .into_iter()
            .filter(|tile| {
                self.city_at(*tile).is_none()
                    && self
                        .map
                        .get(*tile)
                        .is_some_and(|t| self.rules.is_passable(t) && !self.rules.is_water(t))
            })
            .filter_map(|tile| {
                let here = self.unit_ids_at(tile);
                let guarded = here.iter().any(|id| {
                    let other = &self.units[id];
                    other.owner != owner && self.rules.units[other.kind].class == "military"
                });
                if guarded {
                    return None;
                }
                here.iter()
                    .filter_map(|id| {
                        let other = &self.units[id];
                        if other.owner == owner || self.players[other.owner].is_barbarian {
                            return None;
                        }
                        match other.kind.as_str() {
                            "settler" => Some(0),
                            "builder" => Some(1),
                            _ => None,
                        }
                    })
                    .min()
                    .map(|rank| (rank, tile))
            })
            .min()
            .map(|(_, tile)| tile)
    }

    /// The tribe of a camp founded here now. The game asks the three
    /// `BarbarianTribes` rows in turn and rolls nothing:
    ///
    /// * `TRIBE_NAVAL` takes the shore (`IsCoastal`): any ground of a landmass
    ///   under [`BARBARIAN_NAVAL_ISLE`] tiles, and elsewhere a tile with more
    ///   than three neighbours a ship can enter, not all of them lake;
    /// * `TRIBE_CAVALRY` takes a place with Horses nobody owns within
    ///   `ResourceRange`;
    /// * `TRIBE_MELEE` takes the rest.
    fn founding_tribe(&self, camp: Pos) -> BarbarianTribe {
        if self.on_a_barbarian_shore(camp) {
            BarbarianTribe::Naval
        } else if self
            .horses_near(camp)
            .any(|horses| self.map.tiles[&horses].owner_city.is_none())
        {
            BarbarianTribe::Cavalry
        } else {
            BarbarianTribe::Melee
        }
    }

    fn on_a_barbarian_shore(&self, camp: Pos) -> bool {
        let areas = self.founding_land_areas();
        if let Some(area) = self.map.tiles.index_of(camp).map(|slot| areas[slot]) {
            let isle = areas.iter().filter(|other| **other == area);
            if area != 0 && isle.take(BARBARIAN_NAVAL_ISLE).count() < BARBARIAN_NAVAL_ISLE {
                return true;
            }
        }
        let lake = crate::name!("lake");
        let (mut open, mut sea) = (0, false);
        for tile in self.nbrs(camp).into_iter().filter_map(|n| self.map.get(n)) {
            if self.rules.is_water(tile) && self.rules.is_passable(tile) {
                open += 1;
                sea |= tile.terrain != lake;
            }
        }
        open > 3 && sea
    }

    /// The Horses within `TRIBE_CAVALRY`'s `ResourceRange` of a camp.
    fn horses_near(&self, camp: Pos) -> impl Iterator<Item = Pos> + '_ {
        let horses = crate::name!("horses");
        self.wdisk(camp, BARBARIAN_CAVALRY_RESOURCE_RANGE)
            .into_iter()
            .filter(move |position| {
                let tile = self.map.get(*position);
                tile.is_some_and(|tile| tile.resource == Some(horses))
            })
    }

    /// Which tribe a camp belongs to, as it was founded
    /// ([`Self::founding_tribe`]).
    pub(crate) fn barbarian_camp_tribe(&self, camp: Pos) -> BarbarianTribe {
        if self.barb_naval_camps.contains(&camp) {
            BarbarianTribe::Naval
        } else if !self.barb_foot_camps.contains(&camp) && self.horses_near(camp).next().is_some() {
            BarbarianTribe::Cavalry
        } else {
            BarbarianTribe::Melee
        }
    }

    /// Whether a unit carries the class a tribe names for this role, read
    /// from the `BarbarianTribes` tag columns and the units' `TypeTags`.
    fn barbarian_role_admits(
        tribe: BarbarianTribe,
        role: BarbarianRole,
        name: &str,
        promotion_class: &str,
    ) -> bool {
        use BarbarianRole as R;
        use BarbarianTribe as T;
        match (tribe, role) {
            // CLASS_RECON.
            (T::Melee | T::Cavalry, R::Recon) => promotion_class == "recon",
            // CLASS_NAVAL_MELEE is the Naval tribe's ScoutTag and MeleeTag.
            (T::Naval, R::Recon | R::Melee) => promotion_class == "naval_melee",
            // CLASS_NAVAL_RANGED tags the raiders as well as the Quadrireme line.
            (T::Naval, R::Ranged) => matches!(promotion_class, "naval_ranged" | "naval_raider"),
            // CLASS_MELEE.
            (T::Melee, R::Melee) => promotion_class == "melee",
            // CLASS_RANGED, which the Ranger also carries. The horse archer's
            // promotion class is ranged, but its tag is CLASS_MOBILE_RANGED.
            (T::Melee, R::Ranged) => {
                (promotion_class == "ranged" && name != "barbarian_horse_archer")
                    || name == "ranger"
            }
            // CLASS_LIGHT_CAVALRY.
            (T::Cavalry, R::Melee) => promotion_class == "light_cavalry",
            // CLASS_MOBILE_RANGED.
            (T::Cavalry, R::Ranged) => {
                matches!(name, "barbarian_horse_archer" | "skirmisher" | "ranger")
            }
        }
    }

    /// The technologies the Barbarians fight with.
    ///
    /// The shipped rule: a technology is theirs once `BARBARIAN_TECH_PERCENT`
    /// of the major civilizations know it (`GlobalParameters.xml:68`,
    /// Value 50), so on a six-major board they learn it with the third major.
    /// Read on 90 live Deity games (2026-12-13,
    /// `tools/civ6_barbarian_field.py`): of 392 Barbarian units first sighted
    /// on a turn when every major's technologies were on the row, 387 (98.7%)
    /// needed a technology three or more of the six majors knew, and 326
    /// (83%) one that four knew. Until that reading this took the first half,
    /// in research order, of the *leading* major's technology count, which
    /// admits 83 of the same 392 (21%): a live camp fields Men-at-Arms and
    /// Crossbowmen by Online turn 50-74 and that rule was still on Swordsmen
    /// at turn 100.
    ///
    /// Dead majors, city-states, the Free Cities and the Barbarians themselves
    /// are not counted. With no major left alive nothing is known by this
    /// half of the rule.
    ///
    /// The other half is the barbarian rung's field clock
    /// (`DifficultySpec::barb_field_techs`): the Barbarians of a Deity table
    /// know what half of five Deity AIs know by that turn, whoever sits at
    /// this board. The clock is in Online turns; a slower speed reaches each
    /// entry proportionally later (`GameSpeed::cost_percent`).
    ///
    /// Sailing, Bronze Working and Shipbuilding are theirs from the start
    /// (`TechSpec::barbarian_free`): live camps sail Quadriremes from turn 15.
    pub(crate) fn barbarian_known_techs(&self) -> BTreeSet<&'static str> {
        let majors: Vec<&Player> = self
            .players
            .iter()
            .filter(|p| p.alive && p.is_major())
            .collect();
        let field = &self.barbarian_spec().barb_field_techs;
        let online_turn = self.turn * 50 / self.game_speed.cost_percent().max(1);
        self.rules
            .techs
            .iter()
            .filter(|(name, spec)| {
                let knowers = majors.iter().filter(|p| p.techs.contains(*name)).count();
                spec.barbarian_free
                    || (knowers > 0 && knowers * 100 >= majors.len() * BARBARIAN_TECH_PERCENT)
                    || field
                        .get(name.as_str())
                        .is_some_and(|turn| *turn <= online_turn)
            })
            .map(|(name, _)| name.as_str())
            .collect()
    }

    /// What a tribe can field in one role: the units of its classes whose
    /// technology the Barbarians know (`barbarian_known_techs`). The two
    /// `UNIT_BARBARIAN_*` riders are nobody else's to build, and a Galley
    /// is always eligible, even before any major has researched Sailing.
    pub(crate) fn barbarian_tribe_pool(
        &self,
        tribe: BarbarianTribe,
        role: BarbarianRole,
    ) -> Vec<Name> {
        let known = self.barbarian_known_techs();
        self.rules
            .units
            .iter()
            .filter(|(name, spec)| {
                spec.class == "military"
                    && (spec.buildable || name.as_str().starts_with("barbarian_"))
                    && spec.unique_to.is_none()
                    && spec.civic.is_none()
                    && Self::barbarian_role_admits(
                        tribe,
                        role,
                        name.as_str(),
                        &spec.promotion_class,
                    )
                    && (name.as_str() == "galley"
                        || spec.tech.as_deref().is_none_or(|tech| known.contains(tech)))
            })
            .map(|(name, _)| *name)
            .collect()
    }

    /// The camp's standing defender is the strongest non-unique anti-cavalry
    /// unit available in the current world era. Unlike the ordinary raider
    /// pool, this deliberately uses era rather than the leaders' researched
    /// techs: a fresh outpost still opens with its era's Spearman/Pikeman.
    fn barbarian_guard_unit(&self) -> Name {
        self.rules
            .units
            .iter()
            .filter(|(_, spec)| {
                spec.class == "military"
                    && spec.buildable
                    && spec.unique_to.is_none()
                    && !matches!(spec.domain.as_deref(), Some("sea") | Some("air"))
                    && spec.promotion_class == "anti_cavalry"
                    && spec.civic.is_none()
                    && spec.tech.as_deref().is_none_or(|tech| {
                        self.rules
                            .techs
                            .get(tech)
                            .is_some_and(|tech| tech.era <= self.world_era)
                    })
            })
            .max_by_key(|(name, spec)| {
                let era = spec
                    .tech
                    .as_deref()
                    .and_then(|tech| self.rules.techs.get(tech))
                    .map_or(0, |tech| tech.era);
                (era, spec.strength.round() as i64, *name)
            })
            .map(|(name, _)| *name)
            .unwrap_or_else(|| crate::name!("spearman"))
    }

    /// A camp's recon: the strongest unit of its tribe's `ScoutTag` it can
    /// field. Live camps open with Scouts and move to Skirmishers and Rangers
    /// as the leaders' technology climbs.
    fn barbarian_recon_unit(&self, tribe: BarbarianTribe) -> Name {
        self.barbarian_tribe_pool(tribe, BarbarianRole::Recon)
            .into_iter()
            .max_by_key(|kind| {
                let spec = &self.rules.units[kind.as_str()];
                (spec.strength.max(spec.ranged_strength) as i64, *kind)
            })
            .unwrap_or_else(|| crate::name!("scout"))
    }

    fn choose_barbarian_unit(&mut self, pool: &[Name]) -> Option<Name> {
        if pool.is_empty() {
            return None;
        }
        (0..3)
            .map(|_| pool[self.rng.below(pool.len())])
            .max_by(|a, b| {
                let strength = |kind: &str| {
                    let spec = &self.rules.units[kind];
                    spec.strength.max(spec.ranged_strength) as i64
                };
                strength(a).cmp(&strength(b)).then_with(|| b.cmp(a))
            })
    }

    /// Build the documented melee/ranged mix of a reported raid from the
    /// camp's own tribe. A coastal camp may not have a ranged ship at this
    /// technology, so it falls back to its tribe's other role instead of
    /// stalling the entire party.
    fn choose_barbarian_raid_unit(
        &mut self,
        tribe: BarbarianTribe,
        want_ranged: bool,
    ) -> Option<Name> {
        let (wanted, other) = if want_ranged {
            (BarbarianRole::Ranged, BarbarianRole::Melee)
        } else {
            (BarbarianRole::Melee, BarbarianRole::Ranged)
        };
        let mut pool = self.barbarian_tribe_pool(tribe, wanted);
        if pool.is_empty() {
            pool = self.barbarian_tribe_pool(tribe, other);
        }
        self.choose_barbarian_unit(&pool)
    }

    fn spawn_barbarian_camp_recon(&mut self, kind: &str, owner: usize, camp: Pos) -> Option<u32> {
        let want_sea = self.rules.units[kind].domain.as_deref() == Some("sea");
        self.nbrs(camp).into_iter().find_map(|position| {
            let tile = self.map.get(position)?;
            if !self.rules.is_passable(tile) || self.rules.is_water(tile) != want_sea {
                return None;
            }
            // A camp may raise its next Scout with a Builder beside it. A
            // Trader is on its route and holds no tile.
            if self.city_at(position).is_some()
                || self.unit_ids_at(position).iter().any(|unit| {
                    let unit = &self.units[unit];
                    self.rules.units[unit.kind].class == "military"
                        || (unit.owner != owner && unit.kind != "trader")
                })
            {
                return None;
            }
            Some(self.spawn_unit(kind, owner, position))
        })
    }

    pub(super) fn spawn_barbarian_camp_units(&mut self, camp: Pos) {
        let Some(bpid) = self.barb_pid else {
            return;
        };
        if self.barb_camp_guards.contains_key(&camp) {
            return;
        }
        let guard = self.barbarian_guard_unit();
        let guard_id = self.spawn_unit(guard.as_str(), bpid, camp);
        if let Some(unit) = self.units.get_mut(&guard_id) {
            unit.fortified = true;
            unit.moves_left = 0.0;
            unit.fortify_turns = 1;
            unit.moved = false;
            unit.acted = false;
        }
        self.barb_camp_guards.insert(camp, guard_id);

        let recon_kind = self.barbarian_recon_unit(self.barbarian_camp_tribe(camp));
        let recon = self
            .spawn_barbarian_camp_recon(recon_kind.as_str(), bpid, camp)
            .or_else(|| self.place_new_unit(recon_kind.as_str(), bpid, camp));
        if let Some(unit) = recon {
            self.barb_scout_homes.insert(unit, camp);
        }
    }

    pub(super) fn barbarian_phase(&mut self) {
        let bpid = match self.barb_pid {
            Some(p) => p,
            None => return,
        };
        self.advance_barbarian_raids();
        self.barbarian_camps_recruit(bpid);
        self.barb_naval_camps
            .retain(|camp| self.barb_camps.contains_key(camp));
        self.barb_foot_camps
            .retain(|camp| self.barb_camps.contains_key(camp));
        self.barb_camp_guards.retain(|camp, guard| {
            self.barb_camps.contains_key(camp)
                && self
                    .units
                    .get(guard)
                    .is_some_and(|unit| unit.owner == bpid && unit.pos == *camp)
        });
        self.barb_raider_homes.retain(|unit, camp| {
            self.barb_camps.contains_key(camp)
                && self
                    .units
                    .get(unit)
                    .is_some_and(|raider| raider.owner == bpid)
        });
        self.barbarian_scout_phase(bpid);
        // Setup puts a third of what the world wants on the map before turn one
        // (BARBARIAN_CAMP_FIRST_TURN_PERCENT_OF_TARGET_TO_ADD). From there it
        // gets one more on every turn that finds it short.
        if self.barb_camps.len() < self.barbarian_camp_target() {
            let watched = self.watched_by_the_majors();
            if self.barb_camps.len() < self.barbarian_camps_wanted(&watched) {
                self.spawn_camp(&watched);
            }
        }
        // A reported camp raises exactly its own party. The old global cap
        // let distant, unrelated camps consume the slots that a Scout had just
        // earned for this target, then let the successful camp continue adding
        // units after the party was already complete.
        let force_size = self.barbarian_raid_force_size();
        let ranged_size = self.barbarian_raid_ranged_size();
        // The "Raid City" tree sets a spawn rate of 2 turns at every level, and
        // the game's speed shortens it: a unit a turn on Online.
        let rate = (RAID_SPAWN_RATE * self.game_speed.cost_percent() / 100).max(1);
        let camps: Vec<(Pos, u32)> = self.barb_camps.iter().map(|(p, n)| (*p, *n)).collect();
        self.replace_barbarian_scouts(bpid, &camps);
        for (pos, nxt) in camps {
            if self.turn < nxt || !self.barbarian_raid_gathers(pos) {
                continue;
            }
            let party: Vec<u32> = self
                .barb_raider_homes
                .iter()
                .filter_map(|(unit, home)| (*home == pos).then_some(*unit))
                .collect();
            if party.len() >= force_size {
                continue;
            }
            let ranged = party
                .iter()
                .filter(|unit| {
                    self.units
                        .get(unit)
                        .is_some_and(|raider| self.rules.units[raider.kind].has_ranged_attack())
                })
                .count();
            let melee = party.len().saturating_sub(ranged);
            let want_ranged = ranged < ranged_size && melee >= force_size - ranged_size;
            let tribe = self.barbarian_camp_tribe(pos);
            let Some(utype) = self.choose_barbarian_raid_unit(tribe, want_ranged) else {
                continue;
            };
            if let Some(unit) = self.place_new_unit(utype.as_str(), bpid, pos) {
                self.barb_raider_homes.insert(unit, pos);
                self.barb_camps.insert(pos, self.turn + rate);
                // The camp's own clock starts again after each of them.
                self.wind_the_recruit_clock(pos);
            }
        }
    }

    /// A camp whose Scout is gone raises another, one turn in
    /// `BARBARIAN_SCOUT_REPLACEMENT_ODDS`. Without it a camp that lost its
    /// Scout never raided again: our seat met 1.1 different Scouts a King game
    /// by turn 80 where the live seat meets 3.2 (2.4 with this).
    fn replace_barbarian_scouts(&mut self, bpid: usize, camps: &[(Pos, u32)]) {
        for (pos, _) in camps {
            if self.barb_scout_homes.values().any(|home| home == pos)
                || self.rng.below(BARBARIAN_SCOUT_REPLACEMENT_ODDS) != 0
            {
                continue;
            }
            let kind = self.barbarian_recon_unit(self.barbarian_camp_tribe(*pos));
            if let Some(unit) = self.spawn_barbarian_camp_recon(kind.as_str(), bpid, *pos) {
                self.barb_scout_homes.insert(unit, *pos);
            }
        }
    }

    pub(super) fn maybe_clear_camp(&mut self, uid: u32) {
        let pos = self.units[&uid].pos;
        self.clear_barbarian_camp(uid, pos, false);
    }

    /// Take the camp at `pos` off the map, with everything it was running.
    pub(super) fn remove_barbarian_camp(&mut self, pos: Pos) {
        self.barb_camps.remove(&pos);
        self.barb_naval_camps.remove(&pos);
        self.barb_foot_camps.remove(&pos);
        self.barb_camp_guards.remove(&pos);
        self.barb_alerted_until.remove(&pos);
        self.barb_camp_targets.remove(&pos);
        self.barb_scout_homes.retain(|_, camp| *camp != pos);
        self.barb_raider_homes.retain(|_, camp| *camp != pos);
        let tile = self.map.tiles.get_mut(&pos).unwrap();
        if tile.improvement.as_deref() == Some("barbarian_camp") {
            tile.improvement = None;
        }
    }

    pub(super) fn clear_barbarian_camp(&mut self, uid: u32, pos: Pos, coastal: bool) -> bool {
        let (owner, kind) = {
            let unit = &self.units[&uid];
            (unit.owner, unit.kind)
        };
        if !self.barb_camps.contains_key(&pos)
            || Some(owner) == self.barb_pid
            || self.rules.units[kind].class != "military"
        {
            return false;
        }
        self.remove_barbarian_camp(pos);
        self.leave_in_the_ground(pos, owner, None);
        // `Improvements.DispersalGold` 50, moved by difficulty, then scaled: a
        // logged Online camp paid 25 at Prince, 22 at King, 17 at Immortal.
        self.players[owner].gold +=
            self.one_time_yield(50.0 + self.human_camp_gold(owner) + self.caesar_spoils(owner));
        // Initiation Rites pays for the camp twice, and Gathering Storm's
        // second half is the one a base-game reading misses:
        // `INITIATION_RITES_FAITH_DISPERSAL_MODIFIER`
        // (`EFFECT_ADJUST_PLAYER_FAITH_FROM_DISPERSAL`, Amount 50) is the base
        // game's, and `INITIATION_RITES_HEALING_DISPERSAL_MODIFIER`
        // (`EFFECT_ADJUST_PLAYER_HEALING_FROM_DISPERSAL`, Amount 100) is added
        // by `Expansion2_Beliefs.xml` — "the unit that cleared the Barbarian
        // Outpost heals +100 HP". Neither id is in `Expansion2_RemoveData.xml`.
        self.players[owner].faith +=
            self.pantheon_effect(owner, crate::name!("camp_cleared_faith"));
        let camp_heal = self.pantheon_effect(owner, crate::name!("camp_cleared_heal"));
        if camp_heal > 0.0 {
            if let Some(unit) = self.units.get_mut(&uid) {
                unit.hp = (unit.hp + camp_heal.round() as i32).min(100);
            }
        }
        if coastal {
            let loot = self.promotion_effect(&self.units[&uid], crate::name!("coastal_raid_gold"));
            self.players[owner].gold += self.game_speed.scale(loot);
        }
        let near_city = self
            .cities
            .values()
            .any(|city| city.owner == owner && self.wdist(city.pos, pos) <= 6);
        self.add_historic_moment(
            owner,
            if near_city {
                "MOMENT_BARBARIAN_CAMP_DESTROYED_NEAR_YOUR_CITY"
            } else {
                "MOMENT_BARBARIAN_CAMP_DESTROYED"
            },
        );
        if self.has_ability(owner, "epic_quest") {
            // Epic Quest: a full tribal village reward for the cleared camp.
            self.roll_goody_reward(owner, Some(uid), pos);
        }
        bump(&mut self.players[owner], "camps");
        true
    }

    // ------------------------------------------------------------- queries

    pub(super) fn do_convert_barbarians(&mut self, pid: usize, uid: u32) -> Result<(), String> {
        let apostle = self.own_unit(pid, uid)?;
        if apostle.kind != "apostle"
            || apostle.moves_left <= 0.0
            || apostle.charges <= 0
            || self.promotion_effect(&apostle, crate::name!("convert_barbarians")) <= 0.0
        {
            return Err("Apostle cannot convert Barbarians".into());
        }
        let Some(barbarian) = self.barb_pid else {
            return Err("this game has no Barbarians".into());
        };
        let targets: Vec<u32> = self
            .wdisk(apostle.pos, 1)
            .into_iter()
            .flat_map(|position| self.units_at(position))
            .filter(|other| self.units[other].owner == barbarian)
            .collect();
        if targets.is_empty() {
            return Err("no adjacent Barbarian units".into());
        }
        for target in targets {
            self.transfer_unit_owner(target, pid);
        }
        let apostle = self.units.get_mut(&uid).unwrap();
        apostle.charges -= 1;
        apostle.moves_left = 0.0;
        apostle.acted = true;
        if apostle.charges <= 0 {
            self.remove_unit(uid);
        }
        Ok(())
    }
}

#[cfg(test)]
mod scout_prize_tests;

#[cfg(test)]
mod tribes_tests;

#[cfg(test)]
#[path = "barbarians/camp_tests.rs"]
mod camp_tests;
