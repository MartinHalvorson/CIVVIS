//! `civilian-out-of-reach`: settlers and builders stay out of a hostile
//! reach, flee it, and are stacked with a guard when they cannot. The live
//! bridge also keeps early Settlers close to the capital that launched them.
//!
//! Opt-in (`Kind::OptIn` in `genes.rs`), ships off, priced by `gene_screen`
//! beside every other gene — see `docs/CIVILIAN_SAFETY.md`. Its own file
//! because `src/ai/advanced.rs` is the most contended file in the
//! repository.
//!
//! Three engine facts make the rule exact, and the shipped answers weak:
//!
//! - **Capture is a move.** `resolve_entered_units` transfers a Settler or
//!   Builder to whichever military unit steps onto its tile; a civilian
//!   cannot be attacked at all. The tiles a raider can *end its next move
//!   on* — `Game::threat_reach`, its full allowance, through blockers — are
//!   therefore exactly the tiles a civilian must not stand on alone.
//! - **Barbarians move after every major in the same world turn**, so a
//!   civilian left on such a tile at the end of our turn is taken before it
//!   moves again. "One turn away" means "inside `threat_reach` right now".
//! - **A stacked civilian cannot be captured**: `can_enter_past` refuses the
//!   raider a tile holding a friendly military unit. A guard on the tile is
//!   protection outright; a guard beside it is not.
//!
//! What ships today in a native game prices a Settler with a geometric disk
//! (`wdist ≤ moves.ceil()`, `settlement_tile_risk`) under the *military*
//! model — the capture tiers and the retreat block are gated on the
//! host-only `live_formationless_settler_shadow` — as a soft score a single
//! on-tile guard discounts under the limit, and the stacked-guard system is
//! host-only too. The Builder path (`builder-barbarian-safety`, off) already
//! reads the exact flood but credits no escort and never flees off a job.
//!
//! With this gene on, for every Settler and Builder, every turn:
//!
//! 1. **Flee first.** A civilian standing inside the reach with no guard on
//!    its tile moves before anything else — to the reachable tile outside
//!    the reach that keeps the most progress toward its goal, else the tile
//!    fewest raiders can reach and the farthest from the nearest.
//! 2. **Never step into reach.** The next route step is refused when it is
//!    inside the reach and unguarded; a safe neighbour that still makes
//!    progress is taken instead, otherwise the civilian holds where it is
//!    safe. The doorstep exception: a Settler may enter its own site inside
//!    the reach when it keeps movement to found the city this same turn —
//!    the city is there before the raider moves.
//! 3. **Summon the guard.** A threatened Settler that cannot stay out of the
//!    reach calls a healthy military unit that can reach its tile this turn,
//!    binds it, and the pair walks together: a land guard covers land and can
//!    embark with a long expedition, while a naval guard covers every
//!    water-to-water leg. The settler pulls a stacked guard along with every
//!    step, and the guard's own turn (`stacked_guard_step`) keeps it on the
//!    settler's tile.
//!    The bond is released when no raider is within
//!    `SETTLER_ESCORT_THREAT_RADIUS`, unless the Settler is on a committed
//!    long expedition, or when the settler is gone.
//!
//! Visibility follows every other civilian-risk path: raiders inside the
//! current vision frame (`battlefront_visibility`) are exact, while the live
//! capture lessons retain a bounded last-seen projection after a visible unit
//! leaves the host's visible-only export. Native boards only get that second
//! behavior when `hostile-memory` is explicitly enabled.
//!
//! Off, every touched path is unchanged.
//!
//! **What the live seat learned (2026-08-28, twenty-four captures in ten
//! runs)** — two host-only treatments, on for the Civilization VI seat and
//! inert on a native board, so no screened gene changes under them:
//!
//! - `live-barbarian-scouts-capture`: the host's barbarian recon units DO
//!   capture (one scout took four settlers in run civvis-20260828T122324Z),
//!   so `barbarian_reach` and the other exact capture models count them.
//! - `live-settler-capture-lessons`: (1) a settler that leaves the board
//!   without a city within two tiles of where it stood was TAKEN, and every
//!   site within `SETTLER_CAPTURE_SCAR_RADIUS` of that ground is dead for
//!   every settler for `SETTLER_DEAD_SITE_AVOID_TURNS` (the same nest ate six
//!   settlers in run civvis-20260829T000643Z while each retired it for itself
//!   alone); (2) a flee with no safe tile prefers a tile holding one of our
//!   military units — a stack a raider must first break — to the least
//!   exposed bare tile, and never holds still beside a raider while a
//!   farther tile exists (run civvis-20260829T022749Z t78: "holds inside a
//!   barbarian's reach" beside a skirmisher, two tiles from a full-health
//!   archer); (3) the strongest guard that can reach the settler this turn
//!   is summoned first, not the nearest (an archer was bound over a
//!   warrior and died on the settler's tile); (4) a guard is not released
//!   while a known barbarian camp is within `SETTLER_ESCORT_THREAT_RADIUS`
//!   — "no visible hostile within 8 tiles" preceded six captures by one
//!   turn. (5) early Settlers remember their one-city capital and do not
//!   deliberately target beyond its six-tile opening corridor; an emergency
//!   flee that carries one farther out switches to a homeward return.

use super::{
    AdvancedAi, CITY_MAX_HP, SETTLER_CAPTURE_SCAR_RADIUS, SETTLER_DEAD_SITE_AVOID_TURNS,
    SETTLER_ESCORT_THREAT_RADIUS, SETTLER_RETREAT_LIMIT, STACKED_GUARD_MIN_HP,
};
use crate::game::{Action, Game};
use crate::reasoning::plain;
use crate::shared_sort::SharedSort;
use crate::think;
use crate::Pos;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::sync::{Arc, Weak};

const RAIDER_U_MILITARY: u8 = 1;
const RAIDER_U_AIR: u8 = 2;
const RAIDER_U_SEA: u8 = 4;
const RAIDER_U_RECON: u8 = 8;

#[derive(Clone, Copy, Default)]
struct RaiderUnitEntry {
    flags: u8,
    moves: f64,
}

struct RaiderUnitMetaTable {
    rules: Weak<crate::rules::Rules>,
    entries: Vec<RaiderUnitEntry>,
}

impl RaiderUnitMetaTable {
    fn build(rules: &Arc<crate::rules::Rules>) -> Self {
        let mut max_id = 0usize;
        for &name in rules.units.keys() {
            max_id = max_id.max(name.id() as usize + 1);
        }
        let mut entries = vec![RaiderUnitEntry::default(); max_id];
        for (&name, spec) in &rules.units {
            let mut flags = 0u8;
            if spec.class == "military" {
                flags |= RAIDER_U_MILITARY;
            }
            if spec.domain.as_deref() == Some("air") {
                flags |= RAIDER_U_AIR;
            } else if spec.domain.as_deref() == Some("sea") {
                flags |= RAIDER_U_SEA;
            }
            if spec.promotion_class == "recon" {
                flags |= RAIDER_U_RECON;
            }
            entries[name.id() as usize] = RaiderUnitEntry {
                flags,
                moves: spec.moves,
            };
        }
        Self {
            rules: Arc::downgrade(rules),
            entries,
        }
    }

    #[inline]
    fn get(&self, rules: &crate::rules::Rules, kind: crate::name::Name) -> RaiderUnitEntry {
        if let Some(&entry) = self.entries.get(kind.id() as usize) {
            if entry.flags != 0 || entry.moves != 0.0 {
                return entry;
            }
        }
        if let Some(spec) = rules.units.get_interned(kind) {
            let mut flags = 0u8;
            if spec.class == "military" {
                flags |= RAIDER_U_MILITARY;
            }
            if spec.domain.as_deref() == Some("air") {
                flags |= RAIDER_U_AIR;
            } else if spec.domain.as_deref() == Some("sea") {
                flags |= RAIDER_U_SEA;
            }
            if spec.promotion_class == "recon" {
                flags |= RAIDER_U_RECON;
            }
            RaiderUnitEntry {
                flags,
                moves: spec.moves,
            }
        } else {
            RaiderUnitEntry::default()
        }
    }
}

thread_local! {
    static RAIDER_UNIT_META: RefCell<[Option<RaiderUnitMetaTable>; 2]> =
        const { RefCell::new([None, None]) };
}

#[inline]
fn with_raider_unit_meta<R>(
    rules: &Arc<crate::rules::Rules>,
    f: impl FnOnce(&RaiderUnitMetaTable) -> R,
) -> R {
    let ptr = Arc::as_ptr(rules);
    RAIDER_UNIT_META.with(|cell| {
        let mut slots = cell.borrow_mut();
        if let Some(t) = slots[0].as_ref() {
            if t.rules.as_ptr() == ptr && t.rules.strong_count() > 0 {
                return f(t);
            }
        }
        if let Some(t) = slots[1].as_ref() {
            if t.rules.as_ptr() == ptr && t.rules.strong_count() > 0 {
                slots.swap(0, 1);
                return f(slots[0].as_ref().expect("raider unit meta swapped"));
            }
        }
        let built = RaiderUnitMetaTable::build(rules);
        if Arc::strong_count(rules) > 1 {
            slots[1] = slots[0].take();
            slots[0] = Some(built);
            f(slots[0].as_ref().expect("raider unit meta initialized"))
        } else {
            f(&built)
        }
    })
}

/// Raiders farther than this many times their movement allowance from a
/// civilian cannot reach it even on roads (a road step costs at least a
/// quarter move); everything nearer is flooded exactly.
const REACH_SCAN_MOVE_MULTIPLE: f64 = 2.0;
/// Jobs and sites are priced against raiders this far around the civilian
/// — the raid leash is ten tiles and a Horseman moves four.
pub(super) const REACH_SCAN_RADIUS: i32 = 10;
/// The live Civ VI bridge conservatively treats a visible barbarian Scout as
/// able to capture any land tile within two hexes.  Its path query cannot
/// always answer for a civilian-occupied destination, so the bridge falls
/// back to this geometric floor (`Map.GetPlotDistance <= 2`).  Keep the
/// native live envelope at the same floor; otherwise the planner can send a
/// Settler onto a tile the host will refuse, leaving it exposed on its
/// current tile for the hostile phase.
pub(super) const LIVE_SCOUT_CAPTURE_RADIUS: i32 = 2;
/// How long a hostile the seat has actually seen keeps counting after it walks
/// back into the fog, under `hostile-memory` or the live capture lessons.
///
/// ⚠ THE HOSTILE LIST IS VISIBLE-ONLY AND THE SETTLERS DIE TO WHAT IS NOT ON
/// IT. Twenty-eight real settler losses over eleven live King runs
/// (2026-08-29) classify as: TEN walked into a hostile that was not visible
/// anywhere within three tiles on the previous turn's state, eight were taken
/// while parked waiting for a guard, six moved inside a visible hostile's
/// reach unescorted, two were zone-of-control pinned, and two were taken by
/// Free Cities units (player 62), which this reach ignored outright. Four
/// turns is the window the losses live in: the median settler was ten turns
/// old at its capture and the destination had changed within the last eight
/// turns in nineteen of the twenty-eight, so a raider seen five turns ago has
/// usually been overtaken by the walk anyway, while one seen last turn is the
/// single best predictor the board has of what takes the settler next.
pub(super) const HOSTILE_MEMORY_TURNS: u32 = 4;

/// Tiles a raider could end its next move on.
enum RaiderReach {
    /// Exact reach list (`threat_reach_arc` or fallback projection). Always
    /// sorted and deduplicated when longer than 16 entries.
    Exact(Arc<[Pos]>),
    /// Geometric disk on a non-sphere, non-Mobius map with canonical origin:
    /// exact equivalent of `g.wdisk(pos, radius)` filtered by `is_water == sea`.
    Projected { radius: i32 },
}

/// One known raider and the tiles it could end its next move on.
struct Raider {
    pos: Pos,
    sea: bool,
    newly_hidden: bool,
    reach: RaiderReach,
    /// Optional geometric land-only capture floor on a non-sphere, non-Mobius
    /// map with canonical origin: exact equivalent of unioning
    /// `g.wdisk(pos, radius)` filtered by `!is_water`.
    land_floor_radius: Option<i32>,
}

impl Raider {
    fn reaches(&self, g: &Game, pos: Pos) -> bool {
        let tables = g.movement_tables();
        let in_base = match &self.reach {
            RaiderReach::Exact(tiles) => {
                if tiles.len() <= 16 {
                    tiles.contains(&pos)
                } else {
                    tiles.binary_search(&pos).is_ok()
                }
            }
            RaiderReach::Projected { radius } => {
                g.wdist(self.pos, pos) <= *radius
                    && g.map
                        .get(pos)
                        .is_some_and(|tile| tables.is_water(tile) == self.sea)
            }
        };
        if in_base {
            return true;
        }
        self.land_floor_radius.is_some_and(|radius| {
            g.wdist(self.pos, pos) <= radius
                && g.map.get(pos).is_some_and(|tile| !tables.is_water(tile))
        })
    }
}

/// Everything a known hostile raider could take next turn, around one
/// civilian.
pub(super) struct BarbarianReach {
    raiders: Vec<Raider>,
}

impl BarbarianReach {
    pub(super) fn ships_only(&self) -> bool {
        !self.raiders.is_empty() && self.raiders.iter().all(|raider| raider.sea)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.raiders.is_empty()
    }

    #[inline]
    fn raider_covers(g: &Game, raider: &Raider, pos: Pos) -> bool {
        if !raider.sea {
            return raider.pos == pos || raider.reaches(g, pos);
        }
        let tables = g.movement_tables();
        if let Some(idx) = g.map.tiles.index_of(pos) {
            let tiles = g.map.tiles.values().as_slice();
            g.map.neighbor_indices(idx).as_slice().iter().any(|&nb| {
                let tile = &tiles[nb as usize];
                tables.is_water(tile) && raider.reaches(g, tile.pos)
            })
        } else {
            g.nbrs(pos).into_iter().any(|neighbour| {
                g.map
                    .get(neighbour)
                    .is_some_and(|tile| tables.is_water(tile))
                    && raider.reaches(g, neighbour)
            })
        }
    }

    /// Could a raider stand on `pos` next turn? A ship takes a coastal land
    /// tile from the water beside it, as `barbarian_capture_reaches` prices
    /// the Builder's job.
    pub(super) fn covers(&self, g: &Game, pos: Pos) -> bool {
        self.raiders
            .iter()
            .any(|raider| Self::raider_covers(g, raider, pos))
    }

    /// Take an extra look during the first two turns out of sight. Older
    /// sightings still cover the normal routing window.
    pub(super) fn covers_from_fog(&self, g: &Game, pos: Pos) -> bool {
        self.raiders
            .iter()
            .any(|raider| raider.newly_hidden && Self::raider_covers(g, raider, pos))
    }

    pub(super) fn raiders_covering(&self, g: &Game, pos: Pos) -> usize {
        self.raiders
            .iter()
            .filter(|raider| Self::raider_covers(g, raider, pos))
            .count()
    }

    /// A ship can move onto this water tile. Unlike civilian coastal capture,
    /// this does not treat adjacent land as an embarked military position.
    fn naval_covers(&self, g: &Game, pos: Pos) -> bool {
        self.raiders
            .iter()
            .any(|raider| raider.sea && (raider.pos == pos || raider.reaches(g, pos)))
    }

    fn land_covers(&self, g: &Game, pos: Pos) -> bool {
        self.raiders
            .iter()
            .any(|raider| !raider.sea && (raider.pos == pos || raider.reaches(g, pos)))
    }

    /// Hex distance to the nearest raider, `i32::MAX` when there is none.
    pub(super) fn nearest(&self, g: &Game, pos: Pos) -> i32 {
        self.raiders
            .iter()
            .map(|raider| g.wdist(raider.pos, pos))
            .min()
            .unwrap_or(i32::MAX)
    }
}

impl AdvancedAi {
    /// V3 revises the family's bounded forecast when its entire area is in
    /// current sight and the unit has not been re-observed there. This is a
    /// risk estimate, not an exhaustive path search: the family retains its
    /// existing one-hex uncertainty growth per elapsed turn. Do not interpret
    /// a simulated mid-turn kill as a fresh observation, or a visible tile as
    /// proof that a unit capable of camouflage is absent.
    pub(super) fn forget_cleared_hostile_sightings(
        &mut self,
        g: &Game,
        visible: &crate::world::TileBits,
    ) {
        self.hostile_last_seen.retain(|_, record| {
            let elapsed = g.turn.saturating_sub(record.when);
            if elapsed == 0 {
                return true;
            }
            let spec = &g.rules.units[record.kind];
            if matches!(spec.promotion_class.as_str(), "recon" | "naval_raider") {
                return true;
            }
            let radius = (spec.moves.ceil() as i32 + elapsed as i32).max(1);
            g.map
                .disk_any(record.pos, radius, |pos| !g.sees(visible, pos))
        });
    }

    /// Keep a safe land escort out of a known fleet's reach while chasing its
    /// settler. The ordinary follow step is tried on isolated state so this
    /// covers its actual choice, including risk-aware routing and fallback.
    pub(super) fn escort_naval_memory_step(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        target: Pos,
    ) -> Option<bool> {
        let unit = g.units.get(&uid)?;
        let current = unit.pos;
        if !(self.hostile_memory_2 || self.hostile_memory_3)
            || matches!(
                g.rules.units[unit.kind].domain.as_deref(),
                Some("sea" | "air")
            )
            || g.map
                .get(current)
                .is_some_and(|tile| g.rules.is_water(tile))
        {
            return None;
        }
        let reach = self.barbarian_reach(g, pid, current, REACH_SCAN_RADIUS);
        if !g.nbrs(current).into_iter().any(|pos| {
            g.map.get(pos).is_some_and(|tile| g.rules.is_water(tile)) && reach.naval_covers(g, pos)
        }) || reach.land_covers(g, current)
            || super::battle_planner::strike_danger(g, pid, current, uid) != 0.0
        {
            return None;
        }
        let mut trial = g.speculative_clone();
        let mut trial_base = self.base.clone();
        trial_base.journal = Default::default();
        if !trial_base.step_toward(&mut trial, pid, uid, target) {
            return None;
        }
        let chosen = trial.units.get(&uid)?.pos;
        if !g.map.get(chosen).is_some_and(|tile| g.rules.is_water(tile))
            || !reach.naval_covers(g, chosen)
        {
            return None;
        }
        let here = g.wdist(current, target);
        let mut dry: Vec<_> = g
            .nbrs(current)
            .into_iter()
            .filter(|pos| {
                g.map.get(*pos).is_some_and(|tile| !g.rules.is_water(tile))
                    && g.wdist(*pos, target) < here
                    && g.can_move(uid, *pos)
                    && !reach.land_covers(g, *pos)
                    && super::battle_planner::strike_danger(g, pid, *pos, uid) == 0.0
            })
            .collect();
        dry.sort_by_key_shared(|pos| (g.wdist(*pos, target), *pos));
        for pos in dry {
            if self.base.path_move(g, pid, uid, pos) {
                think!(self.journal(), Expansion, Detail, "Guard follows on land";
                       "the ordinary step would embark into a known fleet's reach"; pos);
                return Some(true);
            }
        }
        think!(self.journal(), Expansion, Detail, "Guard waits ashore";
               "the next escort step enters a known fleet's reach; no safe forward land step exists";
               current);
        Some(self.base.fortify_or_stop(g, pid, uid))
    }

    /// The exact one-turn reach constraint is an opt-in on native boards,
    /// but the live bridge always carries the capture lessons.  Keeping that
    /// distinction here lets the host protect both civilian kinds without
    /// changing a screened native genome.
    #[cfg(test)]
    pub(super) fn civilian_reach_safety_on(&self) -> bool {
        self.civilian_out_of_reach || self.live_settler_capture_lessons
    }

    /// The reach holds as a Builder reads them. `builders-work-through-raiders`
    /// leaves the live capture lessons to the Settlers they were written for:
    /// a Builder then steps and picks jobs under the native Builder safety
    /// (`builder-barbarian-safety`), which still refuses a tile a raider can
    /// take, instead of refusing every job and step a raider could reach next
    /// turn. The native opt-in `civilian-out-of-reach` keeps its holds.
    ///
    /// Ladder proxy, Immortal, the Science lane: with the lessons on its
    /// Builders a seat left a worked, improvable first-copy luxury unimproved
    /// for 40+ turns with a Builder one to three tiles away ("Builder waits
    /// outside a barbarian's reach"), and 44% of its cities were Displeased
    /// at turn 50 against the rivals' 11%. See
    /// `docs/eval/2026-09-26-ladder-proxy-immortal.md`.
    pub(super) fn builder_reach_safety_on(&self) -> bool {
        self.civilian_out_of_reach
            || (self.live_settler_capture_lessons && !self.builders_work_through_raiders)
            || self.builders_dodge_the_war_reach
    }

    /// `builders-dodge-the-war-reach`: the Builder's reach leaves the
    /// barbarians out. True only where the gene alone switched the Builder's
    /// reach safety on; under `civilian-out-of-reach` or the live lessons
    /// without `builders-work-through-raiders` the Builder keeps the full
    /// reach. See `advanced/builders_dodge_the_war_reach.rs`.
    pub(super) fn builder_reach_is_war_only(&self) -> bool {
        self.builders_dodge_the_war_reach
            && !self.civilian_out_of_reach
            && !(self.live_settler_capture_lessons && !self.builders_work_through_raiders)
    }

    /// The reach a Builder answers: [`Self::barbarian_reach`], or under
    /// `builders-dodge-the-war-reach` alone every owner at war with us but
    /// the barbarians.
    pub(super) fn builder_reach(
        &self,
        g: &Game,
        pid: usize,
        around: Pos,
        radius: i32,
    ) -> BarbarianReach {
        self.raider_reach_in(
            g,
            pid,
            around,
            radius,
            true,
            self.builder_reach_is_war_only(),
        )
    }

    /// The reach of every visible hostile military unit that could capture a
    /// civilian at `around`: raiders within `radius`, each flooded with its
    /// full allowance through blockers (`threat_reach`). Native/evaluator
    /// boards retain the historical barbarian-only envelope. The live seat's
    /// capture lessons widen the current-frame envelope to every at-war owner,
    /// because `resolve_entered_units` gives a civilian to whichever hostile
    /// military unit steps onto it — a major's Horseman or a Free City's
    /// Warrior is not special to the engine. Recon units are engine-managed
    /// scouts, not raiders — see `barbarian_scouts_are_scouts` — except on the
    /// live seat, whose scouts capture (`live_barbarian_scouts_capture`).
    ///
    /// ⭐ `hostile-memory` (opt-in, off) widens exactly two things about the
    /// native set, and nothing else. The live capture lessons already widen
    /// the *current* visible set to every at-war owner; this gene adds that
    /// owner rule to native/evaluator boards and remembers stale sightings.
    /// The live lessons also remember stale hostiles, but keep the same
    /// all-at-war owner scope they use for the current frame.
    ///
    /// 1. **Every owner the seat is at war with**, not the Barbarian player
    ///    alone. `resolve_entered_units` hands a Settler to whichever hostile
    ///    military unit steps onto its tile — the engine has never asked who
    ///    owns that unit — so a Free Cities Warrior and a major's Horseman
    ///    take a civilian on exactly the terms a raider does. Two of the
    ///    twenty-eight live losses of 2026-08-29 were Free Cities captures
    ///    (player 62) that this envelope did not model at all.
    /// 2. **A hostile seen within [`HOSTILE_MEMORY_TURNS`] turns**, projected
    ///    from where it was last seen and padded by the turns since. Ten of
    ///    those twenty-eight losses had NO visible hostile within three tiles
    ///    on the previous turn's state: the unit that took the settler was in
    ///    the fog when the step was priced, and half the time the board had
    ///    watched it walk in there.
    ///
    /// ⚠ A remembered raider is projected with `wdisk` from its LAST SEEN
    /// tile, never `threat_reach`, which floods from the unit's true current
    /// position — fog knowledge the seat does not have and must not spend. The
    /// pad is the turns elapsed, so a raider seen three turns ago is priced as
    /// able to have walked three turns' worth of ground in any direction.
    pub(super) fn barbarian_reach(
        &self,
        g: &Game,
        pid: usize,
        around: Pos,
        radius: i32,
    ) -> BarbarianReach {
        self.raider_reach(g, pid, around, radius, true)
    }

    /// Military units use terrain-aware reach for an observed raider. The
    /// host's geometric capture fallback applies to civilian destinations;
    /// borrowing it here makes shooters retreat through mountain barriers.
    /// Unseen enemies still use the same last-sighting projection.
    pub(super) fn military_raider_reach(
        &self,
        g: &Game,
        pid: usize,
        around: Pos,
        radius: i32,
    ) -> BarbarianReach {
        self.raider_reach(g, pid, around, radius, false)
    }

    fn raider_reach(
        &self,
        g: &Game,
        pid: usize,
        around: Pos,
        radius: i32,
        civilian_capture_floor: bool,
    ) -> BarbarianReach {
        self.raider_reach_in(g, pid, around, radius, civilian_capture_floor, false)
    }

    /// [`Self::raider_reach`], or with `war_only` the units of every owner
    /// at war with us but the barbarians, whichever other gene is on.
    fn raider_reach_in(
        &self,
        g: &Game,
        pid: usize,
        around: Pos,
        radius: i32,
        civilian_capture_floor: bool,
        war_only: bool,
    ) -> BarbarianReach {
        let mut raiders = Vec::new();
        // Native/evaluator boards preserve their screened barbarian-only
        // answer. The live host has proved that the same capture rule applies
        // to any visible owner at war with the seat, even when no Barbarian
        // player is present in the mirrored unit table.
        let current_frame_includes_all_hostiles = self.hostile_memory
            || self.hostile_memory_2
            || self.hostile_memory_3
            || self.live_settler_capture_lessons;
        let uses_memory = current_frame_includes_all_hostiles;
        let has_memory = uses_memory && !self.hostile_last_seen.is_empty();
        let in_scope_slow = |owner: usize| {
            owner < g.players.len()
                && g.is_at_war(pid, owner)
                && if war_only {
                    owner != pid && !g.players[owner].is_barbarian
                } else if current_frame_includes_all_hostiles {
                    owner != pid
                } else {
                    Some(owner) == g.barb_pid
                }
        };
        let in_scope_mask: Option<u64> = g.war_mask_cached(pid).map(|war_mask| {
            let mut mask = war_mask;
            if pid < 64 {
                mask &= !(1u64 << pid);
            }
            if war_only {
                for (owner, player) in g.players.iter().enumerate() {
                    if player.is_barbarian {
                        mask &= !(1u64 << owner);
                    }
                }
            } else if !current_frame_includes_all_hostiles {
                mask = match g.barb_pid {
                    Some(barb) if barb < 64 => mask & (1u64 << barb),
                    _ => 0,
                };
            }
            mask
        });
        let in_scope = |owner: usize| match in_scope_mask {
            Some(mask) => owner < 64 && (mask & (1u64 << owner)) != 0,
            None => in_scope_slow(owner),
        };
        if in_scope_mask == Some(0) && !has_memory {
            return BarbarianReach { raiders };
        }
        let flat_dist = super::settlement_value::FlatDist::of(&g.map);
        let tables = g.movement_tables();
        let can_use_geometric_base =
            g.map.sphere().is_none() && g.map.topology != crate::world::Topology::Mobius;
        let mut memo_guard = None;
        let mut visible_cache: Option<Arc<crate::world::TileBits>> = None;
        with_raider_unit_meta(&g.rules, |unit_meta| {
            let mut add_raider = |kind: &crate::name::Name,
                                  owner: usize,
                                  unit_id: Option<u32>,
                                  from: Pos,
                                  pad: i32,
                                  seen_now: bool| {
                let limit = radius + pad;
                if can_use_geometric_base && (from.1 - around.1).abs() > limit {
                    return;
                }
                let dist = flat_dist.dist(g, from, around);
                if dist > limit {
                    return;
                }
                let meta = unit_meta.get(&g.rules, *kind);
                let is_recon = (meta.flags & RAIDER_U_RECON) != 0;
                // A recon unit is an engine-managed scout for the BARBARIAN seat;
                // a major's or a Free City's Scout captures a civilian like
                // anything else. The owner qualification keeps the native
                // barbarian-scout exemption while the live/current-hostile frame
                // can still price a major or Free City Scout.
                let engine_managed_scout = is_recon
                    && !self.live_barbarian_scouts_capture
                    && (!current_frame_includes_all_hostiles || g.players[owner].is_barbarian);
                if (meta.flags & RAIDER_U_MILITARY) == 0
                    || (meta.flags & RAIDER_U_AIR) != 0
                    || engine_managed_scout
                {
                    return;
                }
                if memo_guard.is_none() && unit_id.is_some() {
                    memo_guard = Some(g.movement_query_memo());
                }
                let movement = unit_id
                    .map(|uid| g.unit_max_moves(uid))
                    .unwrap_or(meta.moves);
                let farthest = (movement * REACH_SCAN_MOVE_MULTIPLE).ceil() as i32 + 1;
                if dist > farthest.max(1) + 1 + pad {
                    return;
                }
                let is_live_scout = is_recon && self.live_barbarian_scouts_capture;
                let sea = (meta.flags & RAIDER_U_SEA) != 0;
                let can_use_geometric =
                    can_use_geometric_base && g.map.get(from).is_some_and(|tile| tile.pos == from);
                let floor_radius = if civilian_capture_floor && is_live_scout {
                    // `threat_reach` is the exact movement flood and remains the
                    // source of truth for every native/evaluator unit. On the
                    // live seat, however, the host's conservative scout guard
                    // intentionally ignores terrain/path answers when the
                    // destination contains a civilian. Union only its measured
                    // two-hex land floor so the native route and host refusal
                    // cannot disagree on the first leg.
                    Some(LIVE_SCOUT_CAPTURE_RADIUS)
                } else if civilian_capture_floor
                    && self.live_settler_capture_lessons
                    && !sea
                    && meta.moves > 0.0
                {
                    // The host bridge has one deliberately conservative fallback
                    // that the native movement flood cannot reproduce: when
                    // `GetMoveToPathEx` cannot answer for a civilian-occupied
                    // destination, it treats every land tile within the unit's
                    // static `BaseMoves` radius as reachable. Union the same
                    // geometric land floor for the live bridge only.
                    Some(meta.moves.ceil() as i32)
                } else {
                    None
                };
                let (reach, land_floor_radius) = if seen_now {
                    let base_arc: Arc<[Pos]> = unit_id
                        .map(|uid| g.threat_reach_arc(uid))
                        .unwrap_or_else(|| Arc::from([]));
                    let (reach_arc, lazy_floor) = if let Some(radius) = floor_radius {
                        if can_use_geometric {
                            (base_arc, Some(radius))
                        } else {
                            let mut tiles = base_arc.to_vec();
                            tiles.extend(g.wdisk(from, radius).into_iter().filter(|pos| {
                                g.map.get(*pos).is_some_and(|tile| !tables.is_water(tile))
                            }));
                            if tiles.len() > 16 {
                                tiles.sort_unstable();
                                tiles.dedup();
                            }
                            (Arc::from(tiles), None)
                        }
                    } else {
                        (base_arc, None)
                    };
                    (RaiderReach::Exact(reach_arc), lazy_floor)
                } else {
                    // The projection. `threat_reach` is unavailable by
                    // construction — it starts from the unit's true current
                    // position, not where the seat last saw it — so this is the
                    // geometric envelope from the remembered tile, grown by one
                    // turn of allowance for every turn since.
                    let projected = (meta.moves.ceil() as i32 + pad).max(1);
                    if can_use_geometric {
                        (RaiderReach::Projected { radius: projected }, floor_radius)
                    } else {
                        let mut tiles: Vec<Pos> = g
                            .wdisk(from, projected)
                            .into_iter()
                            .filter(|pos| {
                                g.map
                                    .get(*pos)
                                    .is_some_and(|tile| tables.is_water(tile) == sea)
                            })
                            .collect();
                        if let Some(radius) = floor_radius {
                            tiles.extend(g.wdisk(from, radius).into_iter().filter(|pos| {
                                g.map.get(*pos).is_some_and(|tile| !tables.is_water(tile))
                            }));
                        }
                        if tiles.len() > 16 {
                            tiles.sort_unstable();
                            tiles.dedup();
                        }
                        (RaiderReach::Exact(Arc::from(tiles)), None)
                    }
                };
                raiders.push(Raider {
                    pos: from,
                    sea,
                    newly_hidden: !seen_now && pad <= 2,
                    reach,
                    land_floor_radius,
                });
            };

            type AddRaiderFn<'a> =
                dyn FnMut(&crate::name::Name, usize, Option<u32>, Pos, i32, bool) + 'a;
            let host_facts_empty = g.host_unit_facts.is_empty();
            let mut current_keys = crate::fast_map::FastSet::default();
            let visit_scoped_unit =
                |unit: &crate::game::Unit,
                 visible_cache: &mut Option<Arc<crate::world::TileBits>>,
                 current_keys: &mut crate::fast_map::FastSet<i64>,
                 add_raider: &mut AddRaiderFn<'_>| {
                    if !has_memory {
                        if can_use_geometric_base && (unit.pos.1 - around.1).abs() > radius {
                            return;
                        }
                        if flat_dist.dist(g, unit.pos, around) > radius {
                            return;
                        }
                        let visible = visible_cache
                            .get_or_insert_with(|| self.battlefront_visibility(g, pid));
                        if !(g.sees(visible, unit.pos) && g.unit_visible_to(unit.id, pid)) {
                            return;
                        }
                        add_raider(&unit.kind, unit.owner, Some(unit.id), unit.pos, 0, true);
                        return;
                    }
                    let key = if host_facts_empty {
                        unit.id as i64
                    } else {
                        super::hostile_memory_key(g, unit)
                    };
                    let remembered_record = self.hostile_last_seen.get(&key);
                    let unit_far = (can_use_geometric_base
                        && (unit.pos.1 - around.1).abs() > radius)
                        || flat_dist.dist(g, unit.pos, around) > radius;
                    if unit_far {
                        let record_far = match remembered_record {
                            None => true,
                            Some(record) => {
                                let elapsed = g.turn.saturating_sub(record.when);
                                elapsed > HOSTILE_MEMORY_TURNS || {
                                    let limit = radius + elapsed as i32;
                                    (can_use_geometric_base
                                        && (record.pos.1 - around.1).abs() > limit)
                                        || flat_dist.dist(g, record.pos, around) > limit
                                }
                            }
                        };
                        if record_far {
                            return;
                        }
                    }
                    let visible =
                        visible_cache.get_or_insert_with(|| self.battlefront_visibility(g, pid));
                    let seen_now = g.sees(visible, unit.pos) && g.unit_visible_to(unit.id, pid);
                    // V3 gives the native hidden roster the same treatment as the
                    // live visible-only export: unseen units are represented solely
                    // by their records in the second pass. Their current owner,
                    // kind and movement bonuses are not observations.
                    if self.hostile_memory_3 && !seen_now {
                        return;
                    }
                    let (from, pad) = if seen_now {
                        if remembered_record.is_some() {
                            current_keys.insert(key);
                        }
                        (unit.pos, 0)
                    } else {
                        let Some(record) = remembered_record else {
                            return;
                        };
                        current_keys.insert(key);
                        let elapsed = g.turn.saturating_sub(record.when);
                        if elapsed > HOSTILE_MEMORY_TURNS {
                            return;
                        }
                        (record.pos, elapsed as i32)
                    };
                    add_raider(&unit.kind, unit.owner, Some(unit.id), from, pad, seen_now);
                };
            if let Some(mut mask) = in_scope_mask {
                let by_owner = g.units.by_owner_arc();
                while mask != 0 {
                    let owner = mask.trailing_zeros() as usize;
                    mask &= mask - 1;
                    if let Some(uids) = by_owner.get(owner) {
                        for &euid in uids {
                            if let Some(unit) = g.units.get(&euid) {
                                visit_scoped_unit(
                                    unit,
                                    &mut visible_cache,
                                    &mut current_keys,
                                    &mut add_raider,
                                );
                            }
                        }
                    }
                }
                if has_memory && self.hostile_memory_3 {
                    if host_facts_empty {
                        for (&key, record) in &self.hostile_last_seen {
                            let elapsed = g.turn.saturating_sub(record.when);
                            if elapsed > HOSTILE_MEMORY_TURNS {
                                continue;
                            }
                            let limit = radius + elapsed as i32;
                            if (can_use_geometric_base && (record.pos.1 - around.1).abs() > limit)
                                || flat_dist.dist(g, record.pos, around) > limit
                            {
                                continue;
                            }
                            if let Ok(uid_u32) = u32::try_from(key) {
                                if let Some(unit) = g.units.get(&uid_u32) {
                                    if !in_scope(unit.owner) {
                                        let visible = visible_cache.get_or_insert_with(|| {
                                            self.battlefront_visibility(g, pid)
                                        });
                                        if g.sees(visible, unit.pos)
                                            && g.unit_visible_to(unit.id, pid)
                                        {
                                            current_keys.insert(key);
                                        }
                                    }
                                }
                            }
                        }
                    } else {
                        for unit in g.units.values() {
                            if in_scope(unit.owner) {
                                continue;
                            }
                            let key = super::hostile_memory_key(g, unit);
                            if !self.hostile_last_seen.contains_key(&key) {
                                continue;
                            }
                            let visible = visible_cache
                                .get_or_insert_with(|| self.battlefront_visibility(g, pid));
                            if g.sees(visible, unit.pos) && g.unit_visible_to(unit.id, pid) {
                                current_keys.insert(key);
                            }
                        }
                    }
                }
            } else {
                for unit in g.units.values() {
                    if !in_scope(unit.owner) {
                        if !has_memory || !self.hostile_memory_3 {
                            continue;
                        }
                        let key = if host_facts_empty {
                            unit.id as i64
                        } else {
                            super::hostile_memory_key(g, unit)
                        };
                        if !self.hostile_last_seen.contains_key(&key) {
                            continue;
                        }
                        let visible = visible_cache
                            .get_or_insert_with(|| self.battlefront_visibility(g, pid));
                        if g.sees(visible, unit.pos) && g.unit_visible_to(unit.id, pid) {
                            current_keys.insert(key);
                        }
                        continue;
                    }
                    visit_scoped_unit(unit, &mut visible_cache, &mut current_keys, &mut add_raider);
                }
            }

            // `LiveMirror::new` rebuilds the foreign roster from the visible-only
            // `hostiles[]` export, so a unit that walked into fog is absent from
            // `g.units` rather than present with a hidden position. Feed those
            // remembered records directly into the same projected envelope. The
            // stable Civ 6 key prevents a currently visible unit from being counted
            // twice; it also prevents a fresh-board CIVVIS id from being mistaken
            // for a different hostile.
            if has_memory {
                for (key, record) in &self.hostile_last_seen {
                    let elapsed = g.turn.saturating_sub(record.when);
                    if elapsed > HOSTILE_MEMORY_TURNS {
                        continue;
                    }
                    let limit = radius + elapsed as i32;
                    if can_use_geometric_base && (record.pos.1 - around.1).abs() > limit {
                        continue;
                    }
                    if !in_scope(record.owner) || current_keys.contains(key) {
                        continue;
                    }
                    add_raider(
                        &record.kind,
                        record.owner,
                        None,
                        record.pos,
                        elapsed as i32,
                        false,
                    );
                }
            }
        });
        drop(memo_guard);
        BarbarianReach { raiders }
    }

    /// Hex distance to the nearest raider in `barbarian_reach(g, pid, around, radius)`
    /// without computing `threat_reach` floods or allocating reach sets.
    pub(super) fn nearest_barbarian_distance(
        &self,
        g: &Game,
        pid: usize,
        around: Pos,
        radius: i32,
    ) -> i32 {
        let mut nearest = i32::MAX;
        let current_frame_includes_all_hostiles = self.hostile_memory
            || self.hostile_memory_2
            || self.hostile_memory_3
            || self.live_settler_capture_lessons;
        let uses_memory = current_frame_includes_all_hostiles;
        let has_memory = uses_memory && !self.hostile_last_seen.is_empty();
        let visible = self.battlefront_visibility(g, pid);
        let in_scope_slow = |owner: usize| {
            owner < g.players.len()
                && g.is_at_war(pid, owner)
                && if current_frame_includes_all_hostiles {
                    owner != pid
                } else {
                    Some(owner) == g.barb_pid
                }
        };
        let in_scope_mask: Option<u64> = g.war_mask_cached(pid).map(|war_mask| {
            let mut mask = war_mask;
            if pid < 64 {
                mask &= !(1u64 << pid);
            }
            if !current_frame_includes_all_hostiles {
                mask = match g.barb_pid {
                    Some(barb) if barb < 64 => mask & (1u64 << barb),
                    _ => 0,
                };
            }
            mask
        });
        let in_scope = |owner: usize| match in_scope_mask {
            Some(mask) => owner < 64 && (mask & (1u64 << owner)) != 0,
            None => in_scope_slow(owner),
        };
        if in_scope_mask == Some(0) && !has_memory {
            return nearest;
        }
        let flat_dist = super::settlement_value::FlatDist::of(&g.map);
        let mut consider_raider =
            |kind: &crate::name::Name, owner: usize, unit_id: Option<u32>, from: Pos, pad: i32| {
                let dist = flat_dist.dist(g, from, around);
                if dist >= nearest || dist > radius + pad {
                    return;
                }
                let spec = &g.rules.units[kind];
                let domain = spec.domain.as_deref();
                let engine_managed_scout = spec.promotion_class == "recon"
                    && !self.live_barbarian_scouts_capture
                    && (!current_frame_includes_all_hostiles || g.players[owner].is_barbarian);
                if spec.class != "military" || domain == Some("air") || engine_managed_scout {
                    return;
                }
                let movement = unit_id
                    .map(|uid| g.unit_max_moves(uid))
                    .unwrap_or(spec.moves);
                let farthest = (movement * REACH_SCAN_MOVE_MULTIPLE).ceil() as i32 + 1;
                if dist > farthest.max(1) + 1 + pad {
                    return;
                }
                nearest = dist;
            };

        let host_facts_empty = g.host_unit_facts.is_empty();
        let mut current_keys = crate::fast_map::FastSet::default();
        for unit in g.units.values() {
            let scoped = in_scope(unit.owner);
            if !scoped {
                if !has_memory || !self.hostile_memory_3 {
                    continue;
                }
                let key = if host_facts_empty {
                    unit.id as i64
                } else {
                    super::hostile_memory_key(g, unit)
                };
                if !self.hostile_last_seen.contains_key(&key) {
                    continue;
                }
                if g.sees(&visible, unit.pos) && g.unit_visible_to(unit.id, pid) {
                    current_keys.insert(key);
                }
                continue;
            }
            let seen_now = g.sees(&visible, unit.pos) && g.unit_visible_to(unit.id, pid);
            if self.hostile_memory_3 && !seen_now {
                continue;
            }
            let (from, pad) = if seen_now {
                if has_memory {
                    let key = if host_facts_empty {
                        unit.id as i64
                    } else {
                        super::hostile_memory_key(g, unit)
                    };
                    if self.hostile_last_seen.contains_key(&key) {
                        current_keys.insert(key);
                    }
                }
                (unit.pos, 0)
            } else {
                if !has_memory {
                    continue;
                }
                let key = if host_facts_empty {
                    unit.id as i64
                } else {
                    super::hostile_memory_key(g, unit)
                };
                let Some(record) = self.hostile_last_seen.get(&key) else {
                    continue;
                };
                current_keys.insert(key);
                let elapsed = g.turn.saturating_sub(record.when);
                if elapsed > HOSTILE_MEMORY_TURNS {
                    continue;
                }
                (record.pos, elapsed as i32)
            };
            consider_raider(&unit.kind, unit.owner, Some(unit.id), from, pad);
        }

        if has_memory {
            for (key, record) in &self.hostile_last_seen {
                if current_keys.contains(key) || !in_scope(record.owner) {
                    continue;
                }
                let elapsed = g.turn.saturating_sub(record.when);
                if elapsed > HOSTILE_MEMORY_TURNS {
                    continue;
                }
                consider_raider(&record.kind, record.owner, None, record.pos, elapsed as i32);
            }
        }
        nearest
    }

    /// A civilian on `pos` is safe from capture there: nothing can reach
    /// it, a Settler's durable guard shares the tile, or it is inside one of
    /// our cities. A live Builder cannot borrow an arbitrary stack as cover:
    /// that unit has no binding and may walk away later in the same turn.
    pub(super) fn civilian_safe_at(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        pos: Pos,
        reach: &BarbarianReach,
    ) -> bool {
        !reach.covers(g, pos) || self.civilian_guarded_at(g, pid, uid, pos)
    }

    /// Whether the Settler's bound guard really protects `pos` this turn.
    ///
    /// A body physically stacked with a civilian stops a capture only while
    /// it can survive the hostile phase.  The default `settler-guard-holds`
    /// policy already gives that fact one definition: a bound, healthy guard
    /// that is not outmatched.  Do not let the earlier civilian-reach pass
    /// accidentally credit the same wounded guard as an unconditional shield
    /// and skip the retreat that definition requires.
    fn bound_guard_protects_settler_at(
        &self,
        g: &Game,
        pid: usize,
        settler: u32,
        pos: Pos,
    ) -> bool {
        let water = g.map.get(pos).is_some_and(|tile| g.rules.is_water(tile));
        self.settler_guard_ids(settler)
            .into_iter()
            .flatten()
            .any(|guard| {
                let Some(unit) = g.units.get(&guard) else {
                    return false;
                };
                let sea = g.rules.units[unit.kind].domain.as_deref() == Some("sea");
                if unit.owner != pid
                    || unit.pos != pos
                    || g.rules.units[unit.kind].class != "military"
                    || g.rules.units[unit.kind].domain.as_deref() == Some("air")
                    || (sea && !water)
                {
                    return false;
                }
                !self.settler_guard_holds_on()
                    || (unit.hp >= STACKED_GUARD_MIN_HP
                        && !self.guard_outmatched_at(
                            g,
                            pid,
                            unit,
                            pos,
                            &self.battlefront_visibility(g, pid),
                        ))
            })
    }

    fn civilian_guarded_at(&self, g: &Game, pid: usize, uid: u32, pos: Pos) -> bool {
        if g.city_at(pos)
            .is_some_and(|city| g.cities[&city].owner == pid)
        {
            return true;
        }
        // A bystander is not protection. Only the shared plan can reserve
        // a Builder's guard against later military movement.
        if self.live_settler_capture_lessons
            && g.units.get(&uid).is_some_and(|unit| unit.kind == "builder")
        {
            return self.builder_support_protects(g, pid, uid, pos);
        }
        // The formationless live Settler repair deliberately binds the one
        // military unit whose turn is reserved to the Settler.  Under that
        // default policy, an arbitrary bystander is not a safe excuse to
        // suppress an emergency retreat, and neither is the bound guard once
        // it has dropped below the shared survival floor.
        if g.units.get(&uid).is_some_and(|unit| unit.kind == "settler")
            && self.settler_guard_holds_on()
        {
            return self.bound_guard_protects_settler_at(g, pid, uid, pos);
        }
        g.unit_ids_at(pos).iter().any(|other| {
            *other != uid
                && g.units.get(other).is_some_and(|unit| {
                    unit.owner == pid && g.rules.units[unit.kind].class == "military"
                })
        })
    }

    /// The tile a civilian is trying to reach: its site or job, else the
    /// nearest of our cities.
    fn civilian_goal(&self, g: &Game, pid: usize, uid: u32) -> Option<Pos> {
        let unit = &g.units[&uid];
        if unit.kind == "settler" {
            // A threat response must not flee an early Settler farther from
            // the capital just because its cached settlement site is remote.
            // The home corridor is the emergency goal once the unit has
            // already been pushed beyond it.
            if let Some(home) = self.early_settler_homeward_target(g, uid) {
                return Some(home);
            }
        }
        let planned = match unit.kind.as_str() {
            "settler" => self.settler_targets.get(&uid).copied(),
            "builder" => self.builder_targets.get(&uid).copied(),
            _ => None,
        };
        planned.or_else(|| {
            g.player_city_ids(pid)
                .into_iter()
                .map(|city| g.cities[&city].pos)
                .min_by_key(|pos| (g.wdist(*pos, unit.pos), *pos))
        })
    }

    /// Take an emergency civilian escape to a full-turn destination.  A
    /// Settler already uses `MoveTo` through `path_move`; a Builder normally
    /// uses one adjacent `Move`, which silently turns a two-hex safe escape
    /// into a one-hex stop still inside the capture envelope.  Its emergency
    /// order must therefore walk the proven full route too.
    fn civilian_escape_move(&self, g: &mut Game, pid: usize, uid: u32, to: Pos) -> bool {
        if g.units[&uid].kind == "builder" {
            self.base.path_walk_to(g, pid, uid, to)
        } else {
            self.base.path_move(g, pid, uid, to)
        }
    }

    /// Being in a city is not a shield if a visible army can take the city
    /// before this Settler moves again. Only leave for an observed, reachable
    /// land tile outside the current capture envelope.
    fn settler_escapes_falling_city(&self, g: &mut Game, pid: usize, uid: u32) -> bool {
        let unit = &g.units[&uid];
        if !self.live_settler_capture_lessons || unit.kind != "settler" || unit.moves_left <= 0.0 {
            return false;
        }
        let current = unit.pos;
        let Some(cid) = g.city_at(current) else {
            return false;
        };
        let city = &g.cities[&cid];
        if city.owner != pid || city.wall_hp > 0 || city.hp <= 0 || city.hp >= CITY_MAX_HP {
            return false;
        }
        let defense = g.city_strength(cid);
        let visible = self.battlefront_visibility(g, pid);
        let mut taker_at_the_gate = false;
        let mut pressure = 0.0;
        for hostile in g.units.values() {
            let owner = &g.players[hostile.owner];
            let spec = &g.rules.units[hostile.kind];
            if hostile.owner == pid
                || !owner.alive
                || owner.is_minor
                || owner.is_barbarian
                || owner.is_free_city
                || !g.is_at_war(pid, hostile.owner)
                || spec.class != "military"
                || spec.domain.as_deref() == Some("air")
                || g.is_embarked(hostile)
                || !g.sees(&visible, hostile.pos)
                || !g.unit_visible_to(hostile.id, pid)
            {
                continue;
            }
            let distance = g.wdist(current, hostile.pos);
            let melee = spec.is_melee_capable() && distance <= 1;
            let ranged = spec.has_ranged_attack() && distance <= spec.range;
            if !melee && !ranged {
                continue;
            }
            taker_at_the_gate |= melee;
            let melee_power = if melee {
                g.unit_strength(hostile, false)
            } else {
                0.0
            };
            let volley = if ranged {
                g.unit_ranged_attack_strength(hostile)
            } else {
                0.0
            };
            // As for founding for shelter, use an upper estimate for a
            // visible attack. A unit capable of either gets one blow, not two.
            pressure +=
                (1.2 * crate::game::expected_damage(melee_power.max(volley), defense)).min(100.0);
        }
        if !taker_at_the_gate || pressure < f64::from(city.hp) {
            return false;
        }

        let reach = self.barbarian_reach(g, pid, current, REACH_SCAN_RADIUS);
        let refuge = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|id| *id != cid && g.cities[id].hp > CITY_MAX_HP / 2)
            .map(|id| g.cities[&id].pos)
            .min_by_key(|pos| (g.wdist(current, *pos), *pos));
        let mut destinations: Vec<_> = g
            .reachable(uid)
            .into_iter()
            .filter(|pos| {
                *pos != current
                    && g.sees(&visible, *pos)
                    && g.map.get(*pos).is_some_and(|tile| !g.rules.is_water(tile))
                    && g.city_at(*pos).is_none_or(|id| {
                        g.cities[&id].owner == pid && g.cities[&id].hp > CITY_MAX_HP / 2
                    })
                    && !reach.covers(g, *pos)
                    && !self.scarred_ground(g, pid, *pos)
                    && g.path_to(uid, *pos).is_some()
            })
            .collect();
        destinations.sort_unstable_by_key_shared(|pos| {
            (
                g.city_at(*pos).is_none(),
                refuge.map_or(0, |home| g.wdist(*pos, home)),
                -reach.nearest(g, *pos),
                *pos,
            )
        });
        let name = city.name.clone();
        let hp = city.hp;
        for to in destinations {
            if self.civilian_escape_move(g, pid, uid, to) {
                think!(self.journal(), Expansion, Decision, "Settler leaves threatened {name}";
                       "the unshielded city has {hp} HP, a visible taker adjacent, and up to {pressure:.0} incoming damage; this reachable land escapes the capture envelope"; to);
                return true;
            }
        }
        false
    }

    /// Rule 1: a civilian standing inside the reach, unguarded, moves before
    /// anything else. `Some(moved)` when the rule decided the unit's turn;
    /// `None` when it stands safe (or on a site it can found right now).
    pub(super) fn civilian_flee_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        self.flee_or_finish_builder(g, pid, uid, None)
    }

    pub(super) fn flee_or_finish_builder(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        last_job: Option<super::GrandStrategy>,
    ) -> Option<bool> {
        if self.settler_escapes_falling_city(g, pid, uid) {
            return Some(true);
        }
        let current = g.units[&uid].pos;
        let kind = g.units[&uid].kind;
        // `builders-dodge-the-war-reach`: a Builder flees the reach it
        // answers; a Settler keeps the full reach.
        let reach = if kind == "builder" {
            self.builder_reach(g, pid, current, REACH_SCAN_RADIUS)
        } else {
            self.barbarian_reach(g, pid, current, REACH_SCAN_RADIUS)
        };
        if reach.is_empty() || self.civilian_safe_at(g, pid, uid, current, &reach) {
            return None;
        }
        // A settler on its own site founds: the city is protection, and it
        // is what the walk was for.
        if kind == "settler"
            && self.settler_targets.get(&uid) == Some(&current)
            && g.can_found_city(uid)
        {
            return None;
        }
        // Rule 3 before rule 1: a guard that can stand on this tile now makes
        // it safe without giving up the ground.
        if kind == "settler" && self.summon_guard_to(g, pid, uid, current) {
            return None;
        }
        if last_job.is_some_and(|strategy| self.finish_exposed_builder(g, pid, uid, strategy)) {
            return Some(true);
        }
        let goal = self.civilian_goal(g, pid, uid);
        if self.live_settler_capture_lessons {
            let fled = self.flee_under_lessons(g, pid, uid, &reach, goal);
            if fled {
                if kind == "settler" {
                    self.note_capture_retreat(g, uid);
                }
                return Some(true);
            }
            // `flee_under_lessons` deliberately refuses an equal-risk move.
            // Let the formationless settlement-safety fallback below try a
            // one-step risk-reducing retreat when the full-turn escape has no
            // strictly better destination; returning `Some(false)` here
            // would short-circuit that fallback and leave a visible hostile
            // Galley or Horseman free to take the Settler.
            if kind == "settler" {
                if let Some(home) = self.early_settler_homeward_target(g, uid) {
                    return Some(self.return_early_settler_home(g, pid, uid, home));
                }
                return None;
            }
            // A Builder that cannot find a better escape must not fall
            // through and spend a charge or march farther into the same
            // capture envelope. Holding is unfortunate, but it preserves the
            // unit for the next frame's new route or hostile state.
            return Some(false);
        }
        let here_covering = reach.raiders_covering(g, current);
        let here_nearest = reach.nearest(g, current);
        let mut options: Vec<(bool, usize, i32, i32, Pos)> = g
            .reachable(uid)
            .into_iter()
            // `reachable` contains full-turn destinations. `can_move` asks
            // whether a position is one immediate step away, so applying it
            // here silently drops the two-step safe escape this emergency
            // path exists to use. Re-check the exact route the `MoveTo`
            // order will follow instead.
            .filter(|pos| *pos != current && g.path_to(uid, *pos).is_some())
            .map(|pos| {
                let safe = self.civilian_safe_at(g, pid, uid, pos, &reach);
                let covering = reach.raiders_covering(g, pos);
                let progress = goal.map_or(0, |goal| g.wdist(pos, goal));
                (safe, covering, progress, -reach.nearest(g, pos), pos)
            })
            .collect();
        // Safe tiles first; among them the one nearest the goal, then the
        // farthest from any raider. Failing a safe tile, the fewest raiders
        // reaching it, then distance from them — and only when that beats
        // standing still.
        options.sort_by_shared(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| if a.0 { a.2.cmp(&b.2) } else { a.3.cmp(&b.3) })
                .then_with(|| a.3.cmp(&b.3))
                .then_with(|| a.4.cmp(&b.4))
        });
        for (safe, covering, _, neg_nearest, pos) in options {
            if !safe
                && (covering > here_covering
                    || (covering == here_covering && -neg_nearest <= here_nearest))
            {
                break;
            }
            if self.civilian_escape_move(g, pid, uid, pos) {
                think!(self.journal(), Expansion, Detail, "{} retreats from a hostile's reach", plain(&kind);
                       "{} raider(s) could take {current:?} next turn; {pos:?} is {}",
                       here_covering,
                       if safe { "out of reach" } else { "the least exposed tile it can reach" }; pos);
                return Some(true);
            }
        }
        think!(self.journal(), Expansion, Detail, "{} holds inside a barbarian's reach", plain(&kind);
               "{} raider(s) could take {current:?} and no reachable tile is better", here_covering; current);
        Some(false)
    }

    /// Rule 3: bring a healthy military unit from the matching movement layer
    /// that can reach `pos` this turn and survive there, then bind it to the
    /// settler. `true` when a guard now shares the tile.
    pub(super) fn summon_guard_to(
        &mut self,
        g: &mut Game,
        pid: usize,
        settler: u32,
        pos: Pos,
    ) -> bool {
        if self.bound_guard_protects_settler_at(g, pid, settler, pos) {
            return true;
        }
        let visible = self
            .settler_guard_holds_on()
            .then(|| self.battlefront_visibility(g, pid));
        let bound = self.all_reserved_civilian_guards();
        let water = g.map.get(pos).is_some_and(|tile| g.rules.is_water(tile));
        let mut candidates: Vec<(i32, i32, u32)> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                let unit = &g.units[uid];
                Self::guard_matches_escort_layer(g, unit, water)
                    && unit.hp >= STACKED_GUARD_MIN_HP
                    && unit.linked_to.is_none()
                    && (!bound.contains(uid) || self.guard_is_bound_to_settler(settler, *uid))
                    && (!self.settler_guard_holds_on()
                        || !self.guard_outmatched_at(
                            g,
                            pid,
                            unit,
                            pos,
                            visible.as_ref().expect("computed under the flag"),
                        ))
                    && (unit.pos == pos
                        || (unit.moves_left > 0.0 && g.reachable(*uid).contains(&pos)))
            })
            .map(|uid| {
                let unit = &g.units[&uid];
                let distance = g.wdist(unit.pos, pos);
                let strength = -(g.unit_strength(unit, false) as i32);
                // Every candidate reaches the tile this turn; under the live
                // lessons the strongest of them is the guard, not the nearest
                // — run civvis-20260829T022749Z bound a 15-strength archer
                // over a warrior and lost it, then the settler, to a
                // skirmisher.
                if self.live_settler_capture_lessons {
                    (strength, distance, uid)
                } else {
                    (distance, strength, uid)
                }
            })
            .collect();
        candidates.sort_unstable();
        for (_, _, guard) in candidates {
            // A routed order, not the adjacent step `path_move` issues: the
            // guard may be several tiles out. A guard that gets under way
            // but not all the way is bound too — its own step
            // (`stacked_guard_step`) finishes the walk.
            let before = g.units[&guard].pos;
            let arrived = before == pos
                || (g
                    .apply(
                        pid,
                        &Action::MoveTo {
                            unit: guard,
                            to: pos,
                        },
                    )
                    .is_ok()
                    && g.units[&guard].pos == pos);
            let under_way = arrived || g.units[&guard].pos != before;
            if arrived || under_way {
                self.bind_settler_guard(g, settler, guard);
                self.guard_wait.remove(&settler);
                if arrived && before != pos && self.live_settler_capture_lessons {
                    self.summoned_guard_turn.insert(settler, g.turn);
                }
                think!(self.journal(), Expansion, Detail, "A guard is called to the settler";
                       "sharing the tile blocks capture outright"; pos);
                return arrived;
            }
        }
        false
    }

    /// Release a settler's guard when nothing threatens the walk any more,
    /// so the army gets its unit back.
    pub(super) fn release_guard_if_quiet(
        &mut self,
        g: &Game,
        pid: usize,
        settler: u32,
        reach: &BarbarianReach,
    ) {
        if self
            .settler_guard_ids(settler)
            .into_iter()
            .flatten()
            .next()
            .is_none()
        {
            return;
        }
        let pos = g.units[&settler].pos;
        let quiet = reach.nearest(g, pos) > SETTLER_ESCORT_THREAT_RADIUS
            && self
                .barbarian_reach(g, pid, pos, SETTLER_ESCORT_THREAT_RADIUS)
                .is_empty()
            // A known camp is a raider that has not stepped out of the fog
            // yet; see `live_settler_capture_lessons`.
            && !(self.live_settler_capture_lessons
                && g
                    .barb_camps
                    .keys()
                    .any(|camp| g.wdist(*camp, pos) <= SETTLER_ESCORT_THREAT_RADIUS))
            // Nor is the ground that took a settler quiet because nothing is
            // visible on it today: run civvis-20260829T022749Z released the
            // guard at t103 on the tile of the t78 capture and lost the next
            // settler at t104.
            && !self.scarred_ground(g, pid, pos);
        let long_expedition = self
            .settler_targets
            .get(&settler)
            .is_some_and(|target| self.long_settler_escort_active(settler, *target));
        if quiet && !long_expedition {
            self.clear_settler_guard_bindings(settler);
        }
    }

    /// The stacked guard follows the settler onto `to` when it still has
    /// the movement and can survive there; a settler never leaves a viable
    /// guard behind on purpose.  An outmatched escort is deliberately left
    /// behind so it cannot turn a safe retreat into the same exposed stack.
    fn pull_guard_along(&mut self, g: &mut Game, pid: usize, settler: u32, from: Pos, to: Pos) {
        let visible = self
            .settler_guard_holds_on()
            .then(|| self.battlefront_visibility(g, pid));
        let target_is_water = g.map.get(to).is_some_and(|tile| g.rules.is_water(tile));
        for guard in self.settler_guard_ids(settler).into_iter().flatten() {
            let can_follow = g.units.get(&guard).is_some_and(|unit| {
                unit.owner == pid
                    && unit.pos == from
                    && unit.moves_left > 0.0
                    && g.rules.units[unit.kind].domain.as_deref() != Some("air")
                    // A naval guard ends its duty at landfall; the embarked
                    // land guard is the layer that can stand beside the new
                    // city through the hostile phase.
                    && (g.rules.units[unit.kind].domain.as_deref() != Some("sea")
                        || target_is_water)
                    && (!self.settler_guard_holds_on()
                        || !self.guard_outmatched_at(
                            g,
                            pid,
                            unit,
                            to,
                            visible.as_ref().expect("computed under the flag"),
                        ))
            });
            if can_follow && g.reachable(guard).contains(&to) {
                self.base.path_move(g, pid, guard, to);
            }
        }
    }

    /// Could the bound guard, stacked on `from`, stand on `to` with the
    /// settler after this step?
    pub(super) fn guard_can_follow(
        &self,
        g: &Game,
        pid: usize,
        settler: u32,
        from: Pos,
        to: Pos,
    ) -> bool {
        let visible = self
            .settler_guard_holds_on()
            .then(|| self.battlefront_visibility(g, pid));
        let target_is_water = g.map.get(to).is_some_and(|tile| g.rules.is_water(tile));
        self.settler_guard_ids(settler)
            .into_iter()
            .flatten()
            .any(|guard| {
                g.units.get(&guard).is_some_and(|unit| {
                    unit.owner == pid
                        && unit.pos == from
                        && unit.moves_left > 0.0
                        && g.rules.units[unit.kind].domain.as_deref() != Some("air")
                        && (g.rules.units[unit.kind].domain.as_deref() != Some("sea")
                            || target_is_water)
                        && g.reachable(guard).contains(&to)
                        && (!self.settler_guard_holds_on()
                            || !self.guard_outmatched_at(
                                g,
                                pid,
                                unit,
                                to,
                                visible.as_ref().expect("computed under the flag"),
                            ))
                })
            })
    }

    /// The live bridge must not let a long expedition advance through open
    /// water with only its embarked land guard. A land body cannot intercept
    /// a naval capture: the Caravel that took settler 2162704 on
    /// civvis-20260901T230916Z was hidden on the previous frame, crossed the
    /// fog in the hostile phase, killed the embarked Archer, and captured the
    /// Settler on the same water tile. Requiring the already-bound naval
    /// layer on water-to-water steps preserves the ordinary first embark and
    /// landfall behavior, while making the middle of a committed live
    /// crossing survivable against a threat the fog cannot reveal in time.
    /// Whether a visible ship of a barbarian or of a major at war with `pid`
    /// stands within `radius` of `pos`. The live board holds only what the
    /// seat has seen.
    pub(super) fn hostile_ship_near(g: &Game, pid: usize, pos: Pos, radius: i32) -> bool {
        g.units.values().any(|unit| {
            unit.owner != pid
                && g.rules.units[unit.kind].domain.as_deref() == Some("sea")
                && (g.players[unit.owner].is_barbarian || g.is_at_war(pid, unit.owner))
                && g.wdist(unit.pos, pos) <= radius
        })
    }

    fn live_water_step_needs_naval_guard(
        &self,
        g: &Game,
        pid: usize,
        settler: u32,
        current: Pos,
        next: Pos,
        target: Pos,
    ) -> bool {
        if !self.live_settler_capture_lessons
            || !self.long_settler_escort_active(settler, target)
            || !g
                .map
                .get(current)
                .is_some_and(|tile| g.rules.is_water(tile))
            || !g.map.get(next).is_some_and(|tile| g.rules.is_water(tile))
        {
            return false;
        }
        let visible = self
            .settler_guard_holds_on()
            .then(|| self.battlefront_visibility(g, pid));
        let Some(guard) = self.settler_sea_guards.get(&settler).copied() else {
            return true;
        };
        !self.escort_guard_can_hold(g, pid, guard, current, true, visible.as_ref())
            || !g.reachable(guard).contains(&next)
    }

    /// The ordinary safe-step scorer remains authoritative for route choice.
    /// This wrapper makes its successful move atomic with every currently
    /// stackable guard's follow order, including the quiet portion of a long
    /// expedition where the barbarian reach is empty.
    fn settler_step_toward_safe_with_guards(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        target: Pos,
    ) -> bool {
        let current = g.units[&uid].pos;
        let moved = self.settler_step_toward_safe(g, pid, uid, target);
        if moved {
            let now = g.units[&uid].pos;
            if now != current {
                self.pull_guard_along(g, pid, uid, current, now);
            }
        }
        moved
    }

    /// Rule 2 for a Settler's march: the route step is refused inside the
    /// reach unless a guard walks in with it or the site is founded this
    /// turn; a safe neighbour that still makes progress is taken instead;
    /// otherwise the settler holds on safe ground. Returns whether it moved.
    pub(super) fn settler_step_out_of_reach(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        target: Pos,
    ) -> bool {
        let current = g.units[&uid].pos;
        let reach = self.barbarian_reach(g, pid, current, REACH_SCAN_RADIUS);
        self.settler_step_with_reach(g, pid, uid, target, reach)
    }

    /// The early founding walk can already have projected the same reach.
    pub(super) fn settler_step_with_reach(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        target: Pos,
        reach: BarbarianReach,
    ) -> bool {
        let current = g.units[&uid].pos;
        self.release_guard_if_quiet(g, pid, uid, &reach);
        if reach.is_empty() && !self.live_settler_capture_lessons {
            return self.settler_step_toward_safe_with_guards(g, pid, uid, target);
        }
        let Some(waypoint) = self.settler_refusal_waypoint(g, uid, target) else {
            return false;
        };
        let Some(next) = g
            .route_step(uid, waypoint, 0)
            .filter(|next| g.can_move(uid, *next))
        else {
            return self.settler_step_toward_safe_with_guards(g, pid, uid, target);
        };
        if self.live_water_step_needs_naval_guard(g, pid, uid, current, next, target) {
            let turn = g.turn;
            self.naval_escort_waits
                .retain(|_, (last, _)| last.saturating_add(1) >= turn);
            let waited = {
                let entry = self.naval_escort_waits.entry(current).or_insert((turn, 0));
                if entry.0 != turn || entry.1 == 0 {
                    entry.0 = turn;
                    entry.1 = entry.1.saturating_add(1);
                }
                entry.1
            };
            let quiet = !Self::hostile_ship_near(g, pid, current, super::NAVAL_THREAT_RADIUS);
            // `naval-crossing-keeps-going`: a voyage already crossing alone
            // steps on while the sea stays quiet. See `advanced/naval_crossing.rs`.
            let underway = quiet && self.naval_crossing_underway(g, uid);
            let crosses = underway
                || (self.naval_escort_patience && waited > super::NAVAL_ESCORT_PATIENCE && quiet);
            if !crosses {
                think!(self.journal(), Expansion, Detail, "Settler holds for a naval escort";
                       "an embarked long expedition cannot advance from {current:?} to {next:?} \
                        without a bound naval guard that can follow the water leg"; current);
                return false;
            }
            if !underway {
                think!(self.journal(), Expansion, Detail, "Settler crosses without its naval escort";
                       "{} turns held on the water and no hostile ship is visible within {} tiles; \
                        every turn afloat is the exposure the escort exists to cut",
                       waited - 1, super::NAVAL_THREAT_RADIUS; current);
            }
            self.naval_escort_waits.remove(&current);
            self.note_naval_crossing(g, uid);
        }
        // See `live_settler_capture_lessons`: the ground that took a settler
        // is entered only stacked, whether or not a raider is visible on it
        // today — the raiders that took the last one walked out of the fog.
        let scarred_next = self.scarred_ground(g, pid, next);
        if reach.is_empty() && !scarred_next {
            return self.settler_step_toward_safe_with_guards(g, pid, uid, target);
        }
        let founds_on_arrival =
            next == target && g.units[&uid].moves_left - g.step_cost_for(uid, current, next) > 1e-9;
        use super::settler_route_recovery::RaiderLeg;
        match self.settler_raider_detour(g, pid, uid, next, target, &reach) {
            RaiderLeg::Around { step, .. } if self.base.path_move(g, pid, uid, step) => {
                self.pull_guard_along(g, pid, uid, current, step);
                think!(self.journal(), Expansion, Detail, "Settler routes around a visible raider";
                       "the host can hold {next:?} even with a guard. {step:?} still leads to {target:?}"; step);
                return true;
            }
            // The same-turn trail or the risk check can still refuse the
            // detour. On safe ground that is a hold. An exposed Settler
            // retains the usual emergency options below.
            RaiderLeg::Stop
            | RaiderLeg::Around {
                safe_here: true, ..
            } => {
                think!(self.journal(), Expansion, Detail, "Settler ends its move outside a visible raider's reach";
                       "the host can hold {next:?} and the pair has no clear detour from {current:?}"; current);
                return false;
            }
            _ => {}
        }
        let next_safe = (self.civilian_safe_at(g, pid, uid, next, &reach) && !scarred_next)
            || self.guard_can_follow(g, pid, uid, current, next)
            || founds_on_arrival;
        if next_safe {
            return self.settler_step_toward_safe_with_guards(g, pid, uid, target);
        }
        // The route enters the reach alone: bring a guard onto this tile and
        // walk in together, else sidestep, else hold.
        if self.summon_guard_to(g, pid, uid, current) {
            // See `live_settler_capture_lessons`: the guard that just spent
            // its move reaching this tile is not ordered again this turn. The
            // mirror still credits it the movement to follow, but the host
            // lands one order per unit per frame — run civvis-20260829T040648Z
            // t43: archer called onto (23,27), settler marched on to (24,28)
            // in the same turn, the follow never landed, taken that night.
            if self.live_settler_capture_lessons
                && self.summoned_guard_turn.get(&uid) == Some(&g.turn)
                && !self.settler_marches_alone(g, pid, uid, 0)
            {
                think!(self.journal(), Expansion, Detail, "Settler waits with the guard it just called";
                       "the guard spent its move reaching this tile; the pair marches next turn"; current);
                return false;
            }
            if self.guard_can_follow(g, pid, uid, current, next) {
                return self.settler_step_toward_safe_with_guards(g, pid, uid, target);
            }
        }
        let current_distance = g.wdist(current, target);
        let mut sidesteps: Vec<(i32, i32, Pos)> = g
            .nbrs(current)
            .into_iter()
            .filter(|pos| {
                *pos != next
                    && g.map.get(*pos).is_some()
                    && g.can_move(uid, *pos)
                    && self.civilian_safe_at(g, pid, uid, *pos, &reach)
                    && !self.scarred_ground(g, pid, *pos)
            })
            .map(|pos| {
                (
                    g.wdist(pos, target) - current_distance,
                    -reach.nearest(g, pos),
                    pos,
                )
            })
            .filter(|(regress, _, _)| *regress <= 0)
            .collect();
        sidesteps.sort_unstable();
        for (_, _, pos) in sidesteps {
            if self.base.path_move(g, pid, uid, pos) {
                think!(self.journal(), Expansion, Detail, "Settler sidesteps a barbarian's reach";
                       "{next:?} could be taken next turn; {pos:?} keeps out of it"; pos);
                return true;
            }
        }
        if reach.is_empty() {
            think!(self.journal(), Expansion, Detail, "Settler will not cross the ground that took a settler alone";
                   "{next:?} is within three tiles of a capture; it waits for a guard to walk in with it"; current);
            return false;
        }
        think!(self.journal(), Expansion, Detail, "Settler waits outside a barbarian's reach";
               "{next:?} could be taken next turn and no safe step makes progress"; current);
        false
    }

    /// Rule 2 for a Builder: the route step is refused inside the reach; a
    /// safe neighbour that still makes progress is taken; else it holds.
    pub(super) fn builder_step_out_of_reach(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        target: Pos,
    ) -> bool {
        self.builder_step_out_of_reach_with_routed(g, pid, uid, target, None)
    }

    pub(super) fn builder_step_out_of_reach_with_routed(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        target: Pos,
        precomputed_routed: Option<Option<Pos>>,
    ) -> bool {
        let current = g.units[&uid].pos;
        let reach = self.builder_reach(g, pid, current, REACH_SCAN_RADIUS);
        if reach.is_empty() {
            return self.builder_step_toward_barbarian_safe_with_routed(
                g,
                pid,
                uid,
                target,
                precomputed_routed,
            );
        }
        let routed = precomputed_routed.unwrap_or_else(|| g.route_step(uid, target, 0));
        let Some(next) = routed.filter(|next| g.can_move(uid, *next)) else {
            think!(self.journal(), Expansion, Detail, "Builder waits outside a barbarian's reach";
                   "no legal route reaches its job while a raider is nearby"; current);
            return false;
        };
        if self.civilian_safe_at(g, pid, uid, next, &reach) {
            // `builder_step_toward_barbarian_safe` delegates a safe route
            // step to the generic greedy mover. That mover may choose a
            // different, nearer hex without rechecking this exact reach, so
            // issue the validated route step itself.
            return self.base.path_move(g, pid, uid, next);
        }
        let current_distance = g.wdist(current, target);
        let mut sidesteps: Vec<(i32, i32, Pos)> = g
            .nbrs(current)
            .into_iter()
            .filter(|pos| {
                *pos != next
                    && g.map.get(*pos).is_some()
                    && g.can_move(uid, *pos)
                    && self.civilian_safe_at(g, pid, uid, *pos, &reach)
            })
            .map(|pos| {
                (
                    g.wdist(pos, target) - current_distance,
                    -reach.nearest(g, pos),
                    pos,
                )
            })
            .filter(|(regress, _, _)| *regress < 0)
            .collect();
        sidesteps.sort_unstable();
        for (_, _, pos) in sidesteps {
            if self.base.path_move(g, pid, uid, pos) {
                return true;
            }
        }
        think!(self.journal(), Expansion, Detail, "Builder waits outside a barbarian's reach";
               "{next:?} could be taken next turn"; current);
        false
    }

    /// Job filter for the Builder's sweep: a job tile a raider could stand
    /// on next turn is not a job today.
    pub(super) fn builder_job_out_of_reach(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        pos: Pos,
        reach: &BarbarianReach,
    ) -> bool {
        self.civilian_safe_at(g, pid, uid, pos, reach)
    }

    /// One military unit from the matching movement layer on `pos` that a
    /// settler could bind as its guard by standing with it: healthy, unlinked, not another
    /// settler's guard. Under the live survival bar, an escort the first
    /// visible hostile would break is not a shield at all: the hostile phase
    /// can kill that body and capture the civilian in the same turn. Keep the
    /// old "any healthy stack is better than a bare civilian" answer for the
    /// native/evaluator controllers, but make the live binding agree with
    /// `bound_guard_protects_settler_at` and `settlement_tile_risk`.
    /// Ground within `SETTLER_CAPTURE_SCAR_RADIUS` of a settler's capture,
    /// still under its retirement, and not one of our own cities. Under
    /// `live_settler_capture_lessons` only (the scar map is empty otherwise).
    pub(super) fn scarred_ground(&self, g: &Game, pid: usize, pos: Pos) -> bool {
        self.live_settler_capture_lessons
            && self.settler_capture_scars.contains_key(&pos)
            && !g
                .city_at(pos)
                .is_some_and(|city| g.cities[&city].owner == pid)
    }

    fn bindable_guard_at(&self, g: &Game, pid: usize, settler: u32, pos: Pos) -> Option<u32> {
        let bound = self.all_reserved_civilian_guards();
        let water = g.map.get(pos).is_some_and(|tile| g.rules.is_water(tile));
        let visible = self
            .settler_guard_holds_on()
            .then(|| self.battlefront_visibility(g, pid));
        g.unit_ids_at(pos)
            .iter()
            .copied()
            .filter(|uid| {
                let unit = &g.units[uid];
                unit.owner == pid
                    && Self::guard_matches_escort_layer(g, unit, water)
                    && unit.hp >= STACKED_GUARD_MIN_HP
                    && unit.linked_to.is_none()
                    && (!bound.contains(uid) || self.guard_is_bound_to_settler(settler, *uid))
                    && (!self.settler_guard_holds_on()
                        || !self.guard_outmatched_at(
                            g,
                            pid,
                            unit,
                            pos,
                            visible.as_ref().expect("computed under the flag"),
                        ))
            })
            .max_by_key(|uid| (g.unit_strength(&g.units[uid], false) as i32, *uid))
    }

    /// Keep the existing live target-retirement contract when the capture
    /// lessons take the escape branch before the formationless settlement
    /// safety pass. A hostile reach escape spends the same approach attempt
    /// as the older one-step retreat, even when the full-turn escape happens
    /// to make progress toward the target.
    fn note_capture_retreat(&mut self, g: &Game, uid: u32) {
        let Some(target) = self.settler_targets.get(&uid).copied() else {
            return;
        };
        let count = match self.settler_retreats.get(&uid) {
            Some((committed, count)) if *committed == target => count + 1,
            _ => 1,
        };
        self.settler_retreats.insert(uid, (target, count));
        if count < SETTLER_RETREAT_LIMIT {
            return;
        }
        think!(self.journal(), Expansion, Detail, "Settler gives up on {target:?}";
               "retreated {count} times while walking there; the approach is not clearing, so the \
                site is retired for {SETTLER_DEAD_SITE_AVOID_TURNS} standard turns"; target);
        self.settler_dead_sites.entry(uid).or_default().insert(
            target,
            g.turn + g.standard_duration(SETTLER_DEAD_SITE_AVOID_TURNS),
        );
        self.settler_targets.remove(&uid);
        self.settler_stalls.remove(&uid);
        self.settler_blocked_turns.remove(&uid);
        self.settler_retreats.remove(&uid);
    }

    /// Rule 1 under `live_settler_capture_lessons`, for a civilian standing
    /// inside the reach with nothing protecting its tile. Options rank: out
    /// of reach (nearest the goal), then a tile holding a bindable friendly
    /// unit, then the tile farthest from the nearest raider with the fewest
    /// raiders covering it. Standing still competes as one more option and
    /// loses to any of those that is better than here — so a settler beside
    /// a raider never holds while a farther tile or a friendly stack exists.
    /// Returns whether the unit moved.
    fn flee_under_lessons(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        reach: &BarbarianReach,
        goal: Option<Pos>,
    ) -> bool {
        let current = g.units[&uid].pos;
        let kind = g.units[&uid].kind;
        let here_covering = reach.raiders_covering(g, current);
        let here_nearest = reach.nearest(g, current);
        if kind == "settler" {
            if let Some(guard) = self.bindable_guard_at(g, pid, uid, current) {
                // Someone is already standing here: bind it and stay.
                self.bind_settler_guard(g, uid, guard);
                self.guard_wait.remove(&uid);
                think!(self.journal(), Expansion, Detail, "A guard is called to the settler";
                       "it already shares the tile; bound, its own turn keeps it here"; current);
                return false;
            }
        }
        let mut options: Vec<(bool, bool, i32, usize, i32, Pos)> = g
            .reachable(uid)
            .into_iter()
            .filter(|pos| *pos != current && g.path_to(uid, *pos).is_some())
            .map(|pos| {
                let safe = self.civilian_safe_at(g, pid, uid, pos, reach);
                let stacked = !safe
                    && kind == "settler"
                    && self.bindable_guard_at(g, pid, uid, pos).is_some();
                (
                    safe,
                    stacked,
                    reach.nearest(g, pos),
                    reach.raiders_covering(g, pos),
                    goal.map_or(0, |goal| g.wdist(pos, goal)),
                    pos,
                )
            })
            .collect();
        options.sort_by_shared(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| if a.0 { a.4.cmp(&b.4) } else { b.2.cmp(&a.2) })
                .then_with(|| a.3.cmp(&b.3))
                .then_with(|| b.2.cmp(&a.2))
                .then_with(|| a.4.cmp(&b.4))
                .then_with(|| a.5.cmp(&b.5))
        });
        for (safe, stacked, nearest, covering, _, pos) in options {
            let better = safe
                || stacked
                || nearest > here_nearest
                || (nearest == here_nearest && covering < here_covering);
            if !better {
                break;
            }
            if self.civilian_escape_move(g, pid, uid, pos) {
                let now = g.units[&uid].pos;
                if kind == "settler" {
                    if let Some(guard) = self.bindable_guard_at(g, pid, uid, now) {
                        self.bind_settler_guard(g, uid, guard);
                        self.guard_wait.remove(&uid);
                    } else if now != current {
                        self.pull_guard_along(g, pid, uid, current, now);
                    }
                }
                let noun = if kind == "settler" {
                    "Settler"
                } else {
                    "Builder"
                };
                think!(self.journal(), Expansion, Detail, "{noun} retreats from a hostile's reach";
                       "{} raider(s) could take {current:?} next turn; {pos:?} is {}",
                       here_covering,
                       if safe {
                           "out of reach"
                       } else if stacked {
                           "a tile one of our units already holds — a stack the raider must first break"
                       } else {
                           "the least exposed tile it can reach"
                       }; pos);
                return true;
            }
        }
        think!(self.journal(), Expansion, Detail, "{} holds inside a barbarian's reach", plain(&kind);
               "{} raider(s) could take {current:?} and no reachable tile is better", here_covering; current);
        false
    }

    /// A settler that left the board since the last turn either founded a
    /// city where it stood or was taken. The first leaves one of our cities
    /// within two tiles of its last position; the second retires every site
    /// within `SETTLER_CAPTURE_SCAR_RADIUS` of that ground for EVERY settler
    /// for `SETTLER_DEAD_SITE_AVOID_TURNS` standard turns. Under
    /// `live_settler_capture_lessons` only; expired scars are dropped here.
    pub(super) fn resolve_vanished_settlers(&mut self, g: &Game, pid: usize) {
        if !self.live_settler_capture_lessons {
            return;
        }
        self.settler_capture_scars
            .retain(|_, until| *until > g.turn);
        // A native board keeps its unit ids, so a settler missing from it —
        // or carried by someone else now — vanished without any remap.
        let gone: Vec<u32> = self
            .settler_last_seen
            .keys()
            .copied()
            .filter(|uid| g.units.get(uid).is_none_or(|unit| unit.owner != pid))
            .collect();
        for uid in gone {
            if let Some(pos) = self.settler_last_seen.remove(&uid) {
                self.settler_vanished.push(pos);
            }
        }
        // `capture-scar-reads-the-new-city`: only a city new since the last
        // resolve is the founding; one that already stood there is where the
        // Settler was taken. With no record yet, any city answers as before.
        let ours: BTreeSet<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|city| g.cities[&city].pos)
            .collect();
        let known = if self.capture_scar_reads_the_new_city {
            self.capture_scar_city_sites.replace(ours.clone())
        } else {
            None
        };
        for pos in std::mem::take(&mut self.settler_vanished) {
            let beside: Vec<Pos> = ours
                .iter()
                .copied()
                .filter(|at| g.wdist(*at, pos) <= 2)
                .collect();
            let founded = beside
                .iter()
                .any(|at| known.as_ref().is_none_or(|known| !known.contains(at)));
            if founded {
                continue;
            }
            if let Some(standing) = beside.first() {
                think!(self.journal(), Expansion, Detail,
                       "A settler vanished beside a standing city at {standing:?}";
                       "capture-scar-reads-the-new-city: the city stood there before the \
                        settler left the board, so it was taken, not spent"; pos);
            }
            // `capture-scar-deepens-on-the-ground`: ground that took a Settler
            // before is retired longer; 1 off the gene and on new ground.
            let multiplier = self.capture_scar_multiplier(g, pos);
            let avoid = SETTLER_DEAD_SITE_AVOID_TURNS * multiplier;
            self.remember_capture_ground(pos);
            let until = g.turn + g.standard_duration(avoid);
            for tile in g.wdisk(pos, SETTLER_CAPTURE_SCAR_RADIUS) {
                let entry = self.settler_capture_scars.entry(tile).or_insert(until);
                *entry = (*entry).max(until);
            }
            if multiplier > 1 {
                think!(self.journal(), Expansion, Decision, "A settler was lost again at {pos:?}";
                       "capture-scar-deepens-on-the-ground: this ground has taken settlers before, \
                        so every site within {SETTLER_CAPTURE_SCAR_RADIUS} tiles is retired for \
                        {avoid} standard turns ({multiplier} times the first scar)"; pos);
            } else {
                think!(self.journal(), Expansion, Decision, "A settler was lost at {pos:?}";
                       "every site within {SETTLER_CAPTURE_SCAR_RADIUS} tiles is retired for \
                        {SETTLER_DEAD_SITE_AVOID_TURNS} standard turns for every settler — the ground \
                        that took one settler takes the next"; pos);
            }
        }
    }
}

#[cfg(test)]
#[path = "civilian_safety/tests.rs"]
mod tests;
