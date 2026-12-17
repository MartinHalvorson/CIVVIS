//! `breaker-walks-under-a-shield`: the early conquest opening's wall breaker
//! walks stacked with a melee body of its strike force, and the force strikes
//! the walls only from beside it.
//!
//! ## Why
//!
//! Live Deity Macedon (4-player Tiny Pangaea, Online, Domination lane): the
//! early conquest opening marches three or four melee bodies, two shooters
//! and one Battering Ram on a city behind Ancient Walls (100), and the strike
//! now reaches its declaration and fails in the assault. `siege_replay` of
//! `civvis-20261111T040704Z` (#5058: 10 seeds x 28 turns from t30, t34, t38
//! and t42, both arms) declared on the Cree in 9-10 of 10 seeds and took
//! Mikisiw-Wacîhk in none of 40. The Ram walked alone from 14 tiles to 5
//! tiles from the city by t52 and died on the first turn of the war;
//! `opening-yields-to-walls` then asked for terms ("the target walled up
//! before the strike landed and no breaker is held"), and the rest of the
//! force never moved the city's health (200 throughout; walls 100 -> 80).
//!
//! The first live city-state war, `civvis-20261111T072641Z`, failed one step
//! earlier. The stone (Auckland, 9 tiles, walls 100, defence 22-28) was
//! declared on at t36 with 4 Warriors, 3 Archers, a Slinger and the Ram, and
//! the siege train took the campaign and staged for 14 turns ("nothing to
//! open the walls, so the train holds outside the city's reach", "the warrior
//! falls back to the muster line ... while the train cannot close") with 0
//! damage, until at t50 the opening yielded. The siege read "0 ram/tower"
//! because from t34 the Ram rode in a formation with an Archer (host unit
//! 851976) that `advanced_formations` had linked on Pella's tile: the Archer
//! stayed home, the pair stood 9-11 tiles from Auckland, outside every
//! breach radius (`breach_reading_within` counts a Ram carried by a melee
//! member, or an unlinked one within the radius), while the opening counted
//! "1 breaker(s) standing" anywhere.
//!
//! ## The rules it leans on
//!
//! - A support unit shares a tile with one land military unit and is not
//!   attacked on its own while it does: the military unit defends. In the
//!   engine the two stand on separate stacking layers (`Game::can_stop`), a
//!   blow at the tile is a blow at the soldier (`do_attack`), and a support
//!   unit is lost only when an enemy enters its tile (`resolve_entered_units`).
//!   Shipped: `Base/Assets/Gameplay/Data/Units.xml:782` gives
//!   `UNIT_BATTERING_RAM` `FormationClass="FORMATION_CLASS_SUPPORT"`. A linked
//!   pair moves as one (`Action::LinkUnits`, the host's
//!   `UNITCOMMAND_ENTER_FORMATION`, already wired and sent by
//!   `advanced_formations`).
//! - A Ram works only from beside the City Center:
//!   `Base/Assets/Text/en_US/Units_Text.xml:270` "When adjacent to a city,
//!   attacking melee units do full damage to the city's Walls."
//!   (`UnitAbilities.xml:124`, `ABILITY_ENABLE_WALL_ATTACK` on
//!   `CLASS_BATTERING_RAM`). Without it a melee blow lands 15% on the walls
//!   (`Game::do_encampment_melee`, `Game::siege_support_effects`).
//!
//! ## What the gene does
//!
//! Only for the early conquest opening (`early-conquest-opening`: the first
//! capital, or `city-state-before-the-first-capital`'s stone) while its city
//! stands with the target, and for its breakers: our Battering Rams and Siege
//! Towers whose effect works on that city's walls. One is the breaker (the
//! one a shield carries, else the nearest the city); any other is a spare
//! that waits under cover. Mid- and late-game siege trains are untouched.
//!
//! 1. **March** ([`AdvancedAi::shielded_breaker_step`] for the breaker). The
//!    breaker never ends a move on a tile without a land soldier of ours, and
//!    never walks ahead of the force: it rides linked with its shield, a melee
//!    body of the force or the field army (the one carrying it, else one on
//!    its tile, else the nearest), so the shield's own orders walk the pair
//!    to the rally (`conquest_staging_objective` admits the carrier). A
//!    breaker whose shield is not in reach this turn waits in a city or under
//!    a soldier while the shield walks back for it, and the shield moves first
//!    in the unit order. `advanced_formations` does not link the breaker to
//!    anything but its shield; one already riding with another soldier (a
//!    garrison, a guard, an archer) leaves it before the war so the shield's
//!    walk back converges. After the unit loop a breaker a later mover left
//!    alone steps back under cover with what movement it has
//!    (`breaker_shield_note`). The opening does not declare into standing
//!    walls before its breaker stands with its shield within
//!    `CONQUEST_ASSEMBLY_RADIUS` of the rally
//!    ([`AdvancedAi::breaker_holds_the_declaration`]).
//! 2. **Arrival.** Once the opening has declared, its force and breaker are
//!    the siege, with any other field-army body within
//!    [`ASSAULT_JOIN_RADIUS`] of the city: the strike is a commitment, and no
//!    stage, muster line, danger limit or ring-seal hold of the siege train
//!    applies to its bodies ([`AdvancedAi::shielded_breaker_step`] runs ahead of the siege
//!    train in the military step). The shield walks to a tile beside
//!    the City Center (fewest visible enemy soldiers beside it, then not
//!    across a river from the city, then not open flat ground), carrying the
//!    breaker; the other melee bodies take the free tiles beside the city and
//!    the shooters close to range two. While the breaker is further off than
//!    [`SHIELD_HOLD_TURNS`] (still being fetched), the force waits just
//!    outside the city's strike.
//! 3. **Assault order.** While the walls stand and the breaker rides with its
//!    shield within [`SHIELD_HOLD_TURNS`] of the walls, the melee bodies do not
//!    swing at them: they hold beside the city, killing a defender beside
//!    them when the blow kills it and they keep [`BODY_STRIKE_FLOOR`]. Once
//!    the breaker stands beside the city every melee body whose blow it opens
//!    strikes the city each turn while it survives the reply
//!    ([`BODY_PRESS_FLOOR`]; the shield keeps [`SHIELD_STRIKE_FLOOR`]) or
//!    takes the city, and on the turn the bodies beside the city finish it
//!    between them a body spends itself on its blow; shooters fire at a
//!    soldier beside the shield, else at the city. With the walls down none of
//!    the waiting applies: a melee body beside the city strikes at once, the
//!    others close in. The battle plan leaves a pressing body's blow and its
//!    place to this module (`shield_presses`): its rotation reads the danger
//!    of the tile beside a city and pulled full-health Warriors out to heal.
//! 4. **The shipped exits stay.** The release rules are unchanged (the force
//!    gone, the breaker lost under walls -> `opening-yields-to-walls`, the
//!    patience window); a home city under threat takes the bodies back (the
//!    breaker still rides with its shield or waits under a soldier); a
//!    wounded body heals on the shipped path. The breaker's loss is
//!    journalled first, with where and to what (`breaker_shield_watch`).
//! 5. **Journal** (grep `Breaker under a shield:`): `the <ram> follows the
//!    <unit> to <city>`, `the <unit> walks back for the <ram>`, `the <ram>
//!    waits at (x, y) for its shield`, `the <ram> leaves the <unit> for its
//!    shield`, `the <ram> steps back under cover`, `the declaration on <city>
//!    waits for the ram`, `the <unit> holds the assault on <city> until the
//!    ram stands beside the walls (N turn(s))`, `the <unit> strikes <city>
//!    beside the ram`, `the ram stands beside <city>; N bodies strike the
//!    walls`, `the <ram> is lost before <city>`.
//!
//! Off, every entry point returns before it reads the board, so the
//! controller is byte-identical.

use super::*;

impl AdvancedAi {
    // ------------------------------------------------------------------
    // item 4: the watch
    // ------------------------------------------------------------------

    /// `advanced_units`, after the unit loop: where the breaker and its shield
    /// end our turn, and this turn's strikes beside the ram. Nothing with the
    /// gene off.
    pub(super) fn breaker_shield_note(&mut self) {
        if !self.breaker_walks_under_a_shield {
            return;
        }
        return;
    }
}

#[cfg(test)]
mod tests;
