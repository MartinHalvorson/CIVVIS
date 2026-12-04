//! Save for one current land defender when the native wartime purchase
//! filter just declined the old unit, instead of buying a Monument with
//! the same gold. The native menu still owns the eventual purchase.

use super::*;
use crate::rules::UnitSpec;
use crate::setup::{GameSpeed, MapScript};

const GOLD_BANK_ONLINE_TURNS: f64 = 8.0;
const DEFENDER_POWER_GAIN: f64 = 10.0;

fn land_power(spec: &UnitSpec) -> Option<f64> {
    (spec.class == "military"
        && spec.promotion_class != "recon"
        && !spec.siege
        && matches!(spec.domain.as_deref(), None | Some("land"))
        && (spec.is_melee_capable() || spec.has_ranged_attack()))
    .then(|| spec.strength.max(spec.ranged_attack_strength()))
}

impl BasicAi {
    pub(super) fn native_wartime_defender_bank(
        &self,
        g: &Game,
        pid: usize,
        city_ids: &[u32],
        reserve: f64,
    ) -> Option<f64> {
        let player = &g.players[pid];
        if !self.obsolete_buys_read_our_techs
            || self.legacy_defender_purchases
            || self.minor
            || self.barb
            || pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.game_speed != GameSpeed::Online
            || g.map_script != MapScript::Continents
            || g.difficulty != "deity"
            || !player.gold_per_turn.is_finite()
            || player.gold_per_turn <= 0.0
            || !g.players.iter().any(|rival| {
                rival.id != pid
                    && rival.alive
                    && !rival.is_minor
                    && !rival.is_barbarian
                    && g.is_at_war(pid, rival.id)
            })
        {
            return None;
        }
        let available = player.gold - reserve;
        let reachable = available + GOLD_BANK_ONLINE_TURNS * player.gold_per_turn;
        let newest = Self::newest_owned_tech_era(g, pid);
        let mut bill: Option<f64> = None;
        for &cid in city_ids {
            let Some(training) = g.host_buildable.get(&cid) else {
                continue;
            };
            let Some(purchases) = g.host_purchasable.get(&cid) else {
                continue;
            };
            // The discarded native quote proves this city really sells land
            // defenders and calibrates its own Gold/Production multiplier.
            // Use the strongest discarded unit, not the cheapest weak one.
            let fallback = purchases
                .iter()
                .filter_map(|(key, quote)| {
                    let unit = key.strip_prefix("unit:")?;
                    if !Self::obsolete_by_tech_era(g, unit, newest) {
                        return None;
                    }
                    let price = quote
                        .gold
                        .filter(|gold| *gold > 0.0 && *gold <= available)?;
                    let power = land_power(g.rules.units.get(unit)?)?;
                    let cost = training.get(key)?.cost.filter(|cost| *cost > 0.0)?;
                    let exchange = price / cost;
                    (1.0..=8.0).contains(&exchange).then_some((power, exchange))
                })
                .max_by(|a, b| a.0.total_cmp(&b.0).then_with(|| b.1.total_cmp(&a.1)));
            let Some((old_power, exchange)) = fallback else {
                continue;
            };
            for (key, train) in training {
                let Some(unit) = key.strip_prefix("unit:") else {
                    continue;
                };
                if Self::obsolete_by_tech_era(g, unit, newest)
                    || !g
                        .rules
                        .units
                        .get(unit)
                        .and_then(land_power)
                        .is_some_and(|power| power >= old_power + DEFENDER_POWER_GAIN)
                {
                    continue;
                }
                // The host lists only affordable sales. Estimate the bill
                // from its same-city prices when there is no live Gold price;
                // this never makes a unit legal, and stops at the estimate.
                let Some(price) = purchases
                    .get(key)
                    .and_then(|offer| offer.gold)
                    .or_else(|| train.cost.map(|cost| exchange * cost))
                else {
                    continue;
                };
                if price > available && price <= reachable {
                    bill = Some(bill.map_or(price, |best| best.min(price)));
                }
            }
        }
        bill.map(|gold| reserve + gold)
    }
}
