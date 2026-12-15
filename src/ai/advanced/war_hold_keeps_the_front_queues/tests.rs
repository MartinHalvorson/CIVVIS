use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::rules::Yields;
use crate::setup::GameSpeed;
use std::sync::Arc;

const GENE: &str = "war-hold-keeps-the-front-queues";

/// Two Theater cities of ours (seven citizens, empty queues, Online turn 100,
/// the culture slot claim's technologies and civics known), a rival major we
/// are at war with, and one rival Swordsman two tiles from our first city.
/// Returns the board, a Recovery plan that names no threatened city, the
/// front city and the rear one.
fn war_board() -> (Game, StrategicPlan, u32, u32) {
    let mut g = Game::new_full(
        2,
        64,
        40,
        crate::rng::fixture_seed("WARHOLDFRONT", 1),
        250,
        0,
        false,
    );
    for pid in 0..2 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|id| g.units[id].kind == "settler")
            .expect("every major starts with a settler");
        g.found_city_for(pid, g.units[&settler].pos, None);
        g.remove_unit(settler);
    }
    while g.player_city_ids(0).len() < 2 {
        let pos = g
            .map
            .tiles
            .values()
            .filter(|tile| {
                g.rules.is_passable(tile)
                    && !g.rules.is_water(tile)
                    && tile.owner_city.is_none()
                    && tile.district.is_none()
                    && tile.wonder.is_none()
                    && g.cities
                        .values()
                        .all(|city| g.wdist(city.pos, tile.pos) >= 10)
            })
            .map(|tile| tile.pos)
            .min()
            .expect("room for the rear city");
        g.found_city_for(0, pos, None);
    }
    for pid in 0..2 {
        for unit in g.player_unit_ids(pid) {
            g.remove_unit(unit);
        }
    }
    g.game_speed = GameSpeed::Online;
    g.turn = 100;
    for tech in [
        "astrology",
        "writing",
        "currency",
        "celestial_navigation",
        "mining",
        "bronze_working",
        "pottery",
    ] {
        g.players[0].techs.insert(Name::new(tech));
    }
    for civic in ["drama_poetry", "mysticism"] {
        g.players[0].civics.insert(Name::new(civic));
    }
    let cities = g.player_city_ids(0);
    for &cid in &cities {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = 7;
        city.queue.clear();
        crate::game::install_test_district(&mut g, cid, "theater_square");
        Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            cid,
            Yields {
                production: 20.0,
                ..Default::default()
            },
        );
    }
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    let (front, rear) = (cities[0], cities[1]);
    let front_pos = g.cities[&front].pos;
    let spot = g
        .map
        .tiles
        .values()
        .filter(|tile| {
            g.rules.is_passable(tile)
                && !g.rules.is_water(tile)
                && tile.district.is_none()
                && g.wdist(tile.pos, front_pos) == 2
        })
        .map(|tile| tile.pos)
        .min()
        .expect("land two tiles from the front city");
    g.spawn_test_unit("swordsman", 1, spot);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: g.turn,
        rush: false,
    };
    let rear_set = seat(true).rear_cities_under_the_war_hold(&g, 0, &plan);
    assert!(
        rear_set.contains(&rear) && !rear_set.contains(&front),
        "fixture: the Swordsman presses the front city only ({rear_set:?})"
    );
    (g, plan, front, rear)
}

/// A Culture seat with the slot claim and the war's hold, and this gene when
/// `gene`.
fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_culture_seat_fills_its_district_slots();
    ai.enable_threatened_war_holds_the_claims();
    if gene {
        ai.enable_war_hold_keeps_the_front_queues();
    }
    ai
}

fn district_at_head(g: &Game, cid: u32) -> bool {
    matches!(g.cities[&cid].queue.first(), Some(Item::District { .. }))
}

#[cfg(any())]
fn the_gene_is_opt_in_and_ships_off_in_both_controllers() {
    opt_in_off_in_both_controllers(GENE, |ai| ai.war_hold_keeps_the_front_queues);
}

/// Under the hold the front is every city outside the rear set; without the
/// hold, the war, or the gene there is no front.
#[cfg(any())]
fn the_front_is_read_only_under_the_war_hold() {
    let (g, plan, front, _) = war_board();
    assert_eq!(
        seat(true).war_hold_front_cities(&g, 0, &plan),
        Some(BTreeSet::from([front]))
    );
    assert_eq!(seat(false).war_hold_front_cities(&g, 0, &plan), None, "off");
    let mut no_hold = seat(true);
    no_hold.disable_threatened_war_holds_the_claims();
    assert_eq!(no_hold.war_hold_front_cities(&g, 0, &plan), None, "no hold");
    let mut peace = g.clone();
    peace.at_war.clear();
    assert_eq!(
        seat(true).war_hold_front_cities(&peace, 0, &plan),
        None,
        "at peace"
    );
}

/// T11 013159Z t85: Paris, Defend Paris short 250 power, filled its free slot
/// with a Commercial Hub. With the gene the front city keeps its queue and
/// the rear city still fills its slot.
#[cfg(any())]
fn a_front_city_takes_no_district_slot_under_the_hold() {
    let (g, plan, front, rear) = war_board();
    let mut off = g.clone();
    seat(false).claim_culture_slots(&mut off, 0, &plan);
    assert!(
        district_at_head(&off, front),
        "off: the front city fills its slot"
    );
    assert!(
        district_at_head(&off, rear),
        "off: the rear city fills its slot"
    );
    let mut on = g.clone();
    seat(true).claim_culture_slots(&mut on, 0, &plan);
    assert!(
        on.cities[&front].queue.is_empty(),
        "on: the front city keeps its queue"
    );
    assert!(
        district_at_head(&on, rear),
        "on: the rear city still fills its slot"
    );
}
