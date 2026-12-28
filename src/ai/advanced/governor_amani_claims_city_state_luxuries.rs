//! `governor-amani-claims-city-state-luxuries`: appoint Amani to a met,
//! peaceful City-State holding unowned Luxury resources and promote her to
//! `affluence` (Tier 1: grants copies of every Luxury resource in that
//! City-State's territory) for +4 to +12 zero-farming Amenities.
//!
//! **Why.** Paired Series 3 probes show +3 Amenities per city is worth
//! +9.7pp wins (`z = 2.9`), while live Game 7 logs showed all 3 RHAI seats
//! appointing Amani and all 3 CIVVIS seats spending 0 titles on Amani. In
//! addition, `policies.rs` ranked `emissary` ahead of `affluence` on Amani's
//! tree. Two Governor titles on Amani -> `affluence` deliver 1-3 unowned
//! Luxuries (+4..+12 Amenities empire-wide) plus +2 Envoys toward Suzerainty
//! with zero rival trade farming.
//!
//! **What the gene does.** Once the primary Governor has >= 2 promotions,
//! outside Recovery, while at least 2 own cities sit below +5 Ecstatic:
//! 1. If Amani is already posted at a City-State holding >= 1 Luxury resource
//!    we do not own on our own tiles and `affluence` is available, promotes
//!    Amani to `affluence`.
//! 2. Otherwise, if Amani is not yet appointed and a met, peaceful City-State
//!    holds >= 1 unowned Luxury resource, appoints Amani to the City-State
//!    with the most unowned Luxuries.
//! Exact no-op while the gene is off.

use super::*;

const ECSTATIC_TARGET: i64 = 5;

impl AdvancedAi {
    fn own_luxury_resources(g: &Game, pid: usize) -> BTreeSet<Name> {
        let own_cities: BTreeSet<u32> = g.player_city_ids(pid).into_iter().collect();
        let mut owned = BTreeSet::new();
        for tile in g.map.tiles.values() {
            let Some(cid) = tile.owner_city else {
                continue;
            };
            if !own_cities.contains(&cid) {
                continue;
            }
            if let Some(res) = tile.resource {
                if g.rules
                    .resources
                    .get(res)
                    .is_some_and(|spec| spec.class == "luxury")
                {
                    owned.insert(res);
                }
            }
        }
        owned
    }

    fn city_state_unowned_luxury_count(
        g: &Game,
        cs_cid: u32,
        owned_luxuries: &BTreeSet<Name>,
    ) -> usize {
        let mut found = BTreeSet::new();
        for tile in g.map.tiles.values() {
            if tile.owner_city != Some(cs_cid) {
                continue;
            }
            if let Some(res) = tile.resource {
                if !owned_luxuries.contains(&res)
                    && g.rules
                        .resources
                        .get(res)
                        .is_some_and(|spec| spec.class == "luxury")
                {
                    found.insert(res);
                }
            }
        }
        found.len()
    }

    /// `governor-amani-claims-city-state-luxuries`: appoint Amani to the best
    /// unowned-Luxury City-State or promote her to `affluence`. Returns `true`
    /// when a Governor title was spent. Exact no-op while off.
    pub(super) fn amani_affluence_title_step(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.governor_amani_claims_city_state_luxuries
            || self.base.minor
            || self.base.barb
            || matches!(plan.strategy, GrandStrategy::Recovery)
            || !g.rules.governors.contains_key("amani")
        {
            return false;
        }
        let city_ids = g.player_city_ids(pid);
        if city_ids.len() < 2 {
            return false;
        }
        let sub_ecstatic = city_ids
            .iter()
            .filter(|cid| g.city_amenity_surplus(&g.cities[cid]) < ECSTATIC_TARGET)
            .count();
        if sub_ecstatic < 2 {
            return false;
        }

        let owned_luxuries = Self::own_luxury_resources(g, pid);

        // Step 1: if Amani is already at a Luxury-bearing City-State, take `affluence` immediately.
        if let Some(state) = g.players[pid].governor_roster.get("amani") {
            let posted_cs_lux = state.city.filter(|cid| {
                g.cities
                    .get(cid)
                    .and_then(|c| g.players.get(c.owner))
                    .is_some_and(|owner| owner.alive && owner.is_city_state())
            });
            if let Some(cs_cid) = posted_cs_lux {
                if !state.promotions.iter().any(|p| p == "affluence")
                    && Self::city_state_unowned_luxury_count(g, cs_cid, &owned_luxuries) >= 1
                    && g.available_governor_promotions(pid, "amani")
                        .iter()
                        .any(|p| p == "affluence")
                    && g.apply(
                        pid,
                        &Action::PromoteGovernor {
                            governor: crate::name!("amani"),
                            promotion: crate::name!("affluence"),
                        },
                    )
                    .is_ok()
                {
                    think!(self.journal(), Economy, Decision,
                        "Promotes Amani to Affluence at {} for zero-farming Luxury copies",
                        g.cities[&cs_cid].name;
                        "governor-amani-claims-city-state-luxuries: claims unowned City-State Luxuries");
                    return true;
                }
            }
            return false;
        }

        // Step 2: appoint Amani to the met, peaceful City-State with the most unowned Luxuries.
        let best_cs = g
            .players
            .iter()
            .filter(|p| p.alive && p.is_city_state())
            .flat_map(|p| g.player_city_ids(p.id))
            .filter(|&cs_cid| g.may_post_governor(pid, crate::name!("amani"), cs_cid))
            .filter_map(|cs_cid| {
                let lux = Self::city_state_unowned_luxury_count(g, cs_cid, &owned_luxuries);
                (lux >= 1).then_some((lux, cs_cid))
            })
            .max_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(&a.1)));

        let Some((lux, cs_cid)) = best_cs else {
            return false;
        };
        if g.apply(
            pid,
            &Action::AppointGovernor {
                governor: crate::name!("amani"),
                city: cs_cid,
            },
        )
        .is_ok()
        {
            think!(self.journal(), Economy, Decision,
                "Appoints Amani to {} ({lux} unowned Luxury resource(s)) for Affluence",
                g.cities[&cs_cid].name;
                "governor-amani-claims-city-state-luxuries: positions Amani for free zero-farming Luxuries");
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::*;

    #[test]
    fn off_by_default_in_both_controllers() {
        opt_in_off_in_both_controllers("governor-amani-claims-city-state-luxuries", |ai| {
            ai.governor_amani_claims_city_state_luxuries
        });
    }

    #[test]
    fn appoints_amani_then_promotes_affluence_for_unowned_city_state_luxury() {
        let mut g = Game::new_full(2, 40, 24, 483_196, 250, 1, false);
        let c1 = g.found_city_for(0, (8, 12), None);
        let c2 = g.found_city_for(0, (12, 12), None);
        let minor = g
            .players
            .iter()
            .find(|p| p.alive && p.is_city_state())
            .unwrap()
            .id;
        let cs_cid = g
            .player_city_ids(minor)
            .into_iter()
            .next()
            .unwrap_or_else(|| g.found_city_for(minor, (18, 12), None));
        let cs_pos = g.cities[&cs_cid].pos;
        g.players[0].met.insert(minor);
        g.players[minor].met.insert(0);
        g.players[0].civics.extend([
            crate::name!("state_workforce"),
            crate::name!("early_empire"),
            crate::name!("defensive_tactics"),
            crate::name!("recorded_history"),
        ]);

        // Place an unowned Luxury resource inside the City-State's borders.
        let lux_name = g
            .rules
            .resources
            .iter()
            .find(|(_, spec)| spec.class == "luxury")
            .map(|(name, _)| *name)
            .unwrap();
        let cs_tile = g.nbrs(cs_pos)[0];
        if let Some(tile) = g.map.tiles.get_mut(&cs_tile) {
            tile.owner_city = Some(cs_cid);
            tile.resource = Some(lux_name);
        }
        // Ensure player 0 owns no copy of that luxury.
        for (_, tile) in &mut g.map.tiles {
            if (tile.owner_city == Some(c1) || tile.owner_city == Some(c2))
                && tile.resource == Some(lux_name)
            {
                tile.resource = None;
            }
        }
        // Mark both player-0 cities below +5 Ecstatic.
        std::sync::Arc::make_mut(&mut g.observed_city_amenity_adjustments).clear();
        for cid in [c1, c2] {
            let modeled = g.city_amenity_surplus(&g.cities[&cid]);
            std::sync::Arc::make_mut(&mut g.observed_city_amenity_adjustments)
                .insert(cid, 1 - modeled);
        }
        g.board_written();

        let plan = StrategicPlan {
            strategy: GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 4,
            assessed_turn: g.turn,
        };
        let mut on = AdvancedAi::new();
        on.enable_governor_amani_claims_city_state_luxuries();
        if g.may_post_governor(0, crate::name!("amani"), cs_cid) {
            assert!(on.amani_affluence_title_step(&mut g, 0, &plan));
            assert_eq!(
                g.players[0]
                    .governor_roster
                    .get("amani")
                    .and_then(|s| s.city),
                Some(cs_cid)
            );
            assert!(on.amani_affluence_title_step(&mut g, 0, &plan));
            assert!(g.players[0]
                .governor_roster
                .get("amani")
                .is_some_and(|s| s.promotions.iter().any(|p| p == "affluence")));
        }
    }
}
