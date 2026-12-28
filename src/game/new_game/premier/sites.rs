//! Keep the biased deal when possible. Repair only static grounds for a
//! Premier remap, before any player or starting unit has been placed.
use super::*;
use crate::game::premier_expansion;
use crate::rules::StartPlacement;

#[cfg(test)]
mod tests;

const SEATS: usize = PREMIER_TEAMS.len();

pub(in crate::game::new_game) fn balance(
    g: &Game,
    options: &GameOptions,
    civs: &[String],
    starts: &mut [Pos],
    minors: &[Pos],
) {
    if !options.premier_minor_spacing()
        || options.start_position != StartPosition::Balanced
        || options.map_script == MapScript::EastWest
        || starts.len() != SEATS
        || civs.len() != SEATS
        || minors.len() != 12
    {
        return;
    }
    let mut occupied = [starts as &[Pos], minors].concat();
    let needed = premier_expansion::additional_cities(options.map_script);
    let expandable =
        |plots: &[Pos], i| premier_expansion::sites(g, plots[i], plots, needed).is_some();
    for i in 0..SEATS {
        let at = occupied[i];
        if g.wdisk(at, 2).len() == 19 && expandable(&occupied, i) {
            continue;
        }
        // Stay in the same region. Keep the original if a better spot
        // for this seat would take space away from any other player.
        let keep = mapgen::start_quality(&g.rules, &g.map, at);
        let protected = (0..SEATS)
            .filter(|&j| j != i && expandable(&occupied, j))
            .collect::<Vec<_>>();
        let best = g
            .wdisk(at, 6)
            .into_iter()
            .filter_map(|pos| {
                let tile = &g.map.tiles[&pos];
                if pos == at
                    || tile.continent != g.map.tiles[&at].continent
                    || tile.improvement.is_some()
                    || tile.resource.is_some()
                    || !g.terrain_allows_founding(tile)
                    || g.wdisk(pos, 2).len() != 19
                    || (0..SEATS).any(|j| j != i && g.wdist(pos, occupied[j]) < 10)
                    || minors.iter().any(|&minor| g.wdist(pos, minor) < 7)
                    || !compatible(g, &civs[i], at, pos)
                    || g.wdisk(pos, 3)
                        .iter()
                        .any(|p| g.map.tiles[p].improvement.is_some())
                {
                    return None;
                }
                let quality = mapgen::start_quality(&g.rules, &g.map, pos);
                if quality < keep {
                    return None;
                }
                occupied[i] = pos;
                let fits =
                    expandable(&occupied, i) && protected.iter().all(|&j| expandable(&occupied, j));
                occupied[i] = at;
                fits.then_some((g.wdist(at, pos), std::cmp::Reverse(quality), pos))
            })
            .min();
        if let Some((_, _, pos)) = best {
            occupied[i] = pos;
        }
    }
    starts.copy_from_slice(&occupied[..SEATS]);
    split_continents(g, civs, starts);
}

/// Keep coastal access and any matched start bias. A dry coast needs an
/// actual bank for the river pass which follows this one.
fn compatible(g: &Game, civ: &str, from: Pos, to: Pos) -> bool {
    let water = |pos| g.city_site_water_indexed(pos, g.map.tiles.index_of(pos).unwrap(), false);
    let (fresh, coastal) = water(to);
    let salty = g
        .rules
        .civs
        .get(civ)
        .and_then(|s| s.start_bias.as_ref())
        .is_some_and(|bias| bias.placement == Some(StartPlacement::IAmSalty));
    (!water(from).1 || coastal)
        && (fresh || (coastal && !salty && super::coast::river_bank(g, to).is_some()))
        && (!mapgen::start_answers_bias(&g.rules, &g.map, from, civ)
            || mapgen::start_answers_bias(&g.rules, &g.map, to, civ))
}

fn diverse(g: &Game, starts: &[Pos]) -> bool {
    (0..=1).all(|team| {
        let mut land = PREMIER_TEAMS
            .iter()
            .enumerate()
            .filter(|&(_, &t)| t == team)
            .filter_map(|(i, _)| g.map.tiles[&starts[i]].continent);
        land.next()
            .is_some_and(|first| land.any(|continent| continent != first))
    })
}

/// A swap changes neither the starting tiles nor the lobby order. Pick
/// the closest quality match. Never rename a continent to make a roll pass.
fn split_continents(g: &Game, civs: &[String], starts: &mut [Pos]) {
    if diverse(g, starts) {
        return;
    }
    let mut best = None;
    for a in 0..SEATS {
        for b in a + 1..SEATS {
            let (one, two) = (starts[a], starts[b]);
            if PREMIER_TEAMS[a] == PREMIER_TEAMS[b]
                || g.map.tiles[&one].continent == g.map.tiles[&two].continent
            {
                continue;
            }
            starts.swap(a, b);
            let both = diverse(g, starts);
            starts.swap(a, b);
            if !both || !compatible(g, &civs[a], one, two) || !compatible(g, &civs[b], two, one) {
                continue;
            }
            let quality = |p| mapgen::start_quality(&g.rules, &g.map, p);
            let option = (quality(one).abs_diff(quality(two)), a, b);
            if best.is_none_or(|prior| option < prior) {
                best = Some(option);
            }
        }
    }
    if let Some((_, a, b)) = best {
        starts.swap(a, b);
    }
}
