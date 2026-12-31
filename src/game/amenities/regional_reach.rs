//! Which regional buildings reach which city.
//!
//! What a Factory or a Zoo pays changes with Power, pillage and Governors, and is asked for every
//! city many times a turn. How far it is from each city does not change, so that is measured once,
//! and again only when the empire has another regional building or another city.

use super::*;

/// The working regional buildings of an empire, and which of them reach each of its cities.
#[derive(Debug)]
pub(in crate::game) struct RegionalSlots {
    slots: Vec<RegionalSlot>,
    reach: Arc<RegionalReach>,
}

/// Which places reach which cities.
#[derive(Debug, Default)]
pub(in crate::game) struct RegionalReach {
    /// Where each building stands and how far it reaches.
    from: Vec<(Pos, i32)>,
    /// The cities, by ascending id.
    cities: Vec<(u32, Pos)>,
    /// For each of `cities`, those of `from` that reach it, in their order.
    near: Vec<Vec<u16>>,
}

/// What was measured last, for each player.
pub(in crate::game) type KeptRegionalReaches = RefCell<Vec<Option<Arc<RegionalReach>>>>;

impl std::ops::Deref for RegionalSlots {
    type Target = [RegionalSlot];

    fn deref(&self) -> &[RegionalSlot] {
        &self.slots
    }
}

impl RegionalSlots {
    /// `slots`, all of them `pid`'s, with the cities that each of them reaches.
    pub(super) fn of(game: &Game, pid: usize, slots: Vec<RegionalSlot>) -> Self {
        let reach = if slots.is_empty() {
            Arc::default()
        } else {
            game.regional_reach(pid, &slots)
        };
        Self { slots, reach }
    }

    /// Those that reach `city`, in their order.
    pub(super) fn reaching<'a>(
        &'a self,
        game: &'a Game,
        city: &City,
    ) -> impl Iterator<Item = &'a RegionalSlot> {
        let near = self.reach.near(city);
        let at = city.pos;
        (0..near.map_or(self.len(), <[u16]>::len)).filter_map(move |i| match near {
            Some(near) => Some(&self.slots[usize::from(near[i])]),
            None => Some(&self.slots[i]).filter(|slot| slot.reaches(game, at)),
        })
    }
}

impl RegionalSlot {
    pub(super) fn reaches(&self, game: &Game, at: Pos) -> bool {
        game.wdist_capped(self.origin, at, self.range) <= self.range
    }
}

impl RegionalReach {
    fn near(&self, city: &City) -> Option<&[u16]> {
        let at = (self.cities).binary_search_by_key(&city.id, |&(cid, _)| cid);
        let at = at.ok().filter(|&at| self.cities[at].1 == city.pos)?;
        Some(&self.near[at])
    }

    fn is_for(&self, game: &Game, slots: &[RegionalSlot], cids: &[u32]) -> bool {
        self.from.len() == slots.len()
            && self.cities.len() == cids.len()
            && (self.from.iter().zip(slots)).all(|(&from, slot)| from == (slot.origin, slot.range))
            && (self.cities.iter().zip(cids))
                .all(|(&(cid, at), id)| cid == *id && at == game.cities[id].pos)
    }

    fn measured(game: &Game, slots: &[RegionalSlot], cids: &[u32]) -> Self {
        let near = |at: Pos| {
            let near = (0u16..).zip(slots);
            let near = near.filter(|(_, slot)| slot.reaches(game, at));
            near.map(|(index, _)| index).collect()
        };
        let cities = cids.iter().map(|cid| (*cid, game.cities[cid].pos));
        let cities: Vec<(u32, Pos)> = cities.collect();
        Self {
            from: slots.iter().map(|slot| (slot.origin, slot.range)).collect(),
            near: cities.iter().map(|&(_, at)| near(at)).collect(),
            cities,
        }
    }
}

impl Game {
    fn regional_reach(&self, pid: usize, slots: &[RegionalSlot]) -> Arc<RegionalReach> {
        let mut kept = self.query_memo.regional_reaches.borrow_mut();
        if kept.len() <= pid {
            kept.resize(pid + 1, None);
        }
        self.cities.with_ids_for_owner(pid, |cids| {
            if let Some(reach) = (kept[pid].as_ref()).filter(|it| it.is_for(self, slots, cids)) {
                return Arc::clone(reach);
            }
            let reach = Arc::new(RegionalReach::measured(self, slots, cids));
            kept[pid] = Some(Arc::clone(&reach));
            reach
        })
    }
}

#[cfg(test)]
mod tests;
