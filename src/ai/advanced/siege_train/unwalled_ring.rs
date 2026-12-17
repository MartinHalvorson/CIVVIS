//! `unwalled-ring-steps-in`: a fit melee member of a siege, two to
//! [`CLOSING_REACH`] tiles from a city with no standing wall, that
//! `swarm_close` did not send in to swing this turn, walks onto the nearest
//! free land tile of the city's ring it reaches this turn, where the hostile
//! blows that reach that tile (`approach_danger`) stay below its health. It
//! swings from the ring next turn through `siege_blow` / `swarm_blow`. Not the
//! reserved taker, which keeps its own step.
//!
//! **Why (live Emperor, the pin era of 2026-10-18).** In 12 of 20 Invest or
//! Reduce episodes against a city with its walls down (four turns or more,
//! three or more members staged) the city never fell below 150 of 200. Over
//! their 81 turns we struck it 57 times for about 9 a turn, while the ring
//! stood sealed on 2.2 of 6 tiles and the city healed 20 a turn. Healthy melee
//! stood two or three tiles out on 56 unit-turns against 30 on the ring:
//! `swarm_close` moves a member in only when it can still swing that turn,
//! which the city's zone of control rarely allows, and the fallback walk stops
//! at `CITY_STRIKE_RANGE` outside a strike an unwalled city does not have.
//! Norrköping (civvis-20261018T134130Z) held at 200/200 with no walls from turn
//! 116 to 125 with ten of twelve members staged; the two episodes whose city
//! did fall, Wente Mapu and Ostia, had the most melee on the ring.
//!
//! Off, nothing runs.

use super::*;

impl AdvancedAi {}
