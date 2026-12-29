from pathlib import Path
root=Path('guard-trace/src/ai/advanced')
def add(file,old,new):
 p=root/file;s=p.read_text();assert s.count(old)==1,(file,s.count(old));p.write_text(s.replace(old,new))
key='                for (uid, shot) in items[..len].iter().flatten().copied() {'
add('last_orders.rs',key,key+'''
                    if g.turn==70 && seat==0 && std::env::var_os("TRACE_POST").is_some(){
                        eprintln!("POST t{} p{} u{} {:?} action {:?}",g.turn,seat,uid,step,action);
                    }''')
p='defend_force_holds_the_city.rs'
key='''        let members = self.hold_force_members(cid);
        let mut candidates: Vec<u32> = g'''
add(p,key,'''        if g.turn==70 && pid==0 && std::env::var_os("TRACE_POST").is_some() {
            for uid in g.player_unit_ids(pid) {
                let u=&g.units[&uid];
                if u.kind!="heavy_chariot" {continue;}
                eprintln!("GUARD {} city={} taken={} pos={:?} moves={} member={} can={} centre={} claimed={} battle={} builder={} settler={} guarding={} reserved={} active_siege={} staging_siege={} civilian={}",
                  uid,cid,taken.contains(&uid),u.pos,u.moves_left,self.defend_hold_member_v2(uid),self.hold_candidate(g,pid,uid,claimed),Self::centre_soldier(g,pid,uid),
                  claimed.contains(&uid),self.battle_planner_claims(uid),self.builder_guard_reserved(uid),self.guard_is_bound_to_any_settler(uid),self.guard_is_reserved_for_civilian(uid),self.unit_is_reserved(uid),self.active_siege_member(g,pid,uid),self.staging_siege_member(g,pid,uid),Self::guards_a_civilian(g,pid,uid));
            }
        }
'''+key)
key='''                if near
                    && self.hold_candidate(g, pid, uid, &none)'''
add(p,key,'''                if g.turn==70 && pid==0 && std::env::var_os("TRACE_POST").is_some() && g.units[&uid].kind=="heavy_chariot" {
                    let u=&g.units[&uid];
                    eprintln!("GUARD preview {} city={} pos={:?} near={} capture={} can={} centre={} battle={} builder={} settler={} guarding={} reserved={} active_siege={} staging_siege={} civilian={}",
                      uid,cid,u.pos,near,self.capturer_within(g,pid,u.pos,CENTRE_THREAT_REACH),self.hold_candidate(g,pid,uid,&none),Self::centre_soldier(g,pid,uid),
                      self.battle_planner_claims(uid),self.builder_guard_reserved(uid),self.guard_is_bound_to_any_settler(uid),self.guard_is_reserved_for_civilian(uid),self.unit_is_reserved(uid),self.active_siege_member(g,pid,uid),self.staging_siege_member(g,pid,uid),Self::guards_a_civilian(g,pid,uid));
                }
'''+key)
key='''        self.plays_planning_rules()
            && self.defend_hold_member_v2(unit.id)'''
add(p,key,'''        if g.turn==70 && pid==0 && std::env::var_os("TRACE_POST").is_some() {
            eprintln!("GUARD hunt {} {} pos={:?} member={} city={:?} cap={} planning={}",unit.id,unit.kind,unit.pos,self.defend_hold_member_v2(unit.id),g.city_at(unit.pos),self.capturer_within(g,pid,unit.pos,CENTRE_THREAT_REACH),self.plays_planning_rules());
        }
        let aware=std::env::var_os("GUARD_ANY").is_some();
        self.plays_planning_rules()
            && (self.defend_hold_member_v2(unit.id) || (aware && self.defend_force_holds_the_city_2))''')
