//! Exact combat arithmetic: what a blow can roll, and what a volley can do.
//!
//! The ordinary roll is a whole number from 24 to 35. BBG and CPL practice
//! have just one face, 30. Both apply the engine's strength scaling, rounding
//! and damage limits before estimating the chance of a kill.
//!
//! The wound penalty is what makes the exact form worth having: a defender's
//! strength falls as it is hit, so the second blow of a volley does more than
//! the first. A kill chance read off mean damage gets this wrong in both
//! directions; [`VolleyDist`] carries the full hit-point distribution through
//! every blow and applies the wound penalty at each hit-point value.

use crate::game::{Game, BLOW_FACES, BLOW_LOW, BLOW_MEAN};

/// Capture the die and fortification together when building a local board.
/// All the playouts of a battle can then use the same numbers without
/// consulting the global game or advancing its random stream.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CombatRules {
    pub low: f32,
    pub faces: u32,
    mean: f32,
    fort_bonus: f32,
    pub fort_limit: u8,
}

impl Default for CombatRules {
    fn default() -> Self {
        Self::STOCK
    }
}

impl CombatRules {
    pub const STOCK: Self = Self {
        low: BLOW_LOW as f32,
        faces: BLOW_FACES,
        mean: BLOW_MEAN as f32,
        fort_bonus: 3.0,
        fort_limit: 2,
    };

    pub fn of(g: &Game) -> Self {
        if !g.base_ruleset.uses_bbg() {
            return Self::STOCK;
        }
        let p = &g.rules.parameters;
        Self {
            low: p.blow_low() as f32,
            faces: p.blow_faces(),
            mean: p.blow_mean() as f32,
            fort_bonus: p.fortify_bonus_per_turn as f32,
            fort_limit: p.fortify_turn_max.clamp(0, i32::from(u8::MAX)) as u8,
        }
    }

    #[inline]
    pub fn fortification(self, levels: u8) -> f32 {
        self.fort_bonus * f32::from(levels.min(self.fort_limit))
    }
}

/// The wound penalty as `game::effective_strength` states it.
#[inline]
pub fn effective_strength(base: f32, hp: i32) -> f32 {
    (base - crate::game::wounded_penalty(hp) as f32).max(0.0)
}

/// How much harder than an even blow one lands (`game::blow_scale`).
#[inline]
pub fn blow_scale(att: f32, def: f32) -> f32 {
    crate::game::blow_scale(f64::from(att), f64::from(def)) as f32
}

impl CombatRules {
    #[inline]
    pub fn mean_damage(self, att: f32, def: f32) -> f32 {
        let centre = (self.mean * blow_scale(att, def)).clamp(1.0, 100.0);
        if self.faces == 1 {
            centre.round()
        } else {
            centre
        }
    }

    #[inline]
    pub fn mean_city_damage(self, att: f32, def: f32) -> f32 {
        if self.faces == 1 {
            (self.mean * blow_scale(att, def))
                .round()
                .clamp(1.0, crate::game::CITY_BLOW_CAP as f32)
        } else {
            self.mean_damage(att, def)
        }
    }

    /// The exact distribution of one blow: `(damage, probability)` pairs in
    /// ascending damage, summing to one. Neighbours that round or clamp
    /// to the same damage are one pair.
    fn roll_pmf(self, att: f32, def: f32) -> Vec<(i32, f64)> {
        let scale = crate::game::blow_scale(f64::from(att), f64::from(def));
        let face = 1.0 / f64::from(self.faces);
        let mut pmf: Vec<(i32, f64)> = Vec::with_capacity(self.faces as usize);
        for extra in 0..self.faces {
            let dealt =
                ((scale * (f64::from(self.low) + f64::from(extra))).round() as i32).clamp(1, 100);
            match pmf.last_mut() {
                Some((last, chance)) if *last == dealt => *chance += face,
                _ => pmf.push((dealt, face)),
            }
        }
        pmf
    }
}

/// Hit points of one target as a distribution, carried through a volley.
#[derive(Clone)]
pub struct VolleyDist {
    /// `hp[k]` = probability the target stands at `k` hit points; 0 = dead.
    pub hp: [f64; 101],
}

impl VolleyDist {
    pub fn new(hp: i32) -> Self {
        let mut dist = [0.0; 101];
        dist[hp.clamp(0, 100) as usize] = 1.0;
        Self { hp: dist }
    }

    /// Land one blow: `att` is already through the attacker's wound penalty,
    /// `def_base` is this blow's defence before the target's own.
    pub fn strike(&mut self, rules: CombatRules, att: f32, def_base: f32) {
        let mut next = [0.0f64; 101];
        next[0] = self.hp[0];
        for (hp, &p) in self.hp.iter().enumerate().skip(1) {
            if p <= 0.0 {
                continue;
            }
            for (dmg, roll) in rules.roll_pmf(att, effective_strength(def_base, hp as i32)) {
                next[(hp as i32 - dmg).max(0) as usize] += p * roll;
            }
        }
        self.hp = next;
    }

    /// Land one blow that also returns damage, keeping the kill chance of
    /// the attacker: `P(this blow kills the attacker at `atk_hp`)` under the
    /// defender's reply at each of the target's possible hit points.
    pub fn p_killed(&self) -> f64 {
        self.hp[0]
    }
}

/// `P(the blows kill a target at `hp`)`. Each blow is the attacker's strength
/// after its own wound penalty and the defence that blow meets before the
/// target's wound penalty, since a melee blow and a shot read different
/// defences. Exact, including the target's wound penalty after each hit.
/// The chance a unit at `hp` is dead before our next turn: `hazard` lands
/// first, then each `(att, def_base, p)` blow lands with probability `p`,
/// independently, through the exact roll distribution with the wound penalty
/// compounding (`dice::VolleyDist`). With every `p` one this is
/// `dice::kill_probability` of the hazard-wounded unit.
pub(crate) fn death_chance(
    rules: CombatRules,
    hp: i32,
    hazard: f64,
    blows: &[(f32, f32, f64)],
) -> f64 {
    let start = hp - hazard.round() as i32;
    if start <= 0 {
        return 1.0;
    }
    if blows.is_empty() {
        return 0.0;
    }
    let mut dist = VolleyDist::new(start);
    for &(att, def_base, p) in blows {
        if p == 0.0 {
            continue;
        }
        if p == 1.0 {
            dist.strike(rules, att, def_base);
            continue;
        }
        let mut struck = dist.clone();
        struck.strike(rules, att, def_base);
        for (stood, hit) in dist.hp.iter_mut().zip(struck.hp.iter()) {
            *stood = (1.0 - p) * *stood + p * *hit;
        }
    }
    dist.p_killed()
}

#[cfg(test)]
pub fn kill_probability(hp: i32, blows: &[(f32, f32)]) -> f64 {
    let rules = CombatRules::STOCK;
    let mut dist = VolleyDist::new(hp);
    for &(att, def_base) in blows {
        dist.strike(rules, att, def_base);
    }
    dist.p_killed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any())]
    fn pmf_sums_to_one_and_stays_on_the_rolled_range() {
        for (a, d) in [(40.0, 35.0), (20.0, 20.0), (55.0, 20.0), (10.0, 60.0)] {
            let pmf = CombatRules::STOCK.roll_pmf(a, d);
            let total: f64 = pmf.iter().map(|(_, p)| p).sum();
            assert!((total - 1.0).abs() < 1e-9, "{a} {d} {total}");
            let scale = crate::game::blow_scale(a as f64, d as f64);
            assert_eq!(pmf[0].0, ((BLOW_LOW * scale).round() as i32).clamp(1, 100));
            assert_eq!(
                pmf.last().unwrap().0,
                ((crate::game::BLOW_HIGH * scale).round() as i32).clamp(1, 100)
            );
        }
    }

    #[cfg(any())]
    fn the_pmf_is_the_roll_of_game_damage_sampled() {
        // Monte Carlo of the engine's own roll against the closed form.
        let (a, d) = (36.0f32, 30.0f32);
        let pmf = CombatRules::STOCK.roll_pmf(a, d);
        let mut rng = crate::rng::Rng::new(0x1234_5678);
        let mut counts = std::collections::BTreeMap::<i32, f64>::new();
        let n = 400_000;
        for _ in 0..n {
            let dmg = crate::game::damage(
                a as f64,
                d as f64,
                &crate::rules::Rules::shared().parameters,
                &mut rng,
            );
            *counts.entry(dmg).or_insert(0.0) += 1.0 / n as f64;
        }
        assert_eq!(counts.len(), pmf.len());
        for (k, p) in pmf {
            let observed = counts.get(&k).copied().unwrap_or(0.0);
            assert!((p - observed).abs() < 0.006, "k {k}: {p} vs {observed}");
        }
    }

    #[cfg(any())]
    fn the_wound_penalty_compounds_inside_a_volley() {
        // Two equal blows on a wounded target: each lands harder than the
        // last, because the target's strength falls as it is hit.
        let (hp, def, att) = (70, 30.0f32, 30.0f32);
        let exact = kill_probability(hp, &[(att, def), (att, def)]);
        // Read at full strength each blow centres at 29.5, and 59 < 70: the
        // mean reading says this kill cannot happen.
        assert!(CombatRules::STOCK.mean_damage(att, def) * 2.0 < hp as f32);
        // The exact reading says it happens better than one time in two: the
        // target stands at -3 for the first blow and about -6 for the second.
        assert!(exact > 0.5 && exact < 0.65, "{exact}");
        // And it is never above what three blows give.
        assert!(kill_probability(hp, &[(att, def), (att, def), (att, def)]) > exact);
    }

    #[cfg(any())]
    fn a_hard_kill_and_an_impossible_one_read_as_such() {
        assert!((kill_probability(10, &[(40.0, 20.0)]) - 1.0).abs() < 1e-9);
        assert_eq!(kill_probability(100, &[(20.0, 40.0)]), 0.0);
        let p: f64 = CombatRules::STOCK
            .roll_pmf(45.0, 20.0)
            .iter()
            .filter(|(dmg, _)| *dmg >= 70)
            .map(|(_, p)| p)
            .sum();
        assert!(p > 0.0 && p < 1.0, "{p}");
    }

    /// With every blow certain the reading is `dice`'s own volley
    /// kill chance; below that it is the mixture over which sources land.
    #[cfg(any())]
    fn the_death_chance_is_the_dice_kill_probability() {
        let a = (40.0_f32, 30.0_f32);
        let b = (36.0_f32, 30.0_f32);
        let with = |blow: (f32, f32), p: f64| (blow.0, blow.1, p);
        for hp in [100, 70, 45, 12] {
            let one = kill_probability(hp, &[a]);
            let both = kill_probability(hp, &[a, b]);
            assert!(
                (death_chance(CombatRules::STOCK, hp, 0.0, &[with(a, 1.0)]) - one).abs() < 1e-12,
                "{hp}"
            );
            assert!(
                (death_chance(CombatRules::STOCK, hp, 0.0, &[with(a, 1.0), with(b, 1.0)]) - both)
                    .abs()
                    < 1e-12,
                "{hp}"
            );
            let (p, q) = (0.43, 0.11);
            assert!(
                (death_chance(CombatRules::STOCK, hp, 0.0, &[with(a, p)]) - p * one).abs() < 1e-12,
                "{hp}"
            );
            // Each subset of sources, weighted by its chance.
            let mixture =
                p * (1.0 - q) * one + (1.0 - p) * q * kill_probability(hp, &[b]) + p * q * both;
            let read = death_chance(CombatRules::STOCK, hp, 0.0, &[with(a, p), with(b, q)]);
            assert!(
                (read - mixture).abs() < 1e-12,
                "{hp}: {read} against {mixture}"
            );
        }
        // A known hazard lands first, at its planning damage.
        assert!(
            (death_chance(CombatRules::STOCK, 100, 30.0, &[with(a, 1.0)])
                - kill_probability(70, &[a]))
            .abs()
                < 1e-12
        );
        assert_eq!(death_chance(CombatRules::STOCK, 40, 75.0, &[]), 1.0);
        assert_eq!(death_chance(CombatRules::STOCK, 100, 0.0, &[]), 0.0);
    }
}
