//! `deterrence-stops-at-a-garrison`: on the Domination lane,
//! `near-rival-deterrence` against a neighbour that fields
//! [`DETERRENCE_OUT_OF_REACH`] times our power or more trains only a ranged
//! garrison, and only in a city with no ranged land unit of ours on or
//! beside it ([`GARRISON_REACH`]); and it holds a queue against the
//! economy's claims only for such a garrison.
//!
//! **Why (live Deity Gran Colombia, 4-player Pangaea, Online; the 17
//! Domination games of 2026-11-12 00:01Z-06:48Z, turns 40-120).** Of 168
//! land soldiers and guns ordered at peace, 89 were `near-rival-deterrence`
//! (29 trained by the claim, 60 more the units it held against
//! `campus-claims-the-free-slot`). 58 of the 191 deterrent decisions were
//! taken against a rival with twice our power or more, where one more unit
//! cannot reach parity.
//!
//! **Split out of `hopeless-army-yields-the-queue` (11-12, #5169), and not
//! armed.** Armed together on the live seat from 08:52Z to 09:58Z, the five
//! games that carried this cap read a median military power of 143 at t60
//! (126, 282, 143, 172, 123) against 269 over the eleven games before, and
//! three of the last seven were lost to a rival Religious victory at t76-90
//! with the defensive faith war held on its power floor ("a war at under
//! 70% of their power cannot stop it; 239 power against their 367"). Other
//! rules read the seat's total power (the faith war's floors, the
//! counter-war floor), and this cap lowers it, while military unit orders
//! t40-100 did not fall (20 and 17 against a mean 18.2).
//!
//! Off, or on any other lane, nothing changes. Grep the journal for
//! `deterrence-stops-at-a-garrison:`.

use super::*;
#[allow(unused_imports)]
use crate::chipcheck::{ChipCmp as _, PlatMath as _};

/// A land ranged unit that is not a siege gun: a city's garrison.
fn garrison_shooter(spec: &crate::rules::UnitSpec) -> bool {
    spec.class == "military"
        && !spec.siege
        && spec.has_ranged_attack()
        && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
}

impl AdvancedAi {
    /// The strongest ranged land unit (not a siege gun) `cid` can train: the
    /// garrison an out-of-reach deterrence still asks for.
    pub(super) fn garrison_shooter_for(g: &Game, pid: usize, cid: u32) -> Option<Name> {
        g.rules
            .units
            .iter()
            .filter(|(kind, spec)| {
                garrison_shooter(spec) && g.can_produce(pid, cid, &Item::Unit { unit: **kind })
            })
            .max_by(|a, b| {
                a.1.ranged_attack_strength()
                    .chip_cmp(&b.1.ranged_attack_strength())
                    .then(b.0.cmp(a.0))
            })
            .map(|(kind, _)| *kind)
    }
}
