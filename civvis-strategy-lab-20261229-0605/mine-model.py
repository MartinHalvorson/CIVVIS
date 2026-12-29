from pathlib import Path
p=Path('board-study/src/ai/advanced/production_first/crews.rs')
s=p.read_text()
old='''            _ => jobs_with_synergy(g, pid, synergize),'''
assert s.count(old)==1
s=s.replace(old,'''            _ => {
                 let mut listed = jobs_with_synergy(g, pid, synergize);
                 if self.plays_planning_rules() {
                    let mode=std::env::var("EXPERIMENT_MINE").unwrap_or_default();
                    let trace=std::env::var_os("TRACE_MINE").is_some();
                    if !mode.is_empty() || trace {
                     for job in &mut listed {
                         let before=job.gain;
                         let active=self.eureka_builder_v2_premium(g,job.at,job.lay.as_str(),before);
                         let near=if job.lay=="mine" {self.science_road_builder_premium(g,job.at,"mine")}else{0.0};
                         let amount=match mode.as_str() {
                             "crew"=>active,
                             "ahead"=>near.min(before*0.75),
                             _=>0.0,
                         };
                         job.gain+=amount;
                         if trace && (active>0.0 || near>0.0 || job.lay=="mine") {
                             eprintln!("JOBFIT t{} p{} job {:?} {} before {:.2} active {:.2} near {:.2} after {:.2}",g.turn,pid,job.at,job.lay,before,active,near,job.gain);
                         }
                     }
                    }
                 }
                 listed
            },''')
old='''        let mut job = self.production_first_job(g, pid, uid)?;'''
assert s.count(old)==1
s=s.replace(old,old+'''
        if std::env::var_os("TRACE_MINE").is_some() && self.plays_planning_rules() {
            eprintln!("JOBFIT t{} p{} uid{} at {:?} next {:?} {} gain {:.2}",g.turn,pid,uid,g.units[&uid].pos,job.at,job.lay,job.gain);
        }''')
p.write_text(s)
