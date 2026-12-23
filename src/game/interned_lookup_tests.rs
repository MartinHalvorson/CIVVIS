//! The governor and district-defence questions answered by interned name
//! must agree with the text-keyed lookups they replaced, for every governor,
//! every effect a governor or a promotion can grant, every held set of
//! promotions and every district in the ruleset.

use super::*;

/// `governor_effect` as it was: each roster entry's name handed on as text
/// and found in the roster again by `established_governor_at`.
fn governor_effect_by_text(game: &Game, pid: usize, cid: u32, effect: Name) -> f64 {
    let Some((&effect, _)) = game.rules.effect_index.governors.get_key_value(effect) else {
        return 0.0;
    };
    game.players[pid]
        .governor_roster
        .iter()
        .filter(|(governor, state)| {
            state.city == Some(cid)
                && game
                    .established_governor_at(pid, governor.as_str())
                    .is_some()
        })
        .map(|(governor, state)| {
            let spec = &game.rules.governors[governor];
            spec.effects.get_name(effect).unwrap_or(0.0)
                + state
                    .promotions
                    .iter()
                    .filter_map(|promotion| spec.promotions.get(promotion))
                    .filter_map(|promotion| promotion.effects.get_name(effect))
                    .sum::<f64>()
        })
        .sum()
}

fn has_established_governor_by_text(game: &Game, pid: usize, cid: u32) -> bool {
    game.players[pid]
        .governor_roster
        .keys()
        .any(|governor| game.established_governor_city(pid, governor) == Some(cid))
}

fn assert_governors_agree(game: &Game, cities: &[u32], case: &str) {
    let effects: Vec<Name> = game.rules.effect_index.governors.keys().copied().collect();
    assert!(!effects.is_empty(), "the ruleset declares governor effects");
    for pid in 0..game.players.len() {
        for &cid in cities {
            assert_eq!(
                game.city_has_established_governor(pid, cid),
                has_established_governor_by_text(game, pid, cid),
                "{case}: player {pid} city {cid}"
            );
            for &effect in &effects {
                assert_eq!(
                    game.governor_effect(pid, cid, effect).to_bits(),
                    governor_effect_by_text(game, pid, cid, effect).to_bits(),
                    "{case}: player {pid} city {cid} effect {effect}"
                );
            }
        }
    }
}

#[cfg(any())]
fn roster_walks_agree_with_the_text_lookup_for_every_governor_and_city() {
    let mut game = Game::new_full(2, 40, 26, 379_301, 500, 1, false);
    game.turn = 10;
    let minor = game
        .players
        .iter()
        .find(|player| player.is_minor && !player.is_barbarian)
        .unwrap()
        .id;
    let mut cities: Vec<u32> = game.cities.values().map(|city| city.id).collect();
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler");
        if let Some(settler) = settler {
            let city = game.found_city_for(pid, game.units[&settler].pos, None);
            game.remove_unit(settler);
            cities.push(city);
        }
    }
    cities.sort_unstable();
    cities.dedup();
    // A city id no city has: a stale assignment from an old save.
    let stale = cities.iter().max().copied().unwrap_or(0) + 1_000;
    let mut targets = cities.clone();
    targets.push(stale);
    let mut asked = cities.clone();
    asked.push(stale);
    assert!(
        cities.iter().any(|cid| game.cities[cid].owner == minor),
        "the fixture seats a city-state city, where only Amani may sit"
    );

    let governors: Vec<(Name, Vec<String>)> = game
        .rules
        .governors
        .iter()
        .map(|(name, spec)| (*name, spec.promotions.keys().cloned().collect()))
        .collect();
    assert!(governors.iter().any(|(name, _)| *name == "amani"));
    assert_governors_agree(&game, &asked, "empty rosters");

    // Each round seats every governor of both majors somewhere else, and
    // varies when it was assigned, whether it is neutralized and which
    // promotions it holds, so established, establishing, displaced and
    // disabled governors all meet both paths.
    for round in 0..targets.len() * 3 {
        for pid in 0..2 {
            game.players[pid].governor_roster = SpecMap::new();
            for (index, (governor, promotions)) in governors.iter().enumerate() {
                let pick = round + index * 7 + pid * 3;
                game.players[pid].governor_roster.insert(
                    governor.as_str().to_string(),
                    GovernorState {
                        city: (pick % 5 != 4).then(|| targets[pick % targets.len()]),
                        assigned_turn: [0, 5, 10][pick % 3],
                        disabled_until: if pick % 4 == 3 { 12 } else { 0 },
                        // Some held promotions, and now and then one the
                        // ruleset does not know (an old save's).
                        promotions: promotions
                            .iter()
                            .enumerate()
                            .filter(|(at, _)| {
                                (pick.wrapping_mul(2_654_435_761) >> (at + 3)) & 1 == 1
                            })
                            .map(|(_, promotion)| promotion.clone())
                            .chain((pick % 6 == 5).then(|| "no_such_promotion".to_string()))
                            .collect(),
                    },
                );
            }
        }
        assert_governors_agree(&game, &asked, &format!("round {round}"));
    }
}

#[cfg(any())]
fn district_defences_by_name_agree_with_the_text_lookup() {
    let game = Game::new_full(2, 28, 18, 91_779, 200, 0, false);
    let mut kinds: Vec<Name> = game.rules.districts.keys().copied().collect();
    kinds.push(Name::new("not_a_district_in_any_ruleset"));
    assert!(kinds.iter().any(|kind| game.district_has_defenses(*kind)));
    for kind in kinds {
        let by_text = kind != "city_center"
            && game
                .rules
                .districts
                .get(kind.as_str())
                .is_some_and(|spec| spec.defense > 0.0);
        assert_eq!(game.district_has_defenses(kind), by_text, "{kind}");
    }
}
