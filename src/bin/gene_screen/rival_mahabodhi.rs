//! ⭐ `--rival-mahabodhi PCT:FROM-TO` (2026-12-26): in PCT% of games a rival
//! chair finishes the Mahabodhi Temple on a turn drawn evenly from FROM to TO
//! (`civvis::rival_war_pace::rival_mahabodhi` says why and what it does).
//!
//! The turn is the game's, drawn from its seed, so both arms of a paired test
//! race the same rival. In the other games the chairs keep their own pace,
//! which is late. Without the flag every field plays as it did.
//! `docs/CHEAT_SCALE.md` has the fit and its limits.
use super::rival_statue::RivalStatue;

/// Keeps this draw off the stream of [`RivalStatue::opens`].
const SALT: u64 = 0x3A7A_B0D7_11E3_9C55;

/// How often, and on which turns, a chair finishes the Mahabodhi Temple.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RivalMahabodhi(RivalStatue);

impl RivalMahabodhi {
    /// `PCT:FROM-TO`, turns of the game being played.
    pub fn parse(spec: &str) -> Result<RivalMahabodhi, String> {
        RivalStatue::parse(spec).map(RivalMahabodhi)
    }

    /// The turn from which a chair of the game on `seed` holds it, or `None`
    /// when the chairs keep their own pace.
    pub fn from(&self, seed: u64) -> Option<u32> {
        self.0.opens(seed ^ SALT)
    }

    /// The setting as the header records it.
    pub fn id(&self) -> String {
        self.0.id()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_draw_keeps_the_stated_share_and_turns() {
        let race = RivalMahabodhi::parse("65:82-120").unwrap();
        assert_eq!(race.id(), "65:82-120");
        let turns: Vec<u32> = (77_000_000u64..77_004_000)
            .filter_map(|seed| race.from(seed))
            .collect();
        let share = turns.len() as f64 / 4_000.0;
        assert!((share - 0.65).abs() < 0.03, "{share:.3}");
        assert_eq!(turns.iter().min(), Some(&82));
        assert_eq!(turns.iter().max(), Some(&120));
        let by_110 = turns.iter().filter(|&&turn| turn <= 110).count() as f64 / 4_000.0;
        assert!((by_110 - 0.65 * 29.0 / 39.0).abs() < 0.03, "{by_110:.3}");
        assert!(RivalMahabodhi::parse("65:120-82").is_err());
    }

    #[test]
    fn it_is_not_the_statues_draw() {
        let race = RivalMahabodhi::parse("50:90-140").unwrap();
        let statue = RivalStatue::parse("50:90-140").unwrap();
        let same = (77_000_000u64..77_001_000)
            .filter(|&seed| race.from(seed) == statue.opens(seed))
            .count();
        assert!(same < 600, "{same} of 1,000 games drew the same");
    }
}
