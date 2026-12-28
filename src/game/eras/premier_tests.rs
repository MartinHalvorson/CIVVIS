//! Turn-one Gold in private Premier practice, with the other rulesets as controls.
use super::*;

#[test]
fn only_premier_city_states_share_the_online_treasury() {
    for base_ruleset in [
        BaseRuleset::CplPractice,
        BaseRuleset::Bbg,
        BaseRuleset::Civ6,
    ] {
        let game = Game::new_with(GameOptions {
            base_ruleset,
            speed: "online".into(),
            difficulty: "prince".into(),
            seat_cheat_levels: (0..2).map(|i| (i, 0)).collect(),
            ..GameOptions::new(2, 44, 30, 753, 250, 3)
        });
        assert_eq!(game.players.iter().filter(|p| p.is_city_state()).count(), 3);
        for player in game.players.iter() {
            let paid = player.is_major()
                || (base_ruleset == BaseRuleset::CplPractice && player.is_city_state());
            assert_eq!(player.gold, if paid { 5.0 } else { 0.0 });
            assert_eq!(player.faith, 0.0);
        }
    }
}
