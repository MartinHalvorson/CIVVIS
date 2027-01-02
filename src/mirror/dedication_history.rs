//! Native boards do not run the simulator's era-trigger accumulator. Recover
//! the observable research and construction channels before an era choice.
//! These are lower bounds, not invented counts for conversions, trade-route
//! completions, combat, or exploration events that these snapshots cannot prove.
use super::{civvis_node_name, line_ranges_containing_rc, EVENTS_READ};
use crate::rules::Rules;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

/// What a board says of our eras.
#[derive(Clone, Debug, Default, Deserialize)]
pub(super) struct Observation {
    pub(super) kind: String,
    #[serde(default)]
    pub(super) run: String,
    pub(super) turn: u32,
    pub(super) world_era: Option<i64>,
    pub(super) boosted_techs: Option<BTreeSet<String>>,
    pub(super) boosted_civics: Option<BTreeSet<String>>,
    pub(super) cities: Option<Vec<City>>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(super) struct City {
    id: i64,
    buildings: Option<BTreeSet<String>>,
    districts: Option<Vec<District>>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct District {
    #[serde(rename = "type")]
    kind: String,
    x: i32,
    y: i32,
    complete: Option<bool>,
}

type Counts = BTreeMap<String, i64>;

fn add(counts: &mut Counts, trigger: &str, amount: usize) {
    if amount > 0 {
        *counts.entry(trigger.into()).or_default() += amount as i64;
    }
}

fn building_credit(counts: &mut Counts, rules: &Rules, native: &str) {
    let Some(name) = civvis_node_name(&rules.buildings, native, "BUILDING_") else {
        return;
    };
    let spec = &rules.buildings[name.as_str()];
    add(
        counts,
        "culture_building",
        usize::from(spec.yields.culture > 0.0),
    );
    add(
        counts,
        "science_building",
        usize::from(spec.yields.science > 0.0),
    );
    let era = spec
        .tech
        .and_then(|tech| rules.techs.get(&tech))
        .map(|tech| tech.era)
        .or_else(|| {
            spec.civic
                .and_then(|civic| rules.civics.get(&civic))
                .map(|civic| civic.era)
        })
        .unwrap_or(0);
    add(counts, "industrial_building", usize::from(era >= 4));
}

/// What the boards up to one of them say, read one by one.
#[derive(Clone, Default)]
pub(super) struct History {
    previous: Option<Observation>,
    current: Counts,
    last: Option<Counts>,
    techs: BTreeSet<String>,
    civics: BTreeSet<String>,
    buildings: BTreeSet<(i64, String)>,
    districts: BTreeSet<(i64, String, i32, i32)>,
}

impl History {
    /// Within-turn repeats are sets, not additional triggers. At an era boundary
    /// retain only activity witnessed before the transition; changes first seen
    /// in the boundary snapshot have ambiguous timing and do not inflate the
    /// preceding era. A reload's initial inventory is only a baseline.
    pub(super) fn observe(&mut self, observation: Observation) {
        if observation.kind != "state" {
            return;
        }
        let Some(era) = observation.world_era.filter(|era| *era >= 0) else {
            return;
        };
        let reset = self.previous.as_ref().is_some_and(|old| {
            old.run != observation.run
                || observation.turn < old.turn
                || old.world_era.is_some_and(|old_era| era < old_era)
        });
        if reset {
            *self = Self::default();
        }
        let previous = self.previous.as_ref();
        let current = &mut self.current;
        let same_era = previous.is_some_and(|old| old.world_era == Some(era));
        if let Some(old) = previous {
            if old.world_era != Some(era) {
                self.last = (old.world_era == Some(era - 1)).then(|| std::mem::take(current));
                current.clear();
            }
        }
        for (observed, old, seen, trigger) in [
            (
                &observation.boosted_techs,
                previous.and_then(|old| old.boosted_techs.as_ref()),
                &mut self.techs,
                "eureka",
            ),
            (
                &observation.boosted_civics,
                previous.and_then(|old| old.boosted_civics.as_ref()),
                &mut self.civics,
                "inspiration",
            ),
        ] {
            // What the board before said as well has been seen, all of it.
            let Some(observed) = observed.as_ref().filter(|now| old != Some(*now)) else {
                continue;
            };
            if same_era && old.is_some() {
                add(current, trigger, observed.difference(seen).count());
            }
            seen.extend(observed.iter().cloned());
        }
        for city in observation.cities.iter().flatten() {
            let old_city = previous
                .and_then(|old| old.cities.as_ref())
                .and_then(|old| old.iter().find(|old_city| old_city.id == city.id));
            if old_city == Some(city) {
                continue;
            }
            for building in city.buildings.iter().flatten() {
                if self.buildings.insert((city.id, building.clone()))
                    && same_era
                    && old_city.is_some_and(|old| old.buildings.is_some())
                {
                    building_credit(current, &Rules::shared(), building);
                }
            }
            for district in city
                .districts
                .iter()
                .flatten()
                .filter(|district| district.complete == Some(true))
            {
                if self
                    .districts
                    .insert((city.id, district.kind.clone(), district.x, district.y))
                    && same_era
                    && old_city
                        .and_then(|old| old.districts.as_ref())
                        .is_some_and(|old| {
                            old.iter()
                                .find(|entry| {
                                    entry.kind == district.kind
                                        && entry.x == district.x
                                        && entry.y == district.y
                                })
                                .is_none_or(|entry| entry.complete == Some(false))
                        })
                    && !matches!(
                        district.kind.as_str(),
                        "DISTRICT_CITY_CENTER" | "DISTRICT_WONDER"
                    )
                {
                    add(current, "district", 1);
                }
            }
        }
        self.previous = Some(observation);
    }
}

/// What the boards of a prefix of the kept log said. The Workshop's planner
/// cuts a board down when its turn is over, and reads it into this first.
#[derive(Clone, Default)]
pub(super) struct Kept {
    pub(super) history: History,
    /// Every board that starts before this byte has been read.
    pub(super) seen: usize,
    /// A file keeps the whole log, so an earlier request can start over.
    /// In the Workshop only the compactor advances the saved prefix.
    file_turn: Option<u32>,
}

impl Kept {
    pub(super) fn file() -> Self {
        Self {
            file_turn: Some(0),
            ..Self::default()
        }
    }

    fn through(&mut self, raw: &str, boards: &[(usize, usize)], turn: u32) -> Option<Counts> {
        let new = boards.partition_point(|&(start, _)| start < self.seen);
        let mut rows = boards[new..].iter().filter_map(|&(start, end)| {
            let observation = serde_json::from_str::<Observation>(&raw[start..end]).ok()?;
            Some((start, observation))
        });
        if let Some(last) = &mut self.file_turn {
            *last = turn;
            self.seen = raw.len();
            for (start, observation) in rows.by_ref() {
                if observation.turn > turn {
                    self.seen = start;
                    break;
                }
                self.history.observe(observation);
            }
            if self.seen == raw.len() {
                return self.history.last.clone();
            }
        }
        // A reload can put earlier turns after a future one. They still
        // count for this request, but cannot enter the prefix out of order.
        let mut history = self.history.clone();
        for (_, observation) in rows {
            if observation.turn <= turn {
                history.observe(observation);
            }
        }
        history.last
    }
}

/// Read no future turn.
pub(super) fn through(raw: &str, turn: u32) -> Option<Counts> {
    let boards = line_ranges_containing_rc(raw, "\"state\"");
    EVENTS_READ.with_borrow_mut(|slot| {
        let mut fresh = Kept::default();
        let kept = slot
            .as_mut()
            .filter(|read| read.is_current_text(raw))
            .map(|read| &mut read.dedications)
            .filter(|kept| kept.file_turn.is_none_or(|last| last <= turn))
            .unwrap_or(&mut fresh);
        kept.through(raw, &boards, turn)
    })
}

#[cfg(test)]
mod tests;
