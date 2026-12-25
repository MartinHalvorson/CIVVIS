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

impl Game {
    /// What `attacker` makes of `defeated` if it beats it, and the odds in
    /// percent: even between equals and 2.5 for each point of Combat Strength
    /// between them. A Corps or Army counts as one, a promotion does not.
    pub(super) fn prisoner_odds(&self, attacker: &Unit, defeated: &Unit) -> Option<(Name, f64)> {
        let kind = self.prisoner_kind(attacker, defeated)?;
        let struck = &self.rules.units[attacker.kind];
        let strength = if struck.ranged_strength > 0.0 {
            struck.ranged_strength
        } else {
            struck.strength
        } + self.unit_formation_bonus(attacker);
        let resisted = if self.unit_is_embarked_at(defeated, defeated.pos) {
            self.embarked_strength_of(defeated.owner)
        } else {
            self.rules.units[defeated.kind].strength
        } + self.unit_formation_bonus(defeated);
        Some((kind, (50.0 + (strength - resisted) * 2.5).clamp(0.0, 100.0)))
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
        if barbarian(attacker.owner) || barbarian(defeated.owner) || theirs.class != "military" {
            return None;
        }
        let possible = if either(eagle) {
            true
        } else if either(sea_dog) {
            ours.domain.as_deref() == Some("sea") && theirs.domain.as_deref() == Some("sea")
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
        (odds > 0.0 && self.rng.uniform(0.0, 100.0) < odds).then_some(kind)
    }

    /// Put the prisoner of `pid` where it was beaten, once that unit is gone. A
    /// fighting unit takes the tile and what stood there undefended, as any that
    /// enters it does. Otherwise it stands beside a tile that is still taken.
    pub(super) fn place_prisoner(&mut self, pid: usize, kind: Name, pos: Pos) {
        let left = self.unit_ids_at(pos);
        let undefended = left.iter().all(|uid| {
            let unit = &self.units[uid];
            self.rules.units[unit.kind].class != "military" && self.is_at_war(pid, unit.owner)
        });
        let takes_the_tile = kind != "builder" && undefended;
        let uid = if left.is_empty() || takes_the_tile {
            Some(self.spawn_unit(kind.as_str(), pid, pos))
        } else {
            self.place_new_unit(kind.as_str(), pid, pos)
        };
        let Some(uid) = uid else {
            return;
        };
        if takes_the_tile {
            self.resolve_entered_units(uid, pos);
        }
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
