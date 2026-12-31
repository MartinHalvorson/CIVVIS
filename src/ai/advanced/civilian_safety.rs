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
use std::collections::BTreeSet;
use std::sync::Arc;

const RAIDER_U_MILITARY: u8 = 1;
const RAIDER_U_AIR: u8 = 2;
const RAIDER_U_SEA: u8 = 4;
const RAIDER_U_RECON: u8 = 8;
const RAIDER_U_NAVAL_RAIDER: u8 = 16;
const RAIDER_U_NAVAL_MELEE: u8 = 32;

#[derive(Clone, Copy, Default)]
struct RaiderUnitEntry {
    flags: u8,
    moves: f64,
}

struct RaiderUnitMetaTable {
    entries: Vec<RaiderUnitEntry>,
}

impl RaiderUnitMetaTable {
    fn build(rules: &crate::rules::Rules) -> Self {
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
            } else if spec.promotion_class == "naval_raider" {
                flags |= RAIDER_U_NAVAL_RAIDER;
            } else if spec.promotion_class == "naval_melee" {
                flags |= RAIDER_U_NAVAL_MELEE;
            }
            entries[name.id() as usize] = RaiderUnitEntry {
                flags,
                moves: spec.moves,
            };
        }
        Self { entries }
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
            } else if spec.promotion_class == "naval_raider" {
                flags |= RAIDER_U_NAVAL_RAIDER;
            } else if spec.promotion_class == "naval_melee" {
                flags |= RAIDER_U_NAVAL_MELEE;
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

#[inline]
fn with_raider_unit_meta<R>(
    rules: &crate::rules::Rules,
    f: impl FnOnce(&RaiderUnitMetaTable) -> R,
) -> R {
    let table = rules
        .raider_unit_meta_table
        .get_or_init(|| RaiderUnitMetaTable::build(rules));
    f(table)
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
    /// Geometric disk on a globe, or on a flat map with canonical origin:
    /// exact equivalent of `g.wdisk(pos, radius)` filtered by `is_water == sea`.
    Projected { radius: i32 },
}

/// One known raider and the tiles it could end its next move on.
struct Raider {
    pos: Pos,
    sea: bool,
    /// Under Civ VI Gathering Storm rules, only naval raiders (and Norway's
    /// Thunderbolt naval melee) can Coastal Raid an adjacent coastal land tile.
    can_raid_land: bool,
    /// Guarded on `self.victory_planning` so `AdvancedAi::legacy()` preserves
    /// its historical coastal-coverage rule bit-for-bit.
    exact_naval_raid_rules: bool,
    newly_hidden: bool,
    reach: RaiderReach,
    /// Optional geometric land-only capture floor on a globe, or on a flat
    /// map with canonical origin: exact equivalent of unioning
    /// `g.wdisk(pos, radius)` filtered by `!is_water`.
    land_floor_radius: Option<i32>,
    /// For a land soldier out of sight, under a Builder's war reach: its
    /// movement and the ground we see now. It stands on none of that ground,
    /// so it takes only a tile with unseen ground inside its movement.
    unseen: Option<(i32, Arc<crate::world::TileBits>)>,
}

impl Raider {
    /// Whether some tile it could be standing on is close enough to `pos`.
    fn could_come_from_the_fog(&self, g: &Game, pos: Pos) -> bool {
        self.unseen.as_ref().is_none_or(|(moves, seen)| {
            g.wdisk(pos, *moves)
                .into_iter()
                .any(|from| g.map.get(from).is_some() && !g.sees(seen, from))
        })
    }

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
                g.wdist_capped(self.pos, pos, *radius) <= *radius
                    && g.map
                        .get(pos)
                        .is_some_and(|tile| tables.is_water(tile) == self.sea)
            }
        };
        if in_base {
            return true;
        }
        self.land_floor_radius.is_some_and(|radius| {
            g.wdist_capped(self.pos, pos, radius) <= radius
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
            return (raider.pos == pos || raider.reaches(g, pos))
                && raider.could_come_from_the_fog(g, pos);
        }
        let tables = g.movement_tables();
        if raider.exact_naval_raid_rules {
            let is_water = g.map.get(pos).is_some_and(|tile| tables.is_water(tile));
            if is_water {
                return raider.pos == pos || raider.reaches(g, pos);
            }
            if !raider.can_raid_land {
                return false;
            }
        }
        if let Some(idx) = g.map.tiles.index_of(pos) {
            let tiles = g.map.tiles.values().as_slice();
            g.map.neighbor_indices(idx).as_slice().iter().any(|&nb| {
                let tile = &tiles[nb as usize];
                tables.is_water(tile)
                    && ((raider.exact_naval_raid_rules && raider.pos == tile.pos)
                        || raider.reaches(g, tile.pos))
            })
        } else {
            g.nbrs(pos).into_iter().any(|neighbour| {
                g.map
                    .get(neighbour)
                    .is_some_and(|tile| tables.is_water(tile))
                    && ((raider.exact_naval_raid_rules && raider.pos == neighbour)
                        || raider.reaches(g, neighbour))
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
    /// The exact one-turn reach constraint is an opt-in on native boards,
    /// but the live bridge always carries the capture lessons.  Keeping that
    /// distinction here lets the host protect both civilian kinds without
    /// changing a screened native genome.
    #[cfg(test)]
    pub(super) fn civilian_reach_safety_on(&self) -> bool {
        self.live_settler_capture_lessons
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
        (self.live_settler_capture_lessons && !self.builders_work_through_raiders)
            || self.builders_dodge_the_war_reach
    }

    /// Large multiplayer No-Barbarians game (6+ major players on a standard+
    /// map with `GAME_NO_BARBARIANS`, strictly public lobby settings). Keeps
    /// small 1-3 player test fixtures that omit barbarians for test setup
    /// isolated under their existing opt-in contracts.
    ///
    /// Each rule that asks is on by itself there and has no gene, so nothing
    /// else can price one: `gene_screen --auto-arms-off` can.
    #[track_caller]
    pub(super) fn large_no_barbarians_planning_game(&self, g: &Game) -> bool {
        self.plays_planning_rules()
            && g.barb_pid.is_none()
            && g.map.width >= 74
            && g.players.iter().filter(|p| p.is_major()).count() >= 6
            && !self.auto_arm_is_off(std::panic::Location::caller().file())
    }

    /// `gene_screen --auto-arms-off PERMILLE`: this seat leaves off `permille`
    /// in a thousand of the rules [`Self::large_no_barbarians_planning_game`]
    /// arms, a rule being the source file that asks. Which ones follows from
    /// `key` and the file's name alone, so a reader can work it out again.
    pub fn set_auto_arms_off(&mut self, key: u64, permille: u32) {
        self.auto_arms_off = Some((key, permille));
    }

    /// Whether this seat leaves off the rules of `file`: FNV-1a of its path
    /// below `advanced/`, mixed with the seat's key.
    fn auto_arm_is_off(&self, file: &str) -> bool {
        let Some((key, permille)) = self.auto_arms_off else {
            return false;
        };
        let name = file.rsplit("advanced/").next().unwrap_or(file);
        let named = name.bytes().fold(0xCBF2_9CE4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01B3)
        });
        let mut mixed = named ^ key;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (mixed ^ (mixed >> 31)) % 1000 < u64::from(permille)
    }

    /// Board-aware Builder reach safety: adds wartime major-army capture dodge
    /// for planning seats on large No-Barbarians boards, where no barbarian
    /// raiders exist and wartime enemy armies are the sole capture threat.
    /// Preserves the zero-arg opt-in contract unchanged.
    pub(super) fn builder_reach_safety_on_for(&self, g: &Game) -> bool {
        self.builder_reach_safety_on() || self.large_no_barbarians_planning_game(g)
    }

    /// `builders-dodge-the-war-reach`: the Builder's reach leaves the
    /// barbarians out. True only where the gene alone switched the Builder's
    /// reach safety on; under `civilian-out-of-reach` or the live lessons
    /// without `builders-work-through-raiders` the Builder keeps the full
    /// reach. See `advanced/builders_dodge_the_war_reach.rs`.
    pub(super) fn builder_reach_is_war_only(&self) -> bool {
        self.builders_dodge_the_war_reach
            && !(self.live_settler_capture_lessons && !self.builders_work_through_raiders)
    }

    pub(super) fn builder_reach_is_war_only_for(&self, g: &Game) -> bool {
        self.builder_reach_is_war_only()
            || (self.large_no_barbarians_planning_game(g)
                && !(self.live_settler_capture_lessons && !self.builders_work_through_raiders))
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
            self.builder_reach_is_war_only_for(g),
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
        let current_frame_includes_all_hostiles = self.live_settler_capture_lessons;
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
        let ruler = g.map.ruler(around);
        let tables = g.movement_tables();
        // On these maps a disk is every tile within its radius, so a distance
        // answers what the listed tiles would. A globe's disk and distances
        // read the same rings.
        let can_use_geometric_base = g.map.sphere().is_some()
            || matches!(
                g.map.topology,
                crate::world::Topology::Cylinder | crate::world::Topology::Rectangle
            );
        let mut memo_guard = None;
        let mut visible_cache: Option<Arc<crate::world::TileBits>> = None;
        // A Builder asks where a soldier it no longer sees could come from;
        // see `advanced/builders_dodge_the_war_reach.rs`.
        let seen_ground = (war_only && has_memory).then(|| self.battlefront_visibility(g, pid));
        with_raider_unit_meta(&g.rules, |unit_meta| {
            let mut add_raider = |kind: &crate::name::Name,
                                  owner: usize,
                                  unit_id: Option<u32>,
                                  from: Pos,
                                  pad: i32,
                                  seen_now: bool| {
                let limit = radius + pad;
                let Some(dist) = ruler.within(from, limit) else {
                    return;
                };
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
                let exact_naval_raid_rules = self.plays_planning_rules();
                let can_raid_land = !sea
                    || (meta.flags & RAIDER_U_NAVAL_RAIDER) != 0
                    || ((meta.flags & RAIDER_U_NAVAL_MELEE) != 0
                        && g.players.get(owner).is_some_and(|p| p.civ == "Norway"));
                // A soldier seen this turn may be missing only because our
                // planned shots predict a kill. Visible ground cannot clear
                // it yet. A confirmed death removes the sighting itself.
                let pending_kill = !seen_now
                    && unit_id.is_none()
                    && pad == 0
                    && self.host_war_unit_losses.is_some();
                raiders.push(Raider {
                    pos: from,
                    sea,
                    can_raid_land,
                    exact_naval_raid_rules,
                    newly_hidden: !seen_now && pad <= 2,
                    reach,
                    land_floor_radius,
                    // A ship or a scout may hide on ground we see.
                    unseen: seen_ground
                        .as_ref()
                        .filter(|_| !seen_now && !sea && !is_recon && !pending_kill)
                        .map(|seen| (meta.moves.ceil() as i32, Arc::clone(seen))),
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
                        if !ruler.reaches(unit.pos, radius) {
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
                    if !ruler.reaches(unit.pos, radius) {
                        let record_far = match remembered_record {
                            None => true,
                            Some(record) => {
                                let elapsed = g.turn.saturating_sub(record.when);
                                elapsed > HOSTILE_MEMORY_TURNS
                                    || !ruler.reaches(record.pos, radius + elapsed as i32)
                            }
                        };
                        if record_far {
                            return;
                        }
                    }
                    let visible =
                        visible_cache.get_or_insert_with(|| self.battlefront_visibility(g, pid));
                    let seen_now = g.sees(visible, unit.pos) && g.unit_visible_to(unit.id, pid);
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
            } else {
                for unit in g.units.values() {
                    if !in_scope(unit.owner) {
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
        let current_frame_includes_all_hostiles = self.live_settler_capture_lessons;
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
        let ruler = g.map.ruler(around);
        let mut consider_raider =
            |kind: &crate::name::Name, owner: usize, unit_id: Option<u32>, from: Pos, pad: i32| {
                let Some(dist) = ruler.within(from, (nearest - 1).min(radius + pad)) else {
                    return;
                };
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
                continue;
            }
            let seen_now = g.sees(&visible, unit.pos) && g.unit_visible_to(unit.id, pid);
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

    /// If the army has closed the land exits, a Settler can spend one night
    /// on friendly water. Check the landing with a fresh move allowance on
    /// the board after embarking. The threatened city may be gone by then.
    fn settler_coastal_refuge(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        reach: &BarbarianReach,
    ) -> Option<(Pos, Pos)> {
        let unit = &g.units[&uid];
        if unit.linked_to.is_some() {
            return None;
        }
        let visible = self.battlefront_visibility(g, pid);
        let safe = |p| g.sees(&visible, p) && !g.fallout_at(p) && !self.scarred_ground(g, pid, p);
        let mut best = None;
        for sea in g.reachable(uid) {
            let Some(tile) = g.map.get(sea) else { continue };
            if !g.rules.is_water(tile)
                || !tile
                    .owner_city
                    .is_some_and(|id| g.cities.get(&id).is_some_and(|c| c.owner == pid))
                || !safe(sea)
                || reach.covers(g, sea)
            {
                continue;
            }
            let mut next = g.speculative_clone();
            if next
                .apply(pid, &Action::MoveTo { unit: uid, to: sea })
                .is_err()
            {
                continue;
            }
            let moves = next.unit_max_moves(uid);
            let settler = next.units.get_mut(&uid)?;
            if settler.pos != sea {
                continue;
            }
            settler.moves_left = moves;
            settler.moved = false;
            settler.acted = false;
            settler.zoc_stopped = false;
            settler.started_turn_in_zoc = false;
            for cid in g.player_city_ids(pid) {
                let city = &g.cities[&cid];
                if city.pos == unit.pos || city.hp <= CITY_MAX_HP / 2 || !safe(city.pos) {
                    continue;
                }
                let Some(path) = next.path_to(uid, city.pos) else {
                    continue;
                };
                if path.iter().any(|&p| p == unit.pos || !safe(p))
                    || self.city_capture_soon(g, pid, cid)
                {
                    continue;
                }
                let route = (path.len(), g.wdist(unit.pos, sea), sea, city.pos);
                if best.is_none_or(|old| route < old) {
                    best = Some(route);
                }
            }
        }
        best.map(|(_, _, sea, shelter)| (sea, shelter))
    }

    /// A visible army can take the city before the civilian moves again.
    /// Prefer a reachable land tile outside the current capture envelope.
    fn civilian_escapes_falling_city(&self, g: &mut Game, pid: usize, uid: u32) -> bool {
        let unit = &g.units[&uid];
        let builder = unit.kind == "builder";
        if !self.live_settler_capture_lessons
            || (!builder && unit.kind != "settler")
            || unit.moves_left <= 0.0
        {
            return false;
        }
        let current = unit.pos;
        let Some(cid) = g.city_at(current) else {
            return false;
        };
        let city = &g.cities[&cid];
        if city.owner != pid || city.hp <= 0 || city.hp >= CITY_MAX_HP {
            return false;
        }
        // A Builder normally works from the safety of a city. Leave only
        // once the walls are down and half the garrison is gone.
        if builder && (city.wall_hp > 0 || city.hp > CITY_MAX_HP / 2) {
            return false;
        }
        // A damaged wall can still protect the Settler. Require both layers
        // to have taken substantial damage and a siege gun in range.
        let walled = city.wall_hp > 0;
        if walled && (city.hp > CITY_MAX_HP * 3 / 4 || city.wall_hp * 2 > g.city_max_wall_hp(city))
        {
            return false;
        }
        let defense = g.city_strength(cid);
        let visible = self.battlefront_visibility(g, pid);
        let mut taker_at_the_gate = false;
        let mut siege_in_range = false;
        let mut pressure = 0.0;
        for hostile in g.units.values() {
            let owner = &g.players[hostile.owner];
            let spec = &g.rules.units[hostile.kind];
            if hostile.owner == pid
                || !owner.alive
                || !owner.is_major()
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
            siege_in_range |= ranged && spec.siege;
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
            pressure += (g.combat_roll_max()
                * g.expected_city_damage(melee_power.max(volley), defense))
            .min(100.0);
        }
        if !taker_at_the_gate || (walled && !siege_in_range) || pressure < f64::from(city.hp) {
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
                let civilian = if builder { "Builder" } else { "Settler" };
                think!(self.journal(), Expansion, Decision, "{civilian} leaves threatened {name}";
                       "the city has {hp} HP, a visible taker adjacent, and up to {pressure:.0} incoming damage. This reachable land escapes the capture envelope"; to);
                return true;
            }
        }
        if builder {
            return false;
        }
        if let Some((sea, shelter)) = self.settler_coastal_refuge(g, pid, uid, &reach) {
            if self.civilian_escape_move(g, pid, uid, sea) {
                think!(self.journal(), Expansion, Decision, "Settler escapes {name} by sea";
                       "No safe land exit. From this friendly water the Settler can reach {shelter:?} next turn"; sea);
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
        if self.civilian_escapes_falling_city(g, pid, uid) {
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
        self.civilian_flee_from_reach(g, pid, uid, &reach, false)
    }

    /// The early walk has already priced the reach around this Settler.
    /// Let it prefer an observed land escape without changing the ordinary
    /// civilian retreat or giving up a guard that can cover the tile now.
    pub(super) fn civilian_flee_from_reach(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        reach: &BarbarianReach,
        prefer_land: bool,
    ) -> Option<bool> {
        let current = g.units[&uid].pos;
        let kind = g.units[&uid].kind;
        if reach.is_empty() || self.civilian_safe_at(g, pid, uid, current, reach) {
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
        let goal = self.civilian_goal(g, pid, uid);
        if self.live_settler_capture_lessons {
            let fled = self.flee_under_lessons(g, pid, uid, reach, goal, prefer_land);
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
                let safe = self.civilian_safe_at(g, pid, uid, pos, reach);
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
            return self.builder_step_toward_barbarian_safe_with_routed(g, pid, uid, target);
        }
        let routed = precomputed_routed.unwrap_or_else(|| g.route_step(uid, target, 0));
        if routed.is_some_and(|next| self.base.waits_for_tomorrow(g, uid, next)) {
            return true;
        }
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
        self.retire_settler_site(g, uid, target);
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
        prefer_land: bool,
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
        // Poland t70: the coast at (25,8) looked safe from land units
        // but the host's BaseMoves check holds that leg. On the exposed
        // early walk, take a clear shore if one is available. Keep the
        // other exits in order in case the preferred move fails.
        if prefer_land
            && options
                .first()
                .is_some_and(|&(safe, .., to)| safe && g.rules.is_water(&g.map.tiles[&to]))
        {
            if let Some(index) = options.iter().position(|&(safe, .., to)| {
                safe && g.host_observed.contains(&to)
                    && !g.rules.is_water(&g.map.tiles[&to])
                    && !reach.covers(g, to)
            }) {
                options[..=index].rotate_right(1);
            }
        }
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
        let ours: BTreeSet<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|city| g.cities[&city].pos)
            .collect();
        for pos in std::mem::take(&mut self.settler_vanished) {
            let beside: Vec<Pos> = ours
                .iter()
                .copied()
                .filter(|at| g.wdist(*at, pos) <= 2)
                .collect();
            let founded = !beside.is_empty();
            if founded {
                continue;
            }
            if let Some(standing) = beside.first() {
                think!(self.journal(), Expansion, Detail,
                       "A settler vanished beside a standing city at {standing:?}";
                       "capture-scar-reads-the-new-city: the city stood there before the \
                        settler left the board, so it was taken, not spent"; pos);
            }
            let avoid = SETTLER_DEAD_SITE_AVOID_TURNS;
            let until = g.turn + g.standard_duration(avoid);
            for tile in g.wdisk(pos, SETTLER_CAPTURE_SCAR_RADIUS) {
                let entry = self.settler_capture_scars.entry(tile).or_insert(until);
                *entry = (*entry).max(until);
            }
            think!(self.journal(), Expansion, Decision, "A settler was lost at {pos:?}";
                       "every site within {SETTLER_CAPTURE_SCAR_RADIUS} tiles is retired for \
                        {SETTLER_DEAD_SITE_AVOID_TURNS} standard turns for every settler — the ground \
                        that took one settler takes the next"; pos);
        }
    }
}

#[cfg(test)]
#[path = "civilian_safety/tests.rs"]
mod tests;
