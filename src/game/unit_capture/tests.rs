use super::super::combat_scenarios::controlled_game;
use super::*;

/// The two units of `(civ, kind)` beside each other, at war: ours first.
fn face_off(ours: (&str, &str), theirs: (&str, &str)) -> (Game, u32, u32, Pos) {
    let (mut g, target, ring) = controlled_game(3_144);
    g.players[0].civ = ours.0.to_string();
    g.players[1].civ = theirs.0.to_string();
    if ours.1 == "sea_dog" || theirs.1 == "sea_dog" {
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("coast");
        }
    }
    let uid = g.spawn_unit(ours.1, 0, ring[0]);
    let foe = g.spawn_unit(theirs.1, 1, target);
    g.at_war.insert(pair(0, 1));
    (g, uid, foe, target)
}

/// What the first unit makes of the second, and the odds.
fn odds(ours: (&str, &str), theirs: (&str, &str)) -> Option<(String, i64)> {
    let (g, uid, foe, _) = face_off(ours, theirs);
    g.prisoner_odds(&g.units[&uid], &g.units[&foe])
        .map(|(kind, odds)| (kind.to_string(), odds))
}

fn builder(odds: i64) -> Option<(String, i64)> {
    Some(("builder".to_string(), odds))
}

/// Previews of `civvis-t12-20261224T195337Z` and of a game against Montezuma,
/// `civvis-t12-20261222T152134Z`. They print 69 for 8 points and 42 for -3.
#[cfg(any())]
fn an_eagle_warrior_makes_builders_and_can_be_made_one() {
    let eagle = ("Aztec", "eagle_warrior");
    assert_eq!(odds(eagle, ("Rome", "warrior")), builder(69));
    assert_eq!(odds(eagle, ("Rome", "scout")), builder(94));
    assert_eq!(odds(eagle, ("Rome", "horseman")), builder(30));
    assert_eq!(odds(("Khmer", "archer"), eagle), builder(42));
    assert_eq!(odds(("Khmer", "horseman"), eagle), builder(69));
    assert_eq!(odds(("Khmer", "courser"), eagle), builder(94));
    assert_eq!(odds(eagle, ("Rome", "settler")), None);
    assert_eq!(odds(("Khmer", "archer"), ("Rome", "warrior")), None);

    let (mut g, uid, foe, _) = face_off(eagle, ("Rome", "warrior"));
    g.players[1].is_barbarian = true;
    assert_eq!(g.prisoner_odds(&g.units[&uid], &g.units[&foe]), None);
    // Free Cities have both marks.
    g.players[1].is_free_city = true;
    assert!(g.prisoner_odds(&g.units[&uid], &g.units[&foe]).is_some());
    // Barbarians can make a Builder of an Eagle Warrior.
    assert!(g.prisoner_odds(&g.units[&foe], &g.units[&uid]).is_some());
}

/// Its Bombard Strength of 35 counts for a Catapult, and a Galley, a Bomber or
/// one that escorts another takes nobody on land.
#[cfg(any())]
fn a_capture_goes_by_the_best_strength_and_needs_the_same_domain() {
    let eagle = ("Aztec", "eagle_warrior");
    assert_eq!(odds(("Rome", "catapult"), eagle), builder(67));
    assert_eq!(odds(("Rome", "galley"), eagle), None);
    assert_eq!(odds(("Rome", "bomber"), eagle), None);
    assert_eq!(odds(("Rome", "archer"), ("England", "sea_dog")), None);

    let (mut g, uid, foe, _) = face_off(eagle, ("Rome", "warrior"));
    let from = g.units[&uid].pos;
    let builder = g.spawn_unit("builder", 0, from);
    g.units.get_mut(&uid).unwrap().linked_to = Some(builder);
    assert_eq!(g.prisoner_odds(&g.units[&uid], &g.units[&foe]), None);
}

/// The roll is 0 to 99 and may equal the odds: 50 takes 51 in 100.
#[cfg(any())]
fn equals_are_taken_a_little_more_than_half_the_time() {
    let (mut g, uid, foe, _) = face_off(("Mongolia", "courser"), ("Rome", "courser"));
    let (ours, theirs) = (g.units[&uid].clone(), g.units[&foe].clone());
    let taken = (0..20_000)
        .filter(|_| g.takes_prisoner(&ours, &theirs).is_some())
        .count();
    assert!((10_000..10_400).contains(&taken), "{taken}");
}

/// The previews of nine games of Genghis Khan's.
#[cfg(any())]
fn genghis_khan_captures_cavalry_with_cavalry() {
    let taken = |ours: &str, theirs: &str| odds(("Mongolia", ours), ("Rome", theirs));
    let whole = |kind: &str, odds: i64| Some((kind.to_string(), odds));
    assert_eq!(taken("courser", "courser"), whole("courser", 50));
    assert_eq!(taken("tank", "cavalry"), whole("cavalry", 100));
    assert_eq!(taken("keshig", "cuirassier"), whole("cuirassier", 2));
    assert_eq!(taken("keshig", "keshig"), whole("keshig", 75));
    assert_eq!(taken("swordsman", "courser"), None);
    assert_eq!(taken("courser", "pikeman"), None);
    assert_eq!(odds(("Rome", "courser"), ("Mongolia", "courser")), None);

    // The preview of a Cuirassier on an Army of them says 7.
    let (mut g, uid, foe, _) = face_off(("Mongolia", "cuirassier"), ("Rome", "cuirassier"));
    g.units.get_mut(&foe).unwrap().formation = 2;
    let odds_now = |g: &Game| g.prisoner_odds(&g.units[&uid], &g.units[&foe]).unwrap().1;
    assert_eq!(odds_now(&g), 7);
    g.units.get_mut(&uid).unwrap().formation = 2;
    assert_eq!(odds_now(&g), 50);

    std::sync::Arc::make_mut(&mut g.observed_leader_types).insert(0, "LEADER_KUBLAI_KHAN".into());
    assert_eq!(g.prisoner_odds(&g.units[&uid], &g.units[&foe]), None);
}

/// `civvis-t9-20261203T004851Z` t161: a Tank beat a Cavalry at (31, 15), which
/// stood there in the next frame as ours, with 25 hit points and no movement.
#[cfg(any())]
fn a_captured_cavalry_stands_where_it_was_beaten() {
    let (mut g, uid, foe, target) = face_off(("Mongolia", "tank"), ("Rome", "cavalry"));
    let from = g.units[&uid].pos;
    g.units.get_mut(&foe).unwrap().hp = 1;
    g.do_attack(0, uid, target).unwrap();
    assert!(!g.units.contains_key(&foe));
    let taken = g
        .units
        .values()
        .find(|unit| unit.kind == "cavalry")
        .expect("the odds are 100%");
    assert_eq!((taken.owner, taken.pos), (0, target));
    assert_eq!((taken.hp, taken.moves_left, taken.level), (25, 0.0, 1));
    assert_eq!(g.units[&uid].pos, from, "the tile is taken");
}

/// The same game against Montezuma, t71: a Horseman struck an Eagle Warrior at
/// (49, 31), and a Builder of ours stood there with no movement.
#[cfg(any())]
fn whoever_beats_an_eagle_warrior_can_have_a_builder_of_it() {
    let (mut g, uid, foe, target) = face_off(("Khmer", "field_cannon"), ("Aztec", "eagle_warrior"));
    g.units.get_mut(&foe).unwrap().hp = 1;
    g.do_ranged(0, uid, target).unwrap();
    let taken: Vec<_> = g
        .units
        .values()
        .filter(|unit| unit.id != uid)
        .map(|unit| (unit.owner, unit.kind.to_string(), unit.pos, unit.moves_left))
        .collect();
    assert_eq!(taken, vec![(0, "builder".to_string(), target, 0.0)]);
}

/// A Battleship of Gilgamesh's on a Sea Dog: 100%, for 70 against 40.
#[cfg(any())]
fn a_sea_dog_takes_ships_and_can_be_taken_by_one() {
    let dog = ("England", "sea_dog");
    let whole = |kind: &str, odds: i64| Some((kind.to_string(), odds));
    assert_eq!(odds(("Sumeria", "battleship"), dog), whole("sea_dog", 100));
    assert_eq!(odds(dog, ("Rome", "frigate")), whole("frigate", 75));
    assert_eq!(odds(("Rome", "frigate"), ("Rome", "caravel")), None);
}

/// Units by owner and kind.
type Named = Vec<(usize, String)>;

/// What stands on `target` and beside it, but for our attacker.
fn around(g: &Game, uid: u32, target: Pos) -> (Named, Named) {
    let named = |on: bool| {
        let units = g.units.values();
        let mut named: Named = units
            .filter(|unit| unit.id != uid && (unit.pos == target) == on)
            .map(|unit| (unit.owner, unit.kind.to_string()))
            .collect();
        named.sort();
        named
    };
    (named(true), named(false))
}

/// A captured unit that cannot stand where it was beaten is lost.
#[cfg(any())]
fn no_captured_unit_shares_its_tile_with_an_enemy() {
    let ours = |kind: &str| (0, kind.to_string());

    // The Settler the Cavalry stood guard over is in its way. The Tank takes it.
    let (mut g, uid, foe, target) = face_off(("Mongolia", "tank"), ("Rome", "cavalry"));
    g.spawn_unit("settler", 1, target);
    g.units.get_mut(&foe).unwrap().hp = 1;
    g.do_attack(0, uid, target).unwrap();
    let (on, beside) = around(&g, uid, target);
    assert_eq!(g.units[&uid].pos, target);
    assert_eq!(on, [ours("settler")]);
    assert!(beside.is_empty());

    // A shot leaves the Settler where it is, and no Builder is made.
    let (mut g, uid, foe, target) = face_off(("Khmer", "field_cannon"), ("Aztec", "eagle_warrior"));
    g.spawn_unit("settler", 1, target);
    g.units.get_mut(&foe).unwrap().hp = 1;
    g.do_ranged(0, uid, target).unwrap();
    let (on, beside) = around(&g, uid, target);
    assert_eq!(on, [(1, "settler".to_string())]);
    assert!(beside.is_empty());

    // One that moves in takes the Settler.
    let (mut g, uid, foe, target) = face_off(("Khmer", "tank"), ("Aztec", "eagle_warrior"));
    g.spawn_unit("settler", 1, target);
    g.units.get_mut(&foe).unwrap().hp = 1;
    g.do_attack(0, uid, target).unwrap();
    assert_eq!(g.units[&uid].pos, target);
    let (on, beside) = around(&g, uid, target);
    assert_eq!(on, [ours("settler")]);
    assert!(beside.is_empty());

    // At sea a Builder needs the technology that lets it embark.
    for sails in [false, true] {
        let (mut g, uid, foe, target) =
            face_off(("Khmer", "field_cannon"), ("Aztec", "eagle_warrior"));
        g.map.tiles.get_mut(&target).unwrap().terrain = crate::name!("coast");
        if sails {
            g.players[0].techs.insert(crate::name!("sailing"));
        }
        g.units.get_mut(&foe).unwrap().hp = 1;
        g.do_ranged(0, uid, target).unwrap();
        let (on, _) = around(&g, uid, target);
        assert_eq!(on.len(), usize::from(sails));
    }
}
