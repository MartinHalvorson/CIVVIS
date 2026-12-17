//! `breaker-walks-under-a-shield`: the early conquest opening's wall breaker
//! walks stacked with a melee body of its strike force, and the force strikes
//! the walls only from beside it.
//!
//! ## Why
//!
//! Live Deity Macedon (4-player Tiny Pangaea, Online, Domination lane): the
//! early conquest opening marches three or four melee bodies, two shooters
//! and one Battering Ram on a city behind Ancient Walls (100), and the strike
//! now reaches its declaration and fails in the assault. `siege_replay` of
//! `civvis-20261111T040704Z` (#5058: 10 seeds x 28 turns from t30, t34, t38
//! and t42, both arms) declared on the Cree in 9-10 of 10 seeds and took
//! Mikisiw-Wacîhk in none of 40. The Ram walked alone from 14 tiles to 5
//! tiles from the city by t52 and died on the first turn of the war;
//! `opening-yields-to-walls` then asked for terms ("the target walled up
//! before the strike landed and no breaker is held"), and the rest of the
//! force never moved the city's health (200 throughout; walls 100 -> 80).
//!
//! The first live city-state war, `civvis-20261111T072641Z`, failed one step
//! earlier. The stone (Auckland, 9 tiles, walls 100, defence 22-28) was
//! declared on at t36 with 4 Warriors, 3 Archers, a Slinger and the Ram, and
//! the siege train took the campaign and staged for 14 turns ("nothing to
//! open the walls, so the train holds outside the city's reach", "the warrior
//! falls back to the muster line ... while the train cannot close") with 0
//! damage, until at t50 the opening yielded. The siege read "0 ram/tower"
//! because from t34 the Ram rode in a formation with an Archer (host unit
//! 851976) that `advanced_formations` had linked on Pella's tile: the Archer
//! stayed home, the pair stood 9-11 tiles from Auckland, outside every
//! breach radius (`breach_reading_within` counts a Ram carried by a melee
//! member, or an unlinked one within the radius), while the opening counted
//! "1 breaker(s) standing" anywhere.
//!
//! ## The rules it leans on
//!
//! - A support unit shares a tile with one land military unit and is not
//!   attacked on its own while it does: the military unit defends. In the
//!   engine the two stand on separate stacking layers (`Game::can_stop`), a
//!   blow at the tile is a blow at the soldier (`do_attack`), and a support
//!   unit is lost only when an enemy enters its tile (`resolve_entered_units`).
//!   Shipped: `Base/Assets/Gameplay/Data/Units.xml:782` gives
//!   `UNIT_BATTERING_RAM` `FormationClass="FORMATION_CLASS_SUPPORT"`. A linked
//!   pair moves as one (`Action::LinkUnits`, the host's
//!   `UNITCOMMAND_ENTER_FORMATION`, already wired and sent by
//!   `advanced_formations`).
//! - A Ram works only from beside the City Center:
//!   `Base/Assets/Text/en_US/Units_Text.xml:270` "When adjacent to a city,
//!   attacking melee units do full damage to the city's Walls."
//!   (`UnitAbilities.xml:124`, `ABILITY_ENABLE_WALL_ATTACK` on
//!   `CLASS_BATTERING_RAM`). Without it a melee blow lands 15% on the walls
//!   (`Game::do_encampment_melee`, `Game::siege_support_effects`).
//!
//! ## What the gene does
//!
//! Only for the early conquest opening (`early-conquest-opening`: the first
//! capital, or `city-state-before-the-first-capital`'s stone) while its city
//! stands with the target, and for its breakers: our Battering Rams and Siege
//! Towers whose effect works on that city's walls. One is the breaker (the
//! one a shield carries, else the nearest the city); any other is a spare
//! that waits under cover. Mid- and late-game siege trains are untouched.
//!
//! 1. **March** ([`AdvancedAi::shielded_breaker_step`] for the breaker). The
//!    breaker never ends a move on a tile without a land soldier of ours, and
//!    never walks ahead of the force: it rides linked with its shield, a melee
//!    body of the force or the field army (the one carrying it, else one on
//!    its tile, else the nearest), so the shield's own orders walk the pair
//!    to the rally (`conquest_staging_objective` admits the carrier). A
//!    breaker whose shield is not in reach this turn waits in a city or under
//!    a soldier while the shield walks back for it, and the shield moves first
//!    in the unit order. `advanced_formations` does not link the breaker to
//!    anything but its shield; one already riding with another soldier (a
//!    garrison, a guard, an archer) leaves it before the war so the shield's
//!    walk back converges. After the unit loop a breaker a later mover left
//!    alone steps back under cover with what movement it has
//!    (`breaker_shield_note`). The opening does not declare into standing
//!    walls before its breaker stands with its shield within
//!    `CONQUEST_ASSEMBLY_RADIUS` of the rally
//!    ([`AdvancedAi::breaker_holds_the_declaration`]).
//! 2. **Arrival.** Once the opening has declared, its force and breaker are
//!    the siege, with any other field-army body within
//!    [`ASSAULT_JOIN_RADIUS`] of the city: the strike is a commitment, and no
//!    stage, muster line, danger limit or ring-seal hold of the siege train
//!    applies to its bodies ([`AdvancedAi::shielded_breaker_step`] runs ahead of the siege
//!    train in the military step). The shield walks to a tile beside
//!    the City Center (fewest visible enemy soldiers beside it, then not
//!    across a river from the city, then not open flat ground), carrying the
//!    breaker; the other melee bodies take the free tiles beside the city and
//!    the shooters close to range two. While the breaker is further off than
//!    [`SHIELD_HOLD_TURNS`] (still being fetched), the force waits just
//!    outside the city's strike.
//! 3. **Assault order.** While the walls stand and the breaker rides with its
//!    shield within [`SHIELD_HOLD_TURNS`] of the walls, the melee bodies do not
//!    swing at them: they hold beside the city, killing a defender beside
//!    them when the blow kills it and they keep [`BODY_STRIKE_FLOOR`]. Once
//!    the breaker stands beside the city every melee body whose blow it opens
//!    strikes the city each turn while it survives the reply
//!    ([`BODY_PRESS_FLOOR`]; the shield keeps [`SHIELD_STRIKE_FLOOR`]) or
//!    takes the city, and on the turn the bodies beside the city finish it
//!    between them a body spends itself on its blow; shooters fire at a
//!    soldier beside the shield, else at the city. With the walls down none of
//!    the waiting applies: a melee body beside the city strikes at once, the
//!    others close in. The battle plan leaves a pressing body's blow and its
//!    place to this module (`shield_presses`): its rotation reads the danger
//!    of the tile beside a city and pulled full-health Warriors out to heal.
//! 4. **The shipped exits stay.** The release rules are unchanged (the force
//!    gone, the breaker lost under walls -> `opening-yields-to-walls`, the
//!    patience window); a home city under threat takes the bodies back (the
//!    breaker still rides with its shield or waits under a soldier); a
//!    wounded body heals on the shipped path. The breaker's loss is
//!    journalled first, with where and to what (`breaker_shield_watch`).
//! 5. **Journal** (grep `Breaker under a shield:`): `the <ram> follows the
//!    <unit> to <city>`, `the <unit> walks back for the <ram>`, `the <ram>
//!    waits at (x, y) for its shield`, `the <ram> leaves the <unit> for its
//!    shield`, `the <ram> steps back under cover`, `the declaration on <city>
//!    waits for the ram`, `the <unit> holds the assault on <city> until the
//!    ram stands beside the walls (N turn(s))`, `the <unit> strikes <city>
//!    beside the ram`, `the ram stands beside <city>; N bodies strike the
//!    walls`, `the <ram> is lost before <city>`.
//!
//! Off, every entry point returns before it reads the board, so the
//! controller is byte-identical.

use super::*;

/// A shield within this many turns of standing beside the walls with its
/// breaker holds the melee bodies' swings for it.
pub(super) const SHIELD_HOLD_TURNS: i32 = 2;

/// The shield strikes the walls only while it keeps this much health after
/// the reply: the breaker on its tile is lost with it.
pub(super) const SHIELD_STRIKE_FLOOR: i32 = 50;

/// At war, a land body of the field army this close to the city joins the
/// opening's force in the assault: the rally's farthest tile plus the
/// assembly radius around it.
pub(super) const ASSAULT_JOIN_RADIUS: i32 =
    super::early_conquest::CONQUEST_RALLY_MAX + super::early_conquest::CONQUEST_ASSEMBLY_RADIUS;

/// Any other body strikes, or kills a defender, only while it keeps this
/// much health after the reply (`siege_train::ASSAULT_SURVIVOR_HP`).
pub(super) const BODY_STRIKE_FLOOR: i32 = super::siege_train::ASSAULT_SURVIVOR_HP;

/// A body of the declared strike beside the city keeps its blow while it
/// survives the reply at all. The strike is priced on bodies that fight
/// until they fall (`city_state_stone_kill_time`); at
/// [`BODY_STRIKE_FLOOR`] a Warrior swung once at a centre of 29 and left to
/// heal. Live Deity Gran Colombia `civvis-20261111T184206Z` declared on
/// Antananarivo at turn 41 with eight bodies and the Ram, took its walls
/// from 100 to 5 by about turn 50 with one or two blows a turn, never took
/// its health under 180, lost the Ram at 65 and made peace at 69.
pub(super) const BODY_PRESS_FLOOR: i32 = 1;

/// What the gene remembers between turns: where the breaker last stood and
/// with whom, so its loss can be journalled, and what this turn's assault
/// has journalled. `None` with the gene off.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct BreakerShieldMemory {
    /// The breaker, by this board's unit id; `None` once a live rebuild could
    /// not carry the id across.
    breaker: Option<u32>,
    kind: Name,
    pos: Pos,
    shield: Option<u32>,
    shield_kind: Option<Name>,
    city_pos: Pos,
    /// The turn the hold was last journalled.
    hold_noted: Option<u32>,
    /// The turn the declaration hold was last journalled.
    declaration_noted: Option<u32>,
    /// The turn and number of strikes made beside the breaker.
    strikes: (u32, u32),
}

/// The opening the gene serves this turn.
#[derive(Clone, Copy, Debug)]
struct ShieldScene {
    city: u32,
    city_pos: Pos,
    /// The opening's war is open.
    declared: bool,
}

impl AdvancedAi {
    /// Our Battering Rams and Siege Towers whose effect works on the city's
    /// walls, off the water.
    fn scene_breakers(g: &Game, pid: usize, scene: &ShieldScene) -> Vec<u32> {
        g.units
            .values()
            .filter(|unit| {
                unit.owner == pid
                    && matches!(unit.kind.as_str(), "battering_ram" | "siege_tower")
                    && !g.is_embarked(unit)
                    && g.city_allows_siege_support(scene.city, unit.kind.as_str())
            })
            .map(|unit| unit.id)
            .collect()
    }

    /// The opening's breaker: of [`Self::scene_breakers`], the one a shield
    /// body carries, then the nearest the city, then the lowest id. Any
    /// other is a spare (`spare_breaker_turn`).
    fn scene_breaker(&self, g: &Game, pid: usize, scene: &ShieldScene) -> Option<u32> {
        let breakers = Self::scene_breakers(g, pid, scene);
        if breakers.len() <= 1 {
            return breakers.first().copied();
        }
        breakers
            .into_iter()
            .min_by_key(|id| (true, g.wdist(g.units[id].pos, scene.city_pos), *id))
    }

    /// The land soldier carrying `breaker` in a formation, if one is.
    fn breaker_carrier(g: &Game, breaker: u32) -> Option<u32> {
        let peer = g.units.get(&breaker)?.linked_to?;
        (super::siege_train::linked_support_carrier(g, peer)
            && g.units
                .get(&peer)
                .is_some_and(|carrier| carrier.linked_to == Some(breaker)))
        .then_some(peer)
    }

    /// A body that may take the breaker up now: free of any formation and
    /// healthy enough to stand in front of it.
    fn shield_free(g: &Game, uid: u32) -> bool {
        g.units.get(&uid).is_some_and(|unit| {
            unit.linked_to.is_none() && unit.hp >= super::battle_planner::ROTATE_HP
        })
    }

    /// Turns until the shield at `carrier` stands beside the city.
    fn shield_eta(g: &Game, carrier: u32, city: Pos) -> i32 {
        let Some(unit) = g.units.get(&carrier) else {
            return i32::MAX;
        };
        let distance = g.wdist(unit.pos, city);
        if distance <= 1 {
            return 0;
        }
        let moves = g.unit_max_moves(carrier).max(1.0);
        (f64::from(distance - 1) / moves).ceil() as i32
    }

    /// A visible soldier of a rival we are at war with, on `pos`.
    fn shield_enemy_soldier_at(g: &Game, pid: usize, pos: Pos) -> Option<u32> {
        g.unit_ids_at(pos).iter().copied().find(|id| {
            let unit = &g.units[id];
            unit.owner != pid
                && g.is_at_war(pid, unit.owner)
                && g.rules.units[unit.kind].class == "military"
                && g.unit_visible_to(*id, pid)
        })
    }

    /// Whether a land soldier of ours, or a city of ours, holds `pos`.
    fn shield_safe_tile(g: &Game, pid: usize, pos: Pos, except: u32) -> bool {
        g.city_at(pos)
            .is_some_and(|cid| g.cities[&cid].owner == pid)
            || g.unit_ids_at(pos).iter().any(|id| {
                let unit = &g.units[id];
                let spec = &g.rules.units[unit.kind];
                *id != except
                    && unit.owner == pid
                    && spec.class == "military"
                    && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                    && !g.is_embarked(unit)
            })
    }

    /// The tile beside the City Center the shield walks the breaker to:
    /// standable for the shield, with nothing foreign on it, fewest visible
    /// enemy soldiers beside it (the city's own garrison not counted), then
    /// not across a river from the city, then not open flat ground, then the
    /// nearest. Where it already stands, once it stands beside the city.
    fn shield_arrival_tile(g: &Game, pid: usize, shield: u32, city: Pos) -> Option<Pos> {
        let here = g.units.get(&shield)?.pos;
        if g.wdist(here, city) <= 1 {
            return Some(here);
        }
        g.nbrs(city)
            .into_iter()
            .filter(|pos| {
                *pos != city
                    && g.map
                        .get(*pos)
                        .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
                    && g.unit_can_traverse(shield, *pos)
                    && g.can_stop(shield, *pos)
                    && g.unit_ids_at(*pos)
                        .iter()
                        .all(|id| g.units[id].owner == pid)
            })
            .min_by_key(|pos| {
                let threats = g
                    .nbrs(*pos)
                    .into_iter()
                    .filter(|near| *near != city)
                    .filter(|near| Self::shield_enemy_soldier_at(g, pid, *near).is_some())
                    .count();
                (
                    threats,
                    g.battle_crosses_river(*pos, city),
                    g.tile_defense_bonus(*pos) <= 0.0,
                    g.wdist(here, *pos),
                    *pos,
                )
            })
    }

    /// Link `breaker` to `shield` standing on its tile; journal the march.
    fn shield_link(&mut self, g: &mut Game, pid: usize, shield: u32, breaker: u32, city: u32) {
        let linked = g
            .apply(
                pid,
                &Action::LinkUnits {
                    unit: shield,
                    with: breaker,
                },
            )
            .is_ok();
        self.force_groups_dirty = true;
        if self.journal().wants(crate::reasoning::Level::Decision) {
            let kind = plain(g.units[&breaker].kind.as_str());
            let body = plain(g.units[&shield].kind.as_str());
            let name = g.cities[&city].name.clone();
            let pos = g.units[&shield].pos;
            let distance = g.wdist(pos, g.cities[&city].pos);
            think!(self.journal(), Military, Decision,
                "Breaker under a shield: the {kind} follows the {body} to {name}";
                "stacked at {pos:?}, {distance} tiles from the walls{}; it ends no move without a soldier on its tile",
                if linked { ", in formation" } else { ", the formation refused, so it follows tile for tile" };
                pos);
        }
    }

    /// Item 1, the breaker: ride with the shield, take one up on its tile or
    /// in reach, or wait where a soldier or a city of ours stands.
    fn shielded_breaker_turn(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        scene: &ShieldScene,
    ) -> Option<bool> {
        let unit = g.units.get(&uid)?.clone();
        let reach = g.reachable(uid);
        if let Some(carrier) = Self::breaker_carrier(g, uid) {
            // Carried by a soldier that is no shield (a garrison, a guard, an
            // archer): at war it rides there until a shield comes for it;
            // before the war it leaves the formation and stands, so the
            // shield walking back for it is not chasing the carrier's orders.
            return Some(false);
        }
        if unit.linked_to.is_some() {
            let _ = g.apply(pid, &Action::UnlinkUnits { unit: uid });
        }
        let here = unit.pos;
        let kind = plain(unit.kind.as_str());
        let name = g.cities[&scene.city].name.clone();
        if Self::shield_safe_tile(g, pid, here, uid) {
            think!(self.journal(), Military, Detail,
                "Breaker under a shield: the {kind} waits at {here:?} for its None";
                "{}; it walks on to {name} only stacked with a soldier",
                None.map_or_else(|| "no melee body of the force can carry it".to_string(), |None| format!(
                    "the {} is {} tiles off and comes back for it",
                    plain(g.units[&None].kind.as_str()),
                    g.wdist(g.units[&None].pos, here)
                ));
                here);
            return Some(self.base.fortify_or_stop(g, pid, uid));
        }
        Some(self.breaker_to_cover(g, pid, uid, None))
    }

    /// A breaker alone in the open: to the tile in its reach a soldier or a
    /// city of ours holds, nearest `toward` (else our nearest city); else a
    /// step toward our nearest city. Whether it moved.
    fn breaker_to_cover(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        toward: Option<Pos>,
    ) -> bool {
        let Some(here) = g.units.get(&uid).map(|unit| unit.pos) else {
            return false;
        };
        let home = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .min_by_key(|pos| (g.wdist(here, *pos), *pos));
        let Some(toward) = toward.or(home) else {
            return false;
        };
        if let Some(to) = g
            .reachable(uid)
            .into_iter()
            .filter(|pos| Self::shield_safe_tile(g, pid, *pos, uid))
            .min_by_key(|pos| (g.wdist(*pos, toward), *pos))
        {
            if self.base.path_walk_to(g, pid, uid, to) {
                return true;
            }
        }
        let Some(next) = home
            .and_then(|home| g.route_step(uid, home, 0))
            .filter(|next| g.can_move(uid, *next))
        else {
            return false;
        };
        self.base.tactical_apply_move(g, pid, uid, next)
    }

    /// Any other breaker of ours while the opening stands walks nowhere
    /// alone: it rides with whatever soldier carries it, waits under a
    /// soldier or in a city of ours, else steps under cover.
    fn spare_breaker_turn(&mut self, g: &mut Game, pid: usize, uid: u32) -> Option<bool> {
        let here = g.units.get(&uid)?.pos;
        if Self::breaker_carrier(g, uid).is_some() {
            return Some(false);
        }
        if Self::shield_safe_tile(g, pid, here, uid) {
            return Some(self.base.fortify_or_stop(g, pid, uid));
        }
        Some(self.breaker_to_cover(g, pid, uid, None))
    }

    /// Items 1 and 2, the shield: walk back for an uncarried breaker, and at
    /// war carry it to its tile beside the walls and strike from there.
    /// `None` hands the turn on (to the force's orders or the shipped movers):
    /// before the war a carrying shield walks the shipped staging road.
    fn shield_turn(
        &mut self,
        g: &mut Game,
        pid: usize,
        shield: u32,
        breaker: u32,
        scene: &ShieldScene,
    ) -> Option<bool> {
        let carrying = Self::breaker_carrier(g, breaker) == Some(shield);
        let (here, there) = (g.units.get(&shield)?.pos, g.units.get(&breaker)?.pos);
        let walls_stand = g
            .cities
            .get(&scene.city)
            .is_some_and(|city| city.wall_hp > 0 && g.city_max_wall_hp(city) > 0);
        if scene.declared && !walls_stand {
            // Nothing to carry it to: the shield is one more body of the
            // assault.
            return None;
        }
        if !carrying {
            if here == there {
                if g.units[&shield].linked_to.is_none() {
                    self.shield_link(g, pid, shield, breaker, scene.city);
                    return Some(true);
                }
                return None;
            }
            if g.wdist(here, there) <= 1 && !g.can_stop(shield, there) {
                // The breaker steps onto the shield.
                return Some(self.base.fortify_or_stop(g, pid, shield));
            }
            let range = if g.can_stop(shield, there) { 0 } else { 1 };
            let next = g
                .route_step(shield, there, range)
                .filter(|next| g.can_move(shield, *next))?;
            let acted = self.base.tactical_apply_move(g, pid, shield, next);
            if acted {
                let body = plain(g.units[&shield].kind.as_str());
                let kind = plain(g.units[&breaker].kind.as_str());
                think!(self.journal(), Military, Detail,
                    "Breaker under a shield: the {body} walks back for the {kind}";
                    "the {kind} stands at {there:?} with no soldier to carry it; {} tiles to go",
                    g.wdist(next, there);
                    there);
                if g.units.get(&shield).is_some_and(|unit| unit.pos == there) {
                    self.shield_link(g, pid, shield, breaker, scene.city);
                }
            }
            return Some(acted);
        }
        if !scene.declared {
            return None;
        }
        if g.units[&shield].hp < super::battle_planner::ROTATE_HP {
            return None;
        }
        if g.wdist(here, scene.city_pos) <= 1 {
            if super::siege_train::melee_wall_attack_allowed(g, pid, shield, scene.city) {
                if let Some(acted) =
                    self.shield_strike(g, pid, shield, scene, SHIELD_STRIKE_FLOOR, false)
                {
                    return Some(acted);
                }
            }
            return Some(self.base.fortify_or_stop(g, pid, shield));
        }
        // Every tile beside the city taken or barred: close as far as the
        // road goes, and hold there rather than hand the pair to the staging.
        let arrival = Self::shield_arrival_tile(g, pid, shield, scene.city_pos);
        let Some(next) = arrival
            .and_then(|arrival| g.route_step(shield, arrival, 0))
            .or_else(|| super::siege_train::march_step(g, shield, scene.city_pos, 1))
            .filter(|next| g.can_move(shield, *next))
        else {
            return Some(self.base.fortify_or_stop(g, pid, shield));
        };
        let arrival = arrival.unwrap_or(scene.city_pos);
        let acted = self.base.tactical_apply_move(g, pid, shield, next);
        if acted && self.journal().wants(crate::reasoning::Level::Detail) {
            let body = plain(g.units[&shield].kind.as_str());
            let kind = plain(g.units[&breaker].kind.as_str());
            let name = g.cities[&scene.city].name.clone();
            let (walls, max) = (
                g.cities[&scene.city].wall_hp,
                g.city_max_wall_hp(&g.cities[&scene.city]),
            );
            think!(self.journal(), Military, Detail,
                "Breaker under a shield: the {kind} follows the {body} to {name}";
                "walls {walls}/{max}; it walks to {arrival:?} beside the city, now {} tiles off",
                g.wdist(next, scene.city_pos);
                next);
        }
        Some(acted)
    }

    /// Whether our melee bodies beside the city with a blow left this turn
    /// take its remaining health and walls between them, at the engine's
    /// mean damage for each as it stands.
    fn shield_bodies_finish_the_city(g: &Game, pid: usize, scene: &ShieldScene) -> bool {
        let Some(city) = g.cities.get(&scene.city) else {
            return false;
        };
        let defence = g.city_strength(city.id);
        let blows: f64 = g
            .player_unit_ids(pid)
            .into_iter()
            .filter_map(|uid| g.units.get(&uid))
            .filter(|unit| {
                unit.attacks_left > 0
                    && unit.moves_left > 0.0
                    && !g.is_embarked(unit)
                    && g.wdist(unit.pos, scene.city_pos) <= 1
                    && Self::conquest_melee_body(&g.rules.units[unit.kind])
            })
            .map(|unit| {
                let attack = crate::game::effective_strength(g.unit_strength(unit, false), unit.hp);
                crate::game::expected_damage(attack, defence)
            })
            .sum();
        blows + 1e-9 >= f64::from(city.hp.max(0) + city.wall_hp.max(0))
    }

    /// Item 3: one melee blow at the city, kept only when the attacker keeps
    /// `floor` health after the reply, the blow takes the city, or (`spend`)
    /// the bodies beside the city finish it this turn. A city at 0 health is
    /// walked into.
    fn shield_strike(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        scene: &ShieldScene,
        floor: i32,
        spend: bool,
    ) -> Option<bool> {
        let unit = g.units.get(&uid)?.clone();
        if unit.attacks_left <= 0 || unit.moves_left <= 0.0 || g.is_embarked(&unit) {
            return None;
        }
        let city = g.cities.get(&scene.city)?;
        let (hp, walls) = (city.hp, city.wall_hp);
        let action = if hp <= 0 && g.can_move(uid, scene.city_pos) {
            Action::Move {
                unit: uid,
                to: scene.city_pos,
            }
        } else if g.melee_order_is_legal(pid, uid, scene.city_pos) {
            Action::Attack {
                unit: uid,
                target: scene.city_pos,
            }
        } else {
            return None;
        };
        let mut after = g.speculative_clone();
        after.apply(pid, &action).ok()?;
        let captured = after
            .cities
            .get(&scene.city)
            .is_some_and(|city| city.owner == pid);
        if !captured
            && after
                .units
                .get(&uid)
                .is_none_or(|survivor| survivor.hp < floor)
            // A pressing body spends itself only on the turn the bodies
            // beside the city take it between them.
            && !(spend && Self::shield_bodies_finish_the_city(g, pid, scene))
        {
            return None;
        }
        let name = g.cities[&scene.city].name.clone();
        g.apply(pid, &action).ok()?;
        self.force_groups_dirty = true;
        let (hp_after, walls_after) = g
            .cities
            .get(&scene.city)
            .filter(|city| city.owner != pid)
            .map_or((0, 0), |city| (city.hp, city.wall_hp));
        let body = plain(unit.kind.as_str());
        think!(self.journal(), Military, Detail,
            "Breaker under a shield: the {body} strikes {name} beside the ram";
            "walls {walls} -> {walls_after}, health {hp} -> {hp_after}; the {body} keeps {}; captured {captured}",
            g.units.get(&uid).map_or(0, |unit| unit.hp);
            scene.city_pos);
        Some(true)
    }

    /// Items 2 and 3 for a body of the declared opening's force: the strike
    /// is a commitment, not a staged siege. No stage, muster line, danger
    /// limit or ring-seal hold of the siege train applies to these bodies;
    /// they walk in and strike as the module says. `None` hands the body to
    /// the shipped war: a wounded body (it heals), and walls with no breaker
    /// left (the release rules read that).
    fn shielded_assault_turn(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        breaker: Option<u32>,
        shield: Option<u32>,
        scene: &ShieldScene,
    ) -> Option<bool> {
        if !self.shield_assault_member(g, pid, uid, scene) && Some(uid) != shield {
            return None;
        }
        let unit = g.units.get(&uid)?.clone();
        let spec = g.rules.units[unit.kind].clone();
        let (ranged, melee) = (
            Self::conquest_ranged_body(&spec),
            Self::conquest_melee_body(&spec),
        );
        // A wounded body is the shipped war's (it heals), but for the melee
        // blow beside the city that the press keeps.
        let wounded = unit.hp < super::battle_planner::ROTATE_HP;
        if g.is_embarked(&unit) || !(ranged || melee) || (wounded && ranged) {
            return None;
        }
        let city = g.cities.get(&scene.city)?;
        let walls_stand = city.wall_hp > 0 && g.city_max_wall_hp(city) > 0;
        let beside = g.wdist(unit.pos, scene.city_pos) <= 1;
        if !walls_stand {
            // No walls to wait for: the melee strike from beside the city,
            // the shooters at the city.
            if ranged {
                return self.shielded_shooter_turn(g, pid, uid, shield, scene, true);
            }
            if beside {
                if let Some(acted) = self.shield_strike(g, pid, uid, scene, BODY_PRESS_FLOOR, true)
                {
                    return Some(acted);
                }
                if wounded {
                    return None;
                }
                return Some(self.base.fortify_or_stop(g, pid, uid));
            }
            if wounded {
                return None;
            }
            return self.shield_close_in(g, pid, uid, shield, scene);
        }
        // Walls stand and nothing of ours can open them: the release rules
        // (`opening-yields-to-walls`) and the shipped war read that.
        let breaker = breaker?;
        if Some(uid) == shield {
            // The shield's turn is `shield_turn`'s; a shield it handed back
            // (wounded) is the shipped war's.
            return None;
        }
        let carried = shield.is_some_and(|shield| {
            Self::breaker_carrier(g, breaker) == Some(shield)
                || g.units[&breaker].pos == g.units[&shield].pos
        });
        let ram_beside = carried && g.wdist(g.units[&breaker].pos, scene.city_pos) <= 1;
        let eta = shield.filter(|_| carried).map_or(i32::MAX, |shield| {
            Self::shield_eta(g, shield, scene.city_pos)
        });
        let coming = ram_beside || eta <= SHIELD_HOLD_TURNS;
        if ranged {
            return self.shielded_shooter_turn(g, pid, uid, shield, scene, coming);
        }
        if ram_beside {
            if beside {
                if super::siege_train::melee_wall_attack_allowed(g, pid, uid, scene.city) {
                    if let Some(acted) =
                        self.shield_strike(g, pid, uid, scene, BODY_PRESS_FLOOR, true)
                    {
                        return Some(acted);
                    }
                }
                if wounded {
                    return None;
                }
                return Some(self.base.fortify_or_stop(g, pid, uid));
            }
            if wounded {
                return None;
            }
            return self.shield_close_in(g, pid, uid, shield, scene);
        }
        if wounded {
            return None;
        }
        self.note_shield_hold(g, uid, eta, scene);
        if !coming {
            // The breaker is further off than the hold: wait just outside the
            // city's strike for it.
            return Some(self.shield_wait_outside(g, pid, uid, scene));
        }
        if beside {
            if let Some(acted) = self.shield_favourable_kill(g, pid, uid, scene) {
                return Some(acted);
            }
            return Some(self.base.fortify_or_stop(g, pid, uid));
        }
        self.shield_close_in(g, pid, uid, shield, scene)
    }

    /// The army before the walls at war: the opening's force, and any other
    /// land body of the field army within [`ASSAULT_JOIN_RADIUS`] of the city
    /// that is no civilian's guard and stands in no city of ours. Live
    /// `civvis-20261111T072641Z` declared with 8 bodies, 5 of them the force.
    fn shield_assault_member(&self, g: &Game, pid: usize, uid: u32, scene: &ShieldScene) -> bool {
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        let spec = &g.rules.units[unit.kind];
        unit.owner == pid
            && g.wdist(unit.pos, scene.city_pos) <= ASSAULT_JOIN_RADIUS
            && f64::from(unit.hp) > self.base.w.withdraw_hp
            && (Self::conquest_melee_body(spec) || Self::conquest_ranged_body(spec))
            && g.city_at(unit.pos)
                .is_none_or(|cid| g.cities[&cid].owner != pid)
            && !self.all_reserved_civilian_guards().contains(&uid)
    }

    /// A body of the force waits for a breaker still more than
    /// [`SHIELD_HOLD_TURNS`] off: it closes to just outside the city's strike
    /// and stands there.
    fn shield_wait_outside(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        scene: &ShieldScene,
    ) -> bool {
        let outside = super::siege_train::CITY_STRIKE_RANGE + 1;
        let here = g.units[&uid].pos;
        if g.wdist(here, scene.city_pos) > outside {
            if let Some(next) = super::siege_train::march_step(g, uid, scene.city_pos, outside)
                .filter(|next| g.can_move(uid, *next))
            {
                return self.base.tactical_apply_move(g, pid, uid, next);
            }
        }
        self.base.fortify_or_stop(g, pid, uid)
    }

    /// Journal the hold once a turn.
    fn note_shield_hold(&mut self, g: &Game, uid: u32, eta: i32, scene: &ShieldScene) {
        let body = plain(g.units[&uid].kind.as_str());
        let name = g.cities[&scene.city].name.clone();
        let (walls, max) = (
            g.cities[&scene.city].wall_hp,
            g.city_max_wall_hp(&g.cities[&scene.city]),
        );
        think!(self.journal(), Military, Decision,
            "Breaker under a shield: the {body} holds the assault on {name} until the ram stands beside the walls ({} turn(s))",
            if eta == i32::MAX { "the ram has no shield yet; more than 2".to_string() } else { eta.to_string() };
            "walls {walls}/{max}: a melee blow without the ram beside the city lands 15% on them and takes the full reply";
            scene.city_pos);
    }

    /// A free tile beside the city for a melee body, the shield's own tile to
    /// come left to it; else the city's range two.
    fn shield_close_in(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        shield: Option<u32>,
        scene: &ShieldScene,
    ) -> Option<bool> {
        let here = g.units.get(&uid)?.pos;
        let reserved = shield
            .filter(|shield| *shield != uid)
            .and_then(|shield| Self::shield_arrival_tile(g, pid, shield, scene.city_pos));
        let goal = g
            .nbrs(scene.city_pos)
            .into_iter()
            .filter(|pos| {
                Some(*pos) != reserved
                    && *pos != scene.city_pos
                    && g.map
                        .get(*pos)
                        .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
                    && g.unit_can_traverse(uid, *pos)
                    && g.can_stop(uid, *pos)
                    && g.unit_ids_at(*pos)
                        .iter()
                        .all(|id| g.units[id].owner == pid)
            })
            .min_by_key(|pos| (g.wdist(here, *pos), g.tile_defense_bonus(*pos) <= 0.0, *pos));
        let next = match goal {
            Some(goal) => g.route_step(uid, goal, 0),
            None if g.wdist(here, scene.city_pos) > 2 => {
                super::siege_train::march_step(g, uid, scene.city_pos, 2)
            }
            None => return Some(self.base.fortify_or_stop(g, pid, uid)),
        }
        .filter(|next| g.can_move(uid, *next))?;
        Some(self.base.tactical_apply_move(g, pid, uid, next))
    }

    /// A melee body holding beside the city kills a defender beside it when
    /// the blow kills and it keeps [`BODY_STRIKE_FLOOR`].
    fn shield_favourable_kill(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        scene: &ShieldScene,
    ) -> Option<bool> {
        let unit = g.units.get(&uid)?;
        if unit.attacks_left <= 0 || unit.moves_left <= 0.0 {
            return None;
        }
        let mut targets: Vec<(Pos, u32)> = g
            .nbrs(unit.pos)
            .into_iter()
            .filter(|pos| *pos != scene.city_pos)
            .filter_map(|pos| Self::shield_enemy_soldier_at(g, pid, pos).map(|id| (pos, id)))
            .collect();
        targets.sort_unstable();
        for (pos, defender) in targets {
            if !g.melee_order_is_legal(pid, uid, pos) {
                continue;
            }
            let action = Action::Attack {
                unit: uid,
                target: pos,
            };
            let mut after = g.speculative_clone();
            if after.apply(pid, &action).is_err() {
                continue;
            }
            let killed = !after.units.contains_key(&defender);
            let keeps = after
                .units
                .get(&uid)
                .is_some_and(|survivor| survivor.hp >= BODY_STRIKE_FLOOR);
            if killed && keeps && g.apply(pid, &action).is_ok() {
                self.force_groups_dirty = true;
                return Some(true);
            }
        }
        None
    }

    /// A shooter of the force: a soldier beside the shield first, else the
    /// city, else close to range two (`close`) or wait just outside the
    /// city's strike.
    fn shielded_shooter_turn(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        shield: Option<u32>,
        scene: &ShieldScene,
        close: bool,
    ) -> Option<bool> {
        let unit = g.units.get(&uid)?.clone();
        let range = g.unit_attack_range(uid).max(1);
        if unit.attacks_left > 0 && unit.moves_left > 0.0 {
            let shield_pos = shield
                .and_then(|shield| g.units.get(&shield))
                .map(|s| s.pos);
            let mut threats: Vec<(i32, Pos)> = Vec::new();
            if let Some(at) = shield_pos {
                for pos in g.nbrs(at) {
                    if pos == scene.city_pos || g.wdist(unit.pos, pos) > range {
                        continue;
                    }
                    if let Some(id) = Self::shield_enemy_soldier_at(g, pid, pos) {
                        threats.push((g.units[&id].hp, pos));
                    }
                }
            }
            let threat = threats.into_iter().min();
            for target in threat
                .map(|(_, pos)| pos)
                .into_iter()
                .chain((g.wdist(unit.pos, scene.city_pos) <= range).then_some(scene.city_pos))
            {
                if g.apply(pid, &Action::Ranged { unit: uid, target }).is_ok() {
                    self.force_groups_dirty = true;
                    return Some(true);
                }
            }
        }
        if !close {
            return Some(self.shield_wait_outside(g, pid, uid, scene));
        }
        if g.wdist(unit.pos, scene.city_pos) > 2 && unit.moves_left > 0.0 {
            if let Some(next) = super::siege_train::march_step(g, uid, scene.city_pos, 2)
                .filter(|next| g.can_move(uid, *next))
            {
                return Some(self.base.tactical_apply_move(g, pid, uid, next));
            }
        }
        Some(self.base.fortify_or_stop(g, pid, uid))
    }

    // ------------------------------------------------------------------
    // item 4: the watch
    // ------------------------------------------------------------------

    /// `maintain_conquest_opening`, before its release checks: journal the
    /// breaker's loss since the last look, with where and to what, then
    /// look again. Nothing with the gene off.
    /// Whether the strike has already opened `city`'s walls: it has walls
    /// and none of their health is left. A Ram lost after that is no reason
    /// to yield: `opening-yields-to-walls` read the walls' ceiling, so the
    /// CI replay of the live Auckland board released two strikes "walled up
    /// ... no breaker is held" one turn after their Rams died beside walls
    /// that already stood at 0. `false` with the gene off.
    pub(super) fn shield_strike_opened_the_walls(
        &self,
        g: &Game,
        city: &crate::game::City,
    ) -> bool {
        self.breaker_walks_under_a_shield && g.city_max_wall_hp(city) > 0 && city.wall_hp <= 0
    }

    /// The patience window of a declared strike: `window`, or twice that
    /// while the strike has damaged the walls. The same replay released
    /// five of ten strikes as "not dented" three to six turns after their
    /// walls fell, the city at 110 to 154 health. `window` with the gene off.
    pub(super) fn shield_strike_patience(
        &self,
        g: &Game,
        city: &crate::game::City,
        window: u32,
    ) -> u32 {
        let max = g.city_max_wall_hp(city);
        if self.breaker_walks_under_a_shield && max > 0 && city.wall_hp < max {
            window.saturating_mul(2)
        } else {
            window
        }
    }

    pub(super) fn breaker_shield_watch(&mut self) {
        if !self.breaker_walks_under_a_shield {
            return;
        }
    }

    /// `advanced_units`, after the unit loop: where the breaker and its shield
    /// end our turn, and this turn's strikes beside the ram. Nothing with the
    /// gene off.
    pub(super) fn breaker_shield_note(&mut self) {
        if !self.breaker_walks_under_a_shield {
            return;
        }
        return;
    }

    /// Journal a lost breaker: captured where a soldier of theirs now stands
    /// on its tile, killed by the soldier of theirs beside it, else lost
    /// unseen.
    fn journal_breaker_loss(&self, g: &Game, pid: usize, memory: &BreakerShieldMemory) {
        if !self.journal().wants(crate::reasoning::Level::Decision) {
            return;
        }
        let kind = plain(memory.kind.as_str());
        let pos = memory.pos;
        let name = g.city_at(memory.city_pos).map_or_else(
            || "the walls".to_string(),
            |cid| g.cities[&cid].name.clone(),
        );
        let civ = |id: u32| g.players[g.units[&id].owner].civ.clone();
        let on_tile = g.unit_ids_at(pos).iter().copied().find(|id| {
            let unit = &g.units[id];
            unit.owner != pid && g.rules.units[unit.kind].class == "military"
        });
        let beside = g
            .nbrs(pos)
            .into_iter()
            .filter_map(|near| Self::shield_enemy_soldier_at(g, pid, near))
            .min();
        let cause = match (on_tile, beside) {
            (Some(id), _) => format!(
                "captured at {pos:?} by the {} of {}",
                plain(g.units[&id].kind.as_str()),
                civ(id)
            ),
            (None, Some(id)) => format!(
                "killed at {pos:?} by the {} of {} beside it",
                plain(g.units[&id].kind.as_str()),
                civ(id)
            ),
            (None, None) => format!("lost at {pos:?}; no soldier of theirs stands in sight there"),
        };
        let shield = match (memory.shield, memory.shield_kind) {
            (Some(id), Some(body)) => match g.units.get(&id) {
                Some(unit) if unit.owner == pid => format!(
                    "its shield, the {}, stands at {:?} with {} health",
                    plain(body.as_str()),
                    unit.pos,
                    unit.hp
                ),
                _ => format!("its shield, the {}, is gone too", plain(body.as_str())),
            },
            _ => "it had no shield".to_string(),
        };
        think!(self.journal(), Military, Decision,
            "Breaker under a shield: the {kind} is lost before {name}";
            "{cause}; {shield}";
            pos);
    }
}

#[cfg(test)]
mod tests;
