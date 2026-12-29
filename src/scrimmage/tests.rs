//! Paired starts, seat order and the effective information and difficulty of the contenders.
use super::*;

fn parse(line: &str) -> Result<Match, String> {
    Match::parse(
        &line
            .split_whitespace()
            .map(str::to_string)
            .collect::<Vec<_>>(),
    )
}

const TEAMS: &str = "--side-a siege,jack,holy,moonshot --side-b swing,foundry,tourist,forward";

#[cfg(any())]
fn no_silent_rung_changes_short_games_or_unpaired_tables() {
    for other in [
        "--pairs 0",
        "--jobs 0",
        "--map earth",
        "--map lakes --map pangaea",
        "--seed 18446744073709551615 --pairs 2",
        "--mods custom",
        "--turns 20",
        "--difficulty deity",
        "--cheat-levels 1",
        "--no-fog-honest",
    ] {
        assert!(parse(&format!("{TEAMS} {other}")).is_err(), "{other}");
    }
    for bad in [
        "",
        "--side-a siege --side-b ghost",
        "--side-a siege --side-b jack --require-clear-start",
        "--side-a jack --side-b holy,moonshot",
        "--side-a jack,holy --side-b siege,tourist",
    ] {
        assert!(parse(bad).is_err(), "{bad}");
    }
}

#[cfg(any())]
fn the_same_seats_get_the_same_map_and_opposite_agents() {
    let study = parse(&format!("{TEAMS} --inspect-starts")).unwrap();
    let names = |leg| study.lineup(leg).iter().map(|r| r.id).collect::<Vec<_>>();
    assert_eq!(
        names(0),
        ["siege", "swing", "foundry", "jack", "tourist", "holy", "moonshot", "forward"]
    );
    assert_eq!(
        names(1),
        ["swing", "siege", "jack", "foundry", "holy", "tourist", "forward", "moonshot"]
    );
    let options = study.options(812_159);
    assert_eq!(
        (options.width, options.height, options.city_states),
        (84, 54, 12)
    );
    assert_eq!(options.map_topology, MapTopology::Flat);
    assert_eq!(options.start_position, StartPosition::Balanced);
    assert_eq!(options.world_age, WorldAge::New);
    assert!(!options.barbarians);
    assert_eq!((options.disaster_intensity, options.start_era), (0, 0));
    let game = Game::new_with(options);
    let agents = fleet(&game, &study.lineup(0)).unwrap();
    assert!(agents[..8].iter().all(|ai| ai.uses_player_observation()));
    let report = study.pair(game.seed).unwrap();
    assert_eq!(report["ruleset"], "cpl_practice");
    assert_eq!(report["rules_fingerprint"], game.rules.source_fingerprint());
    assert!(game.rules.resources.contains_key("p0k_maple"));
    let balances = report["opening_balances"].as_array().unwrap();
    assert_eq!(balances.len(), 20);
    for (i, row) in balances.iter().enumerate() {
        assert_eq!(
            *row,
            json!({
                "seat": i, "city_state": i >= 8, "gold": 5.0, "faith": 0.0,
                "land": if i < 8 { 1 } else { 2 }, "naval": 0, "cities": 0, "settlers": 1,
            })
        );
    }
    assert_eq!(report["teams"], json!(SEATS));
    assert_eq!(report["max_turns"], 250);
    assert_eq!(report["lobby"]["world_age"], "new");
    assert_eq!(report["lobby"]["start_position"], "balanced");
    assert_eq!(report["lobby"]["barbarians"], false);
    assert_eq!(report["lobby"]["modes"], json!([]));
    assert_eq!(report["starts"], starts::review(&game, 8).unwrap());
    assert!(report["starts"]["pl6_review"].is_array());
    assert!(report.get("games").is_none());
}

#[cfg(any())]
fn duel_does_not_inherit_team_rules() {
    let duel = parse("--side-a jack --side-b siege --inspect-starts --map pangaea").unwrap();
    let report = duel.pair(6).unwrap();
    assert!(report.get("opening_balances").is_none());
    assert_eq!(report["format"], "duel_practice");
    assert_eq!(report["ruleset"], "bbg");
    assert!(report["starts"].get("expansion").is_none());
    assert_eq!(report["teams"], json!([null, null]));
    assert_eq!(report["cheat_levels"], json!({"0":0,"1":0}));
    assert!(report["starts"].get("pl6_review").is_none());
    assert_eq!(duel.lineup(1)[0].id, "siege");
}

#[cfg(any())]
fn a_duel_deadline_changes_only_the_limit_and_religious_victory() {
    let args = "--side-a siege --side-b jack --inspect-starts";
    let baseline = parse(args).unwrap().pair(33).unwrap();
    assert_eq!(baseline["max_turns"], 250);
    assert_eq!(baseline["lobby"]["victories"]["religious"], true);
    for limit in [137, 150, 250] {
        let trial = parse(&format!("{args} --duel-no-religious-victory {limit}")).unwrap();
        let report = trial.pair(33).unwrap();
        let mut expected = baseline.clone();
        expected["format"] = json!("duel_no_religious_victory");
        expected["max_turns"] = json!(limit);
        expected["lobby"]["victories"]["religious"] = json!(false);
        assert_eq!(report, expected);
    }
    for bad in [
        "",
        "0",
        "149",
        "151",
        "2500",
        "137 --duel-no-religious-victory 150",
    ] {
        assert!(parse(&format!("{args} --duel-no-religious-victory {bad}")).is_err());
    }
    assert!(parse(&format!("--duel-no-religious-victory 150 {TEAMS}")).is_err());
}

#[cfg(any())]
fn every_practice_map_deals_all_major_seats_under_the_same_settings() {
    assert_eq!(MAPS.len(), 9);
    assert!(parse(&format!("{TEAMS} --map highlands")).is_err());
    assert!(parse("--side-a jack --side-b siege --map highlands").is_ok());
    for map in MAPS {
        let study = parse(&format!("{TEAMS} --map {map} --inspect-starts")).unwrap();
        let report = study.pair(20261228).unwrap();
        assert_eq!(report["map"], map);
        let (w, h) = if map == "rich_riverlands" {
            (74, 46)
        } else {
            (84, 54)
        };
        assert_eq!(report["lobby"]["width"], w);
        assert_eq!(report["lobby"]["height"], h);
        if map == "east_west" {
            assert!(
                report["starts"]["pl6_review"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|flag| !flag["issue"].as_str().unwrap().starts_with("east_west_")),
                "{}",
                report["starts"]["pl6_review"]
            );
        }
        let expansion = report["starts"]["expansion"].as_array().unwrap();
        assert_eq!(expansion.len(), 8);
        let required = if matches!(
            map,
            "rich_highlands" | "rich_riverlands" | "east_west" | "lakes" | "pangaea" | "seven_seas"
        ) {
            3
        } else {
            2
        };
        for (seat, evidence) in expansion.iter().enumerate() {
            if let Some(sites) = evidence.as_array() {
                assert_eq!(sites.len(), required);
                assert!(sites
                    .iter()
                    .all(|site| (1..=7).contains(&site["turn"].as_u64().unwrap())));
            } else {
                let flags = report["starts"]["pl6_review"].as_array().unwrap();
                assert!(flags
                    .iter()
                    .any(|f| f["issue"] == "review_expansion" && f["seat"] == seat));
            }
        }
        assert_eq!(report["starts"]["settlers"].as_array().unwrap().len(), 8);
        assert_eq!(
            report["cheat_levels"],
            json!({"0":0,"1":0,"2":0,"3":0,"4":0,"5":0,"6":0,"7":0})
        );
        assert_eq!(report["lobby"]["shape"], "flat");
    }
}

#[cfg(any())]
fn a_team_uses_a_second_continent_or_stays_on_the_remap_list() {
    let study = parse(&format!("{TEAMS} --map east_west --inspect-starts")).unwrap();
    let report = study.pair(20261230).unwrap();
    let review = &report["starts"]["pl6_review"];
    assert!(
        review
            .as_array()
            .unwrap()
            .iter()
            .all(|flag| flag["issue"] != "single_continent"),
        "{review}"
    );
    let blocked = study.pair(20261244).unwrap();
    assert!(blocked["starts"]["pl6_review"]
        .as_array()
        .unwrap()
        .iter()
        .any(|flag| flag["issue"] == "single_continent"));
}

#[cfg(any())]
fn league_wonder_pool_fills_the_slot_without_changing_a_duel() {
    let study = parse(&format!("{TEAMS} --inspect-starts")).unwrap();
    // The stock deal on this seed includes Matterhorn.
    let seed = 20261232;
    let mut stock = study.options(seed);
    stock.excluded_natural_wonders = &[];
    let game = Game::new_with(stock);
    let pool_size = game
        .rules
        .features
        .values()
        .filter(|f| f.natural_wonder)
        .count();
    assert_eq!(pool_size, 54);
    for &feature in EXCLUDED {
        assert!(game.rules.features[feature].natural_wonder);
    }
    assert_eq!(pool_size - EXCLUDED.len(), 51);
    let before = starts::review(&game, 8).unwrap();
    let after = study.pair(seed).unwrap();
    let pool = before["natural_wonders"].as_array().unwrap();
    assert!(pool.contains(&json!("matterhorn")));
    let replacement = after["starts"]["natural_wonders"].as_array().unwrap();
    assert_eq!(pool.len(), replacement.len());
    assert!(EXCLUDED
        .iter()
        .all(|name| !replacement.contains(&json!(name))));
    assert_eq!(after["lobby"]["excluded_natural_wonders"], json!(EXCLUDED));
    assert_eq!(after["starts"], study.pair(seed).unwrap()["starts"]);
    let duel = parse("--side-a jack --side-b siege --inspect-starts").unwrap();
    assert!(duel.options(seed).excluded_natural_wonders.is_empty());
}

#[cfg(any())]
fn excluding_a_wonder_that_loses_its_site_keeps_the_deal() {
    let study = parse(&format!(
        "{TEAMS} --map continents_islands --inspect-starts"
    ))
    .unwrap();
    let seed = 20261237;
    let mut stock = study.options(seed);
    stock.excluded_natural_wonders = &[];
    let before = starts::review(&Game::new_with(stock), 8).unwrap();
    assert!(before["pl6_review"]
        .as_array()
        .unwrap()
        .iter()
        .all(|flag| flag["issue"] != "excluded_wonder"));
    assert_eq!(before, study.pair(seed).unwrap()["starts"]);
}

#[cfg(any())]
fn screened_maps_keep_every_seed_and_only_play_complete_openings() {
    let mut study = parse(&format!("{TEAMS} --require-clear-start --inspect-starts")).unwrap();
    for seed in 501..521 {
        let report = study.pair(seed).unwrap();
        let clear = report["starts"]["pl6_review"]
            .as_array()
            .unwrap()
            .is_empty();
        assert_eq!(report["start_accepted"], clear);
        if !clear {
            study.inspect = false;
            assert_eq!(report, study.pair(seed).unwrap());
            return;
        }
    }
    panic!("expected at least one opening needing review");
}
