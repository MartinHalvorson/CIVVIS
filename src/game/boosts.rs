//! Boosts: eurekas and inspirations, and the tree progress they buy.
//!
//! Whether a boost's trigger is met (`boost_met`) and how far along it is
//! (`boost_progress`); the turn's `check_boosts`; sharing a technology
//! boost with a team; the credit a boost is worth for a node
//! (`node_boost_credit`); granting random boosts and completing
//! random nodes; and finishing a tree node (`apply_tree_completion`).
//!

use super::*;

#[cfg(test)]
mod eureka_tests;
#[cfg(test)]
mod inspiration_tests;

impl Game {
    /// Pay a Eureka at the price in force when the trigger fires.
    /// Later changes to the world era reprice the technology, while the
    /// beakers in GetResearchProgress stay put (TechTree.lua:1114).
    pub(super) fn grant_eureka(&mut self, pid: usize, tech: Name) {
        let player = &mut self.players[pid];
        if player.techs.contains(&tech) || !player.boosted_techs.insert(tech) {
            return;
        }
        let credit = self.node_boost_credit(pid, tech, true);
        if self.players[pid].research.as_deref() == Some(tech.as_str()) {
            self.players[pid].research_progress += credit;
        } else if !self.add_to_host_research_bank(pid, tech, credit) {
            self.players[pid].banked_eurekas.insert(tech, credit);
        }
    }

    pub(super) fn eureka_progress(&self, pid: usize, tech: Name) -> f64 {
        let player = &self.players[pid];
        if !player.boosted_techs.contains(&tech) {
            return 0.0;
        }
        // Legacy saves and exports without a quote carry only the flag.
        player
            .banked_eurekas
            .get(&tech)
            .copied()
            .unwrap_or_else(|| self.node_boost_credit(pid, tech, true))
    }

    pub(super) fn inspiration_progress(&self, pid: usize, civic: Name) -> f64 {
        let player = &self.players[pid];
        if !player.boosted_civics.contains(&civic) {
            return 0.0;
        }
        player
            .banked_inspirations
            .get(&civic)
            .copied()
            .unwrap_or_else(|| self.node_boost_credit(pid, civic, false))
    }

    /// Unpaid Science on one missing node. A path spends unassigned overflow
    /// only once. The active bank already includes boosts and any past overflow.
    pub(crate) fn science_left(&self, pid: usize, tech: Name) -> f64 {
        let player = &self.players[pid];
        let active = player.research.as_deref() == Some(tech.as_str());
        if let Some(quote) = self
            .host_research_quotes
            .get(&pid)
            .and_then(|q| q.get(&tech))
        {
            if let (Some(remaining), Some(cost)) = (quote.remaining(), quote.cost) {
                if !active {
                    return remaining;
                }
                // A local rollout may have advanced beyond the snapshot.
                return (cost - player.research_progress).max(0.0);
            }
        }
        let progress = if active {
            player.research_progress
        } else {
            self.eureka_progress(pid, tech)
        };
        (self.tech_cost(tech.as_str()) - progress).max(0.0)
    }

    /// Unpaid Culture, with the same grant the Civic action will consume.
    pub(crate) fn culture_left(&self, pid: usize, civic: Name) -> f64 {
        let player = &self.players[pid];
        let progress = if player.civic.as_deref() == Some(civic.as_str()) {
            player.civic_progress
        } else {
            self.inspiration_progress(pid, civic)
        };
        (self.civic_cost(civic.as_str()) - progress).max(0.0)
    }

    /// Price a boost for its recipient, including grants from huts and
    /// Great People on nodes with no ordinary boost row.
    pub(crate) fn node_boost_credit(&self, pid: usize, node: Name, techs: bool) -> f64 {
        let spec = if techs {
            &self.rules.techs[&node]
        } else {
            &self.rules.civics[&node]
        };
        // The live Future tree can assign a different price to the same
        // technology. Use its full cost, even when it is partially researched.
        let quoted = if techs {
            self.host_research_quotes
                .get(&pid)
                .and_then(|quotes| quotes.get(&node))
                .filter(|quote| quote.remaining().is_some())
                .and_then(|quote| quote.cost)
        } else {
            None
        };
        let cost = quoted.unwrap_or_else(|| self.tree_cost(spec.cost, spec.era));
        if cost <= 0.0 {
            return 0.0;
        }
        // TechTree.GetResearchProgress and CivicsTree.GetCulturalProgress:
        // the base grant is whole points, expressed in 256ths of this cost.
        // Scientific Theory at 372 Science pays 148 -> 101/256 -> 146
        // (civvis-t11-20261206T134125Z t129). Keep any earlier fraction.
        let percent = spec.boost.as_ref().and_then(|b| b.percent).unwrap_or(40.0);
        let base = (cost * percent / 100.0).floor();
        let units = (base * 256.0 / cost).floor();
        let mut bonus = 0.0;
        if self.has_ability(pid, "dynastic_cycle") {
            bonus += 10.0;
        }
        // COMMEMORATION_SCIENTIFIC_GA_BOOSTS and its CULTURAL counterpart
        // add ten percentage points in the age when the boost is earned.
        let dedication = if techs {
            "free_inquiry"
        } else {
            "pen_brush_and_voice"
        };
        if self.dedication_active(pid, dedication) {
            bonus += 10.0;
        }
        // Add the percentage-point bonuses after quantizing the base.
        (cost * (units * 100.0 + bonus * 256.0) / 25_600.0).floor()
    }

    /// Eureka (techs) or Inspiration (civics) boosts on `n` random
    /// not-yet-boosted entries.
    pub(super) fn grant_random_boosts(&mut self, pid: usize, n: usize, techs: bool) {
        self.grant_boosts_in_eras(pid, n, techs, [0, usize::MAX]);
    }

    pub(super) fn grant_boosts_in_eras(
        &mut self,
        pid: usize,
        n: usize,
        techs: bool,
        [start, end]: [usize; 2],
    ) {
        if n == 0 {
            return;
        }
        let p = &self.players[pid];
        let (tree, learned, boosted) = if techs {
            (&self.rules.techs, &p.techs, &p.boosted_techs)
        } else {
            (&self.rules.civics, &p.civics, &p.boosted_civics)
        };
        let mut candidates: Vec<Name> = tree
            .iter()
            .filter(|(name, node)| {
                (start..=end).contains(&node.era)
                    && !learned.contains(*name)
                    && !boosted.contains(*name)
            })
            .map(|(name, _)| *name)
            .collect();
        // One scan per award. Preserve the order of the remaining nodes so
        // the same random draw still picks the same technology or civic.
        for _ in 0..n.min(candidates.len()) {
            let name = candidates.remove(self.rng.below(candidates.len()));
            if techs {
                self.grant_eureka(pid, name);
            } else {
                self.grant_civic_inspiration(pid, name);
            }
        }
    }

    /// An Inspiration adds to the civilization's lifetime Culture when it is
    /// awarded, even before that civic is selected. Store the same credit
    /// for selection so a change of era cannot reprice past Culture.
    pub(super) fn grant_civic_inspiration(&mut self, pid: usize, node: Name) {
        if self.players[pid].civics.contains(&node)
            || !self.players[pid].boosted_civics.insert(node)
        {
            return;
        }
        let credit = self.node_boost_credit(pid, node, false);
        // Battlefield uses a fixed tactical economy with no lifetime Culture.
        // Incidental boost bookkeeping must not create a Culture economy there.
        let earns_lifetime_culture = !self.is_arena();
        let player = &mut self.players[pid];
        if earns_lifetime_culture {
            player.culture_lifetime += credit;
        }
        if player.civic.as_deref() == Some(node.as_str()) {
            player.civic_progress += credit;
        } else {
            player.banked_inspirations.insert(node, credit);
        }
    }

    /// Civ VI teams do not pool Science. Completing a technology instead
    /// grants its normal Eureka to every teammate who neither owns nor has
    /// already boosted it; an actively researched node receives the progress
    /// immediately.
    pub(super) fn share_team_technology_boost(&mut self, source: usize, technology: &str) {
        let recipients: Vec<usize> = self
            .team_members(source)
            .into_iter()
            .filter(|recipient| {
                *recipient != source
                    && self.players[*recipient].alive
                    && !self.players[*recipient]
                        .techs
                        .contains(&Name::new(technology))
                    && !self.players[*recipient]
                        .boosted_techs
                        .contains(&Name::new(technology))
            })
            .collect();
        for recipient in recipients {
            self.grant_eureka(recipient, Name::new(technology));
            self.note(
                recipient,
                "Science",
                format!(
                    "received the {} Eureka from teammate {}",
                    pretty(technology),
                    self.civ_name(source)
                ),
                None,
            );
        }
    }

    pub(super) fn apply_tree_completion(
        &mut self,
        pid: usize,
        technology: bool,
        node: &str,
        first: bool,
    ) {
        let effects = if technology {
            // A free technology can skip selection altogether.
            self.players[pid].banked_eurekas.remove(&Name::new(node));
            self.rules.techs[node].effects.clone()
        } else {
            self.players[pid]
                .banked_inspirations
                .remove(&Name::new(node));
            self.rules.civics[node].effects.clone()
        };
        *self.players[pid]
            .counters
            .entry(format!("tree_completions:{node}"))
            .or_insert(0) += 1;
        if !technology && first && node == "early_empire" {
            self.reconcile_closed_border_units(None);
        }
        if first {
            self.note_era_first_tree_node(pid, technology, node);
            if let Some(&grant) = effects.get("urban_defenses").filter(|&&grant| grant > 0.0) {
                let total = self.tree_effect(pid, "urban_defenses");
                // The node is already recorded. Only grant the new capacity
                // on the first transition to an active Urban Defenses effect.
                if total > 0.0 && total <= grant {
                    self.grant_urban_defenses(pid);
                }
            }
        }
        if first {
            if !technology {
                self.retire_civic_policies(pid, node);
            }
            self.players[pid].envoys_free +=
                effects.get("free_envoys").copied().unwrap_or(0.0) as i64;
            *self.players[pid]
                .counters
                .entry("district_governor_titles".to_string())
                .or_insert(0) += effects.get("governor_titles").copied().unwrap_or(0.0) as i64;
            self.players[pid].dvp += effects
                .get("diplomatic_victory_points")
                .copied()
                .unwrap_or(0.0) as i64;
        }
        *self.players[pid]
            .counters
            .entry("district_governor_titles".to_string())
            .or_insert(0) += effects
            .get("governor_titles_per_completion")
            .copied()
            .unwrap_or(0.0) as i64;
        let favor = effects
            .get("diplomatic_favor_per_completion")
            .copied()
            .unwrap_or(0.0);
        *self.players[pid]
            .counters
            .entry("diplomatic_favor".to_string())
            .or_insert(0) += favor as i64;
        self.players[pid].diplomatic_favor += favor;
        if self.players[pid].dvp >= DIPLOMATIC_VICTORY_POINTS {
            self.set_winner(pid, "diplomatic");
        }
    }

    pub(super) fn check_boosts(&mut self, pid: usize) {
        if self.players[pid].is_minor {
            return;
        }
        let rules = Arc::clone(&self.rules);
        for (&name, spec) in &rules.techs {
            let Some(boost) = &spec.boost else {
                continue;
            };
            let p = &self.players[pid];
            if p.techs.contains(&name) || p.boosted_techs.contains(&name) {
                continue;
            }
            if self.boost_met(pid, boost) {
                self.grant_eureka(pid, name);
                self.dedication_trigger(pid, "eureka", 1);
            }
        }
        for (&name, spec) in &rules.civics {
            let Some(boost) = &spec.boost else {
                continue;
            };
            let p = &self.players[pid];
            if p.civics.contains(&name) || p.boosted_civics.contains(&name) {
                continue;
            }
            if self.boost_met(pid, boost) {
                self.grant_civic_inspiration(pid, name);
                self.dedication_trigger(pid, "inspiration", 1);
            }
        }
    }

    pub(crate) fn boost_met(&self, pid: usize, b: &crate::rules::BoostSpec) -> bool {
        let (have, need) = self.boost_progress(pid, b);
        have >= need
    }

    /// The positive, observable gap for a boost planner. A completed trigger
    /// is not a forecast. Neither is an empty maximum (no alliance, wonder
    /// or qualifying tile), which `boost_progress` represents with `i64::MIN`.
    pub(crate) fn boost_shortfall(have: i64, need: i64) -> Option<i64> {
        need.max(1).checked_sub(have).filter(|&short| short > 0)
    }

    /// How far `pid` stands toward a boost trigger, as `(have, need)`: the
    /// trigger is met exactly when `have >= need`, and `boost_met` is that
    /// one comparison. Every arm of the old boolean maps to a pair — a count
    /// against the row's `count`, an "any city / any wonder" test against
    /// the best single value, a yes/no test as `(0 or 1, 1)` — so the engine
    /// keeps a single definition of "met" and a planner chasing a boost can
    /// read the same arm for how much is left. `improve_resource:` and
    /// `airbase_foreign_continent` need one tile whatever the row's count
    /// says, exactly as before. An unknown trigger is `(0, 1)`: never met.
    ///
    /// Live, `player.counters` is never populated by the mirror, so every
    /// counter-backed arm (`kills`, `barbs_killed`, `kill_with:*`, `camps`,
    /// `captures`, `improvements`, `trained:*`) reads `have = 0` on the host
    /// seat. That is the truthful answer for a chase table: the host itself
    /// says when such a boost fires (`boosted_techs` / `boosted_civics`
    /// arrive already-fired), and until then the chase stays open.
    pub(crate) fn boost_progress(&self, pid: usize, b: &crate::rules::BoostSpec) -> (i64, i64) {
        let p = &self.players[pid];
        let n = b.count;
        let cities: Vec<&City> = self.cities.values().filter(|c| c.owner == pid).collect();
        let counter = |key: &str| p.counters.get(key).copied().unwrap_or(0);
        let flag = |met: bool| (i64::from(met), 1);
        let trig = b.trigger.as_str();
        match trig {
            "kills" | "improvements" | "camps" | "captures" | "barbs_killed" | "received_dow"
            | "casus_belli" | "national_park" | "great_people" => (counter(trig), n),
            "artifacts" => (counter("great_work:artifact"), n),
            "cities" => (cities.len() as i64, n),
            "districts" => (
                cities.iter().map(|c| c.districts.len() as i64).sum::<i64>(),
                n,
            ),
            "specialty_districts" => (
                cities
                    .iter()
                    .flat_map(|c| c.districts.keys())
                    .map(|d| self.district_family(*d))
                    .filter(|family| {
                        self.rules
                            .districts
                            .get(family.as_str())
                            .is_some_and(|spec| spec.specialty)
                    })
                    .collect::<BTreeSet<Name>>()
                    .len() as i64,
                n,
            ),
            "pop" => (cities.iter().map(|c| c.pop as i64).max().unwrap_or(0), n),
            "total_pop" => (cities.iter().map(|c| c.pop as i64).sum::<i64>(), n),
            "units" => (
                self.units
                    .values()
                    .filter(|u| u.owner == pid && self.rules.units[u.kind].class == "military")
                    .count() as i64,
                n,
            ),
            "land_units" => (
                self.units
                    .values()
                    .filter(|u| {
                        let spec = &self.rules.units[u.kind];
                        u.owner == pid
                            && spec.class == "military"
                            && !matches!(spec.domain.as_deref(), Some("sea") | Some("air"))
                    })
                    .count() as i64,
                n,
            ),
            "corps" => (
                self.units
                    .values()
                    .filter(|u| u.owner == pid && u.formation >= 1)
                    .count() as i64,
                n,
            ),
            "armies" => (
                self.units
                    .values()
                    .filter(|u| u.owner == pid && u.formation >= 2)
                    .count() as i64,
                n,
            ),
            "coastal_city" => flag(cities.iter().any(|c| {
                self.nbrs(c.pos).iter().any(|nb| {
                    self.map
                        .get(*nb)
                        .map(|t| self.rules.is_water(t))
                        .unwrap_or(false)
                })
            })),
            "war" => flag(
                self.players
                    .iter()
                    .any(|o| o.id != pid && !o.is_barbarian && self.is_at_war(pid, o.id)),
            ),
            "alliances" => (
                p.alliances
                    .values()
                    .filter(|alliance| alliance.ends > self.turn)
                    .count() as i64,
                n,
            ),
            "alliance_level" => (
                p.alliances
                    .values()
                    .filter(|alliance| alliance.ends > self.turn)
                    .map(|alliance| alliance.level as i64)
                    .max()
                    .unwrap_or(i64::MIN),
                n,
            ),
            "pantheon" => flag(p.pantheon.is_some()),
            "religion" => flag(p.religion.is_some()),
            "religion_cities" => (
                p.religion
                    .as_deref()
                    .map(|religion| {
                        self.cities
                            .values()
                            .filter(|c| self.city_religion(c) == Some(religion))
                            .count() as i64
                    })
                    .unwrap_or(0),
                n,
            ),
            "trade_routes" => (
                self.routes
                    .iter()
                    .filter(|route| route.owner == pid && route.ends > self.turn)
                    .count() as i64,
                n,
            ),
            "wonders" => (
                cities.iter().map(|c| c.wonders.len() as i64).sum::<i64>(),
                n,
            ),
            "wonder_era" => (
                cities
                    .iter()
                    .flat_map(|c| c.wonders.keys())
                    .map(|wonder| self.wonder_era(wonder) as i64)
                    .max()
                    .unwrap_or(i64::MIN),
                n,
            ),
            "government_slots" => {
                let slots = self.gov_slots(pid);
                (
                    slots.military + slots.economic + slots.diplomatic + slots.wildcard,
                    n,
                )
            }
            "natural_wonder" => flag(!p.discovered_natural_wonders.is_empty()),
            "met_civ" => flag(self.players.iter().any(|o| {
                o.id != pid
                    && o.alive
                    && !o.is_barbarian
                    && !o.is_minor
                    && self
                        .cities
                        .values()
                        .any(|c| c.owner == o.id && p.explored.contains(&c.pos))
            })),
            "met_city_states" => (
                self.players
                    .iter()
                    .filter(|o| {
                        o.is_minor
                            && o.alive
                            && self
                                .cities
                                .values()
                                .any(|c| c.owner == o.id && p.explored.contains(&c.pos))
                    })
                    .count() as i64,
                n,
            ),
            "discover_continent" => {
                let home = self.home_continent(pid);
                flag(
                    home.is_some()
                        && p.explored.iter().any(|pos| {
                            self.map.get(*pos).is_some_and(|tile| {
                                tile.continent.is_some() && tile.continent != home
                            })
                        }),
                )
            }
            "airbase_foreign_continent" => {
                let home = self.home_continent(pid);
                let have = if home.is_some() {
                    self.owned_tiles_where(pid, |tile| {
                        tile.continent.is_some()
                            && tile.continent != home
                            && (tile.improvement.as_deref() == Some("airstrip")
                                || tile.district.is_some_and(|d| d.starts_with("aerodrome")))
                    })
                } else {
                    0
                };
                (have, 1)
            }
            _ => {
                if let Some(t) = trig.strip_prefix("units_of:") {
                    (
                        self.units
                            .values()
                            .filter(|u| u.owner == pid && u.kind == t)
                            .count() as i64,
                        n,
                    )
                } else if let Some(d) = trig.strip_prefix("district:") {
                    (
                        cities
                            .iter()
                            .flat_map(|c| c.districts.keys())
                            .filter(|have| self.district_family(**have) == d)
                            .count() as i64,
                        n,
                    )
                } else if let Some(bn) = trig.strip_prefix("building:") {
                    (
                        cities
                            .iter()
                            .filter(|c| c.buildings.iter().any(|x| x == bn))
                            .count() as i64,
                        n,
                    )
                } else if let Some(t) = trig.strip_prefix("tech:") {
                    flag(p.techs.contains(&Name::new(t)))
                } else if let Some(c) = trig.strip_prefix("civic:") {
                    flag(p.civics.contains(&Name::new(c)))
                } else if let Some(i) = trig.strip_prefix("improvement:") {
                    (
                        self.owned_tiles_where(pid, |tile| tile.improvement.as_deref() == Some(i)),
                        n,
                    )
                } else if let Some(i) = trig.strip_prefix("improvement_on_resource:") {
                    (
                        self.owned_tiles_where(pid, |tile| {
                            tile.improvement.as_deref() == Some(i) && tile.resource.is_some()
                        }),
                        n,
                    )
                } else if let Some(r) = trig.strip_prefix("improve_resource:") {
                    (
                        self.owned_tiles_where(pid, |tile| {
                            tile.resource.as_deref() == Some(r)
                                && tile.improvement.as_deref().is_some_and(|imp| {
                                    self.rules.resources[r].improvement == imp
                                        || self.rules.improvements.get(imp).is_some_and(|spec| {
                                            spec.resources.iter().any(|c| c == r)
                                        })
                                })
                        }),
                        1,
                    )
                } else if let Some(kind) = trig.strip_prefix("great_person_of:") {
                    (p.gp_claimed.get(kind).copied().unwrap_or(0), n)
                } else if trig.starts_with("kill_with:")
                    || trig.starts_with("kill_kind:")
                    || trig.starts_with("trained:")
                {
                    (counter(trig), n)
                } else if trig == "themed_buildings" {
                    let housed = self.housed_great_work_pieces(pid);
                    (
                        cities
                            .iter()
                            .map(|c| {
                                self.city_theming(
                                    pid,
                                    c.id,
                                    housed.get(&c.id).map(Vec::as_slice).unwrap_or(&[]),
                                )
                                .0 as i64
                            })
                            .sum::<i64>(),
                        n,
                    )
                } else if let Some(d) = trig.strip_prefix("district_appeal:") {
                    (
                        cities
                            .iter()
                            .flat_map(|c| c.districts.iter())
                            .filter(|(have, _)| self.district_family(**have) == d)
                            .map(|(_, pos)| self.tile_appeal(*pos) as i64)
                            .max()
                            .unwrap_or(i64::MIN),
                        n,
                    )
                } else if let Some(bn) = trig.strip_prefix("building_near_mountain:") {
                    let host = self
                        .rules
                        .buildings
                        .get(bn)
                        .and_then(|spec| spec.district)
                        .unwrap_or(crate::name!(""));
                    flag(cities.iter().any(|c| {
                        c.buildings.iter().any(|x| x == bn)
                            && c.districts.iter().any(|(have, pos)| {
                                self.district_family(*have) == host
                                    && self.nbrs(*pos).iter().any(|nb| {
                                        self.map.get(*nb).is_some_and(|t| t.terrain == "mountain")
                                    })
                            })
                    }))
                } else if let Some(spec) = trig.strip_prefix("unit_and_improve:") {
                    flag(spec.split_once(':').is_some_and(|(unit, resource)| {
                        self.units
                            .values()
                            .any(|u| u.owner == pid && u.kind == unit)
                            && self.owned_tiles_where(pid, |tile| {
                                tile.resource.as_deref() == Some(resource)
                                    && tile.improvement.as_deref().is_some_and(|imp| {
                                        self.rules.resources[resource].improvement == imp
                                    })
                            }) >= 1
                    }))
                } else {
                    (0, 1)
                }
            }
        }
    }

    /// A free technology can also finish the current research and give
    /// teammates a Eureka. Do not pay those effects again for a known node.
    pub(super) fn grant_free_technology(&mut self, pid: usize, node: Name) {
        let player = &mut self.players[pid];
        if !player.techs.insert(node) {
            return;
        }
        player.boosted_techs.remove(&node);
        if player.research.as_deref() == Some(node.as_str()) {
            player.research = None;
            player.research_progress = 0.0;
        }
        self.apply_tree_completion(pid, true, &node, true);
        self.share_team_technology_boost(pid, &node);
    }

    pub(super) fn complete_random_nodes(&mut self, pid: usize, amount: usize, technologies: bool) {
        for _ in 0..amount {
            let candidates: Vec<Name> = if technologies {
                self.rules
                    .techs
                    .keys()
                    .filter(|node| !self.players[pid].techs.contains(*node))
                    .cloned()
                    .collect()
            } else {
                self.rules
                    .civics
                    .keys()
                    .filter(|node| !self.players[pid].civics.contains(*node))
                    .cloned()
                    .collect()
            };
            if candidates.is_empty() {
                break;
            }
            let node = candidates[self.rng.below(candidates.len())];
            if technologies {
                self.grant_free_technology(pid, node);
            } else {
                let first = self.players[pid].civics.insert(node);
                self.players[pid].boosted_civics.remove(&node);
                if self.players[pid].civic.as_deref() == Some(node.as_str()) {
                    self.players[pid].civic = None;
                    self.players[pid].civic_progress = 0.0;
                }
                self.apply_tree_completion(pid, false, &node, first);
            }
        }
    }
}
