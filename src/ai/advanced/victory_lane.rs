//! Four genes for the victory lanes: the race the empire is actually in,
//! reaching the deciders that still read the expansion posture instead.
//!
//! All four are opt-in (`Kind::OptIn` in `genes.rs`), ship off, and are priced by
//! `gene_screen` before any promotion question is asked — see
//! `docs/GENE_SCREEN.md` and `docs/VICTORY_GENES.md`. They live in their own
//! file because they are one sentence each and `src/ai/advanced.rs` is the
//! most contended file in the repository (`tools/conflict_hotspots.py`).
//!
//! ## The measurement all four lane genes come from
//!
//! `assess` returns one `StrategicPlan::strategy`, and `take_turn_inner`
//! hands it to every lane-shaped subsystem in the turn: Great Person patronage,
//! the policy deck, the Culture faith pass and the space race. That is right
//! for a plan that carries victory content.
//! It is not what the plan carries while the empire is still settling:
//! `assess` returns **`Expansion`** — for an assigned lane explicitly
//! ("the assigned lane can still afford to expand first"), and for an
//! adaptive seat whenever it is short of cities with land still open.
//!
//! Measured at the deployment shape (6 players, 74×46, Online, 250 turns,
//! six games a lane, seeds 52000000.. and 53000000..):
//!
//! | seat | Expansion | Conquest | Recovery | on a victory lane |
//! |---|---:|---:|---:|---:|
//! | `--target culture` | 20.6% | 0.0% | 0.0% | 79.4% |
//! | `--target diplomatic` | 19.7% | 0.0% | 0.0% | 80.3% |
//! | `--target science` | 18.9% | 0.0% | 0.0% | 81.1% |
//! | `--target religious` | 5.2% | 0.0% | 0.0% | 94.8% |
//! | adaptive (no target) | 15.0% | 22.1% | 10.9% | **52.0%** |
//!
//! A targeted seat spends about a fifth of the game with no victory content
//! in its plan, and those are the **opening** turns — the ones
//! `docs/OPENINGS.md` measures as the correlate that decides the game. An
//! adaptive seat, which is what production ships and what every seat in a
//! native `gene_screen` game is, spends **48% of its seat-turns** under
//! Expansion, Conquest or Recovery.
//!
//! `victory_focus` already answers "which victory is this empire racing" for
//! both kinds of seat — the assigned target when there is one, the
//! best-progress lane when there is not — and `take_turn_inner` already uses
//! exactly that resolution for city dispositions. These genes extend it, one
//! decider at a time, to the deciders that still read the plan.
//!
//! ## Two scopes, because there are two kinds of decider
//!
//! **A choice among options the empire is making anyway** — the patronage
//! ranking and the policy deck — only needs the lane when the plan has
//! none. [`AdvancedAi::raced_lane`] therefore answers `None` for every plan
//! that is not `Expansion`: a `Conquest` or `Recovery` plan is a *deliberate*
//! refusal of the economic lanes, and overriding it is a different and much
//! riskier claim than filling in a posture that simply has no victory content
//! yet. The war case is left for its own gene and its own screen.
//!
//! **A whole pass switched off unless the plan names the lane** —
//! `culture_spending`, `space_race_production` — is different, and the
//! difference was measured rather than reasoned. Restricted to `Expansion`,
//! both were **strictly inert**: 0 of 4 paired `victory_eval` games diverged
//! for either, because a targeted seat's expansion window shuts at
//! `standard_duration(175)` (turn ~87 at Online) and neither pass can do
//! anything before the `conservation`, `cold_war` and `rocketry` era. What is
//! actually missing is not the settling turns: an **adaptive** seat holds the
//! Culture plan for 5.0% of its turns and the Science plan for 25.3%, so
//! those passes are all but unreachable without an assigned target. These two
//! follow the race under any posture short of `Recovery`.
//!
//! Pricing a currency is a third case and needs no posture test at all:
//! `competition-victory-points` asks only whether this empire is racing
//! Diplomacy.
//!
//! ## The genes
//!
//! **`lane-great-people`.** `advanced_great_people` ranks the classes by
//! `(strategy, kind)` affinity — Scientist 2.5 to Science, the three writer
//! classes 2.6 to Culture, Merchant 2.0 to Diplomacy — and an Expansion plan
//! reads 1.8 for Engineer and Merchant and 0.85 for everything else. A Great
//! Person is a finite global race: the class the lane needs is gone by the
//! time the plan says so.
//!
//! **`lane-culture-spending`.** `culture_spending` — the Naturalist that
//! founds a National Park, the Rock Bands that tour — runs on a named Culture
//! plan or when an adaptive seat's public focus selects Culture, and the Faith
//! reserve that keeps a Naturalist affordable is chosen by the same value. An
//! adaptive seat has no assigned target to carry into that pass, so the
//! deployed controller follows its public Culture focus there; the opt-in
//! remains the switch for a targeted seat whose current plan has not named
//! Culture. A targetless seat whose current posture is war or Science can also
//! reach the pass when the engine's own projected Culture curves still clear
//! the live-race floor; this keeps a real late Culture race from starving on
//! an incidental plan switch without making the forecast choose the grand
//! strategy.
//!
//! **`lane-space-race`.** Every gate in `science_production` asks for an
//! **explicitly assigned** `VictoryTarget::Science`: the pad count (1 rather
//! than the 3 the parallel laser race needs), the city a launch project may
//! claim, and the city a pad may be sited in. Production's agent has no
//! assigned target at all, so it races the space race at one pad and only in
//! cities with nothing else queued. A seat whose `victory_focus` is Science
//! is treated as a Science seat by all three, and the pass itself opens for
//! it.
//!
//! **`competition-victory-points`.** A scored competition's first place pays
//! Diplomatic Victory Points: 2 for the Climate Accords, Send Aid and Send
//! Military Aid, 1 for the World Games, the World's Fair and the International
//! Space Station (`Game::NATIVE_COMPETITIONS`). Thirteen of
//! the twenty points a diplomatic victory needs come from the Congress and
//! these competitions, and `host_competition_score_value` prices **none of
//! them** — it prices the competition's own score, at the same rate for a
//! Conquest seat as for a Diplomacy one. This is the absence
//! `strategic_wonder_value` already fixed for wonders, in the other half of
//! the same lane, using the same rule and the same denominator: one point is
//! `STRATEGIC_WONDER_VICTORY_VALUE / DIPLOMATIC_VICTORY_POINTS`. Paid only
//! where the points are actually collectable — this empire is racing
//! Diplomacy, the competition is open, and this completion would put the seat
//! at or in front of the leader.

use super::{AdvancedAi, GrandStrategy, StrategicPlan, VictoryTarget};
use crate::game::Game;

/// A projected Culture race this live is worth preserving as a Faith sink,
/// even when the adaptive posture is temporarily occupied elsewhere.
const ADAPTIVE_CULTURE_SPENDING_SCORE: i32 = 60;

/// The Faith a Culture seat on the Recovery plan keeps for Missionaries and
/// Inquisitors: about three at the live prices of 85 to 300. The military pass
/// opens at the same bank (`military_faith_spending`).
const RECOVERY_RELIGIOUS_FAITH: f64 = 600.0;

/// What one Diplomatic Victory Point is worth to a Diplomacy lane, in the
/// units `production_value` ranks in. The same number
/// `strategic_wonder_value` pays for the Statue of Liberty's four points —
/// `STRATEGIC_WONDER_VICTORY_VALUE / DIPLOMATIC_VICTORY_POINTS` — because a
/// point won in the Congress and a point built in a city are the same point.
pub(super) fn victory_point_value() -> f64 {
    super::STRATEGIC_WONDER_VICTORY_VALUE / crate::game::DIPLOMATIC_VICTORY_POINTS.max(1) as f64
}

impl AdvancedAi {
    /// `lane-great-people`: the lane Great Person patronage and the Great
    /// Person points a project earns are ranked by.
    ///
    /// ⚠ **This is the one gene here that overrides a war plan, and the scope
    /// was forced by two fires-checks.** Restricted to `Expansion` it was
    /// inert in both regimes — 0 of 4 targeted games, 0 of 36 native
    /// seat-pairs — for a reason the expansion window makes unavoidable:
    /// patronage needs a bank the opening rarely has, and a district project
    /// needs districts the opening has not built. Everything this decider
    /// ranks exists only after the settling turns are over.
    ///
    /// So this one asks the question at the posture where it is actually
    /// live, and where it is genuinely contestable: a `Conquest` plan ranks
    /// Generals and Admirals at 2.3 and the class the empire's *race* needs at
    /// 0.85. A Great Person is a finite global race and a war does not change
    /// which class wins it — but a war does need Generals, and which of those
    /// two is worth more is exactly what a screen is for. It is deliberately
    /// the cheapest and most reversible decider to test that on: no production
    /// is committed and no card is slotted, only a ranking among people the
    /// empire is competing for anyway. `Recovery` — losing ground at home —
    /// still keeps its own strategy.
    pub(super) fn great_person_lane(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> GrandStrategy {
        if !(self.lane_great_people || self.large_no_barbarians_planning_game(g))
            || plan.strategy == GrandStrategy::Recovery
        {
            return plan.strategy;
        }
        let lane = self.victory_focus(g, pid).strategy;
        if matches!(
            lane,
            GrandStrategy::Science
                | GrandStrategy::Culture
                | GrandStrategy::Religion
                | GrandStrategy::Diplomacy
        ) {
            lane
        } else {
            plan.strategy
        }
    }

    /// The lane the policy cards are chosen for.
    pub(super) fn policy_lane(&self, plan: &StrategicPlan) -> GrandStrategy {
        plan.strategy
    }

    /// ⚠ **NOT `lane_or_plan`, and the difference is the whole gene.** The
    /// three genes above choose between options the empire is picking anyway,
    /// so filling in an absent lane is enough. This one and
    /// [`AdvancedAi::space_race_lane`] switch a whole pass ON, and the pass
    /// they switch on can only act late: `culture_spending` needs the
    /// `conservation` civic for a National Park site and `cold_war` for a
    /// Rock Band, and the `Expansion` window shuts at
    /// `standard_duration(175)` — turn ~87 at Online. Restricted to
    /// Expansion, this gene was **strictly inert**: 0 of 4
    /// `victory_eval --target culture` games diverged. What was actually
    /// missing was not the settling turns; it was that an ADAPTIVE seat holds
    /// the Culture plan for only 5.0% of its turns, so the Culture lane's
    /// Faith purchases were all but unreachable without an assigned target.
    ///
    /// `Recovery` still refuses: an empire losing ground at home has better
    /// uses for its Faith than a Rock Band, and `military_faith_spending`
    /// runs after this.
    fn adaptive_culture_spending_signal(&self, g: &Game, pid: usize) -> bool {
        self.victory_planning
            && self.victory_target.is_none()
            // The opening and midgame already have the baseline Faith
            // priorities. Delay the city-wide projection until the late pass
            // where a posture switch can otherwise strand the Culture sink.
            && g.turn >= g.standard_duration(100)
            && self.culture_lane_forecast_reaches(g, pid, ADAPTIVE_CULTURE_SPENDING_SCORE)
    }

    fn adaptive_culture_lane_spends(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        culture_focus: bool,
    ) -> bool {
        self.victory_planning
            && self.victory_target.is_none()
            && plan.strategy != GrandStrategy::Recovery
            && (culture_focus || self.adaptive_culture_spending_signal(g, pid))
    }

    /// Whether a Culture seat on the Recovery plan may still buy its culture
    /// units: the complete host menus offer one for Faith and no soldier, and
    /// what the defence of the faith may need stays in the bank.
    ///
    /// Any religious unit on the menu used to close this, and a seat with a
    /// religion always has one. Live Deity 20261224T214233Z: a Culture seat
    /// at war from turn 104 bought no Rock Band until turn 126. Its Faith went
    /// from 705 to 7,164 at a price of 800, and it had 121 of the 257 visitors
    /// it needed. The other Culture seat had 229.
    ///
    /// Civilian and espionage Faith offers — Ethiopia's Council of Ministers
    /// Archaeologist (live `rhai5-ffa-20261227T211101Z-p1`, 17 turns holding up
    /// to 1,233 Faith with Cold War unlocked and zero Rock Bands bought),
    /// Monumentality Builders/Settlers/Traders, or Spies (live
    /// `rhai5-ffa-20261227T061532Z-p3`, 6 turns at up to 2,755 Faith) — are not
    /// soldiers either and must not hold back Culture Faith purchases.
    /// Faith a Culture seat in `Recovery` keeps untouched for military
    /// Faith-buying (Grand Master's Chapel, stricter while a city is under
    /// threat) and home religious defense so surplus Faith above it can still
    /// fund Rock Bands and Naturalists.
    pub(super) fn recovery_culture_faith_reserve(&self, g: &Game, pid: usize) -> f64 {
        let buys_soldiers = self.faith_buys_a_soldier(g, pid);
        let soldier_reserve = if buys_soldiers {
            if self.threatened_city(g, pid).is_some() {
                g.game_speed.scale(1_800.0)
            } else {
                g.game_speed.scale(1_200.0)
            }
        } else {
            0.0
        };
        let religious_reserve = if g.players[pid].religion.is_some() {
            RECOVERY_RELIGIOUS_FAITH
        } else {
            0.0
        };
        soldier_reserve + religious_reserve
    }

    fn recovery_faith_is_spare(&self, g: &Game, pid: usize) -> bool {
        if !self.observed_player && g.host_purchasable.is_empty() && self.plays_planning_rules() {
            let has_rock_bands = g.players[pid].civics.contains(&Self::rock_band_civic(g));
            let has_park_sites = !g.national_park_sites(pid).is_empty();
            let mut culture_offer: Option<f64> = None;
            for city in g.player_city_ids(pid) {
                if has_rock_bands {
                    if let Some(price) = g.unit_purchase_cost(pid, city, "rock_band", "faith") {
                        culture_offer = Some(culture_offer.map_or(price, |other| other.max(price)));
                    }
                }
                if has_park_sites {
                    if let Some(price) = g.unit_purchase_cost(pid, city, "naturalist", "faith") {
                        culture_offer = Some(culture_offer.map_or(price, |other| other.max(price)));
                    }
                }
            }
            // `military_faith_spending` has already run earlier in the turn.
            // Keep a dedicated army + religious reserve intact (larger when a
            // city is actively threatened), while letting surplus Faith above
            // it buy Rock Bands and Naturalists instead of hoarding thousands.
            let reserve = self.recovery_culture_faith_reserve(g, pid);
            return culture_offer.is_some_and(|price| g.players[pid].faith >= price + reserve);
        }
        let mut culture_offer: Option<f64> = None;
        let mut religious_offer = false;
        let mut military_offer = false;
        for city in g.player_city_ids(pid) {
            let Some(menu) = g.host_purchasable.get(&city) else {
                return false;
            };
            for (item, quote) in menu {
                let (Some(price), Some(unit)) = (quote.faith, item.strip_prefix("unit:")) else {
                    continue;
                };
                if matches!(unit, "naturalist" | "rock_band") {
                    // The dearest, so that either purchase leaves the reserve.
                    culture_offer = Some(culture_offer.map_or(price, |other| other.max(price)));
                } else if let Some(spec) = g.rules.units.get(unit) {
                    if spec.class == "religious" {
                        religious_offer = true;
                    } else if spec.class != "civilian" && spec.class != "espionage" {
                        if self.plays_planning_rules() {
                            military_offer = true;
                        } else {
                            return false;
                        }
                    }
                } else {
                    return false;
                }
            }
        }
        culture_offer.is_some_and(|price| {
            if military_offer {
                let soldier_floor = if self.threatened_city(g, pid).is_some() {
                    g.game_speed.scale(1_800.0)
                } else {
                    g.game_speed.scale(1_200.0)
                };
                let reserve = self.recovery_culture_faith_reserve(g, pid).max(
                    soldier_floor
                        + if religious_offer {
                            RECOVERY_RELIGIOUS_FAITH
                        } else {
                            0.0
                        },
                );
                g.players[pid].faith >= price + reserve
            } else {
                !religious_offer || g.players[pid].faith >= price + RECOVERY_RELIGIOUS_FAITH
            }
        })
    }

    pub(super) fn culture_lane_spends(&self, g: &Game, pid: usize, plan: &StrategicPlan) -> bool {
        // The victory focus and the adaptive forecast below each project the
        // culture race from every major's city yields; one memo shares them.
        let _memo = g.query_memo();
        let culture_focus = self.victory_focus(g, pid).strategy == GrandStrategy::Culture;
        // Recovery keeps its reserve unless complete host menus (or a native
        // simulation board with no Faith-purchasable soldiers) confirm that the
        // named Culture seat has Faith its defence has no use for.
        let named_culture = self.active_victory_target(g) == Some(VictoryTarget::Culture);
        (plan.strategy != GrandStrategy::Recovery
            || named_culture && self.recovery_faith_is_spare(g, pid))
            && (named_culture || self.adaptive_culture_lane_spends(g, pid, plan, culture_focus))
    }

    /// The lane the Culture Faith reserve is sized for: `Culture` when this
    /// empire is racing it, the plan's own strategy otherwise.
    pub(super) fn culture_faith_lane(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> GrandStrategy {
        if self.culture_lane_spends(g, pid, plan) {
            GrandStrategy::Culture
        } else {
            plan.strategy
        }
    }

    /// `lane-space-race`: whether this empire is racing Science, for the
    /// space race's purposes.
    ///
    /// Every gate in `science_production` asks for an **explicitly assigned**
    /// `VictoryTarget::Science` — the pad count (1 rather than the 3 the
    /// parallel laser race needs), the city a launch project may claim, and
    /// the city a pad may be sited in. The agent production ships has no
    /// assigned target at all, so it races the space race at one pad and only
    /// in cities with nothing else queued. With this on, a seat whose
    /// `victory_focus` is Science is treated as a Science seat by all three,
    /// and the pass itself opens for it — `Recovery` still refuses outright.
    pub(super) fn space_race_lane(&self, g: &Game, pid: usize) -> bool {
        self.lane_space_race && self.victory_focus(g, pid).strategy == GrandStrategy::Science
    }

    /// The dispatcher's half of `lane-space-race`: run the pass for a Science
    /// racer whose plan has not named the lane, short of a Recovery posture.
    pub(super) fn space_race_lane_opens(&self, g: &Game, pid: usize, plan: &StrategicPlan) -> bool {
        plan.strategy != GrandStrategy::Recovery && self.space_race_lane(g, pid)
    }

    /// `competition-victory-points`: what the Diplomatic Victory Points a
    /// scored competition's first place pays are worth to this seat, on top
    /// of the competition score `host_competition_score_value` already
    /// prices.
    ///
    /// Zero unless the gene is on, the raced lane is Diplomacy, the
    /// competition actually pays points, and this completion would put the
    /// seat at or in front of the current leader — points that go to
    /// somebody else are not this project's to claim.
    pub(super) fn competition_victory_point_value(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        kind: &str,
        score_gain: f64,
    ) -> f64 {
        // ⚠ ORDERED CHEAPEST FIRST, BECAUSE THIS RUNS INSIDE
        // `production_value` — once per legal item per city per turn, which
        // the profile puts at ~95% of the main thread. The flag, a table
        // lookup and the competition's own record all answer without touching
        // the board; `raced_lane` walks every lane's progress and is asked
        // last, only for a project that is actually a scored competition's
        // and that this seat could actually take first place in.
        if !self.competition_victory_points
            || (self.plays_planning_rules() && plan.strategy == GrandStrategy::Recovery)
        {
            return 0.0;
        }
        let points = Game::competition_victory_points(kind);
        if points == 0 {
            return 0.0;
        }
        let Some(competition) = g.host_competition(pid, kind) else {
            return 0.0;
        };
        if competition.ours + score_gain + f64::EPSILON < competition.leader {
            return 0.0;
        }
        // ⚠ NOT `raced_lane`, which requires an `Expansion` plan: every
        // scored congress competition is gated on world era 4 to 8
        // (`Game::NATIVE_COMPETITIONS`), and a targeted seat's expansion
        // window shuts at `standard_duration(175)` — turn ~87 at Online. Under
        // that restriction this priced nothing at all: 0 of 4
        // `victory_eval --target diplomatic` games diverged. Pricing a
        // currency correctly is not a posture override, so the test is simply
        // whether this empire is racing Diplomacy. The plan answers for free
        // in the common case; `victory_focus` is asked only when it does not.
        if plan.strategy != GrandStrategy::Diplomacy
            && self.victory_focus(g, pid).strategy != GrandStrategy::Diplomacy
        {
            return 0.0;
        }
        points as f64 * victory_point_value()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::advanced::VictoryTarget;
    use crate::game::{Game, GameOptions};
    use std::collections::BTreeMap;
    use std::sync::Arc;

    fn game() -> Game {
        Game::new_with(GameOptions {
            barbarians: false,
            speed: "online".to_string(),
            ..GameOptions::new(4, 40, 26, 77_000, 250, 4)
        })
    }

    fn expansion_plan() -> StrategicPlan {
        StrategicPlan {
            strategy: GrandStrategy::Expansion,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: 0,
        }
    }

    /// The premise, stated as a test: a seat told to play for Culture and
    /// still settling hands every remaining lane decider `Expansion`, and the raced
    /// lane is `Culture` the whole time.
    #[test]
    fn an_assigned_lane_is_invisible_to_the_deciders_while_the_empire_settles() {
        let g = game();
        let plan = expansion_plan();
        let mut armed = AdvancedAi::targeting(VictoryTarget::Culture);
        armed.enable_lane_great_people();
        assert_eq!(
            armed.great_person_lane(&g, 0, &plan),
            GrandStrategy::Culture
        );
        assert_eq!(
            armed.culture_faith_lane(&g, 0, &plan),
            GrandStrategy::Culture
        );
    }

    /// A temporary Conquest or Science posture must not strand a targetless
    /// seat whose published Culture curves still close before the clock. The
    /// adaptive signal is deliberately narrower than the public focus: a weak
    /// projection stays shut, and an explicitly targeted seat keeps its
    /// opt-in boundary.
    #[test]
    fn adaptive_culture_sink_survives_a_non_culture_posture_only_when_projected() {
        let mut g = game();
        g.turn = 200;
        g.players[0].civics.insert(crate::name!("cold_war"));
        let per_visitor = g.tourism_per_visitor();
        for rival in 1..4 {
            g.record_contact(0, rival);
            g.players[rival].culture_lifetime = 10_000.0;
            g.players[0]
                .tourism_pressure
                .insert(rival, 10.0 * per_visitor);
        }
        Arc::make_mut(&mut g.observed_tourism_per_turn).insert(0, 200.0);
        g.players[0].science_projects.extend([
            "launch_earth_satellite".to_string(),
            "launch_moon_landing".to_string(),
            "launch_mars_colony".to_string(),
            "exoplanet_expedition".to_string(),
        ]);

        let plan = StrategicPlan {
            strategy: GrandStrategy::Science,
            ..expansion_plan()
        };
        let adaptive = AdvancedAi::new();
        assert_eq!(
            adaptive.victory_focus(&g, 0).strategy,
            GrandStrategy::Science,
            "the current posture is deliberately not Culture"
        );
        let projected = adaptive.culture_lane_forecast_score(&g, 0);
        assert!(
            projected >= ADAPTIVE_CULTURE_SPENDING_SCORE,
            "fixture must clear the adaptive floor ({projected})"
        );
        assert!(adaptive.adaptive_culture_spending_signal(&g, 0));
        assert!(adaptive.culture_lane_spends(&g, 0, &plan));
        assert_eq!(
            adaptive.culture_faith_lane(&g, 0, &plan),
            GrandStrategy::Culture
        );

        let mut weak = g.clone();
        Arc::make_mut(&mut weak.observed_tourism_per_turn).insert(0, 20.0);
        // The floor check stops pricing rivals early; it must still say
        // exactly what the full score says, on either side of every floor.
        for game in [&g, &weak] {
            for seat in 0..game.players.len() {
                let score = adaptive.culture_lane_forecast_score(game, seat);
                for floor in [
                    -1,
                    0,
                    1,
                    30,
                    ADAPTIVE_CULTURE_SPENDING_SCORE,
                    score,
                    score + 1,
                    100,
                    101,
                ] {
                    assert_eq!(
                        adaptive.culture_lane_forecast_reaches(game, seat, floor),
                        score >= floor,
                        "seat {seat} score {score} floor {floor}"
                    );
                }
            }
        }
        assert!(!adaptive.adaptive_culture_spending_signal(&weak, 0));
        assert!(!adaptive.culture_lane_spends(&weak, 0, &plan));

        let targeted = AdvancedAi::targeting(VictoryTarget::Science);
        assert!(
            !targeted.culture_lane_spends(&g, 0, &plan),
            "explicit targets still require the Culture spending opt-in"
        );
        let recovery = StrategicPlan {
            strategy: GrandStrategy::Recovery,
            ..plan
        };
        assert!(!adaptive.culture_lane_spends(&g, 0, &recovery));
    }

    /// `lane-great-people` is the exception, and says so: it overrides a
    /// Conquest plan and stops at Recovery.
    #[test]
    fn the_great_person_gene_outlives_a_war_but_not_a_rout() {
        let g = game();
        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        ai.enable_lane_great_people();
        let war = StrategicPlan {
            strategy: GrandStrategy::Conquest,
            ..expansion_plan()
        };
        assert_eq!(ai.great_person_lane(&g, 0, &war), GrandStrategy::Science);
        let rout = StrategicPlan {
            strategy: GrandStrategy::Recovery,
            ..expansion_plan()
        };
        assert_eq!(ai.great_person_lane(&g, 0, &rout), GrandStrategy::Recovery);
        let mut off = AdvancedAi::targeting(VictoryTarget::Science);
        off.disable_lane_great_people();
        assert_eq!(off.great_person_lane(&g, 0, &war), GrandStrategy::Conquest);
    }

    /// The two capability genes switch a whole pass on, and the pass can only
    /// act in an era the expansion window never reaches — so they are scoped
    /// to the race rather than to the posture. `Recovery` still refuses.
    #[test]
    fn the_two_capability_genes_follow_the_race_and_stop_at_recovery() {
        let g = game();
        let mut science = AdvancedAi::targeting(VictoryTarget::Science);
        science.enable_lane_space_race();
        let culture = AdvancedAi::targeting(VictoryTarget::Culture);
        for strategy in [
            GrandStrategy::Expansion,
            GrandStrategy::Conquest,
            GrandStrategy::Science,
        ] {
            let plan = StrategicPlan {
                strategy,
                ..expansion_plan()
            };
            assert!(
                science.space_race_lane_opens(&g, 0, &plan),
                "the space race follows a Science racer under {strategy:?}"
            );
            assert!(
                culture.culture_lane_spends(&g, 0, &plan),
                "the Culture Faith pass follows a Culture racer under {strategy:?}"
            );
        }
        let losing = StrategicPlan {
            strategy: GrandStrategy::Recovery,
            ..expansion_plan()
        };
        assert!(
            !science.space_race_lane_opens(&g, 0, &losing),
            "an empire losing ground at home does not start a Spaceport"
        );
        assert!(
            !culture.culture_lane_spends(&g, 0, &losing),
            "nor buy a Rock Band"
        );
    }

    /// The space race gene opens the pass for a Science racer and for nobody
    /// else, and stays shut until it is armed.
    #[test]
    fn the_space_race_pass_opens_only_for_a_science_racer() {
        let g = game();
        let plan = expansion_plan();
        let mut science = AdvancedAi::targeting(VictoryTarget::Science);
        assert!(
            !science.space_race_lane_opens(&g, 0, &plan),
            "off by default"
        );
        assert!(!science.space_race_lane(&g, 0), "off by default");
        science.enable_lane_space_race();
        assert!(science.space_race_lane_opens(&g, 0, &plan));
        assert!(
            science.space_race_lane(&g, 0),
            "and the pad count, project city and pad site read the same answer"
        );

        let mut culture = AdvancedAi::targeting(VictoryTarget::Culture);
        culture.enable_lane_space_race();
        assert!(!culture.space_race_lane_opens(&g, 0, &plan));
        assert!(!culture.space_race_lane(&g, 0));
    }

    /// One point of the twenty is priced the same whether a wonder or a
    /// competition pays it.
    #[test]
    fn a_congress_point_is_worth_what_a_wonder_point_is_worth() {
        assert_eq!(
            victory_point_value(),
            super::super::STRATEGIC_WONDER_VICTORY_VALUE
                / crate::game::DIPLOMATIC_VICTORY_POINTS as f64
        );
        assert!(
            victory_point_value() > 0.0,
            "a point of the win is worth something"
        );
    }

    /// The competition table is read from the engine's own specs, so a seat
    /// cannot be told a competition pays points it does not pay.
    #[test]
    fn the_competition_points_come_from_the_engines_own_table() {
        assert_eq!(
            Game::competition_victory_points("EMERGENCY_CLIMATE_ACCORDS"),
            2
        );
        assert_eq!(Game::competition_victory_points("EMERGENCY_WORLD_GAMES"), 1);
        assert_eq!(Game::competition_victory_points("EMERGENCY_SEND_AID"), 2);
        assert_eq!(Game::competition_victory_points("not_a_competition"), 0);
    }

    /// Every game runs its competitions; the live bridge's mirror supplies
    /// the host's in `Game::host_competitions`. This test seats one, so the
    /// branch is proved rather than assumed.
    #[test]
    fn an_open_competition_pays_its_points_to_a_diplomacy_racer() {
        let mut g = game();
        g.competition = Some(crate::game::Competition {
            kind: "EMERGENCY_CLIMATE_ACCORDS".to_string(),
            ends: g.turn + 30,
            target: None,
            scores: BTreeMap::new(),
            members: Default::default(),
        });
        let plan = StrategicPlan {
            strategy: GrandStrategy::Diplomacy,
            ..expansion_plan()
        };
        let mut off = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        assert_eq!(
            off.competition_victory_point_value(&g, 0, &plan, "EMERGENCY_CLIMATE_ACCORDS", 100.0),
            0.0,
            "off by default"
        );
        off.enable_competition_victory_points();
        assert_eq!(
            off.competition_victory_point_value(&g, 0, &plan, "EMERGENCY_CLIMATE_ACCORDS", 100.0),
            2.0 * victory_point_value(),
            "the Climate Accords pay two of the twenty"
        );

        // And not to a seat that could not take first place with it.
        g.competition.as_mut().unwrap().scores.insert(1, 500.0);
        assert_eq!(
            off.competition_victory_point_value(&g, 0, &plan, "EMERGENCY_CLIMATE_ACCORDS", 100.0),
            0.0,
            "a completion that still leaves the leader ahead claims no points"
        );
    }

    /// No competition is open in a fresh game, so nothing is priced — the
    /// gene cannot pay for points that are not on offer.
    #[test]
    fn no_open_competition_pays_nothing() {
        let g = game();
        let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        ai.enable_competition_victory_points();
        let plan = expansion_plan();
        assert_eq!(
            ai.competition_victory_point_value(&g, 0, &plan, "EMERGENCY_CLIMATE_ACCORDS", 100.0),
            0.0
        );
    }

    /// And a lane that is not Diplomacy never claims them, whatever is open.
    #[test]
    fn only_the_diplomacy_lane_prices_the_points() {
        let g = game();
        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        ai.enable_competition_victory_points();
        let plan = expansion_plan();
        assert_eq!(
            ai.competition_victory_point_value(&g, 0, &plan, "EMERGENCY_SEND_AID", 200.0),
            0.0
        );
    }
    #[test]
    fn recovery_culture_faith_spends_only_with_complete_nonmilitary_host_menus() {
        let mut g = game();
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &crate::game::Action::FoundCity { unit: settler })
            .unwrap();
        let city = g.player_city_ids(0)[0];
        let mut plan = expansion_plan();
        plan.strategy = GrandStrategy::Recovery;
        let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
        ai.enable_live_bridge();
        // Exercise the recovery gate at the host's quoted price, independent
        // of which pricing policy the deployment batch currently selects.
        ai.enable_engine_faith_price();
        // This test pins the recovery gate's own purchase; the conversion
        // reservation gene takes over the faith pass when it is on.
        g.players[0].faith = 500.0;
        g.players[0].civics.insert(crate::name!("cold_war"));
        assert!(
            !ai.culture_lane_spends(&g, 0, &plan),
            "missing menus retain the hold"
        );
        Arc::make_mut(&mut g.host_purchasable).insert(
            city,
            BTreeMap::from([(
                "unit:rock_band".to_string(),
                crate::game::HostPurchaseEntry {
                    gold: None,
                    faith: Some(300.0),
                },
            )]),
        );
        assert!(ai.culture_lane_spends(&g, 0, &plan));
        let mut buying = g.clone();
        ai.culture_spending(&mut buying, 0);
        assert!(buying
            .units
            .values()
            .any(|unit| unit.owner == 0 && unit.kind == "rock_band"));
        assert_eq!(buying.players[0].faith, 200.0);
        Arc::make_mut(&mut g.host_purchasable)
            .get_mut(&city)
            .unwrap()
            .insert(
                "unit:warrior".to_string(),
                crate::game::HostPurchaseEntry {
                    gold: None,
                    faith: Some(1_000.0),
                },
            );
        assert!(
            !ai.culture_lane_spends(&g, 0, &plan),
            "reserve even for an unaffordable military option"
        );
        Arc::make_mut(&mut g.host_purchasable)
            .get_mut(&city)
            .unwrap()
            .remove("unit:warrior");
        // Civilian and espionage Faith offers (Ethiopia's Archaeologist,
        // Monumentality Builders/Settlers/Traders, Spies) are not soldiers and
        // do not block spare Recovery Culture Faith spending.
        for non_soldier in [
            "unit:archaeologist",
            "unit:builder",
            "unit:settler",
            "unit:trader",
            "unit:spy",
        ] {
            Arc::make_mut(&mut g.host_purchasable)
                .get_mut(&city)
                .unwrap()
                .insert(
                    non_soldier.to_string(),
                    crate::game::HostPurchaseEntry {
                        gold: None,
                        faith: Some(535.0),
                    },
                );
            assert!(
                ai.culture_lane_spends(&g, 0, &plan),
                "{non_soldier} is not a soldier and must not block spare Culture Faith"
            );
            Arc::make_mut(&mut g.host_purchasable)
                .get_mut(&city)
                .unwrap()
                .remove(non_soldier);
        }
        // Military support and unknown Faith-purchasable units still hold Faith.
        for blocker in ["unit:battering_ram", "unit:unknown_mod_unit"] {
            Arc::make_mut(&mut g.host_purchasable)
                .get_mut(&city)
                .unwrap()
                .insert(
                    blocker.to_string(),
                    crate::game::HostPurchaseEntry {
                        gold: None,
                        faith: Some(400.0),
                    },
                );
            assert!(
                !ai.culture_lane_spends(&g, 0, &plan),
                "{blocker} retains the Recovery Faith hold"
            );
            Arc::make_mut(&mut g.host_purchasable)
                .get_mut(&city)
                .unwrap()
                .remove(blocker);
        }
        // A religious unit is offered to every seat with a religion. It holds
        // back what the defence of the faith may cost, not the whole bank —
        // even when a civilian Faith offer (e.g. Ethiopia's Archaeologist)
        // shares the menu.
        Arc::make_mut(&mut g.host_purchasable)
            .get_mut(&city)
            .unwrap()
            .insert(
                "unit:archaeologist".to_string(),
                crate::game::HostPurchaseEntry {
                    gold: None,
                    faith: Some(535.0),
                },
            );
        Arc::make_mut(&mut g.host_purchasable)
            .get_mut(&city)
            .unwrap()
            .insert(
                "unit:missionary".to_string(),
                crate::game::HostPurchaseEntry {
                    gold: None,
                    faith: Some(200.0),
                },
            );
        assert!(!ai.culture_lane_spends(&g, 0, &plan), "500 Faith");
        g.players[0].faith = 300.0 + RECOVERY_RELIGIOUS_FAITH;
        assert!(ai.culture_lane_spends(&g, 0, &plan), "900 Faith");
        g.players[0].faith = 500.0;
        Arc::make_mut(&mut g.host_purchasable)
            .get_mut(&city)
            .unwrap()
            .remove("unit:missionary");
        Arc::make_mut(&mut g.host_purchasable)
            .get_mut(&city)
            .unwrap()
            .remove("unit:archaeologist");
        assert!(!AdvancedAi::new().culture_lane_spends(&g, 0, &plan));
        assert!(!AdvancedAi::targeting(VictoryTarget::Science).culture_lane_spends(&g, 0, &plan));
        let second = g
            .map
            .tiles
            .iter()
            .find(|(pos, tile)| {
                !g.rules.is_water(tile)
                    && g.wdist(**pos, g.cities[&city].pos) > 4
                    && g.city_at(**pos).is_none()
            })
            .map(|(pos, _)| *pos)
            .unwrap();
        g.found_city_for(0, second, None);
        assert!(
            !ai.culture_lane_spends(&g, 0, &plan),
            "one missing city menu retains the hold"
        );
    }

    #[test]
    fn unthreatened_culture_recovery_spends_surplus_faith_above_soldier_reserve() {
        let mut g = Game::new_full(2, 30, 20, 77_302, 250, 0, false);
        g.game_speed = crate::setup::GameSpeed::Online;
        g.turn = 145;
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        g.apply(0, &crate::game::Action::FoundCity { unit: settler })
            .unwrap();
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        let city = g.player_city_ids(0)[0];
        g.players[0].civics.insert(crate::name!("cold_war"));
        g.players[0].civics.insert(crate::name!("space_race"));
        g.raise_test_chapel(city);
        let ai = AdvancedAi::targeting(VictoryTarget::Culture);
        let plan = StrategicPlan {
            strategy: GrandStrategy::Recovery,
            target_player: Some(1),
            target_city: None,
            threatened_city: None,
            desired_cities: 1,
            assessed_turn: g.turn,
        };
        let band_price = g
            .unit_purchase_cost(0, city, "rock_band", "faith")
            .expect("rock band faith price");
        let soldier_reserve = g.game_speed.scale(1_200.0);
        g.players[0].faith = band_price + soldier_reserve - 50.0;
        assert!(ai.faith_buys_a_soldier(&g, 0));
        assert!(
            !ai.culture_lane_spends(&g, 0, &plan),
            "below band + soldier reserve stays held for defense"
        );
        g.players[0].faith = band_price + soldier_reserve + 50.0;
        assert!(ai.faith_buys_a_soldier(&g, 0));
        assert!(
            ai.culture_lane_spends(&g, 0, &plan),
            "unthreatened Recovery spends surplus Faith above the soldier reserve"
        );
        // Frozen parity: non-planning controller keeps Recovery closed without host menus.
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Culture);
        frozen.victory_planning = false;
        assert!(!frozen.culture_lane_spends(&g, 0, &plan));

        // Even when a city is actively threatened with Grand Master's Chapel,
        // keep the stricter 1,800-Standard soldier reserve intact while letting
        // deep surplus Faith above it fund Rock Bands instead of hoarding.
        let city_pos = g.cities[&city].pos;
        let threat_pos = g
            .nbrs(city_pos)
            .into_iter()
            .find(|pos| g.map.get(*pos).is_some_and(|t| g.rules.is_passable(t)))
            .expect("adjacent passable tile");
        g.at_war.insert((0, 1));
        g.at_war.insert((1, 0));
        g.spawn_test_unit("tank", 1, threat_pos);
        let threatened_reserve = g.game_speed.scale(1_800.0);
        g.players[0].faith = band_price + threatened_reserve - 50.0;
        assert!(ai.threatened_city(&g, 0).is_some());
        assert!(
            !ai.culture_lane_spends(&g, 0, &plan),
            "below band + threatened soldier reserve stays held"
        );
        g.players[0].faith = band_price + threatened_reserve + 50.0;
        assert!(
            ai.culture_lane_spends(&g, 0, &plan),
            "deep surplus Faith above the threatened soldier reserve still funds Culture units"
        );
    }

    #[test]
    fn peaceful_culture_war_does_not_open_zero_bomber_or_pre_tourism_air_surge() {
        let mut g = Game::new_full(3, 30, 20, 77_303, 250, 0, false);
        g.game_speed = crate::setup::GameSpeed::Online;
        g.turn = 120;
        for pid in 0..3 {
            g.current = pid;
            let settler = g
                .player_unit_ids(pid)
                .into_iter()
                .find(|u| g.units[u].kind == "settler")
                .unwrap();
            g.apply(pid, &crate::game::Action::FoundCity { unit: settler })
                .unwrap();
        }
        g.current = 0;
        let cap0 = g.cities[&g.player_city_ids(0)[0]].pos;
        let second = g
            .map
            .tiles
            .iter()
            .find(|(pos, tile)| {
                !g.rules.is_water(tile)
                    && g.rules.is_passable(tile)
                    && g.wdist(**pos, cap0) >= 4
                    && tile.owner_city.is_none()
            })
            .map(|(pos, _)| *pos)
            .unwrap();
        g.found_city_for(0, second, None);
        g.record_contact(0, 1);
        g.at_war.insert((0, 1));
        for tech in ["industrialization", "steam_power", "flight"] {
            g.players[0].techs.insert(crate::name::Name::new(tech));
        }
        let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
        ai.enable_air_surge_2();
        assert!(
            !ai.air_surge_open(&g, 0),
            "Culture seat missing Radio/Computers on an unchosen war must not open an Advanced Flight beeline"
        );
    }

    #[test]
    fn large_no_barbarians_board_arms_lane_great_people_with_parity() {
        let g = Game::new_full(6, 74, 46, 811_003, 250, 0, false);
        assert!(g.barb_pid.is_none());
        let plan = expansion_plan();
        let ai = AdvancedAi::targeting(VictoryTarget::Science);
        assert!(!ai.lane_great_people);
        assert_eq!(
            ai.great_person_lane(&g, 0, &plan),
            GrandStrategy::Science,
            "large No-Barbarians planning seat auto-arms lane-great-people"
        );

        let mut frozen = ai.clone();
        frozen.set_rival_rules_frozen();
        assert_eq!(
            frozen.great_person_lane(&g, 0, &plan),
            GrandStrategy::Expansion,
            "frozen rival preserves explicit opt-in gating"
        );

        let mut with_barbs = g.clone();
        with_barbs.barb_pid = Some(6);
        assert_eq!(
            ai.great_person_lane(&with_barbs, 0, &plan),
            GrandStrategy::Expansion,
            "Barbarian-active board preserves explicit opt-in gating"
        );
    }

    #[test]
    fn live_culture_recovery_spends_surplus_faith_above_soldier_floor_and_restores_band_flags() {
        let mut g = Game::new_full(6, 74, 46, 811_201, 250, 0, false);
        assert!(g.barb_pid.is_none());
        let cid = g.found_city_for(0, (10, 10), None);
        g.current = 0;
        g.players[0].civics.insert(crate::name!("cold_war"));
        g.players[0].faith = 2_500.0;
        Arc::make_mut(&mut g.host_purchasable).insert(
            cid,
            BTreeMap::from([
                (
                    "unit:rock_band".to_string(),
                    crate::game::HostPurchaseEntry {
                        gold: None,
                        faith: Some(300.0),
                    },
                ),
                (
                    "unit:warrior".to_string(),
                    crate::game::HostPurchaseEntry {
                        gold: None,
                        faith: Some(400.0),
                    },
                ),
            ]),
        );

        let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
        ai.enable_live_bridge();
        let plan = StrategicPlan {
            strategy: GrandStrategy::Recovery,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        assert!(
            ai.culture_lane_spends(&g, 0, &plan),
            "live Culture seat in Recovery spends surplus Faith above soldier floor"
        );

        let mut frozen = ai.clone();
        frozen.set_rival_rules_frozen();
        assert!(
            !frozen.culture_lane_spends(&g, 0, &plan),
            "frozen rival preserves legacy Recovery Faith hold with military offer"
        );

        let mut band_ai = AdvancedAi::targeting(VictoryTarget::Culture);
        assert!(!band_ai.base.band_plays_its_stage);
        assert!(!band_ai.base.bands_draw_from_the_bar);
        assert!(!band_ai.base.band_plays_at_level_three);
        band_ai.take_turn_inner(&mut g, 0);
        assert!(!band_ai.base.band_plays_its_stage);
        assert!(!band_ai.base.bands_draw_from_the_bar);
        assert!(!band_ai.base.band_plays_at_level_three);
    }
}
