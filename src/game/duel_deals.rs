//! Trade items disabled by Multiplayer Helper 1.8.0 lobby presets.
//! See docs/CPL_DUELS.md and docs/CPL_FFA_MARKET.md.

use super::{DealItems, Game};
use serde::{Deserialize, Serialize};

mod barter;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DuelTrades {
    Ppl,
    RoyalRumble,
    /// Selected explicitly by the private FFA simulator. A CPL practice
    /// game may also be a team game and does not imply these terms.
    CplFfa,
}

impl DuelTrades {
    /// Choices for the two-player duel controls only.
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
        matches!(
            self.duel_trades,
            Some(DuelTrades::RoyalRumble | DuelTrades::CplFfa)
        )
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
        let lobby = match profile {
            DuelTrades::Ppl => "PPL duel",
            DuelTrades::RoyalRumble => "Royal Rumble duel",
            DuelTrades::CplFfa => "CPL FFA",
        };
        for items in [offer, request] {
            if !items.cities.is_empty() {
                return Err(format!("{lobby} terms exclude cities"));
            }
            if profile == DuelTrades::CplFfa && items.diplomatic_favor != 0.0 {
                return Err("CPL FFA terms exclude Diplomatic Favor".into());
            }
            if matches!(profile, DuelTrades::Ppl | DuelTrades::CplFfa)
                && !items.captured_spies.is_empty()
            {
                return Err(format!("{lobby} terms exclude captured spies"));
            }
            match profile {
                DuelTrades::Ppl => continue,
                DuelTrades::RoyalRumble | DuelTrades::CplFfa => {
                    if items.gold != 0.0 || items.gold_per_turn != 0.0 {
                        return Err(format!("{lobby} terms exclude Gold"));
                    }
                    if items.resources.iter().any(|(resource, &count)| {
                        count > 0
                            && self
                                .rules
                                .resources
                                .get(resource)
                                .is_some_and(|r| r.class == "strategic")
                    }) {
                        return Err(format!("{lobby} terms exclude strategic resources"));
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod ffa_tests;
#[cfg(test)]
mod tests;
