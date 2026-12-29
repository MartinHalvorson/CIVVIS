//! League scientists, engineers and merchants, through paid recruitment.
use super::tests::{offer_in, retire};
use super::*;

fn offered(base_ruleset: BaseRuleset, id: &str, districts: &[&str]) -> (Game, u32) {
    let g = Game::new_with(GameOptions {
        base_ruleset,
        barbarians: false,
        ..GameOptions::new(1, 24, 16, 95_018, 250, 0)
    });
    offer_in(g, id, districts)
}

const RULES: [BaseRuleset; 3] = [
    BaseRuleset::Civ6,
    BaseRuleset::Bbg,
    BaseRuleset::CplPractice,
];

#[cfg(any())]
fn euclid_trades_the_second_boost_for_a_district_and_turing_finishes_boosted_computers() {
    for rules in RULES {
        let league = rules.uses_bbg();
        let (mut g, city) = offered(rules, "euclid", &["campus"]);
        let had = g.city_specialty_district_capacity(&g.cities[&city]);
        let boosts = g.players[0].boosted_techs.len();
        retire(&mut g, "euclid");
        assert!(g.players[0]
            .boosted_techs
            .contains(&crate::name!("mathematics")));
        assert_eq!(
            g.players[0].boosted_techs.len() - boosts,
            if league { 1 } else { 2 }
        );
        assert_eq!(
            g.city_specialty_district_capacity(&g.cities[&city]),
            had + usize::from(league)
        );

        let (mut g, _) = offered(rules, "alan_turing", &["campus"]);
        let mut fresh = g.clone();
        let computers = crate::name!("computers");
        g.grant_eureka(0, computers);
        retire(&mut g, "alan_turing");
        assert_eq!(g.players[0].techs.contains(&computers), league);
        retire(&mut fresh, "alan_turing");
        assert!(fresh.players[0].boosted_techs.contains(&computers));
        assert!(!fresh.players[0].techs.contains(&computers));
    }
}

#[cfg(any())]
fn league_nobel_pays_a_point_and_breedlove_adds_a_trade_route() {
    for rules in RULES {
        let extra = i64::from(rules.uses_bbg());
        let (mut g, _) = offered(rules, "alfred_nobel", &["campus"]);
        let before = g.players[0].dvp;
        retire(&mut g, "alfred_nobel");
        assert_eq!(g.players[0].dvp, before + extra);
        assert_eq!(
            g.players[0]
                .counters
                .get("dvp:great_person")
                .copied()
                .unwrap_or(0),
            extra
        );
        let (mut g, _) = offered(rules, "sarah_breedlove", &["commercial_hub"]);
        // The first route opens at Foreign Trade, even on a table that
        // gives out a Modern Merchant early.
        g.players[0].civics.insert(crate::name!("foreign_trade"));
        let before = g.trade_capacity(0);
        assert!(before > 0);
        retire(&mut g, "sarah_breedlove");
        assert_eq!(g.trade_capacity(0), before + extra);
        assert_eq!(
            g.great_person_bonus(0, "great_person:trade_partner_tourism_pct"),
            25.0
        );
    }
}

#[cfg(any())]
fn mendeleev_keeps_chemistry_and_only_speeds_up_research_labs() {
    for rules in RULES {
        let (mut g, city) = offered(rules, "dmitri_mendeleev", &["campus"]);
        let multiplier = |g: &Game, id: &str| {
            g.item_prod_mult(
                0,
                city,
                Some(&Item::Building {
                    building: Name::new(id),
                }),
            )
        };
        let before = multiplier(&g, "research_lab");
        let other = multiplier(&g, "university");
        retire(&mut g, "dmitri_mendeleev");
        assert!(g.players[0]
            .boosted_techs
            .contains(&crate::name!("chemistry")));
        assert_eq!(multiplier(&g, "university"), other);
        let increase = if rules.uses_bbg() { 0.5 } else { 0.0 };
        assert!((multiplier(&g, "research_lab") - before - increase).abs() < 1e-9);
    }
}

#[cfg(any())]
fn sinan_spends_both_charges_on_local_housing_and_amenities_in_the_league() {
    for rules in RULES {
        let (mut g, city) = offered(rules, "mimar_sinan", &[]);
        let kept = g.cities[&city].keepsakes;
        retire(&mut g, "mimar_sinan");
        let after = g.cities[&city].keepsakes;
        let gain = if rules.uses_bbg() { 2 } else { 0 };
        assert_eq!(
            (
                after.housing - kept.housing,
                after.amenities - kept.amenities
            ),
            (gain, gain)
        );
        assert_eq!(
            g.great_person_bonus(0, "great_person:industrial_zone_culture_bomb"),
            if rules.uses_bbg() { 0.0 } else { 1.0 }
        );
    }
}

#[cfg(any())]
fn aalto_gives_gold_only_to_breathtaking_tiles_of_his_own_city() {
    for rules in RULES {
        let (mut g, city) = offered(rules, "alvar_aalto", &[]);
        let at = g.cities[&city]
            .owned_tiles
            .iter()
            .copied()
            .find(|&p| p != g.cities[&city].pos)
            .unwrap();
        *g.map.tiles.get_mut(&at).unwrap() = Tile::new(at);
        let tile = g.map.tiles.get_mut(&at).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.owner_city = Some(city);
        let appeal = g.tile_appeal(at);
        let gold = |g: &Game| g.player_tile_yields(0, at, &g.map.tiles[&at]).gold;
        let before = gold(&g);
        retire(&mut g, "alvar_aalto");
        assert_eq!(g.tile_appeal(at), appeal + 1);
        for target in [3, 4, 5] {
            let mut tile = g.clone();
            tile.cities.get_mut(&city).unwrap().keepsakes.appeal = (target - appeal) as i16;
            assert_eq!(tile.tile_appeal(at), target);
            let extra = if rules.uses_bbg() && target >= 4 {
                2.0
            } else {
                0.0
            };
            assert_eq!(gold(&tile), before + extra);
            tile.map.tiles.get_mut(&at).unwrap().owner_city = None;
            assert_eq!(gold(&tile), before);
        }
    }
}
