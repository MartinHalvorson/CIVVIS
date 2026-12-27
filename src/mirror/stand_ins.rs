//! What stands on the board for a soldier the rules have no row for.

use crate::rules::Rules;

/// The foot soldiers and the shooters of the rules, from the first on.
const FOOT: [&str; 7] = [
    "warrior",
    "swordsman",
    "man_at_arms",
    "musketman",
    "line_infantry",
    "infantry",
    "mechanized_infantry",
];
const SHOOTERS: [&str; 5] = [
    "slinger",
    "archer",
    "crossbowman",
    "field_cannon",
    "machine_gun",
];

/// The soldier nearest in strength to one that neither its name, nor the unit it
/// replaces, nor its promotion class says anything of.
///
/// That is a zombie of Zombie Defense, which has no class at all, and a vampire
/// of Secret Societies, whose class is its own. Both left the board as
/// `untranslatable`, so a rival sent its settlers and builders through a horde it
/// was looking at. The export says how strong such a unit is, and a zombie grows
/// with every one that falls (`CivvisK.zombieGrowth` in the agent), so the one
/// that stands in for it changes with the game. Of two as near, the stronger.
///
/// `None` for a unit that does not fight.
pub(super) fn by_strength(rules: &Rules, combat: f64, ranged: f64) -> Option<&'static str> {
    let shoots = ranged > 0.0;
    let (line, strength): (&[&'static str], f64) = match shoots {
        true => (&SHOOTERS, ranged),
        false => (&FOOT, combat),
    };
    if strength.is_nan() || strength <= 0.0 {
        return None;
    }
    line.iter()
        .filter_map(|&name| {
            let spec = rules.units.get(name)?;
            let own = if shoots {
                spec.ranged_strength
            } else {
                spec.strength
            };
            Some((name, own))
        })
        .min_by(|(_, one), (_, other)| {
            let far = |own: f64| (own - strength).abs();
            far(*one).total_cmp(&far(*other)).then(other.total_cmp(one))
        })
        .map(|(name, _)| name)
}
