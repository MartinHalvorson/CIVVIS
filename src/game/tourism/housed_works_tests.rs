//! [`Game::housed_great_works_with_extra`] prices each slot once and skips
//! passes that cannot change what is housed, and
//! [`Game::great_work_slots`] passes over buildings with no slots. Both must
//! answer exactly as the plain versions kept here as the reference, on boards
//! with more works than slots, fewer, and exactly as many; with idle and
//! pillaged buildings, whose slots are open like any other; in the modern era, where a city's own buildings change its
//! multiplier; and with a work about to be added.
use super::*;

// The slot list as `main` built it before this change.
fn reference_slots(game: &Game, pid: usize) -> Vec<(u32, String)> {
    let mut slots = Vec::new();
    for city in game.cities.values().filter(|city| city.owner == pid) {
        if game.city_has_palace(city) {
            for (kind, count) in &game.rules.buildings["palace"].great_work_slots {
                slots.extend(std::iter::repeat_n(
                    (city.id, kind.clone()),
                    (*count).max(0) as usize,
                ));
            }
        }
        for building in &city.buildings {
            for (kind, count) in &game.rules.buildings[building].great_work_slots {
                slots.extend(std::iter::repeat_n(
                    (city.id, kind.clone()),
                    (*count).max(0) as usize,
                ));
            }
        }
        for wonder in city.wonders.keys() {
            for (kind, count) in &game.rules.wonders[wonder].great_work_slots {
                slots.extend(std::iter::repeat_n(
                    (city.id, kind.clone()),
                    (*count).max(0) as usize,
                ));
            }
        }
    }
    slots
}

// The allocation as `main` ran it before this change.
fn reference_housing(
    game: &Game,
    pid: usize,
    extra: Option<(&str, usize)>,
) -> BTreeMap<u32, BTreeMap<String, usize>> {
    let slots = reference_slots(game, pid);
    let mut housed = BTreeMap::<u32, BTreeMap<String, usize>>::new();
    let mut available = BTreeMap::<String, usize>::new();
    for (kind, counter) in GREAT_WORK_COUNTERS {
        let count = game.players[pid]
            .counters
            .get(counter)
            .copied()
            .unwrap_or(0)
            .max(0) as usize;
        available.insert(kind.to_string(), count);
    }
    let named_total = available.values().sum::<usize>();
    if named_total == 0 {
        // Pre-named-Great-Person saves represented each generic Artist as
        // three works that matched the slots available at the time.
        let legacy = game.players[pid]
            .gp_claimed
            .get("artist")
            .copied()
            .unwrap_or(0)
            .max(0) as usize
            * 3;
        if legacy > 0 {
            let mut ranked_slots: Vec<(usize, &(u32, String))> = slots
                .iter()
                .enumerate()
                // Legacy generic Artists predate the universal Palace
                // slot model and filled typed cultural-building slots.
                .filter(|(_, (_, kind))| kind != "any")
                .collect();
            ranked_slots.sort_by_shared(
                |(left_index, (left_city, left_kind)), (right_index, (right_city, right_kind))| {
                    let left_value = game.great_work_tourism(pid, left_kind)
                        * game.great_work_local_multiplier(&game.cities[left_city], left_kind);
                    let right_value = game.great_work_tourism(pid, right_kind)
                        * game.great_work_local_multiplier(&game.cities[right_city], right_kind);
                    right_value
                        .partial_cmp(&left_value)
                        .unwrap_or(std::cmp::Ordering::Equal)
                        .then_with(|| left_city.cmp(right_city))
                        .then_with(|| left_index.cmp(right_index))
                },
            );
            let mut occupied: BTreeSet<usize> = ranked_slots
                .iter()
                .take(legacy)
                .map(|(index, _)| *index)
                .collect();
            for (_, (city, slot_kind)) in ranked_slots.into_iter().take(legacy) {
                *housed
                    .entry(*city)
                    .or_default()
                    .entry(slot_kind.clone())
                    .or_insert(0) += 1;
            }
            if let Some((work, count)) = extra {
                let compatible =
                    |slot: &str| work == slot || (work == "religious_art" && slot == "art");
                for _ in 0..count {
                    let destination = slots
                        .iter()
                        .enumerate()
                        .find(|(index, (_, slot))| !occupied.contains(index) && compatible(slot))
                        .or_else(|| {
                            slots.iter().enumerate().find(|(index, (_, slot))| {
                                !occupied.contains(index) && slot == "any"
                            })
                        });
                    let Some((index, (city, _))) = destination else {
                        break;
                    };
                    occupied.insert(index);
                    *housed
                        .entry(*city)
                        .or_default()
                        .entry(work.to_string())
                        .or_insert(0) += 1;
                }
            }
            return housed;
        }
    }
    if let Some((kind, count)) = extra {
        *available.entry(kind.to_string()).or_insert(0) += count;
    }

    let mut used = BTreeSet::<usize>::new();
    for (work, slot_kind) in [
        ("relic", "relic"),
        ("music", "music"),
        ("religious_art", "religious_art"),
        ("religious_art", "art"),
        ("art", "art"),
        ("artifact", "artifact"),
        ("writing", "writing"),
    ] {
        let mut candidates: Vec<usize> = slots
            .iter()
            .enumerate()
            .filter(|(index, (_, slot))| !used.contains(index) && slot == slot_kind)
            .map(|(index, _)| index)
            .collect();
        candidates.sort_by_shared(|left, right| {
            let left_city = &game.cities[&slots[*left].0];
            let right_city = &game.cities[&slots[*right].0];
            game.great_work_local_multiplier(right_city, work)
                .partial_cmp(&game.great_work_local_multiplier(left_city, work))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| slots[*left].0.cmp(&slots[*right].0))
                .then_with(|| left.cmp(right))
        });
        let count = available.get(work).copied().unwrap_or(0);
        for index in candidates.into_iter().take(count) {
            used.insert(index);
            *housed
                .entry(slots[index].0)
                .or_default()
                .entry(work.to_string())
                .or_insert(0) += 1;
            *available.get_mut(work).unwrap() -= 1;
        }
    }

    let mut any_slots: Vec<usize> = slots
        .iter()
        .enumerate()
        .filter(|(index, (_, slot))| !used.contains(index) && slot == "any")
        .map(|(index, _)| index)
        .collect();
    any_slots.sort_by_key_shared(|index| (slots[*index].0, *index));
    for index in any_slots {
        let city = &game.cities[&slots[index].0];
        let best = available
            .iter()
            .filter(|(kind, count)| **count > 0 && *kind != "artifact")
            .max_by(|(left, _), (right, _)| {
                let left_value = game.great_work_tourism(pid, left)
                    * game.great_work_local_multiplier(city, left);
                let right_value = game.great_work_tourism(pid, right)
                    * game.great_work_local_multiplier(city, right);
                left_value
                    .partial_cmp(&right_value)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| right.cmp(left))
            })
            .map(|(kind, _)| kind.clone());
        let Some(kind) = best else { break };
        *available.get_mut(&kind).unwrap() -= 1;
        *housed.entry(city.id).or_default().entry(kind).or_insert(0) += 1;
    }
    housed
}

/// Four cities of seat 0 and one of seat 1. The capital holds a Palace, an
/// active Theater Square and Holy Site full of slotted buildings, the
/// Hermitage and St. Basil's (which changes a Relic's multiplier); the second
/// city a Theater Square with a pillaged Art Museum and a Temple whose Holy
/// Site was never built; the third a Government Plaza with two any-kind
/// buildings and the Apadana; the fourth only buildings with no slots.
fn museum_towns(seed: u64) -> (Game, Vec<u32>) {
    let mut game = Game::new_full(2, 24, 16, seed, 40, 0, false);
    let positions: Vec<Pos> = game.map.tiles.keys().copied().collect();
    let at = |share: usize| positions[share * positions.len() / 12];
    let cities: Vec<u32> = [(0, 1), (0, 4), (0, 7), (0, 10), (1, 6)]
        .into_iter()
        .map(|(pid, share)| game.found_city_for(pid, at(share), None))
        .collect();
    let build = |game: &mut Game, city: u32, names: &[&str]| {
        for name in names {
            game.cities
                .get_mut(&city)
                .unwrap()
                .buildings
                .push(Name::new(name));
        }
    };
    let wonder = |game: &mut Game, city: u32, name: &str| {
        let center = game.cities[&city].pos;
        game.cities
            .get_mut(&city)
            .unwrap()
            .wonders
            .insert(Name::new(name), center);
    };
    install_test_district(&mut game, cities[0], "theater_square");
    install_test_district(&mut game, cities[0], "holy_site");
    build(
        &mut game,
        cities[0],
        &[
            "amphitheater",
            "art_museum",
            "broadcast_center",
            "film_studio",
            "temple",
            "cathedral",
            "monument",
        ],
    );
    wonder(&mut game, cities[0], "hermitage");
    wonder(&mut game, cities[0], "st_basils_cathedral");
    install_test_district(&mut game, cities[1], "theater_square");
    build(
        &mut game,
        cities[1],
        &[
            "amphitheater",
            "archaeological_museum",
            "art_museum",
            "temple",
        ],
    );
    game.cities
        .get_mut(&cities[1])
        .unwrap()
        .pillaged_buildings
        .insert(Name::new("art_museum"));
    install_test_district(&mut game, cities[2], "government_plaza");
    build(
        &mut game,
        cities[2],
        &["national_history_museum", "queens_bibliotheque"],
    );
    wonder(&mut game, cities[2], "apadana");
    build(&mut game, cities[3], &["monument", "granary"]);
    install_test_district(&mut game, cities[4], "theater_square");
    build(&mut game, cities[4], &["amphitheater", "art_museum"]);
    (game, cities)
}

const KINDS: [&str; 6] = [
    "writing",
    "art",
    "religious_art",
    "artifact",
    "music",
    "relic",
];

// Whether a deal's works fit, as it was asked with a text for every slot.
fn reference_fit(game: &Game, pid: usize, change: &BTreeMap<&str, i32>) -> bool {
    let after =
        |kind: &str| game.great_work_inventory(pid, kind) + change.get(kind).copied().unwrap_or(0);
    let mut typed = BTreeMap::<String, i32>::new();
    for (_, slot) in reference_slots(game, pid) {
        *typed.entry(slot).or_insert(0) += 1;
    }
    let slots = |kind: &str| typed.get(kind).copied().unwrap_or(0);
    let art = after("art") + after("religious_art");
    if art < 0 {
        return false;
    }
    let mut overflow = (art - slots("art") - slots("religious_art")).max(0);
    for kind in ["writing", "artifact", "music", "relic"] {
        if after(kind) < 0 {
            return false;
        }
        let over = (after(kind) - slots(kind)).max(0);
        if kind == "artifact" && over > 0 {
            return false;
        }
        overflow += over;
    }
    overflow <= slots("any")
}

fn assert_same_fit(game: &Game, pid: usize, label: &str) {
    let mut changes = vec![BTreeMap::new()];
    for (at, kind) in KINDS.into_iter().enumerate() {
        for count in [-9, -1, 1, 2, 9] {
            changes.push(BTreeMap::from([(kind, count)]));
            changes.push(BTreeMap::from([(kind, count), (KINDS[(at + 1) % 6], 1)]));
        }
    }
    for change in changes {
        let ask = || game.great_works_fit_after(pid, |kind| change.get(kind).copied().unwrap_or(0));
        let fit = reference_fit(game, pid, &change);
        assert_eq!(ask(), fit, "seat {pid}, {change:?}, {label}");
        let _memo = game.query_memo();
        assert_eq!(
            [ask(), ask()],
            [fit; 2],
            "kept, seat {pid}, {change:?}, {label}"
        );
    }
}

fn assert_same_housing(game: &Game, label: &str) {
    for pid in 0..2 {
        assert_eq!(
            game.great_work_slots(pid),
            reference_slots(game, pid),
            "slots, seat {pid}, {label}"
        );
        assert_same_fit(game, pid, label);
        let mut extras: Vec<Option<(&str, usize)>> = vec![None];
        for kind in KINDS {
            for count in [1, 3, 9] {
                extras.push(Some((kind, count)));
            }
        }
        for extra in extras {
            assert_eq!(
                game.housed_great_works_with_extra(pid, extra),
                reference_housing(game, pid, extra),
                "seat {pid}, extra {extra:?}, {label}"
            );
        }
    }
}

#[test]
fn great_work_housing_answers_as_before_on_every_board() {
    // Works granted a round at a time, so the boards run from no works,
    // through fewer works than slots, past exactly as many, to far more.
    let rounds: [[usize; 6]; 5] = [
        [0, 0, 0, 0, 0, 1],
        [1, 1, 1, 1, 1, 1],
        [1, 3, 0, 2, 0, 2],
        [2, 4, 1, 3, 2, 4],
        [6, 9, 5, 7, 6, 9],
    ];
    for modern in [false, true] {
        let (mut game, cities) = museum_towns(51_917);
        game.world_era = if modern { 5 } else { 0 };
        // A legacy save's generic Artists, before any named work exists.
        game.players[0].gp_claimed.insert("artist".to_string(), 2);
        assert_same_housing(&game, &format!("legacy artists, modern {modern}"));
        game.players[0].gp_claimed.clear();
        assert_same_housing(&game, &format!("no works, modern {modern}"));
        let mut era = 0;
        for (round, counts) in rounds.iter().enumerate() {
            for (kind, count) in KINDS.into_iter().zip(counts) {
                for _ in 0..*count {
                    era += 1;
                    for pid in 0..2 {
                        game.grant_great_work(pid, kind, era % 8, "a creator");
                    }
                }
            }
            let label = format!("round {round}, modern {modern}");
            assert_same_housing(&game, &label);
            let _memo = game.query_memo();
            assert_same_housing(&game, &format!("{label}, in a memo scope"));
        }
        let housed = game.housed_great_works_with_extra(0, None);
        assert!(
            housed.len() >= 3,
            "works should spread over the capital, the museum town and the plaza: {housed:?}"
        );
        assert!(
            !housed.contains_key(&cities[3]),
            "the fourth city has no slots"
        );
    }
}

/// ★ Any two Theater Squares pillaged between two reads change the seat's
/// great-work slot and housing keys. The pillage flag sits at bit 56 of its fold step,
/// and a fold that only multiplied carried each flag's difference upward
/// alone, so about one pair in 256 cancelled and the slots kept from before
/// both were pillaged answered after.
#[test]
fn any_two_pillaged_theater_squares_change_the_slot_key() {
    let (mut game, cities) = museum_towns(51_917);
    let _shared_rules = Arc::clone(&game.rules);
    let taken: BTreeSet<Pos> = game
        .cities
        .values()
        .flat_map(|city| {
            std::iter::once(city.pos).chain(city.districts.iter().map(|(_, &pos)| pos))
        })
        .collect();
    let squares: Vec<Pos> = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|pos| !taken.contains(pos))
        .take(64)
        .collect();
    let theater = Name::new("theater_square");
    for &pos in &squares {
        game.cities
            .get_mut(&cities[0])
            .unwrap()
            .districts
            .insert(theater, pos);
    }
    let keys = |game: &Game| {
        let slots = game.gw_slots_board_key(0).expect("the seat has a slot key");
        let housed = game
            .housed_gw_board_key(0, [0; 6], 0)
            .expect("the seat has a housing key");
        (slots, housed)
    };
    let (slots_before, housed_before) = keys(&game);
    let set_pillaged = |game: &mut Game, pos: Pos, pillaged: bool| {
        game.map.tiles.get_mut(&pos).unwrap().pillaged = pillaged;
    };
    for (i, &first) in squares.iter().enumerate() {
        for &second in &squares[i + 1..] {
            set_pillaged(&mut game, first, true);
            set_pillaged(&mut game, second, true);
            let (slots, housed) = keys(&game);
            assert!(
                slots != slots_before && housed != housed_before,
                "Theater Squares at {first:?} and {second:?} pillaged together"
            );
            set_pillaged(&mut game, first, false);
            set_pillaged(&mut game, second, false);
        }
    }
}

/// The two slots of Giovanni de' Medici's Bank were in what the slots are kept under and
/// not in what the placing is. Two copies of a board that had written to its cities as
/// often shared one placing, with his slots or without: 1 of 260 whole games (2026-12-27).
#[test]
fn a_kept_placing_follows_the_bank_of_a_medici() {
    let (mut game, cities) = museum_towns(51_918);
    let music = "great_work:music".to_string();
    game.players[0].counters.insert(music, 90);
    let housed = [0, 2, 0].map(|works| {
        let mut board = game.clone();
        let city = board.cities.get_mut(&cities[3]).unwrap();
        city.buildings.push(crate::name!("bank"));
        city.keepsakes.bank_works = works;
        let housed = board.housed_great_works(0);
        assert_eq!(*housed, board.housed_great_works_uncached(0), "{works}");
        housed
            .values()
            .flat_map(|city| city.values())
            .sum::<usize>()
    });
    assert_eq!(housed[1], housed[0] + 2);
}
