//! `spreader-steps-out-of-the-apostle`: a religious unit of ours never ends a
//! step where a rival Apostle or Inquisitor of another faith can reach it and
//! win the theological fight.
//!
//! **Why (10-09/10, 109 Emperor runs with events on disk).** Rival Apostles
//! attacked our religious units 1,039 times and killed 395 of them:
//! Missionaries 872 of the targets, Inquisitors 101, Gurus 61. 576 of the
//! fights (55%) were one or two tiles from one of our cities: the Missionary
//! had walked to `stop_range` 1 of its target and spread from beside it, and
//! a spread ends the unit's turn where it stands. Every kill hands the
//! winner's faith 250 pressure across a six-tile radius
//! (`religious_combat_pressure`; the host's `RELIGION_SPREAD_COMBAT_VICTORY`
//! is 250), so a founder's bloc beside the kill drops: G231456Z (Buddhism)
//! lost Missionaries at t90, t92 and twice at t103, went from five Buddhist
//! cities to none between t96 and t104, and lost the game at t106. Nothing
//! read the rival corps: `missionary_evades_raiders` reads Barbarians only,
//! and `theology-fights-only-to-win` only stops the fights we start.
//!
//! **What it does.** A rival religious unit is a threat to one of ours when
//! it is visible, of another faith, can initiate (an Apostle or an
//! Inquisitor), and its mean blow would kill our unit or out-trade it on the
//! tile in question (`Game::theological_exchange_preview_with_defender_at`:
//! our strength moves with us — home territory, a Holy Site of our faith
//! beside us, our units around us — so the same rival loses the fight on one
//! tile and wins it on the next; G213038Z t124 died stepping off such a
//! tile). Its reach is every tile beside the tile it stands on or could
//! stand on after a full turn's movement (`Game::threat_reach`). At the start
//! of each activation a threatened unit:
//! 1. spends a last charge on the city beside it, which removes the unit
//!    before any fight can (`last_charge_spends_here`);
//! 2. otherwise steps to the neighbour outside every threat's reach, nearest
//!    our cities first, or along the route to the nearest such tile this
//!    turn's movement still reaches;
//! 3. with none, spends a charge on the city beside it when it can, else
//!    steps to the neighbour the fewest threats reach.
//! The march (`religious_step_toward_range`) never steps into a threat's
//! reach either: with a dangerous neighbour it takes the route's own next
//! tile when that is safe, else a safe neighbour that still closes on the
//! target. A native Religion seat can also take a short observed side route
//! to a safe spread tile at a city it still owes. Otherwise it holds.
//!
//! **A Religion seat fears less** (`religion_seat_presses_on`). Live rival
//! Apostles rarely take the blow this file plans for. In 11 Deity games
//! (Russia, 2026-12-23, this rule on), our Missionaries and Apostles at 70 hit
//! points or more ended 711 turns with two or more rival Apostles or
//! Inquisitors within five tiles and none beside them: 1.3% were attacked and
//! 0.3% killed. With one beside them, 0.8% of 714 were killed. Under 70 and
//! beside one, 9% to 48% were. The full-turn reach called nearly all of these
//! unsafe, so the corps paced just short of its targets: from t143 to t158
//! `20261224T022943Z` had 40 to 60 charges within four tiles of cities it
//! still needed, spent about one a turn, and lost at t166 holding 148. On such
//! a seat a unit at [`FIT_TO_STAND`] or more does not flee. A charged native
//! spreader still routes around two visible Debaters who can kill it together
//! without either moving. A weaker unit avoids tiles beside a rival it sees.
//!
//! Exactly the shipped behaviour with the gene off or no threat in sight.

use super::missionary_field::SafeSteps;
use super::{AdvancedAi, VictoryTarget};
use crate::game::{Action, Game};
use crate::shared_sort::SharedSort;
use crate::Pos;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// How far off a rival is read at all: its full turn's reach plus ours, with
/// slack for roads.
const THREAT_HORIZON: i32 = 12;

/// Price a side route only after the direct steps fail. Bound both its
/// stretch beyond map distance and the amount of map the probe may read.
const SPREAD_DETOUR_MAX_STEPS: i32 = 20;
const SPREAD_DETOUR_SLACK: i32 = 4;
const SPREAD_DETOUR_MAX_VISITS: usize = 120;

/// A rival religious unit able to open a theological fight: every tile it can
/// strike from on a fresh turn, its own tile included. Whether it wins is read
/// per tile, since our strength moves with us (home territory, a Holy Site of
/// our faith beside us, our units around us).
pub(super) struct TheologicalThreat {
    rival: u32,
    strike_from: Vec<Pos>,
    /// How far past `strike_from` a pair of rivals is still counted:
    /// [`REACH_MARGIN`], or none on a Religion seat.
    margin: i32,
    /// `stalled-spreader-braves-the-march`: only a lethal blow counts.
    lethal_only: bool,
    /// `corps-comes-home-alive`: the blows of every rival in reach are
    /// counted together. See [`AdvancedAi::every_blow_kills`].
    every_blow: bool,
}

/// A rival Apostle's blow at the 75th percentile, over the blow the model
/// reads. Live, five games of 2026-11-10, full-health rival Apostles striking
/// our full-health units: 53 on an Apostle where the model reads 30 (mean 39,
/// 90th percentile 56), 63 on a Missionary where it reads 45. The host adds
/// difficulty and Intel strength, and the model does not see a rival's
/// Debater.
const BLOW_AT_THE_QUARTILE: f64 = 1.75;

/// How many blows on one unit of ours in one turn the corps plans for. Two
/// such blows kill a full-health Apostle, so a tile two rival Apostles reach
/// is unsafe for every unit of ours. The games played with this rule relaxed
/// to the mean blow (2026-11-10 07:30Z to 08:30Z) lost 11, 12 and 16 units
/// and converted 0 to 2 civs of 5; the four before it lost 0, 2, 9 and 13,
/// won once and reached 3 of 5 once, with as many kills.
const BLOWS_IN_A_TURN: usize = 2;

/// How far past the modelled reach a pair of rivals is still counted. Three
/// units traced on 2026-11-10 died at full health on the first tile the
/// model called out of reach: it misses a rival's roads and rivals it has not
/// seen.
const REACH_MARGIN: i32 = 1;

/// Hit points at which a Religion seat's unit ignores rival Apostles. See the
/// module note for the live rates on either side of it.
const FIT_TO_STAND: i32 = 70;

impl AdvancedAi {
    /// The visible rival Apostles and Inquisitors of another faith within
    /// [`THREAT_HORIZON`] of `uid`. Empty with the gene off, for a
    /// non-religious unit, or for a unit without a faith.
    pub(super) fn theological_threats(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
    ) -> Vec<TheologicalThreat> {
        if !self.spreader_steps_out_of_the_apostle {
            return Vec::new();
        }
        let Some(unit) = g.units.get(&uid) else {
            return Vec::new();
        };
        if g.rules.units[unit.kind].class != "religious" {
            return Vec::new();
        }
        let Some(faith) = unit
            .religion
            .clone()
            .or_else(|| g.players[pid].religion.clone())
        else {
            return Vec::new();
        };
        let presses_on = self.religion_seat_presses_on(g, pid);
        if presses_on && unit.hp >= FIT_TO_STAND {
            return Vec::new();
        }
        let ours = unit.pos;
        // `stalled-spreader-braves-the-march`: a stalled spreader on a
        // Religion seat yields only to a lethal blow. See
        // `advanced/stalled_spreader.rs`.
        // `religion-seat-presses-the-campaign`: from the start, on the same
        // terms. See `advanced/religion_seat_fields_apostles.rs`.
        let lethal_only = presses_on || self.spreader_braves_the_march(g, uid);
        g.units
            .values()
            .filter(|rival| {
                rival.owner != pid
                    && rival.hp > 0
                    && matches!(rival.kind.as_str(), "apostle" | "inquisitor")
                    && rival
                        .religion
                        .as_deref()
                        .is_some_and(|religion| religion != faith)
                    && g.wdist(rival.pos, ours) <= THREAT_HORIZON
                    && self.battlefront_unit_visible(g, pid, rival.id)
            })
            .map(|rival| {
                let mut strike_from = if presses_on {
                    Vec::new()
                } else {
                    g.threat_reach(rival.id)
                };
                strike_from.push(rival.pos);
                TheologicalThreat {
                    rival: rival.id,
                    strike_from,
                    margin: if presses_on { 0 } else { REACH_MARGIN },
                    lethal_only,
                    every_blow: self.corps_comes_home_alive,
                }
            })
            .collect()
    }

    /// The rival's mean blow at `ours` standing on `at` kills it, or deals
    /// more than the rival takes back. With `lethal_only`, only the kill.
    fn rival_wins_the_exchange(g: &Game, threat: &TheologicalThreat, ours: u32, at: Pos) -> bool {
        Self::threat_exchange_at(g, threat, ours, at).is_some_and(
            |(dealt, received, defender_hp)| {
                dealt >= f64::from(defender_hp) || (!threat.lethal_only && dealt > received)
            },
        )
    }

    /// `Game::theological_exchange_preview_with_defender_at` for the threat's
    /// rival and `ours` on `at`.
    fn threat_exchange_at(
        g: &Game,
        threat: &TheologicalThreat,
        ours: u32,
        at: Pos,
    ) -> Option<(f64, f64, i32)> {
        // A theological attack must enter its target (Game::theological_target_open).
        // Check city ownership here for both single and combined blows. The
        // rival's movement allowance today says nothing about its next turn.
        if let Some(city) = g.city_at(at) {
            if g.cities[&city].owner != g.units.get(&threat.rival)?.owner {
                return None;
            }
        }
        g.theological_exchange_preview_with_defender_at(threat.rival, ours, at)
    }

    fn theological_threat_reaches(
        game: &Game,
        ours: u32,
        position: Pos,
        threat: &TheologicalThreat,
    ) -> bool {
        threat
            .strike_from
            .iter()
            .any(|from| *from != position && game.wdist(*from, position) <= 1)
            && Self::rival_wins_the_exchange(game, threat, ours, position)
    }

    fn theological_tile_is_safe(
        game: &Game,
        ours: u32,
        position: Pos,
        threats: &[TheologicalThreat],
    ) -> bool {
        threats
            .iter()
            .all(|threat| !Self::theological_threat_reaches(game, ours, position, threat))
            && Self::every_blow_kills(game, ours, position, threats) == 0
    }

    /// `corps-comes-home-alive`: how many rivals can strike `ours` on `pos`
    /// this turn (within [`REACH_MARGIN`] of their modelled reach), when the
    /// two heaviest blows together would kill it. Zero with the gene off or
    /// when the unit survives them. 20 of 74 kills on our corps in four games
    /// of 2026-11-09/10 took two or three attacks in one turn, none of them
    /// lethal alone. One rival Apostle does not hold a full-health unit; two
    /// hold any.
    fn every_blow_kills(g: &Game, ours: u32, pos: Pos, threats: &[TheologicalThreat]) -> usize {
        if !threats.iter().any(|threat| threat.every_blow) {
            return 0;
        }
        let Some(unit) = g.units.get(&ours) else {
            return 0;
        };
        let mut blows: Vec<f64> = threats
            .iter()
            .filter(|threat| {
                threat
                    .strike_from
                    .iter()
                    .any(|from| *from != pos && g.wdist(*from, pos) <= 1 + threat.margin)
            })
            .filter_map(|threat| Self::threat_exchange_at(g, threat, ours, pos))
            .map(|(dealt, _, _)| dealt * BLOW_AT_THE_QUARTILE)
            .collect();
        blows.sort_by_shared(|a, b| b.total_cmp(a));
        let heaviest: f64 = blows.iter().take(BLOWS_IN_A_TURN).sum();
        if heaviest >= f64::from(unit.hp) {
            blows.len()
        } else {
            0
        }
    }

    /// How many threats can strike `ours` standing on `pos` and win.
    pub(super) fn theological_threats_reaching(
        g: &Game,
        ours: u32,
        pos: Pos,
        threats: &[TheologicalThreat],
    ) -> usize {
        let winning = threats
            .iter()
            .filter(|threat| Self::theological_threat_reaches(g, ours, pos, threat))
            .count();
        if winning > 0 {
            return winning;
        }
        Self::every_blow_kills(g, ours, pos, threats)
    }

    /// `spreader-steps-out-of-the-apostle`, the flee. `None` when the gene is
    /// off or no threat reaches the unit's tile outside a home recovery, so the caller goes on with
    /// its turn; `Some(false)` when nothing legal helps, which holds it. One
    /// step per call; the unit loop composes the rest of the turn.
    pub(super) fn religious_unit_evades_apostles(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        let threats = self.theological_threats(g, pid, uid);
        if threats.is_empty() {
            return None;
        }
        let current = g.units.get(&uid)?.pos;
        let current_reaching = Self::theological_threats_reaching(g, uid, current, &threats);
        if current_reaching == 0 {
            // In shelter the Apostle would otherwise hunt a rival it cannot
            // reach. If the last home majority has fallen, keep spending
            // charges to recover the city we are defending (Groningen, t133).
            let unit = &g.units[&uid];
            if unit.kind == "apostle"
                && unit.moves_left > 0.0
                && unit.charges > 0
                && unit.religion == g.players[pid].religion
                && g.city_at(current).is_some_and(|id| {
                    let city = &g.cities[&id];
                    unit.religion.as_deref().is_some_and(|faith| {
                        Self::city_needs_religious_support(g, pid, city, faith)
                            && g.city_religion(city).is_some()
                            && !g
                                .player_city_ids(pid)
                                .into_iter()
                                .any(|id| g.city_religion(&g.cities[&id]) == Some(faith))
                    })
                })
            {
                return Some(g.apply(pid, &Action::Spread { unit: uid }).is_ok());
            }
            return None;
        }
        let kind = g.units[&uid].kind.as_str().to_string();
        // `last-charge-joins-the-army`: a kept charge flees instead.
        // A kept last charge stays kept while the unit can still fight or
        // scout; wounded and in a rival's reach, it is spent like any other.
        let kept = self.keeps_its_last_charge(g, pid, uid)
            && g.units[&uid].hp > super::apostle_army::RETREAT_FLOOR;
        if self.last_charge_spends_here(g, pid, uid) && !kept {
            crate::think!(self.journal(), Faith, Detail,
                "{kind} {uid} spends its last charge before a rival Apostle reaches it";
                "spreader-steps-out-of-the-apostle: the charge removes the unit, so the \
                 fight and the 250 pressure a kill hands the winner never happen";
                current);
            return Some(g.apply(pid, &Action::Spread { unit: uid }).is_ok());
        }
        let home_distance = |position: Pos| {
            g.player_city_ids(pid)
                .into_iter()
                .map(|city| g.wdist(position, g.cities[&city].pos))
                .min()
                .unwrap_or(0)
        };
        let flight = g
            .nbrs(current)
            .into_iter()
            .filter(|position| g.can_move(uid, *position))
            .map(|position| {
                (
                    Self::theological_threats_reaching(g, uid, position, &threats),
                    home_distance(position),
                    position,
                )
            })
            .min();
        if let Some((0, _, position)) = flight {
            crate::think!(self.journal(), Faith, Detail,
                "{kind} {uid} steps out of a rival Apostle's reach";
                "spreader-steps-out-of-the-apostle: a rival of another faith would win the \
                 fight here, and a kill hands its faith 250 pressure across our cities";
                position);
            return Some(self.base.path_move(g, pid, uid, position));
        }
        // No safe neighbour: a safe tile this turn's movement still reaches,
        // one step along the route to the nearest. The next activation reads
        // the new tile, so the walk composes over the turn.
        let reachable_safe = g
            .reachable(uid)
            .into_iter()
            .filter(|position| Self::theological_tile_is_safe(g, uid, *position, &threats))
            .map(|position| {
                (
                    g.wdist(current, position),
                    home_distance(position),
                    position,
                )
            })
            .min();
        if let Some((_, _, goal)) = reachable_safe {
            if let Some(next) = g
                .route_step(uid, goal, 0)
                .filter(|next| g.can_move(uid, *next))
            {
                crate::think!(self.journal(), Faith, Detail,
                    "{kind} {uid} walks out of a rival Apostle's reach";
                    "spreader-steps-out-of-the-apostle: every neighbour is still reached, \
                     but this turn's movement reaches a tile none is";
                    goal);
                return Some(self.base.path_move(g, pid, uid, next));
            }
        }
        let can_spread = {
            let unit = &g.units[&uid];
            unit.charges > 0
                && unit.moves_left > 0.0
                && g.rules.units[unit.kind].religious_spread > 0.0
        };
        // A kept last charge is spent here too: with every tile in a rival's
        // reach the choice is the spread or the death, and a death hands the
        // rival faith 250 pressure around it.
        let useful = can_spread && self.spread_helps_here(g, pid, uid);
        if useful {
            crate::think!(self.journal(), Faith, Detail,
                "{kind} {uid} spreads before a rival Apostle reaches it";
                "spreader-steps-out-of-the-apostle: every neighbour is in a rival's reach, \
                 so the charge is spent while the unit still lives";
                current);
            return Some(g.apply(pid, &Action::Spread { unit: uid }).is_ok());
        }
        match flight {
            Some((reaching, _, position)) if reaching < current_reaching => {
                Some(self.base.path_move(g, pid, uid, position))
            }
            // `corps-comes-home-alive`: see `preacher_runs_for_home`.
            _ => Some(self.preacher_runs_for_home(g, pid, uid)),
        }
    }

    /// Whether a charge spent from here lands on a city our faith wants:
    /// one of ours that needs support, or a foreign one at peace that does
    /// not follow it yet.
    fn spread_helps_here(&self, g: &Game, pid: usize, uid: u32) -> bool {
        let unit = &g.units[&uid];
        let Some(religion) = unit
            .religion
            .clone()
            .or_else(|| g.players[pid].religion.clone())
        else {
            return false;
        };
        std::iter::once(unit.pos)
            .chain(g.nbrs(unit.pos))
            .filter_map(|position| g.city_at(position))
            .map(|city| &g.cities[&city])
            .any(|city| {
                Self::city_needs_religious_support(g, pid, city, &religion)
                    || (city.owner != pid
                        && self.religion_target_war_allowed(g, pid, city.owner, &religion)
                        && g.city_religion(city) != Some(religion.as_str()))
            })
    }

    /// A landing can be unsafe even when no rival Apostle is nearby.
    /// Try the same bounded search once, after every ordinary march failed.
    pub(super) fn embarked_spreader_detour(
        &self,
        g: &Game,
        uid: u32,
        target: Pos,
        ctx: &super::missionary_field::ReligiousMarchContext,
    ) -> Option<Pos> {
        if !self.spreader_steps_out_of_the_apostle
            || g.host_observed.is_empty()
            || ctx.field_threats.is_empty()
            || ctx.field_safe_legal_nbrs.tiles.is_empty()
            || !g.is_embarked(&g.units[&uid])
        {
            return None;
        }
        let pid = g.units[&uid].owner;
        self.native_spreader_detour(g, pid, uid, target, 1, |pos| {
            !Self::religious_tile_in_reach(g, pid, pos, &ctx.field_threats)
                && Self::theological_tile_is_safe(g, uid, pos, &ctx.apostle.threats)
        })
    }

    /// Find the first legal step to a spread position. Require current
    /// sight for that step. An embarked unit can plan the rest of a
    /// crossing over terrain previously revealed to its seat. Recheck
    /// the next step on every decision, outside the ordinary route cache.
    fn native_spreader_detour(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        target: Pos,
        stop_range: i32,
        safe: impl Fn(Pos) -> bool,
    ) -> Option<Pos> {
        let unit = g.units.get(&uid)?;
        let city = g.city_at(target)?;
        let owner = g.cities[&city].owner;
        let faith = g.players[pid].religion.as_deref()?;
        if stop_range != 1
            || pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || self.active_victory_target(g) != Some(VictoryTarget::Religion)
            || !g.victory_conditions.religious
            || unit.owner != pid
            || !matches!(unit.kind.as_str(), "apostle" | "missionary")
            || unit.charges <= 0
            || unit.moves_left <= 0.0
            || unit.religion.as_deref() != Some(faith)
            || owner == pid
            || !g.players[owner].alive
            || !g.players[owner].is_major()
            || g.same_team(pid, owner)
            || g.is_at_war(pid, owner)
            || g.city_religion(&g.cities[&city]) == Some(faith)
            || g.civ_follows_religion(owner, faith)
        {
            return None;
        }
        let start = unit.pos;
        let distance = g.wdist(start, target) - stop_range;
        if !(1..=SPREAD_DETOUR_MAX_STEPS).contains(&distance) {
            return None;
        }
        let budget = (distance + SPREAD_DETOUR_SLACK).min(SPREAD_DETOUR_MAX_STEPS);
        let embarked = g.is_embarked(unit);
        let passable = g.road_plan_passable(uid);
        let mut best = crate::fast_map::FastMap::default();
        let mut refused = crate::fast_map::FastSet::default();
        let mut frontier = BinaryHeap::from([Reverse((distance, 0, start, start))]);
        best.insert(start, 0);
        let mut visits = 0;
        while let Some(Reverse((_, steps, pos, first))) = frontier.pop() {
            if best[&pos] != steps {
                continue;
            }
            // Spread chooses the city on the unit or the first adjacent
            // city, not whichever destination the march intended.
            if steps > 0 && g.wdist(pos, target) <= stop_range {
                let reaches = g
                    .city_at(pos)
                    .or_else(|| g.nbrs(pos).into_iter().find_map(|tile| g.city_at(tile)));
                if reaches == Some(city) {
                    return Some(first);
                }
            }
            if visits == SPREAD_DETOUR_MAX_VISITS {
                break;
            }
            visits += 1;
            for next in g.nbrs(pos) {
                let left = (g.wdist(next, target) - stop_range).max(0);
                let cost = steps + 1;
                if cost + left > budget
                    || best.get(&next).is_some_and(|prior| *prior <= cost)
                    || refused.contains(&next)
                    || (pos == start && !g.can_move(uid, next))
                {
                    continue;
                }
                let known = g.host_observed.contains(&next)
                    || (embarked && pos != start && g.players[pid].explored.contains(&next));
                if !known || !passable(next) || !safe(next) {
                    refused.insert(next);
                    continue;
                }
                best.insert(next, cost);
                frontier.push(Reverse((
                    cost + left,
                    cost,
                    next,
                    if pos == start { next } else { first },
                )));
            }
        }
        None
    }
}

/// Per-unit theological threat context hoisted across the target loop of
/// `advanced_missionary_step` so multi-target religious searches compute
/// enemy Apostle and wartime condemner reaches once instead of once per city.
#[derive(Default)]
pub(super) struct ApostleMarchContext {
    threats: Vec<TheologicalThreat>,
    guard_charges: bool,
    soldiers: Vec<super::BarbarianCaptureThreat>,
    /// Legal first steps clear of the threats, including tunnel exits when
    /// guarding charges. Empty when inactive or every step is threatened.
    pub(super) safe_legal_nbrs: SafeSteps,
    pub(super) active: bool,
}

pub(super) enum ApostleMarchDecision {
    Move { next: Pos, detour: bool },
    Hold { target: Pos },
}

impl ApostleMarchDecision {
    pub(super) fn step(&self) -> Option<Pos> {
        match self {
            Self::Move { next, .. } => Some(*next),
            Self::Hold { .. } => None,
        }
    }
}

impl AdvancedAi {
    /// Series 5 game 11, turn 121. A full-health Apostle with five charges
    /// marched between two visible Debaters. Their blows of 48 and 52 killed
    /// it there. Keep pressing past one rival and never retreat on this read.
    fn guards_charges_on_march(&self, g: &Game, pid: usize, uid: u32) -> bool {
        self.spreader_steps_out_of_the_apostle
            && self.corps_comes_home_alive
            && self.plays_planning_rules()
            && pid == crate::game::MIRRORED_SEAT
            && !g.host_observed.is_empty()
            && self.religion_seat_presses_on(g, pid)
            && g.units.get(&uid).is_some_and(|unit| {
                unit.owner == pid
                    && unit.hp >= FIT_TO_STAND
                    && unit.charges > 1
                    && matches!(unit.kind.as_str(), "apostle" | "missionary")
                    && unit.religion == g.players[pid].religion
            })
    }

    /// Two separate blows from the same opponent's current positions. The
    /// promotions are observed here, so use the preview without a multiplier.
    fn lethal_debaters(&self, g: &Game, pid: usize, uid: u32, at: Pos) -> bool {
        let ours = &g.units[&uid];
        let mut blows = Vec::new();
        for pos in g.nbrs(at) {
            for &id in g.unit_ids_at(pos) {
                let other = &g.units[&id];
                if other.owner == pid
                    || other.kind != "apostle"
                    || other.hp <= 0
                    || other.religion.is_none()
                    || other.religion == ours.religion
                    || !g.host_observed.contains(&pos)
                    || !self.battlefront_unit_visible(g, pid, id)
                    || g.same_team(pid, other.owner)
                    || !other.promotions.contains(&crate::name!("debater"))
                    || g.city_at(at)
                        .is_some_and(|city| g.cities[&city].owner != other.owner)
                {
                    continue;
                }
                let Some((damage, _, hp)) =
                    g.theological_exchange_preview_with_defender_at(id, uid, at)
                else {
                    continue;
                };
                if blows.iter().any(|&(owner, first, dealt)| {
                    owner == other.owner && first != id && dealt + damage >= f64::from(hp)
                }) {
                    return true;
                }
                blows.push((other.owner, id, damage));
            }
        }
        false
    }

    pub(super) fn apostle_march_context(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
    ) -> ApostleMarchContext {
        let threats = self.theological_threats(g, pid, uid);
        let guard_charges = threats.is_empty() && self.guards_charges_on_march(g, pid, uid);
        let safe = |position| {
            Self::theological_tile_is_safe(g, uid, position, &threats)
                && !(guard_charges && self.lethal_debaters(g, pid, uid, position))
        };
        if threats.is_empty() && !guard_charges {
            return ApostleMarchContext::default();
        }
        let current = g.units[&uid].pos;
        // Canada's Apostle entered a tunnel. Check the exit where it would
        // land. Ignore steps the march already refuses, including a reversal
        // by a spreader that just left the pair.
        let adjacent = g.nbrs(current);
        let roads = guard_charges.then(|| g.first_steps(uid));
        let steps = roads.as_deref().unwrap_or(&adjacent);
        let can_step = |pos| {
            g.can_move(uid, pos)
                && (!guard_charges || self.base.path_step_allowed(g, uid, current, pos, false))
        };
        if steps
            .iter()
            .all(|&pos| safe(pos) || (guard_charges && !can_step(pos)))
        {
            return ApostleMarchContext {
                threats,
                ..Default::default()
            };
        }
        let soldiers = self.condemners_near(g, pid, uid);
        let safe_legal_nbrs = steps
            .iter()
            .copied()
            .filter(|&position| {
                can_step(position)
                    && safe(position)
                    && !Self::religious_tile_in_reach(g, pid, position, &soldiers)
            })
            .collect();
        ApostleMarchContext {
            threats,
            guard_charges,
            soldiers,
            safe_legal_nbrs: SafeSteps::new(safe_legal_nbrs),
            active: true,
        }
    }

    pub(super) fn pick_apostle_aware_step(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        target: Pos,
        stop_range: i32,
        ctx: &ApostleMarchContext,
    ) -> Option<Option<ApostleMarchDecision>> {
        if !ctx.active {
            return None;
        }
        let current = g.units[&uid].pos;
        let here = g.wdist(current, target);
        if here <= stop_range {
            return Some(None);
        }
        if !ctx.safe_legal_nbrs.tiles.is_empty() {
            if let Some(next) = (ctx.safe_legal_nbrs).toward(g, uid, target, stop_range) {
                return Some(Some(ApostleMarchDecision::Move {
                    next,
                    detour: false,
                }));
            }
            let safe = |position| {
                Self::theological_tile_is_safe(g, uid, position, &ctx.threats)
                    && !(ctx.guard_charges && self.lethal_debaters(g, pid, uid, position))
                    && !Self::religious_tile_in_reach(g, pid, position, &ctx.soldiers)
            };
            if let Some(next) = self.native_spreader_detour(g, pid, uid, target, stop_range, safe) {
                return Some(Some(ApostleMarchDecision::Move { next, detour: true }));
            }
        }
        Some(Some(ApostleMarchDecision::Hold { target }))
    }

    pub(super) fn apply_apostle_march_decision(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        decision: Option<ApostleMarchDecision>,
    ) -> bool {
        match decision {
            None => false,
            Some(ApostleMarchDecision::Move { next, detour }) => {
                if self.spreads_before_a_zone_ends_its_turn(g, pid, uid, next) {
                    return true;
                }
                let acted = self.base.path_move(g, pid, uid, next);
                if detour && acted {
                    crate::think!(self.journal(), Faith, Decision,
                        "A spreader takes a safe route around the rival Apostles";
                        "spreader-steps-out-of-the-apostle: a bounded route through observed tiles reaches a safe spread position for an unconverted major";
                        next);
                }
                acted
            }
            Some(ApostleMarchDecision::Hold { target }) => {
                let kind = g.units[&uid].kind.as_str().to_string();
                self.record_spreader_hold(g, uid);
                crate::think!(self.journal(), Faith, Detail,
                    "{kind} {uid} holds outside a rival Apostle's reach";
                    "spreader-steps-out-of-the-apostle: every step toward its target ends where \
                     a rival of another faith would win the fight";
                    target);
                false
            }
        }
    }
}

#[cfg(test)]
mod tests;
