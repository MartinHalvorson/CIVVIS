use super::*;
use crate::game::HostMenuEntry;
use crate::name;
use std::sync::Arc;

const HOME: Pos = (14, 12);
const FAR: Pos = (34, 12);
const BOMBER_BASE: Pos = (16, 6);

fn sam() -> Item {
    Item::Unit {
        unit: name!("mobile_sam"),
    }
}

fn quote(g: &mut Game, cid: u32, turns: f64) {
    Arc::make_mut(&mut g.host_buildable)
        .entry(cid)
        .or_default()
        .insert(
            Game::production_block_key(&sam()),
            HostMenuEntry {
                cost: Some(295.0),
                turns: Some(turns),
            },
        );
}

/// Our capital and a far city, at war with a rival whose Bomber stands at its
/// base six tiles from the capital (in reach) and far out of the far city's.
fn board() -> (Game, u32, u32, u32, StrategicPlan) {
    let mut g = Game::new_full(2, 48, 24, 130237, 250, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    let capital = g.place_city(0, HOME, None);
    let far = g.place_city(0, FAR, None);
    let rival = g.place_city(1, BOMBER_BASE, None);
    g.current = 0;
    g.turn = 171;
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.at_war.insert((0, 1));
    g.players[0].techs.insert(name!("guidance_systems"));
    g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
    g.spawn_test_unit("bomber", 1, BOMBER_BASE);
    g.host_buildable = Arc::new(BTreeMap::new());
    quote(&mut g, capital, 8.0);
    quote(&mut g, far, 8.0);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(rival),
        threatened_city: None,
        desired_cities: 8,
        assessed_turn: g.turn,
    };
    (g, capital, far, rival, plan)
}

fn ai(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    if gene {
        ai.enable_bombed_city_raises_its_anti_air();
    }
    ai
}

fn bomber(g: &Game) -> u32 {
    g.units
        .values()
        .find(|unit| unit.owner == 1 && unit.kind == "bomber")
        .unwrap()
        .id
}

#[test]
fn the_fixture_puts_the_capital_in_a_visible_bombers_reach() {
    let (g, capital, far, _, _) = board();
    assert!(g.cities[&capital].is_capital);
    assert!(g.unit_visible_to(bomber(&g), 0), "the bomber is in sight");
    assert!(AdvancedAi::hostile_bomber_reaches(&g, 0, HOME));
    assert!(!AdvancedAi::hostile_bomber_reaches(&g, 0, FAR));
    assert!(g.can_produce(0, capital, &sam()));
    assert!(g.can_produce(0, far, &sam()));
}

#[test]
fn off_the_gene_reads_nothing() {
    let (mut g, capital, _, _, plan) = board();
    let off = ai(false);
    assert_eq!(off.bombed_city_covered(&g, 0, capital), None);
    assert_eq!(off.bombed_city_anti_air_item(&g, 0, capital), None);
    assert_eq!(off.bombed_city_anti_air_defence(&g, 0, capital), None);
    off.claim_bombed_city_anti_air(&mut g, 0, &plan);
    assert!(g.cities[&capital].queue.is_empty());
    g.spawn_test_unit("mobile_sam", 0, HOME);
    assert!(off.bombed_city_anti_air_posts(&g, 0).is_empty());
}

#[test]
fn the_reached_capital_starts_its_sam_and_the_siege_switch_picks_it() {
    let (mut g, capital, far, _, plan) = board();
    let on = ai(true);
    assert_eq!(on.bombed_city_covered(&g, 0, capital), Some(true));
    assert_eq!(
        on.bombed_city_covered(&g, 0, far),
        None,
        "a far town is not covered"
    );
    assert_eq!(on.bombed_city_anti_air_defence(&g, 0, capital), Some(sam()));
    on.claim_bombed_city_anti_air(&mut g, 0, &plan);
    assert_eq!(g.cities[&capital].queue.first(), Some(&sam()));
    assert!(g.cities[&far].queue.is_empty());
    assert!(on.bombed_city_anti_air_holds(&g, 0, capital, &sam()));
}

#[test]
fn before_a_bomber_is_seen_the_capital_alone_is_covered_on_a_wider_bar() {
    let (mut g, capital, far, _, plan) = board();
    let id = bomber(&g);
    g.remove_unit(id);
    let on = ai(true);
    assert_eq!(on.bombed_city_covered(&g, 0, capital), Some(false));
    assert_eq!(on.bombed_city_covered(&g, 0, far), None);
    // The siege switch answers only a reached city.
    assert_eq!(on.bombed_city_anti_air_defence(&g, 0, capital), None);
    let mut slow = g.clone();
    quote(&mut slow, capital, ANTI_AIR_CAPITAL_TURNS + 1.0);
    assert_eq!(on.bombed_city_anti_air_item(&slow, 0, capital), None);
    quote(&mut g, capital, ANTI_AIR_REACHED_TURNS + 2.0);
    on.claim_bombed_city_anti_air(&mut g, 0, &plan);
    assert_eq!(
        g.cities[&capital].queue.first(),
        Some(&sam()),
        "12 turns: under 15"
    );
    // Peace closes it.
    let mut peace = g.clone();
    peace.at_war.clear();
    assert_eq!(on.bombed_city_covered(&peace, 0, capital), None);
}

#[test]
fn a_reached_city_takes_only_a_quick_sam() {
    let (mut g, capital, _, _, _) = board();
    quote(&mut g, capital, ANTI_AIR_REACHED_TURNS + 2.0);
    assert_eq!(ai(true).bombed_city_anti_air_item(&g, 0, capital), None);
}

#[test]
fn cover_closes_the_claim_and_holds_the_post() {
    let (g, capital, _, _, plan) = board();
    let on = ai(true);
    let mut covered = g.clone();
    let post = covered.spawn_test_unit("mobile_sam", 0, HOME);
    assert_eq!(AdvancedAi::anti_air_cover(&covered, 0, capital), Some(post));
    assert_eq!(on.bombed_city_anti_air_item(&covered, 0, capital), None);
    assert_eq!(on.bombed_city_anti_air_posts(&covered, 0), vec![post]);
    let before = covered.clone();
    on.claim_bombed_city_anti_air(&mut covered, 0, &plan);
    assert_eq!(
        covered.cities[&capital].queue,
        before.cities[&capital].queue
    );
    // A wounded unit is no cover.
    covered.units.get_mut(&post).unwrap().hp = 40;
    assert_eq!(AdvancedAi::anti_air_cover(&covered, 0, capital), None);
    // A Fighter patrolling over the city is.
    let mut patrolled = g.clone();
    let fighter = patrolled.spawn_test_unit("fighter", 0, HOME);
    let unit = patrolled.units.get_mut(&fighter).unwrap();
    unit.air_patrol = true;
    unit.air_patrol_pos = Some(HOME);
    assert_eq!(
        AdvancedAi::anti_air_cover(&patrolled, 0, capital),
        Some(fighter)
    );
    assert!(
        on.bombed_city_anti_air_posts(&patrolled, 0).is_empty(),
        "a fighter is not a post"
    );
}

#[test]
fn the_claim_keeps_walls_a_threatened_soldier_and_half_paid_work() {
    let (g, capital, _, _, plan) = board();
    let on = ai(true);
    let library = Item::Building {
        building: name!("library"),
    };
    let mut displaced = g.clone();
    displaced.cities.get_mut(&capital).unwrap().queue = vec![library.clone()];
    on.claim_bombed_city_anti_air(&mut displaced, 0, &plan);
    assert_eq!(displaced.cities[&capital].queue.first(), Some(&sam()));

    let walls = Item::Building {
        building: name!("walls"),
    };
    let mut walled = g.clone();
    walled.cities.get_mut(&capital).unwrap().queue = vec![walls.clone()];
    on.claim_bombed_city_anti_air(&mut walled, 0, &plan);
    assert_eq!(walled.cities[&capital].queue.first(), Some(&walls));

    let threatened = StrategicPlan {
        threatened_city: Some(capital),
        ..plan.clone()
    };
    let mut held = g.clone();
    let tank = Item::Unit {
        unit: name!("infantry"),
    };
    held.cities.get_mut(&capital).unwrap().queue = vec![tank.clone()];
    on.claim_bombed_city_anti_air(&mut held, 0, &threatened);
    assert_eq!(held.cities[&capital].queue.first(), Some(&tank));
    let mut unthreatened = g.clone();
    unthreatened.cities.get_mut(&capital).unwrap().queue = vec![tank.clone()];
    on.claim_bombed_city_anti_air(&mut unthreatened, 0, &plan);
    assert_eq!(unthreatened.cities[&capital].queue.first(), Some(&sam()));
}

#[test]
fn the_upkeep_wait_does_not_set_the_claimed_unit_aside() {
    let (mut g, capital, _, _, plan) = board();
    // The wait opens at turn 120 at Online speed, as in the live games.
    g.game_speed = crate::setup::GameSpeed::Online;
    g.turn = 200;
    g.players[0].gold = 20.0;
    g.players[0].gold_per_turn = -30.0;
    let mut off = ai(false);
    off.enable_upkeep_waits_for_the_income();
    let mut on = ai(true);
    on.enable_upkeep_waits_for_the_income();
    g.cities.get_mut(&capital).unwrap().queue = vec![sam()];
    assert!(
        off.upkeep_waits_for(&g, 0, capital, &sam(), false, &plan),
        "fixture: the income cannot carry the unit"
    );
    assert!(!on.upkeep_waits_for(&g, 0, capital, &sam(), false, &plan));
}

#[test]
fn the_gene_is_a_native_opt_in() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.bombed_city_raises_its_anti_air);
    assert!(!AdvancedAi::legacy().bombed_city_raises_its_anti_air);
    ai.enable_bombed_city_raises_its_anti_air();
    assert!(ai.bombed_city_raises_its_anti_air);
    ai.disable_bombed_city_raises_its_anti_air();
    assert!(!ai.bombed_city_raises_its_anti_air);
}

#[test]
fn large_no_barbarians_planning_auto_arms_anti_air() {
    let mut g = Game::new_full(6, 74, 46, 130_249, 250, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    let capital = g.place_city(0, HOME, None);
    let rival = g.place_city(1, BOMBER_BASE, None);
    g.current = 0;
    g.turn = 140;
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    g.players[0].techs.insert(name!("guidance_systems"));
    g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
    g.spawn_test_unit("bomber", 1, BOMBER_BASE);
    g.host_buildable = Arc::new(BTreeMap::new());
    quote(&mut g, capital, 6.0);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: Some(1),
        target_city: Some(rival),
        threatened_city: None,
        desired_cities: 8,
        assessed_turn: g.turn,
    };

    let auto = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(!auto.bombed_city_raises_its_anti_air);
    assert_eq!(auto.bombed_city_covered(&g, 0, capital), Some(true));
    assert_eq!(
        auto.bombed_city_anti_air_defence(&g, 0, capital),
        Some(sam())
    );
    auto.claim_bombed_city_anti_air(&mut g, 0, &plan);
    assert_eq!(g.cities[&capital].queue.first(), Some(&sam()));

    // Without a hostile bomber reaching the city, auto-arm does NOT hijack a
    // wartime capital's queue for a preventive Anti-Air unit.
    for uid in g.player_unit_ids(1) {
        g.remove_unit(uid);
    }
    let launch = Item::Project {
        project: crate::name!("launch_earth_satellite"),
    };
    g.cities.get_mut(&capital).unwrap().queue = vec![launch.clone()];
    assert_eq!(auto.bombed_city_covered(&g, 0, capital), None);
    auto.claim_bombed_city_anti_air(&mut g, 0, &plan);
    assert_eq!(g.cities[&capital].queue.first(), Some(&launch));

    // Explicit opt-in still covers a wartime capital, while sparing active
    // Science endgame launch projects when no bomber reaches the city.
    let mut explicit = auto.clone();
    explicit.enable_bombed_city_raises_its_anti_air();
    g.players[0]
        .science_projects
        .insert("exoplanet_expedition".to_string());
    let laser = Item::Project {
        project: crate::name!("lagrange_laser_station"),
    };
    g.cities.get_mut(&capital).unwrap().queue = vec![laser.clone()];
    assert_eq!(explicit.bombed_city_covered(&g, 0, capital), Some(false));
    explicit.claim_bombed_city_anti_air(&mut g, 0, &plan);
    assert_eq!(g.cities[&capital].queue.first(), Some(&laser));

    // Barbarian-enabled games stay opt-in only.
    g.barb_pid = Some(6);
    assert_eq!(auto.bombed_city_covered(&g, 0, capital), None);
}

#[test]
fn active_spaceport_city_raises_anti_air_when_war_enemy_fields_bombers() {
    let (mut g, capital, far, _, plan) = board();
    // Cover the capital already so the claim inspects `far`.
    g.spawn_test_unit("mobile_sam", 0, HOME);
    let pad = g
        .wdisk(FAR, 1)
        .into_iter()
        .find(|pos| *pos != FAR && g.map.get(*pos).is_some_and(|t| t.district.is_none()))
        .expect("free land tile beside far city");
    g.map.tiles.get_mut(&pad).unwrap().district = Some(name!("spaceport"));
    g.map.tiles.get_mut(&pad).unwrap().owner_city = Some(far);
    g.cities
        .get_mut(&far)
        .unwrap()
        .districts
        .insert(name!("spaceport"), pad);

    let on = ai(true);
    assert!(!AdvancedAi::hostile_bomber_reaches(&g, 0, FAR));
    assert_eq!(
        on.bombed_city_covered(&g, 0, far),
        Some(false),
        "active Spaceport city is covered when war enemy fields a detected Bomber"
    );

    let mut frozen = ai(true);
    frozen.set_rival_rules_frozen();
    assert_eq!(
        frozen.bombed_city_covered(&g, 0, far),
        None,
        "frozen rival preserves pre-fix non-capital parity"
    );

    on.claim_bombed_city_anti_air(&mut g, 0, &plan);
    assert_eq!(g.cities[&far].queue.first(), Some(&sam()));

    // Once the enemy has no detected bombers on the board, non-air wars leave
    // the out-of-range Spaceport city untouched.
    let b = bomber(&g);
    g.remove_unit(b);
    assert_eq!(on.bombed_city_covered(&g, 0, far), None);
    let _ = capital;
}
