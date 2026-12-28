//! Trade items disabled by two Multiplayer Helper 1.8.0 duel lobbies.
//! See docs/CPL_DUELS.md for the source settings and scope.

use super::{DealItems, Game};
use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DuelTrades {
    Ppl,
    RoyalRumble,
}

impl DuelTrades {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "ppl" => Some(Self::Ppl),
            "royal-rumble" => Some(Self::RoyalRumble),
            _ => None,
        }
    }
}

impl Game {
    pub(super) fn duel_bars_gold(&self) -> bool {
        self.duel_trades == Some(DuelTrades::RoyalRumble)
    }

    /// Gold can accompany a diplomatic proposal outside a TradeTerms bundle.
    pub(super) fn duel_bars_payment(&self, amounts: [f64; 4]) -> bool {
        self.duel_bars_gold() && amounts.into_iter().any(|v| v > 0.0)
    }

    /// Both sides of a gift, trade or peace offer must meet the same limits.
    /// The price of sending a delegation or an embassy is separate.
    pub(super) fn check_duel_items(
        &self,
        offer: &DealItems,
        request: &DealItems,
    ) -> Result<(), String> {
        let Some(profile) = self.duel_trades else {
            return Ok(());
        };
        for items in [offer, request] {
            if !items.cities.is_empty() {
                return Err("this duel excludes cities from deals".into());
            }
            match profile {
                DuelTrades::Ppl => {
                    if !items.captured_spies.is_empty() {
                        return Err("PPL duel terms exclude captured spies".into());
                    }
                }
                DuelTrades::RoyalRumble => {
                    if items.gold > 0.0 || items.gold_per_turn > 0.0 {
                        return Err("Royal Rumble duel terms exclude Gold".into());
                    }
                    if items.resources.iter().any(|(resource, &count)| {
                        count > 0
                            && self
                                .rules
                                .resources
                                .get(resource)
                                .is_some_and(|r| r.class == "strategic")
                    }) {
                        return Err("Royal Rumble duel terms exclude strategic resources".into());
                    }
                }
            }
        }
        Ok(())
    }
}
