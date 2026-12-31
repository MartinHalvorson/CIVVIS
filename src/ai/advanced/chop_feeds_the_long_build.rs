//! `chop-feeds-the-long-build`: a Builder clears a Forest into a district, a
//! wonder or a space-race project.
//!
//! ## What the live seat does without it
//!
//! [`super::chop_for_expansion`] is the only caller of a clearing, and it runs
//! one errand: a Settler under production. In 30 live Deity games measured on
//! 2026-11-09 that came to a median of 2.5 accepted clearings a game, 89% of
//! them before turn 100 and every one for a Settler. No district, no wonder
//! and no space-race project has ever been paid by a clearing.
//!
//! ## What a clearing is worth on the host
//!
//! Measured either side of 48 accepted Forest clearings in those games, the
//! owning city receives `20 × game speed × (1 + 9 × progress)` Production,
//! where `progress` is the share of every technology and civic the player has
//! completed. District costs grow on almost the same curve, so one Forest is
//! worth about a third of a fresh district at any point in the game, and by
//! the space race it is worth more than a turn of a strong city's output.
//!
//! An improvement on the same tile pays one or two Production a turn for as
//! long as the tile is worked. So a clearing wins exactly where the build is
//! long and the time matters:
//!
//! - **A district or wonder in a city that needs many turns for it.** A new
//!   city making five Production a turn waits twenty turns for its first
//!   district. Two Forests bring that district online more than ten turns
//!   earlier, and the district then pays for the rest of the game.
//! - **A space-race project, and the Spaceport before it.** These are the last
//!   builds of a Science game. Nothing the tile could yield afterwards
//!   matters, and every turn saved is a turn off the victory clock. Rival
//!   science lands at a median of turn 188 against our turn 186 to 205 wins.
//!
//! ## What the gene does
//!
//! The same two legs as the Settler errand, for a different deadline. A city
//! of ours has a district, a wonder or a space-race project at the head of
//! its queue.
//!
//! 1. **Act.** Standing on a qualifying tile, the Builder clears it.
//! 2. **Walk.** Otherwise the best qualifying tile within reach becomes its
//!    destination, through the same barbarian-safe stepper.
//!
//! A tile qualifies when all of these hold:
//!
//! - [`Game::builder_operations`] offers a feature removal or a harvest there
//!   and it pays Production;
//! - the tile's owning city has a long build at the head of its queue that
//!   would not finish this turn anyway;
//! - for a district or wonder, the city needs at least [`LONG_BUILD_TURNS`]
//!   more turns of its own Production for it, and the clearing saves at least
//!   [`LONG_BUILD_TURNS_SAVED`] of them. A strong city finishes its district
//!   in a few turns and keeps its Forests; the Builder's charge is worth more
//!   as an improvement there;
//! - for the space race neither floor applies: any Production clearing in a
//!   city running a project or building its Spaceport qualifies.
//!
//! Space-race tiles rank first, then the most turns saved, then the tile whose
//! ordinary improvement value is lowest, then the nearest, then the lowest
//! position for determinism.
//!
//! ## What it deliberately does not do
//!
//! - **It never invents legality or price.** Candidates come from
//!   `Game::builder_operations` and are priced by
//!   `Game::builder_operation_payout`, as in the Settler errand.
//! - **It never clears for a unit or a building.** Those are short builds.
//! - **It does not buy or train a Builder for the purpose.** It spends charges
//!   the empire already has. Training Builders to clear a spaceport city's
//!   land is the next errand, not this one.
//! - **It does not touch the Settler errand.** `chop-for-expansion` runs first
//!   and is unchanged; either gene works without the other.
//!
//! ## What the first paired read said, and the second gene
//!
//! Twenty Deity seeds against the live genome, with and without the gene
//! (2026-11-10): no win in either arm, score share flat, and science 8% lower
//! at turn 100 (z -2.3), fading by turn 150. Every game ended near turn 163 on
//! a rival's victory, so no seat reached a space project and the space-race
//! leg was never exercised. The district and wonder leg therefore reads as no
//! help at best, and the two legs need separate prices.
//!
//! `chop-feeds-the-space-race` is the space-race leg alone: with only that
//! gene on, a district or wonder is never a long build and nothing is cleared
//! for one. Either gene works without the other. The native Science lane's
//! space-only arm uses a Builder the host already shows on the right plot,
//! without sending other Builders away from their existing jobs.
//!
//! ## The third gene: `diplo-wonder-takes-the-chops`
//!
//! The leg of a wonder that pays Diplomatic Victory points
//! ([`super::diplo_wonder_claim::diplomatic_points`]: the Statue of Liberty,
//! Mahabodhi, Potala) alone, while the Diplomatic victory is on. A wonder
//! like that is a long build under the same [`LONG_BUILD_TURNS`] floor; the
//! Builder may come from [`SPACE_RACE_RADIUS`] away, and a clearing need save
//! only [`DIPLO_WONDER_CHOP_TURNS_SAVED`] turn, and a tile the city works is
//! priced in full (`chop-spares-the-worked-tile` prices it at nothing for the
//! other legs). Its tiles rank after the space race and before every other
//! long build. With only this gene on, no other district, wonder or
//! space-race build is a long build.
//!
//! *Why (live T11/T12, Diplomatic victory on, 2026-12-06/07).* The Statue of
//! Liberty decides those games, and it often goes up in a small coastal city,
//! the only one with a free coast tile beside its Harbor:
//! - civvis-t11-20261207T093543Z (Deity) lost to Norway's Culture victory at
//!   t159 on 16 points. Beja (14-23 Production) had the Statue at about 520
//!   of 620, some four turns short of the twenty points. Its two hills
//!   rainforests, two tiles from a Builder with charges at t139, are priced
//!   by `Game::builder_operation_payout` at 24 Production and 24 Food each;
//!   Beja works both, so `chop-spares-the-worked-tile` (live) priced them at
//!   nothing and no errand cleared them.
//! - Wins finished it the turn before the win: civvis-t12-20261207T052538Z
//!   (Gongju, t152), civvis-t11-20261207T075432Z (Jiaodong, t158) and
//!   civvis-t12-20261207T082552Z (Nekhen, t169).
//! - Six Statue cities of 2026-12-06/07 at the build's first turn: Beja two
//!   rainforests, Edfu two forests, Gongju one forest, and none in Nekhen,
//!   Jiaodong or Esztergom (marsh, reef, oasis and floodplain pay no
//!   Production). A forest pays about 50 at t130-140, three turns of a
//!   15-Production city.
//!
//! The paired read above priced the district leg early in the game; this leg
//! acts only once the wonder is at the head, from Civil Engineering for the
//! Statue (live t114-161).
//!
//! ## The fourth gene: `first-pad-calls-the-builders`
//!
//! On the native seat the space-race leg of the errand is skipped in favour
//! of the scoped space chop (`native_space_chop.rs`), which clears only with
//! a Builder the host already shows standing on a choppable tile of the
//! launch city. With this gene on as well, the errand runs the space-race leg
//! there too, for the launch-critical city alone: the first Spaceport, placed
//! and unbuilt while no pad stands, or a space-race project. A Builder with a
//! charge walks up to [`SPACE_RACE_RADIUS`] tiles to it, provided the build
//! still needs [`FIRST_PAD_WALK_TURNS`] turns of the city's own Production,
//! the native timer allows that much time, the city is at full health, and
//! no other Builder already heads for that tile.
//! A backup pad started while one already stands is never cleared for.
//!
//! *Why (live T11 Lv 6, 2026-12-08, `chop-feeds-the-space-race` forced on in
//! all three).* The first Spaceport stood 21-32 turns after its order and not
//! one clearing went into it:
//! - civvis-t11-20261208T200139Z: Samarobriva, 22 host turns at the order
//!   (t138), stood t159; win t212.
//! - civvis-t11-20261208T203629Z: Angkor Thom, 43 host turns at the order
//!   (t165), stood t197; lost to a rival Science victory at 1 launch of 4.
//! - civvis-t11-20261208T230927Z: Mediolanum, 25 host turns at the order
//!   (t153), stood t173; win t206.
//! Each pad was already in the empire's forge (`first-pad-in-the-forge` is
//! live); the only Production left to add is the land's. A forest pays about
//! 100 Production by the space race (#6614), two to three turns of these
//! cities' output.
//!
//! ⚠ The gene is off by default and inert while off:
//! [`AdvancedAi::chop_feeds_the_long_build_step`] returns `None` before
//! reading anything, so a game plays byte-identically.

use super::chop_for_expansion::CHOP_OPERATIONS;
use super::{Action, AdvancedAi, Game, GrandStrategy, Item, Pos};
use crate::name::Name;
use crate::reasoning::plain;
use crate::think;
use std::collections::BTreeMap;

mod native_space_chop;

#[derive(Clone)]
pub(super) struct NativeSpaceChop {
    turn: u32,
    log_start: usize,
    city: u32,
    head: Item,
    ready: BTreeMap<u32, Pos>,
    pick: Option<(u32, Name, Pos)>,
}

/// A district or wonder is a long build when its city needs at least this
/// many more turns of its own Production to finish it.
pub(super) const LONG_BUILD_TURNS: f64 = 8.0;

/// A clearing for a district or wonder must save at least this many turns of
/// the city's own Production.
pub(super) const LONG_BUILD_TURNS_SAVED: f64 = 2.0;

/// How far a Builder walks to clear for a district or wonder, in tiles. The
/// Settler errand's radius.
pub(super) const LONG_BUILD_RADIUS: i32 = 3;

/// How far a Builder walks to clear for the space race, in tiles. The whole
/// workable radius of the project city and a turn of walking beyond it.
pub(super) const SPACE_RACE_RADIUS: i32 = 6;

/// `first-pad-calls-the-builders`: a Builder walks for the launch city only
/// while the build still needs this many turns of the city's own Production.
pub(super) const FIRST_PAD_WALK_TURNS: f64 = 4.0;

/// `diplo-wonder-takes-the-chops`: the fewest turns of the city's own
/// Production a clearing must replace to be worth a trip for a Diplomatic
/// Victory point wonder. A rainforest pays about half a forest, and the
/// Statue is often built in a small city where one turn is all it saves.
pub(super) const DIPLO_WONDER_CHOP_TURNS_SAVED: f64 = 1.0;

/// The long build at the head of one city's queue.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct LongBuild {
    /// Production the item still needs.
    pub(super) remaining: f64,
    /// The city's own Production toward it each turn.
    pub(super) per_turn: f64,
    /// A space-race project, or the Spaceport itself.
    pub(super) space_race: bool,
    /// `diplo-wonder-takes-the-chops`: a wonder that pays Diplomatic Victory
    /// points, with the Diplomatic victory on.
    pub(super) diplo_wonder: bool,
}

/// One qualifying tile, ranked.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct LongBuildChop {
    pub(super) pos: Pos,
    pub(super) payout: f64,
    /// Turns of the owning city's Production the clearing replaces.
    pub(super) turns_saved: f64,
    pub(super) space_race: bool,
    pub(super) diplo_wonder: bool,
    /// What the ordinary Builder ranking thinks this tile is worth improved.
    pub(super) improvement_value: f64,
    pub(super) distance: i32,
}

impl AdvancedAi {
    /// Whether the Space Race chopping leg is active: via the opt-in gene or
    /// automatically on large No-Barbarians planning boards so all Space-racing
    /// seats (including Adaptive and pivoting lanes) chop into Spaceports and
    /// launch projects.
    pub(super) fn space_race_chop_active(&self, g: &Game) -> bool {
        self.chop_feeds_the_space_race || self.large_no_barbarians_planning_game(g)
    }

    /// Whether the native launch-city Builder walk is active: via the opt-in
    /// gene or automatically on large No-Barbarians planning boards.
    pub(super) fn first_pad_calls_active(&self, g: &Game) -> bool {
        self.first_pad_calls_the_builders || self.large_no_barbarians_planning_game(g)
    }

    /// Whether this seat is racing Science for native space-chop purposes:
    /// assigned Science always, plus Adaptive or pivoting Space-racing seats
    /// on large No-Barbarians planning boards.
    pub(super) fn space_chop_racing_science(&self, g: &Game, pid: usize) -> bool {
        self.active_victory_target(g) == Some(crate::ai::VictoryTarget::Science)
            || (self.large_no_barbarians_planning_game(g)
                && (self.raced_target() == Some(crate::ai::VictoryTarget::Science)
                    || self.science_endgame_lane_committed(g, pid)))
    }

    /// The long build `cid` is paying for, if a clearing would serve it.
    ///
    /// `None` for a unit, a building, a repair, a district project or a
    /// product, for an item that finishes this turn anyway, and for a
    /// district or wonder the city finishes inside [`LONG_BUILD_TURNS`].
    pub(super) fn chop_long_build(&self, g: &Game, pid: usize, cid: u32) -> Option<LongBuild> {
        let city = g.cities.get(&cid)?;
        if city.owner != pid {
            return None;
        }
        let item = city.queue.first()?;
        let space_race = match item {
            Item::Project { project } if Game::is_space_project(project.as_str()) => true,
            Item::District { district, .. } => district.as_str() == "spaceport",
            Item::Wonder { .. } => false,
            _ => return None,
        };
        // `diplo-wonder-takes-the-chops` runs the leg of a wonder that pays
        // Diplomatic Victory points alone, while that victory is on.
        let diplo_wonder = !space_race
            && self.diplo_wonder_takes_the_chops
            && g.victory_conditions.diplomatic
            && matches!(item, Item::Wonder { .. })
            && super::diplo_wonder_claim::diplomatic_points(g, item) > 0.0;
        // EXPERIMENT: by coin the Colosseum is cleared for on the same terms.
        let colosseum = self.chops_for_the_colosseum(g, pid, item);
        let diplo_wonder = diplo_wonder || colosseum;
        // `chop-feeds-the-space-race` (or large No-Barbarians planning parity)
        // runs the space-race leg alone; without it or the whole errand on,
        // `diplo-wonder-takes-the-chops` alone leaves a space-race build to
        // the ordinary queue.
        if space_race && !self.space_race_chop_active(g) && !self.chop_feeds_the_long_build {
            return None;
        }
        if !space_race && !diplo_wonder && !self.chop_feeds_the_long_build {
            return None;
        }
        let remaining = g.item_cost_for_city(pid, cid, item) - city.production;
        let per_turn = g.city_yields(cid).production;
        if remaining <= per_turn {
            return None;
        }
        if !space_race && !colosseum && remaining < LONG_BUILD_TURNS * per_turn.max(1.0) {
            return None;
        }
        Some(LongBuild {
            remaining,
            per_turn,
            space_race,
            diplo_wonder,
        })
    }

    /// The Production one clearing pays into a long build.
    ///
    /// For a Diplomatic Victory point wonder (`diplo-wonder-takes-the-chops`)
    /// or a large No-Barbarians Space Race build, a tile the city works is
    /// priced in full: `chop-spares-the-worked-tile` keeps a worked Forest's
    /// yield for the rest of the game, but the finishing wonder or Space Race
    /// decides the game within a handful of turns.
    pub(super) fn long_build_chop_payout(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        operation: &str,
        full_payout: bool,
    ) -> f64 {
        if !full_payout {
            return self.chop_production_payout(g, pid, pos, operation);
        }
        g.builder_operation_payout(pid, pos, operation)
            .into_iter()
            .filter(|(yield_type, _)| yield_type == "production")
            .map(|(_, amount)| amount)
            .sum()
    }

    /// Every owned tile within reach of `from` whose clearing would pay
    /// Production into a long build.
    pub(super) fn long_build_chop_candidates(
        &self,
        g: &Game,
        pid: usize,
        from: Pos,
        strategy: GrandStrategy,
    ) -> Vec<LongBuildChop> {
        let mut found: Vec<LongBuildChop> = Vec::new();
        for cid in g.player_city_ids(pid) {
            let Some(build) = self.chop_long_build(g, pid, cid) else {
                continue;
            };
            // On the native seat the scoped space chop (`native_space_chop.rs`)
            // owns the space-race leg; the errand reaches here then only for
            // `diplo-wonder-takes-the-chops`, or for the launch-critical city
            // under `first-pad-calls-the-builders`.
            if build.space_race
                && self.native_space_chop_is_scoped(g, pid)
                && !self.first_pad_calls_for(g, pid, cid, &build)
            {
                continue;
            }
            let radius = if build.space_race || build.diplo_wonder {
                SPACE_RACE_RADIUS
            } else {
                LONG_BUILD_RADIUS
            };
            for pos in &g.cities[&cid].owned_tiles {
                let distance = g.wdist(from, *pos);
                if distance > radius || self.conversion_preserves_woods(g, *pos) {
                    continue;
                }
                let full_payout = build.diplo_wonder
                    || (build.space_race && self.large_no_barbarians_planning_game(g));
                let payout = g
                    .builder_operations(pid, *pos)
                    .into_iter()
                    .filter(|operation| CHOP_OPERATIONS.contains(&operation.as_str()))
                    .map(|operation| {
                        self.long_build_chop_payout(g, pid, *pos, &operation, full_payout)
                    })
                    .fold(0.0_f64, f64::max);
                if payout <= 0.0 {
                    continue;
                }
                // A clearing cannot save more turns than the item has left.
                let turns_saved = payout.min(build.remaining) / build.per_turn.max(1.0);
                let least_saved = if build.diplo_wonder {
                    DIPLO_WONDER_CHOP_TURNS_SAVED
                } else {
                    LONG_BUILD_TURNS_SAVED
                };
                if !build.space_race && turns_saved < least_saved {
                    continue;
                }
                let improvement_value = self
                    .worthwhile_improvements(g, pid, *pos, strategy)
                    .into_iter()
                    .map(|improvement| {
                        self.production_foundation_improvement_value(
                            g,
                            pid,
                            *pos,
                            &improvement,
                            strategy,
                            0.0,
                        )
                    })
                    .fold(0.0_f64, f64::max);
                found.push(LongBuildChop {
                    pos: *pos,
                    payout,
                    turns_saved,
                    space_race: build.space_race,
                    diplo_wonder: build.diplo_wonder,
                    improvement_value,
                    distance,
                });
            }
        }
        found
    }

    /// The tile this errand would clear next.
    pub(super) fn best_long_build_chop(
        &self,
        g: &Game,
        pid: usize,
        from: Pos,
        strategy: GrandStrategy,
    ) -> Option<LongBuildChop> {
        self.long_build_chop_candidates(g, pid, from, strategy)
            .into_iter()
            .min_by(Self::long_build_chop_rank)
    }

    /// Space race first, then the Diplomatic wonder, the most turns saved, the
    /// cheapest improvement given up, the nearest, the lowest position.
    fn long_build_chop_rank(left: &LongBuildChop, right: &LongBuildChop) -> std::cmp::Ordering {
        right
            .space_race
            .cmp(&left.space_race)
            .then(right.diplo_wonder.cmp(&left.diplo_wonder))
            .then(right.turns_saved.total_cmp(&left.turns_saved))
            .then(left.improvement_value.total_cmp(&right.improvement_value))
            .then(left.distance.cmp(&right.distance))
            .then(left.pos.cmp(&right.pos))
    }

    /// `first-pad-calls-the-builders`: whether the native seat's errand may
    /// send a Builder to clear into `cid`'s space-race head. See the module.
    pub(super) fn first_pad_calls_for(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        build: &LongBuild,
    ) -> bool {
        if !self.first_pad_calls_active(g)
            || !build.space_race
            || !g.victory_conditions.science
            || !self.space_chop_racing_science(g, pid)
        {
            return false;
        }
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if city.owner != pid
            || city.hp != 200
            || build.remaining < FIRST_PAD_WALK_TURNS * build.per_turn.max(1.0)
        {
            return false;
        }
        let Some(head) = city.queue.first() else {
            return false;
        };
        // Launch bonuses can close the window early. Mycenae had 324
        // Production left at 69 per turn, but the Expedition took only two
        // more turns. Keep the base estimate when there is no usable quote.
        if g.host_production_turns(cid, head)
            .is_some_and(|turns| turns > 0.0 && turns < FIRST_PAD_WALK_TURNS)
        {
            return false;
        }
        match head {
            Item::Project { project } => Game::is_space_project(project.as_str()),
            Item::District { district, .. } => {
                *district == "spaceport"
                    && Self::city_has_spaceport_foundation(g, cid)
                    && !g
                        .player_city_ids(pid)
                        .iter()
                        .any(|other| Self::city_has_spaceport(g, *other))
            }
            _ => false,
        }
    }

    /// `first-pad-calls-the-builders`: tiles another Builder already heads
    /// for, and the tile the scoped native chop picked this turn, so two
    /// Builders never walk to one Forest.
    fn first_pad_claimed_tiles(&self, uid: u32) -> std::collections::BTreeSet<Pos> {
        let mut claimed: std::collections::BTreeSet<Pos> = self
            .builder_targets
            .iter()
            .filter(|(other, _)| **other != uid)
            .map(|(_, pos)| *pos)
            .collect();
        if let Some((_, _, pos)) = self
            .native_space_chop
            .as_ref()
            .and_then(|observed| observed.pick.as_ref())
        {
            claimed.insert(*pos);
        }
        claimed
    }

    /// One Builder's turn on the errand.
    ///
    /// `None` when the gene is off or no tile qualifies, so the ordinary
    /// Builder decision runs. `Some(acted)` when the errand took the turn.
    pub(super) fn chop_feeds_the_long_build_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        strategy: GrandStrategy,
    ) -> Option<bool> {
        if !self.chop_feeds_the_long_build
            && !self.space_race_chop_active(g)
            && !self.diplo_wonder_takes_the_chops
            && !self.colosseum_by_coin(g, pid)
            && !g.players[pid].counters.contains_key("exp_oxford")
        {
            return None;
        }
        let first_pad_calls = self.first_pad_calls_active(g);
        if self.native_space_chop_is_scoped(g, pid) {
            self.note_native_ready_space_chop(g, pid, uid);
            // `first-pad-calls-the-builders`: a Builder the scoped chop just
            // picked keeps that pick; the bridge trades its order for it.
            let picked = self
                .native_space_chop
                .as_ref()
                .and_then(|observed| observed.pick.as_ref())
                .is_some_and(|(picked, _, _)| *picked == uid);
            if first_pad_calls && picked {
                return None;
            }
            // The Diplomatic wonder leg still runs; the candidate loop keeps
            // the space-race builds out of it on this seat, except the launch
            // city under `first-pad-calls-the-builders`.
            if !self.diplo_wonder_takes_the_chops && !first_pad_calls {
                return None;
            }
        }
        let from = g.units.get(&uid)?.pos;
        let best = if first_pad_calls && self.native_space_chop_is_scoped(g, pid) {
            let claimed = self.first_pad_claimed_tiles(uid);
            self.long_build_chop_candidates(g, pid, from, strategy)
                .into_iter()
                .filter(|chop| !claimed.contains(&chop.pos))
                .min_by(Self::long_build_chop_rank)?
        } else {
            self.best_long_build_chop(g, pid, from, strategy)?
        };
        if best.pos == from {
            let full_payout =
                best.diplo_wonder || (best.space_race && self.large_no_barbarians_planning_game(g));
            let operation = g
                .builder_operations(pid, from)
                .into_iter()
                .filter(|operation| CHOP_OPERATIONS.contains(&operation.as_str()))
                .max_by(|left, right| {
                    self.long_build_chop_payout(g, pid, from, left, full_payout)
                        .total_cmp(&self.long_build_chop_payout(g, pid, from, right, full_payout))
                        .then(right.cmp(left))
                })?;
            let purpose = if best.space_race {
                "the space race"
            } else if best.diplo_wonder {
                "a Diplomatic Victory point wonder (diplo-wonder-takes-the-chops)"
            } else {
                "the long build"
            };
            think!(self.journal(), Economy, Decision,
                   "Clearing {} at {from:?} for {purpose}", plain(&operation);
                   "it pays {:.0} production, {:.1} turns of that city's own output",
                   best.payout, best.turns_saved; from);
            // ⚠ The engine retires the Builder when this spends its last
            // charge, so nothing may touch `uid` after the operation lands.
            let acted = g
                .apply(
                    pid,
                    &Action::Improve {
                        unit: uid,
                        improvement: Name::new(&operation),
                    },
                )
                .is_ok();
            if acted {
                self.builder_targets.remove(&uid);
            }
            return Some(acted);
        }
        self.builder_targets.insert(uid, best.pos);
        let stepped = if self.builder_reach_safety_on_for(g) {
            self.builder_step_out_of_reach(g, pid, uid, best.pos)
        } else {
            self.builder_step_toward_barbarian_safe(g, pid, uid, best.pos)
        };
        // A destination the Builder cannot step toward must not eat the turn.
        stepped.then_some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::*;
    use crate::ai::VictoryTarget;

    /// A capital at (5,5), Mining in hand, a Forest on an owned tile and a
    /// Builder standing on it.
    fn fixture() -> (Game, AdvancedAi, u32, u32, Pos) {
        let mut g = Game::new_full(2, 24, 16, 91_516, 150, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.river_edges = [false; 6];
            tile.resource = None;
            tile.improvement = None;
        }
        g.current = 0;
        let founder = g.spawn_test_unit("settler", 0, (5, 5));
        g.apply(0, &Action::FoundCity { unit: founder }).unwrap();
        let city = g.player_city_ids(0)[0];
        g.cities.get_mut(&city).unwrap().pop = 2;
        g.players[0].techs.insert(crate::name!("mining"));
        let wood = (6, 5);
        assert!(g.cities[&city].owned_tiles.contains(&wood));
        g.map.tiles.get_mut(&wood).unwrap().feature = Some(crate::name!("forest"));
        let builder = g.spawn_test_unit("builder", 0, wood);
        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        ai.enable_chop_feeds_the_long_build();
        (g, ai, city, builder, wood)
    }

    /// Put `item` at the head of the queue with `owed` Production still to pay.
    fn build(g: &mut Game, city: u32, item: Item, owed: f64) {
        g.cities.get_mut(&city).unwrap().queue = vec![item];
        owe(g, city, owed);
    }

    /// Leave the head of the queue with `owed` Production still to pay.
    fn owe(g: &mut Game, city: u32, owed: f64) {
        let item = g.cities[&city].queue[0].clone();
        let cost = g.item_cost_for_city(0, city, &item);
        g.cities.get_mut(&city).unwrap().production = cost - owed;
    }

    fn satellite() -> Item {
        Item::Project {
            project: crate::name!("launch_earth_satellite"),
        }
    }

    fn campus() -> Item {
        Item::District {
            district: crate::name!("campus"),
            pos: (4, 5),
        }
    }

    fn native_launch() -> (Game, AdvancedAi, u32, u32, Pos) {
        let (mut g, mut ai, city, builder, woods) = fixture();
        ai.disable_chop_feeds_the_long_build();
        ai.enable_chop_feeds_the_space_race();
        g.turn = 150;
        g.players[0].techs.insert(crate::name!("rocketry"));
        std::sync::Arc::make_mut(&mut g.host_observed).insert(woods);
        build(&mut g, city, satellite(), 24.0);
        quote_satellite_turns(&mut g, city, 4.0);
        (g, ai, city, builder, woods)
    }

    fn quote_satellite_turns(g: &mut Game, city: u32, turns: f64) {
        std::sync::Arc::make_mut(&mut g.host_buildable)
            .entry(city)
            .or_default()
            .insert(
                Game::production_block_key(&satellite()),
                crate::game::HostMenuEntry {
                    cost: None,
                    turns: Some(turns),
                },
            );
    }

    #[test]
    fn one_native_ready_builder_pays_the_observed_launch_without_walking() {
        let (mut g, mut ai, city, builder, woods) = native_launch();
        let second_woods = (5, 6);
        assert!(g.cities[&city].owned_tiles.contains(&second_woods));
        g.map.tiles.get_mut(&second_woods).unwrap().feature = Some(crate::name!("forest"));
        std::sync::Arc::make_mut(&mut g.host_observed).insert(second_woods);
        let second = g.spawn_test_unit("builder", 0, second_woods);
        ai.observe_native_space_chop(&g, 0);
        let funded = g.cities[&city].production;
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            None
        );
        assert_eq!(g.cities[&city].production, funded);
        assert_eq!(g.map.tiles[&woods].feature, Some(crate::name!("forest")));
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, second, GrandStrategy::Science),
            None
        );
        let (recipient, uid, operation, location) = ai.native_space_chop_choice(g.turn).unwrap();
        assert_eq!((recipient, uid, location), (city, builder, woods));
        ai.note_native_space_chop_order(g.turn, uid);
        assert!(ai.native_space_chop_choice(g.turn).is_none());
        g.apply(
            0,
            &Action::Improve {
                unit: uid,
                improvement: operation,
            },
        )
        .unwrap();
        assert!(g.cities[&city].production > funded);
        assert_eq!(g.map.tiles[&woods].feature, None);
        assert_eq!(
            g.map.tiles[&second_woods].feature,
            Some(crate::name!("forest"))
        );
    }

    #[test]
    fn a_native_builder_arriving_in_planning_and_a_replaced_queue_do_not_chop() {
        let (mut g, mut ai, city, builder, woods) = native_launch();
        let earlier = (5, 6);
        g.units.get_mut(&builder).unwrap().pos = earlier;
        ai.observe_native_space_chop(&g, 0);
        g.units.get_mut(&builder).unwrap().pos = woods;
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            None
        );
        assert!(ai.native_space_chop_choice(g.turn).is_none());
        ai.observe_native_space_chop(&g, 0);
        let walls = Item::Building {
            building: crate::name!("ancient_walls"),
        };
        g.cities.get_mut(&city).unwrap().queue = vec![walls];
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            None
        );
        assert!(ai.native_space_chop_choice(g.turn).is_none());
        assert_eq!(g.map.tiles[&woods].feature, Some(crate::name!("forest")));
    }

    #[test]
    fn a_standing_pad_keeps_a_backup_foundation_off_the_native_chop_schedule() {
        let (mut g, mut ai, city, builder, woods) = native_launch();
        let pos = (5, 6);
        let pad = crate::name!("spaceport");
        g.map.tiles.get_mut(&pos).unwrap().district_foundation =
            Some(crate::world::DistrictFoundation {
                district: pad,
                cost: 900.0,
            });
        let item = Item::District { district: pad, pos };
        build(&mut g, city, item.clone(), 24.0);
        std::sync::Arc::make_mut(&mut g.host_buildable)
            .get_mut(&city)
            .unwrap()
            .insert(
                Game::production_block_key(&item),
                crate::game::HostMenuEntry {
                    cost: Some(900.0),
                    turns: Some(4.0),
                },
            );
        ai.observe_native_space_chop(&g, 0);
        assert!(ai.native_space_chop.is_some());
        let backup = g.found_city_for(0, (12, 6), None);
        crate::game::install_test_district(&mut g, backup, "spaceport");
        ai.observe_native_space_chop(&g, 0);
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            None
        );
        assert_eq!(g.map.tiles[&woods].feature, Some(crate::name!("forest")));
    }

    #[test]
    fn chop_feeds_the_long_build_is_a_native_opt_in_off_in_both_controllers() {
        opt_in_off_in_both_controllers("chop-feeds-the-long-build", |ai| {
            ai.chop_feeds_the_long_build
        });
    }

    #[test]
    fn chop_feeds_the_space_race_is_a_native_opt_in_off_in_both_controllers() {
        opt_in_off_in_both_controllers("chop-feeds-the-space-race", |ai| {
            ai.chop_feeds_the_space_race
        });
    }

    /// The space-race gene alone clears for a project and for nothing else.
    #[test]
    fn diplo_wonder_takes_the_chops_is_a_native_opt_in_off_in_both_controllers() {
        opt_in_off_in_both_controllers("diplo-wonder-takes-the-chops", |ai| {
            ai.diplo_wonder_takes_the_chops
        });
    }

    fn statue(g: &Game, city: u32) -> Item {
        Item::Wonder {
            wonder: crate::name!("statue_of_liberty"),
            pos: g.cities[&city].pos,
        }
    }

    /// Alone, the gene clears into a Diplomatic Victory point wonder with the
    /// Diplomatic victory on, and into nothing else: not a district, not a
    /// space-race project, not the Statue with that victory off.
    #[test]
    fn the_diplo_wonder_gene_alone_clears_only_into_the_statue() {
        let (mut g, mut ai, city, builder, wood) = fixture();
        ai.disable_chop_feeds_the_long_build();
        ai.enable_diplo_wonder_takes_the_chops();
        g.victory_conditions.diplomatic = true;

        for item in [campus(), satellite()] {
            build(&mut g, city, item, 10_000.0);
            assert_eq!(ai.chop_long_build(&g, 0, city), None);
            assert_eq!(
                ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
                None
            );
            assert_eq!(g.map.tiles[&wood].feature, Some(crate::name!("forest")));
        }

        let statue = statue(&g, city);
        build(&mut g, city, statue.clone(), 10_000.0);
        g.victory_conditions.diplomatic = false;
        assert_eq!(
            ai.chop_long_build(&g, 0, city),
            None,
            "Diplomatic victory off"
        );
        g.victory_conditions.diplomatic = true;
        let long = ai
            .chop_long_build(&g, 0, city)
            .expect("the Statue is a long build");
        assert!(long.diplo_wonder && !long.space_race);

        ai.disable_diplo_wonder_takes_the_chops();
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            None,
            "off, nothing is read"
        );
        ai.enable_diplo_wonder_takes_the_chops();
        let before = g.cities[&city].production;
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            Some(true)
        );
        assert_eq!(g.map.tiles[&wood].feature, None, "the Forest is cleared");
        assert!(g.cities[&city].production > before, "into the Statue");
    }

    /// On the native seat the scoped space chop keeps the space-race leg:
    /// the errand, run for the Diplomatic wonder leg, leaves a space project
    /// alone and still clears into the Statue.
    #[test]
    fn on_the_native_seat_the_diplo_leg_leaves_the_space_chop_scoped() {
        let (mut g, mut ai, city, builder, woods) = native_launch();
        ai.enable_diplo_wonder_takes_the_chops();
        g.victory_conditions.diplomatic = true;
        assert!(ai.native_space_chop_is_scoped(&g, 0));
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            None
        );
        assert_eq!(g.map.tiles[&woods].feature, Some(crate::name!("forest")));

        let statue = statue(&g, city);
        build(&mut g, city, statue, 10_000.0);
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            Some(true)
        );
        assert_eq!(g.map.tiles[&woods].feature, None, "cleared into the Statue");
    }

    /// `chop-spares-the-worked-tile` keeps a worked Forest from a district,
    /// but not from the Statue: the wonder pays for the yield it gives up.
    #[test]
    fn a_worked_forest_still_feeds_the_statue() {
        let (mut g, mut ai, city, builder, wood) = fixture();
        ai.enable_chop_spares_the_worked_tile();
        let owned = g.cities[&city].owned_tiles.len();
        g.cities.get_mut(&city).unwrap().pop = owned as _;
        assert!(ai.chop_spares(&g, wood), "fixture: the Forest is worked");

        build(&mut g, city, campus(), 10_000.0);
        assert!(ai
            .best_long_build_chop(&g, 0, wood, GrandStrategy::Science)
            .is_none());

        ai.disable_chop_feeds_the_long_build();
        ai.enable_diplo_wonder_takes_the_chops();
        g.victory_conditions.diplomatic = true;
        let statue = statue(&g, city);
        build(&mut g, city, statue, 10_000.0);
        let before = g.cities[&city].production;
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            Some(true)
        );
        assert_eq!(g.map.tiles[&wood].feature, None, "cleared into the Statue");
        assert!(g.cities[&city].production > before);
    }

    /// A Statue the city finishes inside the long-build floor keeps its
    /// Forest, as any other wonder does.
    #[test]
    fn a_statue_nearly_done_keeps_its_forest() {
        let (mut g, mut ai, city, builder, wood) = fixture();
        ai.disable_chop_feeds_the_long_build();
        ai.enable_diplo_wonder_takes_the_chops();
        g.victory_conditions.diplomatic = true;
        let statue = statue(&g, city);
        let per_turn = g.city_yields(city).production.max(1.0);
        build(&mut g, city, statue, per_turn * (LONG_BUILD_TURNS - 1.0));
        assert_eq!(ai.chop_long_build(&g, 0, city), None);
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            None
        );
        assert_eq!(g.map.tiles[&wood].feature, Some(crate::name!("forest")));
    }

    #[test]
    fn the_space_race_gene_alone_ignores_a_district() {
        let (mut g, mut ai, city, builder, wood) = fixture();
        ai.disable_chop_feeds_the_long_build();
        ai.enable_chop_feeds_the_space_race();

        build(&mut g, city, campus(), 10_000.0);
        assert_eq!(ai.chop_long_build(&g, 0, city), None);
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            None
        );
        assert_eq!(g.map.tiles[&wood].feature, Some(crate::name!("forest")));

        build(&mut g, city, satellite(), 10_000.0);
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            Some(true)
        );
        assert_eq!(g.map.tiles[&wood].feature, None, "the Forest is cleared");
    }

    #[test]
    fn a_builder_on_a_forest_clears_it_into_a_space_project() {
        let (mut g, mut ai, city, builder, wood) = fixture();
        build(&mut g, city, satellite(), 10_000.0);
        let before = g.cities[&city].production;
        let payout = ai.chop_production_payout(&g, 0, wood, "chop_woods");
        assert!(payout > 0.0);
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            Some(true)
        );
        assert_eq!(g.map.tiles[&wood].feature, None, "the Forest is cleared");
        assert_eq!(
            g.cities[&city].production,
            before + payout,
            "and the project is paid what the engine priced the Forest at"
        );
    }

    #[test]
    fn a_builder_walks_six_tiles_for_the_space_race_and_three_for_a_district() {
        let (mut g, mut ai, city, _, wood) = fixture();
        build(&mut g, city, satellite(), 10_000.0);
        let away = (10, 5);
        assert!(g.wdist(away, wood) > LONG_BUILD_RADIUS);
        assert!(g.wdist(away, wood) <= SPACE_RACE_RADIUS);
        let builder = g.spawn_test_unit("builder", 0, away);
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            Some(true)
        );
        assert_ne!(g.units[&builder].pos, away, "it set off for the Forest");
        assert_eq!(ai.builder_targets[&builder], wood);

        build(&mut g, city, campus(), 10_000.0);
        assert_eq!(
            ai.best_long_build_chop(&g, 0, away, GrandStrategy::Science),
            None,
            "a district is not worth a walk across the empire"
        );
    }

    /// The two floors, read off the fixture's own numbers so the test holds at
    /// any game speed and any payout rule.
    #[test]
    fn a_district_is_cleared_for_only_when_it_is_long_and_the_clearing_saves_turns() {
        let (mut g, ai, city, builder, wood) = fixture();
        let from = g.units[&builder].pos;
        let payout = ai.chop_production_payout(&g, 0, wood, "chop_woods");

        // A long district: the clearing qualifies exactly when it saves
        // enough turns of this city's own output.
        build(&mut g, city, campus(), 10_000.0);
        let per_turn = g.city_yields(city).production.max(1.0);
        owe(&mut g, city, LONG_BUILD_TURNS * per_turn + 1.0);
        let long = ai.chop_long_build(&g, 0, city).expect("a long build");
        assert!(!long.space_race);
        assert_eq!(
            ai.best_long_build_chop(&g, 0, from, GrandStrategy::Science)
                .is_some(),
            payout / per_turn >= LONG_BUILD_TURNS_SAVED
        );

        // A district this city finishes in two turns keeps its Forest.
        owe(&mut g, city, 2.0 * per_turn + 0.5);
        assert_eq!(ai.chop_long_build(&g, 0, city), None);
        assert_eq!(
            ai.best_long_build_chop(&g, 0, from, GrandStrategy::Science),
            None
        );

        // The same two turns left on a space project still qualify.
        build(&mut g, city, satellite(), 10_000.0);
        let per_turn = g.city_yields(city).production.max(1.0);
        owe(&mut g, city, 2.0 * per_turn + 0.5);
        assert!(ai.chop_long_build(&g, 0, city).unwrap().space_race);
        assert!(ai
            .best_long_build_chop(&g, 0, from, GrandStrategy::Science)
            .is_some());
    }

    #[test]
    fn a_build_that_finishes_this_turn_is_not_cleared_for() {
        let (mut g, mut ai, city, builder, wood) = fixture();
        build(&mut g, city, satellite(), 10_000.0);
        let per_turn = g.city_yields(city).production;
        owe(&mut g, city, per_turn * 0.5);
        assert_eq!(ai.chop_long_build(&g, 0, city), None);
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            None
        );
        assert_eq!(g.map.tiles[&wood].feature, Some(crate::name!("forest")));
    }

    #[test]
    fn units_and_buildings_are_not_long_builds() {
        let (mut g, ai, city, _, _) = fixture();
        for item in [
            Item::Unit {
                unit: crate::name!("settler"),
            },
            Item::Building {
                building: crate::name!("monument"),
            },
        ] {
            build(&mut g, city, item, 10_000.0);
            assert_eq!(ai.chop_long_build(&g, 0, city), None);
        }
    }

    #[test]
    fn a_food_only_clearance_does_not_serve_a_long_build() {
        let (mut g, mut ai, city, builder, wood) = fixture();
        build(&mut g, city, satellite(), 10_000.0);
        g.players[0].techs.insert(crate::name!("irrigation"));
        g.map.tiles.get_mut(&wood).unwrap().feature = Some(crate::name!("marsh"));
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            None
        );
        assert_eq!(g.map.tiles[&wood].feature, Some(crate::name!("marsh")));
    }

    #[test]
    fn the_gene_off_is_byte_identical() {
        let (mut g, mut ai, city, builder, wood) = fixture();
        build(&mut g, city, satellite(), 10_000.0);
        ai.disable_chop_feeds_the_long_build();
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            None
        );
        assert_eq!(
            g.map.tiles[&wood].feature,
            Some(crate::name!("forest")),
            "nothing was cleared"
        );
    }

    #[test]
    fn first_pad_calls_the_builders_is_a_native_opt_in_off_in_both_controllers() {
        opt_in_off_in_both_controllers("first-pad-calls-the-builders", |ai| {
            ai.first_pad_calls_the_builders
        });
    }

    /// The native launch board with the only Builder five tiles from the
    /// launch city's Forest and a long launch at the head.
    fn native_walk() -> (Game, AdvancedAi, u32, u32, Pos) {
        let (mut g, ai, city, builder, woods) = native_launch();
        let away = (10, 5);
        assert!(g.wdist(away, woods) > 1 && g.wdist(away, woods) <= SPACE_RACE_RADIUS);
        g.units.get_mut(&builder).unwrap().pos = away;
        build(&mut g, city, satellite(), 10_000.0);
        (g, ai, city, builder, woods)
    }

    /// Live T11 2026-12-08: with `chop-feeds-the-space-race` on, the native
    /// seat sends no Builder to the launch city; the scoped chop waits for
    /// one to be standing on the Forest. The gene walks it there.
    #[test]
    fn a_native_builder_walks_to_the_launch_city_only_with_the_gene() {
        let (mut g, mut ai, _, builder, woods) = native_walk();
        let away = g.units[&builder].pos;
        ai.observe_native_space_chop(&g, 0);
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            None,
            "off, the native seat leaves the walk to the ordinary Builder"
        );
        assert_eq!(g.units[&builder].pos, away);

        ai.enable_first_pad_calls_the_builders();
        ai.observe_native_space_chop(&g, 0);
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            Some(true)
        );
        assert_ne!(g.units[&builder].pos, away, "it set off for the Forest");
        assert_eq!(ai.builder_targets[&builder], woods);
    }

    #[test]
    fn a_native_launch_bonus_can_close_the_walk_window() {
        let (mut g, mut ai, city, builder, _) = native_walk();
        ai.enable_first_pad_calls_the_builders();
        let away = g.units[&builder].pos;
        let production = g.city_yields(city).production.max(1.0);
        owe(&mut g, city, 6.0 * production);
        quote_satellite_turns(&mut g, city, 3.0);
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            None,
            "the host will finish in three turns despite six turns of base Production"
        );
        assert_eq!(g.units[&builder].pos, away);
        assert!(!ai.builder_targets.contains_key(&builder));

        std::sync::Arc::make_mut(&mut g.host_buildable).clear();
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            Some(true),
            "without a quote the ordinary production estimate still applies"
        );
    }

    #[test]
    fn a_short_native_timer_still_allows_the_ready_chop() {
        let (mut g, mut ai, city, builder, woods) = native_launch();
        ai.enable_first_pad_calls_the_builders();
        quote_satellite_turns(&mut g, city, 3.0);
        ai.observe_native_space_chop(&g, 0);
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            None
        );
        let (recipient, uid, _, pos) = ai.native_space_chop_choice(g.turn).unwrap();
        assert_eq!((recipient, uid, pos), (city, builder, woods));
    }

    /// Arrived on the Forest, the Builder clears it into the launch.
    #[test]
    fn a_native_builder_on_the_launch_citys_forest_clears_it() {
        let (mut g, mut ai, city, builder, woods) = native_walk();
        g.units.get_mut(&builder).unwrap().pos = woods;
        ai.enable_first_pad_calls_the_builders();
        let before = g.cities[&city].production;
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            Some(true)
        );
        assert_eq!(g.map.tiles[&woods].feature, None);
        assert!(g.cities[&city].production > before);
    }

    /// A launch nearly done, a city under attack, or no Science target: no
    /// Builder leaves its job.
    #[test]
    fn a_short_launch_a_wounded_city_or_another_target_calls_no_builder() {
        let (mut g, mut ai, city, builder, _) = native_walk();
        ai.enable_first_pad_calls_the_builders();
        let per_turn = g.city_yields(city).production.max(1.0);
        owe(&mut g, city, (FIRST_PAD_WALK_TURNS - 1.0) * per_turn);
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            None
        );
        owe(&mut g, city, 10_000.0);
        g.cities.get_mut(&city).unwrap().hp = 150;
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            None
        );
        g.cities.get_mut(&city).unwrap().hp = 200;
        g.victory_conditions.science = false;
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            None
        );
    }

    /// The first placed Spaceport is the launch city while no pad stands; a
    /// backup pad started beside a standing one is not.
    #[test]
    fn the_first_placed_pad_calls_builders_and_a_backup_pad_does_not() {
        let (mut g, mut ai, city, builder, _) = native_walk();
        ai.enable_first_pad_calls_the_builders();
        let pos = (5, 6);
        let pad = crate::name!("spaceport");
        g.map.tiles.get_mut(&pos).unwrap().district_foundation =
            Some(crate::world::DistrictFoundation {
                district: pad,
                cost: 10_000.0,
            });
        build(
            &mut g,
            city,
            Item::District { district: pad, pos },
            10_000.0,
        );
        let mut first = g.clone();
        assert_eq!(
            ai.clone().chop_feeds_the_long_build_step(
                &mut first,
                0,
                builder,
                GrandStrategy::Science
            ),
            Some(true),
            "the first pad calls the Builder"
        );
        let standing = g.found_city_for(0, (12, 10), None);
        crate::game::install_test_district(&mut g, standing, "spaceport");
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            None,
            "a backup pad does not"
        );
    }

    /// Two Builders never walk to one Forest.
    #[test]
    fn a_second_builder_leaves_a_claimed_forest_alone() {
        let (mut g, mut ai, _, builder, woods) = native_walk();
        ai.enable_first_pad_calls_the_builders();
        let second = g.spawn_test_unit("builder", 0, (10, 6));
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            Some(true)
        );
        assert_eq!(ai.builder_targets[&builder], woods);
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, second, GrandStrategy::Science),
            None
        );
        assert!(!ai.builder_targets.contains_key(&second));
    }

    #[test]
    fn large_no_barbarians_board_arms_space_race_chops_and_full_worked_payout_with_parity() {
        let mut g = Game::new_full(6, 74, 46, 91_516, 150, 0, false);
        g.barb_pid = None;
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.river_edges = [false; 6];
            tile.resource = None;
            tile.improvement = None;
        }
        g.current = 0;
        let founder = g.spawn_test_unit("settler", 0, (5, 5));
        g.apply(0, &Action::FoundCity { unit: founder }).unwrap();
        let city = g.player_city_ids(0)[0];
        let owned = g.cities[&city].owned_tiles.len();
        g.cities.get_mut(&city).unwrap().pop = owned as _;
        g.players[0].techs.insert(crate::name!("mining"));
        g.players[0].techs.insert(crate::name!("rocketry"));
        let wood = (6, 5);
        assert!(g.cities[&city].owned_tiles.contains(&wood));
        g.map.tiles.get_mut(&wood).unwrap().feature = Some(crate::name!("forest"));
        let builder = g.spawn_test_unit("builder", 0, wood);

        // Adaptive (`victory_target = None`) planning seat with all three chop
        // opt-ins OFF and `chop-spares-the-worked-tile` ON (live genome shape).
        let mut ai = AdvancedAi {
            victory_planning: true,
            ..Default::default()
        };
        ai.enable_chop_spares_the_worked_tile();
        assert!(ai.chop_spares(&g, wood), "fixture: the Forest is worked");
        assert!(!ai.chop_feeds_the_space_race && !ai.chop_feeds_the_long_build);
        assert!(!ai.first_pad_calls_the_builders);

        // A Campus district is still ignored.
        build(&mut g, city, campus(), 10_000.0);
        assert_eq!(ai.chop_long_build(&g, 0, city), None);

        // A Space Race project is chopped for full worked-tile payout on a
        // large No-Barbarians planning board.
        build(&mut g, city, satellite(), 10_000.0);
        assert!(ai
            .chop_long_build(&g, 0, city)
            .is_some_and(|b| b.space_race));

        // Parity: frozen rivals (`victory_planning = false`) and barbarian-on
        // boards stay inert when the opt-in genes are off.
        let mut frozen = ai.clone();
        frozen.victory_planning = false;
        assert_eq!(frozen.chop_long_build(&g, 0, city), None);
        assert_eq!(
            frozen.chop_feeds_the_long_build_step(
                &mut g.clone(),
                0,
                builder,
                GrandStrategy::Science
            ),
            None
        );

        let mut with_barbs = g.clone();
        with_barbs.barb_pid = Some(9);
        assert_eq!(ai.chop_long_build(&with_barbs, 0, city), None);

        // Native live host: an Adaptive seat committed to the Space Race calls
        // a Builder 5 tiles away even with `first-pad-calls-the-builders` off.
        let mut native = g.clone();
        native.turn = 150;
        native.players[0]
            .science_projects
            .insert("launch_earth_satellite".into());
        std::sync::Arc::make_mut(&mut native.host_observed).insert(wood);
        let away = (10, 5);
        native.units.get_mut(&builder).unwrap().pos = away;
        let mut native_ai = ai.clone();
        assert_eq!(
            native_ai.chop_feeds_the_long_build_step(
                &mut native,
                0,
                builder,
                GrandStrategy::Science
            ),
            Some(true)
        );
        assert_eq!(native_ai.builder_targets[&builder], wood);

        // Simulator execution clears the worked Forest straight into the launch.
        let before = g.cities[&city].production;
        assert_eq!(
            ai.chop_feeds_the_long_build_step(&mut g, 0, builder, GrandStrategy::Science),
            Some(true)
        );
        assert_eq!(g.map.tiles[&wood].feature, None);
        assert!(g.cities[&city].production > before);
    }
}
