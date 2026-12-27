//! Recon disruption: the `pass-picket-2` opt-in gene spends the idle recon
//! arm on the neighbours — hold the pass, watch the border.
//!
//! Operator goal (2026-08-24): *"a heuristic for … our recon units to disrupt
//! and suppress our enemies — particularly neighboring civs. … block
//! important chokepoints, such as mountain passes … scout out their territory
//! … keep an eye on our neighboring civs and watch their movements."* The
//! companion `settler-screen` gene (screen a seen rival Settler with two to
//! four units) left the code on 2026-09-08 by operator directive: rank 263,
//! P(>0) 0.5%, pooled Diff -1.15 pp; its measurements stay in the ranking's
//! "Removed from the code" table.
//!
//! ## The engine facts the gene rests on
//!
//! 1. At peace, a Settler can **cross** a soldier, but cannot end its
//!    move on one (`Game::can_pass`, `Game::can_stop`). A rough pass may
//!    take all its movement. On a flat pass it can walk straight through
//!    unless we also cover the next landing. See `intercept`.
//! 2. A pass is a tile whose removal cuts a known land route. The post
//!    watches that route. Only a visible Settler justifies taking a Scout
//!    away from a live exploration order to deny an arrival.
//! 3. **General units are planned in parallel** on clones of the controller
//!    (`advanced_units`), so anything two units must agree on has to be
//!    decided before the batch from the start-of-turn board. The gene draws
//!    one plan per turn ([`AdvancedAi::recon_disruption_plan`]); a unit's
//!    step only reads its own order.
//!
//! ## The gene
//!
//! - **`pass-picket-2`** — [`AdvancedAi::plan_pickets`]: for every met major at
//!   peace whose nearest city is within [`NEIGHBOUR_RANGE`] of ours, the land
//!   walk between the two cities is read and the first articulation tile
//!   outside their borders on the rival's side is the post; when the walk has
//!   no single tile that cuts it, the post is the first tile of the walk
//!   outside their borders — a border watch that sees what comes out. A
//!   recon unit with nothing left to explore walks to its post and holds it.
//!   On the way there, a Scout can chart a nearby approach if it reveals new
//!   ground. A visible Settler can prompt an immediate interception. A
//!   Scout near our own Settler's destination can also guard its approach
//!   for the first three turns of the walk. Other posts yield to exploration.
//!
//! These orders yield to war, escort duties and immediate danger.
//!
//! ## Where each hook sits
//!
//! - `recon_disruption_plan`: `advanced_units`, after the once-per-turn
//!   tactical passes and before the unit loop — once per turn, from the
//!   start-of-turn board.
//! - `recon_disruption_step`: the peacetime tail of
//!   `advanced_military_step_with_decline`, immediately before
//!   `BasicAi::military_step` — after every raider, camp, village, staging
//!   and home-return order, so only a unit nothing else wanted gets here.
//!
//! Both hooks are off in `AdvancedAi::new()` and `legacy()`, a `Kind::OptIn` row in
//! `genes.rs`, and byte-identical when off (the plan returns before reading
//! the board). Fires probe under `docs/gene_screens/fires/`.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::AdvancedAi;
use crate::game::Game;
use crate::think;
use crate::Pos;

mod frontier_watch;
mod intercept;

/// A neighbour is a met major at peace whose nearest city is within this of
/// ours.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn NEIGHBOUR_RANGE() -> i32 { crate::ai::knobs::i(1092, 18) }
/// A post is re-read every this many turns, and at once when it no longer
/// stands (a border grew over it, a city rose on it).
#[allow(non_snake_case)]
#[inline(always)]
fn PICKET_REFRESH() -> u32 { crate::ai::knobs::u(1193, 10) }
/// Slack around the straight line between the two cities inside which the
/// walk between them is read.
#[allow(non_snake_case)]
#[inline(always)]
fn PICKET_WINDOW_SLACK() -> i32 { crate::ai::knobs::i(1194, 6) }
/// A post stands at least this far from the rival's city.
#[allow(non_snake_case)]
#[inline(always)]
fn PICKET_MIN_FROM_CITY() -> i32 { crate::ai::knobs::i(1192, 2) }
/// Maximum distance a surplus idle land soldier walks to picket an uncovered
/// pass under `pass-picket-2`.
#[allow(non_snake_case)]
#[inline(always)]
fn SURPLUS_PICKET_RANGE() -> i32 { crate::ai::knobs::i(1712, 10) }
/// Maximum distance an idle unit steps to body-block a visible rival Settler
/// approaching our frontier or planned city site.
#[allow(non_snake_case)]
#[inline(always)]
fn SETTLER_BLOCK_REACH() -> i32 { crate::ai::knobs::i(1544, 4) }
/// Rival Settlers within this distance of our cities trigger peacetime
/// frontier body-blocking.
#[allow(non_snake_case)]
#[inline(always)]
fn FRONTIER_SETTLER_RANGE() -> i32 { crate::ai::knobs::i(740, 7) }

/// The orders the gene drew for this turn.
#[derive(Clone, Debug, Default)]
pub(super) struct ReconPlan {
    /// The turn the plan was drawn for; a step on any other turn has no
    /// orders.
    turn: Option<u32>,
    /// One post per neighbour.
    posts: BTreeMap<usize, PicketPost>,
    /// Post assignments by unit.
    pickets: BTreeMap<u32, Pos>,
    /// Peacetime Settler/frontier body-block assignments by unit (`pass-picket-2`).
    blocks: BTreeMap<u32, Pos>,
    /// Units covering our planned site, every forward stop, or every
    /// forward landing far enough from known cities to found on.
    /// A speculative block in open country never interrupts exploration.
    urgent: BTreeSet<u32>,
}

impl ReconPlan {
    /// The post drawn for a neighbour, for explainers and tests.
    #[cfg(test)]
    pub(super) fn post(&self, rival: usize) -> Option<&PicketPost> {
        self.posts.get(&rival)
    }

    /// The post a unit was sent to, for explainers and tests.
    #[cfg(test)]
    pub(super) fn picket(&self, uid: u32) -> Option<Pos> {
        self.pickets.get(&uid).copied()
    }

    /// The Settler body-block tile a unit was sent to, for explainers and tests.
    #[cfg(test)]
    pub(super) fn block(&self, uid: u32) -> Option<Pos> {
        self.blocks.get(&uid).copied()
    }
}

/// A picket post toward one neighbour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PicketPost {
    /// The tile held.
    pub(super) at: Pos,
    /// The turn the walk was read.
    read_on: u32,
    /// `true` when holding the tile cuts the walk between the two cities;
    /// `false` for a border watch on a walk no single tile cuts.
    pub(super) pass: bool,
}

impl AdvancedAi {
    /// Draw this turn's recon orders from the start-of-turn board. Nothing is
    /// read with the gene off.
    pub(super) fn recon_disruption_plan(&mut self, g: &Game, pid: usize) {
        if !self.pass_picket_2 {
            return;
        }
        if g.is_arena() || self.base.minor || self.base.barb {
            return;
        }
        let mut plan = ReconPlan {
            turn: Some(g.turn),
            posts: std::mem::take(&mut self.recon_disruption.posts),
            ..ReconPlan::default()
        };
        self.plan_pickets(g, pid, &mut plan);
        self.plan_settler_blocks(g, pid, &mut plan);
        self.recon_disruption = plan;
    }

    /// Whether `other` is a neighbour the gene acts against: a met major
    /// on another team, at peace with us.
    fn disruption_rival(g: &Game, pid: usize, other: usize) -> bool {
        other != pid
            && g.players[other].is_major()
            && g.has_met(pid, other)
            && !g.same_team(pid, other)
            && !g.is_at_war(pid, other)
    }

    /// Whether this is a unit the gene may send, and whether it is recon.
    /// The seat's own land military unit, except a settler guard; a unit that
    /// is not recon stays in the city it garrisons.
    fn disruption_unit(&self, g: &Game, pid: usize, uid: u32) -> Option<bool> {
        let unit = g.units.get(&uid)?;
        let spec = &g.rules.units[unit.kind];
        if unit.owner != pid
            || spec.class != "military"
            || matches!(spec.domain.as_deref(), Some("sea" | "air"))
            || g.is_embarked(unit)
        {
            return None;
        }
        if self.settler_guards.values().any(|guard| *guard == uid) {
            return None;
        }
        let recon = spec.promotion_class == "recon";
        if !recon && g.city_at(unit.pos).is_some() {
            return None;
        }
        Some(recon)
    }

    // ------------------------------------------------------------------
    // pass-picket-2
    // ------------------------------------------------------------------

    /// Unknown exits may still be open. A path through fog alone is
    /// insufficient reason to tie down a second soldier.
    fn pass_width(g: &Game, pid: usize, at: Pos) -> usize {
        g.nbrs(at)
            .into_iter()
            .filter(|p| {
                !g.players[pid].explored.contains(p)
                    || g.map
                        .get(*p)
                        .is_some_and(|t| !g.rules.is_water(t) && g.rules.is_passable(t))
            })
            .count()
    }

    /// One post per neighbour, and a recon unit for each.
    fn plan_pickets(&self, g: &Game, pid: usize, plan: &mut ReconPlan) {
        let explored = &g.players[pid].explored;
        let ours: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|city| g.cities[&city].pos)
            .collect();
        if ours.is_empty() {
            plan.posts.clear();
            return;
        }
        let mut posts: BTreeMap<usize, PicketPost> = BTreeMap::new();
        for rival in 0..g.players.len() {
            if !Self::disruption_rival(g, pid, rival) {
                continue;
            }
            let theirs: Vec<Pos> = g
                .player_city_ids(rival)
                .into_iter()
                .map(|city| g.cities[&city].pos)
                .filter(|pos| explored.contains(pos))
                .collect();
            let Some((span, home, away)) = ours
                .iter()
                .flat_map(|home| {
                    theirs
                        .iter()
                        .map(move |away| (g.wdist(*home, *away), *home, *away))
                })
                .min()
            else {
                continue;
            };
            if span > NEIGHBOUR_RANGE() {
                continue;
            }
            if let Some(post) = plan.posts.get(&rival) {
                if post.read_on + PICKET_REFRESH() > g.turn && Self::post_stands(g, pid, post.at) {
                    posts.insert(rival, *post);
                    continue;
                }
            }
            if let Some(post) = Self::read_picket_post(g, pid, rival, home, away) {
                posts.insert(rival, post);
            }
        }
        plan.posts = posts;
        // The nearest free recon unit to each post, one per post.
        let mut recon: Vec<u32> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| self.disruption_unit(g, pid, *uid) == Some(true))
            .collect();
        let mut covered: BTreeSet<Pos> = BTreeSet::new();
        for post in plan.posts.values() {
            if covered.contains(&post.at) {
                continue;
            }
            let Some(index) = recon
                .iter()
                .enumerate()
                .min_by_key(|(_, uid)| (g.wdist(g.units[uid].pos, post.at), **uid))
                .map(|(index, _)| index)
            else {
                break;
            };
            let uid = recon.swap_remove(index);
            plan.pickets.insert(uid, post.at);
            covered.insert(post.at);
        }
        // A spare soldier can hold an uncovered pass or take over from
        // a distant Scout. Never draw the last soldier away from home.
        if plan.posts.is_empty() || Self::at_non_barbarian_war(g, pid) {
            return;
        }
        let units = g.player_unit_ids(pid);
        let land = units.iter().filter(|uid| {
            let spec = &g.rules.units[g.units[uid].kind];
            spec.class == "military" && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
        });
        if land.take(2).count() < 2 {
            return;
        }
        let mut surplus: Vec<u32> = units
            .into_iter()
            .filter(|uid| self.disruption_unit(g, pid, *uid) == Some(false))
            .collect();
        for (&rival, post) in &plan.posts {
            if !post.pass || g.are_allied(pid, rival) || surplus.is_empty() {
                continue;
            }
            let index = if covered.contains(&post.at) {
                let Some((&scout, _)) = plan.pickets.iter().find(|&(&uid, &tile)| {
                    tile == post.at && self.disruption_unit(g, pid, uid) == Some(true)
                }) else {
                    continue;
                };
                if g.wdist(g.units[&scout].pos, post.at) <= SETTLER_BLOCK_REACH() {
                    continue;
                }
                let Some(index) = self.local_pass_guard(g, pid, post.at, &surplus) else {
                    continue;
                };
                plan.pickets.remove(&scout);
                index
            } else {
                let Some(index) = surplus
                    .iter()
                    .enumerate()
                    .filter(|(_, uid)| g.wdist(g.units[uid].pos, post.at) <= SURPLUS_PICKET_RANGE())
                    .min_by_key(|(_, uid)| (g.wdist(g.units[uid].pos, post.at), **uid))
                    .map(|(index, _)| index)
                else {
                    continue;
                };
                index
            };
            plan.pickets.insert(surplus.swap_remove(index), post.at);
            covered.insert(post.at);
        }
    }

    /// A distant Scout can keep exploring if a healthy, uncommitted
    /// soldier can occupy the narrow pass in one safe step.
    fn local_pass_guard(&self, g: &Game, pid: usize, at: Pos, surplus: &[u32]) -> Option<usize> {
        if Self::pass_width(g, pid, at) > 3 || g.fallout_at(at) {
            return None;
        }
        let (_, _, index) = surplus
            .iter()
            .enumerate()
            .filter_map(|(index, &uid)| {
                let here = g.units[&uid].pos;
                let distance = g.wdist(here, at);
                (distance <= 1
                    && self.ready_to_intercept(g, pid, uid)
                    && (here == at || g.path_to(uid, at).is_some()))
                .then_some((distance, uid, index))
            })
            .min()?;
        (!self.danger_field(g, pid, true).reaches_tile(at)).then_some(index)
    }

    /// Whether `pid` is currently at war with any living major or city-state.
    fn at_non_barbarian_war(g: &Game, pid: usize) -> bool {
        (0..g.players.len()).any(|other| {
            other != pid
                && g.players[other].alive
                && !g.players[other].is_barbarian
                && g.is_at_war(pid, other)
        })
    }

    /// Reserve immediate arrivals against visible peaceful Settlers, nearest
    /// to home first. All units read the same assignments during their turn.
    fn plan_settler_blocks(&self, g: &Game, pid: usize, plan: &mut ReconPlan) {
        if Self::at_non_barbarian_war(g, pid) {
            return;
        }
        let ours: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        if ours.is_empty() {
            return;
        }
        let visible = self.battlefront_visibility(g, pid);
        let mut rival_settlers: Vec<(i32, Pos, u32, Pos)> = Vec::new();
        for rival in 0..g.players.len() {
            if !Self::disruption_rival(g, pid, rival) {
                continue;
            }
            for uid in g.player_unit_ids(rival) {
                let unit = &g.units[&uid];
                if unit.kind != "settler"
                    || g.is_embarked(unit)
                    || g.are_allied(pid, rival)
                    || !g.sees(&visible, unit.pos)
                    || !self.battlefront_unit_visible(g, pid, uid)
                {
                    continue;
                }
                let Some(home) = ours
                    .iter()
                    .copied()
                    .min_by_key(|h| (g.wdist(*h, unit.pos), *h))
                else {
                    continue;
                };
                rival_settlers.push((g.wdist(unit.pos, home), unit.pos, uid, home));
            }
        }
        rival_settlers.sort_unstable();
        if rival_settlers.is_empty() {
            return;
        }
        let available: Vec<u32> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|&uid| self.ready_to_intercept(g, pid, uid))
            .collect();
        for (distance, pos, settler, home) in rival_settlers {
            if distance > FRONTIER_SETTLER_RANGE()
                && !plan
                    .posts
                    .get(&g.units[&settler].owner)
                    .is_some_and(|post| post.pass && g.wdist(post.at, pos) <= SETTLER_BLOCK_REACH())
                && !self
                    .settler_targets
                    .values()
                    .any(|&site| g.wdist(pos, site) <= SETTLER_BLOCK_REACH())
            {
                continue;
            }
            self.intercept_settler(g, pid, plan, &available, settler, home);
        }
    }

    /// Let an assigned Scout reach the peacetime step before routine
    /// exploration. Recovery, escorts, defence and urgent orders still win.
    pub(super) fn scout_intercepts(&self, g: &Game, uid: u32) -> bool {
        self.pass_picket_2
            && self.recon_disruption.turn == Some(g.turn)
            && self.recon_disruption.urgent.contains(&uid)
    }

    /// Explore a nearby pass before continuing a distant sweep. The Scout
    /// must be able to see fresh ground from there today. Knowing only one
    /// path through fog is a reason to look for alternatives, never to camp
    /// indefinitely at the expense of discovering more rivals.
    pub(super) fn scout_pass_step(&mut self, g: &mut Game, pid: usize, uid: u32) -> Option<bool> {
        if !self.pass_picket_2 || self.recon_disruption.turn != Some(g.turn) {
            return None;
        }
        if let Some(acted) = self.watch_settlement_pass(g, pid, uid) {
            return Some(acted);
        }
        let post = *self.recon_disruption.pickets.get(&uid)?;
        let here = g.units.get(&uid)?.pos;
        let distance = g.wdist(here, post);
        if here == post
            || distance > SETTLER_BLOCK_REACH()
            || !self.distance_scout_available(g, pid, uid)
            || !self.ready_to_intercept(g, pid, uid)
            || Self::at_non_barbarian_war(g, pid)
            || !Self::post_stands(g, pid, post)
        {
            return None;
        }
        let watch = self
            .recon_disruption
            .posts
            .iter()
            .find_map(|(&rival, p)| (p.at == post && !g.are_allied(pid, rival)).then_some(p))?;
        let explored = &g.players[pid].explored;
        let sight = g.unit_sight(uid);
        let mut danger = None;
        // A hill next to the pass can see past the ridge even when the
        // pass itself cannot. Only approach along known, safe ground.
        let (_, _, vantage) = g
            .wdisk(post, 1)
            .into_iter()
            .filter_map(|tile| {
                if g.wdist(tile, post) >= distance
                    || !explored.contains(&tile)
                    || !Self::post_stands(g, pid, tile)
                    || g.fallout_at(tile)
                    || self.recon_disruption.blocks.values().any(|&at| at == tile)
                {
                    return None;
                }
                let gain = g
                    .wdisk(tile, sight)
                    .into_iter()
                    .filter(|&at| !explored.contains(&at) && g.unit_would_see_from(uid, tile, at))
                    .count();
                // An open border needs a real exploration payoff. A single new
                // tile at a bottleneck could reveal an entire alternate route.
                if gain < if watch.pass { 1 } else { 3 }
                    || danger
                        .get_or_insert_with(|| self.danger_field(g, pid, true))
                        .reaches_tile(tile)
                    || g.path_to(uid, tile).is_none()
                {
                    return None;
                }
                Some((std::cmp::Reverse(gain), g.wdist(tile, post), tile))
            })
            .min()?;
        // A last-turn capital spotter still outranks an exploratory look.
        if let Some(acted) = self.native_capital_observer_step(g, pid, uid) {
            return Some(acted);
        }
        if self.base.path_walk_to(g, pid, uid, vantage) {
            think!(self.journal(), Military, Detail,
                "Scout {uid} surveys the approach at {vantage:?}";
                "the route from a neighbour reveals unexplored ground near {post:?} this turn";
                vantage);
            return Some(true);
        }
        None
    }

    /// Whether a post can still be held: land we may stand on, no city.
    fn post_stands(g: &Game, pid: usize, at: Pos) -> bool {
        g.map.get(at).is_some_and(|tile| {
            !g.rules.is_water(tile)
                && g.rules.is_passable(tile)
                && g.city_at(at).is_none()
                && tile
                    .owner_city
                    .and_then(|city| g.cities.get(&city))
                    .is_none_or(|city| city.owner == pid)
        })
    }

    /// The land walk between two tiles over `walkable` ground with `cut`
    /// removed: the tiles between the ends, from `from` toward `to`.
    fn land_walk(
        g: &Game,
        from: Pos,
        to: Pos,
        walkable: &dyn Fn(Pos) -> bool,
        cut: Option<Pos>,
    ) -> Option<Vec<Pos>> {
        let mut parent: BTreeMap<Pos, Pos> = BTreeMap::new();
        let mut seen: BTreeSet<Pos> = BTreeSet::new();
        let mut queue = VecDeque::new();
        seen.insert(from);
        queue.push_back(from);
        while let Some(cur) = queue.pop_front() {
            if cur == to {
                let mut walk = Vec::new();
                let mut step = to;
                while let Some(prev) = parent.get(&step) {
                    if *prev == from {
                        break;
                    }
                    walk.push(*prev);
                    step = *prev;
                }
                walk.reverse();
                return Some(walk);
            }
            for next in g.nbrs(cur) {
                if seen.contains(&next) || Some(next) == cut || !walkable(next) {
                    continue;
                }
                seen.insert(next);
                parent.insert(next, cur);
                queue.push_back(next);
            }
        }
        None
    }

    /// The post toward one neighbour: the first tile of the walk from their
    /// city to ours, outside their borders, whose removal cuts the walk; or
    /// the first such tile at all when no single tile cuts it.
    fn read_picket_post(
        g: &Game,
        pid: usize,
        rival: usize,
        home: Pos,
        away: Pos,
    ) -> Option<PicketPost> {
        let explored = &g.players[pid].explored;
        let span = g.wdist(home, away);
        let walkable = |pos: Pos| {
            g.wdist(pos, home) + g.wdist(pos, away) <= span + PICKET_WINDOW_SLACK()
                && explored.contains(&pos)
                && g.map
                    .get(pos)
                    .is_some_and(|tile| !g.rules.is_water(tile) && g.rules.is_passable(tile))
        };
        let walk = Self::land_walk(g, away, home, &walkable, None)?;
        let candidates: Vec<Pos> = walk
            .iter()
            .copied()
            .filter(|pos| {
                g.wdist(*pos, away) >= PICKET_MIN_FROM_CITY()
                    && Self::post_stands(g, pid, *pos)
                    && g.map
                        .get(*pos)
                        .and_then(|tile| tile.owner_city)
                        .and_then(|city| g.cities.get(&city))
                        .is_none_or(|city| city.owner != rival)
            })
            .collect();
        let first = *candidates.first()?;
        let pass = candidates
            .iter()
            .copied()
            .find(|cut| Self::land_walk(g, away, home, &walkable, Some(*cut)).is_none());
        Some(PicketPost {
            at: pass.unwrap_or(first),
            read_on: g.turn,
            pass: pass.is_some(),
        })
    }

    /// A visible rival Settler on the far side of this actual pass. Border
    /// watches in open terrain do not take priority over exploration, nor
    /// do distant settlers justify a long intercept march.
    fn settler_at_picket(&self, g: &Game, pid: usize, at: Pos) -> bool {
        let Some((&rival, _)) = self
            .recon_disruption
            .posts
            .iter()
            .find(|(_, post)| post.at == at && post.pass && Self::post_stands(g, pid, at))
        else {
            return false;
        };
        if !Self::disruption_rival(g, pid, rival) || g.are_allied(pid, rival) {
            return false;
        }
        let Some(home) = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .min_by_key(|home| g.wdist(*home, at))
        else {
            return false;
        };
        let visible = self.battlefront_visibility(g, pid);
        g.player_unit_ids(rival).into_iter().any(|uid| {
            let unit = &g.units[&uid];
            unit.kind == "settler"
                && g.wdist(unit.pos, at) <= 2
                && g.wdist(unit.pos, home) > g.wdist(at, home)
                && g.sees(&visible, unit.pos)
                && self.battlefront_unit_visible(g, pid, uid)
        })
    }

    // ------------------------------------------------------------------
    // the step
    // ------------------------------------------------------------------

    /// This unit's recon order for the turn. `Some(true)` when it moved,
    /// `Some(false)` when it holds its post, `None` when the plan has nothing
    /// for it and the ordinary peacetime step follows.
    pub(super) fn recon_disruption_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        if !self.pass_picket_2 || self.recon_disruption.turn != Some(g.turn) {
            return None;
        }
        let here = g.units.get(&uid)?.pos;
        if let Some(block) = self.recon_disruption.blocks.get(&uid).copied() {
            if here == block {
                return Some(false);
            }
            if g.path_to(uid, block).is_some() && self.base.path_walk_to(g, pid, uid, block) {
                think!(self.journal(), Military, Decision,
                       "{} {uid} body-blocks rival Settler at {block:?}", g.units[&uid].kind;
                       "deny a frontier landing or contested city site this turn";
                       block);
                return Some(true);
            }
            // Another order closed the landing. Never chase yesterday's
            // interception tile on a route we cannot finish this turn.
            return None;
        }
        if let Some(post) = self.recon_disruption.pickets.get(&uid).copied() {
            if self.recon_disruption.blocks.values().any(|at| *at == post) {
                return None;
            }
            if self.settler_at_picket(g, pid, post)
                && self.ready_to_intercept(g, pid, uid)
                && !Self::at_non_barbarian_war(g, pid)
                && !g.fallout_at(post)
                && !self.danger_field(g, pid, true).reaches_tile(post)
            {
                if here == post {
                    return Some(false);
                }
                if g.path_to(uid, post).is_some() && self.base.path_walk_to(g, pid, uid, post) {
                    think!(self.journal(), Military, Decision,
                               "Unit {uid} blocks a Settler's pass at {post:?}";
                               "a visible rival Settler is approaching this choke point; \
                                the assigned unit can occupy it this turn";
                               post);
                    return Some(true);
                }
            }
            // Exploration and the upgrade walk still come first; the
            // post replaces the patrol.
            if self.base.should_explore(g, pid, uid, false) && self.base.explore_step(g, pid, uid) {
                return Some(true);
            }
            if self.base.modernization_step(g, pid, uid) {
                return Some(true);
            }
            if here == post {
                return Some(false);
            }
            if let Some(next) = g
                .route_step(uid, post, 0)
                .filter(|next| g.can_move(uid, *next))
            {
                if self.base.path_move(g, pid, uid, next) {
                    think!(self.journal(), Military, Detail,
                               "{} {uid} walks to its picket post {post:?}", g.units[&uid].kind;
                               "nothing is left to explore; the post is the pass toward a \
                                neighbour, or the border tile that sees what comes out of it";
                               post);
                    return Some(true);
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests;
