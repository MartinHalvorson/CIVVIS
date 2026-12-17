//! Claim and work a quoted first Horse pasture for Mongolia's native duel Keshigs.

use super::*;

fn horses() -> Name {
    crate::name!("horses")
}

fn pasture() -> Name {
    crate::name!("pasture")
}

const CLOSE_RESEARCH_TURNS: f64 = 4.0;
const CLOSE_BUILDER_TURNS: u32 = 2;

impl AdvancedAi {
    /// In Deity T9 civvis-t9-20261203T025757Z, Keshigs unlocked at t89
    /// with zero Horses. Aksu's plot menu quoted Horses at (17,14) for
    /// 75 Gold before the unlock, with a charged Builder a short walk
    /// away. We never bought the tile, and Australia declared on t111.
    /// This reads only the native Horse income and Keshig's rules. A
    /// pasture is not stock, and neither overrides native production menus.
    fn native_duel_keshig_needs_horses(&self, g: &Game, pid: usize) -> bool {
        let victory = &g.victory_conditions;
        if pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.game_speed != crate::setup::GameSpeed::Online
            || g.map_script != crate::setup::MapScript::Pangaea
            || !victory.domination
            || !victory.score
            || victory.science
            || victory.culture
            || victory.diplomatic
            || victory.religious
            || crate::mirror::modeled_major_player_count(g) != 2
            || self.active_victory_target(g) != Some(VictoryTarget::Domination)
            || !g.owns_civ_unique(pid, "Mongolia")
            || !g
                .observed_strategic_income_adjustments
                .get(&pid)
                .is_some_and(|income| income.contains_key(&horses()))
            || g.players.iter().any(|rival| {
                rival.id != pid
                    && rival.alive
                    && !rival.is_barbarian
                    && !rival.is_minor
                    && !rival.is_free_city
                    && g.is_at_war(pid, rival.id)
            })
        {
            return false;
        }
        let player = &g.players[pid];
        let stirrups = crate::name!("stirrups");
        if !player.techs.contains(&stirrups)
            && (player.research.as_deref() != Some(stirrups.as_str())
                || !g
                    .host_remaining_research_cost(pid, stirrups)
                    .is_some_and(|science| {
                        science <= CLOSE_RESEARCH_TURNS * Self::war_science_per_turn(g, pid)
                    }))
        {
            return false;
        }
        let keshig = crate::name!("keshig");
        let Some(spec) = g.rules.units.get(keshig.as_str()) else {
            return false;
        };
        spec.requires_resource == Some(horses())
            && spec.resource_cost > 0.0
            && g.strategic_stockpile(pid, horses()) < spec.resource_cost
            && g.strategic_resource_rate(pid, horses().as_str()) <= 0.0
            && !g.unit_is_obsolete(pid, keshig)
    }

    fn native_duel_horse_plot(g: &Game, pos: Pos) -> bool {
        g.host_observed.contains(&pos)
            && g.map.get(pos).is_some_and(|tile| {
                tile.resource == Some(horses())
                    && !tile.flooded
                    && !tile.submerged
                    && !g.rules.is_water(tile)
                    && g.rules.is_passable(tile)
            })
    }

    fn native_duel_owned_pasture_job(g: &Game, pid: usize, pos: Pos) -> bool {
        let tile = &g.map.tiles[&pos];
        match tile.improvement {
            Some(improvement) => {
                improvement == pasture() && g.repairable_improvement_owner(pos) == Some(pid)
            }
            None => !g
                .valid_improvements_among(pid, pos, Some(&[pasture()]))
                .is_empty(),
        }
    }

    /// Match a reachable job to one Builder. Only paths of at most three
    /// movement allowances are considered (this turn and the next two).
    fn native_duel_pasture_builder(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
    ) -> Option<(u32, usize, u32)> {
        let reach = self.barbarian_reach(g, pid, pos, 8);
        g.player_unit_ids(pid)
            .into_iter()
            .filter_map(|uid| {
                let unit = &g.units[&uid];
                if unit.kind != "builder"
                    || unit.charges <= 0
                    || unit.linked_to.is_some()
                    || self.builder_support.contains_key(&uid)
                    || g.wdist_capped(unit.pos, pos, 8) > 8
                    || !self.civilian_safe_at(g, pid, uid, pos, &reach)
                {
                    return None;
                }
                if unit.pos == pos {
                    return Some((0, 0, uid));
                }
                let path = g.route_preview(uid, pos)?;
                let &(end, arrival) = path.last()?;
                if end != pos
                    || arrival > CLOSE_BUILDER_TURNS
                    || !path
                        .iter()
                        .all(|(step, _)| self.civilian_safe_at(g, pid, uid, *step, &reach))
                {
                    return None;
                }
                Some((arrival, path.len(), uid))
            })
            .min()
    }

    pub(super) fn native_duel_keshig_pasture_purchase(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        reserve: f64,
    ) -> bool {
        if g.host_plot_purchases.is_empty() || !self.native_duel_keshig_needs_horses(g, pid) {
            return false;
        }
        let cities = g.player_city_ids(pid);
        // Border growth or a previous buy may already have secured the job.
        // A second purchase does not speed up a charged Builder.
        if cities.iter().any(|cid| {
            g.cities[cid].owned_tiles.iter().any(|&pos| {
                Self::native_duel_horse_plot(g, pos)
                    && Self::native_duel_owned_pasture_job(g, pid, pos)
            })
        }) {
            return false;
        }
        let keep = self
            .pasture_tile_reserve(g, pid, plan, reserve)
            .max(self.watched_capital_defender_reserve(g, pid));
        let spendable = g.players[pid].gold - keep;
        let mut candidates = Vec::new();
        for cid in cities {
            let Some(quotes) = g.host_plot_purchases.get(&cid) else {
                continue;
            };
            for quote in quotes {
                let pos = quote.pos;
                if quote.gold <= 0.0
                    || quote.gold > spendable + f64::EPSILON
                    || !Self::native_duel_horse_plot(g, pos)
                    || g.map.tiles[&pos].improvement.is_some()
                {
                    continue;
                }
                let Some(cost) = g.plot_purchase_cost(pid, cid, pos) else {
                    continue;
                };
                if let Some((turns, steps, _)) = self.native_duel_pasture_builder(g, pid, pos) {
                    candidates.push((turns, steps, cost, cid, pos));
                }
            }
        }
        candidates.sort_by_shared(|a, b| {
            a.0.cmp(&b.0)
                .then(a.1.cmp(&b.1))
                .then(a.2.total_cmp(&b.2))
                .then(a.3.cmp(&b.3))
                .then(a.4.cmp(&b.4))
        });
        for (_, _, cost, city, pos) in candidates {
            let action = Action::BuyPlot { city, pos, cost };
            // Only this shortlist needs a post-purchase terrain check. Reuse
            // the actual improvement rule rather than guess at a plot feature.
            let mut bought = g.speculative_clone();
            if bought.apply(pid, &action).is_err()
                || !Self::native_duel_owned_pasture_job(&bought, pid, pos)
            {
                continue;
            }
            if g.apply(pid, &action).is_ok() {
                think!(self.journal(), Economy, Decision,
                    "A quoted Horse pasture gives the Keshig a supply route";
                    "{cost:.0} Gold at {pos:?}, keeping {keep:.0} for upkeep and defense"; pos);
                return true;
            }
        }
        false
    }

    /// The treasury the pasture tile leaves: the army's upkeep floor and the
    /// threatened city's defender, never more than `reserve`.
    fn pasture_tile_reserve(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        reserve: f64,
    ) -> f64 {
        let upkeep = super::gold_and_cards::upgrade_floor_from(0.0, g.unit_gold_maintenance(pid));
        self.reserve_for_the_threatened_city(g, pid, plan, upkeep)
            .min(reserve)
    }

    /// Send the nearest safe Builder. A Builder can walk onto neutral land,
    /// but cannot spend a charge until an observation confirms the purchase.
    /// The old quote still present on this clone marks an unconfirmed buy.
    pub(super) fn native_duel_keshig_pasture_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        if !self.native_duel_keshig_needs_horses(g, pid) {
            return None;
        }
        let current = g.units.get(&uid)?.pos;
        let best = g
            .player_city_ids(pid)
            .into_iter()
            .flat_map(|cid| g.cities[&cid].owned_tiles.iter().copied())
            .filter(|&pos| {
                Self::native_duel_horse_plot(g, pos)
                    && Self::native_duel_owned_pasture_job(g, pid, pos)
            })
            .filter_map(|pos| {
                let (turns, steps, builder) = self.native_duel_pasture_builder(g, pid, pos)?;
                Some((turns, steps, builder, pos))
            })
            .min();
        let (_, _, builder, pos) = best?;
        if builder != uid {
            return None;
        }
        let acted = if current == pos {
            if g.host_plot_purchases
                .values()
                .flatten()
                .any(|q| q.pos == pos)
            {
                return Some(false);
            }
            let action = if g.map.tiles[&pos].pillaged {
                Action::RepairImprovement { unit: uid }
            } else {
                Action::Improve {
                    unit: uid,
                    improvement: pasture(),
                }
            };
            g.apply(pid, &action).is_ok()
        } else {
            g.route_step(uid, pos, 0)
                .filter(|&step| g.can_move(uid, step))
                .is_some_and(|step| self.base.path_move(g, pid, uid, step))
        };
        if acted {
            if current == pos {
                self.builder_targets.remove(&uid);
            } else {
                self.builder_targets.insert(uid, pos);
            }
        }
        acted.then_some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{HostPlotPurchaseEntry, HostResearchQuote, VictoryConditions};
    use crate::setup::{GameSpeed, MapScript};
    use std::sync::Arc;

    const DEPOSIT: Pos = (16, 10);

    fn native_board() -> (Game, AdvancedAi, StrategicPlan, u32, u32) {
        let mut g = Game::new(2, 40, 26, 81_407, 250, 0);
        for pid in 0..2 {
            for unit in g.player_unit_ids(pid) {
                g.remove_unit(unit);
            }
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.resource = None;
        }
        g.current = 0;
        g.turn = 88;
        g.map_script = MapScript::Pangaea;
        g.game_speed = GameSpeed::Online;
        g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
        g.players[0].civ = "Mongolia".to_string();
        g.players[0].gold = 153.0;
        g.players[0].techs.insert(crate::name!("animal_husbandry"));
        g.players[0].research = Some("stirrups".to_string());
        g.host_research_quotes = Arc::new(BTreeMap::from([(
            0,
            BTreeMap::from([(
                crate::name!("stirrups"),
                HostResearchQuote {
                    cost: Some(150.0),
                    progress: Some(149.0),
                },
            )]),
        )]));
        let city = g.found_city_for(0, (14, 10), None);
        let builder = g.spawn_test_unit("builder", 0, (15, 10));
        g.units.get_mut(&builder).unwrap().charges = 1;
        g.map.tiles.get_mut(&DEPOSIT).unwrap().resource = Some(horses());
        g.players[0].explored.insert(DEPOSIT);
        g.host_observed = Arc::new(g.wdisk((14, 10), 3).into_iter().collect());
        g.observed_strategic_income_adjustments =
            Arc::new(BTreeMap::from([(0, BTreeMap::from([(horses(), 0.0)]))]));
        g.host_plot_purchases = Arc::new(BTreeMap::from([(
            city,
            vec![HostPlotPurchaseEntry {
                pos: DEPOSIT,
                gold: 75.0,
                can_have_acropolis: None,
            }],
        )]));
        let ai = AdvancedAi::targeting(VictoryTarget::Domination);
        let plan = StrategicPlan {
            strategy: GrandStrategy::Expansion,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 4,
            assessed_turn: g.turn,
            rush: false,
        };
        (g, ai, plan, city, builder)
    }

    #[test]
    fn quoted_pasture_precedes_unlock_and_waits_for_ownership_before_improving() {
        let (mut g, mut ai, plan, city, builder) = native_board();
        assert!(ai.native_duel_keshig_pasture_purchase(&mut g, 0, &plan, 400.0));
        assert_eq!(g.players[0].gold, 78.0);
        assert_eq!(g.map.tiles[&DEPOSIT].owner_city, Some(city));
        assert_eq!(g.strategic_stockpile(0, horses()), 0.0);
        assert_eq!(g.strategic_resource_rate(0, horses().as_str()), 0.0);
        // The nearby Builder can move toward neutral land even while the
        // written purchase waits for acknowledgement.
        assert_eq!(
            ai.native_duel_keshig_pasture_step(&mut g, 0, builder),
            Some(true)
        );
        assert_eq!(g.units[&builder].pos, DEPOSIT);
        assert_eq!(
            ai.native_duel_keshig_pasture_step(&mut g, 0, builder),
            Some(false)
        );
        assert_eq!(g.map.tiles[&DEPOSIT].improvement, None);
        Arc::make_mut(&mut g.host_plot_purchases).clear();
        g.units.get_mut(&builder).unwrap().moves_left = 2.0;
        assert_eq!(
            ai.native_duel_keshig_pasture_step(&mut g, 0, builder),
            Some(true)
        );
        assert_eq!(g.map.tiles[&DEPOSIT].improvement, Some(pasture()));
        assert!(g.strategic_resource_rate(0, horses().as_str()) > 0.0);
        assert_eq!(g.strategic_stockpile(0, horses()), 0.0);
    }

    #[test]
    fn a_quote_without_a_live_builder_is_not_a_plan() {
        for missing in [
            "quote",
            "duplicate",
            "builder",
            "funds",
            "research",
            "income",
            "lobby",
        ] {
            let (mut g, ai, plan, city, builder) = native_board();
            match missing {
                "quote" => Arc::make_mut(&mut g.host_plot_purchases).clear(),
                "duplicate" => {
                    let quotes = Arc::make_mut(&mut g.host_plot_purchases)
                        .get_mut(&city)
                        .unwrap();
                    quotes.push(quotes[0]);
                }
                "builder" => g.remove_unit(builder),
                "funds" => g.players[0].gold = 74.0,
                "research" => Arc::make_mut(&mut g.host_research_quotes).clear(),
                "income" => Arc::make_mut(&mut g.observed_strategic_income_adjustments).clear(),
                "lobby" => g.victory_conditions.science = true,
                _ => unreachable!(),
            }
            assert!(
                !ai.native_duel_keshig_pasture_purchase(&mut g, 0, &plan, 400.0),
                "{missing}"
            );
            assert!(g.map.tiles[&DEPOSIT].owner_city.is_none(), "{missing}");
        }
    }
}
