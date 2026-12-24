//! Combat Strength lost to an unpaid fuel bill.
//!
//! Every unit that burns a resource loses the same share of 20 Strength as
//! the share of that resource's bill its owner could not pay, rounded down.
//! Measured on 1,068 combats of live games (docs/FIDELITY.md, "What an unpaid
//! fuel bill costs"). The engine used to take 1 for each unit short.

use super::*;

/// `UNIT_MAX_STR_REDUCTION_INSUFFICIENT_RESOURCES`: nothing paid at all.
const UNPAID_FUEL_STRENGTH: f64 = 20.0;

/// Strength a unit loses when `paid` of the `needed` fuel was there. The host
/// holds the paid share in single precision and cuts the fraction off, so 4 of
/// 5 costs 3 and not 4.
pub(super) fn unpaid_fuel_penalty(paid: f64, needed: f64) -> i32 {
    if needed <= 0.0 || paid >= needed {
        return 0;
    }
    let share = f64::from((paid.max(0.0) / needed) as f32);
    (UNPAID_FUEL_STRENGTH * (1.0 - share)).floor() as i32
}

impl Game {
    /// Read a live seat's penalties off its board: a stockpile at zero means
    /// the last bill took everything there was, which is one turn's income.
    pub(crate) fn read_unpaid_fuel(&mut self, pid: usize) {
        let mut needed: BTreeMap<Name, f64> = BTreeMap::new();
        for unit in self.units.values() {
            let spec = &self.rules.units[unit.kind];
            if unit.owner != pid || unit.free_upkeep || spec.resource_maintenance <= 0.0 {
                continue;
            }
            if let Some(resource) = spec.requires_resource.as_deref() {
                *needed.entry(Name::new(resource)).or_default() += spec.resource_maintenance;
            }
        }
        self.players[pid].strategic_resource_shortages.clear();
        for (resource, needed) in needed {
            if self.strategic_stockpile(pid, resource) > 0.0 {
                continue;
            }
            let paid = self.strategic_resource_rate(pid, resource.as_str());
            let penalty = unpaid_fuel_penalty(paid, needed);
            if penalty > 0 {
                self.players[pid]
                    .strategic_resource_shortages
                    .insert(resource, penalty);
            }
        }
    }
}

#[cfg(test)]
mod tests;
