fn inspect_economy(lab:&str,g:&Game,who:usize) {
    use std::io::Write;
    use serde_json::json;
    let runners=g.units.values().filter(|u|u.owner==who && u.kind=="trader").map(|u|(u.id,u.pos,u.moves_left)).collect::<Vec<_>>();
    let active=g.routes.iter().filter(|r|r.owner==who).map(|r|(r.origin,r.dest,r.ends)).collect::<Vec<_>>();
    let cities=g.player_city_ids(who).into_iter().map(|id| {
       let c=&g.cities[&id]; (id,c.pos,c.name.clone(),c.pop,c.food)
    }).collect::<Vec<_>>();
    let row=json!({"seed":g.seed,"turn":g.turn,"seat":who,"traders":runners,"active":active,"cities":cities});
    let path=format!("{lab}/{}-{who}.jsonl",g.seed);
    let mut out=std::fs::OpenOptions::new().create(true).append(true).open(&path).unwrap();
    writeln!(&mut out,"{row}").unwrap();
}
