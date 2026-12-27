//! `evangelize-picks-lane-and-housing-beliefs`: upgrade Apostle
//! `EvangelizeBelief` selection so every victory lane prices Housing
//! (`gurdwara`), Production (`meeting_house`), Amenities (`stupa`), home
//! defense (`defender_of_the_faith`), Religious spread speed
//! (`missionary_zeal`, `synagogue`, `scripture`), and lane worship buildings
//! against the actual empire board.
//!
//! Currently `src/ai/advanced/units.rs` gives only 1-2 beliefs per lane a
//! non-default score and lumps `gurdwara` (+3 Food +2 Housing),
//! `meeting_house` (+2 Production), `stupa` (+1 Amenity), `synagogue` (+5
//! Faith), `defender_of_the_faith` (+5 CS home defense), `missionary_zeal`
//! (flat religious movement), and `scripture` (+25%/+50% pressure) at `100`
//! below generic `180` fallbacks.
//!
//! Opt-in gene `evangelize-picks-lane-and-housing-beliefs`, off by default
//! (`AdvancedAi::evangelize_picks_lane_and_housing_beliefs`). Uses only
//! public empire/board state and standard Civ VI belief mechanics.

use super::*;

impl AdvancedAi {
    /// Additive score adjustment on `Action::EvangelizeBelief` candidates in
    /// `src/ai/advanced/units.rs`. Returns `0` when the gene is off so stock
    /// ordering is untouched.
    pub(super) fn evangelize_belief_board_bonus(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
        belief: &str,
    ) -> i32 {
        if !self.evangelize_picks_lane_and_housing_beliefs || !self.plays_planning_rules() {
            return 0;
        }
        let city_ids = g.player_city_ids(pid);
        let housing_tight = city_ids
            .iter()
            .filter(|cid| {
                let city = &g.cities[cid];
                g.city_housing(city) - city.pop as f64 <= 2.0
            })
            .count() as i32;
        let amenity_hungry = city_ids
            .iter()
            .filter(|cid| g.city_amenity_surplus(&g.cities[cid]) < 3)
            .count() as i32;
        let under_military_pressure = g.players.iter().any(|p| {
            p.id != pid
                && p.alive
                && p.is_major()
                && (g.is_at_war(pid, p.id)
                    || (g.has_met(pid, p.id)
                        && g.military_power(p.id) > g.military_power(pid) * 1.35))
        });

        match (objective, belief) {
            // Religion lane: Holy Order -> Mosque -> Missionary Zeal -> Synagogue -> Scripture.
            (GrandStrategy::Religion, "holy_order") => 120,
            (GrandStrategy::Religion, "mosque") => 115,
            (GrandStrategy::Religion, "missionary_zeal") => 195,
            (GrandStrategy::Religion, "synagogue") => 170,
            (GrandStrategy::Religion, "scripture") => 145,
            (GrandStrategy::Religion, "itinerant_preachers") => 120,

            // Science lane: Wat (+2 Sci), Gurdwara (+3 Food +2 Housing),
            // Meeting House (+2 Prod), Defender of the Faith (+5 CS home defense).
            (GrandStrategy::Science, "wat") => 90,
            (GrandStrategy::Science, "gurdwara") => 235 + (housing_tight * 25).min(90),
            (GrandStrategy::Science, "meeting_house") => 225,
            (GrandStrategy::Science, "defender_of_the_faith") => {
                if under_military_pressure {
                    270
                } else {
                    195
                }
            }
            (GrandStrategy::Science, "stupa") => 165 + (amenity_hungry * 20).min(80),

            // Culture lane: Gurdwara (+2 Housing), Meeting House (+2 Prod),
            // Stupa (+1 Amenity), Defender of the Faith (+5 CS), Pagoda (+1 Favor)
            // beat single-slot Cathedral unless we already have excess Housing/Amenities.
            (GrandStrategy::Culture, "cathedral") => -110,
            (GrandStrategy::Culture, "gurdwara") => 255 + (housing_tight * 25).min(90),
            (GrandStrategy::Culture, "meeting_house") => 240,
            (GrandStrategy::Culture, "stupa") => 220 + (amenity_hungry * 20).min(80),
            (GrandStrategy::Culture, "defender_of_the_faith") => {
                if under_military_pressure {
                    275
                } else {
                    205
                }
            }
            (GrandStrategy::Culture, "religious_colonization") => 175,

            // Diplomacy lane: Pagoda (+1 Favor), Gurdwara (+2 Housing),
            // Defender of the Faith (+5 CS), Meeting House (+2 Prod).
            (GrandStrategy::Diplomacy, "pagoda") => 110,
            (GrandStrategy::Diplomacy, "gurdwara") => 220 + (housing_tight * 25).min(80),
            (GrandStrategy::Diplomacy, "defender_of_the_faith") => {
                if under_military_pressure {
                    255
                } else {
                    190
                }
            }
            (GrandStrategy::Diplomacy, "meeting_house") => 210,

            // Conquest / Recovery: Just War (+10 CS), Defender of the Faith (+5 CS),
            // Meeting House (+2 Prod), Gurdwara (+2 Housing), Stupa (+1 Amenity).
            (GrandStrategy::Conquest | GrandStrategy::Recovery, "just_war") => 110,
            (GrandStrategy::Conquest | GrandStrategy::Recovery, "defender_of_the_faith") => {
                if under_military_pressure {
                    245
                } else {
                    175
                }
            }
            (GrandStrategy::Conquest | GrandStrategy::Recovery, "meeting_house") => 130,
            (GrandStrategy::Conquest | GrandStrategy::Recovery, "gurdwara") => {
                205 + (housing_tight * 20).min(70)
            }
            (GrandStrategy::Conquest | GrandStrategy::Recovery, "stupa") => {
                190 + (amenity_hungry * 20).min(80)
            }

            // Expansion / general fallback: prioritize Housing, Production,
            // Amenities, and home defense over generic fallbacks.
            (_, "gurdwara") => 210 + (housing_tight * 25).min(80),
            (_, "meeting_house") => 200,
            (_, "stupa") => 175 + (amenity_hungry * 20).min(80),
            (_, "defender_of_the_faith") => {
                if under_military_pressure {
                    240
                } else {
                    170
                }
            }
            (_, "religious_colonization") => 155,
            (_, "synagogue") => 135,
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests;
