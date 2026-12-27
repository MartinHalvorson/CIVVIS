//! Evict unambiguously dead slotted policy relics across all lanes and fill
//! their seats with live productive alternatives (`plays_planning_rules`).
//!
//! Live Series 3 Game 4 (`rhai5-ffa-20261227T061532Z`) exposed two recurring
//! policy-slot leaks:
//! 1. `p2` (Diplomacy, Classical Republic, T55) kept `god_king` (+1 Gold, +1
//!    Faith) slotted 30 turns after founding its Pantheon because the Diplomacy
//!    static portfolio names no early Economic cards and `god_king` was never
//!    marked unproductive.
//! 2. `p3` (Domination, Chiefdom, T55) kept `maritime_industries` (+100% Naval
//!    Units) slotted while producing `Settler, Campus, Monument, Monument` (0
//!    ships) because the Conquest portfolio names no Ancient/Classical Military
//!    cards and zero-build naval cards were never marked `without_yield`.
//!
//! `planning_evict_dead_policies` inspects currently slotted cards for
//! unambiguously dead relics (`god_king` post-Pantheon, naval unit production
//! cards with zero naval builds and zero ships, `survey` with zero recon units,
//! Wonder-production cards with zero Wonders queued and no active Wonder
//! claim, and `veterancy` with zero Encampment/Harbor builds), marks them in
//! `deck.without_yield`, removes them from `deck.cards`, and appends a single
//! productive available same-slot fallback per dead slotted card when
//! `deck.cards` does not already offer a live challenger.
//!
//! Leaving plan-wanted district/war/army-production cards untouched preserves
//! pre-production policy timing (policies run before `run_production`) and
//! every dedicated policy test.

use super::deck::{Deck, Outlook};
use super::*;

const ECONOMIC_FALLBACKS: &[&str] = &[
    "urban_planning",
    "natural_philosophy",
    "craftsmen",
    "five_year_plan",
    "caravansaries",
    "triangular_trade",
    "wisselbanken",
    "market_economy",
    "ecommerce",
    "free_market",
    "town_charters",
    "economic_union",
    "naval_infrastructure",
    "aesthetics",
    "grand_opera",
    "scripture",
    "simultaneum",
    "medina_quarter",
    "liberalism",
    "civil_prestige",
    "insulae",
    "new_deal",
    "collectivization",
];

const MILITARY_FALLBACKS: &[&str] = &[
    "levee_en_masse",
    "conscription",
    "retainers",
    "bastions",
    "logistics",
    "limitanei",
    "discipline",
];

impl AdvancedAi {
    fn empire_has_active_district(g: &Game, cities: &[u32], family: &str) -> bool {
        let target = Name::new(family);
        cities.iter().any(|cid| {
            g.cities[cid].districts.iter().any(|(&district, &pos)| {
                g.district_family(district) == target
                    && g.map.get(pos).is_none_or(|tile| !tile.pillaged)
            })
        })
    }

    fn empire_has_active_district_building(g: &Game, cities: &[u32], family: &str) -> bool {
        let target = Name::new(family);
        cities.iter().any(|cid| {
            let city = &g.cities[cid];
            let district_alive = city.districts.iter().any(|(&district, &pos)| {
                g.district_family(district) == target
                    && g.map.get(pos).is_none_or(|tile| !tile.pillaged)
            });
            district_alive
                && city.buildings.iter().any(|&building| {
                    !city.pillaged_buildings.contains(&building)
                        && g.rules
                            .buildings
                            .get_interned(building)
                            .and_then(|spec| spec.district)
                            .is_some_and(|district| g.district_family(district) == target)
                })
        })
    }

    fn empire_has_active_trade_routes(g: &Game, pid: usize) -> bool {
        g.routes
            .iter()
            .any(|route| route.owner == pid && route.ends > g.turn)
    }

    fn empire_has_garrisoned_city(g: &Game, pid: usize, cities: &[u32]) -> bool {
        cities.iter().any(|cid| {
            let pos = g.cities[cid].pos;
            g.unit_ids_at(pos).iter().any(|uid| {
                g.units.get(uid).is_some_and(|unit| {
                    unit.owner == pid && g.rules.units[unit.kind].class == "military"
                })
            })
        })
    }

    fn empire_queued_naval_unit(g: &Game, cities: &[u32]) -> bool {
        cities.iter().any(|cid| {
            let Some(Item::Unit { unit } | Item::Formation { unit, .. }) =
                g.cities[cid].queue.first()
            else {
                return false;
            };
            g.rules.units.get_interned(*unit).is_some_and(|spec| {
                spec.domain.as_deref() == Some("sea") && spec.promotion_class != "naval_carrier"
            })
        })
    }

    fn empire_queued_veterancy_item(g: &Game, cities: &[u32]) -> bool {
        let encampment = crate::name!("encampment");
        let harbor = crate::name!("harbor");
        cities.iter().any(|cid| match g.cities[cid].queue.first() {
            Some(Item::District { district, .. }) => {
                let family = g.district_family(*district);
                family == encampment || family == harbor
            }
            Some(Item::Building { building }) => g
                .rules
                .buildings
                .get_interned(*building)
                .and_then(|spec| spec.district)
                .is_some_and(|district| {
                    let family = g.district_family(district);
                    family == encampment || family == harbor
                }),
            _ => false,
        })
    }

    /// Whether a currently slotted relic card yields effectively nothing on the
    /// current board (or, for `god_king`, has outlived its Pantheon job).
    fn planning_slotted_relic_is_dead(
        &self,
        g: &Game,
        now: &Outlook,
        deck: &Deck,
        card: &str,
    ) -> bool {
        match card {
            "god_king" => !deck.pantheon && g.players[now.pid].pantheon.is_some(),
            "maritime_industries" | "press_gangs" | "international_waters" => {
                !Self::empire_queued_naval_unit(g, &now.cities)
            }
            "survey" => !g.player_unit_ids(now.pid).into_iter().any(|uid| {
                g.units
                    .get(&uid)
                    .is_some_and(|u| g.rules.units[u.kind].promotion_class == "recon")
            }),
            "corvee" | "gothic_architecture" | "skyscrapers" => {
                deck.wonder != Some(card)
                    && !now
                        .cities
                        .iter()
                        .any(|cid| matches!(g.cities[cid].queue.first(), Some(Item::Wonder { .. })))
            }
            "veterancy" => !Self::empire_queued_veterancy_item(g, &now.cities),
            _ => false,
        }
    }

    fn planning_fallback_is_productive(
        &self,
        g: &Game,
        now: &Outlook,
        deck: &Deck,
        card: &str,
    ) -> bool {
        if self.planning_slotted_relic_is_dead(g, now, deck, card) {
            return false;
        }
        match card {
            "urban_planning" | "discipline" => !now.cities.is_empty(),
            "natural_philosophy" => Self::empire_has_active_district(g, &now.cities, "campus"),
            "craftsmen" => Self::empire_has_active_district(g, &now.cities, "industrial_zone"),
            "five_year_plan" => {
                Self::empire_has_active_district(g, &now.cities, "campus")
                    || Self::empire_has_active_district(g, &now.cities, "industrial_zone")
            }
            "town_charters" => Self::empire_has_active_district(g, &now.cities, "commercial_hub"),
            "economic_union" => {
                Self::empire_has_active_district(g, &now.cities, "commercial_hub")
                    || Self::empire_has_active_district(g, &now.cities, "harbor")
            }
            "naval_infrastructure" => Self::empire_has_active_district(g, &now.cities, "harbor"),
            "aesthetics" => Self::empire_has_active_district(g, &now.cities, "theater_square"),
            "grand_opera" => {
                Self::empire_has_active_district_building(g, &now.cities, "theater_square")
            }
            "scripture" => Self::empire_has_active_district(g, &now.cities, "holy_site"),
            "simultaneum" => Self::empire_has_active_district_building(g, &now.cities, "holy_site"),
            "free_market" => {
                Self::empire_has_active_district_building(g, &now.cities, "commercial_hub")
            }
            "caravansaries" | "triangular_trade" | "wisselbanken" | "market_economy"
            | "ecommerce" | "collectivization" => Self::empire_has_active_trade_routes(g, now.pid),
            "medina_quarter" => now
                .cities
                .iter()
                .any(|cid| g.city_has_active_specialty_districts(&g.cities[cid], 3)),
            "liberalism" | "insulae" => now
                .cities
                .iter()
                .any(|cid| g.city_has_active_specialty_districts(&g.cities[cid], 2)),
            "civil_prestige" => g.players[now.pid]
                .governor_roster
                .values()
                .any(|state| state.city.is_some() && state.promotions.len() >= 2),
            "new_deal" => {
                now.cities
                    .iter()
                    .any(|cid| g.city_has_active_specialty_districts(&g.cities[cid], 3))
                    && g.players[now.pid].gold_per_turn > 8.0
            }
            "levee_en_masse" | "conscription" => g.unit_gold_maintenance(now.pid) >= 1.0,
            "retainers" | "limitanei" => Self::empire_has_garrisoned_city(g, now.pid, &now.cities),
            "bastions" => now
                .cities
                .iter()
                .any(|cid| g.city_max_wall_hp(&g.cities[cid]) > 0),
            "logistics" => now.military >= 2,
            _ => false,
        }
    }

    /// Mark any dead slotted relic cards in `deck.without_yield` (and remove
    /// them from `deck.cards`), then append a productive available same-slot
    /// fallback when no live challenger is already queued for that slot.
    pub(super) fn planning_evict_dead_policies(&self, g: &Game, now: &Outlook, deck: &mut Deck) {
        if !self.plays_planning_rules() || self.base.minor || self.base.barb {
            return;
        }
        let mut dead_economic = 0usize;
        let mut dead_military = 0usize;
        let held: Vec<Name> = g.players[now.pid].policies.iter().copied().collect();
        for card in held {
            if !self.planning_slotted_relic_is_dead(g, now, deck, card.as_str()) {
                continue;
            }
            deck.set_aside(card.as_str());
            if let Some(spec) = g.rules.policies.get_interned(card) {
                match spec.slot.as_str() {
                    "economic" => dead_economic += 1,
                    "military" => dead_military += 1,
                    _ => {}
                }
            }
        }

        for (slot, dead_count, fallbacks) in [
            ("economic", dead_economic, ECONOMIC_FALLBACKS),
            ("military", dead_military, MILITARY_FALLBACKS),
        ] {
            if dead_count == 0 {
                continue;
            }
            let already_queued = deck
                .cards
                .iter()
                .filter(|&&card| {
                    let policy = Name::new(card);
                    !g.players[now.pid].policies.contains(&policy)
                        && g.policy_available(now.pid, policy)
                        && g.rules
                            .policies
                            .get_interned(policy)
                            .is_some_and(|spec| spec.slot == slot)
                })
                .count();
            let mut needed = dead_count.saturating_sub(already_queued);
            if needed == 0 {
                continue;
            }
            for &candidate in fallbacks {
                if needed == 0 {
                    break;
                }
                let policy = Name::new(candidate);
                if deck.wants(candidate)
                    || g.players[now.pid].policies.contains(&policy)
                    || !g.policy_available(now.pid, policy)
                    || !g
                        .rules
                        .policies
                        .get_interned(policy)
                        .is_some_and(|spec| spec.slot == slot)
                    || !self.planning_fallback_is_productive(g, now, deck, candidate)
                {
                    continue;
                }
                deck.cards.push(candidate);
                needed -= 1;
            }
        }
    }
}
