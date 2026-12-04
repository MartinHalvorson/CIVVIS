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

/// The spy cards, in the order the portfolio wants them.
pub(super) const DENIAL_SPY_CARDS: [&str; 2] = ["machiavellianism", "cryptography"];

impl AdvancedAi {
    /// The spy cards this seat's denial wants slotted now, in order: those
    /// the host offers or that are already slotted. Science uses a confirmed
    /// free window and an existing Spy posted to a rival further in the race.
    pub(super) fn denial_spy_cards(&self, g: &Game, pid: usize) -> Vec<&'static str> {
        if !self.space_denial_slots_the_spy_cards || !g.victory_conditions.science {
            return Vec::new();
        }
        let target = self.active_victory_target(g);
        if !matches!(
            target,
            Some(VictoryTarget::Culture | VictoryTarget::Domination)
        ) && !(target == Some(VictoryTarget::Science)
            && g.host_policy_change_window(pid) == Some(true))
        {
            return Vec::new();
        }
        let racers = self.denial_spy_racers(g, pid);
        if racers.is_empty()
            || (target == Some(VictoryTarget::Science)
                && !Self::science_spies_face_an_earlier_finish(g, pid, &racers))
        {
            return Vec::new();
        }
        let available = g.available_policies(pid);
        let offered = |card: &str| {
            let name = Name::new(card);
            g.rules.policies.contains_key(name)
                && (g.players[pid].policies.contains(&name) || available.contains(&name))
        };
        if target == Some(VictoryTarget::Science) {
            // The policy pass may start with Machiavellianism already in a
            // wildcard after changing governments. Marking it wanted can
            // lock out Cryptography, as in Pericles t184 against Kongo's
            // launched expedition. Preserve the mission-level bonus.
            return ["cryptography", "machiavellianism"]
                .into_iter()
                .find(|card| offered(card))
                .into_iter()
                .collect();
        }
        DENIAL_SPY_CARDS
            .into_iter()
            .filter(|card| offered(card))
            .collect()
    }

    fn science_spies_face_an_earlier_finish(
        g: &Game,
        pid: usize,
        racers: &BTreeSet<usize>,
    ) -> bool {
        let our_stages = Self::science_denial_stages(g, pid);
        let public_flight = |seat| {
            let stats = g.observed_public_empire_stats.get(&seat)?;
            stats.science_victory_points?;
            stats.science_victory_points_per_turn?;
            stats.science_victory_points_needed?;
            Self::science_expedition_clock(g, seat)
        };
        let our_flight = (our_stages == 4).then(|| public_flight(pid)).flatten();
        g.spies.values().any(|spy| {
            if spy.owner != pid || spy.captured_by.is_some() {
                return false;
            }
            let Some(city) = spy.city.and_then(|cid| g.cities.get(&cid)) else {
                return false;
            };
            if !racers.contains(&city.owner) {
                return false;
            }
            let their_stages = Self::science_denial_stages(g, city.owner);
            // Don't give up a diplomatic income card at the first rival
            // Spaceport. Once both expeditions have launched, stage count
            // alone cannot rank them.
            their_stages >= 2
                && (their_stages > our_stages
                    || (their_stages == 4
                        && our_flight
                            .zip(public_flight(city.owner))
                            .is_some_and(|(ours, theirs)| theirs > 0.0 && theirs < ours)))
        })
    }

    /// Whether `card` pays Culture or Tourism: a lane card the spy cards
    /// never pass (Collective Activism, +5% Culture per Suzerain).
    pub(super) fn denial_spy_card_spares(g: &Game, card: &str) -> bool {
        g.rules.policies.get(card).is_some_and(|spec| {
            spec.effects
                .keys()
                .any(|key| key.contains("culture") || key.contains("tourism"))
        })
    }

    pub(super) fn denial_spy_card_spares_research(rules: &crate::rules::Rules, card: &str) -> bool {
        rules.policies.get(card).is_some_and(|spec| {
            spec.effects.keys().any(|key| {
                key.contains("science")
                    || key.contains("space_project")
                    || key.starts_with("spaceport_")
                    // Natural Philosophy and Five-Year Plan pay Science
                    // through the Campus's adjacency rather than a Science key.
                    || key == "campus_adjacency_pct"
                    // Raj pays Science through a shared yield effect.
                    || key == "suzerain_all_yields"
            })
        })
    }

    /// Puts `cards` into `desired` just ahead of the first Diplomatic card
    /// neither in `protected` nor paying Culture or Tourism, or at the end
    /// when there is none. In the Science lane, available research cards
    /// also get first claim on any open Diplomatic slots.
    pub(super) fn place_denial_spy_cards<'a>(
        g: &Game,
        desired: &mut Vec<&'a str>,
        cards: &[&'a str],
        protected: &dyn Fn(&str) -> bool,
        science_seat: Option<usize>,
    ) {
        if cards.is_empty() {
            return;
        }
        desired.retain(|card| !cards.contains(card));
        let ordinary = desired
            .iter()
            .position(|card| {
                !protected(card)
                    && !Self::denial_spy_card_spares(g, card)
                    && g.rules
                        .policies
                        .get(card)
                        .is_some_and(|spec| spec.slot == "diplomatic")
            })
            .unwrap_or(desired.len());
        // A currently unslotted research card must also get the first chance
        // at its diplomatic slot. Protection against eviction alone cannot
        // reserve an empty slot.
        let after_research = if let Some(pid) = science_seat {
            let available = g.available_policies(pid);
            desired
                .iter()
                .rposition(|card| {
                    g.rules
                        .policies
                        .get(*card)
                        .is_some_and(|spec| spec.slot == "diplomatic")
                        && Self::denial_spy_card_spares_research(&g.rules, card)
                        && available.contains(&Name::new(card))
                })
                .map_or(0, |index| index + 1)
        } else {
            0
        };
        let at = ordinary.max(after_research);
        desired.splice(at..at, cards.iter().copied());
    }

    /// Whether a denial spy card `card`, at `rank` in `desired`, may take
    /// `current`'s slot: a Diplomatic card the portfolio ranks after it (or
    /// does not want), never a protected one, one paying Culture or Tourism,
    /// or another wanted spy card. A Science deck can upgrade an unneeded
    /// Machiavellianism to Cryptography.
    pub(super) fn denial_spy_card_may_displace(
        g: &Game,
        desired: &[&str],
        rank: usize,
        card: &str,
        current: &str,
        protected: &dyn Fn(&str) -> bool,
    ) -> bool {
        let upgrading_spy_card =
            card == "cryptography" && current == "machiavellianism" && !desired.contains(&current);
        DENIAL_SPY_CARDS.contains(&card)
            && (!DENIAL_SPY_CARDS.contains(&current) || upgrading_spy_card)
            && !protected(current)
            && !Self::denial_spy_card_spares(g, current)
            && g.rules
                .policies
                .get(current)
                .is_some_and(|spec| spec.slot == "diplomatic")
            && desired
                .iter()
                .position(|wanted| *wanted == current)
                .is_none_or(|theirs| theirs > rank)
    }

    /// Keep the ordinary deck's unwanted-card fallback when a Science Spy
    /// card fits a wildcard seat. Unlike a wanted donor, the unwanted card
    /// need not itself be Diplomatic. The caller still checks slot fit and
    /// affordability after this predicate.
    pub(super) fn science_denial_spy_card_may_displace(
        g: &Game,
        desired: &[&str],
        rank: usize,
        card: &str,
        current: &str,
        protected: &dyn Fn(&str) -> bool,
    ) -> bool {
        (!desired.contains(&current)
            && !protected(current)
            && !Self::denial_spy_card_spares(g, current)
            && !DENIAL_SPY_CARDS.contains(&current))
            || Self::denial_spy_card_may_displace(g, desired, rank, card, current, protected)
    }
}

#[cfg(test)]
mod tests;
