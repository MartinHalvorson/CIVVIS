//! What a major can see before a secret ballot closes or the Future tree opens.
use super::*;
use crate::game::{CongressResolution, CongressSession};
use crate::protocol::{game_from_save, save_value};
use crate::rules::Rules;

#[test]
fn the_settler_reads_pressure_on_known_land_without_seeing_the_city() {
    use crate::game::NativeSettlementPressure;
    use std::sync::Arc;
    let mut base = table(2, 0);
    for id in base.units.keys().copied().collect::<Vec<_>>() {
        base.remove_unit(id);
    }
    let land = (8, 10);
    let water = (8, 11);
    let hidden = (14, 10);
    for tile in base.map.tiles.values_mut() {
        *tile = crate::world::Tile::new(tile.pos);
        tile.terrain = crate::name!("grassland");
    }
    base.map.tiles.get_mut(&water).unwrap().terrain = crate::name!("coast");
    base.spawn_unit("settler", 0, land);
    let city = base.place_city(1, hidden, None);
    // A rival exerts pressure only after contact. Neither the city
    // nor its population is itself visible on the lens.
    base.players[0].met.insert(1);
    base.players[1].met.insert(0);
    base.players[0].explored = [land, water].into_iter().collect();
    base.board_written();
    let mut pressure = Vec::new();
    for pop in [1, 6] {
        let mut g = base.clone();
        g.cities.get_mut(&city).unwrap().pop = pop;
        g.board_written();
        let expected = g.board_settler_lens(0);
        assert_eq!(expected.plots.len(), 1);
        assert_eq!(expected.plots[0].0, land);
        pressure.push(expected.plots[0].1);
        play(&mut g, |view, pid| {
            if pid != 0 {
                assert!(view.observed_settlement_loyalty.is_none());
                return;
            }
            for v in [&*view, &view.player_decision_view(pid)] {
                assert_eq!(v.observed_settlement_loyalty.as_deref(), Some(&expected));
                assert_eq!(v.map.get(hidden).unwrap().terrain, "unknown");
                assert!(!v.cities.contains_key(&city));
                assert!(v.native_settlement_pressure(1, land).is_none());
            }
        });
    }
    assert!(pressure[0] > pressure[1]);
    base.observed_settlement_loyalty = Some(Arc::new(NativeSettlementPressure {
        player: 0,
        turn: base.turn,
        plots: vec![(land, -9.75), (water, -4.), (hidden, 6.)],
    }));
    play(&mut base, |v, pid| {
        if pid == 0 {
            let lens = v.observed_settlement_loyalty.as_ref().unwrap();
            assert_eq!(lens.plots, [(land, -9.75)]);
        } else {
            assert!(v.observed_settlement_loyalty.is_none());
        }
    });
}

#[test]
fn only_the_voters_own_ballot_is_visible_even_on_a_second_look() {
    let mut g = neighbors();
    let resolution = crate::name!("trade_policy");
    g.congress = Some(CongressSession {
        convened: g.turn,
        closes: g.turn + 3,
        resolutions: vec![CongressResolution {
            id: resolution.to_string(),
            title: "Trade Policy".into(),
            choices: vec!["A:1".into(), "B:0".into()],
            ballots: Default::default(),
        }],
    });
    let vote = |choice: &str| Action::CongressVote {
        resolution,
        choice: choice.to_owned(),
        votes: 1,
    };
    g.apply(0, &vote("A:1")).unwrap();
    let counts = play(&mut g, |v, pid| {
        if pid == 1 {
            assert!(v.congress.as_ref().unwrap().resolutions[0]
                .ballots
                .is_empty());
            v.apply(pid, &vote("B:0")).unwrap();
        }
        let again = v.player_decision_view(pid);
        for seen in [&*v, &again] {
            let ballots = &seen.congress.as_ref().unwrap().resolutions[0].ballots;
            assert_eq!(ballots.len(), 1);
            assert_eq!(ballots[&pid], (["A:1", "B:0"][pid].to_owned(), 1));
        }
    });
    assert_eq!((counts.applied, counts.dropped), (1, 0));
    assert_eq!(g.congress.unwrap().resolutions[0].ballots.len(), 2);
}

#[test]
fn a_different_hidden_draw_and_a_later_reload_leave_the_choice_alone() {
    let base = table(2, 0);
    let actual = base.rules.future_tree_layout();
    let other = Rules::for_game(880_151, None, base.base_ruleset, base.future_era);
    let mut alternate = base.clone();
    // Alter hidden edges and columns.
    let sheet = Rules::edit(&mut alternate.rules);
    for (name, spec) in sheet.techs.iter_mut() {
        if spec.random_prereqs {
            spec.requires.clone_from(&other.techs[name].requires);
            spec.cost = other.techs[name].cost;
        }
    }
    for (name, spec) in sheet.civics.iter_mut() {
        if spec.random_prereqs {
            spec.requires.clone_from(&other.civics[name].requires);
            spec.cost = other.civics[name].cost;
        }
    }
    sheet.index_tech_ancestors();
    sheet.index_civic_ancestors();
    let changed = alternate.rules.future_tree_layout();
    assert_ne!(actual.techs, changed.techs);
    assert_ne!(actual.civics, changed.civics);
    assert!(changed
        .techs
        .iter()
        .any(|(name, entry)| entry.cost != actual.techs[name].cost));
    assert!(changed
        .civics
        .iter()
        .any(|(name, entry)| entry.cost != actual.civics[name].cost));
    let mut later = base.clone();
    later.turn = 52;
    let restored = game_from_save(save_value(&later).unwrap()).unwrap();
    let first = std::sync::Mutex::new(None);
    let mut choices = Vec::new();
    for mut g in [base, alternate, later, restored] {
        let original = g.rules.future_tree_layout();
        let counts = play(&mut g, |v, pid| {
            if pid != 0 {
                return;
            }
            let layout = v.rules.future_tree_layout();
            let again = v.player_decision_view(pid);
            assert_eq!(again.rules.future_tree_layout(), layout);
            for name in layout.techs.keys() {
                assert!(!v.host_research_prerequisites_revealed(*name));
            }
            for name in layout.civics.keys() {
                assert!(!v.host_civic_prerequisites_revealed(*name));
            }
            let mut seen = first.lock().unwrap();
            assert_eq!(*seen.get_or_insert_with(|| layout.clone()), layout);
            let same = layout.techs == actual.techs && layout.civics == actual.civics;
            let tech = v.available_techs(pid)[usize::from(same)];
            v.apply(pid, &Action::Research { tech }).unwrap();
        });
        assert_eq!((counts.applied, counts.dropped), (1, 0));
        assert_eq!(g.rules.future_tree_layout(), original);
        choices.push(g.players[0].research.clone().unwrap());
    }
    assert!(choices.windows(2).all(|pair| pair[0] == pair[1]));
}

#[test]
fn the_host_still_offers_real_future_choices_as_the_gateways_open() {
    let mut g = table(2, 0);
    for (name, spec) in g.rules.techs.iter() {
        if !spec.random_prereqs {
            g.players[0].techs.insert(*name);
        }
    }
    for (name, spec) in g.rules.civics.iter() {
        if !spec.random_prereqs {
            g.players[0].civics.insert(*name);
        }
    }
    g.board_written();
    let techs = g.available_techs(0);
    let civics = g.available_civics(0);
    let real = g.rules.clone();
    let counts = play(&mut g, |v, pid| {
        if pid != 0 {
            return;
        }
        let again = v.player_decision_view(pid);
        for seen in [&*v, &again] {
            for &tech in &techs {
                assert_eq!(seen.host_can_research(pid, tech), Some(true));
                assert_eq!(seen.rules.techs[tech].cost, real.techs[tech].cost);
                assert_eq!(seen.rules.techs[tech].requires, real.techs[tech].requires);
            }
            for &civic in &civics {
                assert_eq!(seen.host_can_progress_civic(pid, civic), Some(true));
                assert_eq!(seen.rules.civics[civic].cost, real.civics[civic].cost);
                assert_eq!(
                    seen.rules.civics[civic].requires,
                    real.civics[civic].requires
                );
            }
        }
        v.apply(pid, &Action::Research { tech: techs[0] }).unwrap();
        v.apply(pid, &Action::Civic { civic: civics[0] }).unwrap();
    });
    assert_eq!((counts.applied, counts.dropped), (2, 0));
}
