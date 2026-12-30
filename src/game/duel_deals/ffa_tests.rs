//! The FFA profile is opt-in. Offers travel through the same legal menu,
//! private decision view, commitment and human consent as other deals.

use super::*;
use crate::ai::BasicAi;
use crate::game::{trade_deal_tests::trade_game, Action, ActiveTradeDeal, GameOptions, QuickDeal};
use crate::setup::BaseRuleset;

mod offer_tests;

/// Two met capitals, two Silks opposite two Wines, neither in the other's
/// sight. Seat 0 is due a round of quotes.
fn market() -> Game {
    let mut game = trade_game();
    game.duel_trades = Some(DuelTrades::CplFfa);
    game.turn = 12;
    game.board_written();
    game
}

/// Start with CPL's own rules and future technology tree so this world
/// can also be saved and reloaded. No trade profile is selected here.
fn practice() -> Game {
    let mut game = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        turn_structure: crate::setup::TurnStructure::Simultaneous,
        barbarians: false,
        ..GameOptions::new(3, 40, 24, 774_261, 120, 0)
    });
    game.turn = 12;
    for tile in game.map.tiles.values_mut() {
        tile.resource = None;
    }
    for (seat, kind) in ["silk", "wine", "spices"].into_iter().enumerate() {
        let start = game
            .player_unit_ids(seat)
            .into_iter()
            .find(|uid| game.units[uid].kind == "settler")
            .unwrap();
        game.found_city_for(seat, game.units[&start].pos, None);
        game.players[seat].gold = 500.0;
        game.players[seat].gold_per_turn = 10.0;
        let city = game.player_city_ids(seat)[0];
        let kept = &mut game.cities.get_mut(&city).unwrap().keepsakes;
        kept.send_home(crate::name::Name::new(kind));
        kept.send_home(crate::name::Name::new(kind));
    }
    game.record_contact(0, 1);
    game.record_contact(0, 2);
    game.board_written();
    game
}

fn one(luxury: &str) -> DealItems {
    DealItems {
        resources: [(luxury.to_owned(), 1)].into(),
        ..Default::default()
    }
}

fn trade(quote: &QuickDeal) -> Action {
    Action::Trade {
        player: quote.partner,
        offer: Box::new(quote.offer.clone()),
        request: Box::new(quote.request.clone()),
    }
}

#[test]
fn only_an_explicit_ffa_profile_closes_the_cash_market() {
    let mut game = practice();
    assert_eq!(game.duel_trades, None);
    let mut view = game.player_decision_view(0);
    assert!(view.quick_deals(0).iter().any(|d| d.direction == "sell"));
    let old = view.quick_deals(0).remove(0);
    game.duel_trades = Some(DuelTrades::CplFfa);
    view.duel_trades = game.duel_trades;
    assert!(view.quick_deals(0).is_empty());
    assert!(view.apply(0, &trade(&old)).is_err());
    assert!(game.apply(0, &trade(&old)).is_err());
    game.lump_quote_viewer = Some(0);
    assert!(game.viewer_quoted_payment(0, 1, 25.0).is_none());
    assert!(game.war_eve_deals(0, 1).is_empty());
    let saved = serde_json::to_string(&game).unwrap();
    let loaded: Game = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded.duel_trades, Some(DuelTrades::CplFfa));
    assert_eq!(loaded.quick_deals(0), game.quick_deals(0));
    assert_eq!(DuelTrades::parse("cpl-ffa"), None);
}

#[test]
fn the_ffa_limits_cover_demands_gifts_paid_peace_and_preexisting_offers() {
    let mut game = market();
    let favor = DealItems {
        diplomatic_favor: 12.0,
        ..Default::default()
    };
    let gift = Action::Trade {
        player: 1,
        offer: Box::new(favor.clone()),
        request: Box::default(),
    };
    game.human_seats.insert(1);
    assert!(game.apply(0, &gift).is_err());
    game.duel_trades = None;
    game.apply(0, &gift).unwrap();
    let deal = game.pending_deals[0].id;
    game.duel_trades = Some(DuelTrades::CplFfa);
    game.current = 1;
    game.board_written();
    assert!(game.apply(1, &Action::AcceptDeal { deal }).is_err());
    game.apply(1, &Action::RejectDeal { deal }).unwrap();
    assert_eq!(game.players[0].diplomatic_favor, 100.0);

    let mut game = market();
    game.apply(0, &Action::Denounce { player: 1 }).unwrap();
    assert!(!game.demand_available(0, 1));
    assert!(game
        .apply(
            0,
            &Action::DemandGold {
                player: 1,
                gold: 20.0
            }
        )
        .is_err());
    game.at_war.insert((0, 1));
    game.turn += 10;
    game.board_written();
    for (offer, request) in [
        (favor.clone(), DealItems::default()),
        (DealItems::default(), favor),
    ] {
        let peace = Action::PeaceTerms {
            player: 1,
            offer: Box::new(offer),
            request: Box::new(request),
        };
        assert!(game.apply(0, &peace).is_err());
        assert!(game.pending_deals.is_empty());
        let mut allowed = game.clone();
        allowed.duel_trades = None;
        allowed.apply(0, &peace).unwrap();
    }
}

#[test]
fn neither_side_can_add_payment_to_a_posted_swap() {
    let mut game = market();
    // Citizens enough that a luxury outweighs any of the payments.
    for city in game.cities.values_mut() {
        city.pop = 12;
    }
    game.board_written();
    let mut view = game.player_decision_view(0);
    let swap = view.quick_deals(0).remove(0);
    for pay in [true, false] {
        for (gold, gpt, favor) in [(1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0)] {
            let mut changed = swap.clone();
            let side = if pay {
                &mut changed.offer
            } else {
                &mut changed.request
            };
            side.gold = gold;
            side.gold_per_turn = gpt;
            side.diplomatic_favor = favor;
            let action = trade(&changed);
            let mut allowed = game.clone();
            allowed.duel_trades = None;
            allowed.apply(0, &action).unwrap();
            assert!(view.apply(0, &action).is_err());
            assert!(game.apply(0, &action).is_err());
        }
    }
    assert!(game.active_trade_deals.is_empty());
    game.apply(0, &trade(&swap)).unwrap();
}

#[test]
fn a_posted_swap_settles_once_and_has_no_gold_or_income_leg() {
    let mut game = market();
    let mut view = game.player_decision_view(0);
    assert_eq!(view.resource_access_count(1, "wine"), 0);
    let quotes = view.quick_deals(0);
    assert_eq!(quotes, game.quick_deals(0));
    assert_eq!(quotes.len(), 1);
    let q = &quotes[0];
    assert_eq!(q.partner, 1);
    assert_eq!(q.direction, "swap");
    assert_eq!(q.category, "luxury");
    assert_eq!(q.item, "wine");
    assert_eq!(q.offer, one("silk"));
    assert_eq!(q.request, one("wine"));
    assert!(q.my_value > 0.0 && q.partner_value > 0.0);
    let action = trade(q);
    for board in [&mut view, &mut game] {
        assert!(board.legal_actions(0).contains(&action));
        board.apply(0, &action).unwrap();
        assert!(board.quick_deals(0).is_empty());
        assert!(board.apply(0, &action).is_err());
    }
    assert!(view.active_trade_deals.is_empty());
    assert_eq!(view.resource_access_count(0, "silk"), 2);
    assert_eq!(view.resource_access_count(0, "wine"), 0);
    assert_eq!(game.active_trade_deals.len(), 1);
    for seat in 0..2 {
        assert_eq!(game.resource_access_count(seat, "wine"), 1);
        assert_eq!(game.resource_access_count(seat, "silk"), 1);
        assert_eq!(game.bought_luxuries(seat), 1);
        assert_eq!(game.players[seat].gold, 500.0);
        assert_eq!(game.players[seat].gold_per_turn, 10.0);
    }
    game.turn = game.active_trade_deals[0].ends;
    game.board_written();
    assert_eq!(game.resource_access_count(0, "silk"), 2);
    assert_eq!(game.resource_access_count(0, "wine"), 0);
    assert_eq!(game.quick_deals(0), quotes);
}

#[test]
fn two_rivals_cannot_both_take_the_same_spare_in_a_simultaneous_round() {
    let mut game = practice();
    game.duel_trades = Some(DuelTrades::CplFfa);
    let mut view = game.player_decision_view(0);
    let deals = view.quick_deals(0);
    assert_eq!(deals.iter().map(|d| d.partner).collect::<Vec<_>>(), [1, 2]);
    let late = trade(&game.quick_deals(2)[0]);
    view.apply(0, &trade(&deals[0])).unwrap();
    assert!(view.quick_deals(0).is_empty());
    game.apply(0, &trade(&deals[0])).unwrap();
    game.current = 2;
    game.board_written();
    assert!(game.apply(2, &late).is_err());
    assert_eq!(game.active_trade_deals.len(), 1);
    assert_eq!(game.resource_access_count(0, "silk"), 1);
    assert_eq!(game.resource_access_count(2, "spices"), 2);
}

#[test]
fn barter_keeps_an_explicit_rival_refusal_in_force() {
    let mut game = market();
    game.handicap_exempt.insert(0);
    game.ai_luxury_sale_pct = Some(0);
    let city = game.player_city_ids(0)[0];
    game.cities.get_mut(&city).unwrap().pop = 40;
    game.board_written();
    assert!(game.quick_deals(0).is_empty());
    assert!(game.quick_deals(1).is_empty());
    let mut plan = game.player_decision_view(0);
    let attempt = trade(&plan.quick_deals(0)[0]);
    plan.apply(0, &attempt).unwrap();
    assert!(game.apply(0, &attempt).is_err());
    assert!(game.active_trade_deals.is_empty());
    game.ai_luxury_sale_pct = Some(100);
    assert_eq!(game.quick_deals(0).len(), 1);
}

#[test]
fn automated_traders_pass_through_the_exact_barter_terms() {
    let game = market();
    for sharpen in [false, true] {
        let mut ai = BasicAi::new();
        ai.deals_at_the_ceiling = sharpen;
        let mut view = game.player_decision_view(0);
        ai.bilateral_trade(&mut view, 0);
        assert!(view.active_trade_deals.is_empty());
        let attempt = trade(&game.quick_deals(0)[0]);
        assert!(view.log.since(0).any(|(pid, a)| *pid == 0 && a == &attempt));
        let mut actual = game.clone();
        actual.apply(0, &attempt).unwrap();
        assert_eq!(actual.bought_luxuries(0), 1);
    }
}

#[test]
fn an_offer_to_a_person_waits_for_their_answer() {
    let mut game = market();
    game.human_seats.insert(1);
    let offer = trade(&game.quick_deals(0)[0]);
    game.apply(0, &offer).unwrap();
    assert!(game.active_trade_deals.is_empty());
    assert!(game.quick_deals(0).is_empty());
    assert!(game.apply(0, &offer).is_err());
    let deal = game.pending_deals[0].id;
    game.current = 1;
    game.board_written();
    let mut declined = game.clone();
    declined.apply(1, &Action::RejectDeal { deal }).unwrap();
    assert!(declined.active_trade_deals.is_empty());
    assert!(
        declined.quick_deals(0).is_empty(),
        "observe the quiet period"
    );
    game.apply(1, &Action::AcceptDeal { deal }).unwrap();
    assert_eq!(game.active_trade_deals.len(), 1);
    assert!(game.pending_deals.is_empty());
}

#[test]
fn neither_hidden_lands_nor_private_prices_travel_with_an_offer() {
    let mut game = market();
    let quotes = game.player_decision_view(0).quick_deals(0);
    let worth = |game: &Game| game.trade_utilities(0, 1, &one("silk"), &one("wine")).1;
    let before = worth(&game);
    let site = game
        .map
        .tiles
        .keys()
        .copied()
        .max_by_key(|&at| game.cities.values().map(|c| game.wdist(at, c.pos)).min())
        .unwrap();
    for at in game.nbrs(site).into_iter().chain([site]) {
        let tile = game.map.tiles.get_mut(&at).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.resource = None;
    }
    game.found_city_for(1, site, None);
    game.players[1].gold = 0.0;
    game.board_written();
    assert!(
        worth(&game) > before,
        "the board now values a first copy more"
    );
    assert_eq!(game.player_decision_view(0).quick_deals(0), quotes);
    game.turn += 1;
    game.board_written();
    assert!(game.player_decision_view(0).quick_deals(0).is_empty());
    game.mark_observed_by(0);
    assert!(game.quick_deals(0).is_empty());
}

#[test]
fn unmet_dead_or_warring_seats_cannot_supply_a_swap() {
    let game = market();
    let order = trade(&game.quick_deals(0)[0]);
    let mut strangers = game.clone();
    strangers.players[0].met.remove(&1);
    strangers.players[1].met.remove(&0);
    let mut defeated = game.clone();
    defeated.players[1].alive = false;
    let mut enemies = game.clone();
    enemies.at_war.insert((0, 1));
    for mut board in [strangers, defeated, enemies] {
        board.board_written();
        assert!(board.quick_deals(0).is_empty());
        assert!(board.player_decision_view(0).quick_deals(0).is_empty());
        assert!(board.apply(0, &order).is_err());
    }
    let mut view = game.player_decision_view(0);
    view.at_war.insert((0, 1));
    view.board_written();
    assert!(view.quick_deals(0).is_empty());
    assert!(view.apply(0, &order).is_err());
}

#[test]
fn a_lease_never_creates_an_exportable_copy() {
    let mut game = market();
    let order = trade(&game.quick_deals(0)[0]);
    game.active_trade_deals.push(ActiveTradeDeal {
        id: 1,
        from: 1,
        to: 0,
        offer: DealItems {
            resources: [("wine".to_owned(), 2)].into(),
            ..Default::default()
        },
        request: DealItems::default(),
        started: game.turn,
        ends: game.turn + 10,
    });
    game.board_written();
    assert_eq!(game.resource_access_count(0, "wine"), 2);
    assert!(!game.items_are_valid(0, &one("wine")));
    assert!(game.quick_deals(0).is_empty());
    assert!(game.apply(0, &order).is_err());
    assert_eq!(game.active_trade_deals.len(), 1);
}

fn alliance(kind: &str) -> Action {
    Action::ProposeDeal {
        player: 1,
        give_gold: 0.0,
        give_gpt: 0.0,
        request_gold: 0.0,
        request_gpt: 0.0,
        open_borders: true,
        friendship: true,
        peace: false,
        alliance: Some(kind.into()),
    }
}

#[test]
fn only_military_alliances_leave_the_menu_including_earlier_offers() {
    let mut game = market();
    for seat in 0..2 {
        game.players[seat]
            .civics
            .insert(crate::name!("civil_service"));
    }
    game.board_written();
    let military = alliance("military");
    for mut board in [game.clone(), game.player_decision_view(0)] {
        let menu = board.legal_actions(0);
        assert!(!menu.contains(&military));
        assert!(board.apply(0, &military).is_err());
        for kind in ["research", "cultural", "economic", "religious"] {
            assert!(menu.contains(&alliance(kind)), "{kind}");
        }
        board.apply(0, &alliance("economic")).unwrap();
    }
    game.duel_trades = None;
    game.apply(0, &military).unwrap();
    game.duel_trades = Some(DuelTrades::CplFfa);
    game.current = 1;
    game.board_written();
    let deal = game.pending_deals[0].id;
    assert!(!game.legal_actions(1).contains(&Action::AcceptDeal { deal }));
    assert!(game.apply(1, &Action::AcceptDeal { deal }).is_err());
    game.apply(1, &Action::RejectDeal { deal }).unwrap();
}
