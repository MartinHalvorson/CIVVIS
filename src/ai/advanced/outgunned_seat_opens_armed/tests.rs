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
    ai.claim_opening_archer(&mut g, 0);
    assert_eq!(head(&g, city), Some(unit_item("archer")));
}

#[test]
fn opening_archers_wait_for_a_neighbour_is_opt_in() {
    opt_in_off_in_both_controllers("opening-archers-wait-for-a-neighbour", |ai| {
        ai.opening_archers_wait_for_a_neighbour
    });
}

/// The first rival we meet starts the Archers; a fallen one does not, and
/// without the gene they never wait.
#[test]
fn the_archers_wait_until_a_living_rival_is_met() {
    for (waits, met, alive, archer) in [
        (true, false, true, false),
        (true, true, true, true),
        (true, true, false, false),
        (false, false, true, true),
    ] {
        let (mut g, mut ai, city) = opening("deity", true);
        if waits {
            ai.enable_opening_archers_wait_for_a_neighbour();
        }
        g.players[0].met.remove(&1);
        if met {
            g.players[0].met.insert(1);
        }
        if !alive {
            // Another rival keeps the difficulty armed.
            let mut unmet = g.players[1].clone();
            unmet.id = g.players.len();
            g.players.push(unmet);
            g.players[1].alive = false;
        }
        ai.claim_opening_archer(&mut g, 0);
        let expected = if archer { "archer" } else { "warrior" };
        assert_eq!(
            head(&g, city),
            Some(unit_item(expected)),
            "waits {waits}, met {met}, alive {alive}"
        );
    }
}

#[test]
fn no_archer_is_claimed_with_the_gene_off_or_below_deity() {
    for (difficulty, gene) in [("deity", false), ("immortal", true), ("prince", true)] {
        let (mut g, ai, city) = opening(difficulty, gene);
        ai.claim_opening_archer(&mut g, 0);
        assert_eq!(head(&g, city), Some(unit_item("warrior")), "{difficulty}");
    }
}

#[test]
fn the_archers_keep_to_their_window() {
    for (turn, claimed) in [(19, false), (20, true), (60, true), (61, false)] {
        let (mut g, ai, city) = opening("deity", true);
        g.turn = turn;
        ai.claim_opening_archer(&mut g, 0);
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
    ai.claim_opening_archer(&mut g, 0);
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
        ai.claim_opening_archer(&mut g, 0);
        assert_eq!(
            head(&g, city) == Some(unit_item("archer")),
            claimed,
            "{held} held"
        );
    }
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
        ai.claim_opening_archer(&mut g, 0);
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
            ai.claim_opening_archer(&mut g, 0);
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
        ai.claim_opening_archer(&mut g, 0);
        assert_eq!(head(&g, city), Some(unit_item("archer")));
    }
}

#[test]
fn after_the_walls_finish_the_same_city_can_train_an_archer() {
    let (mut g, ai, city) = observed_opening();
    g.at_war.insert((0, 1));
    ai.claim_opening_archer(&mut g, 0);
    assert_eq!(head(&g, city), Some(walls()));
    g.turn += 1;
    let c = g.cities.get_mut(&city).unwrap();
    c.buildings.push(crate::name!("walls"));
    c.queue.clear();
    ai.claim_opening_archer(&mut g, 0);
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
        ai.claim_opening_archer(&mut g, 0);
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
        ai.claim_opening_archer(&mut g, 0);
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
        },
    )
    .unwrap();
    assert!(!g.players[0].prophet_pending);
    assert!(g.players[0].religion.is_some());
    ai.claim_opening_archer(&mut g, 0);
    assert_eq!(head(&g, city), Some(repair));

    // A previous turn's founding cannot postpone a defender.
    g.log.push(0, Action::EndTurn);
    ai.claim_opening_archer(&mut g, 0);
    assert_eq!(head(&g, city), Some(unit_item("archer")));
}

#[test]
fn another_working_site_leaves_the_archer_first() {
    let (mut g, ai, city, _) = waiting_prophet(crate::name!("holy_site"), true);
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
    let other = g.found_city_for(0, p, None);
    add_site(&mut g, other, crate::name!("holy_site"), false);
    g.cities.get_mut(&other).unwrap().queue = vec![unit_item("settler")];
    ai.claim_opening_archer(&mut g, 0);
    assert_eq!(head(&g, city), Some(unit_item("archer")));
}
