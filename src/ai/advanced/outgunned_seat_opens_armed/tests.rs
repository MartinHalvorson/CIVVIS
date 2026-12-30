use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::ai::advanced::GrandStrategy;
use crate::setup::GameSpeed;

#[test]
fn outgunned_seat_opens_armed_is_opt_in() {
    opt_in_off_in_both_controllers("outgunned-seat-opens-armed", |ai| {
        ai.outgunned_seat_opens_armed
    });
}

/// Two majors at Online turn 30, our seat human (the difficulty arms the other
/// one), with Archery and Political Philosophy, a founded capital that makes
/// something and no soldier.
fn opening(difficulty: &str, gene: bool) -> (Game, AdvancedAi, u32) {
    let mut g = Game::new_full(2, 24, 16, 41_046, 250, 0, false);
    g.game_speed = GameSpeed::Online;
    g.turn = 30;
    g.difficulty = difficulty.to_string();
    g.human_seats.insert(0);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .expect("every major starts with a settler");
    g.apply(0, &Action::FoundCity { unit: settler })
        .expect("the capital is founded where the settler stands");
    for unit in g.player_unit_ids(0) {
        g.remove_unit(unit);
    }
    let player = &mut g.players[0];
    player.government = Some("chiefdom".to_string());
    player.techs.insert(crate::name!("archery"));
    player.civics.insert(crate::name!("code_of_laws"));
    player.civics.insert(crate::name!("political_philosophy"));
    let mut ai = AdvancedAi::new();
    if gene {
        ai.enable_outgunned_seat_opens_armed();
    }
    let city = g.player_city_ids(0)[0];
    g.cities.get_mut(&city).expect("our capital").queue = vec![unit_item("warrior")];
    (g, ai, city)
}

fn unit_item(unit: &str) -> Item {
    Item::Unit {
        unit: Name::from(unit),
    }
}

fn head(g: &Game, city: u32) -> Option<Item> {
    g.cities[&city].queue.first().cloned()
}

fn government_after(difficulty: &str, gene: bool, running: &str) -> Option<String> {
    let (mut g, ai, _) = opening(difficulty, gene);
    g.players[0].government = Some(running.to_string());
    g.open_government(0);
    ai.strategic_government(&mut g, 0, GrandStrategy::Science);
    g.players[0].government.clone()
}

#[test]
fn at_deity_the_science_lane_takes_oligarchy_first() {
    assert_eq!(
        government_after("deity", false, "chiefdom").as_deref(),
        Some("classical_republic")
    );
    assert_eq!(
        government_after("deity", true, "chiefdom").as_deref(),
        Some("oligarchy")
    );
}

#[test]
fn below_deity_the_government_is_unchanged() {
    for difficulty in ["prince", "emperor", "immortal"] {
        assert_eq!(
            government_after(difficulty, true, "chiefdom").as_deref(),
            Some("classical_republic"),
            "{difficulty}"
        );
    }
}

/// `gene_screen --rival-mod rhai-5-live` gives its rivals 3 more strength at every rung.
#[test]
fn strength_a_test_table_adds_is_not_the_difficultys() {
    let armed = |difficulty: &str| {
        let (mut g, ai, _) = opening(difficulty, true);
        let rung = g
            .edit_rules()
            .difficulties
            .get_mut(difficulty)
            .expect("a shipped rung");
        rung.ai_combat_strength += 3.0;
        rung.ai_strength_not_the_rungs += 3.0;
        assert!(g.handicap_combat_strength(1) >= OUTGUNNED_BY);
        ai.outgunned_by_the_difficulty(&g, 0)
    };
    assert!(!armed("king"));
    assert!(!armed("immortal"));
    assert!(armed("deity"));
}

#[test]
fn a_republic_already_running_is_kept() {
    assert_eq!(
        government_after("deity", true, "classical_republic").as_deref(),
        Some("classical_republic")
    );
}

#[test]
fn the_opening_trains_an_archer_ahead_of_the_queue() {
    let (mut g, ai, city) = opening("deity", true);
    ai.claim_opening_archer(&mut g, 0, &[]);
    assert_eq!(head(&g, city), Some(unit_item("archer")));
}

#[test]
fn no_archer_is_claimed_with_the_gene_off_or_below_deity() {
    for (difficulty, gene) in [("deity", false), ("immortal", true), ("prince", true)] {
        let (mut g, ai, city) = opening(difficulty, gene);
        ai.claim_opening_archer(&mut g, 0, &[]);
        assert_eq!(head(&g, city), Some(unit_item("warrior")), "{difficulty}");
    }
}

#[test]
fn the_archers_keep_to_their_window() {
    for (turn, claimed) in [(19, false), (20, true), (60, true), (61, false)] {
        let (mut g, ai, city) = opening("deity", true);
        g.turn = turn;
        ai.claim_opening_archer(&mut g, 0, &[]);
        assert_eq!(
            head(&g, city) == Some(unit_item("archer")),
            claimed,
            "turn {turn}"
        );
    }
}

#[test]
fn a_settler_keeps_its_queue() {
    let (mut g, ai, city) = opening("deity", true);
    g.cities.get_mut(&city).expect("our capital").queue = vec![unit_item("settler")];
    ai.claim_opening_archer(&mut g, 0, &[]);
    assert_eq!(head(&g, city), Some(unit_item("settler")));
}

#[test]
fn four_shooters_are_enough() {
    for (held, claimed) in [(OPENING_ARCHERS - 1, true), (OPENING_ARCHERS, false)] {
        let (mut g, ai, city) = opening("deity", true);
        let pos = g.cities[&city].pos;
        for _ in 0..held {
            g.spawn_unit("archer", 0, pos);
        }
        ai.claim_opening_archer(&mut g, 0, &[]);
        assert_eq!(
            head(&g, city) == Some(unit_item("archer")),
            claimed,
            "{held} held"
        );
    }
}

fn second_city(g: &mut Game, city: u32) -> u32 {
    let p = g
        .map
        .tiles
        .iter()
        .find(|(p, t)| {
            g.wdist(g.cities[&city].pos, **p) >= 5
                && !g.rules.is_water(t)
                && g.rules.is_passable(t)
                && t.owner_city.is_none()
                && g.nbrs(**p)
                    .iter()
                    .any(|n| !g.rules.is_water(&g.map.tiles[n]))
        })
        .map(|(p, _)| *p)
        .unwrap();
    g.found_city_for(0, p, None)
}

fn resume_shooter(g: &mut Game, city: u32, kind: &str) {
    let item = unit_item(kind);
    let cost = g.item_cost_for_city(0, city, &item);
    g.cities
        .get_mut(&city)
        .unwrap()
        .production_progress
        .insert(Game::item_progress_key(&item), cost - 2.0);
}

#[test]
fn the_opening_can_train_the_archer_the_city_offers() {
    for (civ, kind) in [("Nubia", "pitati_archer"), ("Maya", "hulche")] {
        let (mut g, ai, city) = opening("deity", true);
        g.players[0].civ = civ.into();
        assert!(!g.can_produce(0, city, &unit_item("archer")));
        assert!(g.can_produce(0, city, &unit_item(kind)));
        resume_shooter(&mut g, city, kind);
        ai.claim_opening_archer(&mut g, 0, &[]);
        assert_eq!(head(&g, city), Some(unit_item(kind)));
    }
}

#[test]
fn a_unique_shooter_in_training_counts_with_the_ordinary_archers() {
    let (mut g, ai, city) = opening("deity", true);
    g.players[0].civ = "Maya".into();
    let pos = g.cities[&city].pos;
    let other = second_city(&mut g, city);
    for _ in 1..OPENING_ARCHERS {
        g.spawn_unit("archer", 0, pos);
    }
    resume_shooter(&mut g, city, "hulche");
    g.cities.get_mut(&other).unwrap().queue = vec![unit_item("hulche")];
    ai.claim_opening_archer(&mut g, 0, &[]);
    assert_eq!(head(&g, city), Some(unit_item("warrior")));
    g.cities.get_mut(&other).unwrap().queue = vec![unit_item("settler")];
    ai.claim_opening_archer(&mut g, 0, &[]);
    assert_eq!(head(&g, city), Some(unit_item("hulche")));
    assert_eq!(head(&g, other), Some(unit_item("settler")));
}

#[test]
fn a_frozen_rival_keeps_the_old_opening() {
    let (mut g, mut ai, city) = opening("deity", true);
    g.players[0].civ = "Nubia".into();
    resume_shooter(&mut g, city, "pitati_archer");
    ai.set_rival_rules_frozen();
    ai.claim_opening_archer(&mut g, 0, &[]);
    assert_eq!(head(&g, city), Some(unit_item("warrior")));
}

fn quote(g: &mut Game, city: u32, item: &Item, turns: Option<f64>) {
    std::sync::Arc::make_mut(&mut g.host_buildable)
        .entry(city)
        .or_default()
        .insert(
            Game::production_block_key(item),
            crate::game::HostMenuEntry { cost: None, turns },
        );
}

fn walls() -> Item {
    Item::Building {
        building: crate::name!("walls"),
    }
}

fn observed_opening() -> (Game, AdvancedAi, u32) {
    let (mut g, ai, city) = opening("deity", true);
    g.host_observed = std::sync::Arc::new(g.map.tiles.keys().copied().collect());
    g.players[0].techs.insert(crate::name!("masonry"));
    g.cities.get_mut(&city).unwrap().queue = vec![walls()];
    quote(&mut g, city, &walls(), Some(1.0));
    quote(&mut g, city, &unit_item("archer"), Some(6.0));
    (g, ai, city)
}

#[test]
fn the_unique_archer_spares_a_paid_settlers_last_turn_when_safe() {
    for case in [
        "safe", "two", "first", "war", "attacked", "unpaid", "longer", "unknown", "paused",
        "defence", "faster",
    ] {
        let (mut g, mut ai, city) = observed_opening();
        g.players[0].civ = "Nubia".into();
        let unit = unit_item("pitati_archer");
        let settler = unit_item("settler");
        let capital = g.cities.get_mut(&city).unwrap();
        capital.pop = 4;
        capital.queue = vec![if case == "paused" {
            unit_item("builder")
        } else {
            settler.clone()
        }];
        if case != "unpaid" {
            capital
                .production_progress
                .insert(Game::item_progress_key(&settler), 57.0);
        }
        if case == "attacked" {
            capital.last_attacked = g.turn;
        }
        if case == "war" {
            g.at_war.insert((0, 1));
        }
        if case != "first" {
            g.spawn_test_unit("pitati_archer", 0, g.cities[&city].pos);
        }
        resume_shooter(&mut g, city, "pitati_archer");
        let turns = match case {
            "longer" => Some(3.0),
            "two" | "faster" => Some(2.0),
            "unknown" => None,
            _ => Some(1.0),
        };
        quote(&mut g, city, &settler, turns);
        quote(
            &mut g,
            city,
            &unit,
            Some(if case == "faster" { 1.0 } else { 2.0 }),
        );
        ai.observe_opening_finishes(&g, 0);
        assert!(g.pause_city_production(city));
        let observed = ai.take_opening_finishes(&g, 0);
        assert!(ai.take_opening_finishes(&g, 0).is_empty());
        let replacement = if case == "defence" {
            unit_item("warrior")
        } else {
            unit_item("builder")
        };
        g.cities.get_mut(&city).unwrap().queue = vec![replacement.clone()];
        ai.claim_opening_archer(&mut g, 0, &observed);
        let expected = match case {
            "safe" | "two" => settler,
            "defence" => replacement,
            _ => unit,
        };
        assert_eq!(head(&g, city), Some(expected), "{case}");
    }
}

#[test]
fn a_paid_monument_finishes_before_a_second_hulche_only_on_its_last_turn() {
    for left in [1.0, 2.0] {
        let (mut g, mut ai, city) = observed_opening();
        g.players[0].civ = "Maya".into();
        let hulche = unit_item("hulche");
        let monument = Item::Building {
            building: crate::name!("monument"),
        };
        g.cities.get_mut(&city).unwrap().queue = vec![monument.clone()];
        g.cities.get_mut(&city).unwrap().production = 20.0;
        g.spawn_test_unit("hulche", 0, g.cities[&city].pos);
        resume_shooter(&mut g, city, "hulche");
        quote(&mut g, city, &monument, Some(left));
        quote(&mut g, city, &hulche, Some(4.0));
        ai.observe_opening_finishes(&g, 0);
        let paid = ai.take_opening_finishes(&g, 0);
        ai.claim_opening_archer(&mut g, 0, &paid);
        assert_eq!(
            head(&g, city),
            Some(if left == 1.0 { monument } else { hulche })
        );
    }
}

#[test]
fn the_next_frame_replaces_the_paid_settler_observation() {
    let (mut g, mut ai, city) = observed_opening();
    g.players[0].civ = "Nubia".into();
    let settler = unit_item("settler");
    g.cities.get_mut(&city).unwrap().queue = vec![settler.clone()];
    g.cities.get_mut(&city).unwrap().production = 57.0;
    quote(&mut g, city, &settler, Some(1.0));
    ai.observe_opening_finishes(&g, 0);
    assert_eq!(ai.take_opening_finishes(&g, 0), vec![(city, settler)]);
    ai.observe_opening_finishes(&g, 0);
    assert!(g.pause_city_production(city));
    ai.observe_opening_finishes(&g, 0);
    assert!(ai.take_opening_finishes(&g, 0).is_empty());
}

#[test]
fn compare_walls_to_the_host_quote_for_the_unique_archer() {
    for (work, keep) in [(1.0, true), (2.0, false)] {
        let (mut g, ai, city) = observed_opening();
        g.players[0].civ = "Maya".into();
        let unit = unit_item("hulche");
        resume_shooter(&mut g, city, "hulche");
        quote(&mut g, city, &walls(), Some(work));
        quote(&mut g, city, &unit, Some(1.0));
        ai.claim_opening_archer(&mut g, 0, &[]);
        assert_eq!(head(&g, city), Some(if keep { walls() } else { unit }));
    }
}

#[test]
fn the_first_walls_can_finish_no_later_than_the_archer() {
    for (work, archer, keep) in [
        (1.0, 6.0, true),
        (1.0, 1.0, true),
        (2.0, 3.0, true),
        (2.0, 2.0, true),
        (2.0, 1.0, false),
        (3.0, 6.0, false),
    ] {
        let (mut g, ai, city) = observed_opening();
        quote(&mut g, city, &walls(), Some(work));
        quote(&mut g, city, &unit_item("archer"), Some(archer));
        ai.claim_opening_archer(&mut g, 0, &[]);
        let expected = if keep { walls() } else { unit_item("archer") };
        assert_eq!(head(&g, city), Some(expected), "{work} vs {archer}");
    }
}

#[test]
fn missing_or_nonpositive_times_preserve_the_archer_claim() {
    for item in [walls(), unit_item("archer")] {
        for turns in [None, Some(0.0), Some(-1.0), Some(f64::NAN)] {
            let (mut g, ai, city) = observed_opening();
            quote(&mut g, city, &item, turns);
            ai.claim_opening_archer(&mut g, 0, &[]);
            assert_eq!(
                head(&g, city),
                Some(unit_item("archer")),
                "{item:?} {turns:?}"
            );
        }
    }
}

#[test]
fn an_existing_wall_or_an_unobserved_game_does_not_delay_an_archer() {
    for observed in [false, true] {
        let (mut g, ai, city) = observed_opening();
        if observed {
            std::sync::Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(city, 100);
        } else {
            g.host_observed = Default::default();
        }
        ai.claim_opening_archer(&mut g, 0, &[]);
        assert_eq!(head(&g, city), Some(unit_item("archer")));
    }
}

#[test]
fn after_the_walls_finish_the_same_city_can_train_an_archer() {
    let (mut g, ai, city) = observed_opening();
    g.at_war.insert((0, 1));
    ai.claim_opening_archer(&mut g, 0, &[]);
    assert_eq!(head(&g, city), Some(walls()));
    g.turn += 1;
    let c = g.cities.get_mut(&city).unwrap();
    c.buildings.push(crate::name!("walls"));
    c.queue.clear();
    ai.claim_opening_archer(&mut g, 0, &[]);
    assert_eq!(head(&g, city), Some(unit_item("archer")));
}

fn add_site(g: &mut Game, city: u32, district: Name, pillaged: bool) -> Item {
    let pos = g
        .nbrs(g.cities[&city].pos)
        .into_iter()
        .find(|p| g.map.tiles[p].owner_city == Some(city) && !g.rules.is_water(&g.map.tiles[p]))
        .unwrap();
    g.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(district, pos);
    let tile = g.map.tiles.get_mut(&pos).unwrap();
    tile.district = Some(district);
    tile.pillaged = pillaged;
    let menu = Item::District { district, pos };
    quote(g, city, &menu, Some(1.0));
    Item::Repair {
        repair: crate::name!("district"),
        pos,
    }
}

fn waiting_prophet(site: Name, shooter: bool) -> (Game, AdvancedAi, u32, Item) {
    let (mut g, ai, city) = observed_opening();
    g.players[0].prophet_pending = true;
    g.players[0].techs.insert(crate::name!("astrology"));
    if shooter {
        g.spawn_unit("archer", 0, g.cities[&city].pos);
    }
    let repair = add_site(&mut g, city, site, true);
    g.cities.get_mut(&city).unwrap().queue = vec![repair.clone()];
    (g, ai, city, repair)
}

#[test]
fn a_waiting_prophet_keeps_the_last_sites_short_repair() {
    for district in ["holy_site", "lavra", "campus"] {
        let (mut g, ai, city, repair) = waiting_prophet(Name::from(district), true);
        ai.claim_opening_archer(&mut g, 0, &[]);
        let expected = if district == "campus" {
            unit_item("archer")
        } else {
            repair
        };
        assert_eq!(head(&g, city), Some(expected), "{district}");
    }
}

#[test]
fn a_repair_needs_a_waiting_prophet_and_can_never_delay_the_first_shooter_or_a_war() {
    for case in ["absent", "founded", "first", "war", "already repaired"] {
        let (mut g, ai, city, repair) = waiting_prophet(crate::name!("holy_site"), case != "first");
        match case {
            "absent" => g.players[0].prophet_pending = false,
            "founded" => g.players[0].religion = Some("Our Faith".into()),
            "war" => {
                g.at_war.insert((0, 1));
            }
            "already repaired" => {
                let Item::Repair { pos, .. } = repair else {
                    unreachable!()
                };
                g.map.tiles.get_mut(&pos).unwrap().pillaged = false;
            }
            _ => {}
        }
        ai.claim_opening_archer(&mut g, 0, &[]);
        assert_eq!(head(&g, city), Some(unit_item("archer")), "{case}");
    }
}

#[test]
fn a_projected_founding_still_needs_the_sites_repair_on_the_host() {
    let (mut g, ai, city, repair) = waiting_prophet(crate::name!("holy_site"), true);
    g.players[0].pantheon = Some("divine_spark".into());
    g.apply(
        0,
        &Action::FoundReligion {
            follower: crate::name!("work_ethic"),
            founder: crate::name!("pilgrimage"),
            third: None,
            city: None,
        },
    )
    .unwrap();
    assert!(!g.players[0].prophet_pending);
    assert!(g.players[0].religion.is_some());
    ai.claim_opening_archer(&mut g, 0, &[]);
    assert_eq!(head(&g, city), Some(repair));

    // A previous turn's founding cannot postpone a defender.
    g.log.push(0, Action::EndTurn);
    ai.claim_opening_archer(&mut g, 0, &[]);
    assert_eq!(head(&g, city), Some(unit_item("archer")));
}

#[test]
fn another_working_site_leaves_the_archer_first() {
    let (mut g, ai, city, _) = waiting_prophet(crate::name!("holy_site"), true);
    let other = second_city(&mut g, city);
    add_site(&mut g, other, crate::name!("holy_site"), false);
    g.cities.get_mut(&other).unwrap().queue = vec![unit_item("settler")];
    ai.claim_opening_archer(&mut g, 0, &[]);
    assert_eq!(head(&g, city), Some(unit_item("archer")));
}
