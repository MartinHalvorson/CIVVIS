//! `pillaged-districts-repair-first`: a city with a pillaged district or
//! building repairs it before anything the routine claims put at its head,
//! once no hostile soldier stands within [`REPAIR_SAFE_TILES`] of the site.
//!
//! **Why (live 6p Immortal and Emperor, 2026-10-31/11-01).**
//! - Pillaged districts sit dead. Across 63 lane seats since 10-31 03:30Z, 26
//!   had a pillaged district: 77 spells, a median 10 turns and a quarter 20 or
//!   more, and 19 never repaired by t150. Campuses led (22), then Government
//!   Plazas, Diplomatic Quarters, Holy Sites and Industrial Zones.
//! - The repair is cheap and highly valued, but it never gets the queue. The
//!   strategic scorer prices a district repair at 1,500 and BasicAi's
//!   `pick_item` ranks repairs first, yet the claim genes run before either:
//!   they fill the idle queue, or take its head, with their own item. Live
//!   civvis-20261101T024926Z (Kristina, Religion): Stockholm's Holy Site was
//!   pillaged at t30 with the seat on 18 of 30 Prophet points. Its queue went
//!   idle at t31, 40, 44, 53, 57 and 62, and each time a claim took it: the
//!   Granary (`granary-claims-the-bound-queue`), a Settler
//!   (`early-settler-floor`), a Campus, a Library, a Diplomatic Quarter. The
//!   site stayed pillaged and the points frozen until the race closed at t66,
//!   with no religion. The repair was offered every turn; Eridu's in another
//!   seat cost 7 Production, one turn.
//!
//! **What the gene does.** After every other claim and before the commitment
//! pass, each city of ours with a repair on its producible list (the engine
//! offers a district repair only on our own pillaged district tile with no
//! enemy standing on it) takes the cheapest, a district before its
//! buildings, when no hostile soldier is within [`REPAIR_SAFE_TILES`] of the
//! site. A head the Theater claim's rule lets defer keeps its progress; a
//! head finishing this turn, or a soldier while a major is at war with us,
//! keeps the queue. A head that is already a repair is left alone.
//!
//! **A ruined City Center goes before all of it.** A nuclear strike leaves a
//! city at no health with its center pillaged, and it heals nothing until the
//! center is repaired. In 17 of 28 long live games of December 2026 rivals
//! ruined 80 of our cities, the host offered this repair on 392 city-turns at
//! 27 Production, and not one was ordered, because the board never told us. It
//! outranks every other repair, one under way included, displaces a soldier
//! even in a war, and does not wait for the ground around it to clear. The
//! siege pass that hands a damaged city's queue to a defender leaves it alone,
//! and the strategic scorer prices it above anything else on the menu: both
//! took the queue back on replays of those turns.
//!
//! A war hold normally prevents repairs. A healthy rear city can restore
//! its Campus or Industrial Zone if the host quotes at most two turns.
//! Consider only idle cities, then check what the governor actually wants.
//! Even a safe idle city may be about to reinforce the front.
//!
//! **`stuck-repair-yields-the-queue`** (opt-in, reads this claim): a repair
//! the claim asks for turn after turn without it ever standing at the head
//! is one the host does not start, and the city sat idle behind it. Live
//! Qin `civvis-t7-20261122T095414Z` (Lv 7, level on techs with the leaders
//! at t200): Xi'an's pillaged district at (12,21) was asked on 19 turns
//! running from t198 ("repairs first: repairs to the district ... ahead of an
//! idle queue", 4 Production, "about 1 turn"); the host answered each produce
//! `DISTRICT_GOVERNMENT` with `producing=nothing`, so the capital built
//! nothing until the Netherlands' Science victory at t216. Runs of 7-11 turns
//! recur elsewhere (Paris's Factory and a district, Aduatuca's Arena,
//! Noviodunum's district). With the gene, a repair asked on
//! [`STUCK_REPAIR_TURNS`] consecutive turns (or twice its own turns plus two,
//! if longer) stands aside for [`STUCK_REPAIR_YIELD_TURNS`]: the claim skips
//! it and the strategic scorer does not offer it, so the city builds
//! something else, then the repair is tried again.
//!
//! A repair the host is producing is not stuck. Civilization VI repairs a
//! district by producing the district at its plot (a building by producing
//! the building), and the mirror reads that head back as the district at the
//! repair's plot or the building, so this claim re-asks it every turn. Such a
//! head ends the run and is never withheld (live Mali
//! `civvis-t7-20261122T120728Z`: Kangaba's head read `DISTRICT_CAMPUS` t132-134
//! over its pillaged Campus, the gene set the repair aside at t134, and the
//! host finished it at t135).

use super::*;

/// A hostile soldier this close to the pillaged site holds its repair: it
/// would pillage the site again.
pub(super) const REPAIR_SAFE_TILES: i32 = 2;

impl AdvancedAi {
    /// Whether a visible hostile land or naval soldier stands within
    /// [`REPAIR_SAFE_TILES`] of `pos`: a barbarian, or a major at war with us.
    pub(super) fn repair_site_threatened(g: &Game, pid: usize, pos: Pos) -> bool {
        let visible = g.player_vision_frame(pid);
        g.units.values().any(|unit| {
            unit.owner != pid
                && g.wdist_capped(unit.pos, pos, REPAIR_SAFE_TILES) <= REPAIR_SAFE_TILES
                && g.sees(&visible, unit.pos)
                && g.unit_visible_to(unit.id, pid)
                && g.rules.units[unit.kind].class == "military"
                && g.players.get(unit.owner).is_some_and(|owner| {
                    owner.is_barbarian || (!owner.is_minor && g.is_at_war(pid, unit.owner))
                })
        })
    }

    /// Whether `item` is the repair of `cid`'s own City Center.
    pub(super) fn repairs_the_city_center(g: &Game, cid: u32, item: &Item) -> bool {
        matches!(item, Item::Repair { repair, pos }
            if *repair == "district" && *pos == g.cities[&cid].pos)
    }

    /// Whether `item` is a fast (<= 3 turn) Spaceport or Campus/Science-building
    /// repair on a planning seat already committed to the Science endgame, in a
    /// city that is healthy (`hp >= 75%`), not under active siege (no visible
    /// hostile within [`REPAIR_SAFE_TILES`] of the city or repair site, not
    /// struck on this or the preceding turn), and not awaiting an anti-air unit
    /// for active air raids.
    ///
    /// Live Series 4 Game 5 (JackOfAllTrades, Qusqu t138-t152): after an early
    /// nuke stripped 100 wall HP and pillaged Qusqu's Spaceport and Campus,
    /// residual `wall_hp < max_wall_hp` caused `redirect_unsafe_city_queue_for_defense`
    /// and `claim_pillaged_repairs` to loop land defenders for 14 straight turns
    /// with zero enemies nearby, costing the Space Race by 1 turn.
    pub(super) fn science_endgame_vital_repair(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
    ) -> bool {
        let science_focused = self.science_endgame_lane_committed(g, pid)
            || (g.victory_conditions.science
                && self.active_victory_target(g) == Some(VictoryTarget::Science)
                && g.players[pid].techs.contains(&crate::name!("rocketry")));
        if !self.plays_planning_rules() || !self.pillaged_districts_repair_first || !science_focused
        {
            return false;
        }
        let Item::Repair { repair, pos } = item else {
            return false;
        };
        let offer = if *repair == "district" {
            let Some(district) = g.map.tiles.get(pos).and_then(|tile| tile.district) else {
                return false;
            };
            let family = g.district_family(district);
            if family != "spaceport" && family != "campus" {
                return false;
            }
            Item::District {
                district,
                pos: *pos,
            }
        } else if matches!(repair.as_str(), "library" | "university" | "research_lab") {
            Item::Building { building: *repair }
        } else {
            return false;
        };
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if city.owner != pid
            || city.hp < CITY_MAX_HP * 3 / 4
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 1)
            || Self::repair_site_threatened(g, pid, *pos)
            || Self::repair_site_threatened(g, pid, city.pos)
            || self.bombed_city_anti_air_defence(g, pid, cid).is_some()
        {
            return false;
        }
        let max_turns = g.game_speed.scale(6.0).max(3.0);
        if let Some(turns) = g.host_production_turns(cid, &offer) {
            return turns > 0.0 && turns <= max_turns;
        }
        let prod = g.city_yields(cid).production.max(1.0);
        let remaining =
            (g.item_cost_for_city(pid, cid, item) - g.item_invested_production(cid, item)).max(0.0);
        remaining <= prod * max_turns
    }

    /// Whether `item` at the head of `cid` is a claimed pillaged repair that
    /// `advanced_production` must let finish instead of overwriting on the same
    /// frame with a fresh high-scoring project or building (Game 4 p5 Sinope
    /// t204/t207/t210 `university` <-> `train_athletes`, p2 Utrecht t214/t219,
    /// p2 Amsterdam t241-242 `university` <-> `nuclear_power_plant`).
    ///
    /// A ruined City Center repair always holds; a non-center repair yields if
    /// the repair site is threatened or the city is actively under fire so
    /// siege defense can take over (except a fast Science-endgame Spaceport or
    /// Campus repair in an unbesieged, healthy city). Always false on
    /// frozen/legacy seats or with the gene off.
    pub(super) fn pillaged_repair_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
    ) -> bool {
        if !self.plays_planning_rules() || !self.pillaged_districts_repair_first {
            return false;
        }
        let Item::Repair { pos, .. } = item else {
            return false;
        };
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if city.owner != pid
            || city.queue.first() != Some(item)
            || !Self::production_commitment_is_legal(g, pid, cid, item)
        {
            return false;
        }
        if Self::repairs_the_city_center(g, cid, item)
            || self.science_endgame_vital_repair(g, pid, cid, item)
        {
            return true;
        }
        let city_under_fire = city.hp < CITY_MAX_HP
            || city.wall_hp < g.city_max_wall_hp(city)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 3);
        !city_under_fire && !Self::repair_site_threatened(g, pid, *pos)
    }

    /// After the Expedition launched, Qusqu had a one-turn Campus repair
    /// and then a one-turn Library repair. It spent four of its last five
    /// research turns repairing other districts. Offworld Mission unlocks
    /// the lasers. Until then, restore Science while it can speed that up.
    /// The host quotes the district or building, never a separate repair.
    fn quick_campus_repair(g: &Game, cid: u32, item: &Item) -> bool {
        let Item::Repair { repair, pos } = item else {
            return false;
        };
        let offer = if *repair == "district" {
            let Some(district) = g.map.tiles[pos].district else {
                return false;
            };
            if g.district_family(district) != "campus" {
                return false;
            }
            Item::District {
                district,
                pos: *pos,
            }
        } else {
            let Some(district) = g.rules.buildings.get(repair).and_then(|spec| spec.district)
            else {
                return false;
            };
            if g.district_family(district) != "campus" {
                return false;
            }
            Item::Building { building: *repair }
        };
        g.host_production_turns(cid, &offer) == Some(1.0)
    }

    /// The repair `cid` should produce now. `None` with the gene off, with
    /// no repair on offer, when every site has a hostile soldier near it, or
    /// when the head is already a repair (a ruined City Center's goes before
    /// another).
    pub(super) fn pillaged_repair_item(&self, g: &Game, pid: usize, cid: u32) -> Option<Item> {
        if !self.pillaged_districts_repair_first {
            return None;
        }
        let ruin = |item: &Item| Self::repairs_the_city_center(g, cid, item);
        let head = g.cities[&cid].queue.first();
        let repairing = matches!(head, Some(Item::Repair { .. }));
        if head.is_some_and(ruin) {
            return None;
        }
        let prioritize_science = self.plays_planning_rules()
            && (self.science_endgame_lane_committed(g, pid)
                || (g.victory_conditions.science
                    && self.active_victory_target(g) == Some(VictoryTarget::Science)
                    && g.players[pid].techs.contains(&crate::name!("rocketry"))));
        // The planning board can already credit the technology under
        // research. Use the seat's actual remaining cost when available.
        let needs_lasers = g.host_buildable.contains_key(&cid)
            && g.players[pid]
                .science_projects
                .contains("exoplanet_expedition")
            && {
                let tech = crate::name!("offworld_mission");
                g.host_research_quotes
                    .get(&pid)
                    .and_then(|quotes| quotes.get(&tech))
                    .and_then(|quote| quote.remaining())
                    .map_or_else(|| !g.players[pid].techs.contains(&tech), |left| left > 0.0)
            };
        g.producible_repairs(pid, cid)
            .into_iter()
            .filter(|item| match item {
                // No soldier pillages a City Center: they take the city.
                Item::Repair { pos, .. } => {
                    ruin(item) || (!repairing && !Self::repair_site_threatened(g, pid, *pos))
                }
                _ => false,
            })
            .min_by(|left, right| {
                let rank = |item: &Item| match item {
                    item if ruin(item) => 0,
                    // Fast Campus work joins the Campus priority. The
                    // launch pad and ruined center keep first claim.
                    item if needs_lasers && Self::quick_campus_repair(g, cid, item) => 2,
                    Item::Repair { repair, pos } if prioritize_science && *repair == "district" => {
                        match g.map.tiles.get(pos).and_then(|t| t.district) {
                            Some(d) if g.district_family(d) == "spaceport" => 1,
                            Some(d) if g.district_family(d) == "campus" => 2,
                            _ => 3,
                        }
                    }
                    Item::Repair { repair, .. } if *repair == "district" => 3,
                    Item::Repair { repair, .. }
                        if prioritize_science
                            && matches!(
                                repair.as_str(),
                                "library" | "university" | "research_lab"
                            ) =>
                    {
                        4
                    }
                    _ => 5,
                };
                rank(left)
                    .cmp(&rank(right))
                    .then_with(|| {
                        g.item_cost_for_city(pid, cid, left)
                            .total_cmp(&g.item_cost_for_city(pid, cid, right))
                    })
                    .then_with(|| format!("{left:?}").cmp(&format!("{right:?}")))
            })
    }

    /// See the module. Exact no-op with the gene off.
    pub(super) fn claim_pillaged_repairs(&self, g: &mut Game, pid: usize) {
        if !self.pillaged_districts_repair_first {
            return;
        }
        let at_major_war = g.at_war_with_a_major(pid);
        for cid in g.player_city_ids(pid) {
            let Some(repair) = self.pillaged_repair_item(g, pid, cid) else {
                continue;
            };
            let head = g.cities[&cid].queue.first().cloned();
            if let Some(item) = &head {
                let city = &g.cities[&cid];
                let city_under_fire = city.hp < CITY_MAX_HP
                    || city.wall_hp < g.city_max_wall_hp(city)
                    || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 3);
                let defending = matches!(
                    item,
                    Item::Unit { unit }
                        if g.rules
                            .units
                            .get(unit)
                            .is_some_and(|spec| spec.class == "military")
                );
                let finishes_now = g.item_cost_for_city(pid, cid, item)
                    - g.item_invested_production(cid, item)
                    <= g.city_yields(cid).production;
                // A ruined city has no health, heals nothing and falls to the
                // first soldier: only a build that lands this turn goes first.
                // A fast Science-endgame Spaceport/Campus repair in a healthy,
                // unbesieged city also goes ahead of routine land defenders
                // (while respecting a finishing build or active anti-air unit).
                // Otherwise, a city actively under fire or missing city/wall
                // health keeps its military defender rather than ping-ponging
                // with `redirect_unsafe_city_queue_for_defense` over a
                // non-center district repair.
                let keeps = if Self::repairs_the_city_center(g, cid, &repair) {
                    finishes_now
                } else if self.science_endgame_vital_repair(g, pid, cid, &repair) {
                    finishes_now
                        || self.bombed_city_anti_air_holds(g, pid, cid, item)
                        || (matches!(item, Item::District { district, .. } if *district == "spaceport")
                            && self.every_pad_holds_city(g, pid, cid))
                } else if (city_under_fire && defending)
                    || (self.plays_planning_rules()
                        && matches!(item, Item::District { district, .. } if *district == "spaceport")
                        && self.every_pad_holds_city(g, pid, cid))
                {
                    true
                } else {
                    !Self::culture_theater_may_defer(g, pid, cid, item, at_major_war)
                };
                if keeps {
                    continue;
                }
            }
            let name = g.cities[&cid].name.clone();
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: repair.clone(),
                },
            )
            .is_ok()
            {
                think!(self.journal(), Cities, Decision,
                       "{name} repairs first: {}", Self::plain_item(&repair);
                       "pillaged-districts-repair-first: ahead of {}",
                       head.map_or_else(|| "an idle queue".to_string(), |item| format!(
                           "{} (it keeps its progress)", Self::plain_item(&item))));
            }
        }
    }
}

#[cfg(test)]
mod tests;
