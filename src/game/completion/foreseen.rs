//! What a city finishes as its owner's next turn opens, for a seat that plans that turn
//! before it does.

use super::*;

impl Game {
    /// The host counts one turn or less on what `cid` is building: put it on the board as
    /// done, so that the city stands idle as its turn will find it. `false` where nothing is
    /// under way or it could not stand.
    ///
    /// A seat chooses what an idle city builds before it moves its units. Left to a later
    /// look, that choice comes after the Builders have spent their charges and the garrison
    /// has marched out. Over 12 games such cities chose 661 Builders instead of 508, and
    /// over 1,600 a seat that chose so ended with 3% less score.
    ///
    /// The host read its menu with the build still under way, so what only this one unlocks
    /// (a University, for a Library) is added to it at the model's price.
    ///
    /// Of a project only two things are said. A stage of the space race is flown once, and
    /// the next one may begin. Without it a plan made ahead asked for Mars again in all 16
    /// games from one save, the host refused, and the city had to wait for a second look.
    /// And a wall that is mended needs no second repair: that was asked for and refused on
    /// one of four late turns with six civilizations, and on one of five with nine
    /// (2027-01-02).
    pub fn foresee_finished_build(&mut self, pid: usize, cid: u32) -> bool {
        let head = |city: &City| (city.owner == pid).then(|| city.queue.first().cloned());
        let Some(item) = self.cities.get(&cid).and_then(head).flatten() else {
            return false;
        };
        let unlocks = matches!(item, Item::Building { .. } | Item::District { .. });
        let had = unlocks.then(|| self.buildings_the_rules_allow(pid, cid));
        match item {
            Item::Project { project } if !self.rules.projects[project].repeatable => {
                let flown = &mut self.players[pid].science_projects;
                flown.insert(project.to_string());
                self.offer_the_next_stage(pid, project);
            }
            // The host counts the turns to a whole wall, and a whole one is not repaired.
            Item::Project { project } if project == crate::name!("repair_outer_defenses") => {
                self.mend_the_wall(cid);
                if let Some(menu) = Arc::make_mut(&mut self.host_buildable).get_mut(&cid) {
                    menu.remove(&Self::production_block_key(&item));
                }
            }
            // What a project does to the world is not for a forecast to say.
            Item::Project { .. } | Item::Product { .. } => {}
            _ => {
                // The host took the resource when the build began.
                let price = self.unit_resource_cost(cid, &item);
                if price > 0.0 {
                    let key = Self::item_progress_key(&item);
                    let city = self.cities.get_mut(&cid).unwrap();
                    city.strategic_resource_commitments.insert(key, price);
                }
                if !self.complete_item(pid, cid, &item) {
                    return false;
                }
            }
        }
        let city = self.cities.get_mut(&cid).unwrap();
        if city.queue.first() == Some(&item) {
            city.queue.remove(0);
        }
        city.production = 0.0;
        if let Some(next) = city.queue.first().cloned() {
            city.production = Self::take_saved_item_progress(city, &next);
        }
        if let Some(had) = had {
            let now = self.buildings_the_rules_allow(pid, cid);
            if let Some(menu) = Arc::make_mut(&mut self.host_buildable).get_mut(&cid) {
                if let Item::Building { .. } = item {
                    menu.remove(&Self::production_block_key(&item));
                }
                for new in now.iter().filter(|new| !had.contains(new)) {
                    menu.entry(Self::production_block_key(new)).or_default();
                }
            }
        }
        self.query_memo.producible.borrow_mut().clear();
        self.board_written();
        true
    }

    fn mend_the_wall(&mut self, cid: u32) {
        let city = &self.cities[&cid];
        let whole = self.city_max_wall_hp(city);
        let forts: Vec<_> = self.defending_districts(city).collect();
        self.cities.get_mut(&cid).unwrap().wall_hp = whole;
        for mut fort in forts {
            fort.wall_hp = whole;
            self.set_defending_district_state(cid, fort);
        }
    }

    /// The science of the turn that opens completes what `pid` is studying: put it on the
    /// board as known, so that the seat chooses the next technology with its other orders.
    /// `false` where `tech` is not under study.
    ///
    /// The host answered for its tree with `tech` still under study. What only that one
    /// kept closed is open now.
    pub fn foresee_finished_research(&mut self, pid: usize, tech: Name) -> bool {
        if self.players[pid].research.as_deref() != Some(tech.as_str()) {
            return false;
        }
        self.grant_free_technology(pid, tech);
        let known = &self.players[pid].techs;
        let opened: Vec<Name> = (self.rules.techs.iter())
            .filter(|(name, spec)| {
                !known.contains(*name)
                    && spec.requires.contains(&tech)
                    && spec.requires.iter().all(|parent| known.contains(parent))
            })
            .map(|(name, _)| *name)
            .collect();
        if let Some(rows) = Arc::make_mut(&mut self.host_research_eligibility).get_mut(&pid) {
            for name in opened {
                if let Some(can) = rows.get_mut(&name) {
                    *can = true;
                }
            }
            rows.insert(tech, false);
        }
        self.query_memo.producible.borrow_mut().clear();
        self.board_written();
        true
    }

    /// The same for the civic that the culture of the turn completes. The host lets its
    /// owner change policy cards at no cost on that turn alone, so the seat chooses the
    /// next civic, its government and its deck together.
    pub fn foresee_finished_civic(&mut self, pid: usize, civic: Name) -> bool {
        if self.players[pid].civic.as_deref() != Some(civic.as_str()) {
            return false;
        }
        let player = &mut self.players[pid];
        player.civic = None;
        player.civic_progress = 0.0;
        player.boosted_civics.remove(&civic);
        let first = player.civics.insert(civic);
        self.apply_tree_completion(pid, false, &civic, first);
        let known = &self.players[pid].civics;
        let opened: Vec<Name> = (self.rules.civics.iter())
            .filter(|(name, spec)| {
                !known.contains(*name)
                    && spec.requires.contains(&civic)
                    && spec.requires.iter().all(|parent| known.contains(parent))
            })
            .map(|(name, _)| *name)
            .collect();
        if let Some(rows) = Arc::make_mut(&mut self.host_civic_eligibility).get_mut(&pid) {
            for name in opened {
                if let Some(can) = rows.get_mut(&name) {
                    *can = true;
                }
            }
            rows.insert(civic, false);
        }
        let rules = Arc::clone(&self.rules);
        if let Some(cards) = self.host_policy_choices.get_mut(&pid) {
            for unlock in &rules.civics[&civic].unlocks {
                if unlock.kind == "policy" {
                    let card = Name::new(&unlock.id);
                    for old in &rules.policies[&card].replaces {
                        cards.remove(old);
                    }
                    cards.insert(card);
                }
            }
        }
        if let Some(window) = self.host_policy_windows.get_mut(&pid) {
            window.open = true;
        }
        self.query_memo.producible.borrow_mut().clear();
        self.board_written();
        true
    }

    /// `flown` is off the menu of every city of `pid`, and what it kept closed is on
    /// where the rules allow it, at the model's price.
    fn offer_the_next_stage(&mut self, pid: usize, flown: Name) {
        let stage = |project: Name| Item::Project { project };
        let next: Vec<Item> = (self.rules.projects.iter())
            .filter(|(_, spec)| spec.requires.contains(&flown))
            .map(|(project, _)| stage(Name::new(project)))
            .collect();
        for cid in self.player_city_ids(pid) {
            if !self.host_buildable.contains_key(&cid) {
                continue;
            }
            let open = self.the_rules_allow(pid, cid, next.clone());
            if let Some(menu) = Arc::make_mut(&mut self.host_buildable).get_mut(&cid) {
                menu.remove(&Self::production_block_key(&stage(flown)));
                for item in &open {
                    menu.entry(Self::production_block_key(item)).or_default();
                }
            }
        }
    }

    /// The buildings that `cid` could begin if its host had said nothing about them.
    fn buildings_the_rules_allow(&mut self, pid: usize, cid: u32) -> Vec<Item> {
        let buildings = (self.rules.buildings.keys())
            .map(|building| Item::Building {
                building: Name::new(building),
            })
            .collect();
        self.the_rules_allow(pid, cid, buildings)
    }

    /// Those of `items` that `cid` could begin if its host had said nothing about them.
    fn the_rules_allow(&mut self, pid: usize, cid: u32, mut items: Vec<Item>) -> Vec<Item> {
        let menus = self.host_buildable.clone();
        if menus.contains_key(&cid) {
            Arc::make_mut(&mut self.host_buildable).remove(&cid);
        }
        self.query_memo.producible.borrow_mut().clear();
        items.retain(|item| self.can_produce(pid, cid, item));
        self.host_buildable = menus;
        self.query_memo.producible.borrow_mut().clear();
        items
    }
}
