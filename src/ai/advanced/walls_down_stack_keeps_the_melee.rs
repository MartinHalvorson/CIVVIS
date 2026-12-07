//! `walls-down-stack-keeps-the-melee`: when `stacked-soldiers-step-apart`
//! breaks a stack on our own City Center whose walls are down (none built,
//! or knocked to zero), with an enemy soldier at war in sight within
//! [`STEP_OUT_THREAT_TILES`], the melee soldier that lends the city the most
//! defence keeps the centre and the Shooter steps out, in place of the
//! cleanup's usual "a Shooter keeps the tile".
//!
//! **The rule it serves.** Without standing walls a city's defence is its
//! garrison's melee strength (`Game::city_strength`; see
//! `anvil-garrisons-its-melee`): 15 with an Archer inside, 28 with a Heavy
//! Chariot, over a floor of the strongest unit built less ten. Behind walls
//! the city shoots and a Shooter inside is right, so standing walls change
//! nothing here. The Shooter steps to a tile beside the centre, where its
//! range still covers the ring.
//!
//! **When it does nothing.** The gene off; the tile not our City Center;
//! walls standing; no enemy soldier near; the usual keeper not a Shooter, a
//! Shooter with no movement left (it cannot step, so it keeps the tile), or
//! one guarding a civilian; no melee soldier of the stack lifting the city's
//! defence by [`GARRISON_GAIN`] over the Shooter's and the floor; or the
//! native duel capital's own keeper already chose.
//!
//! **Why (live T11/T12 games since 2026-12-05).** Of 521
//! `stacked-soldiers-step-apart` steps, 6 stepped a melee soldier off a
//! walls-down centre of ours with an enemy within three tiles and kept a
//! Shooter worth at least five less in melee. One was the capital
//! `civvis-t12-20261207T085410Z` Buda at t73: Buda bought a Heavy Chariot,
//! the Anvil read "the heavy_chariot holds the unwalled city and stays
//! inside | anvil-garrisons-its-melee: melee 28 inside against the archer's
//! 15; no walls stand", and this cleanup then moved the Chariot to (46, 27)
//! at frame 0 while the Archer kept the centre; the Archer still had two
//! moves and fired from it in frame 1. Buda (170 of 200 damage at t73) fell
//! at t74. The other five: Xi'an t56, t58 and t60 (`064351Z`, a Deity duel;
//! Heavy Chariot for an Archer each time; Xi'an fell at t60), Constantinople
//! t106 (`035951Z`, Pikeman for a Crossbowman) and Râ-Kedet t143 (`013226Z`,
//! Musketman for a Field Cannon).
//!
//! Stateless. Grep the journal for `walls-down-stack-keeps-the-melee:`.

use super::anvil_garrisons_its_melee::{melee_garrison, GARRISON_GAIN};
use super::stacked_shooter_steps_out::STEP_OUT_THREAT_TILES;
use super::*;

impl AdvancedAi {
    /// The melee soldier of `layer` that keeps our walls-down centre `tile`
    /// in place of `usual`, the cleanup's own keeper. `None` with the gene
    /// off and in every case the module lists.
    pub(super) fn walls_down_melee_keeper(
        &self,
        g: &Game,
        pid: usize,
        tile: Pos,
        layer: &[u32],
        usual: u32,
    ) -> Option<u32> {
        if !self.walls_down_stack_keeps_the_melee {
            return None;
        }
        let city = &g.cities[&g.city_at(tile)?];
        if city.owner != pid || city.wall_hp > 0 {
            return None;
        }
        if !Self::step_out_shooter(g, usual)
            || !Self::step_apart_can_step(g, usual)
            || self.step_out_guard(g, usual)
        {
            return None;
        }
        if Self::step_out_enemies(g, pid, tile, STEP_OUT_THREAT_TILES).is_empty() {
            return None;
        }
        melee_garrison(g, pid, tile, layer, Some(usual))
    }

    /// The journal line for a centre kept by its melee soldier.
    pub(super) fn note_walls_down_melee_keeper(
        &self,
        g: &Game,
        pid: usize,
        tile: Pos,
        keeper: u32,
        shooter: u32,
    ) {
        let unit = |uid: u32| &g.rules.units[g.units[&uid].kind];
        let enemies = Self::step_out_enemies(g, pid, tile, STEP_OUT_THREAT_TILES).len();
        let city = g
            .city_at(tile)
            .map(|cid| g.cities[&cid].name.clone())
            .unwrap_or_default();
        think!(self.journal(), Military, Decision,
            "The {} keeps {city}'s centre and the {} steps out",
            plain(g.units[&keeper].kind.as_str()), plain(g.units[&shooter].kind.as_str());
            "walls-down-stack-keeps-the-melee: no walls stand and {enemies} enemy soldier(s) are \
             within {STEP_OUT_THREAT_TILES} tiles; melee {:.0} inside against the {}'s {:.0} (a \
             gain of {GARRISON_GAIN:.0} or more is the bar); 6 of 521 live step-apart steps kept \
             the Shooter here, Buda fell the next turn",
            unit(keeper).strength, plain(g.units[&shooter].kind.as_str()), unit(shooter).strength);
    }
}
