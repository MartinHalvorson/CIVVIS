//! `war-front-walls-climb-the-tiers`: while we are at war with a major that
//! fields at least [`WAR_FRONT_CLIMB_RATIO`] of our military power, a city of
//! ours that already stands behind Walls, and that one of that major's
//! soldiers has been seen near, raises its next wall tier (Medieval
//! Walls over Ancient Walls, Renaissance Walls over Medieval Walls) ahead of
//! routine production when the host builds it within
//! [`WAR_FRONT_CLIMB_MAX_TURNS`].
//!
//! **Why (live T11, 2026-12-04..05).** The walls writers stop at the first
//! tier. `walls-for-the-war-front`, `frontier-walls-before-the-surprise`,
//! `raided-city-builds-its-walls` and `capital-walls-before-the-surprise` all
//! ask for `walls` and skip a city the moment it has them, so a city meets a
//! Renaissance or Industrial army behind 100 hit points of Ancient Walls.
//! - At t150, over 40 T11 games and 398 cities of ours, 225 held Ancient
//!   Walls, 16 Medieval Walls and 5 Renaissance Walls; 28 of the 40 seats
//!   knew Castles, and 78 cities had Medieval Walls on their build menu.
//! - Of the 49 cities we lost in those games, 28 stood behind walls: 26 of
//!   them behind Ancient Walls only, 14 of those while we knew Castles
//!   (Lisbon t99 and Paris t90 among the capitals; Medina t127 and Damascus
//!   t165, `civvis-t11-20261205T004609Z`).
//! - Each tier adds 100 Outer Defense hit points (`data/buildings.json`);
//!   Medieval Walls also stop the Battering Ram and Renaissance Walls the
//!   Siege Tower.
//!
//! **What it does.** The war-front sightings `walls-for-the-war-front` keeps
//! (a visible non-recon land soldier of a major at war with us within
//! `WAR_FRONT_TILES`) are also recorded for a walled city that can raise its
//! next tier. While that major fields at least [`WAR_FRONT_CLIMB_RATIO`] of
//! our power (the first tier asks half: a Castle costs nearly three times
//! Ancient Walls), such a city claims that tier with the same head rules: a head
//! the host finishes this turn, or a land soldier within
//! `WAR_FRONT_DEFENDER_TURNS` of done, keeps the queue, and the head that
//! gives way keeps its progress. A wall tier already at the head is left
//! alone. A tier started is finished while any war with a major lasts. A
//! city whose walls are damaged has no next tier on its menu until they are
//! mended (`Game::can_produce`, as in the game), so the claim lands before
//! the siege or not at all. The defence handoffs that run after this claim
//! keep the last word.
//!
//! Off, nothing runs and the sightings are recorded exactly as before.
//! Journal: "war-front-walls-climb-the-tiers:".

use super::*;

/// The enemy's military power over ours from which a seen soldier makes a
/// walled city climb a tier. On the 12 live boards replayed for this gene the
/// two enemies under it (0.56x, 0.59x) took no city of ours for the rest of
/// the game; at or over it (1.03x-9.4x) five of seven games lost a city in
/// the next 4-28 turns.
pub(super) const WAR_FRONT_CLIMB_RATIO: f64 = 1.0;

/// The longest build, in turns, a war-front city takes on for its next wall
/// tier. A tier further away than this would land after the siege it is for.
pub(super) const WAR_FRONT_CLIMB_MAX_TURNS: f64 = 8.0;

/// The wall tiers above the first, in order.
const CLIMB_TIERS: [&str; 2] = ["medieval_walls", "renaissance_walls"];

impl AdvancedAi {
    /// The next wall tier the walled city `cid` can raise now, its civ's own
    /// version included; `None` for an unwalled city or one at the top.
    pub(super) fn war_front_next_wall(g: &Game, pid: usize, cid: u32) -> Option<Item> {
        let city = g.cities.get(&cid)?;
        if city.owner != pid || g.city_max_wall_hp(city) <= 0 {
            return None;
        }
        CLIMB_TIERS
            .iter()
            .find_map(|family| BasicAi::civ_building(g, pid, cid, family))
    }

    /// Whether `item` is a wall tier of any level.
    fn war_front_wall_item(g: &Game, item: &Item) -> bool {
        matches!(item, Item::Building { building }
            if g.building_is_family(*building, crate::name!("walls"))
                || CLIMB_TIERS
                    .iter()
                    .any(|family| g.building_is_family(*building, Name::new(family))))
    }
}

#[cfg(test)]
mod tests;
