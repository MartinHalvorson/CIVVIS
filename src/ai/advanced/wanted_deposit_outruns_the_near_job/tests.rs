use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::reasoning::Journal;

const STRATEGY: GrandStrategy = GrandStrategy::Conquest;
const TAG: &str = "wanted-deposit-outruns-the-near-job";

/// `builder-prices-travel-in-turns` on, and this gene as asked.
fn controller(target: VictoryTarget, on: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    ai.enable_builder_prices_travel_in_turns();
    if on {
        ai.enable_wanted_deposit_outruns_the_near_job();
    }
    ai
}

/// The best value a tile's work is worth, before any travel price.
fn best_value(ai: &AdvancedAi, g: &Game, pos: Pos) -> Option<f64> {
    let shortfall = g.map.tiles[&pos].owner_city.map_or(0.0, |city| {
        ai.city_production_foundation_shortfall(g, 0, city)
    });
    ai.worthwhile_improvements(g, 0, pos, STRATEGY)
        .into_iter()
        .map(|improvement| {
            ai.production_foundation_improvement_value(g, 0, pos, &improvement, STRATEGY, shortfall)
        })
        .max_by(f64::total_cmp)
}

/// Two cities six hexes apart on flat grassland, an unmined Iron beside the
/// second, and a Builder with charges to spare at `from`. Iron Working is
/// researched, so the Swordsman wants the Iron the empire draws none of.
/// `here` (beside the first city) carries a non-strategic job in the window
/// the gene is for: the Iron beats it at `0.7` a hex but not per
/// Builder-turn. The values come from the scorer itself.
fn board(from: Pos) -> (Game, u32, Pos, Pos) {
    let mut g = Game::new_full(2, 24, 16, 91_515, 150, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.river_edges = [false; 6];
        tile.resource = None;
        tile.improvement = None;
    }
    g.current = 0;
    for site in [(5, 5), (11, 5)] {
        let founder = g.spawn_test_unit("settler", 0, site);
        g.apply(0, &Action::FoundCity { unit: founder }).unwrap();
    }
    for city in g.player_city_ids(0) {
        g.cities.get_mut(&city).unwrap().pop = 2;
    }
    for tech in [
        "mining",
        "bronze_working",
        "iron_working",
        "animal_husbandry",
        "irrigation",
        "pottery",
    ] {
        g.players[0].techs.insert(Name::new(tech));
    }
    let here = (5, 4);
    let far = (12, 5);
    assert!(g
        .player_city_ids(0)
        .iter()
        .any(|city| g.cities[city].owned_tiles.contains(&far)));
    g.map.tiles.get_mut(&far).unwrap().resource = Some(crate::name!("iron"));
    let builder = g.spawn_test_unit("builder", 0, from);

    let ai = controller(VictoryTarget::Domination, false);
    let travel = ai.builder_travel(&g, builder);
    assert!(travel.priced_in_turns());
    let distant = g.wdist(here, far);
    let resources: Vec<Name> = g
        .rules
        .resources
        .iter()
        .filter(|(_, spec)| spec.class != "strategic")
        .map(|(name, _)| *name)
        .collect();
    let mut chosen: Option<(f64, Name, bool)> = None;
    for resource in resources {
        for hills in [false, true] {
            let tile = g.map.tiles.get_mut(&here).unwrap();
            tile.resource = Some(resource);
            tile.hills = hills;
            let (Some(local), Some(remote)) = (best_value(&ai, &g, here), best_value(&ai, &g, far))
            else {
                continue;
            };
            let untreated_gap = BuilderTravel::LEGACY.score(remote, distant) - local;
            let treated_gap = local - travel.score(remote, distant);
            let margin = untreated_gap.min(treated_gap);
            if margin > 0.0 && chosen.is_none_or(|(best, _, _)| margin > best) {
                chosen = Some((margin, resource, hills));
            }
        }
    }
    let (_, resource, hills) = chosen.expect("some job beside the first city falls in the window");
    let tile = g.map.tiles.get_mut(&here).unwrap();
    tile.resource = Some(resource);
    tile.hills = hills;
    (g, builder, here, far)
}

#[test]
fn the_gene_ships_off_and_is_registered() {
    opt_in_off_in_both_controllers(TAG, |ai| ai.wanted_deposit_outruns_the_near_job);
}

#[test]
fn the_army_wants_the_iron_the_empire_draws_none_of() {
    let (g, _, _, _) = board((5, 5));
    let wanted = controller(VictoryTarget::Domination, true).builder_wanted_deposits(&g, 0);
    assert!(wanted.contains(&crate::name!("iron")), "{wanted:?}");
    assert!(controller(VictoryTarget::Domination, false)
        .builder_wanted_deposits(&g, 0)
        .is_empty());
}

#[test]
fn the_sweep_walks_to_the_wanted_iron_over_its_own_citys_work() {
    // The Builder stands in the first city's centre, where there is no work.
    let (g, builder, here, far) = board((5, 5));
    let mut off = controller(VictoryTarget::Domination, false);
    let mut board = g.clone();
    assert!(off.advanced_builder_step(&mut board, 0, builder, STRATEGY));
    assert_eq!(off.builder_targets.get(&builder), Some(&here));

    let mut on = controller(VictoryTarget::Domination, true);
    // A fresh controller's journal records nothing until one is attached.
    let journal = Journal::recording();
    on.attach_journal(journal.handle());
    let mut board = g.clone();
    assert!(on.advanced_builder_step(&mut board, 0, builder, STRATEGY));
    assert_eq!(on.builder_targets.get(&builder), Some(&far));
    assert!(journal
        .since(0)
        .thoughts
        .iter()
        .any(|thought| thought.detail.contains(TAG)));
}

#[test]
fn the_ranked_jobs_put_the_wanted_iron_first() {
    let (g, builder, here, far) = board((5, 5));
    let reserved = FastSet::default();
    let off = controller(VictoryTarget::Domination, false)
        .builder_jobs_ranked(&g, 0, builder, STRATEGY, &reserved);
    let on = controller(VictoryTarget::Domination, true)
        .builder_jobs_ranked(&g, 0, builder, STRATEGY, &reserved);
    assert_eq!(off.first(), Some(&here));
    assert_eq!(on.first(), Some(&far));
}

#[test]
fn a_science_seat_at_peace_keeps_the_per_turn_price_and_a_war_lifts_it() {
    let (mut g, builder, here, far) = board((5, 5));
    let reserved = FastSet::default();
    let science = controller(VictoryTarget::Science, true);
    assert!(science.builder_wanted_deposits(&g, 0).is_empty());
    assert_eq!(
        science
            .builder_jobs_ranked(&g, 0, builder, STRATEGY, &reserved)
            .first(),
        Some(&here)
    );
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.at_war.insert((0, 1));
    assert!(g.at_war_with_a_major(0));
    assert_eq!(
        science
            .builder_jobs_ranked(&g, 0, builder, STRATEGY, &reserved)
            .first(),
        Some(&far)
    );
}

#[test]
fn without_the_unit_that_needs_it_the_deposit_is_not_wanted() {
    let (mut g, builder, here, _) = board((5, 5));
    g.players[0].techs.remove(&crate::name!("iron_working"));
    let on = controller(VictoryTarget::Domination, true);
    assert!(on.builder_wanted_deposits(&g, 0).is_empty());
    assert_eq!(
        on.builder_jobs_ranked(&g, 0, builder, STRATEGY, &FastSet::default())
            .first(),
        Some(&here)
    );
}

#[test]
fn the_score_never_ranks_a_deposit_lower_and_leaves_other_work_alone() {
    let (g, _, here, far) = board((5, 5));
    let wanted = |resource: &Name| *resource == crate::name!("iron");
    let two = BuilderTravel::in_turns(2.0);
    for distance in 0..12 {
        let deposit = AdvancedAi::builder_job_score(&g, far, "mine", two, wanted, 40.0, distance);
        assert!(deposit >= two.score(40.0, distance), "at {distance}");
        assert!(
            deposit >= BuilderTravel::LEGACY.score(40.0, distance),
            "at {distance}"
        );
    }
    // Work on a tile without a wanted deposit, or work that does not open
    // the deposit, keeps the per-turn price.
    for improvement in ["farm", "mine"] {
        assert_eq!(
            AdvancedAi::builder_job_score(&g, here, improvement, two, wanted, 40.0, 7),
            two.score(40.0, 7)
        );
    }
    assert_eq!(
        AdvancedAi::builder_job_score(&g, far, "farm", two, wanted, 40.0, 7),
        two.score(40.0, 7)
    );
    // The untreated price is untouched.
    assert_eq!(
        AdvancedAi::builder_job_score(&g, far, "mine", BuilderTravel::LEGACY, wanted, 40.0, 7),
        BuilderTravel::LEGACY.score(40.0, 7)
    );
}

#[test]
fn a_search_checks_income_only_when_a_job_can_open_a_deposit() {
    let (g, _, _, far) = board((5, 5));
    let empty = g
        .map
        .tiles
        .values()
        .find(|t| t.resource.is_none())
        .unwrap()
        .pos;
    let calls = std::cell::Cell::new(0);
    let deposits = std::cell::LazyCell::new(|| {
        calls.set(calls.get() + 1);
        [crate::name!("iron")].into_iter().collect::<BTreeSet<_>>()
    });
    let two = BuilderTravel::in_turns(2.0);
    let score = |pos, work, travel| {
        AdvancedAi::builder_job_score(
            &g,
            pos,
            work,
            travel,
            |resource| deposits.contains(resource),
            40.0,
            7,
        )
    };
    let plain = two.score(40.0, 7);
    let untreated = BuilderTravel::LEGACY.score(40.0, 7);
    assert!(untreated > plain);
    assert_eq!(score(empty, "mine", two), plain);
    assert_eq!(score(far, "farm", two), plain);
    assert_eq!(score(far, "mine", BuilderTravel::LEGACY), untreated);
    assert_eq!(score(far, "mine", BuilderTravel::in_turns(8.0)), 40.0);
    assert_eq!(calls.get(), 0);
    assert_eq!(score(far, "mine", two), untreated);
    assert_eq!(score(far, "mine", two), untreated);
    assert_eq!(calls.get(), 1);
}

#[test]
fn ordinary_resources_skip_the_survey_but_a_reclassified_fuel_still_counts() {
    let (mut g, _, _, far) = board((5, 5));
    let two = BuilderTravel::in_turns(2.0);
    g.map.tiles.get_mut(&far).unwrap().resource = Some(crate::name!("wheat"));
    assert!(g.rules.improvements["farm"]
        .resources
        .contains(&crate::name!("wheat")));
    let farm = AdvancedAi::builder_job_score(
        &g,
        far,
        "farm",
        two,
        |_| panic!("Wheat cannot need strategic income"),
        40.0,
        7,
    );
    assert_eq!(farm, two.score(40.0, 7));

    let oil = g.edit_rules().resources.get_mut("oil").unwrap();
    oil.class = "bonus".to_string();
    oil.tech = Some(crate::name!("mining"));
    g.map.tiles.get_mut(&far).unwrap().resource = Some(crate::name!("oil"));
    let science = controller(VictoryTarget::Science, true);
    let wanted = science.builder_wanted_deposits(&g, 0);
    assert!(wanted.contains(&crate::name!("oil")));
    let well =
        AdvancedAi::builder_job_score(&g, far, "oil_well", two, |r| wanted.contains(r), 40.0, 7);
    assert_eq!(well, BuilderTravel::LEGACY.score(40.0, 7));
}

#[test]
fn peaceful_science_seat_walks_to_oil_and_uranium_power_fuels() {
    let (mut g, builder, here, far) = board((5, 5));
    let reserved = FastSet::default();
    let science = controller(VictoryTarget::Science, true);

    // Oil revealed at Refining is wanted even at peace and without Oil military
    // unit techs (e.g. before Steel/Combustion).
    g.players[0].techs.insert(crate::name!("refining"));
    g.map.tiles.get_mut(&far).unwrap().terrain = crate::name!("desert");
    g.map.tiles.get_mut(&far).unwrap().resource = Some(crate::name!("oil"));
    let wanted = science.builder_wanted_deposits(&g, 0);
    assert!(wanted.contains(&crate::name!("oil")), "{wanted:?}");
    assert!(
        !wanted.contains(&crate::name!("iron")),
        "peaceful Science seat still skips military-only Iron"
    );
    assert_eq!(
        science
            .builder_jobs_ranked(&g, 0, builder, GrandStrategy::Science, &reserved)
            .first(),
        Some(&far),
        "Builder walks to unopened Oil deposit over nearer ordinary tile"
    );

    // Uranium revealed at Combined Arms is likewise wanted for Nuclear Power.
    g.players[0].techs.insert(crate::name!("combined_arms"));
    g.map.tiles.get_mut(&far).unwrap().terrain = crate::name!("grassland");
    g.map.tiles.get_mut(&far).unwrap().resource = Some(crate::name!("uranium"));
    let wanted = science.builder_wanted_deposits(&g, 0);
    assert!(wanted.contains(&crate::name!("uranium")), "{wanted:?}");
    assert_eq!(
        science
            .builder_jobs_ranked(&g, 0, builder, GrandStrategy::Science, &reserved)
            .first(),
        Some(&far),
        "Builder walks to unopened Uranium deposit over nearer ordinary tile"
    );
    let _ = here;
}
