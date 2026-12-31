//! Legal actions: every action a seat may take this turn.
//!
//! `legal_actions` and `legal_actions_within` enumerate them for a player
//! or a region. The per-family enumerators sit beside them: city
//! dispositions, doctrines, unit upgrades, and purchases (with the
//! per-city price memo). So do the helpers only enumeration uses: the deals
//! a seat could offer (`quick_deals`), quoting a payment or an asset trade,
//! a unit's purchase cost, whether a melee order is legal, and a rock
//! concert's tourism.
//!
//! Moved verbatim out of the `impl Game` block in `game/actions.rs`
//! (2026-11-05). Methods the rest of the action layer calls are
//! `pub(super)`; methods the rest of `game` calls keep that reach as
//! `pub(in crate::game)`; public ones stay public. The code is otherwise
//! unchanged.

use super::*;
use crate::shared_sort::SharedSort;

#[cfg(test)]
mod building_quote_tests;
#[cfg(test)]
mod city_menu_tests;
#[cfg(test)]
mod offer_tests;

struct PurchasePrefilter<'a> {
    buyer: Buyer<'a>,
    annexes_tiles: bool,
    /// What a plot costs in each ring, from the first.
    plot_costs: [f64; 3],
    /// Canada's Tundra and Snow (`game/city/last_best_west.rs`).
    cold_plots_for_half: bool,
    host_plot_purchases_empty: bool,
}

impl Game {
    /// Captured-city decisions are mandatory and exclusive, so callers that
    /// only need to resolve one should not generate the rest of the turn's
    /// action space merely to discover whether a decision is pending.
    pub(crate) fn legal_city_disposition_actions(&self, pid: usize) -> Vec<Action> {
        if self.is_finished() || self.current != pid {
            Vec::new()
        } else {
            self.pending_city_capture_actions(pid)
        }
    }

    /// Generate only the unit-local actions used by the AI's raider and air
    /// doctrines. Calling `legal_actions` for this decision also evaluates
    /// every city's production, purchases, diplomacy, and every other unit,
    /// even though none of those actions can be selected here.
    pub(crate) fn legal_doctrine_actions(&self, pid: usize, uid: u32) -> Vec<Action> {
        if self.is_finished() || self.current != pid || self.has_pending_city_capture(pid) {
            return Vec::new();
        }
        let Some(u) = self.units.get(&uid) else {
            return Vec::new();
        };
        if u.owner != pid || self.noncombat_action_blocked_by_zoc(uid) {
            return Vec::new();
        }
        let spec = &self.rules.units[u.kind];
        let mut actions = Vec::new();
        if spec.domain.as_deref() == Some("air") {
            if u.moves_left > 0.0 {
                let range = self.unit_attack_range(uid);
                let origin = self.air_operation_origin(uid);
                for target in self.wdisk(origin, range) {
                    if target != origin
                        && u.attacks_left > 0
                        && !self.strike_blocked(uid, target)
                        && self.enemy_air_strike_target_at(pid, uid, target)
                    {
                        actions.push(Action::AirStrike { unit: uid, target });
                    }
                    if target != origin
                        && spec.promotion_class == "air_bomber"
                        && u.attacks_left > 0
                        && !self.strike_blocked(uid, target)
                        && self.healthy_enough_to_deliver(u, u.hp)
                        && self.air_pillageable_at(pid, target)
                    {
                        actions.push(Action::AirPillage { unit: uid, target });
                    }
                    if target != origin
                        && u.attacks_left > 0
                        && self.unit_has_priority_target(u)
                        && self.priority_target_for(pid, uid, target).is_some()
                    {
                        actions.push(Action::PriorityTarget { unit: uid, target });
                    }
                }
                for base in self.wdisk(u.pos, self.air_rebase_range(uid)) {
                    if base != u.pos && self.can_air_base_at(pid, base, Some(uid)) {
                        actions.push(Action::AirRebase {
                            unit: uid,
                            to: base,
                        });
                    }
                }
                if !spec.siege && u.attacks_left > 0 {
                    self.add_air_patrols(u, &mut actions);
                }
            }
            return actions;
        }
        if self.can_unit_pillage(pid, u) {
            actions.push(Action::Pillage { unit: uid });
        }
        for target in self.coastal_raid_targets(pid, u) {
            actions.push(Action::CoastalRaid { unit: uid, target });
        }
        actions
    }

    pub(crate) fn legal_unit_upgrade_actions(&self, pid: usize) -> Vec<Action> {
        if self.is_finished() || self.current != pid || self.has_pending_city_capture(pid) {
            return Vec::new();
        }
        self.player_unit_ids(pid)
            .into_iter()
            .filter_map(|unit| {
                self.unit_gold_upgrade_offer(pid, unit)
                    .map(|_| Action::UpgradeUnit { unit })
            })
            .collect()
    }

    /// Generate only the religious special orders (`TheologicalAttack`,
    /// `HealReligious`, `RemoveHeresy`, `LaunchInquisition`, `EvangelizeBelief`)
    /// that `uid` may legally take right now, in the exact order
    /// [`Self::legal_actions_within`] emits them.
    ///
    /// Calling `legal_actions_within(UNITS)` inside every religious unit's step
    /// computed team visibility and enumerated every move, strike, and builder
    /// job across the entire empire only to inspect one unit's special orders
    /// (3.8% of a site game, with plain Missionaries discarding the whole list).
    pub(crate) fn legal_religious_unit_actions(&self, pid: usize, uid: u32) -> Vec<Action> {
        if self.is_finished() || self.current != pid || self.has_pending_city_capture(pid) {
            return Vec::new();
        }
        let Some(u) = self.units.get(&uid) else {
            return Vec::new();
        };
        if u.owner != pid
            || u.moves_left <= 0.0
            || !matches!(u.kind.as_str(), "apostle" | "inquisitor" | "guru")
            || self.rules.units[u.kind].domain.as_deref() == Some("air")
            || self.noncombat_action_blocked_by_zoc(uid)
        {
            return Vec::new();
        }
        let mut acts = Vec::new();
        self.push_religious_special_actions(pid, &self.players[pid], uid, u, &mut acts);
        acts
    }

    /// The special religious orders for one unit, shared verbatim between
    /// [`Self::push_unit_order_actions`] and [`Self::legal_religious_unit_actions`].
    fn push_religious_special_actions(
        &self,
        pid: usize,
        p: &Player,
        uid: u32,
        u: &Unit,
        acts: &mut Vec<Action>,
    ) {
        if Self::starts_theological_combat(u.kind) && u.moves_left > 0.0 && u.attacks_left > 0 {
            for target in self.nbrs(u.pos) {
                let rival = self.unit_ids_at(target).iter().any(|id| {
                    let other = &self.units[id];
                    self.rules.units[other.kind].class == "religious"
                        && other.owner != pid
                        && other.religion.is_some()
                        && u.religion.is_some()
                        && other.religion != u.religion
                });
                if rival && self.theological_target_open(uid, target) {
                    acts.push(Action::TheologicalAttack { unit: uid, target });
                }
            }
        }
        if u.kind == "guru"
            && u.charges > 0
            && u.moves_left > 0.0
            && !self.patients_of(u).is_empty()
        {
            acts.push(Action::HealReligious { unit: uid });
        }
        if u.kind == "inquisitor"
            && u.charges > 0
            && u.moves_left > 0.0
            && self.heresy_city(pid, u.pos).is_some()
        {
            acts.push(Action::RemoveHeresy { unit: uid });
        }
        if self.may_launch_an_inquisition(u) && self.stands_on_own_land(u) {
            acts.push(Action::LaunchInquisition { unit: uid });
        }
        if u.kind == "apostle"
            && u.moves_left > 0.0
            && self.serves_the_faith_its_owner_founded(u)
            && u.charges >= crate::game::religion::APOSTLE_UNSPENT_CHARGES
            && self.stands_on_own_land(u)
            && self.religion_belief_count(pid) < 4
        {
            let taken = |belief: Name| {
                self.players
                    .iter()
                    .any(|player| player.religion_beliefs.contains(&belief))
            };
            let beliefs = &self.rules.beliefs;
            for &belief in beliefs
                .enhancer
                .keys()
                .chain(beliefs.worship.keys())
                .chain(beliefs.founder.keys())
                .filter(|belief| {
                    !taken(**belief) && self.belief_class_open(&p.religion_beliefs, belief)
                })
            {
                acts.push(Action::EvangelizeBelief { unit: uid, belief });
            }
        }
    }

    /// Generate only the combat strike orders (`Attack`, `Ranged`, `AirStrike`,
    /// `PriorityTarget`) for every unit of `pid`, in the exact order
    /// [`Self::legal_actions_within`] emits them.
    pub(crate) fn legal_unit_strike_actions(&self, pid: usize) -> Vec<Action> {
        if self.is_finished() || self.current != pid || self.has_pending_city_capture(pid) {
            return Vec::new();
        }
        let _memo = self.query_memo();
        let mut visibility: Option<(Arc<TileBits>, BTreeSet<usize>)> = None;
        let mut acts = Vec::new();
        for uid in self.player_unit_ids(pid) {
            self.push_unit_strike_actions_for_unit(pid, uid, true, &mut visibility, &mut acts);
        }
        acts
    }

    /// Generate only the `Attack`, `Ranged`, and `PriorityTarget` orders for
    /// one unit `uid`, in the exact order [`Self::legal_actions_within`] emits
    /// them, avoiding empire-wide unit enumeration and unnecessary vision scans.
    pub(crate) fn legal_unit_combat_actions(&self, pid: usize, uid: u32) -> Vec<Action> {
        if self.is_finished() || self.current != pid {
            return Vec::new();
        }
        let Some(u) = self.units.get(&uid) else {
            return Vec::new();
        };
        if u.owner != pid || u.moves_left <= 0.0 || u.attacks_left <= 0 {
            return Vec::new();
        }
        let spec = &self.rules.units[u.kind];
        if spec.domain.as_deref() != Some("air") && spec.class != "military" {
            return Vec::new();
        }
        if self.has_pending_city_capture(pid) {
            return Vec::new();
        }
        let _memo = self.query_memo();
        let mut visibility: Option<(Arc<TileBits>, BTreeSet<usize>)> = None;
        let mut acts = Vec::new();
        self.push_unit_strike_actions_for_unit(pid, uid, false, &mut visibility, &mut acts);
        acts
    }

    fn push_unit_strike_actions_for_unit(
        &self,
        pid: usize,
        uid: u32,
        include_air_strike: bool,
        visibility: &mut Option<(Arc<TileBits>, BTreeSet<usize>)>,
        acts: &mut Vec<Action>,
    ) {
        let Some(u) = self.units.get(&uid) else {
            return;
        };
        if u.owner != pid || u.moves_left <= 0.0 || u.attacks_left <= 0 {
            return;
        }
        let spec = &self.rules.units[u.kind];
        let is_air = spec.domain.as_deref() == Some("air");
        if !is_air && spec.class != "military" {
            return;
        }
        if self.noncombat_action_blocked_by_zoc(uid) {
            return;
        }
        if is_air {
            let priority_target = self.unit_has_priority_target(u);
            if !include_air_strike && !priority_target {
                return;
            }
            let range = self.unit_attack_range(uid);
            let origin = self.air_operation_origin(uid);
            for target in self.wdisk(origin, range) {
                if target == origin {
                    continue;
                }
                if include_air_strike
                    && !self.strike_blocked(uid, target)
                    && self.enemy_air_strike_target_at(pid, uid, target)
                {
                    let (current_visibility, visibility_viewers) =
                        visibility.get_or_insert_with(|| {
                            (self.player_vision_frame(pid), self.visibility_viewers(pid))
                        });
                    if self.strike_target_visible_at(
                        pid,
                        target,
                        current_visibility,
                        visibility_viewers,
                    ) {
                        acts.push(Action::AirStrike { unit: uid, target });
                    }
                }
                if priority_target && self.priority_target_for(pid, uid, target).is_some() {
                    let (current_visibility, visibility_viewers) =
                        visibility.get_or_insert_with(|| {
                            (self.player_vision_frame(pid), self.visibility_viewers(pid))
                        });
                    if self.strike_target_visible_at(
                        pid,
                        target,
                        current_visibility,
                        visibility_viewers,
                    ) {
                        acts.push(Action::PriorityTarget { unit: uid, target });
                    }
                }
            }
            return;
        }
        if spec.has_ranged_attack()
            && !self.is_embarked(u)
            && (!spec.sets_up() || !u.moved || self.siege_may_attack_after_moving(u))
            && !self.shooter_stacked_in_city(uid)
        {
            let priority_target = self.unit_has_priority_target(u);
            let range = self.unit_attack_range(uid);
            for pos in self.wdisk(u.pos, range) {
                if pos == u.pos || !self.map.tiles.contains_key(&pos) {
                    continue;
                }
                if self.enemy_ranged_target_at(pid, pos) {
                    let (current_visibility, visibility_viewers) =
                        visibility.get_or_insert_with(|| {
                            (self.player_vision_frame(pid), self.visibility_viewers(pid))
                        });
                    if self.combat_target_visible_at(
                        pid,
                        pos,
                        current_visibility,
                        visibility_viewers,
                    ) && self.unit_has_line_of_sight(uid, pos)
                        && !self.strike_blocked(uid, pos)
                    {
                        acts.push(Action::Ranged {
                            unit: uid,
                            target: pos,
                        });
                    }
                }
                if priority_target && self.priority_support_target_at(pid, pos).is_some() {
                    let (current_visibility, visibility_viewers) =
                        visibility.get_or_insert_with(|| {
                            (self.player_vision_frame(pid), self.visibility_viewers(pid))
                        });
                    if self.strike_target_visible_at(
                        pid,
                        pos,
                        current_visibility,
                        visibility_viewers,
                    ) && self.unit_has_line_of_sight(uid, pos)
                    {
                        acts.push(Action::PriorityTarget {
                            unit: uid,
                            target: pos,
                        });
                    }
                }
            }
        }
        if spec.is_melee_capable() {
            for pos in self.nbrs(u.pos) {
                if self.melee_order_is_legal(pid, uid, pos) {
                    acts.push(Action::Attack {
                        unit: uid,
                        target: pos,
                    });
                }
            }
        }
    }

    /// Generate only the free `RecruitGreatPerson` actions `pid` may take right
    /// now, matching [`Self::legal_actions_within`] without enumerating city
    /// faith purchases, governors, policies, or envoys.
    pub(crate) fn legal_great_person_recruit_actions(&self, pid: usize) -> Vec<Action> {
        if self.is_finished()
            || self.current != pid
            || self.is_arena()
            || self.players[pid].is_minor
            || self.has_pending_city_capture(pid)
        {
            return Vec::new();
        }
        let _memo = self.query_memo();
        let p = &self.players[pid];
        let mut acts = Vec::new();
        for kind in self.great_person_classes() {
            let kind_str = kind.as_str();
            let points = p.gpp.get(kind_str).copied().unwrap_or(0.0);
            if self.current_great_person(kind_str).is_none()
                || !self.great_person_class_offered_now(pid, kind_str)
            {
                continue;
            }
            let missing = (self.gp_cost(pid, kind_str) - points).max(0.0);
            if missing > 0.0 || !self.can_activate_current_great_person(pid, kind_str) {
                continue;
            }
            acts.push(Action::RecruitGreatPerson {
                kind: kind_str.to_string(),
            });
        }
        acts
    }

    /// Generate only `ReassignGovernor` actions for `pid` (optionally narrowed
    /// to a single destination city), matching [`Self::legal_actions_within`].
    pub(crate) fn legal_governor_reassign_actions(
        &self,
        pid: usize,
        target_city: Option<u32>,
    ) -> Vec<Action> {
        if self.is_finished()
            || self.current != pid
            || self.is_arena()
            || self.players[pid].is_minor
            || self.has_pending_city_capture(pid)
        {
            return Vec::new();
        }
        let p = &self.players[pid];
        if p.governor_roster.is_empty() {
            return Vec::new();
        }
        let mut acts = Vec::new();
        if let Some(city) = target_city {
            if p.governor_roster
                .values()
                .any(|other| other.city == Some(city))
            {
                return acts;
            }
            for (governor, state) in &p.governor_roster {
                if self.turn >= state.disabled_until && self.may_post_governor(pid, *governor, city)
                {
                    acts.push(Action::ReassignGovernor {
                        governor: Name::new(governor),
                        city,
                    });
                }
            }
            return acts;
        }
        let cities = self.player_city_ids(pid);
        for (governor, state) in &p.governor_roster {
            let abroad = self.foreign_governor_posts(pid, *governor);
            for &city in cities.iter().chain(&abroad) {
                if state.city != Some(city)
                    && self.turn >= state.disabled_until
                    && !p
                        .governor_roster
                        .values()
                        .any(|other| other.city == Some(city))
                {
                    acts.push(Action::ReassignGovernor {
                        governor: Name::new(governor),
                        city,
                    });
                }
            }
        }
        acts
    }

    /// Cities whose purchase menus may be enumerated independently.
    ///
    /// A pending capture replaces the whole legal-action space, just as it
    /// does in [`legal_actions_within`]. Keeping that gate here lets the AI
    /// distribute only city-local work without first paying for the full
    /// empire action list it intends to discard.
    pub(crate) fn purchase_action_city_ids(&self, pid: usize) -> Vec<u32> {
        if self.is_finished() || self.current != pid || self.has_pending_city_capture(pid) {
            Vec::new()
        } else {
            self.player_city_ids(pid)
        }
    }

    /// Purchase actions contributed by one city, separated into the stock
    /// PURCHASES block and the later EMPIRE block.
    ///
    /// The two vectors must stay separate: callers flatten every city's first
    /// vector before any city's second vector, reproducing the order of
    /// `legal_actions_within(PURCHASES | EMPIRE)` after non-purchase actions
    /// are filtered away. That stable order is an AI tie-break input.
    pub(crate) fn legal_purchase_actions_for_city(
        &self,
        pid: usize,
        cid: u32,
    ) -> (Vec<Action>, Vec<Action>) {
        let prefilter = self.purchase_prefilter(pid);
        let (mut purchases, mut empire) = (Vec::new(), Vec::new());
        if let Some(shop) = Shop::of(&prefilter.buyer, cid) {
            self.push_city_purchases(&shop, true, &prefilter, &mut purchases);
            shop.add_empire_purchases(true, &mut empire);
        }
        (purchases, empire)
    }

    fn purchase_prefilter(&self, pid: usize) -> PurchasePrefilter<'_> {
        let annexes_tiles = self.annexes_tiles_with_own_yields(pid);
        let plot_costs = [1, 2, 3].map(|ring| {
            if annexes_tiles {
                self.tile_purchase_cost(pid, ring)
            } else {
                f64::INFINITY
            }
        });
        PurchasePrefilter {
            buyer: Buyer::of(self, pid),
            annexes_tiles,
            plot_costs,
            cold_plots_for_half: self.has_last_best_west(pid),
            host_plot_purchases_empty: self.host_plot_purchases.is_empty(),
        }
    }

    /// One city's block of the purchase menu: its plots, the buildings Gold buys, the
    /// districts a Governor opens to Gold or Faith, and its units.
    ///
    /// `keep_prices` shares the units' prices with the rest of a [`QueryMemo`]. One menu
    /// asks each price once, so only a caller that already holds a memo gains by it.
    fn push_city_purchases(
        &self,
        shop: &Shop<'_, '_>,
        keep_prices: bool,
        prefilter: &PurchasePrefilter<'_>,
        purchases: &mut Vec<Action>,
    ) {
        self.push_legal_plot_purchases_with(shop.buyer.pid, shop.cid, prefilter, purchases);
        shop.add_buildings(Currency::Gold, purchases);
        shop.add_districts(purchases);
        shop.add_units(&Currency::ALL, keep_prices, purchases);
    }

    /// The plots one city may buy, by position: the head of that city's
    /// block of the purchase menu.
    fn push_legal_plot_purchases_with(
        &self,
        pid: usize,
        cid: u32,
        prefilter: &PurchasePrefilter<'_>,
        purchases: &mut Vec<Action>,
    ) {
        if !prefilter.annexes_tiles {
            return;
        }
        let gold = self.players[pid].gold;
        let city = &self.cities[&cid];
        if city.owner != pid {
            return;
        }
        if !prefilter.host_plot_purchases_empty {
            if let Some(entries) = self.host_plot_purchases.get(&cid) {
                let mut seen = Vec::with_capacity(entries.len());
                for entry in entries {
                    seen.push(entry.pos);
                }
                seen.sort_unstable();
                seen.dedup();
                let mut plots = seen
                    .into_iter()
                    .filter_map(|position| {
                        self.plot_purchase_cost(pid, cid, position)
                            .filter(|cost| gold + f64::EPSILON >= *cost)
                            .map(|cost| (position, cost))
                    })
                    .collect::<Vec<_>>();
                plots.sort_unstable_by_key_shared(|(position, _)| *position);
                for (pos, cost) in plots {
                    purchases.push(Action::BuyPlot {
                        city: cid,
                        pos,
                        cost,
                    });
                }
                return;
            }
        }
        let cold = crate::name!("tundra");
        let cheapest = |price: f64| {
            if prefilter.cold_plots_for_half {
                Self::last_best_west_plot_price(price, cold)
            } else {
                price
            }
        };
        let affordable = |price: &&f64| gold + f64::EPSILON >= cheapest(**price);
        let max_ring = prefilter.plot_costs.iter().filter(affordable).count() as i32;
        if max_ring == 0 {
            return;
        }
        let explored = &self.players[pid].explored;
        let tiles = self.map.tiles.values().as_slice();
        let adj = self.map.cached_neighbor_indices();
        let mut plots = Vec::new();
        self.map.for_each_disk(city.pos, max_ring, |position| {
            let Some(idx) = self.map.tiles.index_of(position) else {
                return;
            };
            let tile = &tiles[idx];
            if tile.owner_city.is_some()
                || !explored.contains(&position)
                || self.is_seen_to_be_anothers(pid, position)
            {
                return;
            }
            let ring = self.wdist(city.pos, position);
            let Some(&cost) = prefilter.plot_costs.get((ring - 1) as usize) else {
                return;
            };
            let cost = if prefilter.cold_plots_for_half {
                Self::last_best_west_plot_price(cost, tile.terrain)
            } else {
                cost
            };
            if gold + f64::EPSILON < cost {
                return;
            }
            let fallback_nbrs;
            let nbr_slice = match adj {
                Some(a) => a[idx].as_slice(),
                None => {
                    fallback_nbrs = self.map.neighbor_indices(idx);
                    fallback_nbrs.as_slice()
                }
            };
            if nbr_slice
                .iter()
                .any(|&n| tiles[n as usize].owner_city == Some(cid))
            {
                plots.push((position, cost));
            }
        });
        plots.sort_unstable_by_key_shared(|(position, _)| *position);
        for (pos, cost) in plots {
            purchases.push(Action::BuyPlot {
                city: cid,
                pos,
                cost,
            });
        }
    }

    /// The plots on [`Self::legal_purchase_actions`], in the order it lists
    /// them, without the rest of the menu.
    ///
    /// A caller that shops only for land was listing every unit, building
    /// and district every city could buy, each with a `can_produce` and a
    /// price, to keep the plots and drop the rest. The plots are the head of
    /// each city's block and no other block holds one, so walking the cities
    /// in the menu's order and taking only that head gives the same plots in
    /// the same order.
    pub(crate) fn legal_plot_purchases(&self, pid: usize) -> Vec<Action> {
        let _memo = self.query_memo();
        let prefilter = self.purchase_prefilter(pid);
        if !prefilter.annexes_tiles {
            return Vec::new();
        }
        let mut plots = Vec::new();
        for cid in self.purchase_action_city_ids(pid) {
            self.push_legal_plot_purchases_with(pid, cid, &prefilter, &mut plots);
        }
        plots
    }

    /// The buildings on [`Self::legal_purchase_actions`] that Faith buys, in the order it
    /// lists them. Few cities sell one, and nothing else on the list is priced to find out.
    pub(crate) fn legal_faith_building_purchases(&self, pid: usize) -> Vec<Action> {
        let mut buildings = Vec::new();
        if self.players[pid].is_minor {
            return buildings;
        }
        let _memo = self.query_memo();
        let buyer = Buyer::of(self, pid);
        for cid in self.purchase_action_city_ids(pid) {
            if let Some(shop) = Shop::of(&buyer, cid) {
                shop.add_buildings(Currency::Faith, &mut buildings);
            }
        }
        buildings
    }

    /// The units on [`Self::legal_purchase_actions`] that Faith buys, but for preachers, in the
    /// order it lists them.
    pub(crate) fn legal_faith_unit_purchases(&self, pid: usize) -> Vec<Action> {
        let mut units = Vec::new();
        let memo = self.query_memo();
        let buyer = Buyer::of(self, pid);
        for cid in self.purchase_action_city_ids(pid) {
            if let Some(shop) = Shop::of(&buyer, cid) {
                shop.add_units(&[Currency::Faith], !memo.is_outermost(), &mut units);
            }
        }
        units
    }

    /// The nuclear strikes on [`Self::legal_actions`], in its order. Few empires hold a
    /// device, and to find out nothing else on that list is worked out.
    pub(crate) fn legal_nuclear_strikes(&self, pid: usize) -> Vec<Action> {
        let mut strikes = Vec::new();
        let p = &self.players[pid];
        if self.is_finished()
            || self.current != pid
            || !p.alive
            || p.is_minor
            || self.is_arena()
            || !self.pending_city_capture_actions(pid).is_empty()
        {
            return strikes;
        }
        let _memo = self.query_memo();
        self.push_nuclear_strikes(pid, p, &mut strikes);
        strikes
    }

    /// Purchase-only projection of
    /// `legal_actions_within(PURCHASES | EMPIRE)`, in identical relative
    /// order and under one query-memo scope.
    pub(crate) fn legal_purchase_actions(&self, pid: usize) -> Vec<Action> {
        let city_ids = self.purchase_action_city_ids(pid);
        if city_ids.is_empty() {
            return Vec::new();
        }
        let memo = self.query_memo();
        let prefilter = self.purchase_prefilter(pid);
        // A price memo has useful hits only when a caller already holds the
        // read-only scope around this menu. Otherwise each ordinary quote is
        // unique to this one enumeration, and the BTreeMap key plus insertion
        // is pure overhead.
        let cache_unit_prices = !memo.is_outermost();
        let mut actions = Vec::new();
        let mut empire_actions = Vec::new();
        for cid in city_ids {
            let Some(shop) = Shop::of(&prefilter.buyer, cid) else {
                continue;
            };
            self.push_city_purchases(&shop, cache_unit_prices, &prefilter, &mut actions);
            shop.add_empire_purchases(cache_unit_prices, &mut empire_actions);
        }
        actions.append(&mut empire_actions);
        actions
    }

    /// Every action `pid` could legally take right now.
    pub fn legal_actions(&self, pid: usize) -> Vec<Action> {
        self.legal_actions_within(pid, ActionFamilies::ALL)
    }

    /// `legal_actions`, skipping the enumeration of families the caller does
    /// not need.
    ///
    /// The named families let a caller avoid unrelated work: an agent looking
    /// for purchases no longer also walks every unit, prices every upgrade,
    /// builds live visibility, or values every diplomatic offer. `EndTurn` is
    /// retained for every non-capture query; all other returned actions belong
    /// to a requested family. See [`ActionFamilies`] for the mapping.
    pub fn legal_actions_within(&self, pid: usize, families: ActionFamilies) -> Vec<Action> {
        if self.is_finished() || self.current != pid {
            return vec![];
        }
        if !self.players[pid].alive {
            return vec![Action::EndTurn];
        }
        // Enumerating what a civilization may do asks the same questions of
        // the same cities many times over — what each produces, what each is
        // worth, how content each is. One memo scope over the whole
        // enumeration answers each of them once.
        let _memo = self.query_memo();
        let capture_actions = self.pending_city_capture_actions(pid);
        if !capture_actions.is_empty() {
            return capture_actions;
        }
        // A battlefield is decided by the fighting. The empire game around
        // a war — governments and policies, governors, religion, Great
        // People, envoys and trade routes, deals, the ballots of a Congress
        // that never convenes here, declarations against a rival the arena
        // already has at war — is never put to a seat on an arena, so a
        // player there is asked for orders and nothing else. Research and
        // civics are handled below: the arena picks its own research
        // (`arena_auto_research`) and pays no Culture at all.
        let families = if self.is_arena() {
            families.without(ActionFamilies::OFF_THE_BATTLEFIELD)
        } else {
            families
        };
        let p = &self.players[pid];
        let want_core = families.has(ActionFamilies::CORE);
        let want_strikes = want_core || families.has(ActionFamilies::STRIKES);
        let want_units = families.has(ActionFamilies::UNITS);
        let mut acts = if want_core {
            let mut acts = self.asking_city_actions(pid);
            acts.extend(self.legal_unit_upgrade_actions(pid));
            acts
        } else {
            Vec::new()
        };
        let needs_visibility = want_strikes || want_units;
        let current_visibility = if needs_visibility {
            self.player_vision_frame(pid)
        } else {
            Arc::new(TileBits::default())
        };
        let visibility_viewers = if needs_visibility {
            self.visibility_viewers(pid)
        } else {
            BTreeSet::new()
        };
        if want_core {
            for spy_id in self
                .spies
                .values()
                .filter(|spy| spy.owner == pid)
                .map(|spy| spy.id)
            {
                acts.extend(self.legal_spy_actions(pid, spy_id));
            }
        }
        let unit_order_ids = if want_units {
            self.player_unit_ids(pid)
        } else {
            Vec::new()
        };
        self.push_unit_order_actions(
            pid,
            p,
            unit_order_ids,
            &current_visibility,
            &visibility_viewers,
            &mut acts,
        );
        if families.has(ActionFamilies::CORPORATIONS) && self.game_mode("monopolies") {
            for city in self.cities.values().filter(|city| city.owner == pid) {
                for position in &city.owned_tiles {
                    if self.can_found_corporation(pid, *position) {
                        acts.push(Action::FoundCorporation { pos: *position });
                    }
                }
            }
        }
        if families.has(ActionFamilies::PRODUCTS) && self.game_mode("monopolies") {
            for city in self.cities.values().filter(|city| city.owner == pid) {
                for product in &city.products {
                    for target in self.cities.values().filter(|target| {
                        target.owner == pid
                            && target.id != city.id
                            && target.products.len() < self.product_capacity(target)
                    }) {
                        acts.push(Action::MoveProduct {
                            from: city.id,
                            to: target.id,
                            product: Name::new(product),
                        });
                    }
                }
            }
        }
        if families.has(ActionFamilies::FORMATIONS) {
            let owned_units = self.player_unit_ids(pid);
            // Releasing an escort belongs with the action that forms it.  In
            // particular, callers that ask only for FORMATIONS must be able
            // to both create and dissolve an escort formation.
            for &uid in &owned_units {
                if self.units[&uid].linked_to.is_some()
                    && !self.noncombat_action_blocked_by_zoc(uid)
                {
                    acts.push(Action::UnlinkUnits { unit: uid });
                }
            }
            // Its leader stands for a whole formation.
            let led = |unit: &Unit| unit.linked_to.is_some() && !self.is_linked_leader(unit.id);
            for (index, &uid) in owned_units.iter().enumerate() {
                let u1 = &self.units[&uid];
                if led(u1) {
                    continue;
                }
                for &other in &owned_units[index + 1..] {
                    let u2 = &self.units[&other];
                    if led(u2) {
                        continue;
                    }
                    // Either may give the order, and the one that does needs Movement.
                    let pairs = [(uid, other), (other, uid)];
                    let ordered = |(unit, with): &(u32, u32)| {
                        u1.kind == u2.kind && self.can_combine_units(pid, *unit, *with).is_some()
                    };
                    if let Some((unit, with)) = pairs.into_iter().find(ordered) {
                        acts.push(Action::CombineUnits { unit, with });
                    }
                    if u1.pos == u2.pos {
                        let uid_military = self.rules.units[u1.kind].class == "military";
                        let (unit, with) = if uid_military {
                            (uid, other)
                        } else {
                            (other, uid)
                        };
                        if self.can_link_units(pid, unit, with) {
                            acts.push(Action::LinkUnits { unit, with });
                        }
                    }
                }
            }
        }
        let want_purchases = families.has(ActionFamilies::PURCHASES);
        let purchase_city_ids = if want_purchases {
            self.player_city_ids(pid)
        } else {
            Vec::new()
        };
        self.push_city_purchase_actions(pid, purchase_city_ids, &mut acts);
        if want_core {
            self.push_core_actions(pid, p, &mut acts);
        }
        if want_strikes {
            self.push_strike_actions(pid, &current_visibility, &visibility_viewers, &mut acts);
        }
        if families.has(ActionFamilies::EMPIRE) && !p.is_minor {
            self.push_empire_actions(pid, p, &mut acts);
        }
        if families.has(ActionFamilies::DEALS) && p.is_major() {
            self.push_deal_actions(pid, &mut acts);
        }
        if families.has(ActionFamilies::DIPLOMACY) && !p.is_barbarian {
            self.push_diplomacy_actions(pid, p, &mut acts);
            acts.retain(|act| !self.offers_too_soon(pid, act));
        }
        acts.push(Action::EndTurn);
        acts
    }

    /// The orders each of `pid`'s units could take this turn.
    fn push_unit_order_actions(
        &self,
        pid: usize,
        p: &Player,
        unit_order_ids: Vec<u32>,
        current_visibility: &Arc<TileBits>,
        visibility_viewers: &BTreeSet<usize>,
        acts: &mut Vec<Action>,
    ) {
        for uid in unit_order_ids {
            let u = &self.units[&uid];
            let spec = &self.rules.units[u.kind];
            let embarked = self.is_embarked(u);
            if self.noncombat_action_blocked_by_zoc(uid) {
                continue;
            }
            for promotion in self.available_promotions(uid) {
                acts.push(Action::Promote {
                    unit: uid,
                    promotion: Name::new(&promotion),
                });
            }
            if spec.domain.as_deref() == Some("air") {
                if u.moves_left > 0.0 {
                    let range = self.unit_attack_range(uid);
                    let origin = self.air_operation_origin(uid);
                    for target in self.wdisk(origin, range) {
                        if target != origin
                            && u.attacks_left > 0
                            && !self.strike_blocked(uid, target)
                            && self.enemy_air_strike_target_at(pid, uid, target)
                            && self.strike_target_visible_at(
                                pid,
                                target,
                                current_visibility,
                                visibility_viewers,
                            )
                        {
                            acts.push(Action::AirStrike { unit: uid, target });
                        }
                        if target != origin
                            && spec.promotion_class == "air_bomber"
                            && u.attacks_left > 0
                            && !self.strike_blocked(uid, target)
                            && self.healthy_enough_to_deliver(u, u.hp)
                            && self.sees(current_visibility, target)
                            && self.air_pillageable_at(pid, target)
                        {
                            acts.push(Action::AirPillage { unit: uid, target });
                        }
                        if target != origin
                            && u.attacks_left > 0
                            && self.unit_has_priority_target(u)
                            && self.priority_target_for(pid, uid, target).is_some()
                            && self.strike_target_visible_at(
                                pid,
                                target,
                                current_visibility,
                                visibility_viewers,
                            )
                        {
                            acts.push(Action::PriorityTarget { unit: uid, target });
                        }
                    }
                    for base in self.wdisk(u.pos, self.air_rebase_range(uid)) {
                        if base != u.pos && self.can_air_base_at(pid, base, Some(uid)) {
                            acts.push(Action::AirRebase {
                                unit: uid,
                                to: base,
                            });
                        }
                    }
                    if !spec.siege && u.attacks_left > 0 {
                        self.add_air_patrols(u, acts);
                    }
                }
                continue;
            }
            if u.moves_left > 0.0 {
                for n in self.nbrs(u.pos) {
                    if self.can_move(uid, n) {
                        acts.push(Action::Move { unit: uid, to: n });
                    }
                }
                for destination in self.airlift_destinations(pid, uid) {
                    acts.push(Action::Move {
                        unit: uid,
                        to: destination,
                    });
                }
                acts.extend(self.paradrop_actions(pid, uid));
                acts.extend(self.jump_actions(pid, uid));
                if spec.class == "military" {
                    if !embarked
                        && spec.has_ranged_attack()
                        && u.attacks_left > 0
                        && (!spec.sets_up() || !u.moved || self.siege_may_attack_after_moving(u))
                        && !self.shooter_stacked_in_city(uid)
                    {
                        let range = self.unit_attack_range(uid);
                        for pos in self.wdisk(u.pos, range) {
                            if pos == u.pos || !self.map.tiles.contains_key(&pos) {
                                continue;
                            }
                            if self.enemy_ranged_target_at(pid, pos)
                                && self.combat_target_visible_at(
                                    pid,
                                    pos,
                                    current_visibility,
                                    visibility_viewers,
                                )
                                && self.unit_has_line_of_sight(uid, pos)
                                && !self.strike_blocked(uid, pos)
                            {
                                acts.push(Action::Ranged {
                                    unit: uid,
                                    target: pos,
                                });
                            }
                            if self.unit_has_priority_target(u)
                                && self.priority_support_target_at(pid, pos).is_some()
                                && self.strike_target_visible_at(
                                    pid,
                                    pos,
                                    current_visibility,
                                    visibility_viewers,
                                )
                                && self.unit_has_line_of_sight(uid, pos)
                            {
                                acts.push(Action::PriorityTarget {
                                    unit: uid,
                                    target: pos,
                                });
                            }
                        }
                    }
                    if spec.is_melee_capable() && u.attacks_left > 0 {
                        for pos in self.nbrs(u.pos) {
                            if self.melee_order_is_legal(pid, uid, pos) {
                                acts.push(Action::Attack {
                                    unit: uid,
                                    target: pos,
                                });
                            }
                        }
                    }
                }
            }
            // Founding needs movement left too, and no Isolationism; see `do_found_city`.
            if u.kind == "settler"
                && !p.is_minor
                && u.moves_left > 0.0
                && self.can_found_city(uid)
                && self.policy_effect(pid, crate::name!("no_settling")) <= 0.0
            {
                acts.push(Action::FoundCity { unit: uid });
            }
            // ⚠ MOVEMENT IS REQUIRED TO BUILD, AND BUILDING SPENDS ALL OF IT.
            //
            // Civilization VI refuses `BUILD_IMPROVEMENT` from a unit with no
            // movement left, and completing one zeroes the unit's movement. So a
            // builder that has already improved a tile this turn cannot improve
            // another, and CIVVIS was proposing exactly that.
            //
            // Measured on live run `civvis-20260804T091315Z`: **all 19
            // `improve_refused` events** in the game had the right improvement for
            // the terrain, on a tile we owned, with the enabling tech researched,
            // with build charges remaining, and with the builder standing on the
            // target — and every one had `moves=0` after spending a charge that
            // same turn. Nothing else distinguished them.
            //
            // The project branch four lines below already required `moves_left`;
            // this one did not, which is what made the omission visible.
            if (u.kind == "builder" || !spec.builds.is_empty())
                && u.charges > 0
                && u.moves_left > 0.0
            {
                for imp in self.valid_improvements(pid, u.pos) {
                    if (u.kind == "builder" && !self.rules.improvements[&imp].builder_buildable)
                        || (u.kind != "builder" && !spec.builds.contains(&imp))
                    {
                        continue;
                    }
                    acts.push(Action::Improve {
                        unit: uid,
                        improvement: Name::new(&imp),
                    });
                }
                for (pos, improvement) in self.improvements_beside(pid, uid) {
                    acts.push(Action::ImproveBeside {
                        unit: uid,
                        improvement,
                        pos,
                    });
                }
                for operation in self.land_operations(pid, u) {
                    acts.push(Action::Improve {
                        unit: uid,
                        improvement: Name::new(&operation),
                    });
                }
            }
            if u.kind == "builder" && u.charges > 0 && u.moves_left > 0.0 {
                for city in self.player_city_ids(pid) {
                    if self.can_contribute_project(pid, uid, city) {
                        acts.push(Action::ContributeProject { unit: uid, city });
                    }
                }
            }
            if (u.kind == "military_engineer"
                || (u.kind == "builder"
                    && (self.owns_civ_unique(pid, "Aztec") || self.led_by_the_first_emperor(pid))))
                && u.charges > 0
                && u.moves_left > 0.0
            {
                for city in self.player_city_ids(pid) {
                    if self.can_contribute_district(pid, uid, city) {
                        acts.push(Action::ContributeDistrict { unit: uid, city });
                    }
                }
            }
            if self.can_build_railroad(pid, uid) {
                acts.push(Action::BuildRailroad { unit: uid });
            }
            if self.can_build_road(pid, uid) {
                acts.push(Action::BuildRoad { unit: uid });
            }
            if self.rock_concert_tourism(pid, uid).is_some() {
                acts.push(Action::PerformConcert { unit: uid });
            }
            if self.can_retire_commander(pid, uid) {
                acts.push(Action::RetireGreatPerson { unit: uid });
            }
            if self.can_repair_improvement(pid, uid) {
                acts.push(Action::RepairImprovement { unit: uid });
            }
            if self.can_clear_contamination(pid, uid) {
                acts.push(Action::ClearContamination { unit: uid });
            }
            if self.can_unit_pillage(pid, u) {
                acts.push(Action::Pillage { unit: uid });
            }
            if self.can_pillage_road(pid, u) {
                acts.push(Action::PillageRoad { unit: uid });
            }
            if self.can_repair_road(pid, u) {
                acts.push(Action::RepairRoad { unit: uid });
            }
            if self.can_remove_improvement(pid, u) {
                acts.push(Action::RemoveImprovement { unit: uid });
            }
            for target in self.coastal_raid_targets(pid, u) {
                acts.push(Action::CoastalRaid { unit: uid, target });
            }
            // A preacher given to a city of no religion has none to spread.
            let preaches = spec.religious_spread > 0.0 && u.religion.is_some();
            if preaches && u.charges > 0 && u.moves_left > 0.0 {
                let near_city = self.city_at(u.pos).is_some()
                    || self
                        .nbrs(u.pos)
                        .iter()
                        .any(|position| self.city_at(*position).is_some());
                if near_city {
                    acts.push(Action::Spread { unit: uid });
                }
            }
            if spec.class == "military" && !embarked && u.moves_left > 0.0 {
                for target_unit in self.unit_ids_at(u.pos) {
                    if self.is_heretic_to(pid, &self.units[target_unit]) {
                        acts.push(Action::CondemnHeretic {
                            unit: uid,
                            target_unit: *target_unit,
                        });
                    }
                }
            }
            if self.can_plunder_trade_route(pid, u) {
                acts.push(Action::PlunderTradeRoute { unit: uid });
            }
            self.push_religious_special_actions(pid, p, uid, u, acts);
            if self.may_convert_barbarians(u)
                && self.barb_pid.is_some_and(|barbarian| {
                    self.wdisk(u.pos, 1)
                        .into_iter()
                        .flat_map(|position| self.unit_ids_at(position))
                        .any(|other| self.units[other].owner == barbarian)
                })
            {
                acts.push(Action::ConvertBarbarians { unit: uid });
            }
        }
    }

    /// What each of `pid`'s cities could build and buy: plots, producible
    /// items with the buildings Gold buys beside them, the districts a governor
    /// opens to Gold or Faith, and units.
    ///
    /// The purchases are the purchase menu's, in its order. They were priced
    /// here one unit, size and currency at a time, each asking again what the
    /// menu works out once for the empire and once for the city; a player's
    /// every order is answered with this list, and that was a fifth of it
    /// (docs/SIMULATOR_PERFORMANCE.md, 2026-12-23).
    fn push_city_purchase_actions(
        &self,
        pid: usize,
        purchase_city_ids: Vec<u32>,
        acts: &mut Vec<Action>,
    ) {
        if purchase_city_ids.is_empty() {
            return;
        }
        let prefilter = self.purchase_prefilter(pid);
        for cid in purchase_city_ids {
            // One enumeration asks each price once, so there is nothing to
            // remember, and `push_empire_actions` lists the EMPIRE block.
            let mut menu = Vec::new();
            if let Some(shop) = Shop::of(&prefilter.buyer, cid) {
                self.push_city_purchases(&shop, false, &prefilter, &mut menu);
            }
            let mut menu = menu.into_iter().peekable();
            while let Some(plot) = menu.next_if(|act| matches!(act, Action::BuyPlot { .. })) {
                acts.push(plot);
            }
            let mut for_gold = Vec::new();
            while let Some(act) = menu.next_if(|act| matches!(act, Action::BuyBuilding { .. })) {
                for_gold.push(act);
            }
            for item in self.producible_items(pid, cid) {
                let bought = for_gold.iter().position(|act| match (act, &item) {
                    (Action::BuyBuilding { building, .. }, Item::Building { building: made }) => {
                        building == made
                    }
                    _ => false,
                });
                acts.push(Action::Produce { city: cid, item });
                if let Some(at) = bought {
                    acts.push(for_gold.swap_remove(at));
                }
            }
            acts.extend(menu);
        }
    }

    /// The rest of `CORE`: city-state actions, the research and civic choices,
    /// and what `pid`'s units and cities can do besides move.
    fn push_core_actions(&self, pid: usize, p: &Player, acts: &mut Vec<Action>) {
        for city_state in self.players.iter().filter(|player| {
            player.is_city_state() && player.alive && self.suzerain_of(player.id) == Some(pid)
        }) {
            if self
                .levy_cost(pid, city_state.id)
                .is_some_and(|cost| self.can_pay_a_levy(pid, cost))
            {
                acts.push(Action::LevyMilitary {
                    player: city_state.id,
                });
            }
        }
        // Another node may be taken up at any time. A live mirror switches
        // through the host's quotes, which name what it accepts.
        if !self.is_arena()
            && (p.research.is_none() || !self.host_research_quotes.contains_key(&pid))
        {
            for t in self.available_techs(pid) {
                if p.research.as_deref() != Some(t.as_str()) {
                    acts.push(Action::Research {
                        tech: Name::new(&t),
                    });
                }
            }
        }
        if !self.is_arena() {
            for c in self.available_civics(pid) {
                if p.civic.as_deref() != Some(c.as_str()) {
                    acts.push(Action::Civic {
                        civic: Name::new(&c),
                    });
                }
            }
        }
        for uid in self.player_unit_ids(pid) {
            let u = self.units[&uid].clone();
            if self.unit_can_fortify(&u) && u.moves_left > 0.0 && !u.fortified {
                acts.push(Action::Fortify { unit: uid });
            }
        }
    }

    /// The shots `pid`'s walled city centers and defending districts have.
    fn push_strike_actions(
        &self,
        pid: usize,
        current_visibility: &Arc<TileBits>,
        visibility_viewers: &BTreeSet<usize>,
        acts: &mut Vec<Action>,
    ) {
        for cid in self.player_city_ids(pid) {
            if self.city_can_strike(&self.cities[&cid]) {
                let cpos = self.cities[&cid].pos;
                for pos in self.wdisk(cpos, 2) {
                    if !self.map.tiles.contains_key(&pos) {
                        continue;
                    }
                    // See `peaceful_foreign_unit_at`: a city strike is a
                    // plot order too, and the host picks its defender.
                    let hit = !self.peaceful_foreign_unit_at(pid, pos)
                        && self.unit_ids_at(pos).iter().any(|oid| {
                            let o = &self.units[oid];
                            o.owner != pid
                                && self.is_at_war(pid, o.owner)
                                && self.rules.units[o.kind].class == "military"
                        });
                    if hit
                        && self.city_at(pos).is_none()
                        && self.defending_district_at(pos).is_none()
                        && self.combat_target_visible_at(
                            pid,
                            pos,
                            current_visibility,
                            visibility_viewers,
                        )
                        && self.has_line_of_sight(cpos, pos, true)
                    {
                        acts.push(Action::CityStrike {
                            city: cid,
                            target: pos,
                        });
                    }
                }
            }
            let city = &self.cities[&cid];
            for district in self.defending_districts(city) {
                if !self.defending_district_can_strike(city, &district) {
                    continue;
                }
                let source = district.pos;
                for pos in self.wdisk(source, 2) {
                    // See `peaceful_foreign_unit_at`: same plot order, same
                    // host-chosen defender, same surprise war.
                    let hit = !self.peaceful_foreign_unit_at(pid, pos)
                        && self.unit_ids_at(pos).iter().any(|id| {
                            let other = &self.units[id];
                            other.owner != pid
                                && self.is_at_war(pid, other.owner)
                                && self.rules.units[other.kind].class == "military"
                        });
                    if hit
                        && self.city_at(pos).is_none()
                        && self.defending_district_at(pos).is_none()
                        && self.combat_target_visible_at(
                            pid,
                            pos,
                            current_visibility,
                            visibility_viewers,
                        )
                        && self.has_line_of_sight(source, pos, true)
                    {
                        acts.push(self.defending_district_strike_action(cid, &district, pos));
                    }
                }
            }
        }
    }

    /// Every nuclear strike of the EMPIRE block, in its order.
    fn push_nuclear_strikes(&self, pid: usize, p: &Player, acts: &mut Vec<Action>) {
        // Nuclear strikes are enumerated against enemy city centers some
        // platform can reach; arbitrary revealed tiles remain legal through
        // apply.
        for (device_key, thermonuclear, weapon) in [
            ("project_effect:nuclear_devices", false, "nuclear_device"),
            (
                "project_effect:thermonuclear_devices",
                true,
                "thermonuclear_device",
            ),
        ] {
            if p.counters.get(device_key).copied().unwrap_or(0) <= 0 {
                continue;
            }
            let weapon = &self.rules.wmds[weapon];
            let (range, blast_radius) = (weapon.icbm_strike_range, weapon.blast_radius);
            // Hoisted once rather than rebuilt per candidate target: a
            // carrier's reach does not depend on which city the order names,
            // and rescanning every unit inside a doubly-nested city loop
            // would put the whole roster in a hot enumeration path.
            let carriers = self.wmd_carriers(pid, thermonuclear);
            let launchers: Vec<(u32, Vec<Pos>)> = self
                .cities
                .values()
                .filter(|city| city.owner == pid)
                .map(|city| {
                    let silos = city
                        .owned_tiles
                        .iter()
                        .copied()
                        .filter(|position| self.has_a_working_silo(*position))
                        .collect();
                    (city.id, silos)
                })
                .collect();
            for enemy in self.cities.values() {
                if !self.is_at_war(pid, enemy.owner)
                    || !p.explored.contains(&enemy.pos)
                    || !self.blast_spares_the_peaceful(pid, &self.wdisk(enemy.pos, blast_radius))
                {
                    continue;
                }
                let in_reach = |from: Pos, reach: i32| {
                    let distance = self.wdist(from, enemy.pos);
                    distance > blast_radius && distance <= reach
                };
                let mut offered = false;
                for (launch, silos) in &launchers {
                    if silos.iter().any(|position| in_reach(*position, range)) {
                        offered = true;
                        acts.push(Action::WmdStrike {
                            city: *launch,
                            target: enemy.pos,
                            thermonuclear,
                        });
                    }
                }
                // A carrier in range makes the target reachable whichever city
                // the order names, so offer the shot once rather than per city.
                if !offered
                    && carriers
                        .iter()
                        .any(|(_, from, reach)| in_reach(*from, *reach))
                {
                    if let Some((launch, _)) = launchers.first() {
                        acts.push(Action::WmdStrike {
                            city: *launch,
                            target: enemy.pos,
                            thermonuclear,
                        });
                    }
                }
            }
        }
    }

    /// Empire-wide choices: government and policies, trade routes, Envoys,
    /// nuclear strikes, the Moon, Great People, governors and the rest of
    /// `EMPIRE`.
    fn push_empire_actions(&self, pid: usize, p: &Player, acts: &mut Vec<Action>) {
        let may_change_government = self
            .government_change_cost(pid)
            .is_some_and(|price| price <= p.gold);
        for (g, spec) in &self.rules.governments {
            if !may_change_government {
                break;
            }
            let ok = spec
                .civic
                .as_ref()
                .map(|c| p.civics.contains(c))
                .unwrap_or(true);
            // A second change has to wait out the Anarchy the first one
            // caused.
            if ok && p.government.as_deref() != Some(g.as_str()) && p.anarchy_turns == 0 {
                acts.push(Action::Government {
                    government: Name::new(g),
                });
            }
        }
        if self.can_change_policies(pid) {
            for card in self.available_policies(pid) {
                let mut next = p.policies.clone();
                next.insert(Name::new(&card));
                if self.policies_fit(pid, &next) {
                    acts.push(Action::SlotPolicy {
                        policy: Name::new(&card),
                    });
                }
            }
            for card in &p.policies {
                acts.push(Action::UnslotPolicy {
                    policy: Name::new(card),
                });
            }
        }
        acts.extend(self.tile_swaps(pid));
        // An idle Trader may change its origin city with no route slot free.
        for uid in self.player_unit_ids(pid) {
            if self.units[&uid].kind != "trader" || self.noncombat_action_blocked_by_zoc(uid) {
                continue;
            }
            for city in self.player_city_ids(pid) {
                if self.can_transfer_trader(pid, uid, city) {
                    acts.push(Action::TransferTrader { unit: uid, city });
                }
            }
        }
        if self.active_routes(pid) < self.trade_capacity(pid) {
            for uid in self.player_unit_ids(pid) {
                // A zone of control can stop departure too (`bce110`).
                let unit = &self.units[&uid];
                if unit.kind != "trader"
                    || self.noncombat_action_blocked_by_zoc(uid)
                    || self.ffa_operation_lacks_movement(unit)
                {
                    continue;
                }
                let origin = match self.city_at(unit.pos) {
                    Some(cid) if self.cities[&cid].owner == pid => cid,
                    _ => continue,
                };
                // Ask the one validator `do_trade_route` will consult,
                // not a looser paraphrase of it. The inline filter here
                // used to skip `blocked_trade_routes` and the World
                // Congress embargo, so run civvis-20260815T081505Z
                // reported "routes=2" in its notes for 54 straight turns
                // while the trader idled — both destinations had been
                // host-refused at t25/t26 and the actual picker rightly
                // proposed nothing. An action this enumeration offers
                // must be one the engine would take.
                for dest in self.trade_route_destinations(pid, origin) {
                    acts.push(Action::TradeRoute {
                        unit: uid,
                        city: dest,
                    });
                }
            }
        }
        if p.envoys_free > 0 {
            for m in &self.players {
                if self.can_send_envoy(pid, m.id) {
                    acts.push(Action::SendEnvoy { player: m.id });
                }
            }
        }
        self.push_nuclear_strikes(pid, p, acts);
        // The Moon, when the Modified Future Era put ore on it. Aiming is
        // offered as one order per ore per city center and a strike as one
        // per enemy city center: a driver can land on or hit any tile at
        // all, and the arbitrary ones stay legal through `apply`, but a
        // catalog with every owned hexagon in it several times over is not
        // a decision anybody — person, agent or search — can read.
        if self.mass_drivers(pid) > 0 {
            let ores: Vec<Name> = self
                .moon_ores()
                .into_iter()
                .filter(|ore| {
                    self.moon_deposit(ore) >= 1.0 && self.resource_visible_to(pid, ore.as_str())
                })
                .collect();
            if !ores.is_empty() {
                for city in self.cities.values().filter(|city| city.owner == pid) {
                    for ore in &ores {
                        if p.mass_driver_site == Some(city.pos)
                            && p.mass_driver_ore.as_ref() == Some(ore)
                        {
                            continue;
                        }
                        acts.push(Action::AimMassDriver {
                            site: city.pos,
                            ore: *ore,
                        });
                    }
                }
            }
            let armed = p
                .mass_driver_ore
                .is_some_and(|ore| self.strategic_stockpile(pid, ore) >= 1.0);
            if armed && p.mass_driver_shots < self.mass_drivers(pid) {
                for enemy in self.cities.values() {
                    if self.is_at_war(pid, enemy.owner) && p.explored.contains(&enemy.pos) {
                        acts.push(Action::MassDriverStrike { target: enemy.pos });
                    }
                }
            }
        }
        for kind in self.great_person_classes() {
            let kind_str = kind.as_str();
            let Some(_) = self.current_great_person(kind_str) else {
                continue;
            };
            if !self.great_person_class_offered_now(pid, kind_str) {
                continue;
            }
            if self.great_person_pass_price(pid, kind_str).is_some() {
                acts.push(Action::PassGreatPerson {
                    kind: kind_str.to_string(),
                });
            }
            if !self.can_activate_current_great_person(pid, kind_str) {
                continue;
            }
            let points = p.gpp.get(kind_str).copied().unwrap_or(0.0);
            let missing = (self.gp_cost(pid, kind_str) - points).max(0.0);
            if missing <= 0.0 {
                acts.push(Action::RecruitGreatPerson {
                    kind: kind_str.to_string(),
                });
            } else {
                if self
                    .great_person_patronage_price(pid, kind_str, "gold")
                    .is_some_and(|price| p.gold + f64::EPSILON >= price)
                {
                    acts.push(Action::PatronizeGreatPerson {
                        kind: kind_str.to_string(),
                        currency: "gold".to_string(),
                    });
                }
                if self
                    .great_person_patronage_price(pid, kind_str, "faith")
                    .is_some_and(|price| p.faith + f64::EPSILON >= price)
                {
                    acts.push(Action::PatronizeGreatPerson {
                        kind: kind_str.to_string(),
                        currency: "faith".to_string(),
                    });
                }
            }
        }
        if self.game_mode("secret_societies")
            && p.secret_society.is_none()
            && p.civics.contains(&crate::name!("code_of_laws"))
        {
            for society in ["hermetic_order", "owls_of_minerva", "voidsingers"] {
                acts.push(Action::ChooseSecretSociety {
                    society: Name::new(society),
                });
            }
        }
        if !p.is_minor
            && !p.is_barbarian
            && p.pantheon.is_none()
            && p.faith >= self.pantheon_faith_cost()
        {
            for b in self.rules.beliefs.pantheon.keys() {
                if !self
                    .players
                    .iter()
                    .any(|o| o.pantheon.as_deref() == Some(b.as_str()))
                {
                    acts.push(Action::ChoosePantheon { belief: *b });
                }
            }
        }
        if p.prophet_pending
            && p.pantheon.is_some()
            && self.religions_founded() < self.max_religions()
        {
            let taken = |b: &str| {
                self.players
                    .iter()
                    .any(|o| o.religion_beliefs.iter().any(|x| x == b))
            };
            // The Prophet founds where they stand: a choice of cities, or none.
            let sites = self.founding_cities(pid);
            let cities: Vec<Option<u32>> = match sites.len() {
                0 | 1 => vec![None; sites.len()],
                _ => sites.into_iter().map(Some).collect(),
            };
            for fo in self.rules.beliefs.follower.keys().filter(|b| !taken(b)) {
                let beliefs = &self.rules.beliefs;
                for fu in beliefs
                    .founder
                    .keys()
                    .chain(beliefs.enhancer.keys())
                    .chain(beliefs.worship.keys())
                    .filter(|b| !taken(b))
                {
                    let mut offer = |third| {
                        acts.extend(cities.iter().map(|city| Action::FoundReligion {
                            follower: *fo,
                            founder: *fu,
                            city: *city,
                            third,
                        }));
                    };
                    let extra = self.third_founding_beliefs(pid, *fu);
                    if extra.is_empty() {
                        offer(None);
                    } else {
                        for belief in extra {
                            offer(Some(belief));
                        }
                    }
                }
            }
        }
        if p.governor_roster.is_empty()
            && !self.rules.governors.is_empty()
            && p.governors.len() < self.governor_titles(pid)
        {
            for cid in self.player_city_ids(pid) {
                if !p.governors.contains(&cid) {
                    acts.push(Action::AssignGovernor { city: cid });
                }
            }
        }
        if p.governor_titles_spent < self.governor_titles(pid) {
            for governor in self.rules.governors.keys() {
                if !self.may_have_governor(pid, *governor) {
                    continue;
                }
                if !p.governor_roster.contains_key(governor) {
                    let abroad = self.foreign_governor_posts(pid, *governor);
                    for city in self.player_city_ids(pid).into_iter().chain(abroad) {
                        if !p
                            .governor_roster
                            .values()
                            .any(|state| state.city == Some(city))
                        {
                            acts.push(Action::AppointGovernor {
                                governor: Name::new(governor),
                                city,
                            });
                        }
                    }
                } else {
                    for promotion in self.available_governor_promotions(pid, governor) {
                        acts.push(Action::PromoteGovernor {
                            governor: Name::new(governor),
                            promotion: Name::new(&promotion),
                        });
                    }
                }
            }
        }
        for (governor, state) in &p.governor_roster {
            let abroad = self.foreign_governor_posts(pid, *governor);
            for city in self.player_city_ids(pid).into_iter().chain(abroad) {
                if state.city != Some(city)
                    && self.turn >= state.disabled_until
                    && !p
                        .governor_roster
                        .values()
                        .any(|other| other.city == Some(city))
                {
                    acts.push(Action::ReassignGovernor {
                        governor: Name::new(governor),
                        city,
                    });
                }
            }
        }
        let buyer = Buyer::of(self, pid);
        for cid in self.player_city_ids(pid) {
            if let Some(shop) = Shop::of(&buyer, cid) {
                shop.add_empire_purchases(true, acts);
            }
        }
    }

    /// Deals to answer or offer, Dedications, and the World Congress.
    fn push_deal_actions(&self, pid: usize, acts: &mut Vec<Action>) {
        for deal in self
            .pending_deals
            .iter()
            .filter(|deal| deal.to == pid && deal.expires >= self.turn)
        {
            // The acceptance of an offer that has died would be advertised
            // only to be refused. Rejecting it stays available either way.
            if self.deal_still_stands(deal).is_ok() {
                acts.push(Action::AcceptDeal { deal: deal.id });
            }
            acts.push(Action::RejectDeal { deal: deal.id });
        }
        for deal in self.quick_deals(pid) {
            acts.push(Action::Trade {
                player: deal.partner,
                offer: Box::new(deal.offer),
                request: Box::new(deal.request),
            });
        }
        for dedication in self.available_dedications(pid) {
            acts.push(Action::ChooseDedication {
                dedication: Name::new(&dedication),
            });
        }
        acts.extend(self.requests_open_to(pid).into_iter().map(|request| {
            Action::CallSpecialSession {
                request: request.id,
            }
        }));
        if let Some(congress) = self
            .congress
            .as_ref()
            .filter(|session| self.turn < session.closes)
        {
            let max_votes = self.congress_affordable_votes(pid);
            for resolution in &congress.resolutions {
                if resolution.ballots.contains_key(&pid) {
                    continue;
                }
                for choice in &resolution.choices {
                    if !self.congress_choice_open_to(pid, &resolution.id, choice) {
                        continue;
                    }
                    if let Some(proposal) = self.emergency_proposal_for_resolution(&resolution.id) {
                        if !self.emergency_vote_open_to(pid, proposal, choice) {
                            continue;
                        }
                    }
                    acts.push(Action::CongressVote {
                        resolution: Name::new(&resolution.id),
                        choice: choice.clone(),
                        votes: max_votes,
                    });
                }
            }
        }
    }

    /// The diplomatic acts open toward every civilization `pid` has met.
    fn push_diplomacy_actions(&self, pid: usize, p: &Player, acts: &mut Vec<Action>) {
        for o in &self.players {
            // Diplomacy needs a counterpart. Until the two civilizations
            // have met there is no embassy to send a demand to, no peace
            // to sign and nobody to denounce, so none of the acts below
            // exist against an empire this one has never heard of.
            if o.id != pid && o.alive && !o.is_barbarian && self.has_met(pid, o.id) {
                if self.is_at_war(pid, o.id) {
                    // A city-state can be at war only because its
                    // Suzerain is. That derived war must be ended with the
                    // Suzerain, not through an inapplicable bilateral
                    // peace action against the city-state itself.
                    if !p.is_minor
                        && self.at_war.contains(&pair(pid, o.id))
                        && self.peace_is_open(pid, o.id).is_ok()
                    {
                        if o.is_minor {
                            acts.push(Action::MakePeace { player: o.id });
                        } else if !self.peace_offer_waits(pid, o.id) {
                            acts.push(Action::offer_peace(o.id));
                            acts.extend(self.peaces_that_return_a_city(pid, o.id));
                        }
                    }
                } else if !p.is_minor && !o.is_minor {
                    // A peace treaty is binding while it runs: no casus
                    // belli reopens the war before it expires. Emergency
                    // coalition partners are equally bound while they
                    // prosecute their shared objective.
                    let non_aggression = self.peace_treaty_until(pid, o.id).is_some()
                        || self.emergency_coalition_pair(pid, o.id);
                    if !non_aggression
                        && !self.host_blocks_war(pid, o.id)
                        && !self.pact_bars_war(pid, o.id)
                    {
                        if self.surprise_war_allowed(pid, o.id) {
                            acts.push(Action::DeclareWar { player: o.id });
                        }
                        for casus_belli in [
                            "formal_war",
                            "holy_war",
                            "reconquest_war",
                            "protectorate_war",
                            "liberation_war",
                            "colonial_war",
                            "territorial_war",
                            "golden_age_war",
                            "retribution_war",
                            "ideological_war",
                        ] {
                            if !self.casus_belli_available(pid, o.id, casus_belli) {
                                continue;
                            }
                            acts.push(Action::DeclareWarWithCasusBelli {
                                player: o.id,
                                casus_belli: casus_belli.to_string(),
                            });
                        }
                    }
                    if !self.denounced_active(pid, o.id)
                        && !self.denounced_active(o.id, pid)
                        && !self.are_friends(pid, o.id)
                        && self.alliance_with(pid, o.id).is_none()
                    {
                        acts.push(Action::Denounce { player: o.id });
                    }
                    let waits = self.waits_for_an_answer(pid, o.id, true);
                    if !waits
                        && p.gold + f64::EPSILON >= self.diplomatic_mission_gold(DELEGATION_GOLD)
                        && self.diplomatic_mission_open(pid, o.id, "delegation")
                        && self.diplomatic_mission_to(pid, o.id).is_none()
                    {
                        acts.push(Action::SendDelegation { player: o.id });
                    }
                    if !waits
                        && p.gold + f64::EPSILON >= self.diplomatic_mission_gold(EMBASSY_GOLD)
                        && self.diplomatic_mission_open(pid, o.id, "embassy")
                        && !self
                            .diplomatic_mission_to(pid, o.id)
                            .is_some_and(|mission| mission.kind == "embassy")
                    {
                        acts.push(Action::SendEmbassy { player: o.id });
                    }
                    if o.gold > 0.0 && self.demand_available(pid, o.id) {
                        acts.push(Action::DemandGold {
                            player: o.id,
                            gold: o.gold.min(25.0),
                        });
                    }
                    for promise in ["no_settling", "no_conversion", "no_spying", "no_excavating"] {
                        if self.promise_request_available(pid, o.id, promise) {
                            acts.push(Action::RequestPromise {
                                player: o.id,
                                promise: promise.to_string(),
                            });
                        }
                    }
                    let may_befriend = self.friendship_open(pid, o.id);
                    if may_befriend && !self.are_friends(pid, o.id) {
                        acts.push(Action::ProposeDeal {
                            player: o.id,
                            give_gold: 0.0,
                            give_gpt: 0.0,
                            request_gold: 0.0,
                            request_gpt: 0.0,
                            open_borders: false,
                            friendship: true,
                            peace: false,
                            alliance: None,
                        });
                    }
                    // Teammates too: theirs is an alliance without a kind, and
                    // `DiplomaticStateActions` offers them each of these as
                    // `TeamOnly`.
                    if self.can_ally(pid, o.id)
                        && self.alliance_with(pid, o.id).is_none()
                        && self.pacts_open(pid, o.id)
                        && (may_befriend || self.same_team(pid, o.id))
                    {
                        for kind in ["research", "cultural", "economic", "military", "religious"] {
                            // "You already have an Alliance of this type with
                            // another civilization", or they have.
                            if self.alliance_kind_taken(pid, pid, kind)
                                || self.alliance_kind_taken(pid, o.id, kind)
                            {
                                continue;
                            }
                            acts.push(Action::ProposeDeal {
                                player: o.id,
                                give_gold: 0.0,
                                give_gpt: 0.0,
                                request_gold: 0.0,
                                request_gpt: 0.0,
                                open_borders: self.tree_effect(pid, "open_borders") > 0.0,
                                friendship: !self.same_team(pid, o.id),
                                peace: false,
                                alliance: Some(kind.to_string()),
                            });
                        }
                    }
                    for target in self.players.iter().filter(|target| {
                        target.id != pid && target.id != o.id && target.alive && target.is_major()
                    }) {
                        if self.joint_war_available(pid, o.id, target.id) {
                            acts.push(Action::ProposeJointWar {
                                player: o.id,
                                target: target.id,
                            });
                        }
                    }
                } else if !p.is_minor
                    && !self.host_blocks_war(pid, o.id)
                    && !self.pact_bars_war(pid, o.id)
                    && self.peace_treaty_until(pid, o.id).is_none()
                    && self.surprise_war_allowed(pid, o.id)
                {
                    acts.push(Action::DeclareWar { player: o.id });
                }
            }
        }
    }

    /// Whether the engine will accept `Attack { unit: uid, target }` right
    /// now — `legal_actions_within`'s own melee predicates plus the hostile
    /// target check, exactly as `do_attack` applies them. See
    /// `ranged_order_is_legal` for why a picker asks before proposing; the
    /// same census counted 17 authoritative melee refusals ("unit cannot
    /// attack into that domain", "not enough movement to attack", "no combat
    /// target"), all from the same candidate loop.
    pub(crate) fn melee_order_is_legal(&self, pid: usize, uid: u32, target: Pos) -> bool {
        let Some(unit) = self.units.get(&uid) else {
            return false;
        };
        self.rules.units[unit.kind].is_melee_capable()
            && (!self.is_embarked(unit)
                || self
                    .map
                    .get(target)
                    .is_some_and(|tile| !self.rules.is_water(tile)))
            && unit.moves_left > 0.0
            && unit.attacks_left > 0
            && self.wdist(unit.pos, target) == 1
            && self.enemy_combat_target_at(pid, target)
            && self.unit_can_melee_target_domain(uid, target)
            && self.melee_target_territory_open(unit, target)
            && self.can_pay_melee_entry(uid, target)
            && !self.strike_blocked(uid, target)
    }

    pub(crate) fn rock_concert_tourism(&self, pid: usize, uid: u32) -> Option<f64> {
        let unit = self.units.get(&uid)?;
        if unit.owner != pid
            || unit.kind != "rock_band"
            || unit.promotions.is_empty()
            || unit.moves_left <= 0.0
        {
            return None;
        }
        self.rock_concert_venue_details(pid, Some(unit), unit.pos)
            .map(|(tourism, _, _)| tourism)
    }

    /// Authoritative Gold/Faith quote for a unit purchase. Action enumeration
    /// and execution share this path, so an AI can see an action made
    /// affordable by Holy Order, Monumentality, a Product, or a generic
    /// per-unit modifier instead of learning about the discount only after it
    /// tries to apply the action.
    pub fn unit_purchase_cost(
        &self,
        pid: usize,
        cid: u32,
        unit: &str,
        currency: &str,
    ) -> Option<f64> {
        self.unit_purchase_cost_for_formation(pid, cid, unit, 0, currency)
    }

    /// League planners and [`Game::lump_quote_viewer`] prefer a single
    /// payment above the reserve. Otherwise quote the affordable mix.
    pub(in crate::game) fn viewer_quoted_payment(
        &self,
        viewer: usize,
        payer: usize,
        price: f64,
    ) -> Option<DealItems> {
        if self.duel_bars_gold() {
            return None;
        }
        if (self.league_trade_limits(viewer) || self.lump_quote_viewer == Some(viewer))
            && price.is_finite()
            && price > 0.0
        {
            let lump = price.ceil();
            let reserve = (self.players[payer].gold * 0.30).min(40.0);
            if self.players[payer].gold - reserve >= lump {
                return Some(DealItems {
                    gold: lump,
                    ..DealItems::default()
                });
            }
        }
        self.quoted_payment(payer, price)
    }

    /// Gold of its treasury `payer` puts into one deal: it keeps a little back.
    pub(in crate::game) fn gold_to_spend(&self, payer: usize) -> f64 {
        let gold = self.players[payer].gold;
        (gold - (gold * 0.30).min(40.0)).max(0.0)
    }

    pub(in crate::game) fn quoted_payment(&self, payer: usize, price: f64) -> Option<DealItems> {
        if !price.is_finite() || price <= 0.0 {
            return None;
        }
        let lump = self.gold_to_spend(payer).min(price).floor();
        let remaining = (price - lump).max(0.0);
        let gpt = ((remaining / 25.0) * 10.0).ceil() / 10.0;
        if gpt > self.available_deal_gpt(payer) + 1e-9 {
            return None;
        }
        Some(DealItems {
            gold: lump,
            gold_per_turn: gpt,
            ..DealItems::default()
        })
    }

    pub(in crate::game) fn quote_asset_trade(
        &self,
        market: &crate::game::fair_trade::Market,
        partner: usize,
        category: &str,
        item: &str,
        direction: &str,
        asset: DealItems,
    ) -> Option<QuickDeal> {
        let viewer = market.viewer;
        let price = |minimum: f64, maximum: f64, seller, buyer| {
            let gain = maximum - minimum;
            let fair = minimum + gain * self.sellers_share(market, seller, buyer, &asset);
            self.price_within_means(buyer, fair, minimum + LEAST_SHARE * gain)
        };
        let (offer, request) = if direction == "sell" {
            let minimum = self.give_items_cost(viewer, partner, &asset);
            let maximum = self.receive_items_value(partner, viewer, &asset);
            if maximum <= minimum + 1.0 {
                return None;
            }
            let price = price(minimum, maximum, viewer, partner);
            let payment = self.viewer_quoted_payment(viewer, partner, price)?;
            (asset, payment)
        } else {
            let minimum = self.give_items_cost(partner, viewer, &asset);
            let maximum = self.receive_items_value(viewer, partner, &asset);
            if maximum <= minimum + 1.0 {
                return None;
            }
            let price = price(minimum, maximum, partner, viewer);
            let payment = self.viewer_quoted_payment(viewer, viewer, price)?;
            (payment, asset)
        };
        let (my_value, partner_value) = self
            .validate_trade(viewer, partner, &offer, &request)
            .ok()?;
        Some(QuickDeal {
            partner,
            category: category.to_string(),
            item: item.to_string(),
            direction: direction.to_string(),
            offer,
            request,
            my_value,
            partner_value,
        })
    }

    /// Gather every AI's acceptable resource, Great Work, Favor, and Open
    /// Borders quote and sort it by benefit to the requesting player,
    /// matching Quick Deals' compare-all-counterparties workflow.
    pub fn quick_deals(&self, viewer: usize) -> Vec<QuickDeal> {
        self.gather_quick_deals(viewer, true)
    }

    pub(in crate::game) fn gather_quick_deals(
        &self,
        viewer: usize,
        check_ffa_response: bool,
    ) -> Vec<QuickDeal> {
        if viewer >= self.players.len() || !self.players[viewer].alive {
            return Vec::new();
        }
        if let Some(quotes) = self.standing_deal_quotes(viewer) {
            return quotes;
        }
        let partners: Vec<usize> = self
            .players
            .iter()
            .filter(|player| {
                player.id != viewer
                    && player.alive
                    && player.is_major()
                    // There is nobody to negotiate with until the two
                    // civilizations have found each other.
                    && self.has_met(viewer, player.id)
                    && !self.is_at_war(viewer, player.id)
            })
            .map(|player| player.id)
            .collect();
        if partners.is_empty() {
            return Vec::new();
        }
        let _memo = self.query_memo();
        if self.duel_bars_gold() {
            let deals = match self.duel_trades {
                Some(DuelTrades::CplFfa) => {
                    let swaps = self.ffa_luxury_swaps(viewer, &partners, check_ffa_response);
                    if !check_ffa_response {
                        // Even a seeded refusal belongs to the response.
                        return Self::sorted_quick_deals(swaps);
                    }
                    swaps
                }
                _ => Vec::new(),
            };
            return self.rank_quick_deals(viewer, deals);
        }
        let resources: Vec<(Name, &crate::rules::ResourceSpec)> = self
            .rules
            .resources
            .iter()
            .filter(|(name, spec)| {
                matches!(spec.class.as_str(), "luxury" | "strategic")
                    && self.resource_visible_to(viewer, **name)
            })
            .map(|(name, spec)| (*name, spec))
            .collect();
        // How much of each resource the asking player holds does not depend on
        // who they are asking, and counting it from a single holdings census
        // walks each city once for the whole round of offers rather than once
        // per resource per counterparty.
        let viewer_holdings = self.holdings(viewer);
        let market = self.market(viewer, resources.iter().map(|&(resource, _)| resource));
        let viewer_holds: Vec<i32> = (resources.iter())
            .map(|&(resource, _)| viewer_holdings.available(resource))
            .collect();
        const GREAT_WORK_KINDS: [&str; 6] = [
            "writing",
            "art",
            "religious_art",
            "artifact",
            "music",
            "relic",
        ];
        let count_housed = |pid: usize| -> [usize; 6] {
            let housed = self.housed_great_works(pid);
            let mut counts = [0usize; 6];
            for works in housed.values() {
                for (slot, kind) in GREAT_WORK_KINDS.iter().enumerate() {
                    if let Some(&n) = works.get(*kind) {
                        counts[slot] += n;
                    }
                }
            }
            counts
        };
        let viewer_works = count_housed(viewer);
        let viewer_open_borders = self.tree_effect(viewer, "open_borders") > 0.0;
        let viewer_favor_sell = self.players[viewer].diplomatic_favor >= 20.0;
        let mut deals = Vec::new();
        for partner in partners {
            let partner_holdings = self.holdings(partner);
            for (&(resource, spec), &held) in resources.iter().zip(&viewer_holds) {
                if !self.resource_visible_to(partner, resource) {
                    continue;
                }
                let class = spec.class.as_str();
                let quantity = if class == "strategic" { 10 } else { 1 };
                // Its need decides who buys a strategic resource, not whether it
                // has any (`Game::strategic_shortage`).
                let by_need = class == "strategic" && self.settles_fair_prices();
                let can_sell = held > quantity;
                let can_buy = held == 0 || by_need;
                if !can_sell && !can_buy {
                    continue;
                }
                let partner_holds = partner_holdings.available(resource);
                if can_sell && (partner_holds == 0 || by_need) {
                    let mut asset = DealItems::default();
                    asset.resources.insert(resource.to_string(), quantity);
                    if let Some(deal) = self.quote_asset_trade(
                        &market,
                        partner,
                        class,
                        resource.as_str(),
                        "sell",
                        asset,
                    ) {
                        deals.push(deal);
                    }
                }
                if can_buy && partner_holds > quantity {
                    let mut asset = DealItems::default();
                    asset.resources.insert(resource.to_string(), quantity);
                    if let Some(deal) = self.quote_asset_trade(
                        &market,
                        partner,
                        class,
                        resource.as_str(),
                        "buy",
                        asset,
                    ) {
                        deals.push(deal);
                    }
                }
            }

            let partner_works = count_housed(partner);
            for (slot, &kind) in GREAT_WORK_KINDS.iter().enumerate() {
                // Keep a civilization's last work of each kind out of the
                // automatic market. A singleton remains manually tradable
                // when the buyer's modifiers justify the seller's scarcity
                // premium, but Quick Deals exposes only genuine duplicates.
                if viewer_works[slot] > 1 {
                    let mut asset = DealItems::default();
                    asset.great_works.insert(kind.to_string(), 1);
                    if let Some(deal) =
                        self.quote_asset_trade(&market, partner, "great_work", kind, "sell", asset)
                    {
                        deals.push(deal);
                    }
                }
                if partner_works[slot] > 1 {
                    let mut asset = DealItems::default();
                    asset.great_works.insert(kind.to_string(), 1);
                    if let Some(deal) =
                        self.quote_asset_trade(&market, partner, "great_work", kind, "buy", asset)
                    {
                        deals.push(deal);
                    }
                }
            }

            if !self.spies.is_empty() {
                for spy in self.spies.values() {
                    let (direction, category) =
                        if spy.owner == viewer && spy.captured_by == Some(partner) {
                            ("buy", "recover_spy")
                        } else if spy.owner == partner && spy.captured_by == Some(viewer) {
                            ("sell", "release_spy")
                        } else {
                            continue;
                        };
                    let mut asset = DealItems::default();
                    asset.captured_spies.push(spy.id);
                    if let Some(deal) = self.quote_asset_trade(
                        &market,
                        partner,
                        category,
                        &spy.id.to_string(),
                        direction,
                        asset,
                    ) {
                        deals.push(deal);
                    }
                }
            }

            if viewer_favor_sell {
                let favor = DealItems {
                    diplomatic_favor: 10.0,
                    ..DealItems::default()
                };
                if let Some(deal) = self.quote_asset_trade(
                    &market,
                    partner,
                    "favor",
                    "diplomatic_favor",
                    "sell",
                    favor,
                ) {
                    deals.push(deal);
                }
            }
            if self.players[partner].diplomatic_favor >= 20.0 {
                let favor = DealItems {
                    diplomatic_favor: 10.0,
                    ..DealItems::default()
                };
                if let Some(deal) = self.quote_asset_trade(
                    &market,
                    partner,
                    "favor",
                    "diplomatic_favor",
                    "buy",
                    favor,
                ) {
                    deals.push(deal);
                }
            }

            if viewer_open_borders && self.tree_effect(partner, "open_borders") > 0.0 {
                if !self.has_open_borders(partner, viewer) {
                    let borders = DealItems {
                        open_borders: true,
                        ..DealItems::default()
                    };
                    if let Some(deal) = self.quote_asset_trade(
                        &market,
                        partner,
                        "agreement",
                        "open_borders",
                        "sell",
                        borders,
                    ) {
                        deals.push(deal);
                    }
                }
                if !self.has_open_borders(viewer, partner) {
                    let borders = DealItems {
                        open_borders: true,
                        ..DealItems::default()
                    };
                    if let Some(deal) = self.quote_asset_trade(
                        &market,
                        partner,
                        "agreement",
                        "open_borders",
                        "buy",
                        borders,
                    ) {
                        deals.push(deal);
                    }
                }
            }
        }
        self.rank_quick_deals(viewer, deals)
    }

    fn rank_quick_deals(&self, viewer: usize, mut deals: Vec<QuickDeal>) -> Vec<QuickDeal> {
        // `GameOptions::ai_luxury_sale_pct`: every quote stands unless set.
        if self.ai_luxury_sale_pct.is_some() {
            deals.retain(|deal| self.luxury_sale_stands(viewer, deal));
        }
        Self::sorted_quick_deals(deals)
    }

    fn sorted_quick_deals(mut deals: Vec<QuickDeal>) -> Vec<QuickDeal> {
        deals.sort_by_shared(|left, right| {
            right
                .my_value
                .partial_cmp(&left.my_value)
                .unwrap()
                .then_with(|| {
                    right
                        .partner_value
                        .partial_cmp(&left.partner_value)
                        .unwrap()
                })
                .then_with(|| left.partner.cmp(&right.partner))
                .then_with(|| left.item.cmp(&right.item))
        });
        deals
    }
}
