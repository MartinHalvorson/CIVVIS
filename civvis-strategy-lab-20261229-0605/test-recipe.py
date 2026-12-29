"""Use the paired replay helper, unmodified. Verify both game rows and both journals."""
from pathlib import Path
from pairs import LAB,digest
from watch_source import game,norm
import json,sys,subprocess as sp,shlex
def read(p):return json.loads(p.read_text())
root=LAB/'recipe-test';root.mkdir(exist_ok=True)
source=LAB/'reproduce';script=source/'show-pair.py';specs=read(source/'settings.json')['batches']
cases=[('uu-whole-Nubia-1',1867200015),('repair-science',1864600035),('bundle-whole',1870800034)]
report=[]
for label,seed in cases:
 trial=specs[label];d=LAB/label;tok=label.split('-')[0]
 o=sp.check_output([sys.executable,str(script),label,str(seed)],text=True)
 rows=[shlex.split(s)for s in o.splitlines()if s.startswith('"$')]
 assert len(rows)==2
 for arm,terms in zip(['base','test'],rows,strict=True):
  b=tok if arm=='test' else ('uu-base'if tok=='bundle'else tok+'-base')
  exe=LAB/'tested-bins'/b/'gene_screen'
  if b=='uu-base' and not exe.exists():exe=LAB/'uu-pre/target/ci/gene_screen'
  assert digest(exe)==trial[arm+'_binary'] and terms[0]=='$'+arm.upper()+'_BIN'
  start=trial['starts'][0];total=trial['per_start'];x=16*((seed-start)%(total//16))
  oldfile=d/f'{arm}-{x:03d}.jsonl';assert digest(oldfile)==oldfile.with_suffix('.sha256').read_text().strip()
  newfile=root/terms[terms.index('--out')+1]
  assert newfile.parent==root
  if not newfile.exists():
   with open(newfile.with_suffix('.log'),'w')as stream:
    sp.run([str(exe),*terms[1:]],cwd=root,check=True,stdout=stream,stderr=stream)
  a=game(oldfile,seed);b=game(newfile,seed)
  assert len([r for r in map(json.loads,newfile.open())if r.get('kind')=='game'])==1
  assert norm(a)==norm(b),(label,arm,[q for q in norm(a) if a[q]!=b[q]])
  suffix=f'.journal.{seed}.txt'
  journal=digest(Path(str(newfile)+suffix));assert journal==digest(Path(str(oldfile)+suffix))
  report.append(dict(run=label,seed=seed,arm=arm,app=digest(exe),script=digest(script),journal_sha256=journal,win=b['win'],victory=b['victory'],turn=b['turn'],matches_except_timing=True))
  print(label,seed,arm,a['victory'],a['turn'],a['win'],'exact game and journal',flush=True)
(root/'verified.json').write_text(json.dumps(report,indent=1)+'\n')
