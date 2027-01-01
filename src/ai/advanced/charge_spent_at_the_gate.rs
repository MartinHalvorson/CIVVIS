//! `charge-spent-at-the-gate`: a Religion seat's spreader that stands beside
//! a rival city it still owes spends a charge there before it does anything
//! else.
//!
//! **Why (four filmed Hot Seat games, Lv 4 Prince, 6 majors, Small
//! Continents, Online, 2026-12-24/25).** The Religion seat ran out of turns,
//! not out of charges. From turn 100 it held 50 to 180 spread charges and
//! spent 0.9 to 1.6 a turn on average. At peace, beside a city that did not follow its
//! faith and whose owner it had not converted, with no rival Apostle within
//! four tiles, a spreader spent a charge on 25% to 41% of its turns and was
//! farther from every such city a turn later on 36% to 45%.
//!
//! Each of these rules moves a spreader before the target loop reads the city
//! it stands beside, and each did so in those games:
//! - `religion-seat-seeks-the-unseen-rival` sends it off to look for a city
//!   (rhai5-ffa-20261225T042810Z turn 117: an Apostle with five charges and
//!   all its Movement beside Timbuktu, five Citizens);
//! - `last-charge-joins-the-army` keeps up to eight Apostles and three
//!   Missionaries on their last charge as scouts and escorts;
//! - the retreat from a rival Apostle's reach, which a unit at full health
//!   survives;
//! - the target loop itself, which ranks every known city again each turn, so
//!   a dearer city farther off can outbid the one at hand.
//!
//! **What the gene does.** On the offensive, a Missionary or an Apostle of
//! the seat's own faith with Movement left spreads where it stands when all of
//! these hold:
//! - one rival major's city, and no other city, is in reach of the spread, it
//!   does not follow our faith, and its owner is not converted yet;
//! - at most [`GATE_CHARGES`] of this unit's charges flip it;
//! - the spreads already ordered this turn do not flip it (`planned_conversions`);
//! - a unit on its last charge flips the city with it, or belongs to a corps of
//!   [`CORPS_WITH_SPARE_CHARGES`] spreaders or more;
//! - an Apostle that may still evangelize a missing belief does that first.
//!
//! Under `spare-charges-hold-the-majority` a corps with charges to spare spends
//! one at the city of a rival already won as well, at peace.
//!
//! What still comes first: leaving a raider's reach, an Apostle's winning
//! fight, and the retreat of a wounded unit a rival Apostle reaches.
//!
//! Off: unchanged.

use super::*;

/// The dearest city, in this unit's own charges, a passing spreader opens.
const GATE_CHARGES: u32 = 5;

/// From this many spreaders the last charge of one of them is no longer worth
/// more as a scout or an escort than as a spread.
const CORPS_WITH_SPARE_CHARGES: usize = 6;

impl AdvancedAi {
    /// The city `uid` spends a charge on from where it stands, or `None` when
    /// the gene is off or a condition of the module's list fails.
    fn city_at_the_gate(&self, g: &Game, pid: usize, uid: u32) -> Option<u32> {
        if !(self.charge_spent_at_the_gate || self.large_no_barbarians_planning_game(g))
            || !g.victory_conditions.religious
            || self.active_victory_target(g) != Some(VictoryTarget::Religion)
        {
            return None;
        }
        let unit = g.units.get(&uid)?;
        if unit.owner != pid
            || !matches!(unit.kind.as_str(), "apostle" | "missionary")
            || unit.charges <= 0
            || unit.moves_left <= 0.0
        {
            return None;
        }
        let faith = unit.religion.as_deref()?;
        if g.players[pid].religion.as_deref() != Some(faith) {
            return None;
        }
        let cid = religion_seat_counts_the_pressure::spread_target(g, unit.pos)?;
        let city = &g.cities[&cid];
        let owner = &g.players[city.owner];
        let released = self.religion_campaign_releases_civ(g, city.owner, faith);
        if city.owner == pid
            || !owner.alive
            || !owner.is_major()
            || g.same_team(pid, city.owner)
            || g.city_religion(city) == Some(faith)
            || (released
                && (g.is_at_war(pid, city.owner)
                    || !self.corps_has_spare_charges(g, pid, faith)
                    || self.gate_spreader_owes_unconverted_errand(g, pid, uid, city, faith)))
        {
            return None;
        }
        if unit.kind == "apostle"
            && g.religion_belief_count(pid) < 4
            && self.apostle_may_evangelize(g, uid)
        {
            return None;
        }
        if unit.charges > 1 && unit.hp <= apostle_army::RETREAT_FLOOR {
            let threats = self.theological_threats(g, pid, uid);
            if Self::theological_threats_reaching(g, uid, unit.pos, &threats) > 0 {
                return None;
            }
        }
        let (spread, eviction) = Self::spreader_strength(g, uid);
        let needed = religion_seat_counts_the_pressure::FlipRows::read(g, city, faith)?
            .charges(spread, eviction);
        if needed > GATE_CHARGES
            || (unit.charges == 1
                && needed > 1
                && Self::own_faith_spreaders(g, pid, faith) < CORPS_WITH_SPARE_CHARGES)
        {
            return None;
        }
        (!self
            .planned_conversions(g, pid, faith, &BTreeMap::from([(cid, 0)]))
            .contains(&cid))
        .then_some(cid)
    }

    /// At endgame match point (one or two living major rivals still to
    /// convert, whether or not we have met them or are at war with them) on a
    /// large No-Barbarians planning board, a spreader whose active
    /// `spare-charges-hold-the-majority` errand targets a city of an
    /// unconverted rival keeps marching instead of burning a charge (and its
    /// remaining movement turn) at the gate of a buffered already-converted
    /// transit rival (`held >= total / 2 + 2`). Widening and unassigned surplus
    /// spreaders still spend spare charges at the gate as before.
    ///
    /// On 300 fresh maps of the Series 5 table it acted on 87, and CIVVIS won
    /// 141 against 137 without it (+7/-3, p = 0.34): no harm, not proven.
    fn gate_spreader_owes_unconverted_errand(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        city: &crate::game::City,
        faith: &str,
    ) -> bool {
        if !self.large_no_barbarians_planning_game(g) {
            return false;
        }
        let still_to_convert = g
            .players
            .iter()
            .filter(|rival| {
                rival.id != pid
                    && rival.alive
                    && rival.is_major()
                    && !g.same_team(pid, rival.id)
                    && !self.religion_campaign_releases_civ(g, rival.id, faith)
            })
            .count();
        if !(1..=2).contains(&still_to_convert) {
            return false;
        }
        let (mut known_count, mut held) = (0usize, 0usize);
        for owned in g.cities.values().filter(|owned| owned.owner == city.owner) {
            if g.players[pid].explored.contains(&owned.pos)
                || g.observed_city_religion_markers.contains(&owned.id)
            {
                known_count += 1;
                held += usize::from(g.city_religion(owned) == Some(faith));
            }
        }
        let total = g
            .observed_public_empire_stats
            .get(&city.owner)
            .and_then(|stats| stats.city_count)
            .map_or(known_count, |public| public.max(known_count));
        held >= total / 2 + 2
            && self
                .corps_errand(g, pid, uid, faith)
                .and_then(|pos| g.city_at(pos))
                .is_some_and(|errand_cid| {
                    !self.religion_campaign_releases_civ(g, g.cities[&errand_cid].owner, faith)
                })
    }

    /// Our Missionaries and Apostles of `faith` with a charge left.
    fn own_faith_spreaders(g: &Game, pid: usize, faith: &str) -> usize {
        g.player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                let unit = &g.units[uid];
                matches!(unit.kind.as_str(), "apostle" | "missionary")
                    && unit.charges > 0
                    && unit.religion.as_deref() == Some(faith)
            })
            .count()
    }

    /// Whether `uid` spent a charge on the owed city it stands beside.
    pub(super) fn spends_its_charge_at_the_gate(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        offensive: bool,
    ) -> bool {
        if !offensive {
            return false;
        }
        let Some(cid) = self.city_at_the_gate(g, pid, uid) else {
            return false;
        };
        let (kind, left) = (g.units[&uid].kind, g.units[&uid].charges);
        if g.apply(pid, &Action::Spread { unit: uid }).is_err() {
            return false;
        }
        think!(self.journal(), Faith, Decision,
            "{} {} spends a charge on {} where it stands", kind, uid, g.cities[&cid].name;
            "charge-spent-at-the-gate: we still owe this city, and the {} charge(s) in hand are worth more here than on another road", left);
        true
    }
}

#[cfg(test)]
mod tests;
