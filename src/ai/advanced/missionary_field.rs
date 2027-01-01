//! The Missionary in the field: three opt-in genes — two for what a spreader
//! does between its charges, and one for what it does about the raiders it
//! meets.
//!
//! Both answer an operator goal of 2026-08-24 — *"a heuristic for exploring
//! with missionaries with 1 charge remaining … missionaries should be smart
//! enough to evade barbarians using their fast movement"* — and both rest on
//! the same two engine facts. A Missionary moves **4** to a Scout's 3 and a
//! Warrior's 2, and it ignores closed borders (`Game::unit_ignores_closed_
//! borders`); and its last charge is its life: `Game::do_spread` removes the
//! unit the moment `charges` reaches zero, so the third charge is spent by a
//! unit that would otherwise have walked home to be nothing.
//!
//! ## `missionary-last-charge-explores`
//!
//! `advanced_missionary_step` walks a Missionary to the best-scored city and
//! spreads the moment it stands beside one, last charge included. That is
//! the right thing for the first two charges — they leave the unit standing
//! — and a waste of the third, which deletes a four-move unit standing in
//! foreign territory it is free to cross. With version one on, a Missionary
//! on its last charge explores the fog within [`MISSIONARY_EXPLORE_RADIUS`]
//! for up to [`MISSIONARY_EXPLORE_TURNS`] turns first, and spends the charge
//! when the fog is gone, the turns are up, or something better than fog
//! turns up: a city of ours slipping to a rival faith (the charge is owed to
//! the defence) or a city beside it that our faith has never touched (the
//! find exploring is for). The fog goal is scored the way a Scout's is,
//! [`crate::ai::BasicAi::frontier_reveal_value`] first and distance second,
//! and kept while it stays unexplored, so the unit does not oscillate
//! between two equally dark horizons.
//!
//! `missionary-last-charge-explores-2` preserves that obligation to cities,
//! but uses the last charge as a true expedition: it searches out to
//! [`MISSIONARY_EXPEDITION_RADIUS`], prefers a farther high-reveal shore, and
//! retains only a goal with a legal route. The route rule is deliberately
//! shared with movement, so religious units use their closed-border exception
//! without learning what lies beyond the fog.
//!
//! ## `missionary-evades-raiders`
//!
//! Since 2026-08-24 the barbarian seat hunts religious units
//! (`BasicAi::barbarian_heretic_hunt`): a raider walks onto one and spends
//! the movement it arrives with on `Action::CondemnHeretic`. A spreading
//! Missionary is the easiest prey on the map — it stands still beside its
//! city at zero movement for three turns — and nothing in the controller
//! read a raider before walking one there. With the gene on, a religious
//! unit (1) steps out of the exact set of tiles a visible raider can end
//! its next move on — `Game::threat_reach`, the same envelope the Builder's
//! `builder_barbarian_safety` reads — when it finds itself inside it, and
//! (2) never steps into that set on the way to anything, sidestepping when
//! a safe neighbour still makes progress and holding (which is also the
//! only turn it heals) when none does. The one exception is the last charge
//! beside a city it can convert: the spread consumes the unit, so nothing
//! is exposed by taking it. An own city and a tile under a friendly
//! military unit are refuges: a raider takes the first only by taking the
//! city and reaches the second only by attacking the guard. A raiding ship
//! condemns only what is embarked, so it is kept out of on the water and
//! ignored from the shore.
//!
//! All three genes ship off and are priced by the standard screen like every
//! other opt-in; `docs/gene_screens/fires/` carries their fires probes.

use std::collections::BTreeMap;

use super::{AdvancedAi, BarbarianCaptureThreat};
use crate::game::Game;
use crate::Pos;

mod safe_steps;
pub(super) use safe_steps::SafeSteps;

/// How far version one of the exploring gene looks for fog. Ten tiles is
/// two and a half turns of Missionary movement on open ground.
pub(super) const MISSIONARY_EXPLORE_RADIUS: i32 = 10;

/// How far version two of the exploring gene searches for fog. Thirty-six
/// tiles is nine turns of Missionary movement on open ground: enough to cross
/// a normal ocean gap or the far side of a continent while the last charge is
/// still expendable.
pub(super) const MISSIONARY_EXPEDITION_RADIUS: i32 = 36;

/// How many turns a last-charge Missionary may explore before the charge is
/// owed to a city whatever the horizon still hides.
pub(super) const MISSIONARY_EXPLORE_TURNS: u32 = 12;

/// The exploring gene's memory of one Missionary.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct MissionaryExplore {
    /// The fog tile the unit is walking toward.
    pub(super) goal: Option<Pos>,
    /// Turns spent exploring so far.
    pub(super) turns: u32,
    /// The game turn `turns` last advanced on, so several steps in one turn
    /// count once.
    pub(super) last_turn: u32,
}

impl AdvancedAi {
    /// The visible barbarian raiders, each with the tiles it could condemn a
    /// religious unit on before that unit moves again.
    ///
    /// Until 2026-12-31 ships were left out ("a galley cannot condemn"), and
    /// `condemners_near` leaves the Barbarians to this rule, so nothing read
    /// one. In 80 simulated Deity games a Religion seat lost 2.5 preachers a
    /// game to them by turn 150, holding nine charges, and with this 1.2 and
    /// four. Over 1,800 maps it won no more games for it (98 to 97).
    pub(super) fn religious_raider_threats(
        &self,
        g: &Game,
        pid: usize,
    ) -> Vec<BarbarianCaptureThreat> {
        if g.exp_free(pid, crate::game::exp_faith::CONDEMN) {
            return Vec::new();
        }
        let visible = self.battlefront_visibility(g, pid);
        self.visible_barbarian_capture_threats(g, pid, &visible)
            .into_iter()
            .map(|threat| Self::condemning_threat(g, threat.capture_tiles, threat.sea))
            .collect()
    }

    /// The tiles of `reach` on which a soldier condemns a religious unit: all
    /// of them for one on land, the water ones for a ship, which does it to an
    /// embarked unit and reaches nothing on the shore. `sea` is false either
    /// way: that flag is the Builder's rule, a raider taking the shore tile
    /// from the water beside it.
    pub(super) fn condemning_threat(
        g: &Game,
        mut reach: Vec<Pos>,
        ship: bool,
    ) -> BarbarianCaptureThreat {
        if ship {
            reach.retain(|pos| g.map.get(*pos).is_some_and(|tile| g.rules.is_water(tile)));
        }
        BarbarianCaptureThreat {
            capture_tiles: reach,
            sea: false,
        }
    }

    /// What the flee and the march keep `uid` out of: the raiders, and under
    /// `corps-comes-home-alive` the soldiers at war with us near it
    /// (`condemners_near`). With that gene on the two rules run without
    /// `missionary-evades-raiders` too.
    pub(super) fn religious_field_threats(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
    ) -> Vec<BarbarianCaptureThreat> {
        self.field_threats_from(g, pid, uid, self.religious_raider_threats(g, pid))
    }

    fn field_threats_from(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        mut raiders: Vec<BarbarianCaptureThreat>,
    ) -> Vec<BarbarianCaptureThreat> {
        raiders.extend(self.condemners_near(g, pid, uid));
        raiders
    }

    /// Whether a religious unit standing on `pos` could be condemned before
    /// its next turn. An own city and a tile under a friendly military unit
    /// are refuges; see the module header.
    pub(super) fn religious_tile_in_reach(
        g: &Game,
        pid: usize,
        pos: Pos,
        threats: &[BarbarianCaptureThreat],
    ) -> bool {
        if threats.is_empty() {
            return false;
        }
        if g.city_at(pos)
            .is_some_and(|city| g.cities[&city].owner == pid)
        {
            return false;
        }
        let guarded = g.unit_ids_at(pos).iter().any(|other| {
            let other = &g.units[other];
            other.owner == pid && g.rules.units[other.kind].class == "military"
        });
        !guarded && Self::barbarian_capture_reaches(g, pos, threats)
    }

    /// How many visible raiders reach `pos`: the tie-break when no neighbour
    /// is out of reach.
    fn raiders_reaching(pos: Pos, threats: &[BarbarianCaptureThreat]) -> usize {
        threats
            .iter()
            .filter(|threat| threat.capture_tiles.contains(&pos))
            .count()
    }

    /// Whether a spreader beside a city it could convert would spend its
    /// last charge on it: the exception to fleeing.
    pub(super) fn last_charge_spends_here(&self, g: &Game, pid: usize, uid: u32) -> bool {
        let unit = &g.units[&uid];
        if unit.charges != 1 || g.rules.units[unit.kind].religious_spread <= 0.0 {
            return false;
        }
        let Some(religion) = unit
            .religion
            .clone()
            .or_else(|| g.players[pid].religion.clone())
        else {
            return false;
        };
        std::iter::once(unit.pos)
            .chain(g.nbrs(unit.pos))
            .filter_map(|position| g.city_at(position))
            .map(|city| &g.cities[&city])
            .any(|city| {
                Self::city_needs_religious_support(g, pid, city, &religion)
                    || (city.owner != pid
                        && self.religion_target_war_allowed(g, pid, city.owner, &religion)
                        && g.city_religion(city) != Some(religion.as_str()))
            })
    }

    /// `missionary_evades_raiders`, the flee: a religious unit standing where
    /// a visible raider can reach it steps to the neighbour that is out of
    /// reach — nearest home first — or, when none is, to the one the fewest
    /// raiders reach. `None` when the gene is off or the tile is safe, so the
    /// caller goes on with its turn; `Some(false)` when nothing legal helps,
    /// which holds the unit. One step per call; the unit loop composes the
    /// rest of the turn, and the next call reads the new tile.
    ///
    /// Under `corps-comes-home-alive` the flight is the whole move, not one
    /// step: the tile is chosen among everything the unit reaches this turn
    /// and walked to in one order. A soldier at war is no slow raider. Live
    /// 120557Z turn 158: an Apostle with six charges beside a Cavalry took
    /// one step to a tile the Cavalry still reached and was condemned; turn
    /// 172 the same beside a Scythian Cavalry.
    pub(super) fn religious_unit_evades_raiders(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        if !self.missionary_evades_raiders && !self.corps_comes_home_alive {
            return None;
        }
        let unit = g.units.get(&uid)?;
        if g.rules.units[unit.kind].class != "religious" {
            return None;
        }
        let current = unit.pos;
        let threats = self.religious_field_threats(g, pid, uid);
        if !Self::religious_tile_in_reach(g, pid, current, &threats) {
            return None;
        }
        // `last-charge-joins-the-army`: a kept charge flees like any other.
        if self.last_charge_spends_here(g, pid, uid) && !self.keeps_its_last_charge(g, pid, uid) {
            return None;
        }
        let home_distance = |position: Pos| {
            g.player_city_ids(pid)
                .into_iter()
                .map(|city| g.wdist(position, g.cities[&city].pos))
                .min()
                .unwrap_or(0)
        };
        let whole_move = self.corps_comes_home_alive;
        let candidates: Vec<Pos> = if whole_move {
            g.reachable(uid)
        } else {
            g.nbrs(current)
                .into_iter()
                .filter(|position| g.can_move(uid, *position))
                .collect()
        };
        let flight = candidates
            .into_iter()
            .map(|position| {
                (
                    Self::religious_tile_in_reach(g, pid, position, &threats),
                    Self::raiders_reaching(position, &threats),
                    home_distance(position),
                    position,
                )
            })
            .min();
        let Some((still_in_reach, reaching, _, position)) = flight else {
            return Some(false);
        };
        let kind = g.units[&uid].kind.as_str();
        let outcome = if still_in_reach {
            format!("is still reached by {reaching} raiders")
        } else {
            "is out of reach".to_string()
        };
        crate::think!(self.journal(), Expansion, Detail,
               "{kind} {uid} steps out of a raider's reach";
               "a religious unit is condemned by the raider that reaches its tile, and \
                this one moves faster than any raider; the step {outcome}";
               position);
        if whole_move && g.wdist(current, position) > 1 {
            if self.base.path_walk_to(g, pid, uid, position) {
                return Some(true);
            }
            let step = g
                .route_step(uid, position, 0)
                .filter(|next| g.can_move(uid, *next));
            return Some(step.is_some_and(|next| self.base.path_move(g, pid, uid, next)));
        }
        Some(self.base.path_move(g, pid, uid, position))
    }
}

/// Threat and safe-neighbor context hoisted once across the target loop of
/// `advanced_missionary_step` so multi-target religious marches do not rebuild
/// raider and Apostle threat reaches on every target city.
pub(super) struct ReligiousMarchContext {
    pub(super) apostle: super::apostle_evasion::ApostleMarchContext,
    pub(super) field_active: bool,
    pub(super) field_safe_legal_nbrs: SafeSteps,
    pub(super) field_threats: Vec<BarbarianCaptureThreat>,
}

impl ReligiousMarchContext {
    /// The steps the march in hand goes by.
    pub(super) fn safe_steps(&mut self) -> &mut SafeSteps {
        if self.apostle.active {
            &mut self.apostle.safe_legal_nbrs
        } else {
            &mut self.field_safe_legal_nbrs
        }
    }
}

impl AdvancedAi {
    pub(super) fn religious_march_context(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
    ) -> ReligiousMarchContext {
        self.march_with_raiders(g, pid, uid, None)
    }

    /// A charting unit has just checked visible raiders on this same board.
    /// Soldiers and Apostles are separate checks for the step it takes.
    pub(super) fn march_with_raiders(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        raiders: Option<Vec<BarbarianCaptureThreat>>,
    ) -> ReligiousMarchContext {
        let apostle = self.apostle_march_context(g, pid, uid);
        if apostle.active || (!self.missionary_evades_raiders && !self.corps_comes_home_alive) {
            return ReligiousMarchContext {
                apostle,
                field_active: false,
                field_safe_legal_nbrs: SafeSteps::default(),
                field_threats: Vec::new(),
            };
        }
        let raiders = raiders.unwrap_or_else(|| self.religious_raider_threats(g, pid));
        let threats = self.field_threats_from(g, pid, uid, raiders);
        // A unit pressing the last rival (`apostle_army/last_rival.rs`) walks
        // its route here too: the ordinary step prices soldiers as if they
        // could attack it, and turned the wave round.
        if threats.is_empty() && self.condemners_of(g, pid, uid, false).is_empty() {
            return ReligiousMarchContext {
                apostle,
                field_active: false,
                field_safe_legal_nbrs: SafeSteps::default(),
                field_threats: Vec::new(),
            };
        }
        let current = g.units[&uid].pos;
        let field_safe_legal_nbrs = g
            .nbrs(current)
            .into_iter()
            .filter(|&position| {
                g.can_move(uid, position)
                    && !Self::religious_tile_in_reach(g, pid, position, &threats)
            })
            .collect();
        ReligiousMarchContext {
            apostle,
            field_active: true,
            field_safe_legal_nbrs: SafeSteps::new(field_safe_legal_nbrs),
            field_threats: threats,
        }
    }

    pub(super) fn pick_religious_field_step(
        g: &Game,
        uid: u32,
        target: Pos,
        stop_range: i32,
        ctx: &ReligiousMarchContext,
    ) -> Option<Pos> {
        let current = g.units[&uid].pos;
        let here = g.wdist(current, target);
        if here <= stop_range || ctx.field_safe_legal_nbrs.tiles.is_empty() {
            return None;
        }
        (ctx.field_safe_legal_nbrs).toward(g, uid, target, stop_range)
    }

    /// Whether `uid`, on a quiet march, stays where it is whatever its target, unless it walks
    /// past somebody on the way there.
    pub(super) fn cornered(&self, g: &Game, pid: usize, uid: u32) -> bool {
        self.spread_worth_taking_here(g, pid, uid).is_none() && self.base.steps_nowhere(g, uid)
    }

    /// The march would not take `step`. Neither will it take another that `path_move` refuses,
    /// unless it spreads before it goes there.
    pub(super) fn march_refused(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        step: Pos,
        safe: &mut SafeSteps,
    ) {
        safe.refuse(step, self.path_refuses(g, pid, uid));
    }

    /// The steps that `path_move` refuses `uid`, none if it spreads before it goes anywhere.
    fn path_refuses<'a>(&'a self, g: &'a Game, pid: usize, uid: u32) -> impl Fn(Pos) -> bool + 'a {
        let here = g.units[&uid].pos;
        let spreads = self.spread_worth_taking_here(g, pid, uid).is_some();
        move |tile| !spreads && !(self.base).path_step_allowed(g, uid, here, tile, false)
    }

    /// [`Self::religious_march_context`] for a march on one city after another, with the steps
    /// it would refuse told from the start.
    pub(super) fn march_on_cities(&self, g: &Game, pid: usize, uid: u32) -> ReligiousMarchContext {
        let mut ctx = self.religious_march_context(g, pid, uid);
        if !ctx.safe_steps().tiles.is_empty() {
            ctx.safe_steps()
                .refuse_those(self.path_refuses(g, pid, uid));
        }
        ctx
    }

    /// `missionary_evades_raiders`, the march: `BasicAi::step_toward_range`
    /// for a religious unit that never steps into a visible raider's reach.
    /// The route's own next tile when it is safe; else a safe neighbour that
    /// still closes on the target; else a hold, which is the turn the unit
    /// heals. Exactly the shipped step when the gene is off or no raider is
    /// in sight.
    pub(super) fn religious_step_toward_range(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        target: Pos,
        stop_range: i32,
    ) -> bool {
        let ctx = self.religious_march_context(g, pid, uid);
        self.religious_step_toward_range_with_context(g, pid, uid, target, stop_range, &ctx)
    }

    pub(super) fn religious_step_toward_range_with_context(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        target: Pos,
        stop_range: i32,
        ctx: &ReligiousMarchContext,
    ) -> bool {
        // `spreader-steps-out-of-the-apostle`: never walk into a rival
        // Apostle's reach. `None` off or with no such rival in sight.
        if let Some(decision) =
            self.pick_apostle_aware_step(g, pid, uid, target, stop_range, &ctx.apostle)
        {
            return self.apply_apostle_march_decision(g, pid, uid, decision);
        }
        if !ctx.field_active {
            return self.quiet_march_step(g, pid, uid, target, stop_range);
        }
        Self::pick_religious_field_step(g, uid, target, stop_range, ctx)
            .is_some_and(|position| self.field_march_step(g, pid, uid, position))
    }

    /// The fog tile a version-one last-charge Missionary walks toward: the
    /// reachable dry unexplored tile within [`MISSIONARY_EXPLORE_RADIUS`] that
    /// would reveal the most, nearest first, outside every visible raider's
    /// reach.
    fn missionary_frontier_goal(
        g: &Game,
        pid: usize,
        uid: u32,
        threats: &[BarbarianCaptureThreat],
    ) -> Option<Pos> {
        let origin = g.units[&uid].pos;
        let explored = &g.players[pid].explored;
        let mut explored_bits = crate::world::TileBits::with_capacity(g.map.tiles.len());
        let mut explored_on_map = 0usize;
        for &pos in explored {
            if let Some(idx) = g.map.tiles.index_of(pos) {
                if !explored_bits.contains(idx) {
                    explored_bits.insert(idx);
                    explored_on_map += 1;
                }
            }
        }
        if explored_on_map >= g.map.tiles.len() {
            return None;
        }
        let sight = g.unit_sight(uid);
        g.wdisk(origin, MISSIONARY_EXPLORE_RADIUS)
            .into_iter()
            .filter(|position| {
                *position != origin
                    && g.map.tiles.index_of(*position).is_some_and(|idx| {
                        !explored_bits.contains(idx) && {
                            let tile = &g.map.tiles.values().as_slice()[idx];
                            g.rules.is_passable(tile) && !g.rules.is_water(tile)
                        }
                    })
            })
            .filter(|position| !Self::religious_tile_in_reach(g, pid, *position, threats))
            .max_by_key(|position| {
                let reveal = g.map.disk_count(*position, sight, |pos| {
                    !g.map
                        .tiles
                        .index_of(pos)
                        .is_some_and(|idx| explored_bits.contains(idx))
                });
                (
                    reveal,
                    std::cmp::Reverse(g.wdist(origin, *position)),
                    std::cmp::Reverse(*position),
                )
            })
    }

    /// The version-two expedition target: a reachable dry unexplored tile
    /// within [`MISSIONARY_EXPEDITION_RADIUS`] that reveals the most, then is
    /// farthest away, outside every visible raider's reach. The route check is
    /// intentional: a Missionary can cross foreign closed borders, unlike a
    /// Scout, but it still cannot cross an ocean before embarkation or a
    /// mountain wall at all.
    pub(super) fn missionary_expedition_goal(
        g: &Game,
        pid: usize,
        uid: u32,
        threats: &[BarbarianCaptureThreat],
    ) -> Option<Pos> {
        let _memo = g.query_memo();
        let origin = g.units[&uid].pos;
        let class = g.unit_traversal(uid)?;
        let explored = &g.players[pid].explored;
        let tiles_slice = g.map.tiles.values().as_slice();
        let tile_count = tiles_slice.len();
        let ruler = g.map.ruler(origin);
        let tables = g.movement_tables();
        let max_radius = MISSIONARY_EXPEDITION_RADIUS as usize;
        // Collect candidates into exact distance buckets while walking
        // `tiles_slice` (already in ascending `Pos` order). Iterating
        // `dist` descending and each bucket forward yields the exact
        // `(dist desc, pos asc)` order without any comparison sort.
        let mut by_dist: Vec<Vec<Pos>> = vec![Vec::new(); max_radius + 1];
        let mut max_dist_seen = 0usize;
        let mut any_candidate = false;
        let has_threats = !threats.is_empty();
        for (idx, tile) in tiles_slice.iter().enumerate() {
            if tile.pos == origin
                || tables.is_water(tile)
                || explored.contains(&tile.pos)
                || !g.rules.is_passable(tile)
            {
                continue;
            }
            let Some(dist) = ruler.within(tile.pos, MISSIONARY_EXPEDITION_RADIUS) else {
                continue;
            };
            if !g.class_can_enter_index(tables, class, idx, tile)
                || (has_threats && Self::religious_tile_in_reach(g, pid, tile.pos, threats))
            {
                continue;
            }
            let d = dist as usize;
            by_dist[d].push(tile.pos);
            if d > max_dist_seen {
                max_dist_seen = d;
            }
            any_candidate = true;
        }
        if !any_candidate {
            return None;
        }
        let sight = g.unit_sight(uid);
        let width = g.map.width;
        let height = g.map.height;
        let slots = g.map.tiles.slot_slice();
        let dense_cylinder_disk = g.map.topology.wraps_east_west()
            && g.map.sphere().is_none()
            && g.map.tiles.is_complete_dense()
            && sight >= 0
            && width > 2 * sight
            && height > 0
            && slots.len() == (width * height) as usize;
        if dense_cylinder_disk {
            let max_reveal = (1 + 3 * sight * (sight + 1)) as usize;
            let mut unreachable: Option<crate::world::TileBits> = None;
            let mut by_reveal: Vec<Vec<Pos>> = vec![Vec::new(); max_reveal];
            let mut explored_bits: Option<crate::world::TileBits> = None;
            let mut evaluated = 0usize;
            for d in (0..=max_dist_seen).rev() {
                for &position in &by_dist[d] {
                    evaluated += 1;
                    if evaluated == 33 && explored_bits.is_none() {
                        let mut bits = crate::world::TileBits::with_capacity(tile_count);
                        for &pos in explored {
                            if let Some(idx) = g.map.tiles.index_of(pos) {
                                bits.insert(idx);
                            }
                        }
                        explored_bits = Some(bits);
                    }
                    let mut count = 0usize;
                    let dr_lo = (-sight).max(-position.1);
                    let dr_hi = sight.min(height - 1 - position.1);
                    if let Some(bits) = explored_bits.as_ref() {
                        for dr in dr_lo..=dr_hi {
                            let row = position.1 + dr;
                            let row_base = (row * width) as usize;
                            let col_base = position.0 + (row >> 1);
                            let dq_lo = (-sight).max(-dr - sight);
                            let dq_hi = sight.min(-dr + sight);
                            for dq in dq_lo..=dq_hi {
                                let mut col = col_base + dq;
                                if col < 0 {
                                    col += width;
                                } else if col >= width {
                                    col -= width;
                                }
                                let idx = slots[row_base + col as usize] as usize;
                                if !bits.contains(idx) {
                                    count += 1;
                                }
                            }
                        }
                    } else {
                        for dr in dr_lo..=dr_hi {
                            let row = position.1 + dr;
                            let row_base = (row * width) as usize;
                            let col_base = position.0 + (row >> 1);
                            let dq_lo = (-sight).max(-dr - sight);
                            let dq_hi = sight.min(-dr + sight);
                            for dq in dq_lo..=dq_hi {
                                let mut col = col_base + dq;
                                if col < 0 {
                                    col += width;
                                } else if col >= width {
                                    col -= width;
                                }
                                let idx = slots[row_base + col as usize] as usize;
                                if !explored.contains(&tiles_slice[idx].pos) {
                                    count += 1;
                                }
                            }
                        }
                    }
                    // No candidate anywhere can exceed `max_reveal`, and we walk
                    // `(dist desc, pos asc)`, so the first reachable tile at
                    // `max_reveal` is strictly identical to sorting all candidates.
                    if count == max_reveal {
                        if g.route_step_with_unreachable(uid, position, 0, &mut unreachable)
                            .is_some()
                        {
                            return Some(position);
                        }
                    } else {
                        by_reveal[count].push(position);
                    }
                }
            }
            for bucket in by_reveal.iter().rev() {
                for &position in bucket {
                    if g.route_step_with_unreachable(uid, position, 0, &mut unreachable)
                        .is_some()
                    {
                        return Some(position);
                    }
                }
            }
            return None;
        }
        let mut explored_bits = crate::world::TileBits::with_capacity(tile_count);
        for &pos in explored {
            if let Some(idx) = g.map.tiles.index_of(pos) {
                explored_bits.insert(idx);
            }
        }
        let mut candidates: Vec<(Pos, i32)> = Vec::new();
        for (d, bucket) in by_dist.into_iter().enumerate() {
            let dist = d as i32;
            for pos in bucket {
                candidates.push((pos, dist));
            }
        }
        candidates.sort_by_cached_key(|&(position, dist)| {
            let reveal = g.map.disk_count(position, sight, |pos| {
                !g.map
                    .tiles
                    .index_of(pos)
                    .is_some_and(|idx| explored_bits.contains(idx))
            });
            std::cmp::Reverse((reveal, dist, std::cmp::Reverse(position)))
        });
        let mut unreachable: Option<crate::world::TileBits> = None;
        candidates.into_iter().find_map(|(position, _)| {
            g.route_step_with_unreachable(uid, position, 0, &mut unreachable)
                .is_some()
                .then_some(position)
        })
    }

    /// `missionary_last_charge_explores`: a Missionary on its last charge
    /// walks the fog before spending it. `targets` are the cities the
    /// spreader would otherwise choose between, best first. `None` hands
    /// the turn back to the ordinary spread: the gene is off, the unit is
    /// not a Missionary on its last charge, a city of ours is slipping, an
    /// untouched city stands beside it, the fog within reach is gone, the
    /// exploring turns are spent, or the way to the goal is blocked.
    pub(super) fn last_charge_missionary_explores(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        religion: &str,
        targets: &[Pos],
    ) -> Option<bool> {
        if !self.missionary_last_charge_explores {
            return None;
        }
        let unit = g.units.get(&uid)?;
        if unit.kind != "missionary" || unit.charges != 1 {
            return None;
        }
        let current = unit.pos;
        if g.cities.values().any(|city| {
            city.owner == pid && Self::city_needs_religious_support(g, pid, city, religion)
        }) {
            return None;
        }
        let planning_religion = self.plays_planning_rules()
            && self.active_victory_target(g) == Some(super::VictoryTarget::Religion);
        let adjacent_target = targets.iter().any(|target| {
            g.wdist(current, *target) <= 1
                && (planning_religion
                    || g.city_at(*target).is_some_and(|city| {
                        g.cities[&city]
                            .pressure
                            .get(religion)
                            .copied()
                            .unwrap_or(0.0)
                            <= 0.0
                    }))
        });
        if adjacent_target {
            return None;
        }
        let unmet_or_uncharted_major = g.players.iter().any(|other| {
            other.id != pid
                && other.alive
                && other.is_major()
                && (!g.has_met(pid, other.id)
                    || !g
                        .player_city_ids(other.id)
                        .into_iter()
                        .any(|cid| g.players[pid].explored.contains(&g.cities[&cid].pos)))
        });
        if planning_religion && !targets.is_empty() && !unmet_or_uncharted_major {
            return None;
        }
        let threats = self.religious_raider_threats(g, pid);
        let turn = g.turn;
        let goal = {
            let mut memory = self.missionary_explore.borrow_mut();
            memory.retain(|other, _| g.units.contains_key(other));
            let entry = memory.entry(uid).or_default();
            if entry.turns >= MISSIONARY_EXPLORE_TURNS {
                return None;
            }
            let explored = &g.players[pid].explored;
            let large_map_fallback = self.plays_planning_rules() && g.map.width >= 80;
            let radius = if large_map_fallback {
                MISSIONARY_EXPEDITION_RADIUS
            } else {
                MISSIONARY_EXPLORE_RADIUS
            };
            let held = entry.goal.filter(|goal| {
                !explored.contains(goal)
                    && g.wdist(current, *goal) <= radius
                    && !Self::religious_tile_in_reach(g, pid, *goal, &threats)
            });
            let Some(goal) = held
                .or_else(|| Self::missionary_frontier_goal(g, pid, uid, &threats))
                .or_else(|| {
                    large_map_fallback
                        .then(|| Self::missionary_expedition_goal(g, pid, uid, &threats))
                        .flatten()
                })
            else {
                entry.goal = None;
                return None;
            };
            entry.goal = Some(goal);
            if entry.last_turn != turn {
                entry.last_turn = turn;
                entry.turns += 1;
            }
            goal
        };
        if self.religious_step_toward_range(g, pid, uid, goal, 0) {
            return Some(true);
        }
        None
    }

    /// The exploring gene's memory for the tests: `(goal, turns)` of a unit.
    #[cfg(test)]
    pub(super) fn missionary_explore_memory(&self, uid: u32) -> Option<(Option<Pos>, u32)> {
        self.missionary_explore
            .borrow()
            .get(&uid)
            .map(|entry| (entry.goal, entry.turns))
    }

    /// The tests' way to spend a unit's exploring turns.
    #[cfg(test)]
    pub(super) fn set_missionary_explore_turns(&self, uid: u32, turns: u32) {
        self.missionary_explore
            .borrow_mut()
            .entry(uid)
            .or_default()
            .turns = turns;
    }

    /// Forget the exploring gene's memory of every unit, for a rebuilt board.
    pub(super) fn forget_missionary_explore(&mut self) {
        self.missionary_explore.get_mut().clear();
    }

    /// Carry the exploring gene's memory across reassigned unit ids.
    pub(super) fn remap_missionary_explore(&mut self, map: &BTreeMap<u32, u32>) {
        let memory = self.missionary_explore.get_mut();
        *memory = memory
            .iter()
            .filter_map(|(uid, entry)| map.get(uid).map(|new| (*new, entry.clone())))
            .collect();
    }
}

#[cfg(test)]
mod large_map_tests {
    use super::*;

    #[test]
    fn large_map_planning_v1_missionary_falls_back_beyond_ten_tiles_with_frozen_parity() {
        let mut g = crate::game::Game::new_full(2, 84, 30, 51_209, 250, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
        }
        let origin = (10, 15);
        let cap = g.found_city_for(0, (4, 15), None);
        g.cities
            .get_mut(&cap)
            .unwrap()
            .pressure
            .insert("buddhism".to_string(), 400.0);
        g.players[0].religion = Some("buddhism".to_string());
        // Reveal everything within 14 tiles of origin so the 10-tile v1 disk
        // has zero fog, while leaving distant fog 20 tiles away.
        let explored: Vec<Pos> = g
            .map
            .tiles
            .keys()
            .copied()
            .filter(|pos| g.wdist(origin, *pos) <= 14)
            .collect();
        g.players[0].explored.clear();
        g.players[0].explored.extend(explored);
        let missionary = g.spawn_test_unit("missionary", 0, origin);
        g.units.get_mut(&missionary).unwrap().charges = 1;
        g.units.get_mut(&missionary).unwrap().religion = Some("buddhism".to_string());
        g.board_written();

        let mut ai = AdvancedAi::targeting(crate::ai::advanced::VictoryTarget::Religion);
        ai.enable_missionary_last_charge_explores();

        let mut live = g.clone();
        assert_eq!(
            ai.last_charge_missionary_explores(&mut live, 0, missionary, "buddhism", &[]),
            Some(true),
            "planning seat on Large map falls back to expedition radius when 10-tile disk is clear"
        );

        let mut frozen = ai;
        frozen.set_rival_rules_frozen();
        let mut frozen_g = g;
        assert_eq!(
            frozen.last_charge_missionary_explores(&mut frozen_g, 0, missionary, "buddhism", &[]),
            None,
            "frozen rival preserves legacy 10-tile v1 cap"
        );
    }

    #[test]
    fn planning_religion_spends_last_charge_on_adjacent_and_all_charted_targets() {
        let mut g = crate::game::Game::new_full(2, 84, 30, 51_210, 250, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
        }
        let cap = g.found_city_for(0, (4, 15), None);
        g.cities
            .get_mut(&cap)
            .unwrap()
            .pressure
            .insert("buddhism".to_string(), 400.0);
        g.players[0].religion = Some("buddhism".to_string());
        let rival_pos = (16, 15);
        let rival_city = g.found_city_for(1, rival_pos, None);
        // Partially converted city (already has some Buddhism pressure).
        g.cities
            .get_mut(&rival_city)
            .unwrap()
            .pressure
            .insert("buddhism".to_string(), 100.0);
        g.cities
            .get_mut(&rival_city)
            .unwrap()
            .pressure
            .insert("hinduism".to_string(), 300.0);
        g.record_contact(0, 1);
        g.players[0].explored.clear();
        g.players[0].explored.insert((4, 15));
        g.players[0].explored.insert(rival_pos);
        g.players[0].explored.insert((15, 15));

        let adjacent = g.spawn_test_unit("missionary", 0, (15, 15));
        g.units.get_mut(&adjacent).unwrap().charges = 1;
        g.units.get_mut(&adjacent).unwrap().religion = Some("buddhism".to_string());
        let far = g.spawn_test_unit("missionary", 0, (10, 15));
        g.units.get_mut(&far).unwrap().charges = 1;
        g.units.get_mut(&far).unwrap().religion = Some("buddhism".to_string());
        g.board_written();

        let mut ai = AdvancedAi::targeting(crate::ai::advanced::VictoryTarget::Religion);
        ai.enable_missionary_last_charge_explores();

        assert_eq!(
            ai.last_charge_missionary_explores(&mut g, 0, adjacent, "buddhism", &[rival_pos]),
            None,
            "planning Religion missionary standing beside a partially converted target spends its charge"
        );
        assert_eq!(
            ai.last_charge_missionary_explores(&mut g, 0, far, "buddhism", &[rival_pos]),
            None,
            "once every living major is met and charted, last-charge missionary converts targets instead of exploring fog"
        );
    }
}
