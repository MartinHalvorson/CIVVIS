import os,sys,json,subprocess,hashlib
from pathlib import Path
from victory_gene_recovery import read
d=Path(os.environ['D'])
k=121288001
exe=d/'rocket_trace'
for tag in sys.argv[1:]:
 p=d/'pilot/science'/tag
 meta=json.loads(p.with_suffix('.json').read_bytes())
 ref=read(p.with_suffix('.jsonl'))[k]
 assert ref['seed']==k and ref['commit']==meta['commit']
 args=[str(exe)]+meta['cmd'][1:]+['--seeds',str(k)]
 run=subprocess.run(args,capture_output=True,check=True,env=dict(os.environ,CIVVIS_COMMIT=ref['commit']))
 r=json.loads(run.stdout)
 assert {k:v for k,v in r.items()if k!='secs'}=={k:v for k,v in ref.items()if k!='secs'}
 ev=[json.loads(t[6:])for t in run.stderr.decode().splitlines()if t.startswith('TRACE ')]
 print(tag,r['milestones'].get('rocketry'),r['won_science'],ev,flush=True)
 folder=d/'rocket'
 folder.mkdir(exist_ok=True)
 (folder/(tag+'.json')).write_text(json.dumps(dict(executable=hashlib.sha256(exe.read_bytes()).hexdigest(),tag=tag,events=ev,game=r),indent=1))
