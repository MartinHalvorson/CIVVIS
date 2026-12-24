import re,sys
def sub(path,pairs):
    s=open(path).read()
    for a,b in pairs:
        assert s.count(a)==1,(path,s.count(a),a[:90])
        s=s.replace(a,b)
    open(path,'w').write(s)

sub('src/game/completion.rs',[
('''        if effect("free_great_prophet") > 0.0
            && self.players[pid].religion.is_none()
            && !self.players[pid].prophet_pending
            && self.religions_founded() < self.max_religions()
        {
            self.receive_great_prophet(pid);
            self.add_historic_moment(pid, "MOMENT_GREAT_PERSON_CREATED_GAME_ERA");
            self.dedication_trigger(pid, "great_person", 1);
            bump(&mut self.players[pid], "great_people");
        }
''','''        if effect("free_great_prophet") > 0.0 {
            if self.great_person_class_earnable(pid, "prophet") {
                self.receive_great_prophet(pid);
                self.add_historic_moment(pid, "MOMENT_GREAT_PERSON_CREATED_GAME_ERA");
                self.dedication_trigger(pid, "great_person", 1);
                bump(&mut self.players[pid], "great_people");
            }
            // `STONEHENGE_ALTERNATE_GRANT_APOSTLE`, for whoever can earn no
            // Prophet any more, the one just received included.
            let city = &self.cities[&cid];
            let has_a_religion =
                self.city_religion(city).is_some() || self.players[pid].religion.is_some();
            if has_a_religion && !self.great_person_class_earnable(pid, "prophet") {
                self.place_new_unit("apostle", pid, city.pos);
            }
        }
'''),
('''            ("warrior_monk", "free_warrior_monks"),
            ("settler", "free_settlers"),
''','''            ("warrior_monk", "free_warrior_monks"),
'''),
])

sub('src/game/actions.rs',[
('            defensive_wonders: Box<[Name]>,\n','            wonder_defense: Box<[f64]>,\n'),
('''                    let def_struct = crate::name!("defensive_structure");
                    let mut defensive_wonders = Vec::new();
                    for (&name, spec) in &self.rules.wonders {
                        if spec.effects.get_name(def_struct).unwrap_or(0.0) > 0.0 {
                            defensive_wonders.push(name);
                        }
                    }
''','''                    let mut wonder_defense = Vec::new();
                    for (&name, spec) in &self.rules.wonders {
                        if let Some(val) = spec.effects.get_name(crate::name!("defense")) {
                            let id = name.id() as usize;
                            if id >= wonder_defense.len() {
                                wonder_defense.resize(id + 1, 0.0);
                            }
                            wonder_defense[id] = val;
                        }
                    }
'''),
('                        defensive_wonders: defensive_wonders.into_boxed_slice(),\n','                        wonder_defense: wonder_defense.into_boxed_slice(),\n'),
('            let (feat_def, has_def_wonder, imp_def) =','            let (feat_def, wonder_def, imp_def) ='),
('''                let has_def_wonder = t.wonder.is_some_and(|w| tbl.defensive_wonders.contains(&w));
''','''                let wonder_def = t
                    .wonder
                    .and_then(|w| tbl.wonder_defense.get(w.id() as usize).copied())
                    .unwrap_or(0.0);
'''),
('                (feat_def, has_def_wonder, imp_def)\n','                (feat_def, wonder_def, imp_def)\n'),
('''            if has_def_wonder {
                // Alhambra functions as a Fort for an occupying land unit.
                bonus += 4.0;
            }
''','''            // The Alhambra and Mont St. Michel serve as Forts.
            bonus += wonder_def;
'''),
('''            if t.wonder.is_some_and(|wonder| {
                self.rules.wonders[wonder]
                    .effects
                    .get_name(crate::name!("defensive_structure"))
                    .unwrap_or(0.0)
                    > 0.0
            }) {
                expected += 4.0;
            }
''','''            expected += t
                .wonder
                .and_then(|wonder| {
                    self.rules.wonders[wonder]
                        .effects
                        .get_name(crate::name!("defense"))
                })
                .unwrap_or(0.0);
'''),
])

sub('src/game/units.rs',[
('''pub(crate) struct ImpFortificationTable {
''','''/// Turns of fortification a unit gets at once for standing on an improvement
/// or a Wonder (`GrantFortification`), by the id of its name.
pub(crate) struct ImpFortificationTable {
'''),
('''        let mut fort_by_id = Vec::new();
        for (&name, spec) in &rules.improvements {
            if let Some(&val) = spec.effects.get("grant_fortification") {
                let f = val.round().clamp(0.0, 2.0) as i32;
                if f != 0 {
                    let id = name.id() as usize;
                    if id >= fort_by_id.len() {
                        fort_by_id.resize(id + 1, 0);
                    }
                    fort_by_id[id] = f;
                }
            }
        }
''','''        let grant = "grant_fortification";
        let improvements = rules
            .improvements
            .iter()
            .filter_map(|(&name, spec)| Some((name, *spec.effects.get(grant)?)));
        let wonders = rules
            .wonders
            .iter()
            .filter_map(|(&name, spec)| Some((name, *spec.effects.get(grant)?)));
        let mut fort_by_id = Vec::new();
        for (name, turns) in improvements.chain(wonders) {
            let id = name.id() as usize;
            if id >= fort_by_id.len() {
                fort_by_id.resize(id + 1, 0);
            }
            fort_by_id[id] = turns.round().clamp(0.0, 2.0) as i32;
        }
'''),
('''#[inline]
fn improvement_fortification_cached(rules: &crate::rules::Rules, imp: Name) -> Option<i32> {
    let table = rules
        .imp_fortification_table
        .get_or_init(|| ImpFortificationTable::build(rules));
    Some(
        table
            .fort_by_id
            .get(imp.id() as usize)
            .copied()
            .unwrap_or(0),
    )
}
''','''/// Turns of fortification `tile` gives the unit standing on it. Pillaging takes
/// them from an improvement; a Wonder is never pillaged.
#[inline]
pub(super) fn tile_fortification(rules: &Rules, tile: &crate::world::Tile) -> i32 {
    let improvement = tile.improvement.filter(|_| !tile.pillaged);
    let Some(name) = improvement.or(tile.wonder) else {
        return 0;
    };
    rules
        .imp_fortification_table
        .get_or_init(|| ImpFortificationTable::build(rules))
        .fort_by_id
        .get(name.id() as usize)
        .copied()
        .unwrap_or(0)
}
'''),
('''            .map(|idx| &self.map.tiles.values().as_slice()[idx])
            .filter(|tile| !tile.pillaged)
            .and_then(|tile| tile.improvement)
            .map_or(0, |imp| {
                improvement_fortification_cached(&self.rules, imp)
                    .unwrap_or_else(|| self.improvement_fortification_at(pos))
            });
''','''            .map(|idx| &self.map.tiles.values().as_slice()[idx])
            .map_or(0, |tile| tile_fortification(&self.rules, tile));
'''),
])

sub('src/game.rs',[
('''    fn improvement_fortification_at(&self, pos: Pos) -> i32 {
        let tile = &self.map.tiles[&pos];
        if tile.pillaged {
            return 0;
        }
        tile.improvement
            .as_deref()
            .and_then(|improvement| self.rules.improvements.get(improvement))
            .and_then(|improvement| improvement.effects.get("grant_fortification"))
            .copied()
            .unwrap_or(0.0)
            .round()
            .clamp(0.0, 2.0) as i32
    }

''',''),
])

sub('src/game/turn.rs',[
('''    flags: Vec<bool>,
    improvement_fortification: Vec<i32>,
}
''','''    flags: Vec<bool>,
}
'''),
('''        let mut max_imp = 0usize;
        for (&name, spec) in &rules.improvements {
            if spec.effects.contains_key("grant_fortification") {
                max_imp = max_imp.max(name.id() as usize + 1);
            }
        }
        let mut improvement_fortification = vec![0i32; max_imp];
        for (&name, spec) in &rules.improvements {
            if let Some(&val) = spec.effects.get("grant_fortification") {
                improvement_fortification[name.id() as usize] = val.round().clamp(0.0, 2.0) as i32;
            }
        }
        Self {
            flags,
            improvement_fortification,
        }
''','''        Self { flags }
'''),
('''
    #[inline]
    fn improvement_fortification(&self, improvement: Name) -> i32 {
        self.improvement_fortification
            .get(improvement.id() as usize)
            .copied()
            .unwrap_or(0)
    }
}
''','''}
'''),
('    improvement_fortification: i32,\n    land_military: bool,','    tile_fortification: i32,\n    land_military: bool,'),
('''                        let improvement_fortification = pos_tile
                            .filter(|tile| !tile.pillaged)
                            .and_then(|tile| tile.improvement)
                            .map_or(0, |imp| land_mil_table.improvement_fortification(imp));
''','''                        let tile_fortification = pos_tile
                            .map_or(0, |tile| units::tile_fortification(&self.rules, tile));
'''),
('new_fortify = new_fortify.max(improvement_fortification);','new_fortify = new_fortify.max(tile_fortification);'),
('''                            heal,
                            improvement_fortification,
''','''                            heal,
                            tile_fortification,
'''),
('u.fortify_turns.max(upd.improvement_fortification)','u.fortify_turns.max(upd.tile_fortification)'),
])

sub('data/wonders.json',[
('      "regional_full_loyalty_range": 6,\n      "free_settlers": 2\n','      "regional_full_loyalty_range": 6\n'),
('      "defensive_structure": 1\n','      "defense": 4,\n      "grant_fortification": 2\n'),
('      "apostles_gain_martyr": 1\n','      "apostles_gain_martyr": 1,\n      "defense": 6,\n      "grant_fortification": 2\n'),
])
sub('data/buildings.json',[
('      "influence_points": 3,\n      "enemy_spy_level_reduction": 1,\n','      "influence_points": 3,\n'),
])
s=open('data/improvements.json').read()
i=s.index(' "fort": {'); j=s.index('   "defense": 4\n',i); assert j-i<400
s=s[:j]+'   "defense": 4,\n   "grant_fortification": 2\n'+s[j+len('   "defense": 4\n'):]
i=s.index(' "great_wall": {'); j=s.index('   "defense": 4,\n',i); assert j-i<400
s=s[:j]+'   "defense": 4,\n   "grant_fortification": 2,\n'+s[j+len('   "defense": 4,\n'):]
open('data/improvements.json','w').write(s)
