//! `amphibious-siege-train-3`: ocean-scale amphibious siege crossings for
//! inland overseas capitals and non-coastal embarkation shores.
//!
//! **Why.** Versions 1 and 2 (`amphibious-siege-train`,
//! `amphibious-siege-train-2`) only cross when the target city has a free
//! landing tile within three tiles (`AMPHIB_LANDING_MAX = 3`), our departure
//! city center itself sits on water, the ocean lane is at most 12 water tiles
//! (`AMPHIB_SEA_LANE_MAX = 12`), the army stands within 10 tiles of the port
//! (`AMPHIB_MUSTER_RADIUS = 10`), the crossing finishes in 24 turns
//! (`AMPHIB_PATIENCE = 24`), and at least two separate escort unit ids survive.
//! On 6-player Continents maps (74x46), overseas capitals routinely sit 4 to
//! 10 tiles inland, intercontinental oceans span 13 to 28 water tiles, inland
//! empires embark from owned coastal border tiles rather than coastal city
//! centers, armies finishing a home-continent campaign sit 11 to 18 tiles from
//! the embarkation shore, and late-game Domination combines escorts into Corps
//! and Armies.
//!
//! **Design (strict superset of version two).**
//! - Keeps every version-two capability: strait fords, unit membership lock,
//!   stall dropping, water-only sailing, wider beach zone, tight ford watch,
//!   and landmass separation.
//! - **Inland overseas beachheads (`landing_tiles_v3`)**: prefers the nearest
//!   free shore tiles on the target's own landmass within three tiles (matching
//!   v2 while skipping offshore islets), and when an overseas capital sits
//!   further inland, selects the closest free shore beachheads on the target's
//!   landmass. Once ashore, the released train has a dry road to the target.
//! - **Owned coastal embarkation (`ports_v3`)**: adds owned landable coastal
//!   tiles off the target's landmass (for inland cities whose territory touches
//!   the sea) alongside coastal city centers, and preserves non-city shore
//!   ports across `--fresh-board` rebuilds.
//! - **Ocean reach and patience**: raises sea-lane reach to
//!   [`AMPHIB_SEA_LANE_MAX_3`] (28 water tiles), muster reach to
//!   [`AMPHIB_MUSTER_RADIUS_3`] (18 tiles), and crossing patience to
//!   [`AMPHIB_PATIENCE_3`] (40 turns).
//! - **Corps and Army escort weight (`escort_strength_v3`)**: counts a Corps
//!   as two escorts and an Army as three so combined late-game armor and
//!   infantry formations are never turned away for lacking a second unit id.
//!
//! Off, nothing runs and no order changes.

use super::amphibious_siege_train::{
    foreign_at, is_escort, land_joined, landable, landing_tiles, shore_water,
};
use super::*;

/// Version three: longest intercontinental sea lane in water tiles.
pub(super) const AMPHIB_SEA_LANE_MAX_3: usize = 28;

/// Version three: muster radius from port or ford shore across our landmass.
pub(super) const AMPHIB_MUSTER_RADIUS_3: i32 = 18;

/// Version three: live turns before an unfinished ocean crossing is abandoned.
pub(super) const AMPHIB_PATIENCE_3: u32 = 40;

/// Maximum inland beachhead candidates checked per overseas capital.
pub(super) const AMPHIB_BEACHHEAD_CANDIDATES_3: usize = 8;

/// Maximum non-city owned coastal embarkation points checked per crossing.
pub(super) const AMPHIB_SHORE_PORTS_3: usize = 6;

/// Whether version three's extended intercontinental reach (inland beachheads,
/// owned coastal shores, 28-tile ocean lanes, and 18-tile muster) activates for
/// `target`. Held back while another at-war major is reachable by land so a
/// home-continent war never loses its siege army to a long ocean voyage; when
/// held back, version three still runs every version-two ford and coastal lane.
pub(super) fn ocean_reach_active_v3(ai: &AdvancedAi, g: &Game, pid: usize, target: u32) -> bool {
    let Some(city) = g.cities.get(&target) else {
        return false;
    };
    let home_land_war = g.players.iter().any(|other| {
        other.id != pid
            && other.id != city.owner
            && other.alive
            && !other.is_minor
            && !other.is_barbarian
            && !other.is_free_city
            && g.is_at_war(pid, other.id)
            && ai.rival_reachable_by_land(g, pid, other.id)
    });
    if home_land_war {
        return false;
    }
    let domination = ai.active_victory_target(g) == Some(VictoryTarget::Domination);
    let orig_cap = city.is_capital && city.original_owner == city.owner;
    let plan_target = ai
        .war_plan
        .as_ref()
        .is_some_and(|plan| plan.objective_city == target);
    domination || orig_cap || plan_target
}

/// Version three: escort strength contributed by `uid` (unit = 1, Corps = 2,
/// Army = 3). Non-escorts contribute 0.
pub(super) fn escort_strength_v3(g: &Game, uid: u32) -> usize {
    if !is_escort(g, uid) {
        return 0;
    }
    g.units
        .get(&uid)
        .map_or(0, |unit| 1 + usize::from(unit.formation))
}

/// Version three: total escort strength across `escorts`.
pub(super) fn total_escort_strength_v3(g: &Game, escorts: &[u32]) -> usize {
    escorts.iter().map(|id| escort_strength_v3(g, *id)).sum()
}

/// Version three: landing tiles on `objective_land`, preferring the standard
/// coastal ring within three tiles and falling back to the nearest free coastal
/// beachheads on `objective_land` for inland overseas capitals.
pub(super) fn landing_tiles_v3(
    g: &Game,
    pid: usize,
    rep: u32,
    target: Pos,
    objective_land: &BTreeSet<Pos>,
) -> Vec<Pos> {
    let close: Vec<Pos> = landing_tiles(g, pid, rep, target)
        .into_iter()
        .filter(|pos| objective_land.contains(pos))
        .collect();
    if !close.is_empty() {
        return close;
    }
    let mut inland: Vec<(i32, Pos)> = objective_land
        .iter()
        .copied()
        .filter(|pos| {
            *pos != target
                && landable(g, *pos)
                && !shore_water(g, rep, *pos).is_empty()
                && !foreign_at(g, pid, *pos)
        })
        .map(|pos| (g.wdist(pos, target), pos))
        .collect();
    inland.sort_unstable();
    inland
        .into_iter()
        .take(AMPHIB_BEACHHEAD_CANDIDATES_3)
        .map(|(_, pos)| pos)
        .collect()
}

/// Version three: embarkation points off `objective_land`, combining coastal
/// city centers with the best owned coastal tile for each inland city whose
/// borders touch sailable water.
pub(super) fn ports_v3(
    g: &Game,
    pid: usize,
    rep: u32,
    target_pos: Pos,
    objective_land: &BTreeSet<Pos>,
) -> Vec<(u32, Pos)> {
    let mut ports: Vec<(u32, Pos)> = Vec::new();
    let mut coastal_cities: BTreeSet<u32> = BTreeSet::new();
    for cid in g.player_city_ids(pid) {
        let pos = g.cities[&cid].pos;
        if !objective_land.contains(&pos) && !shore_water(g, rep, pos).is_empty() {
            coastal_cities.insert(cid);
            ports.push((cid, pos));
        }
    }
    let mut best_by_city: BTreeMap<u32, (i32, Pos)> = BTreeMap::new();
    for (&pos, tile) in &g.map.tiles {
        let Some(cid) = tile.owner_city else {
            continue;
        };
        if coastal_cities.contains(&cid)
            || g.cities.get(&cid).is_none_or(|city| city.owner != pid)
            || objective_land.contains(&pos)
            || !landable(g, pos)
            || foreign_at(g, pid, pos)
            || shore_water(g, rep, pos).is_empty()
        {
            continue;
        }
        let dist = g.wdist(pos, target_pos);
        best_by_city
            .entry(cid)
            .and_modify(|best| {
                if (dist, pos) < *best {
                    *best = (dist, pos);
                }
            })
            .or_insert((dist, pos));
    }
    let mut shore_ports: Vec<(i32, u32, Pos)> = best_by_city
        .into_iter()
        .map(|(cid, (dist, pos))| (dist, cid, pos))
        .collect();
    shore_ports.sort_unstable();
    for (_, cid, pos) in shore_ports.into_iter().take(AMPHIB_SHORE_PORTS_3) {
        ports.push((cid, pos));
    }
    ports
}

/// Version three: units of `ashore` on land joined to `shore` within `radius`.
pub(super) fn near_shore_members_within(
    g: &Game,
    shore: Pos,
    ashore: &[u32],
    radius: i32,
) -> Vec<u32> {
    let land = land_joined(g, shore, Some(radius));
    ashore
        .iter()
        .copied()
        .filter(|id| g.units.get(id).is_some_and(|unit| land.contains(&unit.pos)))
        .collect()
}

#[cfg(test)]
mod tests;
