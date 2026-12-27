//! `formations-combine-fleets-corps-and-veterans`: smart Fleet, Armada, Corps,
//! and Army combination pass prioritizing Naval Fleets (Mercantilism),
//! veteran+rookie promotion inheritance, wounded-veteran rescues, siege/ranged
//! breakpoints, and frontline survivor hex positioning.
//!
//! Why:
//! - `BasicAi::prepare_unit_formations` only checks the `nationalism` civic
//!   (missing Mercantilism naval Fleets and early Corps unlocks), stops once
//!   `military <= cities + 3`, and blindly executes the first `Action::CombineUnits`
//!   returned by `ActionFamilies::FORMATIONS`.
//! - In Civ VI (`Game::do_combine_units`), the actor `unit` remains on its hex,
//!   promotions are unioned (so veteran+rookie inherits all promotions cleanly
//!   while veteran+veteran wastes overlapping promotions), and HP averages
//!   `(a + b + 1) / 2` (rescuing a wounded veteran while granting `+10/+17` CS).
//!
//! Uses only own units, own unlocked civics, and standard Civ VI formation
//! legality (`Game::can_combine_units`). Opt-in
//! (`formations_combine_fleets_corps_and_veterans = false`) and gated on
//! `self.plays_planning_rules()`.

use super::*;

const MAX_COMBINES_PER_TURN: usize = 4;

impl AdvancedAi {
    /// Deliberately form Fleets, Armadas, Corps, and Armies ahead of
    /// `BasicAi::prepare_unit_formations`. Exact no-op when the gene is off or
    /// `!self.plays_planning_rules()`.
    pub(super) fn combine_fleets_corps_and_veterans(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.formations_combine_fleets_corps_and_veterans
            || !self.plays_planning_rules()
            || !g.players[pid].is_major()
        {
            return;
        }

        let n_cities = g.player_city_ids(pid).len();
        let at_war = g.at_war_with_a_major(pid);
        let target_pos = plan
            .target_city
            .and_then(|cid| g.cities.get(&cid))
            .map(|c| c.pos);
        let threatened_pos = plan
            .threatened_city
            .and_then(|cid| g.cities.get(&cid))
            .map(|c| c.pos);
        let anchor_pos = target_pos.or(threatened_pos);

        for _ in 0..MAX_COMBINES_PER_TURN {
            let owned = g.player_unit_ids(pid);
            let mut land_military = 0usize;
            let mut sea_military = 0usize;
            for &uid in &owned {
                let spec = &g.rules.units[g.units[&uid].kind];
                if spec.class == "military" && spec.domain.as_deref() != Some("air") {
                    if spec.domain.as_deref() == Some("sea") {
                        sea_military += 1;
                    } else {
                        land_military += 1;
                    }
                }
            }

            let land_floor = if at_war {
                (n_cities + 1).max(4)
            } else {
                (n_cities + 2).max(5)
            };
            let sea_floor = 2usize;

            let mut best: Option<(f64, u32, u32)> = None;
            for (i, &uid_a) in owned.iter().enumerate() {
                let ua = &g.units[&uid_a];
                if ua.moves_left <= 0.0 || ua.linked_to.is_some() || ua.levied_from.is_some() {
                    continue;
                }
                for &uid_b in &owned[i + 1..] {
                    let ub = &g.units[&uid_b];
                    if ua.kind != ub.kind
                        || ub.moves_left <= 0.0
                        || ub.linked_to.is_some()
                        || ub.levied_from.is_some()
                    {
                        continue;
                    }
                    let Some(next_formation) = g.can_combine_units(pid, uid_a, uid_b) else {
                        continue;
                    };
                    let spec = &g.rules.units[ua.kind];
                    let is_sea = spec.domain.as_deref() == Some("sea");

                    let low_hp = ua.hp.min(ub.hp);
                    let high_hp = ua.hp.max(ub.hp);
                    let emergency_rescue = low_hp <= 55 && high_hp >= 75;

                    if is_sea {
                        if sea_military <= sea_floor && !emergency_rescue {
                            continue;
                        }
                    } else if land_military <= land_floor && !emergency_rescue && !spec.siege {
                        continue;
                    }

                    // Promotion accounting: union inherits every unique promotion
                    // while overlapping promotions are lost.
                    let overlap = ua.promotions.intersection(&ub.promotions).count() as f64;
                    let total_unique = ua.promotions.union(&ub.promotions).count() as f64;
                    let max_side = ua.promotions.len().max(ub.promotions.len()) as f64;
                    let min_side = ua.promotions.len().min(ub.promotions.len()) as f64;
                    let inherited_free = (max_side - min_side).max(0.0);
                    let complementary = (total_unique - max_side).max(0.0);

                    let promo_score = inherited_free * 28.0 + complementary * 36.0 - overlap * 32.0;
                    let rescue_score = if emergency_rescue {
                        45.0 + if max_side >= 1.0 { 30.0 } else { 0.0 }
                    } else {
                        0.0
                    };
                    let role_score = if spec.siege {
                        35.0
                    } else if is_sea {
                        30.0
                    } else if spec.has_ranged_attack() {
                        20.0
                    } else {
                        10.0
                    };
                    let tier_score = if next_formation >= 2 { 22.0 } else { 8.0 };

                    let base_score = promo_score + rescue_score + role_score + tier_score;
                    if base_score <= 0.0 {
                        continue;
                    }

                    // Choose orientation: `do_combine_units(pid, survivor, consumed)`
                    // leaves the combined unit on `survivor.pos`.
                    for (survivor, consumed) in [(uid_a, uid_b), (uid_b, uid_a)] {
                        let s = &g.units[&survivor];
                        let c = &g.units[&consumed];
                        let mut orient_bonus = 0.0_f64;
                        if let Some(anchor) = anchor_pos {
                            let ds = g.wdist(s.pos, anchor) as f64;
                            let dc = g.wdist(c.pos, anchor) as f64;
                            orient_bonus += (dc - ds).clamp(-3.0, 3.0) * 6.0;
                        }
                        if let Some(tile) = g.map.get(s.pos) {
                            if tile.hills
                                || tile
                                    .feature
                                    .is_some_and(|f| f == "forest" || f == "rainforest")
                            {
                                orient_bonus += 4.0;
                            }
                        }
                        let total = base_score + orient_bonus;
                        let better = match best {
                            None => true,
                            Some((old_score, old_s, old_c)) => {
                                total > old_score + 1e-9
                                    || ((total - old_score).abs() <= 1e-9
                                        && (survivor, consumed) < (old_s, old_c))
                            }
                        };
                        if better {
                            best = Some((total, survivor, consumed));
                        }
                    }
                }
            }

            let Some((_, survivor, consumed)) = best else {
                break;
            };
            if g.apply(
                pid,
                &Action::CombineUnits {
                    unit: survivor,
                    with: consumed,
                },
            )
            .is_err()
            {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests;
