use super::*;

fn game(seed: u64) -> Game {
    Game::new_full(2, 30, 20, seed, 200, 0, false)
}

fn randomized(g: &Game) -> Vec<Name> {
    g.rules
        .techs
        .iter()
        .filter(|(_, spec)| spec.random_prereqs && !spec.repeatable)
        .map(|(name, _)| *name)
        .collect()
}

/// Seat 0 holds every fixed technology: the gateways are done and the
/// first future column is shown.
fn at_the_future_era(seed: u64) -> Game {
    let mut g = game(seed);
    let fixed: Vec<Name> = g
        .rules
        .techs
        .iter()
        .filter(|(_, spec)| !spec.random_prereqs)
        .map(|(name, _)| *name)
        .collect();
    g.players[0].techs.extend(fixed);
    g
}

fn planned(g: &Game, pid: usize, belief: &mut SeatResearchBelief) -> Game {
    let mut view = g.clone();
    view.plan_on_the_shown_research_tree(pid, belief);
    view
}

#[test]
fn a_future_node_is_shown_once_one_prerequisite_is_researched() {
    let mut g = game(880_151);
    let node = randomized(&g)
        .into_iter()
        .find(|name| {
            let spec = &g.rules.techs[name];
            spec.requires.len() >= 2
                && spec
                    .requires
                    .iter()
                    .all(|parent| !g.rules.techs[parent].random_prereqs)
        })
        .or_else(|| {
            randomized(&g).into_iter().find(|name| {
                g.rules.techs[name]
                    .requires
                    .iter()
                    .all(|parent| !g.rules.techs[parent].random_prereqs)
            })
        })
        .expect("a first-column future technology");
    let parents = g.rules.techs[node].requires.clone();
    assert!(!g.shown_research_tree(0).0.contains_key(&node));

    g.players[0].techs.insert(parents[0]);
    let (shown, can) = g.shown_research_tree(0);
    assert_eq!(shown[&node], parents);
    assert_eq!(can[&node], parents.len() == 1);

    g.players[0].techs.extend(parents.iter().copied());
    assert!(g.shown_research_tree(0).1[&node]);
}

#[test]
fn every_fixed_technology_is_shown_with_its_prerequisites() {
    let g = game(880_151);
    let (shown, can) = g.shown_research_tree(0);
    let available: BTreeSet<Name> = g.available_techs(0).into_iter().collect();
    for (name, spec) in g
        .rules
        .techs
        .iter()
        .filter(|(_, spec)| !spec.random_prereqs)
    {
        assert_eq!(shown[name], spec.requires, "{name}");
        assert_eq!(can[name], available.contains(name), "{name}");
    }
}

#[test]
fn a_shown_node_waits_for_every_parent_to_be_shown() {
    // A node behind two future technologies, one researched and one whose
    // own parents are not: the host shows it, the mod does not export it.
    let (mut g, node, held, unseen) = (880_100..880_400)
        .find_map(|seed| {
            let g = game(seed);
            randomized(&g).into_iter().find_map(|name| {
                let parents = &g.rules.techs[&name].requires;
                let future: Vec<Name> = parents
                    .iter()
                    .filter(|parent| g.rules.techs[*parent].random_prereqs)
                    .copied()
                    .collect();
                (future.len() >= 2).then(|| (game(seed), name, future[0], future[1]))
            })
        })
        .expect("a second-column node with two future parents");
    g.players[0].techs.insert(held);
    assert!(!g.shown_research_tree(0).0.contains_key(&node));

    let opener = g.rules.techs[&unseen].requires[0];
    g.players[0].techs.insert(opener);
    let (shown, can) = g.shown_research_tree(0);
    assert_eq!(shown[&node], g.rules.techs[&node].requires);
    assert!(!can[&node]);
}

#[test]
fn a_hidden_node_carries_the_seats_guess_and_a_shown_one_the_draw() {
    // A game whose guess for some hidden node differs from the draw in its
    // parents and its column, so the test cannot pass on the draw alone.
    let g = (880_100..880_400)
        .map(at_the_future_era)
        .find(|g| {
            let guess = g.rules.with_guessed_future_techs(guess_seed(g.seed, 0));
            randomized(g).iter().any(|name| {
                let (guess, drawn) = (&guess.techs[name], &g.rules.techs[name]);
                !g.shows_technology(0, name)
                    && guess.requires != drawn.requires
                    && guess.cost != drawn.cost
            })
        })
        .expect("a game whose guess differs from its draw");
    let guess = g.rules.with_guessed_future_techs(guess_seed(g.seed, 0));
    let (shown, can) = g.shown_research_tree(0);
    let view = planned(&g, 0, &mut SeatResearchBelief::default());

    for name in randomized(&g) {
        let planned = &view.rules.techs[&name];
        if shown.contains_key(&name) {
            assert_eq!(planned.requires, g.rules.techs[&name].requires, "{name}");
            assert!(view.host_research_prerequisites_revealed(name));
        } else {
            assert!(!view.host_research_prerequisites_revealed(name));
            assert_eq!(planned.requires, guess.techs[&name].requires, "{name}");
        }
        // Civilization VI prices what it shows, and nothing else.
        let priced = if g.shows_technology(0, &name) {
            &g.rules
        } else {
            &guess
        };
        assert_eq!(planned.cost, priced.techs[&name].cost, "{name}");
    }
    assert_eq!(view.host_research_eligibility[&0], can);
    // The authoritative board keeps its draw.
    assert!(!g.host_research_prerequisites_revealed(randomized(&g)[0]));
}

#[test]
fn the_view_offers_exactly_what_the_board_can_research() {
    for seed in [880_151, 880_152, 880_153] {
        let mut g = at_the_future_era(seed);
        let first = g.shown_research_tree(0).1;
        let opened: Vec<Name> = first
            .iter()
            .filter(|(name, can)| **can && g.rules.techs[*name].random_prereqs)
            .map(|(name, _)| *name)
            .take(2)
            .collect();
        g.players[0].techs.extend(opened);
        let view = planned(&g, 0, &mut SeatResearchBelief::default());
        let offered: BTreeSet<Name> = view.host_research_eligibility[&0]
            .iter()
            .filter(|(_, can)| **can)
            .map(|(name, _)| *name)
            .collect();
        let board: BTreeSet<Name> = g.available_techs(0).into_iter().collect();
        assert_eq!(offered, board, "seed {seed}");
    }
}

#[test]
fn seats_guess_apart() {
    let g = (880_100..880_400).map(game).find(|g| {
        let one = g.rules.with_guessed_future_techs(guess_seed(g.seed, 0));
        let two = g.rules.with_guessed_future_techs(guess_seed(g.seed, 1));
        randomized(g)
            .iter()
            .any(|name| one.techs[name].requires != two.techs[name].requires)
    });
    assert!(g.is_some(), "every seat drew the same guess");
}

#[test]
fn a_faithful_chair_and_a_host_board_keep_their_tree() {
    let g = at_the_future_era(880_151);
    let chair = planned(
        &g,
        0,
        &mut SeatResearchBelief {
            knows_the_drawn_tree: true,
            ..SeatResearchBelief::default()
        },
    );
    assert!(Arc::ptr_eq(&chair.rules, &g.rules));
    assert!(chair.host_research_eligibility.is_empty());

    let mut host = g.clone();
    host.host_research_eligibility = Arc::new(BTreeMap::from([(0, BTreeMap::new())]));
    let view = planned(&host, 0, &mut SeatResearchBelief::default());
    assert!(Arc::ptr_eq(&view.rules, &g.rules));
    assert!(view.host_research_base_rules.is_none());
}

#[test]
fn a_repeated_frame_reuses_the_planning_tree() {
    let g = at_the_future_era(880_151);
    let mut belief = SeatResearchBelief::default();
    let first = planned(&g, 0, &mut belief);
    let second = planned(&g, 0, &mut belief);
    assert!(Arc::ptr_eq(&first.rules, &second.rules));
    assert!(!Arc::ptr_eq(&first.rules, &g.rules));

    let mut later = g.clone();
    let opened = *g
        .shown_research_tree(0)
        .1
        .iter()
        .find(|(name, can)| **can && g.rules.techs[*name].random_prereqs)
        .expect("a researchable future technology")
        .0;
    later.players[0].techs.insert(opened);
    let third = planned(&later, 0, &mut belief);
    assert!(third.host_revealed_research.len() >= first.host_revealed_research.len());
    assert!(third.host_research_eligibility[&0].get(&opened) == Some(&false));
}

/// A planning view's seed is its turn's. The seat's guess is its own for
/// the game: a later turn's view plans on the same tree.
#[test]
fn a_later_turn_plans_on_the_same_guess() {
    let g = at_the_future_era(880_151);
    let mut belief = SeatResearchBelief::default();
    let mut monday = g.clone();
    monday.seed = 11;
    monday.plan_on_the_shown_research_tree(0, &mut belief);
    let mut tuesday = g.clone();
    tuesday.seed = 12;
    tuesday.plan_on_the_shown_research_tree(0, &mut belief);
    assert!(Arc::ptr_eq(&monday.rules, &tuesday.rules));
}

/// What a seat is shown is kept until something it is made of changes.
#[test]
fn a_kept_tree_is_the_one_a_fresh_seat_is_shown() {
    let mut g = at_the_future_era(880_151);
    let mut belief = SeatResearchBelief::default();
    let same_as_fresh = |g: &Game, pid: usize, belief: &mut SeatResearchBelief| {
        let kept = planned(g, pid, belief);
        let (observations, eligibility) = g.shown_research_tree(pid);
        assert_eq!(kept.host_research_eligibility[&pid], eligibility);
        assert!(kept.host_revealed_research.iter().eq(observations.keys()));
        for (name, requires) in &observations {
            assert_eq!(&kept.rules.techs[name].requires, requires, "{name}");
        }
        kept
    };
    let first = same_as_fresh(&g, 0, &mut belief);
    let again = same_as_fresh(&g, 0, &mut belief);
    assert!(Arc::ptr_eq(
        &first.host_research_eligibility,
        &again.host_research_eligibility
    ));

    let hidden: Vec<Name> = randomized(&g)
        .into_iter()
        .filter(|name| !first.host_revealed_research.contains(name))
        .collect();
    g.players[0].boosted_techs.insert(hidden[0]);
    same_as_fresh(&g, 0, &mut belief);
    let opened = *g
        .shown_research_tree(0)
        .1
        .iter()
        .find(|(_, can)| **can)
        .expect("a technology to research")
        .0;
    g.players[0].techs.insert(opened);
    same_as_fresh(&g, 0, &mut belief);
    g.players[0].techs.remove(&opened);
    same_as_fresh(&g, 0, &mut belief);
    // One memory lent to another seat, or to a game of other rules.
    g.players[1].techs.insert(hidden[1]);
    same_as_fresh(&g, 1, &mut belief);
    let spec = g.edit_rules().techs.get_mut(hidden[1]);
    spec.unwrap().requires.truncate(1);
    same_as_fresh(&g, 1, &mut belief);
}
