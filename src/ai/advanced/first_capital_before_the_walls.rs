//! `first-capital-before-the-walls`: a Domination seat opens the early
//! conquest on the nearest rival capital it can walk to, while that capital
//! still stands behind Ancient Walls or none.
//!
//! ## Why
//!
//! Deity domination has never won here, and the first capital is where it is
//! lost. The eight Gran Colombia Deity domination games of 11-09 took one
//! capital between them (about t160-175); their wars started t119-151, when
//! rival capitals stood behind 300-400 wall HP and our guns were a tier
//! behind. Over the surviving Deity runs (same setup, current code) the
//! early-conquest opening never opened: 0 openings in 72 runs and 301
//! refusals, 183 of them "C is 11-17 tiles from the capital, past the 10 an
//! opening reaches" (`conquest-opening-stays-near`) and 118 the armed
//! `early-conquest-stands-down`, whose evidence is Emperor Gran Colombia
//! archer openings. Its naming deadline, `standard_duration(60)`, is turn 40
//! on Online speed.
//!
//! What the board offers in that window, from the same runs: at t50, 38 of 40
//! rival capitals had walls of 100 or less and a defence near 40; the
//! nearest rival capital on our landmass stood a median 15 tiles away
//! (p75 17, p90 19). Where that capital was charted by t55 within 20 tiles
//! (42 games), its walls read 200 from a median of about t80, and as early
//! as t46 (Buda, 081626Z).
//!
//! ## What the gene changes
//!
//! Only on a seat assigned the Domination lane, and only through the armed
//! `early-conquest-opening` machinery (reservation, rally, assembly, bill
//! preview, pinned campaign):
//!
//! 1. **The target** is the nearest rival ORIGINAL capital that is met and
//!    legal, charted (`explored`), within [`FIRST_CAPITAL_REACH_TILES`], walled
//!    to at most [`FIRST_CAPITAL_WALL_CEILING`] (Ancient), or to
//!    [`FIRST_CAPITAL_TOWER_CEILING`] (Medieval) once we know the Siege
//!    Tower's technology, and joined to our capital by
//!    a walk over charted, dry, passable ground our units may enter
//!    ([`AdvancedAi::first_capital_walk_is_charted`]). It replaces the
//!    shipped scan; the rival's city count is not capped.
//! 2. **No stand-down** on that target: `early-conquest-stands-down` does
//!    not apply.
//! 3. **The clock**: a capital can be named until standard turn
//!    [`FIRST_CAPITAL_NAMING_DEADLINE`] (63 on Online), and an opening gets
//!    [`FIRST_CAPITAL_PREPARATION_TURNS`] standard turns (30 on Online) of
//!    preparation from the turn it is named, or from the turn the empire
//!    holds [`FIRST_CAPITAL_SETTLER_CITIES`] cities if that is later: the
//!    capital trains the first two Settlers before its production is
//!    reserved. The real deadline is the walls, item 5. The armed
//!    `conquest-opening-needs-the-production` estimate (the capital alone
//!    training every missing body) is journalled, not a refusal: the other
//!    cities and the standing army fill the force too.
//! 4. **The force** leads with melee: [`FIRST_CAPITAL_MELEE`] melee bodies
//!    and [`FIRST_CAPITAL_RANGED`] shooters (the shipped total of six), so
//!    the unique melee line (Hypaspist, Hetairoi) carries the assault. The
//!    shipped breaker reservation (one, from the capital) buys a Battering
//!    Ram against Ancient Walls and, under the gene, a Siege Tower against
//!    Medieval Walls, which a Ram does not affect. Each
//!    of our cities keeps the land body standing on or beside it as its
//!    guard: the force never takes a city's last garrison, and the
//!    reservation trains the force on top of the guards.
//! 5. **Stand-down on the walls**: an opening that has taken nothing is
//!    released (or, once at war, asks for terms) when the target's walls go
//!    past Medieval, or past Ancient while we neither hold, queue nor can
//!    train a Siege Tower.
//! 6. **The declaration** keeps every shipped veto (bill preview, legality,
//!    one war at a time, treasury) but not `declaration-needs-production-
//!    parity`: a Deity neighbour out-produces us about four to one at t50
//!    (median 0.24 over the same runs), so parity would refuse every war the
//!    window allows. The local bill is the question here.
//! 7. **After the capital falls** the campaign goes on to the rival's next
//!    known city whatever its kills per loss, with the surviving force and
//!    the field army within [`FIRST_CAPITAL_REINFORCE_RADIUS`] of the
//!    captured city, and the between-captures peace desk stays shut. It
//!    still asks for terms when the whole force is gone.
//!
//! 8. **No friendship with the target**: our own declared-friendship offer
//!    (`befriend-the-strongest`) is withheld from the rival whose capital
//!    the opening stands on or would name, since a friendship forbids the
//!    declaration while it lasts.
//!
//! Everything else (Recovery and a threatened city still hold the march,
//! `one-war-at-a-time`, the treasury, the bill) is the shipped opening.
//! Inert with the flag off, without `early-conquest-opening`, and on any
//! other lane.

use super::early_conquest::{CONQUEST_MELEE, CONQUEST_RANGED};
use super::AdvancedAi;

/// Shooters in the reserved force. See [`FIRST_CAPITAL_MELEE`].
pub(crate) const FIRST_CAPITAL_RANGED: usize = 2;

/// Melee bodies in the reserved force: the bodies that strike the walls
/// beside the Ram and take the centre. Four and two keep the shipped total.
pub(crate) const FIRST_CAPITAL_MELEE: usize = 4;

const _: () =
    assert!(FIRST_CAPITAL_RANGED + FIRST_CAPITAL_MELEE == CONQUEST_RANGED + CONQUEST_MELEE);

impl AdvancedAi {}

#[cfg(test)]
mod tests;
