use super::*;
use serde_json::json;

fn configured_agent(summary: &serde_json::Value) -> AdvancedAi {
    let mut agent = AdvancedAi::new();
    agent.enable_live_bridge_universe();
    let forced: Vec<&str> = summary["genome_treatments"]["forced"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tag| {
            crate::ai::GENES
                .iter()
                .find(|gene| Some(gene.tag) == tag.as_str())
                .unwrap()
                .tag
        })
        .collect();
    let reconstructed: BTreeSet<_> =
        crate::ai::gene_ledger::deployment_treatments_with_forced_live(&forced)
            .into_iter()
            .collect();
    let original: BTreeSet<_> = summary["genome_treatments"]["treatments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tag| tag.as_str().unwrap())
        .collect();
    assert_eq!(reconstructed, original);
    agent.apply_gene_ledger_with_forced_live(&forced);
    assert!(summary["withheld"].as_array().unwrap().is_empty());
    agent
}

fn under_ranged_fire(
    game: &Game,
    field: &mut super::super::battle_planner::DangerField,
    uid: u32,
    pos: Pos,
) -> bool {
    field.contributions(pos, uid).iter().any(|(source, blow)| {
        *blow > 0.0
            && source.is_some_and(|id| {
                id & super::super::battle_planner::STRUCTURE_SOURCE != 0
                    || game.units.get(&id).is_some_and(|unit| {
                        unit.owner != 0 && game.rules.units[unit.kind].has_ranged_attack()
                    })
            })
    })
}
