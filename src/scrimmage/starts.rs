//! Record the actual start sites before anyone moves. The review is never fed to a player.
use super::{json, BTreeSet, Game, Value, SEATS};

type Site = (i32, i32);

fn settler(game: &Game, seat: usize) -> Result<Site, String> {
    game.player_unit_ids(seat)
        .into_iter()
        .map(|id| &game.units[&id])
        .find(|unit| unit.kind == "settler")
        .map(|unit| unit.pos)
        .ok_or_else(|| format!("no starting settler at seat {seat}"))
}

pub(super) fn review(game: &Game, players: usize) -> Result<Value, String> {
    let sites = (0..players)
        .map(|id| settler(game, id))
        .collect::<Result<Vec<_>, _>>()?;
    let cities: Vec<_> = game
        .players
        .iter()
        .filter(|p| p.is_city_state())
        .map(|p| match game.player_city_ids(p.id).as_slice() {
            [] => settler(game, p.id),
            [id] => Ok(game.cities[id].pos),
            _ => Err(format!("multiple cities for minor seat {}", p.id)),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut report = json!({"settlers":sites, "city_states":cities.len()});
    if players != SEATS.len() {
        return Ok(report);
    }
    let mut flags = Vec::new();
    if cities.len() != 12 {
        flags.push(json!({"issue":"city_state_count","actual":cities.len()}));
    }
    let mut expansion = Vec::with_capacity(players);
    let needed = super::expansion::additional_cities(game.map_script);
    let mut occupied = sites.clone();
    occupied.extend_from_slice(&cities);
    let mut continents = [BTreeSet::new(), BTreeSet::new()];
    for (seat, &at) in sites.iter().enumerate() {
        if game.map_script == civvis::setup::MapScript::EastWest {
            let x = civvis::hex::axial_to_offset(at.0, at.1).0;
            let west = SEATS[seat] == game.seed as usize % 2;
            if !civvis::mapgen::in_east_west_band(game.map.width, x, west, seat < 4) {
                flags.push(json!({"issue":"east_west_band","seat":seat,"west":west,"x":x}));
            }
            if !super::GameOptions::east_west_eligible(&game.rules, seat, &game.players[seat].civ) {
                flags.push(json!({"issue":"east_west_leader","seat":seat}));
            }
        }
        let tile = &game.map.tiles[&at];
        continents[SEATS[seat]].insert(tile.continent);
        for (other, &start) in sites[..seat].iter().enumerate() {
            let distance = game.wdist(at, start);
            if distance <= 9 {
                flags.push(json!({"issue":"major_distance","seats":[other,seat],"tiles":distance}));
            }
        }
        for &city in &cities {
            let distance = game.wdist(at, city);
            if distance <= 6 {
                flags.push(
                    json!({"issue":"city_state_distance","seat":seat,"city":city,"tiles":distance}),
                );
            }
        }
        if game.wdisk(at, 2).len() < 19 {
            flags.push(json!({"issue":"incomplete_rings","seat":seat}));
        }
        if !game.has_full_opening_water(seat, at) {
            flags.push(json!({"issue":"review_housing","seat":seat}));
        }
        let routes = super::expansion::sites(game, at, &occupied, needed);
        if routes.is_none() {
            flags.push(json!({"issue":"review_expansion","seat":seat,"cities":needed+1}));
        }
        expansion.push(routes);
    }
    report["expansion"] = json!(expansion);
    for (team, set) in continents.iter().enumerate() {
        if set.len() == 1 && !set.contains(&None) {
            flags.push(json!({"issue":"single_continent","team":team}));
        }
    }
    let wonders: BTreeSet<_> = game
        .map
        .tiles
        .values()
        .filter_map(|tile| tile.feature.as_deref())
        .filter(|name| game.rules.features[*name].natural_wonder)
        .collect();
    report["natural_wonders"] = json!(wonders);
    for name in wonders
        .into_iter()
        .filter(|name| super::EXCLUDED.contains(name))
    {
        flags.push(json!({"issue":"excluded_wonder","name":name}));
    }
    report["pl6_review"] = json!(flags);
    Ok(report)
}
