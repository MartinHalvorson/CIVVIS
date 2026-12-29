use super::*;

fn late_science_board(with_settler: bool) -> (Game, u32) {
    let mut g = Game::new_full(2, 32, 20, 952_601, 250, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .expect("fixture: settler");
    g.apply(0, &Action::FoundCity { unit: settler })
        .expect("fixture: capital");
    let capital = g.player_city_ids(0)[0];
    g.turn = 165;
    // Unlock late-game civics including The Enlightenment (which retires Urban
    // Planning), Scorched Earth (Expropriation), and Class Struggle
    // (Five-Year Plan) in Merchant Republic.
    for civic in [
        "code_of_laws",
        "early_empire",
        "craftsmanship",
        "foreign_trade",
        "state_workforce",
        "political_philosophy",
        "feudalism",
        "medieval_faires",
        "guilds",
        "exploration",
        "the_enlightenment",
        "ideology",
        "scorched_earth",
        "class_struggle",
        "urbanization",
    ] {
        if g.rules.civics.contains_key(civic) {
            g.players[0].civics.insert(Name::new(civic));
        }
    }
    g.players[0].government = Some("merchant_republic".to_string());
    g.players[0].policies = [
        "expropriation",
        "natural_philosophy",
        "levee_en_masse",
        "charismatic_leader",
        "merchant_confederation",
        "raj",
    ]
    .into_iter()
    .map(Name::new)
    .collect();
    let queue_head = if with_settler {
        Item::Unit {
            unit: crate::name!("settler"),
        }
    } else {
        Item::Building {
            building: crate::name!("library"),
        }
    };
    g.cities.get_mut(&capital).unwrap().queue = vec![queue_head];
    g.board_written();
    (g, capital)
}

#[cfg(any())]
fn off_keeps_expropriation_after_urban_planning_obsoletes_while_on_evicts_it() {
    let (mut off_game, _) = late_science_board(false);
    let mut on_game = off_game.clone();

    let mut off = AdvancedAi::targeting(VictoryTarget::Science);
    off.enable_colonization_earns_its_slot_2();
    let mut on = off.clone();
    on.enable_settler_card_needs_a_settler();

    off.strategic_policies(&mut off_game, 0, GrandStrategy::Science);
    assert!(
        off_game.players[0]
            .policies
            .contains(&crate::name!("expropriation")),
        "off: bug keeps dead Expropriation slotted once Urban Planning obsoletes"
    );

    on.strategic_policies(&mut on_game, 0, GrandStrategy::Science);
    assert!(
        !on_game.players[0]
            .policies
            .contains(&crate::name!("expropriation")),
        "on: dead Expropriation must be evicted when no city trains a Settler; got {:?}",
        on_game.players[0].policies
    );
}

#[cfg(any())]
fn keeps_expropriation_when_a_city_actually_trains_a_settler() {
    let (mut g, _) = late_science_board(true);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_colonization_earns_its_slot_2();
    ai.enable_settler_card_needs_a_settler();

    ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
    assert!(
        g.players[0]
            .policies
            .contains(&crate::name!("expropriation")),
        "a city actively training a Settler must still keep Expropriation; got {:?}",
        g.players[0].policies
    );
}

#[cfg(any())]
fn planning_keeps_colonization_when_an_early_settler_is_briefly_paused_with_banked_work() {
    let mut g = Game::new_full(2, 24, 16, 44_771, 250, 0, false);
    g.turn = 41;
    g.world_era = 1;
    let cap = g.found_city_for(0, (8, 8), None);
    for civic in [
        "code_of_laws",
        "early_empire",
        "foreign_trade",
        "craftsmanship",
        "state_workforce",
        "political_philosophy",
        "recorded_history",
    ] {
        g.players[0].civics.insert(Name::new(civic));
    }
    g.players[0].techs.insert(crate::name!("writing"));
    g.players[0].government = Some("classical_republic".to_string());
    g.players[0].policies = [crate::name!("colonization"), crate::name!("urban_planning")]
        .into_iter()
        .collect();
    let settler = Item::Unit {
        unit: crate::name!("settler"),
    };
    let library = Item::Building {
        building: crate::name!("library"),
    };
    let city = g.cities.get_mut(&cap).unwrap();
    city.pop = 3;
    city.districts.insert(crate::name!("campus"), city.pos);
    city.queue = vec![settler.clone()];
    city.production = 20.0;
    g.board_written();
    g.current = 0;
    g.apply(
        0,
        &Action::Produce {
            city: cap,
            item: library,
        },
    )
    .expect("fixture: library pauses settler");
    assert!(
        g.item_invested_production(cap, &settler) > 0.0,
        "fixture: paused settler retains banked production"
    );

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_settler_card_needs_a_settler();

    let mut live = g.clone();
    ai.strategic_policies(&mut live, 0, GrandStrategy::Science);
    assert!(
        live.players[0].policies.contains(&crate::name!("colonization")),
        "planning seat keeps Colonization during a brief Library pause over a banked early Settler; got {:?}",
        live.players[0].policies
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    let mut frozen_g = g;
    frozen.strategic_policies(&mut frozen_g, 0, GrandStrategy::Science);
    assert!(
        !frozen_g.players[0]
            .policies
            .contains(&crate::name!("colonization")),
        "frozen rival preserves legacy Colonization eviction when Settler is not at head"
    );
}
