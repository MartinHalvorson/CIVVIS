//! `deterrence-waits-for-the-income`: at peace, `near-rival-deterrence` (its
//! opening, `-opens-early` and `-holds-late` phases alike) trains no unit the
//! income cannot pay for.
//!
//! **The finding (live Deity Kongo, Science lane, 6 players, Continents,
//! Online; `civvis-20261118T045850Z`).** Canada, with a city within ten
//! tiles, read 4.0-6.5 times our power on the capital watch at t13-29 and
//! never declared. The deterrent trained a Warrior, an Archer or a Horseman
//! 26 times on 22 turns from t39 to t78, against 6.6 times our power at t39,
//! 1.9 at t60, 1.04 at t72 and 1.33 at t73 as Canada's own army grew (military
//! units 8 at t50, 14 at t65, 23 at t74, 27 at t80). An Archer is 1 Gold a turn
//! and a Warrior none: the unit bill went 3 → 16 Gold while gross income
//! stood at 5-15, so income read +1 at t50, 0 at t65, −1 at t68, −3 at
//! t74-80 and −10 at t84 on a treasury of 45-90 Gold. Sixteen of the 26 were
//! queued on a turn that opened at an income of zero or less. At t84-85
//! `bankruptcy-exits-the-drain-2` sold the Horses and disbanded three Archers
//! and the Galley. Science stood at 21 a turn at t80, and "held by near-rival
//! deterrence" postponed a city's first Campus on 38 city-turns from t35 to
//! t78.
//!
//! **What already existed, and the gap.** The deterrent is a claim: it runs
//! ahead of the governor and queues its unit with `Action::Produce`, and the
//! governor then keeps that head as a commitment (`deterrence_unit_holds`).
//! - `upkeep-waits-for-the-income` prices upkeep out of the governor's
//!   `production_value`, which the claim never asks, and only on a Domination
//!   seat from Online turn 120.
//! - Recovery (`live_war_economy_requires_recovery`: income below −0.5 and
//!   the treasury under 100 + 25 a city) sends the other queues to income
//!   work, but its preemption spares every land soldier as a defender
//!   (`science_recovery_preempts`).
//! - `upkeep-reserve` is a treasury floor for upgrades. `solvent-or-hold` holds the
//!   Domination modernizer and the amenity and upkeep cards.
//! - `bankruptcy-exits-the-drain-2` acts afterwards: it sells and disbands
//!   once the treasury is under five turns of the deficit.
//!
//! **What the gene does.** A deterrent candidate is passed over when its
//! upkeep would put the empire on Recovery's own line: income, less the
//! upkeep our cities' queue heads add when they complete, less the unit's,
//! is below [`DETERRENT_INCOME_FLOOR`] and the treasury is under
//! [`DETERRENT_RESERVE_BASE`] plus [`DETERRENT_RESERVE_PER_CITY`] a city.
//! The head the deterrent would displace counts with the others: it keeps
//! its progress and comes back. A unit that costs nothing waits too once
//! income is already under that line: those queues are the ones Recovery
//! needs. A unit's upkeep is the host's effective figure, the type's
//! maintenance less the slotted per-unit discount.
//!
//! **Why Recovery's reserve and not a runway.** `upkeep-waits-for-the-income`
//! lets an item start when the treasury covers fifteen turns of the deficit,
//! the decisive window of a war. A deterrent has no such window: it stands
//! until the neighbour leaves, so its upkeep is paid from income or not at
//! all. Through t73 this game's treasury of 65-90 Gold covered fifteen turns
//! of the projected deficit (2 to 5 Gold), so that runway would have passed
//! every deterrent queued in the six turns after income turned negative.
//!
//! **What it never touches.** The gate stands down while we are at war with
//! any major or city-state, while the plan reads a threatened city or plays
//! Recovery, and in a city attacked within the last four turns
//! (`upkeep_city_threatened`). It reads only the deterrent's own claim: the
//! governor, the emergency lanes, the capital's shooters
//! (`capital-archers-before-the-surprise`, two at most) and Walls are not
//! asked. A deterrent already at the head of a queue keeps its hold, at most
//! `DETERRENCE_MAX_QUEUED` of them.
//!
//! Off: nothing changes. Grep the journal for
//! `deterrence-waits-for-the-income:`.

use super::*;

impl AdvancedAi {}

#[cfg(test)]
mod tests;
