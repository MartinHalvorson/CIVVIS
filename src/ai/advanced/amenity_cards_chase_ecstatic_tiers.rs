//! `amenity-cards-chase-ecstatic-tiers`: promote `new_deal`, `liberalism`, and
//! `republican_legacy` when slotting them lifts at least two qualifying cities
//! across Civ VI's Happy (`+3`, +10% yields) or Ecstatic (`+5`, +20% yields)
//! multiplier thresholds.
//!
//! **Why.** In Civ VI Gathering Storm (`Happinesses`, December 2020 table),
//! crossing `+3` Amenities grants `+10%` Science, Culture, Production, Gold,
//! and Faith, and crossing `+5` grants `+20%`. Currently `deck.rs` only
//! promotes `liberalism` to repair negative (`< 0`) cities and leaves
//! `new_deal` near the bottom of the static portfolio, leaving late-game
//! empires stuck at `+0..+2` Content (0 Ecstatic cities across Series 3
//! Games 5 and 6).
//!
//! **What the gene does.** When enabled on a planning controller, evaluates
//! each currently available card among `new_deal` (+2 Amenities in 3+
//! specialty-district cities), `liberalism` (+1 in 2+ district cities), and
//! `republican_legacy` (+1 in 1+ district cities) using the rules engine's
//! exact `happiness_at(surplus).yield_multiplier()` table. If a card lifts at
//! least two cities across a higher yield-multiplier band (measuring
//! counterfactual without-card surplus when already slotted to prevent
//! oscillation) with total multiplier gain `>= 0.20`, promotes the best card
//! ahead of routine filler.
//!
//! Strictly off by default; `AdvancedAi::legacy()` and frozen rival chairs
//! remain bit-identical.

use super::*;

/// Minimum qualifying cities that must cross a higher happiness yield band.
const ECSTATIC_CARD_MIN_CITIES: usize = 2;

/// Minimum total yield-multiplier delta across qualifying cities (0.20 = two +10% jumps).
const ECSTATIC_CARD_MIN_MULT_GAIN: f64 = 0.20;

const AMENITY_TIER_CARDS: [(&str, usize, i64); 3] = [
    ("new_deal", 3, 2),
    ("liberalism", 2, 1),
    ("republican_legacy", 1, 1),
];

impl AdvancedAi {
    /// Promote the highest-impact available amenity policy card when it lifts
    /// at least two cities across a higher happiness yield-multiplier band.
    /// Exact no-op while the gene is off.
    pub(super) fn promote_ecstatic_amenity_cards(
        &self,
        g: &Game,
        pid: usize,
        cities: &[u32],
        cards: &mut Vec<&'static str>,
    ) {
        if !self.amenity_cards_chase_ecstatic_tiers || !self.plays_planning_rules() {
            return;
        }
        let available = g.available_policies(pid);
        let slotted = &g.players[pid].policies;
        let _memo = g.query_memo();

        let mut best: Option<(f64, usize, &'static str)> = None;
        for &(card, min_districts, delta) in &AMENITY_TIER_CARDS {
            let card_name = Name::new(card);
            if !available.contains(&card_name) && !slotted.contains(&card_name) {
                continue;
            }
            let already_slotted = slotted.contains(&card_name);
            let mut lifted_cities = 0usize;
            let mut total_mult_gain = 0.0_f64;
            let mut weighted_gain = 0.0_f64;
            for &cid in cities {
                let city = &g.cities[&cid];
                if g.city_specialty_district_count(city) < min_districts {
                    continue;
                }
                let current_surplus = g.city_amenity_surplus(city);
                let without = if already_slotted {
                    current_surplus - delta
                } else {
                    current_surplus
                };
                let with_card = without + delta;
                let mult_before = g.rules.parameters.happiness_at(without).yield_multiplier();
                let mult_after = g
                    .rules
                    .parameters
                    .happiness_at(with_card)
                    .yield_multiplier();
                let gain = (mult_after - mult_before).max(0.0);
                if gain > f64::EPSILON {
                    lifted_cities += 1;
                    total_mult_gain += gain;
                    let y = g.city_yields(cid);
                    let non_food = y.science + y.culture + y.production + y.gold + y.faith;
                    weighted_gain += gain * non_food.max(10.0);
                }
            }
            if lifted_cities >= ECSTATIC_CARD_MIN_CITIES
                && total_mult_gain + f64::EPSILON >= ECSTATIC_CARD_MIN_MULT_GAIN
            {
                let replace = match best {
                    None => true,
                    Some((b_weight, b_cnt, b_card)) => weighted_gain
                        .total_cmp(&b_weight)
                        .then_with(|| lifted_cities.cmp(&b_cnt))
                        .then_with(|| b_card.cmp(card))
                        .is_gt(),
                };
                if replace {
                    best = Some((weighted_gain, lifted_cities, card));
                }
            }
        }

        if let Some((_, _, winner)) = best {
            cards.retain(|&c| c != winner);
            cards.insert(0, winner);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_city_content_board() -> (Game, Vec<u32>) {
        let mut g = Game::new_with(crate::game::GameOptions::new(2, 24, 16, 201_001, 200, 0));
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        let c1 = g.player_city_ids(0)[0];
        let pos1 = g.cities[&c1].pos;
        // Found a second city at a legal distance >= 4.
        let pos2 = g
            .map
            .tiles
            .iter()
            .find(|(&p, t)| {
                !g.rules.is_water(t)
                    && t.terrain != "mountain"
                    && t.feature.as_deref() != Some("ice")
                    && g.wdist(pos1, p) >= 4
                    && g.wdist(pos1, p) <= 7
            })
            .map(|(&p, _)| p)
            .expect("second city plot");
        let s2 = g.spawn_unit("settler", 0, pos2);
        g.apply(0, &Action::FoundCity { unit: s2 }).unwrap();
        let cids = g.player_city_ids(0);
        assert_eq!(cids.len(), 2);

        g.players[0]
            .civics
            .insert(crate::name!("the_enlightenment"));
        g.players[0].civics.insert(crate::name!("suffrage"));
        for &cid in &cids {
            crate::game::install_test_district(&mut g, cid, "campus");
            crate::game::install_test_district(&mut g, cid, "commercial_hub");
            crate::game::install_test_district(&mut g, cid, "industrial_zone");
            // Set observed amenity adjustment so both cities sit at +2 (1 short of Happy +3).
            let cur = g.city_amenity_surplus(&g.cities[&cid]);
            std::sync::Arc::make_mut(&mut g.observed_city_amenity_adjustments).insert(cid, 2 - cur);
        }
        g.board_written();
        (g, cids)
    }

    #[test]
    fn amenity_cards_chase_ecstatic_tiers_is_opt_in_and_off_in_legacy_and_frozen() {
        assert!(!AdvancedAi::new().amenity_cards_chase_ecstatic_tiers);
        assert!(!AdvancedAi::legacy().amenity_cards_chase_ecstatic_tiers);

        let (g, cids) = two_city_content_board();
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
        frozen.enable_amenity_cards_chase_ecstatic_tiers();
        frozen.set_rival_rules_frozen();
        let mut cards = vec!["urban_planning", "new_deal"];
        frozen.promote_ecstatic_amenity_cards(&g, 0, &cids, &mut cards);
        assert_eq!(cards[0], "urban_planning");
    }

    #[test]
    fn promotes_new_deal_or_liberalism_when_crossing_happy_threshold() {
        let (g, cids) = two_city_content_board();
        let off = AdvancedAi::targeting(VictoryTarget::Science);
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_amenity_cards_chase_ecstatic_tiers();

        let mut cards_off = vec!["urban_planning", "new_deal", "liberalism"];
        off.promote_ecstatic_amenity_cards(&g, 0, &cids, &mut cards_off);
        assert_eq!(cards_off[0], "urban_planning");

        let mut cards_on = vec!["urban_planning", "new_deal", "liberalism"];
        on.promote_ecstatic_amenity_cards(&g, 0, &cids, &mut cards_on);
        assert!(
            matches!(cards_on[0], "new_deal" | "liberalism"),
            "expected amenity tier card promoted, got {:?}",
            cards_on
        );
    }
}
