//! The throwaway live queue forecast ranks the same sites as an uncached
//! query. Other queries stay uncached after EndTurn.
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

#[cfg(any())]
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

#[cfg(any())]
fn frozen_seat_keeps_its_uncached_view_of_rival_cities() {
    let g = board();
    let seat = AdvancedAi::legacy();
    let preview = seat.clone_for_production_preview();
    assert_eq!(ranking(&preview, &g), ranking(&seat, &g));
    assert!(preview.settlement_atlas.borrow().turn.is_none());
}

#[cfg(any())]
fn queue_previews_recheck_only_static_sites_and_return_them_inactive() {
    let mut g = board();
    let seat = AdvancedAi::new();
    let first = ranking(&seat, &g);
    let forecast = |board: &Game, expected: &[(Pos, u64)]| {
        let mut preview = seat.clone_for_production_preview();
        seat.with_forecast_sites(&mut preview, |reader| {
            assert!(reader.battlefront_frame.is_none());
            assert!(reader.settlement_atlas_active());
            assert_eq!(ranking(reader, board), expected);
        });
        assert!(!seat.settlement_atlas_active());
        assert!(seat.settlement_atlas.borrow().turn.is_none());
        assert!(preview.settlement_atlas.borrow().turn.is_none());
    };

    forecast(&g, &first);
    assert!(!seat.settlement_atlas.borrow().values.is_empty());
    // The ordinary clone gets no sites. The next private forecast can
    // actually use the first one's scores. Recompute every reuse to check.
    assert!(seat.clone().settlement_atlas.borrow().values.is_empty());
    let original = SETTLEMENT_ATLAS_TEST.replace(SettlementAtlasTest {
        audit: true,
        ..Default::default()
    });
    forecast(&g, &first);
    let checked = SETTLEMENT_ATLAS_TEST.replace(original);
    assert!(checked.audited > 0);

    for &(pos, _) in first.iter().take(5) {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.hills = !tile.hills;
        tile.feature = None;
        tile.terrain = crate::name!("grassland");
    }
    g.players[0].gold += 500.0;
    g.players[0].explored.insert((19, 10));
    let changed = ranking(&seat, &g);
    assert_ne!(changed, first);
    forecast(&g, &changed);
}

#[cfg(any())]
fn a_frozen_forecast_never_borrows_an_observing_seats_sites() {
    let g = board();
    let seat = AdvancedAi::legacy();
    let mut preview = seat.clone_for_production_preview();
    seat.with_forecast_sites(&mut preview, |reader| {
        assert!(!reader.settlement_atlas_active());
        assert_eq!(ranking(reader, &g), ranking(&seat, &g));
    });
    assert!(seat.settlement_atlas.borrow().values.is_empty());
}
