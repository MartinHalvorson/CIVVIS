//! Validate private Premier League Season 6 drafts before generating a board.
//! The Firaxis lobby reads the same catalog. A legal pick and a leader the
//! simulator can play are separate checks, including for alternate personas.

pub mod expanded;

use crate::shared_sort::SharedSort;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    Ban,
    Pick,
}

#[derive(Deserialize)]
pub struct Catalog {
    pub format: String,
    pub maps: [String; 9],
    pub teams: [u8; 8],
    pub order: [(u8, Step); 24],
    pub coastal: BTreeSet<String>,
    pub civilizations: BTreeMap<String, String>,
}

pub fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str(include_str!("premier/roster.json")).expect("Premier practice roster")
    })
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Bans {
    pub maps: Vec<String>,
    pub leaders: Vec<String>,
}

impl Bans {
    fn sets(&self) -> Result<(BTreeSet<&str>, BTreeSet<&str>), String> {
        let roster = catalog();
        let maps: BTreeSet<_> = self.maps.iter().map(String::as_str).collect();
        let leaders: BTreeSet<_> = self.leaders.iter().map(String::as_str).collect();
        if !matches!((maps.len(), leaders.len()), (0, 0) | (2, 8))
            || maps.len() != self.maps.len()
            || leaders.len() != self.leaders.len()
            || self.maps.iter().any(|m| !roster.maps.contains(m))
            || self
                .leaders
                .iter()
                .any(|l| !roster.civilizations.contains_key(l))
        {
            return Err("invalid automatic round bans".into());
        }
        Ok((maps, leaders))
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Draft {
    pub format: String,
    pub automatic: Bans,
    pub map_bans: Vec<(u8, String)>,
    pub map: String,
    pub actions: Vec<(u8, Step, String)>,
    pub seats: [String; 8],
}

impl Draft {
    /// With no history, accept a valid set of announced automatic bans.
    /// With a history, check membership irrespective of announcement order.
    pub fn validate(&self, expected: Option<&Bans>) -> Result<(), String> {
        let roster = catalog();
        if self.format != roster.format {
            return Err("unrecognized draft".into());
        }
        let blocked = self.automatic.sets()?;
        if let Some(expected) = expected {
            if blocked != expected.sets()? {
                return Err("incorrect round bans".into());
            }
        }
        let (mut maps, mut leaders) = blocked;
        for (i, (team, name)) in self.map_bans.iter().enumerate() {
            if *team != 1 + (i % 2) as u8 || !roster.maps.contains(name) || !maps.insert(name) {
                return Err(format!("invalid map ban {}", i + 1));
            }
        }
        if maps.len() + 1 != roster.maps.len()
            || !roster.maps.contains(&self.map)
            || maps.contains(self.map.as_str())
        {
            return Err("incorrect map survivor".into());
        }
        if self.actions.len() != roster.order.len() {
            return Err("expected 24 actions".into());
        }
        let east_west = self.map == "east_west";
        let mut picks = BTreeMap::new();
        for (i, (team, step, leader)) in self.actions.iter().enumerate() {
            if (*team, *step) != roster.order[i] {
                return Err(format!("incorrect order at action {}", i + 1));
            }
            let civ = roster.civilizations.get(leader);
            if civ.is_none()
                || (east_west && civ.map(String::as_str) == Some("CIVILIZATION_MALI"))
                || !leaders.insert(leader)
            {
                return Err(format!("unavailable leader at action {}", i + 1));
            }
            if *step == Step::Pick {
                picks.insert(leader, *team);
            }
        }
        for (slot, leader) in self.seats.iter().enumerate() {
            let team = roster.teams[slot];
            if picks.remove(leader) != Some(team) {
                return Err(format!(
                    "seat {slot} requires a distinct pick for team {team}"
                ));
            }
            if east_west
                && roster.coastal.contains(leader)
                && roster.teams[..slot].iter().filter(|&&t| t == team).count() >= 2
            {
                return Err(format!("coastal leader in front line at seat {slot}"));
            }
        }
        Ok(())
    }
}

/// Count completed fixtures once, including the final map after any remap.
/// Reset only the winners of each count. Stable IDs break private series ties.
pub fn rotation(rounds: &[Vec<Draft>]) -> Result<Bans, String> {
    fn take(counts: &mut BTreeMap<String, usize>, n: usize) -> Result<Vec<String>, String> {
        if counts.len() < n {
            return Err("too few distinct results to determine round bans".into());
        }
        let mut ids: Vec<_> = counts.keys().cloned().collect();
        ids.sort_by_shared(|a, b| counts[b].cmp(&counts[a]).then(a.cmp(b)));
        ids.truncate(n);
        for id in &ids {
            counts.remove(id);
        }
        Ok(ids)
    }
    let mut automatic = Bans::default();
    let mut maps = BTreeMap::new();
    let mut leaders = BTreeMap::new();
    for games in rounds {
        if games.is_empty() {
            return Err("expected a nonempty round".into());
        }
        for game in games {
            game.validate(Some(&automatic))?;
            *maps.entry(game.map.clone()).or_default() += 1;
            for leader in &game.seats {
                *leaders.entry(leader.clone()).or_default() += 1;
            }
        }
        automatic = Bans {
            maps: take(&mut maps, 2)?,
            leaders: take(&mut leaders, 8)?,
        };
    }
    Ok(automatic)
}

#[cfg(test)]
mod tests;
