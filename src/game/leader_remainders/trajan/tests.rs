//! The unlock applies to old and new foundations exactly once.
use super::*;

fn board(rules: BaseRuleset, leader: &str) -> Game {
    let mut g = Game::new_with(GameOptions {
        base_ruleset: rules,
        speed: GameSpeed::Online.id().into(),
        barbarians: false,
        ..GameOptions::new(2, 44, 24, 59_108, 250, 0)
    });
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        *tile = crate::world::Tile::new(tile.pos);
        tile.terrain = crate::name!("grassland");
    }
    g.players[0].civ = "Rome".into();
    g.players[1].civ = "Egypt".into();
    Arc::make_mut(&mut Arc::make_mut(&mut g.host).observed_leader_types).insert(0, leader.into());
    g
}

fn early_empire(g: &mut Game) {
    g.players[0]
        .civics
        .extend([crate::name!("code_of_laws"), crate::name!("foreign_trade")]);
    g.apply(
        0,
        &Action::Civic {
            civic: crate::name!("early_empire"),
        },
    )
    .unwrap();
    g.players[0].civic_progress = g.civic_cost("early_empire");
    assert!(g.finish_paid_civic(0));
}

fn monument(g: &Game, cid: u32) -> bool {
    g.cities[&cid].buildings.contains(&crate::name!("monument"))
}

#[test]
fn trajan_waits_in_both_league_profiles_and_caesar_never_gets_the_grant() {
    for rules in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        for leader in ["LEADER_TRAJAN", "LEADER_JULIUS_CAESAR"] {
            let trajan = leader == "LEADER_TRAJAN";
            let mut g = board(rules, leader);
            let home = g.found_city_for(0, (6, 8), None);
            let next = g.found_city_for(0, (13, 8), None);
            let before = trajan && rules == BaseRuleset::Civ6;
            assert_eq!(g.founds_with_a_monument(0), before);
            assert_eq!(monument(&g, home), before);
            assert_eq!(monument(&g, next), before);
            g.players[0].techs.insert(crate::name!("pottery"));
            early_empire(&mut g);
            let later = g.found_city_for(0, (20, 8), None);
            for cid in [home, next, later] {
                assert_eq!(monument(&g, cid), trajan);
                assert!(!g.cities[&cid].buildings.contains(&crate::name!("granary")));
            }
        }
    }
}

#[test]
fn prebuilt_and_queued_monuments_are_resolved_per_founded_city() {
    let mut g = board(BaseRuleset::CplPractice, "LEADER_TRAJAN");
    let home = g.found_city_for(0, (6, 8), None);
    let next = g.found_city_for(0, (13, 8), None);
    let built = Item::Building {
        building: crate::name!("monument"),
    };
    let scout = Item::Unit {
        unit: crate::name!("scout"),
    };
    assert!(g.complete_item(0, home, &built));
    g.players[0].techs.insert(crate::name!("pottery"));
    let city = g.cities.get_mut(&next).unwrap();
    city.queue = vec![built, scout.clone()];
    city.production = 8.0;
    let gold = g.players[0].gold;
    early_empire(&mut g);
    let granary = crate::name!("granary");
    assert!(g.cities[&home].buildings.contains(&granary));
    assert!(monument(&g, next));
    assert_eq!(g.cities[&next].queue, [scout]);
    assert_eq!(g.cities[&next].production, 0.0);
    assert_eq!(g.players[0].gold, gold);
    g.apply_tree_completion(0, false, "early_empire", false);
    assert!(!g.cities[&next].buildings.contains(&granary));
}

#[test]
fn grants_reach_only_the_cities_trajan_founded_and_still_holds() {
    let mut g = board(BaseRuleset::Bbg, "LEADER_TRAJAN");
    let home = g.found_city_for(0, (6, 8), None);
    let lost = g.found_city_for(0, (13, 8), None);
    g.found_city_for(1, (20, 8), None);
    let captured = g.found_city_for(1, (27, 8), None);
    let later = g.found_city_for(1, (34, 8), None);
    g.transfer_city(lost, 1, false);
    g.transfer_city(captured, 0, true);
    g.apply(0, &Action::KeepCity { city: captured }).unwrap();
    early_empire(&mut g);
    g.transfer_city(later, 0, true);
    g.apply(0, &Action::KeepCity { city: later }).unwrap();
    assert!(monument(&g, home));
    for cid in [lost, captured, later] {
        assert!(!monument(&g, cid));
    }
}

#[test]
fn ten_player_capital_has_no_free_culture_until_the_civic() {
    let leaders = [
        "TRAJAN",
        "BARBAROSSA",
        "POUNDMAKER",
        "AMANITORE",
        "JAYAVARMAN",
        "LADY_SIX_SKY",
        "PACHACUTI",
        "PEDRO",
        "PETER_GREAT",
        "SEONDEOK",
    ]
    .map(|key| format!("LEADER_{key}"));
    let mut g = Game::new_ffa_practice(700_229, MapScript::Pangaea, &leaders).unwrap();
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let home = g.player_city_ids(0)[0];
    assert!(!monument(&g, home));
    assert!(g.can_produce(
        0,
        home,
        &Item::Building {
            building: crate::name!("monument")
        }
    ));
    let culture = g.city_yields(home).culture;
    early_empire(&mut g);
    assert!(monument(&g, home));
    assert!(g.city_yields(home).culture > culture);
    assert_eq!(
        g.cities[&home].building_eras[&crate::name!("monument")],
        g.world_era
    );
}
