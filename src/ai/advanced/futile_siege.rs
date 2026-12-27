//! `futile-siege-stands-down`: a Siege row that has sat in the Stage step
//! for [`FUTILE_TURNS`] assessed turns without taking anything off the
//! city, against an owner [`OUTMATCHED_RATIO`] times our military power or
//! more, leaves the Objective Board for [`STAND_DOWN_TURNS`] turns, and the
//! army stays home.
//!
//! Benchmark Lv 8 (Deity) 11-28, three rival-victory games, named by the
//! tourney reviewer as `futile-retake-muster-for-lost-city`:
//! - `civvis-t7-20261128T105028Z`: Khmer took our capital Munich; from t116
//!   to t170 the board kept "Siege Munich" (35 "advance for Siege Munich"
//!   task-force lines, 15 "Siege of Munich: stage"), walls 400/400 and city
//!   200/200 on every reading, "damage ready false with 308.8 turns / 3.4
//!   endurance", our power 524 against their 2039 at t145. Nothing was
//!   retaken; meanwhile Heidelberg, Cologne, Mainz and Ulm came under attack.
//! - `civvis-t7-20261128T084645Z`: "Siege of Buda: stage" from t140 to t159,
//!   ring 0/6 sealed, walls 400/400, "damage ready false with inf turns",
//!   power 179 against 1475 with three cities left.
//! - `civvis-t7-20261128T161917Z`: Siege of Lingapura in stage t154-t161,
//!   34 strength against a bill of 71, power 320 against 2356.
//!
//! The existing stand-downs read other things: `outclassed-siege-stands-down`
//! reads one-blow kills by the field defenders, `recovery-holds-the-muster`
//! reads the plan's Recovery, `siege-goes-on-the-forecast` reads the capture
//! forecast. None reads the plainest evidence: a muster that has been
//! staging for many turns while the city's walls and health have not moved,
//! against an owner whose army dwarfs ours.
//!
//! The reading, once per turn per city: the siege record is in
//! [`SiegeStage::Stage`], the owner's `Game::military_power` is at least
//! [`OUTMATCHED_RATIO`] times ours, and the city's walls plus health are no
//! more than [`PROGRESS_HP`] below where they stood on the streak's first
//! reading. Any reading that fails resets the streak (progress, a stage past
//! Stage, or our power catching up). A gap of more than [`GAP_TURNS`] turns
//! without a reading (the row held by another gene) restarts it. The
//! stand-down lifts early on any later turn whose reading finds the owner no
//! longer outmatching us. A city on an arena, or our own, is never read.
//!
//! The memory is keyed by the city's tile, as `outclassed-siege-stands-down`
//! keys it, because live city ids shift between frames. A stood-down city
//! still covers its neighbourhood against Destroy rows (the board pushes it
//! on `stood_down`). `Kind::OptIn`; with the gene off nothing is read or
//! remembered.
use super::siege_train::SiegeStage;
use super::AdvancedAi;
use crate::game::Game;

/// Assessed Stage turns without progress before the siege stands down.
/// Munich read ten such turns by t125, Buda by t149.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn FUTILE_TURNS() -> u32 { crate::ai::knobs::u(751, 10) }

/// How long a futile siege stays down.
pub(crate) const STAND_DOWN_TURNS: u32 = 20;

/// The owner's military power over ours at which a staging siege can be
/// futile. The three games read 3.9x, 8.2x and 7.4x.
pub(crate) const OUTMATCHED_RATIO: f64 = 2.0;

/// Walls plus health the city must lose from the streak's first reading to
/// count as progress (one gun's few hits; a healing city regains 20 a turn).
pub(crate) const PROGRESS_HP: i32 = 50;

/// Turns without a reading after which the streak starts again.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn GAP_TURNS() -> u32 { crate::ai::knobs::u(753, 5) }

/// One city's run of futile Stage readings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FutileRun {
    /// Assessed turns in the current streak.
    pub(crate) streak: u32,
    /// The last turn read.
    pub(crate) last: u32,
    /// The city's walls plus health on the streak's first reading.
    pub(crate) baseline: i32,
    /// The siege stays down before this turn.
    pub(crate) down_until: u32,
}

/// Whether the owner's army is [`OUTMATCHED_RATIO`] times ours or more.
pub(crate) fn outmatched(g: &Game, pid: usize, owner: usize) -> bool {
    g.military_power(owner) >= OUTMATCHED_RATIO * g.military_power(pid).max(1.0)
}

impl AdvancedAi {
    /// `futile-siege-stands-down`: read city `cid`'s siege for this turn;
    /// true when its Siege row stays off the board this assessment.
    pub(super) fn futile_siege_stood_down(&mut self, g: &Game, pid: usize, cid: u32) -> bool {
        if !self.futile_siege_stands_down || g.is_arena() {
            return false;
        }
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if city.owner == pid {
            return false;
        }
        let (pos, name) = (city.pos, city.name.clone());
        let standing = city.wall_hp.max(0) + city.hp.max(0);
        let outmatched = outmatched(g, pid, city.owner);
        let staging = self
            .sieges
            .get(&cid)
            .is_some_and(|siege| siege.stage == SiegeStage::Stage);
        let turn = g.turn;
        let run = self.futile_sieges.entry(pos).or_default();
        if turn < run.down_until {
            if outmatched {
                return true;
            }
            *run = FutileRun::default();
            return false;
        }
        if run.last == turn && run.streak > 0 {
            // A second assessment this turn reads what the first one did.
            return false;
        }
        let progressed = standing < run.baseline - PROGRESS_HP;
        if !staging || !outmatched || progressed || turn > run.last + GAP_TURNS() || run.streak == 0 {
            run.streak = u32::from(staging && outmatched);
            run.baseline = standing;
            run.last = turn;
            return false;
        }
        run.streak += 1;
        run.last = turn;
        if run.streak < FUTILE_TURNS() {
            return false;
        }
        let streak = run.streak;
        *run = FutileRun {
            down_until: turn + STAND_DOWN_TURNS,
            ..FutileRun::default()
        };
        crate::think!(self.journal(), Military, Decision,
            "Siege of {} stands down: the muster takes nothing", name;
            "futile-siege-stands-down: {streak} turns staging with the city's walls and health {standing} \
             (no {PROGRESS_HP} lost), against an owner at {:.1}x our power; the army stays home for {STAND_DOWN_TURNS} turns",
            g.military_power(city.owner) / g.military_power(pid).max(1.0);
            pos);
        true
    }
}

#[cfg(test)]
mod tests;
