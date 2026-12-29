    /// Offline study. Compare nine turns in a smaller city with ten at Magnus.
    pub(super) fn experimental_magnus_origin(
        &self, g: &Game, pid: usize, uid: u32, from: u32, dest: u32, strategy: GrandStrategy, native: bool,
    ) -> Option<u32> {
        if self.rival_rules_frozen || !self.plays_planning_rules()
            || g.turn > g.standard_duration(200)
            || g.players[pid].governor_roster.get("magnus")?.city != Some(from)
            || g.governor_effect(pid, from, crate::name!("incoming_trade_food")) <= 0.0
            || g.cities.get(&dest)?.owner != pid || g.at_war_with_a_major(pid)
            || (g.players[pid].gold_per_turn < 0.0 && g.players[pid].gold < 100.0)
        { return None; }
        let capital = &g.cities[&from];
        if capital.hp < 200 || capital.loyalty < 76.0 || (capital.last_attacked > 0 && g.turn.saturating_sub(capital.last_attacked) <= 4)
            || self.hint_city_in_reach_of_war(g,pid,from)
            || capital.queue.first().is_some_and(|item| match item {
                Item::Unit { unit } => *unit == "settler" || g.rules.units.get(*unit).is_some_and(|u| u.class=="military"),
                Item::District {district, ..} => *district=="spaceport",
                Item::Building {building} => matches!(building.as_str(), "ancient_walls"|"walls"|"medieval_walls"|"renaissance_walls"),
                Item::Wonder {..} | Item::Project {..} => true,
                _=>false
            })
        {return None;}
        let yields = |a,b| {
            if native {g.observed_route_options.get(&(a,b)).copied()}
            else {Some(g.trade_route_yields_from(pid,a,b))}
        };
        let current=yields(from,dest)?;
        let mut best=None;
        for city in g.player_city_ids(pid) {
            let small=&g.cities[&city];
            if city==from || small.pop>6 || small.pop>=capital.pop || small.hp<200
              || small.loyalty<76.0 || (small.last_attacked>0 && g.turn.saturating_sub(small.last_attacked)<=4)
              || g.city_housing_headroom(small)<2.0 || g.city_amenity_surplus(small)<0
              || self.hint_city_in_reach_of_war(g,pid,city)
              || !g.can_establish_trade_route(pid,city,from)
              || (!native && !g.can_transfer_trader(pid,uid,city)) {continue;}
            let Some(candidate)=yields(city,from) else {continue};
            let food=9.0*candidate.food-10.0*current.food;
            let prod=9.0*candidate.production-10.0*current.production;
            if food<=0.0 || prod<0.0
             || 9.0*candidate.gold<10.0*current.gold
             || 9.0*candidate.culture<10.0*current.culture
             || 9.0*candidate.science<10.0*current.science
             || 9.0*candidate.faith<10.0*current.faith
             || self.trader_departure_destination(g,pid,city,strategy)!=TraderDeparture::To(from) {continue;}
            let key=(food,prod,u32::MAX-city);
            if best.is_none_or(|x| key>x){best=Some(key);}
        }
        best.map(|(_,_,cid)| u32::MAX-cid)
    }

