//! `builders-dodge-visible-barbarians`: a Builder dodges currently visible
//! barbarian raiders in direct capture reach alongside at-war majors, without
//! fog-memory paralysis, and spends a final exposed charge rather than dying
//! with it unspent.
//!
//! **Why (300-game live-baseline forensic audit).** On `origin/main`,
//! `builders-work-through-raiders` disables the Settler capture lessons for
//! Builders (because 3-turn remembered fog sightings froze Builders for 40+
//! turns), and `builders-dodge-the-war-reach` restricts `builder_reach` to
//! non-barbarian war opponents (`war_only = true`). Production Builders
//! therefore have zero barbarian capture avoidance: across 300 paired whole
//! games on `rhai-5-live-whole`, CIVVIS lost **512 Builders to barbarians
//! (`1.71`/game; `2.54`/game in alive losses)** vs RHAI's `0.49`/game (3.5×
//! worse overall, ~7× worse per city).
//!
//! **The rule.** While armed on a planning seat (`self.plays_planning_rules()`):
//! 1. `builder_reach` includes **currently visible** (`seen_now == true`,
//!    verified by `g.sees` + `g.unit_visible_to`) barbarian combat units in
//!    exact 1-turn movement reach alongside `builders-dodge-the-war-reach`'s
//!    at-war majors, Free Cities, and city-states — while strictly excluding
//!    stale/remembered fog sightings of barbarians (`hostile_last_seen`).
//!    Because every Builder job picker (`builders.rs`, `production_first`,
//!    `commitments.rs`, `chop_feeds_the_long_build.rs`) already consults
//!    `builder_reach`, Builders immediately pivot to the next safe job in the
//!    empire instead of idling or walking into a visible raider.
//! 2. When an exposed 1-charge Builder stands on its target tile inside
//!    capture reach — or is trapped inside capture reach with no better
//!    escape tile — it spends its final charge on a legal worthwhile
//!    improvement (`Action::Improve`), securing the permanent tile improvement
//!    and removing the Builder before capture.
//!
//! Fog-honest: reads only currently visible barbarian units (`g.sees` +
//! `g.unit_visible_to`). Exact no-op when off, on `AdvancedAi::legacy()`, or
//! on frozen rival chairs (`set_rival_rules_frozen()`).

use super::*;

impl AdvancedAi {
    /// Whether `builders-dodge-visible-barbarians` is active on this seat.
    pub(super) fn builder_dodges_visible_barbarians(&self) -> bool {
        self.builders_dodge_visible_barbarians && self.plays_planning_rules()
    }

    /// Try to consume a 1-charge Builder's final charge on a worthwhile
    /// improvement on `current` so the tile gains its permanent improvement
    /// and the unit is removed before an adjacent hostile can capture it.
    fn spend_exposed_last_charge(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        current: Pos,
        strategy: GrandStrategy,
    ) -> bool {
        if g.units.get(&uid).is_none_or(|unit| unit.charges != 1) {
            return false;
        }
        let here = self.worthwhile_improvements(g, pid, current, strategy);
        let Some(&improvement) = here.first() else {
            return false;
        };
        if g.apply(
            pid,
            &Action::Improve {
                unit: uid,
                improvement,
            },
        )
        .is_ok()
        {
            self.builder_targets.remove(&uid);
            self.note_first_luxury_opened(g, pid, current, improvement.as_str());
            think!(self.journal(), Expansion, Decision,
                "Exposed final-charge Builder builds {} before capture", plain(improvement.as_str());
                "builders-dodge-visible-barbarians: spends its last charge at {current:?} rather than fleeing or being taken"; current);
            return true;
        }
        false
    }

    /// Builder capture-reach flee step with `builders-dodge-visible-barbarians`
    /// last-charge rescue. Exact passthrough to `civilian_flee_step` when off.
    pub(super) fn builder_flee_or_spend_last_charge(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        strategy: GrandStrategy,
    ) -> Option<bool> {
        if !self.builder_dodges_visible_barbarians() {
            return self.civilian_flee_step(g, pid, uid);
        }
        let current = g.units[&uid].pos;
        let reach = self.builder_reach(g, pid, current, civilian_safety::REACH_SCAN_RADIUS);
        if reach.is_empty() || self.civilian_safe_at(g, pid, uid, current, &reach) {
            return None;
        }
        // Standing on the intended job tile with only 1 charge left: finish
        // the job now (consuming the unit safely) instead of retreating away.
        if g.units[&uid].charges == 1
            && self.builder_targets.get(&uid) == Some(&current)
            && self.spend_exposed_last_charge(g, pid, uid, current, strategy)
        {
            return Some(true);
        }
        let fled = self.civilian_flee_from_reach(g, pid, uid, &reach, false);
        // Trapped inside capture reach with no escape tile: spend a final
        // charge on any legal worthwhile improvement here rather than handing
        // over a free Builder.
        if fled == Some(false)
            && g.units.get(&uid).is_some_and(|unit| unit.charges == 1)
            && self.spend_exposed_last_charge(g, pid, uid, current, strategy)
        {
            return Some(true);
        }
        fled
    }
}

#[cfg(test)]
#[path = "builders_dodge_visible_barbarians/tests.rs"]
mod tests;
