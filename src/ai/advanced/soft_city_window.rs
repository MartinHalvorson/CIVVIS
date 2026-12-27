//! `first-capital-strikes-the-open-window`, beyond the first capital: a
//! neighbour's unwalled city within reach of our soldiers opens the war.
//!
//! ## Why
//!
//! The first rival city the live Deity Domination seat took in over ninety
//! games of 2026-11-11 was not the product of any opening. Gran Colombia
//! `civvis-20261111T202441Z` (four players, Pangaea, Online) opened a
//! defensive faith war on Macedon at turn 72, at 238 power against 188, and
//! at turn 74 held Alexandria Troas: a city Macedon had founded beside our
//! border a few turns earlier, with no walls and our soldiers already
//! standing near it. Every road to war in the controller prices empires or
//! a named, staged objective. None of them reads a soft city that lies
//! within two turns of soldiers we already have.
//!
//! ## What the gene does
//!
//! At peace with every major, with no early conquest opening standing, no
//! home city threatened and outside a Recovery plan, the seat looks at each
//! city of each met major it may legally declare on and declares a surprise
//! war for the best one that passes all of these:
//!
//! - the city has no walls built;
//! - at least [`SOFT_CITY_BODIES`] of our land melee soldiers at
//!   [`SOFT_CITY_BODY_HEALTH`] or more stand within [`SOFT_CITY_REACH`]
//!   tiles of it (Scouts and civilian escorts do not count);
//! - the centre, read as it will fight (its strength as last seen, or the
//!   strongest of the owner's soldiers within two tiles plus the six a
//!   palace and a wall level add to a garrison, whichever is more), is at
//!   most `FIRST_CAPITAL_MELEE_MARGIN` above our best such soldier;
//! - those soldiers' mean blows over [`SOFT_CITY_STRIKE_TURNS`] turns exceed
//!   the city's health and its healing over those turns;
//! - the owner's visible army within `FIRST_CAPITAL_DEFENDER_REACH` tiles of
//!   the city does not outweigh them;
//! - the owner's public military power is at most
//!   `FIRST_CAPITAL_POWER_RATIO` times ours;
//! - the capture would hold (`campaign_city_requirement`).
//!
//! The war that follows is the shipped one: the campaign names the open
//! city, the board writes its Siege row and the peace desk closes it.
//! Nothing here moves a unit.
//!
//! Inert with the flag off, without `first-capital-before-the-walls` and
//! `early-conquest-opening`, and on any lane but Domination.

/// What a garrisoned soldier's strength gains in a capital behind one wall
/// level (`game/city.rs`: +3 each); charged to the strongest defender near
/// an ungarrisoned city, because it walks in when the war opens.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn SOFT_CITY_GARRISON_BONUS() -> f64 { crate::ai::knobs::f(1628, 6.0) }
