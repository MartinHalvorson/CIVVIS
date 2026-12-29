use super::*;

/// A founded capital and a second city four or more tiles away, every owned
/// plot a bare grassland hill (a Mine apiece with Mining), four citizens a
/// city, a Settler already walking (no city is due another one), no Builder,
/// and both queues training a routine Warrior.
fn backlogged_empire() -> (Game, u32, u32) {
    backlogged_empire_with_majors(1, 24, 16)
}

fn backlogged_empire_with_majors(majors: usize, width: i32, height: i32) -> (Game, u32, u32) {
    let mut game = Game::new_full(majors, width, height, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("the player opens with a settler");
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    for uid in game.player_unit_ids(0) {
        game.remove_unit(uid);
    }
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    let sites: Vec<Pos> = game.map.tiles.keys().copied().collect();
    let mut second = None;
    for site in sites {
        if game.wdist(site, home) < 4 {
            continue;
        }
        let settler = game.spawn_unit("settler", 0, site);
        if game.apply(0, &Action::FoundCity { unit: settler }).is_ok() {
            second = game
                .player_city_ids(0)
                .into_iter()
                .find(|cid| game.cities[cid].pos == site);
            break;
        }
        game.remove_unit(settler);
    }
    let second = second.expect("a legal second site");
    game.spawn_unit("settler", 0, home);
    game.players[0].techs.insert(crate::name!("mining"));
    for cid in [capital, second] {
        let center = game.cities[&cid].pos;
        let owned: Vec<Pos> = game.cities[&cid].owned_tiles.to_vec();
        for position in owned {
            if position == center || game.map.tiles[&position].district.is_some() {
                continue;
            }
            let tile = game.map.tiles.get_mut(&position).unwrap();
            tile.terrain = crate::name!("grassland");
            tile.hills = true;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
        }
        let city = game.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        city.queue = vec![unit("warrior")];
    }
    (game, capital, second)
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_builders_cover_the_worked_backlog();
    ai.enable_backlog_builder_takes_the_queue();
    ai
}

fn unit(name: &str) -> Item {
    Item::Unit {
        unit: Name::new(name),
    }
}

fn heads(game: &Game) -> Vec<Option<Item>> {
    game.player_city_ids(0)
        .into_iter()
        .map(|cid| game.cities[&cid].queue.first().cloned())
        .collect()
}

fn builders_at_head(game: &Game) -> usize {
    heads(game)
        .iter()
        .filter(|head| **head == Some(unit("builder")))
        .count()
}

/// A Granary nothing is paid into waits for the Builder while the charges
/// cover a third of the backlog or less, and the Granary's own claim leaves
/// that Builder in the queue. A Granary with work in it keeps its place, and so
/// does one the charges in hand allow.
#[test]
fn an_unpaid_granary_waits_for_the_backlog_builder() {
    let (mut game, capital, second) = backlogged_empire();
    game.players[0].techs.insert(crate::name!("pottery"));
    let granary = building("granary");
    for cid in [capital, second] {
        assert!(game.can_produce(0, cid, &granary), "fixture: a Granary");
        game.cities.get_mut(&cid).unwrap().queue = vec![granary.clone()];
    }
    let backlog = BasicAi::unimproved_worked_tiles(&game, 0) as i32;
    assert!(backlog >= 6, "fixture backlog {backlog}");
    let mut ai = armed();
    ai.enable_granary_claims_the_bound_queue();
    let plan = ai.assess(&game, 0);

    let mut claimed = game.clone();
    ai.claim_backlog_builder(&mut claimed, 0, &plan);
    assert_eq!(builders_at_head(&claimed), 1, "one Granary waits");
    // Both cities at their housing: the Granary's claim wants every queue.
    for cid in [capital, second] {
        let housing = claimed.city_housing(&claimed.cities[&cid]);
        claimed.cities.get_mut(&cid).unwrap().pop = (housing.ceil() as i32).max(4);
    }
    let before = heads(&claimed);
    ai.claim_bound_granaries(&mut claimed, 0, &plan);
    assert_eq!(
        heads(&claimed),
        before,
        "the Builder keeps the queue it took"
    );

    let mut paid = game.clone();
    for cid in [capital, second] {
        paid.cities.get_mut(&cid).unwrap().production = 1.0;
    }
    ai.claim_backlog_builder(&mut paid, 0, &plan);
    assert_eq!(
        builders_at_head(&paid),
        0,
        "a Granary under way is finished"
    );

    let mut covered = game.clone();
    let center = covered.cities[&capital].pos;
    let uid = covered.spawn_unit("builder", 0, center);
    covered.units.get_mut(&uid).unwrap().charges = backlog / 3 + 1;
    assert!(f64::from(backlog / 3 + 1) < f64::from(backlog) * 0.6);
    ai.claim_backlog_builder(&mut covered, 0, &plan);
    assert_eq!(builders_at_head(&covered), 0, "charges enough to wait for");
}

/// A city that wants a defender against barbarians and builds a Monument lets
/// the backlog's Builder in while the raider is three tiles off, and not with
/// one at the walls, a soldier in training or an idle queue.
#[test]
fn a_raider_down_the_road_does_not_keep_the_builder_out() {
    let mut game = Game::new_full(1, 32, 20, 936_221, 200, 0, true);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("the player opens with a settler");
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let raiders = game.barb_pid.expect("fixture: a barbarian seat");
    for pid in [0, raiders] {
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }
    let city = game.player_city_ids(0)[0];
    let home = game.cities[&city].pos;
    let land_at = |game: &Game, tiles: i32| {
        game.map
            .tiles
            .iter()
            .filter(|(pos, tile)| {
                game.wdist(**pos, home) == tiles
                    && !game.rules.is_water(tile)
                    && game.rules.is_passable(tile)
            })
            .map(|(pos, _)| *pos)
            .min()
            .expect("fixture: land at that distance")
    };
    let (far, near) = (land_at(&game, 3), land_at(&game, 2));
    let raider = game.spawn_unit("warrior", raiders, far);
    let ai = armed();
    let wants_defender = |game: &Game| ai.base.barbarian_defense_item(game, 0, city).is_some();
    let keeps = |game: &Game, head: Option<Item>| {
        let mut game = game.clone();
        game.cities.get_mut(&city).unwrap().queue = head.into_iter().collect();
        BasicAi::barbarians_keep_the_queue(&game, city)
    };
    assert!(wants_defender(&game), "fixture: the alarm is up");
    assert!(!keeps(&game, Some(building("monument"))));
    assert!(keeps(&game, Some(unit("archer"))), "a defender in training");
    assert!(keeps(&game, None), "the defender takes the idle queue");
    game.remove_unit(raider);
    game.spawn_unit("warrior", raiders, near);
    assert!(keeps(&game, Some(building("monument"))), "at the walls");
}

/// The blocked case: both cities train a routine Warrior at peace while the
/// worked backlog has no charge against it. Off (and with only the backlog
/// gate's idle-queue claim armed), nothing moves; on, one city puts a Builder
/// first per pass, the governor keeps it while the backlog still wants it,
/// and once the queued charges cover the backlog no further Builder comes.
#[test]
fn a_backlog_claims_a_builder_over_a_routine_unit() {
    let (game, _capital, _second) = backlogged_empire();
    let backlog = BasicAi::unimproved_worked_tiles(&game, 0);
    assert!(backlog >= 4, "fixture backlog {backlog}");
    assert_eq!(
        BasicAi::builder_charge_cover(&game, 0),
        0,
        "fixture: no charges"
    );

    let stock = AdvancedAi::new();
    let mut off = game.clone();
    let plan = stock.assess(&off, 0);
    stock.claim_backlog_builder(&mut off, 0, &plan);
    assert_eq!(builders_at_head(&off), 0, "off: no claim");

    let mut idle_only = AdvancedAi::new();
    idle_only.enable_builders_cover_the_worked_backlog();
    let mut busy = game.clone();
    let plan = idle_only.assess(&busy, 0);
    idle_only.claim_idle_queue_for_worked_backlog(&mut busy, 0, &plan);
    assert_eq!(
        builders_at_head(&busy),
        0,
        "the idle-queue claim cannot reach a busy queue"
    );

    let ai = armed();
    let mut on = game.clone();
    let plan = ai.assess(&on, 0);
    ai.claim_backlog_builder(&mut on, 0, &plan);
    assert_eq!(builders_at_head(&on), 1, "one Builder per pass");
    let claimed = on
        .player_city_ids(0)
        .into_iter()
        .find(|cid| on.cities[cid].queue.first() == Some(&unit("builder")))
        .unwrap();
    assert!(
        heads(&on).contains(&Some(unit("warrior"))),
        "the other city keeps its Warrior: one claim a pass"
    );
    let plan = ai.assess(&on, 0);
    assert!(
        ai.backlog_builder_holds(&on, 0, claimed, &plan, &unit("builder")),
        "the governor keeps the claimed Builder while the backlog wants it"
    );
    assert!(
        !stock.backlog_builder_holds(&on, 0, claimed, &plan, &unit("builder")),
        "off: no hold"
    );

    // Charges in hand that cover the backlog stop the claim.
    let mut covered = game.clone();
    let home = covered.cities[&claimed].pos;
    let uid = covered.spawn_unit("builder", 0, home);
    covered.units.get_mut(&uid).unwrap().charges = backlog as i32;
    let plan = ai.assess(&covered, 0);
    ai.claim_backlog_builder(&mut covered, 0, &plan);
    assert_eq!(
        builders_at_head(&covered),
        0,
        "a covered backlog claims nothing"
    );
}

/// A Settler, a Builder, a Trader, Walls and a freshly attacked city keep
/// their queues; at war with a major the gate stands down for a short army.
#[test]
fn settlers_traders_walls_and_attacked_cities_keep_their_queues() {
    let (game, _capital, _second) = backlogged_empire();
    let ai = armed();
    let walls = Item::Building {
        building: crate::name!("walls"),
    };
    for keep in [unit("settler"), unit("trader"), walls] {
        let mut busy = game.clone();
        for cid in busy.player_city_ids(0) {
            busy.cities.get_mut(&cid).unwrap().queue = vec![keep.clone()];
        }
        let plan = ai.assess(&busy, 0);
        ai.claim_backlog_builder(&mut busy, 0, &plan);
        assert!(
            heads(&busy).iter().all(|head| *head == Some(keep.clone())),
            "{keep:?} stays"
        );
    }
    let mut attacked = game.clone();
    let turn = attacked.turn.max(1);
    for cid in attacked.player_city_ids(0) {
        attacked.cities.get_mut(&cid).unwrap().last_attacked = turn;
    }
    let plan = ai.assess(&attacked, 0);
    ai.claim_backlog_builder(&mut attacked, 0, &plan);
    assert_eq!(
        builders_at_head(&attacked),
        0,
        "attacked cities keep their queues"
    );
}

/// The gene is registered and off by default.
#[test]
fn the_gene_is_registered_and_off_by_default() {
    let gene = crate::ai::advanced::gene("backlog-builder-takes-the-queue").expect("registered");
    assert_eq!(gene.field, "backlog_builder_takes_the_queue");
    assert!(!AdvancedAi::new().backlog_builder_takes_the_queue);
    assert!(armed().backlog_builder_takes_the_queue);
}

#[test]
fn first_paid_native_amphitheater_holds_only_with_a_live_screen_and_room_to_wait() {
    use std::sync::Arc;

    let (mut g, other, cid) = backlogged_empire_with_majors(6, 74, 46);
    g.turn = 81;
    g.difficulty = "deity".into();
    g.game_speed = crate::setup::GameSpeed::Online;
    g.map_script = crate::setup::MapScript::Continents;
    g.victory_conditions.culture = true;
    let item = Item::Building {
        building: crate::name!("amphitheater"),
    };
    let home = g.cities[&cid].pos;
    let cover = g
        .wdisk(home, 2)
        .into_iter()
        .find(|p| {
            g.wdist(*p, home) == 2 && g.map.get(*p).is_some_and(|tile| !g.rules.is_water(tile))
        })
        .expect("fixture: neighboring land for the screen");
    g.host_observed = Arc::new(g.wdisk(home, 6).into_iter().collect());
    Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(cid, 100);
    let c = g.cities.get_mut(&cid).unwrap();
    c.queue = vec![item.clone()];
    c.wall_hp = 100;
    c.production = 12.0;
    Arc::make_mut(&mut g.host_saved_work)
        .entry(cid)
        .or_default()
        .insert(Game::item_progress_key(&item), 12.0);
    Arc::make_mut(&mut g.host_buildable)
        .entry(cid)
        .or_default()
        .insert(
            Game::production_block_key(&item),
            crate::game::HostMenuEntry {
                cost: Some(75.0),
                turns: Some(5.0),
            },
        );
    g.spawn_test_unit("swordsman", 0, home);
    let archer = g.spawn_test_unit("archer", 0, cover);
    let rear = g.cities[&other].pos;
    let builder = g.spawn_test_unit("builder", 0, rear);
    g.units.get_mut(&builder).unwrap().charges = 5;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    assert!(!ai.native_backlog_spares_first_amphitheater(&g, 0, cid, &item));
    ai.enable_culture_theater_buildings_pass_the_claims();
    assert!(ai.native_backlog_spares_first_amphitheater(&g, 0, cid, &item));

    for failure in ["unpaid", "slow", "wounded", "charges", "second", "attack"] {
        let mut check = g.clone();
        match failure {
            "unpaid" => {
                Arc::make_mut(&mut check.host_saved_work)
                    .get_mut(&cid)
                    .unwrap()
                    .remove(&Game::item_progress_key(&item));
            }
            "slow" => {
                Arc::make_mut(&mut check.host_buildable)
                    .get_mut(&cid)
                    .unwrap()
                    .get_mut(&Game::production_block_key(&item))
                    .unwrap()
                    .turns = Some(7.0);
            }
            "wounded" => check.units.get_mut(&archer).unwrap().hp = 64,
            "charges" => check.units.get_mut(&builder).unwrap().charges = 4,
            "second" => check
                .cities
                .get_mut(&other)
                .unwrap()
                .buildings
                .push(crate::name!("amphitheater")),
            "attack" => {
                check.at_war.insert((0, 1));
                let threat = check.spawn_test_unit("knight", 1, cover);
                assert!(check.unit_visible_to(threat, 0));
            }
            _ => unreachable!(),
        }
        assert!(
            !ai.native_backlog_spares_first_amphitheater(&check, 0, cid, &item),
            "{failure}"
        );
    }
}

/// `prod-tiles-call-the-builders`: charges that meet the stock 60% cover
/// stop the stock claim. Under the gene the bare worked hills still call a
/// Builder, and the governor holds it under the same quota.
#[test]
fn production_ground_claims_and_holds_past_the_stock_cover() {
    let (mut game, capital, _second) = backlogged_empire();
    let backlog = BasicAi::unimproved_worked_tiles(&game, 0);
    let stock_quota = (backlog as f64 * BasicAi::WORKED_BACKLOG_COVER).ceil() as i32;
    assert!(
        stock_quota < backlog as i32,
        "the fixture's stock cover sits below the backlog: {stock_quota} of {backlog}"
    );
    let home = game.cities[&capital].pos;
    let uid = game.spawn_unit("builder", 0, home);
    game.units.get_mut(&uid).unwrap().charges = stock_quota;

    let stock = armed();
    let mut off = game.clone();
    let plan = stock.assess(&off, 0);
    stock.claim_backlog_builder(&mut off, 0, &plan);
    assert_eq!(builders_at_head(&off), 0, "the stock cover is met");

    let mut ai = armed();
    ai.enable_prod_tiles_call_the_builders();
    let mut on = game.clone();
    let plan = ai.assess(&on, 0);
    ai.claim_backlog_builder(&mut on, 0, &plan);
    assert_eq!(builders_at_head(&on), 1, "the production ground calls one");
    let claimed = on
        .player_city_ids(0)
        .into_iter()
        .find(|cid| on.cities[cid].queue.first() == Some(&unit("builder")))
        .unwrap();
    let plan = ai.assess(&on, 0);
    assert!(
        ai.backlog_builder_holds(&on, 0, claimed, &plan, &unit("builder")),
        "the governor keeps the Builder the gene claimed"
    );
    assert!(
        !stock.backlog_builder_holds(&on, 0, claimed, &plan, &unit("builder")),
        "the stock quota alone would not hold it"
    );
}

fn building(name: &str) -> Item {
    Item::Building {
        building: Name::new(name),
    }
}

/// `science-heads-keep-their-queue`: a Campus-family district (Korea's
/// Seowon too) and its buildings are science, matched by family.
#[test]
fn science_heads_are_the_campus_family() {
    let (game, capital, _second) = backlogged_empire();
    let pos = game.cities[&capital].pos;
    let district = |name: &str| Item::District {
        district: Name::new(name),
        pos,
    };
    for item in [
        building("library"),
        building("university"),
        building("research_lab"),
        district("campus"),
        district("seowon"),
    ] {
        assert!(
            AdvancedAi::science_head(&game, &item),
            "{item:?} is science"
        );
    }
    for item in [
        building("monument"),
        building("workshop"),
        district("theater_square"),
        unit("warrior"),
    ] {
        assert!(!AdvancedAi::science_head(&game, &item), "{item:?} is not");
    }
}

/// Science in progress keeps its queue: with both cities on a Library the
/// guarded claim waits rather than displace one, and with one city on a
/// Library and the other on a Warrior it takes the Warrior's queue. Off,
/// the stock claim takes a Library's queue.
#[test]
fn the_backlog_builder_spares_science_in_progress() {
    let (mut game, capital, second) = backlogged_empire();
    for cid in [capital, second] {
        game.cities.get_mut(&cid).unwrap().queue = vec![building("library")];
    }
    let stock = armed();
    let mut off = game.clone();
    let plan = stock.assess(&off, 0);
    stock.claim_backlog_builder(&mut off, 0, &plan);
    assert_eq!(
        builders_at_head(&off),
        1,
        "off: the claim takes a Library's queue"
    );

    let mut guarded = armed();
    guarded.enable_science_heads_keep_their_queue();
    let mut both = game.clone();
    let plan = guarded.assess(&both, 0);
    guarded.claim_backlog_builder(&mut both, 0, &plan);
    assert_eq!(
        builders_at_head(&both),
        0,
        "every city on science: the claim waits"
    );
    assert!(heads(&both)
        .iter()
        .all(|head| *head == Some(building("library"))));

    let mut mixed = game.clone();
    mixed.cities.get_mut(&second).unwrap().queue = vec![unit("warrior")];
    let plan = guarded.assess(&mixed, 0);
    guarded.claim_backlog_builder(&mut mixed, 0, &plan);
    assert_eq!(builders_at_head(&mixed), 1);
    assert_eq!(
        mixed.cities[&capital].queue.first(),
        Some(&building("library")),
        "the Library keeps its queue"
    );
    assert_eq!(mixed.cities[&second].queue.first(), Some(&unit("builder")));
}

#[test]
fn large_no_barbarians_board_arms_science_heads_keep_their_queue_with_parity() {
    let mut g = Game::new_full(6, 74, 46, 51_209, 250, 0, false);
    assert!(g.barb_pid.is_none());
    let cid = g.found_city_for(0, (10, 10), None);
    g.cities.get_mut(&cid).unwrap().queue = vec![building("library")];

    let planning = AdvancedAi::new();
    assert!(!planning.science_heads_keep_their_queue);
    assert!(
        planning.science_head_keeps_its_queue(&g, cid),
        "large No-Barbarians planning seat preserves in-progress Campus buildings"
    );

    let mut frozen = planning.clone();
    frozen.rival_rules_frozen = true;
    assert!(
        !frozen.science_head_keeps_its_queue(&g, cid),
        "frozen rival keeps explicit opt-in parity"
    );

    let mut with_barbs = g.clone();
    with_barbs.barb_pid = Some(6);
    assert!(
        !planning.science_head_keeps_its_queue(&with_barbs, cid),
        "Barbarian-active board keeps explicit opt-in parity"
    );
}

/// One pass over the cities takes the empire-wide backlog census once, not
/// once per city, and both idle-queue passes do.
///
/// Every city of the pass reaches `worked_backlog_builder`, which counts the
/// unimproved worked tiles of the whole empire to decide about one city. With
/// no query scope around the loop each of those counts was taken afresh: C
/// cities, C censuses, C x C citizen assignments. The answer was never wrong,
/// which is why nothing but a profile could see it.
#[test]
fn a_pass_over_the_cities_counts_the_backlog_once() {
    let (game, _capital, _second) = backlogged_empire();
    let ai = armed();
    let plan = ai.assess(&game, 0);
    let unscoped = {
        let before = Game::worked_backlog_censuses();
        for cid in game.player_city_ids(0) {
            assert!(ai.backlog_builder_item(&game, 0, cid, &plan).is_some());
        }
        Game::worked_backlog_censuses() - before
    };
    assert!(
        unscoped >= 2,
        "fixture: both cities reach the census, and unscoped each takes its own ({unscoped})"
    );
    let before = Game::worked_backlog_censuses();
    let candidate = ai.backlog_builder_claim_candidate(&game, 0, &plan, None);
    assert!(candidate.is_some(), "fixture: the pass names a city");
    assert_eq!(Game::worked_backlog_censuses() - before, 1);

    // The idle-queue claim's own pass, over two idle queues.
    let mut idle = game.clone();
    for cid in idle.player_city_ids(0) {
        idle.cities.get_mut(&cid).unwrap().queue.clear();
    }
    let mut idle_only = AdvancedAi::new();
    idle_only.enable_builders_cover_the_worked_backlog();
    let plan = idle_only.assess(&idle, 0);
    let before = Game::worked_backlog_censuses();
    idle_only.claim_idle_queue_for_worked_backlog(&mut idle, 0, &plan);
    assert_eq!(
        builders_at_head(&idle),
        1,
        "fixture: an idle queue is claimed"
    );
    assert_eq!(
        Game::worked_backlog_censuses() - before,
        1,
        "two idle cities, one census"
    );
}

fn paid_builder_plan(turn: u32) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: turn,
    }
}

fn native_paid_first_builder() -> (Game, AdvancedAi, u32, StrategicPlan) {
    let (mut g, cid, _) = backlogged_empire();
    g.turn = 42;
    g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    let c = g.cities.get_mut(&cid).unwrap();
    c.queue.clear();
    c.production = 1.0;
    let position = c.pos;
    std::sync::Arc::make_mut(&mut g.host_observed).insert(position);
    std::sync::Arc::make_mut(&mut g.host_buildable)
        .entry(cid)
        .or_default()
        .insert(
            Game::production_block_key(&unit("builder")),
            crate::game::HostMenuEntry {
                cost: Some(25.0),
                turns: Some(1.0),
            },
        );
    std::sync::Arc::make_mut(&mut g.host_saved_work)
        .entry(cid)
        .or_default()
        .insert(Game::item_progress_key(&unit("builder")), 18.0);
    let mut ai = armed();
    ai.victory_target = Some(VictoryTarget::Domination);
    (g, ai, cid, paid_builder_plan(42))
}

#[test]
fn a_native_idle_capital_resumes_its_paid_first_builder_ahead_of_fresh_growth() {
    let (mut game, ai, city, plan) = native_paid_first_builder();
    // The first writer already placed a speculative Monument, but the
    // native bank has no paid work for it.
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    game.cities.get_mut(&city).unwrap().queue = vec![monument];
    let draft = ai.banked_first_backlog_builder(&game, 0, &plan);
    assert!(draft.is_some());
    let granary = Item::Building {
        building: crate::name!("granary"),
    };
    let c = game.cities.get_mut(&city).unwrap();
    c.queue = vec![granary.clone()];
    ai.resume_banked_first_backlog_builder(&mut game, 0, draft);
    assert_eq!(game.cities[&city].queue.first(), Some(&unit("builder")));
    assert_eq!(game.cities[&city].production, 19.0);
    assert!(!game.cities[&city]
        .production_progress
        .contains_key(&Game::item_progress_key(&granary)));
}

#[test]
fn an_invested_native_granary_is_not_a_fresh_foundation() {
    let (mut game, ai, city, plan) = native_paid_first_builder();
    let granary = Item::Building {
        building: crate::name!("granary"),
    };
    game.cities.get_mut(&city).unwrap().queue = vec![granary.clone()];
    std::sync::Arc::make_mut(&mut game.host_saved_work)
        .get_mut(&city)
        .unwrap()
        .insert(Game::item_progress_key(&granary), 7.0);
    assert!(ai.banked_first_backlog_builder(&game, 0, &plan).is_none());
}

#[test]
fn an_emergency_or_existing_builder_takes_precedence_over_the_bank() {
    let (game, ai, city, mut plan) = native_paid_first_builder();
    plan.threatened_city = Some(city);
    assert!(ai.banked_first_backlog_builder(&game, 0, &plan).is_none());
    plan.threatened_city = None;
    let mut soldier = game.speculative_clone();
    let draft = ai.banked_first_backlog_builder(&soldier, 0, &plan);
    soldier
        .cities
        .get_mut(&city)
        .unwrap()
        .queue
        .push(unit("warrior"));
    ai.resume_banked_first_backlog_builder(&mut soldier, 0, draft);
    assert_eq!(soldier.cities[&city].queue.first(), Some(&unit("warrior")));
    let mut covered = game.speculative_clone();
    covered.spawn_unit("builder", 0, covered.cities[&city].pos);
    assert!(ai
        .banked_first_backlog_builder(&covered, 0, &plan)
        .is_none());
}

#[test]
fn modeled_bank_does_not_need_a_host_quote_or_double_count_its_paid_work() {
    let (mut g, city, _) = backlogged_empire();
    g.turn = 42;
    let mut ai = armed();
    ai.victory_target = Some(VictoryTarget::Domination);
    let item = unit("builder");
    let banked = g.item_cost_for_city(0, city, &item) - 1.0;
    let c = g.cities.get_mut(&city).unwrap();
    c.queue.clear();
    c.production = 0.0;
    c.production_progress
        .insert(Game::item_progress_key(&item), banked);
    let plan = paid_builder_plan(g.turn);
    let draft = ai.banked_first_backlog_builder(&g, 0, &plan);
    assert!(draft.is_some());
    ai.resume_banked_first_backlog_builder(&mut g, 0, draft);
    assert_eq!(g.cities[&city].queue.first(), Some(&item));
    assert_eq!(g.item_invested_production(city, &item), banked);
}

#[test]
fn backlog_builder_skips_pillaged_city_and_keeps_frozen_parity() {
    let (mut game, capital, second) = backlogged_empire();
    game.players[0].techs.insert(crate::name!("writing"));
    let home = game.cities[&capital].pos;
    let site =
        game.wdisk(home, 1)
            .into_iter()
            .filter(|pos| *pos != home)
            .find(|pos| {
                game.map.tiles.get(pos).is_some_and(|tile| {
                    !game.rules.is_water(tile) && tile.owner_city == Some(capital)
                })
            })
            .expect("fixture: an owned land tile beside the capital");
    let city = game.cities.get_mut(&capital).unwrap();
    city.pop = 6;
    city.districts.insert(crate::name!("campus"), site);
    let tile = game.map.tiles.get_mut(&site).unwrap();
    tile.district = Some(crate::name!("campus"));
    tile.pillaged = true;

    let mut ai = armed();
    ai.enable_pillaged_districts_repair_first();
    let plan = ai.assess(&game, 0);
    assert!(
        ai.pillaged_repair_item(&game, 0, capital).is_some(),
        "fixture: capital has a ready pillaged district repair"
    );

    let mut live_g = game.clone();
    ai.claim_backlog_builder(&mut live_g, 0, &plan);
    ai.claim_pillaged_repairs(&mut live_g, 0);
    assert_eq!(
        live_g.cities[&second].queue.first(),
        Some(&unit("builder")),
        "clean second city receives the backlog Builder instead of losing it to capital's repair"
    );
    assert!(
        matches!(
            live_g.cities[&capital].queue.first(),
            Some(Item::Repair { .. })
        ),
        "pillaged capital repairs its Campus without ping-ponging through a Builder"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    let mut frozen_g = game;
    frozen.claim_backlog_builder(&mut frozen_g, 0, &plan);
    assert_eq!(
        frozen_g.cities[&capital].queue.first(),
        Some(&unit("builder")),
        "frozen rival chair preserves pre-fix selection"
    );
}

#[test]
fn backlog_builder_spares_held_stuck_trade_slot_market_and_keeps_frozen_parity() {
    let (mut game, capital, second) = backlogged_empire();
    // Add a third city so `stuck_trade_slot_shortfall` wants >= 2 trade slots.
    let home = game.cities[&capital].pos;
    let second_pos = game.cities[&second].pos;
    let sites: Vec<Pos> = game.map.tiles.keys().copied().collect();
    let mut founded = false;
    for site in sites {
        if game.wdist(site, home) < 4 || game.wdist(site, second_pos) < 4 {
            continue;
        }
        let settler = game.spawn_unit("settler", 0, site);
        if game.apply(0, &Action::FoundCity { unit: settler }).is_ok() {
            founded = true;
            break;
        }
        game.remove_unit(settler);
    }
    assert!(founded, "fixture: third city founds");
    game.players[0].techs.insert(crate::name!("currency"));
    std::sync::Arc::make_mut(&mut game.observed_trade_capacity).insert(0, 1);
    crate::game::install_test_district(&mut game, capital, "commercial_hub");
    let market = building("market");
    game.cities.get_mut(&capital).unwrap().pop = 6;
    game.cities.get_mut(&capital).unwrap().queue = vec![market.clone()];
    // Make `capital` clearly the fastest city so frozen parity is unambiguous
    // and Market finishes well within `stuck_market_max_turns`.
    std::sync::Arc::make_mut(&mut game.observed_city_yield_adjustments).insert(
        capital,
        crate::rules::Yields {
            production: 20.0,
            ..Default::default()
        },
    );
    assert!(game.can_produce(0, capital, &market));

    let mut ai = armed();
    ai.enable_stuck_trade_slot_reclaims_the_market();
    let plan = ai.assess(&game, 0);
    assert!(
        ai.stuck_trade_slot_market_holds(&game, 0, capital, &plan, &market),
        "fixture: capital's Market is held by stuck-trade-slot-reclaims-the-market"
    );

    let mut live_g = game.clone();
    ai.claim_backlog_builder(&mut live_g, 0, &plan);
    assert_eq!(
        live_g.cities[&capital].queue.first(),
        Some(&market),
        "capital keeps its held Market instead of ping-ponging Builder <-> Market"
    );
    assert_eq!(
        builders_at_head(&live_g),
        1,
        "another city receives the backlog Builder instead"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    let mut frozen_g = game;
    frozen.claim_backlog_builder(&mut frozen_g, 0, &plan);
    assert_eq!(
        frozen_g.cities[&capital].queue.first(),
        Some(&unit("builder")),
        "frozen rival chair preserves pre-fix selection"
    );
}

#[test]
fn backlog_builder_skips_near_done_head_and_keeps_frozen_parity() {
    let (mut game, capital, second) = backlogged_empire();
    let warrior = unit("warrior");
    assert!(game.can_produce(0, capital, &warrior));
    game.cities.get_mut(&capital).unwrap().queue = vec![warrior.clone()];
    let cost = game.item_cost_for_city(0, capital, &warrior);
    let target_prod = (cost / 2.5).max(12.0);
    let base_prod = game.city_yields(capital).production;
    std::sync::Arc::make_mut(&mut game.observed_city_yield_adjustments).insert(
        capital,
        crate::rules::Yields {
            production: target_prod - base_prod,
            ..Default::default()
        },
    );
    game.board_written();
    let prod = game.city_yields(capital).production;
    // 1.5 turns left: > 1 turn (deferrable by idle_route_trader_may_defer),
    // <= 2 turns (protected by near-done-work-finishes).
    game.cities.get_mut(&capital).unwrap().production = (cost - 1.5 * prod).max(1.0);

    let mut ai = armed();
    ai.enable_near_done_work_finishes();
    let plan = ai.assess(&game, 0);
    assert!(
        ai.near_done_head_holds(&game, 0, capital, &plan, &warrior),
        "fixture: capital's near-done Warrior is held by near-done-work-finishes"
    );

    let mut live_g = game.clone();
    ai.claim_backlog_builder(&mut live_g, 0, &plan);
    assert_eq!(
        live_g.cities[&capital].queue.first(),
        Some(&warrior),
        "capital keeps its near-done Warrior instead of wasting the 1/turn Builder claim"
    );
    assert_eq!(
        live_g.cities[&second].queue.first(),
        Some(&unit("builder")),
        "second city receives the backlog Builder instead"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    let mut frozen_g = game;
    frozen.claim_backlog_builder(&mut frozen_g, 0, &plan);
    assert_eq!(
        frozen_g.cities[&capital].queue.first(),
        Some(&unit("builder")),
        "frozen rival chair preserves pre-fix selection"
    );
}

#[test]
fn backlog_builder_skips_bound_granary_reclaim_city_and_keeps_frozen_parity() {
    let (mut game, capital, second) = backlogged_empire();
    game.players[0].techs.insert(crate::name!("pottery"));
    let cap_housing = game.city_housing(&game.cities[&capital]).ceil() as i32;
    game.cities.get_mut(&capital).unwrap().pop = cap_housing.clamp(3, 6);
    game.cities.get_mut(&second).unwrap().pop = 3;
    game.cities
        .get_mut(&second)
        .unwrap()
        .buildings
        .push(crate::name!("granary"));
    // Make `capital` clearly faster so it would otherwise win the Builder claim,
    // while 4 charges in hand exceed a third of the 6-9 tile backlog so
    // `granary_waits_for_the_builder` is false and `claim_bound_granaries`
    // would immediately evict a Builder placed in `capital`.
    std::sync::Arc::make_mut(&mut game.observed_city_yield_adjustments).insert(
        capital,
        crate::rules::Yields {
            production: 20.0,
            ..Default::default()
        },
    );
    let home = game.cities[&capital].pos;
    let builder_id = game.spawn_unit("builder", 0, home);
    game.units.get_mut(&builder_id).unwrap().charges = 4;
    game.board_written();

    let mut ai = armed();
    ai.enable_the_worked_backlog_gets_its_builder_first();
    ai.enable_granary_claims_the_bound_queue();
    let plan = ai.assess(&game, 0);
    let granary = building("granary");
    assert!(
        ai.bound_granary_item(&game, 0, capital, &plan).is_some(),
        "fixture: capital is housing-bound and eligible for a Granary"
    );
    assert!(
        !BasicAi::granary_waits_for_the_builder(&game, 0, capital, &granary, 0),
        "fixture: 4 charges > backlog/3 so Granary will not wait for the Builder"
    );
    assert!(
        ai.bound_granary_item(&game, 0, second, &plan).is_none(),
        "fixture: second city already holds a Granary"
    );

    let mut live_g = game.clone();
    ai.claim_worked_backlog_builder_first(&mut live_g, 0, &plan);
    ai.claim_bound_granaries(&mut live_g, 0, &plan);
    assert_eq!(
        live_g.cities[&capital].queue.first(),
        Some(&granary),
        "housing-bound capital claims its Granary cleanly without bouncing a Builder"
    );
    assert_eq!(
        live_g.cities[&second].queue.first(),
        Some(&unit("builder")),
        "empire's 1/turn early backlog Builder routes to the next clean city"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    let mut frozen_g = game;
    frozen.claim_worked_backlog_builder_first(&mut frozen_g, 0, &plan);
    assert_eq!(
        frozen_g.cities[&capital].queue.first(),
        Some(&unit("builder")),
        "frozen rival chair preserves pre-fix selection"
    );
}

#[test]
fn backlog_builder_skips_science_road_eureka_build_and_keeps_frozen_parity() {
    let (mut game, capital, second) = backlogged_empire();
    for tech in [
        "animal_husbandry",
        "archery",
        "bronze_working",
        "iron_working",
        "wheel",
        "engineering",
    ] {
        game.players[0].techs.insert(Name::new(tech));
    }
    let home = game.cities[&capital].pos;
    game.spawn_unit("archer", 0, home);
    game.spawn_unit("archer", 0, home);
    let archer = unit("archer");
    game.cities.get_mut(&capital).unwrap().queue = vec![archer.clone()];
    game.cities.get_mut(&capital).unwrap().production = 0.0;
    game.cities.get_mut(&second).unwrap().queue = vec![unit("warrior")];
    // Make `capital` clearly faster so it would otherwise win the 1/turn
    // backlog Builder claim, while still needing >1 turn on the Archer.
    std::sync::Arc::make_mut(&mut game.observed_city_yield_adjustments).insert(
        capital,
        crate::rules::Yields {
            production: 10.0,
            ..Default::default()
        },
    );
    game.board_written();

    let mut ai = armed();
    ai.victory_target = Some(VictoryTarget::Science);
    ai.enable_the_worked_backlog_gets_its_builder_first();
    ai.enable_science_road_builds_its_eurekas();
    let plan = ai.assess(&game, 0);
    assert!(
        ai.science_road_build_holds(&game, 0, capital, &plan, &archer),
        "fixture: capital holds the last Machinery Eureka Archer"
    );

    let mut live_g = game.clone();
    ai.claim_worked_backlog_builder_first(&mut live_g, 0, &plan);
    assert_eq!(
        live_g.cities[&capital].queue.first(),
        Some(&archer),
        "backlog Builder leaves the Science-road Eureka Archer intact instead of bouncing"
    );
    assert_eq!(
        live_g.cities[&second].queue.first(),
        Some(&unit("builder")),
        "empire's 1/turn backlog Builder routes cleanly to the second city"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    let mut frozen_g = game;
    frozen.claim_worked_backlog_builder_first(&mut frozen_g, 0, &plan);
    assert_eq!(
        frozen_g.cities[&capital].queue.first(),
        Some(&unit("builder")),
        "frozen rival chair preserves pre-fix selection"
    );
}

#[test]
fn backlog_builder_skips_royal_society_and_keeps_frozen_parity() {
    let (mut game, capital, second) = backlogged_empire();
    game.victory_conditions.science = true;
    game.players[0].techs.insert(crate::name!("chemistry"));
    game.players[0].techs.insert(crate::name!("rocketry"));
    let center = game.cities[&capital].pos;
    let plaza_plot = game.cities[&capital]
        .owned_tiles
        .iter()
        .copied()
        .find(|&pos| pos != center && game.map.tiles[&pos].district.is_none())
        .expect("fixture: owned non-center plot for Government Plaza");
    game.cities
        .get_mut(&capital)
        .unwrap()
        .districts
        .insert(crate::name!("government_plaza"), plaza_plot);
    game.map.tiles.get_mut(&plaza_plot).unwrap().district = Some(crate::name!("government_plaza"));
    let royal_society = Item::Building {
        building: crate::name!("royal_society"),
    };
    game.cities.get_mut(&capital).unwrap().queue = vec![royal_society.clone()];
    game.cities.get_mut(&capital).unwrap().production = 0.0;
    game.cities.get_mut(&second).unwrap().queue = vec![unit("warrior")];
    // Make `capital` strictly faster so it would otherwise win the 1/turn
    // backlog Builder claim while Royal Society still takes >1 turn.
    std::sync::Arc::make_mut(&mut game.observed_city_yield_adjustments).insert(
        capital,
        crate::rules::Yields {
            production: 10.0,
            ..Default::default()
        },
    );
    game.board_written();

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_builders_cover_the_worked_backlog();
    ai.enable_backlog_builder_takes_the_queue();
    ai.enable_the_worked_backlog_gets_its_builder_first();
    ai.enable_royal_society_feeds_the_launch();
    let plan = ai.assess(&game, 0);
    assert!(
        ai.keep_royal_society_launch_item(&game, 0, capital, &royal_society),
        "fixture: capital holds Royal Society for royal-society-feeds-the-launch"
    );

    let mut live_g = game.clone();
    ai.claim_worked_backlog_builder_first(&mut live_g, 0, &plan);
    assert_eq!(
        live_g.cities[&capital].queue.first(),
        Some(&royal_society),
        "planning seat spares Royal Society instead of bouncing same-frame"
    );
    assert_eq!(
        live_g.cities[&second].queue.first(),
        Some(&unit("builder")),
        "empire's 1/turn backlog Builder routes cleanly to the second city"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    let mut frozen_g = game;
    frozen.claim_worked_backlog_builder_first(&mut frozen_g, 0, &plan);
    assert_eq!(
        frozen_g.cities[&capital].queue.first(),
        Some(&unit("builder")),
        "frozen rival chair preserves pre-fix selection"
    );
}

#[test]
fn backlog_builder_routes_past_first_campus_reclaim_and_keeps_frozen_parity() {
    let (mut game, capital, second) = backlogged_empire();
    game.players[0].techs.insert(crate::name!("writing"));
    // Give `second` a completed Campus + Library so only `capital` is about to
    // be claimed by `campus-and-library-before-the-claims` for its first Campus.
    let second_center = game.cities[&second].pos;
    let second_campus_plot = game.cities[&second]
        .owned_tiles
        .iter()
        .copied()
        .find(|&pos| pos != second_center && game.map.tiles[&pos].district.is_none())
        .expect("fixture: owned non-center plot for second city's Campus");
    game.cities
        .get_mut(&second)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), second_campus_plot);
    game.map
        .tiles
        .get_mut(&second_campus_plot)
        .unwrap()
        .district = Some(crate::name!("campus"));
    game.cities
        .get_mut(&second)
        .unwrap()
        .buildings
        .push(crate::name!("library"));
    game.cities.get_mut(&capital).unwrap().queue.clear();
    game.cities.get_mut(&capital).unwrap().production = 0.0;
    game.cities.get_mut(&second).unwrap().queue = vec![unit("warrior")];
    // Make `capital` faster so it would otherwise win the 1/turn backlog
    // Builder claim, while a fresh Builder still takes >1 turn.
    std::sync::Arc::make_mut(&mut game.observed_city_yield_adjustments).insert(
        capital,
        crate::rules::Yields {
            production: 8.0,
            ..Default::default()
        },
    );
    game.board_written();

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_builders_cover_the_worked_backlog();
    ai.enable_backlog_builder_takes_the_queue();
    ai.enable_the_worked_backlog_gets_its_builder_first();
    ai.enable_science_campus_and_library_pass_the_claims();
    let plan = ai.assess(&game, 0);
    let builder = unit("builder");
    assert!(
        ai.campus_and_library_will_reclaim(&game, 0, capital, &plan, &builder),
        "fixture: capital's first Campus will reclaim a fresh Builder on the same frame"
    );
    assert!(
        !ai.campus_and_library_will_reclaim(&game, 0, second, &plan, &builder),
        "fixture: second city already has Campus + Library"
    );

    let mut live_g = game.clone();
    ai.claim_worked_backlog_builder_first(&mut live_g, 0, &plan);
    ai.claim_free_slot_campus(&mut live_g, 0, &plan);
    assert!(
        matches!(
            live_g.cities[&capital].queue.first(),
            Some(Item::District { district, .. }) if live_g.district_family(*district) == "campus"
        ),
        "capital receives its first Campus cleanly without bouncing through Builder"
    );
    assert_eq!(
        live_g.cities[&second].queue.first(),
        Some(&builder),
        "empire's 1/turn backlog Builder routes to the second city on the same turn"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    let mut frozen_g = game;
    frozen.claim_worked_backlog_builder_first(&mut frozen_g, 0, &plan);
    assert_eq!(
        frozen_g.cities[&capital].queue.first(),
        Some(&builder),
        "frozen rival chair preserves pre-fix selection"
    );
}

#[test]
fn planning_caps_simultaneous_and_wartime_backlog_builders_with_frozen_parity() {
    let (mut game, capital, second) = backlogged_empire_with_majors(2, 30, 20);
    // Found a 3rd city so cap = ceil(3/2).clamp(2, 4) = 2 < n_cities = 3.
    let home = game.cities[&capital].pos;
    let second_pos = game.cities[&second].pos;
    let sites: Vec<Pos> = game.map.tiles.keys().copied().collect();
    let mut third = None;
    for site in sites {
        if game.wdist(site, home) < 4 || game.wdist(site, second_pos) < 4 {
            continue;
        }
        let settler = game.spawn_unit("settler", 0, site);
        if game.apply(0, &Action::FoundCity { unit: settler }).is_ok() {
            third = game
                .player_city_ids(0)
                .into_iter()
                .find(|cid| game.cities[cid].pos == site);
            break;
        }
        game.remove_unit(settler);
    }
    let third = third.expect("fixture: third city founds");
    let third_center = game.cities[&third].pos;
    let third_owned: Vec<Pos> = game.cities[&third].owned_tiles.to_vec();
    for pos in third_owned {
        if pos == third_center || game.map.tiles[&pos].district.is_some() {
            continue;
        }
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.hills = true;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
    }
    game.cities.get_mut(&third).unwrap().pop = 4;
    game.cities.get_mut(&third).unwrap().queue = vec![unit("warrior")];

    let mut ai = armed();
    ai.enable_the_worked_backlog_gets_its_builder_first();
    let plan = ai.assess(&game, 0);

    // 1. All three passes in the same turn queue at most ONE simultaneous
    // backlog Builder under planning rules.
    let mut single_pass = game.clone();
    single_pass.cities.get_mut(&third).unwrap().queue.clear();
    ai.claim_worked_backlog_builder_first(&mut single_pass, 0, &plan);
    ai.claim_backlog_builder(&mut single_pass, 0, &plan);
    ai.claim_idle_queue_for_worked_backlog(&mut single_pass, 0, &plan);
    assert_eq!(
        builders_at_head(&single_pass),
        1,
        "planning caps simultaneous backlog Builders to one city at a time"
    );

    // 2. Two Builders already afield reach the 3-city cap (2) under planning,
    // while a frozen chair still claims up to n_cities (3).
    let mut capped = game.clone();
    for _ in 0..2 {
        let uid = capped.spawn_unit("builder", 0, home);
        capped.units.get_mut(&uid).unwrap().charges = 1;
    }
    let plan_capped = ai.assess(&capped, 0);
    let mut live_capped = capped.clone();
    ai.claim_backlog_builder(&mut live_capped, 0, &plan_capped);
    assert_eq!(
        builders_at_head(&live_capped),
        0,
        "planning respects ceil(n/2).clamp(2, 4) concurrent backlog Builder cap"
    );
    let mut frozen = armed();
    frozen.enable_the_worked_backlog_gets_its_builder_first();
    frozen.set_rival_rules_frozen();
    let mut frozen_capped = capped;
    frozen.claim_backlog_builder(&mut frozen_capped, 0, &plan_capped);
    assert_eq!(
        builders_at_head(&frozen_capped),
        1,
        "frozen rival chair preserves n_cities cap"
    );

    // 3. Outgunned in a major war with 1 Builder already afield: planning
    // leaves queues to military/infrastructure instead of claiming a 2nd.
    let mut war_g = game;
    for cid in war_g.player_city_ids(0) {
        war_g.cities.get_mut(&cid).unwrap().queue = vec![building("monument")];
    }
    war_g.at_war.insert((0, 1));
    let b1 = war_g.spawn_unit("builder", 0, home);
    war_g.units.get_mut(&b1).unwrap().charges = 1;
    for _ in 0..3 {
        war_g.spawn_unit("warrior", 0, home);
    }
    let enemy_pos = war_g
        .player_unit_ids(1)
        .first()
        .map(|uid| war_g.units[uid].pos)
        .unwrap_or(home);
    for _ in 0..4 {
        war_g.spawn_unit("knight", 1, enemy_pos);
    }
    assert!(war_g.military_power(1) > war_g.military_power(0));
    let plan_war = ai.assess(&war_g, 0);
    let mut live_war = war_g.clone();
    ai.claim_backlog_builder(&mut live_war, 0, &plan_war);
    assert_eq!(
        builders_at_head(&live_war),
        0,
        "outgunned seat at major war with 1 Builder afield skips a 2nd backlog Builder"
    );
    let mut frozen_war = war_g;
    frozen.claim_backlog_builder(&mut frozen_war, 0, &plan_war);
    assert_eq!(
        builders_at_head(&frozen_war),
        1,
        "frozen rival chair preserves pre-fix wartime Builder claim"
    );
}

#[test]
fn planning_spares_factory_and_producer_claims_from_backlog_builder() {
    let (mut game, capital, second) = backlogged_empire();
    let home = game.cities[&capital].pos;
    let second_pos = game.cities[&second].pos;
    // Add a 3rd city so `factory_claim_holds` / `producer_zone_claim_holds` are active.
    let sites: Vec<Pos> = game.map.tiles.keys().copied().collect();
    for site in sites {
        if game.wdist(site, home) < 4 || game.wdist(site, second_pos) < 4 {
            continue;
        }
        let settler = game.spawn_unit("settler", 0, site);
        if game.apply(0, &Action::FoundCity { unit: settler }).is_ok() {
            break;
        }
        game.remove_unit(settler);
    }
    game.players[0].techs.insert(crate::name!("apprenticeship"));
    game.players[0]
        .techs
        .insert(crate::name!("industrialization"));
    crate::game::install_test_district(&mut game, capital, "industrial_zone");
    game.cities
        .get_mut(&capital)
        .unwrap()
        .buildings
        .push(crate::name!("workshop"));
    let factory = building("factory");
    assert!(game.can_produce(0, capital, &factory));
    game.cities.get_mut(&capital).unwrap().queue = vec![factory.clone()];
    game.cities.get_mut(&second).unwrap().queue = vec![unit("warrior")];
    // Make `capital` clearly the fastest city so it would otherwise win the
    // backlog Builder claim while Factory still takes > 1 turn.
    std::sync::Arc::make_mut(&mut game.observed_city_yield_adjustments).insert(
        capital,
        crate::rules::Yields {
            production: 15.0,
            ..Default::default()
        },
    );
    game.board_written();

    let mut ai = armed();
    ai.enable_industrial_zone_claims_the_factory();
    let plan = ai.assess(&game, 0);
    assert!(
        ai.factory_claim_holds(&game, 0, capital, &plan, &factory),
        "fixture: capital holds a Factory claim"
    );

    let mut live_g = game.clone();
    ai.claim_backlog_builder(&mut live_g, 0, &plan);
    assert_eq!(
        live_g.cities[&capital].queue.first(),
        Some(&factory),
        "planning spares a held Factory instead of overwriting it with a Builder"
    );
    assert_eq!(
        builders_at_head(&live_g),
        1,
        "another city trains the backlog Builder instead"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    let mut frozen_g = game;
    frozen.claim_backlog_builder(&mut frozen_g, 0, &plan);
    assert_eq!(
        frozen_g.cities[&capital].queue.first(),
        Some(&unit("builder")),
        "frozen rival chair preserves pre-fix selection"
    );
}

#[test]
fn large_no_barbarians_board_arms_science_multiplier_payoff_and_restores_prod_builders_flag() {
    let mut g = Game::new_full(6, 74, 46, 811_005, 250, 0, false);
    assert!(g.barb_pid.is_none());
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    let cid = g.found_city_for(0, (10, 10), None);
    for pid in 1..6 {
        g.found_city_for(pid, (10 + ((pid - 1) as i32) * 10, 20), None);
    }
    g.current = 0;
    g.players[0].techs.insert(crate::name!("writing"));
    g.players[0].policies.insert(crate::name!("rationalism"));
    let campus_pos = (11, 10);
    g.map.tiles.get_mut(&campus_pos).unwrap().district = Some(crate::name!("campus"));
    let city = g.cities.get_mut(&cid).unwrap();
    city.pop = 15;
    city.districts.insert(crate::name!("campus"), campus_pos);
    g.board_written();

    let library = Item::Building {
        building: crate::name!("library"),
    };
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    let mut ai = AdvancedAi::new();
    assert!(!ai.science_multiplier_payoff);
    assert!(!ai.base.prod_tiles_call_the_builders);
    let counts = ai.counts(&g, 0);
    let planning_val = ai.production_value(&g, 0, cid, &library, &plan, &counts);

    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    let frozen_val = frozen.production_value(&g, 0, cid, &library, &plan, &counts);
    assert!(
        planning_val > frozen_val,
        "large No-Barbarians planning seat prices Rationalism Campus multiplier ({planning_val} > {frozen_val})"
    );

    let mut with_barbs = g.clone();
    with_barbs.barb_pid = Some(6);
    let barb_val = ai.production_value(&with_barbs, 0, cid, &library, &plan, &counts);
    assert!(
        (barb_val - frozen_val).abs() < 1e-6,
        "Barbarian-active board keeps explicit opt-in parity ({barb_val} vs {frozen_val})"
    );

    ai.take_turn_inner(&mut g, 0);
    assert!(
        !ai.base.prod_tiles_call_the_builders,
        "turn-scoped prod-tiles-call-the-builders override restores caller flag after turn"
    );
}
