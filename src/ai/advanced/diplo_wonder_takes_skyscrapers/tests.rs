use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

/// A Science seat's one city at turn 140 under Monarchy, every Renaissance
/// civic and Civil Engineering known, its deck settled by a pass with the
/// gene off, the host's policy window open and `head` at its queue head.
fn board(head: Option<Item>) -> (Game, AdvancedAi, u32) {
    let mut g = Game::new(2, 30, 20, 61_2061, 250, 0);
    let city = g.found_city_for(0, (6, 8), None);
    g.cities.get_mut(&city).unwrap().pop = 9;
    let pos = g.cities[&city].pos;
    g.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), pos);
    g.turn = 140;
    g.victory_conditions.diplomatic = true;
    g.players[0].government = Some("monarchy".into());
    g.players[0].gold = 400.0;
    g.players[0].gold_per_turn = 20.0;
    g.players[0].civics.extend(
        [
            "code_of_laws",
            "craftsmanship",
            "foreign_trade",
            "early_empire",
            "political_philosophy",
            "state_workforce",
            "recorded_history",
            "military_tradition",
            "games_recreation",
            "theology",
            "defensive_tactics",
            "divine_right",
            "civil_service",
            "feudalism",
            "guilds",
            "mercenaries",
            "naval_tradition",
            "medieval_faires",
            "exploration",
            "humanism",
            "diplomatic_service",
            "reformed_church",
            "mercantilism",
            "the_enlightenment",
            "civil_engineering",
        ]
        .into_iter()
        .map(Name::new),
    );
    std::sync::Arc::make_mut(&mut g.host)
        .host_policy_windows
        .insert(
            0,
            crate::game::HostPolicyWindow {
                turn: g.turn,
                open: true,
            },
        );
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
    g.cities.get_mut(&city).unwrap().queue = head.into_iter().collect();
    (g, ai, city)
}

fn statue(g: &Game, city: u32) -> Item {
    Item::Wonder {
        wonder: crate::name!("statue_of_liberty"),
        pos: g.cities[&city].pos,
    }
}

fn has(g: &Game, card: &str) -> bool {
    g.players[0].policies.contains(&Name::new(card))
}

/// The board with the Statue at the head.
fn statue_board() -> (Game, AdvancedAi, u32) {
    let (mut g, ai, city) = board(None);
    let item = statue(&g, city);
    g.cities.get_mut(&city).unwrap().queue = vec![item];
    (g, ai, city)
}

#[cfg(any())]
fn the_gene_is_opt_in_in_both_controllers() {
    opt_in_off_in_both_controllers("diplo-wonder-takes-skyscrapers", |ai| {
        ai.diplo_wonder_takes_skyscrapers
    });
}

/// The settled deck leaves Skyscrapers out with a seat free; with the Statue
/// at the head the gene seats it there and every card stays, and a second
/// pass keeps it. Off, the deck does not move.
#[cfg(any())]
fn a_statue_build_seats_skyscrapers() {
    let (g, mut ai, _) = statue_board();
    let before = g.players[0].policies.clone();
    assert!(
        g.available_policies(0)
            .contains(&crate::name!("skyscrapers")),
        "fixture: the card is on offer"
    );
    assert!(
        !has(&g, "skyscrapers"),
        "fixture: the settled deck leaves it out"
    );

    let mut off = g.clone();
    ai.strategic_policies(&mut off, 0, GrandStrategy::Science);
    assert_eq!(
        off.players[0].policies, before,
        "off: the deck does not move"
    );

    ai.enable_diplo_wonder_takes_skyscrapers();
    let mut on = g;
    ai.strategic_policies(&mut on, 0, GrandStrategy::Science);
    assert!(has(&on, "skyscrapers"), "the Statue's card is seated");
    let mut expected = before;
    expected.insert(crate::name!("skyscrapers"));
    assert_eq!(on.players[0].policies, expected, "into the free seat");
    let seated = on.players[0].policies.clone();
    ai.strategic_policies(&mut on, 0, GrandStrategy::Science);
    assert_eq!(on.players[0].policies, seated, "a second pass keeps it");
}

/// Nothing is seated with the Diplomatic victory off, with a head worth no
/// points, with the Statue within its last turns, or before Civil
/// Engineering puts the card on offer.
#[cfg(any())]
fn only_a_points_wonder_with_turns_left_takes_the_card() {
    for case in ["victory off", "a library", "last turns", "no civic"] {
        let (mut g, mut ai, city) = statue_board();
        match case {
            "victory off" => g.victory_conditions.diplomatic = false,
            "a library" => {
                g.cities.get_mut(&city).unwrap().queue = vec![Item::Building {
                    building: crate::name!("library"),
                }]
            }
            "last turns" => {
                let item = statue(&g, city);
                let cost = g.item_cost_for_city(0, city, &item);
                let production = g.city_yields(city).production.max(0.5);
                g.cities
                    .get_mut(&city)
                    .unwrap()
                    .production_progress
                    .insert(Game::item_progress_key(&item), cost - production);
            }
            "no civic" => {
                g.players[0]
                    .civics
                    .remove(&crate::name!("civil_engineering"));
            }
            _ => unreachable!(),
        }
        ai.enable_diplo_wonder_takes_skyscrapers();
        assert!(ai.diplo_wonder_card_city(&g, 0).is_none(), "{case}");
        let before = g.players[0].policies.clone();
        ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
        assert_eq!(
            g.players[0].policies, before,
            "{case}: the deck does not move"
        );
    }
}

/// The Statue keeps Natural Philosophy's Science in both cases. With no
/// Campus building, Rationalism and Town Charters tie at zero and the name breaks
/// the tie. Once the Library earns Science, only Town Charters is idle.
#[cfg(any())]
fn a_full_deck_gives_up_the_card_it_misses_least() {
    let (mut g, mut ai, cid) = statue_board();
    // The Enlightenment has retired Urban Planning. Keep a productive
    // third economic card by giving the Campus a mountain, then leave the
    // tie-break to the wonder review alone.
    let ridge = g.nbrs(g.cities[&cid].pos)[0];
    g.map.tiles.get_mut(&ridge).unwrap().terrain = crate::name!("mountain");
    ai.research_economy = false;
    g.players[0].policies = [
        "discipline",
        "conscription",
        "merchant_confederation",
        "rationalism",
        "natural_philosophy",
        "town_charters",
    ]
    .into_iter()
    .map(Name::new)
    .collect();
    g.board_written();
    let mut without = g.clone();
    without.players[0]
        .policies
        .remove(&crate::name!("natural_philosophy"));
    without.board_written();
    assert!(g.city_yields(cid).science > without.city_yields(cid).science);
    let before = g.players[0].policies.clone();
    let slots = g.gov_slots(0);
    assert_eq!(
        before.len() as i64,
        slots.military + slots.economic + slots.diplomatic + slots.wildcard,
        "fixture: every seat is taken"
    );

    let mut off = g.clone();
    ai.strategic_policies(&mut off, 0, GrandStrategy::Science);
    assert_eq!(
        off.players[0].policies, before,
        "off: the deck does not move"
    );

    ai.enable_diplo_wonder_takes_skyscrapers();
    for (library, donor) in [(false, "rationalism"), (true, "town_charters")] {
        let mut on = g.clone();
        if library {
            let city = on.cities.get_mut(&cid).unwrap();
            city.pop = 15;
            city.buildings.push(crate::name!("library"));
            on.board_written();
        }
        assert_eq!(on.city_qualifies_for_rationalism(&on.cities[&cid]), library);
        ai.strategic_policies(&mut on, 0, GrandStrategy::Science);
        let mut expected = before.clone();
        expected.remove(&Name::new(donor));
        expected.insert(crate::name!("skyscrapers"));
        assert_eq!(on.players[0].policies, expected, "{donor} gives its seat");
    }
}

/// The seat order: an unwanted card before any wanted one, and of the wanted
/// cards the one the portfolio ranks last first.
#[cfg(any())]
fn an_unwanted_card_goes_first_then_the_portfolios_tail() {
    let (mut g, ai, _) = statue_board();
    let desired = ["skyscrapers", "rationalism", "natural_philosophy"];
    let mut replaceable: Vec<Name> = ["rationalism", "natural_philosophy", "town_charters"]
        .into_iter()
        .map(Name::new)
        .collect();
    for card in &replaceable {
        g.players[0].policies.insert(*card);
    }
    let before = g.players[0].policies.clone();
    ai.diplo_wonder_card_cheapest_first(&mut g, 0, &desired, &mut replaceable);
    assert_eq!(
        replaceable,
        ["town_charters", "natural_philosophy", "rationalism"]
            .into_iter()
            .map(Name::new)
            .collect::<Vec<_>>()
    );
    assert_eq!(g.players[0].policies, before, "the board is put back");
}
