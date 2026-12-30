//! PRIVATE, never pushed: `CIVVIS_EXP_STRIKE=1`. Spreaders gather beside one city of a rival that
//! has a religion of its own and spend their charges in the one turn that flips it.
use super::religion_seat_counts_the_pressure::FlipRows;
use super::*;

type Plan = Vec<(u32, Vec<u32>)>;
thread_local! {
    static PLAN: RefCell<((u64, u32, usize), Plan)> = const { RefCell::new(((0, 0, usize::MAX), Vec::new())) };
}

/// Tiles a group can stand on: the city's six neighbours and its own.
const GROUP_MOST: u32 = 7;

fn setting(name: &str) -> u32 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(0)
}

impl AdvancedAi {
    /// A rival's Inquisitor in our sight within three tiles of `at`.
    fn exp_inquisitor_near(g: &Game, pid: usize, owner: usize, at: Pos) -> bool {
        g.units.values().any(|u| u.owner == owner && owner != pid && u.kind == "inquisitor" && g.wdist(u.pos, at) <= 3)
    }

    /// `CIVVIS_EXP_SHUN=1`: what a city beside an Inquisitor costs a spreader more.
    pub(super) fn exp_shun(&self, g: &Game, pid: usize, city: &crate::game::City) -> i32 {
        static ON: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
        if *ON.get_or_init(|| setting("CIVVIS_EXP_SHUN")) == 0
            || !self.plays_planning_rules()
            || self.active_victory_target(g) != Some(VictoryTarget::Religion)
            || city.owner == pid
            || !Self::exp_inquisitor_near(g, pid, city.owner, city.pos)
        {
            return 0;
        }
        4 * super::religion_seat_counts_the_pressure::CHARGE_COST
    }

    fn exp_strike_plan(&self, g: &Game, pid: usize, faith: &str) -> Plan {
        let mut corps: Vec<u32> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                let u = &g.units[uid];
                matches!(u.kind.as_str(), "missionary" | "apostle")
                    && u.charges > 0
                    && u.hp >= 60
                    && u.religion.as_deref() == Some(faith)
            })
            .collect();
        let narrow = setting("CIVVIS_EXP_STRIKE") == 2;
        let open_rival = |q: usize| {
            q != pid
                && g.players[q].alive
                && g.players[q].is_major()
                && g.players[q].religion.is_none()
                && g.has_met(pid, q)
                && !g.is_at_war(pid, q)
                && !Self::religion_campaign_has_converted_civ(g, q, faith)
                && g.cities.values().any(|c| c.owner == q)
        };
        if narrow && (0..g.players.len()).any(open_rival) {
            return Plan::new();
        }
        let mut cities: Vec<(i32, u32, u32)> = g
            .cities
            .values()
            .filter(|c| {
                c.owner != pid
                    && g.players[c.owner].alive
                    && g.players[c.owner].is_major()
                    && g.players[c.owner].religion.is_some()
                    && !Self::religion_campaign_has_converted_civ(g, c.owner, faith)
                    && self.religion_target_war_allowed(g, pid, c.owner, faith)
                    && !g.is_at_war(pid, c.owner)
                    && g.city_religion(c) != Some(faith)
                    && !(narrow && Self::exp_inquisitor_near(g, pid, c.owner, c.pos))
            })
            .filter_map(|c| {
                let need = FlipRows::read(g, c, faith)?.charges(220.0, 0.25);
                if need > GROUP_MOST {
                    return None;
                }
                let mut far: Vec<i32> = corps.iter().map(|u| g.wdist(g.units[u].pos, c.pos)).collect();
                far.sort_unstable();
                let walk: i32 = far.iter().take(need as usize).sum::<i32>() / need.max(1) as i32;
                let there = far.iter().filter(|d| **d <= 2).count() as i32;
                Some((need as i32 * 3 + walk - there * 4, c.id, need))
            })
            .collect();
        cities.sort_unstable();
        let mut plan = Plan::new();
        for (_, cid, need) in cities {
            if need < 2 || corps.len() < need as usize {
                continue;
            }
            let at = g.cities[&cid].pos;
            corps.sort_by_key(|u| (g.wdist(g.units[u].pos, at), *u));
            let want = (need + 1).min(GROUP_MOST) as usize;
            let group: Vec<u32> = corps
                .iter()
                .copied()
                .filter(|u| {
                    let d = g.wdist(g.units[u].pos, at);
                    d <= 1 || (d <= 30 && g.route_step(*u, at, 1).is_some())
                })
                .take(want)
                .collect();
            if group.len() < need as usize {
                continue;
            }
            corps.retain(|u| !group.contains(u));
            plan.push((cid, group));
        }
        plan
    }

    /// `CIVVIS_EXP_HUNT=1`: the Apostles nearest a rival's Inquisitor in sight go and fight it.
    pub(super) fn exp_hunt_step(&self, g: &mut Game, pid: usize, uid: u32, offensive: bool) -> Option<bool> {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if !*ON.get_or_init(|| setting("CIVVIS_EXP_HUNT") == 1)
            || !offensive
            || !self.plays_planning_rules()
            || self.active_victory_target(g) != Some(VictoryTarget::Religion)
            || g.units[&uid].kind != "apostle"
            || g.units[&uid].hp < 60
            || g.units[&uid].moves_left <= 0.0
            || g.players[pid].counters.get("inquisition").copied().unwrap_or(0) == 0
            || g.religion_belief_count(pid) < 4
        {
            return None;
        }
        let faith = g.players[pid].religion.clone()?.to_string();
        let from = g.units[&uid].pos;
        let mine: Vec<(Pos, u32)> = g.units.values()
            .filter(|u| u.owner == pid && u.kind == "apostle" && u.hp >= 60)
            .map(|u| (u.pos, u.id)).collect();
        let mut prey: Vec<(i32, u32, Pos)> = g.units.values()
            .filter(|u| {
                u.kind == "inquisitor" && u.owner != pid && !g.is_at_war(pid, u.owner)
                    && u.religion.as_deref().is_some_and(|r| r != faith)
                    && !Self::religion_campaign_has_converted_civ(g, u.owner, &faith)
                    && g.city_at(u.pos).is_none()
                    && g.wdist(from, u.pos) <= 6
            })
            .map(|u| (g.wdist(from, u.pos), u.id, u.pos)).collect();
        prey.sort_unstable();
        for (d, _, at) in prey {
            if mine.iter().filter(|(p, id)| (g.wdist(*p, at), *id) < (d, uid)).count() >= 3 {
                continue;
            }
            if d > 1 {
                if self.religious_step_toward_range(g, pid, uid, at, 1) {
                    return Some(true);
                }
                continue;
            }
            let fair = g.theological_exchange_preview(uid, at)
                .is_some_and(|(dealt, received, hp)| (dealt >= f64::from(hp) || dealt >= 0.7 * received) && f64::from(g.units[&uid].hp) > received);
            if fair && g.theological_target_open(uid, at) && g.apply(pid, &Action::TheologicalAttack { unit: uid, target: at }).is_ok() {
                return Some(true);
            }
        }
        None
    }

    /// `None`: not a striker. `Some(acted)`: it marched, struck, or waits beside the city.
    pub(super) fn exp_strike_step(&self, g: &mut Game, pid: usize, uid: u32, offensive: bool) -> Option<bool> {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if !*ON.get_or_init(|| std::env::var_os("CIVVIS_EXP_STRIKE").is_some())
            || !offensive
            || !self.plays_planning_rules()
            || self.active_victory_target(g) != Some(VictoryTarget::Religion)
        {
            return None;
        }
        let faith = g.players[pid].religion.clone()?.to_string();
        let unit = &g.units[&uid];
        if unit.kind == "apostle"
            && (g.players[pid].counters.get("inquisition").copied().unwrap_or(0) == 0
                || g.religion_belief_count(pid) < 4)
        {
            return None;
        }
        let key = (g.seed, g.turn, pid);
        if PLAN.with(|p| p.borrow().0 != key) {
            let plan = self.exp_strike_plan(g, pid, &faith);
            PLAN.with(|p| *p.borrow_mut() = (key, plan));
        }
        let (cid, group) = PLAN.with(|p| p.borrow().1.iter().find(|(_, group)| group.contains(&uid)).cloned())?;
        let city = g.cities.get(&cid)?;
        if g.city_religion(city) == Some(faith.as_str()) || g.is_at_war(pid, city.owner) {
            return None;
        }
        let at = city.pos;
        if g.wdist(g.units[&uid].pos, at) > 1 {
            return self.religious_step_toward_range(g, pid, uid, at, 1).then_some(true);
        }
        let mut rows = FlipRows::read(g, city, &faith)?;
        let mut ready = 0;
        for other in &group {
            let Some(u) = g.units.get(other) else { continue };
            if u.charges > 0 && u.moves_left > 0.0 && g.wdist(u.pos, at) <= 1 {
                rows.add_spread(Self::spreader_strength(g, *other));
                ready += 1;
            }
        }
        if rows.holds() {
            think!(self.journal(), Faith, Decision,
                "Strike: {} spreaders on {}", ready, g.cities[&cid].name; "exp-strike: together they flip it this turn");
            return Some(g.apply(pid, &Action::Spread { unit: uid }).is_ok());
        }
        // Everybody who is coming is here and it is not enough: spend it the ordinary way.
        if group.iter().all(|o| g.units.get(o).is_none_or(|u| g.wdist(u.pos, at) <= 1 && u.moves_left > 0.0)) {
            return None;
        }
        think!(self.journal(), Faith, Decision,
            "Spreader {} waits beside {}", uid, g.cities[&cid].name; "exp-strike: {} of {} here", ready, group.len());
        Some(false)
    }
}
