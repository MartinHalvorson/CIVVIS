use super::super::{GrandStrategy, StrategicPlan, VictoryTarget};
use super::*;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Three majors; we hold two cities of 40 Production and 60 Science at war
/// with player 1, which fields three times our power. We own one Spearman
/// and know Bronze Working and every ancestor of Military Tactics.
fn at_war() -> (Game, AdvancedAi) {
    let mut g = Game::new(3, 30, 20, 261223, 250, 0);
    for pid in 0..3 {
        for uid in g.player_unit_ids(pid) {
            g.remove_unit(uid);
        }
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    g.found_city_for(0, (6, 10), None);
    g.found_city_for(0, (14, 10), None);
    let adjustments: BTreeMap<_, _> = g
        .player_city_ids(0)
        .into_iter()
        .map(|cid| {
            (
                cid,
                crate::rules::Yields {
                    production: 40.0,
                    science: 60.0,
                    ..Default::default()
                },
            )
        })
        .collect();
    g.observed_city_yield_adjustments = Arc::new(adjustments);
    g.turn = 70;
    g.at_war.insert((0, 1));
    let tactics = crate::name!("military_tactics");
    let known: Vec<_> = g.rules.tech_ancestors[tactics.as_str()]
        .iter()
        .map(|tech| Name::new(tech))
        .collect();
    g.players[0].techs.extend(known);
    g.players[0].techs.insert(crate::name!("bronze_working"));
    g.players[0].research = None;
    g.players[0].strategic_resources.clear();
    g.players[0].counters.remove("strongest_unit_built");
    g.spawn_test_unit("spearman", 0, (7, 11));
    g.observed_military_power = Arc::new(BTreeMap::from([(0, 100.0), (1, 300.0), (2, 50.0)]));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.one_modern_soldier_lifts_every_city = true;
    (g, ai)
}

fn heads(g: &Game) -> Vec<Option<Item>> {
    g.player_city_ids(0)
        .into_iter()
        .map(|cid| g.cities[&cid].queue.first().cloned())
        .collect()
}

fn unit(kind: &str) -> Option<Item> {
    Some(Item::Unit {
        unit: Name::new(kind),
    })
}

#[test]
fn the_pikeman_is_researched_then_one_is_trained() {
    let (mut g, ai) = at_war();
    assert_eq!(
        ai.modern_soldier_research(&g, 0),
        Some(crate::name!("military_tactics"))
    );
    ai.claim_one_modern_soldier(&mut g, 0);
    assert!(!heads(&g).contains(&unit("pikeman")));

    g.players[0].techs.insert(crate::name!("military_tactics"));
    assert_eq!(ai.modern_soldier_research(&g, 0), None);
    ai.claim_one_modern_soldier(&mut g, 0);
    ai.claim_one_modern_soldier(&mut g, 0);
    let pikemen = heads(&g)
        .into_iter()
        .filter(|head| *head == unit("pikeman"))
        .count();
    assert_eq!(pikemen, 1, "{:?}", heads(&g));

    // Once one stands, every city is stronger and nothing more is asked.
    let city = g.player_city_ids(0)[1];
    let before = g.city_strength(city);
    g.spawn_unit("pikeman", 0, (8, 11));
    assert!(g.city_strength(city) >= before + SOLDIER_LIFT_AT_WAR);
    for cid in g.player_city_ids(0) {
        g.cities.get_mut(&cid).unwrap().queue.clear();
    }
    ai.claim_one_modern_soldier(&mut g, 0);
    assert_eq!(heads(&g), vec![None, None]);
}

#[test]
fn the_research_reaches_the_seat() {
    let (mut g, ai) = at_war();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
    };
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(
        g.players[0].research.as_deref(),
        Some("military_tactics"),
        "the forced goal should own the slot"
    );
}

#[test]
fn peace_the_gene_off_and_a_missing_material_ask_for_nothing() {
    let (g, mut ai) = at_war();
    ai.one_modern_soldier_lifts_every_city = false;
    assert_eq!(ai.modern_soldier_research(&g, 0), None);
    ai.one_modern_soldier_lifts_every_city = true;

    let mut quiet = g.clone();
    quiet.at_war.clear();
    quiet.observed_military_power = Arc::new(BTreeMap::from([(0, 100.0), (1, 60.0), (2, 50.0)]));
    assert_eq!(ai.modern_soldier_research(&quiet, 0), None);

    // Iron Working's Swordsman needs Iron we do not have.
    let mut iron = g.clone();
    iron.players[0].techs.insert(crate::name!("iron_working"));
    ai.claim_one_modern_soldier(&mut iron, 0);
    assert!(!heads(&iron).contains(&unit("swordsman")));
}

#[test]
fn it_goes_ahead_of_an_archer_and_of_walls_without_an_enemy_near() {
    let (mut g, ai) = at_war();
    g.players[0].techs.insert(crate::name!("military_tactics"));
    g.players[0].techs.insert(crate::name!("masonry"));
    g.players[0].techs.insert(crate::name!("archery"));
    // Slow enough that neither item finishes this turn.
    let slow: BTreeMap<_, _> = g
        .player_city_ids(0)
        .into_iter()
        .map(|cid| {
            (
                cid,
                crate::rules::Yields {
                    production: 24.0,
                    ..Default::default()
                },
            )
        })
        .collect();
    g.observed_city_yield_adjustments = Arc::new(slow);
    let cities = g.player_city_ids(0);
    let walls = Item::Building {
        building: crate::name!("walls"),
    };
    let queue = |g: &mut Game, city: u32, item: Item| {
        g.cities.get_mut(&city).unwrap().queue.clear();
        g.apply(0, &Action::Produce { city, item }).unwrap();
    };
    for cid in &cities {
        queue(&mut g, *cid, walls.clone());
    }

    // An enemy beside each city: both keep their Walls.
    let mut pressed = g.clone();
    for cid in &cities {
        let at = pressed.cities[cid].pos;
        let pos = pressed
            .map
            .tiles
            .keys()
            .copied()
            .find(|pos| pressed.wdist(*pos, at) == 2 && pressed.unit_ids_at(*pos).is_empty())
            .unwrap();
        pressed.spawn_test_unit("swordsman", 1, pos);
    }
    ai.claim_one_modern_soldier(&mut pressed, 0);
    assert_eq!(
        heads(&pressed),
        vec![Some(walls.clone()), Some(walls.clone())]
    );

    // Nobody near: one city turns to the Pikeman, one keeps its Walls.
    ai.claim_one_modern_soldier(&mut g, 0);
    let now = heads(&g);
    assert_eq!(
        now.iter().filter(|head| **head == unit("pikeman")).count(),
        1
    );
    assert_eq!(
        now.iter()
            .filter(|head| **head == Some(walls.clone()))
            .count(),
        1
    );

    // An Archer in training steps aside too.
    for cid in &cities {
        queue(&mut g, *cid, unit("archer").unwrap());
    }
    ai.claim_one_modern_soldier(&mut g, 0);
    assert_eq!(
        heads(&g)
            .iter()
            .filter(|head| **head == unit("pikeman"))
            .count(),
        1
    );
}
