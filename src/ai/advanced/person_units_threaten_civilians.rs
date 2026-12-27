//! `person-units-threaten-civilians` (hotseat): the soldiers of a rival a
//! person plays threaten our civilians whatever the war state.
//!
//! **The finding (hotseat `hotseat-20261128T031456Z`, seat p1, Greece, the
//! religion seat, 2026-11-27).** The person (Sumeria) kept a Scout beside the
//! seat's capital from turn 9 at peace (`events.jsonl` lines 205-278: the
//! Scout on (60, 26), (61, 27), (61, 28)). On turn 10 the first Settler left
//! the capital ahead of its guard ("Settler marches while its guard catches
//! up | nothing visible can reach this tile", `why.log` turn 10), on turn 11
//! it stood on (60, 29) beside the Scout, and on the person's turn a surprise
//! war took it. Every reader that asks whether a civilian can be taken
//! skipped the Scout because we were not at war with its owner:
//! `settlement_tile_risk_with_support` (step and site risk),
//! `unstacked_settler_step_is_capturable`, the escort's threat gate in
//! `stacked_escort_pace`, and the clear-road test of
//! `settler-marches-alone-when-clear` (`road_is_clear`). Against a Firaxis
//! AI that is a fair reading: it declares with a warning and the war state
//! moves before its units do. A person declares and captures on one turn.
//!
//! **The gene.** Inert with the flag off. On, a unit of a rival the host
//! marks as played by a person ([`Game::observed_person_rivals`]: the mod
//! writes `rivals[].person` from `HotseatHumanSeats`, only on a hotseat
//! install) counts in those four readers as if we were at war with it, and
//! the risk prices it at capture reach (its moves) for a civilian's step
//! and for a site alike. A board where no rival carries the mark (every
//! unattended ladder board, every single-player game, a `--self-play`
//! table) reads exactly as before.
//!
//! **What the rule cost, and its two limits (owner's game
//! `p5-pericles-20261204T0221Z`, seat p2, Macedon, 2026-12-03).** The person
//! (Greece) explored past the seat's capital at peace. On turn 18 a Greek
//! Warrior on civ6 (20, 13) stood by the road of the seat's first Settler,
//! which walked with its Slinger on its tile toward a site worth 117.5 four
//! tiles off: "Settler detours around a visible threat", to a site worth
//! 45.9 the other way (`why.log` turn 18). It reached that site on turn 21
//! and on turn 22, standing on it with its moves and its Slinger, with a
//! Greek Scout and Warrior and a barbarian Warrior each three tiles off:
//! "Settler retreats from (20, 7) | its tile is threatened (risk 71)". The
//! seat held one city at turn 23 while the other CIVVIS seat held three.
//! Replayed from the seat's own `events.jsonl` (`civvis_orders --mirror
//! --turn 22`), the same line is printed. Of that 71, the barbarian is 15.
//!
//! The rule is about a civilian a person can take by declaring and walking
//! in. It says nothing true of these two:
//!
//! * **A guard on the tile.** A person's soldier at peace is left out of a
//!   civilian's risk while the civilian's bound guard shares its tile and
//!   outlasts, on an upper roll, every such soldier that reaches the tile
//!   ([`AdvancedAi::guard_outlasts_persons_at_peace`]). One Warrior does not
//!   break a healthy Slinger in a turn; a Warrior and a Scout together do,
//!   and then the rule reads as before.
//! * **Ground that takes a city.** A Settler the retreat rule would move,
//!   where the units we are at war with would not move it alone, founds
//!   where it stands instead ([`AdvancedAi::settler_founds_past_a_person`]):
//!   on its own site, or on ground worth [`FOUNDS_SHORT_SHARE`] of it and
//!   the Settler gate's floor. A city is not taken by walking in.

use super::*;

/// Short of its site a Settler founds past a person only on ground worth
/// this share of the site it was walking to.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn FOUNDS_SHORT_SHARE() -> f64 { crate::ai::knobs::f(722, 0.75) }

impl AdvancedAi {
    /// Whether a person plays `owner` and the gene reads its soldiers as able
    /// to take a civilian of ours at any war state. False with the gene off
    /// and on every board where no rival carries the host's `person` mark.
    pub(super) fn person_threatens_civilians(&self, g: &Game, pid: usize, owner: usize) -> bool {
        self.person_units_threaten_civilians
            && owner != pid
            && g.observed_person_rivals.contains(&owner)
    }

    /// Whether `owner`'s units threaten a civilian of ours: we are at war
    /// with `owner`, or a person plays it under the gene. With the gene off,
    /// exactly `is_at_war`.
    pub(super) fn civilian_threat_owner(&self, g: &Game, pid: usize, owner: usize) -> bool {
        g.is_at_war(pid, owner) || self.person_threatens_civilians(g, pid, owner)
    }

    /// A person's soldier at peace that the gene counts and that could strike
    /// `pos` next turn: visible, military, not air, within its moves and
    /// range.
    fn person_soldier_reaches(
        &self,
        g: &Game,
        pid: usize,
        unit: &crate::game::Unit,
        pos: Pos,
        visible: &TileBits,
    ) -> bool {
        if unit.owner == pid
            || g.is_at_war(pid, unit.owner)
            || !self.person_threatens_civilians(g, pid, unit.owner)
            || !g.sees(visible, unit.pos)
            || !g.unit_visible_to(unit.id, pid)
        {
            return false;
        }
        let spec = &g.rules.units[unit.kind];
        if spec.class != "military" || spec.domain.as_deref() == Some("air") {
            return false;
        }
        let range = if spec.has_ranged_attack() {
            g.unit_attack_range(unit.id)
        } else {
            1
        };
        g.wdist(unit.pos, pos) <= spec.moves.ceil() as i32 + range
    }

    /// Whether `mover`'s bound guard shares its tile now and would outlast,
    /// for a turn, every soldier of a person at peace that reaches `pos`:
    /// their summed upper-roll damage (1.2 times the expected, the bar
    /// `settler_founds_for_shelter` uses) stays under the guard's health. A
    /// stacked guard mirrors the Settler's step, so the guard is read where
    /// it stands and the soldiers against the tile the pair moves to. False
    /// with the gene off, with no person on the board and for a mover with no
    /// guard on its tile.
    pub(super) fn guard_outlasts_persons_at_peace(
        &self,
        g: &Game,
        pid: usize,
        mover: u32,
        pos: Pos,
        visible: &TileBits,
    ) -> bool {
        if !self.person_units_threaten_civilians || g.observed_person_rivals.is_empty() {
            return false;
        }
        let Some(mover_pos) = g.units.get(&mover).map(|unit| unit.pos) else {
            return false;
        };
        let water = g.map.get(pos).is_some_and(|tile| g.rules.is_water(tile));
        let guard = self
            .settler_guard_ids(mover)
            .into_iter()
            .flatten()
            .filter_map(|guard| g.units.get(&guard))
            .find(|guard| {
                let spec = &g.rules.units[guard.kind];
                guard.owner == pid
                    && guard.pos == mover_pos
                    && guard.hp >= STACKED_GUARD_MIN_HP()
                    && spec.class == "military"
                    && spec.domain.as_deref() != Some("air")
                    // The naval layer protects the water leg only.
                    && (spec.domain.as_deref() != Some("sea") || water)
            });
        let Some(guard) = guard else {
            return false;
        };
        let defense = crate::game::effective_strength(g.unit_strength(guard, false), guard.hp);
        let mut pressure = 0.0;
        for unit in g.units.values() {
            if !self.person_soldier_reaches(g, pid, unit, pos, visible) {
                continue;
            }
            let attack = crate::game::effective_strength(
                g.unit_strength(unit, false)
                    .max(g.unit_ranged_attack_strength(unit)),
                unit.hp,
            );
            pressure += (crate::ai::COMBAT_ROLL_MAX
                * crate::game::expected_damage(attack, defense))
            .min(100.0);
        }
        pressure < f64::from(guard.hp)
    }

    /// Whether a city founded by `uid` where it stands would outlast every
    /// soldier in reach that threatens a civilian, a person's at peace
    /// included, with a quarter of its health to spare: the shelter
    /// fallback's projection on a private board.
    fn city_outlasts_every_soldier_in_reach(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        here: Pos,
        visible: &TileBits,
    ) -> bool {
        let mut projected = g.clone();
        if projected
            .apply(pid, &Action::FoundCity { unit: uid })
            .is_err()
        {
            return false;
        }
        let Some(cid) = projected.city_at(here) else {
            return false;
        };
        let hp = f64::from(projected.cities[&cid].hp);
        let defense = projected.city_strength(cid);
        let mut pressure = 0.0;
        for unit in g.units.values() {
            let spec = &g.rules.units[unit.kind];
            if unit.owner == pid
                || !self.civilian_threat_owner(g, pid, unit.owner)
                || !g.sees(visible, unit.pos)
                || !g.unit_visible_to(unit.id, pid)
                || spec.class != "military"
                || spec.domain.as_deref() == Some("air")
                || g.wdist(here, unit.pos) > spec.moves.ceil() as i32 + spec.range.max(1)
            {
                continue;
            }
            let attack = g
                .unit_strength(unit, false)
                .max(g.unit_ranged_attack_strength(unit));
            pressure += (crate::ai::COMBAT_ROLL_MAX
                * crate::game::expected_damage(attack, defense))
            .min(100.0);
        }
        pressure < hp * super::settler_raiders::RAIDER_CITY_HP_MARGIN()
    }

    /// The Settler's answer to a person's soldiers at peace, ahead of the
    /// retreat rules: found where it stands. It acts only for an expansion
    /// Settler with its moves on ground the engine takes a city on, whose
    /// tile the retreat rule reads over `SETTLER_STEP_RISK_LIMIT` while the
    /// units we are at war with alone leave it within the limit (so a real
    /// enemy in reach still sends it away), and only on its own site, or on
    /// ground at the Settler gate's floor and worth [`FOUNDS_SHORT_SHARE`]
    /// of the site it was walking to. The Loyalty verdict, the unsupported
    /// frontier guard and the retired-site memory are the shelter fallback's,
    /// and the projected city has to outlast every soldier in reach. `false`
    /// with the gene off and on every board with no person.
    pub(super) fn settler_founds_past_a_person(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> bool {
        if !self.person_units_threaten_civilians
            || g.observed_person_rivals.is_empty()
            || g.player_city_ids(pid).is_empty()
            || !g
                .units
                .get(&uid)
                .is_some_and(|unit| unit.owner == pid && unit.moves_left > 0.0)
            || !g.can_found_city(uid)
        {
            return false;
        }
        let here = g.units[&uid].pos;
        let visible = self.battlefront_visibility(g, pid);
        let chased = self.settlement_retreat_risk(g, pid, uid, here, &visible);
        if chased <= SETTLER_STEP_RISK_LIMIT {
            return false;
        }
        let at_war = self.settlement_retreat_risk_at_war(g, pid, uid, here, &visible);
        if at_war > SETTLER_STEP_RISK_LIMIT {
            return false;
        }
        let target = self.settler_targets.get(&uid).copied();
        let worth = self.settle_value(g, pid, here);
        if target != Some(here) {
            let floor = Self::settler_site_gate_floor(g.player_city_ids(pid).len());
            if self.settlement_static_value_uncached(g, pid, here) < floor {
                return false;
            }
            if let Some(target) = target {
                let aimed = self.settle_value(g, pid, target);
                if aimed > 0.0 && worth < aimed * FOUNDS_SHORT_SHARE() {
                    return false;
                }
            }
        }
        if self.settler_site_is_dead(uid, here)
            || self.settle_site_loyalty_verdict(g, pid, here).is_some()
            || !self.city_outlasts_every_soldier_in_reach(g, pid, uid, here, &visible)
        {
            return false;
        }
        if g.apply(pid, &Action::FoundCity { unit: uid }).is_err() {
            return false;
        }
        self.settler_targets.remove(&uid);
        self.settler_relaxed_targets.remove(&uid);
        self.settler_stalls.remove(&uid);
        self.settler_blocked_turns.remove(&uid);
        self.settler_closest.remove(&uid);
        self.settler_retreats.remove(&uid);
        think!(self.journal(), Expansion, Decision,
               "Settler founds past a person's soldiers at {here:?}";
               "person-units-threaten-civilians: the site is worth {worth:.1}; the tile reads \
                risk {chased:.0}, {at_war:.0} of it from units we are at war with and the rest \
                from a person's soldiers at peace, who cannot take a city by walking in";
               here);
        true
    }
}

#[cfg(test)]
mod tests;
