//! What three Spy missions leave behind: a rising round a Neighborhood, a valley without
//! its Dam, and a city-state that thinks less of whoever led there (docs/FIDELITY.md,
//! "What a Spy's mission leaves behind").

use super::*;
use crate::rules::UnitSpec;

/// How far from the Neighborhood a partisan may have to look for room.
const PARTISANS_WITHIN: i32 = 4;

impl Spy {
    /// The level the game shows and reckons with: 1 for a fresh Spy, one more for each it
    /// has gained since.
    pub(super) fn level_shown(&self) -> i64 {
        self.level.max(0) + 1
    }
}

impl Game {
    /// Pillage the district on `ground` and every building in it that can be.
    fn wreck_district(&mut self, cid: u32, ground: Pos) {
        let Some(tile) = self.map.tiles.get_mut(&ground) else {
            return;
        };
        let Some(district) = tile.district else {
            return;
        };
        tile.pillaged = true;
        if let Some(mut state) = self.defending_district_state(cid, ground) {
            state.pillaged = true;
            self.set_defending_district_state(cid, state);
        }
        self.pillage_every_building(cid, district, ground);
    }

    /// Recruit Partisans: the Neighborhood is pillaged with what stands in it, and rebels
    /// rise round it. `Unit_RebellionTags` counts them: two anti-cavalry units; three and a
    /// ranged one if the city was taken from somebody or is under half its Loyalty; four and
    /// two if both. Each is the best the city itself could train.
    pub(super) fn raise_partisans(&mut self, cid: u32, ground: Pos) {
        self.wreck_district(cid, ground);
        let Some(barbarian) = self.barb_pid else {
            return;
        };
        let city = &self.cities[&cid];
        let grudges = [city.owner != city.original_owner, city.loyalty < 50.0];
        let (spears, guns) = match grudges.iter().filter(|held| **held).count() {
            0 => (2, 0),
            1 => (3, 1),
            _ => (4, 2),
        };
        let menu = self.producible_items(city.owner, cid);
        let best = |wanted: &dyn Fn(&UnitSpec) -> bool| {
            let trained = menu.iter().filter_map(|item| match item {
                Item::Unit { unit } => Some((*unit, &self.rules.units[*unit])),
                _ => None,
            });
            trained
                .filter(|(_, spec)| spec.class == "military" && wanted(spec))
                .max_by(|(_, a), (_, b)| {
                    let of = |spec: &UnitSpec| (spec.strength, spec.ranged_attack_strength());
                    of(a).partial_cmp(&of(b)).unwrap()
                })
                .map(|(unit, _)| unit)
        };
        let on_foot = |spec: &UnitSpec| matches!(spec.domain.as_deref(), None | Some("land"));
        let spear = best(&|spec| spec.promotion_class == "anti_cavalry");
        let gun = best(&|spec| on_foot(spec) && spec.ranged_attack_strength() > 0.0);
        let mut places = self.map.disk(ground, PARTISANS_WITHIN);
        places.sort_by_key_shared(|place| (self.wdist(ground, *place), *place));
        for (kind, count) in [(spear, spears), (gun, guns)] {
            for kind in kind.into_iter().cycle().take(count) {
                self.start_near(kind, barbarian, &places);
            }
        }
    }

    /// Breach Dam: the Dam is pillaged, and with it every district and improvement on the
    /// floodplain of each river it stands on. No water comes, so nobody is hurt and nothing
    /// grows better for it. Only Liang's Reinforced Materials hold.
    pub(super) fn break_the_dam(&mut self, cid: u32, dam: Pos) {
        self.wreck_district(cid, dam);
        let valley: BTreeSet<Pos> = self
            .map
            .floodplains_at(dam)
            .iter()
            .flat_map(|river| river.iter().copied())
            .collect();
        for ground in valley {
            let tile = &self.map.tiles[&ground];
            let Some(owner) = tile.owner_city.filter(|cid| self.cities.contains_key(cid)) else {
                continue;
            };
            let (improved, district) = (tile.improvement.is_some(), tile.district);
            let governor = self.cities[&owner].owner;
            if self.governor_effect(governor, owner, crate::name!("disaster_immunity")) > 0.0 {
                continue;
            }
            if district.is_some() {
                self.wreck_district(owner, ground);
            } else if improved {
                self.map.tiles.get_mut(&ground).unwrap().pillaged = true;
            }
        }
    }

    /// Whose Envoys at `city_state` a scandal of `spymaster`'s Spy could remove, and how many.
    pub(super) fn scandal_hits(
        &self,
        spymaster: usize,
        city_state: usize,
    ) -> impl Iterator<Item = (usize, i64)> + '_ {
        self.players
            .iter()
            .filter(move |player| player.id != spymaster && player.alive && player.is_major())
            .map(move |player| (player.id, self.envoys_at(player.id, city_state)))
            .filter(|(_, envoys)| *envoys > 0)
    }

    /// Fabricate Scandal: `amount` Envoys leave whoever leads at `city_state`, one at a time
    /// while the leaders are level, and by lot among them for the last ones. The Spy's own
    /// civilization is spared, and when the others have no more than `amount` all of theirs go.
    pub(super) fn spread_a_scandal(&mut self, spymaster: usize, city_state: usize, amount: i64) {
        let held: Vec<(usize, i64)> = self.scandal_hits(spymaster, city_state).collect();
        let mut left: Vec<i64> = held.iter().map(|(_, envoys)| *envoys).collect();
        let mut to_go = amount.min(left.iter().sum());
        while to_go > 0 {
            let most = *left.iter().max().unwrap();
            let mut leaders: Vec<usize> = (0..left.len()).filter(|at| left[*at] == most).collect();
            if let [leader] = leaders[..] {
                let second = left.iter().copied().filter(|envoys| *envoys < most).max();
                let gone = (most - second.unwrap_or(0)).min(to_go);
                left[leader] -= gone;
                to_go -= gone;
                continue;
            }
            while leaders.len() as i64 > to_go {
                leaders.remove(self.rng.below(leaders.len()));
            }
            for leader in leaders {
                left[leader] -= 1;
                to_go -= 1;
            }
        }
        for ((player, before), after) in held.into_iter().zip(left) {
            let raw = self.raw_envoys_at(player, city_state) - (before - after);
            self.set_envoys(player, city_state, raw.max(0));
        }
    }
}

#[cfg(test)]
mod tests;
