//! The World Congress: resolutions, emergencies, votes and diplomatic favor.
//!
//! Choosing and pricing votes (`congress_choice_key`, `congress_vote_cost`,
//! `congress_affordable_votes`), the regular candidates and the emergency
//! resolutions, which resolutions are in force (`congress_effect_active`),
//! and the session itself: `convene_congress`, `do_congress_vote`,
//! `resolve_congress`, `process_congress`.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use super::*;
use crate::rules::ResolutionSide;

#[cfg(test)]
mod ballot_tests;
#[cfg(test)]
mod competition_win_tests;
mod decision;
#[cfg(test)]
mod join_the_cast_tests;
#[cfg(test)]
mod league_tests;
mod online;
mod words;

pub use words::congress_words;

/// The kind of a war an Emergency starts between its target and its members. No row
/// of `DiplomaticActions` is for it, so no `WarmongerPercent` either.
const EMERGENCY_WAR: &str = "emergency_war";

/// EXPERIMENT ONLY, never to be committed: `CIVVIS_EXP_LEADER_LOG=1` prints a line for every World
/// Leader claim our seat reviews.
fn exp_leader_log() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("CIVVIS_EXP_LEADER_LOG").is_ok_and(|on| on == "1"))
}

/// EXPERIMENT ONLY, never to be committed: `CIVVIS_EXP_THRIFT` = `early` (1) or `all` (2).
fn exp_thrift() -> u8 {
    static MODE: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| match std::env::var("CIVVIS_EXP_THRIFT").as_deref() {
        Ok("early") => 1,
        Ok("all") => 2,
        _ => 0,
    })
}

/// EXPERIMENT ONLY, never to be committed: `CIVVIS_EXP_FAVOR=N`, Favor handed to our seats at
/// each session's close.
fn exp_favor() -> f64 {
    static N: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *N.get_or_init(|| {
        std::env::var("CIVVIS_EXP_FAVOR")
            .ok()
            .and_then(|text| text.parse().ok())
            .unwrap_or(0.0)
    })
}

/// The most votes [`Game::join_the_cast`] prices a Diplomatic Victory claim
/// at: far past any bank (40 votes cost 3,120 Favor at Online).
const HOST_CLAIM_VOTE_LIMIT: u32 = 40;

/// The bridge's defaults for the rules of [`Game::join_the_cast`]; no live
/// policy sets them. `DvDenyFloor` and `DvDenyMaxFavor`: a rival from 8 points
/// is denied for up to 40 Favor, from `DiploVictoryVoteFloor` (12) for the bank.
const HOST_DENY_FLOOR: i64 = 8;
const HOST_DENY_BANK_FLOOR: i64 = 12;
const HOST_DENY_FAVOR: f64 = 40.0;
/// `WcCarryOfferedMaxFavor`, and `WcCarryOfferedLastPoints`, from which a
/// missed resolution is bought with the whole bank.
const HOST_OFFER_FAVOR: f64 = 40.0;
const HOST_OFFER_BANK_POINTS: i64 = 17;
/// `DvJoinCeiling`: never buy a result a rival this near to victory voted for.
const HOST_FEED_CEILING: i64 = 18;

/// The targets below are the lists of `DLC/Expansion2/Scripts/WorldCongress.lua`,
/// in the order the live ballots show them (2,770 ballots of 256 games match).
///
/// `WC_Validate_UrbanDevelopment`, less what the world's era has not reached.
const URBAN_DEVELOPMENT_DISTRICTS: [&str; 14] = [
    "city_center",
    "holy_site",
    "campus",
    "encampment",
    "harbor",
    "aerodrome",
    "commercial_hub",
    "entertainment_complex",
    "theater_square",
    "industrial_zone",
    "government_plaza",
    "water_park",
    "preserve",
    "diplomatic_quarter",
];
/// `WC_Validate_MILITARY_ADVISORY`: no ship, aircraft or religious unit.
const MILITARY_ADVISORY_CLASSES: [&str; 7] = [
    "recon",
    "melee",
    "ranged",
    "siege",
    "anti_cavalry",
    "light_cavalry",
    "heavy_cavalry",
];
/// `WC_Validate_Patronage`, less the classes nobody is left in.
const PATRONAGE_CLASSES: [&str; 9] = [
    "general",
    "admiral",
    "engineer",
    "merchant",
    "prophet",
    "scientist",
    "writer",
    "artist",
    "musician",
];
/// `WC_Validate_GreatWorkObjects` takes out nothing: all eight
/// `GreatWorkObjectTypes`.
const GREAT_WORK_OBJECTS: [&str; 8] = [
    "sculpture",
    "portrait",
    "landscape",
    "religious",
    "artifact",
    "writing",
    "music",
    "relic",
];
/// `WC_Validate_PublicWorks`: the space race and the nuclear programme.
const PUBLIC_WORKS_PROJECTS: [&str; 10] = [
    "launch_earth_satellite",
    "launch_moon_landing",
    "manhattan_project",
    "operation_ivy",
    "build_nuclear_device",
    "build_thermonuclear_device",
    "launch_mars_colony",
    "exoplanet_expedition",
    "lagrange_laser_station",
    "terrestrial_laser_station",
];
/// The resolutions that name a civilization.
const CIVILIZATION_RESOLUTIONS: [&str; 6] = [
    "trade_policy",
    "border_control_treaty",
    "migration_treaty",
    "public_relations",
    "arms_control",
    "world_leader",
];

impl Game {
    /// Count `points` Diplomatic Victory Points won (or, negative, lost) to
    /// `source` in the player's `dvp:<source>` counter: `congress_prediction`,
    /// `world_leader`, `competition`, `wonder` or `tech_or_civic`. Observes
    /// only; nothing in play reads these counters. `gene_screen` writes them on
    /// every row (`dvp_sources`), so a screen can say where a seat's points
    /// came from, against live games that end with ours about 19.6 and the
    /// best rival's about 11.5 (2026-12, Deity Small, every victory on).
    pub(crate) fn tally_dvp(&mut self, pid: usize, source: &str, points: i64) {
        if points != 0 {
            *self.players[pid]
                .counters
                .entry(format!("dvp:{source}"))
                .or_insert(0) += points;
        }
    }

    /// Drop cards until the rest fit the player's slots. A card goes only if
    /// that frees a place: a wildcard card first, then one of a kind that is
    /// over its own slots. An Economic card stays when a Military slot is lost.
    pub(super) fn trim_policies_to_slots(&mut self, pid: usize) {
        let slots = self.gov_slots(pid);
        let mut cards = self.players[pid].policies.clone();
        while !self.policies_fit(pid, &cards) {
            let own_slots = |card: &Name| {
                let kind = self.rules.policies.get(card).map(|p| p.slot.as_str());
                match kind {
                    Some("military") => Some(("military", slots.military)),
                    Some("economic") => Some(("economic", slots.economic)),
                    Some("diplomatic") => Some(("diplomatic", slots.diplomatic)),
                    _ => None,
                }
            };
            let over = |card: &Name| {
                own_slots(card).is_some_and(|(kind, room)| {
                    let held = cards
                        .iter()
                        .filter(|other| own_slots(other).is_some_and(|(k, _)| k == kind))
                        .count();
                    held as i64 > room
                })
            };
            let removable = cards
                .iter()
                .rev()
                .find(|card| own_slots(card).is_none())
                .or_else(|| cards.iter().rev().find(|card| over(card)))
                .copied();
            let Some(removable) = removable else {
                break;
            };
            cards.remove(&removable);
        }
        self.players[pid].policies = cards;
    }

    pub(super) fn congress_military_strength_bonus(&self, unit: &Unit) -> f64 {
        let class = self.rules.units[unit.kind].promotion_class.as_str();
        self.congress_side("military_advisory", class)
            .map_or(0.0, |side| side.combat_strength)
    }

    /// Favor one active city-state suzerainty generates at the start of a
    /// major civilization's turn. Országház multiplies this source, so every
    /// consumer of a prospective suzerainty reads the same rate as upkeep.
    pub(crate) fn suzerain_diplomatic_favor_per_turn(&self, pid: usize) -> f64 {
        1.0 + self.empire_wonder_effect(pid, crate::name!("suzerain_diplomatic_favor_pct")) / 100.0
    }

    fn congress_choice_key(outcome: &str, target: &str) -> String {
        format!("{outcome}:{target}")
    }

    pub(crate) fn congress_choice_parts(choice: &str) -> (&str, &str) {
        // Pre-resolution-variety saves used the target itself as the choice.
        // Treat those ballots as Outcome A so old sessions remain resolvable.
        choice.split_once(':').unwrap_or(("A", choice))
    }

    /// What the ladder of bought votes is multiplied by: `k` of them cost
    /// `factor * k * (k + 1)` Favor. It is Standard's 5 scaled and cut to a
    /// whole number as the game's `AdjustForGameSpeed` does, not the finished
    /// price scaled. The real game was asked at two speeds: 0, 4, 12, 24, 40
    /// and 60 on Online, where thirteen votes are 312 Favor and not 390, and
    /// 0, 6, 18, 36, 60 and 90 on Quick (18 ballots, 2026-12-26). Epic and
    /// Marathon follow the same rule and have not been read from a game.
    pub(crate) fn congress_paid_vote_cost_factor(&self) -> f64 {
        f64::from(self.game_speed.scale_whole(5))
    }

    pub(crate) fn congress_vote_cost(&self, votes: u32) -> f64 {
        let paid_votes = votes.saturating_sub(1) as f64;
        self.congress_paid_vote_cost_factor() * paid_votes * (paid_votes + 1.0)
    }

    /// The most votes a player can purchase with its present Favor. One vote
    /// is free, and the quadratic inversion keeps the action-space boundary
    /// identical to the spend/refund curve above.
    pub(crate) fn congress_affordable_votes(&self, pid: usize) -> u32 {
        let favor = self
            .players
            .get(pid)
            .map(|player| player.diplomatic_favor)
            .unwrap_or_default()
            .max(0.0);
        let factor = self.congress_paid_vote_cost_factor();
        let paid_votes = ((1.0 + 4.0 * favor / factor).sqrt() - 1.0) / 2.0;
        paid_votes.floor().clamp(0.0, (u32::MAX - 1) as f64) as u32 + 1
    }

    pub(super) fn emergency_resolution_id(id: u32) -> String {
        format!("emergency:{id}")
    }

    fn emergency_id_from_resolution(resolution: &str) -> Option<u32> {
        resolution.strip_prefix("emergency:")?.parse().ok()
    }

    pub(crate) fn emergency_proposal_for_resolution(
        &self,
        resolution: &str,
    ) -> Option<&EmergencyProposal> {
        let id = Self::emergency_id_from_resolution(resolution)?;
        self.pending_emergencies
            .iter()
            .find(|proposal| proposal.id == id)
    }

    pub(crate) fn congress_effect_active(
        &self,
        resolution: &str,
        outcome: &str,
        target: &str,
    ) -> bool {
        self.active_congress_effects.iter().any(|effect| {
            effect.expires > self.turn
                && effect.resolution == resolution
                && effect.outcome == outcome
                && effect.target == target
        })
    }

    /// The side of a resolution in force for `target`: what this ruleset has it
    /// do. The amounts it does not list are where they are felt.
    pub(super) fn congress_side(&self, resolution: &str, target: &str) -> Option<&ResolutionSide> {
        if self.active_congress_effects.is_empty() {
            return None;
        }
        let outcome = ["A", "B"]
            .into_iter()
            .find(|outcome| self.congress_effect_active(resolution, outcome, target))?;
        let spec = self.rules.parameters.world_congress.get(resolution)?;
        Some(spec.side(outcome))
    }

    /// The same for a resolution that names a civilization.
    pub(super) fn congress_side_on(&self, resolution: &str, pid: usize) -> Option<&ResolutionSide> {
        if self.active_congress_effects.is_empty() {
            return None;
        }
        let mut digits = [0u8; 20];
        self.congress_side(resolution, trade_routes::fmt_usize_stack(pid, &mut digits))
    }

    /// Whether this ruleset proposes the resolution in this era of the world.
    fn congress_may_open(&self, resolution: &str) -> bool {
        let spec = self.rules.parameters.world_congress.get(resolution);
        spec.is_some_and(|spec| spec.is_open_in(self.world_era))
    }

    /// Whether the World Congress forbids the building: option B of the Urban Development
    /// Treaty closes one kind of district to new ones, option A of the Global Energy Treaty
    /// one kind of power plant.
    pub(super) fn congress_forbids_building(&self, building: Name) -> bool {
        if self.active_congress_effects.is_empty() {
            return false;
        }
        let family = self.district_family_of_building(building);
        self.congress_side("urban_development_treaty", family.as_str())
            .is_some_and(|side| side.bans_district_buildings)
            || self.congress_effect_active("global_energy_treaty", "A", &building)
    }

    pub(super) fn congress_resolution(
        id: &str,
        title: &str,
        targets: impl IntoIterator<Item = String>,
    ) -> Option<CongressResolution> {
        let targets: Vec<String> = targets.into_iter().collect();
        if targets.is_empty() {
            return None;
        }
        let choices = ["A", "B"]
            .into_iter()
            .flat_map(|outcome| {
                targets
                    .iter()
                    .map(move |target| Self::congress_choice_key(outcome, target))
            })
            .collect();
        Some(CongressResolution {
            id: id.to_string(),
            title: title.to_string(),
            choices,
            ballots: BTreeMap::new(),
        })
    }

    /// Whether `pid` may cast `choice`. A ballot names the voter and the
    /// civilizations it has met (`WC_Validate_TradeTreaty` and its five likes),
    /// so two voters can face different lists.
    pub(crate) fn congress_choice_open_to(
        &self,
        pid: usize,
        resolution: &str,
        choice: &str,
    ) -> bool {
        if !CIVILIZATION_RESOLUTIONS.contains(&resolution) {
            return true;
        }
        let (_, target) = Self::congress_choice_parts(choice);
        target
            .parse::<usize>()
            .is_ok_and(|target| target == pid || self.has_met(pid, target))
    }

    /// The open session with the choices `pid` may cast.
    pub(crate) fn congress_session_for(&self, pid: usize) -> Option<CongressSession> {
        let mut session = self.congress.clone()?;
        for resolution in &mut session.resolutions {
            let id = resolution.id.as_str();
            resolution
                .choices
                .retain(|choice| self.congress_choice_open_to(pid, id, choice));
        }
        Some(session)
    }

    /// The era a district's technology or civic belongs to.
    fn district_era(&self, district: &str) -> usize {
        let Some(spec) = self.rules.districts.get(district) else {
            return usize::MAX;
        };
        let tech = spec
            .tech
            .as_deref()
            .and_then(|tech| Some(self.rules.techs.get(tech)?.era));
        let civic = spec
            .civic
            .as_deref()
            .and_then(|civic| Some(self.rules.civics.get(civic)?.era));
        tech.max(civic).unwrap_or(0)
    }

    pub(super) fn regular_congress_candidates(&self) -> Vec<CongressResolution> {
        let player_targets = || {
            self.players
                .iter()
                .filter(|player| self.victory_eligible(player.id))
                .map(|player| player.id.to_string())
                .collect::<Vec<_>>()
        };
        let mut candidates = Vec::new();
        let mut push = |resolution: Option<CongressResolution>| {
            let resolution = resolution.filter(|resolution| self.congress_may_open(&resolution.id));
            candidates.extend(resolution);
        };

        push(Self::congress_resolution(
            "mercenary_companies",
            "Mercenary Companies",
            ["production", "gold", "faith"].map(str::to_string),
        ));
        push(Self::congress_resolution(
            "luxury_policy",
            "Luxury Policy",
            self.rules
                .resources
                .iter()
                .filter(|(_, resource)| resource.class == "luxury")
                .filter(|(name, _)| {
                    self.map
                        .tiles
                        .values()
                        .any(|tile| tile.resource.as_deref() == Some(name.as_str()))
                })
                .map(|(name, _)| name.to_string()),
        ));
        push(Self::congress_resolution(
            "trade_policy",
            "Trade Policy",
            player_targets(),
        ));
        push(Self::congress_resolution(
            "world_religion",
            "World Religion",
            self.players
                .iter()
                .filter_map(|player| player.religion.clone())
                .collect::<BTreeSet<_>>(),
        ));
        // The ballot offers the MinorCivBonuses roster in database order,
        // including types with no known city-state. Its row names a last
        // era and no speed.
        push(Self::congress_resolution(
            "sovereignty",
            "Sovereignty",
            [
                "scientific",
                "religious",
                "trade",
                "cultural",
                "militaristic",
                "industrial",
            ]
            .map(str::to_string),
        ));
        push(Self::congress_resolution(
            "urban_development_treaty",
            "Urban Development Treaty",
            URBAN_DEVELOPMENT_DISTRICTS
                .into_iter()
                .filter(|district| self.district_era(district) <= self.world_era)
                .map(str::to_string),
        ));
        push(Self::congress_resolution(
            "patronage",
            "Patronage",
            PATRONAGE_CLASSES
                .into_iter()
                .filter(|class| self.current_great_person(class).is_some())
                .map(str::to_string),
        ));
        push(Self::congress_resolution(
            "border_control_treaty",
            "Border Control Treaty",
            player_targets(),
        ));
        push(Self::congress_resolution(
            "military_advisory",
            "Military Advisory",
            MILITARY_ADVISORY_CLASSES.map(str::to_string),
        ));
        push(Self::congress_resolution(
            "public_relations",
            "Public Relations",
            player_targets(),
        ));
        push(Self::congress_resolution(
            "espionage_pact",
            "Espionage Pact",
            [
                "siphon_funds",
                "steal_tech_boost",
                "great_work_heist",
                "sabotage_production",
                "recruit_partisans",
                "foment_unrest",
                "neutralize_governor",
                "disrupt_rocketry",
                "breach_dam",
                "fabricate_scandal",
            ]
            .map(str::to_string),
        ));
        push(Self::congress_resolution(
            "migration_treaty",
            "Migration Treaty",
            player_targets(),
        ));
        push(Self::congress_resolution(
            "heritage_organization",
            "Heritage Organization",
            GREAT_WORK_OBJECTS.map(str::to_string),
        ));
        push(Self::congress_resolution(
            "world_ideology",
            "World Ideology",
            // Every government with a Wildcard place, in use or not.
            self.rules
                .governments
                .iter()
                .filter(|(_, government)| government.slots.wildcard > 0)
                .map(|(name, _)| name.to_string()),
        ));
        // Here and in the Deforestation Treaty A is the ban and B the
        // bonus, against the habit of the others (`ResolutionEffects`,
        // `WhichEffect` 1 is `WC_RES_BUILDING_PRODUCTION_BAN`).
        push(Self::congress_resolution(
            "global_energy_treaty",
            "Global Energy Treaty",
            ["coal_power_plant", "oil_power_plant", "nuclear_power_plant"].map(str::to_string),
        ));
        push(Self::congress_resolution(
            "arms_control",
            "Arms Control",
            player_targets(),
        ));
        push(Self::congress_resolution(
            "public_works_program",
            "Public Works Program",
            PUBLIC_WORKS_PROJECTS.map(str::to_string),
        ));
        push(Self::congress_resolution(
            "deforestation_treaty",
            "Deforestation Treaty",
            ["jungle", "forest", "marsh"].map(str::to_string),
        ));
        candidates
    }

    pub(super) fn do_congress_vote(
        &mut self,
        pid: usize,
        resolution: &str,
        choice: &str,
        votes: u32,
    ) -> Result<(), String> {
        if votes == 0 {
            return Err("at least one vote is required".into());
        }
        let favor_cost = self.congress_vote_cost(votes);
        let emergency_vote = self
            .emergency_proposal_for_resolution(resolution)
            .map(|proposal| self.emergency_vote_open_to(pid, proposal, choice));
        let open = self.congress_choice_open_to(pid, resolution, choice);
        let congress = self
            .congress
            .as_mut()
            .ok_or_else(|| "no World Congress session is active".to_string())?;
        if self.turn >= congress.closes {
            return Err("World Congress voting has closed".into());
        }
        let ballot = congress
            .resolutions
            .iter_mut()
            .find(|candidate| candidate.id == resolution)
            .ok_or_else(|| "no such World Congress resolution".to_string())?;
        if !ballot.choices.iter().any(|candidate| candidate == choice) {
            return Err("invalid resolution choice".into());
        }
        if !open {
            return Err("this civilization has not met that one".into());
        }
        if emergency_vote == Some(false) {
            return Err("civilization is not eligible for that Emergency vote".into());
        }
        if ballot.ballots.contains_key(&pid) {
            return Err("this civilization has already voted on that resolution".into());
        }

        // Every civilization receives its first vote; additional votes cost
        // an escalating amount of Favor on the active game-speed curve.
        if self.players[pid].diplomatic_favor + f64::EPSILON < favor_cost {
            return Err("not enough Diplomatic Favor".into());
        }
        self.players[pid].diplomatic_favor -= favor_cost;
        ballot.ballots.insert(pid, (choice.to_string(), votes));
        Ok(())
    }

    pub(super) fn resolve_congress(&mut self) {
        let Some(mut session) = self.congress.take() else {
            return;
        };
        if session
            .resolutions
            .iter()
            .all(|resolution| Self::emergency_id_from_resolution(&resolution.id).is_some())
        {
            for resolution in &session.resolutions {
                self.resolve_emergency_session(resolution);
            }
            return;
        }
        self.join_the_cast(&mut session);
        for resolution in &mut session.resolutions {
            if Self::emergency_id_from_resolution(&resolution.id).is_none()
                && Self::competition_voted_on(&resolution.id).is_none()
            {
                self.vote_for_the_silent(resolution);
            }
        }
        // Every resolution is decided before any of them pays Favor back.
        let favor: BTreeMap<usize, f64> = self
            .players
            .iter()
            .map(|player| (player.id, player.diplomatic_favor))
            .collect();
        for resolution in session.resolutions {
            if let Some(kind) = Self::competition_voted_on(&resolution.id) {
                self.resolve_competition_vote(kind, &resolution, session.convened);
                continue;
            }
            let Some((winning_outcome, winning_target)) =
                self.congress_decision(&resolution, &favor)
            else {
                continue;
            };

            // Votes on a losing outcome receive a full Favor refund. Votes
            // for the winning outcome but a different target receive half.
            // Exact predictions earn the stock +1 Diplomatic Victory Point.
            for (voter, (choice, votes)) in &resolution.ballots {
                let (outcome, target) = Self::congress_choice_parts(choice);
                let cost = self.congress_vote_cost(*votes);
                if exp_leader_log() && !self.visibility_suppressed && self.congress_host_joiners.contains(voter) {
                    // EXPERIMENT ONLY: what each of our ballots cost and earned.
                    let civs: Vec<String> = self.players.iter().filter(|p| p.is_major()).map(|p| p.civ.to_string()).collect();
                    eprintln!(
                        "BALLOTDIAG {{\"civs\":\"{}\",\"turn\":{},\"pid\":{},\"id\":\"{}\",\"votes\":{},\"cost\":{:.0},\"start\":{:.0},\"right_option\":{},\"right_target\":{}}}",
                        civs.join("+"), self.turn, voter, resolution.id, votes, cost,
                        self.players[*voter].diplomatic_favor,
                        outcome == winning_outcome, outcome == winning_outcome && target == winning_target,
                    );
                }
                if outcome != winning_outcome {
                    self.players[*voter].diplomatic_favor += cost;
                } else if target != winning_target {
                    self.players[*voter].diplomatic_favor += cost * 0.5;
                } else {
                    // `FUTURE_COUNTER_DIPLOMATIC_REFUND_VP_RESOLUTION`: half
                    // back for a vote that took a player's Victory Points.
                    if resolution.id == "world_leader" && outcome == "B" {
                        let back = crate::name!("victory_point_loss_refund_pct");
                        let share = self.policy_effect(*voter, back) / 100.0;
                        self.players[*voter].diplomatic_favor += cost * share;
                    }
                    if self.victory_eligible(*voter) {
                        self.players[*voter].dvp += 1;
                        self.tally_dvp(*voter, "congress_prediction", 1);
                    }
                }
            }

            if resolution.id == "world_leader" {
                if let Ok(target) = winning_target.parse::<usize>() {
                    if self.victory_eligible(target) {
                        if winning_outcome == "A" {
                            self.players[target].dvp += 2;
                            self.tally_dvp(target, "world_leader", 2);
                            self.note(
                                target,
                                "Diplomacy",
                                "gained 2 Diplomatic Victory Points from the World Congress",
                                None,
                            );
                            self.add_historic_moment(
                                target,
                                "MOMENT_PLAYER_EARNED_DIPLOMATIC_VICTORY_POINT",
                            );
                        } else {
                            let before = self.players[target].dvp;
                            self.players[target].dvp = before.saturating_sub(2);
                            let lost = before - self.players[target].dvp;
                            self.tally_dvp(target, "world_leader", -lost);
                            if lost > 0 {
                                self.note(
                                    target,
                                    "Diplomacy",
                                    format!(
                                        "lost {lost} Diplomatic Victory Point{} to the World Congress",
                                        if lost == 1 { "" } else { "s" }
                                    ),
                                    None,
                                );
                            }
                        }
                    }
                }
                continue;
            }

            if resolution.id == "arms_control" {
                if let Ok(target) = winning_target.parse::<usize>() {
                    let keys = [
                        "project_effect:nuclear_devices",
                        "project_effect:thermonuclear_devices",
                    ];
                    if winning_outcome == "A" && self.victory_eligible(target) {
                        let target_counts = keys.map(|key| {
                            self.players[target].counters.get(key).copied().unwrap_or(0)
                        });
                        let majors: Vec<usize> = self
                            .players
                            .iter()
                            .filter(|player| self.victory_eligible(player.id))
                            .map(|player| player.id)
                            .collect();
                        for player in majors {
                            for (key, count) in keys.into_iter().zip(target_counts) {
                                self.players[player].counters.insert(key.to_string(), count);
                            }
                        }
                    } else if winning_outcome == "B" && self.victory_eligible(target) {
                        for key in keys {
                            self.players[target].counters.insert(key.to_string(), 0);
                        }
                    }
                }
                continue;
            }

            let sides = self
                .rules
                .parameters
                .world_congress
                .get(resolution.id.as_str());
            if sides.is_some_and(|sides| sides.side(&winning_outcome).embargo) {
                if let Ok(target) = winning_target.parse::<usize>() {
                    let recalled = self
                        .routes
                        .iter()
                        .filter(|route| {
                            let Some(origin) = self.cities.get(&route.origin) else {
                                return true;
                            };
                            let Some(destination) = self.cities.get(&route.dest) else {
                                return true;
                            };
                            self.trade_ban_covers(origin.owner, destination.owner)
                                && (origin.owner == target || destination.owner == target)
                        })
                        .cloned()
                        .collect();
                    self.recall_trade_routes(recalled);
                }
            }
            let world_ideology_target =
                (resolution.id == "world_ideology").then(|| winning_target.clone());
            self.active_congress_effects.push(CongressEffect {
                resolution: resolution.id,
                outcome: winning_outcome,
                target: winning_target,
                // Laws take effect at the result, one turn after opening. They
                // still apply on the next voting turn.
                expires: session.convened + self.standard_duration(30) + 1,
            });
            if let Some(government) = world_ideology_target {
                let affected: Vec<usize> = self
                    .players
                    .iter()
                    .filter(|player| player.government.as_deref() == Some(&government))
                    .map(|player| player.id)
                    .collect();
                for player in affected {
                    self.note_policy_slots_changed(player);
                    self.trim_policies_to_slots(player);
                }
            }
        }
        self.award_diplomatic_victory();
    }

    /// End the game for a seat that holds the points a Diplomatic victory
    /// takes.
    fn award_diplomatic_victory(&mut self) {
        let winner = self
            .players
            .iter()
            .filter(|player| player.dvp >= DIPLOMATIC_VICTORY_POINTS)
            .map(|player| player.id)
            .find(|id| self.victory_eligible(*id));
        if let Some(winner) = winner {
            self.set_winner(winner, "diplomatic");
        }
    }

    /// The live host's ballot moves, for the seats in
    /// [`Game::congress_host_joiners`] (`CivvisWcJoinCast` in
    /// `CivvisControlAgent.lua`, every switch armed live: `CIVVIS_WC_JOIN_CAST`,
    /// `CIVVIS_DV_JOIN_CAST`, `CIVVIS_WC_CARRY_TIE`, `CIVVIS_DV_CLAIM_CAST`,
    /// `CIVVIS_WC_CARRY_OFFERED`).
    ///
    /// **Why.** A ballot whose option and target both equal the result is a
    /// Diplomatic Victory point (`resolve_congress`). Live, the rivals vote
    /// before our seat, and since 2026-12-05 the host reads their selections
    /// off `GetReview` and moves our vote. Replayed over the 876 regular Deity
    /// resolutions of 2026-12-02..05 the join matched 740 where the seat as
    /// played matched 376, the tie carry and settle took it to 845, and the
    /// claim added 13 points over 61 Diplomatic Victory sessions. The
    /// simulated seat votes on a view with every other ballot hidden, so it
    /// kept the as-played rate: on the Deity proxy it ended with 6.0 points
    /// where the live seat ends with 12.8 (no Diplomatic or Religious
    /// victory), and the join alone lifted it 8.8 -> 11.6 with every victory
    /// on (30 paired games, #7759).
    ///
    /// **The host's rule.** The outcome is the option with more votes, then
    /// the target with the most votes among that option's voters; either can
    /// tie, and the host breaks a tie in a way the seat cannot tell. With our
    /// votes counted where they sit, in this order:
    ///
    /// 0. **The Diplomatic Victory resolution comes first**, on the whole
    ///    bank: the host sorts it to the front of the ballot, and the other
    ///    resolutions buy their votes from what it leaves.
    /// 1. **Claim** (the Diplomatic Victory resolution only): the fewest
    ///    votes that put option A on us at the top, when the Favor pays
    ///    (their price less what the ballot already paid) and option B is not
    ///    passing on a rival (a claim would lift that rival's -2), unless the
    ///    claim outruns that denial ([`Game::claim_outruns_the_denial`]). A won
    ///    claim is +3: the +2 to its target and the +1 of a matching vote.
    ///    **Deny** when no claim was made and option A carries (or ties) with
    ///    a rival of 8 points or more on top: option B on it with the fewest
    ///    votes that carry, for up to 40 Favor, or the bank from 12 points.
    /// 2. The outcome is our vote: it stands, with the fewest votes that
    ///    leave it so (**trim**), and the Favor of the rest comes back.
    /// 3. **A tie** (not the Diplomatic Victory resolution). When our option
    ///    carries and our target ties for the most votes, one more vote on it
    ///    wins outright (**carry**), when the Favor pays. When the tie is
    ///    between targets ours is not, and we are not one of them, the vote
    ///    joins the first tied target the ballot offers with the fewest of
    ///    our votes that carry it (**settle**, no purchase). Otherwise it
    ///    stands.
    /// 4. **Join**: the vote moves onto the outcome, with the fewest of our
    ///    votes that still carry it, and the Favor of the rest comes back.
    /// 5. **Offer**: what is left is a result we would miss (a winner not on
    ///    our ballot, or a tie). The cheapest result the ballot offers is
    ///    bought, for up to 40 Favor, or the bank from 17 of our points, and
    ///    never one a rival of 18 points voted for. Otherwise a winner not on
    ///    our ballot leaves the vote trimmed, and a tie leaves it alone.
    ///
    /// Trim, deny, offer and the order came to the host on 2026-12-11..22.
    /// Until they came here too (2026-12-25) the simulated seat paid 25, 50
    /// and 70 Favor in the sessions about turns 72, 92 and 112 where the live
    /// one paid 10, 8 and 11, and 41 of its 70 first Diplomatic Victory
    /// claims cost more than it had left.
    ///
    /// Live this is one seat against cast rival votes. Here several seats
    /// may be ours (all six in self-play), so the seats take turns from one
    /// that rotates with the session's turn, and a second pass joins any
    /// ballot a later seat's claim or carry left on the losing side, with
    /// its Favor back. A join never changes the result; a claim or carry
    /// does, as live. Emergencies are left alone, as live.
    pub(super) fn join_the_cast(&mut self, session: &mut CongressSession) {
        if self.congress_host_joiners.is_empty() {
            return;
        }
        // EXPERIMENT ONLY (`CIVVIS_EXP_FAVOR`): this much Favor handed to each of
        // our seats as a session closes, before it reviews its ballots.
        if exp_favor() > 0.0 && !self.visibility_suppressed {
            let joiners: Vec<usize> = self.congress_host_joiners.iter().copied().collect();
            for pid in joiners {
                self.players[pid].diplomatic_favor += exp_favor();
            }
        }
        // EXPERIMENT ONLY (`CIVVIS_EXP_THRIFT`): our votes on every resolution but the
        // leader's go back to the free one, in sessions before the leader vote opens
        // (`early`) or in every session (`all`).
        let leader_sits = session.resolutions.iter().any(|r| r.id == "world_leader");
        if !self.visibility_suppressed && (exp_thrift() == 2 || (exp_thrift() == 1 && !leader_sits)) {
            let ours: Vec<usize> = self.congress_host_joiners.iter().copied().collect();
            for resolution in session.resolutions.iter_mut() {
                if resolution.id == "world_leader"
                    || Self::emergency_id_from_resolution(&resolution.id).is_some()
                    || Self::competition_voted_on(&resolution.id).is_some()
                {
                    continue;
                }
                for &pid in &ours {
                    if let Some((_, votes)) = resolution.ballots.get_mut(&pid) {
                        if *votes > 1 {
                            self.players[pid].diplomatic_favor += self.congress_vote_cost(*votes);
                            *votes = 1;
                        }
                    }
                }
            }
        }
        let mut joiners: Vec<usize> = self.congress_host_joiners.iter().copied().collect();
        let start = self.turn as usize % joiners.len();
        joiners.rotate_left(start);
        let regular = |resolution: &CongressResolution| {
            Self::emergency_id_from_resolution(&resolution.id).is_none()
                && Self::competition_voted_on(&resolution.id).is_none()
        };
        let first = session
            .resolutions
            .iter()
            .position(|resolution| resolution.id == "world_leader");
        if let Some(first) = first {
            // The votes bought on the other resolutions go back to the bank
            // until this one has had its turn.
            let mut held: Vec<(usize, usize, u32)> = Vec::new();
            for &pid in &joiners {
                for (index, resolution) in session.resolutions.iter_mut().enumerate() {
                    if index == first || !regular(resolution) {
                        continue;
                    }
                    if let Some((_, votes)) = resolution.ballots.get_mut(&pid) {
                        if *votes > 1 {
                            held.push((pid, index, *votes));
                            self.players[pid].diplomatic_favor += self.congress_vote_cost(*votes);
                            *votes = 1;
                        }
                    }
                }
            }
            self.host_ballot_moves(&mut session.resolutions[first], &joiners);
            for (pid, index, votes) in held {
                let votes = votes.min(self.congress_affordable_votes(pid));
                self.players[pid].diplomatic_favor -= self.congress_vote_cost(votes);
                if let Some(ballot) = session.resolutions[index].ballots.get_mut(&pid) {
                    ballot.1 = votes;
                }
            }
        }
        for (index, resolution) in session.resolutions.iter_mut().enumerate() {
            if Some(index) != first && regular(resolution) {
                self.host_ballot_moves(resolution, &joiners);
            }
        }
    }

    /// Both passes of [`Game::join_the_cast`] over one resolution.
    fn host_ballot_moves(&mut self, resolution: &mut CongressResolution, joiners: &[usize]) {
        for buys in [true, false] {
            for &pid in joiners {
                self.host_ballot_move(resolution, pid, buys);
            }
        }
    }

    /// One seat's host move on one resolution: see [`Game::join_the_cast`].
    /// `buys` is the first pass (claim, deny, carry, settle, join and offer);
    /// the second only joins and trims, once every seat of ours has moved.
    fn host_ballot_move(&mut self, resolution: &mut CongressResolution, pid: usize, buys: bool) {
        let Some((choice, votes)) = resolution.ballots.get(&pid).cloned() else {
            return;
        };
        let others: Vec<(String, String, u32)> = resolution
            .ballots
            .iter()
            .filter(|(voter, (_, n))| **voter != pid && *n > 0)
            .map(|(_, (cast, n))| {
                let (option, target) = Self::congress_choice_parts(cast);
                (option.to_string(), target.to_string(), *n)
            })
            .collect();
        if others.is_empty() {
            return;
        }
        let (option, target) = Self::congress_choice_parts(&choice);
        let (option, target) = (option.to_string(), target.to_string());
        let outcome =
            |option: &str, target: &str, n: u32| Self::host_outcome(&others, option, target, n);
        let keep = outcome(&option, &target, votes);
        let us = pid.to_string();
        // 1. The claim.
        if buys && resolution.id == "world_leader" {
            let claim = Self::congress_choice_key("A", &us);
            let denial = keep.0.as_deref() == Some("B")
                && keep
                    .1
                    .as_ref()
                    .is_some_and(|t| *t != us && !self.claim_outruns_the_denial(pid, t));
            if exp_leader_log() && !self.visibility_suppressed {
                // EXPERIMENT ONLY: what the claim needed and what the bank held.
                let bank = self.players[pid].diplomatic_favor + self.congress_vote_cost(votes);
                let need = (1..=60u32)
                    .find(|&n| outcome("A", &us, n) == (Some("A".into()), Some(us.clone())));
                let civs: Vec<String> = self.players.iter().filter(|p| p.is_major()).map(|p| p.civ.to_string()).collect();
                let rivals: Vec<String> = others.iter().map(|(o, t, n)| format!("{o}:{t}x{n}")).collect();
                eprintln!(
                    "LEADERDIAG {{\"civs\":\"{}\",\"turn\":{},\"pid\":{},\"dvp\":{},\"bank\":{:.1},\"first\":\"{}x{}\",\"need\":{},\"price\":{:.0},\"denial\":{},\"offered\":{},\"rivals\":\"{}\",\"best_rival_dvp\":{},\"income\":{:.1},\"suz\":{},\"allies\":{},\"penalty\":{:.0},\"gov\":\"{}\",\"cities\":{},\"ministry\":{},\"plaza\":{},\"hall\":{},\"missions\":{},\"quarter\":{:.0}}}",
                    civs.join("+"), self.turn, pid, self.players[pid].dvp, bank, choice, votes,
                    need.map_or(-1, |n| n as i64), need.map_or(-1.0, |n| self.congress_vote_cost(n)),
                    denial, resolution.choices.contains(&claim), rivals.join(" "),
                    self.players.iter().filter(|p| p.id != pid && p.alive && p.is_major()).map(|p| p.dvp).max().unwrap_or(0),
                    self.favor_per_turn(pid),
                    self.players.iter().filter(|m| m.is_city_state() && m.alive && self.suzerain_of(m.id) == Some(pid)).count(),
                    self.players[pid].alliances.values().filter(|a| a.ends > self.turn).count(),
                    self.grievance_favor_penalty(pid),
                    self.players[pid].government.as_ref().map_or(String::new(), |g| g.to_string()),
                    self.cities.values().filter(|c| c.owner == pid).count(),
                    self.cities.values().any(|c| c.owner == pid && c.buildings.iter().any(|b| b.as_str() == "foreign_ministry")),
                    self.cities.values().any(|c| c.owner == pid && self.city_has_active_district_family(c, crate::name!("government_plaza"))),
                    self.cities.values().any(|c| c.owner == pid && c.buildings.iter().any(|b| ["ancestral_hall", "audience_chamber", "warlords_throne"].contains(&b.as_str()))),
                    self.players.iter().filter(|p| p.id != pid && p.alive && p.diplomatic_missions.contains_key(&pid)).count(),
                    self.foreign_mission_favor(pid),
                );
            }
            if resolution.choices.contains(&claim) && !denial {
                let bank = self.players[pid].diplomatic_favor + self.congress_vote_cost(votes);
                let fewest = (1..=HOST_CLAIM_VOTE_LIMIT)
                    .take_while(|&n| self.congress_vote_cost(n) <= bank + f64::EPSILON)
                    .find(|&n| outcome("A", &us, n) == (Some("A".into()), Some(us.clone())));
                if let Some(n) = fewest {
                    if !(option == "A" && target == us && votes == n) {
                        self.host_moves_the_ballot(resolution, pid, votes, claim, n, "claimed");
                    }
                    return;
                }
            }
            // The denial, unless our own vote on us carries or ties.
            let ours_stands =
                option == "A" && target == us && keep.1.as_ref().is_none_or(|t| *t == us);
            if keep.0.as_deref() != Some("B") && !ours_stands {
                if let Some((threat, n)) = self.host_denial(resolution, pid, votes, &others) {
                    let deny = Self::congress_choice_key("B", &threat);
                    self.host_moves_the_ballot(resolution, pid, votes, deny, n, "denied");
                    return;
                }
            }
        }
        // The fewest of our votes that leave the result as it is.
        let trimmed = (1..votes).find(|&n| outcome(&option, &target, n) == keep);
        // 2. The outcome is our vote.
        if keep == (Some(option.clone()), Some(target.clone())) {
            if let (false, Some(n)) = (buys, trimmed) {
                self.host_moves_the_ballot(resolution, pid, votes, choice, n, "trimmed");
            }
            return;
        }
        let fewest_carry = |o: &str, t: &str| {
            (1..=votes).find(|&n| outcome(o, t, n) == (Some(o.to_string()), Some(t.to_string())))
        };
        // Joining another winner is for the point alone, so without a
        // Diplomatic victory the vote stays where it is.
        let scores = self.victory_conditions.diplomatic;
        let mut trims = !scores;
        match &keep {
            // 3. A target tie.
            (Some(won), None) if buys && scores && resolution.id != "world_leader" => {
                if *won == option
                    && outcome(&option, &target, votes + 1)
                        == (Some(option.clone()), Some(target.clone()))
                    && self.congress_vote_cost(votes + 1) - self.congress_vote_cost(votes)
                        <= self.players[pid].diplomatic_favor + f64::EPSILON
                {
                    self.host_moves_the_ballot(
                        resolution,
                        pid,
                        votes,
                        choice,
                        votes + 1,
                        "carried",
                    );
                    return;
                }
                let (_, tally) = Self::host_target_tally(&others, won, &option, &target, votes);
                let top = tally.values().copied().max().unwrap_or(0);
                let in_tie = *won == option && tally.get(&target) == Some(&top);
                if top > 0 && !in_tie && tally.get(&us) != Some(&top) {
                    let first_tied = resolution.choices.iter().find_map(|c| {
                        let (o, t) = Self::congress_choice_parts(c);
                        (o == won
                            && tally.get(t) == Some(&top)
                            && self.congress_choice_open_to(pid, &resolution.id, c))
                        .then(|| t.to_string())
                    });
                    if let Some((t, n)) =
                        first_tied.and_then(|t| fewest_carry(won, &t).map(|n| (t, n)))
                    {
                        let settled = Self::congress_choice_key(won, &t);
                        self.host_moves_the_ballot(resolution, pid, votes, settled, n, "settled");
                        return;
                    }
                }
            }
            // 4. The join.
            (Some(won), Some(carried)) if scores => {
                let joined = Self::congress_choice_key(won, carried);
                if resolution.choices.contains(&joined)
                    && self.congress_choice_open_to(pid, &resolution.id, &joined)
                {
                    if let Some(n) = fewest_carry(won, carried) {
                        self.host_moves_the_ballot(resolution, pid, votes, joined, n, "joined");
                        return;
                    }
                } else {
                    trims = true;
                }
            }
            _ => {}
        }
        // 5. The offer, and the trim of a vote that stands on a miss.
        if buys && scores {
            if let Some((offer, n)) = self.host_offer(resolution, pid, votes, &others, &keep.0) {
                self.host_moves_the_ballot(resolution, pid, votes, offer, n, "offered");
            }
        } else if let (false, true, Some(n)) = (buys, trims, trimmed) {
            self.host_moves_the_ballot(resolution, pid, votes, choice, n, "trimmed");
        }
    }

    /// The result of `others`' votes with `n` of ours on (`option`,
    /// `target`): the option, `None` on a tie, then the target among its
    /// voters, `None` on a tie.
    fn host_outcome(
        others: &[(String, String, u32)],
        option: &str,
        target: &str,
        n: u32,
    ) -> (Option<String>, Option<String>) {
        let mut by_option: BTreeMap<&str, u32> = BTreeMap::new();
        for (o, _, v) in others {
            *by_option.entry(o).or_insert(0) += v;
        }
        *by_option.entry(option).or_insert(0) += n;
        let top = by_option.values().copied().max().unwrap_or(0);
        let mut leaders = by_option
            .iter()
            .filter(|(_, v)| **v == top)
            .map(|(o, _)| *o);
        let (Some(won), None) = (leaders.next(), leaders.next()) else {
            return (None, None);
        };
        (
            Some(won.to_string()),
            Self::host_target_tally(others, won, option, target, n).0,
        )
    }

    /// Whether `pid`'s claim is worth more than the -2 option B is about to
    /// give `rival`: the claim's two points spare us a whole session on the way
    /// to a Diplomatic victory, and the rival cannot be there by the session we
    /// finish in. A session with this resolution pays 5 at most, 3 of them for
    /// matching votes; the rival gets the 3, as the other 2 are our next claim.
    ///
    /// Live, `civvis-t12-20261228T022501Z` t131: 10 points and 663 Favor, all
    /// five rivals on B, against a rival on 12. The seat joined them, stood on
    /// 18 at t152 and won at t172; 17 votes (544 Favor) would have won at t152.
    fn claim_outruns_the_denial(&self, pid: usize, rival: &str) -> bool {
        let Some(rival) = rival.parse().ok().and_then(|r: usize| self.players.get(r)) else {
            return false;
        };
        let ours = self.players[pid].dvp;
        let sessions_left = |points: i64| ((DIPLOMATIC_VICTORY_POINTS - points).max(0) + 4) / 5;
        let left = sessions_left(ours + 5);
        left < sessions_left(ours + 3) && rival.dvp + 3 + 3 * left < DIPLOMATIC_VICTORY_POINTS
    }

    /// The rival first among option A's voters and the fewest of our votes
    /// that put option B on it, when its points and the price allow it: the
    /// denial of [`Game::join_the_cast`].
    fn host_denial(
        &self,
        resolution: &CongressResolution,
        pid: usize,
        votes: u32,
        others: &[(String, String, u32)],
    ) -> Option<(String, u32)> {
        let mut tally: BTreeMap<&str, u32> = BTreeMap::new();
        for (_, target, v) in others.iter().filter(|(option, _, _)| option == "A") {
            *tally.entry(target).or_insert(0) += v;
        }
        let points = |target: &str| {
            let rival = target.parse::<usize>().ok()?;
            Some(self.players.get(rival)?.dvp)
        };
        let (threat, held) = tally
            .into_iter()
            .filter(|(target, _)| *target != pid.to_string())
            .map(|(target, v)| (v, points(target).unwrap_or(0), std::cmp::Reverse(target)))
            .max()
            .map(|(_, held, threat)| (threat.0, held))?;
        let deny = Self::congress_choice_key("B", threat);
        if held < HOST_DENY_FLOOR
            || !resolution.choices.contains(&deny)
            || !self.congress_choice_open_to(pid, &resolution.id, &deny)
        {
            return None;
        }
        let mut limit = self.players[pid].diplomatic_favor + self.congress_vote_cost(votes);
        if held < HOST_DENY_BANK_FLOOR {
            limit = limit.min(HOST_DENY_FAVOR);
        }
        let carried = (Some("B".to_string()), Some(threat.to_string()));
        (1..=HOST_CLAIM_VOTE_LIMIT)
            .take_while(|&n| self.congress_vote_cost(n) <= limit + f64::EPSILON)
            .find(|&n| Self::host_outcome(others, "B", threat, n) == carried)
            .map(|n| (threat.to_string(), n))
    }

    /// The cheapest result of a regular resolution our ballot offers, for a
    /// vote that would miss the one that stands: the offer of
    /// [`Game::join_the_cast`]. At one price, what helps us comes first (A on
    /// us, B on us for Public Relations), then the option that carries
    /// already, then the ballot's order, and what would hurt us last.
    fn host_offer(
        &self,
        resolution: &CongressResolution,
        pid: usize,
        votes: u32,
        others: &[(String, String, u32)],
        carrying: &Option<String>,
    ) -> Option<(String, u32)> {
        if resolution.id == "world_leader" {
            return None;
        }
        let bank = self.players[pid].diplomatic_favor + self.congress_vote_cost(votes);
        let limit = if self.players[pid].dvp >= HOST_OFFER_BANK_POINTS {
            bank
        } else {
            bank.min(HOST_OFFER_FAVOR)
        };
        let feeds = |choice: &str| {
            resolution.ballots.iter().any(|(voter, (cast, n))| {
                *voter != pid
                    && *n > 0
                    && cast == choice
                    && self.players[*voter].dvp >= HOST_FEED_CEILING
            })
        };
        let us = pid.to_string();
        let civilizations = CIVILIZATION_RESOLUTIONS.contains(&resolution.id.as_str());
        let helps = if resolution.id == "public_relations" {
            "B"
        } else {
            "A"
        };
        let mut best: Option<(u32, u8, String)> = None;
        for option in ["A", "B"] {
            for choice in &resolution.choices {
                let (o, target) = Self::congress_choice_parts(choice);
                if o != option
                    || feeds(choice)
                    || !self.congress_choice_open_to(pid, &resolution.id, choice)
                {
                    continue;
                }
                let carried = (Some(o.to_string()), Some(target.to_string()));
                let Some(n) = (1..=HOST_CLAIM_VOTE_LIMIT)
                    .take_while(|&n| self.congress_vote_cost(n) <= limit + f64::EPSILON)
                    .find(|&n| Self::host_outcome(others, o, target, n) == carried)
                else {
                    continue;
                };
                let rank = if civilizations && target == us {
                    if o == helps {
                        0
                    } else {
                        3
                    }
                } else if carrying.as_deref().is_none_or(|won| won == o) {
                    1
                } else {
                    2
                };
                if best.as_ref().is_none_or(|(m, r, _)| (n, rank) < (*m, *r)) {
                    best = Some((n, rank, choice.clone()));
                }
            }
        }
        best.map(|(n, _, choice)| (choice, n))
    }

    /// Move `pid`'s ballot to `choice` with `n` votes: the Favor of the
    /// difference comes back (or is paid, for more votes), and the counter
    /// `congress:host_{what}` counts it.
    fn host_moves_the_ballot(
        &mut self,
        resolution: &mut CongressResolution,
        pid: usize,
        votes: u32,
        choice: String,
        n: u32,
        what: &str,
    ) {
        let refund = self.congress_vote_cost(votes) - self.congress_vote_cost(n);
        self.players[pid].diplomatic_favor += refund;
        resolution.ballots.insert(pid, (choice, n));
        *self.players[pid]
            .counters
            .entry(format!("congress:host_{what}"))
            .or_insert(0) += 1;
    }

    /// The target votes among option `won`'s voters, ours added when we sit
    /// on it, and the strict top target (`None` on a tie or no votes).
    fn host_target_tally(
        others: &[(String, String, u32)],
        won: &str,
        option: &str,
        target: &str,
        n: u32,
    ) -> (Option<String>, BTreeMap<String, u32>) {
        let mut tally: BTreeMap<String, u32> = BTreeMap::new();
        for (o, t, v) in others {
            if o == won {
                *tally.entry(t.clone()).or_insert(0) += v;
            }
        }
        if option == won {
            *tally.entry(target.to_string()).or_insert(0) += n;
        }
        let top = tally.values().copied().max().unwrap_or(0);
        let mut leaders = tally.iter().filter(|(_, v)| **v == top).map(|(t, _)| t);
        let strict = match (leaders.next(), leaders.next()) {
            (Some(t), None) if top > 0 => Some(t.clone()),
            _ => None,
        };
        (strict, tally)
    }

    /// Drop the resolutions that have run out. A World Ideology's extra place
    /// goes with it, and so does the card in it.
    pub(super) fn expire_congress_effects(&mut self) {
        let turn = self.turn;
        let ideology = self
            .active_congress_effects
            .iter()
            .find(|effect| effect.expires <= turn && effect.resolution == "world_ideology")
            .map(|effect| effect.target.clone());
        self.active_congress_effects
            .retain(|effect| effect.expires > turn);
        if let Some(government) = ideology {
            for pid in 0..self.players.len() {
                if self.players[pid].government.as_deref() == Some(&government) {
                    self.note_policy_slots_changed(pid);
                    self.trim_policies_to_slots(pid);
                }
            }
        }
    }

    pub(super) fn convene_congress(&mut self) {
        self.expire_congress_effects();
        let mut candidates = self.regular_congress_candidates();
        if candidates.is_empty() {
            return;
        }
        // Three are drawn and the first two sit, but a first one that the last
        // session had gives way to the third. So two sessions running can share
        // a resolution and never both. All 24 logged sessions that could be read
        // came this way.
        let mut resolutions = Vec::new();
        while !candidates.is_empty() && resolutions.len() < 3 {
            let index = self.rng.below(candidates.len());
            resolutions.push(candidates.remove(index));
        }
        let sat_last = |resolution: &CongressResolution| {
            self.active_congress_effects
                .iter()
                .any(|effect| effect.resolution == resolution.id)
        };
        if resolutions.len() == 3 && sat_last(&resolutions[0]) {
            resolutions.remove(0);
        }
        resolutions.truncate(2);
        // WC_RES_DIPLOVICTORY is injected after the two ordinary draws.
        // Disabling this victory leaves the pool and draw order intact.
        if self.congress_may_open("world_leader") && self.victory_conditions.diplomatic {
            let players = self
                .players
                .iter()
                .filter(|player| self.victory_eligible(player.id))
                .map(|player| player.id.to_string());
            if let Some(resolution) =
                Self::congress_resolution("world_leader", "Diplomatic Victory", players)
            {
                resolutions.push(resolution);
            }
        }
        // `EMERGENCY_TRIGGER_WORLD_CONGRESS`: a scored competition has no
        // clock of its own, a regular session votes on one.
        resolutions.extend(self.competition_vote());
        self.congress = Some(CongressSession {
            convened: self.turn,
            closes: self.congress_vote_deadline(),
            resolutions,
        });
        self.next_regular_congress = Some(self.turn + self.standard_duration(30));
    }

    /// Process the results before opening another vote, which is one full
    /// round of the players at every speed.
    pub(super) fn process_congress(&mut self) {
        if self.is_finished() {
            return;
        }
        // A battlefield seats no Congress. Its two sides are at war from
        // the first turn and have nothing to legislate over — and a ballot
        // every thirty turns was what stopped a Medieval-or-later arena's
        // End Turn button dead on "Vote in the Congress".
        if self.is_arena() {
            return;
        }
        self.close_native_competition();
        // A competition's points count at once, as a wonder's do. They used to
        // wait for the next Congress, up to a whole interval later, and a
        // rival could win in between.
        self.award_diplomatic_victory();
        if self.is_finished() {
            return;
        }
        self.initialize_congress_calendar();
        self.expire_congress_effects();
        if self
            .congress
            .as_ref()
            .is_some_and(|session| self.turn >= session.closes)
        {
            self.resolve_congress();
            if self.is_finished() {
                return;
            }
        }
        if self.congress.is_none() && !self.pending_emergencies.is_empty() {
            self.convene_pending_emergency();
        }
        // Whether the regular session is displaced turns on what actually
        // opened, not on what was queued: `convene_pending_emergency` drops
        // proposals whose target, city or membership has since gone, and a
        // queue that emptied without seating anybody has displaced nothing.
        // Testing the queue instead cost the world its Congress for a full
        // thirty turns over an emergency that never happened.
        self.open_congress_if_due();
    }

    /// Take every Emergency off the ballot, and close a session that votes on
    /// nothing else.
    pub(super) fn drop_emergency_ballots(&mut self) {
        let Some(session) = &mut self.congress else {
            return;
        };
        session
            .resolutions
            .retain(|resolution| Self::emergency_id_from_resolution(&resolution.id).is_none());
        if session.resolutions.is_empty() {
            self.congress = None;
        }
    }

    fn resolve_emergency_session(&mut self, resolution: &CongressResolution) {
        let Some(id) = Self::emergency_id_from_resolution(&resolution.id) else {
            return;
        };
        let Some(index) = self
            .pending_emergencies
            .iter()
            .position(|proposal| proposal.id == id)
        else {
            return;
        };
        let proposal = self.pending_emergencies.remove(index);
        let support = resolution
            .ballots
            .values()
            .filter(|(choice, _)| Self::congress_choice_parts(choice) == ("A", "support"))
            .map(|(_, votes)| *votes)
            .sum::<u32>();
        let oppose = resolution
            .ballots
            .values()
            .filter(|(choice, _)| Self::congress_choice_parts(choice) == ("B", "oppose"))
            .map(|(_, votes)| *votes)
            .sum::<u32>();
        let passed = support > oppose;
        for (voter, (choice, votes)) in &resolution.ballots {
            let supported = Self::congress_choice_parts(choice) == ("A", "support");
            if supported != passed {
                self.players[*voter].diplomatic_favor += self.congress_vote_cost(*votes);
            }
        }
        let never_began = |game: &mut Self| {
            let (kind, asked) = (&proposal.kind, proposal.requested);
            game.lock_out_emergency(kind, proposal.target, asked, &BTreeSet::new());
        };
        if !passed || !self.emergency_still_stands(&proposal) {
            never_began(self);
            return;
        }
        let is_a_war = emergency_is_a_war(&proposal.kind);
        let is_aid = emergency_is_aid(&proposal.kind);
        let members: BTreeSet<usize> = resolution
            .ballots
            .iter()
            .filter(|(voter, (choice, _))| {
                proposal.eligible.contains(voter)
                    && Self::congress_choice_parts(choice) == ("A", "support")
                    // Eligibility is captured when the Special Session is
                    // convened, but diplomacy keeps moving while ballots are
                    // open. A supporter can sign peace with the target before
                    // the result resolves; the binding treaty must keep that
                    // civilization out of the resulting coalition.
                    && (!is_a_war
                        || self
                            .peace_treaty_until(**voter, proposal.target)
                            .is_none())
            })
            .map(|(voter, _)| *voter)
            .collect();
        if members.is_empty() {
            never_began(self);
            return;
        }
        if is_aid {
            self.open_aid_request(&proposal.kind, proposal.target, members);
            return;
        }
        let ends =
            self.turn + self.standard_duration(super::emergencies::emergency_turns(&proposal.kind));
        if is_a_war {
            self.send_coalition_to_war(id, proposal.target, &members, ends);
        } else {
            // `KillFriendship`: a member and the target may have become
            // friends since the proposal.
            for member in &members {
                self.players[*member].friends_until.remove(&proposal.target);
                self.players[proposal.target].friends_until.remove(member);
            }
        }
        let city = self.emergency_goal(&proposal);
        self.active_emergencies.push(Emergency {
            id,
            kind: proposal.kind,
            target: proposal.target,
            city,
            original_owner: self
                .cities
                .get(&city)
                .map_or(proposal.original_owner, |city| city.original_owner),
            members,
            contributions: BTreeMap::new(),
            started: self.turn,
            ends,
            religion: proposal.religion,
            turns_held: 0,
        });
        self.share_emergency_visibility();
    }

    /// `WarOnTarget`, `RemovesWarState` and `OpenBorders`: every member is at
    /// war with the target, and at peace with open borders among themselves.
    fn send_coalition_to_war(
        &mut self,
        id: u32,
        target: usize,
        members: &BTreeSet<usize>,
        ends: u32,
    ) {
        let coalition_leader = *members.iter().next().unwrap();
        for member in members {
            // Emergency wars sever every bilateral relationship, including
            // the newer mission and promise ledgers. Keep this on the
            // same boundary as an ordinary declaration so a Congress result
            // cannot leave an Embassy or an Alliance active across war.
            self.end_bilateral_relations_for_war(*member, target);
            // A congress that names a target names it to everyone it enlists.
            self.record_contact(*member, target);
            self.at_war.insert(pair(*member, target));
            self.open_war_front(
                *member,
                target,
                WarDeclaration {
                    conflict: id,
                    declarer: coalition_leader,
                    target,
                    declared_front: *member == coalition_leader,
                    casus_belli: Some(EMERGENCY_WAR.to_string()),
                    joint_war_until: None,
                },
            );
        }
        let members_vec: Vec<usize> = members.iter().copied().collect();
        for (index, member) in members_vec.iter().enumerate() {
            for peer in members_vec.iter().skip(index + 1) {
                let key = pair(*member, *peer);
                if self.at_war.remove(&key) {
                    self.close_war_record(key, Some(("coalition", *member, *peer)));
                }
                self.players[*member].open_borders_until.insert(*peer, ends);
                self.players[*peer].open_borders_until.insert(*member, ends);
            }
        }
    }
}
