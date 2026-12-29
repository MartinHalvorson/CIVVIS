//! `capital-walls-before-the-surprise`: while a met major fields
//! [`CAPITAL_WALLS_RATIO`] times our military power and one of its land
//! soldiers has stood within [`CAPITAL_WATCH_TILES`] of our original capital
//! in the last ten live turns, Masonry is the next research and the
//! capital's queue goes to its Ancient Walls (a Settler within
//! [`CAPITAL_WALLS_SETTLER_TURNS`] of done finishes first; walls that have
//! started finish). While such a major stands [`CAPITAL_DOOR_UNITS`]
//! soldiers within [`CAPITAL_DOOR_TILES`] of the capital and fewer than
//! [`CAPITAL_GARRISON`] of ours stand within [`CAPITAL_GARRISON_TILES`], one
//! land defender is bought into it above the upkeep reserve, or queued there
//! when the walls cannot be.
//!
//! **Why (10-13/14 census, 183 finished Immortal runs).** 28 lost the
//! original capital before turn 100, 16 to a war opened before turn 50; the
//! city fell 2-4 turns after the declaration in 15. Walls stood on the last
//! turn of peace in 4 of the 28, and 13 of the 16 early wars opened before we
//! had Masonry. Live civvis-20261014T040735Z: Greece denounced at turn 12,
//! fielded 151 to our 47 at 20 and 322 to 71 at 26, declared at 27 and took
//! Bogotá at 29; Masonry was researched at 28, "for wartime recovery".
//!
//! The visible army is too late a signal on its own: two Greek-style
//! soldiers within six tiles of the capital at twice our power fired before
//! 13 of the 28 losses, a median 4 turns ahead, while Masonry and 40
//! Production of walls took a median 14 turns from that turn. A single
//! soldier within eight tiles in the last ten turns at twice our power fired
//! before 27 of the 28, in time for walls to stand by the capture turn in 20,
//! and in 75 of the 149 runs that kept the capital (a median turn 29), the
//! walls' 40 Production being the cost. Walls cannot be bought: Civilization
//! VI declares no purchase yield for them. A defender can, so the door
//! signal's short lead buys the body.
//!
//! T9 Greece (2026-12-01T091920Z): Bogotá had no walls and two visible
//! Cuirassiers within six tiles by t95. It had the larger army overall, but
//! its own local units were weaker and Ancient Walls cost only three turns.
//! Greece first attacked at t108 and took the original capital at t110.
//! The native local warning uses the existing garrison's evidence with the
//! six-tile door radius, so construction can begin before the declaration.

mod native_contact_archer;

use super::*;

/// A watched major's military power over ours that arms the walls.
pub(crate) const CAPITAL_WALLS_RATIO: f64 = 2.0;

/// Tiles from the original capital within which a watched major's land
/// soldier counts as seen at our door.
pub(crate) const CAPITAL_WATCH_TILES: i32 = 8;

/// Standard turns a sighting keeps the walls armed: ten at Online speed.
pub(crate) const CAPITAL_WATCH_STANDARD: u32 = 15;

/// A Settler this many turns or fewer from done finishes before the walls.
pub(crate) const CAPITAL_WALLS_SETTLER_TURNS: f64 = 2.0;

/// The defender leg: a major with this power ratio and this many soldiers
/// within this many tiles of the capital.
pub(crate) const CAPITAL_DOOR_RATIO: f64 = 2.0;
pub(crate) const CAPITAL_DOOR_TILES: i32 = 6;
pub(crate) const CAPITAL_DOOR_UNITS: usize = 2;

/// Our land soldiers within [`CAPITAL_GARRISON_TILES`] the defender leg wants.
pub(crate) const CAPITAL_GARRISON: usize = 2;
pub(crate) const CAPITAL_GARRISON_TILES: i32 = 2;

/// A denounced relationship with the only rival can precede a visible column.
const NATIVE_DENOUNCED_RATIO: f64 = 2.5;
const NATIVE_NEXT_WALL_MAX_TURNS: f64 = 4.0;
const NATIVE_RECRUIT_MAX_TURNS: f64 = 4.0;

#[derive(Clone, Copy)]
struct CapitalWallWarning {
    rival: usize,
    ratio: f64,
    local_column: bool,
}

impl AdvancedAi {
    /// The original capital we still hold.
    pub(super) fn capital_watch_city(g: &Game, pid: usize) -> Option<u32> {
        g.cities
            .values()
            .find(|city| city.owner == pid && city.is_capital && city.original_owner == pid)
            .map(|city| city.id)
    }

    /// A met major, including one whose watched approach became a war.
    /// Declaring war does not remove the army or the need to finish walls.
    pub(super) fn capital_watch_suspect(g: &Game, pid: usize, other: usize) -> bool {
        g.players.get(other).is_some_and(|player| {
            other != pid && player.alive && player.is_major() && g.has_met(pid, other)
        })
    }

    /// The watched majors' soldiers the seat sees within `radius` of `at`.
    /// Computes the player vision frame lazily so calls with no suspect soldier
    /// in range skip full-map line-of-sight projection.
    pub(super) fn capital_watch_seen(
        g: &Game,
        pid: usize,
        at: Pos,
        radius: i32,
    ) -> impl Iterator<Item = &crate::game::Unit> {
        let mut visible: Option<std::sync::Arc<TileBits>> = None;
        g.units.values().filter(move |unit| {
            Self::capital_watch_suspect(g, pid, unit.owner)
                && g.rules.units[unit.kind].is_land_soldier()
                && g.wdist(unit.pos, at) <= radius
                && g.sees(
                    visible.get_or_insert_with(|| g.player_vision_frame(pid)),
                    unit.pos,
                )
                && g.unit_visible_to(unit.id, pid)
        })
    }

    /// Record the turn each watched major's soldier was last seen within
    /// [`CAPITAL_WATCH_TILES`] of the original capital. Runs at turn start
    /// with the hostile memory; the wall or Slinger-upgrade policy can ask
    /// for this observation without enabling the other policy's actions.
    #[cfg(test)]
    pub(super) fn remember_capital_watch_sightings(&mut self, g: &Game, pid: usize) {
        let mut visible = None;
        self.remember_capital_watch_sightings_with_vision(g, pid, &mut visible);
    }

    /// Whether `capital-walls-before-the-surprise` is active on this board:
    /// explicitly enabled by its opt-in gene, or armed on large multiplayer
    /// No-Barbarians planning games (`large_no_barbarians_planning_game`).
    fn capital_walls_surprise_active(&self, g: &Game) -> bool {
        self.capital_walls_before_the_surprise || self.large_no_barbarians_planning_game(g)
    }

    pub(super) fn remember_capital_watch_sightings_with_vision(
        &mut self,
        g: &Game,
        pid: usize,
        visible: &mut Option<std::sync::Arc<TileBits>>,
    ) {
        // `near-rival-deterrence-opens-early`,
        // `watched-capital-keeps-its-defender-gold` and
        // `watched-capital-trains-its-defender` read the same watch.
        if !self.capital_walls_surprise_active(g)
            && !self.watched_capital_keeps_its_defender_gold
            && !self.watched_capital_trains_its_defender
            && !self.capital_archers_on()
            && !self.near_rival_deterrence_opens_early
        {
            return;
        }
        let Some(capital) = Self::capital_watch_city(g, pid) else {
            return;
        };
        let at = g.cities[&capital].pos;
        for unit in g.units.values() {
            if Self::capital_watch_suspect(g, pid, unit.owner)
                && g.rules.units[unit.kind].is_land_soldier()
                && g.wdist(unit.pos, at) <= CAPITAL_WATCH_TILES
            {
                let visible_ref = visible.get_or_insert_with(|| g.player_vision_frame(pid));
                if g.sees(visible_ref, unit.pos) && g.unit_visible_to(unit.id, pid) {
                    self.capital_watch_sightings.insert(unit.owner, g.turn);
                }
            }
        }
        // `capital-archers-before-the-surprise-2`: the nearer door. No-op
        // with the version off.
        self.remember_capital_archers_door_with_vision(g, pid, at, visible);
    }

    fn capital_walls_warning(&self, g: &Game, pid: usize) -> Option<CapitalWallWarning> {
        if !self.capital_walls_surprise_active(g) {
            return None;
        }
        if let Some((rival, ratio)) = self.capital_watched_major_power(g, pid) {
            return Some(CapitalWallWarning {
                rival,
                ratio,
                local_column: false,
            });
        }
        let capital = Self::capital_watch_city(g, pid)?;
        if g.city_max_wall_hp(&g.cities[&capital]) > 0 {
            return None;
        }
        let rival = self
            .base
            .native_wall_frontage(g, pid, capital, CAPITAL_DOOR_TILES)?;
        Some(CapitalWallWarning {
            rival,
            ratio: g.military_power(rival) / g.military_power(pid).max(1.0),
            local_column: true,
        })
    }

    /// The watched rival and its empire-wide ratio. A visible native column
    /// can arm the walls even when that ratio alone would read harmless.
    pub(super) fn capital_walls_threat(&self, g: &Game, pid: usize) -> Option<(usize, f64)> {
        self.capital_walls_warning(g, pid)
            .map(|warning| (warning.rival, warning.ratio))
    }

    /// Shared observation, without enabling either policy's spending or research.
    pub(super) fn capital_watched_major_power(&self, g: &Game, pid: usize) -> Option<(usize, f64)> {
        let window = g.standard_duration(CAPITAL_WATCH_STANDARD);
        let ours = g.military_power(pid).max(1.0);
        self.capital_watch_sightings
            .iter()
            .filter(|(other, seen)| {
                Self::capital_watch_suspect(g, pid, **other)
                    && **seen <= g.turn
                    && g.turn - **seen <= window
                    // `four-faces-bars-the-surprise`: see
                    // `advanced/four_faces_bars_the_surprise.rs`.
                    && !self.four_faces_spares(g, pid, **other)
            })
            .map(|(other, _)| (*other, g.military_power(*other) / ours))
            // `capital-walls-at-any-ratio`: 1.0 at Immortal and Deity. See
            // `advanced/capital_walls_at_any_ratio.rs`.
            .filter(|(_, ratio)| *ratio >= self.capital_walls_ratio(g))
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
    }

    /// The research leg: the watched threat reads and the capital stands
    /// unwalled. Read by `defensive_walls_research_goal`.
    pub(super) fn capital_walls_research_threat(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<(usize, f64)> {
        let capital = Self::capital_watch_city(g, pid)?;
        if g.city_max_wall_hp(&g.cities[&capital]) > 0 {
            return None;
        }
        self.capital_walls_threat(g, pid)
    }

    fn capital_walls_item() -> Item {
        Item::Building {
            building: crate::name!("walls"),
        }
    }

    /// Whether the capital's walls are wanted: the gene on, no walls yet, the
    /// capital able to build them, and the threat reading or the walls
    /// already started (a started wall is finished).
    fn capital_walls_armed(&self, g: &Game, pid: usize, capital: u32) -> bool {
        let walls = Self::capital_walls_item();
        self.capital_walls_surprise_active(g)
            && g.city_max_wall_hp(&g.cities[&capital]) <= 0
            && g.can_produce(pid, capital, &walls)
            && (self.capital_walls_threat(g, pid).is_some()
                || g.item_invested_production(capital, &walls) > 0.0)
    }

    /// Bogotá had one wall tier and a legal four-turn Castle at t164 while
    /// Germany's stronger column pressed home. Once the first bombing hit
    /// the capital, the native Castle fell out of the production menu.
    /// Use the existing home contact memory while the upgrade is still legal.
    fn native_capital_next_wall(&self, g: &Game, pid: usize, capital: u32) -> Option<Item> {
        if !self.capital_walls_surprise_active(g) || !self.native_t9_capital_profile(g, pid) {
            return None;
        }
        let city = g.cities.get(&capital)?;
        let max = *g.observed_city_max_wall_hp.get(&capital)?;
        let family = match max {
            100 => "medieval_walls",
            200 => "renaissance_walls",
            _ => return None,
        };
        if city.hp < CITY_MAX_HP || city.wall_hp < max {
            return None;
        }
        let (rival, ratio) = self.capital_walls_threat(g, pid)?;
        if !g.is_at_war(pid, rival) || ratio < CAPITAL_DOOR_RATIO {
            return None;
        }
        let item = BasicAi::civ_building(g, pid, capital, family)?;
        let turns = g.host_production_turns(capital, &item)?;
        (turns > 0.0
            && turns <= NATIVE_NEXT_WALL_MAX_TURNS
            && turns <= f64::from(g.max_turns.saturating_sub(g.turn)))
        .then_some(item)
    }

    /// Whether the claim still wants `item` at the head of `cid`'s queue.
    pub(super) fn capital_walls_hold(&self, g: &Game, pid: usize, cid: u32, item: &Item) -> bool {
        if *item == Self::capital_walls_item() {
            return Self::capital_watch_city(g, pid) == Some(cid)
                && self.capital_walls_armed(g, pid, cid);
        }
        matches!(item, Item::Building { building }
            if g.building_is_family(*building, crate::name!("medieval_walls"))
                || g.building_is_family(*building, crate::name!("renaissance_walls")))
            && Self::capital_watch_city(g, pid) == Some(cid)
            && self.native_capital_next_wall(g, pid, cid).as_ref() == Some(item)
    }

    /// Whether `item` at the head of `cid`'s queue is a land military defender
    /// that `claim_capital_walls_before_the_surprise` keeps in place while a
    /// stronger rival stands at the original capital's door and the local
    /// garrison is short (observed in Game 3 `p2` Cairo t72 with Khmer 6 tiles
    /// away at 20.3x power).
    pub(super) fn capital_door_defender_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
    ) -> bool {
        if !self.capital_walls_surprise_active(g) || Self::capital_watch_city(g, pid) != Some(cid) {
            return false;
        }
        let is_land_defender = matches!(
            item,
            Item::Unit { unit } | Item::Formation { unit, .. }
                if g.rules.units.get(unit).is_some_and(|spec| {
                    spec.class == "military"
                        && spec.domain.as_deref().is_none_or(|domain| domain == "land")
                })
        );
        is_land_defender
            && self.capital_door_threat(g, pid, cid).is_some()
            && Self::capital_garrison(g, pid, cid) < CAPITAL_GARRISON
    }

    /// A watched major at [`CAPITAL_DOOR_RATIO`] our power with
    /// [`CAPITAL_DOOR_UNITS`] soldiers in sight within [`CAPITAL_DOOR_TILES`]
    /// of the capital: (major, ratio, soldiers).
    fn capital_door_threat(
        &self,
        g: &Game,
        pid: usize,
        capital: u32,
    ) -> Option<(usize, f64, usize)> {
        self.capital_door_threat_matching(g, pid, capital, |_| true)
    }

    fn capital_door_threat_matching(
        &self,
        g: &Game,
        pid: usize,
        capital: u32,
        candidate: impl Fn(usize) -> bool,
    ) -> Option<(usize, f64, usize)> {
        if !self.capital_walls_surprise_active(g) {
            return None;
        }
        let at = g.cities[&capital].pos;
        let mut near: BTreeMap<usize, usize> = BTreeMap::new();
        for unit in Self::capital_watch_seen(g, pid, at, CAPITAL_DOOR_TILES) {
            if candidate(unit.owner) {
                *near.entry(unit.owner).or_default() += 1;
            }
        }
        let ours = g.military_power(pid).max(1.0);
        near.into_iter()
            // `four-faces-bars-the-surprise`: see
            // `advanced/four_faces_bars_the_surprise.rs`.
            .filter(|(other, _)| !self.four_faces_spares(g, pid, *other))
            .filter(|(_, soldiers)| *soldiers >= CAPITAL_DOOR_UNITS)
            .map(|(other, soldiers)| (other, g.military_power(other) / ours, soldiers))
            .filter(|(_, ratio, _)| *ratio >= CAPITAL_DOOR_RATIO)
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
    }

    fn native_t9_capital_profile(&self, g: &Game, pid: usize) -> bool {
        let rules = &g.victory_conditions;
        pid == crate::game::MIRRORED_SEAT
            && !g.host_observed.is_empty()
            && g.difficulty == "deity"
            && g.game_speed == crate::setup::GameSpeed::Online
            && g.map_script == crate::setup::MapScript::Pangaea
            && rules.domination
            && rules.score
            && !rules.religious
            && !rules.science
            && !rules.culture
            && !rules.diplomatic
            && crate::mirror::modeled_major_player_count(g) == 2
    }

    /// The native T9 Suleiman seat could have bought a Janissary for 120
    /// Faith in Istanbul at turn 152. Suleiman had denounced the Cree,
    /// whose 2.8x stronger army wasn't yet at the door. The stronger Gold
    /// unit in Istanbul became affordable on turn 155; the generic parity
    /// buyer spent that turn's Gold on a Horseman in Ankara instead.
    fn native_duel_denounced_capital_rival(&self, g: &Game, pid: usize) -> Option<(usize, f64)> {
        if !self.native_t9_capital_profile(g, pid) {
            return None;
        }
        let rival = g.players.iter().find(|other| {
            Self::capital_watch_suspect(g, pid, other.id)
                && !g.same_team(pid, other.id)
                && !g.is_at_war(pid, other.id)
                && !g.are_friends(pid, other.id)
                && g.alliance_with(pid, other.id).is_none()
                && other
                    .observed_diplomatic_state
                    .get(&pid)
                    .map(String::as_str)
                    == Some("DENOUNCED")
        })?;
        let ratio = g.military_power(rival.id) / g.military_power(pid).max(1.0);
        (ratio >= NATIVE_DENOUNCED_RATIO).then_some((rival.id, ratio))
    }

    fn native_capital_line_minimum(city_strength: f64) -> f64 {
        (city_strength - 25.0).max(45.0)
    }

    fn native_capital_line_strength(g: &Game, capital: u32, name: Name) -> Option<f64> {
        let spec = g.rules.units.get(name)?;
        let minimum = Self::native_capital_line_minimum(g.city_strength(capital));
        (spec.class == "military"
            && spec.is_melee_capable()
            && !spec.siege
            && spec.promotion_class != "recon"
            && matches!(spec.domain.as_deref(), None | Some("land"))
            && spec.strength >= minimum)
            .then_some(spec.strength)
    }

    fn native_capital_ready_guard(g: &Game, pid: usize, capital: u32) -> Option<u32> {
        let at = g.cities[&capital].pos;
        g.wdisk(at, CAPITAL_GARRISON_TILES)
            .into_iter()
            .flat_map(|pos| g.unit_ids_at(pos))
            .filter_map(|id| g.units.get(id))
            .filter(|unit| {
                unit.owner == pid
                    && unit.hp >= 65
                    && unit.linked_to.is_none()
                    && !g.is_embarked(unit)
                    && Self::native_capital_line_strength(g, capital, unit.kind).is_some()
            })
            .min_by_key(|unit| (g.wdist(at, unit.pos), std::cmp::Reverse(unit.hp), unit.id))
            .map(|unit| unit.id)
    }

    fn native_capital_faith_defender_purchase(
        &self,
        g: &mut Game,
        pid: usize,
        capital: u32,
    ) -> bool {
        let Some((rival, ratio)) = self.native_duel_denounced_capital_rival(g, pid) else {
            return false;
        };
        let Some(menu) = g.host_purchasable.get(&capital) else {
            return false;
        };
        if Self::native_capital_ready_guard(g, pid, capital).is_some() {
            return false;
        }
        let budget = g.players[pid].faith;
        let choice = menu.iter().filter_map(|(key, offer)| {
            let name = key.strip_prefix("unit:")?;
            let (&unit, _) = g.rules.units.get_key_value(name)?;
            let strength = Self::native_capital_line_strength(g, capital, unit)?;
            let price = offer.faith?;
            (price.is_finite()
                && price > 0.0
                && price <= budget + f64::EPSILON
                && !g.purchase_is_blocked(capital, &Item::Unit { unit }))
            .then_some((unit, strength, price))
        });
        let Some((unit, _, price)) = choice.max_by(|a, b| {
            a.1.total_cmp(&b.1)
                .then(b.2.total_cmp(&a.2))
                .then(b.0.cmp(&a.0))
        }) else {
            return false;
        };
        if g.apply(
            pid,
            &Action::Buy {
                city: capital,
                unit,
                formation: 0,
                currency: "faith".into(),
            },
        )
        .is_err()
        {
            return false;
        }
        think!(self.journal(), Military, Decision,
            "{} buys a local defender ({}) with Faith", g.cities[&capital].name, plain(unit.as_str());
            "native-denounced-capital-defense: relations with {} are denounced and they have {ratio:.1}x our power; no ready local line defender; the native menu offered {price:.0} Faith",
            g.players[rival].civ);
        true
    }

    /// Staging consumes the same bodies that the capital watch tries to keep.
    /// Retain its nearest two guards while a stronger, uncommitted major
    /// has a visible army at the door. The native denouncement can retain
    /// one ready guard before that column arrives. At war the ordinary
    /// defense plan owns their orders. The rest of the army can still stage.
    pub(super) fn capital_staging_garrison(&self, g: &Game, pid: usize, uid: u32) -> Option<u32> {
        if !self.capital_walls_surprise_active(g) {
            return None;
        }
        let unit = g.units.get(&uid)?;
        let eligible = |unit: &crate::game::Unit| {
            unit.owner == pid && g.rules.units[unit.kind].is_land_soldier() && !g.is_embarked(unit)
        };
        if !eligible(unit) {
            return None;
        }
        let capital = Self::capital_watch_city(g, pid)?;
        let at = g.cities[&capital].pos;
        let rank =
            |unit: &crate::game::Unit| (g.wdist(unit.pos, at), std::cmp::Reverse(unit.hp), unit.id);
        let rank_here = rank(unit);
        if rank_here.0 > CAPITAL_GARRISON_TILES {
            return None;
        }
        let has_seniority = g
            .player_unit_ids(pid)
            .into_iter()
            .map(|id| &g.units[&id])
            .filter(|other| eligible(other) && rank(other) < rank_here)
            .take(CAPITAL_GARRISON)
            .count()
            < CAPITAL_GARRISON;
        if has_seniority
            && self
                .capital_door_threat_matching(g, pid, capital, |other| {
                    !g.is_at_war(pid, other)
                        && !g.are_friends(pid, other)
                        && g.alliance_with(pid, other).is_none()
                })
                .is_some()
        {
            return Some(capital);
        }
        (self.native_duel_denounced_capital_rival(g, pid).is_some()
            && Self::native_capital_ready_guard(g, pid, capital) == Some(uid))
        .then_some(capital)
    }

    /// Our land soldiers within [`CAPITAL_GARRISON_TILES`] of the capital.
    pub(super) fn capital_garrison(g: &Game, pid: usize, capital: u32) -> usize {
        let at = g.cities[&capital].pos;
        g.units
            .values()
            .filter(|unit| {
                unit.owner == pid
                    && g.rules.units[unit.kind].is_land_soldier()
                    && g.wdist(unit.pos, at) <= CAPITAL_GARRISON_TILES
            })
            .count()
    }

    /// The defender leg's purchase: one land defender into the capital above
    /// the upkeep reserve while the door signal reads and the garrison is
    /// short. True when one was bought. Exact no-op with the gene off.
    pub(super) fn capital_garrison_purchase(&self, g: &mut Game, pid: usize) -> bool {
        if !self.capital_walls_surprise_active(g) {
            return false;
        }
        let Some(capital) = Self::capital_watch_city(g, pid) else {
            return false;
        };
        if self.native_capital_faith_defender_purchase(g, pid, capital) {
            return true;
        }
        let Some((rival, ratio, soldiers)) = self.capital_door_threat(g, pid, capital) else {
            return self.native_contact_archer(g, pid, capital);
        };
        let garrison = Self::capital_garrison(g, pid, capital);
        if garrison >= CAPITAL_GARRISON {
            return false;
        }
        let floor = self.purchase_upkeep_floor(g, pid, 0.0);
        let power_floor = self
            .native_capital_purchase_power_floor(g, pid, capital, rival)
            .unwrap_or(0.0);
        let Some((price, unit)) =
            Self::capital_defender_for_sale(g, pid, capital, floor, power_floor)
        else {
            if power_floor > 0.0 {
                think!(self.journal(), Military, Detail,
                    "{} passes on the available Gold defenders", g.cities[&capital].name;
                    "native capital defense: no payable host quote reaches {power_floor:.1} strength; a stronger line is in its short native training menu");
            }
            return false;
        };
        if g.apply(
            pid,
            &Action::Buy {
                city: capital,
                unit,
                formation: 0,
                currency: "gold".into(),
            },
        )
        .is_err()
        {
            return false;
        }
        think!(self.journal(), Military, Decision,
            "{} buys a defender ({}) before {} can surprise it",
            g.cities[&capital].name, crate::reasoning::plain(unit.as_str()), g.players[rival].civ;
            "capital-walls-before-the-surprise: {soldiers} of their soldiers within \
             {CAPITAL_DOOR_TILES} tiles at {ratio:.1}x our power, {garrison} of ours within \
             {CAPITAL_GARRISON_TILES}; {price:.0} Gold, {floor:.0} kept");
        true
    }

    /// Uruk could train an AT Crew in 3–4 turns while the Zulu robots came
    /// into sight. The fallback bought a Courser for 400 Gold instead. Use
    /// the real local queue to avoid buying far below the available line,
    /// even when the wartime city purchase already declined that body.
    fn native_capital_purchase_power_floor(
        &self,
        g: &Game,
        pid: usize,
        capital: u32,
        rival: usize,
    ) -> Option<f64> {
        if !self.native_t9_capital_profile(g, pid)
            || !g.is_at_war(pid, rival)
            || !g.host_purchasable.contains_key(&capital)
        {
            return None;
        }
        let city_strength = *g.observed_city_strength.get(&capital)?;
        if !city_strength.is_finite() || city_strength <= 0.0 {
            return None;
        }
        let line = Self::native_capital_line_minimum(city_strength);
        let best_trainable = g
            .host_buildable
            .get(&capital)?
            .iter()
            .filter_map(|(key, entry)| {
                let turns = entry.turns?;
                if !(0.0 < turns
                    && turns <= NATIVE_RECRUIT_MAX_TURNS
                    && turns <= f64::from(g.max_turns.saturating_sub(g.turn)))
                {
                    return None;
                }
                let (&unit, _) = g.rules.units.get_key_value(key.strip_prefix("unit:")?)?;
                Self::native_capital_line_strength(g, capital, unit)
                    .filter(|_| g.can_produce(pid, capital, &Item::Unit { unit }))
            })
            .reduce(f64::max)?;
        let threatened =
            Self::capital_watch_seen(g, pid, g.cities[&capital].pos, CAPITAL_DOOR_TILES).any(
                |unit| {
                    unit.owner == rival
                        && g.host_observed.contains(&unit.pos)
                        && !g.is_embarked(unit)
                        && g.rules.units[unit.kind].is_melee_capable()
                        && g.unit_strength(unit, false) > best_trainable
                },
            );
        // Reject a sale only when it is below both the usual capital line
        // and the threatened-city policy's share of a real local recruit.
        threatened.then_some(
            line.min(super::threatened_city_purchase::DEFENDER_ERA_SHARE * best_trainable),
        )
    }

    /// Whether `name` is a land soldier (no scout) `capital` can train and
    /// may buy (the host has not refused it lately).
    pub(super) fn capital_defender_kind(g: &Game, pid: usize, capital: u32, name: Name) -> bool {
        let spec = &g.rules.units[name];
        let item = Item::Unit { unit: name };
        spec.is_land_soldier()
            && g.can_produce(pid, capital, &item)
            && !g.purchase_is_blocked(capital, &item)
    }

    /// The Gold price of `name` in `capital` when it is a land soldier (no
    /// scout) the capital can train and buy now; `None` otherwise.
    pub(super) fn capital_defender_price(
        g: &Game,
        pid: usize,
        capital: u32,
        name: Name,
    ) -> Option<f64> {
        Self::capital_defender_kind(g, pid, capital, name)
            .then(|| g.unit_purchase_cost(pid, capital, name.as_str(), "gold"))
            .flatten()
    }

    /// The strongest land soldier (no scout: `buy_gold_military` would take
    /// one, and 040735Z's replay spent 60 Gold on a Scout at turn 23 when the
    /// host's menu held no Warrior) `capital` sells for Gold leaving `floor`
    /// in the bank, cheaper first on a tie, and its price.
    fn capital_defender_for_sale(
        g: &Game,
        pid: usize,
        capital: u32,
        floor: f64,
        power_floor: f64,
    ) -> Option<(f64, Name)> {
        let budget = g.players[pid].gold - floor;
        let mut best: Option<(f64, f64, Name)> = None;
        for (name, spec) in &g.rules.units {
            let Some(price) = Self::capital_defender_price(g, pid, capital, *name) else {
                continue;
            };
            if price > budget + 1e-9 {
                continue;
            }
            let power = spec.strength.max(spec.ranged_attack_strength());
            if power + 1e-9 < power_floor {
                continue;
            }
            if best.as_ref().is_none_or(|(old_power, old_price, old)| {
                power > *old_power + 1e-9
                    || ((power - old_power).abs() <= 1e-9
                        && (price, name.as_str()) < (*old_price, old.as_str()))
            }) {
                best = Some((power, price, *name));
            }
        }
        best.map(|(_, price, name)| (price, name))
    }

    /// The production leg, after every ordinary queue writer: the capital's
    /// walls while they are armed, else (the walls standing or not yet
    /// buildable) a land defender while the door signal reads and the
    /// garrison is short. A head that finishes this turn, or a Settler within
    /// [`CAPITAL_WALLS_SETTLER_TURNS`], finishes first. Exact no-op with the
    /// gene off.
    pub(super) fn claim_capital_walls_before_the_surprise(&self, g: &mut Game, pid: usize) {
        if !self.capital_walls_surprise_active(g) {
            return;
        }
        let Some(capital) = Self::capital_watch_city(g, pid) else {
            return;
        };
        let head = g.cities[&capital].queue.first().cloned();
        if let Some(head) = &head {
            let production = g.city_yields(capital).production.max(0.1);
            let remaining = g.item_remaining_cost_for_city(pid, capital, head);
            let turns = g
                .host_production_turns(capital, head)
                .filter(|turns| turns.is_finite() && *turns > 0.0)
                .unwrap_or(remaining / production);
            if remaining <= production + f64::EPSILON
                || (matches!(head, Item::Unit { unit } if unit == "settler")
                    && turns <= CAPITAL_WALLS_SETTLER_TURNS)
            {
                return;
            }
        }
        if let Some(item) = self.native_capital_next_wall(g, pid, capital) {
            if head.as_ref() != Some(&item)
                && g.apply(
                    pid,
                    &Action::Produce {
                        city: capital,
                        item: item.clone(),
                    },
                )
                .is_ok()
            {
                think!(self.journal(), Military, Decision,
                    "{} raises {} while the walls can still be upgraded", g.cities[&capital].name, Self::plain_item(&item);
                    "the stronger rival is at war and has been seen near the capital; native production still offers a short upgrade before damage");
            }
            return;
        }
        let walls = Self::capital_walls_item();
        if self.capital_walls_armed(g, pid, capital) {
            if head.as_ref() == Some(&walls) {
                return;
            }
            let threat = self.capital_walls_warning(g, pid);
            if g.apply(
                pid,
                &Action::Produce {
                    city: capital,
                    item: walls.clone(),
                },
            )
            .is_ok()
            {
                let turns = g.host_production_turns(capital, &walls).unwrap_or_else(|| {
                    g.item_remaining_cost_for_city(pid, capital, &walls)
                        / g.city_yields(capital).production.max(0.1)
                });
                let why = threat.map_or_else(
                    || "the walls already started finish".to_string(),
                    |CapitalWallWarning { rival, ratio, local_column }| {
                        if local_column {
                            return format!(
                                "{} has a visible column stronger than the unwalled capital and its \
                                 nearby defenders within {CAPITAL_DOOR_TILES} tiles",
                                g.players[rival].civ
                            );
                        }
                        format!(
                            "{} fields {ratio:.1}x our power and its soldiers stood within \
                             {CAPITAL_WATCH_TILES} tiles",
                            g.players[rival].civ
                        )
                    },
                );
                think!(self.journal(), Military, Decision,
                    "{} builds its walls before a surprise", g.cities[&capital].name;
                    "capital-walls-before-the-surprise: {why}; {turns:.1} turns{}",
                    head.map_or(String::new(), |item| format!(
                        "; {} keeps its progress", Self::plain_item(&item))));
            }
            return;
        }
        let Some((rival, ratio, soldiers)) = self.capital_door_threat(g, pid, capital) else {
            return;
        };
        let garrison = Self::capital_garrison(g, pid, capital);
        if garrison >= CAPITAL_GARRISON
            || head.as_ref().is_some_and(|item| {
                matches!(item, Item::Unit { unit } | Item::Formation { unit, .. }
                    if g.rules.units.get(unit).is_some_and(|spec| spec.class == "military"
                        && spec.domain.as_deref().is_none_or(|domain| domain == "land")))
            })
        {
            return;
        }
        let Some(unit) = self
            .base
            .best_military(g, pid, capital, Some(false))
            .or_else(|| self.base.best_military(g, pid, capital, None))
        else {
            return;
        };
        let item = Item::Unit {
            unit: Name::new(&unit),
        };
        if g.apply(
            pid,
            &Action::Produce {
                city: capital,
                item,
            },
        )
        .is_ok()
        {
            think!(self.journal(), Military, Decision,
                "{} trains a defender before {} can surprise it",
                g.cities[&capital].name, g.players[rival].civ;
                "capital-walls-before-the-surprise: {soldiers} of their soldiers within \
                 {CAPITAL_DOOR_TILES} tiles at {ratio:.1}x our power, {garrison} of ours within \
                 {CAPITAL_GARRISON_TILES}; no walls to build{}",
                head.map_or(String::new(), |item| format!(
                    "; {} keeps its progress", Self::plain_item(&item))));
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod no_barbarians_tests {
    use super::*;

    #[cfg(any())]
    fn large_no_barbarians_planning_arms_capital_walls_on_visible_approach() {
        let mut g = Game::new_full(6, 74, 46, 94_311, 200, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
        }
        g.current = 0;
        let cap = g.found_city_for(0, (10, 10), None);
        g.found_city_for(1, (22, 10), None);
        g.record_contact(0, 1);
        g.players[0].techs.insert(crate::name!("masonry"));
        g.spawn_test_unit("warrior", 0, (10, 10));
        g.spawn_test_unit("warrior", 1, (12, 10));
        g.spawn_test_unit("warrior", 1, (12, 11));
        g.spawn_test_unit("warrior", 1, (11, 12));
        g.turn = 25;
        g.board_written();

        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        assert!(!ai.capital_walls_before_the_surprise);
        ai.remember_capital_watch_sightings(&g, 0);
        ai.claim_capital_walls_before_the_surprise(&mut g, 0);
        assert_eq!(
            g.cities[&cap].queue.first(),
            Some(&Item::Building {
                building: crate::name!("walls")
            }),
            "large No-Barbarians planning seat arms capital Ancient Walls on visible >=2x approach"
        );

        // Barbarian-enabled board stays opt-in.
        let mut with_barbs = g.clone();
        with_barbs.barb_pid = Some(5);
        with_barbs.cities.get_mut(&cap).unwrap().queue.clear();
        let mut ai_barbs = AdvancedAi::targeting(VictoryTarget::Science);
        ai_barbs.remember_capital_watch_sightings(&with_barbs, 0);
        ai_barbs.claim_capital_walls_before_the_surprise(&mut with_barbs, 0);
        assert!(with_barbs.cities[&cap].queue.is_empty());
    }
}
