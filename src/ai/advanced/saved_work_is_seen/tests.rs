use super::super::tests::{strategic_wonder_fixture, wonder_plan};
use super::*;

/// A Science seat whose one city sits idle with no bank of its own, and a
/// host reading of saved work on a Warrior one Production short.
fn idle_city_with_host_saved_warrior() -> (Game, u32, Item, f64) {
    let (mut g, city) = strategic_wonder_fixture(6_404, "great_library");
    let warrior = Item::Unit {
        unit: crate::name!("warrior"),
    };
    let saved = g.item_cost_for_city(0, city, &warrior) - 1.0;
    let c = g.cities.get_mut(&city).unwrap();
    c.queue.clear();
    c.production = 0.0;
    c.production_progress.clear();
    let mut rows = BTreeMap::new();
    rows.insert("unit:warrior".to_string(), saved);
    let mut host = BTreeMap::new();
    host.insert(city, rows);
    g.replace_host_saved_work(host);
    (g, city, warrior, saved)
}

fn science_ai(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.base.book_pos = 4;
    if gene {
        ai.enable_saved_work_is_seen();
    }
    ai
}

#[test]
fn off_the_host_reading_never_reaches_the_bank() {
    let (mut g, city, warrior, _) = idle_city_with_host_saved_warrior();
    science_ai(false).see_host_saved_work(&mut g, 0);
    assert_eq!(g.item_invested_production(city, &warrior), 0.0);
}

#[test]
fn on_the_host_reading_enters_the_bank_and_the_resume_path_finishes_it() {
    let (mut g, city, warrior, saved) = idle_city_with_host_saved_warrior();
    let ai = science_ai(true);
    ai.see_host_saved_work(&mut g, 0);
    assert_eq!(g.item_invested_production(city, &warrior), saved);
    let plan = wonder_plan(GrandStrategy::Science, g.turn);
    let counts = ai.counts(&g, 0);
    assert!(ai.resume_city_production(&mut g, 0, city, &plan, &counts));
    assert_eq!(g.cities[&city].queue.first(), Some(&warrior));
    assert_eq!(g.cities[&city].production, saved);
}

#[test]
fn the_queue_head_and_a_rival_city_are_not_banked() {
    let (mut g, city, warrior, saved) = idle_city_with_host_saved_warrior();
    g.apply(
        0,
        &Action::Produce {
            city,
            item: warrior.clone(),
        },
    )
    .unwrap();
    science_ai(true).see_host_saved_work(&mut g, 0);
    assert!(!g.cities[&city]
        .production_progress
        .contains_key("unit:warrior"));
    // The same reading seen from another seat's turn touches nothing.
    let (mut other, city2, warrior2, _) = idle_city_with_host_saved_warrior();
    science_ai(true).see_host_saved_work(&mut other, 1);
    assert_eq!(other.item_invested_production(city2, &warrior2), 0.0);
    let _ = saved;
}

#[test]
fn the_complete_turn_resumes_the_host_saved_work() {
    let (g, city, warrior, saved) = idle_city_with_host_saved_warrior();
    let plan = wonder_plan(GrandStrategy::Science, g.turn);
    let mut board = g.clone();
    let mut ai = science_ai(true);
    ai.plan = Some(plan.clone());
    ai.plan_observed_turn(&mut board, 0);
    assert_eq!(board.cities[&city].queue.first(), Some(&warrior));
    assert_eq!(board.cities[&city].production, saved);
    let mut control = g.clone();
    let mut off = science_ai(false);
    off.plan = Some(plan);
    off.plan_observed_turn(&mut control, 0);
    assert_ne!(
        control.cities[&city].production, saved,
        "without the gene the turn cannot see the saved Warrior"
    );
}

/// An idle city whose host holds 295 of 355 parts of a wonder it set aside, the
/// share Hagia Sophia stood at from t105 to the end of
/// `civvis-t11-20261211T192702Z`.
fn idle_city_with_a_paused_wonder() -> (Game, u32, Item, f64) {
    let (mut g, city) = strategic_wonder_fixture(6_404, "great_library");
    let wonder = g
        .producible_items(0, city)
        .into_iter()
        .find(|item| matches!(item, Item::Wonder { wonder, .. } if wonder == "great_library"))
        .expect("the fixture can build it");
    let saved = (g.item_cost_for_city(0, city, &wonder) * 295.0 / 355.0).floor();
    let c = g.cities.get_mut(&city).unwrap();
    c.queue.clear();
    c.production = 0.0;
    c.production_progress.clear();
    g.replace_host_saved_work(BTreeMap::from([(
        city,
        BTreeMap::from([(Game::item_progress_key(&wonder), saved)]),
    )]));
    (g, city, wonder, saved)
}

fn is_wonder(item: Option<&Item>, wanted: &Item) -> bool {
    item.is_some_and(|item| Game::same_item_work(item, wanted))
}

#[test]
fn a_wonder_close_to_done_is_resumed_when_its_city_falls_idle() {
    let (g, city, wonder, saved) = idle_city_with_a_paused_wonder();
    let plan = wonder_plan(GrandStrategy::Science, g.turn);
    for (gene, resumes) in [(true, true), (false, false)] {
        let mut board = g.clone();
        let ai = science_ai(gene);
        ai.see_host_saved_work(&mut board, 0);
        let counts = ai.counts(&board, 0);
        assert_eq!(
            ai.resume_city_production(&mut board, 0, city, &plan, &counts),
            resumes
        );
        let live = &board.cities[&city];
        assert_eq!(is_wonder(live.queue.first(), &wonder), resumes);
        if resumes {
            assert_eq!(live.production, saved, "its paid work comes back with it");
        }
    }
}

#[test]
fn a_city_in_danger_does_not_resume_its_wonder() {
    let (mut g, city, _, _) = idle_city_with_a_paused_wonder();
    let ai = science_ai(true);
    ai.see_host_saved_work(&mut g, 0);
    let counts = ai.counts(&g, 0);
    let mut threatened = wonder_plan(GrandStrategy::Science, g.turn);
    threatened.threatened_city = Some(city);
    assert!(!ai.resume_city_production(&mut g, 0, city, &threatened, &counts));
    let plan = wonder_plan(GrandStrategy::Science, g.turn);
    g.turn += 10;
    g.cities.get_mut(&city).unwrap().last_attacked = g.turn - 1;
    assert!(!ai.resume_city_production(&mut g, 0, city, &plan, &counts));
    assert!(g.cities[&city].queue.is_empty());
}

#[test]
fn a_wonders_work_is_counted_once() {
    let (mut g, city, wonder, saved) = idle_city_with_a_paused_wonder();
    let ai = science_ai(true);
    // Work first keyed at the centre, before a plot named the foundation.
    let centre = g.cities[&city].pos;
    let c = g.cities.get_mut(&city).unwrap();
    c.production_progress.insert(
        format!("wonder:great_library:{},{}", centre.0, centre.1),
        saved - 5.0,
    );
    ai.see_host_saved_work(&mut g, 0);
    assert_eq!(g.item_invested_production(city, &wonder), saved);
    // At the head its work is `City::production`, whatever plot the head names.
    let c = g.cities.get_mut(&city).unwrap();
    c.production_progress.clear();
    c.queue.push(Item::Wonder {
        wonder: crate::name!("great_library"),
        pos: centre,
    });
    c.production = saved;
    ai.see_host_saved_work(&mut g, 0);
    assert_eq!(g.item_invested_production(city, &wonder), saved);
}
