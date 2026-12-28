//! Opening balances before either lineup can act. The host counts military units only.
use super::*;

pub(super) fn opening(game: &Game) -> Value {
    let mut balances = Vec::new();
    for player in game
        .players
        .iter()
        .filter(|p| p.is_major() || p.is_city_state())
    {
        let (mut land, mut naval) = (0, 0);
        for id in game.player_unit_ids(player.id) {
            let spec = &game.rules.units[game.units[&id].kind];
            if spec.class == "military" {
                if spec.domain.as_deref() == Some("sea") {
                    naval += 1;
                } else {
                    land += 1;
                }
            }
        }
        balances.push(json!({
            "seat": player.id, "city_state": player.is_city_state(),
            "gold": player.gold, "faith": player.faith, "land": land, "naval": naval,
        }));
    }
    Value::Array(balances)
}
