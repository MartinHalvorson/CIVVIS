use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::VictoryTarget;

#[test]
fn diplomat_founds_for_the_mahabodhi_is_opt_in() {
    opt_in_off_in_both_controllers("diplomat-founds-for-the-mahabodhi", |ai| {
        ai.diplomat_founds_for_the_mahabodhi
    });
}

fn board() -> Game {
    let mut g = Game::new_full(6, 60, 40, 936_811, 650, 0, false);
    g.difficulty = "deity".into();
    g.turn = 1;
    g
}

/// The seat takes the Religion target on its first turn and gives it back
/// once the turn limit of the loan has passed.
#[test]
fn a_diplomatic_seat_plays_the_religion_opening_then_returns() {
    let mut g = board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);

    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Diplomacy), "off");

    ai.enable_diplomat_founds_for_the_mahabodhi();
    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Religion));

    g.turn = LOAN_LAST_TURN;
    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Religion), "held");

    g.turn = LOAN_LAST_TURN + 1;
    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Diplomacy));

    // For good: the loan is not taken twice.
    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Diplomacy));
}

/// A seat rebuilt on a later turn (the live game's) reads the same board and
/// decides the same way.
#[test]
fn a_rebuilt_seat_decides_from_the_board() {
    let mut g = board();
    g.turn = 40;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_diplomat_founds_for_the_mahabodhi();
    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Religion));

    g.turn = LOAN_LAST_TURN + 5;
    let mut late = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    late.enable_diplomat_founds_for_the_mahabodhi();
    late.diplomat_founds_first(&g, 0);
    assert_eq!(late.victory_target, Some(VictoryTarget::Diplomacy));
}

/// A seat of another lane founds too, and then plays Diplomacy, not the lane
/// it was dealt. The Religion seat founds by itself and keeps its lane.
#[test]
fn a_seat_of_another_lane_founds_and_then_plays_diplomacy() {
    let mut g = board();
    for lane in [
        VictoryTarget::Science,
        VictoryTarget::Culture,
        VictoryTarget::Domination,
    ] {
        g.turn = 1;
        let mut ai = AdvancedAi::targeting(lane);
        ai.enable_diplomat_founds_for_the_mahabodhi();
        ai.diplomat_founds_first(&g, 0);
        assert_eq!(ai.victory_target, Some(VictoryTarget::Religion), "{lane:?}");

        g.turn = LOAN_LAST_TURN + 1;
        ai.diplomat_founds_first(&g, 0);
        assert_eq!(
            ai.victory_target,
            Some(VictoryTarget::Diplomacy),
            "{lane:?}"
        );

        // Rebuilt after the founding, the seat takes Diplomacy at once.
        let mut late = AdvancedAi::targeting(lane);
        late.enable_diplomat_founds_for_the_mahabodhi();
        late.diplomat_founds_first(&g, 0);
        assert_eq!(
            late.victory_target,
            Some(VictoryTarget::Diplomacy),
            "{lane:?}"
        );
    }

    g.turn = 1;
    let mut religion = AdvancedAi::targeting(VictoryTarget::Religion);
    religion.enable_diplomat_founds_for_the_mahabodhi();
    religion.diplomat_founds_first(&g, 0);
    assert_eq!(religion.victory_target, Some(VictoryTarget::Religion));
    assert!(!religion.diplomat_founding);
    g.turn = LOAN_LAST_TURN + 1;
    religion.diplomat_founds_first(&g, 0);
    assert_eq!(religion.victory_target, Some(VictoryTarget::Religion));
}

/// Once the seat has Diplomacy the rule is done: a rule that moves the seat
/// later is not undone.
#[test]
fn a_later_move_of_the_seat_stands() {
    let mut g = board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_diplomat_founds_for_the_mahabodhi();
    ai.diplomat_founds_first(&g, 0);
    g.turn = LOAN_LAST_TURN + 1;
    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Diplomacy));

    ai.retarget(VictoryTarget::Culture);
    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Culture));

    // The same for a move made during the loan.
    g.turn = 1;
    let mut moved = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    moved.enable_diplomat_founds_for_the_mahabodhi();
    moved.diplomat_founds_first(&g, 0);
    moved.retarget(VictoryTarget::Domination);
    moved.diplomat_founds_first(&g, 0);
    assert_eq!(moved.victory_target, Some(VictoryTarget::Domination));
    moved.diplomat_founds_first(&g, 0);
    assert_eq!(moved.victory_target, Some(VictoryTarget::Domination));
}

/// Lobbies without both victories, below Deity or of two players are left
/// alone, whatever the lane.
#[test]
fn other_lobbies_keep_the_lane() {
    for lane in [VictoryTarget::Diplomacy, VictoryTarget::Science] {
        for victories in [
            "science,culture,religious,domination,score",
            "science,culture,diplomatic,domination,score",
        ] {
            let mut g = board();
            g.victory_conditions = crate::game::VictoryConditions::parse(victories).unwrap();
            let mut ai = AdvancedAi::targeting(lane);
            ai.enable_diplomat_founds_for_the_mahabodhi();
            ai.diplomat_founds_first(&g, 0);
            assert_eq!(ai.victory_target, Some(lane), "{victories}");
            g.turn = LOAN_LAST_TURN + 1;
            ai.diplomat_founds_first(&g, 0);
            assert_eq!(ai.victory_target, Some(lane), "{victories}");
        }

        // Below Deity nothing is measured.
        let mut immortal = board();
        immortal.difficulty = "immortal".into();
        let mut ai = AdvancedAi::targeting(lane);
        ai.enable_diplomat_founds_for_the_mahabodhi();
        ai.diplomat_founds_first(&immortal, 0);
        assert_eq!(ai.victory_target, Some(lane));

        // A duel is not settled by Diplomacy.
        let mut duel = Game::new_full(2, 60, 40, 936_811, 650, 0, false);
        duel.difficulty = "deity".into();
        duel.turn = 1;
        let mut ai = AdvancedAi::targeting(lane);
        ai.enable_diplomat_founds_for_the_mahabodhi();
        ai.diplomat_founds_first(&duel, 0);
        assert_eq!(ai.victory_target, Some(lane));
    }
}

/// Once a rival holds the Mahabodhi Temple the seat goes back at once.
#[test]
fn a_built_temple_ends_the_loan() {
    let mut g = board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_diplomat_founds_for_the_mahabodhi();
    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Religion));

    g.turn = 70;
    g.lost_wonders.insert(crate::name!("mahabodhi_temple"));
    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Diplomacy));
}

/// The seat decides on its own view of the board. A Temple in a city it has
/// never seen is not on that map; the view carries it as a wonder nobody may
/// start, and the loan ends on that.
#[test]
fn a_temple_in_a_city_never_seen_ends_the_loan() {
    let mut g = board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_diplomat_founds_for_the_mahabodhi();
    ai.diplomat_founds_first(&g.player_decision_view(0), 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Religion));

    g.turn = 70;
    let far = g
        .units
        .values()
        .find(|unit| unit.owner == 3)
        .map(|unit| unit.pos)
        .unwrap();
    let cid = g.found_city_for(3, far, None);
    g.cities
        .get_mut(&cid)
        .unwrap()
        .wonders
        .insert(crate::name!("mahabodhi_temple"), far);
    assert!(g.wonder_built(MAHABODHI_TEMPLE));

    let view = g.player_decision_view(0);
    assert!(
        view.cities.get(&cid).is_none(),
        "the seat has not seen the city"
    );
    assert!(
        !view.wonder_built(MAHABODHI_TEMPLE),
        "nor the wonder on its map"
    );
    ai.diplomat_founds_first(&view, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Diplomacy));
}

/// A Workshop rival at `turn` of an Online game at Deity, told its table.
fn at_the_table(g: &Game, table: &str) -> AdvancedAi {
    let me = table.split(',').find(|seat| seat.contains(":me")).unwrap();
    let (mut ai, _) = crate::strategies::planner_named(me.trim_end_matches(":me")).unwrap();
    crate::strategies::sit_at(&mut ai, table).unwrap();
    ai.choose_early_victory(g, 0);
    ai.diplomat_founds_first(g, 0);
    ai
}

/// Beside HolyRoller, SwingVote plays for Diplomacy from the first turn on and
/// leaves it the Great Prophets.
#[test]
fn a_rival_of_ours_that_plays_for_religion_is_the_only_founder() {
    const SWING: &str = "swing+diplomat-founds-for-the-mahabodhi:me";
    let mut g = board();
    g.host_observed = std::sync::Arc::new([(0, 0)].into());
    for turn in [1, 40, LOAN_LAST_TURN + 1] {
        g.turn = turn;
        for table in ["tourist,holy,jack", "holy", "tourist,jack"] {
            // The last table deals Religion to JackOfAllTrades.
            let ai = at_the_table(&g, &format!("{table},{SWING}"));
            assert_eq!(
                ai.victory_target,
                Some(VictoryTarget::Diplomacy),
                "{table}, turn {turn}"
            );
            assert!(ai.leaves_the_prophets(&g, 0), "{table}, turn {turn}");
            assert!(!ai.diplomat_founding, "{table}, turn {turn}");
        }
        // Where none of them plays for Religion the rule is as it was.
        for table in ["tourist,siege", "moonshot", "tourist,jack:no-prophet"] {
            let ai = at_the_table(&g, &format!("{table},{SWING}"));
            let founds = turn <= LOAN_LAST_TURN;
            assert_eq!(ai.diplomat_founding, founds, "{table}, turn {turn}");
            assert!(!ai.leaves_the_prophets(&g, 0), "{table}, turn {turn}");
        }
    }
}

/// A seat that founds already gives the Religion target back once it hears of
/// one that plays for it.
#[test]
fn a_loan_ends_when_the_table_has_a_crusader() {
    let mut g = board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_diplomat_founds_for_the_mahabodhi();
    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Religion));

    g.turn = 30;
    ai.table_has_one_faith = true;
    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Diplomacy));
    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Diplomacy));

    // A seat of another lane keeps it.
    let mut other = AdvancedAi::targeting(VictoryTarget::Science);
    other.enable_diplomat_founds_for_the_mahabodhi();
    other.table_has_one_faith = true;
    other.diplomat_founds_first(&g, 0);
    assert_eq!(other.victory_target, Some(VictoryTarget::Science));
}

/// A founding seat of two Holy Site cities of its own faith. Only the later
/// city's Holy Site has Woods beside it. Returns both cities.
fn two_holy_sites() -> (Game, AdvancedAi, u32, u32) {
    let mut g = board();
    g.players[0].techs.insert(crate::name!("astrology"));
    g.players[0].civics.insert(crate::name!("theology"));
    g.players[0].religion = Some("Buddhism".into());
    let start = g
        .units
        .values()
        .find(|unit| unit.owner == 0)
        .map(|unit| unit.pos)
        .unwrap();
    let first = g.found_city_for(0, start, None);
    let far = *g
        .map
        .tiles
        .keys()
        .find(|pos| {
            g.wdist(**pos, start) == 8
                && g.nbrs(**pos).into_iter().all(|beside| {
                    g.map
                        .get(beside)
                        .is_some_and(|tile| !g.rules.is_water(tile) && g.rules.is_passable(tile))
                })
        })
        .expect("ground for a second city");
    let second = g.found_city_for(0, far, None);
    for cid in [first, second] {
        crate::game::install_test_district(&mut g, cid, "holy_site");
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        city.queue.clear();
        city.pressure.insert("Buddhism".into(), 1000.0);
        for pos in city.owned_tiles.clone() {
            g.map.tiles.get_mut(&pos).unwrap().feature = None;
        }
    }
    let site = holy_site(&g, second);
    let woods = g
        .nbrs(site)
        .into_iter()
        .find(|pos| {
            let city = &g.cities[&second];
            *pos != city.pos && city.owned_tiles.contains(pos)
        })
        .expect("a tile of the city beside its Holy Site");
    let tile = g.map.tiles.get_mut(&woods).unwrap();
    tile.feature = Some(crate::name!("forest"));
    tile.resource = None;
    g.current = 0;
    g.turn = 60;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_diplomat_founds_for_the_mahabodhi();
    ai.diplomat_founds_first(&g, 0);
    assert!(ai.diplomat_founding);
    (g, ai, first, second)
}

fn holy_site(g: &Game, cid: u32) -> crate::Pos {
    *g.cities[&cid]
        .districts
        .iter()
        .find(|(district, _)| **district == "holy_site")
        .unwrap()
        .1
}

fn build(g: &mut Game, cid: u32, building: &str) {
    let building = crate::name::Name::new(building);
    g.cities.get_mut(&cid).unwrap().buildings.push(building);
}

/// The city with the Woods has its Shrine and Temple before the city founded
/// earlier; a seat that plays Religion for itself keeps the order of founding.
#[test]
fn the_city_that_can_host_the_wonder_has_its_temple_first() {
    let (mut g, ai, first, second) = two_holy_sites();
    let founded = [
        ("shrine", first),
        ("shrine", second),
        ("temple", first),
        ("temple", second),
    ];
    let order = |ai: &AdvancedAi, g: &Game| ai.faith_buildings_in_order(g, 0, &[first, second]);
    assert_eq!(
        order(&ai, &g),
        [
            ("shrine", second),
            ("temple", second),
            ("shrine", first),
            ("temple", first),
        ]
    );
    let religion = AdvancedAi::targeting(VictoryTarget::Religion);
    assert_eq!(order(&religion, &g), founded);

    // A city of another faith builds nothing for ours.
    let mut lost = g.clone();
    let city = lost.cities.get_mut(&second).unwrap();
    city.pressure.insert("Hinduism".into(), 9000.0);
    assert_eq!(order(&ai, &lost), founded);

    // Served: back to the usual order.
    build(&mut g, second, "shrine");
    build(&mut g, second, "temple");
    assert_eq!(order(&ai, &g), founded);
}

/// The Woods must be bare: the host offers no wonder on a resource.
#[test]
fn ground_for_the_wonder_is_bare_woods_beside_a_working_holy_site() {
    let (mut g, ai, first, second) = two_holy_sites();
    let site = holy_site(&g, second);
    assert_eq!(ai.mahabodhi_host(&g, 0), Some(second));
    assert!(!ai.wants_mahabodhi_ground(&g, 0));
    assert!(!AdvancedAi::mahabodhi_ground_beside(
        &g,
        first,
        holy_site(&g, first)
    ));

    let mut pillaged = g.clone();
    pillaged.map.tiles.get_mut(&site).unwrap().pillaged = true;
    assert_eq!(ai.mahabodhi_host(&pillaged, 0), None);

    for pos in g.nbrs(site) {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        if tile.feature.is_some() {
            tile.resource = Some(crate::name!("deer"));
        }
    }
    assert_eq!(ai.mahabodhi_host(&g, 0), None);
    assert!(ai.wants_mahabodhi_ground(&g, 0), "a new Holy Site wants it");
}

/// A live seat learns that a rival finished the wonder from the menu of a city
/// that could host it.
#[test]
fn a_menu_without_the_wonder_ends_the_loan() {
    use crate::game::HostMenuEntry;
    let (mut g, mut ai, first, second) = two_holy_sites();
    let menu = |items: &[&str]| -> std::collections::BTreeMap<String, HostMenuEntry> {
        items
            .iter()
            .map(|item| (item.to_string(), HostMenuEntry::default()))
            .collect()
    };
    let bare = menu(&["building:monument"]);
    let offered = menu(&["building:monument", "wonder:mahabodhi_temple"]);
    let menus = |g: &mut Game, first_menu: &_, second_menu: &_| {
        g.host_buildable = std::sync::Arc::new(
            [
                (first, Clone::clone(first_menu)),
                (second, Clone::clone(second_menu)),
            ]
            .into(),
        );
    };
    build(&mut g, first, "temple");
    menus(&mut g, &bare, &bare);
    assert!(
        !AdvancedAi::mahabodhi_settled(&g, 0),
        "no city of ours could host it yet"
    );
    build(&mut g, second, "temple");
    assert!(AdvancedAi::mahabodhi_settled(&g, 0));
    menus(&mut g, &bare, &offered);
    assert!(!AdvancedAi::mahabodhi_settled(&g, 0), "still on offer");

    menus(&mut g, &bare, &bare);
    let site = holy_site(&g, first);
    let mut ours = g.clone();
    ours.map.tiles.get_mut(&site).unwrap().wonder_foundation =
        Some(crate::name!("mahabodhi_temple"));
    assert!(!AdvancedAi::mahabodhi_settled(&ours, 0), "ours, half built");

    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Diplomacy));
}
