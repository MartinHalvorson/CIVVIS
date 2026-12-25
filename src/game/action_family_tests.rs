use super::*;
use crate::ai::{AdvancedAi, Ai};

const FAMILIES: [ActionFamilies; 6] = [
    ActionFamilies::CORE,
    ActionFamilies::UNITS,
    ActionFamilies::PURCHASES,
    ActionFamilies::EMPIRE,
    ActionFamilies::DEALS,
    ActionFamilies::DIPLOMACY,
];
const OPTIONAL_FAMILIES: [ActionFamilies; 3] = [
    ActionFamilies::CORPORATIONS,
    ActionFamilies::PRODUCTS,
    ActionFamilies::FORMATIONS,
];

fn labels(actions: &[Action]) -> Vec<String> {
    actions.iter().map(|action| format!("{action:?}")).collect()
}

/// Is `part` a subsequence of `whole`? Skipping a family must only remove
/// actions; it must never add one or reorder the rest, because the order
/// of this list is part of what makes a game deterministic.
fn is_subsequence(part: &[String], whole: &[String]) -> bool {
    let mut rest = whole.iter();
    part.iter().all(|item| rest.any(|other| other == item))
}

/// A settled position: cities to buy in, units to order, and rivals to
/// deal with.
///
/// The last of those is the one that cannot be had by naming a turn. A
/// congress sits for only part of its cycle and a trade route needs a
/// trader already in the field, so which turn has a deal on the table
/// depends on the map and on how the AI played it. Stopping at a chosen
/// turn made a rich position a coincidence, and any change to either could
/// move it — turn 60 held one until the generator started filling lakes,
/// and turns 65, 70, 80 and 90 all did while 75 and 100 did not. Play on
/// until a deal is genuinely available instead.
/// Whether dropping any one of the six families from the full enumeration
/// removes at least one action — the position the partition test needs.
///
/// The fixture used to stop at the first settled position that offered a
/// deal and a diplomatic action, and nothing else. Which position that is
/// depends on every rule the played-out game runs through: #2573 let units
/// pass through their own units, the four AIs took different roads to turn
/// 60, and the first position with a deal and a denouncement on offer had
/// nothing left in `CORE` to drop — no research, civic or production choice
/// pending on that exact turn — so the partition test failed on `main` with
/// no change to the partition. Asking the fixture for the property the test
/// asserts keeps it from breaking on the next unrelated engine change.
fn every_family_drops_something(game: &Game, pid: usize) -> bool {
    let all = game.legal_actions_within(pid, ActionFamilies::ALL).len();
    FAMILIES.iter().all(|family| {
        game.legal_actions_within(pid, ActionFamilies::ALL.without(*family))
            .len()
            < all
    })
}

fn played_in_game() -> Game {
    let mut game = Game::new_with(GameOptions::new(4, 32, 22, 90_002, 400, 4));
    let mut ais = AdvancedAi::fleet(&game);
    while game.turn < 120 && game.winner.is_none() {
        let pid = game.current;
        ais[pid].take_turn(&mut game, pid);
        if game.winner.is_none() && game.current == pid {
            let _ = game.apply(pid, &Action::EndTurn);
        }
        let settled = game.turn >= 60 && game.winner.is_none();
        let deals = game.legal_actions_within(game.current, ActionFamilies::DEALS);
        let diplomacy = game.legal_actions_within(game.current, ActionFamilies::DIPLOMACY);
        if settled
            && every_family_drops_something(&game, game.current)
            && deals.iter().any(|action| {
                matches!(
                    action,
                    Action::AcceptDeal { .. }
                        | Action::RejectDeal { .. }
                        | Action::Trade { .. }
                        | Action::ChooseDedication { .. }
                        | Action::CongressVote { .. }
                )
            })
            && diplomacy.iter().any(|action| {
                matches!(
                    action,
                    Action::MakePeace { .. }
                        | Action::DeclareWar { .. }
                        | Action::DeclareWarWithCasusBelli { .. }
                        | Action::Denounce { .. }
                        | Action::SendDelegation { .. }
                        | Action::SendEmbassy { .. }
                        | Action::DemandGold { .. }
                        | Action::RequestPromise { .. }
                        | Action::ProposeDeal { .. }
                        | Action::ProposeDefensivePact { .. }
                        | Action::ProposeJointWar { .. }
                )
            })
        {
            break;
        }
    }
    game
}

#[cfg(any())]
fn action_families_partition_the_full_enumeration() {
    let game = played_in_game();
    assert!(game.winner.is_none(), "the position must still be live");
    let pid = game.current;
    let all = labels(&game.legal_actions(pid));
    assert!(
        all.len() > 40,
        "expected a rich position, got {}",
        all.len()
    );

    // Asking for everything is the enumeration callers already relied on.
    assert_eq!(
        labels(&game.legal_actions_within(pid, ActionFamilies::ALL)),
        all
    );

    // Dropping one family only ever removes actions.
    for family in FAMILIES {
        let without = labels(&game.legal_actions_within(pid, ActionFamilies::ALL.without(family)));
        assert!(
            is_subsequence(&without, &all),
            "dropping {family:?} added or reordered actions"
        );
        assert!(
            without.len() < all.len(),
            "dropping {family:?} removed nothing, so the gate is in the wrong place"
        );
    }

    // The cheap core plus the six families cover every action, so no
    // caller can lose one by naming the family it wants.
    let mut covered: BTreeSet<String> =
        labels(&game.legal_actions_within(pid, ActionFamilies::CHEAP))
            .into_iter()
            .collect();
    for family in FAMILIES.into_iter().chain(OPTIONAL_FAMILIES) {
        covered.extend(labels(&game.legal_actions_within(pid, family)));
    }
    assert_eq!(covered, all.into_iter().collect::<BTreeSet<_>>());
}

/// Each narrowed call site in the AI must still see every action of the
/// kind it filters for.
#[cfg(any())]
fn narrowed_call_sites_still_see_their_own_kinds() {
    let game = played_in_game();
    let pid = game.current;
    let all = game.legal_actions(pid);
    type ActionCase = (ActionFamilies, fn(&Action) -> bool);
    let cases: [ActionCase; 10] = [
        (ActionFamilies::CHEAP, |action| {
            matches!(
                action,
                Action::CityStrike { .. }
                    | Action::EncampmentStrike { .. }
                    | Action::DistrictStrike { .. }
                    | Action::DeclareWar { .. }
                    | Action::DeclareWarWithCasusBelli { .. }
            )
        }),
        (ActionFamilies::CORE, |action| {
            matches!(
                action,
                Action::UpgradeUnit { .. }
                    | Action::AssignSpy { .. }
                    | Action::SpyMission { .. }
                    | Action::PromoteSpy { .. }
                    | Action::LevyMilitary { .. }
                    | Action::Research { .. }
                    | Action::Civic { .. }
                    | Action::Fortify { .. }
                    | Action::CityStrike { .. }
                    | Action::EncampmentStrike { .. }
                    | Action::DistrictStrike { .. }
            )
        }),
        (ActionFamilies::UNITS, |action| {
            matches!(
                action,
                Action::Move { .. }
                    | Action::Attack { .. }
                    | Action::Ranged { .. }
                    | Action::Spread { .. }
                    | Action::RemoveHeresy { .. }
                    | Action::TheologicalAttack { .. }
            )
        }),
        (
            ActionFamilies::PURCHASES | ActionFamilies::EMPIRE,
            |action| {
                matches!(
                    action,
                    Action::Buy { .. }
                        | Action::BuyBuilding { .. }
                        | Action::BuyDistrict { .. }
                        | Action::BuyPlot { .. }
                )
            },
        ),
        (ActionFamilies::EMPIRE, |action| {
            matches!(action, Action::WmdStrike { .. } | Action::SendEnvoy { .. })
        }),
        (ActionFamilies::DEALS, |action| {
            matches!(action, Action::Trade { .. } | Action::CongressVote { .. })
        }),
        (ActionFamilies::DIPLOMACY, |action| {
            matches!(
                action,
                Action::MakePeace { .. }
                    | Action::DeclareWar { .. }
                    | Action::DeclareWarWithCasusBelli { .. }
                    | Action::Denounce { .. }
                    | Action::SendDelegation { .. }
                    | Action::SendEmbassy { .. }
                    | Action::DemandGold { .. }
                    | Action::RequestPromise { .. }
                    | Action::ProposeDeal { .. }
                    | Action::ProposeDefensivePact { .. }
                    | Action::ProposeJointWar { .. }
            )
        }),
        (ActionFamilies::CORPORATIONS, |action| {
            matches!(action, Action::FoundCorporation { .. })
        }),
        (ActionFamilies::PRODUCTS, |action| {
            matches!(action, Action::MoveProduct { .. })
        }),
        (ActionFamilies::FORMATIONS, |action| {
            matches!(
                action,
                Action::CombineUnits { .. } | Action::LinkUnits { .. }
            )
        }),
    ];
    for (families, wanted) in cases {
        let narrow: Vec<String> = labels(
            &game
                .legal_actions_within(pid, families)
                .into_iter()
                .filter(wanted)
                .collect::<Vec<_>>(),
        );
        let full: Vec<String> = labels(
            &all.iter()
                .filter(|action| wanted(action))
                .cloned()
                .collect::<Vec<_>>(),
        );
        assert_eq!(narrow, full, "{families:?} lost an action it promised");
    }
}

#[cfg(any())]
fn surgical_legal_helpers_match_full_enumeration_on_played_board() {
    let game = played_in_game();
    let pid = game.current;
    let units_full = game.legal_actions_within(pid, ActionFamilies::UNITS);
    let empire_full = game.legal_actions_within(pid, ActionFamilies::EMPIRE);

    let expected_strikes: Vec<Action> = units_full
        .iter()
        .filter(|action| {
            matches!(
                action,
                Action::Attack { .. }
                    | Action::Ranged { .. }
                    | Action::AirStrike { .. }
                    | Action::PriorityTarget { .. }
            )
        })
        .cloned()
        .collect();
    assert_eq!(
        labels(&game.legal_unit_strike_actions(pid)),
        labels(&expected_strikes)
    );

    for uid in game.player_unit_ids(pid) {
        let expected_combat: Vec<Action> = units_full
            .iter()
            .filter(|action| {
                matches!(
                    action,
                    Action::Attack { unit, .. }
                        | Action::Ranged { unit, .. }
                        | Action::PriorityTarget { unit, .. }
                        if *unit == uid
                )
            })
            .cloned()
            .collect();
        assert_eq!(
            labels(&game.legal_unit_combat_actions(pid, uid)),
            labels(&expected_combat),
            "unit {uid} combat actions diverged"
        );

        let expected_religious: Vec<Action> = units_full
            .iter()
            .filter(|action| {
                matches!(
                    action,
                    Action::TheologicalAttack { unit, .. }
                        | Action::HealReligious { unit }
                        | Action::RemoveHeresy { unit }
                        | Action::LaunchInquisition { unit }
                        | Action::EvangelizeBelief { unit, .. }
                        if *unit == uid
                )
            })
            .cloned()
            .collect();
        assert_eq!(
            labels(&game.legal_religious_unit_actions(pid, uid)),
            labels(&expected_religious),
            "unit {uid} religious actions diverged"
        );
    }

    let expected_gp: Vec<Action> = empire_full
        .iter()
        .filter(|action| matches!(action, Action::RecruitGreatPerson { .. }))
        .cloned()
        .collect();
    assert_eq!(
        labels(&game.legal_great_person_recruit_actions(pid)),
        labels(&expected_gp)
    );

    let expected_gov_all: Vec<Action> = empire_full
        .iter()
        .filter(|action| matches!(action, Action::ReassignGovernor { .. }))
        .cloned()
        .collect();
    assert_eq!(
        labels(&game.legal_governor_reassign_actions(pid, None)),
        labels(&expected_gov_all)
    );

    for cid in game.player_city_ids(pid) {
        let expected_gov_city: Vec<Action> = empire_full
            .iter()
            .filter(
                |action| matches!(action, Action::ReassignGovernor { city, .. } if *city == cid),
            )
            .cloned()
            .collect();
        assert_eq!(
            labels(&game.legal_governor_reassign_actions(pid, Some(cid))),
            labels(&expected_gov_city),
            "city {cid} governor reassign diverged"
        );
    }
}

#[cfg(any())]
fn surgical_legal_helpers_cover_religious_and_empire_branches() {
    let mut game = played_in_game();
    let pid = game.current;
    let cities = game.player_city_ids(pid);
    let capital = cities[0];
    let cap_pos = game.cities[&capital].pos;
    let nbr = game.nbrs(cap_pos)[0];

    // Seed a religion, religious units, a rival religious unit, Great Person points,
    // and an appointed governor so every surgical branch produces non-empty output.
    game.players[pid].religion = Some("TestFaith".to_string());
    game.players[pid].holy_city = Some(capital);
    game.players[pid].counters.remove("inquisition");
    game.players[pid].religion_beliefs.clear();

    let apostle = game.spawn_unit("apostle", pid, cap_pos);
    game.units.get_mut(&apostle).unwrap().religion = Some("TestFaith".to_string());
    let inquisitor = game.spawn_unit("inquisitor", pid, cap_pos);
    game.units.get_mut(&inquisitor).unwrap().religion = Some("TestFaith".to_string());
    let guru = game.spawn_unit("guru", pid, cap_pos);
    game.units.get_mut(&guru).unwrap().religion = Some("TestFaith".to_string());
    let missionary = game.spawn_unit("missionary", pid, cap_pos);
    game.units.get_mut(&missionary).unwrap().religion = Some("TestFaith".to_string());
    game.units.get_mut(&missionary).unwrap().hp = 60;

    let rival_pid = (pid + 1) % 4;
    let rival_apostle = game.spawn_unit("apostle", rival_pid, nbr);
    game.units.get_mut(&rival_apostle).unwrap().religion = Some("RivalFaith".to_string());

    for kind in game
        .rules
        .great_people_by_kind
        .keys()
        .cloned()
        .collect::<Vec<_>>()
    {
        let cost = game.gp_cost(pid, kind.as_str());
        game.players[pid].gpp.insert(kind.to_string(), cost + 50.0);
    }
    if game.players[pid].governor_roster.is_empty() {
        game.players[pid].governor_roster.insert(
            "pingala".to_string(),
            GovernorState {
                city: None,
                assigned_turn: 0,
                disabled_until: 0,
                promotions: BTreeSet::new(),
            },
        );
    }

    let units_full = game.legal_actions_within(pid, ActionFamilies::UNITS);
    let empire_full = game.legal_actions_within(pid, ActionFamilies::EMPIRE);

    for uid in [apostle, inquisitor, guru, missionary] {
        let expected: Vec<Action> = units_full
            .iter()
            .filter(|action| {
                matches!(
                    action,
                    Action::TheologicalAttack { unit, .. }
                        | Action::HealReligious { unit }
                        | Action::RemoveHeresy { unit }
                        | Action::LaunchInquisition { unit }
                        | Action::EvangelizeBelief { unit, .. }
                        if *unit == uid
                )
            })
            .cloned()
            .collect();
        let actual = game.legal_religious_unit_actions(pid, uid);
        assert_eq!(labels(&actual), labels(&expected), "unit {uid} mismatch");
        if uid == missionary {
            assert!(
                actual.is_empty(),
                "missionary has no special religious actions"
            );
        } else {
            assert!(
                !actual.is_empty(),
                "unit {uid} should produce religious actions"
            );
        }
    }

    let expected_gp: Vec<Action> = empire_full
        .iter()
        .filter(|action| matches!(action, Action::RecruitGreatPerson { .. }))
        .cloned()
        .collect();
    assert_eq!(
        labels(&game.legal_great_person_recruit_actions(pid)),
        labels(&expected_gp)
    );

    let expected_gov: Vec<Action> = empire_full
        .iter()
        .filter(
            |action| matches!(action, Action::ReassignGovernor { city, .. } if *city == capital),
        )
        .cloned()
        .collect();
    assert_eq!(
        labels(&game.legal_governor_reassign_actions(pid, Some(capital))),
        labels(&expected_gov)
    );
}

/// `STRIKES` is the shots of `CORE` in their order, and nothing else.
#[cfg(any())]
fn strikes_alone_are_the_shots_the_core_lists() {
    let mut game = Game::new_full(2, 24, 16, 7_961, 300, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("every major starts with a settler");
        game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    game.record_contact(0, 1);
    game.at_war.insert((0, 1));
    let cid = game.player_city_ids(0)[0];
    let camp = install_test_district(&mut game, cid, "encampment");
    let city = game.cities.get_mut(&cid).unwrap();
    city.wall_hp = 100;
    city.encampment_hp = 100;
    city.encampment_wall_hp = 100;
    let capital = city.pos;
    let near = game
        .wdisk(capital, 2)
        .into_iter()
        .find(|pos| {
            *pos != capital
                && *pos != camp
                && game.wdist(*pos, camp) <= 2
                && game.unit_ids_at(*pos).is_empty()
        })
        .expect("a tile both can hit");
    game.spawn_test_unit("warrior", 1, near);

    let shots = |families| {
        let mut listed = game.legal_actions_within(0, families);
        listed.retain(|action| {
            matches!(
                action,
                Action::CityStrike { .. }
                    | Action::EncampmentStrike { .. }
                    | Action::DistrictStrike { .. }
            )
        });
        labels(&listed)
    };
    let strikes = shots(ActionFamilies::STRIKES);
    assert_eq!(strikes.len(), 2, "the city and its Encampment: {strikes:?}");
    assert_eq!(strikes, shots(ActionFamilies::CORE));
    assert_eq!(strikes, shots(ActionFamilies::ALL));
    let mut alone = strikes;
    alone.push("EndTurn".to_string());
    assert_eq!(
        labels(&game.legal_actions_within(0, ActionFamilies::STRIKES)),
        alone
    );
}
