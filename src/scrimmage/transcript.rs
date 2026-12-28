//! Accept the same private draft as the Firaxis host. An opening supplies
//! the draft, grid and seed as a unit. Keep later host events out of play.
use super::*;
use civvis::leaders;
use civvis_rules::premier::{rotation, Draft};
use std::io::Read;
use std::path::Path;

#[path = "../sha256.rs"]
mod sha256;

#[cfg(test)]
mod tests;

pub(super) struct Transcript {
    draft: Draft,
    checked_rounds: Option<usize>,
    opening: Option<Archive>,
}

struct Archive {
    bytes: Vec<u8>,
    receipt: Value,
    seed: u64,
}

fn read(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(limit + 1).read_to_end(&mut buf))
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    if buf.len() as u64 > limit {
        return Err(format!("input exceeds {limit} bytes"));
    }
    Ok(buf)
}

fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    serde_json::from_slice(bytes).map_err(|e| e.to_string())
}

impl Transcript {
    pub(super) fn load(
        draft: Option<&str>,
        history: Option<&str>,
        opening: Option<&str>,
    ) -> Result<Option<Self>, String> {
        let (draft, opening) = match (draft, opening) {
            (Some(_), Some(_)) => return Err("an archived opening already contains a draft".into()),
            (None, None) if history.is_some() => {
                return Err("supply a draft or opening for this history".into())
            }
            (None, None) => return Ok(None),
            (Some(path), None) => (decode(&read(Path::new(path), 128_000)?)?, None),
            (None, Some(path)) => {
                let arm = Path::new(path);
                let game: Value = decode(&read(&arm.join("match.json"), 16_000_000)?)?;
                let bytes = read(&arm.join("opening.json"), 2_000_000)?;
                let draft = serde_json::from_value(game["inputs"]["draft"].clone())
                    .map_err(|e| format!("missing or invalid private draft: {e}"))?;
                let archive = Archive::verified(&game, &draft, bytes)?;
                (draft, Some(archive))
            }
        };
        let rounds: Option<Vec<Vec<Draft>>> = history
            .map(|path| decode(&read(Path::new(path), 16_000_000)?))
            .transpose()?;
        Self::checked(draft, rounds, opening).map(Some)
    }

    fn checked(
        draft: Draft,
        rounds: Option<Vec<Vec<Draft>>>,
        opening: Option<Archive>,
    ) -> Result<Self, String> {
        let expected = rounds.as_deref().map(rotation).transpose()?;
        draft.validate(expected.as_ref())?;
        for leader in &draft.seats {
            if leaders::of_type(leader).is_none() {
                return Err(format!("unsupported Premier leader {leader}"));
            }
        }
        Ok(Self {
            draft,
            checked_rounds: rounds.map(|r| r.len()),
            opening,
        })
    }

    pub(super) fn map(&self) -> &str {
        &self.draft.map
    }

    pub(super) fn seed(&self) -> Option<u64> {
        self.opening.as_ref().map(|a| a.seed)
    }

    pub(super) fn game(&self, mut options: GameOptions) -> Result<Game, String> {
        options.civs = self.draft.seats.to_vec();
        let game = if let Some(a) = &self.opening {
            // The archive bypasses random map generation, where these
            // scripts normally adjust the lobby dimensions.
            (options.width, options.height) = options
                .map_script
                .grid_dimensions(options.width, options.height);
            Game::from_premier_board(options, &a.bytes)?
        } else {
            Game::new_with(options)
        };
        for (seat, expected) in self.draft.seats.iter().enumerate() {
            let player = game.players.get(seat).ok_or("missing drafted player")?;
            let actual = game
                .observed_leader_types
                .get(&seat)
                .map(String::as_str)
                .or_else(|| leaders::who_plays(&player.civ).map(|l| l.host));
            if actual != Some(expected.as_str())
                || Some(player.civ.as_str()) != leaders::of_type(expected).map(|l| l.civ)
            {
                return Err(format!("drafted leader changed at seat {seat}"));
            }
        }
        Ok(game)
    }

    pub(super) fn record(&self, report: &mut Value) {
        report["draft"] = json!(self.draft);
        report["checked_rounds"] = json!(self.checked_rounds);
        if let Some(a) = &self.opening {
            report["opening"] = a.receipt.clone();
        }
    }
}

impl Archive {
    fn verified(game: &Value, draft: &Draft, bytes: Vec<u8>) -> Result<Self, String> {
        let receipt = &game["opening"];
        if game["format"] != "private-premier-practice"
            || !matches!(game["side"].as_str(), Some("civvis" | "control"))
            || game["errors"] != json!([])
            || game["technical_review"] != json!([])
            || game["inputs"]["database"]["victories"]["profile"] != "bbg_default"
            || game["inputs"]["database"]["stock_disabled"] != true
            || !matches!(
                receipt["format"].as_str(),
                Some("cpl-bbm-board-1" | "cpl-bbm-board-2")
            )
            || receipt["sha256"] != sha256::sha256_hex(&bytes)
        {
            return Err("invalid or unverified private opening receipt".into());
        }
        let grid: Value = decode(&bytes)?;
        let req = &game["requested"];
        let log = &game["observed"];
        let seed = req["MapSeed"].as_u64().ok_or("missing map seed")?;
        let seed_text = seed.to_string();
        let count = grid["tiles"].as_array().ok_or("missing tiles")?.len();
        if receipt["tiles"] != count
            || grid["format"] != receipt["format"]
            || req["CaptureGrid"] != true
            || req["MajorPlayers"] != 8
            || req["Teams"] != json!(SEATS)
            || req["PracticeMap"] != draft.map
            || req["DraftLeaders"] != json!(draft.seats)
            || req["GameSeed"] != seed
            || grid["game_seed"] != seed
            || grid["map_seed"] != seed
            || log["seed"].as_str() != Some(seed_text.as_str())
            || log["sync_seed"].as_str() != Some(seed_text.as_str())
            || log["board"] != grid["board"]
            || log["map_script"] != req["MapScript"]
            || log["phase"].as_str().is_none_or(str::is_empty)
            || log["phase"] != log["simultaneous"]
            || log["limit"].as_str().is_none_or(str::is_empty)
            || log["limit"] != log["speed_limit"]
            || log["wonders"] != joined(&grid["wonders"], |v| Some(v.as_str()?.to_string()))?
        {
            return Err("private opening and host settings disagree".into());
        }
        for (key, expected) in EXPECTED {
            if log[*key].as_str() != Some(*expected) {
                return Err(format!("missing or unexpected {key} in opening"));
            }
        }
        for (seat, team) in SEATS.iter().enumerate() {
            let coords = &grid["starts"][seat];
            if log[format!("leader.{seat}")] != draft.seats[seat]
                || log[format!("team.{seat}")].as_str() != Some(["0", "1"][*team])
                || log[format!("cheat.{seat}")] != "0"
                || log[format!("difficulty.{seat}")] != "DIFFICULTY_PRINCE"
                || log[format!("start.{seat}")] != format!("{},{}", coords[0], coords[1])
            {
                return Err(format!("private opening differs at seat {seat}"));
            }
        }
        let mut minors = BTreeSet::new();
        for (id, xy) in grid["minors"].as_object().ok_or("missing city-states")? {
            minors.insert(format!("{id}@{}:{}", xy[0], xy[1]));
        }
        let seats = joined(&grid["minor_seats"], |v| {
            Some(format!("{}:{}", v[0].as_u64()?, v[1].as_str()?))
        })?;
        if log["minor_seats"] != seats
            || log["minors"] != minors.into_iter().collect::<Vec<_>>().join(",")
        {
            return Err("private city-state seats differ".into());
        }
        let count_logged = log
            .as_object()
            .ok_or("missing host readbacks")?
            .keys()
            .filter(|name| name.starts_with("army."))
            .count();
        if receipt["format"] == "cpl-bbm-board-2" {
            let armies = grid["armies"].as_array().ok_or("missing starting army")?;
            if count_logged != 20 || armies.len() != 20 {
                return Err("missing or additional starting armies".into());
            }
            for (i, army) in armies.iter().enumerate() {
                let seat = if i < 8 {
                    i as u64
                } else {
                    grid["minor_seats"][i - 8][0]
                        .as_u64()
                        .ok_or("bad native slot")?
                };
                let parts = joined(army, |v| {
                    Some(format!(
                        "{}@{}:{}",
                        v[0].as_str()?,
                        v[1].as_u64()?,
                        v[2].as_u64()?
                    ))
                })?;
                if log[format!("army.{seat}")] != parts {
                    return Err("soldier or settler differs from host record".into());
                }
            }
        } else if count_logged != 0 || grid.get("armies").is_some() {
            return Err("a legacy replay cannot discard an observed army".into());
        }
        Ok(Self {
            bytes,
            receipt: json!({"format":receipt["format"],"sha256":receipt["sha256"],"tiles":count,"board":log["board"]}),
            seed,
        })
    }
}

// Host records for wonders and city-state seats are sorted as text.
fn joined(items: &Value, format: impl Fn(&Value) -> Option<String>) -> Result<String, String> {
    let values: BTreeSet<String> = items
        .as_array()
        .ok_or("expected opening list")?
        .iter()
        .map(format)
        .collect::<Option<_>>()
        .ok_or("bad opening entry")?;
    Ok(values.into_iter().collect::<Vec<_>>().join(","))
}

const EXPECTED: &[(&str, &str)] = &[
    ("bbm", "true"),
    ("complete", "yes"),
    ("placement", "true"),
    ("grid", "v1"),
    ("opening_turn", "1"),
    ("unassisted", "1"),
    ("stock_modifiers", "0"),
    ("game.PRIVATE_GAME", "true"),
    ("game.MPH_OFFICIAL_GAME", "false"),
    ("ruleset", "RULESET_EXPANSION_2"),
    ("speed", "GAMESPEED_ONLINE"),
    ("era", "ERA_ANCIENT"),
    ("map_size", "MAPSIZE_STANDARD"),
    ("game.MPH_PRESET", "4"),
    ("game.GAME_NO_BARBARIANS", "true"),
    ("game.GAME_NO_GOODY_HUTS", "false"),
    ("game.CITY_STATE_COUNT", "12"),
    ("game.GAME_ALLIES_SHARE_VISIBILITY", "true"),
    ("game.GAME_REALISM", "0"),
    ("map.start", "1"),
    ("map.world_age", "1"),
    ("game.VictoryMasterSlider", "5"),
    ("game.BBGVictorySpeedSlider", "5"),
    ("territorial", "false"),
    ("game.VICTORY_CONQUEST", "true"),
    ("game.VICTORY_CULTURE", "true"),
    ("game.VICTORY_DIPLOMATIC", "true"),
    ("game.VICTORY_RELIGIOUS", "true"),
    ("game.VICTORY_SCORE", "true"),
    ("game.VICTORY_TECHNOLOGY", "true"),
];
