//! Culture offense builds the Theater chain and opens tourism markets;
//! defense refuses to finance a rival's finish and raises a reachable bar.

use super::{AdvancedAi, GrandStrategy, StrategicPlan, VictoryTarget};
use crate::game::{Game, Item, QuickDeal};
use crate::name::Name;
use std::collections::BTreeSet;

mod native_heritage;

/// An explicit Culture target must keep valuing Theater Squares and their
/// buildings while the temporary war posture is Expansion, Conquest or
/// Recovery. Those postures are allowed to price defense and expansion first,
/// but letting them erase the theater lane leaves the target with no new
/// tourism sources to host its existing chain.
const CULTURE_TARGETED_THEATER_POSTURE_BONUS: f64 = 850.0;

/// Version one prepares at half the culture-victory bar. The Emperor ladder
/// (`docs/civ6_ladder.json`) lost most of its games to a rival culture
/// finish between turns 155 and 208, and one game with that defence in
/// place still lost at t177: by the time a rival shows 50 percent the
/// Theater chain, the policy cards and the trade denial all arrive late.
pub(super) const CULTURE_THREAT_PRESSURE: i32 = 50;

/// Earlier threshold for refusing Open Borders (+25% rival Tourism multiplier,
/// `Base/Assets/Gameplay/Data/GlobalParameters.xml:575`) and World Congress
/// `heritage_organization` Outcome B bans in Industrial+.
pub(super) const CULTURE_OPEN_BORDERS_PRESSURE: i32 = 35;

/// Minimum foreign tourists before Industrial+ tourism hygiene activates, so
/// low-denominator early-game ratios (e.g. 5/14) never distort diplomacy.
pub(super) const CULTURE_THREAT_MIN_TOURISTS: i64 = 25;

/// Proactive Atomic/Information `music_censorship` threshold when foreign
/// civics (`cold_war`) are hidden.
pub(super) const CULTURE_ATOMIC_CENSORSHIP_PRESSURE: i32 = 60;

impl AdvancedAi {
    /// A solo seat in a simulated Culture race with at least three
    /// majors. Live seats, frozen opponents and BBG keep their own plans.
    pub(super) fn plays_culture_free_for_all(&self, g: &Game, pid: usize) -> bool {
        self.plays_planning_rules()
            && g.victory_conditions.culture
            && !self.plays_as_a_live_seat(g, pid)
            && !g.base_ruleset.uses_bbg()
            && Self::rivals_without_teams(g, pid).is_some_and(|rivals| rivals > 1)
    }

    pub(super) fn racing_for_visitors(&self, g: &Game, pid: usize) -> bool {
        self.active_victory_target(g) == Some(VictoryTarget::Culture)
            && !self.lane_lost
            && self.plays_culture_free_for_all(g, pid)
    }

    /// Nationalism opens the Faith reserve for Rock Bands. A distant war
    /// can leave that Faith in the treasury through the end of the game.
    /// Keep military targets, direct counters to another victory and the
    /// stored assessment intact. If a city is threatened and any city was
    /// hit this turn or in the previous three, keep the wartime plan.
    pub(super) fn keep_culture_plan(&self, g: &Game, pid: usize, plan: &mut StrategicPlan) {
        if !matches!(
            plan.strategy,
            GrandStrategy::Expansion | GrandStrategy::Recovery
        ) || !g.players[pid].civics.contains(&crate::name!("nationalism"))
            || !self.racing_for_visitors(g, pid)
        {
            return;
        }
        if plan.threatened_city.is_some()
            && g.cities.values().any(|city| {
                city.owner == pid
                    && city.last_attacked > 0
                    && g.turn.saturating_sub(city.last_attacked) <= 3
            })
        {
            return;
        }
        if plan.assessed_turn == g.turn {
            crate::think!(self.journal(), Strategy, Strategy,
                   "Keeping the Culture plan during {}", plan.strategy.as_str();
                   "after Nationalism the economy can fund Rock Bands while the army keeps its targets");
        }
        plan.strategy = GrandStrategy::Culture;
    }

    /// Compare the Tourism lost to differing governments across known
    /// markets. A visitor from the rival with the most domestic tourists
    /// also lowers the bar by one, so that market counts twice. When
    /// governments are split, a zero-intolerance government can beat
    /// any single match. On a tie take the first modern government.
    pub(super) fn tourism_government(
        g: &Game,
        pid: usize,
        unlocked: impl Fn(&str) -> bool,
    ) -> Option<String> {
        let player = &g.players[pid];
        let current = player.government.as_deref()?;
        let rules = &g.rules.governments;
        let mut choices = rules
            .iter()
            .filter(|(id, spec)| {
                spec.tourism_intolerance > 0.0
                    && unlocked(id.as_str())
                    && !player.past_governments.contains(id.as_str())
            })
            .peekable();
        choices.peek()?;

        let _memo = g.query_memo();
        let markets: Vec<_> = g
            .players
            .iter()
            .filter(|p| p.id != pid && p.alive && p.is_major() && g.has_met(pid, p.id))
            .filter_map(|p| {
                let id = p.government.as_deref()?;
                Some((p.id, id, rules.get(id)?.tourism_intolerance))
            })
            .collect();
        let &(leader, _, _) = markets
            .iter()
            .max_by_key(|&&(id, _, _)| (g.domestic_tourists(id), id))?;
        // The government term of Game::international_tourism_multiplier.
        let loss = |candidate: &str, own: f64| {
            markets
                .iter()
                .map(|&(id, government, other)| {
                    if government == candidate {
                        0.0
                    } else if id == leader {
                        2.0 * (own + other)
                    } else {
                        own + other
                    }
                })
                .sum::<f64>()
        };
        let here = rules.get(current)?.tourism_intolerance;
        let stay = loss(current, here);
        let (best, cost) = choices
            .map(|(id, spec)| (id.as_str(), loss(id.as_str(), spec.tourism_intolerance)))
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        let take = cost < stay || (cost == stay && here == 0.0);
        Some(if take { best } else { current }.to_owned())
    }

    /// After the core tourism technologies, Culture stops compulsory Campus
    /// investment. Ordinary production scoring can still choose science.
    pub(super) fn culture_releases_science_claims(&self, g: &Game, pid: usize) -> bool {
        g.victory_conditions.culture
            && self.active_victory_target(g) == Some(VictoryTarget::Culture)
            && [
                crate::name!("flight"),
                crate::name!("radio"),
                crate::name!("computers"),
            ]
            .into_iter()
            .all(|tech| g.players[pid].techs.contains(&tech))
    }

    pub(super) fn culture_museum_unlock_goal(&self, g: &Game, pid: usize) -> Option<&'static str> {
        if g.players[pid]
            .civics
            .contains(&crate::name!("natural_history"))
        {
            return None;
        }
        (g.player_city_ids(pid).into_iter().any(|cid| {
            g.cities[&cid]
                .buildings
                .contains(&crate::name!("archaeological_museum"))
        }) && g.can_house_additional_great_work(pid, "artifact"))
        .then_some("natural_history")
    }

    /// Civic that unlocks Rock Bands under the active ruleset (`cold_war` in
    /// stock Gathering Storm; `space_race` in BBG 7.5.1).
    pub(super) fn rock_band_civic(g: &Game) -> Name {
        g.rules
            .units
            .get("rock_band")
            .and_then(|spec| spec.civic)
            .unwrap_or_else(|| crate::name!("cold_war"))
    }

    /// Whether the active ruleset unlocks Rock Bands at `cold_war` (stock
    /// Gathering Storm) rather than a later civic such as BBG's `space_race`.
    pub(super) fn rock_bands_unlock_at_cold_war(g: &Game) -> bool {
        Self::rock_band_civic(g) == crate::name!("cold_war")
    }

    /// Once the Faith unlock and eight policy slots are secured, a museum's
    /// worth of housed art/artifacts should earn Heritage Tourism before a
    /// later government. Native 080217Z had nine works of art at turn 170,
    /// but Corporate Libertarianism's route left Cultural Heritage unlearned.
    pub(super) fn culture_heritage_unlock_goal(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<&'static str> {
        let player = &g.players[pid];
        let slots = g.gov_slots(pid);
        let min_slots = if self.plays_planning_rules() { 6 } else { 8 };
        let needs_cold_war = Self::rock_bands_unlock_at_cold_war(g);
        if !self.culture_cold_war_window
            || self.lane_lost
            || !g.victory_conditions.culture
            || (needs_cold_war && !player.civics.contains(&crate::name!("cold_war")))
            || player.civics.contains(&crate::name!("cultural_heritage"))
            || slots.military + slots.economic + slots.diplomatic + slots.wildcard < min_slots
        {
            return None;
        }
        let works: usize = g
            .housed_great_works(pid)
            .values()
            .map(|housed| {
                housed.get("art").copied().unwrap_or(0)
                    + housed.get("artifact").copied().unwrap_or(0)
            })
            .sum();
        (works >= 3).then_some("cultural_heritage")
    }

    /// Whether `civic` carries a positive `effect` bonus in the active
    /// ruleset's compiled `tree_effects` (for example `opera_ballet`
    /// `+100%` Writing Tourism and `cultural_hegemony` `+25%` empire Tourism
    /// under `BaseRuleset::CplPractice` / BBG Default victory settings).
    fn civic_grants_tree_effect(g: &Game, civic: &str, effect: &str) -> bool {
        g.rules
            .tree_effects
            .get(effect)
            .is_some_and(|sources| sources.civics.iter().any(|(c, v)| *c == civic && *v > 0.0))
    }

    /// `culture-cold-war-window` changes only the order of the Culture civic
    /// milestones. Cold War is otherwise reached through the later Space Race
    /// goal. It does not bypass government, survival, or Great Person goals in
    /// the caller, and the unchanged purchase pass still pays for every band.
    pub(super) fn culture_civic_goal(&self, g: &Game, pid: usize) -> Option<&'static str> {
        if !Self::rock_bands_unlock_at_cold_war(g) && g.victory_conditions.culture {
            // Under BBG Default / CPL victory rules (`BaseRuleset::CplPractice`),
            // `opera_ballet` is an optional leaf civic granting +100% Writing
            // Tourism (`mods/cpl-practice/tree_effects.json`). Grab it right
            // after `humanism` whenever the empire already houses at least two
            // Great Works of Writing.
            if Self::civic_grants_tree_effect(g, "opera_ballet", "writing_tourism_pct")
                && g.players[pid].civics.contains(&crate::name!("humanism"))
                && !g.players[pid]
                    .civics
                    .contains(&crate::name!("opera_ballet"))
            {
                let writings: usize = g
                    .housed_great_works(pid)
                    .values()
                    .map(|housed| housed.get("writing").copied().unwrap_or(0))
                    .sum();
                if writings >= 2 {
                    return Some("opera_ballet");
                }
            }
        }
        let cpl_hegemony = !Self::rock_bands_unlock_at_cold_war(g)
            && g.victory_conditions.culture
            && Self::civic_grants_tree_effect(g, "cultural_hegemony", "tourism_pct");
        let goals: &[&str] =
            if !Self::rock_bands_unlock_at_cold_war(g) && g.victory_conditions.culture {
                // Under BBG 7.5.1 Rock Bands move to Space Race, so Conservation,
                // Cultural Heritage (+100% Art/Artifact Tourism), and
                // Environmentalism (+25% empire Tourism) come before Cold War.
                // Once a planning BBG Culture empire already holds a Neighborhood
                // (40 Prod in BBG), prioritize Capitalism for the +10 Tourism
                // Shopping Mall right after Conservation, and route Social Media
                // (+50% Trade Route Tourism via Online Communities) — plus
                // Cultural Hegemony (+25% empire Tourism under CPL victory
                // rules) — ahead of Cold War / Professional Sports.
                let has_neighborhood = self.plays_planning_rules()
                    && g.player_city_ids(pid).into_iter().any(|cid| {
                        g.cities[&cid]
                            .districts
                            .keys()
                            .any(|d| g.district_family(*d) == "neighborhood")
                    });
                if has_neighborhood {
                    if cpl_hegemony {
                        &[
                            "humanism",
                            "conservation",
                            "capitalism",
                            "cultural_heritage",
                            "environmentalism",
                            "space_race",
                            "social_media",
                            "cultural_hegemony",
                            "cold_war",
                            "professional_sports",
                        ]
                    } else {
                        &[
                            "humanism",
                            "conservation",
                            "capitalism",
                            "cultural_heritage",
                            "environmentalism",
                            "space_race",
                            "social_media",
                            "cold_war",
                            "professional_sports",
                        ]
                    }
                } else if self.plays_planning_rules() {
                    if cpl_hegemony {
                        &[
                            "humanism",
                            "conservation",
                            "cultural_heritage",
                            "environmentalism",
                            "space_race",
                            "social_media",
                            "cultural_hegemony",
                            "capitalism",
                            "cold_war",
                            "professional_sports",
                        ]
                    } else {
                        &[
                            "humanism",
                            "conservation",
                            "cultural_heritage",
                            "environmentalism",
                            "space_race",
                            "social_media",
                            "capitalism",
                            "cold_war",
                            "professional_sports",
                        ]
                    }
                } else if cpl_hegemony {
                    &[
                        "humanism",
                        "conservation",
                        "cultural_heritage",
                        "environmentalism",
                        "space_race",
                        "cultural_hegemony",
                        "cold_war",
                        "professional_sports",
                        "social_media",
                    ]
                } else {
                    &[
                        "humanism",
                        "conservation",
                        "cultural_heritage",
                        "environmentalism",
                        "space_race",
                        "cold_war",
                        "professional_sports",
                        "social_media",
                    ]
                }
            } else if self.culture_cold_war_window && g.victory_conditions.culture {
                if self.victory_planning {
                    &[
                        "humanism",
                        "conservation",
                        "cold_war",
                        "cultural_heritage",
                        "environmentalism",
                        "space_race",
                        "professional_sports",
                        "social_media",
                    ]
                } else {
                    &[
                        "humanism",
                        "conservation",
                        "cold_war",
                        "professional_sports",
                        "cultural_heritage",
                        "space_race",
                        "environmentalism",
                        "social_media",
                    ]
                }
            } else {
                &[
                    "humanism",
                    "conservation",
                    "professional_sports",
                    "cultural_heritage",
                    "space_race",
                    "environmentalism",
                    "social_media",
                ]
            };
        goals.iter().copied().find(|civic| {
            g.rules.civics.contains_key(*civic)
                && !g.players[pid].civics.contains(&Name::new(civic))
        })
    }

    /// Prioritizes `cultural_heritage` (+100% Art/Artifact Tourism) and
    /// `environmentalism` (+25% empire-wide Tourism) ahead of Tier-4 government
    /// filler once Cold War (or Conservation under BBG) and a Tier-3 government
    /// (8+ policy slots) are held.
    pub(super) fn culture_post_cold_war_tourism_civic(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
        plan: &StrategicPlan,
    ) -> Option<&'static str> {
        if !self.victory_planning
            || !self.culture_cold_war_window
            || self.lane_lost
            || !g.victory_conditions.culture
            || objective != GrandStrategy::Culture
            || (plan.strategy == GrandStrategy::Recovery && !self.plays_planning_rules())
            || plan.threatened_city.is_some()
        {
            return None;
        }
        let player = &g.players[pid];
        let slots = g.gov_slots(pid);
        let gate_met = if Self::rock_bands_unlock_at_cold_war(g) {
            player.civics.contains(&crate::name!("cold_war"))
        } else {
            player.civics.contains(&crate::name!("conservation"))
        };
        if !gate_met || slots.military + slots.economic + slots.diplomatic + slots.wildcard < 8 {
            return None;
        }
        if self.plays_planning_rules() && !Self::rock_bands_unlock_at_cold_war(g) {
            let milestones: &[&str] =
                if Self::civic_grants_tree_effect(g, "cultural_hegemony", "tourism_pct") {
                    &[
                        "cultural_heritage",
                        "environmentalism",
                        "space_race",
                        "social_media",
                        "cultural_hegemony",
                        "capitalism",
                    ]
                } else {
                    &[
                        "cultural_heritage",
                        "environmentalism",
                        "space_race",
                        "social_media",
                        "capitalism",
                    ]
                };
            milestones.iter().copied().find(|civic| {
                g.rules.civics.contains_key(*civic) && !player.civics.contains(&Name::new(civic))
            })
        } else {
            ["cultural_heritage", "environmentalism"]
                .into_iter()
                .find(|civic| {
                    g.rules.civics.contains_key(*civic)
                        && !player.civics.contains(&Name::new(civic))
                })
        }
    }

    /// Finish the available Rock Band unlock (`cold_war` in stock GS,
    /// `space_race` in BBG 7.5.1) when the Culture seat can already buy a
    /// band and knows a venue. On native Deity turn 162 of 20261128T143556Z,
    /// Monarchy and Ideology were in hand and 2,476 Faith was banked. Class
    /// Struggle and Suffrage still took the slots before Cold War, and the
    /// seat lost on turn 184 without a band. The only war was with Akkad;
    /// the Recovery posture was comparing our army to majors at peace. An
    /// isolated city-state war without a threatened home does not close the
    /// civic slot. Major-war Recovery and any threatened home still do.
    pub(super) fn funded_cold_war_goal(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        available: &[Name],
    ) -> Option<&'static str> {
        let culture_seat = self.active_victory_target(g) == Some(VictoryTarget::Culture)
            || (self.active_victory_target(g).is_none() && plan.strategy == GrandStrategy::Culture);
        let unlock = Self::rock_band_civic(g);
        let unlock_str = match unlock.as_str() {
            "space_race" => "space_race",
            _ => "cold_war",
        };
        if !self.victory_planning
            || self.lane_lost
            || !culture_seat
            || plan.threatened_city.is_some()
            || !available.contains(&unlock)
        {
            return None;
        }
        let slots = g.gov_slots(pid);
        let first_band = g.rules.units.get("rock_band")?.cost * 2.0;
        let first_band = g.game_speed.scale(first_band);
        if slots.military + slots.economic + slots.diplomatic + slots.wildcard < 6
            || g.players[pid].faith < first_band
        {
            return None;
        }
        if plan.strategy == GrandStrategy::Recovery {
            let city_state_front = plan.target_player.is_some_and(|rival| {
                g.players.get(rival).is_some_and(|p| p.alive && p.is_minor)
                    && g.is_at_war(pid, rival)
            });
            if !city_state_front || g.at_war_with_a_major(pid) {
                return None;
            }
        }
        super::band_stages::band_stages(g, pid)
            .into_iter()
            .any(|stage| {
                g.map
                    .get(stage)
                    .and_then(|tile| tile.owner_city)
                    .and_then(|cid| g.cities.get(&cid))
                    .is_some_and(|city| !g.same_team(pid, city.owner))
            })
            .then_some(unlock_str)
    }

    /// `(min_world_era, min_foreign_tourists, min_pressure_pct)` for
    /// trade-denial, Great Work heist targeting, Research Alliance cutoff,
    /// international trade-route redirection, and domestic-tourist defense.
    ///
    /// Smaller and Barbarian-active boards keep the stock 50% threshold
    /// (`world_era >= 4`, 25 foreign tourists for trade-route redirection). On
    /// large No-Barbarians planning boards, nudges activation modestly earlier
    /// to 45% (`world_era >= 4`, 20 foreign tourists) so trade denial, heist
    /// spies, and domestic Culture defense engage before the 50% mark without
    /// triggering Renaissance false alarms on Science/adaptive empires.
    /// Whether the active ruleset uses an accelerated visitor threshold below
    /// Gathering Storm's 200 Tourism per starting major (for example 150 under
    /// `BaseRuleset::CplPractice` / BBG Default `"Earliest Culture"`).
    fn accelerated_tourism_victory_rules(&self, g: &Game) -> bool {
        self.plays_planning_rules() && g.rules.parameters.tourism_tourism_to_move_citizen < 200.0
    }

    pub(super) fn culture_trade_threat_thresholds(&self, g: &Game) -> (usize, i64, i32) {
        if self.accelerated_tourism_victory_rules(g) {
            return (3, 15, 38);
        }
        if !self.large_no_barbarians_planning_game(g) {
            return (4, CULTURE_THREAT_MIN_TOURISTS, CULTURE_THREAT_PRESSURE);
        }
        (4, 20, 45)
    }

    fn is_early_large_nobarb_culture_threat(&self, g: &Game, rival: usize, pressure: i32) -> bool {
        if !self.large_no_barbarians_planning_game(g) && !self.accelerated_tourism_victory_rules(g)
        {
            return false;
        }
        let (min_era, min_tourists, min_pressure) = self.culture_trade_threat_thresholds(g);
        g.world_era >= min_era
            && g.foreign_tourists(rival) >= min_tourists
            && pressure >= min_pressure
    }

    /// Under BBG 7.5.1 (`VictoryCulturalSetting=2`, 150 Tourism per tourist),
    /// Culture victories finish as early as turns 121-137 (just 10-15 turns
    /// after Industrial Era opens). Wake domestic-tourist bar defense (and ONLY
    /// domestic-bar defense, leaving trade denial and alliance pacts unchanged)
    /// from Renaissance (`world_era >= 3`) at `>= 12` foreign tourists and
    /// `>= 30%` pressure; `culture_defense_urgency` still restricts activation
    /// strictly to seats already within 75% of the global domestic tourist bar.
    fn is_early_large_nobarb_bbg_bar_defense(&self, g: &Game, rival: usize, pressure: i32) -> bool {
        (self.large_no_barbarians_planning_game(g) || self.accelerated_tourism_victory_rules(g))
            && g.base_ruleset.uses_bbg()
            && g.world_era >= 3
            && g.foreign_tourists(rival) >= 12
            && pressure >= 30
    }

    /// Public counters, not score or our own small domestic total. Firaxis's
    /// WorldRankings.lua:1674-1687 compares visitors with the largest rival
    /// staycationer count. Halfway is a preparation threshold, not a forecast
    /// that the rival will win in a particular number of turns.
    pub(super) fn culture_trade_threats(&self, g: &Game, pid: usize) -> BTreeSet<usize> {
        if !self.large_no_barbarians_planning_game(g) && !self.accelerated_tourism_victory_rules(g)
        {
            return self.culture_threats_at(g, pid, CULTURE_THREAT_PRESSURE);
        }
        if !g.victory_conditions.culture {
            return BTreeSet::new();
        }
        self.rival_culture_pressures(g)
            .into_iter()
            .filter(|(rival, pressure)| {
                *rival != pid
                    && !g.same_team(pid, *rival)
                    && g.has_met(pid, *rival)
                    && (*pressure >= CULTURE_THREAT_PRESSURE
                        || self.is_early_large_nobarb_culture_threat(g, *rival, *pressure))
            })
            .map(|(rival, _)| rival)
            .collect()
    }

    /// `(min_world_era, min_foreign_tourists, min_pressure_pct)` for denying
    /// one-way Open Borders (+25% incoming Tourism), new Friendships/Alliances,
    /// and Heritage Organization boosts to a snowballing Culture rival.
    ///
    /// Under BBG 7.5.1 (`TOURISM_TOURISM_TO_MOVE_CITIZEN = 150` vs 200 in stock
    /// Gathering Storm), Culture victories accelerate a full era earlier, and
    /// 30-turn Open Borders / Friendship pacts signed at 20-25% pressure lock
    /// in +25% Tourism straight through an Industrial/Modern finish.
    pub(super) fn culture_open_borders_thresholds(g: &Game) -> (usize, i64, i32) {
        if g.base_ruleset.uses_bbg() {
            (3, 12, 20)
        } else {
            (
                4,
                CULTURE_THREAT_MIN_TOURISTS,
                CULTURE_OPEN_BORDERS_PRESSURE,
            )
        }
    }

    /// Price a grant of passage the same way whether CIVVIS offers it
    /// or the other civilization asks for it.
    pub(super) fn culture_open_borders_threats(&self, g: &Game, pid: usize) -> BTreeSet<usize> {
        g.players
            .iter()
            .filter(|p| p.alive && p.is_major() && p.id != pid)
            .map(|p| p.id)
            .filter(|&rival| self.is_culture_open_borders_threat(g, pid, rival))
            .collect()
    }

    fn culture_threats_at(&self, g: &Game, pid: usize, min_pressure: i32) -> BTreeSet<usize> {
        if !self.victory_planning || !g.victory_conditions.culture {
            return BTreeSet::new();
        }
        self.rival_culture_pressures(g)
            .into_iter()
            .filter(|(rival, pressure)| {
                *rival != pid
                    && !g.same_team(pid, *rival)
                    && g.has_met(pid, *rival)
                    && *pressure >= min_pressure
            })
            .map(|(rival, _)| rival)
            .collect()
    }

    /// Keep useful economic trade and purchases available. Selling passage
    /// raises the buyer's incoming tourism modifier, while selling a Great
    /// Work sacrifices our culture as well as transferring tourism to them.
    pub(super) fn culture_deal_safe(deal: &QuickDeal, threats: &BTreeSet<usize>) -> bool {
        if deal.direction != "sell" || threats.is_empty() {
            return true;
        }
        deal.category != "great_work"
            && !(deal.item == "open_borders" && threats.contains(&deal.partner))
    }

    /// `culture-threat-early`: while a threat exists, nothing at all is sold
    /// to the threatening rival. Version one keeps luxury, strategic and
    /// Gold sales open to it, and every one of them finances the finish it
    /// is defending against. Off, exactly [`AdvancedAi::culture_deal_safe`].
    pub(super) fn culture_deal_allowed(&self, deal: &QuickDeal, threats: &BTreeSet<usize>) -> bool {
        Self::culture_deal_safe(deal, threats)
    }

    /// Zero-allocation single-rival check matching [`Self::culture_threats_at`]
    /// for hot loops (`culture_route_bonus`, `incoming_deal_value`).
    pub(super) fn is_culture_threat_at(
        &self,
        g: &Game,
        pid: usize,
        target: usize,
        min_pressure: i32,
    ) -> bool {
        if !self.victory_planning
            || !g.victory_conditions.culture
            || target == pid
            || g.same_team(pid, target)
            || !g.has_met(pid, target)
            || !g.players[target].alive
            || !g.players[target].is_major()
        {
            return false;
        }
        let foreign = g.foreign_tourists(target);
        if foreign <= 0 {
            return false;
        }
        let bar = g
            .observed_culture_target(target)
            .map(|required| (required - 1).max(1))
            .unwrap_or_else(|| {
                g.players
                    .iter()
                    .filter(|other| other.alive && other.is_major() && other.id != target)
                    .map(|other| g.domestic_tourists(other.id))
                    .max()
                    .unwrap_or(1)
                    .max(1)
            });
        let raw = (100 * foreign / bar).clamp(0, 100) as i32;
        self.engine_culture_pressure(g, target, raw) >= min_pressure
    }

    pub(super) fn is_culture_open_borders_threat(
        &self,
        g: &Game,
        pid: usize,
        target: usize,
    ) -> bool {
        let (min_era, min_tourists, min_pressure) = Self::culture_open_borders_thresholds(g);
        (g.world_era >= min_era
            && g.foreign_tourists(target) >= min_tourists
            && self.is_culture_threat_at(g, pid, target, min_pressure))
            || self.runaway_culture_trade_threat(g, pid, target)
    }

    /// Late tourism defense is useful even when someone else holds the
    /// domestic bar. Only consider censorship once a threatening opponent
    /// can field Rock Bands and is actually near the global victory bar; its
    /// amenity cost is not a low-pressure or opening-game tax.
    pub(super) fn culture_defense_cards(&self, g: &Game, pid: usize) -> Vec<&'static str> {
        if !self.victory_planning || !g.victory_conditions.culture {
            return Vec::new();
        }
        let pressures = self.rival_culture_pressures(g);
        let threats: BTreeSet<usize> = pressures
            .iter()
            .filter(|&(&rival, &pressure)| {
                rival != pid
                    && !g.same_team(pid, rival)
                    && g.has_met(pid, rival)
                    && pressure >= CULTURE_THREAT_PRESSURE
            })
            .map(|(&rival, _)| rival)
            .collect();
        if threats.is_empty() {
            return Vec::new();
        }
        let mut cards = vec!["future_counter_culture"];
        let max_threat_pressure = threats
            .iter()
            .filter_map(|rival| pressures.get(rival).copied())
            .max()
            .unwrap_or(0);
        // On a live board or native `player_decision_view`, foreign civics
        // (`cold_war` / BBG `space_race`) are hidden, and a 4-move Rock Band
        // can cross from fog and play its concert on the same turn before a
        // sighting lands on a free policy window. Once we have unlocked
        // `space_race` in Industrial+ (`world_era >= 4`, covering BBG 150-Tourism
        // midgame races that finish in Modern before global Atomic era), slot
        // `music_censorship` proactively against an imminent (`>= 60%`) rival
        // Culture threat, or in Atomic+ (`world_era >= 6`) at `>= 50%` when it
        // will not evict `international_space_agency` and fewer than two cities
        // are short on Amenities.
        let atomic_censorship = g.players[pid].civics.contains(&crate::name!("space_race"))
            && ((g.world_era >= 4 && max_threat_pressure >= CULTURE_ATOMIC_CENSORSHIP_PRESSURE)
                || (g.world_era >= 6
                    && max_threat_pressure >= CULTURE_THREAT_PRESSURE
                    && !g.players[pid]
                        .policies
                        .contains(&crate::name!("international_space_agency"))
                    && {
                        let _memo = g.query_memo();
                        g.player_city_ids(pid)
                            .into_iter()
                            .filter(|cid| g.city_amenity_surplus(&g.cities[cid]) < 0)
                            .count()
                            < 2
                    }));
        let band_civic = Self::rock_band_civic(g);
        if threats.iter().any(|rival| {
            pressures.get(rival).copied().unwrap_or(0) >= CULTURE_THREAT_PRESSURE
                && g.players[*rival].civics.contains(&band_civic)
        }) || Self::culture_visible_band_threat(g, pid, &threats)
            || atomic_censorship
        {
            cards.push("music_censorship");
        } else if g.world_era >= 4
            && g.players[pid].civics.contains(&crate::name!("space_race"))
            && threats
                .iter()
                .any(|&rival| self.tourists_closing_on_us(g, pid, rival))
        {
            // The surge is only a warning. Keep active city-state bonuses
            // ahead of this precaution, especially the Culture growing our bar.
            let mut keep = Vec::new();
            if g.players
                .iter()
                .any(|p| p.alive && p.is_city_state() && g.suzerain_of(p.id) == Some(pid))
            {
                for card in ["collective_activism", "international_space_agency"] {
                    if g.has_policy(pid, card) {
                        keep.push(card);
                    } else if g.policy_available(pid, Name::new(card)) {
                        // A change of government can reseat the deck. Wait
                        // for the ordinary plan to claim the yields first.
                        return cards;
                    }
                }
            }
            // A wildcard might already be needed by another policy.
            if g.gov_slots(pid).diplomatic > keep.len() as i64
                && Self::censorship_keeps_city_yields(g, pid)
            {
                cards.extend(keep);
                cards.push("music_censorship");
            }
        }
        cards
    }

    /// Music Censorship costs one Amenity in each city of at least ten.
    /// Compare the two happiness bands even if the card is already in.
    fn censorship_keeps_city_yields(g: &Game, pid: usize) -> bool {
        let _memo = g.query_memo();
        let active = g.has_policy(pid, "music_censorship");
        g.player_city_ids(pid).into_iter().all(|cid| {
            let city = &g.cities[&cid];
            if city.pop < 10 {
                return true;
            }
            let free = g.city_amenity_surplus(city) + i64::from(active);
            let yields = |n| g.rules.parameters.happiness_at(n).yields;
            yields(free - 1) >= yields(free)
        })
    }

    /// A negative ETA can persist while a rival goes from below half to
    /// three fifths of the visitors needed. Protect the player setting
    /// that target when the absolute gap is closing too. This is only a
    /// reason to slot Music Censorship. Leave the war and trade clocks alone.
    fn tourists_closing_on_us(&self, g: &Game, pid: usize, rival: usize) -> bool {
        use super::denial_nearest_finish::CULTURE_CURVE_MIN_SPAN;
        let Some(target) = g.observed_culture_target(rival) else {
            return false;
        };
        let Some(curve) = self.culture_curves.get(&rival) else {
            return false;
        };
        let (Some(&(start, earlier, bar)), Some(&(end, visitors, current))) =
            (curve.first(), curve.last())
        else {
            return false;
        };
        end == g.turn
            && end.saturating_sub(start) >= g.standard_duration(CULTURE_CURVE_MIN_SPAN).max(2)
            && current == target - 1
            && current == g.domestic_tourists(pid)
            && current >= bar
            && earlier >= CULTURE_THREAT_MIN_TOURISTS
            && 100 * earlier < i64::from(CULTURE_THREAT_PRESSURE) * (bar + 1)
            && 100 * visitors >= i64::from(CULTURE_ATOMIC_CENSORSHIP_PRESSURE) * target
            && current - visitors < bar - earlier
            && self.engine_culture_clock(g, rival) == Some(None)
    }

    /// The observed simulator intentionally omits foreign civic names. A
    /// visible band is direct evidence of the threat even on that board.
    /// Require an advanced public race against the global domestic-tourist
    /// bar (not merely our own smaller domestic count) and an actual sighting
    /// before paying the card's amenity cost; the passive tourism response is
    /// separate.
    fn culture_visible_band_threat(g: &Game, pid: usize, threats: &BTreeSet<usize>) -> bool {
        if !g.players[pid].civics.contains(&crate::name!("space_race")) {
            return false;
        }
        let mut visibility = None;
        g.units.values().any(|unit| {
            if unit.kind != "rock_band" || !threats.contains(&unit.owner) {
                return false;
            }
            let global_bar = g
                .players
                .iter()
                .filter(|other| other.alive && other.is_major() && other.id != unit.owner)
                .map(|other| g.domestic_tourists(other.id))
                .max()
                .unwrap_or(0)
                .max(1);
            g.foreign_tourists(unit.owner) * 100 >= global_bar * 70
                && visibility
                    .get_or_insert_with(|| g.player_visibility(pid))
                    .contains(&unit.pos)
                && g.unit_visible_to(unit.id, pid)
        })
    }

    /// A seat near the largest domestic total can become the defensive bar.
    /// A seat far below it should use diplomacy and its existing culture floor,
    /// not abandon its chosen victory for a culture race it cannot affect.
    pub(super) fn culture_defense_urgency(&self, g: &Game, pid: usize) -> f64 {
        if !self.victory_planning || !g.victory_conditions.culture {
            return 0.0;
        }
        let ours = g.domestic_tourists(pid).max(0) as f64;
        self.rival_culture_pressures(g)
            .into_iter()
            .filter(|(rival, pressure)| {
                *rival != pid
                    && !g.same_team(pid, *rival)
                    && g.has_met(pid, *rival)
                    && (*pressure >= CULTURE_THREAT_PRESSURE
                        || self.is_early_large_nobarb_culture_threat(g, *rival, *pressure)
                        || self.is_early_large_nobarb_bbg_bar_defense(g, *rival, *pressure))
            })
            .map(|(rival, pressure)| {
                let bar = g
                    .observed_culture_target(rival)
                    .map(|required| (required - 1).max(1))
                    .unwrap_or_else(|| {
                        g.players
                            .iter()
                            .filter(|p| p.id != rival && p.alive && p.is_major())
                            .map(|p| g.domestic_tourists(p.id))
                            .max()
                            .unwrap_or(1)
                            .max(1)
                    }) as f64;
                let threshold = if super::exp_wave1::exp_on(super::exp_wave1::CDEF_BAR)
                    && self.large_no_barbarians_planning_game(g)
                    && g.base_ruleset.uses_bbg()
                {
                    0.55
                } else {
                    0.75
                };
                if ours < bar * threshold {
                    0.0
                } else {
                    pressure as f64 / 100.0
                }
            })
            .fold(0.0, f64::max)
    }

    /// The seat setting the target can start its Theater chain before
    /// there is a meaningful visitor count. Give it the usual early BBG
    /// construction weight. In replay, raising general urgency displaced
    /// Liberalism and Serfdom for one Theater in Series 5 Game 15.
    fn early_theater_defense(&self, g: &Game, pid: usize) -> bool {
        if !self.culture_reads_the_engine_clock
            || !g.base_ruleset.uses_bbg()
            || !self.large_no_barbarians_planning_game(g)
        {
            return false;
        }
        let bar = g.domestic_tourists(pid);
        g.players.iter().any(|rival| {
            g.observed_culture_target(rival.id)
                .is_some_and(|target| target - 1 == bar)
                && self.runaway_culture_trade_threat(g, pid, rival.id)
        })
    }

    pub(super) fn culture_race_production_bonus(
        &self,
        g: &Game,
        pid: usize,
        item: &Item,
        strategy: GrandStrategy,
        turns: f64,
    ) -> f64 {
        if !self.victory_planning || !g.victory_conditions.culture {
            return 0.0;
        }
        // Filter before looking at the world: most production candidates are
        // not cultural, and a wonder is never an emergency culture building.
        let (culture, chain) = match item {
            Item::Building { building } => {
                let spec = &g.rules.buildings[building];
                let theater = spec
                    .district
                    .is_some_and(|d| g.district_family(d) == "theater_square");
                let chain = if theater {
                    let posture_bonus = if self.active_victory_target(g)
                        == Some(VictoryTarget::Culture)
                        && strategy != GrandStrategy::Culture
                    {
                        CULTURE_TARGETED_THEATER_POSTURE_BONUS
                    } else {
                        0.0
                    };
                    420.0
                        + spec.great_work_slots.values().sum::<i32>().max(0) as f64 * 60.0
                        + ["writer", "artist", "musician"]
                            .iter()
                            .map(|kind| spec.great_person_points.get(*kind).copied().unwrap_or(0.0))
                            .sum::<f64>()
                            * 80.0
                        + posture_bonus
                } else {
                    0.0
                };
                (spec.yields.culture.max(0.0), chain)
            }
            Item::District { district, .. } if g.district_family(*district) == "theater_square" => {
                let posture_bonus = if self.active_victory_target(g) == Some(VictoryTarget::Culture)
                    && strategy != GrandStrategy::Culture
                {
                    CULTURE_TARGETED_THEATER_POSTURE_BONUS
                } else {
                    0.0
                };
                (2.0, 500.0 + posture_bonus)
            }
            _ => return 0.0,
        };
        if culture <= 0.0 && chain <= 0.0 {
            return 0.0;
        }
        let horizon = ((g
            .max_turns
            .min(g.game_speed.turn_limit())
            .saturating_sub(g.turn) as f64
            - turns)
            .max(0.0)
            / g.standard_duration(80).max(1) as f64)
            .clamp(0.0, 1.0);
        let offense = self.active_victory_target(g) == Some(VictoryTarget::Culture)
            || (self.active_victory_target(g).is_none() && strategy == GrandStrategy::Culture);
        let defense = if culture > 0.0 && turns <= g.standard_duration(30).max(1) as f64 {
            let urgency = self.culture_defense_urgency(g, pid);
            let weight = if urgency == 0.0 && chain > 0.0 && self.early_theater_defense(g, pid) {
                0.30
            } else {
                urgency
            };
            weight * (360.0 + culture * 120.0)
        } else {
            0.0
        };
        horizon * if offense { chain.max(defense) } else { defense }
    }

    /// Canada had no Gold and income of -9.3 when Egypt offered 12 Gold.
    /// A domestic detour paid nothing. Cardiff offered 13. If redirecting
    /// a Trader risks bankruptcy this turn, compare the legal quotes that
    /// cover the deficit. The rival itself can still win if it alone pays.
    pub(super) fn solvent_route_past_culture_leader(
        &self,
        g: &Game,
        pid: usize,
        origin: u32,
        strategy: GrandStrategy,
    ) -> Option<(f64, u32)> {
        let player = &g.players[pid];
        let shortfall = -(player.gold + player.gold_per_turn);
        if !self.culture_reads_the_engine_clock
            || shortfall <= 0.0
            || g.observed_route_options.is_empty()
            || self.decision_objective(strategy) == GrandStrategy::Culture
        {
            return None;
        }
        let offers = g.route_offers_from(origin);
        let solvent = || {
            offers
                .iter()
                .filter(|&&(dest, yields)| {
                    yields.gold >= shortfall && g.can_establish_trade_route(pid, origin, dest)
                })
                .map(|&(dest, _)| &g.cities[&dest])
        };
        if !solvent().any(|city| self.runaway_culture_trade_threat(g, pid, city.owner)) {
            return None;
        }
        solvent()
            .map(|city| {
                (
                    self.trade_route_destination_value_from(g, pid, Some(origin), city, strategy),
                    city.id,
                )
            })
            .max_by(|a, b| a.0.total_cmp(&b.0).then_with(|| b.1.cmp(&a.1)))
    }

    /// One route per rival unlocks the modifier; extra destinations in the
    /// same empire do not stack it. City-states, teammates, dead players and
    /// our own cities are not tourism markets. Ordinary route yields remain
    /// separately valued for every destination.
    pub(super) fn culture_route_bonus(
        &self,
        g: &Game,
        pid: usize,
        target: usize,
        objective: GrandStrategy,
    ) -> f64 {
        if !self.victory_planning {
            return if objective == GrandStrategy::Culture
                && target != pid
                && !g.has_tourism_trade_route(pid, target)
            {
                12.0 + g.tourism_per_turn(pid).min(400.0)
                    * (25.0 + g.policy_effect(pid, "trade_partner_tourism_pct"))
                    / 100.0
            } else {
                0.0
            };
        }
        let other = &g.players[target];
        if !g.victory_conditions.culture
            || target == pid
            || !other.alive
            || !other.is_major()
            || g.same_team(pid, target)
        {
            return 0.0;
        }
        // Tourism-multiplier hygiene (`GlobalParameters.xml:579`,
        // `TOURISM_TRADE_ROUTE_BONUS = 25`; `TradeOverview.lua:607,614`): on a
        // non-Culture seat, redirect international trade routes away from a
        // rival major threatening a Culture victory (stock: Industrial+, >= 50%,
        // >= 25 foreign tourists; large No-Barbarians planning boards:
        // Industrial+, >= 45% / 20 tourists, and across an existing Research
        // Alliance once >= 55%).
        if objective != GrandStrategy::Culture {
            let (min_era, min_tourists, min_pressure) = self.culture_trade_threat_thresholds(g);
            let research_alliance = g
                .alliance_with(pid, target)
                .is_some_and(|alliance| alliance.kind == "research");
            let sever_alliance_route = self.large_no_barbarians_planning_game(g)
                && self.is_culture_threat_at(g, pid, target, 55);
            if research_alliance && !sever_alliance_route {
                return 0.0;
            }
            let threat = g.world_era >= min_era
                && g.foreign_tourists(target) >= min_tourists
                && self.is_culture_threat_at(g, pid, target, min_pressure);
            return if threat || self.runaway_culture_trade_threat(g, pid, target) {
                -75.0
            } else {
                0.0
            };
        }
        if super::exp_wave1::exp_on(super::exp_wave1::CDEF_ROUTE)
            && g.foreign_tourists(target) > g.foreign_tourists(pid)
            && (self.culture_leader_bars_pact(g, pid, target)
                || self.runaway_culture_trade_threat(g, pid, target))
        {
            return -75.0;
        }
        if g.has_tourism_trade_route(pid, target) {
            return 0.0;
        }
        let bar = g
            .players
            .iter()
            .filter(|p| p.id != pid && p.alive && p.is_major() && !g.same_team(pid, p.id))
            .map(|p| g.domestic_tourists(p.id))
            .max()
            .unwrap_or(1)
            .max(1) as f64;
        let resistance = (g.domestic_tourists(target).max(0) as f64 / bar).clamp(0.0, 1.0);
        let modifier = (25.0 + g.policy_effect(pid, "trade_partner_tourism_pct")).max(0.0);
        let tourism = g.tourism_per_turn(pid);
        if self.plays_planning_rules()
            && tourism >= super::culture_open_borders::OPEN_BORDERS_TOURISM_FLOOR
        {
            (65.0 + tourism.min(1_200.0) * modifier / 100.0 * 1.6) * (1.0 + resistance)
        } else {
            (12.0 + tourism.min(400.0) * modifier / 100.0) * (1.0 + resistance)
        }
    }

    /// Zero-Gold mutual Open Borders swap quote for Culture seats when Gold
    /// lump purchases are unavailable or unaffordable (e.g. CPL rules).
    pub(super) fn mutual_open_borders_quote(
        g: &Game,
        pid: usize,
        partner: usize,
    ) -> Option<QuickDeal> {
        let other = &g.players[partner];
        if partner == pid
            || !other.alive
            || !other.is_major()
            || !g.has_met(pid, partner)
            || g.is_at_war(pid, partner)
            || g.has_open_borders(pid, partner)
            || g.has_open_borders(partner, pid)
            || !g.enforces_borders(pid)
        {
            return None;
        }
        let offer = crate::game::DealItems {
            open_borders: true,
            ..crate::game::DealItems::default()
        };
        let request = crate::game::DealItems {
            open_borders: true,
            ..crate::game::DealItems::default()
        };
        let (my_value, partner_value) = g.trade_utilities(pid, partner, &offer, &request);
        if !my_value.is_finite()
            || !partner_value.is_finite()
            || my_value < 0.0
            || partner_value < 0.0
        {
            return None;
        }
        Some(QuickDeal {
            partner,
            category: "agreement".to_string(),
            item: "open_borders".to_string(),
            direction: "buy".to_string(),
            offer,
            request,
            my_value,
            partner_value,
        })
    }
}

#[cfg(test)]
mod tests;
