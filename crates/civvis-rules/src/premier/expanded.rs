//! Host identities from a verified BBG Expanded database. The ordinary game
//! keeps its own 77 choices, including where a historical name coincides.
use crate::leader_roster::LeaderPool;
use crate::leaders::Leader;
use crate::rules::Rules;
use crate::setup::{BaseRuleset, MapScript};
use serde::Deserialize;
use std::sync::OnceLock;

#[derive(Deserialize)]
struct Row<'a> {
    host: &'a str,
    civ: &'a str,
    name: &'a str,
    capital: &'a str,
    civilization: &'a str,
    leader_ability: &'a str,
    civilization_ability: Option<&'a str>,
}

pub struct Entry {
    pub leader: Leader,
    pub capital: &'static str,
    pub civilization: &'static str,
    pub leader_ability: &'static str,
    pub civilization_ability: Option<&'static str>,
}

pub fn all() -> &'static [Entry; 12] {
    static ENTRIES: OnceLock<[Entry; 12]> = OnceLock::new();
    ENTRIES.get_or_init(|| {
        let rows: [Row<'static>; 12] = serde_json::from_str(include_str!("expanded.json"))
            .expect("verified BBG Expanded leaders");
        rows.map(|row| Entry {
            leader: Leader {
                host: row.host,
                civ: row.civ,
                name: row.name,
                note: "",
            },
            capital: row.capital,
            civilization: row.civilization,
            leader_ability: row.leader_ability,
            civilization_ability: row.civilization_ability,
        })
    })
}

pub fn entry(host: &str) -> Option<&'static Entry> {
    all().iter().find(|row| row.leader.host == host)
}

/// Only this roster has host identities for the extra leaders. They
/// have no placement records for True Start Earth.
pub fn available_in(base: BaseRuleset, pool: LeaderPool, map: MapScript) -> bool {
    base == BaseRuleset::CplPractice && pool == LeaderPool::Civ6 && !map.is_true_start()
}

pub fn find(asked: &str) -> Option<&'static Leader> {
    let asked = asked.trim();
    all().iter().map(|row| &row.leader).find(|leader| {
        [
            leader.name,
            leader.host,
            leader.host.trim_start_matches("LEADER_"),
        ]
        .iter()
        .any(|s| s.eq_ignore_ascii_case(asked))
    })
}

/// A name by itself is insufficient. The active rules must have the exact
/// Expanded civilization trait, not a historical roster's neutral row.
pub fn has_identity(rules: &Rules, civ: &str) -> bool {
    let Some(spec) = rules.civs.get(civ) else {
        return false;
    };
    all().iter().any(|row| {
        row.leader.civ == civ
            && row.civilization_ability == Some(spec.ability.as_str())
            && row.leader.name == spec.leader
    })
}

#[cfg(test)]
mod tests;
