//! `chop-for-expansion`: a Builder turns a forest into a Settler.
//!
//! ## The premise this gene corrects
//!
//! [`super::expansion_scales_with_difficulty`] raises the empire's city target
//! with the difficulty rung, because from Emperor upward every rival opens
//! with free Settlers and every rival yield is scaled per city. Its own note
//! records the human answer to that field as *"eight to twelve cities by turn
//! 100, funded by the expansion policy cards and by Builder chops"*, and then
//! records the chop leg as unavailable:
//!
//! > **Chops: unavailable, and not invented here.** … **This simulator has no
//! > harvest.** `grep -n 'harvest\|chop' src/game.rs` returns three lines and
//! > all three are the reasoning-log sense of the word.
//!
//! ⚠⚠ **That grep was reading the wrong file, and the conclusion is wrong.**
//! The action layer had been carved out of `src/game.rs` into
//! `src/game/actions.rs` by `#2668` before that note was written, so the grep
//! found only the leftovers. This engine has modelled feature removal and
//! resource harvesting the whole time:
//! [`Game::builder_operations`] offers `chop_woods`, `chop_rainforest`,
//! `clear_marsh`, `harvest_resource` and `plant_woods`;
//! `Game::do_builder_operation` executes them, pays the shipped
//! `Feature_Removes` and `Resource_Harvests` bases scaled by the player's
//! progress, the game speed and Magnus' `harvest_pct`, honours the Deforestation Treaty, spends the
//! charge and retires the Builder — and `Action::Improve` already carries
//! them, so `legal_actions_within` enumerates every one.
//!
//! ⚠⚠ **What was actually missing is a caller.** Before this gene, `chop_woods`
//! and `harvest_resource` appeared **nowhere** in the 69,000 lines of
//! `src/ai.rs` and `src/ai/advanced/`, and `builder_operations` had no caller
//! outside the engine's own enumeration, its executor and two tests. The
//! empire has never chopped a single tile in any recorded game — not because
//! the rule is missing, but because no controller ever asks for it.
//!
//! ## Why a Builder never stumbles onto one either
//!
//! [`AdvancedAi::advanced_builder_step`] decides from
//! `worthwhile_improvements`, which ranks *improvements* — the rows of
//! `data/improvements.json`. A builder operation is not an improvement and
//! never appears in that list, at the tile the Builder stands on or anywhere
//! in the empire-wide sweep that chooses where it walks next. So a chop could
//! only ever happen by accident, and the sweep is exactly where this
//! controller has been caught before: the note above the same sweep records
//! that a pillaged tile was invisible to it, so *"the Builder had to wander
//! onto it by accident"* while `has_builder_work` counted the very same tile.
//!
//! This gene therefore has two legs, and it needs both. Seeing a chop is
//! worth nothing if the Builder is never sent to one.
//!
//! ## What the gene does
//!
//! One errand, with a deadline it did not invent: a city of ours is building
//! a Settler right now.
//!
//! 1. **Act.** Standing on a qualifying tile, the Builder chops it.
//! 2. **Walk.** Otherwise the best qualifying tile within
//!    [`CHOP_ERRAND_RADIUS`] becomes the destination, through the same
//!    barbarian-safe stepper every other Builder errand uses.
//!
//! A tile qualifies when all of these hold:
//!
//! - [`Game::builder_operations`] offers a **feature removal or a harvest**
//!   there for us (`plant_woods` is excluded: it is the opposite errand);
//! - the operation pays **Production** — a Settler is bought with hammers, so
//!   a Marsh's Food and a Copper's Gold do not serve this errand;
//! - the tile's owning city is **producing a Settler**;
//! - the payout covers at least [`CHOP_MIN_SHARE`] of what that Settler still
//!   has left to pay, so the charge is spent on a real acceleration rather
//!   than on a rounding error;
//! - the chop advances the Settler's completion by at least a turn. Walking
//!   must save more turns than the Builder spends getting there. A chop can
//!   leave overflow for the next build without advancing this Settler.
//!
//! Prefer the most turns saved after travel, then preserve the most valuable
//! improvement, then prefer the nearer tile. A Builder already working on a
//! tile gets to keep it.
//!
//! ## What it deliberately does not do
//!
//! - **It never invents legality.** Every candidate comes from
//!   `Game::builder_operations`, so district sites, wonder tiles, foreign and
//!   unowned land, and a Deforestation Treaty in force are all excluded by the
//!   engine, not by a second opinion here.
//! - **It never chops for anything but a Settler.** Districts, wonders and
//!   buildings are the obvious next errands and every one of them widens the
//!   set of tiles the empire will destroy. Widening is a versioned sibling
//!   (`chop-for-expansion-2`), not an edit to this one.
//! - **It never prices the payout itself.** `Game::builder_operation_payout`
//!   is the function the executor pays from, so the number this gene chooses
//!   on is the number the engine hands over.
//!
//! ⚠ The gene is off by default and every leg is inert while it is off: with
//! the flag clear [`AdvancedAi::chop_for_expansion_step`] returns `None`
//! before reading anything, so a game plays byte-identically.

use super::{Action, AdvancedAi, Game, GrandStrategy, Item, Pos};
use crate::name::Name;
use crate::reasoning::plain;
use crate::think;

/// A chop must cover at least this share of what the Settler still owes.
///
/// An Ancient-era Forest pays 20 Production and a Settler's shipped cost is
/// 80, so the first chop of a game clears this bar with room to spare while a
/// Jungle's 10 Production against a fresh Settler does not.
pub(super) const CHOP_MIN_SHARE: f64 = 0.20;

/// How far a Builder will walk to run this errand, in tiles.
///
/// A Settler is a short deadline, and a Builder that crosses the empire for a
/// chop arrives after the Settler has already been paid for. Three rings is
/// about two turns for a Builder with two movement.
pub(super) const CHOP_ERRAND_RADIUS: i32 = 3;

/// The builder operations this errand will run: feature removal and harvest.
///
/// `plant_woods` is the opposite errand and is never one of these.
pub(super) const CHOP_OPERATIONS: [&str; 4] = [
    "chop_woods",
    "chop_rainforest",
    "clear_marsh",
    "harvest_resource",
];

/// One qualifying tile, ranked.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct ChopCandidate {
    pub(super) pos: Pos,
    pub(super) payout: f64,
    /// What the ordinary Builder ranking thinks this tile is worth improved.
    /// Lower is a cheaper tile to spend, and breaks a tie on turns saved.
    pub(super) improvement_value: f64,
    pub(super) distance: i32,
    /// Turns by which the Settler starts earlier, less Builder travel.
    net_turns: u32,
}

struct SettlerBuild {
    remaining: f64,
    production: f64,
    turns: u32,
}

impl SettlerBuild {
    /// Production continues while the Builder walks. Even a chop that pays
    /// the balance in full can only finish the unit at the end of that turn.
    fn net_turns(&self, payout: f64, walk: u32) -> u32 {
        let after = ((self.remaining - payout) / self.production).ceil() as u32;
        let finish = after.max(walk + 1);
        self.turns.saturating_sub(finish).saturating_sub(walk)
    }
}

impl AdvancedAi {
    /// The Production a builder operation on `pos` would pay, or zero.
    ///
    /// Reads `Game::builder_operation_payout`, the same function the executor
    /// pays from, and keeps only the Production rows: this errand exists to
    /// buy a Settler, and a Settler is bought with hammers.
    pub(super) fn chop_production_payout(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        operation: &str,
    ) -> f64 {
        let payout: f64 = g
            .builder_operation_payout(pid, pos, operation)
            .into_iter()
            .filter(|(yield_type, _)| yield_type == "production")
            .map(|(_, amount)| amount)
            .sum();
        // Asked only of a tile that would pay: the citizen plan is not free.
        if payout > 0.0 && self.chop_spares(g, pos) {
            return 0.0;
        }
        payout
    }

    /// `chop-spares-the-worked-tile`: whether the owning city's citizen plan
    /// works `pos` now, so that clearing it would cost a city yield at once.
    ///
    /// Every chop errand prices its tiles through
    /// [`Self::chop_production_payout`], which reads this first and prices a
    /// spared tile at nothing, so the Settler errand, the long-build errand
    /// and the Builder purchase all skip it without a rule of their own.
    ///
    /// Why: five paired Deity reads on 2026-11-10 put every chop errand at
    /// flat or worse, with the loss arriving in the mid-game economy (cities
    /// at turn 125 down 1.2, science down 15 to 25 by turn 150) after a small
    /// early gain. A Forest pays 10 to 20 Production once on Online speed and
    /// a worked Forest pays one or two every turn, so the errand loses on
    /// exactly the tiles a small city is working; a Forest nobody works costs
    /// nothing to clear today. The errands rank by payout and improvement
    /// value and never asked which kind they were clearing.
    ///
    /// `false` with the gene off, before anything is read.
    pub(super) fn chop_spares(&self, g: &Game, pos: Pos) -> bool {
        self.chop_spares_the_worked_tile
            && g.map
                .get(pos)
                .and_then(|tile| tile.owner_city)
                .is_some_and(|cid| g.city_citizen_plan(cid).worked_tiles.contains(&pos))
    }

    /// Match the turn processor, including Colonization and other Settler
    /// bonuses. A shorter host quote is a deadline, even if our model says
    /// there is time. Recompute remaining work after each Builder acts.
    fn chop_settler_build(g: &Game, pid: usize, cid: u32) -> Option<SettlerBuild> {
        let city = g.cities.get(&cid)?;
        if city.owner != pid || city.pop < 2 {
            return None;
        }
        let item = city.queue.first()?;
        match item {
            Item::Unit { unit } if unit == "settler" => {}
            _ => return None,
        }
        let remaining = g.item_remaining_cost_for_city(pid, cid, item);
        let production = g.city_yields(cid).production * g.item_prod_mult(pid, cid, Some(item));
        if production <= 0.0 || remaining <= production {
            return None;
        }
        let modeled = (remaining / production).ceil();
        let turns = g
            .host_production_turns(cid, item)
            .filter(|t| t.is_finite() && *t > 0.0)
            .map_or(modeled, |t| modeled.min(t.ceil())) as u32;
        (turns > 1).then_some(SettlerBuild {
            remaining,
            production,
            turns,
        })
    }

    /// Every tile this errand would accept, unranked.
    ///
    /// Legality is never decided here: each candidate is an operation
    /// `Game::builder_operations` already offered for this seat on that tile.
    pub(super) fn chop_candidates(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        strategy: GrandStrategy,
    ) -> Vec<ChopCandidate> {
        let mut found: Vec<ChopCandidate> = Vec::new();
        let from = g.units[&uid].pos;
        let mut arrivals = None;
        for cid in g.player_city_ids(pid) {
            let Some(build) = Self::chop_settler_build(g, pid, cid) else {
                continue;
            };
            for pos in &g.cities[&cid].owned_tiles {
                let distance = g.wdist(from, *pos);
                if distance > CHOP_ERRAND_RADIUS || self.conversion_preserves_woods(g, *pos) {
                    continue;
                }
                let payout = g
                    .builder_operations(pid, *pos)
                    .into_iter()
                    .filter(|operation| CHOP_OPERATIONS.contains(&operation.as_str()))
                    .map(|operation| self.chop_production_payout(g, pid, *pos, &operation))
                    .fold(0.0_f64, f64::max);
                if payout <= 0.0 || payout < build.remaining * CHOP_MIN_SHARE {
                    continue;
                }
                let walk = if *pos == from {
                    0
                } else {
                    if build.net_turns(payout, 0) == 0
                        || !g.can_stop(uid, *pos)
                        || self.builder_targets.iter().any(|(other, target)| {
                            *other != uid && target == pos && g.units.contains_key(other)
                        })
                        || self
                            .builder_avoid
                            .get(&uid)
                            .is_some_and(|(tile, until)| tile == pos && g.turn < *until)
                    {
                        continue;
                    }
                    // At most one movement search, shared by every tile that
                    // cleared the payout floor. The operation needs movement
                    // left on arrival. Beyond today's reach, budget a turn per
                    // hex and check again after each step.
                    arrivals
                        .get_or_insert_with(|| g.approach_arrivals(uid))
                        .iter()
                        .find(|(at, _)| at == pos)
                        .map_or(distance as u32, |(_, left)| u32::from(*left <= 0.0))
                };
                let net_turns = build.net_turns(payout, walk);
                if net_turns == 0 {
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
                found.push(ChopCandidate {
                    pos: *pos,
                    payout,
                    improvement_value,
                    distance,
                    net_turns,
                });
            }
        }
        found
    }

    /// The candidate this errand takes: most turns saved, then the tile the
    /// empire can most afford to spend, then the nearest, then the lowest
    /// position so two identical boards choose identically.
    pub(super) fn best_chop_candidate(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        strategy: GrandStrategy,
    ) -> Option<ChopCandidate> {
        self.chop_candidates(g, pid, uid, strategy)
            .into_iter()
            .min_by(|left, right| {
                right
                    .net_turns
                    .cmp(&left.net_turns)
                    .then(left.improvement_value.total_cmp(&right.improvement_value))
                    .then(left.distance.cmp(&right.distance))
                    .then(left.pos.cmp(&right.pos))
            })
    }

    /// The errand. `None` means it did not apply and the ordinary Builder
    /// decision runs untouched; `Some(acted)` is this Builder's whole turn.
    pub(super) fn chop_for_expansion_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        strategy: GrandStrategy,
    ) -> Option<bool> {
        if !self.chop_for_expansion {
            return None;
        }
        let from = g.units.get(&uid)?.pos;
        let best = self.best_chop_candidate(g, pid, uid, strategy)?;
        if best.pos == from {
            let operation = g
                .builder_operations(pid, from)
                .into_iter()
                .filter(|operation| CHOP_OPERATIONS.contains(&operation.as_str()))
                .max_by(|left, right| {
                    self.chop_production_payout(g, pid, from, left)
                        .total_cmp(&self.chop_production_payout(g, pid, from, right))
                        .then(right.cmp(left))
                })?;
            think!(self.journal(), Expansion, Detail,
                   "Clearing {} at {from:?} for the Settler", plain(&operation);
                   "it pays {:.0} production and saves an estimated {} turn(s)",
                   best.payout, best.net_turns; from);
            // ⚠ The Builder is retired by the engine when this spends its last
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
        let stepped = if self.builder_reach_safety_on() {
            self.builder_step_out_of_reach(g, pid, uid, best.pos)
        } else {
            self.builder_step_toward_barbarian_safe(g, pid, uid, best.pos)
        };
        // A destination we cannot step toward must not eat the turn: falling
        // through lets the ordinary Builder decision run, exactly as the
        // shipped sweep does when its own target is unreachable.
        if stepped {
            self.builder_targets.insert(uid, best.pos);
        }
        stepped.then_some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::*;
    use crate::ai::VictoryTarget;

    /// A capital at (5,5), a Builder beside it, Mining in hand so `chop_woods`
    /// is offered, and a Forest on an owned tile.
    fn fixture() -> (Game, AdvancedAi, u32, u32, Pos) {
        let mut g = Game::new_full(2, 24, 16, 91_515, 150, 0, false);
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
        ai.enable_chop_for_expansion();
        (g, ai, city, builder, wood)
    }

    /// Put a Settler at the head of the city's queue with nothing paid in.
    fn build_a_settler(g: &mut Game, city: u32) {
        let settler = Item::Unit {
            unit: crate::name!("settler"),
        };
        let city = g.cities.get_mut(&city).unwrap();
        city.queue = vec![settler];
        city.production = 0.0;
    }

    #[test]
    fn chop_for_expansion_is_a_native_opt_in_off_in_both_controllers() {
        opt_in_off_in_both_controllers("chop-for-expansion", |ai| ai.chop_for_expansion);
    }

    /// The premise the gene exists to correct: the engine has always offered
    /// the operation and always paid for it.
    #[test]
    fn the_engine_offers_and_pays_for_a_chop() {
        let (g, _, _, _, wood) = fixture();
        assert!(
            g.builder_operations(0, wood)
                .iter()
                .any(|operation| operation == "chop_woods"),
            "the engine offers chop_woods on an owned Forest with Mining in hand"
        );
        let payout = g.builder_operation_payout(0, wood, "chop_woods");
        assert_eq!(
            payout,
            vec![(
                "production".to_string(),
                (20.0 * g.builder_harvest_scale(0)).floor()
            )],
            "the shipped Feature_Removes base for Forest, grown by progress and speed"
        );
        assert!(payout[0].1 >= 10.0, "never below the Online-speed base");
    }

    /// The gap the gene closes: the ordinary Builder ranking cannot see one.
    #[test]
    fn the_ordinary_builder_ranking_cannot_see_a_chop() {
        let (g, ai, _, _, wood) = fixture();
        let improvements = ai.worthwhile_improvements(&g, 0, wood, GrandStrategy::Expansion);
        assert!(
            !improvements
                .iter()
                .any(|improvement| CHOP_OPERATIONS.contains(&improvement.as_str())),
            "a builder operation is not an improvement, so it is never ranked"
        );
    }

    #[test]
    fn a_builder_on_a_forest_chops_it_for_the_settler() {
        let (mut g, mut ai, city, builder, wood) = fixture();
        build_a_settler(&mut g, city);
        let payout = ai.chop_production_payout(&g, 0, wood, "chop_woods");
        assert_eq!(
            ai.chop_for_expansion_step(&mut g, 0, builder, GrandStrategy::Expansion),
            Some(true)
        );
        assert_eq!(g.map.tiles[&wood].feature, None, "the Forest is cleared");
        assert_eq!(
            g.cities[&city].production, payout,
            "and the Settler is paid what the engine priced the Forest at"
        );
    }

    #[test]
    fn a_builder_walks_to_the_chop_it_is_not_standing_on() {
        let (mut g, mut ai, city, nearby, _) = fixture();
        g.remove_unit(nearby);
        build_a_settler(&mut g, city);
        let away = (4, 4);
        let builder = g.spawn_test_unit("builder", 0, away);
        assert_eq!(
            ai.chop_for_expansion_step(&mut g, 0, builder, GrandStrategy::Expansion),
            Some(true)
        );
        assert_ne!(g.units[&builder].pos, away, "it set off for the Forest");
        assert_eq!(ai.builder_targets[&builder], (6, 5));
    }

    #[test]
    fn a_smaller_chop_here_can_beat_a_bigger_one_too_late() {
        let (mut g, mut ai, city, builder, here) = fixture();
        let away = (5, 6);
        g.players[0].techs.insert(crate::name!("bronze_working"));
        g.map.tiles.get_mut(&here).unwrap().feature = Some(crate::name!("jungle"));
        g.map.tiles.get_mut(&away).unwrap().feature = Some(crate::name!("forest"));
        build_a_settler(&mut g, city);
        let cost = g.item_cost_for_city(0, city, &g.cities[&city].queue[0]);
        g.cities.get_mut(&city).unwrap().production = cost - 2.1 * g.city_yields(city).production;
        let small = ai.chop_production_payout(&g, 0, here, "chop_rainforest");
        assert!(small > 0.0 && small < ai.chop_production_payout(&g, 0, away, "chop_woods"));
        assert_eq!(
            ai.chop_for_expansion_step(&mut g, 0, builder, GrandStrategy::Expansion),
            Some(true)
        );
        assert_eq!(g.map.tiles[&here].feature, None);
        assert_eq!(g.map.tiles[&away].feature, Some(crate::name!("forest")));
    }

    #[test]
    fn no_settler_in_production_is_no_errand() {
        let (mut g, mut ai, city, builder, _) = fixture();
        g.cities.get_mut(&city).unwrap().queue = vec![Item::Unit {
            unit: crate::name!("warrior"),
        }];
        assert_eq!(
            ai.chop_for_expansion_step(&mut g, 0, builder, GrandStrategy::Expansion),
            None,
            "the errand has no deadline, so the ordinary decision runs"
        );
    }

    /// Overflow is not a reason to spend a charge on this Settler.
    #[test]
    fn a_settler_finishing_this_turn_is_not_chopped_for() {
        let (mut g, mut ai, city, builder, _) = fixture();
        build_a_settler(&mut g, city);
        let cost = g.item_cost_for_city(
            0,
            city,
            &Item::Unit {
                unit: crate::name!("settler"),
            },
        );
        g.cities.get_mut(&city).unwrap().production = cost - 1.0;
        assert_eq!(
            ai.chop_for_expansion_step(&mut g, 0, builder, GrandStrategy::Expansion),
            None
        );
    }

    #[test]
    fn colonization_can_finish_the_settler_without_a_charge() {
        let (mut g, mut ai, city, builder, wood) = fixture();
        build_a_settler(&mut g, city);
        let settler = &g.cities[&city].queue[0];
        let base = g.city_yields(city).production;
        let cost = g.item_cost_for_city(0, city, settler);
        g.cities.get_mut(&city).unwrap().production = cost - 1.25 * base;
        let choose = |g: &Game| ai.best_chop_candidate(g, 0, builder, GrandStrategy::Expansion);
        assert!(choose(&g).is_some());
        g.players[0].policies.insert(crate::name!("colonization"));
        assert!(choose(&g).is_none());
        let charges = g.units[&builder].charges;
        assert_eq!(
            ai.chop_for_expansion_step(&mut g, 0, builder, GrandStrategy::Expansion),
            None
        );
        assert_eq!(g.units[&builder].charges, charges);
        assert_eq!(g.map.tiles[&wood].feature, Some(crate::name!("forest")));
    }

    #[test]
    fn a_one_turn_host_quote_closes_the_errand_but_a_missing_quote_does_not() {
        let (mut g, ai, city, builder, _) = fixture();
        build_a_settler(&mut g, city);
        let key = Game::production_block_key(&g.cities[&city].queue[0]);
        for (turns, allowed) in [(Some(1.0), false), (Some(-1.0), true), (None, true)] {
            std::sync::Arc::make_mut(&mut g.host_buildable)
                .entry(city)
                .or_default()
                .insert(
                    key.clone(),
                    crate::game::HostMenuEntry { cost: None, turns },
                );
            assert_eq!(
                ai.best_chop_candidate(&g, 0, builder, GrandStrategy::Expansion)
                    .is_some(),
                allowed
            );
        }
    }

    #[test]
    fn the_charge_must_advance_completion_after_walking() {
        let build = SettlerBuild {
            remaining: 20.0,
            production: 10.0,
            turns: 2,
        };
        assert_eq!(build.net_turns(4.0, 0), 0, "20% still leaves two turns");
        assert_eq!(build.net_turns(20.0, 0), 1, "overflow buys no extra turn");
        assert_eq!(build.net_turns(20.0, 1), 0, "too late to advance it");
        assert_eq!(
            SettlerBuild {
                remaining: 40.0,
                turns: 4,
                ..build
            }
            .net_turns(20.0, 1),
            1
        );
    }

    #[test]
    fn an_exhausted_arrival_is_too_late_for_a_two_turn_settler() {
        let (mut g, mut ai, city, nearby, wood) = fixture();
        g.remove_unit(nearby);
        let builder = g.spawn_test_unit("builder", 0, (6, 4));
        build_a_settler(&mut g, city);
        let cost = g.item_cost_for_city(0, city, &g.cities[&city].queue[0]);
        g.cities.get_mut(&city).unwrap().production = cost - 1.5 * g.city_yields(city).production;
        assert!(g.approach_arrivals(builder).contains(&(wood, 0.0)));
        assert_eq!(
            ai.chop_for_expansion_step(&mut g, 0, builder, GrandStrategy::Expansion),
            None
        );
        assert!(!ai.builder_targets.contains_key(&builder));
        assert_eq!(g.units[&builder].pos, (6, 4));
        g.units.get_mut(&builder).unwrap().moves_left = 3.0;
        assert!(g
            .approach_arrivals(builder)
            .iter()
            .any(|(pos, left)| *pos == wood && *left > 0.0));
        assert!(ai
            .best_chop_candidate(&g, 0, builder, GrandStrategy::Expansion)
            .is_some());
    }

    #[test]
    fn the_first_builders_chop_can_close_the_deadline_for_the_second() {
        let (mut g, mut ai, city, first, here) = fixture();
        let other = (5, 6);
        g.map.tiles.get_mut(&other).unwrap().feature = Some(crate::name!("forest"));
        let second = g.spawn_test_unit("builder", 0, other);
        build_a_settler(&mut g, city);
        let cost = g.item_cost_for_city(0, city, &g.cities[&city].queue[0]);
        g.cities.get_mut(&city).unwrap().production = cost - 1.5 * g.city_yields(city).production;
        let charges = g.units[&second].charges;
        assert!(ai
            .best_chop_candidate(&g, 0, second, GrandStrategy::Expansion)
            .is_some());
        assert_eq!(
            ai.chop_for_expansion_step(&mut g, 0, first, GrandStrategy::Expansion),
            Some(true)
        );
        assert_eq!(g.map.tiles[&here].feature, None);
        // The queue still holds the Settler until the end of the turn.
        assert!(!g.cities[&city].queue.is_empty());
        assert_eq!(
            ai.chop_for_expansion_step(&mut g, 0, second, GrandStrategy::Expansion),
            None
        );
        assert_eq!(g.units[&second].charges, charges);
        assert_eq!(g.map.tiles[&other].feature, Some(crate::name!("forest")));
    }

    #[test]
    fn a_chop_does_not_send_two_builders_after_one_forest() {
        let (mut g, mut ai, city, nearby, wood) = fixture();
        build_a_settler(&mut g, city);
        let second = g.spawn_test_unit("builder", 0, (6, 4));
        let choose = |ai: &AdvancedAi, g: &Game| {
            ai.best_chop_candidate(g, 0, second, GrandStrategy::Expansion)
        };
        assert!(choose(&ai, &g).is_none(), "occupied");
        g.remove_unit(nearby);
        let first = g.spawn_test_unit("builder", 0, (4, 5));
        ai.builder_targets.insert(first, wood);
        assert!(choose(&ai, &g).is_none(), "reserved");
        g.remove_unit(first);
        assert!(choose(&ai, &g).is_some(), "the reservation expired");
        ai.builder_avoid.insert(second, (wood, g.turn + 1));
        assert!(choose(&ai, &g).is_none(), "parked");
        g.turn += 1;
        assert!(choose(&ai, &g).is_some());
    }

    /// A payout too small to matter is not worth a Builder charge.
    #[test]
    fn a_chop_below_the_share_floor_is_refused() {
        let (mut g, ai, city, builder, _) = fixture();
        build_a_settler(&mut g, city);
        // 20 Production against a 400-cost item is 5%, under the 20% floor.
        g.cities.get_mut(&city).unwrap().queue = vec![Item::Unit {
            unit: crate::name!("settler"),
        }];
        g.cities.get_mut(&city).unwrap().production = 0.0;
        let wood = g.units[&builder].pos;
        let remaining = ai.chop_production_payout(&g, 0, wood, "chop_woods") / CHOP_MIN_SHARE + 1.0;
        assert!(
            AdvancedAi::chop_settler_build(&g, 0, city)
                .unwrap()
                .remaining
                < remaining,
            "the fixture's Settler is inside the floor, so the gene fires"
        );
        assert!(ai
            .best_chop_candidate(&g, 0, builder, GrandStrategy::Expansion)
            .is_some());
        // Now make the same Settler far too expensive for one Forest.
        g.cities.get_mut(&city).unwrap().production = -1_000.0;
        assert_eq!(
            ai.best_chop_candidate(&g, 0, builder, GrandStrategy::Expansion),
            None,
            "20 Production is a rounding error against that shortfall"
        );
    }

    #[test]
    fn a_food_only_clearance_does_not_serve_a_settler() {
        let (mut g, mut ai, city, builder, wood) = fixture();
        build_a_settler(&mut g, city);
        g.players[0].techs.insert(crate::name!("irrigation"));
        g.map.tiles.get_mut(&wood).unwrap().feature = Some(crate::name!("marsh"));
        assert!(
            g.builder_operations(0, wood)
                .iter()
                .any(|operation| operation == "clear_marsh"),
            "the engine still offers the operation"
        );
        assert_eq!(
            ai.chop_for_expansion_step(&mut g, 0, builder, GrandStrategy::Expansion),
            None,
            "but Marsh pays Food and a Settler is bought with hammers"
        );
    }

    #[test]
    fn chop_spares_the_worked_tile_is_a_native_opt_in_off_in_both_controllers() {
        opt_in_off_in_both_controllers("chop-spares-the-worked-tile", |ai| {
            ai.chop_spares_the_worked_tile
        });
    }

    /// A Forest the citizen plan works is left standing, and one it does not
    /// work is cleared, whichever the fixture's two citizens chose.
    #[test]
    fn a_worked_forest_is_spared_and_an_idle_one_is_cleared() {
        let (mut g, mut ai, city, builder, wood) = fixture();
        build_a_settler(&mut g, city);
        ai.enable_chop_spares_the_worked_tile();
        let worked = g.city_citizen_plan(city).worked_tiles.contains(&wood);
        assert_eq!(ai.chop_spares(&g, wood), worked);
        let step = ai.chop_for_expansion_step(&mut g, 0, builder, GrandStrategy::Expansion);
        if worked {
            assert_eq!(step, None, "the only Forest is worked: no errand");
            assert_eq!(g.map.tiles[&wood].feature, Some(crate::name!("forest")));
        } else {
            assert_eq!(step, Some(true));
            assert_eq!(
                g.map.tiles[&wood].feature, None,
                "the idle Forest is cleared"
            );
        }
    }

    /// A city with a citizen for every tile it owns works the Forest, so the
    /// gene prices it at nothing; with the gene off the price is unchanged.
    #[test]
    fn a_fully_worked_city_keeps_its_forest() {
        let (mut g, mut ai, city, builder, wood) = fixture();
        build_a_settler(&mut g, city);
        let owned = g.cities[&city].owned_tiles.len();
        g.cities.get_mut(&city).unwrap().pop = owned as _;
        assert!(
            g.city_citizen_plan(city).worked_tiles.contains(&wood),
            "fixture: every owned tile has a citizen"
        );
        let plain = ai.chop_production_payout(&g, 0, wood, "chop_woods");
        assert!(plain > 0.0, "gene off: the worked Forest keeps its price");

        ai.enable_chop_spares_the_worked_tile();
        assert!(ai.chop_spares(&g, wood));
        assert_eq!(ai.chop_production_payout(&g, 0, wood, "chop_woods"), 0.0);
        assert_eq!(
            ai.chop_for_expansion_step(&mut g, 0, builder, GrandStrategy::Expansion),
            None
        );
        assert_eq!(g.map.tiles[&wood].feature, Some(crate::name!("forest")));
    }

    #[test]
    fn the_gene_off_is_byte_identical() {
        let (mut g, mut ai, city, builder, wood) = fixture();
        build_a_settler(&mut g, city);
        ai.disable_chop_for_expansion();
        assert_eq!(
            ai.chop_for_expansion_step(&mut g, 0, builder, GrandStrategy::Expansion),
            None
        );
        assert_eq!(
            g.map.tiles[&wood].feature,
            Some(crate::name!("forest")),
            "nothing was cleared"
        );
    }
}
