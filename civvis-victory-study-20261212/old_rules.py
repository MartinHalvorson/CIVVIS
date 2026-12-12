from pathlib import Path
import difflib,sys,os
d=Path(os.environ['D'])
c=Path(os.environ['C'])/'source'
root=d/'removed'/'source'
diff=[]
def apply(name,changes):
 rel='src/'+name+'.rs'
 old=(c/rel).read_text()
 new=old
 for a,b in changes:
  if a is None:new+=b
  else:
   assert new.count(a)==1,(name,a,new.count(a))
   new=new.replace(a,b)
 (root/rel).write_text(new)
 diff.extend(difflib.unified_diff(old.splitlines(True),new.splitlines(True),'a/'+rel,'b/'+rel))
apply('ai/advanced',[(None,'''
// Offline experiment on three rules removed before the November cohorts.
// Only the science_race worker sets this state, once per game.
thread_local! {
    static STUDY_RULE: std::cell::Cell<&'static str> = const { std::cell::Cell::new("base") };
    static STUDY_COUNT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

impl AdvancedAi {
    pub fn study_begin(name: &str) {
        let name = match name {
            "base" => "base",
            "research-grants-first" => "research-grants-first",
            "culture-coverage" => "culture-coverage",
            "suzerain-cards" => "suzerain-cards",
            _ => panic!("unrecognized study label"),
        };
        STUDY_RULE.set(name);
        STUDY_COUNT.set(0);
    }

    pub fn study_count() -> u64 {
        STUDY_COUNT.get()
    }

    fn study_enabled(pid: usize, name: &str) -> bool {
        pid == 0 && STUDY_RULE.get() == name
    }

    fn study_hit() {
        STUDY_COUNT.set(STUDY_COUNT.get() + 1);
    }
}
''')])
apply('bin/science_race',[
('    let us = majors[cfg.seat];','''    let us = majors[cfg.seat];
    assert_eq!((cfg.seat, us), (0, 0));
    AdvancedAi::study_begin(&arm.label);'''),
('        "arm": arm.as_json(),','''        "arm": arm.as_json(),
        "rule_evaluations": AdvancedAi::study_count(),''')])
apply('ai/advanced/policies',[
('        // A host-observed Amenity deficit is an immediate yield loss, but a','''        // Before #2266. Move all four cards to the end with no suzerainty.
        if Self::study_enabled(pid, "suzerain-cards")
            && !g.players.iter().any(|p| {
                p.is_minor && p.alive && g.suzerain_of(p.id) == Some(pid)
            })
        {
            const CONDITIONAL: [&str; 4] = [
                "raj",
                "wisselbanken",
                "collective_activism",
                "international_space_agency",
            ];
            let before = desired.clone();
            desired.retain(|card| !CONDITIONAL.contains(card));
            desired.extend(CONDITIONAL);
            if before != desired {
                Self::study_hit();
            }
        }

        // A host-observed Amenity deficit is an immediate yield loss, but a''')])
apply('ai/advanced/production_arms',[
('        let balanced_core = if theater_yields {','''        // Before #2471. Keep the later first-district path and vetoes.
        let theater_keeps_asking =
            family == "theater_square" && Self::study_enabled(pid, "culture-coverage");
        let balanced_core = if theater_yields {'''),
('        } else if !core_capped || campus_keeps_asking {','''        } else if !core_capped || campus_keeps_asking || theater_keeps_asking {
            if core_capped && !campus_keeps_asking && theater_keeps_asking {
                Self::study_hit();
            }'''),
('        let research_coverage = if self.research_economy','''        let culture_coverage = if theater_keeps_asking
            && g.city_specialty_district_count(city) >= 1
            && !city
                .districts
                .keys()
                .any(|built| g.district_family(*built) == family)
        {
            let value = 240.0 * Self::campus_payback_horizon(g);
            if value > 0.0 {
                Self::study_hit();
            }
            value
        } else {
            0.0
        };
        let research_coverage = if self.research_economy'''),
('            + research_coverage\n','''            + research_coverage
            + culture_coverage
''')])
apply('ai/advanced/production_values',[
('        value\n            + host_competition_gpp_scores','''        let mut value = value
            + host_competition_gpp_scores'''),
('                .sum::<f64>()\n    }', '''                .sum::<f64>();
        // Before #2426. The original premium applied at the last step
        // of ordinary project scoring, including limits on that value.
        if Self::study_enabled(pid, "research-grants-first") {
            let campus = crate::name!("campus");
            let in_campus = |b: &crate::rules::BuildingSpec| {
                !b.wonder && b.district.map(|d| g.district_family(d)) == Some(campus)
            };
            if spec.district.map(|d| g.district_family(d)) == Some(campus)
                && g.rules.buildings.iter().any(|(name, b)| {
                    in_campus(b)
                        && city.buildings.contains(name)
                        && !g.rules.buildings.values().any(|other| {
                            in_campus(other) && other.requires.contains(name)
                        })
                })
            {
                if value != 0.0 {
                    Self::study_hit();
                }
                value *= 1.25;
            }
        }
        value
    }''')])
(d/'evidence'/'removed-probe.diff').write_text(''.join(diff))
