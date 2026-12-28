//! The throwaway live queue forecast ranks the same sites as an uncached
//! query. Its atlas belongs only to that forecast, even after EndTurn.
use super::*;

fn board() -> Game {
    let mut g = Game::new_full(2, 32, 20, 48551, 250, 0, true);
    g.found_city_for(0, (8, 10), None);
    g.found_city_for(1, (19, 10), None);
    g.players[0].explored = g.map.tiles.keys().copied().collect();
    g.players[0].explored.remove(&(19, 10));
    g
}

fn ranking(ai: &AdvancedAi, g: &Game) -> Vec<(Pos, u64)> {
    let sites = ai.settle_ranking(g, 0, (8, 10), 10);
    assert!(sites.len() > 1);
    sites
        .into_iter()
        .map(|(pos, score)| (pos, score.to_bits()))
        .collect()
}

#[test]
fn after_end_turn_only_the_preview_uses_an_atlas() {
    let mut g = board();
    let seat = AdvancedAi::new();
    let preview = seat.clone_for_production_preview();
    assert!(seat.battlefront_frame.is_none());
    assert!(preview.battlefront_frame.is_none());
    let first = ranking(&seat, &g);
    assert_eq!(ranking(&preview, &g), first);
    assert!(seat.settlement_atlas.borrow().turn.is_none());
    assert_eq!(preview.settlement_atlas.borrow().turn, Some(g.turn));

    let mut edit = |pos| {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.hills = !tile.hills;
        tile.feature = None;
        tile.terrain = crate::name!("grassland");
    };
    for &(pos, _) in first.iter().take(5) {
        edit(pos);
    }
    g.players[0].gold += 500.0;
    g.players[0].explored.insert((19, 10));
    let changed = ranking(&seat, &g);
    assert_ne!(first, changed);
    assert_eq!(ranking(&preview, &g), changed);
    let other = preview.clone();
    assert_eq!(ranking(&other, &g), changed);
    assert!(other.settlement_atlas.borrow().turn.is_none());
    assert!(seat.settlement_atlas.borrow().turn.is_none());
}

#[test]
fn frozen_seat_keeps_its_uncached_view_of_rival_cities() {
    let g = board();
    let seat = AdvancedAi::legacy();
    let preview = seat.clone_for_production_preview();
    assert_eq!(ranking(&preview, &g), ranking(&seat, &g));
    assert!(preview.settlement_atlas.borrow().turn.is_none());
}
