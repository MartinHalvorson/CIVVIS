//! Kept city yields across a `Produce`: what it drops and what it leaves.
//! See the `Produce` note in `Game::apply`.

use super::*;

/// Three cities for seat 0 and one for seat 1, with seat 0 to act, keeping
/// both seats' yields.
fn empire() -> (Game, [u32; 3], u32) {
    let mut game = Game::new_full(2, 30, 20, 91_171, 100, 0, false);
    let land: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && game.unit_ids_at(**pos).is_empty()
        })
        .map(|(pos, _)| *pos)
        .collect();
    let mut sites: Vec<Pos> = Vec::new();
    for pos in land {
        if sites.iter().all(|site| game.wdist(*site, pos) >= 5) {
            sites.push(pos);
        }
        if sites.len() == 4 {
            break;
        }
    }
    let ours = [
        game.found_city_for(0, sites[0], None),
        game.found_city_for(0, sites[1], None),
        game.found_city_for(0, sites[2], None),
    ];
    let theirs = game.found_city_for(1, sites[3], None);
    game.current = 0;
    game.keep_rival_yields(true);
    game.keep_own_yields(true);
    (game, ours, theirs)
}

fn kept(game: &Game) -> (Vec<u32>, Vec<u32>) {
    let keys = |held: &std::cell::RefCell<KeptDerivations>| {
        held.borrow().yields.keys().copied().collect::<Vec<_>>()
    };
    (
        keys(&game.query_memo.rival_yields),
        keys(&game.query_memo.own_yields),
    )
}

fn read_all(game: &Game, ours: [u32; 3], theirs: u32) -> Vec<Yields> {
    let mut all: Vec<Yields> = ours.iter().map(|cid| game.city_yields(*cid)).collect();
    all.push(game.city_yields(theirs));
    all
}

#[test]
fn a_produce_drops_only_its_own_city() {
    let (mut game, ours, theirs) = empire();
    let before = read_all(&game, ours, theirs);
    assert!(game.kept_luxury_split(0).is_some());
    let mut own = ours.to_vec();
    own.sort();
    assert_eq!(kept(&game), (vec![theirs], own.clone()));

    // A Warrior needs no strategic resource and places nothing.
    let warrior = Item::Unit {
        unit: crate::name!("warrior"),
    };
    game.apply(
        0,
        &Action::Produce {
            city: ours[1],
            item: warrior,
        },
    )
    .expect("every city can train a Warrior");
    let mut others = vec![ours[0], ours[2]];
    others.sort();
    assert_eq!(kept(&game), (vec![theirs], others));
    assert!(game.kept_luxury_split(0).is_some());

    // The others answer from what was kept, the producer is derived again,
    // and every answer is the one a fresh derivation gives.
    let (reused, derived) = game.rival_yields_reused();
    let after = read_all(&game, ours, theirs);
    assert_eq!(game.rival_yields_reused(), (reused + 3, derived + 1));
    let mut fresh = game.clone();
    fresh.keep_rival_yields(false);
    assert_eq!(after, read_all(&fresh, ours, theirs));
    assert_eq!(after[0], before[0]);
    assert_eq!(after[2], before[2]);
    assert_eq!(after[3], before[3]);
}

#[test]
fn a_produce_that_takes_from_the_stockpile_drops_every_own_city() {
    let (mut game, ours, theirs) = empire();
    // Every technology and a deep stockpile of every strategic resource, so
    // some unit the city can train takes from it when it is queued.
    let techs: Vec<Name> = game.rules.techs.keys().copied().collect();
    game.players[0].techs.extend(techs);
    let mut needing: Vec<(Name, Name)> = game
        .rules
        .units
        .iter()
        .filter_map(|(unit, spec)| Some((*unit, spec.requires_resource?)))
        .collect();
    needing.sort();
    for (_, resource) in &needing {
        game.players[0].strategic_resources.insert(*resource, 500.0);
    }
    game.board_written();
    let (unit, resource) = needing
        .into_iter()
        .find(|(unit, _)| game.can_produce(0, ours[1], &Item::Unit { unit: *unit }))
        .expect("some unit that takes a strategic resource can be trained");
    read_all(&game, ours, theirs);
    let stock = game.players[0].strategic_resources[&resource];
    game.apply(
        0,
        &Action::Produce {
            city: ours[1],
            item: Item::Unit { unit },
        },
    )
    .expect("the city can train it");
    assert!(
        game.players[0].strategic_resources[&resource] < stock,
        "{} took nothing from the stockpile",
        unit.as_str()
    );
    assert_eq!(kept(&game), (vec![theirs], vec![]));
}

/// Grants convert local production. The science changes but the Campus
/// and the amenities the empire shares do not.
#[test]
fn research_grants_change_only_the_producer_in_both_directions() {
    let (mut game, ours, theirs) = empire();
    let city = ours[1];
    install_test_district(&mut game, city, "campus");
    game.board_written();
    game.audit_rival_yields(true);
    let idle = read_all(&game, ours, theirs);
    let grants = Item::Project {
        project: crate::name!("campus_research_grants"),
    };
    let warrior = Item::Unit {
        unit: crate::name!("warrior"),
    };
    for (item, running) in [(grants, true), (warrior, false)] {
        game.apply(0, &Action::Produce { city, item }).unwrap();
        let mut others = vec![ours[0], ours[2]];
        others.sort();
        assert_eq!(kept(&game), (vec![theirs], others));
        {
            let own = game.query_memo.own_yields.borrow();
            assert!(!own.plans.contains_key(&city));
            assert!(own.district_yields.contains_key(&city));
            assert!(own.luxuries.contains_key(&0));
            assert!(own.luxury_names.contains_key(&0));
        }
        let after = read_all(&game, ours, theirs);
        assert_eq!(after[1].science > idle[1].science, running);
        let mut fresh = game.clone();
        fresh.keep_rival_yields(false);
        assert_eq!(after, read_all(&fresh, ours, theirs));
    }
}

/// A powered Factory reaches its neighbours. Carnival can shift the
/// luxury split. Check both the new project and the one it replaces.
#[test]
fn starting_or_stopping_power_or_amenities_drops_every_own_city() {
    for (district, project) in [
        ("industrial_zone", "industrial_zone_logistics"),
        ("street_carnival", "carnival"),
    ] {
        let (mut game, ours, theirs) = empire();
        game.players[0].civ = "Brazil".into();
        let city = ours[1];
        install_test_district(&mut game, city, district);
        game.board_written();
        for item in [
            Item::Project {
                project: Name::new(project),
            },
            Item::Unit {
                unit: crate::name!("warrior"),
            },
        ] {
            read_all(&game, ours, theirs);
            assert!(game.kept_luxury_split(0).is_some());
            game.apply(0, &Action::Produce { city, item }).unwrap();
            assert_eq!(kept(&game), (vec![theirs], vec![]), "{project}");
            assert!(game.kept_luxury_split(0).is_none());
        }
    }
}
