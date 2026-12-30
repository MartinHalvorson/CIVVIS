//! What an observation says of the world as a whole.

use super::*;

/// The document but for its long lists and the seat's own empire, which are
/// moved into it afterwards.
pub(super) fn world(viewer: &Viewer) -> Value {
    let Viewer {
        g, pid, omniscient, ..
    } = *viewer;
    json!({
        "turn": g.turn,
        "max_turns": g.max_turns,
        // `max_turns` remains the setup value a successor game should inherit.
        // This nullable field is the live rule: playing on explicitly removes
        // that cap, so clients must display infinity rather than a stale turn.
        "turn_limit": g.turn_limit(),
        "seed": g.seed,
        "game_speed": g.game_speed.id(),
        // The pace benchmarks assume an Ancient start, even when the
        // civilization has long since reached another era.
        "start_era": crate::setup::start_era_id(g.start_era),
        // What a Delegation and an Embassy cost at this speed.
        "mission_gold": {
            "delegation": g.diplomatic_mission_gold(crate::game::DELEGATION_GOLD),
            "embassy": g.diplomatic_mission_gold(crate::game::EMBASSY_GOLD),
        },
        // The setup panel can faithfully read a running arena back after a
        // reload, including its selected deadline. Worlds carry the stock
        // value but never consult it.
        "tactics": g.tactics,
        // Where each side's flag stands, on the arena shape that plants
        // them. Published to every viewer **through the fog**, deliberately:
        // a flag is the battle's objective and its position is common
        // ground — both commanders marched in knowing where the other's
        // flag was, and a capture-the-flag battle in which you must first go
        // and find the thing you are capturing is a different game. What the
        // fog still hides is everything around it: whose army is standing
        // there and in what strength.
        "arena_flags": g.arena_flags
            .iter()
            .map(|(owner, at)| json!({"owner": owner, "pos": at}))
            .collect::<Vec<_>>(),
        // The handicap the game is being played on. The save list has always
        // reported this for games nobody is playing; without it here the setup
        // panel could not tell a reloaded page which difficulty the game on
        // screen was started at, and offered to restart it at the stock one.
        "difficulty": g.difficulty,
        // The seats dealt their own place on the scale of cheating (0 to 6,
        // `Game::seat_cheat_levels`), by seat. Empty on an ordinary table.
        "seat_cheat_levels": g.seat_cheat_levels,
        "world_era": g.world_era,
        // The bomb is invented once, for the whole world. This says only that
        // somebody has finished the research that unlocks nuclear devices —
        // never who — so it is a fact about the age like `world_era` beside it
        // rather than a look inside a rival's tech tree. Nothing un-invents it:
        // a world that has built the bomb has built it even after the empire
        // that did is gone. Which research it is comes from the rules, so the
        // tech's name is not written down a second time here.
        "nuclear_weapons_unlocked": g.rules.projects.get("build_nuclear_device")
            .and_then(|spec| spec.tech.as_ref())
            .is_some_and(|tech| g.players.iter().any(|p| p.techs.contains(tech))),
        "climate_phase": g.climate_phase,
        "climate_points": g.climate_points(),
        "disaster_intensity": g.disaster_intensity(),
        "storms": storms(viewer),
        "road_traders": road_traders(viewer),
        "droughts": droughts(viewer),
        "player": pid,
        "current": g.current,
        "map": {
            "size": g.map_size().id,
            "size_name": g.map_size().name,
            "script": g.map_script.id(),
            // The world's shape, which the browser needs in order to know
            // whether it is drawing a rectangle or a globe. It is read off the
            // map rather than off the setup, so a loaded save answers too.
            "shape": crate::setup::MapTopology::of_world(&g.map).id(),
            // Whether east and west are the same edge. A Tactics arena is the
            // one shape where they are not, and the browser cannot infer that
            // from `shape`: an arena is flat like every stock script and only
            // its walls tell it apart. Without this the chart unrolls a walled
            // field, and a unit at the east wall is drawn past the west one.
            "wrap_x": g.map.wraps_east_west(),
            "poles": g.map_poles.id(),
            "start_position": g.start_position.id(),
            "world_age": g.world_age.id(),
            "width": g.map.width,
            "height": g.map.height,
            "default_players": g.map_size().default_players,
            "max_players": g.map_size().max_players,
            "default_city_states": g.map_size().default_city_states,
            "max_city_states": g.map_size().max_city_states,
            "max_religions": g.max_religions(),
            "natural_wonders": g.map_size().natural_wonders,
            "continents": g.map_size().continents,
        },
        "spies": g
            .spies
            .values()
            .filter(|spy| omniscient || spy.owner == pid || spy.captured_by == Some(pid))
            .collect::<Vec<_>>(),
        "quick_deals": if omniscient { Vec::new() } else { g.quick_deals(pid) },
        // Everything the rivals would sell the person who plays from this, each at
        // its owner's lowest price. Null where nobody plays.
        "asking_prices": asking_prices(viewer),
        "active_trade_deals": g.active_trade_deals.iter()
            .filter(|deal| deal.from == pid || deal.to == pid)
            .collect::<Vec<_>>(),
        "pending_deals": g.pending_deals.iter()
            .filter(|deal| deal.from == pid || deal.to == pid)
            .collect::<Vec<_>>(),
        "congress": g.congress,
        "active_congress_effects": g.active_congress_effects,
        "pending_emergencies": g.pending_emergencies,
        "active_emergencies": g.active_emergencies,
        "competitions": g.running_competitions().collect::<Vec<_>>(),
        "barbarian_alerts": barbarian_alerts(viewer),
        // Every detonation, newest last. Shown whole for the same reason wars
        // are: a mushroom cloud is not a thing one civilization keeps to
        // itself, and a client needs the account to place the blast on the map
        // rather than inferring one from a ring of fallout.
        "nuclear_strikes": nuclear_strikes_json(g),
        // Every black swan struck on this world, oldest first, and whether
        // some part of it is still going on (`game/black_swan.rs`). World
        // news, like a detonation: empty in a game nobody struck one on.
        "black_swans": g.black_swans.iter().map(|swan| swan.json(g.turn)).collect::<Vec<_>>(),
        // The whole game, turn by turn, for the result screen's graphs. Only
        // a finished game sends it: the story is over, so nothing in it is
        // still fog, and a running game's frames do not carry the weight.
        "game_stats": if g.is_finished() { game_stats_json(g) } else { Value::Null },
        "winner": g.winner,
        "winners": g.winning_players(),
        // A terminal Tactics draw has no winner, so clients must not infer
        // liveness from `winner` alone. `draw` makes that one result explicit;
        // `finished` is the generic lifecycle answer every driver needs.
        "finished": g.is_finished(),
        "draw": g.is_draw(),
        "victory_type": g.victory_type,
        // How that result is written: the type for every ordinary victory, and
        // the Mercy Rule's lane notation for a mercy ending, composed here so
        // every surface says the same thing about the same game. Empty while a
        // game is live, exactly as `victory_type` is.
        "victory_label": g.victory_label(),
        // The turn a finished game is reported on, which is usually the live
        // turn of a victory. A score tiebreak or Tactics draw is settled on
        // the wrap out of the final turn, so a 250-turn game reads turn 250
        // and not the turn 251 nobody plays. Empty while a game is live.
        "victory_turn": g.is_finished().then(|| g.reported_turn()),
        // The civilization that owns every city, once one does. "Last civ
        // standing" means playing to this point, so a result already here has no
        // turn to give.
        "last_civ_standing": g.last_side_standing(),
        // The result this world was already given, if it was asked for one
        // more turn. The game is live again, so `winner` is empty; this is how
        // a viewer is still told whose victory the extra turns are borrowed
        // from, and what can end the continuation.
        "decided": g.decided.as_ref().map(|decided| json!({
            "winner": decided.winner,
            "civ": g.players.get(decided.winner).map(|player| player.civ.clone()),
            "victory_type": decided.victory_type,
            "victory_label": decided.victory_label(),
            "turn": decided.turn,
            "mode": decided.mode.as_str(),
        })),
        // What has happened to this civilization lately, newest last. An
        // omniscient viewer watches whichever seat it is observing, so the
        // spectator log follows the same seat as the rest of the frame.
        "events": recent_events(g, pid, omniscient),
    })
}

/// Weather is only reported where the player can actually see it.
fn storms(viewer: &Viewer) -> Vec<Value> {
    let g = viewer.g;
    g.storms
        .iter()
        .filter(|storm| viewer.sees(&storm.pos))
        .map(|storm| {
            json!({
                "kind": storm.kind,
                "pos": [storm.pos.0, storm.pos.1],
                "severity": storm.severity,
                "ends": storm.ends,
            })
        })
        .collect()
}

/// A drought is trimmed to the tiles the player can see it on.
fn droughts(viewer: &Viewer) -> Vec<Value> {
    let g = viewer.g;
    g.droughts
        .iter()
        .filter_map(|drought| {
            let tiles: Vec<[i32; 2]> = drought
                .tiles
                .iter()
                .filter(|pos| viewer.sees(pos))
                .map(|pos| [pos.0, pos.1])
                .collect();
            (!tiles.is_empty()).then(|| {
                json!({
                    "tiles": tiles,
                    "severity": drought.severity,
                    "ends": drought.ends,
                })
            })
        })
        .collect()
}

/// Traders between their cities, where this viewer can see them. Idle
/// ones are ordinary units; these are what a raider plunders.
fn road_traders(viewer: &Viewer) -> Vec<Value> {
    let g = viewer.g;
    g.routes
        .iter()
        .filter_map(|route| Some((route, g.trader_position(route)?)))
        .filter(|(route, at)| {
            g.city_at(*at).is_none() && (route.owner == viewer.pid || viewer.sees(at))
        })
        .map(|(route, at)| {
            json!({
                "id": format!("{}-{}", route.origin, route.dest),
                "owner": route.owner,
                "pos": [at.0, at.1],
            })
        })
        .collect()
}

/// The camps in sight that are on alert, what they mean to raid, and until
/// when.
fn barbarian_alerts(viewer: &Viewer) -> Vec<Value> {
    let g = viewer.g;
    g.barb_alerted_until
        .iter()
        .filter(|(camp, _)| {
            if viewer.omniscient {
                g.map.tiles.contains_key(camp)
            } else {
                viewer.in_sight.contains(camp)
            }
        })
        .map(|(camp, until)| {
            json!({
                "camp": [camp.0, camp.1],
                "target": g.barb_camp_targets.get(camp).map(|target| [target.0, target.1]),
                "until": until,
            })
        })
        .collect()
}

fn asking_prices(viewer: &Viewer) -> Value {
    let (g, pid) = (viewer.g, viewer.pid);
    if viewer.omniscient || !g.is_human_seat(pid) {
        return Value::Null;
    }
    let known = units_and_cities::known_city_owners(viewer);
    let prices = g.asking_prices(pid, |city, owner| known.get(&city) == Some(&owner));
    prices.iter().map(asking_price).collect()
}

/// One row, with neither the terms a deal does not have nor what does not apply.
fn asking_price(row: &AskingPrice) -> Value {
    let mut fields = json!({
        "partner": row.partner,
        "category": row.category,
        "item": row.item,
        "asking": row.asking,
        "worth": row.worth.round(),
        "request": terms(&row.request),
    });
    if let Some(price) = row.price {
        fields["price"] = json!(price);
        fields["offer"] = terms(&row.offer);
    }
    if row.short > 0.0 {
        fields["short"] = json!(row.short);
    }
    if let Some(why) = row.why {
        fields["why"] = json!(why);
    }
    fields
}

fn terms(items: &DealItems) -> Value {
    let mut terms = json!(items);
    if let Some(terms) = terms.as_object_mut() {
        terms.retain(|_, term| {
            let nothing = term.as_f64() == Some(0.0)
                || term == &json!(false)
                || term.as_array().is_some_and(Vec::is_empty)
                || term.as_object().is_some_and(|goods| goods.is_empty());
            !nothing
        });
    }
    terms
}
