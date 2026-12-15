use super::*;
use crate::game::HostMenuEntry;
use std::sync::Arc;

fn board() -> (Game, u32) {
    let mut game = Game::new_full(2, 28, 18, 73_891, 300, 0, false);
    let pos = game
        .units
        .values()
        .find(|unit| unit.owner == 0 && unit.kind == "settler")
        .unwrap()
        .pos;
    let cid = game.found_city_for(0, pos, None);
    game.players[0].civ = "Rome".into();
    game.players[0].techs.extend([
        crate::name!("masonry"),
        crate::name!("castles"),
        crate::name!("siege_tactics"),
    ]);
    (game, cid)
}

fn steel(game: &mut Game) {
    game.players[0].techs.insert(crate::name!("steel"));
    game.grant_urban_defenses(0);
}

#[cfg(any())]
fn steel_closes_new_walls_at_each_tier_but_keeps_real_investment() {
    let (mut g, cid) = board();
    for name in ["walls", "medieval_walls", "renaissance_walls"] {
        let item = Item::Building {
            building: Name::new(name),
        };
        assert!(g.can_produce(0, cid, &item));
        let mut unstarted = g.clone();
        steel(&mut unstarted);
        assert_eq!(unstarted.cities[&cid].wall_hp, 400);
        assert!(!unstarted.can_produce(0, cid, &item));
        assert!(unstarted.do_produce(0, cid, &item).is_err());

        let mut paid = g.clone();
        paid.do_produce(0, cid, &item).unwrap();
        paid.cities.get_mut(&cid).unwrap().production = 0.75;
        steel(&mut paid);
        assert!(paid.can_produce(0, cid, &item));
        assert!(paid.pause_city_production(cid));
        assert!(paid.can_produce(0, cid, &item));
        paid.cities.get_mut(&cid).unwrap().wall_hp -= 1;
        assert!(!paid.can_produce(0, cid, &item));
        paid.cities.get_mut(&cid).unwrap().wall_hp = 400;
        paid.do_produce(0, cid, &item).unwrap();
        assert_eq!(paid.cities[&cid].production, 0.75);
        paid.complete_item(0, cid, &item);
        assert_eq!(paid.cities[&cid].wall_hp, 400);

        g.complete_item(0, cid, &item);
    }
}

#[cfg(any())]
fn a_native_offer_wins_when_the_export_rounds_prior_production_to_zero() {
    let (mut g, cid) = board();
    let item = Item::Building {
        building: crate::name!("medieval_walls"),
    };
    g.complete_item(
        0,
        cid,
        &Item::Building {
            building: crate::name!("walls"),
        },
    );
    steel(&mut g);
    assert!(!g.can_produce(0, cid, &item));
    let menu = Arc::make_mut(&mut g.host_buildable).entry(cid).or_default();
    menu.insert(Game::production_block_key(&item), HostMenuEntry::default());
    assert!(g.can_produce(0, cid, &item));
    Arc::make_mut(&mut g.host_buildable)
        .get_mut(&cid)
        .unwrap()
        .clear();
    assert!(!g.can_produce(0, cid, &item));
}
