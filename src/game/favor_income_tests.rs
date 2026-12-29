//! Diplomatic Favor a turn, against the live host's own breakdown.
use super::*;

/// Three majors who have met, each with a capital.
fn three_majors(seed: u64) -> (Game, u32) {
    let mut game = Game::new_full(3, 26, 16, seed, 300, 0, false);
    for pid in 0..3 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("every major starts with a Settler");
        game.found_city_for(pid, game.units[&settler].pos, None);
    }
    let capital = game.player_city_ids(0)[0];
    (game, capital)
}

fn mission(game: &mut Game, from: usize, to: usize, kind: &str) {
    let sent = game.turn;
    game.players[from].diplomatic_missions.insert(
        to,
        DiplomaticMission {
            kind: kind.to_string(),
            sent,
        },
    );
}

/// The top bar and the Great People screen print what a turn brings, and the
/// kinds whose points come in as Faith; the turn must then bring just that.
#[cfg(any())]
fn what_a_seat_is_told_a_turn_brings_is_what_it_brings() {
    let (mut game, _) = three_majors(774_600);
    game.players[0].government = Some("monarchy".into());
    game.players[0].gpp.insert("prophet".into(), 12.0);
    let told = &crate::obs::observation(&game, 0)["me"];
    let favor = game.favor_per_turn(0);
    assert!(favor > 0.0);
    assert_eq!(
        told["favor_per_turn"].as_f64(),
        Some(crate::obs::round1(favor))
    );
    assert_eq!(told["gpp_as_faith"], serde_json::json!([]));
    let before = game.players[0].diplomatic_favor;
    game.process_diplomacy(0);
    assert_eq!(game.players[0].diplomatic_favor, before + favor);

    game.players[0].religion = Some("Buddhism".into());
    let told = &crate::obs::observation(&game, 0)["me"];
    assert_eq!(told["gpp_as_faith"], serde_json::json!(["prophet"]));
}

fn build_quarter(game: &mut Game, city: u32) -> Pos {
    let quarter = crate::name!("diplomatic_quarter");
    let site = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != game.cities[&city].pos)
        .unwrap();
    game.map.tiles.get_mut(&site).unwrap().district = Some(quarter);
    let districts = &mut game.cities.get_mut(&city).unwrap().districts;
    districts.insert(quarter, site);
    site
}

/// Live Deity `civvis-t11-20261222T211604Z`, t90: "+4 from Embassies" with a
/// Diplomatic Quarter, beside the Government's and the Suzerain's Favor.
#[cfg(any())]
fn the_diplomatic_quarter_pays_for_each_foreign_mission() {
    let (mut game, capital) = three_majors(774_601);
    mission(&mut game, 1, 0, "delegation");
    mission(&mut game, 2, 0, "embassy");
    mission(&mut game, 0, 1, "embassy");
    assert_eq!(game.foreign_mission_favor(0), 0.0, "no Quarter, no Favor");

    let site = build_quarter(&mut game, capital);
    assert_eq!(game.foreign_mission_favor(0), 2.0, "one for each received");
    assert_eq!(
        game.foreign_mission_favor(1),
        0.0,
        "the sender earns nothing"
    );

    // It reaches the bank through the turn's own accounting.
    let mut without = game.clone();
    without.players[1].diplomatic_missions.remove(&0);
    without.players[2].diplomatic_missions.remove(&0);
    game.process_diplomacy(0);
    without.process_diplomacy(0);
    let gained = game.players[0].diplomatic_favor - without.players[0].diplomatic_favor;
    assert_eq!(gained, 2.0);

    // Neither a pillaged Quarter nor a fallen civilization's mission pays.
    let mut fallen = game.clone();
    fallen.players[2].alive = false;
    assert_eq!(fallen.foreign_mission_favor(0), 1.0);
    game.map.tiles.get_mut(&site).unwrap().pillaged = true;
    assert_eq!(game.foreign_mission_favor(0), 0.0);
}

/// Totals read beside the live host's "Excess Grievances Penalty" on
/// 2026-12-16..22: 150 and 217 cost nothing, 540 cost 6 and 781 cost 10.
#[cfg(any())]
fn grievances_cost_favor_only_past_two_hundred() {
    let (mut game, _) = three_majors(774_602);
    for (first, second, penalty) in [
        (0.0, 0.0, 0.0),
        (150.0, 0.0, 0.0),
        (217.0, 0.0, 0.0),
        (250.0, 0.0, 1.0),
        (411.0, 129.0, 6.0),
        (616.0, 165.0, 10.0),
        (5_000.0, 0.0, 10.0),
    ] {
        game.players[1].grievances.insert(0, first);
        game.players[2].grievances.insert(0, second);
        let held = first + second;
        assert_eq!(game.grievance_favor_penalty(0), penalty, "{held} held");
    }
}

/// `civvis-t12-20261224T012734Z`, turns 98, 100 and 114: what we hold against
/// others is taken off first.
#[cfg(any())]
fn grievances_of_our_own_offset_the_favor_others_cost_us() {
    let (mut game, _) = three_majors(774_603);
    for (held, ours, penalty) in [
        (561.0, 0.0, 7.0),
        (561.0, 43.0, 6.0),
        (561.0, 343.0, 0.0),
        (570.0, 294.0, 1.0),
    ] {
        game.players[1].grievances.insert(0, held);
        game.players[0].grievances.insert(2, ours);
        assert_eq!(
            game.grievance_favor_penalty(0),
            penalty,
            "{held} against us, {ours} ours"
        );
    }
}
