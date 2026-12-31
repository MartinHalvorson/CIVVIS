//! EXPERIMENT, never merged. Every planning seat draws one level of each factor, level 0
//! being the rule of the day, so one batch of games prices them all. A seat's draws follow
//! from the game's seed and the seat alone (`civvis-runs/s5/dread.py` works them out again).
//!
//! In the filmed ten-player games 8 of 48 seats knew Chemistry by turn 125. From their 26th
//! technology on the others spent about 60% of their Science on technologies that do not
//! lead to it: the war upgrades past Ballistics, Advanced Flight, and fillers.

use super::*;

const X_FACTORS: &[&[&str]] = &[
    // The Research Lab's technology first, once Universities stand: at once unless a city
    // is threatened, after Industrialization, or at once whatever happens.
    &["labs_now", "labs_after_factories", "labs_always"],
    // No Advanced Flight for the wing while the seat plays for Science.
    &["no_wing"],
    // Upgrades for an army at war only when one technology away.
    &["short_upgrades"],
];

impl AdvancedAi {
    pub fn x_set_key(&mut self, key: u64) {
        self.base.x_key = Some(key);
    }

    pub(super) fn x_set(&self, name: &str) -> bool {
        (0..X_FACTORS.len()).any(|factor| self.x_level(factor) == Some(name))
    }

    fn x_level(&self, factor: usize) -> Option<&'static str> {
        let mut h = self.base.x_key? ^ 0x51_7C_C1_B7;
        for byte in format!("fac{factor}").bytes() {
            h = (h ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01B3);
        }
        h ^= h >> 31;
        h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h ^= h >> 29;
        let levels = X_FACTORS[factor];
        let drawn = ((h >> 16) & 0xFFFF_FFFF) % (levels.len() as u64 + 1);
        (drawn > 0).then(|| levels[drawn as usize - 1])
    }

    /// Chemistry, when this seat drew it and can use it.
    pub(super) fn x_labs_first(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<&'static str> {
        let known = |tech: Name| g.players[pid].techs.contains(&tech);
        let due = if self.x_set("labs_now") {
            plan.threatened_city.is_none()
        } else if self.x_set("labs_after_factories") {
            plan.threatened_city.is_none() && known(crate::name!("industrialization"))
        } else {
            self.x_set("labs_always")
        };
        (due
            && self.victory_target != Some(VictoryTarget::Religion)
            && known(crate::name!("education"))
            && !known(crate::name!("chemistry"))
            && Self::science_drive_universities(g, pid) >= 1)
            .then_some("chemistry")
    }

    /// Whether an upgrade this seat's army wants is too many technologies away.
    pub(super) fn x_upgrade_waits(&self, missing: usize) -> bool {
        missing > 1
            && self.x_set("short_upgrades")
            && self.victory_target != Some(VictoryTarget::Religion)
    }
}
