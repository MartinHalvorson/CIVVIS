//! A policy review prices single-card edits of one unchanged board.

use super::*;

/// An empire-wide trace is needed even for a single city's surplus. A
/// garrison card can move a luxury to a city without a garrison by meeting
/// the first city's need. Trace the allocation and every local source
/// together, including those the allocator skips in small empires.
pub(crate) struct PolicyAmenities {
    pid: usize,
    reads: PolicyReadSet,
    local: crate::fast_map::FastMap<u32, i64>,
    split: BTreeMap<u32, i64>,
}

impl PolicyAmenities {
    /// Take this on the fresh probe before any of the individual city
    /// traces. Each city still records its full set of dependencies.
    pub(crate) fn read(probe: &Game, pid: usize) -> Self {
        let scope = probe.query_memo();
        debug_assert!(scope.outermost);
        let trace = probe.trace_policy_reads(pid);
        let split = probe.luxury_amenity_allocations_uncached(pid);
        let local = probe
            .cities
            .values()
            .filter(|c| c.owner == pid)
            .map(|c| (c.id, probe.city_local_amenities(c)))
            .collect();
        Self {
            pid,
            reads: trace.finish(),
            local,
            split,
        }
    }

    /// Seed a single candidate's read-only pass. The only difference from
    /// the probe must be the insertion or removal of `card` in this deck.
    /// Leave an enclosing query or an independent trace alone.
    pub(crate) fn query<'g>(&self, g: &'g Game, pid: usize, card: Name) -> QueryMemo<'g> {
        let scope = g.query_memo();
        if scope.outermost
            && self.pid == pid
            && !g.query_memo.policy_reads_on.get()
            && self.reads.card_is_inert(&g.rules, card)
        {
            *g.query_memo.amenities.borrow_mut() = Some(self.local.clone());
            if let Some(allocations) = g.query_memo.lux_alloc.borrow_mut().as_mut() {
                allocations.insert(pid, self.split.clone());
            }
        }
        scope
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_candidate_only_receives_an_independent_allocation_in_its_own_scope() {
        let mut g = Game::new_full(1, 20, 14, 91_518, 100, 0, false);
        let pos = g
            .map
            .tiles
            .iter()
            .find_map(|(p, t)| {
                (g.rules.is_passable(t) && !g.rules.is_water(t) && g.unit_ids_at(*p).is_empty())
                    .then_some(*p)
            })
            .unwrap();
        let cid = g.found_city_for(0, pos, None);
        g.spawn_test_unit("spearman", 0, pos);
        g.players[0].policies.clear();
        let probe = PolicyAmenities::read(&g.clone(), 0);
        let baseline = g.city_amenity_surplus(&g.cities[&cid]);
        let seeded = |board: &Game| {
            board
                .query_memo
                .lux_alloc
                .borrow()
                .as_ref()
                .unwrap()
                .contains_key(&0)
        };
        let flat = crate::name!("urban_planning");
        let garrison = crate::name!("retainers");
        g.players[0].policies.insert(flat);
        {
            let _memo = probe.query(&g, 0, flat);
            assert!(seeded(&g));
            assert_eq!(g.city_amenity_surplus(&g.cities[&cid]), baseline);
        }
        assert!(g.query_memo.lux_alloc.borrow().is_none());
        {
            let _outer = g.query_memo();
            let _inner = probe.query(&g, 0, flat);
            assert!(!seeded(&g));
        }
        {
            let trace = g.trace_policy_reads(0);
            let _memo = probe.query(&g, 0, flat);
            assert!(!seeded(&g));
            g.city_amenity_surplus(&g.cities[&cid]);
            assert!(!trace.finish().card_is_inert(&g.rules, garrison));
        }
        g.players[0].policies.remove(&flat);
        g.players[0].policies.insert(garrison);
        let _memo = probe.query(&g, 0, garrison);
        assert!(!seeded(&g));
        assert_eq!(g.city_amenity_surplus(&g.cities[&cid]), baseline + 1);
    }
}
