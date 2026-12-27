//! `commanders-lead-the-frontline`: keep era-matched Great Generals, Great
//! Admirals, and Comandante Generals actively leading the frontline army or
//! fleet (`+5` Combat Strength and `+1` Movement within 2 tiles, enabling
//! Siege units to move and fire on the same turn!) instead of immediately
//! retiring on turn 1.
//!
//! **Why (general Civ VI tournament mastery + `src/ai/commanders.rs` audit).**
//! - Stock `BasicAi::commander_step` (`src/ai/commanders.rs:15`) immediately
//!   walks every recruited Great General, Great Admiral, and Comandante
//!   General to a retirement hex and retires them — throwing away one of the
//!   strongest combat multipliers in Civilization VI (`+5` Combat Strength
//!   and `+1` Movement to every eligible unit within 2 tiles, permanently!).
//! - In Civilization VI, `+1` Movement from a Great General lets 2-move Siege
//!   units (Catapults, Trebuchets, Bombards, Artillery) step into range and
//!   fire on the **same turn** without taking a free turn of city fire first.
//! - Meanwhile, **obsolete** commanders (whose `[era, era + 1]` aura no longer
//!   covers any friendly unit), **duplicate** commanders sharing the same
//!   `(domain, era)` band, and **peacetime economic** Admirals/Generals
//!   (permanent Trade Route, Luxury, Strategic Resource, or City-State
//!   Suzerainty deeds when at peace with no war staged) should STILL retire to
//!   collect their deeds.
//!
//! **The rule (100% Civ VI tournament-legal, FOW-clean, all lanes).**
//! - Hooks via a zero-deletion match guard in `src/ai/advanced/units.rs`
//!   ahead of the default `self.base.commander_step(g, pid, uid)` arm.
//! - Keeps one active commander per `(domain, era)` band leading the densest
//!   frontline cluster of era-matched combat units (weighting Siege units
//!   2.4x, preferring escorted military tiles), and delegates obsolete,
//!   duplicate, or peacetime-economic commanders to `self.base.commander_step`
//!   to collect their retirement deeds.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;
use crate::game::{GreatCommander, Leads};
use crate::rules::GreatPersonErrand;

/// Commander aura radius in Civ VI Gathering Storm (`great_commanders.rs`).
const COMMANDER_AURA_RADIUS: i32 = 2;

impl AdvancedAi {
    fn commander_record(g: &Game, uid: u32) -> Option<GreatCommander> {
        g.great_commanders
            .iter()
            .find(|c| c.unit == Some(uid))
            .copied()
    }

    fn unit_helped_by_leads(g: &Game, leads: Leads, u: &crate::game::Unit) -> bool {
        if u.kind == "giant_death_robot" {
            return false;
        }
        let spec = &g.rules.units[u.kind];
        if spec.class != "military" {
            return false;
        }
        let domain = spec.domain.as_deref();
        if domain == Some("air") {
            return false;
        }
        match leads {
            Leads::Land(era) => {
                domain.is_none() && (era..=era + 1).contains(&g.unit_era(u.kind.as_str()))
            }
            Leads::Sea(era) => {
                domain == Some("sea") && (era..=era + 1).contains(&g.unit_era(u.kind.as_str()))
            }
            Leads::EveryLandUnit => domain.is_none(),
        }
    }

    fn commander_has_economic_peacetime_deed(g: &Game, uid: u32) -> bool {
        let Some(person_id) = g.commander_person(uid) else {
            return false;
        };
        let Some(person) = g.rules.great_people.get(person_id) else {
            return false;
        };
        if person.effects.contains_key("trade_capacity")
            || person.effects.contains_key("plot_luxury")
            || person.effects.contains_key("coal")
            || person.effects.contains_key("oil")
            || person.effects.contains_key("envoys")
        {
            return true;
        }
        person
            .gifts
            .as_deref()
            .is_some_and(|gifts| gifts.errand == Some(GreatPersonErrand::BecomeSuzerain))
    }

    /// Whether `uid` should stay on the field leading our army/fleet rather
    /// than retiring immediately.
    pub(super) fn commander_should_lead(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        plan: &StrategicPlan,
        eligible: &[u32],
    ) -> bool {
        let Some(commander) = Self::commander_record(g, uid) else {
            return false;
        };
        if eligible.is_empty() {
            return false;
        }
        // Two Great Generals of the same era (or two Comandante Generals) do
        // not stack their passive +5 CS aura on the same front. Keep the
        // lowest-id commander on active duty and let duplicates retire for
        // their deed.
        let has_senior_duplicate = g.great_commanders.iter().any(|other| {
            other.owner == pid
                && other.leads == commander.leads
                && other.unit.is_some_and(|oid| oid < uid)
        });
        if has_senior_duplicate {
            return false;
        }

        let at_war = g.at_war_with_a_major(pid);
        let war_posture = at_war
            || plan.strategy == GrandStrategy::Conquest
            || plan.target_player.is_some()
            || plan.threatened_city.is_some();
        let has_siege = eligible
            .iter()
            .any(|id| g.rules.units[g.units[id].kind].siege);

        if !war_posture {
            if Self::commander_has_economic_peacetime_deed(g, uid) {
                return false;
            }
            if eligible.len() < 3 && !has_siege {
                return false;
            }
        } else if eligible.len() < 2 && !has_siege {
            return false;
        }
        true
    }

    fn commander_frontline_focal(g: &Game, pid: usize, plan: &StrategicPlan) -> Option<Pos> {
        if let Some(cid) = plan.target_city {
            if let Some(city) = g.cities.get(&cid) {
                return Some(city.pos);
            }
        }
        if let Some(cid) = plan.threatened_city {
            if let Some(city) = g.cities.get(&cid) {
                return Some(city.pos);
            }
        }
        let visible = g.player_vision_frame(pid);
        g.units
            .values()
            .filter(|u| {
                u.owner != pid
                    && g.players[u.owner].alive
                    && g.is_at_war(pid, u.owner)
                    && g.rules.units[u.kind].class == "military"
                    && g.sees(&visible, u.pos)
                    && g.unit_visible_to(u.id, pid)
            })
            .map(|u| u.pos)
            .min()
    }

    fn commander_anchor_score(
        g: &Game,
        pid: usize,
        from: Pos,
        anchor: Pos,
        eligible: &[u32],
        focal: Option<Pos>,
    ) -> f64 {
        let mut score = 0.0_f64;
        let mut escorted = false;
        for &eid in eligible {
            let u = &g.units[&eid];
            let d = g.wdist(anchor, u.pos);
            if d <= COMMANDER_AURA_RADIUS {
                let spec = &g.rules.units[u.kind];
                let mut w = 10.0;
                if spec.siege {
                    w *= 2.4;
                }
                if u.hp >= 60 {
                    w *= 1.35;
                }
                if focal.is_some_and(|f| g.wdist(u.pos, f) <= 5) {
                    w += 5.0;
                }
                score += w;
                if d == 0 && u.hp >= 50 {
                    escorted = true;
                }
            }
        }
        if escorted {
            score += 8.0;
        }
        // Mildly prefer hexes that also hold a friendly city center if sea/land matches.
        if g.city_at(anchor)
            .is_some_and(|cid| g.cities.get(&cid).is_some_and(|c| c.owner == pid))
        {
            score += 2.0;
        }
        score - 0.5 * g.wdist(from, anchor) as f64
    }

    /// Lead the frontline army/fleet when this commander's passive aura is
    /// actively valuable; otherwise fall through to `BasicAi::commander_step`
    /// to collect its retirement deed.
    pub(super) fn commander_frontline_step(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.commanders_lead_the_frontline
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
        {
            return self.base.commander_step(g, pid, uid);
        }
        let Some(commander) = Self::commander_record(g, uid) else {
            return self.base.commander_step(g, pid, uid);
        };
        let eligible: Vec<u32> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|id| {
                g.units
                    .get(id)
                    .is_some_and(|u| Self::unit_helped_by_leads(g, commander.leads, u))
            })
            .collect();

        if !self.commander_should_lead(g, pid, uid, plan, &eligible) {
            return self.base.commander_step(g, pid, uid);
        }

        let Some(from) = g.units.get(&uid).map(|u| u.pos) else {
            return false;
        };
        let focal = Self::commander_frontline_focal(g, pid, plan);
        let mut candidates: BTreeSet<Pos> = eligible.iter().map(|id| g.units[id].pos).collect();
        candidates.insert(from);

        let mut best: Option<(f64, Pos)> = None;
        for anchor in candidates {
            // Skip tiles occupied by another friendly civilian (cannot stack civilians).
            if anchor != from
                && g.unit_ids_at(anchor).iter().any(|other| {
                    g.units[other].owner == pid
                        && g.rules.units[g.units[other].kind].class != "military"
                })
            {
                continue;
            }
            let sc = Self::commander_anchor_score(g, pid, from, anchor, &eligible, focal);
            if best.as_ref().is_none_or(|(best_sc, best_pos)| {
                sc.total_cmp(best_sc)
                    .then_with(|| best_pos.cmp(&anchor))
                    .is_gt()
            }) {
                best = Some((sc, anchor));
            }
        }
        let Some((best_score, target)) = best else {
            return false;
        };
        if target == from {
            // Stand ground with the frontline cluster and keep the aura alive.
            return false;
        }
        let here_score = Self::commander_anchor_score(g, pid, from, from, &eligible, focal);
        let escorted_here = g.unit_ids_at(from).iter().any(|other| {
            g.units[other].owner == pid && g.rules.units[g.units[other].kind].class == "military"
        });
        if escorted_here && here_score >= best_score * 0.90 {
            return false;
        }
        let Some(step) = g.route_step(uid, target, 0) else {
            return false;
        };
        g.apply(
            pid,
            &Action::Move {
                unit: uid,
                to: step,
            },
        )
        .is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn general_frontline_fixture() -> (Game, u32, Pos, Pos) {
        let mut g = Game::new_full(2, 24, 16, 97_506, 200, 0, false);
        g.units.clear();
        g.turn = 80;
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
        }
        let cap_pos = crate::hex::offset_to_axial(6, 8);
        let enemy_pos = crate::hex::offset_to_axial(16, 8);
        g.found_city_for(0, cap_pos, None);
        g.found_city_for(1, enemy_pos, None);
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();

        // Spawn two Classical/Medieval frontline units 3 hexes toward the enemy.
        let front_pos = crate::hex::offset_to_axial(9, 8);
        g.spawn_unit("swordsman", 0, front_pos);
        g.spawn_unit("catapult", 0, crate::hex::offset_to_axial(9, 7));

        // Put Sun Tzu or Boudica / Classical Great General at the capital.
        let general_id = g
            .rules
            .great_people
            .iter()
            .find_map(|(id, spec)| (spec.kind == "general" && spec.era == 1).then_some(*id))
            .expect("classical great general in rules");
        let gen_uid = g.spawn_unit("great_general", 0, cap_pos);
        g.units.get_mut(&gen_uid).unwrap().charges = 1;
        Arc::make_mut(&mut g.great_commanders).push(GreatCommander {
            owner: 0,
            pos: cap_pos,
            leads: Leads::Land(1),
            unit: Some(gen_uid),
            person: Some(general_id),
        });
        g.board_written();
        (g, gen_uid, cap_pos, front_pos)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().commanders_lead_the_frontline);
        assert!(!AdvancedAi::legacy().commanders_lead_the_frontline);
        let mut ai = AdvancedAi::new();
        ai.enable_commanders_lead_the_frontline();
        assert!(ai.commanders_lead_the_frontline);
        ai.disable_commanders_lead_the_frontline();
        assert!(!ai.commanders_lead_the_frontline);
    }

    #[test]
    fn active_era_general_marches_to_frontline_instead_of_retiring_at_war() {
        let (mut g, gen_uid, cap_pos, front_pos) = general_frontline_fixture();
        let mut on = AdvancedAi::targeting(VictoryTarget::Domination);
        on.enable_commanders_lead_the_frontline();
        let plan = on.assess(&g, 0);

        let acted = on.commander_frontline_step(&mut g, 0, gen_uid, &plan);
        assert!(
            acted,
            "era-matched Great General should march toward the active frontline"
        );
        assert!(
            g.units.contains_key(&gen_uid),
            "era-matched Great General must NOT retire on turn 1 while leading a wartime army"
        );
        let new_pos = g.units[&gen_uid].pos;
        assert!(
            g.wdist(new_pos, front_pos) < g.wdist(cap_pos, front_pos),
            "Great General moved closer to frontline ({cap_pos:?} -> {new_pos:?}, target {front_pos:?})"
        );
    }

    #[test]
    fn obsolete_general_falls_through_to_retire_for_deed() {
        let (mut g, gen_uid, _, _) = general_frontline_fixture();
        // Replace Classical units with Modern Tanks so Classical General (Leads::Land(1))
        // has zero era-matched units left and should retire for its deed.
        let military: Vec<u32> = g
            .units
            .values()
            .filter(|u| u.owner == 0 && u.id != gen_uid)
            .map(|u| u.id)
            .collect();
        for id in military {
            g.remove_unit(id);
        }
        g.spawn_unit("tank", 0, crate::hex::offset_to_axial(9, 8));
        g.board_written();

        let mut on = AdvancedAi::targeting(VictoryTarget::Domination);
        on.enable_commanders_lead_the_frontline();
        let plan = on.assess(&g, 0);
        let eligible: Vec<u32> = g
            .player_unit_ids(0)
            .into_iter()
            .filter(|id| AdvancedAi::unit_helped_by_leads(&g, Leads::Land(1), &g.units[id]))
            .collect();
        assert!(
            eligible.is_empty(),
            "Classical Great General has no eligible era-matched units with only Tanks"
        );
        assert!(
            !on.commander_should_lead(&g, 0, gen_uid, &plan, &eligible),
            "obsolete Great General should yield to retirement"
        );
    }
}
