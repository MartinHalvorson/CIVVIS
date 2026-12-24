//! ⭐ `--rival-statue PCT:FROM-TO` (2026-12-23): the rival chairs build the
//! Statue of Liberty as often, and as soon, as live RHAI v5 does.
//!
//! **Why.** The calibrated chairs leave the Statue to our seat
//! (`rivals_leave_the_statue`), which was read from games against the Firaxis
//! AI. RHAI v5 builds it: a rival finished it in 21 of 37 live Immortal and
//! Deity games of 2026-12-20..22, at a median turn 125. Four of the twenty
//! Diplomatic points were ours for the taking in every simulated game.
//!
//! **What it does.** In PCT% of games the chairs may build the Statue from a
//! turn drawn evenly from FROM to TO, and in the rest they leave it alone. The
//! turn is the game's, the same for every chair. From then on a chair decides
//! for itself, with its own Harbor, civic and Production, so the finish comes
//! later than the draw and a slow field may never finish. Without the flag
//! every field plays as it did. `docs/CHEAT_SCALE.md` has the fit and its
//! limits.
use civvis::rng::Rng;

/// Salt for [`RivalStatue::opens`], so it shares no stream with the lanes.
const SALT: u64 = 0x57A7_0E0F_11BE_4711;

/// How often, and from which turns, the chairs may build the Statue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RivalStatue {
    share: u64,
    from: u32,
    to: u32,
}

impl RivalStatue {
    /// `PCT:FROM-TO`, turns of the game being played.
    pub fn parse(spec: &str) -> Result<RivalStatue, String> {
        let shape = || format!("{spec:?} is not PCT:FROM-TO, as in 80:90-140");
        let (share, turns) = spec.split_once(':').ok_or_else(shape)?;
        let (from, to) = turns.split_once('-').ok_or_else(shape)?;
        let share: u64 = share.trim().parse().map_err(|_| shape())?;
        let from: u32 = from.trim().parse().map_err(|_| shape())?;
        let to: u32 = to.trim().parse().map_err(|_| shape())?;
        if share == 0 || share > 100 {
            return Err(format!("{share}: the share of games is 1 to 100"));
        }
        if from > to {
            return Err(format!("{from}-{to}: the first turn is past the last"));
        }
        Ok(RivalStatue { share, from, to })
    }

    /// The turn from which the chairs of the game on `seed` may build it, or
    /// `None` when they leave it alone (`GameOptions::ai_statue_opens`).
    pub fn opens(&self, seed: u64) -> Option<u32> {
        let mut rng = Rng::new(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(SALT));
        let taken = rng.next_u64() % 100 < self.share;
        let turn = self.from + (rng.next_u64() % u64::from(self.to - self.from + 1)) as u32;
        taken.then_some(turn)
    }

    /// The setting as the header records it.
    pub fn id(&self) -> String {
        format!("{}:{}-{}", self.share, self.from, self.to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_draw_keeps_the_stated_share_and_turns() {
        let statue = RivalStatue::parse("75: 90-140").unwrap();
        assert_eq!(statue.id(), "75:90-140");
        let turns: Vec<u32> = (77_000_000u64..77_004_000)
            .filter_map(|seed| statue.opens(seed))
            .collect();
        let share = turns.len() as f64 / 4_000.0;
        assert!((share - 0.75).abs() < 0.03, "{share:.3}");
        assert_eq!(turns.iter().min(), Some(&90));
        assert_eq!(turns.iter().max(), Some(&140));
        let mean = turns.iter().map(|&turn| f64::from(turn)).sum::<f64>() / turns.len() as f64;
        assert!((mean - 115.0).abs() < 1.5, "{mean:.1}");
        assert_eq!(RivalStatue::parse("100:0-0").unwrap().opens(5), Some(0));
    }

    #[test]
    fn a_setting_that_cannot_be_drawn_is_refused() {
        for spec in [
            "",
            "80",
            "80:90",
            "0:90-140",
            "101:90-140",
            "80:140-90",
            "x:1-2",
        ] {
            assert!(RivalStatue::parse(spec).is_err(), "{spec:?}");
        }
    }
}
