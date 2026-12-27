//! `liberation-prices-favor-suzerainty-and-grievances`: price `Action::LiberateCity`
//! across all victory lanes by its real Civ VI rewards (`+100` Diplomatic Favor
//! for liberating a City-State or reviving an eliminated major, `+50` Favor for
//! other liberations, Grievance relief, instant Suzerainty + Suzerain bonus on
//! City-States, and turning hopeless low-loyalty captures into Favor + allies
//! instead of losing them to revolt).
//!
//! Never overrides Domination's original-capital Keep, Emergency liberation, or
//! `city_state_stone_keeps`. Opt-in (`liberation_prices_favor_suzerainty_and_grievances
//! = false`), gated on `self.plays_planning_rules()`.

use super::*;

impl AdvancedAi {
    /// Additional value for `Action::LiberateCity` on `city_id`. Returns `0.0`
    /// when the gene is off or `!self.plays_planning_rules()`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn liberation_capture_bonus(
        &self,
        g: &Game,
        pid: usize,
        city_id: u32,
        strategy: GrandStrategy,
        nearest_core: i32,
        loyalty_delta: f64,
        turns_to_flip: f64,
    ) -> f64 {
        if !self.liberation_prices_favor_suzerainty_and_grievances || !self.plays_planning_rules() {
            return 0.0;
        }
        let Some(city) = g.cities.get(&city_id) else {
            return 0.0;
        };
        let original = city.original_owner;
        if original == pid || original >= g.players.len() {
            return 0.0;
        }
        // Never give away an original major capital on Domination, nor break a
        // stepping-stone city-state keep.
        if city.is_capital && strategy == GrandStrategy::Conquest {
            return 0.0;
        }
        if self.city_state_stone_keeps(city.pos) {
            return 0.0;
        }

        let is_minor = g.players[original].is_city_state();
        let revives_civ = !g.players[original].alive;
        let favor_award = if is_minor || revives_civ { 100.0 } else { 50.0 };

        let mut bonus = 0.0_f64;

        // Diplomatic Favor decides World Congress across ALL victory lanes when
        // Diplomatic Victory is open.
        if g.victory_conditions.diplomatic {
            let favor_weight = match strategy {
                GrandStrategy::Diplomacy => 1.6,
                GrandStrategy::Science | GrandStrategy::Culture | GrandStrategy::Religion => 1.05,
                _ => 0.75,
            };
            bonus += favor_award * favor_weight;
        }

        // Liberating a City-State grants instant Suzerainty (+3/+6 Envoys) and
        // unlocks its Suzerain bonus forever without occupation loyalty drag.
        if is_minor {
            let suzerain_tier = match g.players[original].civ.as_str() {
                "Johannesburg" | "Auckland" | "Zanzibar" | "Geneva" | "Buenos Aires"
                | "Bologna" | "Stockholm" | "Hong Kong" | "Kumasi" | "Antananarivo"
                | "Nan Madol" | "Valletta" => 115.0,
                "Cardiff" | "Mexico City" | "Brussels" | "Taruga" | "Singapore" | "Akkad"
                | "Kabul" | "Hattusa" | "Mohenjo-Daro" | "Mitla" | "Chinguetti" | "Yerevan"
                | "Muscat" => 75.0,
                _ => 45.0,
            };
            bonus += suzerain_tier;
        }

        // Grievance relief avoids coalition Emergencies and Favor/turn drain.
        let total_inflicted_grievances: f64 = g
            .players
            .iter()
            .filter(|other| other.id != pid && other.is_major() && other.alive)
            .map(|other| other.grievances.get(&pid).copied().unwrap_or(0.0).max(0.0))
            .sum();
        if total_inflicted_grievances >= 100.0 {
            bonus += (total_inflicted_grievances * 0.25).min(120.0);
        }

        // If keeping this city is a hopeless loyalty trap far from our core,
        // liberating turns a doomed liability into Favor + a friendly buffer.
        if loyalty_delta <= -8.0 && turns_to_flip <= 6.0 {
            bonus += 130.0 + (-loyalty_delta).min(20.0) * 6.0;
        } else if nearest_core > 10 && loyalty_delta < 0.0 {
            bonus += 55.0;
        }

        bonus
    }
}

#[cfg(test)]
mod tests;
