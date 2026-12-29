set -eu
cd "$LAB";mkdir -p growth-study
for f in feud-pre/*; do
  name=${f##*/}
  if test "$name" != target && test ! -e "growth-study/$name";then cp -cR "$f" growth-study/;fi
done
cd growth-study
python3 - <<'PY'
from pathlib import Path
def edit(name,a,b):
 p=Path(name);s=p.read_text(); assert s.count(a)==1,(p,a);p.write_text(s.replace(a,b))
edit('src/ai/advanced/units.rs',"""self.trader_transfers_to_spaceport_or_wonder(g, pid, uid, from, strategy)
                })""","""self.trader_transfers_to_spaceport_or_wonder(g, pid, uid, from, strategy)
                })
                .or_else(|| self.trial_growth_origin(g, pid, uid, from, strategy, None))""")
edit('src/bin/civvis_orders/trader_origin_coverage.rs',"""    let mut transfers = 0;""","""    let mut transfers = 0;
    let mut food_cities = BTreeSet::new();""")
edit('src/bin/civvis_orders/trader_origin_coverage.rs',"""            covered.insert(game.cities[&destination].owner);""","""            if let Some(origin) = ai.trial_host_growth_origin(game,0,unit,destination).filter(|cid|food_cities.insert(*cid)) {
                order.verb = Some("TELEPORT_TO_CITY".into());
                let (q, r) = game.cities[&origin].pos;
                order.pos = Some(axial_to_offset(q,r));
                transfers += 1;
            } else {
                covered.insert(game.cities[&destination].owner);
            }""")
PY
cat >> src/ai/advanced/science_trade.rs <<'RS'

// Local A/B variant only. Compare the current origin with an offered route
// from another city where more food would open a district slot sooner.
impl AdvancedAi {
    pub fn trial_host_growth_origin(&self,g:&Game,pid:usize,uid:u32,dst:u32)->Option<u32>{
        let from=g.city_at(g.units.get(&uid)?.pos)?;
        g.host_unit_facts.get(&uid)?.civ6_id?;
        let strategy=self.plan.as_ref().map_or(GrandStrategy::Science,|p|p.strategy);
        self.trial_growth_origin(g,pid,uid,from,strategy,Some(dst))
    }
    pub(super) fn trial_growth_origin(&self,g:&Game,pid:usize,uid:u32,from:u32,strategy:GrandStrategy,proposed:Option<u32>)->Option<u32>{
        if !self.trade_growth_to_district || self.lane_lost || !self.plays_planning_rules()
            || self.active_victory_target(g)!=Some(super::VictoryTarget::Science)
            || g.turn>g.standard_duration(160) || self.base.minor || self.base.barb
            || (proposed.is_none() && g.host_unit_facts.contains_key(&uid))
            || g.cities.get(&from)?.owner!=pid || !g.victory_conditions.science
            || self.city_calls_production_trader(g,pid,from)
            || self.points_wonder_at_head(g,pid,from).is_some()
            || g.players[pid].gold_per_turn<0.0 && g.players[pid].gold<100.0
        {return None;}
        let trader=g.units.get(&uid)?;
        if trader.owner!=pid || trader.kind!="trader" || trader.linked_to.is_some(){return None;}
        let marker=|cid| {
            let c=&g.cities[&cid];
            matches!(c.pop,3|6|9) && g.city_specialty_district_count(c)>=g.city_specialty_district_capacity(c)
                && g.city_housing_headroom(c)>=2.0 && g.city_amenity_surplus(c)>=0 && c.loyalty>=76.0
        };
        // Do not bounce between cities using the same district premium.
        if marker(from){return None;}
        let _memo=g.query_memo();
        let ids=g.player_city_ids(pid);
        if !ids.iter().any(|&id|marker(id)){return None;}
        let yields=|src,dst| {
            if proposed.is_some(){g.observed_route_options.get(&(src,dst)).copied()}
            else {Some(g.trade_route_yields_from(pid,src,dst))}
        };
        let (here_value,here_dst)=if let Some(dest)=proposed{
            (self.trade_route_destination_value_from(g,pid,Some(from),g.cities.get(&dest)?,strategy),dest)
        } else { self.best_trade_route_destination(g,pid,from,strategy)? };
        let here=yields(from,here_dst)?;
        ids.into_iter().filter_map(|cid|{
            let c=&g.cities[&cid];
            if cid==from || !marker(cid) || c.hp<200 || (c.last_attacked>0 && g.turn.saturating_sub(c.last_attacked)<=4)
                || (proposed.is_none() && !g.can_transfer_trader(pid,uid,cid))
                || g.units.values().any(|v|v.owner==pid && v.kind=="trader" && v.pos==c.pos && v.id!=uid)
                || self.city_calls_production_trader(g,pid,cid) || self.points_wonder_at_head(g,pid,cid).is_some()
            {return None;}
            let (value,dst)=self.best_trade_route_destination(g,pid,cid,strategy)?;
            let y=yields(cid,dst)?;
            let bonus=self.trade_growth_to_district_premium(g,pid,Some(cid),y);
            // A transfer forgoes one turn of yields. Move only for a
            // clear improvement, retaining route production and a positive economy.
            if !value.is_finite() || value<=here_value+6.0 || bonus<8.0
                || y.production+1e-8<here.production || y.food<=0.0
                || !g.can_establish_trade_route(pid,cid,dst)
            {return None;}
            Some((value,cid))
        }).max_by(|a,b|a.0.total_cmp(&b.0).then(b.1.cmp(&a.1))).map(|x|x.1)
    }
}
RS
