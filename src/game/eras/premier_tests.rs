//! Turn-one Gold in private Premier practice, with the other rulesets as controls.
use super::*;

#[cfg(any())]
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

#[cfg(any())]
fn bbg_dedication_era_windows_and_grants_match_bbg_sql() {
    let offered_in = |base_ruleset: BaseRuleset, era: usize| -> Vec<String> {
        let mut g = Game::new_with(GameOptions {
            base_ruleset,
            ..GameOptions::new(2, 32, 20, 754, 250, 0)
        });
        g.world_era = era;
        g.players[0].dedication_choices = 1;
        let mut names: Vec<String> = g
            .available_dedications(0)
            .into_iter()
            .map(|n| n.as_str().to_string())
            .collect();
        names.sort();
        names
    };

    for ruleset in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        // Era 1-2: Classical & Medieval offer the four opening dedications only.
        for era in [1, 2] {
            assert_eq!(
                offered_in(ruleset, era),
                vec![
                    "exodus_of_the_evangelists",
                    "free_inquiry",
                    "monumentality",
                    "pen_brush_and_voice",
                ],
                "{ruleset:?} era {era}"
            );
        }
        // Era 3 (Renaissance): Monumentality & Exodus expire; To Arms & Heartbeat enter.
        assert_eq!(
            offered_in(ruleset, 3),
            vec![
                "heartbeat_of_steam",
                "hic_sunt_dracones",
                "reform_the_coinage",
                "to_arms",
            ],
            "{ruleset:?} era 3"
        );
        // Era 4 (Industrial): Hic Sunt, Reform & Heartbeat expire; Industrial trio enters.
        assert_eq!(
            offered_in(ruleset, 4),
            vec![
                "bodyguard_of_lies",
                "sky_and_stars",
                "to_arms",
                "wish_you_were_here",
            ],
            "{ruleset:?} era 4"
        );
        // Era 5 (Modern): To Arms expires; Automaton Warfare enters.
        assert_eq!(
            offered_in(ruleset, 5),
            vec![
                "automaton_warfare",
                "bodyguard_of_lies",
                "sky_and_stars",
                "wish_you_were_here",
            ],
            "{ruleset:?} era 5"
        );
    }

    // BBG Drums of War replaces Exodus's conversion quest with Great Person quest.
    let bbg = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::Bbg,
        ..GameOptions::new(2, 32, 20, 755, 250, 0)
    });
    let drums = &bbg.rules.dedications["exodus_of_the_evangelists"];
    assert_eq!(drums.triggers.get("city_converted"), None);
    assert_eq!(drums.triggers.get("great_person"), Some(&1));

    // BBG Automaton Warfare free GDR requires Robotics, and Sky and Stars grants
    // Smart Materials and Offworld Mission in an Industrial Golden Age.
    let mut g = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::Bbg,
        ..GameOptions::new(2, 32, 20, 756, 250, 0)
    });
    g.found_city_for(0, crate::hex::offset_to_axial(6, 6), None);
    g.world_era = 5;
    g.players[0].age = "golden".into();
    g.players[0].dedication_choices = 2;
    g.do_choose_dedication(0, "automaton_warfare").unwrap();
    assert!(
        !g.units
            .values()
            .any(|u| u.owner == 0 && u.kind == "giant_death_robot"),
        "BBG Automaton Warfare must not spawn a GDR without Robotics"
    );
    g.do_choose_dedication(0, "sky_and_stars").unwrap();
    assert!(g.players[0]
        .boosted_techs
        .contains(&crate::name!("smart_materials")));
    assert!(g.players[0]
        .boosted_techs
        .contains(&crate::name!("offworld_mission")));
    assert!(!g.players[0]
        .boosted_techs
        .contains(&crate::name!("satellites")));

    let mut with_robotics = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::Bbg,
        ..GameOptions::new(2, 32, 20, 757, 250, 0)
    });
    with_robotics.found_city_for(0, crate::hex::offset_to_axial(6, 6), None);
    with_robotics.world_era = 5;
    with_robotics.players[0].age = "golden".into();
    with_robotics.players[0]
        .techs
        .insert(crate::name!("robotics"));
    with_robotics.players[0].dedication_choices = 1;
    with_robotics
        .do_choose_dedication(0, "automaton_warfare")
        .unwrap();
    assert!(with_robotics
        .units
        .values()
        .any(|u| u.owner == 0 && u.kind == "giant_death_robot"));
}
