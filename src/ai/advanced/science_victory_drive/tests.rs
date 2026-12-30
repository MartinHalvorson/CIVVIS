use super::*;
use crate::ai::StrategicPlan;
use crate::game::{Action, Game};
use crate::Pos;
use std::collections::BTreeSet;

/// A two-player board with one founded city each on a 200-turn clock.
fn board() -> (Game, u32, u32) {
    let seed = crate::rng::fixture_seed("SCIENCEDRIVE", 72);
    let mut g = Game::new(2, 24, 16, seed, 200, 0);
    let found = |g: &mut Game, pid: usize| {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.current = pid;
        g.apply(pid, &Action::FoundCity { unit: settler }).unwrap();
        g.player_city_ids(pid)[0]
    };
    let ours = found(&mut g, 0);
    let theirs = found(&mut g, 1);
    g.current = 0;
    (g, ours, theirs)
}

/// A flat, empty tile of the city for a district.
fn flat_site(g: &mut Game, city: u32) -> Pos {
    let center = g.cities[&city].pos;
    let site = g.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != center && g.map.tiles[position].district.is_none())
        .unwrap();
    let tile = g.map.tiles.get_mut(&site).unwrap();
    tile.terrain = crate::name!("plains");
    tile.feature = None;
    tile.resource = None;
    tile.hills = false;
    site
}

fn install_pad(g: &mut Game, city: u32) -> Pos {
    let site = flat_site(g, city);
    g.map.tiles.get_mut(&site).unwrap().district = Some(crate::name!("spaceport"));
    g.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), site);
    site
}

fn give_techs(g: &mut Game, pid: usize, count: usize) {
    let techs: Vec<Name> = g
        .rules
        .techs
        .keys()
        .take(count)
        .map(|t| Name::new(t))
        .collect();
    g.players[pid].techs.extend(techs);
}

#[test]
fn targeted_launch_uses_banked_progress_instead_of_raw_production_rank() {
    let (mut g, ours, second) = board();
    g.cities.get_mut(&second).unwrap().owner = 0;
    for tech in g.rules.tech_ancestors["rocketry"].clone() {
        g.players[0].techs.insert(Name::new(&tech));
    }
    g.players[0].techs.insert(crate::name!("rocketry"));
    install_pad(&mut g, ours);
    install_pad(&mut g, second);
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        ours,
        crate::rules::Yields {
            production: 100.0,
            ..Default::default()
        },
    );
    let project = Item::Project {
        project: crate::name!("launch_earth_satellite"),
    };
    let cost = g.item_cost_for_city(0, second, &project);
    g.cities
        .get_mut(&second)
        .unwrap()
        .production_progress
        .insert("project:launch_earth_satellite".into(), cost - 1.0);
    assert!(
        AdvancedAi::science_project_build_turns(&g, 0, second, &project)
            < AdvancedAi::science_project_build_turns(&g, 0, ours, &project)
    );
    AdvancedAi::targeting(VictoryTarget::Science).science_production(&mut g, 0);
    assert_eq!(g.cities[&second].queue.first(), Some(&project));
}

#[test]
fn a_rival_flight_is_measured_against_this_games_trip() {
    let (mut g, _, _) = board();
    g.game_speed = crate::setup::GameSpeed::Online;
    g.players[1]
        .science_projects
        .insert("exoplanet_expedition".into());
    g.players[1].exoplanet_distance = 20.0;
    g.players[0].met.insert(1);
    assert_eq!(AdvancedAi::science_support_horizon(&g, 0), 5.0);
}

#[test]
fn a_host_flight_reading_sets_the_support_horizon() {
    let (mut g, _, _) = board();
    g.game_speed = crate::setup::GameSpeed::Online;
    g.players[1]
        .science_projects
        .insert("exoplanet_expedition".into());
    g.players[0].met.insert(1);
    // The simulator's own field stays at zero on a mirrored board.
    let stats = std::sync::Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(1)
        .or_default();
    stats.science_victory_points = Some(23.0);
    stats.science_victory_points_needed = Some(25.0);
    stats.science_victory_points_per_turn = Some(1.0);
    assert_eq!(AdvancedAi::science_support_horizon(&g, 0), 2.0);
}

#[test]
fn a_known_rival_flight_cuts_support_detours_without_private_information() {
    let (mut g, ours, _) = board();
    g.players[1]
        .science_projects
        .insert("exoplanet_expedition".into());
    g.players[1].exoplanet_distance = 49.0;
    // The fixture can spawn within sight; explicitly forget contact first.
    g.players[0].met.clear();
    assert_eq!(
        AdvancedAi::science_support_horizon(&g, 0),
        200.0 - g.turn as f64
    );
    g.players[0].met.insert(1);
    assert_eq!(AdvancedAi::science_support_horizon(&g, 0), 1.0);
    give_techs(&mut g, 0, 30);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_science_victory_drive_2();
    ai.maintain_science_drive(&g, 0);
    assert_eq!(
        ai.science_drive_production_bonus(
            &g,
            0,
            ours,
            &Item::Building {
                building: crate::name!("research_lab")
            }
        ),
        0.0
    );
}

#[test]
fn off_by_default_and_toggles() {
    let ai = AdvancedAi::new();
    assert!(!ai.science_victory_drive, "an opt-in ships off");
    assert!(!ai.science_victory_drive_2, "version 2 also ships off");
    assert!(ai.science_drive().is_none());
    assert!(!AdvancedAi::legacy().science_victory_drive);
    assert!(!AdvancedAi::legacy().science_victory_drive_2);
    let v2 = crate::ai::advanced::genes::gene("science-victory-drive-2")
        .expect("version 2 is registered");
    assert!(v2.opt_in() && v2.screenable() && !v2.live());
    let mut ai = AdvancedAi::new();
    ai.enable_science_victory_drive();
    assert!(ai.science_victory_drive);
    assert!(!ai.science_victory_drive_2);
    ai.enable_science_victory_drive_2();
    assert!(
        !ai.science_victory_drive && ai.science_victory_drive_2,
        "a family seat plays the new implementation, not both versions"
    );
    ai.disable_science_victory_drive_2();
    assert!(!ai.science_victory_drive_2);
    ai.enable_science_victory_drive();
    ai.disable_science_victory_drive();
    assert!(!ai.science_victory_drive);
}

/// `science-drive-answers-the-launch` opens on an outright lead only.
#[test]
fn an_outright_lead_needs_both_science_and_techs() {
    let both = ScienceStanding {
        own_science: 576.0,
        best_rival_science: 392.0,
        own_techs: 77,
        best_rival_techs: 77,
    };
    assert!(both.leads_outright(), "paired seed 51000");
    let thin = ScienceStanding {
        own_science: 288.0,
        best_rival_science: 286.0,
        own_techs: 62,
        best_rival_techs: 67,
    };
    assert!(thin.leads() && !thin.leads_outright(), "live 111154Z t194");
    let tied = ScienceStanding {
        own_science: 80.0,
        best_rival_science: 80.0,
        own_techs: 50,
        best_rival_techs: 44,
    };
    assert!(!tied.leads_outright(), "a tie on science is no lead");
}

#[test]
fn the_standing_leads_and_holds() {
    let ahead = ScienceStanding {
        own_science: 100.0,
        best_rival_science: 80.0,
        own_techs: 40,
        best_rival_techs: 44,
    };
    assert!(ahead.leads(), "leads on science though behind on techs");
    let by_techs = ScienceStanding {
        own_science: 50.0,
        best_rival_science: 80.0,
        own_techs: 44,
        best_rival_techs: 44,
    };
    assert!(by_techs.leads(), "leads on techs though behind on science");
    assert!(
        !by_techs.leads_v2(),
        "version 2 does not mistake parity for a lead"
    );
    let one_tech_ahead = ScienceStanding {
        own_science: 50.0,
        best_rival_science: 80.0,
        own_techs: 45,
        best_rival_techs: 44,
    };
    assert!(
        one_tech_ahead.leads_v2(),
        "one completed tech is a meaningful version-2 lead"
    );
    assert!(
        !ScienceStanding::default().holds_v2(),
        "an unobserved standing cannot keep version 2 driving"
    );
    let slipping = ScienceStanding {
        own_science: 62.0,
        best_rival_science: 80.0,
        own_techs: 41,
        best_rival_techs: 44,
    };
    assert!(!slipping.leads());
    assert!(
        slipping.holds(),
        "within the hold on science and within the tech slack"
    );
    let gone = ScienceStanding {
        own_science: 50.0,
        best_rival_science: 80.0,
        own_techs: 40,
        best_rival_techs: 44,
    };
    assert!(!gone.holds(), "below the hold and past the slack");
}

#[test]
fn a_seat_leading_the_field_drives_after_the_start_and_no_sooner() {
    let (mut g, ours, _) = board();
    give_techs(&mut g, 0, 30);
    give_techs(&mut g, 1, 20);
    let mut ai = AdvancedAi::new();
    ai.maintain_science_drive(&g, 0);
    assert!(ai.science_drive().is_none(), "off: no drive");
    ai.enable_science_victory_drive();
    g.turn = AdvancedAi::science_drive_start(&g) - 1;
    ai.maintain_science_drive(&g, 0);
    assert!(
        ai.science_drive().is_none(),
        "before the start the field is not read"
    );
    g.turn = AdvancedAi::science_drive_start(&g);
    ai.maintain_science_drive(&g, 0);
    let drive = ai
        .science_drive()
        .expect("leading the field in techs drives");
    assert_eq!(drive.launch_city, Some(ours));
    assert!(!drive.assigned);
    assert_eq!(ai.raced_target(), Some(VictoryTarget::Science));
    assert!(ai.science_drive_opens(GrandStrategy::Conquest));
    assert!(!ai.science_drive_opens(GrandStrategy::Recovery));
    ai.disable_science_victory_drive();
    ai.maintain_science_drive(&g, 0);
    assert!(
        ai.science_drive().is_none(),
        "switching the gene off clears the state"
    );
}

#[test]
fn a_seat_behind_the_field_does_not_drive_but_an_assigned_one_does() {
    let (mut g, _, _) = board();
    give_techs(&mut g, 0, 20);
    give_techs(&mut g, 1, 30);
    g.record_contact(0, 1);
    g.players[0].tourism_lifetime = 100_000.0;
    g.players[1].culture_lifetime = 100.0;
    g.turn = AdvancedAi::science_drive_start(&g);
    let mut ai = AdvancedAi::new();
    ai.enable_science_victory_drive();
    ai.maintain_science_drive(&g, 0);
    assert!(
        ai.science_drive().is_none(),
        "behind on techs and level on science"
    );
    assert_eq!(ai.raced_target(), None);

    let mut assigned = AdvancedAi::targeting(VictoryTarget::Science);
    assigned.enable_science_victory_drive();
    g.turn = 1;
    assigned.maintain_science_drive(&g, 0);
    assert!(
        assigned.science_drive().is_some_and(|d| d.assigned),
        "the assigned lane drives from turn one"
    );

    let mut other = AdvancedAi::targeting(VictoryTarget::Culture);
    other.enable_science_victory_drive();
    give_techs(&mut g, 0, 40);
    g.turn = AdvancedAi::science_drive_start(&g);
    other.maintain_science_drive(&g, 0);
    assert!(
        other.science_drive().is_none(),
        "a seat assigned another lane never drives"
    );
}

/// `science-drive-answers-the-launch`: a seat assigned another lane
/// drives once a met rival has landed a space project and we lead, races
/// Science beside its lane while it does, and not before the landing.
#[test]
fn another_lane_answers_a_rival_launch_when_it_leads() {
    let (mut g, ours, _) = board();
    give_techs(&mut g, 0, 40);
    give_techs(&mut g, 1, 30);
    // An outright lead: the techs, and the science a turn of a Library.
    let site = flat_site(&mut g, ours);
    g.map.tiles.get_mut(&site).unwrap().district = Some(crate::name!("campus"));
    let city = g.cities.get_mut(&ours).unwrap();
    city.districts.insert(crate::name!("campus"), site);
    city.buildings.push(crate::name!("library"));
    assert!(
        AdvancedAi::science_standing(&g, 0).leads_outright(),
        "{:?}",
        AdvancedAi::science_standing(&g, 0)
    );
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.turn = 150;
    for lane in [VictoryTarget::Diplomacy, VictoryTarget::Culture] {
        let mut seat = AdvancedAi::targeting(lane);
        seat.enable_science_victory_drive();
        seat.enable_science_drive_answers_the_launch();
        seat.maintain_science_drive(&g, 0);
        assert!(
            seat.science_drive().is_none(),
            "{lane:?}: no rival launch yet"
        );
        assert_eq!(seat.raced_target(), Some(lane));

        let mut landed = g.clone();
        landed.players[1]
            .science_projects
            .insert("launch_earth_satellite".to_string());
        seat.maintain_science_drive(&landed, 0);
        let drive = seat.science_drive().expect("the launch is answered");
        assert!(drive.answering && !drive.assigned, "{lane:?}");
        assert_eq!(seat.raced_target(), Some(VictoryTarget::Science));
        assert!(seat.science_drive_opens(GrandStrategy::Diplomacy));
        assert_eq!(seat.victory_target(), Some(lane), "the lane itself is kept");

        // Off, the assigned lane never drives, launch or not.
        let mut off = AdvancedAi::targeting(lane);
        off.enable_science_victory_drive();
        off.maintain_science_drive(&landed, 0);
        assert!(off.science_drive().is_none(), "{lane:?}: off");

        // Behind the field, the launch is not answered.
        let mut behind = landed.clone();
        give_techs(&mut behind, 1, 60);
        let mut trailing = AdvancedAi::targeting(lane);
        trailing.enable_science_victory_drive();
        trailing.enable_science_drive_answers_the_launch();
        trailing.maintain_science_drive(&behind, 0);
        assert!(
            behind.players[1].techs.len() > behind.players[0].techs.len(),
            "fixture: the rival leads on techs"
        );
        assert!(
            !AdvancedAi::science_standing(&behind, 0).leads_outright(),
            "fixture: we do not lead outright"
        );
        assert!(trailing.science_drive().is_none(), "{lane:?}: behind");
    }
    // Ahead on science a turn but behind on techs: no answer.
    let mut landed = g.clone();
    landed.players[1]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    let mut thin = landed.clone();
    give_techs(&mut thin, 1, 45);
    let standing = AdvancedAi::science_standing(&thin, 0);
    assert!(
        standing.leads() && !standing.leads_outright(),
        "{standing:?}"
    );
    let mut seat = AdvancedAi::targeting(VictoryTarget::Culture);
    seat.enable_science_victory_drive();
    seat.enable_science_drive_answers_the_launch();
    seat.maintain_science_drive(&thin, 0);
    assert!(
        seat.science_drive().is_none(),
        "a thin lead does not answer"
    );
    // A Diplomatic seat on 16 points keeps its lane; a Culture seat does
    // not read Diplomatic points.
    let mut near = landed.clone();
    near.players[0].dvp = SCIENCE_ANSWER_DIPLO_YIELD;
    let mut diplomat = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    diplomat.enable_science_victory_drive();
    diplomat.enable_science_drive_answers_the_launch();
    diplomat.maintain_science_drive(&near, 0);
    assert!(diplomat.science_drive().is_none(), "near its own victory");
    let mut curator = AdvancedAi::targeting(VictoryTarget::Culture);
    curator.enable_science_victory_drive();
    curator.enable_science_drive_answers_the_launch();
    curator.maintain_science_drive(&near, 0);
    assert!(curator.science_drive().is_some(), "Culture is unaffected");
    // An answer already open closes once the Diplomatic seat nears 20.
    let mut open = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    open.enable_science_victory_drive();
    open.enable_science_drive_answers_the_launch();
    open.maintain_science_drive(&landed, 0);
    assert!(open.science_drive().is_some(), "answered below the yield");
    open.maintain_science_drive(&near, 0);
    assert!(open.science_drive().is_none(), "the open answer yields");
    // An unmet rival's landing is not read.
    let mut unmet = g.clone();
    unmet.players[0].met.clear();
    unmet.players[1].met.clear();
    unmet.players[1]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    assert!(!AdvancedAi::rival_landed_a_space_project(&unmet, 0));
}

#[test]
fn a_credible_adaptive_science_plan_drives_before_it_leads() {
    let (mut g, ours, _) = board();
    give_techs(&mut g, 0, 20);
    give_techs(&mut g, 1, 30);
    g.players[0].science_projects.extend([
        "launch_earth_satellite".to_string(),
        "launch_moon_landing".to_string(),
        "launch_mars_colony".to_string(),
    ]);
    g.turn = AdvancedAi::science_drive_start(&g);
    let mut ai = AdvancedAi::new();
    ai.enable_science_victory_drive();
    let focus = ai.victory_focus(&g, 0);
    assert_eq!(focus.strategy, GrandStrategy::Science);
    assert!(focus.progress >= SCIENCE_DRIVE_PLAN_FLOOR);
    let standing = AdvancedAi::science_standing(&g, 0);
    assert!(standing.own_techs < standing.best_rival_techs);
    ai.maintain_science_drive(&g, 0);
    assert_eq!(
        ai.science_drive().and_then(|drive| drive.launch_city),
        Some(ours)
    );
    assert_eq!(ai.raced_target(), Some(VictoryTarget::Science));
}

#[test]
fn a_committed_adaptive_launch_drives_before_the_normal_review() {
    for queued in [false, true] {
        let (mut g, ours, _) = board();
        give_techs(&mut g, 0, 20);
        give_techs(&mut g, 1, 30);
        if queued {
            g.cities.get_mut(&ours).unwrap().queue.push(Item::Project {
                project: crate::name!("launch_earth_satellite"),
            });
        } else {
            g.players[0]
                .science_projects
                .insert("launch_earth_satellite".to_string());
        }
        g.turn = AdvancedAi::science_drive_start(&g) - 1;
        let mut ai = AdvancedAi::new();
        ai.enable_science_victory_drive();
        let focus = ai.victory_focus(&g, 0);
        assert_eq!(focus.strategy, GrandStrategy::Science);
        assert!(focus.progress < SCIENCE_DRIVE_PLAN_FLOOR);
        let standing = AdvancedAi::science_standing(&g, 0);
        assert!(standing.own_techs < standing.best_rival_techs);
        ai.maintain_science_drive(&g, 0);
        assert_eq!(
            ai.science_drive().and_then(|drive| drive.launch_city),
            Some(ours)
        );
        assert_eq!(
            ai.science_drive().map(|drive| drive.since),
            Some(g.turn),
            "a launch commitment should bypass the normal turn review"
        );
        assert_eq!(ai.raced_target(), Some(VictoryTarget::Science));
    }
}

#[test]
fn the_launch_city_prices_its_production_chain_and_its_pad() {
    let (mut g, ours, theirs) = board();
    give_techs(&mut g, 0, 30);
    g.turn = AdvancedAi::science_drive_start(&g);
    g.world_era = SCIENCE_DRIVE_PRODUCTION_ERA;
    let mut ai = AdvancedAi::new();
    ai.enable_science_victory_drive();
    ai.maintain_science_drive(&g, 0);
    let site = flat_site(&mut g, ours);
    let zone = Item::District {
        district: crate::name!("industrial_zone"),
        pos: site,
    };
    let factory = Item::Building {
        building: crate::name!("factory"),
    };
    let pad = Item::District {
        district: crate::name!("spaceport"),
        pos: site,
    };
    assert_eq!(
        ai.science_drive_production_bonus(&g, 0, ours, &zone),
        SCIENCE_DRIVE_ZONE_BONUS
    );
    assert_eq!(
        ai.science_drive_production_bonus(&g, 0, ours, &factory),
        700.0
    );
    assert_eq!(
        ai.science_drive_production_bonus(&g, 0, ours, &pad),
        0.0,
        "no pad before Rocketry"
    );
    assert_eq!(
        ai.science_drive_production_bonus(&g, 0, theirs, &zone),
        0.0,
        "not the launch city"
    );
    g.players[0].techs.insert(crate::name!("rocketry"));
    assert_eq!(
        ai.science_drive_production_bonus(&g, 0, ours, &pad),
        SCIENCE_DRIVE_PAD_BONUS
    );
    assert!(ai.science_drive_spends(&g, 0));
    g.cities
        .get_mut(&ours)
        .unwrap()
        .buildings
        .push(crate::name!("coal_power_plant"));
    let oil = Item::Building {
        building: crate::name!("oil_power_plant"),
    };
    assert_eq!(
        ai.science_drive_production_bonus(&g, 0, ours, &oil),
        0.0,
        "one power plant is enough"
    );
    let off = AdvancedAi::new();
    assert_eq!(off.science_drive_production_bonus(&g, 0, ours, &zone), 0.0);
}

#[test]
fn science_drive_v2_only_selects_a_legal_launch_city() {
    let (mut g, ours, theirs) = board();
    // Use two cities in one empire, then make the higher-production one
    // a host-refused Spaceport site. The version-2 picker must not retain
    // it merely because it has the better production figure.
    g.cities.get_mut(&theirs).unwrap().owner = 0;
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        ours,
        crate::rules::Yields {
            production: 100.0,
            ..crate::rules::Yields::default()
        },
    );
    let blocked: BTreeSet<Name> = [crate::name!("spaceport")].into_iter().collect();
    std::sync::Arc::make_mut(&mut g.blocked_districts).insert(ours, blocked.clone());
    assert!(g.district_sites(ours, crate::name!("spaceport")).is_empty());
    assert!(!g
        .district_sites(theirs, crate::name!("spaceport"))
        .is_empty());
    assert_eq!(
        AdvancedAi::science_drive_pick_launch_city_v2(&g, 0),
        Some(theirs),
        "a legal site outranks an unbuildable high-production city"
    );
    std::sync::Arc::make_mut(&mut g.blocked_districts).insert(theirs, blocked);
    assert_eq!(
        AdvancedAi::science_drive_pick_launch_city_v2(&g, 0),
        None,
        "with no legal or already-committed pad, there is no launch city"
    );
}

#[test]
fn science_drive_v2_keeps_a_live_pad_moving_on_its_next_rung() {
    let (mut g, ours, _) = board();
    give_techs(&mut g, 0, 30);
    for tech in g.rules.tech_ancestors["rocketry"].clone() {
        g.players[0].techs.insert(Name::new(&tech));
    }
    g.players[0].techs.insert(crate::name!("rocketry"));
    install_pad(&mut g, ours);
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        ours,
        crate::rules::Yields {
            production: 60.0,
            ..crate::rules::Yields::default()
        },
    );
    // The remaining full chain cannot fit, but the pad can still run its
    // next project. Version 2 must keep that launch path alive rather
    // than treating a currently incomplete whole race as a hard stop.
    g.turn = g.max_turns - 10;
    let mut v1 = AdvancedAi::new();
    v1.enable_science_victory_drive();
    v1.maintain_science_drive(&g, 0);
    let mut v2 = AdvancedAi::new();
    v2.enable_science_victory_drive_2();
    v2.maintain_science_drive(&g, 0);
    assert!(v1.science_drive().is_some());
    assert!(v2.science_drive().is_some());
}

#[test]
fn science_race_repairs_a_pillaged_spaceport_before_stalling() {
    let (mut g, ours, _) = board();
    let pad = install_pad(&mut g, ours);
    g.players[0].techs.insert(crate::name!("rocketry"));
    g.map.tiles.get_mut(&pad).unwrap().pillaged = true;
    let project = Item::Project {
        project: crate::name!("launch_earth_satellite"),
    };
    g.cities.get_mut(&ours).unwrap().queue.push(project);
    g.cities.get_mut(&ours).unwrap().production = 123.0;

    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.repair_stalled_science_project_queues(&mut g, 0);

    assert!(matches!(
        g.cities[&ours].queue.first(),
        Some(Item::Repair { repair, pos })
            if repair == "district" && *pos == pad
    ));
    assert_eq!(
        g.cities[&ours]
            .production_progress
            .get("project:launch_earth_satellite"),
        Some(&123.0),
        "switching to repair banks the stalled project's progress"
    );
}

#[test]
fn science_drive_v2_values_the_research_funnel_only_in_the_launch_city() {
    let (mut g, ours, theirs) = board();
    // Make both cities ours and give the first one a standing pad. The
    // second city is therefore a real non-launch queue, not another
    // player's city accidentally included in a valuation test.
    g.cities.get_mut(&theirs).unwrap().owner = 0;
    install_pad(&mut g, ours);
    give_techs(&mut g, 0, 30);
    g.turn = AdvancedAi::science_drive_start(&g);
    let mut v1 = AdvancedAi::new();
    v1.enable_science_victory_drive();
    v1.maintain_science_drive(&g, 0);
    let mut v2 = AdvancedAi::new();
    v2.enable_science_victory_drive_2();
    v2.maintain_science_drive(&g, 0);
    assert!(v1.science_drive().is_some());
    assert!(v2.science_drive().is_some());
    assert_eq!(
        v2.science_drive().and_then(|drive| drive.launch_city),
        Some(ours)
    );

    let campus_site = flat_site(&mut g, theirs);
    let campus = Item::District {
        district: crate::name!("campus"),
        pos: campus_site,
    };
    assert_eq!(
        v1.science_drive_production_bonus(&g, 0, theirs, &campus),
        0.0,
        "version 1 keeps its original launch-city-only pricing"
    );
    assert_eq!(
        v2.science_drive_production_bonus(&g, 0, theirs, &campus),
        0.0,
        "version 2 does not pull a non-launch queue into the research funnel"
    );

    let launch_campus_site = flat_site(&mut g, ours);
    assert_eq!(
        v2.science_drive_production_bonus(&g, 0, ours, &campus),
        SCIENCE_DRIVE_CAMPUS_BONUS,
        "version 2 keeps the research funnel in its launch city"
    );
    g.map.tiles.get_mut(&launch_campus_site).unwrap().district = Some(crate::name!("campus"));
    g.cities
        .get_mut(&ours)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), launch_campus_site);
    g.map.tiles.get_mut(&campus_site).unwrap().district = Some(crate::name!("campus"));
    g.cities
        .get_mut(&theirs)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), campus_site);
    let library = Item::Building {
        building: crate::name!("library"),
    };
    assert_eq!(
        v1.science_drive_production_bonus(&g, 0, theirs, &library),
        0.0,
        "the original gene remains unchanged"
    );
    assert_eq!(
        v2.science_drive_production_bonus(&g, 0, theirs, &library),
        0.0,
        "a non-launch city does not get the launch funnel's building credit"
    );
    assert_eq!(
        v2.science_drive_production_bonus(&g, 0, ours, &library),
        SCIENCE_DRIVE_RESEARCH_BUILDING_BONUS[0].1
    );
    // Make the first research rung genuinely available so the project
    // guard is tested against a legal alternative, not merely a missing
    // technology in this small board.
    g.players[0].techs.insert(crate::name!("writing"));
    let grants = Item::Project {
        project: crate::name!("campus_research_grants"),
    };
    assert_eq!(
        v2.science_drive_production_bonus(&g, 0, theirs, &grants),
        0.0,
        "the non-launch city cannot claim the launch funnel's project credit"
    );
    g.cities
        .get_mut(&theirs)
        .unwrap()
        .buildings
        .push(crate::name!("library"));
    assert_eq!(
        v2.science_drive_production_bonus(&g, 0, theirs, &library),
        0.0,
        "a completed research rung is not repeatedly rewarded"
    );
    // Remove every local building rung the project is allowed to wait
    // behind. The test does not need to model their completion actions;
    // the valuation only consumes the resulting city state.
    g.cities.get_mut(&theirs).unwrap().buildings.extend(
        [
            "university",
            "research_lab",
            "workshop",
            "factory",
            "coal_power_plant",
        ]
        .into_iter()
        .map(Name::new),
    );
    g.cities.get_mut(&ours).unwrap().buildings.extend(
        [
            "library",
            "university",
            "research_lab",
            "workshop",
            "factory",
            "coal_power_plant",
        ]
        .into_iter()
        .map(Name::new),
    );
    assert_eq!(
        v2.science_drive_production_bonus(&g, 0, theirs, &grants),
        0.0,
        "a finished non-launch research city still gets no launch credit"
    );
    assert_eq!(
        v2.science_drive_production_bonus(&g, 0, ours, &grants),
        SCIENCE_DRIVE_CAMPUS_PROJECT_BONUS,
        "a finished launch city gets a science-producing filler"
    );

    // Exercise the actual project valuation, not only its bonus helper:
    // the integration call must put the credit on the raw side of the
    // existing caps where the chooser can see it.
    let (mut developed, developed_city, _) = board();
    give_techs(&mut developed, 0, 30);
    let campus_site = flat_site(&mut developed, developed_city);
    developed.map.tiles.get_mut(&campus_site).unwrap().district = Some(crate::name!("campus"));
    developed
        .cities
        .get_mut(&developed_city)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), campus_site);
    developed
        .cities
        .get_mut(&developed_city)
        .unwrap()
        .buildings
        .extend(
            [
                "library",
                "university",
                "research_lab",
                "workshop",
                "factory",
                "coal_power_plant",
            ]
            .into_iter()
            .map(Name::new),
        );
    developed.turn = AdvancedAi::science_drive_start(&developed);
    let mut driven = AdvancedAi::targeting(VictoryTarget::Science);
    driven.enable_science_victory_drive_2();
    driven.maintain_science_drive(&developed, 0);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: developed.turn,
    };
    let stock_value = AdvancedAi::new().district_project_value(
        &developed,
        0,
        developed_city,
        "campus_research_grants",
        &plan,
    );
    let driven_value = driven.district_project_value(
        &developed,
        0,
        developed_city,
        "campus_research_grants",
        &plan,
    );
    assert!((driven_value - stock_value - SCIENCE_DRIVE_CAMPUS_PROJECT_BONUS).abs() < 1e-9);
    v2.disable_science_victory_drive_2();
    v2.maintain_science_drive(&g, 0);
    assert_eq!(
        v2.science_drive_production_bonus(&g, 0, theirs, &library),
        0.0,
        "the new behavior is an exact no-op when its gene is off"
    );
}

#[test]
fn the_milestone_is_the_next_unknown_tech_and_the_beeline_holds_through_a_build() {
    let (mut g, ours, _) = board();
    give_techs(&mut g, 0, 30);
    for tech in g.rules.tech_ancestors["rocketry"].clone() {
        g.players[0].techs.insert(Name::new(&tech));
    }
    g.players[0].techs.insert(crate::name!("rocketry"));
    install_pad(&mut g, ours);
    g.turn = AdvancedAi::science_drive_start(&g);
    let mut ai = AdvancedAi::new();
    ai.enable_science_victory_drive();
    ai.maintain_science_drive(&g, 0);
    assert_eq!(
        AdvancedAi::science_drive_milestone(&g, 0),
        Some("satellites")
    );
    // While the Earth Satellite is unbuilt stock keys the beeline on
    // Rocketry, which is known: nothing leads to it any more.
    let stock = AdvancedAi::new();
    let value = |ai: &AdvancedAi, tech: &str| ai.tech_value(&g, 0, tech, GrandStrategy::Science);
    let stock_gap = value(&stock, "advanced_flight") - value(&stock, "computers");
    let drive_gap = value(&ai, "advanced_flight") - value(&ai, "computers");
    // `tech_value` scales by the research horizon, so read the sign.
    assert!(
        drive_gap > stock_gap + 1.0,
        "advanced_flight leads to satellites: drive {drive_gap} v stock {stock_gap}"
    );
    assert_eq!(
        ai.science_drive_tech_bonus(&g, 0, "electricity"),
        0.0,
        "Rocketry known: no production-tech bonus"
    );
}

#[test]
fn before_rocketry_the_production_techs_carry_their_own_value() {
    let (mut g, _, _) = board();
    give_techs(&mut g, 0, 30);
    g.players[0]
        .techs
        .remove(&crate::name!("industrialization"));
    g.players[0].techs.remove(&crate::name!("electricity"));
    g.world_era = SCIENCE_DRIVE_PRODUCTION_ERA;
    g.turn = AdvancedAi::science_drive_start(&g);
    let mut ai = AdvancedAi::new();
    ai.enable_science_victory_drive();
    ai.maintain_science_drive(&g, 0);
    assert!(ai.science_drive().is_some());
    // Industrialization is on the way to Electricity too, so it carries both.
    assert!(
        ai.science_drive_tech_bonus(&g, 0, "industrialization") >= SCIENCE_DRIVE_PRODUCTION_TECH
    );
    assert_eq!(
        ai.science_drive_tech_bonus(&g, 0, "electricity"),
        SCIENCE_DRIVE_PRODUCTION_TECH
    );
    assert!(
        ai.science_drive_tech_bonus(&g, 0, "steam_power") >= SCIENCE_DRIVE_PRODUCTION_TECH,
        "on the way to electricity"
    );
    let unrelated = *g
        .rules
        .techs
        .keys()
        .find(|tech| {
            !["industrialization", "electricity"]
                .iter()
                .any(|goal| *tech == goal || g.rules.tech_ancestors[*goal].contains(tech.as_str()))
        })
        .expect("a tech off both paths");
    assert_eq!(
        ai.science_drive_tech_bonus(&g, 0, &unrelated),
        0.0,
        "{unrelated}"
    );
    assert_eq!(
        AdvancedAi::new().science_drive_tech_bonus(&g, 0, "industrialization"),
        0.0
    );
}

#[test]
fn two_pads_by_the_earth_satellite_three_by_mars() {
    let (mut g, _, _) = board();
    let mut pads = |launch: Option<&str>| {
        let launched = &mut g.players[0].science_projects;
        launched.extend(launch.map(str::to_string));
        AdvancedAi::science_drive_desired_pads(&g, 0)
    };
    assert_eq!(pads(None), 1);
    assert_eq!(pads(Some("launch_earth_satellite")), 2);
    assert_eq!(pads(Some("launch_moon_landing")), 2);
    assert_eq!(pads(Some("launch_mars_colony")), 3);
}

#[test]
fn pingala_prefers_the_launch_city_once_a_pad_stands() {
    let (mut g, ours, theirs) = board();
    give_techs(&mut g, 0, 30);
    g.turn = AdvancedAi::science_drive_start(&g);
    let mut ai = AdvancedAi::new();
    ai.enable_science_victory_drive();
    ai.maintain_science_drive(&g, 0);
    assert_eq!(
        ai.science_drive_governor_bonus(&g, "pingala", ours),
        0.0,
        "no pad yet"
    );
    install_pad(&mut g, ours);
    assert_eq!(
        ai.science_drive_governor_bonus(&g, "pingala", ours),
        SCIENCE_DRIVE_PINGALA_BONUS
    );
    assert_eq!(ai.science_drive_governor_bonus(&g, "magnus", ours), 0.0);
    assert_eq!(ai.science_drive_governor_bonus(&g, "pingala", theirs), 0.0);
}

#[test]
fn assigned_science_drive_prioritizes_chemistry_after_industrialization() {
    let (mut g, ours, _) = board();
    give_techs(&mut g, 0, 30);
    g.world_era = SCIENCE_DRIVE_PRODUCTION_ERA;
    g.players[0].techs.insert(crate::name!("industrialization"));
    g.players[0].techs.remove(&crate::name!("chemistry"));
    g.players[0].techs.remove(&crate::name!("electricity"));
    g.players[0].techs.remove(&crate::name!("rocketry"));
    g.cities
        .get_mut(&ours)
        .unwrap()
        .buildings
        .push(crate::name!("university"));

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_science_victory_drive();
    ai.maintain_science_drive(&g, 0);

    assert_eq!(
        ai.science_drive_tech_bonus(&g, 0, "chemistry"),
        SCIENCE_DRIVE_CHEMISTRY_TECH
    );
    assert_eq!(
        ai.science_drive_tech_bonus(&g, 0, "electricity"),
        0.0,
        "Chemistry path leads ahead of Electricity once Industrialization and a University stand"
    );
}

#[test]
fn assigned_science_drive_prices_labs_and_penalizes_power_drains() {
    let (mut g, ours, theirs) = board();
    g.cities.get_mut(&theirs).unwrap().owner = 0;
    // Place cities within Factory regional range so a second Factory is redundant.
    let origin = g.cities[&ours].pos;
    let nearby = (origin.0 + 3, origin.1);
    g.cities.get_mut(&theirs).unwrap().pos = nearby;
    let site = flat_site(&mut g, theirs);
    g.map.tiles.get_mut(&site).unwrap().district = Some(crate::name!("campus"));
    g.cities
        .get_mut(&theirs)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), site);
    g.cities
        .get_mut(&ours)
        .unwrap()
        .buildings
        .push(crate::name!("factory"));
    // Give the Industrial-era cities a legal flat Spaceport site and normal
    // mid-game production so viable-site selection picks `ours` and a Research
    // Lab in `theirs` finishes well within the turn horizon.
    flat_site(&mut g, ours);
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        theirs,
        crate::rules::Yields {
            production: 20.0,
            ..crate::rules::Yields::default()
        },
    );
    g.world_era = SCIENCE_DRIVE_PRODUCTION_ERA;
    g.players[0].gold = 200.0;
    g.players[0].gold_per_turn = 25.0;

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_science_victory_drive();
    ai.maintain_science_drive(&g, 0);
    assert_eq!(ai.science_drive().and_then(|d| d.launch_city), Some(ours));

    let lab = Item::Building {
        building: crate::name!("research_lab"),
    };
    let stock_exchange = Item::Building {
        building: crate::name!("stock_exchange"),
    };
    let factory = Item::Building {
        building: crate::name!("factory"),
    };
    assert!(
        ai.science_drive_production_bonus(&g, 0, theirs, &lab) >= 1_000.0,
        "Research Labs get high assigned-drive priority"
    );
    assert!(
        ai.science_drive_production_bonus(&g, 0, theirs, &stock_exchange) < -1_000.0,
        "Stock Exchanges are penalized so they do not steal Coal from Research Labs"
    );
    assert!(
        ai.science_drive_production_bonus(&g, 0, theirs, &factory) < -1_000.0,
        "Redundant non-launch Factories already covered by a Factory within 6 tiles are penalized"
    );
}

#[test]
fn hybrid_science_drive_combines_v2_safeguards_with_assigned_economy_and_preserves_legacy() {
    let (mut g, ours, theirs) = board();
    g.cities.get_mut(&theirs).unwrap().owner = 0;
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        ours,
        crate::rules::Yields {
            production: 100.0,
            ..crate::rules::Yields::default()
        },
    );
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        theirs,
        crate::rules::Yields {
            production: 20.0,
            ..crate::rules::Yields::default()
        },
    );
    let blocked: BTreeSet<Name> = [crate::name!("spaceport")].into_iter().collect();
    std::sync::Arc::make_mut(&mut g.blocked_districts).insert(ours, blocked);
    g.world_era = SCIENCE_DRIVE_PRODUCTION_ERA;
    g.players[0].gold = 200.0;
    g.players[0].gold_per_turn = 25.0;

    // Legacy controller preserves exact v1 launch-city selection (ignores Spaceport viability).
    let mut legacy = AdvancedAi::legacy();
    legacy.enable_science_victory_drive();
    g.turn = AdvancedAi::science_drive_start(&g);
    give_techs(&mut g, 0, 30);
    legacy.maintain_science_drive(&g, 0);
    assert_eq!(
        legacy.science_drive_launch_city(&g, 0),
        Some(ours),
        "legacy controller preserves v1 launch-city behavior"
    );

    // Victory-planning assigned Science seat picks the viable Spaceport city (`theirs`),
    // gets launch-city research funnel pricing there, AND keeps assigned-economy pricing
    // (Labs + power-drain penalties) in non-launch cities (`ours`).
    let mut active = AdvancedAi::targeting(VictoryTarget::Science);
    active.enable_science_victory_drive();
    active.maintain_science_drive(&g, 0);
    assert_eq!(
        active.science_drive_launch_city(&g, 0),
        Some(theirs),
        "hybrid science drive picks the legal Spaceport launch city"
    );
    let launch_campus = Item::District {
        district: crate::name!("campus"),
        pos: flat_site(&mut g, theirs),
    };
    assert_eq!(
        active.science_drive_production_bonus(&g, 0, theirs, &launch_campus),
        SCIENCE_DRIVE_CAMPUS_BONUS,
        "launch city receives the research funnel Campus bonus"
    );
    let stock_exchange = Item::Building {
        building: crate::name!("stock_exchange"),
    };
    assert!(
        active.science_drive_production_bonus(&g, 0, ours, &stock_exchange) < -1_000.0,
        "assigned-economy Coal-drain penalty stays active alongside v2 launch-city safeguards"
    );

    // Known rival Exoplanet deadline cuts slow non-Spaceport buildings.
    g.players[1]
        .science_projects
        .insert("exoplanet_expedition".into());
    g.players[1].exoplanet_distance = 49.0;
    g.players[0].met.insert(1);
    let workshop = Item::Building {
        building: crate::name!("workshop"),
    };
    assert_eq!(
        active.science_drive_production_bonus(&g, 0, theirs, &workshop),
        0.0,
        "support horizon cuts slow non-Spaceport buildings when rival flight lands next turn"
    );
}

#[test]
fn large_nobarb_science_waits_for_five_cities_before_early_monument_and_library_overrides() {
    let make_board = |barb: bool, city_count: usize| {
        let mut g = Game::new_full(6, 74, 46, 91_205, 250, 0, barb);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        g.barb_camps.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.resource = None;
        }
        let mut ids = Vec::new();
        for idx in 0..city_count {
            let cid = g.found_city_for(0, (6 + idx as i32 * 8, 10), None);
            ids.push(cid);
        }
        let target = ids[1];
        g.cities.get_mut(&target).unwrap().buildings.clear();
        crate::game::install_test_district(&mut g, target, "campus");
        g.world_era = 1;
        g.turn = 35;
        g.board_written();
        (g, ids[0], target)
    };

    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    let library = Item::Building {
        building: crate::name!("library"),
    };

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_science_victory_drive();

    let (nobarb_4, _cap4, target4) = make_board(false, 4);
    ai.maintain_science_drive(&nobarb_4, 0);
    assert_eq!(
        ai.science_drive_production_bonus(&nobarb_4, 0, target4, &monument),
        0.0,
        "large No-Barbarians Science seat defers Monument override before 5 cities"
    );
    assert_eq!(
        ai.science_drive_production_bonus(&nobarb_4, 0, target4, &library),
        0.0,
        "large No-Barbarians Science seat defers Library override before 5 cities"
    );

    let (nobarb_5, _cap5, target5) = make_board(false, 5);
    ai.maintain_science_drive(&nobarb_5, 0);
    assert!(
        ai.science_drive_production_bonus(&nobarb_5, 0, target5, &monument) >= 200.0,
        "large No-Barbarians Science seat restores Monument override from 5 cities"
    );
    assert!(
        ai.science_drive_production_bonus(&nobarb_5, 0, target5, &library) >= 100.0,
        "large No-Barbarians Science seat restores Library override from 5 cities"
    );

    let (barb_4, _bcap, btarget) = make_board(true, 4);
    ai.maintain_science_drive(&barb_4, 0);
    assert!(
        ai.science_drive_production_bonus(&barb_4, 0, btarget, &monument) >= 200.0
            && ai.science_drive_production_bonus(&barb_4, 0, btarget, &library) >= 100.0,
        "Barbarian board retains Monument and Library overrides at 4 cities"
    );

    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    frozen.maintain_science_drive(&nobarb_4, 0);
    assert!(
        frozen.science_drive_production_bonus(&nobarb_4, 0, target4, &library) >= 100.0,
        "frozen rival retains Library override at 4 cities"
    );
}
