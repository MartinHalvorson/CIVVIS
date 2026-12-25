//! A policy slot that a Wonder holds is lost with its city.
use super::*;

#[cfg(any())]
fn losing_the_alhambra_loses_the_card_it_held() {
    for wonder in [Some("alhambra"), None] {
        let mut game = Game::new_full(2, 24, 16, 6_106, 250, 0, false);
        for pid in 0..2 {
            let settler = game
                .player_unit_ids(pid)
                .into_iter()
                .find(|id| game.units[id].kind == "settler")
                .unwrap();
            let pos = game.units[&settler].pos;
            game.found_city_for(pid, pos, None);
        }
        let city = game.player_city_ids(0)[0];
        let pos = game.cities[&city].pos;
        game.players[0].government = Some("chiefdom".into());
        if let Some(wonder) = wonder {
            let wonder = Name::new(wonder);
            game.cities
                .get_mut(&city)
                .unwrap()
                .wonders
                .insert(wonder, pos);
        }
        let slots = game.gov_slots(0);
        assert_eq!(slots.military, 1 + i64::from(wonder.is_some()));
        for card in ["discipline", "survey"]
            .iter()
            .take(slots.military as usize)
        {
            game.players[0].policies.insert(Name::new(card));
        }
        game.players[0]
            .policies
            .insert(crate::name!("urban_planning"));

        game.capture_city(city, 1);

        let player = &game.players[0];
        assert!(game.policies_fit(0, &player.policies), "{wonder:?}");
        assert_eq!(
            player.policies.len(),
            2,
            "{wonder:?}: {:?}",
            player.policies
        );
        assert!(player.policies.contains(&crate::name!("urban_planning")));
    }
}
