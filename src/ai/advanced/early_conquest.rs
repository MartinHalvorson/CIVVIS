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

use super::city_campaign::CAMPAIGN_MIN_BODIES;
use super::{AdvancedAi, EmpireCounts};
use crate::game::{Action, Game, Item};
use crate::rules::UnitSpec;
use crate::shared_sort::SharedSort;
use crate::think;
use crate::world::TileBits;
use crate::Pos;
use std::collections::BTreeSet;

/// How far from our capital a target city may stand, in the wrapped world
/// distance every campaign reach in this controller is measured in
/// (`CAMPAIGN_REACH`, `CAMPAIGN_V2_REACH`, `rival_is_in_campaign_reach`).
///
/// Eighteen, not `CAMPAIGN_V2_REACH`'s twelve. On the live King seat's
/// four-player Tiny Pangaea (60×38) the nearest rival capital was first seen
/// 13–23 tiles from ours in the 2026-09-28/29 runs, so a twelve-tile reach
/// named a target in 4 of 21 games and the strike force the capital had
/// already trained stood at home. In the opening there is no field army to
/// pull across a frontier, and a Gran Colombia archer walks eighteen tiles in
/// six or seven turns.
pub(crate) const CONQUEST_REACH_TILES: i32 = 18;

/// `conquest-opening-stays-near`: how far from our capital a target city may
/// stand while the gene is on, in place of [`CONQUEST_REACH_TILES`].
///
/// The live King openings of 2026-10-04/05 (49 of them over 80 control
/// games, Gran Colombia, four players, Pangaea): the seven named on a city
/// ten or fewer tiles from the capital all declared, and four took their
/// city (Nobamba, Brisbane, Tilburg, Nicomedia). The forty-two named eleven
/// to eighteen tiles out took none. Nineteen of them released at the commit
/// deadline with the force's six nearest bodies still six to fourteen tiles
/// from a rally they never reached, eight lost the race to the rival's own
/// declaration, and the nine that declared put 0.03-0.47 shots a turn into a
/// city that heals 20 a turn and never fell. A far opening also holds the
/// game's one opening through the whole window: in seven of those games a
/// rival city ten or fewer tiles out came into view before turn 40 while the
/// far opening still stood.
pub(crate) const CONQUEST_NEAR_REACH_TILES: i32 = 10;

/// The most cities a rival may be KNOWN to hold and still be an opening
/// target. Beyond four the neighbour is no longer a small empire whose
/// capital is a decisive prize; it is a war, and this gene is an opening.
/// Four, not three: a King rival on Online speed holds three or four cities
/// by the turn its capital is first charted, so three closed the window on
/// the very turn the target became visible.
pub(crate) const CONQUEST_MAX_RIVAL_CITIES: usize = 4;

/// The last standard turn on which a new opening can be named. Sixty is the
/// end of the window in which the rung's handicap is still small and a city
/// is still defended by one or two Ancient bodies. An opening named late in
/// this window may finish its minimum preparation after turn sixty.
pub(crate) const CONQUEST_COMMIT_DEADLINE: u32 = 60;

/// Standard turns a resumed controller may still name an opening past
/// [`CONQUEST_COMMIT_DEADLINE`]. The decider's memory does not survive a
/// freeze reload. Live King 2026-10-03T110427Z named Tenochtitlan at turn
/// 39 (deadline 40 at this speed), froze at turn 42, and the process that
/// resumed the turn-41 autosave started past the deadline with no opening.
/// The reserved bodies drifted, and the war came at turn 78 under the
/// ordinary desk, when Archers previewed 3-5 damage against the city.
pub(crate) const CONQUEST_RESUME_GRACE_TURNS: u32 = 5;

/// A target first seen near the end of that window still needs time to
/// assemble the five reserved bodies. On Online speed the standard deadline
/// is turn 40: the King Gran Colombia seat named Trà Kiệu on turn 36, then
/// released the opening on turn 40 before any force could assemble. The same
/// window starts when a second city lets the capital reserve production if
/// that happens after the target is named.
pub(crate) const CONQUEST_MIN_PREPARATION_TURNS: u32 = 30;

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

/// The reservation never defers a Settler while the empire holds fewer than
/// this many cities. One city is not an empire that can spare its capital's
/// production, and the first Settler is the one every recorded win came
/// from (`docs/eval` — the opening band).
pub(crate) const CONQUEST_FIRST_SETTLER_CITIES: usize = 2;

/// Nearest and furthest a rally tile may stand from the target city. Two is
/// inside the siege ring's own `CAMPAIGN_RING`; three is one march step
/// outside it, so the force closes the last tile together.
pub(crate) const CONQUEST_RALLY_MIN: i32 = 2;
/// See [`CONQUEST_RALLY_MIN`].
pub(crate) const CONQUEST_RALLY_MAX: i32 = 3;

/// The share of the force that must stand within
/// [`CONQUEST_ASSEMBLY_RADIUS`] of the rally before the war opens.
pub(crate) const CONQUEST_ASSEMBLY_SHARE: f64 = 0.8;
/// How close to the rally a body counts as assembled. Five, not two: the
/// board holds the reserve at the rally as a loose formation, not on its
/// ring. Live King 2026-10-01T080758Z had seven bodies for a six-body force
/// from turn 38 — Archers and Warriors at 2, 2, 4, 5, 5 and 6 tiles from a
/// rally three tiles from Pella — and released the opening on turn 40 with
/// two "assembled"; the 2026-09-28 game expired the same way with bodies at
/// 2, 2, 2, 4 and 5. A body five out of a rally three from the target is two
/// turns from its first shot.
pub(crate) const CONQUEST_ASSEMBLY_RADIUS: i32 = 5;

/// A full force that is still marching gets one bounded extension when at
/// least three of five bodies are already within the assembly radius and
/// the rest are within [`CONQUEST_APPROACHING_RADIUS`]. In the King Online game on 2026-09-28,
/// the opening expired on turn 40 with three bodies within two tiles and the
/// other two four and five tiles away; expiration diverted the whole column.
pub(crate) const CONQUEST_APPROACHING_SHARE: f64 = 0.6;
/// Eight once the assembly radius is five: the grace is for a column one
/// march behind the formation, not for one already counted in it.
pub(crate) const CONQUEST_APPROACHING_RADIUS: i32 = 8;
/// Bodies of a full force that may still be beyond
/// [`CONQUEST_APPROACHING_RADIUS`] when the extension is granted.
pub(crate) const CONQUEST_APPROACHING_STRAGGLERS: usize = 1;
pub(crate) const CONQUEST_APPROACHING_GRACE_TURNS: u32 = 12;

/// Standard turns after the force first assembled that the opening waits for
/// a bill it can cover. Twenty is `CAMPAIGN_PATIENCE`: the same patience the
/// shipped campaign gives an unlaunched plan.
pub(crate) const CONQUEST_ABANDON_TURNS: u32 = 20;

/// `opening-yields-to-walls`: city health at or above which a declared
/// opening that has taken nothing reads as not having dented its target once
/// [`CONQUEST_ABANDON_TURNS`] standard turns of war have passed. The three
/// openings that converted on 10-04/05 had their target at 129 or less by the
/// thirteenth turn of the war and took it by the fifteenth; the stalled ones
/// sat at 178-200.
pub(crate) const CONQUEST_UNDENTED_HP: i32 = 150;

/// The war's own kills per loss at or above which the campaign extends to
/// the rival's next city. One is break-even, and the live rate is 0.45: a
/// campaign trading at par is already twice the empire's ordinary rate.
pub(crate) const CONQUEST_KILLS_PER_LOSS_FLOOR: f64 = 1.0;

/// What a tile whose 1-ring holds something the unit cannot see costs a
/// strike-force body in the deployed mover's score. The score pays
/// `objective_progress × progress` — about 3 — per tile closer, and charges
/// up to about 15 for standing in a visible enemy's reach. Forty is chosen
/// to outrank any single tile of progress and the cohesion term together,
/// and to stay finite so a force with no seen tile to stand on still moves.
pub(crate) const CONQUEST_BLIND_TILE_PENALTY: f64 = 40.0;

/// What the reserved body is worth in the capital's production ranking while
/// the reservation is open. Above the Builder (260–295) and the opening
/// Monument (240) and below any Settler with a site (920 and up): the
/// reservation is enforced by DEFERRING the Settler arm, not by outbidding
/// it, so this term only has to beat the ordinary infrastructure it is
/// displacing.
pub(crate) const CONQUEST_RESERVATION_BASE: f64 = 400.0;
/// For every further reserved body still missing, so the capital finishes
/// the force instead of alternating with the next Builder.
pub(crate) const CONQUEST_RESERVATION_PER_MISSING: f64 = 60.0;

/// What a node on the way to the strike force's shooter is worth in
/// `tech_value` while the reservation is open and the best shooter the
/// empire can train is a range-one Slinger. The same weight
/// `early-archers` pays its own beeline.
pub(crate) const CONQUEST_RESEARCH: f64 = 90.0;

/// Battering Rams the capital adds to the reserved force when the target
/// city has walls. Four shooters and two melee bodies cannot open even an
/// Ancient Wall: live King 2026-10-01T080758Z named Pella on turn 18, Pella
/// finished its Ancient Walls on turn 23, and every later siege of it
/// ended with the walls still standing (300/300 at turn 117). A Ram beside
/// the city lets the melee bodies strike the wall at full strength.
pub(crate) const CONQUEST_WALL_BREAKERS: usize = 1;

/// Recon bodies the empire keeps while the opening has nothing to aim at.
/// One Scout is what the opening book buys; the second is this gene's.
pub(crate) const CONQUEST_SEARCH_SCOUTS: usize = 2;

/// What the second Scout is worth in the capital's ranking while no target
/// is known. Above the Builder (260–295) and the opening Monument (240),
/// below any Settler with a site (920 and up). The opening is inert until a
/// rival city is charted in reach, and on the live King Tiny Pangaea the one
/// opening Scout met no major until turn 43 (2026-09-30) or 46 (2026-09-29)
/// while four Archers stood at home; `early-contact-window` values a second
/// eye only for unmet city-states, and at a half share below a Builder.
pub(crate) const CONQUEST_SEARCH_SCOUT_VALUE: f64 = 300.0;

/// The slowest a city may train the search Scout and still be asked. An eye
/// that arrives after the window it searches for is no eye: the first live
/// game with the term (2026-09-30) put it in a 0.9-production second city,
/// seventeen turns out, when the capital finished its Settler in four.
pub(crate) const CONQUEST_SEARCH_SCOUT_MAX_TURNS: f64 = 6.0;

/// `conquest-opening-needs-the-production`: standard turns between two
/// journal lines for an opening the gene refuses, so a capital that stays
/// short of the force does not write the same line every turn.
pub(crate) const CONQUEST_FEASIBILITY_NOTE_TURNS: u32 = 5;

/// `conquest-opening-needs-the-production`: tiles a strike-force body covers
/// per turn on the march from the capital to the rally. An Ancient land
/// body's two moves; roads and terrain are left out, so the march is priced
/// at its best case.
pub(crate) const CONQUEST_MARCH_TILES_PER_TURN: f64 = 2.0;

/// `conquest-opening-needs-the-production`: the share of the window the
/// best-case estimate may fill. The estimate leaves out the capital's other
/// builds, barbarian pressure and the Settler's walk, so a force priced at
/// the whole window does not arrive inside it. Replaying live game 94: at
/// turn 14 the estimate read 26 turns of a 26-turn window, and live the
/// second city came at 18, the book's Settler ran to 27, and the force was
/// still short when the opening released at 40. None of the last 24 live
/// openings ever took its city.
pub(crate) const CONQUEST_FEASIBLE_SHARE: f64 = 0.8;

/// The opening this controller has committed to.
///
/// Everything the gene remembers between turns lives here, so the flag being
/// off leaves exactly one `None` behind and no other state.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ConquestOpening {
    /// The rival whose city this is.
    pub(crate) target: usize,
    /// The city to take.
    pub(crate) city: u32,
    /// The turn the target was first named.
    pub(crate) opened: u32,
    /// The turn the empire first had two cities and could reserve the force.
    pub(crate) preparing_since: Option<u32>,
    /// The fixed end of a short extension granted when the full force nears the rally.
    pub(crate) grace_until: Option<u32>,
    /// The tile the force gathers on, on our side of the city.
    pub(crate) rally: Pos,
    /// The strike force: the bodies this opening is spending.
    pub(crate) force: BTreeSet<u32>,
    /// The turn the force first stood assembled at the rally.
    pub(crate) assembled: Option<u32>,
    /// The turn war was declared under this opening.
    pub(crate) declared: Option<u32>,
    /// Our `kills` counter when the war opened; the war's kills are read
    /// against it.
    pub(crate) kills_at_war: i64,
    /// Bodies of ours lost since the war opened.
    pub(crate) losses: u32,
    /// Cities taken under this opening.
    pub(crate) taken: usize,
}

impl ConquestOpening {
    /// The war's own kills per loss so far. A war with no losses yet trades
    /// at its kill count, and a war with neither is at the floor: an opening
    /// that has not yet paid anything is not evidence against itself.
    #[cfg(test)]
    pub(crate) fn kills_per_loss(&self, g: &Game, pid: usize) -> f64 {
        self.kills_per_loss_at(g.players[pid].counters.get("kills").copied().unwrap_or(0))
    }

    /// The same rate against a kill total read elsewhere (see
    /// `AdvancedAi::conquest_kills`).
    pub(crate) fn kills_per_loss_at(&self, kills_now: i64) -> f64 {
        let kills = kills_now.saturating_sub(self.kills_at_war).max(0) as f64;
        if self.losses == 0 {
            return kills.max(CONQUEST_KILLS_PER_LOSS_FLOOR);
        }
        kills / self.losses as f64
    }
}

/// `conquest-takes-the-soft-city`: rank the opening's target by what can be
/// taken before what is worth most.
///
/// ## The defect
///
/// [`TargetRank`] ships with `not_the_capital` as its LEADING field, so the
/// rival's capital outranks every other city of theirs whatever is standing in
/// it — the garrison field below it only ever breaks a tie between two cities
/// of the same capital-ness. The opening force is
/// [`CONQUEST_RANGED`] shooters and [`CONQUEST_MELEE`] melee bodies, and the
/// capital is the one city on the board that is reliably defended: it starts
/// with the rival's own Warrior, it is where the free difficulty units spawn,
/// and it is the city an AI reinforces first.
///
/// The record says what that costs. Over 111 recorded Emperor games the empire
/// took **2 cities and lost 65**, at 0.45 kills per loss — and from Emperor
/// upward each rival opens with free Settlers, so a rival holds *more, thinner*
/// cities than the capital-first rule assumes. A target the assembled force
/// cannot take is worth nothing however valuable it is, and
/// `conquest_preview_takes_the_city` then refuses the declaration, so the
/// opening spends its whole reservation and never fires.
///
/// ## What the gene changes
///
/// One thing: [`TargetRank::key`] leads with what the city will COST TO TAKE
/// and demotes capital-ness to the field under it. Same tie-breaks — so among
/// equally defended cities the capital still wins, and the shipped intent
/// survives everywhere the two questions do not conflict.
///
/// The cost is `Game::city_strength` plus the visible garrison, which is the
/// same shape as the `at_city + defenders` term
/// `campaign_city_requirement` builds — the number
/// [`AdvancedAi::conquest_preview_takes_the_city`] already refuses the
/// declaration on. **Selection and admission were asking different questions**:
/// the target was chosen on visible units alone while the gate priced the
/// Palace, the walls and the defence districts, so the opening could reserve
/// the capital's production for sixty turns against a city the gate was always
/// going to refuse. Ranking on the gate's own quantity is what makes the
/// reservation buy something.
///
/// ⚠ `city_strength` is the right reading on the seat this is for: on a live
/// board it answers out of `observed_city_strength`, the strength the mirror
/// read off the city banner. The visible-garrison term keeps its existing
/// fog-honest filter, so no unit this seat cannot see enters the ranking.
///
/// ⚠ **It is deliberately not gated on the difficulty rung**, although the rung
/// is what motivates it. `gene_screen`'s ledger shape runs at **Prince** with no
/// rotation (`difficulty: "prince"`, `difficulty_rotate: ""` in every standard
/// screen), so a gene that is inert below Emperor could never be priced by the
/// ranking and could never be turned on by it — inert by construction, which is
/// the state eight genes were already found in. The rule stands at every rung
/// instead, and the rung is the reason it was looked for.
/// One candidate target, ranked. Lower is better in every field, in order.
///
/// ⚠ The field ORDER is the ranking, and `conquest-takes-the-soft-city`
/// changes which of the first two leads. Read [`TargetRank::key`] rather than
/// comparing these directly.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct TargetRank {
    /// `0` for the rival's capital, `1` for any other city. The capital is
    /// the one city whose loss can end a small neighbour outright.
    not_the_capital: u8,
    /// The visible garrison standing on or beside the city, in whole
    /// strength points, so the ranking is a total order and does not depend
    /// on floating-point ties.
    garrison: i64,
    /// What this city will cost to take: its own strength — the Palace, the
    /// walls, the defence districts and the terrain under it — plus the
    /// visible garrison, in whole strength points.
    ///
    /// Read from `Game::city_strength`, which on a live seat answers out of
    /// `observed_city_strength`, the strength the mirror actually read off the
    /// city banner. Only `conquest-takes-the-soft-city` consults it.
    defence: i64,
    /// Distance from our capital, so a tie goes to the nearer city.
    distance: i32,
    /// The city id, so the whole ranking is deterministic.
    city: u32,
}

impl TargetRank {
    /// The comparison key.
    ///
    /// Shipped (`soft_first` false) this is exactly the derived ordering the
    /// four fields used to have: capital-ness, then the visible garrison, then
    /// distance, then id — `defence` is not read at all, so the gene off is
    /// byte-identical.
    ///
    /// On, the leading question becomes *what will this cost to take*, with
    /// capital-ness demoted to the field under it. Same tie-breaks, so among
    /// equally defended cities the capital still wins and the shipped intent
    /// survives everywhere the two questions do not conflict.
    fn key(&self, soft_first: bool) -> (i64, i64, i32, u32) {
        let capital = i64::from(self.not_the_capital);
        if soft_first {
            (self.defence, capital, self.distance, self.city)
        } else {
            (capital, self.garrison, self.distance, self.city)
        }
    }
}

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

    /// Whether this seat has seen the tile at all. The fog-honest reading of
    /// "a city we know about": the same `players[pid].explored` test
    /// `opening_archery_goal` uses to decide whether a barbarian camp is
    /// known. A city on a tile we have never walked past does not exist for
    /// this gene, however plainly `g.cities` lists it.
    fn conquest_explored(g: &Game, pid: usize, pos: Pos) -> bool {
        g.players[pid].explored.contains(&pos)
    }

    /// The cities of `rival` this seat knows about.
    fn conquest_known_cities(g: &Game, pid: usize, rival: usize) -> Vec<u32> {
        let mut known: Vec<u32> = g
            .cities
            .values()
            .filter(|city| city.owner == rival && Self::conquest_explored(g, pid, city.pos))
            .map(|city| city.id)
            .collect();
        known.sort_unstable();
        known
    }

    /// The strength of the rival bodies we can SEE on or beside the city.
    /// Not the city's own strength and not a remembered garrison: the
    /// question this ranks is which of two known cities looks lighter from
    /// where we stand, and a defender in the fog is not an observation.
    pub(super) fn conquest_visible_garrison(
        g: &Game,
        pid: usize,
        city: u32,
        visible: &TileBits,
    ) -> f64 {
        let Some(city) = g.cities.get(&city) else {
            return 0.0;
        };
        g.units
            .values()
            .filter(|unit| unit.owner == city.owner)
            .filter(|unit| g.rules.units[unit.kind].class == "military")
            .filter(|unit| g.wdist(unit.pos, city.pos) <= 1)
            .filter(|unit| g.sees(visible, unit.pos) && g.unit_visible_to(unit.id, pid))
            .map(|unit| crate::game::effective_strength(g.unit_strength(unit, true), unit.hp))
            .sum()
    }

    /// The reach the target scan uses: [`CONQUEST_NEAR_REACH_TILES`] with
    /// `conquest-opening-stays-near` on, else the shipped
    /// [`CONQUEST_REACH_TILES`].
    pub(crate) fn conquest_reach(&self) -> i32 {
        if self.conquest_opening_stays_near {
            CONQUEST_NEAR_REACH_TILES
        } else {
            CONQUEST_REACH_TILES
        }
    }

    // ------------------------------------------------------------------
    // 2. the reservation
    // ------------------------------------------------------------------

    /// The original deadline plus `preparation` turns after reservation opens
    /// (see `AdvancedAi::conquest_preparation`).
    pub(super) fn conquest_commit_base(
        g: &Game,
        opening: &ConquestOpening,
        preparation: u32,
    ) -> u32 {
        g.standard_duration(CONQUEST_COMMIT_DEADLINE).max(
            opening
                .opened
                .max(opening.preparing_since.unwrap_or(opening.opened))
                .saturating_add(preparation),
        )
    }

    /// All five reserved bodies are close enough that another short march
    /// can assemble the column; an incomplete or distant force gets no grace.
    ///
    /// One straggler does not cost the column its extension. Live King
    /// 2026-10-03T052455Z held four of six bodies inside the assembly radius
    /// and a fifth at eight tiles at the turn-40 deadline, with the second
    /// melee body garrisoning thirteen tiles away, and released the opening.
    fn conquest_force_approaching(g: &Game, opening: &ConquestOpening, reserved: usize) -> bool {
        let far = opening
            .force
            .iter()
            .filter(|uid| {
                !g.units.get(uid).is_some_and(|unit| {
                    g.wdist(unit.pos, opening.rally) <= CONQUEST_APPROACHING_RADIUS
                })
            })
            .count();
        opening.force.len() == reserved
            && Self::conquest_assembled_share_of(g, opening, reserved) >= CONQUEST_APPROACHING_SHARE
            && far <= CONQUEST_APPROACHING_STRAGGLERS
    }

    /// The opening can only be named before the original deadline. Once it
    /// has a real target and can reserve production, it gets a minimum
    /// preparation window. A near-assembled force may receive one fixed,
    /// bounded extension at that deadline.
    pub(super) fn conquest_commit_due(&self, g: &Game, opening: &ConquestOpening) -> u32 {
        let base = Self::conquest_commit_base(g, opening, self.conquest_preparation(g)).max(0);
        let due = base.max(opening.grace_until.unwrap_or(base));
        // `city-state-before-the-first-capital`: the clock holds a stone whose
        // force is still being raised or walking. `due` with the gene off.
        due
    }

    /// `opening-yields-to-walls`: why a declared opening that has taken nothing
    /// should ask for terms and stand down, if it should. Its target walled up
    /// while the empire holds and queues no Battering Ram or Siege Tower, or the
    /// war has run [`CONQUEST_ABANDON_TURNS`] standard turns with the city still
    /// at [`CONQUEST_UNDENTED_HP`] or more. `None` with the gene off, once a
    /// city has been taken, and for a vanished city. Live King
    /// civvis-20261005T204024Z (game 161) declared on Kongo at turn 29 for an
    /// unwalled Mbanza Kongo; it walled up at 41 and the war still stood at 75
    /// with four cities of ours. Over the 10-04/05 control runs the 13 openings
    /// that took nothing all ran until the strike force was dead or the rival
    /// made peace, 20 to 130 turns after declaring, and the empire stood one
    /// city behind the openings-free games at turn 75 and two at turn 100.
    pub(super) fn conquest_yields_to_walls(
        &self,
        g: &Game,
        pid: usize,
        opening: &ConquestOpening,
        declared: u32,
    ) -> Option<&'static str> {
        if !self.opening_yields_to_walls || opening.taken > 0 {
            return None;
        }
        let city = g.cities.get(&opening.city)?;
        // `breaker-walks-under-a-shield`: walls the strike has already opened
        // are not walls it yields to, and a strike that is opening them gets
        // a second window. Both `false`/unchanged with the gene off. See
        // `advanced/breaker_walks_under_a_shield.rs`.
        let walls_open = self.shield_strike_opened_the_walls(g, city);
        if g.city_max_wall_hp(city) > 0 && !walls_open && Self::conquest_breakers_held(g, pid) == 0
        {
            return Some("the target walled up before the strike landed and no breaker is held");
        }
        let at_war = g.turn.saturating_sub(declared);
        let window =
            self.shield_strike_patience(g, city, g.standard_duration(CONQUEST_ABANDON_TURNS));
        (at_war >= window && city.hp >= CONQUEST_UNDENTED_HP)
            .then_some("the strike has not dented the city in the whole patience window")
    }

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

    /// The breaker the opening reserves: a Battering Ram, or under
    /// `first-capital-before-the-walls` a Siege Tower once the target's
    /// walls are past Ancient.
    fn conquest_breaker_kind(&self) -> &'static str {
        "battering_ram"
    }

    /// Breakers held or queued that open the target's walls: any of them
    /// shipped, only Siege Towers under `first-capital-before-the-walls`
    /// against walls a Ram does not affect.
    fn conquest_breakers_fit(&self, g: &Game, pid: usize) -> usize {
        if self.conquest_breaker_kind() == "siege_tower" {
            Self::first_capital_towers_held(g, pid)
        } else {
            Self::conquest_breakers_held(g, pid)
        }
    }

    /// A body the strike force's ranged half counts: a land, non-siege
    /// military unit that shoots. A Slinger counts here where it does not
    /// count for `early-archers` — a range-one shot is a poor city defence
    /// but it is a real body in a five-unit column, and the research credit
    /// below is what turns it into an Archer.
    pub(crate) fn conquest_ranged_body(spec: &UnitSpec) -> bool {
        spec.class == "military"
            && matches!(spec.domain.as_deref(), None | Some("land"))
            && !spec.siege
            && spec.has_ranged_attack()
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

    /// The reserved bodies still missing, as `(ranged, melee)`, read off the
    /// caller's own empire census so the arm allocates nothing new and two
    /// cities reviewed in the same turn cannot both start the same body.
    ///
    /// The census files a Scout under `melee`, so the melee half subtracts
    /// the Scouts back out; the ranged half is the census's land shooters,
    /// which is every land ranged body including a Slinger.
    pub(super) fn conquest_reservation_shortfall(counts: &EmpireCounts) -> (usize, usize) {
        let melee = counts.melee.saturating_sub(counts.scouts);
        (
            CONQUEST_RANGED.saturating_sub(counts.ranged),
            CONQUEST_MELEE.saturating_sub(melee),
        )
    }

    /// [`Self::conquest_reservation_shortfall`], or under
    /// `first-capital-before-the-walls` (and for the stepping stone of
    /// `city-state-before-the-first-capital`) its melee-led force on top of
    /// the city guards.
    fn conquest_shortfall(&self, counts: &EmpireCounts) -> (usize, usize) {
        Self::conquest_reservation_shortfall(counts)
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

    /// The rally tile: a dry, passable tile [`CONQUEST_RALLY_MIN`] to
    /// [`CONQUEST_RALLY_MAX`] from the target, nearest our capital — "on our
    /// side" is exactly that, and it needs no separate geometry. `None` when
    /// the ring around the city is all water or impassable.
    ///
    /// A tile the seat has charted beats one it has not: an unexplored tile
    /// reads as the map's default ground, and live King 2026-10-01T080758Z
    /// put Pella's rally on what the host knew as a Mountain — the reserve
    /// circled it for five turns ("walking in circles", "going nowhere")
    /// and the opening expired with seven bodies around it.
    pub(crate) fn conquest_rally_tile(g: &Game, pid: usize, home: Pos, city: Pos) -> Option<Pos> {
        let explored = &g.players[pid].explored;
        g.wdisk(city, CONQUEST_RALLY_MAX)
            .into_iter()
            .filter(|pos| (CONQUEST_RALLY_MIN..=CONQUEST_RALLY_MAX).contains(&g.wdist(*pos, city)))
            .filter(|pos| Self::conquest_rally_standable(g, *pos))
            .min_by_key(|pos| (!explored.contains(pos), g.wdist(*pos, home), *pos))
    }

    /// Whether a body can stand on `pos`: dry and passable on the board.
    fn conquest_rally_standable(g: &Game, pos: Pos) -> bool {
        g.map
            .get(pos)
            .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
    }

    /// The strike force: our field army, nearest the rally first, capped at
    /// the bodies this opening reserved. Deterministic — ties break on unit
    /// id — so the same force is named every turn a unit has not moved.
    /// A guard bound to a Settler or a Builder is not a strike body: the
    /// vision guard would otherwise score an escort's tiles, and the
    /// assembly share would count a unit that is walking the other way.
    /// Recon units keep exploring rather than joining the siege train, so
    /// they cannot fill the strike's quota or count toward its assembly.
    fn conquest_force(&self, g: &Game, pid: usize, rally: Pos) -> BTreeSet<u32> {
        let guards = self.all_reserved_civilian_guards();
        let mut army: Vec<u32> = self
            .campaign_field_army(g, pid)
            .into_iter()
            .filter(|uid| g.rules.units[g.units[uid].kind].promotion_class != "recon")
            .filter(|uid| !guards.contains(uid))
            .collect();
        army.sort_by_key_shared(|uid| (g.wdist(g.units[uid].pos, rally), *uid));
        army.truncate(self.conquest_force_size());
        army.into_iter().collect()
    }

    /// The share of the force standing within [`CONQUEST_ASSEMBLY_RADIUS`]
    /// of the rally. Zero for an empty force: nothing is assembled.
    #[cfg(test)]
    pub(crate) fn conquest_assembled_share(g: &Game, opening: &ConquestOpening) -> f64 {
        Self::conquest_assembled_share_of(g, opening, CONQUEST_RANGED + CONQUEST_MELEE)
    }

    /// [`Self::conquest_assembled_share`] of this opening's own reserved
    /// force (`conquest_force_size`): the shipped six, or the five of
    /// `city-state-before-the-first-capital`'s stepping stone.
    pub(super) fn conquest_share(&self, g: &Game, opening: &ConquestOpening) -> f64 {
        Self::conquest_assembled_share_of(g, opening, self.conquest_force_size())
    }

    /// [`Self::conquest_assembled_share`] against `reserved` bodies.
    fn conquest_assembled_share_of(g: &Game, opening: &ConquestOpening, reserved: usize) -> f64 {
        if opening.force.is_empty() {
            return 0.0;
        }
        let up = opening
            .force
            .iter()
            .filter_map(|uid| g.units.get(uid))
            .filter(|unit| g.wdist(unit.pos, opening.rally) <= CONQUEST_ASSEMBLY_RADIUS)
            .count();
        // The share of the RESERVED force, not of whatever bodies exist yet.
        // Live King 2026-10-01T010043Z named Pella on turn 16 with two bodies
        // trained; both stood at the rally, 2 of 2 read as assembled, the
        // patience window opened that turn and released the opening on turn 30
        // -- this game's one attempt -- before the reserved four shooters were
        // ever built.
        let reserved = reserved.max(opening.force.len());
        up as f64 / reserved as f64
    }

    /// Whether the force can take the city.
    ///
    /// The preview is the shipped `campaign_city_requirement` — the
    /// defenders within `CAMPAIGN_DEFENDER_RADIUS`, the city's own strength,
    /// its walls at `WALL_STRENGTH_PER_100_HP`, every one of them moved by
    /// the tech edge, times `CAMPAIGN_SUPERIORITY`. That is this
    /// controller's own city preview, and it is deliberately used in place
    /// of the host's `SimulateAttackInto` reading: `Game::host_preview` is a
    /// live-mirror field that does not exist in a simulated game, and it was
    /// measured to over-predict our damage by about 9 HP over 700 strikes.
    /// A bill that is 1.5× the defence is the honest version of the same
    /// question.
    pub(crate) fn conquest_preview_takes_the_city(
        &self,
        g: &Game,
        pid: usize,
        opening: &ConquestOpening,
    ) -> bool {
        // `city-state-before-the-first-capital`: the stepping stone's
        // city-state, which `appraise_neighbour` (majors only) never gives.
        let Some(appraisal) = self.appraise_neighbour(g, pid, opening.target) else {
            return false;
        };
        if !g
            .cities
            .get(&opening.city)
            .is_some_and(|city| city.owner == opening.target)
        {
            return false;
        }
        let force: Vec<u32> = opening.force.iter().copied().collect();
        if force.is_empty() {
            return false;
        }
        let strength = Self::campaign_strength_of(g, &force);
        let average_body = strength / force.len() as f64;
        let requirement =
            self.campaign_city_requirement(g, pid, opening.city, &appraisal, average_body);
        let has_capturer = force
            .iter()
            .any(|uid| g.rules.units[g.units[uid].kind].is_melee_capable());
        requirement.holdable
            && has_capturer
            && force.len() >= CAMPAIGN_MIN_BODIES
            && strength + 1e-9 >= requirement.strength
    }

    // ------------------------------------------------------------------
    // 4. the vision guard
    // ------------------------------------------------------------------

    /// Whether a friendly unit of ours stands beside `tile`, excluding the
    /// unit that is choosing it.
    fn conquest_friend_beside(g: &Game, pid: usize, uid: u32, tile: Pos) -> bool {
        g.units
            .values()
            .any(|other| other.owner == pid && other.id != uid && g.wdist(other.pos, tile) == 1)
    }

    // ------------------------------------------------------------------
    // the lifecycle
    // ------------------------------------------------------------------

    /// Our kills against `target` so far. A live mirror never replays combat
    /// into the engine's `kills` counter, so it reads the confirmed host
    /// deaths (`observe_host_war_losses`); a native game keeps the counter.
    /// Live King 2026-10-03T135713Z took Ondini at turn 57 and closed the
    /// opening at once, "trading at 0.00 kills per loss", against a Zulu
    /// army of 35.
    pub(crate) fn conquest_kills(&self, g: &Game, pid: usize, target: usize) -> i64 {
        match &self.host_war_unit_losses {
            Some(losses) => i64::from(losses.get(&(target, pid)).copied().unwrap_or(0)),
            None => g.players[pid].counters.get("kills").copied().unwrap_or(0),
        }
    }

    /// The opening's kills per loss on [`Self::conquest_kills`].
    fn conquest_kills_per_loss(&self, g: &Game, pid: usize, opening: &ConquestOpening) -> f64 {
        opening.kills_per_loss_at(self.conquest_kills(g, pid, opening.target))
    }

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

    /// Name a target and open. Nothing happens once the commit deadline has
    /// passed, or once an assembled opening has been released: an opening
    /// is an opening, and this game has had its attempt.
    /// The last turn an opening can be named. A controller that first saw
    /// the game after turn one, inside the grace of the deadline, resumed a
    /// game whose opening died with the old process, and may name it again
    /// for [`CONQUEST_RESUME_GRACE_TURNS`] after its first turn.
    fn conquest_naming_deadline(&self, g: &Game) -> u32 {
        let deadline = g.standard_duration(self.conquest_naming_floor());
        deadline
    }

    /// `conquest-opening-needs-the-production`: the turns the opening would
    /// need against the turns it would have, as `(needed, window)`.
    ///
    /// `needed` is what the capital must still do before the force can stand
    /// at the rally:
    ///
    /// - the first Settler, when the empire has one city and no Settler on
    ///   the map (the reservation never defers it, so the force waits);
    /// - the book's next Settler, while a population-two Settler gene still
    ///   holds the opening book (it takes the capital's empty queue ahead of
    ///   the reservation);
    /// - the missing ranged bodies, at the Archer's cost while the best
    ///   shooter the capital can train is still range-one (the reservation
    ///   trains the Archer as soon as it can), and the missing melee bodies
    ///   at the fastest rate the capital trains them;
    /// - a Battering Ram, when the target is walled and the capital can
    ///   train one;
    /// - the march to the rally at [`CONQUEST_MARCH_TILES_PER_TURN`].
    ///
    /// The capital's other builds, barbarians and the Settler's own walk are
    /// left out, so the estimate errs fast: the gene refuses only an opening
    /// that could not assemble even with the capital on nothing else.
    ///
    /// `window` is the deadline the opening would get if it opened now: the
    /// shipped [`Self::conquest_commit_base`] with preparation starting once
    /// the first Settler is out.
    ///
    /// `None` when a missing half has no body the capital can train, so an
    /// opening this cannot price is left to the shipped rule.
    ///
    /// Live King civvis-20261005T024614Z (game 94) opened on Lisbon at turn
    /// 9 with one city; the capital ran its Settler book, began the force at
    /// turn 27 and released the opening at turn 40, "the commit deadline
    /// passed before the force ever assembled" — the release reason in 9 of
    /// the last 24 live games.
    pub(crate) fn conquest_force_estimate(
        &self,
        g: &Game,
        pid: usize,
        capital: u32,
        city: u32,
        rally: Pos,
    ) -> Option<(f64, f64)> {
        let production = g.city_yields(capital).production.max(0.5);
        let turns_for = |item: &Item| {
            g.host_production_turns(capital, item)
                .unwrap_or_else(|| g.item_cost_for(pid, item) / production)
        };
        let counts = self.counts(g, pid);
        let (ranged, melee) = self.conquest_shortfall(&counts);
        let mut fastest_ranged: Option<f64> = None;
        let mut fastest_melee: Option<f64> = None;
        for item in g.producible_items(pid, capital) {
            let Item::Unit { unit } = &item else { continue };
            let spec = &g.rules.units[unit];
            let slot = if Self::conquest_ranged_body(spec) {
                &mut fastest_ranged
            } else if Self::conquest_melee_body(spec) {
                &mut fastest_melee
            } else {
                continue;
            };
            let turns = turns_for(&item);
            *slot = Some(slot.map_or(turns, |best| best.min(turns)));
        }
        // The reservation trains the range-two shooter (the Archer) the
        // moment it can, and its research credit chases exactly that unlock,
        // so a range-one best (the Slinger) is priced at the Archer's cost.
        let civ = &g.players[pid].civ;
        let archer = g
            .rules
            .units
            .iter()
            .filter(|(_, spec)| spec.buildable && Self::early_archers_shooter(spec))
            .filter(|(_, spec)| spec.unique_to.as_ref().is_none_or(|unique| unique == civ))
            .min_by(|a, b| a.1.cost.total_cmp(&b.1.cost))
            .map(|(name, _)| Item::Unit { unit: *name });
        let range_one_best = !g.producible_items(pid, capital).iter().any(|item| {
            matches!(item, Item::Unit { unit } if Self::early_archers_shooter(&g.rules.units[unit]))
        });
        let ranged_turns = match (&archer, range_one_best) {
            (Some(archer), true) => Some(
                fastest_ranged
                    .map_or_else(|| turns_for(archer), |best| best.max(turns_for(archer))),
            ),
            _ => fastest_ranged,
        };
        let mut build = 0.0;
        if ranged > 0 {
            build += ranged_turns? * ranged as f64;
        }
        if melee > 0 {
            build += fastest_melee? * melee as f64;
        }
        let walls = g
            .cities
            .get(&city)
            .map_or(0, |target| g.city_max_wall_hp(target));
        let (breaker, held) = (
            crate::name!("battering_ram"),
            Self::conquest_breakers_held(g, pid),
        );
        let breaker = Item::Unit { unit: breaker };
        if walls > 0 && g.can_produce(pid, capital, &breaker) {
            let breakers = CONQUEST_WALL_BREAKERS.saturating_sub(held);
            build += turns_for(&breaker) * breakers as f64;
        }
        let settler_turns = turns_for(&Item::Unit {
            unit: crate::name!("settler"),
        });
        let settler_out = g
            .units
            .values()
            .any(|unit| unit.owner == pid && unit.kind.as_str() == "settler");
        // The first Settler is never deferred: the reservation waits for the
        // second city, and preparation starts there.
        let first = if g.player_city_ids(pid).len() < self.conquest_first_settler_cities()
            && !settler_out
        {
            settler_turns
        } else {
            0.0
        };
        // While the opening book is open, a population-two Settler gene
        // takes the capital's next empty queue before the reservation can.
        // Live game 94 founded its second city at turn 18 and the capital
        // queued another Settler that same turn; the force began at 27.
        let book = if self.base.book_settler_ahead() {
            settler_turns
        } else {
            0.0
        };
        let home = g.cities[&capital].pos;
        let march = (f64::from(g.wdist(home, rally)) / CONQUEST_MARCH_TILES_PER_TURN).ceil();
        let now = f64::from(g.turn);
        let deadline = f64::from(g.standard_duration(CONQUEST_COMMIT_DEADLINE))
            .max(now + first + f64::from(self.conquest_preparation(g)));
        Some((first + book + build + march, deadline - now))
    }

    /// `conquest-opening-stays-near`: journal the city the shipped reach
    /// would have opened on and this gene leaves alone, once every
    /// [`CONQUEST_FEASIBILITY_NOTE_TURNS`]. Journal only: the opening stays
    /// unnamed, the capital keeps its own builds, and the search for a nearer
    /// city goes on.
    fn conquest_note_a_far_target(&mut self, g: &Game, pid: usize) {
        if !self.conquest_opening_stays_near {
            return;
        }
        let note_due = self.conquest_near_noted.is_none_or(|noted| {
            g.turn >= noted + g.standard_duration(CONQUEST_FEASIBILITY_NOTE_TURNS)
        });
        if !note_due {
            return;
        }
        let (Some((target, city)), Some(capital)) = (None, Self::conquest_capital(g, pid)) else {
            return;
        };
        self.conquest_near_noted = Some(g.turn);
        let distance = g.wdist(g.cities[&capital].pos, g.cities[&city].pos);
        think!(self.journal(), Military, Strategy,
               "Not opening a conquest against {}", g.players[target].civ;
               "{} is {} tiles from the capital, past the {} an opening reaches; \
                the capital keeps its own builds until a nearer city is charted",
               g.cities[&city].name, distance, CONQUEST_NEAR_REACH_TILES);
    }

    /// `early-conquest-stands-down`: whether the opening declines to open on
    /// `city` although it is in reach. Journalled once every
    /// [`CONQUEST_FEASIBILITY_NOTE_TURNS`], the window the feasibility note
    /// shares (both are "not opening" notes and never fire on the same turn:
    /// this one returns before the force is priced). `false` with the gene
    /// off.
    ///
    /// Live Emperor census, 10-08/09 (every run with a journal): 28
    /// declarations by this opening ("…of the strike force stands at the
    /// rally and the preview covers X's bill") took 0 cities within 30 turns
    /// at every ratio of our military to the target's — 3 under 0.7, 13 at
    /// 0.7-1.0, 5 at 1.0-1.5, 7 at 1.5-4.6 — and 1 city of the target by turn
    /// 120. Peace followed a median 15 turns after the declaration. Those
    /// games held a median 5 cities at turn 75 and 7 at turn 100 against 6
    /// and 8 in the 95 that never opened, and passed the turn-150 production
    /// gate 18% of the time against 21%. After `near-rival-deterrence`
    /// shipped, the opening declared in 27% of games (11% before): the
    /// deterrent's units fill the strike force and the local bill preview
    /// lets it declare on the very neighbour the deterrent was raised
    /// against (civvis-20261009T072248Z: 97 power against America's 228 at
    /// turn 40; Bogotá lost at turn 123).
    ///
    /// The scan, the scouts' caution (`recon_declines_the_swing`, the board's
    /// recon exclusion) and the search Scout keep reading the shipped flag;
    /// only the opening itself — reservation, rally and declaration — stays
    /// shut.
    fn conquest_stands_down(&mut self, g: &Game, target: usize, city: u32) -> bool {
        if !self.early_conquest_stands_down {
            return false;
        }
        let note_due = self.conquest_feasibility_noted.is_none_or(|noted| {
            g.turn >= noted + g.standard_duration(CONQUEST_FEASIBILITY_NOTE_TURNS)
        });
        if note_due {
            self.conquest_feasibility_noted = Some(g.turn);
            think!(self.journal(), Military, Strategy,
                   "Not opening a conquest against {}", g.players[target].civ;
                   "{} is in reach, but the opening stands down: 28 live Emperor openings \
                    that declared took no city within 30 turns at any power ratio; the \
                    capital keeps its own builds",
                   g.cities[&city].name);
        }
        true
    }

    fn conquest_open(&mut self, g: &mut Game, pid: usize) {
        if self.conquest_closed || g.turn >= self.conquest_naming_deadline(g) {
            return;
        }
        self.conquest_note_a_far_target(g, pid);
        return;
    }

    /// The peace desk this gene shares with the shipped campaign: one offer
    /// per rival, never repeated while one is pending.
    fn conquest_sue_for_peace(&mut self, g: &mut Game, pid: usize, target: usize) {
        if !g.is_at_war(pid, target) || self.peace_offers.contains(&target) {
            return;
        }
        // A captured original capital that is bleeding Loyalty is kept by the
        // war that finds the cities feeding the pressure, not by a treaty that
        // leaves them standing. Live King 2026-10-03T135713Z took Ondini at
        // turn 57 at 33 Loyalty and -17 a turn, sued for terms the same turn,
        // and the Zulu held it again by turn 71. See
        // `holds_bleeding_capital_of`.
        if self.holds_bleeding_capital_of(g, pid, target) {
            think!(self.journal(), Military, Strategy,
                   "Keeping the war on {}", g.players[target].civ;
                   "we hold their original capital and its Loyalty is falling");
            return;
        }
        let pending = g.pending_deals.iter().any(|deal| {
            deal.peace
                && ((deal.from == pid && deal.to == target)
                    || (deal.from == target && deal.to == pid))
                && deal.expires >= g.turn
        });
        if pending {
            return;
        }
        self.peace_offers.insert(target);
        think!(self.journal(), Diplomacy, Decision,
               "Offering peace to {}", g.players[target].civ;
               "the conquest opening has stopped paying for itself");
        let _ = g.apply(
            pid,
            &Action::ProposeDeal {
                player: target,
                give_gold: 0.0,
                request_gold: 0.0,
                open_borders: false,
                friendship: false,
                peace: true,
                alliance: None,
            },
        );
    }

    /// Between captures, a war that has stopped paying asks for terms
    /// without waiting for the next city to fall. Only once a city has been
    /// taken: before the first capture the preview is what decided the war,
    /// and the rate — which reads at its kill count with no losses and at
    /// zero after the first loss with no kill — would close every siege on
    /// its first casualty.
    fn conquest_peace(&mut self, g: &mut Game, pid: usize, opening: &ConquestOpening) {
        if opening.taken == 0
            || self.conquest_kills_per_loss(g, pid, opening) >= CONQUEST_KILLS_PER_LOSS_FLOOR
        {
            return;
        }
        self.conquest_sue_for_peace(g, pid, opening.target);
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod staging_tests;

#[cfg(test)]
mod escort_reservation_tests;
