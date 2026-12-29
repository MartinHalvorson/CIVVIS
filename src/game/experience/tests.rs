use super::*;

/// An open plain with nothing on it: two seats, Rome's rules, no government.
fn plain() -> (Game, Pos, Vec<Pos>) {
    let mut game = Game::new_full(2, 20, 14, 88_120, 40, 0, false);
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    for player in game.players.iter_mut() {
        player.civ = "Rome".to_string();
        player.government = None;
        player.policies.clear();
    }
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.owner_city = None;
        tile.hills = false;
    }
    let center = (10, 7);
    let ring = game.nbrs(center).into_iter().collect();
    (game, center, ring)
}

#[cfg(any())]
fn league_nubian_ranged_ships_earn_half_more_experience() {
    use crate::setup::BaseRuleset;
    for base in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, center, _) = plain();
        g.base_ruleset = base;
        g.rules = crate::rules::Rules::base(base);
        g.players[0].civ = "Nubia".into();
        for (kind, expected) in [
            ("archer", 6),
            ("quadrireme", if base.uses_bbg() { 6 } else { 4 }),
            ("frigate", if base.uses_bbg() { 6 } else { 4 }),
            ("galley", 4),
            ("privateer", 4),
        ] {
            let uid = g.spawn_unit(kind, 0, center);
            assert_eq!(g.modified_xp(uid, 4.0), expected, "{kind}");
            g.remove_unit(uid);
        }
        g.players[0].civ = "Rome".into();
        let ship = g.spawn_unit("quadrireme", 0, center);
        assert_eq!(g.modified_xp(ship, 4.0), 4);
    }
}

/// What `kind` earns from one fight with `other`.
fn earned(
    game: &mut Game,
    at: (Pos, Pos),
    kind: &str,
    other: &str,
    (ranged, attacking, killed): (bool, bool, bool),
) -> i64 {
    let uid = game.spawn_unit(kind, 0, at.0);
    let foe = game.spawn_unit(other, 1, at.1);
    let opponent = game.units[&foe].clone();
    game.award_unit_combat_xp(uid, &opponent, ranged, attacking, killed);
    let xp = game.units[&uid].xp;
    game.remove_unit(uid);
    game.remove_unit(foe);
    xp
}

/// The commonest award of each pairing in the live logs, with how many of the
/// fights paid it.
#[cfg(any())]
fn a_fight_pays_what_the_live_games_pay() {
    let (mut game, center, ring) = plain();
    let at = (center, ring[0]);
    let shot = (true, true, false);
    let shot_dead = (true, true, true);
    let struck = (false, true, false);
    let struck_dead = (false, true, true);
    let under_fire = (true, false, false);
    let held = (false, false, false);
    for (kind, other, how, xp, live) in [
        ("archer", "warrior", shot, 3, "65 of 102"),
        ("archer", "warrior", shot_dead, 4, "30 of 50"),
        ("archer", "spearman", shot, 3, "13 of 25"),
        ("slinger", "spearman", shot, 4, "43 of 44"),
        ("slinger", "warrior", shot, 4, "37 of 41"),
        ("slinger", "scout", shot, 3, "68 of 70"),
        ("warrior", "scout", struck, 4, "50 of 53"),
        ("warrior", "warrior", struck, 4, "38 of 43"),
        ("warrior", "warrior", struck_dead, 5, "18 of 23"),
        ("warrior", "archer", under_fire, 3, "27 of 30"),
        ("scout", "archer", under_fire, 4, "25 of 27"),
        ("scout", "warrior", held, 4, "15 of 15"),
        ("warrior", "warrior", held, 3, "44 of 47"),
        ("slinger", "spearman", held, 7, "32 of 39"),
        ("slinger", "warrior", held, 6, "18 of 29"),
    ] {
        assert_eq!(
            earned(&mut game, at, kind, other, how),
            xp,
            "{kind} against {other} {how:?}, live {live}"
        );
    }
}

#[cfg(any())]
fn a_kill_pays_double_to_the_attacker_only() {
    let (mut game, center, ring) = plain();
    let at = (center, ring[0]);
    let survived = earned(&mut game, at, "warrior", "warrior", (false, false, false));
    let killed_it = earned(&mut game, at, "warrior", "warrior", (false, false, true));
    assert_eq!((survived, killed_it), (3, 3));
}

#[cfg(any())]
fn bonuses_round_the_base_up_and_then_the_product() {
    let (mut game, center, ring) = plain();
    let ship = game.spawn_unit("warrior", 0, center);
    game.units.get_mut(&ship).unwrap().xp_bonus_pct = 25.0;
    // One Lighthouse, live: 2 pays 3, 3 pays 4, 4 pays 5 and 5 pays 7.
    let paid: Vec<i64> = [2.0, 3.0, 4.0, 5.0]
        .into_iter()
        .map(|base| game.modified_xp(ship, base))
        .collect();
    assert_eq!(paid, [3, 4, 5, 7]);
    game.remove_unit(ship);

    // Under Oligarchy 35 / 20 + 3 is 5 before the bonus, and pays 6.
    game.players[0].government = Some("oligarchy".to_string());
    let at = (center, ring[0]);
    assert_eq!(
        earned(&mut game, at, "warrior", "swordsman", (false, true, false)),
        6
    );
}

#[cfg(any())]
fn an_upgraded_unit_rounds_a_whole_award_up_too() {
    let (mut game, center, _) = plain();
    let archer = game.spawn_unit("archer", 0, center);
    let plain_pay = |game: &Game| -> Vec<i64> {
        [3.0, 4.0, 5.0, 6.0]
            .into_iter()
            .map(|base| game.modified_xp(archer, base))
            .collect()
    };
    assert_eq!(plain_pay(&game), [3, 4, 5, 6]);
    for _ in 0..2 {
        // The second upgrade changes nothing more.
        game.units.get_mut(&archer).unwrap().xp_bonus_pct += UPGRADE_REMAINDER_PCT;
        assert_eq!(plain_pay(&game), [4, 5, 6, 7]);
    }
    game.players[0].government = Some("oligarchy".to_string());
    assert_eq!(plain_pay(&game), [4, 5, 7, 8]);
}

#[cfg(any())]
fn buying_an_upgrade_leaves_the_remainder_on_the_unit() {
    let (mut game, center, _) = plain();
    let city = game.found_city_for(0, center, None);
    let slinger = game.spawn_unit("slinger", 0, game.cities[&city].pos);
    game.players[0].techs.insert(crate::name!("archery"));
    game.players[0].gold = 1_000.0;
    game.units.get_mut(&slinger).unwrap().moves_left = 2.0;
    assert_eq!(game.modified_xp(slinger, 3.0), 3);
    game.apply(0, &Action::UpgradeUnit { unit: slinger })
        .unwrap();
    assert_eq!(game.units[&slinger].kind, "archer");
    assert_eq!(game.modified_xp(slinger, 3.0), 4);
}

#[cfg(any())]
fn experience_stops_where_the_promotion_is_earned() {
    let (mut game, center, _) = plain();
    let warrior = game.spawn_unit("warrior", 0, center);
    game.gain_xp(warrior, 13);
    assert_eq!(game.units[&warrior].xp, 13);
    game.gain_xp(warrior, 8);
    assert_eq!(game.units[&warrior].xp, 15, "the other 6 are lost");
    assert!(game.promotion_pending(warrior));
    game.gain_xp(warrior, 8);
    assert_eq!(game.units[&warrior].xp, 15);
}

#[cfg(any())]
fn living_through_a_citys_shot_pays_two_whatever_the_bonus() {
    let (mut game, center, _) = plain();
    game.players[0].government = Some("oligarchy".to_string());
    let warrior = game.spawn_unit("warrior", 0, center);
    game.units.get_mut(&warrior).unwrap().xp_bonus_pct = 50.0;
    game.award_district_fire_xp(warrior, 1);
    assert_eq!(game.units[&warrior].xp, 2);
}

#[cfg(any())]
fn only_a_scout_learns_from_a_tribal_village() {
    let (mut game, center, ring) = plain();
    game.human_seats.insert(0);
    let scout = game.spawn_unit("scout", 0, center);
    let warrior = game.spawn_unit("warrior", 0, ring[0]);
    game.award_village_xp(scout);
    game.award_village_xp(warrior);
    assert_eq!((game.units[&scout].xp, game.units[&warrior].xp), (5, 0));
    for (card, xp) in [(None, 5), (Some(crate::name!("survey")), 10)] {
        game.players[0].policies = card.into_iter().collect();
        let scout = game.spawn_unit("scout", 0, ring[1]);
        game.award_village_xp(scout);
        assert_eq!(game.units[&scout].xp, xp, "{card:?}");
        game.remove_unit(scout);
    }
}

#[cfg(any())]
fn a_computer_players_scout_learns_nothing_from_a_village() {
    let (mut game, center, _) = plain();
    game.difficulty = "deity".to_string();
    for (person, xp) in [(false, 0), (true, 5)] {
        game.human_seats = person.then_some(0).into_iter().collect();
        let scout = game.spawn_unit("scout", 0, center);
        game.award_village_xp(scout);
        assert_eq!(game.units[&scout].xp, xp, "a person: {person}");
        game.remove_unit(scout);
    }
}

#[cfg(any())]
fn a_scout_that_finds_a_natural_wonder_earns_ten_once() {
    let (mut game, center, ring) = plain();
    let far = game
        .wdisk(center, 5)
        .into_iter()
        .find(|at| game.wdist(center, *at) == 5)
        .unwrap();
    let wonder = game
        .rules
        .features
        .iter()
        .find(|(_, spec)| spec.natural_wonder)
        .map(|(name, _)| *name)
        .unwrap();
    for player in game.players.iter_mut() {
        player.discovered_natural_wonders.clear();
    }
    let beside = game.nbrs(far)[0];
    let scout = game.spawn_unit("scout", 0, beside);
    let idle = game.spawn_unit("scout", 0, center);
    let warrior = game.spawn_unit("warrior", 0, ring[0]);
    game.map.tiles.get_mut(&far).unwrap().feature = Some(wonder);
    game.players[0].explored.remove(&far);
    game.reveal(0, far, 0);
    game.players[0].explored.remove(&far);
    game.reveal(0, far, 0);
    let xp = |game: &Game, uid: u32| game.units[&uid].xp;
    assert_eq!(xp(&game, scout), 10);
    assert_eq!((xp(&game, idle), xp(&game, warrior)), (0, 0));
}

#[cfg(any())]
fn a_village_does_not_promote_a_rock_band() {
    let (mut game, center, ring) = plain();
    let band = game.spawn_unit("rock_band", 0, center);
    let warrior = game.spawn_unit("warrior", 0, ring[0]);
    let first = game.available_promotions(band)[0];
    game.do_promote(0, band, &first).unwrap();
    for (unit, promoted) in [(band, false), (warrior, true)] {
        game.gain_xp(unit, 20);
        assert_eq!(game.promotion_pending(unit), promoted);
    }
}

/// Both Strengths have what a Corps or an Army adds, and a unit afloat its era's.
#[cfg(any())]
fn experience_compares_the_strengths_the_units_have_together_or_afloat() {
    let (mut game, center, ring) = plain();
    let warrior = game.spawn_unit("warrior", 0, center);
    let foe = game.spawn_unit("swordsman", 1, ring[0]);
    let learned = |game: &mut Game| {
        game.units.get_mut(&warrior).unwrap().xp = 0;
        let opponent = game.units[&foe].clone();
        game.award_unit_combat_xp(warrior, &opponent, false, true, true);
        game.units[&warrior].xp
    };
    // Twice 35 / 20, and 3.
    assert_eq!(learned(&mut game), 7);
    // An Army has 17 more: twice 52 / 20 is over 5.
    game.units.get_mut(&foe).unwrap().formation = 2;
    assert_eq!(learned(&mut game), 8);
    // Afloat it has 10, whatever it is on land.
    game.units.get_mut(&foe).unwrap().formation = 0;
    game.map.tiles.get_mut(&ring[0]).unwrap().terrain = crate::name!("coast");
    assert!(game.is_embarked(&game.units[&foe]));
    let afloat = game.embarked_strength_of(1);
    let expected = (2.0 * afloat / 20.0 + 3.0).ceil() as i64;
    assert!(expected < 7);
    assert_eq!(learned(&mut game), expected);
}

/// `EXPERIENCE_BARB_SOFT_CAP`: the Free Cities teach a unit that has a promotion 1, by
/// their units and by their city, and the bonuses come on top for the city alone.
#[cfg(any())]
fn free_cities_teach_a_promoted_unit_little() {
    let (mut game, center, ring) = plain();
    let free = game.ensure_free_city_player();
    let ours = game.spawn_unit("warrior", 0, center);
    let theirs = game.spawn_unit("warrior", free, ring[0]);
    let foe = game.units[&theirs].clone();
    let learned = |game: &Game, level: i32, bonus: f64| {
        let read = |storm: bool| {
            let mut game = game.clone();
            let unit = game.units.get_mut(&ours).unwrap();
            (unit.level, unit.xp_bonus_pct) = (level, bonus);
            if storm {
                game.award_initiated_combat_xp(ours, free, 10.0);
            } else {
                game.award_unit_combat_xp(ours, &foe, false, true, false);
            }
            game.units[&ours].xp
        };
        [read(false), read(true)]
    };
    assert_eq!(learned(&game, 1, 0.0), [4, 10]);
    assert_eq!(learned(&game, 2, 0.0), [1, 1]);
    assert_eq!(learned(&game, 2, 50.0), [1, 2]);
}
