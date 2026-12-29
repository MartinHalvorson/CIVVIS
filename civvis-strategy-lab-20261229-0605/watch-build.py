"""Compile a private read-only board observer against each original strategy library, with no changes to the libraries."""
from pairs import LAB,digest
from pathlib import Path
import sys,subprocess,os,shutil,json
name=sys.argv[1];opts=sys.argv[2:];arm,base=name.split('-');wd=LAB/(arm+'-pre') if base=='base' else Path.cwd()
dest=LAB/'read-only'/name;dest.mkdir(exist_ok=True,parents=True)
deps=wd/'target/ci/deps';exe=wd/'target/ci/gene_screen'
(f,)=list((wd/'target/ci/.fingerprint').glob('civvis-*/bin-gene_screen.json'));metadata=json.load(f.open())
assert json.loads(metadata['features'])==['developer-tools']
bin=dest/'src/bin';bin.mkdir(parents=True,exist_ok=True)
shutil.copy2(wd/'src/sha256.rs',dest/'src/sha256.rs')
shutil.copy2(wd/'src/bin/gene_screen.rs',bin/'gene_screen.rs');shutil.copytree(wd/'src/bin/gene_screen',bin/'gene_screen',dirs_exist_ok=True)
p=bin/'gene_screen/readings.rs';s=p.read_text()
z=(LAB/'board-study/src/bin/gene_screen/readings.rs').read_text()
observe=z[z.index('fn inspect_economy('):]
observe=observe.replace('"pop":c.pop,','"pop":c.pop,"food":c.food,"hp":c.hp,"walls":c.wall_hp,"name":c.name,')
observe=observe.replace('"builders":units,','''"builders":units,"routes":g.routes.iter().filter(|r|r.owner==who).collect::<Vec<_>>(),
        "soldiers":g.units.values().filter(|u|u.owner==who && g.rules.units[u.kind].class=="military").map(|u|(u.id,u.pos,u.kind,u.hp)).collect::<Vec<_>>(),''')
if arm=="guard":
 observe=observe.replace('"walls":c.wall_hp,','"walls":c.wall_hp,"defence":g.city_strength(id),')
 observe=observe.replace('    let row=json!', '    let sight=g.player_visibility(who);\n    let row=json!').replace('"builders":units,','"visible_faith":g.units.values().filter(|u|u.owner!=who && sight.contains(&u.pos) && matches!(u.kind.as_str(),"missionary" | "apostle" | "guru" | "inquisitor")).map(|u|(u.id,u.pos,u.kind,u.hp)).collect::<Vec<_>>(),"builders":units,')
if arm=="slot":
 observe=observe.replace('"food":c.food,','"capacity":1+(c.pop.max(1)-1) as usize/3+usize::try_from(c.keepsakes.district_slots).unwrap_or(0)+usize::from(g.owns_civ_unique(who,"Germany")),"headroom":g.city_housing_headroom(c),"amenities":g.city_amenity_surplus(c),"turn_food":g.city_yields(id).food,"loyalty":c.loyalty,"food_cost":g.growth_cost(c.pop),"food":c.food,')
 slot=Path(LAB/'slot-observe.py').read_text()
 source=slot[slot.index('            let active=game.routes.iter()'):slot.index('            eprintln!("BOARD')]
 source=source.replace("let y=game.trade_route_yields(who,r.dest);","").replace("r.ends,y.food,y.production,y.gold","r.ends")
 observe=observe.replace("    let row=json!",'    let game=g;\n'+source+'    let row=json!').replace('"builders":units,','"slots":cities,"traders":traders,"active":active,"builders":units,')
 observe=observe.replace("let cities=game.player_city_ids", "let slots=game.player_city_ids").replace('"slots":cities,','"slots":slots,')
s=s.replace('        test_observe(game);','''        test_observe(game);
        if let Ok(lab) = std::env::var("OBSERVE_ECON") {
            for &who in &self.seating.measured {
                inspect_economy(&lab, game, who);
            }
        }''')
p.write_text(s+'\n'+observe)
cmd=['rustc','--edition=2021','--crate-name','gene_screen',str(bin/'gene_screen.rs'),'--crate-type','bin','--cfg','feature="developer-tools"','-C','opt-level=1','-C','debug-assertions=off','-C','overflow-checks=off','-C','codegen-units=1','-C','strip=debuginfo','-L',f'dependency={deps}'];refs={}
for _,crate,*_ in metadata['deps']:
 if crate=='build_script_build':continue
 (lib,)=list(deps.glob(f'lib{crate}-*.rlib'))
 cmd.extend(['--extern',f'{crate}={lib}']);refs[crate]=digest(lib)
for native in (wd/'target/ci/build').glob('*/out'):
 if next(native.glob('*.a'),None):cmd.extend(['-L','native='+str(native)])
cmd.extend(['-o',str(dest/'watch')])
if '--check' in opts:cmd+=['--emit=metadata']
subprocess.run(cmd,check=True,env={**os.environ,'CARGO_MANIFEST_DIR':str(wd)})
if '--check' not in opts:
 (dest/'manifest.json').write_text(json.dumps(dict(source=name,app=digest(exe),libs=refs,observer=digest(dest/'watch'),turns=digest(p),cmd=cmd),indent=1))
print('observations',name,'prepared')
