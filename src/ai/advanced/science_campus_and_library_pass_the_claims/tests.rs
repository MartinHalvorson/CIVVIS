use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::industrial_zones::tests::producer_empire;
use crate::rules::Yields;
use crate::setup::GameSpeed;
use std::sync::Arc;

const TAG: &str = "campus-and-library-before-the-claims:";

fn unit(name: &str) -> Item {
    Item::Unit {
        unit: Name::new(name),
    }
}

fn granary() -> Item {
    Item::Building {
        building: crate::name!("granary"),
    }
}

fn library() -> Item {
    Item::Building {
        building: crate::name!("library"),
    }
}

fn head(g: &Game, cid: u32) -> Option<Item> {
    g.cities[&cid].queue.first().cloned()
}

fn calm_plan(g: &Game) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 9,
        assessed_turn: g.turn,
        rush: false,
    }
}

fn quote(g: &mut Game, cid: u32, item: &Item, turns: f64, cost: f64) {
    Arc::make_mut(&mut g.host_buildable)
        .entry(cid)
        .or_default()
        .insert(
            Game::production_block_key(item),
            crate::game::HostMenuEntry {
                cost: Some(cost),
                turns: Some(turns),
            },
        );
}

fn journalled(
    ai: &mut AdvancedAi,
    g: &mut Game,
    claim: impl FnOnce(&AdvancedAi, &mut Game),
) -> Vec<String> {
    let journal = crate::reasoning::Journal::recording();
    journal.begin_turn(g.turn, 0);
    ai.attach_journal(journal.handle());
    claim(ai, g);
    journal
        .since(0)
        .thoughts
        .into_iter()
        .map(|thought| thought.detail)
        .collect()
}

/// A model of a live Science seat at Online t45, not a native replay: three
/// cities on grassland hills, the capital (5 citizens, 11 Production)
/// building a Granary with 5 paid and a five-turn first Campus quoted there.
/// The seat is armed the way the live Science lists arm it
/// (`campus-claims-the-free-slot-2` and `campus-and-library-before-the-claims`
/// on) and this gene ON; `near-done-work-finishes` is off.
fn science_board() -> (Game, AdvancedAi, u32, StrategicPlan, Item) {
    let mut g = Game::new_full(2, 36, 20, 95_345, 250, 0, false);
    g.players[0].civ = "Rome".into(); // An ordinary Campus, on either claim.
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = true;
        tile.feature = None;
        tile.resource = None;
    }
    for tech in ["pottery", "writing", "mining", "masonry", "bronze_working"] {
        g.players[0].techs.insert(Name::new(tech));
    }
    let ids: Vec<_> = [(5, 5), (15, 5), (25, 5)]
        .into_iter()
        .map(|pos| g.found_city_for(0, pos, None))
        .collect();
    g.game_speed = GameSpeed::Online;
    g.turn = 45;
    for &id in &ids {
        let city = g.cities.get_mut(&id).unwrap();
        city.pop = 1;
        city.production = 0.0;
        city.queue = vec![Item::Building {
            building: crate::name!("walls"),
        }];
        let production = g.city_yields(id).production;
        Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            id,
            Yields {
                production: 11.0 - production,
                ..Default::default()
            },
        );
    }
    let cid = ids[0];
    let capital = g.cities.get_mut(&cid).unwrap();
    capital.pop = 5;
    capital.queue = vec![granary()];
    capital.production = 5.0;
    let campus = BasicAi::first_campus_item(&g, 0, cid).unwrap();
    quote(&mut g, cid, &campus, 5.0, 56.0);
    quote(&mut g, cid, &granary(), 6.0, 65.0);
    assert!(g.victory_conditions.science, "fixture: Science victory on");
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    // The single-city claim still passes an economic hold. Exercise the
    // all-cities version separately on the same board below.
    ai.enable_campus_claims_the_free_slot();
    ai.enable_campus_and_library_before_the_claims();
    ai.disable_near_done_work_finishes();
    ai.enable_science_campus_and_library_pass_the_claims();
    assert_eq!(ai.active_victory_target(&g), Some(VictoryTarget::Science));
    let plan = calm_plan(&g);
    assert!(ai
        .free_slot_campus_item(&g, 0, cid, &plan)
        .is_some_and(|(item, turns)| item == campus && turns == 5.0));
    (g, ai, cid, plan, campus)
}

/// `producer_empire`'s six Online cities, each with a standing Campus and no
/// Library, every city making 10 Production and building a Commercial Hub
/// with 2 paid. A Science seat armed as in [`science_board`].
fn science_library_board() -> (Game, Vec<u32>, AdvancedAi, StrategicPlan) {
    let (mut g, ranked) = producer_empire("SCIENCECAMPUSLIBRARY", 94_131, 1);
    for cid in &ranked {
        let hub = BasicAi::civ_district(&g, 0, "commercial_hub");
        let center = g.cities[cid].pos;
        let site = g.cities[cid]
            .owned_tiles
            .iter()
            .copied()
            .filter(|pos| *pos != center && g.map.tiles[pos].district.is_none())
            .min()
            .expect("a free tile");
        let city = g.cities.get_mut(cid).unwrap();
        city.buildings.retain(|building| *building != "library");
        city.queue = vec![Item::District {
            district: hub,
            pos: site,
        }];
        city.production = 2.0;
        let adjustment = Arc::make_mut(&mut g.observed_city_yield_adjustments)
            .remove(cid)
            .unwrap_or_default();
        let base = g.city_yields(*cid).production;
        Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            *cid,
            Yields {
                production: 10.0 - base,
                ..adjustment
            },
        );
        assert_eq!(BasicAi::campus_building_item(&g, 0, *cid), Some(library()));
    }
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_campus_building_claims_the_queue();
    ai.enable_campus_and_library_before_the_claims();
    ai.disable_near_done_work_finishes();
    ai.enable_science_campus_and_library_pass_the_claims();
    let plan = calm_plan(&g);
    (g, ranked, ai, plan)
}

fn hub_head(g: &Game, cid: u32) -> bool {
    matches!(head(g, cid), Some(Item::District { district, .. })
        if g.district_family(district) == "commercial_hub")
}

#[test]
fn ships_off() {
    opt_in_off_in_both_controllers("science-campus-and-library-pass-the-claims", |ai| {
        ai.science_campus_and_library_pass_the_claims
    });
}

#[test]
fn a_science_seats_first_campus_passes_the_granary_only_with_the_gene() {
    let (g, mut ai, cid, plan, campus) = science_board();

    // Control with only the Domination override.
    let mut off = ai.clone();
    off.disable_science_campus_and_library_pass_the_claims();
    let mut control = g.clone();
    off.claim_free_slot_campus(&mut control, 0, &plan);
    assert_eq!(
        head(&control, cid),
        Some(granary()),
        "off: the Granary keeps the queue"
    );
    assert!(!off.campus_and_library_holds(&control, 0, cid, &plan, &campus));

    let mut on = g.clone();
    let details = journalled(&mut ai, &mut on, |ai, g| {
        ai.claim_free_slot_campus(g, 0, &plan)
    });
    assert_eq!(head(&on, cid), Some(campus.clone()));
    assert_eq!(
        on.item_invested_production(cid, &granary()),
        5.0,
        "the Granary keeps its 5"
    );
    assert!(
        details.iter().any(|detail| detail.starts_with(TAG)
            && detail.contains("first Campus goes ahead of the Granary")),
        "{details:?}"
    );
    // The Granary and Builder writers then leave it alone.
    assert!(ai.campus_and_library_holds(&on, 0, cid, &plan, &campus));
}

#[test]
fn the_all_cities_claim_keeps_the_granary_and_builder_ahead_of_a_new_campus() {
    let (base, mut ai, cid, plan, campus) = science_board();
    ai.disable_campus_claims_the_free_slot();
    ai.enable_campus_claims_the_free_slot_2();
    for kept in [granary(), unit("builder")] {
        let mut g = base.clone();
        g.cities.get_mut(&cid).unwrap().queue = vec![kept.clone()];
        quote(&mut g, cid, &kept, 6.0, 65.0);
        ai.claim_free_slot_campus(&mut g, 0, &plan);
        assert_eq!(head(&g, cid), Some(kept));
        assert_eq!(BasicAi::first_campus_item(&g, 0, cid), Some(campus.clone()));
    }
}

#[test]
fn a_science_seats_first_campus_passes_a_builder() {
    let (mut g, ai, cid, plan, campus) = science_board();
    let capital = g.cities.get_mut(&cid).unwrap();
    capital.queue = vec![unit("builder")];
    capital.production = 5.0;
    let mut off = ai.clone();
    off.disable_science_campus_and_library_pass_the_claims();
    let mut control = g.clone();
    off.claim_free_slot_campus(&mut control, 0, &plan);
    assert_eq!(head(&control, cid), Some(unit("builder")), "off");
    ai.claim_free_slot_campus(&mut g, 0, &plan);
    assert_eq!(head(&g, cid), Some(campus));
}

#[test]
fn a_science_seat_never_passes_a_soldier() {
    let (g, ai, cid, plan, _) = science_board();
    // At peace with no hostile near, a Domination seat reaches its soldiers
    // too; the Science seat reaches the economy's heads only.
    assert_eq!(
        ai.campus_and_library_reach(&g, 0, cid, &plan),
        Some(ScienceFirstReach::Economy)
    );
    let mut domination = ai.clone();
    domination.victory_target = Some(VictoryTarget::Domination);
    assert_eq!(
        domination.campus_and_library_reach(&g, 0, cid, &plan),
        Some(ScienceFirstReach::EconomyAndArmy)
    );
    // So the rules' own pass never names a soldier on the Science seat (the
    // free-slot claim's deferral of a routine unit at peace is unchanged).
    let mut board = g.clone();
    board.cities.get_mut(&cid).unwrap().queue = vec![unit("warrior")];
    board.cities.get_mut(&cid).unwrap().production = 5.0;
    assert_eq!(
        ai.first_campus_passes_the_hold(&board, 0, cid, &plan, &unit("warrior")),
        None
    );
    // At war with a major the rear city keeps its soldier on both seats.
    board.at_war.insert((0, 1));
    let campus = BasicAi::first_campus_item(&board, 0, cid).unwrap();
    ai.claim_free_slot_campus(&mut board, 0, &plan);
    assert_ne!(
        head(&board, cid),
        Some(campus),
        "the soldier keeps its queue at war"
    );
    assert_eq!(head(&board, cid), Some(unit("warrior")));
}

#[test]
fn a_threatened_city_walls_and_a_settler_keep_their_queue() {
    let (base, ai, cid, base_plan, _) = science_board();
    for case in ["threat", "recent attack", "walls", "settler"] {
        let mut g = base.clone();
        let mut plan = base_plan.clone();
        let kept = match case {
            "threat" => {
                plan.threatened_city = Some(cid);
                granary()
            }
            "recent attack" => {
                g.cities.get_mut(&cid).unwrap().last_attacked = g.turn - 1;
                granary()
            }
            "walls" => {
                let walls = Item::Building {
                    building: crate::name!("walls"),
                };
                g.cities.get_mut(&cid).unwrap().queue = vec![walls.clone()];
                walls
            }
            "settler" => {
                g.cities.get_mut(&cid).unwrap().queue = vec![AdvancedAi::early_settler_item()];
                AdvancedAi::early_settler_item()
            }
            _ => unreachable!(),
        };
        ai.claim_free_slot_campus(&mut g, 0, &plan);
        assert_eq!(head(&g, cid), Some(kept), "{case}");
    }
}

#[test]
fn another_target_plays_as_before() {
    let (g, ai, cid, plan, _) = science_board();
    // A Culture seat with this gene alone: no reach at all.
    let mut culture = ai.clone();
    culture.disable_campus_and_library_before_the_claims();
    culture.victory_target = Some(VictoryTarget::Culture);
    assert_eq!(culture.campus_and_library_reach(&g, 0, cid, &plan), None);
    // A Domination seat with this gene alone: the Domination gene is off, so
    // nothing passes there either.
    let mut domination = culture.clone();
    domination.victory_target = Some(VictoryTarget::Domination);
    assert_eq!(domination.campus_and_library_reach(&g, 0, cid, &plan), None);
    let mut board = g.clone();
    domination.claim_free_slot_campus(&mut board, 0, &plan);
    assert_eq!(head(&board, cid), Some(granary()));
}

#[test]
fn every_library_of_a_science_seat_passes_the_hub_only_with_the_gene() {
    let (g, ranked, mut ai, plan) = science_library_board();
    let mut off = ai.clone();
    off.disable_science_campus_and_library_pass_the_claims();
    let mut control = g.clone();
    off.claim_campus_building(&mut control, 0, &plan);
    assert!(
        ranked.iter().all(|cid| hub_head(&control, *cid)),
        "off: the Hub with progress keeps every queue"
    );
    let mut on = g.clone();
    let details = journalled(&mut ai, &mut on, |ai, g| {
        ai.claim_campus_building(g, 0, &plan)
    });
    for cid in &ranked {
        assert_eq!(
            head(&on, *cid),
            Some(library()),
            "every city's Library, one turn"
        );
        assert!(ai.campus_and_library_holds(&on, 0, *cid, &plan, &library()));
    }
    assert_eq!(
        details
            .iter()
            .filter(|detail| detail.starts_with(TAG)
                && detail.contains("Library goes ahead of the Commercial Hub"))
            .count(),
        ranked.len(),
        "{details:?}"
    );
}
