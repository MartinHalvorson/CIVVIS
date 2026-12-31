//! What a district is paid for its neighbours: by the rules of its own, and by
//! its owner's leader, Wonders, pantheon, Governors and policy cards.

use super::leaders::{LeaderAdjacency, GAUL_MINE};
use super::surroundings::{Kinds, Look, Surroundings};
use super::tables::{AdjacencyFamily, AdjacencyRows, AdjacencyTables, DistrictPay};
use super::PlanAssumption;
use crate::game::{AdjacencySource, City, Game};
use crate::name::{AsName, Name};
use crate::rules::Yields;
use crate::shared_sort::SharedSort;
use crate::world::Tile;
use crate::Pos;

/// The sum so far, with a line for each source where somebody asked for them.
#[derive(Default)]
pub(super) struct Earned<'a> {
    pub(super) total: Yields,
    lines: Option<&'a mut Vec<AdjacencySource>>,
}

impl<'a> Earned<'a> {
    fn new(lines: Option<&'a mut Vec<AdjacencySource>>) -> Self {
        let total = Yields::default();
        Self { total, lines }
    }

    /// `count` neighbours pay `paid`, which was `raw` before the rounding.
    #[inline]
    fn pay(&mut self, source: &str, count: usize, paid: Yields, raw: Yields) {
        self.total.add(paid);
        if let Some(lines) = self.lines.as_deref_mut() {
            lines.push(AdjacencySource {
                source: source.to_string(),
                count,
                percent: 0.0,
                yields: paid,
                raw,
            });
        }
    }

    /// An absent source has no line. One neighbour can be worth a fraction,
    /// which the line shows though it pays nothing.
    #[inline]
    pub(super) fn rows(
        &mut self,
        rows: &AdjacencyRows,
        around: &Surroundings,
        exclude_river: bool,
    ) {
        let start = self.lines.as_ref().map_or(0, |lines| lines.len());
        for row in &rows.common {
            if exclude_river && row.kind == Kinds::RIVER {
                continue;
            }
            let count = around.count(row.kind);
            if count > 0 {
                let raw = row.each.times(count as f64);
                self.pay(&row.source, count, raw.trunc(), raw);
            }
        }
        if around.named_wonders[0] != 0 && !rows.wonders.is_empty() {
            for row in &rows.wonders {
                let count = around
                    .named_wonders
                    .iter()
                    .filter(|&&id| id == row.kind)
                    .count();
                if count > 0 {
                    let raw = row.each.times(count as f64);
                    self.pay(&row.source, count, raw.trunc(), raw);
                }
            }
            if let Some(lines) = self.lines.as_deref_mut() {
                // Reunite named and ordinary rows in DistrictSpec's key order.
                lines[start..].sort_unstable_by_shared(|a, b| a.source.cmp(&b.source));
            }
        }
    }

    /// What a leader's own rule adds to the ordinary ones.
    pub(super) fn leader(
        &mut self,
        rule: LeaderAdjacency,
        family: AdjacencyFamily,
        around: &Surroundings,
    ) {
        let (count, gained, raw) = rule.gained(around);
        if gained != 0.0 {
            let (paid, raw) = (family.earns(gained), family.earns(raw));
            self.pay("leader_adjacency", count, paid, raw);
        }
    }

    /// So many hundredths of everything above, once more. A district is paid
    /// whole numbers: half of 1 from Vilnius is nothing, and with the 100 of a
    /// card it is 1.
    fn percent(&mut self, percent: f64) {
        let bonus = self.total.times(percent / 100.0).trunc();
        if bonus == Yields::default() {
            return;
        }
        self.total.add(bonus);
        if let Some(lines) = self.lines.as_deref_mut() {
            lines.push(AdjacencySource {
                source: "adjacency_bonus".to_string(),
                count: 0,
                percent,
                yields: bonus,
                raw: bonus,
            });
        }
    }
}

/// Whose rules pay a district besides its own.
#[derive(Clone, Copy)]
enum Payee<'a> {
    /// The city that holds the plot.
    City(&'a City),
    /// Whoever would found a city there, by the rules of their civilization.
    Settler(usize),
    Nobody,
}

impl Payee<'_> {
    fn pid(self) -> Option<usize> {
        match self {
            Self::City(city) => Some(city.owner),
            Self::Settler(pid) => Some(pid),
            Self::Nobody => None,
        }
    }
}

/// How the question differs from what a district earns where it stands.
#[derive(Clone, Copy, Default)]
struct Supposing<'a> {
    plan: PlanAssumption,
    /// Who would found on a plot that nobody owns yet.
    settler: Option<usize>,
    /// This tile in the place of the one at its position.
    placed: Option<&'a Tile>,
    /// Without the cards and Governors that pay a share of it again.
    before_shares: bool,
}

impl Game {
    /// Every line of a district's adjacency ledger, in ruleset order, so the
    /// interface can show a player where each point came from instead of only
    /// the total.  Modifiers (Gaul's mines, a doubling policy card) are lines
    /// of their own.
    pub fn district_adjacency_sources(
        &self,
        dname: impl AsName,
        dpos: Pos,
    ) -> Vec<AdjacencySource> {
        let mut detail = Vec::new();
        self.district_adjacency(dname, dpos, Some(&mut detail));
        detail
    }

    /// What a district earns from its neighbours where it stands.
    pub(in crate::game) fn district_adjacency(
        &self,
        dname: impl AsName,
        dpos: Pos,
        detail: Option<&mut Vec<AdjacencySource>>,
    ) -> Yields {
        self.district_adjacency_assuming(dname, dpos, None, detail)
    }

    /// [`Game::district_adjacency`] with planning assumptions layered in — an
    /// assumed city center (settlement planning) and foundations counted as
    /// the districts they will become (build-order planning).
    pub(crate) fn district_adjacency_assuming(
        &self,
        dname: impl AsName,
        dpos: Pos,
        assume: Option<&PlanAssumption>,
        detail: Option<&mut Vec<AdjacencySource>>,
    ) -> Yields {
        let plan = assume.copied().unwrap_or_default();
        let supposing = Supposing {
            plan,
            ..Supposing::default()
        };
        self.adjacency_supposing(dname.as_name(), dpos, supposing, detail)
    }

    /// [`Game::district_adjacency_assuming`] with `placed` in the place of the
    /// tile at its position.
    pub(crate) fn district_adjacency_beside(
        &self,
        dname: Name,
        dpos: Pos,
        plan: PlanAssumption,
        detail: Option<&mut Vec<AdjacencySource>>,
        placed: &Tile,
    ) -> Yields {
        let supposing = Supposing {
            plan,
            placed: Some(placed),
            ..Supposing::default()
        };
        self.adjacency_supposing(dname, dpos, supposing, detail)
    }

    /// [`Game::district_adjacency_assuming`], where a plot that nobody owns yet
    /// is judged for `settler`, who would found there.
    pub(super) fn district_adjacency_for_settler(
        &self,
        dname: Name,
        dpos: Pos,
        plan: PlanAssumption,
        detail: Option<&mut Vec<AdjacencySource>>,
        settler: usize,
    ) -> Yields {
        let supposing = Supposing {
            plan,
            settler: Some(settler),
            ..Supposing::default()
        };
        self.adjacency_supposing(dname, dpos, supposing, detail)
    }

    /// Base adjacency of a placed district, excluding the final percentage
    /// doubling/bonus card (`adjacency_bonus`): what Rationalism, Free Market,
    /// Grand Opera and Simultaneum check.
    pub(in crate::game) fn district_base_adjacency(&self, dname: Name, dpos: Pos) -> Yields {
        let supposing = Supposing {
            before_shares: true,
            ..Supposing::default()
        };
        self.adjacency_supposing(dname, dpos, supposing, None)
    }

    /// EXPERIMENT: the same by its older name.
    pub(super) fn exp_points(&self, district: Name, pos: Pos, settler: usize, bare: &Tile) -> f64 {
        self.points_before_cards(district, pos, settler, bare)
    }

    /// What the neighbours pay `district` at `pos` before any card, with
    /// foundations counted, for `settler` and with `bare` in the place of one tile.
    pub(super) fn points_before_cards(
        &self,
        district: Name,
        pos: Pos,
        settler: usize,
        bare: &Tile,
    ) -> f64 {
        let supposing = Supposing {
            plan: PlanAssumption {
                city_center: None,
                foundations: true,
            },
            settler: Some(settler),
            placed: Some(bare),
            before_shares: true,
        };
        self.adjacency_supposing(district, pos, supposing, None)
            .total()
    }

    fn adjacency_supposing(
        &self,
        dname: Name,
        dpos: Pos,
        supposing: Supposing,
        detail: Option<&mut Vec<AdjacencySource>>,
    ) -> Yields {
        let tables = AdjacencyTables::get(&self.rules);
        let district = &tables.districts[dname];
        let Some(index) = self.map.tiles.index_of(dpos) else {
            return Yields::default();
        };
        if district.rows.is_empty() {
            return Yields::default();
        }
        let plot = &self.map.tiles.values().as_slice()[index];
        let city = plot.owner_city.and_then(|city| self.cities.get(&city));
        let payee = match (city, supposing.settler) {
            (Some(city), _) => Payee::City(city),
            (None, Some(pid)) => Payee::Settler(pid),
            (None, None) => Payee::Nobody,
        };
        let neighbors = self.neighbors_at(index).map(|(tile, city)| {
            let placed = supposing.placed.filter(|it| it.pos == tile.pos);
            (placed.unwrap_or(tile), city)
        });
        let look = Look::new(self, &tables.kinds, payee.pid(), supposing.plan);
        let mut earned = Earned::new(detail);
        let around = look.around(plot, neighbors);
        self.earn_adjacency(district, plot, payee, &around, &mut earned);
        if let Some(city) = city.filter(|_| !supposing.before_shares) {
            self.earn_shares(city, district, &mut earned);
        }
        earned.total
    }

    /// What the neighbours pay a district of `city` at `plot`, or of nobody's,
    /// as it stands. The Dockyard's Gold abroad is a change to the district's base
    /// (`EFFECT_ADJUST_DISTRICT_BASE_YIELD_CHANGE`), which the library adds to the
    /// adjacency before the shares are taken (`4e4288`).
    #[inline]
    pub(in crate::game) fn standing_adjacency(
        &self,
        district: &DistrictPay,
        plot: &Tile,
        city: Option<&City>,
        around: &Surroundings,
    ) -> Yields {
        let mut earned = Earned::default();
        let payee = city.map_or(Payee::Nobody, Payee::City);
        self.earn_adjacency(district, plot, payee, around, &mut earned);
        // EXPERIMENT: two points more for every Campus, Industrial Zone, or Commercial Hub
        // and Harbor, each by a coin of its own. All districts at once won 17.8 of 100.
        if let (Some(city), Some(family)) = (city, district.family) {
            let coin = match family {
                AdjacencyFamily::Campus => "exp_points_campus",
                AdjacencyFamily::IndustrialZone => "exp_points_zone",
                AdjacencyFamily::CommercialHub | AdjacencyFamily::Harbor => "exp_points_gold",
                _ => "exp_points",
            };
            if self.players[city.owner].counters.contains_key(coin) {
                earned.pay("gift", 1, family.earns(2.0), family.earns(2.0));
            }
            let counted = self.exp_counted_points(city.owner, family);
            if counted > 0.0 {
                earned.pay("belief", 1, family.earns(counted), family.earns(counted));
            }
        }
        if let Some(city) = city {
            // The row asks about the city: the Dockyard's own tile is water,
            // which no continent holds.
            let gold = district.foreign_continent_gold;
            if gold != 0.0 && self.on_foreign_continent(city.owner, city.pos) {
                earned.total.gold += gold;
            }
            self.earn_shares(city, district, &mut earned);
        }
        earned.total
    }

    /// EXPERIMENT: points a seat counts for a Campus, or for a Commercial Hub and a
    /// Harbor, on its planning copy alone. The game itself pays none of them, so what they
    /// win comes from building more of these districts, and sooner.
    fn exp_counted_points(&self, pid: usize, family: AdjacencyFamily) -> f64 {
        if self.zone_layout_for != Some(pid) {
            return 0.0;
        }
        let held = |coin: &str| self.players[pid].counters.contains_key(coin);
        match family {
            AdjacencyFamily::Campus if held("exp_count_campus") => {
                2.0 + 2.0 * f64::from(u8::from(held("exp_count_campus_more")))
            }
            AdjacencyFamily::CommercialHub | AdjacencyFamily::Harbor if held("exp_count_gold") => {
                2.0
            }
            _ => 0.0,
        }
    }

    /// What `district` earns before the cards and Governors that pay a share of
    /// it again ([`Game::earn_shares`]).
    #[inline]
    fn earn_adjacency(
        &self,
        district: &DistrictPay,
        plot: &Tile,
        payee: Payee,
        around: &Surroundings,
        earned: &mut Earned,
    ) {
        let exclude_river = payee
            .pid()
            .is_some_and(|pid| LeaderAdjacency::excludes_river_gold(self, pid, district.family));
        earned.rows(&district.rows, around, exclude_river);
        let (Some(family), Some(pid)) = (district.family, payee.pid()) else {
            return;
        };
        if let Some(rule) = self.leader_adjacency(pid, family) {
            earned.leader(rule, family, around);
        }
        if let Some(points) = self.appeal_adjacency(pid, family, plot.pos) {
            earned.pay("appeal", 1, points, points);
        }
        if let Payee::City(city) = payee {
            self.earn_from_empire(city, family, around, earned);
        }
    }

    /// What Gaul's Mines, a Wonder and a pantheon pay for the neighbours of one
    /// of the city's districts.
    #[inline]
    fn earn_from_empire(
        &self,
        city: &City,
        family: AdjacencyFamily,
        around: &Surroundings,
        earned: &mut Earned,
    ) {
        use AdjacencyFamily::{CommercialHub, HolySite, IndustrialZone, TheaterSquare};
        let player = &self.players[city.owner];
        let mines = around.count(Kinds::ANY_MINE);
        let minor = (mines as f64 * GAUL_MINE).trunc();
        if minor > 0.0 && player.civ == "Gaul" {
            let paid = family.earns(minor);
            earned.pay("gaul_mine", mines, paid, paid);
        }
        let mountains = around.count(Kinds::MOUNTAIN);
        if mountains > 0 && matches!(family, CommercialHub | IndustrialZone | TheaterSquare) {
            let effect = crate::name!("mountain_commercial_industrial_theater_adjacency");
            if self.empire_wonder_effect(city.owner, effect) > 0.0 {
                let paid = family.earns(mountains as f64);
                earned.pay("wonder_mountain", mountains, paid, paid);
            }
        }
        if family != HolySite {
            return;
        }
        if let Some(pantheon) = &player.pantheon {
            let tables = AdjacencyTables::get(&self.rules);
            if let Some(rows) = tables.pantheons.get(pantheon.as_str()) {
                earned.rows(rows, around, false);
            }
        }
        let forests = around.count(Kinds::FOREST);
        if forests > 0 {
            let each = self.city_building_effect(city, crate::name!("holy_site_woods_adjacency"));
            let paid = family.earns(forests as f64 * each);
            if paid != Yields::default() {
                earned.pay("building_woods", forests, paid, paid);
            }
        }
    }

    /// The policy cards, the Governor and the city-state that pay a share of
    /// what a district of `city` earns again.
    #[inline]
    fn earn_shares(&self, city: &City, district: &DistrictPay, earned: &mut Earned) {
        use AdjacencyFamily::{CommercialHub, Harbor, TheaterSquare};
        let Some(family) = district.family else {
            return;
        };
        // Nothing times anything is nothing, but whoever traces the cards wants
        // to know which were asked.
        if earned.total == Yields::default() && !self.query_memo.policy_reads_on.get() {
            return;
        }
        let pid = city.owner;
        let player = &self.players[pid];
        let mut percent = self.policy_effect(pid, family.card_effect());
        if matches!(family, CommercialHub | Harbor) {
            let effect = crate::name!("commercial_harbor_adjacency_pct");
            percent += self.governor_effect(pid, city.id, effect);
        }
        if family == TheaterSquare
            && !player.alliances.is_empty()
            && self.grants_city_state_unique_bonus(pid, "Vilnius")
        {
            percent += 50.0 * self.highest_active_alliance_level(pid) as f64;
        }
        if percent != 0.0 {
            earned.percent(percent);
        }
    }
}

#[cfg(test)]
#[path = "league_tests.rs"]
mod league_tests;

#[cfg(test)]
#[path = "owned_adjacency_tests.rs"]
mod owned_adjacency_tests;

#[cfg(test)]
#[path = "resource_sight_tests.rs"]
mod resource_sight_tests;
