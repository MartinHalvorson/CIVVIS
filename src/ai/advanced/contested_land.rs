//! Contested land first: while the army can hold it, the ground between us
//! and the nearest neighbours is claimed before the ground behind us, and
//! the cities that claim it are walled and garrisoned.
//!
//! ★★★ THE SITE MODEL RUNS AWAY FROM EVERY NEIGHBOUR. Three terms price a
//! settle site by its distance from a rival, and all three point the same
//! way: `settlement_static_value_uncached` takes six points a tile off any
//! site under six tiles from a foreign city, `foreign_border_pressure` takes
//! four a tile (capped at forty) for rival-owned ground within three, and
//! `settlement_safety_penalty` adds the isolation term on top. Nothing pays
//! for the one thing a site between two empires has that a site behind us
//! does not: a rival's Settler is walking toward it. The land at our back is
//! ours whenever we want it; the land between us is whoever's settler
//! arrives first — and the live seat, priced this way, forward-settled only
//! when every other site was worse, then lost the city because nothing
//! defended it (memory `civvis-civ6-settler-lane`, T021044Z/T040537Z/
//! T045316Z: three forward cities, three wars, six cities lost — with no
//! army behind the claim). The operator's rule (2026-08-25): *more
//! aggressively claim land in the direction of our nearest neighbours, so
//! long as we have a decent military; claim this more contested land first
//! and defend it, and then claim the uncontested land when the contested
//! land runs out.*
//!
//! What the gene does, all of it inert while the flag is off:
//!
//! 1. **Fronts.** A front is a met, living major's city within
//!    [`CONTESTED_LAND_REACH`] of one of ours (a team-mate is no rival; a
//!    major we are at war with is the war planner's business, not the
//!    Settler's), paired with our city nearest it and the gap between them.
//!    Read once a turn ([`ContestedLandFrame`]) — the fronts are consulted
//!    for every candidate of every site scan.
//! 2. **Posture — "a decent military".** The credit below is paid only while
//!    our `military_power` is at least [`CONTESTED_LAND_POWER_RATIO`] of the
//!    strongest front's rival AND at least [`CONTESTED_LAND_MIN_DEFENDERS`]
//!    land combat units stand. Outmatched, the gene is silent and the shipped
//!    terms keep the Settler home.
//! 3. **The credit.** A site is contested when it lies BETWEEN us and a
//!    front — nearer their city than our city is, and nearer our city than
//!    their city is — and within [`CONTESTED_LAND_RADIUS`] of their city,
//!    the ring their own Settlers reach next. It earns
//!    [`CONTESTED_LAND_BASE`] plus [`CONTESTED_LAND_PER_TILE`] for every
//!    tile of the gap it closes, capped at [`CONTESTED_LAND_CAP`]; the best
//!    front pays. The credit joins `settle_value_visible` and the global
//!    prefilter, so a contested site is never dropped before it is priced.
//! 4. **The provocation is waived where the ground is contested.** A
//!    credited site pays no `foreign_border_pressure`: pressing the border
//!    is the point. Everywhere else the penalty stands, and the six-a-tile
//!    city-distance term stands everywhere — it is what keeps the claim off
//!    the rival's doorstep, where loyalty would take it back.
//! 5. **The frontier holds.** An own city within
//!    [`CONTESTED_LAND_FRONTIER_RADIUS`] of a met major's city is a frontier
//!    city: its first Walls are worth [`CONTESTED_LAND_FRONTIER_WALLS`] more
//!    in `production_value`, and in peacetime it wants a garrison when no
//!    unit stands on it (`BasicAi::garrison_assignments`, below any
//!    live pressure and nearest-to-the-neighbour first). Neither needs the
//!    posture: a frontier city outmatched needs its walls most.
//! 6. **When the contested land runs out**, no candidate carries a credit
//!    and the shipped ranking chooses the uncontested site — the fallback is
//!    the absence of the term, not a second rule.
//!
//! Counters: `contested_land:founded` (a city founded on a credited site).

use super::AdvancedAi;
use crate::ai::BasicAi;
use crate::game::Game;
use crate::Pos;

/// An own city within this of a met major's city is a frontier city.
pub(crate) const CONTESTED_LAND_FRONTIER_RADIUS: i32 = 8;

/// One front: a neighbour's city, our city nearest it, and the gap between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ContestedFront {
    pub(crate) rival: usize,
    pub(crate) their_city: Pos,
    pub(crate) our_city: Pos,
    pub(crate) gap: i32,
}

/// The fronts and the posture as they stood when first asked this turn.
/// Keyed on the turn, the seat, and the city and unit counts, so a founding
/// or a casualty re-reads them and a site scan of five hundred candidates
/// reads them once.
#[derive(Clone, Debug, Default)]
pub(crate) struct ContestedLandFrame {
    turn: Option<u32>,
    pid: usize,
    cities: usize,
    units: usize,
    pub(crate) fronts: Vec<ContestedFront>,
    pub(crate) posture: bool,
    /// Per-tile `(front_index, credit)` precomputed across the radius-8 disks
    /// around `fronts` when `posture` is true, so settle scans read each
    /// candidate tile in O(1) instead of scanning every front.
    by_tile: Vec<Option<(u32, f64)>>,
}

impl ContestedLandFrame {}

impl AdvancedAi {}

impl BasicAi {
    /// The geometry of `contested_frontier_city`, without the flag: the
    /// distance from `city` to the nearest city of a met, living major that
    /// is not a team-mate, when that is within
    /// [`CONTESTED_LAND_FRONTIER_RADIUS`].
    pub(crate) fn contested_frontier_distance_inner(
        g: &Game,
        pid: usize,
        city: Pos,
    ) -> Option<i32> {
        g.cities
            .values()
            .filter(|other| other.owner != pid)
            .filter(|other| {
                let owner = &g.players[other.owner];
                owner.alive
                    && !owner.is_minor
                    && !owner.is_barbarian
                    && g.has_met(pid, other.owner)
                    && !g.same_team(pid, other.owner)
            })
            .map(|other| g.wdist(other.pos, city))
            .min()
            .filter(|distance| *distance <= CONTESTED_LAND_FRONTIER_RADIUS)
    }
}
