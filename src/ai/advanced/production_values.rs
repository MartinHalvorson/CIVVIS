//! Production values: what the controller's production pick is worth, and
//! the queue redirects that override it.
//!
//! The values `production_value` reads: `strategic_wonder_value`,
//! `district_project_value` with its Great-Person-race checks and
//! first-building debt, and `support_unit_value`. Then the defensive items:
//! outer-defence repair, pre-emptive major-war defence, and the Campus that
//! finishes before a slow defender. The queue redirects for an unsafe city
//! and for a widespread amenity crisis, the reserved entertainment path,
//! and `emergency_city_defense_purchase`.
//!
//! Moved verbatim out of the one `impl AdvancedAi` block in `advanced.rs`
//! (2026-11-05). Methods the rest of the controller calls are `pub(super)`;
//! the code is otherwise unchanged. `production_value` and
//! `advanced_production` themselves stay in `advanced.rs` for now because
//! an open PR edits them.

use super::*;
use crate::shared_sort::SharedSort;

mod capital_sortie;
mod garrison_firepower;
mod native_paid_garrison;
mod strategic_wonders;

impl AdvancedAi {
    pub(super) fn culture_preserves_resort_site(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        district: Name,
        pos: Pos,
    ) -> bool {
        self.culture_releases_science_claims(g, pid)
            && BasicAi::culture_resort_site_is_displaced(
                g,
                cid,
                district,
                pos,
                &g.district_sites(cid, district),
            )
    }

    /// ★★★★★ THE WONDERS THE CHOSEN VICTORY ACTUALLY NEEDS.
    ///
    /// Worked backwards from the win condition rather than forwards from the
    /// build menu. The `Item::Wonder` arm of `production_value` prices a
    /// wonder's yields, housing, Amenities, great-work slots and great-person
    /// points — and **nothing in `spec.effects`**, which is where every wonder
    /// that decides a victory keeps its payload. The `Item::Building` arm has
    /// priced `effects` since it was written; the wonder arm never did.
    ///
    /// The consequence is not a mispricing, it is a refusal. `lane_opens` is
    /// true only for a Culture plan, a Score target, or an untargeted Egypt or
    /// China, so every other agent takes the `-10_000` sentinel on every
    /// wonder in the game. Read the data against that:
    ///
    /// * `DIPLOMATIC_VICTORY_POINTS` is 20, and three wonders grant seven of
    ///   them outright — Statue of Liberty 4, Mahabodhi Temple 2, Potala
    ///   Palace 1. **Thirty-five percent of a diplomatic victory sits in the
    ///   build menu and the Diplomacy-targeted agent may not touch it**, while
    ///   `docs/CIV6_LADDER.md`'s census of 199 terminal host events has a
    ///   rival taking that same lane 41 times — the single largest way this
    ///   project loses a live game.
    /// * Science is the lane `victory_eval` completes least often, and Oxford
    ///   University (+20% city science, two free techs), Amundsen-Scott (+20%
    ///   empire science, +10% empire production) and Ruhr Valley (+20% city
    ///   production, which is what the space projects are actually made of)
    ///   are refused by the same line.
    ///
    /// So this prices `spec.effects` **in the lane's own currency**, and the
    /// caller opens a lane when the answer clears `STRATEGIC_WONDER_MIN_VALUE`.
    /// Two pricing rules, no third:
    ///
    /// 1. **A discrete victory currency is priced as its share of the win.**
    ///    `STRATEGIC_WONDER_VICTORY_VALUE` is what finishing the game is worth
    ///    in these units, so a diplomatic victory point is a twentieth of it
    ///    and a free tech is one tech of the tree. Nothing is invented: the
    ///    denominators are the engine's own victory constants.
    /// 2. **A rate effect is converted to the flat yield it is equivalent to**,
    ///    then run through the same `yield_value(..) * 45.0` the arm already
    ///    applies to `spec.yields`. A +20% science multiplier on a city making
    ///    30 science is worth exactly what `"science": 6` in the data would be
    ///    worth, so it is priced as that and needs no constant of its own.
    ///
    /// Rule 2 is why the value is city-specific and turn-specific: Oxford in
    /// the empire's research city and Oxford in a two-population border town
    /// are not the same build, and the arm as written could not tell them
    /// apart. It is also self-limiting — a multiplier on an empire that makes
    /// nothing prices at nothing, so a wrecked or infant empire keeps building
    /// what it needs instead of chasing a wonder it cannot use.
    ///
    /// ⚠ Deliberately NOT priced: an effect the lane does not need. A Religion
    /// plan gets nothing here for Oxford's beakers beyond what `spec.yields`
    /// already pays it. The point is to open a lane for the wonders that
    /// finish the game this agent is playing for — not to make every wonder
    /// attractive to everyone, which is the failure mode the `-10_000` line
    /// was protecting against and still protects against.
    pub(super) fn strategic_wonder_value(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        spec: &crate::rules::WonderSpec,
        lane: GrandStrategy,
    ) -> f64 {
        // One memo for the whole sweep; see `Game::query_memo`.
        let _memo = g.query_memo();
        let effect = |key: &str| spec.effects.get(key).copied().unwrap_or(0.0);
        // ⚠ NOTHING IS READ OFF THE BOARD UNTIL AN EFFECT ASKS FOR IT. This
        // runs inside `production_value`, which `take_turn` calls once per
        // legal item per city per turn and which the profile puts at ~95% of
        // the main thread. Fifty of the fifty-three wonders name none of the
        // rate effects below, and an empire sweep for each of them would be
        // cubic in city count for an answer of zero. `scaled` is the only
        // gate: no effect, no yield read.
        let scaled = |key: &str, amount: &mut f64, of: &dyn Fn() -> f64| {
            let pct = effect(key);
            if pct != 0.0 {
                *amount += pct / 100.0 * of();
            }
        };
        let city_yields = || g.city_yields(cid);
        let empire_yield = |pick: fn(&crate::rules::Yields) -> f64| -> f64 {
            g.player_city_ids(pid)
                .into_iter()
                .map(|other| pick(&g.city_yields(other)))
                .sum()
        };
        // Rule 1's denominators, all of them the engine's own.
        let victory_point =
            STRATEGIC_WONDER_VICTORY_VALUE / crate::game::DIPLOMATIC_VICTORY_POINTS.max(1) as f64;
        let tech = STRATEGIC_WONDER_VICTORY_VALUE / g.rules.techs.len().max(1) as f64;
        let civic = STRATEGIC_WONDER_VICTORY_VALUE / g.rules.civics.len().max(1) as f64;
        // Rule 2: a percentage becomes the flat yield it is equivalent to, so
        // the arm's existing `yield_value(..) * 45.0` prices it unchanged.
        let mut equivalent = crate::rules::Yields::default();
        // Rule 1 and the reused unit valuations accumulate here instead.
        let mut direct = 0.0;

        match lane {
            // ──────────────────────────────────────────────────────────────
            // Diplomacy. Twenty points win, and seven of them are wonders.
            // Envoys and favour are the indirect route to the same counter: a
            // suzerainty is votes in the Congress, and the Congress is where
            // the other thirteen come from.
            GrandStrategy::Diplomacy => {
                direct += effect("diplomatic_victory_points") * victory_point;
                // The Building arm pays 300 an envoy in this lane; the same
                // envoy bought by a wonder is the same envoy.
                direct += effect("envoys") * DIPLOMATIC_ENVOY_PRODUCTION_VALUE;
                let envoys_per_wonder = effect("envoys_per_wonder");
                if envoys_per_wonder != 0.0 {
                    let mut own_wonders = 0.0;
                    g.cities.with_ids_for_owner(pid, |cids| {
                        for cid in cids {
                            own_wonders += g.cities[cid].wonders.len() as f64;
                        }
                    });
                    direct += envoys_per_wonder * DIPLOMATIC_ENVOY_PRODUCTION_VALUE * own_wonders;
                }
                // Orszaghaz doubles the favour every suzerainty pays, which is
                // worth what the suzerainties are — nothing at none held.
                let suzerain_favor_pct = effect("suzerain_diplomatic_favor_pct");
                if suzerain_favor_pct != 0.0 {
                    let suzerainties = g
                        .players
                        .iter()
                        .filter(|minor| {
                            minor.is_city_state() && g.suzerain_of(minor.id) == Some(pid)
                        })
                        .count() as f64;
                    direct += suzerain_favor_pct / 100.0
                        * DIPLOMATIC_ENVOY_PRODUCTION_VALUE
                        * suzerainties;
                }
                direct += effect("diplomatic_policy_slots") * STRATEGIC_WONDER_POLICY_SLOT;
            }
            // ──────────────────────────────────────────────────────────────
            // Science. Beakers to reach the techs, and production to build the
            // projects the space race is actually made of.
            GrandStrategy::Science => {
                scaled("city_science_pct", &mut equivalent.science, &|| {
                    city_yields().science
                });
                scaled("empire_science_pct", &mut equivalent.science, &|| {
                    empire_yield(|yields| yields.science)
                });
                scaled("city_production_pct", &mut equivalent.production, &|| {
                    city_yields().production
                });
                scaled("empire_production_pct", &mut equivalent.production, &|| {
                    empire_yield(|yields| yields.production)
                });
                Self::add_science_tile_wonder_yields(g, pid, cid, spec, &mut equivalent);
                equivalent.science += effect("incoming_route_city_science");
                direct += effect("free_random_techs") * tech;
                // The Great Library boosts every unresearched ancient and
                // classical tech at half a tech each, so it is worth what is
                // left of that half of the tree and nothing once it is done.
                direct += if effect("ancient_classical_tech_boosts") > 0.0 {
                    let unresearched = g
                        .rules
                        .techs
                        .iter()
                        .filter(|(name, node)| {
                            node.era <= 1 && !g.players[pid].techs.contains(*name)
                        })
                        .count() as f64;
                    unresearched * tech * 0.5
                } else {
                    0.0
                };
            }
            // ──────────────────────────────────────────────────────────────
            // Culture. The win is foreign tourists, and tourism multipliers
            // are the only place in the build menu they arrive in bulk.
            GrandStrategy::Culture => {
                scaled("city_culture_pct", &mut equivalent.culture, &|| {
                    city_yields().culture
                });
                let multiplied = (effect("seaside_resort_tourism_pct")
                    + effect("city_improvement_park_tourism_pct")
                    + effect("city_religious_tourism_pct"))
                    / 100.0
                    + (effect("religious_tourism_unreduced") + effect("renewable_power_tourism"))
                        * 0.25;
                if multiplied != 0.0 {
                    direct += multiplied * g.tourism_per_turn(pid) * STRATEGIC_WONDER_TOURISM_RATE;
                }
                // Appeal is what the seaside resorts and national parks those
                // multipliers act on are made of, so it is priced through the
                // same rate at a quarter weight — it buys the ground, not the
                // tourists.
                let appeal = effect("empire_appeal");
                if appeal != 0.0 || effect("city_appeal") != 0.0 {
                    direct += (appeal * g.player_city_ids(pid).len() as f64
                        + effect("city_appeal"))
                        * STRATEGIC_WONDER_TOURISM_RATE
                        * 0.25;
                }
                direct += effect("free_random_civics") * civic;
            }
            // ──────────────────────────────────────────────────────────────
            // Religion. The win is converted cities; converted cities are
            // Apostles reaching them. Faith is the fuel, charges are the reach.
            GrandStrategy::Religion => {
                scaled("city_faith_pct", &mut equivalent.faith, &|| {
                    city_yields().faith
                });
                equivalent.faith += effect("regional_faith");
                direct += (effect("apostles")
                    + effect("gurus")
                    + effect("religious_spread_charges")
                    + if g.wonder_grants_promotion(spec, "martyr") {
                        1.0
                    } else {
                        0.0
                    })
                    * STRATEGIC_WONDER_FREE_UNIT;
                // Without a religion Kotoku-in brings no Monks.
                if g.faith_of_new_monks(pid, g.cities[&cid].pos).is_some() {
                    direct += effect("free_warrior_monks") * STRATEGIC_WONDER_FREE_UNIT * 0.5;
                }
                direct += effect("guru_purchase_discount_pct") / 100.0 * STRATEGIC_WONDER_FREE_UNIT;
                // A religion the agent does not have is a religious victory it
                // cannot start, so Stonehenge's Prophet is priced in the same
                // units as a diplomatic point. `spent_religion_founding_site`
                // in the caller already refuses it once the religion is
                // founded, and this agrees with it rather than restating it.
                direct += if g.players[pid].religion.is_none() {
                    effect("free_great_prophet") * victory_point
                } else {
                    0.0
                };
            }
            // ──────────────────────────────────────────────────────────────
            // ⚠⚠ CONQUEST IS DELIBERATELY EMPTY, AND IT WAS NOT AT FIRST.
            //
            // The Statue of Zeus' seven free units, the Terracotta Army's
            // promotion of everything standing and the Venetian Arsenal's
            // second hull are the only wonders in the table that put units on
            // the map, so pricing them for this lane looked obvious. Measured,
            // it cost the lane two games in eight: `victory_eval --target all
            // --games 8 --players 6 --turns 250 --speed online --start-seed
            // 21000000` completed domination 1/8 with the arm and 3/8 with
            // `--without strategic-wonders`, and both losses ended on the
            // turn-250 tally instead of on a capital.
            //
            // Small, but it agrees with the mechanism and with this file's
            // own record. A domination victory is not bought in the build
            // menu: it is every rival capital, and the production a wonder
            // takes is the production that was going to take one. The
            // Statue of Zeus' Archers are a classical army arriving in the
            // classical era, worth less than the medieval units the same 400
            // production buys; the Terracotta Army promotes an army the
            // empire already has rather than making it larger. Compare the
            // 2026-08-14 war-half removal, which paid +38 Elo for spending
            // *less* production on fighting — the same trade read the other
            // way round.
            //
            // The four lanes below it are not this shape. Seven of a
            // diplomatic victory's twenty points ARE wonders; a culture
            // victory's tourists arrive nowhere else in bulk. Where a wonder
            // carries the win condition it is priced, and where it merely
            // helps the army it is not.
            GrandStrategy::Conquest => {}
            // Expansion carries the Score target, whose wonders are already
            // priced by the tally itself; Recovery never opens the lane.
            GrandStrategy::Expansion | GrandStrategy::Recovery => {}
        }

        direct +=
            self.add_cross_lane_strategic_wonder_effects(g, pid, cid, spec, lane, &mut equivalent);

        self.yield_value(equivalent, lane) * 45.0 + direct
    }

    /// Whether an opening Great-Person project is one of the few forcing
    /// cases worth production before ordinary infrastructure is in place.
    fn early_project_race_exception(g: &Game, pid: usize, awards: &BTreeMap<String, f64>) -> bool {
        // A religion is a finite opening race. Holy Site Prayers stays live
        // while a Prophet can still be earned, even when a single completion
        // is not enough to claim one immediately.
        if awards
            .get("prophet")
            .is_some_and(|award| *award > f64::EPSILON)
            && g.players[pid].religion.is_none()
            && g.great_person_class_earnable(pid, "prophet")
            && g.great_person_class_offered_now(pid, "prophet")
            && g.live_great_person_offer_blocker(pid, "prophet").is_none()
        {
            return true;
        }

        let Some(award) = awards
            .get("scientist")
            .copied()
            .filter(|award| *award > f64::EPSILON)
        else {
            return false;
        };
        if !g.great_person_class_earnable(pid, "scientist")
            || !g.great_person_class_offered_now(pid, "scientist")
            || g.live_great_person_offer_blocker(pid, "scientist")
                .is_some()
        {
            return false;
        }
        // An early Scientist is worth an opening diversion only when their
        // effect compounds broadly (free/scaled science infrastructure) or
        // supplies at least three Eureka boosts. This admits the Aryabhata /
        // Hypatia class without spending a project merely to clutch Euclid.
        let high_impact =
            if let Some(affinity) = Self::science_live_great_person_affinity(g, pid, "scientist") {
                affinity >= 2.3
            } else {
                let Some((_, scientist)) = g.current_great_person("scientist") else {
                    return false;
                };
                [
                    "free_library",
                    "free_university",
                    "libraries_science",
                    "universities_science",
                    "research_labs_science",
                ]
                .into_iter()
                .any(|effect| {
                    scientist
                        .effects
                        .get(effect)
                        .is_some_and(|value| *value > 0.0)
                }) || scientist
                    .effects
                    .get("tech_boosts")
                    .is_some_and(|boosts| *boosts >= 3.0)
            };
        if !high_impact {
            return false;
        }
        let cost = g.gp_cost(pid, "scientist");
        let mine = g.players[pid].gpp.get("scientist").copied().unwrap_or(0.0);
        mine < cost && mine + award + f64::EPSILON >= cost
    }

    /// Evaluate a repeatable district project as a bounded race move. The
    /// ongoing conversion is valued over the actual build horizon, while the
    /// completion award is priced against the live global Great Person race.
    /// This is deliberately analogous to an engine's passed-pawn extension:
    /// a project receives a large tempo bonus only when completing it crosses
    /// a concrete threshold, rather than from a fixed name-based preference.
    pub(super) fn district_project_value(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        project: &str,
        plan: &StrategicPlan,
    ) -> f64 {
        // Once a current controller has crossed the shared specialization
        // boundary into its Science plan — or while any solvent non-Diplomacy
        // planning seat is temporarily in wartime Recovery — Commercial Hub
        // Investment spends mature city queues on Gold and Merchant points
        // instead of defense, Amenities, or lane development. Insolvent
        // Recovery plans, peaceful Recovery, and frozen rivals keep legacy
        // project choices.
        let wartime_recovery_solvent = self.plays_planning_rules()
            && plan.strategy == GrandStrategy::Recovery
            && g.at_war_with_a_major(pid)
            && self.active_victory_target(g) != Some(VictoryTarget::Diplomacy)
            && ((g.players[pid].gold >= 100.0 && g.players[pid].gold_per_turn >= 0.0)
                || g.players[pid].gold >= 250.0);
        if project == "commercial_hub_investment"
            && (wartime_recovery_solvent
                || (self.victory_planning
                    && Self::victory_specialization_active(g)
                    && self.active_victory_target(g) == Some(VictoryTarget::Science)
                    && plan.strategy == GrandStrategy::Science))
        {
            return -10_000.0;
        }
        // Under planning rules, a Domination/Conquest or Science seat with no
        // founded Religion and no Great Prophets remaining must not burn city
        // production on Holy Site Prayers.
        if self.plays_planning_rules()
            && project == "holy_site_prayers"
            && g.players[pid].religion.is_none()
            && g.religions_founded() >= g.max_religions()
            && (matches!(
                self.active_victory_target(g),
                Some(VictoryTarget::Domination | VictoryTarget::Science)
            ) || plan.strategy == GrandStrategy::Conquest)
        {
            return -10_000.0;
        }
        let spec = &g.rules.projects[project];
        let city = &g.cities[&cid];
        let production = g.city_yields(cid).production.max(1.0);
        let item = Item::Project {
            project: Name::new(project),
        };
        let turns = g.item_remaining_cost_for_city(pid, cid, &item) / production;
        let threatened = plan.threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4);
        let denominator = 7.0 + turns.max(1.0);

        let mut ongoing = Yields::default();
        for (kind, percent) in &spec.ongoing_yields {
            let amount = production * percent / 100.0;
            match kind.as_str() {
                "food" => ongoing.food += amount,
                "production" => ongoing.production += amount,
                "gold" => ongoing.gold += amount,
                "science" => ongoing.science += amount,
                "culture" => ongoing.culture += amount,
                "faith" => ongoing.faith += amount,
                _ => {}
            }
        }
        let horizon = turns.clamp(1.0, 16.0);
        // Keep the science-drive's Campus Research Grants credit inside this
        // routine, before the early-project and building-debt caps below. A
        // project bonus added after those caps would recreate the exact
        // overhang the caps were introduced to prevent.
        let mut value = self.yield_value(ongoing, plan.strategy) * horizon * 4.0
            + self.science_drive_production_bonus(g, pid, cid, &item)
            + self.critical_path_project_adjustment(g, pid, cid, project, plan, threatened);

        let gpp_awards = g.project_completion_gpp_awards(pid, project);
        let great_person_lane = if wartime_recovery_solvent {
            self.active_victory_target(g)
                .map(VictoryTarget::strategy)
                .or_else(|| self.raced_target().map(VictoryTarget::strategy))
                .unwrap_or(GrandStrategy::Science)
        } else {
            self.great_person_lane(g, pid, plan)
        };
        let repeatable_gpp_project = spec.repeatable && !spec.completion_gpp.is_empty();
        let named_race_exception = Self::early_project_race_exception(g, pid, &gpp_awards);
        let early_gpp_project_restrained = repeatable_gpp_project
            && !named_race_exception
            && (self.early_project_restraint
                && g.turn < g.standard_duration(EARLY_PROJECT_RESTRAINT_STANDARD_TURNS));
        let host_competition_gpp_scores = [
            (
                "EMERGENCY_WORLDS_FAIR",
                Self::host_competition_gpp_score(&gpp_awards, "EMERGENCY_WORLDS_FAIR"),
            ),
            (
                "EMERGENCY_NOBEL_PRIZE_LITERATURE",
                Self::host_competition_gpp_score(&gpp_awards, "EMERGENCY_NOBEL_PRIZE_LITERATURE"),
            ),
            (
                "EMERGENCY_NOBEL_PRIZE_PHYSICS",
                Self::host_competition_gpp_score(&gpp_awards, "EMERGENCY_NOBEL_PRIZE_PHYSICS"),
            ),
        ];
        // See `lane_great_people`: which Great Person class this project's
        // points are worth chasing is a question about the race, not about the
        // settling posture, and this arm runs in every city every turn —
        // unlike patronage, which needs a bank the opening rarely has. Hoisted
        // out of the loop: `raced_lane` short-circuits on any plan that is not
        // `Expansion`, but `victory_focus` behind it is an empire-wide sweep
        // and this is `production_value`'s hot path.
        for (kind, award) in gpp_awards {
            // Patronage outcome B can set this class's completion award to
            // zero. Ongoing yield conversion may still justify the project,
            // but a disabled class has no race tempo to extend.
            if award <= f64::EPSILON {
                continue;
            }
            // A class race is not necessarily a usable named offer. Firaxis can
            // offer Hildegard of Bingen as a Scientist to an empire with no Holy
            // Site, or Mary Leakey to one with no Theater. The live mirror carries
            // that hard prerequisite separately from this simulator's generic
            // class model; once it says the current offer cannot activate, GPP has
            // no race tempo to extend. Ongoing project yields remain above.
            if g.live_great_person_offer_blocker(pid, &kind).is_some() {
                continue;
            }
            let class_affinity: f64 = match (great_person_lane, kind.as_str()) {
                (GrandStrategy::Science, "scientist") => 2.5,
                (GrandStrategy::Culture, "writer" | "artist" | "musician") => 2.6,
                (GrandStrategy::Religion, "prophet") if g.players[pid].religion.is_none() => 2.8,
                (GrandStrategy::Diplomacy, "merchant") => 2.0,
                (GrandStrategy::Conquest, "general" | "admiral") => 2.3,
                (GrandStrategy::Expansion | GrandStrategy::Recovery, "engineer" | "merchant") => {
                    1.8
                }
                (GrandStrategy::Science | GrandStrategy::Culture, "engineer") => 1.6,
                (_, "prophet") if g.players[pid].religion.is_some() => 0.15,
                _ => 0.85,
            };
            let mut affinity = if great_person_lane == GrandStrategy::Science {
                Self::science_live_great_person_affinity(g, pid, &kind).unwrap_or(class_affinity)
            } else {
                class_affinity
            };
            let work = match kind.as_str() {
                "writer" => Some("writing"),
                "artist" => Some("art"),
                "musician" => Some("music"),
                _ => None,
            };
            if work.is_some_and(|work| !g.can_house_additional_great_work(pid, work)) {
                affinity *= 0.20;
            }

            let cost = g.gp_cost(pid, &kind).max(1.0);
            let mine = g.players[pid].gpp.get(&kind).copied().unwrap_or(0.0);
            let rival = g
                .players
                .iter()
                .filter(|player| player.id != pid && player.alive && player.is_major())
                .map(|player| player.gpp.get(&kind).copied().unwrap_or(0.0))
                .fold(0.0_f64, f64::max);
            let useful = award.min((cost - mine).max(0.0));
            value += useful * (5.0 + 5.0 * affinity);
            value += (rival / cost).clamp(0.0, 1.0) * 150.0 * affinity;
            if mine + award + f64::EPSILON >= cost && mine < cost {
                value += 620.0 * affinity;
            }
            if rival > mine && mine + award > rival {
                value += 240.0 * affinity;
            }
        }

        if spec.full_power_while_active {
            let deficit = (g.city_power_demand(city) - g.city_power_supply(city)).max(0.0);
            value += deficit * 55.0 * denominator;
        }

        if project == "bread_and_circuses" {
            value += Self::loyalty_project_worth(g, pid, city, spec, horizon);
        }

        // A project may exploit completed infrastructure, but should not
        // indefinitely postpone the first building in the district that
        // enables it. This is the economic equivalent of a quiet-move pruning
        // guard: search the forcing race only after basic development exists.
        if let Some(district) = spec.district {
            let family = g.district_family(district);
            let has_family_building = city.buildings.iter().any(|building| {
                g.rules.buildings[building]
                    .district
                    .is_some_and(|built| g.district_family(built) == family)
            });
            if !has_family_building
                && g.rules.buildings.values().any(|building| {
                    building.buildable
                        && building
                            .district
                            .is_some_and(|built| g.district_family(built) == family)
                })
            {
                value -= 420.0;
            }
        }
        if threatened {
            value -= 360.0;
        }
        // A generic early Great-Person project is a tempo loss against the
        // city needs it postpones. Keep the rare Prophet and high-impact
        // Scientist races above, plus emergencies/competitions priced outside
        // this routine, as the forcing exceptions.
        if early_gpp_project_restrained {
            value = value.min(EARLY_GPP_PROJECT_FALLBACK_CAP);
        }
        // ★★★★ THE CHEAP HALF OF A RESEARCH CITY BEFORE THE RACE IN IT. See
        // `buildings_before_projects`.
        // A named Science seat must not let a cheap Commercial Hub Investment
        // (or any other repeatable project) outrank an available Library,
        // University, Research Lab or Workshop merely because the deployment
        // ledger withheld this independently screenable treatment. Every
        // named lane likewise holds a Factory or plant behind the productive
        // city's own Industrial Zone before it spends the queue on a
        // repeatable project. Adaptive seats retain the independently
        // screenable opt-ins.
        let research_project_guard = self.buildings_before_projects
            || (self.phase_specialization_active(g)
                && self.active_victory_target(g) == Some(VictoryTarget::Science));
        // A named victory target's Workshop/Factory/power chain is a
        // production contract in its own right, even in Culture, Religion,
        // Diplomacy, Domination, or Score.
        let industrial_project_guard = self.active_victory_target(g).is_some();
        if (research_project_guard || industrial_project_guard) && spec.repeatable {
            let waiting_for = BUILDINGS_BEFORE_PROJECTS
                .iter()
                .take(if research_project_guard {
                    BUILDINGS_BEFORE_PROJECTS.len()
                } else {
                    0
                })
                .chain(CULTURE_BUILDINGS_BEFORE_PROJECTS.iter().take(
                    if research_project_guard && self.culture_building_debt {
                        CULTURE_BUILDINGS_BEFORE_PROJECTS.len()
                    } else {
                        0
                    },
                ))
                // See `industrial_production_foundation`: the Factory and the plant wait
                // in the same line as the Workshop. Every named lane has the
                // production-foundation contract even if the ledger withholds
                // the adaptive opt-in.
                .chain(INDUSTRIAL_BUILDINGS_BEFORE_PROJECTS.iter().take(
                    if industrial_project_guard {
                        INDUSTRIAL_BUILDINGS_BEFORE_PROJECTS.len()
                    } else {
                        0
                    },
                ));
            let owed = waiting_for.into_iter().any(|building| {
                let bname = Name::new(building);
                !city.buildings.contains(&bname)
                    && g.rules.buildings.contains_key(bname)
                    && g.can_produce(pid, cid, &Item::Building { building: bname })
            });
            if owed {
                value = value.min(PROJECT_BEHIND_BUILDINGS_CAP);
            }
        }
        // Firaxis scores these competitions from the completion awards above:
        // World Fair accepts every GPP class, Nobel Literature accepts the
        // culture classes, and Nobel Physics accepts the STEM classes. This
        // immediate host payoff must remain outside the normal "build the
        // Library first" cap: a competition that ends before the building is
        // complete cannot be resumed later.
        let skip_host_competition = self.plays_planning_rules()
            && (plan.strategy == GrandStrategy::Recovery
                || plan.threatened_city == Some(cid)
                || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4));
        let competition_bonus = if skip_host_competition {
            0.0
        } else {
            host_competition_gpp_scores
                .into_iter()
                .map(|(kind, score)| self.host_competition_score_value(g, pid, kind, score, turns))
                .sum::<f64>()
        };
        if self.plays_planning_rules()
            && project == "theater_square_festival"
            && competition_bonus <= 0.0
        {
            // A Festival pays points of three classes, and those of a class
            // with a creator waiting are wasted. One already begun is finished.
            let festival = Item::Project {
                project: Name::new(project),
            };
            let wasted = Self::homeless_great_work_needs(g, pid)
                .into_iter()
                .filter(|waiting| *waiting > 0)
                .count();
            if wasted >= 2 && g.item_invested_production(cid, &festival) <= 0.0 {
                return -10_000.0;
            }
        }
        // A solvent planning Science seat temporarily in Recovery must not
        // spend its Campus/Industrial-Zone cities running Commercial Hub
        // Investment for turns on end instead of units, labs, factories, or
        // Campus Research Grants. Keep the score strictly above the hard veto
        // floor so truly idle fallback cities and Recovery contracts stay intact.
        if self.plays_planning_rules()
            && Self::victory_specialization_active(g)
            && self.active_victory_target(g) == Some(VictoryTarget::Science)
            && plan.strategy == GrandStrategy::Recovery
            && project == "commercial_hub_investment"
            && competition_bonus <= 0.0
            && g.players[pid].gold >= 150.0
            && g.players[pid].gold_per_turn >= 0.0
            && (g.city_has_district_family(city, crate::name!("campus"))
                || g.city_has_district_family(city, crate::name!("industrial_zone")))
        {
            value = value.min(PROJECT_BEHIND_BUILDINGS_CAP) * 0.25;
        }
        value + competition_bonus
    }

    /// Count homeless Great Writers, Great Artists, and Great Musicians
    /// (`[writing, art, music]`) that currently cannot activate for lack of
    /// reachable Great Work slots.
    pub(super) fn homeless_great_work_needs(g: &Game, pid: usize) -> [usize; 3] {
        let player = &g.players[pid];
        let mut needs = [0usize; 3];
        for need in &player.live_great_person_activation_needs {
            if need.required_great_work.is_some() {
                continue;
            }
            match need.kind.as_str() {
                "writer" => needs[0] += 1,
                "artist" => needs[1] += 1,
                "musician" => needs[2] += 1,
                _ => {}
            }
        }
        if needs == [0, 0, 0] && !player.gpp.is_empty() {
            for (idx, (gp_kind, work_kind)) in [
                ("writer", "writing"),
                ("artist", "art"),
                ("musician", "music"),
            ]
            .into_iter()
            .enumerate()
            {
                let points = player.gpp.get(gp_kind).copied().unwrap_or(0.0);
                if points > 0.0
                    && points + f64::EPSILON >= g.gp_cost(pid, gp_kind)
                    && !g.can_house_additional_great_work(pid, work_kind)
                {
                    needs[idx] += 1;
                }
            }
        }
        needs
    }

    /// The homeless creators nothing under way will house, seen from `cid`: a
    /// Musician waits for Radio, since no Theater Square building has a music
    /// slot before it, and a slot building at the head of another city's queue
    /// takes as many as it has slots.
    pub(super) fn unserved_great_work_needs(g: &Game, pid: usize, cid: u32) -> [usize; 3] {
        let mut needs = Self::homeless_great_work_needs(g, pid);
        if !g.players[pid].techs.contains(&crate::name!("radio")) {
            needs[2] = 0;
        }
        if needs == [0, 0, 0] {
            return needs;
        }
        for other in g.player_city_ids(pid) {
            let Some(Item::Building { building }) = g.cities[&other].queue.first() else {
                continue;
            };
            if other == cid {
                continue;
            }
            for (slot, &count) in &g.rules.buildings[building].great_work_slots {
                let class = match slot.as_str() {
                    "writing" => 0,
                    "art" | "religious_art" => 1,
                    "music" => 2,
                    _ => continue,
                };
                needs[class] = needs[class].saturating_sub(count.max(0) as usize);
            }
        }
        needs
    }

    /// Whether some city other than `cid` stands ready for the museum an Artist
    /// waits for, or is building the Amphitheater before it.
    fn museum_stage_ready_elsewhere(g: &Game, pid: usize, cid: u32) -> bool {
        let amphitheater = crate::name!("amphitheater");
        g.player_city_ids(pid).into_iter().any(|other| {
            let city = &g.cities[&other];
            let has = |family: Name| {
                city.buildings
                    .iter()
                    .any(|built| g.building_is_family(*built, family))
            };
            other != cid
                && g.city_has_district_family(city, crate::name!("theater_square"))
                && !has(crate::name!("art_museum"))
                && !has(crate::name!("archaeological_museum"))
                && (has(amphitheater)
                    || matches!(city.queue.first(), Some(Item::Building { building })
                        if g.building_is_family(*building, amphitheater)))
        })
    }

    /// How many Great Work slots `spec` opens in `cid` that match an unserved
    /// Great Writer, Artist, or Musician (`[writing, art, music]`), and whether
    /// `building` is an intermediate Theater Square prerequisite rung needed to
    /// unlock that creator's slot building: only while no other city has it.
    pub(super) fn homeless_great_work_building_match(
        g: &Game,
        pid: usize,
        cid: u32,
        building: Name,
        spec: &crate::rules::BuildingSpec,
        homeless: [usize; 3],
    ) -> (usize, bool) {
        if homeless[0] + homeless[1] + homeless[2] == 0 {
            return (0, false);
        }
        let mut matching_slots = 0usize;
        for (slot_kind, &count) in &spec.great_work_slots {
            if count <= 0 {
                continue;
            }
            let matches = match slot_kind.as_str() {
                "writing" => homeless[0] > 0,
                "art" | "religious_art" => homeless[1] > 0,
                "music" => homeless[2] > 0,
                "any" => true,
                _ => false,
            };
            if matches {
                matching_slots += count as usize;
            }
        }
        if matching_slots > 0 {
            return (matching_slots, false);
        }
        let amphitheater = g.building_is_family(building, crate::name!("amphitheater"));
        let museum = g.building_is_family(building, crate::name!("art_museum"));
        let prereq =
            (amphitheater && homeless[1] > 0 && !Self::museum_stage_ready_elsewhere(g, pid, cid))
                || ((amphitheater || museum)
                    && homeless[2] > 0
                    && BasicAi::live_great_person_work_stage_needed(g, pid, "music", "art_museum"));
        (0, prereq)
    }

    /// Strategic bonus for starting another Theater Square in `cid` when
    /// more Great Writers, Artists, or Musicians are stranded than the standing
    /// Theater Squares still have slot buildings to raise and the queued ones
    /// will bring.
    pub(super) fn homeless_theater_square_bonus(g: &Game, pid: usize, cid: u32) -> f64 {
        let homeless = Self::unserved_great_work_needs(g, pid, cid);
        let total = homeless[0] + homeless[1] + homeless[2];
        if total == 0 {
            return 0.0;
        }
        let mut coming = 0usize;
        for other_cid in g.player_city_ids(pid) {
            let other = &g.cities[&other_cid];
            if other_cid != cid
                && other.queue.iter().any(|item| {
                    matches!(
                        item,
                        Item::District { district, .. }
                            if g.district_family(*district) == crate::name!("theater_square")
                    )
                })
            {
                coming += 1;
            }
            if !g.city_has_district_family(other, crate::name!("theater_square")) {
                continue;
            }
            let lacks_family = |family: Name| {
                !other
                    .buildings
                    .iter()
                    .any(|built| g.building_is_family(*built, family))
            };
            coming += usize::from(homeless[0] > 0 && lacks_family(crate::name!("amphitheater")))
                + usize::from(
                    homeless[1] > 0
                        && lacks_family(crate::name!("art_museum"))
                        && lacks_family(crate::name!("archaeological_museum")),
                )
                + usize::from(homeless[2] > 0 && lacks_family(crate::name!("broadcast_center")));
        }
        if coming >= total {
            return 0.0;
        }
        520.0 + (total.saturating_sub(1).min(3) as f64) * 100.0
    }

    /// What Bread and Circuses is worth to `city`: the loyalty it saves there.
    ///
    /// A city at full loyalty that loses none has nothing to save, whoever its
    /// neighbours are. It was credited with the 20 points on completion, which
    /// stop at 100, and with every foreign Citizen in reach, those of
    /// city-states included, though they press on nobody. Three computer seats
    /// in each of three live games of 2026-12-24 put 17% of their production
    /// from turn 70 into it, 806 runs, and in all but 8 of the 4,342 city-turns
    /// that offered it the city stood at 100 and was not falling.
    fn loyalty_project_worth(
        g: &Game,
        pid: usize,
        city: &crate::game::City,
        spec: &crate::rules::ProjectSpec,
        horizon: f64,
    ) -> f64 {
        let need = (100.0 - city.loyalty).max(0.0);
        let falling = (-g.city_loyalty_per_turn(city)).max(0.0);
        if BasicAi::loyalty_is_safe(g, city) {
            return -260.0;
        }
        let foreign_pressure = g
            .cities
            .values()
            .filter(|other| {
                let owner = &g.players[other.owner];
                other.owner != pid
                    && owner.is_major()
                    && !g.same_team(pid, other.owner)
                    && g.alliance_with(pid, other.owner)
                        .is_none_or(|alliance| alliance.kind != "cultural")
            })
            .filter_map(|other| {
                let distance = g.wdist(city.pos, other.pos);
                (distance <= 9).then_some(other.pop.max(1) as f64 * (10 - distance) as f64 / 10.0)
            })
            .sum::<f64>();
        let on_completion = spec
            .effects
            .get("completion_loyalty")
            .copied()
            .unwrap_or(0.0)
            .min(need + falling * horizon);
        need * 8.0 + foreign_pressure * horizon * 7.0 + on_completion * 7.0
    }

    /// Firaxis's EmergencyScoreSources award one score per Great Person point:
    /// every class at the World's Fair, culture classes for Nobel Literature,
    /// and STEM classes for Nobel Physics. Nobel Peace instead scores Favor,
    /// so a production project's GPP award must not invent a score there.
    fn host_competition_gpp_score(gpp_awards: &BTreeMap<String, f64>, kind: &str) -> f64 {
        let score = |classes: &[&str]| {
            classes
                .iter()
                .filter_map(|class| gpp_awards.get(*class))
                .copied()
                .filter(|award| award.is_finite() && *award > f64::EPSILON)
                .sum()
        };
        match kind {
            "EMERGENCY_WORLDS_FAIR" => gpp_awards
                .values()
                .copied()
                .filter(|award| award.is_finite() && *award > f64::EPSILON)
                .sum(),
            "EMERGENCY_NOBEL_PRIZE_LITERATURE" => score(&["writer", "artist", "musician"]),
            "EMERGENCY_NOBEL_PRIZE_PHYSICS" => score(&["engineer", "merchant", "scientist"]),
            _ => 0.0,
        }
    }

    /// Spend Gold on the one thing that can still keep a besieged city alive
    /// before upgrades, patronage, or the ordinary strategic purchaser can
    /// compare it with development.
    ///
    /// The live garrison doctrine already identifies the exact immediate
    /// defense — Walls first, otherwise a land melee defender — and reclaims
    /// an unsafe production queue for it.  A completed purchase is faster
    /// than that queue.  In the live Rome siege at turn 136, however, the
    /// generic Gold evaluator chose a Builder in the capital at 171/200 city
    /// damage; the Pike and Shot it had just queued needed nine turns.  That
    /// is an emergency, not a normal reserve decision.
    ///
    /// This deliberately shares `garrison_under_fire` with the production
    /// response.  Frozen controllers leave that live-only flag false, so they
    /// return before enumerating a city, a threat, or a purchase menu.
    /// Best affordable land military defender offered in `purchases` for
    /// `city_id` in `currency_want` whose combat/ranged power is at least
    /// `min_power` (skipping recon units and formations). Prefers ranged
    /// defenders slightly (+3 tiebreak) since garrisoned shooters strike
    /// besiegers without taking counter-damage.
    pub(super) fn best_affordable_emergency_land_buy(
        g: &Game,
        purchases: &[Action],
        city_id: u32,
        currency_want: &str,
        min_power: f64,
    ) -> Option<(Action, Item)> {
        purchases
            .iter()
            .filter_map(|action| {
                let Action::Buy {
                    city,
                    unit,
                    formation,
                    currency,
                } = action
                else {
                    return None;
                };
                if *city != city_id || *formation != 0 || currency != currency_want {
                    return None;
                }
                let spec = g.rules.units.get(unit)?;
                if spec.class != "military"
                    || !matches!(spec.domain.as_deref(), None | Some("land"))
                    || spec.promotion_class == "recon"
                    || (spec.siege && !g.host_observed.is_empty())
                {
                    return None;
                }
                let ranged = spec.ranged_attack_strength();
                let power = spec.strength.max(ranged);
                if power <= 0.0 || power + f64::EPSILON < min_power {
                    return None;
                }
                let score = power + if ranged > 0.0 { 3.0 } else { 0.0 };
                Some((score, *unit, action.clone()))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0).then_with(|| b.1.cmp(&a.1)))
            .map(|(_, unit, action)| (action, Item::Unit { unit }))
    }

    pub(super) fn emergency_city_defense_purchase(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        // The native-emergency-purchase family supplements the live gate with
        // its selected native signal. Version two narrows that signal to fresh
        // damage corroborated by a visible legal attacker.
        if !self.base.garrison_under_fire && !self.native_emergency_purchase_on() {
            return false;
        }
        let emergency_fallback = self.plays_planning_rules();

        // One emergency-purchase option: the sort key (see the push below),
        // the city that would buy it, its name, and the item itself.
        type Candidate = ((i32, i32, i32, std::cmp::Reverse<u32>), u32, String, Item);
        let mut candidates: Vec<Candidate> = Vec::new();
        for city_id in g.player_city_ids(pid) {
            let Some(defence) = self
                .base
                .besieged_city_item(g, pid, city_id)
                .or_else(|| self.native_emergency_item(g, pid, city_id))
            else {
                continue;
            };
            let city = &g.cities[&city_id];
            let city_damage = CITY_MAX_HP.saturating_sub(city.hp);
            let wall_damage = g.city_max_wall_hp(city).saturating_sub(city.wall_hp);
            let combined_damage = city_damage.saturating_add(wall_damage);
            // A city already losing health is the first rescue; a known
            // threatened city then breaks ties ahead of a merely nearby raid.
            let rank = (
                city_damage,
                combined_damage,
                i32::from(plan.threatened_city == Some(city_id)),
                std::cmp::Reverse(city_id),
            );
            candidates.push((rank, city_id, city.name.clone(), defence));
        }

        if candidates.is_empty() || g.purchase_action_city_ids(pid).is_empty() {
            return false;
        }
        candidates.sort_by_key_shared(|candidate| std::cmp::Reverse(candidate.0));
        let Some((rank, action, city_name, defence)) =
            candidates
                .into_iter()
                .find_map(|(rank, city_id, city_name, defence)| {
                    let purchases = {
                        let _memo = g.query_memo();
                        let (mut menu, faith) = g.legal_purchase_actions_for_city(pid, city_id);
                        menu.extend(faith);
                        menu
                    };
                    // Walls are the right production answer, but the live Gold
                    // menu can exclude them.  A bleeding unwalled city must then
                    // buy the local land defender rather than abandon its only
                    // immediate rescue because the preferred queue item is not a
                    // purchase action.
                    let fallback_defender = matches!(
                        &defence,
                        Item::Building { building }
                            if g.rules.is_wall(*building)
                    )
                    .then(|| {
                        self.base
                            .best_military(g, pid, city_id, Some(false))
                            .map(|unit| Item::Unit {
                                unit: Name::new(&unit),
                            })
                    })
                    .flatten();
                    for selected in std::iter::once(defence).chain(fallback_defender) {
                        let action = purchases
                            .iter()
                            .find(|action| match (action, &selected) {
                                (
                                    Action::Buy {
                                        city,
                                        unit,
                                        formation,
                                        currency,
                                    },
                                    Item::Unit { unit: wanted },
                                ) => {
                                    *city == city_id
                                        && *formation == 0
                                        && currency == "gold"
                                        && unit == wanted
                                }
                                (
                                    Action::BuyBuilding {
                                        city,
                                        building,
                                        currency,
                                    },
                                    Item::Building { building: wanted },
                                ) => *city == city_id && currency == "gold" && building == wanted,
                                _ => false,
                            })
                            .cloned();
                        if let Some(action) = action {
                            return Some((rank, action, city_name, selected));
                        }
                    }
                    if emergency_fallback {
                        let (city_damage, _, _, _) = rank;
                        let best_power = self
                            .base
                            .best_military(g, pid, city_id, Some(false))
                            .and_then(|u| g.rules.units.get(u.as_str()))
                            .map(|s| s.strength.max(s.ranged_attack_strength()))
                            .unwrap_or(0.0);
                        let min_power = (best_power * 0.72).max(best_power - 12.0).max(0.0);
                        // Prefer Grand Master's Chapel Faith buys first so
                        // emergency defense never cannibalizes Gold reserves.
                        if let Some((action, selected)) = Self::best_affordable_emergency_land_buy(
                            g, &purchases, city_id, "faith", min_power,
                        ) {
                            return Some((rank, action, city_name, selected));
                        }
                        // Only spend Gold on a below-top-tier defender when the
                        // city itself is actively losing HP (`city_damage >= 40`)
                        // and the fallback unit is era-relevant (`min_power`).
                        if city_damage >= 40 {
                            if let Some((action, selected)) =
                                Self::best_affordable_emergency_land_buy(
                                    g, &purchases, city_id, "gold", min_power,
                                )
                            {
                                return Some((rank, action, city_name, selected));
                            }
                        }
                    }
                    None
                })
        else {
            return false;
        };
        let (city_damage, combined_damage, _, _) = rank;
        let before = g.players[pid].gold;
        if g.apply(pid, &action).is_err() {
            return false;
        }
        if self.journal().wants(crate::reasoning::Level::Decision) {
            let spent = (before - g.players[pid].gold).max(0.0);
            think!(self.journal(), Economy, Decision,
                "Buying emergency {} for {}", Self::plain_item(&defence), city_name;
                "{spent:.0} Gold defends a city with {city_damage} city and {combined_damage} combined health missing before ordinary purchases");
        }
        true
    }

    pub(super) fn support_unit_value(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        unit: &str,
        plan: &StrategicPlan,
        counts: &EmpireCounts,
    ) -> f64 {
        let spec = &g.rules.units[unit];
        if spec.class != "support" || unit == "military_engineer" {
            return -10_000.0;
        }
        if spec.anti_air_strength > 0.0 {
            let hostile_aircraft = g
                .units
                .values()
                .filter(|candidate| {
                    candidate.owner != pid
                        && g.is_at_war(pid, candidate.owner)
                        && g.rules.units[candidate.kind].domain.as_deref() == Some("air")
                })
                .count();
            let desired = hostile_aircraft.min(g.player_city_ids(pid).len().div_ceil(2).max(1));
            if desired == 0 || counts.air_defense >= desired {
                return -10_000.0;
            }
            let can_train = g.can_train(pid, cid);
            let best_available = g
                .rules
                .units
                .iter()
                .filter(|(name, candidate)| {
                    candidate.class == "support"
                        && candidate.anti_air_strength > 0.0
                        && can_train(**name)
                })
                .map(|(_, candidate)| candidate.anti_air_strength)
                .fold(0.0_f64, f64::max);
            if spec.anti_air_strength + 5.0 < best_available {
                return -2_000.0;
            }
            return 340.0
                + spec.anti_air_strength * 3.0
                + hostile_aircraft.min(4) as f64 * 65.0
                + desired.saturating_sub(counts.air_defense) as f64 * 90.0;
        }
        let existing_kinds: Vec<&str> = g
            .units
            .values()
            .filter(|candidate| candidate.owner == pid)
            .map(|candidate| candidate.kind.as_str())
            .chain(
                g.cities
                    .values()
                    .filter(|city| city.owner == pid && city.id != cid)
                    .filter_map(|city| match city.queue.first() {
                        Some(Item::Unit { unit }) => Some(unit.as_str()),
                        _ => None,
                    }),
            )
            .collect();
        let is_breach = matches!(unit, "battering_ram" | "siege_tower");
        let target_cities: Vec<_> = plan
            .target_city
            .and_then(|city| g.cities.get(&city))
            .into_iter()
            .chain(
                g.cities
                    .values()
                    .filter(|city| plan.target_city != Some(city.id)),
            )
            .filter(|city| city.wall_hp > 0 && g.is_at_war(pid, city.owner))
            .collect();
        let useful_breach = |kind: &str| {
            target_cities
                .iter()
                .any(|city| g.city_allows_siege_support(city.id, kind))
        };
        let siege_range = spec
            .effects
            .get("adjacent_siege_range")
            .copied()
            .unwrap_or(0.0);
        if is_breach
            && (!super::super::siege_support::has_attackers(g, pid) || !useful_breach(unit))
        {
            return -10_000.0;
        }
        // Offensive wall-breach and siege-range support units (Rams, Towers,
        // Observation Balloons, Drones) do not defend a homeland in Recovery,
        // and range-support balloons should not displace peacetime Science,
        // Culture, or Expansion builds just because an idle siege gun stands at
        // home. Anti-air (handled above) and field healers stay eligible, and
        // so does all of it for a siege that goes on through Recovery.
        if self.plays_planning_rules()
            && (is_breach || siege_range > 0.0)
            && ((plan.strategy == GrandStrategy::Recovery && !self.a_siege_goes_on(g, pid))
                || (siege_range > 0.0
                    && plan.strategy != GrandStrategy::Conquest
                    && target_cities.is_empty()))
        {
            return -10_000.0;
        }
        // Obsolete breach equipment must not occupy the only support slot
        // needed by a replacement or by a balloon for the siege artillery.
        let obsolete_breach = existing_kinds
            .iter()
            .filter(|kind| {
                matches!(**kind, "battering_ram" | "siege_tower") && !useful_breach(kind)
            })
            .count();
        let land_military = counts
            .military
            .saturating_sub(counts.naval + counts.aircraft);
        let field_support = counts
            .support
            .saturating_sub(counts.military_engineers + counts.air_defense + obsolete_breach);
        let desired_support = if land_military >= 8 {
            2
        } else if land_military >= 3 || is_breach {
            // An eligible infantry group needs one usable breach element even
            // before it reaches the ordinary three-unit field-support floor.
            1
        } else {
            0
        };
        if field_support >= desired_support {
            return -10_000.0;
        }

        let has_capability = |effect: &str| {
            existing_kinds.iter().any(|kind| {
                g.rules.units[*kind]
                    .effects
                    .get(effect)
                    .is_some_and(|amount| *amount > 0.0)
            })
        };
        let range_support_count = existing_kinds
            .iter()
            .filter(|kind| {
                g.rules.units[**kind]
                    .effects
                    .get("adjacent_siege_range")
                    .is_some_and(|amount| *amount > 0.0)
            })
            .count();
        let max_range_support = if counts.siege >= 4 { 2 } else { 1 };
        if (siege_range > 0.0 && range_support_count >= max_range_support)
            || (spec.effects.get("adjacent_heal").copied().unwrap_or(0.0) > 0.0
                && has_capability("adjacent_heal"))
            || (is_breach
                && existing_kinds.iter().any(|kind| {
                    matches!(*kind, "battering_ram" | "siege_tower")
                        && target_cities.iter().any(|city| {
                            g.city_allows_siege_support(city.id, unit)
                                && g.city_allows_siege_support(city.id, kind)
                        })
                }))
        {
            return -10_000.0;
        }

        let breach_value: f64 = match unit {
            "battering_ram" => 760.0,
            "siege_tower" => 800.0,
            _ => 0.0,
        };
        let siege_bombard = spec
            .effects
            .get("adjacent_siege_bombard")
            .copied()
            .unwrap_or(0.0);
        let siege_value = if counts.siege > 0 {
            siege_range * 820.0 + siege_bombard * 55.0
        } else {
            0.0
        };
        let wounded = g
            .units
            .values()
            .filter(|candidate| {
                candidate.owner == pid
                    && candidate.hp < 100
                    && g.rules.units[candidate.kind].class == "military"
            })
            .count() as f64;
        let heal = spec.effects.get("adjacent_heal").copied().unwrap_or(0.0);
        let movement = spec
            .effects
            .get("adjacent_movement")
            .copied()
            .unwrap_or(0.0);
        let logistics_value = if heal > 0.0 {
            heal * 12.0 + wounded.min(4.0) * 85.0 + movement * 210.0
        } else {
            0.0
        };
        let value = breach_value.max(siege_value).max(logistics_value);
        if value > 0.0 {
            value
                + if plan.strategy == GrandStrategy::Conquest {
                    140.0
                } else {
                    0.0
                }
        } else {
            -10_000.0
        }
    }

    /// A damaged outer wall is a better emergency queue than recruiting a
    /// defender when Firaxis's three-turn post-attack cooldown has expired.
    /// Keep the host's legality test authoritative: during an active attack
    /// the repair project is not available and the siege picker must still
    /// choose a unit or a wall upgrade instead.
    fn outer_defense_repair_item(g: &Game, pid: usize, city: u32) -> Option<Item> {
        let repair = Item::Project {
            project: Name::new("repair_outer_defenses"),
        };
        g.can_produce(pid, city, &repair).then_some(repair)
    }

    pub(super) fn preemptive_major_war_defense_item(
        &self,
        g: &Game,
        pid: usize,
        city: u32,
        threatened_city: Option<u32>,
        active_major_war: bool,
        imminent_attack: bool,
    ) -> Option<Item> {
        if !active_major_war || threatened_city != Some(city) {
            return None;
        }
        if imminent_attack {
            if let Some(unit) = self
                .base
                .best_military(g, pid, city, Some(false))
                .or_else(|| self.base.best_military(g, pid, city, None))
            {
                let defender = Item::Unit {
                    unit: Name::new(&unit),
                };
                let wall = Item::Building {
                    building: crate::name!("walls"),
                };
                // Native Ephesus t71 offered both in two turns. Imminence
                // alone does not make a unit arrive before fortification.
                // Unknown timings retain the existing defender fallback.
                let valid_turns = |item: &Item| {
                    g.host_production_turns(city, item)
                        .filter(|turns| turns.is_finite() && *turns > 0.0)
                };
                if g.can_produce(pid, city, &wall)
                    && valid_turns(&wall)
                        .zip(valid_turns(&defender))
                        .is_some_and(|(wall, defender)| wall <= defender)
                {
                    return Some(wall);
                }
                return Some(defender);
            }
        }
        if let Some(wall) = g.next_wall(pid, city) {
            return Some(wall);
        }
        self.base
            .best_military(g, pid, city, Some(false))
            .or_else(|| self.base.best_military(g, pid, city, None))
            .map(|unit| Item::Unit {
                unit: Name::new(&unit),
            })
    }

    /// Complete a one-turn Campus building behind intact walls before a
    /// slow defender when the existing imminent-attack check finds no threat.
    /// That check uses visible attack reach and a strength threshold.
    /// Use both native completion quotes; an unknown timing preserves the
    /// existing emergency handoff. This does not defer wall construction,
    /// repairs, actual city damage, or threats that pass that existing check.
    pub(super) fn campus_finishes_before_slow_defender(
        &self,
        g: &Game,
        pid: usize,
        city: u32,
        committed: Option<&Item>,
        defence: &Item,
    ) -> bool {
        if !self.victory_planning
            || self.active_victory_target(g) != Some(VictoryTarget::Domination)
            || g.city_max_wall_hp(&g.cities[&city]) <= 0
            || !matches!(defence, Item::Unit { .. })
        {
            return false;
        }
        let Some(item @ Item::Building { building }) = committed else {
            return false;
        };
        if !g.can_produce(pid, city, item)
            || !g
                .rules
                .buildings
                .get(building)
                .and_then(|spec| spec.district)
                .is_some_and(|district| g.district_family(district) == "campus")
        {
            return false;
        }
        let valid_turns = |item: &Item| {
            g.host_production_turns(city, item)
                .filter(|turns| turns.is_finite() && *turns > 0.0)
        };
        valid_turns(item)
            .zip(valid_turns(defence))
            .is_some_and(|(campus, defender)| campus <= 1.0 && defender > 2.0)
            && !Self::imminent_city_attack(g, pid, city, &g.player_vision_frame(pid))
    }

    /// Let a confirmed city-siege treatment interrupt one unsafe queue.
    /// `BasicAi::besieged_city_item` normally reaches only an empty queue
    /// through `pick_item`, while Recovery's strategic governor skips a
    /// commitment at its safe default preemption margin. That left a city
    /// already losing health able to finish a Campus before it could ask for
    /// the walls or defender the existing evaluator selected. It also left a
    /// confirmed major-war raiding party free to spend a turn breaking the
    /// walls while the city finished a Builder.
    ///
    /// This is deliberately not a second siege heuristic: the established
    /// evaluator still supplies the visibility/damage proof and the exact
    /// defensive item. Before damage, that evaluator proves a multi-unit siege.
    /// A major war is sufficient proof on its own; outside one, require that
    /// the current strategic plan independently names this city as threatened.
    /// That admits the multi-unit barbarian siege the live seat can actually
    /// see, without turning two passing scouts near an otherwise healthy city
    /// into a destructive queue switch.
    /// `release_foreign_production` can also deliberately clear a host-owned
    /// queue just before this pass. The newly empty city needs the same
    /// handoff, or the ordinary governor refills it before the siege evaluator
    /// can act.
    ///
    /// The opt-in `native-emergency-purchase` family likewise answers a city
    /// that has actually been hit. Its Gold purchase is immediate when the
    /// treasury can pay, but a city must still reclaim unsafe production when
    /// it cannot. Reuse the selected family's exact signal here instead of
    /// turning a low treasury into a second threat heuristic.
    ///
    /// Domination also reuses its wall-research approach warning to prepare
    /// an exposed city before damage, even when another city is the plan's
    /// named threat. The same legal wall-versus-defender choice applies. A
    /// duel that turns from Domination to the tally keeps the warning
    /// ([`Self::conquest_or_duel_tally_seat`]).
    /// All paths preserve fortification repairs, walls, and local defenders,
    /// and claim at most one unsafe queue each turn.
    pub(super) fn redirect_unsafe_city_queue_for_defense(
        &self,
        g: &mut Game,
        pid: usize,
        threatened_city: Option<u32>,
    ) -> Option<(u32, Item)> {
        // In a duel, losing the original capital ends the game. Give its
        // short, host-quoted wall tier the existing one-queue defense lease.
        if let Some(claim) = self.claim_native_duel_capital_wall(g, pid) {
            return Some(claim);
        }
        let active_major_war = g.at_war_with_a_major(pid);
        if !self.base.garrison_under_fire && !self.native_emergency_purchase_on() {
            return None;
        }
        let multi_bleed = self.plays_planning_rules();
        // The plan names only one threatened city. A second exposed city
        // still needs lead time when a stronger visible attacker approaches.
        // Reuse the wall-research warning and keep the existing one-queue
        // arbitration, legal defender choice, and completed-defense guard.
        let approach_visible =
            (self.victory_planning && self.conquest_or_duel_tally_seat(g, pid) && active_major_war)
                .then(|| g.player_vision_frame(pid));
        let mut best: Option<(i32, u32, Option<Item>, Item)> = None;
        let mut bleeding_rescues: Vec<(i32, u32, Option<Item>, Item)> = Vec::new();
        let mut retained: Option<(i32, u32, Item)> = None;
        let mut counter_rescue: Option<(i32, u32, Option<Item>, Item)> = None;
        for city in g.player_city_ids(pid) {
            let committed = g.cities[&city].queue.first().cloned();
            // A city in ruins has no health for a defender to save: standing
            // its center up again is its defence. Likewise, a healthy,
            // unbesieged Science-endgame city repairing a pillaged Spaceport
            // or Campus in <= 3 turns keeps its repair ahead of routine land
            // defenders caused by residual wall damage.
            if committed.as_ref().is_some_and(|head| {
                Self::repairs_the_city_center(g, city, head)
                    || self.science_endgame_vital_repair(g, pid, city, head)
            }) {
                continue;
            }
            let siege_defence = self.base.besieged_city_item(g, pid, city);
            let native_defence = self.native_emergency_item(g, pid, city);
            let preemptive_defence = self.preemptive_major_war_defense_item(
                g,
                pid,
                city,
                threatened_city,
                active_major_war,
                false,
            );
            let defence = siege_defence
                .or(native_defence)
                .or(preemptive_defence)
                .or_else(|| {
                    let visible = approach_visible.as_ref()?;
                    let walled_original_capital = g.cities.get(&city).is_some_and(|center| {
                        center.is_capital
                            && center.original_owner == pid
                            && g.city_max_wall_hp(center) > 0
                    });
                    if !Self::strong_attacker_approaches_unwalled_city(g, pid, city, visible)
                        && !(walled_original_capital
                            && Self::strong_attacker_approaches_city(g, pid, city, visible, 6))
                    {
                        return None;
                    }
                    self.preemptive_major_war_defense_item(
                        g,
                        pid,
                        city,
                        Some(city),
                        active_major_war,
                        true,
                    )
                });
            let Some(defence) = defence else {
                continue;
            };
            // `besieged_city_item` intentionally answers with a defender once
            // walls already exist. A wounded wall is the shorter local rescue
            // when its repair project is legal, so put that answer ahead of a
            // multi-turn unit without weakening the evidence gate above.
            let defence = Self::outer_defense_repair_item(g, pid, city).unwrap_or(defence);
            let counter = self.spear_for_local_horse(g, pid, city, &defence, committed.as_ref());
            let defence = if counter.is_none()
                && committed
                    .as_ref()
                    .is_none_or(|item| !Self::active_queue_answers_siege(g, item))
            {
                self.firepower_for_garrison(g, pid, city, &defence)
                    .or_else(|| Self::native_paid_capital_garrison(g, pid, city, &defence))
                    .unwrap_or(defence)
            } else {
                defence
            };
            // `bombed-city-raises-its-anti-air`: in a city a hostile bomber
            // reaches, with no anti-air of ours in range, the anti-air unit is
            // the defence. `None` with the gene off. See
            // `advanced/bombed_city_raises_its_anti_air.rs`.
            let defence = self
                .bombed_city_anti_air_defence(g, pid, city)
                .unwrap_or(defence);
            let damage = CITY_MAX_HP.saturating_sub(g.cities[&city].hp);
            let wall_damage = g
                .city_max_wall_hp(&g.cities[&city])
                .saturating_sub(g.cities[&city].wall_hp);
            // Before it is damaged, `besieged_city_item` only supplies a
            // defender after seeing a real multi-unit raiding party. That is
            // enough proof to reclaim one queue during a major war. Outside a
            // major war, the plan's independent threat call supplies the extra
            // proof that this is an active siege rather than passing scouts.
            let confirmed_non_major_siege = threatened_city == Some(city);
            if damage == 0 && wall_damage == 0 && !active_major_war && !confirmed_non_major_siege {
                continue;
            }
            let total_damage = damage.saturating_add(wall_damage);
            // A fresh live frame can already contain the defender selected on
            // the preceding frame. Renew its authority while the same threat
            // evidence holds, before diplomacy can remove the active war.
            // Unsafe queues retain priority over this no-op reservation.
            // Bogotá 117f0 had one Library turn left behind intact walls,
            // versus six turns for the selected defender. Keep the existing
            // commitment authoritative through the later production passes.
            let finish_campus = total_damage == 0
                && self.campus_finishes_before_slow_defender(
                    g,
                    pid,
                    city,
                    committed.as_ref(),
                    &defence,
                );
            // `paused-district-finishes`: an undamaged city one or two turns
            // from a paused foundation keeps it, or is left for the claim.
            let paused_finish = (total_damage == 0)
                .then(|| self.paused_district_finish_item(g, pid, city))
                .flatten()
                .map(|(item, _, _)| item);
            if self.plays_planning_rules()
                && paused_finish
                    .as_ref()
                    .is_some_and(|paused| committed.as_ref() != Some(paused))
            {
                continue;
            }
            let finish_sortie = total_damage == 0
                && committed.as_ref().is_some_and(|head| {
                    self.capital_sortie_holds_the_queue(g, pid, city, head, &defence)
                });
            if let Some(item) = committed.as_ref().filter(|item| {
                (Self::active_queue_answers_siege(g, item)
                    || self.bombed_city_anti_air_holds(g, pid, city, item)
                    || finish_sortie
                    || finish_campus
                    || paused_finish.as_ref() == Some(*item))
                    // The host may already have paid this defender's Iron.
                    // Reuse the governor's continuation gate instead of
                    // asking whether the depleted stock can start another.
                    && Self::production_commitment_is_legal(g, pid, city, item)
            }) {
                // A fresh defensive head can be refined, but only after all
                // existing unsafe-queue rescues. Keep the same damage/city
                // priority among retained defensive reservations.
                let retrofit = counter
                    .or_else(|| {
                        // Routine scoring can replace one defender with another
                        // before this pass. Keep the faster native paid answer
                        // eligible here too, after any dedicated horse counter.
                        Self::native_paid_capital_garrison(g, pid, city, item)
                    })
                    .filter(|_| Self::active_queue_answers_siege(g, item));
                if let Some(counter) = retrofit {
                    if counter_rescue
                        .as_ref()
                        .is_none_or(|(old_damage, old_city, _, _)| {
                            total_damage > *old_damage
                                || (total_damage == *old_damage && city < *old_city)
                        })
                    {
                        counter_rescue = Some((total_damage, city, committed.clone(), counter));
                    }
                    continue;
                }
                if retained.as_ref().is_none_or(|(old_damage, old_city, _)| {
                    total_damage > *old_damage || (total_damage == *old_damage && city < *old_city)
                }) {
                    retained = Some((total_damage, city, item.clone()));
                }
                continue;
            }
            if paused_finish.is_some() {
                continue;
            }

            let defence =
                self.fuel_safe_emergency_defender(g, pid, city, counter.unwrap_or(defence));
            let city_hp_damage = CITY_MAX_HP.saturating_sub(g.cities[&city].hp);
            if multi_bleed && active_major_war && city_hp_damage >= 20 {
                bleeding_rescues.push((total_damage, city, committed.clone(), defence.clone()));
            }
            if best.as_ref().is_none_or(|(best_damage, best_city, _, _)| {
                total_damage > *best_damage || (total_damage == *best_damage && city < *best_city)
            }) {
                best = Some((total_damage, city, committed, defence));
            }
        }

        let rescue = best.or_else(|| {
            counter_rescue.filter(|(damage, city, _, _)| {
                retained.as_ref().is_none_or(|(old_damage, old_city, _)| {
                    damage > old_damage || (damage == old_damage && city < old_city)
                })
            })
        });
        let Some((damage, city, committed, defence)) = rescue else {
            return retained.map(|(_, city, item)| (city, item));
        };
        let mut primary_result = None;
        let city_name = g.cities[&city].name.clone();
        if g.apply(
            pid,
            &Action::Produce {
                city,
                item: defence.clone(),
            },
        )
        .is_ok()
        {
            if self.journal().wants(crate::reasoning::Level::Decision) {
                if let Some(committed) = committed {
                    think!(self.journal(), Economy, Decision,
                        "{} pauses {} for {}", city_name, Self::plain_item(&committed), Self::plain_item(&defence);
                        "under fire or facing a confirmed siege with {damage} combined city/wall health missing; this is the highest-priority unsafe queue");
                } else {
                    think!(self.journal(), Economy, Decision,
                        "{} starts {}", city_name, Self::plain_item(&defence);
                        "under fire or facing a confirmed siege with {damage} combined city/wall health missing after a host queue release");
                }
            }
            primary_result = Some((city, defence));
        }
        if multi_bleed && bleeding_rescues.len() > 1 {
            bleeding_rescues.sort_by_shared(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            for (extra_damage, extra_city, extra_committed, extra_defence) in bleeding_rescues
                .into_iter()
                .filter(|(_, cid, _, _)| *cid != city)
                .take(2)
            {
                let extra_name = g.cities[&extra_city].name.clone();
                if g.apply(
                    pid,
                    &Action::Produce {
                        city: extra_city,
                        item: extra_defence.clone(),
                    },
                )
                .is_ok()
                    && self.journal().wants(crate::reasoning::Level::Decision)
                {
                    if let Some(committed) = extra_committed {
                        think!(self.journal(), Economy, Decision,
                            "{} pauses {} for {}", extra_name, Self::plain_item(&committed), Self::plain_item(&extra_defence);
                            "multi-front siege rescue with {extra_damage} combined city/wall health missing");
                    }
                }
            }
        }
        primary_result
    }

    /// A Science project earns useful Great Person points, but it is not worth
    /// preserving while several host-observed cities are deep in the unhappy
    /// bands. The baseline governor already asks for an Entertainment Complex;
    /// this separately gated handoff makes that request reachable when
    /// strategic production has occupied every queue with repeatable projects.
    ///
    /// A new district starts only at the deliberately conservative,
    /// empire-wide threshold of two cities at -3 or worse. Once that district
    /// is underway, one remaining severe city may still complete its direct
    /// amenity building. Recovery, a one-off project, a unit, an active
    /// district, and a victory project retain their existing owners. During an
    /// active Conquest war, a separately stricter broad-pressure arm may
    /// reserve one unthreatened city's amenity district before every usable
    /// specialty slot becomes a non-amenity district; it can pause only a
    /// repeatable project when that reservation needs a queue. One repair
    /// chain at a time keeps the rest of the research economy working and
    /// prevents a crisis from turning into a blanket Entertainment Complex
    /// build-out.
    /// Renew missing Luxury trades on a peaceful Pop-10+ Science empire when
    /// Amenities approach or dip below 0. Regular `strategic_bilateral_trade`
    /// executes one trade every six turns across all categories, so late-game
    /// strategic and Great Work quotes routinely crowd out Luxury renewals
    /// once earlier deals expire around t115-t150.
    pub(super) fn renew_science_amenity_luxuries(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        city_ids: &[u32],
    ) {
        let active_major_war = g.at_war_with_a_major(pid);
        if self.base.minor
            || self.base.barb
            || active_major_war
            || plan.strategy == GrandStrategy::Recovery
            || plan.threatened_city.is_some()
            || !(self.victory_target == Some(VictoryTarget::Science)
                || plan.strategy == GrandStrategy::Science)
            || g.turn % 3 != pid as u32 % 3
            || g.players[pid].gold < 160.0
            || g.players[pid].gold_per_turn < 0.0
        {
            return;
        }
        let (has_pop10, short_cities, near_zero_pop10, total_shortfall) = {
            let _memo = g.query_memo();
            let mut pop10 = false;
            let mut short = 0usize;
            let mut near_zero = 0usize;
            let mut shortfall = 0i64;
            for &cid in city_ids {
                let city = &g.cities[&cid];
                let surplus = g.city_amenity_surplus(city);
                if city.pop >= 10 {
                    pop10 = true;
                    if surplus <= 0 {
                        near_zero += 1;
                    }
                }
                if surplus < 0 {
                    short += 1;
                    shortfall += -surplus;
                }
            }
            (pop10, short, near_zero, shortfall)
        };
        if !has_pop10 || (short_cities == 0 && near_zero_pop10 < 2) {
            return;
        }
        let reserve = if short_cities >= 1 {
            120.0 + 15.0 * city_ids.len() as f64
        } else {
            200.0 + 25.0 * city_ids.len() as f64
        };
        let max_deals = if total_shortfall >= 4 { 2 } else { 1 };
        for _ in 0..max_deals {
            let spendable = (g.players[pid].gold - reserve).max(0.0);
            if spendable < 20.0 {
                break;
            }
            let max_gpt = (g.players[pid].gold_per_turn * 0.5).max(0.0);
            let best = g
                .quick_deals(pid)
                .into_iter()
                .filter(|deal| {
                    deal.category == "luxury"
                        && deal.direction == "buy"
                        && deal.my_value >= 2.0
                        && deal.partner_value >= 2.0
                        && deal.offer.gold <= spendable + f64::EPSILON
                        && deal.offer.gold_per_turn <= max_gpt + f64::EPSILON
                })
                .max_by(|left, right| {
                    self.base
                        .deal_objective(left)
                        .total_cmp(&self.base.deal_objective(right))
                        .then_with(|| right.partner.cmp(&left.partner))
                        .then_with(|| right.item.cmp(&left.item))
                });
            let Some(deal) = best else {
                break;
            };
            if !self.base.close_quick_deal(g, pid, deal) {
                break;
            }
        }
    }

    pub(super) fn redirect_repeatable_projects_for_amenity_crisis(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        broad_wartime_only: bool,
    ) {
        let active_major_war = g.at_war_with_a_major(pid);
        if !self.amenity_project_preemption_on() || plan.strategy == GrandStrategy::Recovery {
            return;
        }

        let city_ids = g.player_city_ids(pid);
        if !broad_wartime_only && !active_major_war && plan.threatened_city.is_none() {
            self.renew_science_amenity_luxuries(g, pid, plan, &city_ids);
        }
        let city_count = city_ids.len();
        // Each surplus values the whole empire's luxury allocation; one memo
        // shares it across the cities.
        let shortfalls: Vec<(u32, i64)> = {
            let _memo = g.query_memo();
            city_ids
                .iter()
                .map(|cid| (*cid, (-g.city_amenity_surplus(&g.cities[cid])).max(0)))
                .collect()
        };
        let short_cities = shortfalls
            .iter()
            .filter(|(_, shortfall)| *shortfall > 0)
            .count();
        let total_shortfall: i64 = shortfalls.iter().map(|(_, shortfall)| *shortfall).sum();
        let severe: Vec<(u32, i64)> = shortfalls
            .iter()
            .copied()
            .filter(|(_, shortfall)| *shortfall >= 3)
            .collect();
        let has_pop10_city = city_ids.iter().any(|cid| g.cities[cid].pop >= 10);
        // Peaceful Pop-10+ Science empires lose 10-20% Science and stall below
        // Pop-15 Rationalism when cities sit at -1..-2 while looping Campus
        // Research Grants. Let them preempt repeatable projects for regional
        // Amenity buildings (Zoo, Aquarium, Arena, Ferris Wheel) or one
        // uncovered Amenity district before cities hit -3.
        let science_midgame_amenity = !broad_wartime_only
            && !active_major_war
            && (self.victory_target == Some(VictoryTarget::Science)
                || plan.strategy == GrandStrategy::Science)
            && has_pop10_city
            && (short_cities >= 2 || total_shortfall >= 3);
        // The ordinary handoff protects all active Conquest queues. Its one
        // exception is deliberately much stricter than the peaceful -3 band:
        // at least three quarters of a four-or-more-city empire must already
        // be short, with an aggregate deficit of all but one city. This catches
        // the turn-88 shape from `civvis-20260815T230003Z` (three of four
        // cities at -1), while a local wartime problem stays with normal
        // production and the policy deck.
        let broad_wartime_conquest = active_major_war
            && plan.strategy == GrandStrategy::Conquest
            && city_count >= 4
            && short_cities.saturating_mul(4) >= city_count.saturating_mul(3)
            && total_shortfall >= city_count.saturating_sub(1) as i64;
        // The pre-production call exists solely to preserve an amenity slot
        // before the Conquest governor fills an idle queue or turns a
        // repeatable project into a unit. The ordinary late call retains its
        // peaceful severe-crisis role.
        if broad_wartime_only && !broad_wartime_conquest {
            return;
        }
        if (active_major_war || plan.strategy == GrandStrategy::Conquest) && !broad_wartime_conquest
        {
            return;
        }
        if severe.is_empty() && !broad_wartime_conquest && !science_midgame_amenity {
            return;
        }
        let may_start_district =
            severe.len() >= 2 || broad_wartime_conquest || science_midgame_amenity;

        let is_amenity_repair = |item: &Item| match item {
            Item::District { district, .. } => {
                g.rules.districts[district].amenity > 0.0
                    || matches!(
                        g.district_family(*district).as_str(),
                        "entertainment_complex" | "water_park"
                    )
            }
            Item::Building { building } => g.rules.buildings[building].amenity > 0.0,
            _ => false,
        };
        // An item already in the chain owns the single reservation until it
        // completes. The next turn can then choose its direct amenity building.
        if city_ids
            .iter()
            .any(|cid| g.cities[cid].queue.first().is_some_and(is_amenity_repair))
        {
            return;
        }
        let standing_ec_positions: Vec<Pos> = city_ids
            .iter()
            .flat_map(|cid| g.cities[cid].districts.iter())
            .filter(|(d, _)| g.district_family(**d) == "entertainment_complex")
            .map(|(_, pos)| *pos)
            .collect();
        let standing_wp_positions: Vec<Pos> = city_ids
            .iter()
            .flat_map(|cid| g.cities[cid].districts.iter())
            .filter(|(d, _)| g.district_family(**d) == "water_park")
            .map(|(_, pos)| *pos)
            .collect();

        let mut best: Option<(u8, i64, f64, u32, String, Item)> = None;
        for cid in city_ids {
            let shortfall = (-g.city_amenity_surplus(&g.cities[&cid])).max(0);
            let city = &g.cities[&cid];
            let has_regional_host = science_midgame_amenity
                && (g.city_has_district_family(city, crate::name!("entertainment_complex"))
                    || g.city_has_district_family(city, crate::name!("water_park")));
            if shortfall == 0 && !has_regional_host {
                continue;
            }
            let threatened = plan.threatened_city == Some(cid)
                || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4);
            // The wartime exception never replaces production in a city the
            // defense governor has named or that the host says was just hit.
            if (broad_wartime_conquest || science_midgame_amenity) && threatened {
                continue;
            }
            let redirectable = match g.cities[&cid].queue.first() {
                Some(Item::Project { project }) => {
                    let spec = &g.rules.projects[project];
                    spec.repeatable
                        && (!spec.completion_gpp.is_empty() || !spec.ongoing_yields.is_empty())
                }
                None => true,
                _ => false,
            };
            if !redirectable {
                continue;
            }
            for item in g.producible_items(pid, cid) {
                let (stage, need, amenity) = match &item {
                    Item::Building { building } => {
                        let spec = &g.rules.buildings[building];
                        if spec.amenity <= 0.0 {
                            continue;
                        }
                        if shortfall == 0 {
                            let reached = g.short_cities_reached_by_regional_amenity(
                                city,
                                *building,
                                &shortfalls,
                            );
                            if reached < 2 {
                                continue;
                            }
                            (1, reached as i64, spec.amenity * reached as f64)
                        } else {
                            let reached = if spec.regional_range > 0 {
                                g.short_cities_reached_by_regional_amenity(
                                    city,
                                    *building,
                                    &shortfalls,
                                )
                                .max(1)
                            } else {
                                1
                            };
                            (
                                1,
                                shortfall.max(reached as i64),
                                spec.amenity * reached as f64,
                            )
                        }
                    }
                    Item::District { district, .. } => {
                        if shortfall == 0 {
                            continue;
                        }
                        let family = g.district_family(*district);
                        let is_ec = family == "entertainment_complex";
                        let is_wp = family == "water_park";
                        if science_midgame_amenity && severe.is_empty() {
                            // Avoid spamming overlapping Entertainment Complexes
                            // or Water Parks when a standing one already covers
                            // this city's regional radius.
                            if is_ec
                                && standing_ec_positions
                                    .iter()
                                    .any(|&pos| g.wdist(pos, city.pos) <= 6)
                            {
                                continue;
                            }
                            if is_wp
                                && standing_wp_positions
                                    .iter()
                                    .any(|&pos| g.wdist(pos, city.pos) <= 9)
                            {
                                continue;
                            }
                        }
                        (0, shortfall, g.rules.districts[district].amenity)
                    }
                    _ => continue,
                };
                // A district begins only in the deep band that triggered the
                // ordinary emergency. The broad wartime arm and mid-game
                // Pop-10+ Science protection are the two exceptions: their
                // empire-level thresholds protect Pop-10..15 growth before
                // cities fall to -3.
                if amenity <= 0.0
                    || (stage == 0
                        && (!may_start_district
                            || (shortfall < 3
                                && !broad_wartime_conquest
                                && !science_midgame_amenity)))
                {
                    continue;
                }
                let key = format!("{item:?}");
                let replace = best.as_ref().is_none_or(
                    |(old_stage, old_shortfall, old_amenity, old_city, old_key, _)| {
                        stage > *old_stage
                            || (stage == *old_stage
                                && (need > *old_shortfall
                                    || (need == *old_shortfall
                                        && (amenity > *old_amenity + f64::EPSILON
                                            || ((amenity - *old_amenity).abs() <= f64::EPSILON
                                                && (cid, key.as_str())
                                                    < (*old_city, old_key.as_str()))))))
                    },
                );
                if replace {
                    best = Some((stage, need, amenity, cid, key, item));
                }
            }
        }

        let Some((_, _, _, city, _, item)) = best else {
            return;
        };
        // See `amenity_project_preemption_2`: the treasury pays for a
        // building when it can, and the queue keeps its project. The engine
        // prices the purchase and refuses it when Gold cannot cover it.
        if self.amenity_project_preemption_2 {
            if let Item::Building { building } = &item {
                if g.apply(
                    pid,
                    &Action::BuyBuilding {
                        city,
                        building: *building,
                        currency: "gold".to_string(),
                    },
                )
                .is_ok()
                {
                    think!(self.journal(), Economy, Decision,
                           "{} buys {} for an amenity crisis", g.cities[&city].name, building;
                           "the treasury covers the repair, so the queue keeps its project";
                           g.cities[&city].pos);
                    return;
                }
            }
        }
        let prior = g.cities[&city].queue.first().cloned();
        let city_name = g.cities[&city].name.clone();
        if g.apply(
            pid,
            &Action::Produce {
                city,
                item: item.clone(),
            },
        )
        .is_ok()
            && self.journal().wants(crate::reasoning::Level::Decision)
        {
            let crisis = if broad_wartime_conquest {
                "broad wartime Amenity pressure"
            } else {
                "severe Amenity crisis"
            };
            match prior {
                Some(prior) => think!(self.journal(), Economy, Decision,
                    "{} pauses {} for {}", city_name, Self::plain_item(&prior), Self::plain_item(&item);
                    "{}: {} of {} cities short, {} total Amenities missing",
                    crisis, short_cities, city_count, total_shortfall),
                None => think!(self.journal(), Economy, Decision,
                    "{} starts {} for {}", city_name, Self::plain_item(&item), crisis;
                    "{} of {} cities short, {} total Amenities missing",
                    short_cities, city_count, total_shortfall),
            }
        }
    }

    /// The threshold used by the idle-city Entertainment Complex path.
    pub(super) fn widespread_amenity_crisis(g: &Game, pid: usize) -> bool {
        Self::amenity_pressure(g, pid).is_some_and(|(city_count, short_cities, total_shortfall)| {
            short_cities * 2 >= city_count && total_shortfall >= city_count as i64
        })
    }

    /// Let a substantially faster, equally short city finish its last turn
    /// of paid work before committing the empire's first amenity foundation.
    /// Deity Pericles t155: Miletos took the sole reservation at 33 turns
    /// while Pergamon had one turn on its Aqueduct and a 10-turn quote for the
    /// same district. Deity Lady Six Sky t114 had the same split between
    /// Coba and Palenque. The simulator and missing native menus keep the
    /// ordinary idle-city decision.
    fn quicker_native_entertainment_after_queue(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        shortfalls: &[(u32, i64)],
        selected: (u32, i64, &Item),
    ) -> Option<(u32, f64, f64)> {
        let (city, need, item) = selected;
        let quoted_turns = |cid, item: &Item| {
            g.host_production_turns(cid, item)
                .filter(|turns| turns.is_finite() && *turns > 0.0)
        };
        let now = quoted_turns(city, item)?;
        // Do not use this handoff to sideline a paid or already sited
        // foundation. Four turns makes the comparison material even when a
        // very productive city is on a small project.
        if g.item_invested_production(city, item) > 0.0 || now < 6.0 {
            return None;
        }
        shortfalls
            .iter()
            .filter_map(|&(candidate, shortfall)| {
                let next = &g.cities[&candidate];
                let [head] = next.queue.as_slice() else {
                    return None;
                };
                if candidate == city
                    || shortfall < need
                    || plan.threatened_city == Some(candidate)
                    || (next.last_attacked > 0 && g.turn.saturating_sub(next.last_attacked) <= 4)
                    || g.item_invested_production(candidate, head) <= 0.0
                    || quoted_turns(candidate, head)? > 1.0
                {
                    return None;
                }
                let foundation_turns = g
                    .producible_items(pid, candidate)
                    .iter()
                    .filter(|item| {
                        matches!(item, Item::District { district, .. }
                            if g.district_family(*district) == "entertainment_complex")
                    })
                    .filter_map(|item| quoted_turns(candidate, item))
                    .min_by(f64::total_cmp)?;
                let finish = 1.0 + foundation_turns;
                (finish <= now * 0.5 && now - finish >= 4.0).then_some((candidate, finish, now))
            })
            .min_by(|left, right| {
                left.1
                    .total_cmp(&right.1)
                    .then_with(|| left.0.cmp(&right.0))
            })
    }

    /// Give one idle city the next Entertainment Complex stage when a
    /// host-observed deficit is widespread. The existing crisis handoff
    /// intentionally leaves Conquest and active wars alone because it would
    /// replace an in-flight project; this narrower route has no such trade:
    /// it only fills a queue that the higher-priority defense and Great Person
    /// passes already left empty.
    ///
    /// One reservation at a time matters here. If the empire has not started
    /// an Entertainment Complex, its first reservation is the district;
    /// otherwise it is the next direct building (normally an Arena). That
    /// makes the already-priced regional path reachable before ordinary
    /// strategic production fills every queue, without turning a broad -10%
    /// yield band into a blanket infrastructure pivot.
    /// A depleted treasury with negative income gives this selected idle
    /// queue to an available ordinary recovery build first. Without one,
    /// the Amenity repair still runs.
    pub(super) fn reserve_idle_entertainment_path_for_widespread_crisis(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.amenity_project_preemption_on() {
            return;
        }

        let memo = g.query_memo();
        let city_ids = g.player_city_ids(pid);
        if !Self::widespread_amenity_crisis(g, pid) {
            return;
        }
        let shortfalls: Vec<(u32, i64)> = city_ids
            .iter()
            .map(|cid| (*cid, (-g.city_amenity_surplus(&g.cities[cid])).max(0)))
            .collect();
        let short_cities = shortfalls
            .iter()
            .filter(|(_, shortfall)| *shortfall > 0)
            .count();
        let total_shortfall: i64 = shortfalls.iter().map(|(_, shortfall)| *shortfall).sum();

        let is_amenity_district_family =
            |family: Name| matches!(family.as_str(), "entertainment_complex" | "water_park");
        let is_direct_entertainment_repair = |item: &Item| match item {
            Item::Building { building } => {
                let spec = &g.rules.buildings[building];
                spec.amenity > 0.0
                    && spec
                        .district
                        .map(|district| is_amenity_district_family(g.district_family(district)))
                        .unwrap_or(false)
            }
            _ => false,
        };
        let has_entertainment_complex = city_ids.iter().any(|cid| {
            g.cities[cid]
                .districts
                .keys()
                .any(|district| is_amenity_district_family(g.district_family(*district)))
        });
        // An Entertainment Complex / Water Park or its Arena / Zoo / Stadium /
        // Ferris Wheel / Aquarium / Aquatics Center already underway owns this
        // reservation. Do not create a competing copy while Firaxis still
        // reports the earlier build as current.
        // `amenity-stages-match-the-shortage`: one stage per three short
        // cities. T11 20261211T000413Z: 13 of 13 cities short, 24 Amenities
        // missing, and one city at a time built the empire's only stage.
        let underway = city_ids
            .iter()
            .filter(|cid| {
                g.cities[cid].queue.first().is_some_and(|item| {
                    is_direct_entertainment_repair(item)
                        || matches!(item, Item::District { district, .. }
                            if is_amenity_district_family(g.district_family(*district)))
                })
            })
            .count();
        let stages = if self.amenity_stages_match_the_shortage {
            short_cities.div_ceil(3).max(1)
        } else {
            1
        };
        if underway >= stages {
            return;
        }
        // With the gene, a short city may open its own Entertainment Complex
        // or Water Park once no standing district of that family lies within
        // its regional amenity building's reach (Zoo/Stadium: 6 tiles;
        // Aquarium/Aquatics Center: 9 tiles); a city inside that reach is left
        // to the host's regional building, which repairs several at once.
        let family_regional_reach = |family_name: &str| {
            g.rules
                .buildings
                .values()
                .filter(|spec| {
                    spec.amenity > 0.0
                        && spec
                            .district
                            .is_some_and(|district| g.district_family(district) == family_name)
                })
                .map(|spec| spec.regional_range)
                .max()
                .unwrap_or(0)
                .max(0)
        };
        let ec_reach = family_regional_reach("entertainment_complex");
        let wp_reach = family_regional_reach("water_park");
        let standing_complexes: Vec<(Name, Pos)> = city_ids
            .iter()
            .flat_map(|cid| g.cities[cid].districts.iter())
            .filter_map(|(district, pos)| {
                let family = g.district_family(*district);
                is_amenity_district_family(family).then_some((family, *pos))
            })
            .collect();
        let may_open_complex = |cid: u32, family: Name| {
            if !self.amenity_stages_match_the_shortage {
                return !has_entertainment_complex;
            }
            let reach = if family == "water_park" {
                wp_reach
            } else {
                ec_reach
            };
            let city = &g.cities[&cid];
            standing_complexes
                .iter()
                .filter(|(standing_family, _)| *standing_family == family)
                .all(|(_, pos)| g.wdist(*pos, city.pos) > reach)
        };

        // Prefer a direct building when the district already exists. Otherwise
        // reserve precisely one legal Entertainment Complex or Water Park; it
        // is the missing first stage that lets the existing Arena/Zoo or
        // Ferris Wheel/Aquarium path ever bind. Within a stage prefer deeper
        // local shortfalls or more newly covered cities, then the greatest
        // amenity lift and fastest legal completion. A regional building in a
        // content city can make a direct repair: Adana had a six-turn Zoo quote
        // at turn 161 of the 20261203T201204Z native duel, with four short
        // cities in range, but built a Campus.
        let mut best: Option<(u8, i64, f64, f64, u32, String, Item)> = None;
        for &(cid, shortfall) in &shortfalls {
            if !g.cities[&cid].queue.is_empty() {
                continue;
            }
            let city = &g.cities[&cid];
            if shortfall == 0
                && g.city_district_family_position(city, crate::name!("entertainment_complex"))
                    .is_none()
                && g.city_district_family_position(city, crate::name!("water_park"))
                    .is_none()
            {
                continue;
            }
            let threatened = plan.threatened_city == Some(cid)
                || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4);
            if threatened {
                continue;
            }
            let mut production = None;
            for item in g.producible_items(pid, cid) {
                let (stage, need, amenity) = match &item {
                    Item::Building { building } if is_direct_entertainment_repair(&item) => {
                        let need = if shortfall > 0 {
                            shortfall
                        } else {
                            let reached = g.short_cities_reached_by_regional_amenity(
                                city,
                                *building,
                                &shortfalls,
                            );
                            if reached < 2 {
                                continue;
                            }
                            reached as i64
                        };
                        (1, need, g.rules.buildings[building].amenity)
                    }
                    Item::District { district, pos }
                        if shortfall > 0
                            && is_amenity_district_family(g.district_family(*district))
                            && may_open_complex(cid, g.district_family(*district)) =>
                    {
                        (0, shortfall, g.district_amenity(*district, *pos))
                    }
                    _ => continue,
                };
                let production =
                    *production.get_or_insert_with(|| g.city_yields(cid).production.max(1.0));
                let turns = g.item_remaining_cost_for_city(pid, cid, &item) / production;
                let key = format!("{item:?}");
                let replace = best.as_ref().is_none_or(
                    |(old_stage, old_shortfall, old_amenity, old_turns, old_city, old_key, _)| {
                        stage > *old_stage
                            || (stage == *old_stage
                                && (need > *old_shortfall
                                    || (need == *old_shortfall
                                        && (amenity > *old_amenity + f64::EPSILON
                                            || ((amenity - *old_amenity).abs() <= f64::EPSILON
                                                && (turns + f64::EPSILON < *old_turns
                                                    || ((turns - *old_turns).abs()
                                                        <= f64::EPSILON
                                                        && (cid, key.as_str())
                                                            < (*old_city, old_key.as_str()))))))))
                    },
                );
                if replace {
                    best = Some((stage, need, amenity, turns, cid, key, item));
                }
            }
        }

        let Some((stage, need, _, _, city, _, item)) = best else {
            return;
        };
        if stage == 0 {
            if let Some((next, finish, now)) = self.quicker_native_entertainment_after_queue(
                g,
                pid,
                plan,
                &shortfalls,
                (city, need, &item),
            ) {
                think!(self.journal(), Economy, Decision,
                       "{} waits for {} to open the quicker Entertainment Complex", g.cities[&city].name, g.cities[&next].name;
                       "next turn opens a paid queue; native foundation finish in {finish:.0} turns including the wait, versus {now:.0} here");
                return;
            }
        }
        let recovery = if g.players[pid].gold_per_turn < -0.5
            && g.players[pid].gold < 100.0 + 25.0 * city_ids.len() as f64
        {
            self.base
                .economic_recovery_item(g, pid, city, self.counts(g, pid).traders)
        } else {
            None
        };
        let recovering = recovery.is_some();
        let item = recovery.unwrap_or(item);
        let city_name = g.cities[&city].name.clone();
        drop(memo);
        if g.apply(
            pid,
            &Action::Produce {
                city,
                item: item.clone(),
            },
        )
        .is_ok()
            && self.journal().wants(crate::reasoning::Level::Decision)
        {
            if recovering {
                think!(self.journal(), Economy, Decision,
                    "{} starts {} for treasury recovery", city_name, Self::plain_item(&item);
                    "{:.0} Gold and {:.1} Gold/turn: the available recovery build precedes a new Amenity reservation",
                    g.players[pid].gold, g.players[pid].gold_per_turn);
            } else {
                think!(self.journal(), Economy, Decision,
                    "{} starts {} for widespread Amenity pressure", city_name, Self::plain_item(&item);
                    "{} of {} cities short, {} total Amenities missing; no Entertainment Complex stage was underway",
                    short_cities, city_ids.len(), total_shortfall);
            }
        }
    }

    /// Partition land military roles for `production_value`'s obsolescence and
    /// efficiency comparison so siege engines (`bombard_strength`) and ranged
    /// recon units (`skirmisher`/`ranger`/`spec_ops`) never hard-veto true
    /// ranged field defenders (`archer`, `crossbowman`, `field_cannon`,
    /// `machine_gun`).
    pub(super) fn land_unit_role_matches(
        spec: &crate::rules::UnitSpec,
        candidate: &crate::rules::UnitSpec,
    ) -> bool {
        candidate.has_ranged_attack() == spec.has_ranged_attack()
            && candidate.siege == spec.siege
            && (candidate.promotion_class == "recon") == (spec.promotion_class == "recon")
    }

    /// Effective anti-unit field combat strength of a land siege engine,
    /// accounting for Civ VI's -17 bombard penalty versus units so siege guns do
    /// not masquerade as higher-strength field defenders than true ranged or
    /// frontline units.
    pub(super) fn land_siege_field_power(spec: &crate::rules::UnitSpec) -> f64 {
        spec.strength
            .max(spec.ranged_strength)
            .max((spec.bombard_strength - 17.0).max(0.0))
    }

    /// Whether generic (non-unique) land recon units (`scout`, `skirmisher`,
    /// `ranger`, `spec_ops`) should stay out of `production_value`'s frontline
    /// military bids: blocked during any war/threat/Recovery/barbarian alert,
    /// or once the empire already fields or queues a recon unit. Peacetime
    /// replacement of a missing land eye remains owned by
    /// `reserve_idle_land_recon`.
    pub(super) fn generic_recon_blocked_in_production(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        combat_alert: bool,
    ) -> bool {
        if combat_alert || plan.strategy == GrandStrategy::Recovery {
            return true;
        }
        let has_field_recon = g.units.values().any(|unit| {
            unit.owner == pid
                && g.rules.units[unit.kind].promotion_class == "recon"
                && !matches!(
                    g.rules.units[unit.kind].domain.as_deref(),
                    Some("sea" | "air")
                )
        });
        if has_field_recon {
            return true;
        }
        g.cities.values().any(|city| {
            city.owner == pid
                && city.id != cid
                && matches!(
                    city.queue.first(),
                    Some(Item::Unit { unit } | Item::Formation { unit, .. })
                        if g.rules.units[unit].promotion_class == "recon"
                            && !matches!(
                                g.rules.units[unit].domain.as_deref(),
                                Some("sea" | "air")
                            )
                )
        })
    }

    /// Whether an offensive land siege engine (Catapult, Trebuchet, Bombard,
    /// Artillery, Rocket Artillery) should be vetoed in routine production:
    /// never trained during `GrandStrategy::Recovery`, in a threatened city,
    /// without an offensive Conquest/city-siege objective, or past a balanced
    /// siege-gun cap.
    pub(super) fn land_siege_production_vetoed(
        plan: &StrategicPlan,
        counts: &EmpireCounts,
        city_count: usize,
        threatened: bool,
        offensive_conquest: bool,
        siege_goes_on: bool,
    ) -> bool {
        if threatened {
            return true;
        }
        if !siege_goes_on
            && (plan.strategy == GrandStrategy::Recovery
                || (plan.strategy != GrandStrategy::Conquest && plan.target_city.is_none()))
        {
            return true;
        }
        let desired_siege = if offensive_conquest {
            (city_count / 3).clamp(2, 4)
        } else {
            2
        };
        counts.siege >= desired_siege
    }

    /// Strategic raw production value of a Wall building during war.
    ///
    /// Legacy/frozen controllers keep the historical `320.0` bonus only on a
    /// threatened city. Under `plays_planning_rules()`:
    /// - A threatened unwalled city values its first Walls (`1_450.0`) ahead
    ///   of routine builds instead of losing at ~27 worth to a unit;
    /// - A threatened already-walled city values the next Wall tier at `650.0`;
    /// - An unwalled frontier/Recovery city during a major war values its first
    ///   Walls at `780.0` instead of `0.0`, preventing unwalled cities from
    ///   dropping Walls while enemy armies close in.
    pub(super) fn wartime_wall_value(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        threatened: bool,
    ) -> f64 {
        if !self.plays_planning_rules() || !g.at_war_with_a_major(pid) {
            return if threatened { 320.0 } else { 0.0 };
        }
        let city = &g.cities[&cid];
        let unwalled = g.city_max_wall_hp(city) <= 0;
        if threatened {
            return if unwalled { 1_450.0 } else { 650.0 };
        }
        if !unwalled {
            return 0.0;
        }
        let our_power = g.military_power(pid).max(1.0);
        let strongest_enemy_power = g
            .players
            .iter()
            .filter(|rival| {
                rival.id != pid && rival.alive && rival.is_major() && g.is_at_war(pid, rival.id)
            })
            .map(|rival| g.military_power(rival.id))
            .fold(0.0_f64, f64::max);
        // Only price unthreatened frontier/Recovery walls when an enemy major
        // actually fields a credible military threat, so an uncontested
        // offensive siege does not divert a safe home city from its first
        // wall-breaker.
        if strongest_enemy_power < our_power * 0.5 {
            return 0.0;
        }
        if plan.strategy == GrandStrategy::Recovery {
            return 580.0;
        }
        let near_enemy_city = g.cities.values().any(|other| {
            other.owner != pid
                && g.players[other.owner].is_major()
                && g.is_at_war(pid, other.owner)
                && g.wdist(city.pos, other.pos) <= 10
        });
        if near_enemy_city {
            return 580.0;
        }
        let near_enemy_army = g.units.values().any(|unit| {
            unit.owner != pid
                && g.players[unit.owner].is_major()
                && g.is_at_war(pid, unit.owner)
                && g.rules.units[unit.kind].is_land_soldier()
                && g.wdist(city.pos, unit.pos) <= 8
                && g.unit_visible_to(unit.id, pid)
        });
        if near_enemy_army {
            580.0
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod loyalty_project_tests;
#[cfg(test)]
mod paid_host_defender_tests;
#[cfg(test)]
mod regional_amenities_tests;
#[cfg(test)]
mod strategic_wonders_tests;

#[cfg(test)]
mod siege_role_and_walls_tests {
    use super::*;

    fn recovery_defense_board() -> (Game, u32) {
        let mut g = Game::new_full(2, 24, 16, 82_119, 300, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("plains");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
        }
        g.current = 0;
        g.turn = 140;
        g.players[0].techs.extend([
            crate::name!("archery"),
            crate::name!("masonry"),
            crate::name!("engineering"),
            crate::name!("machinery"),
            crate::name!("metal_casting"),
            crate::name!("military_engineering"),
            crate::name!("rifling"),
            crate::name!("ballistics"),
            crate::name!("steel"),
        ]);
        g.players[0]
            .strategic_resources
            .insert(crate::name!("niter"), 40.0);
        g.players[0]
            .strategic_resources
            .insert(crate::name!("oil"), 40.0);
        let home = g.found_city_for(0, (6, 8), None);
        let _rival = g.found_city_for(1, (14, 8), None);
        std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            home,
            crate::rules::Yields {
                production: 25.0,
                ..Default::default()
            },
        );
        g.at_war.insert((0, 1));
        g.board_written();
        (g, home)
    }

    #[test]
    fn ranged_field_defenders_are_not_obsoleted_by_siege_or_recon_and_recovery_vetoes_siege() {
        let (g, home) = recovery_defense_board();
        let recovery = StrategicPlan {
            strategy: GrandStrategy::Recovery,
            target_player: Some(1),
            target_city: None,
            threatened_city: None,
            desired_cities: 3,
            assessed_turn: g.turn,
        };
        let ai = AdvancedAi::targeting(VictoryTarget::Science);
        let counts = ai.counts(&g, 0);

        // Field Cannon (60 ranged) must remain legal and positive even though
        // Artillery (80 bombard) and Ranger (60 recon) are both buildable.
        let field_cannon = Item::Unit {
            unit: crate::name!("field_cannon"),
        };
        let artillery = Item::Unit {
            unit: crate::name!("artillery"),
        };
        let bombard = Item::Unit {
            unit: crate::name!("bombard"),
        };
        let ranger = Item::Unit {
            unit: crate::name!("ranger"),
        };
        assert!(g.can_produce(0, home, &field_cannon));
        assert!(g.can_produce(0, home, &artillery));
        assert!(g.can_produce(0, home, &ranger));

        let fc_score = ai.production_value(&g, 0, home, &field_cannon, &recovery, &counts);
        let art_score = ai.production_value(&g, 0, home, &artillery, &recovery, &counts);
        let bom_score = ai.production_value(&g, 0, home, &bombard, &recovery, &counts);
        let rng_score = ai.production_value(&g, 0, home, &ranger, &recovery, &counts);
        assert!(
            fc_score > 0.0,
            "Field Cannon must not be obsoleted by Artillery (got {fc_score:.1})"
        );
        assert!(
            art_score <= -1_000.0 && bom_score <= -1_000.0,
            "Recovery must veto offensive siege engines (artillery={art_score:.1}, bombard={bom_score:.1})"
        );
        assert!(
            rng_score <= -1_000.0,
            "Recovery major war must veto generic range-1 recon units (ranger={rng_score:.1})"
        );

        // Check earlier eras too: Engineering must not obsolete Archer, and
        // Metal Casting + Rifling must not obsolete Crossbowman.
        let mut classical = g.clone();
        classical.players[0].techs = [
            crate::name!("archery"),
            crate::name!("masonry"),
            crate::name!("engineering"),
        ]
        .into_iter()
        .collect();
        let archer = Item::Unit {
            unit: crate::name!("archer"),
        };
        let catapult = Item::Unit {
            unit: crate::name!("catapult"),
        };
        assert!(
            ai.production_value(&classical, 0, home, &archer, &recovery, &counts) > 0.0,
            "Engineering Catapult must not obsolete Archer"
        );
        assert!(
            ai.production_value(&classical, 0, home, &catapult, &recovery, &counts) <= -1_000.0,
            "Recovery must veto Catapult"
        );

        let mut renaissance = g.clone();
        renaissance.players[0].techs = [
            crate::name!("archery"),
            crate::name!("machinery"),
            crate::name!("metal_casting"),
            crate::name!("rifling"),
        ]
        .into_iter()
        .collect();
        let crossbow = Item::Unit {
            unit: crate::name!("crossbowman"),
        };
        assert!(
            ai.production_value(&renaissance, 0, home, &crossbow, &recovery, &counts) > 0.0,
            "Metal Casting Bombard and Rifling Ranger must not obsolete Crossbowman"
        );

        // Frozen rivals preserve legacy behavior bit-for-bit.
        let mut frozen = ai;
        frozen.set_rival_rules_frozen();
        assert!(
            frozen.production_value(&g, 0, home, &artillery, &recovery, &counts) > 0.0,
            "frozen rival chair retains legacy Recovery siege valuation"
        );
        assert!(
            frozen.production_value(&g, 0, home, &field_cannon, &recovery, &counts) <= -1_000.0,
            "frozen rival chair retains legacy Artillery-over-Field-Cannon role bucket"
        );
    }

    #[test]
    fn conquest_trains_bounded_siege_and_wartime_unwalled_cities_value_walls() {
        let (mut g, home) = recovery_defense_board();
        // Remove Steel in the walls sub-check so Urban Defenses do not already
        // give `home` 400 wall HP, and give the enemy a real army so the war
        // threat is credible.
        let mut unwalled_g = g.clone();
        unwalled_g.players[0].techs.remove(&crate::name!("steel"));
        unwalled_g.spawn_test_unit("knight", 1, (13, 8));
        unwalled_g.spawn_test_unit("knight", 1, (14, 9));
        unwalled_g.board_written();
        let rival_city = g.player_city_ids(1)[0];
        let walls = Item::Building {
            building: crate::name!("walls"),
        };
        let artillery = Item::Unit {
            unit: crate::name!("artillery"),
        };
        let ai = AdvancedAi::targeting(VictoryTarget::Domination);

        // Unwalled city in Recovery values Ancient Walls positively instead of 0,
        // and threatened unwalled city values Ancient Walls strongly.
        let recovery = StrategicPlan {
            strategy: GrandStrategy::Recovery,
            target_player: Some(1),
            target_city: None,
            threatened_city: None,
            desired_cities: 3,
            assessed_turn: unwalled_g.turn,
        };
        let unwalled_counts = ai.counts(&unwalled_g, 0);
        let recovery_walls =
            ai.production_value(&unwalled_g, 0, home, &walls, &recovery, &unwalled_counts);
        assert!(
            recovery_walls > 35.0,
            "unwalled Recovery city must value Ancient Walls positively (got {recovery_walls:.1})"
        );
        let threatened_recovery = StrategicPlan {
            threatened_city: Some(home),
            ..recovery.clone()
        };
        let threatened_walls = ai.production_value(
            &unwalled_g,
            0,
            home,
            &walls,
            &threatened_recovery,
            &unwalled_counts,
        );
        assert!(
            threatened_walls > 90.0 && threatened_walls > recovery_walls,
            "threatened unwalled city must prioritize Ancient Walls (got {threatened_walls:.1})"
        );

        // Conquest with an offensive target still trains siege guns up to the cap,
        // then vetoes surplus siege once 2 are already fielded.
        let counts = ai.counts(&g, 0);
        let conquest = StrategicPlan {
            strategy: GrandStrategy::Conquest,
            target_player: Some(1),
            target_city: Some(rival_city),
            threatened_city: None,
            desired_cities: 3,
            assessed_turn: g.turn,
        };
        assert!(
            ai.production_value(&g, 0, home, &artillery, &conquest, &counts) > 0.0,
            "Conquest with a target city still values siege weapons"
        );
        g.spawn_test_unit("artillery", 0, (7, 8));
        g.spawn_test_unit("artillery", 0, (8, 8));
        let capped_counts = ai.counts(&g, 0);
        assert!(
            ai.production_value(&g, 0, home, &artillery, &conquest, &capped_counts) <= -1_000.0,
            "Conquest caps surplus siege weapons to preserve combined-arms army mix"
        );

        // Frozen rival retains historical 0.0 walls value when not threatened.
        let mut frozen = ai;
        frozen.set_rival_rules_frozen();
        assert_eq!(
            frozen.production_value(&unwalled_g, 0, home, &walls, &recovery, &unwalled_counts),
            0.0,
            "frozen rival chair preserves legacy 0.0 unthreatened wall score"
        );
    }

    /// One Musician waiting before Radio asked for a Theater Square in city
    /// after city, and for an Amphitheater and a museum in each.
    #[test]
    fn a_waiting_creator_is_housed_once() {
        let mut g = Game::new_full(2, 40, 24, 404_099, 250, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.resource = None;
            tile.hills = false;
        }
        let theater = crate::name!("theater_square");
        let amphitheater = crate::name!("amphitheater");
        let cities: Vec<u32> = [(6, 8), (12, 8), (18, 8)]
            .into_iter()
            .map(|pos| g.found_city_for(0, pos, None))
            .collect();
        let (first, second, third) = (cities[0], cities[1], cities[2]);
        for &cid in &[first, second] {
            let pos = g.nbrs(g.cities[&cid].pos).into_iter().next().unwrap();
            g.map.tiles.get_mut(&pos).unwrap().district = Some(theater);
            let city = g.cities.get_mut(&cid).unwrap();
            city.districts.insert(theater, pos);
        }
        let wait = |g: &mut Game, kinds: &[&str]| {
            g.players[0].live_great_person_activation_needs = kinds
                .iter()
                .map(|kind| crate::game::LiveGreatPersonActivationNeed {
                    kind: kind.to_string(),
                    individual: None,
                    required_district: None,
                    required_missing_building: None,
                    required_great_work: None,
                })
                .collect();
        };
        let rung = |g: &Game, cid: u32| {
            AdvancedAi::homeless_great_work_building_match(
                g,
                0,
                cid,
                amphitheater,
                &g.rules.buildings["amphitheater"],
                AdvancedAi::unserved_great_work_needs(g, 0, cid),
            )
        };

        // No building holds music before Radio.
        wait(&mut g, &["musician", "musician"]);
        assert_eq!(AdvancedAi::homeless_theater_square_bonus(&g, 0, third), 0.0);
        assert_eq!(rung(&g, second), (0, false));
        g.players[0].techs.insert(crate::name!("radio"));
        assert_eq!(rung(&g, second), (0, true));

        // Two standing Theater Squares can still raise what two Artists need,
        // and three Artists ask for one more.
        wait(&mut g, &["artist", "artist"]);
        assert_eq!(AdvancedAi::homeless_theater_square_bonus(&g, 0, third), 0.0);
        wait(&mut g, &["artist", "artist", "artist"]);
        assert!(AdvancedAi::homeless_theater_square_bonus(&g, 0, third) > 0.0);

        // One Amphitheater on the way opens the museum's place, and houses the
        // one Writer. The city that builds it keeps its reason.
        wait(&mut g, &["artist"]);
        assert_eq!(rung(&g, second), (0, true));
        g.cities.get_mut(&first).unwrap().queue = vec![Item::Building {
            building: amphitheater,
        }];
        assert_eq!(rung(&g, second), (0, false));
        assert_eq!(rung(&g, first), (0, true));
        wait(&mut g, &["writer"]);
        assert_eq!(rung(&g, second), (0, false));
        assert!(rung(&g, first).0 > 0);
    }

    #[test]
    fn homeless_great_creators_lift_veto_drive_new_theaters_and_cap_festivals() {
        let mut g = Game::new_full(2, 24, 16, 404_099, 250, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        g.barb_camps.clear();
        g.barb_naval_camps.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.resource = None;
            tile.hills = false;
        }
        let city_a = g.found_city_for(0, (6, 8), None);
        let city_b = g.found_city_for(0, (12, 8), None);
        g.found_city_for(1, (18, 8), None);
        g.cities.get_mut(&city_a).unwrap().pop = 7;
        g.cities.get_mut(&city_b).unwrap().pop = 7;
        g.players[0].civics.extend([
            crate::name!("drama_poetry"),
            crate::name!("humanism"),
            crate::name!("opera_ballet"),
        ]);
        g.players[0].techs.insert(crate::name!("radio"));

        // City A has a completed Theater Square whose Amphitheater and Art
        // Museum are already built (full). City B has no Theater Square yet.
        let theater_pos = g
            .wdisk(g.cities[&city_a].pos, 1)
            .into_iter()
            .find(|&p| p != g.cities[&city_a].pos)
            .unwrap();
        g.map.tiles.get_mut(&theater_pos).unwrap().district = Some(crate::name!("theater_square"));
        g.cities
            .get_mut(&city_a)
            .unwrap()
            .districts
            .insert(crate::name!("theater_square"), theater_pos);
        g.cities
            .get_mut(&city_a)
            .unwrap()
            .buildings
            .push(crate::name!("amphitheater"));
        g.cities
            .get_mut(&city_a)
            .unwrap()
            .buildings
            .push(crate::name!("art_museum"));

        let new_theater_pos = g
            .wdisk(g.cities[&city_b].pos, 1)
            .into_iter()
            .find(|&p| p != g.cities[&city_b].pos)
            .unwrap();
        let new_theater = Item::District {
            district: crate::name!("theater_square"),
            pos: new_theater_pos,
        };
        let broadcast_center = Item::Building {
            building: crate::name!("broadcast_center"),
        };
        let festival = Item::Project {
            project: crate::name!("theater_square_festival"),
        };
        let recovery = StrategicPlan {
            strategy: GrandStrategy::Recovery,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 4,
            assessed_turn: g.turn,
        };

        let sci_ai = AdvancedAi::targeting(VictoryTarget::Science);
        let cult_ai = AdvancedAi::targeting(VictoryTarget::Culture);
        let culture_plan = StrategicPlan {
            strategy: GrandStrategy::Culture,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 4,
            assessed_turn: g.turn,
        };
        let counts = sci_ai.counts(&g, 0);

        // Baseline: without homeless creators, a Science seat vetoes Broadcast Center,
        // Recovery scores no homeless-creator bonus on a new Theater Square, and a
        // Culture seat values Theater Square Festival positively.
        assert_eq!(
            sci_ai.production_value(&g, 0, city_a, &broadcast_center, &recovery, &counts),
            -10_000.0
        );
        let baseline_theater =
            sci_ai.production_value(&g, 0, city_b, &new_theater, &recovery, &counts);
        let baseline_festival =
            cult_ai.production_value(&g, 0, city_a, &festival, &culture_plan, &counts);
        assert!(
            baseline_festival > 0.0,
            "Culture seat values Theater Square Festival without homeless creators (got {baseline_festival:.1})"
        );

        // Add two homeless creators (one Artist whose museum slots are full,
        // and one Musician waiting for a Broadcast Center).
        let need = |kind: &str| crate::game::LiveGreatPersonActivationNeed {
            kind: kind.to_string(),
            individual: None,
            required_district: None,
            required_missing_building: None,
            required_great_work: None,
        };
        g.players[0]
            .live_great_person_activation_needs
            .extend([need("artist"), need("musician")]);

        // 1. Non-Culture veto lifts for matching slot building and strongly values it.
        let homeless_broadcast =
            sci_ai.production_value(&g, 0, city_a, &broadcast_center, &recovery, &counts);
        assert!(
            homeless_broadcast > 0.0,
            "homeless Musician must lift Science veto on Broadcast Center (got {homeless_broadcast:.1})"
        );

        // 2. City B without a Theater Square gains a strong bonus even in Recovery.
        let homeless_theater =
            sci_ai.production_value(&g, 0, city_b, &new_theater, &recovery, &counts);
        assert!(
            homeless_theater > baseline_theater + 5.0,
            "full existing Theaters + homeless creators must drive new Theater Square in City B: {homeless_theater:.1} vs {baseline_theater:.1}"
        );

        // 3. Theater Square Festival is refused when 2+ creators are already homeless.
        assert_eq!(
            cult_ai.production_value(&g, 0, city_a, &festival, &culture_plan, &counts),
            -10_000.0,
            "refuse Theater Square Festival while 2+ Great Creators are already homeless"
        );

        // 4. Frozen rivals preserve legacy veto and scores.
        let mut frozen_sci = sci_ai;
        frozen_sci.set_rival_rules_frozen();
        let mut frozen_cult = cult_ai;
        frozen_cult.set_rival_rules_frozen();
        assert_eq!(
            frozen_sci.production_value(&g, 0, city_a, &broadcast_center, &recovery, &counts),
            -10_000.0
        );
        assert_eq!(
            frozen_sci.production_value(&g, 0, city_b, &new_theater, &recovery, &counts),
            baseline_theater
        );
        assert_eq!(
            frozen_cult.production_value(&g, 0, city_a, &festival, &culture_plan, &counts),
            baseline_festival
        );
    }

    #[test]
    fn solvent_science_recovery_vetoes_commercial_hub_investment_and_keeps_scientist_affinity() {
        let mut g = Game::new(4, 24, 16, 420_003, 250, 0);
        g.turn = 140;
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        let cid = g.player_city_ids(0)[0];
        crate::game::install_test_district(&mut g, cid, "commercial_hub");
        crate::game::install_test_district(&mut g, cid, "campus");
        g.cities
            .get_mut(&cid)
            .unwrap()
            .buildings
            .push(crate::name!("market"));
        g.cities
            .get_mut(&cid)
            .unwrap()
            .buildings
            .push(crate::name!("library"));
        g.players[0].gold = 350.0;
        g.players[0].gold_per_turn = 15.0;
        g.at_war.insert((0, 1));
        g.board_written();

        let recovery = StrategicPlan {
            strategy: GrandStrategy::Recovery,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        let sci = AdvancedAi::targeting(VictoryTarget::Science);
        let mut frozen = sci.clone();
        frozen.set_rival_rules_frozen();

        // Solvent Science seat in war Recovery refuses Commercial Hub Investment.
        assert_eq!(
            sci.district_project_value(&g, 0, cid, "commercial_hub_investment", &recovery),
            -10_000.0,
            "solvent Science seat in Recovery must not spam Commercial Hub Investment"
        );
        // Frozen rival keeps legacy behavior.
        assert!(
            frozen.district_project_value(&g, 0, cid, "commercial_hub_investment", &recovery) > 0.0
        );
        // Insolvent Science seat in Recovery still allows Commercial Hub Investment.
        let mut broke = g.clone();
        broke.players[0].gold = 10.0;
        broke.players[0].gold_per_turn = -15.0;
        assert!(
            sci.district_project_value(&broke, 0, cid, "commercial_hub_investment", &recovery)
                > 0.0
        );
        // Solvent Science seat in Recovery values Campus Research Grants higher
        // than frozen Recovery (Scientist affinity 2.5 vs off-lane 0.85).
        assert!(
            sci.district_project_value(&g, 0, cid, "campus_research_grants", &recovery)
                > frozen.district_project_value(&g, 0, cid, "campus_research_grants", &recovery)
        );

        // Solvent Religion seat in war Recovery also vetoes Commercial Hub
        // Investment instead of displacing Amenities/units, while Diplomacy
        // keeps its Merchant project lane.
        let rel = AdvancedAi::targeting(VictoryTarget::Religion);
        assert_eq!(
            rel.district_project_value(&g, 0, cid, "commercial_hub_investment", &recovery),
            -10_000.0
        );
        let diplo = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        assert!(
            diplo.district_project_value(&g, 0, cid, "commercial_hub_investment", &recovery) > 0.0
        );

        // Domination seat with no Religion and no Great Prophets remaining
        // vetoes off-lane Holy Site Prayers, while frozen keeps legacy value.
        crate::game::install_test_district(&mut g, cid, "holy_site");
        g.cities
            .get_mut(&cid)
            .unwrap()
            .buildings
            .push(crate::name!("shrine"));
        for rival in 1..4 {
            g.players[rival].religion = Some(format!("Faith{rival}"));
        }
        g.players[0].religion = None;
        g.board_written();
        let dom = AdvancedAi::targeting(VictoryTarget::Domination);
        let mut frozen_dom = dom.clone();
        frozen_dom.set_rival_rules_frozen();
        let conquest = StrategicPlan {
            strategy: GrandStrategy::Conquest,
            target_player: Some(1),
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        assert!(g.religions_founded() >= g.max_religions());
        assert_eq!(
            dom.district_project_value(&g, 0, cid, "holy_site_prayers", &conquest),
            -10_000.0,
            "Domination seat with no Religion and no Prophets left must veto Holy Site Prayers"
        );
        assert!(
            frozen_dom.district_project_value(&g, 0, cid, "holy_site_prayers", &conquest) > 0.0
        );
    }
}
