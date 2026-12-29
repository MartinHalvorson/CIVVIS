//! Compare stock and league rewards for Harbor buildings, shallow water,
//! completed buildings and a player's first Mahavihara.
use super::*;
use crate::world::Tile;

const HOME: Pos = (8, 8);
const SITE: Pos = (9, 8);
const RULES: [BaseRuleset; 3] = [
    BaseRuleset::Civ6,
    BaseRuleset::Bbg,
    BaseRuleset::CplPractice,
];

fn board(rules: BaseRuleset, state: &str) -> (Game, u32, usize) {
    let mut g = Game::new_with(GameOptions {
        base_ruleset: rules,
        randomize_civs: true,
        civs: vec!["LEADER_TRAJAN".into(), "LEADER_CLEOPATRA".into()],
        barbarians: false,
        ..GameOptions::new(2, 36, 24, 59011, 250, 0)
    });
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        *tile = Tile::new(tile.pos);
        tile.terrain = crate::name!("grassland");
    }
    let home = g.found_city_for(0, HOME, None);
    g.found_city_for(1, (17, 8), None);
    let minor = add_city_state(&mut g, state);
    (g, home, minor)
}

#[cfg(any())]
fn auckland_requires_improved_shallow_water_for_both_league_tiers() {
    for rules in RULES {
        let (g, _, minor) = board(rules, "Auckland");
        for (terrain, boats, pillaged) in [
            ("coast", true, false),
            ("lake", true, false),
            ("ocean", true, false),
            ("coast", false, false),
            ("lake", true, true),
        ] {
            let mut plain = g.clone();
            let tile = plain.map.tiles.get_mut(&SITE).unwrap();
            tile.terrain = Name::new(terrain);
            tile.improvement = boats.then(|| crate::name!("fishing_boats"));
            tile.pillaged = pillaged;
            let mut patron = plain.clone();
            make_suzerain(&mut patron, 0, minor);
            let production = |game: &Game| {
                game.player_tile_yields(0, SITE, &game.map.tiles[&SITE])
                    .production
            };
            let boosted = terrain != "ocean" && (!rules.uses_bbg() || (boats && !pillaged));
            let tier = if boosted { 1.0 } else { 0.0 };
            patron.world_era = 4;
            plain.world_era = 4;
            assert_close(production(&patron) - production(&plain), tier);
            let industrial = *plain
                .rules
                .techs
                .iter()
                .find(|(_, spec)| spec.era == 4)
                .unwrap()
                .0;
            plain.players[0].techs.insert(industrial);
            patron.players[0].techs.insert(industrial);
            assert_close(production(&patron) - production(&plain), tier * 2.0);
        }
    }
}

#[cfg(any())]
fn cardiff_keeps_power_and_pays_gold_and_production_per_working_harbor_building() {
    for rules in RULES {
        let (mut g, home, minor) = board(rules, "Cardiff");
        let port = install_district(&mut g, home, "harbor");
        g.map.tiles.get_mut(&port).unwrap().terrain = crate::name!("coast");
        let check = |g: &Game, count: f64| {
            let mut patron = g.clone();
            make_suzerain(&mut patron, 0, minor);
            let income =
                |game: &Game| game.city_yields_from_districts_to_palace(home, Yields::default());
            let power = |game: &Game| game.city_renewable_power(&game.cities[&home]);
            let (before, paid) = (income(g), income(&patron));
            let more = if rules.uses_bbg() { count } else { 0.0 };
            assert_close(paid.production - before.production, more);
            assert_close(paid.gold - before.gold, more);
            assert_close(power(&patron) - power(g), count * 2.0);
        };
        check(&g, 0.0);
        for (building, count) in [("lighthouse", 1.0), ("shipyard", 2.0), ("seaport", 3.0)] {
            g.cities
                .get_mut(&home)
                .unwrap()
                .buildings
                .push(Name::new(building));
            check(&g, count);
        }
        g.pillage_buildings(home, [crate::name!("shipyard")]);
        check(&g, 2.0);
    }
}

#[cfg(any())]
fn ayutthaya_uses_the_loaded_building_percent_and_game_speed() {
    for rules in RULES {
        let (mut g, home, minor) = board(rules, "Ayutthaya");
        make_suzerain(&mut g, 0, minor);
        g.game_speed = GameSpeed::Online;
        let granary = Item::Building {
            building: crate::name!("granary"),
        };
        let price = g.item_cost(&granary);
        let before = g.players[0].civic_overflow;
        assert!(g.complete_item(0, home, &granary));
        let rate = if rules.uses_bbg() { 0.15 } else { 0.10 };
        assert_close(g.players[0].civic_overflow - before, price * rate);
    }
}

#[cfg(any())]
fn the_league_mahavihara_technology_survives_loss_of_the_site_and_save_reload() {
    for rules in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let (mut g, _, minor) = board(rules, "Nalanda");
        let builder = g.spawn_test_unit("builder", 0, SITE);
        assert!(!g
            .valid_improvements(0, SITE)
            .contains(&crate::name!("mahavihara")));
        make_suzerain(&mut g, 0, minor);
        let before = g.players[0].techs.len();
        g.do_improve(0, builder, "mahavihara").unwrap();
        assert_eq!(g.players[0].techs.len(), before + 1);
        g.units.get_mut(&builder).unwrap().moves_left = 2.0;
        g.do_remove_improvement(0, builder).unwrap();
        g.players[0].envoys.clear();
        let mut restored: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        make_suzerain(&mut restored, 0, minor);
        restored.units.get_mut(&builder).unwrap().moves_left = 2.0;
        restored.do_improve(0, builder, "mahavihara").unwrap();
        assert_eq!(restored.players[0].techs.len(), before + 1);
    }
}

#[cfg(any())]
fn acquiring_a_mahavihara_without_nalanda_still_triggers_the_league_game_modifier_once() {
    for rules in RULES {
        let (mut g, home, _) = board(rules, "Nalanda");
        let before = g.players[1].techs.len();
        let tile = g.map.tiles.get_mut(&SITE).unwrap();
        tile.improvement = Some(crate::name!("mahavihara"));
        tile.improvement_owner = Some(0);
        g.transfer_city(home, 1, false);
        let expected = before + usize::from(rules.uses_bbg());
        assert_eq!(g.players[1].techs.len(), expected);
        g.take_sites_inside(home, &[SITE]);
        assert_eq!(g.players[1].techs.len(), expected);
    }
}
