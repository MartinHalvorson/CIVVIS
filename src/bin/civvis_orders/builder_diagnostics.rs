//! Offline inspection of the configured AI's legal improvement scores.

use super::*;
use civvis::ai::{AdvancedAi, GrandStrategy};

fn strategy(args: &[String]) -> Result<GrandStrategy, &'static str> {
    if args.iter().any(|arg| arg == "--serve") {
        return Err("--explain-builders is offline and cannot be combined with --serve");
    }
    match arg_text(args, "--builder-strategy").as_deref() {
        Some("expansion") => Ok(GrandStrategy::Expansion),
        Some("science") => Ok(GrandStrategy::Science),
        Some("culture") => Ok(GrandStrategy::Culture),
        Some("religion") => Ok(GrandStrategy::Religion),
        Some("diplomacy") => Ok(GrandStrategy::Diplomacy),
        Some("conquest") => Ok(GrandStrategy::Conquest),
        Some("recovery") => Ok(GrandStrategy::Recovery),
        _ => Err("--explain-builders requires --builder-strategy expansion|science|culture|religion|diplomacy|conquest|recovery"),
    }
}

pub(super) fn explain(
    options: &Options,
    ai: &AdvancedAi,
) -> Result<serde_json::Value, &'static str> {
    let strategy = strategy(&options.args)?;
    let read = options.recording.load(options.turn);
    let (snapshot, state) = read.ok_or("no revealed terrain or no state yet")?;
    let live = options.recording.board(&snapshot, &state);
    let builders: Vec<_> = live
        .civ6_of
        .iter()
        .filter_map(|(&uid, &native)| {
            let mut result = ai.builder_job_diagnostics(&live.game, 0, uid, strategy)?;
            result["native_builder"] = native.into();
            Some(result)
        })
        .collect();
    Ok(serde_json::json!({
        "kind": "builder_diagnostics", "schema": 1,
        "turn": state.turn, "frame": state.frame,
        "strategy": strategy.as_str(), "builders": builders,
        "scope": "Fresh reconstructed board and configured CLI genome. No persistent AI memory, historical strategy inference, host-legality claim or orders."
    }))
}

#[cfg(test)]
#[path = "builder_diagnostics/tests.rs"]
mod tests;
