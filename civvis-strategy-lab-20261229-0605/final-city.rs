fn report_last_board(lab:&str,g:&Game,who:usize) {
    use serde_json::json;
    let people=g.players.iter().filter(|p| p.is_major()).map(|p| {
        let cities=g.player_city_ids(p.id).into_iter().map(|id| {
            let c=&g.cities[&id];
            (id, c.name.clone(), c.pop, g.city_religion(c))
        }).collect::<Vec<_>>();
        (p.id,&p.civ,p.alive,&p.religion,cities)
    }).collect::<Vec<_>>();
    let last=g.log.iter().rev().take(125).map(|(pid,action)|(*pid,format!("{action:?}"))).collect::<Vec<_>>();
    let row=json!({"seed":g.seed,"turn":g.turn,"seat":who,"nations":people,"actions_reversed":last});
    let path=format!("{lab}/terminal.json");
    std::fs::write(path, serde_json::to_vec(&row).unwrap()).unwrap();
}
