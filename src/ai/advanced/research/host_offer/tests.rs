use super::*;

/// civvis-t7-20261123T123605Z t172: every fixed technology known, and the
/// drawn layout offers future technologies the host has not shown.
#[cfg(any())]
fn a_hidden_technology_the_drawn_layout_calls_available_is_not_ordered() {
    let mut g = Game::new(2, 24, 16, 21, 250, 0);
    g.turn = 172;
    g.world_era = 7;
    g.players[0].techs = g
        .rules
        .techs
        .iter()
        .filter(|(_, spec)| !spec.random_prereqs)
        .map(|(name, _)| *name)
        .collect();
    g.players[0].research = None;
    g.players[0]
        .science_projects
        .insert("launch_moon_landing".into());
    let randomized = |g: &Game, tech: &Name| g.rules.techs[tech.as_str()].random_prereqs;
    let drawn_open: Vec<Name> = g
        .available_techs(0)
        .into_iter()
        .filter(|tech| randomized(&g, tech))
        .collect();
    assert!(
        !drawn_open.is_empty(),
        "the drawn first column hangs off technologies the seat knows"
    );
    // The host shows one future technology, really behind Robotics: the
    // dearest column node (the last by name among equals), so the stock walk,
    // which takes the cheapest step and the first name among equals, never
    // lands on it by itself.
    let shown = g
        .rules
        .techs
        .iter()
        .filter(|(name, spec)| {
            spec.random_prereqs
                && !spec.repeatable
                && !spec.random_costs.is_empty()
                && name.as_str() != "smart_materials"
        })
        .max_by(|a, b| a.1.cost.total_cmp(&b.1.cost).then(a.0.cmp(b.0)))
        .map(|(name, _)| *name)
        .expect("the future era has column technologies");
    let mut tree: BTreeMap<Name, Vec<Name>> = g
        .rules
        .techs
        .iter()
        .filter(|(_, spec)| !spec.random_prereqs)
        .map(|(name, spec)| (*name, spec.requires.clone()))
        .collect();
    tree.insert(shown, vec![crate::name!("robotics")]);
    g.set_host_research_prerequisites(tree.clone()).unwrap();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: 172,
    };
    let ai = AdvancedAi::targeting(VictoryTarget::Science);

    // No answer from the host: the rules' offer stands, hidden nodes and all.
    assert!(AdvancedAi::host_offers_research(&g, 0, drawn_open[0]));
    let mut unanswered = g.clone();
    ai.advanced_research(&mut unanswered, 0, &plan);
    let walked = unanswered.players[0]
        .research
        .clone()
        .expect("research is chosen");
    assert_ne!(walked, shown.as_str());
    assert!(
        !unanswered.host_research_prerequisites_revealed(Name::new(&walked)),
        "the drawn layout walks a technology the host has not shown: {walked}"
    );

    // The host's answer: only the shown technology can be researched.
    g.host_research_eligibility = Arc::new(BTreeMap::from([(
        0,
        tree.keys().map(|node| (*node, *node == shown)).collect(),
    )]));
    assert!(AdvancedAi::host_offers_research(&g, 0, shown));
    assert!(!AdvancedAi::host_offers_research(&g, 0, drawn_open[0]));
    assert!(!AdvancedAi::host_offers_research(
        &g,
        0,
        crate::name!("robotics")
    ));
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some(shown.as_str()));

    // An export that lists only some nodes: a fixed technology it left out is
    // unknown, not refused; a drawn node it left out is hidden.
    g.host_research_eligibility = Arc::new(BTreeMap::from([(0, BTreeMap::from([(shown, false)]))]));
    assert!(AdvancedAi::host_offers_research(
        &g,
        0,
        crate::name!("nuclear_fusion")
    ));
    assert!(!AdvancedAi::host_offers_research(&g, 0, shown));
    assert!(!AdvancedAi::host_offers_research(&g, 0, drawn_open[0]));
}

/// Real Era Stop deletes the technologies after the last era of the game.
#[cfg(any())]
fn a_fixed_technology_the_host_does_not_have_is_not_ordered() {
    let mut g = Game::new(2, 24, 16, 21, 250, 0);
    let [pottery, writing] = [crate::name!("pottery"), crate::name!("writing")];
    let offers = |g: &Game, tech| AdvancedAi::host_offers_research(g, 0, tech);
    let mut tree: BTreeMap<Name, Vec<Name>> = (g.rules.techs.iter())
        .filter(|(_, spec)| !spec.random_prereqs)
        .map(|(name, spec)| (*name, spec.requires.clone()))
        .collect();
    tree.remove(&writing);
    g.set_host_research_prerequisites(tree.clone()).unwrap();
    assert!(offers(&g, writing), "a board without the host's answers");
    g.host_research_eligibility =
        std::sync::Arc::new(BTreeMap::from([(0, BTreeMap::from([(pottery, true)]))]));
    assert!(offers(&g, writing), "nobody asked yet: Pottery is missing");
    g.players[0].techs.insert(pottery);
    assert!(!offers(&g, writing), "the host would list it by now");
    let answers = g.host_research_eligibility.clone();
    let mut short = tree.clone();
    short.remove(&pottery);
    g.set_host_research_prerequisites(short).unwrap();
    g.host_research_eligibility = answers;
    assert!(
        offers(&g, writing),
        "a list without Pottery is not all of it"
    );
    tree.insert(writing, vec![pottery]);
    g.set_host_research_prerequisites(tree).unwrap();
    g.host_research_eligibility =
        std::sync::Arc::new(BTreeMap::from([(0, BTreeMap::from([(pottery, false)]))]));
    assert!(offers(&g, writing), "listed, with no answer");
}

/// Tech and Civic Shuffle hides the way there, for the roots of our tree too.
#[cfg(any())]
fn a_technology_the_shuffle_hides_is_not_ordered() {
    let mut g = Game::new(2, 24, 16, 21, 250, 0);
    let [mining, masonry, sailing] = ["mining", "masonry", "sailing"].map(Name::new);
    g.players[0].techs.insert(mining);
    let shown = BTreeMap::from([(mining, vec![])]);
    g.set_host_research_prerequisites(shown).unwrap();
    let answers = BTreeMap::from([(mining, false)]);
    g.host_research_eligibility = std::sync::Arc::new(BTreeMap::from([(0, answers)]));
    let offers = |g: &Game, tech| AdvancedAi::host_offers_research(g, 0, tech);
    assert!(offers(&g, sailing), "a root the export left out");
    g.game_modes.insert("GAMEMODE_TREE_RANDOMIZER".into());
    assert!(!offers(&g, masonry));
    assert!(!offers(&g, sailing));
}

/// The end of the tree is asked for as before: not every ruleset lists it.
#[cfg(any())]
fn a_repeatable_technology_the_host_did_not_list_stays_on_offer() {
    let mut g = Game::new(2, 24, 16, 21, 250, 0);
    let [last, before] = [crate::name!("writing"), crate::name!("pottery")];
    g.edit_rules().techs.get_mut(last).unwrap().repeatable = true;
    g.set_host_research_prerequisites(BTreeMap::from([(before, vec![])]))
        .unwrap();
    let answers = BTreeMap::from([(before, false)]);
    g.host_research_eligibility = std::sync::Arc::new(BTreeMap::from([(0, answers)]));
    g.players[0].techs.insert(before);
    assert!(AdvancedAi::host_offers_research(&g, 0, last));
}

/// A hidden technology of the first era holds the research window there, and
/// all the host offers can lie behind it. The seat takes one of those, and
/// orders nothing when there is none.
#[cfg(any())]
fn research_goes_on_when_all_in_its_window_is_hidden() {
    let mut g = Game::new(2, 24, 16, 21, 250, 0);
    let [mining, masonry, steam] = ["mining", "masonry", "steam_power"].map(Name::new);
    g.players[0].techs.insert(mining);
    assert!(BasicAi::era_window_techs(&g, 0).contains(&masonry));
    g.game_modes.insert("GAMEMODE_TREE_RANDOMIZER".into());
    g.set_host_research_prerequisites(BTreeMap::from([(mining, vec![]), (steam, vec![mining])]))
        .unwrap();
    let foreign = crate::name!("foreign_trade");
    g.set_host_civic_prerequisites(BTreeMap::from([(foreign, vec![])]))
        .unwrap();
    let ordered = |g: &Game, open: bool| {
        let mut g = g.clone();
        g.host_research_eligibility = Arc::new(BTreeMap::from([(
            0,
            BTreeMap::from([(mining, false), (steam, open)]),
        )]));
        g.host_civic_eligibility =
            Arc::new(BTreeMap::from([(0, BTreeMap::from([(foreign, open)]))]));
        BasicAi::default().research(&mut g, 0);
        (g.players[0].research.clone(), g.players[0].civic.clone())
    };
    let taken = |name: Name| Some(name.as_str().to_owned());
    assert_eq!(ordered(&g, true), (taken(steam), taken(foreign)));
    assert_eq!(ordered(&g, false), (None, None));
}
