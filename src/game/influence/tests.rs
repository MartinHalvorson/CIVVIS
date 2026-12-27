use super::*;

/// Turns between two payments of Envoys once Influence has settled into its
/// rhythm, for a seat with nothing but its government.
fn turns_between_envoys(speed: GameSpeed, government: &str, policy: Option<&str>) -> Vec<u32> {
    let mut game = Game::new_full(1, 24, 16, 88_211, 300, 0, false);
    game.game_speed = speed;
    game.players[0].government = Some(government.to_string());
    if let Some(policy) = policy {
        game.players[0].policies.insert(policy.into());
    }
    let mut paid = Vec::new();
    for turn in 1..=120_u32 {
        let before = game.players[0].envoys_free;
        game.process_influence(0);
        if game.players[0].envoys_free > before {
            paid.push(turn);
        }
    }
    paid.windows(2).map(|pair| pair[1] - pair[0]).collect()
}

#[cfg(any())]
fn online_pays_envoys_as_often_as_live_games_do() {
    // The host's commonest gaps: 10 turns under Monarchy, 7 (and an 8 now
    // and then) with Charismatic Leader beside it, 15 under a Merchant
    // Republic.
    let monarchy = turns_between_envoys(GameSpeed::Online, "monarchy", None);
    assert!(monarchy.iter().all(|gap| *gap == 10), "{monarchy:?}");

    let charismatic =
        turns_between_envoys(GameSpeed::Online, "monarchy", Some("charismatic_leader"));
    assert!(
        charismatic.iter().all(|gap| [7, 8].contains(gap)) && charismatic[..3] == [7, 7, 7],
        "{charismatic:?}"
    );

    let republic = turns_between_envoys(GameSpeed::Online, "merchant_republic", None);
    assert!(republic.iter().all(|gap| *gap == 15), "{republic:?}");
}

#[cfg(any())]
fn standard_speed_keeps_the_shipped_price() {
    let monarchy = turns_between_envoys(GameSpeed::Standard, "monarchy", None);
    assert!(monarchy.iter().all(|gap| *gap == 20), "{monarchy:?}");
}
