use super::super::CITY_MAX_HP;
use super::*;
use crate::game::{Action, HostMenuEntry};
use std::sync::Arc;

/// A capital at peace holding a paused Theater Square foundation with 40 of
/// 70 banked, a Warrior at the head of its queue, and the host's quotes:
/// `theater_turns` for the Theater, three for the Warrior. The seat aims at
/// Culture with `paused-district-finishes` on.
fn board(theater_turns: f64) -> (Game, u32, Item, Item, AdvancedAi) {
    let mut g = Game::new_full(
        2,
        74,
        46,
        crate::rng::fixture_seed("PAUSEDDISTRICT", 46_056),
        200,
        0,
        false,
    );
    g.current = 0;
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let cid = g.player_city_ids(0)[0];
    for unit in g.player_unit_ids(0) {
        g.remove_unit(unit);
    }
    if let Some(barb) = g.barb_pid {
        for uid in g
            .units
            .values()
            .filter(|unit| unit.owner == barb)
            .map(|unit| unit.id)
            .collect::<Vec<_>>()
        {
            g.remove_unit(uid);
        }
    }
    g.barb_camps.clear();
    g.players[0].civics.insert(Name::new("drama_poetry"));
    let site = g
        .district_sites(cid, crate::name!("theater_square"))
        .into_iter()
        .next()
        .expect("the capital has a Theater Square site");
    let theater = Item::District {
        district: crate::name!("theater_square"),
        pos: site,
    };
    g.apply(
        0,
        &Action::Produce {
            city: cid,
            item: theater.clone(),
        },
    )
    .unwrap();
    let warrior = Item::Unit {
        unit: Name::new("warrior"),
    };
    g.apply(
        0,
        &Action::Produce {
            city: cid,
            item: warrior.clone(),
        },
    )
    .unwrap();
    let c = g.cities.get_mut(&cid).unwrap();
    c.hp = CITY_MAX_HP;
    c.production = 0.0;
    c.production_progress
        .insert(Game::item_progress_key(&theater), 40.0);
    assert!(
        g.map.tiles[&site].district_foundation.is_some(),
        "the Theater Square stands as a foundation"
    );
    assert_eq!(g.cities[&cid].queue.first(), Some(&warrior));
    Arc::make_mut(&mut g.host_buildable).insert(
        cid,
        [
            (
                Game::production_block_key(&theater),
                HostMenuEntry {
                    cost: Some(70.0),
                    turns: Some(theater_turns),
                },
            ),
            (
                Game::production_block_key(&warrior),
                HostMenuEntry {
                    cost: Some(20.0),
                    turns: Some(3.0),
                },
            ),
        ]
        .into(),
    );
    let mut ai = AdvancedAi::new();
    ai.enable_paused_district_finishes();
    ai.retarget(VictoryTarget::Culture);
    (g, cid, theater, warrior, ai)
}

#[test]
fn the_gene_is_an_off_by_default_opt_in() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "culture-seat-finishes-the-paused-theater",
        |ai| ai.culture_seat_finishes_the_paused_theater,
    );
}

#[test]
fn off_a_paused_theater_five_turns_out_waits() {
    let (mut g, cid, _, warrior, ai) = board(5.0);
    assert!(ai.paused_district_finish_item(&g, 0, cid).is_none());
    ai.claim_paused_district_finishes(&mut g, 0);
    assert_eq!(g.cities[&cid].queue.first(), Some(&warrior));
}

#[test]
fn a_culture_seat_at_peace_finishes_its_theater_five_turns_out() {
    let (mut g, cid, theater, _, mut ai) = board(5.0);
    ai.enable_culture_seat_finishes_the_paused_theater();
    ai.claim_paused_district_finishes(&mut g, 0);
    assert_eq!(g.cities[&cid].queue.first(), Some(&theater));
}

#[test]
fn past_the_reach_at_war_or_another_aim_waits() {
    for case in ["past the reach", "at war", "science"] {
        let (mut g, cid, _, warrior, mut ai) =
            board(if case == "past the reach" { 7.0 } else { 5.0 });
        ai.enable_culture_seat_finishes_the_paused_theater();
        match case {
            "at war" => {
                g.at_war.insert((0, 1));
            }
            "science" => ai.retarget(VictoryTarget::Science),
            _ => {}
        }
        assert!(
            ai.paused_district_finish_item(&g, 0, cid).is_none(),
            "{case}"
        );
        ai.claim_paused_district_finishes(&mut g, 0);
        assert_eq!(g.cities[&cid].queue.first(), Some(&warrior), "{case}");
    }
}

#[test]
fn the_stock_two_turns_still_take_any_head() {
    let (mut g, cid, theater, _, mut ai) = board(2.0);
    ai.enable_culture_seat_finishes_the_paused_theater();
    g.at_war.insert((0, 1));
    ai.claim_paused_district_finishes(&mut g, 0);
    assert_eq!(g.cities[&cid].queue.first(), Some(&theater));
}

#[test]
fn a_settler_walls_or_a_project_outranks_the_wider_window() {
    let (g, _, _, warrior, mut ai) = board(5.0);
    ai.enable_culture_seat_finishes_the_paused_theater();
    for (item, keeps) in [
        (
            Item::Unit {
                unit: Name::new("settler"),
            },
            true,
        ),
        (
            Item::Building {
                building: Name::new("walls"),
            },
            true,
        ),
        (
            Item::Project {
                project: Name::new("launch_earth_satellite"),
            },
            true,
        ),
        (warrior, false),
        (
            Item::Building {
                building: Name::new("granary"),
            },
            false,
        ),
    ] {
        assert_eq!(
            AdvancedAi::head_outranks_the_paused_theater(&g, &item),
            keeps,
            "{item:?}"
        );
    }
    assert_eq!(
        ai.paused_district_window(&g, 0, crate::name!("campus")),
        PAUSED_DISTRICT_FINISH_TURNS
    );
    assert_eq!(
        ai.paused_district_window(&g, 0, crate::name!("theater_square")),
        CULTURE_PAUSED_THEATER_TURNS
    );
}
