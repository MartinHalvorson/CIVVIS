//! What is offered can be done: each of these was once on the menu and refused by the rule
//! that carries it out.
use super::*;
use crate::game::combat_scenarios::controlled_game;

/// Whether `action` is offered to player 0, and whether the rule takes it.
fn offered_and_taken(game: &Game, action: &Action) -> (bool, bool) {
    (
        game.legal_actions(0).contains(action),
        game.clone().apply(0, action).is_ok(),
    )
}

const BOTH: (bool, bool) = (true, true);
const NEITHER: (bool, bool) = (false, false);

#[cfg(any())]
fn a_unit_is_for_sale_only_with_the_resource_in_stock() {
    let (mut game, center, _) = controlled_game(41_001);
    let city = game.found_city_for(0, center, None);
    for id in game.player_unit_ids(0) {
        game.remove_unit(id);
    }
    // Rome has the Legion in its place.
    game.players[0].civ = "Egypt".to_string();
    let swordsman = crate::name!("swordsman");
    let iron = game.rules.units[swordsman].requires_resource.unwrap();
    game.players[0].techs.insert(crate::name!("iron_working"));
    game.players[0].gold = 5_000.0;
    let buy = Action::Buy {
        city,
        unit: swordsman,
        formation: 0,
        currency: "gold".to_string(),
    };
    game.players[0].strategic_resources.insert(iron, 100.0);
    assert_eq!(offered_and_taken(&game, &buy), BOTH);

    // The build begun in the city has its Iron; a second one has to have its own.
    let train = Action::Produce {
        city,
        item: Item::Unit { unit: swordsman },
    };
    game.apply(0, &train).unwrap();
    game.players[0].strategic_resources.insert(iron, 0.0);
    assert!(game.can_produce(0, city, &Item::Unit { unit: swordsman }));
    assert_eq!(offered_and_taken(&game, &buy), NEITHER);
}

#[cfg(any())]
fn a_coastal_raid_is_offered_against_land_alone() {
    let (mut game, center, ring) = controlled_game(41_002);
    let city = game.found_city_for(1, center, None);
    let (ship_at, land) = (ring[0], center);
    let beside: Vec<Pos> = game
        .nbrs(ship_at)
        .into_iter()
        .filter(|pos| *pos != land && ring.contains(pos))
        .collect();
    let (mine, boats) = (beside[0], beside[1]);
    for (pos, terrain, improvement) in [
        (ship_at, "coast", None),
        (mine, "plains", Some("mine")),
        (boats, "coast", Some("fishing_boats")),
    ] {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = Name::new(terrain);
        tile.improvement = improvement.map(Name::new);
        tile.owner_city = Some(city);
    }
    let unit = game.spawn_test_unit("privateer", 0, ship_at);
    let raid = |target| Action::CoastalRaid { unit, target };
    assert_eq!(offered_and_taken(&game, &raid(mine)), BOTH);
    assert_eq!(offered_and_taken(&game, &raid(boats)), NEITHER);
    assert!(!game.legal_doctrine_actions(0, unit).contains(&raid(boats)));
}

#[cfg(any())]
fn a_guru_is_offered_the_wounded_of_its_own_faith_alone() {
    let (mut game, _, ring) = controlled_game(41_003);
    let guru = game.spawn_unit("guru", 0, ring[0]);
    let theirs = game.spawn_unit("missionary", 1, ring[1]);
    let follow = |game: &mut Game, unit: u32, faith: &str| {
        game.units.get_mut(&unit).unwrap().religion = Some(faith.to_string());
    };
    follow(&mut game, guru, "Our");
    follow(&mut game, theirs, "Their");
    game.units.get_mut(&theirs).unwrap().hp = 40;
    let heal = Action::HealReligious { unit: guru };
    assert_eq!(offered_and_taken(&game, &heal), NEITHER);
    follow(&mut game, theirs, "Our");
    assert_eq!(offered_and_taken(&game, &heal), BOTH, "whoever owns it");
    game.units.get_mut(&theirs).unwrap().hp = 100;
    assert_eq!(offered_and_taken(&game, &heal), NEITHER);
    game.units.get_mut(&guru).unwrap().hp = 60;
    assert_eq!(offered_and_taken(&game, &heal), BOTH);
}

#[cfg(any())]
fn an_apostle_of_another_faith_launches_no_inquisition() {
    let (mut game, center, _) = controlled_game(41_004);
    let city = game.found_city_for(0, center, None);
    game.players[0].religion = Some("Our".to_string());
    game.players[0].holy_city = Some(city);
    let apostle = game.spawn_unit("apostle", 0, center);
    let launch = Action::LaunchInquisition { unit: apostle };
    for (faith, expected) in [("Our", BOTH), ("Theirs", NEITHER)] {
        game.units.get_mut(&apostle).unwrap().religion = Some(faith.to_string());
        assert_eq!(offered_and_taken(&game, &launch), expected, "{faith}");
    }
}

#[cfg(any())]
fn nobody_who_was_denounced_is_offered_friendship() {
    let (mut game, _, _) = controlled_game(41_005);
    game.at_war.clear();
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    let befriend = Action::ProposeDeal {
        player: 1,
        give_gold: 0.0,
        give_gpt: 0.0,
        request_gold: 0.0,
        request_gpt: 0.0,
        open_borders: false,
        friendship: true,
        peace: false,
        alliance: None,
    };
    assert_eq!(offered_and_taken(&game, &befriend), BOTH);
    for (denouncer, target) in [(0, 1), (1, 0)] {
        let mut game = game.clone();
        let until = game.turn + 10;
        let denounced = &mut game.players[denouncer].denounced_until;
        denounced.insert(target, until);
        assert_eq!(offered_and_taken(&game, &befriend), NEITHER);
    }
    game.seats_without_pacts = [0, 1].into();
    assert_eq!(offered_and_taken(&game, &befriend), NEITHER);
}

/// Two civilizations and a city-state that have met, player 0 long at war with both.
fn an_old_war_on_two_fronts() -> (Game, usize) {
    let mut game = Game::new_full(2, 24, 16, 41_009, 120, 1, false);
    let minor = (0..game.players.len())
        .find(|&pid| game.players[pid].is_city_state())
        .unwrap();
    for enemy in [1, minor] {
        game.record_contact(0, enemy);
        game.at_war.insert(pair(0, enemy));
    }
    game.turn = 60;
    game.board_written();
    (game, minor)
}

#[cfg(any())]
fn a_war_with_a_civilization_ends_only_when_both_agree() {
    let (mut game, _) = an_old_war_on_two_fronts();
    let alone = Action::MakePeace { player: 1 };
    assert_eq!(offered_and_taken(&game, &alone), NEITHER);
    let offer = Action::offer_peace(1);
    assert_eq!(offered_and_taken(&game, &offer), BOTH);

    game.apply(0, &offer).unwrap();
    assert!(game.is_at_war(0, 1), "an offer ends nothing");
    assert!(!game.legal_actions(0).contains(&offer), "one offer waits");
    let deal = game.pending_deals[0].id;
    game.current = 1;
    let mut refused = game.clone();
    refused.apply(1, &Action::RejectDeal { deal }).unwrap();
    assert!(refused.is_at_war(0, 1));
    game.apply(1, &Action::AcceptDeal { deal }).unwrap();
    assert!(!game.is_at_war(0, 1));
}

#[cfg(any())]
fn a_city_state_signs_when_asked_and_never_asks() {
    let (mut game, minor) = an_old_war_on_two_fronts();
    let peace = Action::MakePeace { player: minor };
    assert_eq!(offered_and_taken(&game, &peace), BOTH);

    let mut theirs = game.clone();
    theirs.current = minor;
    theirs.board_written();
    let sue = Action::MakePeace { player: 0 };
    assert!(!theirs.legal_actions(minor).contains(&sue));
    assert!(theirs.apply(minor, &sue).is_err());

    game.apply(0, &peace).unwrap();
    assert!(!game.is_at_war(0, minor));
}

#[cfg(any())]
fn an_emergency_holds_a_whole_team_to_its_war() {
    let mut game = Game::new_full(4, 24, 16, 41_006, 120, 0, false);
    for (seat, team) in [(0, 1), (1, 1), (2, 2), (3, 2)] {
        game.players[seat].team = Some(team);
    }
    for ours in [0, 1] {
        for theirs in [2, 3] {
            game.players[ours].met.insert(theirs);
            game.players[theirs].met.insert(ours);
            game.at_war.insert(pair(ours, theirs));
        }
    }
    game.turn = 60;
    let peace = Action::offer_peace(2);
    assert_eq!(offered_and_taken(&game, &peace), BOTH);
    // Player 1 is sworn to an Emergency against player 3; players 0 and 2 are
    // their teammates, and a peace of theirs would end that war too.
    game.active_emergencies.push(Emergency {
        id: 1,
        kind: "military".to_string(),
        target: 3,
        members: [1].into(),
        city: 0,
        original_owner: 3,
        contributions: BTreeMap::new(),
        started: 55,
        ends: 90,
        religion: None,
        turns_held: 0,
    });
    assert!(!game.emergency_war_pair(0, 2));
    assert_eq!(offered_and_taken(&game, &peace), NEITHER);
}

#[cfg(any())]
fn an_oppidum_the_sea_takes_leaves_no_strength_behind() {
    let (mut game, center, ring) = controlled_game(41_007);
    let city = game.found_city_for(0, center, None);
    let oppidum = crate::name!("oppidum");
    let tile = game.map.tiles.get_mut(&ring[0]).unwrap();
    tile.district = Some(oppidum);
    tile.owner_city = Some(city);
    tile.coastal_lowland = 1;
    let districts = &mut game.cities.get_mut(&city).unwrap().districts;
    districts.insert(oppidum, ring[0]);
    game.restore_other_defending_districts(city);
    assert_eq!(game.cities[&city].defending_districts.len(), 1);
    game.apply_climate_phase(4);
    assert!(game.map.tiles[&ring[0]].submerged);
    assert!(game.cities[&city].defending_districts.is_empty());
}
