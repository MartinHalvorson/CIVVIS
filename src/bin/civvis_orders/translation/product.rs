//! The planner moves one copy of a luxury. The host moves a specific work.

use super::{host_city_id, mirror, order, Bridge, Order};

pub(super) fn transfer(bridge: &Bridge<'_>, from: u32, to: u32, product: &str) -> Option<Order> {
    let game = &bridge.mirror.game;
    if from == to || !game.game_mode("monopolies") {
        return None;
    }
    let source = host_city_id(bridge.mirror, from)?;
    let dest = host_city_id(bridge.mirror, to)?;
    bridge.state.cities.iter().find(|city| city.id == dest)?;
    let city = bridge.state.cities.iter().find(|city| city.id == source)?;
    let works = city.great_works.as_ref()?;
    // Translation can follow a speculative move. Read the original host
    // inventory and choose the same copy regardless of the export order.
    let work = works
        .iter()
        .filter(|work| {
            work.instance.is_some()
                && mirror::product_resource(&game.rules, work).as_deref() == Some(product)
        })
        .min_by_key(|work| work.instance)?;
    order(
        "move_product",
        Some(source),
        work.kind.clone(),
        Some((dest.try_into().ok()?, work.instance?.try_into().ok()?)),
    )
}

#[cfg(test)]
mod tests {
    use super::super::{civ6_build_name, translate, Action};
    use crate::tests::local_barbarian_defense_board;
    use civvis::game::Item;
    use civvis::mirror::{LiveMirror, StateCity, StateGreatWork};

    #[test]
    fn the_project_names_the_luxury_and_the_transfer_names_its_original_copy() {
        let product = civvis::name!("silk");
        assert_eq!(
            civ6_build_name(&Item::Product { product }).as_deref(),
            Some("PROJECT_CREATE_CORPORATION_PRODUCT_SILK")
        );
        let (tiles, mut state) = local_barbarian_defense_board();
        let work = |copy, instance| StateGreatWork {
            object: "GREATWORKOBJECT_PRODUCT".into(),
            kind: format!("GREATWORK_PRODUCT_SILK_{copy}"),
            instance,
            ..Default::default()
        };
        state.seat.modes.push("GAMEMODE_MONOPOLIES".into());
        state.cities[0].great_works = Some(vec![work(2, Some(39)), work(3, Some(12))]);
        state.cities.push(StateCity {
            id: 57,
            x: 9,
            y: 4,
            pop: 6,
            great_works: Some(vec![]),
            ..Default::default()
        });
        let mut board = LiveMirror::new(&tiles, &state, 3, 1, 250, 0);
        let from = board.cid_of[&7];
        let to = board.cid_of[&57];
        let action = Action::MoveProduct { from, to, product };
        board.game.cities.get_mut(&from).unwrap().products.clear();
        let row = translate(&action, &board, &state).unwrap();
        assert_eq!(row.kind, "move_product");
        assert_eq!(row.subject, Some(7));
        assert_eq!(row.verb.as_deref(), Some("GREATWORK_PRODUCT_SILK_3"));
        assert_eq!(row.pos, Some((57, 12)));
        state.cities[0].great_works = Some(vec![work(3, None)]);
        assert!(translate(&action, &board, &state).is_none());
    }
}
