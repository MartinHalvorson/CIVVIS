//! Combat Strength lost to an unpaid fuel bill.
//!
//! Every unit that burns a resource loses the same share of 20 Strength as
//! the share of that resource's bill its owner could not pay. Measured on live
//! combats (docs/FIDELITY.md, "What an unpaid fuel bill costs"). The engine used
//! to take 1 for each unit short.

use super::*;

/// `UNIT_MAX_STR_REDUCTION_INSUFFICIENT_RESOURCES`: nothing paid at all.
const UNPAID_FUEL_STRENGTH: f64 = 20.0;

/// Strength a unit loses when `paid` of the `needed` fuel was there. The host
/// cuts the unpaid share to a whole percent, that to a 256th, and the Strength it
/// costs to a whole number, so 4 of 5 costs 3 and not 4, and 4 of 9 costs 10 and
/// not 11.
pub(super) fn unpaid_fuel_penalty(paid: f64, needed: f64) -> i32 {
    if needed <= 0.0 || paid >= needed {
        return 0;
    }
    let percent = (100.0 * (needed - paid.max(0.0)) / needed + 1e-9).floor();
    let share = (percent * 256.0 / 100.0).floor() / 256.0;
    (UNPAID_FUEL_STRENGTH * share).floor() as i32
}

impl Game {
    /// What `u` fights with for its owner's unpaid bill, 0 or less: in every
    /// fight, whichever of its Strengths it fights with.
    #[inline]
    pub(super) fn unpaid_fuel_strength(&self, u: &Unit) -> f64 {
        let short = &self.players[u.owner].strategic_resource_shortages;
        if short.is_empty() {
            return 0.0;
        }
        let spec = &self.rules.units[u.kind];
        let penalty = spec
            .requires_resource
            .filter(|_| spec.resource_maintenance > 0.0)
            .and_then(|resource| short.get(&resource))
            .copied()
            .unwrap_or(0);
        -f64::from(penalty.clamp(0, 20))
    }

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
