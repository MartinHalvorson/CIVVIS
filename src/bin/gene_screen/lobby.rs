//! ⭐ `--lobby world-age=new,start=balanced,resources=abundant,culture=earliest,
//! disasters=1,ground=league` (2027-01-01): the lobby settings a screen plays, where they are not the
//! single-player game's own.
//!
//! **Why.** The filmed series against RHAI plays a lobby of its own
//! (`docs/SERIES.md`), and every screen that judged a rule for it played the
//! single-player defaults instead: a Standard world age, a Standard start,
//! Standard resources, 200 Tourism a visitor and disasters at 2. Over whole
//! filmed maps 43% of the land is Hills, 40% in eight simulated maps of a New
//! world and 31% in the same eight of a Standard one.
//!
//! **What it does.** Each part is optional and sets one lobby row. `culture=
//! earliest` takes its numbers from the league ruleset (`mods/cpl-practice`),
//! which was read back from the mod's own database, and nothing else of it.
//! Without the flag every game plays as it did.
use civvis::game::{Game, GameOptions};
use civvis::mapgen::{MapGround, ResourceProfile};
use civvis::rules::Rules;
use civvis::setup::{BaseRuleset, StartPosition, WorldAge};

/// The lobby rows a screen may set. The default is what every game played
/// before the flag.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lobby {
    world_age: WorldAge,
    start: StartPosition,
    abundant: bool,
    culture_earliest: bool,
    disasters: Option<u8>,
    league_ground: bool,
}

impl Lobby {
    pub fn parse(spec: &str) -> Result<Lobby, String> {
        let mut lobby = Lobby::default();
        let mut seen = Vec::new();
        for part in spec.split(',').map(str::trim) {
            let (key, value) = part
                .split_once('=')
                .ok_or_else(|| format!("{part:?} is not a setting, as in world-age=new"))?;
            let unknown = || format!("{value:?} is no setting of {key}");
            if seen.contains(&key) {
                return Err(format!("{key} is set twice"));
            }
            seen.push(key);
            match key {
                "world-age" => lobby.world_age = WorldAge::from_id(value).ok_or_else(unknown)?,
                "start" => lobby.start = StartPosition::from_id(value).ok_or_else(unknown)?,
                "resources" => {
                    lobby.abundant = match value {
                        "standard" => false,
                        "abundant" => true,
                        _ => return Err(unknown()),
                    }
                }
                "culture" => {
                    lobby.culture_earliest = match value {
                        "standard" => false,
                        "earliest" => true,
                        _ => return Err(unknown()),
                    }
                }
                "ground" => {
                    lobby.league_ground = match value {
                        "shipped" => false,
                        "league" => true,
                        _ => return Err(unknown()),
                    }
                }
                "disasters" => {
                    let level: u8 = value.parse().map_err(|_| unknown())?;
                    if level > 4 {
                        return Err(format!("{level}: disasters run from 0 to 4"));
                    }
                    lobby.disasters = Some(level);
                }
                _ => return Err(format!("{key:?} is no lobby setting")),
            }
        }
        Ok(lobby)
    }

    /// The rows read while the world is made.
    pub fn set(&self, options: &mut GameOptions) {
        options.world_age = self.world_age;
        options.start_position = self.start;
        if self.abundant {
            options.resources = ResourceProfile::CplFfa;
        }
        if self.league_ground {
            options.map_ground = MapGround::League;
        }
        if let Some(level) = self.disasters {
            options.disaster_intensity = level;
        }
    }

    /// The Culture Victory's own numbers, set on the world once it stands.
    pub fn set_rules(&self, world: &mut Game) {
        if !self.culture_earliest {
            return;
        }
        let league = Rules::base(BaseRuleset::CplPractice);
        let rules = world.edit_rules();
        let (to, from) = (&mut rules.parameters, &league.parameters);
        to.tourism_tourism_to_move_citizen = from.tourism_tourism_to_move_citizen;
        to.tourism_base_from_wonder = from.tourism_base_from_wonder;
        to.moon_landing_culture_multiplier = from.moon_landing_culture_multiplier;
        to.great_work_art_lock_time = from.great_work_art_lock_time;
        to.great_work_rates = from.great_work_rates.clone();
        let computers = "computers_boost_all_tourism";
        let row = league.modifiers[computers].clone();
        rules.modifiers.insert(computers.into(), row);
    }

    /// The setting as the header records it: only the rows that were moved, so
    /// a table of defaults reads as a file without the flag.
    pub fn id(&self) -> String {
        let mut parts = Vec::new();
        if !self.world_age.is_standard() {
            parts.push(format!("world-age={}", self.world_age.id()));
        }
        if !self.start.is_standard() {
            parts.push(format!("start={}", self.start.id()));
        }
        if self.abundant {
            parts.push("resources=abundant".into());
        }
        if self.culture_earliest {
            parts.push("culture=earliest".into());
        }
        if let Some(level) = self.disasters {
            parts.push(format!("disasters={level}"));
        }
        if self.league_ground {
            parts.push("ground=league".into());
        }
        parts.join(",")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SERIES: &str =
        "world-age=new,start=balanced,resources=abundant,culture=earliest,disasters=1,ground=league";

    #[test]
    fn the_series_lobby_reads_back_as_it_was_written() {
        let lobby = Lobby::parse(SERIES).unwrap();
        assert_eq!(lobby.id(), SERIES);
        assert_eq!(
            Lobby::parse("world-age=standard").unwrap(),
            Lobby::default()
        );
        assert!(Lobby::default().id().is_empty());
        for bad in [
            "",
            "new",
            "world-age=young",
            "sea=high",
            "disasters=5",
            "start=balanced,start=standard",
        ] {
            assert!(Lobby::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_rows_reach_the_world_and_the_default_moves_nothing() {
        let plain = || GameOptions {
            base_ruleset: BaseRuleset::Bbg,
            ..GameOptions::new(2, 24, 16, 7, 200, 0)
        };
        let lobby = Lobby::parse(SERIES).unwrap();
        let mut options = plain();
        lobby.set(&mut options);
        assert_eq!(options.world_age, WorldAge::New);
        assert_eq!(options.start_position, StartPosition::Balanced);
        assert_eq!(options.resources, ResourceProfile::CplFfa);
        assert_eq!(options.disaster_intensity, 1);
        assert_eq!(options.map_ground, MapGround::League);
        let mut world = Game::new_with(options);
        lobby.set_rules(&mut world);
        let parameters = &world.rules.parameters;
        assert_eq!(parameters.tourism_tourism_to_move_citizen, 150.0);
        assert!(parameters.great_work_rates.is_some());

        let mut options = plain();
        Lobby::default().set(&mut options);
        let (asked, was) = (options.clone(), plain());
        assert_eq!(asked.world_age, was.world_age);
        assert_eq!(asked.start_position, was.start_position);
        assert_eq!(asked.resources, was.resources);
        assert_eq!(asked.map_ground, was.map_ground);
        assert_eq!(asked.disaster_intensity, was.disaster_intensity);
        let mut world = Game::new_with(options);
        Lobby::default().set_rules(&mut world);
        assert_eq!(
            world.rules.parameters.tourism_tourism_to_move_citizen,
            200.0
        );
    }
}
