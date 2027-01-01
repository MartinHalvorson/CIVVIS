//! Experiment (`gene_screen --look-ahead N`): a seat plans the first look of
//! its next turn as soon as its turn is over, on the board as it then stands,
//! and opens the turn with whatever of that plan still fits. `N` ordinary looks
//! follow. A full round lies between the plan and its orders.
//!
//! It asks what the Steam mod would lose if its rivals did their first look
//! while the person is still playing.
use super::*;
use crate::ai::advanced::ObservedMovementMemory;
use std::collections::BTreeMap;

#[derive(Clone, Default)]
pub struct LookAhead {
    /// How many ordinary looks follow the early one; none is off. Ten more
    /// (`11`, `12`): and none at all in a turn that brought nothing new.
    pub looks: usize,
    /// Whether this seat's later looks open as the switch says (`again`).
    pub chosen: bool,
    /// `light`: the look about to come leaves the units where they are.
    pub light: bool,
    /// `tiny`: and with it everything but research, government, cards and Governors.
    pub tiny: bool,
    pub restore: bool,
    pub dispose: bool,
    plan: Option<Plan>,
    /// `what`: what a first look at the opened board would build.
    expected: Option<BTreeMap<u32, String>>,
}

#[derive(Clone)]
struct Plan {
    turn: u32,
    orders: Vec<(usize, Action)>,
    foreign: BTreeMap<u32, (Pos, i32)>,
    own: BTreeMap<u32, (Pos, i32)>,
    cities: BTreeMap<u32, (usize, i32)>,
    directives: Option<(f64, BTreeMap<u32, crate::game::CityDirective>)>,
    /// Where the units had walked before this plan, and the posts it drew: an
    /// order that is dropped was never given.
    walked: ObservedMovementMemory,
    posts: Vec<(u32, Pos)>,
    /// `adopt`: the plan stands as a whole or not at all.
    before: Option<Box<AdvancedAi>>,
    notes: Option<crate::game::Counters>,
    ground: Ground,
    /// `minors`: planned before the city-states moved.
    early: bool,
    /// What the empire is left with, by the plan.
    left: Left,
    /// Whether the plan holds a civic for known that the board did not.
    learned: bool,
    /// `sooner`: the orders for what a civic brings that will be done by then.
    sooner: Option<Vec<(usize, Action)>>,
}

/// What a plan leaves an empire with, to compare with the board it was carried out on.
#[derive(Clone)]
struct Left {
    policies: BTreeSet<String>,
    government: String,
    research: String,
    civic: String,
    queues: BTreeMap<u32, String>,
    envoys: i64,
}

impl Left {
    fn of(game: &Game, pid: usize) -> Self {
        let me = &game.players[pid];
        Self {
            policies: me.policies.iter().map(|one| one.to_string()).collect(),
            government: format!("{:?}", me.government),
            research: format!("{:?}", me.research),
            civic: format!("{:?}", me.civic),
            queues: (game.cities.values())
                .filter(|city| city.owner == pid)
                .map(|city| (city.id, format!("{:?}", city.queue.first())))
                .collect(),
            envoys: me.envoys_free as i64,
        }
    }
}

/// What a plan rests on: `adopt` compares it with the board of the turn.
#[derive(Clone, Debug, Default, PartialEq)]
struct Ground {
    wars: Vec<usize>,
    own: Vec<(String, Pos)>,
    hurt: BTreeMap<u32, i32>,
    cities: BTreeMap<u32, i32>,
    known: (usize, usize),
    /// What waits for a choice: idle cities, no research, no civic, envoys.
    open: (Vec<u32>, bool, bool, i64),
    /// Units of enemies and barbarians, with where they stand and their health.
    hostile: BTreeMap<u32, (Pos, i32)>,
    /// Offers that wait for this seat's answer, and whom it has met.
    offers: BTreeSet<u32>,
    met: usize,
}

impl Ground {
    fn of(view: &Game, pid: usize) -> Self {
        let mut own: Vec<(String, Pos)> = view
            .units
            .values()
            .filter(|unit| unit.owner == pid)
            .map(|unit| (unit.kind.to_string(), unit.pos))
            .collect();
        own.sort();
        Self {
            offers: view
                .pending_deals
                .iter()
                .filter(|deal| deal.to == pid)
                .map(|deal| deal.id)
                .collect(),
            met: view.players[pid].met.len(),
            wars: (0..view.players.len())
                .filter(|other| *other != pid && view.is_at_war(pid, *other))
                .collect(),
            own,
            hurt: view
                .units
                .values()
                .filter(|unit| unit.owner == pid)
                .map(|unit| (unit.id, unit.hp))
                .collect(),
            cities: view
                .cities
                .values()
                .filter(|city| city.owner == pid)
                .map(|city| (city.id, city.hp))
                .collect(),
            known: (
                view.players[pid].techs.len(),
                view.players[pid].civics.len(),
            ),
            open: (
                view.cities
                    .values()
                    .filter(|city| city.owner == pid && city.queue.is_empty())
                    .map(|city| city.id)
                    .collect(),
                view.players[pid].research.is_none(),
                view.players[pid].civic.is_none(),
                view.players[pid].envoys_free as i64,
            ),
            hostile: view
                .units
                .values()
                .filter(|unit| unit.owner != pid && view.is_at_war(pid, unit.owner))
                .map(|unit| (unit.id, (unit.pos, unit.hp)))
                .collect(),
        }
    }

    /// Why a plan made on `self` does not stand on `now`.
    fn broken_by(&self, now: &Self, view: &Game, pid: usize) -> Option<&'static str> {
        if self.wars != now.wars {
            return Some("wars");
        }
        // `lenient`: what was finished or is new asks for a later look, not for
        // another plan. Only a unit that is gone or stands elsewhere breaks it.
        let lenient = told("lenient");
        let gone = || {
            let mut left = now.own.clone();
            self.own.iter().any(|one| {
                if one.0 == "trader" || one.0 == "spy" {
                    return false;
                }
                match left.iter().position(|is| is == one) {
                    Some(at) => {
                        left.swap_remove(at);
                        false
                    }
                    None => true,
                }
            })
        };
        // `tough`: from the turn on that `stop` names, a unit that is gone or hurt breaks
        // no plan. Its own orders fall away with it.
        let tough = told("tough") && stop().is_some_and(|end| view.turn >= end);
        if (!lenient && self.own != now.own) || (lenient && gone()) {
            if !tough {
                return Some("units");
            }
            count_ground("tough: units", view.turn);
        } else if self
            .hurt
            .iter()
            .any(|(id, hp)| now.hurt.get(id).is_some_and(|is| is + 10 < *hp))
        {
            if !tough {
                return Some("hurt");
            }
            count_ground("tough: hurt", view.turn);
        }
        if self.cities.len() != now.cities.len()
            || self
                .cities
                .iter()
                .any(|(id, hp)| now.cities.get(id).is_none_or(|is| is + 10 < *hp))
        {
            return Some("cities");
        }
        if !lenient && self.known != now.known {
            return Some("known");
        }
        if !lenient && self.open != now.open {
            return Some("open");
        }
        // `latenear`: from that turn on no enemy breaks a plan either.
        if told("latenear") && stop().is_some_and(|end| view.turn >= end) {
            return None;
        }
        let near = near();
        let close = |spot: Pos| {
            view.units
                .values()
                .filter(|unit| unit.owner == pid)
                .map(|unit| unit.pos)
                .chain(
                    view.cities
                        .values()
                        .filter(|city| city.owner == pid)
                        .map(|city| city.pos),
                )
                .any(|own| crate::hex::distance(own, spot) <= near)
        };
        let differs = |a: &BTreeMap<u32, (Pos, i32)>, b: &BTreeMap<u32, (Pos, i32)>| {
            a.iter()
                .any(|(id, was)| b.get(id) != Some(was) && close(was.0))
        };
        (differs(&self.hostile, &now.hostile) || differs(&now.hostile, &self.hostile))
            .then_some("hostile")
    }
}

/// An order for a unit stands while nothing foreign within this many tiles of
/// where the unit is or goes came, left, moved or was hurt.
const NEAR: i32 = 4;

type Seen = BTreeMap<u32, (Pos, i32)>;

/// Switches of the study, given once: `--look-ahead 102:fresh,near=2`.
/// `fresh` plans on the board of the turn itself: the control without age.
/// `forget` gives the seat its memory from before the early plan back.
/// `units`, `empire`, `none` carry out only those of its orders.
pub static SWITCHES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();

fn told(word: &str) -> bool {
    SWITCHES
        .get()
        .is_some_and(|given| given.iter().any(|one| one == word))
}

/// Whether a chosen seat looks again after a frame, where the seat's own rule
/// says `changed`. `loose`: as the mod did to version 17, whenever a unit went
/// somewhere and one can still move, for plots that come into sight or leave it
/// count as news there. `strikes`: never for ground alone. `single`: never.
pub(super) fn again(
    ai: &AdvancedAi,
    game: &Game,
    pid: usize,
    changed: bool,
    moved: bool,
    _explored: bool,
) -> bool {
    if !ai.look_ahead.chosen {
        count_ground(
            if changed {
                "others: a later look"
            } else {
                "others: no look"
            },
            game.turn,
        );
        changed
    } else if told("loose") {
        changed
            || (moved
                && game
                    .units
                    .values()
                    .any(|unit| unit.owner == pid && unit.moves_left > 0.0))
    } else if told("strikes") {
        changed && STRUCK.get()
    } else if let Some(from) = since() {
        // `late=N`: from turn N on new ground alone opens no look.
        // `stop=N`: from turn N on nothing does, with `strike` an attack still.
        changed
            && (told("strike") || stop().is_none_or(|end| game.turn < end))
            && (game.turn < from || STRUCK.get() && useful(game, pid))
    } else {
        changed && !told("single")
    }
}

thread_local! {
    /// Whether the last frame changed more than the known ground.
    pub(super) static STRUCK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// `act=N`: whether another look can still do something. A soldier can move or
/// strike with an enemy within N tiles, or something waits for a choice.
fn useful(game: &Game, pid: usize) -> bool {
    let Some(reach) = (1..=12).find(|n| told(&format!("act={n}"))) else {
        return true;
    };
    let me = &game.players[pid];
    let idle = game
        .cities
        .values()
        .any(|city| city.owner == pid && city.queue.is_empty());
    let why = if idle || me.research.is_none() || me.civic.is_none() {
        "act: a choice"
    } else {
        let hostile: Vec<Pos> = {
            let view = game.player_decision_view(pid);
            view.units
                .values()
                .filter(|unit| unit.owner != pid && view.is_at_war(pid, unit.owner))
                .map(|unit| unit.pos)
                .chain(
                    view.cities
                        .values()
                        .filter(|city| city.owner != pid && view.is_at_war(pid, city.owner))
                        .map(|city| city.pos),
                )
                .collect()
        };
        let close = |spot: Pos| {
            hostile
                .iter()
                .any(|at| crate::hex::distance(*at, spot) <= reach)
        };
        if game.units.values().any(|unit| {
            unit.owner == pid
                && unit.moves_left > 0.0
                && game.rules.units[unit.kind].class == "military"
                && close(unit.pos)
        }) {
            "act: a soldier"
        } else {
            "act: nothing"
        }
    };
    count_ground(why, game.turn);
    why != "act: nothing"
}

/// `quiet`; with `lateq` only from the turn on that `late` names.
fn quiet(turn: u32) -> bool {
    told("quiet") && (!told("lateq") || since().is_some_and(|from| turn >= from))
}

fn since() -> Option<u32> {
    SWITCHES
        .get()?
        .iter()
        .find_map(|one| one.strip_prefix("late=")?.parse().ok())
}

fn stop() -> Option<u32> {
    SWITCHES
        .get()?
        .iter()
        .find_map(|one| one.strip_prefix("stop=")?.parse().ok())
}

fn left_out(name: &str) -> bool {
    SWITCHES.get().is_some_and(|given| {
        given
            .iter()
            .filter_map(|one| one.strip_prefix("drop="))
            .any(|word| name == word)
    })
}

fn near() -> i32 {
    (0..=12)
        .find(|n| told(&format!("near={n}")))
        .unwrap_or(NEAR)
}

fn units(view: &Game, pid: usize, own: bool) -> Seen {
    view.units
        .values()
        .filter(|unit| (unit.owner == pid) == own && (own || unit.kind != "trader"))
        .map(|unit| (unit.id, (unit.pos, unit.hp)))
        .collect()
}

fn cities(view: &Game) -> BTreeMap<u32, (usize, i32)> {
    view.cities
        .values()
        .map(|city| (city.id, (city.owner, city.hp)))
        .collect()
}

pub(super) fn plan(ai: &mut AdvancedAi, game: &mut Game, pid: usize, turn: u32) {
    if !told("fresh") && !told("person") {
        plan_now(ai, game, pid, turn);
    }
    // `minors`: the early boards are of the time before the city-states and barbarians
    // move, when the last major has had its turn.
    let major = |id: usize| game.players[id].alive && game.players[id].is_major();
    if told("minors") && major(pid) && !(pid + 1..game.players.len()).any(major) {
        game.flush_deferred_visibility_if_pending();
        CLOSED.set(Some(game.clone()));
    }
}

/// `calm=N`: whether nothing hostile stands within N tiles of what the seat owns.
fn calm(view: &Game, pid: usize) -> bool {
    let far = SWITCHES.get().and_then(|given| {
        (given.iter()).find_map(|one| one.strip_prefix("calm=")?.parse::<i32>().ok())
    });
    let Some(far) = far else { return true };
    let own = |pos: Pos| {
        (view.units.values())
            .filter(|unit| unit.owner == pid)
            .map(|unit| unit.pos)
            .chain(
                (view.cities.values())
                    .filter(|city| city.owner == pid)
                    .map(|city| city.pos),
            )
            .any(|own| crate::hex::distance(own, pos) <= far)
    };
    !(view.units.values())
        .any(|unit| unit.owner != pid && view.is_at_war(pid, unit.owner) && own(unit.pos))
}

thread_local! {
    /// `person`: the board as player 0's turn opened. A game stays on its thread.
    static OPENED: std::cell::RefCell<Option<Game>> = const { std::cell::RefCell::new(None) };
    /// `minors`: the board as the last major's turn closed.
    static CLOSED: std::cell::RefCell<Option<Game>> = const { std::cell::RefCell::new(None) };
}

fn plan_now(ai: &mut AdvancedAi, game: &mut Game, pid: usize, turn: u32) {
    if ai.look_ahead.looks == 0 || game.winner.is_some() || !game.players[pid].alive {
        return;
    }
    // `settled=N`: nobody plans ahead with fewer than N cities before turn 60.
    let settled = SWITCHES.get().and_then(|given| {
        (given.iter()).find_map(|one| one.strip_prefix("settled=")?.parse::<usize>().ok())
    });
    let held = || {
        game.cities
            .values()
            .filter(|city| city.owner == pid)
            .count()
    };
    if settled.is_some_and(|enough| game.turn < 60 && held() < enough) {
        return;
    }
    let mut view = if told("person") {
        OPENED.with_borrow(|board| {
            board
                .as_ref()
                .filter(|board| board.turn == game.turn)
                .map(|board| board.player_decision_view(pid))
        })
    } else {
        Some(game.player_decision_view(pid))
    };
    let mut early = false;
    if told("minors") {
        let before = CLOSED.with_borrow(|board| {
            board
                .as_ref()
                .filter(|board| board.turn + 1 == game.turn)
                .map(|board| board.player_decision_view(pid))
        });
        // A session of the World Congress that opened or closed since is news that no plan
        // made before it knows. The mod does not plan then either (`meets`).
        let session = |board: &Game| board.congress.as_ref().map(|open| open.convened);
        let before = before.filter(|before| {
            let same = session(before) == session(game);
            if !same {
                count_ground("early: a session between", game.turn);
            }
            same
        });
        if let Some(before) = before.filter(|before| calm(before, pid)) {
            view = Some(before);
            early = true;
        }
    }
    let Some(mut view) = view.take() else {
        return;
    };
    let civics = view.players[pid].civics.len();
    let mut rolled = None;
    if !told("fresh") {
        view.current = pid;
        view.turn = turn + 1;
        // `roll`: the seat's own turn opens on the view as the rules open it.
        if told("roll") {
            // `untree`: builds that finish are foreseen, techs and civics are not.
            let was = view.players[pid].clone();
            view.open_a_look_ahead(pid);
            let opened = &view.players[pid];
            if told("sooner") && opened.civics.len() > civics && opened.civic.is_none() {
                rolled = Some((
                    opened.clone(),
                    opened.envoys_free as i64 - was.envoys_free as i64,
                ));
            }
            // `uncivic`: only the civic, with its Envoys, is left to a later look.
            if told("uncivic") {
                let to = &mut view.players[pid];
                to.civics = was.civics.clone();
                to.civic = was.civic.clone();
                to.civic_progress = was.civic_progress;
                to.envoys_free = was.envoys_free;
                view.board_written();
            }
            // `unenvoy`: a finished civic is foreseen, and its Envoys are not.
            if told("unenvoy") {
                view.players[pid].envoys_free = was.envoys_free;
                view.board_written();
            }
            if told("untree") {
                let to = &mut view.players[pid];
                to.techs = was.techs.clone();
                to.civics = was.civics.clone();
                to.research = was.research.clone();
                to.civic = was.civic.clone();
                to.envoys_free = was.envoys_free;
                view.board_written();
            }
        } else {
            // `income`, `tree`: only that part of the opening is foreseen.
            let opened = (told("income") || told("tree") || told("full")).then(|| {
                let mut opened = view.clone();
                opened.open_a_look_ahead(pid);
                opened
            });
            view.rest_for_a_look_ahead(pid);
            if let Some(opened) = opened {
                let (to, from) = (&mut view.players[pid], &opened.players[pid]);
                if told("income") {
                    to.gold = from.gold;
                    to.faith = from.faith;
                    to.gold_per_turn = from.gold_per_turn;
                }
                if told("tree") {
                    to.techs = from.techs.clone();
                    to.civics = from.civics.clone();
                    to.research = from.research.clone();
                    to.civic = from.civic.clone();
                    to.envoys_free = from.envoys_free;
                }
                view.board_written();
            }
        }
    }
    let memory = told("forget").then(|| ai.clone());
    let before = told("adopt").then(|| Box::new(ai.clone()));
    let walked = ai.observed_movement_memory();
    // A civic finished on the way into the turn opens the policy cards. That a plan deals
    // some is no change on the board: left in the seat's notes, it closed the window of the
    // very turn that was to carry the cards out.
    let window = ai.policy_window.clone();
    ai.policy_window.open(&mut view, pid);
    if let Some(memory) = before.as_ref().filter(|_| view.is_finished()) {
        *ai = (**memory).clone();
        count_ground("over", game.turn);
        return;
    }
    let ground = if told("adopt") {
        Ground::of(&view, pid)
    } else {
        Ground::default()
    };
    view.set_planning_role(crate::game::PlanningRole::Seat);
    block_refused_city_sites(&mut view, &ai.refused_city_sites);
    if view.observed_settlement_loyalty.is_none() && game.player_has_settler(pid) {
        view.observed_settlement_loyalty = Some(game.board_settler_lens_cached(pid));
    }
    ai.expect_standing_production(false);
    ai.view_yields.begin(&mut view);
    view.plan_on_the_shown_research_tree(pid, &mut ai.research_belief);
    let mapped = view.units.keys().map(|id| (*id, i64::from(*id))).collect();
    let (foreign, own) = (units(&view, pid, false), units(&view, pid, true));
    let cities = cities(&view);
    // `asfound`: what `sooner` chooses is chosen on the board as the plan found it.
    let fresh = told("asfound").then(|| view.clone());
    let finishing = begin_player_turn(ai, &mut view, pid, &mapped);
    // A volley is fired before the rest is planned: that turn is played live.
    if let Some(memory) = before.as_ref().filter(|_| {
        // The view has already seen the volley land: ask for its orders alone.
        finishing
            .execution
            .iter()
            .any(|(_, orders)| !orders.is_empty())
    }) {
        *ai = (**memory).clone();
        count_ground("volley", game.turn);
        return;
    }
    let deck = view.players[pid].policies.clone();
    let begin = plan_ordinary(ai, &mut view, pid);
    // `twice`: where a finished civic would open a later look, that look is planned ahead
    // too, on the board as the first plan leaves it.
    let twice = told("twice") && view.players[pid].civics.len() > civics;
    if twice && !view.is_finished() {
        let first = view.log.len();
        view.current = pid;
        view.turn = turn + 1;
        ai.policy_window.note(&view, pid, &deck);
        ai.policy_window.open(&mut view, pid);
        ai.expect_standing_production(true);
        let mapped = view.units.keys().map(|id| (*id, i64::from(*id))).collect();
        let finishing = begin_player_turn(ai, &mut view, pid, &mapped);
        if let Some(memory) = before.as_ref().filter(|_| {
            finishing
                .execution
                .iter()
                .any(|(_, orders)| !orders.is_empty())
        }) {
            *ai = (**memory).clone();
            count_ground("volley, second", game.turn);
            return;
        }
        plan_ordinary(ai, &mut view, pid);
        count_ground("planned twice", game.turn);
        let more = view
            .log
            .since(first)
            .filter(|(seat, action)| *seat == pid && !matches!(action, Action::EndTurn));
        if more.count() == 0 {
            count_ground("planned twice for nothing", game.turn);
        }
    }
    ai.view_yields.count(&view);
    let directives = (game.players[pid].citizen_food_bias.to_bits()
        != view.players[pid].citizen_food_bias.to_bits()
        || game.players[pid].city_directives != view.players[pid].city_directives)
        .then(|| {
            (
                view.players[pid].citizen_food_bias,
                view.players[pid].city_directives.clone(),
            )
        });
    let orders: Vec<(usize, Action)> = view.log.since(begin).cloned().collect();
    for (_, order) in orders.iter().filter(|(seat, _)| *seat == pid) {
        let kind = match order {
            Action::Move { .. } | Action::MoveTo { .. } => "order: move",
            Action::Fortify { .. } => "order: fortify",
            _ => "order: other",
        };
        count_ground(kind, game.turn);
    }
    count_ground("order: plans", game.turn);
    let notes = view.players[pid].counters.clone();
    let posts = ai.snapshot_planned_post_positions(&view);
    let left = Left::of(&view, pid);
    let learned = view.players[pid].civics.len() > civics;
    // `sooner`: from the turn on that `stop` names, what a civic brings that will be done
    // by then is chosen now, by a copy of the seat's mind on the board as the plan leaves
    // it. Where none will be, the same for the technology under study, in case that an
    // Eureka completes it.
    let late = told("sooner") && stop().is_some_and(|end| turn + 1 >= end) && !view.is_finished();
    let studied = (view.players[pid].research.clone()).filter(|_| {
        let mut chosen = orders.iter().filter(|(seat, _)| *seat == pid);
        !chosen.any(|(_, action)| matches!(action, Action::Research { .. }))
    });
    let mut chosen = (false, false);
    for (_, action) in orders.iter().filter(|(seat, _)| *seat == pid) {
        match action {
            Action::Civic { .. }
            | Action::Government { .. }
            | Action::SlotPolicy { .. }
            | Action::UnslotPolicy { .. } => chosen.0 = true,
            Action::AppointGovernor { .. }
            | Action::PromoteGovernor { .. }
            | Action::AssignGovernor { .. }
            | Action::ReassignGovernor { .. } => chosen.1 = true,
            _ => {}
        }
    }
    // `both`: a civic and a technology that are done at once are each chosen for, and a
    // civic not where the plan has chosen cards or a government.
    let both = told("both");
    if both && chosen.0 {
        rolled = None;
    }
    let late = late && !(fresh.is_some() && rolled.is_some() && chosen.0);
    let governs = (fresh.is_some() || both) && chosen.1;
    if let Some(fresh) = fresh {
        view = fresh;
    }
    let parts = [
        rolled.is_some(),
        studied.is_some() && (both || rolled.is_none()),
    ];
    let mut parts: Vec<bool> = [true, false]
        .into_iter()
        .zip(parts)
        .filter(|part| part.1)
        .map(|part| part.0)
        .collect();
    if parts.len() == 2 {
        count_ground("sooner: a civic and a technology", game.turn);
    }
    parts.retain(|_| late);
    let as_planned = view;
    let sooner: Vec<(usize, Action)> = parts
        .iter()
        .flat_map(|civic| {
            let civic = *civic;
            let mut view = as_planned.clone();
            let mut mind = ai.clone();
            let rolled = rolled.clone().filter(|_| civic);
            let studied = studied.clone();
            let to = &mut view.players[pid];
            if let Some((opened, envoys)) = rolled {
                to.civics = opened.civics.clone();
                to.civic = None;
                to.civic_progress = opened.civic_progress;
                to.civic_overflow = opened.civic_overflow;
                to.envoys_free = (to.envoys_free as i64 + envoys).max(0) as _;
            } else if let Some(studied) = studied {
                to.techs.insert(crate::name::Name::new(&studied));
                to.research = None;
                to.research_progress = 0.0;
            }
            view.board_written();
            view.current = pid;
            view.turn = turn + 1;
            mind.policy_window.open(&mut view, pid);
            mind.expect_standing_production(true);
            (mind.look_ahead.light, mind.look_ahead.tiny) = (true, true);
            let mapped = view.units.keys().map(|id| (*id, i64::from(*id))).collect();
            begin_player_turn(&mut mind, &mut view, pid, &mapped);
            let begin = plan_ordinary(&mut mind, &mut view, pid);
            count_ground(
                if civic {
                    "sooner: planned a civic"
                } else {
                    "sooner: planned a technology"
                },
                game.turn,
            );
            let mut title = false;
            view.log
                .since(begin)
                .filter(|(seat, _)| *seat == pid)
                // Its Envoys are left to the turn, and of the Governors all but one title.
                .filter(|(_, action)| match action {
                    Action::Research { .. } => !civic,
                    Action::Civic { .. }
                    | Action::Government { .. }
                    | Action::SlotPolicy { .. }
                    | Action::UnslotPolicy { .. } => civic,
                    Action::AppointGovernor { .. } | Action::PromoteGovernor { .. } => {
                        civic && !governs && !std::mem::replace(&mut title, true)
                    }
                    _ => false,
                })
                .cloned()
                .collect::<Vec<_>>()
        })
        .collect();
    let sooner = (!parts.is_empty()).then_some(sooner);
    drop(as_planned);
    let mut kept_notes = None;
    if let Some(memory) = memory {
        *ai = memory;
    } else if told("adopt") {
        kept_notes = Some(notes);
    } else {
        game.players[pid].counters.adopt_notes(&notes);
    }
    ai.policy_window = window;
    ai.look_ahead.plan = Some(Plan {
        turn: turn + 1,
        orders,
        foreign,
        own,
        cities,
        directives,
        walked,
        posts,
        before,
        notes: kept_notes,
        ground,
        early,
        left,
        learned,
        sooner,
    });
}

/// Which look of the turn comes next: 0 without an early one.
pub(super) fn play(
    ai: &mut AdvancedAi,
    game: &mut Game,
    pid: usize,
    refused: &mut Vec<(u32, Item)>,
) -> usize {
    if told("person") && pid == 0 {
        game.flush_deferred_visibility_if_pending();
        OPENED.set(Some(game.clone()));
        return 0;
    }
    if (told("fresh") || told("person")) && ai.look_ahead.looks > 0 {
        game.flush_deferred_visibility_if_pending();
        plan_now(ai, game, pid, game.turn - 1);
    }
    let Some(plan) = ai.look_ahead.plan.take() else {
        return 0;
    };
    if plan.turn != game.turn || game.current != pid {
        return 0;
    }
    let mut waiting = false;
    if let Some(memory) = plan.before {
        game.flush_deferred_visibility_if_pending();
        let now = game.player_decision_view(pid);
        let why = if told("never") {
            Some("never")
        } else {
            let is = Ground::of(&now, pid);
            let answers = is.met > plan.ground.met || !is.offers.is_subset(&plan.ground.offers);
            if answers {
                count_ground("answers", game.turn);
            }
            waiting = answers
                || told("lenient")
                    && !quiet(game.turn)
                    && (is.known != plan.ground.known
                        || is.own.len() > plan.ground.own.len()
                        || !is.open.0.is_empty()
                        || is.open.1
                        || is.open.2
                        || is.open.3 > 0);
            plan.ground.broken_by(&is, &now, pid)
        };
        drop(now);
        count_ground(why.unwrap_or("adopted"), game.turn);
        if told("minors") {
            count_ground(
                match (plan.early, why.is_some()) {
                    (true, false) => "early, held",
                    (true, true) => "early, broken",
                    (false, false) => "opened, held",
                    (false, true) => "opened, broken",
                },
                game.turn,
            );
        }
        if why.is_some() {
            *ai = *memory;
            return 0;
        }
        if told("compare") {
            ai.look_ahead.expected = Some(compare(*memory, game, pid, &plan.orders));
        }
        if let Some(notes) = &plan.notes {
            game.players[pid].counters.adopt_notes(notes);
        }
    }
    game.flush_deferred_visibility_if_pending();
    ai.policy_window.open(game, pid);
    let deck = game.players[pid].policies.clone();
    let now = game.player_decision_view(pid);
    let (foreign, own, cities_now) = (
        units(&now, pid, false),
        units(&now, pid, true),
        cities(&now),
    );
    drop(now);
    // Where something foreign came, left, moved or was hurt.
    let mut stirred: Vec<Pos> = Vec::new();
    for (id, was) in &plan.foreign {
        if foreign.get(id) != Some(was) {
            stirred.push(was.0);
            stirred.extend(foreign.get(id).map(|is| is.0));
        }
    }
    stirred.extend(
        foreign
            .iter()
            .filter(|(id, _)| !plan.foreign.contains_key(id))
            .map(|(_, is)| is.0),
    );
    for (id, was) in &plan.cities {
        if cities_now.get(id) != Some(was) {
            stirred.extend(game.cities.get(id).map(|city| city.pos));
        }
    }
    let calm = |pos: Pos| {
        stirred
            .iter()
            .all(|spot| crate::hex::distance(*spot, pos) > near())
    };
    let mut strangers = false;
    let mut dropped = BTreeSet::new();
    let mut kept: Vec<(usize, Action)> = Vec::new();
    let (mut asked, mut followed, mut fresh_state) = (0i64, 0i64, 0i64);
    for (seat, action) in &plan.orders {
        if *seat != pid || matches!(action, Action::EndTurn) {
            continue;
        }
        let told = serde_json::to_value(action).unwrap_or_default();
        let name = told["type"].as_str().unwrap_or_default();
        if self::told("adopt") {
            // A unit of this very turn has another number on the board.
            let told_id = told["unit"].as_u64().map(|id| id as u32);
            if self::left_out(name) {
                continue;
            }
            let ghost = told_id.filter(|id| !own.contains_key(id));
            let Some(ghost) = ghost else {
                kept.push((*seat, action.clone()));
                continue;
            };
            let place = plan.own.get(&ghost).map(|was| was.0);
            let real = place.and_then(|place| {
                own.iter()
                    .find(|(id, is)| is.0 == place && !plan.own.contains_key(id))
                    .map(|(id, _)| *id)
            });
            // `noghost`: the mod cannot give a unit orders before it exists.
            let Some(real) = real.filter(|_| !self::told("noghost")) else {
                strangers = true;
                continue;
            };
            let mut told = told.clone();
            told["unit"] = real.into();
            if let Ok(action) = serde_json::from_value(told) {
                kept.push((*seat, action));
            }
            continue;
        }
        if [
            "war", "peace", "denounce", "alliance", "friend", "deal", "vote",
        ]
        .iter()
        .any(|word| name.contains(word))
        {
            fresh_state += 1;
            continue;
        }
        let for_unit = told["unit"].is_u64();
        // `drop=WORD`: orders of that name are left to the turn.
        if self::left_out(name) {
            continue;
        }
        if self::told("none")
            || (self::told("units") && !for_unit)
            || (self::told("empire") && for_unit)
        {
            continue;
        }
        if let Some(unit) = told["unit"].as_u64().map(|id| id as u32) {
            asked += 1;
            let target = ["to", "target", "pos"]
                .iter()
                .find_map(|key| serde_json::from_value::<Pos>(told[*key].clone()).ok());
            let stands = match (plan.own.get(&unit), own.get(&unit)) {
                (Some(was), Some(is)) => {
                    was.0 == is.0 && is.1 + 10 >= was.1 && calm(is.0) && target.is_none_or(&calm)
                }
                _ => false,
            };
            if !stands || dropped.contains(&unit) {
                dropped.insert(unit);
                continue;
            }
            followed += 1;
        }
        kept.push((*seat, action.clone()));
    }
    for (name, count) in [
        ("ahead:unit_orders", asked),
        ("ahead:unit_orders_kept", followed),
        ("ahead:orders_kept", kept.len() as i64),
        ("ahead:left_to_the_turn", fresh_state),
        ("ahead:turns", 1),
    ] {
        *game.players[pid].counters.entry(name.into()).or_default() += count;
    }
    if let Some((bias, directives)) = plan.directives {
        game.players[pid].citizen_food_bias = bias;
        game.players[pid].city_directives = directives;
        game.owner_yields_written(pid);
    }
    if told("adopt") {
        // As the frame of `take_turn_deferred` from here on, step by step.
        let mut executed_movement = Vec::new();
        let ordinary: Vec<&(usize, Action)> = if ai.districts_price_the_improvement_on() {
            final_production_only(kept.iter())
        } else {
            kept.iter().collect()
        };
        let (refused_before, cities) = (refused.len(), game.player_city_ids(pid));
        let (changed, stepped) = execute_past_refusals(
            game,
            pid,
            ordinary,
            false,
            &mut executed_movement,
            refused,
            &mut ai.refused_city_sites,
        );
        ai.note_frame_steps_past_a_refusal(game, pid, &stepped);
        {
            let is = Left::of(game, pid);
            let was = &plan.left;
            let names: [&'static str; 6] = if plan.learned {
                [
                    "civic: cards",
                    "civic: government",
                    "civic: research",
                    "civic: civic",
                    "civic: queues",
                    "civic: envoys",
                ]
            } else {
                [
                    "plain: cards",
                    "plain: government",
                    "plain: research",
                    "plain: civic",
                    "plain: queues",
                    "plain: envoys",
                ]
            };
            count_ground(
                if plan.learned {
                    "civic: plans"
                } else {
                    "plain: plans"
                },
                game.turn,
            );
            for (name, differs) in names.into_iter().zip([
                is.policies != was.policies,
                is.government != was.government,
                is.research != was.research,
                is.civic != was.civic,
                is.queues != was.queues,
                is.envoys != was.envoys,
            ]) {
                if differs {
                    count_ground(name, game.turn);
                }
            }
            if is.policies != was.policies && std::env::var_os("CIVVIS_AHEAD_DECK").is_some() {
                eprintln!(
                    "DECK turn {} seat {pid} learned {} plan {:?} is {:?} refused {}",
                    game.turn,
                    plan.learned,
                    was.policies.difference(&is.policies).collect::<Vec<_>>(),
                    is.policies.difference(&was.policies).collect::<Vec<_>>(),
                    refused.len() - refused_before,
                );
            }
        }
        ai.production_stands = !told("weigh")
            && refused.len() == refused_before
            && game.player_city_ids(pid) == cities;
        ai.policy_window.note(game, pid, &deck);
        ai.reconcile_observed_movement(game, plan.walked, &executed_movement);
        ai.drop_unheld_posts_from_snapshot(&plan.posts, game);
        let changed = if since().is_some_and(|from| game.turn >= from) {
            changed && STRUCK.get() && useful(game, pid)
        } else {
            changed
        };
        let refusal = refused.len() > refused_before || !stepped.is_empty();
        if refusal {
            count_ground("refusal", game.turn);
        }
        // `quiet`: only what the plan's own orders have left open asks for a look.
        let open = |game: &Game| {
            let me = &game.players[pid];
            if me.research.is_none() || me.civic.is_none() {
                Some("open: research, civic")
            } else if (game.cities.values()).any(|city| city.owner == pid && city.queue.is_empty())
            {
                Some("open: idle city")
            } else if me.envoys_free as i64 > plan.ground.open.3 && !told("waitenvoys") {
                Some("open: envoys")
            } else if own.len() > plan.own.len() && !told("waitunits") {
                Some("open: new unit")
            } else {
                None
            }
        };
        let mut left = quiet(game.turn).then(|| open(game)).flatten();
        if left == Some("open: research, civic") && stop().is_some_and(|end| game.turn >= end) {
            let me = &game.players[pid];
            let (studies, learns) = (me.research.is_none(), me.civic.is_none());
            let orders: Vec<_> = (plan.sooner.iter().flatten())
                .filter(|(_, action)| match action {
                    Action::Research { .. } => studies,
                    _ => learns,
                })
                .collect();
            if orders.is_empty() {
                count_ground("sooner: not foreseen", game.turn);
            } else {
                let deck = game.players[pid].policies.clone();
                let (_, stepped) = execute_past_refusals(
                    game,
                    pid,
                    orders,
                    false,
                    &mut Vec::new(),
                    refused,
                    &mut ai.refused_city_sites,
                );
                ai.policy_window.note(game, pid, &deck);
                left = open(game);
                count_ground(
                    match (left.is_some(), stepped.is_empty()) {
                        (true, _) => "sooner: something is open yet",
                        (false, true) => "sooner: stood",
                        (false, false) => "sooner: stood, with a refusal",
                    },
                    game.turn,
                );
            }
        } else if plan.sooner.is_some() {
            count_ground("sooner: not needed", game.turn);
        }
        for (why, is) in [
            ("why: struck", changed),
            ("why: ghost", strangers),
            ("why: answers", waiting),
            (left.unwrap_or("open: nothing"), true),
        ] {
            if is {
                count_ground(why, game.turn);
            }
        }
        // `wait`: a unit of this very turn, like an Envoy, has its orders next turn.
        let strangers = strangers && !(told("waitunits") && quiet(game.turn));
        // `stop=N`: from turn N on only what has nothing to do opens a look. `strike`
        // keeps the one after an attack too, `offer` the one for an answer.
        let on = if stop().is_some_and(|end| game.turn >= end) {
            left.is_some() || told("strike") && changed || told("offer") && waiting
        } else {
            changed
                || left.is_some()
                || strangers
                || waiting
                || told("second")
                || told("refused") && refusal
        };
        count_ground(if on { "a later look" } else { "no look" }, game.turn);
        if on {
            // `light`: such a look settles what the empire has to decide and leaves the
            // units where the plan put them.
            // `civiconly`: only where nothing but a civic or a technology is to be chosen.
            // `restore`: what the units were about is remembered as it was before that look.
            // `dispose`: a city just taken is still kept, razed or given back.
            ai.look_ahead.light = told("light")
                && stop().is_some_and(|end| game.turn >= end)
                && (!told("civiconly") || left == Some("open: research, civic"));
            ai.look_ahead.tiny = told("tiny");
            ai.look_ahead.restore = ai.look_ahead.light && told("restore");
            ai.look_ahead.dispose = told("dispose");
            record_replan(game, pid);
            return 1;
        }
        return REPLAN_FRAMES + 1;
    }
    let mut moved = Vec::new();
    let (before, cities) = (refused.len(), game.player_city_ids(pid));
    let whole = dropped.is_empty() && own.keys().all(|id| plan.own.contains_key(id));
    let (changed, _) = execute_past_refusals(
        game,
        pid,
        kept.iter().collect(),
        false,
        &mut moved,
        refused,
        &mut ai.refused_city_sites,
    );
    let changed = if since().is_some_and(|from| game.turn >= from) {
        STRUCK.get()
    } else {
        changed
    };
    // `weigh`: the next look weighs every queue, as a turn's first one does.
    ai.production_stands =
        !told("weigh") && refused.len() == before && game.player_city_ids(pid) == cities;
    ai.policy_window.note(game, pid, &deck);
    ai.reconcile_observed_movement(game, plan.walked, &moved);
    ai.drop_unheld_posts_from_snapshot(&plan.posts, game);
    if game.turn.is_multiple_of(25) && std::env::var_os("CIVVIS_AHEAD_LOG").is_some() {
        let notes = &game.players[pid].counters;
        let read = |name: &str| notes.get(name).copied().unwrap_or_default();
        eprintln!(
            "AHEAD turn {} seat {pid}: turns {} stood {} unit orders {} kept {} all kept {} left {}",
            game.turn,
            read("ahead:turns"),
            read("ahead:turns_that_stood"),
            read("ahead:unit_orders"),
            read("ahead:unit_orders_kept"),
            read("ahead:orders_kept"),
            read("ahead:left_to_the_turn"),
        );
    }
    let player = &game.players[pid];
    let nothing_new = whole
        && !changed
        && refused.len() == before
        && player.research.is_some()
        && player.civic.is_some()
        && player.envoys_free == 0
        && cities.iter().all(|id| {
            game.cities
                .get(id)
                .is_some_and(|city| !city.queue.is_empty())
        });
    if ai.look_ahead.looks >= 10 && nothing_new {
        *game.players[pid]
            .counters
            .entry("ahead:turns_that_stood".into())
            .or_default() += 1;
        return REPLAN_FRAMES + 1;
    }
    REPLAN_FRAMES + 1 - (ai.look_ahead.looks % 10).min(REPLAN_FRAMES + 1)
}

/// `compare`: the orders of an adopted plan against those the same memory
/// gives on the board as it is, by name. Changes nothing.
fn compare(
    mut ai: AdvancedAi,
    game: &mut Game,
    pid: usize,
    early: &[(usize, Action)],
) -> BTreeMap<u32, String> {
    ai.policy_window.open(game, pid);
    let mut view = game.player_decision_view(pid);
    view.set_planning_role(crate::game::PlanningRole::Seat);
    block_refused_city_sites(&mut view, &ai.refused_city_sites);
    if view.observed_settlement_loyalty.is_none() && game.player_has_settler(pid) {
        view.observed_settlement_loyalty = Some(game.board_settler_lens_cached(pid));
    }
    ai.view_yields.begin(&mut view);
    view.plan_on_the_shown_research_tree(pid, &mut ai.research_belief);
    let mapped = view.units.keys().map(|id| (*id, i64::from(*id))).collect();
    let finishing = begin_player_turn(&mut ai, &mut view, pid, &mapped);
    let volley = finishing.fires_on(game);
    let begin = plan_ordinary(&mut ai, &mut view, pid);
    let mut left: BTreeMap<String, i64> = BTreeMap::new();
    let mut all: BTreeMap<String, [i64; 4]> = BTreeMap::new();
    let name = |action: &Action| {
        let told = serde_json::to_value(action).unwrap_or_default();
        told["type"].as_str().unwrap_or_default().to_string()
    };
    let live: Vec<_> = view.log.since(begin).cloned().collect();
    for (seat, action) in &live {
        if *seat == pid {
            *left.entry(format!("{action:?}")).or_default() += 1;
            all.entry(name(action)).or_default()[0] += 1;
        }
    }
    for (seat, action) in early {
        if *seat == pid {
            let row = all.entry(name(action)).or_default();
            row[1] += 1;
            let one = left.entry(format!("{action:?}")).or_default();
            if *one > 0 {
                *one -= 1;
                row[2] += 1;
            }
        }
    }
    let is = builds(pid, live.iter());
    if told("what") {
        let was = builds(pid, early.iter());
        for city in game.player_city_ids(pid) {
            if was.get(&city) != is.get(&city) {
                let now = &game.cities[&city];
                eprintln!(
                    "WHAT {} {pid} {city} queue {} left {:?} live {} early {}",
                    game.turn,
                    serde_json::to_string(&now.queue).unwrap_or_default(),
                    now.production_progress,
                    is.get(&city).map_or("-", String::as_str),
                    was.get(&city).map_or("-", String::as_str),
                );
            }
        }
        for (name, orders) in [("early", early), ("live", &live[..])] {
            for (seat, action) in orders {
                if *seat == pid && matches!(action, Action::Buy { .. } | Action::BuyBuilding { .. })
                {
                    eprintln!(
                        "BUY {} {pid} {name} {}",
                        game.turn,
                        serde_json::to_string(action).unwrap_or_default()
                    );
                }
            }
        }
    }
    if volley {
        all.entry("VOLLEY".into()).or_default()[0] += 1;
    }
    all.entry("LOOKS".into()).or_default()[0] += 1;
    static SEEN: std::sync::Mutex<BTreeMap<(u32, String), [i64; 4]>> =
        std::sync::Mutex::new(BTreeMap::new());
    let Ok(mut seen) = SEEN.lock() else { return is };
    for (name, row) in all {
        let sum = seen.entry((game.turn / 50, name)).or_default();
        for (sum, one) in sum.iter_mut().zip(row) {
            *sum += one;
        }
    }
    let looks: i64 = seen
        .iter()
        .filter(|((_, name), _)| name == "LOOKS")
        .map(|(_, row)| row[0])
        .sum();
    if looks % 5_000 == 0 {
        for ((part, name), row) in seen.iter() {
            eprintln!(
                "COMPARE {looks} {part} {name} {} {} {}",
                row[0], row[1], row[2]
            );
        }
    }
    is
}

/// The last word of a plan on what each city builds.
fn builds<'a>(
    pid: usize,
    orders: impl Iterator<Item = &'a (usize, Action)>,
) -> BTreeMap<u32, String> {
    let mut last = BTreeMap::new();
    for (seat, action) in orders {
        if let (true, Action::Produce { city, item }) = (*seat == pid, action) {
            last.insert(*city, serde_json::to_string(item).unwrap_or_default());
        }
    }
    last
}

/// `what`: a later look's builds against those of a first look at the same turn.
pub(super) fn later(ai: &mut AdvancedAi, game: &Game, pid: usize, orders: &[&(usize, Action)]) {
    let Some(expected) = ai.look_ahead.expected.take().filter(|_| told("what")) else {
        return;
    };
    let is = builds(pid, orders.iter().copied());
    for city in game.player_city_ids(pid) {
        let now = &game.cities[&city];
        if is.contains_key(&city) || expected.contains_key(&city) {
            eprintln!(
                "LATER {} {pid} {city} queue {} live {} later {}",
                game.turn,
                serde_json::to_string(&now.queue).unwrap_or_default(),
                expected.get(&city).map_or("-", String::as_str),
                is.get(&city).map_or("-", String::as_str),
            );
        }
    }
}

/// What an idle soldier of a chosen seat does from turn 75, where it would go on patrol:
/// `restpatrol` (1): stays where it is. `postpatrol` (2): walks to one post and keeps it.
pub fn idle_rest() -> u8 {
    u8::from(told("restpatrol")) + 2 * u8::from(told("postpatrol"))
}

/// `CIVVIS_AHEAD_LOG`: what became of the early plans, by fifty turns.
pub(crate) fn count_ground(what: &'static str, turn: u32) {
    static SEEN: std::sync::Mutex<BTreeMap<(u32, &'static str), u32>> =
        std::sync::Mutex::new(BTreeMap::new());
    static LOGS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*LOGS.get_or_init(|| std::env::var_os("CIVVIS_AHEAD_LOG").is_some()) {
        return;
    }
    let Ok(mut seen) = SEEN.lock() else { return };
    *seen.entry((turn / 50, what)).or_default() += 1;
    let total: u32 = seen.values().sum();
    if total.is_multiple_of(5_000) {
        eprintln!("AHEAD {seen:?}");
    }
}
