//! `denial-needs-a-road`: a Domination army counters only a rival it can
//! march to.
//!
//! Live King civvis-20261003T100536Z (game 31) aimed its denial campaign at
//! India, the culture leader, from turn 130 to its Culture loss at 179. The
//! Siege of Delhi read "0 of 8 units staged" for 45 turns while the army
//! stood 15 to 21 tiles out. Delhi was within the straight-line declaration
//! reach, but no land path reached its ring: Phoenicia, at peace with closed
//! borders, stood between (a 48-step road with every border open; diagnosed
//! by -60). Phoenicia itself, adjacent and 1.7-1.9 times outgunned, went
//! unpunished.

use super::AdvancedAi;
use crate::game::Game;
use std::cell::RefCell;
use std::collections::{BTreeSet, VecDeque};

#[derive(Default)]
struct DenialRoadBfsScratch {
    seen_gen_cur: u32,
    goal_gen_cur: u32,
    seen_gen: Vec<u32>,
    goal_gen: Vec<u32>,
    queue: VecDeque<usize>,
}

thread_local! {
    static DENIAL_ROAD_BFS_SCRATCH: RefCell<DenialRoadBfsScratch> =
        RefCell::new(DenialRoadBfsScratch::default());
}

impl AdvancedAi {
    /// Whether a land path from one of our cities reaches a tile beside one
    /// of `rival`'s cities, crossing only unowned land, our own, the
    /// rival's, any civilization's we are at war with, and territory whose
    /// borders are open to us. Water, impassable tiles and closed borders
    /// stop the march; units do not.
    pub(super) fn rival_reachable_by_land(&self, g: &Game, pid: usize, rival: usize) -> bool {
        Self::reachable_by_land_closing(g, pid, rival, None)
    }

    /// Whether our war on `other` holds the only land road to `rival`: open
    /// with the war, shut by `other`'s borders without it.
    pub(super) fn holds_the_road_to(
        &self,
        g: &Game,
        pid: usize,
        other: usize,
        rival: usize,
    ) -> bool {
        rival != other
            && g.is_at_war(pid, other)
            && Self::reachable_by_land_closing(g, pid, rival, None)
            && !Self::reachable_by_land_closing(g, pid, rival, Some(other))
    }

    /// `denial-needs-a-road`, Domination lane: whether the war on `other`
    /// holds the only land road to the front, the plan's target or the
    /// actionable denial rival, so peace with `other` would shut it. Live
    /// King civvis-20261003T164758Z (game 43) offered Egypt peace at turn
    /// 164 ("no siege against them is feasible ... the tide has run against
    /// us"). Egypt's land was the only road to the Aztecs, the denial target,
    /// and the army then mustered for Tenochtitlan for thirty turns without
    /// a path to its ring (diagnosed by -60).
    pub(super) fn war_holds_the_road(&self, g: &Game, pid: usize, other: usize) -> bool {
        if !self.denial_needs_a_road
            || self.active_victory_target(g) != Some(super::VictoryTarget::Domination)
            || !g.is_at_war(pid, other)
        {
            return false;
        }
        let mut targets: BTreeSet<usize> = BTreeSet::new();
        targets.extend(self.plan.as_ref().and_then(|plan| plan.target_player));
        targets.extend(
            self.actionable_victory_denial(g, pid)
                .map(|(rival, _)| rival),
        );
        targets
            .into_iter()
            .any(|rival| self.holds_the_road_to(g, pid, other, rival))
    }

    /// The land search behind [`Self::rival_reachable_by_land`], with
    /// `closed`'s ground read as at peace with us.
    fn reachable_by_land_closing(
        g: &Game,
        pid: usize,
        rival: usize,
        closed: Option<usize>,
    ) -> bool {
        land_road(g, pid, rival, |owner| {
            (g.is_at_war(pid, owner) && Some(owner) != closed) || g.has_open_borders(pid, owner)
        })
    }
}

/// Whether a walk over land leads from a city of `pid`'s to one of `rival`'s or to a tile
/// beside it: over ground that is nobody's, theirs, or of an owner whose ground is `open`.
pub(super) fn land_road(g: &Game, pid: usize, rival: usize, open: impl Fn(usize) -> bool) -> bool {
    let tiles = g.map.tiles.values().as_slice();
    let n_tiles = tiles.len();
    let adj = g.map.cached_neighbor_indices();
    let neighbors = |idx: usize| match adj {
        Some(all) => all[idx],
        None => g.map.neighbor_indices(idx),
    };
    DENIAL_ROAD_BFS_SCRATCH.with(|cell| {
        let mut scratch = cell.borrow_mut();
        scratch.goal_gen_cur = scratch.goal_gen_cur.wrapping_add(1);
        if scratch.goal_gen_cur == 0 {
            scratch.goal_gen.fill(0);
            scratch.goal_gen_cur = 1;
        }
        scratch.seen_gen_cur = scratch.seen_gen_cur.wrapping_add(1);
        if scratch.seen_gen_cur == 0 {
            scratch.seen_gen.fill(0);
            scratch.seen_gen_cur = 1;
        }
        if scratch.goal_gen.len() < n_tiles {
            scratch.goal_gen.resize(n_tiles, 0);
        }
        if scratch.seen_gen.len() < n_tiles {
            scratch.seen_gen.resize(n_tiles, 0);
        }
        let ggen = scratch.goal_gen_cur;
        let sgen = scratch.seen_gen_cur;
        let piece_of = g.pieces_of_land();
        let mut pieces: Vec<u32> = Vec::new();
        g.cities.with_ids_for_owner(rival, |cids| {
            for cid in cids {
                let Some(center) = g.map.tiles.index_of(g.cities[cid].pos) else {
                    continue;
                };
                let around = neighbors(center);
                let around = around.as_slice().iter().map(|&at| at as usize);
                for goal in std::iter::once(center).chain(around) {
                    scratch.goal_gen[goal] = ggen;
                    let piece = piece_of(goal);
                    if !pieces.contains(&piece) {
                        pieces.push(piece);
                    }
                }
            }
        });
        if pieces.is_empty() {
            return false;
        }
        scratch.queue.clear();
        let mut reached = false;
        // On no piece of land that a goal is on, a city of ours has no road there.
        let mut overseas = true;
        g.cities.with_ids_for_owner(pid, |cids| {
            for cid in cids {
                let Some(idx) = g.map.tiles.index_of(g.cities[cid].pos) else {
                    continue;
                };
                reached |= scratch.goal_gen[idx] == ggen;
                let piece = piece_of(idx);
                overseas &= piece != 0 && !pieces.contains(&piece);
                if scratch.seen_gen[idx] != sgen {
                    scratch.seen_gen[idx] = sgen;
                    scratch.queue.push_back(idx);
                }
            }
        });
        if reached {
            return true;
        }
        // A debug build searches all the same, to show that there is none.
        if overseas && !cfg!(debug_assertions) {
            return false;
        }
        let passes = |owner| owner == pid || owner == rival || open(owner);
        let passes: Vec<bool> = (0..g.players.len()).map(passes).collect();
        while let Some(idx) = scratch.queue.pop_front() {
            for &next in neighbors(idx).as_slice() {
                let next = next as usize;
                if scratch.seen_gen[next] == sgen {
                    continue;
                }
                let tile = &tiles[next];
                if !g.rules.is_passable(tile) || g.rules.is_water(tile) {
                    continue;
                }
                let city = tile.owner_city.and_then(|cid| g.cities.get(&cid));
                if city.is_some_and(|city| !passes[city.owner]) {
                    continue;
                }
                if scratch.goal_gen[next] == ggen {
                    debug_assert!(
                        !overseas,
                        "a land road to {rival} from another piece of land"
                    );
                    return true;
                }
                scratch.seen_gen[next] = sgen;
                scratch.queue.push_back(next);
            }
        }
        false
    })
}

#[cfg(test)]
mod tests {
    use super::super::{AdvancedAi, VictoryTarget};
    use super::land_road;
    use crate::game::Game;
    use crate::Pos;
    use std::collections::BTreeSet;

    /// A rival behind a third party's closed borders is unreachable; open
    /// borders or a war on the third party opens the road.
    #[test]
    fn a_rival_behind_closed_borders_has_no_road() {
        let (mut g, ai) = strip();
        assert!(!g.has_open_borders(0, 1), "fixture: closed borders");
        assert!(!ai.rival_reachable_by_land(&g, 0, 2));
        assert!(ai.rival_reachable_by_land(&g, 0, 1), "the screen itself");
        g.at_war.insert((0, 1));
        g.at_war.insert((1, 0));
        assert!(ai.rival_reachable_by_land(&g, 0, 2), "a war opens the road");
    }

    /// A land strip: us at the west end, a civilization with closed borders
    /// across the middle, the target at the east end.
    fn strip() -> (Game, AdvancedAi) {
        let mut g = Game::new_full(3, 40, 12, 931_036, 300, 0, false);
        for unit in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(unit);
        }
        for tile in g.map.tiles.values_mut() {
            // A strip of land, closed at both ends so the wrap cannot go
            // around the middle civilization.
            tile.terrain = if (4..=8).contains(&tile.pos.1) && (2..=36).contains(&tile.pos.0) {
                crate::name!("grassland")
            } else {
                crate::name!("ocean")
            };
            tile.feature = None;
            tile.hills = false;
        }
        let ours = g.found_city_for(0, (4, 6), None);
        let screen = g.found_city_for(1, (18, 6), None);
        g.found_city_for(2, (32, 6), None);
        // The middle civilization's land spans the whole strip.
        for tile in g.map.tiles.values_mut() {
            if (14..=22).contains(&tile.pos.0) && (4..=8).contains(&tile.pos.1) {
                tile.owner_city = Some(screen);
            }
        }
        let _ = ours;
        // Past Early Empire: the middle civilization closes its borders.
        g.players[1].borders_enforced = Some(true);
        (g, AdvancedAi::targeting(VictoryTarget::Domination))
    }

    /// The search as it was first written, tile by tile.
    fn plain_road(g: &Game, pid: usize, rival: usize, open: &dyn Fn(usize) -> bool) -> bool {
        let centers = |pid: usize| {
            g.player_city_ids(pid)
                .into_iter()
                .map(|cid| g.cities[&cid].pos)
        };
        let goals: Vec<Pos> = centers(rival)
            .flat_map(|pos| std::iter::once(pos).chain(g.nbrs(pos)))
            .collect();
        let mut queue: Vec<Pos> = centers(pid).collect();
        let mut seen: BTreeSet<Pos> = queue.iter().copied().collect();
        while let Some(pos) = queue.pop() {
            if goals.contains(&pos) {
                return true;
            }
            for next in g.nbrs(pos) {
                let passable = g.map.get(next).is_some_and(|tile| {
                    let city = tile.owner_city.and_then(|cid| g.cities.get(&cid));
                    let owner = city.map(|city| city.owner);
                    g.rules.is_passable(tile)
                        && !g.rules.is_water(tile)
                        && owner.is_none_or(|owner| owner == pid || owner == rival || open(owner))
                });
                if passable && seen.insert(next) {
                    queue.push(next);
                }
            }
        }
        false
    }

    /// On flat maps and globes of islands, mountains, unseen ground and borders, the land
    /// areas never rule out a road there is. A debug build also searches where they do.
    #[test]
    fn the_land_areas_rule_out_only_roads_there_are_not() {
        let mut rng = crate::rng::Rng::new(77_012);
        let (mut roads, mut shut, mut overseas) = (0, 0, 0);
        for seed in 0..12 {
            let mut g = Game::new_full(4, 30, 16, 40_100 + seed, 300, 0, false);
            g.edit_rules().enable_unknown_terrain();
            if seed % 2 == 0 {
                g.map = crate::world::WorldMap::globe(6);
            }
            for unit in g.units.keys().copied().collect::<Vec<_>>() {
                g.remove_unit(unit);
            }
            let mut ground: Vec<Pos> = Vec::new();
            for tile in g.map.tiles.values_mut() {
                tile.feature = None;
                tile.owner_city = None;
                // From one continent to many islands.
                tile.terrain = match rng.below(20) {
                    roll if roll < 7 + (seed / 2) as usize => crate::name!("ocean"),
                    17..=18 => crate::name!("mountain"),
                    19 => crate::name!("unknown"),
                    _ => crate::name!("grassland"),
                };
                if tile.terrain == crate::name!("grassland") {
                    ground.push(tile.pos);
                }
            }
            for pid in (0..4).cycle().take(6) {
                let site = ground[rng.below(ground.len())];
                if g.city_at(site).is_none() {
                    g.place_city(pid, site, None);
                }
            }
            let cities: Vec<u32> = g.cities.keys().copied().collect();
            for tile in g.map.tiles.values_mut() {
                if tile.owner_city.is_none() && rng.below(3) == 0 {
                    tile.owner_city = Some(cities[rng.below(cities.len())]);
                }
            }
            let piece_of = g.pieces_of_land();
            let pieces = |pid: usize| -> BTreeSet<u32> {
                let centers = g.player_city_ids(pid).into_iter();
                centers
                    .map(|cid| piece_of(g.map.tiles.index_of(g.cities[&cid].pos).unwrap()))
                    .collect()
            };
            for (pid, rival) in (0..4).flat_map(|pid| (0..4).map(move |rival| (pid, rival))) {
                if pid == rival || g.player_city_ids(rival).is_empty() {
                    continue;
                }
                for opened in [None, Some((rival + 1) % 4), Some((rival + 2) % 4)] {
                    let open = |owner: usize| Some(owner) == opened;
                    let road = land_road(&g, pid, rival, open);
                    assert_eq!(
                        road,
                        plain_road(&g, pid, rival, &open),
                        "{seed} {pid} {rival}"
                    );
                    let apart = pieces(pid).is_disjoint(&pieces(rival));
                    roads += usize::from(road);
                    overseas += usize::from(!road && apart);
                    shut += usize::from(!road && !apart);
                }
            }
        }
        assert!(
            roads > 20 && shut > 20 && overseas > 20,
            "{roads} roads, {shut} shut, {overseas} overseas"
        );
    }

    /// See `war_holds_the_road`: the war on the middle civilization is the
    /// only road to the target behind it, and is not a war to close.
    #[test]
    fn the_war_that_holds_the_road_is_kept() {
        let (mut g, _) = strip();
        g.at_war.insert((0, 1));
        g.at_war.insert((1, 0));
        let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
        ai.enable_denial_needs_a_road();
        assert!(ai.holds_the_road_to(&g, 0, 1, 2));
        ai.plan = Some(super::super::StrategicPlan {
            strategy: super::super::GrandStrategy::Conquest,
            target_player: Some(2),
            target_city: g.player_city_ids(2).first().copied(),
            threatened_city: None,
            desired_cities: 4,
            assessed_turn: g.turn,
        });
        assert!(ai.war_holds_the_road(&g, 0, 1));
        // `stalled-peace-spares-the-counter`: nor is it offered the fatigue
        // clause's stall peace (game 101, Korea before the Maya, turn 184).
        assert!(!ai.stalled_peace_spares(&g, 0, 1), "off without the gene");
        ai.enable_stalled_peace_spares_the_counter();
        assert!(ai.stalled_peace_spares(&g, 0, 1));
        // Open borders leave another road: the war holds nothing.
        g.players[1].borders_enforced = Some(false);
        assert!(!ai.holds_the_road_to(&g, 0, 1, 2));
        assert!(!ai.war_holds_the_road(&g, 0, 1));
    }
}
