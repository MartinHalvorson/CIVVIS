use super::*;
use crate::game::city_state_unique_tests::{add_city_state, install_district, make_suzerain};

const SITE: Pos = (15, 12);

fn board(base_ruleset: BaseRuleset) -> (Game, usize) {
    let mut game = Game::new_with(GameOptions {
        base_ruleset,
        barbarians: false,
        ..GameOptions::new(2, 44, 24, 89011, 200, 0)
    });
    for id in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(id);
    }
    for tile in game.map.tiles.values_mut() {
        *tile = crate::world::Tile::new(tile.pos);
        tile.terrain = crate::name!("plains");
    }
    game.players[0].civ = "Egypt".into();
    game.players[1].civ = "Sumeria".into();
    game.place_city(0, (8, 12), None);
    game.place_city(1, (20, 12), None);
    let minor = add_city_state(&mut game, "Preslav");
    (game, minor)
}

#[cfg(any())]
fn preslav_pays_once_from_the_first_turn_and_only_with_its_bonus() {
    for (rules, bare, built) in [
        (BaseRuleset::Civ6, 0.0, 6.0),
        (BaseRuleset::Bbg, 40.0, 40.0),
        (BaseRuleset::CplPractice, 40.0, 40.0),
    ] {
        let (mut g, minor) = board(rules);
        let id = g.found_city_for(0, SITE, None);
        assert!(g.cities[&id].buildings.is_empty());
        let rate = |g: &Game| {
            let ctx = g.loyalty_empire_ctx(0);
            let city = &g.cities[&id];
            let rate = g.city_loyalty_per_turn(city);
            assert_eq!(g.city_loyalty_per_turn_with_ctx(city, Some(&ctx)), rate);
            rate
        };
        let baseline = rate(&g);
        make_suzerain(&mut g, 0, minor);
        assert_eq!(rate(&g), baseline + bare, "{rules:?}");
        install_district(&mut g, id, "encampment");
        g.cities.get_mut(&id).unwrap().buildings.extend([
            crate::name!("barracks"),
            crate::name!("armory"),
            crate::name!("military_academy"),
        ]);
        let in_force = rate(&g);
        g.active_congress_effects.push(CongressEffect {
            resolution: "sovereignty".into(),
            outcome: "B".into(),
            target: "militaristic".into(),
            expires: g.turn + 1,
        });
        let disabled = rate(&g);
        assert_eq!(in_force, disabled + built, "{rules:?}");
        g.active_congress_effects.clear();
        make_suzerain(&mut g, 1, minor);
        assert_eq!(rate(&g), disabled, "tied envoys, {rules:?}");
    }
}

#[cfg(any())]
fn preslav_changes_the_planned_site_and_its_bounds_by_the_same_amount() {
    for (rules, bonus) in [
        (BaseRuleset::Civ6, 0.0),
        (BaseRuleset::Bbg, 40.0),
        (BaseRuleset::CplPractice, 40.0),
    ] {
        let (mut g, minor) = board(rules);
        let estimate = |g: &Game| {
            let ctx = g.loyalty_empire_ctx(0);
            let planned = g.speculative_settlement_loyalty_per_turn(0, SITE, Some(&ctx));
            let SpeculativeLoyaltyBounds::Range { base } =
                g.speculative_settlement_loyalty_bounds(0, SITE, &ctx)
            else {
                panic!("expected an ordinary site on {rules:?}");
            };
            let mut settled = g.speculative_clone();
            let id = settled.found_city_for(0, SITE, None);
            assert_eq!(
                planned,
                settled.settlement_loyalty_per_turn(&settled.cities[&id])
            );
            [base, planned]
        };
        let before = estimate(&g);
        make_suzerain(&mut g, 0, minor);
        assert_eq!(estimate(&g), before.map(|x| x + bonus), "{rules:?}");
    }
}
