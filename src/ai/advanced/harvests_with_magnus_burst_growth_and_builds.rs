//! Opt-in gene `harvests-with-magnus-burst-growth-and-builds`: lets Builders
//! run two high-value, non-destructive harvest/chop bursts that neither
//! `chop-for-expansion` nor `chop-feeds-the-long-build` uses:
//!
//! 1. **Magnus (`+50%` Groundbreaker) Production bursts**: inside Magnus's
//!    established city, harvest `stone`/`deer` or clear flat-land (non-hill!)
//!    Forest/Rainforest into an active Wonder, District, Spaceport, Space Race
//!    project, or Settler that still needs more than one turn of Production.
//!    Hill-Forests are always spared so permanent Hill-Mines and Hill-Lumber
//!    Mills stay intact.
//! 2. **Breakpoint Food growth bursts**: clear unproductive `marsh` (or
//!    harvest/clear flat non-hill Food tiles in Magnus's city) when the city
//!    has abundant Housing headroom (`>= 1.5`) and sits right below a district
//!    or multiplier population breakpoint (`pop` in `2, 3, 6, 9, 12, 13, 14`),
//!    turning dead Marsh tiles into immediate citizens and earlier district
//!    slots / `pop >= 15` policy multipliers (`Rationalism`, `Free Market`,
//!    `Grand Opera`).
//!
//! Off by default (`harvests_with_magnus_burst_growth_and_builds = false`) and
//! gated on `self.plays_planning_rules()` for exact legacy/frozen parity.

use super::*;

/// Maximum tile radius from the Builder to search for a Magnus/breakpoint
/// harvest target.
const MAGNUS_HARVEST_RADIUS: i32 = 4;

/// Minimum Food payout required to spend a Builder charge on a breakpoint
/// growth burst.
const BREAKPOINT_FOOD_MIN_PAYOUT: f64 = 15.0;

/// Minimum Housing headroom required before bursting population via Food
/// harvest so the gained citizen is never trapped at the Housing cap.
const BREAKPOINT_MIN_HOUSING_HEADROOM: f64 = 1.5;

/// Minimum share of remaining build cost (or turns of city Production) a
/// Magnus Production burst must supply to be worth spending a charge.
const MAGNUS_PROD_MIN_SHARE: f64 = 0.20;

/// Turns after an attack on a city during which Builders stand down from
/// non-defensive harvests there.
const HARVEST_ATTACK_MEMORY: u32 = 4;

fn magnus_established_city(g: &Game, pid: usize) -> Option<u32> {
    let state = g.players[pid].governor_roster.get("magnus")?;
    let cid = state.city?;
    if g.turn < state.disabled_until {
        return None;
    }
    let establish = g
        .rules
        .governors
        .get("magnus")
        .map_or(5, |spec| spec.establish_turns);
    (g.turn.saturating_sub(state.assigned_turn) >= establish).then_some(cid)
}

fn is_magnus_prod_target_head(_g: &Game, head: &Item) -> bool {
    match head {
        Item::Wonder { .. } | Item::District { .. } => true,
        Item::Unit { unit } => *unit == "settler",
        Item::Project { project } => Game::is_space_race_project(project.as_str()),
        _ => false,
    }
}

fn is_pop_breakpoint(pop: i32) -> bool {
    matches!(pop, 2 | 3 | 6 | 9 | 12 | 13 | 14)
}

impl AdvancedAi {
    /// Execute or walk toward a Magnus Production burst or breakpoint Food
    /// harvest (`clear_marsh` / Magnus Food harvest). Returns `None` when the
    /// gene is off, on frozen/legacy seats, or when no qualifying target lies
    /// within [`MAGNUS_HARVEST_RADIUS`].
    pub(super) fn magnus_harvest_burst_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        if !self.harvests_with_magnus_burst_growth_and_builds
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
        {
            return None;
        }
        let unit = g.units.get(&uid)?;
        if unit.owner != pid || unit.charges <= 0 || unit.moves_left <= 0.0 || g.is_embarked(unit) {
            return None;
        }
        let here = unit.pos;
        let magnus_cid = magnus_established_city(g, pid);
        let taken: BTreeSet<Pos> = self
            .builder_targets
            .iter()
            .filter(|(other, _)| **other != uid && g.units.contains_key(other))
            .map(|(_, pos)| *pos)
            .collect();
        let visible = g.player_vision_frame(pid);
        let hostile_near = |pos: Pos| -> bool {
            g.units.values().any(|other| {
                other.owner != pid
                    && g.sees(&visible, other.pos)
                    && g.unit_visible_to(other.id, pid)
                    && g.rules.units[other.kind].class == "military"
                    && g.players.get(other.owner).is_some_and(|owner| {
                        owner.is_barbarian || (!owner.is_minor && g.is_at_war(pid, other.owner))
                    })
                    && g.wdist_capped(other.pos, pos, 3) <= 3
            })
        };

        let mut best: Option<(i64, i32, Pos, String)> = None;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= HARVEST_ATTACK_MEMORY
            {
                continue;
            }
            let is_magnus = magnus_cid == Some(cid);
            let headroom = g.city_housing_headroom(city);
            let wants_food_burst =
                is_pop_breakpoint(city.pop) && headroom >= BREAKPOINT_MIN_HOUSING_HEADROOM;
            let city_prod = g.city_yields(cid).production.max(0.5);
            let prod_remaining = if is_magnus {
                city.queue
                    .first()
                    .filter(|head| is_magnus_prod_target_head(g, head))
                    .map(|head| g.item_remaining_cost_for_city(pid, cid, head))
                    .filter(|rem| *rem > city_prod + 1e-6)
            } else {
                None
            };
            if !wants_food_burst && prod_remaining.is_none() {
                continue;
            }
            for &pos in &city.owned_tiles {
                let dist = g.wdist(here, pos);
                if dist > MAGNUS_HARVEST_RADIUS || taken.contains(&pos) {
                    continue;
                }
                let Some(tile) = g.map.get(pos) else {
                    continue;
                };
                // Never destroy standing improvements or Hill-Forests (which
                // provide permanent high-Production Mines / Lumber Mills).
                if tile.improvement.is_some()
                    || (tile.hills && tile.feature.as_deref() == Some("forest"))
                    || hostile_near(pos)
                {
                    continue;
                }
                if pos != here && g.route_step(uid, pos, 0).is_none() {
                    continue;
                }
                for op in g.builder_operations(pid, pos) {
                    if !matches!(
                        op.as_str(),
                        "clear_marsh" | "harvest_resource" | "chop_rainforest" | "chop_woods"
                    ) {
                        continue;
                    }
                    let payouts = g.builder_operation_payout(pid, pos, &op);
                    let prod_pay: f64 = payouts
                        .iter()
                        .filter(|(k, _)| k == "production")
                        .map(|(_, v)| *v)
                        .sum();
                    let food_pay: f64 = payouts
                        .iter()
                        .filter(|(k, _)| k == "food")
                        .map(|(_, v)| *v)
                        .sum();

                    let mut score = 0.0_f64;
                    // Leg 1: Magnus +50% Production burst on non-hill tile into
                    // Wonder / District / Spaceport / Space Project / Settler.
                    if let Some(rem) = prod_remaining {
                        if prod_pay > 0.0
                            && !self.chop_spares(g, pos)
                            && (prod_pay >= rem * MAGNUS_PROD_MIN_SHARE
                                || prod_pay >= city_prod * 1.5)
                        {
                            score = score.max(prod_pay * 2.5 + food_pay * 0.8);
                        }
                    }
                    // Leg 2: Breakpoint Food burst (always clear Marsh, or
                    // non-hill Food harvest/rainforest under Magnus).
                    if wants_food_burst
                        && food_pay >= BREAKPOINT_FOOD_MIN_PAYOUT
                        && !tile.hills
                        && (op == "clear_marsh" || is_magnus)
                    {
                        let marsh_bonus = if op == "clear_marsh" { 20.0 } else { 0.0 };
                        let pop15_bonus = if city.pop >= 12 { 15.0 } else { 0.0 };
                        score =
                            score.max(food_pay * 1.8 + prod_pay * 1.2 + marsh_bonus + pop15_bonus);
                    }
                    if score <= 0.0 {
                        continue;
                    }
                    let key_score = (score * 100.0).round() as i64;
                    let better = best.as_ref().is_none_or(|(bs, bd, bp, bo)| {
                        (-key_score, dist, pos, &op) < (-*bs, *bd, *bp, bo)
                    });
                    if better {
                        best = Some((key_score, dist, pos, op));
                    }
                }
            }
        }
        let (_, _, pos, op) = best?;
        if pos == here {
            self.builder_targets.remove(&uid);
            let acted = g
                .apply(
                    pid,
                    &Action::Improve {
                        unit: uid,
                        improvement: Name::new(&op),
                    },
                )
                .is_ok();
            return Some(acted);
        }
        self.builder_targets.insert(uid, pos);
        Some(self.builder_step_toward_job(g, pid, uid, pos))
    }
}

#[cfg(test)]
mod tests;
