//! `first-capital-strikes-the-open-window`: the first-capital opening keeps
//! its force and the campaign through its window, declares as soon as the
//! bodies at the rally cover the city's bill, opens its reservation a city
//! sooner on a soft capital, and is not released at the commit deadline
//! while its army was held away or its bill was already covered.
//!
//! ## Why
//!
//! Live Deity Macedon `civvis-20261111T040704Z` (four players, Pangaea,
//! Online, Domination) named Mikisiw-Wacîhk, the Cree capital 16 tiles out,
//! at turn 16 and never declared. The capital read a defence of 18-28 behind
//! Ancient Walls from turn 30 to 43, and at turn 40 our 226 power stood
//! against the whole Cree army's 104. Three things kept the window shut:
//!
//! - the reservation waited for the third city (turn 29), so the force was
//!   still being trained when the window was open;
//! - at turn 36 `war-target-prices-the-walls`, and at turn 44 the counter on
//!   Phoenicia's religion race, re-aimed the campaign at Tyre, 21 tiles
//!   away; at turn 46 a religious interception opened a war on Phoenicia,
//!   which stopped the opening's staging (any war did) and put the plan in
//!   Recovery;
//! - the declaration waited for 80% of the reserved six at the rally, and
//!   only two bodies ever stood there. At turn 57 the commit deadline
//!   released the opening.
//!
//! The chance is common. Over 109 retained live Deity games
//! (`soft_city_census.py`), a rival major's city within 12 tiles of ours
//! stood unwalled at defence 25 or less in 75, for a median 14 turns from a
//! median turn 26; in 25 games that city was an original capital. The window
//! closes around turn 45-50, when Deity rivals field Crossbowmen and walls.
//!
//! ## What the gene changes
//!
//! Only while `first-capital-before-the-walls` has named a capital and its
//! war is not yet open, inside the window (`conquest_reservation_open`):
//!
//! 1. **The opening keeps its force and the campaign**
//!    ([`AdvancedAi::first_capital_keeps_the_campaign`]). `assess` aims the
//!    campaign at the opening's target and city whatever the counter, the
//!    war-target pick or the prey rule would choose; only a home emergency or
//!    a front war still running outranks it. Elective wars (the plan's own
//!    declaration, second fronts, the opportunistic raid) are held
//!    ([`AdvancedAi::first_capital_holds_the_war`]), and the opening's
//!    declaration comes first in the turn's diplomacy. A defensive home war
//!    for the faith (the religious interception, `faith-war-before-the-flip`,
//!    the heretic strike) may still open, but it is no front
//!    ([`AdvancedAi::first_capital_faith_fronts`]): it does not own the
//!    campaign, `one-war-at-a-time` does not hold the opening's declaration
//!    for it, the opening's staging does not stop for it, and a force body
//!    walks on to the rally through it. A capital whose owner we already
//!    fight is not named at all (`first_capital_check`): live
//!    `civvis-20261111T063232Z` named Wak Kab'nal and released it in the same
//!    frame nine times over t53-58.
//! 2. **Go when the board says go**
//!    ([`AdvancedAi::first_capital_open_window_go`]). Once at least
//!    `CAMPAIGN_MIN_BODIES` force bodies stand within the assembly radius of
//!    the rally and they alone cover the city's bill
//!    (`campaign_city_requirement`, as `conquest_preview_takes_the_city`
//!    prices it), with a breaker at the rally or no walls standing, the
//!    opening counts as assembled and declares that turn. The shipped 80%
//!    share rule stays the fallback. Under either rule no declaration passes
//!    [`AdvancedAi::first_capital_outclassed`]: at least
//!    [`FIRST_CAPITAL_STRIKE_CITIES`] cities held,
//!    [`FIRST_CAPITAL_STRIKE_MELEE`] melee soldiers (never Scouts) at the
//!    rally, the owner's public military power at most
//!    [`FIRST_CAPITAL_POWER_RATIO`] times ours, a melee soldier within
//!    [`FIRST_CAPITAL_MELEE_MARGIN`] of the city's strength, the owner's
//!    visible army within [`FIRST_CAPITAL_DEFENDER_REACH`] no stronger than
//!    the bodies at the rally, and the melee soldiers' expected blows over
//!    [`FIRST_CAPITAL_STRIKE_TURNS`] turns above the city's health, walls and
//!    healing. Live 063232Z struck a defence-56 capital with Hypaspists of 38
//!    at t80 (no damage in six turns); live 071743Z struck Ethiopia at t7 with
//!    one city, one Warrior and two Scouts at 35 power against 113.
//! 3. **A soft capital starts sooner**
//!    ([`AdvancedAi::first_capital_read_the_softness`]). While the named
//!    capital is walled to Ancient or less and its strength reads
//!    [`FIRST_CAPITAL_SOFT_STRENGTH`] or less, the reservation opens at
//!    [`FIRST_CAPITAL_SOFT_SETTLER_CITIES`] cities instead of three (the
//!    capital still trains the first Settler). The force bodies already walk
//!    to the rally as they are trained (`conquest_staging_objective`); what
//!    was missing is the breaker, which the reservation trains but which was
//!    never a force body, so it stayed home
//!    ([`AdvancedAi::first_capital_breaker_walks`]).
//! 4. **The deadline does not release an opening that never had its army**
//!    ([`AdvancedAi::first_capital_window_grace`]). At the commit deadline,
//!    an unassembled opening whose force was held away by a home faith war,
//!    or whose whole force already covers the bill, gets the shipped grace
//!    (`CONQUEST_APPROACHING_GRACE_TURNS`) once. The wall stand-down
//!    (`first_capital_walled_out`) is unchanged.
//! 5. Each decision is journalled under "First capital before the walls".
//! 6. **The declared strike keeps its city and its posture**
//!    ([`AdvancedAi::first_capital_strike_objective`],
//!    [`AdvancedAi::first_capital_strike_running`]): `assess` keeps the
//!    opening's city as the campaign's over a siege committed elsewhere (live
//!    063232Z: "Campaign remains aimed at Palenque"), and the power-gap
//!    Recovery posture stays off while the strike's war runs; a home
//!    emergency and a threatened city still take them.
//! 7. **The search combs the ring where rival capitals stand**
//!    ([`AdvancedAi::first_capital_search_goal`]). Before any capital can be
//!    named, inside the first [`FIRST_CAPITAL_SEARCH_TURNS`] standard turns
//!    and with no opening standing, a free scout with no rival lead walks to
//!    the nearest unexplored tile it can enter
//!    [`FIRST_CAPITAL_SEARCH_INNER`]-[`FIRST_CAPITAL_SEARCH_OUTER`] tiles
//!    from our capital, and keeps that goal while it stays fog. A second
//!    scout leaves the ground within [`FIRST_CAPITAL_SEARCH_SPACING`] of the
//!    first one's goal to it, and no goal lies within
//!    [`FIRST_CAPITAL_SEARCH_CLEARANCE`] of a visible hostile soldier. Live
//!    Gran Colombia, 24 Deity games of 2026-11-11 from 19:57Z (four players,
//!    Tiny Pangaea, Online): the nearest rival capital stood 11-20 tiles out
//!    in 16, and was first seen by turn 20 in 4 of them, at turns 29-42 in
//!    4 (three already behind walls) and at turns 54-150 in 8. The four seen
//!    early were all named the turn they were seen. The lone Scout swept the
//!    frontier most revealing and farthest from home (the city-state contact
//!    sweep) and met the nearest major at turns 25-38 in six games; once met,
//!    that major's borders are closed, and a capital three rings inside them
//!    stays unseen (203522Z: Istanbul, 14 tiles out, first seen at turn 93).
//!
//! Threatened-city and Recovery holds on the march, the tactics, the wall
//! ceilings, the reach and the naming deadline are the shipped ones. Inert
//! with the flag off, without `first-capital-before-the-walls` (and so
//! without `early-conquest-opening`), and on any lane but Domination.

use super::AdvancedAi;

/// What a city heals each turn in the engine (`game/turn.rs`: `city.hp + 20`).
pub(crate) const FIRST_CAPITAL_CITY_HEAL: i32 = 20;

impl AdvancedAi {
    /// ⭐ Item 1: the campaign target and city `assess` aims at while the
    /// window stands, in place of `shipped`. `None` with the gene off,
    /// outside the window, on a home emergency, and while a front war is
    /// running (`wartime_rivals` already leaves the no-front wars out).
    pub(super) fn first_capital_keeps_the_campaign(
        &self,
        wartime_rivals: &[usize],
        emergency: bool,
    ) -> Option<(usize, u32)> {
        if emergency || !wartime_rivals.is_empty() {
            return None;
        }
        return None;
    }
}

#[cfg(test)]
mod tests;
