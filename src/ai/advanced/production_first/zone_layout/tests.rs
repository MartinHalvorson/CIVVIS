//! Where a zone and its Aqueduct go, and for whom.

use super::*;
use crate::ai::advanced::VictoryTarget;
use crate::name::Name;
use crate::setup::BaseRuleset;

/// A city on grass with one mountain two tiles off, for an Aqueduct between the two.
fn city_near_a_mountain(laid_out: bool) -> (Game, u32) {
    let mut g = Game::new_full(1, 24, 16, 43_252_002, 150, 0, false);
    for unit in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(unit);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    let center = (9, 7);
    let peak = (g.wdisk(center, 2).into_iter())
        .find(|pos| g.wdist(center, *pos) == 2)
        .unwrap();
    g.map.tiles.get_mut(&peak).unwrap().terrain = crate::name!("mountain");
    let city = g.found_city_for(0, center, None);
    for tech in ["engineering", "apprenticeship"] {
        g.players[0].techs.insert(Name::new(tech));
    }
    g.cities.get_mut(&city).unwrap().pop = 7;
    for pos in g.wdisk(center, 2) {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        if tile.owner_city.is_none() {
            tile.owner_city = Some(city);
            g.cities.get_mut(&city).unwrap().owned_tiles.push(pos);
        }
    }
    g.current = 0;
    if laid_out {
        g.zone_layout_for = Some(0);
    }
    (g, city)
}

#[test]
fn a_zone_goes_where_aqueducts_can_join_it_and_the_aqueduct_follows() {
    let (mut g, one) = city_near_a_mountain(true);
    let center = g.cities[&one].pos;
    let offered = g.district_sites(one, crate::name!("aqueduct"));
    assert!(!offered.is_empty());
    for plot in g.nbrs(center) {
        let takes = g.takes_a_zone_support(plot, Some(center));
        assert_eq!(takes, offered.contains(&plot), "{plot:?}");
    }
    let zone = crate::name!("industrial_zone");
    let sites = g.district_sites(one, zone);
    let most = (sites.iter())
        .map(|at| g.zone_supports_beside(0, *at))
        .max()
        .unwrap();
    assert!(most >= 1, "a plot beside an Aqueduct's exists");
    let poor = *(sites.iter())
        .find(|at| g.zone_supports_beside(0, **at) == 0)
        .unwrap();
    let order = |pos| Action::Produce {
        city: one,
        item: Item::District {
            district: zone,
            pos,
        },
    };
    g.apply(0, &order(poor)).unwrap();
    let Some(Item::District { pos, .. }) = g.cities[&one].queue.first().cloned() else {
        panic!("the city builds its zone");
    };
    assert_ne!(pos, poor);
    let logged = g.log.last().map(|(_, action)| action.clone());
    assert_eq!(
        logged,
        Some(order(pos)),
        "the plan logs the plot it moved to"
    );
    assert_eq!(g.zone_supports_beside(0, pos), most);
    let (item, paid) = AdvancedAi::zone_support_of(&g, 0, one, "aqueduct", LEARNING).unwrap();
    assert!(paid.gain >= 4.0, "2 points, doubled by the card: {paid:?}");
    let Item::District { pos: beside, .. } = item else {
        panic!("an Aqueduct");
    };
    assert!(g.nbrs(pos).contains(&beside));
}

#[test]
fn for_any_other_seat_the_order_stands() {
    let zone = crate::name!("industrial_zone");
    let moved = |laid_out: bool| {
        let (g, city) = city_near_a_mountain(laid_out);
        (g.district_sites(city, zone).into_iter())
            .filter(|pos| {
                let order = Action::Produce {
                    city,
                    item: Item::District {
                        district: zone,
                        pos: *pos,
                    },
                };
                g.on_the_better_plot(0, &order).is_some()
            })
            .count()
    };
    assert_eq!(moved(false), 0);
    assert!(moved(true) > 0);
}

#[test]
fn only_a_science_seat_among_ten_under_the_leagues_rules_lays_its_zones_out() {
    let named = |majors: usize, ruleset: BaseRuleset, target: VictoryTarget| {
        let mut options = crate::game::GameOptions::new(majors, 76, 48, 713_020, 250, 0);
        options.barbarians = false;
        options.base_ruleset = ruleset;
        let mut g = Game::new_with(options);
        AdvancedAi::targeting(target).lay_out_the_zones(&mut g, 0);
        g.zone_layout_for
    };
    let science = VictoryTarget::Science;
    assert_eq!(named(10, BaseRuleset::Bbg, science), Some(0));
    assert_eq!(named(10, BaseRuleset::Bbg, VictoryTarget::Culture), None);
    assert_eq!(named(10, BaseRuleset::Civ6, science), None);
    assert_eq!(named(6, BaseRuleset::Bbg, science), None);
}

/// EXPERIMENT: the coin arms the layout for any goal and at any table.
#[test]
fn by_coin_a_seat_at_another_table_lays_its_zones_out() {
    let named = |coin: bool| {
        let mut options = crate::game::GameOptions::new(6, 76, 48, 713_021, 250, 0);
        options.barbarians = false;
        let mut g = Game::new_with(options);
        if coin {
            (g.players[0].counters).insert("exp_zones".to_string(), 1);
        }
        AdvancedAi::targeting(VictoryTarget::Culture).lay_out_the_zones(&mut g, 0);
        g.zone_layout_for
    };
    assert_eq!(named(true), Some(0));
    assert_eq!(named(false), None);
}
