//! What `ai/advanced/fight_model` reads from the rules, said once.
//!
//! The model plays a fight forward thousands of times, so it cannot ask
//! `Game` per blow. Its callers ask here, once per snapshot, for the part of
//! each exchange that does not change as the fight moves. What does change
//! (where the units stand, flanks, support, fortification, wounds) the model
//! adds back the way the engine does.

use super::*;

/// One unit's walk over a board that does not change: [`Game::battle_step_cost`] tile by
/// tile, with what every step asks of the unit read once.
pub(crate) struct BattleWalk<'g> {
    game: &'g Game,
    unit: &'g Unit,
    class: TraversalClass,
    terms: StepTerms,
    tables: &'g movement::MovementTables,
}

/// A tile that a [`BattleWalk`] can go onto.
pub(crate) struct WalkedOnto<'g>(movement::StepPosition<'g>);

impl<'g> BattleWalk<'g> {
    /// The tile at `index` of the map's table, if the unit could stand there.
    pub(crate) fn onto(&self, index: usize) -> Option<WalkedOnto<'g>> {
        let tile = &self.game.map.tiles.values().as_slice()[index];
        (self.game)
            .class_can_enter_index(self.tables, self.class, index, tile)
            .then(|| WalkedOnto(self.game.step_on_tile(self.unit)(tile)))
    }

    /// The movement it pays to walk there from the tile at `from`, which is beside it: in
    /// whole numbers, of which `parts` are one move.
    pub(crate) fn price_in(&self, parts: u32, from: usize, to: &WalkedOnto<'_>) -> u32 {
        let from = &self.game.map.tiles.values().as_slice()[from];
        let from = self.game.step_on_tile(self.unit)(from);
        let price = self.game.price_step(self.unit, &self.terms, from, to.0);
        // Never below nothing, so this rounds as `f64::round` does.
        (price * f64::from(parts) + BELOW_HALF) as u32
    }
}

impl Game {
    /// `None` for a unit that is gone or goes by air.
    pub(crate) fn battle_walk(&self, uid: u32) -> Option<BattleWalk<'_>> {
        let unit = self.units.get(&uid)?;
        let tables = movement::movement_tables(&self.rules);
        Some(BattleWalk {
            game: self,
            unit,
            class: self.unit_traversal_for(unit, tables)?,
            terms: self.step_terms(unit),
            tables,
        })
    }

    /// `melee_exchange_strengths`' two bases, before flanks, support, ground,
    /// river, fortification and wounds.
    pub(crate) fn melee_pair_bases(&self, uid: u32, did: u32) -> Option<(f64, f64)> {
        let attacker = self.units.get(&uid)?;
        let defender = self.units.get(&did)?;
        let attack = self.unit_unembarked_strength(attacker)
            + self.matchup_bonus(uid, defender, true)
            + self.ground_strength(attacker, defender.pos)
            + self.vs_bonus(attacker, defender.owner);
        Some((
            attack,
            self.unit_strength(defender, true)
                - self.rules.parameters.fortification(defender.fortify_turns)
                + self.matchup_bonus(did, attacker, false)
                + self.ability_struck_in_melee(defender)
                + self.vs_bonus(defender, attacker.owner),
        ))
    }

    /// `ranged_strike_strengths`' two bases, before ground, fortification,
    /// wounds and the adjacent shot bonus at the simulated firing position.
    pub(crate) fn ranged_pair_bases(&self, uid: u32, did: u32) -> Option<(f64, f64)> {
        let shooter = self.units.get(&uid)?;
        let defender = self.units.get(&did)?;
        let spec = &self.rules.units[shooter.kind];
        let defender_is_sea = self.rules.units[defender.kind].domain.as_deref() == Some("sea");
        let mut att = self.unit_ranged_attack_strength(shooter)
            + self.matchup_bonus(uid, defender, true)
            + if shooter.promotions.is_empty() {
                0.0
            } else if defender_is_sea {
                self.promotion_effect(shooter, crate::name!("ranged_vs_units"))
                    + self.promotion_effect(shooter, crate::name!("ranged_vs_naval"))
                    + self.promotion_effect(shooter, crate::name!("siege_vs_naval"))
            } else {
                self.promotion_effect(shooter, crate::name!("ranged_vs_land"))
                    + self.promotion_effect(shooter, crate::name!("ranged_vs_units"))
                    + self.promotion_effect(shooter, crate::name!("siege_vs_land"))
            }
            + self.ground_strength(shooter, defender.pos)
            + self.vs_bonus(shooter, defender.owner);
        if (spec.bombard_strength > 0.0 && !defender_is_sea)
            || (spec.ranged_strength > 0.0
                && spec.domain.as_deref() != Some("sea")
                && defender_is_sea)
        {
            att -= 17.0;
        }
        let def = self.unit_strength(defender, true)
            - self.rules.parameters.fortification(defender.fortify_turns)
            + self.matchup_bonus(did, shooter, false)
            + self.shot_defense_bonus(defender, shooter)
            + self.vs_bonus(defender, shooter.owner);
        Some((att, def))
    }

    /// A unit's strength against a city: `(melee, ranged)` before its wounds.
    pub(crate) fn city_pair_bases(&self, uid: u32, cid: u32) -> Option<(f64, f64)> {
        let unit = self.units.get(&uid)?;
        let city = self.cities.get(&cid)?;
        let melee = self.melee_strength_against_district(unit, city.owner, city.pos);
        let ranged = self.unit_ranged_attack_strength(unit)
            + if unit.promotions.is_empty() {
                0.0
            } else {
                self.promotion_effect(unit, crate::name!("ranged_vs_district"))
            }
            + self.siege_trait_bonus(unit)
            + self.ground_strength(unit, city.pos)
            + self.vs_bonus(unit, city.owner)
            + self.matchup_bonus_against_player(unit.owner, city.owner)
            - self.ranged_district_penalty(unit);
        Some((melee, ranged))
    }

    /// The movement a unit pays to walk `from` → `to`, or `None` where its
    /// domain cannot go.
    /// Call with a known unit and source tile. This quotes the step before
    /// the exception that lets a fresh unit spend its full turn on one hex.
    pub fn battle_step_cost(&self, uid: u32, from: Pos, to: Pos) -> Option<f64> {
        (self.unit_can_traverse(uid, to) && self.map.get(to).is_some())
            .then(|| self.unit_step_cost(uid, from, to))
    }

    /// The same quote for every edge of one immutable forecast. A movement
    /// class has one representative throughout the walk. Embarkation, roads
    /// and rivers still depend on the two ends of each directed edge.
    pub(crate) fn battle_step_costs(&self, uid: u32) -> impl Fn(Pos, Pos) -> Option<f64> + '_ {
        let walker = self.unit_traversal(uid).map(|class| {
            let unit = &self.units[&uid];
            (class, unit, self.step_terms(unit))
        });
        move |from, to| {
            let (class, unit, terms) = walker.as_ref()?;
            self.class_can_enter(*class, to).then(|| {
                self.price_step(
                    unit,
                    terms,
                    self.step_position(unit, from),
                    self.step_position(unit, to),
                )
            })
        }
    }

    pub(crate) fn battle_crosses_river(&self, from: Pos, to: Pos) -> bool {
        self.crosses_river(from, to)
    }

    pub(crate) fn battle_flanks_unlocked(&self, owner: usize) -> bool {
        self.flanking_support_unlocked(owner)
    }

    pub(crate) fn battle_line_of_sight(&self, from: Pos, to: Pos) -> bool {
        self.has_line_of_sight(from, to, false)
    }

    pub(crate) fn battle_max_attacks(&self, uid: u32) -> i32 {
        self.unit_max_attacks(uid)
    }
}

#[cfg(test)]
mod tests;
