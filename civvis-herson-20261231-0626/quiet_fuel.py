from pathlib import Path
def replace(path,*pairs):
 p=Path(path)
 s=p.read_text()
 for a,b in pairs:
  if s.count(a)!=1: raise ValueError((a,s.count(a)))
  s=s.replace(a,b)
 p.write_text(s)
ai="src/ai/advanced/science_power_fuel"
replace(ai+".rs",('''    pub fn science_power_fuel_wants(&self, g: &Game, pid: usize) -> Vec<GunResourceWant> {
        if !self''','''    /// Requests that may take the regular purchase slot.
    pub fn science_power_fuel_wants(&self, g: &Game, pid: usize) -> Vec<GunResourceWant> {
        self.science_power_fuel_plan(g, pid).0
    }

    /// Ordinary requests and a lower priority Coal refill. Fuel that
    /// currently serves a city may be needed again next turn. When only
    /// that recurring load makes us short, leave other trades first.
    pub fn science_power_fuel_plan(
        &self, g: &Game, pid: usize,
    ) -> (Vec<GunResourceWant>, Option<GunResourceWant>) {
        if !self'''),('return Vec::new();','return (Vec::new(), None);'),('''        let coal_short = coal_absent
            || (g.strategic_stockpile(pid, crate::name!("coal")) < 10.0
                && g.strategic_resource_rate(pid, "coal") < coal_burn(g, pid));''','''        let (shortfall, recurring) = if !coal_absent
            && g.strategic_stockpile(pid, crate::name!("coal")) < 10.0
        {
            coal_burn(g, pid)
        } else {
            (0.0, 0.0)
        };
        let income = g.strategic_resource_rate(pid, "coal");
        let coal_short = coal_absent || income < shortfall;
        let mut refill = None;'''),('if coal_short && !self.diplomatic','if (coal_short || income < recurring) && !self.diplomatic'),('''                wants.push(GunResourceWant {
                    resource: "RESOURCE_COAL"''','''                let coal = GunResourceWant {
                    resource: "RESOURCE_COAL"'''),('''                    renewal: false,
                });
            }
        }

        if has_refining''','''                    renewal: false,
                };
                if coal_short {
                    wants.push(coal);
                } else {
                    refill = Some(coal);
                }
            }
        }

        if has_refining'''),('''        wants
    }''','''        (wants, refill)
    }'''),('/// Coal per turn for the cities in reach, rounded up city by city.','/// Coal for the remaining shortfall and the full recurring load, rounded per city.'),('fn coal_burn(g: &Game, pid: usize) -> f64 {','fn coal_burn(g: &Game, pid: usize) -> (f64, f64) {'),('return 0.0;', 'return (0.0, 0.0);'),('''.map(|city| {
            // Income''','''.fold((0.0, 0.0), |(remaining, recurring), city| {
            // Income'''),('''            let need = if mixed_grid {
                super::plant_reads_the_grid::power_short(g, city)''','''            let unmet = super::plant_reads_the_grid::power_short(g, city);
            let need = if mixed_grid {
                unmet'''),('''            (need / 4.0).ceil()
        })
        .sum()''','''            (remaining + (unmet / 4.0).ceil(), recurring + (need / 4.0).ceil())
        })'''))
replace(ai+"/tests.rs",('''    assert_eq!(coal_burn(&g, 0), 3.0);
    let wants = ai.science_power_fuel_wants(&g, 0);
    assert_eq!(wants.len(), 1);
    assert_eq!(wants[0].resource_id, "coal");

    std::sync''','''    assert_eq!(coal_burn(&g, 0), (2.0, 3.0));
    let (wants, refill) = ai.science_power_fuel_plan(&g, 0);
    assert!(wants.is_empty());
    assert_eq!(refill.unwrap().resource_id, "coal");

    std::sync'''),('''    assert!(ai.science_power_fuel_wants(&g, 0).is_empty());
}

#[test]
fn another_plant''','''    assert_eq!(ai.science_power_fuel_plan(&g, 0), (vec![], None));
}

#[test]
fn another_plant'''),('''    assert_eq!(coal_burn(&g, 0), 3.0);
    let wants''','''    assert_eq!(coal_burn(&g, 0), (3.0, 3.0));
    let wants'''),('''    assert_eq!(coal_burn(&g, 0), 3.0);

    let site''','''    assert_eq!(coal_burn(&g, 0), (1.0, 3.0));

    let site'''),('''        coal_burn(&g, 0),
        1.0,''','''        coal_burn(&g, 0),
        (1.0, 1.0),'''),('''    assert_eq!(coal_burn(&g, 0), 3.0);
    g.cities''','''    assert_eq!(coal_burn(&g, 0), (1.0, 3.0));
    g.cities'''),('coal_burn(&g, 0), 1.0, "Logistics','coal_burn(&g, 0), (1.0, 1.0), "Logistics'))
