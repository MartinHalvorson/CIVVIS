//! Ten independent starts on one generated board. Pass the FFA profile
//! before seating anyone, so coastal adjustments and deposits are already
//! in place when the first unit discovers its surroundings.
use super::*;
use crate::setup::PREMIER_MAPS;

#[cfg(test)]
mod tests;

const MAJORS: usize = 10;
const MINORS: usize = 15;

impl Game {
    /// Generate an equal-level private FFA opening. Leave the leader list
    /// empty to draw ten, or give one leader ID per seat in lobby order.
    /// No team formation, observer seat, imported grid or player handicap.
    pub fn new_ffa_practice(
        seed: u64,
        map_script: MapScript,
        leaders: &[String],
    ) -> Result<Game, String> {
        if map_script != MapScript::Highlands && !PREMIER_MAPS.contains(&map_script.id()) {
            return Err(format!("unsupported FFA map {}", map_script.id()));
        }
        if !leaders.is_empty() {
            if leaders.len() != MAJORS {
                return Err("expected a leader for every FFA seat".into());
            }
            let roster = civvis_rules::premier::catalog();
            let mut civs = BTreeSet::new();
            for leader in leaders {
                let civ = roster
                    .civilizations
                    .get(leader)
                    .filter(|_| leaders::of_type(leader).is_some())
                    .ok_or_else(|| format!("unknown FFA leader {leader:?}"))?;
                if !civs.insert(civ) {
                    return Err(format!("repeated civilization {civ}"));
                }
            }
        }
        let size = MapSize::for_players(MAJORS);
        let options = GameOptions {
            base_ruleset: BaseRuleset::CplPractice,
            turn_structure: TurnStructure::Simultaneous,
            map_topology: MapTopology::Flat,
            start_position: StartPosition::Balanced,
            world_age: WorldAge::New,
            map_script,
            speed: GameSpeed::Online.id().into(),
            disaster_intensity: 0,
            barbarians: false,
            randomize_civs: true,
            civs: leaders.to_vec(),
            difficulty: "prince".into(),
            seat_cheat_levels: (0..MAJORS).map(|i| (i, 0)).collect(),
            ..GameOptions::new(
                MAJORS,
                size.width,
                size.height,
                seed,
                GameSpeed::Online.turn_limit(),
                MINORS,
            )
        };
        let game = Self::generate_board(options, Some(DuelTrades::CplFfa));
        if game.players.iter().filter(|p| p.is_major()).count() != MAJORS
            || game.players.iter().filter(|p| p.is_city_state()).count() != MINORS
        {
            return Err("map did not fit the requested FFA table".into());
        }
        Ok(game)
    }
}
