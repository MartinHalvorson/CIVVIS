from pathlib import Path
root=Path('board-study/src/ai/advanced')
p=root/'last_orders.rs';s=p.read_text();old='''                for (uid, shot) in items[..len].iter().flatten().copied() {'''
assert s.count(old)==1
s=s.replace(old,old+'''
                    if g.turn==70 && uid==59 && std::env::var_os("TRACE_POST").is_some(){
                        eprintln!("POST t{} p{} u{} {:?} action {:?}",g.turn,seat,uid,step,action);
                    }''')
p.write_text(s)
p=root/'defend_force_holds_the_city.rs';s=p.read_text();old='''        let members = self.hold_force_members(cid);
        let mut candidates: Vec<u32> = g'''
assert s.count(old)==1
s=s.replace(old,'''        let members = self.hold_force_members(cid);
        if g.turn==70 && pid==0 && std::env::var_os("TRACE_POST").is_some() {
            let uid=59;
            if let Some(u)=g.units.get(&uid) {
                eprintln!("POST {} city={} taken={} pos={:?} moves={} member={} can={} centre={} claimed={} battle={} builder={} settler={} guarding={} reserved={} active_siege={} staging_siege={} civilian={}",
                  uid,cid,taken.contains(&uid),u.pos,u.moves_left,members.contains(&uid),self.hold_candidate(g,pid,uid,claimed),Self::centre_soldier(g,pid,uid),
                  claimed.contains(&uid),self.battle_planner_claims(uid),self.builder_guard_reserved(uid),self.guard_is_bound_to_any_settler(uid),self.guard_is_reserved_for_civilian(uid),self.unit_is_reserved(uid),self.active_siege_member(g,pid,uid),self.staging_siege_member(g,pid,uid),Self::guards_a_civilian(g,pid,uid));
            }
        }
        let mut candidates: Vec<u32> = g''')
p.write_text(s)
