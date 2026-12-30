//! `spare-charges-hold-the-majority`: each spreader of a Religion seat gets one
//! city to work on and keeps it, and the charges nobody needs elsewhere widen
//! the majorities already won.
//!
//! **Why (Hot Seat, Lv 4 Prince, 6 majors, `rhai5-ffa-20261225T042810Z`).** On
//! turn 160 our faith held the majority of the cities we could see in all five
//! rivals: Khmer 4 of 7, Maya 7 of 13, Mali 12 of 16, Gran Colombia 5 of 9 and
//! the Aztecs 6 of 10. The game went on, because Khmer had an eighth city we
//! had not seen. Thirteen of our spreaders stood within six tiles of Khmer's
//! cities with 46 charges, and three more charges on one city would have made
//! it five of eight. `religion-finishes-majorities` had just released them: a
//! converted rival "needs no foreign spread". By turn 164 the Aztecs were back
//! at 4 of 10, by 174 the Maya at 5 of 13 and Khmer at 2 of 8.
//!
//! The same game shows what the release does to the corps. Every spreader
//! ranks every city again each turn, so each majority won or lost turned the
//! whole corps round: from turn 162 to 174 it held 131 to 138 charges on 35 to
//! 38 units, more than twenty of them walked between two fronts without a
//! spread, and it spent 0.4 to 1.2 charges a turn.
//!
//! **What the gene does.** Once a turn, on the offensive, it hands out errands:
//! - first the cities a rival still owes, the nearest and cheapest that make
//!   its majority plus one. The spreaders that reach a city soonest take it
//!   until their charges cover it;
//! - then, for whoever is left, the other cities of the rivals already won, at
//!   peace, that [`WIDENING_CHARGES`] charges or fewer flip;
//! - a spreader keeps the city it had the turn before unless another one can
//!   be [`ERRAND_LEAD`] turns' walk sooner there.
//!
//! The errand goes to the head of the spreader's own target list; what comes
//! before that list (evasion, healing, the home guard, the seekers, the last
//! charges) and what follows it are unchanged. With `charge-spent-at-the-gate`
//! on, a spreader beside a won rival's city spends a charge there while the
//! corps holds more than [`SPARE_COVER`] times the charges still owed.
//!
//! **An earlier rule that did not pay.** `thin-majority-keeps-the-corps`
//! (#7369, removed in #8209) kept every thin majority on every spreader's list,
//! in competition with the rivals still to convert. Here those come first and
//! only the rest of the corps widens.
//!
//! Off: unchanged.

use super::religion_seat_counts_the_pressure::FlipRows;
use super::*;

/// The dearest city of a rival already won that a spare spreader is sent to.
const WIDENING_CHARGES: i32 = 5;

/// How many turns' walk sooner another spreader must be to take an errand.
const ERRAND_LEAD: i32 = 4;

/// The corps has charges to spare above this many times the charges owed, and
/// the owed charges count as [`FEWEST_OWED`] at least.
const SPARE_COVER: i32 = 2;
const FEWEST_OWED: i32 = 5;

/// EXPERIMENT: the share of a city's pressure under which its majority is thin.
pub(super) const FIRM_SHARE: f64 = 0.6;

/// An unpromoted Apostle's spread (`data/units.json`): its pressure and the
/// share of every other faith's it removes.
const SPREAD: (f64, f64) = (220.0, 0.25);

/// One turn's errands: the tile of the city each spreader works on, and
/// whether the corps has charges to spare.
///
/// The live board is rebuilt several times a turn and numbers its units and
/// cities afresh, so a city is kept by its tile and [`Self::remap`] carries
/// each errand to its spreader's new number.
#[derive(Clone, Debug, Default)]
pub(super) struct CorpsErrands {
    turn: u32,
    city_of: BTreeMap<u32, Pos>,
    spare: bool,
}

impl CorpsErrands {
    /// Follow the spreaders across a rebuilt board: `map` is each unit's old
    /// number to its new one. A spreader that is gone drops its errand.
    pub(super) fn remap(&mut self, map: &BTreeMap<u32, u32>) {
        self.city_of = std::mem::take(&mut self.city_of)
            .into_iter()
            .filter_map(|(uid, city)| map.get(&uid).map(|new| (*new, city)))
            .collect();
    }
}

/// A spreader that takes errands.
struct Walker {
    unit: u32,
    pos: Pos,
    pace: f64,
    charges: i32,
}

impl Walker {
    /// Turns to a tile beside `city`, on open ground.
    fn turns_to(&self, g: &Game, city: Pos) -> i32 {
        (f64::from((g.wdist(self.pos, city) - 1).max(0)) / self.pace).ceil() as i32
    }
}

impl AdvancedAi {
    fn hands_out_errands(&self, g: &Game, pid: usize, faith: &str) -> bool {
        let large_nobarb = self.large_no_barbarians_planning_game(g);
        let religion_lane = self.active_victory_target(g) == Some(VictoryTarget::Religion)
            || (large_nobarb && self.raced_target() == Some(VictoryTarget::Religion));
        (self.spare_charges_hold_the_majority || large_nobarb)
            && g.victory_conditions.religious
            && religion_lane
            && g.players[pid].religion.as_deref() == Some(faith)
    }

    /// The city `uid` works on this turn, or `None` when the gene is off, the
    /// corps has no errand for it or the city follows our faith by now.
    pub(super) fn corps_errand(&self, g: &Game, pid: usize, uid: u32, faith: &str) -> Option<Pos> {
        if !self.hands_out_errands(g, pid, faith) {
            return None;
        }
        self.refresh_corps_errands(g, pid, faith);
        let site = *self.corps_errands.borrow().city_of.get(&uid)?;
        let city = &g.cities[&g.city_at(site)?];
        (city.owner != pid && g.city_religion(city) != Some(faith)).then_some(city.pos)
    }

    /// Whether the corps holds charges that no rival still to convert needs.
    pub(super) fn corps_has_spare_charges(&self, g: &Game, pid: usize, faith: &str) -> bool {
        self.hands_out_errands(g, pid, faith) && {
            self.refresh_corps_errands(g, pid, faith);
            self.corps_errands.borrow().spare
        }
    }

    fn refresh_corps_errands(&self, g: &Game, pid: usize, faith: &str) {
        let before = {
            let errands = self.corps_errands.borrow();
            if errands.turn == g.turn {
                return;
            }
            errands.city_of.clone()
        };
        let next = self.hand_out_corps_errands(g, pid, faith, &before);
        *self.corps_errands.borrow_mut() = next;
    }

    fn hand_out_corps_errands(
        &self,
        g: &Game,
        pid: usize,
        faith: &str,
        before: &BTreeMap<u32, Pos>,
    ) -> CorpsErrands {
        let (mut supply, mut walkers) = (0, Vec::new());
        for uid in g.player_unit_ids(pid) {
            let unit = &g.units[&uid];
            if !matches!(unit.kind.as_str(), "apostle" | "missionary")
                || unit.charges <= 0
                || unit.religion.as_deref() != Some(faith)
            {
                continue;
            }
            supply += unit.charges;
            if unit.hp > apostle_army::RETREAT_FLOOR
                && !self.rival_seekers.borrow().contains_key(&uid)
                && !self.keeps_its_last_charge(g, pid, uid)
            {
                walkers.push(Walker {
                    unit: uid,
                    pos: unit.pos,
                    pace: g.unit_max_moves(uid).max(1.0),
                    charges: unit.charges,
                });
            }
        }
        let (mut owed, mut won) = (BTreeMap::new(), BTreeMap::new());
        let firm = self.base.x_set("rel_firm");
        let finish = self.base.x_set("rel_finish");
        let cheap = self.base.x_set("rel_cheap");
        let mut bias = BTreeMap::new();
        for rival in g.players.iter().filter(|rival| {
            rival.id != pid && rival.alive && rival.is_major() && !g.same_team(pid, rival.id)
        }) {
            let released = self.religion_campaign_releases_civ(g, rival.id, faith);
            if (released && g.is_at_war(pid, rival.id))
                || !self.religion_target_war_allowed(g, pid, rival.id, faith)
            {
                continue;
            }
            let mut open = Self::cities_open_to_the_corps(g, rival.id, faith, &walkers, firm);
            if released {
                won.extend(
                    open.into_iter()
                        .filter(|(_, needed, _)| *needed <= WIDENING_CHARGES)
                        .map(|(_, needed, cid)| (cid, needed)),
                );
            } else {
                let missing = Self::cities_short_of_a_majority(g, rival.id, faith);
                open.truncate(missing + self.x_spare_cities());
                for (_, needed, cid) in &open {
                    let late = if finish {
                        2 * missing as i32
                    } else if cheap {
                        2 * needed
                    } else {
                        0
                    };
                    bias.insert(*cid, late);
                }
                owed.extend(open.into_iter().map(|(_, needed, cid)| (cid, needed)));
            }
        }
        let asked: i32 = owed.values().sum();
        let mut city_of = BTreeMap::new();
        if self.base.x_set("rel_nowiden") {
            won.clear();
        }
        for call in [owed, won] {
            Self::answer_a_call(g, &walkers, call, before, &bias, &mut city_of);
        }
        CorpsErrands {
            turn: g.turn,
            city_of,
            spare: supply > SPARE_COVER * asked.max(FEWEST_OWED),
        }
    }

    /// The cities of `rival` we know that do not follow `faith`, cheapest and
    /// nearest first: `(charges plus the nearest walk, charges, city)`.
    fn cities_open_to_the_corps(
        g: &Game,
        rival: usize,
        faith: &str,
        walkers: &[Walker],
        firm: bool,
    ) -> Vec<(i32, i32, u32)> {
        let mut open: Vec<_> = g
            .cities
            .values()
            .filter(|city| city.owner == rival && g.city_religion(city) != Some(faith))
            .filter_map(|city| {
                let rows = FlipRows::read(g, city, faith)?;
                let mut needed = rows.charges(SPREAD.0, SPREAD.1).max(1) as i32;
                if firm && rows.share_after(SPREAD.0, SPREAD.1, needed as u32) < FIRM_SHARE {
                    needed += 1;
                }
                let near = walkers
                    .iter()
                    .map(|walker| walker.turns_to(g, city.pos))
                    .min()?;
                Some((needed + near, needed, city.id))
            })
            .collect();
        open.sort_unstable();
        open
    }

    /// How many more cities make `faith` the majority in `rival`, by the public
    /// count of its cities where the host gives one.
    pub(super) fn cities_short_of_a_majority(g: &Game, rival: usize, faith: &str) -> usize {
        let known = g.cities.values().filter(|city| city.owner == rival);
        let (mut count, mut held) = (0, 0);
        for city in known {
            count += 1;
            held += usize::from(g.city_religion(city) == Some(faith));
        }
        let count = g
            .observed_public_empire_stats
            .get(&rival)
            .and_then(|stats| stats.city_count)
            .map_or(count, |public| public.max(count));
        (count / 2 + 1).saturating_sub(held)
    }

    /// Give each city of `call` the free walkers that reach it soonest, until
    /// their charges cover what it asks.
    fn answer_a_call(
        g: &Game,
        walkers: &[Walker],
        mut call: BTreeMap<u32, i32>,
        before: &BTreeMap<u32, Pos>,
        bias: &BTreeMap<u32, i32>,
        city_of: &mut BTreeMap<u32, Pos>,
    ) {
        let mut pairs = Vec::new();
        for walker in walkers {
            if city_of.contains_key(&walker.unit) {
                continue;
            }
            for cid in call.keys() {
                let city = g.cities[cid].pos;
                let kept = before.get(&walker.unit) == Some(&city);
                pairs.push((
                    walker.turns_to(g, city) - if kept { ERRAND_LEAD } else { 0 }
                        + bias.get(cid).copied().unwrap_or(0),
                    g.wdist(walker.pos, city),
                    walker.unit,
                    *cid,
                    walker.charges,
                ));
            }
        }
        pairs.sort_unstable();
        for (_, _, unit, cid, charges) in pairs {
            let Some(left) = call.get_mut(&cid) else {
                continue;
            };
            if *left > 0 && !city_of.contains_key(&unit) {
                city_of.insert(unit, g.cities[&cid].pos);
                *left -= charges;
            }
        }
    }
}

#[cfg(test)]
mod tests;
