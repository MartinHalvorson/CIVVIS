//! `pagoda-pays-the-congress`: chooses the Pagoda worship belief (`+3 Faith`,
//! `+1 Housing`, `+1 Diplomatic Favor/turn` per city) when evangelizing a
//! religion under Diplomatic Victory, and Faith-buys Pagodas in unthreatened
//! Temple cities across every planning lane ahead of routine Faith spending.
//!
//! **Why.** Every Pagoda adds `+1` permanent Diplomatic Favor per turn
//! (`data/buildings.json` `effects.diplomatic_favor = 1`, accrued in
//! `src/game/actions/diplomacy.rs`). A 5-to-8 city founder with Holy Sites and
//! Temples gains `+5` to `+8` permanent Diplomatic Favor per turn from the
//! Medieval era onward. Today only `GrandStrategy::Diplomacy` prefers Pagoda
//! when evangelizing (`units.rs`), and `religion-seat-builds-the-worship-house`
//! buys worship buildings only for `VictoryTarget::Religion` after every Holy
//! Site city holds a Temple, while `faith_building_spending` sits behind
//! religious-unit spending that empties the Faith bank down to 80.
//!
//! **What the gene does.** When enabled on a planning controller with
//! Diplomatic Victory enabled:
//! - **Evangelize (`pagoda_evangelize_bonus`):** prefers `pagoda` over other
//!   worship beliefs across every lane (score `280` on Religion and Conquest so
//!   `holy_order` / `just_war` at `300` still take the first enhancer slot;
//!   `310` on Science, Culture, Diplomacy, Expansion, and Recovery).
//! - **Purchase (`pagoda_pays_the_congress_purchase`):** in the purchase pass,
//!   buys up to one `pagoda` per turn with Faith in the first unthreatened,
//!   unstruck city that legally offers `pagoda` and clears its cost plus the
//!   Inquisition and Culture Rock-Band reserves.
//!
//! Strictly off by default; legacy and frozen rival controllers are unchanged.

use super::*;

pub(super) const PAGODA: &str = "pagoda";

impl AdvancedAi {
    /// Override score for `Action::EvangelizeBelief` when
    /// `pagoda-pays-the-congress` is enabled under Diplomatic Victory.
    /// `None` when the gene is off, Diplomatic Victory is disabled, or the
    /// belief is not `pagoda`.
    pub(super) fn pagoda_evangelize_score(
        &self,
        g: &Game,
        objective: GrandStrategy,
        belief: &str,
    ) -> Option<i32> {
        if !self.pagoda_pays_the_congress
            || !self.plays_planning_rules()
            || !g.victory_conditions.diplomatic
            || belief != PAGODA
        {
            return None;
        }
        Some(match objective {
            GrandStrategy::Religion | GrandStrategy::Conquest => 280,
            _ => 310,
        })
    }

    /// Faith-buy one `pagoda` per turn in an unthreatened city across any
    /// planning lane when Diplomatic Victory is enabled. Exact no-op while off.
    pub(super) fn pagoda_pays_the_congress_purchase(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.pagoda_pays_the_congress
            || !self.plays_planning_rules()
            || !g.victory_conditions.diplomatic
            || plan.strategy == GrandStrategy::Recovery
        {
            return false;
        }
        let pagoda = crate::name!("pagoda");
        let reserve = self.inquisition_faith_reserve(g, pid) + self.culture_band_bank(g, pid);
        let faith = g.players[pid].faith;
        let order = self.founder_purchase_order(g, pid);
        for cid in order {
            let city = &g.cities[&cid];
            if city.buildings.contains(&pagoda)
                || plan.threatened_city == Some(cid)
                || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
            {
                continue;
            }
            let Some(cost) = g.building_faith_purchase_cost(pid, cid, PAGODA) else {
                continue;
            };
            if faith + f64::EPSILON < cost + reserve {
                continue;
            }
            if g.apply(
                pid,
                &Action::BuyBuilding {
                    city: cid,
                    building: pagoda,
                    currency: "faith".to_string(),
                },
            )
            .is_ok()
            {
                think!(
                    self.journal(),
                    Faith,
                    Decision,
                    "{} buys its Pagoda for +1 Diplomatic Favor/turn",
                    g.cities[&cid].name;
                    "pagoda-pays-the-congress: {:.0} Faith clears its price of {:.0} and reserve {:.0}",
                    faith,
                    cost,
                    reserve
                );
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
    use crate::ai::advanced::tests::wonder_plan;
    use crate::game::install_test_district;

    #[test]
    fn pagoda_pays_the_congress_is_opt_in_and_off_in_both_controllers() {
        opt_in_off_in_both_controllers("pagoda-pays-the-congress", |ai| {
            ai.pagoda_pays_the_congress
        });
    }

    #[test]
    fn evangelize_score_prefers_pagoda_after_enhancers_and_preserves_parity() {
        let mut g = Game::new(2, 20, 14, 711, 200, 0);
        let mut seat = AdvancedAi::targeting(VictoryTarget::Religion);
        assert_eq!(
            seat.pagoda_evangelize_score(&g, GrandStrategy::Religion, PAGODA),
            None,
            "off returns None"
        );
        seat.enable_pagoda_pays_the_congress();
        assert_eq!(
            seat.pagoda_evangelize_score(&g, GrandStrategy::Religion, PAGODA),
            Some(280),
            "Religion ranks Pagoda (280) behind Holy Order (300) and ahead of Mosque (240)"
        );
        assert_eq!(
            seat.pagoda_evangelize_score(&g, GrandStrategy::Science, PAGODA),
            Some(310),
            "Science ranks Pagoda (310) ahead of Wat (300)"
        );
        assert_eq!(
            seat.pagoda_evangelize_score(&g, GrandStrategy::Science, "mosque"),
            None
        );

        g.victory_conditions.diplomatic = false;
        assert_eq!(
            seat.pagoda_evangelize_score(&g, GrandStrategy::Science, PAGODA),
            None,
            "inert with Diplomatic Victory disabled"
        );

        g.victory_conditions.diplomatic = true;
        let mut legacy = AdvancedAi::legacy();
        legacy.enable_pagoda_pays_the_congress();
        assert_eq!(
            legacy.pagoda_evangelize_score(&g, GrandStrategy::Science, PAGODA),
            None,
            "legacy controller skips planning rule"
        );
    }

    #[test]
    fn purchase_buys_pagoda_on_non_religion_lane_and_respects_guards() {
        let mut g = Game::new_full(2, 60, 24, 936_712, 250, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        g.barb_camps.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.resource = None;
        }
        g.found_city_for(0, (6, 8), None);
        g.found_city_for(1, (40, 8), None);
        let cid = g.player_city_ids(0)[0];
        g.players[0].religion = Some("Buddhism".into());
        g.players[0].religion_beliefs = vec![
            "work_ethic".into(),
            "tithe".into(),
            "holy_order".into(),
            "pagoda".into(),
        ];
        install_test_district(&mut g, cid, "holy_site");
        {
            let city = g.cities.get_mut(&cid).unwrap();
            city.pressure.insert("Buddhism".into(), 1_000.0);
            city.buildings.push(crate::name!("shrine"));
            city.buildings.push(crate::name!("temple"));
            city.pop = 5;
        }
        g.players[0].techs.insert(crate::name!("astrology"));
        g.players[0].civics.insert(crate::name!("theology"));
        g.players[0].faith = 1_000.0;
        g.current = 0;
        g.turn = 100;
        g.board_written();

        let plan = wonder_plan(GrandStrategy::Science, g.turn);
        let pagoda = crate::name!("pagoda");

        // Off: buys nothing.
        let off = AdvancedAi::targeting(VictoryTarget::Science);
        let mut off_g = g.clone();
        assert!(!off.pagoda_pays_the_congress_purchase(&mut off_g, 0, &plan));
        assert!(!off_g.cities[&cid].buildings.contains(&pagoda));

        // Legacy: buys nothing even if toggled.
        let mut legacy = AdvancedAi::legacy();
        legacy.enable_pagoda_pays_the_congress();
        let mut legacy_g = g.clone();
        assert!(!legacy.pagoda_pays_the_congress_purchase(&mut legacy_g, 0, &plan));

        // On: buys Pagoda on a Science lane when Diplomatic Victory is on.
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_pagoda_pays_the_congress();
        let mut on_g = g.clone();
        assert!(on.pagoda_pays_the_congress_purchase(&mut on_g, 0, &plan));
        assert!(on_g.cities[&cid].buildings.contains(&pagoda));

        // Diplomatic Victory off: buys nothing.
        let mut no_diplo = g.clone();
        no_diplo.victory_conditions.diplomatic = false;
        assert!(!on.pagoda_pays_the_congress_purchase(&mut no_diplo, 0, &plan));
    }
}
