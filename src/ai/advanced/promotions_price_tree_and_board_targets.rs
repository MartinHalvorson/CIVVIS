//! `promotions-price-tree-and-board-targets`: upgrade unit promotion selection
//! across military classes using visible board state and 1-tier promotion-tree
//! lookahead.
//!
//! Why:
//! - In `AdvancedAi::promotion_value`, unmatched effect keys fall through to a
//!   flat `* 2.0` weight, which breaks several promotions:
//!   - Naval Raider `boarding` (`gold_from_naval_kill_pct: 100` -> 200.0) and
//!     `loot` (`coastal_raid_gold: 50` -> 100.0) outscore Tier-4 `wolfpack`
//!     (+1 attack, 70.0), `homing_torpedoes`, and `silent_running`.
//!   - Bomber `torpedo_bomber` (`air_vs_naval: 17` -> 34.0) always beats
//!     `close_air_support` (`air_vs_land: 12` -> 24.0) even on pure land wars
//!     with zero visible enemy ships.
//!   - `heal_after_attack` (`tactical_maintenance`), `heal_on_patrol`
//!     (`ground_crews`), `air_pillage_at_low_health` (`superfortress`), and
//!     `pillage_cost` (`depredation`, 1-MP pillaging) are underpriced.
//! - `promotion_value` also has no 1-tier promotion-tree lookahead, so Tier-1
//!   picks ignore the stronger Tier-2 branch they unlock (e.g., `caparison` ->
//!   `depredation`, `crew_weapons` -> `shells`, `bombardment` ->
//!   `rolling_barrage`), and Recon Tier-1 (`alpine` vs `ranger`) ignores local
//!   visible Hills vs Woods/Rainforest terrain.
//!
//! Uses only visible/explored board state (`Game::unit_visible_to`,
//! `Game::player_visibility`, `Player::explored`) and rules data
//! (`Rules::promotions`). Opt-in; off by default; `self.plays_planning_rules()`
//! gated.

use super::*;

#[derive(Clone, Copy)]
struct PromotionBoardCtx {
    visible_enemy_navy: bool,
    visible_enemy_air: bool,
    enemy_walls: bool,
}

impl AdvancedAi {
    /// Summarize visible enemy force composition for promotion scoring without
    /// reading fogged units or hidden state.
    fn visible_enemy_promotion_context(
        g: &Game,
        pid: usize,
        target_city: Option<u32>,
    ) -> PromotionBoardCtx {
        let mut visible_enemy_navy = false;
        let mut visible_enemy_air = false;
        let mut enemy_walls = false;

        let visible = g.player_visibility(pid);
        for (&uid, u) in &g.units {
            if u.owner == pid {
                continue;
            }
            let hostile = g.is_at_war(pid, u.owner)
                || g.players.get(u.owner).is_some_and(|p| {
                    p.alive && p.is_major() && g.players[pid].met.contains(&u.owner)
                });
            if !hostile || !g.unit_visible_to(uid, pid) {
                continue;
            }
            let Some(spec) = g.rules.units.get(&u.kind) else {
                continue;
            };
            if spec.class != "military" {
                continue;
            }
            match spec.domain.as_deref() {
                Some("sea") => visible_enemy_navy = true,
                Some("air") => visible_enemy_air = true,
                _ => {}
            }
        }

        if let Some(cid) = target_city {
            if let Some(city) = g.cities.get(&cid) {
                if city.owner != pid
                    && visible.contains(&city.pos)
                    && (city.wall_hp > 0 || g.city_max_wall_hp(city) > 0)
                {
                    enemy_walls = true;
                }
            }
        }
        if !enemy_walls {
            for city in g.cities.values() {
                if city.owner != pid
                    && g.is_at_war(pid, city.owner)
                    && visible.contains(&city.pos)
                    && (city.wall_hp > 0 || g.city_max_wall_hp(city) > 0)
                {
                    enemy_walls = true;
                    break;
                }
            }
        }

        PromotionBoardCtx {
            visible_enemy_navy,
            visible_enemy_air,
            enemy_walls,
        }
    }

    /// Direct effect adjustment for one promotion on top of `promotion_value`,
    /// fixing inflated percentage/gold fallthrough weights and reading visible
    /// board targets.
    fn promotion_direct_adjustment(
        g: &Game,
        pid: usize,
        unit_pos: Pos,
        promo_name: Name,
        strategy: GrandStrategy,
        ctx: PromotionBoardCtx,
    ) -> f64 {
        let Some(spec) = g.rules.promotions.get(&promo_name) else {
            return 0.0;
        };
        let mut delta = 0.0_f64;
        let conquest = strategy == GrandStrategy::Conquest;

        for (effect, &amount) in &spec.effects {
            match effect.as_str() {
                // Fix broken `* 2.0` fallthrough on percentage/gold effects.
                "gold_from_naval_kill_pct" => delta -= 1.85 * amount,
                "coastal_raid_gold" => delta -= 1.70 * amount,
                // Bombers: value land support above naval torpedoes when no
                // enemy navy is visible.
                "air_vs_land" => {
                    delta += if ctx.visible_enemy_navy {
                        0.8 * amount
                    } else {
                        1.6 * amount
                    };
                }
                "air_vs_naval" => {
                    if !ctx.visible_enemy_navy {
                        delta -= 1.5 * amount;
                    }
                }
                // Fighters / bomber defenses vs air threats.
                "vs_air_fighter" | "vs_air_bomber" | "defend_air_fighter" => {
                    if !ctx.visible_enemy_air {
                        delta -= 1.5 * amount;
                    }
                }
                "defend_anti_air" => {
                    delta += 0.6 * amount;
                }
                // High-impact tactical effects previously stuck at `* 2.0`.
                "heal_after_attack" => delta += 28.0 * amount,
                "heal_on_patrol" => delta += 18.0 * amount,
                "air_pillage_at_low_health" => delta += 24.0 * amount,
                "pillage_cost" => {
                    // 1-MP pillaging (`depredation`): huge tempo & healing.
                    delta += (if conquest { 28.0 } else { 20.0 }) * amount;
                }
                "district_melee" => {
                    delta += (if ctx.enemy_walls || conquest {
                        2.2
                    } else {
                        1.4
                    }) * amount;
                }
                "ranged_vs_district" => {
                    if ctx.enemy_walls || conquest {
                        delta += 1.5 * amount;
                    }
                }
                "formation_combat" => delta += 1.4 * amount,
                "heal_enemy_territory" => delta += 2.2 * amount,
                "heal_neutral_territory" => delta += 0.8 * amount,
                _ => {}
            }
        }

        // Recon Tier-1 terrain lookahead: alpine (hills) vs ranger (woods/rainforest)
        // based solely on explored tiles around the unit.
        if promo_name == "alpine" || promo_name == "ranger" {
            let mut hills = 0_u32;
            let mut forest = 0_u32;
            for pos in g.wdisk(unit_pos, 4) {
                if !g.players[pid].explored.contains(&pos) {
                    continue;
                }
                if let Some(tile) = g.map.get(pos) {
                    if tile.hills {
                        hills += 1;
                    }
                    if tile
                        .feature
                        .is_some_and(|f| f == "woods" || f == "rainforest")
                    {
                        forest += 1;
                    }
                }
            }
            if promo_name == "alpine" {
                delta += (hills as f64) * 0.6;
            } else {
                delta += (forest as f64) * 0.6;
            }
        }

        delta
    }

    /// Score a candidate promotion including direct board adjustments and
    /// 1-tier promotion-tree lookahead (`requires` graph in `Rules::promotions`).
    pub(super) fn promotion_tree_and_board_score(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        promo_name: Name,
        strategy: GrandStrategy,
        target_city: Option<u32>,
    ) -> f64 {
        let base = self.promotion_value(g, promo_name.as_str(), strategy);
        if !self.promotions_price_tree_and_board_targets || !self.plays_planning_rules() {
            return base;
        }
        let Some(unit) = g.units.get(&uid) else {
            return base;
        };
        let Some(spec) = g.rules.promotions.get(&promo_name) else {
            return base;
        };
        let ctx = Self::visible_enemy_promotion_context(g, pid, target_city);

        let direct = Self::promotion_direct_adjustment(g, pid, unit.pos, promo_name, strategy, ctx);

        // 1-tier promotion-tree lookahead for Tier 1..2 picks: value the best
        // next-tier promotion that taking `promo_name` newly unlocks.
        let mut best_child = 0.0_f64;
        if spec.tier <= 2 {
            for (&child_name, child_spec) in &g.rules.promotions {
                if child_spec.class != spec.class
                    || child_spec.tier != spec.tier + 1
                    || !child_spec.requires.contains(&promo_name)
                    || unit.promotions.iter().any(|owned| *owned == child_name)
                {
                    continue;
                }
                // Only count as newly unlocked if none of the child's other
                // prerequisites are already held by this unit.
                let already_open = child_spec
                    .requires
                    .iter()
                    .any(|req| unit.promotions.iter().any(|owned| owned == req));
                if already_open {
                    continue;
                }
                let child_score = self.promotion_value(g, child_name.as_str(), strategy)
                    + Self::promotion_direct_adjustment(
                        g, pid, unit.pos, child_name, strategy, ctx,
                    );
                best_child = best_child.max(child_score);
            }
        }

        base + direct + 0.35 * best_child
    }

    /// Pick the highest-scoring available promotion under
    /// `promotions-price-tree-and-board-targets`. Returns `None` when the gene
    /// is off, leaving `advanced_promotions_at` bit-identical to baseline.
    pub(super) fn choose_board_and_tree_promotion(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        strategy: GrandStrategy,
        promotions: &[Name],
        target_city: Option<u32>,
    ) -> Option<Name> {
        if !self.promotions_price_tree_and_board_targets || !self.plays_planning_rules() {
            return None;
        }
        promotions.iter().copied().max_by(|a, b| {
            self.promotion_tree_and_board_score(g, pid, uid, *a, strategy, target_city)
                .total_cmp(&self.promotion_tree_and_board_score(
                    g,
                    pid,
                    uid,
                    *b,
                    strategy,
                    target_city,
                ))
                .then_with(|| b.cmp(a))
        })
    }
}

#[cfg(test)]
mod tests;
