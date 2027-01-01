//! Under the league's rules the pantheon is the one the ground pays most.
//!
//! The standing order names six pantheons and leaves the rest in the order of
//! their names. With ten players the six go fast, and the seats that come
//! after took what the alphabet left them: in 40 maps at the ten-player table
//! 17% of our 199 pantheons were Dance of the Aurora and 13% Desert Folklore,
//! which pay a Holy Site beside tundra or desert and pay most of our cities
//! nothing. The order also never asked what the land holds, so a seat among
//! Cattle and Horses could take God of the Sea.
//!
//! This rule prices each pantheon in points of Production: Culture at five,
//! Food and Production at two, Gold and Faith at 0.7, for every plot in the
//! three rings our citizens work that the belief pays. It counts the plots our
//! borders hold and the free ones we have seen, because a pantheon comes
//! near turn 19, when our cities are few and own little ground, and pays to
//! the end. A pantheon that pays no plots gets a flat worth. The best one still
//! free is taken.
//!
//! Measured by a draw at the ten-player table (Large Pangaea, Online, no
//! Barbarians, five of our seats against five of RHAI's fit): 1,530 maps, 7,650
//! of our seats, half of them with the rule. With it a seat made, at turn 100,
//! 4.1% more Production (z 3.1), 4.7% more Science (z 3.5) and 6.2% more
//! Culture (z 4.8). Wins moved 0.8 of 100 a seat, which that many maps cannot
//! tell from nothing (z 1.5).
//!
//! The rule answers only where it was measured: a large game without
//! Barbarians under the league's beliefs.

use super::*;
use crate::game::CITY_WORK_RANGE;

/// What one point of each yield is worth, in points of Production.
const CULTURE_WORTH: f64 = 5.0;
const FOOD_OR_PRODUCTION_WORTH: f64 = 2.0;
const GOLD_OR_FAITH_WORTH: f64 = 0.7;
/// Earth Goddess pays half the plots of a home. Few of them are worked for it.
const CHARMING_PLOT_WORTH: f64 = 0.3;
/// Floodplains pay only once improved, and Settlers leave some of them bare.
const IMPROVED_FLOODPLAIN_WORTH: f64 = 1.3;

/// What a pantheon is worth apart from the plots it pays.
fn flat_worth(belief: &str, races_for_a_prophet: bool) -> f64 {
    match belief {
        "divine_spark" if races_for_a_prophet => 20.0,
        "religious_settlements" => 12.0,
        "city_patron_goddess" => 3.0,
        "divine_spark" => 2.0,
        "god_of_the_forge" => 0.5,
        // They pay a Holy Site on one kind of ground, or a Barbarian camp.
        "dance_of_the_aurora" | "desert_folklore" | "sacred_path" | "initiation_rites" => -2.0,
        _ => 0.0,
    }
}

/// What one plot or city `effect` reaches is worth, before its amount.
fn unit_worth(effect: &str) -> f64 {
    match effect {
        "charming_appeal_faith" => return CHARMING_PLOT_WORTH,
        "improved_floodplains_production" => return IMPROVED_FLOODPLAIN_WORTH,
        _ => {}
    }
    match effect.rsplit('_').next() {
        Some("culture") => CULTURE_WORTH,
        Some("food" | "production") => FOOD_OR_PRODUCTION_WORTH,
        Some("gold" | "faith") => GOLD_OR_FAITH_WORTH,
        _ => 0.0,
    }
}

impl AdvancedAi {
    /// Whether this seat's pantheon is chosen by the land. See the module.
    pub(super) fn chooses_the_pantheon_by_the_land(&self, g: &Game) -> bool {
        self.large_no_barbarians_planning_game(g)
    }
}

impl BasicAi {
    /// The free plots we have seen in the three rings of a city of ours.
    pub(in crate::ai) fn free_plots_the_borders_will_reach(g: &Game, pid: usize) -> Vec<Pos> {
        let explored = &g.players[pid].explored;
        let plots: BTreeSet<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .flat_map(|cid| g.wdisk(g.cities[&cid].pos, CITY_WORK_RANGE))
            .filter(|pos| {
                explored.contains(pos)
                    && g.map
                        .get(*pos)
                        .is_some_and(|tile| tile.owner_city.is_none())
            })
            .collect();
        plots.into_iter().collect()
    }

    /// Put the pantheons in the order of what this ground pays, best first.
    /// The standing order breaks a tie.
    pub(in crate::ai) fn rank_pantheons_by_the_land(
        &self,
        g: &Game,
        pid: usize,
        ranked: &mut [(usize, String, f64)],
    ) {
        for (_, belief, worth) in ranked.iter_mut() {
            *worth = self.pantheon_worth_on_the_land(g, pid, belief);
        }
        ranked.sort_by_shared(|a, b| b.2.total_cmp(&a.2).then(a.0.cmp(&b.0)));
    }

    /// What `belief` pays this empire a turn, in points of Production.
    fn pantheon_worth_on_the_land(&self, g: &Game, pid: usize, belief: &str) -> f64 {
        let Some(spec) = g.rules.beliefs.pantheon.get(belief) else {
            return 0.0;
        };
        let plots: f64 = spec
            .effects
            .iter()
            .map(|(effect, amount)| {
                if effect.as_str() == "dry_city_housing" {
                    return amount * Self::cities_without_fresh_water(g, pid);
                }
                let unit = unit_worth(effect);
                if unit == 0.0 {
                    return 0.0;
                }
                unit * amount * self.pantheon_effect_reach(g, pid, effect)
            })
            .sum();
        flat_worth(belief, self.pantheon_for_the_prophet_race)
            + plots
            + self.holy_site_biome_pantheon_worth(g, pid, belief)
    }

    /// Price `Dance of the Aurora`, `Desert Folklore`, and `Sacred Path` from
    /// the best explored Holy Site ring-1..2 cluster around our cities. Without
    /// this, `spec.effects` is empty on district-adjacency pantheons and
    /// Russia, Mali, and Brazil rank their signature +6/+10 Work Ethic engines
    /// at `-2.0` behind generic filler.
    fn holy_site_biome_pantheon_worth(&self, g: &Game, pid: usize, belief: &str) -> f64 {
        if !matches!(
            belief,
            "dance_of_the_aurora" | "desert_folklore" | "sacred_path"
        ) {
            return 0.0;
        }
        let explored = &g.players[pid].explored;
        let matches_biome = |pos: Pos| -> bool {
            if !explored.contains(&pos) {
                return false;
            }
            let Some(tile) = g.map.get(pos) else {
                return false;
            };
            match belief {
                "dance_of_the_aurora" => {
                    matches!(tile.terrain.as_str(), "tundra" | "tundra_hills")
                }
                "desert_folklore" => {
                    matches!(tile.terrain.as_str(), "desert" | "desert_hills")
                }
                "sacred_path" => tile
                    .feature
                    .is_some_and(|f| matches!(f.as_str(), "jungle" | "rainforest")),
                _ => false,
            }
        };
        let mut best_site_adj = 0usize;
        let mut second_site_adj = 0usize;
        for cid in g.player_city_ids(pid) {
            let center = g.cities[&cid].pos;
            let mut city_best = 0usize;
            for site in g.wdisk(center, 2) {
                if site == center || !explored.contains(&site) {
                    continue;
                }
                let Some(tile) = g.map.get(site) else {
                    continue;
                };
                if g.rules.is_water(tile)
                    || !g.rules.is_passable(tile)
                    || tile.wonder.is_some()
                    || (tile.owner_city.is_some() && tile.owner_city != Some(cid))
                {
                    continue;
                }
                let adj = g
                    .nbrs(site)
                    .into_iter()
                    .filter(|&n| matches_biome(n))
                    .count();
                city_best = city_best.max(adj);
            }
            if city_best >= best_site_adj {
                second_site_adj = best_site_adj;
                best_site_adj = city_best;
            } else if city_best > second_site_adj {
                second_site_adj = city_best;
            }
        }
        // Require at least a +4 Holy Site cluster so sparse 1-3 tile patches
        // keep `flat_worth`'s -2.0 penalty.
        if best_site_adj < 4 {
            return 0.0;
        }
        let kit_synergy = match belief {
            "dance_of_the_aurora" => {
                g.has_ability(pid, "mother_russia") || g.players[pid].civ == "Canada"
            }
            "desert_folklore" => g.has_ability(pid, "songs_of_the_jeli"),
            "sacred_path" => g.has_ability(pid, "amazon"),
            _ => false,
        } || g.has_ability(pid, "baray")
            || g.observed_leader_types
                .get(&pid)
                .is_some_and(|l| l == "LEADER_THEODORA")
            || self.pursue_religion;
        if !kit_synergy && best_site_adj < 6 {
            return 0.0;
        }
        let per_adj = if kit_synergy { 3.6 } else { 2.4 };
        // Offset the -2.0 `flat_worth` baseline and price the primary + secondary Holy Sites.
        2.0 + (best_site_adj as f64 + 0.5 * second_site_adj as f64) * per_adj
    }

    fn cities_without_fresh_water(g: &Game, pid: usize) -> f64 {
        g.player_city_ids(pid)
            .into_iter()
            .filter(|cid| !g.city_site_water(pid, g.cities[cid].pos).0)
            .count() as f64
    }
}

#[cfg(test)]
mod tests;
