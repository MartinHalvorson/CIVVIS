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
        for seat in 0..MAJORS {
            let settler = game
                .player_unit_ids(seat)
                .into_iter()
                .find(|id| game.units[id].kind == "settler")
                .ok_or_else(|| format!("FFA seat {seat} has no initial Settler"))?;
            let site = &game.map.tiles[&game.units[&settler].pos];
            if !game.rules.is_water(site) && !game.can_found_city(settler) {
                return Err(format!("no legal land start for FFA seat {seat}"));
            }
        }
        Ok(game)
    }
}

/// A passable wonder can win the terrain lottery but cannot host a city.
/// Before adding coastal rivers and moving deposits, look for a nearby
/// legal plot on the same continent. Keep sea starts, normal land starts
/// and the other majors' space. A deposit on a new site is cleared in the
/// usual resource pass. It cannot influence the choice of plot.
pub(super) fn check_land_sites(game: &Game, sites: &mut [Pos]) {
    for seat in 0..sites.len() {
        let at = sites[seat];
        let center = &game.map.tiles[&at];
        if game.rules.is_water(center) || game.terrain_allows_founding(center) {
            continue;
        }
        let coast = game.city_site_water(seat, at).1;
        let replacement = game
            .wdisk(at, 2)
            .into_iter()
            .filter(|&pos| {
                let tile = &game.map.tiles[&pos];
                tile.continent == center.continent
                    && tile.improvement.is_none()
                    && game.terrain_allows_founding(tile)
                    && sites.iter().enumerate().all(|(other, &site)| {
                        seat == other || game.wdist(pos, site) >= 10.min(game.wdist(at, site))
                    })
            })
            .max_by_key(|&pos| {
                (
                    std::cmp::Reverse(game.wdist(at, pos)),
                    game.has_full_opening_water(seat, pos),
                    game.city_site_water(seat, pos).1 == coast,
                    game.map.tiles[&pos].terrain == center.terrain,
                    pos,
                )
            });
        if let Some(pos) = replacement {
            sites[seat] = pos;
        }
    }
}
