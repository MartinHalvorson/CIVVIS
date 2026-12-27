//! `projects-snipe-multiplier-great-people`: ruleset-driven Great Person race
//! sniping for repeatable District Projects (`campus_research_grants`,
//! `industrial_zone_logistics`, `commercial_hub_investment`,
//! `harbor_shipping`, `theater_square_festival`) when an S-tier permanent
//! empire-multiplier or victory-closing Great Person is currently on offer.
//!
//! **Why (`src/ai/advanced/production_values.rs:585-628`).**
//! - Stock `district_project_value` only checks `science_live_great_person_affinity`
//!   when `great_person_lane == GrandStrategy::Science` on live boards.
//! - On every simulated game and across all seven non-Science lanes — and even
//!   on Science boards for **Great Engineers** (James Watt, Nikola Tesla,
//!   Leonardo da Vinci, Sergei Korolev, Wernher von Braun, Robert Goddard,
//!   Gustave Eiffel) and **Great Merchants** (Adam Smith +1 Wildcard Policy
//!   Slot, Marco Polo / Zhang Qian / Melitta Bentz +1 Trade Route Capacity) —
//!   `district_project_value` never reads `g.current_great_person(&kind)`!
//! - As a result, running a quick 3-6 turn District Project to claim an S-tier
//!   empire multiplier (Hypatia, Isaac Newton, Albert Einstein, James Watt,
//!   Adam Smith, Carl Sagan, Sergei Korolev, Wernher von Braun, Mary Leakey)
//!   or overtake a rival right before they recruit them is severely undervalued.
//!
//! **What the gene does (100% Civ VI ruleset-legal, zero hardcoded names).**
//! - Hooks via one additive line inside `Item::Project` in
//!   `production_value_with_ctx`, applying ONLY when stock
//!   `project_production_value` already cleared every safety, war-force-gap,
//!   and building-debt gate (`base_score > 0.0`) and the city finishes the
//!   project within a speed-scaled `10`-turn snipe window.
//! - Inspects `g.current_great_person(&kind)` for each GPP class awarded by
//!   `g.project_completion_gpp_awards(pid, cid, project)` and checks
//!   `person.effects` directly:
//!   - Permanent building multipliers (`libraries_science`,
//!     `universities_science`, `research_labs_science`, `factories_production`,
//!     `workshops_culture`),
//!   - Permanent empire slots (`wildcard_policy_slots`, `economic_policy_slots`,
//!     `trade_capacity`, `governor_titles`),
//!   - Victory-closing payloads (`space_race_production`,
//!     `space_race_production_pct` in Science; `artifact_tourism_pct`,
//!     `trade_route_tourism_pct`, `wonder_tourism_pct` in Culture),
//!   - High-value instant wonder/building boosts (`wonder_production`,
//!     `free_library`/`free_university`/`free_factory`/`free_workshop`).
//! - Awards a bounded snipe bonus ONLY when the project either **claims the
//!   S-tier Great Person on completion** (`mine + award >= cost && mine < cost`)
//!   or **actively races a rival** (`rival >= cost * 0.50` and `mine + award >
//!   rival * 0.85`), cleanly capped at `1_200.0` raw.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

/// Maximum standard-speed turns for a city to join an S-tier Great Person
/// project snipe.
const GP_SNIPE_MAX_STANDARD_TURNS: u32 = 10;

/// Cap on this gene's additive raw project score.
const GP_SNIPE_PROJECT_CAP: f64 = 1_200.0;

impl AdvancedAi {
    /// Whether `person.effects` carries a permanent empire-wide multiplier or
    /// lane-closing payload, and its normalized tier weight (`0.0` if ordinary).
    fn s_tier_project_gp_weight(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        person: &crate::rules::GreatPersonSpec,
    ) -> f64 {
        let cities = (g.player_city_ids(pid).len() as f64).clamp(3.0, 12.0);
        let is_science = plan.strategy == GrandStrategy::Science
            || self.active_victory_target(g) == Some(VictoryTarget::Science);
        let is_culture = plan.strategy == GrandStrategy::Culture
            || self.active_victory_target(g) == Some(VictoryTarget::Culture);

        let mut weight = 0.0;
        for (key, &val) in &person.effects {
            if val <= 0.0 {
                continue;
            }
            match key.as_str() {
                "libraries_science" | "universities_science" | "research_labs_science" => {
                    weight += val * cities * if is_science { 24.0 } else { 14.0 };
                }
                "factories_production" | "workshops_culture" => {
                    weight += val * cities * 18.0;
                }
                "wildcard_policy_slots" | "economic_policy_slots" => {
                    weight += val * 340.0;
                }
                "trade_capacity" => {
                    weight += val * 220.0;
                }
                "governor_titles" => {
                    weight += val * 180.0;
                }
                "space_race_production" if is_science => {
                    weight += (val * 0.20).min(380.0);
                }
                "space_race_production_pct" if is_science => {
                    weight += (val * 4.0).min(380.0);
                }
                "artifact_tourism_pct" | "trade_route_tourism_pct" | "wonder_tourism_pct"
                    if is_culture =>
                {
                    weight += (val * 2.2).min(320.0);
                }
                "free_library" | "free_university" | "free_factory" | "free_workshop" => {
                    weight += val * 70.0;
                }
                "wonder_production" => {
                    weight += (val * 0.45).min(180.0);
                }
                _ => {}
            }
        }
        weight.min(520.0)
    }

    /// Additive snipe premium for repeatable District Projects when an S-tier
    /// permanent empire-multiplier Great Person is claimable or contested.
    /// Exact `0.0` when the gene is off or when stock rejected the project.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn project_snipes_multiplier_gp_bonus(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        project: &Name,
        plan: &StrategicPlan,
        turns: f64,
        base_score: f64,
    ) -> f64 {
        if !self.projects_snipe_multiplier_great_people
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || base_score <= 0.0
        {
            return 0.0;
        }
        let max_turns = g.standard_duration(GP_SNIPE_MAX_STANDARD_TURNS) as f64;
        if turns > max_turns.max(1.0) {
            return 0.0;
        }
        let Some(spec) = g.rules.projects.get_interned(*project) else {
            return 0.0;
        };
        if !spec.repeatable || spec.completion_gpp.is_empty() {
            return 0.0;
        }
        let Some(city) = g.cities.get(&cid) else {
            return 0.0;
        };
        if plan.threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
        {
            return 0.0;
        }

        let awards = g.project_completion_gpp_awards(pid, cid, project.as_str());
        let mut total = 0.0;
        for (kind, award) in awards {
            if award <= f64::EPSILON || g.live_great_person_offer_blocker(pid, &kind).is_some() {
                continue;
            }
            let Some((_, person)) = g.current_great_person(&kind) else {
                continue;
            };
            let s_weight = self.s_tier_project_gp_weight(g, pid, plan, person);
            if s_weight < 120.0 {
                continue;
            }
            let cost = g.gp_cost(pid, &kind).max(1.0);
            let mine = g.players[pid].gpp.get(&kind).copied().unwrap_or(0.0);
            if mine >= cost {
                continue;
            }
            let rival = g
                .players
                .iter()
                .filter(|other| other.id != pid && other.alive && other.is_major())
                .map(|other| other.gpp.get(&kind).copied().unwrap_or(0.0))
                .fold(0.0_f64, f64::max);

            let claims_now = mine + award + f64::EPSILON >= cost;
            let overtakes_rival = rival >= cost * 0.50 && mine + award > rival * 0.85;
            if !claims_now && !overtakes_rival {
                continue;
            }

            let mut mult = 0.0;
            if claims_now {
                mult += 1.45;
            }
            if overtakes_rival {
                mult += 0.85 + 0.45 * (rival / cost).clamp(0.0, 1.0);
            }
            total += s_weight * mult;
        }
        total.min(GP_SNIPE_PROJECT_CAP)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gp_project_fixture() -> (Game, u32) {
        let mut g = Game::new_full(2, 36, 24, 946_101, 250, 0, false);
        let s0 = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: s0 }).unwrap();
        let cap = g.player_city_ids(0)[0];
        let cap_pos = g.cities[&cap].pos;
        g.found_city_for(0, (cap_pos.0 + 5, cap_pos.1), None);
        g.found_city_for(0, (cap_pos.0, cap_pos.1 + 5), None);
        g.found_city_for(1, crate::hex::offset_to_axial(26, 12), None);
        g.players[0].techs.insert(crate::name!("writing"));
        g.players[0].techs.insert(crate::name!("apprenticeship"));
        crate::game::install_test_district(&mut g, cap, "campus");
        crate::game::install_test_district(&mut g, cap, "industrial_zone");
        {
            let city = g.cities.get_mut(&cap).unwrap();
            city.pop = 8;
            city.buildings.push(crate::name!("library"));
            city.buildings.push(crate::name!("workshop"));
        }
        for nbr in g.nbrs(cap_pos) {
            if let Some(tile) = g.map.tiles.get_mut(&nbr) {
                if tile.district.is_none() && !g.rules.terrains[tile.terrain].water {
                    tile.owner_city = Some(cap);
                    tile.hills = true;
                    tile.improvement = Some(crate::name!("mine"));
                    if !g.cities[&cap].owned_tiles.contains(&nbr) {
                        g.cities.get_mut(&cap).unwrap().owned_tiles.push(nbr);
                    }
                }
            }
        }
        g.board_written();
        (g, cap)
    }

    #[test]
    fn off_by_default_adds_zero() {
        let (mut g, cap) = gp_project_fixture();
        // Put Hypatia (`libraries_science: 1`) at front of scientist pool and
        // put player 0 within 1 project of claiming her.
        let cost = g.gp_cost(0, "scientist");
        g.players[0]
            .gpp
            .insert("scientist".to_string(), (cost - 10.0).max(0.0));
        let ai = AdvancedAi::new();
        let plan = ai.assess(&g, 0);
        let project = crate::name!("campus_research_grants");
        assert_eq!(
            ai.project_snipes_multiplier_gp_bonus(&g, 0, cap, &project, &plan, 4.0, 200.0),
            0.0
        );
    }

    #[test]
    fn sniping_s_tier_great_scientist_lifts_campus_research_grants() {
        let (mut g, cap) = gp_project_fixture();
        // Ensure an S-tier multiplier Scientist (Hypatia: libraries_science=1)
        // is the current offer by retiring any non-multiplier earlier offers.
        let mut guard = 0;
        while let Some((id, spec)) = g.current_great_person("scientist") {
            if spec.effects.contains_key("libraries_science")
                || spec.effects.contains_key("universities_science")
                || spec.effects.contains_key("research_labs_science")
            {
                break;
            }
            let id_owned = id.to_string();
            g.retired_great_people.insert(id_owned);
            guard += 1;
            assert!(guard < 30, "expected a multiplier Great Scientist in rules");
        }
        let cost = g.gp_cost(0, "scientist");
        g.players[0]
            .gpp
            .insert("scientist".to_string(), (cost - 8.0).max(0.0));
        g.players[1]
            .gpp
            .insert("scientist".to_string(), cost * 0.85);
        g.board_written();

        let off = AdvancedAi::targeting(VictoryTarget::Culture);
        let mut on = AdvancedAi::targeting(VictoryTarget::Culture);
        on.enable_projects_snipe_multiplier_great_people();
        let plan = on.assess(&g, 0);
        let project = crate::name!("campus_research_grants");
        let bonus = on.project_snipes_multiplier_gp_bonus(&g, 0, cap, &project, &plan, 4.0, 300.0);
        assert!(
            bonus > 250.0,
            "Sniping S-tier multiplier Great Scientist ahead of rival should earn strong project bonus, got {bonus:.1}"
        );

        let counts = on.counts(&g, 0);
        let item = Item::Project { project };
        let off_val = off.production_value(&g, 0, cap, &item, &plan, &counts);
        let on_val = on.production_value(&g, 0, cap, &item, &plan, &counts);
        assert!(
            on_val > off_val + 10.0,
            "Campus Research Grants production_value should jump cleanly: off={off_val:.1}, on={on_val:.1}"
        );
    }

    #[test]
    fn forbidden_or_slow_project_receives_zero_bonus() {
        let (mut g, cap) = gp_project_fixture();
        let cost = g.gp_cost(0, "scientist");
        g.players[0]
            .gpp
            .insert("scientist".to_string(), (cost - 5.0).max(0.0));
        let mut on = AdvancedAi::new();
        on.enable_projects_snipe_multiplier_great_people();
        let plan = on.assess(&g, 0);
        let project = crate::name!("campus_research_grants");
        assert_eq!(
            on.project_snipes_multiplier_gp_bonus(&g, 0, cap, &project, &plan, 4.0, -10_000.0),
            0.0,
            "must never override a forbidden project"
        );
        assert_eq!(
            on.project_snipes_multiplier_gp_bonus(&g, 0, cap, &project, &plan, 25.0, 200.0),
            0.0,
            "must never snipe with a 25-turn slow city"
        );
    }
}
