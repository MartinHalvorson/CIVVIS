from pathlib import Path
p=Path("src/ai/advanced/builders/native_strategic_repair.rs")
t=p.with_suffix("")/"tests.rs"
s=p.read_text()
helper='''    /// Both repair delegates have already checked the route for danger. When
    /// the Builder cannot pay for the next step today, keep its assignment
    /// and stop the movement loop. Otherwise a lower priority errand can
    /// walk it back out of reach on the same turn. Recheck safety tomorrow.
    fn advance_repair_job(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        pos: Pos,
    ) -> Option<()> {
        if g.units.get(&uid)?.pos == pos {
            g.apply(pid, &Action::RepairImprovement { unit: uid }).ok()?;
            self.builder_targets.remove(&uid);
        } else {
            let step = g.route_step(uid, pos, 0)?;
            if !self.base.waits_for_tomorrow(g, uid, step)
                && !self.base.path_move(g, pid, uid, step)
            {
                return None;
            }
            self.builder_targets.insert(uid, pos);
        }
        Some(())
    }

'''
assert 'fn advance_repair_job(' not in s
s=s.replace('impl AdvancedAi {\n','impl AdvancedAi {\n'+helper,1)
block='''        let acted = if current == pos {
            g.apply(pid, &Action::RepairImprovement { unit: uid })
                .is_ok()
        } else {
            g.route_step(uid, pos, 0)
                .is_some_and(|step| self.base.path_move(g, pid, uid, step))
        };
        if acted {
            if current == pos {
                self.builder_targets.remove(&uid);
            } else {
                self.builder_targets.insert(uid, pos);
            }
'''
assert s.count(block)==2
a=s.index(block)
b=s.index("        acted.then_some(true)",a)
s=s[:a]+'''        self.advance_repair_job(g, pid, uid, pos)?;
        crate::think!(self.journal(), Expansion, Decision,
            "Builder takes the army's {resource} repair job";
            "the native income is zero, the remaining stock buys at most one quoted replacement and the damaged improvement is safely reachable"; pos);
        Some(true)'''+s[b+len('        acted.then_some(true)'):]
a=s.index(block)
b=s.index("        acted.then_some(true)",a)
s=s[:a]+'''        self.advance_repair_job(g, pid, uid, pos)?;
        if current == pos {
            crate::think!(self.journal(), Expansion, Decision,
                "Builder repairs pillaged {resource} improvement at zero charge cost";
                "planning-strategic-repair: restores strategic or needed luxury supply before spending Builder charges elsewhere"; pos);
        } else if self.base.is_waiting(g, uid) {
            crate::think!(self.journal(), Expansion, Decision,
                "Builder waits to continue the {resource} repair";
                "the next step costs more Movement than the Builder has left"; pos);
        } else {
            crate::think!(self.journal(), Expansion, Decision,
                "Builder moves toward the pillaged {resource} improvement";
                "the Builder can restore the supply without spending a charge"; pos);
        }
        Some(true)'''+s[b+len('        acted.then_some(true)'):]
p.write_text(s)
x=t.read_text()
a='''#[test]
fn one_nearby_builder_repairs_the_mine_without_spending_its_last_charge()'''
b='''#[test]
fn a_builder_short_of_movement_stays_next_to_the_mine_then_repairs_it() {
    for step in [
        AdvancedAi::planning_strategic_repair_step,
        AdvancedAi::native_war_strategic_repair_step,
    ] {
        let (mut g, mut ai, worker, _, mine) = fixture();
        g.map.tiles.get_mut(&mine).unwrap().hills = true;
        assert_eq!(step(&mut ai, &mut g, 0, worker), Some(true));
        let foot = g.units[&worker].pos;
        assert_eq!(g.wdist(foot, mine), 1);
        g.units.get_mut(&worker).unwrap().moves_left = 1.0;
        assert!(g.step_movement_shortfall(worker, mine).is_some());

        assert_eq!(step(&mut ai, &mut g, 0, worker), Some(true));
        assert!(ai.base.is_waiting(&g, worker));
        assert_eq!(ai.builder_targets.get(&worker), Some(&mine));
        assert_eq!(g.units[&worker].pos, foot);
        assert!(g.map.tiles[&mine].pillaged);

        g.turn += 1;
        g.units.get_mut(&worker).unwrap().moves_left = 2.0;
        assert!(!ai.base.is_waiting(&g, worker));
        assert_eq!(step(&mut ai, &mut g, 0, worker), Some(true));
        assert_eq!(g.units[&worker].pos, mine);
        assert!(g.map.tiles[&mine].pillaged);
        g.turn += 1;
        g.units.get_mut(&worker).unwrap().moves_left = 2.0;
        assert_eq!(step(&mut ai, &mut g, 0, worker), Some(true));
        assert!(!g.map.tiles[&mine].pillaged);
        assert_eq!(g.units[&worker].charges, 1);
        assert!(!ai.builder_targets.contains_key(&worker));
    }
}

#[test]
fn waiting_for_a_repair_does_not_override_a_new_threat() {
    let (mut g, mut ai, worker, _, mine) = fixture();
    g.map.tiles.get_mut(&mine).unwrap().hills = true;
    assert_eq!(ai.planning_strategic_repair_step(&mut g, 0, worker), Some(true));
    g.units.get_mut(&worker).unwrap().moves_left = 1.0;
    assert_eq!(ai.planning_strategic_repair_step(&mut g, 0, worker), Some(true));
    assert!(ai.base.is_waiting(&g, worker));
    let foot = g.units[&worker].pos;

    g.turn += 1;
    g.units.get_mut(&worker).unwrap().moves_left = 2.0;
    g.spawn_test_unit("warrior", 1, (10, 7));
    assert_eq!(ai.planning_strategic_repair_step(&mut g, 0, worker), None);
    assert!(!ai.base.is_waiting(&g, worker));
    assert_eq!(g.units[&worker].pos, foot);
    assert!(g.map.tiles[&mine].pillaged);
}

'''+a
assert x.count(a)==1
t.write_text(x.replace(a,b))
