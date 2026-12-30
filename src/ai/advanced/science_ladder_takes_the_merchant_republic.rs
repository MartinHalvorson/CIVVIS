//! `science-ladder-takes-the-merchant-republic`: a Science seat on Monarchy
//! (or Theocracy) climbs sideways to the Merchant Republic before the
//! eight-slot gate.
//!
//! **Why (T11 Lv 5-8, 6-player Continents, Diplomatic and Religious victories
//! off, 2026-12-07/08).** The operator's 12-08 cell: 1 win in 63 at Deity,
//! 48 of the 62 losses a rival Science victory. Science-lane wins against
//! losses at Lv 7-8 had 4 Campuses against 2 at t75 and 13.5 districts against
//! 8-10 at t100 (King against Immortal/Deity); production per citizen is flat
//! across levels, so the shortfall is districts and land, not yields.
//!
//! Every Science seat of the cell with a run on disk (080107Z, 134730Z,
//! 171333Z, 172659Z, 180107Z, 145436Z) took Monarchy at t69-t94 and kept it
//! until Communism at t158-t163, about 80 turns. `government-ladder-2` (live
//! through the base) picks the cheapest gate to a government with more policy
//! slots than ours: Divine Right (340) from the four-slot Classical Republic,
//! then Class Struggle. Monarchy and the Merchant Republic both carry six
//! slots, so the Merchant Republic is a lateral move the ladder never takes,
//! and Exploration arrived at t170-t200 or never. Yet the Science priority list
//! the adopter plays ([`AdvancedAi::government_priorities`]) ranks the Merchant
//! Republic above Monarchy: in 172659Z the seat switched from Monarchy the
//! turn Exploration landed, at t200. Version one of the ladder chased
//! Exploration first for this lane, "so the civic chased is the government
//! that will actually be adopted"; version two's cheapest-gate rule lost that.
//!
//! In Gathering Storm the Merchant Republic grants +15% Production toward
//! districts and +10% Gold in cities with a Governor. Monarchy carries a second
//! military slot and a Housing per level of Walls. 180107Z's military slots
//! held Feudal Contract and Retainers at t100.
//!
//! **What the gene does.** Under `government-ladder-2`, inside its window
//! ([`GOVERNMENT_LADDER_WINDOW`], or the longer one while out-slotted), a
//! Science aim whose government is a six-slot one the Science list ranks below
//! the Merchant Republic (Monarchy, Theocracy) and that does not know
//! Exploration takes Exploration as the rung, ahead of the eight-slot gate.
//! From Monarchy at Divine Right the road is Military Tradition, Military
//! Training, Mercenaries and Exploration on top of Feudalism and Medieval
//! Faires, which the Class Struggle road needs anyway: about 950 culture of
//! detour (1,670 less the shared 720), against 16,430 to Class Struggle. The
//! four-slot rung is unchanged (Divine Right first, the cheaper gate), and
//! so is every other aim. Grep the journal for "toward exploration, which
//! science needs".
//!
//! Off: unchanged.

use super::*;

impl AdvancedAi {
    /// `Some("exploration")` while the gene sends a Science seat on a six-slot
    /// government the Science list ranks below the Merchant Republic to
    /// Exploration. `None` with the gene off, for another aim, before the
    /// six-slot rung, on the Merchant Republic or a government the list ranks
    /// above it, or once Exploration is known. The caller applies the ladder's
    /// window.
    pub(super) fn science_merchant_republic_rung(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
    ) -> Option<&'static str> {
        let auto_nobarb = self.large_no_barbarians_planning_game(g)
            && !g.players[pid].civics.contains(&crate::name!("ideology"));
        if !(self.science_ladder_takes_the_merchant_republic || auto_nobarb)
            || objective != GrandStrategy::Science
        {
            return None;
        }
        let player = &g.players[pid];
        if player.civics.contains(&crate::name!("exploration")) {
            return None;
        }
        let government = player.government.as_deref()?;
        let priorities = Self::government_priorities(objective, false);
        let rank = |name: &str| priorities.iter().position(|listed| *listed == name);
        let (Some(ours), Some(merchant)) = (rank(government), rank("merchant_republic")) else {
            return None;
        };
        if ours <= merchant {
            return None;
        }
        let capacity = |name: &str| {
            g.rules.governments.get(name).map_or(0, |spec| {
                spec.slots.military
                    + spec.slots.economic
                    + spec.slots.diplomatic
                    + spec.slots.wildcard
            })
        };
        if capacity(government) < capacity("merchant_republic") {
            return None;
        }
        g.rules
            .civics
            .get("exploration")
            .is_some()
            .then_some("exploration")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Science empire on Monarchy that knows the civics to Divine Right and
    /// Medieval Faires, not Exploration or anything past the Renaissance.
    fn board() -> Game {
        let mut g = Game::new_full(2, 40, 24, 79_174, 250, 0, false);
        g.current = 0;
        g.turn = 80;
        let known = [
            "code_of_laws",
            "foreign_trade",
            "early_empire",
            "craftsmanship",
            "state_workforce",
            "political_philosophy",
            "games_recreation",
            "defensive_tactics",
            "drama_poetry",
            "mysticism",
            "theology",
            "recorded_history",
            "civil_service",
            "divine_right",
            "feudalism",
            "medieval_faires",
        ];
        g.players[0].civics = known.iter().map(|civic| Name::new(civic)).collect();
        g.players[0].government = Some("monarchy".into());
        g.players[0].civic = None;
        for rival in g.players.iter_mut().skip(1) {
            rival.government = Some("monarchy".into());
        }
        g
    }

    fn ladder(gene: bool) -> AdvancedAi {
        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        ai.enable_government_ladder_2();
        if gene {
            ai.enable_science_ladder_takes_the_merchant_republic();
        }
        ai
    }

    /// Off, the rung from Monarchy is an eight-slot gate; on, Exploration.
    #[test]
    fn a_science_seat_on_monarchy_climbs_to_exploration() {
        let g = board();
        let off = ladder(false).government_ladder_rung(&g, 0, GrandStrategy::Science);
        assert!(
            off.is_some(),
            "fixture: the ladder still climbs from Monarchy"
        );
        assert_ne!(
            off,
            Some("exploration"),
            "off: Monarchy to Merchant Republic is lateral"
        );
        assert_eq!(
            ladder(true).government_ladder_rung(&g, 0, GrandStrategy::Science),
            Some("exploration")
        );
        assert_eq!(
            ladder(true).government_ladder_goal(&g, 0, GrandStrategy::Science),
            Some("exploration"),
            "the civic slot's ladder goal"
        );

        let mut theocracy = g.clone();
        theocracy.players[0].government = Some("theocracy".into());
        assert_eq!(
            ladder(true).government_ladder_rung(&theocracy, 0, GrandStrategy::Science),
            Some("exploration"),
            "Theocracy ranks below the Merchant Republic too"
        );
    }

    /// The four-slot rung, the Merchant Republic itself, a government above
    /// it, a known Exploration and another aim are all left alone.
    #[test]
    fn only_a_lateral_six_slot_science_seat_is_moved() {
        let g = board();
        let seat = ladder(true);

        let mut republic = g.clone();
        republic.players[0].government = Some("classical_republic".into());
        republic.players[0]
            .civics
            .remove(&crate::name!("divine_right"));
        assert_eq!(
            seat.science_merchant_republic_rung(&republic, 0, GrandStrategy::Science),
            None
        );
        assert_eq!(
            seat.government_ladder_rung(&republic, 0, GrandStrategy::Science),
            ladder(false).government_ladder_rung(&republic, 0, GrandStrategy::Science),
            "the four-slot rung is unchanged"
        );

        for government in ["merchant_republic", "communism"] {
            let mut above = g.clone();
            above.players[0].government = Some(government.into());
            assert_eq!(
                seat.science_merchant_republic_rung(&above, 0, GrandStrategy::Science),
                None,
                "{government}"
            );
        }

        let mut known = g.clone();
        known.players[0].civics.insert(crate::name!("exploration"));
        assert_eq!(
            seat.science_merchant_republic_rung(&known, 0, GrandStrategy::Science),
            None
        );

        for objective in [
            GrandStrategy::Culture,
            GrandStrategy::Conquest,
            GrandStrategy::Diplomacy,
        ] {
            assert_eq!(
                seat.science_merchant_republic_rung(&g, 0, objective),
                None,
                "{objective:?}"
            );
        }
    }

    /// Past the ladder's window nothing climbs, the gene's rung included.
    #[test]
    fn the_ladder_window_still_applies() {
        let mut late = board();
        late.turn = late.max_turns;
        assert_eq!(
            ladder(true).government_ladder_rung(&late, 0, GrandStrategy::Science),
            None
        );
    }

    #[test]
    fn large_no_barbarians_ladder_v3_takes_merchant_republic_before_ideology_with_parity() {
        let make_board = |barb: bool| {
            let mut options = crate::game::GameOptions::new(8, 76, 48, 79_199, 250, 0);
            options.barbarians = barb;
            let mut g = Game::new_with(options);
            for uid in g.units.keys().copied().collect::<Vec<_>>() {
                g.remove_unit(uid);
            }
            let cap = g.found_city_for(0, (10, 10), None);
            std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
                cap,
                crate::rules::Yields {
                    culture: 60.0,
                    ..Default::default()
                },
            );
            g.current = 0;
            g.turn = 80;
            let known = [
                "code_of_laws",
                "foreign_trade",
                "early_empire",
                "craftsmanship",
                "state_workforce",
                "political_philosophy",
                "games_recreation",
                "defensive_tactics",
                "drama_poetry",
                "mysticism",
                "theology",
                "recorded_history",
                "civil_service",
                "divine_right",
                "feudalism",
                "medieval_faires",
            ];
            g.players[0].civics = known.iter().map(|civic| Name::new(civic)).collect();
            g.players[0].government = Some("monarchy".into());
            g.players[0].civic = None;
            for rival in g.players.iter_mut().skip(1) {
                rival.government = Some("monarchy".into());
            }
            g
        };

        let mut sci = AdvancedAi::targeting(VictoryTarget::Science);
        sci.enable_government_ladder_3();
        assert!(!sci.science_ladder_takes_the_merchant_republic);

        let g = make_board(false);
        assert_eq!(
            sci.government_ladder_goal(&g, 0, GrandStrategy::Science),
            Some("exploration"),
            "large No-Barbarians Science on Monarchy climbs sideways to Exploration before Ideology"
        );

        let mut adaptive = AdvancedAi::new();
        adaptive.enable_government_ladder_3();
        assert_eq!(
            adaptive.government_ladder_goal(&g, 0, GrandStrategy::Expansion),
            Some("exploration"),
            "large No-Barbarians adaptive seat on Monarchy upgrades to Merchant Republic during Expansion"
        );

        // Once Ideology is known, go straight to Communism instead of detouring to Exploration.
        let mut late = g.clone();
        late.players[0].civics.insert(crate::name!("ideology"));
        assert_ne!(
            sci.government_ladder_goal(&late, 0, GrandStrategy::Science),
            Some("exploration")
        );

        // Parity: Barbarian-active boards and frozen rivals do not detour laterally.
        let with_barbs = make_board(true);
        assert_ne!(
            sci.government_ladder_goal(&with_barbs, 0, GrandStrategy::Science),
            Some("exploration")
        );
        let mut frozen = sci.clone();
        frozen.set_rival_rules_frozen();
        assert_ne!(
            frozen.government_ladder_goal(&g, 0, GrandStrategy::Science),
            Some("exploration")
        );
    }
}
