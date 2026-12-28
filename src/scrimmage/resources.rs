//! Opening balances before either lineup can act. The host counts military units only.
use super::*;

pub(super) fn opening(game: &Game) -> Value {
    let mut balances = Vec::new();
    for player in game
        .players
        .iter()
        .filter(|p| p.is_major() || p.is_city_state())
    {
        let (mut land, mut naval, mut settlers) = (0, 0, 0);
        for id in game.player_unit_ids(player.id) {
            let kind = game.units[&id].kind;
            if kind == "settler" {
                settlers += 1;
            }
            let spec = &game.rules.units[kind];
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
            "cities": game.player_city_ids(player.id).len(), "settlers": settlers,
            "gold": player.gold, "faith": player.faith, "land": land, "naval": naval,
        }));
    }
    Value::Array(balances)
}
