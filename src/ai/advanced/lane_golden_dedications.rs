//! `lane-golden-dedications`: choose Golden and Heroic Age Dedications for the
//! seat's actual victory lane instead of sending Culture, Science, and
//! Diplomatic seats through Domination's `CONQUEST_GOLDEN_DEDICATIONS` list.
//!
//! **Why (code audit + Civ VI tournament fundamentals).**
//! - `golden-dedication-serves-the-conquest` (`ai::choose_conquest_dedications`)
//!   replaces alphabetical `Exodus of the Evangelists` for every non-Religious
//!   seat with a single conquest list leading with `to_arms` (+25% military
//!   production, +50% XP) and `sky_and_stars`, placing `wish_you_were_here`
//!   (+100% National Park Tourism, +50% Wonder Tourism) 11th and
//!   `pen_brush_and_voice` 8th.
//! - As a result, a peaceful Culture seat entering an Industrial/Modern/Atomic
//!   Golden Age picks `to_arms` over `wish_you_were_here` and
//!   `reform_the_coinage`, a Science seat with < 8 Campus adjacency picks
//!   `to_arms` over `heartbeat_of_steam` and `free_inquiry`, and a Diplomatic
//!   seat picks `to_arms` over `reform_the_coinage` and `monumentality`.
//!
//! **What the gene does.**
//! - In Normal and Dark Ages (and Georgia's Era-Score-banking Golden Ages),
//!   defers unchanged to `choose_dedications`.
//! - In Golden and Heroic Ages, ranks offered Dedications by the seat's active
//!   victory lane:
//!   - **Culture**: `wish_you_were_here`, `monumentality`,
//!     `pen_brush_and_voice`, `reform_the_coinage`, `heartbeat_of_steam`,
//!     `free_inquiry`, ...
//!   - **Science**: `heartbeat_of_steam`, `free_inquiry` (ahead of
//!     `monumentality` when trade district adjacency >= 6 and Faith < 250,
//!     otherwise `monumentality` first), `reform_the_coinage`, `sky_and_stars`,
//!     `pen_brush_and_voice`, `bodyguard_of_lies`, ...
//!   - **Diplomacy**: `reform_the_coinage`, `monumentality`,
//!     `heartbeat_of_steam`, `free_inquiry`, `pen_brush_and_voice`,
//!     `bodyguard_of_lies`, `wish_you_were_here`, ...
//!   - **Domination**: keeps `choose_conquest_dedications` unchanged.
//!   - **Adaptive (`None`)**: leads with economic snowball (`monumentality`,
//!     `heartbeat_of_steam`, `free_inquiry`, `reform_the_coinage`,
//!     `pen_brush_and_voice`, `to_arms`, ...).
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;
use crate::shared_sort::SharedSort;

const CULTURE_GOLDEN_DEDICATIONS: [&str; 12] = [
    "wish_you_were_here",
    "monumentality",
    "pen_brush_and_voice",
    "reform_the_coinage",
    "heartbeat_of_steam",
    "free_inquiry",
    "bodyguard_of_lies",
    "sky_and_stars",
    "to_arms",
    "automaton_warfare",
    "hic_sunt_dracones",
    "exodus_of_the_evangelists",
];

const SCIENCE_GOLDEN_DEDICATIONS: [&str; 12] = [
    "heartbeat_of_steam",
    "monumentality",
    "free_inquiry",
    "reform_the_coinage",
    "sky_and_stars",
    "pen_brush_and_voice",
    "bodyguard_of_lies",
    "to_arms",
    "automaton_warfare",
    "wish_you_were_here",
    "hic_sunt_dracones",
    "exodus_of_the_evangelists",
];

const DIPLOMACY_GOLDEN_DEDICATIONS: [&str; 12] = [
    "reform_the_coinage",
    "monumentality",
    "heartbeat_of_steam",
    "free_inquiry",
    "pen_brush_and_voice",
    "bodyguard_of_lies",
    "wish_you_were_here",
    "to_arms",
    "sky_and_stars",
    "automaton_warfare",
    "hic_sunt_dracones",
    "exodus_of_the_evangelists",
];

const ADAPTIVE_GOLDEN_DEDICATIONS: [&str; 12] = [
    "monumentality",
    "heartbeat_of_steam",
    "free_inquiry",
    "reform_the_coinage",
    "pen_brush_and_voice",
    "to_arms",
    "sky_and_stars",
    "wish_you_were_here",
    "bodyguard_of_lies",
    "automaton_warfare",
    "hic_sunt_dracones",
    "exodus_of_the_evangelists",
];

impl AdvancedAi {
    /// Total Gold adjacency across `pid`'s active Commercial Hubs and Harbors,
    /// which Golden Age `free_inquiry` converts directly into Science.
    fn trade_district_adjacency_gold(g: &Game, pid: usize) -> f64 {
        let hub = crate::name!("commercial_hub");
        let harbor = crate::name!("harbor");
        let mut total = 0.0;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            for (&district, &pos) in &city.districts {
                let fam = g.district_family(district);
                if fam != hub && fam != harbor {
                    continue;
                }
                if g.map.get(pos).is_some_and(|t| t.pillaged) {
                    continue;
                }
                let base_gold = g.rules.districts[&district].yields.gold;
                let y = g.district_yields(district, pos);
                total += (y.gold - base_gold).max(0.0);
            }
        }
        total
    }

    /// Choose Golden/Heroic Age Dedications tailored to the active victory
    /// lane when `lane-golden-dedications` is enabled. Returns `true` if this
    /// helper handled dedication selection; `false` when off or on Domination
    /// (which keeps `choose_conquest_dedications`).
    pub(super) fn choose_lane_golden_dedications(&self, g: &mut Game, pid: usize) -> bool {
        if !self.lane_golden_dedications {
            return false;
        }
        if !matches!(g.players[pid].age.as_str(), "golden" | "heroic")
            || g.civ_effect(pid, "golden_dedication_era_score") > 0.0
        {
            return false;
        }
        let target = self.active_victory_target(g);
        if target == Some(VictoryTarget::Domination) {
            return false;
        }
        let order: &[&str; 12] = match target {
            Some(VictoryTarget::Culture) => &CULTURE_GOLDEN_DEDICATIONS,
            Some(VictoryTarget::Science) => &SCIENCE_GOLDEN_DEDICATIONS,
            Some(VictoryTarget::Diplomacy) => &DIPLOMACY_GOLDEN_DEDICATIONS,
            _ => &ADAPTIVE_GOLDEN_DEDICATIONS,
        };
        // On Science with strong trade-district adjacency and low Faith (where
        // Monumentality cannot buy civilians with Faith), promote Free Inquiry
        // ahead of Monumentality.
        let promote_free_inquiry = target == Some(VictoryTarget::Science)
            && g.players[pid].faith < 250.0
            && Self::trade_district_adjacency_gold(g, pid) >= 6.0;
        let place = |name: &Name| {
            let s = name.as_str();
            if promote_free_inquiry && s == "free_inquiry" {
                return 0usize;
            }
            order
                .iter()
                .position(|preferred| *preferred == s)
                .map_or(order.len() + 1, |idx| idx + 1)
        };
        let age = g.players[pid].age.clone();
        loop {
            let mut offered = g.available_dedications(pid);
            if offered.is_empty() {
                return true;
            }
            offered.sort_by_shared(|left, right| {
                place(left).cmp(&place(right)).then_with(|| left.cmp(right))
            });
            let Some(dedication) = offered.into_iter().find(|dedication| {
                g.apply(
                    pid,
                    &Action::ChooseDedication {
                        dedication: *dedication,
                    },
                )
                .is_ok()
            }) else {
                return true;
            };
            think!(self.journal(), Diplomacy, Decision,
                "Dedicating the {age} age to {}", dedication.as_str();
                "lane-golden-dedications: Golden half tailored to the {:?} lane",
                target);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn golden_era_board(world_era: usize) -> Game {
        let mut g = Game::new_full(2, 32, 20, 81_203, 250, 0, false);
        g.world_era = world_era;
        g.players[0].age = "golden".to_string();
        g.players[0].dedications.clear();
        g.players[0].dedication_choices = 1;
        g.board_written();
        g
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().lane_golden_dedications);
        assert!(!AdvancedAi::legacy().lane_golden_dedications);
        let mut ai = AdvancedAi::new();
        ai.enable_lane_golden_dedications();
        assert!(ai.lane_golden_dedications);
        ai.disable_lane_golden_dedications();
        assert!(!ai.lane_golden_dedications);
    }

    /// In an Atomic Golden Age (era 6), a Culture seat with
    /// `golden-dedication-serves-the-conquest` picks `to_arms` when this gene
    /// is off, and picks `wish_you_were_here` when this gene is on.
    #[test]
    fn culture_picks_wish_you_were_here_over_to_arms_in_late_golden_age() {
        let mut off_g = golden_era_board(6);
        let mut on_g = off_g.clone();
        assert!(
            off_g
                .available_dedications(0)
                .contains(&crate::name!("wish_you_were_here")),
            "fixture: Atomic era offers wish_you_were_here: {:?}",
            off_g.available_dedications(0)
        );

        let mut off_ai = AdvancedAi::targeting(VictoryTarget::Culture);
        off_ai.enable_golden_dedication_serves_the_conquest();
        off_ai.dedicate_the_age(&mut off_g, 0);

        let mut on_ai = AdvancedAi::targeting(VictoryTarget::Culture);
        on_ai.enable_golden_dedication_serves_the_conquest();
        on_ai.enable_lane_golden_dedications();
        on_ai.dedicate_the_age(&mut on_g, 0);

        assert!(
            !off_g.players[0].dedications.contains("wish_you_were_here"),
            "off: conquest list skips wish_you_were_here: {:?}",
            off_g.players[0].dedications
        );
        assert!(
            on_g.players[0].dedications.contains("wish_you_were_here"),
            "on: Culture picks wish_you_were_here: {:?}",
            on_g.players[0].dedications
        );
    }

    /// In an Industrial Golden Age (era 4), a Science seat with modest Campus
    /// adjacency picks `heartbeat_of_steam` and a Diplomacy seat picks
    /// `reform_the_coinage` instead of `to_arms`.
    #[test]
    fn science_and_diplomacy_pick_lane_dedications_in_industrial_golden_age() {
        let mut sci_g = golden_era_board(4);
        let mut sci_ai = AdvancedAi::targeting(VictoryTarget::Science);
        sci_ai.enable_golden_dedication_serves_the_conquest();
        sci_ai.enable_lane_golden_dedications();
        sci_ai.dedicate_the_age(&mut sci_g, 0);
        assert!(
            sci_g.players[0].dedications.contains("heartbeat_of_steam"),
            "Science picks heartbeat_of_steam: {:?}",
            sci_g.players[0].dedications
        );

        let mut dip_g = golden_era_board(4);
        let mut dip_ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        dip_ai.enable_golden_dedication_serves_the_conquest();
        dip_ai.enable_lane_golden_dedications();
        dip_ai.dedicate_the_age(&mut dip_g, 0);
        assert!(
            dip_g.players[0].dedications.contains("reform_the_coinage"),
            "Diplomacy picks reform_the_coinage: {:?}",
            dip_g.players[0].dedications
        );
    }
}
