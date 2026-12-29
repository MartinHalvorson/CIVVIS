"""Compile a private read-only board observer against each original strategy library, with no changes to the libraries."""
from pairs import LAB,digest
from pathlib import Path
import sys,subprocess,os,shutil,json
name=sys.argv[1];opts=sys.argv[2:];arm,base=name.split('-');wd=LAB/(arm+'-pre') if base=='base' else Path.cwd()
dest=LAB/'terminal'/name;dest.mkdir(exist_ok=True,parents=True)
deps=wd/'target/ci/deps';exe=wd/'target/ci/gene_screen'
(f,)=list((wd/'target/ci/.fingerprint').glob('civvis-*/bin-gene_screen.json'));metadata=json.load(f.open())
assert json.loads(metadata['features'])==['developer-tools']
bin=dest/'src/bin';bin.mkdir(parents=True,exist_ok=True)
shutil.copy2(wd/'src/sha256.rs',dest/'src/sha256.rs')
shutil.copy2(wd/'src/bin/gene_screen.rs',bin/'gene_screen.rs');shutil.copytree(wd/'src/bin/gene_screen',bin/'gene_screen',dirs_exist_ok=True)
p=bin/'gene_screen/readings.rs';s=p.read_text()
observe=(LAB/'final-city.rs').read_text()
trigger='    pub(super) fn write_onto(&mut self, row: &mut Row, world: &Game, seat: usize) {'
assert s.count(trigger)==1
s=s.replace(trigger,trigger+'''
        if let Ok(lab) = std::env::var("OBSERVE_ECON") {
            report_last_board(&lab, world, seat);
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
