//! Reproduce the private first-round draft after the lobby chooses its map.
//! Every action and seat comes from the same catalog as the Firaxis runner.
use crate::shared_sort::SharedSort;
use civvis_rules::premier::{catalog, Bans, Draft, Step};

#[path = "../../sha256.rs"]
mod sha256;

/// Match tools/civ6_control/cpl_draft.py. Rank each ID just once and use
/// the ID as the tie breaker, independently of the collection order.
pub(super) fn generate(seed: &str, map: &str) -> Draft {
    let roster = catalog();
    let rank = |value: &String| {
        let key = format!("{}\0{seed}\0{value}", roster.format);
        (sha256::sha256_hex(key.as_bytes()), value.clone())
    };
    let mut maps: Vec<_> = roster.maps.iter().filter(|m| *m != map).map(rank).collect();
    maps.sort_by_shared(Ord::cmp);
    let map_bans = maps
        .into_iter()
        .enumerate()
        .map(|(i, (_, name))| (1 + (i % 2) as u8, name))
        .collect();
    let east = map == "east_west";
    let mut pool: Vec<_> = roster
        .civilizations
        .iter()
        .filter(|(_, civ)| !east || *civ != "CIVILIZATION_MALI")
        .map(|(leader, _)| rank(leader))
        .collect();
    pool.sort_by_shared(Ord::cmp);
    let mut teams: [Vec<String>; 2] = [Vec::new(), Vec::new()];
    let mut actions = Vec::with_capacity(roster.order.len());
    let coast = |id: &String| roster.coastal.contains(id);
    for (team, step) in roster.order {
        let side = &mut teams[usize::from(team - 1)];
        let inland = east && step == Step::Pick && side.iter().filter(|id| coast(id)).count() == 2;
        let index = pool
            .iter()
            .position(|(_, id)| !inland || !coast(id))
            .expect("available Premier leader");
        let (_, leader) = pool.remove(index);
        if step == Step::Pick {
            side.push(leader.clone());
        }
        actions.push((team, step, leader));
    }
    if east {
        for team in &mut teams {
            // The first two teammates take the back line. Preserve pick
            // order within each band, including for inland civilizations.
            team.sort_by_shared(|a, b| coast(b).cmp(&coast(a)));
        }
    }
    let draft = Draft {
        format: roster.format.clone(),
        automatic: Bans::default(),
        map_bans,
        map: map.to_owned(),
        actions,
        seats: roster.teams.map(|n| teams[usize::from(n - 1)].remove(0)),
    };
    draft.validate(None).expect("valid automatic Premier draft");
    draft
}
