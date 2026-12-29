fn inspect_economy(lab: &str, g: &Game, who: usize) {
    use std::io::Write;
    use serde_json::json;
    if g.turn > 61 { return; }
    let limit = g.rules.units["archer"].ranged_strength;
    let shooters = g.units.values().filter(|u| {
        if u.owner != who { return false; }
        let spec = &g.rules.units[u.kind];
        spec.class == "military" && spec.domain.as_deref().unwrap_or("land") == "land"
            && spec.ranged_strength >= limit
    }).map(|u| (u.id, u.kind, u.hp)).collect::<Vec<_>>();
    let row = json!({"seed":g.seed,"turn":g.turn,"seat":who,"cities":g.player_city_ids(who).len(),"shooters":shooters});
    let path = format!("{lab}/{}-{who}.jsonl",g.seed);
    let mut out = std::fs::OpenOptions::new().create(true).append(true).open(&path).unwrap();
    writeln!(&mut out,"{row}").unwrap();
}
