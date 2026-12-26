use super::*;

/// Give player `pid` a unit of `kind`, let it take the first promotion it is
/// offered, and return the offer.
fn draw(game: &mut Game, pid: usize, kind: &str, at: Pos) -> Vec<Name> {
    let uid = game.spawn_test_unit(kind, pid, at);
    let offer = game.available_promotions(uid);
    game.do_promote(pid, uid, &offer[0]).unwrap();
    game.remove_unit(uid);
    offer
}

#[cfg(any())]
fn promotions_nobody_took_yet_are_offered_first() {
    let (mut game, city, _, _) = super::super::defending_district_tests::fixture();
    let at = game.cities[&city].pos;
    for (kind, cards) in [("apostle", 9), ("rock_band", 12)] {
        let mut taken = BTreeSet::new();
        for left in (0..=cards).rev() {
            let offer = draw(&mut game, 0, kind, at);
            assert_eq!(offer.len(), 3, "{kind}, {left} left");
            let again = offer.iter().filter(|name| taken.contains(*name)).count();
            assert_eq!(again, 3_usize.saturating_sub(left), "{kind}, {left} left");
            taken.insert(offer[0]);
        }
        assert_eq!(taken.len(), cards);
    }
}

#[cfg(any())]
fn one_empires_promotions_leave_anothers_offers_alone() {
    let (mut game, city, _, _) = super::super::defending_district_tests::fixture();
    let at = game.cities[&city].pos;
    let theirs = game.spawn_test_unit("apostle", 1, at);
    let offer = game.available_promotions(theirs);
    for name in &offer {
        game.players[0].promotions_taken.insert(*name);
    }
    assert_eq!(game.available_promotions(theirs), offer);
    game.players[1].promotions_taken.insert(offer[0]);
    assert!(!game.available_promotions(theirs).contains(&offer[0]));
}

#[cfg(any())]
fn spies_draw_from_the_same_kind_of_deck() {
    let (mut game, city, _, _) = super::super::defending_district_tests::fixture();
    let mut taken = BTreeSet::new();
    for id in 0..18_u32 {
        let id = 900_000 + id;
        game.spies.insert(
            id,
            Spy {
                id,
                owner: 0,
                level: 1,
                promotions: BTreeSet::new(),
                city: Some(city),
                ready_turn: game.turn,
                mission: None,
                sources_city: None,
                sources_until: 0,
                captured_by: None,
            },
        );
        let offer = game.available_spy_promotions(id);
        let again = offer.iter().filter(|name| taken.contains(*name)).count();
        assert_eq!(
            (offer.len(), again),
            (3, 3_usize.saturating_sub(17 - taken.len()))
        );
        game.do_promote_spy(0, id, &offer[0]).unwrap();
        taken.insert(offer[0]);
    }
    assert_eq!(taken.len(), 17);
}
