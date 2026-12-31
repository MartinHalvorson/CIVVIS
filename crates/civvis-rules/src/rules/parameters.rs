//! The constants of the game a rules mod may change: rows of the shipped
//! `GlobalParameters`, each under its own name, the `Happinesses` table, the
//! World Congress's resolutions, and the frequencies of the two random events
//! `data/disasters.json` does not hold.
//!
//! Most of `GlobalParameters` is still a constant beside the code that reads
//! it, and `tools/civ6_fidelity.py` holds those to the game's own. A row moves
//! here when a ruleset CIVVIS plays needs another value: these are the ones
//! Better Balanced Game, the league's rules mod, changes.

use super::*;

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Parameters {
    /// Amenities every city has for nothing.
    pub city_amenities_for_free: f64,
    /// The lowest blow between equals. See [`Self::blow_low`].
    pub combat_base_damage: u32,
    /// Points of wall one point of Production mends, at every game speed.
    #[serde(default = "newest::<10>")]
    pub combat_heal_city_outer_defenses: f64,
    /// How many whole numbers from there up are as likely; 0 is no die at all.
    pub combat_max_extra_damage: u32,
    /// Era Score that ends an era in a Normal Age, before every shift.
    pub dark_age_score_base_threshold: u32,
    /// Turns a peace treaty holds, at Standard speed.
    pub diplomacy_peace_min_turns: u32,
    /// Whether the world answers an attack with an Emergency: since Rise and Fall.
    #[serde(default = "yes")]
    pub emergencies: bool,
    pub experience_maximum_one_combat: i64,
    /// The most Diplomatic Favor a turn that Grievances cost, below zero.
    pub favor_grievances_minimum: f64,
    /// Diplomatic Favor a turn for each other civilization's capital held.
    pub favor_per_owned_original_capital: f64,
    pub fortify_bonus_per_turn: f64,
    pub fortify_turn_max: i32,
    /// Turns before newly created art can move.
    #[serde(default = "art_lock")]
    pub great_work_art_lock_time: u32,
    /// A complete set of uniform per-kind values replaces artist-specific prints.
    #[serde(default)]
    pub great_work_rates: Option<GreatWorkRates>,
    #[serde(default = "newest::<10>")]
    pub moon_landing_culture_multiplier: f64,
    #[serde(default = "newest::<2>")]
    pub tourism_base_from_wonder: f64,
    /// The writing rate in rulesets with individual creator bonuses.
    #[serde(default = "newest::<2>")]
    pub great_work_of_writing: f64,
    /// Best first. In the file, by name.
    #[serde(deserialize_with = "bands")]
    pub happiness: Vec<HappinessBand>,
    /// Whether a city can turn away from its owner: since Rise and Fall.
    #[serde(default = "yes")]
    pub loyalty: bool,
    /// Loyalty of a city taken back by the player it was last taken from.
    pub loyalty_after_transferred_by_combat_owner_before_occupation: f64,
    /// `RandomEvent_Frequencies` of the meteor shower, by disaster setting.
    pub meteor_showers_per_game: [u32; 5],
    /// The same rows of the three nuclear accidents, which are alike.
    pub reactor_accidents_per_game: [f64; 5],
    pub religion_spread_trade_route_pressure_for_destination: f64,
    pub religion_spread_trade_route_pressure_for_origin: f64,
    /// Pressure a religion loses around a unit of its own that is condemned.
    pub religion_spread_unit_capture: f64,
    /// The native base game overrides this to 70. Keep the implicit 50 for
    /// shipped Gathering Storm tables and their existing rules fingerprint.
    #[serde(default = "newest::<50>")]
    pub science_percentage_yield_per_pop: f64,
    /// Before Gathering Storm a strategic resource was no stock that fills and
    /// is spent: a unit asks for one or two connected sources and uses none up.
    #[serde(default)]
    pub strategic_resources_are_sources: bool,
    /// Percent on a technology from an era the world has not reached.
    pub tech_cost_percent_change_after_game_era: f64,
    /// Tourism that makes one visitor, for every civilization of the start.
    #[serde(default = "newest::<200>")]
    pub tourism_tourism_to_move_citizen: f64,
    /// The most a paved way adds to a Trade Route's Gold, as a share.
    pub trade_route_transportation_efficiency_max_ratio: f64,
    /// Whether a Trade Route runs longer in later eras: since Gathering Storm.
    #[serde(default = "yes")]
    pub trade_routes_lengthen_by_era: bool,
    /// Percent of the Production between two units that an upgrade is charged for.
    #[serde(default = "newest::<100>")]
    pub upgrade_net_production_percent_cost: f64,
    /// By the id `src/game/congress.rs` proposes them under.
    pub world_congress: SpecMap<Resolution>,
}

fn art_lock() -> u32 {
    10
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct GreatWorkRate {
    #[serde(default)]
    pub culture: f64,
    #[serde(default)]
    pub faith: f64,
    pub tourism: f64,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct GreatWorkRates {
    pub writing: GreatWorkRate,
    pub art: GreatWorkRate,
    pub artifact: GreatWorkRate,
    pub music: GreatWorkRate,
    pub relic: GreatWorkRate,
    pub repeated_artist: GreatWorkRate,
}

impl Parameters {
    /// The shipped constants, ignoring any installed mod, read once: what a
    /// screen holds the rules in play against. [`Rules::shipped`] builds the
    /// whole ruleset for them.
    pub fn shipped() -> &'static Parameters {
        static SHIPPED: OnceLock<Parameters> = OnceLock::new();
        SHIPPED.get_or_init(|| {
            let (_, text) = DATA_FILES
                .iter()
                .find(|(name, _)| *name == "parameters")
                .expect("the shipped ruleset has its constants");
            // By way of a value, as the ruleset reads them: straight from the
            // text is a second reader of every type here in the engine a page
            // downloads.
            serde_json::from_str(text)
                .and_then(serde_json::from_value::<Parameters>)
                .expect("the shipped constants are well formed")
        })
    }

    /// Printed values before theming, player modifiers and slot restrictions.
    #[inline]
    pub fn great_work(&self, kind: &str) -> GreatWorkRate {
        if let Some(rates) = &self.great_work_rates {
            match kind {
                "writing" => return rates.writing,
                "art" | "religious_art" => return rates.art,
                "artifact" => return rates.artifact,
                "music" | "any" => return rates.music,
                "relic" => return rates.relic,
                _ => {}
            }
        }
        let (culture, faith, tourism) = match kind {
            "writing" => (self.great_work_of_writing, 0.0, self.great_work_of_writing),
            "art" | "religious_art" => (3.0, 0.0, 2.0),
            "artifact" => (3.0, 0.0, 3.0),
            "music" | "any" => (4.0, 0.0, 4.0),
            "relic" => (0.0, 4.0, 8.0),
            _ => (0.0, 0.0, 0.0),
        };
        GreatWorkRate {
            culture,
            faith,
            tourism,
        }
    }
}

/// Gathering Storm's value of a row only an older rule set has otherwise. It
/// is not in our file, so that the fingerprint of these rules stays.
fn newest<const VALUE: u32>() -> f64 {
    f64::from(VALUE)
}

fn yes() -> bool {
    true
}

impl RuleSheet {
    /// Whether the World Congress meets. A rule set where nothing is put to
    /// the vote has no Diplomatic Favor and no Diplomatic victory either.
    pub fn congress_meets(&self) -> bool {
        !self.parameters.world_congress.is_empty()
    }

    /// Whether an era ends in an age: there is something to dedicate one to.
    pub fn has_ages(&self) -> bool {
        !self.dedications.is_empty()
    }
}

/// One row of `Happinesses` and `Happinesses_XP1`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct HappinessBand {
    #[serde(skip, default = "unnamed")]
    pub name: Name,
    /// The fewest Amenities over the need; the worst band has no floor.
    #[serde(default)]
    pub from: Option<i64>,
    /// Percent on the growth of a city.
    pub growth: f64,
    /// Percent on every yield but Food.
    pub yields: f64,
    /// Loyalty a turn.
    pub loyalty: f64,
}

impl HappinessBand {
    pub fn growth_multiplier(&self) -> f64 {
        (100.0 + self.growth) / 100.0
    }

    pub fn yield_multiplier(&self) -> f64 {
        (100.0 + self.yields) / 100.0
    }
}

/// The table keys a band by its name, which [`bands`] writes in.
fn unnamed() -> Name {
    crate::name!("")
}

fn bands<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Vec<HappinessBand>, D::Error> {
    use serde::de::Error;
    let mut bands: Vec<HappinessBand> = BTreeMap::<Name, HappinessBand>::deserialize(from)?
        .into_iter()
        .map(|(name, band)| HappinessBand { name, ..band })
        .collect();
    bands.sort_by_key_shared(|band| std::cmp::Reverse(band.from));
    match bands.last() {
        Some(worst) if worst.from.is_none() => {}
        _ => return Err(D::Error::custom("happiness needs a band without a floor")),
    }
    if let Some(pair) = bands.windows(2).find(|pair| pair[0].from == pair[1].from) {
        return Err(D::Error::custom(format!(
            "happiness bands {} and {} begin at the same Amenities",
            pair[0].name, pair[1].name
        )));
    }
    Ok(bands)
}

impl Parameters {
    /// The lowest blow a die gives between equals.
    #[inline]
    pub fn blow_low(&self) -> f64 {
        f64::from(self.combat_base_damage)
    }

    /// How many faces the die has.
    #[inline]
    pub fn blow_faces(&self) -> u32 {
        self.combat_max_extra_damage.max(1)
    }

    #[inline]
    pub fn blow_high(&self) -> f64 {
        self.blow_low() + f64::from(self.blow_faces() - 1)
    }

    #[inline]
    pub fn blow_mean(&self) -> f64 {
        (self.blow_low() + self.blow_high()) / 2.0
    }

    /// The band of a city with this many Amenities over its need.
    #[inline]
    pub fn happiness_at(&self, surplus: i64) -> &HappinessBand {
        self.happiness
            .iter()
            .find(|band| band.from.is_none_or(|from| surplus >= from))
            .expect("the worst band has no floor")
    }

    /// Combat Strength of a unit that has stood fortified for this long.
    #[inline]
    pub fn fortification(&self, turns: i32) -> f64 {
        self.fortify_bonus_per_turn * f64::from(turns.clamp(0, self.fortify_turn_max))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_constants_read_alone_are_the_shipped_rulesets() {
        assert_eq!(*Parameters::shipped(), Rules::shipped().parameters);
    }

    #[test]
    fn the_stock_game_rolls_twenty_four_to_thirty_five() {
        let stock = &Rules::shipped().parameters;
        assert_eq!((stock.blow_low(), stock.blow_high()), (24.0, 35.0));
        assert_eq!((stock.blow_faces(), stock.blow_mean()), (12, 29.5));
        let level = Parameters {
            combat_base_damage: 30,
            combat_max_extra_damage: 0,
            ..stock.clone()
        };
        assert_eq!((level.blow_low(), level.blow_high()), (30.0, 30.0));
        assert_eq!((level.blow_faces(), level.blow_mean()), (1, 30.0));
    }

    #[test]
    fn every_surplus_has_a_band() {
        let stock = &Rules::shipped().parameters;
        let name = |surplus| stock.happiness_at(surplus).name.as_str();
        assert_eq!(
            [
                i64::MIN,
                -7,
                -6,
                -5,
                -4,
                -3,
                -2,
                -1,
                0,
                2,
                3,
                4,
                5,
                i64::MAX
            ]
            .map(name),
            [
                "revolt",
                "revolt",
                "unrest",
                "unrest",
                "unhappy",
                "unhappy",
                "displeased",
                "displeased",
                "content",
                "content",
                "happy",
                "happy",
                "ecstatic",
                "ecstatic",
            ]
        );
        assert_eq!(stock.happiness_at(5).yield_multiplier(), 1.20);
        assert_eq!(stock.happiness_at(-1).growth_multiplier(), 0.85);
        assert_eq!(stock.happiness_at(-9).yield_multiplier(), 0.60);
    }

    #[test]
    fn a_table_with_a_hole_or_a_tie_is_refused() {
        let read = |text: &str| {
            let mut value: serde_json::Value =
                serde_json::from_str(include_str!("../../../../data/parameters.json")).unwrap();
            value["happiness"] = serde_json::from_str(text).unwrap();
            serde_json::from_value::<Parameters>(value).map_err(|error| error.to_string())
        };
        let band = r#""growth": 0, "yields": 0, "loyalty": 0"#;
        assert!(read(&format!(r#"{{"content": {{"from": 0, {band}}}}}"#))
            .unwrap_err()
            .contains("without a floor"));
        assert!(read(&format!(
            r#"{{"a": {{"from": 0, {band}}}, "b": {{"from": 0, {band}}}, "c": {{{band}}}}}"#
        ))
        .unwrap_err()
        .contains("a and b begin at the same Amenities"));
    }
}
