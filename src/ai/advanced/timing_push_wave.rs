//! `timing-push-upgrade-wave`: pre-tech prior-tier hull pre-building,
//! pre-spike Upgrade Gold reservation, `Mercenaries` (`Professional Army`)
//! civic timing, post-upgrade campaign power projection, and immediate wave
//! modernization.
//!
//! ## Why
//!
//! In Civilization VI, once a spike technology completes (`Machinery`,
//! `Stirrups`, `Apprenticeship`, `Gunpowder`, `Metal Casting`, `Ballistics`,
//! `Steel`), the cheap prior-tier hull (`Archer` 60 prod, `Heavy Chariot` 65
//! prod, `Warrior` 40 / `Swordsman` 90 prod, `Catapult` 120 prod) leaves the
//! build menu and is replaced by its 2.5–3.4x dearer successor (`Crossbowman`
//! 180, `Knight` 220, `Man-at-Arms` 160, `Musketman` 240, `Bombard` 280,
//! `Field Cannon` 330). Without coordinated pre-spike preparation, four gaps
//! compound:
//!
//! 1. **No pre-tech hull pre-builds.** At peace, `domain_saturated` refuses
//!    additional hulls at `-2,000` in `production_value`, so zero cheap hulls
//!    are trained in the 1–10 turns before a spike technology finishes.
//! 2. **Treasury drained right before the spike.** `standing_army_upgrade_gold_held`
//!    queries `unit_gold_upgrade_detail`, which returns `"no upgrade available"`
//!    until the technology is *already* completed, letting discretionary
//!    tile/building buys empty the bank 1–6 turns before the upgrade unlocks.
//! 3. **`Mercenaries` (`Professional Army`, -50% Gold upgrades) starts too late.**
//!    `domination_upgrade_civic_goal` waits until `domination_upgrade_need >= 2`
//!    (post-tech, Domination-only), delaying the 50% discount by 10–15 turns.
//! 4. **Turn-order deadlock between `keep_the_campaigns_current` and
//!    `modernize_the_army`.** In `empire_turn.rs`, `plan_city_campaign` runs
//!    *before* `modernize_the_army`. On the turn a spike tech completes, an
//!    un-upgraded pre-built cohort still reads at prior-tier strength and fails
//!    `appraise_neighbour` / `war_bill_tier_gap`, so `plan.strategy` never
//!    switches to `Conquest`, and `fund_domination_upgrades` then skips
//!    upgrading the cohort because `plan.strategy != Conquest`.
//!
//! Off by default (`Kind::OptIn`); every entry point returns immediately before
//! reading the board while off.

use super::city_campaign::CAMPAIGN_REACH;
use super::*;
use crate::game::effective_strength;
use crate::shared_sort::SharedSort;

/// Minimum combat-strength jump (`max(melee, ranged/bombard)`) that qualifies
/// a direct unit upgrade as a timing-push tier step (`Swordsman 35 -> Man-at-Arms 45`,
/// `Archer 25 -> Crossbowman 40`, `Heavy Chariot 28 -> Knight 50`,
/// `Catapult 35 -> Trebuchet 45 -> Bombard 55`, `Knight 50 -> Cuirassier 64`).
pub(super) const TIMING_PUSH_MIN_GAIN: f64 = 9.0;
/// Maximum turns remaining on the active research technology for cities to
/// pre-build cheap prior-tier upgradeable hulls.
const TIMING_PUSH_PREBUILD_HORIZON_TURNS: f64 = 10.0;
/// Maximum turns remaining on the active research technology to hold back
/// Upgrade Gold from discretionary purchases.
const TIMING_PUSH_RESERVE_HORIZON_TURNS: f64 = 6.0;
/// Maximum standing + queued hulls of one prior-tier line pre-built for a wave.
const TIMING_PUSH_MAX_WAVE_HULLS: usize = 4;
/// Maximum hulls whose Gold upgrade bill is held back before the tech lands.
const TIMING_PUSH_RESERVE_MAX_HULLS: usize = 3;
/// Base raw production value awarded to a qualifying pre-build hull.
const TIMING_PUSH_PREBUILD_BASE: f64 = 220.0;

const DISCOUNT_CARDS: [&str; 3] = [
    "force_modernization",
    "military_standardization",
    "professional_army",
];

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ReadyUpgradeProjection {
    pub(crate) extra_power: f64,
    pub(crate) best_melee: f64,
    pub(crate) best_ranged: f64,
}

pub(super) struct PrebuildOffer<'a> {
    pub(super) cid: u32,
    pub(super) unit: Name,
    pub(super) spec: &'a crate::rules::UnitSpec,
    pub(super) build_turns: f64,
    pub(super) plan: &'a StrategicPlan,
}

impl AdvancedAi {
    /// Remaining turns on `pid`'s active technology research, and that
    /// technology's interned `Name`.
    fn active_research_horizon(g: &Game, pid: usize) -> Option<(Name, f64)> {
        let (tech, remaining) = Self::research_left(g, pid)?;
        Some((tech, Self::turns_of_own_science(g, pid, remaining)?))
    }

    /// The technology `pid` studies and the Science it still lacks.
    fn research_left(g: &Game, pid: usize) -> Option<(Name, f64)> {
        let tech_str = g.players.get(pid)?.research.as_deref()?;
        if !g.rules.techs.contains_key(tech_str) {
            return None;
        }
        let tech = Name::new(tech_str);
        if g.players[pid].techs.contains(&tech) {
            return None;
        }
        let cost = g.tech_cost(tech_str);
        let done = g.players[pid].research_progress + g.players[pid].research_overflow;
        Some((tech, (cost - done).max(0.0)))
    }

    /// The turns `remaining` Science takes `pid`, or `None` when it makes next to none. This
    /// adds up every city, so a caller asks it after whatever is told without.
    fn turns_of_own_science(g: &Game, pid: usize, remaining: f64) -> Option<f64> {
        if remaining <= 0.0 {
            return Some(0.0);
        }
        let _memo = g.query_memo();
        let city_sci: f64 = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.city_yields(cid).science)
            .sum();
        let adj_sci = g.yield_correction(pid).map_or(0.0, |adj| adj.science);
        let spt = (city_sci + g.player_yield_extras(pid).science + adj_sci).max(0.0);
        if spt <= 0.1 {
            return None;
        }
        Some(remaining / spt)
    }

    /// Whether `pid` has a living major war enemy, a Conquest/Domination
    /// posture, or (on an unassigned/adaptive seat) a met legal campaign
    /// neighbour with a city within [`CAMPAIGN_REACH`] of ours.
    pub(super) fn has_timing_push_front(&self, g: &Game, pid: usize) -> bool {
        if g.at_war_with_a_major(pid)
            || self.active_victory_target(g) == Some(VictoryTarget::Domination)
            || self.city_campaign_stands(g, pid)
            || self
                .plan
                .as_ref()
                .is_some_and(|p| p.strategy == GrandStrategy::Conquest)
        {
            return true;
        }
        if matches!(
            self.active_victory_target(g),
            Some(
                VictoryTarget::Science
                    | VictoryTarget::Culture
                    | VictoryTarget::Religion
                    | VictoryTarget::Diplomacy
            )
        ) {
            return false;
        }
        let mine = g.player_city_ids(pid);
        if mine.is_empty() {
            return false;
        }
        for (rival, p) in g.players.iter().enumerate() {
            if rival == pid || !p.alive || !p.is_major() || !g.has_met(pid, rival) {
                continue;
            }
            if !self.campaign_target_legal(g, pid, rival) {
                continue;
            }
            let in_reach = g.player_city_ids(rival).into_iter().any(|their_cid| {
                let their_pos = g.cities[&their_cid].pos;
                mine.iter()
                    .any(|my_cid| g.wdist(g.cities[my_cid].pos, their_pos) <= CAMPAIGN_REACH)
            });
            if in_reach {
                return true;
            }
        }
        false
    }

    /// Best upgrade Gold discount factor (`0.5` for `Professional Army` /
    /// `Force Modernization`, `1.0` with none) currently unlocked (slotted or
    /// available to slot) for `pid` when not already slotted.
    fn extra_unslotted_discount_factor(g: &Game, pid: usize) -> (f64, bool) {
        let already_slotted = g.players[pid]
            .policies
            .iter()
            .any(|card| DISCOUNT_CARDS.contains(&card.as_str()));
        if already_slotted {
            return (1.0, false);
        }
        let available = g.available_policies(pid);
        for card in DISCOUNT_CARDS {
            if available.contains(&Name::new(card)) {
                let pct = g
                    .rules
                    .policies
                    .get(card)
                    .and_then(|spec| spec.effects.get("upgrade_gold_discount_pct"))
                    .copied()
                    .unwrap_or(0.0)
                    .clamp(0.0, 90.0);
                return (1.0 - pct / 100.0, card == "force_modernization");
            }
        }
        (1.0, false)
    }

    /// `timing-push-upgrade-wave`: production value bonus for training a cheap
    /// prior-tier land combat hull while its `+9` CS successor technology is
    /// within [`TIMING_PUSH_PREBUILD_HORIZON_TURNS`] turns of finishing.
    pub(super) fn timing_push_prebuild_value(
        &self,
        g: &Game,
        pid: usize,
        offer: PrebuildOffer<'_>,
    ) -> f64 {
        if !self.timing_push_upgrade_wave
            || g.players[pid].is_barbarian
            || !g.players[pid].is_major()
            || offer.plan.threatened_city.is_some()
        {
            return 0.0;
        }
        let spec = offer.spec;
        if spec.class != "military"
            || spec.promotion_class == "recon"
            || !matches!(spec.domain.as_deref(), None | Some("land"))
        {
            return 0.0;
        }
        let Some(base_next) = spec.upgrade_to else {
            return 0.0;
        };
        let next_unit = g.player_unit_replacement(pid, base_next);
        let Some(next_spec) = g.rules.units.get(next_unit) else {
            return 0.0;
        };
        if !next_spec.buildable
            || next_spec
                .civic
                .is_some_and(|civic| !g.players[pid].civics.contains(&civic))
        {
            return 0.0;
        }
        let Some(unlock_tech) = next_spec.tech else {
            return 0.0;
        };
        let gain = next_spec.strength.max(next_spec.ranged_attack_strength())
            - spec.strength.max(spec.ranged_attack_strength());
        if gain < TIMING_PUSH_MIN_GAIN {
            return 0.0;
        }
        let Some((_, remaining)) =
            Self::research_left(g, pid).filter(|(active_tech, _)| *active_tech == unlock_tech)
        else {
            return 0.0;
        };
        let Some(tech_turns_left) = Self::turns_of_own_science(g, pid, remaining) else {
            return 0.0;
        };
        if !(0.5..=TIMING_PUSH_PREBUILD_HORIZON_TURNS).contains(&tech_turns_left)
            || offer.build_turns > tech_turns_left + 1.0
        {
            return 0.0;
        }
        if offer.plan.strategy != GrandStrategy::Conquest && !self.has_timing_push_front(g, pid) {
            return 0.0;
        }

        // Count existing standing + other cities' queued hulls of this exact kind.
        let standing = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| g.units[uid].kind == offer.unit)
            .count();
        let queued_elsewhere = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|&other| {
                other != offer.cid
                    && g.cities[&other].queue.first().is_some_and(
                        |head| matches!(head, Item::Unit { unit } if *unit == offer.unit),
                    )
            })
            .count();
        let wave_count = standing + queued_elsewhere;
        if wave_count >= TIMING_PUSH_MAX_WAVE_HULLS {
            return 0.0;
        }

        let Some((raw_gold, raw_res)) = g.unit_upgrade_price_to(pid, offer.unit, next_unit) else {
            return 0.0;
        };
        let (extra_factor, force_mod_res) = Self::extra_unslotted_discount_factor(g, pid);
        let unit_gold = (raw_gold * extra_factor).max(5.0);
        let unit_res = if force_mod_res {
            (raw_res * 0.5).floor()
        } else {
            raw_res
        };
        let target_bodies = (wave_count + 1) as f64;
        if let Some(res) = next_spec.requires_resource {
            if unit_res > 0.0
                && g.strategic_stockpile(pid, res) + f64::EPSILON < unit_res * target_bodies
            {
                return 0.0;
            }
        }
        let floor = self.upgrade_treasury_floor(g, pid, WARTIME_UPGRADE_FLOOR);
        let projected_bank =
            g.players[pid].gold + (tech_turns_left + 2.0) * g.players[pid].gold_per_turn.max(0.0);
        if projected_bank + f64::EPSILON < floor + unit_gold * target_bodies {
            return 0.0;
        }

        let prod_saved = (next_spec.cost - spec.cost).max(0.0);
        TIMING_PUSH_PREBUILD_BASE + gain * 12.0 + prod_saved * 1.5
    }

    /// `timing-push-upgrade-wave`: Upgrade Gold held back in
    /// `purchase_upkeep_floor` while active research is within
    /// [`TIMING_PUSH_RESERVE_HORIZON_TURNS`] turns of unlocking a `+9` CS
    /// upgrade for standing land combat hulls.
    pub(super) fn timing_push_upgrade_gold_held(&self, g: &Game, pid: usize) -> f64 {
        if !self.timing_push_upgrade_wave
            || g.players[pid].is_barbarian
            || !g.players[pid].alive
            || !g.players[pid].is_major()
        {
            return 0.0;
        }
        let gold = g.players[pid].gold;
        let income = g.players[pid].gold_per_turn;
        if !gold.is_finite() || !income.is_finite() || income < 0.0 {
            return 0.0;
        }
        let Some((active_tech, remaining)) = Self::research_left(g, pid) else {
            return 0.0;
        };

        // The hulls come first: mostly none waits for this technology, and then neither the
        // front nor the Science of every city needs an answer.
        let mut quotes: Vec<((f64, f64), Option<Name>)> = Vec::new();
        for uid in g.player_unit_ids(pid) {
            let unit = &g.units[&uid];
            let from = &g.rules.units[unit.kind];
            if from.class != "military"
                || from.promotion_class == "recon"
                || !matches!(from.domain.as_deref(), None | Some("land"))
            {
                continue;
            }
            let Some(base_next) = from.upgrade_to else {
                continue;
            };
            let next_unit = g.player_unit_replacement(pid, base_next);
            let Some(next_spec) = g.rules.units.get(next_unit) else {
                continue;
            };
            if !next_spec.buildable
                || next_spec.tech != Some(active_tech)
                || next_spec
                    .civic
                    .is_some_and(|civic| !g.players[pid].civics.contains(&civic))
            {
                continue;
            }
            let gain = next_spec.strength.max(next_spec.ranged_attack_strength())
                - from.strength.max(from.ranged_attack_strength());
            if gain < TIMING_PUSH_MIN_GAIN {
                continue;
            }
            let Some((raw_gold, raw_res)) = g.unit_upgrade_bill(unit, next_unit) else {
                continue;
            };
            quotes.push(((raw_gold, raw_res), next_spec.requires_resource));
        }

        let min_hulls = if g.at_war_with_a_major(pid)
            || self.active_victory_target(g) == Some(VictoryTarget::Domination)
        {
            1
        } else {
            2
        };
        if quotes.len() < min_hulls
            || !self.has_timing_push_front(g, pid)
            || !Self::turns_of_own_science(g, pid, remaining)
                .is_some_and(|turns| (0.1..=TIMING_PUSH_RESERVE_HORIZON_TURNS).contains(&turns))
        {
            return 0.0;
        }
        let (extra_factor, force_mod_res) = Self::extra_unslotted_discount_factor(g, pid);
        let mut bills: Vec<(f64, Option<(Name, f64)>)> = quotes
            .into_iter()
            .map(|((raw_gold, raw_res), resource)| {
                let price = (raw_gold * extra_factor).max(5.0);
                let res_cost = if force_mod_res {
                    (raw_res * 0.5).floor()
                } else {
                    raw_res
                };
                (price, resource.map(|r| (r, res_cost)))
            })
            .collect();
        bills.sort_by_shared(|a, b| a.0.total_cmp(&b.0));

        let horizon_bank = gold + TIMING_PUSH_RESERVE_HORIZON_TURNS * income.max(0.0);
        let floor = self.upgrade_treasury_floor(g, pid, WARTIME_UPGRADE_FLOOR);
        let mut used_res: BTreeMap<Name, f64> = BTreeMap::new();
        let mut total_gold = 0.0;
        let mut accepted = 0usize;
        for (price, mat) in bills {
            if accepted >= TIMING_PUSH_RESERVE_MAX_HULLS {
                break;
            }
            if let Some((res, amount)) = mat {
                let promised = used_res.get(&res).copied().unwrap_or(0.0);
                if amount > 0.0
                    && g.strategic_stockpile(pid, res) + f64::EPSILON < promised + amount
                {
                    continue;
                }
                if floor + total_gold + price <= horizon_bank + f64::EPSILON {
                    *used_res.entry(res).or_insert(0.0) += amount;
                    total_gold += price;
                    accepted += 1;
                }
            } else if floor + total_gold + price <= horizon_bank + f64::EPSILON {
                total_gold += price;
                accepted += 1;
            }
        }
        if accepted < min_hulls {
            return 0.0;
        }
        floor + total_gold
    }

    /// `timing-push-upgrade-wave`: steer civic study toward `mercenaries`
    /// (`Professional Army`, -50% Gold upgrades) once `political_philosophy` is
    /// known whenever `>= 2` standing land hulls are either already
    /// upgrade-ready or within 10 turns of unlocking their `+9` CS upgrade.
    pub(super) fn timing_push_civic_goal(&self, g: &Game, pid: usize) -> Option<&'static str> {
        if !self.timing_push_upgrade_wave
            || !g.players[pid]
                .civics
                .contains(&crate::name!("political_philosophy"))
            || g.players[pid].civics.contains(&crate::name!("mercenaries"))
            || g.players[pid]
                .civics
                .contains(&crate::name!("urbanization"))
            || !self.has_timing_push_front(g, pid)
        {
            return None;
        }
        let imminent_tech = Self::active_research_horizon(g, pid)
            .filter(|(_, turns)| *turns <= TIMING_PUSH_PREBUILD_HORIZON_TURNS)
            .map(|(tech, _)| tech);

        let mut qualifying = 0usize;
        for uid in g.player_unit_ids(pid) {
            let unit = &g.units[&uid];
            let from = &g.rules.units[unit.kind];
            if from.class != "military"
                || from.promotion_class == "recon"
                || !matches!(from.domain.as_deref(), None | Some("land"))
            {
                continue;
            }
            let target = g.unit_upgrade_target(pid, unit.kind).or_else(|| {
                let active_tech = imminent_tech?;
                let base_next = from.upgrade_to?;
                let next_unit = g.player_unit_replacement(pid, base_next);
                let next_spec = g.rules.units.get(next_unit)?;
                (next_spec.buildable && next_spec.tech == Some(active_tech)).then_some(next_unit)
            });
            let Some(next_unit) = target else {
                continue;
            };
            let Some(to) = g.rules.units.get(next_unit) else {
                continue;
            };
            let gain = to.strength.max(to.ranged_attack_strength())
                - from.strength.max(from.ranged_attack_strength());
            if gain < TIMING_PUSH_MIN_GAIN {
                continue;
            }
            if let Some((_, res_cost)) = g.unit_upgrade_bill(unit, next_unit) {
                if to.requires_resource.is_none_or(|res| {
                    res_cost <= 0.0 || g.strategic_stockpile(pid, res) + f64::EPSILON >= res_cost
                }) {
                    qualifying += 1;
                    if qualifying >= 2 {
                        return Some("mercenaries");
                    }
                }
            }
        }
        None
    }

    /// `timing-push-upgrade-wave`: project the extra combat power and fielded
    /// melee/ranged tier of standing friendly-territory units whose `+9` CS
    /// upgrades are **immediately legal, solvent, and funded** right now, so
    /// `keep_the_campaigns_current` (which runs before `modernize_the_army`)
    /// appraises neighbours on the real post-upgrade cohort.
    pub(crate) fn timing_push_ready_upgrade_projection(
        &self,
        g: &Game,
        pid: usize,
    ) -> ReadyUpgradeProjection {
        if !self.timing_push_upgrade_wave
            || pid >= g.players.len()
            || !g.players[pid].alive
            || g.players[pid].is_barbarian
        {
            return ReadyUpgradeProjection::default();
        }
        let (extra_factor, force_mod_res) = Self::extra_unslotted_discount_factor(g, pid);
        let mut floor = WARTIME_UPGRADE_FLOOR + (-g.players[pid].gold_per_turn).max(0.0);
        if self.solvent_or_hold {
            floor = super::gold_and_cards::upgrade_floor_from(floor, g.unit_gold_maintenance(pid));
        }

        type CandidateUpgrade = (f64, f64, f64, f64, Option<(Name, f64)>, f64);
        let mut candidates: Vec<CandidateUpgrade> = Vec::new();
        for uid in g.player_unit_ids(pid) {
            let unit = &g.units[&uid];
            if unit.acted || unit.moves_left <= 0.0 {
                continue;
            }
            let from = &g.rules.units[unit.kind];
            if from.class != "military"
                || from.promotion_class == "recon"
                || !matches!(from.domain.as_deref(), None | Some("land"))
            {
                continue;
            }
            // Must stand on legal upgrade ground right now (either Ok or blocked only by Gold before discount).
            let raw_offer = match g.unit_gold_upgrade_detail(pid, uid) {
                Ok((target, price, res)) => Some((target, price, res)),
                Err("not enough gold") if extra_factor < 1.0 => {
                    g.unit_upgrade_target(pid, unit.kind).and_then(|target| {
                        g.unit_upgrade_bill(unit, target)
                            .map(|(price, res)| (target, price, res))
                    })
                }
                Err(_) => None,
            };
            let Some((target, raw_gold, raw_res)) = raw_offer else {
                continue;
            };
            let Some(to) = g.rules.units.get(target) else {
                continue;
            };
            let from_power = from.strength.max(from.ranged_attack_strength());
            let to_power = to.strength.max(to.ranged_attack_strength());
            if to_power - from_power < TIMING_PUSH_MIN_GAIN {
                continue;
            }
            let price = if g.host_unit_facts.contains_key(&uid) {
                raw_gold
            } else {
                (raw_gold * extra_factor).max(5.0)
            };
            let eff_res = if force_mod_res && !g.host_unit_facts.contains_key(&uid) {
                (raw_res * 0.5).floor()
            } else {
                raw_res
            };
            let mat = to.requires_resource.map(|r| (r, eff_res));
            let eff_gain = (effective_strength(to_power, unit.hp)
                - effective_strength(from_power, unit.hp))
            .max(0.0);
            let upkeep_delta = Self::upgrade_upkeep_delta(g, uid, target);
            let to_melee = if to.is_melee_capable() {
                to.strength
            } else {
                0.0
            };
            candidates.push((
                price,
                eff_gain,
                to_melee,
                to.ranged_strength,
                mat,
                upkeep_delta,
            ));
        }
        if candidates.is_empty() {
            return ReadyUpgradeProjection::default();
        }
        candidates.sort_by_shared(|a, b| a.0.total_cmp(&b.0));

        let mut remaining_gold = g.players[pid].gold - floor;
        let mut remaining_income = g.players[pid].gold_per_turn;
        let mut used_res: BTreeMap<Name, f64> = BTreeMap::new();
        let mut out = ReadyUpgradeProjection::default();

        for (price, eff_gain, to_melee, to_ranged, mat, upkeep_delta) in candidates {
            if remaining_gold + f64::EPSILON < price {
                continue;
            }
            if self.solvent_or_hold && upkeep_delta > 0.0 && remaining_income - upkeep_delta < 0.0 {
                continue;
            }
            if let Some((res, amount)) = mat {
                let promised = used_res.get(&res).copied().unwrap_or(0.0);
                if amount > 0.0
                    && g.strategic_stockpile(pid, res) + f64::EPSILON < promised + amount
                {
                    continue;
                }
                *used_res.entry(res).or_insert(0.0) += amount;
            }
            remaining_gold -= price;
            remaining_income -= upkeep_delta;
            out.extra_power += eff_gain;
            out.best_melee = out.best_melee.max(to_melee);
            out.best_ranged = out.best_ranged.max(to_ranged);
        }
        out
    }

    /// `timing-push-upgrade-wave`: modernize a standing `+9` CS land upgrade
    /// wave in `modernize_the_army` (before discretionary purchases drain the
    /// treasury) when `>= 2` hulls are ready and a timing-push front stands in
    /// reach, slotting an unlocked upgrade-discount card first.
    pub(super) fn fund_timing_push_upgrades(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.timing_push_upgrade_wave
            || g.players[pid].is_barbarian
            || !g.players[pid].is_major()
            || !self.has_timing_push_front(g, pid)
        {
            return;
        }

        // Count ready land combat upgrade offers gaining >= TIMING_PUSH_MIN_GAIN.
        let ready_offers = |g: &Game| -> Vec<(u32, f64, f64)> {
            g.player_unit_ids(pid)
                .into_iter()
                .filter_map(|uid| {
                    let unit = &g.units[&uid];
                    let from = &g.rules.units[unit.kind];
                    if from.class != "military"
                        || from.promotion_class == "recon"
                        || !matches!(from.domain.as_deref(), None | Some("land"))
                    {
                        return None;
                    }
                    let (target, gold, res) = match g.unit_gold_upgrade_detail(pid, uid) {
                        Ok(o) => o,
                        Err("not enough gold") => {
                            let t = g.unit_upgrade_target(pid, unit.kind)?;
                            let (p, r) = g.unit_upgrade_bill(unit, t)?;
                            if let Some(req) = g.rules.units[t].requires_resource {
                                if r > 0.0 && g.strategic_stockpile(pid, req) + f64::EPSILON < r {
                                    return None;
                                }
                            }
                            (t, p, r)
                        }
                        Err(_) => return None,
                    };
                    if !self.air_resource_upgrade_preserves_wing(g, pid, uid, target, res) {
                        return None;
                    }
                    let to = &g.rules.units[target];
                    let gain = to.strength.max(to.ranged_attack_strength())
                        - from.strength.max(from.ranged_attack_strength());
                    (gain >= TIMING_PUSH_MIN_GAIN).then_some((
                        uid,
                        gain * f64::from(unit.hp.clamp(0, 100)) / 100.0,
                        gold,
                    ))
                })
                .collect()
        };

        let initial = ready_offers(g);
        let active_campaign = self.city_campaign_stands(g, pid)
            || plan.strategy == GrandStrategy::Conquest
            || g.at_war_with_a_major(pid);
        if initial.is_empty() || (!active_campaign && initial.len() < 2) {
            return;
        }

        // Slot an available upgrade discount card before paying Gold if not yet held.
        if self
            .all_lane_upgrade_policy(g, pid)
            .is_some_and(|card| !g.players[pid].policies.contains(&Name::new(card)))
        {
            self.strategic_policies(g, pid, self.policy_lane(plan));
        }

        let mut floor = WARTIME_UPGRADE_FLOOR + (-g.players[pid].gold_per_turn).max(0.0);
        if self.solvent_or_hold {
            floor = super::gold_and_cards::upgrade_floor_from(floor, g.unit_gold_maintenance(pid));
        }
        let mut income = g.players[pid].gold_per_turn;
        let mut upgraded = 0usize;
        loop {
            let best = g
                .player_unit_ids(pid)
                .into_iter()
                .filter_map(|uid| {
                    let unit = &g.units[&uid];
                    let from = &g.rules.units[unit.kind];
                    if from.class != "military"
                        || from.promotion_class == "recon"
                        || !matches!(from.domain.as_deref(), None | Some("land"))
                    {
                        return None;
                    }
                    let (target, gold, res) = g.unit_gold_upgrade_offer(pid, uid)?;
                    if !self.air_resource_upgrade_preserves_wing(g, pid, uid, target, res) {
                        return None;
                    }
                    let to = &g.rules.units[target];
                    let gain = to.strength.max(to.ranged_attack_strength())
                        - from.strength.max(from.ranged_attack_strength());
                    if gain < TIMING_PUSH_MIN_GAIN {
                        return None;
                    }
                    let delta = Self::upgrade_upkeep_delta(g, uid, target);
                    if self.solvent_or_hold && delta > 0.0 && income - delta < 0.0 {
                        return None;
                    }
                    let eff_gain = gain * f64::from(unit.hp.clamp(0, 100)) / 100.0;
                    (g.players[pid].gold - gold >= floor).then_some((
                        eff_gain / gold.max(1.0),
                        uid,
                        delta,
                    ))
                })
                .max_by(|a, b| a.0.total_cmp(&b.0).then_with(|| b.1.cmp(&a.1)));
            let Some((_, uid, delta)) = best else {
                break;
            };
            if g.apply(pid, &Action::UpgradeUnit { unit: uid }).is_err() {
                break;
            }
            income -= delta;
            upgraded += 1;
        }
        if upgraded > 0 {
            think!(self.journal(), Military, Decision,
                "Timing-push wave modernizes {upgraded} standing land unit(s)";
                "timing-push-upgrade-wave: upgraded ready hulls ahead of discretionary spending while keeping {floor:.0} Gold reserve");
        }
    }
}

#[cfg(test)]
mod tests;
