from modelrun import run,d,get,start
from pathlib import Path
import os
binary=d/'explicit'/'explicit'
assert binary.is_file()
for offset,n in [(0,3)]+[(3+i*21,21) for i in range(9)]:
 force=d/'explicit.jobs'
 jobs=int(force.read_text())if force.is_file()else 2
 assert 0<jobs<=6
 run('sources',offset,n,jobs,binary=binary)
 base,control=get('current')
 meta,trial=get('sources')
 assert base['prior']==meta['prior']
 assert base['build']['genes_sha256']==meta['build']['genes_sha256']
 for seat,r in trial.items():
  assert all(control[seat][k]==r[k] for k in ['genome','player_target','civ','seed','seat'])
 assert len(trial)==(offset+n)*6
 print('matched',len(trial),'seats',flush=True)
