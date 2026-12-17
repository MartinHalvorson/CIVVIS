//! `space-denial-slots-the-spy-cards` (opt-in): a seat whose spy network is
//! answering a space race slots the two spy cards.
//!
//! Live Deity Kristina, 11-10 (10 rival Science losses, t168-198): the denial
//! genes fire on the culture lane (`racer-keeps-the-spies`,
//! `science-denial-trains-spies`, `science-denial-every-pad`), but the
//! network is thin and its Disrupts mostly fail. One to three Spies held at
//! t150 against a capacity of two to five; training ran at 15-50 Production
//! a turn for a 225-Production Spy; 8 of 32 Disrupt Rocketry runs against
//! the eventual winner pillaged the pad (host odds 0.25-0.37 at level one).
//! Machiavellianism (Diplomatic Service, Diplomatic slot: +50% Production
//! toward Spies, offensive operations 25% shorter) was on the menu on every
//! turn from t120 in all nine games read and slotted on none; Cryptography
//! (Cold War: our offensive Spies +1 level, enemy Spies -2 in our lands)
//! was slotted on 0-14 of 49-79 turns. The lane decks (`policies.rs`) do not
//! name Machiavellianism at all and rank Cryptography near their tail.
//!
//! While [`AdvancedAi::denial_spy_racers`] names a rival (a decisive space
//! racer, or under `space-denial-spies-from-rocketry` any rival holding
//! Rocketry) and the seat aims at Culture or Domination, this puts
//! Machiavellianism then Cryptography in the portfolio just ahead of the
//! first ordinary Diplomatic card, behind every emergency, defence, loyalty
//! and Nobel card and every card that pays Culture or Tourism (Collective
//! Activism), and lets them take a Diplomatic slot from an ordinary wanted
//! card ranked after them (Gunboat Diplomacy, Merchant Confederation). At a
//! confirmed free native policy window, a trailing Science seat with a Spy
//! already in the racer's territory can likewise fund its denial network.
//! The Science and space-program cards keep priority in that lane, and
//! Machiavellianism does not crowd out a usable Cryptography. Religion and
//! headless Science keep their decks unchanged. Exact no-op while the gene
//! is off.

use super::*;

impl AdvancedAi {}

#[cfg(test)]
mod tests;
