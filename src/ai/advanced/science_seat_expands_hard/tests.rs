use super::super::early_settler_floor::EARLY_SETTLER_FLOOR_STANDARD_TURN;
use super::*;
use crate::game::{Action, Game, Item};
use crate::name::Name;
use crate::Pos;

#[test]
fn science_seat_expands_hard_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers("science-seat-expands-hard", |ai| {
        ai.science_seat_expands_hard
    });
}

/// A founded capital and a second city four to six tiles away, both idle at
/// population 4 with a Warrior each, every other unit removed, past the
/// band turn of a 250-turn game.
fn two_idle_cities() -> (Game, u32, u32) {
    let mut game = Game::new_full(1, 32, 20, 936_221, 250, 0, false);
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
        if game.wdist(site, home) < 4 || game.wdist(site, home) > 6 {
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
    for cid in [capital, second] {
        let city = game.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        city.queue.clear();
        let pos = city.pos;
        game.spawn_unit("warrior", 0, pos);
    }
    game.turn = game.standard_duration(EARLY_SETTLER_FLOOR_STANDARD_TURN) + 2;
    (game, capital, second)
}

/// `no-city-limit` on a `target` seat, with or without the gene.
fn seat(target: VictoryTarget, gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    ai.enable_no_city_limit();
    if gene {
        ai.enable_science_seat_expands_hard();
    }
    ai
}

fn settlers_queued(game: &Game) -> Vec<u32> {
    game.player_city_ids(0)
        .into_iter()
        .filter(|cid| {
            matches!(
                game.cities[cid].queue.first(),
                Some(Item::Unit { unit }) if *unit == "settler"
            )
        })
        .collect()
}

fn head(game: &mut Game, cid: u32, item: Item) {
    let city = game.cities.get_mut(&cid).unwrap();
    city.queue.clear();
    city.queue.push(item);
}

fn unit(name: &str) -> Item {
    Item::Unit {
        unit: Name::new(name),
    }
}

/// The gene needs `no-city-limit` under it and a Science target over it;
/// the Score gene's seat is untouched.
#[test]
fn it_acts_only_on_a_science_seat_that_has_no_city_limit() {
    assert!(seat(VictoryTarget::Science, true).score_expands_hard());
    assert!(!seat(VictoryTarget::Science, false).score_expands_hard());
    assert!(!seat(VictoryTarget::Score, true).score_expands_hard());
    assert!(!seat(VictoryTarget::Domination, true).score_expands_hard());
    let mut bare = AdvancedAi::targeting(VictoryTarget::Science);
    bare.enable_science_seat_expands_hard();
    assert!(!bare.score_expands_hard(), "no-city-limit is off");
    let mut both = seat(VictoryTarget::Score, true);
    both.enable_score_seat_expands_hard();
    assert!(
        both.score_expands_hard(),
        "the Score gene still answers a Score seat"
    );
}

/// Past the band turn the stock Science seat's floor is closed, so two idle
/// cities train nothing from it. With the gene the floor stays open and a
/// Settler takes each queue, an unstarted Builder giving way.
#[test]
fn past_the_band_turn_a_science_seat_still_queues_settlers() {
    let (game, capital, second) = two_idle_cities();
    let stock = seat(VictoryTarget::Science, false);
    let plan = stock.assess(&game, 0);
    assert_eq!(stock.early_settler_floor(&game, &plan), 0, "stock: closed");
    let mut off = game.clone();
    stock.claim_early_settler_floor(&mut off, 0, &plan);
    stock.claim_early_settler_floor(&mut off, 0, &plan);
    assert!(settlers_queued(&off).is_empty());

    let ai = seat(VictoryTarget::Science, true);
    let plan = ai.assess(&game, 0);
    assert!(
        ai.settlement_target(&plan) >= 4,
        "fixture: free seats that pay"
    );
    assert!(ai.early_settler_floor(&game, &plan) >= 4);
    let mut on = game.clone();
    for cid in [capital, second] {
        head(&mut on, cid, unit("builder"));
    }
    ai.claim_early_settler_floor(&mut on, 0, &plan);
    ai.claim_early_settler_floor(&mut on, 0, &plan);
    assert_eq!(settlers_queued(&on).len(), 2, "a Settler in each city");
    for cid in settlers_queued(&on) {
        assert!(ai.early_settler_floor_holds(&on, 0, cid, &plan));
    }
    // A soldier keeps its queue, with the gene too.
    let mut armed = game.clone();
    for cid in [capital, second] {
        head(&mut armed, cid, unit("archer"));
    }
    ai.claim_early_settler_floor(&mut armed, 0, &plan);
    assert!(settlers_queued(&armed).is_empty(), "the Archers stay");
}

/// At war with a living major the gene adds nothing: the Settler would only
/// shelter.
#[test]
fn a_war_with_a_major_stands_the_gene_down() {
    let mut game = Game::new_full(2, 32, 20, 936_222, 250, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| game.units[uid].kind == "settler")
            .expect("each player opens with a settler");
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }
    game.current = 0;
    let capital = game.player_city_ids(0)[0];
    {
        let city = game.cities.get_mut(&capital).unwrap();
        city.pop = 4;
        city.queue.clear();
    }
    let home = game.cities[&capital].pos;
    game.spawn_unit("warrior", 0, home);
    game.turn = game.standard_duration(EARLY_SETTLER_FLOOR_STANDARD_TURN) + 2;
    let ai = seat(VictoryTarget::Science, true);
    assert!(ai.score_expands_hard_at_peace(&game, 0));
    let plan = ai.assess(&game, 0);
    let mut peace = game.clone();
    ai.claim_early_settler_floor(&mut peace, 0, &plan);
    assert_eq!(settlers_queued(&peace), vec![capital], "at peace it queues");

    game.at_war.insert((0, 1));
    assert!(!ai.score_expands_hard_at_peace(&game, 0));
    let plan = ai.assess(&game, 0);
    ai.claim_early_settler_floor(&mut game, 0, &plan);
    assert!(settlers_queued(&game).is_empty(), "at war it adds nothing");
}
