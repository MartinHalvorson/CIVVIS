//! Settle beside a natural wonder, and see its far side first.
//!
//! Two opt-in genes from the live seat civvis-20260825T162542Z: Mount Roraima
//! stood three tiles east of Rome from turn 1, and the second, third and
//! fourth Settlers all walked west. Two mechanisms, neither of them a tuning:
//!
//! 1. **The site model could not see the wonder.** `Game::player_tile_yields`
//!    — what a Citizen is actually paid — adds every neighbouring feature's
//!    `adjacent_yields` (Roraima: +1 Science +1 Faith on each of its six
//!    neighbours; only natural wonders carry the field). Every settle-site
//!    valuation — `settlement_growth_forecast_from_positions`,
//!    `settlement_prefilter_score`, `legacy_settle_value` — reads the
//!    tile-local `Rules::tile_yields` instead, so the projection is invisible;
//!    and because the wonder's own tiles are impassable they are dropped from
//!    the work-tile list, so a footprint holding a wonder has FEWER jobs. The
//!    only credit the stock score pays is the district planner's Holy Site
//!    adjacency — +0.4 for Roraima beside an all-grassland site
//!    (`a_wonder_in_the_footprint_reads_no_better_without_the_gene_and_better_with_it`).
//!    Nothing else in the score knows a wonder is there: not the +1 Amenity
//!    the host pays a city holding one (328 city-turns at
//!    `amenities_natural_wonders = 1` across the 08-25 live runs), not the
//!    +2 Appeal on every neighbour, not the +2 Holy Site adjacency per wonder
//!    tile, not the era score. `wonder-adjacent-sites-2` pays the projection
//!    exactly as the engine does: only the tiles the forecast actually works
//!    earn it, which is the engine's own answer, plus a small flat footprint
//!    credit for the rest.
//!
//!    ⚠ This is not #1419's `wonder-ring-settle-value`, culled in #2464 at
//!    **−0.553 pp over ≥30k seats**. That gene never touched the yields a
//!    worked tile earns; it paid a flat credit per wonder FEATURE in the disk
//!    — appeal × a weight plus the ring yields × all six ring tiles, as if
//!    every neighbour were worked from turn one — on top of a forecast that
//!    still could not see the projection. A speculative flat credit lost;
//!    the engine-exact projection was never screened. Version 1 of this
//!    family was the projection alone; version 2 adds a credit sized at a
//!    third of a river, capped at one, so the batch priced the two apart, and
//!    version 1 left the code on 2026-09-09 under the batch rule
//!    (-12/-19/-19) with version 2 shipping on.
//!
//! 2. **The ring was never seen.** The four tiles from which a city could
//!    stand beside Roraima — civ6 (15,8), (15,9), (15,11), (16,10) — were
//!    still unexplored at turn 41: the wonder blocks sight through itself, the
//!    Scout fanned west (`explore_commit` prefers the deepest fog farthest from
//!    home, and an eighteen-tile pocket three tiles from the capital is
//!    neither), and an unknown tile is never a site candidate nor a work tile.
//!    `wonder-ring-recon` makes an explorer walk the unseen ring of a natural
//!    wonder within settling range of an own city before it picks a frontier,
//!    so the site exists to be priced.
//!
//! 3. **The sweep stops when the pocket stops giving up ground.** Version two
//!    is on by the ledger default, and the live opening runs it as well
//!    (`garrison-under-fire`, two cities or fewer). It is asked ahead of any
//!    frontier, held goal or not, and it had no end but the pocket being
//!    seen. Part of a pocket often cannot be seen: the wonder blocks sight
//!    through itself, a tile behind it counts as ground to walk until the
//!    host refuses the step, and a ship reaches only the pocket's water.
//!    20 live Deity and Immortal games (12-11/12-12): the sweep ran in 14 and
//!    took 171 explorer-turns; 93 of them, in 10 games, went to a pocket
//!    whose count of unseen tiles had already stood still through three
//!    turns of being walked to. Vesuvius, civvis-t12-20261212T035320Z: 9, 9,
//!    7, 4, 3, 2 unseen over turns 4-9, then 2 for four more turns and, with
//!    a second Scout, 1 for ten turns from turn 23. Gobustan,
//!    civvis-t11-20261211T194525Z: 4 unseen for ten turns from turn 27,
//!    four different units. Mount Roraima, civvis-t11-20261211T210830Z: 7
//!    unseen for six turns from turn 7, the opening Scout three to five tiles
//!    from the capital until turn 12. Each goal was retired singly by the
//!    explorer's own stall guards and the next tile of the same pocket took
//!    its place. Now a pocket whose unseen count has not fallen through
//!    [`WONDER_RING_STALL_TURNS`] turns of being walked to is left alone
//!    until something else uncovers a tile of it. Both versions read the
//!    rule; a pocket that is still giving up tiles is swept exactly as
//!    before.

use std::collections::HashSet;

use super::settlement_value::SettlementRulesTable;
use super::settling::{board_wonder_proximity, BoardWonderProximity};
use super::AdvancedAi;
use crate::ai::BasicAi;
use crate::game::Game;
use crate::rules::Yields;
use crate::think;
use crate::world::Tile;
use crate::Pos;

/// Version 2 only: what one natural-wonder tile inside a site's radius-two
/// footprint is worth beyond the yields it projects — the +1 Amenity the host
/// pays the city that holds it, +2 Appeal on each neighbour, +2 Holy Site
/// adjacency, era score at discovery. Deliberately small: #1419's flat credit
/// (see the module doc) lost at scale. The base-housing term pays
/// `(5 - 2) * 4 = 12` for a river; one wonder tile is a third of that and the
/// credit is capped at a river.
const WONDER_FOOTPRINT_TILE_VALUE: f64 = 4.0;
/// The most the version-2 footprint credit can add: one river's worth.
const WONDER_FOOTPRINT_CAP: f64 = 12.0;

/// A natural wonder this far from an own city is one a Settler could stand
/// beside — the local settle scan's radius is eight, and a site beside the
/// wonder lies one tile past the wonder itself.
const WONDER_RING_RECON_CITY_RADIUS: i32 = 6;
/// The tiles from which a city can stand beside the wonder, and the tiles
/// such a city would work first: two rings.
const WONDER_RING_RADIUS: i32 = 2;
/// An explorer farther than this from the pocket is left on its frontier; the
/// pocket waits for the next one, or for this one on its way home.
const WONDER_RING_RECON_UNIT_RANGE: i32 = 10;

/// An explorer is sent at a wonder's pocket on this many turns without a new
/// tile of the pocket coming into view before the pocket is left alone.
/// The live sweeps that finished did so without a three-turn pause: Pantanal
/// 10, 9, 5, 1 (civvis-t11-20261211T181156Z), Vesuvius 9, 9, 7, 4, 3, 2
/// (civvis-t12-20261212T035320Z). A Scout crosses a two-ring pocket in two.
pub(crate) const WONDER_RING_STALL_TURNS: u32 = 3;

/// A V2 ring-recon destination, with the information used to rank it.
type WonderRingReconCandidate = (i32, Pos, usize, Pos, (Pos, i32), usize);

impl AdvancedAi {
    /// Whether the family pays the projection: its one remaining version.
    pub(super) fn wonder_adjacent_sites_on(&self) -> bool {
        self.wonder_adjacent_sites_2
    }

    /// What a Citizen working `pos` is paid, as the site model sees it: the
    /// tile's own yields, plus — under `wonder-adjacent-sites-2` — the yields
    /// every neighbouring feature projects onto it, the rule
    /// `Game::player_tile_yields` pays with. Only natural wonders carry
    /// `adjacent_yields`, so off the gene and away from a wonder this is
    /// exactly `Rules::tile_yields`.
    pub(super) fn site_work_yields(&self, g: &Game, pos: Pos, tile: &Tile) -> Yields {
        let mut yields = g.rules.tile_yields(tile);
        if self.wonder_adjacent_sites_on() {
            SettlementRulesTable::with_rules(&g.rules, |rules_tbl| {
                if let Some(idx) = g.map.tiles.index_of(pos) {
                    yields.add(Self::projected_neighbour_yields_by_index(
                        g,
                        idx,
                        g.map.tiles.values().as_slice(),
                        rules_tbl,
                    ));
                } else {
                    yields.add(Self::projected_neighbour_yields_with_table(
                        g, pos, rules_tbl,
                    ));
                }
            });
        }
        yields
    }

    #[inline]
    pub(super) fn site_work_yields_indexed(
        &self,
        g: &Game,
        idx: usize,
        tile: &Tile,
        tiles: &[Tile],
        rules_tbl: &SettlementRulesTable,
        wonder_prox: Option<&BoardWonderProximity>,
    ) -> Yields {
        let mut yields = g.rules.tile_yields(tile);
        if self.wonder_adjacent_sites_on()
            && wonder_prox.is_none_or(|p| p.has_any_adj_yield && p.adj_yield_bits.contains(idx))
        {
            yields.add(Self::projected_neighbour_yields_by_index(
                g, idx, tiles, rules_tbl,
            ));
        }
        yields
    }

    #[inline]
    fn projected_neighbour_yields_by_index(
        g: &Game,
        idx: usize,
        tiles: &[Tile],
        rules_tbl: &SettlementRulesTable,
    ) -> Yields {
        let mut yields = Yields::default();
        for &n_idx in g.map.neighbor_indices(idx).as_slice() {
            if let Some(feature) = tiles[n_idx as usize].feature {
                if let Some(adj) = rules_tbl.adjacent_yields(feature) {
                    yields.add(adj);
                }
            }
        }
        yields
    }

    /// The yields the features around `pos` project onto it.
    fn projected_neighbour_yields_with_table(
        g: &Game,
        pos: Pos,
        rules_tbl: &SettlementRulesTable,
    ) -> Yields {
        let mut yields = Yields::default();
        for neighbour in g.nbrs(pos) {
            if let Some(feature) = g.map.get(neighbour).and_then(|tile| tile.feature) {
                if let Some(adj) = rules_tbl.adjacent_yields(feature) {
                    yields.add(adj);
                }
            }
        }
        yields
    }

    /// The natural-wonder tiles among `positions` (a site's radius-two
    /// footprint), priced at `WONDER_FOOTPRINT_TILE_VALUE` each and capped.
    /// Zero off the family.
    #[cfg(test)]
    pub(super) fn wonder_footprint_value(&self, g: &Game, positions: &[Pos]) -> f64 {
        if !self.wonder_adjacent_sites_2 {
            return 0.0;
        }
        SettlementRulesTable::with_rules(&g.rules, |rules_tbl| {
            self.wonder_footprint_value_with_table(
                g,
                positions,
                g.map.tiles.values().as_slice(),
                rules_tbl,
            )
        })
    }

    #[inline]
    pub(super) fn wonder_footprint_value_indexed(
        &self,
        center_idx: Option<usize>,
        positions_indexed: &[(Pos, usize)],
        tiles: &[Tile],
        rules_tbl: &SettlementRulesTable,
        wonder_prox: &BoardWonderProximity,
    ) -> f64 {
        if !self.wonder_adjacent_sites_2 || !wonder_prox.has_any_within_2 {
            return 0.0;
        }
        if let Some(ci) = center_idx {
            if !wonder_prox.within_2_bits.contains(ci) {
                return 0.0;
            }
        }
        let mut count = 0usize;
        if let Some(ci) = center_idx {
            if tiles[ci]
                .feature
                .is_some_and(|feature| rules_tbl.is_natural_wonder(feature))
            {
                count += 1;
            }
        }
        for &(_, idx) in positions_indexed {
            if tiles[idx]
                .feature
                .is_some_and(|feature| rules_tbl.is_natural_wonder(feature))
            {
                count += 1;
            }
        }
        (count as f64 * WONDER_FOOTPRINT_TILE_VALUE).min(WONDER_FOOTPRINT_CAP)
    }

    #[inline]
    pub(super) fn wonder_footprint_value_with_table(
        &self,
        g: &Game,
        positions: &[Pos],
        tiles: &[Tile],
        rules_tbl: &SettlementRulesTable,
    ) -> f64 {
        if !self.wonder_adjacent_sites_2 {
            return 0.0;
        }
        let mut count = 0usize;
        for &pos in positions {
            if let Some(idx) = g.map.tiles.index_of(pos) {
                if tiles[idx]
                    .feature
                    .is_some_and(|feature| rules_tbl.is_natural_wonder(feature))
                {
                    count += 1;
                }
            }
        }
        (count as f64 * WONDER_FOOTPRINT_TILE_VALUE).min(WONDER_FOOTPRINT_CAP)
    }

    /// `settlement_prefilter_score` as the family sees it, so a ranking
    /// scan's top-`limit` cut cannot drop the site the full score would
    /// prefer: the projection onto the centre and its neighbours at the
    /// prefilter's own weights, and version 2's flat credit.
    pub(super) fn settlement_prefilter_score_for(&self, g: &Game, pid: usize, pos: Pos) -> f64 {
        SettlementRulesTable::with_rules(&g.rules, |rules_tbl| {
            let index = g.map.tiles.index_of(pos);
            let base_score = match index {
                Some(idx) => {
                    Self::settlement_prefilter_score_with_table(g, pid, pos, idx, rules_tbl)
                }
                None => 0.0,
            };
            let score = base_score
                + self.coastal_city_site_prefilter_bonus_indexed(g, pid, pos, index)
                + self.fresh_water_site_bonus(g, pid, pos)
                + self.nusantara_shore_site_bonus(g, pid, pos)
                + self.mother_russia_prefilter_credit(g, pid, pos)
                + Self::early_city_water_adjustment(g, pid, pos);
            if !self.wonder_adjacent_sites_on() {
                return score;
            }
            let wonder_prox = board_wonder_proximity(g);
            if !wonder_prox.has_any_within_2
                || index.is_some_and(|idx| !wonder_prox.within_2_bits.contains(idx))
            {
                // Preserve exact IEEE-754 signed-zero normalization of `score + 0.0 + 0.0`.
                return score + 0.0;
            }
            let tiles = g.map.tiles.values().as_slice();
            let projection = if let Some(idx) = index {
                let mut acc =
                    if wonder_prox.has_any_adj_yield && wonder_prox.adj_yield_bits.contains(idx) {
                        1.5 * Self::settlement_yield_value(
                            Self::projected_neighbour_yields_by_index(g, idx, tiles, rules_tbl),
                        )
                    } else {
                        0.0
                    };
                if wonder_prox.has_any_adj_yield {
                    for &n_idx in g.map.neighbor_indices(idx).as_slice() {
                        let ni = n_idx as usize;
                        if wonder_prox.adj_yield_bits.contains(ni) {
                            acc += Self::settlement_yield_value(
                                Self::projected_neighbour_yields_by_index(g, ni, tiles, rules_tbl),
                            );
                        }
                    }
                }
                acc
            } else {
                let mut acc = 1.5
                    * Self::settlement_yield_value(Self::projected_neighbour_yields_with_table(
                        g, pos, rules_tbl,
                    ));
                for neighbour in g.nbrs(pos) {
                    if let Some(n_idx) = g.map.tiles.index_of(neighbour) {
                        acc += Self::settlement_yield_value(
                            Self::projected_neighbour_yields_by_index(g, n_idx, tiles, rules_tbl),
                        );
                    }
                }
                acc
            };
            let footprint = if g.map.sphere().is_none()
                && g.map.tiles.is_complete_dense()
                && g.map.width > 4
                && g.map.height > 4
                && g.map.tiles.slot_slice().len() == (g.map.width * g.map.height) as usize
                && {
                    let (col, row) = crate::hex::axial_to_offset(pos.0, pos.1);
                    col >= 2 && row >= 2 && col < g.map.width - 2 && row < g.map.height - 2
                } {
                let mut count = 0usize;
                for dq in -2..=2 {
                    let lo = (-2i32).max(-dq - 2);
                    let hi = 2i32.min(-dq + 2);
                    for dr in lo..=hi {
                        if let Some(idx) = g.map.tiles.index_of((pos.0 + dq, pos.1 + dr)) {
                            if tiles[idx]
                                .feature
                                .is_some_and(|feature| rules_tbl.is_natural_wonder(feature))
                            {
                                count += 1;
                            }
                        }
                    }
                }
                (count as f64 * WONDER_FOOTPRINT_TILE_VALUE).min(WONDER_FOOTPRINT_CAP)
            } else {
                self.wonder_footprint_value_with_table(g, &g.wdisk(pos, 2), tiles, rules_tbl)
            };
            // Keep exact addition order: `(score + projection) + footprint`.
            score + projection + footprint
        })
    }
}

impl BasicAi {
    /// The tiles within two of `wonder` the player has not seen.
    fn wonder_pocket_unseen(g: &Game, pid: usize, wonder: Pos) -> usize {
        let explored = &g.players[pid].explored;
        g.wdisk(wonder, WONDER_RING_RADIUS)
            .into_iter()
            .filter(|ring| !explored.contains(ring))
            .count()
    }

    /// Whether the pocket around `wonder` has stopped giving up ground: an
    /// explorer was sent at it on [`WONDER_RING_STALL_TURNS`] earlier turns
    /// since its count of unseen tiles last fell. A tile of it uncovered by
    /// anything reopens it. Journaled once per stall.
    fn wonder_ring_stalled(&self, g: &Game, wonder: Pos, unseen: usize) -> bool {
        let mut watch = self.wonder_ring_watch.borrow_mut();
        let Some((fewest, walked, last, told)) = watch.get_mut(&wonder) else {
            return false;
        };
        // A turn that began as a sweep stays one through its replans.
        if unseen < *fewest || *walked < WONDER_RING_STALL_TURNS || *last == g.turn {
            return false;
        }
        if !*told {
            *told = true;
            let name = g
                .map
                .get(wonder)
                .and_then(|tile| tile.feature.as_deref())
                .unwrap_or("a natural wonder");
            think!(self.journal, Military, Detail,
                   "The far side of {name} is left unseen";
                   "{unseen} tiles within two of it stayed unseen through {walked} turns of \
                    being walked to; explorers take the ordinary frontier until one of them \
                    comes into view";
                   wonder);
        }
        true
    }

    /// Record that an explorer is being sent at the pocket of `chosen`, for
    /// every tile of the same wonder among `in_play` (each with its own
    /// unseen count): the tiles of one wonder share most of a pocket, so they
    /// age together. A count that fell starts that tile's clock again; a turn
    /// is counted once however often the explorer replans in it.
    fn note_wonder_ring_attempt(&self, g: &Game, chosen: Pos, in_play: &[(Pos, usize)]) {
        let feature = |pos: Pos| g.map.get(pos).and_then(|tile| tile.feature);
        let wonder = feature(chosen);
        let mut watch = self.wonder_ring_watch.borrow_mut();
        for (pos, unseen) in in_play {
            if feature(*pos) != wonder || g.wdist(*pos, chosen) > 2 * WONDER_RING_RADIUS {
                continue;
            }
            match watch.get_mut(pos) {
                Some((fewest, walked, last, _)) if *unseen >= *fewest => {
                    if *last != g.turn {
                        *walked += 1;
                        *last = g.turn;
                    }
                }
                _ => {
                    watch.insert(*pos, (*unseen, 1, g.turn, false));
                }
            }
        }
    }

    /// The nearest unseen tile within two of a natural wonder the player has
    /// seen within `WONDER_RING_RECON_CITY_RADIUS` of an own city, if this
    /// explorer is within `WONDER_RING_RECON_UNIT_RANGE` of it. Honours the
    /// same refusals as the frontier scan: retired ground, a visible hostile's
    /// reach, another explorer's held goal, water for a land unit kept ashore.
    /// See `wonder_ring_recon`.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::ai) fn wonder_ring_goal(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        dry_only: bool,
        dead: &HashSet<Pos>,
        threats: &[Pos],
        reserved: &[Pos],
    ) -> Option<Pos> {
        if g.players[pid].is_barbarian {
            return None;
        }
        let unit = g.units.get(&uid)?;
        let wonder_prox = board_wonder_proximity(g);
        if wonder_prox.wonder_indices.is_empty() {
            return None;
        }
        let tiles = g.map.tiles.values().as_slice();
        let explored = &g.players[pid].explored;
        if !wonder_prox
            .wonder_indices
            .iter()
            .any(|&idx| explored.contains(&tiles[idx].pos))
        {
            return None;
        }
        let cities: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| g.cities.get(&cid).map(|city| city.pos))
            .collect();
        if cities.is_empty() {
            return None;
        }
        // (distance from the explorer, goal, wonder tile, nearest own city).
        let mut best: Option<(i32, Pos, Pos, (Pos, i32))> = None;
        // The wonder tiles whose pockets are still being swept, each with its
        // unseen count. See `wonder_ring_stalled`.
        let mut in_play: Vec<(Pos, usize)> = Vec::new();
        SettlementRulesTable::with_rules(&g.rules, |rules_tbl| {
            for &idx in &wonder_prox.wonder_indices {
                let tile = &tiles[idx];
                let pos = tile.pos;
                if !explored.contains(&pos) {
                    continue;
                }
                let Some(city) = cities
                    .iter()
                    .map(|city| (*city, g.wdist(*city, pos)))
                    .min_by_key(|(city, distance)| (*distance, *city))
                else {
                    continue;
                };
                if city.1 > WONDER_RING_RECON_CITY_RADIUS {
                    continue;
                }
                let pocket_unseen = Self::wonder_pocket_unseen(g, pid, pos);
                if pocket_unseen == 0 || self.wonder_ring_stalled(g, pos, pocket_unseen) {
                    continue;
                }
                in_play.push((pos, pocket_unseen));
                for ring in g.wdisk(pos, WONDER_RING_RADIUS) {
                    if explored.contains(&ring) || dead.contains(&ring) {
                        continue;
                    }
                    let Some(ring_tile) = g.map.get(ring) else {
                        continue;
                    };
                    if ring_tile
                        .feature
                        .is_some_and(|f| rules_tbl.is_natural_wonder(f))
                        || !g.unit_can_traverse(uid, ring)
                        || (dry_only && g.rules.is_water(ring_tile))
                        || threats.iter().any(|threat| {
                            g.wdist(*threat, ring) <= crate::ai::EXPLORE_COMMIT_THREAT_RADIUS
                        })
                        || reserved.iter().any(|held| {
                            g.wdist(*held, ring) <= crate::ai::EXPLORE_COMMIT_SEPARATION
                        })
                    {
                        continue;
                    }
                    let distance = g.wdist(unit.pos, ring);
                    if distance > WONDER_RING_RECON_UNIT_RANGE {
                        continue;
                    }
                    if best.is_none_or(|(near, goal, _, _)| (distance, ring) < (near, goal)) {
                        best = Some((distance, ring, pos, city));
                    }
                }
            }
        });
        let (distance, goal, wonder, (city, city_distance)) = best?;
        self.note_wonder_ring_attempt(g, wonder, &in_play);
        let unseen = Self::wonder_pocket_unseen(g, pid, wonder);
        let kind = unit.kind;
        let name = g.map.tiles[&wonder]
            .feature
            .as_deref()
            .unwrap_or("a natural wonder");
        think!(self.journal, Military, Detail,
               "{kind} {uid} scouts the far side of {name}";
               "{unseen} tiles within two of a natural wonder {city_distance} tiles from {city:?} are \
                still unseen, and a Settler cannot price a site it has not seen; the nearest is \
                {distance} tiles away";
               goal);
        Some(goal)
    }

    /// Version two of [`Self::wonder_ring_goal`]. It preserves every V1 trigger
    /// and refusal, then considers the nearest eligible goal and the goals one
    /// tile beyond it. The one whose sight disk exposes the most of its
    /// wonder's radius-two pocket wins, distance next. The detour is therefore
    /// capped at one tile while each trip is at least as informative as V1's.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::ai) fn wonder_ring_goal_2(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        dry_only: bool,
        dead: &HashSet<Pos>,
        threats: &[Pos],
        reserved: &[Pos],
    ) -> Option<Pos> {
        if g.players[pid].is_barbarian {
            return None;
        }
        let unit = g.units.get(&uid)?;
        let wonder_prox = board_wonder_proximity(g);
        if wonder_prox.wonder_indices.is_empty() {
            return None;
        }
        let tiles = g.map.tiles.values().as_slice();
        let explored = &g.players[pid].explored;
        if !wonder_prox
            .wonder_indices
            .iter()
            .any(|&idx| explored.contains(&tiles[idx].pos))
        {
            return None;
        }
        let cities: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| g.cities.get(&cid).map(|city| city.pos))
            .collect();
        if cities.is_empty() {
            return None;
        }

        // (distance, goal, pocket tiles exposed, wonder, nearest own city,
        // unseen pocket size). The candidate set deliberately matches V1's;
        // only the ordering below changes.
        let mut candidates: Vec<WonderRingReconCandidate> = Vec::new();
        // The wonder tiles whose pockets are still being swept, each with its
        // unseen count. See `wonder_ring_stalled`.
        let mut in_play: Vec<(Pos, usize)> = Vec::new();
        let unit_sight = g.unit_sight(uid);
        SettlementRulesTable::with_rules(&g.rules, |rules_tbl| {
            for &idx in &wonder_prox.wonder_indices {
                let tile = &tiles[idx];
                let wonder = tile.pos;
                if !explored.contains(&wonder) {
                    continue;
                }
                let Some(city) = cities
                    .iter()
                    .map(|city| (*city, g.wdist(*city, wonder)))
                    .min_by_key(|(city, distance)| (*distance, *city))
                else {
                    continue;
                };
                if city.1 > WONDER_RING_RECON_CITY_RADIUS {
                    continue;
                }
                let pocket = g.wdisk(wonder, WONDER_RING_RADIUS);
                let unseen = pocket
                    .iter()
                    .filter(|ring| !explored.contains(ring))
                    .count();
                if unseen == 0 || self.wonder_ring_stalled(g, wonder, unseen) {
                    continue;
                }
                in_play.push((wonder, unseen));
                for &goal in &pocket {
                    if explored.contains(&goal) || dead.contains(&goal) {
                        continue;
                    }
                    let Some(goal_tile) = g.map.get(goal) else {
                        continue;
                    };
                    if goal_tile
                        .feature
                        .is_some_and(|f| rules_tbl.is_natural_wonder(f))
                        || !g.unit_can_traverse(uid, goal)
                        || (dry_only && g.rules.is_water(goal_tile))
                        || threats.iter().any(|threat| {
                            g.wdist(*threat, goal) <= crate::ai::EXPLORE_COMMIT_THREAT_RADIUS
                        })
                        || reserved.iter().any(|held| {
                            g.wdist(*held, goal) <= crate::ai::EXPLORE_COMMIT_SEPARATION
                        })
                    {
                        continue;
                    }
                    let distance = g.wdist(unit.pos, goal);
                    if distance > WONDER_RING_RECON_UNIT_RANGE {
                        continue;
                    }
                    let revealed = pocket
                        .iter()
                        .filter(|site| {
                            !explored.contains(site) && g.wdist(**site, goal) <= unit_sight
                        })
                        .count();
                    candidates.push((distance, goal, revealed, wonder, city, unseen));
                }
            }
        });
        let nearest = candidates.iter().map(|candidate| candidate.0).min()?;
        let (distance, goal, revealed, wonder, (city, city_distance), unseen) = candidates
            .into_iter()
            .filter(|candidate| candidate.0 <= nearest + 1)
            .max_by_key(|(distance, goal, revealed, _, _, _)| {
                (
                    *revealed,
                    std::cmp::Reverse(*distance),
                    std::cmp::Reverse(*goal),
                )
            })?;
        self.note_wonder_ring_attempt(g, wonder, &in_play);
        let kind = unit.kind;
        let name = g.map.tiles[&wonder]
            .feature
            .as_deref()
            .unwrap_or("a natural wonder");
        think!(self.journal, Military, Detail,
               "{kind} {uid} scouts the far side of {name}, most revealing first";
               "{unseen} tiles within two of a natural wonder {city_distance} tiles from \
                {city:?} are still unseen; {goal:?} is {distance} tiles away (the nearest goal \
                is {nearest}) and its sight disk covers {revealed} of them";
               goal);
        Some(goal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Action;
    use crate::name::Name;

    /// A one-player board flattened to grassland, with an interior tile whose
    /// radius-three disk is entirely on the map, and one of its neighbours.
    fn flat_board() -> (Game, Pos, Pos) {
        let mut game = Game::new_full(1, 20, 14, 91_003, 120, 0, false);
        for unit in game.player_unit_ids(0) {
            game.remove_unit(unit);
        }
        for tile in game.map.tiles.values_mut() {
            tile.terrain = Name::new("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
            tile.district = None;
            tile.wonder = None;
            tile.owner_city = None;
            tile.river_edges = [false; 6];
            tile.cliff_edges = [false; 6];
        }
        let center = game
            .map
            .tiles
            .keys()
            .copied()
            .find(|position| game.wdisk(*position, 3).len() == 37)
            .expect("the test map has an interior tile");
        let beside = game
            .nbrs(center)
            .into_iter()
            .find(|position| game.map.get(*position).is_some())
            .expect("the center has a neighbour");
        (game, center, beside)
    }

    #[test]
    fn a_wonder_in_the_footprint_reads_no_better_without_the_gene_and_better_with_it() {
        let (plain, center, beside) = flat_board();
        let mut with_wonder = plain.clone();
        with_wonder.map.tiles.get_mut(&beside).unwrap().feature = Some(Name::new("mount_roraima"));
        assert!(with_wonder.tile_is_natural_wonder(&with_wonder.map.tiles[&beside]));

        let stock = AdvancedAi::new();
        let plain_stock = stock.settlement_static_value_uncached(&plain, 0, center);
        let wonder_stock = stock.settlement_static_value_uncached(&with_wonder, 0, center);
        assert!(
            wonder_stock < plain_stock + 1.0,
            "the mechanism: off the gene an impassable wonder tile is a lost job, and the only \
             credit is the district planner's Holy Site adjacency, under a point \
             ({wonder_stock:.1} vs {plain_stock:.1})"
        );

        let mut gene = AdvancedAi::new();
        gene.enable_wonder_adjacent_sites_2();
        let plain_gene = gene.settlement_static_value_uncached(&plain, 0, center);
        assert!(
            (plain_gene - plain_stock).abs() < 1e-9,
            "away from a wonder the gene changes nothing ({plain_gene:.1} vs {plain_stock:.1})"
        );
        let wonder_gene = gene.settlement_static_value_uncached(&with_wonder, 0, center);
        assert!(
            wonder_gene > plain_stock + 10.0 + WONDER_FOOTPRINT_TILE_VALUE,
            "beside Roraima the site must read materially better, the projection plus one \
             wonder tile's credit ({wonder_gene:.1} vs {plain_stock:.1})"
        );
    }

    #[test]
    fn the_projection_is_the_engines_rule_and_only_the_gene_pays_it() {
        let (mut game, center, beside) = flat_board();
        game.map.tiles.get_mut(&beside).unwrap().feature = Some(Name::new("mount_roraima"));
        let tile = &game.map.tiles[&center];
        let bare = game.rules.tile_yields(tile);
        let stock = AdvancedAi::new().site_work_yields(&game, center, tile);
        assert_eq!(
            stock, bare,
            "off the gene the site model reads the tile alone"
        );

        let mut gene = AdvancedAi::new();
        gene.enable_wonder_adjacent_sites_2();
        let paid = gene.site_work_yields(&game, center, tile);
        assert_eq!(
            paid.science,
            bare.science + 1.0,
            "Roraima projects +1 Science"
        );
        assert_eq!(paid.faith, bare.faith + 1.0, "Roraima projects +1 Faith");
        assert_eq!(paid.food, bare.food);
        assert_eq!(paid.production, bare.production);

        // A tile two away is not a neighbour and gets nothing.
        let far = game
            .wdisk(center, 2)
            .into_iter()
            .find(|position| {
                game.wdist(*position, beside) == 2 && game.wdist(*position, center) == 2
            })
            .expect("a ring-two tile away from the wonder");
        let far_tile = &game.map.tiles[&far];
        assert_eq!(
            gene.site_work_yields(&game, far, far_tile),
            game.rules.tile_yields(far_tile)
        );

        // Only the gene pays the flat footprint credit, per wonder tile, capped.
        assert_eq!(
            gene.wonder_footprint_value(&game, &game.wdisk(center, 2)),
            WONDER_FOOTPRINT_TILE_VALUE
        );
        assert_eq!(
            AdvancedAi::new().wonder_footprint_value(&game, &game.wdisk(center, 2)),
            0.0
        );
        let mut four = game.clone();
        for position in four.wdisk(center, 2) {
            if position != center {
                four.map.tiles.get_mut(&position).unwrap().feature =
                    Some(Name::new("mount_roraima"));
            }
        }
        assert_eq!(
            gene.wonder_footprint_value(&four, &four.wdisk(center, 2)),
            WONDER_FOOTPRINT_CAP
        );

        // The gene orders a ranking scan's prefilter the same way.
        let bare_order = AdvancedAi::settlement_prefilter_score(&game, 0, center)
            + AdvancedAi::early_city_water_adjustment(&game, 0, center);
        assert!(gene.settlement_prefilter_score_for(&game, 0, center) > bare_order);
        assert_eq!(
            AdvancedAi::new().settlement_prefilter_score_for(&game, 0, center),
            bare_order
        );
    }

    /// A board with an own city, a wonder three tiles east of it whose far
    /// side is fog, and a Scout on the explored disk's west edge, where the
    /// nearest fog is one tile further west.
    fn wonder_pocket_board() -> (Game, Pos, Pos, u32) {
        let (mut game, city_pos, _) = flat_board();
        let settler = game.spawn_test_unit("settler", 0, city_pos);
        game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        // The wonder: three tiles east on the same row.
        let wonder = game
            .wdisk(city_pos, 3)
            .into_iter()
            .filter(|position| game.wdist(*position, city_pos) == 3 && position.1 == city_pos.1)
            .max()
            .expect("a tile three east of the city");
        game.map.tiles.get_mut(&wonder).unwrap().feature = Some(Name::new("mount_roraima"));
        // Explored: the city's radius-five disk, minus the wonder's far side.
        let explored = game
            .wdisk(city_pos, 5)
            .into_iter()
            .filter(|position| {
                !(game.wdist(*position, wonder) <= WONDER_RING_RADIUS
                    && game.wdist(*position, city_pos) > game.wdist(wonder, city_pos))
            })
            .collect::<std::collections::BTreeSet<_>>();
        assert!(explored.contains(&wonder));
        game.players[0].explored = explored.into();
        // The Scout on the disk's west edge, five tiles west of the city.
        let edge = game
            .wdisk(city_pos, 5)
            .into_iter()
            .filter(|position| game.wdist(*position, city_pos) == 5 && position.1 == city_pos.1)
            .min()
            .expect("a tile five west of the city");
        let scout = game.spawn_test_unit("scout", 0, edge);
        (game, city_pos, wonder, scout)
    }

    #[test]
    fn the_scout_walks_the_wonders_unseen_ring_only_under_the_gene() {
        let (game, city_pos, wonder, scout) = wonder_pocket_board();
        let stock = BasicAi::new();
        let frontier = stock
            .exploration_goal(&game, 0, scout, false)
            .expect("fog remains west of the scout");
        assert!(
            game.wdist(frontier, wonder) > WONDER_RING_RADIUS,
            "stock walks to the nearest fog, west, not to the wonder's far side ({frontier:?})"
        );

        let mut gene = BasicAi::new();
        gene.wonder_ring_recon = true;
        let ring = gene
            .exploration_goal(&game, 0, scout, false)
            .expect("the wonder's far side is a goal");
        assert!(
            game.wdist(ring, wonder) <= WONDER_RING_RADIUS,
            "the gene sends the scout to the unseen ring ({ring:?} is not within two of {wonder:?})"
        );
        assert!(!game.players[0].explored.contains(&ring));
        assert!(
            game.wdist(ring, city_pos) > game.wdist(wonder, city_pos),
            "the goal is on the far side, the ground the capital's sight cannot reach"
        );

        // With the far side seen, the gene falls back to the ordinary frontier.
        let mut seen = game.clone();
        for position in seen.wdisk(wonder, WONDER_RING_RADIUS) {
            seen.players[0].explored.insert(position);
        }
        assert_eq!(
            gene.exploration_goal(&seen, 0, scout, false),
            Some(frontier)
        );
    }

    #[test]
    fn live_opening_scouts_a_known_wonder_before_the_ordinary_frontier() {
        let (mut game, _, wonder, scout) = wonder_pocket_board();
        let mut live = BasicAi::new();
        live.garrison_under_fire = true;
        let goal = live.exploration_goal(&game, 0, scout, false).unwrap();
        assert!(game.wdist(goal, wonder) <= WONDER_RING_RADIUS);
        assert!(!game.players[0].explored.contains(&goal));
        // Discovery, not omniscient map data, triggers the detour.
        game.players[0].explored.remove(&wonder);
        let ordinary = BasicAi::new().exploration_goal(&game, 0, scout, false);
        assert_eq!(live.exploration_goal(&game, 0, scout, false), ordinary);
        game.players[0].explored.insert(wonder);
        game.players[0].techs.insert(crate::name!("machinery"));
        assert_eq!(live.exploration_goal(&game, 0, scout, false), ordinary);
    }

    #[test]
    fn the_sweep_leaves_a_pocket_that_has_stopped_giving_up_ground() {
        let live = || {
            let mut ai = BasicAi::new();
            ai.garrison_under_fire = true;
            ai
        };
        let version_one = || {
            let mut ai = BasicAi::new();
            ai.wonder_ring_recon = true;
            ai
        };
        let version_two = || {
            let mut ai = BasicAi::new();
            ai.wonder_ring_recon_2 = true;
            ai
        };
        for (label, ai) in [
            ("the live opening", live()),
            ("version one", version_one()),
            ("version two", version_two()),
        ] {
            let (mut game, _, wonder, scout) = wonder_pocket_board();
            let ordinary = BasicAi::new().exploration_goal(&game, 0, scout, false);
            let sweeps = |game: &Game| {
                ai.exploration_goal(game, 0, scout, false)
                    .is_some_and(|goal| game.wdist(goal, wonder) <= WONDER_RING_RADIUS)
            };
            // Sent at the pocket on three turns with nothing new seen. A
            // replan inside a turn does not age it.
            for _ in 0..WONDER_RING_STALL_TURNS {
                assert!(
                    sweeps(&game),
                    "{label}: still sweeping on turn {}",
                    game.turn
                );
                assert!(sweeps(&game), "{label}: a replan is the same turn");
                game.turn += 1;
            }
            assert_eq!(
                ai.exploration_goal(&game, 0, scout, false),
                ordinary,
                "{label}: the fourth turn takes the ordinary frontier"
            );
            game.turn += 5;
            assert_eq!(ai.exploration_goal(&game, 0, scout, false), ordinary);

            // Anything that uncovers a tile of the pocket reopens it, with a
            // fresh three turns.
            let uncovered = game
                .wdisk(wonder, WONDER_RING_RADIUS)
                .into_iter()
                .find(|position| !game.players[0].explored.contains(position))
                .expect("the far side is still fog");
            game.players[0].explored.insert(uncovered);
            for _ in 0..WONDER_RING_STALL_TURNS {
                assert!(sweeps(&game), "{label}: reopened on turn {}", game.turn);
                game.turn += 1;
            }
            assert_eq!(ai.exploration_goal(&game, 0, scout, false), ordinary);
        }
    }

    #[test]
    fn a_sweep_that_keeps_uncovering_ground_is_never_cut_short() {
        let (mut game, _, wonder, scout) = wonder_pocket_board();
        let mut live = BasicAi::new();
        live.garrison_under_fire = true;
        // Two turns at each count, one tile uncovered between them: the
        // pocket is walked until nothing of it is unseen.
        loop {
            let unseen = game
                .wdisk(wonder, WONDER_RING_RADIUS)
                .into_iter()
                .filter(|position| !game.players[0].explored.contains(position))
                .collect::<Vec<_>>();
            let Some(next) = unseen.first().copied() else {
                break;
            };
            for _ in 0..WONDER_RING_STALL_TURNS - 1 {
                let goal = live.exploration_goal(&game, 0, scout, false).unwrap();
                assert!(
                    unseen.contains(&goal),
                    "{} unseen on turn {}: {goal:?} is not one of them",
                    unseen.len(),
                    game.turn
                );
                game.turn += 1;
            }
            game.players[0].explored.insert(next);
        }
        assert_eq!(
            live.exploration_goal(&game, 0, scout, false),
            BasicAi::new().exploration_goal(&game, 0, scout, false)
        );
    }

    #[test]
    fn a_pocket_nobody_walked_to_is_not_stalled_by_the_calendar() {
        let (mut game, _, wonder, scout) = wonder_pocket_board();
        let mut live = BasicAi::new();
        live.garrison_under_fire = true;
        let first = live.exploration_goal(&game, 0, scout, false).unwrap();
        assert!(game.wdist(first, wonder) <= WONDER_RING_RADIUS);
        // Twenty turns pass with no explorer sent (the Scout died, say). The
        // next one still gets its turns at the pocket.
        game.turn += 20;
        let later = live.exploration_goal(&game, 0, scout, false).unwrap();
        assert!(game.wdist(later, wonder) <= WONDER_RING_RADIUS);
    }

    #[test]
    fn version_two_reveals_at_least_as_much_for_at_most_one_extra_tile() {
        let (game, _, wonder, scout) = wonder_pocket_board();
        let mut original = BasicAi::new();
        original.wonder_ring_recon = true;
        let v1_goal = original
            .exploration_goal(&game, 0, scout, false)
            .expect("V1 finds the pocket");
        let mut gene = BasicAi::new();
        gene.wonder_ring_recon_2 = true;
        let goal = gene
            .exploration_goal(&game, 0, scout, false)
            .expect("V2 preserves V1's unseen wonder pocket");
        assert!(game.wdist(goal, wonder) <= WONDER_RING_RADIUS);
        assert!(
            game.wdist(game.units[&scout].pos, goal)
                <= game.wdist(game.units[&scout].pos, v1_goal) + 1,
            "V2's information gain may cost at most one extra tile"
        );
        assert!(!game.players[0].explored.contains(&goal));
        let revealed = |at| {
            game.wdisk(wonder, WONDER_RING_RADIUS)
                .into_iter()
                .filter(|position| {
                    !game.players[0].explored.contains(position)
                        && game.wdist(*position, at) <= game.unit_sight(scout)
                })
                .count()
        };
        assert!(
            revealed(goal) >= revealed(v1_goal),
            "V2 never reveals less of the pocket than V1's nearest-tile choice"
        );
    }

    #[test]
    fn version_two_keeps_the_work_ring_because_the_site_model_needs_it() {
        let (game, _, wonder, scout) = wonder_pocket_board();
        let mut centres_known = game.clone();
        for position in centres_known.nbrs(wonder) {
            centres_known.players[0].explored.insert(position);
        }
        assert!(
            centres_known
                .wdisk(wonder, WONDER_RING_RADIUS)
                .into_iter()
                .any(|position| !centres_known.players[0].explored.contains(&position)),
            "the work ring deliberately retains fog"
        );

        let mut original = BasicAi::new();
        original.wonder_ring_recon = true;
        let v1_goal = original
            .exploration_goal(&centres_known, 0, scout, false)
            .expect("V1 still vacuums the work ring");
        assert!(centres_known.wdist(v1_goal, wonder) <= WONDER_RING_RADIUS);

        let mut second = BasicAi::new();
        second.wonder_ring_recon_2 = true;
        let v2_goal = second
            .exploration_goal(&centres_known, 0, scout, false)
            .expect("V2 preserves the work-tile information V1's city result depended on");
        assert!(
            centres_known.wdist(v2_goal, wonder) <= WONDER_RING_RADIUS,
            "the remaining work ring still wins over the generic frontier"
        );
    }

    #[test]
    fn version_two_preserves_v1_when_no_adjacent_site_is_legal() {
        let (game, _, wonder, scout) = wonder_pocket_board();
        let mut original = BasicAi::new();
        original.w.min_city_dist = 20.0;
        original.wonder_ring_recon = true;
        let v1_goal = original
            .exploration_goal(&game, 0, scout, false)
            .expect("V1 ignores whether the pocket can seat a city");
        assert!(game.wdist(v1_goal, wonder) <= WONDER_RING_RADIUS);

        let mut second = BasicAi::new();
        second.w.min_city_dist = 20.0;
        second.wonder_ring_recon_2 = true;
        let v2_goal = second
            .exploration_goal(&game, 0, scout, false)
            .expect("V2 preserves V1's trigger even without a legal city centre");
        assert!(
            game.wdist(v2_goal, wonder) <= WONDER_RING_RADIUS,
            "V2 preserves V1's pocket instead of adding a settlement gate"
        );
    }

    #[test]
    fn version_two_preserves_v1_after_the_expansion_window() {
        let (game, _, wonder, scout) = wonder_pocket_board();
        let mut original = BasicAi::new();
        original.w.city_target = 1.0;
        original.w.settler_stop_turn = 0.0;
        original.wonder_ring_recon = true;
        let v1_goal = original
            .exploration_goal(&game, 0, scout, false)
            .expect("V1 scouts independently of the expansion horizon");
        assert!(game.wdist(v1_goal, wonder) <= WONDER_RING_RADIUS);

        let mut second = BasicAi::new();
        second.w.city_target = 1.0;
        second.w.settler_stop_turn = 0.0;
        second.wonder_ring_recon_2 = true;
        let v2_goal = second
            .exploration_goal(&game, 0, scout, false)
            .expect("V2 preserves V1 after the expansion horizon");
        assert!(game.wdist(v2_goal, wonder) <= WONDER_RING_RADIUS);
    }

    #[test]
    fn wonder_ring_recon_versions_are_mutually_exclusive() {
        let mut ai = AdvancedAi::new();
        ai.enable_wonder_ring_recon();
        assert!(ai.base.wonder_ring_recon);
        assert!(!ai.base.wonder_ring_recon_2);

        ai.enable_wonder_ring_recon_2();
        assert!(!ai.base.wonder_ring_recon);
        assert!(ai.base.wonder_ring_recon_2);

        ai.enable_wonder_ring_recon();
        assert!(ai.base.wonder_ring_recon);
        assert!(!ai.base.wonder_ring_recon_2);
    }

    #[test]
    fn a_wonder_far_from_every_city_is_not_a_ring_to_scout() {
        let (mut game, city_pos, wonder, scout) = wonder_pocket_board();
        // Move the wonder out of settling range: seven tiles east.
        game.map.tiles.get_mut(&wonder).unwrap().feature = None;
        let far = game
            .map
            .tiles
            .keys()
            .copied()
            .filter(|position| position.1 == city_pos.1 && game.wdist(*position, city_pos) == 7)
            .max()
            .expect("a tile seven east of the city");
        game.map.tiles.get_mut(&far).unwrap().feature = Some(Name::new("mount_roraima"));
        game.players[0].explored.insert(far);
        let mut gene = BasicAi::new();
        gene.wonder_ring_recon = true;
        let goal = gene
            .exploration_goal(&game, 0, scout, false)
            .expect("fog remains");
        assert!(
            game.wdist(goal, far) > WONDER_RING_RADIUS,
            "a wonder seven tiles from home is a frontier like any other ({goal:?})"
        );
    }
}
