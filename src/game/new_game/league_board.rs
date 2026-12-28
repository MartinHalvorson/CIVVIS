//! Materialize a recorded private BBM opening. Resolve the board before
//! founding any city or granting any player sight. In particular, never
//! generate and then paint over a random world's discoveries and memories.
use super::*;
use crate::mirror::{Resolved, Vocabulary, CITY_STATES_NAMED_UNLIKE_THEIR_ID};
use crate::setup::{PREMIER_EXCLUSIONS, PREMIER_TEAMS};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

const FIELDS: [&str; 10] = [
    "terrain",
    "feature",
    "resource",
    "quantity",
    "continent",
    "rivers",
    "cliffs",
    "flags",
    "lowland",
    "improvement",
];

#[derive(Deserialize)]
struct Cell(
    String,
    Option<String>,
    Option<String>,
    u16,
    i32,
    u8,
    u8,
    u8,
    i8,
    Option<String>,
);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Opening {
    format: String,
    board: String,
    map: String,
    width: i32,
    height: i32,
    wrap_x: bool,
    map_seed: u64,
    game_seed: u64,
    teams: [usize; 8],
    leaders: [String; 8],
    starts: [[i32; 2]; 8],
    minors: BTreeMap<String, [i32; 2]>,
    minor_seats: [(usize, String); 12],
    wonders: Vec<String>,
    fields: [String; 10],
    tiles: Vec<Cell>,
}

fn translated(
    host: &str,
    prefix: &str,
    resolved: Resolved<Name>,
    exists: impl Fn(&str) -> bool,
) -> Result<Name, String> {
    if let Resolved::Known(id) = resolved {
        if exists(id.as_str()) {
            return Ok(id);
        }
    }
    // BBM wonders and BBG Expanded resources use their own type suffixes.
    // Check the loaded rules before interning a name from an external file.
    if let Some(short) = host.strip_prefix(prefix) {
        let id = short.to_ascii_lowercase();
        if exists(&id) {
            return Ok(Name::new(&id));
        }
    }
    Err(format!("no CPL rules for {host}"))
}

impl Cell {
    fn install(&self, target: &mut Tile, rules: &Rules) -> Result<(), String> {
        let Self(
            terrain,
            feature,
            resource,
            amount,
            continent,
            river,
            cliff,
            flags,
            band,
            improvement,
        ) = self;
        let vocab = Vocabulary::embedded();
        let Resolved::Known((kind, hills)) = vocab.terrain(terrain) else {
            return Err(format!("unknown terrain {terrain}"));
        };
        if *continent < -1
            || *continent > 255
            || *river > 7
            || *cliff > 7
            || *flags > 31
            || !(-1..=2).contains(band)
            || *amount != u16::from(resource.is_some())
        {
            return Err("invalid plot attributes".into());
        }
        let lake = flags & 2 != 0;
        if lake && flags & 8 == 0 {
            return Err("lake marked as land".into());
        }
        target.terrain = if lake { crate::name!("lake") } else { kind };
        target.hills = hills;
        target.feature = feature
            .as_deref()
            .map(|f| {
                translated(f, "FEATURE_", vocab.feature(f), |k| {
                    rules.features.contains_key(k)
                })
            })
            .transpose()?;
        target.resource = resource
            .as_deref()
            .map(|r| {
                translated(r, "RESOURCE_", vocab.resource(r), |k| {
                    rules.resources.contains_key(k)
                })
            })
            .transpose()?;
        target.improvement = match improvement.as_deref() {
            None => None,
            Some("IMPROVEMENT_GOODY_HUT") => Some(crate::name!("goody_hut")),
            Some(other) => return Err(format!("unsupported opening improvement {other}")),
        };
        target.continent = (*continent >= 0).then_some(*continent as usize);
        target.coastal_lowland = (*band + 1) as u8;
        target.riverside = flags & 1 != 0;
        if rules.is_water(target) != (flags & 8 != 0) {
            return Err("lake, land or sea identity changed".into());
        }
        Ok(())
    }
}

impl Opening {
    fn check(&self, options: &GameOptions) -> Result<(), String> {
        let dimensions = if self.map == "rich_riverlands" {
            (74, 46)
        } else {
            (84, 54)
        };
        if self.format != "cpl-bbm-board-1"
            || self.fields != FIELDS
            || (self.width, self.height) != dimensions
            || self.tiles.len() != (self.width * self.height) as usize
            || !self
                .board
                .strip_prefix(&format!("{}x{}/", self.width, self.height))
                .is_some_and(|s| s.parse::<u32>().is_ok())
        {
            return Err("invalid private BBM grid".into());
        }
        if self.map != options.map_script.id()
            || self.map_seed != options.seed
            || self.game_seed != options.seed
            || options.map_topology != MapTopology::Flat
            || options.base_ruleset != BaseRuleset::CplPractice
            || options.turn_structure != TurnStructure::Simultaneous
            || self.teams != PREMIER_TEAMS
            || (options.width, options.height) != dimensions
            || options.world_age != WorldAge::New
            || options.start_position != StartPosition::Balanced
            || options.excluded_natural_wonders != PREMIER_EXCLUSIONS
            || !options.human_seats.is_empty()
            || !options.game_modes.is_empty()
            || options.mercy_rule.is_some()
            || options.required_victory_types != 1
            || options.max_turns != GameSpeed::Online.turn_limit()
            || options.victory_conditions != VictoryConditions::default()
            || options.ai_yield_rung.is_some()
            || options.ai_yield_curve.is_some()
            || options.ai_space_project_cost_pct.is_some()
            || options.ai_late_science_pct.is_some()
            || options.ai_space_tech_floor.is_some()
            || options.ai_luxury_sale_pct.is_some()
            || options.teams != self.teams.map(Some)
            || options.players != 8
            || options.city_states != 12
            || options.leader_pool != LeaderPool::Civ6
            || options.barbarians
            || options.speed != GameSpeed::Online.id()
            || options.start_era != 0
            || options.disaster_intensity != 0
            || options.difficulty != "prince"
            || (0..8).any(|i| options.seat_cheat_levels.get(&i) != Some(&0))
        {
            return Err("opening and Premier lobby disagree".into());
        }
        if options.civs != self.leaders || self.leaders.iter().collect::<BTreeSet<_>>().len() != 8 {
            return Err("opening and drafted seats disagree".into());
        }
        for id in &self.leaders {
            if leaders::of_type(id).is_none() {
                return Err(format!("unsupported Premier leader {id}"));
            }
        }
        Ok(())
    }

    fn world(&self, rules: &Rules, excluded: &[&str]) -> Result<WorldMap, String> {
        let mut map = if self.wrap_x {
            WorldMap::new(self.width, self.height)
        } else {
            WorldMap::arena(self.width, self.height)
        };
        let at = |i: usize| hex::offset_to_axial(i as i32 % self.width, i as i32 / self.width);
        let mut wonders = BTreeSet::new();
        for (i, cell) in self.tiles.iter().enumerate() {
            let plot = map.tiles.get_mut(&at(i)).ok_or("plot outside grid")?;
            cell.install(plot, rules)
                .map_err(|why| format!("plot {i}: {why}"))?;
            if let Some(f) = plot.feature.filter(|&f| rules.features[f].natural_wonder) {
                if excluded.contains(&f.as_str()) {
                    return Err(format!("excluded wonder {f}"));
                }
                wonders.insert(cell.1.as_ref().ok_or("missing wonder")?);
            }
        }
        if wonders.is_empty()
            || wonders.len() != self.wonders.len()
            || wonders != self.wonders.iter().collect()
        {
            return Err("natural wonders differ from the host".into());
        }
        // A river mouth that only skirts water gives no river crossing.
        // Match the convention used by the live board mirror.
        for (i, cell) in self.tiles.iter().enumerate() {
            let pos = at(i);
            for dir in 0..3 {
                let bit = 1 << dir;
                if (cell.5 | cell.6) & bit == 0 {
                    continue;
                }
                let Some(next) = map.step(pos, dir) else {
                    continue;
                };
                if cell.5 & bit != 0
                    && !rules.is_water(&map.tiles[&pos])
                    && !rules.is_water(&map.tiles[&next])
                {
                    map.set_river_edge(pos, next, true);
                }
                if cell.6 & bit != 0 {
                    map.set_cliff_edge(pos, next, true);
                }
            }
        }
        // Check movement and housing against the host after both halves
        // of every edge are in place. Impassable plots cannot be settled.
        for (i, cell) in self.tiles.iter().enumerate() {
            let pos = at(i);
            let tile = &map.tiles[&pos];
            let passable = rules.is_passable(tile);
            if passable != (cell.7 & 16 == 0) {
                return Err(format!("plot {i}: passability differs from host"));
            }
            if passable && !rules.is_water(tile) {
                if tile.has_river() != (cell.7 & 1 != 0) {
                    return Err(format!("plot {i}: river differs from host"));
                }
                let fresh = tile.has_river()
                    || map
                        .neighbors(pos)
                        .into_iter()
                        .any(|n| rules.is_fresh_water_source(&map.tiles[&n]));
                if fresh != (cell.7 & 4 != 0) {
                    return Err(format!("plot {i}: fresh water differs from host"));
                }
            }
        }
        Ok(map)
    }

    fn places(
        &self,
        map: &WorldMap,
        rules: &Rules,
    ) -> Result<(Vec<Pos>, Vec<(Pos, String)>), String> {
        let mut occupied = BTreeSet::new();
        let mut check = |[x, y]: [i32; 2]| {
            if !(0..self.width).contains(&x) || !(0..self.height).contains(&y) {
                return Err("start outside recorded world");
            }
            let pos = hex::offset_to_axial(x, y);
            let tile = &map.tiles[&pos];
            if !occupied.insert(pos) || !rules.is_passable(tile) || rules.is_water(tile) {
                return Err("blocked or repeated starting plot");
            }
            Ok(pos)
        };
        let starts = self
            .starts
            .into_iter()
            .map(&mut check)
            .collect::<Result<Vec<_>, _>>()?;
        let mut minors = Vec::new();
        let mut last = 7;
        let mut names = BTreeSet::new();
        for (id, host) in &self.minor_seats {
            if *id <= last || *id >= 64 || self.minors.len() != 12 {
                return Err("unexpected city-state seat order".into());
            }
            last = *id;
            let short = host
                .strip_prefix("CIVILIZATION_")
                .ok_or("bad city-state identifier")?;
            let name = CITY_STATES_NAMED_UNLIKE_THEIR_ID
                .iter()
                .find(|(old, _)| *old == short)
                .map_or_else(|| short.replace('_', " "), |(_, name)| (*name).to_string());
            let entry = rules
                .city_states
                .roster
                .iter()
                .find(|spec| spec.name.eq_ignore_ascii_case(&name))
                .ok_or_else(|| format!("unsupported city-state {host}"))?;
            if !names.insert(&entry.name) {
                return Err("duplicate city-state".into());
            }
            let pos = check(*self.minors.get(host).ok_or("missing city-state")?)?;
            minors.push((pos, entry.name.clone()));
        }
        Ok((starts, minors))
    }
}

impl Game {
    /// Start the simulator from an archived private opening. The caller must
    /// verify the receipt, draft and full lobby before offering this grid.
    pub fn from_premier_board(options: GameOptions, bytes: &[u8]) -> Result<Game, String> {
        if bytes.len() > 2_000_000 {
            return Err("oversized opening grid".into());
        }
        let opening: Opening = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        opening.check(&options)?;
        let leaders = options.leaders_by_name();
        let (options, rules, majors, _) = options.roster_and_rules();
        if leaders.len() != 8 || leaders.iter().any(|(i, l)| majors[*i] != l.civ) {
            return Err("a drafted leader was replaced".into());
        }
        let map = opening.world(&rules, options.excluded_natural_wonders)?;
        let (starts, minors) = opening.places(&map, &rules)?;
        let mut rng = Rng::new(options.seed);
        let moon_deposits = Self::roll_moon_deposits(&rules, &mut rng);
        let mut game = options.empty_board(rules, map, rng);
        game.moon_deposits = moon_deposits.into();
        game.forest_at_start = game.forest_tiles();
        game.name_the_leaders(leaders, &majors);
        game.deploy_majors(&options, &majors, &starts);
        for (pos, name) in minors {
            game.deploy_city_state(pos, name);
        }
        Ok(game.finish_opening(&options))
    }
}

#[cfg(test)]
mod tests;
