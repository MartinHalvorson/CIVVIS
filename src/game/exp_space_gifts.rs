//! EXPERIMENT, never merged: what each stage of the race to space is worth.
//! `gene_screen --exp NAME,...` writes a counter on every measured seat, and the
//! gift of that name is given here. The rivals get nothing.
//!
//! - `exp_pad`: the first Spaceport stands on the turn Rocketry is known, in the city
//!   with the most Production that has room for one.
//! - `exp_bank`: nothing is given. That city leaves its turns without a build while the
//!   last technologies before Rocketry are learned, and the Spaceport gets them all: a
//!   city without a build keeps its Production for the next one (docs/FIDELITY.md,
//!   "What a finished build leaves over").
//! - `exp_space`: Spaceports and space projects are built half as fast again.
//! - `exp_late`: half as much Science again once Rocketry is known.
//! - `exp_early`: half as much Science again from turn 40 until Rocketry is known.
//! - `exp_amenities`: three Amenities more in every city from turn 40
//!   (`exp_amenities_1`, `exp_amenities_2`: one, two).
//! - `exp_housing`: three Housing more in every city from turn 30.
//! - `exp_colosseum`: nothing is given. The seat goes for the Colosseum early, as
//!   `ai/advanced/league_colosseum.rs` has it do at a league table of ten.
//! - `exp_colosseum_free`: the Colosseum on turn 60.
//! - `exp_peace`: nobody may declare war on the seat before turn 100.
//! - `exp_siege_half`: before turn 100 a siege gun's blow takes half as much from the
//!   seat's cities and their walls.
//! - `exp_shooters`: on turn 40 one Archer (a Crossbowman once Machinery is known) in
//!   every city, with its upkeep.
use super::*;

const BANKED: &str = "exp_banked";
const BANK_CITY: &str = "exp_bank_city";

impl Game {
    fn exp_has(&self, pid: usize, name: &str) -> bool {
        self.players[pid].counters.contains_key(name)
    }

    fn exp_count(&self, pid: usize, name: &str) -> i64 {
        self.players[pid].counters.get(name).copied().unwrap_or(0)
    }

    pub(super) fn exp_gift_amenities(&self, pid: usize) -> i64 {
        let given = [
            (1, "exp_amenities_1"),
            (2, "exp_amenities_2"),
            (3, "exp_amenities"),
        ];
        let held = |(_, name): &&(i64, &str)| self.turn >= 40 && self.exp_has(pid, name);
        given.iter().filter(held).map(|(more, _)| more).sum()
    }

    pub(super) fn exp_gift_housing(&self, pid: usize) -> f64 {
        3.0 * f64::from(u8::from(
            self.turn >= 30 && self.exp_has(pid, "exp_housing"),
        ))
    }

    pub(super) fn exp_space_speed(&self, pid: usize, item: Option<&Item>) -> f64 {
        let space = match item {
            Some(Item::District { district, .. }) => {
                self.district_family(*district) == crate::name!("spaceport")
            }
            Some(Item::Project { project }) => {
                let name = project.as_str();
                name.starts_with("launch_")
                    || name.ends_with("laser_station")
                    || name == "exoplanet_expedition"
            }
            _ => false,
        };
        if space && self.exp_has(pid, "exp_space") {
            1.5
        } else {
            1.0
        }
    }

    pub(super) fn exp_gift_science(&self, pid: usize, made: f64) -> f64 {
        let rocketry = (self.players[pid].techs).contains(&crate::name!("rocketry"));
        let given = (rocketry && self.exp_has(pid, "exp_late"))
            || (!rocketry && self.turn >= 40 && self.exp_has(pid, "exp_early"));
        made * 0.5 * f64::from(u8::from(given))
    }

    /// The city with the most Production that has room for a Spaceport, and where.
    fn exp_pad_site(&self, pid: usize) -> Option<(u32, Pos)> {
        let pad = crate::name!("spaceport");
        let mut best: Option<(f64, u32, Pos)> = None;
        for cid in self.player_city_ids(pid) {
            let Some(&pos) = self.district_sites(cid, pad).first() else {
                continue;
            };
            let production = self.city_yields(cid).production;
            if best.is_none_or(|(most, ..)| production > most) {
                best = Some((production, cid, pos));
            }
        }
        best.map(|(_, cid, pos)| (cid, pos))
    }

    fn exp_has_pad(&self, pid: usize) -> bool {
        let pad = crate::name!("spaceport");
        self.player_city_ids(pid).into_iter().any(|cid| {
            let mut built = self.cities[&cid].districts.keys();
            built.any(|district| self.district_family(*district) == pad)
        })
    }

    pub(super) fn exp_left_in_peace(&self, pid: usize) -> bool {
        self.turn < 100 && self.exp_has(pid, "exp_peace")
    }

    /// Only a siege gun's blow lands on walls in full (`wall_mult` 1).
    pub(super) fn exp_siege_blow(&self, cid: u32, blow: (i32, i32), wall_mult: f64) -> (i32, i32) {
        let owner = self.cities[&cid].owner;
        if self.turn < 100 && wall_mult >= 1.0 && self.exp_has(owner, "exp_siege_half") {
            (blow.0 / 2, blow.1 / 2)
        } else {
            blow
        }
    }

    fn exp_give_shooters(&mut self, pid: usize) {
        if self.planning_role != PlanningRole::Off
            || self.turn != 40
            || !self.exp_has(pid, "exp_shooters")
        {
            return;
        }
        let late = (self.players[pid].techs).contains(&crate::name!("machinery"));
        let kind = if late { "crossbowman" } else { "archer" };
        for cid in self.player_city_ids(pid) {
            let at = self.cities[&cid].pos;
            if self.place_new_unit(kind, pid, at).is_some() {
                let given = self.exp_count(pid, "exp_shooters_given") + 1;
                (self.players[pid].counters).insert("exp_shooters_given".to_string(), given);
            }
        }
    }

    pub(super) fn exp_give_gifts(&mut self, pid: usize) {
        self.exp_give_shooters(pid);
        self.exp_open_the_bank(pid);
        self.exp_give_colosseum(pid);
        if self.planning_role != PlanningRole::Off
            || !self.exp_has(pid, "exp_pad")
            || self.exp_has(pid, "exp_pad_given")
            || !(self.players[pid].techs).contains(&crate::name!("rocketry"))
        {
            return;
        }
        let Some((cid, pos)) = self.exp_pad_site(pid) else {
            return;
        };
        if self.complete_district(pid, cid, crate::name!("spaceport"), pos) {
            let turn = i64::from(self.turn);
            (self.players[pid].counters).insert("exp_pad_given".to_string(), turn);
        }
    }

    /// The whole Colosseum on turn 60, in the city with the most of the seat's cities
    /// within its six tiles. It stands on no tile, so the others can still build theirs.
    fn exp_give_colosseum(&mut self, pid: usize) {
        if self.planning_role != PlanningRole::Off
            || self.turn != 60
            || !self.exp_has(pid, "exp_colosseum_free")
        {
            return;
        }
        let wonder = crate::name!("colosseum");
        let cities = self.player_city_ids(pid);
        if (cities.iter()).any(|id| self.cities[id].wonders.contains_key(&wonder)) {
            return;
        }
        let near = |id: &u32| {
            let at = self.cities[id].pos;
            let reached = cities
                .iter()
                .filter(|other| self.wdist(self.cities[other].pos, at) <= 6);
            (reached.count(), std::cmp::Reverse(*id))
        };
        let Some(city) = cities.iter().copied().max_by_key(near) else {
            return;
        };
        let pos = self.cities[&city].pos;
        let spec = self.rules.wonders[wonder].clone();
        (self.cities.get_mut(&city).unwrap().wonders).insert(wonder, pos);
        self.apply_wonder_completion_effects(pid, city, &wonder, pos, &spec);
    }

    /// Once Rocketry is known the city that kept its turns begins the Spaceport itself:
    /// the seat would choose its city anew, and a city's Production is its own.
    fn exp_open_the_bank(&mut self, pid: usize) {
        let rocketry = (self.players[pid].techs).contains(&crate::name!("rocketry"));
        if self.planning_role != PlanningRole::Off
            || !rocketry
            || self.exp_count(pid, BANKED) <= 0
            || self.exp_has_pad(pid)
        {
            return;
        }
        let cid = self.exp_count(pid, BANK_CITY) as u32;
        if self.cities.get(&cid).is_none_or(|city| city.owner != pid) {
            return;
        }
        let pad = crate::name!("spaceport");
        let begun = matches!(self.cities[&cid].queue.first(),
            Some(Item::District { district, .. }) if self.district_family(*district) == pad);
        if let (false, Some(&pos)) = (begun, self.district_sites(cid, pad).first()) {
            let _ = self.do_produce(pid, cid, &Item::District { district: pad, pos });
        }
    }

    /// The Science still to make before Rocketry, without the boosts to come, and how
    /// many technologies that is.
    fn exp_way_to_rocketry(&self, pid: usize) -> (f64, usize) {
        let player = &self.players[pid];
        let mut open = vec![crate::name!("rocketry")];
        let mut way: BTreeSet<Name> = BTreeSet::new();
        while let Some(tech) = open.pop() {
            if !player.techs.contains(&tech) && way.insert(tech) {
                open.extend(self.rules.techs[tech].requires.iter().copied());
            }
        }
        let price: f64 = way.iter().map(|tech| self.tech_cost(*tech)).sum();
        let begun = (player.research.as_deref()).is_some_and(|tech| way.contains(&Name::new(tech)));
        let paid = if begun { player.research_progress } else { 0.0 };
        ((price - paid).max(0.0), way.len())
    }

    /// What `cid` puts into its build this turn of the `made` it makes: nothing while it
    /// keeps its turns for the Spaceport, and all it kept once that is its build.
    pub(super) fn exp_bank(&mut self, pid: usize, cid: u32, made: f64) -> f64 {
        if self.planning_role != PlanningRole::Off || !self.exp_has(pid, "exp_bank") {
            return made;
        }
        let banked = self.exp_count(pid, BANKED) as f64;
        let bank_city = self.exp_count(pid, BANK_CITY) as u32;
        let pad = crate::name!("spaceport");
        if (self.players[pid].techs).contains(&crate::name!("rocketry")) {
            if banked <= 0.0 || bank_city != cid {
                return made;
            }
            let on_pad = matches!(self.cities[&cid].queue.first(),
                Some(Item::District { district, .. }) if self.district_family(*district) == pad);
            let learned = self.exp_count(pid, "exp_bank_known");
            let turn = i64::from(self.turn);
            let counters = &mut self.players[pid].counters;
            if learned == 0 {
                counters.insert("exp_bank_known".to_string(), turn);
            }
            // A turn or two to place it, then whatever it builds gets them.
            if !on_pad && (learned == 0 || turn < learned + 3) {
                return made;
            }
            counters.insert(BANKED.to_string(), 0);
            let name = if on_pad {
                "exp_bank_in_pad"
            } else {
                "exp_bank_astray"
            };
            counters.insert(name.to_string(), banked as i64);
            return made + banked;
        }
        if self.exp_has_pad(pid) || made <= 0.0 {
            return made;
        }
        let (science, techs) = self.exp_way_to_rocketry(pid);
        if techs > 4 {
            return made;
        }
        let best = if bank_city != 0 && self.cities.get(&bank_city).is_some_and(|c| c.owner == pid)
        {
            Some(bank_city)
        } else {
            self.exp_pad_site(pid).map(|(city, _)| city)
        };
        let Some(pos) = self.district_sites(cid, pad).first().copied() else {
            return made;
        };
        if best != Some(cid) {
            return made;
        }
        let price = self.item_cost_for_city(pid, cid, &Item::District { district: pad, pos });
        let short = price - banked;
        let income: f64 = (self.player_city_ids(pid).into_iter())
            .map(|city| self.city_yields(city).science)
            .sum();
        let turns_to_rocketry = (science / income.max(1.0)).ceil();
        if short <= made || (short / made).ceil() < turns_to_rocketry {
            return made;
        }
        let counters = &mut self.players[pid].counters;
        counters.insert(BANK_CITY.to_string(), i64::from(cid));
        counters.insert(BANKED.to_string(), (banked + made) as i64);
        *counters.entry("exp_bank_turns".to_string()).or_insert(0) += 1;
        0.0
    }
}
