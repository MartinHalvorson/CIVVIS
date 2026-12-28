//! `luxury-great-people-chase-ecstatic`: recruit or patronize the five
//! zero-farming Amenity & Happiness Great People (`ibn_khaldun`,
//! `john_spilsbury`, `levi_strauss`, `helena_rubinstein`, `estee_lauder`) from
//! safe Faith or Gold surplus before routine spending drains the treasury.
//!
//! **Why.** Paired Series 3 probes show +3 Amenities per city is worth
//! +9.7pp wins (`z = 2.9`) without luxury trade farming. `ibn_khaldun` grants
//! +2 Housing, +1 Amenity, and +40% to Happy/Ecstatic non-food yield bonuses
//! empire-wide, while `john_spilsbury` (Toys), `levi_strauss` (Jeans),
//! `helena_rubinstein` (Cosmetics), and `estee_lauder` (Perfume) each create a
//! unique Luxury resource (+4 to +6 permanent Amenities across the empire).
//!
//! **What the gene does.** Outside Recovery, active major war, or a held
//! civilian treasury, checks the current `"scientist"` (`ibn_khaldun`) and
//! `"merchant"` (`john_spilsbury`, `levi_strauss`, `helena_rubinstein`,
//! `estee_lauder`) offers. When offered and activatable, recruits for free if
//! earned, else patronizes using safe surplus Faith or Gold above reserves.
//! Exact no-op while the gene is off.

use super::*;

const LUXURY_GP_GOLD_RESERVE: f64 = 180.0;
const LUXURY_GP_FAITH_RESERVE_RELIGION: f64 = 800.0;
const LUXURY_GP_FAITH_RESERVE_CULTURE: f64 = 600.0;
const LUXURY_GP_FAITH_RESERVE_OTHER: f64 = 180.0;

fn is_ecstatic_great_person(kind: &str, id: &str) -> bool {
    match kind {
        "scientist" => id == "ibn_khaldun",
        "merchant" => matches!(
            id,
            "john_spilsbury" | "levi_strauss" | "helena_rubinstein" | "estee_lauder"
        ),
        _ => false,
    }
}

impl AdvancedAi {
    /// `luxury-great-people-chase-ecstatic`: recruit or patronize `ibn_khaldun`
    /// and the four unique-Luxury Great Merchants out of safe surplus Faith or
    /// Gold. Exact no-op while off.
    pub(super) fn patronize_amenity_great_people(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.luxury_great_people_chase_ecstatic
            || self.base.minor
            || self.base.barb
            || self.base.civil_purchases_held
            || matches!(plan.strategy, GrandStrategy::Recovery)
        {
            return false;
        }
        if g.players
            .iter()
            .enumerate()
            .any(|(other, p)| other != pid && p.alive && p.is_major() && g.is_at_war(pid, other))
        {
            return false;
        }
        let city_ids = g.player_city_ids(pid);
        if city_ids.len() < 2 {
            return false;
        }
        let any_sub_ecstatic = city_ids
            .iter()
            .any(|cid| g.city_amenity_surplus(&g.cities[cid]) < 5);

        let target = self.active_victory_target(g);
        let faith_reserve = match target {
            Some(VictoryTarget::Religion) => LUXURY_GP_FAITH_RESERVE_RELIGION,
            Some(VictoryTarget::Culture) => LUXURY_GP_FAITH_RESERVE_CULTURE,
            _ => LUXURY_GP_FAITH_RESERVE_OTHER,
        };
        let gold_reserve = self.purchase_upkeep_floor(g, pid, 0.0) + LUXURY_GP_GOLD_RESERVE;
        let mut claimed_any = false;

        for kind in ["scientist", "merchant"] {
            let Some((gp_id, _)) = g.current_great_person(kind) else {
                continue;
            };
            let gp_id = gp_id.to_string();
            if !is_ecstatic_great_person(kind, &gp_id) {
                continue;
            }
            if gp_id != "ibn_khaldun" && !any_sub_ecstatic {
                continue;
            }
            if !g.great_person_class_offered_now(pid, kind)
                || !g.can_activate_current_great_person(pid, kind)
            {
                continue;
            }

            // Try free recruitment first if points already earned it.
            if g.apply(
                pid,
                &Action::RecruitGreatPerson {
                    kind: kind.to_string(),
                },
            )
            .is_ok()
            {
                think!(self.journal(), Economy, Decision,
                    "Recruits {} ({}) for empire Amenities/Happiness multiplier",
                    gp_id, kind;
                    "luxury-great-people-chase-ecstatic: claims zero-farming Amenity Great Person");
                claimed_any = true;
                continue;
            }

            // Otherwise patronize from whichever currency has affordable surplus.
            let faith_opt = g
                .great_person_patronage_price(pid, kind, "faith")
                .filter(|price| {
                    price.is_finite()
                        && *price > 0.0
                        && g.players[pid].faith + f64::EPSILON >= *price + faith_reserve
                });
            let gold_opt = (g.players[pid].gold_per_turn >= 0.0)
                .then(|| g.great_person_patronage_price(pid, kind, "gold"))
                .flatten()
                .filter(|price| {
                    price.is_finite()
                        && *price > 0.0
                        && g.players[pid].gold + f64::EPSILON >= *price + gold_reserve
                });

            let prefer_faith = !matches!(
                target,
                Some(VictoryTarget::Religion | VictoryTarget::Culture)
            );
            let order: [(&str, Option<f64>); 2] = if prefer_faith {
                [("faith", faith_opt), ("gold", gold_opt)]
            } else {
                [("gold", gold_opt), ("faith", faith_opt)]
            };

            for (currency, price_opt) in order {
                let Some(price) = price_opt else {
                    continue;
                };
                if g.apply(
                    pid,
                    &Action::PatronizeGreatPerson {
                        kind: kind.to_string(),
                        currency: currency.to_string(),
                    },
                )
                .is_ok()
                {
                    think!(self.journal(), Economy, Decision,
                        "Patronizes {} ({}) with {price:.0} {currency} for zero-farming Amenities",
                        gp_id, kind;
                        "luxury-great-people-chase-ecstatic: locks in unique Luxury / Happiness multiplier");
                    claimed_any = true;
                    break;
                }
            }
        }
        claimed_any
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::*;

    #[test]
    fn off_by_default_in_both_controllers() {
        opt_in_off_in_both_controllers("luxury-great-people-chase-ecstatic", |ai| {
            ai.luxury_great_people_chase_ecstatic
        });
    }

    #[test]
    fn identifies_five_ecstatic_great_people() {
        assert!(is_ecstatic_great_person("scientist", "ibn_khaldun"));
        assert!(is_ecstatic_great_person("merchant", "john_spilsbury"));
        assert!(is_ecstatic_great_person("merchant", "levi_strauss"));
        assert!(is_ecstatic_great_person("merchant", "helena_rubinstein"));
        assert!(is_ecstatic_great_person("merchant", "estee_lauder"));
        assert!(!is_ecstatic_great_person("scientist", "isaac_newton"));
        assert!(!is_ecstatic_great_person(
            "merchant",
            "marcus_licinius_crassus"
        ));
    }
}
