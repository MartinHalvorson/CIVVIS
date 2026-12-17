use super::*;

/// Two majors who have met, each with one founded city within the neighbour
/// radius, our capital idle at population 4, every unit removed, five turns
/// past the opening window. Returns the game, our capital and theirs.
fn neighbours() -> Option<(Game, u32, u32)> {
    let mut game = Game::new_full(2, 32, 20, 936_221, 400, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")?;
    game.apply(0, &Action::FoundCity { unit: settler }).ok()?;
    for pid in [0, 1] {
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }
    let ours = game.player_city_ids(0)[0];
    let home = game.cities[&ours].pos;
    let mut sites: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            (5..=DETERRENCE_NEAR_TILES).contains(&game.wdist(**pos, home))
                && !game.rules.is_water(tile)
        })
        .map(|(pos, _)| *pos)
        .collect();
    sites.sort();
    let site = *sites.first()?;
    let theirs = game.place_city(1, site, None);
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    let city = game.cities.get_mut(&ours).unwrap();
    city.pop = 4;
    city.queue.clear();
    game.players[0].techs.insert(crate::name!("bronze_working"));
    game.turn = game.standard_duration(DETERRENCE_END_STANDARD) + 5;
    Some((game, ours, theirs))
}

fn fixture() -> (Game, u32, u32) {
    neighbours().expect("fixture: two capitals within the neighbour radius")
}

fn power(game: &mut Game, pid: usize, value: f64) {
    std::sync::Arc::make_mut(&mut game.observed_military_power).insert(pid, value);
}

fn late(ai: AdvancedAi) -> AdvancedAi {
    ai
}

fn land_units_queued(game: &Game) -> usize {
    game.player_city_ids(0)
        .into_iter()
        .filter(|cid| {
            matches!(
                game.cities[cid].queue.first(),
                Some(Item::Unit { unit }) if AdvancedAi::deterrence_land_unit(game, unit)
            )
        })
        .count()
}

fn claim(ai: &AdvancedAi, game: &Game) -> Game {
    let mut after = game.clone();
    let plan = ai.assess(&after, 0);
    ai.claim_deterrence_unit(&mut after, 0, &plan);
    after
}

/// The late gene leaves the opening window to the opening gene: alone, it
/// does nothing before the window's end.
#[test]
fn the_late_gene_waits_for_the_window_to_close() {
    let (mut game, _, _) = fixture();
    power(&mut game, 0, 100.0);
    power(&mut game, 1, 200.0);
    game.turn = game.standard_duration(DETERRENCE_END_STANDARD) - 1;
    let ai = late(AdvancedAi::new());
    assert_eq!(ai.deterrence_phase(&game), None);
    assert_eq!(land_units_queued(&claim(&ai, &game)), 0);
    // With the opening gene on too, the opening gene answers at parity.
    let mut both = late(AdvancedAi::new());
    both.enable_near_rival_deterrence();
    assert_eq!(both.deterrence_phase(&game), Some(DeterrencePhase::Opening));
    assert_eq!(both.deterrence_ratio(&game), DETERRENCE_RATIO);
}
