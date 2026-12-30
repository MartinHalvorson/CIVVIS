use super::*;
use crate::ai::run_game;
use crate::game::GameOptions;

/// The log of a game whose majors are `seat`'s. City-states and Barbarians keep
/// the stock controller: some rules would move them too.
fn played(options: &GameOptions, seat: impl Fn() -> AdvancedAi) -> String {
    let mut game = Game::new_with(options.clone());
    let mut ais: Vec<AdvancedAi> = game
        .players
        .iter()
        .map(|player| {
            if player.is_major() {
                seat()
            } else {
                AdvancedAi::new()
            }
        })
        .collect();
    run_game(&mut game, &mut ais);
    serde_json::to_string(&game.log).expect("the action log serializes")
}

#[test]
fn every_site_experiment_is_a_registered_opt_in_named_once() {
    for tag in SITE_EXPERIMENT_GENES {
        let row = gene(tag).unwrap_or_else(|| panic!("`{tag}` is not a registry tag"));
        assert!(
            row.opt_in(),
            "`{tag}` is not an opt-in: the site list only adds to the ledger genome"
        );
        assert_eq!(
            SITE_EXPERIMENT_GENES
                .iter()
                .filter(|other| *other == tag)
                .count(),
            1,
            "`{tag}` is listed twice"
        );
    }
    assert_eq!(site_experiment_genes().count(), SITE_EXPERIMENT_GENES.len());
}

/// The site adds its experiments to the deployment genome and changes
/// nothing else: with the list's genes taken back off, a site major plays
/// the native deployment's whole decision stream.
#[test]
fn the_site_player_without_its_list_is_the_native_deployment() {
    let options = GameOptions::new(3, 32, 20, 90_913, 30, 1);
    let native = || {
        let mut ai = AdvancedAi::new();
        ai.enable_native_deployment();
        ai
    };
    let site_without_its_list = || {
        let mut ai = AdvancedAi::new();
        ai.enable_site_deployment();
        for gene in site_experiment_genes() {
            (gene.disable)(&mut ai);
        }
        ai
    };
    assert_eq!(
        played(&options, native),
        played(&options, site_without_its_list),
        "the site player is the native deployment plus its list"
    );
}

/// What `civvis simulate` seats: a whole fleet made the site's, one call for all.
#[test]
fn a_fleet_made_the_sites_plays_as_the_site_does_and_not_as_the_stock_ai() {
    let options = GameOptions::new(3, 32, 20, 90_913, 30, 1);
    let fleet = {
        let mut game = Game::new_with(options.clone());
        let mut ais = AdvancedAi::fleet(&game);
        AdvancedAi::enable_site_deployment_for_all(&game, &mut ais);
        run_game(&mut game, &mut ais);
        serde_json::to_string(&game.log).expect("the action log serializes")
    };
    let site = played(&options, || {
        let mut ai = AdvancedAi::new();
        ai.enable_site_deployment();
        ai
    });
    assert_eq!(fleet, site);
    assert_ne!(fleet, played(&options, AdvancedAi::new));
}
