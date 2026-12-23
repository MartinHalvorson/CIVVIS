//! ⭐ `--rival-lanes` (2026-12-22): the victory each `firaxis-faithful` chair
//! plays for, drawn from weights the batch states.
//!
//! **Why.** A chair's lane comes from `LIVE_IMMORTAL_LANES`, fitted to 639
//! Deity games before the RHAI v5 mod: 78% of chairs aim at Science and 12% at
//! Culture. Since 2026-12-20 every live game is against RHAI v5, which wins on
//! Culture about as often as on Science. A rule that answers a Culture race
//! reads as nothing in a field where Culture wins one rival victory in twenty.
//!
//! **What it does.** Each chair's lane is drawn from the stated weights,
//! hashed from the seed and the chair as the ordinary draw is, so chairs and
//! neighbouring seeds stay independent. An explicit Culture rival skips the
//! automatic Deity handover to Science. Other decisions, including whether
//! to change course later, still belong to the usual controller. Without the
//! flag every field plays as it did.
use civvis::ai::{AdvancedAi, VictoryTarget};
use civvis::rng::Rng;

/// Salt for [`RivalLanes::draw`]'s hash: a stream of its own, so stating the
/// ordinary weights does not reproduce the ordinary draw chair by chair.
const SALT: u64 = 0x1A4E_5F0A_11CE_D0B5;

/// The name of a chair with no target, which picks its own lane.
const OWN_CHOICE: &str = "own-choice";

/// The lanes the rival chairs draw from, with their weights.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RivalLanes(Vec<(Option<VictoryTarget>, u64)>);

impl RivalLanes {
    /// `lane:weight[,lane:weight]`, a lane being a victory or `own-choice`.
    pub fn parse(spec: &str) -> Result<RivalLanes, String> {
        let mut lanes: Vec<(Option<VictoryTarget>, u64)> = Vec::new();
        for part in spec.split(',').map(str::trim) {
            let (name, weight) = part
                .split_once(':')
                .ok_or_else(|| format!("{part:?} is not lane:weight"))?;
            let lane = match name.trim() {
                OWN_CHOICE => None,
                name => Some(name.parse::<VictoryTarget>()?),
            };
            let weight: u64 = weight
                .trim()
                .parse()
                .map_err(|_| format!("{weight:?} is not a whole weight"))?;
            if weight == 0 || weight > 1_000_000 {
                return Err(format!("{part:?}: a weight is 1 to 1000000"));
            }
            if lanes.iter().any(|&(known, _)| known == lane) {
                return Err(format!("{:?} is named twice", name.trim()));
            }
            lanes.push((lane, weight));
        }
        Ok(RivalLanes(lanes))
    }

    /// The lanes that aim at a victory, to check against the ones left on.
    pub fn targets(&self) -> impl Iterator<Item = VictoryTarget> + '_ {
        self.0.iter().filter_map(|&(lane, _)| lane)
    }

    /// The lane chair `offset` of the game on `seed` plays for; `None` picks
    /// its own.
    pub fn draw(&self, seed: u64, offset: usize) -> Option<VictoryTarget> {
        let total: u64 = self.0.iter().map(|&(_, weight)| weight).sum();
        let mut rng = Rng::new(
            seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)
                .wrapping_add(offset as u64)
                .wrapping_add(SALT),
        );
        let mut slot = rng.next_u64() % total;
        for &(lane, weight) in &self.0 {
            if slot < weight {
                return lane;
            }
            slot -= weight;
        }
        self.0[0].0
    }

    /// Apply the requested draw to this rival alone.
    pub(super) fn assign(&self, ai: &mut AdvancedAi, seed: u64, offset: usize) {
        match self.draw(seed, offset) {
            Some(target) => {
                // The live seat abandons Culture immediately on Deity. That
                // would erase this explicit rival draw before its first plan.
                if target == VictoryTarget::Culture {
                    ai.disable_deity_culture_lane_takes_science();
                }
                ai.retarget(target);
            }
            None => ai.adapt(),
        }
    }

    /// The draw in the row. Its portfolio records what it pursued during play.
    pub fn name(&self, seed: u64, offset: usize) -> &'static str {
        self.draw(seed, offset)
            .map_or(OWN_CHOICE, VictoryTarget::as_str)
    }

    /// The setting as the header records it.
    pub fn id(&self) -> String {
        let part = |&(lane, weight): &(Option<VictoryTarget>, u64)| {
            format!(
                "{}:{weight}",
                lane.map_or(OWN_CHOICE, VictoryTarget::as_str)
            )
        };
        self.0.iter().map(part).collect::<Vec<_>>().join(",")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn an_explicit_culture_chair_opens_on_culture_at_deity() {
        use civvis::ai::Ai;
        use civvis::game::Game;

        // On 88441000 the row said Culture but the first turn's plan said
        // Science. Check the decision, not just the draw before play starts.
        let seed = 88_441_000;
        let lanes = RivalLanes::parse("culture:1").unwrap();
        let mut world = Game::new_full(2, 24, 16, seed, 250, 0, false);
        world.difficulty = "deity".into();
        let mut ordinary = AdvancedAi::targeting(VictoryTarget::Culture);
        ordinary.enable_deity_culture_lane_takes_science();
        let mut rival = ordinary.clone();
        lanes.assign(&mut rival, seed, 0);
        ordinary.take_turn(&mut world.clone(), 0);
        rival.take_turn(&mut world, 0);
        assert_eq!(ordinary.victory_target(), Some(VictoryTarget::Science));
        assert_eq!(rival.victory_target(), Some(VictoryTarget::Culture));
        assert_eq!(
            rival.victory_portfolio_report().primary,
            Some(VictoryTarget::Culture)
        );
    }

    #[test]
    fn a_draw_replaces_the_chairs_seeded_lane_even_for_own_choice() {
        let mut rival = AdvancedAi::targeting(VictoryTarget::Culture);
        let lanes = RivalLanes::parse("science:1,own-choice:1").unwrap();
        for seed in 0..32 {
            rival.retarget(VictoryTarget::Culture);
            lanes.assign(&mut rival, seed, 1);
            assert_eq!(rival.victory_target(), lanes.draw(seed, 1));
        }
    }

    #[test]
    fn the_chairs_lanes_keep_the_stated_shares() {
        let lanes = RivalLanes::parse("culture:3, science:1,own-choice:1").unwrap();
        assert_eq!(lanes.id(), "culture:3,science:1,own-choice:1");
        let mut drawn: BTreeMap<&str, usize> = BTreeMap::new();
        for seed in 77_000_000u64..77_004_000 {
            for chair in 0..5 {
                *drawn.entry(lanes.name(seed, chair)).or_default() += 1;
            }
        }
        for (name, want) in [("culture", 0.6), ("science", 0.2), (OWN_CHOICE, 0.2)] {
            let share = drawn[name] as f64 / 20_000.0;
            assert!((share - want).abs() < 0.02, "{name}: {share:.3} vs {want}");
        }
        // The chairs of one game do not share a draw.
        assert!((0..50u64).any(|seed| lanes.draw(seed, 0) != lanes.draw(seed, 1)));
    }

    #[test]
    fn a_setting_that_cannot_be_drawn_is_refused() {
        for spec in [
            "",
            "culture",
            "culture:0",
            "culture:x",
            "tourism:1",
            "culture:1,culture:2",
        ] {
            assert!(RivalLanes::parse(spec).is_err(), "{spec:?}");
        }
    }
}
