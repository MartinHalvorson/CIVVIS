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
/// The shooters who must stand beside what they shoot.
const SHORT_SHOOTERS: [&str; 3] = ["slinger", "saka_horse_archer", "crouching_tiger"];

/// The shooters who reach as far as Civ VI says this one does (`Unit:GetRange`).
///
/// Anansi has a Range of 1 and stood here as a Field Cannon, who has 2: his rival
/// aimed him from two tiles away and Civ VI refused each of his shots.
fn shooters_at(range: Option<i32>) -> &'static [&'static str] {
    if range == Some(1) {
        &SHORT_SHOOTERS
    } else {
        &SHOOTERS
    }
}

/// The soldiers of a promotion class, from the first on, covering Heroes &
/// Legends as well as modded combat units across all military branches.
fn line_of(class: &str, range: Option<i32>) -> &'static [&'static str] {
    match class {
        "PROMOTION_CLASS_MELEE" => &FOOT,
        "PROMOTION_CLASS_RANGED" => shooters_at(range),
        "PROMOTION_CLASS_ANTI_CAVALRY" => &[
            "spearman",
            "pikeman",
            "pike_and_shot",
            "at_crew",
            "modern_at",
        ],
        "PROMOTION_CLASS_LIGHT_CAVALRY" => &["horseman", "courser", "cavalry", "helicopter"],
        "PROMOTION_CLASS_HEAVY_CAVALRY" => &[
            "heavy_chariot",
            "knight",
            "cuirassier",
            "tank",
            "modern_armor",
        ],
        "PROMOTION_CLASS_SIEGE" => &[
            "catapult",
            "trebuchet",
            "bombard",
            "artillery",
            "rocket_artillery",
        ],
        "PROMOTION_CLASS_RECON" => &["scout", "skirmisher", "ranger", "spec_ops"],
        "PROMOTION_CLASS_NAVAL_MELEE" => &["galley", "caravel", "ironclad", "destroyer"],
        "PROMOTION_CLASS_NAVAL_RANGED" => {
            &["quadrireme", "frigate", "battleship", "missile_cruiser"]
        }
        "PROMOTION_CLASS_NAVAL_RAIDER" => &["privateer", "submarine", "nuclear_submarine"],
        "PROMOTION_CLASS_AIR_FIGHTER" => &["biplane", "fighter", "jet_fighter"],
        "PROMOTION_CLASS_AIR_BOMBER" => &["bomber", "jet_bomber"],
        "PROMOTION_CLASS_RANGED_CAVALRY" => &["saka_horse_archer", "keshig"],
        _ => &[],
    }
}

/// The soldier of its own class nearest in strength to one that replaces nothing.
///
/// Such a unit used to stand on the board as the same soldier in every era
/// (`class_representative`): Beowulf, who fights with 34 in the Ancient Era and
/// with 86 in the Industrial one, as a Swordsman of 35 throughout. `None` when the
/// export says nothing of its strength, or of a class without a line here.
pub(super) fn of_class(
    rules: &Rules,
    class: &str,
    combat: f64,
    ranged: f64,
    range: Option<i32>,
) -> Option<&'static str> {
    nearest(rules, line_of(class, range), combat, ranged)
}

/// The soldier nearest in strength to one that neither its name, nor the unit it
/// replaces, nor its promotion class says anything of.
///
/// That is a zombie of Zombie Defense, which has no class at all, and a vampire
/// of Secret Societies, whose class is its own. Both left the board as
/// `untranslatable`, so a rival sent its settlers and builders through a horde it
/// was looking at. The export says how strong such a unit is, and a zombie grows
/// with every one that falls (`CivvisK.zombieGrowth` in the agent), so the one
/// that stands in for it changes with the game.
///
/// `None` for a unit that does not fight.
pub(super) fn by_strength(
    rules: &Rules,
    combat: f64,
    ranged: f64,
    range: Option<i32>,
) -> Option<&'static str> {
    let line: &[&'static str] = if ranged > 0.0 {
        shooters_at(range)
    } else {
        &FOOT
    };
    nearest(rules, line, combat, ranged)
}

/// The one of `line` whose strength is nearest: by its shot if it has one
/// (using ranged or bombard strength for siege/bomber classes, and falling back
/// to melee combat strength when no stand-in in the class shoots). Of two as
/// near, the stronger.
fn nearest(rules: &Rules, line: &[&'static str], combat: f64, ranged: f64) -> Option<&'static str> {
    let shoots = ranged > 0.0;
    let shot_of = |spec: &crate::rules::UnitSpec| spec.ranged_strength.max(spec.bombard_strength);
    let any_shoots = shoots
        && line
            .iter()
            .filter_map(|&name| rules.units.get(name))
            .any(|spec| shot_of(spec) > 0.0);
    let use_ranged = shoots && any_shoots;
    let strength = if use_ranged {
        ranged
    } else if combat > 0.0 {
        combat
    } else {
        ranged
    };
    if strength.is_nan() || strength <= 0.0 {
        return None;
    }
    line.iter()
        .filter_map(|&name| {
            let spec = rules.units.get(name)?;
            let own = if use_ranged {
                shot_of(spec)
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
