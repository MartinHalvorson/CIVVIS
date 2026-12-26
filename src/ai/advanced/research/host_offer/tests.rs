use super::*;
#[allow(unused_imports)]
use crate::chipcheck::{ChipCmp as _, PlatMath as _};

/// civvis-t7-20261123T123605Z t172: every fixed technology known, and the
/// drawn layout offers future technologies the host has not shown.
#[test]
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
        .max_by(|a, b| a.1.cost.chip_cmp(&b.1.cost).then(a.0.cmp(b.0)))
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
