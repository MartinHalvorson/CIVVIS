//! Economic effects of the active Expanded leaders. The host can put two
//! different leaders of one civilization in the same draft, so never infer
//! a leader trait from a civilization, a replacement or the seat number.
use super::*;

const OLYMPIAS: &str = "LEADER_JFD_OLYMPIAS";
const ANACAONA: &str = "LEADER_CVS_ANACAONA";
const THERESA: &str = "LEADER_MER_MARIA_THERESA";
const OWL: &str = "LEADER_LIME_TEO_OWL";
const AHIRAM: &str = "LEADER_LIME_PHOE_AHIRAM";
const AL_HASAN: &str = "LEADER_SUK_AL_HASAN";
const TRISONG: &str = "LEADER_SUK_TRISONG_DETSEN";
const STANISLAW: &str = "LEADER_JFD_STANISLAW";

/// TainoAnacaona.sql's TempPolicyDistricts. Two cards each pay two districts.
const POLICY_FOOD: &[(&str, &str)] = &[
    ("frescoes", "theater_square"),
    ("inspiration", "campus"),
    ("invention", "industrial_zone"),
    ("laissez_faire", "commercial_hub"),
    ("laissez_faire", "harbor"),
    ("literary_tradition", "theater_square"),
    ("military_organization", "encampment"),
    ("navigation", "harbor"),
    ("nobel_prize", "campus"),
    ("nobel_prize", "industrial_zone"),
    ("revelation", "holy_site"),
    ("strategos", "encampment"),
    ("symphonies", "theater_square"),
    ("traveling_merchants", "commercial_hub"),
];

impl Game {
    fn mysteries_in(&self, city: &City) -> bool {
        city.buildings.contains(&crate::name!("basilikoi_paides"))
            && self.city_has_active_building_family(city, crate::name!("barracks"))
            && self.city_has_active_district_family(city, crate::name!("holy_site"))
    }

    pub(in crate::game) fn expanded_city_yields(&self, city: &City, yields: &mut Yields) {
        if self.expanded_leader_is(city.owner, OLYMPIAS) && self.mysteries_in(city) {
            yields.science += 0.5 * city.pop as f64;
        } else if self.expanded_leader_is(city.owner, ANACAONA) {
            for &(card, family) in POLICY_FOOD {
                // Read even unslotted cards so the AI's policy forecast can see a change.
                if !self.has_policy(city.owner, card) {
                    continue;
                }
                let family = Name::new(family);
                if self.city_has_active_district_family(city, family) {
                    let buildings = city
                        .buildings
                        .iter()
                        .filter(|&&building| {
                            // The two Secret Societies buildings have no Food grants.
                            !matches!(building.as_str(), "alchemical_society" | "gilded_vault")
                                && !city.pillaged_buildings.contains(&building)
                                && self.rules.buildings[building].district == Some(family)
                        })
                        .count();
                    yields.food += 2.0 + buildings as f64;
                }
            }
        }
    }

    pub(in crate::game) fn batey_policy_amenities(&self, city: &City) -> Option<f64> {
        if !self.expanded_leader_is(city.owner, ANACAONA) {
            return None;
        }
        if !city
            .districts
            .iter()
            .any(|(&name, &pos)| name == "taino_batey" && self.district_is_active(city, name, pos))
        {
            return Some(0.0);
        }
        // A diplomatic card in a Wildcard slot still pays. The effect is
        // attached to the card, independent of where the player slotted it.
        Some(
            self.rules
                .policies
                .iter()
                .filter(|(name, spec)| {
                    spec.slot == "diplomatic" && self.has_policy(city.owner, name.as_str())
                })
                .count() as f64,
        )
    }

    pub(in crate::game) fn has_dedication_slots(&self, pid: usize) -> bool {
        self.expanded_leader_is(pid, ANACAONA)
            && !self.players[pid].dedications.is_empty()
            && self.players[pid].government.is_some()
            && self.players[pid]
                .civics
                .contains(&crate::name!("political_philosophy"))
            && !self.in_anarchy(pid)
    }

    /// The slot grants are attached to dedications directly, without an
    /// age test. In a Heroic Age each of the three choices contributes.
    pub(in crate::game) fn add_dedication_slots(
        &self,
        pid: usize,
        slots: &mut crate::rules::PolicySlots,
    ) {
        if self.has_dedication_slots(pid) {
            for choice in &self.players[pid].dedications {
                match choice.as_str() {
                    "free_inquiry" | "reform_the_coinage" | "sky_and_stars" => slots.economic += 1,
                    "pen_brush_and_voice" | "hic_sunt_dracones" | "bodyguard_of_lies" => {
                        slots.diplomatic += 1
                    }
                    "monumentality" | "heartbeat_of_steam" | "wish_you_were_here" => {
                        slots.wildcard += 1
                    }
                    "exodus_of_the_evangelists" | "to_arms" | "automaton_warfare" => {
                        slots.military += 1
                    }
                    _ => {}
                }
            }
        }
    }

    pub(in crate::game) fn expanded_city_percentages(&self, city: &City, pct: &mut Yields) {
        if self.expanded_leader_is(city.owner, ANACAONA) {
            // BBG reuses HAPPINESS_UNHAPPY for Euphoric (8+).
            pct.gold += match self.city_amenity_surplus(city) {
                8.. => 15.0,
                5.. => 10.0,
                3.. => 5.0,
                _ => 0.0,
            };
        } else if self.expanded_leader_is(city.owner, TRISONG) {
            pct.faith += 5.0 * self.city_governor_titles(city) as f64;
        }
    }

    /// Complete either half of the pair last. Repairs and loading an existing
    /// city do not run the construction hooks.
    pub(in crate::game) fn expanded_completion(&mut self, cid: u32, completed: Name) {
        let city = &self.cities[&cid];
        let pid = city.owner;
        if self.expanded_leader_is(pid, OLYMPIAS)
            && (completed == crate::name!("basilikoi_paides")
                || completed == crate::name!("holy_site"))
            && self.mysteries_in(city)
        {
            self.players[pid].envoys_free += 1;
        } else if self.expanded_leader_is(pid, OWL) && completed.as_str() == "pochteca_enclave" {
            let counters = &mut self.players[pid].counters;
            if counters
                .insert("first_pochteca_enclave".to_owned(), 1)
                .is_none()
            {
                *counters
                    .entry("district_governor_titles".to_owned())
                    .or_default() += 1;
            }
        }
    }

    pub(in crate::game) fn arena_writing_slots(&self, pid: usize) -> usize {
        if self.expanded_leader_is(pid, ANACAONA) {
            2
        } else {
            0
        }
    }

    /// The eleven Theresian Reforms rows require the same district in a
    /// Palace city and apply to a district in a different city.
    pub(in crate::game) fn theresian_housing(&self, city: &City, family: Name) -> f64 {
        if !self.expanded_leader_is(city.owner, THERESA)
            || self.city_has_palace(city)
            || !matches!(
                family.as_str(),
                "aerodrome"
                    | "campus"
                    | "commercial_hub"
                    | "encampment"
                    | "entertainment_complex"
                    | "harbor"
                    | "holy_site"
                    | "industrial_zone"
                    | "spaceport"
                    | "theater_square"
                    | "water_park"
            )
        {
            return 0.0;
        }
        if self.cities.values().any(|seat| {
            seat.owner == city.owner
                && self.city_has_palace(seat)
                && self.city_has_active_district_family(seat, family)
        }) {
            1.0
        } else {
            0.0
        }
    }

    pub(in crate::game) fn crownlands_influence(&self, pid: usize) -> Option<f64> {
        self.expanded_leader_is(pid, THERESA).then(|| {
            self.cities
                .values()
                .filter(|city| city.owner == pid && self.city_governor_titles(city) > 0)
                .count() as f64
        })
    }
}

impl Game {
    pub(in crate::game) fn husuni_capacity(&self, city: &City) -> i64 {
        if !self.expanded_leader_is(city.owner, AL_HASAN) {
            return 0;
        }
        let harbor = self.city_active_district_family_position(city, crate::name!("harbor"));
        i64::from(harbor.is_some_and(|pos| {
            self.nbrs(pos)
                .into_iter()
                .any(|p| self.map.tiles[&p].wonder.is_some())
        }))
    }

    pub(in crate::game) fn expanded_route_yields(
        &self,
        origin: &City,
        dest: &City,
        y: &mut Yields,
    ) {
        let pid = origin.owner;
        if self.expanded_leader_is(pid, OWL) {
            // BBG attaches independent 1+ and 2+ rows to both kinds of route.
            // They stack up to three, with a separate cap for each type.
            let rate = |kind| match self.suzerain_type_count(pid, kind) {
                0 => 0.0,
                1 => 1.0,
                _ => 3.0,
            };
            y.food += rate("religious");
            y.production += rate("industrial") + rate("militaristic");
            y.science += rate("scientific");
            y.culture += rate("cultural");
            y.gold += 3.0 * rate("trade");
        } else if dest.owner != pid && self.expanded_leader_is(pid, AHIRAM) {
            let local = self.resources_improved_in(origin);
            let count: u32 = local
                .iter()
                .filter(|(name, _)| {
                    self.rules
                        .resources
                        .get_interned(*name)
                        .is_some_and(|r| r.class == "luxury")
                })
                .map(|(_, n)| *n)
                .sum();
            y.gold += 2.0 * f64::from(count);
            y.production += 0.5 * f64::from(count);
        }
    }

    pub(in crate::game) fn expanded_plot_yields(
        &self,
        pid: usize,
        pos: Pos,
        tile: &crate::world::Tile,
        y: &mut Yields,
    ) {
        if self.base_ruleset != BaseRuleset::CplPractice {
            return;
        }
        // Check common terrain predicates before the leader lookup on this hot path.
        if tile.terrain == crate::name!("mountain") {
            if self.expanded_leader_is(pid, TRISONG) {
                self.tibetan_mountain(pid, pos, y);
            }
        } else if tile.feature == Some(crate::name!("reef"))
            && tile.improvement.is_none()
            && self.expanded_leader_is(pid, AL_HASAN)
            && self.players[pid].techs.contains(&crate::name!("sailing"))
        {
            y.production += 1.0;
        } else if (tile.improvement.is_some() || tile.resource.is_some())
            && self.expanded_leader_is(pid, STANISLAW)
        {
            let visible = tile.resource.is_some_and(|resource| {
                self.rules
                    .resources
                    .get_interned(resource)
                    .is_some_and(|r| r.class == "strategic")
                    && self.resource_visible_to(pid, resource)
            });
            if visible || (tile.improvement.is_some() && !tile.pillaged) {
                self.national_education(pos, y);
            }
        }
    }

    /// Each matching district pays separately, even when a neighboring city
    /// owns it. The owner's city center does not appear in City::districts.
    fn tibetan_mountain(&self, pid: usize, pos: Pos, y: &mut Yields) {
        for at in self.wdisk(pos, 2) {
            let tile = &self.map.tiles[&at];
            let Some(city) = tile.owner_city.and_then(|cid| self.cities.get(&cid)) else {
                continue;
            };
            if city.owner != pid {
                continue;
            }
            if city.pos == at {
                y.food += 2.0;
                continue;
            }
            let Some(district) = tile.district else {
                continue;
            };
            if !self.district_is_active(city, district, at) {
                continue;
            }
            match self.district_family(district).as_str() {
                "campus" => y.science += 1.0,
                "commercial_hub" | "harbor" => y.gold += 1.0,
                "holy_site" => y.faith += 1.0,
                "industrial_zone" => y.production += 1.0,
                "theater_square" => y.culture += 1.0,
                _ => {}
            }
        }
    }

    /// Whether the buildings of any Encampment beside `pid`'s land pay it,
    /// another player's too: see [`Game::national_education`].
    pub(in crate::game) fn encampments_pay_the_land(&self, pid: usize) -> bool {
        self.expanded_leader_is(pid, STANISLAW)
    }

    /// Whatever the districts of one city decide in another city of `pid`'s:
    /// what stands beside its land, near its mountains or in its Capital. It
    /// belongs in the key of every city's kept yields.
    pub(in crate::game) fn districts_paying_elsewhere(&self, pid: usize, mut key: impl FnMut(u64)) {
        if self.base_ruleset != BaseRuleset::CplPractice {
            return;
        }
        let forts = self.encampments_pay_the_land(pid);
        if !forts
            && !self.expanded_leader_is(pid, TRISONG)
            && !self.expanded_leader_is(pid, THERESA)
        {
            return;
        }
        let encampment = crate::name!("encampment");
        for city in self.cities.values() {
            if !forts && city.owner != pid {
                continue;
            }
            for &(district, ref positions) in &city.districts.0 {
                if forts && !self.district_is_family(district, encampment) {
                    continue;
                }
                key(u64::from(district.id()));
                for &at in positions {
                    key(at.0 as u64);
                    key(at.1 as u64);
                    key(u64::from(self.district_is_active(city, district, at)));
                }
                if forts {
                    for building in ["barracks", "stable", "armory", "military_academy"] {
                        let works = self.city_has_active_building_family(city, Name::new(building));
                        key(u64::from(works));
                    }
                }
            }
        }
    }

    /// These are plot requirements, one per yield. Adjacent Encampments can
    /// satisfy a condition several times, but cannot multiply the amount.
    fn national_education(&self, pos: Pos, y: &mut Yields) {
        let mut bonus = Yields::default();
        for at in self.nbrs(pos) {
            let tile = &self.map.tiles[&at];
            let Some(district) = tile.district else {
                continue;
            };
            if !self.district_is_family(district, crate::name!("encampment")) {
                continue;
            }
            let Some(city) = tile.owner_city.and_then(|cid| self.cities.get(&cid)) else {
                continue;
            };
            if !self.district_is_active(city, district, at) {
                continue;
            }
            bonus.food = 1.0;
            let works = |building| self.city_has_active_building_family(city, building);
            if works(crate::name!("barracks")) || works(crate::name!("stable")) {
                bonus.culture = 1.0;
            }
            if works(crate::name!("armory")) {
                bonus.science = 1.0;
            }
            if works(crate::name!("military_academy")) {
                bonus.production = 1.0;
            }
        }
        y.add(bonus);
    }
}

#[cfg(test)]
mod tests;
