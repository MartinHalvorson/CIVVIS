//! `watched-capital-trains-its-defender`: while the capital watch of
//! `capital-walls-before-the-surprise` reads a met major at
//! [`WATCHED_CAPITAL_TRAIN_RATIO`] times our power or more (one of its
//! soldiers seen within
//! [`capital_walls_before_the_surprise::CAPITAL_WATCH_TILES`] of our original
//! capital in the watch window), the capital stands unwalled and fewer than
//! [`capital_walls_before_the_surprise::CAPITAL_GARRISON`] of our soldiers
//! stand beside it, the capital's queue goes to its strongest land defender.
//! The walls gene's own claim, a land soldier already in training, a head that
//! finishes this turn and a Settler within
//! [`capital_walls_before_the_surprise::CAPITAL_WALLS_SETTLER_TURNS`] keep the
//! queue; the displaced item keeps its progress.
//!
//! **Why (Tournament 8 review, 2026-11-26/27, 6 of 40 Lv 8 Deity games after
//! `watched-capital-keeps-its-defender-gold` was armed).** The Gold gene was
//! on and fired in every one of these games, but the reserve it held (70-160
//! Gold) was never in the bank: the treasury read 10-45 Gold. The watch had
//! read for 2-14 turns before each war while the capital's queue went to
//! civilian work: `civvis-t8-20261127T050644Z` (Ethiopia) read Sumeria at
//! 4.8x with 2 defenders missing from t9, and Addis Ababa built its Holy Site,
//! a Monument and a Trader until Sumeria declared at t23; Adwa fell at t25.
//! `T161152Z` (Russia) read the Mapuche at 3.7x with 2 missing at t21, and
//! Moscow started a 17-turn Monument that turn ("2 military for 2 cities
//! against a target of 1.0 each"); Moscow fell at t47. `T162313Z`
//! (Byzantium) read the Cree at 6.8x at t23, war at t25, Constantinople fell
//! at t29 with one Warrior inside. Walls need Masonry and 40 Production; a
//! Warrior or Slinger is a few turns of the capital's own Production and needs
//! no Gold.
//!
//! **What it does.** [`AdvancedAi::claim_watched_capital_defender`] runs after
//! the walls gene's claim. It sets one queue head and nothing else: no
//! research, no Gold, no unit moves. The claim lapses with the watch, when the
//! Walls stand, when the garrison is full, or when our own soldiers bring the
//! ratio under the bar. Off, that opening claim is an exact no-op.
//!
//! The native T9 capital watch also covers a walled capital during peace.
//! Tomyris's Pokrovka chose an Amphitheater and Museum after Australian
//! Diggers reached its approaches. It had a two-turn Line Infantry quote,
//! but the nearby Musketmen and Bombards already satisfied the old body
//! count. This leg looks at the quality of the screen and trains one
//! affordable, host-quoted replacement in time for a renewed declaration.
//! In Amanitore–Alexander, Meroë filled an idle queue with a Builder at t189
//! instead of a quoted three-turn AT Crew. A Tank and Modern Armor were five
//! and six dry tiles out, but the whole-map power ratio was only 1.7. They
//! attacked at t193 and took the capital at t197. A confirmed armoured route
//! can justify this same production claim without the generic 2.5x threshold.

use super::*;
use capital_walls_before_the_surprise::{
    CAPITAL_DOOR_TILES, CAPITAL_GARRISON, CAPITAL_GARRISON_TILES, CAPITAL_WALLS_SETTLER_TURNS,
    CAPITAL_WATCH_TILES,
};
use std::collections::VecDeque;

mod native_statue_screen;

/// The watched major's power over ours at which the capital trains its own
/// defender. The live games read 2.9-7.4x before the war.
pub(crate) const WATCHED_CAPITAL_TRAIN_RATIO: f64 = 2.5;

/// A rifle-era or stronger attacker invalidates a screen of old bodies.
const NATIVE_REARM_MIN_THREAT: f64 = 65.0;
/// A contemporary body need not match the strongest attacker exactly.
const NATIVE_REARM_STRENGTH_GAP: f64 = 15.0;
const NATIVE_REARM_MAX_QUOTE: f64 = 3.0;
// Match the native wartime armour warning's observed power floor. At peace
// also require two fast tanks, a currently hostile relationship, and dry land.
const NATIVE_ARMOR_REARM_RATIO: f64 = 1.4;
const NATIVE_ARMOR_REARM_DRY_STEPS: u8 = 7;

impl AdvancedAi {
    fn watched_capital_line_strength(g: &Game, kind: Name) -> Option<f64> {
        let spec = g.rules.units.get(kind)?;
        (spec.class == "military"
            && spec.is_melee_capable()
            && !spec.siege
            && spec.promotion_class != "recon"
            && matches!(spec.domain.as_deref(), None | Some("land")))
        .then_some(spec.strength)
    }

    fn watched_capital_has_hostile_truce(g: &Game, pid: usize, rival: usize) -> bool {
        !g.same_team(pid, rival)
            && !g.is_at_war(pid, rival)
            && !g.are_friends(pid, rival)
            && !g.are_allied(pid, rival)
            && g.players[rival]
                .observed_diplomatic_state
                .get(&pid)
                .is_some_and(|state| matches!(state.as_str(), "UNFRIENDLY" | "DENOUNCED"))
    }

    /// A war declaration opens the road between these two rivals, not an
    /// unknown tile or a third major's borders. The observed positions have
    /// to belong to separate armoured units with a short dry approach.
    fn watched_capital_truce_armor_for(
        g: &Game,
        pid: usize,
        cid: u32,
        rival: usize,
    ) -> Option<(usize, f64, f64)> {
        if !Self::watched_capital_has_hostile_truce(g, pid, rival) {
            return None;
        }
        let ours = *g.observed_military_power.get(&pid)?;
        let theirs = *g.observed_military_power.get(&rival)?;
        let city_strength = *g.observed_city_strength.get(&cid)?;
        let ratio = theirs / ours;
        if !ours.is_finite()
            || ours <= 0.0
            || !ratio.is_finite()
            || ratio < NATIVE_ARMOR_REARM_RATIO
            || !city_strength.is_finite()
            || city_strength <= 0.0
        {
            return None;
        }
        let center = g.cities[&cid].pos;
        let targets: BTreeMap<Pos, f64> = g
            .units
            .values()
            .filter(|u| {
                let spec = &g.rules.units[u.kind];
                u.owner == rival
                    && u.hp >= 70
                    && g.host_observed.contains(&u.pos)
                    && g.unit_visible_to(u.id, pid)
                    && g.wdist_capped(u.pos, center, CAPITAL_DOOR_TILES) <= CAPITAL_DOOR_TILES
                    && !g.is_embarked(u)
                    && spec.is_melee_capable()
                    && spec.promotion_class == "heavy_cavalry"
                    && spec.strength >= NATIVE_REARM_MIN_THREAT
                    && spec.moves >= 4.0
            })
            .filter_map(|unit| {
                let strength = g.unit_strength(unit, false);
                (strength > city_strength).then_some((unit.pos, strength))
            })
            .collect();
        if targets.len() < 2 {
            return None;
        }
        let mut road = VecDeque::from([(center, 0)]);
        let mut visited = BTreeSet::from([center]);
        let mut ready = 0;
        let mut strongest = 0.0_f64;
        let mut second_strongest = 0.0_f64;
        while let Some((pos, steps)) = road.pop_front() {
            if let Some(&strength) = targets.get(&pos) {
                ready += 1;
                if strength >= strongest {
                    second_strongest = strongest;
                    strongest = strength;
                } else {
                    second_strongest = second_strongest.max(strength);
                }
            }
            if steps == NATIVE_ARMOR_REARM_DRY_STEPS {
                continue;
            }
            for next in g.nbrs(pos) {
                if !visited.insert(next)
                    || (!g.players[pid].explored.contains(&next)
                        && !g.host_observed.contains(&next))
                    || g.city_at(next).is_some()
                    || g.unseen_major_borders.contains(&next)
                {
                    continue;
                }
                if g.map.get(next).is_some_and(|tile| {
                    !g.rules.is_water(tile)
                        && g.rules.is_passable(tile)
                        && tile.owner_city.is_none_or(|owner| {
                            g.cities.get(&owner).is_some_and(|city| {
                                city.owner == pid
                                    || city.owner == rival
                                    || (g.players.get(city.owner).is_some_and(|p| p.is_minor)
                                        && g.suzerain_of(city.owner) == Some(rival))
                            })
                        })
                }) {
                    road.push_back((next, steps + 1));
                }
            }
        }
        // This queue can provide one counter, not match an entire column.
        // In the native t189 trace a Tank army read 103 and its escort 96.
        // Pricing the recruit against 103 discarded the legal AT Crew at 85
        // with its matchup bonus, even though it could contest the escort.
        // Count that same kind of ready guard so a second one isn't ordered.
        (ready >= 2).then_some((rival, ratio, second_strongest))
    }

    fn watched_capital_truce_armor(
        g: &Game,
        pid: usize,
        cid: u32,
        general: bool,
    ) -> Option<(usize, f64, f64)> {
        if !general {
            return Self::watched_capital_truce_armor_for(g, pid, cid, 1);
        }
        g.players
            .iter()
            .filter(|rival| {
                rival.id != pid && rival.alive && rival.is_major() && g.has_met(pid, rival.id)
            })
            .filter_map(|rival| Self::watched_capital_truce_armor_for(g, pid, cid, rival.id))
            .max_by(|a, b| {
                a.2.total_cmp(&b.2)
                    .then_with(|| a.1.total_cmp(&b.1))
                    .then_with(|| b.0.cmp(&a.0))
            })
    }

    fn rearm_watched_native_capital(&self, g: &mut Game, pid: usize) -> bool {
        let general = self.plays_planning_rules();
        if !self.capital_walls_before_the_surprise
            || if general {
                pid != crate::game::MIRRORED_SEAT || g.host_observed.is_empty()
            } else {
                g.difficulty != "deity"
                    || g.map_script != crate::setup::MapScript::Pangaea
                    || !battle_planner::DangerField::native_duel_city_trade(g, pid)
            }
        {
            return false;
        }
        let Some(capital) = Self::capital_watch_city(g, pid) else {
            return false;
        };
        let city = &g.cities[&capital];
        if city.wall_hp <= 0 || city.hp < 200 || g.players[pid].gold_per_turn < 0.0 {
            return false;
        }
        let at = city.pos;
        let watched = self
            .capital_watched_major_power(g, pid)
            .filter(|(rival, ratio)| {
                *ratio >= WATCHED_CAPITAL_TRAIN_RATIO
                    && Self::watched_capital_has_hostile_truce(g, pid, *rival)
            });
        let (rival, ratio, threat, armored) = if let Some((rival, ratio)) = watched {
            let Some(strength) = Self::capital_watch_seen(g, pid, at, CAPITAL_DOOR_TILES)
                .filter(|unit| unit.owner == rival && unit.hp >= 65)
                .filter_map(|unit| Self::watched_capital_line_strength(g, unit.kind))
                .filter(|strength| *strength >= NATIVE_REARM_MIN_THREAT)
                .max_by(f64::total_cmp)
            else {
                return false;
            };
            (rival, ratio, strength, false)
        } else if let Some((rival, ratio, strength)) =
            Self::watched_capital_truce_armor(g, pid, capital, general)
        {
            (rival, ratio, strength, true)
        } else {
            return false;
        };
        let minimum = threat - NATIVE_REARM_STRENGTH_GAP;
        let line_strength = |kind| {
            Self::watched_capital_line_strength(g, kind).map(|strength| {
                // The anti-cavalry matchup adds 10 against these mounted
                // targets. Do not add it to the generic modern-threat case.
                strength
                    + if armored && g.rules.units[kind].promotion_class == "anti_cavalry" {
                        10.0
                    } else {
                        0.0
                    }
            })
        };
        let ready = g
            .wdisk(at, CAPITAL_GARRISON_TILES)
            .into_iter()
            .flat_map(|pos| g.unit_ids_at(pos))
            .filter_map(|id| g.units.get(id))
            .filter(|unit| {
                unit.owner == pid
                    && unit.hp >= 65
                    && !g.is_embarked(unit)
                    && line_strength(unit.kind).is_some_and(|defense| defense >= minimum)
            })
            .take(CAPITAL_GARRISON)
            .count();
        if ready >= if armored { 1 } else { CAPITAL_GARRISON } {
            return false;
        }
        // In a truce, leave paid work, walls, Settlers and other field
        // recruitment alone. In particular, do not treat a fresh governor
        // bid for a museum as a commitment just because it already wrote
        // the local queue this frame.
        if city.queue.first().is_some_and(|head| {
            let fresh_builder = armored && matches!(head, Item::Unit { unit } if unit == "builder");
            g.item_invested_production(capital, head) > 0.0
                || (!fresh_builder
                    && !matches!(head,
                    Item::Building { building }
                        if !g.rules.is_wall(*building)))
        }) {
            return false;
        }
        let max_quote = if general {
            NATIVE_REARM_MAX_QUOTE.max(g.game_speed.scale(NATIVE_REARM_MAX_QUOTE))
        } else {
            NATIVE_REARM_MAX_QUOTE
        };
        let choice = g
            .rules
            .units
            .keys()
            .copied()
            .filter_map(|unit| {
                let strength = line_strength(unit)?;
                if strength < minimum || g.unit_is_obsolete(pid, unit) {
                    return None;
                }
                let item = Item::Unit { unit };
                let turns = g.host_production_turns(capital, &item)?;
                (turns.is_finite()
                    && turns > 0.0
                    && turns <= max_quote
                    && g.can_produce(pid, capital, &item))
                .then_some((unit, strength, turns))
            })
            .min_by(|a, b| {
                b.1.total_cmp(&a.1)
                    .then(a.2.total_cmp(&b.2))
                    .then(a.0.as_str().cmp(b.0.as_str()))
            });
        let Some((unit, _, turns)) = choice else {
            return false;
        };
        if g.apply(
            pid,
            &Action::Produce {
                city: capital,
                item: Item::Unit { unit },
            },
        )
        .is_err()
        {
            return false;
        }
        think!(self.journal(), Military, Decision,
            "{} rearms during the truce", g.cities[&capital].name;
            "{} has {ratio:.1}x our power and {}; the native queue offers {} in {turns:.1} turns and only {ready} ready defenders match the attacker", g.players[rival].civ,
            if armored { "an armoured approach" } else { "modern troops in sight" }, crate::reasoning::plain(unit.as_str()));
        true
    }

    /// The strongest land soldier (no scout) `capital` can train, the cheaper
    /// on a tie, then by name.
    fn watched_capital_trainee(g: &Game, pid: usize, capital: u32) -> Option<Name> {
        let mut best: Option<(f64, f64, Name)> = None;
        for (name, spec) in &g.rules.units {
            let item = Item::Unit { unit: *name };
            if spec.class != "military"
                || spec
                    .domain
                    .as_deref()
                    .is_some_and(|domain| domain != "land")
                || spec.promotion_class == "recon"
                || !(spec.is_melee_capable() || spec.has_ranged_attack())
                || !g.can_produce(pid, capital, &item)
            {
                continue;
            }
            let power = spec.strength.max(spec.ranged_attack_strength());
            let cost = g.item_cost_for(pid, &item);
            if best.as_ref().is_none_or(|(old_power, old_cost, old)| {
                power > *old_power + 1e-9
                    || ((power - old_power).abs() <= 1e-9
                        && (cost, name.as_str()) < (*old_cost, old.as_str()))
            }) {
                best = Some((power, cost, *name));
            }
        }
        best.map(|(_, _, name)| name)
    }

    /// The production claim: the capital's strongest land defender while the
    /// watch reads at [`WATCHED_CAPITAL_TRAIN_RATIO`], the capital is unwalled
    /// and its garrison is short. The T9 modern truce case uses the
    /// existing capital-wall watch activation instead of the opening gene.
    pub(super) fn claim_watched_capital_defender(&self, g: &mut Game, pid: usize) {
        if self.base.minor
            || self.base.barb
            || self.rearm_watched_native_capital(g, pid)
            || self.screen_native_statue_before_war(g, pid)
            || !self.watched_capital_trains_its_defender
        {
            return;
        }
        let Some(capital) = Self::capital_watch_city(g, pid) else {
            return;
        };
        if g.city_max_wall_hp(&g.cities[&capital]) > 0 {
            return;
        }
        let Some((rival, ratio)) = self.capital_watched_major_power(g, pid) else {
            return;
        };
        if ratio < WATCHED_CAPITAL_TRAIN_RATIO {
            return;
        }
        let garrison = Self::capital_garrison(g, pid, capital);
        if garrison >= CAPITAL_GARRISON {
            return;
        }
        let head = g.cities[&capital].queue.first().cloned();
        if let Some(head) = &head {
            if self.capital_walls_hold(g, pid, capital, head)
                || matches!(head, Item::Unit { unit } | Item::Formation { unit, .. }
                    if g.rules.units.get(unit).is_some_and(|spec| spec.class == "military"
                        && spec.domain.as_deref().is_none_or(|domain| domain == "land")))
            {
                return;
            }
            let production = g.city_yields(capital).production.max(0.1);
            let remaining = g.item_remaining_cost_for_city(pid, capital, head);
            let turns = g
                .host_production_turns(capital, head)
                .filter(|turns| turns.is_finite() && *turns > 0.0)
                .unwrap_or(remaining / production);
            if remaining <= production + f64::EPSILON
                || (matches!(head, Item::Unit { unit } if unit == "settler")
                    && turns <= CAPITAL_WALLS_SETTLER_TURNS)
            {
                return;
            }
        }
        let Some(unit) = Self::watched_capital_trainee(g, pid, capital) else {
            return;
        };
        let item = Item::Unit { unit };
        if g.apply(
            pid,
            &Action::Produce {
                city: capital,
                item: item.clone(),
            },
        )
        .is_err()
        {
            return;
        }
        let turns = g.host_production_turns(capital, &item).unwrap_or_else(|| {
            g.item_remaining_cost_for_city(pid, capital, &item)
                / g.city_yields(capital).production.max(0.1)
        });
        think!(self.journal(), Military, Decision,
            "{} trains its defender ({}) before {} can surprise it",
            g.cities[&capital].name, crate::reasoning::plain(unit.as_str()), g.players[rival].civ;
            "watched-capital-trains-its-defender: {ratio:.1}x our power and its soldiers stood \
             within {CAPITAL_WATCH_TILES} tiles of the unwalled capital; {garrison} of \
             {CAPITAL_GARRISON} of ours within {CAPITAL_GARRISON_TILES}; {turns:.1} turns{}",
            head.map_or(String::new(), |item| format!(
                "; {} keeps its progress", Self::plain_item(&item))));
    }
}

#[cfg(test)]
mod tests;
