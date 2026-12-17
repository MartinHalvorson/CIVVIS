//! `captives-come-home`: buy our captured Spies back from their captors when
//! the network needs the slots.
//!
//! ## Why
//!
//! In Gathering Storm a captured Spy is held by its captor and keeps its place
//! in our Spy capacity until a deal returns it; the host refuses a new Spy in
//! every city while the network looks short. The unit export drops the agent,
//! and until `captives_of_ours` (#4537) nothing on the seat could see one, nor
//! ask for it: the live bridge skipped every deal holding a captive.
//!
//! Live Deity Korea science lane, 2026-11-05, 11 games past turn 100: Spy
//! capacity 31% filled; under capacity on 511 of 733 turns, and on 374 of
//! those the host refused `UNIT_SPY` everywhere. Net of Spies in transit,
//! captives held about 116 / 103 / 96 / 63 / 45 slot-turns in 092403Z /
//! 095229Z / 081633Z / 074830Z / 093803Z. 092403Z held no Spy from turn 138
//! to its end at capacity 2, so nothing could Disrupt the winners' rockets
//! or steal another Eureka. A Spy that comes home also keeps its experience
//! and promotions; a new one starts over at level 1 for 225-262 Production.
//!
//! ## What the gene does
//!
//! Inert with the flag off. On, when the network wants its slots back
//! ([`AdvancedAi::captives_come_home_wanted`]: below capacity, and either
//! under half of it held or a space racer on the denial board, where a Spy in
//! place for Disrupt Rocketry is worth most), the live bridge asks one captor
//! at peace with us for one of our Spies (`buy CAPTIVE`) on that captor's
//! `RANSOM_CADENCE` turn. The rival names its price (EQUALIZE) and the mod
//! closes only on exactly that captive against Gold within the ceiling: the
//! treasury over `RANSOM_GOLD_RESERVE`, capped at `RANSOM_CEILING_MAX`, and
//! no ask under `RANSOM_CEILING_MIN` (all in `civvis_orders`, beside
//! `append_captive_ransom_order`). `Kind::OptIn`.
//!
//! `held` is the bridge's count of Spies on the map, so a Spy in transit
//! (lifted off at `SPY_TRAVEL_NEW_CITY`, re-created on arrival) reads as an
//! empty slot and the half-full test fires a little early. The ask still
//! needs a rival holding one of ours, and that captive is a lost slot
//! however many travel, so the cost is at most an ask declined.
//!
//! Proven on captured live input (`docs/gene_screens/fires/
//! captives-come-home.action-pairs.json`): six boards of civvis-20261105T111305Z
//! where Scythia held two of our Spies; every off arm holds, five on arms ask
//! Scythia (`buy CAPTIVE`, ceilings 125-200), the sixth holds for another deal
//! to the same rival that turn.
//!
//! ## Version 3: `captives-come-home-3`
//!
//! Versions 1 and 2 (which it carries) price a captive in Gold banked and
//! Favor. The captors price it mostly in Gold a turn, and the Space Race is
//! when we need the slot back. Live Emperor, Immortal and Deity 12-11 to
//! 12-13: 196 asks went out in 38 games and 5 closed. During a rival's
//! space race the captors named a median 990 Gold-equivalent (95 Gold and 36
//! a turn) against the 200 cap, while we banked a median 398 Gold and took
//! in 168 a turn. Over the 23 high-difficulty Small-map losses, all of them
//! rival Science victories, our Spies stood under capacity on a median 95%
//! of the race turns. In 183425Z the host kept all three of our slots for
//! captured agents from t161 ("0 Spy(s) held against a capacity of 3").
//! A Spy is worth that much there: a rival's next space project came a
//! median 17 turns after its last when one of our Disrupt Rocketry missions
//! succeeded in between, and 8 turns when none did.
//!
//! So while a rival races to space
//! ([`AdvancedAi::captives_come_home_prices_the_race`]: a met, living,
//! non-team major has landed a space project and has not launched its
//! Exoplanet Expedition), the bridge's ceiling adds half our net Gold a turn
//! at the mod's own 25-turn book for per-turn Gold
//! (`RANSOM_RACE_INCOME_SHARE`, `RANSOM_PER_TURN_BOOK` in `civvis_orders`),
//! capped at `RANSOM_RACE_CEILING_MAX`. A captor's ask in Gold a turn is then
//! held to about half our income, the version-1 Gold over its reserve
//! beside it. Off the race, or with the gene off, the ceiling is version 2's.

use super::*;

impl AdvancedAi {
    /// Whether `captives-come-home` is on, for the live bridge.
    pub fn captives_come_home_enabled(&self) -> bool {
        self.captives_come_home || self.captives_come_home_2 || self.captives_come_home_3
    }

    /// `captives-come-home-2`: whether the ransom offers Diplomatic Favor
    /// beside Gold. The AI took 38 Favor for 9 Gold a turn (225 on the book)
    /// in live sales, about 6 Gold a point, and named 474 Gold for one
    /// captive (civvis-20261105T154934Z turn 158), which the 200-Gold cap of
    /// version 1 never meets: Gold over 600 stood on 1% of the denial phase's
    /// turns, while the seat held 117-240 Favor all through that game. The
    /// bridge offers the bank over a reserve (30, or 120 while the bank is held
    /// for Congress, which on the live Deity lane is every turn past 100),
    /// capped at 150, and none while a rival stands at 15 or more Diplomatic
    /// Victory points or the seat races Diplomacy.
    pub fn captives_come_home_pays_favor(&self) -> bool {
        self.captives_come_home_2 || self.captives_come_home_3
    }

    /// `captives-come-home-3`: whether the ransom ceiling counts Gold a turn
    /// this turn: the gene on, the Science Victory on, and a met, living,
    /// non-team major that has landed a space project and has not launched
    /// its Exoplanet Expedition. Always false with the gene off.
    pub fn captives_come_home_prices_the_race(&self, g: &Game, pid: usize) -> bool {
        self.captives_come_home_3
            && g.victory_conditions.science
            && g.players.iter().any(|rival| {
                rival.id != pid
                    && rival.alive
                    && !rival.is_minor
                    && !rival.is_barbarian
                    && !g.same_team(pid, rival.id)
                    && g.has_met(pid, rival.id)
                    && Self::science_denial_stages(g, rival.id) >= 1
                    && !rival.science_projects.contains("exoplanet_expedition")
            })
    }

    /// Whether the network wants its captured agents back this turn: the gene
    /// on, `held` below `capacity`, and either under half of the capacity
    /// held or a space racer for the denial network to stand in. Always false
    /// with the gene off.
    pub fn captives_come_home_wanted(
        &self,
        g: &Game,
        pid: usize,
        held: usize,
        capacity: usize,
    ) -> bool {
        self.captives_come_home_enabled()
            && held < capacity
            && (held * 2 < capacity || !self.denial_spy_racers(g, pid).is_empty())
    }
}

#[cfg(test)]
mod tests;
