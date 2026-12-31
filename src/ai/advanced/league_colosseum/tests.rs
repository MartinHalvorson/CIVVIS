//! Who goes for the Colosseum early at a league table, and in what order.

use super::*;
use crate::setup::{BaseRuleset, GameSpeed};

/// `majors` majors on plains with a row of mined hills between every two: three
/// strong cities of ours close together, the others' far away.
fn table(majors: usize, ruleset: BaseRuleset) -> (Game, Vec<u32>) {
    let mut options = crate::game::GameOptions::new(majors, 76, 48, 713_018, 250, 0);
    options.barbarians = false;
    options.base_ruleset = ruleset;
    let mut g = Game::new_with(options);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = tile.pos.1 % 2 == 0;
        tile.improvement = tile.hills.then_some(crate::name!("mine"));
        tile.resource = None;
        tile.wonder = None;
    }
    let at = |col: i32, row: i32| crate::hex::offset_to_axial(col, row);
    let ours: Vec<u32> = [(6, 8), (10, 8), (8, 12)]
        .into_iter()
        .map(|(col, row)| g.found_city_for(0, at(col, row), None))
        .collect();
    g.game_speed = GameSpeed::Online;
    g.current = 0;
    g.turn = 50;
    g.players[0].civ = "Rome".to_string();
    for tech in ["mining", "masonry", "bronze_working", "construction"] {
        g.players[0].techs.insert(Name::new(tech));
    }
    for civic in ["political_philosophy", "games_recreation"] {
        g.players[0].civics.insert(Name::new(civic));
    }
    for cid in &ours {
        for pos in g.wdisk(g.cities[cid].pos, 2) {
            let tile = g.map.tiles.get_mut(&pos).unwrap();
            if tile.owner_city.is_none() {
                tile.owner_city = Some(*cid);
                g.cities.get_mut(cid).unwrap().owned_tiles.push(pos);
            }
        }
        let city = g.cities.get_mut(cid).unwrap();
        city.pop = 10;
        city.queue.clear();
    }
    g.board_written();
    (g, ours)
}

fn science() -> AdvancedAi {
    AdvancedAi::targeting(VictoryTarget::Science)
}

fn begins_the_complex(g: &Game, cities: &[u32]) -> Vec<u32> {
    let begun = |cid: &u32| {
        matches!(g.cities[cid].queue.first(), Some(Item::District { district, .. })
            if *district == "entertainment_complex")
    };
    cities.iter().copied().filter(begun).collect()
}

#[test]
fn only_a_science_seat_among_ten_under_the_leagues_rules_wants_it() {
    let (league, _) = table(10, BaseRuleset::Bbg);
    assert!(science().wants_the_league_colosseum(&league, 0));
    for target in [VictoryTarget::Culture, VictoryTarget::Domination] {
        let ai = AdvancedAi::targeting(target);
        assert!(!ai.wants_the_league_colosseum(&league, 0), "{target:?}");
    }
    let mut above = league;
    above.difficulty = "deity".to_string();
    assert!(!science().wants_the_league_colosseum(&above, 0));
    let (stock, _) = table(10, BaseRuleset::Civ6);
    assert!(!science().wants_the_league_colosseum(&stock, 0));
    let (small, _) = table(6, BaseRuleset::Bbg);
    assert!(!science().wants_the_league_colosseum(&small, 0));
}

#[test]
fn its_civic_comes_right_after_the_first_government() {
    let (mut g, _) = table(10, BaseRuleset::Bbg);
    let civic = crate::name!("games_recreation");
    assert!(!science().colosseum_wants_its_civic(&g, 0));
    g.players[0].civics.remove(&civic);
    assert!(science().colosseum_wants_its_civic(&g, 0));
    assert!(!AdvancedAi::targeting(VictoryTarget::Culture).colosseum_wants_its_civic(&g, 0));
    // Until it is known there is nothing to build.
    assert!(science().league_colosseum_step(&g, 0).is_none());
}

#[test]
fn one_city_starts_and_goes_on_until_the_wonder_stands_somewhere() {
    let (mut g, ours) = table(10, BaseRuleset::Bbg);
    let ai = science();
    ai.claim_the_colosseum(&mut g, 0);
    let begun = begins_the_complex(&g, &ours);
    assert_eq!(begun.len(), 1);
    ai.claim_the_colosseum(&mut g, 0);
    assert_eq!(begins_the_complex(&g, &ours), begun, "the city goes on");

    for cid in &ours {
        g.cities.get_mut(cid).unwrap().queue.clear();
    }
    let far = crate::hex::offset_to_axial(60, 40);
    g.map.tiles.get_mut(&far).unwrap().wonder = Some(crate::name!("colosseum"));
    ai.claim_the_colosseum(&mut g, 0);
    assert!(begins_the_complex(&g, &ours).is_empty());
}

#[test]
fn a_settler_under_way_is_not_put_off() {
    let (mut g, ours) = table(10, BaseRuleset::Bbg);
    let settler = Item::Unit {
        unit: crate::name!("settler"),
    };
    for cid in &ours {
        g.cities.get_mut(cid).unwrap().queue = vec![settler.clone()];
    }
    science().claim_the_colosseum(&mut g, 0);
    assert!(begins_the_complex(&g, &ours).is_empty());
}

#[test]
fn after_the_complex_comes_the_arena_then_the_wonder_with_its_woods() {
    let (mut g, ours) = table(10, BaseRuleset::Bbg);
    let ai = science();
    let (cid, start) = ai.league_colosseum_step(&g, 0).expect("a city can start");
    let Item::District { district, pos } = start else {
        panic!("the Complex comes first: {start:?}");
    };
    assert!(ours.contains(&cid));
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(district, pos);
    let tile = g.map.tiles.get_mut(&pos).unwrap();
    tile.district = Some(district);
    tile.improvement = None;
    g.board_written();
    let arena = Item::Building {
        building: crate::name!("arena"),
    };
    assert_eq!(ai.league_colosseum_step(&g, 0), Some((cid, arena)));

    let city = g.cities.get_mut(&cid).unwrap();
    city.buildings.push(crate::name!("arena"));
    g.board_written();
    let (builder, wonder) = ai.league_colosseum_step(&g, 0).expect("the Wonder is next");
    assert_eq!(builder, cid);
    assert!(matches!(&wonder, Item::Wonder { wonder, .. } if *wonder == "colosseum"));
    assert!(ai.chops_for_the_colosseum(&g, 0, &wonder));
    assert!(!AdvancedAi::targeting(VictoryTarget::Culture).chops_for_the_colosseum(&g, 0, &wonder));
}
