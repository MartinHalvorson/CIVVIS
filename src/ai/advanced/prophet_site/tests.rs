use super::*;
use crate::ai::advanced::{GrandStrategy, VictoryTarget};
use crate::game::HostResearchQuote;
use std::collections::BTreeMap;
use std::sync::Arc;

fn board() -> (Game, u32, StrategicPlan) {
    let mut g = Game::new_full(
        2,
        24,
        16,
        // Both cities must meet the 15-turn deadline on visible yields.
        // At 62_088 the second city relied on still-hidden Uranium.
        crate::rng::fixture_seed("PROPHETSITE", 62_134),
        250,
        0,
        false,
    );
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let cid = g.player_city_ids(0)[0];
    g.players[0].techs.insert(crate::name!("astrology"));
    g.players[0].gold = 175.0;
    let city = g.cities.get_mut(&cid).unwrap();
    city.pop = 5;
    city.queue.clear();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
    };
    (g, cid, plan)
}

/// A second city of ours, on dry passable land five or more tiles out.
fn second_city(g: &mut Game, first: u32) -> u32 {
    let origin = g.cities[&first].pos;
    let pos = g
        .map
        .tiles
        .keys()
        .copied()
        .filter(|pos| {
            let tile = &g.map.tiles[pos];
            let distance = g.wdist(origin, *pos);
            (5..=8).contains(&distance)
                && !g.rules.is_water(tile)
                && g.rules.is_passable(tile)
                && tile.owner_city.is_none()
        })
        .min()
        .unwrap();
    let cid = g.found_city_for(0, pos, None);
    g.cities.get_mut(&cid).unwrap().queue.clear();
    cid
}

fn racer() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_enter_the_prophet_race_2();
    ai.enable_prophet_race_earns_its_points();
    ai
}

fn holy_site_first(g: &Game, cid: u32) -> bool {
    g.cities[&cid]
        .queue
        .first()
        .is_some_and(|item| AdvancedAi::holy_site_item(g, item))
}

/// Live Emperor G348: Revelation earned a Prophet at turn 62 with no Holy
/// Site anywhere, and it stood unused until the Khmer won at 68. A held
/// Prophet now puts the Holy Site in front of the city's Scout, keeps the
/// Scout's progress, and holds it through rescoring; the gene off leaves the
/// queue alone.
#[cfg(any())]
fn a_held_prophet_puts_its_holy_site_first() {
    let (mut g, cid, plan) = board();
    let scout = Item::Unit {
        unit: crate::name!("scout"),
    };
    g.apply(
        0,
        &Action::Produce {
            city: cid,
            item: scout.clone(),
        },
    )
    .unwrap();
    g.cities.get_mut(&cid).unwrap().production = 3.0;
    g.players[0].prophet_pending = true;
    // The host lists the class exhausted once the last Prophet is ours.
    g.players[0].live_great_person_exhausted =
        Some(std::iter::once("prophet".to_string()).collect());
    let mut ai = racer();

    let mut off = g.clone();
    ai.reserve_prophet_site(&mut off, 0, &plan);
    assert_eq!(
        off.cities[&cid].queue.first(),
        Some(&scout),
        "off by default"
    );

    ai.enable_prophet_builds_its_site();
    assert!(
        ai.prophet_site_due(&g, 0).is_some(),
        "a held Prophet asks for its site"
    );
    ai.reserve_prophet_site(&mut g, 0, &plan);
    assert!(
        holy_site_first(&g, cid),
        "queue: {:?}",
        g.cities[&cid].queue
    );
    assert_eq!(
        g.item_invested_production(cid, &scout),
        3.0,
        "the Scout keeps its progress"
    );
    let head = g.cities[&cid].queue.first().cloned().unwrap();
    assert!(
        ai.prophet_site_committed(&g, 0, cid, &head),
        "the governor keeps the site"
    );
    // Idempotent on the next frame.
    ai.reserve_prophet_site(&mut g, 0, &plan);
    assert!(holy_site_first(&g, cid));

    // A founded religion, or a finished Holy Site, needs nothing more.
    let mut founded = g.clone();
    founded.players[0].religion = Some("RELIGION_BUDDHISM".to_string());
    assert!(
        ai.prophet_site_due(&founded, 0).is_none(),
        "the religion is founded"
    );
}

/// The host's exhausted Prophet class closes the race for this seat: no
/// Revelation, no race Shrine, no race Holy Site. A Prophet of ours still
/// pending keeps it open, and the gene off keeps the shipped slot count.
#[cfg(any())]
fn an_exhausted_prophet_class_closes_the_race() {
    let (mut g, cid, plan) = board();
    second_city(&mut g, cid);
    g.players[0].live_great_person_exhausted =
        Some(std::iter::once("prophet".to_string()).collect());
    let mut ai = racer();
    assert!(
        ai.prophet_race_open_for(&g, 0),
        "off: the shipped slot count"
    );
    assert!(ai.race_points_wanted(&g, 0));

    ai.enable_prophet_builds_its_site();
    assert!(
        !ai.prophet_race_open_for(&g, 0),
        "the host has no Prophet left"
    );
    assert!(!ai.race_points_wanted(&g, 0));
    assert!(!ai.race_wants_revelation(&g, 0));
    assert!(ai.prophet_site_due(&g, 0).is_none());
    let mut reserved = g.clone();
    ai.reserve_prophet_site(&mut reserved, 0, &plan);
    assert!(
        !holy_site_first(&reserved, cid),
        "no site for a closed race"
    );

    let mut pending = g.clone();
    pending.players[0].prophet_pending = true;
    assert!(
        ai.prophet_race_open_for(&pending, 0),
        "our own Prophet keeps it open"
    );
    assert!(ai.prophet_site_due(&pending, 0).is_some());
}

#[cfg(any())]
fn a_replan_can_see_the_last_offer_disappear_before_the_prophet_arrives() {
    let (mut g, cid, _) = board();
    second_city(&mut g, cid);
    let mut ai = racer();
    ai.enable_prophet_builds_its_site();
    g.players[0].live_great_person_offers = Some(["prophet".to_string()].into());
    ai.observe_prophet_offer(&g, 0);
    g.players[0].live_great_person_offers = Some(Default::default());
    g.players[0].live_great_person_exhausted = Some(["prophet".to_string()].into());
    ai.observe_prophet_offer(&g, 0);
    assert!(ai.religious_opening_viable(&g, 0));
    g.turn += 1;
    ai.observe_prophet_offer(&g, 0);
    assert!(!ai.religious_opening_viable(&g, 0));
    g.players[0].prophet_pending = true;
    assert!(ai.religious_opening_viable(&g, 0));
}

#[cfg(any())]
fn the_opening_and_a_retained_religion_plan_both_read_the_prophet_market() {
    let (mut g, cid, _) = board();
    second_city(&mut g, cid);
    let mut ai = racer();
    g.players[0].live_great_person_exhausted = Some(["prophet".to_string()].into_iter().collect());
    assert!(ai.religious_opening_viable(&g, 0), "off uses slot counts");
    ai.enable_prophet_builds_its_site();
    assert!(!ai.religious_opening_viable(&g, 0));
    assert!(!ai.religious_opening_viable_from(&g, 0, 1));
    ai.religious_production(&mut g, 0);
    assert!(g
        .player_city_ids(0)
        .iter()
        .all(|id| g.cities[id].queue.is_empty()));

    // The last Prophet may be ours. A replan must allow the site as soon
    // as the host shows that Prophet, even on the same turn.
    let mut pending = g.clone();
    pending.players[0].prophet_pending = true;
    assert!(ai.religious_opening_viable(&pending, 0));
    ai.religious_production(&mut pending, 0);
    assert!(pending
        .player_city_ids(0)
        .iter()
        .any(|id| holy_site_first(&pending, *id)));

    for exhausted in [
        None,
        Some(Default::default()),
        Some(["writer".to_string()].into_iter().collect()),
    ] {
        g.players[0].live_great_person_exhausted = exhausted;
        assert!(ai.religious_opening_viable(&g, 0));
    }
}

/// Revelation waits on a Holy Site built or queued; the race that wants its
/// points queues the site first, after which the card is wanted. The gene
/// off slots the card with no site.
#[cfg(any())]
fn revelation_waits_for_its_holy_site_and_the_race_queues_it() {
    let (mut g, cid, plan) = board();
    let second = second_city(&mut g, cid);
    let mut ai = racer();
    assert!(ai.race_wants_revelation(&g, 0), "off: Holy Site or not");

    ai.enable_prophet_builds_its_site();
    assert!(!ai.race_wants_revelation(&g, 0), "no site, no Revelation");
    let why = ai.prophet_site_due(&g, 0).expect("the race wants the site");
    assert!(why.contains("Revelation"), "{why}");
    ai.reserve_prophet_site(&mut g, 0, &plan);
    assert!(
        holy_site_first(&g, cid) || holy_site_first(&g, second),
        "queues: {:?} / {:?}",
        g.cities[&cid].queue,
        g.cities[&second].queue
    );
    assert!(
        ai.race_wants_revelation(&g, 0),
        "a queued site admits Revelation"
    );

    // One city is not yet a race.
    let (single, _, _) = board();
    assert!(ai.prophet_site_due(&single, 0).is_none());
}

/// A city holding a wonder or a paid district, or under threat, keeps its
/// queue; the site goes to another city of ours.
#[cfg(any())]
fn the_site_skips_a_held_or_threatened_city() {
    let (mut g, cid, plan) = board();
    let second = second_city(&mut g, cid);
    g.players[0].prophet_pending = true;
    let mut ai = racer();
    ai.enable_prophet_builds_its_site();

    let mut held = plan.clone();
    held.threatened_city = Some(cid);
    ai.reserve_prophet_site(&mut g, 0, &held);
    assert!(!holy_site_first(&g, cid), "the threatened city defends");
    assert!(
        holy_site_first(&g, second),
        "queue: {:?}",
        g.cities[&second].queue
    );
}

/// The host's own word on two researches: `current` under way, Astrology
/// legal and untouched.
fn host_quotes(g: &mut Game, current: &str) {
    let current = Name::new(current);
    let astrology = crate::name!("astrology");
    let quote = |cost: f64, progress: f64| HostResearchQuote {
        cost: Some(cost),
        progress: Some(progress),
    };
    g.players[0].research = Some(current.to_string());
    g.players[0].research_progress = 5.0;
    g.host_research_quotes = Arc::new(BTreeMap::from([(
        0,
        BTreeMap::from([(current, quote(40.0, 5.0)), (astrology, quote(20.0, 0.0))]),
    )]));
    g.host_research_eligibility =
        Arc::new(BTreeMap::from([(0, BTreeMap::from([(astrology, true)]))]));
}

/// Live single-20261224T124449Z, seat 1: Exodus of the Evangelists earned a
/// Prophet at turn 40, Castles, Machinery, Education and Buttress took the
/// research slot, and Astrology came at turn 67 for a religion at 71. A held
/// Prophet now takes an open slot and an occupied one.
#[cfg(any())]
fn a_held_prophet_learns_astrology_first() {
    let (mut g, _, plan) = board();
    g.players[0].techs.remove(&crate::name!("astrology"));
    g.players[0].research = None;
    g.players[0].prophet_pending = true;
    let mut ai = racer();
    assert_eq!(ai.prophet_site_astrology(&g, 0), None, "off by default");

    ai.enable_prophet_builds_its_site();
    let mut open = g.clone();
    ai.advanced_research(&mut open, 0, &plan);
    assert_eq!(open.players[0].research.as_deref(), Some("astrology"));

    let mut busy = g.clone();
    host_quotes(&mut busy, "pottery");
    ai.advanced_research(&mut busy, 0, &plan);
    assert_eq!(
        busy.players[0].research.as_deref(),
        Some("astrology"),
        "the host banks Pottery's work"
    );

    // Without the host's word that Astrology is legal the slot is kept.
    let mut unsure = g.clone();
    host_quotes(&mut unsure, "pottery");
    unsure.host_research_eligibility = Arc::new(BTreeMap::new());
    ai.advanced_research(&mut unsure, 0, &plan);
    assert_eq!(unsure.players[0].research.as_deref(), Some("pottery"));
}

/// The arm ends with its purpose: Astrology known, the religion founded, or
/// no Prophet held or near.
#[cfg(any())]
fn astrology_is_asked_for_only_while_a_prophet_waits_on_it() {
    let (mut g, _, _) = board();
    let mut ai = racer();
    ai.enable_prophet_builds_its_site();
    g.players[0].prophet_pending = true;
    assert_eq!(ai.prophet_site_astrology(&g, 0), None, "already known");

    g.players[0].techs.remove(&crate::name!("astrology"));
    let astrology = Some(crate::name!("astrology"));
    assert_eq!(ai.prophet_site_astrology(&g, 0), astrology);
    host_quotes(&mut g, "astrology");
    assert_eq!(ai.prophet_site_research_switch(&g, 0), None, "under way");

    let mut founded = g.clone();
    founded.players[0].religion = Some("RELIGION_BUDDHISM".to_string());
    assert_eq!(ai.prophet_site_astrology(&founded, 0), None);

    g.players[0].prophet_pending = false;
    assert_eq!(
        ai.prophet_site_astrology(&g, 0),
        None,
        "no Prophet and no points on the way"
    );
}
