//! `culture-banks-for-the-bands`: from Ideology until Cold War, a seat aiming
//! at a Culture victory holds enough Faith back to buy its first four Rock
//! Bands on the turn they unlock.
//!
//! **Why (live Deity Pericles, 2026-11-08, 27 games).** Rock Bands are the
//! largest source of visitors, they open at Cold War, and they compound with
//! every concert a band survives. In the 25 turns before Cold War the seat
//! earned a median of 1,204 Faith and spent 1,094 of it, on Missionaries,
//! Walls, worship buildings and Great People, and reached the unlock with 241
//! banked. Native Pericles 20261109T011348Z-cont2 quoted its first four
//! Online bands at 300, 350, 400 and 450 Faith: 1,500 in total. The former
//! 900-Faith bank covered two of those bands, rather than four.
//!
//! **What the gene does.** While a live Culture target has researched Ideology
//! or is researching Ideology or Cold War, and Cold War is not yet known, the
//! Great Person, worship-building and religious-unit passes keep this bank on
//! top of their own reserves. It stands aside if a city was attacked in the
//! last few turns, and it does not touch the army's Faith. Naturalists wait
//! too: live 20261109T041324Z banked 404 Faith by t135, then bought one for
//! about 390 at t136, three turns before Cold War, and its first band came at
//! t142. A band returned about 14,000 tourism there for 150-200 Faith.
//! Once Cold War is known the ordinary band purchase spends the bank.
//!
//! ## `culture-bank-opens-at-nationalism`
//!
//! **Why (live Deity Kristina, 2026-11-10).** civvis-20261110T140731Z knew
//! Nationalism at t115 but never reached Ideology, so the bank above never
//! opened, and 1,370 Faith went on three Great People: an Artist (370 Faith,
//! t124) that then idled 27 turns, a Writer (450, t132) and a Scientist (550,
//! t144, "worth 8 to the recovery plan"). That is about the first four Online
//! Rock Bands, and a band returned 5-11 visitors in the Pericles games.
//! Nationalism is on the road to Cold War, so it is reached in every game that
//! reaches the bands, typically 30-40 turns before them.
//!
//! **What the gene does.** The same bank opens once Nationalism is known, and
//! from then on Faith buys no Great Person but a Writer, an Artist or a
//! Musician (the slot check in `advanced_great_people` still applies), and
//! none at all while the plan is Recovery. The under-fire release and the
//! army's own Faith are unchanged. Gold buyouts are unchanged.
//!
//! ## `band-bank-bars-people-under-fire`
//!
//! **Why (live Deity Pericles 20261110T232642Z, the strongest culture economy
//! we have had).** The bank stands aside for every pass while a city has
//! been attacked in the last four turns. At t122 Mycenae was under fire; the
//! seat held 2,111 Faith with Cold War one turn away, and at t123 the Great
//! Person pass bought out the Writer race for 1,990 Faith ("worth 35 to the
//! culture plan": its reserve read 100, not 1,600). Cold War landed at t124
//! with 62 Faith, so the first band came at t124 and the fourth at t134
//! instead of four on the unlock turn. 1,990 Faith is the first five Online
//! bands (300 + 350 + 400 + 450 + 500), and a band bought on the unlock turn
//! has the longest career; a Writer's two Great Works return a few Tourism a
//! turn. The release exists so the defence can spend; the Great Person pass
//! buys no defence.
//!
//! **What the gene does.** While a city is under fire, the Great Person pass
//! still leaves the bank (`culture_band_bank_for_people`). Every other pass
//! and the army's Faith keep the release; Cold War spends the bank on bands
//! as before.
//!
//! ## `culture-faith-waits-for-the-bands`
//!
//! **Why (Culture loop, 2027-01-02).** With every rule above on, the rated
//! Culture seat still paid 42% of its Faith from turn 100 to something other
//! than a Rock Band (300 Prince games at Online speed: Great People 11%,
//! worship buildings 8%, Missionaries 5%), most of it before Nationalism
//! opens the bank and after Cold War closes it. In 50 real Culture games the
//! seat knew Nationalism at turn 117 and Cold War at turn 137, and its Faith
//! bought 6.6 other things a game from turn 100 to Nationalism and 2.4 after
//! Cold War. A band bought on the unlock turn has the longest career.
//!
//! **What the gene does.** From turn 100 at Online speed (200 at Standard) a
//! Culture seat that plays the planning rules holds a bank no treasury
//! reaches, before and after the band civic. Every pass that leaves the bank
//! untouched therefore buys nothing: Great People, worship buildings, the
//! secondary religious campaign, Naturalists and Monumentality civilians. The
//! Missionary holds of `culture-bank-holds-the-counterweight` start at that
//! turn too, and keep their release at a rival faith's match point. The Rock
//! Band pass does not ask for the bank. The release while a city is under
//! fire, the army's Faith and the base governor's Builders are unchanged.
//!
//! **Keep the religious defence out of it.** A trial that gave the seat no
//! Faith price for anything but a band lost 45 of 300 games to a rival's
//! Religious victory, where this rule loses 27 and the seat without it 25:
//! the Missionaries, Apostles and Inquisitors the seat still buys (about 500
//! Faith a game from turn 100) are what stops a rival faith. See
//! `docs/eval/2027-01-02-culture-faith-waits-for-the-bands.md`.

use super::*;

/// The first four Rock Bands at Standard speed (600 + 700 + 800 + 900): 1,500
/// at Online, matching the host's quoted purchase costs.
const BAND_BANK_STANDARD: f64 = 3_000.0;

/// `culture-faith-waits-for-the-bands`: the turn at Standard speed from which
/// the whole of the Faith waits, 100 at Online.
const FAITH_WAITS_FROM_STANDARD: f64 = 200.0;

/// `culture-faith-waits-for-the-bands`: a bank that no treasury reaches, so a
/// pass that leaves the bank untouched buys nothing.
const FAITH_WAITS_BANK: f64 = 1.0e9;

/// Turns after an attack on a city during which the bank stands aside.
const BAND_BANK_UNDER_FIRE_TURNS: u32 = 4;

impl AdvancedAi {
    /// Whether the bank is open, so a Naturalist waits for the bands. Under
    /// planning rules, surplus Faith above `bank + naturalist_price` may still
    /// buy a Naturalist for National Parks while leaving the full Rock Band
    /// bank untouched (critical under BBG 7.5.1 where Space Race lands late).
    pub(super) fn culture_band_bank_holds_naturalists(&self, g: &Game, pid: usize) -> bool {
        let bank = self.culture_band_bank(g, pid);
        if bank <= 0.0 {
            return false;
        }
        if !self.plays_planning_rules() {
            return true;
        }
        let naturalist_price = g
            .player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| g.unit_purchase_cost(pid, cid, "naturalist", "faith"))
            .min_by(f64::total_cmp)
            .unwrap_or_else(|| g.naturalist_purchase_cost(pid));
        g.players[pid].faith + f64::EPSILON < bank + naturalist_price
    }

    /// The Faith the Great Person, worship-building and religious-unit passes
    /// must leave untouched. Zero with the gene off.
    pub(super) fn culture_band_bank(&self, g: &Game, pid: usize) -> f64 {
        self.culture_band_bank_held(g, pid, false)
    }

    /// `band-bank-bars-people-under-fire`: the bank the Great Person pass
    /// leaves untouched. With the gene on, a city under fire does not open it:
    /// that release exists for the defence, and the Great Person pass buys
    /// none. Equal to [`culture_band_bank`](Self::culture_band_bank) off.
    pub(super) fn culture_band_bank_for_people(&self, g: &Game, pid: usize) -> f64 {
        self.culture_band_bank_held(
            g,
            pid,
            self.band_bank_bars_people_under_fire || self.large_no_barbarians_planning_game(g),
        )
    }

    /// `culture-faith-waits-for-the-bands`: whether this seat's Faith waits for
    /// its Rock Bands now. From turn 100 at Online speed, before and after the
    /// band civic, for a live Culture target that plays the planning rules.
    pub(super) fn culture_faith_waits_now(&self, g: &Game) -> bool {
        self.culture_faith_waits_for_the_bands
            && self.plays_planning_rules()
            && !self.lane_lost
            && self.active_victory_target(g) == Some(VictoryTarget::Culture)
            && f64::from(g.turn) >= g.game_speed.scale(FAITH_WAITS_FROM_STANDARD)
    }

    fn culture_band_bank_held(&self, g: &Game, pid: usize, through_fire: bool) -> f64 {
        let banks_for_bands =
            self.culture_banks_for_the_bands || self.large_no_barbarians_planning_game(g);
        let waits = self.culture_faith_waits_now(g);
        if !(banks_for_bands || self.culture_bank_opens_at_nationalism || waits)
            || self.lane_lost
            || self.active_victory_target(g) != Some(VictoryTarget::Culture)
        {
            return 0.0;
        }
        if waits {
            // The defence keeps its release; the bands are bought by their own pass,
            // which does not ask for this bank.
            return if self.band_bank_under_fire(g, pid) && !through_fire {
                0.0
            } else {
                FAITH_WAITS_BANK
            };
        }
        let player = &g.players[pid];
        let band_civic = Self::rock_band_civic(g);
        if player.civics.contains(&band_civic) {
            return 0.0;
        }
        let nearing = if Self::rock_bands_unlock_at_cold_war(g) {
            (banks_for_bands
                && (player.civics.contains(&crate::name!("ideology"))
                    || matches!(player.civic.as_deref(), Some("ideology" | "cold_war"))))
                || (self.culture_bank_opens_at_nationalism
                    && player.civics.contains(&crate::name!("nationalism")))
        } else {
            // Under BBG 7.5.1 Rock Bands unlock at Space Race (Information Era)
            // rather than Cold War; do not freeze Faith at Nationalism/Ideology
            // while National Parks and Great Creators still drive Tourism.
            player.civics.contains(&crate::name!("cold_war"))
                || player.civic.as_deref() == Some(band_civic.as_str())
        };
        if !nearing || (self.band_bank_under_fire(g, pid) && !through_fire) {
            return 0.0;
        }
        g.game_speed.scale(BAND_BANK_STANDARD)
    }

    /// Whether a city of `pid` was attacked in the last few turns.
    fn band_bank_under_fire(&self, g: &Game, pid: usize) -> bool {
        g.player_city_ids(pid).iter().any(|cid| {
            let city = &g.cities[cid];
            city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= BAND_BANK_UNDER_FIRE_TURNS
        })
    }

    /// `culture-bank-opens-at-nationalism`: whether Faith may not buy out the
    /// `kind` race. From Nationalism a live Culture target spends Faith on
    /// Writers, Artists and Musicians only, and on none while `strategy` is
    /// Recovery. `false` with the gene off.
    pub(super) fn culture_bank_bars_faith_great_person(
        &self,
        g: &Game,
        pid: usize,
        strategy: GrandStrategy,
        kind: &str,
    ) -> bool {
        if !self.culture_bank_opens_at_nationalism
            || self.lane_lost
            || self.active_victory_target(g) != Some(VictoryTarget::Culture)
            || !g.players[pid].civics.contains(&crate::name!("nationalism"))
        {
            return false;
        }
        let is_creator = matches!(kind, "writer" | "artist" | "musician");
        if !is_creator || strategy != GrandStrategy::Recovery {
            return !is_creator;
        }
        // Whether Faith buys a soldier is asked last: it prices every city's Faith menu.
        let spare_creator_recovery = self.plays_planning_rules()
            && g.players[pid].faith >= g.game_speed.scale(2_000.0)
            && self.threatened_city(g, pid).is_none()
            && !self.faith_buys_a_soldier(g, pid);
        !spare_creator_recovery
    }

    /// `culture-bank-holds-the-counterweight`: whether a Culture seat's home
    /// religious defence (`religious_defense`) leaves its Faith for the Rock
    /// Bands instead of buying a counterweight Missionary against `threat`.
    /// From Nationalism on (the band bank's window, then the bands
    /// themselves), unless the faith's founder stands at the religious match
    /// point (`faith_at_match_point`), when the veto is worth the Faith.
    ///
    /// The counterweight buys ignore the band bank: live Deity Online Kristina
    /// 2026-11-10 bought 21 Missionaries (about 85 Faith each) from
    /// Nationalism on in 5 of 8 games (2, 3, 4, 5 and 7, three of the seven
    /// after Cold War), while 171451Z reached Cold War at t143 with 156 Faith
    /// and bought its first 300-Faith band at t161. One of 294 Pericles
    /// and Kristina ladder games from 11-06 to 11-10 ended in a rival's
    /// Religious victory (179 to a rival's Science). False with the gene off
    /// or for another target.
    pub(super) fn culture_bank_holds_counterweight(
        &self,
        g: &Game,
        pid: usize,
        threat: &str,
    ) -> bool {
        // `culture-faith-waits-for-the-bands` starts the hold at its own turn.
        if !self.culture_faith_waits_now(g)
            && (!self.culture_bank_holds_the_counterweight
                || self.lane_lost
                || self.active_victory_target(g) != Some(VictoryTarget::Culture)
                || !g.players[pid].civics.contains(&crate::name!("nationalism")))
        {
            return false;
        }
        let at_match_point = g.players.iter().any(|player| {
            player.id != pid
                && player.alive
                && player.religion.as_deref() == Some(threat)
                && self.faith_at_match_point(g, player.id)
        });
        if at_match_point {
            return false;
        }
        think!(self.journal(), Faith, Detail,
            "Holding the counterweight Missionary against {}", threat;
            "culture-bank-holds-the-counterweight: Nationalism is known and {} is short of match point; the Faith stays for the Rock Bands",
            threat);
        true
    }

    /// Whether a Culture seat from Nationalism onward holds secondary
    /// religious unit spending (including a founded religion's own
    /// Missionaries, Apostles, Gurus, Inquisitors, and Holy City guard) so
    /// its Faith stays available for Naturalists and Rock Bands. Stands aside
    /// whenever any living rival founder is at religious match point or
    /// religious victory denial is active. False with
    /// `culture-bank-holds-the-counterweight` off.
    pub(super) fn culture_bank_holds_secondary_religion(&self, g: &Game, pid: usize) -> bool {
        // `culture-faith-waits-for-the-bands` starts the hold at its own turn.
        if !self.culture_faith_waits_now(g)
            && (!self.culture_bank_holds_the_counterweight
                || self.lane_lost
                || self.active_victory_target(g) != Some(VictoryTarget::Culture)
                || !g.players[pid].civics.contains(&crate::name!("nationalism")))
        {
            return false;
        }
        let rival_at_match_point = g.players.iter().any(|player| {
            player.id != pid
                && player.alive
                && player.religion.is_some()
                && self.faith_at_match_point(g, player.id)
        });
        let denial_active = self
            .victory_denial(g, pid)
            .is_some_and(|(_, counter)| counter == GrandStrategy::Religion);
        !(rival_at_match_point || denial_active)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Action;
    use crate::setup::GameSpeed;

    fn board() -> Game {
        let mut g = Game::new_full(2, 30, 20, 79_208, 250, 0, false);
        g.current = 0;
        let unit = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit }).unwrap();
        g.turn = 120;
        g.players[0].civic = None;
        g
    }

    fn seat() -> AdvancedAi {
        let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
        ai.enable_culture_banks_for_the_bands();
        ai
    }

    fn known(g: &mut Game, civic: &str) {
        g.players[0].civics.insert(Name::new(civic));
    }

    #[test]
    fn off_holds_nothing() {
        let mut g = board();
        known(&mut g, "ideology");
        let ai = AdvancedAi::targeting(VictoryTarget::Culture);
        assert_eq!(ai.culture_band_bank(&g, 0), 0.0);
    }

    #[test]
    fn no_bank_before_the_ideology_window() {
        let g = board();
        assert_eq!(seat().culture_band_bank(&g, 0), 0.0);
    }

    #[test]
    fn researching_ideology_opens_the_bank() {
        let mut g = board();
        g.players[0].civic = Some("ideology".into());
        assert_eq!(
            seat().culture_band_bank(&g, 0),
            g.game_speed.scale(BAND_BANK_STANDARD)
        );
    }

    #[test]
    fn knowing_ideology_holds_the_bank() {
        let mut g = board();
        known(&mut g, "ideology");
        assert!(seat().culture_band_bank(&g, 0) > 0.0);
    }

    #[test]
    fn the_bank_covers_four_actual_band_purchases_at_each_speed() {
        for (speed, expected) in [
            (GameSpeed::Online, [300.0, 350.0, 400.0, 450.0]),
            (GameSpeed::Standard, [600.0, 700.0, 800.0, 900.0]),
        ] {
            let mut g = board();
            g.game_speed = speed;
            g.players[0].civ = "Greece".into();
            known(&mut g, "ideology");
            let bank = seat().culture_band_bank(&g, 0);

            // Price by executing purchases, including the per-copy increase,
            // on a throwaway board where the unit has just unlocked.
            let mut unlocked = g.clone();
            known(&mut unlocked, "cold_war");
            unlocked.players[0].faith = 10_000.0;
            let city = unlocked.player_city_ids(0)[0];
            let mut spent = 0.0;
            for price in expected {
                let before = unlocked.players[0].faith;
                unlocked
                    .apply(
                        0,
                        &Action::Buy {
                            city,
                            unit: crate::name!("rock_band"),
                            formation: 0,
                            currency: "faith".into(),
                        },
                    )
                    .unwrap();
                assert_eq!(before - unlocked.players[0].faith, price);
                spent += price;
                // Each next purchase needs its civilian tile free; its price
                // still counts every earlier purchase after the unit leaves.
                let band = unlocked
                    .player_unit_ids(0)
                    .into_iter()
                    .find(|uid| unlocked.units[uid].kind == "rock_band")
                    .unwrap();
                unlocked.remove_unit(band);
            }
            assert_eq!(bank, spent);
        }
    }

    #[test]
    fn naturalists_wait_only_while_the_bank_is_open() {
        let mut g = board();
        assert!(!seat().culture_band_bank_holds_naturalists(&g, 0));
        known(&mut g, "ideology");
        assert!(seat().culture_band_bank_holds_naturalists(&g, 0));
        known(&mut g, "cold_war");
        assert!(!seat().culture_band_bank_holds_naturalists(&g, 0));
    }

    #[test]
    fn cold_war_releases_the_bank() {
        let mut g = board();
        known(&mut g, "ideology");
        known(&mut g, "cold_war");
        assert_eq!(seat().culture_band_bank(&g, 0), 0.0);
    }

    #[test]
    fn a_city_under_attack_releases_the_bank() {
        let mut g = board();
        known(&mut g, "ideology");
        let city = g.player_city_ids(0)[0];
        g.cities.get_mut(&city).unwrap().last_attacked = g.turn - 1;
        assert_eq!(seat().culture_band_bank(&g, 0), 0.0);
        g.cities.get_mut(&city).unwrap().last_attacked = g.turn - 5;
        assert!(seat().culture_band_bank(&g, 0) > 0.0);
    }

    #[test]
    fn under_fire_the_bank_stays_shut_to_great_people_only_with_the_gene() {
        let mut g = board();
        known(&mut g, "ideology");
        let city = g.player_city_ids(0)[0];
        g.cities.get_mut(&city).unwrap().last_attacked = g.turn - 1;
        let mut ai = seat();
        assert_eq!(ai.culture_band_bank_for_people(&g, 0), 0.0);
        ai.enable_band_bank_bars_people_under_fire();
        let held = g.game_speed.scale(BAND_BANK_STANDARD);
        assert_eq!(ai.culture_band_bank_for_people(&g, 0), held);
        // The defence's release is unchanged.
        assert_eq!(ai.culture_band_bank(&g, 0), 0.0);
        // Cold War spends the bank on the bands as before.
        known(&mut g, "cold_war");
        assert_eq!(ai.culture_band_bank_for_people(&g, 0), 0.0);
    }

    #[test]
    fn only_a_culture_target_banks() {
        let mut g = board();
        known(&mut g, "ideology");
        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        ai.enable_culture_banks_for_the_bands();
        assert_eq!(ai.culture_band_bank(&g, 0), 0.0);
    }

    fn nationalism_seat() -> AdvancedAi {
        let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
        ai.enable_culture_bank_opens_at_nationalism();
        ai
    }

    #[test]
    fn nationalism_opens_the_bank_only_with_the_gene() {
        let mut g = board();
        known(&mut g, "nationalism");
        assert_eq!(seat().culture_band_bank(&g, 0), 0.0);
        assert_eq!(
            nationalism_seat().culture_band_bank(&g, 0),
            g.game_speed.scale(BAND_BANK_STANDARD)
        );
        assert!(nationalism_seat().culture_band_bank_holds_naturalists(&g, 0));
        known(&mut g, "cold_war");
        assert_eq!(nationalism_seat().culture_band_bank(&g, 0), 0.0);
    }

    #[test]
    fn the_nationalism_bank_waits_for_nationalism_and_stands_aside_under_fire() {
        let mut g = board();
        assert_eq!(nationalism_seat().culture_band_bank(&g, 0), 0.0);
        known(&mut g, "nationalism");
        let city = g.player_city_ids(0)[0];
        g.cities.get_mut(&city).unwrap().last_attacked = g.turn - 1;
        assert_eq!(nationalism_seat().culture_band_bank(&g, 0), 0.0);
        let mut science = AdvancedAi::targeting(VictoryTarget::Science);
        science.enable_culture_bank_opens_at_nationalism();
        g.cities.get_mut(&city).unwrap().last_attacked = 0;
        assert_eq!(science.culture_band_bank(&g, 0), 0.0);
    }

    #[test]
    fn from_nationalism_faith_buys_only_the_lane_creators() {
        let mut g = board();
        let ai = nationalism_seat();
        for kind in ["scientist", "engineer", "merchant", "artist"] {
            assert!(!ai.culture_bank_bars_faith_great_person(&g, 0, GrandStrategy::Culture, kind));
        }
        known(&mut g, "nationalism");
        for kind in ["scientist", "engineer", "merchant", "general", "prophet"] {
            assert!(ai.culture_bank_bars_faith_great_person(&g, 0, GrandStrategy::Culture, kind));
        }
        for kind in ["writer", "artist", "musician"] {
            assert!(!ai.culture_bank_bars_faith_great_person(&g, 0, GrandStrategy::Culture, kind));
            assert!(ai.culture_bank_bars_faith_great_person(&g, 0, GrandStrategy::Recovery, kind));
        }
        // Off, a released lane, or another target bars nothing.
        let off = AdvancedAi::targeting(VictoryTarget::Culture);
        assert!(!off.culture_bank_bars_faith_great_person(
            &g,
            0,
            GrandStrategy::Recovery,
            "scientist"
        ));
        let mut released = nationalism_seat();
        released.lane_lost = true;
        assert!(!released.culture_bank_bars_faith_great_person(
            &g,
            0,
            GrandStrategy::Recovery,
            "scientist"
        ));
        let mut science = AdvancedAi::targeting(VictoryTarget::Science);
        science.enable_culture_bank_opens_at_nationalism();
        assert!(!science.culture_bank_bars_faith_great_person(
            &g,
            0,
            GrandStrategy::Science,
            "scientist"
        ));
    }

    #[test]
    fn a_released_lane_spends_freely() {
        let mut g = board();
        known(&mut g, "ideology");
        let mut ai = seat();
        ai.lane_lost = true;
        assert_eq!(ai.culture_band_bank(&g, 0), 0.0);
    }

    fn counterweight_seat() -> AdvancedAi {
        let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
        ai.enable_culture_bank_holds_the_counterweight();
        ai
    }

    #[test]
    fn counterweight_hold_opens_at_nationalism_on_a_culture_seat_only() {
        let mut g = board();
        g.players[1].religion = Some("buddhism".into());
        let ai = counterweight_seat();
        assert!(
            !ai.culture_bank_holds_counterweight(&g, 0, "buddhism"),
            "before Nationalism the shipped defence buys"
        );
        known(&mut g, "nationalism");
        assert_eq!(
            ai.culture_bank_holds_counterweight(&g, 0, "buddhism"),
            !ai.faith_at_match_point(&g, 1)
        );
        assert!(
            !ai.faith_at_match_point(&g, 1),
            "the fixture is short of match point"
        );
        assert!(ai.culture_bank_holds_counterweight(&g, 0, "buddhism"));
        known(&mut g, "cold_war");
        assert!(
            ai.culture_bank_holds_counterweight(&g, 0, "buddhism"),
            "the Rock Bands keep the Faith after Cold War too"
        );

        let off = AdvancedAi::targeting(VictoryTarget::Culture);
        assert!(!off.culture_bank_holds_counterweight(&g, 0, "buddhism"));
        let mut science = AdvancedAi::targeting(VictoryTarget::Science);
        science.enable_culture_bank_holds_the_counterweight();
        assert!(!science.culture_bank_holds_counterweight(&g, 0, "buddhism"));
        let mut lost = counterweight_seat();
        lost.lane_lost = true;
        assert!(!lost.culture_bank_holds_counterweight(&g, 0, "buddhism"));
    }

    #[test]
    fn founder_religious_defense_and_secondary_spending_keep_faith_for_bands() {
        let mut g = Game::new_full(4, 30, 20, 79_208, 250, 0, false);
        for pid in 0..4 {
            g.current = pid;
            let settler = g
                .player_unit_ids(pid)
                .into_iter()
                .find(|uid| g.units[uid].kind == "settler")
                .unwrap();
            g.apply(pid, &Action::FoundCity { unit: settler }).unwrap();
        }
        g.current = 0;
        g.turn = 140;
        g.players[0].religion = Some("catholicism".into());
        g.players[1].religion = Some("buddhism".into());
        let cap0 = g.player_city_ids(0)[0];
        let city0 = g.cities.get_mut(&cap0).unwrap();
        let pos0 = city0.pos;
        city0.districts.insert(crate::name!("holy_site"), pos0);
        city0.buildings.push(crate::name!("shrine"));
        city0.pressure.insert("catholicism".into(), 300.0);
        city0.pressure.insert("buddhism".into(), 200.0);
        g.players[0].faith = 900.0;

        let mut ai = counterweight_seat();
        assert!(!ai.culture_bank_holds_secondary_religion(&g, 0));

        known(&mut g, "nationalism");
        assert!(
            ai.culture_bank_holds_secondary_religion(&g, 0),
            "secondary religious spending holds from Nationalism when rivals are short of match point"
        );
        let faith_before = g.players[0].faith;
        ai.religious_defense(&mut g, 0, "buddhism");
        assert_eq!(
            g.players[0].faith, faith_before,
            "a Culture founder must not spend Rock Band Faith in religious_defense below match point"
        );

        known(&mut g, "cold_war");
        assert!(
            ai.culture_bank_holds_secondary_religion(&g, 0),
            "secondary religious spending stays held after Cold War so Rock Bands get the Faith"
        );
        ai.religious_defense(&mut g, 0, "buddhism");
        assert_eq!(g.players[0].faith, faith_before);

        // Once the rival founder reaches match point (3 of 4 majors converted),
        // religious defense stands back up.
        for pid in 1..4 {
            let cid = g.player_city_ids(pid)[0];
            g.cities
                .get_mut(&cid)
                .unwrap()
                .pressure
                .insert("buddhism".into(), 1_000.0);
        }
        assert!(ai.faith_at_match_point(&g, 1));
        assert!(!ai.culture_bank_holds_secondary_religion(&g, 0));
        assert!(!ai.culture_bank_holds_counterweight(&g, 0, "buddhism"));

        // With the gene off, nothing is held.
        let off = AdvancedAi::targeting(VictoryTarget::Culture);
        assert!(!off.culture_bank_holds_secondary_religion(&g, 0));
    }

    #[test]
    fn unthreatened_recovery_with_deep_faith_bank_allows_creator_patronage() {
        let mut g = board();
        known(&mut g, "nationalism");
        g.players[0].faith = g.game_speed.scale(2_500.0);
        let ai = nationalism_seat();
        assert!(
            !ai.culture_bank_bars_faith_great_person(&g, 0, GrandStrategy::Recovery, "artist"),
            "surplus Faith in unthreatened non-Chapel Recovery allows Great Artist patronage"
        );
        assert!(
            ai.culture_bank_bars_faith_great_person(&g, 0, GrandStrategy::Recovery, "scientist"),
            "non-creator Great People remain barred"
        );
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Culture);
        frozen.victory_planning = false;
        frozen.enable_culture_bank_opens_at_nationalism();
        assert!(frozen.culture_bank_bars_faith_great_person(
            &g,
            0,
            GrandStrategy::Recovery,
            "artist"
        ));
    }

    fn waiting_seat() -> AdvancedAi {
        let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
        ai.enable_culture_faith_waits_for_the_bands();
        ai
    }

    #[test]
    fn faith_waits_from_turn_100_at_online_before_and_after_the_band_civic() {
        let mut g = board();
        g.game_speed = GameSpeed::Online;
        g.turn = 99;
        assert_eq!(waiting_seat().culture_band_bank(&g, 0), 0.0);
        assert!(!waiting_seat().culture_band_bank_holds_naturalists(&g, 0));
        g.turn = 100;
        assert_eq!(waiting_seat().culture_band_bank(&g, 0), FAITH_WAITS_BANK);
        assert_eq!(
            waiting_seat().culture_band_bank_for_people(&g, 0),
            FAITH_WAITS_BANK
        );
        g.players[0].faith = 50_000.0;
        assert!(
            waiting_seat().culture_band_bank_holds_naturalists(&g, 0),
            "no treasury reaches the bank, so a Naturalist waits too"
        );
        known(&mut g, "cold_war");
        assert_eq!(
            waiting_seat().culture_band_bank(&g, 0),
            FAITH_WAITS_BANK,
            "the bands keep the Faith once they can be bought"
        );
        // Twice as late at Standard speed.
        g.game_speed = GameSpeed::Standard;
        g.turn = 199;
        assert_eq!(waiting_seat().culture_band_bank(&g, 0), 0.0);
        g.turn = 200;
        assert_eq!(waiting_seat().culture_band_bank(&g, 0), FAITH_WAITS_BANK);
    }

    #[test]
    fn a_city_under_fire_releases_the_waiting_faith_for_the_defence() {
        let mut g = board();
        g.game_speed = GameSpeed::Online;
        let city = g.player_city_ids(0)[0];
        g.cities.get_mut(&city).unwrap().last_attacked = g.turn - 1;
        let mut ai = waiting_seat();
        assert_eq!(ai.culture_band_bank(&g, 0), 0.0);
        assert_eq!(ai.culture_band_bank_for_people(&g, 0), 0.0);
        // `band-bank-bars-people-under-fire` keeps the Great Person pass out, as before.
        ai.enable_band_bank_bars_people_under_fire();
        assert_eq!(ai.culture_band_bank(&g, 0), 0.0);
        assert_eq!(ai.culture_band_bank_for_people(&g, 0), FAITH_WAITS_BANK);
        g.cities.get_mut(&city).unwrap().last_attacked = g.turn - 5;
        assert_eq!(ai.culture_band_bank(&g, 0), FAITH_WAITS_BANK);
    }

    #[test]
    fn only_a_planning_culture_seat_with_a_live_lane_waits() {
        let mut g = board();
        g.game_speed = GameSpeed::Online;
        assert!(waiting_seat().culture_faith_waits_now(&g));
        let off = AdvancedAi::targeting(VictoryTarget::Culture);
        assert!(!off.culture_faith_waits_now(&g));
        assert_eq!(off.culture_band_bank(&g, 0), 0.0);
        let mut science = AdvancedAi::targeting(VictoryTarget::Science);
        science.enable_culture_faith_waits_for_the_bands();
        assert!(!science.culture_faith_waits_now(&g));
        let mut released = waiting_seat();
        released.lane_lost = true;
        assert!(!released.culture_faith_waits_now(&g));
        assert_eq!(released.culture_band_bank(&g, 0), 0.0);
        // A frozen rival does not play the planning rules.
        let mut frozen = waiting_seat();
        frozen.victory_planning = false;
        assert!(!frozen.culture_faith_waits_now(&g));
        assert_eq!(frozen.culture_band_bank(&g, 0), 0.0);
    }

    #[test]
    fn the_missionary_holds_start_with_the_wait() {
        let mut g = board();
        g.game_speed = GameSpeed::Online;
        g.players[1].religion = Some("buddhism".into());
        let ai = waiting_seat();
        assert!(
            !ai.faith_at_match_point(&g, 1),
            "the fixture is short of match point"
        );
        g.turn = 99;
        assert!(!ai.culture_bank_holds_counterweight(&g, 0, "buddhism"));
        assert!(!ai.culture_bank_holds_secondary_religion(&g, 0));
        // Nationalism is not known: the wait alone holds the Missionaries.
        g.turn = 100;
        assert!(ai.culture_bank_holds_counterweight(&g, 0, "buddhism"));
        assert!(ai.culture_bank_holds_secondary_religion(&g, 0));
    }

    #[test]
    fn surplus_faith_above_band_bank_unfreezes_naturalist_purchases() {
        let mut g = board();
        known(&mut g, "nationalism");
        let ai = nationalism_seat();
        let bank = ai.culture_band_bank(&g, 0);
        let nat_price = g.naturalist_purchase_cost(0);
        assert!(bank > 0.0 && nat_price > 0.0);

        g.players[0].faith = bank + nat_price - 10.0;
        assert!(
            ai.culture_band_bank_holds_naturalists(&g, 0),
            "Faith that would dip into the Rock Band bank still holds Naturalists"
        );

        g.players[0].faith = bank + nat_price + 10.0;
        assert!(
            !ai.culture_band_bank_holds_naturalists(&g, 0),
            "surplus Faith above band_bank + naturalist_price buys Naturalists without draining the bank"
        );
    }
}
