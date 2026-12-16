//! Keep and spend one native Archer upgrade bill when a major threatens the original capital.

use super::*;

const CAPITAL_WATCH_RANGE: i32 = 6;
const CAPITAL_SIEGE_RANGE: i32 = 5;
const CAPITAL_TAKER_RANGE: i32 = 3;
const CAPITAL_ARCHER_RESERVE_RANGE: i32 = 4;
const CAPITAL_HOSTILE_POWER_RATIO: f64 = 1.35;
const CAPITAL_SIEGE_STRENGTH: f64 = 40.0;
/// Protect the bill on the same native quote that can select the research.
pub(super) const NATIVE_DUEL_RANGED_RESEARCH_TURNS: f64 = 4.0;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum CapitalCrossbowThreat {
    HoldBill,
    Siege,
    FieldArmy,
}

impl AdvancedAi {
    pub(super) fn native_duel_archer_kind(g: &Game, pid: usize) -> Name {
        g.player_unit_replacement(pid, crate::name!("archer"))
    }

    /// A rival column on the ground we can see, not a global power ratio on
    /// its own. Two advanced takers are enough to save a bill. A gun and a
    /// nearer taker can spend it at war. In the native Deity duel, a tougher
    /// taker with close ranged support can also spend it during unfriendly
    /// peace. Suleiman t81 had that pair outside Istanbul and six legal
    /// Archer upgrades, but the first was on t82 and the capital fell t83.
    pub(super) fn native_capital_crossbow_watch(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<(u32, CapitalCrossbowThreat)> {
        let v = &g.victory_conditions;
        if pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.game_speed != crate::setup::GameSpeed::Online
            || !v.domination
            || !v.score
            || v.science
            || v.culture
            || v.diplomatic
            || v.religious
            || crate::mirror::modeled_major_player_count(g) != 2
            || self.active_victory_target(g) != Some(VictoryTarget::Domination)
            || g.are_friends(pid, 1)
            || g.are_allied(pid, 1)
        {
            return None;
        }
        let cid = Self::capital_watch_city(g, pid)?;
        let c = &g.cities[&cid];
        if c.hp <= 0 {
            return None;
        }
        let mut takers = 0;
        let mut close_taker = false;
        let mut close_taker_strength: f64 = 0.0;
        let mut siege = false;
        let mut close_ranged = false;
        for unit in g.units.values().filter(|u| {
            u.owner == 1 && u.hp >= 45 && g.host_observed.contains(&u.pos) && !g.is_embarked(u)
        }) {
            let dist = g.wdist_capped(c.pos, unit.pos, CAPITAL_WATCH_RANGE);
            if dist > CAPITAL_WATCH_RANGE {
                continue;
            }
            let spec = &g.rules.units[unit.kind];
            if spec.class != "military"
                || spec.promotion_class == "recon"
                || !matches!(spec.domain.as_deref(), None | Some("land"))
            {
                continue;
            }
            if spec.siege {
                siege |=
                    dist <= CAPITAL_SIEGE_RANGE && spec.bombard_strength >= CAPITAL_SIEGE_STRENGTH;
            } else if spec.strength >= CAPITAL_SIEGE_STRENGTH && spec.is_melee_capable() {
                takers += 1;
                if dist <= CAPITAL_TAKER_RANGE {
                    close_taker = true;
                    close_taker_strength = close_taker_strength.max(spec.strength);
                }
            } else if dist <= CAPITAL_TAKER_RANGE
                && spec.ranged_attack_strength() >= CAPITAL_SIEGE_STRENGTH
            {
                close_ranged = true;
            }
        }
        let dangerous_siege = siege && close_taker;
        let own_power = g.military_power(pid).max(1.0);
        let rival_power = g.military_power(1);
        if (close_ranged || siege)
            && close_taker_strength > g.city_strength(cid)
            && c.wall_hp > 0
            && rival_power >= own_power
            && !g.is_at_war(pid, 1)
            && g.difficulty == "deity"
            && g.map_script == crate::setup::MapScript::Pangaea
            && g.players[1]
                .observed_diplomatic_state
                .get(&pid)
                .is_some_and(|s| matches!(s.as_str(), "UNFRIENDLY" | "DENOUNCED"))
            && !Self::native_capital_has_ready_crossbow(g, pid, cid)
        {
            return Some((cid, CapitalCrossbowThreat::FieldArmy));
        }
        if rival_power < CAPITAL_HOSTILE_POWER_RATIO * own_power {
            return None;
        }
        if dangerous_siege {
            Some((cid, CapitalCrossbowThreat::Siege))
        } else {
            (takers >= 2).then_some((cid, CapitalCrossbowThreat::HoldBill))
        }
    }

    fn native_capital_has_ready_crossbow(g: &Game, pid: usize, cid: u32) -> bool {
        let kind = g.player_unit_replacement(pid, crate::name!("crossbowman"));
        let center = g.cities[&cid].pos;
        g.units.values().any(|u| {
            u.owner == pid
                && u.kind == kind
                && u.hp >= 60
                && g.wdist_capped(center, u.pos, CAPITAL_ARCHER_RESERVE_RANGE)
                    <= CAPITAL_ARCHER_RESERVE_RANGE
        })
    }

    /// In native Genghis duel 20261203T014133Z, t78 spent 70 Gold on a hill. Machinery was
    /// already the active, boosted technology. From t81 the native Archers
    /// said 125 Gold and nothing but insufficient Gold. Price one successor,
    /// not a whole defense program, and leave actual legality to the host.
    pub(super) fn native_capital_crossbow_reserve(&self, g: &Game, pid: usize) -> f64 {
        self.native_capital_crossbow_bill(g, pid).unwrap_or(0.0)
    }

    /// A routine modernization may spend above the held bill, or use the
    /// bill on its own local Archer. The normal upgrade floor still applies.
    pub(super) fn native_capital_crossbow_allows_upgrade(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        target: Name,
        held: f64,
        floor: f64,
    ) -> bool {
        if held <= 0.0 {
            return true;
        }
        let Some((_, gold, _)) = g.unit_gold_upgrade_offer(pid, uid) else {
            return false;
        };
        let unit = &g.units[&uid];
        if target == g.player_unit_replacement(pid, crate::name!("crossbowman"))
            && unit.kind == Self::native_duel_archer_kind(g, pid)
            && unit.hp >= 60
            && Self::capital_watch_city(g, pid).is_some_and(|cid| {
                g.wdist_capped(g.cities[&cid].pos, unit.pos, CAPITAL_ARCHER_RESERVE_RANGE)
                    <= CAPITAL_ARCHER_RESERVE_RANGE
            })
        {
            return true;
        }
        g.players[pid].gold - gold >= floor + held
    }

    fn native_capital_crossbow_bill(&self, g: &Game, pid: usize) -> Option<f64> {
        let income = g.players[pid].gold_per_turn;
        if !income.is_finite() || income <= 0.0 {
            return None;
        }
        let (cid, _) = self.native_capital_crossbow_watch(g, pid)?;
        let from = Self::native_duel_archer_kind(g, pid);
        let to = g.player_unit_replacement(pid, crate::name!("crossbowman"));
        let spec = &g.rules.units[to];
        let tech = Name::new(spec.tech.as_deref()?);
        let player = &g.players[pid];
        let unlocked = player.techs.contains(&tech);
        if !unlocked {
            if player.research.as_deref() != Some(tech.as_str()) {
                return None;
            }
            let turns = (g.host_remaining_research_cost(pid, tech)?
                / Self::war_science_per_turn(g, pid))
            .ceil()
            .max(1.0);
            if turns > NATIVE_DUEL_RANGED_RESEARCH_TURNS
                || turns >= f64::from(g.max_turns.saturating_sub(g.turn))
            {
                return None;
            }
        }
        Self::capital_archer_upgrade_price(g, pid, cid, from, to, unlocked)
    }

    /// Athens spent 60 Gold on a production tile while learning the last
    /// prerequisite for Machinery. The first upgrade then missed the siege
    /// by 11 Gold. Protect one bill from tile purchases while the existing
    /// peacetime upgrade plan is within twelve Online turns of the unlock.
    pub(super) fn outgunned_archer_tile_reserve(&self, g: &Game, pid: usize) -> f64 {
        let v = &g.victory_conditions;
        let tech = crate::name!("machinery");
        if !self.watched_capital_keeps_its_defender_gold
            || pid != crate::game::MIRRORED_SEAT
            || !v.science
            || v.diplomatic
            || v.religious
            || g.players[pid].techs.contains(&tech)
            || g.host_remaining_research_cost(pid, tech).is_none()
            || self.outgunned_peace_rival(g, pid).is_none()
            || self.outgunned_peace_writes_first(g, pid).is_some()
            || self.standing_army_upgrade_tech(g, pid) != Some(tech)
        {
            return 0.0;
        }
        let Some(cid) = Self::capital_watch_city(g, pid) else {
            return 0.0;
        };
        let from = Self::native_duel_archer_kind(g, pid);
        let to = g.player_unit_replacement(pid, crate::name!("crossbowman"));
        let Some(price) = Self::capital_archer_upgrade_price(g, pid, cid, from, to, false) else {
            return 0.0;
        };
        let turns = (Self::war_remaining_research_cost(g, pid, tech)
            / Self::war_science_per_turn(g, pid))
        .ceil();
        if turns > f64::from(g.standard_duration(24)) {
            return 0.0;
        }
        // Income earned before the unlock can still pay for part of the
        // upgrade. Do not count the last turn, which can arrive early on a boost.
        (price - g.players[pid].gold_per_turn.max(0.0) * (turns - 1.0).max(0.0)).max(0.0)
    }

    fn capital_archer_upgrade_price(
        g: &Game,
        pid: usize,
        cid: u32,
        from: Name,
        to: Name,
        unlocked: bool,
    ) -> Option<f64> {
        let center = g.cities[&cid].pos;
        let near = |u: &crate::game::Unit| {
            g.wdist_capped(center, u.pos, CAPITAL_ARCHER_RESERVE_RANGE)
                <= CAPITAL_ARCHER_RESERVE_RANGE
        };
        if Self::native_capital_has_ready_crossbow(g, pid, cid) {
            return None;
        }
        g.units
            .values()
            .filter(|u| {
                u.owner == pid
                    && u.kind == from
                    && u.hp >= 60
                    && near(u)
                    && !g.is_embarked(u)
                    && g.map
                        .get(u.pos)
                        .and_then(|tile| tile.owner_city)
                        .and_then(|id| g.cities.get(&id))
                        .is_some_and(|c| c.owner == pid)
            })
            .filter_map(|u| {
                if unlocked {
                    let quote = g.host_unit_facts.get(&u.id)?.upgrade.as_ref()?;
                    let resources = quote.resources.as_ref()?;
                    if quote.to != Some(to) || resources.resource.is_some() || resources.cost != 0.0
                    {
                        return None;
                    }
                    if quote.blocked.is_some()
                        && g.unit_gold_upgrade_detail(pid, u.id) != Err("not enough gold")
                    {
                        return None;
                    }
                    quote.cost
                } else {
                    let (gold, resources) =
                        g.unit_upgrade_price_in_formation(pid, from, to, u.formation)?;
                    (resources == 0.0).then_some(gold)
                }
            })
            .filter(|gold| gold.is_finite() && *gold > 0.0)
            .min_by(f64::total_cmp)
    }
}

#[cfg(test)]
mod field_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    const HOME: Pos = (14, 10);

    pub(super) fn board() -> (Game, AdvancedAi, StrategicPlan, u32, u32, [u32; 2]) {
        let mut g = Game::new_full(2, 40, 24, 314159, 250, 0, false);
        g.units.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
        }
        let capital = g.place_city(0, HOME, None);
        g.place_city(1, (26, 10), None);
        g.current = 0;
        g.game_speed = crate::setup::GameSpeed::Online;
        g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
        g.turn = 78;
        g.host_observed = Arc::new(g.wdisk(HOME, 8).into_iter().collect());
        Arc::make_mut(&mut g.observed_military_power).extend([(0, 290.0), (1, 441.0)]);
        Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            capital,
            crate::rules::Yields {
                science: 18.0,
                ..Default::default()
            },
        );
        g.players[0].gold = 90.0;
        g.players[0].gold_per_turn = 16.0;
        let tech = crate::name!("machinery");
        g.players[0].techs.remove(&tech);
        g.players[0].research = Some(tech.to_string());
        g.players[0].research_progress = 71.0;
        Arc::make_mut(&mut g.host_research_quotes)
            .entry(0)
            .or_default()
            .insert(
                tech,
                crate::game::HostResearchQuote {
                    cost: Some(120.0),
                    progress: Some(71.0),
                },
            );
        let own = [
            g.spawn_test_unit("archer", 0, HOME),
            g.spawn_test_unit("archer", 0, (15, 10)),
        ];
        let first = g.spawn_test_unit("man_at_arms", 1, (20, 10));
        let second = g.spawn_test_unit("man_at_arms", 1, (20, 9));
        let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
        ai.enable_gold_buys_the_production_tile();
        let plan = StrategicPlan {
            strategy: GrandStrategy::Expansion,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 10,
            assessed_turn: g.turn,
            rush: false,
        };
        (g, ai, plan, first, second, own)
    }

    #[test]
    fn the_tile_buyer_leaves_an_imminent_capital_upgrade_funded() {
        let (mut g, ai, plan, _, taker, _) = board();
        let capital = AdvancedAi::capital_watch_city(&g, 0).unwrap();
        let pos = g
            .wdisk(HOME, 3)
            .into_iter()
            .find(|pos| {
                g.plot_purchase_cost(0, capital, *pos)
                    .is_some_and(|cost| cost < 90.0)
            })
            .unwrap();
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = Some(crate::name!("forest"));
        tile.hills = true;
        assert_eq!(ai.native_capital_crossbow_reserve(&g, 0), 125.0);
        assert!(ai.production_tile_choice(&g, 0, &plan).is_none());
        let mut quiet = g.clone();
        quiet.remove_unit(taker);
        assert_eq!(ai.native_capital_crossbow_reserve(&quiet, 0), 0.0);
        assert_eq!(ai.production_tile_choice(&quiet, 0, &plan).unwrap().2, pos);
        let mut slow = g.clone();
        Arc::make_mut(&mut slow.host_research_quotes)
            .get_mut(&0)
            .unwrap()
            .get_mut(&crate::name!("machinery"))
            .unwrap()
            .progress = Some(0.0);
        assert_eq!(ai.native_capital_crossbow_reserve(&slow, 0), 0.0);
        g.players[0].gold = 500.0;
        assert_eq!(ai.production_tile_choice(&g, 0, &plan).unwrap().2, pos);
    }

    #[test]
    fn blocking_the_tile_does_not_displace_the_spend_into_a_routine_upgrade() {
        let (mut g, ai, _, _, second_taker, _) = board();
        let warrior = g.spawn_test_unit("warrior", 0, (14, 11));
        let iron = crate::name!("iron");
        g.players[0].techs.insert(crate::name!("iron_working"));
        g.players[0].strategic_resources.insert(iron, 20.0);
        Arc::make_mut(&mut g.host_unit_facts)
            .entry(warrior)
            .or_default()
            .upgrade = Some(crate::game::HostUnitUpgrade {
            to: Some(crate::name!("swordsman")),
            cost: Some(55.0),
            blocked: None,
            resources: Some(crate::game::HostUnitUpgradeResource {
                resource: Some(iron),
                cost: 10.0,
            }),
        });
        assert_eq!(g.unit_gold_upgrade_offer(0, warrior).unwrap().1, 55.0);
        assert_eq!(
            ai.modernize_army_preserving_air_wing(&mut g, 0, 30.0, 0.0),
            0
        );
        assert_eq!(g.players[0].gold, 90.0);
        let mut quiet = g.clone();
        quiet.remove_unit(second_taker);
        assert_eq!(
            ai.modernize_army_preserving_air_wing(&mut quiet, 0, 30.0, 0.0),
            1
        );
        assert_eq!(quiet.players[0].gold, 35.0);
        g.players[0].gold = 250.0;
        assert_eq!(
            ai.modernize_army_preserving_air_wing(&mut g, 0, 30.0, 0.0),
            1
        );
        assert_eq!(g.players[0].gold, 195.0);
    }

    #[test]
    fn a_funded_local_archer_can_upgrade_before_the_gun_fires() {
        let (mut g, ai, plan, taker, _, own) = board();
        let cid = AdvancedAi::capital_watch_city(&g, 0).unwrap();
        let c = g.cities.get_mut(&cid).unwrap();
        c.wall_hp = 100;
        c.last_attacked = 0;
        g.units.get_mut(&taker).unwrap().pos = (17, 10);
        let gun = g.spawn_test_unit("trebuchet", 1, (18, 10));
        g.turn = 82;
        g.at_war.insert((0, 1));
        g.players[0].research = None;
        g.players[0].techs.insert(crate::name!("machinery"));
        g.players[0].gold = 131.0;
        for uid in own {
            Arc::make_mut(&mut g.host_unit_facts)
                .entry(uid)
                .or_default()
                .upgrade = Some(crate::game::HostUnitUpgrade {
                to: Some(crate::name!("crossbowman")),
                cost: Some(125.0),
                blocked: None,
                resources: Some(crate::game::HostUnitUpgradeResource {
                    resource: None,
                    cost: 0.0,
                }),
            });
        }
        for case in 0..4 {
            let mut control = g.clone();
            match case {
                0 => control.remove_unit(gun),
                1 => {
                    Arc::make_mut(&mut control.host_observed).remove(&(18, 10));
                }
                2 => control.at_war.clear(),
                _ => {
                    for fact in Arc::make_mut(&mut control.host_unit_facts).values_mut() {
                        fact.upgrade.as_mut().unwrap().blocked =
                            Some("Not enough [ICON_Gold] Gold in treasury.".into());
                    }
                }
            }
            let mut ai = ai.clone();
            assert!(
                !ai.fund_native_duel_emergency_ranged_upgrade(&mut control, 0, &plan),
                "case {case}"
            );
        }
        let mut ai = ai;
        assert!(ai.fund_native_duel_emergency_ranged_upgrade(&mut g, 0, &plan));
        assert_eq!(g.units[&own[0]].kind, "crossbowman");
        assert_eq!(g.units[&own[1]].kind, "archer");
        assert_eq!(g.players[0].gold, 6.0);
    }
}
