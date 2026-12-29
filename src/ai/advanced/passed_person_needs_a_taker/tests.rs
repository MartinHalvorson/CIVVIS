use super::*;

/// Seat 0 with `points` Scientist points against a live price of 1,225, and
/// the rivals' points and rates.
fn board(points: f64, rivals: Option<Vec<[f64; 2]>>) -> Game {
    let mut g = Game::new_full(4, 30, 16, 79_104, 200, 1, false);
    g.players[0].gpp.insert("scientist".into(), points);
    g.players[0].live_great_person_rival_points =
        rivals.map(|banks| [("scientist".to_string(), banks)].into_iter().collect());
    g
}

fn choice(g: &Game) -> UnwantedPerson {
    AdvancedAi::unwanted_person(g, 0, "scientist")
}

fn price(g: &Game) -> f64 {
    g.gp_cost(0, "scientist")
}

/// `rhai5-ffa-20261225T042810Z` t148: our points are due and no rival is near
/// the price, so a pass would stop the class.
#[cfg(any())]
fn a_person_nobody_else_can_afford_is_claimed() {
    let g = board(1.0e6, Some(vec![[1.0, 0.0], [2.0, 0.0]]));
    assert_eq!(choice(&g), UnwantedPerson::Claim);
    let nobody = board(1.0e6, Some(Vec::new()));
    assert_eq!(choice(&nobody), UnwantedPerson::Claim);
}

/// A rival who already holds the reduced price takes them on its next turn.
#[cfg(any())]
fn a_person_a_rival_can_afford_is_passed() {
    let bare = board(1.0e6, None);
    let reduced = price(&bare) * (1.0 - PASS_SHARE);
    let g = board(1.0e6, Some(vec![[1.0, 0.0], [reduced, 0.0]]));
    assert_eq!(choice(&g), UnwantedPerson::Pass);
    let short = board(1.0e6, Some(vec![[reduced - 1.0, 0.0]]));
    assert_eq!(choice(&short), UnwantedPerson::Claim);
}

/// A rival's points a turn count, for the turns we are ready to wait.
#[cfg(any())]
fn a_rival_who_gets_there_in_time_counts() {
    let bare = board(1.0e6, None);
    let reduced = price(&bare) * (1.0 - PASS_SHARE);
    let in_time = board(1.0e6, Some(vec![[0.0, reduced / PATIENCE + 0.01]]));
    assert_eq!(choice(&in_time), UnwantedPerson::Pass);
    let too_late = board(1.0e6, Some(vec![[0.0, reduced / PATIENCE / 2.0]]));
    assert_eq!(choice(&too_late), UnwantedPerson::Claim);
}

/// Before the points are due there is nothing to pass or claim, and an older
/// export without the rivals' points passes as before.
#[cfg(any())]
fn short_of_the_price_it_holds_and_an_older_export_passes() {
    let short = board(0.0, Some(Vec::new()));
    assert_eq!(choice(&short), UnwantedPerson::Hold);
    assert_eq!(choice(&board(1.0e6, None)), UnwantedPerson::Pass);
}

/// Series 3 Game 5 p3 & p5 (97 `gp_pass_not_due` refusals): after passing a
/// Great Person, the seat's remaining points can still exceed the 20%-discounted
/// cost, but Civ VI forbids passing or recruiting that same individual again.
/// Hold the already-passed class while other classes remain free to pass/claim.
#[cfg(any())]
fn an_already_passed_live_offer_holds_instead_of_repassing_or_claiming() {
    let mut with_rival = board(1.0e6, None);
    assert_eq!(choice(&with_rival), UnwantedPerson::Pass);
    with_rival.players[0]
        .live_great_person_offer_passed
        .insert("scientist".to_string());
    assert_eq!(choice(&with_rival), UnwantedPerson::Hold);

    let mut no_rival = board(1.0e6, Some(Vec::new()));
    assert_eq!(choice(&no_rival), UnwantedPerson::Claim);
    no_rival.players[0]
        .live_great_person_offer_passed
        .insert("scientist".to_string());
    assert_eq!(choice(&no_rival), UnwantedPerson::Hold);

    // Passing Scientist does not block Engineer from passing or claiming.
    with_rival.players[0].gpp.insert("engineer".into(), 1.0e6);
    assert_eq!(
        AdvancedAi::unwanted_person(&with_rival, 0, "engineer"),
        UnwantedPerson::Pass
    );
}
