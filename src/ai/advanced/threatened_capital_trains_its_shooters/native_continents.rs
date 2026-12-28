//! Protect one short capital shooter against a local Deity Continents breach.

use super::*;
use crate::game::MIRRORED_SEAT;
use crate::setup::{GameSpeed, MapScript};

const LAST_OPENING_TURN: u32 = 70;

impl AdvancedAi {
    /// Freeze the offer before a routine writer consumes an apparently
    /// empty queue. This also protects a turn-start head about to finish even
    /// when a later local planning pass thinks it has already finished.
    fn native_continents_opening_cutoff(&self, g: &Game) -> u32 {
        if self.plays_planning_rules() {
            (g.game_speed
                .scale(f64::from(LAST_OPENING_TURN) * 2.0)
                .round() as u32)
                .max(LAST_OPENING_TURN)
        } else {
            LAST_OPENING_TURN
        }
    }

    pub(in crate::ai::advanced) fn observed_native_continents_shooter(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<(u32, Item)> {
        let general = self.plays_planning_rules();
        if pid != MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.is_arena()
            || (!general
                && (g.difficulty != "deity"
                    || g.map_script != MapScript::Continents
                    || g.game_speed != GameSpeed::Online
                    || crate::mirror::modeled_major_player_count(g) != 6))
            || g.turn < 35
        {
            return None;
        }
        let capital = Self::capital_watch_city(g, pid)?;
        let city = &g.cities[&capital];
        let idle_reinforcement = g.turn > self.native_continents_opening_cutoff(g);
        // A short build belongs behind standing defenses, while there is
        // still time to field the shooter. The emergency defense and repair
        // routines own an already breached capital.
        let capacity = g.city_max_wall_hp(city);
        if city.hp < 160
            || capacity < 100
            || city.wall_hp * 4 < capacity * 3
            || (idle_reinforcement && !city.queue.is_empty())
            || city.queue.first().is_some_and(|head| {
                !Self::native_continents_capital_routine(g, head)
                    || !g
                        .host_production_turns(capital, head)
                        .is_some_and(|turns| turns.is_finite() && turns > 1.0)
            })
        {
            return None;
        }

        let own_power = g.military_power(pid).max(1.0);
        // Adjacent healthy taker, all local support, healthy local takers.
        let mut close = BTreeMap::<usize, (bool, usize, usize)>::new();
        let mut healthy_shooters = 0;
        for unit in g.units.values() {
            let distance = g.wdist_capped(unit.pos, city.pos, 2);
            if distance > 2 || g.is_embarked(unit) {
                continue;
            }
            let spec = &g.rules.units[unit.kind];
            if unit.owner == pid {
                if unit.hp >= 60 && unit.linked_to.is_none() && Self::capital_shooter_spec(spec) {
                    healthy_shooters += 1;
                }
                continue;
            }
            let other = &g.players[unit.owner];
            if !other.alive
                || !other.is_major()
                || !g.is_at_war(pid, unit.owner)
                || unit.hp < 40
                || !g.host_observed.contains(&unit.pos)
                || !g.unit_visible_to(unit.id, pid)
                || spec.class != "military"
                || spec.promotion_class == "recon"
                || !spec.domain.as_deref().is_none_or(|domain| domain == "land")
            {
                continue;
            }
            if spec.is_melee_capable() || spec.has_ranged_attack() || spec.siege {
                let field = close.entry(unit.owner).or_default();
                let healthy_taker = unit.hp >= 60 && spec.is_melee_capable();
                field.0 |= distance == 1 && healthy_taker;
                field.1 += 1;
                field.2 += usize::from(healthy_taker);
            }
        }
        if healthy_shooters >= 2
            || !close
                .into_iter()
                .any(|(opponent, (capturer, support, healthy_takers))| {
                    capturer
                        && if idle_reinforcement {
                            healthy_takers >= 2 && g.military_power(opponent) >= 1.5 * own_power
                        } else {
                            support >= 2 && g.military_power(opponent) >= 2.0 * own_power
                        }
                })
        {
            return None;
        }
        let item = g
            .producible_items(pid, capital)
            .into_iter()
            .filter_map(|item| {
                let Item::Unit { unit } = &item else {
                    return None;
                };
                let spec = g.rules.units.get(unit)?;
                let turns = g.host_production_turns(capital, &item)?;
                let base_limit: f64 = if idle_reinforcement { 2.0 } else { 3.0 };
                let max_turns = if general {
                    base_limit.max(g.game_speed.scale(base_limit))
                } else {
                    base_limit
                };
                (Self::capital_shooter_spec(spec)
                    && turns.is_finite()
                    && turns > 0.0
                    && turns <= max_turns)
                    .then_some((spec.ranged_attack_strength(), turns, *unit, item))
            })
            .max_by(|a, b| {
                a.0.total_cmp(&b.0)
                    .then_with(|| b.1.total_cmp(&a.1))
                    .then_with(|| b.2.cmp(&a.2))
            })
            .map(|(_, _, _, item)| item)?;
        Some((capital, item))
    }

    fn native_continents_capital_routine(g: &Game, item: &Item) -> bool {
        match item {
            Item::Building { building } => matches!(building.as_str(), "monument" | "granary"),
            Item::District { district, .. } => g.district_family(*district) == "government_plaza",
            Item::Unit { unit } => unit.as_str() == "settler",
            _ => false,
        }
    }

    /// At Niani t54 a healthy Hungarian Man-at-Arms was adjacent and its
    /// Archer was within two. Our two nearby Archers had 45 and 10 HP. The
    /// Government Plaza went on building while a new Archer was quoted at
    /// three turns. Niani fell on t59. Don't redirect another city's queue
    /// or displace military, repairs, walls, or a one-turn finish.
    ///
    /// On the later host board at Constantinople t109 the queue actually
    /// started empty, two healthy Line Infantry stood at the walls, and the
    /// only local shooter was an Archer. The two-turn Crossbowman was left
    /// until t112 while a Campus and Trader took the queue. Only a proposal
    /// from an idle host board may replace a newly planned Campus or Trader.
    pub(in crate::ai::advanced) fn claim_native_continents_shooter(
        &self,
        g: &mut Game,
        pid: usize,
        observed: Option<(u32, Item)>,
    ) -> bool {
        let Some((capital, item)) = observed else {
            return false;
        };
        let Some(city) = g.cities.get(&capital) else {
            return false;
        };
        let idle_reinforcement = g.turn > self.native_continents_opening_cutoff(g);
        if city.owner != pid
            || city.queue.first().is_some_and(|head| {
                if idle_reinforcement {
                    !(matches!(head, Item::Unit { unit } if unit.as_str() == "trader")
                        || matches!(head, Item::District { district, .. } if g.district_family(*district) == "campus"))
                } else {
                    !Self::native_continents_capital_routine(g, head)
                        || !g
                            .host_production_turns(capital, head)
                            .is_some_and(|turns| turns.is_finite() && turns > 1.0)
                }
            })
            || !g.can_produce(pid, capital, &item)
            || g.apply(
                pid,
                &Action::Produce {
                    city: capital,
                    item,
                },
            )
            .is_err()
        {
            return false;
        }
        let reason = if idle_reinforcement {
            "two observed healthy capturers, an idle host queue and a paid defender quoted within two turns"
        } else {
            "an observed adjacent capturer and support threaten a depleted ranged screen; keep every other city's queue"
        };
        think!(self.journal(), Military, Decision,
               "{} adds one short shooter behind its standing walls", g.cities[&capital].name;
               "native Continents capital: {reason}");
        true
    }
}
