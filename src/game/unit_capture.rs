//! Units taken in battle instead of killed.
//!
//! Three rows of the shipped database (`ADJUST_UNIT_COMBAT_UNIT_CAPTURE`):
//!
//! - **Eagle Warrior**, `CAPTURE_COMBAT_UNITS_AS_WORKERS`: the beaten unit
//!   becomes a Builder;
//! - **Sea Dog**, `CAPTURE_PRIZE_SHIPS`: the beaten ship changes sides;
//! - **Genghis Khan**, `TRAIT_CAVALRY_CAPTURE_CAVALRY`: so does cavalry beaten
//!   by his light or heavy cavalry or by a Keshig.
//!
//! The first two name no side, and the host gives them to whoever strikes: an
//! Archer that shoots at an Eagle Warrior has the odds too, and a Horseman made a
//! Builder of one. `docs/FIDELITY.md`, "Units taken in battle", has the previews.

use super::*;

/// Hit points of a unit that changed sides. It cannot move that turn.
const PRISONER_HP: i32 = 25;

/// `COMBAT_BASE_CAPTURE_STRENGTH_DIFFERENCE`: this much more Combat Strength than
/// the beaten unit takes it for certain, this much less hardly ever.
const SURE_CAPTURE: i64 = 20;

/// The odds in percent for that much more Combat Strength: 2.5 a point from an even
/// 50, cut to whole numbers twice as the game does, so that 8 points are 69.
fn capture_chance(more: i64) -> i64 {
    let share = more * 256 / SURE_CAPTURE;
    50 + (share * 50).div_euclid(256).clamp(-50, 50)
}

impl Game {
    /// What `attacker` makes of `defeated` if it beats it, and the odds the game
    /// prints: by the best strength of the one, Bombard Strength too, and the Combat
    /// Strength of the other. A Corps or Army counts as one, a promotion does not.
    pub(super) fn prisoner_odds(&self, attacker: &Unit, defeated: &Unit) -> Option<(Name, i64)> {
        let kind = self.prisoner_kind(attacker, defeated)?;
        let struck = &self.rules.units[attacker.kind];
        let strength = struck
            .strength
            .max(struck.ranged_strength)
            .max(struck.bombard_strength)
            + self.unit_formation_bonus(attacker);
        let resisted = if self.unit_is_embarked_at(defeated, defeated.pos) {
            self.embarked_strength_of(defeated.owner)
        } else {
            self.rules.units[defeated.kind].strength
        } + self.unit_formation_bonus(defeated);
        Some((kind, capture_chance((strength - resisted) as i64)))
    }

    #[inline]
    fn prisoner_kind(&self, attacker: &Unit, defeated: &Unit) -> Option<Name> {
        let eagle = crate::name!("eagle_warrior");
        let sea_dog = crate::name!("sea_dog");
        let either = |kind: Name| attacker.kind == kind || defeated.kind == kind;
        let kind = if either(eagle) {
            crate::name!("builder")
        } else if either(sea_dog) || self.is_cavalry_of_genghis(attacker) {
            defeated.kind
        } else {
            return None;
        };
        // None of 241 logged blows of Eagle Warriors on barbarians had odds.
        let (ours, theirs) = (
            &self.rules.units[attacker.kind],
            &self.rules.units[defeated.kind],
        );
        // One on a Free City's Courser had, and those carry `is_barbarian` too.
        let barbarian = |pid: usize| {
            let player = &self.players[pid];
            player.is_barbarian && !player.is_free_city
        };
        // Barbarians themselves take whom they beat.
        if barbarian(defeated.owner) || theirs.class != "military" || ours.domain != theirs.domain {
            return None;
        }
        // One that escorts another takes only who could join the two, and nobody on
        // another tile could.
        if attacker.linked_to.is_some() {
            return None;
        }
        let possible = if either(eagle) || either(sea_dog) {
            true
        } else {
            matches!(
                theirs.promotion_class.as_str(),
                "light_cavalry" | "heavy_cavalry"
            ) || matches!(
                defeated.kind.as_str(),
                "keshig" | "saka_horse_archer" | "maryannu_chariot_archer"
            )
        };
        possible.then_some(kind)
    }

    /// Whether the beaten unit is taken, and what it becomes. Draws from the
    /// game's dice only where there are odds.
    pub(super) fn takes_prisoner(&mut self, attacker: &Unit, defeated: &Unit) -> Option<Name> {
        let (kind, odds) = self.prisoner_odds(attacker, defeated)?;
        // The roll is 0 to 99, and one equal to the odds will do.
        (self.rng.below(100) as i64 <= odds).then_some(kind)
    }

    /// Whether a prisoner of `pid`'s can stand on `pos`. On water a Builder has to
    /// know how to embark, and any other unit of the enemy's is in the way.
    fn holds_a_prisoner(&self, pid: usize, kind: Name, pos: Pos) -> bool {
        let enemies = |uid: &u32| self.is_at_war(pid, self.units[uid].owner);
        if self.unit_ids_at(pos).iter().any(enemies) {
            return false;
        }
        let afloat = self.rules.units[kind].domain.as_deref() != Some("sea")
            && self
                .map
                .get(pos)
                .is_some_and(|tile| self.rules.is_water(tile));
        if afloat {
            self.embarkation_from_research(pid, kind.as_str())
        } else {
            self.may_start_at(kind, pid, pos)
        }
    }

    /// Put the prisoner of `pid` where it was beaten, once that unit is gone. One
    /// that cannot stand there is lost.
    pub(super) fn place_prisoner(&mut self, pid: usize, kind: Name, pos: Pos) {
        if !self.holds_a_prisoner(pid, kind, pos) {
            return;
        }
        let uid = self.arming_no_city(pid, |game| game.spawn_unit(kind.as_str(), pid, pos));
        let Some(unit) = self.units.get_mut(&uid) else {
            return;
        };
        unit.moves_left = 0.0;
        unit.attacks_left = 0;
        if kind != "builder" {
            unit.hp = PRISONER_HP;
        }
    }
}

#[cfg(test)]
mod tests;
