//! `boost-planner`: the disciplined half of the boost problem — a short,
//! deadlined plan for the Eurekas and Inspirations the empire is about to walk
//! past, rather than another blanket chase.
//!
//! **The evidence.** At Emperor and above the handicap hands every rival a
//! flat science and culture multiplier (+16 % to +32 %) *and* free technology
//! and civic boosts. A boost is the one research multiplier the handicap does
//! not scale for us: 40 % of a node's cost (`data/techs.json`,
//! `data/civics.json`; Near Future Governance pays 90), earned by doing
//! something we were often going to do anyway. Measured on the live
//! King/Emperor ladder (ledger runs of 2026-08-30 to 2026-09-01, 32 runs past
//! turn 100, quoted in `advanced/chase_every_boost.rs`): of the technologies
//! the seat researched, **13–40 % had been boosted**; of the civics it
//! adopted, **0–26 %, typically 5–12 %**. A strong human boosts most of both
//! trees. That gap is the size of the whole late-game research deficit.
//!
//! **Why this is not another chase.** `chase-every-boost` (version one) closed
//! the *coverage* half — every trigger the engine can judge is now a chase —
//! and ships on. Its disciplined-looking sibling did not work:
//! `chase-every-boost-2` sits at rank 250 of `GENE_HEURISTIC_RANKING.md` with
//! a total on/off difference of **−0.57 %** and batch columns **−31 / −11 /
//! −3** per 10k seats, P(>0) 10.5 %. The lesson recorded there and in
//! `advanced/deity_habits.rs` is the same one twice: a premium that prices
//! *every* reachable trigger makes stale or irrelevant future boosts compete
//! with the current plan, and a city builds the trigger instead of the
//! Settler. Breadth is not the missing thing; **commitment with a deadline**
//! is.
//!
//! So this gene chases almost nothing. It looks only at the next
//! [`BOOST_HORIZON`] technologies and [`BOOST_CIVIC_HORIZON`] civics the
//! beeline is actually going to take, classifies each one's trigger by what it
//! would *cost the plan* to satisfy, and turns only the **cheap** ones — work
//! the empire already does — into at most [`BOOST_MAX_ACTIVE`] side
//! objectives, each carrying the turn it stops being worth anything.
//!
//! 1. **Horizon** ([`AdvancedAi::boost_horizon`]). The beeline picker's own
//!    comparator — `min_by(beeline_step_cost)` in `advanced_research` — run
//!    forward over the legal frontier, with the node under study first. Each
//!    entry carries its projected research start turn and a deadline.
//! 2. **Trigger cost table** ([`AdvancedAi::boost_trigger_class`]). Every
//!    horizon node's `BoostSpec` is read through the engine's own
//!    [`Game::boost_progress`] and classified `Satisfied`, `Cheap`,
//!    `Expensive` or `ImpossibleNow`. Only `Cheap` becomes a side objective.
//! 3. **Side objectives with deadlines**
//!    ([`AdvancedAi::boost_side_objectives`]). A cheap trigger becomes a
//!    [`BOOST_PREMIUM_PCT`] premium on the exact production or Builder choice
//!    that satisfies it, expiring at the node's deadline. The premium is a
//!    share of the choice's *own* positive value, so it re-orders
//!    near-equals and can never invent a reason to build something — and
//!    stacked on `chase-every-boost`'s own capped share it stays one (see
//!    [`AdvancedAi::boost_premium_on`]).
//! 4. **Journal.** Every creation, satisfaction and expiry is written with
//!    the boost's own name, so a run's `why.log` says what the planner
//!    committed to and whether it collected.
//!
//! Two things were designed and cut in review (2026-09-09), and the reasons
//! are recorded so they are not rebuilt by accident. A *research deferral*
//! — yield the picked node when its committed boost lands within three turns
//! — could only ever fire when the node itself cost at most those three
//! turns, so it defended at most 1.2 turns of research and asked the picker
//! to trust that any Builder with a charge, anywhere, would spend it next
//! turn. A *settle-site premium* for `coastal_city` (Sailing's 20-beaker
//! Eureka) would have moved a city site, the empire's least reversible
//! decision, for the smallest payout in the tree. Both classes now read
//! `Expensive`: a decision that must win on its own merits.
//!
//! Off, every entry point returns before reading anything and every path is
//! byte-identical.

use super::AdvancedAi;
use crate::name::Name;

/// Which decision a cheap trigger attaches its premium to.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum BoostAction {
    /// A Builder job: this improvement, under this constraint on the tile.
    Improvement {
        improvement: String,
        on: TileRequirement,
    },
    /// One more unit of this kind out of a city queue.
    Unit(String),
    /// One more district of this family.
    District(String),
    /// One more of this building, in a city that can already build it.
    ///
    /// Only reached with `boost-planner-builds` on: without that gene every
    /// `building:` trigger is `Expensive` and no objective of this shape is
    /// ever made.
    Building(String),
}

/// What the tile under a chased improvement must carry, in the spelling
/// `Game::boost_progress` counts it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum TileRequirement {
    /// `improvement:` — any owned tile.
    Any,
    /// `improvement_on_resource:` — any tile carrying any resource.
    AnyResource,
    /// `improve_resource:` — a tile carrying this named resource.
    Named(String),
}

/// One live side objective: a cheap trigger on a horizon node, the decision it
/// attaches to, and the turn it stops being worth anything.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct BoostSideObjective {
    /// The technology or civic whose boost this is.
    pub node: Name,
    /// `true` for a technology, `false` for a civic.
    pub techs: bool,
    /// The trigger verbatim, for the journal.
    pub trigger: String,
    /// The decision the premium attaches to.
    pub action: BoostAction,
    /// The last turn the premium is paid; see [`BoostHorizonNode::deadline`].
    pub deadline: u32,
    /// Research the boost grants at this game speed — the ranking key when
    /// more than [`BOOST_MAX_ACTIVE`] triggers are cheap.
    pub payout: f64,
}

/// The gene's whole state: the side objectives the empire has committed to,
/// and the turn and seat they were last advanced for. Objectives are carried
/// forward rather than re-derived, which is what gives their deadlines force;
/// see [`AdvancedAi::boost_planner_refresh`].
#[derive(Clone, Default)]
pub(super) struct BoostPlannerFrame {
    /// `(turn, pid)` the objectives below were computed for.
    stamp: Option<(u32, usize)>,
    objectives: Vec<BoostSideObjective>,
    /// Whether the empire-wide stand-down (defence) is in force this turn.
    defence_stand_down: bool,
}

impl AdvancedAi {
    // ---- the horizon ------------------------------------------------

    // ---- the trigger cost table -------------------------------------

    // ---- side objectives --------------------------------------------

    // ---- the premium ------------------------------------------------
}

#[cfg(test)]
mod tests;
