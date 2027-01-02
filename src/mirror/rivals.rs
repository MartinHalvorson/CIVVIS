//! Rivals: writing what the seat knows of the other civilizations into the
//! rebuilt game.
//!
//! `apply_host_diplomacy` (relationships, agreements, grievances),
//! `apply_rival_public_economy` and `apply_public_empire_stats`, rival tech
//! trees, the wars between rivals, envoys rivals hold, foreign
//! infrastructure and Encampment health, and the strikes foreign units made.
//!
//! Moved verbatim out of `mirror.rs` (2026-11-05). `mirror.rs` re-exports
//! everything here, so every path is unchanged. Items the rest of `mirror`
//! uses are `pub(super)`; the code is otherwise unchanged.

use super::*;
use crate::game::{DiplomaticIncident, ToldYields};

/// Replace the acting seat's treaty menu on every board, including a
/// same-turn replan. A rival's research and its pacts with others stay private.
pub(super) fn apply_host_treaties(
    game: &mut crate::game::Game,
    state: &StateSnapshot,
    seat_of_host: &BTreeMap<usize, usize>,
) {
    let majors = modeled_major_player_count(game);
    game.set_host_treaties(
        0,
        state.rivals.iter().filter_map(|rival| {
            let &seat = seat_of_host.get(&rival.player)?;
            if seat == 0 || seat >= majors {
                return None;
            }
            let offered = !rival.at_war
                && rival.diplomatic_state.as_deref() == Some("DIPLO_STATE_DECLARED_FRIEND");
            let kinds = rival
                .alliance_offers
                .iter()
                .filter(|_| offered)
                .filter_map(|kind| {
                    Some(match kind.as_str() {
                        "ALLIANCE_RESEARCH" => "research",
                        "ALLIANCE_MILITARY" => "military",
                        "ALLIANCE_ECONOMIC" => "economic",
                        "ALLIANCE_CULTURAL" => "cultural",
                        "ALLIANCE_RELIGIOUS" => "religious",
                        _ => return None,
                    })
                })
                .collect();
            let targets = rival
                .joint_war_targets
                .iter()
                .filter(|&&host| state.rivals.iter().any(|r| r.player == host && !r.at_war))
                .filter_map(|host| seat_of_host.get(host).copied())
                .filter(|&target| !rival.at_war && target != 0 && target != seat && target < majors)
                .collect();
            Some((seat, kinds, targets))
        }),
    );
}

/// Mirror the wars between met rivals into [`Game::observed_rival_wars`].
///
/// The seat's own wars cross as each rival's `at_war`; until this nothing
/// said which rivals were fighting EACH OTHER, so on the live seat every
/// rival read as at peace with every other major. A desk that wants an ally
/// already fighting our enemy (`coalition-before-war-3`,
/// `military-alliance-shield-2`: a Military Alliance's +5 combat strength holds
/// against "units of players at war with you and your ally",
/// Expansion1_InGameText.xml `LOC_ALLIANCE_LV1_MILITARY_EFFECT_1`) therefore
/// never found one. Each rival's `at_war_with` names the met majors it is at
/// war with; a pair either side names is a war. The set is rebuilt from the
/// export each time, so a peace drops the pair. Rivals on an older export
/// (`None`) contribute nothing. Our own seat is skipped: `at_war` carries
/// those wars.
pub(crate) fn apply_rival_wars(
    game: &mut crate::game::Game,
    state: &StateSnapshot,
    seat_of_host: &BTreeMap<usize, usize>,
) {
    let mut wars = BTreeSet::new();
    for rival in &state.rivals {
        let (Some(list), Some(&seat)) =
            (rival.at_war_with.as_ref(), seat_of_host.get(&rival.player))
        else {
            continue;
        };
        if seat == 0 || seat >= game.players.len() {
            continue;
        }
        for host in list {
            let Some(&other) = seat_of_host.get(host) else {
                continue;
            };
            if other != 0 && other != seat && other < game.players.len() {
                wars.insert((seat.min(other), seat.max(other)));
            }
        }
    }
    if *game.observed_rival_wars != wars {
        game.observed_rival_wars = Arc::new(wars);
    }
}

/// Mirror the alliances between met rivals into `PlayerAside::shown_allies`, where
/// a seat of CIVVIS's own games finds them too.
///
/// Each rival's `allied_with` names the met majors it is allied with; an alliance
/// either side names binds both. The lists are rebuilt from the export each time, so
/// one that has ended is dropped, and a rival on an older export (`None`) adds
/// nothing. The engine's own `alliances` are left alone: nothing but who would answer
/// a war ([`crate::game::Game::allies_who_would_answer`]) is to follow from these.
/// Our own seat is skipped: its alliances cross as `alliance_type`.
pub(crate) fn apply_rival_allies(
    game: &mut crate::game::Game,
    state: &StateSnapshot,
    seat_of_host: &BTreeMap<usize, usize>,
) {
    let seats = game.players.len();
    let rival_seat = |host: &usize| {
        let seat = seat_of_host.get(host).copied();
        seat.filter(|seat| *seat != 0 && *seat < seats)
    };
    let mut allies: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for rival in &state.rivals {
        let Some(seat) = rival_seat(&rival.player) else {
            continue;
        };
        for other in rival.allied_with.iter().flatten().filter_map(rival_seat) {
            if other != seat {
                allies.entry(seat).or_default().insert(other);
                allies.entry(other).or_default().insert(seat);
            }
        }
    }
    for seat in 1..seats {
        let now: Vec<usize> = allies.remove(&seat).into_iter().flatten().collect();
        if game.players[seat].shown_allies != now {
            game.players[seat].shown_allies = now;
        }
    }
}

/// Mirror the met rivals a person plays into [`Game::observed_person_rivals`].
///
/// Only a hotseat install writes `person` (the mod reads it from
/// `HotseatHumanSeats`), so on every single-player and ladder board the set
/// stays empty and nothing that reads it changes. Rebuilt from the export
/// each time, like the wars between rivals. Our own seat and unmapped
/// players are skipped.
///
/// In a computer player's seat (`Seat::computer`) these are the players the host pays
/// no difficulty bonus.
pub(crate) fn apply_person_rivals(
    game: &mut crate::game::Game,
    state: &StateSnapshot,
    seat_of_host: &BTreeMap<usize, usize>,
) {
    let persons: BTreeSet<usize> = state
        .rivals
        .iter()
        .filter(|rival| rival.person == Some(true))
        .filter_map(|rival| seat_of_host.get(&rival.player).copied())
        .filter(|seat| *seat != 0 && *seat < game.players.len())
        .collect();
    if state.seat.computer {
        game.human_seats.extend(&persons);
    }
    if *game.observed_person_rivals != persons {
        game.observed_person_rivals = Arc::new(persons);
    }
}

/// Mirror the AI bonuses the control mod handed out itself
/// ([`StateSnapshot::cheat_level`], [`StateRival::cheat_level`]) into
/// [`Game::seat_cheat_levels`], ours and the met rivals'. Without it a seat paid
/// Deity's bonuses plans as if it made half of what it makes.
///
/// The two Prince choices and the lower three difficulties all have zero
/// steps above Prince. Record those steps so none inherits a higher table.
pub(crate) fn apply_cheat_levels(
    game: &mut crate::game::Game,
    state: &StateSnapshot,
    seat_of_host: &BTreeMap<usize, usize>,
) {
    let top = game.rules.top_cheat_level();
    let ours = (0, state.cheat_level, state.bonus_difficulty);
    let theirs = state.rivals.iter().filter_map(|rival| {
        let seat = *seat_of_host.get(&rival.player)?;
        (seat != 0).then_some((seat, rival.cheat_level, rival.bonus_difficulty))
    });
    let mut levels = BTreeMap::new();
    for (seat, level, difficulty) in std::iter::once(ours).chain(theirs) {
        let Some(player) = game.players.get(seat) else {
            continue;
        };
        let difficulty = difficulty
            .filter(|n| (1..=8).contains(n))
            .or_else(|| (level == Some(0)).then_some(4));
        // CivvisHotseatHandicap.lua:87,160,487. Both Prince options write
        // difficulty 4. Only the one paid yields and XP also writes level 0.
        // Keep an unpaid seat at level 4 through the zero steps below, with
        // no Prince grant for ai_handicap_spec. Older level-only logs still
        // identify a paid Prince through the fallback above.
        let bonus = difficulty.filter(|&n| n != 4 || level.is_some());
        if player.observed_bonus_difficulty != bonus {
            game.players[seat].observed_bonus_difficulty = bonus;
        }
        if let Some(steps) = difficulty.map(|n| n.saturating_sub(4)).or(level) {
            levels.insert(seat, steps.min(top));
        }
    }
    if game.seat_cheat_levels != levels {
        game.seat_cheat_levels = levels;
    }
    if state.cheat_level == Some(0) {
        game.human_seats.remove(&0);
    }
    // Contact changes which humans we see, never the computer players'
    // Prince bonus. A yield calibration alone would still miss the XP.
    let prince = game.difficulty == "prince";
    if game.host_prince_bonuses != prince {
        game.host_prince_bonuses = prince;
    }
}

/// Each player's own difficulty and its order on the ladder, by the host's
/// player id ([`Seat::player_difficulties`]). `None` when every player has the
/// same one, or when one is not known: the game's one value then stands.
pub(super) fn player_levels(
    game: &crate::game::Game,
    state: &StateSnapshot,
) -> Option<Vec<(String, usize)>> {
    let levels: Vec<(String, usize)> = state
        .seat
        .player_difficulties
        .iter()
        .map(|row| {
            let id = super::civvis_difficulty(row)?;
            let order = game.rules.difficulties.get(&id)?.order;
            Some((id, order))
        })
        .collect::<Option<_>>()?;
    let first = levels.first()?.1;
    levels
        .iter()
        .any(|&(_, order)| order != first)
        .then_some(levels)
}

/// Set apart the players below the board's difficulty, which is the hardest at
/// the table ([`player_levels`]): us, and the met rivals at a level of their own.
///
/// We play it without anyone's bonus or penalty, as a simulated game seats us
/// beside handicapped rivals (`Game::handicap_exempt`). A person's seat at a
/// lower level is paid nothing; a computer player is paid its own level. What
/// the control mod says it handed out itself stands ([`apply_cheat_levels`]).
pub(crate) fn apply_player_difficulties(
    game: &mut crate::game::Game,
    state: &StateSnapshot,
    seat_of_host: &BTreeMap<usize, usize>,
) {
    let Some(levels) = player_levels(game, state) else {
        return;
    };
    let hardest = levels.iter().map(|&(_, order)| order).max().unwrap_or(0);
    let below = |player: usize| {
        levels
            .get(player)
            .map(|&(_, order)| order)
            .filter(|&order| order < hardest)
    };
    let ours = usize::try_from(state.seat.local_player).ok();
    if !state.seat.computer && ours.and_then(below).is_some() {
        game.handicap_exempt.insert(0);
    }
    let top = game.rules.top_cheat_level();
    for rival in &state.rivals {
        let (Some(order), Some(&seat)) = (below(rival.player), seat_of_host.get(&rival.player))
        else {
            continue;
        };
        if seat == 0
            || seat >= game.players.len()
            || rival.cheat_level.is_some()
            || rival.bonus_difficulty.is_some()
        {
            continue;
        }
        // Whoever sits at our own level sits as we do: `--rival-difficulty` moves
        // the computer players' rows alone, and a free-for-all table names no
        // fellow seat.
        let person = rival.person == Some(true)
            || rival.fellow_seat == Some(true)
            || (!state.seat.computer && Some(order) == ours.and_then(below));
        let prince = game.rules.difficulties["prince"].order;
        let steps = if person {
            0
        } else {
            order.saturating_sub(prince)
        };
        game.players[seat].observed_bonus_difficulty = (!person).then_some(order + 1);
        game.seat_cheat_levels.insert(seat, steps.min(top));
    }
}

/// Mirror the met rivals another CIVVIS seat of this hotseat table plays
/// into [`Game::observed_fellow_seats`].
///
/// Only a hotseat install writes `fellow_seat` (the mod reads it from
/// `HotseatSeats`), so on every single-player and ladder board the set stays
/// empty and [`Game::shares_the_win`] is exactly `same_team`. Rebuilt from
/// the export each time, like the person rivals. Our own seat and unmapped
/// players are skipped.
pub(crate) fn apply_fellow_seats(
    game: &mut crate::game::Game,
    state: &StateSnapshot,
    seat_of_host: &BTreeMap<usize, usize>,
) {
    let fellows: BTreeSet<usize> = state
        .rivals
        .iter()
        .filter(|rival| rival.fellow_seat == Some(true))
        .filter_map(|rival| seat_of_host.get(&rival.player).copied())
        .filter(|seat| *seat != 0 && *seat < game.players.len())
        .collect();
    if *game.observed_fellow_seats != fellows {
        game.observed_fellow_seats = Arc::new(fellows);
    }
}

/// Put fog-safe host standings on a reconstructed seat without manufacturing
/// the hidden cities, wonders, or weapons that produced them. Private empire
/// totals (`city_count`, `population`, `suzerain_count`, unit counts, and
/// nuclear stockpiles) are recorded only for the acting seat (`owner == 0`).
pub(super) fn apply_public_empire_stats(
    game: &mut crate::game::Game,
    owner: usize,
    source: &StatePublicEmpireStats,
) {
    let is_own = owner == 0;
    let count = |value: Option<i64>| {
        value
            .filter(|value| *value >= 0)
            .and_then(|value| usize::try_from(value).ok())
    };
    let population = is_own
        .then_some(source.population)
        .flatten()
        .filter(|value| *value >= 0)
        .and_then(|value| i32::try_from(value).ok());
    let observed = Arc::make_mut(&mut game.observed_public_empire_stats)
        .entry(owner)
        .or_default();
    // A rival's full total is private. What the Religion screen lists is not.
    observed.city_count = count(if is_own {
        source.city_count
    } else {
        source.listed_cities
    });
    observed.population = population;
    observed.wonder_count = count(source.wonder_count);
    observed.suzerain_count = is_own.then(|| count(source.suzerain_count)).flatten();
    observed.nuclear_devices = is_own
        .then_some(source.nuclear_devices)
        .flatten()
        .filter(|value| *value >= 0);
    observed.thermonuclear_devices = is_own
        .then_some(source.thermonuclear_devices)
        .flatten()
        .filter(|value| *value >= 0);
    observed.unit_count = is_own.then(|| count(source.unit_count)).flatten();
    observed.military_unit_count = is_own.then(|| count(source.military_unit_count)).flatten();
    observed.religious_conversion = source.religious_conversion.and_then(|[converted, total]| {
        let converted = count(Some(converted))?;
        let total = count(Some(total))?;
        (total > 0 && converted <= total).then_some([converted, total])
    });
}

/// Put a rival's tree by name on its seat, and let its border be derived
/// from that tree when the host sent the names but not the one-bit answer.
///
/// The names are the same `HasTech`/`HasCivic` loop the counts come from,
/// mapped through `civvis_node_name` exactly as the local seat's lists are,
/// and ASSIGNED (not merged) so a seat that changed hands between exports
/// does not keep a tree it no longer holds. With the tree on the seat,
/// `Game::player_era`, the unit roster and `Game::enforces_borders` (Early
/// Empire's `open_borders` tree effect) all read a rival the way they read a
/// native player. A name CIVVIS lacks is filed in `unmapped`, as ours are.
///
/// The border: the host's own `enforces_borders` bit wins when it crossed;
/// without it, a tree that crossed lets the civic decide (`None`, the native
/// rule); and an export with neither reads as enforced — the conservative
/// answer and the measured one (run civvis-20260826T184456Z, 37 military
/// steps into a rival's closed border, none arrived).
pub(super) fn apply_rival_tree(
    game: &mut crate::game::Game,
    owner: usize,
    rival: &StateRival,
    unmapped: &mut Vec<String>,
) {
    if let Some(names) = &rival.tech_names {
        let mut techs = NameSet::new();
        for civ6 in names {
            match civvis_node_name(&game.rules.techs, civ6, "TECH_") {
                Some(name) => {
                    techs.insert(crate::name::Name::new(&name));
                }
                None if !unmapped.contains(civ6) => unmapped.push(civ6.clone()),
                None => {}
            }
        }
        game.players[owner].techs = techs;
    }
    if let Some(names) = &rival.civic_names {
        let mut civics = NameSet::new();
        for civ6 in names {
            match civvis_node_name(&game.rules.civics, civ6, "CIVIC_") {
                Some(name) => {
                    civics.insert(crate::name::Name::new(&name));
                }
                None if !unmapped.contains(civ6) => unmapped.push(civ6.clone()),
                None => {}
            }
        }
        game.players[owner].civics = civics;
    }
    game.players[owner].borders_enforced = match rival.enforces_borders {
        Some(enforced) => Some(enforced),
        None if rival.civic_names.is_some() => None,
        None => Some(true),
    };
}

/// Put a rival's host-reported public standings and economy on its seat:
/// treasury and Faith balances directly, all five top-bar yields as they were
/// told (`Game::told_yields`), and aggregate HUD totals separately. This makes the
/// standings exact even when the city and unit records are intentionally
/// fog-limited. Fields the host could not read (`-1`) or an older export never
/// sent (NaN) leave the model's own derivation in place.
pub(super) fn apply_rival_public_economy(
    game: &mut crate::game::Game,
    owner: usize,
    rival: &StateRival,
    unmapped: &mut Vec<String>,
) {
    let known = |value: f64| value.is_finite() && value >= 0.0;
    if let Some(civ6) = rival.government.as_deref() {
        match civvis_node_name(&game.rules.governments, civ6, "GOVERNMENT_") {
            Some(government) => game.players[owner].government = Some(government),
            None if !unmapped.iter().any(|entry| entry == civ6) => unmapped.push(civ6.to_string()),
            None => {}
        }
    }
    apply_observed_age(
        &mut game.players[owner],
        rival.heroic_golden_age,
        rival.golden_age,
        rival.dark_age,
    );
    apply_public_empire_stats(game, owner, &rival.public_stats);
    let count = |value: f64| {
        (value.is_finite() && value >= 0.0 && value <= usize::MAX as f64)
            .then(|| value.round() as usize)
    };
    {
        let host = Arc::make_mut(&mut game.host);
        let observed = Arc::make_mut(&mut host.observed_public_empire_stats)
            .entry(owner)
            .or_default();
        // The science lane's own number (`GetNumTechsResearched`) where it
        // crossed, else the counted loop an older mod sends; they agree.
        observed.techs = rival
            .techs_researched
            .filter(|value| *value >= 0)
            .map(|value| value as usize)
            .or_else(|| count(rival.techs));
        observed.civics = count(rival.civics);
        observed.cities_following_religion = rival
            .cities_following_religion
            .filter(|value| *value >= 0)
            .map(|value| value as usize);
        observed.military_no_treasury = rival
            .military_no_treasury
            .filter(|value| value.is_finite() && *value >= 0.0);
        observed.tourism_per_turn = known(rival.tourism).then_some(rival.tourism);
        // World Rankings owns the science-race distance, target, and current
        // rate. Do not derive the rate from a laser-project count: repeatable
        // Terrestrial stations contribute only while the host has them powered.
        observed.science_victory_points =
            known(rival.science_victory_points).then_some(rival.science_victory_points);
        observed.science_victory_points_per_turn = known(rival.science_victory_points_per_turn)
            .then_some(rival.science_victory_points_per_turn);
        observed.science_victory_points_needed = (rival.science_victory_points_needed.is_finite()
            && rival.science_victory_points_needed > 0.0)
            .then_some(rival.science_victory_points_needed);
        if known(rival.tourism) {
            Arc::make_mut(&mut host.observed_tourism_per_turn).insert(owner, rival.tourism);
        } else {
            Arc::make_mut(&mut host.observed_tourism_per_turn).remove(&owner);
        }
        // Like `techs`/`civics`: the observed table is rebuilt from each
        // snapshot (`apply_observed_host_metrics` clears it), so absent or
        // refused reads honestly say None for THIS snapshot. The durable
        // record is the player's `science_projects` below.
        observed.foreign_tourists = count(rival.foreign_tourists);
        observed.domestic_tourists = count(rival.domestic_tourists);
        observed.culture_tourists_required =
            rival.culture_tourists_required.filter(|target| *target > 0);
        observed.culture_turns_to_victory = rival
            .culture_turns_to_victory
            .is_finite()
            .then_some(rival.culture_turns_to_victory);
    }
    // The rival's majority religion, by the CIVVIS name its founded religion
    // takes (`civvis_religion_name`): `Game::majority_religion_of` reads it
    // before counting the cities the board holds, so the religion lane of the
    // victory tracker (`victory_races`, `religious_conversion_tally`) counts
    // a rival converted by cities the seat has never seen.
    if let Some(name) = rival.religion.as_deref().and_then(civvis_religion_name) {
        Arc::make_mut(&mut game.observed_majority_religion).insert(owner, name);
    }
    // Our draw from this rival, keyed the way `visiting_tourists_from` asks:
    // (tourism source = us, where the tourists come from = them).
    if let Some(tourists) = rival.tourists_visiting_us.filter(|value| *value >= 0) {
        Arc::make_mut(&mut game.observed_visiting_tourists).insert((0, owner), tourists);
    }
    // Era Score on the rival's own seat, the slot `apply_player_ages` fills
    // for ours; the standings (`obs.rs`) show it per player.
    if let Some(score) = rival.era_score.filter(|value| *value >= 0) {
        game.players[owner].era_score = score;
    }
    // The rival's space-race milestones land on its own player record, exactly
    // as the local seat's do — `rival_victory_pressure_with_culture` reads
    // `player.science_projects`, so the science lane of the victory tracker
    // sees the host's truth instead of an empty reconstruction.
    if let Some(projects) =
        completed_strategic_projects(rival.science_projects.as_deref(), unmapped)
    {
        game.players[owner].science_projects = projects;
    }
    if known(rival.gold) {
        game.players[owner].gold = rival.gold;
    }
    // Net income is legitimately negative, so like our own seat's
    // `gold_per_turn` any finite figure is taken (a refused read's -1 is
    // indistinguishable from a real -1 net; an older export is NaN).
    if rival.gold_per_turn.is_finite() {
        game.players[owner].gold_per_turn = rival.gold_per_turn;
    }
    if known(rival.faith) {
        game.players[owner].faith = rival.faith;
    }
    let told = |value: f64| known(value).then_some(value);
    let stats = &rival.public_stats;
    game.tell_yields_of(
        owner,
        ToldYields {
            food: stats.food.and_then(told),
            production: stats.production.and_then(told),
            science: told(rival.science),
            culture: told(rival.culture),
            faith: told(rival.faith_per_turn),
        },
    );
}

/// The host's own count of strikes a FOREIGN unit has left this turn
/// (`Unit:GetAttacksRemaining()`, the shipped `SelectedUnit.lua:62` read),
/// applied after [`apply_unit_observation`] planted it. The seat's own units
/// have taken it onto `Unit::attacks_left` since the seat capability landed
/// (`LiveMirror::new`, `sync`); `hostiles[]`, `rivals[].units[]` and
/// `minors[].units[]` never carried the key, so an enemy that had already
/// struck stood on the board as one that could still strike. Every foreign
/// planting site — hostiles, rivals and city-states, both import paths —
/// calls this. An export without the key (every recording before 2026-09-01)
/// leaves the fresh-turn allowance `spawn_unit` gave, exactly as before; a
/// negative reading is the mod's "could not read" sentinel and is clamped to
/// none left, as the own-unit paths clamp it.
pub(super) fn apply_foreign_unit_strikes(game: &mut crate::game::Game, uid: u32, unit: &StateUnit) {
    if let Some(attacks) = unit.attacks_remaining {
        if let Some(live) = game.units.get_mut(&uid) {
            live.attacks_left = attacks.max(0);
        }
    }
}

/// Seat 0's UNSPENT envoys, from Firaxis's own `GetTokensToGive`.
///
/// ★★★★★ THIS IS THE LINE THAT LETS CIVVIS SPEND AN ENVOY AT ALL.
/// [`crate::game::Game::legal_actions`] enumerates `Action::SendEnvoy` only
/// behind `if p.envoys_free > 0`, and until now nothing wrote that field on a
/// reconstructed board — so every live decision ran on an empire correctly
/// holding zero, and `AdvancedAi::advanced_envoys` (type-aware, suzerainty-
/// priced, denial-aware, and rated in the deployed bundle) never had a token to
/// place. Measured on the twelve Settler games of 2026-08-15/16: runs end
/// holding **40–70 unspent envoys** with 0 suzerainties in 11 of 12.
///
/// The field carries every reading, including a real 0; `None` and the mod's
/// `-1` ("asked, could not answer") leave the board's count alone rather than
/// zeroing an empire that may be holding envoys — an unknown must not read as
/// "nothing to spend". The actuation path is the `envoy` order kind
/// (`civvis_orders` translates `SendEnvoy`; the mod issues one
/// `GIVE_INFLUENCE_TOKEN` per order through a freshly fetched handle), so what
/// the board wants, the bridge can now deliver.
pub(super) fn apply_mirrored_envoys_free(game: &mut crate::game::Game, state: &StateSnapshot) {
    if let Some(free) = state.envoys_free.filter(|free| *free >= 0) {
        game.players[0].envoys_free = free;
    }
}

/// Write the host's own diplomacy for one rival — seat pair `(0, owner)` —
/// onto the board, assigned from every export so a lapsed state clears.
///
/// Before this the only diplomacy that crossed for a rival was `at_war`,
/// `open_borders` and `can_declare`, and the last was mirrored as a faked
/// denouncement (`denounced_until = turn + 1`) so that a Formal War could be
/// legal on a board whose own five-turn wait never matures. `can_declare`
/// says a war is LEGAL; it never said whether it was ruinous. Every decision
/// that reads the ledger — `preferred_war_opening`'s casus belli choice and
/// its wait, the alliance-partner filter (`grievances < 75`), the coalition
/// and joint-war partner screens, `relationship_opinion`, the declared-friend
/// and alliance bars in `legal_actions` — read an empty ledger on every live
/// turn.
///
/// What each host state writes (`civvis_orders --dump-mirror` reads it back):
/// - `DIPLO_STATE_DENOUNCED`: `denounced_until` / `denounced_since` on the
///   side(s) that denounced, from the host's `GetDenounceTurn` and
///   `GetDenounceTimeLimit` (`DiplomacyActionView.lua:1486-1503`), so the
///   Formal War wait on the board is the host's own clock. When the host
///   gives neither side's turn the pair reads as denounced from this turn.
/// - `DIPLO_STATE_DECLARED_FRIEND`: `friends_until` both sides from
///   `GetDeclaredFriendshipTurn` (`:1510-1511`); `legal_actions` then
///   withholds war and denouncement, as the host does.
/// - `DIPLO_STATE_ALLIED`: `alliances` both sides with the host's type, level
///   and turns to expiry, plus the friendship an alliance implies.
/// - Any other state clears all three on both sides.
/// - Every state, attitudes included: the leader's standing toward us as the
///   host names it (`Player::observed_diplomatic_state`), removed when the
///   export carries none.
/// - Independently of the state: the grievance balance both ways, missions
///   both ways, promises both ways, the Open Borders WE grant, and the
///   visibility level both ways (`Player::observed_visibility`, which
///   `Game::diplomatic_visibility` prefers to its derivation).
///
/// Legacy exports retain the old permission fake: aggregate permission and
/// no active denouncement writes `denounced_until = turn + 1`. This existed
/// before the bridge carried Denounce orders. Modern typed permissions MUST
/// NOT manufacture that clock: permission for Surprise War is not permission
/// for Formal War. The exact per-type facts are applied in step_host_war_types.
///
/// An export without typed permissions keeps its historical behavior.
pub(crate) fn apply_host_diplomacy(game: &mut crate::game::Game, owner: usize, rival: &StateRival) {
    if owner == 0 || owner >= game.players.len() {
        return;
    }
    let turn = game.turn;
    // Read the host's aggregate declaration permission independently of the
    // relationship label. A mature denouncement cannot override a refusal of
    // every war type. New major exports query IsDiplomaticActionValid, matching
    // DiplomacyStatementSupport.lua:167; older exports used CanDeclareWarOn.
    let blocks = Arc::make_mut(&mut game.host_war_blocks);
    blocks.retain(|(actor, target, _)| *actor != 0 || *target != owner);
    if rival.can_declare == Some(false) && !rival.at_war {
        blocks.insert((0, owner, turn));
    }
    let permitted =
        rival.war_declarations.is_none() && rival.can_declare == Some(true) && !rival.at_war;
    let Some(state) = rival.diplomatic_state.as_deref() else {
        game.players[owner].observed_diplomatic_state.remove(&0);
        if permitted {
            game.players[0].denounced_until.insert(owner, turn + 1);
        } else {
            game.players[0].denounced_until.remove(&owner);
        }
        return;
    };
    let state = state.strip_prefix("DIPLO_STATE_").unwrap_or(state);
    game.players[owner]
        .observed_diplomatic_state
        .insert(0, state.to_string());
    let limit = rival
        .denounce_time_limit
        .filter(|limit| *limit > 0)
        .map(|limit| limit as u32);
    let host_turn = |value: Option<i64>| value.filter(|t| *t > 0).map(|t| t as u32);
    // A state that began on `since` runs `limit` more host turns (the
    // denouncement one more, `:1500`); without both it is simply re-read from
    // the next export.
    let expiry = |since: Option<u32>, extra: u32| match (since, limit) {
        (Some(since), Some(limit)) => since.saturating_add(limit).saturating_add(extra),
        _ => turn + 2,
    };

    // Denouncement, each side from its own denounce turn.
    let denounced = state == "DENOUNCED";
    let ours = denounced
        .then(|| host_turn(rival.our_denounce_turn))
        .flatten();
    let theirs = denounced
        .then(|| host_turn(rival.their_denounce_turn))
        .flatten();
    let side_unknown = denounced && ours.is_none() && theirs.is_none();
    for (denouncer, target, since, active) in [
        (0, owner, ours, ours.is_some() || side_unknown),
        (owner, 0, theirs, theirs.is_some() || side_unknown),
    ] {
        let player = &mut game.players[denouncer];
        if active {
            player.denounced_until.insert(target, expiry(since, 1));
            match since {
                Some(since) => {
                    player.denounced_since.insert(target, since);
                }
                None => {
                    player.denounced_since.remove(&target);
                }
            }
        } else {
            player.denounced_until.remove(&target);
            player.denounced_since.remove(&target);
        }
    }
    // The permission fake (see above): the host permits a declaration and
    // the board holds no active denouncement of our own.
    let own_active = game.players[0]
        .denounced_until
        .get(&owner)
        .is_some_and(|until| *until > turn);
    if permitted && !own_active {
        game.players[0].denounced_until.insert(owner, turn + 1);
        game.players[0].denounced_since.remove(&owner);
    }

    // Alliance, with the host's type and level; `ends` past this turn so
    // `alliance_with` sees it, and past the host's expiry when it is given.
    let friends_until = if state == "ALLIED" {
        let kind = rival
            .alliance_type
            .as_deref()
            .map(|kind| {
                kind.strip_prefix("ALLIANCE_")
                    .unwrap_or(kind)
                    .to_ascii_lowercase()
            })
            .unwrap_or_else(|| "unknown".to_string());
        let level = rival.alliance_level.unwrap_or(1).max(1);
        let ends = match rival.alliance_turns_left.filter(|left| *left >= 0) {
            Some(left) => turn.saturating_add(left as u32).saturating_add(1),
            None => turn + 2,
        };
        // The engine's own level thresholds, so a reader of `points` agrees
        // with the level the host reports.
        let points = match level {
            1 => 0.0,
            2 => 80.0,
            _ => 240.0,
        };
        let alliance = crate::game::AllianceState {
            kind,
            points,
            level,
            ends,
        };
        game.players[0].alliances.insert(owner, alliance.clone());
        game.players[owner].alliances.insert(0, alliance);
        // The alliance can outlast the declaration that preceded it.
        Some(ends)
    } else {
        game.players[0].alliances.remove(&owner);
        game.players[owner].alliances.remove(&0);
        // DiplomacyActionView.lua:1511 can show zero turns remaining
        // while the host still reports DECLARED_FRIEND. are_friends
        // treats the end as exclusive. Recheck on the next observation.
        (state == "DECLARED_FRIEND")
            .then(|| expiry(host_turn(rival.friendship_turn), 0).max(turn.saturating_add(1)))
    };
    if let Some(until) = friends_until {
        game.players[0].friends_until.insert(owner, until);
        game.players[owner].friends_until.insert(0, until);
    } else {
        game.players[0].friends_until.remove(&owner);
        game.players[owner].friends_until.remove(&0);
    }

    // The grievance balance, each direction on the aggrieved side's ledger
    // (`Player::grievances[offender]`), the way `add_direct_grievances`
    // books it. Untouched when the host gave neither number.
    if rival.our_grievances_against_them.is_some() || rival.grievances_against_us.is_some() {
        for (aggrieved, offender, amount) in [
            (0, owner, rival.our_grievances_against_them),
            (owner, 0, rival.grievances_against_us),
        ] {
            let amount = amount.unwrap_or(0.0);
            if amount > 0.0 && amount.is_finite() {
                game.players[aggrieved].grievances.insert(offender, amount);
            } else {
                game.players[aggrieved].grievances.remove(&offender);
            }
        }
    }

    // Missions: an Embassy replaces a Delegation, at most one per counterpart.
    for (sender, host, embassy, delegation) in [
        (0, owner, rival.embassy_at, rival.delegation_at),
        (owner, 0, rival.their_embassy, rival.their_delegation),
    ] {
        if embassy.is_none() && delegation.is_none() {
            continue;
        }
        let kind = if embassy == Some(true) {
            Some("embassy")
        } else if delegation == Some(true) {
            Some("delegation")
        } else {
            None
        };
        let missions = &mut game.players[sender].diplomatic_missions;
        match kind {
            Some(kind) => {
                let sent = missions
                    .get(&host)
                    .filter(|mission| mission.kind == kind)
                    .map(|mission| mission.sent)
                    .unwrap_or(turn);
                missions.insert(
                    host,
                    crate::game::DiplomaticMission {
                        kind: kind.to_string(),
                        sent,
                    },
                );
            }
            None => {
                missions.remove(&host);
            }
        }
    }

    // `X:IsPromiseMade(Y, kind)` is X's: what X asked of Y ("near ME"). So the
    // export's `promises_received`, read off the rival, is what it asked of us.
    // Every one of 736 in 361 games began the turn after we settled within 8
    // hexes of it, lost a Spy to it or converted its city, with 25 Grievances
    // against us, because the controller answers every request NEGATIVE. They
    // are our refusals, and doing it again costs 25 more.
    let promise_kind = |name: &str| match name {
        "DONT_SETTLE_NEAR_ME" => "no_settling".to_string(),
        "DONT_SPY_ON_ME" => "no_spying".to_string(),
        "DONT_CONVERT_MY_CITIES" => "no_conversion".to_string(),
        "DONT_DIG_UP_MY_ARTIFACTS" => "no_excavating".to_string(),
        other => other.to_ascii_lowercase(),
    };
    if let Some(names) = rival.promises_received.as_ref() {
        let refused: BTreeMap<String, DiplomaticIncident> = names
            .iter()
            .map(|name| {
                let incident = DiplomaticIncident {
                    occurred: turn,
                    requestable_at: turn + 2,
                    refused_until: turn + 2,
                };
                (promise_kind(name), incident)
            })
            .collect();
        if refused.is_empty() {
            game.players[owner].diplomatic_incidents.remove(&0);
        } else {
            game.players[owner].diplomatic_incidents.insert(0, refused);
        }
    }
    // What we asked of it. The controller never asks, so none has been seen.
    if let Some(names) = rival.promises_made.as_ref() {
        let book: BTreeMap<String, u32> = names
            .iter()
            .map(|name| (promise_kind(name), turn + 2))
            .collect();
        if book.is_empty() {
            game.players[owner].promises.remove(&0);
        } else {
            game.players[owner].promises.insert(0, book);
        }
    }

    // Visibility both ways; a missing reading falls back to the derivation.
    for (viewer, subject, level) in [
        (0, owner, rival.visibility),
        (owner, 0, rival.their_visibility_on_us),
    ] {
        match level {
            Some(level) => {
                game.players[viewer]
                    .observed_visibility
                    .insert(subject, level.max(0) as f64);
            }
            None => {
                game.players[viewer].observed_visibility.remove(&subject);
            }
        }
    }

    // The Open Borders WE grant, the mirror image of `rival.open_borders`.
    match rival.open_borders_granted {
        Some(true) => {
            game.players[0].open_borders_until.insert(owner, turn + 2);
        }
        Some(false) => {
            game.players[0].open_borders_until.remove(&owner);
        }
        None => {}
    }
}

/// Seat every rival's delegation at a city-state from the host's own count
/// (`envoys_by_player`: `GetTokensReceived` per alive major, the shipped
/// CityStates panel's read). Seat 0's count is `minor.envoys`, seeded beside
/// this call and never touched here. A listed export is authoritative for
/// every major seat: a rival absent from it, or at zero, holds nothing there.
/// `None` (an older export) leaves `seed_mirrored_suzerainty`'s minimum
/// winning delegation to do what it did — which could never tell one envoy
/// from five, nor see that we stood one short of a suzerainty.
pub(super) fn apply_host_rival_envoys(
    game: &mut crate::game::Game,
    minor: &StateMinor,
    owner: usize,
    seat_of_host: &std::collections::BTreeMap<usize, usize>,
) {
    let Some(counts) = minor.envoys_by_player.as_ref() else {
        return;
    };
    for pid in 1..game.players.len() {
        if !game.players[pid].is_minor {
            set_mirrored_envoys(&mut game.players[pid], owner, 0);
        }
    }
    for count in counts {
        if count.player < 0 {
            continue;
        }
        let Some(&seat) = seat_of_host.get(&(count.player as usize)) else {
            continue;
        };
        if seat == 0 || seat >= game.players.len() || game.players[seat].is_minor {
            continue;
        }
        set_mirrored_envoys(&mut game.players[seat], owner, count.envoys.max(0));
    }
}

/// The wonders that are still open to us, by the host's own menu: those one of
/// our cities has work in, and those that pay Diplomatic Victory points. A world
/// wonder leaves every menu the turn anyone completes it, so none of these stands
/// anywhere, whatever a rival's plot reads.
///
/// Live `civvis-t12-20261220T164154Z`: our Statue of Liberty stood at 545 of
/// 620, three turns from done, when a rival's foundation came into sight at
/// t169. The board read it as built and the city turned to other work. The host
/// offered it at four turns until the rival finished at t184.
///
/// Live Deity `civvis-20261224T030320Z` lost at t155 on 19 of the 20 points. Four
/// rivals had begun a Potala Palace, worth one, from t118 on; none finished it, and
/// the host offered it to our capital at 7 to 9 turns to the end. The board read it
/// as built throughout. In 86 six-player games (2026-12-20..24) a wonder first
/// offered beside a rival's foundation was still open when our best city could have
/// finished it in 60% of 277 cases (48% at Deity), against 90% with no foundation in
/// sight; the three that pay points in 9 of 14. Good odds for a point, poor ones for
/// an ordinary wonder, so the others are read as before until we have work in them.
pub(super) fn wonders_still_open(
    cities: &[StateCity],
    rules: &crate::rules::Rules,
) -> std::collections::BTreeSet<Name> {
    // Every city is offered much the same, so a row is looked up once.
    let mut wonders = crate::fast_map::FastMap::<&str, Option<(Name, bool)>>::default();
    let mut open = std::collections::BTreeSet::new();
    for city in cities {
        for row in city.buildable.iter().flatten() {
            let wonder = *wonders.entry(row.t.as_str()).or_insert_with(|| {
                let name = Name::new(&civvis_node_name(&rules.wonders, &row.t, "BUILDING_")?);
                let pays_points = rules.wonders.get(name).is_some_and(|spec| {
                    spec.effects
                        .get("diplomatic_victory_points")
                        .is_some_and(|points| *points > 0.0)
                });
                Some((name, pays_points))
            });
            let Some((name, pays_points)) = wonder else {
                continue;
            };
            let ours = row.pr.is_some_and(|work| work.is_finite() && work > 0.0)
                || city.producing.as_deref() == Some(row.t.as_str());
            if ours || pays_points {
                open.insert(name);
            }
        }
    }
    open
}

/// Put the districts and wonders the tiles export shows on rival and
/// city-state ground onto the city that owns it.
///
/// A rival city record carries no districts, so until the plot export named
/// them (`d`, `wo`) a rival's economy and defence were modelled from
/// population alone. Our own cities are left to their city record, which
/// carries completion and pillage; here a plot with a district is a standing
/// district. Rebuilt from the export each time it arrives, so a razed or
/// captured district does not linger.
///
/// A wonder's plot is named, and reads complete, from the turn its foundation
/// is placed, so a rival's wonder in production looks finished here. One of
/// `still_open` ([`wonders_still_open`]) is not: it stays off the board, and our
/// own city may start it or go on with it.
pub(super) fn apply_foreign_infrastructure(
    game: &mut crate::game::Game,
    snapshot: &Snapshot,
    still_open: &std::collections::BTreeSet<Name>,
) {
    // Per player: the districts seen on their plots, and the wonders.
    type Placed =
        std::collections::BTreeMap<u32, (Vec<(Name, crate::Pos)>, Vec<(Name, crate::Pos)>)>;
    let mut placed: Placed = Default::default();
    let mut any_seen: std::collections::BTreeSet<u32> = Default::default();
    let mut foundation_cities = std::collections::BTreeSet::new();
    for y in 0..snapshot.height.max(1) {
        for x in 0..snapshot.width.max(1) {
            let Some(plot) = snapshot.plot((x, y)) else {
                continue;
            };
            if plot.d.is_none() && plot.wo.is_none() {
                continue;
            }
            let pos = crate::hex::offset_to_axial(x, y);
            let Some(cid) = game.map.get(pos).and_then(|tile| tile.owner_city) else {
                continue;
            };
            let Some(city) = game.cities.get(&cid) else {
                continue;
            };
            if city.owner == 0 {
                continue;
            }
            any_seen.insert(cid);
            let entry = placed.entry(cid).or_default();
            if let Some(kind) = plot.wo.as_deref() {
                if let Some(name) = civvis_node_name(&game.rules.wonders, kind, "BUILDING_") {
                    let name = Name::new(&name);
                    if still_open.contains(&name) {
                        if let Some(tile) = game.map.tiles.get_mut(&pos) {
                            tile.wonder = tile.wonder.filter(|standing| *standing != name);
                        }
                    } else {
                        entry.1.push((name, pos));
                    }
                }
                continue;
            }
            if let Some(kind) = plot.d.as_deref() {
                // A placed-but-unbuilt district is not on the board yet: it
                // pays no adjacency, no route row, no yields of its own.
                if plot.dc == Some(false) {
                    // Read only current sight and a native parent. The tile's
                    // nearest-city fallback is fine for its ordinary ownership
                    // but could prepare a Spy in an entirely different city.
                    if kind == "DISTRICT_SPACEPORT" && plot.vis && !plot.p && plot.oc.is_some() {
                        foundation_cities.insert(cid);
                    }
                    continue;
                }
                if matches!(kind, "DISTRICT_CITY_CENTER" | "DISTRICT_WONDER") {
                    continue;
                }
                if let Some(name) = civvis_node_name(&game.rules.districts, kind, "DISTRICT_") {
                    entry.0.push((Name::new(&name), pos));
                }
            }
        }
    }
    game.host_visible_spaceport_foundations = std::sync::Arc::new(foundation_cities);
    for cid in any_seen {
        let (districts, wonders) = placed.remove(&cid).unwrap_or_default();
        let Some(city) = game.cities.get_mut(&cid) else {
            continue;
        };
        city.districts.clear();
        city.wonders.clear();
        for (name, pos) in &districts {
            city.districts.insert(*name, *pos);
        }
        for (name, pos) in &wonders {
            city.wonders.insert(*name, *pos);
        }
        for (name, pos) in districts {
            if let Some(tile) = game.map.tiles.get_mut(&pos) {
                tile.improvement = None;
                tile.district = Some(name);
                tile.district_foundation = None;
                tile.wonder = None;
                tile.pillaged = snapshot
                    .plot(crate::hex::axial_to_offset(pos.0, pos.1))
                    .is_some_and(|plot| plot.p);
            }
            if game.district_has_defenses(name) {
                if let Some(plot) = snapshot.plot(crate::hex::axial_to_offset(pos.0, pos.1)) {
                    apply_foreign_encampment_health(game, cid, plot);
                }
            }
        }
        retain_observed_defending_districts(game, cid);
        for (name, pos) in wonders {
            if let Some(tile) = game.map.tiles.get_mut(&pos) {
                tile.improvement = None;
                tile.district = None;
                tile.district_foundation = None;
                tile.wonder = Some(name);
            }
        }
    }
}

/// Rival city records omit districts; their independent defenses cross with
/// the plot. Unknown pools use the existing own-city conservative fallback.
/// A measured zero outer capacity means no walls, rather than an unanswered API.
pub(super) fn apply_foreign_encampment_health(game: &mut crate::game::Game, cid: u32, plot: &Plot) {
    let pos = crate::hex::offset_to_axial(plot.x, plot.y);
    let Some(kind) = game.map.get(pos).and_then(|tile| tile.district) else {
        return;
    };
    if !game.district_has_defenses(kind) {
        return;
    }
    let max_wall = game.city_max_wall_hp(&game.cities[&cid]);
    let mut observed = game
        .defending_district_state(cid, pos)
        .unwrap_or_else(|| crate::game::DefendingDistrict::healthy(kind, pos, max_wall));
    observed.pillaged = plot.p;
    observed.hp = plot.dh.as_ref().map_or(100, |health| {
        district_garrison_hp(health.damage, health.max_damage)
    });
    observed.wall_hp = plot.dh.as_ref().map_or(max_wall, |health| {
        district_outer_hp(health.wall_damage, health.max_wall_damage, max_wall)
    });
    game.set_defending_district_state(cid, observed);
}
