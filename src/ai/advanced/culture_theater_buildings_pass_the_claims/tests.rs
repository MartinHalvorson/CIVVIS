//! `culture-theater-buildings-pass-the-claims`: unit tests.
use super::*;
use crate::rules::Yields;
use std::sync::Arc;

const TAG: &str = "culture-theater-buildings-pass-the-claims:";

fn building(name: &str) -> Item {
    Item::Building {
        building: Name::new(name),
    }
}

fn head(g: &Game, cid: u32) -> Option<Item> {
    g.cities[&cid].queue.first().cloned()
}

fn plan(g: &Game) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: g.turn,
    }
}

/// Set `cid`'s Production to `production` a turn.
fn set_production(g: &mut Game, cid: u32, production: f64) {
    Arc::make_mut(&mut g.observed_city_yield_adjustments).remove(&cid);
    let base = g.city_yields(cid).production;
    Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cid,
        Yields {
            production: production - base,
            ..Default::default()
        },
    );
}

/// One city with a Theater Square (and its Amphitheater when `amphitheater`),
/// Drama and Poetry and Humanism known, making `production` a turn, with a
/// Campus district at the head of its queue and Gold in the bank.
fn board(amphitheater: bool, production: f64) -> (Game, u32, Item) {
    board_with_majors(amphitheater, production, 1, 44, 26)
}

fn board_with_majors(
    amphitheater: bool,
    production: f64,
    majors: usize,
    w: i32,
    h: i32,
) -> (Game, u32, Item) {
    let mut g = Game::new_full(
        majors,
        w,
        h,
        crate::rng::fixture_seed("CULTURETHEATERBUILDINGS", 1),
        250,
        0,
        false,
    );
    g.players[0].civ = "Gran Colombia".to_string();
    g.players[0].gold = 1_000.0;
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let cid = g.player_city_ids(0)[0];
    crate::game::install_test_district(&mut g, cid, "theater_square");
    for civic in ["code_of_laws", "drama_poetry", "humanism"] {
        g.players[0].civics.insert(Name::new(civic));
    }
    if amphitheater {
        g.cities
            .get_mut(&cid)
            .unwrap()
            .buildings
            .push(crate::name!("amphitheater"));
    }
    let pos = g.cities[&cid].pos;
    let campus = Item::District {
        district: crate::name!("campus"),
        pos,
    };
    g.cities.get_mut(&cid).unwrap().queue = vec![campus.clone()];
    set_production(&mut g, cid, production);
    (g, cid, campus)
}

fn host_quote(g: &mut Game, cid: u32, item: &Item, turns: f64) {
    Arc::make_mut(&mut g.host_buildable)
        .entry(cid)
        .or_default()
        .insert(
            Game::production_block_key(item),
            crate::game::HostMenuEntry {
                cost: Some(75.0),
                turns: Some(turns),
            },
        );
}

fn france_queues() -> (Game, u32, u32, Item, Item) {
    let (mut g, cid, _) = board_with_majors(false, 20.0, 6, 74, 46);
    let mut sites: Vec<_> = g.map.tiles.keys().copied().collect();
    let home = g.cities[&cid].pos;
    sites.retain(|p| (4..9).contains(&g.wdist(home, *p)));
    let other = sites
        .into_iter()
        .find_map(|p| {
            let settler = g.spawn_unit("settler", 0, p);
            if g.apply(0, &Action::FoundCity { unit: settler }).is_ok() {
                g.player_city_ids(0).into_iter().find(|id| *id != cid)
            } else {
                g.remove_unit(settler);
                None
            }
        })
        .expect("a second city is available");
    g.turn = 98;
    g.difficulty = "deity".to_string();
    g.game_speed = crate::setup::GameSpeed::Online;
    g.map_script = crate::setup::MapScript::Continents;
    g.victory_conditions.culture = true;
    let mut sites = Vec::new();
    for (city, turns, saved) in [(cid, 7.0, 19.0), (other, 3.0, 57.0)] {
        let center = g.cities[&city].pos;
        Arc::make_mut(&mut g.host_observed).insert(center);
        let pos = g.cities[&city]
            .owned_tiles
            .iter()
            .copied()
            .find(|p| *p != center && g.map.get(*p).is_some_and(|tile| tile.district.is_none()))
            .unwrap();
        let site = Item::District {
            district: crate::name!("holy_site"),
            pos,
        };
        let state = g.cities.get_mut(&city).unwrap();
        state.queue = vec![site.clone()];
        state.production = saved;
        Arc::make_mut(&mut g.host_saved_work)
            .entry(city)
            .or_default()
            .insert(Game::item_progress_key(&site), saved);
        host_quote(&mut g, city, &site, turns);
        sites.push(site);
    }
    host_quote(&mut g, cid, &building("amphitheater"), 3.0);
    (g, cid, other, sites.remove(0), sites.remove(0))
}

fn seat(target: VictoryTarget, gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    if gene {
        ai.enable_culture_theater_buildings_pass_the_claims();
    }
    ai
}

/// Run the claim with a recording journal and return its thoughts' details.
fn claim(ai: &mut AdvancedAi, g: &mut Game) -> Vec<String> {
    let journal = crate::reasoning::Journal::recording();
    journal.begin_turn(g.turn, 0);
    ai.attach_journal(journal.handle());
    let plan = plan(g);
    ai.claim_culture_theater_buildings(g, 0, &plan);
    journal
        .since(0)
        .thoughts
        .into_iter()
        .map(|thought| thought.detail)
        .collect()
}

#[test]
fn it_is_an_opt_in_off_by_default() {
    assert!(
        !AdvancedAi::targeting(VictoryTarget::Culture).culture_theater_buildings_pass_the_claims
    );
}

#[test]
fn the_museum_goes_ahead_of_a_campus() {
    let (mut g, cid, _) = board(true, 20.0);
    let museum = building("archaeological_museum");
    assert!(g.can_produce(0, cid, &museum));
    let mut ai = seat(VictoryTarget::Culture, true);
    assert_eq!(
        ai.culture_theater_building_next(&g, 0, cid),
        Some(museum.clone())
    );
    let lines = claim(&mut ai, &mut g);
    assert_eq!(head(&g, cid), Some(museum));
    assert!(lines.iter().any(|line| line.starts_with(TAG)), "{lines:?}");
    assert!(
        lines.iter().any(|line| line.contains("the Campus")),
        "{lines:?}"
    );
}

#[test]
fn the_amphitheater_comes_before_the_museum() {
    let (mut g, cid, _) = board(false, 20.0);
    let mut ai = seat(VictoryTarget::Culture, true);
    claim(&mut ai, &mut g);
    assert_eq!(head(&g, cid), Some(building("amphitheater")));
}

#[test]
fn a_builder_keeps_its_queue() {
    let (mut g, cid, _) = board(true, 20.0);
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    g.cities.get_mut(&cid).unwrap().queue = vec![builder.clone()];
    let mut ai = seat(VictoryTarget::Culture, true);
    let lines = claim(&mut ai, &mut g);
    assert_eq!(head(&g, cid), Some(builder));
    assert!(lines.is_empty(), "{lines:?}");
}

#[test]
fn short_amphitheater_passes_the_second_site_without_delaying_the_first() {
    let (mut g, cid, other, waiting, finishing) = france_queues();
    let mut ai = seat(VictoryTarget::Culture, true);
    let lines = claim(&mut ai, &mut g);
    assert_eq!(head(&g, cid), Some(building("amphitheater")));
    assert_eq!(head(&g, other), Some(finishing));
    assert_eq!(g.item_invested_production(cid, &waiting), 19.0);
    assert!(lines
        .iter()
        .any(|line| line.contains("the extra Holy Site")));
}

#[test]
fn a_standing_site_is_enough_but_a_pillaged_one_is_not() {
    let (mut g, cid, other, site, _) = france_queues();
    g.cities.get_mut(&other).unwrap().queue.clear();
    let position = crate::game::install_test_district(&mut g, other, "holy_site");
    let mut ai = seat(VictoryTarget::Culture, true);
    let mut pillaged = g.clone();
    pillaged.map.tiles.get_mut(&position).unwrap().pillaged = true;
    claim(&mut ai, &mut pillaged);
    assert_eq!(head(&pillaged, cid), Some(site));
    claim(&mut ai, &mut g);
    assert_eq!(head(&g, cid), Some(building("amphitheater")));
}

#[test]
fn the_extra_site_exception_keeps_urgent_work_and_requires_an_observed_faith_anchor() {
    let (g, cid, other, site, finishing) = france_queues();
    let amphitheater = building("amphitheater");
    for control in [
        "unpaid",
        "slow-anchor",
        "slow-amph",
        "site-first",
        "near-done",
        "after-conservation",
        "threatened",
        "missing-host-quote",
    ] {
        let mut g = g.clone();
        let mut ai = seat(VictoryTarget::Culture, true);
        match control {
            "unpaid" => {
                Arc::make_mut(&mut g.host_saved_work).remove(&other);
            }
            "slow-anchor" => host_quote(&mut g, other, &finishing, 4.0),
            "slow-amph" => host_quote(&mut g, cid, &amphitheater, 5.0),
            "site-first" => host_quote(&mut g, cid, &site, 3.0),
            "near-done" => {
                host_quote(&mut g, cid, &amphitheater, 1.0);
                host_quote(&mut g, cid, &site, 2.0);
            }
            "after-conservation" => {
                g.players[0].civics.insert(crate::name!("conservation"));
            }
            "threatened" => g.cities.get_mut(&cid).unwrap().hp -= 1,
            "missing-host-quote" => {
                let key = Game::production_block_key(&amphitheater);
                Arc::make_mut(&mut g.host_buildable)
                    .get_mut(&cid)
                    .unwrap()
                    .remove(&key);
            }
            _ => unreachable!(),
        }
        claim(&mut ai, &mut g);
        assert_eq!(head(&g, cid), Some(site.clone()), "{control}");
        assert_eq!(head(&g, other), Some(finishing.clone()), "{control}");
    }
    let mut disabled = g.clone();
    claim(&mut seat(VictoryTarget::Culture, false), &mut disabled);
    assert_eq!(head(&disabled, cid), Some(site));
}

#[test]
fn a_slow_museum_off_or_another_lane_moves_nothing() {
    let (mut g, cid, campus) = board(true, 1.0);
    let mut ai = seat(VictoryTarget::Culture, true);
    claim(&mut ai, &mut g);
    assert_eq!(head(&g, cid), Some(campus.clone()), "a slow Museum waits");

    let (mut g, cid, campus) = board(true, 20.0);
    let mut ai = seat(VictoryTarget::Culture, false);
    claim(&mut ai, &mut g);
    assert_eq!(head(&g, cid), Some(campus), "off is inert");

    let (mut g, cid, campus) = board(true, 20.0);
    let mut ai = seat(VictoryTarget::Science, true);
    claim(&mut ai, &mut g);
    assert_eq!(
        head(&g, cid),
        Some(campus),
        "a Science seat keeps its Campus"
    );

    let (mut g, cid, campus) = board(true, 20.0);
    let mut ai = seat(VictoryTarget::Culture, true);
    ai.lane_lost = true;
    claim(&mut ai, &mut g);
    assert_eq!(
        head(&g, cid),
        Some(campus),
        "a released lane keeps its Campus"
    );
}

#[test]
fn an_amphitheater_can_defend_a_science_seat_before_the_first_war() {
    let (mut g, cid, campus) = board_with_majors(false, 20.0, 4, 48, 26);
    let mut ai = seat(VictoryTarget::Science, true);
    ai.enable_adaptive_early_victory();
    g.human_seats.insert(1);
    g.turn = 90;
    g.record_contact(0, 1);
    let stats = Arc::make_mut(&mut g.observed_public_empire_stats);
    stats.entry(0).or_default().domestic_tourists = Some(40);
    let rival = stats.entry(1).or_default();
    rival.domestic_tourists = Some(80);
    rival.foreign_tourists = Some(5);
    g.board_written();
    let mut strategy = plan(&g);
    strategy.strategy = GrandStrategy::Science;
    strategy.threatened_city = Some(cid);
    ai.claim_culture_theater_buildings(&mut g, 0, &strategy);
    assert_eq!(head(&g, cid), Some(campus));
    strategy.threatened_city = None;
    ai.claim_culture_theater_buildings(&mut g, 0, &strategy);
    assert_eq!(head(&g, cid), Some(building("amphitheater")));
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Science));
}
