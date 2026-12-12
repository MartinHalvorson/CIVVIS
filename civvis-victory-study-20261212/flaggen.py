from pathlib import Path
import re
p=Path('src/ai/advanced')
a,b=[set(re.findall(r'\b([a-z0-9_]+)\s*:\s*bool\b',Path(x).read_text())) for x in ['src/ai/advanced.rs','src/ai.rs']]
gs=re.findall(r'Gene\s*\{\s*tag:\s*"([a-z0-9-]+)"\s*,\s*field:\s*"([a-z0-9_]+)"',p.joinpath('genes.rs').read_text())
remap={'army_target_weighs_enemy':'army_target_weighs_the_enemy','stranded_settler_discount':'settler_strand_discount','pantheon_board':'pantheon_reads_the_board','settlement_gap_target':'settlement_gap_reads_city_target'}
print('registry',len(gs))
f=p.with_suffix('.rs')
s=f.read_text().split('// TEMP flag audit')[0]
s+='\n// TEMP flag audit\nimpl AdvancedAi {pub fn audit_fields(&self) -> Vec<(&\'static str, bool, bool)>{let mut v=Vec::new();\n'
for tag,raw in gs:
 field=remap.get(raw,raw)
 assert field in a|b
 x='self.'+field if field in a else 'self.base.'+field
 y='self.base.'+field if field in b else x
 s+=f'v.push(("{tag}",{x},{y}));\n'
s+='v}}\n'
f.write_text(s)
q=Path('src/bin/science_race.rs')
assert q.read_text().count('println!("{}", arm.manifest());')==1
q.write_text(q.read_text().replace('println!("{}", arm.manifest());','println!("{}", json!({"activation":arm.seat().audit_fields(),"reported":arm.manifest()}));'))
