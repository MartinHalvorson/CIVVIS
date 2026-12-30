//! Durable snapshot of an AI seat's cross-turn planning memory for saved games.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use super::{BasicAi, UnitMotion, WorkMark};
use crate::ai::VictoryTarget;
use crate::belief::BeliefState;
use crate::Pos;

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

fn is_zero_usize(v: &usize) -> bool {
    *v == 0
}

fn is_false(v: &bool) -> bool {
    !*v
}

/// Serializable representation of [`UnitMotion`] (the 6-turn livelock detector).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SavedUnitMotion {
    #[serde(default, skip_serializing_if = "VecDeque::is_empty")]
    pub tiles: VecDeque<Pos>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_turn: Option<u32>,
    #[serde(default)]
    pub work: WorkMark,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub fruitless: u32,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub resume_turn: u32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub looping: bool,
}

impl From<&UnitMotion> for SavedUnitMotion {
    fn from(motion: &UnitMotion) -> Self {
        Self {
            tiles: motion.tiles.clone(),
            observed_turn: motion.observed_turn,
            work: motion.work,
            fruitless: motion.fruitless,
            resume_turn: motion.resume_turn,
            looping: motion.looping,
        }
    }
}

impl From<SavedUnitMotion> for UnitMotion {
    fn from(saved: SavedUnitMotion) -> Self {
        Self {
            tiles: saved.tiles,
            observed_turn: saved.observed_turn,
            work: saved.work,
            fruitless: saved.fruitless,
            resume_turn: saved.resume_turn,
            looping: saved.looping,
        }
    }
}

/// Cross-turn reasoning state persisted per AI seat in a saved game envelope.
///
/// Empty collections and default scalars are elided so stateless or turn-1
/// seats add zero bytes to the serialized save.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SavedAiMemory {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub unit_motion: BTreeMap<u32, SavedUnitMotion>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub recovering_units: BTreeSet<u32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub patrol_targets: BTreeMap<u32, Pos>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub basic_settler_targets: BTreeMap<u32, Pos>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub settler_idle: BTreeMap<u32, (Pos, u32)>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub refused_city_sites: BTreeSet<Pos>,

    #[serde(default, skip_serializing_if = "is_false")]
    pub advanced_state: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub victory_target: Option<VictoryTarget>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forced_target_player: Option<usize>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub settler_targets: BTreeMap<u32, Pos>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub settler_last_seen: BTreeMap<u32, Pos>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settler_vanished: Vec<Pos>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub early_settler_homes: BTreeMap<u32, Pos>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub early_settler_released: BTreeSet<u32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub builder_targets: BTreeMap<u32, Pos>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub battle_planner_recovering: BTreeSet<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub major_war_since: Option<u32>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub last_campaign_progress: u32,
    #[serde(default, skip_serializing_if = "is_zero_usize")]
    pub last_city_count: usize,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub peace_until: u32,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub post_peace_stronger_wars: BTreeSet<usize>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub post_peace_hold_until: u32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub capture_stood_down: BTreeMap<u32, u32>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub racer_spy_found_pads: BTreeSet<u32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub racer_spy_searched: BTreeMap<u32, u32>,
    #[serde(default, skip_serializing_if = "BeliefState::is_empty")]
    pub belief: BeliefState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strategic_next_review: Option<u32>,
}

impl SavedAiMemory {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl BasicAi {
    pub(crate) fn save_basic_memory(&self) -> SavedAiMemory {
        SavedAiMemory {
            unit_motion: self
                .unit_motion
                .iter()
                .map(|(&uid, m)| (uid, SavedUnitMotion::from(m)))
                .collect(),
            recovering_units: self.recovering_units.iter().copied().collect(),
            patrol_targets: self
                .patrol_targets
                .iter()
                .map(|(&uid, &pos)| (uid, pos))
                .collect(),
            basic_settler_targets: self
                .settler_targets
                .iter()
                .map(|(&uid, &pos)| (uid, pos))
                .collect(),
            settler_idle: self.settler_idle.clone(),
            ..SavedAiMemory::default()
        }
    }

    pub(crate) fn restore_basic_memory(&mut self, saved: &SavedAiMemory) {
        self.unit_motion = saved
            .unit_motion
            .iter()
            .map(|(&uid, m)| (uid, UnitMotion::from(m.clone())))
            .collect();
        self.recovering_units = saved.recovering_units.iter().copied().collect();
        self.patrol_targets = saved
            .patrol_targets
            .iter()
            .map(|(&uid, &pos)| (uid, pos))
            .collect();
        self.settler_targets = saved
            .basic_settler_targets
            .iter()
            .map(|(&uid, &pos)| (uid, pos))
            .collect();
        self.settler_idle = saved.settler_idle.clone();
    }
}
