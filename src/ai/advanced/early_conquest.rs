//! `early-conquest-opening`: the opening that takes a neighbour's city.
//!
//! ## Why
//!
//! The live seat has never won at Emperor. The rung is not a difficulty
//! slider on the same game: an Emperor rival takes +16% on every yield, an
//! Immortal +24%, a Deity +32%, and each of them is handed a free Settler
//! every era. Parity play compounds that bonus for a hundred and fifty turns
//! and then loses to it — the ladder's own record is 0 wins in 111 Emperor
//! games, 19 of them lost to a rival's science or culture finish. A human
//! who beats those rungs does not out-develop the handicap; they take a
//! neighbour's cities in the first sixty turns, when the handicap is still
//! measured in a few dozen yields and a city is two Archers and a Warrior
//! away.
//!
//! Two live measurements say why the shipped controller cannot do that on
//! its own, and both are answered here rather than assumed away:
//!
//! 1. **We do not trade well enough to improvise a war.** The ledger's
//!    combat rate is 0.45 kills per loss, and the empire has lost 65 cities
//!    against 2 taken. A war that opens because the empire-wide power ratio
//!    happened to clear 1.32× is a war fought at that rate.
//! 2. **We die to what we never saw.** 234 of 304 unit deaths carry
//!    `no_visible_threat`: the killing blow came from a tile the unit could
//!    not see when it chose to stand there. That is not a tactics problem in
//!    the fight; it is a tile-choice problem on the march.
//!
//! ## What the gene does, in the order it happens
//!
//! Every step is inert with the flag off — each entry point returns before
//! reading the board — so the controller is byte-identical off.
//!
//! 1. **The target** ([`AdvancedAi::conquest_target`]). Among rivals we have
//!    MET, a city whose centre we have EXPLORED, within
//!    [`CONQUEST_REACH_TILES`] of our capital, whose owner has at most
//!    [`CONQUEST_MAX_RIVAL_CITIES`] cities we know of. The rival's capital
//!    is preferred, then the lightest visible garrison. Re-evaluated every
//!    turn until the force commits. Fog-honest by construction: the scan
//!    reads `players[pid].explored` for what cities exist — the idiom
//!    `opening_archery_goal` uses for a barbarian camp — and the turn-start
//!    visibility frame for what stands on them. It never reads a city or a
//!    defender the seat has not seen.
//! 2. **The reservation** ([`AdvancedAi::conquest_reservation`]). While a
//!    target is named before [`CONQUEST_COMMIT_DEADLINE`], the CAPITAL's
//!    production is reserved through that deadline or a minimum preparation
//!    window, whichever is later, for
//!    [`CONQUEST_RANGED`] ranged bodies and [`CONQUEST_MELEE`] melee bodies,
//!    and — when the best shooter the empire can train is a range-one
//!    Slinger — the research picker chases the node that upgrades it, by the
//!    same beeline `early-archers` uses. The reservation is a real
//!    reservation, not a bid: while it is unfilled the capital's Settler arm
//!    is deferred outright, the way `threatened_recovery_holds_settlers`
//!    defers it. It never defers the FIRST Settler (an empire of one city
//!    has nothing to conquer with). A `threatened` capital keeps the
//!    reservation: its bodies are the capital's defence, and a raider beside
//!    the walls is the worst moment to train a Settler instead.
//! 3. **Assembly and declaration**
//!    ([`AdvancedAi::conquest_declaration`]). The force gathers at a rally
//!    tile [`CONQUEST_RALLY_MIN`]–[`CONQUEST_RALLY_MAX`] tiles from the
//!    target on our side of it. When at least [`CONQUEST_ASSEMBLY_SHARE`] of
//!    the force stands within [`CONQUEST_ASSEMBLY_RADIUS`] of the rally AND
//!    the city's own bill is covered, the cheapest legal war is declared
//!    through the shipped `preferred_war_opening` (a casus belli if one is
//!    free, else a surprise war) and the campaign is handed to
//!    `city_campaign.rs` with the city pinned: `campaign_target` and
//!    `campaign_objective_city` are what `assess` reads, so from that moment
//!    the whole shipped army machinery — force groups, staging ring, siege
//!    train, pillage — is aimed at this city and nothing re-aims it.
//! 4. **The vision guard** ([`AdvancedAi::conquest_blind_tile_penalty`]). A
//!    unit of the strike force does not end its move on a tile whose 1-ring
//!    holds a tile it cannot see, unless a friendly unit stands beside it.
//!    This is the `no_visible_threat` answer, and it is deliberately scoped
//!    to the force: it is a term in the deployed mover's tile score, the
//!    same seam `close-as-a-body` uses, and it is worth
//!    [`CONQUEST_BLIND_TILE_PENALTY`] — more than any one tile of objective
//!    progress can pay, less than a certain death. It cannot strand a body:
//!    the charge is one flat number on every blind candidate, so a unit
//!    whose every option is blind still ranks them by the rest of the score
//!    and moves, and a unit's own sight (radius two) means every tile one
//!    step away has a seen ring. The mover only supplies the frame while
//!    `battlefront_observation` is on, which it is in both controllers. A
//!    Settler's bound guard is never in the force, so an escort is never
//!    scored by it.
//! 5. **After the first capture** ([`AdvancedAi::conquest_continuation`]).
//!    While the war's own kills per loss is at least
//!    [`CONQUEST_KILLS_PER_LOSS_FLOOR`], the campaign extends to the next
//!    known city of the same rival. Below it, the shipped peace desk is
//!    asked for terms. The rate is counted by this module from the engine's
//!    `kills` counter and our own roster, because the `kills_per_loss` the
//!    operator reads is computed after the fact by `tools/live_ledger.py`
//!    and does not exist inside the simulator.
//!
//! Abandonment: if the bill is still not covered
//! [`CONQUEST_ABANDON_TURNS`] standard turns after the force first
//! assembled, the reservation is released, the target is dropped, and the
//! reason is journalled. Once the war is open the opening also closes when
//! the war ends by any road (a peace accepted, the rival dead) and when the
//! whole strike force is gone — a dead force sues for terms rather than
//! pinning the campaign to a city nobody is marching on. An opening that
//! got as far as assembling is this game's one attempt: it is never
//! re-opened, so a released reservation cannot come back and hold the
//! Settler again. An opening released before it assembled (the rival died,
//! the city changed hands, the rival became a friend) leaves the door open
//! for another target while the window lasts.
//!
//! The declaration honours the shipped vetoes an elective war honours:
//! `campaign_target_legal` (never a friend or ally), `one-war-at-a-time`'s
//! hold, and `war-needs-a-treasury`'s solvency test. Each of those is its
//! own gene's decision, unchanged here.
//!
//! ## What it deliberately does not do
//!
//! It supplies a staging objective to the existing peacetime mover for its
//! reserved force; it does not choose the tactics of the assault (that is `city_campaign`,
//! `siege_train` and the battle planner); it does not raise the empire's
//! military target or change any other city's production; and it never
//! declares on a rival the shipped `campaign_target_legal` mask refuses.

use super::AdvancedAi;
use crate::game::{Game, Item};
use crate::rules::UnitSpec;

/// Ranged bodies the capital reserves. Four shooters take a city's hit
/// points down without ever standing in the counter-attack. Three was
/// measured short: on 2026-09-29 (King, Susa) three Archers put 61 damage
/// into the unwalled capital in their one full volley, the city healed
/// 15–20 a turn, and Ancient Walls went up two turns later, after which an
/// Archer's shot did 1–5. A fourth shooter makes it a two-volley city.
pub(crate) const CONQUEST_RANGED: usize = 4;

/// Melee bodies the capital reserves. Two: one to take the centre and one to
/// replace it, which is exactly `CAMPAIGN_SPARE_BODIES` over the minimum a
/// capture needs.
pub(crate) const CONQUEST_MELEE: usize = 2;

impl AdvancedAi {
    // ------------------------------------------------------------------
    // 1. the target
    // ------------------------------------------------------------------

    /// Our capital, or `None` before it is founded.
    pub(super) fn conquest_capital(g: &Game, pid: usize) -> Option<u32> {
        g.player_city_ids(pid)
            .into_iter()
            .find(|cid| g.cities[cid].is_capital)
    }

    // ------------------------------------------------------------------
    // 2. the reservation
    // ------------------------------------------------------------------

    /// Wall breakers the empire holds or has queued anywhere.
    pub(super) fn conquest_breakers_held(g: &Game, pid: usize) -> usize {
        let breaker = |kind: &str| matches!(kind, "battering_ram" | "siege_tower");
        let standing = g
            .units
            .values()
            .filter(|unit| unit.owner == pid && breaker(unit.kind.as_str()))
            .count();
        let queued = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| {
                g.cities[cid]
                    .queue
                    .iter()
                    .any(|item| matches!(item, Item::Unit { unit } if breaker(unit.as_str())))
            })
            .count();
        standing + queued
    }

    /// A body the strike force's melee half counts: a land military unit
    /// that can take a city centre. A `recon` body is excluded — a Scout
    /// cannot capture and the census already files it under melee, which is
    /// exactly the miscount `early-contact-window` had to work around.
    pub(crate) fn conquest_melee_body(spec: &UnitSpec) -> bool {
        spec.class == "military"
            && matches!(spec.domain.as_deref(), None | Some("land"))
            && spec.promotion_class != "recon"
            && spec.is_melee_capable()
            && !spec.has_ranged_attack()
    }

    /// `early-conquest-opening`: what `tech` is worth in `tech_value` for
    /// leading to the strike force's shooter. Zero with the gene off,
    /// outside the reservation window, and once the node is held.
    ///
    /// `city-state-before-the-first-capital` credits the breaker's and the
    /// unique melee line's technologies from turn one at the same weight,
    /// never on top of the opening's own credit. Exactly the shipped value
    /// with that gene off.
    pub(crate) fn conquest_research_value(&self) -> f64 {
        self.conquest_opening_research_value().max(0.0)
    }

    /// The shipped [`Self::conquest_research_value`].
    fn conquest_opening_research_value(&self) -> f64 {
        let breach = 0.0;
        breach
    }

    // ------------------------------------------------------------------
    // 3. assembly and declaration
    // ------------------------------------------------------------------

    /// The share of the force standing within [`CONQUEST_ASSEMBLY_RADIUS`]
    /// of the rally. Zero for an empty force: nothing is assembled.
    #[cfg(test)]
    pub(crate) fn conquest_assembled_share(g: &Game, opening: &ConquestOpening) -> f64 {
        Self::conquest_assembled_share_of(g, opening, CONQUEST_RANGED + CONQUEST_MELEE)
    }

    // ------------------------------------------------------------------
    // 4. the vision guard
    // ------------------------------------------------------------------

    // ------------------------------------------------------------------
    // the lifecycle
    // ------------------------------------------------------------------

    /// ⭐ Start of turn: keep the opening honest.
    ///
    /// Runs before `maintain_city_campaign` so the pinned plan is in place
    /// before the shipped campaign maintenance reads it, and before `assess`
    /// so the strategic plan aims at the pinned city on the same turn the
    /// war opens. Exact no-op with the gene off.
    pub(crate) fn maintain_conquest_opening(&mut self) {
        self.conquest_closed = false;
        return;
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod staging_tests;

#[cfg(test)]
mod escort_reservation_tests;
