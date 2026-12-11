//! `declared-capture-is-the-objective` (opt-in): the city that let our own
//! declaration through `declaration-needs-a-capture` is the campaign's first
//! objective, and so the board's Siege row, for the window the gate read it
//! in.
//!
//! # Why
//!
//! T11 `civvis-t11-20261211T050021Z` (Lv 8 Deity, Byzantium, Culture lane):
//! at t102 the gate read "Gondar reads 85% within 7 turns (calibrated; raw
//! 100%), walls 0" and the seat declared on Ethiopia at 1073 power against
//! 250. The campaign's first objective had been Lalibela (walls 100) since
//! t99, and the board opened only "Siege Lalibela". Task force 38 (13-18
//! land units, 762-846 strength against a bill of 85-181) stood at `stage`
//! from t102 to t116 with "breakers: 0 gun(s) fit ... nothing to open the
//! walls"; walls 100/100 and city 200/200 were never touched, and no Siege
//! Gondar row ever stood. By t137 we offered peace at parity, with no city
//! taken. `civvis-t11-20261211T010236Z` t192 is the same shape: the gate
//! passed on Gadir while the objective stayed Ziz (walls 400) until t197.
//! Nothing carried the gate's city into the campaign planner.
//!
//! # The rule
//!
//! - **Latch:** the turn the gate reads [`CaptureVerdict::Go`] on a city of
//!   a major we were at peace with, and we are at war with that major later
//!   the same turn (the gate reads only rivals at peace, so the war is our
//!   own declaration), while the plan aims at that major and its first
//!   objective is another city.
//! - **Hold:** the plan's `target_city` is the gate's city through the
//!   window the gate read it in ([`OPEN_WINDOW`] open, [`WALLED_WINDOW`]
//!   walled). The plan is rewritten after the turn's strategy settles and
//!   again right after diplomacy, so the declaration turn's own board reads
//!   it. One journal line a turn.
//! - **Release:** the window closes, the war ends, the city changes hands,
//!   the plan re-aims at another rival or at a city of ours (a home
//!   emergency), or the gate's own reading of the city, re-read once a turn,
//!   falls below [`DECLARE_P`] or finds walls nothing in the corps opens.
//!
//! Faith wars use the ungated opener and wars declared on us never pass the
//! gate, so neither latches. Off, nothing reads the memo's readings and every
//! plan is what it was.

use super::{CaptureReading, CaptureVerdict, DECLARE_P};
#[cfg(doc)]
use super::{OPEN_WINDOW, WALLED_WINDOW};
use crate::ai::advanced::AdvancedAi;
use crate::game::Game;
use crate::think;

/// The latched city and its window.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DeclaredCapture {
    pub(crate) target: usize,
    pub(crate) city: u32,
    /// The objective the plan held at the declaration.
    pub(crate) displaced: Option<u32>,
    pub(crate) declared: u32,
    /// The last turn of the gate's window.
    pub(crate) until: u32,
    /// The turn of the last re-read, and whether it still held.
    read: Option<(u32, Result<f32, String>)>,
    journaled: Option<u32>,
}

impl AdvancedAi {
    /// `declared-capture-is-the-objective`: latch this turn's declaration,
    /// release a hold that no longer stands, and point the plan's first
    /// objective at the held city. Returns whether `self.plan` changed.
    /// `false` and untouched with the gene off.
    pub(in crate::ai::advanced) fn declared_capture_holds_the_plan(
        &mut self,
        g: &Game,
        pid: usize,
    ) -> bool {
        if !self.declared_capture_is_the_objective {
            return false;
        }
        self.latch_declared_capture(g, pid);
        let Some(mut hold) = self.declared_capture.take() else {
            return false;
        };
        if let Some(why) = self.declared_capture_release(g, pid, &mut hold) {
            let name = g
                .cities
                .get(&hold.city)
                .map_or_else(|| format!("city {}", hold.city), |c| c.name.clone());
            think!(self.journal(), Strategy, Strategy,
                   "Declared capture released: {}", name;
                   "declared-capture-is-the-objective: {why}; the campaign plans its objective again");
            return false;
        }
        let Some(plan) = self.plan.as_mut() else {
            self.declared_capture = Some(hold);
            return false;
        };
        let changed = plan.target_city != Some(hold.city);
        plan.target_city = Some(hold.city);
        if hold.journaled != Some(g.turn) {
            hold.journaled = Some(g.turn);
            let city = &g.cities[&hold.city];
            let displaced = hold
                .displaced
                .and_then(|cid| g.cities.get(&cid))
                .map_or_else(|| "no city".to_string(), |c| c.name.clone());
            let chance = match &hold.read {
                Some((_, Ok(chance))) => format!("{:.0}%", chance * 100.0),
                _ => "unread".to_string(),
            };
            think!(self.journal(), Strategy, Strategy,
                   "Campaign holds the declared capture {}", city.name;
                   "declared-capture-is-the-objective: the declaration of t{} passed on {} (now {chance}, walls {}), so it stays the first objective over {displaced} through t{}",
                   hold.declared, city.name, city.wall_hp.max(0), hold.until;
                   city.pos);
        }
        self.declared_capture = Some(hold);
        changed
    }

    /// A gate Go this turn on a major we are now at war with: our own
    /// declaration. Latched only while the plan aims at that major and its
    /// first objective is another city.
    fn latch_declared_capture(&mut self, g: &Game, pid: usize) {
        let fresh: Vec<(usize, CaptureReading)> = {
            let memo = self.declaration_capture_memo.borrow();
            if memo.turn != g.turn {
                return;
            }
            memo.go
                .iter()
                .filter(|(target, _)| g.is_at_war(pid, **target))
                .map(|(target, reading)| (*target, reading.clone()))
                .collect()
        };
        for (target, reading) in fresh {
            if self
                .declared_capture
                .as_ref()
                .is_some_and(|held| held.target == target && held.declared == g.turn)
            {
                continue;
            }
            let Some(plan) = self.plan.as_ref() else {
                return;
            };
            if plan.target_player != Some(target) || plan.target_city == Some(reading.city) {
                continue;
            }
            let displaced = plan.target_city;
            self.declared_capture = Some(DeclaredCapture {
                target,
                city: reading.city,
                displaced,
                declared: g.turn,
                until: g.turn + reading.window as u32,
                read: Some((g.turn, Ok(reading.chance))),
                journaled: None,
            });
            return;
        }
    }

    /// Why the hold ends this turn, or `None` while it stands.
    fn declared_capture_release(
        &self,
        g: &Game,
        pid: usize,
        hold: &mut DeclaredCapture,
    ) -> Option<String> {
        if g.turn > hold.until {
            return Some(format!("the window closed at t{}", hold.until));
        }
        if !g.is_at_war(pid, hold.target) {
            return Some("the war ended".to_string());
        }
        let Some(city) = g.cities.get(&hold.city) else {
            return Some("the city is gone".to_string());
        };
        if city.owner != hold.target {
            return Some(if city.owner == pid {
                "the city is ours".to_string()
            } else {
                "the city changed hands".to_string()
            });
        }
        let plan = self.plan.as_ref()?;
        if plan.target_player != Some(hold.target) {
            return Some("the campaign aims at another rival".to_string());
        }
        if plan
            .target_city
            .and_then(|cid| g.cities.get(&cid))
            .is_some_and(|c| c.owner != hold.target)
        {
            return Some("the campaign holds a city that is not theirs".to_string());
        }
        let stale = hold.read.as_ref().is_none_or(|(turn, _)| *turn != g.turn);
        if stale {
            let read = match self.declared_capture_reading(g, pid, hold.city) {
                None => Err("no soldier of ours stands in reach of it".to_string()),
                Some(reading) if reading.needs_breaker => Err(format!(
                    "walls {} stand and nothing in the corps opens them",
                    city.wall_hp.max(0)
                )),
                Some(reading) if reading.chance < DECLARE_P => Err(format!(
                    "the forecast fell to {:.0}% within {} turns, under the gate's {:.0}%",
                    reading.chance * 100.0,
                    reading.window,
                    DECLARE_P * 100.0
                )),
                Some(reading) => Ok(reading.chance),
            };
            hold.read = Some((g.turn, read));
        }
        match &hold.read {
            Some((_, Err(why))) => Some(why.clone()),
            _ => None,
        }
    }

    /// The gate's own reading of `cid` with this turn's pool in reach.
    fn declared_capture_reading(&self, g: &Game, pid: usize, cid: u32) -> Option<CaptureReading> {
        let pos = g.cities.get(&cid)?.pos;
        let pool = super::pool_in_reach(g, pid, pos);
        if pool.is_empty() {
            return None;
        }
        self.capture_reading(g, pid, cid, &pool)
    }
}

/// Record a Go reading for the latch. Read only with the gene on.
pub(super) fn remember_go(memo: &mut super::CaptureMemo, target: usize, verdict: &CaptureVerdict) {
    if let CaptureVerdict::Go(reading) = verdict {
        memo.go.insert(target, reading.clone());
    }
}
