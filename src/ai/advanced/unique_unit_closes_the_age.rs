//! `unique-unit-closes-the-dark-age`: a seat one to four Era Score short of a
//! Normal Age before the era closes researches its unique unit's unlock and
//! trains or buys the first one, a Historic Moment
//! (`MOMENT_UNIT_CREATED_FIRST_UNIQUE`, 4).
//!
//! ## What the live games say
//!
//! Deity Online, 49 games of 2026-11-10 from 14:00Z (measured by the session
//! holding the Pericles culture goal): Online eras end at t30, 50, 70, 90 and
//! 110. Entering the Classical era, 30 seats were Dark, 19 Normal, none
//! Golden; the Dark ones fell short by 1-6, 24 of them by four or less. A
//! first unique unit is +4, verified live (234921Z: 8 -> 12 at t36 with the
//! first Hoplite; 235747Z: 2 -> 6 at t31). In all seven Pericles games the
//! first Hoplite came at t31-59, after the Ancient era had closed; Bronze
//! Working came at t22-51.
//!
//! The Dark Age is what breaks the expansion: from the same two or three
//! cities at t30, Dark seats stood at 2.9 cities at t50 against 3.4, were
//! refused 4.4 Loyalty sites a game against 1.2, and lost a city in t30-50
//! in 6 of 30 games against 1 of 19. Across 25 finished games after 20Z, the
//! 14 that collapsed to two or fewer cities had 7 Loyalty flips, all in a
//! Dark Age, three of them two-to-four citizen cities at t38-42.
//!
//! ## What the gene does
//!
//! While the seat is 1 to 4 Era Score short of its Normal threshold, has
//! never made its unique unit, and the era's end is in sight (the host's
//! countdown, or the Online schedule before the countdown starts):
//! - research takes the unit's unlocking technology once its prerequisites
//!   are known (`AdvancedAi::unique_unit_age_tech`, in the goal list behind
//!   the endgame and ahead of the optional economic detours);
//! - the city that can finish the unit before the era ends starts it (the
//!   displaced head keeps its progress); if none can, it is bought with Gold
//!   above the upkeep floor.
//!
//! It never pulls the +4 forward when it would not turn a Dark Age into a
//! Normal one: after a Normal Age the next threshold is higher, so a +4 that
//! changes nothing now only moves the risk to the next era.

use super::*;

/// The Moment the first unique unit scores.
const UNIQUE_UNIT_MOMENT: &str = "MOMENT_UNIT_CREATED_FIRST_UNIQUE";

/// Standard turns of the first era. Online's first era closes at t30.
const FIRST_ERA_STANDARD: u32 = 45;

/// Standard turns of every later era. Online's later eras last 20 turns.
const LATER_ERA_STANDARD: u32 = 30;

impl AdvancedAi {
    /// The turn the world's current era is expected to close: the host's
    /// countdown when it runs, else the speed's era schedule.
    pub(super) fn unique_unit_era_end(g: &Game) -> u32 {
        g.world_era_countdown_end.unwrap_or_else(|| {
            let length = if g.world_era == 0 {
                FIRST_ERA_STANDARD
            } else {
                LATER_ERA_STANDARD
            };
            g.world_era_since
                .saturating_add(g.standard_duration(length))
        })
    }

    /// `age_closer_window`: whole turns a closer keeps in hand past a build's
    /// own turns before it claims a queue.
    pub(super) const AGE_CLOSER_SLACK: f64 = 2.0;

    /// Whether an age closer may claim a queue now: the build of `turns` must
    /// finish in whole turns strictly inside the era, and the era must be
    /// close enough that the seat could not reasonably earn the shortfall on
    /// its own first. Live Maya `civvis-t7-20261122T080226Z`: at t14, sixteen
    /// turns before the first era closed, the unique-unit claim took the
    /// capital's second Settler for a Hul'che; the Settler came back at t19
    /// and the second city at t27.
    pub(super) fn age_closer_window(left: u32, turns: f64) -> bool {
        let whole = turns.ceil();
        whole < left as f64 && left as f64 <= whole + 1.0 + Self::AGE_CLOSER_SLACK
    }

    /// Whether an age closer may spend Gold now: only once no build can still
    /// open its window, in the era's last turns.
    pub(super) fn age_closer_buys_now(left: u32) -> bool {
        left as f64 <= 1.0 + Self::AGE_CLOSER_SLACK
    }

    /// A city whose head an age closer never displaces: a Settler. Expansion is
    /// the strongest predictor of a Deity win in the live games (cities at t60:
    /// two or three, 1 win in 67; seven or more, 4 in 18).
    pub(super) fn age_closer_spares_the_head(g: &Game, cid: u32) -> bool {
        matches!(g.cities[&cid].queue.first(), Some(Item::Unit { unit }) if unit.as_str() == "settler")
    }

    /// The seat's own unique unit, cheapest first.
    pub(super) fn seat_unique_unit(g: &Game, pid: usize) -> Option<Name> {
        g.rules
            .units
            .iter()
            .filter(|(_, spec)| {
                spec.unique_to
                    .as_deref()
                    .is_some_and(|civilization| g.owns_civ_unique(pid, civilization))
            })
            .min_by(|a, b| a.1.cost.total_cmp(&b.1.cost).then(a.0.cmp(b.0)))
            .map(|(name, _)| *name)
    }
}

#[cfg(test)]
#[path = "unique_unit_closes_the_age_tests.rs"]
mod tests;
