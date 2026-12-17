//! `score-seat-plays-for-points` (opt-in): a seat whose assigned target is the
//! Score Victory spends its production on what the host's tally pays for.
//!
//! ## Why
//!
//! The Score target maps to `GrandStrategy::Expansion` and had almost no code
//! of its own. The first live Rome game on it (`civvis-20261112T190022Z`,
//! Deity, 6 players, Continents, Online, turn limit 170) finished sixth of
//! six at the tally: 529 against Persia's 1,531, the weakest rival 803.
//!
//! - **No wonder.** The rivals finished 13, 9, 9, 5 and 3. The wonder arm
//!   opens its lane on a Score target and then prices the wonder at a flat
//!   +180 raw, which never beats a Library's ~960 (see the comment at
//!   `LIVE_WONDER_RACE_BONUS` in the arm). Worse, opening the lane switches
//!   OFF the live race (`live_race_opens` requires `!lane_opens`), so a Score
//!   seat prices wonders lower than a seat with no target at all. At turn 134
//!   Rome could build Mont St Michel (355 Production) and four 460-Production
//!   wonders at 27 a turn. A wonder is 15 points and a 3-4 Era Score moment
//!   (`Expansion1_Moments.xml`: `MOMENT_BUILDING_CONSTRUCTED_GAME_ERA_WONDER`
//!   4, `..._PAST_ERA_WONDER` 3).
//! - **An army nobody fought.** No war with any major or city-state all game,
//!   no city lost, yet 3,688 of 13,788 Production (27%) went to units (2,680 of
//!   9,944 after turn 100). The land target asked two bodies a city in the
//!   foundation window, then one a city times `peacetime-deterrence`'s 1.5
//!   (Persia fielded 2.4x our power), plus a composition buffer of two: 18
//!   military units for 10 cities at the tally. A unit is 0 points.
//! - **The Throne.** The Government Plaza took the Warlord's Throne, which
//!   pays only on a capture. Either tier-one building is one point; the
//!   Ancestral Hall adds +50% Production toward Settlers in its city and a
//!   Builder for every new city (`plaza-serves-the-scientist`'s list).
//! - **Unfinished work at the tally.** 601 Production stood in queues at
//!   turn 171 that never finished: two Neighborhoods, a Theater Square, a
//!   Campus, an Entertainment Complex and 148 on the Manhattan Project.
//!
//! ## What the gene does
//!
//! Only on a seat whose assigned target is `VictoryTarget::Score`; an exact
//! no-op off and on every other target.
//!
//! 1. **Wonders: moved to `score-seat-raises-wonders`.** This gene first
//!    priced a Score lane's wonder at the live race's bonus instead of +180.
//!    It never fired live (the ranking that reads it runs only on an idle
//!    queue) and, in the coordinator's 60-seed paired sim, built 0.10 wonders
//!    a game against 0.08 while costing 0.40 cities (z -2.0): at that price a
//!    ten-turn wonder in a city with three buildings out-bids a Settler. The
//!    price is withdrawn; the wonder program is a queue claim in
//!    `advanced/score_wonders.rs`.
//! 2. **The army: its own gene, `score-seat-trims-the-idle-army`** (opt-in;
//!    acts only with this gene on too). Armed live at 21:04Z on 2026-11-12
//!    as part of this gene, the trim held one body a city from turn 1:
//!    civvis-20261112T211954Z fielded 4-6 combat units at t20-t50, the
//!    Mapuche (223-285 military against our 56-107) declared at t24 and took
//!    Rome by t50. Split out and floored by defence: it acts only from turn
//!    80 (Online), with four cities, at peace with every major and no paying
//!    city named (`score-seat-takes-what-pays`), and while our military is at
//!    least 0.8 of the strongest neighbour's (see
//!    [`SCORE_TRIM_NEIGHBOUR_RATIO`] for the eleven games behind the ratio).
//!    Then the land target is one body a city, four at least, never above
//!    the stock target, and the buffer of two above the land and sea targets
//!    is dropped. A frontier city with no soldier on its tile keeps the stock
//!    pricing. A threatened city, a barbarian alarm, the Settler escorts and
//!    every claim that names a unit (walls, frontier defence, the contact
//!    fleet, the land eye, the deterrent) are untouched.
//! 3. **The Plaza: withdrawn.** It took the Ancestral Hall and then the
//!    Intelligence Agency, which left the Grand Master's Chapel out: the
//!    Chapel is what lets Faith buy land units (`faith_purchase_land_units`
//!    in `data/buildings.json`), and the same sim read 40 less military at the
//!    end and 0.22 more cities lost. The stock list stands.
//! 4. **The last turns.** Within [`SCORE_SPRINT_TURNS`] of the turn limit an
//!    item that cannot finish before the tally is priced out (a Settler must
//!    also walk to its site), so the queues go to what still scores.
//!
//! Journal: every line's reason starts `score-seat-plays-for-points:`, or
//! `score-seat-trims-the-idle-army:` for the army.
use super::*;

/// Turns a finished Settler is allowed to walk to its site before the tally.
pub(super) const SCORE_SPRINT_SETTLER_WALK: f64 = 4.0;

/// `score-seat-trims-the-idle-army`: the trimmed land target never falls
/// below this many bodies, nor below one a city.
pub(super) const SCORE_TRIM_MIN_ARMY: usize = 4;

/// `score-seat-trims-the-idle-army`: a major with a known city this close to
/// one of ours is a neighbour (`near-rival-deterrence`'s radius).
pub(super) const SCORE_TRIM_NEIGHBOUR_TILES: i32 = 10;

/// What the gene's journal has already said. Observation only: nothing here
/// feeds a decision.
#[derive(Clone, Default)]
pub(super) struct ScoreSeatJournal {
    /// The last army line: (target, stock target, held, turn written).
    army: Option<(usize, usize, usize, u32)>,
    /// The turn limit whose last-turns line has been written.
    sprint: Option<u32>,
}

impl AdvancedAi {
    /// The land army target under the hold: one body a city, never above the
    /// stock target. Unchanged off, off a Score target, and at war.
    ///
    /// `score-seat-trims-the-idle-army`: `trims` is
    /// [`Self::score_seat_trims_here`]; the target is one body a city with at
    /// least [`SCORE_TRIM_MIN_ARMY`], never above the stock target.
    pub(super) fn score_seat_army_target(
        &self,
        city_count: usize,
        trims: bool,
        desired: usize,
    ) -> usize {
        if trims {
            desired.min(city_count.max(SCORE_TRIM_MIN_ARMY))
        } else {
            desired
        }
    }

    /// The strongest met major at peace with us that is not known to stand
    /// far off, and its military: a major counts unless we know at least one
    /// of its cities and every one we know is more than
    /// [`SCORE_TRIM_NEIGHBOUR_TILES`] from all of ours. A major whose cities we
    /// have not seen counts: Portugal took Ostia at t58 of
    /// civvis-20261112T201530Z with none of its cities in sight.
    pub(super) fn score_seat_neighbour(&self, g: &Game, pid: usize) -> Option<(usize, f64)> {
        let ours: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        g.players
            .iter()
            .filter(|other| {
                other.id != pid
                    && other.alive
                    && !other.is_minor
                    && !other.is_barbarian
                    && !other.is_free_city
                    && g.has_met(pid, other.id)
                    && !g.same_team(pid, other.id)
            })
            .filter(|other| {
                let mut known = g.cities.values().filter(|city| city.owner == other.id);
                let mut any = false;
                let near = known.any(|city| {
                    any = true;
                    ours.iter()
                        .any(|home| g.wdist(*home, city.pos) <= SCORE_TRIM_NEIGHBOUR_TILES)
                });
                near || !any
            })
            .map(|other| (other.id, g.military_power(other.id)))
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
    }
}

#[cfg(test)]
mod tests;
