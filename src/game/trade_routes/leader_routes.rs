//! What a leader's or a civilization's own trait adds to trade routes: the
//! `TraitModifiers` rows that adjust a route's yields.
//!
//! Three readers: the city that sends a route (`add_trade_route_yields`), the
//! AI choosing one (`trade_route_yields_from`), and the city a route reaches
//! (`city_routes`). A live board's own routes carry the host's
//! figure instead (`observed_route_yields`).
//!
//! The amounts are the shipped rows. Seven of these leaders are in the logged
//! games of 2026-12-22, and what the host paid their routes beyond the plain
//! rule was these amounts: see "Leaders' own trade routes" in docs/FIDELITY.md.

use super::*;

/// The traits with a row, some of them for one leader of the civilization.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RouteTrait {
    /// Treasure Fleet: 3 Gold, 2 Faith and 1 Production. Across continents
    /// stock triples this. BBG doubles only the international bonus.
    TreasureFleet,
    /// Satrapies pays Persia's domestic routes, with leader bonuses in the league.
    Satrapies,
    /// Aksumite Legacy: half a Faith abroad for each resource of the origin.
    Aksum,
    /// Casa da Índia augments six yields in stock and three at separate
    /// milestones in BBG.
    CasaDaIndia,
    /// Cleopatra: 4 Gold abroad. A foreign route to her pays its sender 2 Food
    /// and her 2 Gold.
    Cleopatra,
    /// Poundmaker: a Food for each Camp and Pasture of the destination. Any
    /// route that reaches a city of his pays it a Gold for each of its own.
    Poundmaker,
    /// Wilhelmina: 2 Culture abroad, and 2 for each foreign route to her.
    Wilhelmina,
    /// Pachacuti: a Food at home for each Mountain of the origin.
    Pachacuti,
    /// Tokugawa earns domestic yields per specialty district of the destination.
    /// He earns a quarter less of all six yields abroad.
    Tokugawa,
    /// Elizabeth: 3 Gold from a city-state for each specialty district of the
    /// origin.
    Elizabeth,
    /// Peter, the Grand Embassy: to a civilization ahead of Russia, a Science
    /// for every three technologies of its lead and a Culture for every three
    /// civics (`TechCivicsPerYield` 3), a part of three counting as three.
    GrandEmbassy,
}

impl RouteTrait {
    fn of_civ(civ: &str) -> Option<Self> {
        Some(match civ {
            "Spain" => Self::TreasureFleet,
            "Persia" => Self::Satrapies,
            "Ethiopia" => Self::Aksum,
            "Portugal" => Self::CasaDaIndia,
            "Egypt" => Self::Cleopatra,
            "Cree" => Self::Poundmaker,
            "Netherlands" => Self::Wilhelmina,
            "Inca" => Self::Pachacuti,
            "Japan" => Self::Tokugawa,
            "England" => Self::Elizabeth,
            "Russia" => Self::GrandEmbassy,
            _ => return None,
        })
    }

    /// `EFFECT_ADJUST_PLAYER_INTERNATIONAL_TRADE_ROUTE_YIELD_MODIFIER`.
    /// The receiving player's own research governs the bonus at that end.
    fn pay_abroad(self, game: &Game, pid: usize, mut yields: Yields) -> Yields {
        match self {
            Self::CasaDaIndia if game.base_ruleset.uses_bbg() => {
                // BBG 7.5.1 sql/NFP/new_bbg_nfp_portugal.sql replaces
                // TRAIT_INTERNATIONAL_TRADE_GAIN_ALL_YIELDS.
                let owner = &game.players[pid];
                if owner.techs.contains(&crate::name!("cartography")) {
                    yields.gold *= 1.5;
                }
                if owner.techs.contains(&crate::name!("education")) {
                    yields.science *= 1.5;
                }
                if owner.civics.contains(&crate::name!("medieval_faires")) {
                    yields.culture *= 1.5;
                }
                yields
            }
            Self::CasaDaIndia => with_percent(yields, 50.0),
            Self::Tokugawa => with_percent(yields, -25.0),
            _ => yields,
        }
    }

    /// The one leader the row belongs to, and whether a game that observed no
    /// leader plays them (`leader` in `data/civs.json`).
    fn leader(self) -> Option<(&'static str, bool)> {
        match self {
            Self::TreasureFleet | Self::Satrapies | Self::Aksum | Self::CasaDaIndia => None,
            Self::Cleopatra => Some(("LEADER_CLEOPATRA", true)),
            Self::Poundmaker => Some(("LEADER_POUNDMAKER", true)),
            Self::Wilhelmina => Some(("LEADER_WILHELMINA", true)),
            Self::Pachacuti => Some(("LEADER_PACHACUTI", true)),
            Self::Tokugawa => Some(("LEADER_TOKUGAWA", false)),
            Self::Elizabeth => Some(("LEADER_ELIZABETH", false)),
            Self::GrandEmbassy => Some(("LEADER_PETER_GREAT", true)),
        }
    }
}

/// `CITY_WAS_NOT_FOUNDED_BY_THEM_REQUIREMENTS`, beside Satrapies.
const NADER_SHAH: &str = "LEADER_NADER_SHAH";

fn all_six(yields: Yields, factor: f64) -> Yields {
    Yields {
        food: yields.food * factor,
        production: yields.production * factor,
        gold: yields.gold * factor,
        science: yields.science * factor,
        culture: yields.culture * factor,
        faith: yields.faith * factor,
    }
}

fn with_percent(yields: Yields, pct: f64) -> Yields {
    if pct == 0.0 {
        yields
    } else {
        all_six(yields, 1.0 + pct / 100.0)
    }
}

impl Game {
    pub(super) fn joao_trade_routes(&self, pid: usize) -> i64 {
        if !self.owns_civ_unique(pid, "Portugal")
            || self
                .observed_leader_types
                .get(&pid)
                .is_some_and(|leader| leader != "LEADER_JOAO_III")
        {
            return 0;
        }
        // BBG_GRANT_TRADE_ROUTE_ON_* is permanent and runs once for
        // each world era entered, including the starting era.
        if self.base_ruleset.uses_bbg() {
            return 1 + self.world_era.saturating_sub(self.start_era) as i64;
        }
        // TRAIT_JOAO_TRADE_ROUTE_ON_MEET grants a permanent slot per major.
        // civvis-t11-20261208T225622Z has one on t15 before Foreign Trade.
        self.players[pid]
            .met
            .iter()
            .filter(|&&other| other != pid && self.players.get(other).is_some_and(Player::is_major))
            .count() as i64
    }

    /// `TRAIT_SATRAPIES_POLITICAL_PHILOSOPHY_TRADE_ROUTE`: Persia has a Trade
    /// Route more with Political Philosophy.
    pub(super) fn satrapies_trade_routes(&self, pid: usize) -> i64 {
        i64::from(
            self.owns_civ_unique(pid, "Persia")
                && self.players[pid]
                    .civics
                    .contains(&crate::name!("political_philosophy")),
        )
    }

    /// `TRAIT_SATRAPIES_IMPROVED_ROUTE_LEVEL` 1: "Roads built in your
    /// territory are one level more advanced than usual."
    pub(in crate::game) fn satrapies_road_level(&self, pid: usize) -> u8 {
        u8::from(self.owns_civ_unique(pid, "Persia"))
    }

    /// BBG's Persia.sql moves Culture to Cyrus and lets every Persian route
    /// at home gain more Gold with Banking and Economics. NaderShah.sql
    /// replaces his captured-city yields with Science on domestic routes.
    fn league_satrapies(&self, pid: usize, route: &mut Yields) {
        let player = &self.players[pid];
        for tech in [crate::name!("banking"), crate::name!("economics")] {
            if player.techs.contains(&tech) {
                route.gold += 2.0;
            }
        }
        match self.observed_leader_types.get(&pid).map(String::as_str) {
            None | Some("LEADER_CYRUS") => {
                route.culture += 1.0;
                for civic in [
                    crate::name!("medieval_faires"),
                    crate::name!("urbanization"),
                ] {
                    if player.civics.contains(&civic) {
                        route.culture += 2.0;
                    }
                }
            }
            Some(NADER_SHAH) => {
                route.science += 1.0;
                for tech in [crate::name!("education"), crate::name!("scientific_theory")] {
                    if player.techs.contains(&tech) {
                        route.science += 2.0;
                    }
                }
            }
            _ => {}
        }
    }

    /// `ELIZABETH_PLUNDER_ABILITY`: her ships plunder Trade Routes for twice
    /// the Gold.
    pub(super) fn leader_plunders_at_sea(&self, pid: usize) -> bool {
        self.route_trait(pid) == Some(RouteTrait::Elizabeth)
    }

    /// `ELIZABETH_TRADE_ROUTES_MODIFIER`: two Trade Routes more once she has
    /// had a Great Admiral.
    pub(super) fn drake_trade_routes(&self, pid: usize) -> i64 {
        let admirals = |player: &Player| player.gp_claimed.get("admiral").copied().unwrap_or(0);
        if self.route_trait(pid) == Some(RouteTrait::Elizabeth) && admirals(&self.players[pid]) > 0
        {
            2
        } else {
            0
        }
    }

    /// `TRAIT_ALLIANCE_POINTS_FROM_TRADE`: "Trading with Allies earns twice as
    /// many bonus Alliance Points" for Cleopatra.
    pub(in crate::game) fn alliance_trade_multiplier(&self, pid: usize, partner: usize) -> f64 {
        let hers = |pid: usize| self.route_trait(pid) == Some(RouteTrait::Cleopatra);
        if hers(pid) || hers(partner) {
            2.0
        } else {
            1.0
        }
    }

    /// The Science and Culture Peter's Grand Embassy pays `pid` for a route to
    /// `host`: one for every three technologies, and Civics, it is ahead.
    pub(in crate::game) fn grand_embassy_lead(&self, pid: usize, host: usize) -> (usize, usize) {
        let (ours, theirs) = (&self.players[pid], &self.players[host]);
        if pid == host || theirs.is_minor || self.route_trait(pid) != Some(RouteTrait::GrandEmbassy)
        {
            return (0, 0);
        }
        let lead = |ours: usize, theirs: usize| theirs.saturating_sub(ours).div_ceil(3);
        (
            lead(ours.techs.len(), theirs.techs.len()),
            lead(ours.civics.len(), theirs.civics.len()),
        )
    }

    fn route_trait(&self, pid: usize) -> Option<RouteTrait> {
        let player = &self.players[pid];
        if player.is_minor {
            return None;
        }
        let Some(row) = RouteTrait::of_civ(&player.civ) else {
            return self
                .exp_perk(pid, crate::game::exp_perks::EMBASSY)
                .then_some(RouteTrait::GrandEmbassy);
        };
        let Some((leader, by_default)) = row.leader() else {
            return Some(row);
        };
        match self.observed_leader_types.get(&pid) {
            Some(observed) => observed == leader,
            None => by_default,
        }
        .then_some(row)
    }

    /// `route`, what the city `origin` is paid for its route to `dest`, with
    /// what the traits of the two owners add.
    pub(in crate::game) fn with_leader_route_yields(
        &self,
        origin: &City,
        dest: &City,
        mut route: Yields,
    ) -> Yields {
        let domestic = origin.owner == dest.owner;
        if !domestic && self.base_ruleset == BaseRuleset::CplPractice {
            self.pillar_tomb_trade(origin, &mut route);
        }
        if !domestic && self.route_trait(dest.owner) == Some(RouteTrait::Cleopatra) {
            route.food += 2.0;
        }
        let pct = self.letters_of_marque_pct(origin.owner);
        let Some(row) = self.route_trait(origin.owner) else {
            return with_percent(route, pct);
        };
        match row {
            RouteTrait::TreasureFleet => {
                let continent =
                    |city: &City| self.map.get(city.pos).and_then(|tile| tile.continent);
                // A continent the board does not know is not another one.
                let share = match (continent(origin), continent(dest)) {
                    (Some(from), Some(to)) if from != to => {
                        if !self.base_ruleset.uses_bbg() {
                            3.0
                        } else if domestic {
                            1.0
                        } else {
                            2.0
                        }
                    }
                    _ => 1.0,
                };
                route.gold += 3.0 * share;
                route.faith += 2.0 * share;
                route.production += share;
            }
            RouteTrait::Satrapies if domestic => {
                route.gold += 2.0;
                if self.base_ruleset.uses_bbg() {
                    self.league_satrapies(origin.owner, &mut route);
                } else {
                    route.culture += 1.0;
                    if origin.original_owner != origin.owner
                        && self
                            .observed_leader_types
                            .get(&origin.owner)
                            .is_some_and(|leader| leader == NADER_SHAH)
                    {
                        route.gold += 3.0;
                        route.faith += 2.0;
                    }
                }
            }
            RouteTrait::Aksum if !domestic => {
                // `TRADE_ROUTE_YIELD_PER_LOCAL_{BONUS,LUXURY,STRATEGIC}_RESOURCE`:
                // artifacts have no row, and a deposit pays once it is in sight.
                let resources = self.count_tiles_in_reach(origin, |tile| {
                    (tile.resource)
                        .is_some_and(|resource| self.resource_pays_beside(origin.owner, resource))
                });
                route.faith += 0.5 * resources;
            }
            RouteTrait::Cleopatra if !domestic => route.gold += 4.0,
            RouteTrait::Poundmaker => route.food += self.camps_and_pastures(dest),
            RouteTrait::Wilhelmina if !domestic => route.culture += 2.0,
            RouteTrait::Pachacuti if domestic => {
                let mountain = crate::name!("mountain");
                route.food += self.count_tiles_in_reach(origin, |tile| tile.terrain == mountain);
            }
            RouteTrait::Tokugawa if domestic => {
                let districts = self.city_specialty_district_count(dest) as f64;
                if self.base_ruleset.uses_bbg() {
                    // LP/Tokugawa.sql removes Gold. Only the first two of
                    // its four additional modifiers are actually attached.
                    let sender = &self.players[origin.owner];
                    let educated = sender.techs.contains(&crate::name!("education"));
                    let humanist = sender.civics.contains(&crate::name!("humanism"));
                    route.science += districts * if educated { 1.0 } else { 0.5 };
                    route.culture += districts * if humanist { 1.0 } else { 0.5 };
                } else {
                    route.culture += districts;
                    route.science += districts;
                    route.gold += 2.0 * districts;
                }
            }
            RouteTrait::Elizabeth if self.players[dest.owner].is_minor => {
                route.gold += 3.0 * self.city_specialty_district_count(origin) as f64;
            }
            RouteTrait::GrandEmbassy => {
                let (science, culture) = self.grand_embassy_lead(origin.owner, dest.owner);
                route.science += science as f64;
                route.culture += culture as f64;
            }
            _ => {}
        }
        let paid = with_percent(route, pct);
        if domestic {
            paid
        } else {
            row.pay_abroad(self, origin.owner, paid)
        }
    }

    /// `LETTEROFMARQUE_TRADE_ROUTE_YIELD_DROP_*`: the card has a row for the
    /// routes its owner sends and one for those that reach them.
    fn letters_of_marque_pct(&self, pid: usize) -> f64 {
        self.policy_effect(pid, crate::name!("trade_route_yield_pct"))
    }

    /// Gold for `city` from every route that reaches it, whoever sends it.
    pub(in crate::game) fn leader_arrival_gold(&self, city: &City) -> f64 {
        if self.route_trait(city.owner) == Some(RouteTrait::Poundmaker) {
            self.camps_and_pastures(city)
        } else {
            0.0
        }
    }

    /// `paid`, what routes bring a city of `pid` they reach, by the percents
    /// of its own owner. `GameCore_XP2.dll` multiplies the two (`adf63c`), as
    /// it does those of a sender (`adf1cc`).
    pub(in crate::game) fn with_arrival_percents(&self, pid: usize, paid: Yields) -> Yields {
        let paid = self
            .route_trait(pid)
            .map_or(paid, |row| row.pay_abroad(self, pid, paid));
        with_percent(paid, self.letters_of_marque_pct(pid))
    }

    /// What a city of `pid` is paid for each foreign route that reaches it.
    /// A live board counts routes whose sender it cannot see.
    pub(in crate::game) fn leader_foreign_arrival(&self, pid: usize) -> Yields {
        let mut arrival = Yields::default();
        match self.route_trait(pid) {
            Some(RouteTrait::Wilhelmina) => arrival.culture = 2.0,
            Some(RouteTrait::Cleopatra) => arrival.gold = 2.0,
            _ => {}
        }
        arrival
    }

    /// A pillaged one counts: the host asks for the improvement alone.
    fn camps_and_pastures(&self, city: &City) -> f64 {
        let (camp, pasture) = (crate::name!("camp"), crate::name!("pasture"));
        self.count_tiles_in_reach(city, |tile| {
            tile.improvement == Some(camp) || tile.improvement == Some(pasture)
        })
    }

    /// The city's tiles that a route counts by terrain or by improvement: the
    /// host looks no further than its citizens can work.
    pub(in crate::game) fn count_tiles_in_reach(
        &self,
        city: &City,
        counts: impl Fn(&Tile) -> bool,
    ) -> f64 {
        let in_reach = |position: Pos| self.wdist_capped(city.pos, position, 3) <= 3;
        city.owned_tiles
            .iter()
            .filter(|&&position| in_reach(position) && self.map.get(position).is_some_and(&counts))
            .count() as f64
    }

    /// How many resources of a class a route finds at `city`: as far as its
    /// citizens can work, of kinds its own owner can see, improved or not. The
    /// game has one count (library, `331a64`) for either end of a route.
    pub(in crate::game) fn route_resources(&self, city: &City, class: &str) -> f64 {
        self.count_tiles_in_reach(city, |tile| {
            tile.resource.is_some_and(|resource| {
                self.rules.resources[resource].class == class
                    && self.resource_visible_to(city.owner, resource)
            })
        })
    }

    /// All that routes count on the land of `city`: its Luxury and its Strategic
    /// resources ([`Self::route_resources`]), its Camps and Pastures, its Feitorias.
    pub(in crate::game) fn land_that_routes_count(&self, city: &City) -> [usize; 4] {
        let (camp, pasture) = (crate::name!("camp"), crate::name!("pasture"));
        let feitoria = crate::name!("feitoria");
        let mut counts = [0; 4];
        for &position in &city.owned_tiles {
            let Some(tile) = self.map.get(position) else {
                continue;
            };
            let resource = tile.resource.and_then(|resource| {
                let class = &self.rules.resources[resource].class;
                let at = ["luxury", "strategic"].iter().position(|of| of == class)?;
                Some((at, resource))
            });
            let improvement = tile.improvement.and_then(|improvement| {
                let grazes = improvement == camp || improvement == pasture;
                (grazes || improvement == feitoria).then_some(if grazes { 2 } else { 3 })
            });
            if (resource.is_none() && improvement.is_none())
                || self.wdist_capped(city.pos, position, 3) > 3
            {
                continue;
            }
            if let Some((at, resource)) = resource {
                counts[at] += usize::from(self.resource_visible_to(city.owner, resource));
            }
            if let Some(at) = improvement {
                counts[at] += 1;
            }
        }
        counts
    }
}

#[cfg(test)]
mod tests;
