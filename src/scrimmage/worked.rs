//! Counterfactual turn-two yields, only for offline inspection of a recorded
//! board. Settle in place and try each tile independently. Neither the host's
//! moves nor the later outcome ever enter a simulation or a planning copy.
use super::{json, Game, Value};
use civvis::game::Action;
use civvis::hex::axial_to_offset;

fn capitals(game: &mut Game) -> Result<(), String> {
    for seat in 0..20 {
        if game.current != seat || game.turn != 1 {
            return Err("unexpected Premier opening cursor".into());
        }
        if seat < 8 {
            let unit = game
                .player_unit_ids(seat)
                .into_iter()
                .find(|u| game.units[u].kind == "settler")
                .ok_or("missing major Settler")?;
            if game.can_found_city(unit) {
                game.apply(seat, &Action::FoundCity { unit })?;
            }
        }
        game.apply(seat, &Action::EndTurn)?;
    }
    if (game.turn, game.current) != (2, 0) {
        return Err("missing second turn boundary".into());
    }
    Ok(())
}

pub(super) fn preview(mut game: Game) -> Result<Value, String> {
    capitals(&mut game)?;
    let mut result = Vec::new();
    for seat in 0..20 {
        let ids = game.player_city_ids(seat);
        let [cid] = ids.as_slice() else {
            continue;
        };
        let city = &game.cities[cid];
        if city.pop != 1 {
            continue;
        }
        let center = city.pos;
        let tiles = city.owned_tiles.clone();
        let mut options = Vec::new();
        for tile in tiles {
            if tile == center {
                continue;
            }
            game.players[seat].citizen_locks.insert(*cid, [tile].into());
            game.board_written();
            if game.city_citizen_plan(*cid).worked_tiles == [tile] {
                let y = game.city_yields_model(*cid);
                options.push(json!({
                    "plot":axial_to_offset(tile.0,tile.1),
                    "yields":[y.food,y.production,y.gold,y.science,y.culture,y.faith],
                }));
            }
        }
        game.players[seat].citizen_locks.remove(cid);
        game.board_written();
        result.push(json!({
            "seat":seat, "center":axial_to_offset(center.0,center.1), "choices":options,
        }));
    }
    Ok(Value::Array(result))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scrimmage::Match;

    #[cfg(any())]
    fn every_first_minor_takes_its_turn_and_reports_real_worker_payouts() {
        let settings = "--side-a siege,jack,holy,moonshot --side-b swing,foundry,tourist,forward --map lakes --inspect-starts";
        let args = settings
            .split_whitespace()
            .map(str::to_string)
            .collect::<Vec<_>>();
        let study = Match::parse(&args).unwrap();
        let mut game = Game::new_with(study.options(62103));
        let reports = preview(game.clone()).unwrap();
        capitals(&mut game).unwrap();
        assert!(study
            .pair(62103)
            .unwrap()
            .get("opening_city_yields")
            .is_none());
        for seat in 8..20 {
            let id = game.player_city_ids(seat)[0];
            let row = reports
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["seat"] == seat)
                .unwrap();
            let tile = game.city_citizen_plan(id).worked_tiles[0];
            let xy = json!(axial_to_offset(tile.0, tile.1));
            let choices = row["choices"].as_array().unwrap();
            let expected = game.city_yields_model(id);
            assert!(choices.iter().all(|entry| entry["plot"] != row["center"]));
            let paid = &choices.iter().find(|entry| entry["plot"] == xy).unwrap()["yields"];
            assert_eq!(
                paid,
                &json!([
                    expected.food,
                    expected.production,
                    expected.gold,
                    expected.science,
                    expected.culture,
                    expected.faith
                ])
            );
        }
    }
}
