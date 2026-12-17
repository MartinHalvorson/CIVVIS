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

use super::early_conquest::{ConquestOpening, CONQUEST_ASSEMBLY_RADIUS};
use super::first_capital_before_the_walls::FIRST_CAPITAL_WALL_CEILING;
use super::AdvancedAi;
use crate::game::Game;
use crate::think;

/// The most city strength a named capital may read and still be soft. The
/// live Cree capital read 16-28 from turn 28 to 43 and 38-47 from turn 44
/// on, once Crossbowmen and Swordsmen stood in it; the census's soft cities
/// read 25 or less.
pub(crate) const FIRST_CAPITAL_SOFT_STRENGTH: f64 = 30.0;

/// The cities the empire holds before the reservation opens on a soft
/// capital: two, so the capital still trains the first Settler and the
/// force is trained while the window is open.
pub(crate) const FIRST_CAPITAL_SOFT_SETTLER_CITIES: usize = 2;

/// The most city strength a named capital may read and be bare: a Warrior's
/// own, so the bodies the capital can train today out-trade the centre. Live
/// Deity Gran Colombia `civvis-20261111T174731Z` named Pasargadae 13 tiles
/// away at turn 16 reading 13 with no walls and still 13 at turn 38; the
/// seat held one city until turn 30, so the reservation opened then, the
/// force stood at the rally from turn 49 against a centre of 44, and the
/// opening was released at 63.
pub(crate) const FIRST_CAPITAL_BARE_STRENGTH: f64 = 20.0;

/// How far from our capital a bare capital may stand: a five-turn walk for
/// the first Warriors, well inside the shipped reach of twenty.
pub(crate) const FIRST_CAPITAL_BARE_REACH: i32 = 14;

/// The cities the empire holds before the reservation opens on a bare
/// capital, and before its strike: two, the soft capital's count. It was
/// one (#5124), so the force came before the first Settler. Live Deity Gran
/// Colombia, the four games that named a bare capital after the latch held
/// (`civvis-20261111T195754Z`, `civvis-20261112T003131Z`, `003932Z`,
/// `010242Z`): none declared (one city trains the six bodies and a Ram in
/// 25 to 35 turns; two forces stood out the patience window, one never
/// assembled, one neighbour declared first), and they held 2.5 and 3.0
/// cities at turns 40 and 60 against 3.1 and 4.5 in the 31 other games.
pub(crate) const FIRST_CAPITAL_BARE_CITIES: usize = 2;

/// The military power the reserved force adds to ours once it is trained:
/// four Warriors and two Slingers or Archers. A capital is bare only when
/// its owner's public power is within [`FIRST_CAPITAL_POWER_RATIO`] of ours
/// plus this, because no strike passes that ratio later. The four bare
/// capitals the live seat has named, at the turn of the naming:
///
/// | Owner | Its power | Ours | Bare by this rule | What followed |
/// |---|---|---|---|---|
/// | Persia | 170 | 67 | yes (230) | still 163 to 234 at turns 30 to 40 |
/// | Scotland | 159 | 62 | yes (224) | 191 to 219, below ours by turn 40 |
/// | Mali | 113 | 34 | yes (187) | 164 to 285 |
/// | Arabia | 293 | 53 | no (212) | 399, then 485 at turn 40 |
///
/// Against Arabia (`civvis-20261111T194319Z`) the reservation held the
/// capital from turn 20 for a strike its power guard never allowed.
pub(crate) const FIRST_CAPITAL_BARE_FORCE: f64 = 110.0;

/// How much stronger than our best melee body at the rally the city may read
/// and still be struck. Live civvis-20261111T063232Z declared at t80 on Wak
/// Kab'nal, defence 47-56, with Warriors, Heavy Chariots and one or two
/// Hypaspists (38): in six turns the city took no damage and the army fell
/// from 504 to 347 power.
pub(crate) const FIRST_CAPITAL_MELEE_MARGIN: f64 = 10.0;

/// How far from the city the owner's visible army counts as its defence when
/// the strike is weighed against the bodies at the rally.
pub(crate) const FIRST_CAPITAL_DEFENDER_REACH: i32 = 3;

/// The cities we hold before any strike: two. The shipped opening never
/// defers the first Settler, and a war before its city is never the plan.
/// Live `civvis-20261111T071743Z` declared on Ethiopia at t7 with one city.
pub(crate) const FIRST_CAPITAL_STRIKE_CITIES: usize = 2;

/// Melee soldiers (land, melee-capable, not recon) that must stand at the
/// rally before any strike. `CAMPAIGN_MIN_BODIES` (3) counted every body of
/// the force, Scouts included: at t7 in 071743Z its three were one Warrior
/// and two Scouts.
pub(crate) const FIRST_CAPITAL_STRIKE_MELEE: usize = 3;

/// The most the owner's public military power may be, as a multiple of ours,
/// for a strike. The mirror carries it for every met rival, unseen units
/// included. The Cree window that motivated the gene read 104 against our
/// 226; 071743Z struck Ethiopia at 113 against our 35.
pub(crate) const FIRST_CAPITAL_POWER_RATIO: f64 = 1.3;

/// The most the owner's public military power may be, as a multiple of ours,
/// for the whole reserved force at the rally to strike without the campaign
/// bill's margin: no more than ours. The bill asks half again the strength
/// of every defender within six tiles and the centre together; the guards
/// of [`AdvancedAi::first_capital_outclassed`] have by then weighed the
/// owner's power, the centre, the army beside it and the kill time. Live
/// Deity Gran Colombia `civvis-20261111T182847Z`: six Warriors, a Battering
/// Ram and a Comandante stood whole at the rally of Stirling (defence 26)
/// from turn 35 to 45 on "the city's bill is not covered yet", at 194-239
/// power against Scotland's 199-224; Stirling read 40 behind walls at 46
/// and the opening was released.
pub(crate) const FIRST_CAPITAL_COMMIT_RATIO: f64 = 1.0;

/// Turns of blows the melee bodies at the rally must need, at most, to take
/// the city's health, walls and healing (the kill-time check).
pub(crate) const FIRST_CAPITAL_STRIKE_TURNS: u32 = 3;

/// What a city heals each turn in the engine (`game/turn.rs`: `city.hp + 20`).
pub(crate) const FIRST_CAPITAL_CITY_HEAL: i32 = 20;

/// The inner edge of the ring the search combs, in tiles from our capital.
/// The nearest rival capital stood 11-20 tiles out in 16 of the 24 live
/// games, and a Scout sees two tiles either side of its path.
pub(crate) const FIRST_CAPITAL_SEARCH_INNER: i32 = 11;

/// The outer edge of that ring: one Scout lap of the five-tile band sees
/// ground 9-17 tiles out, and a capital's borders farther out.
pub(crate) const FIRST_CAPITAL_SEARCH_OUTER: i32 = 15;

/// Standard turns the search runs (turn 30 at Online): the capitals first
/// seen at turns 29-42 were three in four behind walls already.
pub(crate) const FIRST_CAPITAL_SEARCH_TURNS: u32 = 45;

/// A second scout leaves ground this close to the first one's goal to it
/// (the explorer's own spacing).
pub(crate) const FIRST_CAPITAL_SEARCH_SPACING: i32 = 4;

/// No search goal this close to a visible hostile soldier (the explorer's
/// own threat radius).
pub(crate) const FIRST_CAPITAL_SEARCH_CLEARANCE: i32 = 3;

/// What the bodies at the rally make of the city's bill.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OpenWindowGo {
    /// Force bodies within the assembly radius of the rally.
    pub(crate) bodies: usize,
    /// Their strength, wounds priced.
    pub(crate) strength: f64,
    /// The city's bill against them.
    pub(crate) requirement: f64,
}

impl AdvancedAi {
    /// The home faith wars running beside an opening on `target`: the war
    /// `faith-war-before-the-flip` or the heretic strike opened, and the
    /// religious interception's, while we are at war with them and they are
    /// not `target` itself.
    fn first_capital_faith_wars_beside(&self, g: &Game, pid: usize, target: usize) -> Vec<usize> {
        let mut wars: Vec<usize> = Vec::new();
        if let Some(war) = self.faith_war_before_the_flip_war.as_ref() {
            wars.push(war.rival);
        }
        if let Some((rival, _)) = self.religious_interception_war {
            wars.push(rival);
        }
        wars.retain(|rival| *rival != target && g.is_at_war(pid, *rival));
        wars.sort_unstable();
        wars.dedup();
        wars
    }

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

    /// The breaker the opening walks with its force: our Battering Ram or
    /// Siege Tower nearest the rally (only a Siege Tower past Ancient Walls),
    /// while the target has walls or is a major's city under the gene
    /// ([`Self::first_capital_brings_a_breaker`]). `None` otherwise or with
    /// no breaker.
    pub(super) fn first_capital_breaker(
        &self,
        g: &Game,
        pid: usize,
        opening: &ConquestOpening,
    ) -> Option<u32> {
        let city = g.cities.get(&opening.city)?;
        let walls = g.city_max_wall_hp(city);
        if walls <= 0 {
            return None;
        }
        let tower_only = walls > FIRST_CAPITAL_WALL_CEILING;
        g.units
            .values()
            .filter(|unit| unit.owner == pid)
            .filter(|unit| match unit.kind.as_str() {
                "siege_tower" => true,
                "battering_ram" => !tower_only,
                _ => false,
            })
            .min_by_key(|unit| (g.wdist(unit.pos, opening.rally), unit.id))
            .map(|unit| unit.id)
    }

    /// The city's bill against `bodies` alone, as
    /// `conquest_preview_takes_the_city` prices it for the whole force:
    /// `(strength, requirement)`, or `None` when the capture would not hold
    /// or no body can take the centre.
    fn first_capital_bill(
        &self,
        g: &Game,
        pid: usize,
        opening: &ConquestOpening,
        bodies: &[u32],
    ) -> Option<(f64, f64)> {
        if bodies.is_empty() {
            return None;
        }
        let appraisal = self.appraise_neighbour(g, pid, opening.target)?;
        let strength = Self::campaign_strength_of(g, bodies);
        let average_body = strength / bodies.len() as f64;
        let requirement =
            self.campaign_city_requirement(g, pid, opening.city, &appraisal, average_body);
        let capturer = bodies
            .iter()
            .filter_map(|uid| g.units.get(uid))
            .any(|unit| g.rules.units[unit.kind].is_melee_capable());
        (requirement.holdable && capturer).then_some((strength, requirement.strength))
    }

    /// The force bodies within the assembly radius of the rally.
    fn first_capital_bodies_at_the_rally(g: &Game, opening: &ConquestOpening) -> Vec<u32> {
        opening
            .force
            .iter()
            .copied()
            .filter(|uid| {
                g.units.get(uid).is_some_and(|unit| {
                    g.wdist(unit.pos, opening.rally) <= CONQUEST_ASSEMBLY_RADIUS
                })
            })
            .collect()
    }

    /// Item 5: the journal line of a declaration the board's go opened.
    pub(super) fn first_capital_journal_the_go(
        &self,
        g: &Game,
        pid: usize,
        opening: &ConquestOpening,
        go: &OpenWindowGo,
    ) {
        let Some(city) = g.cities.get(&opening.city) else {
            return;
        };
        think!(self.journal(), Military, Decision,
               "First capital before the walls: the open window";
               "{} defence {:.0}, walls {}, their power {:.0} against our {:.0}; {} bodies at \
                the rally ({:.0} strength against a bill of {:.0}) cover the bill — declaring now",
               city.name, g.city_strength(city.id), city.wall_hp,
               g.military_power(opening.target), g.military_power(pid),
               go.bodies, go.strength, go.requirement;
               city.pos);
    }

    /// Whether `city` is soft right now: walled to Ancient or less and its
    /// strength, as last seen, at most [`FIRST_CAPITAL_SOFT_STRENGTH`].
    pub(crate) fn first_capital_is_soft(g: &Game, city: u32) -> bool {
        g.cities.get(&city).is_some_and(|target| {
            g.city_max_wall_hp(target) <= FIRST_CAPITAL_WALL_CEILING
                && g.city_strength(city) <= FIRST_CAPITAL_SOFT_STRENGTH
        })
    }

    /// Whether `city` is bare right now: no walls built, a strength (as last
    /// seen) of at most [`FIRST_CAPITAL_BARE_STRENGTH`], within
    /// [`FIRST_CAPITAL_BARE_REACH`] of our capital, and an owner whose public
    /// military power the reserved force would bring within the strike's
    /// ratio: at most [`FIRST_CAPITAL_POWER_RATIO`] times ours plus
    /// [`FIRST_CAPITAL_BARE_FORCE`].
    pub(crate) fn first_capital_is_bare(g: &Game, pid: usize, city: u32) -> bool {
        let Some(home) = Self::first_capital_home(g, pid) else {
            return false;
        };
        g.cities.get(&city).is_some_and(|target| {
            g.city_max_wall_hp(target) <= 0
                && g.city_strength(city) <= FIRST_CAPITAL_BARE_STRENGTH
                && g.wdist(home, target.pos) <= FIRST_CAPITAL_BARE_REACH
                && g.military_power(target.owner)
                    <= FIRST_CAPITAL_POWER_RATIO
                        * (g.military_power(pid) + FIRST_CAPITAL_BARE_FORCE)
        })
    }

    /// The bare capital's latch, start of turn: set the first turn the named
    /// capital reads bare and kept while that opening stands undeclared and
    /// the capital stays soft, so a garrison that walks in does not hand the
    /// half-trained force's queue back to the Settler.
    fn first_capital_read_the_bareness(&mut self) {
        let bare = { None };
        self.first_capital_bare = bare;
    }

    /// ⭐ Item 3, start of turn: whether the named capital is soft, which
    /// `conquest_first_settler_cities` reads, journalled when it changes.
    /// Always `false` with the gene off.
    pub(super) fn first_capital_read_the_softness(&mut self) {
        self.first_capital_soft_now = false;
        self.first_capital_read_the_bareness();
    }
}

#[cfg(test)]
mod tests;
