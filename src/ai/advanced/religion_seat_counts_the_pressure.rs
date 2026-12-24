//! `religion-seat-counts-the-pressure`: a Religion-target founder's spreaders
//! go where the host's own pressure rows say a rival's majority is cheapest.
//!
//! **Why (live Deity Russia, 2026-11-10).** A Religious victory counts cities:
//! a strict majority of them in every living major. Until #4921 the live board
//! held only each city's majority religion, so every rival city read alike
//! and the shipped target score (`advanced_missionary_step`) paid `pop x 12`
//! and `capital x 18`, the largest and oldest cities. Those are the dearest.
//! civvis-20261110T005727Z spent 93 verified charges on Brazil's nine cities
//! and held two; civvis-20261110T012017Z spent about 250 charges for four of
//! five majors.
//!
//! The banner rows the host now exports (`Game::observed_city_faiths`) say
//! what a city costs. In civvis-20261110T031523Z, Nubia's cities needed 2, 3,
//! 3, 4 and 5 Missionary charges at t60, so its majority of three cost 8; at
//! t110 its nine cities needed 2, 5, 6, 7, 7, 8, 9, 9 and 10, so a majority of
//! five cost 27 taking the cheapest and 43 taking the dearest. Rival lifetime
//! pressure in a rival city ran at a median 882 at t50, 1,944 at t75 and 3,527
//! at t116.
//!
//! **The arithmetic is the host's.** A spread adds the unit's pressure to its
//! faith and removes a share of every other faith's (`Game::do_spread`:
//! Missionary 200 and 10%, Apostle 220 and 25%, read back from the live rows
//! as +200 with the other faiths at x0.90 on 141 spreads and +220 at x0.75 on
//! 12; the religionless row does not move). Citizens are then seated by the
//! largest-remainder method and the faith with the most is the majority from
//! half of them up ([`FlipRows::holds`], 1,664 of 1,664 exported city-turns).
//!
//! **What the gene does**, for a seat aiming at Religion spreading its own
//! faith ([`AdvancedAi::religion_seat_pressure_plan`]). For every major whose
//! cities carry rows:
//! - its cities not yet ours are ranked by the charges an unpromoted Apostle
//!   would need, and the cheapest it still owes our majority, plus
//!   [`CAMPAIGN_SPARE`], are its *campaign*;
//! - a campaign city is paid [`CAMPAIGN_BONUS`], less [`CHARGE_COST`] for
//!   each charge this spreader would need there at its own strength, health
//!   and promotions (counted up to [`CHARGE_CAP`], so a campaign city never
//!   reads below one outside it), plus [`SOLO_FLIP_BONUS`] when its
//!   remaining charges finish the flip, plus [`ADVANTAGE_BONUS`] for each
//!   charge it saves there against an unpromoted Apostle. The host deals an
//!   Apostle one useful promotion of seven in turn (41 Apostles of
//!   civvis-20261110T075110Z: six each of Translator, Proselytizer and the
//!   rest), so a Translator, whose charge is worth three abroad, is one unit
//!   in seven and belongs on the entrenched cities;
//! - a native spreader on a short route counts the turns to walk as well
//!   as the turns it would spend spreading. A nearby city the same unit
//!   can finish in fewer turns gets a bonus over a city that merely costs
//!   fewer charges. The safe-move checks still decide whether it can step;
//! - a city outside the campaign is charged [`OUTSIDE_CAMPAIGN`];
//! - the shipped population and capital terms are taken back for both.
//!
//! A city with no rows, a city-state, our own cities, another faith's spreader
//! and a seat aiming elsewhere keep the shipped score. Off, nothing changes.
//!
//! A simulated game has no banner rows, so until 2026-12-22 the gene did
//! nothing there: self-play priced a rule that never ran, and a simulated
//! Religion seat chose its cities by population. It now reads the city's own
//! pressure ([`FlipRows::read`]), the number the host's rows show.

use super::*;
use crate::shared_sort::SharedSort;

mod planned_spreads;

/// Charges past which a city reads as out of one corps' reach.
pub(super) const CHARGE_CAP: u32 = 12;

/// The spreader a rival's cities are ranked for: an unpromoted Apostle at full
/// health (`data/units.json` `religious_spread` 220, eviction 25%).
const REFERENCE_SPREAD: f64 = 220.0;
const REFERENCE_EVICTION: f64 = 0.25;

/// Cities beyond the majority still owed that stay in a rival's campaign, so
/// one that slips back does not leave the corps without a target there.
pub(super) const CAMPAIGN_SPARE: usize = 1;

/// Paid to a campaign city.
pub(super) const CAMPAIGN_BONUS: i32 = 200;

/// Paid against each charge this spreader still needs in a campaign city.
pub(super) const CHARGE_COST: i32 = 30;

/// Paid when this spreader's own remaining charges finish the flip.
pub(super) const SOLO_FLIP_BONUS: i32 = 45;

/// Paid for each charge this spreader saves in a campaign city against an
/// unpromoted Apostle: a Translator or Proselytizer goes where its promotion
/// counts, and leaves the cheap cities to the rest.
pub(super) const ADVANTAGE_BONUS: i32 = 25;

/// Paid against a major's city outside its campaign.
pub(super) const OUTSIDE_CAMPAIGN: i32 = 180;

/// How near a city a spreader of ours counts as already working it: one
/// turn's walk on open ground.
pub(super) const CORPS_AT_A_CITY: i32 = 4;

/// Count only quick completions, not a distant campaign whose route or
/// pressure will have changed before the first spread.
const QUICK_FLIP_HORIZON: i32 = 4;

/// Travel and spreading use the same unit's time. Take an optimistic lower
/// bound on walking, with enough movement left to execute the first spread.
/// A unit cannot convert a city by itself with more charges than it holds.
fn quick_flip_value(
    distance: i32,
    moves_now: f64,
    moves_each_turn: f64,
    charges_needed: u32,
    charges_left: u32,
) -> i32 {
    if charges_needed == 0 || charges_needed > charges_left {
        return 0;
    }
    let walking = f64::from((distance - 1).max(0));
    let travel_turns =
        ((walking + 1.0 - moves_now.max(0.0)) / moves_each_turn.max(1.0)).ceil() as i32;
    (QUICK_FLIP_HORIZON - travel_turns.max(0) - charges_needed as i32).max(0) * CHARGE_COST
}

/// The shipped target score's weights on population and on a capital
/// (`advanced_missionary_step`), taken back for a city the plan prices.
const SHIPPED_POP_WEIGHT: i32 = 12;
const SHIPPED_CAPITAL_BONUS: i32 = 18;

/// A city's banner rows as a flip forecast reads them: lifetime pressure of
/// our faith, of each other faith, and of the Citizens following none.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct FlipRows {
    pub pop: i32,
    pub own: f64,
    pub others: Vec<f64>,
    pub none: f64,
}

impl FlipRows {
    /// The rows the host showed for `city`, split around `religion`.
    pub(super) fn observed(g: &Game, city: &crate::game::City, religion: &str) -> Option<Self> {
        let rows = g.observed_city_faiths.get(&city.id)?;
        if rows.is_empty() {
            return None;
        }
        let mut flip = FlipRows {
            pop: city.pop.max(0),
            own: 0.0,
            others: Vec::new(),
            none: 0.0,
        };
        for row in rows {
            match row.religion.as_deref() {
                Some(faith) if faith == religion => flip.own += row.pressure,
                Some(_) if row.pressure > 0.0 => flip.others.push(row.pressure),
                Some(_) => {}
                None => flip.none += row.pressure,
            }
        }
        Some(flip)
    }

    /// The rows of a city whose own pressure is exact: every simulated game.
    pub(super) fn native(city: &crate::game::City, religion: &str) -> Self {
        FlipRows {
            pop: city.pop.max(0),
            own: city.pressure.get(religion).copied().unwrap_or(0.0),
            others: city
                .pressure
                .iter()
                .filter(|(faith, pressure)| faith.as_str() != religion && **pressure > 0.0)
                .map(|(_, pressure)| *pressure)
                .collect(),
            none: city.atheist_pressure.max(0.0),
        }
    }

    /// Whether `g` is a simulated game. A live board always carries what the
    /// host showed; a city without rows there is unknown, not free of faith.
    pub(super) fn simulated(g: &Game) -> bool {
        g.host_observed.is_empty() && g.observed_city_faiths.is_empty()
    }

    /// The rows a spreader may price `city` by: the host's on a live board,
    /// the city's own pressure in a simulated game.
    pub(super) fn read(g: &Game, city: &crate::game::City, religion: &str) -> Option<Self> {
        if Self::simulated(g) {
            return Some(Self::native(city, religion));
        }
        Self::observed(g, city, religion)
    }

    /// Citizens seated for our faith and for the religionless row by the
    /// largest-remainder method: whole parts of `pop x pressure / total`
    /// first, then one each to the largest fractional parts, a tie going to
    /// the greater pressure and then to a faith ahead of the religionless.
    fn seats(&self) -> (i32, i32) {
        let rows = std::iter::once(self.own)
            .chain(self.others.iter().copied())
            .chain(std::iter::once(self.none));
        let total: f64 = rows.clone().sum();
        if self.pop <= 0 || total <= f64::EPSILON {
            return (0, 0);
        }
        let quota = |pressure| {
            let quota: f64 = f64::from(self.pop) * pressure / total;
            let whole = quota.floor();
            (whole as i32, quota - whole)
        };
        let (own_whole, own_frac) = quota(self.own);
        let (none_whole, none_frac) = quota(self.none);
        let (mut whole_seats, mut own_rank, mut none_rank) = (own_whole, 0, 0);
        // Only these two rows can affect the caller. Count how many positive
        // rows would sort ahead of each rather than allocating and sorting
        // every row. An exact tie puts ours first and the religionless last.
        for pressure in self.others.iter().copied() {
            let (whole, frac) = quota(pressure);
            whole_seats += whole;
            if pressure > 0.0 {
                own_rank += usize::from(
                    frac.total_cmp(&own_frac)
                        .then_with(|| pressure.total_cmp(&self.own))
                        .is_gt(),
                );
                none_rank += usize::from(
                    !frac
                        .total_cmp(&none_frac)
                        .then_with(|| pressure.total_cmp(&self.none))
                        .is_lt(),
                );
            }
        }
        let own_ahead_of_none = own_frac
            .total_cmp(&none_frac)
            .then_with(|| self.own.total_cmp(&self.none))
            .is_ge();
        own_rank += usize::from(self.none > 0.0 && !own_ahead_of_none);
        none_rank += usize::from(self.own > 0.0 && own_ahead_of_none);
        let left = (self.pop - (whole_seats + none_whole)).max(0) as usize;
        (
            own_whole + i32::from(self.own > 0.0 && own_rank < left),
            none_whole + i32::from(self.none > 0.0 && none_rank < left),
        )
    }

    /// Whether our faith is the city's majority as the host decides it: no
    /// other faith out-presses it, and its followers are more than half the
    /// Citizens, or exactly half with the religionless half not out-pressing
    /// it. A level rival faith is read as not ours.
    pub(super) fn holds(&self) -> bool {
        if self.own <= 0.0 || self.others.iter().any(|other| *other >= self.own) {
            return false;
        }
        if self.pop <= 0 {
            let total = self.own + self.others.iter().sum::<f64>() + self.none;
            return self.own * 2.0 > total;
        }
        let (followers, religionless) = self.seats();
        followers * 2 > self.pop
            || (followers * 2 == self.pop && !(self.none > self.own && religionless == followers))
    }

    fn add_spread(&mut self, (added, removed): (f64, f64)) {
        self.own += added;
        for other in &mut self.others {
            *other *= 1.0 - removed;
        }
    }

    /// Spreads of `spread` pressure, each removing `eviction` of every other
    /// faith's, until our faith holds the city. `CHARGE_CAP + 1` when the cap
    /// does not reach it.
    pub(super) fn charges(&self, spread: f64, eviction: f64) -> u32 {
        let mut rows = self.clone();
        for used in 0..=CHARGE_CAP {
            if rows.holds() {
                return used;
            }
            rows.add_spread((spread, eviction));
        }
        CHARGE_CAP + 1
    }
}

fn living_major(seat: &crate::game::Player) -> bool {
    seat.alive && !seat.is_minor && !seat.is_barbarian && !seat.is_free_city
}

impl AdvancedAi {
    /// The charges the cities this seat can see still ask of its corps: for
    /// every rival major, the unpromoted-Apostle charges of the cheapest
    /// cities it still owes our majority (plus [`CAMPAIGN_SPARE`]), and for
    /// every city of ours not on our faith, a Missionary's. Each city counts
    /// up to [`CHARGE_CAP`]. `None` when the host has shown no rows, which is
    /// every simulated game.
    pub(super) fn campaign_charges_known(g: &Game, pid: usize, religion: &str) -> Option<u32> {
        if g.observed_city_faiths.is_empty() {
            return None;
        }
        let mut demand = 0;
        for rival in g.players.iter().filter(|rival| {
            rival.alive && !rival.is_minor && !rival.is_barbarian && !rival.is_free_city
        }) {
            let cities: Vec<&crate::game::City> = g
                .cities
                .values()
                .filter(|city| city.owner == rival.id)
                .collect();
            let mut open: Vec<u32> = cities
                .iter()
                .filter(|city| g.city_religion(city) != Some(religion))
                .filter_map(|city| FlipRows::observed(g, city, religion))
                .map(|rows| {
                    if rival.id == pid {
                        rows.charges(200.0, 0.10)
                    } else {
                        rows.charges(REFERENCE_SPREAD, REFERENCE_EVICTION)
                    }
                    .min(CHARGE_CAP)
                })
                .collect();
            if rival.id == pid {
                demand += open.iter().sum::<u32>();
                continue;
            }
            if g.same_team(pid, rival.id) {
                continue;
            }
            let held = cities
                .iter()
                .filter(|city| g.city_religion(city) == Some(religion))
                .count();
            let count = g
                .observed_public_empire_stats
                .get(&rival.id)
                .and_then(|stats| stats.city_count)
                .map_or(cities.len(), |count| count.max(cities.len()));
            let owed = (count / 2 + 1).saturating_sub(held);
            open.sort_unstable();
            demand += open.iter().take(owed + CAMPAIGN_SPARE).sum::<u32>();
        }
        Some(demand)
    }

    /// EXPERIMENT ONLY: a number from the environment for the measured seat.
    pub(super) fn spreader_trial(g: &Game, pid: usize, name: &str, shipped: i32) -> i32 {
        if !g.is_handicap_exempt(pid) && g.host_observed.is_empty() {
            return shipped;
        }
        std::env::var(name)
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(shipped)
    }

    /// The target within `reach` tiles of `uid` that the spreaders already
    /// around it can convert between them, each keeping its last charge: the
    /// nearest, then the one that needs the fewest charges. An index into
    /// `targets`; only a rival's city the pressure plan prices counts.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn city_the_corps_can_finish(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        religion: &str,
        targets: &[u32],
        plan: &BTreeMap<u32, i32>,
        reach: i32,
    ) -> Option<usize> {
        let here = g.units.get(&uid)?.pos;
        let (spread, eviction) = Self::spreader_strength(g, uid);
        targets
            .iter()
            .enumerate()
            .filter(|(_, cid)| plan.contains_key(cid))
            .filter_map(|(index, cid)| {
                let city = &g.cities[cid];
                let distance = g.wdist(here, city.pos);
                if distance > reach {
                    return None;
                }
                let needed = FlipRows::read(g, city, religion)?.charges(spread, eviction);
                if needed == 0 || needed > CHARGE_CAP {
                    return None;
                }
                let at_hand: i32 = g
                    .units
                    .values()
                    .filter(|unit| {
                        unit.owner == pid
                            && unit.charges > 1
                            && matches!(unit.kind.as_str(), "apostle" | "missionary")
                            && unit.religion.as_deref() == Some(religion)
                            && g.wdist(unit.pos, city.pos) <= CORPS_AT_A_CITY
                    })
                    .map(|unit| unit.charges - 1)
                    .sum();
                (needed as i32 <= at_hand).then_some((distance.max(1), needed, index))
            })
            .min()
            .map(|(_, _, index)| index)
    }

    /// What one spread by `uid` adds to its faith in a foreign city and the
    /// share of every other faith's pressure it removes (`Game::do_spread`).
    pub(super) fn spreader_strength(g: &Game, uid: u32) -> (f64, f64) {
        g.religious_spread_effect(&g.units[&uid], true)
    }

    pub(super) fn take_adjacent_holdout_flip(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        offensive: bool,
    ) -> bool {
        let (city, moved) =
            if let Some(cid) = self.religion_seat_adjacent_holdout_flip(g, pid, uid, offensive) {
                (cid, false)
            } else {
                let Some((to, cid)) = self.deciding_conversion_step(g, pid, uid, offensive) else {
                    return false;
                };
                if g.apply(pid, &Action::Move { unit: uid, to }).is_err() {
                    return false;
                }
                (cid, true)
            };
        let speaker = if g.units[&uid].kind == "missionary" {
            "Missionary"
        } else {
            "Apostle"
        };
        if g.apply(pid, &Action::Spread { unit: uid }).is_err() {
            return moved;
        }
        think!(self.journal(), Faith, Decision,
            "{} takes the adjacent conversion in {}", speaker, g.cities[&city].name;
            "the host's observed pressure puts the city one charge away, and the conversion matters to the world majority race");
        true
    }

    /// An adjacent foreign city whose banner would change with this charge.
    /// Return its projected pressure separately from the observed rows.
    fn adjacent_one_charge_conversion(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        offensive: bool,
    ) -> Option<(u32, FlipRows)> {
        self.one_charge_conversion_from(g, pid, uid, offensive, g.units.get(&uid)?.pos)
    }

    /// One step can put the last city needed for victory in range. A kept
    /// Apostle would otherwise leave to hunt a rival. Count the holdout's
    /// cities from the host before diverting it, and leave movement to spread.
    fn deciding_conversion_step(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        offensive: bool,
    ) -> Option<(Pos, u32)> {
        if !offensive
            || pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || !self.religion_seat_counts_the_pressure
        {
            return None;
        }
        let (converted, total) = g.religious_conversion_from_host(pid)?;
        if converted == 0 || converted + 1 != total {
            return None;
        }
        let unit = g.units.get(&uid)?;
        let faith = g.players[pid].religion.as_deref()?;
        if unit.kind != "apostle" || unit.moves_left <= 0.0 || unit.charges <= 0 {
            return None;
        }
        let mut holdouts = g
            .players
            .iter()
            .filter(|p| p.id != pid && living_major(p) && !g.civ_follows_religion(p.id, faith));
        let owner = holdouts.next()?.id;
        if holdouts.next().is_some()
            || g.is_at_war(pid, owner)
            || !Self::adjacent_flip_clinches_native_majority(g, owner, faith)
        {
            return None;
        }
        g.nbrs(unit.pos).into_iter().find_map(|to| {
            let cid = planned_spreads::spread_target(g, to)?;
            let city = &g.cities[&cid];
            if city.owner != owner
                || g.wdist(unit.pos, city.pos) != 2
                || !g.host_observed.contains(&to)
                || g.rules.is_water(g.map.get(to)?)
                || !g.can_move(uid, to)
                || g.can_move_observed_step(uid, unit.pos, to) == Some(false)
                || g.step_cost_for(uid, unit.pos, to) >= unit.moves_left
            {
                return None;
            }
            self.one_charge_conversion_from(g, pid, uid, offensive, to)?;
            Some((to, cid))
        })
    }

    fn one_charge_conversion_from(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        offensive: bool,
        from: Pos,
    ) -> Option<(u32, FlipRows)> {
        if !offensive
            || pid != crate::game::MIRRORED_SEAT
            || !self.religion_seat_counts_the_pressure
            || self.active_victory_target(g) != Some(VictoryTarget::Religion)
            || !g.victory_conditions.religious
            || g.host_observed.is_empty()
            || g.players[pid].team.is_some()
        {
            return None;
        }
        let unit = g.units.get(&uid)?;
        let faith = g.players[pid].religion.as_deref()?;
        if unit.owner != pid
            || !matches!(unit.kind.as_str(), "apostle" | "missionary")
            || unit.religion.as_deref() != Some(faith)
            || unit.moves_left <= 0.0
            || unit.charges <= 0
            || g.is_embarked(unit)
        {
            return None;
        }
        // Spread has no target parameter. Read the same center/neighbor
        // selection that the modeled order will use.
        let cid = g
            .city_at(from)
            .or_else(|| g.nbrs(from).into_iter().find_map(|pos| g.city_at(pos)))?;
        let city = &g.cities[&cid];
        if city.owner == pid
            || !living_major(&g.players[city.owner])
            || !self.religion_target_war_allowed(g, pid, city.owner, faith)
            || g.civ_follows_religion(city.owner, faith)
            || g.city_religion(city) == Some(faith)
            || g.governor_effect(
                city.owner,
                cid,
                crate::name!("ignore_foreign_religious_pressure"),
            ) > 0.0
        {
            return None;
        }
        let mut rows = FlipRows::observed(g, city, faith)?;
        if rows.holds() || !g.civ_follows_religion(pid, faith) {
            return None;
        }
        rows.add_spread(Self::spreader_strength(g, uid));
        rows.holds().then_some((cid, rows))
    }

    /// Cash a known single-charge conversion in the last holdout before an
    /// Apostle marches off to fight. Also spend a charge otherwise reserved
    /// for escort or scouting when it clinches an earlier majority.
    /// Native Arabia 20261204T105503Z kept the final
    /// charge at Cahokia on turn 154 and at Chen on turn 178, each one city
    /// short of winning that majority. Keep adjacent combat first.
    pub(super) fn religion_seat_adjacent_holdout_flip(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        offensive: bool,
    ) -> Option<u32> {
        let (cid, _) = self.adjacent_one_charge_conversion(g, pid, uid, offensive)?;
        let city = &g.cities[&cid];
        let unit = &g.units[&uid];
        let faith = g.players[pid].religion.as_deref()?;
        // A last-charge escort or scout may stand next to a city that
        // settles one majority while other majors still need us.
        // Avoid guessing which city the untargeted host spread would select.
        if unit.charges == 1
            && self.keeps_its_last_charge(g, pid, uid)
            && planned_spreads::spread_target(g, unit.pos) == Some(cid)
            && Self::adjacent_flip_clinches_native_majority(g, city.owner, faith)
        {
            return Some(cid);
        }
        // Only Apostles interrupt a hunt for progress short of a majority.
        if unit.kind != "apostle" {
            return None;
        }
        // A partial map must not certify a majority for the other majors.
        let mut converted = 0;
        for rival in g
            .players
            .iter()
            .filter(|seat| seat.id != pid && seat.id != city.owner && living_major(seat))
        {
            if !g.civ_follows_religion(rival.id, faith) {
                return None;
            }
            converted += 1;
        }
        (converted > 0).then_some(cid)
    }

    fn adjacent_flip_clinches_native_majority(g: &Game, owner: usize, faith: &str) -> bool {
        let Some(count) = g
            .observed_public_empire_stats
            .get(&owner)
            .and_then(|stats| stats.city_count)
            .filter(|count| *count > 0)
        else {
            return false;
        };
        let mut read = 0;
        let mut held = 0;
        for city in g.cities.values().filter(|city| city.owner == owner) {
            if !g
                .observed_city_faiths
                .get(&city.id)
                .is_some_and(|rows| !rows.is_empty())
            {
                return false;
            }
            read += 1;
            held += usize::from(g.city_religion(city) == Some(faith));
        }
        // Sidon, 20261206T160742Z t83. Three of Phoenicia's seven cities
        // already followed us among the five we knew. A fourth suffices
        // even if every unseen city opposes us. Reject inconsistent totals.
        read <= count && held == count / 2
    }

    /// The adjustment to the spreader's target score for each rival major's
    /// city whose rows can be read, by city. Empty with the gene off,
    /// on another target, or for another faith's spreader. See the module.
    pub(super) fn religion_seat_pressure_plan(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        religion: &str,
    ) -> BTreeMap<u32, i32> {
        let mut plan = BTreeMap::new();
        if !self.religion_seat_counts_the_pressure
            || self.active_victory_target(g) != Some(VictoryTarget::Religion)
            || g.players[pid].religion.as_deref() != Some(religion)
            || (g.observed_city_faiths.is_empty() && !FlipRows::simulated(g))
        {
            return plan;
        }
        let (spread, eviction) = Self::spreader_strength(g, uid);
        if spread <= 0.0 {
            return plan;
        }
        let charges_left = g.units[&uid].charges.max(0) as u32;
        let mut cheapest: Option<(u32, String)> = None;
        for rival in g.players.iter().filter(|rival| {
            rival.id != pid
                && rival.alive
                && !rival.is_minor
                && !rival.is_barbarian
                && !rival.is_free_city
                && !g.same_team(pid, rival.id)
                && self.religion_target_war_allowed(g, pid, rival.id, religion)
                // The target loop cannot use these scores. In the winning
                // Saladin t167 board, this skips 14 of 17 city forecasts.
                && !(self.religion_finishes_majorities
                    && self.religion_campaign_releases_civ(g, rival.id, religion))
        }) {
            let cities: Vec<&crate::game::City> = g
                .cities
                .values()
                .filter(|city| city.owner == rival.id)
                .collect();
            let held = cities
                .iter()
                .filter(|city| g.city_religion(city) == Some(religion))
                .count();
            let count = g
                .observed_public_empire_stats
                .get(&rival.id)
                .and_then(|stats| stats.city_count)
                .map_or(cities.len(), |count| count.max(cities.len()));
            let owed = (count / 2 + 1).saturating_sub(held);
            let mut open: Vec<(u32, u32, FlipRows)> = cities
                .iter()
                .filter(|city| g.city_religion(city) != Some(religion))
                .filter_map(|city| {
                    let rows = FlipRows::read(g, city, religion)?;
                    Some((
                        rows.charges(REFERENCE_SPREAD, REFERENCE_EVICTION),
                        city.id,
                        rows,
                    ))
                })
                .collect();
            open.sort_by_key_shared(|row| (row.0, row.1));
            for (rank, (reference, cid, rows)) in open.iter().enumerate() {
                let city = &g.cities[cid];
                let shipped = city.pop.max(0) * SHIPPED_POP_WEIGHT
                    + i32::from(city.is_capital) * SHIPPED_CAPITAL_BONUS;
                let adjustment = if rank < owed + CAMPAIGN_SPARE {
                    let needed = if (spread, eviction) == (REFERENCE_SPREAD, REFERENCE_EVICTION) {
                        *reference
                    } else {
                        rows.charges(spread, eviction)
                    };
                    if cheapest.as_ref().is_none_or(|(least, _)| needed < *least) {
                        cheapest = Some((needed, city.name.clone()));
                    }
                    let travel = Self::religion_seat_quick_native_flip_inner(
                        g,
                        pid,
                        uid,
                        city,
                        religion,
                        needed,
                        charges_left,
                        true,
                    );
                    CAMPAIGN_BONUS - needed.min(CHARGE_CAP) as i32 * CHARGE_COST
                        + if (1..=charges_left).contains(&needed) {
                            SOLO_FLIP_BONUS
                        } else {
                            0
                        }
                        + reference.saturating_sub(needed) as i32 * ADVANTAGE_BONUS
                        + travel
                } else {
                    -OUTSIDE_CAMPAIGN
                };
                plan.insert(*cid, adjustment - shipped);
            }
        }
        if let Some((needed, name)) = cheapest {
            think!(self.journal(), Faith, Detail,
                "{} spreader prices {} rival cities", religion, plan.len();
                "religion-seat-counts-the-pressure: the host's rows put {} at {} of this unit's charges within the eligible campaigns",
                name, needed);
        }
        plan
    }

    #[cfg(test)]
    fn religion_seat_quick_native_flip(
        g: &Game,
        pid: usize,
        uid: u32,
        city: &crate::game::City,
        religion: &str,
        needed: u32,
        charges_left: u32,
    ) -> i32 {
        Self::religion_seat_quick_native_flip_inner(
            g,
            pid,
            uid,
            city,
            religion,
            needed,
            charges_left,
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn religion_seat_quick_native_flip_inner(
        g: &Game,
        pid: usize,
        uid: u32,
        city: &crate::game::City,
        religion: &str,
        needed: u32,
        charges_left: u32,
        allow_war: bool,
    ) -> i32 {
        if (g.host_observed.is_empty() && !FlipRows::simulated(g))
            || (!allow_war && g.is_at_war(pid, city.owner))
            || g.civ_follows_religion(city.owner, religion)
        {
            return 0;
        }
        let unit = &g.units[&uid];
        let distance = g.wdist(unit.pos, city.pos);
        let bonus = quick_flip_value(
            distance,
            unit.moves_left,
            g.unit_max_moves(uid),
            needed,
            charges_left,
        );
        if bonus == 0 {
            return 0;
        }
        // The first step must support this short estimate. A path that
        // starts with a detour remains eligible at its ordinary value.
        let direct = if distance <= 1 {
            // A native spread does not name a city. Give no preference to
            // an ambiguous edge next to two City Centers.
            g.city_at(unit.pos).map_or_else(
                || {
                    g.nbrs(unit.pos)
                        .into_iter()
                        .filter_map(|pos| g.city_at(pos))
                        .count()
                        == 1
                },
                |id| id == city.id,
            )
        } else {
            g.route_step(uid, city.pos, 1)
                .is_some_and(|pos| g.can_move(uid, pos) && g.wdist(pos, city.pos) < distance)
        };
        if direct {
            bonus
        } else {
            0
        }
    }
}

#[cfg(test)]
mod adjacent_flip_tests;
#[cfg(test)]
mod tests;
