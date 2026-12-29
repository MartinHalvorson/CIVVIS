"""Disposable local trace of individual actions attached to an already recorded game."""
from pathlib import Path
import os
root=Path(os.environ['LAB'])/'board-study'
def replace(name,old,new):
 path=root/name;s=path.read_text()
 if new in s:return
 assert s.count(old)==1,(name,s.count(old))
 path.with_suffix('.original').write_text(s)
 path.write_text(s.replace(old,new))
a='    fn carry_out(&mut self, pid: usize, action: &Action) -> Result<(), String> {'
replace('src/game/actions/apply.rs',a,a+'''
        if self.seed==1862925000 && pid==5 && (109..=121).contains(&self.turn) {
          if let Action::Move{unit,to} | Action::MoveTo{unit,to} = action {
              if let Some(u)=self.units.get(unit).filter(|u|u.kind=="builder" && (u.id==925 || u.id==1035 || u.id==1293)){
                let trace=format!("{}",std::backtrace::Backtrace::force_capture());
                let called=trace.lines().filter(|s|s.contains("ai::") && !s.contains("ai::player")).take(7).collect::<Vec<_>>().join("/");
                eprintln!("MOVE t{} uid{} {:?} left {:.1} to {:?} via {}",self.turn,unit,u.pos,u.moves_left,to,called);
              }
          }
        }
''')
b='        let current = g.units.get(&uid)?.pos;\n        let amenity_deficit = g'
replace('src/ai/advanced/builders/native_strategic_repair.rs',b,'''        let current = g.units.get(&uid)?.pos;
        if g.seed==1862925000 && (109..=121).contains(&g.turn) && [925,1035,1293].contains(&uid) {
            let pos=(17,9);
            eprintln!("PLAN t{} uid{} {:?} left {:.1} assigned {:?} target claimed {:?} preview {:?}",
              g.turn,uid,current,g.units[&uid].moves_left,self.builder_targets.get(&uid),self.builder_targets.iter().find(|(_,v)|**v==pos),g.route_preview(uid,pos));
        }
        let amenity_deficit = g'''.replace(',g.route_preview(uid,pos)',',g.clone().route_preview(uid,pos)'))
c='        let acted = if current == pos {\n            g.apply(pid, &Action::RepairImprovement { unit: uid })'
replace('src/ai/advanced/builders/native_strategic_repair.rs',c,'''        if g.seed==1862925000 && pid==5 && (109..=121).contains(&g.turn){
          eprintln!("REPAIR t{} uid{} from {:?} target {:?}",g.turn,uid,current,pos);
        }
'''+c)
