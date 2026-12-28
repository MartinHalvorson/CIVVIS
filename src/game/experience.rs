//! Experience: what a unit earns, from fights and from exploring.
//!
//! Every rule here was measured over 342 live games, about 40,000 fights by
//! the seat we play (`docs/FIDELITY.md`, "Experience"). The shipped
//! `GlobalParameters` give the amounts; the logs give what they leave out:
//!
//! * an award rounds **up**, first the base and then again with the bonuses;
//! * the Strength compared is the one the attacker used, so a ranged unit's
//!   Ranged Strength, not its weaker melee Strength;
//! * both have what a Corps or an Army adds, and a unit afloat its era's;
//! * a kill doubles that part for the attacker only;
//! * bonuses do not touch the 2 for standing under a city's fire, nor what a
//!   scout earns by exploring;
//! * a unit never holds more than its next promotion needs, and what is over
//!   is lost.

use super::*;

/// `EXPERIENCE_MAX_LEVEL`: a unit has five promotions of its class's seven at
/// most, and goes on learning.
pub(super) const MAX_LEVEL: i32 = 6;
/// `EXPERIENCE_DISTRICT_VS_UNIT`: a unit that lives through a city's shot.
const DISTRICT_VS_UNIT: i64 = 2;
/// `EXPERIENCE_MAX_BARB_LEVEL`: from this level Barbarians and Free Cities teach
/// `EXPERIENCE_BARB_SOFT_CAP` (1).
const MAX_BARBARIAN_LEVEL: i32 = 2;
/// `EXPERIENCE_ACTIVATE_GOODY_HUT`, for the recon class.
const TRIBAL_VILLAGE: i64 = 5;
/// `EXPERIENCE_REVEAL_NATURAL_WONDER`, for the recon class.
const NATURAL_WONDER: i64 = 10;

/// What an upgrade adds to a unit's percentage bonus: nothing that shows, but
/// enough that an award which comes out whole still rounds up to the next
/// number. Live, an upgraded Archer earns 5 where a trained one earns 4, and
/// under Oligarchy 5 × 1.2 pays it 7 while 4 × 1.2 pays both 5. A second
/// upgrade adds nothing more.
pub(super) const UPGRADE_REMAINDER_PCT: f64 = 1e-4;

/// Round an award up, forgiving what floating point leaves behind.
fn round_up(award: f64) -> i64 {
    (award - 1e-9).ceil() as i64
}

impl Game {
    /// The fixed award for a unit's own attack on a city or Encampment of `foe`'s:
    /// 3, or 10 for taking it. A unit with a promotion learns 1 from the Free
    /// Cities, before its bonuses (library `ad5674`, `ad5740`).
    pub(super) fn award_initiated_combat_xp(&mut self, uid: u32, foe: usize, amount: f64) -> i64 {
        let Some(unit) = self.units.get(&uid) else {
            return 0;
        };
        let known = self.players[foe].is_free_city && unit.level >= MAX_BARBARIAN_LEVEL;
        let amount = if known { 1.0 } else { amount };
        let gained = round_up(amount * self.xp_multiplier(uid, true));
        self.gain_xp(uid, gained);
        gained
    }

    /// [`Self::award_initiated_combat_xp`] for a shot or an air strike at what
    /// `foe` has on `target`. Those are shared in Gilgamesh's war, and storming a
    /// city is not.
    pub(super) fn award_shot_at_district_xp(
        &mut self,
        uid: u32,
        foe: usize,
        target: Pos,
        amount: f64,
    ) {
        let gained = self.award_initiated_combat_xp(uid, foe, amount);
        self.share_combat_experience(uid, foe, target, gained);
    }

    /// The award for surviving a shot of a city or an Encampment of `foe`'s, which
    /// no bonus changes.
    pub(super) fn award_district_fire_xp(&mut self, uid: u32, foe: usize) {
        self.gain_xp(uid, DISTRICT_VS_UNIT);
        if let Some(ground) = self.units.get(&uid).map(|unit| unit.pos) {
            self.share_combat_experience(uid, foe, ground, DISTRICT_VS_UNIT);
        }
    }

    /// Unit against unit: the defender's Strength over the attacker's, or the
    /// other way round for the defender, plus the fixed parts.
    pub(super) fn award_unit_combat_xp(
        &mut self,
        uid: u32,
        opponent: &Unit,
        ranged: bool,
        attacking: bool,
        killed_opponent: bool,
    ) {
        let Some(unit) = self.units.get(&uid) else {
            return;
        };
        let foe = &self.players[opponent.owner];
        if (foe.is_barbarian || foe.is_free_city)
            && unit.level >= MAX_BARBARIAN_LEVEL
            && !self.learns_from_barbarians(unit.owner)
        {
            // Once a unit has its first promotion, combat with Barbarians and
            // Free Cities grants exactly 1 XP regardless of other modifiers.
            self.gain_xp(uid, 1);
            return;
        }
        let used = |attacker: &Unit| {
            let spec = &self.rules.units[attacker.kind];
            let shot = spec.ranged_strength.max(spec.bombard_strength);
            let strength = if ranged && shot > 0.0 {
                shot + self.unit_formation_bonus(attacker)
            } else {
                self.strength_as_built(attacker)
            };
            strength.max(1.0)
        };
        let relative = if attacking {
            let share = self.strength_as_built(opponent).max(1.0) / used(unit);
            share * if killed_opponent { 2.0 } else { 1.0 }
        } else {
            used(opponent) / self.strength_as_built(unit).max(1.0)
        };
        let fixed = if ranged { 1.0 } else { 2.0 } + if attacking { 1.0 } else { 0.0 };
        let base = round_up(relative + fixed) as f64;
        let gained = round_up(base * self.xp_multiplier(uid, attacking));
        let most = self.rules.parameters.experience_maximum_one_combat;
        let gained = gained.min(most);
        self.gain_xp(uid, gained);
        // The tile that was attacked.
        let ground = if attacking {
            opponent.pos
        } else {
            self.units[&uid].pos
        };
        self.share_combat_experience(uid, opponent.owner, ground, gained);
    }

    /// A scout walked into a tribal village. A computer player's learns nothing
    /// (`985aa8`); a seat that plays without the computer's bonuses stands for a person.
    pub(super) fn award_village_xp(&mut self, uid: u32) {
        if self.is_recon(uid) && self.ai_handicap_spec(self.units[&uid].owner).is_none() {
            self.gain_xp(uid, self.explorers_xp(uid, TRIBAL_VILLAGE));
        }
    }

    /// `base` for a find, times what the finder's experience is multiplied by, rounded
    /// down (`985eb4`, `bee4b0`): with Survey 10 for a village and 20 for a wonder.
    fn explorers_xp(&self, uid: u32, base: i64) -> i64 {
        let share = (self.xp_multiplier(uid, false) * 256.0 + 1e-6).floor() as i64;
        base * share / 256
    }

    /// `pid` has just seen a natural wonder for the first time, at `tile`.
    /// The recon unit that sees it learns from it.
    pub(super) fn award_natural_wonder_xp(&mut self, pid: usize, tile: Pos) {
        let mut scouts: Vec<(i32, u32)> = self
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| self.is_recon(*uid))
            .map(|uid| (self.wdist(self.units[&uid].pos, tile), uid))
            .collect();
        scouts.sort_unstable();
        let finder = scouts
            .into_iter()
            .map(|(_, uid)| uid)
            .find(|uid| self.unit_visible_tiles(*uid).contains(&tile));
        if let Some(uid) = finder {
            self.gain_xp(uid, self.explorers_xp(uid, NATURAL_WONDER));
        }
    }

    fn is_recon(&self, uid: u32) -> bool {
        self.units
            .get(&uid)
            .is_some_and(|unit| self.rules.units[unit.kind].promotion_class == "recon")
    }

    /// Apply a unit's experience bonuses, then round up as Civ VI does.
    #[cfg(test)]
    pub(super) fn modified_xp(&self, uid: u32, amt: f64) -> i64 {
        round_up(amt * self.xp_multiplier(uid, false))
    }

    /// What a unit's awards are multiplied by: 1 and the sum of its bonuses, the
    /// +100% of Kabul's Suzerain on a fight the unit starts among them (library
    /// `b8ccfc`).
    fn xp_multiplier(&self, uid: u32, attacking: bool) -> f64 {
        let (owner, kind, trained_bonus) = match self.units.get(&uid) {
            Some(u) => (u.owner, u.kind, u.xp_bonus_pct),
            None => return 0.0,
        };
        let spec = &self.rules.units[kind];
        let mut multiplier = 1.0 + self.handicap_xp_pct(owner) / 100.0;
        multiplier += self.government_sum(owner, |effects| effects.unit_xp_pct) / 100.0;
        if spec.promotion_class == "recon" {
            multiplier += self.policy_effect(owner, crate::name!("recon_xp_pct")) / 100.0;
        }
        multiplier += self.policy_effect(owner, crate::name!("unit_xp_pct")) / 100.0;
        multiplier += trained_bonus / 100.0;
        multiplier += self.caesar_experience(owner, kind);
        if (spec.promotion_class == "ranged"
            || (self.base_ruleset.uses_bbg() && spec.promotion_class == "naval_ranged"))
            && self.has_ability(owner, "ta_seti")
        {
            multiplier += 0.5;
        }
        multiplier += self.civ_effect(owner, crate::name!("unit_xp_pct")) / 100.0;
        // `IMPI_FASTER_COMBAT_XP`, `MUSTANG_MORE_EXPERIENCE`.
        multiplier += spec
            .effects
            .get_name(crate::name!("unit_xp_pct"))
            .unwrap_or(0.0)
            / 100.0;
        // `COMMEMORATION_AERONAUTICAL_GA_AIR`.
        if spec.domain.as_deref() == Some("air")
            && !self.players[owner].dedications.is_empty()
            && self.dedication_active(owner, "sky_and_stars")
        {
            multiplier += 1.0;
        }
        if attacking && self.grants_city_state_unique_bonus(owner, "Kabul") {
            multiplier += 1.0;
        }
        multiplier
    }

    /// Give a unit experience as it stands. It pauses while a promotion waits
    /// to be chosen, and stops where the next promotion is earned: all 5,159
    /// live awards that reached that point stopped exactly on it.
    ///
    /// A Rock Band learns nothing this way: its levels come from its concerts,
    /// and a village would have it choose a promotion without one.
    pub(super) fn gain_xp(&mut self, uid: u32, gained: i64) {
        let Some(unit) = self.units.get(&uid) else {
            return;
        };
        let spec = &self.rules.units[unit.kind];
        if !spec.earns_xp || spec.promotion_class == "rock_band" || self.promotion_pending(uid) {
            return;
        }
        let full = Self::promotion_threshold(unit.level).max(unit.xp);
        let xp = (unit.xp + gained).min(full);
        self.units.get_mut(&uid).unwrap().xp = xp;
    }
}

#[cfg(test)]
mod tests;
