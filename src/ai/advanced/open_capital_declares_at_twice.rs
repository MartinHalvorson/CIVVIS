//! `open-capital-declares-at-twice` (opt-in, Domination only): a seat holding
//! [`OPEN_CAPITAL_EDGE`] times its campaign target's steady military, while
//! the target's original capital stands with no walls inside the declaration
//! range and reachable by land, declares on that target as on prey.
//!
//! What it waives, and only for that target:
//!
//! - the Objective Board's two holds in `war_policy_declaration`
//!   (`war-policy-via-board`): "the Defend row at … is short N unit(s)" and
//!   "the Siege row for … asks N strength and M is staged on its ring";
//! - the staged-ring requirement of the declaration step itself (it joins
//!   `prey_is_declared_on_now`, the way `prey-is-declared-on` does);
//! - `declaration-needs-production-parity`: an open capital falls inside the
//!   first turns of the war or not at all, before the target's Production
//!   can reinforce it.
//!
//! What still applies: the Conquest plan, another major war, the treasury,
//! the declaration range, the coalition invitation, the denouncement and its
//! turns (the Formal War), `prey-waits-for-the-march` (the field army's march
//! to the objective), and `declaration-needs-a-capture` (the soldiers in reach
//! must forecast a capture before the war itself is declared). Melee and
//! cavalry take a city without walls with no breaker, so none is asked.
//!
//! **Why (live Immortal, 2026-11-15).** No Domination game of the day
//! declared a conquest war of its own. In the two that reached twice their
//! neighbour's power with its capital still open, the board held the war to
//! retirement:
//!
//! - civvis-20261115T172539Z: Arabia at 0.43-0.49 of our power t106-111,
//!   Cairo without walls 15 tiles from our nearest city; "the Defend row at
//!   Bad-Tibira is short 1 unit(s)" (x12) and "the Siege row for Damascus asks
//!   79 strength and 65 is staged on its ring in 2 bodies" (x7).
//! - civvis-20261115T181018Z: Germany at 0.47-0.50 t100-102 (its friendship
//!   lapsed at t99), Aachen without walls 11 tiles out; "the Defend row at
//!   Larsa is short 1 unit(s)" and "the Siege row for Hong Kong asks 122
//!   strength and -0 is staged".
//!
//! Both seats were out-produced about two to one (Arabia 110 against our
//! 62-71, Germany 229-247 against 112-123), so production parity would have
//! held them after the board. The Deity games of the same day never met the
//! condition: their neighbours' capitals were walled by turn 80.
//!
//! Off, nothing changes.

use super::*;

impl AdvancedAi {}

#[cfg(test)]
mod tests;
