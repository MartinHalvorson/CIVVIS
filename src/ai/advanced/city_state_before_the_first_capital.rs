//! `city-state-before-the-first-capital`: a Domination seat's early conquest
//! opening takes one nearby city-state as a stepping stone before, and
//! without spending, the opening on a rival capital.
//!
//! ## Why
//!
//! Deity domination has never won. At turn 50 the live Macedon seat has about
//! a quarter of a Deity rival's production and trades units at 0.45 kills per
//! loss, so `first-capital-before-the-walls` rarely even names a capital. What
//! the seat can beat early is a city-state. Over 110 retained live Deity games
//! on the live setup (Online, six players, Small Continents), a city-state
//! stood within twelve tiles of our capital in about 90% of them (nearest:
//! median 8 tiles, min 6). The nearest at turn 30: defence 24, Ancient Walls
//! (100, never more before about turn 70), population 4-5, about four
//! Warriors and no ranged strike; at turn 50 defence 35, population 6. A
//! suzerain sat on it in 14% of games at turn 30, 36% at 40, 62% at 50 and 83%
//! at 60. Nothing opened that war: the opening's scan skips minors, and the
//! armed `domination-ignores-city-states` keeps the mid-game campaign off
//! them (this gene leaves that alone).
//!
//! ## What the gene does
//!
//! Only on a seat assigned the Domination lane, only with
//! `early-conquest-opening` on, and only through that opening's machinery
//! (reservation, breaker reservation, rally, assembly, bill preview,
//! declaration, pinned campaign):
//!
//! 1. **The target** ([`AdvancedAi::city_state_stone_scan`]): a real
//!    city-state (not the Free Cities, not a barbarian) we have met, whose
//!    city centre we have charted, within [`STONE_REACH_TILES`] of our
//!    capital, walled to at most [`STONE_WALL_CEILING`], with no suzerain at
//!    all (a suzerain is handed the Protectorate War casus belli), one we may
//!    legally declare on, and whose visible field does not outclass our army
//!    (`outclassed_siege::field_outclasses`, the `city-state-harvest` test).
//!    Nearest first, then the lightest visible garrison. Tried only when the
//!    rival-capital scan names nothing, so a capital in hand comes first.
//! 2. **The clock**: named from the turn we hold [`STONE_CITIES`] cities
//!    (the capital trains the first Settler before anything is reserved)
//!    until standard turn [`STONE_NAMING_DEADLINE`] (50 on Online), never
//!    while a major is at war with us and never while `city-state-harvest`
//!    holds a name. A named stone's commit clock is at least that naming
//!    deadline plus the shipped approach grace, and while its force is still
//!    being raised (a body or the breaker missing) or walking to the rally,
//!    the clock does not release it at all before standard turn
//!    [`STONE_HOLD_DEADLINE`] (60 on Online), unless a major is at war with
//!    us ([`AdvancedAi::city_state_stone_commit_hold`]). Every other exit is
//!    unchanged, and a progress line is journalled every few turns.
//! 3. **The force**: [`STONE_MELEE`] melee bodies and [`STONE_RANGED`]
//!    shooters on top of each city's guard (the `first-capital-before-the-walls`
//!    guard rule), plus the shipped breaker reservation's Battering Ram
//!    against the walls, claimed ahead of the bodies once Masonry is known
//!    ([`AdvancedAi::city_state_stone_breaker_lead`]). The reservation trains
//!    whatever melee body scores best now (a Warrior, a Spearman, the unique
//!    line once it is in); the bill preview and the kill-time preview
//!    ([`AdvancedAi::city_state_stone_kill_time`]: the blows the melee bodies
//!    at the rally land before the centre kills them, against its health,
//!    walls and healing), not a unit list, decide readiness. From turn one, while a stone can still be named, research
//!    takes Masonry and then the technology of this civilization's own unique
//!    melee line when it out-fights a Warrior (read from `unique_to`/
//!    `replaces`: Macedon's Hypaspist, Iron Working) as a forced goal
//!    ([`AdvancedAi::city_state_stone_research_goal`]), behind only the
//!    capital-walls and opening-Archery emergencies; the `tech_value` credit
//!    (`conquest_research_value`) alone moved Masonry about ten points.
//!    The declaration waits for a standing breaker (the armed
//!    `opening-yields-to-walls` would otherwise stand the war down on its
//!    first turn). The shipped builder already opens a revealed strategic
//!    deposit (Iron) in our borders before any other tile
//!    (`BasicAi::unopened_strategic_source`), so nothing is added for it.
//! 4. **The declaration**: the shipped surprise war through `raid_opening`,
//!    with the shipped vetoes (bill preview, legality, `one-war-at-a-time`,
//!    treasury), never while a major is at war with us, and without
//!    production parity (a city-state has no handicap economy).
//! 5. **After**: the captured city is kept (never razed or liberated) and the
//!    opening closes WITHOUT closing the game's capital opening, so
//!    `first-capital-before-the-walls` names its target afterwards. Every
//!    other release is the shipped one; no second city-state is tried.
//! 6. While the war runs, [`AdvancedAi::apply_city_state_stone_to_strategy`]
//!    points the plan at the city and lifts a Recovery that has no threatened
//!    city and no major war (the `city-state-harvest` lesson: a small war read
//!    a power gap to an unfought major as "at war and losing ground").
//!
//! Live mirror city ids and minor seats are not stable from one frame to the
//! next, so the stone is keyed by its tile and its civilization and re-read
//! every turn ([`AdvancedAi::city_state_stone_maintain`]). The bridge spares
//! the stone from its envoy-reclaim peace (`civvis_orders`), and our own
//! envoys skip it while it stands.
//!
//! Inert with the flag off, without `early-conquest-opening`, and on any other
//! lane: every entry point returns before reading the board.

use super::AdvancedAi;

impl AdvancedAi {}

#[cfg(test)]
mod tests;
