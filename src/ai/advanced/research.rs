//! The research turn: which technology and civic `AdvancedAi` studies next.
//!
//! `advanced_research` picks the tech and civic each turn; `tech_value` and
//! `civic_value` price the candidates, and the helpers here supply the
//! targets it routes toward — the government ladder, unreachable science and
//! housing buildings, unconnected luxuries, boosted bargains, wartime
//! modernization and the barbarian emergency.
//!
//! Moved verbatim out of the one `impl AdvancedAi` block in `advanced.rs`
//! (2026-11-04). Methods the rest of the controller calls are `pub(super)`;
//! the code is otherwise unchanged.

use super::*;

/// How near one of our cities an enemy warship stands to be the war there: a
/// Frigate's turn of sailing and its shot.
const WARSHIP_OFF_A_CITY_TILES: i32 = 5;

#[derive(Clone)]
struct TechChildUnlockSummary {
    base_unlocks: usize,
    unique_unit_owners: Box<[Box<str>]>,
}

struct ResearchTechLookahead {
    /// Indexed by `tech.id() as usize` -> direct child unlock summaries in
    /// `rules.techs` iteration order so `f64` accumulation is bit-identical.
    children_by_tech: Vec<Vec<TechChildUnlockSummary>>,
}

impl ResearchTechLookahead {
    fn build(rules: &crate::rules::Rules) -> Self {
        let mut max_id = 0usize;
        for &tech in rules.techs.keys() {
            max_id = max_id.max(tech.id() as usize + 1);
        }
        let mut child_base = vec![0usize; max_id];
        let mut child_uniques: Vec<Vec<Box<str>>> = vec![Vec::new(); max_id];
        for u in rules.units.values() {
            if let Some(t) = u.tech {
                let id = t.id() as usize;
                if id < max_id {
                    if let Some(owner) = u.unique_to.as_deref() {
                        child_uniques[id].push(owner.into());
                    } else {
                        child_base[id] += 1;
                    }
                }
            }
        }
        for b in rules.buildings.values() {
            if let Some(t) = b.tech {
                let id = t.id() as usize;
                if id < max_id {
                    child_base[id] += 1;
                }
            }
        }
        for d in rules.districts.values() {
            if let Some(t) = d.tech {
                let id = t.id() as usize;
                if id < max_id {
                    child_base[id] += 1;
                }
            }
        }
        for p in rules.projects.values() {
            if let Some(t) = p.tech {
                let id = t.id() as usize;
                if id < max_id {
                    child_base[id] += 1;
                }
            }
        }
        let mut children_by_tech: Vec<Vec<TechChildUnlockSummary>> =
            (0..max_id).map(|_| Vec::new()).collect();
        for (&future, child) in &rules.techs {
            let fid = future.id() as usize;
            let base_unlocks = child_base[fid];
            let unique_unit_owners: Box<[Box<str>]> = child_uniques[fid].clone().into_boxed_slice();
            for &req in &child.requires {
                let rid = req.id() as usize;
                if rid < max_id {
                    children_by_tech[rid].push(TechChildUnlockSummary {
                        base_unlocks,
                        unique_unit_owners: unique_unit_owners.clone(),
                    });
                }
            }
        }
        Self { children_by_tech }
    }
}

mod civic;
mod culture_education;
mod domination_education;
mod duel_ground_recovery;
mod duel_land_tech;
mod duel_ranged_defense;
mod frontier_archers;
mod host_offer;
mod native_three_seat_defender;
mod technology;
mod walls_interrupt;

/// Which of two candidates is worth less; of equals, the later name.
fn by_worth((a, x): &(Name, f64), (b, y): &(Name, f64)) -> std::cmp::Ordering {
    x.partial_cmp(y).unwrap().then_with(|| b.cmp(a))
}

/// The candidate worth most to the plan.
fn most_valuable(values: &[(Name, f64)]) -> Option<Name> {
    let best = values.iter().copied().max_by(by_worth)?;
    Some(best.0)
}

/// Why `pick` was taken for its own worth, for the journal.
fn worth_reason(values: &[(Name, f64)], pick: Name, strategy: GrandStrategy) -> String {
    let (own, others): (Vec<_>, Vec<_>) =
        values.iter().copied().partition(|(name, _)| *name == pick);
    let worth = own.first().map_or(0.0, |(_, worth)| *worth);
    let runner_up = match others.into_iter().max_by(by_worth) {
        Some((other, worth)) => format!("ahead of {} at {worth:.0}", plain(&other)),
        None => "with nothing else on offer".to_string(),
    };
    format!(
        "worth {worth:.0} to the {} plan, {runner_up}",
        strategy.as_str()
    )
}

impl AdvancedAi {
    /// The technology behind the best Campus building this empire is already
    /// equipped to use and cannot research its way to on merit.
    ///
    /// ## Why a goal is needed and a weight is not enough
    ///
    /// `advanced_research`'s ordinary path is an argmax of `tech_value` over
    /// `available_techs` — **the nodes whose prerequisites are already met.** A
    /// node one step further out is not scored low, it is *not present*. So a
    /// valuable technology sitting behind a worthless one is unreachable no
    /// matter what it is worth.
    ///
    /// That is exactly what the live games do, and #958 is the control that
    /// proves it. Run `civvis-20260803T082856Z` finished turn 251 with **seven
    /// cities, six Campuses, six Universities and zero Research Labs**:
    ///
    /// | tech | held | unlocks |
    /// |---|---|---|
    /// | `scientific_theory` | yes | — |
    /// | **`sanitation`** | **no** | Sewer, Medic — nothing this planner wants |
    /// | **`chemistry`** | **no, and never *available*** | **`research_lab`** |
    /// | `replaceable_parts` | yes | — |
    ///
    /// The empire took Replaceable Parts — one of Chemistry's two prerequisites
    /// — and went on to Composites, Plastics and Combined Arms, while Chemistry
    /// stayed out of reach behind a Sewer. #958 raised what a Research Lab is
    /// worth to `tech_value` by 2.1-2.5x and changed nothing, because the node
    /// was never in the list being scored.
    ///
    /// ## What this returns
    ///
    /// The most valuable science building whose **district and prerequisite
    /// building the empire already owns** and whose technology it does not.
    /// Owning the Campus and the University is the whole qualification: it means
    /// the empire has already paid for everything except the node, so the node
    /// is worth a detour. An empire with no Campus is not sent shopping for
    /// Chemistry.
    ///
    /// Data-driven rather than naming Chemistry, so the same rule reaches
    /// Education for a Library-only empire and keeps working if the ruleset
    /// moves a building to a different node.
    pub(super) fn unreachable_science_building_tech(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<&'static str> {
        if !self.research_economy {
            return None;
        }
        let campus = crate::name!("campus");
        let equipped: Vec<&crate::game::City> = g
            .cities
            .values()
            .filter(|city| city.owner == pid)
            .filter(|city| {
                city.districts
                    .keys()
                    .any(|district| g.district_family(*district) == campus)
            })
            .collect();
        if equipped.is_empty() {
            return None;
        }
        let mut best: Option<(f64, Name)> = None;
        for spec in g.rules.buildings.values() {
            if spec.yields.science <= 0.0 {
                continue;
            }
            if spec.district.map(|d| g.district_family(d)) != Some(campus) {
                continue;
            }
            let Some(tech) = spec.tech else {
                continue;
            };
            if g.players[pid].techs.contains(&tech) {
                continue;
            }
            // Every prerequisite building must already stand somewhere the
            // district does, or this is a goal the empire cannot cash in.
            let ready = equipped.iter().any(|city| {
                spec.requires
                    .iter()
                    .all(|needed| city.buildings.iter().any(|built| built == needed))
            });
            if !ready {
                continue;
            }
            if best.is_none_or(|(science, _)| spec.yields.science > science) {
                best = Some((spec.yields.science, tech));
            }
        }
        best.map(|(_, tech)| tech.as_str())
    }

    /// A quality gap alone does not make a barbarian tech an emergency for a
    /// Science seat.  The production governor already raises a defender for a
    /// nearby ring; research should interrupt the victory chain only when the
    /// simulator says a visible barbarian can actually strike one of our City
    /// Centers on its next fresh turn.  This keeps the frozen controller's
    /// historical behavior intact while making the live gate use the same
    /// movement- and terrain-accurate envelope as the defensive alarm.
    fn barbarian_research_is_urgent(&self, g: &Game, pid: usize) -> bool {
        if !self.battlefront_observation {
            return true;
        }
        if self.barbarian_research_prices_the_field {
            return Self::barbarian_field_attack_is_imminent(g, pid);
        }
        let visible = g.player_vision_frame(pid);
        g.player_city_ids(pid)
            .into_iter()
            .any(|cid| Self::imminent_city_attack(g, pid, cid, &visible))
    }

    /// An active major war must be able to retire its standing land army.
    /// Score bonuses cannot reach a missing prerequisite when a victory lane
    /// owns the research slot. Route one immediate successor explicitly; once
    /// its technology is known, let production/resources/Gold catch up before
    /// requesting another generation. Do not require stockpiled resources here:
    /// the missing prerequisite may be the technology that reveals them.
    pub(super) fn wartime_modernization_tech(&self, g: &Game, pid: usize) -> Option<Name> {
        if !self.victory_planning || !g.at_war_with_a_major(pid) {
            return None;
        }
        self.standing_army_upgrade_tech(g, pid)
    }

    /// The one technology that upgrades the most of the standing land army's
    /// strength, counted over classes with at least two soldiers whose
    /// successor we cannot yet train. The wartime modernization's pick; also
    /// `outgunned-peace-learns-the-upgrade`'s at peace.
    pub(super) fn standing_army_upgrade_tech(&self, g: &Game, pid: usize) -> Option<Name> {
        let mut goals: BTreeMap<Name, (usize, f64)> = BTreeMap::new();
        for unit in g.units.values().filter(|unit| unit.owner == pid) {
            let held = &g.rules.units[unit.kind];
            if held.class != "military" || matches!(held.domain.as_deref(), Some("sea" | "air")) {
                continue;
            }
            let Some(successor) = held.upgrade_to else {
                continue;
            };
            let successor = &g.rules.units[g.player_unit_replacement(pid, successor)];
            let Some(tech) = successor.tech else { continue };
            if !successor.buildable || g.players[pid].techs.contains(&tech) {
                continue;
            }
            let gain = successor.strength.max(successor.ranged_attack_strength())
                - held.strength.max(held.ranged_attack_strength());
            if gain > 0.0 {
                let entry = goals.entry(tech).or_default();
                entry.0 += 1;
                entry.1 += gain;
            }
        }
        goals
            .into_iter()
            // One obsolete scout must not displace the empire's victory lane.
            .filter(|(_, (count, _))| *count >= 2)
            .max_by(|(a, (_, av)), (b, (_, bv))| av.total_cmp(bv).then_with(|| b.cmp(a)))
            .map(|(tech, _)| tech)
    }

    /// Count the standing units which upgrade to this civilization's Crossbowman.
    fn archers_for_crossbows(g: &Game, pid: usize) -> usize {
        let crossbowman = g.player_unit_replacement(pid, crate::name!("crossbowman"));
        g.units
            .values()
            .filter(|unit| {
                unit.owner == pid
                    && g.rules.units.get(unit.kind).is_some_and(|spec| {
                        spec.upgrade_to.map(|up| g.player_unit_replacement(pid, up))
                            == Some(crossbowman)
                    })
            })
            .count()
    }

    /// Under an active `>=2x` major war or border invasion, hold an already-
    /// started `machinery` (`wheel` -> `engineering` -> `machinery`) or
    /// `apprenticeship` upgrade chain instead of abandoning it for peacetime
    /// techs (`sailing`, `irrigation`, `currency`, `mathematics`) or a
    /// lower-value anti-cavalry detour (`military_tactics`).
    pub(super) fn wartime_arms_continuity_goal(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<Name> {
        if !self.plays_planning_rules() {
            return None;
        }
        let ours = g.military_power(pid).max(1.0);
        let at_war_majors: Vec<usize> = g
            .players
            .iter()
            .filter(|other| {
                other.id != pid && other.alive && other.is_major() && g.is_at_war(pid, other.id)
            })
            .map(|other| other.id)
            .collect();
        if at_war_majors.is_empty() {
            return None;
        }
        let severe_war = at_war_majors
            .iter()
            .any(|&other| g.military_power(other) >= 2.0 * ours);
        let border_invasion = severe_war || plan.threatened_city.is_some() || {
            let cities: Vec<Pos> = g
                .player_city_ids(pid)
                .into_iter()
                .map(|cid| g.cities[&cid].pos)
                .collect();
            if cities.is_empty() {
                false
            } else {
                let vision = g.player_vision_frame(pid);
                g.units.values().any(|unit| {
                    at_war_majors.contains(&unit.owner)
                        && !g.is_embarked(unit)
                        && g.sees(&vision, unit.pos)
                        && g.unit_visible_to(unit.id, pid)
                        && g.rules.units.get(unit.kind).is_some_and(|spec| {
                            spec.class == "military"
                                && spec.promotion_class != "recon"
                                && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                        })
                        && cities
                            .iter()
                            .any(|&pos| g.wdist_capped(pos, unit.pos, 6) <= 6)
                })
            }
        };
        if !border_invasion {
            return None;
        }
        let player = &g.players[pid];
        let techs = &player.techs;
        let has_progress = |tech: Name| {
            player.research.as_deref() == Some(tech.as_str())
                || g.host_remaining_research_cost(pid, tech)
                    .is_some_and(|rem| {
                        let base = g.tech_cost(tech.as_str());
                        let expected = if player.boosted_techs.contains(&tech) {
                            base * (1.0 - Self::boost_frac(g, &tech, true))
                        } else {
                            base
                        };
                        rem + 1.0 < expected
                    })
        };
        let machinery = crate::name!("machinery");
        let wheel = crate::name!("wheel");
        let engineering = crate::name!("engineering");
        let iron_working = crate::name!("iron_working");
        let archery = crate::name!("archery");
        let bronze_working = crate::name!("bronze_working");
        let archer_line_count = Self::archers_for_crossbows(g, pid);
        let machinery_started = !techs.contains(&machinery)
            && (techs.contains(&engineering)
                || has_progress(machinery)
                || has_progress(engineering)
                || has_progress(wheel)
                || (techs.contains(&wheel)
                    && (techs.contains(&archery)
                        || techs.contains(&iron_working)
                        || techs.contains(&bronze_working)))
                || (techs.contains(&iron_working)
                    && techs.contains(&archery)
                    && archer_line_count >= 1));

        let apprenticeship = crate::name!("apprenticeship");
        let currency = crate::name!("currency");
        let horseback_riding = crate::name!("horseback_riding");
        let man_at_arms = g.player_unit_replacement(pid, crate::name!("man_at_arms"));
        let melee_upgrade_ready = g.strategic_stockpile(pid, crate::name!("iron")) > 0.0
            && g.units.values().any(|unit| {
                unit.owner == pid
                    && g.rules.units.get(unit.kind).is_some_and(|spec| {
                        spec.upgrade_to.map(|up| g.player_unit_replacement(pid, up))
                            == Some(man_at_arms)
                    })
            });
        // Never let Apprenticeship hijack an active or pending Machinery
        // (Crossbowman +40 city ranged strike) upgrade path; hold
        // Apprenticeship only when it already has invested progress or when
        // its prerequisites are complete and a standing Swordsman-line unit
        // with Iron can immediately benefit from the Men-at-Arms unlock.
        let apprenticeship_started = !techs.contains(&apprenticeship)
            && !machinery_started
            && (has_progress(apprenticeship)
                || (techs.contains(&iron_working)
                    && techs.contains(&currency)
                    && techs.contains(&horseback_riding)
                    && melee_upgrade_ready));

        if machinery_started {
            Some(machinery)
        } else if apprenticeship_started {
            Some(apprenticeship)
        } else {
            None
        }
    }

    /// Fill the research and civic slots. A technology under way gives way to
    /// an urgent interrupt or, with `research-parks-at-boost-line`, parks at
    /// its boost line when its Eureka is visibly imminent; civics park the
    /// same way under that gene.
    pub(super) fn advanced_research(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        let had_tech = g.players[pid].research.is_some();
        let tech_pick = if let Some(tech) = self.technology_to_research(g, pid, plan) {
            if had_tech {
                Some(tech)
            } else {
                Some(
                    self.parked_research_alternative(g, pid, plan, tech, true)
                        .unwrap_or(tech),
                )
            }
        } else if let Some(current) = g.players[pid].research.as_deref().map(Name::new) {
            self.parked_research_alternative(g, pid, plan, current, true)
        } else {
            None
        };
        if let Some(tech) = tech_pick {
            let _ = g.apply(pid, &Action::Research { tech });
        }
        let civic_pick = if g.players[pid].civic.is_none() {
            self.civic_to_adopt(g, pid, plan).map(|civic| {
                self.parked_research_alternative(g, pid, plan, civic, false)
                    .unwrap_or(civic)
            })
        } else if let Some(current) = g.players[pid].civic.as_deref().map(Name::new) {
            self.parked_research_alternative(g, pid, plan, current, false)
        } else {
            None
        };
        if let Some(civic) = civic_pick {
            let _ = g.apply(pid, &Action::Civic { civic });
        }
    }

    /// The one of `steps`, all on the way to a goal, to take first.
    fn next_step(
        &self,
        g: &Game,
        pid: usize,
        strategy: GrandStrategy,
        steps: Vec<Name>,
        techs: bool,
    ) -> Option<Name> {
        if self.beeline_orders_by_value {
            return self.beeline_step(g, pid, strategy, &steps, techs);
        }
        // The cheapest step by what it will actually cost: the printed price
        // with `chase-every-boost` off, the price less the boost in hand with
        // it on. See `advanced/chase_every_boost.rs`.
        let cost = |step: &Name| self.beeline_step_cost(g, step.as_str(), techs);
        steps
            .into_iter()
            .min_by(|a, b| cost(a).partial_cmp(&cost(b)).unwrap().then(a.cmp(b)))
    }

    /// Which step `next_step` takes, for the journal.
    fn beeline_order(&self) -> &'static str {
        if self.beeline_orders_by_value {
            "most valuable"
        } else {
            "cheapest"
        }
    }

    /// Why a step toward a lane's own goal was taken.
    fn beeline_reason(&self, goal: &str, objective: GrandStrategy) -> String {
        format!(
            "the {} step toward {}, which {} needs",
            self.beeline_order(),
            plain(goal),
            objective.as_str()
        )
    }

    pub(super) fn tech_leads_to(&self, g: &Game, candidate: &str, target: &str) -> bool {
        candidate == target
            || g.rules
                .tech_ancestors
                .get(target)
                .is_some_and(|ancestors| ancestors.contains(candidate))
    }

    pub(super) fn civic_leads_to(&self, g: &Game, candidate: &str, target: &str) -> bool {
        candidate == target
            || g.rules
                .civic_ancestors
                .get(target)
                .is_some_and(|ancestors| ancestors.contains(candidate))
    }

    /// The civic that unlocks the tier-2 government this lane would adopt, or
    /// `None` when the ladder has nothing to climb. See `government_ladder_rung`.
    ///
    /// The pairs mirror `strategic_government`'s own priority lists, so the
    /// civic chased is the government that will actually be adopted when it
    /// lands rather than a second opinion that disagrees with the adopter.
    ///
    /// Three guards keep it a rung and not a beeline: rung one has to be owned
    /// first (every tier-2 chain runs through Political Philosophy anyway);
    /// once ANY tier-2 gate is owned the empire has left the four-slot
    /// governments, and a lateral move between two six-slot ones does not
    /// justify a second 340-to-440-cost detour; and the climb stops after the
    /// halfway turn, because the reason the shipped horizon exists at all is
    /// that a policy slot bought at turn 200 has almost nothing left to pay
    /// back.
    pub(super) fn government_ladder_goal(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
    ) -> Option<&'static str> {
        if !self.government_ladder_2 && !self.government_ladder_3 {
            return None;
        }
        if !g.players[pid]
            .civics
            .contains(&crate::name!("political_philosophy"))
        {
            return None;
        }
        // Trial only (`TRIAL_PRICE` 23 and 24): a Culture seat on a six-slot government
        // climbs sideways to Theocracy (Reformed Church) or to the Merchant Republic
        // (Exploration) instead of sitting in Monarchy until Ideology.
        if objective == GrandStrategy::Culture {
            let sideways = if g.trial_pays(pid, 23) {
                Some(("theocracy", "reformed_church"))
            } else if g.trial_pays(pid, 24) {
                Some(("merchant_republic", "exploration"))
            } else {
                None
            };
            if let Some((government, civic)) = sideways {
                let player = &g.players[pid];
                let ours = player.government.as_deref();
                if matches!(ours, Some("monarchy" | "theocracy" | "merchant_republic"))
                    && ours != Some(government)
                    && !player.civics.contains(&Name::new(civic))
                {
                    return Some(civic);
                }
            }
        }
        if self.government_ladder_3 {
            return self.government_ladder_route(g, pid, objective);
        }
        self.government_ladder_rung(g, pid, objective)
    }

    /// `government-ladder-2`: the same climb, but it does not stop at tier two
    /// and it does not stop climbing while the empire is behind the field on
    /// policy slots.
    ///
    /// Version one asks a fixed question — "do I own Exploration, Divine Right
    /// or Reformed Church?" — and retires the moment any one of them lands.
    /// That is a rung, not a ladder: an empire that owns Exploration and plays
    /// a six-slot Merchant Republic against a field on ten never climbs again.
    /// The live King seat never even reached rung one, so the retirement clause
    /// was never the binding constraint; what the run showed is that the
    /// binding constraint is the WINDOW. Half the clock is turn 125, and the
    /// civics that actually gate the large governments sit past it.
    ///
    /// So version two asks the question capacity actually poses: is there a
    /// government whose gate civic I do not own that would carry more policy
    /// slots than the one I am playing, and is the cheapest step toward it
    /// still worth taking? It ranks by the gate civic's own cost, which rises
    /// with era, so the answer early is a tier-2 government and the answer
    /// late is the tier-4 one — the same order version one hard-coded, without
    /// the ceiling.
    ///
    /// The window still exists, because a policy slot bought at turn 240 pays
    /// nothing back. It is simply longer while the empire is measurably behind
    /// on slots: [`GOVERNMENT_LADDER_WINDOW`] normally, and
    /// [`GOVERNMENT_LADDER_BEHIND_WINDOW`] while some living major plays a
    /// government with more capacity than ours.
    /// Count owned cities with an active Campus that either clear
    /// Rationalism's `>= 4` raw Science adjacency bar or have reached
    /// Population 13+ (on track for the Pop-15 Rationalism tier).
    pub(super) fn science_enlightenment_qualifying_campuses(g: &Game, pid: usize) -> usize {
        g.cities
            .values()
            .filter(|city| city.owner == pid)
            .filter(|city| {
                let Some((&campus, &pos)) = city
                    .districts
                    .iter()
                    .find(|(d, _)| g.district_family(**d) == "campus")
                else {
                    return false;
                };
                if g.map.get(pos).is_none_or(|tile| tile.pillaged) {
                    return false;
                }
                if city.pop >= 13 {
                    return true;
                }
                let raw_sci: f64 = g
                    .district_adjacency_sources(campus, pos)
                    .into_iter()
                    .filter(|src| src.source != "adjacency_bonus")
                    .map(|src| src.yields.science)
                    .sum();
                raw_sci >= g.rules.abilities.requires_campus_has_high_adjacency
            })
            .count()
    }

    /// Route optional `the_enlightenment` on peaceful Science seats past early
    /// survival once `>= 3` Campus cities qualify (`adj >= 4` or `pop >= 13`),
    /// unlocking Rationalism (+30-60 Science/t), Liberalism (+1 Amenity in
    /// 2+ specialty district cities), and Scientific Theory's Eureka. Never
    /// delays Political Philosophy, a tier-2 government, Recovery defense, or
    /// an immediately available Ideology / Class Struggle.
    pub(super) fn science_enlightenment_civic_goal(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
        plan: &StrategicPlan,
        available: &[Name],
    ) -> Option<&'static str> {
        let science_seat = objective == GrandStrategy::Science
            || (self.victory_target == Some(VictoryTarget::Science) && !self.lane_lost);
        let player = &g.players[pid];
        let active_major_war = g.at_war_with_a_major(pid);
        if !science_seat
            || self.base.minor
            || self.base.barb
            || active_major_war
            || plan.strategy == GrandStrategy::Recovery
            || plan.threatened_city.is_some()
            || player.civics.contains(&crate::name!("the_enlightenment"))
            || !g.rules.civics.contains_key("the_enlightenment")
            || !player
                .civics
                .contains(&crate::name!("political_philosophy"))
        {
            return None;
        }
        let slots = g.gov_slots(pid);
        let capacity = slots.military + slots.economic + slots.diplomatic + slots.wildcard;
        if capacity < 6 {
            return None;
        }
        // Do not delay an immediately researchable Ideology or Class Struggle.
        if available.contains(&crate::name!("ideology"))
            || (capacity < 8 && available.contains(&crate::name!("class_struggle")))
        {
            return None;
        }
        (Self::science_enlightenment_qualifying_campuses(g, pid) >= 3)
            .then_some("the_enlightenment")
    }

    /// Route `cold_war` -> `space_race` ahead of tier-4 government filler
    /// (`professional_sports`, `rapid_deployment`) on a Science seat once
    /// Communism (`class_struggle`, or an 8-slot government) is owned and
    /// either a Spaceport is built/queued or a rival Culture threat is rising
    /// in the Modern+ era. `space_race` is already a prerequisite of
    /// `synthetic_technocracy`, so taking it first never delays tier-4 while
    /// unlocking `integrated_space_cell` (+15% Space Project Production) and
    /// `music_censorship` (blocks foreign Rock Bands) 10-16 turns earlier.
    /// Waiting to adopt `space_race` itself until the Spaceport stands (unless
    /// a rival Culture threat demands `music_censorship` now) preserves the
    /// 40% Spaceport Inspiration (~966 Culture saved).
    pub(super) fn science_space_race_civic_goal(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
        plan: &StrategicPlan,
    ) -> Option<&'static str> {
        if !self.plays_planning_rules() {
            return None;
        }
        let science_seat = objective == GrandStrategy::Science
            || (self.victory_target == Some(VictoryTarget::Science) && !self.lane_lost);
        let player = &g.players[pid];
        if !science_seat
            || self.base.minor
            || self.base.barb
            || plan.strategy == GrandStrategy::Recovery
            || plan.threatened_city.is_some()
            || player.civics.contains(&crate::name!("space_race"))
            || !g.rules.civics.contains_key("space_race")
        {
            return None;
        }
        let slots = g.gov_slots(pid);
        let has_tier3 = player.civics.contains(&crate::name!("class_struggle"))
            || slots.military + slots.economic + slots.diplomatic + slots.wildcard >= 8;
        if !has_tier3 {
            return None;
        }
        let mut has_standing_spaceport = false;
        let mut has_queued_spaceport = false;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if g.city_has_district_family(city, crate::name!("spaceport")) {
                has_standing_spaceport = true;
                break;
            }
            if Self::city_has_spaceport_foundation(g, cid)
                || city.queue.iter().any(|item| {
                    matches!(item, Item::District { district, .. }
                        if g.district_family(*district) == "spaceport")
                })
            {
                has_queued_spaceport = true;
            }
        }
        let culture_threat = g.victory_conditions.culture
            && g.world_era >= 5
            && !self.culture_trade_threats(g, pid).is_empty();
        if !player.civics.contains(&crate::name!("cold_war")) {
            (has_standing_spaceport || has_queued_spaceport || culture_threat).then_some("cold_war")
        } else {
            (has_standing_spaceport || culture_threat).then_some("space_race")
        }
    }

    pub(super) fn government_ladder_rung(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
    ) -> Option<&'static str> {
        let capacity = |name: &str| {
            g.rules.governments.get(name).map_or(0, |spec| {
                spec.slots.military
                    + spec.slots.economic
                    + spec.slots.diplomatic
                    + spec.slots.wildcard
            })
        };
        let ours = g.players[pid].government.as_deref().map_or(0, capacity);
        let behind = g
            .players
            .iter()
            .filter(|rival| rival.id != pid && rival.alive && rival.is_major())
            .any(|rival| rival.government.as_deref().map_or(0, capacity) > ours);
        let science_tier3 = (6..8).contains(&ours)
            && (objective == GrandStrategy::Science
                || self.victory_target == Some(VictoryTarget::Science));
        let window = if behind || science_tier3 {
            GOVERNMENT_LADDER_BEHIND_WINDOW
        } else {
            GOVERNMENT_LADDER_WINDOW
        };
        if g.turn as f64 > g.max_turns.max(1) as f64 * window {
            return None;
        }
        // `science-ladder-takes-the-merchant-republic`: a Science aim on a
        // six-slot government its list ranks below the Merchant Republic
        // climbs sideways first. See
        // `advanced/science_ladder_takes_the_merchant_republic.rs`.
        if let Some(civic) = self.science_merchant_republic_rung(g, pid, objective) {
            return Some(civic);
        }
        let ladder_objective = if science_tier3 {
            GrandStrategy::Science
        } else {
            objective
        };
        let priorities = Self::government_priorities(ladder_objective, false);
        let culture_match = self.culture_government_match(g, pid, ladder_objective);
        g.rules
            .governments
            .iter()
            .filter(|(name, _)| {
                priorities.contains(&name.as_str())
                    || culture_match.as_deref() == Some(name.as_str())
            })
            .filter(|(name, _)| capacity(name.as_str()) > ours)
            .filter_map(|(_, spec)| spec.civic.as_ref())
            .filter(|civic| !g.players[pid].civics.contains(*civic))
            .filter(|civic| g.rules.civics.get(civic.as_str()).is_some())
            // Cheapest gate first: civic cost rises with era, so this walks the
            // ladder a rung at a time instead of beelining the last government
            // in the game from the Classical era.
            .min_by(|a, b| {
                g.rules.civics[a.as_str()]
                    .cost
                    .partial_cmp(&g.rules.civics[b.as_str()].cost)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.as_str().cmp(b.as_str()))
            })
            .map(|civic| civic.as_str())
    }

    /// Whether this seat can still found a religion: none of its own yet, a
    /// Prophet already claimed or a slot still open once the Prophets other
    /// majors hold are counted, and the first half of the clock. See
    /// `enter_the_prophet_race_2`.
    /// `connect-the-luxury`: the cheapest technology that would let some
    /// improvement take an owned, unimproved luxury no unlocked improvement
    /// can — Irrigation for a Plantation luxury, Sailing for a sea one.
    /// `None` with the gene off, or when every owned luxury is connectable
    /// already. The builder side already prices a luxury connection; this is
    /// the research side it was waiting on.
    pub(super) fn unconnected_luxury_tech(&self, g: &Game, pid: usize) -> Option<&'static str> {
        if self.connect_the_luxury_2 {
            return self.useful_luxury_tech(g, pid);
        }
        if !self.connect_the_luxury {
            return None;
        }
        let player = &g.players[pid];
        let unlocked = |tech: &Option<Name>, civic: &Option<Name>| {
            tech.as_ref().is_none_or(|tech| player.techs.contains(tech))
                && civic
                    .as_ref()
                    .is_none_or(|civic| player.civics.contains(civic))
        };
        let mut best: Option<(f64, Name)> = None;
        for tile in g.map.tiles.values() {
            let owned = tile
                .owner_city
                .and_then(|city| g.cities.get(&city))
                .is_some_and(|city| city.owner == pid);
            if !owned || tile.improvement.is_some() {
                continue;
            }
            let Some(resource) = tile.resource else {
                continue;
            };
            if !g
                .rules
                .resources
                .get(&resource)
                .is_some_and(|spec| spec.class == "luxury")
            {
                continue;
            }
            let takers: Vec<_> = g
                .rules
                .improvements
                .values()
                .filter(|spec| spec.resources.contains(&resource))
                .collect();
            if takers.iter().any(|spec| unlocked(&spec.tech, &spec.civic)) {
                continue;
            }
            for spec in takers {
                let Some(tech) = spec.tech else {
                    continue;
                };
                if player.techs.contains(&tech)
                    || spec
                        .civic
                        .as_ref()
                        .is_some_and(|civic| !player.civics.contains(civic))
                {
                    continue;
                }
                let cost = g
                    .rules
                    .techs
                    .get(&tech)
                    .map_or(f64::INFINITY, |spec| spec.cost);
                if best.is_none_or(|(best_cost, _)| cost < best_cost) {
                    best = Some((cost, tech));
                }
            }
        }
        best.map(|(_, tech)| tech.as_str())
    }

    /// `boosted-bargain-first-2`: the best already-boosted available node
    /// that finishes within one turn and retains at least
    /// `BOOSTED_BARGAIN_V2_VALUE_FLOOR` of the ordinary fallback winner's
    /// strategic value. `advanced_research` asks only when no forced lane goal
    /// produced a pick, so this can break a close fallback decision but cannot
    /// interrupt a victory, war, defence, religion, luxury, or infrastructure
    /// beeline.
    pub(super) fn boosted_bargain_tech_2(
        &self,
        g: &Game,
        pid: usize,
        strategy: GrandStrategy,
        available: &[Name],
        ordinary: &Name,
    ) -> Option<Name> {
        // One memo for the whole sweep; see `Game::query_memo`.
        let _memo = g.query_memo();
        if !self.boosted_bargain_first_2 {
            return None;
        }
        let player = &g.players[pid];
        let science = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.city_yields(cid).science)
            .sum::<f64>()
            .max(1.0);
        let value_floor =
            self.tech_value(g, pid, ordinary, strategy) * BOOSTED_BARGAIN_V2_VALUE_FLOOR;
        available
            .iter()
            .cloned()
            .filter(|tech| player.boosted_techs.contains(tech))
            .filter_map(|tech| {
                let remaining =
                    g.tech_cost(tech.as_str()) * (1.0 - Self::boost_frac(g, &tech, true));
                (remaining <= science * BOOSTED_BARGAIN_V2_TURNS
                    && self.tech_value(g, pid, &tech, strategy) + f64::EPSILON >= value_floor)
                    .then(|| (self.tech_value(g, pid, &tech, strategy), remaining, tech))
            })
            .max_by(|left, right| {
                left.0
                    .total_cmp(&right.0)
                    .then_with(|| right.1.total_cmp(&left.1))
                    .then_with(|| right.2.cmp(&left.2))
            })
            .map(|(_, _, tech)| tech)
    }

    /// `beeline-orders-by-value`: the step a forced goal takes next among
    /// `steps`, its remaining prerequisites the era window offers. Every one
    /// of them is researched before the goal whatever the order, so the goal
    /// lands on the same turn either way; the order only decides which unlock
    /// arrives first. The stock picker takes the cheapest printed price with
    /// ties broken by name, which put Sailing ahead of Writing (both 50) and
    /// Military Tactics ahead of Education on a Science seat; this takes the
    /// best `tech_value` / `civic_value` — the same score the unforced argmax
    /// ranks by, boost in hand included — with ties to the earlier name.
    pub(super) fn beeline_step(
        &self,
        g: &Game,
        pid: usize,
        strategy: GrandStrategy,
        steps: &[Name],
        techs: bool,
    ) -> Option<Name> {
        let value = |node: &Name| {
            if techs {
                self.tech_value(g, pid, node.as_str(), strategy)
            } else {
                self.civic_value(g, pid, node.as_str(), strategy)
            }
        };
        steps
            .iter()
            .map(|node| (value(node), *node))
            .max_by(|a, b| a.0.total_cmp(&b.0).then_with(|| b.1.cmp(&a.1)))
            .map(|(_, node)| node)
    }

    /// Whether a warship at war with us is in sight within
    /// [`WARSHIP_OFF_A_CITY_TILES`] of one of our cities: a war being lost at
    /// sea is answered with ships.
    pub(super) fn enemy_warships_off_our_cities(&self, g: &Game, pid: usize) -> bool {
        g.units.values().any(|unit| {
            let spec = &g.rules.units[unit.kind];
            unit.owner != pid
                && unit.hp > 0
                && spec.class == "military"
                && spec.domain.as_deref() == Some("sea")
                && g.is_at_war(pid, unit.owner)
                && g.cities.values().any(|city| {
                    city.owner == pid && g.wdist(city.pos, unit.pos) <= WARSHIP_OFF_A_CITY_TILES
                })
                && self.battlefront_unit_visible(g, pid, unit.id)
        })
    }

    pub(super) fn tech_value(
        &self,
        g: &Game,
        pid: usize,
        tech: &str,
        strategy: GrandStrategy,
    ) -> f64 {
        let spec = &g.rules.techs[tech];
        // The whole opinion about boosts: the credit for one in hand, the wait
        // for one nearly earned, and the credit for the boosts this node makes
        // chaseable. With the three boost genes off this is the flat 28 for a
        // boost in hand and nothing otherwise, exactly as before. See
        // `advanced/boost_research.rs`.
        let mut value = self.boost_research_value(g, pid, tech, true);
        let wartime_recovery = self.plays_planning_rules()
            && strategy == GrandStrategy::Recovery
            && g.players[pid].met.iter().any(|&other| {
                g.players
                    .get(other)
                    .is_some_and(|rival| rival.alive && rival.is_major() && g.is_at_war(pid, other))
            });
        for (name, unit) in &g.rules.units {
            if unit.tech.as_deref() == Some(tech)
                && unit
                    .unique_to
                    .as_ref()
                    .is_none_or(|c| c == &g.players[pid].civ)
            {
                let power = unit.strength.max(unit.ranged_attack_strength());
                let wartime_defender = wartime_recovery
                    && !unit.siege
                    && unit.promotion_class != "recon"
                    && !matches!(unit.domain.as_deref(), Some("sea" | "air"));
                value += if strategy == GrandStrategy::Conquest {
                    power * 3.2
                } else if wartime_defender {
                    power * 2.6
                } else {
                    power * 1.1
                };
                // `unique-unit-preference`: the credit reads the rules' own
                // `unique_to`, which every unique unit carries. The civs.json
                // `unique_unit` field names one for 14 of 105 civilizations
                // (Gran Colombia's Llanero is not among them), so the credit
                // never reached most of the roster.
                let ours = if self.base.unique_unit_preference {
                    unit.unique_to.as_deref() == Some(g.players[pid].civ.as_str())
                } else {
                    let civ = g.rules.civs.get(&g.players[pid].civ);
                    civ.and_then(|civ| civ.unique_unit.as_deref()) == Some(name)
                };
                if ours {
                    value += 55.0;
                }
            }
        }
        // A node that unlocks the successor of units already on the map buys
        // an upgrade for every one of them, not merely the option to train
        // something new. Counted over a whole game, the commonest reason an
        // upgrade was unavailable was a node its owner had simply never taken
        // — Archery, Iron Working, Machinery — while empires holding ten to
        // thirty technologies still fielded the Slingers and Warriors those
        // nodes would have retired.
        let tech_name = Name::new(tech);
        let stranded: f64 = g.units.with_owner_ids(pid, |uids| {
            let mut sum = 0.0;
            for &uid in uids {
                let unit = &g.units[&uid];
                let held = &g.rules.units[unit.kind];
                let Some(up) = held.upgrade_to else {
                    continue;
                };
                let Some(successor) = g.rules.units.get_interned(up) else {
                    continue;
                };
                if successor.tech == Some(tech_name) {
                    sum += (successor.strength.max(successor.ranged_attack_strength())
                        - held.strength.max(held.ranged_attack_strength()))
                    .max(0.0);
                }
            }
            sum
        });
        // Capped so a large stale army nudges the order rather than dictating
        // it: at the ceiling this is worth about as much as an embarkation
        // prerequisite, which is the largest bonus already in this function.
        value += (stranded
            * if strategy == GrandStrategy::Conquest || wartime_recovery {
                2.4
            } else {
                1.4
            })
        .min(150.0);
        if wartime_recovery && !g.players[pid].techs.contains(&crate::name!("steel")) {
            let cities = g.player_city_ids(pid);
            let needs_wall_tier = match tech {
                "steel" => cities.iter().any(|cid| {
                    !g.cities[cid]
                        .buildings
                        .contains(&crate::name!("renaissance_walls"))
                }),
                "masonry" => cities
                    .iter()
                    .any(|cid| g.city_max_wall_hp(&g.cities[cid]) == 0),
                "castles" => cities.iter().any(|cid| {
                    let c = &g.cities[cid];
                    c.buildings.contains(&crate::name!("walls"))
                        && !c.buildings.contains(&crate::name!("medieval_walls"))
                        && !c.buildings.contains(&crate::name!("renaissance_walls"))
                }),
                "siege_tactics" => cities.iter().any(|cid| {
                    let c = &g.cities[cid];
                    c.buildings.contains(&crate::name!("medieval_walls"))
                        && !c.buildings.contains(&crate::name!("renaissance_walls"))
                }),
                _ => false,
            };
            if needs_wall_tier {
                value += match tech {
                    "steel" => 280.0,
                    "masonry" => 220.0,
                    _ => 180.0,
                };
            }
        }
        for building in g
            .rules
            .buildings
            .values()
            .filter(|b| b.tech.as_deref() == Some(tech))
        {
            value += self.yield_value(building.yields, strategy) * 14.0
                + building.housing * 12.0
                + building.amenity * 18.0;
        }
        for district in g
            .rules
            .districts
            .values()
            .filter(|d| d.tech.as_deref() == Some(tech))
        {
            value += self.yield_value(district.yields, strategy) * 18.0
                + district.defense * 1.5
                + district.amenity * 18.0;
        }
        for project in g
            .rules
            .projects
            .values()
            .filter(|p| p.tech.as_deref() == Some(tech))
        {
            value += if strategy == GrandStrategy::Science {
                if project.repeatable {
                    120.0
                } else {
                    260.0
                }
            } else if project.repeatable {
                25.0
            } else {
                65.0
            };
        }
        for improvement in g
            .rules
            .improvements
            .values()
            .filter(|i| i.tech.as_deref() == Some(tech))
        {
            value += self.yield_value(improvement.yields, strategy) * 10.0 + 18.0;
        }
        if strategy == GrandStrategy::Religion && tech == "astrology" {
            value += 95.0;
        }
        // See `advanced/religion_seat_charts_the_rivals.rs`: the way to
        // Cartography while a rival is unmet or under-charted. Zero off.
        value += self.religion_seat_cartography_value(g, pid, tech);
        // See `advanced/statue_road_takes_celestial_navigation.rs`: the way
        // to the Statue's Harbor while the Statue is open. Zero off.
        value += self.statue_road_research_value(g, pid, tech);
        // See `advanced/early_archers.rs`: the node that unlocks the
        // shooter, and every node on the way, while the empire lacks it.
        // Zero with the gene off.
        value += self.early_archers_research_value(g, pid, tech);
        if let Some(goal) = BasicAi::water_research_goal(g, pid) {
            if self.tech_leads_to(g, tech, goal)
                && (!wartime_recovery
                    || goal == "sailing"
                    || self.enemy_warships_off_our_cities(g, pid))
                && !self.native_duel_navigation_is_optional(g, pid, goal)
            {
                // Embarkation and ocean access change which parts of the map
                // are strategically reachable, so their prerequisites must
                // compete with ordinary yield unlocks rather than wait for a
                // naval unit to happen to win a generic score comparison.
                value += match goal {
                    "sailing" => 190.0,
                    "shipbuilding" => 230.0,
                    "celestial_navigation" => 150.0,
                    "cartography" => 210.0,
                    "square_rigging" | "steam_power" | "refining" | "electricity"
                    | "combined_arms" | "lasers" | "telecommunications" => 185.0,
                    _ => 0.0,
                };
            }
        }
        if (strategy == GrandStrategy::Science && self.phase_specialization_active(g))
            || self.science_drive_active()
        {
            // `science_victory_drive`: a driving seat keys the beeline on
            // the next UNKNOWN chain tech, whatever its plan, so research
            // holds the chain while a project is being built. Stock research
            // uses the same next-unknown chain target as forced-goal routing;
            // while the Earth Satellite is building, nothing should send the
            // seat back toward the already-known Rocketry node.
            let milestone = if self.science_drive_active() {
                Self::science_drive_milestone(g, pid)
            } else {
                Self::science_victory_tech_goal(g, pid, GrandStrategy::Science)
            };
            if milestone.is_some_and(|milestone| self.tech_leads_to(g, tech, milestone)) {
                value += if self.raced_target() == Some(VictoryTarget::Science) {
                    900.0
                } else {
                    260.0
                };
            }
        }
        value += self.science_drive_tech_bonus(g, pid, tech);
        // A device is only a victory beeline when somebody we can actually
        // reach has infrastructure worth breaking.  The old path fired for
        // every Industrial-era Conquest plan, even across a quiet border or
        // after the only useful target had already been neutralised.  Price
        // the prerequisites aggressively once the shared nuclear-goal reader
        // names a reachable victory threat (or a Domination objective), then
        // stand down at its bounded stockpile.  Gated on victory planning so
        // the frozen advanced_v1 anchor's research remains untouched.
        let nuclear_path_candidate = self.tech_leads_to(g, tech, "nuclear_fission")
            || self.tech_leads_to(g, tech, "nuclear_fusion");
        if self.victory_planning
            && matches!(strategy, GrandStrategy::Conquest | GrandStrategy::Recovery)
            && g.world_era >= 4
            && nuclear_path_candidate
        {
            if let Some(goal) = self.nuclear_war_goal(g, pid, strategy, None) {
                let completed = &g.players[pid].science_projects;
                let milestone = if !completed.contains("manhattan_project") {
                    Some("nuclear_fission")
                } else if goal.needs_thermonuclear
                    && g.players[pid]
                        .counters
                        .get("project_effect:thermonuclear_devices")
                        .copied()
                        .unwrap_or(0)
                        <= 0
                    && !completed.contains("operation_ivy")
                {
                    Some("nuclear_fusion")
                } else {
                    None
                };
                if milestone.is_some_and(|milestone| self.tech_leads_to(g, tech, milestone)) {
                    let urgency = f64::from(goal.pressure.progress.max(0));
                    value += 340.0 + urgency * 4.0 + goal.priority.min(1_000.0) * 0.25;
                    if self.victory_target == Some(VictoryTarget::Domination) {
                        value += 300.0;
                    }
                }
            }
        }
        value += self.final_war_tech_bonus(g, pid, tech);
        // One-step lookahead prevents cheap prerequisites from being ignored.
        // Only units this civilization can field count: another
        // civilization's unique unit is no unlock here, and with the whole
        // shipped roster Military Tactics alone carries the Impi, the
        // Berserker and the Khevsureti — +24 on Mathematics for everyone.
        let civ = g.players[pid].civ.as_str();
        let lookahead = g
            .rules
            .research_tech_lookahead
            .get_or_init(|| ResearchTechLookahead::build(&g.rules));
        if let Some(children) = lookahead.children_by_tech.get(tech_name.id() as usize) {
            for child in children {
                let mut unlocks = child.base_unlocks;
                for owner in child.unique_unit_owners.iter() {
                    if owner.as_ref() == civ {
                        unlocks += 1;
                    }
                }
                value += unlocks as f64 * 8.0;
            }
        }
        // Discount by opportunity cost so a flashy late-era unlock does not
        // stall several cheaper advances. Square root still lets a genuinely
        // transformative breakthrough win the comparison.
        //
        // A boost in hand is a discount on THIS divisor, not a term above it:
        // the node costs `1 - frac` of its printed price, so the score it buys
        // is this one times `1 / (1 - frac).sqrt()`. One with
        // `boost_first_research` off. See `advanced/boost_research.rs`.
        (value + 35.0) / spec.cost.max(10.0).sqrt() * self.boost_in_hand_scale(g, pid, tech, true)
    }

    pub(super) fn civic_value(
        &self,
        g: &Game,
        pid: usize,
        civic: &str,
        strategy: GrandStrategy,
    ) -> f64 {
        let spec = &g.rules.civics[civic];
        // The civic half of the same term; see `advanced/boost_research.rs`.
        let mut value = self.boost_research_value(g, pid, civic, false);
        for building in g
            .rules
            .buildings
            .values()
            .filter(|b| b.civic.as_deref() == Some(civic))
        {
            value += self.yield_value(building.yields, strategy) * 15.0
                + building.housing * 12.0
                + building.amenity * 18.0;
            if self.plays_planning_rules() && strategy == GrandStrategy::Culture {
                value += building.effects.get("tourism").copied().unwrap_or(0.0) * 18.0;
            }
        }
        for district in g
            .rules
            .districts
            .values()
            .filter(|d| d.civic.as_deref() == Some(civic))
        {
            value += self.yield_value(district.yields, strategy) * 18.0 + district.amenity * 18.0;
        }
        value += g
            .rules
            .governments
            .values()
            .filter(|gov| gov.civic.as_deref() == Some(civic))
            .map(|gov| {
                let slots = gov.slots.military
                    + gov.slots.economic
                    + gov.slots.diplomatic
                    + gov.slots.wildcard;
                45.0 + slots as f64 * 18.0
            })
            .sum::<f64>();
        value += g
            .rules
            .policies
            .values()
            .filter(|p| p.civic.as_deref() == Some(civic))
            .count() as f64
            * 13.0;
        if strategy == GrandStrategy::Expansion && matches!(civic, "early_empire" | "foreign_trade")
        {
            value += 45.0;
        }
        if strategy == GrandStrategy::Culture && civic == "drama_poetry" {
            value += 60.0;
        }
        if strategy == GrandStrategy::Diplomacy
            && matches!(civic, "political_philosophy" | "civil_service" | "guilds")
        {
            value += 60.0;
        }
        if strategy == GrandStrategy::Religion && civic == "theology" {
            value += 120.0;
        }
        let science_aim = strategy == GrandStrategy::Science
            || self.victory_target == Some(VictoryTarget::Science);
        if science_aim {
            let slots = g.gov_slots(pid);
            let capacity = slots.military + slots.economic + slots.diplomatic + slots.wildcard;
            match civic {
                // Ideology unlocks Five-Year Plan (+100% Campus & IZ adjacency)
                // and is the direct gateway to Communism (Class Struggle).
                "ideology" => value += 220.0,
                "class_struggle" if capacity < 8 => value += 200.0,
                // Route The Enlightenment ahead of lower-yield branches once
                // >= 3 Campus cities qualify (adj >= 4 or pop >= 13), avoiding
                // premature Urban Planning retirement before Rationalism pays.
                "the_enlightenment"
                    if Self::science_enlightenment_qualifying_campuses(g, pid) >= 3 =>
                {
                    value += 130.0;
                }
                _ => {}
            }
        } else if civic == "ideology" {
            // Ideology has no buildings or governments of its own, so without
            // gateway credit it loses fallback comparisons to cheaper filler.
            value += 110.0;
        }
        value += match civic {
            "foreign_trade" | "craftsmanship" => 25.0,
            "early_empire" | "state_workforce" => 38.0,
            "political_philosophy" => 70.0,
            // Culture infrastructure is a prerequisite for every strategy,
            // not only a culture-victory plan.
            "drama_poetry" => 55.0,
            // Defensive Tactics unlocks both Limes (+100% defensive buildings)
            // and Bastions (+6 city defense, +5 ranged strength); under an
            // active war against a stronger major, prioritize it over routine
            // cultural filler like Drama and Poetry.
            "defensive_tactics"
                if self.walls_for_the_war_front
                    && g.players.iter().any(|other| {
                        other.id != pid
                            && other.alive
                            && other.is_major()
                            && g.is_at_war(pid, other.id)
                            && g.military_power(other.id) >= 1.25 * g.military_power(pid).max(1.0)
                    }) =>
            {
                130.0
            }
            _ => 0.0,
        };
        // The civic half of the same discount; see `advanced/boost_research.rs`.
        (value + 32.0) / spec.cost.max(10.0).sqrt() * self.boost_in_hand_scale(g, pid, civic, false)
    }
}

#[cfg(test)]
mod wartime_continuity_tests {
    use super::*;

    fn war_board(their_swordsmen: usize) -> (Game, AdvancedAi, StrategicPlan) {
        let mut g = Game::new_full(2, 24, 16, 81_201, 250, 0, false);
        for pid in 0..2 {
            let settler = g
                .player_unit_ids(pid)
                .into_iter()
                .find(|u| g.units[u].kind == "settler")
                .unwrap();
            g.found_city_for(pid, g.units[&settler].pos, None);
            g.remove_unit(settler);
        }
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        let home = g.cities[&g.player_city_ids(0)[0]].pos;
        let rival_home = g.cities[&g.player_city_ids(1)[0]].pos;
        g.spawn_test_unit("archer", 0, home);
        for _ in 0..their_swordsmen {
            g.spawn_test_unit("swordsman", 1, rival_home);
        }
        g.record_contact(0, 1);
        g.at_war.insert((0, 1));
        g.at_war.insert((1, 0));
        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        ai.enable_walls_for_the_war_front();
        let plan = StrategicPlan {
            strategy: GrandStrategy::Recovery,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 3,
            assessed_turn: g.turn,
        };
        (g, ai, plan)
    }

    #[test]
    fn wartime_machinery_chain_holds_over_peacetime_and_anti_cav_detours() {
        let (mut g, ai, plan) = war_board(6);
        for tech in [
            "mining",
            "animal_husbandry",
            "archery",
            "pottery",
            "writing",
            "currency",
            "bronze_working",
            "wheel",
        ] {
            g.players[0].techs.insert(Name::new(tech));
        }
        let home = g.cities[&g.player_city_ids(0)[0]].pos;
        g.spawn_test_unit("spearman", 0, home);
        g.spawn_test_unit("spearman", 0, home);
        assert!(g.military_power(1) >= 2.0 * g.military_power(0));
        assert_eq!(
            ai.wartime_arms_continuity_goal(&g, 0, &plan),
            Some(crate::name!("machinery"))
        );
        g.players[0].research = None;
        ai.advanced_research(&mut g, 0, &plan);
        let picked = g.players[0].research.as_deref().unwrap();
        assert!(
            matches!(picked, "engineering" | "iron_working"),
            "expected a Machinery prerequisite, got {picked}"
        );
        assert!(
            !matches!(picked, "sailing" | "irrigation" | "mathematics"),
            "must not abandon Machinery for {picked}"
        );

        // At peace, continuity yields to normal lane research.
        g.at_war.clear();
        assert_eq!(ai.wartime_arms_continuity_goal(&g, 0, &plan), None);
    }

    #[test]
    fn wartime_apprenticeship_holds_when_prerequisites_are_complete() {
        let (mut g, ai, plan) = war_board(6);
        for tech in [
            "mining",
            "bronze_working",
            "iron_working",
            "animal_husbandry",
            "archery",
            "pottery",
            "writing",
            "currency",
            "horseback_riding",
            "wheel",
            "engineering",
            "machinery",
        ] {
            g.players[0].techs.insert(Name::new(tech));
        }
        // Without progress or a Swordsman+Iron ready to upgrade, do not force
        // an Apprenticeship detour.
        assert_eq!(ai.wartime_arms_continuity_goal(&g, 0, &plan), None);

        let home = g.cities[&g.player_city_ids(0)[0]].pos;
        g.spawn_test_unit("swordsman", 0, home);
        g.players[0]
            .strategic_resources
            .insert(crate::name!("iron"), 20.0);
        assert_eq!(
            ai.wartime_arms_continuity_goal(&g, 0, &plan),
            Some(crate::name!("apprenticeship"))
        );
        g.players[0].research = None;
        ai.advanced_research(&mut g, 0, &plan);
        assert_eq!(g.players[0].research.as_deref(), Some("apprenticeship"));

        // While Machinery is still in flight (wheel known, machinery unknown),
        // Machinery must stay ahead of Apprenticeship so Crossbowmen are never
        // delayed by Men-at-Arms.
        g.players[0].techs.remove(&crate::name!("machinery"));
        g.players[0].techs.remove(&crate::name!("engineering"));
        assert_eq!(
            ai.wartime_arms_continuity_goal(&g, 0, &plan),
            Some(crate::name!("machinery"))
        );
    }

    #[test]
    fn defensive_tactics_outranks_drama_poetry_under_stronger_major_war() {
        let (mut g, ai, _) = war_board(6);
        let dt = ai.civic_value(&g, 0, "defensive_tactics", GrandStrategy::Recovery);
        let dp = ai.civic_value(&g, 0, "drama_poetry", GrandStrategy::Recovery);
        assert!(
            dt > dp,
            "defensive_tactics ({dt}) should outrank drama_poetry ({dp}) during invasion"
        );
        g.at_war.clear();
        let dt_peace = ai.civic_value(&g, 0, "defensive_tactics", GrandStrategy::Science);
        let dp_peace = ai.civic_value(&g, 0, "drama_poetry", GrandStrategy::Science);
        assert!(dp_peace > dt_peace, "peaceful valuation unchanged");
    }

    #[test]
    fn science_seat_routes_optional_enlightenment_with_three_qualifying_campuses() {
        let (mut g, ranked) =
            crate::ai::industrial_zones::tests::producer_empire("SCIENL", 81_210, 3);
        g.current = 0;
        g.turn = 110;
        // Grant all prereqs of The Enlightenment and Communism so The
        // Enlightenment is an optional branch even after Communism is adopted.
        for civic in [
            "code_of_laws",
            "foreign_trade",
            "craftsmanship",
            "early_empire",
            "state_workforce",
            "political_philosophy",
            "games_recreation",
            "drama_poetry",
            "defensive_tactics",
            "recorded_history",
            "civil_service",
            "feudalism",
            "guilds",
            "medieval_faires",
            "humanism",
            "diplomatic_service",
            "ideology",
            "class_struggle",
        ] {
            g.players[0].civics.insert(Name::new(civic));
        }
        g.players[0].government = Some("communism".to_string());
        g.players[0].civic = None;

        let ai = AdvancedAi::targeting(VictoryTarget::Science);
        let plan = StrategicPlan {
            strategy: GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        let available = g.available_civics(0);
        assert!(available.contains(&crate::name!("the_enlightenment")));

        // With fewer than 3 qualifying Campuses, stand down.
        for &cid in ranked.iter().take(2) {
            let city = g.cities.get_mut(&cid).unwrap();
            city.pop = 13;
            if !g.city_has_district_family(&g.cities[&cid], crate::name!("campus")) {
                crate::game::install_test_district(&mut g, cid, "campus");
            }
        }
        for &cid in ranked.iter().skip(2) {
            g.cities.get_mut(&cid).unwrap().pop = 5;
        }
        assert!(AdvancedAi::science_enlightenment_qualifying_campuses(&g, 0) < 3);
        assert_eq!(
            ai.science_enlightenment_civic_goal(&g, 0, GrandStrategy::Science, &plan, &available),
            None
        );

        // Once 3 Campus cities reach Pop 13+ (or raw adj >= 4), route optional
        // The Enlightenment even though Communism is already owned.
        let third = ranked[2];
        g.cities.get_mut(&third).unwrap().pop = 13;
        if !g.city_has_district_family(&g.cities[&third], crate::name!("campus")) {
            crate::game::install_test_district(&mut g, third, "campus");
        }
        assert!(AdvancedAi::science_enlightenment_qualifying_campuses(&g, 0) >= 3);
        assert_eq!(
            ai.science_enlightenment_civic_goal(&g, 0, GrandStrategy::Science, &plan, &available),
            Some("the_enlightenment")
        );

        // Recovery or a threatened city stands down cleanly.
        let mut recovery = plan.clone();
        recovery.strategy = GrandStrategy::Recovery;
        assert_eq!(
            ai.science_enlightenment_civic_goal(
                &g,
                0,
                GrandStrategy::Science,
                &recovery,
                &available
            ),
            None
        );
        let mut threatened = plan.clone();
        threatened.threatened_city = Some(ranked[0]);
        assert_eq!(
            ai.science_enlightenment_civic_goal(
                &g,
                0,
                GrandStrategy::Science,
                &threatened,
                &available
            ),
            None
        );

        // Under peaceful Science, advanced_research adopts The Enlightenment.
        ai.advanced_research(&mut g, 0, &plan);
        assert_eq!(g.players[0].civic.as_deref(), Some("the_enlightenment"));

        // On Monarchy, if Ideology is immediately available, Ideology goes first.
        g.players[0].government = Some("monarchy".to_string());
        g.players[0].civics.remove(&crate::name!("ideology"));
        g.players[0].civics.remove(&crate::name!("class_struggle"));
        let mut avail_with_ideo = available.clone();
        avail_with_ideo.push(crate::name!("ideology"));
        assert_eq!(
            ai.science_enlightenment_civic_goal(
                &g,
                0,
                GrandStrategy::Science,
                &plan,
                &avail_with_ideo
            ),
            None
        );

        // Ideology and Class Struggle outrank Capitalism on Science civic_value.
        let ideo_v = ai.civic_value(&g, 0, "ideology", GrandStrategy::Science);
        let cls_v = ai.civic_value(&g, 0, "class_struggle", GrandStrategy::Science);
        let cap_v = ai.civic_value(&g, 0, "capitalism", GrandStrategy::Science);
        assert!(
            ideo_v > cap_v && cls_v > cap_v,
            "ideology ({ideo_v:.2}) and class_struggle ({cls_v:.2}) should outrank capitalism ({cap_v:.2})"
        );
    }

    #[test]
    fn science_seat_routes_cold_war_then_space_race_once_spaceport_or_threat_arrives() {
        let (mut g, ranked) =
            crate::ai::industrial_zones::tests::producer_empire("SCISPR", 81_211, 3);
        g.current = 0;
        g.turn = 145;
        g.world_era = 5;
        g.players[0].government = Some("communism".to_string());
        g.players[0].civics.insert(crate::name!("class_struggle"));
        let ai = AdvancedAi::targeting(VictoryTarget::Science);
        let plan = StrategicPlan {
            strategy: GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };

        // Without a Spaceport (standing or queued) and without a Culture threat,
        // stand down so we neither drop Spaceport Inspiration nor rush rivals.
        assert_eq!(
            ai.science_space_race_civic_goal(&g, 0, GrandStrategy::Science, &plan),
            None
        );

        // Once a Spaceport is queued, route `cold_war` first, then wait on
        // `space_race` until the Spaceport stands so the 40% Inspiration lands.
        let pad_city = ranked[0];
        let pad_pos = g.cities[&pad_city].pos;
        g.cities
            .get_mut(&pad_city)
            .unwrap()
            .queue
            .push(Item::District {
                district: crate::name!("spaceport"),
                pos: pad_pos,
            });
        assert_eq!(
            ai.science_space_race_civic_goal(&g, 0, GrandStrategy::Science, &plan),
            Some("cold_war")
        );
        g.players[0].civics.insert(crate::name!("cold_war"));
        assert_eq!(
            ai.science_space_race_civic_goal(&g, 0, GrandStrategy::Science, &plan),
            None
        );

        // Once the Spaceport completes, route `space_race` immediately; legacy()
        // stays unchanged.
        crate::game::install_test_district(&mut g, pad_city, "spaceport");
        assert_eq!(
            ai.science_space_race_civic_goal(&g, 0, GrandStrategy::Science, &plan),
            Some("space_race")
        );
        assert_eq!(
            AdvancedAi::legacy().science_space_race_civic_goal(
                &g,
                0,
                GrandStrategy::Science,
                &plan
            ),
            None
        );
    }

    #[test]
    fn bbg_neighborhood_shopping_mall_strategics_and_theater_buildings_are_priced() {
        use crate::setup::BaseRuleset;

        let mut g = Game::new_with(crate::game::GameOptions {
            base_ruleset: BaseRuleset::Bbg,
            barbarians: false,
            ..crate::game::GameOptions::new(2, 24, 16, 81_299, 250, 0)
        });
        for u in g.player_unit_ids(0) {
            g.remove_unit(u);
        }
        let cid = g.found_city_for(0, (10, 8), None);
        let nbrs = g.nbrs((10, 8));
        g.cities
            .get_mut(&cid)
            .unwrap()
            .districts
            .insert(crate::name!("theater_square"), nbrs[0]);
        g.map.tiles.get_mut(&nbrs[0]).unwrap().district = Some(crate::name!("theater_square"));
        g.cities
            .get_mut(&cid)
            .unwrap()
            .districts
            .insert(crate::name!("campus"), nbrs[1]);
        g.map.tiles.get_mut(&nbrs[1]).unwrap().district = Some(crate::name!("campus"));
        g.players[0].civics.insert(crate::name!("urbanization"));
        g.players[0].civics.insert(crate::name!("capitalism"));
        g.players[0].techs.insert(crate::name!("radio"));
        g.players[0].techs.insert(crate::name!("rocketry"));
        g.players[0].techs.insert(crate::name!("flight"));
        g.players[0].techs.insert(crate::name!("advanced_flight"));
        g.board_written();

        // 1. Culture civic_value prices BBG Shopping Mall (+10 Tourism) at capitalism.
        let culture_ai = AdvancedAi::targeting(VictoryTarget::Culture);
        let mut frozen_cul = culture_ai.clone();
        frozen_cul.set_rival_rules_frozen();
        let cap_live = culture_ai.civic_value(&g, 0, "capitalism", GrandStrategy::Culture);
        let cap_frozen = frozen_cul.civic_value(&g, 0, "capitalism", GrandStrategy::Culture);
        assert!(
            cap_live > cap_frozen + 1.0,
            "Culture civic_value should price BBG Shopping Mall Tourism at capitalism: live={cap_live}, frozen={cap_frozen}"
        );

        // 2. Culture BBG first Neighborhood gets Shopping Mall strategic value + neighbor adjacency.
        let cul_plan = StrategicPlan {
            strategy: GrandStrategy::Culture,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        let counts = culture_ai.counts(&g, 0);
        let hood = Item::District {
            district: crate::name!("neighborhood"),
            pos: nbrs[2],
        };
        let hood_live = culture_ai.production_value(&g, 0, cid, &hood, &cul_plan, &counts);
        let hood_frozen = frozen_cul.production_value(&g, 0, cid, &hood, &cul_plan, &counts);
        assert!(
            hood_live > hood_frozen + 10.0,
            "BBG Culture first Neighborhood should gain Shopping Mall strategic credit: live={hood_live}, frozen={hood_frozen}"
        );

        // 3. Science seat with standing Theater Square does NOT hard-veto Amphitheater
        //    even when `culture_floor` is off (e.g. live force-on), while frozen rivals do.
        let sci_ai = AdvancedAi::targeting(VictoryTarget::Science);
        let mut frozen_sci = sci_ai.clone();
        frozen_sci.set_rival_rules_frozen();
        let sci_plan = StrategicPlan {
            strategy: GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        let amph = Item::Building {
            building: crate::name!("amphitheater"),
        };
        let amph_live = sci_ai.production_value(&g, 0, cid, &amph, &sci_plan, &counts);
        let amph_frozen = frozen_sci.production_value(&g, 0, cid, &amph, &sci_plan, &counts);
        assert!(
            amph_live > 0.0 && amph_frozen <= -9_999.0,
            "Planning Science with standing Theater Square lifts Amphitheater hard veto (live={amph_live}, frozen={amph_frozen})"
        );

        // 4. BBG strategic-resource buildings (Hangar +1 Aluminum/t, Warlord's Throne)
        //    earn real planning value over frozen legacy scoring. The league gives every
        //    player one Aluminum a turn, so the Hangar's is the second, not the first.
        let hangar = Item::Building {
            building: crate::name!("hangar"),
        };
        let hangar_live = sci_ai.production_value(&g, 0, cid, &hangar, &sci_plan, &counts);
        let hangar_frozen = frozen_sci.production_value(&g, 0, cid, &hangar, &sci_plan, &counts);
        assert!(
            hangar_live > hangar_frozen + 1.5,
            "BBG Hangar (+1 Aluminum/t) should earn Space Race strategic income value: live={hangar_live}, frozen={hangar_frozen}"
        );

        // 5. Tier-2 Museums (Archaeological / Art Museum) remain vetoed on Science
        //    seats without homeless Great Works (Live Game 6 Spain t96 fix),
        //    while Broadcast Centers stay admitted for late-game Culture pace.
        let arch_museum = Item::Building {
            building: crate::name!("archaeological_museum"),
        };
        assert_eq!(
            sci_ai.production_value(&g, 0, cid, &arch_museum, &sci_plan, &counts),
            -10_000.0,
            "Science seat without homeless works must keep Archaeological Museum vetoed"
        );
        let broadcast = Item::Building {
            building: crate::name!("broadcast_center"),
        };
        let broadcast_live = sci_ai.production_value(&g, 0, cid, &broadcast, &sci_plan, &counts);
        let broadcast_frozen =
            frozen_sci.production_value(&g, 0, cid, &broadcast, &sci_plan, &counts);
        assert!(
            broadcast_live > 0.0 && broadcast_frozen <= -9_999.0,
            "BBG Science with open civic tree admits Broadcast Center (live={broadcast_live}, frozen={broadcast_frozen})"
        );

        // 6. Peacetime Science gates late Niter past Industrial (world_era > 5)
        //    while still valuing scarce unlocked Oil and Conquest Niter.
        g.world_era = 6;
        g.players[0]
            .techs
            .insert(crate::name!("military_engineering"));
        g.players[0].techs.insert(crate::name!("military_science"));
        let armory = Item::Building {
            building: crate::name!("armory"),
        };
        let armory_peace = sci_ai.production_value(&g, 0, cid, &armory, &sci_plan, &counts);
        let armory_frozen = frozen_sci.production_value(&g, 0, cid, &armory, &sci_plan, &counts);
        assert!(
            (armory_peace - armory_frozen).abs() < 1e-6,
            "Late peacetime Science should not add Niter bonus to Armory: peace={armory_peace}, frozen={armory_frozen}"
        );
        let conq_plan = StrategicPlan {
            strategy: GrandStrategy::Conquest,
            ..sci_plan.clone()
        };
        let armory_conq = sci_ai.production_value(&g, 0, cid, &armory, &conq_plan, &counts);
        let armory_conq_frozen =
            frozen_sci.production_value(&g, 0, cid, &armory, &conq_plan, &counts);
        assert!(
            armory_conq > armory_conq_frozen + 2.0,
            "Conquest should still value Armory Niter/military bonus: live={armory_conq}, frozen={armory_conq_frozen}"
        );

        // 7. Content BBG city (surplus 0) does not add an unconditional flat
        //    proactive Amenity bonus to Sewers that diverts production from Labs.
        g.cities.get_mut(&cid).unwrap().pop = 4;
        g.players[0].techs.insert(crate::name!("sanitation"));
        g.board_written();
        let sewer = Item::Building {
            building: crate::name!("sewer"),
        };
        let sewer_live = sci_ai.production_value(&g, 0, cid, &sewer, &sci_plan, &counts);
        let sewer_frozen = frozen_sci.production_value(&g, 0, cid, &sewer, &sci_plan, &counts);
        assert!(
            (sewer_live - sewer_frozen).abs() < 1e-6,
            "Content BBG city should not overpay flat proactive Amenity bonus for Sewer: live={sewer_live}, frozen={sewer_frozen}"
        );
    }
}
