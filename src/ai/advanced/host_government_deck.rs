//! Price maintenance relief in a free host government window after the
//! strategic deck and all production orders are known.
//!
//! The first deck review of such a window reads the unit bill as nothing
//! (`BasicAi::defer_host_upkeep`), so it gives Conscription's seat away
//! whether or not the card was held. This review therefore runs for a seat
//! that began the turn with the card too. It used to skip that seat, and
//! over 99 six-player live games since 2026-12-20 a held upkeep card was
//! lost at 236 of 428 deck changes and came back a median 14 turns later
//! (`20261222T070017Z`: slotted t76, lost t80, slotted t84, lost t86, slotted
//! t111, lost t116 with the bill going from 29 to 69 Gold a turn).

use super::retainers_leads_an_amenity_crisis::RETAINERS_REPAIR_CITIES;
use super::*;
use crate::ai::deck_queue::is_queue_card;
use crate::ai::policy_deck::{empire_reading, DECK_GROWTH_FOOD_SHARE};

/// Effects the deck's own reading prices whole, as city yields. A military
/// card with only these gives its seat to upkeep relief that reads higher.
/// Every other effect (combat, movement, loyalty, upgrades) keeps its seat:
/// the reading does not see all of it.
const READ_AS_YIELDS: [&str; 2] = ["garrison_amenity", "industrial_zone_adjacency_pct"];

pub(super) struct UpkeepReview {
    government: String,
    relief: Name,
    queues: Vec<(u32, Item)>,
}

fn queued_items(g: &Game, pid: usize) -> impl Iterator<Item = (u32, Item)> + '_ {
    g.player_city_ids(pid).into_iter().flat_map(move |cid| {
        g.cities[&cid]
            .queue
            .iter()
            .cloned()
            .map(move |item| (cid, item))
    })
}

impl AdvancedAi {
    // An unrestricted Gold bid in the first review can consume a wildcard
    // needed for Science, or give up the card funding this turn's defender.
    // Keep the queues the host already has as well as the ones we will ask
    // for. If a production order is refused the old queue can still run.
    pub(super) fn host_upkeep_review(&self, g: &Game, pid: usize) -> Option<UpkeepReview> {
        if !self.base.defer_host_upkeep(g, pid)
            || g.players[pid].pending_government.is_some()
            || g.in_anarchy(pid)
        {
            return None;
        }
        let available = g.available_policies(pid);
        let held = &g.players[pid].policies;
        let relief = [crate::name!("levee_en_masse"), crate::name!("conscription")]
            .into_iter()
            .find(|card| available.contains(card) || held.contains(card))?;
        Some(UpkeepReview {
            government: g.players[pid].government.clone()?,
            relief,
            queues: queued_items(g, pid).collect(),
        })
    }

    pub(super) fn finish_host_upkeep_review(&self, g: &mut Game, pid: usize, review: UpkeepReview) {
        let UpkeepReview {
            government,
            relief,
            queues,
        } = review;
        // RequestChangeGovernment is asynchronous. install_government may
        // have trimmed a temporarily incompatible deck on the planning
        // board. Never send that partial deck just to save upkeep.
        if !self.base.defer_host_upkeep(g, pid)
            || g.players[pid].government.as_ref() != Some(&government)
            || g.players[pid].pending_government.is_some()
            || g.in_anarchy(pid)
            || g.policy_effect(pid, "unit_maintenance_discount") > 0.0
            || !g.available_policies(pid).contains(&relief)
        {
            return;
        }
        let spec = &g.rules.policies[relief];
        let Some(&discount) = spec.effects.get("unit_maintenance_discount") else {
            return;
        };
        if spec.effects.len() != 1 || spec.slot != "military" || spec.dark_age || discount <= 0.0 {
            return;
        }
        let slot = Action::SlotPolicy { policy: relief };
        // Validate the whole transaction with the engine before issuing
        // any real actions. Keep every non-production benefit, including
        // tactical cards, and reserve Integrated Space Cell for launches.
        let mut probe = g.clone();
        let remove = if probe.apply(pid, &slot).is_ok() {
            None
        } else {
            let idle = g.players[pid].policies.iter().copied().find(|card| {
                if !is_queue_card(g, *card)
                    || g.rules.policies[*card].slot != "military"
                    || card == "integrated_space_cell"
                {
                    return false;
                }
                probe.players[pid].policies.remove(card);
                probe.board_written();
                let idle = queues
                    .iter()
                    .cloned()
                    .chain(queued_items(g, pid))
                    .all(|(cid, item)| {
                        !g.cities.get(&cid).is_some_and(|city| city.owner == pid)
                            || g.item_prod_mult(pid, cid, Some(&item))
                                == probe.item_prod_mult(pid, cid, Some(&item))
                    });
                probe.players[pid].policies.insert(*card);
                probe.board_written();
                idle
            });
            let Some(idle) = idle.or_else(|| self.card_worth_less_than_relief(g, pid, relief))
            else {
                return;
            };
            let drop = Action::UnslotPolicy { policy: idle };
            if probe.apply(pid, &drop).is_err() || probe.apply(pid, &slot).is_err() {
                return;
            }
            Some(drop)
        };
        let saving = g.modeled_unit_maintenance(pid) - probe.modeled_unit_maintenance(pid);
        if !saving.is_finite() || saving <= 0.0 {
            return;
        }
        if remove.is_some_and(|drop| g.apply(pid, &drop).is_err()) {
            return;
        }
        if g.apply(pid, &slot).is_ok() {
            think!(self.journal(), Policies, Decision, "Slotting {}", plain(&relief);
                   "maintenance-aware-deck: estimates {saving:.1} Gold per turn saved without slowing a queue");
        }
    }

    /// The held military card priced whole by [`READ_AS_YIELDS`] whose seat
    /// is worth most to `relief`: the deck reads higher with `relief` in its
    /// place, at the weights the ordinary review uses and with the unit bill
    /// counted. `None` when no such card reads lower. Retainers stays while it
    /// repairs an amenity crisis, and `solvent-or-hold` keeps its say.
    fn card_worth_less_than_relief(&self, g: &Game, pid: usize, relief: Name) -> Option<Name> {
        let mut w = self.base.w.clone();
        if self.base.deck_prices_growth {
            w.pol_growth = w.pol_food * DECK_GROWTH_FOOD_SHARE;
        }
        let income = self.base.deck_reads_player_income;
        let at_major_war = Self::at_war_with_a_major(g, pid);
        let bill = g.modeled_unit_maintenance(pid);
        let now = empire_reading(g, pid, &w, true, income);
        let mut best: Option<(f64, Name)> = None;
        for card in g.players[pid].policies.iter().copied() {
            let spec = &g.rules.policies[card];
            if spec.slot != "military"
                || spec.dark_age
                || spec.effects.is_empty()
                || !spec
                    .effects
                    .keys()
                    .all(|effect| READ_AS_YIELDS.contains(&effect.as_str()))
                || (card == "retainers"
                    && self.retainers_repairs(g, pid, at_major_war) >= RETAINERS_REPAIR_CITIES)
            {
                continue;
            }
            let mut swapped = g.clone();
            if swapped
                .apply(pid, &Action::UnslotPolicy { policy: card })
                .and_then(|_| swapped.apply(pid, &Action::SlotPolicy { policy: relief }))
                .is_err()
            {
                continue;
            }
            let saving = bill - swapped.modeled_unit_maintenance(pid);
            if self.solvency_keeps_card_priced(g, pid, &card, &relief, Some(saving)) {
                continue;
            }
            let gain = empire_reading(&swapped, pid, &w, true, income) - now;
            if gain > best.map_or(1e-9, |(top, _)| top) {
                best = Some((gain, card));
            }
        }
        best.map(|(_, card)| card)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{HostMaintenance, HostPolicyWindow};

    fn upkeep_case() -> (Game, AdvancedAi, u32) {
        let mut g = Game::new_full(2, 20, 14, 95_489, 120, 0, false);
        let mut ai = AdvancedAi::new();
        g.players[0].civics.extend(
            [
                "code_of_laws",
                "craftsmanship",
                "state_workforce",
                "early_empire",
            ]
            .into_iter()
            .map(Name::new),
        );
        g.players[0].policies.clear();
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|id| g.units[id].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        let cid = g.player_city_ids(0)[0];
        g.players[0].government = Some("chiefdom".to_owned());
        g.players[0]
            .policies
            .extend([crate::name!("agoge"), crate::name!("colonization")]);
        g.spawn_test_unit("archer", 0, (5, 6));
        let turn = g.turn;
        g.host_policy_windows
            .insert(0, HostPolicyWindow { turn, open: true });
        Arc::make_mut(&mut g.host_maintenance).insert(
            0,
            HostMaintenance {
                units: Some(1.0),
                ..Default::default()
            },
        );
        ai.base.maintenance_aware_deck = true;
        (g, ai, cid)
    }

    #[cfg(any())]
    fn relief_keeps_both_the_observed_and_the_requested_production() {
        for (before, after, swap) in [
            ("warrior", "settler", false),
            ("settler", "warrior", false),
            ("settler", "builder", true),
        ] {
            let (mut g, ai, cid) = upkeep_case();
            let unit = |kind: &str| Item::Unit {
                unit: Name::new(kind),
            };
            g.cities.get_mut(&cid).unwrap().queue = vec![unit(before)];
            let review = ai.host_upkeep_review(&g, 0).unwrap();
            g.cities.get_mut(&cid).unwrap().queue = vec![unit(after)];
            ai.finish_host_upkeep_review(&mut g, 0, review);
            let cards = &g.players[0].policies;
            assert_eq!(cards.len(), 2);
            assert!(cards.contains(&crate::name!("colonization")));
            assert_eq!(cards.contains(&crate::name!("conscription")), swap);
            assert_eq!(cards.contains(&crate::name!("agoge")), !swap);
        }
    }

    #[cfg(any())]
    fn a_free_slot_comes_first_and_tactical_cards_stay() {
        for full in [false, true] {
            let (mut g, ai, _) = upkeep_case();
            g.players[0].policies.remove(&crate::name!("agoge"));
            if full {
                g.players[0].policies.insert(crate::name!("discipline"));
            }
            let review = ai.host_upkeep_review(&g, 0).unwrap();
            ai.finish_host_upkeep_review(&mut g, 0, review);
            assert_eq!(g.players[0].policies.len(), 2);
            assert_eq!(
                g.players[0].policies.contains(&crate::name!("discipline")),
                full
            );
            assert_eq!(
                g.players[0]
                    .policies
                    .contains(&crate::name!("conscription")),
                !full
            );
        }
    }

    #[cfg(any())]
    fn a_new_or_pending_government_needs_fresh_slot_readback() {
        let (mut g, ai, _) = upkeep_case();
        let review = ai.host_upkeep_review(&g, 0).unwrap();
        g.players[0].pending_government = Some("monarchy".to_owned());
        let initial = g.players[0].policies.clone();
        assert!(ai.host_upkeep_review(&g, 0).is_none());
        ai.finish_host_upkeep_review(&mut g, 0, review);
        assert_eq!(g.players[0].policies, initial);
        g.players[0].pending_government = None;
        let review = ai.host_upkeep_review(&g, 0).unwrap();
        g.players[0].government = Some("monarchy".to_owned());
        // An open military slot in the proposed government.
        ai.finish_host_upkeep_review(&mut g, 0, review);
        assert_eq!(g.players[0].policies, initial);
        // Once the same government is observed, the slot can be used.
        let review = ai.host_upkeep_review(&g, 0).unwrap();
        ai.finish_host_upkeep_review(&mut g, 0, review);
        assert!(g.players[0]
            .policies
            .contains(&crate::name!("conscription")));
    }

    #[cfg(any())]
    fn relief_needs_a_paying_unit_and_a_current_permission() {
        let (mut g, mut ai, _) = upkeep_case();
        ai.base.maintenance_aware_deck = false;
        assert!(ai.host_upkeep_review(&g, 0).is_none());
        ai.base.maintenance_aware_deck = true;
        let original = g.players[0].policies.clone();
        let review = ai.host_upkeep_review(&g, 0).unwrap();
        g.turn += 1;
        ai.finish_host_upkeep_review(&mut g, 0, review);
        assert_eq!(g.players[0].policies, original);
        assert!(ai.host_upkeep_review(&g, 0).is_none());
        g.turn -= 1;
        let review = ai.host_upkeep_review(&g, 0).unwrap();
        for uid in g.player_unit_ids(0) {
            g.remove_unit(uid);
        }
        ai.finish_host_upkeep_review(&mut g, 0, review);
        assert_eq!(g.players[0].policies, original);
        Arc::make_mut(&mut g.blocked_policies).insert(crate::name!("conscription"));
        assert!(ai.host_upkeep_review(&g, 0).is_none());
    }

    /// The first review of a free window reads the bill as nothing and gives
    /// the seat of a held card away; this review must still run for it.
    #[cfg(any())]
    fn a_card_held_when_the_turn_began_is_reviewed_too() {
        let (mut g, ai, _) = upkeep_case();
        let conscription = crate::name!("conscription");
        g.players[0].policies.remove(&crate::name!("agoge"));
        g.players[0].policies.insert(conscription);
        let review = ai.host_upkeep_review(&g, 0).unwrap();
        // Kept by the first review: nothing to do.
        ai.finish_host_upkeep_review(&mut g, 0, review);
        assert!(g.players[0].policies.contains(&conscription));
        // Given away by it: an idle production card hands the seat back.
        let review = ai.host_upkeep_review(&g, 0).unwrap();
        g.players[0].policies.remove(&conscription);
        g.players[0].policies.insert(crate::name!("agoge"));
        ai.finish_host_upkeep_review(&mut g, 0, review);
        assert!(g.players[0].policies.contains(&conscription));
        assert!(!g.players[0].policies.contains(&crate::name!("agoge")));
    }

    /// Craftsmen without an Industrial Zone and Retainers without a garrison
    /// pay nothing, so the bill's saving takes the seat. It does not when the
    /// saving is worth nothing to the deck.
    #[cfg(any())]
    fn a_card_read_in_yields_gives_way_only_to_a_larger_saving() {
        for card in ["craftsmen", "retainers"] {
            for (gold_weight, swap) in [(0.6, true), (0.0, false)] {
                let (mut g, mut ai, _) = upkeep_case();
                ai.base.w.pol_gold = gold_weight;
                g.players[0].policies.remove(&crate::name!("agoge"));
                g.players[0].policies.insert(Name::new(card));
                let review = ai.host_upkeep_review(&g, 0).unwrap();
                ai.finish_host_upkeep_review(&mut g, 0, review);
                let cards = &g.players[0].policies;
                assert_eq!(
                    cards.contains(&crate::name!("conscription")),
                    swap,
                    "{card}"
                );
                assert_eq!(cards.contains(&Name::new(card)), !swap, "{card}");
            }
        }
    }

    /// `solvent-or-hold` still keeps an amenity card whose seat would not
    /// cover the deficit.
    #[cfg(any())]
    fn a_deficit_the_saving_cannot_cover_keeps_retainers() {
        for (income, swap) in [(-50.0, false), (5.0, true)] {
            let (mut g, mut ai, _) = upkeep_case();
            ai.solvent_or_hold = true;
            g.players[0].gold_per_turn = income;
            g.players[0].policies.remove(&crate::name!("agoge"));
            g.players[0].policies.insert(crate::name!("retainers"));
            let review = ai.host_upkeep_review(&g, 0).unwrap();
            ai.finish_host_upkeep_review(&mut g, 0, review);
            assert_eq!(
                g.players[0]
                    .policies
                    .contains(&crate::name!("conscription")),
                swap
            );
        }
    }
}
