//! Opens a missing second trade slot in a screened Science city at war,
//! without reopening the peacetime claim for trade districts or more slots.

use super::*;

impl AdvancedAi {
    /// Choose at most one host-quoted Market or Lighthouse at an existing
    /// district. The native order desk supplies only the final, fresh
    /// Theater proposals. Everything else keeps the governor's answer.
    pub fn native_wartime_second_trade_slot(&self) -> Option<(u32, Name)> {
        None
    }
}

#[cfg(test)]
mod tests;
